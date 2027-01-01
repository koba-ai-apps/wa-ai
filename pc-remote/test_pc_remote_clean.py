"""試験: 会話の一覧から、本体の無い会話と台本の子を出さない。
① Antigravity: 会話の db も summaries の行も無い brain の枠はカードにしない（開いているかは summaries の status＝RUNNING・not_fully_idle で見分ける。-wal・-shm・-journal は agy -p の後も残るので見ない・入れた会話も本体が無ければ出さない）。
② Agents（threads.json）: 元の記録がどれも無い控えだけの会話は一覧に出さず、次の保存で落とす（元がある物は残る）。
③ 台本の子（作業フォルダが ~/ai-call 等の下）は種類を問わず（動いていても）出さない。偽の置き場だけを使う（本物の ~/.gemini・~/.claude には触れない）。"""
import json
import os
import sqlite3
import tempfile
import time
import types
import sys
import unittest
from contextlib import closing
from urllib.parse import quote

import pc_remote as pr
import test_pc_remote as T

SID_BRAIN = "aaaaaaaa-0000-4000-8000-000000000001"   # brain の枠だけ
SID_DB = "aaaaaaaa-0000-4000-8000-000000000002"      # brain＋会話の db
SID_SHM = "aaaaaaaa-0000-4000-8000-000000000003"     # brain＋-shm だけ（agy -p の後に残る＝出さない）
SID_WAL = "aaaaaaaa-0000-4000-8000-000000000008"     # brain＋-wal・-journal だけ（出さない）
SID_RUN = "aaaaaaaa-0000-4000-8000-000000000009"     # brain＋summaries の行（RUNNING・db 無し）
SID_IDLE = "aaaaaaaa-0000-4000-8000-00000000000a"    # brain＋summaries の行（not_fully_idle・db 無し）
SID_ROW = "aaaaaaaa-0000-4000-8000-000000000004"     # brain＋summaries の行だけ
SID_CHILD = "aaaaaaaa-0000-4000-8000-000000000005"   # 台本の子（summaries の行・動いている）
SID_PIN = "aaaaaaaa-0000-4000-8000-000000000006"     # 古い・入れた・brain の枠だけ
SID_PIN_DB = "aaaaaaaa-0000-4000-8000-000000000007"  # 古い・入れた・db あり
NOW = time.time()


def iso(age):
    return time.strftime("%Y-%m-%dT%H:%M:%S", time.gmtime(NOW - age)) + "Z"


class AgyBodyTest(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.root = self.dir.name
        os.makedirs(os.path.join(self.root, "conversations"))
        self.home = os.path.join(self.root, "home")
        with closing(sqlite3.connect(os.path.join(self.root, "conversation_summaries.db"))) as db, db:
            db.execute("""CREATE TABLE conversation_summaries (conversation_id text, title text, step_count integer, last_modified_time text,
                status text, parent_conversation_id text, nesting_depth integer, not_fully_idle numeric, killed numeric, workspace_uris text)""")

    def tearDown(self):
        self.dir.cleanup()

    def brain(self, sid, age=60):
        p = os.path.join(self.root, "brain", sid, ".system_generated", "logs", "transcript.jsonl")
        os.makedirs(os.path.dirname(p))
        with open(p, "w", encoding="utf-8") as f:
            f.write(json.dumps({"type": "USER_INPUT", "source": "USER_EXPLICIT", "created_at": iso(age), "content": "最初の質問 " + sid[-1]}) + "\n")
        os.makedirs(os.path.join(self.root, "brain", sid, "scratch"), exist_ok=True)

    def db(self, sid, suf=".db"):
        p = os.path.join(self.root, "conversations", sid + suf)
        if suf == ".db":   # 本物の形の db（空の steps 表）
            with closing(sqlite3.connect(p)) as cdb, cdb:
                cdb.execute("CREATE TABLE steps (idx)")
            return
        with open(p, "wb") as f:
            f.write(b"x")

    def row(self, sid, cwd="", status="CASCADE_RUN_STATUS_IDLE", age=60, not_fully_idle=0):
        uris = json.dumps(["file:///" + quote(cwd.replace("\\", "/"), safe="/:")]) if cwd else ""
        with closing(sqlite3.connect(os.path.join(self.root, "conversation_summaries.db"))) as db, db:
            db.execute("INSERT INTO conversation_summaries VALUES (?,?,?,?,?,?,?,?,?,?)",
                       (sid, "行の題 " + sid[-1], 5, time.strftime("%Y-%m-%d %H:%M:%S", time.gmtime(NOW - age)) + ".000000+00:00", status, "", 0, not_fully_idle, 0, uris))

    def cards(self, **kw):
        kw.setdefault("every", 0)
        kw.setdefault("days", 10 ** 6)
        return pr.AntigravityCards(root=self.root, clock=lambda: NOW, **kw)

    def lids(self, cards):
        return {c["lid"][len("local_"):] for c in cards.live()}

    def test_brain_only_frame_is_not_shown(self):
        self.brain(SID_BRAIN)                      # clean が db だけ消した後の枠
        self.brain(SID_DB)
        self.db(SID_DB)
        self.brain(SID_SHM)
        self.db(SID_SHM, ".db-shm")                # agy -p が終わった後も -shm は残る＝db 本体も summaries の行も無ければ開いている印にしない
        self.brain(SID_WAL)
        self.db(SID_WAL, ".db-wal")
        self.db(SID_WAL, ".db-journal")
        self.brain(SID_ROW)
        self.row(SID_ROW)                          # summaries の行はある
        self.brain(SID_RUN)
        self.row(SID_RUN, status="CASCADE_RUN_STATUS_RUNNING")   # 動いている会話（db が無くても summaries の status が RUNNING）
        self.assertEqual(self.lids(self.cards()), {SID_DB, SID_ROW, SID_RUN}, "本体が無い brain（-shm・-wal・-journal だけも）が出ない")
        self.brain(SID_IDLE)
        self.row(SID_IDLE, not_fully_idle=1)       # not_fully_idle が真でも動いている
        self.assertIn(SID_IDLE, self.lids(self.cards()))

    def test_frame_does_not_push_out_real_ones(self):
        """枠が件数（NATIVE_SCAN）を押し出さない（切る前に除く）。"""
        for i in range(pr.NATIVE_SCAN + 5):
            sid = "bbbbbbbb-0000-4000-8000-%012d" % i
            self.brain(sid, age=10)
        self.brain(SID_DB, age=100000)
        self.db(SID_DB)
        got = self.lids(self.cards(keep=10))
        self.assertEqual(got, {SID_DB})

    def test_pinned_and_archived_need_a_body(self):
        old = 400 * 86400
        self.brain(SID_PIN, age=old)               # 入れてあっても本体が無ければ出ない
        self.brain(SID_PIN_DB, age=old)
        self.db(SID_PIN_DB)
        c = self.cards(days=1)
        c.pin = lambda: {"local_" + SID_PIN, "local_" + SID_PIN_DB}
        self.assertEqual(self.lids(c), {SID_PIN_DB}, "日数の外でも入れた会話は残すが、本体の無い物は出さない")

    @unittest.skipUnless(sys.platform == "win32", "作業フォルダの道の照らしは Windows の形が前提")
    def test_script_child_is_hidden_even_when_running(self):
        child = os.path.join(self.home, "ai-call", "run.abc123")
        self.row(SID_CHILD, cwd=child, status="CASCADE_RUN_STATUS_RUNNING")
        self.db(SID_CHILD)
        self.row(SID_DB, cwd=os.path.join(self.home, "work"))
        self.db(SID_DB)
        # 作業フォルダ無し（取れない）の行は今まで通り出す
        self.row(SID_ROW)
        self.db(SID_ROW)
        everything = self.lids(self.cards())
        self.assertEqual(everything, {SID_CHILD, SID_DB, SID_ROW}, "見ない設定（既定）なら今まで通り")
        skip = pr.CwdSkip([os.path.join(self.home, "ai-call")])
        got = self.cards(skip_cwd=skip)
        self.assertEqual(self.lids(got), {SID_DB, SID_ROW})


def mkjson(path, o):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as f:
        json.dump(o, f, ensure_ascii=False)


T_CLAUDE = "cccccccc-0000-4000-8000-000000000001"
T_ORPHAN_CLAUDE = "cccccccc-0000-4000-8000-000000000002"
T_OWN = "cccccccc-0000-4000-8000-000000000003"        # agents/<番号>.jsonl あり
T_CX = "cccccccc-0000-4000-8000-000000000004"         # Codex の rollout あり（resume が指す）
T_CX_ORPHAN = "cccccccc-0000-4000-8000-000000000005"
T_AGY = "cccccccc-0000-4000-8000-000000000006"        # Antigravity の会話の db あり（resume が指す）
T_AGY_ORPHAN = "cccccccc-0000-4000-8000-000000000007"
T_NEW = "cccccccc-0000-4000-8000-000000000008"        # 元の記録は無いが、さっき動いた
T_ORPHAN_GEMINI = "cccccccc-0000-4000-8000-000000000009"
RES_CX = "dddddddd-0000-4000-8000-000000000001"
RES_AGY = "dddddddd-0000-4000-8000-000000000002"
RES_CL = "dddddddd-0000-4000-8000-000000000003"
T_RESUME_CL = "cccccccc-0000-4000-8000-00000000000a"  # claude の記録が resume の番号で残っている
CLOCK = 1_800_000_000.0


class AgentsOrphanTest(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        d = self.dir.name
        self.root = os.path.join(d, "agents")
        self.conv = os.path.join(d, "projects")
        self.codex = os.path.join(d, "codex")
        self.gem = os.path.join(d, "gemini")
        old = int((CLOCK - 3 * 86400) * 1000)
        new = int((CLOCK - 60) * 1000)

        def th(kind, last=old, **kw):
            return dict({"kind": kind, "title": "題", "created": last, "last": last, "resume": None, "error": ""}, **kw)
        live = dict(cwd="", model="-", effort="-", perm="ask")
        mkjson(os.path.join(self.root, "threads.json"), {
            T_CLAUDE: th("claude"), T_ORPHAN_CLAUDE: th("claude"), T_OWN: th("ccli", **live),
            T_CX: th("xcli", resume=RES_CX, **live), T_CX_ORPHAN: th("xcli", resume=RES_CX[:-1] + "9", **live),
            T_AGY: th("gcli", resume=RES_AGY, **live), T_AGY_ORPHAN: th("gcli", resume=RES_AGY[:-1] + "9", **live),
            T_NEW: th("ccli", last=new, **live), T_ORPHAN_GEMINI: th("gemini"),
            T_RESUME_CL: th("ccli", resume=RES_CL, **live)})
        with open(os.path.join(self.root, T_OWN + ".jsonl"), "w", encoding="utf-8") as f:
            f.write(T.conv_line("user", "こんにちは"))
        os.makedirs(os.path.join(self.conv, "p"))
        for sid in (T_CLAUDE, RES_CL):
            with open(os.path.join(self.conv, "p", sid + ".jsonl"), "w", encoding="utf-8") as f:
                f.write(T.conv_line("user", "こんにちは"))
        rp = os.path.join(self.codex, "sessions", "2026", "12", "20", "rollout-2026-12-20T00-00-00-%s.jsonl" % RES_CX)
        os.makedirs(os.path.dirname(rp))
        with open(rp, "w", encoding="utf-8") as f:
            f.write(T.cx_meta(RES_CX))
        os.makedirs(os.path.join(self.gem, "antigravity-cli", "conversations"))
        with open(os.path.join(self.gem, "antigravity-cli", "conversations", RES_AGY + ".db"), "wb") as f:
            f.write(b"x")

    def tearDown(self):
        self.dir.cleanup()

    def agents(self, **kw):
        return pr.Agents(root=self.root, which=lambda k: None, conv_root=self.conv, clock=lambda: CLOCK, codex_home=self.codex,
                         gemini=self.gem, **kw)

    def lids(self, ag):
        return {c["tid"] for c in ag.cards()}

    def test_orphans_are_not_listed_and_dropped_on_next_save(self):
        ag = self.agents()
        self.assertEqual(self.lids(ag), {T_CLAUDE, T_OWN, T_CX, T_AGY, T_NEW, T_RESUME_CL},
                         "元の記録がある物（受け口の記録・Claude・Codex の rollout・Antigravity の db・resume の指す先）とさっき動いた物だけ")
        # 次の保存まで threads.json はそのまま（読み込みでは書き換えない）
        with open(os.path.join(self.root, "threads.json"), encoding="utf-8") as f:
            self.assertEqual(len(json.load(f)), 10)
        ag._save()
        with open(os.path.join(self.root, "threads.json"), encoding="utf-8") as f:
            self.assertEqual(set(json.load(f)), {T_CLAUDE, T_OWN, T_CX, T_AGY, T_NEW, T_RESUME_CL})

    def test_running_is_never_dropped_and_recheck_drops_later(self):
        ag = self.agents()
        ag.running.add(T_ORPHAN_CLAUDE)   # 走らせている最中の物は外さない（読み込み後に起こした物）
        ag.threads[T_ORPHAN_CLAUDE] = {"kind": "claude", "title": "題", "created": 1, "last": 1, "resume": None, "error": ""}
        ag.orphan_at = -1e9
        self.assertIn(T_ORPHAN_CLAUDE, self.lids(ag))
        ag.running.discard(T_ORPHAN_CLAUDE)
        ag.orphan_at = -1e9
        self.assertNotIn(T_ORPHAN_CLAUDE, self.lids(ag), "見直しで外れる")
        # 元の記録が後から消えた物も、次の見直しで外れる
        os.remove(os.path.join(self.root, T_OWN + ".jsonl"))
        self.assertIn(T_OWN, self.lids(ag), "見直しの間（AGENT_ORPHAN_S）の内は今のまま")
        ag.orphan_at = -1e9
        self.assertNotIn(T_OWN, self.lids(ag))

    def test_script_child_cwd_hidden_in_agents(self):
        child = os.path.join(self.dir.name, "home", "ai-call", "run.x1")
        with open(os.path.join(self.root, "threads.json"), encoding="utf-8") as f:
            o = json.load(f)
        o[T_OWN]["cwd"] = child
        mkjson(os.path.join(self.root, "threads.json"), o)
        self.assertIn(T_OWN, self.lids(self.agents()), "見ない設定（既定）なら今まで通り")
        ag = self.agents(skip_cwd=pr.CwdSkip([os.path.join(self.dir.name, "home", "ai-call")]))
        ag.running.add(T_OWN)   # 動いていても出さない
        self.assertNotIn(T_OWN, self.lids(ag))
        self.assertIn(T_CX, self.lids(ag))


class CwdSkipTest(unittest.TestCase):
    def test_roots_and_names(self):
        h = os.path.join(tempfile.gettempdir(), "fakehome-skip")
        sk = pr.script_child_skip({"conv_skip_dirs": ["-home-x-tmp", os.path.join(h, "scratch")]}, home=h)
        self.assertTrue(sk(os.path.join(h, "ai-call", "run.abc")))
        self.assertTrue(sk(os.path.join(h, "ai-call")))
        self.assertTrue(sk(h + "/ai-call/work-dir/sub"), "区切りが / でも")
        self.assertTrue(sk(os.path.join(h, "AppData", "Local", "Temp", "x")), "%TEMP% の下（今の cli_temp_prefixes と同じ道）")
        self.assertTrue(sk(os.path.join(h, "scratch", "y")), "config の道")
        self.assertTrue(sk("/tmp"), "-tmp（今の CLI_SKIP_DIRS）")
        self.assertTrue(sk("/home/x/tmp"), "config の記録の置き場の名前（作業フォルダの英数字以外を - にした字）")
        self.assertFalse(sk(os.path.join(h, "ai-call2", "a")), "名前の頭が同じだけの別のフォルダは違う")
        self.assertFalse(sk(os.path.join(h, "work")))
        self.assertFalse(sk(""))
        self.assertFalse(sk(None))
        self.assertFalse(sk("/tmp/sub"), "-tmp は作業フォルダがちょうど /tmp の時（今の skip_dirs と同じ）")
        pr.script_child_skip({"conv_skip_dirs": "-x"}, home=h)   # 形の違う設定で落ちない
        pr.script_child_skip(None, home=h)


class CliAllCwdTest(unittest.TestCase):
    S = ["eeeeeeee-0000-4000-8000-00000000000%d" % i for i in range(1, 5)]

    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.root = os.path.join(self.dir.name, "projects")
        self.home = os.path.join(self.dir.name, "home")
        self.out = b"[]"

    def tearDown(self):
        self.dir.cleanup()

    def put(self, sid, cwd, age=100):
        d = os.path.join(self.root, "p-" + sid[-1])
        os.makedirs(d)
        p = os.path.join(d, sid + ".jsonl")
        with open(p, "w", encoding="utf-8") as f:
            f.write(T.conv_line("user", "発言 " + sid[-1], entrypoint="cli", cwd=cwd))
        os.utime(p, (time.time() - age, time.time() - age))

    def cards(self, **kw):
        runner = lambda argv, **k: types.SimpleNamespace(returncode=0, stdout=self.out, stderr=b"")   # noqa: E731
        return pr.CliAllCards(root=self.root, which=lambda k: "/x/claude", runner=runner, every=0, threaded=False, **kw)

    def test_script_child_hidden_including_running(self):
        child = os.path.join(self.home, "ai-call", "run.q9")
        self.put(self.S[0], child)                           # 済んだ台本の子
        self.put(self.S[1], child, age=5)                    # 動いている台本の子
        self.put(self.S[2], os.path.join(self.home, "work"))
        self.put(self.S[3], os.path.join(self.home, "ai-call", "名前付き"), age=5)   # 動いている台本の子（名前付きの置き場）
        self.out = json.dumps([{"kind": "background", "sessionId": self.S[1], "name": "子", "status": "busy", "state": "working", "cwd": child,
                                "startedAt": 1796645031712},
                               {"kind": "background", "sessionId": self.S[3], "name": "動く", "status": "busy", "state": "working",
                                "cwd": os.path.join(self.home, "ai-call", "名前付き"), "startedAt": 1796645031712}]).encode()
        got = {c["lid"][6:] for c in self.cards().live()}
        self.assertEqual(got, set(self.S[:4]), "見ない設定（既定）なら今まで通り")
        sk = pr.CwdSkip([os.path.join(self.home, "ai-call")])
        got = {c["lid"][6:] for c in self.cards(skip_cwd=sk).live()}
        self.assertEqual(got, {self.S[2]}, "作業フォルダが ai-call の下なら、済んだ物も動いている物も出ない")


class CodexCwdTest(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.root = os.path.join(self.dir.name, "codex")
        self.home = os.path.join(self.dir.name, "home")

    def tearDown(self):
        self.dir.cleanup()

    def put(self, tid, cwd):
        p = os.path.join(self.root, "sessions", "2026", "12", "20", "rollout-2026-12-20T00-00-00-%s.jsonl" % tid)
        os.makedirs(os.path.dirname(p), exist_ok=True)
        with open(p, "w", encoding="utf-8") as f:
            f.write(T.cx_line("session_meta", id=tid, session_id=tid, timestamp=T.CX_T, cwd=cwd, originator="codex_cli_rs", cli_version="0.1",
                              source="cli", model_provider="openai", history_mode="legacy"))
            f.write(T.cx_line("event_msg", "user_message", message="発言 " + tid[-1], images=[]))

    def test_script_child_hidden(self):
        a, b = "ffffffff-0000-4000-8000-000000000001", "ffffffff-0000-4000-8000-000000000002"
        self.put(a, os.path.join(self.home, "ai-call", "run.k1"))
        self.put(b, os.path.join(self.home, "work"))
        mk = lambda **kw: pr.CodexCards(root=self.root, days=10 ** 6, every=0, sync=True, **kw)   # noqa: E731
        self.assertEqual({c["lid"][6:] for c in mk().live()}, {a, b}, "見ない設定（既定）なら今まで通り")
        got = mk(skip_cwd=pr.CwdSkip([os.path.join(self.home, "ai-call")])).live()
        self.assertEqual({c["lid"][6:] for c in got}, {b})


if __name__ == "__main__":
    unittest.main()
