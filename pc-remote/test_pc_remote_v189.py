# -*- coding: utf-8 -*-
"""以前の試験: プロジェクトの手での並べ替え（caps projo・「proj <n> order <版> <id>,…」・projd の語 stale）。
手元で（pc-remote の中で）: python -m unittest test_pc_remote_v189"""
import collections
import json
import os
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from unittest import mock

import types

import pc_remote as pr
import test_pc_remote as T
import test_pc_remote_cliall as C
import test_pc_remote_clibg as B
import test_pc_remote_proj as P
from test_pc_remote import setUpModule, tearDownModule   # noqa: F401 — 昇格していない前提で回す

# 偽の claude の道は、この OS で絶対の道になる形（Linux で C:/… は相対の道に読まれる）
BIN = "C:/bin" if sys.platform == "win32" else "/opt/fake/bin"
CLAUDE = BIN + "/claude.exe"


class OrderStoreTest(P.StoreBase):
    def three(self):
        s = self.store()
        return s, [s.new(P.b(n))[1] for n in "ABC"]

    def test_reorder_renumbers_from_zero_and_sends_only_changed(self):
        s, ids = self.three()
        v = s.ver
        self.assertEqual(s.reorder(v, [ids[2], ids[0], ids[1]]), ("ok", None))
        self.assertEqual(s.ver, v + 1)
        self.assertEqual([k for k, _ in s._sorted()], [ids[2], ids[0], ids[1]])
        self.assertEqual(sorted(x["order"] for x in s.projects.values()), [0, 1, 2])
        self.assertEqual({o[1] for o in s.log[-1][1]}, set(ids), "3 つとも順が変わった")
        self.assertEqual([o[0] for o in s.log[-1][1]], ["pj"] * 3)
        self.assertEqual(self.store().snapshot(), s.snapshot(), "保存されている")

    def test_same_order_is_ok_without_new_version(self):
        s, ids = self.three()
        v = s.ver
        self.assertEqual(s.reorder(v, ids), ("ok", None))
        self.assertEqual(s.ver, v)
        s.projects[ids[0]]["order"] = 5   # 順が 0.. でない（手で書き換えた）物は振り直す
        self.assertEqual(s.reorder(v, ids), ("ok", None))
        self.assertEqual(s.ver, v + 1)
        self.assertEqual([s.projects[k]["order"] for k in ids], [0, 1, 2])

    def test_stale_returns_the_current_version(self):
        s, ids = self.three()
        self.assertEqual(s.reorder(s.ver - 1, ids), ("stale", str(s.ver)))
        self.assertEqual(s.reorder(s.ver + 1, ids), ("stale", str(s.ver)))
        self.assertEqual([s.projects[k]["order"] for k in ids], [0, 1, 2], "変えていない")

    def test_bad_set(self):
        s, ids = self.three()
        v = s.ver
        for bad in (ids[:2], ids + ["deadbeef"], [ids[0], ids[0], ids[1]], [ids[0], ids[1], "deadbeef"], []):
            self.assertEqual(s.reorder(v, bad), ("bad", None), bad)
        self.assertEqual(s.ver, v)

    def test_save_failure_restores_order_and_version(self):
        s, ids = self.three()
        v = s.ver
        with mock.patch.object(pr, "_write_json", side_effect=OSError("disk")):
            self.assertEqual(s.reorder(v, [ids[2], ids[1], ids[0]]), ("bad", None))
        self.assertEqual(s.ver, v)
        self.assertEqual([s.projects[k]["order"] for k in ids], [0, 1, 2])
        self.assertEqual(s.diff_since(v), [], "差の控えにも入れない")
        self.assertEqual(s.reorder(v, [ids[2], ids[1], ids[0]]), ("ok", None), "直れば受ける")

    def test_not_ok_store_refuses(self):
        s, ids = self.three()
        s.ok = False
        self.assertEqual(s.reorder(s.ver, ids), ("bad", None))


class OrderParseTest(unittest.TestCase):
    def test_check_args(self):
        ids = ["0123abcd", "a-b_c", "x" * 32]
        self.assertEqual(pr.check_args("proj", ["7", "order", "12", ",".join(ids)]), (7, "order", 12, tuple(ids)))
        self.assertEqual(pr.check_args("proj", ["7", "order", "0", "abc"]), (7, "order", 0, ("abc",)))
        many = ["p%d" % i for i in range(100)]
        self.assertEqual(pr.check_args("proj", ["7", "order", "1", ",".join(many)])[3], tuple(many))
        for a in (["7", "order"], ["7", "order", "1"], ["7", "order", "x", "abc"], ["7", "order", "1", "a,,b"], ["7", "order", "1", ",a"],
                  ["7", "order", "1", "a,"], ["7", "order", "1", "a b"], ["7", "order", "1", "あ"], ["7", "order", "1", "a" * 33],
                  ["7", "order", "1", ",".join("p%d" % i for i in range(101))], ["7", "order", "1", "abc", "x"], ["7", "order", "-1", "abc"]):
            with self.assertRaises(pr.Bad, msg=a):
                pr.check_args("proj", a)


class OrderWireTest(P.ProjServerBase):
    def test_caps_word_only_with_proj(self):
        c = P.T.Client(self.srv.port)
        c.send("ping")
        self.assertRegex(c.caps + " ", r" projo ")
        c.close()
        self.srv.proj = None
        c = P.T.Client(self.srv.port)
        c.send("ping")
        self.assertNotRegex(c.caps + " ", r" projo ")
        c.close()

    def test_order_over_the_wire_diff_lines_before_projd_and_to_all_connections(self):
        st = self.store
        ids = [st.new(P.b(n))[1] for n in "ABC"]
        a = self.client()
        o = self.client(other=True)
        self.settle(a)
        self.settle(o)
        v = st.ver
        line = "order %d %s" % (v, ",".join([ids[2], ids[0], ids[1]]))
        self.assertEqual(self.cmd(a, 5, line), "projd 5 ok")
        pjs = [self.parse_pj(x) for x in self.lines_of(a, "pj ") if x.endswith(" %d" % (v + 1))]
        self.assertEqual(sorted((p["id"], p["order"]) for p in pjs), sorted([(ids[2], 0), (ids[0], 1), (ids[1], 2)]))
        self.wait(o, lambda x: x.startswith("pj %s 0 " % ids[2]))
        self.assertEqual(self.cmd(a, 6, "order %d %s" % (v, ",".join(ids))), "projd 6 stale %d" % (v + 1))
        self.assertEqual(self.cmd(a, 7, "order %d %s" % (v + 1, ",".join(ids[:2]))), "projd 7 bad")


class AgyCtxTest(unittest.TestCase):
    """11: Antigravity の使った量（transcript.jsonl の PLANNER_RESPONSE の入力量）。ウィンドウは分からない＝None。"""

    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        self.sid = "93b6b1b5-45a2-4797-8cd1-41058c122c8e"
        self.brain = os.path.join(self.dir.name, "antigravity-cli", "brain", self.sid)
        logs = os.path.join(self.brain, ".system_generated", "logs")
        os.makedirs(logs)
        self.tp = os.path.join(logs, "transcript.jsonl")
        steps = [{"step_index": 1, "source": "MODEL", "type": "PLANNER_RESPONSE", "input_tokens": 16079, "cache_read_tokens": 0, "output_tokens": 226},
                 {"step_index": 2, "source": "USER_EXPLICIT", "type": "USER_INPUT", "input_tokens": 999999},
                 {"step_index": 3, "source": "MODEL", "type": "PLANNER_RESPONSE", "input_tokens": 4340, "cache_read_tokens": 16080, "output_tokens": 76592}]
        with open(self.tp, "w", encoding="utf-8") as f:
            f.write("".join(json.dumps(x) + "\n" for x in steps))

    def test_side_kind_covers_antigravity(self):
        self.assertEqual(pr.side_kind({"agent": "gcli"}), "agyrec")
        self.assertEqual(pr.side_kind({"src": "gemini", "lid": "local_x"}), "agyrec")
        self.assertEqual(pr.side_kind({"agent": "ccli"}), "claude")
        self.assertEqual(pr.side_kind({"src": "codex"}), "cxrec")
        self.assertIsNone(pr.side_kind({"src": "orca-unknown"}))
        self.assertEqual(pr.cap_side("gcli"), ["ctx"])

    def test_tail_reads_the_last_planner_response_without_a_window(self):
        t = pr.SideTail(self.tp, "agyrec")
        while t.pos is None or t.pos < os.path.getsize(self.tp):
            t.poll()
        self.assertEqual(t.ctx, (4340 + 16080, None))
        self.assertEqual(pr.side_ctx_body("local_" + self.sid, t.ctx), "ctx local_%s 20420 -" % self.sid)
        with open(self.tp, "a", encoding="utf-8") as f:
            f.write(json.dumps({"step_index": 4, "source": "MODEL", "type": "PLANNER_RESPONSE", "input_tokens": 11078, "cache_read_tokens": 85957}) + "\n")
        t.poll()
        self.assertEqual(t.ctx, (11078 + 85957, None))

    def tell(self, side_on):
        cv = {"side_on": side_on, "started": True, "lid": "local_" + self.sid, "gen": 1, "path": None, "side": None,
              "scard": {"lid": "local_" + self.sid, "src": "gemini", "file": self.tp}}
        sent = []
        pr.Server._tell_side(types.SimpleNamespace(agents=None), sent.append, cv)
        return [x for x in sent if x.startswith("ctx ")]

    def answer(self, model):
        with open(self.tp, "a", encoding="utf-8") as f:
            f.write(json.dumps({"step_index": 9, "source": "MODEL", "type": "PLANNER_RESPONSE", "model": model, "input_tokens": 1000, "cache_read_tokens": 2000}) + "\n")

    def test_the_window_is_estimated_only_for_models_in_the_table(self):
        lid = "local_" + self.sid
        self.assertEqual(self.tell(2), ["ctx %s 20420 - -" % lid], "model が無い記録は今まで通り窓なし")
        for model in ("gemini-4-neon", "gemini-4-neon-high", "gemini-4-neon-xhigh", "gemini-helium-medium"):
            self.answer(model)
            self.assertEqual(self.tell(2), ["ctx %s 3000 512000 e" % lid], model)
            self.assertEqual(self.tell(1), ["ctx %s 3000 -" % lid], "side 1 の接続へは推定を送らない")
        for model in ("gemini-4-carbon-high", "gemini-4-hydrogen-tiered-high", "claude-opus-5-5-medium", "gemini-pro-orchestrator-neon",
                      "gemini-4-neon-high-x", "x-gemini-4-neon", "", None, 5):
            self.answer(model)
            self.assertEqual(self.tell(2), ["ctx %s 3000 - -" % lid], repr(model))

    def test_transcript_path_from_card_file_and_from_live_card(self):
        card = {"lid": "local_" + self.sid, "src": "gemini", "file": os.path.join(self.dir.name, "antigravity-cli", "conversations", self.sid + ".db")}
        os.makedirs(os.path.dirname(card["file"]))
        with open(card["file"], "w") as f:
            f.write("x")
        self.assertEqual(os.path.normpath(pr.agy_transcript_path(card)), os.path.normpath(self.tp))
        self.assertIsNone(pr.agy_transcript_path({"lid": "local_00000000-0000-4000-8000-000000000000", "src": "gemini", "file": "x"}))
        self.assertIsNone(pr.agy_transcript_path(None))


class CodexRecordCtxTest(unittest.TestCase):
    """サーバーが使用量を持たない Codex の会話（借りた直後・サーバーの起こし直しの後）は、Codex の記録の最後の token_count を送る。"""

    TID = "44444444-4444-4444-8444-444444444444"

    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        self.rec = os.path.join(self.dir.name, "rollout.jsonl")
        with open(self.rec, "w", encoding="utf-8") as f:
            f.write(json.dumps({"type": "event_msg", "payload": {"type": "token_count", "info": {"last_token_usage": {"total_tokens": 1234}, "model_context_window": 258400}}}) + "\n")
        self.agents = pr.Agents(root=os.path.join(self.dir.name, "agents"), which=lambda k: None, runner=lambda *a, **k: None)

    def tell(self, card, codex=None, path=None):
        cv = {"side_on": 2, "started": True, "lid": "local_" + self.TID, "gen": 1, "path": path, "side": None, "scard": card}
        sent = []
        ns = types.SimpleNamespace(agents=self.agents, codex=codex)
        ns._side_codex_record = types.MethodType(pr.Server._side_codex_record, ns)
        pr.Server._tell_side(ns, sent.append, cv)
        return [x for x in sent if x.startswith("ctx ")]

    def test_borrowed_and_started_conversations_read_the_record(self):
        want = ["ctx local_%s 1234 258400 x" % self.TID]
        self.assertEqual(self.tell({"agent": "xcli", "tid": self.TID, "cxres": True}, path=self.rec), want)
        asked = []
        codex = types.SimpleNamespace(_rollout=lambda tid: asked.append(tid) or self.rec)
        self.assertEqual(self.tell({"agent": "xcli", "tid": self.TID, "cxid": "c1"}, codex=codex, path="x"), want)
        self.assertEqual(asked, ["c1"])
        self.assertEqual(self.tell({"agent": "xcli", "tid": self.TID}, codex=codex, path=self.rec), [], "番号も借りた印も無ければ読まない")
        self.assertEqual(self.tell({"agent": "xcli", "tid": self.TID, "cxid": "c1"}, path=self.rec), [], "Codex の係が無ければ読まない")
        self.agents.side_usage(self.TID, 77, 1000)
        self.assertEqual(self.tell({"agent": "xcli", "tid": self.TID, "cxres": True}, path=self.rec), ["ctx local_%s 77 1000 x" % self.TID], "生きた値が先")

    def test_the_card_of_a_started_conversation_leads_to_its_record(self):
        """サーバーが起こした会話のカード（Agents.cards が作る）から、Codex の会話の番号で記録を引いて送る。"""
        thread = "55555555-ABCD-4555-8555-555555555555"
        os.makedirs(self.agents.root, exist_ok=True)
        with open(os.path.join(self.agents.root, self.TID + ".jsonl"), "w", encoding="utf-8") as f:
            f.write("")
        self.agents.threads[self.TID] = {"kind": "xcli", "title": "直す仕事", "last": 1, "resume": thread}
        card = next(c for c in self.agents.cards() if c["tid"] == self.TID)
        asked = []
        codex = types.SimpleNamespace(_rollout=lambda tid: asked.append(tid) or self.rec)
        self.assertEqual(self.tell(card, codex=codex), ["ctx local_%s 1234 258400 x" % self.TID])
        self.assertEqual(asked, [thread.lower()])


class CtxExtTest(T.SideBar1772Test):
    """11: 「side 2」の接続へ ctx の広い形（ウィンドウの確かさ x・e・-・圧縮後の不明）。side 1 の接続へは今までの形のまま。"""

    def watch2(self, c, lid, v="10"):
        c.send("ping")
        self.assertTrue(c.send("sessions " + v).startswith("ok "))
        self.assertTrue(c.send("side 2").startswith("ok "))
        self.assertTrue(c.send("watch " + lid).startswith("ok "))

    def test_caps_and_side_two(self):
        c = T.Client(self.srv.port)
        c.send("ping")
        self.assertRegex(c.caps + " ", r" ctxu ")
        c.close()
        self.assertEqual(pr.check_args("side", ["2"]), (2,))
        self.assertEqual(pr.check_args("side", ["1"]), (True,))
        self.assertEqual(pr.side_ctx_body("local_x", (10, None), True), "ctx local_x 10 - -")
        self.assertEqual(pr.side_ctx_body("local_x", (10, 200000), True, "e"), "ctx local_x 10 200000 e")
        self.assertEqual(pr.side_ctx_body("local_x", None, True), "ctx local_x - - -")
        self.assertEqual(pr.side_ctx_body("local_x", (10, 200000)), "ctx local_x 10 200000")

    def test_claude_record_window_is_an_estimate_and_compaction_makes_it_unknown(self):
        self.write(self.pa, T.side_asst([{"type": "text", "text": "x"}], usage={"input_tokens": 1234}))
        new = T.Client(self.srv.port)
        self.watch2(new, self.A)
        self.until(new, lambda x: x == "ctx %s 1234 200000 e" % self.A)
        self.write(self.pa, json.dumps({"type": "system", "subtype": "compact_boundary", "timestamp": T.SIDE_TS}) + "\n")
        self.until(new, lambda x: x == "ctx %s - - -" % self.A)
        self.write(self.pa, T.side_asst([{"type": "text", "text": "y"}], usage={"input_tokens": 99}))
        self.until(new, lambda x: x == "ctx %s 99 200000 e" % self.A)
        self.write(self.pa, T.side_asst([{"type": "text", "text": "z"}], model="claude-fable-5-2[1m]", usage={"input_tokens": 5}))
        self.until(new, lambda x: x == "ctx %s 5 1000000 e" % self.A)
        new.close()

    def test_old_form_connection_never_gets_the_unknown_line(self):
        self.write(self.pa, T.side_asst([{"type": "text", "text": "x"}], usage={"input_tokens": 1234}))
        old = T.Client(self.srv.port)
        self.watch(old, self.A)
        self.until(old, lambda x: x == "ctx %s 1234 -" % self.A)
        self.write(self.pa, json.dumps({"type": "system", "subtype": "compact_boundary", "timestamp": T.SIDE_TS}) + "\n")
        self.settle(old)
        self.assertEqual(self.lines(old, "ctx "), ["ctx %s 1234 -" % self.A], "広い形を言わない接続へは不明の行を送らない")
        self.write(self.pa, T.side_asst([{"type": "text", "text": "y"}], usage={"input_tokens": 99}))
        self.until(old, lambda x: x == "ctx %s 99 -" % self.A)
        old.close()


class CtxAgentsTest(unittest.TestCase):
    """11: サーバーが握る会話の使った量・ウィンドウ（Codex の通知・ACP の usage_update・Claude の CLI の get_context_usage）の覚え方。"""

    def ag(self):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        return pr.Agents(root=os.path.join(d.name, "agents"), which=lambda k: None, runner=lambda *a, **k: None)

    def test_window_is_kept_when_the_next_update_has_none_and_compaction_keeps_the_window(self):
        ag = self.ag()
        ag.side_usage("t1", 100, 200000)
        ag.side_usage("t1", 150, None)   # ACP の size が 0・無い＝前のウィンドウを保つ
        self.assertEqual(ag.side_view("t1")["usage"], (150, 200000))
        ag.side_usage("t1", None, None)   # 圧縮の直後＝使った量は不明・ウィンドウは残す
        self.assertEqual(ag.side_view("t1")["usage"], (None, 200000))
        ag.side_usage("t1", 20, 100000)
        self.assertEqual(ag.side_view("t1")["usage"], (20, 100000))

    def test_claude_cli_window_from_get_context_usage(self):
        ag = self.ag()
        self.assertIsNone(ag.side_view("t2").get("window"))
        for bad in (None, 0, -5, True, "x"):
            ag.side_window_set("t2", bad)
        self.assertIsNone(ag.side_view("t2").get("window"))
        ag.side_window_set("t2", 1000000)
        self.assertEqual(ag.side_view("t2")["window"], 1000000)

    def test_live_claude_reads_the_context_reply(self):
        ag = self.ag()
        lc = pr.LiveClaude.__new__(pr.LiveClaude)
        lc.ag, lc.tid, lc.sug_on = ag, "t3", False
        lc.on({"type": "control_response", "response": {"subtype": "success", "request_id": "cu123", "response": {"totalTokens": 41169, "maxTokens": 1000000, "rawMaxTokens": 1000000, "percentage": 4}}})
        self.assertEqual(ag.side_view("t3")["window"], 1000000)
        lc.on({"type": "control_response", "response": {"subtype": "error", "request_id": "cu124", "error": "x"}})
        self.assertEqual(ag.side_view("t3")["window"], 1000000, "断られた答えは変えない")


# ---- 9: 選ぶ形の問いのカード（サーバーが起こす Claude の CLI の会話＝stream-json の can_use_tool の AskUserQuestion）

class LiveClaudeAskTest(unittest.TestCase):
    ASK = {"questions": [{"question": "好きな果物は？", "header": "果物", "multiSelect": False,
                          "options": [{"label": "りんご", "description": "赤い"}, {"label": "みかん", "description": "橙"}]}]}

    def live(self, asks):
        import types
        ag = types.SimpleNamespace(lock=threading.RLock(), mono=time.monotonic, asks=asks)
        lc = pr.LiveClaude.__new__(pr.LiveClaude)
        lc.ag, lc.tid, lc.asked, lc.perms, lc.used, lc.moved = ag, "0123abcd-0000-4000-8000-000000000001", None, collections.OrderedDict(), 0, 0
        lc.sent = []
        lc._write = lc.sent.append
        return lc

    def test_question_becomes_a_card_and_the_answer_goes_back_as_updated_input(self):
        asks = pr.CliAsks()
        lc = self.live(asks)
        lc.on({"type": "control_request", "request_id": "q1", "request": {"subtype": "can_use_tool", "tool_name": "AskUserQuestion", "input": self.ASK}})
        self.assertEqual(lc.sent, [], "札を出しただけ（まだ答えない）")
        cards = asks.cards()
        self.assertEqual((len(cards), cards[0]["options"], cards[0]["lid"]), (1, ["りんご", "みかん"], "local_" + lc.tid))
        self.assertEqual(asks.answer(cards[0]["id"], 1, "みかん"), "ok")
        r = lc.sent[0]["response"]
        self.assertEqual((r["request_id"], r["response"]["behavior"]), ("q1", "allow"))
        self.assertEqual(r["response"]["updatedInput"]["answers"], {"好きな果物は？": "みかん"})
        self.assertEqual(asks.cards(), [])

    def test_unanswerable_shapes_and_no_card_system_deny_as_before(self):
        asks = pr.CliAsks()
        lc = self.live(asks)
        lc.on({"type": "control_request", "request_id": "q2", "request": {"subtype": "can_use_tool", "tool_name": "AskUserQuestion", "input": {"questions": []}}})
        self.assertEqual(lc.sent[0]["response"]["response"]["behavior"], "deny")
        lc2 = self.live(None)
        lc2.on({"type": "control_request", "request_id": "q3", "request": {"subtype": "can_use_tool", "tool_name": "AskUserQuestion", "input": self.ASK}})
        self.assertEqual(lc2.sent[0]["response"]["response"]["behavior"], "deny")

    def test_argv_lets_the_tool_through_only_with_a_card_system(self):
        for asks, want in ((pr.CliAsks(), ""), (None, "AskUserQuestion")):
            lc = self.live(asks)
            lc.perm, lc.model, lc.effort, lc.resume = "ask", "-", "-", None
            argv = lc.argv("C:/bin/claude")
            self.assertEqual(argv[argv.index("--disallowedTools") + 1], want)


for _n in [n for n in dir(T.SideBar1772Test) if n.startswith("test") and n not in vars(CtxExtTest)]:
    setattr(CtxExtTest, _n, None)


# ---- 8: 昇格しているサーバーで「自動」の会話の子だけ普段の権限に落として起こす

class Elev189Test(T.LiveCliOptsTest):
    """昇格中でも、落として起こせる間（lower_spawn_ok）は表・cap・照らしに auto が出る。「自動」の会話の子だけ popen_lowered で起こす・
    落とせなければ始めずに訳 deelev（昇格のまま起こさない・ask へ黙って落とさない）。昇格していなければ今まで通り（popen_lowered は使わない）。"""

    def setUp(self):
        super().setUp()
        self.lowered = []
        real = self.ag.popen

        def low(argv, cwd=None, env=None):
            self.lowered.append((list(argv), cwd))
            return real(argv, cwd=cwd, env=env)
        self.ag.popen_lowered = low
        self.low_ok = True
        self.elev = True
        for p in (mock.patch.object(pr, "self_elevated", lambda: self.elev), mock.patch.object(pr, "lower_spawn_ok", lambda fresh=False: self.low_ok)):
            p.start()
            self.addCleanup(p.stop)

    def free_slots(self):
        for tid in list(self.ag.live):
            self.ag.live[tid].close()
            self.ag.live.pop(tid, None)

    def test_perms_follow_the_pre_check(self):
        self.assertEqual(pr.opts_perms_now(["ask", "auto", "plan"]), ["ask", "auto", "plan"], "落として起こせる")
        self.assertEqual(pr.opts_empty("xcli")["perms"], ["ask", "auto"])
        self.low_ok = False
        self.assertEqual(pr.opts_perms_now(["ask", "auto", "plan"]), ["ask", "plan"], "落とせない")
        self.assertEqual(self.ag._opts_resolve("ccli", "-", "-", "auto")[2], "ask")
        self.low_ok = True
        self.assertEqual(self.ag._opts_resolve("ccli", "-", "-", "auto")[2], "auto")
        self.assertEqual(dict(pr.cap_values("ccli", self.ag))["perm"], "ask,auto,plan")
        self.assertEqual(dict(pr.cap_values("xcli", self.ag))["perm"], "ask,auto")
        self.elev = False
        self.low_ok = False
        self.assertEqual(pr.opts_perms_now(["ask", "auto", "plan"]), ["ask", "auto", "plan"], "昇格していなければ事前の確かめは関係ない")

    def test_auto_child_is_lowered_and_others_are_not(self):
        c = T.Client(self.srv.port)
        c.send("ping")
        self.wait_table("ccli")
        self.wait_table("xcli")
        self.new2(c, "ccli", "-", "-", "auto")
        self.assertEqual(len(self.lowered), 1)
        self.assertEqual(os.path.basename(self.lowered[0][0][0]), "claude")
        self.free_slots()
        self.new2(c, "ccli", "-", "-", "plan")
        self.new2(c, "xcli", "-", "-", "ask")
        self.assertEqual(len(self.lowered), 1, "ask・plan の会話の子は落とす道を通らない（今のまま）")
        self.free_slots()
        self.elev = False
        self.new2(c, "xcli", "-", "-", "auto")
        self.assertEqual(len(self.lowered), 1, "昇格していなければ今まで通りの道")
        c.close()

    def test_cannot_lower_refuses_without_starting(self):
        c = T.Client(self.srv.port)
        c.send("ping")
        self.wait_table("ccli")
        self.low_ok = False
        self.new2(c, "ccli", "-", "-", "auto", want="deelev")   # 表から auto が消えていても、始める時の確かめが先＝訳は deelev
        self.assertEqual((self.lowered, self.live_argv(), self.ag.threads), ([], [], {}), "昇格のまま起こさない・何も残さない")
        c.close()

    def test_spawn_failure_returns_deelev_and_leaves_nothing(self):
        c = T.Client(self.srv.port)
        c.send("ping")
        self.wait_table("ccli")

        def low(argv, cwd=None, env=None):
            raise pr.TermSpawnError("deelev", "admins")
        self.ag.popen_lowered = low
        self.new2(c, "ccli", "-", "-", "auto", want="deelev")
        self.assertEqual((self.live_argv(), self.ag.threads), ([], {}))

        def low2(argv, cwd=None, env=None):
            raise pr.TermSpawnError("fail", "create")
        self.ag.popen_lowered = low2
        self.new2(c, "ccli", "-", "-", "auto", want="error")
        c.close()

    def test_real_popen_without_a_custom_popen_has_the_lowered_road(self):
        ag = pr.Agents(root=os.path.join(self.dir.name, "ag2"), which=lambda k: None, runner=lambda *a, **k: None)
        self.assertIs(ag.popen_lowered, pr.live_popen_lowered)
        ag2 = pr.Agents(root=os.path.join(self.dir.name, "ag3"), which=lambda k: None, runner=lambda *a, **k: None, popen=lambda *a, **k: None)
        self.assertIsNone(ag2.popen_lowered)


for _n in [n for n in dir(T.LiveCliOptsTest) if n.startswith("test") and n not in vars(Elev189Test)]:
    setattr(Elev189Test, _n, None)   # 土台の試験は二度回さない


@unittest.skipUnless(sys.platform == "win32", "Windows だけ")
class LoweredPopenRealTest(unittest.TestCase):
    """実機: explorer の親・ジョブ・標準エラーは NUL・管の終わりが届く・wait の時間切れ・kill。昇格していないサーバーでも同じ道を通る（昇格の確かめは実機の手の確かめ）。"""

    def setUp(self):
        if not pr.lower_spawn_ok(True):
            self.skipTest("explorer を親にできない")

    def test_round_trip_stderr_null_wait_timeout_and_kill(self):
        child = "import sys\nfor ln in sys.stdin:\n    print('echo:'+ln.strip(), flush=True)\n    sys.stderr.write('ERR\\n'); sys.stderr.flush()\n    if ln.strip()=='bye': break\n"
        p = pr.live_popen_lowered([sys.executable, "-c", child], cwd=os.getcwd(), env=dict(os.environ))
        self.assertIsNone(p.poll())
        p.stdin.write(b"hello\n")
        p.stdin.flush()
        self.assertEqual(p.stdout.readline().strip(), b"echo:hello")
        p.stdin.write(b"bye\n")
        p.stdin.flush()
        self.assertEqual(p.stdout.read().strip(), b"echo:bye", "標準エラー（ERR）は混ざらない・終わりが届く")
        self.assertEqual(p.wait(10), 0)
        self.assertEqual((p.returncode, p.poll(), p.wait(1)), (0, 0, 0))
        for f in (p.stdout, p.stdin):
            f.close()
        q = pr.live_popen_lowered([sys.executable, "-c", "import time; time.sleep(60)"], cwd=os.getcwd(), env=dict(os.environ))
        with self.assertRaises(subprocess.TimeoutExpired):
            q.wait(0.3)
        q.kill()
        self.assertIsNotNone(q.wait(10))
        for f in (q.stdout, q.stdin):
            f.close()



class FakeDaemonApi:
    """bg_daemon_check の試験用の偽の _TermApi（claude_daemons の答えだけ）。"""

    def __init__(self, got):
        self.got = got

    def claude_daemons(self):
        if isinstance(self.got, Exception):
            raise self.got
        return self.got


class DaemonCheckTest(unittest.TestCase):
    """裏の会話の daemon（claude.exe daemon run）の権限の確かめ。ok だけが「自動を受けてよい」。"""

    def check(self, got):
        with mock.patch.dict(pr._TERM_API, {"api": FakeDaemonApi(got)}), mock.patch.object(pr, "IS_WIN", True):
            return pr.bg_daemon_check(True)[0]

    def test_daemon_line(self):
        for line, want in (('C:\\Users\\u\\.local\\bin\\claude.exe daemon run --origin transient --spawned-by "{}"', True),
                           ('"C:\\Program Files\\x\\claude.exe" daemon run', True),
                           ("claude daemon run", True),
                           ("C:\\bin\\claude.exe --bg-pty-host \\\\.\\pipe\\cc-daemon-x 200 50 -- claude.exe", False),
                           ("C:\\bin\\claude.exe agents --json", False), ("claude.exe daemon status", False), ("", False), (None, False)):
            self.assertEqual(pr.claude_daemon_line(line), want, line)

    def test_words(self):
        self.assertEqual(self.check({"daemons": [(1, True, "ok"), (2, True, "ok")], "unreadable": 0}), "ok")
        self.assertEqual(self.check({"daemons": [], "unreadable": 0}), "none", "見つからない＝出さない")
        self.assertEqual(self.check({"daemons": [(1, True, "ok"), (2, False, "elevated")], "unreadable": 0}), "high")
        self.assertEqual(self.check({"daemons": [(1, False, "integrity")], "unreadable": 3}), "high", "高い物があれば読めない物があっても high")
        self.assertEqual(self.check({"daemons": [(1, True, "ok")], "unreadable": 1}), "unknown", "命令行を読めない claude.exe がある＝確かめられない")
        self.assertEqual(self.check(None), "unknown", "処理の一覧が作れない")
        self.assertEqual(self.check(RuntimeError("x")), "unknown", "確かめの失敗は出さない側")

    def test_cache_and_fresh(self):
        api = FakeDaemonApi({"daemons": [(1, True, "ok")], "unreadable": 0})
        with mock.patch.dict(pr._TERM_API, {"api": api}), mock.patch.object(pr, "IS_WIN", True):
            self.assertEqual(pr.bg_daemon_check(True)[0], "ok")
            api.got = {"daemons": [(1, False, "elevated")], "unreadable": 0}
            self.assertEqual(pr.bg_daemon_check()[0], "ok", "覚えを使う")
            self.assertEqual(pr.bg_daemon_check(True)[0], "high", "fresh は確かめ直す")

    @unittest.skipUnless(sys.platform == "win32", "Windows だけ")
    def test_real_daemons_read_without_error(self):
        """実機: 今動いている daemon（あれば）の権限を読めて、昇格していないサーバーの下の物は ok になる（daemon が無い台は none・読めない物があれば unknown）。"""
        got = pr._TermApi().claude_daemons()
        self.assertIsNotNone(got)
        for pid, good, why in got["daemons"]:
            self.assertIsInstance(pid, int)
            self.assertEqual(why in ("ok", "integrity", "elevated", "admins", "unreadable"), True)


class AutoBlockedBgTest(unittest.TestCase):
    """3 か所（opts_perms_now・_opts_resolve・live_check／cap の perm）が bg（裏の会話の道）で daemon の確かめに揃う。昇格していなければ今のまま。"""

    def setUp(self):
        self.elev, self.low, self.word = True, True, "ok"
        for pt in (mock.patch.object(pr, "self_elevated", lambda: self.elev), mock.patch.object(pr, "lower_spawn_ok", lambda fresh=False: self.low),
                   mock.patch.object(pr, "bg_daemon_check", lambda fresh=False: (self.word, ""))):
            pt.start()
            self.addCleanup(pt.stop)

    def test_perms_now(self):
        ap = ["ask", "auto", "plan"]
        self.assertEqual(pr.opts_perms_now(ap, True), ap)
        for w in ("none", "high", "unknown"):
            self.word = w
            self.assertEqual(pr.opts_perms_now(ap, True), ["ask", "plan"], w)
            self.assertEqual(pr.opts_perms_now(ap, False), ap, "裏の会話の道でなければ daemon は関係ない")
            self.assertEqual(pr.opts_empty("ccli", True)["perms"], ["ask", "plan"])
        self.elev = False
        self.assertEqual(pr.opts_perms_now(ap, True), ap, "昇格していなければ今のまま")

    def test_agents_follow_the_route(self):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        ag = pr.Agents(root=os.path.join(d.name, "a"), which=lambda k: None, runner=lambda *a, **k: None)
        self.word = "high"
        self.assertEqual(ag.opts_perms("ccli"), ["ask", "auto", "plan"], "bg_new が無い＝裏の会話の道ではない")
        ag.bg_new = lambda: True
        self.assertEqual(ag.opts_perms("ccli"), ["ask", "plan"])
        self.assertEqual(ag.opts_perms("xcli"), ["ask", "auto"], "Claude 以外は daemon と関係ない")
        self.assertEqual(ag.opts_get("ccli")["perms"], ["ask", "plan"])
        self.assertEqual(dict(pr.cap_values("ccli", ag))["perm"], "ask,plan")
        self.assertEqual(ag._opts_resolve("ccli", "-", "-", "auto")[2], "auto", "起こし直す受け口の子（stream-json）は daemon と関係ない")
        ag.bg_new = lambda: (_ for _ in ()).throw(RuntimeError("x"))
        self.assertEqual(ag.opts_perms("ccli"), ["ask", "plan"], "分からない＝出さない側")

    def test_live_check(self):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        before = set(threading.enumerate())
        ag = pr.Agents(root=os.path.join(d.name, "a"), which=lambda k: CLAUDE, runner=lambda *a, **k: None, popen=lambda *a, **k: None)
        # live_check は選択肢の表作りのスレッドを起こし、置き場へ書く＝止めて終わりを待ってから置き場を消す（後に足した物から走る）
        self.addCleanup(T.join_new_threads, self, before)
        self.addCleanup(ag.live_close_all)
        ag.bg_new = lambda: False
        opt = ("-", "-", "auto")
        self.word = "high"
        self.assertEqual(ag.live_check("ccli", d.name, "x", opt, bg=True), "deelev")
        self.assertIsNone(ag.live_check("ccli", d.name, "x", opt), "裏の会話の道でなければ daemon は見ない")
        self.word = "ok"
        self.assertIsNone(ag.live_check("ccli", d.name, "x", opt, bg=True))
        self.word = "none"
        self.assertEqual(ag.live_check("ccli", d.name, "x", opt, bg=True), "deelev")
        self.assertIsNone(ag.live_check("ccli", d.name, "x", ("-", "-", "ask"), bg=True), "ask・plan は daemon の権限と関係ない")
        self.elev = False
        self.assertIsNone(ag.live_check("ccli", d.name, "x", opt, bg=True), "昇格していなければ今のまま")


class BgDaemonServerTest(B.BgServerTest):
    """裏の会話の道で perm=auto を受ける前（deelev で断る）と、起こした後（高ければ止めて deelev）の daemon の確かめ。"""
    locals().update({n: None for n in dir(B.BgServerTest) if n.startswith("test_")})   # 土台の試験は回さない

    def setUp(self):
        super().setUp()
        self.fresh = []
        self.words = ["ok"]
        self.elev = True
        self.stopped = []

        def check(fresh=False):
            if fresh:
                self.fresh.append(1)
                return (self.words[min(len(self.fresh), len(self.words)) - 1], "")
            return (self.words[0], "")
        for pt in (mock.patch.object(pr, "self_elevated", lambda: self.elev), mock.patch.object(pr, "lower_spawn_ok", lambda fresh=False: True),
                   mock.patch.object(pr, "bg_daemon_check", check)):
            pt.start()
            self.addCleanup(pt.stop)
        self.srv._cli_bg_stop = lambda short: self.stopped.append(short) or True

    def new_auto(self, c, perm="auto"):
        c.conv = []
        self.assertTrue(c.send("cli new2 ccli %s - - %s %s" % (pr.label_b64(self.work), perm, pr.label_b64("やって"))).startswith("ok "))
        return self.until(c, lambda x: x.startswith("cli newed ccli "), sec=5)

    def test_started_when_daemon_is_normal(self):
        c = T.Client(self.srv.port)
        c.send("ping")
        self.assertEqual(self.new_auto(c), "cli newed ccli local_%s ok" % B.S6)
        self.assertEqual(len(self.fresh), 3, "照らし・起こす直前・起こした後に 1 回ずつ確かめる")
        self.assertEqual(self.stopped, [])
        c.close()

    def test_refused_before_starting_when_daemon_is_not_normal(self):
        c = T.Client(self.srv.port)
        c.send("ping")
        self.words = ["high"]
        self.assertEqual(self.new_auto(c), "cli newed ccli - deelev")
        self.assertEqual((self.launch.calls, self.stopped), ([], []), "起こさない")
        c.close()

    def test_stopped_when_daemon_turns_out_high_after_starting(self):
        c = T.Client(self.srv.port)
        c.send("ping")
        self.words = ["ok", "ok", "high"]   # 照らしも起こす直前も ok・起こした後に高い daemon があった
        self.assertEqual(self.new_auto(c), "cli newed ccli - deelev")
        self.assertEqual(len(self.launch.calls), 1)
        self.assertEqual(self.stopped, ["66666666"], "その会話を止める")
        self.assertTrue(self.srv.cli_bg_lock.acquire(blocking=False), "錠は戻す")
        self.srv.cli_bg_lock.release()
        c.close()

    def test_ask_and_not_elevated_do_not_check(self):
        c = T.Client(self.srv.port)
        c.send("ping")
        self.words = ["high"]
        self.assertEqual(self.new_auto(c, "ask"), "cli newed ccli local_%s ok" % B.S6)
        self.assertEqual(self.fresh, [])
        self.elev = False
        self.assertEqual(self.new_auto(c), "cli newed ccli local_%s ok" % B.S6)
        self.assertEqual((self.fresh, self.stopped), ([], []))
        c.close()


class ClaudeRunTest(unittest.TestCase):
    """昇格している間は、サーバーが打つ claude の短い命令（claude agents --json）も普段の権限に落として打つ。落とせなければ打たない。"""

    def test_elevated_goes_through_the_lowered_road(self):
        calls = []

        def fake(argv, input=None, timeout=None, cwd=None, env=None):
            calls.append((list(argv), input, timeout))
            return types.SimpleNamespace(returncode=0, stdout=b"[]", stderr=b"")
        with mock.patch.object(pr, "self_elevated", lambda: True), mock.patch.object(pr, "_lowered_capture", fake), \
                mock.patch.object(pr, "agent_run", lambda *a, **k: self.fail("昇格のまま打たない")), mock.patch.object(pr, "IS_WIN", True):
            r = pr.claude_run(["claude", "agents", "--json"], input=b"", capture_output=True, timeout=10, env={})
        self.assertEqual((r.stdout, calls), (b"[]", [(["claude", "agents", "--json"], b"", 10)]))

    def test_cannot_lower_means_not_run(self):
        def boom(*a, **k):
            raise pr.TermSpawnError("deelev", "no-shell")
        with mock.patch.object(pr, "self_elevated", lambda: True), mock.patch.object(pr, "_lowered_capture", boom), \
                mock.patch.object(pr, "agent_run", lambda *a, **k: self.fail("昇格のまま打たない")), mock.patch.object(pr, "IS_WIN", True):
            with self.assertRaises(OSError):
                pr.claude_run(["claude", "agents", "--json"], input=b"", timeout=10)
            d = tempfile.TemporaryDirectory()
            self.addCleanup(d.cleanup)
            cards = pr.CliCards(root=d.name, which=lambda k: CLAUDE, clock=lambda: 10 ** 9, mono=lambda: 10 ** 6)
            self.assertEqual(cards._running(), {}, "打てない＝引けない（空）")

    def test_not_elevated_is_the_plain_road(self):
        seen = []
        with mock.patch.object(pr, "self_elevated", lambda: False), mock.patch.object(pr, "_lowered_capture", lambda *a, **k: self.fail("昇格していない")), \
                mock.patch.object(pr, "agent_run", lambda argv, **k: seen.append(argv) or "plain"):
            self.assertEqual(pr.claude_run(["claude", "agents", "--json"], input=b""), "plain")
        self.assertEqual(seen, [["claude", "agents", "--json"]])

    def test_default_runners_are_claude_run(self):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        self.assertIs(pr.CliCards(root=d.name).runner, pr.claude_run)
        self.assertIs(pr.CliAllCards(root=d.name).runner, pr.claude_run)
        f = lambda *a, **k: None   # noqa: E731
        self.assertIs(pr.CliAllCards(root=d.name, runner=f).runner, f)

    @unittest.skipUnless(sys.platform == "win32", "Windows だけ")
    def test_real_lowered_capture(self):
        if not pr.lower_spawn_ok(True):
            self.skipTest("explorer を親にできない")
        r = pr._lowered_capture([sys.executable, "-c", "import sys; sys.stdout.write(sys.stdin.read()[::-1]); sys.stderr.write('E')"], input=b"abc", timeout=30)
        self.assertEqual((r.returncode, r.stdout.strip(), r.stderr), (0, b"cba", b""))
        t0 = time.monotonic()
        with self.assertRaises(subprocess.TimeoutExpired):
            pr._lowered_capture([sys.executable, "-c", "import time; time.sleep(60)"], input=b"", timeout=1)
        self.assertLess(time.monotonic() - t0, 15)


class DenySelfWriteTest(unittest.TestCase):
    """小6: 普段の権限の「自動」の子が、後で昇格した「毎回聞く」の子に読ませる Claude の設定・フックを書き換える横の道を塞ぐ。
    ただし聞かずに動く「自動」の会話の --settings にだけ入れる（毎回聞く・計画の会話で 利用者 が手でフックを直す正当な作業は止めない）。"""
    RULES = ("Bash(* > */.claude/hooks/*)", "Bash(* >> */.claude/settings*)", "Bash(cp * */.claude/hooks/*)", "Bash(tee * */.claude/hooks/*)",
             "PowerShell(* > */.claude/hooks/*)", "PowerShell(Set-Content * */.claude/hooks/*)", "PowerShell(Out-File * */.claude/settings*)",
             "PowerShell(Copy-Item * *\\.claude\\hooks\\*)", "Bash(mv * *\\.claude\\settings*)", "Edit(~/.claude/hooks/**)", "Write(~/.claude/hooks/**)")

    def test_constants_are_separate_from_the_old_lists(self):
        for t in ("Edit", "Write"):
            self.assertIn("%s(~/.claude/hooks/**)" % t, pr.LIVE_DENY_AUTO_EDIT)
            self.assertNotIn("%s(~/.claude/hooks/**)" % t, pr.LIVE_DENY_EDIT, "前からの Edit・Write の禁止（settings*.json）は今のまま・hooks は auto だけ")
            self.assertIn("%s(~/.claude/settings*.json)" % t, pr.LIVE_DENY_EDIT, "settings*.json の禁止は全部の会話に")
        self.assertFalse([x for x in pr.LIVE_DENY_BASH + pr.LIVE_DENY_POWERSHELL if ".claude" in x], "Bash・PowerShell の前からの一覧に .claude の書き込みの型は無い")

    def test_only_auto_settings_carry_them(self):
        auto = json.loads(pr.live_settings_body(auto=True))["permissions"]["deny"]
        plain = json.loads(pr.live_settings_body())["permissions"]["deny"]
        for rule in self.RULES:
            self.assertIn(rule, auto)
            self.assertNotIn(rule, plain)
        self.assertEqual(len(auto), len(set(auto)), "重ならない")
        self.assertLess(len(pr.live_settings_body(auto=True)), 7000)
        self.assertLess(len(pr.live_settings_body()), 3000, "毎回聞く・計画の設定は前のまま短い")

    def test_argv_paths_follow_perm(self):
        def deny_of(argv):
            return json.loads(argv[argv.index("--settings") + 1])["permissions"]["deny"]
        for perm in ("ask", "plan", "auto"):
            lc = types.SimpleNamespace(model="-", effort="-", perm=perm, resume=None, tid="t" * 36)
            d = deny_of(pr.LiveClaude.argv(lc, CLAUDE))
            self.assertEqual("Edit(~/.claude/hooks/**)" in d, perm == "auto", perm)
            self.assertIn("Edit(~/.claude/settings*.json)", d, "settings の禁止はどの型にも")
            b = deny_of(pr.cli_bg_argv(CLAUDE, "n", "x", "-", "-", perm))
            self.assertEqual("Bash(* > */.claude/hooks/*)" in b, perm == "auto", perm)
            self.assertEqual("Write(~/.claude/hooks/**)" in b, perm == "auto", perm)

    def test_shell_shim_writes_a_separate_file_for_auto(self):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        pa = pr.live_settings_arg("C:/x/claude.cmd", root=d.name, auto=True)
        pn = pr.live_settings_arg("C:/x/claude.cmd", root=d.name)
        self.assertNotEqual(pa, pn)
        with open(pa, encoding="utf-8") as f:
            self.assertIn("Write(~/.claude/hooks/**)", json.load(f)["permissions"]["deny"])
        with open(pn, encoding="utf-8") as f:
            self.assertNotIn("Write(~/.claude/hooks/**)", json.load(f)["permissions"]["deny"])


class AgyTranscriptIdTest(unittest.TestCase):
    """サーバーが起こした Antigravity の会話の記録は、サーバーが振った tid ではなく agy の会話番号（threads の resume）の名前の置き場にある。"""
    TID = "11111111-1111-4111-8111-111111111111"
    AGY = "22222222-2222-4222-8222-222222222222"

    def setUp(self):
        self.d = tempfile.TemporaryDirectory()
        self.addCleanup(self.d.cleanup)
        for name in (self.AGY, self.TID):   # tid の名前の置き場（取り違えの罠）にも同じ形の記録を置く
            logs = os.path.join(self.d.name, ".gemini", "antigravity-cli", "brain", name, ".system_generated", "logs")
            os.makedirs(logs)
            with open(os.path.join(logs, "transcript.jsonl"), "w", encoding="utf-8") as f:
                f.write("{}\n")
        pt = mock.patch("os.path.expanduser", lambda p: self.d.name if p == "~" else p)
        pt.start()
        self.addCleanup(pt.stop)

    def want(self, name):
        return os.path.normpath(os.path.join(self.d.name, ".gemini", "antigravity-cli", "brain", name, ".system_generated", "logs", "transcript.jsonl"))

    def test_agent_card_uses_the_agy_conversation_id(self):
        card = {"lid": "local_" + self.TID, "agent": "gcli", "tid": self.TID, "agyid": self.AGY}
        self.assertEqual(os.path.normpath(pr.agy_transcript_path(card)), self.want(self.AGY))
        self.assertIsNone(pr.agy_transcript_path({"lid": "local_" + self.TID, "agent": "gcli", "tid": self.TID}), "会話番号がまだ分からない間は探さない（tid では探さない）")
        self.assertIsNone(pr.agy_transcript_path(dict(card, agyid="../x")), "形の合わない番号は使わない")
        self.assertEqual(os.path.normpath(pr.agy_transcript_path({"lid": "local_" + self.AGY, "src": "gemini"})), self.want(self.AGY), "アプリの会話の札（agent なし）は今まで通り lid")

    def test_cards_carry_the_agy_id_from_threads(self):
        ag = pr.Agents(root=os.path.join(self.d.name, "ag"), which=lambda k: None, runner=lambda *a, **k: None)
        ag.orphan_at = ag.mono() + 10 ** 6
        now = int(time.time() * 1000)
        ag.threads[self.TID] = {"kind": "gcli", "title": "t", "created": now, "last": now, "resume": self.AGY, "error": "", "cwd": self.d.name}
        c, = [x for x in ag.cards() if x["tid"] == self.TID]
        self.assertEqual(c["agyid"], self.AGY)
        self.assertEqual(os.path.normpath(pr.agy_transcript_path(c)), self.want(self.AGY))
        ag.threads[self.TID]["resume"] = None
        c, = [x for x in ag.cards() if x["tid"] == self.TID]
        self.assertNotIn("agyid", c)
        ag.threads[self.TID].update(kind="xcli", resume=self.AGY)
        c, = [x for x in ag.cards() if x["tid"] == self.TID]
        self.assertNotIn("agyid", c, "Antigravity だけ")


class WindowAskTest(unittest.TestCase):
    """小4・小7: get_context_usage は番ごとに聞かない（initialize の後に 1 回・最初の番の終わりに必ず 1 回＝合わせて 2 回・モデルを替えた時にまた 1 回）。"""

    def make(self):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        ag = pr.Agents(root=os.path.join(d.name, "agents"), which=lambda k: None, runner=lambda *a, **k: None)
        lc = pr.LiveClaude.__new__(pr.LiveClaude)
        lc.ag, lc.tid, lc.sug_on, lc.inj, lc.stopping, lc.pending_end = ag, "t9", False, [], False, False
        lc.sent = []
        lc._write = lambda o: lc.sent.append(o["request"]["subtype"] if o.get("type") == "control_request" else o.get("type")) or True
        lc._check_mode = lambda *a, **k: None
        lc._open_gate = lambda: None
        lc.done = lambda err: None
        lc._sug_turn_end = lambda err: None
        return ag, lc

    def init_reply(self, lc):
        lc.on({"type": "control_response", "response": {"subtype": "success", "request_id": "init", "response": {}}})

    def turn(self, lc, model):
        lc.on({"type": "system", "subtype": "init", "model": model, "permissionMode": "default"})
        lc.on({"type": "result", "subtype": "success"})

    def n(self, lc):
        return lc.sent.count("get_context_usage")

    def test_asked_after_initialize_and_at_the_end_of_the_first_turn_then_only_when_the_model_changes(self):
        ag, lc = self.make()
        self.init_reply(lc)
        self.assertEqual(self.n(lc), 1, "initialize の後に 1 回")
        ag.side_window_set("t9", 200000)   # ウィンドウが分かっていても（既定のウィンドウが居座るおそれ）最初の番の終わりに聞き直す
        self.turn(lc, "claude-a")
        self.assertEqual(self.n(lc), 2, "最初の番の終わりに必ず 1 回")
        for _ in range(4):
            self.turn(lc, "claude-a")
        self.assertEqual(self.n(lc), 2, "番ごとには聞かない")
        self.turn(lc, "claude-b")   # 会話の中で /model
        self.assertEqual(self.n(lc), 3, "モデルが替わった番の終わりに 1 回")
        self.turn(lc, "claude-b")
        self.assertEqual(self.n(lc), 3)

    def test_unknown_window_is_asked_twice_at_most_without_a_model_change(self):
        ag, lc = self.make()
        self.init_reply(lc)
        for _ in range(5):
            self.turn(lc, "claude-a")
        self.assertEqual(self.n(lc), 2, "答えが来ない CLI へは合わせて 2 回まで")


class HookedAskLiveTest(unittest.TestCase):
    """小8: _hooked_ask の is_live は、今その会話の処理が生きていて問いのカードの担当がある時だけ（控えにあるだけで隠さない）。"""
    SID = "0123abcd-0000-4000-8000-000000000001"

    def ns(self, live, asks=object(), threads=True):
        ag = types.SimpleNamespace(lock=threading.Lock(), live=live, asks=asks, is_live=lambda sid: threads)
        return types.SimpleNamespace(hookperm=None, agents=ag)

    def test_only_a_live_process_with_the_ask_board(self):
        r = {"kind": "ask", "session_id": self.SID}
        alive = types.SimpleNamespace(alive=True)
        dead = types.SimpleNamespace(alive=False)
        self.assertTrue(pr.Server._hooked_ask(self.ns({self.SID: alive}), r))
        self.assertFalse(pr.Server._hooked_ask(self.ns({}), r), "控えにあるだけ（PC の端末で同じ番号で続けた）は隠さない")
        self.assertFalse(pr.Server._hooked_ask(self.ns({self.SID: dead}), r), "処理が終わっている")
        self.assertFalse(pr.Server._hooked_ask(self.ns({self.SID: alive}, asks=None), r), "問いの札の係が無い")
        self.assertFalse(pr.Server._hooked_ask(types.SimpleNamespace(hookperm=None, agents=None), r))


class AskWhyTest(unittest.TestCase):
    """小9: 答えられない訳は新しい問い・許可を受けた時に消す・nohook は hookperm.hooked で決める（sessions 6 でも誤って nohook と出ない）。"""
    SID = "0123abcd-0000-4000-8000-000000000001"

    def test_why_is_cleared_on_a_new_question(self):
        import socket
        seen = []
        hp = pr.HookPerms(root=tempfile.gettempdir(), wait_s=0.2, tick=0.02, deny=lambda q: seen.append(hp.note_why(self.SID)))
        hp._mark(self.SID, "skip", "shape")
        self.assertEqual(hp.note_why(self.SID), "shape")
        hp.keys["k1"] = {"key": "x", "sid": self.SID}
        a, b = socket.socketpair()
        self.addCleanup(a.close)
        self.addCleanup(b.close)
        q = {"hook_event_name": "PermissionRequest", "session_id": self.SID, "tool_name": "Bash", "tool_input": {"command": "ls"}}
        hp.question("k1", q, a)   # 新しい許可を受けた＝前の訳（shape）は、この問いの扱いに入る前に消える（時間切れで終われば新しい訳 timeout が付く）
        self.assertEqual(seen, [None])
        self.assertEqual(hp.note_why(self.SID), "timeout")


class NoHookNoteTest(B.StopServerTest):
    """小9: 答え待ちの知らせの訳 nohook は hookperm.hooked で決める（フックが届いている会話を、sessions 6 の相手に誤って nohook と言わない）。"""
    locals().update({n: None for n in dir(B.StopServerTest) if n.startswith("test_")})

    def watch_note(self, v):
        self.set_state(state="blocked", status="waiting")
        self.srv.cliall.status(C.S1)
        c = T.Client(self.srv.port)
        self.assertTrue(c.send("sessions %d" % v).startswith("ok "))
        self.assertTrue(c.send("watch " + self.lid).startswith("ok "))
        line = self.until(c, lambda x: x.startswith("cb ") and x.split(" ")[3] == "n", sec=8)
        c.close()
        return T.unb64(line.split(" ")[5])

    def test_hooked_session_is_not_nohook_even_for_an_old_connection(self):
        self.srv.hookperm = types.SimpleNamespace(hooked=lambda sid: True, note_why=lambda sid: None, hold_note=lambda *a, **k: False, pending=lambda lk: None)
        text = self.watch_note(6)
        self.assertTrue(text.startswith(pr.CLI_ASK_NOTE))
        self.assertNotIn(pr.CLI_ASK_WHY["nohook"], text, "フックは届いている（接続の版が古いだけ）")

    def test_not_hooked_is_nohook(self):
        self.srv.hookperm = types.SimpleNamespace(hooked=lambda sid: False, note_why=lambda sid: None, hold_note=lambda *a, **k: False, pending=lambda lk: None)
        self.assertIn(pr.CLI_ASK_WHY["nohook"], self.watch_note(11))


class UnknownRowKeepsConfidenceTest(unittest.TestCase):
    """小5: 圧縮の直後（使った量が不明）の行でも、ウィンドウがあれば確かさ（x・e）を付ける（ウィンドウがあるのに - にしない）。"""

    def tell(self, kind_card, agents, path=None):
        cv = {"side_on": 2, "started": True, "lid": "local_" + kind_card["tid"], "scard": kind_card, "gen": 1, "path": path, "side": None}
        sent = []
        ns = types.SimpleNamespace(agents=agents)
        pr.Server._tell_side(ns, sent.append, cv)
        return [x for x in sent if x.startswith("ctx ")]

    def agents(self):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        return pr.Agents(root=os.path.join(d.name, "agents"), which=lambda k: None, runner=lambda *a, **k: None)

    def test_codex_unknown_row_keeps_x(self):
        ag = self.agents()
        tid = "33333333-3333-4333-8333-333333333333"
        ag.side_usage(tid, None, 200000)
        self.assertEqual(self.tell({"agent": "xcli", "tid": tid, "lid": "local_" + tid}, ag), ["ctx local_%s - 200000 x" % tid])

    def test_claude_cli_unknown_row_keeps_x_and_nothing_to_guess_stays_dash(self):
        ag = self.agents()
        tid = "44444444-4444-4444-8444-444444444444"
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        path = os.path.join(d.name, tid + ".jsonl")
        with open(path, "w", encoding="utf-8") as f:
            f.write(json.dumps({"type": "system", "subtype": "compact_boundary", "timestamp": T.SIDE_TS}) + "\n")
        card = {"agent": "ccli", "tid": tid, "lid": "local_" + tid}
        self.assertEqual(self.tell(card, ag, path), ["ctx local_%s - - -" % tid], "窓が分からなければ今まで通り")
        ag.side_window_set(tid, 1000000)
        self.assertEqual(self.tell(card, ag, path), ["ctx local_%s - 1000000 x" % tid])


@unittest.skipUnless(sys.platform == "win32", "Windows だけ")
class LoweredPopenCloseTest(unittest.TestCase):
    """小6・小7: 閉じる所は 1 か所・ハンドルを使う所と同じ錠・閉じた後の wait は returncode・kill は何もしない・close で確実に閉じる。"""

    def setUp(self):
        if not pr.lower_spawn_ok(True):
            self.skipTest("explorer を親にできない")

    def spawn(self, code):
        return pr.live_popen_lowered([sys.executable, "-c", code], cwd=os.getcwd(), env=dict(os.environ))

    def test_after_exit_everything_returns_the_code_and_kill_is_a_no_op(self):
        p = self.spawn("import sys; sys.exit(3)")
        self.assertEqual(p.wait(20), 3)
        self.assertTrue(p.closed)
        calls = []
        real = p.api.k.TerminateJobObject
        with mock.patch.object(p.t, "kill", lambda: calls.append(1)):
            p.kill()
            p.terminate()
        self.assertEqual((calls, p.wait(1), p.wait(), p.poll(), p.returncode), ([], 3, 3, 3, 3), "閉じた後の kill はハンドルに触らない・wait は returncode")
        p.close()
        self.assertIsNotNone(real)
        for f in (p.stdout, p.stdin):
            f.close()

    def test_close_stops_a_running_child_and_closes_once(self):
        p = self.spawn("import time; time.sleep(60)")
        self.assertIsNone(p.poll())
        closes = []
        orig = p.t.close
        p.t.close = lambda: closes.append(1) or orig()
        t0 = time.monotonic()
        p.close()
        self.assertLess(time.monotonic() - t0, 15)
        self.assertTrue(p.closed)
        self.assertIsNotNone(p.returncode)
        p.close()
        p.kill()
        self.assertEqual(closes, [1], "ハンドルを閉じるのは 1 回だけ")
        self.assertEqual(p.wait(1), p.returncode, "閉じた後の wait は WAIT_FAILED にならず returncode")

    def test_wait_timeout_then_kill_tree_closes_the_handles(self):
        p = self.spawn("import time; time.sleep(60)")
        with self.assertRaises(subprocess.TimeoutExpired):
            p.wait(0.2)
        pr._kill_tree(p)   # LiveCli の読むスレッドが時間切れで呼ぶ道
        self.assertTrue(p.closed)
        self.assertIsNotNone(p.returncode)
        for f in (p.stdout, p.stdin):
            f.close()

    def test_wait_does_not_block_a_concurrent_kill(self):
        p = self.spawn("import time; time.sleep(60)")
        res = []
        th = threading.Thread(target=lambda: res.append(p.wait(30)), daemon=True)
        th.start()
        time.sleep(0.3)
        t0 = time.monotonic()
        p.kill()
        th.join(10)
        self.assertFalse(th.is_alive(), "wait が錠を持ったまま待たない＝kill が割り込めて wait が終わる")
        self.assertLess(time.monotonic() - t0, 10)
        p.close()
        for f in (p.stdout, p.stdin):
            f.close()



class DaemonKickTest(unittest.TestCase):
    """daemon が無い（none）時は、その場で普段の権限の claude agents --json を 1 回打って daemon を起こし、確かめ直す。"""

    def setUp(self):
        self.api = FakeDaemonApi({"daemons": [], "unreadable": 0})
        self.kicks = []
        p = mock.patch.dict(pr._DAEMON_OK, {"at": -1e9, "res": ("unknown", "none")})
        p.start()
        self.addCleanup(p.stop)
        self.elev = True
        for pt in (mock.patch.dict(pr._TERM_API, {"api": self.api}), mock.patch.object(pr, "IS_WIN", True),
                   mock.patch.object(pr, "self_elevated", lambda: self.elev), mock.patch.object(pr, "daemon_kick", self.kick)):
            pt.start()
            self.addCleanup(pt.stop)

    def kick(self):
        self.kicks.append(1)
        self.api.got = self.after
        return True

    after = {"daemons": [(1, True, "ok")], "unreadable": 0}

    def test_fresh_none_starts_a_normal_daemon_and_rechecks(self):
        self.assertEqual(pr.bg_daemon_check(True)[0], "ok")
        self.assertEqual(self.kicks, [1])

    def test_still_none_after_the_kick_stays_none_and_a_high_daemon_is_not_kicked(self):
        self.after = {"daemons": [], "unreadable": 0}
        self.assertEqual(pr.bg_daemon_check(True)[0], "none")
        self.assertEqual(self.kicks, [1], "1 回だけ")
        self.api.got = {"daemons": [(1, False, "elevated")], "unreadable": 0}
        self.assertEqual(pr.bg_daemon_check(True)[0], "high")
        self.assertEqual(self.kicks, [1], "高い daemon がある時は起こさない")

    def test_not_elevated_does_not_kick(self):
        self.elev = False
        self.assertEqual(pr.bg_daemon_check(True)[0], "none")
        self.assertEqual(self.kicks, [])

    def test_cached_call_kicks_in_the_background_without_waiting(self):
        done = threading.Event()
        self.kick = lambda: (self.kicks.append(1), done.set(), True)[2]
        with mock.patch.object(pr, "daemon_kick", self.kick):
            self.assertEqual(pr.bg_daemon_check()[0], "none", "覚えの呼びは待たずに今の答え")
            self.assertTrue(done.wait(5))


class DaemonKickRealFnTest(unittest.TestCase):
    def test_runs_claude_run_agents_json_and_never_twice_at_once(self):
        seen = []
        with mock.patch.object(pr, "claude_which", lambda: CLAUDE), \
                mock.patch.object(pr, "claude_run", lambda argv, **k: seen.append((list(argv), k.get("timeout")))):
            self.assertTrue(pr.daemon_kick())
            self.assertEqual(seen, [([CLAUDE, "agents", "--json"], pr.DAEMON_KICK_TIMEOUT_S)])
            self.assertTrue(pr._DAEMON_KICK_LOCK.acquire(blocking=False))
            try:
                self.assertFalse(pr.daemon_kick(), "走っている間は重ねない")
            finally:
                pr._DAEMON_KICK_LOCK.release()
        with mock.patch.object(pr, "claude_which", lambda: None):
            self.assertFalse(pr.daemon_kick())
        with mock.patch.object(pr, "claude_which", lambda: CLAUDE), \
                mock.patch.object(pr, "claude_run", lambda *a, **k: (_ for _ in ()).throw(OSError("x"))):
            self.assertFalse(pr.daemon_kick(), "落とせない＝起こせない")
        self.assertTrue(pr._DAEMON_KICK_LOCK.acquire(blocking=False), "錠は戻る")
        pr._DAEMON_KICK_LOCK.release()


class StopRetryTest(BgDaemonServerTest):
    """起こした後の確かめで外れ、claude stop が失敗しても黙らない（やり直し 3 回・語 stopfail・目立つ記録・知らせ）。"""
    locals().update({n: None for n in dir(BgDaemonServerTest) if n.startswith("test_")})

    def setUp(self):
        super().setUp()
        self.words = ["ok", "ok", "high"]
        del self.srv.__dict__["_cli_bg_stop"]   # 本物の _cli_bg_stop_retry を使い、止める 1 回だけを差し替える
        self.tries = []
        self.results = [False, False, False]

        def one(short):
            self.tries.append(short)
            return self.results[min(len(self.tries), len(self.results)) - 1]
        self.srv._cli_bg_stop = one
        p = mock.patch.object(pr, "CLI_BG_STOP_GAP_S", 0.0)
        p.start()
        self.addCleanup(p.stop)

    def test_all_three_fail_gives_stopfail_a_loud_log_and_a_notice(self):
        c = T.Client(self.srv.port)
        c.send("ping")
        logs = []
        with mock.patch.object(pr, "log", lambda m, *a, **k: logs.append(m)):
            self.assertEqual(self.new_auto(c), "cli newed ccli - stopfail")
        self.assertEqual(self.tries, ["66666666"] * 3, "短い間で 3 回")
        self.assertTrue([m for m in logs if "止められませんでした" in m and "claude stop 66666666" in m and m.startswith("!!!!!")])
        self.assertIn("66666666", self.srv.bg_stopfail)
        notes = pr.NoteWatch(self.srv, mono=time.monotonic, wall=time.time)._scan(time.monotonic())
        n, = [v for v in notes.values() if "66666666" in v["title"]]
        self.assertEqual((n["kind"], n["lid"]), ("stop", ""))
        self.assertLessEqual(len(n["title"]), pr.NOTIFY_TITLE)
        self.assertIn("claude stop 66666666", n["title"])
        c.close()

    def test_second_try_succeeds_is_deelev_without_a_notice(self):
        self.results = [False, True]
        c = T.Client(self.srv.port)
        c.send("ping")
        self.assertEqual(self.new_auto(c), "cli newed ccli - deelev")
        self.assertEqual(self.tries, ["66666666"] * 2)
        self.assertEqual(self.srv.bg_stopfail, {})
        c.close()

    def test_the_notice_expires(self):
        self.srv.bg_stopfail = {"12345678": time.time() - pr.NOTIFY_KEEP_S - 5, "abcdef12": time.time()}
        notes = pr.NoteWatch(self.srv, mono=time.monotonic, wall=time.time)._scan(time.monotonic())
        self.assertEqual([v["title"] for v in notes.values() if "claude stop" in v["title"]], [pr.BG_STOPFAIL_NOTE % "abcdef12"])

    def test_stop_command_is_claude_run(self):
        del self.srv.__dict__["_cli_bg_stop"]
        seen = []
        with mock.patch.object(pr, "claude_run", lambda argv, **k: seen.append(list(argv)) or types.SimpleNamespace(returncode=0, stdout=b"", stderr=b"")):
            self.assertTrue(self.srv._cli_bg_stop("66666666"))
            self.assertFalse(self.srv._cli_bg_stop("zz"))
        self.assertEqual(seen, [[CLAUDE, "stop", "66666666"]])
        with mock.patch.object(pr, "claude_run", lambda *a, **k: (_ for _ in ()).throw(OSError("落とせない"))):
            self.assertFalse(self.srv._cli_bg_stop("66666666"), "落とせない＝打たない＝止められない")
        with mock.patch.object(pr, "claude_run", lambda *a, **k: (_ for _ in ()).throw(RuntimeError("x"))):
            self.assertFalse(self.srv._cli_bg_stop("66666666"))


class BgRouteMatchesLaunchTest(BgDaemonServerTest):
    """表の「自動」の道の判定（bg_new）は、実際に claude --bg で起こす判定（_cli_bg_on）と同じ。"""
    locals().update({n: None for n in dir(BgDaemonServerTest) if n.startswith("test_")})

    def test_bg_new_is_cli_bg_on(self):
        self.assertTrue(self.ag.bg_new())
        self.assertTrue(self.srv._cli_bg_on("ccli", None))
        self.ag.exe = lambda kind: "C:/x/claude.cmd"
        self.assertFalse(self.ag.bg_new(), "claude が殻なら裏の会話の道では起こさない＝表の「自動」もその道では見ない")
        self.assertFalse(self.srv._cli_bg_on("ccli", None))
        self.ag.exe = lambda kind: "claude"
        self.assertFalse(self.ag.bg_new(), "絶対の道でない")
        self.ag.exe = lambda kind: CLAUDE
        self.srv.cli_new_bg = False
        self.assertFalse(self.ag.bg_new())
        self.srv.cli_new_bg = True
        self.srv.clisay_ok = lambda route: False
        self.assertFalse(self.ag.bg_new())


class ClaudeRoadsTest(unittest.TestCase):
    """claude を起こす道は昇格中、全部、普段の権限に落とす（claude_run・claude_popen）。落とせない時は打たない・起こさない。"""

    def setUp(self):
        self.lowered = []
        for pt in (mock.patch.object(pr, "self_elevated", lambda: True), mock.patch.object(pr, "IS_WIN", True),
                   mock.patch.object(pr, "agent_run", lambda *a, **k: self.fail("昇格のまま打たない")),
                   mock.patch.object(pr, "live_popen", lambda *a, **k: self.fail("昇格のまま起こさない")),
                   mock.patch.object(pr.subprocess, "run", lambda *a, **k: self.fail("昇格のまま打たない")),
                   mock.patch.object(pr, "_lowered_capture", self.cap), mock.patch.object(pr, "live_popen_lowered", self.pop)):
            pt.start()
            self.addCleanup(pt.stop)
        self.cannot = False

    def cap(self, argv, input=None, timeout=None, cwd=None, env=None):
        if self.cannot:
            raise pr.TermSpawnError("deelev", "no-shell")
        self.lowered.append(list(argv))
        return types.SimpleNamespace(returncode=0, stdout=b"2.1.360\n", stderr=b"")

    def pop(self, argv, cwd=None, env=None):
        if self.cannot:
            raise pr.TermSpawnError("deelev", "no-shell")
        self.lowered.append(list(argv))
        raise OSError("fake-lowered-popen")   # 呼ばれた印（本物の子は起こさない）

    def test_claude_run_failures_are_oserror_and_timeouts_pass_through(self):
        for exc in (RuntimeError("x"), ValueError("v"), pr.TermSpawnError("fail", "pipe")):
            with mock.patch.object(pr, "_lowered_capture", lambda *a, **k: (_ for _ in ()).throw(exc)):
                with self.assertRaises(OSError):
                    pr.claude_run([CLAUDE, "stop", "x"], timeout=3)
        with mock.patch.object(pr, "_lowered_capture", lambda *a, **k: (_ for _ in ()).throw(subprocess.TimeoutExpired("c", 3))):
            with self.assertRaises(subprocess.TimeoutExpired):
                pr.claude_run([CLAUDE, "stop", "x"], timeout=3)

    def test_claude_popen_is_lowered_or_fails_closed(self):
        with self.assertRaises(OSError):
            pr.claude_popen([CLAUDE, "-p"], cwd=None, env={})
        self.assertEqual(self.lowered, [[CLAUDE, "-p"]])
        self.cannot = True
        with self.assertRaises(OSError):
            pr.claude_popen([CLAUDE, "-p"])
        with mock.patch.object(pr, "live_popen_lowered", lambda *a, **k: (_ for _ in ()).throw(ValueError("ctypes"))):
            with self.assertRaises(OSError):
                pr.claude_popen([CLAUDE, "-p"])
        with mock.patch.object(pr, "self_elevated", lambda: False), mock.patch.object(pr, "live_popen", lambda a, cwd=None, env=None: "plain"):
            self.assertEqual(pr.claude_popen(["x"]), "plain")

    def test_auth_status_usage_probe_version_and_old_agent(self):
        # claude auth status（AuthProbe の既定は claude_run・codex は今まで）
        probe = pr.AuthProbe(types.SimpleNamespace(mark_status=lambda who, v: None), which=lambda w: BIN + "/%s.exe" % w if w == "claude" else None)
        self.assertIs(probe.claude_runner, pr.claude_run)
        probe.probe_once()
        self.assertEqual(self.lowered, [[CLAUDE, "auth", "status"]])
        given = lambda *a, **k: types.SimpleNamespace(returncode=0, stdout=b"", stderr=b"")   # noqa: E731
        self.assertIs(pr.AuthProbe(None, runner=given).claude_runner, given, "差し替えは両方に")
        # claude --version
        self.lowered.clear()
        self.assertEqual(pr.cli_version("ccli", CLAUDE, None), "2.1.360")
        self.assertEqual(self.lowered, [[CLAUDE, "--version"]])
        self.cannot = True
        self.assertIsNone(pr.cli_version("ccli", CLAUDE, None), "落とせない＝版は分からない（昇格のまま打たない）")
        # 使用量の claude -p
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        self.assertEqual(pr.claude_usage_fetch(find=lambda: CLAUDE, workdir=d.name), ("fail", "OSError"))
        self.cannot = False
        self.lowered.clear()
        self.assertEqual(pr.claude_usage_fetch(find=lambda: CLAUDE, workdir=d.name), ("fail", "OSError"))
        self.assertEqual(self.lowered[0][:2], [CLAUDE, "-p"], "使用量も普段の権限の道")

    def test_agents_use_the_claude_roads_for_probes_old_agent_and_candidates(self):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        ag = pr.Agents(root=os.path.join(d.name, "a"), which=lambda k: CLAUDE)
        self.assertIs(ag.claude_runner, pr.claude_run)
        self.assertIs(ag.popen_claude, pr.claude_popen)
        self.assertIs(ag.popen, pr.live_popen, "LiveClaude の毎回聞く・計画の会話は今まで通り")
        f, g = (lambda *a, **k: None), (lambda *a, **k: None)
        ag2 = pr.Agents(root=os.path.join(d.name, "b"), which=lambda k: None, runner=f, popen=g)
        self.assertEqual((ag2.claude_runner, ag2.popen_claude), (f, g), "試験の差し替えは Claude にも")
        got = []
        ag3 = pr.Agents(root=os.path.join(d.name, "c"), which=lambda k: CLAUDE,
                        opts_probe=lambda kind, exe, wd, popen=None: got.append((kind, popen)) or {"ver": "1", "models": ""}, opts_ver=lambda k, e: "1")
        ag3.opts_busy.acquire()
        ag3._opts_work("ccli")
        self.assertEqual(got, [("ccli", pr.claude_popen)], "表の探りは落とす道")
        ag3.opts_busy.acquire()
        ag3._opts_work("xcli")
        self.assertEqual(got[1], ("xcli", pr.live_popen), "Codex は今まで")

    def test_old_claude_agent_runs_through_claude_runner(self):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        seen = {}
        ag = pr.Agents(root=os.path.join(d.name, "a"), which=lambda k: BIN + "/%s.exe" % k, conv_root=os.path.join(d.name, "p"),
                       runner=lambda argv, **k: seen.setdefault("plain", argv) and types.SimpleNamespace(returncode=0, stdout=b"{}", stderr=b""))
        ag.claude_runner = lambda argv, **k: seen.setdefault("claude", argv) and types.SimpleNamespace(returncode=0, stdout=b'{"result":"x","session_id":"s"}', stderr=b"")
        tid = "11111111-1111-4111-8111-111111111111"
        ag.threads[tid] = {"kind": "claude", "title": "t", "created": 1, "last": 1, "resume": None, "running": False}
        ag._run(tid, "こんにちは", True)
        self.assertIn("claude", seen)
        self.assertNotIn("plain", seen)

    def test_cards_survive_any_runner_failure(self):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        for exc in (RuntimeError("x"), ValueError("v"), OSError("o")):
            cards = pr.CliCards(root=d.name, which=lambda k: CLAUDE, runner=lambda *a, **k: (_ for _ in ()).throw(exc),
                                clock=lambda: 10 ** 9, mono=lambda: 10 ** 6)
            self.assertEqual(cards._running(), {})


class LoweredCaptureLimitTest(unittest.TestCase):
    def test_shell_and_relative_exe_are_refused(self):
        for exe in (BIN + "/claude.cmd", BIN + "/claude.BAT", "claude", "./claude.exe"):
            with self.assertRaises(pr.TermSpawnError, msg=exe):
                pr._lowered_capture([exe, "agents", "--json"])
            with self.assertRaises(OSError, msg=exe):
                with mock.patch.object(pr, "self_elevated", lambda: True), mock.patch.object(pr, "IS_WIN", True):
                    pr.claude_run([exe, "agents", "--json"])
        self.assertTrue(pr._lowerable_exe(CLAUDE))

    @unittest.skipUnless(sys.platform == "win32", "Windows だけ")
    def test_real_output_cap_stops_the_child(self):
        if not pr.lower_spawn_ok(True):
            self.skipTest("explorer を親にできない")
        t0 = time.monotonic()
        with self.assertRaises(OSError):
            pr._lowered_capture([sys.executable, "-c", "import sys; sys.stdout.write('x' * 5000000); sys.stdout.flush(); import time; time.sleep(30)"],
                                input=b"", timeout=30, max_out=100000)
        self.assertLess(time.monotonic() - t0, 20)
        r = pr._lowered_capture([sys.executable, "-c", "print('ok')"], input=b"", timeout=30, max_out=100000)
        self.assertEqual((r.returncode, r.stdout.strip()), (0, b"ok"), "上限の中は通る")


class AgyIdCaseTest(unittest.TestCase):
    def test_uppercase_conversation_id_is_lowered(self):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        ag = pr.Agents(root=os.path.join(d.name, "agents"), which=lambda k: None, runner=lambda *a, **k: None)
        ag.orphan_at = ag.mono() + 10 ** 6
        now = int(time.time() * 1000)
        tid = "11111111-1111-4111-8111-111111111111"
        up = "AAAAAAAA-BBBB-4CCC-8DDD-EEEEEEEEEEEE"
        ag.threads[tid] = {"kind": "gcli", "title": "t", "created": now, "last": now, "resume": up, "error": "", "cwd": d.name}
        c, = [x for x in ag.cards() if x["tid"] == tid]
        self.assertEqual(c["agyid"], up.lower())
        ag.threads[tid]["resume"] = "../x"
        c, = [x for x in ag.cards() if x["tid"] == tid]
        self.assertNotIn("agyid", c)


class LoweredPopenCloseLockTest(unittest.TestCase):
    """小9: close は止める命令を投げたら錠を放して待つ（待っている間も poll・kill が止まらない・ハンドルは待っている間に閉じられない）。"""

    @unittest.skipUnless(sys.platform == "win32", "Windows だけ")
    def test_close_does_not_hold_the_lock_while_waiting(self):
        import ctypes
        from ctypes import wintypes
        gate, inside = threading.Event(), threading.Event()
        closes, kills = [], []

        class K:
            def WaitForSingleObject(self, h, ms):
                if ms >= 1000:
                    inside.set()
                    gate.wait(10)
                    return 0
                return 0x102   # まだ動いている

            def GetExitCodeProcess(self, h, ref):
                ref._obj.value = 7
                return True
        p = pr.LoweredPopen.__new__(pr.LoweredPopen)
        p.api = types.SimpleNamespace(k=K(), c=ctypes, w=wintypes)
        p.t = types.SimpleNamespace(hproc=1, kill=lambda: kills.append(1), close=lambda: closes.append(1))
        p.returncode, p.closed, p._closing, p._lock, p.stdin, p.stdout = None, False, False, threading.Lock(), None, None
        th = threading.Thread(target=lambda: p.close(wait_s=5), daemon=True)
        th.start()
        self.assertTrue(inside.wait(5))
        t0 = time.monotonic()
        self.assertIsNone(p.poll(), "待っている間も poll は錠で止まらない・ハンドルを閉じない")
        p.kill()
        with self.assertRaises(subprocess.TimeoutExpired):
            p.wait(0.2)
        self.assertLess(time.monotonic() - t0, 3)
        self.assertEqual(closes, [], "待っている間は閉じない")
        gate.set()
        th.join(5)
        self.assertFalse(th.is_alive())
        self.assertEqual((p.returncode, p.closed, closes), (7, True, [1]))
        p.close()
        self.assertEqual(closes, [1], "閉じるのは 1 回")


if __name__ == "__main__":
    unittest.main()


class DaemonSkipsPackagedAppTest(unittest.TestCase):
    """Claude のデスクトップアプリ（WindowsApps の claude.exe）は daemon の確かめで見ない（読めなくても数えない）。"""

    def test_windowsapps_is_skipped(self):
        import unittest.mock as m
        t = pr._TermApi.__new__(pr._TermApi)
        t.k = m.Mock()
        t.k.OpenProcess.return_value = 0   # 開けたら「読めない」に数えられる＝開かれない事を確かめる
        with m.patch.object(pr._TermApi, "_pids_named", return_value=[10, 11]), \
                m.patch.object(pr._TermApi, "_image_path", side_effect=lambda pid: r"C:\Program Files\WindowsApps\Claude_1\app\claude.exe"):
            self.assertEqual(t.claude_daemons(), {"daemons": [], "unreadable": 0})
        with m.patch.object(pr._TermApi, "_pids_named", return_value=[12]), \
                m.patch.object(pr._TermApi, "_image_path", return_value=None):
            self.assertEqual(t.claude_daemons()["unreadable"], 1, "置き場が読めない処理は今まで通り読めないに数える")
