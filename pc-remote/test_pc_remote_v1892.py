# -*- coding: utf-8 -*-
"""以前の試験（Wa-Ai サーバー）:
① 作業中の裏の会話にも送る（caps cliqb）＝blocked でも許可・問いの答え待ちでない考え中の会話は、画面の入力欄を確かめてから打つ・名前つきの入力欄の印
② 会話の途中で権限を替える（caps cmperm・cmp の行・cmperm の命令）＝サーバーが起こした会話は覚えた権限を替えて次の文から・裏の会話は attach して Shift+Tab
③ Claude のコンテキストのバー＝使った量が 20 万を越える時の 100 万のウィンドウは確かさ x
本物の claude・端末は使わない（偽の attach・偽の claude agents --json）。
手元で（pc-remote の中で）: python -m unittest test_pc_remote_v1892"""
import json
import os
import tempfile
import threading
import time
import types
import unittest
from unittest import mock

import pc_remote as pr
import test_pc_remote as T
import test_pc_remote_clisay as S
import test_pc_remote_cm as CM
import test_pc_remote_cliask as AK
import test_pc_remote_v189 as V
from test_pc_remote import setUpModule, tearDownModule   # noqa: F401 — 昇格していない前提で回す

S1, S3 = S.S1, S.S3
FAST = S.FAST
NAMED_BOX = "─" * 40 + " 裏の会話 ─❯ \r\n" + "─" * 40 + "\r\n"      # 2.1.353 の実機の形（名前が上の罫線に入り、❯ が同じ行に来る）
PLAIN_BOX = "─" * 40 + "\r\n❯ \r\n" + "─" * 40 + "\r\n"            # 名前の無い入力欄
FOOT = {"ask": "⏸ manual mode on · ← for agents", "accept": "⏵⏵ accept edits on (shift+tab to cycle) · ← for agents",
        "plan": "⏸ plan mode on (shift+tab to cycle) · ← for agents", "auto": "⏵⏵ auto mode on (shift+tab to cycle) · ← for agents",
        "bypass": "⏵⏵ bypass permissions on (shift+tab to cycle) · ← for agents"}
CHOICE = "─" * 40 + "\r\n  どちらの色が好みですか？\r\n  ❯ 1. 赤 (red)\r\n    2. 青 (blue)\r\n  ↑/↓ to navigate · enter to select · esc to cancel\r\n"


class ModeAttach(S.FakeAttach):
    """偽の claude attach（権限の型の印つき）: 入力欄の印と下の印を出し、Shift+Tab（CLI_MODE_KEY）で輪を 1 つ進めて下の印を出し直す。"""

    def __init__(self, mode="ask", ring=("ask", "accept", "plan", "auto"), box=NAMED_BOX, foot=True, answers=True, **kw):
        super().__init__(silent=True, **kw)
        self.mode, self.ring, self.answers = mode, ring, answers
        self.q.put((box + (FOOT[mode] + "\r\n" if foot else "")).encode("utf-8"))

    def write(self, data):
        super().write(data)
        if data == pr.CLI_MODE_KEY and self.answers:
            self.mode = self.ring[(self.ring.index(self.mode) + 1) % len(self.ring)] if self.mode in self.ring else self.ring[0]
            self.q.put(("\x1b[2K" + FOOT[self.mode] + "\r\n").encode("utf-8"))


class StuckAttach(ModeAttach):
    """Shift+Tab を押すたびに bypass へ入り、そこから抜けない偽の attach（回し過ぎの上限の試験）。"""

    def write(self, data):
        S.FakeAttach.write(self, data)
        if data == pr.CLI_MODE_KEY:
            self.mode = "bypass"
            self.q.put(("\x1b[2K" + FOOT["bypass"] + "\r\n").encode("utf-8"))


class FlickerAttach(ModeAttach):
    """Shift+Tab の後、まず前の型の印を描き直し、少し後に新しい型の印を出す偽の attach（描き直しの途中の印を読み違えない試験）。"""

    def write(self, data):
        S.FakeAttach.write(self, data)
        if data == pr.CLI_MODE_KEY:
            old = self.mode
            self.mode = self.ring[(self.ring.index(self.mode) + 1) % len(self.ring)]
            new = self.mode
            self.q.put(("\x1b[2K" + FOOT[old] + "\r\n").encode("utf-8"))
            threading.Timer(0.1, lambda: self.q.put(("\x1b[2K" + FOOT[new] + "\r\n").encode("utf-8"))).start()


class PromptMarkTest(unittest.TestCase):
    def test_named_box_is_found(self):
        self.assertTrue(pr.CLI_SAY_PROMPT_RE.search(NAMED_BOX), "名前つきの入力欄（上の罫線の中に名前・❯ が同じ行）")
        self.assertTrue(pr.CLI_SAY_PROMPT_RE.search(PLAIN_BOX), "名前の無い入力欄は今まで通り")
        self.assertTrue(pr.CLI_SAY_PROMPT_RE.search("─" * 40 + " 名前 ─❯ 書きかけの文\r\n" + "─" * 40), "字が入っていても入力欄")
        self.assertIsNone(pr.CLI_SAY_PROMPT_RE.search(CHOICE), "選び肢の画面は入力欄でない")
        self.assertIsNone(pr.CLI_SAY_PROMPT_RE.search("─" * 40 + " 名前 ─\r\n  ❯ 1. 赤\r\n"), "罫線と ❯ が離れている物は入力欄でない")

    def test_boxed(self):
        box = lambda s: pr.CliSay._boxed({"tail": s.encode("utf-8")})   # noqa: E731
        self.assertTrue(box(NAMED_BOX + FOOT["ask"]))
        self.assertFalse(box(""), "入力欄が見えない")
        self.assertFalse(box(CHOICE), "選び肢の画面（入力欄が無い）")
        self.assertFalse(box(NAMED_BOX + CHOICE), "入力欄の後ろに選び肢が出た＝問いの画面に変わった")
        self.assertTrue(box(CHOICE + NAMED_BOX), "選び肢の後ろに入力欄が描き直された（問いが終わった）")
        self.assertFalse(box(NAMED_BOX + "esc to cancel"))

    def test_named_box_makes_the_screen_ready_without_waiting_for_quiet(self):
        """画面が止まらない（考え中）名前つきの会話でも、入力欄の印で打ってよい（保険の静まり待ちを使わない）。"""
        cs = pr.CliSay(opener=lambda *a: None, which=lambda k: "x", **dict(FAST, min_s=30.0, quiet_s=30.0, show_s=30.0))
        st = {"n": 1, "end": False, "at": time.monotonic(), "tail": NAMED_BOX.encode("utf-8"), "prompt_at": time.monotonic() - 1}
        self.assertTrue(cs._ready(st, time.monotonic()))


class PlainScreenTest(unittest.TestCase):
    """カーソルを動かす印（CUP）・CR・LF は消さずに改行にして照らす（色の印を消すと別の行がつながる）。"""

    def test_cursor_moves_keep_the_lines_apart(self):
        plain = pr.cli_say_plain
        self.assertEqual(plain("a\x1b[31mb\x1b[0m"), "ab", "色の印は消す")
        self.assertEqual(plain("a\x1b[5;1Hb"), "a\nb", "CUP は改行")
        self.assertEqual(plain("a\r\nb\rc"), "a\nb\nc", "CR・CRLF も改行")
        self.assertEqual(plain(b"x\x1b[2Ky"), "xy")
        # 名前つきの入力欄の上の罫線と、画面の別の場所の字が CUP でつながらない
        screen = "─" * 40 + "\x1b[3;1H" + "x" * 90 + "─❯ \x1b[4;1H" + "─" * 40
        self.assertIsNone(pr.CLI_SAY_PROMPT_RE.search(plain(screen)), "別の行の長い字をはさんで入力欄に見えない")
        ok = "─" * 40 + " 名前 ─❯\xa0\x1b[4;1H" + "─" * 40
        self.assertTrue(pr.CLI_SAY_PROMPT_RE.search(plain(ok)), "CUP で区切られた本物の入力欄")
        self.assertIsNone(pr.CLI_SAY_PROMPT_RE.search("─" * 40 + " " + "あ" * 120 + " ─❯ \n" + "─" * 40), "名前の長さは 80 字まで")

    def test_boxed_looks_from_the_start_of_the_box(self):
        box = lambda s: pr.CliSay._boxed({"tail": s.encode("utf-8")})   # noqa: E731
        sandwiched = "─" * 40 + "\r\n❯ 1. 赤\r\n" + "─" * 40 + "\r\n"   # 罫線にはさまれた選び肢の画面（入力欄の印に見えてしまう形）
        self.assertTrue(pr.CLI_SAY_PROMPT_RE.search(sandwiched))
        self.assertFalse(box(sandwiched), "印の中の選び肢の字で偽")
        self.assertTrue(box(NAMED_BOX))
        self.assertTrue(box("─" * 40 + "\x1b[2;1H" + "x\x1b[3;1H❯\xa0" + "\x1b[4;1H" + "─" * 40) is False, "CUP でつないだ偽の入力欄は読まない")


class StateTest(unittest.TestCase):
    """cli_say_state の qb（考え中でも送る）の様子の表。"""

    def info(self, state, status=None, **kw):
        d = {"kind": "background", "state": state, "status": status, "busy": status == "busy" or state == "working", "blocked": state == "blocked"}
        d.update(kw)
        return d

    def test_table(self):
        st = lambda i, w=None, qb=False: pr.cli_say_state(True, i, w, qb=qb)   # noqa: E731
        # 今まで通り: 考え中（working）は qb に関わらず通す・blocked で番が終わっていれば通す
        for qb in (False, True):
            self.assertIsNone(st(self.info("working", "busy"), qb=qb))
            self.assertIsNone(st(self.info("blocked", None), False, qb=qb))
        # qb: blocked で記録が番の途中（True）・status が waiting でない＝通す（画面で入力欄を確かめる）。qb でなければ今まで通り noadd
        for status in ("busy", "idle"):
            self.assertEqual(st(self.info("blocked", status), True), "noadd", "qb が偽＝今まで通り")
            self.assertIsNone(st(self.info("blocked", status), True, qb=True), "qb・status %s" % status)
            self.assertTrue(pr.cli_say_box(self.info("blocked", status), True))
        # status が無い（None）blocked は様子が分からない＝qb でも今まで通り noadd
        self.assertEqual(st(self.info("blocked", None), True, qb=True), "noadd")
        self.assertFalse(pr.cli_say_box(self.info("blocked", None), True))
        # 本物の許可・問いの答え待ち（status waiting）・知らない様子は qb でも断る
        self.assertEqual(st(self.info("blocked", "waiting"), True, qb=True), "noadd")
        self.assertEqual(st(self.info("blocked", "weird"), True, qb=True), "noadd")
        self.assertEqual(st(self.info("paused", "idle"), None, qb=True), "unknown")
        self.assertEqual(st(self.info("working", "waiting"), None, qb=True), "running")
        self.assertEqual(st(None, qb=True), "gone")
        self.assertFalse(pr.cli_say_box(self.info("blocked", "busy"), False), "番が終わっている（False）なら元から通る＝画面の確かめは要らない")
        self.assertFalse(pr.cli_say_box(self.info("working", "busy"), True))


class CliqbServerTest(S.CliSayServerTest):
    """caps cliqb・blocked で番の途中の裏の会話（偽の attach）。受け継いだ試験は回さない（load_tests）。"""

    def attach(self, screen, log=None):
        def opener(sid, cols, rows):
            f = S.FakeAttach(screen=screen.encode("utf-8"), path=self.p1)
            self.fakes.append(f)
            return f
        self.srv.clisay.opener = opener

    def texts(self):
        return [w for f in self.fakes for w in f.writes if w not in (b"\r", b"\x1a")]

    def test_caps(self):
        self.assertIn(" cliqb", self.srv.caps())
        self.assertNotIn(" cliqb", self.srv.caps(route="ble"))
        self.srv.cliall.qb = False
        self.assertNotIn(" cliqb", self.srv.caps(), "config の cli_qb が偽＝言わない")
        self.assertIn(" clisay", self.srv.caps())
        self.srv.cliall.qb = True
        del self.srv.clisay_ok
        self.assertNotIn(" cliqb", self.srv.caps(), "送る係に使えない接続（TLS でない）は言わない")

    def test_thinking_idle_working_words(self):
        """考え中（working・busy）も待機（done）も訳は ok（古いスマホ・PC 版は考え中の裏の会話への later を失敗と読む＝後で読まれる事は端末が自分で言う）。"""
        self.attach(NAMED_BOX)
        c = T.Client(self.srv.port)
        self.assertEqual(self.csay(c, "続けて"), "ok")
        self.assertTrue(S.settle(self.srv.clisay))
        self.set_state(state="working", status="busy")
        self.assertEqual(self.csay(c, "もう一つ"), "ok")
        self.assertTrue(S.settle(self.srv.clisay))
        self.assertEqual(self.texts(), ["続けて".encode("utf-8"), "もう一つ".encode("utf-8")])
        c.close()

    def test_blocked_in_the_middle_sends_when_the_box_is_visible(self):
        self.attach(NAMED_BOX)
        self.ask_tool()
        self.set_state(state="blocked", status="busy")
        c = T.Client(self.srv.port)
        self.assertEqual(self.csay(c, "続けて"), "ok", "blocked でも記録が番の途中・status が waiting でない＝考え中＝入力欄が見えれば送る")
        self.assertTrue(S.settle(self.srv.clisay))
        self.assertEqual(self.texts(), ["続けて".encode("utf-8")])
        self.assertIn(b"\r", self.fakes[0].writes)
        c.close()

    def test_blocked_in_the_middle_does_not_send_without_a_box_or_with_a_dialog(self):
        self.ask_tool()
        self.set_state(state="blocked", status="busy")
        c = T.Client(self.srv.port)
        for screen, why in (("> ", "入力欄の印が無い"), (CHOICE, "選び肢の画面"), (NAMED_BOX + CHOICE, "入力欄の後ろに選び肢が出た"),
                            ("Do you want to proceed?\r\n ❯ 1. Yes\r\n", "許可の画面")):
            self.fakes.clear()
            self.attach(screen)
            self.assertEqual(self.csay(c, "続けて"), "noadd", why)
            self.assertTrue(S.settle(self.srv.clisay))
            self.assertEqual(self.texts(), [], "%s＝何も打たない" % why)
            self.assertNotIn(b"\r", self.fakes[0].writes)
        c.close()

    def test_status_waiting_is_never_sent_and_never_opened(self):
        self.ask_tool()
        self.set_state(state="blocked", status="waiting")
        self.attach(NAMED_BOX)
        c = T.Client(self.srv.port)
        self.assertEqual(self.csay(c, "続けて"), "noadd")
        self.assertEqual(self.fakes, [], "本物の許可待ち（status waiting）は attach も開かない")
        c.close()

    def test_qb_off_is_the_old_behaviour(self):
        self.srv.cliall.qb = False
        self.attach(NAMED_BOX)
        self.ask_tool()
        self.set_state(state="blocked", status="busy")
        c = T.Client(self.srv.port)
        self.assertEqual(self.csay(c, "続けて"), "noadd")
        self.assertEqual(self.fakes, [], "今まで通り attach も開かない")
        c.close()

    def test_b_mark_follows_qb(self):
        """印 b（一覧）も同じ判定: qb なら blocked で番の途中の会話にも付く・status waiting には付かない・qb が偽なら付かない。"""
        self.srv.cliall.run_every = 0
        self.ask_tool()
        self.set_state(state="blocked", status="busy")
        c = T.Client(self.srv.port)
        self.assertTrue(c.send("sessions 11").startswith("ok "))
        self.assertTrue(c.send("clisay 1").startswith("ok "))
        has_b = lambda x: x.startswith("sessions ") and self.lid in x and "b" in self.item(x, self.lid)[3]   # noqa: E731
        self.until(c, has_b)
        self.set_state(state="blocked")
        self.state[0].pop("status", None)   # status が無い blocked は様子が分からない＝付けない
        self.agents_out = json.dumps(self.state).encode()
        self.until(c, lambda x: x.startswith("sessions ") and self.lid in x and "b" not in self.item(x, self.lid)[3])
        self.set_state(state="blocked", status="busy")
        self.until(c, has_b)
        self.set_state(state="blocked", status="waiting")
        self.until(c, lambda x: x.startswith("sessions ") and self.lid in x and "b" not in self.item(x, self.lid)[3])
        c.close()


class ModeScreenTest(unittest.TestCase):
    def test_screen_mode(self):
        for k, v in FOOT.items():
            self.assertEqual(pr.cli_screen_mode("x " + v), k)
        self.assertEqual(pr.cli_screen_mode(FOOT["ask"] + "\r\n" + FOOT["plan"]), "plan", "最後の印")
        self.assertEqual(pr.cli_screen_mode("⏵⏵ bypass permissions on (shift+tab to cycle)"), "bypass", "最後の査読: bypass は知っている型（輪の途中に出ても止まらず抜けるまで押す）")
        self.assertEqual(pr.cli_mode_path("bypass", "ask"), [], "始めの型が bypass（輪の外）なら道が無い＝替えない")
        self.assertIsNone(pr.cli_screen_mode("⏵⏵ something else on (shift+tab to cycle)"), "ほかの知らない型は読めない扱い")
        self.assertIsNone(pr.cli_screen_mode(""))
        self.assertIsNone(pr.cli_screen_mode(None))

    def test_path(self):
        self.assertEqual(pr.cli_mode_path("ask", "plan"), ["accept", "plan"])
        self.assertEqual(pr.cli_mode_path("plan", "ask"), ["auto", "ask"])
        self.assertEqual(pr.cli_mode_path("auto", "auto"), [])
        self.assertEqual(pr.cli_mode_path("ask", "bogus"), [])
        self.assertEqual(pr.cli_mode_path("bogus", "ask"), [])

    def test_last_perm(self):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        p = os.path.join(d.name, "a.jsonl")

        def put(*objs):
            with open(p, "w", encoding="utf-8") as f:
                f.write("".join(json.dumps(o) + "\n" for o in objs))
        self.assertIsNone(pr.cli_last_perm(os.path.join(d.name, "none.jsonl")))
        put({"type": "assistant"})
        self.assertIsNone(pr.cli_last_perm(p), "行が無い")
        put({"type": "permission-mode", "permissionMode": "default"}, {"type": "permission-mode", "permissionMode": "plan"})
        self.assertEqual(pr.cli_last_perm(p), "plan", "最後の行")
        put({"type": "permission-mode", "permissionMode": "default"}, {"type": "user", "permissionMode": "auto", "message": {"role": "user", "content": "x"}})
        self.assertEqual(pr.cli_last_perm(p), "auto", "利用者の発言の行の permissionMode（Shift+Tab で替えた後の発言）も見る")
        put({"type": "user", "permissionMode": "acceptEdits"})
        self.assertEqual(pr.cli_last_perm(p), "-", "acceptEdits 等は光らせない")
        put({"type": "assistant", "permissionMode": "plan"}, {"type": "permission-mode", "permissionMode": "default"})
        self.assertEqual(pr.cli_last_perm(p), "ask")
        put({"type": "permission-mode", "permissionMode": ["x"]})
        self.assertIsNone(pr.cli_last_perm(p), "形の違う値は見ない")

    def test_check_args(self):
        lid = "local_" + S1
        self.assertEqual(pr.check_args("cmperm", [lid, "plan"]), (lid, "plan"))
        for bad in ([lid, "accept"], [lid, "ASK"], [lid], [lid, "ask", "x"], ["x", "ask"], [lid, "-"]):
            with self.assertRaises(pr.Bad):
                pr.check_args("cmperm", bad)


class CycleTest(unittest.TestCase):
    """CliSay.cycle: Shift+Tab を 1 回ずつ押し、画面の下の印で目当てになったのを確かめる（偽の attach）。"""

    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        self.opened = []
        old = pr.CLI_MODE_WAIT_S, pr.CLI_MODE_SETTLE_S
        pr.CLI_MODE_WAIT_S, pr.CLI_MODE_SETTLE_S = 0.3, 0.03
        self.addCleanup(lambda: (setattr(pr, "CLI_MODE_WAIT_S", old[0]), setattr(pr, "CLI_MODE_SETTLE_S", old[1])))

    def run_cycle(self, fake, target, gate=None, avoid=(), err=None, info=None):
        def opener(sid, cols, rows):
            self.opened.append(sid)
            if err is not None:
                raise err
            return fake
        cs = pr.CliSay(opener=opener, which=lambda k: "C:/x/claude.exe", **FAST)
        self.assertTrue(cs.take(S1))
        word = cs.cycle(S1, target, gate=gate, avoid=avoid, info=info)
        self.assertFalse(cs.busy(S1), "終わりに印を戻す")
        return word

    def presses(self, fake):
        return fake.writes.count(pr.CLI_MODE_KEY)

    def test_each_target(self):
        for start, target, n in (("ask", "plan", 2), ("ask", "auto", 3), ("plan", "ask", 2), ("auto", "ask", 1), ("auto", "plan", 3), ("plan", "auto", 1)):
            with self.subTest("%s→%s" % (start, target)):
                fake = ModeAttach(mode=start)
                self.assertEqual(self.run_cycle(fake, target), "ok")
                self.assertEqual((fake.mode, self.presses(fake)), (target, n), "押す回数は輪の上の距離だけ（回し過ぎない）")
                self.assertEqual(fake.writes[-1], b"\x1a", "終わりは Ctrl+Z で抜ける")
                self.assertTrue(fake.killed and fake.closed)
                self.assertNotIn(b"\r", fake.writes, "Enter は送らない")

    def test_already_there(self):
        fake = ModeAttach(mode="plan")
        self.assertEqual(self.run_cycle(fake, "plan"), "ok")
        self.assertEqual(self.presses(fake), 0)

    def test_ring_without_auto(self):
        """auto の無い設定（輪が 3 つ）で auto を頼む＝一周して元に戻り badopt（元の型のまま）。"""
        fake = ModeAttach(mode="ask", ring=("ask", "accept", "plan"))
        self.assertEqual(self.run_cycle(fake, "auto"), "badopt")
        self.assertEqual((fake.mode, self.presses(fake)), ("ask", 3), "一周して元の型に戻っている・回し過ぎない")
        fake = ModeAttach(mode="ask", ring=("ask", "accept", "plan"))
        self.assertEqual(self.run_cycle(fake, "plan"), "ok", "輪が 3 つでも画面の印を読んで進む")
        self.assertEqual(self.presses(fake), 2)

    def test_unreadable_and_unknown_mode_are_not_pressed(self):
        fake = ModeAttach(mode="ask", foot=False)
        self.assertEqual(self.run_cycle(fake, "plan"), "ro", "下の印が読めない＝押さない")
        self.assertEqual(self.presses(fake), 0)
        fake = ModeAttach(mode="ask", foot=False)
        fake.q.put("⏵⏵ bypass permissions on (shift+tab to cycle)\r\n".encode("utf-8"))
        self.assertEqual(self.run_cycle(fake, "plan"), "ro", "知らない型（bypass 等）は替えない")
        self.assertEqual(self.presses(fake), 0)

    def test_lost_footer_after_a_press_stops(self):
        fake = ModeAttach(mode="ask", answers=False)
        self.assertEqual(self.run_cycle(fake, "plan"), "error", "押したが印が変わらない・読めない＝これ以上押さない")
        self.assertEqual(self.presses(fake), 1)

    def test_dialogs_and_gate_stop_before_any_press(self):
        for screen, why in (("Do you want to proceed?\r\n ❯ 1. Yes\r\n" + FOOT["ask"], "許可の画面"), (CHOICE + FOOT["ask"], "選び肢の画面（入力欄が無い）"),
                            (NAMED_BOX + CHOICE + FOOT["ask"], "入力欄の後ろに選び肢"), ("> " + FOOT["ask"], "入力欄の印が無い")):
            with self.subTest(why):
                fake = ModeAttach(mode="ask", box="")
                fake.q.put(screen.encode("utf-8"))
                self.assertEqual(self.run_cycle(fake, "plan"), "noadd")
                self.assertEqual(self.presses(fake), 0)
        fake = ModeAttach(mode="ask")
        self.assertEqual(self.run_cycle(fake, "plan", gate=lambda: "running"), "running", "gate の語（考え中等）はそのまま")
        self.assertEqual(self.presses(fake), 0)

    def test_gate_is_checked_before_every_press(self):
        calls = []
        fake = ModeAttach(mode="ask")

        def gate():
            calls.append(1)
            return "noadd" if len(calls) >= 3 else None
        self.assertEqual(self.run_cycle(fake, "auto", gate=gate), "noadd", "押している途中で許可の画面になった＝押すのをやめる")
        self.assertEqual(self.presses(fake), 1)

    def test_avoid_is_checked_before_pressing(self):
        """昇格中で auto を入れられない時、目当てまでの道が auto を通るなら 1 回も押さない。"""
        for start, target, word in (("plan", "ask", "deelev"), ("accept", "ask", "deelev"), ("ask", "plan", "ok"), ("ask", "accept", "ok")):
            with self.subTest("%s→%s" % (start, target)):
                fake = ModeAttach(mode=start)
                self.assertEqual(self.run_cycle(fake, target, avoid=("auto",)), word)
                if word == "deelev":
                    self.assertEqual(self.presses(fake), 0)

    def test_bypass_in_the_ring_is_passed_through_but_never_stopped_on(self):
        """輪に bypass が入る設定。bypass の上では止まらず目当てまで押す・目当てが手前なら bypass へ入らない。"""
        ring = ("ask", "accept", "plan", "bypass", "auto")
        fake = ModeAttach(mode="ask", ring=ring)
        info = {}
        self.assertEqual(self.run_cycle(fake, "auto", info=info), "ok")
        self.assertEqual((fake.mode, self.presses(fake), info), ("auto", 4, {"steps": 4, "mode": "auto"}), "accept・plan・bypass・auto＝bypass の上では止まらず抜けるまで押した")
        fake = ModeAttach(mode="ask", ring=ring)
        self.assertEqual(self.run_cycle(fake, "plan"), "ok")
        self.assertEqual((fake.mode, self.presses(fake)), ("plan", 2), "目当てが手前＝bypass へは入らない")
        fake = ModeAttach(mode="plan", ring=ring)
        self.assertEqual(self.run_cycle(fake, "ask"), "ok", "plan → bypass → auto → ask")
        self.assertEqual(self.presses(fake), 3)

    def test_stuck_on_bypass_stops_at_the_limit_with_error(self):
        fake = StuckAttach(mode="ask")
        info = {}
        self.assertEqual(self.run_cycle(fake, "plan", info=info), "error", "bypass から抜けない＝上限で止めて error")
        self.assertEqual(self.presses(fake), pr.CLI_MODE_MAX)
        self.assertEqual((info["steps"], info["mode"]), (pr.CLI_MODE_MAX, "bypass"))

    def test_every_press_is_checked_against_the_planned_path(self):
        """押すたびに「出た型＝予定の道の押した回数番目」を照らし、違えば止める。"""
        info = {}
        fake = ModeAttach(mode="ask", ring=("ask", "auto", "accept", "plan"))   # auto が別の位置
        self.assertEqual(self.run_cycle(fake, "plan", info=info), "error", "1 回目に出たのは予定の accept でなく auto")
        self.assertEqual((fake.mode, self.presses(fake), info["mode"]), ("auto", 1, "auto"), "止めた＝これ以上押さない")
        fake = ModeAttach(mode="ask", ring=("ask", "plan", "accept", "auto"))
        self.assertEqual(self.run_cycle(fake, "auto"), "error", "accept のはずが plan")
        self.assertEqual(self.presses(fake), 1)
        # 昇格中（avoid に auto）: 予定の道に無い auto が出ても止まらず抜けるまで押す。抜けた先が予定の道の次の型なら続け（目当てで ok）・違えば error
        fake = ModeAttach(mode="ask", ring=("ask", "auto", "accept", "plan"))
        self.assertEqual(self.run_cycle(fake, "plan", avoid=("auto",)), "ok", "auto の上では止まらず accept（予定の道の次）→ plan（目当て）")
        self.assertEqual((fake.mode, self.presses(fake)), ("plan", 3))
        fake = ModeAttach(mode="ask", ring=("ask", "auto", "accept", "plan"))
        self.assertEqual(self.run_cycle(fake, "accept", avoid=("auto",)), "ok", "auto を抜けた先が目当て")
        self.assertEqual((fake.mode, self.presses(fake)), ("accept", 2))
        fake = ModeAttach(mode="ask", ring=("ask", "auto", "plan", "accept"))
        self.assertEqual(self.run_cycle(fake, "plan", avoid=("auto",)), "ok", "auto の次がたまたま目当て")
        self.assertEqual(self.presses(fake), 2)
        fake = ModeAttach(mode="ask", ring=("ask", "auto", "bypass", "accept", "plan"))
        self.assertEqual(self.run_cycle(fake, "accept", avoid=("auto",)), "ok", "auto・bypass と続けて抜ける")
        self.assertEqual(self.presses(fake), 3)
        fake = ModeAttach(mode="ask", ring=("ask", "bypass", "plan", "accept"))   # bypass の次が予定の道の次（accept）でも目当て（plan）でもない
        self.assertEqual(self.run_cycle(fake, "accept"), "error", "bypass を抜けた先が予定の道の次でも目当てでもない")
        self.assertEqual((fake.mode, self.presses(fake)), ("plan", 2))

    def test_last_mark_is_read_again_after_the_screen_settles(self):
        """押した後の画面が前の型の印を描き直してから新しい印を出しても、一周して戻った（badopt）と読み違えない。"""
        pr.CLI_MODE_SETTLE_S, pr.CLI_MODE_WAIT_S = 0.25, 0.6
        fake = FlickerAttach(mode="ask")
        self.assertEqual(self.run_cycle(fake, "accept"), "ok")
        self.assertEqual((fake.mode, self.presses(fake)), ("accept", 1))
        pr.CLI_MODE_SETTLE_S = 0.0   # 静まりを待たない＝最初の（描き直しの）印を読んで取り違える（試験が意味を持つ確かめ）
        fake = FlickerAttach(mode="ask")
        self.assertEqual(self.run_cycle(fake, "accept"), "badopt")

    def test_open_failures_and_gone(self):
        self.assertEqual(self.run_cycle(None, "plan", err=pr.TermSpawnError("deelev", "x")), "deelev")
        self.assertEqual(self.run_cycle(None, "plan", err=OSError()), "fail")
        fake = S.FakeAttach(end_at_start=True)
        self.assertEqual(self.run_cycle(fake, "plan"), "gone")

    def test_no_text_in_log(self):
        logged = []
        old = pr.log
        pr.log = lambda m: logged.append(m)
        try:
            self.run_cycle(ModeAttach(mode="ask"), "plan")
        finally:
            pr.log = old
        self.assertTrue(any("権限を替える" in m and "→ ok" in m and "plan" in m for m in logged), logged)
        self.assertFalse(any("manual mode" in m or "裏の会話" in m for m in logged), "画面の字は記録に書かない")


class CmpServerTest(S.CliSayServerTest):
    """cmp の行・cmperm の命令（裏の会話・サーバーが起こした CLI の会話・Claude のアプリの会話）。受け継いだ試験は回さない（load_tests）。"""

    def put_perm(self, mode):
        with open(self.p1, "a", encoding="utf-8") as f:
            f.write(json.dumps({"type": "permission-mode", "permissionMode": mode, "sessionId": S1}) + "\n")

    def use_modes(self, **kw):
        def opener(sid, cols, rows):
            f = ModeAttach(path=self.p1, **kw)
            self.fakes.append(f)
            return f
        self.srv.clisay.opener = opener

    def cmperm(self, c, lid, perm):
        c.conv = []
        self.assertTrue(c.send("cmperm %s %s" % (lid, perm)).startswith("ok "))
        return self.until(c, lambda x: x.startswith("cmsaid %s " % lid), sec=15).split(" ")[2]

    def setUp(self):
        super().setUp()
        old = pr.CLI_MODE_WAIT_S
        pr.CLI_MODE_WAIT_S = 0.3
        self.addCleanup(lambda: setattr(pr, "CLI_MODE_WAIT_S", old))

    def test_caps(self):
        self.assertIn(" cmperm", self.srv.caps())
        off = pr.Server(pr.Pad(T.FakeInj()), port=0, keys=lambda: {"x7pro": T.KEY}, idle=2.0, model=False,
                        cards=types.SimpleNamespace(live=lambda: [], find=lambda lid: None))
        self.addCleanup(off.close)
        self.assertNotIn(" cmperm", off.caps(), "モデルを替えない受け口（config の model: false）は言わない")

    def test_cmp_line_for_background_conversation(self):
        self.srv.cards.live()
        self.put_perm("plan")
        self.assertEqual(self.srv._cmp_line(self.lid), "cmp %s plan ask,auto,plan" % self.lid)
        self.put_perm("acceptEdits")
        self.assertEqual(self.srv._cmp_line(self.lid), "cmp %s - ask,auto,plan" % self.lid, "acceptEdits は光らせない（選べる物は同じ）")
        self.assertEqual(self.srv._cmp_line(self.lid, ble=True), "cmp %s - -" % self.lid, "BLE の道は替えられない")
        self.assertEqual(self.srv._cmp_line("local_" + S3), "cmp local_%s - -" % S3, "対話の会話（裏でない）は替えられない")
        app = "local_aaaaaaaa-0000-4000-8000-00000000000a"
        self.assertEqual(self.srv._cmp_line(app), "cmp %s - -" % app, "Claude のアプリの会話は替えられない")
        self.assertIsNone(self.srv._cmp_line("local_ffffffff-0000-4000-8000-00000000000f"), "札が無い会話は送らない")

    def test_cmp_line_when_elevated_cannot_lower(self):
        """昇格していて auto を許せない間は、選べる物から auto を外す（opts_perms_now と同じ正本）。"""
        self.srv.cards.live()
        seen = []
        old = pr.auto_blocked
        pr.auto_blocked = lambda fresh=False, bg=False: seen.append(bg) or True
        self.addCleanup(lambda: setattr(pr, "auto_blocked", old))
        self.put_perm("default")
        self.assertEqual(self.srv._cmp_line(self.lid), "cmp %s ask ask,plan" % self.lid)
        self.assertIn(True, seen, "裏の会話の道（bg）の決めで見る")

    def test_cmp_line_is_sent_to_watchers_and_follows_a_change(self):
        self.put_perm("default")
        self.use_modes(mode="ask")
        c = T.Client(self.srv.port)
        self.assertTrue(c.send("sessions 11").startswith("ok "))
        self.assertTrue(c.send("watch " + self.lid).startswith("ok "))
        self.until(c, lambda x: x == "cmp %s ask ask,auto,plan" % self.lid)
        self.until(c, lambda x: x == "cmt %s claude" % self.lid)
        self.assertEqual(self.cmperm(c, self.lid, "plan"), "ok")
        self.until(c, lambda x: x == "cmp %s plan ask,auto,plan" % self.lid)
        self.assertEqual(self.srv._cmp_line(self.lid), "cmp %s plan ask,auto,plan" % self.lid, "替えた値は記録の行が変わる（次の番）まで出す")
        self.put_perm("plan")   # 次の番が記録に書いた
        self.put_perm("auto")   # 別の所で替えた
        self.assertEqual(self.srv._cmp_line(self.lid), "cmp %s auto ask,auto,plan" % self.lid, "記録の行が変わったら記録の値")
        c.close()

    def test_cmperm_background(self):
        self.use_modes(mode="ask")
        c = T.Client(self.srv.port)
        self.assertEqual(self.cmperm(c, self.lid, "plan"), "ok")
        self.assertTrue(S.settle(self.srv.clisay))
        f = self.fakes[0]
        self.assertEqual((f.mode, f.writes.count(pr.CLI_MODE_KEY)), ("plan", 2))
        self.assertEqual([w for w in f.writes if w not in (pr.CLI_MODE_KEY, b"\x1a")], [], "字も Enter も打たない（Shift+Tab と Ctrl+Z だけ）")
        c.close()

    def test_cmperm_background_refusals(self):
        self.use_modes(mode="ask")
        c = T.Client(self.srv.port)
        self.set_state(state="working", status="busy")
        self.assertEqual(self.cmperm(c, self.lid, "plan"), "running", "考え中は替えない（文と違い番の途中に替えない）")
        self.set_state(state="blocked", status="waiting")
        self.assertEqual(self.cmperm(c, self.lid, "plan"), "noadd", "許可・問いの答え待ちは押さない")
        self.set_state(state="paused", status="idle")
        self.assertEqual(self.cmperm(c, self.lid, "plan"), "unknown")
        self.set_state(state="done", status="idle")
        self.assertEqual(self.cmperm(c, "local_" + S3, "plan"), "ro", "裏でない CLI の会話")
        self.assertEqual(self.cmperm(c, "local_aaaaaaaa-0000-4000-8000-00000000000a", "plan"), "ro", "Claude のアプリの会話")
        self.assertEqual(self.cmperm(c, "local_ffffffff-0000-4000-8000-00000000000f", "plan"), "gone")
        self.mode[0] = "strict"
        self.assertEqual(self.cmperm(c, self.lid, "plan"), "stop")
        self.mode[0] = "warn"
        self.assertEqual([w for f in self.fakes for w in f.writes if w == pr.CLI_MODE_KEY], [], "どれも押さない")
        self.assertEqual(self.srv._cmperm_any("x7pro", "ble", self.lid, "plan"), "stop")
        self.srv.model_ok = False
        self.assertEqual(self.srv._cmperm_any("x7pro", "wifi", self.lid, "plan"), "stop")
        c.close()

    def test_cmperm_auto_when_elevated(self):
        """昇格していて普段の権限に落とせない・daemon を確かめられない時は auto へ替えない（deelev）＝今の権限のまま・押さない。"""
        self.use_modes(mode="ask")
        calls = []
        old = pr.auto_blocked
        pr.auto_blocked = lambda fresh=False, bg=False: calls.append((fresh, bg)) or True
        self.addCleanup(lambda: setattr(pr, "auto_blocked", old))
        c = T.Client(self.srv.port)
        self.assertEqual(self.cmperm(c, self.lid, "auto"), "deelev")
        self.assertEqual(self.fakes, [], "attach も開かない")
        self.assertIn((True, True), calls, "その場で確かめ直す（覚えを使わない）・裏の会話の道")
        self.assertTrue(S.settle(self.srv.clisay))
        self.assertEqual(self.cmperm(c, self.lid, "plan"), "ok", "auto を通らない道なら替えてよい")
        self.assertEqual(self.fakes[0].mode, "plan")
        self.fakes[0].mode = "plan"
        self.use_modes(mode="plan")
        self.assertTrue(S.settle(self.srv.clisay))
        self.assertEqual(self.cmperm(c, self.lid, "ask"), "deelev", "plan → ask は auto を通る＝押さない")
        self.assertEqual(self.fakes[-1].writes.count(pr.CLI_MODE_KEY), 0)
        c.close()

    def test_cmperm_auto_when_not_elevated(self):
        self.use_modes(mode="ask")
        c = T.Client(self.srv.port)
        self.assertEqual(self.cmperm(c, self.lid, "auto"), "ok")
        self.assertEqual(self.fakes[0].mode, "auto")
        c.close()

    def test_cmperm_ring_without_auto_is_badopt_and_restores(self):
        self.use_modes(mode="ask", ring=("ask", "accept", "plan"))
        c = T.Client(self.srv.port)
        self.assertEqual(self.cmperm(c, self.lid, "auto"), "badopt")
        self.assertEqual(self.fakes[0].mode, "ask", "元の型に戻っている")
        c.close()

    def test_old_claude_hides_the_background_cmperm_and_cliqb(self):
        """確かめた claude の版（CLI_BG_VER_MIN）より古い・読めない台は、裏の会話の cmperm（cmp は - ・cmperm は ro）と cliqb を出さない。"""
        self.put_perm("plan")
        self.use_modes(mode="plan")
        self.srv.cards.live()
        self.srv.bgnew_gate = lambda: False
        self.srv.cliall.qb_gate = lambda: False
        self.assertEqual(self.srv._cmp_line(self.lid), "cmp %s - -" % self.lid)
        self.assertNotIn(" cliqb", self.srv.caps())
        self.assertIn(" cmperm", self.srv.caps(), "受け口が起こした会話の権限は版に依らない")
        self.assertIn(" clisay", self.srv.caps())
        c = T.Client(self.srv.port)
        self.assertEqual(self.cmperm(c, self.lid, "ask"), "ro")
        self.assertEqual(self.fakes, [], "attach も開かない・押さない")
        self.srv.bgnew_gate = lambda: True
        self.srv.cliall.qb_gate = lambda: True
        self.assertEqual(self.srv._cmp_line(self.lid), "cmp %s plan ask,auto,plan" % self.lid)
        self.assertIn(" cliqb", self.srv.caps())
        c.close()

    def test_version_cache(self):
        saved = dict(pr._CLI_BG_VER)
        self.addCleanup(lambda: (pr._CLI_BG_VER.clear(), pr._CLI_BG_VER.update(saved)))
        now = time.monotonic()
        for ver, want in (((2, 1, 353), True), ((2, 1, 354), True), ((2, 2, 0), True), ((2, 1, 352), False), ((2, 1, 303), False), (None, False)):
            pr._CLI_BG_VER.update(at=now, ver=ver, busy=False)
            self.assertEqual(pr.claude_bg_new_ok(), want, ver)
        # 覚えが無い（読み始め）は偽・読み直しは裏のスレッドで（read は差し替え口）
        pr._CLI_BG_VER.update(at=None, ver=None, busy=False)
        pr.claude_bg_ver_refresh(read=lambda: (2, 1, 360))
        self.assertTrue(pr.claude_bg_new_ok())
        pr.claude_bg_ver_refresh(read=lambda: (_ for _ in ()).throw(OSError("x")))
        self.assertFalse(pr.claude_bg_new_ok(), "読めない＝古い扱い")
        # 版の字の読み（claude --version の出力）
        with mock.patch.object(pr, "claude_which", lambda: "C:/x/claude.exe"), mock.patch.object(pr, "cli_version", lambda kind, exe, **kw: "2.1.353"):
            self.assertEqual(pr.claude_bg_ver_read(), (2, 1, 353))
        with mock.patch.object(pr, "claude_which", lambda: None):
            self.assertIsNone(pr.claude_bg_ver_read())

    def test_partial_stop_shows_the_last_seen_mode_and_says_partial(self):
        """途中まで押して止まった（輪が想定と違う）＝画面の型は替わっている。今の権限は最後に読めた型・訳は partial。"""
        self.put_perm("default")
        self.use_modes(mode="ask", ring=("ask", "auto", "plan", "accept"))
        c = T.Client(self.srv.port)
        self.assertEqual(self.cmperm(c, self.lid, "plan"), "partial", "1 回押したら予定の accept でなく auto が出た")
        self.assertTrue(S.settle(self.srv.clisay))
        self.assertEqual(self.fakes[0].mode, "auto")
        self.assertEqual(self.srv._cmp_line(self.lid), "cmp %s auto ask,auto,plan" % self.lid, "替えた先でない・最後に読めた型")
        self.put_perm("auto")   # 次の番が記録に新しい権限の行を書いた
        self.assertEqual(self.srv._cmp_line(self.lid), "cmp %s auto ask,auto,plan" % self.lid)
        # 輪が 3 つで目当て（auto）が無い（一周して元に戻る）は途中ではない＝badopt のまま・覚えを足さない
        self.use_modes(mode="ask", ring=("ask", "accept", "plan"))
        self.srv.cp_hold.clear()
        self.assertEqual(self.cmperm(c, self.lid, "auto"), "badopt")
        self.assertEqual(self.srv.cp_hold, {})
        c.close()

    def test_hold_is_dropped_by_a_newer_permission_line_even_with_the_same_value(self):
        """替えた値は、記録に新しい権限の行が書かれたら（同じ値の行でも）外す・上限の時間でも外す。"""
        self.put_perm("default")
        self.use_modes(mode="ask")
        c = T.Client(self.srv.port)
        self.assertEqual(self.cmperm(c, self.lid, "plan"), "ok")
        self.assertTrue(S.settle(self.srv.clisay))
        self.assertEqual(self.srv._cmp_line(self.lid), "cmp %s plan ask,auto,plan" % self.lid)
        with open(self.p1, "a", encoding="utf-8") as f:   # 権限と関係の無い行が伸びても替えた値のまま
            f.write(json.dumps({"type": "assistant", "message": {"role": "assistant", "content": [{"type": "text", "text": "x"}]}}) + "\n")
        self.assertEqual(self.srv._cmp_line(self.lid), "cmp %s plan ask,auto,plan" % self.lid)
        self.put_perm("default")   # 別の所で元へ戻した（前と同じ値の新しい行）
        self.assertEqual(self.srv._cmp_line(self.lid), "cmp %s ask ask,auto,plan" % self.lid, "同じ値でも新しい行＝記録の値")
        self.assertNotIn(self.lid, self.srv.cp_hold)
        self.assertEqual(self.cmperm(c, self.lid, "plan"), "ok")
        self.assertTrue(S.settle(self.srv.clisay))
        with mock.patch.object(pr, "CP_HOLD_S", 0.0):
            self.assertEqual(self.srv._cmp_line(self.lid), "cmp %s ask ask,auto,plan" % self.lid, "上限の時間を過ぎた")
        c.close()

    def test_one_read_of_the_record_outside_the_lock(self):
        """モデル・エフォートと権限は記録の 1 回の読み（cli_last_rec）・錠の外で読む。"""
        self.put_perm("plan")
        self.use_modes(mode="plan")
        self.srv.cards.live()
        calls = []
        real = pr.cli_last_rec

        def spy(path):
            got = self.srv.lock.acquire(False)
            if got:
                self.srv.lock.release()
            calls.append(got)   # 錠が空いていた（呼び手が錠を持っていない）か
            return real(path)
        with mock.patch.object(pr, "cli_last_rec", spy):
            self.srv._cmp_line(self.lid)
            self.srv._cli_cm_now(self.p1)
            self.assertEqual(len(calls), 1, "同じ記録の読みを 1 回にまとめた（cm と権限を 2 回読まない）")
            c = T.Client(self.srv.port)
            self.put_perm("default")
            self.assertEqual(self.cmperm(c, self.lid, "plan"), "ok")
            self.assertTrue(S.settle(self.srv.clisay))
            c.close()
        self.assertTrue(all(calls) and len(calls) >= 2, calls)
        # 1 回の読みの中身
        cm, perm, pos = pr.cli_last_rec(self.p1)
        self.assertEqual(perm, "ask")
        self.assertIsInstance(pos, int)

    def test_cmperm_bad_forms_are_refused_by_the_parser(self):
        for bad in ("cmperm %s accept" % self.lid, "cmperm %s" % self.lid, "cmperm x ask"):
            c = T.Client(self.srv.port)
            self.assertTrue(c.send(bad).startswith("ng"), bad)
            c.close()


class LivePermTest(unittest.TestCase):
    """サーバーが起こした CLI の会話（Agents）: 覚えた権限を替えて次の文から（生きた処理は閉じる）。"""
    TID = "11111111-0000-4000-8000-000000000001"

    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        self.ag = pr.Agents(root=os.path.join(self.dir.name, "agents"), which=lambda k: None)
        self.ag.threads[self.TID] = {"kind": "ccli", "title": "t", "created": 1, "last": 1, "resume": "r", "error": "",
                                     "model": "-", "effort": "-", "perm": "ask"}
        self.ag.live_perm_opts = lambda kind: ["ask", "auto", "plan"]

    def test_change_and_restart(self):
        s = self.ag.live[self.TID] = CM.FakeLive()
        self.assertEqual(self.ag.live_permnow(self.TID), ("ccli", "ask"))
        self.assertEqual(self.ag.live_setperm(self.TID, "plan"), "ok")
        self.assertEqual(self.ag.live_permnow(self.TID), ("ccli", "plan"))
        self.assertTrue(s.closed.wait(2), "生きた処理は閉じる（次の文で選んだ権限で続きから起こし直す）")
        self.ag.live[self.TID] = CM.FakeLive()   # 起こし直された
        with open(os.path.join(self.dir.name, "agents", "threads.json"), encoding="utf-8") as f:
            self.assertEqual(json.load(f)[self.TID]["perm"], "plan", "覚えに書く（受け口を起こし直しても残る）")
        self.assertEqual(self.ag.live_setperm(self.TID, "auto"), "ok", "auto から他へ・他から auto へも同じ道（起こし直し）")

    def test_refusals(self):
        self.assertEqual(self.ag.live_setperm(self.TID, "accept"), "badopt")
        self.ag.live_perm_opts = lambda kind: ["ask"]
        self.assertEqual(self.ag.live_setperm(self.TID, "plan"), "badopt", "今の表（昇格中の auto の決めも含む）に無い権限")
        self.ag.live_perm_opts = lambda kind: ["ask", "auto", "plan"]
        self.ag.live[self.TID] = CM.FakeLive(busy=True)
        self.assertEqual(self.ag.live_setperm(self.TID, "plan"), "running")
        self.ag.live[self.TID] = CM.FakeLive(perm=("p1", "x"))
        self.assertEqual(self.ag.live_setperm(self.TID, "plan"), "running")
        self.ag.live.clear()
        self.ag.starting.add(self.TID)
        self.assertEqual(self.ag.live_setperm(self.TID, "plan"), "busy")
        self.ag.starting.clear()
        self.assertEqual(self.ag.live_setperm("22222222-0000-4000-8000-000000000002", "plan"), "gone")
        self.assertEqual(self.ag.live_permnow(self.TID), ("ccli", "ask"), "断った時は覚えを変えない")

    def test_auto_when_elevated_needs_the_lowered_start(self):
        """昇格中に auto へ替える時は、次の起こし直しを普段の権限（live_popen_lowered）でできる時だけ。できなければ deelev で今の権限のまま。"""
        self.ag.popen_lowered = lambda *a, **k: None
        olds = (pr.self_elevated, pr.lower_spawn_ok)
        self.addCleanup(lambda: (setattr(pr, "self_elevated", olds[0]), setattr(pr, "lower_spawn_ok", olds[1])))
        pr.self_elevated = lambda: True
        pr.lower_spawn_ok = lambda fresh=False: False
        self.assertEqual(self.ag.live_setperm(self.TID, "auto"), "deelev")
        self.ag.live_perm_opts = lambda kind: ["ask", "plan"]   # 本物は昇格中に表から auto が外れる（opts_perms_now）＝それでも訳は deelev
        self.assertEqual(self.ag.live_setperm(self.TID, "auto"), "deelev", "表から外れていても、落とせない訳を言う")
        self.ag.live_perm_opts = lambda kind: ["ask", "auto", "plan"]
        self.assertEqual(self.ag.live_permnow(self.TID), ("ccli", "ask"), "今の権限のまま")
        self.assertEqual(self.ag.live_setperm(self.TID, "plan"), "ok", "auto 以外は普段通り")
        pr.lower_spawn_ok = lambda fresh=False: True
        self.assertEqual(self.ag.live_setperm(self.TID, "auto"), "ok", "落として起こせる間は替えてよい（起こし直しは live_popen_lowered）")

    def test_same_permission_does_not_close(self):
        """今と同じ権限を選んでも閉じない・起こし直さない（ok）。"""
        s = self.ag.live[self.TID] = CM.FakeLive()
        self.assertEqual(self.ag.live_setperm(self.TID, "ask"), "ok")
        self.assertFalse(s.closed.wait(0.2), "同じ権限＝閉じない")
        self.assertFalse(s.closing)
        self.ag.live[self.TID] = CM.FakeLive(busy=True)
        self.assertEqual(self.ag.live_setperm(self.TID, "ask"), "ok", "考え中でも同じ権限なら断らない")

    def test_borrowed_conversations_are_read_only(self):
        """借りた Codex の会話（rollout）・Orca の会話（slot）は権限を替えて起こし直せない（ro）。"""
        self.ag.threads[self.TID]["rollout"] = "C:/x/rollout.jsonl"
        s = self.ag.live[self.TID] = CM.FakeLive()
        self.assertEqual(self.ag.live_setperm(self.TID, "plan"), "ro")
        self.assertFalse(s.closed.wait(0.2))
        del self.ag.threads[self.TID]["rollout"]
        self.ag.threads[self.TID]["slot"] = "orca-slot"
        self.assertEqual(self.ag.live_setperm(self.TID, "plan"), "ro")
        self.assertEqual(self.ag.live_permnow(self.TID), ("ccli", "ask"))

    def test_acp_live_sets_the_mode_in_place_or_refuses_when_it_cannot_resume(self):
        """ACP の生きた処理は型をその場で替えて閉じない。替えられず続きも開けない担当は ro・続きを開ける担当は閉じて起こし直す。"""
        self.ag.threads[self.TID]["kind"] = "gcli"
        calls = []

        class Acp(CM.FakeLive):
            resumable = True
            target = ("cfg", "plan")

            def perm_target(self, perm):
                return self.target

            def set_perm(self, perm, target):
                calls.append((perm, target))
                return True
        s = self.ag.live[self.TID] = Acp()
        self.assertEqual(self.ag.live_setperm(self.TID, "plan"), "ok")
        self.assertEqual(calls, [("plan", ("cfg", "plan"))], "その場で型を替えた")
        self.assertFalse(s.closed.wait(0.2), "閉じない")
        self.assertEqual(self.ag.live_permnow(self.TID), ("gcli", "plan"), "覚えも替える")
        # その場で替えられない・続きを開けない担当 → ro（覚えは替えない・閉じない）
        s2 = self.ag.live[self.TID] = Acp()
        s2.target, s2.resumable = None, False
        self.assertEqual(self.ag.live_setperm(self.TID, "ask"), "ro")
        self.assertFalse(s2.closed.wait(0.2))
        self.assertEqual(self.ag.live_permnow(self.TID), ("gcli", "plan"))
        # その場で替えられないが続きを開ける担当 → 閉じて起こし直す（今までの道）
        s3 = self.ag.live[self.TID] = Acp()
        s3.target = None
        self.assertEqual(self.ag.live_setperm(self.TID, "ask"), "ok")
        self.assertTrue(s3.closed.wait(2))
        # 頼みを書けなかった（set_perm が偽）＝閉じて起こし直す
        s4 = self.ag.live[self.TID] = Acp()
        s4.set_perm = lambda perm, target: False
        self.assertEqual(self.ag.live_setperm(self.TID, "auto"), "ok")
        self.assertTrue(s4.closed.wait(2))

    def test_unknown_perm_in_memory_shows_dash(self):
        self.ag.threads[self.TID]["perm"] = "weird"
        self.assertEqual(self.ag.live_permnow(self.TID), ("ccli", "-"))
        self.assertIsNone(self.ag.live_permnow("22222222-0000-4000-8000-000000000002"))

    def test_options_table_is_the_same_source(self):
        """選べる権限は opts_perms_now（表の perms・昇格中の auto の決め）と同じ。表が無い間は opts_empty。"""
        ag = pr.Agents(root=os.path.join(self.dir.name, "agents2"), which=lambda k: None)
        self.assertEqual(ag.live_perm_opts("ccli"), pr.opts_empty("ccli")["perms"])
        old = pr.auto_blocked
        pr.auto_blocked = lambda fresh=False, bg=False: True
        self.addCleanup(lambda: setattr(pr, "auto_blocked", old))
        self.assertNotIn("auto", ag.live_perm_opts("ccli"))
        self.assertNotIn("auto", ag.live_perm_opts("xcli"))


class CmpLiveServerTest(unittest.TestCase):
    """サーバーが起こした CLI の会話の cmp の行と cmperm（Server から）。"""
    LID = "local_11111111-0000-4000-8000-000000000001"

    def setUp(self):
        self.cards = {self.LID: {"lid": self.LID, "agent": "xcli", "live": True, "tid": self.LID[6:]},
                      "local_x": {"lid": "local_x", "agent": "xcli", "live": True, "tid": "x", "cxres": True},
                      "local_y": {"lid": "local_y", "agent": "gcli", "live": True, "tid": "y", "agres": True},
                      "local_c": {"lid": "local_c", "src": "codex", "ro": False},
                      "local_g": {"lid": "local_g", "src": "gemini"}}
        self.calls = []
        self.perm = ["ask"]
        ag = types.SimpleNamespace(live_permnow=lambda tid: ("xcli", self.perm[0]), live_perm_opts=lambda kind: ["ask", "auto"],
                                   live_setperm=lambda tid, p: self.calls.append((tid, p)) or "ok", live_close_all=lambda: None)
        self.srv = pr.Server(pr.Pad(T.FakeInj()), port=0, keys=lambda: {"x7pro": T.KEY}, idle=2.0, title_check=lambda: "warn",
                             cards=types.SimpleNamespace(live=lambda: list(self.cards.values()), find=self.cards.get))
        self.srv.agents = ag
        self.addCleanup(self.srv.close)

    def test_line_and_set(self):
        self.assertEqual(self.srv._cmp_line(self.LID), "cmp %s ask ask,auto" % self.LID, "選べる物は種類の表（Codex は 計画 が無い）")
        self.perm[0] = "weird"
        self.assertEqual(self.srv._cmp_line(self.LID), "cmp %s - ask,auto" % self.LID)
        self.assertEqual(self.srv._cmp_line("local_c"), "cmp local_c - -", "Wa-Ai が起こしていない Codex のアプリの会話")
        self.assertEqual(self.srv._cmp_line("local_g"), "cmp local_g - -", "Wa-Ai が起こしていない Antigravity のアプリの会話")
        self.assertEqual(self.srv._cmperm_any("x7pro", "wifi", self.LID, "auto"), "ok")
        self.assertEqual(self.calls, [(self.LID[6:], "auto")])
        self.assertEqual(self.srv._cmp_line("local_x"), "cmp local_x - -", "最後の査読（7）: 借りた Codex の会話（cxres）")
        self.assertEqual(self.srv._cmp_line("local_y"), "cmp local_y - -", "Orca の会話（agres）")
        self.assertEqual(self.srv._cmperm_any("x7pro", "wifi", "local_x", "auto"), "ro")
        self.assertEqual(self.srv._cmperm_any("x7pro", "wifi", "local_y", "auto"), "ro")
        self.assertEqual(self.srv._cmperm_any("x7pro", "wifi", "local_c", "auto"), "ro")
        self.assertEqual(self.srv._cmperm_any("x7pro", "wifi", "local_g", "auto"), "ro")
        self.assertEqual(self.srv._cmperm_any("x7pro", "ble", self.LID, "auto"), "stop")
        self.srv.title_check = lambda: "strict"
        self.assertEqual(self.srv._cmperm_any("x7pro", "wifi", self.LID, "auto"), "stop")
        self.assertEqual(len(self.calls), 1)


class PasteTest(unittest.TestCase):
    """打つ字は bracketed paste（ESC[200~ … ESC[201~）で包んで 1 回の貼り付けとして送る（実機 claude 2.1.353 で、入力欄にそのまま入り Enter で送れた）。"""

    def send(self, text, **kw):
        fake = S.FakeAttach(screen=NAMED_BOX.encode("utf-8"), **kw)
        cs = pr.CliSay(opener=lambda *a: fake, which=lambda k: "C:/x/claude.exe", **FAST)
        self.assertTrue(cs.take(S1))
        word = cs.send(S1, text, None)
        self.assertEqual(word, "ok")
        S.settle(cs)
        return fake

    def test_text_is_wrapped_and_enter_is_separate(self):
        fake = self.send("続けて 1. x")
        self.assertEqual(fake.raw_writes[0], pr.CLI_PASTE_BEGIN + "続けて 1. x".encode("utf-8") + pr.CLI_PASTE_END)
        self.assertEqual(fake.raw_writes[1], b"\r", "Enter は別に送る")
        self.assertEqual(pr.CLI_PASTE_BEGIN, b"\x1b[200~")
        self.assertEqual(pr.CLI_PASTE_END, b"\x1b[201~")

    def test_long_text_is_one_paste(self):
        text = "あ" * 3000
        fake = self.send(text)
        body = [w for w in fake.raw_writes if w not in (b"\r", b"\x1a")]
        joined = b"".join(body)
        self.assertTrue(joined.startswith(pr.CLI_PASTE_BEGIN) and joined.endswith(pr.CLI_PASTE_END))
        self.assertEqual(joined, pr.CLI_PASTE_BEGIN + text.encode("utf-8") + pr.CLI_PASTE_END)
        self.assertEqual(joined.count(pr.CLI_PASTE_BEGIN), 1)
        self.assertTrue(all(len(w) <= pr.CLI_SAY_CHUNK for w in body))

    def test_slash_command_and_escape_are_not_wrapped(self):
        fake = self.send("/model haiku")
        self.assertEqual(fake.raw_writes[0], b"/model haiku", "命令は貼り付けにしない（貼り付けで動くかは確かめていない）")
        fake = self.send("  /effort low")
        self.assertEqual(fake.raw_writes[0], b"  /effort low")
        fake = S.FakeAttach(screen=NAMED_BOX.encode("utf-8"))
        cs = pr.CliSay(opener=lambda *a: fake, which=lambda k: "C:/x/claude.exe", **FAST)
        self.assertTrue(cs.take(S1))
        cs.send(S1, "a\x1b[201~b", None)
        S.settle(cs)
        self.assertEqual(fake.raw_writes[0], "a\x1b[201~b".encode("utf-8"), "ESC を含む字は貼り付けの終わりの印を偽れる＝包まない")

    def test_a_dialog_after_the_check_still_gets_no_enter(self):
        """確かめた後に許可の画面が出ても、字は貼り付けとして届く（答えの 1 字にならない）・Enter の前の確かめで止まる。"""
        state = {"n": 0}

        def gate():
            state["n"] += 1
            return "noadd" if state["n"] >= 2 else None
        fake = S.FakeAttach(screen=NAMED_BOX.encode("utf-8"))
        cs = pr.CliSay(opener=lambda *a: fake, which=lambda k: "C:/x/claude.exe", **FAST)
        self.assertTrue(cs.take(S1))
        self.assertEqual(cs.send(S1, "y", None, gate=gate), "noadd")
        self.assertEqual(fake.raw_writes[0], pr.CLI_PASTE_BEGIN + b"y" + pr.CLI_PASTE_END, "1 字でも貼り付けの囲いの中")
        self.assertNotIn(b"\r", fake.raw_writes)


class SrvqBoxRetryTest(unittest.TestCase):
    """attach を開いて確かめたのに入力欄が見えず断られた（noadd）会話は、預かりの確かめ直しの間を延ばす（数秒ごとに attach を開け閉めしない）。"""

    def test_defer_and_tick(self):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)

        class Clock:
            m = 100.0
        q = pr.SrvQueue(os.path.join(d.name, "srvq.json"), clock=lambda: 1000.0, mono=lambda: Clock.m)
        lid = "local_" + S1
        q.add(lid, "x7pro", "文", back=False, route="wifi")
        fake = types.SimpleNamespace(srvq=q, _tl=threading.local(), words=["noadd"], flags=[True], _srvq_purge=lambda: None)
        fake._srvq_send = lambda it: (setattr(fake._tl, "attach_noadd", fake.flags[0]), fake.words[0])[1]
        tick = lambda: pr.Server._srvq_tick(fake)   # noqa: E731
        old = pr.SRVQ_RETRY_S
        pr.SRVQ_RETRY_S = 5.0
        self.addCleanup(lambda: setattr(pr, "SRVQ_RETRY_S", old))
        self.assertEqual(q.ready(), [lid])
        tick()
        Clock.m += 6
        self.assertEqual(q.ready(), [], "attach を開いて断られた＝6 秒後でもまだ確かめない")
        Clock.m += pr.SRVQ_BOX_RETRY_S
        self.assertEqual(q.ready(), [lid], "30 秒たてば確かめ直す")
        # attach を開かずに断られた noadd（status waiting 等）は今まで通り 5 秒で確かめ直す
        fake.flags[0] = False
        tick()
        Clock.m += 6
        self.assertEqual(q.ready(), [lid])


class AcpPermTest(unittest.TestCase):
    """ACP の担当（LiveAcp）が、生きたまま権限の型を替える（session/set_mode・session/set_config_option）・続きを開けるかを覚える。"""
    MODES = [(None, "default", [("default", "Default"), ("auto", "Auto"), ("plan", "Plan")])]

    def setUp(self):
        self.ag = AK.FakeAg()
        self.s = AK.live(pr.LIVE_CLASS["qwencli"], self.ag, nid=10, calls={}, session="ses", waiting=[], tools={}, msg="", msg_id=None, busy=False,
                         mode_names={}, mode_logged=True, want_mode=None, mode_sets=self.MODES, setup="new", cfg_todo=[], cfg_cur=("", ""), pending_sid=None)
        self.closed = threading.Event()
        self.s.close = self.closed.set

    def test_target(self):
        t = self.s.perm_target
        self.assertEqual((t("ask"), t("auto"), t("plan")), ((None, "default"), (None, "auto"), (None, "plan")))
        self.s.busy = True
        self.assertIsNone(t("plan"), "考え中は替えない")
        self.s.busy, self.s.session = False, None
        self.assertIsNone(t("plan"), "会話がまだ使えない")
        self.s.session, self.s.closing = "ses", True
        self.assertIsNone(t("plan"))
        self.s.closing = False
        self.s.mode_sets = [(None, "default", [("default", "Default")])]
        self.assertIsNone(t("plan"), "会話が言う選べる型に無い")
        self.s.mode_sets = ()
        self.assertIsNone(t("plan"), "型の並びを見ていない")
        op = A_live_open()
        self.assertIsNone(op.perm_target("auto"), "この CLI の表に auto の型が無い")
        self.assertIsNone(pr.LiveClaude.perm_target(object(), "plan"), "Claude・Codex は既定＝その場では替えない")

    def test_set_mode_in_place(self):
        tg = self.s.perm_target("auto")
        self.assertTrue(self.s.set_perm("auto", tg))
        self.assertEqual((self.s.out[-1]["method"], self.s.out[-1]["params"]), ("session/set_mode", {"sessionId": "ses", "modeId": "auto"}))
        self.assertEqual((self.s.perm, self.s.want_mode), ("auto", "auto"), "選んだ型の覚えを先に替える")
        rid = self.s.out[-1]["id"]
        self.assertEqual(self.s.calls[rid], "permset")
        # 型の替わりの知らせ（自分で入れた auto）で止めない
        self.s.on({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": "ses", "update": {"sessionUpdate": "current_mode_update", "currentModeId": "auto"}}})
        self.assertFalse(self.s.closing or self.s.failed)
        self.s.on({"jsonrpc": "2.0", "id": rid, "result": {}})
        self.assertFalse(self.closed.wait(0.2))
        # auto から聞く型へ
        self.assertTrue(self.s.set_perm("ask", self.s.perm_target("ask")))
        self.assertEqual((self.s.perm, self.s.want_mode, self.s.out[-1]["params"]["modeId"]), ("ask", None, "default"))

    def test_set_config_option_mode(self):
        self.s.mode_sets = [("modeCfg", "default", [("default", "Default"), ("plan", "Plan")])]
        tg = self.s.perm_target("plan")
        self.assertEqual(tg, ("modeCfg", "plan"))
        self.assertTrue(self.s.set_perm("plan", tg))
        self.assertEqual((self.s.out[-1]["method"], self.s.out[-1]["params"]), ("session/set_config_option", {"sessionId": "ses", "configId": "modeCfg", "value": "plan"}))
        self.assertEqual(self.s.want_mode, "plan")

    def test_refused_or_unwritable(self):
        self.s.on({"jsonrpc": "2.0", "id": (self.s.set_perm("plan", self.s.perm_target("plan")), self.s.out[-1]["id"])[1], "error": {"code": -32602, "message": "x"}})
        self.assertTrue(self.closed.wait(2), "断られた＝閉じる（次の文は覚えた権限で起こし直す）")
        self.assertFalse(self.s.failed, "失敗の表示にはしない")
        s2 = AK.live(pr.LIVE_CLASS["qwencli"], self.ag, nid=10, calls={}, session="ses", busy=False, mode_names={}, mode_logged=True, want_mode=None,
                     mode_sets=self.MODES, closing=False)
        s2._write = lambda o: False
        self.assertFalse(s2.set_perm("plan", (None, "plan")))
        self.assertEqual((s2.perm, s2.want_mode), ("ask", None), "書けなければ覚えを戻す")

    def test_modes_remembers_the_sets_and_init_remembers_resumability(self):
        s = AK.live(pr.LIVE_CLASS["goosecli"], self.ag, nid=10, calls={}, session=None, waiting=[], tools={}, msg="", msg_id=None,
                    mode_names={}, mode_logged=True, want_mode=None, setup="new", cfg_todo=[], cfg_cur=("", ""), pending_sid=None)
        modes = {"modes": {"currentModeId": "approve", "availableModes": [{"id": i, "name": i} for i in ("approve", "smart_approve")]}}
        s._modes(modes, "ses-1")
        self.assertEqual(s.mode_sets, [(None, "approve", [("approve", "approve"), ("smart_approve", "smart_approve")])])
        for caps, want in (({}, False), ({"loadSession": True}, True), ({"sessionCapabilities": {"resume": {}}}, True), ({"loadSession": False}, False)):
            t = AK.live(pr.LIVE_CLASS["qwencli"], self.ag, nid=10, calls={7: "init"}, session=None, waiting=[], tools={}, msg="", msg_id=None)
            t.on({"jsonrpc": "2.0", "id": 7, "result": {"protocolVersion": 1, "agentCapabilities": caps}})
            self.assertEqual(t.resumable, want, caps)
        self.assertTrue(pr.LiveAcp.resumable, "分からない間は続きを開ける扱い（今までの動き）")


def A_live_open():
    """auto の型を持たない表の担当（OpenCode）。"""
    ag = AK.FakeAg()
    return AK.live(pr.LIVE_CLASS["opencli"], ag, nid=10, calls={}, session="ses", waiting=[], tools={}, msg="", msg_id=None, busy=False,
                   mode_names={}, mode_logged=True, want_mode=None, mode_mock=None,
                   mode_sets=[(None, "build", [("build", "Build"), ("plan", "Plan"), ("auto", "Auto")])], closing=False)


class CtxCertainTest(V.CtxExtTest):
    """③ 使った量が 20 万を越える時の 100 万のウィンドウは確か（x）。それ以外の推定は今まで通り e。"""

    def test_over_200k_is_certain_the_rest_stay_estimates(self):
        self.write(self.pa, T.side_asst([{"type": "text", "text": "x"}], usage={"input_tokens": 250000}))
        new = T.Client(self.srv.port)
        self.watch2(new, self.A)
        self.until(new, lambda x: x == "ctx %s 250000 1000000 x" % self.A)
        self.write(self.pa, T.side_asst([{"type": "text", "text": "y"}], usage={"input_tokens": 200000}))
        self.until(new, lambda x: x == "ctx %s 200000 200000 e" % self.A)   # ちょうど 20 万は 20 万のウィンドウの推定のまま
        self.write(self.pa, T.side_asst([{"type": "text", "text": "z"}], model="claude-fable-5-2[1m]", usage={"input_tokens": 5}))
        self.until(new, lambda x: x == "ctx %s 5 1000000 e" % self.A)   # [1m] だけ・使った量が少ない＝推定のまま
        self.write(self.pa, T.side_asst([{"type": "text", "text": "w"}], model="claude-fable-5-2[1m]", usage={"input_tokens": 300000}))
        self.until(new, lambda x: x == "ctx %s 300000 1000000 x" % self.A)
        self.write(self.pa, json.dumps({"type": "system", "subtype": "compact_boundary", "timestamp": T.SIDE_TS}) + "\n")
        self.until(new, lambda x: x == "ctx %s - - -" % self.A)   # 圧縮の直後（使った量が不明・ウィンドウも無い）は今まで通り
        new.close()

    def test_old_form_connection_is_unchanged(self):
        self.write(self.pa, T.side_asst([{"type": "text", "text": "x"}], usage={"input_tokens": 250000}))
        old = T.Client(self.srv.port)
        self.watch(old, self.A)
        self.until(old, lambda x: x == "ctx %s 250000 1000000" % self.A)
        old.close()


def load_tests(loader, tests, pattern):
    """CliqbServerTest・CmpServerTest・CtxCertainTest は親の setUp を借りるだけ（受け継いだ試験は元のファイルで回す）。"""
    suite = unittest.TestSuite()
    inherits = (CliqbServerTest, CmpServerTest, CtxCertainTest)
    for cls in (PromptMarkTest, PlainScreenTest, StateTest, CliqbServerTest, ModeScreenTest, CycleTest, CmpServerTest, LivePermTest, CmpLiveServerTest, PasteTest,
                SrvqBoxRetryTest, AcpPermTest, CtxCertainTest):
        names = [n for n in loader.getTestCaseNames(cls) if cls not in inherits or n in cls.__dict__]
        suite.addTests(cls(n) for n in names)
    return suite


if __name__ == "__main__":
    unittest.main()
