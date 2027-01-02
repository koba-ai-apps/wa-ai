# -*- coding: utf-8 -*-
"""アプリ PC 版（Rust）の登録・取り消し・接続の知らせ（サーバー）の試験。

    python -m unittest pc-remote/test_pcclient.py

本物の keys.json・チャットには触らない（道・知らせ役・証明書の値・住所は全部差し替え）。
"""
import contextlib
import glob
import io
import json
import os
import re
import socket
import subprocess
import sys
import threading
import time
import unittest
from unittest import mock

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import pc_remote as pr  # noqa: E402
from test_pc_remote import Client, FakeAgents, FakeInj  # noqa: E402（偽のスマホ・偽の入力。TestCase は取り込まない）
from test_vouch_auth import TmpCase  # noqa: E402


def setUpModule():
    """ここの試験は作り手の台の動き（ゲストの鍵を作れる等）。公開版の写しでも同じに回す（ふつうに入れた台の断りは test_pc_remote_public.py）。"""
    global _AUTHORS
    _AUTHORS = mock.patch.object(pr.pcr_defaults, "SITE_PRESENT", True)
    _AUTHORS.start()


def tearDownModule():
    _AUTHORS.stop()

os.environ.setdefault("PYTHONUTF8", "1")

PIN = "ab" * 32


def wait_for(pred, s=3.0):
    end = time.monotonic() + s
    while time.monotonic() < end:
        if pred():
            return True
        time.sleep(0.02)
    return False
PHONE = bytes(range(20, 52))


class PcAddTest(TmpCase):
    def add(self, name="pc-alpha", **kw):
        kw.setdefault("pc_addr", "192.0.2.22")
        kw.setdefault("ts_addr", "100.64.0.102")
        kw.setdefault("pin", PIN)
        kw.setdefault("host", "pc-alpha")
        kw.setdefault("kpath", self.p("keys.json"))
        return pr.pcclient_add(name, **kw)

    def test_add_writes_plain_entry_and_blob(self):
        pr.save_keys({"x7pro": pr.Entry(PHONE, None, None, None)}, self.p("keys.json"))
        blob = self.add()
        self.assertNotIn("\n", blob, "登録の塊は1行")
        d = json.loads(blob)
        self.assertEqual(set(d), {"v", "kind", "host", "label", "addrs", "port", "pin", "dev", "key"})
        self.assertEqual((d["v"], d["kind"], d["host"], d["dev"], d["pin"], d["port"]), (1, "pcclient", "pc-alpha", "pc-alpha", PIN, pr.PORT))
        self.assertEqual(d["addrs"], ["192.0.2.22", "100.64.0.102"], "LAN・Tailscale の順")
        self.assertRegex(d["key"], r"^[0-9a-f]{64}$")
        self.assertTrue(pr.valid_label(d["label"]))
        keys = pr.load_keys(self.p("keys.json"))
        self.assertEqual(keys["pc-alpha"].key.hex(), d["key"])
        self.assertEqual(keys["pc-alpha"].kind, "pc")
        self.assertFalse(keys["pc-alpha"].admin, "admin は付けない")
        self.assertEqual(keys["x7pro"].key, PHONE, "ほかの鍵は変わらない")
        self.assertIsNone(keys["x7pro"].kind)
        with open(self.p("keys.json"), encoding="utf-8") as f:
            raw = json.load(f)
        self.assertEqual(raw["pc-alpha"]["kind"], "pc")
        self.assertNotIn("kind", raw["x7pro"])
        self.assertNotIn("admin", raw["pc-alpha"])
        pr.save_keys(keys, self.p("keys.json"))   # 書き直しても kind は残る
        self.assertEqual(pr.load_keys(self.p("keys.json"))["pc-alpha"].kind, "pc")

    def test_key_only_in_blob_not_in_log(self):
        blob = self.add()
        key = json.loads(blob)["key"]
        self.assertNotIn(key, "\n".join(self.logs), "鍵は記録に出さない")
        files = [f for f in os.listdir(self.d.name)]
        self.assertEqual(sorted(files), ["keys.json", "own-devices.json"], "keys.json と自分の端末の印のほかにファイルを作らない")
        with open(self.p("own-devices.json"), encoding="utf-8") as f:
            self.assertNotIn(key, f.read(), "印のファイルに鍵は書かない")

    def test_duplicate_name_refused_and_replace(self):
        d1 = json.loads(self.add())
        with self.assertRaises(SystemExit):
            self.add()
        self.assertEqual(pr.load_keys(self.p("keys.json"))["pc-alpha"].key.hex(), d1["key"], "断った時は今の鍵のまま")
        d2 = json.loads(self.add(replace=True))
        self.assertNotEqual(d1["key"], d2["key"])
        self.assertEqual(pr.load_keys(self.p("keys.json"))["pc-alpha"].key.hex(), d2["key"])

    def test_replace_never_overwrites_a_phone(self):
        pr.save_keys({"x7pro": pr.Entry(PHONE, None, None, None, True)}, self.p("keys.json"))
        with self.assertRaises(SystemExit):
            self.add("x7pro", replace=True)
        e = pr.load_keys(self.p("keys.json"))["x7pro"]
        self.assertEqual((e.key, e.admin), (PHONE, True))

    def test_bad_names_and_no_addr_and_broken_keys(self):
        for bad in ("", "Omni", "a b", "x" * 40, "qabcdef12"):
            with self.assertRaises(SystemExit, msg=bad):
                self.add(bad)
        with self.assertRaises(SystemExit):
            self.add(pc_addr="x", ts_addr="y")
        with mock.patch.object(pr, "probe", lambda r=None: []), mock.patch.object(pr, "pc_wifi_addr", lambda r, prefix=None: None):
            with self.assertRaises(SystemExit):
                pr.pcclient_add("pc-alpha", pin=PIN, host="pc-alpha", kpath=self.p("keys.json"), pc_addr=None, ts_addr=None)
        self.assertFalse(os.path.exists(self.p("keys.json")), "断った時は keys.json を作らない")
        with open(self.p("keys.json"), "w", encoding="utf-8") as f:
            f.write("{broken")
        with self.assertRaises(SystemExit):
            self.add()
        with open(self.p("keys.json"), encoding="utf-8") as f:
            self.assertEqual(f.read(), "{broken", "読めない keys.json は書き換えない（全部消さない）")

    def test_concurrent_adds_lose_nothing_and_no_fixed_tmp(self):
        names = ["pc%d" % i for i in range(12)]
        errs = []

        def go(n):
            try:
                self.add(n)
            except BaseException as e:   # noqa: BLE001
                errs.append(e)
        ts = [threading.Thread(target=go, args=(n,)) for n in names]
        for t in ts:
            t.start()
        for t in ts:
            t.join()
        self.assertEqual(errs, [])
        self.assertEqual(set(names), set(pr.load_keys(self.p("keys.json"))), "同時に足しても 1 つも消えない")
        self.assertEqual(sorted(os.listdir(self.d.name)), ["keys.json", "own-devices.json"], ".tmp が残らない")
        self.assertEqual(set(names), pr.own_names(pr.load_keys(self.p("keys.json")), cfg={}, kpath=self.p("keys.json")), "同時に足しても印も消えない")

    def test_tmp_name_has_pid(self):
        seen = []
        real = os.replace
        with mock.patch.object(os, "replace", lambda a, b: (seen.append(a), real(a, b))[1]):
            self.add()
        self.assertIn(".%d." % os.getpid(), os.path.basename(seen[0]))

    def test_del_checks_after_write(self):
        self.add()
        with mock.patch.object(pr, "save_keys", lambda keys, path=None: None):   # 書いたつもりで書けていない
            with self.assertRaises(SystemExit):
                pr.pcclient_del("pc-alpha", kpath=self.p("keys.json"))
        self.assertIn("pc-alpha", pr.load_keys(self.p("keys.json")))

    def test_only_lan_or_only_ts(self):
        with mock.patch.object(pr, "probe", lambda r=None: []):
            d = json.loads(self.add(ts_addr=None))
            self.assertEqual(d["addrs"], ["192.0.2.22"])
            d = json.loads(self.add("pc2", pc_addr="192.0.2.22", ts_addr="100.64.0.102"))
            self.assertEqual(len(d["addrs"]), 2)

    def test_unknown_kind_is_plain(self):
        with open(self.p("keys.json"), "w", encoding="utf-8") as f:
            json.dump({"a": {"key": PHONE.hex(), "kind": "admin"}, "b": {"key": PHONE.hex(), "kind": "pc"}}, f)
        keys = pr.load_keys(self.p("keys.json"))
        self.assertEqual((keys["a"].kind, keys["b"].kind), (None, "pc"))


class PcCliTest(TmpCase):
    def run_cli(self, *argv):
        out, err = io.StringIO(), io.StringIO()
        old = os.environ.get("PC_REMOTE_HOME")
        os.environ["PC_REMOTE_HOME"] = self.d.name
        try:
            with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err), \
                    mock.patch.object(pr, "ensure_cert", lambda: PIN), mock.patch.object(pr, "probe", lambda r=None: []), \
                    mock.patch.object(pr, "pc_wifi_addr", lambda r, prefix=None: "192.0.2.22"):
                rc = pr.main(list(argv))
        finally:
            if old is None:
                os.environ.pop("PC_REMOTE_HOME", None)
            else:
                os.environ["PC_REMOTE_HOME"] = old
        return rc, out.getvalue(), err.getvalue()

    def test_add_prints_one_json_line_and_del(self):
        kp = self.p("keys.json")
        pr.save_keys({"x7pro": pr.Entry(PHONE, None, None, None)}, kp)
        rc, out, err = self.run_cli("pcclient-add", "pc-alpha", "--host", "pc-alpha", "--ts-addr", "100.64.0.102")
        self.assertEqual(rc, 0)
        self.assertEqual(len(out.splitlines()), 1)
        d = json.loads(out)
        self.assertEqual(d["addrs"], ["192.0.2.22", "100.64.0.102"])
        self.assertNotIn(d["key"], err, "案内（標準エラー）にも鍵は出さない")
        self.assertNotIn(d["key"], "\n".join(self.logs))
        _, lst, _ = self.run_cli("list")
        self.assertIn("pc-alpha", lst)
        self.assertEqual([ln for ln in lst.splitlines() if "[PC 版]" in ln][0].split()[0], "pc-alpha")
        self.assertNotIn("[PC 版]", [ln for ln in lst.splitlines() if ln.startswith("x7pro")][0])
        with self.assertRaises(SystemExit):
            self.run_cli("pcclient-add", "pc-alpha", "--host", "pc-alpha")
        with self.assertRaises(SystemExit), mock.patch.object(pr, "pc_admin_refuse", lambda: "ssh"):   # ssh・管からは PC 版の鍵に付けない
            self.run_cli("admin", "pc-alpha", "on")
        self.assertFalse(pr.load_keys(kp)["pc-alpha"].admin)
        rc, _, _ = self.run_cli("admin", "pc-alpha", "off")   # 外すのはよい
        self.assertEqual(rc, 0)
        rc, out, err = self.run_cli("pcclient-del", "pc-alpha")
        self.assertEqual(rc, 0)
        self.assertNotIn("pc-alpha", pr.load_keys(kp))
        self.assertIn("x7pro", pr.load_keys(kp))
        with self.assertRaises(SystemExit):   # もう無い
            self.run_cli("pcclient-del", "pc-alpha")
        with self.assertRaises(SystemExit):   # スマホの鍵は pcclient-del では消えない
            self.run_cli("pcclient-del", "x7pro")
        self.assertIn("x7pro", pr.load_keys(kp))


class PcAdminTest(PcCliTest):
    """PC 版の鍵にも admin（効くのはターミナルだけ）。付けるのはその PC の上で人が打つ時だけ・名前の打ち直し・付けたら チャットへ一言。"""

    class Tty:
        def __init__(self, tty):
            self.tty = tty

        def isatty(self):
            return self.tty

    def setUp(self):
        super().setUp()
        self.kp = self.p("keys.json")
        pr.save_keys({"x7pro": pr.Entry(PHONE, None, None, None)}, self.kp)
        self.run_cli("pcclient-add", "pc-alpha", "--guest", "--host", "pc-alpha")   # 自分の端末でない PC 版の鍵
        self.sent = []
        p = mock.patch.object(pr, "notify_now", lambda kind, **kw: self.sent.append((kind, kw)) or True)
        p.start()
        self.addCleanup(p.stop)
        self.chat_ok = True   # チャットへ送れる見込み（本物の webhook は見ない）
        p = mock.patch.object(pr.Notifier, "can_slack", lambda n: self.chat_ok)
        p.start()
        self.addCleanup(p.stop)

    def test_refuse_place(self):
        self.assertIsNone(pr.pc_admin_refuse(env={}, console=True), "その PC の殻で人が打つ時だけ付けられる")
        self.assertIn("ssh", pr.pc_admin_refuse(env={"SSH_CONNECTION": "10.0.0.1 5 10.0.0.2 22"}, console=True))
        self.assertIn("ssh", pr.pc_admin_refuse(env={"SSH_TTY": "/dev/pts/1"}, console=True))
        self.assertIsNotNone(pr.pc_admin_refuse(env={}, console=False), "管・台本・NUL からは付けない")
        if sys.platform != "win32":   # Windows でない時は isatty で決める
            self.assertTrue(pr.stdin_is_console(self.Tty(True)))
            self.assertFalse(pr.stdin_is_console(self.Tty(False)))
            self.assertFalse(pr.stdin_is_console(object()), "isatty の無い物も断る")

    def child_refuse(self, **kw):
        """本物の子のプロセスで pc_admin_refuse を呼び、(isatty, 断る訳) を返す（ssh の印は外す）。"""
        env = {k: v for k, v in os.environ.items() if k not in ("SSH_CONNECTION", "SSH_CLIENT", "SSH_TTY")}
        env["PYTHONUTF8"] = "1"
        code = ("import json, sys; sys.path.insert(0, sys.argv[1]); import pc_remote as pr; "
                "print(json.dumps([sys.stdin.isatty(), pr.pc_admin_refuse()]))")
        r = subprocess.run([sys.executable, "-c", code, os.path.dirname(os.path.abspath(__file__))], env=env,
                           capture_output=True, timeout=120, **kw)
        self.assertEqual(r.returncode, 0, r.stderr.decode("utf-8", "replace")[-2000:])
        return json.loads(r.stdout.decode("utf-8").strip().splitlines()[-1])

    @unittest.skipUnless(sys.platform == "win32", "Windows の NUL の isatty の罠")
    def test_nul_stdin_child_is_refused(self):
        """標準入力が NUL（`< NUL`・DEVNULL）の本物の子は断る（isatty は True でも GetConsoleMode が通らない）。"""
        isatty, why = self.child_refuse(stdin=subprocess.DEVNULL)
        self.assertTrue(isatty, "Windows では NUL の isatty が True（だから isatty では決めない）")
        self.assertIsNotNone(why, "NUL からは付けない")
        _, why = self.child_refuse(stdin=subprocess.PIPE)
        self.assertIsNotNone(why, "管からも付けない")

    @unittest.skipUnless(sys.platform == "win32", "Windows の殻（コンソール）")
    def test_console_child_is_allowed(self):
        """本物の殻（新しいコンソール・ウィンドウは隠す）の標準入力なら付けてよい（GetConsoleMode が通る）。"""
        out = self.p("child.json")
        env = {k: v for k, v in os.environ.items() if k not in ("SSH_CONNECTION", "SSH_CLIENT", "SSH_TTY")}
        code = ("import json, sys; sys.path.insert(0, sys.argv[1]); import pc_remote as pr; "
                "open(sys.argv[2], 'w', encoding='utf-8').write(json.dumps(pr.pc_admin_refuse()))")
        si = subprocess.STARTUPINFO()
        si.dwFlags |= subprocess.STARTF_USESHOWWINDOW
        si.wShowWindow = 0   # SW_HIDE
        r = subprocess.run([sys.executable, "-c", code, os.path.dirname(os.path.abspath(__file__)), out], env=env, timeout=120,
                           creationflags=subprocess.CREATE_NEW_CONSOLE, startupinfo=si)
        self.assertEqual(r.returncode, 0)
        with open(out, encoding="utf-8") as f:
            self.assertIsNone(json.load(f), "殻で人が打つ形は通す")

    def test_refused_without_chat_unless_no_notify(self):
        """チャットへ送れない時は付けない。--no-notify なら訳を出して付ける（知らせは送らない）。"""
        self.chat_ok = False
        with self.assertRaises(SystemExit) as cm, mock.patch.object(pr, "pc_admin_refuse", lambda: None), \
                mock.patch("builtins.input", lambda: "pc-alpha"):
            self.run_cli("admin", "pc-alpha", "on")
        self.assertIn("--no-notify", str(cm.exception))
        self.assertFalse(pr.load_keys(self.kp)["pc-alpha"].admin)
        with mock.patch.object(pr, "pc_admin_refuse", lambda: None), mock.patch("builtins.input", lambda: "pc-alpha"):
            rc, _, err = self.run_cli("admin", "pc-alpha", "on", "--no-notify")
        self.assertEqual(rc, 0)
        self.assertTrue(pr.load_keys(self.kp)["pc-alpha"].admin)
        self.assertIn("--no-notify", err, "知らせない訳を出す")
        self.assertEqual(self.sent, [], "--no-notify は送らない")
        with self.assertRaises(SystemExit), mock.patch.object(pr, "pc_admin_refuse", lambda: "ssh"):
            self.run_cli("admin", "pc-alpha", "on", "--no-notify")   # 場の判定は --no-notify でも外れない

    def test_on_by_hand_with_name_and_chat(self):
        with mock.patch.object(pr, "pc_admin_refuse", lambda: None), mock.patch("builtins.input", lambda: "pc-alpha"):
            rc, out, err = self.run_cli("admin", "pc-alpha", "on")
        self.assertEqual(rc, 0)
        self.assertTrue(pr.load_keys(self.kp)["pc-alpha"].admin)
        self.assertEqual(pr.load_keys(self.kp)["pc-alpha"].kind, "pc", "PC 版の印は残る")
        self.assertIn("ターミナル", err)
        self.assertEqual(self.sent, [("pcadmin", {"name": "pc-alpha"})], "付けたら チャットへ一言")
        rc, _, _ = self.run_cli("admin", "pc-alpha", "off")   # 外すのはどこからでもよい・知らせない
        self.assertEqual(rc, 0)
        self.assertFalse(pr.load_keys(self.kp)["pc-alpha"].admin)
        self.assertEqual(len(self.sent), 1)

    def test_own_device_no_chat_even_when_slack_is_down(self):
        """自分の端末（own）の PC 版の鍵は チャットへ知らせない＝チャットへ送れなくても付ける（M2 は自分の端末でない鍵だけ）。"""
        with mock.patch.object(pr, "pc_admin_refuse", lambda: None):
            rc, _, _ = self.run_cli("own", "pc-alpha", "on")
        self.assertEqual(rc, 0)
        self.assertEqual(self.sent, [("ownadd", {"name": "pc-alpha"})])
        self.sent.clear()
        self.chat_ok = False
        with mock.patch.object(pr, "pc_admin_refuse", lambda: None), mock.patch("builtins.input", lambda: "pc-alpha"):
            rc, _, err = self.run_cli("admin", "pc-alpha", "on")
        self.assertEqual(rc, 0)
        self.assertTrue(pr.load_keys(self.kp)["pc-alpha"].admin)
        self.assertEqual(self.sent, [], "自分の端末は チャットへ出さない")
        self.assertIn("自分の端末", err)
        self.assertTrue(any("自分の端末" in ln for ln in self.logs), "記録には 1 行")
        with self.assertRaises(SystemExit), mock.patch.object(pr, "pc_admin_refuse", lambda: "ssh"):
            self.run_cli("admin", "pc-alpha", "on")   # 場の判定は自分の端末でも外れない

    def test_not_own_still_refused_without_chat(self):
        """自分の端末でない鍵（後から足した・印を外した）は今まで通り チャットへ送れなければ付けない。"""
        with mock.patch.object(pr, "pc_admin_refuse", lambda: None):
            self.run_cli("own", "pc-alpha", "on")
        self.run_cli("own", "pc-alpha", "off")
        self.sent.clear()
        self.chat_ok = False
        with self.assertRaises(SystemExit), mock.patch.object(pr, "pc_admin_refuse", lambda: None), \
                mock.patch("builtins.input", lambda: "pc-alpha"):
            self.run_cli("admin", "pc-alpha", "on")
        self.assertFalse(pr.load_keys(self.kp)["pc-alpha"].admin)

    def test_wrong_name_or_eof_refused(self):
        def eof():
            raise EOFError
        for typed in (lambda: "pc-alph", lambda: "", eof):
            with self.assertRaises(SystemExit), mock.patch.object(pr, "pc_admin_refuse", lambda: None), mock.patch("builtins.input", typed):
                self.run_cli("admin", "pc-alpha", "on")
        self.assertFalse(pr.load_keys(self.kp)["pc-alpha"].admin)
        self.assertEqual(self.sent, [])

    def test_phone_admin_unchanged(self):
        """スマホの鍵は今まで通り（場を問わず・名前の打ち直し・知らせ無し）。"""
        with mock.patch.object(pr, "pc_admin_refuse", lambda: "ssh"):
            rc, _, _ = self.run_cli("admin", "x7pro", "on")
        self.assertEqual(rc, 0)
        self.assertTrue(pr.load_keys(self.kp)["x7pro"].admin)
        self.assertEqual(self.sent, [])

    def test_admin_full_and_keep(self):
        pc = pr.Entry(PHONE, None, None, None, True, "pc")
        phone = pr.Entry(PHONE, None, None, None, True)
        self.assertFalse(pr.admin_full(pc), "PC 版の admin は紹介状・取り消しに効かない")
        self.assertTrue(pr.admin_full(phone))
        self.assertFalse(pr.admin_full(None))
        self.assertFalse(pr.admin_full(PHONE))
        self.assertFalse(pr.keep_admin({"pc-alpha": pc}, "pc-alpha"), "同じ名前を電話で pair し直しても admin を引き継がない")
        self.assertTrue(pr.keep_admin({"x7pro": phone}, "x7pro"))


class NotifyNowTest(unittest.TestCase):
    """CLI から今すぐ 1 回だけ チャットへ（送り手は偽）。"""

    def test_notify_now_text(self):
        got = []
        ok = pr.notify_now("pcadmin", cfg={}, send=lambda lv, t, x: got.append((lv, t, x)), pc="開発", name="pc-alpha")
        self.assertTrue(ok)
        self.assertEqual(got[0][0], "warn")
        self.assertIn("pc-alpha", got[0][2])
        self.assertIn("ターミナル", got[0][2])

        def boom(*a):
            raise OSError("x")
        self.assertFalse(pr.notify_now("pcadmin", cfg={}, send=boom, pc="開発", name="pc-alpha"), "送れなくても止まらない")
        self.assertFalse(pr.notify_now("nope", cfg={}, send=boom, pc=""))


class AdminWatchTest(TmpCase):
    """keys.json を読み直して admin が増えた・PC 版の鍵に admin が付いたら知らせる（同じ変化は 1 回）。"""

    def setUp(self):
        super().setUp()
        self.kp = self.p("keys.json")
        self.keys = {"x7pro": pr.Entry(PHONE, None, None, None, True), "f7": pr.Entry(PHONE, None, None, None),
                     "pc-alpha": pr.Entry(PHONE, None, None, None, False, "pc")}
        self.events = []
        self.kc = pr.KeyCache(self.kp)
        self.save()
        watch = pr.AdminWatch(lambda kind, **kw: self.events.append((kind, kw)))
        watch(self.kc())   # serve と同じ: 今の組を基準に
        self.kc.on_load = watch

    def save(self, **change):
        for n, ent in change.items():
            self.keys[n] = ent
        pr.save_keys(self.keys, self.kp)
        st = os.stat(self.kp)
        os.utime(self.kp, ns=(st.st_atime_ns, st.st_mtime_ns + 10_000_000))   # 同じ刻みの書き換えも読み直させる

    def test_first_read_is_baseline(self):
        self.kc()
        self.assertEqual(self.events, [], "起動の時の admin は知らせない")

    def test_pc_key_gained_admin_by_direct_write(self):
        self.save(**{"pc-alpha": pr.Entry(PHONE, None, None, None, True, "pc")})   # CLI を通らない直の書き換え
        self.kc()
        self.kc()
        self.assertEqual(len(self.events), 1, "同じ変化は 1 回だけ")
        kind, kw = self.events[0]
        self.assertEqual(kind, "adminup")
        self.assertEqual(kw["name"], "pc-alpha")
        self.assertIn("Wa-Ai PC pc-alpha", kw["where"])
        self.assertIn("1 → 2", kw["where"])

    def test_count_up_then_down(self):
        self.save(f7=pr.Entry(PHONE, None, None, None, True))
        self.kc()
        self.assertEqual([k for k, _ in self.events], ["adminup"], "電話の admin でも数が増えたら知らせる")
        self.save(f7=pr.Entry(PHONE, None, None, None, False))
        self.kc()
        self.save(x7pro=pr.Entry(PHONE, None, None, None, False))
        self.kc()
        self.assertEqual(len(self.events), 1, "減った時は知らせない")

    def test_missing_file_does_not_reset(self):
        os.remove(self.kp)
        self.kc()
        self.save()
        self.kc()
        self.assertEqual(self.events, [], "消えて戻っただけ（admin は同じ）＝知らせない")

    def own_watch(self):
        """serve と同じ形: 今の鍵を基準に自分の端末を書き、own を渡した監視に付け替える。"""
        self.assertTrue(pr.own_baseline(self.kc(), cfg={}, kpath=self.kp))
        watch = pr.AdminWatch(lambda kind, **kw: self.events.append((kind, kw)), own=lambda keys: pr.own_names(keys, cfg={}, kpath=self.kp))
        watch(self.kc())
        self.kc.on_load = watch

    def test_own_device_admin_is_log_only(self):
        """自分の端末に admin が付いても チャットへ出さない（記録だけ）。"""
        self.own_watch()
        self.save(**{"pc-alpha": pr.Entry(PHONE, None, None, None, True, "pc")}, f7=pr.Entry(PHONE, None, None, None, True))
        self.kc()
        self.assertEqual(self.events, [], "自分の端末だけの増え＝知らせない")
        self.assertTrue(any("自分の端末だけ" in ln for ln in self.logs), self.logs)

    def test_not_own_admin_notifies(self):
        """後から足した鍵（自分の端末でない）に admin が付いたら知らせる。名前の欄は自分の端末でない名前だけ。"""
        self.own_watch()
        self.save(newpc=pr.Entry(bytes(range(60, 92)), None, None, None, True, "pc"), f7=pr.Entry(PHONE, None, None, None, True))
        self.kc()
        self.assertEqual(len(self.events), 1)
        kind, kw = self.events[0]
        self.assertEqual(kind, "adminup")
        self.assertEqual(kw["name"], "newpc")
        self.assertIn("Wa-Ai PC newpc", kw["where"])

    def test_replaced_key_is_not_own(self):
        """同じ名前で鍵を入れ替えた admin は自分の端末でなくなる＝知らせる（鍵の印が合わない）。"""
        self.own_watch()
        self.save(x7pro=pr.Entry(bytes(range(60, 92)), None, None, None, True))   # admin の数は同じ・鍵だけ入れ替え
        self.kc()
        self.assertEqual([(k, kw["name"]) for k, kw in self.events], [("adminup", "x7pro")])

    K2, K3 = bytes(range(60, 92)), bytes(range(100, 132))

    def carry_watch(self):
        self.assertTrue(pr.own_baseline(self.kc(), cfg={}, kpath=self.kp))
        watch = pr.AdminWatch(lambda kind, **kw: self.events.append((kind, kw)), own=lambda keys: pr.own_names(keys, cfg={}, kpath=self.kp),
                              carried=lambda: pr.carried_read(self.kp))
        watch(self.kc())
        self.kc.on_load = watch

    def repair(self, key, name="x7pro"):
        """本物の pair-commit で、同じ名前をつなぎ直す。"""
        pp = self.p("pending.json")
        pr._write_json({name: {"key": key.hex(), "addr": None, "until": 200.0}}, pp)
        pr.pair_commit(name, path=self.kp, ppath=pp, clock=lambda: 100.0)
        self.keys = pr.load_keys(self.kp)
        self.save()
        self.kc()

    def names(self):
        return [kw["name"] for _, kw in self.events]

    def test_repair_same_name_is_log_only(self):
        self.carry_watch()
        self.repair(self.K2)
        self.repair(self.K3)
        self.assertTrue(self.kc()["x7pro"].admin)
        self.assertEqual(self.events, [], "つなぎ直し＝知らせない（2 回続けても）")
        self.assertTrue(any("つなぎ直しで admin の印を引き継いだ（x7pro）" in ln for ln in self.logs), self.logs)
        with open(pr.carried_path(self.kp), encoding="utf-8") as f:
            self.assertNotIn(self.K3.hex(), f.read(), "控えに鍵は書かない")

    def test_swap_device_with_same_count_notifies(self):
        """1 台外して別の端末を足した（admin の件数は同じ）＝黙らない。つなぎ直しと同時でも、新しい方だけは知らせる。"""
        self.carry_watch()
        del self.keys["x7pro"]
        self.save(stranger=pr.Entry(self.K2, None, None, None, True))
        self.kc()
        self.assertEqual(self.names(), ["stranger"])

    def test_direct_key_swap_under_same_name_notifies(self):
        """keys.json を直に書き換えて同じ名前の鍵を差し替えた＝黙らない（前のつなぎ直しの控えが残っていても・その後でも）。"""
        self.carry_watch()
        self.save(x7pro=pr.Entry(self.K2, None, None, None, True))
        self.kc()
        self.assertEqual(self.names(), ["x7pro"])
        self.repair(self.K3)
        self.assertEqual(self.names(), ["x7pro"], "つなぎ直しは知らせない")
        self.save(x7pro=pr.Entry(bytes(range(140, 172)), None, None, None, True))
        self.kc()
        self.assertEqual(self.names(), ["x7pro", "x7pro"], "控えと違う鍵＝知らせる")

    def test_repair_and_new_admin_together_names_only_the_new_one(self):
        self.carry_watch()
        old = self.keys["x7pro"]
        new = pr.Entry(self.K2, None, None, None, True)
        pr.carried_note(self.keys, "x7pro", new, self.kp)
        self.save(x7pro=new, stranger=pr.Entry(self.K3, None, None, None, True))
        self.kc()
        self.assertEqual(self.names(), ["stranger"])
        self.assertNotEqual(old.key, new.key)

    def test_note_is_not_written_for_another_phone_or_without_admin(self):
        """通し番号の違うスマホ・admin でない鍵・初めての名前＝控えない。壊れた控え＝無いのと同じ。"""
        a = pr.Entry(PHONE, None, "SERIALA", None, True)
        for keys, new in (({"x7pro": a}, pr.Entry(self.K2, None, "SERIALB", None, True)),
                          ({"x7pro": a}, pr.Entry(self.K2, None, "SERIALA", None, False)),
                          ({}, pr.Entry(self.K2, None, "SERIALA", None, True))):
            pr.carried_note(keys, "x7pro", new, self.kp)
            self.assertEqual(pr.carried_read(self.kp), {})
        pr.carried_note({"x7pro": a}, "x7pro", pr.Entry(self.K2, None, "SERIALA", None, True), self.kp)
        self.assertEqual(list(pr.carried_read(self.kp)), ["x7pro"])
        for bad in ("{", "[]", '{"x7pro": 1}', '{"x7pro": {"from": 1, "to": "a"}}'):
            with open(pr.carried_path(self.kp), "w", encoding="utf-8") as f:
                f.write(bad)
            self.assertEqual(pr.carried_read(self.kp), {})

    def test_pc_key_turned_into_full_admin_notifies(self):
        """PC 版の鍵の admin（ターミナルだけ）から種類の印を消して全部の admin にした＝知らせる。逆（力が減る）は知らせない。"""
        pc, full = pr.Entry(self.K2, None, None, None, True, "pc"), pr.Entry(self.K2, None, None, None, True)
        self.save(**{"pc-beta": pc})
        self.kc()
        del self.events[:]
        self.save(**{"pc-beta": full})
        self.kc()
        self.assertEqual(self.names(), ["pc-beta"])
        self.save(**{"pc-beta": pc})
        self.kc()
        self.assertEqual(self.names(), ["pc-beta"])

    def test_notifier_adminup_toasts_and_throttles_by_text(self):
        sent, toasts = [], []
        n = pr.Notifier({}, send=lambda *a: sent.append(a), toast=lambda *a: toasts.append(a), clock=lambda: 100.0, pc="開発")
        n("adminup", name="pc-alpha", where="admin 1 → 2 件")
        n("adminup", name="pc-alpha", where="admin 1 → 2 件")   # 同じ文＝落とす
        n("adminup", name="charlie", where="admin 2 → 3 件")      # 別の文＝落とさない
        self.assertTrue(wait_for(lambda: len(sent) >= 2 and len(toasts) >= 2))
        time.sleep(0.1)
        self.assertEqual(len(sent), 2)
        self.assertEqual(sent[0][0], "warn")
        self.assertEqual(len(toasts), 2, "warn でもトーストを出す")


class OwnTest(PcCliTest):
    """自分の端末（config の "own_devices"・無ければ own-devices.json）。"""

    def setUp(self):
        super().setUp()
        self.kp = self.p("keys.json")
        self.keys = {"x7pro": pr.Entry(PHONE, None, None, None, True), "pc-alpha": pr.Entry(bytes(range(60, 92)), None, None, None, False, "pc")}
        pr.save_keys(self.keys, self.kp)
        self.sent = []
        for name, fake in (("notify_now", lambda kind, **kw: self.sent.append((kind, kw)) or True),
                           ("pc_admin_refuse", lambda: None)):   # その PC の殻で人が打つ形（場の判定の試験は下で差し替える）
            p = mock.patch.object(pr, name, fake)
            p.start()
            self.addCleanup(p.stop)

    def test_on_only_by_hand_off_from_anywhere_and_one_chat(self):
        """付ける（on）は admin と同じくその PC の上で人が打つ時だけ・付けたら チャットへ 1 通。外す（off）はどこからでもよい・知らせない。"""
        with mock.patch.object(pr, "pc_admin_refuse", lambda: "ssh の中からは付けられません"):
            with self.assertRaises(SystemExit) as cm:
                self.run_cli("own", "pc-alpha", "on")
            self.assertIn("ssh", str(cm.exception))
            self.assertFalse(os.path.exists(pr.own_path(self.kp)), "断った時は何も書かない")
            rc, _, _ = self.run_cli("own", "pc-alpha", "off")   # 外す向きは ssh・台本からでもよい
        self.assertEqual(rc, 0)
        self.assertEqual(self.sent, [], "外した時は知らせない")
        self.assertEqual(pr.own_names(pr.load_keys(self.kp), cfg={}, kpath=self.kp), {"x7pro"})
        rc, _, _ = self.run_cli("own", "pc-alpha", "on")
        self.assertEqual(rc, 0)
        self.assertEqual(self.sent, [("ownadd", {"name": "pc-alpha"})], "足した時だけ 1 通")
        with self.assertRaises(SystemExit):
            self.run_cli("own", "nobody", "on")
        self.assertEqual(len(self.sent), 1, "足せなかった時は送らない")

    def test_on_still_adds_when_chat_fails(self):
        with mock.patch.object(pr, "notify_now", lambda kind, **kw: False):
            rc, _, err = self.run_cli("own", "pc-alpha", "off")
            rc, _, err = self.run_cli("own", "pc-alpha", "on")
        self.assertEqual(rc, 0)
        self.assertIn("Slack", err)
        self.assertIn("pc-alpha", pr.own_names(pr.load_keys(self.kp), cfg={}, kpath=self.kp))

    def test_ownadd_text(self):
        sp = pr.NOTIFY_TEXT["ownadd"]
        self.assertEqual(sp[0], "warn")
        self.assertIn("own pc-alpha off", sp[2].format(name="pc-alpha"))

    def test_baseline_once_and_holds_no_key(self):
        self.assertTrue(pr.own_baseline(self.keys, cfg={}, kpath=self.kp))
        self.assertEqual(pr.own_names(self.keys, cfg={}, kpath=self.kp), {"x7pro", "pc-alpha"})
        self.keys["f7"] = pr.Entry(bytes(range(100, 132)), None, None, None)
        self.assertFalse(pr.own_baseline(self.keys, cfg={}, kpath=self.kp), "基準は 1 回だけ")
        self.assertEqual(pr.own_names(self.keys, cfg={}, kpath=self.kp), {"x7pro", "pc-alpha"}, "後から足した鍵は自分の端末でない")
        with open(pr.own_path(self.kp), encoding="utf-8") as f:
            text = f.read()
        for e in self.keys.values():
            self.assertNotIn(e.key.hex(), text, "鍵そのものは書かない")
        self.assertFalse(pr.own_baseline({}, cfg={}, kpath=self.p("sub/keys.json")), "鍵が無い間は基準を書かない")
        self.assertFalse(os.path.exists(self.p("sub/own-devices.json")))

    def test_registering_a_pc_makes_it_own_and_guest_does_not(self):
        """登録しただけで自分の端末（ターミナルを使える）・鍵を入れ替えても外れない・人へ渡す鍵（guest）は付けない。"""
        pr.own_baseline(self.keys, cfg={}, kpath=self.kp)
        kw = dict(pin=PIN, host="pc-alpha", kpath=self.kp, pc_addr="192.0.2.22", ts_addr=None)
        mine = lambda: pr.own_names(pr.load_keys(self.kp), cfg={}, kpath=self.kp)
        pr.pcclient_add("newpc", **kw)
        self.assertIn("newpc", mine())
        pr.pcclient_add("newpc", replace=True, **kw)
        self.assertIn("newpc", mine(), "鍵を入れ替えても自分の端末のまま")
        pr.pcclient_add("newpc", replace=True, guest=True, **kw)
        self.assertNotIn("newpc", mine())
        pr.pcclient_add("friend", guest=True, **kw)
        self.assertEqual(mine(), {"x7pro", "pc-alpha"})
        self.assertFalse(any(e.admin for n, e in pr.load_keys(self.kp).items() if n != "x7pro"), "admin は付けない")
        self.assertEqual(self.sent, [])
        # 人へ渡す鍵の印を消せない時は、鍵を出さない・足さない
        with open(pr.own_path(self.kp), "w", encoding="utf-8") as f:
            f.write("{broken")
        with self.assertRaises(SystemExit):
            pr.pcclient_add("friend2", guest=True, **kw)
        self.assertNotIn("friend2", pr.load_keys(self.kp))

    def test_old_pc_keys_become_own_once(self):
        """前の版で印の外れた PC 版の鍵を 1 回だけ自分の端末にする。スマホは触らない・後で外した物は戻さない。"""
        pr.own_baseline(self.keys, cfg={}, kpath=self.kp)
        self.keys["pc-alpha"] = pr.Entry(bytes(range(70, 102)), None, None, None, False, "pc")   # --replace で印が外れた
        self.keys["f7"] = pr.Entry(bytes(range(100, 132)), None, None, None)
        self.keys["friend"] = pr.Entry(bytes(range(110, 142)), None, None, None, False, "pc")   # 一度も自分の端末でなかった PC
        self.keys["x7pro"] = pr.Entry(bytes(range(120, 152)), None, None, None)   # スマホの鍵の入れ替え
        pr.save_keys(self.keys, self.kp)
        self.assertEqual(pr.own_pc_once(self.keys, cfg={}, kpath=self.kp), ["pc-alpha"])
        self.assertEqual(pr.own_names(self.keys, cfg={}, kpath=self.kp), {"pc-alpha"}, "電話と、印の無かった PC は触らない")
        self.run_cli("own", "pc-alpha", "off")
        self.assertEqual(pr.own_pc_once(self.keys, cfg={}, kpath=self.kp), [], "1 回だけ＝外した物を戻さない")
        self.assertNotIn("pc-alpha", pr.own_names(self.keys, cfg={}, kpath=self.kp))

    def test_old_pc_keys_leave_a_hand_written_list_alone(self):
        self.assertEqual(pr.own_pc_once(self.keys, cfg={"own_devices": []}, kpath=self.kp), [])
        self.assertFalse(os.path.exists(pr.own_path(self.kp)))

    def test_missing_or_broken_file_means_none(self):
        self.assertEqual(pr.own_names(self.keys, cfg={}, kpath=self.kp), set(), "基準が無い間は誰も自分の端末でない（今まで通り知らせる）")
        with open(pr.own_path(self.kp), "w", encoding="utf-8") as f:
            f.write("{broken")
        self.assertEqual(pr.own_names(self.keys, cfg={}, kpath=self.kp), set())
        self.assertFalse(pr.own_baseline(self.keys, cfg={}, kpath=self.kp), "壊れていても書き直さない")
        with self.assertRaises(SystemExit):
            self.run_cli("own", "x7pro", "on")

    def test_config_list_wins(self):
        pr.own_baseline(self.keys, cfg={}, kpath=self.kp)
        self.assertEqual(pr.own_names(self.keys, cfg={"own_devices": ["pc-alpha", "gone"]}, kpath=self.kp), {"pc-alpha"})
        self.assertEqual(pr.own_names(self.keys, cfg={"own_devices": []}, kpath=self.kp), set())
        self.assertFalse(pr.own_baseline(self.keys, cfg={"own_devices": []}, kpath=self.p("x/keys.json")))

    def test_cli_own_and_list(self):
        rc, out, _ = self.run_cli("own", "pc-alpha", "off")   # 基準を書いてから外す
        self.assertEqual(rc, 0)
        self.assertIn("外しました", out)
        _, lst, _ = self.run_cli("list")
        rows = {ln.split()[0]: ln for ln in lst.splitlines()}
        self.assertIn("[own]", rows["x7pro"])
        self.assertNotIn("[own]", rows["pc-alpha"])
        self.run_cli("own", "pc-alpha", "on")
        _, lst, _ = self.run_cli("list")
        self.assertIn("[own]", [ln for ln in lst.splitlines() if ln.startswith("pc-alpha")][0])
        with self.assertRaises(SystemExit):
            self.run_cli("own", "nobody", "on")
        # 同じ名前で鍵を入れ替えても自分の端末のまま（pcclient-add --replace）・人へ渡す鍵（--guest）は外れる
        self.run_cli("pcclient-add", "pc-alpha", "--replace", "--host", "pc-alpha")
        _, lst, _ = self.run_cli("list")
        self.assertIn("[own]", [ln for ln in lst.splitlines() if ln.startswith("pc-alpha")][0])
        self.run_cli("pcclient-add", "pc-alpha", "--replace", "--guest", "--host", "pc-alpha")
        _, lst, _ = self.run_cli("list")
        self.assertNotIn("[own]", [ln for ln in lst.splitlines() if ln.startswith("pc-alpha")][0])

    def test_cli_own_edits_config_list_when_present(self):
        with open(self.p("config.json"), "w", encoding="utf-8") as f:
            json.dump({"label": "開発", "own_devices": ["x7pro"]}, f)
        rc, out, _ = self.run_cli("own", "pc-alpha", "on")
        self.assertEqual(rc, 0)
        self.assertIn("own_devices", out)
        with open(self.p("config.json"), encoding="utf-8") as f:
            cfg = json.load(f)
        self.assertEqual(cfg["own_devices"], ["x7pro", "pc-alpha"])
        self.assertEqual(cfg["label"], "開発", "ほかの欄は残す")
        self.assertFalse(os.path.exists(pr.own_path(self.kp)), "config にある間はファイルを作らない")
        self.run_cli("own", "x7pro", "off")
        with open(self.p("config.json"), encoding="utf-8") as f:
            self.assertEqual(json.load(f)["own_devices"], ["pc-alpha"])


class ReadmeCliTest(unittest.TestCase):
    """pc-remote.exe はウィンドウの無い exe（console=False）＝README に `pc-remote.exe <CLI>` を書かない（pc-remote-cmd.exe で）。"""

    WINDOWLESS = {"serve", "pair-qr", "qr-win", "term-host"}   # ウィンドウの無い exe で起こす物（予定作業・サーバーが起こす子）

    def test_no_windowless_exe_cli_in_readmes(self):
        here = os.path.dirname(os.path.abspath(__file__))
        root = os.path.dirname(here)
        with open(os.path.join(here, "pc_remote.py"), encoding="utf-8") as f:
            subs = set(re.findall(r'sub\.add_parser\("([a-z][a-z0-9-]*)"', f.read()))
        cli = (subs | {"setup", "unsetup", "stop", "update"}) - self.WINDOWLESS
        self.assertIn("admin", cli)
        bad = []
        for pat in ("README.md", "*/README.md", "*/*/README.md"):
            for path in glob.glob(os.path.join(root, pat)):
                with open(path, encoding="utf-8", errors="replace") as f:
                    for i, line in enumerate(f, 1):
                        for word in re.findall(r"pc-remote\.exe[`\"']?\s+([a-z][a-z0-9-]*)", line):
                            if word in cli:
                                bad.append("%s:%d %s" % (os.path.relpath(path, root), i, word))
        self.assertEqual(bad, [], "pc-remote.exe は窓が無いので CLI は動かない＝pc-remote-cmd.exe と書く")


class PcNotifyTest(TmpCase):
    """鍵の通った PC 版の接続を知らせる（同じ端末は 10 分に 1 回）・取り消した鍵は ng key。"""

    def setUp(self):
        super().setUp()
        self.kp = self.p("keys.json")
        blob = pr.pcclient_add("pc-alpha", pin=PIN, host="pc-alpha", kpath=self.kp, pc_addr="192.0.2.22", ts_addr=None)
        self.pckey = bytes.fromhex(json.loads(blob)["key"])
        keys = pr.load_keys(self.kp)
        keys["x7pro"] = pr.Entry(PHONE, None, None, None)
        pr.save_keys(keys, self.kp)
        self.srv = pr.Server(pr.Pad(FakeInj()), port=0, keys=pr.KeyCache(self.kp), idle=5.0)
        self.srv.agents = FakeAgents()
        self.srv.notes = pr.NoteWatch(self.srv)
        self.events = []
        self.srv.notifier = lambda kind, **kw: self.events.append((kind, kw))
        self.srv.pc_notify = True   # 既定は知らせない＝この組は config "pc_notify": true の時の動きを見る
        threading.Thread(target=self.srv.serve_forever, daemon=True).start()
        self.addCleanup(self.srv.close)

    def conn(self, dev, key):
        c = Client(self.srv.port, key=key, dev=dev)
        self.addCleanup(c.close)
        return c

    def test_default_is_chat_only_first_time(self):
        # 既定（pc_notify 無し）は毎回は知らせない。
        # ただし「その名前の初めて」の 1 回だけは チャットへ（トーストなし）・印は切の間も付ける＝新しい鍵が足された時に気づける
        self.srv.pc_notify = False
        c = self.conn("pc-alpha", self.pckey)
        self.assertTrue(c.send("ping").startswith("ok"))
        self.assertEqual([k for k, _ in self.events], ["pcclient"])
        self.assertIs(self.events[0][1].get("slack_only"), True, "既定（切）の初めては チャット だけ")
        self.assertIn("pc-alpha", self.srv.pc_last)
        self.assertIn("pc-alpha", self.read_seen(), "切の間も初めての印を付ける")
        for _ in range(3):   # 2 回目から・つなぎ直しは知らせない
            c.close()
            c = self.conn("pc-alpha", self.pckey)
            self.assertTrue(c.send("ping").startswith("ok"))
        self.assertEqual(len(self.events), 1)

    def test_notify_on_first_time_has_toast(self):
        # pc_notify 入の初めては今までどおり（トースト付き＝slack_only を付けない）
        c = self.conn("pc-alpha", self.pckey)
        self.assertTrue(c.send("ping").startswith("ok"))
        self.assertEqual([k for k, _ in self.events], ["pcclient"])
        self.assertNotIn("slack_only", self.events[0][1])

    def test_notifier_chat_only_skips_toast(self):
        sent, toasts = [], []
        n = pr.Notifier({}, send=lambda lv, title, text: sent.append((lv, title, text)), toast=lambda *a: toasts.append(a))
        n("pcclient", name="pc-alpha", where="USB 127.0.0.1", slack_only=True)
        deadline = time.time() + 5
        while not sent and time.time() < deadline:
            time.sleep(0.02)
        self.assertEqual(len(sent), 1)
        self.assertIn("pc-alpha", sent[0][2])
        time.sleep(0.2)
        self.assertEqual(toasts, [], "slack_only はトーストを出さない")
        n("pcclient", name="pc-alpha", where="USB 127.0.0.1")
        deadline = time.time() + 5
        while not toasts and time.time() < deadline:
            time.sleep(0.02)
        self.assertEqual(len(toasts), 1, "slack_only でなければ今までどおりトーストも出る")

    def read_seen(self):
        with open(os.path.join(os.path.dirname(self.kp), "pc-seen.json"), encoding="utf-8") as f:
            return json.load(f)

    def seen_file(self):
        return os.path.join(os.path.dirname(self.kp), "pc-seen.json")

    def test_notified_only_the_first_time(self):
        c = self.conn("pc-alpha", self.pckey)
        self.assertTrue(c.send("ping").startswith("ok"))
        self.assertEqual([k for k, _ in self.events], ["pcclient"])
        self.assertEqual(self.events[0][1]["name"], "pc-alpha")
        self.assertIn("127.0.0.1", self.events[0][1]["where"])
        for _ in range(3):   # つなぎ直し・同じ端末の2本目＝知らせ直さない
            c.close()
            c = self.conn("pc-alpha", self.pckey)
            self.assertTrue(c.send("ping").startswith("ok"))
        self.assertEqual(len(self.events), 1)
        last = self.srv.pc_last.get("pc-alpha")
        self.assertTrue(last, "2 回目からも最後に鍵の通った時刻は更新する")
        c.close()
        c = self.conn("pc-alpha", self.pckey)
        c.send("ping")
        self.assertEqual(len(self.events), 1, "何分たっても 2 回目は知らせない")
        self.assertGreaterEqual(self.srv.pc_last["pc-alpha"], last)

    def test_seen_is_remembered_across_restart_and_holds_no_key(self):
        ent = pr.load_keys(self.kp)["pc-alpha"]
        self.srv._pc_connected("pc-alpha", ent, "wifi", "192.0.2.50")
        self.assertEqual(len(self.events), 1)
        with open(self.seen_file(), encoding="utf-8") as f:
            raw = f.read()
        d = json.loads(raw)
        self.assertEqual(list(d), ["pc-alpha"], "端末の名前と初めての時刻だけ")
        self.assertIsInstance(d["pc-alpha"], int)
        self.assertNotIn(self.pckey.hex(), raw, "鍵は書かない")
        srv2 = pr.Server(pr.Pad(FakeInj()), port=0, keys=pr.KeyCache(self.kp), idle=5.0)   # 起こし直し
        self.addCleanup(srv2.close)
        ev2 = []
        srv2.notifier = lambda kind, **kw: ev2.append(kind)
        srv2._pc_connected("pc-alpha", ent, "wifi", "192.0.2.50")
        self.assertEqual(ev2, [], "起こし直しても 2 回目は知らせない")

    def test_new_device_name_notifies_once(self):
        pr.pcclient_add("charlie", pin=PIN, host="pc-alpha", kpath=self.kp, pc_addr="192.0.2.23", ts_addr=None)
        keys = pr.load_keys(self.kp)
        self.srv._pc_connected("pc-alpha", keys["pc-alpha"], "wifi", "192.0.2.50")
        self.srv._pc_connected("charlie", keys["charlie"], "wifi", "192.0.2.51")   # 新しい端末（盗んだ鍵で足された時に気づける守り）
        self.assertEqual([kw["name"] for _, kw in self.events], ["pc-alpha", "charlie"])
        self.srv._pc_connected("charlie", keys["charlie"], "wifi", "192.0.2.51")
        self.assertEqual(len(self.events), 2)

    def test_deleted_device_is_announced_again_after_re_adding(self):
        c = self.conn("pc-alpha", self.pckey)
        self.assertTrue(c.send("ping").startswith("ok"))
        self.assertEqual(len(self.events), 1)
        self.assertTrue(pr.pcclient_del("pc-alpha", kpath=self.kp))
        self.assertNotIn("pc-alpha", self.read_seen(), "覚えからも消える")
        blob = pr.pcclient_add("pc-alpha", pin=PIN, host="pc-alpha", kpath=self.kp, pc_addr="192.0.2.22", ts_addr=None)
        key2 = bytes.fromhex(json.loads(blob)["key"])
        c2 = self.conn("pc-alpha", key2)
        self.assertTrue(c2.send("ping").startswith("ok"))
        self.assertEqual(len(self.events), 2, "入れ直したらまた 1 回知らせる")
        c2.close()
        c3 = self.conn("pc-alpha", key2)
        c3.send("ping")
        self.assertEqual(len(self.events), 2)

    def test_broken_seen_file_is_treated_as_empty(self):
        with open(self.seen_file(), "w", encoding="utf-8") as f:
            f.write("{broken")
        ent = pr.load_keys(self.kp)["pc-alpha"]
        self.srv._pc_connected("pc-alpha", ent, "wifi", "192.0.2.50")
        self.assertEqual(len(self.events), 1, "壊れていたら空として知らせ直す")
        self.assertIn("pc-alpha", self.read_seen(), "直して書き直す")
        self.srv._pc_connected("pc-alpha", ent, "wifi", "192.0.2.50")
        self.assertEqual(len(self.events), 1)
        for bad in ("[1,2]", '{"pc-alpha": "x"}', "null"):   # 形の違う中身も空として扱う（落ちない）
            with open(self.seen_file(), "w", encoding="utf-8") as f:
                f.write(bad)
            self.srv._pc_connected("pc-alpha", ent, "wifi", "192.0.2.50")
        self.assertEqual(len(self.events), 4)

    def test_unwritable_seen_file_still_notifies_and_does_not_stop(self):
        os.makedirs(self.seen_file())   # ファイルの場所がフォルダ＝書けない
        ent = pr.load_keys(self.kp)["pc-alpha"]
        self.srv._pc_connected("pc-alpha", ent, "wifi", "192.0.2.50")
        self.assertEqual(len(self.events), 1)

    def test_watcher_and_screen_together_notify_once(self):
        w = self.conn("pc-alpha", self.pckey)
        w._capsread = True
        self.assertEqual(w.send("notify 1"), "ok 1")
        s = self.conn("pc-alpha", self.pckey)
        self.assertTrue(s.send("ping").startswith("ok"))
        self.assertEqual(len(self.events), 1, "見張りと画面を同時に張っても知らせは 1 回")
        self.assertTrue(w.send("ping").startswith("ok"), "見張りは蹴られていない")

    def test_other_address_does_not_notify_again(self):
        ent = pr.load_keys(self.kp)["pc-alpha"]
        self.srv._pc_connected("pc-alpha", ent, "wifi", "192.0.2.50")
        self.srv._pc_connected("pc-alpha", ent, "wifi", "192.0.2.77")
        self.srv._pc_connected("pc-alpha", ent, "ts", "192.0.2.77")
        self.assertEqual(len(self.events), 1, "端末の名前が同じなら道・住所が違っても知らせない")
        self.assertIn("192.0.2.50", self.events[0][1]["where"])

    def test_watcher_ends_fast_when_key_is_removed_or_replaced(self):
        w = self.conn("pc-alpha", self.pckey)
        w._capsread = True
        self.assertEqual(w.send("notify 1"), "ok 1")
        pr.pcclient_del("pc-alpha", kpath=self.kp)   # スマホの revoke・pcclient-del と同じ（keys.json から消える）
        self.assertLess(self.ends_in(w), 1.0, "見張りは 1 秒ほどで終わる")
        self.assertTrue(wait_for(lambda: self.srv.watchers == {}), "見張りの表から外れる")

    def test_replace_ends_old_watcher_and_phone_revoke_ends_screen(self):
        w = self.conn("pc-alpha", self.pckey)
        w._capsread = True
        self.assertEqual(w.send("notify 1"), "ok 1")
        pr.pcclient_add("pc-alpha", replace=True, pin=PIN, host="pc-alpha", kpath=self.kp, pc_addr="192.0.2.22", ts_addr=None)
        self.assertLess(self.ends_in(w), 1.0, "鍵が替わった＝古い鍵の見張りは終わる")
        keys = pr.load_keys(self.kp)
        keys["x7pro"] = pr.Entry(PHONE, None, None, None)
        pr.save_keys(keys, self.kp)
        ph = self.conn("x7pro", PHONE)
        self.assertTrue(ph.send("ping").startswith("ok"))
        del keys["x7pro"]
        pr.save_keys(keys, self.kp)   # スマホの revoke
        self.assertLess(self.ends_in(ph), 1.0, "電話の画面の接続も終わる")

    def test_unreadable_keys_for_a_moment_does_not_cut(self):
        w = self.conn("pc-alpha", self.pckey)
        w._capsread = True
        self.assertEqual(w.send("notify 1"), "ok 1")
        keys = pr.load_keys(self.kp)
        with open(self.kp, "w", encoding="utf-8") as f:
            f.write("{broken")
        time.sleep(0.15)   # 見る間（0.2 秒）より短い＝無い判定は続けて 2 回にならない
        pr.save_keys(keys, self.kp)
        time.sleep(0.8)
        self.assertTrue(w.send("ping").startswith("ok"), "keys.json が一瞬読めなくても切らない")

    def ends_in(self, c, limit=3.0):
        """c の接続が終わる（ng か閉じる）までの秒。限りまで終わらなければ限りを返す。"""
        t0 = time.monotonic()
        c.s.settimeout(0.1)
        while time.monotonic() - t0 < limit:
            try:
                r = c.f.readline()
                if not r or r.startswith("ng"):
                    return time.monotonic() - t0
            except socket.timeout:
                continue
            except OSError:
                return time.monotonic() - t0
        return limit

    def test_phone_is_not_announced(self):
        c = self.conn("x7pro", PHONE)
        self.assertTrue(c.send("ping").startswith("ok"))
        self.assertEqual(self.events, [])

    def test_wrong_key_not_announced(self):
        c = self.conn("pc-alpha", PHONE)
        self.assertEqual(c.send("ping"), "ng key")
        self.assertEqual(self.events, [])

    def test_no_notifier_is_quiet(self):
        self.srv.notifier = None
        c = self.conn("pc-alpha", self.pckey)
        self.assertTrue(c.send("ping").startswith("ok"))

    def test_notifier_failure_does_not_stop_connection(self):
        def boom(kind, **kw):
            raise RuntimeError("secret " + self.pckey.hex())
        self.srv.notifier = boom
        c = self.conn("pc-alpha", self.pckey)
        self.assertTrue(c.send("ping").startswith("ok"))
        self.assertTrue(any("知らせを出せなかった（RuntimeError）" in m for m in self.logs))
        self.assertNotIn(self.pckey.hex(), "\n".join(self.logs))

    def test_deleted_key_is_refused(self):
        c = self.conn("pc-alpha", self.pckey)
        self.assertTrue(c.send("ping").startswith("ok"))
        self.assertTrue(pr.pcclient_del("pc-alpha", kpath=self.kp))
        self.assertEqual(c.send("ping"), "ng key", "つながっている接続も次の行で断られる")
        c2 = self.conn("pc-alpha", self.pckey)
        self.assertEqual(c2.send("ping"), "ng key")
        self.assertEqual(len(self.events), 1)

    def test_notify_text_is_plain(self):
        sent, toasts = [], []
        n = pr.Notifier({}, send=lambda *a: sent.append(a), toast=lambda *a: toasts.append(a), clock=lambda: 0.0)
        n("pcclient", name="pc-alpha", where="Tailscale 100.64.0.102")
        import time
        end = time.monotonic() + 3
        while time.monotonic() < end and not (sent and toasts):
            time.sleep(0.02)
        self.assertEqual(sent[0][0], "ok")
        self.assertEqual(sent[0][2], "Wa-Ai PC pc-alpha がつながりました（Tailscale 100.64.0.102）")
        self.assertEqual(len(toasts), 1)
        self.assertEqual(toasts[0][2:], (False,), "最前面にしない（front=False）")

    def test_quiet_toast_runs_in_its_own_thread_and_does_not_block_notices(self):
        gate = threading.Event()
        sent, threads = [], []

        def slow_toast(*a):
            threads.append(threading.current_thread().name)
            gate.wait(5)   # 60 秒のウィンドウの代わり
        n = pr.Notifier({}, send=lambda *a: sent.append(a), toast=slow_toast, clock=lambda: 0.0)
        n("pcclient", name="a", where="usb 127.0.0.1")
        n("pcclient", name="b", where="usb 127.0.0.2")
        end = time.monotonic() + 3
        while time.monotonic() < end and len(sent) < 2:
            time.sleep(0.02)
        self.assertEqual(len(sent), 2, "トーストの窓が出ている間も次の知らせの チャットは出る")
        self.assertTrue(all(t == "notify-toast" for t in threads))
        gate.set()

    def test_registered_toast_stays_front_and_inline(self):
        toasts = []
        n = pr.Notifier({}, send=lambda *a: None, toast=lambda *a: toasts.append(a), clock=lambda: 0.0)
        n("registered", name="n", model="m", by="f7", where="w")
        end = time.monotonic() + 3
        while time.monotonic() < end and not toasts:
            time.sleep(0.02)
        self.assertEqual(len(toasts[0]), 2, "紹介状の登録は今までどおり（最前面）")


class PcDelCmdTest(TmpCase):
    """スマホ（admin）から PC 版の鍵を消す pcdel・一覧の pclist（サーバー）。"""

    F7 = bytes(range(10, 42))

    def setUp(self):
        super().setUp()
        self.kp = self.p("keys.json")
        self.pckey = bytes.fromhex(json.loads(pr.pcclient_add("pc-alpha", pin=PIN, host="pc-alpha", kpath=self.kp,
                                                              pc_addr="192.0.2.22", ts_addr=None))["key"])
        self.pckey2 = bytes.fromhex(json.loads(pr.pcclient_add("charlie", pin=PIN, host="pc-alpha", kpath=self.kp,
                                                               pc_addr="192.0.2.22", ts_addr=None))["key"])
        keys = pr.load_keys(self.kp)
        keys["f7"] = pr.Entry(self.F7, None, None, None, True)
        keys["x7pro"] = pr.Entry(PHONE, None, None, None)
        pr.save_keys(keys, self.kp)
        self.srv = pr.Server(pr.Pad(FakeInj()), port=0, keys=pr.KeyCache(self.kp), idle=30.0)   # idle を長く＝蹴らなければ終わらない
        self.srv.agents = FakeAgents()
        self.srv.notes = pr.NoteWatch(self.srv)
        self.events = []
        self.srv.notifier = lambda kind, **kw: self.events.append((kind, kw))
        self.srv.pc_notify = True   # pc-seen.json の消しを見る試験があるので知らせ入りで
        threading.Thread(target=self.srv.serve_forever, daemon=True).start()
        self.addCleanup(self.srv.close)

    def conn(self, dev, key):
        c = Client(self.srv.port, key=key, dev=dev)
        self.addCleanup(c.close)
        c.s.settimeout(8)
        c.send("ping")
        return c

    def read_seen(self):
        with open(os.path.join(os.path.dirname(self.kp), "pc-seen.json"), encoding="utf-8") as f:
            return json.load(f)

    def watcher(self, dev, key):
        c = Client(self.srv.port, key=key, dev=dev)
        self.addCleanup(c.close)
        c.s.settimeout(8)
        c._capsread = True
        self.assertEqual(c.send("notify 1"), "ok 1")
        return c

    def ends_in(self, c, limit=3.0):
        t0 = time.monotonic()
        c.s.settimeout(0.1)
        while time.monotonic() - t0 < limit:
            try:
                r = c.f.readline()
                if not r or r.startswith("ng"):
                    return time.monotonic() - t0
            except socket.timeout:
                continue
            except OSError:
                return time.monotonic() - t0
        return limit

    def ask(self, c, cmd, prefix):
        c.s.sendall((c.line(cmd) + "\n").encode())
        for _ in range(60):
            r = c.f.readline().strip()
            self.assertTrue(r, "接続が閉じた")
            if r.startswith("ng"):
                return r
            body, mac = r.rsplit(" ", 1)
            self.assertEqual(pr.sign_reply(c.key, c.nonce, body), mac, r)
            if body.startswith(prefix):
                return body
        self.fail("来ない " + prefix)

    def kinds(self):
        return [k for k, _ in self.events]

    def test_caps_only_for_admin(self):
        self.assertIn(" pcdel", self.conn("f7", self.F7).caps)
        self.assertNotIn("pcdel", self.conn("x7pro", PHONE).caps)
        self.assertNotIn("pcdel", self.conn("pc-alpha", self.pckey).caps, "PC 版の鍵（admin でない）にも出さない")
        self.assertNotIn("pcdel", self.srv.caps("ble", "f7"), "BLE の道には出さない")
        self.assertNotIn("pcdel", self.srv.caps("usb", None), "名乗り前には出さない")

    def test_non_admin_refused(self):
        for who, key in (("x7pro", PHONE), ("pc-alpha", self.pckey)):
            c = self.conn(who, key)
            self.assertEqual(self.ask(c, "pcdel charlie", "pcdeled"), "pcdeled charlie noadmin")
            self.assertEqual(self.ask(c, "pclist", "pclist"), "pclist noadmin")
        self.assertIn("charlie", pr.load_keys(self.kp), "断った時は鍵は残る")
        self.assertIn("pcnonadmin", self.kinds())
        self.assertNotIn("pcdeled", self.kinds())

    def test_pc_admin_cannot_pcdel(self):
        """PC 版の鍵に admin を付けても、取り消し（pcdel・pclist）と印 pcdel は出ない（効くのはターミナルだけ）。"""
        keys = pr.load_keys(self.kp)
        keys["pc-alpha"] = keys["pc-alpha"]._replace(admin=True)
        pr.save_keys(keys, self.kp)
        c = self.conn("pc-alpha", self.pckey)
        self.assertNotIn("pcdel", c.caps)
        self.assertNotIn("vouchadm", c.caps)
        self.assertEqual(self.ask(c, "pcdel charlie", "pcdeled"), "pcdeled charlie noadmin")
        self.assertEqual(self.ask(c, "pclist", "pclist"), "pclist noadmin")
        self.assertIn("charlie", pr.load_keys(self.kp))

    def test_phone_key_and_unknown_refused(self):
        f7 = self.conn("f7", self.F7)
        self.assertEqual(self.ask(f7, "pcdel x7pro", "pcdeled"), "pcdeled x7pro notpc")
        self.assertEqual(self.ask(f7, "pcdel f7", "pcdeled"), "pcdeled f7 notpc", "admin 自身も消せない")
        self.assertEqual(self.ask(f7, "pcdel nobody", "pcdeled"), "pcdeled nobody none")
        keys = pr.load_keys(self.kp)
        self.assertTrue({"x7pro", "f7", "pc-alpha", "charlie"} <= set(keys))
        self.assertNotIn("pcdeled", self.kinds())
        self.assertEqual(self.ask(self.conn("x7pro", PHONE), "ping", "ok"), "ok 2", "電話の鍵は今までどおり通る")

    def test_bad_form_closes(self):
        f7 = self.conn("f7", self.F7)
        self.assertEqual(self.ask(f7, "pcdel Bad!", "pcdeled"), "ng form")

    def test_delete_kicks_connection_and_key_is_refused(self):
        pc = self.conn("pc-alpha", self.pckey)
        watch = self.watcher("pc-alpha", self.pckey)
        other = self.conn("charlie", self.pckey2)
        f7 = self.conn("f7", self.F7)
        self.assertEqual(len(self.srv.watchers.get("pc-alpha", ())), 1)
        self.assertEqual(self.ask(f7, "pcdel pc-alpha", "pcdeled"), "pcdeled pc-alpha ok")
        self.assertNotIn("pc-alpha", pr.load_keys(self.kp))
        self.assertIn("charlie", pr.load_keys(self.kp), "別の PC 版の鍵は残る")
        seen = self.read_seen()
        self.assertNotIn("pc-alpha", seen, "電話から消した端末も覚えから消える")
        self.assertIn("charlie", seen, "別の端末の覚えは残る")
        self.assertIn("f7", pr.load_keys(self.kp))
        # つながっていた PC 版の画面の接続も監視の接続も、蹴らなければ終わらない idle（30 秒）より前に 1 秒未満で切れる
        self.assertLess(self.ends_in(pc), 1.0, "画面の接続は 1 秒未満で切れる")
        self.assertLess(self.ends_in(watch), 1.0, "見張りの接続も 1 秒未満で切れる")
        self.assertTrue(wait_for(lambda: self.srv.watchers == {}))
        c2 = Client(self.srv.port, key=self.pckey, dev="pc-alpha")
        self.addCleanup(c2.close)
        self.assertEqual(c2.send("ping"), "ng key")
        self.assertTrue(other.send("ping").startswith("ok"), "ほかの接続は切れない")
        self.assertEqual(self.ask(f7, "pcdel pc-alpha", "pcdeled"), "pcdeled pc-alpha none", "2回目はもう無い")
        ev = [kw for k, kw in self.events if k == "pcdeled"]
        self.assertEqual(len(ev), 1)
        self.assertEqual((ev[0]["name"], ev[0]["by"]), ("pc-alpha", "f7"))

    def test_delete_from_own_device_is_log_only(self):
        """自分の端末（own）のスマホから消した時は チャットへ出さない（記録の 1 行だけ）。"""
        self.srv.own = lambda dev: dev == "f7"
        f7 = self.conn("f7", self.F7)
        self.assertEqual(self.ask(f7, "pcdel pc-alpha", "pcdeled"), "pcdeled pc-alpha ok")
        self.assertEqual([k for k in self.kinds() if k == "pcdeled"], [], "自分の端末から＝知らせない")
        self.assertTrue(any("PC 版の鍵を取り消した: pc-alpha" in ln for ln in self.logs))
        self.srv.own_toast = True
        self.assertEqual(self.ask(f7, "pcdel charlie", "pcdeled"), "pcdeled charlie ok")
        ev = [kw for k, kw in self.events if k == "pcdeled"]
        self.assertEqual(len(ev), 1)
        self.assertTrue(ev[0].get("toast_only"), "own_toast の時はトーストだけ")

    def test_deleted_notice_text(self):
        sent, toasts = [], []
        n = pr.Notifier({}, send=lambda *a: sent.append(a), toast=lambda *a: toasts.append(a), clock=lambda: 0.0)
        n("pcdeled", name="pc-alpha", by="x7pro", where="Wi-Fi")
        import time
        end = time.monotonic() + 3
        while time.monotonic() < end and not (sent and toasts):
            time.sleep(0.02)
        self.assertEqual(sent[0][0], "ok")
        self.assertEqual(sent[0][2], "Wa-Ai PC pc-alpha の鍵を取り消しました（x7pro から）")
        self.assertEqual(len(toasts), 1)

    def test_pclist_form(self):
        f7 = self.conn("f7", self.F7)
        self.assertRegex(self.ask(f7, "pclist", "pclist"), r"^pclist charlie,- pc-alpha,-$", "まだつながっていない PC 版は時刻が -")
        self.conn("pc-alpha", self.pckey)
        body = self.ask(f7, "pclist", "pclist")
        self.assertRegex(body, r"^pclist charlie,- pc-alpha,[0-9]{13}$")
        self.assertNotIn(self.pckey.hex(), body)
        self.assertNotIn("x7pro", body, "電話は載せない")
        self.assertEqual(self.ask(f7, "pcdel pc-alpha", "pcdeled"), "pcdeled pc-alpha ok")
        self.assertEqual(self.ask(f7, "pclist", "pclist"), "pclist charlie,-")
        self.assertEqual(self.ask(f7, "pcdel charlie", "pcdeled"), "pcdeled charlie ok")
        self.assertEqual(self.ask(f7, "pclist", "pclist"), "pclist -")

    def test_notifier_failure_does_not_block_delete(self):
        def boom(kind, **kw):
            raise RuntimeError("x")
        self.srv.notifier = boom
        f7 = self.conn("f7", self.F7)
        self.assertEqual(self.ask(f7, "pcdel charlie", "pcdeled"), "pcdeled charlie ok")
        self.assertNotIn("charlie", pr.load_keys(self.kp))

    def test_ble_route_refused(self):
        self.assertEqual(self.srv._pcdel("f7", "ble", "charlie"), "route")
        self.assertEqual(self.srv._pclist("f7", "ble"), "pclist route")
        self.assertIn("charlie", pr.load_keys(self.kp))

    def test_key_not_in_log(self):
        f7 = self.conn("f7", self.F7)
        self.ask(f7, "pcdel charlie", "pcdeled")
        self.assertNotIn(self.pckey2.hex(), "\n".join(self.logs))
        self.assertTrue(any("PC 版の鍵を取り消した: charlie" in m for m in self.logs))


if __name__ == "__main__":
    unittest.main()
