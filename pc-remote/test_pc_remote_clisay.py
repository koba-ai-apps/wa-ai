"""以前の試験: ① 一覧の CLI の会話は既定で動いている物だけ・接続ごとに「cliall <日数>」で選ぶ（caps cliallsel・config の cli_all_days）
② CLI の会話（claude --bg の裏の会話）へ csay で送る（caps clisay・見えない ConPTY で claude attach → 字 → Enter → Ctrl+Z）。
本物の claude・端末は使わない（偽の opener・偽の claude agents --json）。test_pc_remote.py・test_pc_remote_cliall.py の道具を借りる。"""
import json
import os
import queue
import threading
import time
import types
import unittest

import pc_remote as pr
import test_pc_remote as T
import test_pc_remote_cliall as C
from test_pc_remote import setUpModule, tearDownModule   # noqa: F401 — 昇格していない前提で回す（以前の固定）

S1, S2, S3 = C.S1, C.S2, C.S3
FAST = dict(min_s=0.05, quiet_s=0.05, gap_s=0.05, confirm_s=0.5, show_s=1.0, sweep_s=0.1)


def settle(cs, sid=S1, sec=8.0):
    """ok の後は裏のスレッドが記録の伸びを見てから閉じる（閉じ終わるまで busy）＝終わるのを待つ。"""
    end = time.time() + sec
    while cs.busy(sid) and time.time() < end:
        time.sleep(0.02)
    return not cs.busy(sid)


class FakeAttach:
    """偽の claude attach（ConPTY の子の形: read・write・kill・close）。画面を 1 回出し、Enter で記録を伸ばし、Ctrl+Z で終わる。"""

    def __init__(self, screen=b"\x1b[2J> ", path=None, grow=True, end_at_start=False, silent=False, on_text=None, ends_on_kill=True):
        self.q = queue.Queue()
        self.on_text, self.ends_on_kill = on_text, ends_on_kill
        self.writes, self.raw_writes = [], []
        self.killed = self.closed = False
        self.path, self.grow = path, grow
        if end_at_start:
            self.q.put(b"no such session")
            self.q.put(b"")
        elif not silent:
            self.q.put(screen)

    def read(self):
        return self.q.get()

    def write(self, data):
        # 字は bracketed paste（ESC[200~ … ESC[201~）で包んで届く＝writes は包みを外した字（字の試験は今まで通り）・raw_writes は届いたまま
        d = bytes(data)
        self.raw_writes.append(d)
        if d.startswith(pr.CLI_PASTE_BEGIN):
            d = d[len(pr.CLI_PASTE_BEGIN):]
        if d.endswith(pr.CLI_PASTE_END):
            d = d[:-len(pr.CLI_PASTE_END)]
        if d or not data:
            self.writes.append(d)
        if data not in (b"\r", b"\x1a") and self.on_text is not None:
            self.on_text(self)
        if data == b"\r" and self.path and self.grow:
            with open(self.path, "a", encoding="utf-8") as f:
                f.write('{"type":"user"}\n')
        if data == b"\x1a":
            self.q.put(b"")

    def kill(self):
        self.killed = True
        if self.ends_on_kill:
            self.q.put(b"")

    def close(self):
        self.closed = True


class CliSayTest(unittest.TestCase):
    def setUp(self):
        self.dir = os.path.join(os.environ.get("TEMP", "."), "pcr-clisay-%d" % os.getpid())
        os.makedirs(self.dir, exist_ok=True)
        self.path = os.path.join(self.dir, S1 + ".jsonl")
        with open(self.path, "w", encoding="utf-8") as f:
            f.write("{}\n")
        self.opened = []

    def tearDown(self):
        try:
            os.remove(self.path)
            os.rmdir(self.dir)
        except OSError:
            pass

    def say(self, fake=None, err=None, which=lambda k: "C:/x/claude.exe", **kw):
        def opener(sid, cols, rows):
            self.opened.append((sid, cols, rows))
            if err is not None:
                raise err
            return fake
        cs = pr.CliSay(opener=opener, which=which, **dict(FAST, **kw))
        return cs

    def run_send(self, cs, text="こんにちは", path=None):
        self.assertTrue(cs.take(S1))
        return cs.send(S1, text, path)

    def test_order_attach_text_enter_ctrlz(self):
        fake = FakeAttach(path=self.path)
        cs = self.say(fake)
        self.assertEqual(self.run_send(cs, "一行目\n二行目", self.path), "ok")
        self.assertEqual(self.opened, [(S1, pr.CLI_SAY_COLS, pr.CLI_SAY_ROWS)], "claude attach <番号> を 1 回だけ開く")
        self.assertTrue(settle(cs), "1.86.7: 閉じるのは裏で・閉じ終われば同じ会話へまた送れる")
        self.assertEqual(fake.writes, ["一行目\n二行目".encode("utf-8"), b"\r", b"\x1a"], "字 → Enter（別に）→ Ctrl+Z の順・改行は \\n のまま")
        self.assertTrue(fake.killed and fake.closed, "最後は閉じる（子の木ごと）")

    def test_ok_at_enter_and_confirm_in_log(self):
        """Enter を送れた所で ok（記録の伸びを待たない）。伸びなければ返した後に記録へ「届いたか分からない」。"""
        logged = []
        old = pr.log
        pr.log = lambda m: logged.append(m)
        try:
            fake = FakeAttach(path=self.path, grow=False)
            cs = self.say(fake, confirm_s=1.5)
            t0 = time.time()
            self.assertEqual(self.run_send(cs, path=self.path), "ok", "記録が伸びるのを待たずに ok")
            self.assertLess(time.time() - t0, 1.0, "confirm_s を待たずに返す")
            self.assertTrue(cs.busy(S1), "閉じ終わるまでその会話へは送らない")
            self.assertNotIn(b"\x1a", fake.writes, "記録の伸びを待ってから抜ける（Enter の直後に Ctrl+Z を送らない）")
            self.assertTrue(settle(cs))
            self.assertTrue(any("届いたか分からない" in m for m in logged), logged)
            self.assertEqual(fake.writes[-1], b"\x1a")
            fake = FakeAttach()
            cs = self.say(fake)
            self.assertEqual(self.run_send(cs, path=None), "ok", "記録の道が無い時も Enter を送れたら ok")
            self.assertTrue(settle(cs))
        finally:
            pr.log = old

    def test_gone_when_attach_ends_at_once(self):
        fake = FakeAttach(end_at_start=True)
        self.assertEqual(self.run_send(self.say(fake)), "gone")
        self.assertEqual(fake.writes, [], "attach がすぐ終わった時は何も打たない（字が殻へ行かない）")

    def test_slow_when_no_screen(self):
        fake = FakeAttach(silent=True)
        self.assertEqual(self.run_send(self.say(fake, show_s=0.3)), "slow")
        self.assertNotIn("こんにちは".encode("utf-8"), fake.writes, "画面が出なければ打たない")
        self.assertTrue(fake.killed)

    def test_timeout_closes(self):
        class Stuck(FakeAttach):
            def write(self, data):
                if data == b"\r":
                    time.sleep(1.0)   # Enter で詰まる
                FakeAttach.write(self, data)
        fake = Stuck(path=self.path)
        t0 = time.time()
        self.assertEqual(self.run_send(self.say(fake, timeout=0.4, confirm_s=5), path=self.path), "slow", "持ち時間を越えたら slow")
        self.assertLess(time.time() - t0, 4)
        self.assertTrue(fake.killed)

    def test_long_text_is_chunked(self):
        fake = FakeAttach(path=self.path)
        text = "あ" * pr.SAY_MAX   # 3000 バイト＋…＝CLI_SAY_CHUNK を越える
        text = text + "い" * 1000 if len(text.encode("utf-8")) <= pr.CLI_SAY_CHUNK else text
        self.assertEqual(self.run_send(self.say(fake), text, self.path), "ok")
        body = [w for w in fake.writes if w not in (b"\r", b"\x1a")]
        self.assertGreater(len(body), 1)
        self.assertTrue(all(len(w) <= pr.CLI_SAY_CHUNK for w in body))
        self.assertEqual(b"".join(body), text.encode("utf-8"))

    def test_deelev_fail_none(self):
        self.assertEqual(self.run_send(self.say(err=pr.TermSpawnError("deelev", "integrity"))), "deelev", "普段の権限へ落とせない＝送らない")
        self.assertEqual(self.run_send(self.say(err=pr.TermSpawnError("nocon"))), "fail")
        self.assertEqual(self.run_send(self.say(err=OSError("x"))), "fail")
        cs = self.say(FakeAttach(), which=lambda k: None)
        self.assertEqual(self.run_send(cs), "none")
        self.assertEqual(len(self.opened), 3, "claude が無ければ開かない")

    def test_prompt_on_screen_before_text(self):
        """画面に許可のカード（Do you want to proceed? ❯ 1. Yes）が出ていれば何も打たずに抜ける（noadd）。"""
        fake = FakeAttach(screen="\x1b[1mDo you want to proceed?\x1b[0m\r\n\x1b[36m❯ 1. Yes\x1b[0m".encode("utf-8"))
        self.assertEqual(self.run_send(self.say(fake)), "noadd")
        self.assertEqual(fake.writes, [b"\x1a"], "字も Enter も打たない・Ctrl+Z で抜けるだけ")

    def test_prompt_appears_before_enter(self):
        """字を打った後・Enter の前に許可のカードが出た（考え中→許可待ちへ移った）＝Enter を送らない。"""
        fake = FakeAttach(path=self.path, on_text=lambda f: f.q.put("Do you want to make this edit to a.py?".encode("utf-8")))
        self.assertEqual(self.run_send(self.say(fake), "x", self.path), "noadd")
        self.assertNotIn(b"\r", fake.writes, "Enter（既定の Yes を確かめる字）は送らない")

    def test_gate_before_text_and_enter(self):
        calls = []

        def gate():
            calls.append(1)
            return None if len(calls) == 1 else "noadd"
        fake = FakeAttach(path=self.path)
        cs = self.say(fake)
        self.assertTrue(cs.take(S1))
        self.assertEqual(cs.send(S1, "x", self.path, gate=gate), "noadd", "Enter の前に引き直したら許可待ち＝送らない")
        self.assertEqual(len(calls), 2, "字の前と Enter の前に 1 回ずつ引く")
        self.assertEqual(fake.writes, [b"x", b"\x1a"])
        fake = FakeAttach(path=self.path)
        cs = self.say(fake)
        self.assertTrue(cs.take(S1))
        self.assertEqual(cs.send(S1, "x", self.path, gate=lambda: "stop"), "stop", "字の前に strict になった")
        self.assertEqual(fake.writes, [b"\x1a"])

    def test_close_waits_for_reader(self):
        """止めた後、読むスレッドが終わるまで閉じない（終わったら裏で閉じる）。"""
        fake = FakeAttach(path=self.path, ends_on_kill=False)
        fake.write = lambda data, f=fake: f.writes.append(bytes(data))   # Ctrl+Z でも終わらない子
        cs = self.say(fake)
        self.assertTrue(cs.take(S1))
        cs.send(S1, "x", None)
        end = time.time() + 6   # ok の後は裏のスレッドが閉じる（Ctrl+Z の後 3 秒待ってから止める）
        while not fake.killed and time.time() < end:
            time.sleep(0.05)
        self.assertTrue(fake.killed)
        self.assertFalse(fake.closed, "読む糸がまだ読んでいる取り手は閉じない")
        fake.q.put(b"")
        end = time.time() + 3
        while not fake.closed and time.time() < end:
            time.sleep(0.05)
        self.assertTrue(fake.closed, "読む糸が終われば閉じる")

    def until(self, fn, sec=3.0):
        end = time.time() + sec
        while not fn() and time.time() < end:
            time.sleep(0.02)
        return fn()

    def holder(self, grow=True, **kw):
        """開くたびに新しい偽の attach を返す担当。"""
        fakes = []

        def opener(sid, cols, rows):
            self.opened.append(sid)
            fakes.append(FakeAttach(path=self.path, grow=grow))
            return fakes[-1]
        return pr.CliSay(opener=opener, which=lambda k: "C:/x/claude.exe", **dict(FAST, **kw)), fakes

    def test_hold_and_reuse(self):
        """keep が真なら Enter の後も attach を持ち、次の送りで使い回す（画面待ちを省く）。確かめ（gate）は毎回 2 回ずつ。"""
        cs, fakes = self.holder(min_s=0.5, quiet_s=0.3)
        keep, calls = [True], []
        gate = lambda: calls.append(1)   # noqa: E731 — None＝進む
        self.assertTrue(cs.take(S1))
        self.assertEqual(cs.send(S1, "a", self.path, gate=gate, keep=lambda: keep[0]), "ok")
        self.assertFalse(cs.busy(S1), "持った attach は送っている最中に数えない")
        self.assertEqual(cs.held_ids(), {S1})
        self.assertTrue(cs.take(S1))
        t0 = time.time()
        self.assertEqual(cs.send(S1, "b", self.path, gate=gate, keep=lambda: keep[0]), "ok")
        self.assertLess(time.time() - t0, 0.45, "使い回しは画面待ち（min_s）をしない")
        self.assertEqual(len(fakes), 1, "attach は 1 回だけ開く")
        self.assertEqual(fakes[0].writes, [b"a", b"\r", b"b", b"\r"])
        self.assertEqual(len(calls), 4, "使い回しでも字の前と Enter の前に確かめる")
        keep[0] = False   # 見るのをやめた・接続が切れた・会話が動かない
        self.assertTrue(self.until(lambda: fakes[0].closed), "見直しで閉じる")
        self.assertEqual(fakes[0].writes[-1], b"\x1a")
        self.assertEqual(cs.held_ids(), set())
        self.assertFalse(cs.busy(S1))

    def test_hold_not_without_keep_and_limit(self):
        cs, fakes = self.holder()
        self.assertTrue(cs.take(S1))
        self.assertEqual(cs.send(S1, "a", self.path), "ok")
        self.assertEqual(cs.held_ids(), set(), "keep が無い送りは持たない（今まで通り閉じる）")
        self.assertTrue(settle(cs))
        sids = ["s%d" % i for i in range(pr.CLI_SAY_HOLD_MAX + 1)]
        for sid in sids:
            self.assertTrue(cs.take(sid))
            self.assertEqual(cs.send(sid, "a", self.path, keep=lambda: True), "ok")
            time.sleep(0.01)   # 持った順＝古い順をはっきりさせる
        self.assertEqual(len(cs.held_ids()), pr.CLI_SAY_HOLD_MAX, "持つ数は上限まで")
        # 上限を越える時は新しい送りを持ち、送らないまま一番古い物（最初の s0）から閉じる
        self.assertEqual(cs.held_ids(), set(sids[1:]), "一番古い物が外れて新しい送りが残る")
        self.assertTrue(self.until(lambda: fakes[1].closed), "外した一番古い物は閉じる")
        self.assertTrue(self.until(lambda: not cs.busy(sids[0])), "閉じ終われば同じ会話へまた送れる")
        self.assertFalse(fakes[-1].closed, "新しい送りは持ったまま")
        cs.close_all()
        self.assertEqual(cs.held_ids(), set())
        self.assertTrue(all(f.closed for f in fakes[1:]), "受け口を止める時は全部閉じる")

    def test_hold_reopens_when_ended_or_prompt(self):
        """持っている attach が終わっていた・画面の後ろに許可のカードの字が出た＝閉じて開き直す（開き直した画面で確かめ直す）。"""
        cs, fakes = self.holder()
        for i in range(3):
            self.assertTrue(cs.take(S1))
            self.assertEqual(cs.send(S1, "a", self.path, keep=lambda: True), "ok")
            if i == 0:
                fakes[0].q.put(b"")   # attach が終わった（会話が止まった）
                self.until(lambda: fakes[0].closed or cs.held_ids() == set())
            elif i == 1:
                fakes[1].q.put("Do you want to proceed?".encode("utf-8"))
                time.sleep(0.2)   # 読むスレッドが画面の後ろに入れるのを待つ
        self.assertEqual(len(fakes), 3, "終わった・許可の字が出た attach は使い回さない")
        self.assertTrue(self.until(lambda: fakes[1].closed))
        cs.close_all()

    def test_hold_reopens_after_prompt_scrolled_out(self):
        """許可のカードの字が一度でも出たら、画面の後ろから流れ出ても使い回さない（消えない印）。"""
        cs, fakes = self.holder()
        self.assertTrue(cs.take(S1))
        self.assertEqual(cs.send(S1, "a", self.path, keep=lambda: True), "ok")
        fakes[0].q.put("\x1b[1mDo you want to proceed?\x1b[0m".encode("utf-8"))
        fakes[0].q.put(b"x" * (pr.CLI_SAY_TAIL + 1024))   # 後ろ 32KB から流れ出る
        time.sleep(0.2)
        self.assertTrue(cs.take(S1))
        self.assertEqual(cs.send(S1, "b", self.path, keep=lambda: True), "ok")
        self.assertEqual(len(fakes), 2, "開き直す")
        self.assertEqual(fakes[0].writes, [b"a", b"\r", b"\x1a"], "前の attach には打たない")
        cs.close_all()

    def test_hold_closed_when_record_not_grow(self):
        """Enter の後に記録が伸びなければ、持っている attach を閉じる（欄に残った下書きに次の文をつなげない）。"""
        cs, fakes = self.holder(grow=False, confirm_s=0.3)
        self.assertTrue(cs.take(S1))
        self.assertEqual(cs.send(S1, "a", self.path, keep=lambda: True), "ok")
        self.assertTrue(self.until(lambda: fakes[0].closed), "伸びなければ閉じる")
        self.assertEqual(cs.held_ids(), set())
        self.assertFalse(cs.busy(S1))

    def test_hold_expires(self):
        cs, fakes = self.holder(hold_s=0.3)
        self.assertTrue(cs.take(S1))
        self.assertEqual(cs.send(S1, "a", self.path, keep=lambda: True), "ok")
        self.assertTrue(self.until(lambda: fakes[0].closed), "送らないまま hold_s を越えたら閉じる")

    def test_one_at_a_time(self):
        cs = self.say(FakeAttach())
        self.assertTrue(cs.take(S1))
        self.assertFalse(cs.take(S1), "1 つの会話へ同時に 1 本")
        self.assertTrue(cs.take(S2))
        self.assertFalse(cs.take(S3), "受け口全体で CLI_SAY_MAX 本")
        cs.drop(S1)
        self.assertTrue(cs.take(S1))

    # ---- 入力欄の印で早く打つ（本物の claude 2.1.353 の attach の画面の形・色の印・カーソル移動つき）
    RULE = "─" * 118
    PROMPT_SCREEN = ("\x1b[2J\x1b[H \x1b[1mClaude Code v2.1.353\x1b[0m\r\n\r\n\x1b[2m● ok\x1b[0m\r\n"
                     "\x1b[36;1H\x1b[2m" + RULE + "\x1b[0m\x1b[37;1H❯\xa0\r\n\x1b[2m" + RULE + "\x1b[0m\r\n\r\n  ⏵⏵ auto mode on (shift+tab to cycle)").encode("utf-8")
    ASK_SCREEN = ("\x1b[2J\x1b[2m" + RULE + "\x1b[0m\r\n Bash command\r\n Do you want to proceed?\r\n\x1b[36m❯ 1. Yes\x1b[0m\r\n  2. No\r\n\x1b[2m"
                  + RULE + "\x1b[0m\r\n").encode("utf-8")

    def slow_say(self, fake, **kw):
        """静まり待ちを長くした担当（入力欄の印だけが早く打てる道）。"""
        return self.say(fake, **dict(dict(min_s=5.0, quiet_s=5.0, show_s=10.0, prompt_s=0.05), **kw))

    def test_constants_of_new_wait(self):
        self.assertEqual((pr.CLI_SAY_SHOW_S, pr.CLI_SAY_QUIET_S, pr.CLI_SAY_MIN_S, pr.CLI_SAY_GAP_S), (8.0, 0.7, 1.0, 0.4), "待ちの値（15→8・1.5→0.7・2.0→1.0・字と Enter の間 1.0→0.4）")
        self.assertTrue(pr.CLI_SAY_PROMPT_RE.search(pr._CLI_SAY_ANSI.sub("", self.PROMPT_SCREEN.decode("utf-8"))), "色・カーソル移動を除いた画面に印がある")

    def test_long_text_waits_longer_before_enter(self):
        """Opus の: 長い文は字と Enter の間を延ばす（短い文は 0.4 秒のまま）。"""
        g = pr.cli_say_gap
        self.assertEqual(g(0.4, 10), 0.4)
        self.assertEqual(g(0.4, 1024), 0.4, "1KB までは短い文")
        self.assertAlmostEqual(g(0.4, 1025), 1.0)
        self.assertAlmostEqual(g(0.4, 8192), 1.2, msg="8KB＝1.0＋0.1×2")
        self.assertAlmostEqual(g(0.05, 3000), 1.0, msg="試験の短い gap でも長い文は 1.0 秒")

    def test_prompt_mark_types_without_waiting_for_quiet(self):
        """入力欄の印（罫線・❯・罫線）が出たら、静まり（5 秒）を待たずに打つ。"""
        fake = FakeAttach(screen=self.PROMPT_SCREEN, path=self.path)
        t0 = time.time()
        self.assertEqual(self.run_send(self.slow_say(fake), "こんにちは", self.path), "ok")
        self.assertLess(time.time() - t0, 1.5, "静まり待ち（5 秒）をしない")
        self.assertEqual(fake.writes[:2], ["こんにちは".encode("utf-8"), b"\r"])

    def test_without_prompt_mark_falls_back_to_quiet(self):
        """印が読めない画面は、今まで通り min_s・quiet_s の保険の待ち（短くした値）。"""
        fake = FakeAttach(screen=b"\x1b[2J> ", path=self.path)
        t0 = time.time()
        self.assertEqual(self.run_send(self.say(fake, min_s=0.6, quiet_s=0.1, show_s=5.0, prompt_s=0.05), "x", self.path), "ok")
        self.assertGreaterEqual(time.time() - t0, 0.55, "印が無ければ min_s は待つ")

    def test_never_quiet_screen_still_types_at_prompt_mark(self):
        """考え中で画面が動き続ける（静まらない）会話でも、入力欄の印が出ていれば打つ（記録の 16〜19 秒の原因）。"""
        fake = FakeAttach(screen=self.PROMPT_SCREEN, path=self.path)
        stop = threading.Event()

        def spinner():
            while not stop.is_set():
                fake.q.put("\x1b[10;1H✻ Puzzling… (running Stop hooks…)".encode("utf-8"))
                time.sleep(0.02)
        th = threading.Thread(target=spinner, daemon=True)
        th.start()
        try:
            t0 = time.time()
            self.assertEqual(self.run_send(self.say(fake, min_s=0.2, quiet_s=0.5, show_s=8.0, prompt_s=0.05), "x", self.path), "ok")
            self.assertLess(time.time() - t0, 1.5)
        finally:
            stop.set()
            th.join()

    def test_prompt_mark_split_across_chunks_and_late(self):
        """印が複数の塊にまたがっても・少し後に出ても読む。出るまでは打たない。"""
        fake = FakeAttach(screen=b"\r\n  Attaching\xe2\x80\xa6\r\n", path=self.path)
        cs = self.slow_say(fake)

        def later():
            time.sleep(0.3)
            raw = self.PROMPT_SCREEN
            for i in range(0, len(raw), 97):
                fake.q.put(raw[i:i + 97])
        threading.Thread(target=later, daemon=True).start()
        t0 = time.time()
        self.assertEqual(self.run_send(cs, "x", self.path), "ok")
        took = time.time() - t0
        self.assertGreaterEqual(took, 0.3, "印が出るまでは打たない")
        self.assertLess(took, 2.0)

    def test_prompt_mark_does_not_bypass_permission_screen(self):
        """許可の画面にも罫線は出る。印が見えても、打つ直前の確かめ（画面の許可のカードの字）で止める＝何も打たない。"""
        fake = FakeAttach(screen=self.ASK_SCREEN, path=self.path)
        self.assertEqual(self.run_send(self.slow_say(fake), "x", self.path), "noadd")
        self.assertEqual(fake.writes, [b"\x1a"], "字も Enter も打たない")

    def test_prompt_mark_still_runs_gate(self):
        """印で早く打てる時も、打つ直前と Enter の直前に gate（今の様子）を呼ぶ・断られれば打たない。"""
        calls = []

        def gate():
            calls.append(1)
            return "running"
        fake = FakeAttach(screen=self.PROMPT_SCREEN, path=self.path)
        cs = self.slow_say(fake)
        self.assertTrue(cs.take(S1))
        self.assertEqual(cs.send(S1, "x", self.path, gate=gate), "running")
        self.assertEqual(len(calls), 1)
        self.assertEqual(fake.writes, [b"\x1a"])

    def test_prompt_mark_before_enter_ask_appears(self):
        """早く打った後、Enter の前に許可の画面へ移った＝Enter は送らない（今の検査は残る）。"""
        fake = FakeAttach(screen=self.PROMPT_SCREEN, path=self.path,
                          on_text=lambda f: f.q.put(self.ASK_SCREEN))
        self.assertEqual(self.run_send(self.slow_say(fake), "x", self.path), "noadd")
        self.assertNotIn(b"\r", fake.writes)

    def test_interrupt_uses_prompt_mark_too(self):
        fake = FakeAttach(screen=self.PROMPT_SCREEN, path=self.path)
        cs = self.slow_say(fake)
        self.assertTrue(cs.take(S1))
        t0 = time.time()
        self.assertEqual(cs.interrupt(S1), "ok")
        self.assertLess(time.time() - t0, 3.0)
        self.assertEqual(fake.writes[0], b"\x1b")


class AttachCmdTest(unittest.TestCase):
    def test_cmdline(self):
        exe = os.path.abspath("claude.exe")
        short = S1.split("-")[0]   # claude attach は短い番号（sessionId の頭 8 文字）だけ受ける
        self.assertEqual(pr.cli_attach_cmd(exe, S1), '"%s" attach %s' % (exe, short), "殻を挟まず claude attach を直に・短い番号で")
        cmd = os.path.abspath("claude.cmd")
        self.assertEqual(pr.cli_attach_cmd(cmd, S1), '"%s" /d /s /c ""%s" attach %s"' % (pr.sys_exe("cmd"), cmd, short), "npm の .cmd は cmd /c")
        for bad in ("x", S1 + " & calc", "AAAAAAAA-0000-4000-8000-00000000000A", "", None):
            with self.assertRaises(pr.TermSpawnError):
                pr.cli_attach_cmd(exe, bad)
        for bad in (None, "claude", 'C:/a"b/claude.exe'):
            with self.assertRaises(pr.TermSpawnError) as e:
                pr.cli_attach_cmd(bad, S1)
            self.assertEqual(e.exception.word, "none")

    def test_win_term_open_attach_uses_lowered_host(self):
        """最上の権限＝中継役 term-host（explorer の子）に --attach・昇格していない＝claude attach を直に ConPTY で。管の方式へは落ちない。"""
        got = []

        class Api:
            conpty = True
            up = True

            def elevated(self):
                return self.up

            def open_host(self, cwd, env, cols, rows, attach=None):
                got.append(("host", attach))
                return "host"

            def open(self, cmdline, cwd, env, cols, rows, pipe, lower, raw=False):
                got.append(("open", cmdline, pipe, lower))
                return "open"
        api = Api()
        old = dict(pr._TERM_API)
        pr._TERM_API["api"] = api
        old_win, old_which = pr.IS_WIN, pr.claude_which
        try:
            pr.IS_WIN = True
            pr.claude_which = lambda *a, **k: os.path.abspath("claude.exe")
            self.assertEqual(pr.win_term_open("C:/", 120, 40, attach=S1), "host")
            self.assertEqual(got[-1], ("host", S1))
            api.up = False
            self.assertEqual(pr.win_term_open("C:/", 120, 40, attach=S1), "open")
            self.assertEqual(got[-1], ("open", '"%s" attach %s' % (os.path.abspath("claude.exe"), S1.split("-")[0]), False, False))
            api.up, api.conpty = True, False
            with self.assertRaises(pr.TermSpawnError) as e:
                pr.win_term_open("C:/", 120, 40, attach=S1)
            self.assertEqual(e.exception.word, "nocon", "ConPTY が無ければ送らない（管の方式で attach しない）")
        finally:
            pr.IS_WIN, pr.claude_which = old_win, old_which
            pr._TERM_API.clear()
            pr._TERM_API.update(old)

    def test_open_host_passes_attach(self):
        got = []

        class Raw:
            pid = 1

            def read(self):
                return b"\x01"

        class Fake:
            def open(self, cmd, cwd, env, cols, rows, pipe, lower, raw=False):
                got.append((cmd, pipe, lower, raw))
                return Raw()
        t = pr._TermApi.open_host(Fake(), "C:/", {}, 120, 40, attach=S1)
        self.assertIsInstance(t, pr._HostTerm)
        self.assertTrue(got[0][0].endswith(" term-host 120 40 --attach " + S1))
        self.assertEqual(got[0][1:], (True, True, True), "中継役は explorer の子（lower）")
        with self.assertRaises(pr.TermSpawnError):
            pr._TermApi.open_host(Fake(), "C:/", {}, 120, 40, attach="bad id")


class DaysTest(unittest.TestCase):
    def test_args(self):
        for d in pr.CLI_ALL_DAYS_CHOICES:
            self.assertEqual(pr.check_args("cliall", [str(d)]), (d,))
        for bad in (["5"], ["-1"], ["x"], [], ["0", "1"], ["07"], ["31"]):
            with self.assertRaises(pr.Bad):
                pr.check_args("cliall", bad)
        self.assertEqual(pr.CLI_ALL_DAYS, max(pr.CLI_ALL_DAYS_CHOICES), "覚える日数は選べる一番長い日数")

    def test_config(self):
        self.assertEqual(pr.cli_all_days({}), 0, "既定は動いている物だけ")
        self.assertEqual(pr.cli_all_days({"cli_all_days": 30}), 30)
        for bad in (5, True, "7", -1, None, 7.0):
            self.assertEqual(pr.cli_all_days({"cli_all_days": bad}), 0)

    def test_pick(self):
        now = 100 * 86400 * 1000
        day = 86400 * 1000
        cards = [{"lid": "a", "last": now - 40 * day}, {"lid": "r", "cliall": True, "run": True, "last": now - 40 * day},
                 {"lid": "d1", "cliall": True, "last": now - day // 2}, {"lid": "d5", "cliall": True, "last": now - 5 * day}]
        ids = lambda d: [c["lid"] for c in pr.cli_all_pick(cards, d, now)]   # noqa: E731
        self.assertEqual(ids(0), ["a", "r"], "0＝動いている物だけ（ほかの札はそのまま）")
        self.assertEqual(ids(1), ["a", "r", "d1"])
        self.assertEqual(ids(7), ["a", "r", "d1", "d5"])

    def test_unsafe_text(self):
        for bad in ("x\n!del C:/x", "x\n/clear", "x\n  #覚えて", "x\n＠y", "x\n！y", "x\n／y", "x\n＃y", "#覚えて", "  /x", "＃x",
                    "a\x7fb", "a\x85b", "a\x9fb", "a\x1bb", "a\rb", "a\r\nb", "x\na\x85b", "x\na%sb" % chr(0x202e), "@x", "", "\n\n"):
            self.assertTrue(pr.cli_say_unsafe(bad), repr(bad))
        for good in ("続けてください", "a#b", "x/y", "100%!", "一行目\n二行目", "一行目\n\n  三行目 #x"):
            self.assertFalse(pr.cli_say_unsafe(good), repr(good))
        # 改行は空白にして 1 行につなぐ（前後の空白を落とし・空の行は捨てる）
        self.assertEqual(pr.cli_say_flat("一行目\n二行目"), "一行目 二行目")
        self.assertEqual(pr.cli_say_flat("  一行目 \n\n   \n  三行目"), "一行目 三行目")
        self.assertEqual(pr.cli_say_flat("そのまま "), "そのまま ", "改行の無い文は変えない")
        items = [("example-check", "", "", "u")]
        self.assertFalse(pr.cli_say_unsafe("/example-check 見て\nこれも", items))
        for bad in ("/example-check\n#x", "/example-check\n/clear", "/example-check\n !rm", "/example-check\n＃x"):
            self.assertTrue(pr.cli_say_unsafe(bad, items), repr(bad))

    def test_state_allow_list(self):
        bg = {"kind": "background", "state": "done", "status": "idle", "busy": False, "blocked": False}
        self.assertIsNone(pr.cli_say_state(True, bg))
        self.assertIsNone(pr.cli_say_state(True, dict(bg, status=None)), "status が無い裏の会話（done）も待機")
        self.assertEqual(pr.cli_say_state(False, None), "error")
        self.assertEqual(pr.cli_say_state(True, None), "gone")
        self.assertEqual(pr.cli_say_state(True, dict(bg, kind="interactive")), "gone")
        self.assertEqual(pr.cli_say_state(True, dict(bg, state="blocked", blocked=True)), "noadd")
        self.assertIsNone(pr.cli_say_state(True, dict(bg, state="working", status="busy", busy=True)), "1.86.5: 考え中も送る（順番待ち）")
        self.assertEqual(pr.cli_say_state(True, dict(bg, state="?", busy=True)), "running", "考え中でも知らない state は送らない")
        for st, stat in (("paused", "idle"), (None, "idle"), ("?", "idle"), ("done", "waiting"), ("done", "?")):
            self.assertEqual(pr.cli_say_state(True, dict(bg, state=st, status=stat)), "unknown", "知らない様子は断る（%s/%s）" % (st, stat))
        r = pr.CliAllCards.parse_running([{"kind": "background", "sessionId": S1, "state": "done", "status": "idle"},
                                          {"kind": "background", "sessionId": S2, "state": 5}])
        self.assertIsNone(pr.cli_say_state(True, r[S1]))
        self.assertEqual(pr.cli_say_state(True, r[S2]), "unknown", "字でない state は知らない値")

    def test_state_blocked_waiting(self):
        """blocked は記録を見た答え（waiting）が False の時だけ送る。見ていない（None）・待っている（True）・知らない status＝noadd。"""
        bl = {"kind": "background", "state": "blocked", "status": None, "busy": False, "blocked": True}
        self.assertIsNone(pr.cli_say_state(True, bl, False))
        self.assertIsNone(pr.cli_say_state(True, dict(bl, status="busy", busy=True), False), "c775fc10 の形（blocked・status busy）")
        self.assertEqual(pr.cli_say_state(True, bl, True), "noadd")
        self.assertEqual(pr.cli_say_state(True, bl), "noadd")
        self.assertEqual(pr.cli_say_state(True, dict(bl, status="weird"), False), "noadd")
        # 本物の許可待ち（998497aa・Bash の許可）は state blocked・status waiting＝記録を見ずに断る
        self.assertEqual(pr.cli_say_state(True, dict(bl, status="waiting"), False), "noadd")
        self.assertFalse(pr.cli_blocked_read(dict(bl, status="waiting")), "waiting は記録を読まない")
        self.assertTrue(pr.cli_blocked_read(bl))
        self.assertFalse(pr.cli_blocked_read(dict(bl, blocked=False)))

    def test_cf_refused(self):
        """Unicode の書式の字（Cf）を含む文は断る（say_unsafe・cli_say_unsafe・「/」の道も）。"""
        for n in (0x200b, 0x200e, 0x200f, 0x202a, 0x202e, 0x2060, 0x2064, 0xfeff):
            self.assertTrue(pr.say_unsafe("a%sb" % chr(n)), hex(n))
            self.assertTrue(pr.cli_say_unsafe("a%sb" % chr(n)), hex(n))
        family = "見て 👨‍👩‍👧"   # 絵文字をつなぐ U+200D は通す（家族・職業の絵文字）
        self.assertFalse(pr.say_unsafe(family))
        self.assertFalse(pr.cli_say_unsafe(family))
        items = [("example-check", "", "", "u")]
        self.assertFalse(pr.cli_say_unsafe("/example-check 見て", items))
        self.assertTrue(pr.cli_say_unsafe("/example-check %s見て" % chr(0x202e), items))
        self.assertFalse(pr.say_unsafe("ふつうの文😀"))

    def test_parse_blocked(self):
        r = pr.CliAllCards.parse_running([{"kind": "background", "sessionId": S1, "state": "blocked"},
                                          {"kind": "background", "sessionId": S2, "state": "done", "status": "idle"}])
        self.assertTrue(r[S1]["blocked"])
        self.assertFalse(r[S2]["blocked"] or r[S2]["busy"])


def _j(o):
    return json.dumps(o, ensure_ascii=False) + "\n"


def _use(tid, kind="assistant"):
    return _j({"type": kind, "message": {"role": "assistant", "content": [{"type": "text", "text": "見ます"},
                                                                          {"type": "tool_use", "id": tid, "name": "Bash", "input": {}}]}})


def _res(tid):
    return _j({"type": "user", "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": tid, "content": "ok"}]}})


def _said(text="済みました"):
    return _j({"type": "assistant", "message": {"role": "assistant", "content": [{"type": "text", "text": text}]}})


END = _j({"type": "system", "subtype": "stop_hook_summary"}) + _j({"type": "system", "subtype": "turn_duration"}) + \
    _j({"type": "last-prompt"}) + _j({"type": "cost-state"})


class CliTailWaitingTest(C.CliAllBase):
    """cli_tail_waiting（blocked の会話の記録の後ろに、答えを待つ tool_use があるか）。"""

    def w(self, text, **kw):
        return pr.cli_tail_waiting(self.put(S1, [text]), **kw)

    def test_shapes(self):
        u = T.conv_line("user", "頼み")
        self.assertTrue(self.w(u + _use("a")), "最後が結果の無い tool_use＝許可待ち")
        self.assertTrue(self.w(u + _use("a") + _j({"type": "attachment"})), "後ろに会話でない行があっても待っている")
        self.assertFalse(self.w(u + _use("a") + _res("a") + _said() + END), "番の終わり（12/12 実機の形）")
        self.assertFalse(self.w(u + _use("a") + _res("a") + _said() + END), "tool_result の後の assistant の文と番の終わり")
        # 番の終わりの証拠（system の turn_duration・stop_hook_summary）が最後の会話の行の後に無ければ待っている扱い
        self.assertTrue(self.w(u + _use("a") + _res("a") + _said()), "tool_result の後の assistant の文だけ（番の終わりの行が無い）")
        self.assertTrue(self.w(u + _said() + END + T.conv_line("user", "次の頼み")), "最後が user の行（番の終わりの後に来た）")
        self.assertFalse(self.w(u + _said() + _j({"type": "system", "subtype": "stop_hook_summary"})), "stop_hook_summary だけでも番の終わり")
        self.assertFalse(self.w(u + _said() + _j({"type": "system", "subtype": "turn_duration"})), "turn_duration だけでも番の終わり")
        self.assertTrue(self.w(u + _said() + _j({"type": "system", "subtype": "bridge_status"})), "ほかの system の行は番の終わりでない")
        self.assertTrue(self.w(u + _use("a") + _use("b") + _res("a")), "並べて呼んだ道具の片方が残っている")
        self.assertTrue(self.w(u + _use("a") + _res("a") + END + _use("b")), "番の終わりの後に新しい tool_use")
        self.assertTrue(self.w(u + _said() + END + _j({"type": "user", "message": {"role": "user", "content": [
            {"type": "tool_result", "tool_use_id": {"x": 1}}, {"type": "tool_result", "tool_use_id": ["y"]}]}})),
            "査読 軽8: tool_use_id が字でなくても落ちない（待っている扱い）")
        self.assertFalse(self.w(u + _said() + _use("z", kind="api-request-blob") + END), "api-request-blob の写しは会話の行でない")
        self.assertTrue(self.w(END), "会話の行が無い＝形が分からない")
        self.assertTrue(self.w(""), "空の記録")
        self.assertTrue(self.w(u + _j({"type": "assistant", "message": {"role": "assistant", "content": [{"type": "tool_use", "id": 5}]}})),
                        "id が字でない＝待っている扱い")

    def test_broken_lines(self):
        u = T.conv_line("user", "頼み")
        self.assertFalse(self.w(u + _use("a") + "{壊れた行\n" + _res("a") + _said() + END), "途中の壊れた行は飛ばす")
        self.assertTrue(self.w(u + _said() + END + '{"type":"assis'), "最後の行が書きかけ＝断る")
        self.assertTrue(self.w(u + _said() + "ÿþ{\n" + _use("q")), "壊れた行の後の tool_use も見る")

    def test_unreadable(self):
        self.assertTrue(pr.cli_tail_waiting(os.path.join(self.root, "none.jsonl")))
        self.assertTrue(pr.cli_tail_waiting(None))
        self.assertTrue(pr.cli_tail_waiting(self.root), "フォルダ")

    def test_parallel_pending_near_tail_edge(self):
        """user → assistant [tool_use A・B] → user tool_result A（256KB 弱）＝B は許可待ち。tool_use の行が範囲外でも送らない。"""
        big = _j({"type": "user", "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": "A", "content": "x" * (250 * 1024)}]}})
        both = _j({"type": "assistant", "message": {"role": "assistant", "content": [
            {"type": "tool_use", "id": "A", "name": "Bash", "input": {}}, {"type": "tool_use", "id": "B", "name": "Bash", "input": {}}]}})
        self.assertTrue(self.w(T.conv_line("user", "頼み") + both + big))
        self.assertTrue(self.w(T.conv_line("user", "頼み") + both + big + _j({"type": "attachment"})))

    def test_real_shapes(self):
        """重大2: 本物の記録の形（testdata/clisay・行の type・順・tool_use の形だけを写し、中身の文は作り物）。
        perm-*＝許可待ち（待っている）・done-*＝番を終えて待っている（送る）。材料が無ければ skip。"""
        d = os.path.join(os.path.dirname(os.path.abspath(__file__)), "testdata", "clisay")
        names = sorted(n for n in (os.listdir(d) if os.path.isdir(d) else []) if n.endswith(".jsonl") and n[:5] in ("perm-", "done-"))
        if not names:
            self.skipTest("testdata/clisay に材料が無い")
        for n in names:
            with self.subTest(n):
                self.assertEqual(pr.cli_tail_waiting(os.path.join(d, n)), n.startswith("perm-"))

    def test_tail_drops_cut_head(self):
        """後ろだけ読む時、切れた頭の行は捨てる（古い結果の無い tool_use は見ない＝後ろの量の内だけ）。"""
        p = self.put(S1, [_use("old"), T.conv_line("user", "頼み"), _said("x" * 300), END])
        size = os.path.getsize(p)
        self.assertFalse(pr.cli_tail_waiting(p, tail=size - 10), "頭の行（古い tool_use）の途中から読む＝その行は捨てる")
        self.assertTrue(pr.cli_tail_waiting(p, tail=size), "全部読めば古い結果の無い tool_use も待っている扱い")

    def test_card_cache(self):
        """印 b の見直しは記録の大きさ・mtime が変わった時だけ読み直す。"""
        p = self.put(S1, [T.conv_line("user", "頼み", entrypoint="cli"), _said(), END], age=3)
        self.agents_out = json.dumps([{"kind": "background", "sessionId": S1, "name": "裏", "state": "blocked"}]).encode()
        cards = self.cards()
        cards.qb = False   # cli_qb が偽の形（qb が真なら結果の無い tool_use があっても印 b を付ける）
        calls = []
        old = pr.cli_tail_waiting
        pr.cli_tail_waiting = lambda path, **kw: calls.append(path) or old(path, **kw)
        try:
            self.assertTrue(cards.find("local_" + S1)["say"])
            cards.dirty = True
            self.assertTrue(cards.find("local_" + S1)["say"])
            self.assertEqual(len(calls), 1, "変わっていない記録は読み直さない")
            with open(p, "a", encoding="utf-8") as f:
                f.write(_use("t"))
            cards.dirty = True
            self.assertFalse(cards.find("local_" + S1)["say"], "結果の無い tool_use が足された＝印 b を外す")
            self.assertEqual(len(calls), 2)
            self.agents_out = json.dumps([{"kind": "background", "sessionId": S1, "name": "裏", "state": "done", "status": "idle"}]).encode()
            cards.run_at = -1e9
            cards.dirty = True
            self.assertTrue(cards.find("local_" + S1)["say"])
            self.assertEqual(len(calls), 2, "blocked でない会話の記録は読まない")
        finally:
            pr.cli_tail_waiting = old


class CliSayServerTest(C.CliAllBase):
    """サーバー: caps（cliallsel・clisay）・cliall で一覧の日数・csay で CLI の会話へ送る（偽の attach）。"""

    def setUp(self):
        super().setUp()
        # 「最近送った・開いた会話も attach を持つ」は 0 秒にして、今までの試験は今まで通り（見ている会話だけ持つ）。広げた分は test_pc_remote_send.py
        self._keep_recent, pr.CLI_KEEP_RECENT_S = pr.CLI_KEEP_RECENT_S, 0.0
        self.addCleanup(lambda: setattr(pr, "CLI_KEEP_RECENT_S", self._keep_recent))
        # 記録の最後は番の終わり（blocked でも送れる形）。許可待ちは ask_tool で結果の無い tool_use を足す
        self.p1 = self.put(S1, [T.conv_line("user", "裏の発言", entrypoint="cli"), T.conv_line(text="裏の返事です長めにしておく"), END], age=3)
        self.put(S2, [T.conv_line("user", "済んだ会話", entrypoint="cli"), T.conv_line(text="済んだ返事です長めにしておく")], age=3 * 86400)
        self.put(S3, [T.conv_line("user", "対話の会話", entrypoint="cli")], age=5)
        self.state = [{"kind": "background", "sessionId": S1, "name": "裏の会話", "status": "idle", "state": "done"},
                      {"kind": "interactive", "sessionId": S3, "name": "対話", "status": "idle"}]
        self.agents_out = json.dumps(self.state).encode()
        self.mode = ["warn"]
        app = {"lid": "local_aaaaaaaa-0000-4000-8000-00000000000a", "title": "アプリの会話", "cli": ["aaaaaaaa-0000-4000-8000-00000000000a"],
               "starred": False, "archived": False, "last": 5}
        self.srv = pr.Server(pr.Pad(T.FakeInj()), port=0, keys=lambda: {"x7pro": T.KEY}, idle=2.0,
                             cards=types.SimpleNamespace(live=lambda: [app], find=lambda lid: app if lid == app["lid"] else None),
                             cliall=self.cards(), fronter=lambda lid: self.fail("前に出さない"),
                             sayer=lambda *a, **k: self.fail("札の係で打たない"), title_check=lambda: self.mode[0])
        self.fakes = []
        self.opened = []

        def opener(sid, cols, rows):
            self.opened.append(sid)
            f = FakeAttach(path=self.p1)
            self.fakes.append(f)
            return f
        self.srv.clisay = pr.CliSay(opener=opener, which=lambda k: "C:/x/claude.exe", **FAST)
        self.srv.clisay_ok = lambda route: route != "ble"   # 試験は素の TCP（本物は TLS の接続だけ＝ctx を見る）
        threading.Thread(target=self.srv.serve_forever, daemon=True).start()
        self.lid = "local_" + S1

    def tearDown(self):
        self.srv.close()
        super().tearDown()

    until = T.ConvOnlyServerTest.until

    def set_state(self, **kw):
        self.state[0].update(kw)
        self.agents_out = json.dumps(self.state).encode()

    def ask_tool(self, tid="toolu_x"):
        """裏の会話の記録の最後に、結果の無い tool_use（許可待ち）を足す。"""
        with open(self.p1, "a", encoding="utf-8") as f:
            f.write(json.dumps({"type": "assistant", "message": {"role": "assistant", "content": [
                {"type": "tool_use", "id": tid, "name": "Bash", "input": {"command": "x"}}]}}) + "\n")

    def csay(self, c, text, lid=None):
        lid = lid or self.lid
        c.conv = []   # 前の訳を拾わない
        self.assertTrue(c.send("csay %s %s" % (lid, pr.label_b64(text))).startswith("ok "))
        return self.until(c, lambda x: x.startswith("csaid %s " % lid), sec=5).split(" ")[2]

    def test_caps(self):
        caps = self.srv.caps()
        self.assertIn(" cliallsel", caps)
        self.assertIn(" clisay", caps)
        self.assertNotIn(" clisay", self.srv.caps(route="ble"))
        self.assertNotIn(" cliallsel", self.srv.caps(route="ble"))
        del self.srv.clisay_ok
        self.assertNotIn(" clisay", self.srv.caps(), "鍵の通った TLS の接続でない（ctx が無い）＝言わない")
        old = pr.Server(pr.Pad(T.FakeInj()), port=0, keys=lambda: {"x7pro": T.KEY}, idle=2.0,
                        cards=types.SimpleNamespace(live=lambda: [], find=lambda lid: None), cliall=self.cards())
        self.addCleanup(old.close)
        self.assertIn(" cliallsel", old.caps())
        self.assertNotIn(" clisay", old.caps(), "送る係が無い（Windows でない・cli_say 切）＝言わない")

    def test_days_per_connection(self):
        c = T.Client(self.srv.port)
        self.assertTrue(c.send("sessions 4").startswith("ok "))
        line = self.until(c, lambda x: x.startswith("sessions ") and self.lid in x)
        self.assertNotIn("local_" + S2, line, "既定は動いている物だけ（済んだ会話は出さない）")
        self.assertTrue(c.send("cliall 7").startswith("ok "))
        line = self.until(c, lambda x: x.startswith("sessions ") and ("local_" + S2) in x)
        self.assertIn(self.lid, line)
        self.assertTrue(c.send("cliall 1").startswith("ok "))
        self.until(c, lambda x: x.startswith("sessions ") and self.lid in x and ("local_" + S2) not in x)
        self.assertTrue(c.send("cliall 5").startswith("ng"), "決まった値の外は断る")
        c.close()

    def test_server_default_from_config(self):
        self.srv.cli_all_days = 7
        c = T.Client(self.srv.port)
        self.assertTrue(c.send("sessions 4").startswith("ok "))
        self.until(c, lambda x: x.startswith("sessions ") and ("local_" + S2) in x)
        self.assertTrue(c.send("cliall 0").startswith("ok "))
        self.until(c, lambda x: x.startswith("sessions ") and self.lid in x and ("local_" + S2) not in x)
        c.close()

    def test_old_peer_still_sees_read_only_mark(self):
        c = T.Client(self.srv.port)
        self.assertTrue(c.send("sessions 11").startswith("ok "))
        line = self.until(c, lambda x: x.startswith("sessions ") and self.lid in x)
        item = [x for x in line.split(" ") if x.startswith(self.lid)][0].split(",")
        self.assertIn("o", item[3], "札の印 o は残す（古い相手は読むだけのまま・clisay を言う受け口の時だけ相手が外す）")
        self.assertEqual(item[5], "claude")
        c.close()

    def item(self, line, lid):
        return [x for x in line.split(" ") if x.startswith(lid + ",")][0].split(",")

    def test_b_mark_only_for_peers_that_say_clisay(self):
        """印 b（裏の会話で今送れる）は「clisay 1」を言った接続だけ・対話の会話・考え中の会話には付けない。"""
        self.srv.cliall.run_every = 0   # 様子を毎回引き直す
        c = T.Client(self.srv.port)
        self.assertTrue(c.send("sessions 11").startswith("ok "))
        line = self.until(c, lambda x: x.startswith("sessions ") and self.lid in x)
        self.assertNotIn("b", self.item(line, self.lid)[3], "言わない相手には出さない（古い相手は印の形が違うと一覧ごと捨てる）")
        self.assertTrue(c.send("clisay 1").startswith("ok "))
        line = self.until(c, lambda x: x.startswith("sessions ") and "b" in self.item(x, self.lid)[3] if self.lid in x else False)
        self.assertRegex(self.item(line, self.lid)[3], r"^s?r?a?f?o?l?b?$", "印の並びの最後に b")
        self.assertTrue(self.item(line, self.lid)[3].endswith("ob"), "印 o は残したまま b を足す")
        self.assertNotIn("b", self.item(line, "local_" + S3)[3], "対話の会話（裏でない）には付けない")
        self.set_state(state="working", status="busy")
        self.until(c, lambda x: x.startswith("sessions ") and self.lid in x and "b" not in self.item(x, self.lid)[3])
        self.set_state(state="done", status="idle")
        self.until(c, lambda x: x.startswith("sessions ") and self.lid in x and "b" in self.item(x, self.lid)[3])
        self.assertTrue(c.send("clisay 0").startswith("ok "))
        self.until(c, lambda x: x.startswith("sessions ") and self.lid in x and "b" not in self.item(x, self.lid)[3])
        self.assertTrue(c.send("clisay 2").startswith("ng"), "0・1 の外は断る")
        c.close()

    def test_b_mark_needs_clisay_receiver(self):
        del self.srv.clisay_ok   # TLS でない＝caps に clisay が無いサーバー・接続
        c = T.Client(self.srv.port)
        self.assertTrue(c.send("sessions 11").startswith("ok "))
        self.assertTrue(c.send("clisay 1").startswith("ok "))
        line = self.until(c, lambda x: x.startswith("sessions ") and self.lid in x)
        time.sleep(0.3)
        line = [x for x in c.conv if x.startswith("sessions ") and self.lid in x][-1]
        self.assertNotIn("b", self.item(line, self.lid)[3], "clisay を言わない受け口では言われても付けない")
        c.close()

    def test_sessions_line_b(self):
        card = {"lid": self.lid, "title": "t", "cli": [S1], "starred": False, "archived": False, "last": 1, "ro": True, "cliall": True, "say": True}
        self.assertTrue(pr.sessions_line([card], [], now_ms=10 ** 9, v2=11, bmark=True).split(",")[3] == "ob")
        self.assertTrue(pr.sessions_line([card], [], now_ms=10 ** 9, v2=11).split(",")[3] == "o")
        self.assertTrue(pr.sessions_line([dict(card, say=False)], [], now_ms=10 ** 9, v2=11, bmark=True).split(",")[3] == "o")

    def test_send_ok(self):
        c = T.Client(self.srv.port)
        self.assertEqual(self.csay(c, "続けてお願いします"), "ok")
        self.assertEqual(self.opened, [S1])
        self.assertTrue(settle(self.srv.clisay), "1.86.7: 閉じるのは返事の後に裏で")
        self.assertEqual(self.fakes[0].writes, ["続けてお願いします".encode("utf-8"), b"\r", b"\x1a"])
        c.close()

    def test_refusals(self):
        c = T.Client(self.srv.port)
        self.mode[0] = "strict"
        self.assertEqual(self.csay(c, "x"), "stop", "choose_title_check が strict の間は送らない")
        self.mode[0] = "warn"
        self.assertEqual(self.csay(c, "/clear"), "unsafe", "頭が / の文は送らない（「/」の一覧は出していない）")
        self.assertEqual(self.csay(c, "@x"), "unsafe")
        self.assertEqual(self.csay(c, "!del C:/x\nx"), "unsafe", "1 行目の頭が ! の文は送らない")
        self.assertEqual(self.csay(c, "/clear\nx"), "unsafe")
        self.assertEqual(self.csay(c, "#覚えて"), "unsafe", "頭が # の文（覚え書き）も送らない")
        self.assertEqual(self.csay(c, "a\x85b"), "unsafe", "C1 の制御の字は送らない")
        self.assertEqual(self.csay(c, "a\x7fb"), "unsafe", "DEL も送らない")
        self.assertTrue(c.send("csay %s %s" % (self.lid, pr.label_b64("あ" * (pr.SAY_MAX + 1)))).startswith("ng"), "長さは csay の上限")
        c = T.Client(self.srv.port)
        self.assertEqual(self.srv._csay(self.lid, "a\x1bb", route="tcp"), "unsafe", "Enter（改行）の外の制御の字は入れない")
        self.assertEqual(self.srv._csay(self.lid, "a\tb", route="tcp"), "unsafe")
        self.assertEqual(self.srv._csay(self.lid, None, route="tcp"), "nohint")
        self.assertEqual(self.srv._csay(self.lid, "x", check_only=True, route="tcp"), "ro")
        self.assertEqual(self.csay(c, "x", lid="local_" + S3), "ro", "対話の会話（裏でない）は送らない（claude attach は裏の会話だけ）")
        self.ask_tool()
        self.set_state(state="blocked")
        self.assertEqual(self.csay(c, "x"), "noadd", "許可・問いの答え待ちは送らない（Enter が答えになり得る）")
        self.set_state(state="working", status="busy")
        self.assertNotIn(self.csay(c, "x"), ("running", "noadd", "unknown", "gone", "error"), "1.86.5: 考え中も送る（順番待ちへ）")
        self.assertTrue(settle(self.srv.clisay))
        self.set_state(state="paused", status="idle")
        self.assertEqual(self.csay(c, "x"), "unknown", "知らない様子は送らない（待機と分かっている値の時だけ）")
        # ここで確かめるのは「カードの控えでは裏で動いている・送る直前に引いたら、もう動いていない」。受け継ぐ組（v1894）は run_every=0 で、
        # そのままだとカードも引き直されて手前の関所が「止まった会話」の訳（ro）で断る＝控えは引き直さないようにそろえる
        self.srv.cliall.run_every = float("inf")
        self.state[0]["sessionId"] = S2
        self.agents_out = json.dumps(self.state).encode()
        self.assertEqual(self.csay(c, "x"), "gone")
        # 許可待ちに見える（blocked で記録に結果の無い tool_use・status が waiting でない）会話は、画面の入力欄を確かめるために 1 回開く（見えなければ noadd）
        self.assertEqual(len(self.opened), 2, "1.86.5: 開いたのは考え中の 1 回と、1.89.2: blocked の画面を確かめた 1 回だけ（断った物はほかに開いていない）")
        self.assertFalse(self.srv.clisay.busy(S1), "断った時も印を戻す")
        c.close()

    def test_turns_blocked_before_enter(self):
        """attach の後・Enter の前に会話が許可待ちへ移った＝Enter を送らず noadd。
        様子は 1 回の送りの中で CLI_SAY_STATUS_S 使い回す＝ここでは 0 にして引き直す形を確かめる（使い回す間に移った時は画面の許可のカードの字で止める）。"""
        old = pr.CLI_SAY_STATUS_S
        pr.CLI_SAY_STATUS_S = 0
        self.addCleanup(setattr, pr, "CLI_SAY_STATUS_S", old)

        def flip(f):
            self.ask_tool()
            self.set_state(state="blocked")
        self.srv.clisay.opener = lambda sid, cols, rows: self.fakes.append(FakeAttach(path=self.p1, on_text=flip)) or self.fakes[-1]
        c = T.Client(self.srv.port)
        self.assertEqual(self.csay(c, "x"), "noadd")
        self.assertEqual(self.fakes[0].writes, [b"x", b"\x1a"], "字は打ったが Enter は送らない")
        c.close()

    def test_blocked_turn_ended_sends(self):
        """blocked でも記録の最後が番の終わり（結果の無い tool_use が無い）なら送る（実機の 3 本の形）。"""
        with open(self.p1, "a", encoding="utf-8") as f:
            f.write(json.dumps({"type": "system", "subtype": "turn_duration"}) + "\n" + json.dumps({"type": "last-prompt"}) + "\n")
        for status in (None, "busy"):
            self.state[0].pop("status", None)
            self.set_state(state="blocked", **({"status": status} if status else {}))
            c = T.Client(self.srv.port)
            self.assertEqual(self.csay(c, "続けて"), "ok", "blocked・status %s・番の終わり＝送る" % status)
            self.assertTrue(settle(self.srv.clisay))
            c.close()
        self.assertEqual(self.fakes[-1].writes, ["続けて".encode("utf-8"), b"\r", b"\x1a"])

    def test_blocked_tool_added_before_enter(self):
        """blocked（番の終わり）で打ち始めた後、Enter の前に結果の無い tool_use が足された＝Enter を送らず noadd。"""
        self.set_state(state="blocked")
        self.srv.clisay.opener = lambda sid, cols, rows: self.fakes.append(FakeAttach(path=self.p1, on_text=lambda f: self.ask_tool())) \
            or self.fakes[-1]
        c = T.Client(self.srv.port)
        self.assertEqual(self.csay(c, "x"), "noadd")
        self.assertEqual(self.fakes[0].writes, [b"x", b"\x1a"], "字は打ったが Enter は送らない")
        c.close()

    def test_blocked_without_file_looks_up_by_id(self):
        """カードに file が無くても sessionId から記録を引いて見る（引けなければ noadd）。"""
        self.set_state(state="blocked")
        self.srv.clisay.take(S1)
        self.srv._cli_say_for("dev", self.lid, S1, "x", None)
        self.assertEqual(self.srv.csaid[-1][2], "ok", "記録は root の下から sessionId で引く")
        self.assertTrue(settle(self.srv.clisay))
        old = self.srv.cliall.root
        self.srv.cliall.root = os.path.join(self.root, "none")
        self.srv.clisay.take(S1)
        self.srv._cli_say_for("dev", self.lid, S1, "x", None)
        self.srv.cliall.root = old
        self.assertEqual(self.srv.csaid[-1][2], "noadd", "記録が見つからない＝断る")

    def test_b_mark_blocked(self):
        """印 b も同じ判定（blocked・番の終わり＝付く・結果の無い tool_use＝付かない・結果が来たら付く）。
        config の "cli_qb": false の形（caps cliqb を言わない＝今まで）。qb が真の形は test_pc_remote_v1892。"""
        self.srv.cliall.qb = False
        self.srv.cliall.run_every = 0
        self.set_state(state="blocked")
        self.state[0].pop("status")
        self.agents_out = json.dumps(self.state).encode()
        c = T.Client(self.srv.port)
        self.assertTrue(c.send("sessions 11").startswith("ok "))
        self.assertTrue(c.send("clisay 1").startswith("ok "))
        has_b = lambda x: x.startswith("sessions ") and self.lid in x and "b" in self.item(x, self.lid)[3]   # noqa: E731
        self.until(c, has_b)
        self.ask_tool()
        self.until(c, lambda x: x.startswith("sessions ") and self.lid in x and "b" not in self.item(x, self.lid)[3])
        with open(self.p1, "a", encoding="utf-8") as f:
            f.write(json.dumps({"type": "user", "message": {"role": "user", "content": [
                {"type": "tool_result", "tool_use_id": "toolu_x", "content": "ok"}]}}) + "\n")
        time.sleep(0.3)
        line = [x for x in c.conv if x.startswith("sessions ") and self.lid in x][-1]
        self.assertNotIn("b", self.item(line, self.lid)[3], "結果が来ても番の終わりの行が来るまでは付けない")
        with open(self.p1, "a", encoding="utf-8") as f:
            f.write(_said() + END)
        self.until(c, has_b)
        c.close()

    def test_hold_while_watching(self):
        """見ている（watch）裏の会話の attach は持って使い回す。見るのをやめた・接続が切れた時に閉じる。"""
        self.srv.cliall.live()   # 動いている会話の覚え（_cli_keep が見る）
        c = T.Client(self.srv.port)
        self.assertTrue(c.send("watch %s" % self.lid).startswith("ok "))
        self.assertEqual(self.csay(c, "一つ目"), "ok")
        self.assertEqual(self.srv.clisay.held_ids(), {S1}, "見ている会話は開いたまま持つ")
        self.assertEqual(self.csay(c, "二つ目"), "ok")
        self.assertEqual(len(self.fakes), 1, "2 回目は attach を開き直さない")
        self.assertEqual(self.fakes[0].writes, ["一つ目".encode("utf-8"), b"\r", "二つ目".encode("utf-8"), b"\r"])
        self.assertTrue(c.send("watch -").startswith("ok "))
        self.assertTrue(self._wait(lambda: self.fakes[0].closed), "見るのをやめたら閉じる")
        self.assertTrue(c.send("watch %s" % self.lid).startswith("ok "))
        self.assertEqual(self.csay(c, "三つ目"), "ok")
        self.assertEqual(len(self.fakes), 2)
        c.close()
        self.assertTrue(self._wait(lambda: self.fakes[1].closed), "接続が切れたら閉じる")
        self.assertEqual(self.srv.cli_watching, {})

    def test_hold_closed_when_not_running(self):
        self.srv.cliall.live()
        c = T.Client(self.srv.port)
        self.assertTrue(c.send("watch %s" % self.lid).startswith("ok "))
        self.assertEqual(self.csay(c, "x"), "ok")
        self.assertEqual(self.srv.clisay.held_ids(), {S1})
        self.state[0]["sessionId"] = S2   # 会話が動かなくなった
        self.agents_out = json.dumps(self.state).encode()
        self.srv.cliall.status(S1)
        self.assertTrue(self._wait(lambda: self.fakes[0].closed), "動いていない会話の attach は閉じる")
        c.close()

    def _wait(self, fn, sec=3.0):
        end = time.time() + sec
        while not fn() and time.time() < end:
            time.sleep(0.02)
        return fn()

    # ---- attach を持つ範囲を「見ている会話」から「最近送った・一覧で開いた会話」にも広げる
    def test_hold_recent_send_without_watching(self):
        pr.CLI_KEEP_RECENT_S = 300.0
        self.srv.cliall.live()
        c = T.Client(self.srv.port)
        self.assertEqual(self.csay(c, "一つ目"), "ok", "見ていない会話")
        self.assertEqual(self.srv.clisay.held_ids(), {S1}, "最近送った会話は開いたまま持つ")
        self.assertEqual(self.csay(c, "二つ目"), "ok")
        self.assertEqual(len(self.fakes), 1, "2 回目は attach を開き直さない（画面待ちを省く）")
        self.assertEqual(self.fakes[0].writes, ["一つ目".encode("utf-8"), b"\r", "二つ目".encode("utf-8"), b"\r"])
        with self.srv.lock:
            self.srv.cli_recent[S1] = time.monotonic() - pr.CLI_KEEP_RECENT_S - 1   # 最近でなくなった
        self.assertFalse(self.srv._cli_keep(S1), "見てもいない・最近でもない＝持たない")
        self.assertTrue(self._wait(lambda: self.fakes[0].closed), "見直しで閉じる")
        self.assertEqual(self.fakes[0].writes[-1], b"\x1a")
        c.close()

    def test_hold_range_watched_recent_neither(self):
        pr.CLI_KEEP_RECENT_S = 300.0
        self.srv.cliall.live()
        self.assertFalse(self.srv._cli_keep(S1), "見ていない・送っていない・開いていない＝持たない")
        self.srv._cli_recent_mark("local_" + S1)
        self.assertTrue(self.srv._cli_keep(S1), "最近の会話＝持つ（裏の会話が動いている間）")
        self.srv._cli_recent_mark("local_" + S2)   # 対話でない・動いていない会話は、最近でも持たない
        self.assertFalse(self.srv._cli_keep(S2))
        self.srv._cli_recent_mark("not-an-id")
        self.assertNotIn("not-an-id", self.srv.cli_recent, "番号の形でない物は覚えない")
        self.set_state(kind="interactive")
        self.srv.cliall.status(S1)
        self.assertFalse(self.srv._cli_keep(S1), "裏の会話でなければ持たない")

    def test_hold_opened_in_list_stays_after_unwatch(self):
        """一覧で開いた（watch・watchset した）会話は、見るのをやめた後も少しの間持てる。"""
        pr.CLI_KEEP_RECENT_S = 300.0
        self.srv.cliall.live()
        c = T.Client(self.srv.port)
        self.assertTrue(c.send("watch %s" % self.lid).startswith("ok "))
        self.assertIn(S1, self.srv.cli_recent, "開いた会話を覚える")
        self.assertTrue(c.send("watch -").startswith("ok "))
        self.assertEqual(self.srv.cli_watching.get(next(iter(self.srv.cli_watching), None), set()), set())
        self.assertTrue(self.srv._cli_keep(S1), "見るのをやめても最近開いた会話は持てる")
        c.close()

    def test_send_record_line_kind_word_ms_only(self):
        """送る操作ごとに「種類・訳の語・ms」だけの 1 行（文・題・番号は書かない）。送れなかった訳（断られた・閉じ方で別の語）も。"""
        logged = []
        old = pr.log
        pr.log = logged.append
        self.addCleanup(lambda: setattr(pr, "log", old))
        c = T.Client(self.srv.port)
        secret = "ひみつの文章です"
        self.assertEqual(self.csay(c, secret), "ok")
        self.assertTrue(settle(self.srv.clisay))
        self.ask_tool()
        self.set_state(state="blocked")
        self.assertEqual(self.csay(c, secret), "noadd")
        self.assertEqual(self.csay(c, secret, lid="local_" + "9" * 8 + "-0000-4000-8000-000000000009"), "gone")
        self.mode[0] = "strict"
        self.assertEqual(self.csay(c, secret), "stop")
        rec = [m for m in logged if m.startswith("送る記録")]
        self.assertEqual(len(rec), 4, rec)
        for m, (kind, word) in zip(rec, (("clibg", "ok"), ("clibg", "noadd"), ("none", "gone"), ("clibg", "stop"))):
            self.assertRegex(m, r"^送る記録: 種類 %s 訳 %s \d+ ms$" % (kind, word))
        self.assertFalse([m for m in logged if secret in m or S1 in m and m.startswith("送る記録")], "中身も番号も書かない")
        c.close()

    def test_send_record_word_is_sanitized(self):
        logged = []
        old = pr.log
        pr.log = logged.append
        self.addCleanup(lambda: setattr(pr, "log", old))
        self.srv._say_begin("d", self.lid, time.monotonic(), "clisay")
        self.srv._say_note("d", self.lid, "ひみつ 文章 /x")
        self.srv._say_note("d", self.lid, "ok")   # 始めが無い（_say_begin していない）＝書かない
        self.assertEqual(len(logged), 1)
        self.assertRegex(logged[0], r"^送る記録: 種類 clibg 訳 other \d+ ms$")

    def test_status_reused_in_one_send(self):
        """1 回の送りの中では claude agents --json を 1 回だけ引く（CLI_SAY_STATUS_S 使い回す）。"""
        n0 = len(self.calls)
        self.assertTrue(self.srv.clisay.take(S1))
        self.srv._cli_say_for("dev", self.lid, S1, "x", self.p1)
        self.assertEqual(self.srv.csaid[-1][2], "ok")
        self.assertEqual(len([a for a, _ in self.calls[n0:] if "agents" in a]), 1, "送る前・字の前・Enter の前で 1 回")
        self.assertTrue(settle(self.srv.clisay))

    def skills(self, *names):
        home = os.path.join(self.root, "skills")
        for n in names:
            os.makedirs(os.path.join(home, n), exist_ok=True)
            with open(os.path.join(home, n, "SKILL.md"), "w", encoding="utf-8") as f:
                f.write("---\nname: %s\ndescription: %s の手順。\n---\n本文\n" % (n, n))
        self.srv.slash = pr.SlashList(home_dir=home)

    def test_slash_for_cli_card(self):
        """印 b のカードにも「/」の一覧（スキルだけ・壊す名前と組み込みと同じ名前は出さない）。一覧にある名前だけ打つ。"""
        self.skills("example-check", "clear", "model", "logout", "review", "bug", "rename", "status", "my-learned")
        pr.slash_cli_builtins_learn(["example-check"], ["example-check", "my-learned", "compact"])   # init で知った組み込み（skills を引いた物）
        self.addCleanup(pr.SLASH_CLI_SEEN.clear)
        names = [it[0] for it in self.srv._slash_items(self.lid)]
        self.assertEqual(names, ["example-check"], "組み込み（表・init で知った物）と同じ名前・壊す名前は出さない")
        self.assertIsNone(self.srv._slash_items("local_" + S3), "裏でない会話には出さない")
        c = T.Client(self.srv.port)
        self.assertEqual(self.csay(c, "/example-check 見て"), "ok")
        self.assertTrue(settle(self.srv.clisay))
        self.assertEqual(self.fakes[-1].writes[0], "/example-check 見て".encode("utf-8"))
        for bad in ("/clear", "/model", "/logout", "/exit", "/review", "/my-learned", "/nothere", " /example-check",
                    "/example-check x\n!rm", "/example-check\n/clear", "@example-check"):
            self.assertEqual(self.csay(c, bad), "unsafe", repr(bad))
        self.srv.slash = None
        self.assertEqual(self.csay(c, "/example-check"), "unsafe", "一覧が無い受け口は今まで通り断る")
        c.close()

    def test_files_joined_for_cli_card(self):
        """📎 の「添付: <道>」の行は 1 行につないで打つ（行の頭に @ が来ない・改行は送らない）。"""
        self.skills("example-check")
        c = T.Client(self.srv.port)
        for text, typed in (("見て\n添付: C:/Users/u/.own/inbox/2026-12-12/1_a.png", "見て 添付: C:/Users/u/.own/inbox/2026-12-12/1_a.png"),
                            ("添付: C:/a.png\n添付: C:/b.txt", "添付: C:/a.png 添付: C:/b.txt"),
                            ("/example-check\n添付: C:/a.png", "/example-check 添付: C:/a.png")):
            self.assertEqual(self.csay(c, text), "ok", repr(text))
            self.assertTrue(settle(self.srv.clisay))
            self.assertEqual(self.fakes[-1].writes[0], typed.encode("utf-8"))
        for bad in ("!rm\n見て\n添付: C:/a", "@x\n見て\n添付: C:/a"):
            self.assertEqual(self.csay(c, bad), "unsafe", repr(bad))
        c.close()

    def test_trailing_backslash_and_line_separators(self):
        """最後が \\ の文は空白を足して Enter を送信に・U+2028・U+2029 は断る。"""
        self.assertEqual(pr.cli_say_flat("見て C:\\work\\"), "見て C:\\work\\ ")
        self.assertEqual(pr.cli_say_flat("見て\nC:\\work\\\n"), "見て C:\\work\\ ")
        self.assertEqual(pr.cli_say_flat("ふつう"), "ふつう")
        self.assertTrue(pr.cli_say_unsafe("x\u2028/clear"))
        self.assertTrue(pr.cli_say_unsafe("x\u2029@a"))

    def test_newlines_kept_for_cli_card(self):
        """改行は保って貼り付けの中に入れる（2 行目からの頭の / @ ! # は字のまま通る）。1 行目の頭は今まで通り断る。
        「/」で始まる文だけは今まで通り改行を空白にして 1 行で打つ。"""
        self.skills("example-check")
        c = T.Client(self.srv.port)
        for text, typed in (("見て\n二行目", "見て\n二行目"), ("  一行目\n\n  三行目  ", "  一行目\n\n  三行目  "),
                            ("\n見て\n二行目\n\n", "見て\n二行目"),
                            ("コード\n    字下げ\n/foo\n@bar\n!baz\n#qux", "コード\n    字下げ\n/foo\n@bar\n!baz\n#qux"),
                            ("パス C:\\work\\\n", "パス C:\\work\\ "),
                            ("見て\n添付: C:/a", "見て 添付: C:/a"),   # 添付の行だけの文は今まで通り 1 行につなぐ（cli_say_join）
                            ("/example-check 見て\nこれも", "/example-check 見て これも"),
                            ("見て\n添付: C:/a.png\nそれと", "見て\n添付: C:/a.png\nそれと")):
            self.assertEqual(self.csay(c, text), "ok", repr(text))
            self.assertTrue(settle(self.srv.clisay))
            self.assertEqual(self.fakes[-1].writes[0], typed.encode("utf-8"), repr(text))
            raw = b"".join(self.fakes[-1].raw_writes)
            if "\n" in typed:
                self.assertTrue(raw.startswith(pr.CLI_PASTE_BEGIN) and pr.CLI_PASTE_END in raw, "改行のある文は貼り付けで包む")
            else:
                self.assertNotIn(b"\n", raw)
        for bad in ("!rm\n見て", "  /clear\n見て", "#覚えて\n見て", "＠x\n見て", "見て\r\n二行目", "見て\na\x85b",
                    "/example-check\n#x", "/example-check x\n!rm", "見て\n%s二行目" % chr(0x202e), "見て\n二行目\x1b[0m", "見て\n二行目\t"):
            self.assertEqual(self.csay(c, bad), "unsafe", repr(bad))
        # 長さの上限はつないだ後で見る（改行を空白にしても長さは変わらない）
        self.assertTrue(c.send("csay %s %s" % (self.lid, pr.label_b64("あ\n" * (pr.SAY_MAX // 2 + 1)))).startswith("ng"))
        c.close()

    def test_caps_clisaynl2(self):
        self.assertIn(" clisaynl2", self.srv.caps())
        self.assertIn(" clisaynl ", self.srv.caps(), "古い端末のために clisaynl も言い続ける")
        self.assertNotIn(" clisaynl2", self.srv.caps(route="ble"))
        del self.srv.clisay_ok
        self.assertNotIn(" clisaynl2", self.srv.caps())

    def test_nl_unit(self):
        self.assertEqual(pr.cli_say_nl("\n一\n  二 \n\n三\n\n"), "一\n  二 \n\n三")
        self.assertEqual(pr.cli_say_nl("見て\nC:\\work\\\n"), "見て\nC:\\work\\ ")
        self.assertEqual(pr.cli_say_nl("ふつう"), "ふつう")
        for good in ("一\n/x\n@y\n!z\n#w\n＠v\n！u", "\n\n一\n二"):
            self.assertFalse(pr.cli_say_unsafe(good, nl=True), repr(good))
        for bad in ("!x\n二", "\n\n/x\n二", "#x", "一\r\n二", "一\u2028二", "一\n二\x85", "", "\n\n"):
            self.assertTrue(pr.cli_say_unsafe(bad, nl=True), repr(bad))

    def test_caps_clisaynl(self):
        self.assertIn(" clisaynl", self.srv.caps())
        self.assertNotIn(" clisaynl", self.srv.caps(route="ble"))
        del self.srv.clisay_ok
        self.assertNotIn(" clisaynl", self.srv.caps(), "clisay を言わない受け口・接続は言わない")

    def test_caps_clisay2(self):
        self.assertIn(" clisay2", self.srv.caps())
        self.assertNotIn(" clisay2", self.srv.caps(route="ble"))
        del self.srv.clisay_ok
        self.assertNotIn(" clisay2", self.srv.caps(), "clisay を言わない受け口・接続は言わない")

    def test_strict_rechecked_in_thread(self):
        """csay を受けた後に strict になった＝裏のスレッドが打つ前に見直して stop。"""
        def opener(sid, cols, rows):
            self.mode[0] = "strict"
            f = FakeAttach(path=self.p1)
            self.fakes.append(f)
            return f
        self.srv.clisay.opener = opener
        c = T.Client(self.srv.port)
        self.assertEqual(self.csay(c, "x"), "stop")
        self.assertEqual(self.fakes[0].writes, [b"\x1a"], "何も打たない")
        c.close()

    def test_busy_while_sending(self):
        c = T.Client(self.srv.port)
        self.assertTrue(self.srv.clisay.take(S1))
        self.assertEqual(self.csay(c, "x"), "busy", "その会話へ送っている最中は busy")
        self.srv.clisay.drop(S1)
        self.assertEqual(self.csay(c, "x"), "ok")
        c.close()

    def test_deelev(self):
        self.srv.clisay.opener = lambda sid, cols, rows: (_ for _ in ()).throw(pr.TermSpawnError("deelev", "integrity"))
        c = T.Client(self.srv.port)
        self.assertEqual(self.csay(c, "x"), "deelev", "普段の権限へ落とせない時は送らずに断る")
        c.close()

    def test_old_receiver_read_only(self):
        self.srv.clisay = None
        del self.srv.clisay_ok
        c = T.Client(self.srv.port)
        self.assertEqual(self.csay(c, "x"), "ro", "送る係が無い受け口は今まで通り読むだけ")
        c.close()

    def test_no_text_in_log(self):
        logged = []
        old = pr.log
        pr.log = lambda m: logged.append(m)
        try:
            c = T.Client(self.srv.port)
            self.assertEqual(self.csay(c, "ひみつの文"), "ok")
            c.close()
        finally:
            pr.log = old
        self.assertFalse(any("ひみつ" in m for m in logged), logged)
        self.assertTrue(any("CLI の会話へ送る" in m and "→ ok" in m for m in logged), logged)


if __name__ == "__main__":
    unittest.main()
