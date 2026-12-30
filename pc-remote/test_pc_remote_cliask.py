# -*- coding: utf-8 -*-
"""CLI の会話の選ぶ形の問い（問いのカード CliAsks）・計画の承認・考え中に送る（差し込み・預かり）の試験。
Claude の裏の会話は本物の口とフックの型（hookperm_main）で、Codex・Antigravity は担当（LiveCodex・LiveAgy）の on に本物の形の行を渡す。"""
import collections
import io
import json
import os
import tempfile
import threading
import time
import types
import unittest

import pc_remote as pr
import test_pc_remote_cliall as C
import test_pc_remote_hookperm as H

S1 = C.S1
LID = "local_" + S1
ASK_Q = dict(H.WRITE_Q, tool_name="AskUserQuestion", permission_suggestions=None,
             tool_input={"questions": [{"question": "好きな色は？", "header": "色", "multiSelect": False,
                                        "options": [{"label": "赤", "description": "赤を選ぶ"}, {"label": "青", "description": "青を選ぶ"}]}]})
PLAN_Q = dict(H.WRITE_Q, tool_name="ExitPlanMode", permission_suggestions=None, tool_input={})
# agy 1.5.30 の elicitation/create の本物の形（ask_question・選び肢 赤 青）
AGY_ELICIT = {"sessionId": "agy-s", "toolCallId": "call_1", "mode": "form", "message": "The agent has a question.",
              "requestedSchema": {"type": "object", "properties": {
                  "q1": {"type": "string", "title": "好きな色は？", "oneOf": [{"const": "1", "title": "赤"}, {"const": "2", "title": "青"}]},
                  "q1_other": {"type": "string", "title": "Other", "description": "Optional free-form answer to: 好きな色は？"}}}}


class CliAsksTest(unittest.TestCase):
    def setUp(self):
        self.a = pr.CliAsks(clock=lambda: 1000)
        self.got = []

    def done(self, answers):
        self.got.append(answers)
        return "ok"

    def test_card_shape_and_answer(self):
        base = self.a.add(LID, "Claude の質問", [{"question": "色は？", "options": ["赤", "青"], "notes": ["あか", ""], "other": True}], self.done)
        self.assertGreaterEqual(base, pr.CLI_ASK_BASE)
        c, = self.a.cards()
        self.assertEqual((c["id"], c["kind"], c["lid"], c["options"], c["notes"], c["session_id"]), (base, "ask", LID, ["赤", "青"], ["あか", ""], ""))
        self.assertEqual(pr.norm_reply(dict(c, lid=None)) is not None, True, "返事の札と同じ形（reply の行・rmeta が作れる）")
        self.assertIn(" " + pr._b64("青", pr.CHOICE_OPT), pr.reply_line(c))
        self.assertTrue(pr.rmeta_line(c, LID).startswith("rmeta %d %s " % (base, LID)), "会話の欄に CLI の会話")
        self.assertTrue(self.a.has_lid(LID))
        self.assertEqual(self.a.answer(base, 1, "青"), "ok")
        self.assertEqual(self.got, [[(1, "青")]])
        self.assertEqual(self.a.cards(), [])
        self.assertEqual(self.a.answer(base, 1, "青"), "gone", "2 回目は通らない")

    def test_steps_other_and_noadd(self):
        qs = [{"question": "一問目", "options": ["A", "B"]}, {"question": "二問目", "options": ["C", "D"], "other": True}]
        base = self.a.add(LID, "t", qs, self.done)
        self.assertEqual(self.a.answer(base, None, "自由"), "noadd", "自分の言葉を受けない問い")
        self.assertEqual(self.a.answer(base, 0, "B"), "noadd", "番号と言葉が合わない")
        self.assertEqual(self.a.answer(base, 0, "A"), "ok")
        c, = self.a.cards()
        self.assertEqual((c["id"], c["question"], c["show_q"]), (base + 1, "二問目", "（2/2）二問目"))
        self.assertEqual(self.a.answer(base, 1, "D"), "gone", "前の問いの番号はもう無い")
        self.assertEqual(self.a.answer(base + 1, None, "  ほかの答え "), "ok")
        self.assertEqual(self.got, [[(0, "A"), (None, "ほかの答え")]])

    def test_bad_shapes_and_many(self):
        self.assertIsNone(self.a.add("x", "t", [{"question": "q", "options": ["a"]}], self.done))
        self.assertIsNone(self.a.add(LID, "t", [{"question": "q", "options": []}], self.done), "釦の無い問いは出さない")
        self.assertIsNone(self.a.add(LID, "t", [{"question": "", "options": ["a"]}], self.done))
        self.assertIsNone(self.a.add(LID, "t", [{"question": "q", "options": ["a"]}] * 5, self.done))
        base = self.a.add(LID, "t", [{"question": "q", "options": list("abcdef")}], self.done)
        c, = self.a.cards()
        self.assertEqual(len(c["options"]), pr.MAX_CHOICES)
        self.assertIn("最初の 4 つ", c["question"])
        self.assertTrue(self.a.drop(base))
        self.assertFalse(self.a.has_lid(LID))


class HookAskTest(unittest.TestCase):
    """Claude の裏の会話: 本物の口とフックの型で AskUserQuestion・ExitPlanMode。"""

    def setUp(self):
        self.d = tempfile.TemporaryDirectory()
        self.asks = pr.CliAsks()
        self.hp = pr.HookPerms(state=lambda sid: (None, None), hurry=lambda: None, root=self.d.name, wait_s=5, tick=0.05, asks=self.asks)
        self.port = self.hp.start()
        self.kid, self.key = self.hp.new_key()

    def tearDown(self):
        self.hp.sock.close()
        self.d.cleanup()

    def test_ask_answer(self):
        h = H.HookRun(self.port, self.kid, self.key, ASK_Q)
        c, = H.wait_for(self.asks.cards)
        self.assertEqual((c["lid"], c["title"], c["question"], c["options"], c["notes"]), (LID, "Claude の質問（色）", "好きな色は？", ["赤", "青"], ["赤を選ぶ", "青を選ぶ"]))
        self.assertIsNone(self.hp.pending(S1), "許可のカードには出さない")
        now = time.monotonic()
        self.assertTrue(self.hp.hold_note(S1, now + 100, now - 600, now + 600), "問いの札を出している間は「アプリで答えて」を出さない")
        self.assertEqual(self.asks.answer(c["id"], 1, "青"), "ok")
        d = h.result()[1]["hookSpecificOutput"]["decision"]
        self.assertEqual(d["behavior"], "allow")
        self.assertEqual(d["updatedInput"]["answers"], {"好きな色は？": "青"}, "12/13 本物の claude で通った形")
        self.assertEqual(d["updatedInput"]["questions"], ASK_Q["tool_input"]["questions"])
        self.assertEqual(self.asks.cards(), [])

    def test_ask_other_text(self):
        h = H.HookRun(self.port, self.kid, self.key, ASK_Q)
        c, = H.wait_for(self.asks.cards)
        self.assertEqual(self.asks.answer(c["id"], None, "緑"), "ok", "「その他」の自分の言葉")
        self.assertEqual(h.result()[1]["hookSpecificOutput"]["decision"]["updatedInput"]["answers"], {"好きな色は？": "緑"})

    def test_ask_timeout_drops_card(self):
        self.hp.wait_s = 0.4
        h = H.HookRun(self.port, self.kid, self.key, ASK_Q)
        H.wait_for(self.asks.cards)
        self.assertEqual(h.result(), (0, None), "答えが無ければ Claude の画面のまま")
        self.assertEqual(self.asks.cards(), [], "札も消える")

    def test_ask_without_options_is_skipped(self):
        q = dict(ASK_Q, tool_input={"questions": [{"question": "名前は？", "header": "名", "options": []}]})
        self.assertEqual(H.HookRun(self.port, self.kid, self.key, q).result(), (0, None))
        self.assertEqual(self.hp.last[S1][1], "skip")

    def test_plan_from_transcript(self):
        p = os.path.join(self.d.name, "proj", S1 + ".jsonl")
        os.makedirs(os.path.dirname(p))
        with open(p, "w", encoding="utf-8") as f:
            f.write(json.dumps({"type": "assistant", "message": {"role": "assistant", "content": [
                {"type": "tool_use", "id": "toolu_p", "name": "ExitPlanMode", "input": {"plan": "1. a.txt を作る\n2. 試験を回す"}}]}}) + "\n")
        h = H.HookRun(self.port, self.kid, self.key, dict(PLAN_Q, transcript_path=p))
        rid, text, kinds = H.wait_for(lambda: self.hp.pending(S1))
        self.assertEqual(text, "ExitPlanMode\t1. a.txt を作る\n2. 試験を回す", "フックの入力は空＝記録の plan を出す")
        self.assertEqual(kinds, ["allow_once", "reject_once", "note"])
        self.assertEqual(self.hp.answer(S1, rid, "allow_once"), "ok")
        self.assertEqual(h.result()[1]["hookSpecificOutput"]["decision"], {"behavior": "allow", "updatedInput": {}},
                         "承認は updatedInput が要る（無いと画面の確認が閉じない）")

    def test_plan_keep_planning(self):
        h = H.HookRun(self.port, self.kid, self.key, PLAN_Q)
        rid, text, _ = H.wait_for(lambda: self.hp.pending(S1))
        self.assertIn("計画の文を読めませんでした", text)
        self.assertEqual(self.hp.answer(S1, rid, "allow_once", strict=True), "stop")
        self.assertEqual(self.hp.answer(S1, rid, "reject_once", "手順に試験を足して"), "ok")
        self.assertEqual(h.result()[1]["hookSpecificOutput"]["decision"], {"behavior": "deny", "message": "手順に試験を足して", "interrupt": False})


class DecisionTest(unittest.TestCase):
    """main の許す欄の一覧（hookperm_decision）: updatedInput は選ぶ形の問いの答えと計画の承認だけ・中身は元の入力のまま。"""

    def test_only_two_tools_and_untouched_input(self):
        inp = ASK_Q["tool_input"]
        ok = dict(inp, answers={"好きな色は？": "青"})
        self.assertEqual(pr.hookperm_decision({"behavior": "allow", "updatedInput": ok}, tool="AskUserQuestion", inp=inp),
                         {"behavior": "allow", "updatedInput": ok})
        for bad in (dict(inp, answers={"別の問い": "青"}), dict(inp, answers={"好きな色は？": 3}), dict(inp, answers={}),
                    dict(inp, answers={"好きな色は？": "青"}, questions=[]), dict(inp, answers={"好きな色は？": "青"}, x=1),
                    dict(inp, answers={"好きな色は？": "あ" * (pr.CLI_ASK_OTHER_MAX + 1)})):
            self.assertEqual(pr.hookperm_decision({"behavior": "allow", "updatedInput": bad}, tool="AskUserQuestion", inp=inp), {"behavior": "allow"}, bad)
        self.assertEqual(pr.hookperm_decision({"behavior": "allow", "updatedInput": {}}, tool="ExitPlanMode", inp={}), {"behavior": "allow", "updatedInput": {}})
        self.assertEqual(pr.hookperm_decision({"behavior": "allow", "updatedInput": {"plan": "別"}}, tool="ExitPlanMode", inp={}), {"behavior": "allow"},
                         "計画の書き換えは通さない")
        self.assertEqual(pr.hookperm_decision({"behavior": "allow", "updatedInput": {"command": "rm"}}, tool="Bash", inp={"command": "ls"}),
                         {"behavior": "allow"}, "ほかの道具の入力の書き換えは今まで通り捨てる")
        self.assertEqual(pr.hookperm_decision({"behavior": "allow", "updatedInput": ok}), {"behavior": "allow"}, "道具が分からなければ捨てる")


class ServerAskTest(unittest.TestCase):
    """サーバーの道: say を問いのカードへ・会話のカードと結ぶ（rmeta・sessions の返事の番号）・choices-capture の同じ問いのカードは出さない。"""

    def ns(self, strict=False):
        return types.SimpleNamespace(conv_say=True, cliasks=pr.CliAsks(), _strict_now=lambda: strict)

    def test_say_goes_to_ask(self):
        ns = self.ns()
        got = []
        base = ns.cliasks.add(LID, "t", [{"question": "q", "options": ["a", "b"]}], lambda a: got.append(a) or "ok")
        self.assertEqual(pr.Server._say(ns, base, 1, "b"), "ok")
        self.assertEqual(got, [[(1, "b")]])
        self.assertEqual(pr.Server._say(ns, base, 1, "b"), "gone")
        ns2 = self.ns(strict=True)
        b2 = ns2.cliasks.add(LID, "t", [{"question": "q", "options": ["a"]}], lambda a: "ok")
        self.assertEqual(pr.Server._say(ns2, b2, 0, "a"), "stop", "止めるスイッチの間は答えない")

    def test_card_lid_and_sessions(self):
        a = pr.CliAsks()
        base = a.add(LID, "t", [{"question": "q", "options": ["a"]}], lambda x: "ok")
        card, = a.cards()
        self.assertEqual(pr.Server._card_lid(types.SimpleNamespace(cards=None), card), LID)
        cards = [{"lid": LID, "title": "裏の会話", "cli": [S1], "starred": False, "last": 1, "cliall": True, "ro": True, "say": False, "run": True}]
        line = pr.sessions_line(cards, [card], now_ms=10 ** 13, v2=11, bmark=True)
        self.assertEqual(line.split(" ")[1].split(",")[4], str(base), "裏の会話の札にも問いの札の番号（電話の質問のカード）")

    def test_hook_capture_card_hidden(self):
        hp = types.SimpleNamespace(hooked=lambda sid: sid == S1)
        cap = {"id": 5, "session_id": S1, "kind": "ask", "options": ["赤"], "at": 1, "title": "t", "question": "q", "notes": [], "body": "",
               "summary": "", "mark": "", "wait": False}
        other = dict(cap, id=6, session_id=C.S2)
        ns = types.SimpleNamespace(replies=types.SimpleNamespace(poll=lambda: [cap, other]), _step=lambda r: r, hookperm=hp, lock=threading.Lock(),
                                   sent_ok=set(), done=None, cliasks=pr.CliAsks())
        ns._hooked_ask = lambda r: pr.Server._hooked_ask(ns, r)
        self.assertEqual([r["id"] for r in pr.Server._shown_replies(ns)], [6], "フックを付けた会話の choices-capture の問いの札は出さない")

    def _dup_ns(self, hooked):
        """choices-capture が書く 2 つの控え（choices.json・replies.json）と、許可のフックの結び（hooked）。"""
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        card = {"id": 5, "session_id": S1, "title": "裏の会話", "kind": "ask", "question": "星とピンは？", "options": ["一本化", "別々"], "at": 10 ** 12}
        with open(os.path.join(d.name, "choices.json"), "w", encoding="utf-8") as f:
            json.dump(card, f)
        with open(os.path.join(d.name, "replies.json"), "w", encoding="utf-8") as f:
            json.dump({"v": 1, "items": [card]}, f)
        ns = types.SimpleNamespace(replies=pr.Replies(os.path.join(d.name, "replies.json"), every=0), choices=pr.Choices(os.path.join(d.name, "choices.json"), every=0),
                                   hookperm=types.SimpleNamespace(hooked=lambda sid: hooked and sid == S1), lock=threading.Lock(), ask_steps={}, sent_ok=set(), done=None,
                                   cliasks=pr.CliAsks(), now_ms=lambda: 10 ** 12 + 5, _opt=lambda k: "uia", _unlong=lambda r: r, sent=[])
        ns._hooked_ask = lambda r: pr.Server._hooked_ask(ns, r)
        ns._step = lambda r: pr.Server._step(ns, r)
        ns._send = lambda conn, line: ns.sent.append(line)
        return ns

    def test_choices_line_is_none_for_a_hooked_session(self):
        """許可のフックを付けた会話の問いは CliAsks のカードで出す＝choices の行（PC 版が会話の名前で結んで 2 枚目に出す古い形）は none。"""
        ns = self._dup_ns(hooked=True)
        pr.Server._tell_choices(ns, "c", b"k", "n", None)
        self.assertEqual([x.split(" ")[:3] for x in ns.sent], [["choices", "5", "none"]])
        self.assertEqual(pr.Server._shown_replies(ns), [], "replies の札も出さない（CliAsks の札が無い間は 0 枚）")
        self.assertIsNone(pr.Server._find(ns, 5), "古い画面が押しても Claude の窓へ打たない（gone）")

    def test_choices_line_is_kept_when_not_hooked_or_wrap_up(self):
        ns = self._dup_ns(hooked=False)
        pr.Server._tell_choices(ns, "c", b"k", "n", None)
        self.assertEqual(ns.sent[0].split(" ")[:3], ["choices", "5", "ask"], "フックを付けていない会話は今まで通り（Claude のアプリの窓へ打つ道）")
        self.assertEqual([r["id"] for r in pr.Server._shown_replies(ns)], [5])
        self.assertEqual(pr.Server._find(ns, 5)["id"], 5)
        ns = self._dup_ns(hooked=True)
        self.assertFalse(pr.Server._hooked_ask(ns, dict(ns.choices.read(), kind="wrap_up")), "判断の箱（wrap_up）は CliAsks の札が無い＝隠さない")
        self.assertFalse(pr.Server._hooked_ask(ns, None))
        self.assertFalse(pr.Server._hooked_ask(types.SimpleNamespace(hookperm=None), {"kind": "ask", "session_id": S1}))


ASK2_Q = dict(H.WRITE_Q, tool_name="AskUserQuestion", permission_suggestions=None,
              tool_input={"questions": [
                  {"question": "様式は？", "header": "様式", "multiSelect": False, "options": [{"label": "A", "description": "今の様式"}, {"label": "B", "description": "作り直す"}]},
                  {"question": "出力は？", "header": "出力", "multiSelect": False, "options": [{"label": "PDF", "description": ""}, {"label": "Excel", "description": ""}]},
                  {"question": "付ける物は？", "header": "資料", "multiSelect": True, "options": [{"label": "地図", "description": ""}, {"label": "写真", "description": ""}]}]})


class AskStepsOtherTest(unittest.TestCase):
    """問いが 2 つ以上の束を 1 問ずつ進める間のカード（番号・何問目・自分の言葉の印）。"""

    def setUp(self):
        self.d = tempfile.TemporaryDirectory()
        self.asks = pr.CliAsks()
        self.hp = pr.HookPerms(state=lambda sid: (None, None), hurry=lambda: None, root=self.d.name, wait_s=5, tick=0.05, asks=self.asks)
        self.port = self.hp.start()
        self.kid, self.key = self.hp.new_key()

    def tearDown(self):
        self.hp.sock.close()
        self.d.cleanup()

    def test_three_questions_advance_one_by_one_and_the_last_answer_returns_all(self):
        h = H.HookRun(self.port, self.kid, self.key, ASK2_Q)
        c, = H.wait_for(self.asks.cards)
        base = c["id"]
        self.assertEqual((c["show_q"], c["options"], c["other"]), ("（1/3）様式は？", ["A", "B"], True), "1 問目から自分の言葉の欄を出せる")
        self.assertEqual(pr.rother_line(c), "rother %d" % base)
        self.assertEqual(self.asks.answer(base, 0, "A"), "ok")
        c, = self.asks.cards()   # 1 問答えたら、同じ会話の次の問いのカード（番号が 1 大きい）に替わる＝消えない
        self.assertEqual((c["id"], c["show_q"], c["options"], c["lid"], c["other"]), (base + 1, "（2/3）出力は？", ["PDF", "Excel"], LID, True))
        self.assertTrue(self.asks.has_lid(LID))
        self.assertEqual(pr.rother_line(c), "rother %d" % (base + 1))
        self.assertEqual(self.asks.answer(base + 1, None, "  Word で "), "ok", "2 問目は自分の言葉")
        c, = self.asks.cards()
        self.assertEqual((c["id"], c["show_q"]), (base + 2, "（3/3）" + pr.CLI_ASK_MULTI + "付ける物は？"), "複数選びの問いには案内が付く")
        self.assertEqual(self.asks.answer(base + 2, None, "地図, 写真"), "ok", "複数選びは自分の言葉の欄に「A, B」")
        d = h.result()[1]["hookSpecificOutput"]["decision"]
        self.assertEqual(d["behavior"], "allow")
        self.assertEqual(d["updatedInput"]["answers"], {"様式は？": "A", "出力は？": "Word で", "付ける物は？": "地図, 写真"}, "全部の問いの答えが 1 回で Claude へ")
        self.assertEqual(self.asks.cards(), [])

    def test_other_is_per_question_and_the_rother_line_follows_it(self):
        a = pr.CliAsks()
        base = a.add(LID, "t", [{"question": "一", "options": ["a", "b"]}, {"question": "二", "options": ["c"], "other": True}], lambda x: "ok")
        c, = a.cards()
        self.assertFalse(c["other"])
        self.assertIsNone(pr.rother_line(c), "自分の言葉を受けない問いには印を付けない（欄を出さない）")
        a.answer(base, 0, "a")
        c, = a.cards()
        self.assertEqual(pr.rother_line(c), "rother %d" % (base + 1))
        self.assertIsNone(pr.rother_line(dict(c, options=[])), "釦の無い札には付けない")

    def test_codex_and_agy_other_flags(self):
        ag = FakeAg()
        s = live(pr.LiveCodex, ag, nid=10, calls={}, thread="th", turn="tu", waiting=[], changes={})
        opts = [{"label": "進める", "description": ""}, {"label": "やめる", "description": ""}]
        p = {"threadId": "th", "turnId": "tu", "itemId": "i", "isBlocking": True, "questions": [
            {"id": "a", "header": "", "question": "一つ目", "isOther": True, "options": opts}, {"id": "b", "header": "", "question": "二つ目", "isOther": False, "options": opts}]}
        s.on({"jsonrpc": "2.0", "id": 7, "method": "item/tool/requestUserInput", "params": p})
        c, = ag.asks.cards()
        self.assertTrue(c["other"])
        ag.asks.answer(c["id"], None, "べつの答え")
        c, = ag.asks.cards()
        self.assertFalse(c["other"], "isOther でない問いには自分の言葉の欄を出さない")
        ag.asks.answer(c["id"], 1, "やめる")
        self.assertEqual(s.out[-1]["result"]["answers"], {"a": {"answers": ["べつの答え"]}, "b": {"answers": ["やめる"]}})
        s2 = live(pr.LiveAgy, FakeAg(), nid=10, calls={}, session="agy-s", waiting=[], tools={}, msg="", msg_id=None)
        s2.on({"jsonrpc": "2.0", "id": "1", "method": "elicitation/create", "params": AGY_ELICIT})
        self.assertTrue(s2.ag.asks.cards()[0]["other"], "agy の q1_other がある問いは自分の言葉の欄を出す")

    def test_tell_replies_sends_rother_then_rmeta_then_reply(self):
        a = pr.CliAsks()
        base = a.add(LID, "t", [{"question": "一", "options": ["a", "b"], "other": True}, {"question": "二", "options": ["c"]}], lambda x: "ok")
        sent = []
        ns = types.SimpleNamespace(replies=object(), _shown_replies=lambda: a.cards(), now_ms=lambda: 1000, _opt=lambda k: "uia", _note_held=lambda *x: None,
                                   _unlong=lambda r: r, _card_lid=lambda r: r["lid"], _note_card=lambda *x: None, _send=lambda conn, line: sent.append(line))
        got = pr.Server._tell_replies(ns, None, b"k", "n", None, "wifi")
        heads = [x.split(" ")[0] for x in sent]
        self.assertEqual(heads, ["rother", "rmeta", "reply", "replies"], "rother → rmeta → reply の順（電話は次に来た同じ番号の札に付ける）")
        self.assertTrue(sent[0].startswith("rother %d " % base))
        sent.clear()
        pr.Server._tell_replies(ns, None, b"k", "n", got, "wifi")
        self.assertEqual(sent, [], "変わらなければ送り直さない")
        a.answer(base, 1, "b")   # 2 問目（自分の言葉を受けない）へ＝印の無いカード・番号が 1 大きい
        pr.Server._tell_replies(ns, None, b"k", "n", got, "wifi")
        self.assertEqual([x.split(" ")[0] for x in sent], ["rmeta", "reply", "replies"], "自分の言葉を受けない問いには rother を付けない")
        self.assertEqual(sent[0].split(" ")[1], str(base + 1))


class FakeAg:
    def __init__(self, asks=True):
        self.lock = threading.Lock()
        self.asks = pr.CliAsks() if asks else None
        self.mono = time.monotonic
        self.lines = []
        self.threads = {}
        self.nperm = 0

    def _append(self, tid, line):
        self.lines.append(json.loads(line))


def live(cls, ag, **kw):
    s = object.__new__(cls)
    s.ag, s.tid, s.cwd, s.resume = ag, C.S2, "C:/w", None
    s.model = s.effort = "-"
    s.perm = "ask"
    s.lock = threading.Lock()
    s.busy, s.alive, s.failed, s.closing, s.stopping = True, True, False, False, False
    s.note, s.draft, s.carry = "", "", ""
    s.perms = collections.OrderedDict()
    s.used = s.moved = time.monotonic()
    s.out = []
    s._write = lambda o: s.out.append(o) or True
    s.said = []
    s.say = lambda t: s.said.append(t) or True
    s.__dict__.update(kw)
    return s


class LiveCodexAskTest(unittest.TestCase):
    def setUp(self):
        self.ag = FakeAg()
        self.s = live(pr.LiveCodex, self.ag, nid=10, calls={}, thread="th", turn="tu", waiting=[], changes={})

    def test_request_user_input(self):
        p = {"threadId": "th", "turnId": "tu", "itemId": "i", "isBlocking": True, "questions": [
            {"id": "q_a", "header": "確かめ", "question": "進めますか？", "isOther": True,
             "options": [{"label": "進める", "description": "今の案で"}, {"label": "やめる", "description": ""}]}]}
        self.s.on({"jsonrpc": "2.0", "id": 7, "method": "item/tool/requestUserInput", "params": p})
        c, = self.ag.asks.cards()
        self.assertEqual((c["question"], c["options"], c["lid"]), ("確かめ: 進めますか？", ["進める", "やめる"], "local_" + C.S2))
        self.assertTrue(self.s.asking())
        self.assertEqual(self.ag.asks.answer(c["id"], 0, "進める"), "ok")
        self.assertEqual(self.s.out[-1], {"jsonrpc": "2.0", "id": 7, "result": {"answers": {"q_a": {"answers": ["進める"]}}}})
        self.assertFalse(self.s.asking())

    def test_secret_or_free_text_is_refused(self):
        for q in ({"id": "x", "header": "", "question": "合言葉", "isSecret": True, "options": [{"label": "a", "description": ""}]},
                  {"id": "x", "header": "", "question": "名前は？", "options": None}):
            self.s.out.clear()
            self.s.on({"jsonrpc": "2.0", "id": 8, "method": "item/tool/requestUserInput", "params": {"threadId": "th", "questions": [q]}})
            self.assertEqual(self.s.out[-1]["error"]["code"], -32601)
        self.assertEqual(self.ag.asks.cards(), [])

    def test_turn_end_and_resolved_drop_card(self):
        p = {"threadId": "th", "questions": [{"id": "q", "header": "", "question": "q?", "options": [{"label": "a", "description": ""}]}]}
        self.s.on({"jsonrpc": "2.0", "id": 9, "method": "item/tool/requestUserInput", "params": p})
        self.s.on({"jsonrpc": "2.0", "method": "serverRequest/resolved", "params": {"threadId": "th", "requestId": 9}})
        self.assertEqual(self.ag.asks.cards(), [])
        self.s.on({"jsonrpc": "2.0", "id": 10, "method": "item/tool/requestUserInput", "params": p})
        self.s.on({"jsonrpc": "2.0", "method": "turn/completed", "params": {"turn": {"id": "tu", "status": "completed"}}})
        self.assertEqual(self.ag.asks.cards(), [])

    def test_steer_and_fallback(self):
        self.assertEqual(self.s.during("ついでにこれも"), "ok")
        req = self.s.out[-1]
        self.assertEqual((req["method"], req["params"]), ("turn/steer", {"threadId": "th", "expectedTurnId": "tu",
                                                                          "input": [{"type": "text", "text": "ついでにこれも", "text_elements": []}]}))
        self.s.on({"jsonrpc": "2.0", "id": req["id"], "result": {"turnId": "tu"}})
        self.assertEqual(self.ag.lines[-1]["message"]["content"], "ついでにこれも", "通ったら板に書く")
        self.assertEqual(self.s.during("二つ目"), "ok")
        req = self.s.out[-1]
        self.s.on({"jsonrpc": "2.0", "id": req["id"], "error": {"code": -32600, "message": "no active turn"}})
        self.assertEqual(list(self.s.queued), ["二つ目"], "断られたら番の終わりまで預かる")
        self.s.on({"jsonrpc": "2.0", "method": "turn/completed", "params": {"turn": {"id": "tu", "status": "completed"}}})
        self.assertEqual(self.s.said, ["二つ目"], "番の終わりに送る")

    def test_no_turn_yet_queues(self):
        self.s.turn = None
        self.assertEqual(self.s.during("あとで"), "later")
        self.assertEqual(self.s.during("/skill x"), "later")

    def test_file_change_shows_diff(self):
        self.s.on({"jsonrpc": "2.0", "method": "item/completed", "params": {"item": {"type": "fileChange", "id": "f", "changes": [
            {"path": "C:/w/a.py", "kind": {"type": "update"}, "diff": "@@ -1 +1 @@\n-a\n+b\n"}]}}})
        blocks, _ = pr.conv_blocks(self.ag.lines[-1])
        self.assertEqual(blocks[0][2], "apply_patch\ta.py\n-a\n+b", "Claude の Edit と同じく説明の下に差分")


class LiveAgyAskTest(unittest.TestCase):
    def setUp(self):
        self.ag = FakeAg()
        self.s = live(pr.LiveAgy, self.ag, nid=10, calls={}, session="agy-s", waiting=[], tools={}, msg="", msg_id=None)

    def test_elicit_choice_and_other(self):
        self.s.on({"jsonrpc": "2.0", "id": "1", "method": "elicitation/create", "params": AGY_ELICIT})
        c, = self.ag.asks.cards()
        self.assertEqual((c["question"], c["options"]), ("好きな色は？", ["赤", "青"]))
        self.assertEqual(self.ag.asks.answer(c["id"], 1, "青"), "ok")
        self.assertEqual(self.s.out[-1], {"jsonrpc": "2.0", "id": "1", "result": {"action": "accept", "content": {"q1": "2"}}},
                         "12/13 本物の agy で通った形")
        self.s.on({"jsonrpc": "2.0", "id": "2", "method": "elicitation/create", "params": AGY_ELICIT})
        c, = self.ag.asks.cards()
        self.assertEqual(self.ag.asks.answer(c["id"], None, "緑"), "ok")
        self.assertEqual(self.s.out[-1]["result"]["content"], {"q1_other": "緑"})

    def test_stop_cancels(self):
        self.s.on({"jsonrpc": "2.0", "id": "3", "method": "elicitation/create", "params": AGY_ELICIT})
        self.assertTrue(self.s.stop())
        self.assertIn({"jsonrpc": "2.0", "id": "3", "result": {"action": "cancel"}}, self.s.out)
        self.assertEqual(self.ag.asks.cards(), [])

    def test_unsupported_form_and_no_asks(self):
        bad = dict(AGY_ELICIT, requestedSchema={"properties": {"name": {"type": "string", "title": "名前"}}})
        self.s.on({"jsonrpc": "2.0", "id": "4", "method": "elicitation/create", "params": bad})
        self.assertEqual(self.s.out[-1]["error"]["code"], -32601, "字だけの欄は札に描けない＝agy は文で聞き直す")
        s2 = live(pr.LiveAgy, FakeAg(asks=False), nid=10, calls={}, session="agy-s", waiting=[], tools={}, msg="", msg_id=None)
        s2.on({"jsonrpc": "2.0", "id": "5", "method": "elicitation/create", "params": AGY_ELICIT})
        self.assertEqual(s2.out[-1]["error"]["code"], -32601)

    def test_hello_says_elicitation_only_with_asks(self):
        for asks, want in ((True, {"form": {}}), (False, None)):
            s = live(pr.LiveAgy, FakeAg(asks=asks))
            s.perm = "ask"
            s.hello()
            self.assertEqual(s.out[-1]["params"]["clientCapabilities"].get("elicitation"), want)

    def test_queue_while_busy(self):
        self.assertEqual(self.s.during("次はこれ"), "later")
        self.s.done("")
        self.assertEqual(self.s.said, ["次はこれ"])
        self.s.busy = True
        self.s.during("止める前")
        self.s.stopping = True
        self.s.done("")
        self.assertEqual(self.s.said, ["次はこれ"], "止めた番の後は送らない")
        self.assertIn("預かった文", self.s.note)


class LiveSendTest(unittest.TestCase):
    def test_busy_live_send(self):
        with tempfile.TemporaryDirectory() as d:
            ag = pr.Agents(root=os.path.join(d, "agents"), which=lambda k: "C:/bin/" + k, conv_root=d)
            ag.threads["t1"] = {"kind": "gcli", "cwd": d, "title": "x", "created": 1, "last": 1, "resume": None, "error": ""}
            s = live(pr.LiveAgy, ag, nid=10, calls={}, session="s", waiting=[], tools={}, msg="", msg_id=None)
            ag.live["t1"] = s
            self.assertEqual(ag.live_send("t1", "考え中に"), "later")
            self.assertEqual(list(s.queued), ["考え中に"])
            ag.queue_ok = False
            self.assertEqual(ag.live_send("t1", "もう一つ"), "busy", "切ると今まで通り")
            ag.queue_ok = True
            s.asked = {1: {}}
            self.assertEqual(ag.live_send("t1", "問いの間"), "busy", "問いの答え待ちはカードで答える")


if __name__ == "__main__":
    unittest.main()
