# -*- coding: utf-8 -*-
"""ターミナル（caps term2・tnew・tin・tsize・tclose／tok・terr・tout・tend）の試験。test_pc_remote.py の道具（TLS の Client）を借りる。

偽の端末（FakeTerm）で命令の形・本数の上限・断る所・切れたら閉じる・動きなしで閉じる・記録に中身が出ない・知らせ・config を確かめ、
Windows では本物の ConPTY・管・利用者の権限への落とし方（TermReal）も確かめる。

    python -m unittest test_pcr_term
"""
import base64
import ctypes
import os
import queue
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from unittest import mock

import pc_remote as pr
import test_pc_remote as T

WIN = sys.platform == "win32"


def b64u(data):
    return base64.urlsafe_b64encode(data).decode("ascii").rstrip("=")


def unb64u(s):
    return base64.urlsafe_b64decode(s + "=" * (-len(s) % 4))


class FakeClock:
    def __init__(self):
        self.t = 1000.0

    def __call__(self):
        return self.t


class FakeTerm:
    """偽の端末の子。feed で出力を入れ、finish で子が終わる。"""

    def __init__(self, method="conpty"):
        self.method = method
        self.q = queue.Queue()
        self.written, self.sizes = [], []
        self.killed = threading.Event()
        self.exit = threading.Event()
        self.closed = threading.Event()
        self.code = 0

    def feed(self, data):
        self.q.put(data)

    def finish(self, code=0):
        self.code = code
        self.exit.set()

    def read(self):
        return self.q.get()

    def write(self, data):
        self.written.append(data)

    def resize(self, cols, rows):
        self.sizes.append((cols, rows))

    def wait(self):
        self.exit.wait(10)
        return self.code

    def shutdown_console(self):
        self.q.put(b"")   # 出力の終わり

    def kill(self):
        self.killed.set()
        self.exit.set()

    def close(self):
        self.closed.set()


class Opener:
    """TermHub の opener（作った偽の端末を覚える）。fail に例外を入れると起こせない。"""

    def __init__(self, method="conpty"):
        self.method, self.made, self.args, self.fail = method, [], [], None

    def __call__(self, cwd, cols, rows):
        self.args.append((cwd, cols, rows))
        if self.fail is not None:
            raise self.fail
        t = FakeTerm(self.method)
        self.made.append(t)
        return t


def until(cond, sec=3.0):
    end = time.time() + sec
    while time.time() < end:
        if cond():
            return True
        time.sleep(0.01)
    return cond()


class ArgsTest(unittest.TestCase):
    """命令の形（check_args）。形の外は Bad（接続を切る）＝スマホ・PC 版はこの形だけ送る。"""

    def test_tnew(self):
        self.assertEqual(pr.check_args("tnew", ["1", "-", "80", "24"]), (1, None, 80, 24))
        cwd = b64u("C:\\Users\\x\\作業".encode("utf-8"))
        self.assertEqual(pr.check_args("tnew", ["7", cwd, "500", "200"]), (7, "C:\\Users\\x\\作業", 500, 200))
        self.assertEqual(pr.check_args("tnew", ["123456789", "-", "1", "1"])[0], 123456789)
        for bad in (["1"], ["1", "-", "80"], ["x", "-", "80", "24"], ["1", "-", "0", "24"], ["1", "-", "80", "0"], ["1", "-", "501", "24"],
                    ["1", "-", "80", "201"], ["1", "-", "-1", "24"], ["1234567890", "-", "80", "24"], ["1", "a b", "80", "24"],
                    ["1", "-", "80", "24", "x"], ["1", "!!", "80", "24"], ["1", b64u(b"\xff\xfe"), "80", "24"], ["1", "A" * 2001, "80", "24"]):
            with self.assertRaises(pr.Bad, msg=bad):
                pr.check_args("tnew", bad)

    def test_tin(self):
        self.assertEqual(pr.check_args("tin", ["2", b64u(b"ls\r")]), (2, b"ls\r"))
        self.assertEqual(pr.check_args("tin", ["2", b64u(b"\x03")]), (2, b"\x03"), "Ctrl+C などの制御の字も通る")
        full = b"a" * pr.TERM_IN_MAX
        self.assertEqual(pr.check_args("tin", ["2", b64u(full)])[1], full, "4KB まで")
        for bad in (["2"], ["2", ""], ["2", b64u(full + b"a")], ["x", b64u(b"a")], ["2", "!!"], ["2", b64u(b"a"), "z"]):
            with self.assertRaises(pr.Bad, msg=bad[:2]):
                pr.check_args("tin", bad)
        self.assertEqual(pr.TERM_IN_MAX, 4096)

    def test_tsize_tclose(self):
        self.assertEqual(pr.check_args("tsize", ["3", "100", "30"]), (3, 100, 30))
        self.assertEqual(pr.check_args("tclose", ["3"]), (3,))
        for cmd, bad in (("tsize", ["3", "0", "30"]), ("tsize", ["3", "100"]), ("tsize", ["3", "100", "201"]), ("tsize", ["a", "1", "1"]),
                         ("tclose", []), ("tclose", ["3", "4"]), ("tclose", ["-1"])):
            with self.assertRaises(pr.Bad, msg=(cmd, bad)):
                pr.check_args(cmd, bad)


class CwdShellTest(unittest.TestCase):
    def test_cwd(self):
        home = os.path.expanduser("~")
        self.assertEqual(pr.term_cwd(None), home)
        self.assertEqual(pr.term_cwd("-"), home)
        self.assertEqual(pr.term_cwd(os.path.join(home, "no-such-dir-xyz")), home, "無い道はホーム")
        self.assertEqual(pr.term_cwd("relative/dir"), home)
        self.assertEqual(pr.term_cwd("\\\\server\\share"), home, "網の先は使わない")
        self.assertEqual(pr.term_cwd(home + "\x00"), home)
        self.assertEqual(pr.term_cwd("C:\\" + "a" * 1100), home)
        import tempfile
        with tempfile.TemporaryDirectory() as d:
            self.assertEqual(pr.term_cwd(d), d)

    def test_shell(self):
        """pwsh（7）が無い時は従来の System32 の powershell.exe 5.1・それも無ければ cmd。"""
        ps = pr.sys_exe("powershell")
        nowhich = lambda name: None   # noqa: E731
        sysonly = lambda p: p == ps   # noqa: E731
        self.assertEqual(pr.term_shell(False, exists=sysonly, cfg={}, which=nowhich), '"%s" -NoLogo' % ps)
        self.assertIn("-Command -", pr.term_shell(True, exists=sysonly, cfg={}, which=nowhich))
        self.assertTrue(pr.term_shell(False, exists=lambda p: False, cfg={}, which=nowhich).lower().endswith('cmd.exe"'), "PowerShell が無ければ cmd")
        self.assertIn("/Q", pr.term_shell(True, exists=lambda p: False, cfg={}, which=nowhich))

    def test_shell_pwsh_order(self):
        """pwsh の探す順: config の term_shell → PATH → Program Files → Store 版。在る物だけ。普段の道は -NoProfile を付けない。"""
        ps = pr.sys_exe("powershell")
        which = lambda name: "C:/tools/pwsh.exe"   # noqa: E731
        allthere = lambda p: True   # noqa: E731
        self.assertEqual(pr.term_pwsh({"term_shell": "D:/my/pwsh.exe"}, allthere, which), "D:/my/pwsh.exe")
        self.assertEqual(pr.term_pwsh({"term_shell": "D:/my/pwsh.exe"}, lambda p: p != "D:/my/pwsh.exe", which), "C:/tools/pwsh.exe", "config の道が無ければ次へ")
        self.assertEqual(pr.term_pwsh({}, allthere, which), "C:/tools/pwsh.exe")
        pf = lambda p: p.replace("\\", "/").endswith("PowerShell/7/pwsh.exe")   # noqa: E731
        self.assertTrue(pr.term_pwsh({}, pf, lambda n: None).replace("\\", "/").endswith("PowerShell/7/pwsh.exe"))
        with mock.patch.dict(os.environ, {"LOCALAPPDATA": "C:/Users/x/AppData/Local"}):
            store = lambda p: p.replace("\\", "/").endswith("WindowsApps/pwsh.exe")   # noqa: E731
            self.assertTrue(pr.term_pwsh({}, store, lambda n: None).replace("\\", "/").endswith("WindowsApps/pwsh.exe"))
        self.assertIsNone(pr.term_pwsh({}, lambda p: False, lambda n: None))
        self.assertEqual(pr.term_shell(False, exists=allthere, cfg={}, which=which), '"C:/tools/pwsh.exe" -NoLogo')
        piped = pr.term_shell(True, exists=allthere, cfg={}, which=which)
        self.assertTrue(piped.startswith('"C:/tools/pwsh.exe"') and "-Command -" in piped)
        self.assertNotIn(ps, pr.term_shell(False, exists=allthere, cfg={}, which=which))
        self.assertNotIn("-NoProfile", pr.term_shell(False, exists=allthere, cfg={}, which=which))


class MarkerEnvTest(unittest.TestCase):
    """端末の子へ渡す環境に TACT_TERM=1（普段の道・中継役の道・管の道）。CLI の会話（attach）には付けない。"""

    class Api:
        conpty = True

        def __init__(self):
            self.envs = []

        def elevated(self):
            return False

        def open(self, cmd, cwd, env, cols, rows, pipe, lower, raw=False):
            self.envs.append(("pipe" if pipe else "open", env))
            return object()

        def open_host(self, cwd, env, cols, rows, attach=None):
            self.envs.append(("host", env))
            return object()

    def test_marker(self):
        api = self.Api()
        with mock.patch.object(pr, "IS_WIN", True), mock.patch.dict(pr._TERM_API, {"api": api}), \
                mock.patch.object(pr, "agent_env", lambda: {}), mock.patch.object(pr, "claude_which", lambda: "C:\\x\\claude.exe" if sys.platform == "win32" else "/opt/fake/bin/claude.exe"):
            pr.win_term_open("C:\\", 80, 30, lower=False)
            pr.win_term_open("C:\\", 80, 30, lower=True)
            pr.win_term_open("C:\\", 80, 30, force_pipe=True)
            pr.win_term_open("C:\\", 80, 30, lower=False, attach="abcd1234-0000-0000-0000-000000000000")
        self.assertEqual([(w, e.get("TACT_TERM")) for w, e in api.envs], [("open", "1"), ("host", "1"), ("pipe", "1"), ("open", None)])
        self.assertNotIn("TACT_TERM", os.environ, "受け口自身の環境は変えない")


class HubTest(unittest.TestCase):
    def setUp(self):
        self.clock = FakeClock()
        self.op = Opener()
        self.hub = pr.TermHub(opener=self.op, clock=self.clock, idle_s=60)
        self.addCleanup(self.hub.close_all)
        self.logs = []
        p = mock.patch.object(pr, "log", self.logs.append)
        p.start()
        self.addCleanup(p.stop)

    def pump_all(self, tc, sec=2.0, until_end=False):
        """TERM_FLUSH_S ずつ時計を進めて pump し、出た行を集める。"""
        got = []
        end = time.time() + sec
        while time.time() < end:
            self.clock.t += pr.TERM_FLUSH_S + 0.001
            got += tc.pump()
            if until_end and any(g[0] == "tend" for g in got):
                break
            time.sleep(0.01)
        return got

    def test_open_method_args_and_limits(self):
        a = self.hub.conn("a")
        self.assertEqual(a.new(1, "-", 80, 24), "conpty")
        self.assertEqual(self.op.args[0][1:], (80, 24))
        with self.assertRaises(pr.TermErr) as e:
            a.new(1, "-", 80, 24)
        self.assertEqual(str(e.exception), "dup")
        self.assertEqual(a.new(2, "-", 80, 24), "conpty")
        with self.assertRaises(pr.TermErr) as e:
            a.new(3, "-", 80, 24)
        self.assertEqual(str(e.exception), "conn", "1 接続に同時 2 本まで")
        self.assertEqual(pr.TERM_PER_CONN, 2)
        self.assertEqual(pr.TERM_MAX, 6)
        b, c = self.hub.conn("b"), self.hub.conn("c")
        for i in (1, 2):
            b.new(i, "-", 80, 24)
            c.new(i, "-", 80, 24)
        self.assertEqual(self.hub.live(), 6)
        d = self.hub.conn("d")
        with self.assertRaises(pr.TermErr) as e:
            d.new(1, "-", 80, 24)
        self.assertEqual(str(e.exception), "full", "受け口全体で 6 本まで")
        a.close(1)
        self.pump_all(a, until_end=True)
        self.assertEqual(self.hub.live(), 5, "終わりを送ったら枠が空く")
        self.assertEqual(d.new(1, "-", 80, 24), "conpty")

    def test_pipe_method_is_told(self):
        op = Opener("pipe")
        hub = pr.TermHub(opener=op, clock=self.clock)
        self.addCleanup(hub.close_all)
        self.assertEqual(hub.conn("a").new(1, "-", 80, 24), "pipe")

    def test_output_chunks_and_flush_gap(self):
        tc = self.hub.conn("a")
        tc.new(1, "-", 80, 24)
        t = self.op.made[0]
        big = bytes(range(256)) * 60   # 15360 バイト
        t.feed(big)
        self.assertTrue(until(lambda: len(tc.sessions[1].buf) == len(big)))
        self.clock.t += 1
        got = tc.pump()
        self.assertEqual(got and tc.pump(), [], "TERM_FLUSH_S の内に 2 回目は送らない（まとめる）")
        outs = [p for k, n, p in got if k == "tout"]
        outs += [p for k, n, p in self.pump_all(tc, 0.3) if k == "tout"]
        self.assertEqual(b"".join(outs), big)
        self.assertTrue(all(len(o) <= pr.TERM_CHUNK for o in outs))
        self.assertLessEqual(len(b64u(b"x" * pr.TERM_CHUNK)), 6000, "1 行は 6000 字まで")
        self.assertEqual(pr.TERM_FLUSH_S, 0.03)

    def test_input_and_resize(self):
        tc = self.hub.conn("a")
        tc.new(1, "-", 80, 24)
        t = self.op.made[0]
        self.assertIs(tc.write(1, b"ls\r"), True)
        self.assertTrue(until(lambda: t.written == [b"ls\r"]))
        self.assertIsNone(tc.write(9, b"x"), "無い番号")
        self.assertTrue(tc.resize(1, 100, 30))
        self.assertEqual(t.sizes, [(100, 30)])
        self.assertFalse(tc.resize(9, 1, 1))
        self.assertFalse(tc.close(9))

    def test_exit_code_is_told_after_output(self):
        tc = self.hub.conn("a")
        tc.new(1, "-", 80, 24)
        t = self.op.made[0]
        t.feed(b"bye\r\n")
        t.finish(7)
        got = self.pump_all(tc, until_end=True)
        self.assertEqual([g[0] for g in got], ["tout", "tend"], "出力を送り切ってから終わり")
        self.assertEqual(got[0][2], b"bye\r\n")
        self.assertEqual(got[1], ("tend", 1, 7), "子の終わりの番号")
        self.assertTrue(until(t.closed.is_set))
        self.assertEqual(self.hub.live(), 0)
        self.assertEqual(tc.sessions, {})

    def test_tclose_kills_and_ends(self):
        tc = self.hub.conn("a")
        tc.new(1, "-", 80, 24)
        t = self.op.made[0]
        self.assertTrue(tc.close(1))
        self.assertTrue(t.killed.is_set(), "木ごと止める（kill）")
        got = self.pump_all(tc, until_end=True)
        self.assertEqual(got[-1], ("tend", 1, pr.TERM_END_CLOSED))
        self.assertTrue(until(t.closed.is_set))
        self.assertIs(tc.write(1, b"x"), None, "閉じた後の字は無い番号と同じ")

    def test_idle_closes_after_15_minutes(self):
        self.assertEqual(pr.TERM_IDLE_S, 15 * 60)
        hub = pr.TermHub(opener=self.op, clock=self.clock)   # 既定の 15 分
        self.addCleanup(hub.close_all)
        tc = hub.conn("a")
        tc.new(1, "-", 80, 24)
        t = self.op.made[-1]
        self.clock.t += 14 * 60
        self.assertEqual(tc.pump(), [])
        self.assertFalse(t.killed.is_set())
        t.feed(b"x")   # 出た＝動き
        self.assertTrue(until(lambda: tc.sessions[1].buf))
        self.clock.t += 14 * 60
        got = tc.pump()
        self.assertEqual([g[0] for g in got], ["tout"], "出力があれば閉じない")
        tc.write(1, b"y")   # 打った＝動き
        self.clock.t += 14 * 60
        self.assertEqual(tc.pump(), [])
        self.assertFalse(t.killed.is_set())
        self.clock.t += 15 * 60 + 1
        got = self.pump_all(tc, until_end=True)
        self.assertTrue(t.killed.is_set())
        self.assertEqual(got[-1], ("tend", 1, pr.TERM_END_IDLE), "tend で知らせる")

    def test_close_all_kills_everything(self):
        tc = self.hub.conn("a")
        tc.new(1, "-", 80, 24)
        tc.new(2, "-", 80, 24)
        tc.close_all()
        self.assertTrue(all(t.killed.is_set() for t in self.op.made), "接続が切れたら全部閉じる")
        self.assertEqual(self.hub.live(), 0)
        self.assertTrue(until(lambda: all(t.closed.is_set() for t in self.op.made)))

    def test_hub_close_all(self):
        a, b = self.hub.conn("a"), self.hub.conn("b")
        a.new(1, "-", 80, 24)
        b.new(1, "-", 80, 24)
        self.hub.close_all()
        self.assertTrue(all(t.killed.is_set() for t in self.op.made))

    def test_spawn_failures_release_the_slot(self):
        tc = self.hub.conn("a")
        self.op.fail = pr.TermSpawnError("deelev", "x")
        with self.assertRaises(pr.TermErr) as e:
            tc.new(1, "-", 80, 24)
        self.assertEqual(str(e.exception), "deelev", "利用者の権限へ落とせない時は起こさない")
        self.op.fail = OSError("boom")
        with self.assertRaises(pr.TermErr) as e:
            tc.new(1, "-", 80, 24)
        self.assertEqual(str(e.exception), "fail")
        self.assertEqual(self.hub.live(), 0)
        self.op.fail = None
        self.assertEqual(tc.new(1, "-", 80, 24), "conpty")

    def test_backpressure_does_not_lose_output(self):
        tc = self.hub.conn("a")
        tc.new(1, "-", 80, 24)
        t = self.op.made[0]
        chunk = b"z" * 65536
        n = pr.TERM_BUF_MAX // len(chunk) + 8
        for _ in range(n):
            t.feed(chunk)
        self.assertTrue(until(lambda: len(tc.sessions[1].buf) >= pr.TERM_BUF_MAX))
        time.sleep(0.3)
        self.assertLess(len(tc.sessions[1].buf), pr.TERM_BUF_MAX + 2 * len(chunk), "送り待ちは上限で止まる（読むのを待つ）")
        total = 0
        end = time.time() + 20
        while total < n * len(chunk) and time.time() < end:
            self.clock.t += 0.05
            total += sum(len(p) for k, _, p in tc.pump() if k == "tout")
            time.sleep(0.002)
        self.assertEqual(total, n * len(chunk))

    def test_log_has_no_content(self):
        tc = self.hub.conn("a")
        tc.new(1, "C:\\secret-dir", 80, 24)
        t = self.op.made[0]
        tc.write(1, b"TYPED-SECRET\r")
        t.feed(b"OUTPUT-SECRET")
        self.assertTrue(until(lambda: t.written))
        self.pump_all(tc, 0.3)
        t.finish(0)
        self.pump_all(tc, until_end=True)
        self.assertTrue(until(lambda: any("閉じた" in l for l in self.logs)))
        text = "\n".join(self.logs)
        self.assertIn("開いた", text)
        self.assertIn("conpty", text)
        self.assertIn("番号 1", text)
        for secret in ("TYPED-SECRET", "OUTPUT-SECRET", "secret-dir"):
            self.assertNotIn(secret, text, "記録に打った字・出た字・道は書かない")


class TokenVerdictTest(unittest.TestCase):
    """子のトークンが「普段の権限」かの判定（本体の確かめと実機の試験が同じ関数を通る）。"""
    ADM = "S-1-5-32-544"
    USERS = "S-1-5-32-545"

    def v(self, il=0x2000, elevated=False, groups=()):
        return pr.term_token_verdict((il, elevated, list(groups)))

    def test_ok_cases(self):
        self.assertEqual(self.v(groups=[(self.USERS, 0x7)]), (True, "ok"), "Administrators が無い（標準の利用者）")
        self.assertEqual(self.v(groups=[(self.ADM, 0x10), (self.USERS, 0x7)]), (True, "ok"), "deny-only は有効でない")
        self.assertEqual(self.v(il=0x1000, groups=[]), (True, "ok"), "整合性が低くてもよい")

    def test_bad_cases(self):
        self.assertEqual(self.v(groups=[(self.ADM, 0x7)]), (False, "admins"), "Administrators が有効")
        self.assertEqual(self.v(groups=[(self.ADM, 0x4)]), (False, "admins"))
        self.assertEqual(self.v(il=0x_3000), (False, "integrity"), "整合性が高い（昇格した子）")
        self.assertEqual(self.v(il=0x4000), (False, "integrity"))
        self.assertEqual(self.v(elevated=True), (False, "elevated"))
        self.assertEqual(pr.term_token_verdict(None), (False, "unreadable"))

    def test_frames(self):
        self.assertEqual(pr.term_frame(b"D", b"ab"), b"D\x02\x00ab")
        self.assertEqual(pr.term_frame(b"R", (100).to_bytes(2, "little") + (30).to_bytes(2, "little")), b"R\x04\x00d\x00\x1e\x00")


class NetPathConfigTest(unittest.TestCase):
    def test_is_net_path(self):
        self.assertTrue(pr.is_net_path("\\\\server\\share\\x"))
        self.assertTrue(pr.is_net_path("//server/share"))
        self.assertFalse(pr.is_net_path(None))
        self.assertFalse(pr.is_net_path("relative"))
        self.assertFalse(pr.is_net_path("C:\\Windows") if WIN else False)
        # is_net_path は以前の物（ドライブの文字ごとに 60 秒控える＝_drive_is_remote を差し替え・控えは捨てる）
        pr._net_drives.clear()
        self.addCleanup(pr._net_drives.clear)
        with mock.patch.object(pr, "_drive_is_remote", return_value=True):   # DRIVE_REMOTE
            self.assertTrue(pr.is_net_path("Z:\\work"), "網に割り当てたドライブ")
        pr._net_drives.clear()
        with mock.patch.object(pr, "_drive_is_remote", return_value=False):
            self.assertFalse(pr.is_net_path("Z:\\work"))

    def test_term_cwd_rejects_network_drive(self):
        import tempfile
        with tempfile.TemporaryDirectory() as d:
            with mock.patch.object(pr, "is_net_path", return_value=True):
                self.assertEqual(pr.term_cwd(d), os.path.expanduser("~"), "網のドライブはホーム")
            self.assertEqual(pr.term_cwd(d), d)

    def test_config_closed_turns_term_off(self):
        self.assertIs(pr.CONFIG_CLOSED.get("term"), False, "config が壊れて前の中身も無い時は閉じる側＝ターミナルを開かない")
        with mock.patch.object(pr, "IS_WIN", True):
            self.assertFalse(pr.term_enabled(dict(pr.CONFIG_CLOSED)))


class ConnRaceTest(unittest.TestCase):
    def test_new_after_close_all_is_refused_and_race_is_safe(self):
        op = Opener()
        hub = pr.TermHub(opener=op, clock=FakeClock())
        tc = hub.conn("a")
        tc.new(1, "-", 80, 24)
        stop = threading.Event()
        errs = []

        def pumper():
            while not stop.is_set():
                try:
                    tc.pump()
                except Exception as e:   # noqa: BLE001
                    errs.append(e)
                    return
        th = threading.Thread(target=pumper, daemon=True)
        th.start()
        time.sleep(0.05)
        tc.close_all()
        stop.set()
        th.join(3)
        self.assertEqual(errs, [])
        with self.assertRaises(pr.TermErr) as e:
            tc.new(2, "-", 80, 24)
        self.assertEqual(str(e.exception), "off", "止めた後の接続には作らない")
        self.assertEqual(hub.live(), 0)
        self.assertEqual(len(op.made), 1)


class TermClient(T.TlsClient):
    """署名付きの行を全部集める TLS の相手。"""

    def __init__(self, port, **kw):
        super().__init__(port, **kw)
        self.bodies = []

    def cmd(self, text):
        self.s.sendall((self.line(text) + "\n").encode())
        want = "ok %d" % self.seq
        while True:
            r = self.f.readline().strip()
            body, mac = r.rsplit(" ", 1)
            assert pr.sign_reply(self.key, self.nonce, body) == mac, r
            self.bodies.append(body)
            if body == want:
                return

    def drive(self, pred, sec=5.0):
        end = time.time() + sec
        while time.time() < end:
            if pred():
                return True
            self.cmd("ping")
            time.sleep(0.03)
        return pred()

    def has(self, prefix):
        return [b for b in self.bodies if b.startswith(prefix)]

    def out(self, num):
        return b"".join(unb64u(b.split(" ")[2]) for b in self.bodies if b.startswith("tout %d " % num))


class TermServerTest(unittest.TestCase):
    def setUp(self):
        self.op = Opener()
        self.hub = pr.TermHub(opener=self.op)
        # 同じ名前の 2 本目は 1 本目を蹴る＝別の名前で。ターミナルは admin の鍵の端末だけ＝既定は admin・plain だけ admin でない
        self.keys = {n: pr.Entry(T.KEY, "127.0.0.3", "S", None, True) for n in ("x7pro", "d1", "d2", "d3", "d4")}
        self.keys["plain"] = pr.Entry(T.KEY, "127.0.0.3", "S")
        self.srv = pr.Server(pr.Pad(T.FakeInj()), port=0, keys=lambda: self.keys, idle=4.0, ctx=pr.server_ctx(T.TEST_CERT, T.TEST_KEYF))
        self.srv.term = self.hub
        self.srv.notifier = mock.Mock()
        threading.Thread(target=self.srv.serve_forever, daemon=True).start()
        self.addCleanup(self.srv.close)
        self.logs = []
        p = mock.patch.object(pr, "log", self.logs.append)
        p.start()
        self.addCleanup(p.stop)
        self.clients = []

    def client(self, **kw):
        c = TermClient(self.srv.port, **kw)
        self.clients.append(c)
        self.addCleanup(c.close)
        c.cmd("ping")
        c.cmd("ping")   # 最初の ok の後に caps が来る
        return c

    def test_caps_only_for_tls_not_ble_and_not_when_off(self):
        c = self.client()
        self.assertTrue(any(" term2" in b for b in c.has("caps ")), c.bodies)
        self.assertIn(" term2", self.srv.caps("usb", "x7pro"))
        self.assertIn(" term2", self.srv.caps("wifi", "x7pro"))
        self.assertNotIn(" term2", self.srv.caps("ble", "x7pro"), "BLE の道では出さない")
        self.srv.term = None
        self.assertNotIn(" term2", self.srv.caps("usb", "x7pro"), "config の term: false（窓口なし）では出さない")
        plain = pr.Server(pr.Pad(T.FakeInj()), port=0, keys=lambda: self.keys, idle=2.0)   # TLS でないサーバー
        self.addCleanup(plain.close)
        plain.term = self.hub
        self.assertNotIn(" term2", plain.caps("usb", "x7pro"), "鍵の通った TLS の接続だけ")

    def test_admin_only(self):
        """caps の term2 も tnew も admin の鍵の端末の接続だけ。admin でない鍵・名乗り前・知らない名前は出さず terr off。"""
        self.assertIn(" term2", self.srv.caps("wifi", "x7pro"))
        self.assertNotIn(" term2", self.srv.caps("wifi", "plain"), "admin でない端末には出さない")
        self.assertNotIn(" term2", self.srv.caps("wifi", None), "名乗り前（dev なし）には出さない")
        self.assertNotIn(" term2", self.srv.caps("wifi", "nobody"), "keys に無い名前には出さない")
        c = self.client(dev="plain")
        self.assertFalse(any(" term2" in b for b in c.has("caps ")), c.bodies)
        c.cmd("tnew 1 - 80 24")
        self.assertEqual(c.has("terr "), ["terr 1 off"])
        self.assertEqual(self.op.made, [], "admin でない端末の tnew は端末を起こさない")
        c.cmd("tin 1 %s" % b64u(b"x"))
        self.assertEqual(c.has("terr "), ["terr 1 off", "terr 1 off"])

    def test_pc_key_with_admin(self):
        """PC 版の鍵（"kind": "pc"）も admin ならターミナルを使える。admin でない PC 版の鍵は今まで通り断る。印 pcdel は付かない。"""
        self.keys["pcadm"] = pr.Entry(T.KEY, "127.0.0.3", "S", None, True, "pc")
        self.keys["pcplain"] = pr.Entry(T.KEY, "127.0.0.3", "S", None, False, "pc")
        caps = self.srv.caps("wifi", "pcadm")
        self.assertIn(" term2", caps)
        self.assertNotIn(" pcdel", caps, "取り消しの力は渡さない")
        self.assertIn(" pcdel", self.srv.caps("wifi", "x7pro"), "電話の admin は今まで通り")
        self.assertNotIn(" term2", self.srv.caps("wifi", "pcplain"))
        c = self.client(dev="pcadm")
        c.cmd("tnew 1 - 80 24")
        self.assertTrue(c.has("tok 1 "), c.bodies)
        c2 = self.client(dev="pcplain")
        c2.cmd("tnew 1 - 80 24")
        self.assertEqual(c2.has("terr "), ["terr 1 off"])

    def test_own_pc_key_needs_no_admin(self):
        """自分の端末の PC 版の鍵は admin が無くても使える。スマホ・自分の端末でない PC 版・見分けられない時は今まで通り断る。"""
        self.keys["mypc"] = pr.Entry(T.KEY, "127.0.0.3", "S", None, False, "pc")
        self.keys["otherpc"] = pr.Entry(T.KEY, "127.0.0.3", "S", None, False, "pc")
        self.assertNotIn(" term2", self.srv.caps("wifi", "mypc"), "自分の端末を見分ける係が無い受け口では admin だけ")
        self.srv.own = lambda dev: dev in ("mypc", "plain")
        self.assertIn(" term2", self.srv.caps("wifi", "mypc"))
        self.assertNotIn(" pcdel", self.srv.caps("wifi", "mypc"), "取り消しの力は渡さない")
        self.assertNotIn(" term2", self.srv.caps("ble", "mypc"))
        self.assertNotIn(" term2", self.srv.caps("wifi", "otherpc"))
        self.assertNotIn(" term2", self.srv.caps("wifi", "plain"), "電話は admin だけ")
        c = self.client(dev="mypc")
        c.cmd("tnew 1 - 80 24")
        self.assertTrue(c.has("tok 1 "), c.bodies)
        self.srv.own = lambda dev: 1 / 0
        self.assertNotIn(" term2", self.srv.caps("wifi", "mypc"), "見分けられない＝受けない")

    def test_strict_title_check_stops_tnew(self):
        """choose_title_check が strict の間は admin の端末でも tnew は terr off（cli new・cli perm y・anew と同じ止め方）。"""
        self.srv.title_check = lambda: "strict"
        c = self.client()
        c.cmd("tnew 1 - 80 24")
        self.assertEqual(c.has("terr "), ["terr 1 off"])
        self.assertEqual(self.op.made, [])
        self.srv.title_check = lambda: "log"
        c.cmd("tnew 2 - 80 24")
        self.assertEqual(len(c.has("tok ")), 1)
        self.assertEqual(len(self.op.made), 1, "strict を外せば開く")
        def boom():
            raise OSError("x")
        self.srv.title_check = boom
        c.cmd("tnew 3 - 80 24")
        self.assertEqual(len(self.op.made), 1, "読めなければ止める方")
        # strict にした後は、開いている端末（2 番）にも打たない
        t = self.op.made[0]
        self.srv.title_check = lambda: "strict"
        c.cmd("tin 2 %s" % b64u(b"whoami\r"))
        self.assertIn("terr 2 off", c.has("terr "))
        self.assertEqual(t.written, [], "strict の間は打たない")

    def test_open_type_resize_close(self):
        c = self.client()
        cwd = b64u(os.path.expanduser("~").encode("utf-8"))
        c.cmd("tnew 5 %s 90 30" % cwd)
        self.assertEqual(c.has("tok "), ["tok 5 conpty"], "方式を知らせる")
        self.assertEqual(self.op.args[0], (os.path.expanduser("~"), 90, 30))
        t = self.op.made[0]
        c.cmd("tin 5 %s" % b64u(b"Write-Output hi\r"))
        self.assertTrue(until(lambda: t.written == [b"Write-Output hi\r"]))
        t.feed("色\x1b[31mhi\x1b[m\r\n".encode("utf-8"))
        self.assertTrue(c.drive(lambda: c.out(5) == "色\x1b[31mhi\x1b[m\r\n".encode("utf-8")), c.bodies)
        c.cmd("tsize 5 120 40")
        self.assertTrue(until(lambda: t.sizes == [(120, 40)]))
        c.cmd("tclose 5")
        self.assertTrue(c.drive(lambda: c.has("tend 5 ")))
        self.assertEqual(c.has("tend 5 "), ["tend 5 %d" % pr.TERM_END_CLOSED])
        self.assertTrue(t.killed.is_set())

    def test_exit_code_and_unknown_numbers(self):
        c = self.client()
        c.cmd("tnew 1 - 80 24")
        self.op.made[0].finish(3)
        self.assertTrue(c.drive(lambda: c.has("tend 1 ")))
        self.assertEqual(c.has("tend 1 "), ["tend 1 3"])
        c.cmd("tin 9 %s" % b64u(b"x"))
        c.cmd("tsize 9 80 24")
        c.cmd("tclose 9")
        self.assertEqual(c.has("terr 9 "), ["terr 9 none"] * 3)

    def test_limits_and_dup(self):
        c = self.client()
        c.cmd("tnew 1 - 80 24")
        c.cmd("tnew 1 - 80 24")
        c.cmd("tnew 2 - 80 24")
        c.cmd("tnew 3 - 80 24")
        self.assertEqual(c.has("terr "), ["terr 1 dup", "terr 3 conn"])
        self.assertEqual(len(self.op.made), 2)
        # サーバー全体で 6 本
        others = [self.client(dev="d%d" % (i + 1)) for i in range(3)]
        for i, o in enumerate(others):
            o.cmd("tnew 1 - 80 24")
            o.cmd("tnew 2 - 80 24")
        late = self.client(dev="d4")
        late.cmd("tnew 1 - 80 24")
        self.assertEqual(late.has("terr "), ["terr 1 full"])
        self.assertEqual(self.hub.live(), 6)

    def test_spawn_error_words(self):
        c = self.client()
        self.op.fail = pr.TermSpawnError("deelev")
        c.cmd("tnew 1 - 80 24")
        self.op.fail = OSError("x")
        c.cmd("tnew 2 - 80 24")
        self.assertEqual(c.has("terr "), ["terr 1 deelev", "terr 2 fail"])
        for b in c.has("terr "):
            self.assertTrue(re.fullmatch(r"terr \d+ [a-z]{1,12}", b))

    def test_disconnect_closes_all(self):
        c = self.client()
        c.cmd("tnew 1 - 80 24")
        c.cmd("tnew 2 - 80 24")
        made = list(self.op.made)
        self.assertEqual(len(made), 2)
        c.close()
        self.assertTrue(until(lambda: all(t.killed.is_set() for t in made)), "接続が切れたら端末は全部閉じる")
        self.assertTrue(until(lambda: self.hub.live() == 0))

    def test_bad_form_cuts_connection(self):
        c = self.client()
        c.s.sendall((c.line("tnew 1 - 0 24") + "\n").encode())
        line = c.f.readline()
        while line and not line.startswith("ng "):   # 先に来る caps などを飛ばす
            line = c.f.readline()
        self.assertTrue(line.startswith("ng form"), line)
        self.assertEqual(c.f.readline(), "", "その後は閉じる")

    def test_off_when_not_allowed(self):
        """窓口が無い（config の term: false）サーバー・BLE の道は terr off。"""
        c = self.client()
        self.srv.term = None
        c.cmd("tnew 1 - 80 24")
        self.assertEqual(c.has("terr "), ["terr 1 off"])
        self.assertEqual(self.op.made, [])
        self.srv.term = self.hub
        sent = []
        with mock.patch.object(self.srv, "_send", lambda conn, s: sent.append(s)):
            tm = self.srv._term_cmd(None, T.KEY, "n", None, "tnew", (1, None, 80, 24), "x7pro", "ble", "p")
        self.assertIsNone(tm)
        self.assertEqual(len(sent), 1)
        self.assertTrue(sent[0].startswith("terr 1 off "))
        self.assertEqual(self.op.made, [], "BLE では起こさない")

    def test_no_content_in_log_over_the_wire(self):
        c = self.client()
        c.cmd("tnew 1 - 80 24")
        c.cmd("tin 1 %s" % b64u(b"WIRE-TYPED\r"))
        self.op.made[0].feed(b"WIRE-OUTPUT")
        self.assertTrue(c.drive(lambda: b"WIRE-OUTPUT" in c.out(1)))
        c.cmd("tclose 1")
        self.assertTrue(c.drive(lambda: c.has("tend ")))
        text = "\n".join(self.logs)
        self.assertIn("ターミナル", text)
        self.assertNotIn("WIRE-TYPED", text)
        self.assertNotIn("WIRE-OUTPUT", text)
        self.assertNotIn(b64u(b"WIRE-TYPED\r"), text)

    def test_notify_first_open_and_ten_minutes(self):
        c = self.client()
        c.cmd("tnew 1 - 80 24")
        self.assertEqual(self.srv.notifier.call_count, 1)
        kind = self.srv.notifier.call_args[0][0]
        self.assertEqual(kind, "termopen")
        self.assertEqual(self.srv.notifier.call_args[1]["name"], "x7pro")
        c.cmd("tnew 2 - 80 24")
        self.assertEqual(self.srv.notifier.call_count, 1, "10 分に 1 回まで")
        self.srv.term_noted["x7pro"] -= pr.TERM_NOTE_S + 1
        c.cmd("tclose 1")
        self.assertTrue(c.drive(lambda: c.has("tend 1 ")))
        c.cmd("tnew 1 - 80 24")
        self.assertEqual(self.srv.notifier.call_count, 2, "10 分過ぎたらまた知らせる")

    def test_own_device_is_log_only(self):
        """自分の端末（own）が開いた時は チャット・トーストを出さず記録の 1 行だけ。自分の端末でない端末は今まで通り。"""
        self.srv.own = lambda dev: dev == "x7pro"
        c = self.client()
        c.cmd("tnew 1 - 80 24")
        self.assertEqual(c.has("tok "), ["tok 1 conpty"], "自分の端末でも開く")
        self.assertEqual(self.srv.notifier.call_count, 0, "自分の端末は チャットへ出さない")
        self.assertTrue(any("自分の端末 x7pro" in ln for ln in self.logs), self.logs)
        d1 = self.client(dev="d1")
        d1.cmd("tnew 1 - 80 24")
        self.assertEqual(self.srv.notifier.call_count, 1)
        self.assertEqual(self.srv.notifier.call_args[0][0], "termopen")
        self.assertEqual(self.srv.notifier.call_args[1]["name"], "d1")
        self.assertNotIn("toast_only", self.srv.notifier.call_args[1], "自分の端末でない＝チャットとトースト")

    def test_own_device_toast_only_when_configured(self):
        """config の "own_toast": true なら自分の端末はトーストだけ（チャットへは出さない）。"""
        self.srv.own = lambda dev: True
        self.srv.own_toast = True
        c = self.client()
        c.cmd("tnew 1 - 80 24")
        self.assertEqual(self.srv.notifier.call_count, 1)
        self.assertTrue(self.srv.notifier.call_args[1].get("toast_only"))
        sent, toasts = [], []
        n = pr.Notifier({}, send=lambda *a: sent.append(a), toast=lambda *a: toasts.append(a))
        n("termopen", name="x7pro", where="Wi-Fi 1.2.3.4", toast_only=True)
        self.assertTrue(until(lambda: toasts))
        time.sleep(0.1)
        self.assertEqual(sent, [], "トーストだけ＝チャットへは送らない")
        quiet = pr.Notifier({}, send=lambda *a: sent.append(a), toast=None)
        quiet("termopen", name="x7pro", where="-", toast_only=True)
        time.sleep(0.1)
        self.assertEqual(sent, [], "トーストの無い PC では何もしない")

    def test_own_check_failure_notifies(self):
        def boom(dev):
            raise OSError("x")
        self.srv.own = boom
        c = self.client()
        c.cmd("tnew 1 - 80 24")
        self.assertEqual(self.srv.notifier.call_count, 1, "見分けられない＝知らせる側")

    def test_notify_failure_does_not_stop_open(self):
        self.srv.notifier.side_effect = RuntimeError("chat down")
        c = self.client()
        c.cmd("tnew 1 - 80 24")
        self.assertEqual(c.has("tok "), ["tok 1 conpty"])

    def test_notify_text_and_quiet_toast(self):
        sent, toasts = [], []
        n = pr.Notifier({}, send=lambda lv, title, text: sent.append((lv, title, text)), toast=lambda *a: toasts.append(a))
        n("termopen", name="x7pro", where="Wi-Fi 1.2.3.4")
        self.assertTrue(until(lambda: sent and toasts))
        self.assertEqual(sent[0][0], "ok")
        self.assertIn("x7pro", sent[0][2])
        self.assertIn("ターミナル", sent[0][1] + sent[0][2])
        self.assertIn("termopen", pr.NOTIFY_QUIET, "仕事中の窓を奪わない（最前面にしない）")
        self.assertEqual(toasts[0][2:], (False,))

    def test_config_switch(self):
        with mock.patch.object(pr, "IS_WIN", True):
            self.assertFalse(pr.term_enabled({}), "1.86.2: config に無ければ切（既定は閉じる）")
            self.assertTrue(pr.term_enabled({"term": True}))
            self.assertFalse(pr.term_enabled({"term": False}))
            self.assertFalse(pr.term_enabled({"term": "yes"}), "true 以外は入にしない")
        with mock.patch.object(pr, "IS_WIN", False):
            self.assertFalse(pr.term_enabled({"term": True}), "Linux の受け口では作らない")


# 画面のシェル（explorer）が無い所（SSH 越し等の画面の無いセッション）。製品の探し方（shell_process）とは別に、机のウィンドウの有無で見る
# ＝探し方が壊れた時に黙って飛ばさない
NO_SCREEN_SHELL = WIN and not ctypes.windll.user32.GetShellWindow()


def needs_screen_shell(always=False):
    """普段の権限の子を起こすのに画面のシェルが要る試験。always＝いつも要る・偽＝サーバーが昇格している時だけ要る。無ければ訳を付けて飛ばす。"""
    return unittest.skipIf(NO_SCREEN_SHELL and (always or pr._TermApi().elevated()), "画面のシェル（explorer）が無い（SSH 越し等）＝普段の権限の子を起こせない")


# 中継役（term-host・別の処理）でも PowerShell のプロファイルを読まないようにする台本: 親で差し替えた term_shell は子に届かない
HOST_WITHOUT_PROFILE = '''import sys
sys.path.insert(0, %r)
import pc_remote as pr
real = pr.term_shell
pr.term_shell = lambda pipe, *a, **k: real(pipe, *a, **k) if pipe else real(pipe, *a, **k).replace("-NoLogo", "-NoLogo -NoProfile", 1)
sys.exit(pr.main())
'''


@unittest.skipUnless(WIN, "ConPTY は Windows だけ")
class TermReal(unittest.TestCase):
    """本物の ConPTY・管・権限を落とした子（動いているサーバーは使わない・サーバーの関数を直に呼ぶ）。プロファイルは読まない（遅い・出力が混ざる）。"""

    TIMEOUT = 30

    def setUp(self):
        real = pr.term_shell

        def shell(pipe, exists=os.path.isfile):
            return real(pipe, exists).replace("-NoLogo", "-NoLogo -NoProfile", 1) if not pipe else real(pipe, exists)
        p = mock.patch.object(pr, "term_shell", shell)
        p.start()
        self.addCleanup(p.stop)
        self.acc = bytearray()
        self.hubs = []

    def host_without_profile(self):
        """権限を落とす道は中継役の中で PowerShell を起こす: 中継役を、プロファイル無しにしてから本体を呼ぶ台本に替える。"""
        d = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, d, True)
        script = os.path.join(d, "host.py")
        with open(script, "w", encoding="utf-8") as f:
            f.write(HOST_WITHOUT_PROFILE % os.path.dirname(os.path.abspath(pr.__file__)))
        p = mock.patch.object(pr, "__file__", script)
        p.start()
        self.addCleanup(p.stop)

    def open(self, **kw):
        hub = pr.TermHub(opener=lambda cwd, c, r: pr.win_term_open(cwd, c, r, **kw))
        self.hubs.append(hub)
        self.addCleanup(hub.close_all)
        tc = hub.conn("real")
        method = tc.new(1, "-", 100, 30)
        if method == "conpty" and not kw.get("lower"):   # 起動が数秒かかる＝最初の入力の待ち（プロンプト）が出てから打つ（Ctrl+C を起動中に打つと PowerShell が受けない）
            self.assertTrue(self.pump_until(tc, rb"PS [A-Za-z]:\\[^\r\n]*>"), bytes(self.acc)[-300:])
        return tc, method

    def pump_until(self, tc, pat, sec=None):
        end = time.time() + (sec or self.TIMEOUT)
        while time.time() < end:
            for kind, num, payload in tc.pump():
                if kind == "tout":
                    self.acc.extend(payload)
                else:
                    self.acc.extend(b"<TEND %d>" % payload if isinstance(payload, int) and payload >= 0 else b"<TEND neg>")
            if re.search(pat, bytes(self.acc)):
                return True
            time.sleep(0.03)
        return False

    def say(self, tc, text, pat, sec=None):
        self.acc.clear()
        tc.write(1, text.encode("utf-8"))
        return self.pump_until(tc, pat, sec)

    @staticmethod
    def alive(pid):
        out = subprocess.run(["tasklist", "/FI", "PID eq %d" % pid, "/NH"], capture_output=True, text=True).stdout
        return re.search(r"\b%d\b" % pid, out) is not None

    @needs_screen_shell()
    def test_conpty_hi_resize_close_and_no_leftovers(self):
        tc, method = self.open()
        self.assertEqual(method, "conpty")
        pid = tc.sessions[1].b.pid
        self.assertTrue(self.say(tc, "Write-Output ('h'+'i'+[string](1+2))\r", rb"hi3\r\n"), bytes(self.acc)[-300:])
        self.assertTrue(re.search(rb"\x1b\[", bytes(self.acc)), "色の印（ANSI）もそのまま運ぶ")
        tc.resize(1, 60, 20)
        self.assertTrue(self.say(tc, "Write-Output ('w='+$Host.UI.RawUI.WindowSize.Width)\r", rb"w=60"), bytes(self.acc)[-300:])
        # 孫（ping -t）を起こして、閉じたら木ごと消えるか
        self.assertTrue(self.say(tc, "$p = Start-Process ping.exe -ArgumentList '-t','127.0.0.1' -PassThru -WindowStyle Hidden; Write-Output ('PID='+$p.Id+'.')\r",
                                 rb"PID=\d+\."), bytes(self.acc)[-300:])
        gpid = int(re.search(rb"PID=(\d+)\.", bytes(self.acc)).group(1))
        self.assertTrue(self.alive(pid) and self.alive(gpid))
        tc.close(1)
        self.assertTrue(self.pump_until(tc, rb"<TEND neg>", 15))
        self.assertTrue(until(lambda: not self.alive(pid) and not self.alive(gpid), 10), "閉じたら子も孫も残らない")
        self.assertEqual(self.hubs[0].live(), 0)

    @needs_screen_shell()
    def test_disconnect_leaves_no_children(self):
        tc, method = self.open()
        pid = tc.sessions[1].b.pid
        self.assertTrue(self.say(tc, "$p = Start-Process ping.exe -ArgumentList '-t','127.0.0.1' -PassThru -WindowStyle Hidden; Write-Output ('PID='+$p.Id+'.')\r",
                                 rb"PID=\d+\."), bytes(self.acc)[-300:])
        gpid = int(re.search(rb"PID=(\d+)\.", bytes(self.acc)).group(1))
        tc.close_all()   # 接続が切れた時と同じ
        self.assertTrue(until(lambda: not self.alive(pid) and not self.alive(gpid), 10), "切れたら子が残らない（tasklist）")

    @needs_screen_shell()
    def test_ctrl_c_stops_a_running_command(self):
        tc, _ = self.open()
        tc.write(1, b"Start-Sleep 60\r")
        time.sleep(2)
        back = False
        for _ in range(4):   # 重い時は Start-Sleep が始まる前に届くことがある＝プロンプトが戻るまで数回打つ
            self.acc.clear()
            tc.write(1, b"\x03")
            if self.pump_until(tc, rb"PS [A-Za-z]:\\[^\r\n]*> ", 6):
                back = True
                break
        self.assertTrue(back, "Ctrl+C で止まってプロンプトに戻る")   # 打ち込みの途中の字は PowerShell が捨てる＝戻ってから打つ
        self.assertTrue(self.say(tc, "Write-Output ('a'+'live')\r", rb"alive\r\n", 20), bytes(self.acc)[-300:])

    @needs_screen_shell()
    def test_pipe_fallback(self):
        tc, method = self.open(force_pipe=True)
        self.assertEqual(method, "pipe", "ConPTY が使えない時は管で起こす（方式を相手に知らせる）")
        self.assertTrue(self.say(tc, "Write-Output ('h'+'i'+[string](1+2))\r", rb"hi3"), bytes(self.acc)[-300:])
        self.assertFalse(re.search(rb"\x1b\[", bytes(self.acc)), "管は色なし")
        self.assertTrue(self.say(tc, "Write-Output '日本語'\r", "日本語".encode("utf-8")), "UTF-8 で返す")
        pid = tc.sessions[1].b.pid
        tc.close(1)
        self.assertTrue(until(lambda: not self.alive(pid), 10))

    @needs_screen_shell(always=True)
    def test_lowered_path_goes_through_the_host_and_leaves_no_children(self):
        """最上の権限の道（explorer の子の中継役が ConPTY を持つ）を強制して、木ごと止まることまで。"""
        tc, method = self.open(lower=True)
        self.assertEqual(method, "conpty")
        self.assertEqual(type(tc.sessions[1].b).__name__, "_HostTerm")
        pid = tc.sessions[1].b.pid
        self.assertTrue(self.say(tc, "$p = Start-Process ping.exe -ArgumentList '-t','127.0.0.1' -PassThru -WindowStyle Hidden; Write-Output ('PID='+$p.Id+'.')\r",
                                 rb"PID=\d+\.", 60), bytes(self.acc)[-300:])
        gpid = int(re.search(rb"PID=(\d+)\.", bytes(self.acc)).group(1))
        self.assertTrue(self.alive(pid) and self.alive(gpid))
        tc.resize(1, 70, 20)
        self.assertTrue(self.say(tc, "Write-Output ('w='+$Host.UI.RawUI.WindowSize.Width)\r", rb"w=70", 30), bytes(self.acc)[-300:])
        tc.close_all()
        self.assertTrue(until(lambda: not self.alive(pid) and not self.alive(gpid), 15), "中継役も PowerShell も孫も残らない")

    @needs_screen_shell()
    def test_marker_env_reaches_the_shell(self):
        """端末の子（本物の PowerShell）に TACT_TERM=1（プロファイルが重い物を飛ばす印）。
        最上の権限の道（中継役）は中継役の中でプロファイルを読む＝重いプロファイルの台では待てない＝渡す環境は MarkerEnvTest で見る。"""
        tc, _ = self.open()
        self.assertTrue(self.say(tc, "Write-Output ('T='+$env:TACT_TERM+'.')\r", rb"T=1\.", 60), bytes(self.acc)[-300:])

    def test_no_shell_process_means_deelev_and_nothing_started(self):
        """explorer が取れない（別のセッションの ssh 等）時は起こさない。"""
        api = pr._TermApi()
        with mock.patch.object(pr._TermApi, "shell_process", side_effect=pr.TermSpawnError("deelev", "no-shell")):
            with self.assertRaises(pr.TermSpawnError) as e:
                pr.win_term_open("C:\\", 80, 24, lower=True)
        self.assertEqual(e.exception.word, "deelev")
        hub = pr.TermHub(opener=lambda cwd, c, r: pr.win_term_open(cwd, c, r, lower=True))
        self.addCleanup(hub.close_all)
        with mock.patch.object(pr._TermApi, "shell_process", side_effect=pr.TermSpawnError("deelev", "no-shell")):
            with self.assertRaises(pr.TermErr) as e:
                hub.conn("x").new(1, "-", 80, 24)
        self.assertEqual(str(e.exception), "deelev")
        self.assertEqual(hub.live(), 0)
        self.assertTrue(api.shell_process)

    def test_bad_token_after_start_stops_the_child(self):
        """起こした後の確かめが外れたら、止まったままの子を動かさず止める（ResumeThread を呼ばない）。"""
        api = pr._TermApi()
        resume = mock.Mock(wraps=api.k.ResumeThread)
        term = mock.Mock(wraps=api.k.TerminateProcess)
        with mock.patch.object(api.k, "ResumeThread", resume), mock.patch.object(api.k, "TerminateProcess", term), \
                mock.patch.object(pr._TermApi, "token_safe", return_value=(False, "admins")):
            with self.assertRaises(pr.TermSpawnError) as e:
                api.open('"%s" /c exit' % pr.sys_exe("cmd"), "C:\\", dict(os.environ), 80, 24, False, False)
        self.assertEqual(e.exception.word, "deelev")
        resume.assert_not_called()
        term.assert_called_once()

    def test_no_job_means_no_child(self):
        api = pr._TermApi()
        resume = mock.Mock(wraps=api.k.ResumeThread)
        # 子の権限の判定は通す形に固定（昇格した台では判定が先に断る）。ジョブに入れられない子は動かさない＝何も走らない
        with mock.patch.object(api.k, "ResumeThread", resume), mock.patch.object(pr._TermApi, "_job", return_value=None), \
                mock.patch.object(pr._TermApi, "token_safe", return_value=(True, "ok")):
            with self.assertRaises(pr.TermSpawnError) as e:
                api.open('"%s" /c exit' % pr.sys_exe("cmd"), "C:\\", dict(os.environ), 80, 24, False, False)
        self.assertEqual(e.exception.word, "fail", "木ごと止められない子は起こさない")
        resume.assert_not_called()

    @needs_screen_shell()
    def test_ctrl_c_ignore_flag_is_restored(self):
        api = pr._TermApi()
        was = api.ctrl_c_ignored()
        self.assertIsNotNone(was)
        self.addCleanup(lambda: api.k.SetConsoleCtrlHandler(None, bool(was)))
        for want in (True, False):
            api.k.SetConsoleCtrlHandler(None, want)
            tc, _ = self.open()
            self.assertEqual(api.ctrl_c_ignored(), want, "起こした後は元の印へ戻す")
            tc.close_all()

    def test_current_token_verdict_matches_facts(self):
        api = pr._TermApi()
        facts = api.token_facts(api.k.GetCurrentProcess())
        self.assertIsNotNone(facts)
        self.assertEqual(api.token_safe(api.k.GetCurrentProcess()), pr.term_token_verdict(facts))
        if not api.elevated():
            self.assertEqual(api.token_safe(api.k.GetCurrentProcess()), (True, "ok"), "昇格していない道具は普段の権限")

    @needs_screen_shell(always=True)
    def test_lowered_token_runs_at_medium(self):
        """最上の権限のサーバーでも、端末は利用者の権限（整合性「中」・管理者の印は拒否のみ）で起こす。ここでは落とす道を強制して確かめる。"""
        self.host_without_profile()
        tc, method = self.open(lower=True)
        self.assertEqual(method, "conpty")
        self.assertTrue(self.say(tc, "& \"$env:SystemRoot\\System32\\whoami.exe\" /groups | Where-Object { $_ -match 'Mandatory Label' }\r", rb"Mandatory Label\\Medium Mandatory Level"),
                        bytes(self.acc)[-400:])
        self.assertTrue(self.say(tc, "Write-Output ('o'+'k'+[string](5+5))\r", rb"ok10\r\n"))

    def test_elevation_probe(self):
        api = pr._TermApi()
        self.assertIn(api.elevated(), (True, False))
        self.assertTrue(api.conpty, "この PC は ConPTY が使える")


@unittest.skipUnless(WIN, "ConPTY は Windows だけ")
class TermRealServerTest(unittest.TestCase):
    """本物の端末を TLS の線の上で（tnew → tin → tout → tclose）。"""

    @needs_screen_shell()
    def test_end_to_end(self):
        real = pr.term_shell
        with mock.patch.object(pr, "term_shell", lambda pipe, exists=os.path.isfile: real(pipe, exists).replace("-NoLogo", "-NoLogo -NoProfile", 1) if not pipe else real(pipe, exists)):
            keys = {"x7pro": pr.Entry(T.KEY, "127.0.0.3", "S", None, True)}
            srv = pr.Server(pr.Pad(T.FakeInj()), port=0, keys=lambda: keys, idle=10.0, ctx=pr.server_ctx(T.TEST_CERT, T.TEST_KEYF))
            srv.term = pr.TermHub()
            threading.Thread(target=srv.serve_forever, daemon=True).start()
            self.addCleanup(srv.close)
            c = TermClient(srv.port)
            self.addCleanup(c.close)
            c.cmd("ping")
            c.cmd("tnew 1 - 100 30")
            self.assertEqual(c.has("tok "), ["tok 1 conpty"])
            pid = srv.term.conns and next(iter(srv.term.conns)).sessions[1].b.pid
            c.cmd("tin 1 %s" % b64u(b"Write-Output ('h'+'i'+[string](1+2))\r"))
            self.assertTrue(c.drive(lambda: b"hi3\r\n" in c.out(1), 30), c.out(1)[-300:])
            c.cmd("tclose 1")
            self.assertTrue(c.drive(lambda: c.has("tend 1 "), 15))
            self.assertTrue(until(lambda: not TermReal.alive(pid), 10))


if __name__ == "__main__":
    unittest.main()
