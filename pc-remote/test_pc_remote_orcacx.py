"""（Orca の Codex の会話へ送る・許可に答える）の試験: Orca（stablyai/orca）が開いている Codex の会話を、Orca の記録（agent_session_records の
providerHandleChain の最後の handle.threadId）で見分けて印 orcacx を付け、送るのは `orca agent send`（錠の取り合いをしない）・許可の問いは Orca の db
（journal_items の approval・pending）から拾って今の許可のカード（cli perm・cli permk）に出し、答えは内部 RPC agentSession.respondToApproval（named pipe）で返す。
本物の Orca へは送らない・答えない＝偽の db（sqlite）・偽の orca 命令（runner）・偽の pipe（opener）だけ。test_pc_remote.py の道具を借りる。"""
import hashlib
import json
import os
import re
import sqlite3
import subprocess
import tempfile
import threading
import time
import unittest
from contextlib import closing
from unittest import mock

import pc_remote as pr
import test_pc_remote as T
from test_pc_remote import setUpModule, tearDownModule   # noqa: F401 — 昇格していない前提で回す（以前の固定）

TID = "019a0000-0000-7000-8000-0000000000ee"     # Codex の会話の番号（カードの lid の元）
OLD = "019a0000-0000-7000-8000-0000000000aa"     # 前の thread（Orca の記録の鎖の前の方）
OSID = "ef32bea7-a073-4a4f-8176-041fc1df3699"    # Orca の会話の番号
LID = "local_" + TID
PIPE = "\\\\.\\pipe\\orca-27568-c1c8"
TOKEN = "TOKEN-SECRET-VALUE-0123456789"
CMD = "pwsh -NoProfile -Command Get-Date SECRETCMD"
# Orca の lease（実機の記録の形）: 持っている（claimed・期限は先）／手放した（released・持ち主なし・期限切れ＝Orca は使わない会話の lease を手放すが一覧には残り送れる）
LEASE_HELD = {"runtimeKind": "native", "handoffStage": None, "ownerProcess": {"pid": 4242}, "leaseDeadlineAt": 4102444800000, "claimStatus": "claimed", "unreconciled": False}
LEASE_RELEASED = {"runtimeKind": "native", "handoffStage": None, "ownerProcess": None, "leaseDeadlineAt": 1797402421496, "claimStatus": "released", "unreconciled": False}
NOLEASE = object()
ALLOW = {"id": "accept", "label": "Allow", "intent": "allow_once"}
STOP = {"id": "cancel", "label": "Stop"}


def item_id(suffix="exec-1"):
    return "orca:codex-prompt%3A" + TID + "%3A" + suffix


class FakePipe:
    """偽の named pipe（1 行書いて 1 行読む）。"""

    def __init__(self, reply, log):
        self.reply, self.log = reply, log

    def write(self, b):
        self.log.append(json.loads(b.decode("utf-8")))

    def readline(self):
        if isinstance(self.reply, Exception):
            raise self.reply
        return self.reply

    def close(self):
        pass


class OrcaPlace:
    """偽の Orca のデータの置き場（agent-session-domain.db・orca-runtime.json）・偽の orca 命令・偽の pipe。"""

    def make(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        self.orca = os.path.join(self.dir.name, "orca")
        os.makedirs(self.orca)
        self.exe = os.path.join(self.dir.name, "bin", "orca.exe")
        os.makedirs(os.path.dirname(self.exe))
        open(self.exe, "wb").close()
        self.dbp = os.path.join(self.orca, "agent-session-domain.db")
        with closing(sqlite3.connect(self.dbp)) as db, db:
            db.execute("CREATE TABLE agent_session_records (session_id TEXT PRIMARY KEY, record_json TEXT NOT NULL)")
            db.execute("""CREATE TABLE journal_items (session_id TEXT NOT NULL, epoch TEXT NOT NULL, item_id TEXT NOT NULL, revision INTEGER NOT NULL,
                sequence INTEGER NOT NULL, owner_fence INTEGER NOT NULL, payload_json TEXT NOT NULL, PRIMARY KEY(session_id, epoch, item_id))""")
            db.execute("CREATE TABLE journal_chat_state (session_id TEXT PRIMARY KEY, epoch TEXT, highest_fence INTEGER NOT NULL DEFAULT 0)")
        self.record()
        self.runtime()
        self.calls, self.rpc = [], []
        self.reply = (0, b'{"id":"x","ok":true,"result":{"requestId":"0a1b2c3d-0000-4000-8000-000000000001","status":"Accepted"}}', b"")
        self.rpc_reply = self.resolved("accept")

    def record(self, osid=OSID, provider="codex", tid=TID, host="local", wsl=None, chain=None, lease=LEASE_HELD):
        """lease の既定＝Orca が今持っている。NOLEASE＝lease の項が無い記録。"""
        rec = {"sessionId": osid, "provider": provider, "location": {"executionHostId": host, "wslDistro": wsl}, "permissionMode": "ask",
               "providerHandleChain": chain if chain is not None else [
                   {"linkId": "a", "handle": {"provider": "codex", "threadId": OLD}}, {"linkId": "b", "handle": {"provider": "codex", "threadId": tid}}]}
        if lease is not NOLEASE:
            rec["lease"] = lease
        with closing(sqlite3.connect(self.dbp)) as db, db:
            db.execute("INSERT OR REPLACE INTO agent_session_records VALUES (?, ?)", (osid, json.dumps(rec)))

    def runtime(self, pid=4242, pipe=PIPE, token=TOKEN):
        o = {"runtimeId": "r", "pid": pid, "transports": [{"kind": "named-pipe", "endpoint": pipe}, {"kind": "websocket", "endpoint": "ws://0.0.0.0:6768"}],
             "authToken": token, "startedAt": 1}
        with open(os.path.join(self.orca, "orca-runtime.json"), "w", encoding="utf-8") as f:
            json.dump(o, f)

    def approval(self, suffix="exec-1", rev=2, state="pending", options=None, seq=10, fence=5, osid=OSID, title="Run a command?", detail=CMD, epoch="E1",
                 body_kind="approval", at=1797400000000):
        iid = item_id(suffix)
        body = {"kind": body_kind, "title": title, "detail": detail, "options": [ALLOW, STOP] if options is None else options, "resolution": {"state": state}}
        pj = {"itemId": iid, "revision": rev, "body": body, "sequence": seq, "observedAt": at}
        with closing(sqlite3.connect(self.dbp)) as db, db:
            db.execute("INSERT OR REPLACE INTO journal_items (session_id, epoch, item_id, revision, sequence, owner_fence, payload_json) VALUES (?,?,?,?,?,?,?)", (osid, epoch, iid, rev, seq, fence, json.dumps(pj)))
            db.execute("INSERT OR REPLACE INTO journal_chat_state VALUES (?,?,?)", (osid, epoch, fence))
        return iid

    @staticmethod
    def resolved(opt, state="resolved"):
        return json.dumps({"ok": True, "result": {"ok": True, "value": {"resolution": {"state": state, "selectedOptionId": opt,
                                                                                         "resolvedBy": "trusted-local:runtime"}}}}).encode() + b"\n"

    def oc(self, **kw):
        def runner(argv, **k):
            self.calls.append((list(argv), k))
            rc, out, err = self.reply
            if isinstance(rc, Exception):
                raise rc
            return subprocess.CompletedProcess(argv, rc, out, err)
        kw.setdefault("alive", lambda pid: True)
        kw.setdefault("held", lambda tid: False)   # ~/.codex の錠は読まない（誰も持っていない）
        kw.setdefault("opener", lambda path: FakePipe(self.rpc_reply, self.rpc) if path == PIPE else (_ for _ in ()).throw(OSError("no pipe")))
        return pr.OrcaCodex(data_dirs=[self.orca], which=kw.pop("which", lambda n: self.exe), runner=runner, local_exe=[], **kw)


class FingerprintTest(unittest.TestCase):
    """指紋と params の作り方（記憶の決まり）: sha256(canonicalize({method: agentSession.respondTo:approval, sessionId, fields}))＝キー昇順・None は捨てる・空白なし。"""

    def test_known_value(self):
        fields = {"itemId": "orca:codex-prompt%3Aabc%3Aexec-1", "expectedRevision": 2, "optionId": "accept"}
        text = ('{"fields":{"expectedRevision":2,"itemId":"orca:codex-prompt%3Aabc%3Aexec-1","optionId":"accept"},'
                '"method":"agentSession.respondTo:approval","sessionId":"ef32bea7-a073-4a4f-8176-041fc1df3699"}')
        self.assertEqual(pr.orca_canon({"method": pr.ORCACX_FP_METHOD, "sessionId": OSID, "fields": fields}), text)
        self.assertEqual(hashlib.sha256(text.encode()).hexdigest(), "4bef01f960e8c50784d3014776429037ee9a2b7c97e64b8dbfffdf534d7bbad0")
        self.assertEqual(pr.orca_fingerprint(OSID, fields), "4bef01f960e8c50784d3014776429037ee9a2b7c97e64b8dbfffdf534d7bbad0")

    def test_canon_rules(self):
        self.assertEqual(pr.orca_canon({"b": None, "a": [1, None, {"z": 1, "y": None}], "c": "日本語"}), '{"a":[1,null,{"z":1}],"c":"日本語"}', "None は項を捨て・配列の中は null・非 ASCII はそのまま")
        self.assertEqual(pr.orca_fingerprint("S", {"itemId": "i", "expectedRevision": 3, "optionId": "x", "feedback": None}),
                         pr.orca_fingerprint("S", {"itemId": "i", "expectedRevision": 3, "optionId": "x"}), "feedback が無い＝指紋に入れない")

    def test_params(self):
        p = pr.orca_respond_params(OSID, "I", 7, 9, "accept", now_ms=1797400000123)
        env = p["envelope"]
        self.assertRegex(env["clientOperationId"], r"^1797400000123-[0-9a-f]{32}$")
        self.assertEqual((env["sessionId"], env["expectedRuntimeFence"]), (OSID, 9))
        self.assertEqual({k: p[k] for k in ("itemId", "expectedRevision", "optionId")}, {"itemId": "I", "expectedRevision": 7, "optionId": "accept"})
        self.assertEqual(set(p), {"envelope", "itemId", "expectedRevision", "optionId"})
        self.assertEqual(env["payloadFingerprint"], pr.orca_fingerprint(OSID, {"itemId": "I", "expectedRevision": 7, "optionId": "accept"}))
        self.assertNotEqual(pr.orca_respond_params(OSID, "I", 7, 9, "accept")["envelope"]["clientOperationId"],
                            pr.orca_respond_params(OSID, "I", 7, 9, "accept")["envelope"]["clientOperationId"])

    def test_rpc_word(self):
        ok = OrcaPlace.resolved("accept").decode()
        self.assertEqual(pr.orca_rpc_word(ok, "accept"), "ok")
        self.assertEqual(pr.orca_rpc_word(ok, "cancel"), "gone", "別の選び肢で済んでいる")
        self.assertEqual(pr.orca_rpc_word(OrcaPlace.resolved("accept", state="pending").decode(), "accept"), "unconfirmed")
        self.assertEqual(pr.orca_rpc_word('{"ok":false,"error":{"code":"stale_revision"}}', "accept"), "gone")
        self.assertEqual(pr.orca_rpc_word('{"ok":false,"error":{"code":"boom"}}', "accept"), "error")
        self.assertEqual(pr.orca_rpc_word('{"ok":true,"result":{"ok":false,"error":"fence mismatch"}}', "accept"), "gone")
        self.assertEqual(pr.orca_rpc_word("not json", "accept"), "unconfirmed")
        self.assertEqual(pr.orca_rpc_word("[1]", "accept"), "unconfirmed")


class DbTest(OrcaPlace, unittest.TestCase):
    """見分け（threads）・許可待ちの拾い（pending）・Orca が無い時は今まで通り・db は読むだけ。"""

    def setUp(self):
        self.make()

    def test_threads_released_lease_still_marked_unless_others_hold_the_lock(self):
        """lease が released でも Orca の記録にあれば付く。ただし Orca 以外が錠を持つなら付けない・Orca の lease が busy なら錠があっても付く。"""
        held = {}
        oc = self.oc(held=lambda tid: held.get(tid, False))
        self.assertEqual(oc.threads(), {TID: OSID}, "持っている（期限が先）")
        self.record(lease=LEASE_RELEASED)
        self.assertEqual(oc.threads(), {TID: OSID}, "released・持ち主なし・期限切れでも記録にあれば付く（Orca は使わない会話の lease を手放す）")
        held[TID] = True
        self.assertEqual(oc.threads(), {}, "released なのに錠を誰かが持つ＝Orca 以外が書いている＝付けない")
        self.record(lease=LEASE_HELD)
        self.assertEqual(oc.threads(), {TID: OSID}, "Orca の lease が busy なら錠があっても付く（錠は Orca 自身）")
        held[TID] = False
        self.record(lease=LEASE_RELEASED)
        self.assertEqual(oc.threads(), {TID: OSID}, "錠が外れれば付く")

    def test_threads_lock_is_read_from_codex_root(self):
        """既定の held は codex_thread_held（錠のファイルを掛ける所＝codex_root の thread-writer-locks）。"""
        self.record(lease=LEASE_RELEASED)
        seen = []
        with mock.patch.object(pr, "codex_thread_held", lambda tid: seen.append(tid) or True):
            oc = pr.OrcaCodex(data_dirs=[self.orca], local_exe=[], alive=lambda pid: True)
            self.assertEqual(oc.threads(), {})
        self.assertEqual(seen, [TID])
        seen.clear()
        with mock.patch.object(pr, "codex_thread_held", lambda tid: seen.append(tid) or True):
            oc = pr.OrcaCodex(data_dirs=[self.orca], local_exe=[], alive=lambda pid: True)
            self.record(lease=LEASE_HELD)
            self.assertEqual(oc.threads(), {TID: OSID})
        self.assertEqual(seen, [], "lease が busy なら錠は見ない")

    def test_threads_lease_forms(self):
        now = [1797400000.0]
        oc = self.oc(clock=lambda: now[0])
        self.assertEqual(oc.threads(), {TID: OSID}, "持っている（期限が先）")
        self.record(lease=NOLEASE)
        self.assertEqual(oc.threads(), {TID: OSID}, "lease の項が無い＝分からない形は持っている側（Antigravity の判定と同じ）")
        self.record(lease=dict(LEASE_HELD, ownerProcess=None, leaseDeadlineAt=1797400000000 + 5000))
        self.assertEqual(oc.threads(), {TID: OSID}, "期限の前")
        now[0] += 10   # 同じ db のまま時が過ぎる＝読み直さず判定だけ変わる
        with mock.patch.object(pr, "_agy_db", side_effect=AssertionError("db を読み直した")):
            self.assertEqual(oc.threads(), {TID: OSID}, "期限が過ぎて持ち主も無くても記録にあれば付く（錠は誰も持たない）")
        held = [True]
        oc3 = self.oc(clock=lambda: now[0], held=lambda tid: held[0])
        self.assertEqual(oc3.threads(), {}, "期限が過ぎて持ち主も無く、錠を誰かが持つ")
        now[0] -= 10
        self.assertEqual(oc3.threads(), {TID: OSID}, "期限の前＝Orca が持つ（錠があっても付く）")
        self.record(lease=dict(LEASE_HELD, claimStatus="released", ownerProcess={"pid": 7}, leaseDeadlineAt=1))
        alive = {7: False}
        oc2 = self.oc(clock=lambda: now[0], alive=lambda pid: alive.get(pid, True), held=lambda tid: True)
        self.assertEqual(oc2.threads(), {}, "期限切れ・pid が居ない・錠を誰かが持つ")
        alive[7] = True
        self.assertEqual(oc2.threads(), {TID: OSID}, "pid が生きている")
        self.record(lease=dict(LEASE_HELD, handoffStage="x"))
        self.assertEqual(oc.threads(), {TID: OSID}, "受け渡しの途中は持っている側")

    def test_unreadable_db_keeps_last_value(self):
        oc = self.oc()
        self.approval()
        rt = oc.runtime()
        self.assertEqual(oc.threads(rt), {TID: OSID})
        p = oc.pending(OSID, rt=rt)
        self.assertIsNotNone(p)
        self.approval("exec-7", seq=99)   # db が変わった（stamp が替わる）
        import sqlite3 as _s
        with mock.patch.object(pr, "_agy_db", side_effect=_s.OperationalError("database is locked")):
            self.assertEqual(oc.threads(rt), {TID: OSID}, "読めなかった回は前の値（{} を覚えない）")
            self.assertEqual(oc.pending(OSID, rt=rt)["item"], p["item"], "読めなかった回は前の値（None を覚えない）")
            self.assertEqual(oc.pending(OSID, fresh=True, rt=rt)["item"], p["item"])
        self.assertEqual(oc.pending(OSID, rt=rt)["item"], p["item"], "戻れば読み直す（一番古い許可待ちは同じ）")
        with mock.patch.object(pr, "_agy_db", side_effect=_s.OperationalError("locked")):
            self.assertEqual(self.oc().threads(), {}, "最初の回から読めない＝空（前の値が無い）")

    def test_pending_sql_uses_index_columns_when_present(self):
        """kind・lifecycle_state・hidden の列がある版は絞りを SQL で（列が無い版は前の形＝他の試験が通る）。"""
        with closing(sqlite3.connect(self.dbp)) as db, db:
            db.execute("ALTER TABLE journal_items ADD COLUMN kind TEXT")
            db.execute("ALTER TABLE journal_items ADD COLUMN lifecycle_state TEXT")
            db.execute("ALTER TABLE journal_items ADD COLUMN hidden INTEGER DEFAULT 0")
        iid = self.approval("exec-1", seq=10)
        self.approval("exec-2", seq=11)
        with closing(sqlite3.connect(self.dbp)) as db, db:
            db.execute("UPDATE journal_items SET kind='approval', lifecycle_state='pending', hidden=0 WHERE item_id=?", (iid,))
            db.execute("UPDATE journal_items SET kind='approval', lifecycle_state='resolved' WHERE item_id<>?", (iid,))
        oc = self.oc()
        self.assertEqual(oc.pending(OSID)["item"], iid, "列で絞った結果（pending の 1 件だけ）")
        with closing(sqlite3.connect(self.dbp)) as db, db:
            db.execute("UPDATE journal_items SET hidden=1")
        self.assertIsNone(self.oc().pending(OSID, fresh=True), "hidden は出さない")

    def test_threads_use_last_link_and_filters(self):
        oc = self.oc()
        self.assertEqual(oc.threads(), {TID: OSID}, "鎖の最後の handle.threadId（前の thread は含めない）")
        self.record("11111111-1111-4111-8111-111111111111", provider="claude")
        self.record("22222222-2222-4222-8222-222222222222", tid="019a0000-0000-7000-8000-0000000000bb", wsl="Ubuntu")
        self.record("33333333-3333-4333-8333-333333333333", tid="019a0000-0000-7000-8000-0000000000cc", host="remote")
        self.record("44444444-4444-4444-8444-444444444444", chain=[])
        self.record("55555555-5555-4555-8555-555555555555", tid="../x")
        self.assertEqual(oc.threads(), {TID: OSID}, "Codex 以外・WSL・別のホスト・鎖が空・形の違う番号は印を付けない")
        self.record(OSID, tid="019a0000-0000-7000-8000-0000000000dd")
        self.assertEqual(oc.threads(), {"019a0000-0000-7000-8000-0000000000dd": OSID}, "db が変われば読み直す")

    def test_orca_not_running_or_no_db_is_as_before(self):
        self.assertEqual(self.oc(alive=lambda pid: False).threads(), {}, "Orca の pid が居ない")
        self.assertIsNone(self.oc(alive=lambda pid: False).pending(OSID))
        os.remove(os.path.join(self.orca, "orca-runtime.json"))
        self.assertEqual(self.oc().threads(), {}, "orca-runtime.json が無い")
        self.runtime()
        os.remove(self.dbp)
        self.assertEqual(self.oc().threads(), {}, "db が無い")
        self.assertIsNone(self.oc().pending(OSID))
        oc = pr.OrcaCodex(data_dirs=[os.path.join(self.dir.name, "無い")], local_exe=[])
        self.assertEqual((oc.threads(), oc.pending(OSID), oc.runtime()), ({}, None, None))

    def test_changed_db_form_goes_back_silently(self):
        with closing(sqlite3.connect(self.dbp)) as db, db:
            db.execute("DROP TABLE journal_items")
        oc = self.oc()
        self.assertEqual(oc.threads(), {TID: OSID})
        self.assertIsNone(oc.pending(OSID), "表が無い版の db＝許可待ちなし（落ちない）")
        with closing(sqlite3.connect(self.dbp)) as db, db:
            db.execute("DROP TABLE agent_session_records")
        self.assertEqual(self.oc().threads(), {})
        with open(self.dbp, "wb") as f:
            f.write(b"not a database" * 100)
        self.assertEqual(self.oc().threads(), {})
        self.assertIsNone(self.oc().pending(OSID))

    def test_pending_maps_options(self):
        iid = self.approval(rev=2, fence=5)
        p = self.oc().pending(OSID)
        self.assertEqual((p["item"], p["rev"], p["fence"]), (iid, 2, 5))
        self.assertEqual((p["kinds"], p["map"]), (["allow_once", "reject_once"], {"allow_once": "accept", "reject_once": "cancel"}),
                         "accept＝許す・cancel＝止める")
        self.assertRegex(p["rid"], r"^p\d{1,9}$")
        self.assertEqual(p["text"], "Run a command?\t" + CMD, "電話が読む「道具<TAB>中身」")
        self.assertEqual(p["since"], 1797400000000)
        self.assertRegex(p["rid"], pr.RID_RE.pattern)
        # intent が今の種類の名前ならそのまま（decline と cancel があれば先に出た方）・知らない物は出さない
        self.approval(options=[{"id": "ok1", "intent": "allow_always"}, {"id": "acceptForSession", "intent": "allow_session"}, {"id": "no", "intent": "reject_always"},
                               {"id": "decline"}, {"id": "cancel"}, {"id": "bad id!", "intent": "allow_once"}, {"id": "zzz"}])
        p = self.oc().pending(OSID, fresh=True)
        self.assertEqual(p["map"], {"allow_always": "ok1", "reject_always": "no", "reject_once": "decline"})
        self.assertEqual(p["kinds"], ["allow_always", "reject_once", "reject_always"])
        self.approval(options=[{"id": "zzz"}])
        self.assertIsNone(self.oc().pending(OSID, fresh=True), "答えられる選び肢が無い＝カードを出さない")

    def test_pending_filters_and_order(self):
        self.approval("exec-1", state="resolved", seq=10)
        self.assertIsNone(self.oc().pending(OSID), "済んだ問いは出さない")
        self.approval("exec-2", body_kind="question", seq=11)
        self.assertIsNone(self.oc().pending(OSID, fresh=True), "approval でない物")
        late = self.approval("exec-4", seq=13)
        early = self.approval("exec-3", seq=12)
        self.assertEqual(self.oc().pending(OSID, fresh=True)["item"], early, "一番古い許可待ちが先")
        self.approval("exec-3", state="resolved", seq=12)
        self.assertEqual(self.oc().pending(OSID, fresh=True)["item"], late)
        self.assertIsNone(self.oc().pending("66666666-6666-4666-8666-666666666666"), "別の会話")
        self.assertIsNone(self.oc().pending("../x"))
        # 別の epoch（前の世代）の問いは見ない
        with closing(sqlite3.connect(self.dbp)) as db, db:
            db.execute("UPDATE journal_chat_state SET epoch='E2'")
        self.assertIsNone(self.oc().pending(OSID, fresh=True))

    def test_long_detail_is_cut_with_note_and_controls_removed(self):
        self.approval(detail="a" * (pr.LIVE_PERM_TEXT + 30) + "\x1b[31m")
        t = self.oc().pending(OSID)["text"]
        self.assertIn("（以下 ", t)
        self.assertNotIn("\x1b", t)
        self.approval(title="x‮evil", detail="\x00d​")
        self.assertEqual(self.oc().pending(OSID, fresh=True)["text"], "xevil\t d", "向きを替える字は除き・制御の字は空白に")

    def test_cache_by_db_stamp_and_fresh(self):
        oc = self.oc()
        self.approval(rev=2)
        self.assertEqual(oc.pending(OSID)["rev"], 2)
        with mock.patch.object(pr, "_agy_db", side_effect=AssertionError("db を読み直した")):
            self.assertEqual(oc.pending(OSID)["rev"], 2, "db が変わらなければ読み直さない")
        self.approval(rev=3)
        self.assertEqual(oc.pending(OSID)["rev"], 3)

    def test_reads_only(self):
        self.approval()
        with open(self.dbp, "rb") as f:
            before = hashlib.sha256(f.read()).hexdigest()
        oc = self.oc()
        for _ in range(3):
            oc.threads()
            oc.pending(OSID, fresh=True)
        oc.answer(OSID, oc.pending(OSID)["rid"], "allow_once")
        with open(self.dbp, "rb") as f:
            self.assertEqual(hashlib.sha256(f.read()).hexdigest(), before, "Orca の db に書かない")
        self.assertFalse(os.path.exists(self.dbp + "-journal"))


class SendAnswerTest(OrcaPlace, unittest.TestCase):
    """OrcaCodex.send（orca agent send）・answer（内部 RPC）の単体。"""

    def setUp(self):
        self.make()
        lp = mock.patch.object(pr, "log", lambda m: None)
        lp.start()
        self.addCleanup(lp.stop)
        self.approval()

    def test_exe_lookup(self):
        self.assertEqual(self.oc().exe(), self.exe)
        self.assertIsNone(self.oc(which=lambda n: None).exe(), "PATH にも置き場にも無い＝今まで通り")
        cmd = os.path.join(self.dir.name, "bin", "orca.cmd")
        open(cmd, "wb").close()
        self.assertIsNone(self.oc(which=lambda n: cmd).exe(), ".cmd は受けない（cmd.exe に文を通さない）・置き場も無ければ None")
        bare = os.path.join(self.dir.name, "bin", "orca")
        open(bare, "wb").close()
        self.assertIsNone(self.oc(which=lambda n: bare).exe(), "拡張子なしも受けない")
        oc = pr.OrcaCodex(data_dirs=[self.orca], which=lambda n: cmd, local_exe=[self.exe])
        self.assertEqual(oc.exe(), self.exe, ".cmd が PATH にあっても置き場の orca.exe を使う")
        os.remove(self.exe)
        oc = pr.OrcaCodex(data_dirs=[self.orca], which=lambda n: None, local_exe=[self.exe])
        self.assertIsNone(oc.exe())
        open(self.exe, "wb").close()
        oc = pr.OrcaCodex(data_dirs=[self.orca], which=lambda n: None, local_exe=[self.exe])
        self.assertEqual(oc.exe(), self.exe, "置き場の既定（LOCALAPPDATA の Programs/orca/resources/bin）")
        oc = pr.OrcaCodex(data_dirs=[self.orca], which=lambda n: None, local_exe=[cmd])
        self.assertIsNone(oc.exe(), "置き場の側も .exe だけ")

    def test_send_words(self):
        oc = self.oc()
        self.assertEqual(oc.send(OSID, "続けて"), "ok")
        argv, kw = self.calls[0]
        self.assertEqual(argv, [self.exe, "agent", "send", "--id=" + OSID, "--text=続けて", "--json"], "命令行は配列＝シェルを通さない・値は「=」でつなぐ")
        self.assertIs(kw.get("stdin"), subprocess.DEVNULL)
        self.reply = (0, b"Accepted\nrequest ID: 0a1b2c3d-0000-4000-8000-000000000001\n", b"")
        self.assertEqual(oc.send(OSID, "x"), "ok", "JSON でなくても Accepted が読める")
        self.reply = (0, b"something else", b"")
        self.assertEqual(oc.send(OSID, "x"), "maybe", "終わりの値は 0 だが Accepted が読めない")
        self.reply = (1, b"", b"Orca is not running")
        self.assertEqual(oc.send(OSID, "x"), "error", "Orca が閉じている")
        self.reply = (1, b"", b"chat not found")
        self.assertEqual(oc.send(OSID, "x"), "gone")
        self.reply = (0, b'{"ok":false,"error":"nope"}', b"")
        self.assertEqual(oc.send(OSID, "x"), "error")
        self.reply = (1, b"", b"error: request may have been accepted (runtime_timeout)")
        self.assertEqual(oc.send(OSID, "x"), "maybe", "Orca が「may have been accepted」＝届いたか分からない")
        self.reply = (1, b'{"ok":false,"error":{"code":"operation_unknown"}}', b"")
        self.assertEqual(oc.send(OSID, "x"), "maybe")
        self.reply = (1, b'{"ok":false,"error":{"code":"runtime_timeout","message":"chat not found?"}}', b"")
        self.assertEqual(oc.send(OSID, "x"), "maybe", "別の語が混じっても届いたか分からない側")
        self.reply = (subprocess.TimeoutExpired("orca", 1), b"", b"")
        self.assertEqual(oc.send(OSID, "x"), "maybe", "時間切れ＝届いたか分からない")
        self.reply = (0, b'{"ok":true,"result":{"status":"Accepted"}}', b"")
        self.assertEqual(oc.send(OSID, "--now"), "ok")
        self.assertEqual(self.calls[-1][0][4], "--text=--now", "頭が - の文も「--text=」でつなぐので旗に読まれない")
        self.reply = (OSError("x"), b"", b"")
        self.assertEqual(oc.send(OSID, "x"), "error")
        self.assertEqual(oc.send("../x", "x"), "gone")
        n = len(self.calls)
        self.assertEqual(self.oc(which=lambda n: None).send(OSID, "x"), "none")
        self.assertEqual(len(self.calls), n)

    def test_answer_request_and_params(self):
        oc = self.oc()
        p = oc.pending(OSID)
        self.assertEqual(oc.answer(OSID, p["rid"], "allow_once"), "ok")
        req = self.rpc[0]
        self.assertEqual((req["method"], req["authToken"]), ("agentSession.respondToApproval", TOKEN))
        prm = req["params"]
        self.assertEqual({k: prm[k] for k in ("itemId", "expectedRevision", "optionId")}, {"itemId": p["item"], "expectedRevision": 2, "optionId": "accept"})
        env = prm["envelope"]
        self.assertRegex(env["clientOperationId"], r"^\d{13}-[0-9a-f]{32}$")
        self.assertEqual((env["sessionId"], env["expectedRuntimeFence"]), (OSID, 5))
        self.assertEqual(env["payloadFingerprint"], pr.orca_fingerprint(OSID, {"itemId": p["item"], "expectedRevision": 2, "optionId": "accept"}))
        # 止める＝cancel（返りの選んだ物が合う時だけ ok）
        self.rpc_reply = self.resolved("cancel")
        self.assertEqual(oc.answer(OSID, p["rid"], "reject_once"), "ok")
        self.assertEqual(self.rpc[1]["params"]["optionId"], "cancel")

    def test_answer_rereads_revision_and_fence(self):
        oc = self.oc()
        old = oc.pending(OSID)
        self.approval(rev=4, fence=9)   # 答える直前までに Orca が更新した
        self.assertEqual(oc.answer(OSID, old["rid"], "allow_once"), "gone", "番が変わった（revision が違う＝別の問い）")
        self.assertEqual(self.rpc, [], "古い問いには答えない")
        new = oc.pending(OSID, fresh=True)
        self.assertEqual(oc.answer(OSID, new["rid"], "allow_once"), "ok")
        prm = self.rpc[0]["params"]
        self.assertEqual((prm["expectedRevision"], prm["envelope"]["expectedRuntimeFence"]), (4, 9), "答える直前に読み直した値")

    def test_answer_words(self):
        oc = self.oc()
        rid = oc.pending(OSID)["rid"]
        self.assertEqual(oc.answer(OSID, "p1", "allow_once"), "gone", "番が違う")
        self.assertEqual(oc.answer(OSID, rid, "allow_always"), "nokind", "その選び肢が無い")
        self.rpc_reply = b'{"ok":false,"error":{"code":"stale_fence"}}\n'
        self.assertEqual(oc.answer(OSID, rid, "allow_once"), "gone")
        self.rpc_reply = b'{"ok":false,"error":{"code":"boom"}}\n'
        self.assertEqual(oc.answer(OSID, rid, "allow_once"), "error")
        self.rpc_reply = b""
        self.assertEqual(oc.answer(OSID, rid, "allow_once"), "unconfirmed", "書いたが返りが無い")
        self.rpc_reply = OSError("broken pipe")
        self.assertEqual(oc.answer(OSID, rid, "allow_once"), "unconfirmed", "書いた後に壊れた")
        self.assertEqual(self.oc(opener=lambda p: (_ for _ in ()).throw(OSError("busy"))).answer(OSID, rid, "allow_once"), "error", "pipe を開けない＝書いていない")
        self.rpc_reply = self.resolved("accept", state="pending")
        self.assertEqual(oc.answer(OSID, rid, "allow_once"), "unconfirmed")

    def test_answer_needs_pipe_and_token(self):
        rid = self.oc().pending(OSID)["rid"]
        self.runtime(pipe="\\\\.\\pipe\\someone-else")
        self.assertEqual(self.oc().answer(OSID, rid, "allow_once"), "unsupported", "orca-<番号>-<4字> の形の pipe だけ（鍵を別の口へ渡さない）")
        self.runtime(pipe="\\\\.\\pipe\\orca-1-abcd\\..\\x")
        self.assertEqual(self.oc().answer(OSID, rid, "allow_once"), "unsupported")
        self.runtime(token="")
        self.assertEqual(self.oc().answer(OSID, rid, "allow_once"), "unsupported", "鍵が読めない")
        self.runtime()
        self.assertEqual(self.oc(alive=lambda pid: False).answer(OSID, rid, "allow_once"), "unsupported", "Orca が動いていない")
        self.assertEqual(self.rpc, [])

    def test_rpc_timeout(self):
        class Hang(FakePipe):
            def readline(self):
                time.sleep(1.0)
                return b""
        oc = self.oc(opener=lambda p: Hang(b"", self.rpc))
        rid = oc.pending(OSID)["rid"]
        with mock.patch.object(pr, "ORCACX_RPC_S", 0.1):
            t0 = time.time()
            self.assertEqual(oc.answer(OSID, rid, "allow_once"), "unconfirmed")
            self.assertLess(time.time() - t0, 0.8, "返らない pipe に待ち続けない")


class ConfigTest(unittest.TestCase):
    def test_default_and_switch(self):
        with mock.patch.object(pr, "ORCACX_DEFAULT", True):   # 自分用: 既定は入
            self.assertTrue(pr.orca_codex_on({}))
            self.assertTrue(pr.orca_codex_on({"orca_codex": "no"}), "真偽でない値は既定")
        self.assertFalse(pr.orca_codex_on({"orca_codex": False}))
        self.assertTrue(pr.orca_codex_on({"orca_codex": True}))
        with mock.patch.object(pr, "ORCACX_DEFAULT", False):   # 公開版: 既定を切る
            self.assertFalse(pr.orca_codex_on({}))
            self.assertTrue(pr.orca_codex_on({"orca_codex": True}))
        self.assertEqual(pr.ORCACX_DEFAULT, pr.pcr_defaults.FLAVOR != "public", "自分用の既定は真・公開版は偽")

    def test_say_switch_turns_off_the_mark_too(self):
        """conv_native_say: false で印も付けない（印・通知だけ出て答えられない許可待ちを作らない）。"""
        self.assertIsInstance(pr.orca_codex_for({"orca_codex": True}), pr.OrcaCodex)
        self.assertIsNone(pr.orca_codex_for({"orca_codex": True, "conv_native_say": False}))
        self.assertIsNone(pr.orca_codex_for({"orca_codex": False}))
        self.assertIsInstance(pr.orca_codex_for({"orca_codex": True, "conv_native_say": True}), pr.OrcaCodex)

    def test_run_tree_kills_grandchildren_and_returns(self):
        """時間切れは孫まで止める（subprocess.run は孫が持つ口の読み待ちで戻らない）。"""
        import sys
        code = ("import subprocess,sys,time\n"
                "subprocess.Popen([sys.executable,'-c','import time;time.sleep(60)'])\n"
                "time.sleep(60)\n")
        t0 = time.time()
        with self.assertRaises(subprocess.TimeoutExpired):
            pr._run_tree([sys.executable, "-c", code], capture_output=True, timeout=2, stdin=subprocess.DEVNULL)
        self.assertLess(time.time() - t0, 20, "孫が口を持っていても戻る")
        r = pr._run_tree([sys.executable, "-c", "print('hi')"], capture_output=True, timeout=20, stdin=subprocess.DEVNULL)
        self.assertEqual((r.returncode, r.stdout.strip()), (0, b"hi"))


class ServerBase(OrcaPlace):
    """Codex のカード（Orca の記録に当たる物）を持つサーバー。Codex Desktop の順番待ち（今まで inuse で止まった道）は、up を真にした時だけ使える
    （既定は偽＝Desktop が無い PC。Desktop へ送れる会話はその道が先で、Orca のカードでも orca agent send へ行かない）。"""

    class Desk:
        def __init__(self):
            self.sent = []
            self.up = False

        def ready(self):
            return self.up

        def notes(self, tid):
            return []

        def send(self, tid, text, path, skill=None):
            self.sent.append((tid, text))
            return "busy"

    def setUpServer(self):
        self.make()
        self.home = os.path.join(self.dir.name, "codex")
        day = os.path.join(self.home, "sessions", "2026", "12", "16")
        os.makedirs(day)
        self.roll = os.path.join(day, "rollout-2026-12-16T06-43-31-%s.jsonl" % TID)
        self.write_roll(busy=False)
        self.desk = self.Desk()
        self.logs = []
        lp = mock.patch.object(pr, "log", lambda m: self.logs.append(m))
        lp.start()
        self.addCleanup(lp.stop)
        self.orcacx = self.oc()
        natives = pr.NativeCards([pr.CodexCards(root=self.home, every=0, orcacx=self.orcacx)])
        self.mode = ["warn"]
        self.srv = pr.Server(pr.Pad(T.FakeInj()), port=0, keys=lambda: {"x7pro": T.KEY}, idle=2.0, cards=pr.CcdCards(dirs=lambda: [], every=0),
                             natives=natives, codex=self.desk, title_check=lambda: self.mode[0],
                             fronter=lambda lid: self.fail("札の係で前に出さない"), sayer=lambda *a, **k: self.fail("Claude の窓へ打たない"))
        self.srv.orcacx = self.orcacx
        threading.Thread(target=self.srv.serve_forever, daemon=True).start()
        self.addCleanup(self.srv.close)

    def write_roll(self, busy):
        with open(self.roll, "w", encoding="utf-8") as f:
            f.write(T.cx_line("session_meta", id=TID, session_id=TID, timestamp=T.CX_T, cwd=self.dir.name, originator="Codex Desktop",
                              cli_version="0.177.3", source="vscode", model_provider="openai", history_mode="legacy")
                    + T.cx_line("event_msg", "task_started") + T.cx_line("event_msg", "user_message", message="Orca で始めた会話")
                    + ("" if busy else T.cx_line("event_msg", "agent_message", message="答え") + T.cx_line("event_msg", "task_complete")))
        os.utime(self.roll, None)

    until = T.ConvOnlyServerTest.until

    def card(self):
        return self.srv.cards.find(LID)

    def flags(self, c, v="5"):
        self.assertTrue(c.send("sessions " + v).startswith("ok "))
        line = self.until(c, lambda x: x.startswith("sessions ") and LID in x)
        items = [x.split(",") for x in line.split(" ")[1:] if x.startswith(LID + ",")]
        self.assertEqual(len(items), 1)
        c.conv = []
        return items[0][3]

    def csay(self, c, text, sec=8.0):
        c.conv = []
        self.assertTrue(c.send("csay %s %s" % (LID, pr.label_b64(text) if text else ".")).startswith("ok "))
        return self.until(c, lambda x: x.startswith("csaid %s " % LID), sec).split(" ")[2]


class CardsTest(ServerBase, unittest.TestCase):
    def setUp(self):
        self.setUpServer()

    def test_mark(self):
        c = self.card()
        self.assertEqual(c["orcacx"], OSID)
        self.assertNotIn("can", c, "段④の can は札に直に付けない（Receiver._can_words が印 orcacx から出す）")
        self.assertNotIn("orcaperm", c)
        self.assertTrue(c["ro"] and c["src"] == "codex")

    def test_mark_released_lease_and_foreign_lock(self):
        """Orca は使わない会話の lease を手放す（released）が記録・一覧には残り送れる＝印を付ける。錠を Orca 以外が持つ時は付けない。"""
        self.record(lease=LEASE_RELEASED)
        self.assertEqual(pr.CodexCards(root=self.home, every=0, orcacx=self.oc()).find(LID)["orcacx"], OSID, "released・期限切れでも記録にある＝印あり")
        self.assertNotIn("orcacx", pr.CodexCards(root=self.home, every=0, orcacx=self.oc(held=lambda tid: True)).find(LID), "released なのに錠を誰かが持つ＝印なし")
        self.record(lease=dict(LEASE_RELEASED, claimStatus="claimed", leaseDeadlineAt=4102444800000))
        self.assertEqual(pr.CodexCards(root=self.home, every=0, orcacx=self.oc()).find(LID)["orcacx"], OSID, "期限が先＝持っている")
        self.record(lease=dict(LEASE_HELD, leaseDeadlineAt=1))   # 期限切れ・持ち主の処理が居る
        self.assertEqual(pr.CodexCards(root=self.home, every=0, orcacx=self.oc(alive=lambda pid: True)).find(LID)["orcacx"], OSID, "持ち主の pid が生きている")
        self.assertEqual(pr.CodexCards(root=self.home, every=0, orcacx=self.oc(alive=lambda pid: False)).find(LID).get("orcacx"), None,
                         "Orca の処理（runtime の pid）が居ない＝印なし")

    def test_runtime_is_read_once_per_mark(self):
        oc = self.oc()
        seen = []
        real = oc.runtime
        oc.runtime = lambda: seen.append(1) or real()
        pr.CodexCards(root=self.home, every=0, orcacx=oc).find(LID)
        self.assertEqual(len(seen), 1, "札の数にかかわらず runtime は 1 回")

    def test_no_mark_without_orca(self):
        for kw in ({"orcacx": None}, {}):
            cards = pr.CodexCards(root=self.home, every=0, **kw)
            self.assertNotIn("orcacx", cards.find(LID), "渡さない＝今まで通り")
        dead = pr.CodexCards(root=self.home, every=0, orcacx=self.oc(alive=lambda pid: False))
        self.assertNotIn("orcacx", dead.find(LID), "Orca が動いていない")
        os.remove(self.dbp)
        self.assertNotIn("orcacx", pr.CodexCards(root=self.home, every=0, orcacx=self.oc()).find(LID), "db が無い")

    def test_other_codex_cards_untouched(self):
        other = "019a0000-0000-7000-8000-0000000000f1"
        p2 = os.path.join(os.path.dirname(self.roll), "rollout-2026-12-16T06-50-00-%s.jsonl" % other)
        with open(p2, "w", encoding="utf-8") as f:
            f.write(T.cx_line("session_meta", id=other, session_id=other, timestamp=T.CX_T, cwd=self.dir.name, originator="codex-tui",
                              cli_version="0.177.3", source="cli", model_provider="openai", history_mode="legacy")
                    + T.cx_line("event_msg", "user_message", message="端末の会話"))
        c = self.srv.cards.find("local_" + other)
        self.assertIsNotNone(c)
        self.assertNotIn("orcacx", c)
        self.assertNotIn("can", c)

    def test_perm_on_card_and_flags(self):
        self.approval()
        c = self.card()
        p = self.orcacx.pending(OSID)
        self.assertEqual(c["orcaperm"], {"rid": p["rid"], "text": p["text"], "kinds": ["allow_once", "reject_once"], "since": p["since"]})
        items = pr.sessions_line(self.srv.cards.live(), [], v2=8).split(" ")[1:]
        flags = [x.split(",")[3] for x in items if x.startswith(LID + ",")][0]
        self.assertTrue("a" in flags and "l" in flags, "許可待ちの間は印 a＋l（電話は許可のカードを描く）")
        self.approval(state="resolved")
        flags = [x.split(",")[3] for x in pr.sessions_line(self.srv.cards.live(), [], v2=8).split(" ")[1:] if x.startswith(LID + ",")][0]
        self.assertNotIn("l", flags)
        self.assertNotIn("a", flags)
        self.approval()
        flags = [x.split(",")[3] for x in pr.sessions_line(self.srv.cards.live(), [], v2=6).split(" ")[1:] if x.startswith(LID + ",")][0]
        self.assertNotIn("l", flags, "古い電話は cli の行を知らない")

    def test_notification(self):
        self.approval()
        rx = mock.Mock()
        rx.cards, rx.agents, rx.replies = self.srv.cards, None, None
        w = pr.NoteWatch(rx, mono=lambda: 1000.0, wall=lambda: 1797400000.0 + 1000)
        got = w._scan(1000.0)
        perms = [v for v in got.values() if v["kind"] == "perm" and v["lid"] == LID]
        self.assertEqual(len(perms), 1, "許可待ちは気づきにも出る（題だけ）")
        self.assertNotIn(CMD, json.dumps(got, ensure_ascii=False))


class SendServerTest(ServerBase, unittest.TestCase):
    def setUp(self):
        self.setUpServer()

    def test_flag_and_toggle(self):
        c = T.Client(self.srv.port)
        c.send("ping")
        self.assertNotIn("o", self.flags(c), "Orca の Codex の会話は入力欄を出す（印 o を外す）")
        self.assertTrue(self.srv._orcacx_can(self.card()))
        self.srv.orca_codex = False
        self.assertFalse(self.srv._orcacx_can(self.card()))
        self.desk.up = True
        self.assertEqual(self.csay(c, "今まで通り"), "busy", "config の orca_codex: false で今までの Codex の送る道（順番待ち）へ")
        self.assertEqual(self.calls, [])
        self.assertEqual(self.desk.sent, [(TID, "今まで通り")])
        self.srv.orca_codex = True
        self.srv.orcacx = None
        self.assertFalse(self.srv._orcacx_can(self.card()))
        self.assertEqual(self.csay(c, "係が無い"), "busy")
        self.srv.orcacx = self.orcacx
        self.orcacx.which = lambda n: None
        self.orcacx._exe = (None, None)
        self.assertFalse(self.srv._orcacx_can(self.card()), "orca の命令が見つからない PC は今まで通り")
        self.assertEqual(self.csay(c, "命令が無い"), "busy")
        self.assertEqual(self.calls, [])
        self.assertEqual(len(self.desk.sent), 3)
        c.close()

    def test_desktop_path_comes_first(self):
        """Codex Desktop へ送れる会話（Desktop が動いている）は、Orca のカードでもその道が先（orca agent send へ行かない）。"""
        c = T.Client(self.srv.port)
        c.send("ping")
        self.desk.up = True
        self.assertFalse(self.srv._orcacx_can(self.card()))
        self.assertNotIn("via_orca", self.srv._can_words(self.card(), "", False))
        self.assertEqual(self.csay(c, "Desktop が先"), "busy")
        self.assertEqual(self.calls, [])
        self.desk.up = False
        self.assertTrue(self.srv._orcacx_can(self.card()))
        self.assertIn("via_orca", self.srv._can_words(self.card(), "", False))
        c.close()

    def test_say_result_reaches_phone_even_if_log_fails(self):
        with mock.patch.object(pr, "log", side_effect=OSError("disk")):
            with self.assertRaises(OSError):
                self.srv._orcacx_say_for("dev", LID, TID, OSID, "x", False)
        self.assertEqual(len([x for x in self.srv.csaid if x[0] == "dev" and x[1] == LID]), 1, "記録に書けなくても訳は端末へ置く")

    def test_send_goes_to_orca_not_the_lock_path(self):
        c = T.Client(self.srv.port)
        c.send("ping")
        self.assertEqual(self.csay(c, "OK とだけ答えて"), "ok")
        self.assertEqual(self.calls[0][0], [self.exe, "agent", "send", "--id=" + OSID, "--text=OK とだけ答えて", "--json"])
        self.assertEqual(self.desk.sent, [], "錠・順番待ちの道は通らない（inuse で止まらない）")
        self.assertFalse(any("OK とだけ" in x for x in self.logs), "記録に中身を書かない")
        self.assertEqual(self.csay(c, "改行を\n含む"), "ok")
        self.assertEqual(self.calls[1][0][4], "--text=改行を\n含む")
        c.close()

    def test_busy_turn_is_queued_by_orca(self):
        self.write_roll(busy=True)
        c = T.Client(self.srv.port)
        c.send("ping")
        end = time.time() + 5
        while time.time() < end and not self.card().get("busy"):
            time.sleep(0.05)
        self.assertTrue(self.card()["busy"])
        self.assertEqual(self.csay(c, "続きを"), "wait", "考え中の会話の文は Orca が順番に並べる（受け口の預かりは使わない）")
        self.assertEqual(len(self.calls), 1)
        c.close()

    def test_failures_use_existing_words(self):
        c = T.Client(self.srv.port)
        c.send("ping")
        self.reply = (1, b"", b"Orca is not running")
        self.assertEqual(self.csay(c, "x"), "error")
        self.reply = (1, b"", b"chat not found")
        self.assertEqual(self.csay(c, "x"), "gone")
        self.reply = (subprocess.TimeoutExpired("orca", 1), b"", b"")
        self.assertEqual(self.csay(c, "x"), "maybe")
        self.reply = (0, b'{"ok":true}', b"")
        n = len(self.calls)
        self.srv._orcacx_say_for("dev", LID, TID, "99999999-9999-4999-8999-999999999999", "x", False)   # カードを作った後に Orca の記録の会話が替わった
        self.assertEqual([x for x in self.srv.csaid if x[0] == "dev"], [("dev", LID, "gone", None)])
        self.assertEqual(len(self.calls), n, "替わった会話へは送らない")
        c.close()

    def test_gates(self):
        c = T.Client(self.srv.port)
        c.send("ping")
        self.assertEqual(self.csay(c, None), "nohint")
        for t in ("@file", "!cmd", "/skill x", "\x1b[31mred"):
            self.assertEqual(self.csay(c, t), "unsafe", repr(t))
        self.assertEqual(self.calls, [])
        self.assertEqual(self.csay(c, "ハイフンは途中なら- 良い"), "ok")
        self.assertEqual(self.csay(c, "--now"), "ok", "頭が - の文は断らない（--text= でつなぐ）")
        self.assertEqual(self.calls[-1][0][4], "--text=--now")
        self.mode[0] = "strict"
        self.assertEqual(self.csay(c, "止める"), "stop")
        self.assertEqual(len(self.calls), 2)
        c.close()

    def test_srvq_path_runs_same_check(self):
        """サーバーの預かりの見回りが回す道（_srvq_go）も同じ送り方。"""
        code = self.srv._csay(LID, "預かりから", route="wifi", hold=False, queue=True)
        self.assertEqual(code[0], "orcacxsay")
        self.assertEqual(self.srv._srvq_go(code), "ok")
        self.assertEqual(self.calls[0][0][4], "--text=預かりから")


class PermServerTest(ServerBase, unittest.TestCase):
    def setUp(self):
        self.setUpServer()
        self.iid = self.approval()

    def view(self, v2=8):
        sent = []
        return sent, {"lid": LID, "v2": v2, "scard": self.card(), "cperm": None}

    def perm(self, yes=True, rid=None, kind=None, route="wifi"):
        rid = rid or self.card()["orcaperm"]["rid"]
        args = ("perm", LID, rid, yes) + ((kind,) if kind else ())
        return self.srv._cli(args, route)

    def test_view_lines_same_shape_as_cli_conversation(self):
        sent, cv = self.view()
        self.srv._orcacx_perm_view(sent.append, cv)
        p = self.card()["orcaperm"]
        self.assertEqual(len(sent), 2)
        self.assertEqual(sent[0], "cli permk %s %s allow_once,reject_once" % (LID, p["rid"]), "問いの前に選べる種類")
        self.assertTrue(sent[1].startswith("cli perm %s %s " % (LID, p["rid"])))
        self.assertEqual(T.unb64(sent[1].split(" ")[4]), "Run a command?\t" + CMD, "電話が読む「道具<TAB>中身」")
        self.srv._orcacx_perm_view(sent.append, cv)
        self.assertEqual(len(sent), 2, "同じ問いは送り直さない")
        # 問いが消えた（Orca の画面で答えた）＝「- .」を 1 回
        self.approval(state="resolved")
        cv["scard"] = self.card()
        self.srv._orcacx_perm_view(sent.append, cv)
        self.srv._orcacx_perm_view(sent.append, cv)
        self.assertEqual(sent[2:], ["cli perm %s - ." % LID])
        # パネルを空にしたスマホへは送り直す
        self.approval()
        cv["scard"], cv["cperm"] = self.card(), None
        self.srv._orcacx_perm_view(sent.append, cv)
        self.assertEqual(len(sent), 5)

    def test_view_nothing_for_old_phones_other_cards_or_when_off(self):
        sent, cv = self.view(v2=6)
        self.srv._orcacx_perm_view(sent.append, cv)
        self.assertEqual(sent, [], "sessions 6 以前は cli の行を知らない")
        sent, cv = self.view()
        cv["scard"] = None
        self.srv._orcacx_perm_view(sent.append, cv)
        cv["scard"] = {"lid": LID, "src": "codex", "orcaperm": {"rid": "p1", "text": "a\tb", "kinds": ["allow_once"]}}   # 印 orcacx が無いカード
        self.srv._orcacx_perm_view(sent.append, cv)
        self.assertEqual(sent, [])
        sent, cv = self.view()
        self.srv.orca_codex = False
        self.srv._orcacx_perm_view(sent.append, cv)
        self.assertEqual(sent, [], "config で切")
        self.srv.orca_codex = True
        self.approval(state="resolved")
        sent, cv = self.view()
        self.srv._orcacx_perm_view(sent.append, cv)
        self.assertEqual(sent, [], "許可待ちでなければ何も送らない（始めに「- .」も送らない）")

    def test_answer_yes_no_and_kinds(self):
        rid = self.card()["orcaperm"]["rid"]
        self.assertEqual(self.perm(True, rid), "cli did %s perm ok" % LID)
        req = self.rpc[0]
        self.assertEqual((req["method"], req["params"]["optionId"], req["params"]["itemId"]), ("agentSession.respondToApproval", "accept", self.iid))
        self.assertEqual(self.perm(True, rid), "cli did %s perm gone" % LID, "答えた問いは答え直さない")
        self.approval(state="resolved")   # Orca が済みにした
        # 断る（cancel）・種類の名指し・一言付きの断りはサーバーの関所で形が決まる（ここでは cli の語だけ）
        self.approval("exec-2", seq=11)
        rid2 = self.card()["orcaperm"]["rid"]
        self.rpc_reply = self.resolved("cancel")
        self.assertEqual(self.perm(False, rid2), "cli did %s perm ok" % LID)
        self.assertEqual(self.rpc[1]["params"]["optionId"], "cancel")
        self.approval("exec-2", state="resolved", seq=11)
        self.approval("exec-3", seq=12)
        rid3 = self.card()["orcaperm"]["rid"]
        self.assertEqual(self.perm(True, rid3, "allow_always"), "cli did %s perm nokind" % LID, "Orca の選び肢に無い種類")
        self.rpc_reply = self.resolved("accept")
        self.assertEqual(self.perm(True, rid3, "allow_once"), "cli did %s perm ok" % LID, "nokind は答えていない＝押し直せる")
        self.assertEqual(len(self.rpc), 3)

    def test_answer_words_and_retry(self):
        rid = self.card()["orcaperm"]["rid"]
        self.assertEqual(self.perm(True, "p1"), "cli did %s perm gone" % LID, "番が違う")
        self.rpc_reply = b'{"ok":false,"error":"boom"}\n'
        self.assertEqual(self.perm(True, rid), "cli did %s perm error" % LID)
        self.rpc_reply = self.resolved("accept")
        self.assertEqual(self.perm(True, rid), "cli did %s perm ok" % LID, "答えていなければ押し直せる")
        self.approval(state="resolved")
        self.approval("exec-9", seq=20)
        rid9 = self.card()["orcaperm"]["rid"]
        self.rpc_reply = b""
        self.assertEqual(self.perm(True, rid9), "cli did %s perm unconfirmed" % LID)
        self.assertEqual(self.perm(True, rid9), "cli did %s perm gone" % LID, "書いたかもしれない問いは答え直さない")
        n = len(self.rpc)
        self.assertEqual(self.srv._cli(("stop", LID), "wifi"), "cli did %s stop idle" % LID)
        self.assertEqual(len(self.rpc), n)

    def test_strict_and_unsupported(self):
        rid = self.card()["orcaperm"]["rid"]
        self.mode[0] = "strict"
        self.assertEqual(self.perm(True, rid), "cli did %s perm stop" % LID, "止めるスイッチの間は許さない")
        self.assertEqual(self.perm(True, rid, "allow_once"), "cli did %s perm stop" % LID)
        self.assertEqual(self.rpc, [])
        self.rpc_reply = self.resolved("cancel")
        self.assertEqual(self.perm(False, rid), "cli did %s perm ok" % LID, "断るは通す")
        self.approval(state="resolved")
        self.mode[0] = "warn"
        self.approval("exec-5", seq=30)
        rid5 = self.card()["orcaperm"]["rid"]
        self.assertEqual(self.perm(True, rid5, route="ble"), "cli did %s perm gone" % LID, "BLE の道は札を引かない＝何にも答えない")
        card = self.card()
        self.srv.conv_say = False
        self.assertEqual(self.srv._orcacx_perm_cli("perm", ("perm", LID, rid5, True), card, "wifi"), "cli did %s perm unsupported" % LID)
        self.srv.conv_say = True
        self.srv.orca_codex = False
        self.assertEqual(self.perm(True, rid5), "cli did %s perm gone" % LID, "config で切＝この札の許可には答えない（今まで通りの道）")

    def test_async_answer_goes_to_cliaid(self):
        rid = self.card()["orcaperm"]["rid"]
        self.assertIsNone(self.srv._cli(("perm", LID, rid, True), "wifi", dev="x7pro"))
        end = time.time() + 5
        while time.time() < end and not self.srv.cliaid:
            time.sleep(0.02)
        self.assertEqual(self.srv.cliaid, [("x7pro", "cli did %s perm ok" % LID)])

    def test_token_never_leaves(self):
        rid = self.card()["orcaperm"]["rid"]
        self.rpc_reply = b'{"ok":false,"error":"boom"}\n'
        self.perm(True, rid)
        self.rpc_reply = self.resolved("accept")
        self.perm(True, rid)
        c = T.Client(self.srv.port)
        c.send("ping")
        self.csay(c, "送る")
        sent = []
        cv = {"lid": LID, "v2": 8, "scard": self.card(), "cperm": None}
        self.srv._orcacx_perm_view(sent.append, cv)
        everything = "\n".join(self.logs + sent + [str(self.card()), str(self.srv.cards.live()), pr.sessions_line(self.srv.cards.live(), [], v2=8),
                                                    "".join(str(x) for x in self.srv.csaid)])
        self.assertNotIn(TOKEN, everything, "鍵は記録・画面・札に出さない")
        self.assertNotIn("TOKEN-SECRET", everything)
        self.assertFalse(any("SECRETCMD" in x for x in self.logs), "命令の中身は記録に書かない")
        for d, _, files in os.walk(self.dir.name):
            for f in files:
                if f != "orca-runtime.json":
                    with open(os.path.join(d, f), "rb") as fh:
                        self.assertNotIn(TOKEN.encode(), fh.read(), "鍵を別のファイルへ控えない")
        c.close()


if __name__ == "__main__":
    unittest.main()
