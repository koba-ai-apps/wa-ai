# -*- coding: utf-8 -*-
"""入力欄の上の候補のうち「AI の候補」（Claude の prompt_suggestion・Codex の thread/sample）の試験。
守り（SugAiGate）は種類に依らない 1 か所＝段③でも同じ部品。
LiveClaude・LiveCodex は偽の標準入力（_write）へ書かれた行と、on に渡した本物の形の行で確かめる（本物の CLI は起こさない）。"""
import base64
import collections
import json
import os
import tempfile
import threading
import time
import unittest
from unittest import mock

import pc_remote as pr
import test_pc_remote as T
from test_pc_remote import setUpModule, tearDownModule   # noqa: F401 — 昇格していない前提で回す（以前の固定）

TID = "019a0000-0000-7000-8000-000000000001"
LID = "local_" + TID
TID2 = "019a0000-0000-7000-8000-000000000002"


def b64(s):
    return base64.urlsafe_b64encode(s.encode("utf-8")).decode("ascii").rstrip("=")


class GateTest(unittest.TestCase):
    """守りの部品（種類に依らない）: 1 番に 1 回・1 時間に 20 回・同時に 1 本・失敗でその処理は止める。"""

    def setUp(self):
        self.t = [1000.0]
        self.g = pr.SugAiGate(mono=lambda: self.t[0])

    def test_once_per_turn(self):
        self.assertTrue(self.g.begin("a", 1))
        self.g.done("a")
        self.assertFalse(self.g.begin("a", 1), "同じ番では 2 回目を断る")
        self.assertTrue(self.g.begin("a", 2))

    def test_twenty_per_hour_per_key_and_the_window_slides(self):
        for turn in range(pr.SUG_AI_PER_HOUR):
            self.assertTrue(self.g.room("a"))
            self.assertTrue(self.g.begin("a", turn), turn)
            self.g.done("a")
            self.t[0] += 10
        self.assertFalse(self.g.room("a"), "20 回で枠が尽きる")
        self.assertFalse(self.g.begin("a", 99))
        self.assertTrue(self.g.room("b"), "別の処理の枠は別")
        self.t[0] += pr.SUG_AI_WINDOW_S
        self.assertTrue(self.g.room("a"), "1 時間たてば空く")
        self.assertTrue(self.g.begin("a", 100))

    def test_one_at_a_time_across_keys_and_a_stuck_one_frees_after_the_flight_limit(self):
        self.assertTrue(self.g.begin("a", 1))
        self.assertFalse(self.g.begin("b", 1), "作っている間は別の処理も作らない")
        self.g.done("a")
        self.assertTrue(self.g.begin("b", 1))
        self.t[0] += pr.SUG_AI_FLIGHT_S + 1
        self.assertTrue(self.g.begin("a", 2), "答えが来ないまま長引いた物は枠を塞がない")

    def test_fail_stops_that_key_only_and_forget_clears(self):
        self.assertTrue(self.g.begin("a", 1))
        self.g.fail("a")
        self.assertFalse(self.g.alive("a"))
        self.assertFalse(self.g.room("a"))
        self.assertFalse(self.g.begin("a", 2))
        self.assertTrue(self.g.begin("b", 1), "失敗で作っていた枠は空く・別の処理は作れる")
        self.g.forget("a")
        self.assertTrue(self.g.alive("a"))

    def test_dead_keys_drop_oldest_first(self):
        n = pr.SUG_AI_KEYS_MAX * 4
        for i in range(n + 3):
            self.g.fail(("k", i))
        self.assertEqual(len(self.g.dead), n)
        for i in range(3):
            self.assertTrue(self.g.alive(("k", i)), "古い方から捨てる")
        self.assertFalse(self.g.alive(("k", n + 2)), "新しい失敗は残る")

    def test_memory_is_bounded(self):
        for i in range(pr.SUG_AI_KEYS_MAX * 3):
            self.g.begin(("k", i), 1)
            self.g.done(("k", i))
        self.assertLessEqual(len(self.g.hits), pr.SUG_AI_KEYS_MAX)
        self.assertLessEqual(len(self.g.last), pr.SUG_AI_KEYS_MAX)


class TextTest(unittest.TestCase):
    def test_mode_and_default(self):
        # 作り手の台と自分用のビルドの既定（公開版をふつうに入れた台の「切」は test_pc_remote_public.py）
        p = mock.patch.object(pr.pcr_defaults, "SITE_PRESENT", True)
        p.start()
        self.addCleanup(p.stop)
        self.assertEqual(pr.SUG_AI_DEFAULT, "all", "計画: 公開版も自分用も全部入")
        self.assertEqual(pr.sug_ai_mode({}), "all")
        self.assertEqual(pr.sug_ai_mode(None), "all")
        for m in ("off", "own", "all"):
            self.assertEqual(pr.sug_ai_mode({"sug_ai": m}), m)
        self.assertEqual(pr.sug_ai_mode({"sug_ai": "yes"}), "all", "形が違えば既定")
        self.assertEqual(pr.sug_ai_mode({"sug_ai": True}), "all")

    def test_text_rules(self):
        self.assertEqual(pr.sug_ai_text("  テストを回して  "), "テストを回して")
        for bad in (None, 5, "", "   ", "x" * (pr.SUG_ITEM_MAX + 1), "NO_PREDICTION", '{"suggestion":null}', "[1]", "a\nb", "a\x00b", "a\ufffdb"):
            self.assertIsNone(pr.sug_ai_text(bad), repr(bad))
        self.assertEqual(pr.sug_ai_text("あ" * pr.SUG_ITEM_MAX), "あ" * pr.SUG_ITEM_MAX, "ちょうど上限は通る")

    def test_reject_reasons(self):
        self.assertIsNone(pr.sug_ai_reject("続けて"))
        self.assertEqual(pr.sug_ai_reject("x" * 41), "long")
        for none in (None, "", "NO_PREDICTION", '{"suggestion":null}'):
            self.assertEqual(pr.sug_ai_reject(none), "none", repr(none))
        self.assertEqual(pr.sug_ai_reject("a\nb"), "other")

    def test_sample_prompt_fits_the_item_limit(self):
        self.assertIn("at most 8 words", pr.SUG_AI_SAMPLE_PROMPT)
        self.assertIn("under %d characters" % pr.SUG_ITEM_MAX, pr.SUG_AI_SAMPLE_PROMPT)
        self.assertNotIn("20 words", pr.SUG_AI_SAMPLE_PROMPT)
        self.assertIn("NO_PREDICTION", pr.SUG_AI_SAMPLE_PROMPT)

    def test_version_tuple(self):
        self.assertEqual(pr.ver_tuple("2.1.351"), (2, 1, 351))
        self.assertEqual(pr.ver_tuple("2.1.351 (Claude Code)"), (2, 1, 351))
        self.assertIsNone(pr.ver_tuple("abc"))
        self.assertIsNone(pr.ver_tuple(None))

    def test_line_with_ai_src_and_default_pick(self):
        self.assertEqual(pr.sug_line(LID, 3, ["テスト"], "ai"), "cli sug %s 3 ai %s" % (LID, b64("テスト")))
        self.assertEqual(pr.sug_line(LID, 3, ["はい", "いいえ"]), "cli sug %s 3 pick %s,%s" % (LID, b64("はい"), b64("いいえ")), "src を言わなければ pick")
        self.assertEqual(pr.sug_line(LID, 3, ["x"], "bogus"), "cli sug %s 3 pick %s" % (LID, b64("x")), "知らない元は pick")
        self.assertEqual(pr.sug_line(LID, 3, [], "ai"), "cli sug %s 3 - -" % LID, "消す行に元は付けない")


class Base(unittest.TestCase):
    def setUp(self):
        self.d = tempfile.TemporaryDirectory()
        self.addCleanup(self.d.cleanup)
        self.clock = [1000.0]
        self.ag = pr.Agents(root=os.path.join(self.d.name, "ag"), which=lambda k: "C:/bin/" + k, runner=lambda *a, **k: None,
                            http=lambda *a, **k: (_ for _ in ()).throw(OSError("x")), conv_root=self.d.name, mono=lambda: self.clock[0])
        self.ag.sug_ai = "all"
        self.cfg = {}
        self.ag.config = lambda: self.cfg   # 利用者の本物の config・Antigravity の許可の印を見ない
        self.ag.sug_agy_marker = os.path.join(self.d.name, "no-such-marker")
        self.ag.opts["ccli"] = {"table": {"models": [], "def_model": None, "perms": ["ask"]}, "at": 0, "vchk": 0, "ver": "2.1.351"}
        self.logs = []
        self._log = pr.log
        pr.log = self.logs.append
        self.addCleanup(lambda: setattr(pr, "log", self._log))

    def live(self, cls, **kw):
        s = object.__new__(cls)
        s.ag, s.tid, s.cwd, s.resume = self.ag, TID, "C:/w", None
        s.model = s.effort = "-"
        s.perm = "ask"
        s.lock = threading.Lock()
        s.busy, s.alive, s.failed, s.closing, s.stopping = False, True, False, False, False
        s.note, s.draft, s.carry = "", "", ""
        s.perms = collections.OrderedDict()
        s.queued = []
        s.used = s.moved = 1000.0
        s.out = []
        s._write = lambda o: s.out.append(o) or True
        s.__dict__.update(kw)
        return s

    def watch(self, tids=(TID,), owner="c1"):
        self.ag.sug_watch(owner, tids)


class ClaudeTest(Base):
    def make(self, **kw):
        s = self.live(pr.LiveClaude, **kw)
        s.hello()
        self.ag.live[s.tid] = s   # 見ている会話が変わった知らせ（sug_kick）が届く
        return s

    def pauses(self, s):
        return [(o["request_id"], o["request"]["paused"]) for o in s.out if o.get("request", {}).get("subtype") == "set_prompt_suggestions_paused"]

    def test_initialize_turns_on_prompt_suggestions_and_pauses_right_after_when_nobody_watches(self):
        s = self.make()
        self.assertEqual(s.out[0], {"type": "control_request", "request_id": "init",
                                    "request": {"subtype": "initialize", "hooks": None, "promptSuggestions": True}})
        self.assertEqual(self.pauses(s), [("sugp1", True)], "見ている人がいないので最初から止める")
        self.assertTrue(s.sug_on)

    def test_initialize_starts_unpaused_when_already_watched(self):
        self.watch()
        s = self.make()
        self.assertEqual(self.pauses(s), [("sugp1", False)])

    def test_off_or_unknown_or_old_version_leaves_initialize_as_it_was(self):
        old = {"type": "control_request", "request_id": "init", "request": {"subtype": "initialize", "hooks": None}}
        self.ag.sug_ai = "off"
        s = self.make()
        self.assertEqual(s.out, [old])
        self.assertFalse(s.sug_on)
        self.ag.sug_ai = "own"
        del self.ag.opts["ccli"]
        s = self.make()
        self.assertEqual(s.out, [old], "版が分からない＝止める道が使えると分からない＝始めない")
        self.ag.opts["ccli"] = {"table": {}, "at": 0, "vchk": 0, "ver": "2.1.279"}
        s = self.make()
        self.assertEqual(s.out, [old], "止める道が付く前の版（2.1.280 前）")
        self.ag.opts["ccli"]["ver"] = "2.1.280"
        s = self.make()
        self.assertTrue(s.sug_on, "2.1.280 から")

    def test_watch_changes_pause_and_unpause_only_when_the_state_changes(self):
        s = self.make()
        s.out.clear()
        self.watch()
        self.assertEqual(self.pauses(s), [("sugp2", False)], "見え始め＝止めを解く")
        self.watch(owner="c2")   # 2 つ目の接続が同じ会話を見ても言い直さない
        self.assertEqual(len(self.pauses(s)), 1)
        self.watch(tids=(), owner="c1")
        self.assertEqual(len(self.pauses(s)), 1, "もう 1 つの接続が見ている間は止めない")
        self.watch(tids=(), owner="c2")
        self.assertEqual(self.pauses(s), [("sugp2", False), ("sugp3", True)], "誰も見なければ止める")
        self.watch(tids=(TID2,))
        self.assertEqual(len(self.pauses(s)), 2, "別の会話を見ても、この会話は止めたまま")

    def test_mode_off_never_unpauses(self):
        s = self.make()
        self.ag.sug_ai = "off"
        s.out.clear()
        self.watch()
        self.assertEqual(self.pauses(s), [])

    def test_suggestion_after_result_is_kept_only_when_watched_idle_and_short(self):
        self.watch()
        s = self.make()
        s.busy = True
        s.turn_n = 1
        s.on({"type": "result", "subtype": "success", "is_error": False})
        self.assertFalse(s.busy)
        s.on({"type": "prompt_suggestion", "suggestion": "  テストを回して  ", "uuid": "u", "session_id": "x"})
        self.assertEqual(self.ag.sug_ai_get(TID), "テストを回して")
        self.assertFalse(any("テストを回して" in x for x in self.logs), "本文をログに書かない")
        self.assertEqual(self.ag.sug_gate.flight, None, "受けたら同時の枠を空ける")

    def test_suggestion_dropped_when_busy_paused_too_long_json_or_failed(self):
        self.watch()
        s = self.make()
        s.busy = True
        s.on({"type": "prompt_suggestion", "suggestion": "考え中"})
        self.assertIsNone(self.ag.sug_ai_get(TID), "次の番が始まっていたら古い")
        s.busy = False
        for bad in ("x" * 41, '{"suggestion":null}', "", None, 5):
            s.on({"type": "prompt_suggestion", "suggestion": bad})
            self.assertIsNone(self.ag.sug_ai_get(TID), repr(bad))
        s.sug_paused = True
        s.on({"type": "prompt_suggestion", "suggestion": "止めている間"})
        self.assertIsNone(self.ag.sug_ai_get(TID), "止めている間に届いた物は捨てる")
        s.sug_paused = False
        self.ag.sug_gate.fail(s.sug_key())
        s.on({"type": "prompt_suggestion", "suggestion": "失敗した処理"})
        self.assertIsNone(self.ag.sug_ai_get(TID))

    def test_next_turn_drops_the_old_suggestion(self):
        self.watch()
        s = self.make()
        self.ag.sug_ai_put(TID, 0, "前の番の候補")
        s.send_user = lambda t: True
        s.say("次の文")
        self.assertIsNone(self.ag.sug_ai_get(TID))
        self.assertEqual(s.turn_n, 1)

    def test_pause_error_stops_this_process_for_good(self):
        self.watch()
        s = self.make()
        s.on({"type": "control_response", "response": {"subtype": "error", "request_id": "sugp1", "error": "Unknown subtype"}})
        self.assertFalse(self.ag.sug_gate.alive(s.sug_key()))
        s.on({"type": "prompt_suggestion", "suggestion": "出さない"})
        self.assertIsNone(self.ag.sug_ai_get(TID))
        self.assertTrue(any("使わない" in x for x in self.logs))
        s2 = self.make()   # 起こし直した処理は別（前の失敗を引きずらない）
        self.assertTrue(self.ag.sug_gate.alive(s2.sug_key()))

    def test_a_failed_write_does_not_advance_the_state_and_is_retried(self):
        self.watch()
        s = self.make()
        self.assertEqual(s.sug_paused, False)
        ok = [False]
        s._write = lambda o: s.out.append(o) or ok[0]
        s.out.clear()
        self.watch(tids=(), owner="c1")   # 止めたいが書けない
        self.assertEqual(s.sug_paused, False, "書けなかったので状態は進めない")
        ok[0] = True
        s.sug_sync()
        self.assertEqual(s.sug_paused, True, "次の知らせでまた試して通る")
        self.assertEqual(len([o for o in s.out if o["request"]["paused"] is True]), 2)
        n = len(s.out)
        s.sug_sync()
        self.assertEqual(len(s.out), n, "同じ状態は書き直さない")

    def test_pause_refusal_is_logged_remembered_and_the_next_start_does_not_ask(self):
        self.watch()
        s = self.make()
        s.on({"type": "control_response", "response": {"subtype": "error", "request_id": "sugp1", "error": "x"}})
        self.assertTrue(any("止められなかった" in x for x in self.logs), "記録に 1 行（本文なし）")
        self.assertIn(TID, self.ag.sug_nostop)
        s2 = self.make()   # 起こし直し
        self.assertEqual(s2.out[0]["request"], {"subtype": "initialize", "hooks": None}, "promptSuggestions を渡さない")
        self.assertFalse(s2.sug_on)
        s3 = self.make(tid=TID2)   # 別の会話は今まで通り
        self.assertTrue(s3.sug_on)

    def test_dropped_suggestions_are_counted_by_reason_without_the_text(self):
        self.watch()
        s = self.make()
        for bad in ("x" * 41, "NO_PREDICTION", "a\nb"):
            s.on({"type": "prompt_suggestion", "suggestion": bad})
        self.assertEqual(self.ag.sug_drops, {"long": 1, "none": 1, "error": 0, "other": 1})
        self.assertTrue(any("捨てた累計 40字超 1・無し 1・失敗 0・ほか 1" in x for x in self.logs))
        self.assertFalse(any("xxxx" in x or "NO_PREDICTION" in x for x in self.logs), "本文は書かない")

    def test_a_pause_success_ack_is_not_a_failure(self):
        s = self.make()
        s.on({"type": "control_response", "response": {"subtype": "success", "request_id": "sugp1", "response": {}}})
        self.assertTrue(self.ag.sug_gate.alive(s.sug_key()))

    def test_budget_pauses_before_the_turn_that_would_exceed_it(self):
        self.watch()
        s = self.make()
        s.out.clear()
        s.send_user = lambda t: True
        for turn in range(pr.SUG_AI_PER_HOUR):
            s.say("x")
            s.on({"type": "result", "subtype": "success", "is_error": False})   # 番が終わる＝止めていないので守りに数える
            self.ag.sug_gate.done(s.sug_key())
            self.clock[0] += 5
        self.assertFalse(self.ag.sug_gate.room(s.sug_key()))
        s.say("x")
        self.assertEqual(self.pauses(s)[-1][1], True, "枠が尽きたので、次の番の始めに止める（その番の終わりに作らせない）")
        s.out.clear()
        self.clock[0] += pr.SUG_AI_WINDOW_S
        self.watch(tids=(), owner="c1")
        self.watch()   # 1 時間たって見直す＝止めを解く
        self.assertEqual(self.pauses(s)[-1][1], False)

    def test_stopped_or_failed_turn_does_not_count(self):
        self.watch()
        s = self.make()
        s.stopping = True
        s.on({"type": "result", "subtype": "success", "is_error": False})
        self.assertNotIn(s.sug_key(), self.ag.sug_gate.hits)
        s.stopping = False
        s.on({"type": "result", "subtype": "error_during_execution", "is_error": True, "result": "x"})
        self.assertNotIn(s.sug_key(), self.ag.sug_gate.hits)

    def test_a_turn_end_while_paused_is_not_counted(self):
        s = self.make()   # 誰も見ていない＝止めてある
        s.on({"type": "result", "subtype": "success", "is_error": False})
        self.assertNotIn(s.sug_key(), self.ag.sug_gate.hits)

    def test_simultaneous_guard_pauses_the_second_process_at_turn_end(self):
        self.ag.sug_gate.begin(("other", 1), 1)   # 別の会話が作っている最中
        self.watch()
        s = self.make()
        s.out.clear()
        s.on({"type": "result", "subtype": "success", "is_error": False})
        self.assertEqual(self.pauses(s), [("sugp2", True)], "同時に 1 本＝この番は作らせない（止める）")

    def test_process_end_forgets_everything(self):
        s = self.make()
        self.ag.sug_gate.begin(s.sug_key(), 1)
        self.ag.sug_ai_put(TID, 1, "x")
        s.p = type("P", (), {"stdout": [], "wait": lambda self, t=None: 0, "stdin": None})()
        s.p.stdin = type("W", (), {"close": lambda self: None})()
        s.p.stdout = type("R", (), {"__iter__": lambda self: iter(()), "close": lambda self: None})()
        s.drop_asks = lambda: None
        s.asked = None
        s.end_turn_record = lambda was: None
        s._read()
        self.assertNotIn(s.sug_key(), self.ag.sug_gate.hits)
        self.assertIsNone(self.ag.sug_ai_get(TID))


class CodexTest(Base):
    def make(self, **kw):
        s = self.live(pr.LiveCodex, **kw)
        s.hello()
        s.thread, s.turn = "th", None
        self.ag.live[s.tid] = s
        return s

    def samples(self, s):
        return [o for o in s.out if o.get("method") == "thread/sample"]

    def finish(self, s, status="completed", tid="tu1"):
        s.busy = True
        s.on({"jsonrpc": "2.0", "method": "turn/completed", "params": {"threadId": "th", "turn": {"id": tid, "status": status}}})

    def test_initialize_asks_for_the_experimental_api_only_when_on(self):
        s = self.make()
        self.assertEqual(s.out[0]["params"]["capabilities"], {"experimentalApi": True})
        self.assertTrue(s.sug_on)
        self.ag.sug_ai = "off"
        s = self.make()
        self.assertNotIn("capabilities", s.out[0]["params"])
        self.assertFalse(s.sug_on)

    def test_sample_is_asked_after_a_completed_turn_when_watched_with_orcas_shape(self):
        self.watch()
        s = self.make()
        self.finish(s)
        got = self.samples(s)
        self.assertEqual(len(got), 1)
        p = got[0]["params"]
        self.assertEqual((p["threadId"], p["expectedTurnId"], p["effort"], p["threadSource"], p["turnTrigger"]),
                         ("th", "tu1", "low", "composer_predictions", "composer_predictions"))
        self.assertEqual(p["responsesapiClientMetadata"], {"generation_trigger": "composer_prediction"})
        self.assertIn("Do not call any tools", p["prompt"])
        self.assertIn("NO_PREDICTION", p["prompt"])
        self.assertEqual(s.calls[got[0]["id"]], "sample")

    def test_answer_is_kept_and_nothing_is_logged(self):
        self.watch()
        s = self.make()
        self.finish(s)
        rid = self.samples(s)[0]["id"]
        s.busy = False
        s.on({"jsonrpc": "2.0", "id": rid, "result": {"responseId": "r", "sourceTurnId": "tu1", "text": "  ビルドして  "}})
        self.assertEqual(self.ag.sug_ai_get(TID), "ビルドして")
        self.assertFalse(any("ビルドして" in x for x in self.logs))
        self.assertIsNone(self.ag.sug_gate.flight)

    def test_no_prediction_null_json_and_long_texts_are_dropped(self):
        for text in ("NO_PREDICTION", None, '{"suggestion":null}', "x" * 41, ""):
            self.ag.sug_gate = pr.SugAiGate(mono=lambda: self.clock[0])
            self.watch()
            s = self.make()
            self.finish(s)
            rid = self.samples(s)[0]["id"]
            s.busy = False
            s.on({"jsonrpc": "2.0", "id": rid, "result": {"responseId": "r", "sourceTurnId": "tu1", "text": text}})
            self.assertIsNone(self.ag.sug_ai_get(TID), repr(text))

    def test_not_asked_when_not_watched_then_asked_once_when_a_reader_comes(self):
        s = self.make()
        self.finish(s)
        self.assertEqual(self.samples(s), [], "見ていない間は作らない")
        s.busy = False
        self.watch()   # 見え始め＝見ていなかった間に終わった番を 1 回作る（Orca と同じ）
        self.assertEqual(len(self.samples(s)), 1)
        self.watch(tids=(), owner="c1")
        self.watch()
        self.assertEqual(len(self.samples(s)), 1, "同じ番では 2 回作らない")

    def test_only_completed_turns_count(self):
        self.watch()
        s = self.make()
        self.finish(s, status="interrupted")
        self.finish(s, status="failed")
        self.assertEqual(self.samples(s), [])

    def test_a_new_turn_discards_the_unread_and_the_late_answer(self):
        s = self.make()
        self.finish(s)
        s.on({"jsonrpc": "2.0", "method": "turn/started", "params": {"threadId": "th", "turn": {"id": "tu2"}}})
        self.assertIsNone(s.sug_unread)
        self.watch()
        s.busy = False
        self.assertEqual(self.samples(s), [])
        # 作っている間に次の番が始まった
        self.finish(s, tid="tu3")
        rid = self.samples(s)[0]["id"]
        s.turn_n += 1
        s.busy = False
        s.on({"jsonrpc": "2.0", "id": rid, "result": {"responseId": "r", "sourceTurnId": "tu3", "text": "遅れた"}})
        self.assertIsNone(self.ag.sug_ai_get(TID))

    def test_late_answer_after_the_time_limit_is_dropped(self):
        self.watch()
        s = self.make()
        self.finish(s)
        rid = self.samples(s)[0]["id"]
        s.busy = False
        self.clock[0] += pr.SUG_AI_TIMEOUT_S + 1
        s.on({"jsonrpc": "2.0", "id": rid, "result": {"responseId": "r", "sourceTurnId": "tu1", "text": "遅い"}})
        self.assertIsNone(self.ag.sug_ai_get(TID))

    def test_refusal_stops_this_process_and_does_not_fail_the_turn(self):
        self.watch()
        s = self.make()
        self.finish(s)
        rid = self.samples(s)[0]["id"]
        s.busy = False
        s.on({"jsonrpc": "2.0", "id": rid, "error": {"code": -32601, "message": "Method not found"}})
        self.assertFalse(self.ag.sug_gate.alive(s.sug_key()))
        self.assertFalse(s.failed)
        self.finish(s, tid="tu2")
        self.assertEqual(len(self.samples(s)), 1, "失敗した処理は以後作らない")
        self.assertIsNone(self.ag.sug_ai_get(TID))

    def test_a_transient_error_does_not_stop_the_process_and_the_next_turn_tries_again(self):
        self.watch()
        s = self.make()
        self.finish(s)
        rid = self.samples(s)[0]["id"]
        s.busy = False
        s.on({"jsonrpc": "2.0", "id": rid, "error": {"code": -32603, "message": "expected turn id does not match the latest turn"}})
        self.assertTrue(self.ag.sug_gate.alive(s.sug_key()), "一時の失敗は止めない")
        self.assertEqual(self.ag.sug_drops["error"], 1)
        self.finish(s, tid="tu2")
        self.assertEqual(len(self.samples(s)), 2, "次の番でまた頼む")
        rid = self.samples(s)[1]["id"]
        s.busy = False
        s.on({"jsonrpc": "2.0", "id": rid, "result": {"responseId": "r", "sourceTurnId": "tu2", "text": "続けて"}})
        self.assertEqual(self.ag.sug_ai_get(TID), "続けて")

    def test_unsupported_wordings_stop_the_process(self):
        for err in ({"code": -32601, "message": "x"}, {"code": -32600, "message": "thread/sample is experimental"},
                    {"code": -32600, "message": "Unknown variant `thread/sample`"}):
            self.ag.sug_gate = pr.SugAiGate(mono=lambda: self.clock[0])
            self.watch()
            s = self.make()
            self.finish(s)
            rid = self.samples(s)[0]["id"]
            s.busy = False
            s.on({"jsonrpc": "2.0", "id": rid, "error": err})
            self.assertFalse(self.ag.sug_gate.alive(s.sug_key()), err)

    def test_hourly_budget_and_mode_off(self):
        self.watch()
        s = self.make()
        for i in range(pr.SUG_AI_PER_HOUR + 3):
            self.finish(s, tid="t%d" % i)
            s.busy = False
            self.ag.sug_gate.done(s.sug_key())
            self.clock[0] += 5
        self.assertEqual(len(self.samples(s)), pr.SUG_AI_PER_HOUR, "1 時間に 20 回まで")
        self.ag.sug_ai = "off"
        self.clock[0] += pr.SUG_AI_WINDOW_S
        self.finish(s, tid="after")
        self.assertEqual(len(self.samples(s)), pr.SUG_AI_PER_HOUR, "切にすれば作らない")

    def test_gate_is_shared_so_only_one_runs_at_a_time(self):
        self.watch(tids=(TID, TID2))
        a = self.make()
        b = self.make(tid=TID2)
        self.finish(a)
        self.finish(b)
        self.assertEqual(len(self.samples(a)), 1)
        self.assertEqual(self.samples(b), [], "ほかの会話が作っている間は作らない")
        self.assertEqual(b.sug_unread, "tu1", "見ている間なら後で作れるよう覚えておく")


class AgentsTest(Base):
    def test_watch_and_get_put_drop_memory_only(self):
        self.assertFalse(self.ag.sug_ai_want(TID, "k"))
        self.watch()
        self.assertTrue(self.ag.sug_ai_want(TID, "k"))
        self.assertFalse(self.ag.sug_ai_want(TID2, "k"))
        self.ag.sug_ai = "off"
        self.assertFalse(self.ag.sug_ai_want(TID, "k"))
        self.ag.sug_ai = "own"
        self.assertTrue(self.ag.sug_ai_want(TID, "k"))
        self.ag.sug_ai_put(TID, 1, "候補")
        self.assertEqual(self.ag.sug_ai_get(TID), "候補")
        self.ag.sug_ai_drop(TID)
        self.assertIsNone(self.ag.sug_ai_get(TID))
        for i in range(pr.SUG_AI_KEYS_MAX + 5):
            self.ag.sug_ai_put("t%d" % i, 1, "x")
        self.assertLessEqual(len(self.ag.sug_store), pr.SUG_AI_KEYS_MAX)

    def test_kick_only_on_a_real_change(self):
        n = []
        self.ag.sug_kick = lambda: n.append(1)
        self.watch()
        self.watch()
        self.assertEqual(len(n), 1)
        self.watch(tids=())
        self.assertEqual(len(n), 2)
        self.watch(tids=())
        self.assertEqual(len(n), 2)

    def test_cli_ver_ge_does_not_wait_or_probe(self):
        self.assertTrue(self.ag.cli_ver_ge("ccli", (2, 1, 280)))
        self.assertFalse(self.ag.cli_ver_ge("ccli", (2, 2, 0)))
        self.assertFalse(self.ag.cli_ver_ge("xcli", (0, 1)), "表が無い種類は分からない＝偽")


class CapAndCanTest(Base):
    def test_cap_sg_follows_the_kind_and_the_mode(self):
        self.assertEqual(pr.cap_sg("ccli"), "own")
        self.assertEqual(pr.cap_sg("xcli"), "own")
        for k in pr.ALL_SPEC:
            if k not in ("ccli", "xcli"):
                self.assertEqual(pr.cap_sg(k), "gen" if k in ("gcli", "qwencli") else "-", "段③で埋めた種類（%s）・対象外は -" % k)
        self.assertEqual(pr.cap_sg("ccli", self.ag), "own")
        self.assertEqual(pr.cap_sg("qwencli", self.ag), "gen")
        self.assertEqual(pr.cap_sg("gcli", self.ag), "-", "Antigravity は許可（印か config sug_ai_agy）が無ければ聞かない")
        self.cfg["sug_ai_agy"] = "on"
        self.ag.sug_agy_cache = None
        self.assertEqual(pr.cap_sg("gcli", self.ag), "gen")
        self.cfg.clear()
        self.ag.sug_agy_cache = None
        self.ag.sug_ai = "own"
        self.assertEqual(pr.cap_sg("xcli", self.ag), "own")
        self.assertEqual(pr.cap_sg("qwencli", self.ag), "-", "own の受け口は段③（gen）を動かさない")
        self.ag.sug_ai = "off"
        self.assertEqual(pr.cap_sg("ccli", self.ag), "-", "config で切ったら作らない種類も -")
        self.assertTrue(all(x.endswith(" sg=-") for x in pr.cap_lines(self.ag)))
        self.ag.sug_ai = "all"
        lines = {x.split(" ")[1]: x for x in pr.cap_lines(self.ag)}
        self.assertTrue(lines["ccli"].endswith(" sg=own") and lines["xcli"].endswith(" sg=own") and lines["gcli"].endswith(" sg=-"), "Antigravity は許可が無ければ -")
        self.assertTrue(lines["qwencli"].endswith(" sg=gen"))
        for k in ("curcli", "opencli", "goosecli", "kimicli"):
            self.assertTrue(lines[k].endswith(" sg=-"), k)


class ServerTest(T.ConvServerBase):
    """サーバー: 台本が先・無い時だけ AI（元は ai）・消す・見ている会話を Agents へ言う・caps と can の条件（台本を切っても AI なら出る）。"""

    def setUp(self):
        super().setUp()
        self.log = []
        p = mock.patch.object(pr, "log", self.log.append)
        p.start()
        self.addCleanup(p.stop)
        self.ag = self.srv.agents = pr.Agents(root=os.path.join(self.dir.name, "agents"), which=lambda k: None, runner=lambda *a, **k: None,
                                              conv_root=os.path.dirname(self.proj))
        self.srv.sug_ai = self.ag.sug_ai = "all"
        self.cfg = {}
        self.ag.config = lambda: self.cfg   # 利用者の本物の config・Antigravity の許可の印を見ない
        self.ag.sug_agy_marker = os.path.join(self.dir.name, "no-such-marker")

    OWN = {"lid": LID, "agent": "ccli", "live": True}   # サーバーが起こした Claude の会話のカード（段②の担当）

    def w(self, **kw):
        w = pr.conv_state()
        w.update(dict(dict(lid=LID, gen=1, started=True, st="idle", scard=self.OWN), **kw))
        return w

    def tell(self, w, sugv=True):
        out = []
        self.srv._tell_sug(out.append, {"sugv": sugv}, w)
        return out

    def test_ai_is_sent_when_the_script_finds_nothing_with_the_last_chunks_seq(self):
        w = self.w(sg_last=("a", 7, "完了しました。"))
        self.assertEqual(self.tell(w), [], "AI の候補がまだ無い")
        self.ag.sug_ai_put(TID, 1, "テストを回して")
        self.assertEqual(self.tell(w), ["cli sug %s 7 ai %s" % (LID, b64("テストを回して"))])
        self.assertEqual(w["sg_sent"], (7, ("テストを回して",), "ai"))
        self.assertEqual(self.tell(w), [], "同じ物は重ねて送らない")
        self.assertTrue(any("1 件（ai）" in x for x in self.log))
        self.assertFalse(any("テストを回して" in x for x in self.log), "記録に本文を書かない")

    def test_script_choices_win_and_ai_never_shows_beside_them(self):
        self.ag.sug_ai_put(TID, 1, "テストを回して")
        w = self.w(sg_last=("a", 6, "進めますか？"))
        self.assertEqual(self.tell(w), ["cli sug %s 6 pick %s,%s" % (LID, b64("はい"), b64("いいえ"))], "台本の選び肢が先")
        self.assertEqual(w["sg_sent"][2], "pick")
        # 先に AI を出した後で台本の選び肢が出る場合は、AI から台本へ替える
        w = self.w(sg_last=("a", 8, "完了しました。"))
        self.tell(w)
        self.assertEqual(w["sg_sent"][2], "ai")
        w["sg_last"] = ("a", 9, "進めますか？")
        out = self.tell(w)
        self.assertEqual(out, ["cli sug %s 9 pick %s,%s" % (LID, b64("はい"), b64("いいえ"))])

    def test_ai_after_a_tool_chunk_uses_that_seq_but_not_after_the_users_own_message(self):
        self.ag.sug_ai_put(TID, 1, "続けて")
        self.assertEqual(self.tell(self.w(sg_last=("t", 4, None))), ["cli sug %s 4 ai %s" % (LID, b64("続けて"))])
        self.assertEqual(self.tell(self.w(sg_last=("u", 5, None))), [], "自分の発言の後ろ（考え中）には出さない")

    def test_ai_needs_idle_started_no_queue_and_the_mode_on(self):
        self.ag.sug_ai_put(TID, 1, "続けて")
        last = ("a", 3, "完了しました。")
        self.assertEqual(self.tell(self.w(sg_last=last, st="busy")), [])
        self.assertEqual(self.tell(self.w(sg_last=last, started=False)), [])
        self.assertEqual(self.tell(self.w(sg_last=last, q=[("a", 1, "x")])), [])
        self.assertEqual(self.tell(self.w(sg_last=last), sugv=False), [], "入力欄が見えていない接続には送らない")
        self.srv.sug_ai = "off"
        self.srv.sug_pick = False
        self.assertEqual(self.tell(self.w(sg_last=last)), [], "AI も台本も切")
        self.srv.sug_pick = True
        self.assertEqual(self.tell(self.w(sg_last=last)), [], "AI を切れば台本の選び肢が無い時は何も出ない")

    def test_ai_only_works_with_the_script_off(self):
        self.srv.sug_pick = False
        self.ag.sug_ai_put(TID, 1, "続けて")
        out = self.tell(self.w(sg_last=("a", 6, "進めますか？")))
        self.assertEqual(out, ["cli sug %s 6 ai %s" % (LID, b64("続けて"))], "台本を切れば選び肢の問いでも AI")

    def test_ai_is_cleared_when_it_goes_away_and_on_a_new_turn(self):
        w = self.w(sg_last=("a", 7, "完了しました。"))
        self.ag.sug_ai_put(TID, 1, "続けて")
        self.tell(w)
        self.ag.sug_ai_drop(TID)   # 次の番が始まった（Agents が捨てた）
        self.assertEqual(self.tell(w), ["cli sug %s 7 - -" % LID])
        self.assertIsNone(w["sg_sent"])
        self.ag.sug_ai_put(TID, 2, "また")
        self.tell(self.w(sg_last=("a", 7, "完了しました。")))
        w2 = self.w(sg_last=("a", 7, "完了しました。"), sg_sent=(7, ("また",), "ai"))
        out = []
        self.srv._sug_reset(out.append, w2)
        self.assertEqual(out, ["cli sug %s 7 - -" % LID], "番の始まりで消す")

    def test_redo_resends_an_ai_candidate(self):
        w = self.w(sg_last=("a", 7, "完了しました。"))
        self.ag.sug_ai_put(TID, 1, "続けて")
        self.tell(w)
        w["sg_redo"] = True
        self.assertEqual(self.tell(w), ["cli sug %s 7 ai %s" % (LID, b64("続けて"))])

    def test_no_sug_ai_getter_on_a_foreign_agents_object_is_harmless(self):
        self.srv.agents = type("Foreign", (), {})()
        self.assertEqual(self.tell(self.w(sg_last=("a", 7, "完了しました。"))), [])

    def test_caps_and_can_follow_either_switch(self):
        caps = lambda: "sug" in self.srv.caps("usb").split(" ")   # noqa: E731
        self.srv.sug_pick, self.srv.sug_ai = True, "off"
        self.assertTrue(caps())
        self.srv.sug_pick = False
        self.assertFalse(caps(), "どちらも切")
        self.srv.sug_ai = "own"
        self.assertTrue(caps(), "台本を切っても AI の候補があれば出す")
        self.srv.sug_ai = "all"
        self.assertTrue(caps())
        self.srv.agents = None
        self.assertFalse(caps(), "係の無い受け口には出ない")

    def test_can_word_sug_for_ai_follows_the_mode_and_the_asked_kind(self):
        live = lambda kind: {"lid": LID, "agent": kind, "live": True}   # noqa: E731
        words = lambda card, f="al": self.srv._can_words(card, f)   # noqa: E731
        self.srv.sug_pick = True
        self.assertIn("sug", words({"lid": LID, "src": "claude"}, ""), "台本が入っていれば send の付く札に全部")
        self.srv.sug_pick = False
        self.assertIn("sug", words(live("ccli")))
        self.assertIn("sug", words(live("xcli")))
        self.assertIn("sug", words(live("qwencli")), "段③: Qwen は使い捨ての会話で聞く")
        for kind in ("curcli", "opencli", "goosecli", "kimicli"):
            self.assertNotIn("sug", words(live(kind)), "%s は対象外（OpenCode）か、道具を使わせない型 plan が表に無い" % kind)
        self.assertNotIn("sug", words(live("gcli")), "Antigravity は許可（印か config sug_ai_agy）が無ければ聞かない")
        self.assertNotIn("sug", words({"lid": LID, "src": "gemini"}, ""))
        self.cfg["sug_ai_agy"] = "on"
        self.ag.sug_agy_cache = None
        self.assertIn("sug", words(live("gcli")), "許可があれば Antigravity も")
        self.assertIn("sug", words({"lid": LID, "src": "gemini"}, ""), "Antigravity のアプリ・Orca の会話も")
        for src in ("claude", "codex"):
            self.assertIn("sug", words({"lid": LID, "src": src}, ""), "段③: 起こしていない会話（%s のアプリ・裏・端末・Orca）" % src)
        self.assertIn("sug", words({"lid": LID, "agent": "ccli"}, "al"), "live の印が無い ccli の札（処理が閉じた後）も段③が聞く")
        self.assertNotIn("sug", words({"lid": LID, "src": "other"}, ""), "聞く相手が決まらない札は出さない")
        self.srv.sug_ai = "own"
        self.assertIn("sug", words(live("ccli")), "own は段②だけ")
        self.assertNotIn("sug", words(live("gcli")), "own では段③は動かない")
        self.assertNotIn("sug", words({"lid": LID, "src": "claude"}, ""))
        self.srv.sug_ai = "off"
        self.assertNotIn("sug", words(live("ccli")))

    def test_sugv_and_watch_tell_agents_which_cli_conversations_are_seen(self):
        c = T.Client(self.srv.port)
        tid = self.A[len("local_"):]

        def seen():
            return set().union(*self.ag.sug_watched.values()) if self.ag.sug_watched else set()
        self.assertTrue(c.send("watch " + self.A).startswith("ok "))
        time.sleep(0.2)
        self.assertEqual(seen(), set(), "入力欄が見えていない（sugv を言っていない）間は見ていないことにする")
        self.assertTrue(c.send("sugv 1").startswith("ok "))
        time.sleep(0.2)
        self.assertEqual(seen(), {tid})
        self.assertTrue(c.send("sugv 0").startswith("ok "))
        time.sleep(0.2)
        self.assertEqual(seen(), set())
        self.assertTrue(c.send("sugv 1").startswith("ok "))
        self.assertTrue(c.send("watch " + self.B).startswith("ok "))
        time.sleep(0.2)
        self.assertEqual(seen(), {self.B[len("local_"):]}, "見る会話を替えれば替わる")
        c.close()
        end = time.time() + 3
        while time.time() < end and seen():
            time.sleep(0.05)
        self.assertEqual(seen(), set(), "接続が切れたら見ていない")

    def test_ai_off_never_says_a_watch(self):
        self.srv.sug_ai = "off"
        c = T.Client(self.srv.port)
        self.assertTrue(c.send("sugv 1").startswith("ok "))
        self.assertTrue(c.send("watch " + self.A).startswith("ok "))
        time.sleep(0.2)
        self.assertEqual(self.ag.sug_watched, {})
        c.close()


class ServeConfigTest(unittest.TestCase):
    def test_default_server_has_ai_off_until_serve_sets_it(self):
        # Server を起こさずに既定だけ確かめる（serve が config で替える・通らない物は切）
        with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "pc_remote.py"), encoding="utf-8") as f:
            src = f.read()
        self.assertIn('self.sug_ai = "off"', src)
        self.assertIn("srv.sug_ai = sug_ai_mode(cfg)", src)
        self.assertIn("srv.agents.sug_ai = srv.sug_ai", src)


if __name__ == "__main__":
    unittest.main()
