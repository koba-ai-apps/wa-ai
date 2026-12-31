"""Antigravity のアプリの会話の許可待ちを見つけ、スマホへ許可のカードを出し、
答えをカードの担当（chooser.exe agy-perm）で返す。本物のカードは押さない＝偽の db・偽の担当だけ。"""
import hashlib
import json
import os
import re
import sqlite3
import sys
import tempfile
import threading
import time
import types
import unittest
from contextlib import closing
from unittest import mock

import pc_remote as pr
import test_pc_remote as T

SID = "7da77462-01a6-405d-92e2-d62d57f3aa01"
LID = "local_" + SID
CONV = "アプリUIの点検と改良案"
CMD = 'ssh -o BatchMode=yes fileserver "echo SECRETWORD123"'
SUMMARY = "Check Android SDK availability on fileserver via SSH"


def varint(n):
    out = bytearray()
    while n >= 128:
        out.append((n & 127) | 128)
        n >>= 7
    return bytes(out) + bytes([n])


def vf(n, v):
    return varint(n * 8) + varint(v)


def lf(n, data):
    return varint(n * 8 + 2) + varint(len(data)) + data


def ts(sec, ns=0):
    return vf(1, sec) + vf(2, ns)


def hist(states, base):
    return lf(26, b"".join(lf(1, vf(1, s) + lf(2, ts(base + i * 5))) for i, s in enumerate(states)))


def step(states, base, ask="ask", cmd=CMD, summary=SUMMARY, nested=False, shell="pwsh", tool="run_command", args=None):
    """step 1566・1580 の形の偽物（待っている間は外側 .56.21・終わった後は .147.1.21）。"""
    a = args if args is not None else {"BypassSandbox": True, "CommandLine": cmd, "toolSummary": summary}
    five = (lf(1, ts(base)) + vf(3, 2) + lf(4, lf(1, b"call_1") + lf(2, tool.encode()) + lf(3, json.dumps(a).encode()))
            + hist(states, base) + lf(34, lf(4, ask.encode()) + lf(5, b"This action has been flagged as potentially unsafe.")))
    block = lf(21, lf(1, lf(1, b"command") + lf(2, cmd.encode())) + lf(2, cmd.encode()) + vf(3, 1)
               + lf(5, summary.encode()) + lf(7, shell.encode()))
    pairs = lf(140, lf(1, lf(1, b"CommandLine") + lf(2, cmd.encode())) + lf(1, lf(1, b"toolSummary") + lf(2, summary.encode())))
    outer = lf(147, lf(1, block)) if nested else lf(56, block)
    return vf(1, 132) + vf(4, states[-1]) + lf(5, five) + outer + pairs


class StepTest(unittest.TestCase):
    def test_waiting_step_is_read(self):
        base = int(time.time()) - 60
        p = pr.agy_perm_step(step([1, 2, 9], base))
        self.assertIsNotNone(p)
        self.assertEqual(p["text"], "pwsh\t" + CMD)
        self.assertEqual(p["summary"], SUMMARY)
        self.assertEqual(p["tool"], "run_command")
        self.assertEqual(p["chars"], len(CMD))
        self.assertEqual(p["since"], (base + 10) * 1000, "9 になった時刻")

    def test_nested_form_and_missing_summary_in_args(self):
        """終わった後の形（.147.1.21）でも命令を拾う・引数に toolSummary が無ければ .140.1 の対から・無ければ説明から。"""
        p = pr.agy_perm_step(step([1, 2, 9], 1000, nested=True, args={"CommandLine": CMD}))
        self.assertEqual((p["text"], p["summary"]), ("pwsh\t" + CMD, SUMMARY))

    def test_not_waiting(self):
        self.assertIsNone(pr.agy_perm_step(step([1, 2, 9, 2], 1000)), "9 から先へ進んだ（実行）")
        self.assertIsNone(pr.agy_perm_step(step([1, 2, 9, 2, 3], 1000)), "完了")
        self.assertIsNone(pr.agy_perm_step(step([1, 2], 1000)), "まだ許可待ちでない")
        self.assertIsNone(pr.agy_perm_step(step([1, 2, 9], 1000, ask="auto_approve")), "許可が要らない（auto_approve）")
        self.assertIsNone(pr.agy_perm_step(step([1, 2, 9], 1000, ask="")), "ask の印が無い")
        self.assertIsNone(pr.agy_perm_step(b""), "空")
        self.assertIsNone(pr.agy_perm_step(b"\xff\xff\xff\xff\xff"), "壊れた protobuf")
        self.assertIsNone(pr.agy_perm_step(vf(1, 14)), ".5 が無い")

    def test_non_command_tool_uses_args(self):
        p = pr.agy_perm_step(step([1, 2, 9], 1000, args={"TargetFile": "C:/x/y.txt", "toolSummary": "ファイルを書く"}, cmd="", summary="ファイルを書く"))
        self.assertIsNotNone(p)
        self.assertTrue(p["text"].startswith("run_command\t"), p["text"])
        self.assertIn("C:/x/y.txt", p["text"])
        self.assertNotIn("toolSummary", p["text"])
        self.assertEqual(p["summary"], "ファイルを書く")

    def test_rid_form_and_stability(self):
        p = {"idx": 1580, "since": 123456}
        rid = pr.agy_perm_rid(SID, p)
        self.assertRegex(rid, pr.RID_RE.pattern)
        self.assertTrue(pr.RID_RE.fullmatch(rid))
        self.assertEqual(rid, pr.agy_perm_rid(SID, dict(p)))
        self.assertNotEqual(rid, pr.agy_perm_rid(SID, {"idx": 1581, "since": 123456}))


def make_db(path, rows):
    """rows＝[(idx, step_type, step_format, payload)]。"""
    if os.path.exists(path):
        os.remove(path)
    with closing(sqlite3.connect(path)) as db, db:
        db.execute("CREATE TABLE steps (idx integer PRIMARY KEY, step_type integer, step_format integer, step_payload blob)")
        db.executemany("INSERT INTO steps VALUES (?,?,?,?)", rows)


class ReadTest(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.db = os.path.join(self.dir.name, "c.db")

    def tearDown(self):
        self.dir.cleanup()

    def test_only_last_steps_oldest_pending_and_skips(self):
        rows = [(0, 132, 0, step([1, 2, 9], 100, cmd="old"))]   # 8 step より前の物は読まない
        rows += [(i, 15, 0, b"x") for i in range(1, 6)]
        rows += [(6, 132, 0, step([1, 2, 9], 200, cmd="first-pending")),
                 (7, 132, 0, step([1, 2, 9], 300, cmd="second-pending")),
                 (8, 132, 1, step([1, 2, 9], 400, cmd="future-format")),
                 (9, 132, 0, step([1, 2, 3], 500, cmd="done")),
                 (10, 15, 0, b"reply"), (11, 14, 0, b"user"), (12, 15, 0, b"z")]
        make_db(self.db, rows)
        p = pr.agy_perm_read(self.db)
        self.assertEqual(p["idx"], 6)
        self.assertTrue(p["text"].endswith("first-pending"))
        make_db(self.db, rows[:1] + [(i, 15, 0, b"x") for i in range(1, 12)])
        self.assertIsNone(pr.agy_perm_read(self.db), "古い 9 は最後の 8 step の外")

    def test_big_step_unreadable_db_and_missing(self):
        make_db(self.db, [(1, 132, 0, step([1, 2, 9], 100) + b"\x00" * (pr.AGY_PERM_MAX + 10))])
        self.assertIsNone(pr.agy_perm_read(self.db), "大きすぎる step は読まない")
        self.assertIsNone(pr.agy_perm_read(os.path.join(self.dir.name, "none.db")))
        with open(self.db, "wb") as f:
            f.write(b"not sqlite")
        self.assertIsNone(pr.agy_perm_read(self.db))


class StatusColumnTest(unittest.TestCase):
    """本物の db は steps.status（今の状態番号）を持つ＝9 の step だけ中身を読む。履歴の読みが本当の判定（列が 9 でも履歴が進んでいれば出さない）。"""

    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.db = os.path.join(self.dir.name, "c.db")

    def tearDown(self):
        self.dir.cleanup()

    def make(self, rows):
        with closing(sqlite3.connect(self.db)) as db, db:
            db.execute("CREATE TABLE steps (idx integer PRIMARY KEY, step_type integer, status integer, step_format integer, step_payload blob)")
            db.executemany("INSERT INTO steps VALUES (?,?,?,?,?)", rows)

    def test_status_nine_is_read(self):
        self.make([(1, 15, 3, 0, b"x"), (2, 132, 9, 0, step([1, 2, 9], 100, cmd="pending")), (3, 132, 3, 0, step([1, 2, 9], 200, cmd="status-says-done"))])
        p = pr.agy_perm_read(self.db)
        self.assertEqual(p["idx"], 2)
        self.assertTrue(p["text"].endswith("pending"))

    def test_history_is_the_truth(self):
        self.make([(1, 132, 9, 0, step([1, 2, 9, 2, 3], 100))])
        self.assertIsNone(pr.agy_perm_read(self.db), "列は 9 のまま・履歴は進んでいる")
        os.remove(self.db)
        self.make([(1, 132, 0, 0, step([1, 2, 9], 100))])
        self.assertIsNone(pr.agy_perm_read(self.db), "列が 9 でない step は読まない（本物の db は列と履歴が同じ）")


class CardTest(unittest.TestCase):
    """AntigravityCards: 動いている（RUNNING）会話の db が許可待ちならカードに agyperm・進めば消える。"""

    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.root = self.dir.name
        os.makedirs(os.path.join(self.root, "conversations"))
        self.db = os.path.join(self.root, "conversations", SID + ".db")
        self.now = time.time()

    def tearDown(self):
        self.dir.cleanup()

    def summaries(self, running=True, minutes_ago=1):
        path = os.path.join(self.root, "conversation_summaries.db")
        if os.path.exists(path):
            os.remove(path)
        when = time.strftime("%Y-%m-%d %H:%M:%S+00:00", time.gmtime(self.now - minutes_ago * 60))
        with closing(sqlite3.connect(path)) as db, db:
            db.execute("""CREATE TABLE conversation_summaries (conversation_id, title, last_modified_time, parent_conversation_id,
                          nesting_depth, step_count, status, not_fully_idle, killed, workspace_uris)""")
            db.execute("INSERT INTO conversation_summaries VALUES (?,?,?,?,?,?,?,?,?,?)",
                       (SID, CONV, when, "", 0, 5, pr.AGY_RUNNING if running else "CASCADE_RUN_STATUS_IDLE", 1 if running else 0, 0, None))

    def cards(self):
        return pr.AntigravityCards(root=self.root, every=0, days=10 ** 6).live()

    def waiting(self, base=None):
        make_db(self.db, [(1, 15, 0, b"x"), (2, 132, 0, step([1, 2, 9], int(base or self.now) - 30))])

    def test_waiting_card_has_agyperm_and_clears_when_it_moves_on(self):
        self.summaries()
        self.waiting()
        src = pr.AntigravityCards(root=self.root, every=0, days=10 ** 6)
        c = src.live()[0]
        p = c["agyperm"]
        self.assertTrue(pr.RID_RE.fullmatch(p["rid"]))
        self.assertEqual((p["summary"], p["idx"], p["chars"]), (SUMMARY, 2, len(CMD)))
        self.assertEqual(src.live()[0]["agyperm"]["rid"], p["rid"], "同じ許可待ちは同じ番（読み直しても送り直さない）")
        # 許されて実行へ進んだ（履歴が 9 から 2 へ）＝消える
        make_db(self.db, [(1, 15, 0, b"x"), (2, 132, 0, step([1, 2, 9, 2], int(self.now) - 30))])
        os.utime(self.db, (self.now + 5, self.now + 5))
        self.assertNotIn("agyperm", src.live()[0])

    def test_not_running_or_old_or_no_db_has_no_perm(self):
        self.summaries(running=False)
        self.waiting()
        self.assertNotIn("agyperm", self.cards()[0], "動いていない会話は読まない")
        self.summaries()
        self.waiting(base=self.now - pr.AGY_PERM_OLD_S - 600)
        self.assertNotIn("agyperm", self.cards()[0], "6 時間より古い印は出さない")
        os.remove(self.db)
        open(self.db, "wb").close()
        self.assertNotIn("agyperm", self.cards()[0], "読めない db")

    def test_stale_heartbeat_still_shows_the_wait(self):
        """許可待ちは人が答えるまで何も書かれない＝busy を外す 15 分を過ぎても出す（busy でなくても run なら読む）。"""
        self.summaries(minutes_ago=40)
        self.waiting()
        os.utime(self.db, (self.now - 3000, self.now - 3000))
        c = self.cards()[0]
        self.assertFalse(c["busy"])
        self.assertIn("agyperm", c)

    def test_sessions_line_flags(self):
        self.summaries()
        self.waiting()
        cards = self.cards()
        for v2 in (7, 8, 9, 10, 11):
            line = pr.sessions_line(cards, [], v2=v2)
            self.assertRegex(line, r"%s,[^,]*,\d+,r?ao?l,-,gemini" % LID)
        for v2 in (4, 5, 6):
            self.assertNotRegex(pr.sessions_line(cards, [], v2=v2), r",[a-z]*l,-,gemini", "古い電話には印 l を付けない")
        # 許可待ちでなければ今まで通り（a・l は付かない）
        self.summaries(running=False)
        line = pr.sessions_line(self.cards(), [], v2=8)
        self.assertNotRegex(line, r",[a-z]*[al][a-z]*,-,gemini")
        # スマホの Conv.FLAGS_V4（s r a f o l の順）に合う
        self.summaries()
        flags = pr.sessions_line(cards, [], v2=8).split(" ")[1].split(",")[3]
        self.assertRegex(flags, r"s?r?a?f?o?l?")


class Env(unittest.TestCase):
    """偽の db・偽の担当をつないだサーバー（Server の _agy_perm_view・_cli を直接呼ぶ）。"""

    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.root = self.dir.name
        os.makedirs(os.path.join(self.root, "conversations"))
        self.db = os.path.join(self.root, "conversations", SID + ".db")
        self.now = time.time()
        CardTest.summaries(self)
        make_db(self.db, [(1, 15, 0, b"x"), (2, 132, 0, step([1, 2, 9], int(self.now) - 30))])
        self.calls = []
        self.reply = ("ok", ["acting"])
        self.dry_reply = ("dry", ["perm: card ok / option select on=False / submit invoke / options 1:0 2:0 3:0 4:0 / verdict(before press) False"])
        self.advance = True   # 担当が押したら db の履歴を 9 から進める

        self.live = [True]
        self.dries = []

        def permer(sid, title, summary, yes, dry=False):
            self.calls.append((sid, title, summary, yes))
            self.dries.append(dry)
            if dry:
                return self.dry_reply
            if self.advance and self.reply[0] == "ok":
                make_db(self.db, [(1, 15, 0, b"x"), (2, 132, 0, step([1, 2, 9, 2], int(self.now) - 30))])
                os.utime(self.db, (self.now + 60, self.now + 60))
            return self.reply

        self.mode = ["warn"]
        natives = pr.NativeCards([pr.AntigravityCards(root=self.root, every=0, days=10 ** 6)])
        self.threads_before = set(threading.enumerate())
        self.srv = pr.Server(pr.Pad(T.FakeInj()), port=0, keys=lambda: {"x7pro": T.KEY}, idle=2.0,
                             cards=pr.CcdCards(dirs=lambda: [], every=0), natives=natives,
                             agy_permer=permer, title_check=lambda: self.mode[0], agyperm_live=lambda: self.live[0])
        self.patch = mock.patch.object(sys, "platform", "win32")
        self.patch.start()

    def tearDown(self):
        self.srv.close()
        try:   # サーバーのスレッド（待ち・接続・カードの前もって読み）は close の後も少し走る＝db を読み終えてから置き場を消す
            T.join_new_threads(self, self.threads_before)
        finally:
            self.patch.stop()
            self.dir.cleanup()

    def rid(self):
        return self.srv.cards.find(LID)["agyperm"]["rid"]

    def perm(self, yes=True, rid=None):
        return self.srv._cli(("perm", LID, rid or self.rid(), yes), "wifi")


class ViewTest(Env):
    def view(self, v2=8, card="auto"):
        sent = []
        cv = {"lid": LID, "v2": v2, "scard": self.srv.cards.find(LID) if card == "auto" else card, "cperm": None}
        return sent, cv

    def test_cli_perm_line_same_shape_as_cli_conversation(self):
        sent, cv = self.view()
        self.srv._agy_perm_view(sent.append, cv)
        p = self.srv.cards.find(LID)["agyperm"]
        self.assertEqual(len(sent), 1)
        self.assertTrue(sent[0].startswith("cli perm %s %s " % (LID, p["rid"])))
        self.assertEqual(T.unb64(sent[0].split(" ")[4]), "pwsh\t" + CMD, "電話が読む「道具<TAB>中身」")
        self.srv._agy_perm_view(sent.append, cv)
        self.assertEqual(len(sent), 1, "同じ問いは送り直さない")
        # 問いが消えた（許可された）＝「- .」を 1 回
        cv["scard"] = dict(cv["scard"])
        cv["scard"].pop("agyperm")
        self.srv._agy_perm_view(sent.append, cv)
        self.srv._agy_perm_view(sent.append, cv)
        self.assertEqual(sent[1:], ["cli perm %s - ." % LID])
        # パネルを空にしたスマホへ送り直す（cperm を None に戻す＝start()）
        cv["scard"] = self.srv.cards.find(LID)
        cv["cperm"] = None
        self.srv._agy_perm_view(sent.append, cv)
        self.assertEqual(len(sent), 3)

    def test_nothing_sent_without_a_perm_or_for_old_phones_or_other_cards(self):
        sent, cv = self.view(v2=6)
        self.srv._agy_perm_view(sent.append, cv)
        self.assertEqual(sent, [], "sessions 6 以前の電話は cli の行を知らない")
        sent, cv = self.view(card=None)
        self.srv._agy_perm_view(sent.append, cv)
        self.assertEqual(sent, [])
        sent, cv = self.view(card={"lid": LID, "src": "codex", "agyperm": {"rid": "p1", "text": "a\tb"}})
        self.srv._agy_perm_view(sent.append, cv)
        self.assertEqual(sent, [], "Antigravity 以外の札は出さない")
        sent, cv = self.view(card={"lid": LID, "src": "gemini", "title": "x"})
        self.srv._agy_perm_view(sent.append, cv)
        self.assertEqual(sent, [], "許可待ちでなければ何も送らない（始めに「- .」も送らない）")


class AnswerTest(Env):
    def setUp(self):
        super().setUp()
        self.logs = []
        self.lp = mock.patch.object(pr, "log", lambda m: self.logs.append(m))
        self.lp.start()
        self.cp = mock.patch.object(pr, "AGY_PERM_CONFIRM_S", 0.5)
        self.cp.start()

    def tearDown(self):
        self.cp.stop()
        self.lp.stop()
        super().tearDown()

    def test_yes_presses_with_toolsummary_and_confirms(self):
        rid = self.rid()
        self.assertEqual(self.perm(True, rid), "cli did %s perm ok" % LID)
        self.assertEqual(self.calls, [(SID, CONV, SUMMARY, True)], "会話の題（前置きの Antigravity・を除く）と今の toolSummary を係へ")
        self.assertEqual(self.perm(True, rid), "cli did %s perm gone" % LID, "もう進んだ（札が消えた）")

    def test_no_presses_no(self):
        self.assertEqual(self.perm(False), "cli did %s perm ok" % LID)
        self.assertEqual(self.calls[0][3], False)

    def test_wrong_rid_never_presses(self):
        self.assertEqual(self.perm(True, "p1"), "cli did %s perm gone" % LID)
        self.assertEqual(self.calls, [])

    def test_no_double_press_when_unconfirmed(self):
        self.advance = False
        rid = self.rid()
        self.assertEqual(self.perm(True, rid), "cli did %s perm unconfirmed" % LID, "押したが db が進まない")
        self.assertEqual(self.perm(True, rid), "cli did %s perm gone" % LID, "押したかもしれない札は押し直さない")
        self.assertEqual(len(self.calls), 1)

    def test_chooser_words_pass_through_and_can_retry(self):
        self.reply = ("notfound", [])
        self.assertEqual(self.perm(True), "cli did %s perm notfound" % LID)
        self.reply = ("mismatch", [])
        self.assertEqual(self.perm(True), "cli did %s perm mismatch" % LID, "押していなければ押し直せる")
        self.reply = ("zzz", [])
        self.assertEqual(self.perm(False), "cli did %s perm error" % LID, "知らない語は error")
        self.reply = ("unverified", ["acting"])
        self.assertEqual(self.perm(True), "cli did %s perm unverified" % LID)
        self.assertEqual(self.perm(True), "cli did %s perm gone" % LID, "選んだ形跡（acting）がある札は押し直さない")

    def test_strict_blocks_yes_but_not_no(self):
        self.mode[0] = "strict"
        self.assertEqual(self.perm(True), "cli did %s perm stop" % LID)
        self.assertEqual(self.calls, [])
        self.assertEqual(self.perm(False), "cli did %s perm ok" % LID)

    def test_unsupported_platform_or_no_presser(self):
        with mock.patch.object(sys, "platform", "linux"):
            self.assertEqual(self.perm(True), "cli did %s perm unsupported" % LID)
        self.srv.agy_permer = None
        self.assertEqual(self.perm(True), "cli did %s perm unsupported" % LID)
        self.assertEqual(self.calls, [])

    def test_busy_when_another_press_is_running(self):
        self.assertTrue(self.srv.agy_perm_lock.acquire(blocking=False))
        try:
            self.assertEqual(self.perm(True), "cli did %s perm busy" % LID)
        finally:
            self.srv.agy_perm_lock.release()
        self.assertEqual(self.calls, [])

    def test_stop_and_unknown_conversation(self):
        self.assertEqual(self.srv._cli(("stop", LID), "wifi"), "cli did %s stop idle" % LID)
        other = "local_11111111-1111-4111-8111-111111111111"
        self.assertEqual(self.srv._cli(("perm", other, "p1", True), "wifi"), "cli did %s perm gone" % other)
        self.assertEqual(self.calls, [])

    def test_always_kind_not_pressed(self):
        # アプリの会話の許可は画面のボタンを押すだけ＝「いつも」の種類は押さずに nokind
        for k in ("allow_always", "reject_always"):
            self.assertEqual(self.srv._cli(("perm", LID, self.rid(), k == "allow_always", k), "wifi"), "cli did %s perm nokind" % LID)
        self.assertEqual(self.calls, [])

    def test_ble_route_does_not_answer(self):
        self.assertEqual(self.srv._cli(("perm", LID, self.rid(), True), "ble"), "cli did %s perm gone" % LID)
        self.assertEqual(self.calls, [])

    def test_log_has_no_command_text(self):
        self.perm(True)
        self.assertTrue([x for x in self.logs if "許可" in x], self.logs)
        for x in self.logs:
            self.assertNotIn("SECRETWORD123", x)
            self.assertNotIn(SUMMARY, x)
        self.assertTrue([x for x in self.logs if "命令 %d 字" % len(CMD) in x], "字数だけ")

    def test_empty_summary_or_title_never_presses(self):
        c = dict(self.srv.cards.find(LID))
        p = dict(c["agyperm"], summary="")
        self.assertEqual(self.srv._agy_perm_press(LID, p["rid"], p, c, True), "mismatch")
        c2 = dict(c, title="Antigravity・（名前なし）")
        self.assertEqual(self.srv._agy_perm_press(LID, p["rid"], c["agyperm"], c2, True), "mismatch")
        self.assertEqual(self.calls, [])


class SafetyTest(AnswerTest):
    """押す直前の読み直し・dry の切り替え（agyperm_live）・別のスレッド・読めない db。"""
    locals().update({n: None for n in dir(AnswerTest) if n.startswith("test_")})   # 土台の試験は回さない

    def test_reread_before_press_blocks_a_moved_on_wait(self):
        rid = self.rid()
        make_db(self.db, [(1, 15, 0, b"x"), (2, 132, 0, step([1, 2, 9, 2], int(self.now) - 30))])   # スマホの画面から押すまでに進んだ
        os.utime(self.db, (self.now + 70, self.now + 70))
        self.assertEqual(self.perm(True, rid), "cli did %s perm gone" % LID)
        self.assertEqual(self.calls, [], "進んだ許可待ちは押さない")

    def test_reread_blocks_a_different_wait(self):
        c = dict(self.srv.cards.find(LID))   # スマホが見ていたカード
        p = dict(c["agyperm"])
        make_db(self.db, [(1, 15, 0, b"x"), (2, 132, 0, step([1, 2, 9], int(self.now) - 30, summary="別の道具"))])   # 同じ idx・時刻で題だけ替わった
        os.utime(self.db, (self.now + 80, self.now + 80))
        self.assertEqual(self.srv._agy_perm_press(LID, p["rid"], p, c, True), "gone", "summary が替わった")
        self.assertEqual(self.calls, [])

    def test_unreadable_db_before_press(self):
        c = dict(self.srv.cards.find(LID))
        p = dict(c["agyperm"])
        with open(self.db, "wb") as f:
            f.write(b"not sqlite")
        self.assertEqual(self.srv._agy_perm_press(LID, p["rid"], p, c, True), "unreadable")
        self.assertEqual(self.calls, [])

    def test_unreadable_db_when_confirming_is_not_ok(self):
        def permer(sid, title, summary, yes, dry=False):
            self.calls.append(1)
            with open(self.db, "wb") as f:
                f.write(b"not sqlite")
            return "ok", ["acting"]
        self.srv.agy_permer = permer
        self.assertEqual(self.perm(True), "cli did %s perm unconfirmed" % LID, "読めない＝許可待ちが消えたのではない")

    def test_dry_when_not_live(self):
        self.live[0] = False
        with mock.patch.object(pr, "log", lambda m: self.logs.append(m)):
            self.assertEqual(self.perm(True), "cli did %s perm dry" % LID)
            self.assertEqual(self.perm(False), "cli did %s perm dry" % LID, "照らしは何度でも（押し直しの封は付けない）")
        self.assertEqual(self.dries, [True, True], "係は dry で呼ばれる＝押さない")
        self.assertIsNotNone(pr.agy_perm_read(self.db), "db は進んでいない")
        self.assertTrue([x for x in self.logs if "照らし" in x and "perm:" in x], "照らした行は記録へ")
        for x in self.logs:
            self.assertNotIn("SECRETWORD123", x)
        self.live[0] = True
        self.assertEqual(self.perm(True), "cli did %s perm ok" % LID)
        self.assertEqual(self.dries[-1], False, "true にすると押す")

    def test_a_failed_dry_check_is_logged_and_the_screen_word_stays_plain(self):
        """押さない設定の間は、照らせなかった訳は記録へ・端末への答えは dry（画面は「PC の画面で答える」）。内輪の語を出さない。"""
        self.live[0] = False
        self.dry_reply = ("notfound", [])
        with mock.patch.object(pr, "log", lambda m: self.logs.append(m)):
            self.assertEqual(self.perm(True), "cli did %s perm dry" % LID)
        self.assertTrue([x for x in self.logs if "→ notfound" in x], self.logs)

    def test_live_default_is_false(self):
        bare = pr.Server(pr.Pad(T.FakeInj()), port=0, keys=lambda: {}, idle=2.0)
        try:
            self.assertFalse(bare.agyperm_live())
        finally:
            bare.close()
        self.assertFalse(pr.agyperm_live({}))
        self.assertFalse(pr.agyperm_live({"agyperm_live": "true"}), "文字は通さない")
        self.assertTrue(pr.agyperm_live({"agyperm_live": True}))

    def test_press_runs_in_another_thread_and_answer_goes_to_cliaid(self):
        gate = threading.Event()
        main = threading.get_ident()
        seen = []
        orig = self.srv.agy_permer

        def permer(sid, title, summary, yes, dry=False):
            seen.append(threading.get_ident())
            gate.wait(5)
            return orig(sid, title, summary, yes, dry=dry)
        self.srv.agy_permer = permer
        t0 = time.time()
        got = self.srv._cli(("perm", LID, self.rid(), True), "wifi", dev="x7pro")
        self.assertIsNone(got, "接続の糸は待たない（訳は後で）")
        self.assertLess(time.time() - t0, 1.0)
        self.assertEqual(self.perm(True), "cli did %s perm busy" % LID, "押している最中は別の札を押さない")
        gate.set()
        end = time.time() + 5
        while time.time() < end and not self.srv.cliaid:
            time.sleep(0.05)
        self.assertEqual(self.srv.cliaid, [("x7pro", "cli did %s perm ok" % LID)])
        self.assertNotEqual(seen[0], main)
        self.assertFalse(self.srv.agy_perm_lock.locked(), "錠は必ず戻す")

    until = T.ConvOnlyServerTest.until

    def test_over_the_wire_answer_arrives_later_on_the_same_connection(self):
        """本物の接続（署名つき）: 「cli perm」の返事の「ok」の後に、別のスレッドが「cli did」を送る。"""
        threading.Thread(target=self.srv.serve_forever, daemon=True).start()
        c = T.Client(self.srv.port)
        c.send("ping")
        self.assertTrue(c.send("sessions 8").startswith("ok "))
        self.assertTrue(c.send("cli perm %s %s y" % (LID, self.rid())).startswith("ok "))
        self.until(c, lambda x: x == "cli did %s perm ok" % LID, 8)
        self.assertEqual(self.calls, [(SID, CONV, SUMMARY, True)])
        c.close()

    def test_failure_in_thread_still_answers_and_unlocks(self):
        def boom(sid, title, summary, yes, dry=False):
            raise RuntimeError("x")
        self.srv.agy_permer = boom
        self.assertIsNone(self.srv._cli(("perm", LID, self.rid(), True), "wifi", dev="x7pro"))
        end = time.time() + 5
        while time.time() < end and not self.srv.cliaid:
            time.sleep(0.05)
        self.assertEqual(self.srv.cliaid[0][1], "cli did %s perm error" % LID)
        self.assertFalse(self.srv.agy_perm_lock.locked())

    def test_immediate_words_do_not_go_through_cliaid(self):
        self.assertEqual(self.srv._cli(("perm", LID, "p1", True), "wifi", dev="x7pro"), "cli did %s perm gone" % LID)
        self.assertEqual(self.srv.cliaid, [])


class UnreadableCardTest(CardTest):
    """db が読めなかった時は「許可待ちなし」を覚えない。"""
    locals().update({n: None for n in dir(CardTest) if n.startswith("test_")})

    def test_unreadable_is_not_remembered_as_none(self):
        self.summaries()
        self.waiting()
        real = pr.agy_perm_try
        src = pr.AntigravityCards(root=self.root, every=0, days=10 ** 6)
        with mock.patch.object(pr, "agy_perm_try", lambda path: (False, None)):
            self.assertNotIn("agyperm", src.live()[0], "初めて読めない＝出さない")
        self.assertIn("agyperm", src.live()[0], "stamp も覚えていない＝次の見回りで読めれば出る")
        with mock.patch.object(pr, "agy_perm_try", lambda path: (False, None)):
            os.utime(self.db, (self.now + 9, self.now + 9))
            self.assertIn("agyperm", src.live()[0], "出ていた許可待ちは読めない間も消さない")
        self.assertEqual(real(self.db)[0], True)

    def test_try_words(self):
        self.waiting()
        self.assertEqual(pr.agy_perm_try(self.db)[0], True)
        self.assertEqual(pr.agy_perm_try(os.path.join(self.root, "none.db")), (False, None))
        make_db(self.db, [(1, 15, 0, b"x")])
        self.assertEqual(pr.agy_perm_try(self.db), (True, None), "読めて許可待ちが無い")


class NoteTest(unittest.TestCase):
    """監視の接続へ出す通知（nt）: CLI の許可と同じ「perm」を、NOTIFY_PERM_S 答えが無い時だけ・題だけ（命令は載せない）。"""

    def scan(self, since_ms, wall=1000.0):
        card = {"lid": LID, "title": "Antigravity・" + CONV, "agyperm": {"rid": "p5", "since": since_ms, "text": "pwsh\t" + CMD}}
        rx = types.SimpleNamespace(cards=types.SimpleNamespace(live=lambda: [card]), agents=None, replies=None)
        return pr.NoteWatch(rx, mono=lambda: 100.0, wall=lambda: wall).items()

    def test_perm_note_after_wait(self):
        got = self.scan(990000)
        self.assertEqual(len(got), 1)
        n = list(got.values())[0]
        self.assertEqual((n["kind"], n["lid"], n["since"]), ("perm", LID, 990000))
        self.assertEqual(n["title"], "Antigravity・" + CONV)
        self.assertNotIn("SECRETWORD123", json.dumps(n, ensure_ascii=False), "命令は載せない")
        self.assertTrue(list(got)[0].startswith("p"))

    def test_no_note_before_the_wait_or_without_perm(self):
        self.assertEqual(self.scan(995500), {}, "PC の前で別の道から答える間は鳴らさない")
        rx = types.SimpleNamespace(cards=types.SimpleNamespace(live=lambda: [{"lid": LID, "title": "x"}]), agents=None, replies=None)
        self.assertEqual(pr.NoteWatch(rx, mono=lambda: 100.0, wall=lambda: 1000.0).items(), {})
        bad = types.SimpleNamespace(cards=types.SimpleNamespace(live=lambda: 1 / 0), agents=None, replies=None)
        with mock.patch.object(pr, "log", lambda m: None):
            self.assertEqual(pr.NoteWatch(bad, mono=lambda: 100.0, wall=lambda: 1000.0).items(), {}, "札が読めなくても落ちない")


class ChooserRunTest(unittest.TestCase):
    def test_argv_only_y_or_n(self):
        got = []

        def runner(argv, **kw):
            got.append(argv)
            return types.SimpleNamespace(stdout=b"acting\nok\n")

        b = lambda s: __import__("base64").b64encode(s.encode("utf-8")).decode()
        self.assertEqual(pr.chooser_agy_perm(SID, CONV, SUMMARY, True, chooser="x.exe", run=runner), ("ok", ["acting"]))
        self.assertEqual(got[0], ["x.exe", "agy-perm", SID, b(CONV), b(SUMMARY), "y"])
        pr.chooser_agy_perm(SID, CONV, SUMMARY, False, dry=True, chooser="x.exe", run=runner)
        self.assertEqual(got[1], ["x.exe", "agy-perm", SID, b(CONV), b(SUMMARY), "n", "dry"])
        self.assertEqual(pr.chooser_agy_perm(SID, CONV, SUMMARY, True, chooser=lambda: None), ("error", ["札の係を組めない"]))

    def test_words(self):
        for w in ("notfound", "mismatch", "nooption", "nobutton", "unverified", "nosubmit", "nosession", "dry", "switched"):
            r = types.SimpleNamespace(stdout=(w + "\n").encode())
            self.assertEqual(pr.chooser_agy_perm(SID, CONV, SUMMARY, True, chooser="x.exe", run=lambda a, **k: r)[0], w)
        r = types.SimpleNamespace(stdout=b"error:NullReferenceException x")
        self.assertEqual(pr.chooser_agy_perm(SID, CONV, SUMMARY, True, chooser="x.exe", run=lambda a, **k: r)[0], "error")

        def boom(a, **k):
            raise pr.subprocess.TimeoutExpired(a, 30)
        self.assertEqual(pr.chooser_agy_perm(SID, CONV, SUMMARY, True, chooser="x.exe", run=boom),
                         ("error", ["札の係が答えない（TimeoutExpired）", "acting"]))

    def test_wired_into_chooser_runs(self):
        self.assertIn("agy_permer", pr.chooser_runs("x.exe"))


class ChooserSourceTest(unittest.TestCase):
    """chooser.cs（C#）は組んで selftest ok を確かめる（csc が要る＝手で: README）。ここでは約束の形だけ。"""

    @classmethod
    def setUpClass(cls):
        with open(os.path.join(os.path.dirname(os.path.abspath(pr.__file__)), "chooser.cs"), encoding="utf-8") as f:
            cls.src = f.read()
        i = cls.src.index("static string AgyPerm(")
        cls.body = cls.src[i:cls.src.index("static void Probe()", i)]

    def test_command_and_dispatch(self):
        self.assertIn('a[0] == "agy-perm"', self.src)
        self.assertIn('(a[4] == "y" || a[4] == "n")', self.src)

    def _fn(self, head, tail):
        i = self.src.index(head)
        return self.src[i:self.src.index(tail, i)]

    def test_never_clicks_by_coordinates_or_keys(self):
        """agy-perm の道（本体・ウィンドウの探し・部品を押す関数・読み返し）に座標・キー・前に出す道が無く、会話の切り替えは UIA の押すだけ。"""
        body, ask = self.body.split("// ---- 2026-12-30", 1)   # 後ろ半分＝選ぶ形の問い（agy-ask）
        parts = [body, self._fn("static string AgyPermWindow(", "/// <summary>root の下の名前"),
                 self._fn("static AutomationElement AgyPressable(", "/// <summary>同じ名前の候補"),
                 self._fn("static bool AgyPermPress(", "/// <summary>agy-perm"),
                 self._fn("static bool AgyPermCheck(", "/// <summary>list の中のどの要素も"),
                 self._fn("static AutomationElement AgyDocOnce(", "static AutomationElement AgyPromptBox(")]
        for part in parts:
            for bad in ("AgyClickCenter", "ClickElement", "SendInput", "Send(", "Combo(", "Key(", "SetCursorPos", "Mouse(", "BringFrontAgy", "SetForegroundWindow", "ShowWindow"):
                self.assertNotIn(bad, part, bad)
        for bad in ("AgyClickCenter", "ClickElement", "SendInput", "Send", "Combo", "Key", "SetCursorPos", "Mouse", "BringFrontAgy", "SetForegroundWindow"):
            self.assertIsNone(re.search(r"\b%s\(" % bad, ask), "問いの道にも座標・キー・前に出す道が無い: " + bad)
        self.assertEqual(sorted(re.findall(r"ShowWindow\((.+?)\);", ask)), ["h, 4", "small, 7"], "窓は前に出さずに開いて、しまい直すだけ")
        self.assertIn("AgySwitchSession(w, ref doc, sid, title, true, bysid)", parts[1], "切り替えは UIA だけ")
        sw = self._fn("static bool AgySwitchSession(", "// slash＝")
        self.assertLess(sw.index("if (uiaOnly) return false;"), sw.index("BringFrontAgy(w);"), "押せる部品が無ければ前に出す道へ落ちない")
        self.assertIn("bool uiaOnly = false", sw[:200])

    def test_switched_conversation_is_not_pressed(self):
        w = self._fn("static string AgyPermWindow(", "/// <summary>root の下の名前")
        self.assertLess(w.index("AgySwitchSession(w, ref doc, sid, title, true, bysid)"), w.index('return "switched"'))
        self.assertIn('return "nosession"; // dry', w.replace('return "nosession";   // dry', 'return "nosession"; // dry'))

    def test_card_container_needs_a_single_allow_title(self):
        self.assertIn("AgyPermAllowCount(allowNames) != 1", self.body)
        self.assertLess(self.body.index("AgyPermAllowCount(allowNames) != 1"), self.body.index("AgyResolve(yes ? ys : ns"))

    def test_options_read_back_before_submit(self):
        self.assertLess(self.body.index("AgyPermCheck(cardRoot, yes ? 1 : 4, after)"), self.body.index("AgyPermPress(sub, skind)"))
        i = self.src.index("public static bool AgyPermVerdict(")
        self.assertIn("states[i] != 1", self.src[i:i + 600])

    def test_ellipsis_prefix_is_16(self):
        self.assertIn("head.Length >= 16", self.src)

    def test_only_the_two_exact_options(self):
        i = self.src.index("public static bool AgyPermOption(")
        fn = self.src[i:self.src.index("public static bool AgyPermSubmit", i)]
        self.assertIn('"Yes, allow this time"', fn)
        self.assertIn('"No (tell the agent what to do instead)"', fn)
        self.assertNotIn("always", fn)
        self.assertNotIn("Contains(", fn)
        self.assertNotIn("StartsWith(", fn)

    def test_unverified_selection_does_not_submit(self):
        self.assertLess(self.body.index('return "unverified"'), self.body.index("AgyPermPress(sub, skind)"))


class AskTest(unittest.TestCase):
    """Antigravity のアプリの選ぶ形の問い（ask_question）→ 問いのカード → カードの担当（agy-ask）。"""
    QS = [{"question": "色は？", "options": ["赤 (Recommended)", "青"], "is_multi_select": False},
          {"question": "果物は？", "options": ["りんご", "みかん", "ぶどう"], "is_multi_select": True}]

    def ask(self, states=(1, 2, 9), qs=None, base=None):
        return step(list(states), int(time.time()) - 60 if base is None else base, ask="", tool="ask_question", args={"questions": self.QS if qs is None else qs})

    def test_waiting_question_is_read(self):
        p = pr.agy_ask_step(self.ask())
        self.assertEqual(p["ask"], [{"question": "色は？", "options": ["赤 (Recommended)", "青"], "multi": False},
                                    {"question": "果物は？", "options": ["りんご", "みかん", "ぶどう"], "multi": True}])
        self.assertIsNone(pr.agy_perm_step(self.ask()), "許可の札にはしない")
        self.assertIsNone(pr.agy_ask_step(self.ask((1, 2, 9, 2, 3))), "答えた後")
        self.assertIsNone(pr.agy_ask_step(step([1, 2, 9], 1000)), "ほかの道具")
        self.assertIsNone(pr.agy_ask_step(self.ask(qs=[{"question": "自由に", "options": []}])), "選び肢の無い問い")
        for bad in (b"", b"\xff\xff\xff", self.ask(qs="壊れた"), self.ask(qs=[1])):
            self.assertIsNone(pr.agy_ask_step(bad))

    def test_spec(self):
        import base64
        d = lambda x: base64.b64decode(x).decode()   # noqa: E731
        qs = pr.agy_ask_step(self.ask())["ask"]
        rows = [r.split("\t") for r in pr.agy_ask_spec(qs, [(1, "青"), (None, "ぶどう、りんご")]).split("\n")]
        self.assertEqual([(r[0], r[1]) for r in rows], [("2", "-"), ("1,3", "-")], "複数選ぶ問いの「A、B」は番号に")
        self.assertEqual([d(x) for x in rows[1][2].split(",")], ["りんご", "みかん", "ぶどう"])
        rows = [r.split("\t") for r in pr.agy_ask_spec(qs, [(None, "赤と青の間"), (None, "りんご、なし")]).split("\n")]
        self.assertEqual([(r[0], d(r[1])) for r in rows], [("-", "赤と青の間"), ("-", "りんご、なし")], "肢に無い言葉は自由記述")
        q = [{"question": "q", "options": ["A, B", "A", "C、D"], "multi": True}]
        self.assertEqual(pr.agy_ask_spec(q, [(None, "C、D, A, B")]).split("\t")[0], "1,3", "肢の言葉に読点が入っていても番号に")

    def test_ask_is_preferred_and_not_pressed_when_unreadable(self):
        with tempfile.TemporaryDirectory() as d:
            db = os.path.join(d, "c.db")
            make_db(db, [(1, 132, 0, step([1, 2, 9], 100)), (2, 132, 0, self.ask()), (3, 132, 0, step([1, 2, 9], 200))])
            self.assertEqual(pr.agy_perm_try(db)[1]["idx"], 2, "古い許可待ちの残りより問い")
        srv, card, calls = self.server("ok")
        card["file"] = os.path.join(tempfile.gettempdir(), "no-such-dir", "x.db")
        self.assertEqual(srv._agy_ask_press(card["lid"], card, [(0, "a"), (0, "b")]), "unreadable")
        self.assertEqual(calls, [], "今の問いを確かめられなければ押さない")

    def server(self, got):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        db = os.path.join(d.name, SID + ".db")
        make_db(db, [(3, 132, 0, self.ask())])
        p = dict(pr.agy_perm_try(db)[1])
        p["rid"] = pr.agy_perm_rid(SID, p)
        card = {"lid": "local_" + SID, "title": "Antigravity・題", "src": "gemini", "file": db, "agyask": p}
        srv = pr.Server.__new__(pr.Server)
        srv.cards = type("C", (), {"live": lambda s: [card] if card else [], "find": lambda s, lid: card})()
        srv.conv_say, srv.natives, srv.pad = True, None, None
        srv.cliasks = pr.CliAsks()
        srv.agy_asks, srv.agy_ask_at, srv.agy_ask_lock, srv.agy_perm_lock = {}, -1e9, threading.Lock(), threading.Lock()
        calls = []

        def asker(sid, title, spec, **k):
            calls.append((sid, title, spec))
            if got == "ok":
                make_db(db, [(3, 132, 0, self.ask((1, 2, 9, 2, 3)))])
            return got, ["acting"]
        srv.agy_asker = asker
        return srv, card, calls

    def sync(self, srv):
        srv.agy_ask_at = -1e9
        srv._agy_ask_sync()
        return srv.cliasks.cards()

    def test_card_answer_and_close(self):
        srv, card, calls = self.server("ok")
        c = self.sync(srv)
        self.assertEqual((len(c), c[0]["title"], c[0]["question"], c[0]["options"]), (1, "Antigravity の質問", "色は？", ["赤 (Recommended)", "青"]))
        self.assertEqual(len(self.sync(srv)), 1, "同じ問いは 1 枚")
        self.assertEqual(srv.cliasks.answer(c[0]["id"], 0, "赤 (Recommended)"), "ok")
        c = self.sync(srv)
        self.assertEqual(srv.cliasks.answer(c[0]["id"], None, "みかん"), "ok")
        for _ in range(100):
            if calls and all(a["st"] == "done" for a in srv.agy_asks.values()):
                break
            time.sleep(0.05)
        self.assertEqual((calls[0][:2], calls[0][2].split("\n")[1].split("\t")[0]), ((SID, "題"), "2"))
        self.assertEqual(self.sync(srv), [], "答えた問いは出し直さない")

    def test_failed_press_shows_the_card_again_with_a_reason(self):
        srv, card, calls = self.server("notfound")
        for want in ("Antigravity の質問", "Antigravity の質問（アプリの画面に問いが見つかりません・もう一度）"):
            c = self.sync(srv)
            self.assertEqual([x["title"] for x in c], [want])
            srv.cliasks.answer(c[0]["id"], 1, "青")
            srv.cliasks.answer(self.sync(srv)[0]["id"], 0, "りんご")
            for _ in range(100):
                if all(a["st"] == "done" for a in srv.agy_asks.values()):
                    break
                time.sleep(0.05)

    def test_answered_in_the_app_drops_the_card(self):
        srv, card, _ = self.server("ok")
        self.assertEqual(len(self.sync(srv)), 1)
        card.pop("agyask")
        self.assertEqual(self.sync(srv), [])
        self.assertEqual(srv.agy_asks, {})

    def test_a_waiting_question_card_does_not_get_old(self):
        """カードは 3 時間で消える決まり（端末も同じ）＝待っている問いは 12 時間でも残る。"""
        t = [1_000_000]
        a = pr.CliAsks(clock=lambda: t[0])
        a.add("local_" + SID, "Claude の質問", [{"question": "q", "options": ["a"]}], lambda x: "ok")
        first = a.cards()
        t[0] += 3600 * 1000
        self.assertEqual(a.cards(), first, "変わらない間は送り直さない")
        for h in range(2, 13):
            t[0] = 1_000_000 + h * 3600 * 1000
            self.assertEqual(len(pr.replies_live(a.cards(), t[0])), 1, h)


if __name__ == "__main__":
    unittest.main()
