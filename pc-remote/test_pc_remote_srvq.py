# -*- coding: utf-8 -*-
"""サーバーの預かり（caps srvq・版は上げない）の試験: 作業中に送った文をサーバーが預かり（srvq.json に書く）、区切りで 1 通ずつ送る。
起こし直しても残る・順を守る・1 つの区切りに 1 通・関所は今までと同じ・送れない文は印を付けて残す（通知 qfail）・24 時間で捨てる・
2 台から同時に送る・古い接続は今まで通り。本物の CLI は使わない（偽の CLI＝testdata/fake_cli.py）。test_pc_remote.py の道具を借りる。"""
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

import pc_remote as pr
import test_pc_remote as T
from test_pc_remote import setUpModule, tearDownModule   # noqa: F401 — 昇格していない前提で回す（以前の固定）

LID1 = "local_aaaaaaaa-0000-4000-8000-000000000001"
LID2 = "local_aaaaaaaa-0000-4000-8000-000000000002"


class Clock:
    def __init__(self):
        self.t, self.m = 1_800_000_000.0, 1000.0

    def wall(self):
        return self.t

    def mono(self):
        return self.m

    def step(self, s):
        self.t += s
        self.m += s


class SrvQueueTest(unittest.TestCase):
    """SrvQueue: 書いてから入れ替え・起こし直し・順・上限・1 区切りに 1 通・送れない印・24 時間・取り消し。"""

    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        self.path = os.path.join(self.dir.name, "pc-remote", "srvq.json")
        self.ck = Clock()
        self.lines = []
        orig = pr.log
        pr.log = self.lines.append
        self.addCleanup(setattr, pr, "log", orig)

    def q(self):
        return pr.SrvQueue(self.path, clock=self.ck.wall, mono=self.ck.mono)

    def test_restart_keeps_order(self):
        q = self.q()
        a = q.add(LID1, "x7pro", "一つ目", back=True, route="wifi")
        b = q.add(LID2, "f7", "べつの会話")
        c = q.add(LID1, "f7", "二つ目")
        self.assertTrue(all(pr.SRVQ_ID_RE.fullmatch(x) for x in (a, b, c)))
        self.assertEqual(os.listdir(os.path.dirname(self.path)), ["srvq.json"], "一時ファイルを残さない（書いてから入れ替え）")
        q2 = self.q()
        snap = q2.snapshot()
        self.assertEqual([x["text"] for x in snap[LID1]], ["一つ目", "二つ目"], "会話ごとの順を守る")
        self.assertEqual([x["id"] for x in snap[LID1]], [a, c])
        self.assertEqual((snap[LID1][0]["back"], snap[LID1][0]["route"], snap[LID1][0]["dev"]), (True, "wifi", "x7pro"))
        self.assertEqual([x["text"] for x in snap[LID2]], ["べつの会話"])
        self.assertFalse(any("一つ目" in x or "二つ目" in x or "べつの会話" in x for x in self.lines), "記録に中身を書かない")

    def test_sending_at_restart_becomes_unsure(self):
        q = self.q()
        iid = q.add(LID1, "x7pro", "送っている最中")
        q.add(LID1, "x7pro", "次")
        self.assertEqual(q.take(LID1)["id"], iid)
        q2 = self.q()
        it = q2.get(iid)
        self.assertEqual((it["state"], it["why"]), ("fail", "unsure"), "届いたか分からない＝二度送らない")
        self.assertEqual(q2.ready(), [LID1], "送れなかった文は後ろの文を止めない")
        self.assertEqual(q2.take(LID1)["text"], "次")
        self.assertIn(("s" + iid, LID1, it["fat"]), q2.alerts())

    def test_broken_file(self):
        os.makedirs(os.path.dirname(self.path))
        with open(self.path, "w", encoding="utf-8") as f:
            f.write("{壊れた")
        self.assertEqual(self.q().snapshot(), {})
        with open(self.path, "w", encoding="utf-8") as f:
            json.dump({"items": [{"id": "zz", "lid": LID1, "text": "x", "at": 1, "state": "wait"},
                                 {"id": "0123456789ab", "lid": "../x", "text": "x", "at": 1, "state": "wait"},
                                 {"id": "0123456789ac", "lid": LID1, "text": "よい", "at": int(self.ck.t * 1000), "state": "wait"}]}, f)
        self.assertEqual([x["text"] for x in self.q().snapshot()[LID1]], ["よい"], "形の違う項目だけ捨てる")

    def test_limit(self):
        q = self.q()
        for i in range(pr.SRVQ_MAX):
            self.assertIsNotNone(q.add(LID1, "x7pro", "文%d" % i))
        self.assertIsNone(q.add(LID1, "x7pro", "あふれ"), "1 会話 10 通まで")
        self.assertIsNotNone(q.add(LID2, "x7pro", "ほかの会話は入る"))

    def test_one_per_stop_and_words(self):
        q = self.q()
        a = q.add(LID1, "x7pro", "一つ目")
        b = q.add(LID1, "x7pro", "二つ目")
        self.assertEqual(q.ready(), [LID1])
        self.assertEqual(q.take(LID1)["id"], a)
        self.assertEqual(q.ready(), [], "送っている最中は次を試さない")
        self.assertIsNone(q.take(LID1))
        self.assertEqual(q.drop(a), "busy", "送っている最中は取り消せない")
        self.assertEqual(q.finish(a, "running"), "wait", "考え中＝待ちへ戻す")
        self.ck.step(pr.SRVQ_RETRY_S - 0.1)
        self.assertEqual(q.ready(), [], "試し直しは間をあける")
        self.ck.step(0.2)
        self.assertEqual(q.take(LID1)["id"], a, "待ちへ戻した文が先頭のまま")
        self.assertEqual(q.finish(a, "ok"), "done")
        self.ck.step(pr.SRVQ_RETRY_S + 1)
        self.assertEqual(q.ready(), [], "送った後は次の区切りまで（SRVQ_GAP_S）試さない")
        self.ck.step(pr.SRVQ_GAP_S)
        self.assertEqual(q.take(LID1)["id"], b)
        self.assertEqual(q.finish(b, "gone"), "fail")
        it = q.get(b)
        self.assertEqual((it["state"], it["why"]), ("fail", "gone"))
        self.assertEqual(q.ready(), [], "送れなかった文は試さない")
        self.assertEqual(q.finish(b, "../"), "fail")
        self.assertEqual(q.get(b)["why"], "error", "訳の語の形でない物は error")
        self.assertEqual(q.drop(b), "ok")
        self.assertEqual(q.drop(b), "gone")
        self.assertEqual(q.finish(b, "ok"), "gone")

    def test_wait_keeps_why(self):
        """待ちへ戻す時は待っている訳の語を why に残す（inuse のまま「後で送ります」だけが出続けた）。送れた・取り消し・失敗の扱いは変えない。"""
        q = self.q()
        a = q.add(LID1, "x7pro", "Orca が開いている会話")
        self.assertEqual(q.get(a)["why"], "", "まだ試していない＝訳は空")
        self.assertEqual(q.take(LID1)["id"], a)
        self.assertEqual(q.finish(a, "inuse"), "wait")
        it = q.get(a)
        self.assertEqual((it["state"], it["why"]), ("wait", "inuse"))
        self.assertEqual(q.snapshot()[LID1][0]["why"], "inuse", "端末へ見せる写しにも入る")
        self.assertEqual(pr.srvq_line(LID1, q.snapshot()[LID1][0]).split(" ")[3:6], ["wait", str(it["at"]), "inuse"], "q の行の訳の欄")
        self.assertEqual(self.q().get(a)["why"], "inuse", "起こし直しても残る")
        # 別の訳に変わったら入れ替わる
        self.ck.step(pr.SRVQ_RETRY_S + 1)
        self.assertEqual(q.take(LID1)["id"], a)
        self.assertEqual(q.finish(a, "running"), "wait")
        self.assertEqual(q.get(a)["why"], "running")
        # 送れた・失敗の扱いは今のまま
        self.ck.step(pr.SRVQ_RETRY_S + 1)
        self.assertEqual(q.take(LID1)["id"], a)
        self.assertEqual(q.finish(a, "gone"), "fail")
        self.assertEqual(q.get(a)["why"], "gone")
        b = q.add(LID2, "x7pro", "送れる")
        q.take(LID2)
        self.assertEqual(q.finish(b, "inuse"), "wait")
        q.take(LID2)
        self.assertEqual(q.finish(b, "ok"), "done")
        self.assertIsNone(q.get(b))
        c = q.add(LID2, "x7pro", "取り消す")
        q.take(LID2)
        q.finish(c, "inuse")
        self.assertEqual(q.drop(c), "ok")

    def test_expire_24h(self):
        q = self.q()
        a = q.add(LID1, "x7pro", "古い")
        self.ck.step(3600)
        b = q.add(LID1, "x7pro", "新しい")
        self.ck.step(pr.SRVQ_TTL_S - 3600 + 1)
        self.assertEqual(q.expire(), 1)
        self.assertIsNone(q.get(a))
        self.assertIsNotNone(q.get(b))
        self.assertIn(("x" + a, LID1, int(self.ck.t * 1000)), q.alerts(), "捨てた知らせ（qfail）")
        self.assertEqual(len(self.q().alerts()), 1, "知らせも起こし直しで残る")
        self.assertEqual(q.drop(b), "ok")
        self.ck.step(pr.SRVQ_NOTE_S + 1)
        self.assertEqual(q.expire(), 0)
        self.assertEqual(q.alerts(), [], "知らせは SRVQ_NOTE_S で消える")
        self.assertTrue(any("捨てた" in x for x in self.lines))

    def test_pause_and_resume(self):
        q = self.q()
        self.assertFalse(q.pause(LID1), "待っている文が無い会話は止めない")
        a = q.add(LID1, "x7pro", "止めた後")
        q.add(LID2, "x7pro", "ほかの会話")
        self.assertTrue(q.pause(LID1))
        self.assertEqual(q.ready(), [LID2], "止めた会話は送らない")
        self.assertEqual(q.snapshot()[LID1][0]["state"], "hold", "端末には hold で見せる")
        self.assertEqual(q.get(a)["state"], "wait", "中は待ちのまま")
        self.assertEqual(self.q().ready(), [LID2], "止めたのも起こし直しで残る")
        self.assertTrue(q.resume(LID1))
        self.assertFalse(q.resume(LID1))
        self.assertEqual(q.ready(), [LID1, LID2])
        q.pause(LID1)
        self.assertEqual(q.drop(a), "ok")
        self.assertNotIn(LID1, q.paused, "待っている文が無くなれば止めも外す")

    def test_line(self):
        it = {"id": "0123456789ab", "state": "fail", "at": 5, "why": "gone", "text": "あ" * (pr.SAY_MAX + 5)}
        p = pr.srvq_line(LID1, it, True).split(" ")
        self.assertEqual(p[:7], ["q", LID1, "0123456789ab", "fail", "5", "gone", "1"])
        self.assertEqual(T.unb64(p[7]), "あ" * pr.SAY_MAX)
        self.assertEqual(pr.srvq_line(LID1, dict(it, why="", state="wait"))[:-1].split(" ")[3:7], ["wait", "5", "-", "0"])


def live(cls, ag, tid, **kw):
    """生きた処理の偽物（test_pc_remote_cliask.live と同じ形）。"""
    s = object.__new__(cls)
    s.ag, s.tid, s.cwd, s.resume = ag, tid, "C:/w", None
    s.model = s.effort = "-"
    s.perm = "ask"
    s.lock = threading.Lock()
    s.busy, s.alive, s.failed, s.closing, s.stopping = True, True, False, False, False
    s.note, s.draft, s.carry = "", "", ""
    s.perms = collections.OrderedDict()
    s.used = s.moved = time.monotonic()
    s.out = []
    s._write = lambda o: s.out.append(o) or True
    s.__dict__.update(kw)
    return s


class SteerTest(unittest.TestCase):
    """今すぐ割り込む（Agents.live_steer・live_steer_ok）: Codex の CLI の会話の考え中だけ turn/steer。"""

    TID = "bbbbbbbb-0000-4000-8000-000000000001"

    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        self.ag = pr.Agents(root=os.path.join(self.dir.name, "agents"), which=lambda k: "C:/bin/" + k, conv_root=self.dir.name)
        self.ag.threads[self.TID] = {"kind": "xcli", "cwd": self.dir.name, "title": "x", "created": 1, "last": 1, "resume": None, "error": ""}
        self.s = live(pr.LiveCodex, self.ag, self.TID, nid=10, calls={}, thread="th", turn="tu", waiting=[], changes={})
        self.ag.live[self.TID] = self.s

    def test_steer(self):
        self.assertTrue(self.ag.live_steer_ok(self.TID))
        self.assertEqual(self.ag.live_steer(self.TID, "割り込み"), "ok")
        self.assertEqual((self.s.out[-1]["method"], self.s.out[-1]["params"]["input"][0]["text"]), ("turn/steer", "割り込み"))
        self.assertEqual(self.ag.live_steer(self.TID, "/skill"), "no", "「/名前」は差し込めない")
        self.assertEqual(self.ag.live_steer(self.TID, "@誰か"), "unsafe")
        self.s.perms["p1"] = {"text": "x", "at": 0}
        self.assertFalse(self.ag.live_steer_ok(self.TID), "許可の答え待ちは割り込まない")
        self.s.perms.clear()
        self.s.busy = False
        self.assertEqual(self.ag.live_steer(self.TID, "止まっている"), "no")
        self.s.busy = True
        self.ag.threads[self.TID]["kind"] = "nokind"
        self.assertFalse(self.ag.live_steer_ok(self.TID), "受け口が起こした CLI の会話の種類だけ")

    def test_stopping_does_not_steer(self):
        """止めた直後（stop した後）は差し込まない・預かりもしない（busy）。番が終わった後の文も同じ。"""
        self.assertTrue(self.s.stop())
        self.assertTrue(self.s.stopping)
        self.assertIsNone(self.ag.live_now(self.TID))
        n = len(self.s.out)
        self.assertEqual(self.s.during("止めた直後"), "busy")
        self.assertEqual(self.ag.live_send(self.TID, "止めた直後に", hold=False), "busy")
        self.assertEqual(len(self.s.out), n)
        self.assertEqual(list(self.s.queued or []), [])
        self.s.stopping, self.s.busy = False, False
        self.assertEqual(self.s.during("終わった後"), "busy")

    def test_hold_false_steers_when_it_can(self):
        self.assertEqual(self.ag.live_send(self.TID, "考え中", hold=False), "ok", "今の番へ差し込める会話は srvq 1 の接続でも差し込む")
        self.assertEqual(self.s.out[-1]["method"], "turn/steer")
        self.assertEqual(self.ag.live_send(self.TID, "/skill", hold=False), "busy", "「/名前」は預かりへ")
        self.s.turn = None
        self.assertEqual(self.ag.live_send(self.TID, "番の番号がまだ無い", hold=False), "busy", "番の番号がまだ無い間も預かりへ")
        self.assertEqual(self.ag.send(self.TID, "@誰か", hold=False), "unsafe", "関所は先")


class ClaudeNowTest(unittest.TestCase):
    """Claude は考え中の番へ user を書いて差し込む。取り込みの知らせ（replay の user）と result の数を合わせる。"""

    TID = "bbbbbbbb-0000-4000-8000-000000000002"

    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        self.ag = pr.Agents(root=os.path.join(self.dir.name, "agents"), which=lambda k: "C:/bin/" + k, conv_root=self.dir.name)
        self.ag.threads[self.TID] = {"kind": "ccli", "cwd": self.dir.name, "title": "x", "created": 1, "last": 1, "resume": None, "error": ""}
        self.s = live(pr.LiveClaude, self.ag, self.TID, mode_ok=True, held=[], inj=(), queued=(), after=None, session="s")
        self.ag.live[self.TID] = self.s
        self.lines = []
        orig = pr.log
        pr.log = self.lines.append
        self.addCleanup(setattr, pr, "log", orig)

    def echo(self, text, replay=True):
        o = {"type": "user", "message": {"role": "user", "content": text}}
        if replay:
            o["isReplay"] = True
        self.s.on(o)

    def test_during_writes_user_into_the_turn(self):
        self.assertEqual(self.ag.live_now(self.TID), "steer")
        self.assertEqual(self.s.during("ついでにこれも"), "ok")
        self.assertEqual(self.s.out[-1], {"type": "user", "message": {"role": "user", "content": "ついでにこれも"}, "parent_tool_use_id": None, "session_id": ""})
        self.assertEqual((list(self.s.queued), list(self.s.inj)), ([], ["ついでにこれも"]), "預からず控える")
        self.assertEqual(self.ag.live_steer(self.TID, "もう一つ"), "ok", "今すぐ送る（qnow）も同じ")
        self.assertEqual(self.ag.live_steer(self.TID, "/context"), "no", "「/名前」は差し込まない")
        self.assertEqual(self.ag.live_steer(self.TID, "@誰か"), "unsafe")

    def test_slash_gate_and_perm_stay_held(self):
        self.assertEqual(self.s.during("/context"), "later")
        self.assertEqual(list(self.s.queued), ["/context"])
        self.assertEqual(self.s.out, [])
        self.s.mode_ok = False   # initialize の返事の照らしが済む前は文を渡さない
        self.assertEqual(self.s.during("まだ"), "later")
        self.assertIsNone(self.ag.live_now(self.TID))
        self.s.mode_ok = True
        self.s.perms["p1"] = {"text": "x", "at": 0}   # 許可待ちは今までどおり busy＝差し込まない
        self.assertIsNone(self.ag.live_now(self.TID))
        self.assertEqual(self.ag.live_send(self.TID, "許可中に"), "busy")
        self.s.perms.clear()
        self.s.busy = False
        self.assertIsNone(self.ag.live_now(self.TID), "考え中でない")

    def test_write_failure_falls_back_to_held(self):
        self.s._write = lambda o: False
        self.assertEqual(self.s.during("書けない"), "later")
        self.assertEqual((list(self.s.queued), list(self.s.inj)), (["書けない"], []))

    def test_limit(self):
        for i in range(pr.LIVE_QUEUE_MAX):
            self.assertEqual(self.s.during("文%d" % i), "ok")
        self.assertEqual(self.s.during("あふれた"), "busy", "控えがいっぱいなら busy（受け口の預かりへ）")
        self.assertEqual(list(self.s.queued), [], "later へ積まない")

    def test_echo_inside_the_turn_keeps_one_result(self):
        self.s.during("ついでに")
        self.echo("ついでに", replay=False)   # replay の印の無い user（道具の結果）では外さない
        self.assertEqual(list(self.s.inj), ["ついでに"])
        self.s.on({"type": "user", "isReplay": True, "message": {"role": "user", "content": [{"type": "text", "text": "ほかの文"}]}})
        self.assertEqual(list(self.s.inj), ["ついでに"])
        self.s.on({"type": "user", "isReplay": True, "message": {"role": "user", "content": [{"type": "text", "text": "ついでに"}]}})
        self.assertEqual(list(self.s.inj), [], "取り込んだ知らせで外す（板には書かない＝記録は Claude 自身の物）")
        self.s.on({"type": "result", "subtype": "success", "is_error": False})
        self.assertFalse(self.s.busy, "番は 1 つ＝result 1 つで終わり")
        self.assertFalse(self.s.pending_end)

    def test_result_before_echo_waits_for_the_next_turn(self):
        """番の終わりの直前に差し込んだ文は次の番になる（確かめた＝result が 2 つ）。1 つ目の result では考え中のまま待つ。"""
        self.s.during("ぎりぎり")
        self.s.on({"type": "result", "subtype": "success", "is_error": False})
        self.assertTrue(self.s.busy, "取り込みの知らせが来ていない＝次の番を待つ")
        self.assertTrue(self.s.pending_end)
        self.assertEqual(self.ag.live_view(self.TID)["st"], "busy")
        self.echo("ぎりぎり")   # 次の番の始まり
        self.assertEqual(list(self.s.inj), [])
        self.s.on({"type": "result", "subtype": "success", "is_error": False})
        self.assertFalse(self.s.busy)
        self.assertFalse(self.s.pending_end)

    def test_no_echo_version_ends_by_idle_timeout(self):
        self.s.during("知らせが来ない版")
        self.s.on({"type": "result", "subtype": "success", "is_error": False})
        self.assertTrue(self.s.busy)
        self.s.expire(self.s.moved + pr.LIVE_INJ_WAIT_S - 1)
        self.assertTrue(self.s.busy, "まだ待つ")
        self.s.expire(self.s.moved + pr.LIVE_INJ_WAIT_S + 1)
        self.assertFalse(self.s.busy, "知らせが来ないまま動かない＝番を終えたと見る")
        self.assertEqual(list(self.s.inj), [])

    def test_stopped_or_failed_turn_does_not_wait(self):
        self.s.during("止める前")
        self.s.stopping = True
        self.s.on({"type": "result", "subtype": "error_during_execution", "is_error": False})
        self.assertFalse(self.s.busy)
        self.assertEqual(list(self.s.inj), [])
        self.s.busy, self.s.stopping = True, False
        self.s.during("失敗の前")
        self.s.on({"type": "result", "subtype": "error", "is_error": True, "result": "x"})
        self.assertFalse(self.s.busy)
        self.assertTrue(self.s.failed)

    def test_stopping_does_not_steer_and_busy_is_returned(self):
        """止めた直後（stopping の間）は差し込まない・預かりもしない（busy）。"""
        self.s.stopping = True
        self.assertIsNone(self.s.now_how())
        self.assertIsNone(self.ag.live_now(self.TID))
        self.assertEqual(self.s.during("止めた直後"), "busy")
        self.assertEqual(self.ag.live_send(self.TID, "止めた直後に", hold=False), "busy")
        self.assertEqual(self.ag.live_send(self.TID, "止めた直後に"), "busy")
        self.assertEqual((self.s.out, list(self.s.queued), list(self.s.inj)), ([], [], []))

    def test_turn_already_ended_is_busy_not_queued(self):
        self.s.busy = False
        self.assertEqual(self.s.during("終わった後"), "busy")
        self.assertEqual(list(self.s.queued), [])
        self.s.busy = True
        self.s.during("/context")
        self.assertEqual(list(self.s.queued), ["/context"], "考え中なら今までどおり預かる")

    def test_cleanup_of_inj_and_pending_end(self):
        self.s.during("控え")
        self.s.on({"type": "result", "subtype": "success", "is_error": False})
        self.assertTrue(self.s.pending_end)
        self.echo("控え")
        self.assertEqual((list(self.s.inj), self.s.pending_end), ([], False), "取り込んだ＝待ちは解く")
        self.s.on({"type": "result", "subtype": "success", "is_error": False})
        self.assertFalse(self.s.busy)
        # 番が替わる・終わる時は必ず片付ける
        self.s.inj, self.s.pending_end = ["古い"], True
        self.s.done("")
        self.assertEqual((list(self.s.inj), self.s.pending_end), ([], False))
        self.s.inj, self.s.pending_end = ["古い"], True
        self.s.say("次の番")
        self.assertEqual((list(self.s.inj), self.s.pending_end), ([], False))

    def test_expire_is_driven_by_pending_end_and_runs_the_sug_turn_end(self):
        ends = []
        self.s._sug_turn_end = lambda err: ends.append(err)
        self.s.inj = ["x"]   # 差し込み済み（まだ result は来ていない）＝長い道具で静かでも終えない
        self.s.expire(self.s.moved + pr.LIVE_INJ_WAIT_S + 5)
        self.assertTrue(self.s.busy)
        self.s.pending_end = True
        self.s.expire(self.s.moved + pr.LIVE_INJ_WAIT_S + 5)
        self.assertFalse(self.s.busy)
        self.assertEqual(ends, [""], "番の終わりの後始末（AI の候補）も通す")

    def test_timeline_from_the_real_claude(self):
        """実機 claude 2.1.351 の時刻つきの記録（testdata/claude_inject_timeline.json・本文を含まない型だけ）: replay の user は書いた時でなく取り込んだ時に出る・result は 1 つ。"""
        import json as _json
        with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "testdata", "claude_inject_timeline.json"), encoding="utf-8") as f:
            rows = _json.load(f)["rows"]
        wr = next(r for r in rows if r.get("tag") == "inject")
        rep_ = next(r for r in rows if r["ev"] == "user" and r.get("isReplay") and r.get("text") == wr["text"])
        res = [r for r in rows if r["ev"] == "result"]
        tool = next(r for r in rows if r["ev"] == "user" and r.get("kind") == "tool_result")
        self.assertGreater(rep_["t"] - wr["t"], 5, "取り込んだ時に出る（書いた時ではない）")
        self.assertGreaterEqual(rep_["t"], tool["t"], "道具の結果の直後")
        self.assertEqual(len(res), 1)
        # この並びをそのままサーバーの担当へ流す＝書いた後も result までは考え中のまま・result 1 つで外れる
        text = wr["text"]
        for r in rows:
            if r.get("tag") == "inject":
                self.assertEqual(self.s.during(text), "ok")
            elif r["ev"] == "user":
                self.s.on({"type": "user", "isReplay": bool(r.get("isReplay")), "message": {"role": "user", "content": r.get("text") or [{"type": r.get("kind")}]}})
                self.assertTrue(self.s.busy)
            elif r["ev"] == "result":
                self.assertTrue(self.s.busy)
                self.s.on({"type": "result", "subtype": "success", "is_error": False})
        self.assertFalse(self.s.busy)
        self.assertEqual((list(self.s.inj), self.s.pending_end), ([], False))

    def test_replay_at_receive_time_ends_early_only_in_the_tail_race(self):
        """replay が「受けた時」に出る形（本物では見ていない）: 番の中なら result 1 つで外れる（早く外れない）。番の終わりの直前なら 1 つ目の result で外れ、
        次の番の間は考え中の表示が無い（既知の限り・本物は取り込んだ時に出るので起きない）。2 つ目の result は何も壊さない。"""
        self.s.during("番の中")
        self.echo("番の中")   # 受けた時に出た
        self.assertTrue(self.s.busy)
        self.s.on({"type": "result", "subtype": "success", "is_error": False})
        self.assertFalse(self.s.busy)
        self.s.busy = True
        self.s.during("終わりぎわ")
        self.echo("終わりぎわ")   # 受けた時＝result の前に出る
        self.s.on({"type": "result", "subtype": "success", "is_error": False})
        self.assertFalse(self.s.busy, "受けた時に出る版では 1 つ目の result で外れる（次の番の間は表示が無い）")
        self.s.on({"type": "result", "subtype": "success", "is_error": False})   # 次の番の result
        self.assertFalse(self.s.busy)
        self.assertFalse(self.s.failed)

    def test_srvq_connection_steers_too_except_held_cases(self):
        """srvq 1 の接続（hold＝偽）でも差し込む。預かりへ回すのは「/」・照らし前・許可待ちだけ。"""
        self.assertEqual(self.ag.live_send(self.TID, "/context", hold=False), "busy", "「/名前」は差し込めない＝預かりへ")
        self.s.mode_ok = False
        self.assertEqual(self.ag.live_send(self.TID, "照らし前", hold=False), "busy", "照らし前も預かりへ")
        self.s.mode_ok = True
        self.assertEqual(self.s.out, [])
        self.assertEqual(self.ag.live_send(self.TID, "すぐ差し込む", hold=False), "ok", "srvq 1 の接続でも差し込む")
        self.assertEqual(self.s.out[-1]["message"]["content"], "すぐ差し込む")
        self.assertEqual(self.ag.live_send(self.TID, "そのまま"), "ok", "言わない端末も同じ")
        self.s.perms["p1"] = {"text": "x", "at": 0}
        self.assertEqual(self.ag.live_send(self.TID, "許可待ち", hold=False), "busy")


class AcpNowTest(unittest.TestCase):
    """ACP の CLI・Antigravity は番の途中へ足す口が無い。確かめた後の qstop だけ session/cancel の後に送る。"""

    TID = "bbbbbbbb-0000-4000-8000-000000000003"

    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        self.ag = pr.Agents(root=os.path.join(self.dir.name, "agents"), which=lambda k: "C:/bin/" + k, conv_root=self.dir.name)
        self.ag.threads[self.TID] = {"kind": "gcli", "cwd": self.dir.name, "title": "x", "created": 1, "last": 1, "resume": None, "error": ""}
        self.s = live(pr.LiveAgy, self.ag, self.TID, nid=10, calls={11: "turn"}, session="agy-s", waiting=[], tools={}, msg="", msg_id=None,
                      queued=(), after=None)
        self.ag.live[self.TID] = self.s
        self.lines = []
        orig = pr.log
        pr.log = self.lines.append
        self.addCleanup(setattr, pr, "log", orig)

    def end_turn(self, reason="cancelled"):
        self.s.on({"jsonrpc": "2.0", "id": 11, "result": {"stopReason": reason}})

    def test_now_asks_for_confirmation_and_does_nothing(self):
        self.assertEqual(self.ag.live_now(self.TID), "stop")
        self.assertEqual(self.ag.live_steer(self.TID, "いますぐ"), "confirm")
        self.assertEqual(self.s.out, [], "確かめる前は何も送らない・止めない")
        self.assertIsNone(self.s.after)

    def test_stop_then_send_after_the_turn_ends(self):
        self.s.queued = ["先に預かった"]
        self.assertEqual(self.ag.live_stopsend(self.TID, "止めて送る"), "ok")
        self.assertEqual(self.s.out[-1], {"jsonrpc": "2.0", "method": "session/cancel", "params": {"sessionId": "agy-s"}})
        self.assertEqual((list(self.s.after), list(self.s.queued), self.s.stopping), (["先に預かった", "止めて送る"], [], True))
        self.assertIsNone(self.ag.live_now(self.TID), "止めている最中は重ねない")
        self.assertEqual([x for x in self.s.out if x.get("method") == "session/prompt"], [], "番の終わりまで送らない")
        self.end_turn()
        prompts = [x for x in self.s.out if x.get("method") == "session/prompt"]
        self.assertEqual(len(prompts), 1)
        self.assertEqual(prompts[0]["params"], {"sessionId": "agy-s", "prompt": [{"type": "text", "text": "先に預かった\n\n止めて送る"}]})
        self.assertTrue(self.s.busy)
        self.assertFalse(self.s.stopping)
        self.assertIsNone(self.s.after)

    def test_error_answer_while_stopping_counts_as_the_interruption(self):
        """止めている最中に番が失敗で返っても、止めた番として扱い（既存の取り決め）、送る文は送る。"""
        self.assertEqual(self.ag.live_stopsend(self.TID, "止めて送る"), "ok")
        self.s.on({"jsonrpc": "2.0", "id": 11, "error": {"code": -32000, "message": "boom"}})
        self.assertEqual([x["params"]["prompt"][0]["text"] for x in self.s.out if x.get("method") == "session/prompt"], ["止めて送る"])

    def test_process_that_ends_while_stopping_leaves_a_note(self):
        self.assertEqual(self.ag.live_stopsend(self.TID, "止めて送る"), "ok")
        self.s.p = mock.Mock()
        self.s.p.stdout = iter([])
        self.s.p.stdin = mock.Mock()
        self.s.p.wait = lambda t=None: 0
        self.s.reader = None
        self.s.end_turn_record = lambda was_busy: None
        self.s._read()
        self.assertIsNone(self.s.after)
        self.assertIn("預かった文（1 通）は送れませんでした", self.s.note)

    def test_refusals(self):
        self.assertEqual(self.ag.live_stopsend(self.TID, "/boost x"), "no")
        self.assertEqual(self.ag.live_stopsend(self.TID, "@誰か"), "unsafe")
        self.s.perms["p1"] = {"text": "x", "at": 0}
        self.assertEqual(self.ag.live_stopsend(self.TID, "許可待ち"), "no")
        self.s.perms.clear()
        self.s.busy = False
        self.assertEqual(self.ag.live_stopsend(self.TID, "考え中でない"), "no")
        self.s.busy, self.s.session = True, None
        self.assertEqual(self.ag.live_stopsend(self.TID, "会話ができる前"), "no")
        self.assertEqual(self.s.out, [])

    def test_stop_that_does_not_go_through_changes_nothing(self):
        self.s.queued = ["預かり"]
        self.s.stop = lambda: False
        self.assertFalse(self.s.stop_then("x"))
        self.assertEqual((list(self.s.queued), self.s.after), (["預かり"], None))

    def test_second_stop_send_while_stopping_is_refused(self):
        """止めている最中は、本番の道（live_stopsend）から 2 通目は届かない（live_now が None）。先の after は壊さない。"""
        self.assertEqual(self.ag.live_stopsend(self.TID, "一つ目"), "ok")
        self.assertEqual(self.ag.live_stopsend(self.TID, "二つ目"), "no")
        self.assertFalse(self.s.stop_then("三つ目"), "直に呼んでも重ねない")
        self.assertEqual(list(self.s.after), ["一つ目"])
        self.assertEqual(len([x for x in self.s.out if x.get("method") == "session/cancel"]), 1)
        self.assertEqual(self.s.during("止めた直後の通常の文"), "busy", "止めた直後は預かりもしない")

    def test_stop_then_checks_the_turn(self):
        self.s.turn_n = 3
        self.assertFalse(self.s.stop_then("x", 2), "確かめた番と違う＝止めない")
        self.assertEqual(self.s.out, [])
        self.assertTrue(self.s.stop_then("x", 3))
        self.assertEqual([x["method"] for x in self.s.out], ["session/cancel"])

    def test_no_answer_to_cancel_returns_the_text_to_the_queue(self):
        self.assertEqual(self.ag.live_stopsend(self.TID, "止めて送る"), "ok")
        self.s.expire(self.s.after_at + pr.LIVE_STOP_WAIT_S - 1)
        self.assertEqual(list(self.s.after), ["止めて送る"], "まだ待つ")
        self.s.expire(self.s.after_at + pr.LIVE_STOP_WAIT_S + 1)
        self.assertIsNone(self.s.after)
        self.assertEqual(list(self.s.queued), ["止めて送る"], "預かりへ戻す")
        self.assertFalse(self.s.stopping)
        self.assertIn("作業を止められませんでした", self.s.note)
        self.assertEqual(self.ag.live_view(self.TID)["note"][:10], "作業を止められません", "画面（会話の板の訳）に出る")
        self.end_turn("end_turn")   # 番が普通に終われば預かりとして送る
        self.assertEqual([x["params"]["prompt"][0]["text"] for x in self.s.out if x.get("method") == "session/prompt"], ["止めて送る"])

    def test_during_after_the_turn_ended_is_busy(self):
        self.s.busy = False
        self.assertEqual(self.s.during("終わった後"), "busy")
        self.assertEqual(list(self.s.queued), [], "送られない預かりを積まない")


    def test_claude_is_steered_not_stopped(self):
        self.ag.threads[self.TID]["kind"] = "ccli"
        self.s = live(pr.LiveClaude, self.ag, self.TID, mode_ok=True, held=[], inj=(), queued=(), after=None)
        self.ag.live[self.TID] = self.s
        self.assertEqual(self.ag.live_now(self.TID), "steer")
        self.assertEqual(self.ag.live_stopsend(self.TID, "x"), "no", "止めて送るは ACP の CLI・Antigravity だけ")
        self.assertEqual(self.s.out, [])


class QFile:
    """サーバーの行のうち q・qn・qed を読み（署名を確かめて conv へ）、ほかの行を試験の Client へ渡す。"""

    def __init__(self, c, f):
        self.c, self.f = c, f

    def readline(self):
        while True:
            r = self.f.readline()
            s = r.strip()
            if s.startswith(("q ", "qn ", "qed ")):
                body, mac = s.rsplit(" ", 1)
                assert pr.sign_reply(self.c.key, self.c.nonce, body) == mac, s
                self.c.conv = getattr(self.c, "conv", []) + [body]
                continue
            return r

    def close(self):
        self.f.close()


def client(port, key=T.KEY, dev="x7pro"):
    c = T.Client(port, key=key, dev=dev)
    c.f = QFile(c, c.f)
    return c


class SrvQServerTest(T.ConvServerBase):
    """サーバー: srvq 1 を言った接続の csay は作業中なら預かる・区切りで 1 通ずつ送る・関所・送れない印・2 台・古い接続。"""

    def setUp(self):
        super().setUp()
        self.work = os.path.join(self.dir.name, "作業")
        os.makedirs(self.work)

        def popen(argv, cwd=None, env=None):
            env = dict(env or os.environ)
            env["FAKE_PROJ"] = self.proj
            return subprocess.Popen([sys.executable, T.FAKE_CLI, os.path.basename(argv[0])] + list(argv[1:]), stdin=subprocess.PIPE,
                                    stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, cwd=cwd, env=env)
        self.ag = pr.Agents(root=os.path.join(self.dir.name, "agents"), which=lambda k: "C:/bin/" + k if k in ("claude", "codex") else None,
                            runner=lambda *a, **k: None, http=lambda *a, **k: (_ for _ in ()).throw(OSError("x")),
                            conv_root=os.path.dirname(self.proj), popen=popen)
        self.srv.agents = self.ag
        self.srv.cards = pr.ConvCards(self.srv.cards, self.ag)
        self.srv.notes = pr.NoteWatch(self.srv)
        self.srv._cli_dirs = lambda: [("作業", self.work)]
        reap = mock.patch.object(pr, "LIVE_REAP_S", 3600)
        reap.start()
        self.addCleanup(reap.stop)
        gap = mock.patch.multiple(pr, SRVQ_GAP_S=0.0, SRVQ_RETRY_S=0.0)   # 区切りは試験が _srvq_tick で回す
        gap.start()
        self.addCleanup(gap.stop)
        self.qpath = os.path.join(self.dir.name, "home", "srvq.json")
        self.srv.srvq_start(pr.SrvQueue(self.qpath), pump=False)
        # 今の番へ差し込める会話（Claude・Codex）は srvq 1 の接続でも差し込む＝預かりの試験は「差し込めない会話」（now_how が None＝照らし前など）で見る。
        # 差し込む試験は self.no_steer.stop() で外す
        self.no_steer = mock.patch.object(pr.LiveClaude, "now_how", lambda self: None)
        self.no_steer.start()
        self.addCleanup(self.no_steer.stop)
        self.lines = []
        orig = pr.log
        pr.log = self.lines.append
        self.addCleanup(setattr, pr, "log", orig)

    def tearDown(self):
        self.ag.live_close_all()
        super().tearDown()

    def start(self, c, text):
        self.assertTrue(c.send("cli new ccli %s %s" % (pr.label_b64(self.work), pr.label_b64(text))).startswith("ok "))
        got = self.until(c, lambda x: x.startswith("cli newed ccli ")).split(" ")
        self.assertEqual(got[4], "ok", got)
        return got[3]

    def say(self, c, lid, text, want):
        c.conv = [x for x in getattr(c, "conv", []) if not x.startswith("csaid ")]
        self.assertTrue(c.send("csay %s %s" % (lid, pr.label_b64(text))).startswith("ok "))
        self.until(c, lambda x: x.startswith("csaid %s " % lid))
        got = [x for x in c.conv if x.startswith("csaid %s " % lid)][0]
        self.assertEqual(got, "csaid %s %s ." % (lid, want))

    def busy(self, lid, want=True, sec=8.0):
        tid = lid[len("local_"):]
        end = time.time() + sec
        while time.time() < end:
            v = self.ag.live_view(tid)
            # 考え中は偽の CLI が「長く」の書きかけを出すまで待つ（それより前の止めるは偽の CLI が読み捨てる）
            if (v["st"] == "busy") == want and (v["draft"] == "考えて" if want else v["perm"] is None):
                return
            time.sleep(0.05)
        self.fail("考え中が %s にならない" % want)

    def got(self, lid):
        p = os.path.join(self.proj, "claude-user-" + lid[len("local_"):] + ".txt")
        if not os.path.exists(p):
            return []
        with open(p, encoding="utf-8") as f:
            return [json.loads(x) for x in f if x.strip()]

    def qn(self, c, lid, n):
        line = self.until(c, lambda x: x.startswith("qn %s " % lid) and (x.split(" ")[2] == "-" if n == 0 else len(x.split(" ")[2].split(",")) == n))
        return [] if n == 0 else line.split(" ")[2].split(",")

    def qline(self, c, iid):
        return [x for x in c.conv if x.startswith("q ") and x.split(" ")[2] == iid][-1].split(" ")

    def test_queue_and_send_one_per_stop(self):
        c = client(self.srv.port)
        c.send("ping")
        self.assertIn(" srvq", c.caps)
        lid = self.start(c, "長く考えて")
        self.busy(lid)
        self.assertTrue(c.send("srvq 1").startswith("ok "))
        self.say(c, lid, "一つ目も長く", "queued")
        self.say(c, lid, "二つ目", "queued")
        ids = self.qn(c, lid, 2)
        self.assertEqual([T.unb64(self.qline(c, i)[7]) for i in ids], ["一つ目も長く", "二つ目"], "預かった順")
        self.assertEqual([self.qline(c, i)[3] for i in ids], ["wait", "wait"])
        with open(self.qpath, encoding="utf-8") as f:
            self.assertEqual(json.load(f)["items"][0]["text"], "一つ目も長く", "ファイルに書いた")
        self.srv._srvq_tick()
        self.assertEqual(self.got(lid), ["長く考えて"], "考え中は送らない")
        # 止めるボタンで止めた＝預かりも止める（送らない・端末には hold）→「今すぐ送る」（qgo）で戻す
        self.assertTrue(c.send("cli stop " + lid).startswith("ok "))
        self.busy(lid, False)
        self.srv._srvq_tick()
        self.assertEqual(self.got(lid), ["長く考えて"], "止めた後は送らない")
        self.until(c, lambda x: x.startswith("q %s %s hold " % (lid, ids[0])))
        self.assertTrue(c.send("qgo " + ids[0]).startswith("ok "))
        self.until(c, lambda x: x == "qed %s ok" % ids[0])
        self.until(c, lambda x: x.startswith("q %s %s wait " % (lid, ids[0])))
        # 戻した＝区切り → 1 通だけ送る（送った番は長い＝次の見回りでは送らない）
        self.srv._srvq_tick()
        self.busy(lid)
        self.srv._srvq_tick()
        self.assertEqual(self.got(lid), ["長く考えて", "一つ目も長く"], "1 つの区切りに 1 通")
        self.assertEqual(self.qn(c, lid, 1), [ids[1]])
        # また止めた → 次の文を送ったら戻す（預かった文が先・新しい文はその後ろ）
        self.assertTrue(c.send("cli stop " + lid).startswith("ok "))
        self.busy(lid, False)
        self.srv._srvq_tick()
        self.assertEqual(len(self.got(lid)), 2, "止めた後は送らない")
        self.say(c, lid, "三つ目", "queued")
        self.srv._srvq_tick()
        self.busy(lid, False)
        self.srv._srvq_tick()
        self.busy(lid, False)
        self.assertEqual(self.got(lid), ["長く考えて", "一つ目も長く", "二つ目", "三つ目"])
        self.qn(c, lid, 0)
        self.assertFalse(any("一つ目" in x or "二つ目" in x for x in self.lines), "記録に中身を書かない")
        # 預かりの無い時の文は今まで通りすぐ送る
        self.say(c, lid, "すぐ送る", "ok")
        c.close()

    def test_gates_and_failures(self):
        c = client(self.srv.port)
        c.send("ping")
        lid = self.start(c, "長く考えて")
        self.busy(lid)
        self.assertTrue(c.send("srvq 1").startswith("ok "))
        self.say(c, lid, "@誰か", "unsafe")   # 頭の @ は預からずに断る（今まで通り）
        self.say(c, lid, "止めた後に", "queued")
        self.say(c, lid, "消える会話へ", "queued")
        a, b = self.qn(c, lid, 2)
        self.assertTrue(c.send("cli stop " + lid).startswith("ok "))
        self.busy(lid, False)
        self.assertTrue(self.srv.srvq.resume(lid), "止めるボタンで止めた＝預かりも止めていた")
        self.srv.title_check = lambda: "strict"   # 区切りで送る時も止めるスイッチを見る
        self.srv._srvq_tick()
        self.until(c, lambda x: x.startswith("q %s %s fail " % (lid, a)))
        self.assertEqual(self.qline(c, a)[5], "stop")
        self.assertEqual(self.got(lid), ["長く考えて"])
        # 送れなかった文は後ろの文を止めない・会話が無くなった＝gone
        self.srv.title_check = lambda: "warn"
        with self.ag.lock:
            self.ag.threads.pop(lid[len("local_"):])
        self.srv._srvq_tick()
        self.until(c, lambda x: x.startswith("q %s %s fail " % (lid, b)) and x.split(" ")[5] == "gone")
        self.assertEqual(self.qn(c, lid, 2), [a, b], "送れなかった文は印を付けて残す")
        # 通知（qfail）: 監視の接続へ（題だけ）
        w = client(self.srv.port)
        w._capsread = True   # 監視には caps が来ない
        self.assertTrue(w.send("notify 1").startswith("ok "))
        end = time.time() + 5
        while time.time() < end and len([x for x in getattr(w, "notes_in", []) if " qfail " in x]) < 2:
            w.send("ping")
            time.sleep(0.1)
        got = [x.split(" ") for x in w.notes_in if x.startswith("nt ") and " qfail " in x]
        self.assertEqual(sorted(x[1] for x in got), sorted(["s" + a, "s" + b]))
        self.assertTrue(all(x[3] == lid for x in got))
        w.close()
        # 取り消す（qed ok・もう無い番号は gone）・割り込めない会話は no
        self.assertTrue(c.send("qdel " + a).startswith("ok "))
        self.until(c, lambda x: x == "qed %s ok" % a)
        self.assertTrue(c.send("qdel " + a).startswith("ok "))
        self.until(c, lambda x: x == "qed %s gone" % a)
        self.assertTrue(c.send("qnow " + b).startswith("ok "))
        self.until(c, lambda x: x == "qed %s no" % b)
        self.assertEqual(self.qn(c, lid, 1), [b])
        c.close()

    def test_now_steers_claude_and_stop_is_not_for_claude(self):
        """今すぐ（qnow）: Claude の考え中の番へ差し込む（q の行の割り込めるは 1）。qstop は止めて送る会話（ACP）だけ＝Claude は no。"""
        c = client(self.srv.port)
        c.send("ping")
        lid = self.start(c, "長く考えて")
        self.busy(lid)
        self.assertTrue(c.send("srvq 1").startswith("ok "))
        self.say(c, lid, "割り込みたい", "queued")   # 差し込めない間（照らし前など）は預かり
        self.say(c, lid, "止めては送れない", "queued")
        a, b = self.qn(c, lid, 2)
        self.no_steer.stop()   # 差し込める状態になった
        self.until(c, lambda x: x.startswith("q %s %s wait " % (lid, a)) and x.split(" ")[6] == "1")
        self.assertEqual(self.qline(c, b)[6], "1")
        self.assertEqual(self.got(lid), ["長く考えて"], "ボタンを押すまでは預かったまま")
        self.assertTrue(c.send("qstop " + b).startswith("ok "))
        self.until(c, lambda x: x == "qed %s no" % b)
        self.assertEqual(self.qn(c, lid, 2), [a, b])
        self.assertTrue(c.send("qnow " + a).startswith("ok "))
        self.until(c, lambda x: x == "qed %s ok" % a)
        self.assertEqual(self.qn(c, lid, 1), [b])
        end = time.time() + 8
        while time.time() < end and self.got(lid) != ["長く考えて", "割り込みたい"]:
            time.sleep(0.05)
        self.assertEqual(self.got(lid), ["長く考えて", "割り込みたい"], "今の番へ user が届いた")
        self.busy(lid, False)   # 番は分かれない（result 1 つで考え中が外れる）
        self.assertFalse(any("割り込みたい" in x for x in self.lines), "記録に中身を書かない")
        c.close()

    def test_now_press_twice_and_overlap_with_the_tick_send_once(self):
        """今すぐ送信は送る前に文を確保する: 2 台の同時押し・送る途中の見回りの take と重ならない（二重送信しない）。"""
        c = client(self.srv.port)
        c.send("ping")
        lid = self.start(c, "長く考えて")
        self.busy(lid)
        self.assertTrue(c.send("srvq 1").startswith("ok "))
        self.say(c, lid, "一度だけ", "queued")
        (a,) = self.qn(c, lid, 1)
        self.no_steer.stop()
        calls = []
        inner = []
        orig = self.ag.live_steer

        def slow(tid, text):
            calls.append(text)
            inner.append(self.srv._srvq_cmd("f7", "qnow", a))   # 送る途中に別の端末が同じ文の「今すぐ」を押した
            inner.append(self.srv._srvq_cmd("f7", "qdel", a))   # 取り消しも「送っている最中」で通らない
            inner.append(self.srv.srvq.take(lid))               # 見回りも取れない
            return orig(tid, text)
        with mock.patch.object(self.ag, "live_steer", slow):
            self.assertEqual(self.srv._srvq_cmd("x7pro", "qnow", a), "ok")
        self.assertEqual(inner, ["busy", "busy", None])
        self.assertEqual(calls, ["一度だけ"])
        self.assertEqual(self.srv._srvq_cmd("f7", "qnow", a), "gone", "送った後はもう無い")
        end = time.time() + 8
        while time.time() < end and self.got(lid) != ["長く考えて", "一度だけ"]:
            time.sleep(0.05)
        self.assertEqual(self.got(lid), ["長く考えて", "一度だけ"], "1 回だけ届いた")
        c.close()

    def test_now_that_cannot_send_puts_the_text_back_to_wait(self):
        c = client(self.srv.port)
        c.send("ping")
        lid = self.start(c, "長く考えて")
        self.busy(lid)
        self.assertTrue(c.send("srvq 1").startswith("ok "))
        self.say(c, lid, "戻る文", "queued")
        (a,) = self.qn(c, lid, 1)
        self.no_steer.stop()
        with mock.patch.object(self.ag, "live_steer", lambda tid, text: "no"):
            self.assertEqual(self.srv._srvq_cmd("x7pro", "qnow", a), "no")
        self.assertEqual(self.srv.srvq.get(a)["state"], "wait", "確保を戻す")
        with mock.patch.object(self.ag, "live_steer", lambda tid, text: (_ for _ in ()).throw(OSError("x"))):
            with self.assertRaises(OSError):
                self.srv._srvq_cmd("x7pro", "qnow", a)
        self.assertEqual(self.srv.srvq.get(a)["state"], "wait", "例外でも戻す")
        c.close()

    def test_slash_text_in_the_queue_is_not_offered_now(self):
        c = client(self.srv.port)
        c.send("ping")
        lid = self.start(c, "長く考えて")
        self.busy(lid)
        self.assertTrue(c.send("srvq 1").startswith("ok "))
        a = self.srv.srvq.add(lid, "x7pro", "/context")
        b = self.srv.srvq.add(lid, "x7pro", "ふつうの文")
        self.no_steer.stop()
        self.until(c, lambda x: x.startswith("q %s %s wait " % (lid, b)) and x.split(" ")[6] == "1")
        self.assertEqual(self.qline(c, a)[6], "0", "「/」で始まる文は差し込めない＝今すぐを出さない")
        c.close()

    def test_replay_at_receive_time_keeps_busy_until_the_result(self):
        """偽の CLI が replay を「受けた時」に出す形でも、考え中は result まで外れない（早く外れない）。"""
        self.no_steer.stop()
        with mock.patch.dict(os.environ, {"FAKE_CLAUDE_REPLAY_AT": "receive"}):
            c = client(self.srv.port)
            c.send("ping")
            lid = self.start(c, "長く考えて")
            self.busy(lid)
            self.assertTrue(c.send("srvq 1").startswith("ok "))
            self.say(c, lid, "受けた時の知らせ", "ok")
            self.assertEqual(self.ag.live_view(lid[len("local_"):])["st"], "busy", "result までは考え中")
            self.busy(lid, False)
            c.close()

    def test_srvq_connection_steers_claude_without_holding(self):
        """srvq 1 の接続でも、サーバーが起こした Claude の考え中の文は預からずにすぐ差し込む（スマホ・PC 版の「全然送れない」の直し）。"""
        self.no_steer.stop()
        c = client(self.srv.port)
        c.send("ping")
        lid = self.start(c, "長く考えて")
        self.busy(lid)
        self.assertTrue(c.send("srvq 1").startswith("ok "))
        self.say(c, lid, "すぐ差し込む", "ok")
        end = time.time() + 8
        while time.time() < end and self.got(lid) != ["長く考えて", "すぐ差し込む"]:
            time.sleep(0.05)
        self.assertEqual(self.got(lid), ["長く考えて", "すぐ差し込む"])
        self.assertEqual(self.srv.srvq.snapshot(), {}, "預かりに並べない")
        self.busy(lid, False)
        c.close()

    def test_two_devices(self):
        c1 = client(self.srv.port)
        c2 = client(self.srv.port, key=T.OTHER, dev="f7")
        c1.send("ping")
        c2.send("ping")
        lid = self.start(c1, "長く考えて")
        self.busy(lid)
        for c in (c1, c2):
            self.assertTrue(c.send("srvq 1").startswith("ok "))
        done = []

        def go(c, text):
            c.send("csay %s %s" % (lid, pr.label_b64(text)))
            done.append(text)
        ts = [threading.Thread(target=go, args=(c1, "一台目から")), threading.Thread(target=go, args=(c2, "二台目から"))]
        for t in ts:
            t.start()
        for t in ts:
            t.join(5)
        self.assertEqual(len(done), 2)
        for c in (c1, c2):
            self.until(c, lambda x: x == "csaid %s queued ." % lid)
        ids1, ids2 = self.qn(c1, lid, 2), self.qn(c2, lid, 2)
        self.assertEqual(ids1, ids2, "どの端末が預けた物も全部の端末へ（同じ並び）")
        self.assertEqual(sorted(T.unb64(self.qline(c1, i)[7]) for i in ids1), ["一台目から", "二台目から"])
        # 二台目が一台目の文を取り消せる
        first = next(i for i in ids1 if T.unb64(self.qline(c1, i)[7]) == "一台目から")
        self.assertTrue(c2.send("qdel " + first).startswith("ok "))
        self.until(c2, lambda x: x == "qed %s ok" % first)
        self.assertEqual(self.qn(c1, lid, 1), [i for i in ids1 if i != first])
        self.assertTrue(c1.send("cli stop " + lid).startswith("ok "))
        self.busy(lid, False)
        rest = [i for i in ids1 if i != first][0]
        self.assertTrue(c2.send("qgo " + rest).startswith("ok "))   # 止めた会話を別の端末が「今すぐ送る」で戻す
        self.until(c2, lambda x: x == "qed %s ok" % rest)
        self.srv._srvq_tick()
        self.busy(lid, False)
        self.assertEqual(self.got(lid), ["長く考えて", "二台目から"])
        c1.close()
        c2.close()

    def test_old_connection_unchanged(self):
        self.no_steer.stop()
        c = client(self.srv.port)
        c.send("ping")
        lid = self.start(c, "長く考えて")
        self.busy(lid)
        # srvq 1 を言わない接続: Claude は考え中の番へすぐ差し込む（以前は later＝番の終わりまで預かった）。預かりには入れない
        self.say(c, lid, "考え中に", "ok")
        end = time.time() + 8
        while time.time() < end and self.got(lid) != ["長く考えて", "考え中に"]:
            time.sleep(0.05)
        self.assertEqual(self.got(lid), ["長く考えて", "考え中に"], "今の番へ user が届いた")
        self.busy(lid, False)   # 取り込んだ知らせ（replay）が来て result 1 つで番が終わる
        self.assertEqual(self.srv.srvq.snapshot(), {})
        self.assertFalse([x for x in c.conv if x.startswith(("q ", "qn "))], "q の行は送らない")
        self.srv.srvq_stop.set()
        c.close()

    def test_restart_keeps_queue(self):
        c = client(self.srv.port)
        c.send("ping")
        lid = self.start(c, "長く考えて")
        self.busy(lid)
        self.assertTrue(c.send("srvq 1").startswith("ok "))
        self.say(c, lid, "起こし直しの後に", "queued")
        c.close()
        self.srv.srvq = pr.SrvQueue(self.qpath)   # サーバーを起こし直した（同じファイルを読む）
        c = client(self.srv.port)
        c.send("ping")
        self.assertTrue(c.send("cli stop " + lid).startswith("ok "))
        c.close()
        self.busy(lid, False)
        self.assertEqual(self.srv.srvq.ready(), [], "止めた会話は送らない")
        self.assertEqual(pr.SrvQueue(self.qpath).ready(), [], "止めたのもファイルに残る")
        self.srv.srvq.resume(lid)
        self.srv._srvq_tick()
        self.busy(lid, False)
        self.assertEqual(self.got(lid), ["長く考えて", "起こし直しの後に"])
        self.assertEqual(self.srv.srvq.snapshot(), {})

    def test_pc_terminal_waits(self):
        # その会話を PC のターミナルで開いている間（pcterm）は作業中と同じ＝預かって、閉じたら送る
        c = client(self.srv.port)
        c.send("ping")
        lid = self.start(c, "最初")
        self.busy(lid, False)
        self.assertTrue(c.send("srvq 1").startswith("ok "))
        self.assertFalse(self.srv.cli_pcterm(lid), "つなぐ所の既定は偽")
        self.srv.cli_pcterm = lambda l: l == lid
        self.say(c, lid, "ターミナルを閉じたら", "queued")
        self.srv._srvq_tick()
        self.assertEqual(self.got(lid), ["最初"], "開いている間は送らない")
        iid = self.qn(c, lid, 1)[0]
        self.until(c, lambda x: x.startswith("q %s %s wait " % (lid, iid)) and x.split(" ")[5] == "pcterm")   # 訳が端末へ届く（教えるだけ・待つのは変わらない）
        for _ in range(3):
            self.srv._srvq_tick()
        time.sleep(1.6)   # 端末へ見直す間（1 秒）を越える
        c.send("ping")
        n = len([x for x in c.conv if x.startswith("q %s %s wait " % (lid, iid)) and x.split(" ")[5] == "pcterm"])
        self.assertEqual(n, 1, "同じ訳の間は同じ行を送り続けない")
        self.srv.cli_pcterm = lambda l: False
        self.srv._srvq_tick()
        self.busy(lid, False)
        self.assertEqual(self.got(lid), ["最初", "ターミナルを閉じたら"])
        c.close()


if __name__ == "__main__":
    unittest.main()
