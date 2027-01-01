# -*- coding: utf-8 -*-
"""試験（直しを外すと落ちる）:
1 同じ題の Antigravity の会話は番号で切り替える（bysid） / 2 PATH に無い claude・codex の探し方は 1 つ /
3 threads.json・srvq.json が一時的に読めない間は上書きしない・壊れた物は .bad へ / 4 預かりの後送りの一時的な訳は待ちに戻す・later は二重に送らない /
5 鍵を取り消した端末の預かりは送らない / 6 共有の platform-tools の adb は他の人が書き換えられれば使わない / 7 CLI の会話が落ちても文を失わない。
本物の CLI・Antigravity・adb は使わない（偽の CLI＝testdata/fake_cli.py）。test_pc_remote.py の道具を借りる。"""
import builtins
import json
import os
import subprocess
import sys
import tempfile
import threading
import time
import types
import unittest
from unittest import mock

import pc_remote as pr
import test_pc_remote as T
import test_pc_remote_srvq as Q
from test_pc_remote import setUpModule, tearDownModule   # noqa: F401 — 昇格していない前提で回す（以前の固定）

LID = "local_aaaaaaaa-0000-4000-8000-000000000001"


def quiet(case):
    lines = []
    orig = pr.log
    pr.log = lines.append
    case.addCleanup(setattr, pr, "log", orig)
    return lines


def unreadable(path):
    """path を読む open だけを共有違反のように失敗させる（書く方はそのまま）。"""
    real = builtins.open
    want = os.path.normcase(os.path.abspath(path))

    def fake(p, mode="r", *a, **k):
        if "r" in mode and isinstance(p, str) and os.path.normcase(os.path.abspath(p)) == want:
            raise PermissionError(13, "sharing violation")
        return real(p, mode, *a, **k)
    return mock.patch.object(pr, "open", fake, create=True)


class AgyTwinTest(unittest.TestCase):
    """1: 同じ題・前方一致する題の Antigravity の会話がある時は、カードの担当へ bysid を渡す。"""

    A = "11111111-1111-4111-8111-111111111111"
    B = "22222222-2222-4222-8222-222222222222"
    C = "33333333-3333-4333-8333-333333333333"

    def server(self, rows, days=10 ** 6):
        import sqlite3
        from contextlib import closing
        quiet(self)
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        os.makedirs(os.path.join(d.name, "conversations"))
        with closing(sqlite3.connect(os.path.join(d.name, "conversation_summaries.db"))) as db, db:
            db.execute("CREATE TABLE conversation_summaries (conversation_id, title, last_modified_time, parent_conversation_id, "
                       "nesting_depth, step_count)")
            for sid, title, when in rows:
                db.execute("INSERT INTO conversation_summaries VALUES (?,?,?,?,?,?)", (sid, title, when, "", 0, 2))
                open(os.path.join(d.name, "conversations", sid + ".db"), "wb").close()
        self.calls = []
        natives = pr.NativeCards([pr.AntigravityCards(root=d.name, every=0, days=days)])
        srv = pr.Server(pr.Pad(T.FakeInj()), port=0, keys=lambda: {"x7pro": T.KEY}, idle=2.0,
                        cards=pr.CcdCards(dirs=lambda: [], every=0), natives=natives,
                        agy_sayer=lambda *a, **k: self.calls.append((a, k)) or ("ok", []), title_check=lambda: "warn")
        threading.Thread(target=srv.serve_forever, daemon=True).start()
        self.addCleanup(srv.close)
        return srv

    def send(self, srv, sid, title):
        self.assertTrue(srv.pick_lock.acquire(blocking=False))
        srv._agy_say_for("x7pro", "local_" + sid, sid, "文", "Antigravity・" + title)
        return self.calls[-1][1]

    def test_title_match_like_chooser(self):
        m = pr.agy_title_match
        self.assertTrue(m("アプリUIの点検と改良案 - ws - Antigravity", "アプリUIの点検と改良案"))
        self.assertTrue(m("アプリUIの点検と改良案の詳しい手順 - ws", "アプリUIの点検と改良案…"))
        self.assertFalse(m("1234567890 - ws", "1234567…"))
        self.assertFalse(m("別の会話 - アプリUIの点検", "アプリUIの点検"))

    def test_same_title_uses_sid(self):
        srv = self.server([(self.A, "同じ題の会話です", "2026-12-20 10:00:00+00:00"), (self.B, "同じ題の会話です", "2026-12-21 10:00:00+00:00"),
                           (self.C, "別の題の会話です", "2026-12-21 11:00:00+00:00")])
        self.assertEqual(self.send(srv, self.A, "同じ題の会話です"), {"bysid": True})
        self.assertEqual(self.send(srv, self.C, "別の題の会話です"), {}, "同じ題が他に無ければ今まで通り")

    def test_truncated_title_and_old_conversation(self):
        srv = self.server([(self.A, "アプリUIの点検と改良案…", "2026-12-21 10:00:00+00:00"),
                           (self.B, "アプリUIの点検と改良案の詳しい手順", "2020-01-01 10:00:00+00:00")], days=30000)
        self.assertEqual(self.send(srv, self.A, "アプリUIの点検と改良案…"), {"bysid": True}, "「…」で切れた題の前方一致")
        src = srv.natives.sources[0]
        src.days = 1   # B は一覧のウィンドウの外（アプリの左の一覧には残り得る）
        src.live()
        self.assertEqual(self.send(srv, self.A, "アプリUIの点検と改良案…"), {"bysid": True}, "一覧に出ない古い会話も見る")

    def test_permission_answer_uses_sid(self):
        srv = self.server([(self.A, "同じ題の会話です", "2026-12-20 10:00:00+00:00"), (self.B, "同じ題の会話です", "2026-12-21 10:00:00+00:00")])
        got = []
        srv.agy_permer = lambda *a, **k: got.append(k) or ("dry", [])
        p = {"idx": 3, "since": 5, "summary": "Check something", "chars": 3}
        card = {"lid": "local_" + self.A, "title": "Antigravity・同じ題の会話です", "file": "x"}
        with mock.patch.object(pr, "agy_perm_try", lambda f: (True, p)):
            srv._agy_perm_press("local_" + self.A, "r1", p, card, True, live=False)
        self.assertEqual(got, [{"dry": True, "bysid": True}])

    def test_chooser_argv(self):
        got = []

        def runner(argv, **kw):
            got.append(argv)
            return types.SimpleNamespace(stdout=b"dry\n")
        pr.chooser_agy_say("s", "文", "題", chooser="x.exe", run=runner, bysid=True)
        pr.chooser_agy_perm("s", "題", "要約", True, chooser="x.exe", run=runner, bysid=True)
        pr.chooser_agy_say("s", "文", "題", chooser="x.exe", run=runner)
        self.assertEqual([a[-1] for a in got], ["bysid", "bysid", "enter"])

    def test_chooser_source_wires_sid_check(self):
        with open(os.path.join(os.path.dirname(os.path.abspath(pr.__file__)), "chooser.cs"), encoding="utf-8-sig") as f:
            src = f.read()
        say = src[src.index("static string AgySay("):src.index("// ---- Antigravity Desktop の許可待ち")]
        self.assertIn("AgySwitchSession(w, ref doc, sid, title, false, bysid)", say)
        self.assertEqual(say.count("AgyOnConv(doc, bysid, sid, title)"), 3, "開く前・打つ直前・送る直前")
        self.assertNotIn("AgyTitleMatch", say, "題だけで決める確かめを残さない")
        perm = src[src.index("static string AgyPermWindow("):src.index("static void Probe()")]
        self.assertIn("AgySwitchSession(w, ref doc, sid, title, true, bysid)", perm)
        self.assertIn('a[i] == "bysid"', src)


class CliWhichTest(unittest.TestCase):
    """2: PATH に無い claude・codex は公式の置き場から（新しい会話・起こし直しの Agents.exe も一覧と同じ）。"""

    def setUp(self):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        self.home = d.name
        self.claude = os.path.join(d.name, ".local", "bin", "claude.exe")
        self.codex = os.path.join(d.name, "Roaming", "npm", "codex.cmd")
        for p in (self.claude, self.codex):
            os.makedirs(os.path.dirname(p))
            with open(p, "wb") as f:
                f.write(b"x")
        os.makedirs(os.path.join(d.name, "empty"))
        env = mock.patch.dict(os.environ, {"PATH": os.path.join(d.name, "empty"), "USERPROFILE": d.name, "HOME": d.name,
                                           "APPDATA": os.path.join(d.name, "Roaming"), "LOCALAPPDATA": os.path.join(d.name, "Local")})
        env.start()
        self.addCleanup(env.stop)
        quiet(self)

    def same(self, got, want):
        self.assertIsNotNone(got)
        self.assertEqual(os.path.normcase(got), os.path.normcase(want))

    def test_one_lookup(self):
        ag = pr.Agents(root=os.path.join(self.home, "agents"))
        self.same(ag.exe("ccli"), self.claude)
        self.same(ag.exe("claude"), self.claude)
        self.same(pr.claude_which(), self.claude)
        self.same(pr.find_claude_cli(), self.claude)
        if os.name == "nt":
            self.same(ag.exe("xcli"), self.codex)
            self.same(ag.exe("codex"), self.codex)
            self.same(pr.find_codex_cli(), self.codex)
            self.assertTrue(pr.installed_cli()["codex"])

    def test_windowsapps_alias_is_not_used(self):
        alias = "C:\\Users\\x\\AppData\\Local\\Microsoft\\WindowsApps\\claude.exe"
        self.same(pr.cli_which("claude", which=lambda k: alias), self.claude)
        os.remove(self.claude)
        self.assertIsNone(pr.cli_which("claude", which=lambda k: alias))


class UnreadableStoreTest(unittest.TestCase):
    """3: threads.json・srvq.json を一時的に読めない間は書かない・読めたら合わせる・壊れた中身は .bad へ。"""

    def setUp(self):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        self.dir = d.name
        self.lines = quiet(self)

    def threads(self):
        tid = "aaaaaaaa-0000-4000-8000-000000000001"
        root = os.path.join(self.dir, "agents")
        os.makedirs(root)
        path = os.path.join(root, "threads.json")
        with open(path, "w", encoding="utf-8") as f:
            json.dump({tid: {"kind": "claude", "title": "前の会話", "created": 1, "last": int(time.time() * 1000), "resume": None, "error": ""}}, f)
        with open(os.path.join(root, tid + ".jsonl"), "w", encoding="utf-8") as f:
            f.write("")
        return tid, root, path

    def test_threads_unreadable_then_merged(self):
        tid, root, path = self.threads()
        with open(path, "rb") as f:
            was = f.read()
        new = "bbbbbbbb-0000-4000-8000-000000000002"
        with unreadable(path):
            ag = pr.Agents(root=root, which=lambda k: None)
            self.assertEqual(ag.threads, {})
            with ag.lock:
                ag.threads[new] = {"kind": "claude", "title": "新しい", "created": 2, "last": 2, "resume": None, "error": ""}
                ag._save()
            with open(os.path.join(root, "threads.json"), "rb") as f:
                pass
        with open(path, "rb") as f:
            self.assertEqual(f.read(), was, "読めていない元を上書きしない")
        with ag.lock:
            ag._save()
        with open(path, encoding="utf-8") as f:
            self.assertEqual(sorted(json.load(f)), sorted([tid, new]), "読めたら合わせて書く")

    def test_threads_broken_moved_aside(self):
        _, root, path = self.threads()
        with open(path, "w", encoding="utf-8") as f:
            f.write("{壊れた")
        ag = pr.Agents(root=root, which=lambda k: None)
        self.assertEqual(ag.threads, {})
        bad = [x for x in os.listdir(root) if x.startswith("threads.json.bad-")]
        self.assertEqual(len(bad), 1)
        with open(os.path.join(root, bad[0]), encoding="utf-8") as f:
            self.assertEqual(f.read(), "{壊れた", "中身は消さない")
        self.assertEqual(len([x for x in self.lines if "threads.json が壊れている" in x]), 1)

    def test_srvq_unreadable_then_merged(self):
        path = os.path.join(self.dir, "srvq.json")
        old = pr.SrvQueue(path).add(LID, "x7pro", "前に預かった文")
        with open(path, "rb") as f:
            was = f.read()
        with unreadable(path):
            q = pr.SrvQueue(path)
            self.assertEqual(q.snapshot(), {})
            new = q.add(LID, "x7pro", "読めない間の文")
        with open(path, "rb") as f:
            self.assertEqual(f.read(), was, "読めていない元を上書きしない")
        q.reload()
        self.assertEqual([x["id"] for x in q.snapshot()[LID]], [old, new], "前の文が先")
        self.assertEqual([x["id"] for x in pr.SrvQueue(path).snapshot()[LID]], [old, new])

    def test_srvq_broken_moved_aside(self):
        path = os.path.join(self.dir, "srvq.json")
        with open(path, "w", encoding="utf-8") as f:
            f.write("{壊れた")
        q = pr.SrvQueue(path)
        q.add(LID, "x7pro", "次の文")
        bad = [x for x in os.listdir(self.dir) if x.startswith("srvq.json.bad-")]
        self.assertEqual(len(bad), 1)
        with open(os.path.join(self.dir, bad[0]), encoding="utf-8") as f:
            self.assertEqual(f.read(), "{壊れた")


class LateWordsTest(unittest.TestCase):
    """4: 打つ前に断った一時的な訳は待ちへ戻す・打ったかもしれない訳は待たない・later は渡し済み。"""

    def setUp(self):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        quiet(self)
        self.q = pr.SrvQueue(os.path.join(d.name, "srvq.json"))

    def finish(self, word):
        iid = self.q.add(LID, "x7pro", word)
        self.q.claim(iid)
        got = self.q.finish(iid, word)
        it = self.q.get(iid)
        if it is not None:
            self.q.drop(iid)
        return got, it and it["why"]

    def test_words(self):
        for w in ("draft", "window", "ime"):
            self.assertEqual(self.finish(w), ("wait", w))
        for w in ("nosent", "diff", "dirty", "error", "slow"):
            self.assertEqual(self.finish(w)[0], "fail", w)
        self.assertEqual(self.finish("later")[0], "done", "CLI の処理が預かった＝送れませんでしたにしない")

    def test_direct_say_is_not_queued(self):
        srv = types.SimpleNamespace(srvq=self.q, _rwhy_word=lambda *a: False, _srvq_put=lambda *a: "queued")
        for w in ("draft", "window", "ime"):
            self.assertEqual(pr.Server._srvq_catch(srv, "x7pro", LID, w, ("文", False, None)), w, "今すぐの送りは訳を返す")


class ReviewUnitTest(unittest.TestCase):
    """間を広げる・Codex の断り・記録の間引き・読めない間の上限。"""

    def setUp(self):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        self.dir = d.name
        self.lines = quiet(self)

    def test_late_refusals_back_off(self):
        now = [100.0]
        q = pr.SrvQueue(os.path.join(self.dir, "srvq.json"), mono=lambda: now[0])
        q.add(LID, "x7pro", "文")
        word = ["draft"]
        fake = types.SimpleNamespace(srvq=q, _tl=threading.local(), _srvq_purge=lambda: None, _srvq_send=lambda it: word[0])

        def waited():
            start = now[0]
            pr.Server._srvq_tick(fake)
            while not q.ready():
                now[0] += 1.0
            return now[0] - start
        self.assertEqual([waited() for _ in range(6)], [30, 60, 120, 300, 600, 600])
        word[0] = "running"
        waited()
        word[0] = "window"
        self.assertEqual(waited(), 600, "別の待ちの訳を挟んでも断られた数は残る")
        for done in ("ok", "gone"):   # 送れた・送れなかった＝数え直す
            word[0] = done
            pr.Server._srvq_tick(fake)
            self.assertNotIn(LID, q.late, done)
            q.add(LID, "x7pro", "次")
            now[0] += 100.0
            word[0] = "draft"
            self.assertEqual(waited(), 30, done)

    def test_late_count_goes_with_the_last_waiting_text(self):
        now = [1000.0]
        q = pr.SrvQueue(os.path.join(self.dir, "srvq.json"), clock=lambda: now[0])

        def refused():
            iid = q.add(LID, "x7pro", "文")
            q.late_defer(LID)
            return iid
        for gone in (q.rekeyed, q.discard, q.drop):
            gone(refused())
            self.assertNotIn(LID, q.late, gone.__name__)
        refused()
        now[0] += pr.SRVQ_TTL_S + 1
        q.expire()
        self.assertNotIn(LID, q.late, "expire")

    def test_codex_refused_steer_keeps_text(self):
        kept = []
        fake = types.SimpleNamespace(ag=types.SimpleNamespace(lock=threading.RLock()), calls={7: "steer"}, steers={7: "差し込み"},
                                     later=lambda t: False, tid="aaaaaaaa", note="", _keep_lost=lambda texts, why="error": kept.append((texts, why)))
        pr.LiveCodex.on(fake, {"id": 7, "error": {"message": "no"}})
        self.assertEqual(kept, [(["差し込み"], "error")])

    def test_unmovable_broken_file_is_logged_once(self):
        path = os.path.join(self.dir, "srvq.json")
        root = os.path.join(self.dir, "agents")
        os.makedirs(root)
        for p in (path, os.path.join(root, "threads.json")):
            with open(p, "w", encoding="utf-8") as f:
                f.write("{壊れた")

        def refuse(*a, **k):
            raise PermissionError(13, "locked")
        with mock.patch.object(pr, "bad_aside", refuse):
            q = pr.SrvQueue(path)
            ag = pr.Agents(root=root, which=lambda k: None)
            for _ in range(3):
                q.reload()
                with ag.lock:
                    ag._load()
        self.assertEqual(len([x for x in self.lines if "壊れた srvq.json を移せない" in x]), 1)
        self.assertEqual(len([x for x in self.lines if "壊れた threads.json を移せない" in x]), 1)

    def test_over_limit_while_unreadable_drops_nothing(self):
        path = os.path.join(self.dir, "srvq.json")
        q = pr.SrvQueue(path)
        for i in range(2):
            q.add(LID, "x7pro", "前%d" % i)
        with mock.patch.object(pr, "SRVQ_ALL_MAX", 3):
            with unreadable(path):
                q = pr.SrvQueue(path)
                for i in range(2):
                    self.assertIsNotNone(q.add(LID, "x7pro", "後%d" % i))
            q.reload()
            self.assertEqual([x["text"] for x in q.snapshot()[LID]], ["前0", "前1", "後0", "後1"], "受けた文は黙って落とさない")
            self.assertIsNone(q.add(LID, "x7pro", "越えている間"), "新しい文は断る")

    def test_chooser_url_read_survives_com_error(self):
        with open(os.path.join(os.path.dirname(os.path.abspath(pr.__file__)), "chooser.cs"), encoding="utf-8-sig") as f:
            src = f.read()
        body = src[src.index("static string AgyDocUrl("):src.index("static bool AgyOnConv(")]
        self.assertIn("catch (COMException) { return null; }", body)


class ServerQueueTest(Q.SrvQServerTest):
    """4・5・7: サーバーの道で（Q のサーバーの道具を借りる）。"""

    def idle_lid(self, c):
        lid = self.start(c, "最初")
        self.busy(lid, False)
        return lid

    def test_tick_keeps_draft_waiting(self):
        c = Q.client(self.srv.port)
        c.send("ping")
        lid = self.idle_lid(c)
        iid = self.srv.srvq.add(lid, "x7pro", "文")
        with mock.patch.object(self.srv, "_srvq_send", lambda it: "draft"):
            self.srv._srvq_tick()
        it = self.srv.srvq.get(iid)
        self.assertEqual((it["state"], it["why"]), ("wait", "draft"))
        self.assertGreater(self.srv.srvq.tried[lid], time.monotonic() + pr.SRVQ_BOX_RETRY_S - 2, "PC の画面を 5 秒ごとに動かさない")
        c.close()

    def test_queued_text_records_key_mark(self):
        c = Q.client(self.srv.port)
        c.send("ping")
        lid = self.start(c, "長く考えて")
        self.busy(lid)
        self.assertTrue(c.send("srvq 1").startswith("ok "))
        self.say(c, lid, "後で", "queued")
        self.assertEqual(self.srv.srvq.snapshot()[lid][0]["km"], pr.own_mark(T.KEY))
        with open(self.qpath, encoding="utf-8") as f:
            self.assertNotIn(T.KEY.hex(), f.read(), "鍵は書かない")
        c.close()

    def test_revoked_and_rekeyed_texts(self):
        c = Q.client(self.srv.port)
        c.send("ping")
        lid = self.idle_lid(c)
        c.close()
        q = self.srv.srvq
        stale = q.add(lid, "x7pro", "作り直す前の鍵の文", km=pr.own_mark(b"\x01" * 32))
        gone = q.add(lid, "nobody", "取り消した端末の文", km=pr.own_mark(b"\x02" * 32))
        old = q.add(lid, "renamed", "印の無い前の版の文")
        with mock.patch.object(self.srv, "_srvq_send", lambda it: self.fail("送らない")):
            with mock.patch.object(q, "ready", lambda: []):
                self.srv._srvq_tick()
                self.srv._srvq_tick()
        it = q.get(stale)
        self.assertEqual((it["state"], it["why"], it["text"]), ("fail", "rekey", "作り直す前の鍵の文"), "同じ名前の連携し直し＝本文を残す")
        self.assertIsNone(q.get(gone))
        self.assertIsNone(q.get(old))
        self.assertEqual(sorted((n["id"], n["why"]) for n in q.notes), sorted([("x" + gone, "revoked"), ("x" + old, "revoked")]), "黙って消さない")
        self.assertIn("x" + gone, [a[0] for a in q.alerts()])
        self.assertIsNone(q.claim(stale), "自分からは送らない")
        self.assertTrue(any("作り直された" in x for x in self.lines) and any("取り消された" in x for x in self.lines))
        self.assertFalse(any("作り直す前の鍵の文" in x or "取り消した端末の文" in x for x in self.lines))

    def test_revoked_key_checked_just_before_send(self):
        c = Q.client(self.srv.port)
        c.send("ping")
        lid = self.idle_lid(c)
        c.close()
        iid = self.srv.srvq.add(lid, "x7pro", "送る直前に作り直し", km=pr.own_mark(b"\x01" * 32))
        with mock.patch.object(self.srv, "_srvq_purge", lambda: None):   # 見回りでなく送る直前の確かめ
            self.srv._srvq_tick()
        it = self.srv.srvq.get(iid)
        self.assertEqual((it["state"], it["why"]), ("fail", "rekey"), "送る直前の訳（revoked）で上書きしない")
        self.assertEqual(self.got(lid), ["最初"])

    def test_keys_not_a_table_is_unreadable(self):
        path = os.path.join(self.dir.name, "keys-list.json")
        with open(path, "w", encoding="utf-8") as f:
            f.write("[]")
        self.assertIsNone(pr._read_keys(path))
        iid = self.srv.srvq.add(LID, "x7pro", "文", km=pr.own_mark(T.KEY))
        keys = self.srv.keys
        self.srv.keys = pr.KeyCache(path)
        self.addCleanup(setattr, self.srv, "keys", keys)
        self.srv._srvq_tick()
        self.assertEqual(self.srv.srvq.get(iid)["state"], "wait", "捨てない・送らない")

    def gate_case(self, make_code):
        """カードの担当に断られた文の試し直し: PC を触っている間は担当を起こさず、空けば起こす。"""
        c = Q.client(self.srv.port)
        c.send("ping")
        lid = self.idle_lid(c)
        c.close()
        called, released = [], []
        self.srv.sayer = lambda *a, **k: called.append("say") or ("draft", [])
        self.srv.agy_sayer = lambda *a, **k: called.append("agy") or ("draft", [])
        iid = self.srv.srvq.add(lid, "x7pro", "文")
        self.srv.srvq.claim(iid)
        self.srv.srvq.finish(iid, "draft")
        real_release = self.srv.pad.release_all
        with mock.patch.object(self.srv, "_csay", lambda lid_, text, **k: make_code(lid_, text)), \
                mock.patch.object(self.srv.pad, "release_all", lambda: released.append(1) or real_release()):
            self.srv.pc_idle = lambda: 1.0
            for _ in range(3):
                self.srv.input_at = -1e18
                self.srv.srvq.tried.clear()
                self.srv._srvq_tick()
            self.assertEqual((called, released), ([], []), "触っている間は係を起こさない・離す事もしない")
            self.assertEqual(self.srv.srvq.get(iid)["why"], "draft")
            self.assertEqual(self.srv.srvq.late.get(lid, 0), 0, "起こしていない回は断られた数に入れない")
            self.assertFalse(self.srv.pick_lock.locked())
            self.srv.pc_idle = lambda: pr.CODEX_OPEN_IDLE_S + 1.0
            self.srv.input_at = -1e18
            self.srv.srvq.tried.clear()
            self.srv._srvq_tick()
        self.assertEqual(len(called), 1)
        self.assertEqual(self.srv.srvq.late.get(lid), 1)

    def test_other_wait_word_keeps_the_guard(self):
        """断られた後に別の待ちの訳を挟んでも・まだ訳の無い後ろの文でも、PC を触っている間は担当を起こさない。"""
        c = Q.client(self.srv.port)
        c.send("ping")
        lid = self.idle_lid(c)
        c.close()
        q = self.srv.srvq
        first = q.add(lid, "x7pro", "一つ目")
        second = q.add(lid, "x7pro", "二つ目")
        q.claim(first)
        q.finish(first, "draft")
        q.late_defer(lid)
        q.claim(first)
        q.finish(first, "running")
        self.srv.sayer = lambda *a, **k: self.fail("係を起こさない")
        self.srv.pc_idle = lambda: 1.0
        with mock.patch.object(self.srv, "_csay", lambda lid_, text, **k: ("csay", lid_, text, "目印", "題")):
            for iid, why in ((first, "running"), (second, "busy")):
                self.srv.input_at = -1e18
                q.tried.clear()
                self.srv._srvq_tick()
                it = q.get(iid)
                self.assertEqual((it["state"], it["why"]), ("wait", why))
                q.drop(iid)

    def test_busy_pc_does_not_start_chooser_for_claude_app(self):
        self.gate_case(lambda lid, text: ("csay", lid, text, "目印", "題"))

    def test_busy_pc_does_not_start_chooser_for_antigravity_app(self):
        self.gate_case(lambda lid, text: ("agysay", lid, lid[len("local_"):], text, "Antigravity・題"))

    def test_mode_mismatch_keeps_first_text(self):
        with mock.patch.dict(os.environ, {"FAKE_CLAUDE_MODE": "bypassPermissions", "FAKE_CLAUDE_INIT_DELAY": "0.3"}):
            c = Q.client(self.srv.port)
            c.send("ping")
            lid = self.start(c, "最初の文です")
            end = time.time() + 10
            while time.time() < end and not self.lost_texts(lid):
                time.sleep(0.05)
            c.close()
        self.assertEqual(self.lost_texts(lid), {"最初の文です": ("fail", "error")})
        self.assertEqual(self.got(lid), [], "CLI へは渡していない")

    def test_old_format_and_unreadable_keys(self):
        c = Q.client(self.srv.port)
        c.send("ping")
        lid = self.idle_lid(c)
        c.close()
        iid = self.srv.srvq.add(lid, "x7pro", "前の版の預かり")   # 鍵の印なし
        path = os.path.join(self.dir.name, "keys-broken.json")
        with open(path, "w", encoding="utf-8") as f:
            f.write("{書きかけ")
        keys = self.srv.keys
        self.srv.keys = pr.KeyCache(path)
        self.srv._srvq_tick()
        self.assertEqual(self.srv.srvq.get(iid)["state"], "wait", "keys.json を読めない間は捨てない・送らない")
        self.srv.keys = keys
        self.srv.srvq.tried.clear()
        self.srv._srvq_tick()
        self.busy(lid, False)
        self.assertEqual(self.got(lid), ["最初", "前の版の預かり"], "印の無い預かりは名前の鍵があれば送る")

    def lost_texts(self, lid):
        return {x["text"]: (x["state"], x["why"]) for x in self.srv.srvq.snapshot().get(lid, [])}

    def kill(self, lid):
        s = self.ag.live[lid[len("local_"):]]
        s.p.kill()
        s.reader.join(10)
        return s

    def test_crash_keeps_steered_and_held_texts(self):
        self.no_steer.stop()
        c = Q.client(self.srv.port)
        c.send("ping")
        lid = self.start(c, "長く考えて")
        self.busy(lid)
        s = self.ag.live[lid[len("local_"):]]
        with self.ag.lock:
            s.inj = list(s.inj) + ["差し込んだ文"]
        self.assertTrue(s.later("番の後の文"))
        self.kill(lid)
        self.assertEqual(self.lost_texts(lid), {"差し込んだ文": ("fail", "unsure"), "番の後の文": ("fail", "error")},
                         "渡し済み＝届いたか分からない・預かり＝渡していない")
        self.assertFalse(any("差し込んだ文" in x or "番の後の文" in x for x in self.lines), "記録に中身を書かない")
        c.close()

    def test_failed_turn_keeps_held_texts(self):
        c = Q.client(self.srv.port)
        c.send("ping")
        lid = self.start(c, "長く考えて")
        self.busy(lid)
        s = self.ag.live[lid[len("local_"):]]
        self.assertTrue(s.later("失敗した番の後の文"))
        s.done("CLI の失敗（test）")
        self.assertEqual(self.lost_texts(lid), {"失敗した番の後の文": ("fail", "error")})
        c.close()

    def test_crash_without_queue_keeps_text_in_conversation(self):
        c = Q.client(self.srv.port)
        c.send("ping")
        lid = self.start(c, "長く考えて")
        self.busy(lid)
        s = self.ag.live[lid[len("local_"):]]
        self.assertTrue(s.later("本文を残す"))
        self.srv.srvq = None
        self.kill(lid)
        self.assertIn("本文を残す", self.ag.live_view(lid[len("local_"):])["note"])
        c.close()


for _name in dir(Q.SrvQServerTest):   # 借りた組の試験はここでは回さない（test_pc_remote_srvq で回る）
    if _name.startswith("test_") and _name not in ServerQueueTest.__dict__:
        setattr(ServerQueueTest, _name, None)


class AdbSharedTest(unittest.TestCase):
    """6: 共有の platform-tools は、管理者・SYSTEM・自分以外が書き換えられれば使わない。"""

    ME = "S-1-5-21-1-2-3-1001"

    def test_acl_rule(self):
        ok = [(0, 0x10, 0x1F01FF, "S-1-5-32-544"), (0, 0x10, 0x1F01FF, "S-1-5-18"), (0, 0x10, 0x1F01FF, self.ME),
              (0, 0x10, 0x1200A9, "S-1-5-32-545"), (0, 0x1B, 0xE0010000, "S-1-5-11")]
        self.assertTrue(pr.acl_only_mine("S-1-5-32-544", ok, self.ME))
        for aces in (ok + [(0, 0x10, 0x1301BF, "S-1-5-11")], ok + [(0, 0, 0x2, "S-1-1-0")], ok + [(5, 0, 0x40000, "")], None):
            self.assertFalse(pr.acl_only_mine("S-1-5-32-544", aces, self.ME), aces)
        self.assertFalse(pr.acl_only_mine("S-1-5-21-1-2-3-1002", ok, self.ME), "他の利用者の持ち物")

    def setup_dirs(self):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        shared = os.path.join(d.name, "shared", "platform-tools").replace("\\", "/")
        os.makedirs(shared)
        with open(os.path.join(shared, "adb.exe"), "wb") as f:
            f.write(b"x")
        p = mock.patch.object(pr.shutil, "which", lambda *a, **k: None)
        p.start()
        self.addCleanup(p.stop)
        env = mock.patch.dict(os.environ, {"USERPROFILE": d.name, "HOME": d.name})
        env.start()
        self.addCleanup(env.stop)
        pr._adb_said.discard(shared)
        return d.name, shared

    @unittest.skipUnless(os.name == "nt", "Windows の置き場の当て")
    def test_refused_folder_is_not_used_and_logged_once(self):
        home, shared = self.setup_dirs()
        lines = quiet(self)
        with mock.patch.object(pr, "adb_shared_ok", lambda *a, **k: False):
            got = pr.adb_path(shared=shared)
            pr.adb_path(shared=shared)
        self.assertEqual(os.path.normcase(got), os.path.normcase(os.path.join(home, "platform-tools", "adb.exe")))
        self.assertEqual(len([x for x in lines if x.startswith("adb: ")]), 1)

    @unittest.skipUnless(os.name == "nt", "Windows の ACL")
    def test_real_acl(self):
        _, shared = self.setup_dirs()
        quiet(self)
        self.assertEqual(pr.adb_path(shared=shared), shared + "/adb", "自分と管理者だけが書ける所は使う")
        icacls = pr.sys_exe("icacls")
        r = subprocess.run([icacls, os.path.join(shared, "adb.exe"), "/grant", "*S-1-5-11:(M)"], capture_output=True,
                           creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
        self.assertEqual(r.returncode, 0)
        self.assertNotEqual(pr.adb_path(shared=shared), shared + "/adb", "他の利用者が書き換えられる")


if __name__ == "__main__":
    unittest.main()
