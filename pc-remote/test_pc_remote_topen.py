"""（user）の試験: 会話を PC の画面のターミナルのウィンドウで開く（caps topen・「topen <local_id> auto|fork」・訳 topened）。
開き方の表（topen_plan＝会話の種類ごと）・ウィンドウの中の引数（topen_argv）・ウィンドウを起こす命令行（topen_cmdline）・形の確かめ・サーバーの往復
（偽のウィンドウの担当・Wa-Ai が持っている attach を先に閉じる・止めるスイッチ・同じ会話を 2 本並べない）。本物のウィンドウは開かない。
test_pc_remote_clisay.py の道具（偽の claude agents --json・偽の attach）を借りる。"""
import base64
import os
import threading
import time
import types
import unittest
from unittest import mock

import pc_remote as pr
import test_pcr_term as PT
import test_pc_remote as T
import test_pc_remote_cliall as C
import test_pc_remote_clisay as S
from test_pc_remote import setUpModule, tearDownModule   # noqa: F401 — 昇格していない前提で回す（以前の固定）

S1, S3 = C.S1, C.S3
CX = "019a0000-0000-7000-8000-0000000000ee"
AG = "0b3c54d5-0462-499c-b887-756d348a6a5a"
EXE = "C:/x/claude.exe"


class PlanTest(C.CliAllBase):
    """topen_plan: 会話の種類ごとの開き方（Claude の裏の会話＝attach・ほかの Claude＝fork・Codex は錠で resume か fork・
    Antigravity は agy の CLI の会話だけ resume・ほかは nocli）。mode fork はいつも別の会話。"""

    def plan(self, card, mode="auto", thread=None, held=False, agy=True):
        return pr.topen_plan(card, mode, thread, held=lambda t: held, agy_cli=lambda s: agy, root=self.root)

    def test_claude(self):
        bg = {"lid": "local_" + S1, "cli": [S1], "cliall": True, "bg": True}
        self.assertEqual(self.plan(bg), ("ccli", "attach", S1), "裏の会話は同じ会話へ attach")
        self.assertEqual(self.plan(bg, "fork"), ("ccli", "fork", S1))
        self.assertEqual(self.plan(dict(bg, bg=False)), ("ccli", "fork", S1), "裏でない（端末・済んだ）会話は別の会話")
        self.assertEqual(self.plan(dict(bg, cli=["../x"])), "gone")
        # Claude のアプリのカード: 番号のうち記録がある物で fork・記録が無ければ gone
        app = {"lid": "local_aaaaaaaa-0000-4000-8000-00000000000a", "cli": [S3, S1]}
        self.assertEqual(self.plan(app), "gone")
        self.put(S3, [T.conv_line("user", "アプリの発言")])
        self.assertEqual(self.plan(app), ("ccli", "fork", S3))
        self.assertEqual(self.plan(None), "gone")

    def test_agents(self):
        self.put(S1, [T.conv_line("user", "Wa-Ai が起こした会話")])
        card = {"lid": "local_" + S1, "agent": "ccli", "tid": S1, "live": True}
        self.assertEqual(self.plan(card, thread={"kind": "ccli"}), ("ccli", "fork", S1), "受け口が起こした Claude（claude -p）は別の会話")
        self.assertEqual(self.plan(dict(card, tid=S3), thread={"kind": "ccli", "resume": S1}), ("ccli", "fork", S1), "続きの番号があればそれ")
        self.assertEqual(self.plan(dict(card, tid=S3, lid="local_" + S3), thread={"kind": "ccli"}), "gone", "まだ記録が無い")
        self.assertEqual(self.plan(dict(card, agent="claude"), thread={}), ("ccli", "fork", S1), "Claude（裏）の exec の会話")
        cx = {"lid": "local_" + S3, "agent": "xcli", "tid": S3}
        self.assertEqual(self.plan(cx, thread={"resume": CX}), ("xcli", "resume", CX))
        self.assertEqual(self.plan(cx, thread={"resume": CX}, held=True), ("xcli", "fork", CX), "Wa-Ai か別の処理が開いている＝別の会話")
        self.assertEqual(self.plan(cx, "fork", thread={"resume": CX}), ("xcli", "fork", CX))
        self.assertEqual(self.plan(cx, thread={}), "gone", "まだ Codex の番号が無い")
        ag = {"lid": "local_" + S3, "agent": "gcli", "tid": S3}
        self.assertEqual(self.plan(ag, thread={"resume": AG}), ("gcli", "resume", AG))
        self.assertEqual(self.plan(ag, thread={"resume": AG}, agy=False), "nocli", "agy の CLI の会話の置き場に無い")
        self.assertEqual(self.plan(ag, "fork", thread={"resume": AG}), "nocli", "agy に fork は無い")
        self.assertEqual(self.plan(ag, thread={"resume": AG, "slot": "C:/orca/slot"}), "nocli", "Orca の会話を借りた物")
        for kind in ("gemini", "codex", "local"):
            self.assertEqual(self.plan({"lid": "local_" + S3, "agent": kind, "tid": S3}, thread={}), "nocli", kind)

    def test_natives(self):
        cx = {"lid": "local_" + CX, "src": "codex", "ro": True}
        self.assertEqual(self.plan(cx), ("xcli", "resume", CX), "開いている処理が無い Codex の会話は同じ会話")
        self.assertEqual(self.plan(cx, held=True), ("xcli", "fork", CX))
        ag = {"lid": "local_" + AG, "src": "gemini", "ro": True}
        self.assertEqual(self.plan(ag), ("gcli", "resume", AG))
        self.assertEqual(self.plan(ag, agy=False), "nocli", "Antigravity のアプリの会話は agy の CLI から開けない")
        self.assertEqual(self.plan(dict(ag, orca=True)), "nocli")
        self.assertEqual(self.plan({"lid": "local_" + AG, "src": "cursor", "ro": True}), "nocli")

    def test_agy_cli_store(self):
        os.makedirs(os.path.join(self.root, "conversations"))
        self.assertFalse(pr.topen_agy_cli(AG, root=self.root))
        open(os.path.join(self.root, "conversations", AG + ".db"), "wb").close()
        self.assertTrue(pr.topen_agy_cli(AG, root=self.root))
        self.assertFalse(pr.topen_agy_cli("../" + AG, root=self.root))


class ArgvTest(unittest.TestCase):
    def test_argv(self):
        self.assertEqual(pr.topen_argv("ccli", "attach", S1, EXE), [EXE, "attach", S1.split("-")[0]], "attach は短い番号")
        self.assertEqual(pr.topen_argv("ccli", "fork", S1, EXE), [EXE, "--resume", S1, "--fork-session"])
        self.assertEqual(pr.topen_argv("xcli", "resume", CX, "C:/n/codex.cmd"), ["C:/n/codex.cmd", "resume", CX])
        self.assertEqual(pr.topen_argv("xcli", "fork", CX, "codex"), ["codex", "fork", CX])
        self.assertEqual(pr.topen_argv("gcli", "resume", AG, "agy"), ["agy", "--conversation", AG])
        for bad in (("gcli", "fork", AG), ("ccli", "attach", "-x"), ("ccli", "open", S1), ("zz", "resume", S1)):
            with self.assertRaises(ValueError, msg=bad):
                pr.topen_argv(*bad, EXE)

    def script(self, cmd):
        enc = cmd.rsplit(" ", 1)[1]
        return base64.b64decode(enc).decode("utf-16-le")

    def test_cmdline(self):
        argv = ["C:/Program Files/it's ‘q’/claude.exe", "attach", "11111111"]
        cmd, console = pr.topen_cmdline(argv, "C:\\作業 1\\", "C:/w/wt.exe", "C:/p/pwsh.exe")
        self.assertFalse(console, "wt は自分の窓を出す")
        self.assertTrue(cmd.startswith('C:/w/wt.exe -w new new-tab -d "C:\\作業 1\\\\" -- C:/p/pwsh.exe -NoLogo -NoProfile -NoExit -EncodedCommand '), cmd)
        self.assertEqual(self.script(cmd), "& 'C:/Program Files/it''s ‘‘q’’/claude.exe' 'attach' '11111111'", "一重引用の字は重ねる")
        cmd2, console2 = pr.topen_cmdline(argv, "C:\\a;b", "C:/w/wt.exe", "C:/p/pwsh.exe")
        self.assertTrue(console2 and cmd2.startswith("C:/p/pwsh.exe -NoLogo"), "「;」のある作業フォルダは wt を使わない")
        cmd3, console3 = pr.topen_cmdline(argv, "C:\\a", None, "C:/p/pwsh.exe")
        self.assertTrue(console3 and "wt" not in cmd3, "wt が無ければ PowerShell の窓")
        self.assertEqual(self.script(cmd3), self.script(cmd))

    def test_wt_lookup(self):
        self.assertEqual(pr.topen_wt(which=lambda n: "C:/w/wt.exe", exists=lambda p: True), "C:/w/wt.exe")
        with mock.patch.dict(os.environ, {"LOCALAPPDATA": "C:/L"}):
            got = pr.topen_wt(which=lambda n: None, exists=lambda p: p.replace("\\", "/") == "C:/L/Microsoft/WindowsApps/wt.exe")
            self.assertEqual(got.replace("\\", "/"), "C:/L/Microsoft/WindowsApps/wt.exe")
            self.assertIsNone(pr.topen_wt(which=lambda n: None, exists=lambda p: False))

    def test_parse(self):
        lid = "local_" + S1
        self.assertEqual(pr.check_args("topen", [lid, "auto"]), (lid, "auto"))
        self.assertEqual(pr.check_args("topen", [lid, "fork"]), (lid, "fork"))
        for bad in ([lid], [lid, "x"], [S1, "auto"], [lid, "auto", "1"]):
            with self.assertRaises(pr.Bad, msg=bad):
                pr.check_args("topen", bad)


class ReleaseTest(unittest.TestCase):
    """CliSay.release: 持っている attach を閉じる（take 済みでも閉じる・drop はしない）。持っていなければ False。"""

    def test_release(self):
        fakes = []
        cs = pr.CliSay(opener=lambda sid, cols, rows: fakes.append(S.FakeAttach()) or fakes[-1], which=lambda k: EXE, **S.FAST)
        self.assertTrue(cs.take(S1))
        self.assertFalse(cs.release(S1))
        f, _ = cs._open(S1)
        f["keep"], f["used"] = (lambda: True), cs.mono()
        cs.held[S1] = f
        self.assertTrue(cs.release(S1))
        self.assertEqual(cs.held, {})
        self.assertIn(b"\x1a", fakes[0].writes, "Ctrl+Z で抜けてから閉じる")
        self.assertTrue(cs.busy(S1), "take した側が drop する")
        cs.drop(S1)


class LiveReleaseTest(unittest.TestCase):
    """Agents.live_release: Wa-Ai が生かしている処理を閉じる（考え中・許可待ち・起こしている最中は busy）。"""

    class Live:
        def __init__(self, busy=False, perm=None):
            self.alive, self.busy, self.perm, self.closing, self.closed = True, busy, perm, False, False

        def perm_now(self):
            return self.perm

        def close(self):
            self.closed, self.alive = True, False

    def test_release(self):
        ag = types.SimpleNamespace(lock=threading.Lock(), live={}, starting=set())
        rel = lambda tid: pr.Agents.live_release(ag, tid)   # noqa: E731
        self.assertEqual(rel("t1"), "ok", "元から無い")
        ag.live["t1"] = self.Live(busy=True)
        self.assertEqual(rel("t1"), "busy")
        ag.live["t1"] = self.Live(perm=("p1", "x"))
        self.assertEqual(rel("t1"), "busy")
        ag.live["t1"] = self.Live()
        ag.starting.add("t1")
        self.assertEqual(rel("t1"), "busy")
        ag.starting.clear()
        self.assertEqual(rel("t1"), "ok")
        self.assertTrue(ag.live["t1"].closed and ag.live["t1"].closing)


class _Lines:
    """試験の相手（T.Client）の読み口の包み: topened の行（印を確かめて）を c.conv へ入れ、ほかの行はそのまま返す
    （共通の T.Client の知らせの並びは触らない）。"""

    def __init__(self, c):
        self.c, self.f = c, c.f

    def readline(self):
        while True:
            r = self.f.readline()
            if r.startswith("topened "):
                body, mac = r.strip().rsplit(" ", 1)
                assert pr.sign_reply(self.c.key, self.c.nonce, body) == mac, r
                self.c.conv = getattr(self.c, "conv", []) + [body]
                continue
            return r

    def __getattr__(self, name):
        return getattr(self.f, name)


def client(port):
    c = T.Client(port)
    c.f = _Lines(c)
    return c


class TopenServerTest(S.CliSayServerTest):
    """サーバー: caps topen・「topen」の往復（偽のウィンドウの担当）・止めるスイッチ・Wa-Ai が持っている attach を先に閉じる・送っている最中は busy。"""
    locals().update({n: None for n in dir(S.CliSayServerTest) if n.startswith("test_")})   # 土台の試験は回さない

    def setUp(self):
        super().setUp()
        self.wins = []
        self.srv.topen = lambda argv, cwd: self.wins.append((argv, cwd)) or "wt"
        p = mock.patch.object(pr, "conv_root", lambda: self.root)
        p.start()
        self.addCleanup(p.stop)

    def topen(self, c, lid=None, mode="auto"):
        lid = lid or self.lid
        c.conv = []
        self.assertTrue(c.send("topen %s %s" % (lid, mode)).startswith("ok "))
        got = self.until(c, lambda x: x.startswith("topened %s " % lid), sec=5).split(" ")
        return got[2], got[3]

    def test_caps(self):
        self.assertIn(" topen", self.srv.caps())
        self.assertNotIn(" topen", self.srv.caps(route="ble"))
        self.srv.topen = None
        self.assertNotIn(" topen", self.srv.caps())

    def test_open_bg_attach_and_fork(self):
        c = client(self.srv.port)
        c.send("ping")
        with mock.patch.object(pr, "claude_which", lambda: EXE):
            self.assertEqual(self.topen(c), ("ok", "attach"))
            self.assertEqual(self.wins[-1][0], [EXE, "attach", S1.split("-")[0]])
            self.assertEqual(self.topen(c, mode="fork"), ("ok", "fork"))
            self.assertEqual(self.wins[-1][0], [EXE, "--resume", S1, "--fork-session"])
            self.assertEqual(self.topen(c, "local_" + S3), ("ok", "fork"), "端末の会話は別の会話")
            self.assertEqual(self.topen(c, "local_aaaaaaaa-0000-4000-8000-00000000000a"), ("gone", "-"), "記録の無いアプリの会話")
            self.assertEqual(self.topen(c, "local_" + C.S4), ("gone", "-"), "一覧に無い会話")
        self.assertFalse(self.srv.clisay.busy(S1), "送る係を返す")
        c.close()

    def test_releases_held_attach_first(self):
        c = client(self.srv.port)
        c.send("ping")
        self.assertTrue(self.srv.clisay.take(S1))
        f, _ = self.srv.clisay._open(S1)
        f["keep"], f["used"] = (lambda: True), self.srv.clisay.mono()
        self.srv.clisay.held[S1] = f
        self.srv.clisay.drop(S1)
        order = []
        self.srv.topen = lambda argv, cwd: order.append(("win", dict(self.srv.clisay.held))) or "wt"
        with mock.patch.object(pr, "claude_which", lambda: EXE):
            self.assertEqual(self.topen(c), ("ok", "attach"))
        self.assertEqual(order, [("win", {})], "窓を開く前に Wa-Ai の attach を閉じた")
        self.assertIn(b"\x1a", self.fakes[0].writes)
        self.assertTrue(self.srv.clisay.take(S1), "送っている最中")
        with mock.patch.object(pr, "claude_which", lambda: EXE):
            self.assertEqual(self.topen(c), ("busy", "attach"))
        self.srv.clisay.drop(S1)
        c.close()

    def test_refusals(self):
        c = client(self.srv.port)
        c.send("ping")
        self.mode[0] = "strict"
        self.assertEqual(self.topen(c), ("stop", "-"))
        self.mode[0] = "warn"
        with mock.patch.object(pr, "claude_which", lambda: None):
            self.assertEqual(self.topen(c), ("none", "attach"), "claude が無い")

        def boom(argv, cwd):
            raise pr.TermSpawnError("deelev", "no-shell")
        self.srv.topen = boom
        with mock.patch.object(pr, "claude_which", lambda: EXE):
            self.assertEqual(self.topen(c), ("deelev", "attach"))
        self.assertEqual(self.srv.topen_busy, set())
        self.srv.topen = None
        self.assertEqual(self.topen(c), ("none", "-"), "窓の係が無い受け口")
        c.close()

    def test_cwd_and_log(self):
        self.state[0]["cwd"] = self.root
        self.agents_out = pr.json.dumps(self.state).encode()
        self.srv.cliall.hurry()
        c = client(self.srv.port)
        c.send("ping")
        with mock.patch.object(pr, "claude_which", lambda: EXE), mock.patch.object(pr, "log") as lg:
            deadline = time.time() + 5
            while time.time() < deadline and self.srv.cards.find(self.lid).get("cwd") != self.root:
                time.sleep(0.1)
            self.assertEqual(self.topen(c), ("ok", "attach"))
        self.assertEqual(os.path.normcase(self.wins[-1][1]), os.path.normcase(self.root), "会話の作業フォルダで開く")
        text = " ".join(str(a) for call in lg.call_args_list for a in call.args)
        self.assertIn("ターミナルで開く", text)
        self.assertNotIn(S1, text, "長い番号は記録に書かない（頭だけ）")
        c.close()

    def test_topen_attach_marks_pcterm_and_csay_is_refused(self):
        self.srv.clisay.watched = lambda sid: True   # ウィンドウが attach している
        c = client(self.srv.port)
        c.send("ping")
        self.assertFalse(self.srv.cli_pcterm(self.lid))
        with mock.patch.object(pr, "claude_which", lambda: EXE):
            self.assertEqual(self.topen(c, mode="fork"), ("ok", "fork"))
            self.assertFalse(self.srv.cli_pcterm(self.lid), "別の会話（fork）は窓と取り合わない")
            self.assertEqual(self.topen(c), ("ok", "attach"))
        self.assertTrue(self.srv.cli_pcterm(self.lid) and self.srv.cli_pcterm(S1), "外から読める（lid でも番号でも）")
        self.assertEqual(self.csay(c, "続けて"), "pcterm")
        c.conv = []
        self.assertTrue(c.send("cli stop " + self.lid).startswith("ok "))
        self.assertEqual(self.until(c, lambda x: x.startswith("cli did %s stop " % self.lid), sec=5).split(" ")[4], "pcterm")
        self.assertEqual(self.opened, [], "attach を開いていない（窓を止めない）")
        # ターミナルを閉じた（attach が無い）＝また送れる
        self.srv.clisay.watched = lambda sid: False
        self.srv.clisay.pcterm[S1]["chk"] = -1e9
        self.assertFalse(self.srv.cli_pcterm(self.lid))
        self.assertEqual(self.csay(c, "続けて"), "ok")
        c.close()


class TconvTest(TopenServerTest):
    """会話の続きを、別のウィンドウでなくターミナルの口の端末で開く。"""
    locals().update({n: None for n in dir(TopenServerTest) if n.startswith("test_")})

    def setUp(self):
        super().setUp()
        self.op = PT.Opener()
        self.srv.term = pr.TermHub(opener=self.op)
        self.tm = self.srv.term.conn("pc")
        self.addCleanup(self.tm.close_all)

    def conv(self, num=1, lid=None):
        return self.srv._term_conv(self.tm, num, lid or self.lid, 90, 30)

    def test_types_the_same_command_as_the_window_and_marks_pcterm(self):
        self.srv.clisay.watched = lambda sid: True
        with mock.patch.object(pr, "claude_which", lambda: EXE):
            self.assertEqual(self.conv(), ("ok", "conpty"))
        self.assertEqual(self.wins, [], "別の窓は開かない")
        self.assertEqual(self.op.args[0][1:], (90, 30))
        want = ("& '%s' 'attach' '%s'\r" % (EXE, S1.split("-")[0])).encode()
        self.assertTrue(PT.until(lambda: b"".join(self.op.made[0].written) == want), self.op.made[0].written)
        self.assertTrue(self.srv.cli_pcterm(self.lid), "端末が attach している間は Wa-Ai から送らない")
        self.assertEqual(self.srv.topen_busy, set())
        self.assertFalse(self.srv.clisay.busy(S1), "送る係を返す")

    def test_refusals_use_words_that_close_the_terminal(self):
        with mock.patch.object(pr, "claude_which", lambda: None):
            self.assertEqual(self.conv()[0], "nocliexe")
        with mock.patch.object(pr, "claude_which", lambda: EXE):
            self.assertEqual(self.conv(lid="local_" + C.S4)[0], "gone")
            self.assertTrue(self.srv.clisay.take(S1))
            self.assertEqual(self.conv()[0], "convbusy", "busy は「その入力だけ届かなかった」の意味なので使わない")
            self.srv.clisay.drop(S1)
            self.op.fail = pr.TermSpawnError("deelev", "x")
            self.assertEqual(self.conv()[0], "deelev")
            self.assertFalse(self.srv.cli_pcterm(self.lid), "開けなければ印を付けない")
            self.mode[0] = "strict"
            self.assertEqual(self.conv()[0], "off")
        self.assertEqual(self.op.made, [])

    def test_args_and_caps(self):
        self.assertEqual(pr.check_args("tconv", ["3", self.lid, "90", "30"]), (3, self.lid, 90, 30))
        for bad in (["3", self.lid, "90"], ["x", self.lid, "90", "30"], ["3", "../x", "90", "30"], ["3", self.lid, "0", "30"], ["3", self.lid, "90", "201"]):
            with self.assertRaises(pr.Bad, msg=bad):
                pr.check_args("tconv", bad)
        with mock.patch.object(self.srv, "term_ok", lambda route, dev: True):
            self.assertIn(" tconv", self.srv.caps("usb", "x"))
            self.srv.topen = None
            self.assertNotIn(" tconv", self.srv.caps("usb", "x"), "会話を開く係が無ければ言わない")
        self.assertNotIn(" tconv", self.srv.caps("usb", "x"), "ターミナルを使えない端末には言わない")


class PcTermTest(unittest.TestCase):
    """CliSay: 別のウィンドウが attach した（「Session opened in another window」）＝Wa-Ai の attach を閉じ、その会話へは attach しない（pcterm）。
    閉じた（cli_watched が偽・会話の記録が無い）＝外す。ウィンドウの attach を一度も見ない間は PCTERM_GRACE_S まで外さない。"""

    def setUp(self):
        self.t = [0.0]   # 時計を進める分（本物の時計に足す＝画面待ちは本物の時間で進む）
        self.w = [True]
        self.fakes = []
        self.cs = pr.CliSay(opener=self.opener, which=lambda k: EXE, mono=lambda: time.monotonic() + self.t[0], watched=lambda sid: self.w[0], **S.FAST)

    def opener(self, sid, cols, rows):
        f = S.FakeAttach()
        self.fakes.append(f)
        return f

    def hold(self):
        self.assertTrue(self.cs.take(S1))
        f, _ = self.cs._open(S1)
        f["keep"], f["used"] = (lambda: True), self.cs.mono()
        self.cs.held[S1] = f
        self.cs.drop(S1)
        return f

    def kick(self, i=0):
        self.fakes[i].q.put(b"\x1b[H\x1b[?25hSession opened in another window\r\n")
        deadline = time.time() + 2
        while time.time() < deadline and not any(s["st"].get("kicked") for s in self.cs.held.values()):
            time.sleep(0.01)

    def test_kicked_held_attach_refuses_and_does_not_reattach(self):
        self.hold()
        self.kick()
        self.assertTrue(self.cs.take(S1))
        self.assertEqual(self.cs.send(S1, "続けて"), "pcterm")
        self.assertEqual(len(self.fakes), 1, "開き直さない（開き直すと窓を止める）")
        self.assertNotIn(b"\r", self.fakes[0].writes)
        self.assertTrue(self.cs.pcterm_on(S1))
        self.assertTrue(self.cs.take(S1))
        self.assertEqual(self.cs.send(S1, "もう一度"), "pcterm")
        self.assertTrue(self.cs.take(S1))
        self.assertEqual(self.cs.interrupt(S1), "pcterm")
        self.assertEqual(len(self.fakes), 1)
        self.assertFalse(self.cs.busy(S1), "drop する")
        # ウィンドウが閉じた（attach が無い）＝外す・また開ける
        self.w[0] = False
        self.t[0] += pr.PCTERM_CHECK_S
        self.assertFalse(self.cs.pcterm_on(S1))
        self.assertTrue(self.cs.take(S1))
        self.assertEqual(self.cs.send(S1, "続けて"), "ok")
        self.assertEqual(len(self.fakes), 2)

    def test_sweep_closes_a_kicked_held_attach(self):
        self.hold()
        self.kick()
        self.cs.sweep()
        self.assertEqual(self.cs.held, {})
        self.assertIn(b"\x1a", self.fakes[0].writes, "抜けて閉じる")
        self.assertTrue(self.cs.pcterm_on(S1))

    def test_kicked_while_typing_does_not_press_enter(self):
        def opener(sid, cols, rows):
            f = S.FakeAttach(on_text=lambda f: f.q.put(b"Session opened in another window"))
            self.fakes.append(f)
            return f
        self.cs.opener = opener
        self.assertTrue(self.cs.take(S1))
        self.assertEqual(self.cs.send(S1, "続けて"), "pcterm")
        self.assertNotIn(b"\r", self.fakes[0].writes, "Enter は送らない")
        self.assertTrue(self.cs.pcterm_on(S1))

    def test_grace_until_the_window_attaches(self):
        self.w[0] = False   # ウィンドウの attach がまだ出来ていない
        self.cs.mark_pcterm(S1, "試験")
        self.t[0] += pr.PCTERM_CHECK_S
        self.assertTrue(self.cs.pcterm_on(S1), "窓の attach を見る前は外さない")
        self.w[0] = None
        self.t[0] += pr.PCTERM_GRACE_S
        self.assertFalse(self.cs.pcterm_on(S1), "待っても attach が無い・会話の記録が無い＝外す")
        self.cs.mark_pcterm(S1, "試験")
        self.w[0] = True
        self.t[0] += pr.PCTERM_CHECK_S
        self.assertTrue(self.cs.pcterm_on(S1))
        self.t[0] += pr.PCTERM_GRACE_S
        self.assertTrue(self.cs.pcterm_on(S1), "attach している間は外さない")
        self.w[0] = False
        self.assertTrue(self.cs.pcterm_on(S1), "見直しは PCTERM_CHECK_S ごと")
        self.t[0] += pr.PCTERM_CHECK_S
        self.assertFalse(self.cs.pcterm_on(S1))

    def test_watched_reads_the_session_files(self):
        with tempfile_dir() as d:
            self.assertIsNone(pr.cli_watched(S1, root=os.path.join(d, "none")))
            with open(os.path.join(d, "13180.json"), "w", encoding="utf-8") as f:
                f.write('{"pid":13180,"sessionId":"%s","kind":"bg","unwatched":true}' % S1)
            with open(os.path.join(d, "2.json"), "w", encoding="utf-8") as f:
                f.write('{"pid":2,"sessionId":"%s","kind":"bg"}' % S3)
            with open(os.path.join(d, "3.json"), "w", encoding="utf-8") as f:
                f.write('{broken')
            self.assertIs(pr.cli_watched(S1, root=d), False, "unwatched が true＝attach が無い")
            self.assertIs(pr.cli_watched(S3, root=d), True, "unwatched が無い＝attach がある")
            self.assertIsNone(pr.cli_watched(C.S2, root=d), "会話の記録が無い")


def tempfile_dir():
    import tempfile
    return tempfile.TemporaryDirectory()


if __name__ == "__main__":
    unittest.main()
