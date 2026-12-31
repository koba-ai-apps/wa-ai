"""普通の Antigravity の CLI の会話（~/.gemini/antigravity-cli だけにある会話）へ借りて送る道の試験。
サーバーの agy で session/resume → session/prompt で送る。ターミナルが会話を開いている間（presence/<番号>.lock の錠）は送らない・
送っている間に開いたら止める・アプリにある会話はアプリの道のまま。本物の agy は使わない（偽の CLI＝testdata/fake_cli.py・錠は本物）。
test_pc_remote.py の道具を借りる。"""
import json
import os
import pathlib
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from contextlib import closing
from unittest import mock

import msg
import pc_remote as pr
import test_pc_remote as T
from test_pc_remote import setUpModule, tearDownModule   # noqa: F401 — 昇格していない前提で回す（以前の固定）

SID = "cccccccc-3333-4333-8333-333333333333"
WIN = unittest.skipUnless(sys.platform == "win32", "ターミナルの錠の形を確かめたのは Windows だけ")
TABLE = {"models": [{"id": "gemini-4-neon", "name": "Gemini 4 Neon", "efforts": ["low", "medium", "high"], "def_effort": None},
                    {"id": "gemini-4-carbon", "name": "Gemini 4 Carbon", "efforts": ["low", "high"], "def_effort": None},
                    {"id": "gemini-9-pro", "name": "Gemini 9 Pro", "efforts": ["high"], "def_effort": None}],
         "def_model": "gemini-4-neon", "perms": ["ask", "auto", "plan"]}


def hold_lock(test, path):
    """端末の agy の代わりに錠を掛ける。返り値を呼ぶと外す。"""
    import msvcrt
    f = open(path, "a+b")
    f.seek(0)
    msvcrt.locking(f.fileno(), msvcrt.LK_NBLCK, 1)
    done = []

    def release():
        if not done:
            done.append(True)
            f.seek(0)
            msvcrt.locking(f.fileno(), msvcrt.LK_UNLCK, 1)
            f.close()
    test.addCleanup(release)
    return release


class CliPlace:
    """偽の ~/.gemini（antigravity＝アプリ・antigravity-cli＝CLI）。"""

    def make(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        self.gem = os.path.join(self.dir.name, "home", ".gemini")
        self.app = os.path.join(self.gem, "antigravity")
        self.base = os.path.join(self.gem, "antigravity-cli")
        for r in (self.app, self.base):
            os.makedirs(os.path.join(r, "conversations"))
        self.presence = os.path.join(self.base, "presence")
        os.makedirs(self.presence)
        self.lock = os.path.join(self.presence, SID + ".lock")
        self.work = os.path.join(self.dir.name, "作業")
        os.makedirs(self.work)
        self.dbf = self.conversation(self.base)
        self.record("gemini-4-carbon-low")

    def record(self, model):
        """会話の記録（brain の transcript）＝最後の返事のモデル。None＝記録にモデルが無い。"""
        logs = os.path.join(self.base, "brain", SID, ".system_generated", "logs")
        os.makedirs(logs, exist_ok=True)
        rows = [{"type": "USER_INPUT", "content": "x"}, {"type": "PLANNER_RESPONSE", "content": "1", "model": "gemini-4-neon-high"},
                {"type": "PLANNER_RESPONSE", "content": "2"}]
        if model:
            rows.append({"type": "PLANNER_RESPONSE", "content": "3", "model": model})
        else:
            rows = rows[:1]
        with open(os.path.join(logs, "transcript.jsonl"), "w", encoding="utf-8") as f:
            f.write("".join(json.dumps(x) + "\n" for x in rows))

    def conversation(self, root, row=True, body=True, status=""):
        path = os.path.join(root, "conversations", SID + ".db")
        if body:
            with closing(sqlite3.connect(path)) as db, db:
                db.execute("CREATE TABLE IF NOT EXISTS steps (idx)")
        if row:
            with closing(sqlite3.connect(os.path.join(root, "conversation_summaries.db"))) as db, db:
                db.execute("""CREATE TABLE IF NOT EXISTS conversation_summaries (conversation_id text PRIMARY KEY, title text, step_count integer,
                    last_modified_time datetime, status text DEFAULT '', parent_conversation_id text DEFAULT '', nesting_depth integer DEFAULT 0,
                    not_fully_idle numeric DEFAULT 0, killed numeric DEFAULT 0, workspace_uris text DEFAULT '')""")
                db.execute("INSERT OR REPLACE INTO conversation_summaries (conversation_id, title, step_count, last_modified_time, status, workspace_uris) "
                           "VALUES (?,?,?,?,?,?)", (SID, "テストの会話", 4, time.strftime("%Y-%m-%d %H:%M:%S", time.gmtime(time.time() - 5)) + ".1+00:00",
                                                    status, json.dumps([pathlib.Path(self.work).as_uri()])))
        return path

    def cards(self, roots=None):
        c = pr.AntigravityCards(root=self.base, orca=[], every=0, days=10 ** 6)
        c.roots = roots or [self.app, self.base]
        return {x["cli"][0]: x for x in c._scan()}


class CliMarkTest(CliPlace, unittest.TestCase):
    def test_only_the_cli_has_it(self):
        self.make()
        card = self.cards()[SID]
        self.assertEqual(os.path.normcase(card["agycli"]), os.path.normcase(self.base))
        self.assertEqual(os.path.normcase(card["cwd"]), os.path.normcase(self.work))

    def test_the_app_also_has_it(self):
        """アプリの置き場に行・本体・brain のどれか 1 つでもあれば、アプリの道のまま（ウィンドウへ打つ会話と取り違えない）。"""
        for what in ("row", "body", "brain"):
            with self.subTest(what=what):
                self.make()
                if what == "brain":
                    os.makedirs(os.path.join(self.app, "brain", SID))
                else:
                    self.conversation(self.app, row=what == "row", body=what == "body")
                self.assertNotIn("agycli", self.cards()[SID])

    def test_the_app_only_conversation_has_no_mark(self):
        self.make()
        os.remove(self.dbf)
        os.remove(os.path.join(self.base, "conversation_summaries.db"))
        self.conversation(self.app)
        self.assertNotIn("agycli", self.cards()[SID])


class CliHeldTest(CliPlace, unittest.TestCase):
    def test_unknown_is_held(self):
        self.make()
        self.assertTrue(pr.agy_cli_held("x", self.base), "番号の形でない")
        self.assertTrue(pr.agy_cli_held(SID, self.app), "presence のフォルダが無い（錠を持たない古い agy）")
        os.makedirs(self.lock)   # 開けない（フォルダ）
        self.assertTrue(pr.agy_cli_held(SID, self.base))

    def test_not_windows_is_unknown(self):
        self.make()
        with mock.patch.object(pr.os, "name", "posix"):
            self.assertTrue(pr.agy_cli_held(SID, self.base))

    @WIN
    def test_lock(self):
        self.make()
        self.assertFalse(pr.agy_cli_held(SID, self.base), "錠のファイルが無い＝開いていない")
        with open(self.lock, "wb"):
            pass
        self.assertFalse(pr.agy_cli_held(SID, self.base), "閉じた後の残り")
        release = hold_lock(self, self.lock)
        self.assertTrue(pr.agy_cli_held(SID, self.base))
        release()
        self.assertFalse(pr.agy_cli_held(SID, self.base))


@WIN
class CliSayServerTest(CliPlace, unittest.TestCase):
    """サーバー: 読むだけだった CLI の会話のカードに入力欄・送るとサーバーの agy で借りて session/resume → session/prompt・閉じたら元のカードへ。"""

    def setUp(self):
        self.make()
        self.proj = os.path.join(self.dir.name, "proj")
        os.makedirs(self.proj)
        for name, value in (("LIVE_REAP_S", 3600), ("ORCA_WATCH_S", 0.1)):
            p = mock.patch.object(pr, name, value)
            p.start()
            self.addCleanup(p.stop)
        self.popens, self.on_popen, self.app_said = [], [], []

        def popen(argv, cwd=None, env=None):
            env = dict(env or os.environ)
            env["FAKE_PROJ"] = self.proj
            self.popens.append((list(argv), cwd))
            for f in self.on_popen:
                f()
            return subprocess.Popen([sys.executable, T.FAKE_CLI, os.path.basename(argv[0])] + list(argv[1:]), stdin=subprocess.PIPE,
                                    stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, cwd=cwd, env=env)
        self.have = {"agy"}
        self.ag = pr.Agents(root=os.path.join(self.dir.name, "agents"), which=lambda k: "C:/bin/" + k if k in self.have else None,
                            runner=lambda *a, **k: None, http=lambda *a, **k: (_ for _ in ()).throw(OSError("x")),
                            conv_root=self.proj, popen=popen)
        self.ag.gemini = self.gem
        self.addCleanup(self.ag.live_close_all)
        self.ag.opts["gcli"] = {"table": TABLE, "at": self.ag.mono(), "vchk": self.ag.mono()}
        self.ag._opts_kick = lambda *a, **k: None
        full = mock.patch.dict(os.environ, {"FAKE_AGY_FULL": "1"})   # 本物と同じ形（modes と configOptions）
        full.start()
        self.addCleanup(full.stop)
        source = pr.AntigravityCards(root=self.base, orca=[], every=0, days=10 ** 6)
        source.roots = [self.app, self.base]

        def app_sayer(*a, **k):
            self.app_said.append(a)
            return "nosession", []
        self.srv = pr.Server(pr.Pad(T.FakeInj()), port=0, keys=lambda: {"x7pro": T.KEY}, idle=2.0, cards=pr.CcdCards(dirs=lambda: [], every=0),
                             natives=pr.NativeCards([source]), agents=self.ag, title_check=lambda: "warn", agy_sayer=app_sayer,
                             fronter=lambda lid: "ok", sayer=lambda *a, **k: self.fail("Claude の窓へ打たない"))
        threading.Thread(target=self.srv.serve_forever, daemon=True).start()
        self.addCleanup(self.srv.close)
        self.lid = "local_" + SID
        self.lines = []
        orig = pr.log
        pr.log = self.lines.append
        self.addCleanup(setattr, pr, "log", orig)

    until = T.ConvOnlyServerTest.until

    def client(self):
        c = T.Client(self.srv.port)
        c.send("ping")
        self.addCleanup(c.close)
        return c

    def csaid(self, c, text, sec=15.0):
        c.conv = []
        self.assertTrue(c.send("csay %s %s" % (self.lid, pr.label_b64(text))).startswith("ok "))
        return self.until(c, lambda x: x.startswith("csaid %s " % self.lid), sec).split(" ")

    def csay(self, c, text, sec=15.0):
        return self.csaid(c, text, sec)[2]

    def plain_fake(self, **env):
        """modes も configOptions も言わない形の偽の agy（今の型が分からない）。"""
        p = mock.patch.dict(os.environ, dict(env, FAKE_AGY_FULL=""))
        p.start()
        self.addCleanup(p.stop)

    def sets(self):
        return [(x["params"]["configId"], x["params"]["value"]) for x in self.calls() if x["method"] == "session/set_config_option"]

    def kept(self):
        """渡せなかった文の行き先（サーバーの預かりの「送れませんでした」の行）を控える。"""
        got = []
        self.ag.lost = lambda lid, texts, why="error": got.append((lid, list(texts), why)) or True
        return got

    def calls(self):
        p = os.path.join(self.proj, "agy-calls.txt")
        if not os.path.exists(p):
            return []
        with open(p, encoding="utf-8") as f:
            return [json.loads(x) for x in f if x.strip()]

    def methods(self):
        return [x["method"] for x in self.calls() if x["method"]]

    def wait(self, cond, sec=8.0, why="待ちきれない"):
        end = time.time() + sec
        while time.time() < end:
            if cond():
                return
            time.sleep(0.05)
        self.fail(why)

    def idle(self):
        self.wait(lambda: self.ag.live_view(SID)["st"] == "idle")

    def adopt(self, text):
        return self.ag.agy_adopt(SID, text, self.work, "題", self.dbf, self.base, cli=True)

    def test_send_resumes_and_gives_back(self):
        c = self.client()
        card = self.srv.cards.find(self.lid)
        self.assertEqual(self.srv._can_words(card, "") & {"send", "via_borrow", "via_orca"}, {"send", "via_borrow"})
        self.assertFalse(self.srv._agy_can(card), "窓へ打つ道には入れない")
        self.assertEqual(self.csay(c, "OK とだけ答えて"), "ok")
        self.idle()
        self.assertEqual(self.popens, [(["C:/bin/agy", "acp"], self.work)], "既定の置き場で起こす・作業フォルダは会話の物")
        got = [(x["method"], (x["params"] or {}).get("sessionId")) for x in self.calls() if x["method"]]
        self.assertEqual(got[:2], [("initialize", None), ("session/resume", SID)])
        self.assertNotIn("session/new", self.methods(), "新しい会話は作らない")
        self.assertEqual(self.app_said, [], "アプリの窓へは打たない")
        t = self.ag.threads[SID]
        self.assertEqual((t["kind"], t["perm"], "slot" in t, os.path.normcase(t["agycli"])), ("gcli", "ask", False, os.path.normcase(self.base)))
        card = self.srv.cards.find(self.lid)
        self.assertEqual((card.get("agent"), card.get("live"), card.get("agres")), ("gcli", True, True))
        self.assertEqual(self.csay(c, "二つ目"), "ok")
        self.idle()
        self.assertEqual(len(self.popens), 1)
        self.assertEqual(self.methods().count("session/prompt"), 2, "1 回の送りは 1 回だけ渡る")
        with mock.patch.object(pr, "CODEX_RESUME_IDLE_S", -1):
            self.ag.live_reap()
        s = self.ag.live.get(SID)
        self.wait(lambda: s is None or not s.alive, 5)
        self.ag.live_reap()
        self.assertNotIn(SID, self.ag.threads, "使い終わったら返す")
        card = self.srv.cards.find(self.lid)
        self.assertIsNone(card.get("agent"))
        self.assertTrue(card.get("agycli"))
        self.assertFalse(any("OK とだけ" in x for x in self.lines), "記録に中身を書かない")

    def test_not_sent_while_a_terminal_has_it(self):
        release = hold_lock(self, self.lock)
        c = self.client()
        self.assertEqual(self.csay(c, "送らない"), "inuse")
        self.assertEqual(self.adopt("送らない"), "inuse")
        self.assertEqual((self.popens, self.app_said), ([], []), "起こさない・窓へも打たない")
        self.assertNotIn(SID, self.ag.threads)
        self.assertIn(pr.AGYCLI_INUSE_NOTE, "\n".join(self.lines))
        release()
        self.assertEqual(self.csay(c, "空いた"), "ok")
        self.idle()

    def test_terminal_opens_while_working(self):
        self.assertEqual(self.adopt("道具を使って"), "ok")
        self.wait(lambda: self.ag.live_view(SID)["perm"] is not None, why="許可の問いのカードが出ない")
        self.assertIn("dir /b", self.ag.live_view(SID)["perm"][1], "許可の問いはスマホ・PC 版から答えられる形")
        s = self.ag.live[SID]
        hold_lock(self, self.lock)
        self.wait(lambda: not s.alive, why="ターミナルが開いても止めない")
        self.assertEqual(s.note, pr.AGYCLI_INUSE_NOTE)
        self.assertIn("session/cancel", self.methods())
        self.assertEqual(self.ag.live_send(SID, "x"), "inuse")
        self.assertEqual(len(self.popens), 1)

    def test_every_send_looks_at_the_lock(self):
        """見回りが間に合わない時も、打つ前に錠を見る。"""
        with mock.patch.object(pr, "ORCA_WATCH_S", 3600):
            self.assertEqual(self.adopt("一つ目"), "ok")
            self.idle()
            hold_lock(self, self.lock)
            self.assertEqual(self.ag.live_send(SID, "二つ目"), "inuse")
            self.assertEqual(self.methods().count("session/prompt"), 1)

    def test_terminal_opens_while_the_conversation_is_opening(self):
        """会話を開く答えを待つ間にターミナルが開いた＝預かった文を渡さない。"""
        self.on_popen.append(lambda: hold_lock(self, self.lock))
        kept = self.kept()
        with mock.patch.object(pr, "ORCA_WATCH_S", 3600):
            self.assertEqual(self.adopt("渡さない"), "inuse", "渡していないのに ok と言わない")
        self.assertNotIn("session/prompt", self.methods())
        self.assertNotIn(SID, self.ag.threads)
        self.assertEqual(kept, [], "文は送った端末に残る（預かりの行と二重にしない）")

    def test_ok_only_after_the_text_is_handed_to_agy(self):
        self.assertEqual(self.adopt("渡す"), "ok")
        self.assertIn("session/prompt", self.methods(), "ok を返した時には渡し終わっている")

    def test_a_text_left_waiting_is_kept_when_the_conversation_cannot_open(self):
        """開くのを待っていた文（先に借りた端末の次の 1 通など）は、開けなければ本文を残す。"""
        kept = self.kept()
        with self.ag.lock:
            self.ag.threads[SID] = {"kind": "gcli", "title": "", "created": 0, "last": 0, "resume": SID, "error": "", "cwd": self.work,
                                    "model": "-", "effort": "-", "perm": "ask", "rollout": self.dbf, "agycli": self.base}
        with mock.patch.dict(os.environ, {"FAKE_AGY_FAIL_RESUME": "conversation not found", "FAKE_AGY_FAIL_CODE": "-32002"}):
            self.assertEqual(self.ag.live_send(SID, "預けた文"), "ok")
            self.wait(lambda: kept, why="本文が残らない")
        self.assertEqual(kept[0][:2], (self.lid, ["預けた文"]))

    def test_a_waiting_text_is_kept_when_a_terminal_opens_before_it_is_handed_over(self):
        """開くのを待っていた文を渡す直前にターミナルが開いた＝渡さずに本文を残す。"""
        kept = self.kept()
        with self.ag.lock:
            self.ag.threads[SID] = {"kind": "gcli", "title": "", "created": 0, "last": 0, "resume": SID, "error": "", "cwd": self.work,
                                    "model": "-", "effort": "-", "perm": "ask", "rollout": self.dbf, "agycli": self.base}
        self.on_popen.append(lambda: hold_lock(self, self.lock))
        with mock.patch.object(pr, "ORCA_WATCH_S", 3600):
            self.assertEqual(self.ag.live_send(SID, "預けた文"), "ok")
            self.wait(lambda: kept, why="本文が残らない")
        self.assertEqual(kept[0], (self.lid, ["預けた文"], "inuse"))
        self.assertNotIn("session/prompt", self.methods())

    def test_a_text_held_during_a_turn_is_kept_when_a_terminal_opens(self):
        kept = self.kept()
        self.ag.queue_ok = True   # 考え中の文を担当の中で預かる接続
        self.assertEqual(self.adopt("ゆっくり考えて"), "ok")
        self.assertEqual(self.ag.live_send(SID, "番の後で"), "later")
        hold_lock(self, self.lock)
        self.wait(lambda: kept, why="本文が残らない")
        self.assertEqual(kept, [(self.lid, ["番の後で"], "inuse")])
        self.assertEqual(self.methods().count("session/prompt"), 1)

    def test_a_held_text_is_kept_when_the_terminal_opened_without_the_watcher(self):
        kept = self.kept()
        self.ag.queue_ok = True
        with mock.patch.object(pr, "ORCA_WATCH_S", 3600):
            self.assertEqual(self.adopt("ゆっくり考えて"), "ok")
            self.assertEqual(self.ag.live_send(SID, "番の後で"), "later")
            hold_lock(self, self.lock)
            self.wait(lambda: kept, why="本文が残らない")
        self.assertEqual(kept, [(self.lid, ["番の後で"], "inuse")])
        self.assertEqual(self.methods().count("session/prompt"), 1)

    def test_the_original_model_is_set_before_sending(self):
        c = self.client()
        self.assertEqual(self.csay(c, "続き"), "ok")
        self.idle()
        self.assertEqual(self.sets(), [("model", "gemini-4-carbon"), ("thought_level", "low")])
        order = self.methods()
        self.assertLess(max(i for i, m in enumerate(order) if m == "session/set_config_option"), order.index("session/prompt"))

    def test_an_unknown_model_is_not_sent(self):
        """記録にモデルが無い・表に無い＝送らずに元のモデルの名前（分かれば）を知らせる。何度送っても既定のモデルでは送らない。"""
        c = self.client()
        for model, name in ((None, "."), ("gemini-0-old-high", pr.label_b64("gemini-0-old-high"))):
            with self.subTest(model=model):
                self.record(model)
                for _ in range(2):
                    got = self.csaid(c, "続き")
                    self.assertEqual(got[2:4], ["nomodel", name])
                self.assertEqual(self.popens, [], "何も起こしていない・送っていない")
                self.assertNotIn(SID, self.ag.threads)

    def test_a_refused_model_is_not_sent(self):
        self.record("gemini-9-pro-high")   # 表にはあるが agy が受け付けない
        c = self.client()
        for _ in range(2):
            self.assertEqual(self.csaid(c, "続き")[2:4], ["nomodel", pr.label_b64("Gemini 9 Pro")])
        self.assertNotIn("session/prompt", self.methods())
        self.assertNotIn(SID, self.ag.threads)

    def test_a_wrong_mode_while_setting_the_model_is_not_called_a_model_problem(self):
        with mock.patch.dict(os.environ, {"FAKE_AGY_MODEL_MODE": "auto"}):
            self.assertEqual(self.adopt_with_model("続き"), "noresume")
        self.assertNotIn("session/prompt", self.methods())

    def adopt_with_model(self, text):
        return self.ag.agy_adopt(SID, text, self.work, "題", self.dbf, self.base, cli=True, model="gemini-4-carbon", effort="low")

    def prompts(self):
        return [x["params"]["prompt"][0]["text"] for x in self.calls() if x["method"] == "session/prompt"]

    def open_slowly(self, first):
        """1 通目が会話を開くのを待つ所まで進める → 1 通目の答えを受け取る箱。"""
        got = []
        t = threading.Thread(target=lambda: got.append(first()), daemon=True)
        t.start()
        self.wait(lambda: self.ag.live.get(SID) is not None, why="処理が起きない")
        self.assertIsNone(self.ag.live[SID].session, "まだ開いていない")
        self.addCleanup(t.join, 10)
        return got

    def test_a_second_text_while_the_conversation_is_opening(self):
        """開いている途中の 2 通目は預かり（later）＝順を抜かさない・借りたカードを閉じない。"""
        self.ag.queue_ok = True
        for how in ("card", "adopt"):
            with self.subTest(how=how):
                before = len(self.prompts())
                with mock.patch.dict(os.environ, {"FAKE_AGY_OPEN_WAIT": "1.5"}):
                    got = self.open_slowly(lambda: self.adopt("1 通目 " + how))
                    second = self.ag.live_send(SID, "2 通目 " + how) if how == "card" else self.adopt("2 通目 " + how)
                    self.wait(lambda: got, why="1 通目の答えが無い")
                    self.assertEqual((got[0], second), ("ok", "later"))
                    self.wait(lambda: len(self.prompts()) == before + 2, why="2 通目が渡らない")
                self.assertEqual(self.prompts()[before:], ["1 通目 " + how, "2 通目 " + how])
                self.idle()
                with mock.patch.object(pr, "CODEX_RESUME_IDLE_S", -1):
                    self.ag.live_reap()
                s = self.ag.live.get(SID)
                self.wait(lambda: s is None or not s.alive, 5)
                self.ag.live_reap()

    def test_a_second_text_while_opening_without_holding_is_just_busy(self):
        self.ag.queue_ok = False
        with mock.patch.dict(os.environ, {"FAKE_AGY_OPEN_WAIT": "1.5"}):
            got = self.open_slowly(lambda: self.adopt("1 通目"))
            self.assertEqual(self.ag.live_send(SID, "2 通目"), "busy")
            self.wait(lambda: got)
        self.assertEqual(got[0], "ok")
        self.assertEqual(self.prompts(), ["1 通目"])

    def test_two_held_texts_when_the_model_cannot_be_matched(self):
        """開いている途中に 2 通目を預かり、元のモデルを入れられない＝2 通とも送らず、後ろの文も同じ訳で残す。"""
        kept = self.kept()
        self.ag.queue_ok = True
        with mock.patch.dict(os.environ, {"FAKE_AGY_OPEN_WAIT": "1.5"}):
            got = self.open_slowly(lambda: self.ag.agy_adopt(SID, "1 通目", self.work, "題", self.dbf, self.base, cli=True,
                                                               model="gemini-9-pro", effort="high"))
            self.assertEqual(self.ag.live_send(SID, "2 通目"), "later")
            self.wait(lambda: got and kept, why="答えか本文が無い")
        self.assertEqual(got[0], "nomodel", "1 通目は送った端末に残る")
        self.assertEqual(kept, [(self.lid, ["2 通目"], "nomodel")])
        self.assertEqual(self.prompts(), [])
        self.assertNotIn(SID, self.ag.threads)

    def test_an_unknown_mode_is_set_to_ask_and_checked(self):
        self.plain_fake()
        self.assertEqual(self.adopt("続き"), "ok")
        self.assertEqual(self.sets(), [("mode", "default")])
        order = self.methods()
        self.assertLess(order.index("session/set_config_option"), order.index("session/prompt"))

    def test_a_running_without_asking_mode_is_switched_and_checked(self):
        self.plain_fake(FAKE_AGY_MODE="auto", FAKE_AGY_MODES="default,auto")
        self.assertEqual(self.adopt("続き"), "ok")
        self.assertEqual(self.sets(), [("mode", "default")])

    def test_nothing_is_sent_when_ask_mode_cannot_be_confirmed(self):
        for env in ({"FAKE_AGY_MODEBARE": "1"}, {"FAKE_AGY_MODEFAIL": "1"}, {"FAKE_AGY_MODE_STICK": "auto"}):
            with self.subTest(env=env):
                self.plain_fake()
                with mock.patch.dict(os.environ, env):
                    self.assertEqual(self.adopt("送らない"), "noresume")
                self.assertNotIn("session/prompt", self.methods())
                self.assertNotIn(SID, self.ag.threads)

    def test_signed_out(self):
        with mock.patch.dict(os.environ, {"FAKE_AGY_NOAUTH": "1"}):
            self.assertEqual(self.adopt("x"), "login")
        self.assertNotIn("session/prompt", self.methods())

    def test_a_sandbox_conversation_stays_in_the_sandbox(self):
        with closing(sqlite3.connect(self.dbf)) as db, db:
            db.execute("CREATE TABLE gen_metadata (idx integer PRIMARY KEY, data blob, size integer)")
            db.execute("INSERT INTO gen_metadata VALUES (0, ?, 0)", (b"... run commands inside a secure sandbox by default: ...",))
        self.assertEqual(self.adopt("続き"), "ok")
        self.assertEqual(self.popens[0][0], ["C:/bin/agy", "acp", "--sandbox"])

    def test_notes_on_the_board_follow_the_pc_language(self):
        with mock.patch.object(msg, "ui_japanese", return_value=False):
            self.assertEqual(self.adopt("道具を使って"), "ok")
            self.wait(lambda: self.ag.live_view(SID)["perm"] is not None)
            s = self.ag.live[SID]
            hold_lock(self, self.lock)
            self.wait(lambda: not s.alive)
        self.assertTrue(s.note.startswith("Open in a terminal on the PC"), s.note)

    def test_a_conversation_the_receiver_started_is_not_sent_while_a_terminal_has_it(self):
        with self.ag.lock:
            self.ag.threads["dddddddd-4444-4444-8444-444444444444"] = {"kind": "gcli", "title": "", "created": 0, "last": 0, "resume": SID,
                                                                       "error": "", "cwd": self.work, "model": "-", "effort": "-", "perm": "ask"}
        release = hold_lock(self, self.lock)
        self.assertEqual(self.ag.live_send("dddddddd-4444-4444-8444-444444444444", "送らない"), "inuse")
        self.assertEqual(self.popens, [])
        release()
        self.assertEqual(self.ag.live_send("dddddddd-4444-4444-8444-444444444444", "送る"), "ok")
        self.wait(lambda: "session/prompt" in self.methods())
        os.rename(self.presence, self.presence + ".gone")   # 錠を見られない agy でも、サーバーが始めた会話は止めない
        self.wait(lambda: self.ag.live_view("dddddddd-4444-4444-8444-444444444444")["st"] == "idle")
        self.assertEqual(self.ag.live_send("dddddddd-4444-4444-8444-444444444444", "もう 1 通"), "ok")

    def test_busy_conversation_waits(self):
        self.conversation(self.base, status=pr.AGY_RUNNING)
        c = self.client()
        self.assertEqual(self.csay(c, "割り込まない"), "running")
        self.assertEqual(self.popens, [])

    def test_resume_refused_gives_back_and_makes_no_new_conversation(self):
        with mock.patch.dict(os.environ, {"FAKE_AGY_FAIL_RESUME": "conversation not found", "FAKE_AGY_FAIL_CODE": "-32002"}):
            self.assertEqual(self.adopt("x"), "noresume")
        self.assertNotIn(SID, self.ag.threads)
        self.assertNotIn("session/new", self.methods())
        self.assertNotIn("session/prompt", self.methods())

    def test_an_old_agy_without_resume_makes_no_new_conversation(self):
        with mock.patch.dict(os.environ, {"FAKE_AGY_NOLOAD": "1"}):
            self.assertEqual(self.adopt("x"), "noresume")
        self.assertNotIn(SID, self.ag.threads)
        self.assertNotIn("session/new", self.methods())
        self.assertNotIn("session/prompt", self.methods())

    def test_a_conversation_the_receiver_already_has_is_not_opened_twice(self):
        with self.ag.lock:
            self.ag.threads["dddddddd-4444-4444-8444-444444444444"] = {"kind": "gcli", "title": "", "created": 0, "last": 0, "resume": SID,
                                                                       "error": "", "cwd": self.work}
        self.assertEqual(self.adopt("x"), "busy")
        self.assertEqual(self.popens, [])

    def test_without_the_parts_it_stays_as_before(self):
        """切った・PATH に agy が無い・錠の見られない古い agy・アプリにもある会話は、今まで通り（アプリの道）。"""
        c = self.client()
        card = self.srv.cards.find(self.lid)
        self.assertTrue(self.srv._agycli_can(card))
        self.srv.agy_cli_say = False
        self.assertFalse(self.srv._agycli_can(card))
        self.assertTrue(self.srv._agy_can(card))
        self.srv.agy_cli_say = True
        self.have.clear()
        self.srv._gy_exe = (None, False)
        self.assertFalse(self.srv._agycli_can(card))
        self.have.add("agy")
        self.srv._gy_exe = (None, False)
        os.rmdir(self.presence)
        self.assertFalse(self.srv._agycli_can(card))
        self.assertEqual(self.csay(c, "今まで通り"), "nosession")
        self.assertEqual(len(self.app_said), 1)
        self.assertEqual(self.popens, [])


if __name__ == "__main__":
    unittest.main()
