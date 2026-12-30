# -*- coding: utf-8 -*-
"""入力欄の上の候補が出ない訳。サーバーが会話ごとに「訳の語」を 1 か所（Receiver._sug_why）で決め、
「sugv 2」を言った端末へ「cli sgw <local_id> <通し> <訳の語>」（無ければ「-」）を、見ている会話だけ・変わった時だけ送る。本文は持たない（語だけ）。
画面の文は端末が語から作る（サーバーは文を送らない）。"""
import os
import unittest
from unittest import mock

import pc_remote as pr
import test_pc_remote as T
import test_pc_remote_sug3 as S3
from test_pc_remote import setUpModule, tearDownModule   # noqa: F401 — 昇格していない前提で回す（以前の固定）

TID, LID, TID2 = S3.TID, S3.LID, S3.TID2
REPLY = S3.REPLY


class PureTest(unittest.TestCase):
    def test_words_are_unique_and_the_line_has_the_promised_shape(self):
        self.assertEqual(len(set(pr.SUG_WHY_WORDS)), len(pr.SUG_WHY_WORDS))
        for w in pr.SUG_WHY_WORDS:
            self.assertRegex(w, r"^[a-z]{2,8}$", "端末が読む行の語（小文字だけ・短く）")
            self.assertEqual(pr.sgw_line("local_x", 12, w), "cli sgw local_x 12 " + w)
        self.assertEqual(pr.sgw_line("local_x", 12), "cli sgw local_x 12 -")
        self.assertEqual(pr.sgw_line("local_x", 12, ""), "cli sgw local_x 12 -")
        self.assertEqual(pr.sgw_line("local_x", 12, "nonsense"), "cli sgw local_x 12 -", "知らない語は送らない")

    def test_failure_reasons_become_screen_words(self):
        f = pr.sug_why_word
        for w in ("nocli", "login", "old", "shell"):
            self.assertEqual(f(w), w)
        for w in ("unsafe-mcp", "unsafe-auto", "unsafe"):
            self.assertEqual(f(w), "unsafe", w)
        for w in ("tool", "mode", "nomode"):
            self.assertEqual(f(w), "paused", w)
        for w in ("exit", "timeout", "refused", "nosession", "closed", "OSError", "", None, 5):
            self.assertEqual(f(w), "retry", repr(w))
        for w in (f(x) for x in ("nocli", "unsafe-x", "tool", "exit")):
            self.assertIn(w, pr.SUG_WHY_WORDS)

    def test_sugv_two_means_visible_and_can_read_the_reason_lines(self):
        self.assertEqual(pr.check_args("sugv", ["2"]), (True, True))
        self.assertEqual(pr.check_args("sugv", ["1"]), (True,))
        self.assertEqual(pr.check_args("sugv", ["0"]), (False,))

    def test_caps_say_sugw_right_after_sug_only_while_sug_is_said(self):
        # サーバーの caps の語は試験 SugServerTest（test_pc_remote_sug）が読む＝ここは語の並びの約束だけ（sug の直後・sugw）
        with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "pc_remote.py"), encoding="utf-8") as f:
            src = f.read()
        self.assertIn('(" sug sugw" if self._sug_on() else "")', src)


class AgentsWhyTest(S3.Base):
    """Agents.sug_why_gen（段③の相手）・sug_why_own（段②の相手）。"""

    def test_gen_nothing_to_say_for_a_kind_that_can_be_asked(self):
        for kind in ("ccli", "xcli", "qwencli"):
            self.assertEqual(self.ag.sug_why_gen(TID, kind), "", kind)
        self.assertEqual(self.ag.sug_why_gen(TID, "local"), "", "知らない種類は訳も言わない")

    def test_gen_kinds_out_of_scope_and_without_a_plan_mode(self):
        self.assertEqual(self.ag.sug_why_gen(TID, "opencli"), "out", "OpenCode は聞かずに道具を動かす型がある")
        for kind in ("curcli", "goosecli", "kimicli"):
            self.assertEqual(self.ag.sug_why_gen(TID, kind), "noplan", "道具を止める型 plan が確かめられない種類 " + kind)

    def test_gen_antigravity_needs_the_permission(self):
        self.assertEqual(self.ag.sug_why_gen(TID, "gcli"), "agy", "印も config も無い")
        self.allow_agy()
        self.assertEqual(self.ag.sug_why_gen(TID, "gcli"), "")
        self.cfg["sug_ai_agy"] = "off"
        self.ag.sug_agy_cache = None
        self.assertEqual(self.ag.sug_why_gen(TID, "gcli"), "agy")
        with open(self.ag.sug_agy_marker, "w", encoding="utf-8"):
            pass
        self.ag.sug_agy_cache = None
        self.assertEqual(self.ag.sug_why_gen(TID, "gcli"), "", "印があれば")

    def test_gen_a_real_failure_names_its_reason_until_the_retry_time(self):
        self.watch()
        self.ag.which = lambda k: None
        self.assertTrue(self.ag.sug_ai_ask(TID, "ccli", (1, 7), REPLY))
        self.assertTrue(self.wait_idle())
        self.assertEqual(self.ag.sug_why_gen(TID, "ccli"), "nocli")
        self.assertEqual(self.ag.sug_why_gen(TID2, "ccli"), "", "ほかの会話には出ない（その会話の失敗の覚え）")
        self.clock[0] += pr.SUG3_RETRY_S + 1
        self.assertEqual(self.ag.sug_why_gen(TID, "ccli"), "", "しばらくたてば次の返事でもう一度聞く＝訳は消える（枠の訳にしない）")

    def test_gen_the_last_word_is_kept_while_it_asks_again_after_the_retry_time(self):
        """失敗の再試行（時間がたって聞き直す）の間は直前の語を保ち、聞き直しが成功してから消す。"""
        self.watch()
        self.fake.env["FAKE_SUG3_CODE"] = "1"
        self.assertTrue(self.ag.sug_ai_ask(TID, "ccli", (1, 1), REPLY))
        self.assertTrue(self.wait_idle())
        self.assertEqual(self.ag.sug_why_gen(TID, "ccli", (1, 1)), "retry")
        self.clock[0] += pr.SUG3_RETRY_S + 1
        self.assertEqual(self.ag.sug_why_gen(TID, "ccli", (1, 2)), "", "聞き直す前（時間が過ぎた）")
        self.fake.env["FAKE_SUG3_CODE"] = "0"
        self.fake.env["FAKE_SUG3_SLEEP"] = "1.5"
        self.assertTrue(self.ag.sug_ai_ask(TID, "ccli", (1, 2), REPLY))
        self.assertEqual(self.ag.sug_why_gen(TID, "ccli", (1, 2)), "retry", "聞き直している間は直前の語を保つ")
        self.assertTrue(self.wait_idle())
        self.assertEqual(self.wait_put(turn=(1, 2)), "続けて進めて")
        self.assertEqual(self.ag.sug_why_gen(TID, "ccli", (1, 2)), "", "成功したら消える")
        self.assertNotIn(("g3", TID), self.ag.sug3_why)

    def test_gen_a_second_failure_while_asking_again_updates_the_word(self):
        self.watch()
        self.ag.which = lambda k: None
        self.assertTrue(self.ag.sug_ai_ask(TID, "ccli", (1, 1), REPLY))
        self.assertTrue(self.wait_idle())
        self.assertEqual(self.ag.sug_why_gen(TID, "ccli", (1, 1)), "nocli")
        self.clock[0] += pr.SUG3_RETRY_S + 1
        self.ag.which = lambda k: "C:/bin/" + k
        self.fake.env["FAKE_SUG3_CODE"] = "1"
        self.assertTrue(self.ag.sug_ai_ask(TID, "ccli", (1, 2), REPLY))
        self.assertTrue(self.wait_idle())
        self.assertEqual(self.ag.sug_why_gen(TID, "ccli", (1, 2)), "retry", "また失敗したら新しい訳に替わる")

    def test_gen_each_stop_reason_is_kept(self):
        for why, word in (("login", "login"), ("old", "old"), ("shell", "shell"), ("unsafe-mcp", "unsafe"), ("timeout", "retry"), ("exit", "retry")):
            key = ("g3", "t-" + why)
            with self.ag.sug_lock:
                self.ag.sug3_dead[key] = self.clock[0]
                self.ag.sug3_why[key] = pr.sug_why_word(why)
            self.assertEqual(self.ag.sug_why_gen("t-" + why, "ccli"), word, why)

    def test_gen_a_real_exit_failure_is_a_temporary_failure(self):
        self.watch()
        self.fake.env["FAKE_SUG3_CODE"] = "1"
        self.assertTrue(self.ag.sug_ai_ask(TID, "ccli", (1, 7), REPLY))
        self.assertTrue(self.wait_idle())
        self.assertEqual(self.ag.sug_why_gen(TID, "ccli"), "retry")

    def test_gen_a_tool_use_pauses_the_whole_kind(self):
        self.watch(tids=(TID, TID2))
        self.assertTrue(self.ag.sug_ai_ask(TID, "qwencli", (1, 7), "ファイルを編集"))
        self.assertTrue(self.wait_idle())
        self.assertEqual(self.ag.sug_why_gen(TID, "qwencli"), "paused")
        self.assertEqual(self.ag.sug_why_gen(TID2, "qwencli"), "paused", "その種類はどの会話も止めている")
        self.assertEqual(self.ag.sug_why_gen(TID2, "ccli"), "", "ほかの種類は止めない")
        self.clock[0] += pr.SUG3_KIND_PAUSE_S + 1
        self.assertEqual(self.ag.sug_why_gen(TID2, "qwencli"), "")

    def test_gen_the_hourly_limit(self):
        self.ag.sug_gate.per_hour = 2
        self.watch()
        for i in range(2):
            self.assertTrue(self.ag.sug_ai_ask(TID, "ccli", (1, i), REPLY))
            self.assertTrue(self.wait_idle())
        self.assertEqual(self.ag.sug_why_gen(TID, "ccli", (1, 1)), "", "最後に聞いた番（この番は聞いた後）には上限と言わない")
        self.assertEqual(self.ag.sug_why_gen(TID, "ccli", (1, 0)), "quota", "まだ聞いていない（別の）番だけ")
        self.assertEqual(self.ag.sug_why_gen(TID, "ccli", (1, 2)), "quota", "まだ聞いていない次の番")
        self.assertEqual(self.ag.sug_why_gen(TID, "ccli"), "", "番が分からない（返事の文でない）時は言わない")
        self.clock[0] += pr.SUG_AI_WINDOW_S + 1
        self.assertEqual(self.ag.sug_why_gen(TID, "ccli", (1, 2)), "", "1 時間たてば空く")

    def test_gen_the_last_allowed_ask_does_not_say_the_limit_while_it_is_running_or_after(self):
        """20 回目（枠の最後）を聞いている最中・その番を聞いた後は「上限」を出さない。次のまだ聞いていない番からだけ。"""
        self.ag.sug_gate.per_hour = 1
        self.fake.env["FAKE_SUG3_SLEEP"] = "1.5"
        self.watch()
        self.assertTrue(self.ag.sug_ai_ask(TID, "ccli", (1, 5), REPLY))
        self.assertTrue(self.ag.sug_gate.in_flight(("g3", TID)))
        self.assertEqual(self.ag.sug_why_gen(TID, "ccli", (1, 5)), "", "聞いている最中")
        self.assertEqual(self.ag.sug_why_gen(TID, "ccli", (1, 6)), "", "聞いている最中は別の番でも言わない")
        self.assertTrue(self.wait_idle())
        self.assertEqual(self.ag.sug_why_gen(TID, "ccli", (1, 5)), "", "その番を聞いた後")
        self.assertEqual(self.ag.sug_why_gen(TID, "ccli", (1, 6)), "quota", "次のまだ聞いていない番")

    def test_gen_has_no_text_in_the_memory_or_the_log(self):
        self.watch()
        self.ag.which = lambda k: None
        self.ag.sug_ai_ask(TID, "ccli", (1, 7), REPLY)
        self.assertTrue(self.wait_idle())
        for v in self.ag.sug3_why.values():
            self.assertIn(v, pr.SUG_WHY_WORDS)
        self.assertNotIn(REPLY, self.logtext())

    def test_gen_failed_keys_are_bounded(self):
        for i in range(pr.SUG_AI_KEYS_MAX * 4 + 5):
            with self.ag.sug_lock:
                self.ag.sug3_dead[("g3", "t%d" % i)] = 1.0
        self.watch()
        self.fake.env["FAKE_SUG3_CODE"] = "1"
        for i in range(pr.SUG_AI_KEYS_MAX * 4 + 5):
            with self.ag.sug_lock:
                self.ag.sug3_why[("g3", "t%d" % i)] = "retry"
        self.assertTrue(self.ag.sug_ai_ask(TID, "ccli", (1, 7), REPLY))
        self.assertTrue(self.wait_idle())
        self.assertLessEqual(len(self.ag.sug3_why), pr.SUG_AI_KEYS_MAX * 4)

    # ---- 段②の相手（サーバーが起こした Claude・Codex）
    def live(self, cls, **kw):
        s = object.__new__(cls)   # 起こさない（属性だけ）
        s.tid = TID
        s.ag = self.ag
        for k, v in kw.items():
            setattr(s, k, v)
        with self.ag.lock:
            self.ag.live[TID] = s
        return s

    def test_own_nothing_when_there_is_no_live_process(self):
        self.assertEqual(self.ag.sug_why_own(TID), "")

    def test_own_claude_reasons_in_order(self):
        s = self.live(pr.LiveClaude, sug_on=False, turn_n=3)
        self.assertEqual(self.ag.sug_why_own(TID), "cver", "版が分からない・古い＝この処理は candidate の道を開いていない")
        s.sug_on = True
        self.assertEqual(self.ag.sug_why_own(TID), "")
        s.sug_miss = 3
        self.assertEqual(self.ag.sug_why_own(TID), "missed", "見ていない間に終わった番")
        s.turn_n = 4
        self.assertEqual(self.ag.sug_why_own(TID), "", "次の番からは出る")
        s.sug_miss = 4
        self.ag.sug_gate.per_hour = 1
        self.ag.sug_gate.begin(s.sug_key(), 1)
        self.ag.sug_gate.done(s.sug_key())
        self.assertEqual(self.ag.sug_why_own(TID), "quota", "枠が尽きた訳が先（まだ聞いていない番 4）")
        s.turn_n = 1
        self.assertEqual(self.ag.sug_why_own(TID), "", "最後に聞いた番（1）には上限と言わない")
        s.turn_n = 4
        self.ag.sug_gate.fail(s.sug_key())
        self.assertEqual(self.ag.sug_why_own(TID), "dead")
        self.ag.sug_nostop.add(TID)
        self.assertEqual(self.ag.sug_why_own(TID), "nostop", "止める頼みを断られた訳が一番先")
        self.ag.sug_nostop.discard(TID)

    def test_own_claude_nostop_wins_even_when_the_new_process_has_no_suggestion_path(self):
        self.live(pr.LiveClaude, sug_on=False, turn_n=1)
        self.ag.sug_nostop.add(TID)
        self.assertEqual(self.ag.sug_why_own(TID), "nostop")

    def test_own_codex_reasons(self):
        s = self.live(pr.LiveCodex, sug_on=True, turn_n=2)
        self.assertEqual(self.ag.sug_why_own(TID), "")
        s.sug_miss = 2
        self.assertEqual(self.ag.sug_why_own(TID), "", "Codex は見え始めに 1 回作れる＝見ていない間の番も後から作る")
        self.ag.sug_gate.fail(s.sug_key())
        self.assertEqual(self.ag.sug_why_own(TID), "dead")
        s2 = self.live(pr.LiveCodex, sug_on=False, turn_n=2)
        self.assertEqual(self.ag.sug_why_own(TID), "", "Codex は版で決まらない（sug_ai が切の時は上で off）")
        self.assertIsNotNone(s2)

    def test_claude_turn_end_marks_the_turn_it_could_not_make_a_suggestion_for(self):
        """LiveClaude._sug_turn_end: 止めていた（見ていない）間に終わった番を覚える・作らせている番・失敗・止めた・考え中は覚えない。"""
        s = self.live(pr.LiveClaude, sug_on=True, turn_n=5, sug_paused=True, busy=False, stopping=False)
        s._sug_turn_end(False)
        self.assertEqual(s.sug_miss, 5)
        s.sug_miss, s.sug_paused = None, False
        s._sug_turn_end(False)
        self.assertIsNone(s.sug_miss, "見ている間に終わった番は作らせている＝覚えない")
        s.sug_paused = True
        s._sug_turn_end(True)
        self.assertIsNone(s.sug_miss, "失敗した番は覚えない")
        s.busy = True
        s._sug_turn_end(False)
        self.assertIsNone(s.sug_miss, "次の番がもう始まっている")
        s.busy, s.sug_on = False, False
        s._sug_turn_end(False)
        self.assertIsNone(s.sug_miss, "候補の道が開いていない処理は cver の訳が先")


class ReceiverWhyTest(T.ConvServerBase):
    """Receiver._sug_why・_tell_sgw（_tell_sug の中）: 1 か所で決める・「sugv 2」の端末にだけ・変わった時だけ・redo で送り直す・番の始まりで消す。"""

    def setUp(self):
        super().setUp()
        self.log = []
        p = mock.patch.object(pr, "log", self.log.append)
        p.start()
        self.addCleanup(p.stop)
        self.proj3 = os.path.join(self.dir.name, "fake3")
        os.makedirs(self.proj3)
        self.fake = S3.Fake(self.proj3)
        self.ag = self.srv.agents = pr.Agents(root=os.path.join(self.dir.name, "agents"), which=lambda k: "C:/bin/" + k, runner=lambda *a, **k: None,
                                              conv_root=os.path.dirname(self.proj), popen=self.fake, login=lambda k: True,
                                              opts_ver=lambda kind, exe: "1.5.32")
        self.ag.gemini = os.path.join(self.dir.name, "gemini")
        self.ag.sug_agy_marker = os.path.join(self.dir.name, "no-such-marker")
        self.srv.sug_ai = self.ag.sug_ai = "all"
        self.asked = []
        self.ag.sug_ai_ask = lambda *a: self.asked.append(a) or True   # 起こす条件だけを見る（本物の起こし方は試験 sug3）

    APP = {"lid": LID, "src": "claude"}
    OWN = {"lid": LID, "agent": "ccli", "live": True}
    CV = {"sugv": True, "sugw": True}

    def w(self, **kw):
        w = pr.conv_state()
        w.update(dict(dict(lid=LID, gen=3, started=True, st="idle", scard=self.APP, sg_last=("a", 7, REPLY)), **kw))
        return w

    def tell(self, w, **cv):
        out = []
        self.srv._tell_sug(out.append, dict(self.CV, **cv), w)
        return out

    def why(self, card, mode=None):
        if mode:
            self.srv.sug_ai = self.ag.sug_ai = mode
        return self.srv._sug_why(card, TID)

    # ---- 決める 1 か所
    def test_settings_the_user_chose_are_never_a_reason(self):
        """config sug_ai の off・own は自分で選んだ設定＝訳にしない（画面に出さない）。"""
        for card in (self.APP, self.OWN, {"lid": LID, "src": "gemini"}):
            self.assertEqual(self.why(card, "off"), "", "off")
        self.assertEqual(self.why(self.APP, "own"), "", "own")
        self.assertEqual(self.why({"lid": LID, "src": "gemini"}), "", "own（Antigravity も）")
        self.assertEqual(self.why(self.OWN), "", "受け口が起こした Claude・Codex は own でも出す（ここでは作っている途中）")
        self.assertNotIn("off", pr.SUG_WHY_WORDS)
        self.assertNotIn("own", pr.SUG_WHY_WORDS)
        self.assertEqual(pr.sgw_line("local_x", 3, "off"), "cli sgw local_x 3 -", "語として送らない")
        self.assertEqual(pr.sgw_line("local_x", 3, "own"), "cli sgw local_x 3 -")

    def test_the_own_conversations_ask_their_live_process(self):
        s = object.__new__(pr.LiveClaude)
        s.tid, s.ag, s.sug_on, s.turn_n = TID, self.ag, False, 1
        self.ag.live[TID] = s
        self.assertEqual(self.why(self.OWN, "all"), "cver")
        self.assertEqual(self.why({"lid": LID, "agent": "xcli", "live": True}), "cver", "同じ会話の番号で Claude の処理を見ている（試験の都合）")

    def test_the_other_conversations_ask_the_kind(self):
        self.assertEqual(self.why(self.APP, "all"), "")
        self.assertEqual(self.why({"lid": LID, "src": "gemini"}), "agy")
        self.assertEqual(self.why({"lid": LID, "src": "opencli"}), "out")
        self.assertEqual(self.why({"lid": LID, "src": "curcli"}), "noplan")
        self.assertEqual(self.why({"lid": LID, "src": "other"}), "", "種類が決まらない札は訳も言わない")
        self.assertEqual(self.why(None), "")

    def test_only_one_word_and_always_a_known_one(self):
        for card in (self.APP, self.OWN, {"lid": LID, "src": "gemini"}, {"lid": LID, "src": "curcli"}, None):
            for mode in ("off", "own", "all"):
                got = self.why(card, mode)
                self.assertTrue(got == "" or got in pr.SUG_WHY_WORDS, (card, mode, got))

    # ---- 送り方
    def test_sends_the_reason_once_and_only_when_it_changes(self):
        w = self.w(scard={"lid": LID, "src": "gemini"})
        self.assertEqual(self.tell(w), ["cli sgw %s 7 agy" % LID])
        self.assertEqual(self.tell(w), [], "同じ物は重ねて送らない")
        self.assertEqual(self.tell(w), [])
        with open(self.ag.sug_agy_marker, "w", encoding="utf-8"):
            pass
        self.ag.sug_agy_cache = None
        self.assertEqual(self.tell(w), ["cli sgw %s 7 -" % LID], "訳が無くなれば消す")
        self.assertEqual(self.tell(w), [], "消した後は何も送らない")

    def test_a_terminal_that_does_not_say_sugv_two_gets_nothing(self):
        w = self.w(scard={"lid": LID, "src": "gemini"})
        self.assertEqual(self.tell(w, sugw=False), [], "sugv 1 までの端末")
        self.assertEqual(self.tell(w, sugv=False), [], "入力欄が見えていない端末")
        self.assertEqual(self.tell(w, sugw=False, sugv=False), [])
        self.assertNotIn("sgw_sent", {k for k, v in w.items() if v})

    def test_a_candidate_clears_the_reason_and_a_reason_never_sits_beside_a_candidate(self):
        w = self.w(scard={"lid": LID, "src": "gemini"})
        self.assertEqual(self.tell(w), ["cli sgw %s 7 agy" % LID])
        w["sg_last"] = ("a", 8, "進めますか？")   # 台本の選び肢が出る
        out = self.tell(w)
        self.assertEqual(sorted(out), sorted(["cli sug %s 8 pick %s,%s" % (LID, S3.b64("はい"), S3.b64("いいえ")), "cli sgw %s 7 -" % LID]))
        self.assertEqual(self.tell(w), [])

    def test_an_ai_candidate_wins_over_the_reason(self):
        w = self.w()
        self.srv.sug_ai = self.ag.sug_ai = "all"
        self.ag.sug_ai_put(TID, pr.sug3_hash(REPLY), "テストを回して")
        out = self.tell(w)
        self.assertEqual(out, ["cli sug %s 7 ai %s" % (LID, S3.b64("テストを回して"))], "候補が出ている間は訳を送らない")

    def test_busy_or_not_a_reply_text_means_no_reason(self):
        for kw in (dict(st="busy"), dict(started=False), dict(q=[("a", 1, "x")]), dict(sg_last=("u", 7, None)), dict(sg_last=None)):
            w = self.w(scard={"lid": LID, "src": "gemini"}, **kw)
            self.assertEqual(self.tell(w), [], str(kw))

    def test_a_busy_turn_clears_what_was_shown(self):
        w = self.w(scard={"lid": LID, "src": "gemini"})
        self.assertEqual(self.tell(w), ["cli sgw %s 7 agy" % LID])
        w["st"] = "busy"
        self.assertEqual(self.tell(w), ["cli sgw %s 7 -" % LID], "考え中に入ったら訳は消す（番が終わってからまた出る）")
        w["st"] = "idle"
        self.assertEqual(self.tell(w), ["cli sgw %s 7 agy" % LID])

    def test_redo_sends_the_same_reason_again_and_clears_a_stale_one(self):
        w = self.w(scard={"lid": LID, "src": "gemini"})
        self.tell(w)
        w["sg_redo"] = True
        self.assertEqual(self.tell(w), ["cli sgw %s 7 agy" % LID], "見る会話の言い直し・見え始めは送り直す")
        w["sg_redo"] = True
        with open(self.ag.sug_agy_marker, "w", encoding="utf-8"):
            pass
        self.ag.sug_agy_cache = None
        self.assertEqual(self.tell(w), ["cli sgw %s 7 -" % LID], "訳が無くなっていれば、前に送った物を消す")
        w["sg_redo"] = True
        self.assertEqual(self.tell(w), [], "送った物が無ければ消す行も送らない")

    def test_a_new_turn_clears_the_reason(self):
        w = self.w(scard={"lid": LID, "src": "gemini"})
        self.tell(w)
        out = []
        self.srv._sug_reset(out.append, w)
        self.assertEqual(out, ["cli sgw %s 7 -" % LID])
        out.clear()
        self.srv._sug_reset(out.append, w)
        self.assertEqual(out, [], "送った物が無ければ何も送らない")

    def test_off_and_own_modes_send_nothing(self):
        for mode in ("off", "own"):
            self.srv.sug_ai = self.ag.sug_ai = mode
            self.assertEqual(self.tell(self.w(scard=self.APP)), [], mode)
            self.assertEqual(self.tell(self.w(scard={"lid": LID, "src": "gemini"})), [], mode)

    def test_each_word_reaches_the_terminal(self):
        sent = []
        for mode, card, setup, word in (
                ("all", {"lid": LID, "src": "gemini"}, None, "agy"),
                ("all", {"lid": LID, "src": "opencli"}, None, "out"),
                ("all", {"lid": LID, "src": "curcli"}, None, "noplan")):
            self.srv.sug_ai = self.ag.sug_ai = mode
            w = self.w(scard=card)
            got = self.tell(w)
            sent.append(got)
            self.assertEqual(got, ["cli sgw %s 7 %s" % (LID, word)], word)

    def test_log_has_the_word_but_no_text(self):
        w = self.w(scard={"lid": LID, "src": "gemini"})
        self.tell(w)
        self.assertTrue([m for m in self.log if "出ない訳 agy" in m])
        self.assertFalse([m for m in self.log if REPLY in m])

    def test_a_failing_decision_does_not_stop_the_round(self):
        with mock.patch.object(self.srv, "_sug_why", side_effect=RuntimeError("x")):
            self.assertEqual(self.tell(self.w()), [])
        self.assertTrue([m for m in self.log if "出ない訳を決められません RuntimeError" in m])

    def test_cap_and_can_tables_do_not_move(self):
        """訳は cap・can の語を増やさない（can の sug は今までの条件のまま・cap の鍵も増えない）。"""
        self.assertEqual(pr.CAN_WORDS[-3:], ("sug", "proj", "arch"))   # proj・末尾に arch（sug は動かさない）
        self.assertNotIn("sgw", pr.CAN_WORDS)
        line = pr.cap_lines(self.ag)[0]
        self.assertIn(" sg=", line)
        self.assertNotIn("sgw", line)


class WireTest(T.ConvServerBase):
    """サーバーの往復: caps の sugw・sugv 2 を言った端末にだけ cli sgw が届く・古い端末（sugv 1）には届かない・つなぎ直し・見る会話の言い直しで送り直す。"""

    def setUp(self):
        super().setUp()
        self.log = []
        p = mock.patch.object(pr, "log", self.log.append)
        p.start()
        self.addCleanup(p.stop)
        self.srv.agents = pr.Agents(root=os.path.join(self.dir.name, "agents"), which=lambda k: None, runner=lambda *a, **k: None,
                                    conv_root=os.path.dirname(self.proj))
        self.srv.sug_ai = self.srv.agents.sug_ai = "off"   # AI に聞かない（試験は決める所を login に固定して、送り方だけを見る）
        p2 = mock.patch.object(self.srv, "_sug_why", return_value="login")
        p2.start()
        self.addCleanup(p2.stop)

    def sgws(self, c):
        return [x for x in getattr(c, "conv", []) if x.startswith("cli sgw ")]

    def settle(self, c, sec=0.8):
        import time
        end = time.time() + sec
        while time.time() < end:
            c.send("ping")
            time.sleep(0.05)

    def watch(self, c, lid, sugv):
        self.assertTrue(c.send("sugv %d" % sugv).startswith("ok "))
        self.assertTrue(c.send("watch " + lid).startswith("ok "))
        self.until(c, lambda x: x.startswith("conv ") and x.split(" ")[1] == lid)

    def test_caps_say_sugw_with_sug(self):
        c = T.Client(self.srv.port)
        c.send("ping")
        words = c.caps.split(" ")
        self.assertIn("sugw", words)
        self.assertEqual(words.index("sugw"), words.index("sug") + 1)
        self.assertNotIn("sugw", self.srv.caps("ble").split(" "))
        self.srv.sug_pick = False
        self.assertNotIn("sugw", self.srv.caps("usb").split(" "), "sug が出ない受け口（台本も AI の候補も切）は sugw も出ない")
        self.srv.sug_ai = "all"
        self.assertIn("sugw", self.srv.caps("usb").split(" "), "AI の候補だけでも sug と一緒に出る")
        self.srv.sug_ai, self.srv.sug_pick = "off", True
        self.assertIn("sugw", self.srv.caps("usb").split(" "))
        self.srv.agents = None
        self.assertNotIn("sugw", self.srv.caps("usb").split(" "))
        c.close()

    def test_a_terminal_that_says_sugv_two_gets_the_reason_and_an_old_one_does_not(self):
        new, old = T.Client(self.srv.port), T.Client(self.srv.port, key=T.OTHER, dev="f7")
        self.watch(new, self.A, 2)
        self.watch(old, self.A, 1)
        self.write(self.pa, T.conv_line(text="全部直しました。"))   # 選び肢が無い返事
        line = self.until(new, lambda x: x.startswith("cli sgw "))
        self.assertRegex(line, r"^cli sgw %s \d+ login$" % self.A)
        self.settle(old)
        self.assertEqual(self.sgws(old), [], "sugv 1 の端末には送らない")
        self.settle(new)
        self.assertEqual(len(self.sgws(new)), 1, "同じ物は重ねて送らない")
        self.write(self.pa, T.conv_line("user", "はい"))
        self.until(new, lambda x: x.startswith("cli sgw %s " % self.A) and x.endswith(" -"))
        for c in (new, old):
            c.close()

    def test_choosing_the_value_again_resends_and_hiding_stops(self):
        c = T.Client(self.srv.port)
        self.watch(c, self.A, 2)
        self.write(self.pa, T.conv_line(text="全部直しました。"))
        self.until(c, lambda x: x.startswith("cli sgw %s " % self.A) and x.endswith(" login"))
        self.assertTrue(c.send("watchset " + self.A).startswith("ok "))
        self.until(c, lambda x: len(self.sgws(c)) == 2 or None)
        self.assertTrue(c.send("sugv 0").startswith("ok "))
        self.write(self.pa, T.conv_line("user", "はい"))
        self.write(self.pa, T.conv_line(text="直しました。"))
        self.settle(c)
        n = len(self.sgws(c))
        self.assertTrue(c.send("sugv 2").startswith("ok "))
        self.until(c, lambda x: len(self.sgws(c)) > n or None)
        self.assertRegex(self.sgws(c)[-1], r"^cli sgw %s \d+ login$" % self.A)
        # 2 → 1（読めない端末になった）: 以後は送らない
        self.assertTrue(c.send("sugv 1").startswith("ok "))
        self.write(self.pa, T.conv_line("user", "いいえ"))
        self.settle(c)
        m = len(self.sgws(c))
        self.write(self.pa, T.conv_line(text="もう一度直しました。"))
        self.settle(c)
        self.assertEqual(len(self.sgws(c)), m)
        c.close()

    def test_only_the_watched_conversation(self):
        c = T.Client(self.srv.port)
        self.watch(c, self.B, 2)
        self.write(self.pa, T.conv_line(text="A です。"))
        self.write(self.pb, T.conv_line(text="B です。"))
        self.until(c, lambda x: x.startswith("cli sgw "))
        self.settle(c)
        self.assertEqual([x.split(" ")[2] for x in self.sgws(c)], [self.B])
        c.close()

    def test_log_has_no_text(self):
        c = T.Client(self.srv.port)
        self.watch(c, self.A, 2)
        self.write(self.pa, T.conv_line(text="秘密の本文です。"))
        self.until(c, lambda x: x.startswith("cli sgw "))
        c.close()
        self.assertTrue([m for m in self.log if "出ない訳 login" in m])
        self.assertFalse([m for m in self.log if "秘密" in m])


if __name__ == "__main__":
    unittest.main()
