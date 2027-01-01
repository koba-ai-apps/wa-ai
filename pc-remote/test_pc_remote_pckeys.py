# -*- coding: utf-8 -*-
"""pckeys（PC 版の画面共有の操作）の試験。本物の入力・画面の撮りは使わない（偽の SendInput・偽の撮り手）。

    python -m unittest test_pc_remote_pckeys   （pc-remote の中で）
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

KEY, OTHER = base.KEY, base.OTHER
FakeInj, FakeGrab, Clock = base.FakeInj, base.FakeGrab, base.Clock


class Inj(FakeInj):
    """押した向き（下げ・上げ）まで残す偽の入れ手。"""

    def keys(self, combo):
        self.ev.append(("combo", tuple(combo)))
        return getattr(self, "keys_ok", True)


class Peer:
    """サーバーにつなぐ偽の端末。印を確かめた行を全部 got へ、命令ごとの ok まで読む。"""

    def __init__(self, port, key=KEY, dev="pc1"):
        self.c = base.Client(port, key=key, dev=dev)
        self.got = []

    def read(self):
        r = self.c.f.readline().strip()
        if not r or r.startswith("ng "):
            return r
        body, mac = r.rsplit(" ", 1)
        assert pr.sign_reply(self.c.key, self.c.nonce, body) == mac, r
        self.got.append(body)
        return body

    def send(self, cmd):
        line = self.c.line(cmd)
        self.c.s.sendall((line + "\n").encode())
        want = "ok %d" % self.c.seq
        while True:
            body = self.read()
            if body == want or not body or body.startswith("ng "):
                if body == want and not any(x.startswith("caps ") for x in self.got):
                    self.read()   # 最初の ok の直後の caps
                return body

    def lines(self, *head):
        return [x for x in self.got if x.split(" ")[0] in head]

    def caps(self):
        return self.lines("caps")[0].split(" ")

    def close(self):
        self.c.close()


def pc_entry(key=OTHER):
    return pr.Entry(key, None, None, None, False, "pc")


def wait(cond, sec=3.0):
    end = time.time() + sec
    while time.time() < end:
        if cond():
            return True
        time.sleep(0.02)
    return False


class ParseTest(unittest.TestCase):
    def test_key_table(self):
        self.assertEqual(pr.check_args("pkey", ["ctrl", "c"]), (("ctrl",), "c", None))
        self.assertEqual(pr.check_args("pkey", ["ctrl+shift", "esc"]), (("ctrl", "shift"), "esc", None))
        self.assertEqual(pr.check_args("pkey", ["-", "f12"]), ((), "f12", None))
        for name in ("home", "end", "pageup", "pagedown", "delete", "insert", "space", "win", "apps", "left", "up",
                     "right", "down", "tab", "esc", "enter", "backspace", "a", "z", "0", "9", "f1", "plus", "minus"):
            self.assertIsNone(pr.check_args("pkey", ["-", name])[2], name)
        for mods, name in (("-", "f13"), ("-", "F1"), ("-", "printscreen"), ("meta", "a"), ("ctrl+ctrl", "a"),
                           ("ctrl+", "a"), ("", "a"), ("ctrl+alt+shift+win+ctrl+alt", "a"), ("-", "x" * 5000),
                           ("-", "nan")):
            self.assertEqual(pr.check_args("pkey", [mods, name]), (None, None, "name"), (mods, name[:20]))
        for mods, name in (("ctrl+alt", "delete"), ("alt+ctrl+shift", "delete"), ("win", "l"), ("ctrl+win", "l")):
            self.assertEqual(pr.check_args("pkey", [mods, name]), (None, None, "blocked"), (mods, name))
        for bad in ([], ["ctrl"], ["ctrl", "a", "b"]):
            with self.assertRaises(pr.Bad):
                pr.check_args("pkey", bad)

    def test_tap_values_do_not_break_the_line(self):
        self.assertEqual(pr.check_args("tap", ["7", "10", "20", "L"]), (7, 10, 20, "L"))
        for x in ("-1", "NaN", "inf", "1e9", "9" * 40, "4097", "1.5", "²", ""):
            self.assertEqual(pr.check_args("tap", ["7", x, "20", "d"]), (7, -1, 20, "d"), x[:10])
        for fid in ("x", "-1", "9" * 19, "NaN"):
            self.assertEqual(pr.check_args("tap", [fid, "1", "2", "R"]), (0, 1, 2, "R"), fid[:10])
        with self.assertRaises(pr.Bad):
            pr.check_args("tap", ["7", "1", "2", "D"])
        for v in (["1"], ["0"]):
            pr.check_args("pckeys", v)
        for bad in ([], ["2"], ["1", "1"]):
            with self.assertRaises(pr.Bad):
                pr.check_args("pckeys", bad)

    def test_rate(self):
        clock = Clock()
        pk = pr.PckLink(clock)
        self.assertEqual(sum(pk.take("act") for _ in range(500)), pr.PCK_ACT_PER_S)
        self.assertTrue(pk.take("move"), "別の枠")
        clock.t += 0.5
        self.assertEqual(sum(pk.take("act") for _ in range(500)), pr.PCK_ACT_PER_S // 2)
        clock.t += 100
        self.assertEqual(sum(pk.take("move") for _ in range(1000)), pr.PCK_MOVE_PER_S, "溜まるのは 1 秒分まで")


class PointTest(unittest.TestCase):
    """画像の上の点 → 画面の px → SendInput の 0〜65535 → Windows が戻す px。"""

    def check(self, desk, region, size, img, want):
        pos = pr.img_to_screen(region, size, *img)
        self.assertEqual(pos, want)
        inj = Inj()
        inj.desk = desk
        pad = pr.Pad(inj)
        self.assertEqual(pad.drag(pos[0], pos[1], "L", "pc"), "ok")
        _, nx, ny = inj.ev[0]
        self.assertEqual(pr.norm_back(nx, ny, desk), want, "Windows が同じ px へ戻す")

    def test_points(self):
        # 縦長 2560x2880 の 1 枚（1920 の画像に縮めた）
        size = pr.fit_size(2560, 2880, 1920)
        self.check((0, 0, 2560, 2880), (0, 0, 2560, 2880), size, (size[0] - 1, size[1] - 1), (2559, 2879))
        self.check((0, 0, 2560, 2880), (0, 0, 2560, 2880), size, (0, 0), (0, 0))
        # 左と上が負の 2 台目（full:2）・幅が画像より大きい
        desk = (-2560, -1440, 4480, 2520)
        self.check(desk, (-2560, -1440, 2560, 1440), (1280, 720), (0, 0), (-2559, -1439))
        self.check(desk, (-2560, -1440, 2560, 1440), (1280, 720), (1279, 719), (-1, -1))
        # 拡大率の違う画面（サーバーは本当の px で動く＝1.5 倍の画面も px の範囲だけで決まる）
        self.check((0, 0, 4480, 1600), (2560, 0, 1920, 1200), (1920, 1200), (100, 200), (2660, 200))
        # 見ている範囲だけを撮った画像（範囲＝切った所）
        self.check((0, 0, 2560, 2880), (640, 1440, 800, 600), (800, 600), (10, 20), (650, 1460))


class PadTest(unittest.TestCase):
    def setUp(self):
        self.inj = Inj()
        self.pad = pr.Pad(self.inj)

    def ups(self):
        return [e for e in self.inj.ev if e[0] == "btn" and e[2] is False or e[0] == "mod" and e[2] is False]

    def test_combo_order_and_held_modifier(self):
        self.assertTrue(self.pad.combo(("shift", "ctrl"), "esc"))
        self.assertEqual(self.inj.ev, [("combo", ((0x11, False), (0x10, False), (0x1B, False)))])
        self.inj.ev.clear()
        self.pad.do("mod", ("ctrl", True), who="phone")
        self.inj.ev.clear()
        self.assertTrue(self.pad.combo(("ctrl",), "c"))
        self.assertEqual(self.inj.ev, [("combo", ((0x43, False),))], "押したままの Ctrl は押し直さない・離さない")
        self.assertIn("ctrl", self.pad.held)
        self.inj.keys_ok = False
        self.assertFalse(self.pad.combo((), "f5"))
        self.pad.release_all(closing=True)
        self.inj.ev.clear()
        self.assertFalse(self.pad.combo((), "f5"), "止まる時の後は打たない")
        self.assertEqual(self.inj.ev, [])

    def fake_ime(self, on=True):
        """日本語入力の偽物。切った・戻したを入れ手の ev に混ぜて順を見る。on=False は相手の日本語入力が切。"""
        ev = self.inj.ev

        def off():
            if not on:
                return None
            ev.append(("ime", "off"))
            return lambda: ev.append(("ime", "on"))
        self.inj.ime_off = off
        old = pr.IME_BACK_S
        self.addCleanup(setattr, pr, "IME_BACK_S", old)

    def test_space_key_cuts_the_ime_like_text_does(self):
        """PC 版の空白は Space のキー（ボタンや動画に効く）。相手の日本語入力が入だと全角になるので、text と同じく打つ間だけ切る。"""
        space = ("combo", ((0x20, False),))
        self.fake_ime()
        pr.IME_BACK_S = 0.1
        self.pad.do("text", ("あ",))
        time.sleep(0.4)   # 戻った後
        self.inj.ev.clear()
        self.assertTrue(self.pad.combo((), "space"))
        self.assertEqual(self.inj.ev, [("ime", "off"), space], "切った状態で打つ")
        time.sleep(0.4)
        self.assertEqual(self.inj.ev[-1], ("ime", "on"), "少し後で戻る")
        self.inj.ev.clear()
        self.assertTrue(self.pad.combo(("shift",), "space"))
        self.assertEqual(self.inj.ev[:2], [("ime", "off"), ("combo", ((0x10, False), (0x20, False)))])
        self.pad.release_all()
        # クリックの直後の空白
        self.inj.ev.clear()
        self.assertTrue(self.pad.tap(5, 5, "l"))
        self.assertTrue(self.pad.combo((), "space"))
        self.assertEqual([e[0] for e in self.inj.ev], ["abs", "btn", "btn", "ime", "combo"])
        self.pad.release_all()

    def test_space_key_after_a_click_into_another_window_cuts_that_window(self):
        """続けて打つ間（戻し待ち）にクリックで前のウィンドウが替わった＝前のウィンドウは戻して、今のウィンドウで切り直す（text と同じ）。"""
        ev, win = self.inj.ev, ["A"]

        def off():
            w = win[0]
            ev.append(("ime", "off", w))

            def back():
                ev.append(("ime", "on", w))
            back.ime = w
            return back
        self.fake_ime()
        self.inj.ime_off, self.inj.ime_window = off, (lambda: win[0])
        pr.IME_BACK_S = 30
        self.pad.do("text", ("か",))
        win[0] = "B"
        ev.clear()
        self.assertTrue(self.pad.combo((), "space"))
        self.assertEqual(ev, [("ime", "on", "A"), ("ime", "off", "B"), ("combo", ((0x20, False),))])
        self.pad.release_all()

    def test_space_key_leaves_the_ime_alone_when_it_is_off_and_other_keys_never_touch_it(self):
        self.fake_ime(on=False)
        self.assertTrue(self.pad.combo((), "space"))
        self.assertEqual(self.inj.ev, [("combo", ((0x20, False),))], "相手が切なら何もしない")
        self.assertIsNone(self.pad.ime_timer)
        self.inj.ev.clear()
        self.fake_ime()
        for mods, name in (((), "enter"), ((), "left"), ((), "backspace"), (("shift",), "tab"), (("ctrl",), "space"), (("alt",), "space"),
                           (("win",), "space"), (("ctrl", "shift"), "space"), ((), "a")):
            self.assertTrue(self.pad.combo(mods, name), name)
        self.pad.do("mod", ("ctrl", True), who="phone")
        self.assertTrue(self.pad.combo((), "space"), "押したままの Ctrl との組は切らない")
        self.pad.release_all()
        self.assertFalse([e for e in self.inj.ev if e[0] == "ime"])

    def test_old_devices_type_as_before(self):
        """古い端末（key・text）は変わらない。"""
        self.fake_ime()
        pr.IME_BACK_S = 30
        self.pad.do("key", ("enter",))
        self.assertEqual([e[0] for e in self.inj.ev], ["combo"])
        self.inj.ev.clear()
        self.pad.do("text", (" ",))
        self.assertEqual(self.inj.ev, [("ime", "off"), ("unit", 0x20)])
        self.pad.release_all()

    def test_extended_keys(self):
        self.pad.combo(("win",), "e")
        self.pad.combo((), "delete")
        self.assertEqual(self.inj.ev, [("combo", ((0x5B, True), (0x45, False))), ("combo", ((0x2E, True),))])

    def test_injector_sends_downs_then_reverse_ups(self):
        """本物の Injector の並べ方（SendInput は差し替え）。"""
        inj = object.__new__(pr.Injector)
        sent = []
        inj._key = lambda vk, scan, flags: (vk, flags)
        inj._go = lambda items: sent.extend(items) or True
        self.assertTrue(pr.Pad(inj).combo(("ctrl", "alt"), "left"))
        self.assertEqual(sent, [(0x11, 0), (0x12, 0), (0x25, 1), (0x25, 3), (0x12, 2), (0x11, 2)])

    def test_drag(self):
        self.assertEqual(self.pad.drag(5, 5, "d", "pc"), "fail", "押していなければ引かない")
        self.assertEqual(self.inj.ev, [])
        self.assertEqual(self.pad.drag(5, 5, "L", "pc"), "ok")
        self.assertEqual(self.pad.drag(50, 60, "d", "pc"), "ok")
        self.assertEqual([e[0] for e in self.inj.ev], ["abs", "btn", "abs"])
        self.assertEqual(self.pad.drag(7, 7, "R", "phone"), "busy")
        self.assertEqual(self.pad.drag(7, 7, "d", "phone"), "fail")
        self.assertIsNone(self.pad.tap(7, 7, "l", "pc2", strict=True), "ほかの端末の押したままは叩いて離さない")
        self.assertEqual(self.pad.held, {"l"})
        self.pad.do("up", ("l",), who="pc2", strict=True)
        self.pad.do("click", ("l",), who="pc2", strict=True)
        self.pad.do("down", ("l",), who="pc2", strict=True)
        self.assertEqual(self.pad.held, {"l"})
        self.assertEqual(self.ups(), [])
        self.pad.do("up", ("l",), who="pc", strict=True)
        self.assertEqual((self.pad.held, self.pad.owners), (set(), {}))
        self.inj.abs_ok = False
        self.assertEqual(self.pad.drag(5, 5, "L", "pc"), "fail")
        self.assertEqual(self.pad.held, set())

    def test_release_for(self):
        self.pad.drag(5, 5, "L", "pc")
        self.pad.do("mod", ("ctrl", True), who="phone")
        self.pad.do("mod", ("shift", True), who="pc", strict=True)
        self.pad.do("mod", ("shift", True), who="phone")
        self.assertEqual(self.pad.release_for("pc", own_only=True), (1, 0))
        self.assertEqual(self.pad.held, {"ctrl", "shift"}, "自分だけの釦を離す・ほかの端末と一緒の物は残す")
        self.assertEqual(self.pad.release_for("phone", False, set()), (2, 0))
        self.assertEqual(self.pad.held, set())

    def test_same_modifier_held_by_both(self):
        """スマホ（覚えない端末）と pckeys の端末が同じ修飾を押した: どちらが先でも、片方が切れても離さない。"""
        for first in ("phone", "pc"):
            calls = [lambda: self.pad.do("mod", ("shift", True)),
                     lambda: self.pad.do("mod", ("shift", True), who="pc", strict=True)]
            for f in (calls if first == "phone" else calls[::-1]):
                f()
            self.assertEqual(self.pad.release_for("pc", True), (0, 0), first)
            self.assertEqual(self.pad.held, {"shift"}, first)
            self.pad.do("mod", ("shift", False))
            self.assertEqual((self.pad.held, self.pad.owners), (set(), {}))
        self.pad.do("mod", ("shift", True), who="pc", strict=True)
        self.pad.do("mod", ("shift", True))
        self.assertEqual(self.pad.release_for("x7pro", False, {"pc"}), (0, 0), "電話が切れても PC 版の分は残る")
        self.pad.do("mod", ("shift", False), who="pc", strict=True)
        self.assertEqual(self.pad.held, set(), "残りは PC 版だけ＝PC 版が離せば離れる")

    def test_old_device_leaving_keeps_pckeys_hold(self):
        self.pad.drag(5, 5, "L", "pc")
        self.pad.do("down", ("r",))
        self.pad.do("mod", ("ctrl", True))
        self.assertEqual(self.pad.release_for("phone", False, {"pc"}), (2, 0), "古い端末の分は今まで通り全部")
        self.assertEqual(self.pad.held, {"l"})
        self.assertEqual(self.pad.release_for("phone", False, set()), (1, 0), "pckeys の端末がいなければ今まで通り")

    def test_hold_expired_frees_new_buttons(self):
        clock = Clock()
        pad = pr.Pad(self.inj, clock=clock)
        pad.drag(5, 5, "R", "pc")
        clock.t += pr.HOLD - 1
        self.assertFalse(pad.hold_expired())
        clock.t += 2
        self.assertTrue(pad.hold_expired())
        self.assertEqual((pad.held, pad.owners), (set(), {}))
        self.assertIn(("btn", "r", False), self.inj.ev)

    def test_tell_freed_skips_a_device_still_holding(self):
        srv = pr.Server(self.pad, port=0, keys=lambda: {"x7pro": KEY}, idle=1)
        try:
            self.pad.drag(5, 5, "L", "pc")
            srv.active.update({"pc": object(), "phone": object()})
            srv.pressers = {"pc": {"l"}, "phone": {"ctrl"}}
            srv._tell_freed(1, but="other")
            self.assertEqual(srv.release_due, {"phone"})
            self.assertEqual(srv.pressers, {"pc": {"l"}})
        finally:
            srv.close()


class ServerTest(unittest.TestCase):
    def setUp(self):
        self.inj = Inj()
        self.inj.desk = (-1920, 0, 3840, 1080)
        self.pad = pr.Pad(self.inj)
        self.grab = FakeGrab()
        self.keys = {"x7pro": KEY, "pc1": pc_entry()}
        self.log = []
        self.peers = []
        p = mock.patch.object(pr, "log", self.log.append)
        p.start()
        self.addCleanup(p.stop)
        self.srv = self.serve(screen=self.grab)

    def serve(self, **kw):
        srv = pr.Server(self.pad, port=0, keys=lambda: self.keys, idle=3, **kw)
        threading.Thread(target=srv.serve_forever, daemon=True).start()
        self.addCleanup(srv.close)
        return srv

    def tearDown(self):
        for p in self.peers:
            p.close()

    def pc(self, declare=True, srv=None):
        p = Peer((srv or self.srv).port, key=OTHER, dev="pc1")
        self.peers.append(p)
        self.assertTrue(p.send("ping").startswith("ok"))
        if declare:
            p.send("pckeys 1")
        return p

    def phone(self):
        p = Peer(self.srv.port, key=KEY, dev="x7pro")
        self.peers.append(p)
        p.send("ping")
        return p

    def view(self, p, mode="full"):
        def got():
            p.send("view 0 %s 60 1280" % mode)
            time.sleep(0.02)
            return p.lines("frame")
        self.assertTrue(wait(got), "絵が来ない")
        return int(p.lines("frame")[-1].split(" ")[1])

    def buttons(self):
        return [e for e in self.inj.ev if e[0] == "btn"]

    def test_caps(self):
        self.assertIn("pckeys", self.pc().caps())
        self.assertNotIn("pckeys", self.pc(srv=self.serve()).caps(), "映せない受け口")
        conv = pr.Server(pr.Pad(pr.NullInj()), port=0, keys=lambda: self.keys, idle=3, screen=self.grab)
        self.addCleanup(conv.close)
        self.assertNotIn("pckeys", conv.caps("wifi", "pc1").split(" "), "打てない受け口")
        self.assertIn("pckeys", self.srv.caps("wifi", "pc1").split(" "))
        self.assertNotIn("pckeys", self.srv.caps("ble", "x7pro").split(" "))

    def test_keys_reach_injector_and_refusals_keep_the_connection(self):
        p = self.pc()
        self.inj.ev.clear()
        p.send("pkey ctrl+shift esc")
        self.assertEqual(self.inj.ev, [("combo", ((0x11, False), (0x10, False), (0x1B, False)))])
        self.assertEqual(p.lines("pno"), [])
        self.inj.ev.clear()
        p.send("pkey - secretkey")
        a = p.c.seq
        p.send("pkey ctrl+alt delete")
        b = p.c.seq
        p.send("pkey win l")
        c = p.c.seq
        self.inj.keys_ok = False
        p.send("pkey - f5")
        d = p.c.seq
        self.assertEqual(p.lines("pno"), ["pno %d name" % a, "pno %d blocked" % b, "pno %d blocked" % c, "pno %d fail" % d])
        self.assertEqual(len(self.inj.ev), 1, "打ったのは f5 だけ")
        self.assertTrue(p.send("ping").startswith("ok"))
        self.assertFalse([x for x in self.log if "secretkey" in x or "esc" in x.split() or "f5" in x.split()], "打った物を記録しない")

    def test_busy_while_choosing(self):
        p = self.pc()
        self.inj.ev.clear()
        self.assertTrue(self.srv.pick_lock.acquire(blocking=False))
        try:
            p.send("pkey - enter")
            self.assertEqual(p.lines("pno"), ["pno %d busy" % p.c.seq])
            p.send("tap 1 5 5 L")
            p.send("tap 1 5 5 d")
            self.assertEqual(p.lines("tapped"), ["tapped 1 busy"])
            self.assertEqual(self.inj.ev, [])
        finally:
            self.srv.pick_lock.release()

    def test_press_drag_release(self):
        p = self.pc()
        fid = self.view(p)
        self.inj.ev.clear()
        p.send("tap %d 0 0 L" % fid)
        p.send("tap %d 640 360 d" % fid)
        p.send("up l")
        self.assertEqual([e[0] for e in self.inj.ev], ["abs", "btn", "abs", "btn"])
        self.assertEqual(self.buttons(), [("btn", "l", True), ("btn", "l", False)])
        self.assertEqual(p.lines("tapped"), ["tapped %d ok" % fid], "d には訳を返さない")
        self.assertEqual(self.srv.pressers, {})
        p.send("tap 999999 1 1 L")
        p.send("tap %d NaN 1 R" % fid)
        p.send("tap %d 99999999 1 d" % fid)
        self.assertEqual(p.lines("tapped")[1:], ["tapped 999999 old", "tapped %d out" % fid])
        self.assertTrue(p.send("ping").startswith("ok"))

    def test_drag_ignores_stale_picture_press_does_not(self):
        p = self.pc()
        fid = self.view(p)
        p.send("tap %d 1 1 L" % fid)
        self.inj.ev.clear()
        with mock.patch.object(pr.ScreenFeed, "stale_for", lambda self, f: 99.0):
            p.send("tap %d 9 9 d" % fid)
            p.send("tap %d 9 9 R" % fid)
        self.assertEqual([e[0] for e in self.inj.ev], ["abs"])
        self.assertEqual(p.lines("tapped")[-1], "tapped %d old" % fid)

    def test_disconnect_mid_drag_releases(self):
        p = self.pc()
        p.send("tap %d 1 1 L" % self.view(p))
        self.assertEqual(self.pad.held, {"l"})
        p.close()
        self.peers.remove(p)
        self.assertTrue(wait(lambda: not self.pad.held))
        self.assertEqual(self.buttons()[-1], ("btn", "l", False))
        self.assertTrue(wait(lambda: not self.srv.pckeys and not self.srv.nozoom))

    def test_silence_mid_drag_releases(self):
        srv = pr.Server(self.pad, port=0, keys=lambda: self.keys, idle=0.8, screen=self.grab)
        threading.Thread(target=srv.serve_forever, daemon=True).start()
        self.addCleanup(srv.close)
        p = self.pc(srv=srv)
        p.send("tap %d 1 1 L" % self.view(p))
        self.assertEqual(self.pad.held, {"l"})
        self.assertTrue(wait(lambda: not self.pad.held, 4), "黙ったら離す")

    def test_other_devices_hold_survives(self):
        pc, phone = self.pc(), self.phone()
        phone.send("mod ctrl 1")
        pc.send("tap %d 1 1 L" % self.view(pc))
        self.assertEqual(self.pad.held, {"ctrl", "l"})
        pc.close()
        self.peers.remove(pc)
        self.assertTrue(wait(lambda: self.pad.held == {"ctrl"}), "PC 版が切れても電話の Ctrl は残る")
        self.assertNotIn(("mod", "ctrl", False), self.inj.ev)
        pc = self.pc()
        pc.send("tap %d 1 1 L" % self.view(pc))
        phone.close()
        self.peers.remove(phone)
        self.assertTrue(wait(lambda: self.pad.held == {"l"}), "電話が切れても PC 版の釦は残る")
        pc.send("ping")
        self.assertEqual(pc.lines("released"), [], "離していない端末には知らせない")

    def test_reconnect_and_pckeys_off_release_only_own(self):
        pc, phone = self.pc(), self.phone()
        phone.send("mod shift 1")
        pc.send("tap %d 1 1 L" % self.view(pc))
        again = self.pc()
        self.assertEqual(self.pad.held, {"shift"}, "つなぎ直し＝前の接続の自分の分だけ離す")
        again.send("tap %d 1 1 L" % self.view(again))
        again.send("pckeys 0")
        self.assertEqual(self.pad.held, {"shift"})
        self.assertEqual(again.send("pkey - enter"), "ng form", "やめた後は受けない")

    def test_hold_expired_tells_the_pc(self):
        pc = self.pc()
        pc.send("tap %d 1 1 L" % self.view(pc))
        self.pad.last_move -= pr.HOLD + 1
        self.assertTrue(wait(lambda: pc.send("ping") and pc.lines("released")))
        self.assertEqual(self.pad.held, set())

    def test_new_lines_need_the_declaration(self):
        for cmd in ("pkey ctrl c", "tap 1 1 1 L", "tap 1 1 1 R", "tap 1 1 1 d"):
            p = self.pc(declare=False)
            self.inj.ev.clear()
            self.assertEqual(p.send(cmd), "ng form", cmd)
            self.assertEqual(self.inj.ev, [], cmd)

    def test_watch_and_bad_key_cannot_operate(self):
        for cmd in ("pkey ctrl c", "tap 1 1 1 L", "pckeys 1"):
            srv = pr.Server(self.pad, port=0, keys=lambda: self.keys, idle=3, screen=self.grab)
            srv.notes = mock.Mock()
            srv.notes.diff.return_value = ([], False)
            srv._tell_notify = lambda *a: None
            threading.Thread(target=srv.serve_forever, daemon=True).start()
            self.addCleanup(srv.close)
            p = Peer(srv.port, key=OTHER, dev="pc1")
            self.peers.append(p)
            p.c.s.sendall((p.c.line("notify 1") + "\n").encode())
            self.assertEqual(p.read(), "ok 1")
            self.inj.ev.clear()
            p.c.s.sendall((p.c.line(cmd) + "\n").encode())
            self.assertEqual(p.read(), "ng watch", cmd)
            self.assertEqual((self.inj.ev, srv.pckeys), ([], {}))
        p = Peer(self.srv.port, key=bytes(range(2, 34)), dev="pc1")
        self.peers.append(p)
        self.assertEqual(p.send("pkey ctrl c"), "ng key")

    def test_old_phone_gets_nothing_new(self):
        p = self.phone()
        fid = self.view(p)
        p.send("tap %d 5 5 l" % fid)
        p.send("key enter")
        self.grab.fail = True
        end = time.time() + 2.5
        while time.time() < end:
            p.send("view %d full 60 1280" % fid)
            time.sleep(0.1)
        self.assertEqual(p.lines("parea", "pcap", "pno"), [])
        self.assertEqual({x.split(" ")[0] for x in p.got} - {"ok", "caps", "addrs", "frame", "tapped", "peers", "mates", "choices"}, set())

    def test_area_line(self):
        p = self.pc()
        fid = self.view(p)
        i = next(k for k, x in enumerate(p.got) if x.startswith("frame %d " % fid))
        self.assertEqual(p.got[i - 1], "parea %d full 0 0 1920 1080 0 0 1920 1080" % fid)
        feed = pr.ScreenFeed(self.grab, "wifi")
        self.addCleanup(feed.close)
        with feed.cv:
            feed._publish((-1800, 100, 800, 600), (800, 600), "full:2", b"x", "j", False, False, 0.0,
                          (-1920, 0, 1920, 1080))
        self.assertEqual(feed.area_line(feed.fid), "parea %d full:2 -1800 100 800 600 -1920 0 1920 1080" % feed.fid)
        self.assertIsNone(feed.area_line(12345))

    def test_capture_lost_and_back(self):
        pc = self.pc()
        fid = self.view(pc)

        def until(want):
            def got():
                pc.send("view %d full 60 1280" % fid)
                time.sleep(0.05)
                return pc.lines("pcap") == want
            self.assertTrue(wait(got, 5), (want, pc.lines("pcap")))
        with mock.patch.object(pr, "CAP_LOST_S", 0.3):
            self.assertEqual(pc.lines("pcap"), [])
            self.grab.fail = True
            until(["pcap no"])
            self.grab.fail = False
            until(["pcap no", "pcap ok"])

    def test_zoom_peers_ignore_pc_viewers(self):
        phone = self.phone()
        pc = self.pc(declare=False)   # 前の版の PC 版（見るだけ・pckeys を言わない）＝鍵の種類で分かる
        self.view(pc)
        for _ in range(8):
            pc.send("view 0 full 60 1280")
            phone.send("ping")
            time.sleep(0.05)
        self.assertEqual(phone.lines("peers"), [], "PC 版だけが映している＝電話の2本指は今まで通り")
        self.keys["zf5"] = bytes(range(3, 35))
        other = Peer(self.srv.port, key=self.keys["zf5"], dev="zf5")
        self.peers.append(other)
        other.send("ping")
        self.view(other)

        def got():
            other.send("view 0 full 60 1280")
            phone.send("ping")
            return phone.lines("peers") == ["peers 1"]
        self.assertTrue(wait(got), "映している電話は数える")

    def test_cursor_line_for_pc(self):
        class Cur:
            def read(self):
                return 960, 540, True, "hand"
        srv = self.serve(screen=self.grab, cursor=Cur())
        pc = self.pc(srv=srv)

        def got():
            pc.send("view 0 full 60 1280")
            time.sleep(0.02)
            return pc.lines("cur")
        self.assertTrue(wait(got))
        self.assertEqual(pc.lines("cur")[0], "cur 5000 5000 hand")

    def test_move_flood_is_dropped_not_disconnected(self):
        p = self.pc()
        fid = self.view(p)
        p.send("tap %d 1 1 L" % fid)
        self.inj.ev.clear()
        with mock.patch.object(pr.PckLink, "take", lambda self, kind: False):
            p.send("tap %d 2 2 d" % fid)
            p.send("pkey - enter")
            a = p.c.seq
            p.send("tap %d 2 2 R" % fid)
        self.assertEqual([e[0] for e in self.inj.ev], ["abs"], "押す前に、捨てた点へ動かすだけ（押さない）")
        self.assertEqual((p.lines("pno"), p.lines("tapped")[-1]), (["pno %d rate" % a], "tapped %d busy" % fid))
        p.send("up l")
        self.assertEqual(self.pad.held, set(), "離すのは上限に掛けない")


if __name__ == "__main__":
    unittest.main()
