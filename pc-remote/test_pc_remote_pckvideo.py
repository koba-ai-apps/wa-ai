# -*- coding: utf-8 -*-
"""PC 版の画面共有の動画（caps pcvideo）: 範囲の引き伸ばし・止まった後の仕上げと続きの画像・鍵の画像の頼み・仕上げの大きさと速さ・
毎秒の枚数・詰まりの見方・caps と vage の行。古い端末とスマホの動きが変わらない事も。偽の撮り手・偽の SendInput だけ。

    python -m unittest test_pc_remote_pckvideo   （pc-remote の中で）
"""
import os
import sys
import threading
import time
import unittest
from unittest import mock

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import pc_remote as pr  # noqa: E402
import test_pc_remote as base  # noqa: E402
import test_pc_remote_pckeys as keys  # noqa: E402
import test_pc_remote_pckroi as roi  # noqa: E402

Clock = base.Clock


class VideoGrab(roi.Grab):
    """範囲を切れて動画にもできる偽の撮り手（venc は鍵の画像かを返す）。"""

    def __init__(self):
        super().__init__()
        self.grows, self.vencs, self.small = [], [], False
        self.rois, self.vends, self.venc_raise = [], [], None

    def shot(self, mode, maxw, even=False, roi=None, grow=True):
        self.grows.append(grow)
        self.rois.append(roi)
        reg, size, digest, im = super().shot(mode, maxw, roi=roi, grow=grow)
        if even:
            size = (size[0] & ~1, size[1] & ~1)
        return reg, size, digest, im

    def venc(self, im, sid, kbps, fps, key):
        if self.venc_raise is not None:
            raise self.venc_raise("偽の作り手")
        first = not self.vencs
        self.vencs.append((kbps, fps, key))
        return (b"IDR" if key or first else b"P") + bytes(im), key or first, True

    def still(self, reg, maxw, q=90, budget=None):
        size, data = super().still(reg, maxw, q, budget)
        return ((size[0] // 2, size[1] // 2) if self.small else size), data

    def vend(self, sid):
        self.vends.append(sid)


class FeedTest(unittest.TestCase):
    def setUp(self):
        self.clock, self.grab = Clock(), VideoGrab()

    def feed(self, pck=True, route="wifi"):
        f = pr.ScreenFeed(self.grab, route, clock=self.clock, write=lambda m: None)
        f.still_spawn = lambda fn: fn()
        f.pck = pck
        self.addCleanup(f.close)
        return f

    def run_for(self, f, secs, v="v", roi=None, step=0.05):
        """secs の間、撮る → 送る → 受けた、を回して送った画像を集める。"""
        got = []
        for _ in range(int(round(secs / step))):
            self.clock.t += step
            f.step()
            while True:
                fr = f.take()
                if fr is None:
                    break
                f.sent()
                got.append(fr)
            f.want(f.fid, "full", 80, 1280, v, roi=roi)
        return got

    def test_a_still_follows_the_video_and_the_next_video_picture_is_not_a_key(self):
        f = self.feed()
        f.want(0, "full", 80, 1280, "v")
        first = self.run_for(f, 0.05)
        self.assertEqual([(x[4], x[5]) for x in first], [("v", True)], "始めは鍵の絵")
        got = self.run_for(f, 2.0)
        kinds = [x[4] for x in got]
        self.assertEqual(kinds.count("j"), 1, kinds)
        self.assertEqual(kinds[-1], "j", "作り直しの後に仕上げの 1 枚だけ")
        self.assertEqual(got[-1][3], b"STILL")
        self.assertEqual(self.grab.stills[0][2], pr.STILL_Q, "色を間引かない質の高い絵")
        self.assertEqual(self.run_for(f, 3.0), [], "止まった画面は送り直さない")
        self.grab.content = b"b"
        nxt = self.run_for(f, 0.05)
        self.assertEqual([(x[4], x[5]) for x in nxt], [("v", False)], "仕上げは動画の続きに含まれない＝鍵の絵でなくてよい")

    def test_a_key_asked_while_the_still_is_shown_is_made(self):
        f = self.feed()
        f.want(0, "full", 80, 1280, "v")
        self.run_for(f, 2.0)
        self.assertEqual(f.last_kind, "j")
        f.want(f.fid, "full", 80, 1280, "vk")
        got = self.run_for(f, 0.05)
        self.assertEqual([(x[4], x[5]) for x in got], [("v", True)])

    def test_the_phone_video_gets_no_still_and_keeps_its_range(self):
        part = (2500, 2500, 5000, 5000)
        f = self.feed(pck=False)
        f.want(0, "full", 80, 1280, "v", roi=part)
        got = self.run_for(f, 2.0, roi=part)
        self.assertNotIn("j", [x[4] for x in got])
        self.assertEqual(self.grab.stills, [])
        self.assertEqual(set(self.grab.grows), {True}, "スマホの範囲は今まで通り大きくしてよい")
        self.grab.grows.clear()
        f = self.feed()
        f.want(0, "full", 80, 1280, "v", roi=part)
        self.run_for(f, 0.2, roi=part)
        self.assertEqual(set(self.grab.grows), {False}, "PC 版は切った所を引き伸ばさない")

    def test_a_still_that_would_have_to_be_shrunk_is_not_sent_in_video_but_is_in_jpeg(self):
        self.grab.small = True
        f = self.feed()
        f.want(0, "full", 80, 1280, "v")
        self.assertNotIn("j", [x[4] for x in self.run_for(f, 3.0)], "縮めた仕上げは動画の字よりぼける")
        self.assertEqual(len(self.grab.stills), 1, "同じ中身では撮り直さない")
        self.grab.content = b"b"
        f = self.feed()
        f.want(0, "full", 80, 1280)
        self.assertIn(b"STILL", [x[3] for x in self.run_for(f, 3.0, v=None)], "静止画の接続は今まで通り")

    def test_the_still_budget_follows_the_measured_speed_of_the_path(self):
        f = self.feed()
        self.assertEqual(f.pck_still_budget(), pr.PCK_STILL_MAX_BYTES, "分からない間は上限")
        self.assertGreaterEqual(pr.PCK_RATE_FROM, 256 * 1024, "小さい絵は往復の遅れが量より大きい")
        for rate, want in ((4_000_000, int(4_000_000 * pr.PCK_STILL_SEND_S)), (300_000, pr.PCK_STILL_MIN_BYTES), (10_000, None),
                           (10 ** 9, pr.PCK_STILL_MAX_BYTES)):
            f.sent_sizes = {3: (self.clock() - 1.0, 70_000), 4: (self.clock() - 1.0, rate), 9: (self.clock(), 5)}
            with f.cv:
                f._pck_rate(5)
            if rate >= pr.PCK_RATE_FROM:
                self.assertEqual(f.pck_still_budget(), max(pr.PCK_STILL_MIN_BYTES, min(want, pr.PCK_STILL_MAX_BYTES)), rate)
            else:
                self.assertEqual(f.pck_rate, 300_000.0, "小さい絵では見積もりを替えない")
            self.assertEqual(list(f.sent_sizes), [9], "受けた分は忘れる")
        f.pck_rate = 100_000
        self.assertEqual(f.pck_still_budget(), pr.PCK_STILL_MIN_BYTES)
        # 流れの中でも: 大きい画像が受けられるまでの時間から見積もる
        self.grab.content = b"x" * 400_000
        f = self.feed()
        f.want(0, "full", 80, 1280, "v")
        self.clock.t += 0.05
        f.step()
        fr = f.take()
        f.sent()
        self.clock.t += 0.2
        f.want(fr[0], "full", 80, 1280, "v")
        self.assertAlmostEqual(f.pck_rate, len(fr[3]) / 0.2, delta=1.0)

    def acked(self, f, fid, size, sec):
        """sec 秒前に送り始めた size バイトの画像 fid が受けられた、と見積もりに入れる。"""
        f.sent_sizes = {fid: (self.clock() - sec, size)}
        with f.cv:
            f._pck_rate(fid)

    def test_one_slow_measurement_does_not_stop_the_stills_for_good(self):
        """一度の遅い測りは PCK_RATE_KEEP_S で使わなくなる＝仕上げが止まり続けない。"""
        self.grab.big = b"S" * 1_200_000
        f = self.feed()
        self.acked(f, 1, 1_000_000, 3.0)   # 一度だけ約 333 KB/秒
        self.assertEqual(f.pck_still_budget(), pr.PCK_STILL_MIN_BYTES)
        f.want(0, "full", 80, 1280, "v")
        self.assertNotIn("j", [x[4] for x in self.run_for(f, 3.0)], "遅いと測った道には大きい仕上げを送らない")
        self.run_for(f, pr.PCK_RATE_KEEP_S)
        self.assertEqual(f.pck_still_budget(), 1_500_000, "古くなった後は控えめな上限で測り直す")
        self.grab.content = b"b"
        self.assertIn("j", [x[4] for x in self.run_for(f, 3.0)])
        self.assertGreater(f.pck_still_budget(), pr.PCK_STILL_PROBE_BYTES, "送れた仕上げで測り直す")

    def test_the_budget_after_the_estimate_is_old_follows_how_fast_the_path_was(self):
        """古くなった後の上限: 遅かった道は 1.5 MB から・速かった道は 3 MB。"""
        f = self.feed()
        for rate, want in ((333_000, 1_500_000), (1_250_000, 1_875_000), (10_000_000, pr.PCK_STILL_PROBE_BYTES)):
            f.pck_rate, f.pck_rate_at = rate, self.clock() - pr.PCK_RATE_KEEP_S - 1
            self.assertEqual(f.pck_still_budget(), want, rate)
        self.assertEqual(pr.PCK_STILL_PROBE_BYTES, 3000000)

    def test_a_picture_left_unacked_when_the_view_stops_is_not_measured_later(self):
        """映すのを止めた時に受けられていない大きい画像を、後で止めていた時間ごと測らない。"""
        for how in ("off", "時間切れ"):
            self.grab.content = b"x" * 400_000
            f = self.feed()
            f.want(0, "full", 80, 1280, "v")
            self.clock.t += 0.05
            f.step()
            self.assertIsNotNone(f.take())
            f.sent()
            if how == "off":
                f.want(0, "off", 80, 1280)
            else:
                self.clock.t += pr.SCREEN_WANT_S + 0.1
                f.step()
            self.clock.t += 10
            self.grab.content = b"y"
            f.want(0, "full", 80, 1280, "v")
            self.assertEqual(len(self.run_for(f, 0.05)), 1, how)
            self.assertIsNone(f.pck_rate, how)

    def test_the_shadow_of_a_still_is_capped(self):
        """道がとても遅いと見積もっていても、仕上げの影（往復も溜まりも見ない間）は数秒まで。"""
        self.grab.big = b"S" * 400_000
        f = self.feed()
        f.pck_rate, f.pck_rate_at = 1000.0, self.clock()   # 量÷速さ＝400 秒
        f.want(0, "full", 80, 1280, "v")
        self.assertIn("j", [x[4] for x in self.run_for(f, 2.0)])
        self.assertLessEqual(f.still_shadow_until - self.clock(), pr.PCK_SHADOW_MAX_S + 1.0)
        self.assertLessEqual(pr.PCK_SHADOW_MAX_S, 5.0)

    def test_stills_thrown_away_while_something_keeps_moving_are_taken_less_often(self):
        """回る印が動き続ける間: 撮っている間に動いて捨てた回も、次の仕上げまでの間を延ばす。"""
        f = self.feed()
        jobs, captures = [], 0
        f.still_spawn = lambda fn: jobs.append((self.clock() + 0.15, fn))   # 撮って固めるのに 0.15 秒
        f.want(0, "full", 80, 1280, "v")
        for i in range(1500):   # 30 秒・0.1 秒ごとに 4 通りの中身が回る
            self.clock.t += 0.02
            for job in [j for j in jobs if j[0] <= self.clock()]:
                jobs.remove(job)
                job[1]()
                captures += 1
            if i % 5 == 0:
                self.grab.content = b"s%d" % (i // 5 % 4)
            f.step()
            while f.take() is not None:
                f.sent()
            f.want(f.fid, "full", 80, 1280, "v")
        self.assertGreaterEqual(captures, 2, "撮りはする")
        self.assertLessEqual(captures, 7, "2・4・8・16 秒おき")

    def test_small_pictures_only_raise_the_speed_estimate(self):
        """小さい画像は実際より低く出る＝上限が上がる時だけ使う。"""
        f = self.feed()
        self.acked(f, 1, 200_000, 0.02)
        self.assertIsNone(f.pck_rate, "大きい絵で一度も測っていなければ、今まで通り上限いっぱい")
        self.acked(f, 2, 1_000_000, 3.0)
        self.acked(f, 3, 10_000, 0.5)
        self.assertAlmostEqual(f.pck_rate, 1_000_000 / 3.0, delta=1.0, msg="小さい絵で下げない")
        self.assertEqual(f.pck_still_budget(), pr.PCK_STILL_MIN_BYTES)
        self.acked(f, 4, 200_000, 0.02)   # 小さい画像でも約 10 MB/秒は通った
        self.assertAlmostEqual(f.pck_still_budget(), 10_000_000 * pr.PCK_STILL_SEND_S, delta=1000)
        self.clock.t += pr.PCK_RATE_KEEP_S + 1
        self.acked(f, 5, 10_000, 0.5)
        self.assertEqual(f.pck_still_budget(), pr.PCK_STILL_PROBE_BYTES, "古くなった後も、小さい遅い絵では上限を下げない")

    def test_large_pictures_are_30_per_second_only_for_the_pc(self):
        pc, phone = self.feed(), self.feed(pck=False)
        for size, want in (((1184, 1332), 60), ((1920, 1080), 60), ((2370, 1590), 30), ((2276, 2560), 30)):
            self.assertEqual(pc._vfps(size), want, size)
        self.assertEqual(phone._vfps((2370, 1590)), 60, "スマホは今まで通り")

    def test_a_pc_video_slows_down_when_the_round_trip_grows(self):
        for pck, slower in ((True, True), (False, False)):
            f = self.feed(pck=pck)
            f.video = True
            for i in range(200):   # ふだんの往復 20ms → 途中から 400ms（道に溜まっている）
                self.clock.t += 0.05
                with f.cv:
                    f._rtt(0.02 if i < 60 else 0.4)
                    f._adapt(False)
            self.assertEqual(f.kscale < 1.0, slower, (pck, f.kscale))


    def pipe(self, f, plan, still_rtt=0.4, video_rtt=0.02, step=1 / 60):
        """往復の時間のある偽の道。plan＝(秒, 中身が替わり続けるか) の並び。仕上げ（"j"）は still_rtt・ほかは video_rtt で受けたが届き、
        道は順番どおり（後ろの画像は前の画像より先に届かない）。返り値＝送った画像の (時刻, 番号, 種類)。"""
        due, sent, seen, n = [], [], 0, 0
        ack, last = 0, 0.0
        for secs, moving in plan:
            end = self.clock.t + secs
            while self.clock.t < end - 1e-9:
                self.clock.t += step
                while due and due[0][0] <= self.clock.t:
                    ack = due.pop(0)[1]
                f.want(ack, "full", 80, 1280, "v")
                if moving:
                    n += 1
                    self.grab.content = b"m%d" % n
                f.step()
                while True:
                    fr = f.take()
                    if fr is None:
                        break
                    f.sent()
                    last = max(last, self.clock.t + (still_rtt if fr[4] == "j" else video_rtt))
                    due.append((last, fr[0]))
                    sent.append((self.clock.t, fr[0], fr[4]))
        return sent

    def test_stills_with_a_long_round_trip_do_not_lower_the_quality(self):
        """止まる→仕上げの 1 枚→動く、のくり返しで画質が下がり続けない（仕上げの往復は動画の往復の見積もりに入れない）。"""
        self.grab.big = b"S" * 500_000   # 0.4 秒かかる大きさの仕上げ
        for pause in (1.5, 0.45):   # 0.45＝仕上げを送っている最中に動き出す（後ろの画像の遅れも溜まりと数えない）
            self.clock = Clock()
            self.grab.stills.clear()
            f = self.feed()
            f.want(0, "full", 80, 1280, "v")
            plan = [(1.0, True), (1.5, False)] * 4 + [(1.0, True), (pause, False)] * 20
            sent = self.pipe(f, plan)
            stills = sum(1 for x in sent if x[2] == "j")
            if pause > 1:
                self.assertGreaterEqual(stills, 20, "仕上げは毎回出ている")
            self.assertGreater(stills, 3, pause)
            self.assertEqual(f.kscale, 1.0, pause)

    def test_stills_slower_than_estimated_still_do_not_count_as_a_round_trip(self):
        """道の速さの見積もりより仕上げが遅い（影が先に切れる）時も、仕上げ自身の往復は数えない。"""
        self.grab.big = b"S" * 100_000   # 見積もりに使わない大きさ＝速さは分からないまま
        f = self.feed()
        f.want(0, "full", 80, 1280, "v")
        sent = self.pipe(f, [(1.0, True), (1.5, False)] * 20)
        self.assertGreaterEqual(sum(1 for x in sent if x[2] == "j"), 20)
        self.assertEqual(f.kscale, 1.0)

    def test_pictures_queued_behind_a_long_still_do_not_look_like_a_crowded_path(self):
        """仕上げを送り切る前に動き出すと、後ろの画像は仕上げを待つ＝その遅れでは速さを下げない。"""
        self.grab.big = b"S" * 450_000   # 細い道の上限（500 KB）に収まる・1 秒かかる
        f = self.feed()
        f._pck_measure = lambda acked: None   # 速い段のまま（段が下がると、こんなに重い仕上げは出さない）
        f.want(0, "full", 80, 1280, "v")
        sent = self.pipe(f, [(1.0, True), (1.5, False)] * 3 + [(1.0, True), (0.45, False)] * 20, still_rtt=1.0)
        self.assertGreater(sum(1 for x in sent if x[2] == "j"), 5)
        self.assertEqual(f.kscale, 1.0)

    def test_a_crowded_path_still_slows_the_pc_video_right_after_a_still(self):
        """影は仕上げを送り切るまでだけ＝その後の道の溜まりは今まで通り見る。"""
        self.grab.big = b"S" * 500_000
        f = self.feed()
        f.want(0, "full", 80, 1280, "v")
        self.pipe(f, [(1.0, True), (1.5, False)] * 2)
        self.pipe(f, [(4.0, True)], video_rtt=0.5)
        self.assertLess(f.kscale, 1.0)

    def test_a_server_that_cannot_make_video_keeps_the_range_and_the_still(self):
        """作り手が動画を作れない（vfail）＝JPEG。範囲も仕上げも静止画の接続と同じに効く。"""
        part = (2500, 2500, 5000, 5000)
        self.grab.venc_raise = pr.VideoFail
        f = self.feed()
        f.want(0, "full", 80, 1280, "v", roi=part)
        got = self.run_for(f, 2.0, roi=part)
        self.assertTrue(f.vfail)
        self.assertEqual(set(x[4] for x in got), {"j"})
        self.assertEqual(set(self.grab.rois), {part}, "範囲は JPEG になっても撮る所に伝える")
        self.assertEqual(set(self.grab.grows), {False})
        self.assertEqual([x[3] for x in got][-1], b"STILL", "止まったら仕上げ")

    def test_a_grabber_that_cannot_make_this_picture_does_not_resend_the_same_jpeg(self):
        """速い撮り手が使えない間（NotCapImg）の止まった画面で、同じ JPEG を送り続けない。"""
        self.grab.venc_raise = pr.NotCapImg
        f = self.feed()
        f.want(0, "full", 80, 1280, "v")
        got = self.run_for(f, 3.0)
        jpegs = [x for x in got if x[3] != b"STILL"]
        self.assertEqual(len(jpegs), 1, [x[4] for x in got])
        f.want(f.fid, "full", 80, 1280, "vk")
        got = self.run_for(f, 1.0)
        self.assertEqual(len([x for x in got if x[3] != b"STILL"]), 1, "鍵の絵の頼みには 1 枚だけ応える")

    def test_small_changes_after_a_still_go_out_at_once_in_video(self):
        f = self.feed()
        f.want(0, "full", 80, 1280, "v")
        self.run_for(f, 2.0)
        self.grab.content = b"b"
        self.run_for(f, 3.0)
        self.assertEqual(f.last_kind, "j", "止まったら仕上げ")
        delays, stills, state = [], 0, b"a"
        for _ in range(60):   # 回る印・点滅: 0.5 秒ごとに 2 つの中身が入れ替わる
            self.grab.content = state
            state = b"b" if state == b"a" else b"a"
            got = self.run_for(f, 0.05)
            delays.append(any(x[4] == "v" for x in got))
            stills += sum(1 for x in got + self.run_for(f, 0.45) if x[4] == "j")
        self.assertTrue(all(delays), "小さな変化は次の撮りで動画の絵になる: %r" % delays)
        self.assertLessEqual(stills, 8, "仕上げは間を延ばして送り過ぎない（30 秒で 2・4・8・16 秒おき）")
        self.assertGreaterEqual(stills, 2, "止まった合間の仕上げは出る")

    def test_the_encoder_is_closed_30_seconds_after_the_view_stops_and_opened_again(self):
        f = self.feed()
        f.want(0, "full", 80, 1280, "v")
        self.run_for(f, 0.3)
        self.assertIsNotNone(f.vsid)
        sid = f.vsid
        for wait in (pr.SCREEN_WANT_S + 0.1, pr.PCK_VEND_S - 1.0):
            self.clock.t += wait
            f.step()
            self.assertEqual(self.grab.vends, [], wait)
        self.clock.t += 1.5
        f.step()
        self.assertEqual(self.grab.vends, [sid])
        self.clock.t += 40
        f.step()
        self.assertEqual(self.grab.vends, [sid], "閉じるのは 1 回")
        f.want(0, "full", 80, 1280, "v")
        got = self.run_for(f, 0.05)
        self.assertEqual([(x[4], x[5]) for x in got], [("v", True)], "また見た時は鍵の絵から")
        self.assertEqual(f.vsid, sid)
        phone = self.feed(pck=False)
        phone.want(0, "full", 80, 1280, "v")
        self.run_for(phone, 0.3)
        self.grab.vends.clear()
        self.clock.t += pr.PCK_VEND_S + 10
        phone.step()
        self.clock.t += pr.PCK_VEND_S + 10
        phone.step()
        self.assertEqual(self.grab.vends, [], "スマホは今まで通り")

    def test_a_still_capture_in_video_that_saw_a_change_is_not_sent(self):
        f = self.feed()
        f.want(0, "full", 80, 1280, "v")
        self.run_for(f, 2.0)
        self.grab.content = b"b"
        self.run_for(f, 2.5)
        jobs = []
        f.still_spawn = jobs.append
        self.grab.content = b"a"   # 前に出した中身に戻る＝小さな変化（大きな変化の時は元から撮り直す）
        self.run_for(f, 3.0)
        self.assertEqual(len(jobs), 1)
        self.grab.content = b"b"
        self.run_for(f, 0.3)
        jobs.pop()()
        self.assertEqual([x for x in self.run_for(f, 0.05) if x[4] == "j"], [], "撮る間に動画で追った＝古い仕上げは出さない")

    def test_a_new_size_shows_a_sharp_jpeg_while_the_encoder_reopens(self):
        """大きさが替わる（作り手の開き直し）: 先に色を間引かない JPEG を 1 枚。新しい大きさの動画の画像より後には出さない。"""
        self.grab.big = b"S" * 1000
        f = self.feed()
        f.want(0, "full", 80, 1280, "v")
        self.run_for(f, 2.0)
        self.grab.stills.clear()
        self.grab.content = b"b"
        f.want(f.fid, "full", 80, 800, "v")
        self.clock.t += 0.05
        f.step()
        first = []
        while True:
            fr = f.take()
            if fr is None:
                break
            f.sent()
            first.append((fr[4], fr[1] <= 800 and fr[2] <= 800))
        self.assertEqual(first, [("j", True), ("v", True)], "JPEG が先・動画の鍵の絵が続く")
        self.assertEqual(len(self.grab.stills), 1)
        # 作り手が先に返った（JPEG が遅い）時は、JPEG を出さない
        jobs = []
        f.still_spawn = jobs.append
        f.want(f.fid, "full", 80, 1280, "v")
        got = self.run_for(f, 0.05)
        self.assertEqual([x[4] for x in got], ["v"])
        jobs.pop()()
        self.assertEqual([x[4] for x in self.run_for(f, 0.05) if x[4] == "j"], [], "新しい大きさの動画の絵の後には出さない")

    def test_the_bridge_jpeg_is_skipped_when_it_would_not_help(self):
        for why in ("細い道", "期限切れの細い道", "縮めないと収まらない", "Tailscale", "スマホ"):
            # 細い道: 上限には収まるが、この速さでは PCK_BRIDGE_SEND_S で送れない大きさ（見積もりが古くなった後も同じ）
            narrow = why.endswith("細い道")
            self.grab.big = b"S" * 400_000 if narrow else b"S"
            self.grab.small = why == "縮めないと収まらない"
            f = self.feed(pck=why != "スマホ", route="ts" if why == "Tailscale" else "wifi")
            f.want(0, "full", 80, 1280, "v")
            self.run_for(f, 2.0)
            old = pr.PCK_RATE_KEEP_S + 1 if why == "期限切れの細い道" else 0
            f.pck_rate, f.pck_rate_at = (1_000_000 if narrow else None), self.clock() - old
            self.grab.content = why.encode("utf-8")
            f.want(f.fid, "full", 80, 800, "v")
            got = self.run_for(f, 0.05)
            self.assertEqual([x[4] for x in got], ["v"], why)

    def test_a_pc_video_record_line_tells_the_scale_and_the_queue(self):
        lines = []
        f = pr.ScreenFeed(self.grab, "wifi", clock=self.clock, write=lines.append)
        self.addCleanup(f.close)
        f.pck, f.video = True, True
        f.meter.line = lambda: "test"
        f.send_t0 = 0.0
        f.sent()
        self.assertIn("速さの倍率", lines[-1])
        self.assertIn("溜まり", lines[-1])
        f.pck = False
        f.sent()
        self.assertNotIn("速さの倍率", lines[-1], "スマホの LAN の行は今まで通り")


class ServerTest(keys.ServerTest):
    """caps と vage の行（`keys.ServerTest` のサーバーの組み方を借りる・そちらの試験はここでは回さない）。"""

    def test_caps_say_pcvideo_only_where_the_pc_video_works(self):
        video = VideoGrab()
        video.fail = False
        p = self.pc(srv=self.serve(screen=video))
        self.assertIn("pcvideo", p.caps())
        self.assertNotIn("pcvideo", self.pc().caps(), "動画も仕上げも作れない撮り手")
        self.assertNotIn("pcvideo", self.pc(srv=self.serve(screen=roi.Grab())).caps(), "仕上げは撮れるが動画を作れない撮り手")

    def test_the_age_line_goes_only_to_pckeys_connections_before_the_area_line(self):
        p = self.pc()
        fid = self.view(p)
        i = next(k for k, x in enumerate(p.got) if x.startswith("frame %d " % fid))
        self.assertTrue(p.got[i - 2].startswith("vage %d " % fid), p.got[i - 3:i + 1])
        self.assertTrue(p.got[i - 1].startswith("parea %d " % fid))
        phone = self.phone()
        self.view(phone)
        self.assertEqual(phone.lines("vage"), [])


for _name in [n for n in dir(keys.ServerTest) if n.startswith("test_")]:
    setattr(ServerTest, _name, None)   # 呼べない物は unittest が試験に数えない


if __name__ == "__main__":
    unittest.main()
