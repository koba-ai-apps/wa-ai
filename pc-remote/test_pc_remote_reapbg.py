# -*- coding: utf-8 -*-
"""サーバーの live_reap が、裏の作業（裏の命令・サブエージェント）が残る CLI の会話を 30 分で閉じない事の試験。"""
import threading
import unittest
from unittest import mock

import pc_remote as pr


class FakeSess:
    def __init__(self, bg=(), used=0.0):
        self.alive = True
        self.busy = False
        self.closing = False
        self.bg = bg
        self.used = used
        self.closed = threading.Event()
        self.resume = None
        self.failed = False
        self.note = ""

    def expire(self, now):
        pass

    def perm_now(self):
        return None

    def close(self):
        self.alive = False
        self.closed.set()


class FakeAgents:
    live_reap = pr.Agents.live_reap

    def __init__(self, now, sessions):
        self._now = now
        self.lock = threading.Lock()
        self.live = dict(sessions)
        self.threads = {}

    def mono(self):
        return self._now

    def _save(self):
        pass


class ReapBgTest(unittest.TestCase):
    def reap(self, now, s):
        ag = FakeAgents(now, {"t1": s})
        ag.live_reap()
        s.closed.wait(2)
        return s

    def test_idle_without_bg_closes_after_30min(self):
        s = self.reap(pr.LIVE_IDLE_S + 1, FakeSess())
        self.assertTrue(s.closing)
        self.assertTrue(s.closed.is_set())

    def test_bg_left_keeps_open_past_30min(self):
        s = self.reap(pr.LIVE_IDLE_S + 60, FakeSess(bg=("task1",)))
        self.assertFalse(s.closing)
        self.assertTrue(s.alive)

    def test_bg_left_but_stuck_closes_after_cap(self):
        s = self.reap(pr.LIVE_BG_IDLE_S + 1, FakeSess(bg=("task1",)))
        self.assertTrue(s.closing)

    def test_cap_is_longer_than_idle(self):
        self.assertGreater(pr.LIVE_BG_IDLE_S, pr.LIVE_IDLE_S)

    def test_bg_finished_closes_again(self):
        s = self.reap(pr.LIVE_IDLE_S + 60, FakeSess(bg=()))
        self.assertTrue(s.closing)


if __name__ == "__main__":
    unittest.main()
