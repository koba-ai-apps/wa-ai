# -*- coding: utf-8 -*-
"""pckeys の試験（守りごとに 1 つ以上・外すと落ちる）。偽の撮り手・偽の SendInput だけ。

    python -m unittest test_pc_remote_pckfix   （pc-remote の中で）
"""
import os
import socket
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

KEY, OTHER, Clock = base.KEY, base.OTHER, base.Clock
BT = "00:00:00:00:00:01"   # 作り物の Bluetooth の住所


class TiledGrab(roi.Grab):
    """変わったマス目も返す偽の撮り手（ref を渡された時だけ・速い撮り手と同じ）。size_of[中身]＝その中身の変化のマスの数。"""
    TILES = True

    def __init__(self, changed=1):
        super().__init__()
        self.changed, self.seen = changed, {}

    def shot(self, mode, maxw, roi=None, grow=True, ref=None):
        reg, size, digest, im = super().shot(mode, maxw, roi, grow)
        if ref is not None:
            n = 0 if bytes(ref) == bytes(im) else self.changed
            im.tiles = ((1 << n) - 1).to_bytes(pr.tile_bytes(size), "little")
        return reg, size, digest, im


class Screen:
    """撮る担当を偽の時計で回し、送った画像を (時刻, 仕上げか, 中身) で残す。"""

    def __init__(self, test, grab, route="wifi", tick=0.05):
        self.clock, self.grab, self.tick, self.sent = Clock(), grab, tick, []
        self.f = pr.ScreenFeed(grab, route, clock=self.clock, write=lambda m: None)
        self.f.still_spawn = lambda fn: fn()
        self.f.pck = True
        test.addCleanup(self.f.close)
        self.t0 = self.clock.t
        self.f.want(0, "full", 60, 1280)

    def now(self):
        return self.clock.t - self.t0

    def run(self, seconds, content=None):
        end = self.clock.t + seconds
        while self.clock.t < end - 1e-9:
            if content is not None:
                self.grab.content = content(self.now())
            self.f.step()
            fr = self.f.take()
            if fr is not None:
                self.f.sent()
                self.sent.append((self.now(), fr[3].startswith(b"STILL"), fr[3]))
            self.f.want(self.f.fid, "full", 60, 1280)
            self.clock.t += self.tick

    def after_first_still(self):
        i = next(k for k, x in enumerate(self.sent) if x[1])
        return self.sent[i:]


def blink(t):
    return b"on" if int(t / 0.53) % 2 == 0 else b"off"


class BlinkTest(unittest.TestCase):
    def check_blink(self, grab, route, plain=0):
        sc = Screen(self, grab, route, tick=0.05 if route != "ts" else 0.5)
        sc.run(60, blink)
        stills = [x for x in sc.sent if x[1]]
        self.assertTrue(stills, "点滅があっても仕上げは来る")
        self.assertLess(stills[0][0], 4.0)
        rest = sc.after_first_still()
        # マス目が分からないと、点滅の相手の画像は初めて出た時だけふつうの質（くり返しと分かる前）
        self.assertLessEqual(len([x for x in rest if not x[1]]), plain, "仕上げの後はふつうの質に落とさない（ぼける・くっきりを交互にしない）")
        rest = rest[next(k for k, x in enumerate(rest) if k and x[1]):]
        self.assertEqual([x for x in rest if not x[1]], [])
        gaps = [b[0] - a[0] for a, b in zip(rest, rest[1:])]
        self.assertTrue(all(g >= pr.STILL_GAP_S[route] - 1e-6 for g in gaps), gaps)
        self.assertGreaterEqual(max(gaps), pr.STILL_GAP_S[route] * 4 - 1e-6, "くり返しは間を延ばす")
        self.assertLessEqual(len(stills), 4 + int(60 / (pr.STILL_GAP_S[route] * 8)) + 1, gaps)

    def test_blink_with_tiles(self):
        for route in ("usb", "wifi", "ts"):
            self.check_blink(TiledGrab(), route)

    def test_blink_without_tiles_is_found_by_repeats(self):
        for route in ("wifi", "ts"):
            self.check_blink(roi.Grab(), route, plain=1)

    def test_small_new_change_stays_sharp(self):
        """時計の数字（毎回新しい中身・マスは少ない）: 仕上げの後は仕上げだけ・間は STILL_GAP_S。"""
        sc = Screen(self, TiledGrab(changed=2))
        sc.run(12, lambda t: b"clock%d" % int(t))
        rest = sc.after_first_still()
        self.assertGreater(len(rest), 3, "遅れても届き続ける")
        self.assertEqual([x for x in rest if not x[1]], [])
        self.assertTrue(all(b[0] - a[0] >= 2.0 - 1e-6 for a, b in zip(rest, rest[1:])))
        self.assertLessEqual(max(b[0] - a[0] for a, b in zip(rest, rest[1:])), 3.1, "新しい中身は間を延ばさない")

    def test_big_change_and_typing_go_plain_at_once(self):
        for changed, typed in ((pr.PCK_SMALL_TILES + 1, False), (1, True)):
            sc = Screen(self, TiledGrab(changed=changed))
            sc.run(1, lambda t: b"a")
            self.assertTrue(sc.sent[-1][1])
            if typed:
                sc.f.note_input(1)
            n, at = len(sc.sent), sc.now()
            sc.run(0.1, lambda t: b"b")
            self.assertEqual([x[1] for x in sc.sent[n:]][:1], [False], (changed, typed))
            self.assertLess(sc.sent[n][0] - at, 0.06)

    def test_failed_or_muted_still_does_not_freeze_the_picture(self):
        big = TiledGrab()
        big.big = b"x" * (pr.PCK_STILL_MAX_BYTES + 1)
        sc = Screen(self, big)
        sc.run(1, lambda t: b"a")
        n = len(sc.sent)
        sc.run(0.2, lambda t: b"b")
        self.assertEqual([x[1] for x in sc.sent[n:]], [False], "仕上げが大きすぎる＝ふつうの絵で追う")
        muted = TiledGrab()
        sc = Screen(self, muted)
        sc.run(1, lambda t: b"a")
        sc.f.audio_busy = lambda: True
        n = len(sc.sent)
        sc.run(0.2, lambda t: b"b")
        self.assertEqual([x[1] for x in sc.sent[n:]], [False], "音を送っている間の Wi-Fi は仕上げを出さない＝ふつうの絵で追う")

    def test_still_failure_in_sharp_mode_goes_plain(self):
        grab = TiledGrab()
        sc = Screen(self, grab)
        sc.run(1, lambda t: b"a")
        grab.big = b"x" * (pr.PCK_STILL_MAX_BYTES + 1)
        sc.run(2.5, lambda t: b"a")
        n = len(sc.sent)
        sc.run(0.5, lambda t: b"b")
        self.assertEqual([x[2][:2] for x in sc.sent[n:]], [b"Jb"], "くっきりの間に仕上げが撮れなくなっても止まらない")


class StillDropTest(unittest.TestCase):
    def pending(self):
        sc = Screen(self, TiledGrab(changed=pr.PCK_SMALL_TILES + 1))
        sc.run(0.1, lambda t: b"a")
        jobs = []
        sc.f.still_spawn = jobs.append
        sc.run(0.5)
        self.assertEqual(len(jobs), 1)
        return sc, jobs[0]

    def test_sent_when_nothing_happens(self):
        sc, job = self.pending()
        job()
        self.assertEqual(len(sc.f.ready), 1)

    def test_input_while_capturing(self):
        sc, job = self.pending()
        sc.f.note_input(1)
        job()
        self.assertEqual(list(sc.f.ready), [], "撮る間に入力が来たら送らない")

    def test_big_change_while_capturing(self):
        sc, job = self.pending()
        sc.run(0.1, lambda t: b"b")
        self.assertEqual(sc.sent[-1][2][:2], b"Jb")
        job()
        self.assertEqual(list(sc.f.ready), [], "撮る間に大きく変わったら送らない")

    def test_send_time_and_size_are_logged(self):
        sc = Screen(self, TiledGrab())
        sc.run(1, lambda t: b"a")
        self.assertEqual(len(sc.f.meter.v.get("still_send", [])), 1)
        self.assertEqual(len(sc.f.meter.v.get("still_kb", [])), 1)
        sc.f.meter.clock = lambda: sc.f.meter.start + 10
        line = sc.f.meter.line()
        self.assertIn("仕上げを送る", line)
        self.assertNotIn("STILL", line)


class MinorFixTest(unittest.TestCase):
    def test_change_during_still_is_checked_again_without_looping(self):
        sc = Screen(self, TiledGrab())
        sc.run(0.1, lambda t: b"a")
        jobs = []
        sc.f.still_spawn = jobs.append
        sc.run(0.5)
        sc.run(0.05, lambda t: b"b")   # 撮る間の一瞬の表示
        sc.run(0.05, lambda t: b"a")
        sc.f.still_spawn = lambda fn: fn()
        jobs[0]()
        sc.run(30, lambda t: b"a")
        self.assertEqual([x[1] for x in sc.sent[1:]], [True, True], "仕上げで 1 回だけ撮り直す（ふつうの絵へは落とさない）")

    def test_input_resets_the_repeat_count(self):
        sc = Screen(self, TiledGrab())
        sc.run(30, blink)
        self.assertGreater(sc.f.jrepeat, 0)
        sc.f.note_input(1)
        self.assertEqual(sc.f.jrepeat, 0)


class PadFixTest(unittest.TestCase):
    def setUp(self):
        self.inj = keys.Inj()
        self.clock = Clock()
        self.pad = pr.Pad(self.inj, clock=self.clock)

    def test_modifier_held_while_keys_keeps_counting(self):
        self.pad.do("mod", ("shift", True), who="pc", strict=True)
        self.clock.t += pr.HOLD - 5
        self.pad.combo((), "right")
        self.clock.t += 10
        self.assertFalse(self.pad.hold_expired())
        self.clock.t += pr.HOLD
        self.assertTrue(self.pad.hold_expired())

    def test_refused_press_keeps_the_stuck_memory(self):
        self.pad.stuck.add("l")
        self.inj.button = lambda b, down: False
        self.assertEqual(self.pad.drag(5, 5, "L", "pc"), "fail")
        self.assertEqual((self.pad.stuck, self.pad.held), ({"l"}, set()))
        self.inj.button = lambda b, down: True
        self.assertEqual(self.pad.drag(5, 5, "L", "pc"), "ok")
        self.assertEqual((self.pad.stuck, self.pad.held), (set(), {"l"}))


class CapTest(unittest.TestCase):
    def test_needs_two_failures_and_time(self):
        clock, grab = Clock(), base.FakeGrab()
        f = pr.ScreenFeed(grab, "wifi", clock=clock, write=lambda m: None)
        self.addCleanup(f.close)
        grab.fail = True

        def step():
            f.want(f.fid, "full", 60, 1280)
            f.step()
            if f.take() is not None:
                f.sent()
        step()
        clock.t += 2.0
        f.want(0, "full", 60, 1280)
        self.assertFalse(f.cap_lost(), "失敗 1 回では言わない")
        step()
        self.assertTrue(f.cap_lost())
        grab.fail = False
        clock.t += 1
        step()
        self.assertFalse(f.cap_lost())
        grab.fail = True
        clock.t += 1
        step()
        clock.t += 1.2
        step()
        self.assertFalse(f.cap_lost(), "1.5 秒たつまで言わない")
        clock.t += 0.4
        f.want(0, "full", 60, 1280)
        self.assertTrue(f.cap_lost())
        f.want(0, "off", 0, 0)
        self.assertFalse(f.cap_lost(), "off で数え直し")

    def test_told_again_after_a_lapse(self):
        class Feed:
            on, lost = True, True

            def wanted(self):
                return self.on

            def cap_lost(self):
                return self.lost
        srv = pr.Server(pr.Pad(keys.Inj()), port=0, keys=lambda: {})
        self.addCleanup(srv.close)
        sent = []
        srv._send = lambda conn, line: sent.append(line.rsplit(" ", 1)[0])
        feed, pk = Feed(), pr.PckLink()
        tell = lambda: srv._tell_pcap(None, KEY, "n", feed, pk)   # noqa: E731
        tell()
        self.assertEqual(sent, ["pcap no"])
        feed.on = False
        tell()
        self.assertEqual(sent, ["pcap no"], "とぎれている間は何も言わない")
        feed.on, feed.lost = True, False
        tell()
        self.assertEqual(sent, ["pcap no", "pcap ok"])
        feed.on = False
        tell()
        feed.on = True
        tell()
        self.assertEqual(sent[2:], ["pcap ok"], "とぎれて戻った時は ok を必ず言う")
        pk.off, pk.cap, feed.on = True, "ok", False
        tell()
        pk.off, feed.on = False, True
        tell()
        self.assertEqual(len(sent), 3, "off の時だけ黙って戻す")


class ServerFixTest(unittest.TestCase):
    def setUp(self):
        self.inj = keys.Inj()
        self.inj.desk = (-2560, -1440, 5120, 4320)
        self.pad = pr.Pad(self.inj)
        self.grab = roi.Grab()
        self.entries = {"x7pro": KEY, "pc1": keys.pc_entry(), "bt1": pr.Entry(bytes(range(4, 36)), None, None, BT)}
        p = mock.patch.object(pr, "log", lambda m: None)
        p.start()
        self.addCleanup(p.stop)
        self.srv = self.server()

    def server(self, serve=True):
        srv = pr.Server(self.pad, port=0, keys=lambda: self.entries, idle=5, screen=self.grab)
        if serve:
            threading.Thread(target=srv.serve_forever, daemon=True).start()
        self.addCleanup(srv.close)
        return srv

    def peer(self, key=OTHER, dev="pc1", declare=True, srv=None):
        p = keys.Peer((srv or self.srv).port, key=key, dev=dev)
        self.addCleanup(p.close)
        self.assertTrue(p.send("ping").startswith("ok"))
        if declare:
            p.send("pckeys 1")
        return p

    def phone(self):
        return self.peer(KEY, "x7pro", declare=False)

    def piped(self, srv, route, peer, key, dev):
        """待つ輪（serve_forever）を通さず、手作りの口で 1 本つなぐ。"""
        a, b = socket.socketpair()
        b.settimeout(3)
        srv._start(a, route, peer)
        c = base.Client.__new__(base.Client)
        c.s, c.f = b, b.makefile("r", encoding="utf-8")
        c.nonce = c.f.readline().split()[1]
        c.key, c.dev, c.seq = key, dev, 0
        p = keys.Peer.__new__(keys.Peer)
        p.c, p.got = c, []
        self.addCleanup(p.close)
        return p

    def view(self, p):
        def got():
            last = p.lines("frame")
            p.send("view %d full 60 1280" % (int(last[-1].split(" ")[1]) if last else 0))
            time.sleep(0.02)
            return p.lines("frame")
        self.assertTrue(keys.wait(got))
        return int(p.lines("frame")[-1].split(" ")[1])

    def test_pressed_before_declaring_is_owned(self):
        phone = self.phone()   # つながっている端末が残る＝「接続 0」の守りは働かない
        pc = self.peer(declare=False)
        pc.send("mod ctrl 1")
        pc.send("down l")
        pc.send("pckeys 1")
        self.assertEqual(self.pad.held, {"ctrl", "l"})
        pc.close()
        self.assertTrue(keys.wait(lambda: phone.send("ping") and not self.pad.held), self.pad.held)

    def test_last_connection_leaving_releases_everything(self):
        self.pad = pr.Pad(keys.Inj())    # setUp のサーバー（見回りが回っている）と別の入れ手
        srv = self.server(serve=False)   # このサーバーは見回りを回さない
        pc = self.piped(srv, "usb", "127.0.0.1", OTHER, "pc1")
        pc.send("ping")
        pc.send("pckeys 1")
        self.pad.do("down", ("r",))      # 持ち主の無い押したまま
        pc.close()
        self.assertTrue(keys.wait(lambda: not self.pad.held), self.pad.held)

    def test_watchdog_releases_when_nobody_is_connected(self):
        self.pad.do("down", ("l",))
        self.assertTrue(keys.wait(lambda: not self.pad.held, 3.0))

    def test_watchdog_leaves_holds_while_connected(self):
        phone = self.phone()
        phone.send("down l")
        end = time.time() + 1.5
        while time.time() < end:
            phone.send("ping")
            time.sleep(0.1)
        self.assertEqual(self.pad.held, {"l"})

    def test_dropped_point_is_applied_before_release_and_wheel(self):
        pc = self.peer()
        fid = self.view(pc)
        take = pr.PckLink.take
        for after in ("up l", "wheelf 120", "click r", "tap %d 9 9 l" % fid):
            pc.send("tap %d 0 0 L" % fid)
            self.inj.ev.clear()
            with mock.patch.object(pr.PckLink, "take", lambda s, kind: kind != "move" and take(s, kind)):
                pc.send("tap %d 100 100 d" % fid)
                pc.send("tap %d 640 360 d" % fid)
                self.assertEqual(self.inj.ev, [], "上限で捨てた")
                pc.send(after)
            want = pr.abs_norm(*pr.img_to_screen((0, 0, 2560, 2880), (1138, 1280), 640, 360), self.inj.desk)
            self.assertEqual(self.inj.ev[0], ("abs",) + want, after)
            pc.send("up l")
        pc.send("tap %d 0 0 L" % fid)
        with mock.patch.object(pr.PckLink, "take", lambda s, kind: kind != "move" and take(s, kind)):
            pc.send("tap %d 640 360 d" % fid)
        pc.send("tap %d 5 5 d" % fid)   # 通った点が来た＝捨てた点は忘れる
        self.inj.ev.clear()
        pc.send("up l")
        self.assertEqual([e[0] for e in self.inj.ev], ["btn"])

    def test_released_means_everything_is_released(self):
        phone, pc = self.phone(), self.peer()
        fid = self.view(pc)
        pc.send("mod ctrl 1")
        pc.send("tap %d 5 5 L" % fid)
        phone.send("up l")
        self.assertTrue(keys.wait(lambda: pc.send("ping") and pc.lines("released") and not self.pad.held), self.pad.held)
        self.assertEqual(self.pad.owners, {})

    def test_dropped_point_expires_and_yields_to_other_devices(self):
        phone, pc = self.phone(), self.peer()
        fid = self.view(pc)
        take = pr.PckLink.take
        for why in ("old", "moved"):
            pc.send("tap %d 0 0 L" % fid)
            with mock.patch.object(pr.PckLink, "take", lambda s, kind: kind != "move" and take(s, kind)):
                pc.send("tap %d 640 360 d" % fid)
            with mock.patch.object(pr, "PCK_DROP_S", 0.2 if why == "old" else 60):
                if why == "old":
                    time.sleep(0.4)
                else:
                    phone.send("move 3 3")
                self.inj.ev.clear()
                pc.send("up l")
            self.assertEqual([e[0] for e in self.inj.ev], ["btn"], why)

    def test_pointer_stays_while_another_device_drags(self):
        phone, pc = self.phone(), self.peer()
        fid = self.view(pc)
        for b in ("l", "r"):
            phone.send("down %s" % b)
            self.inj.ev.clear()
            n = len(pc.lines("tapped"))
            pc.send("tap %d 5 5 m" % fid)
            pc.send("tap %d 5 5 l" % fid)
            pc.send("tap %d 5 5 r" % fid)
            self.assertEqual(pc.lines("tapped")[n:], ["tapped %d busy" % fid] * 2, b)
            pc.send("wheel 1")
            a = pc.c.seq
            pc.send("wheelf 120")
            pc.send("hwheel 1")
            pc.send("hwheelf 120")
            self.assertEqual(pc.lines("pno")[-4:], ["pno %d busy" % k for k in range(a, a + 4)], b)
            self.assertEqual(self.inj.ev, [], "矢印もホイールも動かさない")
            phone.send("up %s" % b)
        self.inj.ev.clear()
        pc.send("tap %d 5 5 m" % fid)
        pc.send("wheelf 120")
        self.assertEqual([e[0] for e in self.inj.ev], ["abs", "wheelf"])

    def test_bad_values_of_old_taps_do_not_cut_pckeys(self):
        pc = self.peer()
        fid = self.view(pc)
        self.inj.ev.clear()
        for cmd in ("tap %d -1 5 l" % fid, "tap %d 1 99999 r" % fid, "tap %d NaN 1 m" % fid, "tap x 1 1 l"):
            self.assertTrue(pc.send(cmd).startswith("ok "), cmd)
        self.assertEqual(pc.lines("tapped"), ["tapped %d out" % fid] * 2 + ["tapped 0 old"])
        self.assertEqual(self.inj.ev, [])
        phone = self.phone()
        self.assertEqual(phone.send("tap %d -1 5 l" % fid), "ng form", "ほかの端末は今のまま")

    def test_owner_is_told_when_another_device_releases(self):
        phone, pc = self.phone(), self.peer()
        fid = self.view(pc)

        def told(n):
            return keys.wait(lambda: pc.send("ping") and len(pc.lines("released")) == n)
        for k, cmd in enumerate(("up l", "click l"), 1):
            pc.send("tap %d 5 5 L" % fid)
            phone.send(cmd)
            self.assertEqual(self.pad.held, set(), cmd)
            self.assertTrue(told(k), cmd)
        pc.send("tap %d 5 5 L" % fid)
        pc.send("up l")   # 自分で離した物は知らせない
        pc.send("tap %d 5 5 L" % fid)
        pc.send("release")
        for _ in range(4):
            pc.send("ping")
            time.sleep(0.1)
        self.assertEqual(len(pc.lines("released")), 2)
        self.assertEqual(phone.lines("released"), [])

    def test_time_out_tells_once(self):
        pc = self.peer()
        pc.send("tap %d 5 5 L" % self.view(pc))
        self.pad.last_move -= pr.HOLD + 1
        for _ in range(12):
            pc.send("ping")
            time.sleep(0.05)
        self.assertEqual(len(pc.lines("released")), 1)

    def test_no_pckeys_on_bluetooth(self):
        p = self.piped(self.srv, "ble", BT, self.entries["bt1"].key, "bt1")
        self.assertTrue(p.send("ping").startswith("ok"))
        self.assertNotIn("pckeys", p.caps())
        self.assertTrue(p.send("pckeys 1").startswith("ok"))
        self.assertEqual(self.srv.pckeys, {})
        self.assertEqual(p.send("pkey - enter"), "ng form")

    def test_view_off_then_on_says_nothing(self):
        pc = self.peer()
        self.view(pc)
        pc.send("view 0 off 0 0")
        time.sleep(0.4)
        self.view(pc)
        pc.send("ping")
        self.assertEqual(pc.lines("pcap"), [])


if __name__ == "__main__":
    unittest.main()
