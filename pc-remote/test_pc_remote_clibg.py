"""以前の試験: Wa-Ai から始める新しい Claude の CLI の会話を `claude --bg --remote-control` で起こす（名前・引数・起こす担当・
番号の引き当て・待ちのカード・config で今までの道へ戻す）。test_pc_remote_cliall.py の道具（偽の記録・偽の claude agents --json）を借りる。"""
import json
import os
import re
import sys
import tempfile
import threading
import time
import types
import unittest
from unittest import mock

import pc_remote as pr
import test_pc_remote as T
import test_pc_remote_cliall as C
import test_pc_remote_clisay as S
from test_pcr_term import needs_screen_shell

# 偽の claude の道は、この OS で絶対の道になる形（Linux で C:/… は相対の道に読まれる）
BIN = "C:/bin" if sys.platform == "win32" else "/opt/fake/bin"
CLAUDE = BIN + "/claude.exe"

S6 = "66666666-0000-4000-8000-000000000006"


class NameArgvTest(unittest.TestCase):
    def test_name(self):
        self.assertEqual(pr.cli_bg_name("経費の点検", ("🔴", "制")), "🔴 経費の点検＠制")
        self.assertEqual(pr.cli_bg_name("経費の点検", ("", "自")), "経費の点検＠自", "色の無い台は色を付けない")
        self.assertEqual(pr.cli_bg_name("経費の点検", ("", "")), "経費の点検", "表に無い台は略名も付けない")
        self.assertEqual(pr.cli_bg_name("あいうえおかきくけこさしすせそ", ("", "自")), "あいうえおかきくけこさしす＠自", "全角 13 字まで")
        self.assertEqual(pr.cli_bg_name("abc " * 20, ("", ""))[:26], ("abc " * 20)[:26].strip(), "半角は 0.5 字")
        self.assertLessEqual(len(pr.cli_bg_name("abc " * 20, ("", ""))), 26)
        self.assertEqual(pr.cli_bg_name("この絵を見て\n添付: C:\\x\\a.png", ("", "自")), "この絵を見て＠自", "添付の行は名前に入れない")
        self.assertEqual(pr.cli_bg_name("/review 直して", ("", "")), "直して", "頭の「/名前」は後ろに字があれば除く")
        self.assertEqual(pr.cli_bg_name("/handoff", ("", "")), "handoff")
        self.assertEqual(pr.cli_bg_name("-n 名前", ("", "")), "n 名前", "頭の - は除く（旗に読まれない）")
        self.assertEqual(pr.cli_bg_name("", ("", "自")), "新しい会話＠自")
        self.assertEqual(pr.cli_bg_name("\n添付: C:\\a.png", ("", "")), "新しい会話")
        self.assertEqual(pr.cli_bg_name("一行目\n二行目", ("", "")), "一行目 二行目")
        self.assertEqual(pr.cli_bg_name("a\u200bb", ("", "")), "ab", "書式の字は除く")

    def test_host_mark(self):
        with tempfile.TemporaryDirectory() as d:
            p = os.path.join(d, "host-marks.json")
            with open(p, "w", encoding="utf-8") as f:
                json.dump({"hosts": [{"hostname": "PC-ALPHA", "short": "制", "color": "🔴"},
                                     {"hostname": "PC-CHARLIE", "short": "自", "color": ""}, "x"]}, f, ensure_ascii=False)
            self.assertEqual(pr.host_mark(p, "pc-alpha"), ("🔴", "制"), "hostname は大文字小文字を問わない")
            self.assertEqual(pr.host_mark(p, "Pc-charlie"), ("", "自"))
            self.assertEqual(pr.host_mark(p, "OTHER"), ("", ""))
            self.assertEqual(pr.host_mark(p, ""), ("", ""))
            self.assertEqual(pr.host_mark(os.path.join(d, "無い.json"), "PC-CHARLIE"), ("", ""))
            with open(p, "w", encoding="utf-8") as f:
                f.write("{壊れた")
            self.assertEqual(pr.host_mark(p, "PC-CHARLIE"), ("", ""))

    def test_argv(self):
        a = pr.cli_bg_argv("C:/x/claude.exe", "名前＠自", "  /handoff 続き", "opus", "high", "plan")
        self.assertEqual(a[:6], ["C:/x/claude.exe", "--bg", "--remote-control", "名前＠自", "-n", "名前＠自"])
        self.assertIn("--model=opus", a)
        self.assertIn("--effort=high", a)
        self.assertEqual(a[a.index("--permission-mode") + 1], "plan")
        self.assertEqual(a[-2:], ["--", "/handoff 続き"], "最初の文は -- の後・頭の「/」の前の空白は落とす")
        deny = json.loads(a[a.index("--settings") + 1])["permissions"]["deny"]
        self.assertIn("Read(~/.ssh/**)", deny, "禁止の一覧は今まで（1.77 H14）と同じ")
        b = pr.cli_bg_argv("C:/x/claude.exe", "n", "-x 文", "-", "-", "ask")
        self.assertFalse([x for x in b if x.startswith(("--model", "--effort"))], "「-」は付けない")
        self.assertEqual(b[b.index("--permission-mode") + 1], "default")
        self.assertEqual(b[-2:], ["--", "-x 文"])
        self.assertEqual(pr.cli_bg_argv("C:/x/claude.exe", "n", "t", perm="auto")[-6:-4], ["--permission-mode", "auto"])
        self.assertNotIn("-p", b, "頭の無い処理（claude -p）にしない")

    def test_id_re(self):
        out = "backgrounded · 4f07c998 · 試しの会話＠自\n  claude agents             list sessions\n"
        self.assertEqual(pr.CLI_BG_ID_RE.search(out).group(1), "4f07c998")
        self.assertIsNone(pr.CLI_BG_ID_RE.search("Workspace not trusted."))


@unittest.skipUnless(sys.platform != "win32", "Windows の道は本物の explorer の子（ここでは Windows 以外の管の道だけ）")
class LaunchPosixTest(unittest.TestCase):
    def test_launch_reads_and_returns(self):
        code, out = pr.cli_bg_launch([sys.executable, "-c", "print('backgrounded · 12345678 · x')"], None, timeout=10)
        self.assertEqual(code, 0)
        self.assertIn("12345678", out)

    def test_timeout_is_slow(self):
        code, _ = pr.cli_bg_launch([sys.executable, "-c", "import time; time.sleep(30)"], None, timeout=0.5)
        self.assertEqual(code, "slow")


@unittest.skipUnless(sys.platform == "win32", "Windows だけ")
@needs_screen_shell(always=True)
class LaunchWinTest(unittest.TestCase):
    """本物の explorer の子の道（ジョブに入れない）で python を起こし、出力と終わりの番号を受ける（claude は起こさない）。"""

    def test_launch_reads_and_returns(self):
        code, out = pr.cli_bg_launch([sys.executable, "-c", "print('backgrounded · 12345678 · 名前')"], os.getcwd(), timeout=20)
        self.assertEqual(code, 0)
        self.assertEqual(pr.CLI_BG_ID_RE.search(out).group(1), "12345678")
        code, _ = pr.cli_bg_launch([sys.executable, "-c", "import sys; sys.exit(3)"], os.getcwd(), timeout=20)
        self.assertEqual(code, 3)

    def test_grandchild_holding_pipe_does_not_block(self):
        # daemon が出力の管を受け継いだ形: 孫が 20 秒生き残っても、子が終われば待たずに返す
        src = ("import subprocess, sys; subprocess.Popen([sys.executable, '-c', 'import time; time.sleep(20)']); "
               "print('backgrounded · abcdef01 · x', flush=True)")
        t0 = time.time()
        code, out = pr.cli_bg_launch([sys.executable, "-c", src], os.getcwd(), timeout=20)
        self.assertEqual(code, 0)
        self.assertIn("abcdef01", out)
        self.assertLess(time.time() - t0, 10)

    def test_timeout_is_slow(self):
        code, _ = pr.cli_bg_launch([sys.executable, "-c", "import time; time.sleep(30)"], os.getcwd(), timeout=1)
        self.assertEqual(code, "slow")


class PendCardsTest(C.CliAllBase):
    def test_pending_card_until_record(self):
        self.agents_out = json.dumps([{"id": "66666666", "kind": "background", "sessionId": S6, "name": "名前＠自", "state": "working"}]).encode()
        cards = self.cards()
        self.assertEqual(cards.find_short("66666666", wait_s=0), S6)
        self.assertIsNone(cards.find_short("77777777", wait_s=0, sleep=lambda s: None))
        work = os.path.join(self.root, "作業 x")
        cards.expect(S6, "名前＠自", work)
        c = cards.find("local_" + S6)
        self.assertIsNotNone(c, "記録が無くても札を出す")
        self.assertTrue(c["pend"] and c["busy"] and c["run"] and c["bg"] and c["cliall"])
        self.assertFalse(c["say"], "待ちの間は送らない")
        self.assertEqual(os.path.dirname(c["file"]), os.path.join(self.root, re.sub(r"[^A-Za-z0-9]", "-", work)))
        self.assertEqual(pr.cli_all_pick([c], 0, int(time.time() * 1000)), [c], "動いている物として一覧に出る")
        # 記録が出来たら本物のカードに替わる
        self.put(S6, [T.conv_line("user", "最初の文", entrypoint="cli")], sub=os.path.basename(os.path.dirname(c["file"])))
        c = cards.find("local_" + S6)
        self.assertNotIn("pend", c)
        self.assertEqual(cards.pend, {})
        self.assertEqual(len([x for x in cards.live() if x["lid"] == "local_" + S6]), 1, "重ならない")

    def test_pending_dropped_when_stopped_or_old(self):
        self.agents_out = json.dumps([{"id": "66666666", "kind": "background", "sessionId": S6, "name": "n", "state": "working"}]).encode()
        cards = self.cards(run_every=0)
        cards.live()
        cards.expect(S6, "名前", self.root)
        self.assertIsNotNone(cards.find("local_" + S6))
        self.agents_out = b"[]"   # 止まった＝次の引き直しで居ない
        cards.live()
        self.assertIsNone(cards.find("local_" + S6), "引き直して居なければ捨てる")
        cards.expect("bad", "x", self.root)
        self.assertEqual(cards.pend, {}, "番号の形の外は覚えない")
        self.agents_out = json.dumps([{"id": "66666666", "kind": "background", "sessionId": S6, "name": "n", "state": "working"}]).encode()
        cards.expect(S6, "名前", self.root)
        with mock.patch.object(pr, "CLI_BG_PEND_S", -1):
            self.assertIsNone(cards.find("local_" + S6), "上限を越えた待ちの札は捨てる")


class FakeLaunch:
    def __init__(self, test, out="backgrounded · 66666666 · x\n", code=0, then=None):
        self.test, self.out, self.code, self.then, self.calls = test, out, code, then, []

    def __call__(self, argv, cwd, timeout=None):
        self.calls.append((list(argv), cwd))
        if self.then:
            self.then()
        return self.code, self.out


class BgServerTest(C.CliAllBase):
    """サーバー: cli new・cli new2 の ccli を claude --bg で起こす（偽の起こす担当）・訳・待ちのカード・パネル・切り替え。"""

    def setUp(self):
        super().setUp()
        self.work = os.path.join(self.root, "作業")
        os.makedirs(self.work)
        self.ag = pr.Agents(root=os.path.join(self.root, "agents"), which=lambda k: CLAUDE if k == "claude" else None,
                            runner=lambda *a, **k: None, http=lambda *a, **k: (_ for _ in ()).throw(OSError("x")),
                            conv_root=os.path.join(self.root, "p"), popen=lambda *a, **k: self.fail("claude -p を起こさない"))
        self.srv = pr.Server(pr.Pad(T.FakeInj()), port=0, keys=lambda: {"x7pro": T.KEY}, idle=2.0,
                             cards=types.SimpleNamespace(live=lambda: [], find=lambda lid: None), agents=self.ag,
                             cliall=self.cards(run_every=3600), title_check=lambda: "warn")
        self.srv._cli_dirs = lambda: [("作業", self.work)]
        self.srv.clisay = pr.CliSay(opener=lambda *a: self.fail("attach を開かない"), which=lambda k: CLAUDE)   # 送る担当がある
        self.srv.clisay_ok = lambda route: route != "ble"   # 試験は素の TCP（本物は TLS の接続だけ）
        self.srv.cli_bg_mark = lambda: ("", "自")
        self.launch = FakeLaunch(self, then=self.appear)
        self.srv.cli_bg_launch = self.launch
        threading.Thread(target=self.srv.serve_forever, daemon=True).start()

    def tearDown(self):
        self.srv.close()
        self.ag.live_close_all()
        super().tearDown()

    until = T.ConvOnlyServerTest.until

    def appear(self):
        self.agents_out = json.dumps([{"id": "66666666", "kind": "background", "sessionId": S6, "name": "名前", "state": "working",
                                       "status": "busy", "cwd": self.work}]).encode()

    def new(self, c, text, kind="ccli"):
        c.conv = []
        self.assertTrue(c.send("cli new %s %s %s" % (kind, pr.label_b64(self.work), pr.label_b64(text))).startswith("ok "))
        return self.until(c, lambda x: x.startswith("cli newed %s " % kind), sec=5)

    def test_new_starts_bg_and_shows_card(self):
        c = T.Client(self.srv.port)
        c.send("ping")
        self.assertEqual(self.new(c, "経費を見て\n添付: C:\\x\\a.png"), "cli newed ccli local_%s ok" % S6)
        (argv, cwd), = self.launch.calls
        self.assertEqual(cwd, self.work)
        self.assertEqual(argv[:6], [CLAUDE, "--bg", "--remote-control", "経費を見て＠自", "-n", "経費を見て＠自"])
        self.assertEqual(argv[-2:], ["--", "経費を見て\n添付: C:\\x\\a.png"], "添付の行は最初の文にそのまま")
        self.assertEqual(self.ag.threads, {}, "今までの CLI の会話（claude -p）は作らない")
        # 一覧に裏の会話のカード（記録がまだ無い間も）・見ると考え中（bad にしない）
        self.assertTrue(c.send("sessions 4").startswith("ok "))
        self.until(c, lambda x: x.startswith("sessions ") and ("local_" + S6 + ",") in x)
        self.assertTrue(c.send("watch local_" + S6).startswith("ok "))
        self.until(c, lambda x: re.fullmatch(r"cs \d+ busy", x) is not None, sec=5)
        self.assertFalse([x for x in c.conv if re.fullmatch(r"cs \d+ (bad|gone)", x)], "待ちの間に読めない・無いと言わない")
        # 記録が出来たら中身が流れる
        d = os.path.dirname(self.srv.cliall.find("local_" + S6)["file"])
        self.put(S6, [T.conv_line("user", "経費を見て", entrypoint="cli"), T.conv_line(text="見ました長めの答えにしておく")],
                 sub=os.path.basename(d))
        self.until(c, lambda x: x.startswith("cb ") and T.unb64(x.split(" ")[5]) == "見ました長めの答えにしておく", sec=12)
        c.close()

    def test_new2_passes_options_and_checks(self):
        c = T.Client(self.srv.port)
        c.send("ping")
        with mock.patch.object(self.ag, "opts_ok", lambda kind, m, e, p: (m, e, p) == ("opus", "high", "plan")):
            c.conv = []
            self.assertTrue(c.send("cli new2 ccli %s opus high plan %s" % (pr.label_b64(self.work), pr.label_b64("計画して"))).startswith("ok "))
            self.until(c, lambda x: x == "cli newed ccli local_%s ok" % S6, sec=5)
            argv = self.launch.calls[-1][0]
            self.assertIn("--model=opus", argv)
            self.assertIn("--effort=high", argv)
            self.assertEqual(argv[argv.index("--permission-mode") + 1], "plan")
            self.assertTrue(c.send("cli new2 ccli %s haiku - ask %s" % (pr.label_b64(self.work), pr.label_b64("x"))).startswith("ok "))
            self.until(c, lambda x: x == "cli newed ccli - badopt", sec=5)
        n = len(self.launch.calls)
        self.assertEqual(self.new(c, "@誰か"), "cli newed ccli - unsafe", "頭の @ / ! は今まで通り断る")
        self.assertEqual(self.new(c, "/nosuch"), "cli newed ccli - unsafe", "一覧に無い「/」も断る")
        self.assertEqual(len(self.launch.calls), n, "断った文では起こさない")
        c.close()

    def test_failures(self):
        c = T.Client(self.srv.port)
        c.send("ping")
        self.srv.cli_bg_launch = FakeLaunch(self, out="Workspace not trusted. The home directory is trusted one session at a time\n", code=1)
        self.assertEqual(self.new(c, "a"), "cli newed ccli - untrusted")
        self.srv.cli_bg_launch = FakeLaunch(self, code="deelev", out="")
        self.assertEqual(self.new(c, "a"), "cli newed ccli - deelev")
        self.srv.cli_bg_launch = FakeLaunch(self, code=2, out="error")
        self.assertEqual(self.new(c, "a"), "cli newed ccli - error")
        self.srv.cli_bg_launch = FakeLaunch(self, out="backgrounded · 77777777 · x\n")   # 起きたが一覧で引けない
        with mock.patch.object(pr, "CLI_BG_FIND_S", 0):
            with mock.patch.object(pr.CliAllCards.find_short, "__defaults__", (0, lambda s: None)):
                self.assertEqual(self.new(c, "a"), "cli newed ccli - slow")
        self.assertTrue(self.srv.cli_bg_lock.acquire(blocking=False), "錠は必ず戻す")
        self.assertEqual(self.new(c, "a"), "cli newed ccli - busy", "起こしている最中は 2 本目を起こさない")
        self.srv.cli_bg_lock.release()
        self.mode = "strict"
        self.srv.title_check = lambda: "strict"
        self.assertEqual(self.new(c, "a"), "cli newed ccli - stop")
        c.close()

    def test_switch_back_to_old_path(self):
        popen = []
        self.ag.popen = lambda *a, **k: popen.append(a) or (_ for _ in ()).throw(OSError("x"))
        self.srv.cli_new_bg = False
        self.assertFalse(self.srv._cli_bg_on("ccli", "usb"))
        self.srv.cli_new_bg = True
        self.assertTrue(self.srv._cli_bg_on("ccli", "usb"))
        self.assertFalse(self.srv._cli_bg_on("xcli", "usb"), "Codex・Antigravity は今まで通り")
        self.assertFalse(self.srv._cli_bg_on("gcli", "usb"))
        self.assertFalse(self.srv._cli_bg_on("ccli", "ble"))
        clisay, self.srv.clisay_ok = self.srv.clisay_ok, lambda route: False
        self.assertFalse(self.srv._cli_bg_on("ccli", "usb"), "送る係が無い（裏の会話へ打てない）受け口は今までの道")
        self.srv.clisay_ok = clisay
        self.ag.which = lambda k: "C:/npm/claude.cmd" if k == "claude" else None
        self.assertFalse(self.srv._cli_bg_on("ccli", "usb"), "cmd の殻の claude には最初の文を渡さない")
        # 切った時は今まで（claude -p）の道で起こす
        self.ag.which = lambda k: CLAUDE if k == "claude" else None
        self.srv.cli_new_bg = False
        self.assertEqual(self.srv._cli(["new", "ccli", self.work, "a"], "usb"), "cli newed ccli - error")
        self.assertEqual(len([a for a in popen if "--session-id" in a[0] and "-p" in a[0]]), 1, "claude -p を起こしにいった")
        self.assertEqual(self.launch.calls, [])

    def test_serve_reads_config(self):
        with open(pr.__file__, encoding="utf-8") as f:
            src = f.read()
        self.assertIn('srv.cli_new_bg = cfg.get("cli_new_bg") is not False', src)

    def test_log_has_no_text(self):
        logs = []
        with mock.patch.object(pr, "log", logs.append):
            self.assertEqual(self.srv._cli_bg_new(self.work, "秘密の頼み", None), "cli newed ccli local_%s ok" % S6)
        self.assertTrue(logs)
        self.assertFalse([x for x in logs if "秘密" in x or "＠自" in x], "記録に中身・名前を書かない")


class ResumeServerTest(BgServerTest):
    """止まっている会話（記録だけ・作業フォルダが在る）へ csay すると
    claude --bg --resume <番号> で起こし直して最初の文として送る（偽の起こす担当・偽の claude agents --json）。"""
    locals().update({n: None for n in dir(BgServerTest) if n.startswith("test_")})   # 土台の試験は回さない

    def setUp(self):
        super().setUp()
        self.rec = self.put(S6, [T.conv_line("user", "止まった会話の最初の発言", entrypoint="cli", cwd=self.work), T.conv_line(text="答え")],
                            age=3600)   # CLI_RESUME_QUIET_S より前に書かれた記録
        self.lid = "local_" + S6
        self.agents_out = b"[]"   # 動いていない（起こす担当が appear で動いている会話にする）
        self.launch.then = self.appear
        self.srv.topen = lambda argv, cwd: "pt"

    def card(self):
        self.srv.cliall.status(S6)   # 今の様子を引き直してからカードを見る
        return self.srv.cliall.find(self.lid)

    def check(self, text, card=None):
        return self.srv._cli_check(self.lid, card or self.card(), text, False)

    def resume(self, text="続きをお願い", title="元の名前＠自", dev="x7pro"):
        """関所と同じに番の印を取ってから _cli_resume_for を呼ぶ → 頼んだ端末の訳の語。"""
        self.assertTrue(self.srv.clisay.take(S6))
        n = len(self.srv.csaid)
        self.srv._cli_resume_for(dev, self.lid, S6, text, self.work, title, self.rec)
        self.assertEqual(len(self.srv.csaid), n + 1)
        self.assertEqual(self.srv.csaid[-1][:2], (dev, self.lid))
        self.assertFalse(self.srv.clisay.busy(S6), "番の印は必ず戻す")
        return self.srv.csaid[-1][2]

    def test_card_is_sendable_with_send_files_topen_only(self):
        c = self.card()
        self.assertTrue(c["resume"] and not c["run"] and not c["bg"], "止まっている会話")
        flags = {}
        pr.sessions_line([c], [], 2_000_000_000_000, v2=11, bmark=True, flags_out=flags)
        self.assertIn("b", flags[self.lid])
        self.assertEqual(self.srv._can_words(c, flags[self.lid], True) - {"sug"}, {"send", "files", "topen"}, "attach できない＝「/」・モデル・止めるは付けない")
        self.assertEqual(self.srv._can_words(c, "o", False), {"topen"}, "clisay を言わない接続は読むだけ")
        self.assertIsNone(self.srv._slash_mode(c))
        self.assertIn(self.srv._cm_how_of(c), (None, "no"))

    def test_check(self):
        c = self.card()
        got = self.check("続きをお願い\n添付: C:\\x\\a.png", c)
        self.assertEqual(got, ("cliresume", self.lid, S6, "続きをお願い 添付: C:\\x\\a.png", self.work, c["title"], self.rec), "添付の行は 1 行につなぐ（裏の会話と同じ）")
        self.assertTrue(self.srv.clisay.busy(S6), "起こし直す間は番の印を持つ")
        self.assertEqual(self.check("もう 1 つ"), "busy", "同じ会話を同時に 2 つ起こさない")
        self.srv.clisay.drop(S6)
        self.assertEqual(self.srv._cli_check(self.lid, c, "x", True), "ro", "確かめだけは何も積まない")
        self.assertEqual(self.check(None), "nohint")
        for bad in ("/model opus", "/review", " /x", "@誰か", "!ls", "#メモ", "a\r\nb", "あ\n/x", "a\x7fb", "あ" * (pr.SAY_MAX + 1)):
            self.assertEqual(self.check(bad), "unsafe", repr(bad))
        self.assertFalse(self.srv.clisay.busy(S6), "断った文は番の印を取らない")

    def test_check_refuses_when_it_cannot_resume(self):
        c = self.card()
        for name, obj, attr, val in (("cli_new_bg が偽", self.srv, "cli_new_bg", False),
                                     ("claude が cmd の殻", self.ag, "which", lambda k: "C:/npm/claude.cmd" if k == "claude" else None),
                                     ("claude が無い", self.ag, "which", lambda k: None)):
            with mock.patch.object(obj, attr, val):
                self.assertEqual(self.check("続き", c), "ro", name)
            self.assertFalse(self.srv.clisay.busy(S6), name)
        self.assertEqual(self.check("続き", dict(c, cwd=os.path.join(self.root, "消えた"))), "nodir", "作業フォルダが消えた（札の見直しでは調べず、送る時に断る）")
        self.assertEqual(self.check("続き", dict(c, resume=False)), "ro", "動いていない・起こし直せない札は今まで通り送らない")
        with mock.patch.object(self.srv.clisay, "pcterm_on", lambda sid: True):
            self.assertEqual(self.check("続き", c), "pcterm", "PC のターミナルで開いている")
        self.assertFalse(self.srv.clisay.busy(S6))
        # 動いている対話の会話は起こし直さない（写しができる）
        self.agents_out = json.dumps([{"kind": "interactive", "sessionId": S6, "name": "対話", "status": "idle", "cwd": self.work}]).encode()
        c2 = self.card()
        self.assertFalse(c2["resume"])
        self.assertEqual(self.check("続き", c2), "ro")

    def test_resume_ok_launches_with_resume_and_flips_the_card(self):
        self.assertEqual(self.resume("続きをお願い", "元の名前＠自"), "ok")
        (argv, cwd), = self.launch.calls
        self.assertEqual(cwd, self.work)
        self.assertEqual(argv, [CLAUDE, "--bg", "--resume", S6, "--", "続きをお願い"],
                         "実機 2.1.353: 名前・モデル・許可の型・設定を足すと写しが別の番号で起きる＝この形だけ")
        c = self.srv.cliall.find(self.lid)
        self.assertTrue(c["run"] and c["bg"] and not c["resume"], "起こした後は動いている裏の会話の札（もう起こし直さない）")
        self.assertEqual(len([x for x in self.srv.cliall.live() if x["lid"] == self.lid]), 1, "札は重ならない")
        self.assertGreater(self.srv.cliall.fast_until, time.monotonic(), "起こした直後は早めに引き直す")

    def test_text_after_double_dash_is_safe_and_name_is_not_passed(self):
        self.assertEqual(self.resume("-n 旗に見える文", "-n 危ない名前"), "ok")
        self.assertEqual(self.launch.calls[-1][0], [CLAUDE, "--bg", "--resume", S6, "--", "-n 旗に見える文"], "頭が - でも -- の後＝旗にならない・名前は渡さない")

    def appear_off(self):
        self.agents_out = b"[]"   # もう一度止まっている会話へ戻す
        self.srv.cliall.status(S6)

    def test_failures_release_the_guard(self):
        for launch, want in ((FakeLaunch(self, out="Workspace not trusted. The home directory is trusted one session at a time\n", code=1), "untrusted"),
                             (FakeLaunch(self, code="deelev", out=""), "deelev"),
                             (FakeLaunch(self, code=2, out="error"), "error"),
                             (FakeLaunch(self, out="終わったが番号が出ない\n"), "error")):
            self.srv.cli_bg_launch = launch
            self.assertEqual(self.resume(), want)
        self.srv.cli_bg_launch = FakeLaunch(self, out="backgrounded · 66666666 · x\n")   # 同じ番号で起きたが一覧で引けない
        with mock.patch.object(pr, "CLI_BG_FIND_S", 0), mock.patch.object(pr.CliAllCards.find_short, "__defaults__", (0, lambda s: None)):
            self.assertEqual(self.resume(), "slow")
        # 別の番号で起きた＝写しが出来た（実機 2.1.353）: 写しのカードは作らず・探しにも行かない
        self.srv.cli_bg_launch = copy = FakeLaunch(self, out="backgrounded · 90a26749 · x\n")
        with mock.patch.object(pr.CliAllCards, "find_short", side_effect=AssertionError("写しは探さない")):
            self.assertEqual(self.resume(), "copy")
        self.assertEqual(len(copy.calls), 1)
        self.assertEqual(self.srv.cliall.pend, {}, "写しの待ちの札は作らない")

        def boom(*a, **k):
            raise RuntimeError("x")
        self.srv.cli_bg_launch = boom
        self.assertEqual(self.resume(), "error", "起こす所の失敗で受け口を止めない")
        self.srv.title_check = lambda: "strict"
        self.srv.cli_bg_launch = quiet = FakeLaunch(self, then=self.appear)
        self.assertEqual(self.resume(), "stop", "止めるスイッチの間は起こさない")
        self.srv.title_check = lambda: "warn"
        self.assertTrue(self.srv.clisay.take(S6))
        self.srv._cli_resume_for("x7pro", self.lid, S6, "a", os.path.join(self.root, "消えた"), "n", self.rec)
        self.assertEqual(self.srv.csaid[-1][2], "nodir", "起こす直前に作業フォルダが消えていた")
        self.assertFalse(self.srv.clisay.busy(S6))
        self.assertEqual(quiet.calls, [], "どれも起こしていない")

    def test_recent_record_and_lock(self):
        """記録が CLI_RESUME_QUIET_S の内に書かれていれば running（引き直しに出ない動いている会話かもしれない＝預かりが待つ）・
        新しい会話を起こしている最中（cli_bg_lock）は busy。どちらも起こさず、番の印は戻す。"""
        now = time.time()
        os.utime(self.rec, (now - 30, now - 30))
        self.assertEqual(self.resume(), "running")
        self.assertIn("running", pr.SRVQ_WAIT)
        os.utime(self.rec, (now - 3600, now - 3600))
        self.assertTrue(self.srv.cli_bg_lock.acquire(blocking=False))
        self.assertEqual(self.resume(), "busy")
        self.srv.cli_bg_lock.release()
        self.assertEqual(self.launch.calls, [], "どちらも起こしていない")
        self.assertEqual(self.resume(), "ok")
        self.assertTrue(self.srv.cli_bg_lock.acquire(blocking=False), "錠は必ず戻す")
        self.srv.cli_bg_lock.release()

    def test_never_forks_a_running_session(self):
        """起こす直前に引き直して動いていれば起こさない（claude --bg --resume は動いていると写しを作る）。"""
        self.launch.then = None
        self.agents_out = json.dumps([{"kind": "background", "sessionId": S6, "name": "動き出した", "state": "idle", "cwd": self.work}]).encode()
        self.assertEqual(self.resume(), "busy", "裏で動き出した＝次の送りは今までの道（預かりが待つ語）")
        self.agents_out = json.dumps([{"kind": "interactive", "sessionId": S6, "name": "対話", "status": "idle", "cwd": self.work}]).encode()
        self.assertEqual(self.resume(), "pcterm")
        self.assertIn("busy", pr.SRVQ_WAIT)
        self.assertIn("pcterm", pr.SRVQ_WAIT)
        self.agents_out = OSError("引けない")
        self.assertEqual(self.resume(), "error", "今の様子が引けなければ起こさない")
        self.assertEqual(self.launch.calls, [], "どれも起こしていない")

    def test_no_hook_key_is_made(self):
        """起こし直す会話は保存した設定（フック込み）を持つ＝許可のフックの鍵は作らず・口も開けない（成功・失敗とも）。"""
        self.srv.hookperm = hp = pr.HookPerms(state=self.srv.cliall.state_of)
        self.addCleanup(lambda: hp.sock is not None and hp.sock.close())
        with mock.patch.object(pr, "hookperm_cmd", side_effect=AssertionError("フックを付けない")):
            self.assertEqual(self.resume(), "ok")
            self.appear_off()
            self.srv.cli_bg_launch = FakeLaunch(self, code=2, out="error")
            self.assertEqual(self.resume(), "error")
        self.assertEqual(dict(hp.keys), {})
        self.assertIsNone(hp.sock, "口も開けない")

    def test_over_the_wire_and_srvq_path(self):
        c = T.Client(self.srv.port)
        c.send("ping")
        c.conv = []
        self.assertTrue(c.send("csay %s %s" % (self.lid, pr.label_b64("続きをお願い"))).startswith("ok "))
        self.assertEqual(self.until(c, lambda x: x.startswith("csaid %s " % self.lid), sec=8).split(" ")[2], "ok")
        (argv, _), = self.launch.calls
        self.assertEqual(argv[1:4], ["--bg", "--resume", S6])
        self.assertEqual(argv[-1], "続きをお願い")
        self.assertFalse(self.srv.clisay.busy(S6))
        # サーバーの預かり・転送の道（_srvq_go）でも同じカードの担当へ渡る
        self.appear_off()
        code = self.srv._csay(self.lid, "二通目", route="usb")
        self.assertEqual(code[:3], ("cliresume", self.lid, S6))
        self.assertEqual(self.srv._srvq_go(code), "ok")
        self.assertEqual(self.launch.calls[-1][0][-1], "二通目")
        c.close()

    def test_log_has_no_text_or_name(self):
        logs = []
        with mock.patch.object(pr, "log", logs.append):
            self.assertEqual(self.resume("秘密の頼み", "秘密の名前"), "ok")
            self.appear_off()
            self.srv.cli_bg_launch = FakeLaunch(self, code=2, out="秘密の出力")
            self.assertEqual(self.resume("秘密の頼み", "秘密の名前"), "error")
        self.assertTrue(logs)
        self.assertFalse([x for x in logs if "秘密" in x], "記録に中身・名前を書かない")


class FastRefreshTest(C.CliAllBase):
    """起こした直後（CLI_BG_FAST_S の間）は claude agents --json を CLI_BG_FAST_EVERY_S ごとに引き直す。"""

    def test_fast_after_expect(self):
        now = [0.0]
        cards = self.cards(mono=lambda: now[0])
        n = lambda: len(self.calls)   # noqa: E731

        def at(t):
            now[0] = t
            cards.live()
        at(0)
        self.assertEqual(n(), 1)
        at(10)
        self.assertEqual(n(), 1, "ふだんは 45 秒ごと")
        cards.expect(S6, "名前", self.root)
        at(16)
        self.assertEqual(n(), 2, "起こした直後は 5 秒ごと")
        at(20)
        self.assertEqual(n(), 2)
        at(22)
        self.assertEqual(n(), 3)
        at(131)
        self.assertEqual(n(), 4)
        at(140)
        self.assertEqual(n(), 4, "CLI_BG_FAST_S を過ぎたら元の間")
        cards.hurry()
        at(146)
        self.assertEqual(n(), 5, "止めた後なども早めに")


class InterruptTest(unittest.TestCase):
    def setUp(self):
        self.fakes = []
        self.screen = b"\x1b[2J> esc to interrupt"
        self.cs = pr.CliSay(opener=self.opener, which=lambda k: CLAUDE, **S.FAST)

    def opener(self, sid, cols, rows):
        f = S.FakeAttach(screen=self.screen)
        self.fakes.append(f)
        return f

    def test_esc_once_then_leave(self):
        self.assertTrue(self.cs.take(C.S1))
        self.assertEqual(self.cs.interrupt(C.S1, gate=lambda: None), "ok")
        self.assertEqual(self.fakes[0].writes, [b"\x1b", b"\x1a"], "Esc は 1 回だけ（2 回は巻き戻しの画面）・Enter は送らない・抜ける")
        self.assertFalse(self.cs.busy(C.S1), "drop する")

    def test_refuse(self):
        self.assertTrue(self.cs.take(C.S1))
        self.assertEqual(self.cs.interrupt(C.S1, gate=lambda: "idle"), "idle")
        self.assertNotIn(b"\x1b", self.fakes[0].writes)
        self.screen = b"Do you want to proceed?\n\xe2\x9d\xaf 1. Yes"
        self.assertTrue(self.cs.take(C.S1))
        self.assertEqual(self.cs.interrupt(C.S1, gate=lambda: None), "noadd", "許可の画面には Esc を送らない（答えになり得る）")
        self.assertNotIn(b"\x1b", self.fakes[1].writes)
        cs = pr.CliSay(opener=self.opener, which=lambda k: None, **S.FAST)
        self.assertTrue(cs.take(C.S1))
        self.assertEqual(cs.interrupt(C.S1), "none")
        self.assertFalse(cs.busy(C.S1))

    def test_reuses_held_attach(self):
        self.assertTrue(self.cs.take(C.S1))
        f, _ = self.cs._open(C.S1)
        time.sleep(0.1)
        f["keep"], f["used"] = (lambda: True), self.cs.mono()
        self.cs.held[C.S1] = f
        self.assertEqual(self.cs.interrupt(C.S1, gate=lambda: None), "ok")
        self.assertEqual(len(self.fakes), 1, "持っている attach を使い回す")
        self.assertEqual(self.cs.held, {}, "送った後は閉じる")


class StopServerTest(S.CliSayServerTest):
    """サーバー: 印 b のカードへの「cli stop」（caps clistop）と、許可・問いの答え待ちの知らせ。"""
    locals().update({n: None for n in dir(S.CliSayServerTest) if n.startswith("test_")})   # 土台の試験は回さない

    def setUp(self):
        super().setUp()
        p = mock.patch.object(pr, "CLI_STOP_CONFIRM_S", 3.0)
        p.start()
        self.addCleanup(p.stop)

    def stop(self, c, lid=None):
        lid = lid or self.lid
        c.conv = []
        self.assertTrue(c.send("cli stop " + lid).startswith("ok "))
        return self.until(c, lambda x: x.startswith("cli did %s stop " % lid), sec=8).split(" ")[4]

    def esc_count(self):
        return sum(f.writes.count(b"\x1b") for f in self.fakes)

    def test_caps(self):
        self.assertIn(" clistop", self.srv.caps())
        self.assertNotIn(" clistop", self.srv.caps(route="ble"))

    def test_stop_working_session(self):
        self.set_state(state="working", status="busy")
        self.srv.clisay.opener = lambda sid, cols, rows: self.fakes.append(
            S.FakeAttach(path=self.p1, on_text=lambda f: self.set_state(state="done", status="idle"))) or self.fakes[-1]
        c = T.Client(self.srv.port)
        c.send("ping")
        self.assertEqual(self.stop(c), "ok")
        self.assertEqual(self.esc_count(), 1)
        self.assertFalse([w for f in self.fakes for w in f.writes if w == b"\r"], "Enter は送らない")
        self.mode[0] = "strict"   # 止めるスイッチでも止めるは通す
        self.set_state(state="working", status="busy")
        self.assertEqual(self.stop(c), "ok")
        c.close()

    def test_stays_busy_is_slow(self):
        self.set_state(state="working", status="busy")
        with mock.patch.object(pr, "CLI_STOP_CONFIRM_S", 0):
            c = T.Client(self.srv.port)
            c.send("ping")
            self.assertEqual(self.stop(c), "slow")
            c.close()
        self.assertEqual(self.esc_count(), 1)

    def test_refused_without_esc(self):
        c = T.Client(self.srv.port)
        c.send("ping")
        self.assertEqual(self.stop(c), "idle", "考え中でない＝送らない")
        self.set_state(state="blocked", status="waiting")
        self.assertEqual(self.stop(c), "noadd", "許可・問いの答え待ち＝送らない")
        self.set_state(state="working", status="busy")
        self.srv.clisay.opener = lambda sid, cols, rows: self.fakes.append(S.FakeAttach(screen=b"Do you want to proceed?")) or self.fakes[-1]
        self.assertEqual(self.stop(c), "noadd", "画面に許可の札")
        self.assertEqual(self.esc_count(), 0)
        self.assertEqual(self.stop(c, "local_" + C.S3), "gone", "裏でない会話")
        self.assertTrue(self.srv.clisay.take(C.S1))
        self.assertEqual(self.stop(c), "busy", "送っている最中")
        self.srv.clisay.drop(C.S1)
        c.close()

    def test_ask_note(self):
        self.set_state(state="blocked", status="waiting")
        self.srv.cliall.status(C.S1)
        card = self.srv.cliall.find(self.lid)
        self.assertTrue(card["ask"])
        self.assertFalse(card["say"])
        note = pr.label_b64(pr.CLI_ASK_NOTE).rstrip("=")

        def notes(c):
            return [x for x in c.conv if x.startswith("cb ") and x.split(" ")[3] == "n"]
        c = T.Client(self.srv.port)
        self.assertTrue(c.send("sessions 11").startswith("ok "))
        self.assertTrue(c.send("watch " + self.lid).startswith("ok "))
        line = self.until(c, lambda x: x.startswith("cb ") and x.split(" ")[3] == "n", sec=8)
        self.assertTrue(T.unb64(line.split(" ")[5]).startswith(pr.CLI_ASK_NOTE), "1.89.0: 後ろに（訳：…）が付く")
        self.assertIn(pr.CLI_ASK_WHY["nohook"], T.unb64(line.split(" ")[5]))
        time.sleep(1.0)
        self.assertEqual(len(notes(c)), 1, "答え待ちが続く間は 1 回")
        c.close()
        c = T.Client(self.srv.port)
        self.assertTrue(c.send("sessions 5").startswith("ok "))
        self.assertTrue(c.send("watch " + self.lid).startswith("ok "))
        self.until(c, lambda x: x.startswith("cb "), sec=8)
        time.sleep(1.0)
        self.assertEqual(notes(c), [], "知らせを知らない古い相手には出さない")
        c.close()
        self.set_state(state="done", status="idle")
        self.srv.cliall.status(C.S1)
        self.assertFalse(self.srv.cliall.find(self.lid)["ask"])
        self.assertTrue(note)


if __name__ == "__main__":
    unittest.main()
