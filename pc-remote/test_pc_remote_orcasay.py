"""（Orca の会話へ送る）の試験: Orca が起こした Antigravity の会話（<Orca のデータ>/agy-sessions/<32 字>/）を、サーバーの agy
（--app-data-dir＝その置き場）で借りて session/resume → session/prompt で送る。Orca が開いている（agent-session-domain.db の lease）間は
送らない（inuse）・送っている間に Orca が開いたら止める・Orca の db には書かない。
本物の agy・Orca は使わない（偽の CLI＝testdata/fake_cli.py・偽の Orca の置き場）。test_pc_remote.py の道具を借りる。"""
import hashlib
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

import pc_remote as pr
import test_pc_remote as T
from test_pc_remote import setUpModule, tearDownModule   # noqa: F401 — 昇格していない前提で回す（以前の固定）

SID = "aaaaaaaa-1111-4111-8111-111111111111"     # agy の会話の番号（カードの lid の元）
OSID = "9306527c-0000-4000-8000-00000000abcd"    # Orca の会話の番号（置き場の名前の元）
SLOT = hashlib.sha256(OSID.encode("utf-8")).hexdigest()[:32]
FREE = {"claimStatus": "released", "ownerProcess": None, "leaseDeadlineAt": 1, "handoffStage": None, "unreconciled": False}


def live_lease(pid=None, ahead=30.0):
    return {"claimStatus": "live", "ownerProcess": {"hostId": "local", "pid": pid or 999999},
            "leaseDeadlineAt": int((time.time() + ahead) * 1000), "handoffStage": None, "unreconciled": False}


class OrcaPlace:
    """偽の Orca の置き場（agent-session-domain.db と会話の置き場）と ~/.gemini。"""

    def make(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        self.gem = os.path.join(self.dir.name, "home", ".gemini")
        self.base = os.path.join(self.gem, "antigravity-cli")
        os.makedirs(os.path.join(self.base, "conversations"))
        self.orca = os.path.join(self.dir.name, "home", "AppData", "Roaming", "orca")
        self.slot = os.path.join(self.orca, "agy-sessions", SLOT)
        os.makedirs(os.path.join(self.slot, "conversations"))
        self.work = os.path.join(self.dir.name, "作業")
        os.makedirs(self.work)
        self.dbf = os.path.join(self.slot, "conversations", SID + ".db")
        with closing(sqlite3.connect(os.path.join(self.slot, "conversation_summaries.db"))) as db, db:
            db.execute("""CREATE TABLE conversation_summaries (conversation_id text PRIMARY KEY, title text, step_count integer,
                last_modified_time datetime, status text DEFAULT '', parent_conversation_id text DEFAULT '', nesting_depth integer DEFAULT 0,
                not_fully_idle numeric DEFAULT 0, killed numeric DEFAULT 0, workspace_uris text DEFAULT '')""")
            db.execute("INSERT INTO conversation_summaries (conversation_id, title, step_count, last_modified_time, workspace_uris) VALUES (?,?,?,?,?)",
                       (SID, "テストの会話", 4, time.strftime("%Y-%m-%d %H:%M:%S", time.gmtime(time.time() - 30)) + ".1+00:00",
                        json.dumps([pathlib.Path(self.work).as_uri()])))
        with closing(sqlite3.connect(self.dbf)) as db, db:
            db.execute("CREATE TABLE steps (idx)")
        self.domain(FREE)

    def domain(self, lease, native=SID, home=None, provider="antigravity", osid=OSID, options=None):
        rec = {"sessionId": osid, "provider": provider, "location": {"executionHostId": "local", "wslDistro": None},
               "accountHome": {"variable": "GEMINI_HOME", "path": home or self.gem},
               "providerHandleChain": [{"linkId": "x", "handle": {"transport": "acp", "agent": "antigravity", "nativeId": native}}],
               "lease": lease}
        if options is not None:
            rec["options"] = options
        with closing(sqlite3.connect(os.path.join(self.orca, "agent-session-domain.db"))) as db, db:
            db.execute("CREATE TABLE IF NOT EXISTS agent_session_records (session_id TEXT PRIMARY KEY, record_json TEXT NOT NULL)")
            db.execute("INSERT OR REPLACE INTO agent_session_records VALUES (?, ?)", (osid, json.dumps(rec)))

    def state(self, **kw):
        kw.setdefault("gemini", self.gem)
        return pr.orca_slot_state(self.slot, SID, **kw)


class OrcaLeaseTest(OrcaPlace, unittest.TestCase):
    """orca_lease_busy・orca_slot_state・orca_slot_arg。"""

    def setUp(self):
        self.make()

    def test_lease_rules(self):
        now = time.time() * 1000
        self.assertFalse(pr.orca_lease_busy(FREE, now), "released で処理の名前が無い＝空き")
        self.assertTrue(pr.orca_lease_busy(live_lease(), now), "期限の内の live＝Orca が持っている")
        dead = live_lease(ahead=-60)
        self.assertFalse(pr.orca_lease_busy(dead, now, alive=lambda pid: False), "期限切れで処理も無い＝空き")
        self.assertTrue(pr.orca_lease_busy(dead, now, alive=lambda pid: True), "期限切れでも処理が生きている＝持っている（Orca と同じ）")
        self.assertTrue(pr.orca_lease_busy(dict(dead, ownerProcess={"hostId": "local"}), now, alive=lambda pid: False), "処理の番号が無い＝持っている側")
        self.assertFalse(pr.orca_lease_busy(dict(dead, claimStatus="reserved", ownerProcess=None), now), "期限の切れた予約＝空き")
        self.assertTrue(pr.orca_lease_busy(dict(dead, claimStatus="reserved", ownerProcess=None, leaseDeadlineAt=now + 9999), now))
        self.assertTrue(pr.orca_lease_busy(dict(FREE, handoffStage="spawning"), now), "受け渡しの途中")
        self.assertTrue(pr.orca_lease_busy(dict(FREE, unreconciled=True), now))
        self.assertTrue(pr.orca_lease_busy(dict(FREE, ownerProcess={"pid": 1}, leaseDeadlineAt=now + 9999), now), "released でも処理の名前がある＝食い違い")
        self.assertTrue(pr.orca_lease_busy(None, now))
        self.assertTrue(pr.orca_lease_busy(dict(dead, leaseDeadlineAt=None), now), "期限が読めない＝持っている側")
        self.assertTrue(pr._pid_alive(os.getpid()))
        self.assertFalse(pr._pid_alive(0))

    def test_slot_state(self):
        self.assertEqual(self.state(), ("free", ""))
        self.domain(live_lease())
        self.assertEqual(self.state()[0], "inuse")
        self.domain(FREE, native="bbbbbbbb-2222-4222-8222-222222222222")
        self.assertEqual(self.state()[0], "error", "Orca のこの会話の今の Antigravity の会話でない＝送らない")
        self.domain(FREE, home=os.path.join(self.dir.name, "orca-home"))
        self.assertEqual(self.state()[0], "error", "Orca が別のホーム（API キー等）で動かす会話＝送らない")
        self.domain(FREE, provider="claude")
        self.assertEqual(self.state()[0], "error")
        self.domain(FREE)
        self.assertEqual(self.state()[0], "free")
        open(self.dbf + ".migrating", "w").close()
        self.assertEqual(self.state()[0], "inuse", "Orca が会話を移している最中")
        os.remove(self.dbf + ".migrating")
        self.assertEqual(pr.orca_slot_state(self.slot, "../x", gemini=self.gem)[0], "error")
        other = os.path.join(self.orca, "agy-sessions", "0" * 32)
        os.makedirs(other)
        self.assertEqual(pr.orca_slot_state(other, SID, gemini=self.gem)[0], "error", "Orca の記録に無い置き場")
        # 逃げ道の置き場（~/.gemini/sessions/<32 字>）は Orca のデータの置き場の候補から記録を引く
        fb = os.path.join(self.gem, "sessions", SLOT)
        os.makedirs(fb)
        self.assertEqual(pr.orca_slot_state(fb, SID, data_dirs=[self.orca], gemini=self.gem)[0], "free")
        self.assertEqual(pr.orca_slot_state(fb, SID, data_dirs=[], gemini=self.gem)[0], "error")

    def test_slot_opts(self):
        self.assertEqual(pr.orca_slot_opts(self.slot), ("-", "-"), "Orca の記録に選んだ物が無い＝agy の既定")
        self.domain(FREE, options={"model": "gemini-4-neon", "effort": "low"})
        self.assertEqual(pr.orca_slot_opts(self.slot), ("gemini-4-neon", "low"))
        self.domain(FREE, options={"model": "bad model!", "effort": 3})
        self.assertEqual(pr.orca_slot_opts(self.slot), ("-", "-"), "形の違う値は使わない")
        self.assertEqual(pr.orca_slot_opts(os.path.join(self.orca, "agy-sessions", "0" * 32)), ("-", "-"))

    def test_reads_only(self):
        path = os.path.join(self.orca, "agent-session-domain.db")
        with open(path, "rb") as f:
            before = f.read()
        for _ in range(3):
            self.state()
        with open(path, "rb") as f:
            self.assertEqual(f.read(), before, "Orca の db に書かない")
        self.assertFalse(os.path.exists(path + "-journal"))

    def test_slot_arg(self):
        self.assertEqual(pr.orca_slot_arg(self.slot, self.gem), os.path.join("..", "AppData", "Roaming", "orca", "agy-sessions", SLOT))
        self.assertEqual(pr.orca_slot_arg(os.path.join(self.gem, "sessions", SLOT), self.gem), os.path.join("sessions", SLOT))


class OrcaSayServerTest(OrcaPlace, unittest.TestCase):
    """サーバー: Orca の会話（読むだけだったカード）に入力欄・送るとサーバーの agy で借りて session/resume → session/prompt・同じ lid の
    CLI の会話のカードになり、閉じたら読むだけのカードへ戻る・Orca が開いていれば inuse・送っている間に開いたら止める・config で切。"""

    def setUp(self):
        self.make()
        self.proj = os.path.join(self.dir.name, "proj")
        os.makedirs(self.proj)
        reap = mock.patch.object(pr, "LIVE_REAP_S", 3600)   # 片付けは試験が自分で呼ぶ
        reap.start()
        self.addCleanup(reap.stop)
        watch = mock.patch.object(pr, "ORCA_WATCH_S", 0.1)
        watch.start()
        self.addCleanup(watch.stop)
        self.popens = []

        def popen(argv, cwd=None, env=None):
            env = dict(env or os.environ)
            env["FAKE_PROJ"] = self.proj
            self.popens.append((list(argv), cwd))
            return subprocess.Popen([sys.executable, T.FAKE_CLI, os.path.basename(argv[0])] + list(argv[1:]), stdin=subprocess.PIPE,
                                    stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, cwd=cwd, env=env)
        self.have = {"agy"}
        self.ag = pr.Agents(root=os.path.join(self.dir.name, "agents"), which=lambda k: "C:/bin/" + k if k in self.have else None,
                            runner=lambda *a, **k: None, http=lambda *a, **k: (_ for _ in ()).throw(OSError("x")),
                            conv_root=self.proj, popen=popen)
        self.ag.gemini = self.gem
        self.addCleanup(self.ag.live_close_all)
        natives = pr.NativeCards([pr.AntigravityCards(root=self.base, orca=[self.orca], every=0, days=10 ** 6)])
        self.srv = pr.Server(pr.Pad(T.FakeInj()), port=0, keys=lambda: {"x7pro": T.KEY}, idle=2.0, cards=pr.CcdCards(dirs=lambda: [], every=0),
                             natives=natives, agents=self.ag, title_check=lambda: "warn",
                             agy_sayer=lambda *a: self.fail("Antigravity のアプリの札の係へは打たない"),
                             fronter=lambda lid: self.fail("札の係で前に出さない"), sayer=lambda *a, **k: self.fail("Claude の窓へ打たない"))
        threading.Thread(target=self.srv.serve_forever, daemon=True).start()
        self.addCleanup(self.srv.close)
        self.lid = "local_" + SID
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

    def csay(self, c, text, sec=15.0):
        c.conv = []
        self.assertTrue(c.send("csay %s %s" % (self.lid, pr.label_b64(text) if text else ".")).startswith("ok "))
        return self.until(c, lambda x: x.startswith("csaid %s " % self.lid), sec).split(" ")[2]

    def calls(self):
        p = os.path.join(self.proj, "agy-calls.txt")
        if not os.path.exists(p):
            return []
        with open(p, encoding="utf-8") as f:
            return [json.loads(x) for x in f if x.strip()]

    def wait(self, cond, sec=8.0, why="待ちきれない"):
        end = time.time() + sec
        while time.time() < end:
            if cond():
                return
            time.sleep(0.05)
        self.fail(why)

    def give_back(self):
        """借りた処理を閉じて片付ける（CODEX_RESUME_IDLE_S を過ぎた時と同じ道）。"""
        with mock.patch.object(pr, "CODEX_RESUME_IDLE_S", -1):
            self.ag.live_reap()
        s = self.ag.live.get(SID)
        self.wait(lambda: s is None or not s.alive, 5)
        self.ag.live_reap()

    def test_flag_and_toggle(self):
        c = T.Client(self.srv.port)
        c.send("ping")
        card = self.srv.cards.find(self.lid)
        self.assertEqual((card.get("orca"), os.path.normcase(card.get("orcaslot"))), (True, os.path.normcase(self.slot)))
        self.assertNotIn("o", self.flags(c), "借りて送れる＝印 o を外す（入力欄を出す）")
        self.srv.orca_say = False
        self.assertIn("o", self.flags(c), "config の orca_say: false で今まで通り読むだけ")
        self.assertEqual(self.csay(c, "送らない"), "ro")
        self.srv.orca_say = True
        self.have.clear()
        self.srv._gy_exe = (None, False)
        self.assertIn("o", self.flags(c), "PATH に agy が無い PC は読むだけ")
        self.assertEqual(self.csay(c, "送らない"), "ro")
        self.assertEqual(self.popens, [], "何も起こしていない")
        c.close()

    def test_send_resumes_and_gives_back(self):
        c = T.Client(self.srv.port)
        c.send("ping")
        self.assertEqual(self.csay(c, "OK とだけ答えて"), "ok")
        self.wait(lambda: self.ag.live_view(SID)["st"] == "idle")
        rel = os.path.join("..", "AppData", "Roaming", "orca", "agy-sessions", SLOT)
        self.assertEqual(self.popens, [(["C:/bin/agy", "acp", "--gemini-dir", self.gem, "--app-data-dir", rel], self.work)],
                         "Orca の置き場で起こす（--app-data-dir は --gemini-dir からの相対）・作業フォルダは会話の物")
        got = [(x["method"], (x["params"] or {}).get("sessionId")) for x in self.calls() if x["method"]]
        self.assertEqual(got[:2], [("initialize", None), ("session/resume", SID)], "同じ会話の続き（新しい会話は作らない）")
        self.assertIn(("session/prompt", SID), got)
        self.assertNotIn("session/new", [m for m, _ in got])
        # 借りている間は同じ lid の CLI の会話のカード（許可のボタン・止めるが出る）・パネルは Orca の置き場の記録を Antigravity の読み手で
        t = self.ag.threads[SID]
        self.assertEqual((t["kind"], t["perm"], os.path.normcase(t["slot"]), os.path.normcase(t["rollout"])),
                         ("gcli", "ask", os.path.normcase(self.slot), os.path.normcase(self.dbf)))
        card = self.srv.cards.find(self.lid)
        self.assertEqual((card.get("agent"), card.get("live"), card.get("agres")), ("gcli", True, True))
        self.assertIn("（Orca）", card["title"])
        self.assertEqual(os.path.normcase(pr.conv_file(card, agents=self.ag)), os.path.normcase(self.dbf))
        self.assertIsInstance(pr.conv_tail(card, self.dbf), pr.AntigravityTail)
        # 2 つ目は借りた処理へそのまま（起こし直さない）
        self.assertEqual(self.csay(c, "二つ目"), "ok")
        self.wait(lambda: self.ag.live_view(SID)["st"] == "idle")
        self.assertEqual(len(self.popens), 1, "起こしたのは 1 本だけ")
        # 使い終わったら閉じて返す＝読むだけのカード（入力欄は出したまま）へ戻る・起こし直しても借りたカードは読まない
        with open(os.path.join(self.dir.name, "agents", "threads.json"), encoding="utf-8") as f:
            self.assertEqual(json.load(f)[SID]["slot"], self.slot)
        self.assertNotIn(SID, pr.Agents(root=os.path.join(self.dir.name, "agents"), which=lambda k: None).threads)
        self.give_back()
        self.assertNotIn(SID, self.ag.threads)
        card = self.srv.cards.find(self.lid)
        self.assertIsNone(card.get("agent"))
        self.assertTrue(card.get("orca"))
        self.assertNotIn("o", self.flags(c))
        self.assertFalse(any("OK とだけ" in x or "二つ目" in x for x in self.lines), "記録に中身を書かない")
        # 続きの番号を失った借りた会話は新しい会話で始めない
        self.assertEqual(self.ag.agy_adopt(SID, "三つ目", self.work, "題", self.dbf, self.slot), "ok")
        self.wait(lambda: self.ag.live_view(SID)["st"] == "idle")
        with self.ag.lock:
            self.ag.threads[SID]["resume"] = None
        self.give_back()
        with self.ag.lock:
            self.ag.threads[SID] = {"kind": "gcli", "title": "", "created": 0, "last": 0, "resume": None, "error": "", "cwd": self.work,
                                    "model": "-", "effort": "-", "perm": "ask", "rollout": self.dbf, "slot": self.slot}
        self.assertEqual(self.ag._live_go(SID, "x", False), "gone")
        c.close()

    def test_inuse_when_orca_open(self):
        self.domain(live_lease())
        c = T.Client(self.srv.port)
        c.send("ping")
        self.assertNotIn("o", self.flags(c), "入力欄は出す（送る時に訳を返す）")
        self.assertEqual(self.csay(c, "送らない"), "inuse")
        self.assertIn("Orca で開いているため、Wa-Ai からは送れません（Orca で閉じると送れます）", "\n".join(self.lines))
        self.assertEqual(self.ag.agy_adopt(SID, "送らない", self.work, "題", self.dbf, self.slot), "inuse")
        self.assertEqual(self.popens, [], "起こしていない")
        self.assertNotIn(SID, self.ag.threads)
        self.domain(FREE)
        self.assertEqual(self.csay(c, "空いた"), "ok", "Orca が閉じたら送れる")
        self.wait(lambda: self.ag.live_view(SID)["st"] == "idle")
        c.close()

    def test_orca_opens_while_sending(self):
        self.assertEqual(self.ag.agy_adopt(SID, "道具を使って", self.work, "題", self.dbf, self.slot), "ok")
        self.wait(lambda: self.ag.live_view(SID)["perm"] is not None, why="許可の問いのカードが出ない")
        self.assertIn("dir /b", self.ag.live_view(SID)["perm"][1], "許可の問いは今の CLI の会話と同じカード")
        s = self.ag.live[SID]
        self.domain(live_lease())   # Orca がこの会話を開いた
        self.wait(lambda: not s.alive, why="Orca が開いても止めない")
        self.assertEqual(s.note, pr.ORCA_INUSE_NOTE)
        self.assertIn("session/cancel", [x["method"] for x in self.calls()])
        # 落ちた後の続きでも Orca が開いていれば起こさない
        self.assertEqual(self.ag._live_go(SID, "x", False), "inuse")
        self.assertEqual(len(self.popens), 1)
        self.ag.live_reap()
        self.assertNotIn(SID, self.ag.threads, "閉じたら返す")

    def test_opens_with_orca_model(self):
        """Orca が選んでいるモデル・強さで開く（入れないと agy は自分の既定のモデルへ会話を替える＝実物で見た）。"""
        self.domain(FREE, options={"model": "gemini-4-carbon", "effort": "low"})
        with mock.patch.dict(os.environ, {"FAKE_AGY_FULL": "1"}):
            self.assertEqual(self.ag.agy_adopt(SID, "いまの設定は", self.work, "題", self.dbf, self.slot), "ok")
            self.wait(lambda: self.ag.live_view(SID)["st"] == "idle")
        sets = [(x["params"]["configId"], x["params"]["value"]) for x in self.calls() if x["method"] == "session/set_config_option"]
        self.assertEqual(sets, [("model", "gemini-4-carbon"), ("thought_level", "low")])
        self.assertEqual((self.ag.threads[SID]["model"], self.ag.threads[SID]["effort"]), ("gemini-4-carbon", "low"))

    def test_resume_error_gives_back(self):
        with mock.patch.dict(os.environ, {"FAKE_AGY_FAIL_RESUME": "conversation not found", "FAKE_AGY_FAIL_CODE": "-32002"}):
            self.assertEqual(self.ag.agy_adopt(SID, "x", self.work, "題", self.dbf, self.slot), "noresume", "渡していない＝送ったか分からないにしない")
        self.assertNotIn(SID, self.ag.threads, "借りた札を残さない")
        self.assertNotIn("session/new", [x["method"] for x in self.calls()], "Orca の置き場に新しい会話を作らない")

    def test_gates(self):
        c = T.Client(self.srv.port)
        c.send("ping")
        self.assertEqual(self.csay(c, None), "nohint")
        for t in ("@file", "!cmd", "/nothere x"):
            self.assertEqual(self.csay(c, t), "unsafe", t)
        self.domain(FREE, native="bbbbbbbb-2222-4222-8222-222222222222")
        self.assertEqual(self.csay(c, "今の会話でない"), "error")
        self.domain(FREE)
        self.assertEqual(self.ag.agy_adopt(SID, "x", os.path.join(self.dir.name, "無い"), "題", self.dbf, self.slot), "nodir")
        self.assertEqual(self.ag.agy_adopt("x", "x", self.work, "題", self.dbf, self.slot), "gone")
        self.assertEqual(self.popens, [])
        self.srv.title_check = lambda: "strict"
        self.assertEqual(self.csay(c, "止める"), "stop")
        c.close()


if __name__ == "__main__":
    unittest.main()
