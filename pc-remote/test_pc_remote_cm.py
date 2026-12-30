"""以前の試験: 会話の途中でモデル・エフォートを替えるのを CLI の会話へも広げる（caps cmany・cmt・cmset2）。
① CLI の裏の会話（印 b）＝記録の api-request の行から今の値（cm）・/model・/effort を csay と同じ関所で attach して打つ（偽の attach）
② サーバーが起こした CLI の会話（ccli・xcli・gcli）＝覚えた値を表（cli opts）の中で替え、生きた処理は閉じる（次の文で選んだ値で起こし直す）
③ Codex・Antigravity のアプリの会話・裏でない CLI の会話は cmt no・cmset2 は ro。
本物の claude・端末は使わない。test_pc_remote_clisay.py の道具を借りる。"""
import json
import os
import tempfile
import threading
import time
import types
import unittest

import pc_remote as pr
import test_pc_remote as T
import test_pc_remote_cliall as C
import test_pc_remote_clisay as S
from test_pc_remote import setUpModule, tearDownModule   # noqa: F401 — 昇格していない前提で回す（以前の固定）

S1, S3 = C.S1, C.S3


def api_req(model, effort, qs="repl_main_thread:outputStyle:custom"):
    """claude 2.1.345 の記録の api-request の行（PC の実物の形・中身は削った）。"""
    return json.dumps({"type": "api-request", "querySource": qs, "sessionId": S1, "timestamp": "2026-12-12T00:00:00.000Z",
                       "params": {"model": model, "max_tokens": 128000, "thinking": {"type": "adaptive"},
                                  "output_config": {"effort": effort}}}) + "\n"


class CliLastCmTest(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.p = os.path.join(self.dir.name, "a.jsonl")

    def tearDown(self):
        self.dir.cleanup()

    def put(self, text):
        with open(self.p, "w", encoding="utf-8") as f:
            f.write(text)

    def test_last_main_request(self):
        self.put(api_req("claude-sonnet-5-5", "low") + api_req("claude-opus-5-5", "high") + api_req("claude-haiku-5-5", "low", qs="sdk")
                 + '{"type":"assistant"}\n')
        self.assertEqual(pr.cli_last_cm(self.p), ("claude-opus-5-5", "high"), "最後の本筋の頼み（querySource が repl_main_thread）の値・sdk 等は見ない")

    def test_missing(self):
        self.put('{"type":"user"}\n{"type":"api-request-blob","message":{"output_config":{"effort":"max"}}}\n')
        self.assertIsNone(pr.cli_last_cm(self.p), "api-request の行が無い（古い版）＝None")
        self.assertIsNone(pr.cli_last_cm(os.path.join(self.dir.name, "none.jsonl")))
        self.put(api_req("Bad Model!", None))
        self.assertEqual(pr.cli_last_cm(self.p), ("-", "-"), "形の違う値は -")


class CmCliServerTest(S.CliSayServerTest):
    """CLI の裏の会話（S1・印 b）・対話の会話（S3・裏でない）・Claude のアプリの会話（app）。受け継いだ csay の試験は回さない（load_tests）。"""

    def cmset2(self, c, lid, m, e):
        c.conv = []
        self.assertTrue(c.send("cmset2 %s %s %s" % (lid, m, e)).startswith("ok "))
        return self.until(c, lambda x: x.startswith("cmsaid %s " % lid), sec=15).split(" ")[2]

    def add_req(self, model, effort):
        with open(self.p1, "a", encoding="utf-8") as f:
            f.write(api_req(model, effort))

    def test_caps(self):
        self.assertIn(" model cmany", self.srv.caps())
        off = pr.Server(pr.Pad(T.FakeInj()), port=0, keys=lambda: {"x7pro": T.KEY}, idle=2.0, model=False,
                        cards=types.SimpleNamespace(live=lambda: [], find=lambda lid: None))
        self.addCleanup(off.close)
        self.assertNotIn(" cmany", off.caps(), "モデルを替えない受け口（config の model: false）は言わない")

    def test_how(self):
        self.srv.cards.live()
        self.assertEqual(self.srv._cm_how(self.lid), "claude", "裏の会話＝/model・/effort を打てる")
        self.assertEqual(self.srv._cm_how("local_" + S3), "no", "対話の会話（裏でない＝attach できない）")
        self.assertEqual(self.srv._cm_how("local_aaaaaaaa-0000-4000-8000-00000000000a"), "claude", "Claude のアプリの会話")
        self.assertIsNone(self.srv._cm_how("local_ffffffff-0000-4000-8000-00000000000f"), "無い会話は送らない")
        self.srv.clisay = None
        del self.srv.clisay_ok
        self.assertEqual(self.srv._cm_how(self.lid), "no", "送る係の無い受け口は替えられない")

    def test_cm_and_cmt_lines(self):
        self.add_req("claude-opus-5-5", "medium")
        c = T.Client(self.srv.port)
        self.assertTrue(c.send("sessions 11").startswith("ok "))
        self.assertTrue(c.send("watch " + self.lid).startswith("ok "))
        self.until(c, lambda x: x == "cm %s claude-opus-5-5 medium" % self.lid)
        self.until(c, lambda x: x == "cmt %s claude" % self.lid)
        c.close()

    def test_set_model_and_effort(self):
        self.add_req("claude-opus-5-5", "medium")
        c = T.Client(self.srv.port)
        self.assertEqual(self.cmset2(c, self.lid, "sonnet", "high"), "ok")
        texts = [w for f in self.fakes for w in f.writes if w not in (b"\r", b"\x1a")]
        self.assertEqual(texts, [b"/model sonnet", b"/effort high"], "受け口が作った字だけを順に打つ（/model の後に /effort）")
        self.assertTrue(all(b"\r" in f.writes for f in self.fakes), "どちらも Enter まで")
        self.assertEqual(self.srv._cm_line(self.lid), "cm %s sonnet high" % self.lid, "打てた値を記録の値が変わるまで出す")
        self.add_req("claude-sonnet-5-5", "high")
        self.assertEqual(self.srv._cm_line(self.lid), "cm %s claude-sonnet-5-5 high" % self.lid, "次の番の頼みが来たら記録の値")
        c.close()

    def test_effort_only(self):
        c = T.Client(self.srv.port)
        self.assertEqual(self.cmset2(c, self.lid, "-", "max"), "ok")
        self.assertEqual([w for f in self.fakes for w in f.writes if w not in (b"\r", b"\x1a")], [b"/effort max"])
        c.close()

    def test_refuse(self):
        c = T.Client(self.srv.port)
        self.assertEqual(self.cmset2(c, self.lid, "gpt-5", "-"), "unsafe", "Claude の会話は表（CM_MODELS）の名前だけ")
        self.assertEqual(self.cmset2(c, "local_" + S3, "opus", "-"), "ro", "裏でない CLI の会話は替えられない")
        self.ask_tool()
        self.set_state(state="blocked")
        self.assertEqual(self.cmset2(c, self.lid, "opus", "-"), "noadd", "許可・問いの答え待ちは打たない（csay と同じ関所・Enter が答えになり得る）")
        self.set_state(state="paused", status="idle")
        self.assertEqual(self.cmset2(c, self.lid, "opus", "-"), "unknown", "知らない様子は打たない")
        self.set_state(state="working", status="busy")
        self.assertEqual(self.cmset2(c, self.lid, "opus", "-"), "running", "考え中は打たない（文と違い番の途中に替えない）")
        self.set_state(status="idle", state="done")
        self.mode[0] = "strict"
        self.assertEqual(self.cmset2(c, self.lid, "opus", "-"), "stop", "止めるスイッチ（strict）の間は打たない")
        self.assertEqual([w for f in self.fakes for w in f.writes if w not in (b"\r", b"\x1a")], [], "どれも字を打たない")
        c.close()
        for bad in ("cmset2 %s - -" % self.lid, "cmset2 %s Opus -" % self.lid, "cmset2 x opus -", "cmset2 %s opus" % self.lid):
            c = T.Client(self.srv.port)
            self.assertTrue(c.send(bad).startswith("ng"), bad)
            c.close()

    def test_ble_connection_is_told_cmt_no(self):
        """BLE の道の接続には cmt claude を言わない（cmset2 は stop で断る＝替えられると言わない）。"""
        self.srv.cards.live()
        for ble, want in ((True, "no"), (False, "claude")):
            sent = []
            cv = pr.conv_state()
            cv["ble"] = ble
            w = pr.conv_state()
            w["lid"] = self.lid
            try:
                self.srv._tell_one(sent.append, cv, w, time.monotonic(), [100], [5], [100])
            except Exception:   # noqa: BLE001 — cmt の後の流れ（記録を読む）は見ない
                pass
            self.assertIn("cmt %s %s" % (self.lid, want), sent, ble)

    def test_ble_and_no_model(self):
        self.assertEqual(self.srv._cmset_any("x7pro", "ble", self.lid, "opus", None), "stop")
        self.srv.model_ok = False
        self.assertEqual(self.srv._cmset_any("x7pro", "wifi", self.lid, "opus", None), "stop")

    def test_no_text_in_log(self):
        logged = []
        old = pr.log
        pr.log = lambda m: logged.append(m)
        try:
            c = T.Client(self.srv.port)
            self.assertEqual(self.cmset2(c, self.lid, "haiku", "-"), "ok")
            c.close()
        finally:
            pr.log = old
        self.assertTrue(any("モデル: CLI の会話" in m and "→ ok" in m for m in logged), logged)


class FakeLive:
    def __init__(self, busy=False, perm=None):
        self.alive, self.busy, self.closing, self.perm = True, busy, False, perm
        self.closed = threading.Event()

    def perm_now(self):
        return self.perm

    def close(self):
        self.closed.set()


class LiveSetOptTest(unittest.TestCase):
    TID = "11111111-0000-4000-8000-000000000001"

    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.ag = pr.Agents(root=os.path.join(self.dir.name, "agents"), which=lambda k: None)
        self.ag.threads[self.TID] = {"kind": "xcli", "title": "t", "created": 1, "last": 1, "resume": "r", "error": "",
                                     "model": "gpt-5.5", "effort": "low", "perm": "ask"}
        tab = {"models": [{"id": "gpt-5.5", "name": "GPT-5.5", "efforts": ["low", "high"], "def_effort": "low"},
                          {"id": "gpt-mini", "name": "mini", "efforts": ["medium"], "def_effort": "medium"}],
               "def_model": "gpt-5.5", "perms": ["ask", "plan"]}
        self.ag.opts_get = lambda kind, ask=False: tab

    def tearDown(self):
        self.dir.cleanup()

    def test_change_and_restart(self):
        s = self.ag.live[self.TID] = FakeLive()
        self.assertEqual(self.ag.live_setopt(self.TID, None, "high"), "ok")
        self.assertEqual((self.ag.threads[self.TID]["model"], self.ag.threads[self.TID]["effort"]), ("gpt-5.5", "high"))
        self.assertTrue(s.closed.wait(2), "生きた処理は閉じる（次の文で選んだ値で続きから起こし直す）")
        self.assertEqual(self.ag.live_opt(self.TID), ("xcli", "gpt-5.5", "high"))
        with open(os.path.join(self.dir.name, "agents", "threads.json"), encoding="utf-8") as f:
            self.assertEqual(json.load(f)[self.TID]["effort"], "high", "覚えに書く（受け口を起こし直しても残る）")

    def test_model_only_drops_effort_not_in_new_model(self):
        self.assertEqual(self.ag.live_setopt(self.TID, "gpt-mini", None), "ok")
        self.assertEqual(self.ag.live_opt(self.TID), ("xcli", "gpt-mini", "-"), "前の段が新しいモデルに無い＝段は既定へ")

    def test_refuse(self):
        self.assertEqual(self.ag.live_setopt(self.TID, "claude-opus", None), "badopt", "表に無いモデル")
        self.assertEqual(self.ag.live_setopt(self.TID, "gpt-mini", "high"), "badopt", "そのモデルに無い段")
        self.ag.live[self.TID] = FakeLive(busy=True)
        self.assertEqual(self.ag.live_setopt(self.TID, None, "high"), "running", "考え中は替えない")
        self.ag.live[self.TID] = FakeLive(perm=("p1", "x"))
        self.assertEqual(self.ag.live_setopt(self.TID, None, "high"), "running", "許可待ちは替えない")
        self.assertEqual(self.ag.live_setopt("22222222-0000-4000-8000-000000000002", None, "high"), "gone")
        self.assertEqual(self.ag.live_opt(self.TID), ("xcli", "gpt-5.5", "low"), "断った時は覚えを変えない")

    def test_perm_is_not_checked_and_starting_is_busy(self):
        """権限は照らさない（始めた時の型が今の表に無くてもモデル・段は替えられる）・起こしている最中は busy。"""
        self.ag.threads[self.TID]["perm"] = "auto"   # 今の表（ask・plan）に無い型
        self.assertEqual(self.ag.live_setopt(self.TID, None, "high"), "ok", "モデル・段だけ照らす")
        self.assertEqual(self.ag.threads[self.TID]["perm"], "auto", "権限の覚えは変えない（起こし直しの _opts_resolve が照らす）")
        self.ag.starting.add(self.TID)
        self.assertEqual(self.ag.live_setopt(self.TID, None, "low"), "busy", "起こしている最中は替えない")
        self.assertEqual(self.ag.live_opt(self.TID), ("xcli", "gpt-5.5", "high"))


class CmHowLiveTest(unittest.TestCase):
    """サーバーが起こした CLI の会話・Codex・Antigravity のアプリの会話の cmt の型と cmset2。"""
    LID = "local_11111111-0000-4000-8000-000000000001"

    def setUp(self):
        self.cards = {self.LID: {"lid": self.LID, "agent": "gcli", "live": True, "tid": self.LID[6:]},
                      "local_c": {"lid": "local_c", "src": "codex", "ro": False},
                      "local_g": {"lid": "local_g", "src": "gemini"},
                      "local_e": {"lid": "local_e", "agent": "claude", "tid": "e"}}
        self.calls = []
        self.models = [{"id": "gemini-3-pro"}]
        ag = types.SimpleNamespace(opts_get=lambda kind, ask=False: {"models": self.models},
                                   live_setopt=lambda tid, m, e: self.calls.append((tid, m, e)) or "ok",
                                   live_opt=lambda tid: ("gcli", "gemini-3-pro", "-"), live_close_all=lambda: None)
        self.srv = pr.Server(pr.Pad(T.FakeInj()), port=0, keys=lambda: {"x7pro": T.KEY}, idle=2.0, title_check=lambda: "warn",
                             cards=types.SimpleNamespace(live=lambda: list(self.cards.values()), find=self.cards.get))
        self.srv.agents = ag
        self.addCleanup(self.srv.close)

    def test_how(self):
        self.assertEqual(self.srv._cm_how(self.LID), "gcli")
        self.assertEqual(self.srv._cm_how("local_c"), "no", "Codex のアプリの会話は替えられない")
        self.assertEqual(self.srv._cm_how("local_g"), "no", "Antigravity のアプリの会話は替えられない")
        self.assertEqual(self.srv._cm_how("local_e"), "no", "exec で動かす会話は替えられない")
        self.models = []
        self.assertEqual(self.srv._cm_how(self.LID), "no", "表がまだ無い＝替えられない")

    def test_set(self):
        self.assertEqual(self.srv._cm_line(self.LID), "cm %s gemini-3-pro -" % self.LID)
        self.assertEqual(self.srv._cmset_any("x7pro", "wifi", self.LID, "gemini-3-pro", "high"), "ok")
        self.assertEqual(self.calls, [(self.LID[6:], "gemini-3-pro", "high")])
        self.assertEqual(self.srv._cmset_any("x7pro", "wifi", "local_c", "gpt-5.5", None), "ro")
        self.srv.title_check = lambda: "strict"
        self.assertEqual(self.srv._cmset_any("x7pro", "wifi", self.LID, "gemini-3-pro", None), "stop")
        self.assertEqual(len(self.calls), 1)


def load_tests(loader, tests, pattern):
    """CmCliServerTest は CliSayServerTest の setUp を借りるだけ（受け継いだ試験は test_pc_remote_clisay で回す）。"""
    suite = unittest.TestSuite()
    for cls in (CliLastCmTest, CmCliServerTest, LiveSetOptTest, CmHowLiveTest):
        names = [n for n in loader.getTestCaseNames(cls) if cls is not CmCliServerTest or n in CmCliServerTest.__dict__]
        suite.addTests(cls(n) for n in names)
    return suite


if __name__ == "__main__":
    unittest.main()
