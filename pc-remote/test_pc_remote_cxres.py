"""以前の試験: 順番待ち（Codex Desktop）で送れない Codex の会話へ、サーバーの Codex CLI（LiveCodex＝codex app-server）で
thread/resume して送る（借りる）。別の処理が開いている（thread-writer-locks の錠・thread/resume の「active writer」）間は送らない（inuse）。
本物の codex は使わない（偽の CLI＝testdata/fake_cli.py・偽の Codex の置き場）。test_pc_remote.py の道具を借りる。"""
import json
import os
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from unittest import mock

import pc_remote as pr
import test_pc_remote as T
from test_pc_remote import setUpModule, tearDownModule   # noqa: F401 — 昇格していない前提で回す（以前の固定）

TID = "019a0000-0000-7000-8000-0000000000ee"


class CodexHeldTest(unittest.TestCase):
    """codex_thread_held: 錠のファイルが無い・錠が取れる＝偽・錠が掛かっている＝真・番号の形が違う＝真。"""

    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        self.locks = os.path.join(self.dir.name, "thread-writer-locks")
        os.makedirs(self.locks)
        self.path = os.path.join(self.locks, TID + ".lock")

    def test_no_file_and_stale(self):
        self.assertFalse(pr.codex_thread_held(TID, root=self.dir.name))
        open(self.path, "wb").close()   # 落ちた処理の残り（錠は無い）
        self.assertFalse(pr.codex_thread_held(TID, root=self.dir.name))
        self.assertTrue(pr.codex_thread_held("../x", root=self.dir.name), "番号の形が違う＝送らない側")
        self.assertTrue(pr.codex_thread_held(None, root=self.dir.name))

    @unittest.skipUnless(os.name == "nt", "Windows の錠（msvcrt）")
    def test_locked(self):
        import msvcrt
        open(self.path, "wb").close()
        f = open(self.path, "rb")
        try:
            msvcrt.locking(f.fileno(), msvcrt.LK_NBLCK, 1)   # Codex が会話を開いている間の排他の錠の代わり
            self.assertTrue(pr.codex_thread_held(TID, root=self.dir.name))
            f.seek(0)
            msvcrt.locking(f.fileno(), msvcrt.LK_UNLCK, 1)
        finally:
            f.close()
        self.assertFalse(pr.codex_thread_held(TID, root=self.dir.name), "錠を外したら送れる")


class CodexResumeServerTest(unittest.TestCase):
    """サーバー: 読むだけだった Codex の会話（端末の codex＝source cli）に入力欄（印 o を外す）・送ると借りて thread/resume → turn/start・
    同じ lid のまま CLI の会話のカードになり、閉じたら読むだけのカードへ戻る・別の処理が開いていれば inuse・config で切。"""

    class Desk:   # Codex Desktop が無い PC の送る担当（順番待ちの道は使えない）
        def ready(self):
            return False

        def notes(self, tid):
            return []

    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        self.home = os.path.join(self.dir.name, "codex")
        day = os.path.join(self.home, "sessions", "2026", "12", "12")
        os.makedirs(day)
        self.work = os.path.join(self.dir.name, "作業")
        os.makedirs(self.work)
        self.proj = os.path.join(self.dir.name, "proj")
        os.makedirs(self.proj)
        self.roll = os.path.join(day, "rollout-2026-12-12T06-43-31-%s.jsonl" % TID)
        with open(self.roll, "w", encoding="utf-8") as f:
            f.write(T.cx_line("session_meta", id=TID, session_id=TID, timestamp=T.CX_T, cwd=self.work, originator="codex-tui",
                              cli_version="0.177.3", source="cli", model_provider="openai", history_mode="legacy")
                    + T.cx_line("event_msg", "task_started") + T.cx_line("event_msg", "user_message", message="端末で始めた会話")
                    + T.cx_line("event_msg", "agent_message", message="端末の答え") + T.cx_line("event_msg", "task_complete"))
        root = mock.patch.object(pr, "codex_root", lambda: self.home)   # 錠の置き場（thread-writer-locks）も偽の置き場
        root.start()
        self.addCleanup(root.stop)
        reap = mock.patch.object(pr, "LIVE_REAP_S", 3600)   # 片付けは試験が自分で呼ぶ
        reap.start()
        self.addCleanup(reap.stop)
        self.popens = []

        def popen(argv, cwd=None, env=None):
            env = dict(env or os.environ)
            env["FAKE_PROJ"] = self.proj
            self.popens.append((list(argv), cwd))
            return subprocess.Popen([sys.executable, T.FAKE_CLI, os.path.basename(argv[0])] + list(argv[1:]), stdin=subprocess.PIPE,
                                    stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, cwd=cwd, env=env)
        self.have = {"codex"}
        self.ag = pr.Agents(root=os.path.join(self.dir.name, "agents"), which=lambda k: "C:/bin/" + k if k in self.have else None,
                            runner=lambda *a, **k: None, http=lambda *a, **k: (_ for _ in ()).throw(OSError("x")),
                            conv_root=self.proj, popen=popen)
        self.addCleanup(self.ag.live_close_all)
        natives = pr.NativeCards([pr.CodexCards(root=self.home, every=0)])
        self.srv = pr.Server(pr.Pad(T.FakeInj()), port=0, keys=lambda: {"x7pro": T.KEY}, idle=2.0, cards=pr.CcdCards(dirs=lambda: [], every=0),
                             natives=natives, codex=self.Desk(), agents=self.ag, title_check=lambda: "warn",
                             fronter=lambda lid: self.fail("札の係で前に出さない"), sayer=lambda *a, **k: self.fail("Claude の窓へ打たない"))
        threading.Thread(target=self.srv.serve_forever, daemon=True).start()
        self.addCleanup(self.srv.close)
        self.lid = "local_" + TID
        self.lines = []
        orig = pr.log
        pr.log = self.lines.append
        self.addCleanup(setattr, pr, "log", orig)

    until = T.ConvOnlyServerTest.until

    def flags(self, c, v="5"):
        self.assertTrue(c.send("sessions " + v).startswith("ok "))
        line = self.until(c, lambda x: x.startswith("sessions ") and self.lid in x)
        items = [x.split(",") for x in line.split(" ")[1:] if x.startswith(self.lid + ",")]
        self.assertEqual(len(items), 1, "同じ lid は 1 枚だけ")
        c.conv = []
        return items[0][3]

    def csay(self, c, text, sec=10.0):
        c.conv = []
        self.assertTrue(c.send("csay %s %s" % (self.lid, pr.label_b64(text) if text else ".")).startswith("ok "))
        return self.until(c, lambda x: x.startswith("csaid %s " % self.lid), sec).split(" ")[2]

    def read(self, name):
        p = os.path.join(self.proj, name)
        if not os.path.exists(p):
            return []
        with open(p, encoding="utf-8") as f:
            return [json.loads(x) for x in f if x.strip()]

    def wait_idle(self, sec=8.0):
        end = time.time() + sec
        while time.time() < end:
            if self.ag.live_view(TID)["st"] != "busy":
                return
            time.sleep(0.05)
        self.fail("答え終わらない")

    def give_back(self):
        """借りた処理を閉じて片付ける（CODEX_RESUME_IDLE_S を過ぎた時と同じ道）。"""
        with mock.patch.object(pr, "CODEX_RESUME_IDLE_S", -1):
            self.ag.live_reap()
        s = self.ag.live.get(TID)
        end = time.time() + 5
        while s is not None and s.alive and time.time() < end:
            time.sleep(0.05)
        self.ag.live_reap()

    def test_flag_and_toggle(self):
        c = T.Client(self.srv.port)
        c.send("ping")
        self.assertNotIn("o", self.flags(c), "借りて送れる＝印 o を外す（入力欄を出す）")
        self.assertIn("o", self.flags(c, "4"), "sessions 4 の古い電話には今まで通り")
        self.srv.codex_resume = False
        self.assertIn("o", self.flags(c), "config の codex_resume: false で今まで通り読むだけ")
        self.assertEqual(self.csay(c, "送らない"), "ro")
        self.srv.codex_resume = True
        self.have.clear()
        self.assertNotIn("o", self.flags(c), "PATH の codex は 30 秒使い回す")
        self.srv._cx_exe = (None, False)
        self.assertIn("o", self.flags(c), "PATH に codex（CLI）が無い PC は読むだけ")
        self.assertEqual(self.csay(c, "送らない"), "ro")
        self.assertEqual(self.read("codex-start.txt"), [], "何も起こしていない")
        c.close()

    def test_send_resumes_and_gives_back(self):
        c = T.Client(self.srv.port)
        c.send("ping")
        self.assertEqual(self.csay(c, "続けて"), "ok")
        st = self.read("codex-start.txt")
        self.assertEqual(len(st), 1)
        self.assertEqual((st[0]["method"], st[0]["threadId"], st[0]["approvalPolicy"], st[0]["sandbox"], st[0]["approvalsReviewer"], st[0]["cwd"]),
                         ("thread/resume", TID, "untrusted", "workspace-write", "user", self.work),
                         "同じ Codex の会話の続き・聞く型（電話で許す）・作業フォルダは会話の物")
        self.assertEqual(st[0]["model"], pr.CODEX_DEFAULT_MODEL, "型は必ず渡す（渡さないと Codex の既定＝astra になる事がある・12/21）")
        self.wait_idle()
        self.assertEqual([x[0]["text"] for x in self.read("codex-input.txt")], ["続けて"])
        self.assertNotIn("effort", self.read("codex-turn.txt")[0])
        self.assertEqual(self.read("codex-turn.txt")[0]["model"], pr.CODEX_DEFAULT_MODEL, "turn/start にも型を載せる")
        # 借りている間は同じ lid の CLI の会話のカード（許可のボタン・止めるが出る）・パネルは Codex の記録を読む
        self.assertEqual(self.ag.threads[TID]["rollout"], self.roll)
        card = self.srv.cards.find(self.lid)
        self.assertEqual((card.get("agent"), card.get("live"), card.get("cxres")), ("xcli", True, True))
        self.assertEqual(pr.conv_file(card, agents=self.ag), self.roll)
        self.assertIsInstance(pr.conv_tail(card, self.roll).parse, pr.CodexParse)   # 読み手ごとの codex_blocks
        fl = self.flags(c, "7")
        self.assertIn("a", fl)
        self.assertIn("l", fl)
        # 2 つ目は借りた処理へそのまま（起こし直さない）
        self.assertEqual(self.csay(c, "二つ目"), "ok")
        self.wait_idle()
        self.assertEqual(len(self.read("codex-start.txt")), 1)
        self.assertEqual([p for p in self.popens if p[1] == self.work], [(["C:/bin/codex", "app-server"], self.work)], "起こしたのは 1 本だけ")
        # 使い終わったら閉じて返す＝読むだけのカード（入力欄は出したまま）へ戻る・起こし直しても借りたカードは読まない
        self.give_back()
        self.assertNotIn(TID, self.ag.threads)
        card = self.srv.cards.find(self.lid)
        self.assertIsNone(card.get("agent"))
        self.assertEqual(card.get("src"), "codex")
        self.assertNotIn("o", self.flags(c))
        # 次に送るとまた借りる
        self.assertEqual(self.csay(c, "三つ目"), "ok")
        self.wait_idle()
        self.assertEqual([x["method"] for x in self.read("codex-start.txt")], ["thread/resume", "thread/resume"])
        self.assertFalse(any("続けて" in x or "二つ目" in x or "三つ目" in x for x in self.lines), "記録に中身を書かない")
        c.close()

    def test_restart_does_not_keep_lent(self):
        self.assertEqual(self.ag.codex_adopt(TID, "借りる", self.work, "題", self.roll), "ok")
        self.wait_idle()
        with open(os.path.join(self.dir.name, "agents", "threads.json"), encoding="utf-8") as f:
            self.assertEqual(json.load(f)[TID]["rollout"], self.roll)
        ag2 = pr.Agents(root=os.path.join(self.dir.name, "agents"), which=lambda k: None)
        self.assertNotIn(TID, ag2.threads, "受け口を起こし直したら借りた会話は返す（読むだけの札へ戻る）")
        # 続きの番号を失った借りた会話は新しい会話で始めない
        with self.ag.lock:
            self.ag.threads[TID]["resume"] = None
        self.give_back()
        self.assertEqual(self.ag._live_go(TID, "x", False), "gone")

    def test_inuse_by_lock(self):
        if os.name != "nt":
            self.skipTest("Windows の錠（msvcrt）")
        import msvcrt
        locks = os.path.join(self.home, "thread-writer-locks")
        os.makedirs(locks)
        path = os.path.join(locks, TID + ".lock")
        open(path, "wb").close()
        c = T.Client(self.srv.port)
        c.send("ping")
        f = open(path, "rb")
        try:
            msvcrt.locking(f.fileno(), msvcrt.LK_NBLCK, 1)
            self.assertNotIn("o", self.flags(c), "入力欄は出す（送る時に訳を返す）")
            self.assertEqual(self.csay(c, "送らない"), "inuse")
            self.assertEqual(self.ag.codex_adopt(TID, "送らない", self.work, "題", self.roll), "inuse")
            f.seek(0)
            msvcrt.locking(f.fileno(), msvcrt.LK_UNLCK, 1)
        finally:
            f.close()
        self.assertEqual(self.read("codex-start.txt"), [], "起こしていない")
        self.assertNotIn(TID, self.ag.threads)
        self.assertEqual(self.csay(c, "空いた"), "ok", "錠が外れたら送れる（残ったファイルは見ない）")
        c.close()

    def test_inuse_by_resume_error(self):
        # 確かめと借りるの間に PC で開いた＝Codex が thread/resume を断る（本物 0.177.3 の字）
        with mock.patch.dict(os.environ, {"FAKE_FAIL_RESUME": "thread %s already has an active writer" % TID}):
            c = T.Client(self.srv.port)
            c.send("ping")
            self.assertEqual(self.csay(c, "送らない"), "inuse")
        self.assertNotIn(TID, self.ag.threads, "借りた札を残さない")
        end = time.time() + 5
        while TID in self.ag.live and time.time() < end:
            time.sleep(0.05)
        self.assertNotIn(TID, self.ag.live)
        self.assertNotIn("o", self.flags(c), "読むだけの札へ戻る（入力欄は出したまま）")
        c.close()

    def test_resume_other_error(self):
        with mock.patch.dict(os.environ, {"FAKE_FAIL_RESUME": "boom"}):
            self.assertEqual(self.ag.codex_adopt(TID, "x", self.work, "題", self.roll), "error")
        self.assertNotIn(TID, self.ag.threads)

    def test_gates(self):
        c = T.Client(self.srv.port)
        c.send("ping")
        self.assertEqual(self.csay(c, None), "nohint")
        for t in ("@file", "!cmd", "/nothere x"):
            self.assertEqual(self.csay(c, t), "unsafe", t)
        with open(self.roll, "a", encoding="utf-8") as f:
            f.write(T.cx_line("event_msg", "task_started"))
        self.assertEqual(self.csay(c, "考え中"), "running", "PC の別の画面で考え中＝送らない")
        with open(self.roll, "a", encoding="utf-8") as f:
            f.write(T.cx_line("event_msg", "turn_aborted"))
        self.assertEqual(self.csay(c, "止めた後"), "ok", "PC で止めた番の後は送ってよい（順番待ちの道と違う）")
        self.wait_idle()
        self.assertEqual(self.ag.codex_adopt(TID, "x", os.path.join(self.dir.name, "無い"), "題", self.roll), "nodir")
        self.assertEqual(self.ag.codex_adopt("x", "x", self.work, "題", self.roll), "gone")
        c.close()

    def test_strict_stops(self):
        self.srv.title_check = lambda: "strict"
        c = T.Client(self.srv.port)
        c.send("ping")
        self.assertEqual(self.csay(c, "止める"), "stop")
        self.assertEqual(self.read("codex-start.txt"), [])
        c.close()


if __name__ == "__main__":
    unittest.main()
