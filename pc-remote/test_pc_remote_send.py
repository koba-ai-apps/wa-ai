"""以前の試験: Claude のアプリへ送る道（カードの担当 say・hint）の「ウィンドウ・会話が見つからない」やり直し（1 回だけ・ウィンドウを前へ出し直す・セーバーを閉じた直後は長めに待つ）。
偽のカードの担当（sayer・hinter・fronter）・偽のスクリーンセーバー。実機の会話へは送らない。CLI の裏の会話の送り（入力欄の印・keep の範囲・送る記録）は test_pc_remote_clisay.py。"""
import time
import types
import unittest

import pc_remote as pr
import test_pc_remote as T
from test_pc_remote import setUpModule, tearDownModule   # noqa: F401 — 昇格していない前提で回す

LID = "local_0123abcd-0000-4000-8000-0123456789ab"


class Saver:
    """偽のスクリーンセーバー（InjectGuard の saver の形: running・close・how）。"""
    how = "fake"

    def __init__(self, on=False):
        self.on, self.closes = on, 0

    def running(self):
        return self.on

    def close(self):
        self.closes += 1
        self.on = False
        return True


class SayRetryTest(unittest.TestCase):
    def setUp(self):
        self.calls, self.fronts, self.hints = [], [], []
        self.results = []
        self.logged = []
        self._old = (pr.log, pr.SAY_RETRY_WAIT_S, pr.SAY_RETRY_SAVER_S)
        pr.log = self.logged.append
        pr.SAY_RETRY_WAIT_S, pr.SAY_RETRY_SAVER_S = 0.0, 0.0
        self.inj = T.FakeInj()
        card = {"lid": LID, "title": "アプリの会話", "cli": ["0123abcd-0000-4000-8000-0123456789ab"], "starred": False, "archived": False, "last": 5}
        self.srv = pr.Server(pr.Pad(self.inj), port=0, keys=lambda: {"x7pro": T.KEY}, idle=2.0,
                             cards=types.SimpleNamespace(live=lambda: [card], find=lambda lid: card if lid == LID else None),
                             sayer=self.say, hinter=self.hint, fronter=self.front, title_check=lambda: "warn")
        self.addCleanup(self.srv.close)
        self.addCleanup(self.restore)

    def restore(self):
        pr.log, pr.SAY_RETRY_WAIT_S, pr.SAY_RETRY_SAVER_S = self._old

    def say(self, target, text, check, send, **kw):
        self.calls.append((target, text))
        return self.results.pop(0) if self.results else ("ok", [])

    def hint(self, target, check, send, **kw):
        self.hints.append(target)
        return self.results.pop(0) if self.results else ("ok", ["hint: 候補"])

    def front(self, target):
        self.fronts.append(target)
        return "ok", []

    def run_say(self, text="こんにちは"):
        self.assertTrue(self.srv.pick_lock.acquire(blocking=False))
        return self.srv._say_run(None, text, "目印", held=True, lid=LID)

    def test_nosession_retried_once_then_ok(self):
        self.results = [("nosession", []), ("ok", [])]
        self.assertEqual(self.run_say(), "ok")
        self.assertEqual(len(self.calls), 2, "やり直しは 1 回")
        self.assertEqual(self.fronts, [LID], "窓を前へ出し直してからやり直す")
        self.assertTrue([m for m in self.logged if "やり直" in m and "nosession" in m])
        self.assertTrue([m for m in self.logged if "（やり直した）" in m], "結果の行にもやり直した印")
        self.assertFalse(self.srv.pick_lock.locked(), "錠は外す")

    def test_nowin_retried_once_then_still_fails_returns_word(self):
        self.results = [("nowin", []), ("nowin", []), ("ok", [])]
        self.assertEqual(self.run_say(), "nowin", "やり直しても駄目なら今の訳を返す")
        self.assertEqual(len(self.calls), 2, "3 回目は呼ばない（1 回だけ）")
        self.assertEqual(self.results, [("ok", [])])

    def test_nosession_then_nowin_returns_second_word(self):
        self.results = [("nosession", []), ("nowin", [])]
        self.assertEqual(self.run_say(), "nowin")
        self.assertEqual(len(self.calls), 2)

    def test_other_words_not_retried(self):
        for word in ("noq", "draft", "dirty", "window", "ime", "unsafe", "slow", "error", "nosent", "ok"):
            self.calls.clear()
            self.fronts.clear()
            self.results = [(word, [])]
            self.assertEqual(self.run_say(), word if word != "error" else "error")
            self.assertEqual(len(self.calls), 1, word)
            self.assertEqual(self.fronts, [], word)

    def test_not_retried_after_acting(self):
        """打った印（acting）が出た後の訳は、送ったかもしれない＝やり直さない。"""
        self.results = [("nosession", ["acting"])]
        self.assertEqual(self.run_say(), "nosession")
        self.assertEqual(len(self.calls), 1)

    def test_front_window_target_not_fronted_but_retried(self):
        """前のウィンドウ（書くパネルの候補）はカードの担当が自分で見る＝前へ出す呼びはせず、やり直しだけ。"""
        self.results = [("nowin", []), ("ok", ["hint: 候補"])]
        self.assertTrue(self.srv.pick_lock.acquire(blocking=False))
        self.assertEqual(self.srv._say_run(None, None, "目印", held=True), "ok")
        self.assertEqual(len(self.hints), 2, "候補（hint）の道も 1 回だけやり直す")
        self.assertEqual(self.fronts, [])

    def test_saver_closed_waits_longer(self):
        pr.SAY_RETRY_WAIT_S, pr.SAY_RETRY_SAVER_S = 0.0, 0.4
        saver = Saver(on=True)
        self.inj.guard = types.SimpleNamespace(saver=saver)
        self.results = [("nowin", []), ("ok", [])]
        t0 = time.time()
        self.assertEqual(self.run_say(), "ok")
        self.assertGreaterEqual(time.time() - t0, 0.35, "セーバーを閉じた直後は長めに待ってからやり直す（最初の係の前に閉じた分も数える）")
        self.assertEqual(saver.closes, 1, "最初の係の前で閉じた（やり直しの前は動いていない）")

    def test_no_saver_waits_short(self):
        pr.SAY_RETRY_WAIT_S, pr.SAY_RETRY_SAVER_S = 0.0, 5.0
        self.inj.guard = types.SimpleNamespace(saver=Saver(on=False))
        self.results = [("nosession", []), ("ok", [])]
        t0 = time.time()
        self.assertEqual(self.run_say(), "ok")
        self.assertLess(time.time() - t0, 2.0, "セーバーが無ければ短い待ち")

    def test_front_failure_still_retries(self):
        def boom(target):
            raise RuntimeError("x")
        self.srv.fronter = boom
        self.results = [("nosession", []), ("ok", [])]
        self.assertEqual(self.run_say(), "ok")
        self.assertEqual(len(self.calls), 2)

    def test_constants(self):
        self.assertEqual(pr.SAY_RETRY_WORDS, ("nosession", "nowin"))
        self.assertNotIn("ok", pr.CHOOSER_MAYBE_SENT[1:], "やり直す語は送ったかもしれない語ではない")
        self.assertTrue(set(pr.SAY_RETRY_WORDS).isdisjoint(pr.CHOOSER_MAYBE_SENT))


if __name__ == "__main__":
    unittest.main()
