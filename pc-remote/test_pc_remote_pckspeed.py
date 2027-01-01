# -*- coding: utf-8 -*-
"""PC 版（pckeys）の画面共有の道の段（測った速さと往復で 細い・中くらい・速い）の試験。偽の撮り手と偽の道だけ。

    python -m unittest test_pc_remote_pckspeed   （pc-remote の中で）
"""
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import pc_remote as pr  # noqa: E402
import test_pc_remote as base  # noqa: E402
import test_pc_remote_pckroi as roi  # noqa: E402

Clock = base.Clock
SCREEN = (0, 0, 2560, 1440)


def weight(size, q):
    """字の多い画面の JPEG のおよその量（2560x1440 の質 80 で 450KB）。"""
    return int(size[0] * size[1] * 0.122 * (q / 80.0) ** 2)


class Grab(roi.Grab):
    """大きさと質に比例した量を返す偽の撮り手（仕上げは 1.3 倍）。"""

    def region(self, mode):
        return SCREEN

    def encode(self, im, q):
        return b"J" * weight(self.last, q)

    def shot(self, mode, maxw, roi=None, grow=True):
        got = super().shot(mode, maxw, roi=roi, grow=grow)
        self.last = got[1]
        return got

    KEEPSIZE = True

    def still(self, reg, maxw, q=90, budget=None, keep=False):
        """本物の keep と同じ: 収まらなければ質を下げる（大きさは変えない）。"""
        size = pr.fit_size(reg[2], reg[3], maxw)
        for down in (0, 10, 20, 35) if keep else (0,):
            data = b"S" * int(weight(size, q - down) * 1.3)
            if not budget or len(data) <= budget:
                break
        self.stills.append((size, q, budget, len(data)))
        return size, data


class SpeedTest(unittest.TestCase):
    def setUp(self):
        self.clock, self.grab = Clock(), Grab()
        self.lines = []

    def feed(self, route="ts", pck=True):
        f = pr.ScreenFeed(self.grab, route, clock=self.clock, write=self.lines.append)
        f.still_spawn = lambda fn: fn()
        f.pck = pck
        self.addCleanup(f.close)
        return f

    def drive(self, f, secs, bps, rtt, moving=True, decode=0.012, step=0.002, w=2560, q=80):
        """PC 版の動き: 受けた番号が進んだら view を言い直す（ほかは 1 秒ごと）。道は速さ bps（バイト/秒）と往復 rtt で順番どおり。
        返り値＝送った画像の (送った時刻, 番号, 幅, バイト, 種類)。"""
        start, end = self.clock.t, self.clock.t + secs
        due, sent, line, said, ack, n = getattr(self, "due", []), [], getattr(self, "line", 0.0), -1e9, getattr(self, "ack", 0), 0
        while self.clock.t < end:
            self.clock.t += step
            new = False
            while due and due[0][0] <= self.clock.t:
                ack, new = due.pop(0)[1], True
            if new or self.clock.t - said >= 1.0:
                said = self.clock.t
                f.want(ack, "full", q, w, None)
            if moving and int((self.clock.t - start) * 30) != n:
                n = int((self.clock.t - start) * 30)
                self.grab.content = b"m%d" % int(self.clock.t * 1000)
            f.step()
            while True:
                fr = f.take()
                if fr is None:
                    break
                f.sent()
                size = len(fr[3])
                line = max(line, self.clock.t + rtt / 2) + size / bps
                due.append((line + rtt / 2 + decode, fr[0]))
                sent.append((self.clock.t, fr[0], fr[1], size, fr[4]))
        self.line, self.ack, self.due = line, ack, due
        return sent

    def test_a_fast_tailscale_path_becomes_wifi_like_within_two_seconds(self):
        f = self.feed()
        t0 = self.clock.t
        sent = self.drive(f, 2.0, 40e6, 0.004)
        self.assertEqual((f._plv(), f._rk()), (pr.PCK_FAST, "wifi"))
        self.assertEqual(sent[0][2], 1920, "始めは中くらい")
        full = [x for x in sent if x[2] == 2560]
        self.assertTrue(full and full[0][0] - t0 < 1.0, sent[:4])
        self.assertEqual((f._jgap(), f.window(False)), (pr.SCREEN_GAP_S["wifi"], 2))
        later = self.drive(f, 2.0, 40e6, 0.004)
        self.assertGreater(len(later) / 2.0, 15, "Wi-Fi と同じ毎秒の枚数")
        self.assertEqual(f.q, 80, "質は頼まれたまま")
        # 止まったら元の大きさで質 90
        self.grab.stills.clear()
        self.drive(f, 2.0, 40e6, 0.004, moving=False)
        self.assertEqual(self.grab.stills[-1][:3], ((2560, 1440), pr.STILL_Q, pr.PCK_STILL_MAX_BYTES))

    def test_forty_megabits_is_medium_for_still_pictures_and_fast_for_video(self):
        """40 Mbps: 静止画の接続は中くらいのまま（全体の大きさの JPEG は操作が重くなる）・動画の接続は速い。止まれば元の大きさ。"""
        f = self.feed()
        self.drive(f, 4.0, 40e6 / 8, 0.02)
        self.assertEqual(f._plv(), pr.PCK_MID)
        moving = self.drive(f, 3.0, 40e6 / 8, 0.02)
        self.assertEqual({x[2] for x in moving if x[4] == "j"}, {1920})
        self.grab.stills.clear()
        self.drive(f, 3.0, 40e6 / 8, 0.02, moving=False)
        self.assertEqual(self.grab.stills[-1][0], (2560, 1440))
        f = self.feed()
        f.want(0, "full", 80, 2560, "v")
        self.answer(f, 200_000, 0.09, "v")
        self.answer(f, 200_000, 0.09, "v")
        self.assertEqual(f._plv(), pr.PCK_FAST, "3.3 MB/秒は動画には速い")

    def test_ten_megabits_with_80ms_is_thin_and_the_still_is_full_size_within_a_second(self):
        bps = 10e6 / 8
        f = self.feed()
        self.drive(f, 4.0, bps, 0.08)
        self.assertEqual((f._plv(), f._rk()), (pr.PCK_SLOW, "ts"))
        self.assertEqual((f.w, f.q), (1280, 60))
        moving = self.drive(f, 5.0, bps, 0.08)
        self.assertGreater(len(moving) / 5.0, 6, "毎秒 2 枚の決め打ちより多い")
        self.assertLessEqual(sum(x[3] for x in moving) / 5.0, bps * 1.05, "道より多くは出さない")
        self.grab.stills.clear()
        still = self.drive(f, 6.0, bps, 0.08, moving=False)
        self.assertTrue(self.grab.stills, "止まったら仕上げ")
        size, q, budget, length = self.grab.stills[-1]
        self.assertEqual((size, q), ((2560, 1440), pr.STILL_Q_SLOW), "元の大きさ")
        self.assertLessEqual(budget / bps, 1.0, "送る間は 1 秒以内")
        self.assertLessEqual(length, budget)
        self.assertIn(("j", 2560), [(x[4], x[2]) for x in still])
        self.assertEqual(f._plv(), pr.PCK_SLOW, "仕上げの測りで上がらない")

    def test_a_very_thin_path_keeps_one_picture_in_flight(self):
        f = self.feed()
        self.drive(f, 8.0, 1.5e6 / 8, 0.2)
        self.assertEqual((f._plv(), f.window(False)), (pr.PCK_SLOW, 1))

    def test_the_level_goes_down_and_up_again_when_the_path_changes(self):
        f = self.feed()
        self.drive(f, 2.0, 40e6, 0.004)
        self.assertEqual(f._plv(), pr.PCK_FAST)
        self.drive(f, 8.0, 10e6 / 8, 0.08)
        self.assertEqual(f._plv(), pr.PCK_SLOW)
        self.drive(f, 8.0, 40e6, 0.004)
        self.assertEqual(f._plv(), pr.PCK_FAST)

    def answer(self, f, size, took, v=None):
        """画像 1 枚（size バイト）を今送り、took 秒後に受けたと言われる。"""
        f.fid += 1
        f.sent_sizes[f.fid] = (self.clock.t, size)
        self.clock.t += took
        f.want(f.fid, "full", 80, 2560, v)

    def test_one_answer_does_not_raise_and_a_change_is_kept_for_a_while(self):
        f = self.feed()
        f.want(0, "full", 80, 2560, None)
        self.answer(f, 300_000, 0.05)
        self.assertEqual(f._plv(), pr.PCK_MID, "1 回では上げない")
        self.answer(f, 300_000, 0.05)
        self.assertEqual(f._plv(), pr.PCK_FAST)
        for _ in range(3):
            self.answer(f, 200_000, 0.6)
        self.assertEqual(f._plv(), pr.PCK_FAST, "替えてすぐは下げない")
        self.clock.t += pr.PCK_HOLD_S
        self.answer(f, 200_000, 0.6)
        self.answer(f, 200_000, 0.6)
        self.assertEqual(f._plv(), pr.PCK_SLOW)

    def test_video_asks_for_one_more_key_frame_to_confirm_a_faster_path(self):
        """動画の続きの画像は小さくて測れない: 速いと 1 回測れたら鍵の画像をもう 1 枚頼み、2 回目で上げる。"""
        f = self.feed()
        f.want(0, "full", 80, 2560, "v")
        f.need_key = False
        self.answer(f, 300_000, 0.05, "v")
        self.assertEqual((f._plv(), f.need_key), (pr.PCK_MID, True))
        f.need_key = False
        self.answer(f, 300_000, 0.05, "v")
        self.assertEqual((f._plv(), f.need_key), (pr.PCK_FAST, False))

    def test_two_answers_read_together_are_not_counted_as_speed(self):
        """細い道で「受けた」が 2 行まとめて読まれる（送る側が塞がっていた後など）: 間隔がほぼ 0 の後ろの測りは使わない。"""
        f = self.feed()
        f.want(0, "full", 80, 2560, None)
        for _ in range(6):
            t = self.clock.t
            a, b = f.fid + 1, f.fid + 2
            f.fid = b
            f.sent_sizes[a] = (t, 120_000)
            f.sent_sizes[b] = (t + 0.001, 120_000)
            self.clock.t = t + 0.3
            f.want(a, "full", 80, 2560, None)   # 1 行目: 0.3 秒で 120 KB＝細い
            self.clock.t += 0.002
            f.want(b, "full", 80, 2560, None)   # 2 行目: 2 ms 後（速さにしない）
            self.assertIn(f._plv(), (pr.PCK_MID, pr.PCK_SLOW))
            self.assertLess(f.pck_bps, pr.PCK_SLOW_BPS)
        self.assertEqual(f._plv(), pr.PCK_SLOW)

    def test_an_answer_read_right_after_a_blocked_send_is_not_used(self):
        f = self.feed()
        f.want(0, "full", 80, 2560, None)
        self.answer(f, 200_000, 0.3)
        bps = f.pck_bps
        f.fid += 1
        f.sent_sizes[f.fid] = (self.clock.t, 400_000)
        f.sent_at = self.clock.t
        self.clock.t += 0.2
        f.sent()                               # 送りが 0.2 秒塞がっていた
        f.want(f.fid, "full", 80, 2560, None)  # 塞がりが明けてすぐ読んだ「受けた」
        self.assertEqual(f.pck_bps, bps)

    def test_the_next_answer_after_a_blocked_one_is_not_used_either(self):
        """塞がりで 1 つ捨てたら、続く 2 つ目の受けた（前の受けたからの間で測る後続）も使わない。"""
        f = self.feed()
        f.want(0, "full", 80, 2560, None)
        self.answer(f, 200_000, 0.3)
        bps, t = f.pck_bps, self.clock.t
        a, b = f.fid + 1, f.fid + 2
        f.fid = b
        f.sent_sizes[a] = (t, 400_000)
        f.sent_sizes[b] = (t + 0.001, 400_000)
        f.sent_at = t
        self.clock.t = t + 0.5
        f.sent()                              # 送りが塞がっていた
        f.want(a, "full", 80, 2560, None)     # 明けてすぐの 1 つ目
        self.clock.t += 0.05
        f.want(b, "full", 80, 2560, None)     # 50 ms 後の 2 つ目（400 KB ÷ 50 ms にしない）
        self.assertEqual(f.pck_bps, bps)
        n = len(f.pck_recent)
        self.answer(f, 200_000, 0.3)          # その次はまた使う
        self.assertEqual(len(f.pck_recent), n + 1)

    def blocked_path(self, f, bps, size, secs, buf=64 * 1024, rtt=0.02):
        """送りで時間が進む道: 速さ bps・送りの口の溜め buf。大きい画像の送りは毎回塞がり、その間に来た「受けた」は明けてから読む。"""
        line, due, end = self.clock.t, [], self.clock.t + secs
        while self.clock.t < end:
            while due and due[0][0] <= self.clock.t:
                f.want(due.pop(0)[1], "full", 80, 2560, None)
            if len(due) >= 2:
                self.clock.t += 0.002
                continue
            f.fid += 1
            f.sent_sizes[f.fid] = (self.clock.t, size)
            f.sent_at = self.clock.t
            line = max(line, self.clock.t) + size / bps
            due.append((line + rtt, f.fid))
            self.clock.t = max(self.clock.t, line - buf / bps)   # 溜めに入り切るまで送りが返らない
            f.sent()

    def test_a_slow_path_whose_sends_always_block_still_goes_down(self):
        """静止画の接続: 「受けた」が全部塞がりの直後に読まれても、速い段から下がれる。"""
        f = self.feed("wifi")
        f.want(0, "full", 80, 2560, None)
        self.blocked_path(f, 500_000, 250_000, 8.0)
        self.assertEqual(f._plv(), pr.PCK_SLOW)

    def test_a_fast_path_whose_sends_block_does_not_go_down(self):
        f = self.feed("wifi")
        f.want(0, "full", 80, 2560, None)
        self.blocked_path(f, 20_000_000, 2_000_000, 8.0)
        self.assertEqual(f._plv(), pr.PCK_FAST)

    def test_a_drop_for_queuing_also_limits_the_still_budget(self):
        """詰まりで下げた時は測りが無い＝前の速い値で仕上げの上限を決めない。"""
        f = self.feed()
        f.video = True
        f.plevel = pr.PCK_FAST
        f.pck_bps, f.pck_bps_at = 8_000_000, self.clock.t
        f.pck_recent.append((self.clock.t, 8_000_000))
        for i in range(200):
            self.clock.t += 0.05
            with f.cv:
                f._rtt(0.02 if i < 60 else 0.4)
                f._adapt(False)
        self.assertEqual(f._plv(), pr.PCK_MID)
        self.assertLessEqual(f._pck_block_budget(), int(pr.PCK_SLOW_BPS * pr.PCK_STILL_BLOCK_S))

    def test_the_still_budget_follows_a_newest_measure_far_below_the_best(self):
        f = self.feed()
        f.pck_bps, f.pck_bps_at = 500_000, self.clock.t
        f.pck_recent.extend([(self.clock.t, 2_000_000), (self.clock.t, 1_200_000)])
        self.assertEqual(f._pck_block_budget(), int(2_000_000 * pr.PCK_STILL_BLOCK_S), "半分以上なら一番速い物")
        f.pck_recent.append((self.clock.t, 500_000))
        self.assertEqual(f._pck_block_budget(), int(500_000 * pr.PCK_STILL_BLOCK_S), "半分より遅ければ新しい方")

    def test_going_down_a_level_forgets_the_faster_measures(self):
        f = self.feed()
        f.want(0, "full", 80, 2560, None)
        self.answer(f, 300_000, 0.15)         # 中くらいの段で 2.5 MB/秒
        self.answer(f, 200_000, 0.16)         # 1.5 MB/秒＝細い（半分よりは速い）
        self.assertEqual(f._plv(), pr.PCK_SLOW)
        self.assertEqual(len(f.pck_recent), 0)
        self.assertEqual(f._pck_block_budget(), int(f.pck_bps * pr.PCK_STILL_BLOCK_S))

    def test_a_fast_video_path_that_starts_queuing_goes_down_even_with_small_pictures(self):
        f = self.feed()
        f.video = True
        f.plevel = pr.PCK_FAST
        f.kscale, f.ts_w = 0.7, 1280
        for i in range(200):   # ふだんの往復 20ms → 途中から 400ms（画像は小さく、速さは測れない）
            self.clock.t += 0.05
            with f.cv:
                f._rtt(0.02 if i < 60 else 0.4)
                f._adapt(False)
        self.assertEqual(f._plv(), pr.PCK_MID)
        self.assertLess(f.kscale, 0.7, "下げた倍率は段が替わっても持ち越す")
        self.assertLessEqual(f.ts_w, 1280)

    def test_a_medium_video_path_keeps_the_size_and_a_middle_rate(self):
        """実測 15 Mbps に落ちただけで 1600・2.5 Mbps にしない。"""
        f = self.feed()
        f.want(0, "full", 80, 2560, "v")
        self.assertEqual((f.w, f._kbps((1600, 900))), (1600, 2500), "測るまでは控えめ")
        for _ in range(2):
            self.answer(f, 300_000, 0.05, "v")
        self.assertEqual((f._plv(), f.w), (pr.PCK_FAST, 2560))
        self.clock.t += pr.PCK_HOLD_S
        for _ in range(2):
            self.answer(f, 167_000, 0.123, "v")   # 23:08:50 の本物と同じ: 167 KB ÷ 93 ms
        self.assertEqual(f._plv(), pr.PCK_MID)
        self.assertEqual((f.w, f._kbps((2560, 1440))), (2560, pr.PCK_MID_KBPS))
        # 本当に細くなったら今まで通りの控えめへ
        self.clock.t += pr.PCK_HOLD_S
        self.answer(f, 200_000, 0.6, "v")
        self.assertEqual(f._plv(), pr.PCK_SLOW)
        self.assertEqual((f.w, f._kbps((1600, 900))), (1600, 2500))

    def test_a_medium_video_path_that_queues_steps_down(self):
        """中くらいの段で詰まれば、速さも幅も下がる（遅れを溜めない）。"""
        f = self.feed()
        f.want(0, "full", 80, 2560, "v")
        f.plevel, f.pck_bps, f.ts_w = pr.PCK_MID, 2_000_000, 2560
        for i in range(500):
            self.clock.t += 0.05
            with f.cv:
                f._rtt(0.02 if i < 60 else 0.4)
                f._adapt(False)
        self.assertLessEqual(f.ts_w, 1280)
        self.assertLess(f._kbps((1280, 720)), 1200, "前と同じ所まで下がれる")

    def test_one_slow_answer_does_not_drop_a_fast_path(self):
        f = self.feed("wifi")
        self.assertEqual(f._plv(), pr.PCK_FAST, "網内の道は速い段から")
        f.want(0, "full", 80, 2560, None)
        for i, (took, level) in enumerate(((0.6, pr.PCK_FAST), (0.05, pr.PCK_FAST), (0.6, pr.PCK_FAST), (0.6, pr.PCK_SLOW))):
            self.answer(f, 200_000, took)
            self.assertEqual(f._plv(), level, i)

    def test_a_long_delay_alone_is_not_counted_as_speed(self):
        """往復が長いだけの速い道（小さい画像の往復を引く）・小さい画像だけでは段を動かさない。"""
        f = self.feed()
        f.want(0, "full", 80, 2560, None)
        for i, (size, took, level) in enumerate(((10_000, 0.12, pr.PCK_MID), (200_000, 0.14, pr.PCK_MID), (200_000, 0.14, pr.PCK_FAST), (20_000, 0.5, pr.PCK_FAST))):
            self.answer(f, size, took)
            self.assertEqual(f._plv(), level, i)

    def test_a_picture_queued_behind_another_is_timed_from_the_earlier_answer(self):
        """受けていない画像を 2 枚重ねる時、後ろの画像は前の画像の「受けた」からの間で測る（並んで待った時間を数えると半分の速さに見える）。"""
        f = self.feed()
        f.want(0, "full", 80, 2560, None)
        for _ in range(3):
            t = self.clock.t
            a, b = f.fid + 1, f.fid + 2
            f.fid = b
            f.sent_sizes[a] = (t, 300_000)
            f.sent_sizes[b] = (t + 0.001, 300_000)
            self.clock.t = t + 0.13
            f.want(a, "full", 80, 2560, None)   # 1 枚目: 300KB ÷ (0.13 − 0.03) = 3 MB/秒
            self.clock.t = t + 0.17
            f.want(b, "full", 80, 2560, None)   # 2 枚目: 前の「受けた」から 40ms＝7.5 MB/秒（送り始めからだと 2.2）
            self.assertNotEqual(f._plv(), pr.PCK_SLOW)
        self.assertGreater(f.pck_bps, pr.PCK_FAST_BPS)

    def test_phones_and_usb_are_untouched(self):
        for route, pck in (("ts", False), ("wifi", False), ("usb", True)):
            f = self.feed(route, pck)
            self.drive(f, 2.0, 40e6, 0.004)
            self.assertEqual((f._plv(), f.plevel, f._rk()), (None, None, route), route)
            self.assertEqual((f._jgap(), f.window(False)), (pr.SCREEN_GAP_S[route], pr.SCREEN_INFLIGHT[route]), route)
            self.assertEqual(f.w, pr.SCREEN_TS_W if route == "ts" else 2560, route)
            self.assertEqual(f.q, pr.SCREEN_TS_Q if route == "ts" else 80, route)


class StillKeepsTheSizeTest(unittest.TestCase):
    def grab(self, per_px):
        asked = []

        class Im:
            mode = "RGB"

            def __init__(self, size):
                self.size = size

            def resize(self, size, how):
                return Im(size)

            def save(self, b, fmt, quality, subsampling):
                asked.append((self.size, quality))
                b.write(b"x" * int(self.size[0] * self.size[1] * per_px * quality / 80))

        g = object.__new__(pr.ScreenGrab)
        g.ImageGrab = type("G", (), {"grab": staticmethod(lambda **k: Im((2560, 1440)))})
        g.Image = type("I", (), {"Resampling": type("R", (), {"LANCZOS": 1})})
        return g, asked

    def test_keep_lowers_the_quality_before_the_size(self):
        g, asked = self.grab(0.1)   # 質 80 で 369KB
        size, data = g.still(SCREEN, 2560, 80, 220_000, keep=True)
        self.assertEqual(size, (2560, 1440))
        self.assertLessEqual(len(data), 220_000)
        self.assertEqual([q for _, q in asked], [80, 70, 60, 45])
        del asked[:]
        size, _ = g.still(SCREEN, 2560, 80, 220_000)
        self.assertLess(size[0], 2560, "keep の無い呼び方（スマホ）は今まで通り質 1 段で縮める")
        self.assertEqual([q for _, q in asked][:2], [80, 70])
        self.assertTrue(all(q == 70 for _, q in asked[1:]), asked)


if __name__ == "__main__":
    unittest.main()
