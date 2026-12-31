"""以前の試験: Orca のターミナルの中で対話（claude agents --json の kind が interactive）で動いている Claude の会話へ、`orca terminal send` で打ち込む。
会話とターミナルの突き合わせ（orca_term_match）・一覧の読み（parse_list・控え）・送りの引数と結果の語（OrcaTerm.send）・カードの印 b と can・関所（_cli_orcaterm_check）・
送る担当（_cli_orcaterm_for）・接続の道（csay・_srvq_go）。本物の Orca へは何も送らない＝偽の orca 命令（runner）と偽の claude agents --json だけ。
test_pc_remote_clibg.py の土台（偽の記録・偽の起こす担当）を借りる。"""
import json
import os
import subprocess
import tempfile
import types
import unittest
from unittest import mock

import pc_remote as pr
import test_pc_remote as T
import test_pc_remote_clibg as B
from test_pc_remote import setUpModule, tearDownModule   # noqa: F401 — 昇格していない前提で回す（以前の固定）

S1 = "11111111-0000-4000-8000-000000000001"
S2 = "22222222-0000-4000-8000-000000000002"
S7 = "77777777-0000-4000-8000-000000000007"
H1 = "term_f4d9e38f-b6be-41fb-9883-77fa95f816bd"
H2 = "term_b8f09710-de30-4d3c-b8cf-393b08026fd0"
NAME = "📅むす日開発＠自"


def idle_screen(title):
    """実機待機中の画面の後ろ: 入力欄の上の枠に会話の名前・❯ の行・枠・下の表示。"""
    return "──────── %s ─\n❯ Try \"how do I log an error?\"\n──────────────\n⏵⏵ auto mode on (shift+tab to cycle)" % " ".join(title.split())


def raw_term(handle=H1, title=NAME, path="C:/Users/x/proj", **kw):
    """orca terminal list --json の terminals[] の 1 行（実機以前の形）。"""
    d = {"handle": handle, "ptyId": "p::" + path, "orphaned": False, "worktreePath": path, "title": title, "connected": True, "writable": True,
         "lastOutputAt": 1797666520504, "preview": idle_screen(title), "executionHostId": "local", "agentIdentity": "claude", "verdict": "live"}
    d.update(kw)
    return d


def term(**kw):
    """parse_list を通した後の形。"""
    return pr.OrcaTerm.parse_list({"result": {"terminals": [raw_term(**kw)]}})[0]


def run_entry(name=NAME, kind="interactive", cwd="C:\\Users\\x\\proj", **kw):
    d = {"name": name, "busy": False, "blocked": False, "state": None, "status": "idle", "kind": kind, "cwd": cwd, "started": 0}
    d.update(kw)
    return d


class MatchTest(unittest.TestCase):
    def match(self, terms, run=None, sid=S1):
        return pr.orca_term_match({S1: run_entry()} if run is None else run, sid, terms)

    def test_exact_match_gives_the_handle(self):
        self.assertEqual(self.match([term()]), H1)

    def test_name_border_must_be_on_the_screen(self):
        """画面に Claude 自身の入力欄の枠（──── 名前 ─）が見える時だけ。枠の字は名前と同じか、名前の前の方（8 字以上）。"""
        self.assertEqual(self.match([term(preview="──────── " + NAME + " ─\n❯\n────────")]), H1)
        self.assertIsNone(self.match([term(preview="❯\n────────\n⏵⏵ auto mode on")]), "枠に名前が無い")
        self.assertIsNone(self.match([term(preview="")]), "画面が空")
        self.assertIsNone(self.match([term(preview="名前だけ " + NAME + " の字")]), "枠の形でない")
        self.assertIsNone(self.match([term(preview="──────── 別の会話 ─\n❯")]), "枠の名前が違う")
        long_name = "とても長い名前の会話を作業しています＠自"
        run = {S1: run_entry(name=long_name)}
        for shown in (long_name, long_name[:12], long_name[:12] + "…"):
            self.assertEqual(self.match([term(title=long_name, preview="──── %s ─\n❯" % shown)], run), H1, shown)
        self.assertIsNone(self.match([term(title=long_name, preview="──── %s ─\n❯" % long_name[:7])], run), "8 字に足りない前の方だけでは通さない")
        self.assertIsNone(self.match([term(title=long_name, preview="──── %s ─\n❯" % ("違う" + long_name[2:12]))], run), "前の方でも名前の頭と違う")
        self.assertEqual(self.match([term(preview="\x1b[2m──────── " + NAME + " ─\x1b[0m\n❯")]), H1, "色の印は除く")

    def test_input_box_must_be_visible(self):
        ready = pr.orca_term_input_ready
        self.assertTrue(ready(term()), "実機の待機中の画面")
        self.assertTrue(ready(term(preview="──── a ─\n❯\n──────\n⏵⏵ auto mode on\n● main\n◯ coder  仕事  28s")), "下に背景の仕事の行が並んでも（後ろ 8 行の内）")
        self.assertFalse(ready(None))
        self.assertFalse(ready(term(preview="")))
        self.assertFalse(ready(term(preview="──── a ─\n❯ 文\n⏵⏵ auto mode on")), "❯ の次が枠でない")
        self.assertFalse(ready(term(preview="──── a ─\n文\n──────\n⏵⏵ auto mode on")), "❯ の行が無い")
        self.assertFalse(ready(term(preview="──── a ─\n❯ 文\n──\n⏵⏵")), "枠が短い")
        self.assertFalse(ready(term(preview="Bash command\n\nDo you want to proceed?\n❯ 1. Yes\n  2. No\n──────")), "許可の画面")
        self.assertFalse(ready(term(preview=idle_screen("a") + "\n❯ 2. 選び肢")), "番号つきの選び肢")
        self.assertFalse(ready(term(preview="Do you want to make this edit to x?\n❯ 1. Yes\n──────────\n❯\n──────")), "許可の字が後ろ 8 行の内")
        old = "\n".join(["古い行"] * 20)
        self.assertTrue(ready(term(preview=old + "\n" + idle_screen("a"))), "前の方の古い字は見ない")
        self.assertFalse(ready(term(preview=idle_screen("a") + "\n" + "\n".join(["下の行"] * 9))), "入力欄が後ろ 8 行より上へ出ている")

    def test_path_is_not_looked_at(self):
        # Orca が別の作業場所のウィンドウで claude attach した会話は場所が無関係（つむぎの画面刷新）＝名前が 1 つだけなら通す
        for p in ("C:/Users/x/proj", "C:/Users/u/other", ""):
            self.assertEqual(self.match([term(path=p)]), H1, p)
        self.assertEqual(self.match([term()], {S1: run_entry(cwd="")}), H1, "会話の作業フォルダが無くても名前で")

    def test_refuses_when_not_certain(self):
        self.assertIsNone(self.match([term(title="別の名前")]), "題が違う")
        self.assertIsNone(self.match([term(), term(handle=H2)]), "同じ題のターミナルが 2 つ")
        self.assertIsNone(self.match([term(), term(handle=H2, path="C:/elsewhere")]), "同じ題が別の場所にもある＝決められない")
        for bad in ({"writable": False}, {"writable": None}, {"orphaned": True}, {"orphaned": None}, {"connected": False}, {"verdict": "dead"},
                    {"verdict": ""}, {"agentIdentity": "codex"}, {"agentIdentity": None}, {"handle": "../x"}, {"handle": "term_ x"}):
            self.assertIsNone(self.match([term(**bad)]), repr(bad))
        # 同じ題で claude でない（shell）端末は数えない＝claude の 1 つだけなら通る
        self.assertEqual(self.match([term(), term(handle=H2, agentIdentity=None)]), H1)
        self.assertIsNone(self.match([]))
        self.assertIsNone(self.match(None))

    def test_run_side_conditions(self):
        both = {S1: run_entry(), S2: run_entry(cwd="C:\\Users\\x\\proj")}
        self.assertIsNone(self.match([term()], both), "会話の名前が他の会話と同じ")
        self.assertIsNone(self.match([term()], {S1: run_entry(), S2: run_entry(kind="background")}), "裏の会話と同じ名前でも決められない")
        self.assertEqual(self.match([term()], {S1: run_entry(), S2: run_entry(name="別")}), H1)
        self.assertIsNone(self.match([term()], {S1: run_entry(kind="background")}), "裏の会話はこの道ではない")
        self.assertIsNone(self.match([term(title="")], {S1: run_entry(name="")}), "名前が空")
        self.assertIsNone(self.match([term()], {}), "動いていない")
        self.assertIsNone(pr.orca_term_match(None, S1, [term()]))
        self.assertEqual(self.match([term(title="a   b\n c")], {S1: run_entry(name="a b c")}), H1, "空白は run と同じにつないで比べる")

    def test_ask_screen(self):
        self.assertFalse(pr.orca_term_asking(term()))
        self.assertTrue(pr.orca_term_asking(term(preview="Bash command\n Do you want to proceed?\n ❯ 1. Yes\n  2. No")))
        self.assertTrue(pr.orca_term_asking(term(preview="\x1b[1m❯ 1. Yes\x1b[0m")))
        self.assertFalse(pr.orca_term_asking(None))


class ParseListTest(unittest.TestCase):
    def test_real_shape(self):
        raw = {"id": "x", "ok": True, "result": {"terminals": [raw_term(), raw_term(handle=H2, title="シェル", agentIdentity=None, verdict="idle"), "x", {"title": "番号なし"}],
                                                  "hostScope": "local", "totalCount": 2, "truncated": False}}
        got = pr.OrcaTerm.parse_list(raw)
        self.assertEqual([t["handle"] for t in got], [H1, H2])
        self.assertEqual((got[0]["title"], got[0]["path"], got[0]["identity"], got[0]["verdict"], got[0]["connected"], got[0]["writable"], got[0]["orphaned"]),
                         (NAME, "C:/Users/x/proj", "claude", "live", True, True, False))
        self.assertEqual(got[1]["identity"], "", "agentIdentity が無い・字でない")
        self.assertTrue(got[0]["tail"].endswith("(shift+tab to cycle)"))

    def test_bad_shapes(self):
        for raw in (None, [], {}, {"result": None}, {"result": {"terminals": "x"}}, {"result": []}):
            self.assertIsNone(pr.OrcaTerm.parse_list(raw), repr(raw))
        self.assertEqual(pr.OrcaTerm.parse_list({"result": {"terminals": []}}), [])
        self.assertLessEqual(len(pr.OrcaTerm.parse_list({"result": {"terminals": [raw_term(handle="term_%d" % i) for i in range(pr.ORCATERM_MAX + 50)]}})),
                             pr.ORCATERM_MAX)


class FakeOrca:
    """偽の orca 命令（runner）と偽の Orca のデータの置き場（orca-runtime.json）・偽の orca.exe。"""

    def make(self, test, threaded=False):
        self.dir = tempfile.TemporaryDirectory()
        test.addCleanup(self.dir.cleanup)
        self.exe = os.path.join(self.dir.name, "bin", "orca.exe")
        os.makedirs(os.path.dirname(self.exe))
        open(self.exe, "wb").close()
        self.data = os.path.join(self.dir.name, "orca")
        os.makedirs(self.data)
        self.write_runtime(4242)
        self.calls = []
        self.terms = [raw_term()]
        self.list_reply = None      # None＝self.terms から作る
        self.send_reply = (0, json.dumps({"id": "1", "ok": True, "result": {"send": {"requestId": "r", "stages": ["input_accepted", "turn_started"],
                                                                                         "observation": "supported"}}}).encode(), b"")
        self.now = [100.0]
        self.alive = [True]
        self.term = pr.OrcaTerm(threaded=threaded, data_dirs=[self.data], which=lambda k: None, runner=self.runner, alive=lambda pid: self.alive[0],
                                local_exe=[self.exe], mono=lambda: self.now[0])
        return self.term

    def write_runtime(self, pid):
        with open(os.path.join(self.data, "orca-runtime.json"), "w", encoding="utf-8") as f:
            json.dump({"pid": pid, "authToken": "SECRET-TOKEN-VALUE-0123", "transports": []}, f)

    def runner(self, argv, **kw):
        self.calls.append((list(argv), kw))
        what = argv[1:3]
        if what == ["terminal", "list"]:
            if isinstance(self.list_reply, Exception):
                raise self.list_reply
            if self.list_reply is not None:
                rc, out, err = self.list_reply
            else:
                rc, out, err = 0, json.dumps({"id": "l", "ok": True, "result": {"terminals": self.terms}}).encode(), b""
        elif what == ["terminal", "send"]:
            if isinstance(self.send_reply, Exception):
                raise self.send_reply
            rc, out, err = self.send_reply
        else:
            raise AssertionError("他の orca 命令は呼ばない: %r" % argv)
        return types.SimpleNamespace(returncode=rc, stdout=out, stderr=err)

    def sends(self):
        return [c for c in self.calls if c[0][1:3] == ["terminal", "send"]]


class OrcaTermTest(unittest.TestCase):
    def setUp(self):
        self.fo = FakeOrca()
        self.ot = self.fo.make(self)

    def test_send_argv_is_exact_and_values_are_joined(self):
        self.assertEqual(self.ot.send(H1, "-n 旗に見える文\" 引用"), ("ok", "turn"))
        (argv, kw), = self.fo.sends()
        self.assertEqual(argv, [self.fo.exe, "terminal", "send", "--terminal=" + H1, "--text=-n 旗に見える文\" 引用", "--enter",
                                "--wait-submit=%d" % pr.ORCATERM_WAIT_S, "--json"])
        self.assertEqual(kw["timeout"], pr.ORCACX_SEND_S)
        self.assertGreater(kw["timeout"], pr.ORCATERM_WAIT_S, "見届ける秒より長く待つ")
        self.assertIs(kw["stdin"], subprocess.DEVNULL)
        self.assertNotIn("--interrupt", argv, "割り込みにしない（ブラケット貼り付けにならない）")

    def test_send_needs_exe_and_a_good_handle(self):
        self.assertEqual(self.ot.send("bad handle", "x")[0], "gone")
        self.assertEqual(self.fo.sends(), [])
        os.remove(self.fo.exe)
        self.ot._exe = (None, None)
        self.assertEqual(self.ot.send(H1, "x")[0], "none")
        # .cmd・.bat の殻は受けない（命令行の字を cmd.exe に通さない）
        shell = os.path.join(self.fo.dir.name, "orca.cmd")
        open(shell, "wb").close()
        ot = pr.OrcaTerm(threaded=False, data_dirs=[self.fo.data], which=lambda k: shell, runner=self.fo.runner, local_exe=[])
        self.assertIsNone(ot.exe())
        self.assertEqual(ot.send(H1, "x")[0], "none")
        self.assertEqual(self.fo.sends(), [])

    def test_result_words(self):
        def reply(o, rc=0, err=b""):
            self.fo.send_reply = (rc, json.dumps(o).encode() if not isinstance(o, bytes) else o, err)
            return self.ot.send(H1, "x")
        acc = {"ok": True, "result": {"send": {"stages": ["input_accepted"], "observation": "supported"}}}
        self.assertEqual(reply({"ok": True, "result": {"stages": ["input_accepted", "turn_started"]}}), ("ok", "turn"), "番が始まった")
        self.assertEqual(reply(acc), ("ok", "accepted"), "入力は受けたが番の始まりは見えない（再送しない）")
        self.assertEqual(reply({"ok": True, "result": {"send": {"stages": ["input_accepted"], "observation": "unsupported"}}}), ("ok", "accepted"))
        self.assertEqual(reply({"ok": True, "result": {"handle": H1}}), ("ok", "accepted"), "古い Orca は段の表が無い")
        self.assertEqual(reply({"ok": True, "result": {"stages": ["input_accepted"], "observation": "permission"}}), ("noadd", "入力欄に残っている可能性"))
        for code in ("terminal_handle_stale", "terminal_not_writable", "terminal_exited", "terminal_gone", "no_active_terminal"):
            self.assertEqual(reply({"ok": False, "error": {"code": code, "message": code}}, rc=1), ("gone", code), code)
        self.assertEqual(reply({"ok": False, "error": {"code": "timeout"}}, rc=1)[0], "slow")
        self.assertEqual(reply({"ok": False, "error": {"code": "agent_prompt_blocked"}}, rc=1)[0], "noadd")
        self.assertEqual(reply({"ok": False, "error": {"code": "internal_error"}}, rc=1), ("error", "internal_error"))
        self.assertEqual(reply({"ok": False, "error": {"code": "Weird Code!\n秘密"}}, rc=1)[0], "error")
        self.assertEqual(reply({"ok": False}, rc=1)[0], "error")
        self.assertEqual(reply({"ok": True}, rc=2)[0], "ok", "ok が真なら終わりの値より JSON を信じる")
        self.assertEqual(reply({"x": 1}, rc=2)[0], "error", "ok が無く終わりの値が 0 でない")
        self.assertEqual(reply({}, rc=0), ("error", "noresult"), "{} は成功にしない")
        self.assertEqual(reply({"result": {"send": {"accepted": True}}}, rc=0)[0], "error", "ok が無い返りは終わりの値が 0 でも成功にしない")
        self.assertEqual(reply({"ok": "true"}, rc=0)[0], "error", "ok は真偽の真だけ")
        self.assertEqual(reply(b"not json", rc=0)[0], "error")
        self.assertEqual(reply(b"", rc=0)[0], "error")
        self.assertEqual(reply(b"[]", rc=0)[0], "error")
        # 失敗の JSON が標準エラーへ出る版
        self.fo.send_reply = (1, b"", json.dumps({"ok": False, "error": {"code": "terminal_handle_stale"}}).encode())
        self.assertEqual(self.ot.send(H1, "x"), ("gone", "terminal_handle_stale"))

    REAL_OK = {"ok": True, "id": "x", "result": {"send": {"handle": H1, "accepted": True, "bytesWritten": 58,
                                                         "prompt": {"requestId": "0a1b2c3d-0000-4000-8000-000000000001", "stages": ["input_accepted", "turn_started"],
                                                                    "provider": "claude", "observation": "supported", "processIncarnation": "i", "generation": 3}},
                                                 "mutation": {"kind": "terminal.send", "handle": H1}}}

    def test_real_machine_json(self):
        """実機成功の JSON と、受け付けなかった形（accepted が偽・refusedReason）。"""
        self.fo.send_reply = (0, json.dumps(self.REAL_OK).encode(), b"")
        self.assertEqual(self.ot.send(H1, "x"), ("ok", "turn"))

        def refused(why, rc=0):
            o = json.loads(json.dumps(self.REAL_OK))
            o["result"]["send"].update(accepted=False, refusedReason=why)
            o["result"]["send"]["prompt"]["stages"] = []
            self.fo.send_reply = (rc, json.dumps(o).encode(), b"")
            return self.ot.send(H1, "x")
        for why in ("permission", "approval-unseen", "Permission-Prompt"):
            self.assertEqual(refused(why), ("noadd", "refused"), why)
        for why in ("no-agent", "not-writable"):
            self.assertEqual(refused(why), ("gone", "refused"), why)
        self.assertEqual(refused("something-new"), ("error", "refused"))
        self.assertEqual(refused(None), ("error", "refused"))
        # 受けたが Orca が許可の画面と言った
        o = json.loads(json.dumps(self.REAL_OK))
        o["result"]["send"]["prompt"].update(stages=["input_accepted"], observation="permission")
        self.fo.send_reply = (0, json.dumps(o).encode(), b"")
        self.assertEqual(self.ot.send(H1, "x"), ("noadd", "入力欄に残っている可能性"))
        # 受けたが番の始まりは見えない
        o["result"]["send"]["prompt"].update(stages=["input_accepted"], observation="supported")
        self.fo.send_reply = (0, json.dumps(o).encode(), b"")
        self.assertEqual(self.ot.send(H1, "x"), ("ok", "accepted"))
        # 古い handle の失敗（トップの ok が偽・error.code）
        self.fo.send_reply = (1, json.dumps({"id": "x", "ok": False, "error": {"code": "terminal_handle_stale", "message": "terminal_handle_stale"}}).encode(), b"")
        self.assertEqual(self.ot.send(H1, "x"), ("gone", "terminal_handle_stale"))

    def test_timeout_and_oserror(self):
        self.fo.send_reply = subprocess.TimeoutExpired("orca", 25)
        self.assertEqual(self.ot.send(H1, "x"), ("slow", "timeout"), "届いたか分からない＝再送しない")
        self.fo.send_reply = OSError("x")
        self.assertEqual(self.ot.send(H1, "x")[0], "error")

    def test_list_cache(self):
        self.assertEqual(self.ot.cached(), [], "引くまでは空")
        self.assertEqual([t["handle"] for t in self.ot.refresh()], [H1], "引いた一覧をそのまま返す")
        (argv, kw), = self.fo.calls
        self.assertEqual(argv, [self.fo.exe, "terminal", "list", "--json"])
        self.assertEqual([t["handle"] for t in self.ot.cached()], [H1])
        # 引けない間は前の値のまま・ORCATERM_KEEP_S を越えたら空
        self.fo.list_reply = (1, b"", b"x")
        self.assertIsNone(self.ot.refresh())
        self.assertEqual([t["handle"] for t in self.ot.cached()], [H1], "引けなかった回は前の値を覚えたまま")
        self.fo.list_reply = subprocess.TimeoutExpired("orca", 10)
        self.assertIsNone(self.ot.refresh())
        self.fo.list_reply = (0, b"{broken", b"")
        self.assertIsNone(self.ot.refresh())
        self.assertEqual(len(self.ot.cached()), 1)
        self.fo.now[0] += pr.ORCATERM_KEEP_S + 1
        self.assertEqual(self.ot.cached(), [], "古い控えは使わない")
        # Orca が動いていない（pid が居ない）＝呼ばずに空
        self.fo.list_reply = None
        self.assertIsNotNone(self.ot.refresh())
        n = len(self.fo.calls)
        self.fo.alive[0] = False
        self.assertIsNone(self.ot.refresh())
        self.assertEqual(len(self.fo.calls), n, "動いていない Orca の命令は呼ばない")
        self.assertEqual(self.ot.cached(), [])

    def test_older_fetch_never_overwrites_a_newer_one(self):
        """引き直しが重なって、遅く始まった方が先に戻った時、早く始まった方の古い一覧で控えを上書きしない。"""
        old_list = [raw_term(handle=H2, title="古い一覧")]
        new_list = [raw_term(handle=H1)]
        order = []
        inner = []

        def runner(argv, **kw):
            n = len(order)
            order.append(n)
            if n == 0:   # 先に始めた引き直しの途中で、後の引き直しが終わる
                inner.append(self.ot.refresh())
                return types.SimpleNamespace(returncode=0, stdout=json.dumps({"ok": True, "result": {"terminals": old_list}}).encode(), stderr=b"")
            return types.SimpleNamespace(returncode=0, stdout=json.dumps({"ok": True, "result": {"terminals": new_list}}).encode(), stderr=b"")
        self.ot.runner = runner
        got = self.ot.refresh()
        self.assertEqual([t["handle"] for t in got], [H2], "呼んだ側には自分の引いた一覧を返す")
        self.assertEqual([t["handle"] for t in inner[0]], [H1])
        self.assertEqual([t["handle"] for t in self.ot.cached()], [H1], "控えは新しく始めた方の一覧のまま")

    def test_change_detection_ignores_the_screen_tail(self):
        changes = []
        self.ot.on_change = lambda: changes.append(1)
        self.ot.refresh()
        self.assertEqual(changes, [1])
        self.fo.terms = [raw_term(preview=idle_screen(NAME) + "\n毎回変わる画面の字")]
        self.ot.refresh()
        self.assertEqual(changes, [1], "画面の後ろの字だけの違いでは知らせない")
        self.assertIn("毎回変わる", self.ot.cached()[0]["tail"], "控えは新しい画面に替わる")
        for kw in ({"title": "別の題"}, {"writable": False}, {"verdict": "idle"}, {"orphaned": True}, {"connected": False}, {"agentIdentity": "codex"}):
            self.fo.terms = [raw_term(**kw)]
            n = len(changes)
            self.ot.refresh()
            self.assertEqual(len(changes), n + 1, repr(kw))

    def test_kick_is_rate_limited_and_never_blocks_a_scan(self):
        changes = []
        self.ot.on_change = lambda: changes.append(1)
        self.ot.kick()
        self.ot.kick()
        self.assertEqual(len([c for c in self.fo.calls if c[0][2] == "list"]), 1, "ORCATERM_LIST_S の間は引き直さない")
        self.assertEqual(changes, [1], "一覧が変わった時だけ知らせる")
        self.fo.now[0] += pr.ORCATERM_LIST_S + 1
        self.ot.kick()
        self.assertEqual(len([c for c in self.fo.calls if c[0][2] == "list"]), 2)
        self.assertEqual(changes, [1], "同じ一覧なら知らせない")
        # 錠の中（CliAllCards の見直し）からの cached は命令を呼ばない
        n = len(self.fo.calls)
        self.ot.cached()
        self.assertEqual(len(self.fo.calls), n)

    def test_threaded_kick_runs_in_a_thread(self):
        fo = FakeOrca()
        ot = fo.make(self, threaded=True)
        done = __import__("threading").Event()
        orig = fo.runner

        def slow(argv, **kw):
            out = orig(argv, **kw)
            done.set()
            return out
        ot.runner = slow
        ot.kick()
        self.assertTrue(done.wait(5))
        for _ in range(100):
            if ot.cached():
                break
            __import__("time").sleep(0.05)
        self.assertEqual([t["handle"] for t in ot.cached()], [H1])

    def test_config_switch(self):
        self.assertEqual(pr.ORCATERM_DEFAULT, pr.pcr_defaults.FLAVOR != "public")
        self.assertEqual(pr.orca_term_for({}) is not None, pr.ORCATERM_DEFAULT)
        self.assertIsNone(pr.orca_term_for({"orca_term": False}))
        self.assertIsNone(pr.orca_term_for({"orca_term": True, "conv_native_say": False}))
        self.assertIsInstance(pr.orca_term_for({"orca_term": True}), pr.OrcaTerm)
        with open(pr.__file__, encoding="utf-8") as f:
            src = f.read()
        self.assertIn("srv.orcaterm = orca_term_for(cfg)", src)
        self.assertIn("srv.cliall.orcaterm = srv.orcaterm", src)
        self.assertEqual(pr.VERSION, pr.pcr_defaults.PUBLIC_VERSION if pr.pcr_defaults.APP_VERSION else "1.91.0")


class InteractiveServerTest(B.BgServerTest):
    """サーバー: 動いている対話の会話（Orca のターミナルの中）のカード・関所・送る担当・接続の道（偽の orca 命令・偽の claude agents --json）。"""
    locals().update({n: None for n in dir(B.BgServerTest) if n.startswith("test_")})   # 土台の試験は回さない

    def setUp(self):
        super().setUp()
        self.rec = self.put(S7, [T.conv_line("user", "対話の最初の発言", entrypoint="cli", cwd=self.work), T.conv_line(text="答え")], age=30)
        self.lid = "local_" + S7
        self.name = "📅むす日開発＠自"
        self.status = "idle"
        self.agents_out = self.interactive()
        self.fo = FakeOrca()
        self.ot = self.fo.make(self)
        self.fo.terms = [raw_term(path=self.work.replace("\\", "/"))]
        self.srv.orcaterm = self.ot
        self.srv.cliall.orcaterm = self.ot
        self.srv.topen = lambda argv, cwd: "pt"

    def interactive(self, **kw):
        d = {"pid": 17580, "kind": "interactive", "sessionId": S7, "name": self.name, "status": self.status, "cwd": self.work}
        d.update(kw)
        return json.dumps([d]).encode()

    def card(self):
        self.srv.cliall.status(S7)
        self.ot.refresh()
        self.srv.cliall.dirty = True
        return self.srv.cliall.find(self.lid)

    def check(self, text, card=None):
        return self.srv._cli_check(self.lid, card or self.card(), text, False)

    def say(self, text="続きをお願い", handle=None, dev="x7pro"):
        """関所と同じに番の印を取ってから _cli_orcaterm_for を呼ぶ → 頼んだ端末の訳の語。"""
        self.assertTrue(self.srv.clisay.take(S7))
        n = len(self.srv.csaid)
        self.srv._cli_orcaterm_for(dev, self.lid, S7, text, handle or H1)
        self.assertEqual(len(self.srv.csaid), n + 1)
        self.assertEqual(self.srv.csaid[-1][:2], (dev, self.lid))
        self.assertFalse(self.srv.clisay.busy(S7), "番の印は必ず戻す")
        return self.srv.csaid[-1][2]

    def test_card_gets_the_handle_only_when_it_matches(self):
        c = self.card()
        self.assertEqual(c["orcaterm"], H1)
        self.assertTrue(c["run"] and not c["bg"] and not c["resume"] and not c["say"], "動いている対話の会話")
        self.fo.terms = [raw_term(path=self.work.replace("\\", "/"), title="別の題")]
        self.assertEqual(self.card()["orcaterm"], "")
        self.fo.terms = [raw_term(path=self.work.replace("\\", "/"), writable=False)]
        self.assertEqual(self.card()["orcaterm"], "")
        self.fo.terms = []
        self.assertEqual(self.card()["orcaterm"], "")
        self.fo.terms = [raw_term(path=self.work.replace("\\", "/"))]
        self.srv.cliall.orcaterm = None
        self.assertEqual(self.card()["orcaterm"], "", "係が無い（config の orca_term が偽）なら付けない")
        self.assertEqual(self.srv.cliall.find(self.lid)["orcaterm"], "")

    def test_scan_never_calls_orca_under_the_lock(self):
        """_scan（錠の中）は控えを読むだけ。一覧を引くのは live() の頭（錠の外）。"""
        self.ot.refresh()
        n = len(self.fo.calls)
        with self.srv.cliall.lock:
            self.srv.cliall._scan(dict(self.srv.cliall.run))
        self.assertEqual(len(self.fo.calls), n)
        self.srv.cliall.live()
        self.assertGreaterEqual(len(self.fo.calls), n)   # live() は（間隔が来ていれば）錠の外で引く

    def test_card_is_sendable_with_send_files_topen_only(self):
        c = self.card()
        flags = {}
        pr.sessions_line([c], [], 2_000_000_000_000, v2=11, bmark=True, flags_out=flags)
        self.assertIn("b", flags[self.lid])
        self.assertEqual(self.srv._can_words(c, flags[self.lid], True) - {"sug"}, {"send", "files", "topen"}, "attach できない＝「/」・モデル・止めるは付けない")
        self.assertIn("sug", self.srv._can_words(c, flags[self.lid], True))
        self.assertEqual(self.srv._can_words(c, "o", False), {"topen"}, "clisay を言わない接続は読むだけ")
        self.assertIsNone(self.srv._slash_mode(c))
        self.assertIn(self.srv._cm_how_of(c), (None, "no"))
        # 合わないカードには印 b が付かない
        flags2 = {}
        pr.sessions_line([dict(c, orcaterm="")], [], 2_000_000_000_000, v2=11, bmark=True, flags_out=flags2)
        self.assertNotIn("b", flags2[self.lid])
        flags3 = {}
        pr.sessions_line([c], [], 2_000_000_000_000, v2=4, bmark=False, flags_out=flags3)
        self.assertNotIn("b", flags3[self.lid], "clisay を言わない接続には印 b を出さない")

    def test_check(self):
        c = self.card()
        got = self.check("続きをお願い\n添付: C:\\x\\a.png", c)
        self.assertEqual(got, ("cliorca", self.lid, S7, "続きをお願い 添付: C:\\x\\a.png", H1), "添付の行は 1 行につなぐ")
        self.assertTrue(self.srv.clisay.busy(S7), "送る間は番の印を持つ")
        self.assertEqual(self.check("もう 1 つ"), "busy", "同じ会話へ同時に 2 つ打たない")
        self.srv.clisay.drop(S7)
        self.assertEqual(self.srv._cli_check(self.lid, c, "x", True), "ro", "確かめだけは何も積まない")
        self.assertEqual(self.check(None), "nohint")
        for bad in ("/model opus", "/review", " /x", "@誰か", "!ls", "#メモ", "a\r\nb", "あ\n/x", "あ\n@x", "あ\n!x", "あ\n#x", "a\x7fb", "a\x1bb",
                    "あ" * (pr.SAY_MAX + 1)):
            self.assertEqual(self.check(bad), "unsafe", repr(bad))
        self.assertFalse(self.srv.clisay.busy(S7), "断った文は番の印を取らない")
        self.assertEqual(self.check("-n 旗に見える文")[3], "-n 旗に見える文")
        self.srv.clisay.drop(S7)

    def test_check_refuses_without_a_way(self):
        c = self.card()
        self.srv.orcaterm = None
        self.assertEqual(self.check("続き", c), "ro", "係が無い")
        self.srv.orcaterm = self.ot
        os.remove(self.fo.exe)
        self.ot._exe = (None, None)
        self.assertEqual(self.check("続き", c), "ro", "orca が見つからない")
        self.assertEqual(self.check("続き", dict(c, orcaterm="")), "ro", "ターミナルに合わない対話の会話は今まで通り送らない")
        self.assertFalse(self.srv.clisay.busy(S7))
        open(self.fo.exe, "wb").close()
        self.ot._exe = (None, None)
        self.assertEqual(self.check("続き", dict(c, orcaterm="../x")), "gone")
        self.assertFalse(self.srv.clisay.busy(S7))

    def test_send_ok_argv_and_busy_session(self):
        self.status = "busy"
        self.agents_out = self.interactive()
        self.assertEqual(self.say("続きをお願い"), "ok", "考え中でも送る（Claude Code は順番待ちにする）")
        (argv, _), = self.fo.sends()
        self.assertEqual(argv[1:], ["terminal", "send", "--terminal=" + H1, "--text=続きをお願い", "--enter", "--wait-submit=%d" % pr.ORCATERM_WAIT_S, "--json"])
        # 入力は受けたが番の始まりが見えない＝やはり ok（再送しない）
        self.fo.send_reply = (0, json.dumps({"ok": True, "result": {"stages": ["input_accepted"]}}).encode(), b"")
        self.assertEqual(self.say("二通目"), "ok")
        self.assertEqual(len(self.fo.sends()), 2)

    def test_send_words(self):
        for reply, want in (((1, json.dumps({"ok": False, "error": {"code": "terminal_not_writable"}}).encode(), b""), "gone"),
                            ((1, json.dumps({"ok": False, "error": {"code": "terminal_handle_stale"}}).encode(), b""), "gone"),
                            (subprocess.TimeoutExpired("orca", 25), "slow"),
                            (OSError("x"), "error"),
                            ((1, json.dumps({"ok": False, "error": {"code": "weird"}}).encode(), b""), "error"),
                            ((0, json.dumps({"ok": True, "result": {"observation": "permission"}}).encode(), b""), "noadd")):
            self.fo.send_reply = reply
            self.assertEqual(self.say(), want)

    def test_rechecks_before_sending(self):
        n = lambda: len(self.fo.sends())   # noqa: E731
        # 動いていない・裏の会話になった
        self.agents_out = b"[]"
        self.assertEqual(self.say(), "gone")
        self.agents_out = self.interactive(kind="background", state="idle")
        self.assertEqual(self.say(), "gone")
        # 許可・問いの答え待ち
        self.agents_out = self.interactive(state="blocked")
        self.assertEqual(self.say(), "noadd")
        self.agents_out = self.interactive(status="waiting")
        self.assertEqual(self.say(), "noadd")
        # claude agents が引けない
        self.agents_out = OSError("引けない")
        self.assertEqual(self.say(), "error")
        self.agents_out = self.interactive()
        # 一覧が引けない
        self.fo.list_reply = (1, b"", b"x")
        self.assertEqual(self.say(), "error")
        self.fo.list_reply = None
        # ターミナルが変わった（別のハンドル・題が変わった・書けなくなった・同じ題が増えた）
        w = self.work.replace("\\", "/")
        self.assertEqual(self.say(handle=H2), "gone", "札が持っていたハンドルと今の突き合わせが違う")
        for terms in ([raw_term(path=w, title="別の題")], [raw_term(path=w, writable=False)], [raw_term(path=w), raw_term(handle=H2, path=w)], []):
            self.fo.terms = terms
            self.assertEqual(self.say(), "gone", repr(terms)[:80])
        # 画面に入力欄の枠と名前が見えない（名前の枠が無い＝突き合わせが決められない）
        self.fo.terms = [raw_term(path=w, preview="❯\n──────")]
        self.assertEqual(self.say(), "gone")
        # 画面に許可・問いの字が出ている
        self.fo.terms = [raw_term(path=w, preview=idle_screen(self.name) + "\nDo you want to proceed?\n ❯ 1. Yes\n  2. No")]
        self.assertEqual(self.say(), "noadd")
        # 入力欄（❯ の行と枠）が見えない（名前の枠はある）
        self.fo.terms = [raw_term(path=w, preview="──────── %s ─\n考え中の字\n⏵⏵ auto mode on" % self.name)]
        self.assertEqual(self.say(), "noadd")
        # 止めるスイッチ
        self.fo.terms = [raw_term(path=w)]
        self.srv.title_check = lambda: "strict"
        self.assertEqual(self.say(), "stop")
        self.assertEqual(n(), 0, "どれも打ち込んでいない")
        self.srv.title_check = lambda: "warn"
        self.assertEqual(self.say(), "ok")
        self.assertEqual(n(), 1)

    def test_exception_does_not_stop_the_receiver(self):
        def boom(*a, **k):
            raise RuntimeError("x")
        with mock.patch.object(self.ot, "fresh", boom):
            self.assertEqual(self.say(), "error")
        self.assertEqual(self.fo.sends(), [])

    def test_over_the_wire_and_srvq_path(self):
        c = T.Client(self.srv.port)
        c.send("ping")
        c.conv = []
        self.card()
        self.assertTrue(c.send("csay %s %s" % (self.lid, pr.label_b64("続きをお願い"))).startswith("ok "))
        self.assertEqual(self.until(c, lambda x: x.startswith("csaid %s " % self.lid), sec=8).split(" ")[2], "ok")
        (argv, _), = self.fo.sends()
        self.assertEqual(argv[3:5], ["--terminal=" + H1, "--text=続きをお願い"])
        self.assertFalse(self.srv.clisay.busy(S7))
        # サーバーの預かり・転送の道（_srvq_go）でも同じ担当へ渡る
        code = self.srv._csay(self.lid, "二通目", route="usb")
        self.assertEqual(code, ("cliorca", self.lid, S7, "二通目", H1))
        self.assertEqual(self.srv._srvq_go(code), "ok")
        self.assertEqual(self.fo.sends()[-1][0][4], "--text=二通目")
        self.assertFalse(self.srv.clisay.busy(S7))
        c.close()

    def test_dispatcher_wiring_exists(self):
        with open(pr.__file__, encoding="utf-8") as f:
            src = f.read()
        self.assertIn('code[0] == "cliorca"', src)
        self.assertIn("target=self._cli_orcaterm_for", src)
        self.assertIn('"cliorca": self._cli_orcaterm_for', src)

    def test_log_has_no_text_or_name(self):
        logs = []
        with mock.patch.object(pr, "log", logs.append):
            self.assertEqual(self.say("秘密の頼み"), "ok")
            self.fo.send_reply = (1, json.dumps({"ok": False, "error": {"code": "weird", "message": "秘密の頼み 📅むす日開発＠自"}}).encode(), b"")
            self.assertEqual(self.say("秘密の頼み"), "error")
            self.fo.send_reply = OSError("秘密の頼み")
            self.assertEqual(self.say("秘密の頼み"), "error")
        self.assertTrue(logs)
        self.assertFalse([x for x in logs if "秘密" in x or "＠自" in x or H1 in x or "SECRET" in x], "記録に中身・名前・番号・鍵を書かない")


if __name__ == "__main__":
    unittest.main()
