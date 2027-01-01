# -*- coding: utf-8 -*-
"""サーバーを exe・インストーラーにした分の試験（版・署名・更新の判断・入れる／外す手順の命令・ビルドした時の道）。

    python -m unittest pc-remote/test_pcr_install.py
ビルドした exe の確かめは installer/build.ps1 の後に: pc-remote-cmd.exe --version など。
"""
import base64
import hashlib
import io
import json
import ntpath
import os
import shutil
import subprocess
import sys
import tempfile
import threading
import unittest
from unittest import mock

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import pc_remote as pr  # noqa: E402
import pcr_install  # noqa: E402
import pcr_update as up  # noqa: E402
import release_keys  # noqa: E402

TEST_KEY = os.path.join(HERE, "testdata", "upd-test-key.pem")


def openssl():
    for p in (shutil.which("openssl"), "C:/Program Files/Git/mingw64/bin/openssl.exe"):
        if p and os.path.isfile(p):
            return p
    return None


def modulus(key):
    out = subprocess.run([openssl(), "rsa", "-in", key, "-noout", "-modulus"], capture_output=True, text=True, check=True).stdout
    return int(out.strip().split("=", 1)[1], 16)


def sign(key, data):
    with tempfile.TemporaryDirectory() as d:
        m = os.path.join(d, "m")
        with open(m, "wb") as f:
            f.write(data)
        return subprocess.run([openssl(), "dgst", "-sha256", "-sign", key, m], capture_output=True, check=True).stdout


class VersionTest(unittest.TestCase):
    def test_version_shape(self):
        self.assertIsNotNone(up.version_code(pr.VERSION), pr.VERSION)
        self.assertIn(pr.VERSION, pr.version_text())

    def test_version_code_order(self):
        self.assertEqual(up.version_code("1.66"), 1066000)
        self.assertEqual(up.version_code("1.66.1"), 1066001)
        self.assertLess(up.version_code("1.66"), up.version_code("1.67"))
        self.assertLess(up.version_code("1.99"), up.version_code("1.100"))
        for bad in ("", "1", "1.66.", "v1.66", "1.6666", None, 166):
            self.assertIsNone(up.version_code(bad), bad)

    def test_python_version_flag(self):
        r = subprocess.run([sys.executable, os.path.join(HERE, "pc_remote.py"), "--version"], capture_output=True, text=True,
                           encoding="utf-8", env=dict(os.environ, PYTHONIOENCODING="utf-8"))
        self.assertEqual(r.returncode, 0)
        self.assertIn(pr.VERSION, r.stdout)


@unittest.skipUnless(openssl(), "openssl が無い")
class SignatureTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.n = modulus(TEST_KEY)
        cls.keys = {7: cls.n}

    def info(self, **kw):
        i = {"version_code": 1067000, "version_name": "1.67", "sha256": "ab" * 32, "size": 1234}
        i.update(kw)
        return i

    def signed(self, info, kid=7):
        raw = sign(TEST_KEY, up.signed_text(info["version_code"], info["version_name"], info["sha256"], info["size"]))
        return dict(info, sig="%d:%s" % (kid, base64.b64encode(raw).decode()))

    def test_openssl_signature_passes(self):
        self.assertTrue(up.check_sig(self.signed(self.info()), self.keys))

    def test_any_changed_value_fails(self):
        good = self.signed(self.info())
        for k, v in (("version_code", 1068000), ("version_name", "1.68"), ("sha256", "cd" * 32), ("size", 1235)):
            self.assertFalse(up.check_sig(dict(good, **{k: v}), self.keys), k)

    def test_bad_sig_shapes(self):
        good = self.signed(self.info())
        kid, b64 = good["sig"].split(":")
        raw = base64.b64decode(b64)
        flip = bytes([raw[0] ^ 1]) + raw[1:]
        for s in ("", "7", "x:" + b64, "8:" + b64, "7:" + base64.b64encode(flip).decode(), "7:" + base64.b64encode(raw[1:]).decode(),
                  "7:" + base64.b64encode(b"\x00" + raw).decode(), "7:!!!", None):
            self.assertFalse(up.check_sig(dict(good, sig=s), self.keys), s)
        # s ≥ n は断る
        big = (self.n + 1).to_bytes(len(raw), "big")
        self.assertFalse(up.rsa_verify(b"x", big, self.n))

    def test_other_key_fails(self):
        self.assertFalse(up.check_sig(self.signed(self.info()), {7: release_keys.KEYS[1]}))

    def test_release_keys_match_private_keys_on_build_pc(self):
        d = os.path.join(os.path.expanduser("~"), ".own", "pc-remote-release")
        found = 0
        for kid, n in release_keys.KEYS.items():
            p = os.path.join(d, "sign-key-%d.pem" % kid)
            if os.path.isfile(p):
                found += 1
                self.assertEqual(modulus(p), n, kid)
                self.assertEqual(n.bit_length(), 3072)
        if not found:
            self.skipTest("組む台でない（秘密の鍵が無い）")


class LatestTest(unittest.TestCase):
    def raw(self, **kw):
        j = {"package": up.PKG, "version_code": 1067000, "version_name": "1.67", "sha256": "ab" * 32, "size": 10, "sig": "1:AA=="}
        j.update(kw)
        return json.dumps({k: v for k, v in j.items() if v is not None}).encode()

    def test_shape(self):
        self.assertEqual(up.parse_latest(self.raw())["version_name"], "1.67")
        for kw in ({"package": "io.github.kobaaiapps.waai"}, {"version_code": 1068000}, {"version_code": "1067000"}, {"sha256": "AB" * 32},
                   {"size": 0}, {"size": up.MAX_SIZE + 1}, {"sig": None}, {"version_name": "1.67.x"}):
            self.assertIsNone(up.parse_latest(self.raw(**kw)), kw)
        self.assertIsNone(up.parse_latest(b"not json"))
        self.assertIsNone(up.parse_latest(b"[]"))

    def opener(self, body):
        class R(io.BytesIO):
            def __enter__(s):
                return s

            def __exit__(s, *a):
                return False
        return lambda url, timeout: R(body)

    def test_fetch_rejects_unsigned_and_old(self):
        with mock.patch.object(up, "check_sig", return_value=False):
            info, why = up.fetch_latest(bases=("http://x",), opener=self.opener(self.raw()))
            self.assertIsNone(info)
            self.assertIn("署名", why)
        with mock.patch.object(up, "check_sig", return_value=True):
            cur = pr.VERSION
            info, why = up.fetch_latest(bases=("http://x",), opener=self.opener(
                self.raw(version_name=cur, version_code=up.version_code(cur))))
            self.assertIsNone(info)
            self.assertIn("新しい版はありません", why)
            info, base = up.fetch_latest(bases=("http://x",), opener=self.opener(self.raw(version_name="9.0", version_code=9000000)))
            self.assertEqual((info["version_name"], base), ("9.0", "http://x"))

    def test_fetch_falls_back_to_next_base(self):
        def op(url, timeout):
            if "bad" in url:
                raise OSError("down")
            return self.opener(self.raw(version_name="9.0", version_code=9000000))(url, timeout)
        with mock.patch.object(up, "check_sig", return_value=True):
            info, base = up.fetch_latest(bases=("http://bad", "http://good"), opener=op)
        self.assertEqual(base, "http://good")

    def test_download_checks_size_and_sha(self):
        body = b"0123456789"
        info = {"version_name": "9.0", "size": 10, "sha256": hashlib.sha256(body).hexdigest()}
        with tempfile.TemporaryDirectory() as d:
            p = up.download(info, "http://x", d, opener=self.opener(body))
            self.assertTrue(up.verify_file(p, info))
            self.assertEqual(up.download(info, "http://x", d, opener=self.opener(b"no")), p, "確かめ済みは取り直さない")
            with open(os.path.join(d, "pc-remote-setup-8.0.exe"), "wb") as f:
                f.write(b"old")
            for bad in (body + b"x", body[:-1], b"x" * 10):
                with self.assertRaises(ValueError):
                    up.download(dict(info, version_name="9.1"), "http://x", d, opener=self.opener(bad))
            self.assertEqual(sorted(x for x in os.listdir(d) if not x.endswith(".part")), ["pc-remote-setup-8.0.exe", "pc-remote-setup-9.0.exe"])
            up.download(dict(info, version_name="9.2"), "http://x", d, opener=self.opener(body))
            self.assertEqual(sorted(os.listdir(d)), ["pc-remote-setup-9.2.exe"], "前の版は残さない")


class TaskXmlTest(unittest.TestCase):
    @unittest.skipUnless(sys.platform == "win32", "Windows の道の決まりが前提（C:\\…・入れた exe の道・置き場の確かめ）")
    def test_update_task_xml(self):
        import xml.etree.ElementTree as ET
        x = up.task_xml("PC\\a&b", r"C:\Program Files\pc-remote\update\pc-remote-setup-1.67.exe")
        ns = {"t": "http://schemas.microsoft.com/windows/2004/02/mit/task"}
        root = ET.fromstring(x.encode("utf-16"))
        self.assertEqual(root.find("t:Principals/t:Principal/t:LogonType", ns).text, "S4U")
        self.assertEqual(root.find("t:Principals/t:Principal/t:UserId", ns).text, "PC\\a&b")
        args = root.find("t:Actions/t:Exec/t:Arguments", ns).text
        self.assertIn(r'set "TEMP=C:\Program Files\pc-remote\update\tmp"', args, "setup の TEMP は管理者だけが書ける所")
        self.assertIn(r'"C:\Program Files\pc-remote\update\pc-remote-setup-1.67.exe" /VERYSILENT', args)
        self.assertTrue(root.find("t:Actions/t:Exec/t:Command", ns).text.lower().endswith("cmd.exe"))

    def test_schedule_refuses_changed_file(self):
        with tempfile.TemporaryDirectory() as d:
            p = os.path.join(d, "s.exe")
            with open(p, "wb") as f:
                f.write(b"abc")
            calls = []
            ok, _ = up.schedule(p, {"size": 3, "sha256": "0" * 64, "version_name": "9"}, user="P\\u",
                                runner=lambda c, **k: calls.append(c))
            self.assertFalse(ok)
            self.assertEqual(calls, [])
            run = lambda c, **k: calls.append(c) or subprocess.CompletedProcess(c, 0)   # noqa: E731
            ok, _ = up.schedule(p, {"size": 3, "sha256": hashlib.sha256(b"abc").hexdigest(), "version_name": "9"},
                                user="P\\u", runner=run)
            self.assertTrue(ok)
            self.assertEqual([c[1:3] for c in calls], [["/create", "/tn"], ["/run", "/tn"]])
            self.assertTrue(all(ntpath.isabs(c[0]) and c[0].lower().endswith("schtasks.exe") for c in calls), "名前だけで起こさない")

    def test_main_task_args_for_exe(self):
        import xml.etree.ElementTree as ET
        import make_task
        x = make_task.build("PC\\u", r"C:\Program Files\pc-remote\pc-remote.exe", workdir=r"C:\Program Files\pc-remote", args="serve")
        ns = {"t": "http://schemas.microsoft.com/windows/2004/02/mit/task"}
        root = ET.fromstring(x.encode("utf-16"))
        self.assertEqual(root.find("t:Actions/t:Exec/t:Arguments", ns).text, "serve")
        self.assertEqual(root.find("t:Actions/t:Exec/t:WorkingDirectory", ns).text, r"C:\Program Files\pc-remote")
        # 今までの python の形は変わらない
        x = make_task.build("PC\\u", "C:/py/pythonw.exe")
        root = ET.fromstring(x.encode("utf-16"))
        self.assertEqual(root.find("t:Actions/t:Exec/t:Arguments", ns).text, '"%s" serve' % os.path.join(make_task.HERE, "pc_remote.py"))
        self.assertNotIn("__", x.split("-->", 1)[1])


class WatcherTest(unittest.TestCase):
    def setUp(self):
        self.d = tempfile.mkdtemp()
        self.env = mock.patch.dict(os.environ, {"PC_REMOTE_HOME": self.d})
        self.env.start()

    def tearDown(self):
        self.env.stop()
        shutil.rmtree(self.d, ignore_errors=True)

    def config(self, obj):
        with open(os.path.join(self.d, "config.json"), "w", encoding="utf-8") as f:
            json.dump(obj, f)

    def make(self, answers, active=None):
        info = {"version_code": 9000000, "version_name": "9.0"}
        self.asked, self.sched, self.slept, self.logs = [], [], [], []
        srv = type("S", (), {})()
        srv.active = active if active is not None else {}
        it = iter(answers)
        w = up.Watcher(srv, fetch=lambda: (info, "http://x"), get=lambda i, b: "C:/s.exe",
                       ask=lambda i: (self.asked.append(i), next(it))[1],
                       sched=lambda p, i: (self.sched.append(p), (True, "ok"))[1],
                       sleep=lambda s: (self.slept.append(s), srv.active.clear()), log=self.logs.append)
        return w

    def test_yes_schedules(self):
        self.make([True]).once()
        self.assertEqual(self.sched, ["C:/s.exe"])

    def test_no_is_remembered(self):
        w = self.make([False, True])
        w.once()
        w.once()
        self.assertEqual(len(self.asked), 1, "いいえの版はもう聞かない")
        self.assertEqual(self.sched, [])

    def test_timeout_asks_again(self):
        w = self.make([None, True])
        w.once()
        self.assertEqual(self.sched, [])
        w.once()
        self.assertEqual(self.sched, ["C:/s.exe"])

    def test_waits_while_phone_connected(self):
        w = self.make([True], active={"x7pro": object()})
        w.once()
        self.assertEqual(self.slept, [up.BUSY_S], "電話がつながっている間は聞かない")
        self.assertEqual(len(self.asked), 1)

    def test_auto_update_installs_without_asking(self):
        self.config({"auto_update": True})
        self.make([]).once()
        self.assertEqual((self.asked, self.sched, self.slept), ([], ["C:/s.exe"], []))
        i = [n for n, s in enumerate(self.logs) if "聞かずに入れます" in s]
        self.assertEqual(len(i), 1)
        self.assertLess(i[0], self.logs.index("更新: ok"), "入れる前に記録に 1 行")

    def test_auto_update_only_true(self):
        for cfg in ({}, {"auto_update": False}, {"auto_update": "true"}, {"auto_update": 1}):
            self.config(cfg)
            self.make([None]).once()
            self.assertEqual((len(self.asked), self.sched), (1, []), cfg)

    def test_auto_update_waits_while_connected(self):
        self.config({"auto_update": True})
        w = self.make([], active={"x7pro": object()})
        during = []
        w.sleep = lambda s: (during.append((s, list(self.sched))), w.srv.active.clear())
        w.once()
        self.assertEqual(during, [(up.BUSY_S, [])], "つながっている間は入れない")
        self.assertEqual((self.asked, self.sched), ([], ["C:/s.exe"]))

    def test_auto_update_once_per_version_then_asks(self):
        self.config({"auto_update": True})
        w = self.make([None])
        w.once()
        w.once()   # まだ古い版のまま＝入れ損ねた
        self.assertEqual((self.sched, len(self.asked)), (["C:/s.exe"], 1))

    def test_auto_update_retries_when_not_launched(self):
        self.config({"auto_update": True})
        w = self.make([])
        tried = []
        w.sched = lambda p, i: (tried.append(p), (False, "予定作業を入れられない"))[1]
        w.once()
        w.once()
        self.assertEqual((len(tried), self.asked), (2, []))

    def test_auto_update_keeps_no(self):
        w = self.make([False])
        w.once()
        self.config({"auto_update": True})
        w.once()
        self.assertEqual((len(self.asked), self.sched), (1, []), "いいえの版は自動でも入れない")

    def test_auto_update_keeps_signature_check(self):
        self.config({"auto_update": True})
        w = self.make([])
        w.fetch = lambda: (None, "配り口の版の署名が合わない（9.0）")
        w.get = lambda i, b: self.fail("署名の合わない版を取った")
        w.once()
        self.assertEqual((self.asked, self.sched), ([], []))

    def held_server(self, w):
        """サーバーの本物の Agents・TermHub・CliSay を持たせる（会話は偽の処理）。"""
        ag = up.pr.Agents(root=os.path.join(self.d, "agents"), which=lambda n: None)
        hub = up.pr.TermHub(opener=lambda cwd, cols, rows: None)
        w.srv.agents, w.srv.term, w.srv.clisay = ag, hub, up.pr.CliSay()
        w.srv.lock, w.srv.ka_run, w.srv.anew_busy = threading.Lock(), set(), set()
        return ag, hub

    @staticmethod
    def proc(alive=True, busy=False, perm=None, asked=None, bg=(), moved=-1e9, turn_open=False):
        return type("P", (), {"alive": alive, "busy": busy, "asked": asked, "bg": bg, "moved": moved, "turn_open": turn_open,
                              "perm_now": lambda self: perm})()

    def holds(self, w):
        """(名前, 握る → 放す関数) の並び。"""
        ag, hub = self.held_server(w)

        def term():
            hub.reserve()
            return hub.release

        def put(value):
            ag.live["t1"] = value
            return lambda: ag.live.pop("t1")

        def add(box):
            box.add("t1")
            return lambda: box.discard("t1")

        def say():
            w.srv.clisay.take("abcdef12")
            return lambda: w.srv.clisay.drop("abcdef12")

        return (("ターミナル", term),
                ("1 回ずつの係", lambda: add(ag.running)),
                ("起こしている最中", lambda: add(ag.starting)),
                ("考え中の CLI", lambda: put(self.proc(busy=True))),
                ("裏の作業が残る CLI", lambda: put(self.proc(bg=("b1",)))),
                ("直前に出力があった CLI", lambda: put(self.proc(moved=ag.mono() - up.pr.LIVE_QUIET_S + 30))),
                ("許可の答え待ち", lambda: put(self.proc(perm=("p1", "x")))),
                ("問いの答え待ち", lambda: put(self.proc(asked={1: {}}))),
                ("裏の会話へ送っている最中", say),
                ("番が開いている CLI", lambda: put(self.proc(turn_open=True))),
                ("自動で再起動の切り替え", lambda: add(w.srv.ka_run)),
                ("Codex の新しい会話を始めている", lambda: add(w.srv.anew_busy)))

    def test_auto_update_waits_while_held(self):
        self.config({"auto_update": True})
        for i in range(12):
            w = self.make([])
            name, hold = self.holds(w)[i]
            release, during = hold(), []

            def sleep(s):
                during.append((s, list(self.sched)))
                if len(during) == 3:   # 次の見回り（6 時間後）でなく BUSY_S ごとに見直して、空いた所で入る
                    release()
                self.assertLess(len(during), 10, name)
            w.sleep = sleep
            w.once()
            self.assertEqual(during, [(up.BUSY_S, [])] * 3, name)
            self.assertEqual((self.asked, self.sched), ([], ["C:/s.exe"]), name)
            os.remove(up.asked_path())
        self.assertEqual(len(self.holds(self.make([]))), 12)

    def test_auto_update_ignores_quiet_cli(self):
        self.config({"auto_update": True})
        w = self.make([])
        ag, _ = self.held_server(w)
        ag.live["idle"] = self.proc(moved=ag.mono() - up.pr.LIVE_QUIET_S - 1)   # 静かな手の空いた CLI と終わった処理は数えない
        ag.live["dead"] = self.proc(alive=False, busy=True, bg=("b1",))
        w.once()
        self.assertEqual((self.asked, self.sched, self.slept), ([], ["C:/s.exe"], []))

    def stuck_run(self, change=lambda ag, n: None):
        self.config({"auto_update": True})
        w = self.make([])
        ag, _ = self.held_server(w)
        ag.running.add("t1")
        n = []

        def sleep(s):
            n.append(s)
            change(ag, len(n))
            if len(n) == 10:
                w.srv.closed = True   # サーバーが止まる＝待ちを抜ける
            self.assertLessEqual(len(n), 10)
        w.sleep = sleep
        with mock.patch.object(up, "STUCK_S", 3 * up.BUSY_S):
            w.once()
        self.assertEqual((len(n), self.asked, self.sched), (10, [], []))
        return [s for s in self.logs if "動いたまま" in s]

    def test_auto_update_logs_stuck_once(self):
        got = self.stuck_run()
        self.assertEqual(len(got), 1)
        self.assertIn("会話 t1…", got[0])

    def test_auto_update_no_stuck_log_when_things_change(self):
        def change(ag, n):   # 2 回ごとに別の会話に入れ替わる
            ag.running.clear()
            ag.running.add("t%d" % (n // 2))
        self.assertEqual(self.stuck_run(change), [])

    def test_closed_leaves_connected_wait(self):
        w = self.make([True], active={"x7pro": object()})
        w.sleep = lambda s: setattr(w.srv, "closed", True)
        w.once()
        self.assertEqual((self.asked, self.sched), ([], []))

    def test_auto_update_checks_again_before_install(self):
        for late in ("connect", "talk"):
            self.config({"auto_update": True})
            w = self.make([])
            ag, _ = self.held_server(w)
            started, during = [], []

            def log(s, late=late, w=w, ag=ag):
                self.logs.append(s)
                if "聞かずに入れます" in s and not started:   # 確かめた後・入れる前に始まった
                    started.append(1)
                    if late == "connect":
                        w.srv.active["x7pro"] = object()
                    else:
                        ag.running.add("t1")

            def sleep(s):
                during.append(list(self.sched))
                w.srv.active.clear()
                ag.running.clear()
                self.assertLess(len(during), 5, late)
            w.log, w.sleep = log, sleep
            w.once()
            self.assertEqual(during, [[]], late)
            self.assertEqual((self.asked, self.sched), ([], ["C:/s.exe"]), late)
            os.remove(up.asked_path())

    def test_claude_background_tasks_are_kept_after_the_turn(self):
        s = up.pr.LiveClaude.__new__(up.pr.LiveClaude)
        task = {"task_id": "bzsuqeoc1", "task_type": "local_bash", "description": "x"}   # claude 2.1.354 の形
        s.on({"type": "system", "subtype": "background_tasks_changed", "tasks": [task]})
        self.assertEqual(s.bg, ("bzsuqeoc1",))
        s.on({"type": "system", "subtype": "task_notification", "task_id": "bzsuqeoc1", "status": "completed"})
        self.assertEqual(s.bg, ("bzsuqeoc1",), "丸ごとの一覧だけで決める")
        s.on({"type": "system", "subtype": "background_tasks_changed", "tasks": []})
        self.assertEqual(s.bg, ())

    def test_claude_self_started_turn_is_held_while_silent(self):
        self.config({"auto_update": True})
        w = self.make([])
        ag, _ = self.held_server(w)
        s = up.pr.LiveClaude.__new__(up.pr.LiveClaude)
        s.ag, s.tid, s.alive, s.moved, s.inj, s.stopping, s.win_first = ag, "t1", True, -1e9, [], False, True
        s.busy, s.asked, s.perms = False, None, {}
        s.done = s._sug_turn_end = lambda err: None
        ag.live["t1"] = s
        s.on({"type": "system", "subtype": "init"})   # CLI が自分で始めた番（busy は立たない・長く無言）
        self.assertFalse(s.busy)
        during = []

        def sleep(sec):
            during.append(list(self.sched))
            s.on({"type": "result", "subtype": "success"})
            self.assertLess(len(during), 5)
        w.sleep = sleep
        w.once()
        self.assertEqual((during, self.asked, self.sched), ([[]], [], ["C:/s.exe"]))

    def refetch_run(self, *answers, hold=0):
        """配布サーバーの答えを順に返す（"9.0" 等＝その版・None＝取れない）。→ (呼んだ回数, 寝た時の入れた物の並び)。"""
        self.config({"auto_update": True})
        w = self.make([])
        ag, _ = self.held_server(w)
        if hold:
            ag.running.add("t1")
        left, calls, during = list(answers), [], []

        def fetch():
            calls.append(1)
            a = left.pop(0)
            if a is None:
                return None, "配り口に届かない"
            name, sha = a if isinstance(a, tuple) else (a, "a" * 64)
            return {"version_code": int(name.replace(".", "")) * 100000, "version_name": name, "sha256": sha}, "http://x"

        def sleep(sec):
            during.append(list(self.sched))
            if len(during) == hold:
                ag.running.clear()
            self.assertLess(len(during), 10)
        w.fetch, w.sleep = fetch, sleep
        w.get = lambda i, b: "C:/%s-%s.exe" % (i["version_name"], i["sha256"][0])
        w.once()
        self.assertEqual(left, [])
        self.assertEqual(self.asked, [])
        return len(calls), during

    def test_auto_update_refetches_before_install(self):
        self.assertEqual(self.refetch_run("9.0", "9.0"), (2, []))
        self.assertEqual(self.sched, ["C:/9.0-a.exe"])

    def test_auto_update_follows_replaced_version(self):
        for later in ("9.1", ("9.0", "b" * 64)):   # 版が上がった・同じ番号で中身が差し替わった
            self.assertEqual(self.refetch_run("9.0", later, later, later), (4, [[]]), later)
            name, sha = later if isinstance(later, tuple) else (later, "a")
            self.assertEqual(self.sched, ["C:/%s-%s.exe" % (name, sha[0])], later)
            os.remove(up.asked_path())

    def test_auto_update_skips_withdrawn_version(self):
        self.assertEqual(self.refetch_run("9.0", None, None), (3, [[]]))
        self.assertEqual(self.sched, [])

    def test_auto_update_retries_when_refetch_fails(self):
        self.assertEqual(self.refetch_run("9.0", None, "9.0", "9.0"), (4, [[]]))
        self.assertEqual(self.sched, ["C:/9.0-a.exe"])

    def test_auto_update_refetches_only_when_free(self):
        calls, during = self.refetch_run("9.0", "9.0", hold=3)
        self.assertEqual((calls, len(during), self.sched), (2, 3, ["C:/9.0-a.exe"]), "待つ間は配り口を見ない")

    def test_yes_path_ignores_held(self):
        w = self.make([True])
        ag, hub = self.held_server(w)
        ag.running.add("t1")
        ag.live["t2"] = self.proc(bg=("b1",))
        w.srv.clisay.take("abcdef12")
        hub.reserve()
        w.once()
        self.assertEqual((len(self.asked), self.sched), (1, ["C:/s.exe"]), "人の「はい」は今まで通り")

    def test_same_reason_logged_once(self):
        srv = type("S", (), {"active": {}})()
        logs = []
        w = up.Watcher(srv, fetch=lambda: (None, "新しい版はありません"), log=logs.append)
        w.once()
        w.once()
        self.assertEqual(len(logs), 1)


class EnvNotTrustedTest(unittest.TestCase):
    """入れた所・System32 は環境変数から決めない（利用者の HKCU\\Environment で管理者の行き先を替えさせない）。"""

    @unittest.skipUnless(sys.platform == "win32", "Windows だけ")
    def test_env_does_not_move_install_dir(self):
        real = pr.install_dir(), pr.system_dir(), pr.csc_path()
        with mock.patch.dict(os.environ, {"ProgramW6432": r"C:\Users\x\evil", "ProgramFiles": r"C:\Users\x\evil",
                                          "SystemRoot": r"C:\Users\x\win", "WINDIR": r"C:\Users\x\win"}):
            self.assertEqual((pr.install_dir(), pr.system_dir(), pr.csc_path()), real)
            self.assertTrue(up.task_xml("P\\u", r"C:\Program Files\pc-remote\update\s.exe").count(pr.sys_exe("cmd")))
        self.assertTrue(pr.sys_exe("powershell").lower().endswith(r"\windowspowershell\v1.0\powershell.exe"))

    def test_test_key_is_not_a_release_key(self):
        if not openssl():
            self.skipTest("openssl が無い")
        self.assertNotIn(modulus(TEST_KEY), release_keys.KEYS.values())


class EntryTest(unittest.TestCase):
    def test_dispatch_and_crash_log(self):
        import pcr_entry
        with mock.patch("pc_remote.main", return_value=7) as m:
            self.assertEqual(pcr_entry.run(["list"]), 7)
            m.assert_called_once_with(["list"])
        with mock.patch("pcr_install.main", return_value=0) as m:
            pcr_entry.run(["unsetup"])
            m.assert_called_once_with(["unsetup"])
        logs = []
        with mock.patch.object(pcr_entry, "run", side_effect=RuntimeError("boom")), mock.patch("pc_remote.log", logs.append):
            self.assertEqual(pcr_entry.main(), 1)
        self.assertIn("RuntimeError", logs[0])


class FrozenPathTest(unittest.TestCase):
    @unittest.skipUnless(sys.platform == "win32", "Windows の道の決まりが前提（C:\\…・入れた exe の道・置き場の確かめ）")
    def test_installed_exe_only(self):
        with mock.patch.object(pr, "program_files", return_value=r"C:\Program Files"):
            self.assertTrue(pr.is_installed_exe(r"C:\Program Files\pc-remote\pc-remote.exe"))
            self.assertTrue(pr.is_installed_exe("c:/program files/pc-remote/PC-REMOTE.exe"))
            for bad in (r"C:\Users\u\pc-remote.exe", r"C:\Program Files\pc-remote\x\..\..\evil\pc-remote.exe",
                        r"C:\Program Files\pc-remote\pc-remote-cmd.exe", None, ""):
                self.assertFalse(pr.is_installed_exe(bad), bad)

    @unittest.skipUnless(sys.platform == "win32", "Windows の道の決まりが前提（C:\\…・入れた exe の道・置き場の確かめ）")
    def test_firewall_allows_installed_exe(self):
        import setup_pc
        with mock.patch.object(pr, "program_files", return_value=r"C:\Program Files"):
            s = setup_pc.firewall_script(r"C:\Program Files\pc-remote\pc-remote.exe")
        self.assertIn(r"-Program 'C:\Program Files\pc-remote\pc-remote.exe'", s)
        with self.assertRaises(SystemExit):
            setup_pc.firewall_script(r"C:\Users\u\pc-remote.exe")

    @unittest.skipUnless(sys.platform == "win32", "Windows の道の決まりが前提（C:\\…・入れた exe の道・置き場の確かめ）")
    def test_frozen_child_commands(self):
        with mock.patch.object(pr, "FROZEN", True), mock.patch.object(pr.sys, "executable", r"C:\Program Files\pc-remote\pc-remote-cmd.exe"):
            self.assertEqual(pr.qr_win_cmd(), [r"C:\Program Files\pc-remote\pc-remote.exe", "qr-win"])
            self.assertEqual(pr.gui_exe(), r"C:\Program Files\pc-remote\pc-remote.exe")
        self.assertTrue(pr.qr_win_cmd()[-1].endswith("pair_qr_win.py"))

    @unittest.skipUnless(sys.platform == "win32", "Windows の道の決まりが前提（C:\\…・入れた exe の道・置き場の確かめ）")
    def test_built_dir(self):
        with mock.patch.object(pr, "program_files", return_value=r"C:\Program Files"):
            with mock.patch.object(pr, "FROZEN", True), mock.patch.object(pr.sys, "executable", r"C:\Program Files\pc-remote\pc-remote.exe"):
                self.assertEqual(pr.built_dir(), r"C:\Program Files\pc-remote\bin")
            with mock.patch.object(pr, "FROZEN", True), mock.patch.object(pr.sys, "executable", r"C:\Users\u\dist\pc-remote.exe"):
                self.assertEqual(pr.built_dir(), pr.home())
            self.assertEqual(pr.built_dir(), pr.home())

    @unittest.skipUnless(sys.platform == "win32", "Windows の道の決まりが前提（C:\\…・入れた exe の道・置き場の確かめ）")
    def test_frozen_shortcut(self):
        got = []
        with mock.patch.object(pr, "FROZEN", True), mock.patch.object(pr.sys, "executable", r"C:\P\pc-remote\pc-remote.exe"), \
                mock.patch.object(pr, "desktop_dir", return_value=r"C:\D"):
            pr.make_shortcut(runner=lambda cmd, **k: (got.append(cmd), (0, ""))[1])
        ps = got[0][-1]
        self.assertIn("$s.TargetPath = 'C:\\P\\pc-remote\\pc-remote.exe'; $s.Arguments = 'pair-qr'", ps)

    def test_shortcut_named_tact_and_old_one_removed(self):
        """アプリの名前を「Wa-Ai」に替えた＝デスクトップの近道は「Wa-Ai を連携.lnk」・古い「手元を連携.lnk」は消す。"""
        with tempfile.TemporaryDirectory() as d:
            old = os.path.join(d, "手元を連携.lnk")
            open(old, "w").close()
            got = []
            with mock.patch.object(pr, "FROZEN", True), mock.patch.object(pr.sys, "executable", r"C:\P\pc-remote\pc-remote.exe"), \
                    mock.patch.object(pr, "desktop_dir", return_value=d):
                lnk = pr.make_shortcut(runner=lambda cmd, **k: (got.append(cmd), (0, ""))[1])
                self.assertEqual(os.path.basename(lnk), "Wa-Ai を連携.lnk")
                self.assertIn("Wa-Ai の連携の QR を出す", got[0][-1])
                self.assertNotIn("手元", got[0][-1])
                self.assertFalse(os.path.exists(old), "古い名前の近道は消す")
                pr.make_shortcut(runner=lambda cmd, **k: (got.append(cmd), (0, ""))[1])   # 2 回目（古いのが無い）も落ちない

    def test_visible_texts_say_tact(self):
        """人に見える文（QR のウィンドウ・更新の箱・USB 登録の箱・知らせの題・禁止の断り）に「手元」を出さない（中の名前・コメントは替えない）。"""
        import ast
        import msg
        here = os.path.dirname(os.path.abspath(__file__))

        def literals(name):   # docstring を除いた文字列の定数（画面・箱に出る文）
            with open(os.path.join(here, name), encoding="utf-8") as f:
                tree = ast.parse(f.read())
            doc = {id(n.body[0].value) for n in ast.walk(tree) if isinstance(n, (ast.Module, ast.FunctionDef, ast.ClassDef))
                   and n.body and isinstance(n.body[0], ast.Expr) and isinstance(n.body[0].value, ast.Constant)}
            return [n.value for n in ast.walk(tree) if isinstance(n, ast.Constant) and isinstance(n.value, str) and id(n) not in doc]
        for name in ("pair_qr_win.py", "msg.py", "pcr_update.py"):
            self.assertEqual([x for x in literals(name) if "手元" in x], [], name)
        self.assertTrue(any("Wa-Ai" in x for x in literals("pair_qr_win.py")))
        self.assertEqual([x for x in literals("pc_remote.py") if "手元" in x], ["手元を連携.lnk"], "残るのは消す古い近道の名前だけ（コメント・docstring は対象外）")
        for kind, (_lv, title, text) in pr.NOTIFY_TEXT.items():
            self.assertNotIn("手元", title + text, kind)
        self.assertIn("Wa-Ai の受け口の更新", literals("pcr_update.py"))

    def test_installer_script_names_and_old_shortcuts_deleted(self):
        """インストーラーの近道・コメントも Wa-Ai・古い名前の近道は更新の時に [InstallDelete] で消す。"""
        with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "installer", "pc-remote.iss"), encoding="utf-8") as f:
            iss = f.read()
        icons = iss[iss.index("[Icons]"):iss.index("[InstallDelete]")]
        self.assertNotIn("手元", icons)
        self.assertIn('Name: "{userdesktop}\\Wa-Ai を連携"', icons)
        self.assertIn('Name: "{group}\\Wa-Ai を連携（QR）"', icons)
        dele = iss[iss.index("[InstallDelete]"):iss.index("[UninstallRun]")]
        self.assertIn('Type: files; Name: "{userdesktop}\\手元を連携.lnk"', dele)
        self.assertIn('Type: files; Name: "{group}\\手元を連携（QR）.lnk"', dele)

    def test_public_setup_has_no_desktop_link_and_offers_the_qr_on_the_last_page(self):
        """公開のビルド: デスクトップの近道は作らない（前の版の物は消す・スタートメニューは残す）・画面ありの最後の頁で「スマホを連携する」。"""
        with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "installer", "pc-remote.iss"), encoding="utf-8-sig") as f:
            iss = f.read()

        def lines(public):
            out, keep = [], [True]
            for line in iss.splitlines():
                s = line.strip()
                if s in ("#ifdef PublicBuild", "#ifndef PublicBuild"):
                    keep.append(public == s.startswith("#ifdef"))
                elif s.startswith("#if"):
                    keep.append(True)
                elif s == "#else":
                    keep[-1] = not keep[-1]
                elif s == "#endif":
                    keep.pop()
                elif all(keep) and not s.startswith(";"):
                    out.append(s)
            return "\n".join(out)

        own, pub = lines(False), lines(True)
        desk = 'Name: "{userdesktop}\\Wa-Ai を連携"'
        self.assertIn(desk, own)
        self.assertNotIn(desk, pub)
        gone = 'Type: files; Name: "{userdesktop}\\Wa-Ai を連携.lnk"'
        self.assertIn(gone, pub)
        self.assertNotIn(gone, own)
        for t in (own, pub):
            self.assertIn('Name: "{group}\\Wa-Ai を連携（QR）"', t)
        self.assertNotIn("[Run]", own)
        run = pub[pub.index("[Run]"):pub.index("[UninstallRun]")]
        self.assertIn('Parameters: "pair-qr"', run)
        self.assertIn('Description: "スマホを連携する"', run)
        self.assertIn("Flags: postinstall nowait skipifsilent", run)
        self.assertNotIn("unchecked", run, "入の印")


class InstallStepsTest(unittest.TestCase):
    def runner(self, outs=None):
        calls = []
        outs = outs or {}

        def run(cmd, **kw):
            self.assertTrue(ntpath.isabs(cmd[0]), "名前だけで起こさない（査読 R2）: %s" % cmd[0])   # Windows の命令の道＝Windows の決まりで見る
            cmd = [os.path.basename(cmd[0]).lower()[:-4]] + list(cmd[1:])   # 記録は名前だけに（比べやすく）
            calls.append(cmd)
            for k, v in outs.items():
                if k in " ".join(cmd):
                    return subprocess.CompletedProcess(cmd, 0, v, "")
            return subprocess.CompletedProcess(cmd, 0, "" if kw.get("text") else b"", "" if kw.get("text") else b"")
        return calls, run

    def test_stop_disables_task_first(self):
        calls, run = self.runner()
        pcr_install.stop(run, out=lambda s: None)
        self.assertEqual(calls[0], ["schtasks", "/change", "/tn", pcr_install.TASK, "/disable"])   # 自分用は pc-remote（値は test_pc_remote_defaults が固定）
        self.assertEqual(calls[1], ["schtasks", "/end", "/tn", pcr_install.TASK])
        self.assertIn("pc_remote.py", calls[2][-1])
        self.assertIn("Stop-Process", calls[2][-1])
        self.assertIn("$py = $true", calls[2][-1])
        self.assertIn("update\\", calls[2][-1], "setup 自身（update の下）は止めない")
        self.assertIn("-notlike '*--port*'", calls[2][-1], "別の口の試しの serve は止めない")

    def test_stop_reports_held_port(self):
        calls, run = self.runner({"Stop-Process": "port:123:C:\\py\\pythonw.exe\n"})
        self.assertFalse(pcr_install.stop(run, out=lambda s: None))
        self.assertEqual(pcr_install.main(["stop"], runner=run, out=lambda s: None), 1, "Inno は何も変えずにやめる")

    @unittest.skipUnless(sys.platform == "win32", "Windows の道の決まりが前提（C:\\…・入れた exe の道・置き場の確かめ）")
    def test_setup_keeps_task_user_and_reenables_on_failure(self):
        calls, run = self.runner({"Get-ScheduledTask": "cmd:C:\\py\\pythonw.exe\nuser:PC-BRAVO\\user\n",
                                  "New-NetFirewallRule": ""})
        exe = os.path.join(pr.install_dir(), "pc-remote.exe")
        with mock.patch("setup_pc.is_admin", return_value=True), mock.patch.object(pcr_install.os.path, "isfile", return_value=True), \
                mock.patch.object(pcr_install, "_setup", return_value=1) as s:
            rc = pcr_install.setup(run, lambda s: None, exe=exe)
        self.assertEqual(rc, 1)
        self.assertEqual(s.call_args[0][3], "PC-BRAVO\\user", "今の予定作業の人を引き継ぐ（査読 R5）")
        self.assertEqual(" ".join(calls[-1]), "schtasks /change /tn %s /enable" % pcr_install.TASK, "失敗しても切ったままにしない")

    @unittest.skipUnless(sys.platform == "win32", "Windows の道の決まりが前提（C:\\…・入れた exe の道・置き場の確かめ）")
    def test_setup_order_and_no_key_files(self):
        d = tempfile.mkdtemp()
        try:
            pf = os.path.join(d, "PF")
            os.makedirs(os.path.join(pf, "pc-remote"))
            exe = os.path.join(pf, "pc-remote", "pc-remote.exe")
            open(exe, "wb").close()
            home = os.path.join(d, "home")
            os.makedirs(home)
            for n in ("keys.json", "config.json"):
                with open(os.path.join(home, n), "w") as f:
                    f.write("{}")
            calls, run = self.runner()
            outs = []
            with mock.patch.object(pr, "program_files", return_value=pf), mock.patch.dict(os.environ, {"PC_REMOTE_HOME": home}), \
                    mock.patch("setup_pc.is_admin", return_value=True), \
                    mock.patch.object(pr, "build_screencap", return_value="sc"), mock.patch.object(pr, "build_chooser", return_value="ch"):
                rc = pcr_install.setup(run, outs.append, user="PC\\u", wait=lambda: True)
            self.assertEqual(rc, 0, outs)
            flat = [" ".join(c) for c in calls]
            i_disable = flat.index("schtasks /change /tn %s /disable" % pcr_install.TASK)
            i_fw = next(i for i, c in enumerate(flat) if "New-NetFirewallRule" in c)
            i_create = next(i for i, c in enumerate(flat) if c.startswith("schtasks /create"))
            i_run = flat.index("schtasks /run /tn %s" % pcr_install.TASK)
            self.assertLess(i_disable, i_fw)
            self.assertLess(i_fw, i_create)
            self.assertLess(i_create, i_run)
            self.assertIn(exe, flat[i_fw])
            with open(os.path.join(pf, "pc-remote", "task-filled.xml"), encoding="utf-16") as f:
                x = f.read()
            self.assertIn("<Command>%s</Command>" % exe, x)
            self.assertIn("<Arguments>serve</Arguments>", x)
            with open(os.path.join(home, "keys.json")) as f:
                self.assertEqual(f.read(), "{}", "鍵に触らない")
        finally:
            shutil.rmtree(d, ignore_errors=True)

    def test_setup_refuses_other_exe_and_reports_no_port(self):
        calls, run = self.runner()
        outs = []
        self.assertEqual(pcr_install.setup(run, outs.append, exe=r"C:\Users\u\pc-remote.exe"), 2)
        self.assertEqual(calls, [])

    @unittest.skipUnless(sys.platform == "win32", "Windows の道の決まりが前提（C:\\…・入れた exe の道・置き場の確かめ）")
    def test_unsetup_keeps_python_task(self):
        calls, run = self.runner({"Get-ScheduledTask": "cmd:C:\\py\\pythonw.exe\n"})
        outs = []
        with mock.patch.object(pr, "program_files", return_value=r"C:\Program Files"):
            pcr_install.unsetup(run, outs.append)
        flat = [" ".join(c) for c in calls]
        self.assertNotIn("schtasks /delete /tn %s /f" % pcr_install.TASK, flat, "python の予定作業は消さない")
        for c in ("schtasks /end /tn %s" % pcr_install.TASK, "schtasks /change /tn %s /disable" % pcr_install.TASK):
            self.assertNotIn(c, flat, "python の予定作業は止めも切りもしない（査読 R4）")
        stop_ps = next(c for c in calls if c[0] == "powershell" and "Stop-Process" in c[-1])[-1]
        self.assertIn("$py = $false", stop_ps, "python の受け口は止めない")
        self.assertIn("schtasks /delete /tn %s /f" % pcr_install.TASK_UPDATE, flat)
        calls, run = self.runner({"Get-ScheduledTask": "cmd:C:\\Program Files\\pc-remote\\pc-remote.exe\n"})
        with mock.patch.object(pr, "program_files", return_value=r"C:\Program Files"):
            pcr_install.unsetup(run, outs.append)
        self.assertIn("schtasks /delete /tn %s /f" % pcr_install.TASK, [" ".join(c) for c in calls])



class Fix1671Test(unittest.TestCase):
    """① --help が cp932 のウィンドウで落ちる ② setup.log の訳が成功でも失敗に読める。"""

    def test_help_on_cp932(self):
        """① 使い方の字（⚙ 等）を cp932 のウィンドウへ書いても落ちない（書けない字は置き換える）。"""
        for argv in (["--help"], ["pair-qr", "--help"]):
            raw = io.BytesIO()
            out = io.TextIOWrapper(raw, encoding="cp932", errors="strict")
            err = io.TextIOWrapper(io.BytesIO(), encoding="cp932", errors="strict")
            with mock.patch.object(sys, "stdout", out), mock.patch.object(sys, "stderr", err):
                with self.assertRaises(SystemExit) as cm:
                    pr.main(argv)
                out.flush()
            self.assertEqual(cm.exception.code, 0, argv)
            self.assertIn("pair-qr".encode("cp932"), raw.getvalue(), argv)

    def test_setup_log_words(self):
        """② setup.log は戻りの値の意味だけを書く（0 なのに「not listening」と並べない）。"""
        iss = open(os.path.join(HERE, "installer", "pc-remote.iss"), encoding="utf-8-sig").read()
        self.assertNotIn("(0 ok / 3 not listening", iss, "凡例を毎回並べない")
        for word in ("'ok'", "'not listening", "'failed"):
            self.assertIn(word, iss)
        self.assertIn("function SetupWord(", iss)
        # setup の戻りの値と SetupWord の case がずれていない（-1＝起こせない）
        import re
        body = iss.split("function SetupWord(", 1)[1].split("end;\n\nprocedure", 1)[0]
        cases = {int(x) for x in re.findall(r"^\s*(-?\d+):", body, re.M)}
        src = open(os.path.join(HERE, "pcr_install.py"), encoding="utf-8").read()
        setup = src.split("\ndef setup(", 1)[1].split("\ndef ", 2)
        rets = {int(x) for x in re.findall(r"return (\d)\b", "\ndef ".join(setup[:2]))}
        self.assertEqual(cases, rets | {-1}, "pcr_install.setup・_setup の戻りの値と同じ")

    def test_stderr_keeps_chars(self):
        """標準エラーは ? に潰さない（\\u2699 の形）。"""
        err = io.TextIOWrapper(io.BytesIO(), encoding="cp932", errors="strict")
        with mock.patch.object(sys, "stderr", err), mock.patch.object(sys, "stdout", io.StringIO()):
            pr.safe_console()
            self.assertEqual(sys.stderr.errors, "backslashreplace")


if __name__ == "__main__":
    unittest.main()
