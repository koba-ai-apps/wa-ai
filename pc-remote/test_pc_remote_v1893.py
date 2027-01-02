# -*- coding: utf-8 -*-
"""以前の試験（Wa-Ai サーバー・約束 A1〜A4）:
A1 確かめの画面が残って送れない（実機: Wa-Ai からモデルを替えた時の「Switch model?」が残り、claude agents --json が status waiting・waitingFor "dialog open"）
   ① waitingFor を読む（parse_running・cli_say_state＝dialog・pcwait・input needed は今まで通り）
   ② サーバーが打った替え（/model・/effort）の後に画面を読み、頼んだ替えの確かめの画面なら「はい」・合わなければ Esc・知らない画面は触らない（CliSay.send の want）
   ③ 開いたままの画面を閉じる（caps clidlg・「clidlg <lid> close」→「cli did <lid> dlg <語>」）＝許可・問い・選ぶ画面には打たない
A2 預かりの訳（why）に dialog・pcwait・unknown を残す・A4 起こし直せない訳（nodir・running）を語で返す
本物の claude・端末は使わない（偽の attach・偽の claude agents --json）。画面の字は以前に本物の claude 2.1.353 で写した形。
手元で（pc-remote の中で）: python -m unittest test_pc_remote_v1893"""
import json
import os
import tempfile
import threading
import time
import types
import unittest

import pc_remote as pr
import test_pc_remote as T
import test_pc_remote_clisay as S
import test_pc_remote_srvq as Q
import test_pc_remote_v1892 as V
from test_pc_remote import setUpModule, tearDownModule   # noqa: F401 — 昇格していない前提で回す

S1, S3 = S.S1, S.S3
FAST = S.FAST
BOX = V.NAMED_BOX
# 本物の claude 2.1.353 の画面（/model sonnet の後・色の印を除いた形）
SWITCH = ("▔" * 60 + "  Switch model?\r\n  Your next response will be slower and use more tokens\r\n"
          "  This conversation is cached for the current model. Switching to Sonnet 5.5 means the full history gets re-read.\r\n"
          "  ❯ 1. Yes, switch to Sonnet 5.5\r\n    2. No, go back\r\n  enter to confirm · esc to cancel\r\n")
DONE_YES = "❯ /model sonnet   ⎿  Set model to Sonnet 5.5 and saved as your default for new sessions\r\n" + BOX
DONE_NO = "❯ /model sonnet   ⎿  Kept model as Opus 5.5\r\n" + BOX
PERM = "  Bash command\r\n    rm x\r\n  Do you want to proceed?\r\n  ❯ 1. Yes\r\n    2. No\r\n  Esc to cancel\r\n"
PERM_NOMARK_BEFORE_BOX = "  Do you want to proceed?\r\n  ❯ 1. Yes\r\n  2. No\r\n"
INFO = "  Help\r\n  Shortcuts and commands are listed here.\r\n  esc to close\r\n"
HELP_NOHINT = "  Help\r\n  Shortcuts and commands are listed here.\r\n  press q to close\r\n"   # 閉じ方の字（esc to …）が見えない知らない画面
THEME = "  Pick a theme\r\n  ❯ 1. Dark\r\n    2. Light\r\n  esc to cancel\r\n"   # 許可の字を持たない知らない選び肢の画面
TRUST = "  Trust this folder?\r\n  ❯ 1. Yes, proceed\r\n    2. No, exit\r\n  esc to cancel\r\n"


def fast_dlg(case):
    old = pr.CLI_DLG_MIN_S, pr.CLI_DLG_QUIET_S, pr.CLI_DLG_MAX_S, pr.CLI_DLG_CONFIRM_S
    pr.CLI_DLG_MIN_S, pr.CLI_DLG_QUIET_S, pr.CLI_DLG_MAX_S, pr.CLI_DLG_CONFIRM_S = 0.05, 0.03, 0.6, 1.0
    case.addCleanup(lambda: (setattr(pr, "CLI_DLG_MIN_S", old[0]), setattr(pr, "CLI_DLG_QUIET_S", old[1]),
                             setattr(pr, "CLI_DLG_MAX_S", old[2]), setattr(pr, "CLI_DLG_CONFIRM_S", old[3])))


class DialogAttach(S.FakeAttach):
    """偽の claude attach（確かめの画面つき）: 入力欄を出し、「/model …」の Enter で dialog の画面を出す。画面が出ている間の Enter＝「はい」・Esc＝「戻る」の画面を出す。
    start_open なら始めから dialog の画面（入力欄の印は無い）。"""

    def __init__(self, dialog=SWITCH, start_open=False, on_esc=None, on_yes=None, yes=DONE_YES, no=DONE_NO, **kw):
        super().__init__(silent=True, **kw)
        self.dialog, self.yes, self.no, self.on_esc, self.on_yes = dialog, yes, no, on_esc, on_yes
        self.open = start_open
        self.typed = b""
        self.keys = []   # 画面が出ている間に打ったキー（Enter は "enter"・Esc は "esc"）
        self.q.put((dialog if start_open else BOX).encode("utf-8"))

    def write(self, data):
        super().write(data)
        d = bytes(data)
        if d == b"\r":
            if self.open:
                self.keys.append("enter")
                self.open = False
                self.q.put(self.yes.encode("utf-8"))
                if self.on_yes:
                    self.on_yes()
            else:
                typed, self.typed = self.typed, b""
                if typed.startswith(b"/model") and self.dialog:
                    self.open = True
                    self.q.put(self.dialog.encode("utf-8"))
                else:
                    self.q.put(b"done\r\n" + BOX.encode("utf-8"))
        elif d == b"\x1b":
            if self.open:
                self.keys.append("esc")
                self.open = False
                self.q.put(self.no.encode("utf-8"))
                if self.on_esc:
                    self.on_esc()
        elif d not in (b"\x1a",):
            self.typed += d


class WaitingForTest(unittest.TestCase):
    """① waitingFor を読む。"""

    def info(self, **kw):
        base = {"kind": "background", "busy": False, "blocked": False, "state": "done", "status": "waiting", "waiting_for": None}
        base.update(kw)
        return base

    def test_parse_running_keeps_waiting_for(self):
        raw = [{"kind": "background", "sessionId": S1, "name": "x", "status": "waiting", "waitingFor": "dialog open", "state": "done"},
               {"kind": "background", "sessionId": S3, "name": "y", "status": "idle", "state": "done"},
               {"kind": "interactive", "sessionId": "55555555-0000-4000-8000-000000000005", "name": "z", "status": "waiting", "waitingFor": 5}]
        r = pr.CliAllCards.parse_running(raw)
        self.assertEqual(r[S1]["waiting_for"], "dialog open")
        self.assertIsNone(r[S3]["waiting_for"])
        self.assertIsNone(r["55555555-0000-4000-8000-000000000005"]["waiting_for"], "字でない値は無い扱い")

    def test_state_words(self):
        say = pr.cli_say_state
        self.assertEqual(say(True, self.info(waiting_for="dialog open")), "dialog", "12/21 の実機: state done・status waiting・waitingFor dialog open")
        self.assertEqual(say(True, self.info(waiting_for="dialog open", state="blocked", blocked=True)), "dialog", "blocked でも同じ")
        for wf in ("sandbox request", "goal proposal", "elicitation_url_dialog", "agent_needs_input", "something new"):
            self.assertEqual(say(True, self.info(waiting_for=wf)), "pcwait", wf)
        self.assertEqual(say(True, self.info(waiting_for="input needed", state="blocked", blocked=True)), "noadd", "許可・問いの答え待ちは今まで通り")
        self.assertEqual(say(True, self.info(waiting_for="input needed")), "unknown", "state が done の input needed は今まで通り（知らない様子）")
        self.assertEqual(say(True, self.info()), "unknown", "waitingFor を言わない古い claude の waiting は今まで通り")
        self.assertIsNone(say(True, self.info(status="idle", waiting_for="dialog open")), "status が waiting でなければ読まない")
        self.assertEqual(say(True, self.info(waiting_for="dialog open"), qb=True), "dialog", "考え中も送る型でも開いた画面へは送らない")


class KindTest(unittest.TestCase):
    """画面の読み分け（cli_dlg_kind）。"""

    def kind(self, text, whole=False):
        return pr.cli_dlg_kind(pr.cli_say_plain(text.encode("utf-8") if isinstance(text, str) else text), whole)

    def test_switch_model(self):
        k, name = self.kind(SWITCH)
        self.assertEqual((k, name), ("model", "Sonnet 5.5"))
        self.assertTrue(pr.cli_dlg_match(("model", "sonnet"), name))
        self.assertFalse(pr.cli_dlg_match(("model", "haiku"), name), "頼んだ名前が確かめの画面の名前に無い")
        self.assertFalse(pr.cli_dlg_match(("effort", "low"), name), "モデルの替え以外では「はい」を選ばない")
        self.assertFalse(pr.cli_dlg_match(None, name))
        self.assertEqual(self.kind(BOX + SWITCH)[0], "model", "入力欄の後ろに出た確かめの画面")
        self.assertEqual(self.kind(SWITCH + BOX), ("none", None), "閉じて入力欄に戻った")

    def test_not_a_confirmed_model_dialog(self):
        no_yes = SWITCH.replace("❯ 1. Yes, switch to Sonnet 5.5", "  1. Yes, switch to Sonnet 5.5").replace("    2. No, go back", "❯ 2. No, go back")
        self.assertEqual(self.kind(no_yes)[0], "choice", "❯ が「はい」にない（Enter が「いいえ」になる）画面は触らない")
        self.assertEqual(self.kind(SWITCH.replace("2. No, go back", "2. Never"))[0], "choice", "形が違う確かめの画面は触らない")
        self.assertEqual(self.kind(SWITCH.replace("Switch model?", "Switch plan?"))[0], "ask", "「❯ 1. Yes」は許可の字＝どちらにしても触らない")

    def test_ask_choice_none_other(self):
        self.assertEqual(self.kind(BOX + PERM)[0], "ask", "許可の画面")
        self.assertEqual(self.kind(BOX + V.CHOICE)[0], "ask", "選ぶ画面（enter to select）は問い")
        self.assertEqual(self.kind(TRUST)[0], "ask", "「❯ 1. Yes」の許可の字（CLI_SAY_ASK_RE）も触らない")
        self.assertEqual(self.kind(THEME)[0], "choice")
        self.assertEqual(self.kind(BOX), ("none", None))
        self.assertEqual(self.kind(BOX + "⏵⏵ auto mode on\r\n"), ("none", None))
        self.assertEqual(self.kind(INFO, whole=True), ("other", None), "入力欄の印も選び肢も無い画面（全部を読んだ時だけ）")
        self.assertEqual(self.kind(INFO, whole=False), ("none", None), "押した後の差分には入力欄が無くて当たり前")
        self.assertEqual(self.kind(INFO + BOX, whole=True), ("none", None))
        self.assertEqual(self.kind(HELP_NOHINT, whole=True), ("choice", None), "閉じ方の字が見えない知らない画面は Esc で閉じない")

    def test_permission_text_wins_over_a_missing_choice_mark(self):
        """許可の字があれば、選び肢の印（❯ 1.・esc to cancel）が欠けた画面でも ask（Esc が「断る」の答えにならない）。"""
        for screen in ("  Bash command\r\n    rm x\r\n  Do you want to proceed?\r\n",
                       "  Do you want to make this edit to a.py?\r\n",
                       "  Yes, allow once\r\n  ❯ 1. Yes\r\n"):
            for whole in (False, True):
                with self.subTest(screen[:24], whole=whole):
                    self.assertEqual(self.kind(screen, whole)[0], "ask")
                    self.assertEqual(self.kind(BOX + screen, whole)[0], "ask")
        self.assertEqual(self.kind(PERM_NOMARK_BEFORE_BOX + BOX)[0], "none", "古い許可の字が入力欄の前に残っていても、入力欄に戻っていれば none")


    def test_only_the_last_screen_is_read(self):
        """履歴に古い確かめの画面（Switch model?）の写しが残っていても、今の画面だけを照らす（画面消去より後ろ・後ろの CLI_SAY_ROWS 行）。"""
        filler = "".join("  line %d\r\n" % i for i in range(pr.CLI_SAY_ROWS + 20))
        for name, data in (("行数", SWITCH + filler + INFO), ("画面消去", SWITCH + "\x1b[2J\x1b[H" + INFO), ("リセット", SWITCH + "\x1bc" + INFO)):
            with self.subTest(name):
                shown = pr.cli_dlg_screen(data.encode("utf-8"))
                self.assertNotIn("Switch model?", shown)
                self.assertEqual(pr.cli_dlg_kind(shown, whole=True)[0], "other")
        self.assertEqual(pr.cli_dlg_kind(pr.cli_dlg_screen((filler + SWITCH).encode("utf-8")), whole=True), ("model", "Sonnet 5.5"), "今の画面なら読める")
        self.assertEqual(pr.cli_dlg_screen("a\r\nb\r\nc", rows=2), "b\nc")


class SendWantTest(unittest.TestCase):
    """② CliSay.send の want＝打った替えの後に確かめの画面を片付ける。"""

    def setUp(self):
        fast_dlg(self)
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        self.path = os.path.join(self.dir.name, S1 + ".jsonl")
        with open(self.path, "w", encoding="utf-8") as f:
            f.write("{}\n")

    def run_send(self, fake, text="/model sonnet", want=("model", "sonnet"), gate=None):
        cs = pr.CliSay(opener=lambda sid, cols, rows: fake, which=lambda k: "C:/x/claude.exe", **FAST)
        self.assertTrue(cs.take(S1))
        word = cs.send(S1, text, self.path, gate=gate, want=want)
        S.settle(cs)
        return word

    def test_yes_for_the_requested_change(self):
        fake = DialogAttach(path=self.path)
        self.assertEqual(self.run_send(fake), "ok")
        self.assertEqual(fake.keys, ["enter"], "頼んだ替えの確かめの画面は「はい」（Enter）を 1 回だけ選ぶ")
        self.assertNotIn(b"\x1b", fake.writes, "Esc は打たない")

    def test_no_dialog_is_plain_ok(self):
        fake = DialogAttach(path=self.path, dialog=None)
        self.assertEqual(self.run_send(fake), "ok")
        self.assertEqual(fake.keys, [])
        self.assertEqual([w for w in fake.writes if w not in (b"\r", b"\x1a")], [b"/model sonnet"])

    def test_effort_without_dialog_keeps_the_old_flow(self):
        fake = DialogAttach(path=self.path)
        self.assertEqual(self.run_send(fake, "/effort low", ("effort", "low")), "ok")
        self.assertEqual(fake.keys, [], "/effort は確かめの画面が無い")

    def test_plain_say_without_want_is_not_touched(self):
        """利用者の文（want 無し）の送りは今まで通り＝Enter の後に何も読まない・押さない。"""
        fake = DialogAttach(path=self.path)
        self.assertEqual(self.run_send(fake, "/model sonnet", want=None), "ok")
        self.assertEqual(fake.keys, [])
        self.assertTrue(fake.open, "画面は開いたまま（文の送りは片付けない）")

    def test_dialog_that_does_not_match_is_closed_with_one_esc(self):
        fake = DialogAttach(path=self.path)
        self.assertEqual(self.run_send(fake, want=("model", "haiku")), "dlgclosed", "頼んだ替えと合わない＝Esc で閉じて元のまま")
        self.assertEqual(fake.keys, ["esc"], "Esc は 1 回だけ（2 回で巻き戻しの画面が出る）")

    def test_effort_change_never_says_yes(self):
        fake = DialogAttach(path=self.path, dialog=SWITCH.replace("/model", "/model"))
        fake.typed = b""
        self.assertEqual(self.run_send(fake, "/model sonnet", want=("effort", "low")), "dlgclosed")
        self.assertEqual(fake.keys, ["esc"])

    def test_unknown_choice_screen_is_left_alone(self):
        fake = DialogAttach(path=self.path, dialog=THEME)
        self.assertEqual(self.run_send(fake), "dialog", "知らない選び肢の画面は押さずに語で返す")
        self.assertEqual(fake.keys, [])

    def test_old_switch_model_in_the_history_is_not_said_yes_to(self):
        """今の画面が知らない選び肢で、後ろに古い Switch model? の写しが続く出力でも、「はい」（Enter）は選ばない。"""
        filler = "".join("  line %d\r\n" % i for i in range(pr.CLI_SAY_ROWS + 5))
        fake = DialogAttach(path=self.path, dialog=SWITCH + filler + THEME)
        self.assertEqual(self.run_send(fake), "dialog")
        self.assertEqual(fake.keys, [], "古い写しの Switch model? に Enter を打たない")

    def test_gate_is_asked_again_before_enter_and_esc(self):
        """Switch model? へ Enter・Esc を打つ前に gate（止めるスイッチ）を引き直す＝strict に替わっていれば打たない。"""
        for want, label in ((("model", "sonnet"), "Enter"), (("model", "haiku"), "Esc")):
            with self.subTest(label):
                fake = DialogAttach(path=self.path)
                calls = []

                def gate():
                    calls.append(1)
                    return "stop" if len(calls) > 2 else None   # 打つ前の 2 回は通り、確かめの画面の前に strict になった
                self.assertEqual(self.run_send(fake, want=want, gate=gate), "stop")
                self.assertEqual(fake.keys, [], "止めるスイッチが入った後は Enter も Esc も打たない")
        fake = DialogAttach(path=self.path)
        calls = []
        self.assertEqual(self.run_send(fake, gate=lambda: calls.append(1) or ("dialog" if len(calls) > 2 else None)), "ok",
                         "開いた画面（dialog）は確かめの画面そのもの＝そのまま進む")
        self.assertEqual(fake.keys, ["enter"])

    def test_permission_screen_is_left_alone(self):
        fake = DialogAttach(path=self.path, dialog=PERM)
        self.assertEqual(self.run_send(fake), "noadd")
        self.assertEqual(fake.keys, [], "許可・問いへは絶対に打たない")

    def test_enter_that_does_not_return_to_the_box(self):
        """「はい」を選んだが入力欄に戻らない（別の画面が続いた）＝済んだとは言わない。"""
        fake = DialogAttach(path=self.path, yes="  Another dialog\r\n")
        self.assertEqual(self.run_send(fake), "dialog")
        self.assertEqual(fake.keys, ["enter"])

    def test_esc_that_does_not_close(self):
        fake = DialogAttach(path=self.path, no="  Still here\r\n")
        self.assertEqual(self.run_send(fake, want=("model", "haiku")), "dialog")
        self.assertEqual(fake.keys, ["esc"], "もう 1 回は押さない")

    def test_cycle_stops_on_a_dialog(self):
        """Shift+Tab を押したら選び肢の画面が出た＝型の印は読めない・許可・問いなら触らず noadd・知らない選び肢は dialog。"""
        class Cyc(V.ModeAttach):
            def write(self, data):
                S.FakeAttach.write(self, data)
                if data == pr.CLI_MODE_KEY:
                    self.q.put(self.screen.encode("utf-8"))
        for screen, word in ((PERM, "noadd"), (THEME, "dialog"), ("  Enable auto mode?\r\n  ❯ 1. Yes\r\n    2. No\r\n  esc to cancel\r\n", "noadd")):
            with self.subTest(word):
                fake = Cyc(mode="ask")
                fake.screen = screen
                cs = pr.CliSay(opener=lambda sid, cols, rows: fake, which=lambda k: "C:/x/claude.exe", **FAST)
                old = pr.CLI_MODE_WAIT_S
                pr.CLI_MODE_WAIT_S = 0.2
                self.addCleanup(lambda: setattr(pr, "CLI_MODE_WAIT_S", old))
                self.assertTrue(cs.take(S1))
                self.assertEqual(cs.cycle(S1, "plan"), word)
                self.assertEqual(fake.writes.count(pr.CLI_MODE_KEY), 1, "押したのは 1 回だけ")
                self.assertNotIn(b"\x1b", fake.writes)


    def test_cycle_dialog_that_appears_while_settling(self):
        """型の印を読んだ後、静まるのを待つ間に選び肢の画面が出た＝もう一度見て語で返す（error にしない）。"""
        class Late(V.ModeAttach):
            def write(self, data):
                S.FakeAttach.write(self, data)
                if data == pr.CLI_MODE_KEY:
                    self.mode = "plan"
                    self.q.put(("\x1b[2K" + V.FOOT["plan"] + "\r\n").encode("utf-8"))
                    threading.Timer(0.1, lambda: self.q.put(THEME.encode("utf-8"))).start()
        fake = Late(mode="ask")
        cs = pr.CliSay(opener=lambda sid, cols, rows: fake, which=lambda k: "C:/x/claude.exe", **FAST)
        old = pr.CLI_MODE_WAIT_S, pr.CLI_MODE_SETTLE_S
        pr.CLI_MODE_WAIT_S, pr.CLI_MODE_SETTLE_S = 0.5, 0.4
        self.addCleanup(lambda: (setattr(pr, "CLI_MODE_WAIT_S", old[0]), setattr(pr, "CLI_MODE_SETTLE_S", old[1])))
        self.assertTrue(cs.take(S1))
        self.assertEqual(cs.cycle(S1, "auto"), "dialog")
        self.assertNotIn(b"\x1b", fake.writes, "知らない選び肢には打たない")


class CloseDialogTest(unittest.TestCase):
    """③ CliSay.close_dialog（clidlg の中身）。"""

    def setUp(self):
        fast_dlg(self)

    def close(self, fake):
        cs = pr.CliSay(opener=lambda sid, cols, rows: fake, which=lambda k: "C:/x/claude.exe", **FAST)
        self.assertTrue(cs.take(S1))
        word = cs.close_dialog(S1)
        self.assertFalse(cs.busy(S1), "終わりに印を戻す")
        return word

    def test_model_dialog_is_closed_with_one_esc(self):
        fake = DialogAttach(start_open=True)
        self.assertEqual(self.close(fake), "ok")
        self.assertEqual(fake.keys, ["esc"], "Switch model? は Esc（取り消し）で閉じる・「はい」は選ばない")
        self.assertTrue(fake.killed and fake.closed)

    def test_other_screen_is_closed(self):
        fake = DialogAttach(dialog=INFO, start_open=True)
        self.assertEqual(self.close(fake), "ok")
        self.assertEqual(fake.keys, ["esc"])

    def test_permission_question_and_unknown_choice_are_not_touched(self):
        for screen in (PERM, V.CHOICE, TRUST, THEME, HELP_NOHINT):
            with self.subTest(screen[:20]):
                fake = DialogAttach(dialog=screen, start_open=True)
                self.assertEqual(self.close(fake), "pcwait")
                self.assertEqual(fake.keys, [], "許可・問い・知らない選び肢へは打たない")
                self.assertNotIn(b"\x1b", fake.writes)

    def test_nothing_open(self):
        fake = DialogAttach()   # 入力欄が見えている
        self.assertEqual(self.close(fake), "nodlg")
        self.assertEqual(fake.keys, [])
        self.assertNotIn(b"\x1b", fake.writes)

    def test_not_confirmed_when_the_box_does_not_return(self):
        fake = DialogAttach(start_open=True, no="  Still here\r\n")
        self.assertEqual(self.close(fake), "slow")
        self.assertEqual(fake.keys, ["esc"], "Esc は 1 回だけ")

    def test_a_screen_a_person_has_open_is_not_taken(self):
        """人が PC で attach している会話は、attach を奪わず（Esc がその人の画面を閉じない）pcterm にして打たない。"""
        fake = DialogAttach(start_open=True)
        opened = []
        cs = pr.CliSay(opener=lambda sid, cols, rows: opened.append(sid) or fake, which=lambda k: "C:/x/claude.exe", watched=lambda sid: True, **FAST)
        self.assertTrue(cs.take(S1))
        self.assertEqual(cs.close_dialog(S1), "pcterm")
        self.assertEqual(opened, [], "attach を開かない")
        self.assertEqual(fake.keys, [])
        self.assertIn(S1, cs.pcterm_ids())
        self.assertFalse(cs.busy(S1))
        # 誰も attach していなければ今まで通り閉じる
        fake = DialogAttach(start_open=True)
        cs = pr.CliSay(opener=lambda sid, cols, rows: fake, which=lambda k: "C:/x/claude.exe", watched=lambda sid: False, **FAST)
        self.assertTrue(cs.take(S1))
        self.assertEqual(cs.close_dialog(S1), "ok")
        self.assertEqual(fake.keys, ["esc"])

    def test_permission_text_without_choice_marks_is_not_closed(self):
        """許可の字があるが選び肢の印が欠けた画面は Esc で閉じない（Esc が「断る」の答えになる）。"""
        for screen in ("  Bash command\r\n    rm x\r\n  Do you want to proceed?\r\n", "  Do you want to make this edit to a.py?\r\n"):
            with self.subTest(screen[:20]):
                fake = DialogAttach(dialog=screen, start_open=True)
                self.assertEqual(self.close(fake), "pcwait")
                self.assertEqual(fake.keys, [])
                self.assertNotIn(b"\x1b", fake.writes)

    def test_no_screen_is_not_pressed(self):
        fake = S.FakeAttach(silent=True)
        cs = pr.CliSay(opener=lambda sid, cols, rows: fake, which=lambda k: "C:/x/claude.exe", **dict(FAST, show_s=0.3))
        self.assertTrue(cs.take(S1))
        self.assertEqual(cs.close_dialog(S1), "slow")
        self.assertNotIn(b"\x1b", fake.writes)

    def test_other_windows_and_missing_claude(self):
        fake = DialogAttach(start_open=True)
        cs = pr.CliSay(opener=lambda sid, cols, rows: fake, which=lambda k: None, **FAST)
        self.assertTrue(cs.take(S1))
        self.assertEqual(cs.close_dialog(S1), "error", "claude が無い（none は『閉じる画面が無い』と取り違える語＝使わない）")
        cs = pr.CliSay(opener=lambda sid, cols, rows: fake, which=lambda k: "C:/x/claude.exe", **FAST)
        cs.mark_pcterm(S1, "試験")
        self.assertTrue(cs.take(S1))
        self.assertEqual(cs.close_dialog(S1), "pcterm")
        self.assertEqual(fake.keys, [])


class SrvqWhyTest(unittest.TestCase):
    def test_finish_keeps_the_new_whys_and_retry_now(self):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)

        class Clock:
            m = 100.0
        q = pr.SrvQueue(os.path.join(d.name, "srvq.json"), clock=lambda: 1000.0, mono=lambda: Clock.m)
        lid = "local_" + S1
        for word in ("dialog", "pcwait"):
            iid = q.add(lid, "x7pro", "文", back=False, route="wifi")
            it = q.take(lid)
            self.assertEqual(q.finish(it["id"], word), "wait", "待ちへ戻す")
            self.assertEqual(q.get(iid)["why"], word)
            self.assertEqual(pr.srvq_line(lid, q.get(iid)).split(" ")[5], word, "q の行の why に出る")
            q.drop(iid)
        q.add(lid, "x7pro", "文", back=False, route="wifi")
        it = q.take(lid)
        q.finish(it["id"], "dialog")
        q.defer(lid, pr.SRVQ_DLG_RETRY_S - pr.SRVQ_RETRY_S)
        self.assertEqual(q.ready(), [])
        q.retry_now(lid)
        self.assertEqual(q.ready(), [lid], "閉じた・PC で閉じた＝待たずに次の見回りで送る")

    def test_tick_defers_dialog_and_pcwait(self):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)

        class Clock:
            m = 100.0
        q = pr.SrvQueue(os.path.join(d.name, "srvq.json"), clock=lambda: 1000.0, mono=lambda: Clock.m)
        lid = "local_" + S1
        q.add(lid, "x7pro", "文", back=False, route="wifi")
        fake = types.SimpleNamespace(srvq=q, _tl=threading.local(), words=["dialog"], _srvq_purge=lambda: None)
        fake._srvq_send = lambda it: fake.words[0]
        old = pr.SRVQ_RETRY_S
        pr.SRVQ_RETRY_S = 5.0
        self.addCleanup(lambda: setattr(pr, "SRVQ_RETRY_S", old))
        pr.Server._srvq_tick(fake)
        Clock.m += 6
        self.assertEqual(q.ready(), [], "画面が開いている間は 6 秒では確かめ直さない（毎回 claude agents を起こさない）")
        Clock.m += pr.SRVQ_DLG_RETRY_S
        self.assertEqual(q.ready(), [lid])


class DlgServerTest(S.CliSayServerTest):
    """サーバー: 印 b・預かりの why・clidlg・モデルの替え・起こし直せない訳。受け継いだ試験は回さない（load_tests）。"""

    def setUp(self):
        super().setUp()
        fast_dlg(self)

    def attach(self, **kw):
        def opener(sid, cols, rows):
            f = DialogAttach(path=self.p1, **kw)
            self.fakes.append(f)
            return f
        self.srv.clisay.opener = opener

    def cmset2(self, c, lid, m, e):
        c.conv = []
        self.assertTrue(c.send("cmset2 %s %s %s" % (lid, m, e)).startswith("ok "))
        return self.until(c, lambda x: x.startswith("cmsaid %s " % lid), sec=15).split(" ")[2]

    def cards_now(self):
        """今の claude agents --json で一覧のカードを作り直す（status は覚えを替え、live は次の見直しでカードにする）。"""
        self.srv.cliall.status(S1)
        return {c["lid"]: c for c in self.srv.cliall.live()}

    def announce(self, c, on=1):
        """この接続は新しい訳の語（dialog・pcwait・dlgclosed・nodir・running）を読む（clidlg 1）。言わない接続へは今までの語に写す。"""
        c.conv = []
        self.assertTrue(c.send("clidlg %d" % on).startswith("ok "))

    def clidlg(self, c, lid=None):
        lid = lid or self.lid
        c.conv = []
        self.assertTrue(c.send("clidlg %s close" % lid).startswith("ok "))
        return self.until(c, lambda x: x.startswith("cli did %s dlg " % lid), sec=15).split(" ")[4]

    def test_caps_and_args(self):
        self.assertIn(" clidlg", self.srv.caps())
        self.assertNotIn(" clidlg", self.srv.caps(route="ble"))
        self.assertEqual(pr.check_args("clidlg", [self.lid, "close"]), (self.lid,))
        for bad in ([], [self.lid], [self.lid, "open"], ["x", "close"], [self.lid, "close", "x"]):
            with self.assertRaises(pr.Bad):
                pr.check_args("clidlg", bad)

    def test_dialog_session_keeps_the_input_and_says_why(self):
        """開いた画面の会話は印 b を残す（送ると預かり・端末が訳を出す）。送る前に画面を開いたまま打たない。"""
        self.set_state(status="waiting", waitingFor="dialog open", state="done")
        card = self.cards_now()[self.lid]
        self.assertTrue(card["say"] and card["sw"] == "dialog")
        self.assertFalse(card["ask"], "許可待ちではない")
        self.set_state(status="waiting", waitingFor="sandbox request", state="blocked")
        card = self.cards_now()[self.lid]
        self.assertEqual(card["sw"], "pcwait")
        self.assertFalse(card["say"], "最後の査読（3）: PC で答えが要る画面は許可・問いの答え待ちと同じ扱い＝印 b を付けない")
        self.assertTrue(card["ask"], "答え待ちの知らせを出す")
        self.set_state(status="waiting", waitingFor="sandbox request", state="done")
        card = self.cards_now()[self.lid]
        self.assertTrue(card["ask"] and card["sw"] == "pcwait", "blocked でなくても知らせが出る")
        self.set_state(status="waiting", waitingFor="input needed", state="blocked")
        card = self.cards_now()[self.lid]
        self.assertFalse(card["say"], "許可・問いの答え待ちは今まで通り印 b を外す")
        self.assertTrue(card["ask"])
        self.assertEqual(card["sw"], "noadd")
        self.set_state(status="waiting", state="done")
        self.state[0].pop("waitingFor", None)
        self.agents_out = json.dumps(self.state).encode()
        card = self.cards_now()[self.lid]
        self.assertFalse(card["say"], "waitingFor の無い古い claude の waiting は今まで通り")
        self.assertEqual(card["sw"], "unknown")

    def test_say_to_an_open_dialog_is_refused_with_the_word_and_queued_with_why(self):
        self.attach()
        self.set_state(status="waiting", waitingFor="dialog open", state="done")
        c = T.Client(self.srv.port)
        self.announce(c)
        self.assertEqual(self.csay(c, "続けて"), "dialog", "画面が開いている間は打たない（語 dialog）")
        self.assertEqual(self.fakes, [], "attach も開かない")
        self.set_state(status="waiting", waitingFor="goal proposal", state="blocked")
        self.assertEqual(self.csay(c, "続けて"), "pcwait")
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        q = pr.SrvQueue(os.path.join(d.name, "srvq.json"))
        self.srv.srvq_start(q, pump=False)
        self.assertTrue(c.send("srvq 1").startswith("ok "))
        self.set_state(status="waiting", waitingFor="dialog open", state="done")
        self.assertEqual(self.csay(c, "あとで"), "queued")
        self.srv._srvq_tick()
        got = q.snapshot()[self.lid]
        self.assertEqual((got[0]["state"], got[0]["why"]), ("wait", "dialog"), "預かりの訳に dialog が残る（端末が言い方で出す）")
        self.assertEqual(self.fakes, [])
        c.close()

    def test_unknown_state_why_survives_the_short_cut(self):
        """印 b が外れている間の近道は、訳が分かる unknown をそのまま返す（端末が言い方で出す）。noadd は今まで通り。"""
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        self.srv.srvq_start(pr.SrvQueue(os.path.join(d.name, "srvq.json")), pump=False)
        self.set_state(status="waiting", state="done")
        self.state[0].pop("waitingFor", None)
        self.agents_out = json.dumps(self.state).encode()
        self.cards_now()
        self.assertEqual(self.srv._srvq_send({"lid": self.lid, "text": "x", "route": "wifi", "back": False, "dev": "x7pro"}), "unknown")
        self.set_state(status="waiting", waitingFor="input needed", state="blocked")
        self.cards_now()
        self.assertEqual(self.srv._srvq_send({"lid": self.lid, "text": "x", "route": "wifi", "back": False, "dev": "x7pro"}), "noadd")

    def test_clidlg_closes_a_model_dialog_and_replies_ok(self):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        q = pr.SrvQueue(os.path.join(d.name, "srvq.json"))
        self.srv.srvq_start(q, pump=False)
        self.set_state(status="waiting", waitingFor="dialog open", state="done")

        def closed():   # Esc で閉じたら claude agents の様子も変わる
            self.state[0].pop("waitingFor", None)
            self.set_state(status="idle", state="done")
        self.attach(start_open=True, on_esc=closed)
        iid = q.add(self.lid, "x7pro", "預かった文", False, "wifi")
        q.finish(q.take(self.lid)["id"], "dialog")
        q.defer(self.lid, 30.0)
        c = T.Client(self.srv.port)
        self.assertEqual(self.clidlg(c), "ok")
        self.assertEqual(self.fakes[0].keys, ["esc"])
        self.assertIn(self.lid, q.ready(), "閉じたら待たずに次の見回りで預かりを送る")
        self.assertIsNotNone(q.get(iid), "預かりは消さない（送るのは見回り）")
        c.close()

    def test_clidlg_words(self):
        c = T.Client(self.srv.port)
        # 画面がもう開いていない（PC で閉じた）
        self.assertEqual(self.clidlg(c), "none")
        self.assertEqual(self.fakes, [])
        # 許可・問いなどは閉じない
        self.set_state(status="waiting", waitingFor="sandbox request", state="blocked")
        self.assertEqual(self.clidlg(c), "pcwait")
        self.assertEqual(self.fakes, [], "attach も開かない")
        # 画面が許可の画面だった（agents は dialog open と言う）＝触らない
        self.attach(dialog=PERM, start_open=True)
        self.set_state(status="waiting", waitingFor="dialog open", state="done")
        self.assertEqual(self.clidlg(c), "pcwait")
        self.assertEqual(self.fakes[0].keys, [])
        self.assertNotIn(b"\x1b", self.fakes[0].writes)
        # 裏でない会話・無い会話・止めるスイッチ
        self.assertEqual(self.clidlg(c, "local_" + S3), "gone")
        self.assertEqual(self.clidlg(c, "local_ffffffff-0000-4000-8000-00000000000f"), "gone")
        self.mode[0] = "strict"
        self.assertEqual(self.clidlg(c), "stop")
        c.close()

    def test_clidlg_does_not_close_a_blocked_dialog(self):
        """waitingFor が dialog open でも state が done でない・blocked の会話は許可・問いかもしれない＝attach もしない。"""
        self.attach(start_open=True)
        c = T.Client(self.srv.port)
        self.set_state(status="waiting", waitingFor="dialog open", state="blocked")
        self.assertEqual(self.clidlg(c), "pcwait")
        self.assertEqual(self.fakes, [], "attach も開かない")
        c.close()

    def test_clidlg_confirm_does_not_resend_when_another_wait_replaces_the_dialog(self):
        """Esc で閉じたら別の待ち（許可・問い等）に替わった＝pcwait で返し、預かりを送らせない（retry_now しない）。"""
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        q = pr.SrvQueue(os.path.join(d.name, "srvq.json"))
        self.srv.srvq_start(q, pump=False)
        self.set_state(status="waiting", waitingFor="dialog open", state="done")

        def replaced():
            self.set_state(status="waiting", waitingFor="sandbox request", state="done")
        self.attach(start_open=True, on_esc=replaced)
        q.add(self.lid, "x7pro", "預かった文", False, "wifi")
        q.finish(q.take(self.lid)["id"], "dialog")
        q.defer(self.lid, 30.0)
        c = T.Client(self.srv.port)
        self.assertEqual(self.clidlg(c), "pcwait")
        self.assertNotIn(self.lid, q.ready(), "送らせない")
        c.close()

    def test_stop_gate_does_not_send_esc_to_a_waiting_conversation(self):
        """止める直前の確かめ＝status が waiting（開いた画面・許可・問い）の会話は noadd（止めるの Esc が許しの「断る」になる）。"""
        self.set_state(status="waiting", waitingFor="dialog open", state="done")
        self.assertEqual(self.srv._cli_stop_gate(S1, self.p1)(), "noadd")
        self.set_state(status="busy", state="working", busy=True)
        self.assertIsNone(self.srv._cli_stop_gate(S1, self.p1)(), "考え中は今まで通り")

    def test_cmperm_partial_only_for_error_and_slow(self):
        """押した後に画面を語で返した（dialog・noadd）は partial にしない・error・slow は partial。"""
        for word, want in (("dialog", "dialog"), ("noadd", "noadd"), ("error", "partial"), ("slow", "partial"), ("badopt", "badopt")):
            with self.subTest(word):
                def cycle(sid, perm, gate=None, avoid=(), info=None, _w=word):
                    info["steps"], info["mode"] = 1, "plan"
                    self.srv.clisay.drop(sid)   # 本物の cycle も終わりに drop する
                    return _w
                self.srv.clisay.cycle = cycle
                self.assertTrue(self.srv.clisay.take(S1))
                with self.srv.lock:
                    self.srv.cmsaid[:] = []
                self.srv._cli_cmperm_for("x7pro", self.lid, S1, "plan", self.p1)
                self.assertEqual(self.srv.cmsaid[-1], ("x7pro", self.lid, want))
                self.assertFalse(self.srv.clisay.busy(S1))

    def test_cm_for_releases_the_conversation_when_it_fails_before_send(self):
        """send を呼ぶ前に例外が出ても、会話を busy のまま残さない。"""
        def boom(sid):
            raise RuntimeError("x")
        self.srv._cli_recent_mark = boom
        self.assertTrue(self.srv.clisay.take(S1))
        self.srv._cli_cm_for("x7pro", self.lid, S1, ["/model sonnet"], self.p1)
        self.assertFalse(self.srv.clisay.busy(S1), "drop される")
        self.assertEqual(self.srv.cmsaid[-1][2], "error")

    def test_old_terminals_get_the_old_words(self):
        """新しい語（dialog・pcwait・dlgclosed・rwhy の nodir・running）は、新しい語を読むと言った接続（clidlg 1・clidlg <会話> close）にだけ返す。
        古い端末へは dialog→unknown・pcwait→noadd・dlgclosed→error・nodir・running→ro。（同じ端末名の接続は 1 つだけ＝順に開く）"""
        self.assertEqual([pr.cli_word_old(w) for w in ("dialog", "pcwait", "dlgclosed", "noadd", "busy")], ["unknown", "noadd", "error", "noadd", "busy"])
        self.attach()
        self.set_state(status="waiting", waitingFor="dialog open", state="done")
        c = T.Client(self.srv.port)
        self.assertEqual(self.csay(c, "続けて"), "unknown", "古い端末")
        self.announce(c)
        self.assertEqual(self.csay(c, "続けて"), "dialog")
        self.announce(c, 0)
        self.assertEqual(self.csay(c, "続けて"), "unknown", "clidlg 0 で読まない接続に戻る")
        c.close()
        # 開いた画面を閉じる命令を送れる端末は、新しい語を知っている
        c = T.Client(self.srv.port)
        self.assertEqual(self.csay(c, "続けて"), "unknown")
        self.clidlg(c)   # 閉じた後の状態は問わない
        self.set_state(status="waiting", waitingFor="dialog open", state="done")
        self.assertEqual(self.csay(c, "続けて"), "dialog")
        c.close()
        # dlgclosed（頼んだ替えと合わない確かめの画面を Esc で閉じた）
        for announce, word in ((False, "error"), (True, "dlgclosed")):
            self.set_state(status="idle", state="done")
            self.state[0].pop("waitingFor", None)
            self.agents_out = json.dumps(self.state).encode()
            self.attach(dialog=SWITCH.replace("Sonnet 5.5", "Haiku 4"))
            c = T.Client(self.srv.port)
            if announce:
                self.announce(c)
            self.assertEqual(self.cmset2(c, self.lid, "sonnet", "high"), word)
            c.close()

    def test_old_terminals_get_the_old_why_in_the_queue_lines(self):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        q = pr.SrvQueue(os.path.join(d.name, "srvq.json"))
        self.srv.srvq_start(q, pump=False)
        iid = q.add(self.lid, "x7pro", "預かった文", False, "wifi")
        for announce in (False, True):
            c = Q.client(self.srv.port)
            if announce:
                self.announce(c)
            c.conv = []
            self.assertTrue(c.send("srvq 1").startswith("ok "))
            for word, old_word in (("dialog", "unknown"), ("pcwait", "noadd")):
                q.finish(q.take(self.lid)["id"], word)
                q.defer(self.lid, 30.0)
                want = word if announce else old_word
                self.until(c, lambda x, w=want: x.startswith("q %s %s " % (self.lid, iid)) and x.split(" ")[5] == w, sec=8)
            c.close()

    def test_running_of_a_stopped_conversation_is_not_queued(self):
        """止まっていて起こし直せない会話の running（記録が今書かれている）は預からない（24 時間待たせない）＝訳だけ。"""
        recent = "cccccccc-0000-4000-8000-00000000000c"
        self.put(recent, [T.conv_line("user", "今書かれた会話の発言", entrypoint="cli", cwd="C:\\w"), T.conv_line(text="答えです長めにしておきます")], age=2)
        self.srv.cliall.days = 7
        self.srv.cliall.live()
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        self.srv.srvq_start(pr.SrvQueue(os.path.join(d.name, "srvq.json")), pump=False)
        c = T.Client(self.srv.port)
        self.announce(c)
        self.assertTrue(c.send("srvq 1").startswith("ok "))
        self.assertEqual(self.csay(c, "続けて", "local_" + recent), "running", "queued にならない")
        self.assertEqual(self.srv.srvq.counts()[0], 0)
        c.close()

    def test_clidlg_slow_when_the_dialog_stays(self):
        self.set_state(status="waiting", waitingFor="dialog open", state="done")
        self.attach(start_open=True)   # Esc で閉じるが agents の様子は変わらない
        c = T.Client(self.srv.port)
        self.assertEqual(self.clidlg(c), "slow", "agents の waitingFor が消えない＝閉じたと言わない")
        c.close()

    def test_cmset2_says_yes_to_the_switch_model_dialog(self):
        self.attach()
        c = T.Client(self.srv.port)
        self.assertEqual(self.cmset2(c, self.lid, "sonnet", "high"), "ok")
        self.assertEqual(self.fakes[0].keys, ["enter"], "確かめの画面は「はい」・/effort には出ない")
        self.assertEqual([w for f in self.fakes for w in f.writes if w not in (b"\r", b"\x1a")], [b"/model sonnet", b"/effort high"])
        c.close()

    def test_cmset2_stops_on_an_unexpected_dialog(self):
        self.attach(dialog=PERM)
        c = T.Client(self.srv.port)
        self.assertEqual(self.cmset2(c, self.lid, "sonnet", "high"), "noadd")
        self.assertEqual([w for f in self.fakes for w in f.writes if w not in (b"\r", b"\x1a")], [b"/model sonnet"], "続きの /effort は打たない")
        self.assertEqual(self.fakes[0].keys, [])
        c.close()

    def test_stopped_conversation_that_cannot_be_woken_says_why(self):
        """A4: 起こし直せない止まった会話の訳を語で返す（作業フォルダが記録に無い＝nodir・記録が今書かれている＝running）。"""
        no_cwd = "bbbbbbbb-0000-4000-8000-00000000000b"
        recent = "cccccccc-0000-4000-8000-00000000000c"
        woken = "dddddddd-0000-4000-8000-00000000000d"
        self.put(no_cwd, [T.conv_line("user", "止まった会話の最初の発言", entrypoint="cli"), T.conv_line(text="答えです長めにしておきます")], age=3600)
        self.put(recent, [T.conv_line("user", "今書かれた会話の発言", entrypoint="cli", cwd="C:\\w"), T.conv_line(text="答えです長めにしておきます")], age=2)
        self.put(woken, [T.conv_line("user", "起こせる会話の発言", entrypoint="cli", cwd="C:\\w"), T.conv_line(text="答えです長めにしておきます")], age=3600)
        self.srv.cliall.days = 7
        cards = {c["lid"]: c for c in self.srv.cliall.live()}
        self.assertEqual(cards["local_" + no_cwd]["rwhy"], "nodir")
        self.assertEqual(cards["local_" + recent]["rwhy"], "running")
        self.assertEqual(cards["local_" + woken]["rwhy"], "", "起こし直せる会話は訳が空")
        self.assertEqual(cards[self.lid]["rwhy"], "", "動いている会話も空")
        c = T.Client(self.srv.port)
        self.announce(c)
        self.assertEqual(self.csay(c, "続けて", "local_" + no_cwd), "nodir")
        self.assertEqual(self.csay(c, "続けて", "local_" + recent), "running")
        old = T.Client(self.srv.port)   # 新しい語を言わない古い端末へは今までの語（ro）
        self.assertEqual(self.csay(old, "続けて", "local_" + no_cwd), "ro")
        self.assertEqual(self.csay(old, "続けて", "local_" + recent), "ro")
        c.close()
        old.close()


def load_tests(loader, tests, pattern):
    """DlgServerTest は親の setUp を借りるだけ（受け継いだ試験は元のファイルで回す）。"""
    suite = unittest.TestSuite()
    for cls in (WaitingForTest, KindTest, SendWantTest, CloseDialogTest, SrvqWhyTest, DlgServerTest):
        names = [n for n in loader.getTestCaseNames(cls) if cls is not DlgServerTest or n in cls.__dict__]
        suite.addTests(cls(n) for n in names)
    return suite


if __name__ == "__main__":
    unittest.main()
