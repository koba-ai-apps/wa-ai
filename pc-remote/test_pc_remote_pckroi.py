# -*- coding: utf-8 -*-
"""pckeys の JPEG の「見ている範囲」（view の r）と仕上げの 1 枚の試験。偽の撮り手・偽の SendInput だけ。

    python -m unittest test_pc_remote_pckroi   （pc-remote の中で）
"""
import hashlib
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

KEY, OTHER, Clock = base.KEY, base.OTHER, base.Clock
TALL = (0, 0, 2560, 2880)
LEFT = (-2560, -1440, 2560, 1440)


class Grab:
    """範囲を切れる偽の撮り手。値（digest）は中身だけから作る＝範囲だけの変化はサーバーの側で見分ける。"""

    def __init__(self):
        self.content, self.shots, self.stills, self.big = b"a", 0, [], None

    def region(self, mode):
        return LEFT if mode == "full:2" else TALL

    def shot(self, mode, maxw, roi=None, grow=True):
        full = self.region(mode)
        reg = pr.roi_rect(full, roi, maxw, grow) or full
        self.shots += 1
        im = Picture(self.content)
        im.full_reg = full
        return reg, pr.fit_size(reg[2], reg[3], maxw), hashlib.sha256(self.content).digest(), im

    @staticmethod
    def encode(im, q):
        return b"J" + bytes(im) + bytes([q])

    def still(self, reg, maxw, q=90, budget=None):
        self.stills.append((reg, maxw, q, budget))
        return pr.fit_size(reg[2], reg[3], maxw), self.big if self.big is not None else b"STILL"


class Picture(bytes):
    full_reg = None


class MathTest(unittest.TestCase):
    def test_form(self):
        got = pr.check_args("view", ["3", "full:2", "60", "1280", "r", "2500,2500,5000,5000"])
        self.assertEqual(got, (3, "full:2", 60, 1280, None, False, False, False, None, (2500, 2500, 5000, 5000), False, False))
        for bad in (["3", "full", "60", "1280", "r"], ["3", "full", "60", "1280", "r", "1,2,3"],
                    ["3", "full", "60", "1280", "r", "0,0,0,5"], ["3", "full", "60", "1280", "r", "6000,0,5000,5000"],
                    ["3", "full", "60", "1280", "r", "NaN,0,5,5"], ["3", "full", "60", "9999", "r", "0,0,5,5"],
                    ["3", "full", "99", "1280", "r", "0,0,5,5"]):
            with self.assertRaises(pr.Bad, msg=bad):
                pr.check_args("view", bad)

    def test_rect_does_not_enlarge(self):
        half = (2500, 2500, 5000, 5000)
        self.assertEqual(pr.roi_rect(TALL, half, 1280, False), (640, 720, 1280, 1440))
        self.assertEqual(pr.roi_rect(TALL, (5000, 5000, 5000, 5000), 1280, False), (1280, 1440, 1280, 1440), "右下の端")
        self.assertEqual(pr.roi_rect(TALL, (9999, 9999, 1, 1), 1280, False), (2496, 2816, 64, 64), "一番小さい大きさ・端で内へ")
        self.assertEqual(pr.roi_rect(LEFT, half, 1280, False), (-1920, -1080, 1280, 720), "左と上が負の画面")
        self.assertIsNone(pr.roi_rect(TALL, half, 2880, False), "全体が元の画素のまま送れる")
        self.assertIsNone(pr.roi_rect(TALL, (0, 0, 9500, 9500), 2560, False), "ほぼ全体")
        # 動画は切る範囲を頼んだ幅より大きくしてよい（今まで通り）・JPEG はしない
        wide = (0, 3750, 10000, 2500)
        self.assertIsNotNone(pr.roi_rect((0, 0, 2880, 1800), wide, 1600))
        self.assertIsNone(pr.roi_rect((0, 0, 2880, 1800), wide, 1600, False))

    def test_grab_size_is_capped_and_not_enlarged(self):
        g = object.__new__(pr.ScreenGrab)
        g.region = lambda mode: TALL
        asked = []

        def exe(reg, maxw, *a):
            asked.append((reg, pr.fit_size(reg[2], reg[3], maxw)))
            return reg, asked[-1][1], b"x", Picture(b"")
        g._shot_exe = exe
        g.shot("full", 1280, roi=(2500, 2500, 5000, 5000), grow=False)
        g.shot("full", 2560, roi=(0, 0, 2500, 2500), grow=False)
        g.shot("full", 1280, roi=(0, 3750, 10000, 2500))
        self.assertEqual(asked[0], ((640, 720, 1280, 1440), (1138, 1280)), "長い辺は頼んだ幅まで")
        self.assertEqual(asked[1], ((0, 0, 640, 720), (640, 720)), "小さい範囲は元の画素のまま")
        self.assertGreater(max(asked[2][1]), 1280, "動画の形は今まで通り")


class FeedTest(unittest.TestCase):
    def setUp(self):
        self.clock, self.grab = Clock(), Grab()

    def feed(self, route="wifi", pck=True):
        f = pr.ScreenFeed(self.grab, route, clock=self.clock, write=lambda m: None)
        f.still_spawn = lambda fn: fn()
        f.pck = pck
        self.addCleanup(f.close)
        return f

    def cycle(self, f, roi=None, w=1280, v=None):
        f.step()
        fr = f.take()
        if fr is not None:
            f.sent()
        f.want(fr[0] if fr else f.fid, "full", 60, w, v, roi=roi)
        return fr

    def test_region_change_alone_sends(self):
        f = self.feed(pck=False)
        f.want(0, "full", 60, 1280, roi=(0, 0, 5000, 5000))
        a = self.cycle(f, (0, 0, 5000, 5000))
        self.clock.t += 0.1
        self.assertIsNone(self.cycle(f, (0, 0, 5000, 5000)), "同じ範囲・同じ中身は送らない")
        f.want(a[0], "full", 60, 1280, roi=(5000, 0, 5000, 5000))
        self.clock.t += 0.1
        b = self.cycle(f, (5000, 0, 5000, 5000))
        self.assertEqual(b[0], a[0] + 1, "中身が同じでも範囲が替われば送る")
        self.assertEqual((f.lookup(a[0])[0], f.lookup(b[0])[0]), ((0, 0, 1280, 1440), (1280, 0, 1280, 1440)))

    def test_rate_while_panning(self):
        for route, most in (("usb", 241), ("wifi", 201), ("ts", 21)):
            f = self.feed(route, pck=False)
            f.want(0, "full", 60, 1280, roi=(0, 0, 5000, 5000))
            n, start = 0, self.clock.t
            for i in range(2000):   # 10 秒・5ms ごとに範囲を替える
                roi = (i % 5000, 0, 5000, 5000)
                f.want(f.fid, "full", 60, 1280, roi=roi)
                n += self.cycle(f, roi) is not None
                self.clock.t = start + (i + 1) * 0.005
            self.assertLessEqual(n, most, route)
            self.assertGreater(n, most // 3, route)

    def test_still_once_after_quiet(self):
        f = self.feed()
        roi = (2500, 2500, 5000, 5000)
        f.want(0, "full", 60, 1280, roi=roi)
        a = self.cycle(f, roi)
        self.assertEqual(a[4], "j")
        self.clock.t += 0.2
        self.assertIsNone(self.cycle(f, roi), "まだ少し")
        self.clock.t += 0.2
        s = self.cycle(f, roi)        # ここで仕上げを撮って並べる（偽のスレッド＝その場）
        self.assertEqual((s[1], s[2], s[3], s[4]), (1138, 1280, b"STILL", "j"), "ふつうの frame の形")
        self.assertEqual(f.lookup(s[0])[0], (640, 720, 1280, 1440))
        self.assertEqual(self.grab.stills, [((640, 720, 1280, 1440), 1280, pr.STILL_Q, pr.PCK_STILL_MAX_BYTES)])
        self.assertEqual(f.stale_for(a[0]), 0.0, "仕上げは中身の変化に数えない")
        for _ in range(20):
            self.clock.t += 0.3
            self.assertIsNone(self.cycle(f, roi), "同じ中身では 1 枚だけ")
        self.grab.content = b"b"
        self.clock.t += 0.3
        self.assertEqual(self.cycle(f, roi)[3], b"Jb<")
        for _ in range(3):
            self.clock.t += 0.3
            self.cycle(f, roi)
        self.assertEqual(len(self.grab.stills), 2)

    def test_still_waits_for_input_and_is_dropped_when_region_changes(self):
        f = self.feed()
        f.want(0, "full", 60, 1280)
        self.cycle(f)
        for _ in range(10):
            f.note_input(1)
            self.clock.t += 0.2
            self.assertIsNone(self.cycle(f))
        self.assertEqual(self.grab.stills, [], "触っている間は撮らない")
        jobs = []
        f.still_spawn = jobs.append
        self.clock.t += 0.5
        self.cycle(f)
        self.assertEqual(len(jobs), 1)
        f.want(f.fid, "full", 60, 1280, roi=(0, 0, 5000, 5000))
        before = f.fid
        jobs[0]()
        self.assertEqual((f.fid, list(f.ready)), (before, []), "撮る間に範囲が替わった＝送らない")

    def test_no_still_for_others(self):
        for pck, v in ((False, None), (True, "v")):
            f = self.feed(pck=pck)
            f.want(0, "full", 60, 1280, v)
            for _ in range(8):
                self.clock.t += 0.3
                self.cycle(f, v=v)
        self.assertEqual(self.grab.stills, [], "pckeys でない接続・動画の接続には JPEG の仕上げを足さない")

    def test_still_limits(self):
        # 一番大きい中身でも frame の 1 行は PC 版の上限 8 MiB を越えない
        sent = []

        class Conn:
            def settimeout(self, t):
                pass

            def sendall(self, b):
                sent.append(len(b))
        srv = pr.Server(pr.Pad(keys.Inj()), port=0, keys=lambda: {}, screen=self.grab)
        self.addCleanup(srv.close)
        self.assertTrue(srv._send_frame(Conn(), KEY, "n" * 32, (10 ** 17, 4096, 4096, b"x" * pr.PCK_STILL_MAX_BYTES, "j", False)))
        self.assertLess(sent[0], 8 * 1024 * 1024)
        for route, big, q, budget in (("wifi", pr.PCK_STILL_MAX_BYTES + 1, pr.STILL_Q, pr.PCK_STILL_MAX_BYTES),
                                      # PC 版の Tailscale は段で（まだ測れていない中くらい）＝質 80・元の大きさ・1 秒以内の量
                                      ("ts", pr.PCK_STILL_UNKNOWN_BYTES + 1, pr.STILL_Q_SLOW, pr.PCK_STILL_UNKNOWN_BYTES)):
            self.grab.big, self.grab.stills = b"x" * big, []
            f = self.feed(route)
            f.want(0, "full", 60, 1280)
            a = self.cycle(f)
            for _ in range(5):
                self.clock.t += 1.1
                self.assertIsNone(self.cycle(f), "大きすぎる仕上げは送らない")
            self.assertEqual((f.fid, self.grab.stills), (a[0], [(TALL, 1280, q, budget)]), route)


class ServerTest(unittest.TestCase):
    def setUp(self):
        self.inj = keys.Inj()
        self.inj.desk = (-2560, -1440, 5120, 4320)
        self.pad = pr.Pad(self.inj)
        self.grab = Grab()
        self.entries = {"x7pro": KEY, "pc1": keys.pc_entry()}
        p = mock.patch.object(pr, "log", lambda m: None)
        p.start()
        self.addCleanup(p.stop)

        class Cur:
            def read(self):
                return 100, 200, True, "arrow"
        self.srv = pr.Server(self.pad, port=0, keys=lambda: self.entries, idle=3, screen=self.grab, cursor=Cur())
        threading.Thread(target=self.srv.serve_forever, daemon=True).start()
        self.addCleanup(self.srv.close)

    def peer(self, declare=True):
        p = keys.Peer(self.srv.port, key=OTHER, dev="pc1")
        self.addCleanup(p.close)
        p.send("ping")
        if declare:
            p.send("pckeys 1")
        return p

    def area(self, p, want, view):
        """view を言い続けて、範囲が want の画像の番号を返す。"""
        def got():
            last = p.lines("frame")
            p.send(view % (int(last[-1].split(" ")[1]) if last else 0))
            time.sleep(0.02)
            return [x for x in p.lines("parea") if x.split(" ")[3:7] == [str(v) for v in want]]
        self.assertTrue(keys.wait(got), (want, p.lines("parea")[-3:]))
        return int([x for x in p.lines("parea") if x.split(" ")[3:7] == [str(v) for v in want]][-1].split(" ")[1])

    def clicked(self, p, fid, x, y):
        self.inj.ev.clear()
        p.send("tap %d %d %d l" % (fid, x, y))
        return pr.norm_back(self.inj.ev[0][1], self.inj.ev[0][2], self.inj.desk) if self.inj.ev else None

    def test_region_parea_tap_and_back(self):
        p = self.peer()
        a = self.area(p, (640, 720, 1280, 1440), "view %d full 60 1280 r 2500,2500,5000,5000")
        frame = [x for x in p.lines("frame") if x.startswith("frame %d " % a)][0].split(" ")
        self.assertEqual(frame[2:4], ["1138", "1280"])
        self.assertIn("parea %d full 640 720 1280 1440 0 0 2560 2880" % a, p.lines("parea"))
        self.assertIn("roi %d 2560 2880 640 720 1280 1440" % a, p.lines("roi"))
        self.assertEqual(self.clicked(p, a, 0, 0), (640, 720))
        self.assertEqual(self.clicked(p, a, 1137, 1279), (1919, 2159))
        b = self.area(p, (1280, 1440, 1280, 1440), "view %d full 60 1280 r 5000,5000,5000,5000")
        self.assertEqual(self.clicked(p, b, 1137, 1279), (2559, 2879), "右下の端")
        self.assertEqual(self.clicked(p, a, 0, 0), (640, 720), "範囲を替えた直後の前の絵は、その絵の範囲で")
        with mock.patch.object(pr, "SCREEN_TAP_STALE_S", -1.0):
            self.assertIsNone(self.clicked(p, a, 0, 0))
        self.assertEqual(p.lines("tapped")[-1], "tapped %d old" % a)
        c = self.area(p, (-1920, -1080, 1280, 720), "view %d full:2 60 1280 r 2500,2500,5000,5000")
        self.assertIn("parea %d full:2 -1920 -1080 1280 720 -2560 -1440 2560 1440" % c, p.lines("parea"))
        self.assertEqual(self.clicked(p, c, 0, 0), (-1920, -1080))
        self.assertEqual(self.clicked(p, c, 1279, 719), (-641, -361))

    def test_cursor_is_of_the_whole_range_even_when_cut(self):
        p = self.peer()
        self.area(p, (1280, 1440, 1280, 1440), "view %d full 60 1280 r 5000,5000,5000,5000")
        self.assertTrue(keys.wait(lambda: p.send("ping") and p.lines("cur")))
        self.assertEqual(p.lines("cur")[-1], "cur 390 694 arrow", "切った所の外でも、全体の中の割合")

    def test_pckeys_off_goes_back_to_the_whole(self):
        p = self.peer()
        self.area(p, (640, 720, 1280, 1440), "view %d full 60 1280 r 2500,2500,5000,5000")
        p.send("pckeys 0")
        n = len(p.lines("parea"))
        for _ in range(5):
            p.send("view 0 full 60 1280")
            time.sleep(0.05)
        self.assertEqual(len(p.lines("parea")), n, "やめた後は parea を送らない")
        self.assertEqual(p.send("view 0 full 60 1280 r 0,0,5000,5000"), "ng form")

    def test_only_after_declaration(self):
        p = self.peer(declare=False)
        self.assertEqual(p.send("view 0 full 60 1280 r 0,0,5000,5000"), "ng form")
        self.assertEqual(self.grab.shots, 0)

    def test_old_device_gets_the_whole_and_no_still(self):
        p = keys.Peer(self.srv.port, key=KEY, dev="x7pro")
        self.addCleanup(p.close)
        p.send("ping")
        end = time.time() + 1.2
        while time.time() < end:
            last = p.lines("frame")
            got = p.send("view %d full 60 1280" % (int(last[-1].split(" ")[1]) if last else 0))
            self.assertTrue(got.startswith("ok "), (got, p.got[-8:]))
            time.sleep(0.05)
        self.assertEqual(len(p.lines("frame")), 1, "今と同じ: 変わらなければ 1 枚だけ")
        self.assertEqual((p.lines("parea", "roi"), self.grab.stills), ([], []))


if __name__ == "__main__":
    unittest.main()
