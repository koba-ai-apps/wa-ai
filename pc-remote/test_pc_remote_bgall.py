# -*- coding: utf-8 -*-
"""裏の作業（始まって終わっていない命令）を Codex・Antigravity（ACP）の会話でも数え、live_reap が閉じない試験。"""
import threading
import unittest

import pc_remote as pr


class FakeAg:
    def __init__(self):
        self.lock = threading.RLock()
        self.lines = []

    def _append(self, tid, line):
        self.lines.append(line)

    def side_term(self, *a, **k):
        pass

    def side_usage(self, *a, **k):
        pass


def codex():
    s = pr.LiveCodex.__new__(pr.LiveCodex)
    s.ag, s.tid, s.calls, s.changes, s.thread, s.turn = FakeAg(), "t1", {}, {}, None, None
    s.bg = ()
    return s


def acp():
    s = pr.LiveAgy.__new__(pr.LiveAgy)
    s.ag, s.tid, s.calls, s.tools, s.session, s.pending_sid, s.closing = FakeAg(), "t2", {}, {}, "S", None, False
    s.msg, s.msg_id, s.bg = "", None, ()
    s._flush = lambda: None
    return s


class CodexBgTest(unittest.TestCase):
    def test_a_started_command_is_background_work_until_it_completes(self):
        s = codex()
        s.on({"method": "item/started", "params": {"item": {"type": "commandExecution", "id": "c1", "command": "npm run dev"}}})
        self.assertEqual(s.bg, ("c1",), "始まった命令は裏の作業")
        s.on({"method": "item/started", "params": {"item": {"type": "fileChange", "id": "f1", "changes": []}}})
        self.assertEqual(s.bg, ("c1",), "ファイルの変更は数えない")
        s.on({"method": "item/completed", "params": {"item": {"type": "commandExecution", "id": "c1", "command": "npm run dev", "exitCode": 0}}})
        self.assertEqual(s.bg, (), "終わったら消える")

    def test_helpers_cap_and_ignore_duplicates(self):
        s = codex()
        for i in range(40):
            s._bg_add("c%d" % i)
        s._bg_add("c39")
        self.assertEqual(len(s.bg), 32)
        s._bg_drop("nope")
        self.assertEqual(len(s.bg), 32)


class AcpBgTest(unittest.TestCase):
    def upd(self, s, **u):
        s.on({"method": "session/update", "params": {"sessionId": "S", "update": u}})

    def test_a_running_execute_tool_is_background_work_until_completed(self):
        s = acp()
        self.upd(s, sessionUpdate="tool_call", toolCallId="x1", kind="execute", status="in_progress", title="npm run dev")
        self.assertEqual(s.bg, ("x1",))
        self.upd(s, sessionUpdate="tool_call", toolCallId="r1", kind="read", status="in_progress")
        self.assertEqual(s.bg, ("x1",), "読むだけの道具は数えない")
        self.upd(s, sessionUpdate="tool_call_update", toolCallId="x1", status="completed")
        self.assertEqual(s.bg, ())

    def test_a_failed_execute_tool_is_dropped(self):
        s = acp()
        self.upd(s, sessionUpdate="tool_call", toolCallId="x2", kind="execute", status="pending")
        self.upd(s, sessionUpdate="tool_call_update", toolCallId="x2", status="failed")
        self.assertEqual(s.bg, ())


class ReapUsesBgForEveryKindTest(unittest.TestCase):
    def test_reap_keeps_a_codex_or_acp_conversation_with_running_commands(self):
        import test_pc_remote_reapbg as R
        for s in (R.FakeSess(bg=("c1",)),):
            s = R.ReapBgTest().reap(pr.LIVE_IDLE_S + 60, s)
            self.assertFalse(s.closing, "裏の作業が残る会話は 30 分で閉じない（種類に依らず s.bg を見る）")


if __name__ == "__main__":
    unittest.main()


class CodexNewestSolTest(unittest.TestCase):
    """Codex の既定の型は models_cache.json の一番新しい sol（astra は選ばない・読めなければ控え）。"""

    def test_newest_listed_sol_by_number_and_never_astra(self):
        ms = [{"slug": "gpt-6.3-astra", "visibility": "list"}, {"slug": "gpt-6.2-sol", "visibility": "list"},
              {"slug": "gpt-6.10-sol", "visibility": "list"}, {"slug": "gpt-6.9-sol", "visibility": "list"},
              {"slug": "gpt-7-sol", "visibility": "hide"}, {"slug": "gpt-6.11-sol-mini", "visibility": "list"}, "x"]
        self.assertEqual(pr.codex_newest_sol(ms), "gpt-6.10-sol", "6.10 > 6.9・隠れた物と形の違う物は選ばない")
        self.assertIsNone(pr.codex_newest_sol([{"slug": "gpt-6.3-astra", "visibility": "list"}]))
        self.assertIsNone(pr.codex_newest_sol(None))

    def test_default_reads_the_cache_or_falls_back(self):
        import json, os, tempfile
        d = tempfile.mkdtemp()
        self.assertEqual(pr.codex_default_model(home=d), pr.CODEX_DEFAULT_MODEL, "ファイルが無ければ控え")
        with open(os.path.join(d, "models_cache.json"), "w", encoding="utf-8") as f:
            json.dump({"models": [{"slug": "gpt-6.4-sol", "visibility": "list"}, {"slug": "gpt-6.5-astra", "visibility": "list"}]}, f)
        self.assertEqual(pr.codex_default_model(home=d), "gpt-6.4-sol")
        self.assertEqual(pr.codex_model_pick("-", False, None) in (pr.codex_default_model(), pr.CODEX_DEFAULT_MODEL), True)
        self.assertNotIn("astra", pr.codex_model_pick("gpt-6.5-astra", False))
