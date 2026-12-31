# -*- coding: utf-8 -*-
"""公開版を知らない人の PC に入れる時の守り: 普段の権限の常駐・連携した端末の一覧と通知・ゲストの鍵・AI の入力の候補の既定・
管理者のウィンドウの通知・更新の道・英語の画面・許諾の全文。

本物のサーバー・予定作業・ファイアウォール・画面の通知には触らない（全部偽物・置き場は一時の所）。
手元で（pc-remote の中で）: python -m unittest test_pc_remote_public
"""
import io
import json
import os
import sqlite3
import subprocess
import sys
import tempfile
import time
import types
import unittest
from unittest import mock

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(HERE, "installer"))
import collect_licenses  # noqa: E402
import gen_defaults  # noqa: E402
import make_task  # noqa: E402
import msg  # noqa: E402
import pc_remote as pr  # noqa: E402
import pcr_defaults as pd  # noqa: E402
import pcr_devices  # noqa: E402
import pcr_install  # noqa: E402
import pcr_update as up  # noqa: E402
import setup_pc  # noqa: E402
from test_pc_remote_site import installed, mark, public_home  # noqa: E402

WIN = sys.platform == "win32"
KEY_A, KEY_B = bytes(range(32)), bytes(range(1, 33))


def entry(key=KEY_A, kind=None):
    return pr.Entry(key, None, None, None, False, kind)


def plain():
    """ふつうに入れた公開版の台（site.json 無し）。"""
    return mock.patch.object(pd, "SITE_PRESENT", False)


def authors():
    """作り手の家の台（公開版だが site.json がある）。"""
    return mock.patch.object(pd, "SITE_PRESENT", True)


class Runner:
    """schtasks・PowerShell の偽物。level＝今の予定作業（None＝まだ無い・"highest"・"limited"）。"""

    def __init__(self, level=None):
        self.level, self.calls = level, []

    def __call__(self, cmd, **kw):
        line = " ".join(str(c) for c in cmd)
        self.calls.append(line)
        if "/query" in line and "/xml" in line:
            if self.level is None:
                return subprocess.CompletedProcess(cmd, 1, b"", b"")
            body = make_task.RUN_HIGHEST if self.level == "highest" else make_task.RUN_LIMITED
            return subprocess.CompletedProcess(cmd, 0, ("<Task>%s</Task>" % body).encode("utf-16-le"), b"")
        return subprocess.CompletedProcess(cmd, 0, "" if kw.get("text") else b"", "" if kw.get("text") else b"")


class RunLevelTest(unittest.TestCase):
    def test_task_xml_level_and_description(self):
        with mock.patch.object(pd, "FLAVOR", "public"):
            low = make_task.build("PC\\u", "C:/x/pc-remote.exe", args="serve", highest=False)
            high = make_task.build("PC\\u", "C:/x/pc-remote.exe", args="serve", highest=True)
        self.assertIn("<RunLevel>LeastPrivilege</RunLevel>", low)
        self.assertNotIn("<RunLevel>HighestAvailable</RunLevel>", low)
        self.assertIn("<RunLevel>HighestAvailable</RunLevel>", high)
        for x in (low, high):
            self.assertIn("<Description>Wa-Ai server", x)
            self.assertNotIn("<Description>pc-remote", x)
        with mock.patch.object(pd, "FLAVOR", "own"):
            own = make_task.build("PC\\u", "C:/x/pythonw.exe")
        self.assertIn("<Description>pc-remote", own)
        self.assertIn("<RunLevel>HighestAvailable</RunLevel>", own)

    def level_after_setup(self, level, **kw):
        """setup が入れる予定作業の形（True＝管理者の権限）。"""
        got = []
        with public_home(), tempfile.TemporaryDirectory() as pf, mock.patch.object(pr, "program_files", return_value=pf), \
                mock.patch("setup_pc.is_admin", return_value=True), \
                mock.patch.object(pcr_install, "_setup", lambda *a: got.append(a[-1]) or 0):
            installed(pf)
            self.assertEqual(pcr_install.setup(Runner(level), lambda s: None, user="PC\\u", **kw), 0)
        return got[0]

    @unittest.skipUnless(WIN, "Windows の道の決まりが前提（入れた exe の道）")
    def test_new_public_install_is_ordinary_rights(self):
        with plain():
            self.assertFalse(self.level_after_setup(None))

    @unittest.skipUnless(WIN, "Windows の道の決まりが前提（入れた exe の道）")
    def test_new_install_on_the_authors_pc_stays_admin(self):
        with authors():
            self.assertTrue(self.level_after_setup(None))

    @unittest.skipUnless(WIN, "Windows の道の決まりが前提（入れた exe の道）")
    def test_update_keeps_the_current_level(self):
        with plain():
            self.assertTrue(self.level_after_setup("highest"), "上書きで勝手に下がらない")
        with authors():
            self.assertFalse(self.level_after_setup("limited"), "勝手に上がらない")

    @unittest.skipUnless(WIN, "Windows の道の決まりが前提（入れた exe の道）")
    def test_choice_in_the_installer_wins(self):
        with plain():
            self.assertTrue(self.level_after_setup("limited", admin=True))
            self.assertFalse(self.level_after_setup("highest", admin=False))

    def test_command_line_flags(self):
        got = []
        with mock.patch.object(pcr_install, "setup", lambda runner, out, ask=None, admin=None: got.append(admin) or 0):
            for argv in (["setup"], ["setup", "--admin"], ["setup", "--no-admin"]):
                pcr_install.main(argv, out=lambda s: None)
        self.assertEqual(got, [None, True, False])

    @unittest.skipUnless(WIN, "Windows の道の決まりが前提（入れた exe の道）")
    def test_the_registered_task_follows_the_choice(self):
        for admin, word in ((False, "LeastPrivilege"), (True, "HighestAvailable")):
            with public_home(), tempfile.TemporaryDirectory() as pf, mock.patch.object(pr, "program_files", return_value=pf), \
                    mock.patch("setup_pc.is_admin", return_value=True), mock.patch.object(pr, "ensure_cert"), \
                    mock.patch.object(pr, "build_screencap", return_value="sc"), mock.patch.object(pr, "build_chooser", return_value="ch"), \
                    mock.patch.object(pcr_install, "secure_data_dir", return_value=True):
                installed(pf)
                outs = []
                self.assertEqual(pcr_install.setup(Runner(None), outs.append, user="PC\\u", admin=admin, wait=lambda: True,
                                                   net_runner=lambda c, **k: (0, "[]")), 0, outs)
                with open(os.path.join(pf, "pc-remote", "task-filled.xml"), encoding="utf-16") as f:
                    self.assertIn("<RunLevel>%s</RunLevel>" % word, f.read())

    def test_task_user_is_the_person_at_the_screen(self):
        """普段の利用者が別の管理者の名前で UAC を通しても、予定作業は画面の前の人の物。"""
        with mock.patch.object(pr, "env_locked", return_value=True), mock.patch.object(pcr_install, "session_user", return_value="PC\\太郎"), \
                mock.patch.object(pcr_install, "account_sid", lambda n: "S-1-5-21-1-1-1-1001"), \
                mock.patch.object(pr, "token_sid", return_value="S-1-5-21-9-9-9-500"):
            self.assertEqual(pcr_install._task_user(None, ""), "PC\\太郎")
            self.assertEqual(pcr_install._task_user(None, "PC\\old"), "PC\\old", "今の予定作業の人が先")
        with mock.patch.object(pr, "env_locked", return_value=True), mock.patch.object(pcr_install, "session_user", return_value=""), \
                mock.patch.object(pr, "token_sid", return_value="S-1-5-21-9-9-9-500"):
            self.assertEqual(pcr_install._task_user(None, ""), "S-1-5-21-9-9-9-500")


@unittest.skipUnless(WIN, "Windows の PowerShell")
class JapaneseNamesTest(unittest.TestCase):
    def test_powershell_output_is_utf8(self):
        rc, out = pr.powershell("'ネットワーク 太郎'")
        self.assertEqual((rc, out.strip()), (0, "ネットワーク 太郎"))

    def test_old_garbled_name_still_matches(self):
        """前の版は日本語の網の名前を化けたまま覚えた＝上書き更新の後も同じ網と見る。"""
        garbled = "ネットワーク".encode("oem", "replace").decode("utf-8", "replace")
        self.assertTrue(pr.same_net_name(garbled, "ネットワーク"))
        self.assertTrue(pr.same_net_name("office", "office"))
        self.assertFalse(pr.same_net_name("office", "other"))
        self.assertTrue(pr.same_network(mark("192.168.1.", garbled), {"name": "ネットワーク", "gwmac": "00-A0-DE-00-00-01"}))


class FirewallNameTest(unittest.TestCase):
    @unittest.skipUnless(WIN, "Windows の道の決まりが前提（入れた exe の道）")
    def test_public_rules_carry_the_app_name(self):
        with public_home({"wifi": mark("192.168.1.")}), mock.patch.object(pr, "program_files", return_value=r"C:\Program Files"):
            s = setup_pc.firewall_script(r"C:\Program Files\pc-remote\pc-remote.exe")
            seen = []
            pr.lan_rule_allows("192.168.1.", pr.PORT, ["x"], runner=lambda c, **k: seen.append(c[-1]) or (0, "done\n"))
        self.assertIn("-DisplayName 'Wa-Ai Wi-Fi (new)'", s)
        self.assertIn("-DisplayName 'Wa-Ai Tailscale (new)'", s)
        self.assertNotIn("New-NetFirewallRule -DisplayName 'pc-remote", s)
        self.assertIn("-DisplayName 'Wa-Ai Wi-Fi'", seen[0])
        with mock.patch.object(pd, "FLAVOR", "own"):
            self.assertEqual(setup_pc.rule_names(), ("pc-remote Tailscale", "pc-remote Wi-Fi"))


class GuestKeyTest(unittest.TestCase):
    def add(self, d, **kw):
        return pr.pcclient_add("visitor", kpath=os.path.join(d, "keys.json"), pin="a" * 64, pc_addr="192.168.1.9", ts_addr="100.64.0.9",
                               guest=True, **kw)

    def test_guest_keys_are_not_made_by_default(self):
        with public_home() as d, plain():
            with self.assertRaises(SystemExit) as cm:
                self.add(d)
            self.assertIn("この鍵でも PC を操作できます", str(cm.exception))
            self.assertFalse(os.path.exists(os.path.join(d, "keys.json")), "鍵を作らない")

    def test_guest_keys_after_opting_in(self):
        with public_home({"guest_keys": True}) as d, plain():
            self.assertIn('"dev":"visitor"', self.add(d))

    def test_authors_pc_is_as_before(self):
        with public_home() as d, authors():
            self.assertIn('"dev":"visitor"', self.add(d))

    def test_making_one_always_says_it_can_control_the_pc(self):
        out, err = io.StringIO(), io.StringIO()
        with public_home({"guest_keys": True}), plain(), mock.patch.object(pr, "pcclient_add", return_value="{}"), \
                mock.patch.object(pr, "ensure_label"), mock.patch("sys.stdout", out), mock.patch("sys.stderr", err):
            pr.main(["pcclient-add", "visitor", "--guest"])
        self.assertIn("この鍵でも PC を操作できます", err.getvalue())
        out = io.StringIO()
        with mock.patch("sys.stdout", out), self.assertRaises(SystemExit):
            pr.main(["pcclient-add", "--help"])
        self.assertIn("この鍵でも PC を操作できます", "".join(out.getvalue().split()).replace("PC", " PC "))


class AntigravityDefaultTest(unittest.TestCase):
    """公開版の初めの状態（config 無し）で Antigravity の会話が Claude・Codex と同じに一覧に出る。無い PC では何も起きない。"""

    def sources(self, home, cfg):
        env = {"APPDATA": os.path.join(home, "AppData"), "USERPROFILE": home, "HOME": home, "XDG_CONFIG_HOME": os.path.join(home, ".config")}
        with mock.patch.object(pd, "FLAVOR", "public"), mock.patch.dict(os.environ, env):
            os.environ.pop("ORCA_USER_DATA_PATH", None)
            return {type(x).__name__: x for x in pr.native_cards(cfg).sources}

    def test_on_from_the_start_but_orca_stays_off(self):
        with tempfile.TemporaryDirectory() as home:
            got = self.sources(home, {})
            self.assertEqual(sorted(got), ["AntigravityCards", "CodexCards"])
            agy = got["AntigravityCards"]
            self.assertEqual((agy.orca_dirs, agy.orca_gemini), ([], None), "Orca の中は読まない")
            self.assertEqual([os.path.basename(r) for r in agy.roots], ["antigravity", "antigravity-cli"])
            self.assertNotIn("AntigravityCards", self.sources(home, {"conv_antigravity": False}))
            self.assertTrue(self.sources(home, {"orca_say": True})["AntigravityCards"].orca_dirs)

    def test_a_conversation_is_listed(self):
        with tempfile.TemporaryDirectory() as home:
            sid = "019a0000-0000-7000-8000-000000000007"
            log = os.path.join(home, ".gemini", "antigravity", "brain", sid, ".system_generated", "logs")
            os.makedirs(log)
            with open(os.path.join(log, "transcript.jsonl"), "w", encoding="utf-8") as f:
                f.write(json.dumps({"step_index": 0, "source": "USER_EXPLICIT", "type": "USER_INPUT", "content": "hello",
                                    "created_at": "2026-12-01T00:00:00Z"}) + "\n")
            with sqlite3.connect(os.path.join(home, ".gemini", "antigravity", "conversation_summaries.db")) as db:
                db.execute("CREATE TABLE conversation_summaries (conversation_id, title, last_modified_time, parent_conversation_id, "
                           "nesting_depth, step_count)")
                db.execute("INSERT INTO conversation_summaries VALUES (?, 'trip plan', ?, '', 0, 1)",
                           (sid, time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())))
            db.close()
            agy = self.sources(home, {})["AntigravityCards"]
            cards = agy._scan()
            self.assertEqual([(c["src"], c["lid"], c["ro"]) for c in cards], [("gemini", "local_" + sid, True)])
            self.assertIn("trip plan", cards[0]["title"])

    def test_nothing_happens_without_antigravity(self):
        said = []
        with tempfile.TemporaryDirectory() as home, mock.patch.object(pr, "log", said.append):
            agy = self.sources(home, {})["AntigravityCards"]
            start = time.monotonic()
            self.assertFalse(agy.found())
            for _ in range(20):
                self.assertEqual(agy._scan(), [])
            self.assertLess(time.monotonic() - start, 2.0)
            self.assertEqual(said, [])
            self.assertEqual(os.listdir(home), [], "何も作らない")


class ShortNameTest(unittest.TestCase):
    """公開版の置き場 ~/.waai を 8.3 の短い名前（WAAI~1）で読む命令の結果も伏せる。型は置き場の名前から作る（写しの言葉の置き換えに依らない）。"""

    def pattern(self, flavor):
        with mock.patch.object(pd, "FLAVOR", flavor), mock.patch.object(pd, "DATA_DIR", None), mock.patch.object(pd, "DATA_ROOT", None), \
                mock.patch.object(pd, "SITE_GUARD_DIRS", ()):
            return pr._side_secret_re()

    def test_short_name_of_the_data_folder(self):
        rx = self.pattern("public")
        for cmd in ("type c:/users/u/waai~1/keys.json", "cd ~ && cat waai~1/cert-key.pem", "cat $home/waai~2/config.json"):
            self.assertRegex(cmd, rx)
        for cmd in ("type c:/users/u/waai-i~1/photo.jpg", "git diff head~1", "cat mywaai~1/a.txt"):
            self.assertNotRegex(cmd, rx)

    def test_follows_the_name_of_the_folder(self):
        with mock.patch.object(pd, "guard_extra_roots", lambda home=None: ("~/.example-home",)):
            self.assertRegex("cat exampl~1/keys.json", pr._side_secret_re())


class SuggestDefaultTest(unittest.TestCase):
    def test_off_for_people_who_just_installed(self):
        with mock.patch.object(pd, "FLAVOR", "public"), plain():
            self.assertEqual(pr.sug_ai_mode({}), "off")
            self.assertEqual(pr.sug_ai_mode({"sug_ai": "all"}), "all")
            self.assertEqual(pr.sug_ai_mode({"sug_ai": "own"}), "own")
            self.assertEqual(pr.sug_ai_mode({"sug_ai": "yes"}), "off")

    def test_as_before_on_the_authors_pcs(self):
        with mock.patch.object(pd, "FLAVOR", "public"), authors():
            self.assertEqual(pr.sug_ai_mode({}), "all")
        with mock.patch.object(pd, "FLAVOR", "own"):
            self.assertEqual(pr.sug_ai_mode({}), "all")


class DeviceWatchTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.path = os.path.join(self.tmp.name, "seen-devices.json")
        self.said = []

    def watch(self, **kw):
        return pr.DeviceWatch(self.path, show=lambda title, text: self.said.append(title + " " + text), **kw)

    def test_existing_devices_are_told_once_as_a_whole(self):
        """更新の前から連携していた端末は、台数をまとめて 1 回だけ知らせる（1 台ずつは出さない）。"""
        w = self.watch()
        w.start({"old": entry(), "old2": entry(KEY_B)})
        w.keys_loaded({"old": entry(), "old2": entry(KEY_B)})
        self.watch().start({"old": entry(), "old2": entry(KEY_B)})
        self.assertEqual(len(self.said), 1)
        self.assertIn("2 台", self.said[0])
        self.assertIn("連携した端末", self.said[0])

    def test_a_new_device_is_announced_once(self):
        w = self.watch()
        w.start({})   # 入れたばかり
        w.keys_loaded({"myphone": entry()})
        w.keys_loaded({"myphone": entry()})
        self.assertEqual(len(self.said), 1)
        self.assertIn("myphone", self.said[0])
        self.assertIn("連携した端末", self.said[0])
        w.keys_loaded({})   # 読めない一瞬で覚えを捨てない
        w.keys_loaded({"myphone": entry()})
        self.assertEqual(len(self.said), 1)

    def test_a_new_key_under_the_same_name_is_announced(self):
        w = self.watch()
        w.start({})
        w.keys_loaded({"pc1": entry(KEY_A, "pc")})
        w.keys_loaded({"pc1": entry(KEY_B, "pc")})
        self.assertEqual(len(self.said), 2)

    def test_added_while_the_server_was_stopped(self):
        self.watch().start({})
        self.watch().start({"added": entry(KEY_B)})
        self.assertEqual(len(self.said), 1)
        self.assertIn("added", self.said[0])

    def test_first_time_from_another_network(self):
        w = self.watch()
        w.start({})
        w.keys_loaded({"p": entry()})
        self.said.clear()
        w.connected("p", entry(), "wifi", "192.168.1.20")
        w.connected("p", entry(), "wifi", "192.168.1.31")   # 同じ網
        w.connected("p", entry(), "usb", "127.0.0.1")   # 手元に挿した物は知らせない
        self.assertEqual(self.said, [], "最初のネットワークは黙って覚える")
        w.connected("p", entry(), "ts", "100.64.0.9")
        self.assertEqual(len(self.said), 1)
        self.assertIn("Tailscale", self.said[0])
        w.connected("p", entry(), "ts", "100.64.0.10")
        w.connected("p", entry(), "wifi", "192.168.1.20")
        self.assertEqual(len(self.said), 1)

    def test_a_stolen_key_of_the_local_pc_app_is_noticed(self):
        """この PC の中の PC 版（127.0.0.1）の鍵が、別の台から Wi-Fi／Tailscale で来た最初の 1 回を見逃さない。"""
        for route, peer in (("wifi", "192.168.1.50"), ("ts", "100.64.0.9")):
            self.said.clear()
            if os.path.exists(self.path):
                os.remove(self.path)
            w = self.watch()
            w.start({})
            w.keys_loaded({"mypc": entry(KEY_A, "pc")})
            self.said.clear()
            w.connected("mypc", entry(KEY_A, "pc"), "usb", "127.0.0.1")
            w.connected("mypc", entry(KEY_A, "pc"), route, peer)
            self.assertEqual(len(self.said), 1, route)

    def test_each_notice_once_even_if_the_memo_cannot_be_written(self):
        """端末ごと・ネットワークごとに 1 回だけ（Slack へ出すのでくり返さない）。"""
        w = self.watch()
        w.start({})
        with mock.patch.object(pr, "_write_json", side_effect=OSError("x")):
            w.keys_loaded({"p": entry()})
            w.keys_loaded({"p": entry()})
        self.assertEqual(len(self.said), 1)
        w.keys_loaded({"p": entry()})   # 覚えが書けるようになった
        w.connected("p", entry(), "wifi", "192.168.1.2")
        self.said.clear()
        with mock.patch.object(pr, "_write_json", side_effect=OSError("x")):
            w.connected("p", entry(), "ts", "100.64.0.2")
            w.connected("p", entry(), "ts", "100.64.0.2")
        self.assertEqual(len(self.said), 1)

    def test_the_summary_counts_one_device_in_english(self):
        for keys, want in (({"a": entry()}, "1 device is linked"), ({"a": entry(), "b": entry(KEY_B)}, "2 devices are linked")):
            self.said.clear()
            if os.path.exists(self.path):
                os.remove(self.path)
            with mock.patch.object(msg, "ui_japanese", return_value=False):
                self.watch().start(keys)
            self.assertIn(want, self.said[0])

    def test_the_notice_always_goes_somewhere(self):
        """Slack がある台は Slack へ・送れなければ PC の画面・Slack が無い台は PC の画面。"""
        boxed, sent = [], []

        class Now:
            def __init__(self, target, **kw):
                self.target = target

            def start(self):
                self.target()

        def send(level, title, text):
            sent.append(title)

        def fail(level, title, text):
            raise OSError("x")
        with mock.patch.object(pr, "device_alert_box", lambda t, x: boxed.append(t)), mock.patch.object(pr.threading, "Thread", Now):
            pr.device_show(types.SimpleNamespace(can_slack=lambda: True, send=send))("a", "b")
            self.assertEqual((sent, boxed), (["a"], []))
            pr.device_show(types.SimpleNamespace(can_slack=lambda: True, send=fail))("c", "d")
            self.assertEqual(boxed, ["c"])
            pr.device_show(types.SimpleNamespace(can_slack=lambda: False, send=send))("e", "f")
            self.assertEqual((sent, boxed), (["a"], ["c", "e"]))

    def test_the_server_reports_connections_of_phones_too(self):
        got = []
        srv = pr.Server.__new__(pr.Server)
        srv.devwatch = types.SimpleNamespace(connected=lambda *a: got.append(a))
        srv._pc_connected("p", entry(), "ts", "100.64.0.9")
        self.assertEqual([(a[0], a[2], a[3]) for a in got], [("p", "ts", "100.64.0.9")])

    def test_serve_wires_it_for_the_public_build(self):
        with open(os.path.join(HERE, "pc_remote.py"), encoding="utf-8") as f:
            src = f.read()
        # 公開の写しは注釈を洗う＝注釈の字には頼らない
        wired = src[src.index("srv.keys.on_load = watch"):src.index("srv.pc_notify = cfg.get")]
        self.assertIn("if public_lan():", wired)
        self.assertNotIn("SLACK", wired.split("if public_lan():", 1)[1].split("srv.devwatch = ", 1)[0].split("#")[0])
        self.assertIn("srv.devwatch = DeviceWatch(show=device_show(notifier))\n", wired)
        self.assertIn("srv.devwatch.start(srv.keys())", src)
        self.assertIn("dw.keys_loaded(keys), aw(keys)", src)

    def test_the_memo_is_removed_with_keys_and_logs(self):
        self.assertIn(pr.SEEN_DEVICES, pcr_install.PURGE_FILES)


class ToastLanguageTest(unittest.TestCase):
    def test_toasts_are_english_on_an_english_windows(self):
        shown = []
        for japanese in (False, True):
            with mock.patch.object(msg, "ui_japanese", return_value=japanese):
                for kind in ("registered", "pcclient", "pcdeled", "termopen", "adminup"):
                    level, title, fmt = pr.notify_spec(kind)
                    text = title + " " + fmt.format(name="n", model="m", by="b", where="w")
                    kana = [c for c in text if "\u3040" <= c <= "\u30ff" or "\u4e00" <= c <= "\u9fff"]
                    self.assertEqual(bool(kana), japanese, text)
        with mock.patch.object(msg, "ui_japanese", return_value=False):
            n = pr.Notifier({}, send=lambda *a: None, toast=lambda t, x, front=True: shown.append(t))
            n("registered", name="n", model="m", by="b", where="w")
            n.thread.join(5) if n.thread.is_alive() and not shown else None
        import time
        end = time.time() + 5
        while not shown and time.time() < end:
            time.sleep(0.02)
        self.assertEqual(shown, ["Wa-Ai: a new phone was linked"])


class DevicesListTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.kpath = os.path.join(self.tmp.name, "keys.json")
        self.ppath = os.path.join(self.tmp.name, "phones.json")
        pr.save_keys({"myphone": entry(), "mypc": entry(KEY_B, "pc")}, self.kpath)
        with open(self.ppath, "w", encoding="utf-8") as f:
            json.dump({"myphone": {"model": "Model-1"}}, f)
        env = mock.patch.dict(os.environ, {"PC_REMOTE_HOME": self.tmp.name})
        env.start()
        self.addCleanup(env.stop)

    def test_rows_and_revoke(self):
        self.assertEqual(pcr_devices.rows(self.kpath, self.ppath), [("mypc", "pc", ""), ("myphone", "phone", "Model-1")])
        self.assertTrue(pcr_devices.revoke("mypc", self.kpath))
        self.assertTrue(pcr_devices.revoke("myphone", self.kpath))
        self.assertFalse(pcr_devices.revoke("myphone", self.kpath))
        self.assertEqual(pr.load_keys(self.kpath), {})

    def test_broken_key_file_is_not_overwritten(self):
        with open(self.kpath, "w") as f:
            f.write("{broken")
        with self.assertRaises(OSError):
            pcr_devices.revoke("mypc", self.kpath)
        with self.assertRaises(OSError):
            pcr_devices.rows(self.kpath, self.ppath)
        with open(self.kpath) as f:
            self.assertEqual(f.read(), "{broken")

    def test_window_removes_only_after_yes(self):
        import tkinter as tk
        from tkinter import messagebox   # noqa: F401
        try:
            root = tk.Tk()
        except tk.TclError:
            self.skipTest("画面が無い")
        root.withdraw()
        self.addCleanup(root.destroy)
        answers = [False, True]
        win = pcr_devices.Win(root, self.kpath, self.ppath, confirm=lambda t, x: answers.pop(0), say=self.fail)

        def buttons(w):
            out = [c for c in w.winfo_children() if isinstance(c, tk.Button) and c.cget("text") == "取り消す"]
            for c in w.winfo_children():
                out += buttons(c)
            return out

        self.assertEqual(len(buttons(win.body)), 2)
        buttons(win.body)[0].invoke()
        self.assertEqual(len(pr.load_keys(self.kpath)), 2, "いいえ")
        buttons(win.body)[0].invoke()
        self.assertEqual(sorted(pr.load_keys(self.kpath)), ["myphone"])
        self.assertEqual(len(buttons(win.body)), 1)

    def test_command_and_qr_window_button(self):
        with mock.patch.object(pcr_devices, "main", return_value=7):
            self.assertEqual(pr.main(["devices"]), 7)
        import pair_qr_win
        got = []
        pair_qr_win.open_devices(popen=lambda cmd, **kw: got.append(cmd))
        self.assertEqual(got[0][-1], "devices")


class FakeWindows:
    def __init__(self, il, own=0x2000, visible=True):
        self.level, self.mine, self.shown = il, own, visible

    def fg(self):
        return 100

    def visible(self, h):
        return self.shown

    def own_il(self):
        return self.mine

    def il(self, h):
        return self.level


class AdminWindowNoteTest(unittest.TestCase):
    def note(self, api, admin=True):
        said = []
        now = [0.0]
        n = pr.AdminWindowNote(lambda t, x: said.append(x), api=api, clock=lambda: now[0], is_admin_user=lambda: admin)
        return n, said, now

    def test_says_why_above_us_once_a_minute(self):
        for level in (0x3000, None):   # 管理者のウィンドウ（読めない時も上）
            n, said, now = self.note(FakeWindows(level))
            self.assertTrue(n.check())
            self.assertTrue(n.check())
            self.assertEqual(len(said), 1)
            self.assertIn("管理者", said[0])
            self.assertIn("管理者のウィンドウも操作する", said[0])
            now[0] = 61.0
            n.check()
            self.assertEqual(len(said), 2)

    def test_quiet_for_ordinary_windows(self):
        for api in (FakeWindows(0x2000), FakeWindows(0x3000, visible=False), FakeWindows(0x3000, own=None)):
            n, said, _ = self.note(api)
            self.assertFalse(n.check())
            self.assertEqual(said, [])

    def test_a_standard_user_is_told_once_that_it_cannot_be_controlled(self):
        n, said, now = self.note(FakeWindows(0x3000), admin=False)
        self.assertTrue(n.check())
        now[0] = 3600.0
        self.assertTrue(n.check())
        self.assertEqual(len(said), 1, "くり返さない")
        self.assertIn("この利用者は管理者でないため", said[0])
        self.assertIn("操作できません", said[0])
        self.assertNotIn("インストーラー", said[0], "選んでも効かない事を勧めない")

    @unittest.skipUnless(WIN, "Windows の権限の札")
    def test_the_administrators_group_is_read_from_this_process(self):
        out = subprocess.run([pr.sys_exe("whoami"), "/groups", "/fo", "csv"], capture_output=True, creationflags=0x08000000).stdout
        self.assertEqual(pr.user_is_administrator(), b"S-1-5-32-544" in out)

    def test_input_checks_it_but_waking_the_screen_does_not(self):
        import ctypes
        checked = []
        inj = pr.Injector.__new__(pr.Injector)
        inj.front = None
        inj.note = types.SimpleNamespace(check=lambda: checked.append(1))
        inj.INPUT = ctypes.c_int
        inj.ctypes = ctypes
        inj.send = lambda n, a, s: n
        inj.guard = types.SimpleNamespace(run=lambda call: True)
        inj._mouse = lambda *a, **k: 0
        inj.move(0, 0)
        self.assertEqual(checked, [])
        inj.move(3, 0)
        inj.button("l", True)
        self.assertEqual(len(checked), 2)


class UpdateTest(unittest.TestCase):
    INFO = {"version_code": 2000000, "version_name": "2.0.0", "sha256": "a" * 64, "size": 1, "sig": "1:x"}

    def watcher(self, answer, ran=True):
        calls = []
        w = up.Watcher(types.SimpleNamespace(active=None), fetch=lambda: (self.INFO, "http://x"),
                       get=lambda *a: self.fail("普段の権限では取らない"), ask=lambda i: answer, sched=lambda *a: self.fail("入れない"),
                       sleep=lambda s: None, log=lambda s: None, admin=lambda: False, runas=lambda a: calls.append(a) or ran)
        return w, calls

    def test_ordinary_rights_asks_then_goes_through_uac(self):
        with tempfile.TemporaryDirectory() as d, mock.patch.dict(os.environ, {"PC_REMOTE_HOME": d}):
            w, calls = self.watcher(True)
            w.once()
            self.assertEqual(calls, [["update", "--yes"]])
            w, calls = self.watcher(None)
            w.once()
            self.assertEqual(calls, [])

    def test_no_is_remembered(self):
        with tempfile.TemporaryDirectory() as d, mock.patch.dict(os.environ, {"PC_REMOTE_HOME": d}):
            w, calls = self.watcher(False)
            w.once()
            w, calls = self.watcher(True)
            w.once()
            self.assertEqual(calls, [])

    def test_the_loop_runs_without_admin_only_in_the_public_build(self):
        seen = []
        for flavor, want in (("public", True), ("own", False)):
            w = up.Watcher(types.SimpleNamespace(), sleep=lambda s: (_ for _ in ()).throw(StopIteration), log=seen.append)
            with mock.patch.object(pd, "FLAVOR", flavor), mock.patch.object(up, "is_admin", return_value=False):
                try:
                    w.loop()
                    ran = False
                except StopIteration:
                    ran = True
            self.assertEqual(ran, want, flavor)

    def test_public_update_task_runs_as_the_elevated_user(self):
        """更新がある台は update_hosts の入った site.json がある。その形を本当に読ませて、予定作業の利用者を見る。"""
        code = (
            "import io, json, os, subprocess, sys\n"
            "sys.path.insert(0, sys.argv[1])\n"
            "import pc_remote as pr, pcr_defaults as pd, pcr_install, pcr_update as up\n"
            "up.verify_file = lambda *a: True\n"
            "pr.token_sid = lambda: 'S-1-5-21-9-9-9-500'\n"
            "pcr_install.task_info = lambda runner: ('', '')\n"
            "pcr_install._task_user = lambda runner, cur: 'PC-ALPHA\\\\ordinary'\n"
            "up.schedule(os.path.join(sys.argv[2], 's.exe'), {'version_name': '2'}, runner=lambda c, **k: subprocess.CompletedProcess(c, 0))\n"
            "x = open(os.path.join(sys.argv[2], 'update-task.xml'), encoding='utf-16').read()\n"
            "print(pd.FLAVOR, bool(pd.UPDATE_BASES), pd.plain_public(), x.split('<UserId>')[1].split('<')[0])\n")
        with tempfile.TemporaryDirectory() as d:
            site = os.path.join(d, "site.json")
            with open(site, "w", encoding="utf-8") as f:
                json.dump({"update_hosts": ["http://192.168.1.10:8791"]}, f)
            env = dict(os.environ, TACT_FLAVOR="public", PC_REMOTE_SITE=site, PC_REMOTE_HOME=d, PYTHONDONTWRITEBYTECODE="1")
            r = subprocess.run([sys.executable, "-c", code, HERE, d], capture_output=True, text=True, env=env, timeout=60,
                               creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
        self.assertEqual(r.stdout.split(), ["public", "True", "False", "S-1-5-21-9-9-9-500"], r.stderr[-800:])

    def test_check_for_updates_points_at_the_releases_page(self):
        self.assertEqual(pd.RELEASES_URL, "https://github.com/koba-ai-apps/wa-ai/releases")
        said, opened = [], []
        with mock.patch.object(up, "fetch_latest", return_value=(None, up.NO_BASES)):
            self.assertEqual(up.main([], out=said.append), 0)
        self.assertIn(pd.RELEASES_URL, said[0])
        up.releases(True, ask=lambda t: False, opener=opened.append)
        self.assertEqual(opened, [], "「いいえ」なら開かない")
        up.releases(True, ask=lambda t: True, opener=opened.append)
        self.assertEqual(opened[0][-1], pd.RELEASES_URL)


class ScreenWordsTest(unittest.TestCase):
    """公開版の画面に古い名前・内向きの言葉を出さない。英語の Windows は英語。"""
    OLD = ("pc-remote", "pc_remote", "hand remote", "remote.apk", "受け口", "手元")

    def test_language_follows_windows_only_in_the_public_build(self):
        with mock.patch.object(msg, "ui_japanese", return_value=False):
            self.assertEqual(msg.L("はい", "Yes"), "Yes")
        with mock.patch.object(pd, "FLAVOR", "own"):
            self.assertTrue(msg.ui_japanese())

    def texts(self):
        said = []
        with public_home(), plain():
            pr._no_server_box()
            w = pr.DeviceWatch(os.path.join(pr.home(), "s.json"), show=lambda t, x: said.extend((t, x)))
            w.start({})
            w.keys_loaded({"p": entry()})
            w.connected("p", entry(), "wifi", "192.168.1.2")
            w.connected("p", entry(), "ts", "100.64.0.2")
            n = pr.AdminWindowNote(lambda t, x: said.extend((t, x)), api=FakeWindows(0x3000))
            n.check()
            with mock.patch.object(pr, "FROZEN", True):
                said.append(pr.lan_block_text([], [], "", ""))
                said.append(pr.lan_block_text([], [mark("192.168.1.")], "", pr.LAN_NO_RULE))
            said.append(pr.private_howto())
        return said

    def test_no_old_names(self):
        for japanese in (True, False):
            out = io.StringIO()
            with mock.patch.object(msg, "ui_japanese", return_value=japanese), mock.patch("sys.stdout", out):
                said = self.texts()
            said.append(out.getvalue())
            self.assertGreater(len(said), 8)
            for text in said:
                for word in self.OLD:
                    self.assertNotIn(word, text)
                if not japanese:
                    self.assertFalse([c for c in text if "\u3040" <= c <= "\u30ff" or "\u4e00" <= c <= "\u9fff"], text)

    def test_exe_is_shown_with_the_app_name(self):
        """タスク マネージャー・管理者の確認には版の資料の「ファイルの説明」が出る。"""
        with tempfile.TemporaryDirectory() as t:
            with mock.patch("sys.stdout", io.StringIO()):
                self.assertEqual(gen_defaults.main([t], {"TACT_FLAVOR": "public"}), 0)
            with open(os.path.join(t, "version-info.txt"), encoding="utf-8") as f:
                info = f.read()
        self.assertIn("StringStruct('FileDescription', 'Wa-Ai Server')", info)
        self.assertNotIn("hand remote", info)
        compile(info, "version-info", "eval")
        with open(os.path.join(HERE, "installer", "pc-remote.spec"), encoding="utf-8") as f:
            spec = f.read()
        self.assertIn('common["version"] = os.path.join(GEN, "version-info.txt")', spec)
        self.assertIn('"pcr_devices"', spec)


class InstallerScriptTest(unittest.TestCase):
    """iss の公開版の所（組んで動かすのは人が確かめる・ここは書いてある事）。"""

    @classmethod
    def setUpClass(cls):
        import test_pc_remote_defaults as td
        with open(os.path.join(HERE, "installer", "pc-remote.iss"), encoding="utf-8-sig") as f:
            cls.code = "\n".join(td._no_comments(td._iss_expand(f.read(), pd.render_iss_defines(dict(pd.PUBLIC_DEFAULTS)))))

    def test_admin_is_off_unless_it_already_is(self):
        self.assertIn('Name: "admin"; Description: "{cm:AdminTask}"; GroupDescription: "{cm:AdminGroup}"; Flags: unchecked', self.code)
        self.assertIn("タスク マネージャーなど、管理者のウィンドウも操作したい時だけ", self.code)
        self.assertIn("UsePreviousTasks=no", self.code)
        self.assertIn("if AdminNow then WizardSelectTasks('admin') else WizardSelectTasks('!admin')", self.code)
        self.assertIn('findstr.exe /c:"<RunLevel>HighestAvailable"', self.code)
        args = self.code[self.code.index("function SetupArgs"):self.code.index("function AdminNow")]
        self.assertIn("if WizardIsTaskSelected('admin') then\n    Result := Result + ' --admin'\n  else if not WizardSilent then", args)

    def test_names_and_languages(self):
        for s in ('Name: "en"; MessagesFile: "compiler:Default.isl"', "UninstallDisplayName={cm:ServerName} {#AppVersion}",
                  "en.ServerName=Wa-Ai Server", 'Parameters: "devices"', 'Parameters: "open-log"',
                  'Name: "{group}\\%s"' % pr.NET_SHORTCUT, 'Name: "{group}\\%s"' % pr.NET_SHORTCUT_EN):
            self.assertIn(s, self.code)
        self.assertNotIn("hand remote", self.code)
        self.assertNotIn("{%USERPROFILE}\\.waai\\pc-remote.log", self.code, "入れた管理者の記録を指さない")
        for name in set(__import__("re").findall(r"\{cm:(\w+)\}|CustomMessage\('(\w+)'\)", self.code)):
            key = name[0] or name[1]
            for lang in ("ja", "en"):
                self.assertIn("%s.%s=" % (lang, key), self.code)


@unittest.skipUnless(WIN, "Windows の cmd と findstr")
class AdminNowCommandTest(unittest.TestCase):
    """iss の「今は管理者か」の命令を本物の cmd で（schtasks の代わりにファイルを流す）。"""

    def test_only_the_run_level_element_counts(self):
        with open(os.path.join(HERE, "installer", "pc-remote.iss"), encoding="utf-8-sig") as f:
            line = [x for x in f.read().splitlines() if "findstr.exe" in x][0]
        tail = line[line.index("| findstr.exe"):line.rindex("') = 0")]
        with tempfile.TemporaryDirectory() as d:
            for body, want in (("<!-- HighestAvailable -->\n<RunLevel>LeastPrivilege</RunLevel>\n", 1),
                               ("<RunLevel>HighestAvailable</RunLevel>\n", 0)):
                with open(os.path.join(d, "t.xml"), "w", encoding="ascii") as f:
                    f.write(body)
                r = subprocess.run('"%s" /c type t.xml %s' % (pr.sys_exe("cmd"), tail), cwd=d, capture_output=True,
                                   creationflags=0x08000000)
                self.assertEqual(r.returncode, want, body)
        with open(os.path.join(HERE, "task.xml"), encoding="utf-8") as f:
            self.assertEqual(f.read().count("HighestAvailable"), 1, "注釈にこの語を書かない")


class UseNetworkFolderTest(unittest.TestCase):
    """スタートメニューの「このネットワークを使う」も、置き場がよそを指していたら管理者の権限では何も書かない。"""

    def test_wrong_folder_stops_before_writing(self):
        said, asked = [], []

        def wrong(user, out):
            raise pcr_install.WrongDataDir("置き場が利用者のホームの .waai でない")
        with public_home(), mock.patch("setup_pc.is_admin", return_value=True), \
                mock.patch.object(pcr_install, "secure_data_dir", wrong), mock.patch.object(pcr_install, "task_info", lambda r: ("", "")), \
                mock.patch.object(pcr_install, "_task_user", lambda r, c: "PC\\u"), \
                mock.patch.object(pcr_install, "choose_network", lambda *a, **k: asked.append(1) or ""):
            rc = pcr_install.use_network(Runner(), out=lambda s: None, say=said.append, net_runner=lambda c, **k: (0, "[]"))
        self.assertEqual((rc, asked, len(said)), (1, [], 1))


class LicenseTest(unittest.TestCase):
    def test_all_texts_are_collected(self):
        with tempfile.TemporaryDirectory() as base:
            os.makedirs(os.path.join(base, "Doc", "html"))
            os.makedirs(os.path.join(base, "tcl", "tk8.6"))
            page = "<h1>History and License</h1>" + "".join("<h3>%s</h3><pre>%s</pre>" % (w, "x" * 80) for w in collect_licenses.INCORPORATED)
            for path, body in ((("Doc", "html", "license.html"), page), (("LICENSE.txt",), "P" * 300),
                               (("tcl", "tk8.6", "license.terms"), "T" * 300)):
                with open(os.path.join(base, *path), "w", encoding="utf-8") as f:
                    f.write(body)
            with mock.patch.object(collect_licenses, "dist_file", lambda n, p: os.path.join(base, "LICENSE.txt")):
                got = collect_licenses.texts(base)
            self.assertEqual(sorted(got), ["Pillow-LICENSE.txt", "PyInstaller-COPYING.txt", "Python-LICENSE.txt",
                                           "Python-incorporated-software.txt", "Tcl-Tk-license.terms.txt"])
            self.assertNotIn("<", got["Python-incorporated-software.txt"])
            os.remove(os.path.join(base, "tcl", "tk8.6", "license.terms"))
            with mock.patch.object(collect_licenses, "dist_file", lambda n, p: os.path.join(base, "LICENSE.txt")), \
                    self.assertRaises(OSError):
                collect_licenses.texts(base)

    def test_an_unknown_dll_stops_the_build(self):
        with tempfile.TemporaryDirectory() as dist:
            inner = os.path.join(dist, "_internal", "PIL")
            os.makedirs(inner)
            for path in (("_internal", "python314.dll"), ("_internal", "tcl86t.dll"), ("_internal", "PIL", "_imaging.pyd")):
                open(os.path.join(dist, *path), "wb").close()
            self.assertEqual(collect_licenses.unknown_dlls(dist), [])
            open(os.path.join(dist, "_internal", "newthing.dll"), "wb").close()
            self.assertEqual(collect_licenses.unknown_dlls(dist), ["newthing.dll"])
            with mock.patch("sys.stderr", io.StringIO()):
                self.assertEqual(collect_licenses.main([dist]), 1)

    def test_build_collects_them(self):
        with open(os.path.join(HERE, "installer", "build.sh"), encoding="utf-8") as f:
            sh = f.read()
        self.assertIn("collect_licenses.py", sh)


if __name__ == "__main__":
    unittest.main()
