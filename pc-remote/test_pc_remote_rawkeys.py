# -*- coding: utf-8 -*-
"""直接入力（caps rawkeys・rkey・rheld・ime）の試験。本物の入力・画面の撮り・日本語入力は使わない（偽の SendInput・偽の撮り手）。

    python -m unittest test_pc_remote_rawkeys   （pc-remote の中で）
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
import test_pc_remote_pckfix as fix  # noqa: E402
import test_pc_remote_pckroi as roi  # noqa: E402

KEY, OTHER, Clock = base.KEY, base.OTHER, base.Clock
Peer, wait, pc_entry = keys.Peer, keys.wait, keys.pc_entry


class Inj(keys.Inj):
    """直接入力の打てる偽の入れ手。"""

    SCAN = True

    def scan(self, sc, down):
        self.ev.append(("scan", sc, down))
        return getattr(self, "scan_ok", True)

    def ime_state(self):
        return getattr(self, "ime", "off")


def scans(inj):
    return [(e[1], e[2]) for e in inj.ev if e[0] == "scan"]


def watchers():
    return [t for t in threading.enumerate() if t.name == "ime-watch" and t.is_alive()]


class ParseTest(unittest.TestCase):
    def test_scan_codes(self):
        for sc in ("01", "1e", "29", "70", "73", "79", "7b", "7d", "37", "54", "56", "e01d", "e038", "e037", "e11d", "e05b"):
            self.assertEqual(pr.check_args("rkey", ["d", sc]), ("d", sc), sc)
        self.assertEqual(pr.check_args("rkey", ["u", "e036"]), ("u", "36"), "拾い方で拡張の印が付く右 Shift")
        self.assertEqual(pr.check_args("rkey", ["r", "e045"]), ("r", "45"), "NumLock")
        for bad in ("", "0", "00", "1E", "0x1e", "e05e", "e05f", "e063", "e11c", "ff", "1e1e", "zz", "-1", "²", "a" * 5000):
            self.assertEqual(pr.check_args("rkey", ["d", bad]), ("d", None), bad[:10])
        for bad in (["d"], ["x", "1e"], ["d", "1e", "1f"], []):
            with self.assertRaises(pr.Bad):
                pr.check_args("rkey", bad)
        self.assertEqual(pr.check_args("rheld", ["-"]), (frozenset(),))
        self.assertEqual(pr.check_args("rheld", ["1e,e036,zz,,e05f"]), (frozenset(("1e", "36")),))
        self.assertEqual(pr.check_args("rheld", [",".join(["1e"] * 1000)]), (frozenset(("1e",)),))
        for v in ("1", "0"):
            pr.check_args("rawkeys", [v])
        for cmd, bad in (("rawkeys", []), ("rawkeys", ["2"]), ("rheld", []), ("rheld", ["1e", "1f"])):
            with self.assertRaises(pr.Bad):
                pr.check_args(cmd, bad)

    def test_tables(self):
        self.assertEqual(set(pr.PCK_SCANS), set(pr.PCK_KEYS), "pkey の名前は全部、同じ物理キーが分かる")
        for v in pr.PCK_SCANS.values():
            self.assertLessEqual(set(v), pr.RAW_SCANS)
        self.assertLessEqual(pr.RAW_MOD_SCANS | pr.IME_KEYS | set(pr.RAW_BY_VK), pr.RAW_SCANS)
        self.assertEqual((pr.PCK_SCANS["a"], pr.PCK_SCANS["q"], pr.PCK_SCANS["0"], pr.PCK_SCANS["z"], pr.PCK_SCANS["m"],
                          pr.PCK_SCANS["f10"]), (("1e",), ("10",), ("0b",), ("2c",), ("32",), ("44",)))

    def test_injector_flags(self):
        """本物の Injector の並べ方（SendInput は差し替え）。(vk, scan, flags)"""
        inj = object.__new__(pr.Injector)
        sent = []
        inj._key = lambda vk, scan, flags: (vk, scan, flags)
        inj._go = lambda items: sent.extend(items) or True
        for sc in ("1e", "29", "36", "7d", "e01d", "e037", "e11d", "45"):
            self.assertTrue(inj.scan(sc, True))
            inj.scan(sc, False)
        self.assertEqual(sent, [
            (0, 0x1E, 8), (0, 0x1E, 10), (0, 0x29, 8), (0, 0x29, 10), (0, 0x36, 8), (0, 0x36, 10), (0, 0x7D, 8), (0, 0x7D, 10),
            (0, 0x1D, 9), (0, 0x1D, 11), (0, 0x37, 9), (0, 0x37, 11), (0x13, 0x45, 0), (0x13, 0x45, 2), (0x90, 0x45, 1),
            (0x90, 0x45, 3)])


class PadTest(unittest.TestCase):
    def setUp(self):
        self.inj, self.clock = Inj(), Clock()
        self.pad = pr.Pad(self.inj, clock=self.clock)

    def raw(self, act, sc, who="pc"):
        return self.pad.raw(act, sc, who)

    def test_down_up_and_ownership(self):
        self.assertEqual(self.raw("u", "1e"), "skip", "押していない物は離さない")
        self.assertEqual(self.raw("r", "1e"), "skip", "押していない物はくり返さない")
        self.assertEqual(self.inj.ev, [])
        self.assertEqual(self.raw("d", "1e"), "ok")
        self.assertEqual(self.raw("u", "1e", "pc2"), "skip", "ほかの端末の物は離さない")
        self.assertEqual(self.raw("r", "1e", "pc2"), "skip")
        self.assertEqual(self.raw("u", "1e"), "ok")
        self.assertEqual(scans(self.inj), [("1e", True), ("1e", False)])
        self.assertEqual((self.pad.held, self.pad.owners, self.pad.rep_at), (set(), {}, {}))

    def test_two_devices_same_key(self):
        self.raw("d", "1e")
        self.raw("d", "1e", "pc2")
        self.raw("u", "1e")
        self.assertEqual(self.pad.held, {"k:1e"})
        self.assertNotIn(("1e", False), scans(self.inj))
        self.raw("u", "1e", "pc2")
        self.assertEqual(scans(self.inj)[-1], ("1e", False))

    def test_failed_send_is_not_held_and_failed_release_retries(self):
        self.inj.scan_ok = False
        self.assertEqual(self.raw("d", "1e"), "fail")
        self.assertEqual(self.pad.held, set())
        self.inj.scan_ok = True
        self.raw("d", "1e")
        self.inj.scan_ok = False
        self.raw("u", "1e")
        self.assertEqual(self.pad.stuck, {"k:1e"})
        self.inj.scan_ok = True
        self.assertEqual(self.pad.retry(), 1)
        self.assertEqual(scans(self.inj)[-1], ("1e", False))

    def test_repeat_is_thinned(self):
        self.raw("d", "0e")
        self.assertEqual(self.raw("r", "0e"), "skip", "詰まりが解けて d のすぐ後に届いた分")
        self.clock.t += 0.3
        got = [self.raw("r", "0e") for _ in range(50)]
        self.assertEqual(got.count("ok"), 1, "まとまって届いた分は間引く")
        for _ in range(10):
            self.clock.t += 0.033
            self.assertEqual(self.raw("r", "0e"), "ok")
        self.clock.t += pr.RAW_REPEAT_MIN_S / 2
        self.assertEqual(self.raw("r", "0e"), "skip")
        self.assertEqual(len(scans(self.inj)), 12)

    def test_typing_fast_is_not_thinned(self):
        for _ in range(100):
            self.assertEqual(self.raw("d", "1e"), "ok")
            self.raw("u", "1e")
        self.assertEqual(len(scans(self.inj)), 200)

    def test_blocked_only_when_the_set_is_formed(self):
        for sc in ("1d", "38"):
            self.raw("d", sc)
        self.inj.ev.clear()
        for sc in ("e053", "53"):
            self.assertEqual(self.raw("d", sc), "blocked", sc)
        self.assertEqual(self.raw("d", "26"), "ok", "Win が無ければ l は打てる")
        self.pad.release_all()
        self.raw("d", "e01d")
        self.raw("d", "e038")
        self.assertEqual(self.raw("d", "e053"), "blocked", "右の Ctrl・Alt でも")
        self.pad.release_all()
        self.pad.do("mod", ("ctrl", True))
        self.raw("d", "38")
        self.assertEqual(self.raw("d", "e053"), "blocked", "mod の Ctrl と直接入力の Alt")
        self.pad.release_all()
        self.assertEqual(self.raw("d", "e053"), "ok", "Delete だけは打てる")
        self.pad.release_all()
        for win in ("e05b", "e05c"):
            self.raw("d", win)
            self.assertEqual(self.raw("d", "26"), "blocked", win)
            self.pad.release_all()

    def test_delete_held_before_ctrl_alt_does_not_repeat_into_the_set(self):
        self.raw("d", "e053")
        self.raw("d", "1d")
        self.raw("d", "38")
        self.clock.t += 1
        self.assertEqual(self.raw("r", "e053"), "skip")

    def test_sync_releases_missing_and_refreshes(self):
        self.raw("d", "1d")
        self.raw("d", "1e")
        self.raw("d", "30", "pc2")
        self.pad.drag(5, 5, "L", "pc")
        self.inj.ev.clear()
        self.clock.t += pr.HOLD - 1
        self.assertEqual(self.pad.raw_sync("pc", frozenset(("1d", "2a"))), {"k:1e"})
        self.assertEqual(self.pad.held, {"k:1d", "k:30", "l"}, "ほかの端末のキー・釦は離さない")
        self.assertEqual(scans(self.inj), [("1e", False)], "一覧にあるだけの物は押さない")
        self.clock.t += pr.HOLD - 1
        self.assertFalse(self.pad.hold_expired(), "一覧にある物は数え直す")
        self.clock.t += 2
        self.assertTrue(self.pad.hold_expired())
        self.assertEqual(self.pad.held, set())

    def test_sync_of_nothing_held_does_not_refresh(self):
        self.pad.drag(5, 5, "L", "pc")
        self.clock.t += pr.HOLD - 1
        self.pad.raw_sync("pc", frozenset(("1e",)))
        self.clock.t += 2
        self.assertTrue(self.pad.hold_expired(), "持っていないキーの一覧で釦の 20 秒は延びない")

    def test_every_cleanup_releases_raw_keys(self):
        def press():
            self.inj.ev.clear()
            self.raw("d", "1e")
        for clean in (self.pad.release_all, lambda: self.pad.release_for("pc", True), lambda: self.pad.drop_owner("pc"),
                      lambda: self.pad.do("release", ()), lambda: self.pad.raw_sync("pc")):
            press()
            clean()
            self.assertEqual(self.pad.held, set())
            self.assertEqual(scans(self.inj)[-1], ("1e", False))
        press()
        self.pad.release_all(closing=True)
        self.assertEqual(self.raw("d", "1e"), "fail", "止まる時の後は押さない")
        self.assertEqual(self.pad.held, set())

    def test_release_for_keeps_other_pc(self):
        self.raw("d", "1e")
        self.pad.do("mod", ("shift", True))
        self.assertEqual(self.pad.release_for("phone", False, {"pc"}), (1, 0))
        self.assertEqual(self.pad.held, {"k:1e"}, "電話が切れても直接入力の分は残る")

    def test_same_physical_key_as_mod(self):
        for name, sc in (("ctrl", "1d"), ("shift", "2a")):
            for first in ("mod", "raw"):
                for gone_first in ("mod", "raw"):
                    self.inj.ev.clear()
                    acts = {"mod": lambda: self.pad.do("mod", (name, True)), "raw": lambda: self.raw("d", sc)}
                    offs = {"mod": lambda: self.pad.do("mod", (name, False)), "raw": lambda: self.raw("u", sc)}
                    acts[first]()
                    acts["raw" if first == "mod" else "mod"]()
                    offs[gone_first]()
                    ups = [e for e in self.inj.ev if e[0] in ("mod", "scan") and e[2] is False]
                    self.assertEqual(ups, [], (name, first, gone_first, "もう片方が持っている間は離さない"))
                    offs["raw" if gone_first == "mod" else "mod"]()
                    ups = [e for e in self.inj.ev if e[0] in ("mod", "scan") and e[2] is False]
                    self.assertEqual(len(ups), 1, (name, first, gone_first, "残さない"))
                    self.assertEqual((self.pad.held, self.pad.owners, self.pad.stuck), (set(), {}, set()))

    def test_release_all_with_twins_leaves_nothing(self):
        for name, sc in (("ctrl", "1d"), ("shift", "2a")):
            self.inj.ev.clear()
            self.pad.do("mod", (name, True))
            self.raw("d", sc)
            self.pad.release_all()
            self.assertEqual(len([e for e in self.inj.ev if e[0] in ("mod", "scan") and e[2] is False]), 1, name)
            self.assertEqual((self.pad.held, self.pad.stuck), (set(), set()))

    def test_right_shift_and_right_ctrl_are_separate(self):
        self.pad.do("mod", ("shift", True))
        self.raw("d", "36")
        self.raw("u", "36")
        self.assertEqual(scans(self.inj)[-1], ("36", False))
        self.assertEqual(self.pad.held, {"shift"})

    def test_stuck_mod_is_dropped_when_the_same_key_is_pressed_again(self):
        self.pad.do("mod", ("ctrl", True))
        self.inj.mod_ok = False
        self.pad.do("mod", ("ctrl", False))
        self.assertEqual(self.pad.stuck, {"ctrl"})
        self.raw("d", "1d")
        self.assertEqual(self.pad.stuck, set(), "押し直した物を後からやり直しで離さない")

    def test_pkey_with_raw_keys(self):
        for ctrl in ("1d", "e01d"):
            self.raw("d", ctrl)
            self.inj.ev.clear()
            self.assertIs(self.pad.combo(("ctrl",), "c"), True)
            self.assertEqual(self.inj.ev, [("combo", ((0x43, False),))], "持っている Ctrl は押し直さない・離さない")
            self.pad.release_all()
        self.raw("d", "e038")
        self.raw("d", "1d")
        self.inj.ev.clear()
        self.assertEqual(self.pad.combo((), "delete"), "blocked")
        self.assertEqual(self.inj.ev, [])
        self.pad.release_all()
        self.raw("d", "e05b")
        self.assertEqual(self.pad.combo((), "l"), "blocked")
        self.assertEqual(self.pad.combo(("win",), "win"), "busy")
        self.pad.release_all()
        for sc, name in (("1e", "a"), ("e053", "delete"), ("1c", "enter"), ("39", "space"), ("e04b", "left")):
            self.raw("d", sc)
            self.inj.ev.clear()
            self.assertEqual(self.pad.combo((), name), "busy", name)
            self.assertEqual(self.inj.ev, [], "持っているキーを押して離さない")
            self.pad.release_all()

    def test_raw_keys_never_cut_the_ime(self):
        self.inj.ime_off = lambda: self.fail("直接入力の間は切らない")
        for sc in ("39", "1e", "29"):
            self.assertEqual(self.raw("d", sc), "ok")
            self.raw("u", sc)

    def test_cut_ime_is_restored_before_a_raw_key(self):
        ev = self.inj.ev
        self.inj.ime_off = lambda: ev.append(("ime", "off")) or (lambda: ev.append(("ime", "on")))
        pad = pr.Pad(self.inj)
        with mock.patch.object(pr, "IME_BACK_S", 30):
            pad.do("text", ("あ",))
            t0 = time.monotonic()
            self.assertEqual(pad.raw("d", "1e", "pc"), "ok")
        self.assertGreaterEqual(time.monotonic() - t0, pr.IME_RAW_GAP_S * 0.8, "打った字が読まれるまで少し置く")
        self.assertEqual(ev, [("ime", "off"), ("unit", 0x3042), ("ime", "on"), ("scan", "1e", True)])
        self.assertIsNone(pad.ime_timer)
        pad.release_all()

    def test_typing_by_another_device_releases_raw_modifiers_first(self):
        for cmd, arg in (("text", "ab"), ("paste", "ab"), ("key", "nl")):
            for sc in ("1d", "36", "38", "30"):
                self.raw("d", sc)
            self.pad.take_lost()
            self.inj.ev.clear()
            self.pad.do(cmd, (arg,))
            self.assertEqual(self.pad.held, {"k:30"}, (cmd, "修飾だけ離す"))
            self.assertEqual(self.pad.take_lost(), {"pc"}, (cmd, "持ち主へ知らせる"))
            first = [e[0] for e in self.inj.ev].index({"text": "unit", "paste": "paste", "key": "combo"}[cmd])
            ups = [e[1] for e in self.inj.ev[:first] if e[0] == "scan" and e[2] is False]
            self.assertEqual(set(ups), {"1d", "36", "38"}, (cmd, "打つ前に離す"))
            self.assertNotIn("char", [e[0] for e in self.inj.ev], "Ctrl＋字にしない")
            if cmd == "key":
                self.assertEqual(self.inj.ev[first], ("combo", tuple(pr.KEYS["enter"])))
            self.pad.release_all()

    def test_typing_keeps_the_mod_command_modifier_and_other_keys(self):
        self.pad.do("mod", ("ctrl", True))
        self.raw("d", "1d")
        self.inj.ev.clear()
        self.pad.do("text", ("a",))
        self.assertEqual(self.inj.ev, [("char", "a")], "mod の Ctrl は今まで通り Ctrl＋字・同じ物理キーは離さない")
        self.assertEqual(self.pad.held, {"ctrl"})
        self.pad.release_all()

    def test_ime_cut_mark_covers_cutting_and_restoring(self):
        seen, win = [], ["A"]
        self.inj.ime_window = lambda: win[0]

        def off():
            seen.append(("off", pad.ime_cut))
            w = win[0]

            def back():
                seen.append(("on", pad.ime_cut))
            back.ime = w
            return back
        self.inj.ime_off = off
        pad = pr.Pad(self.inj)
        with mock.patch.object(pr, "IME_BACK_S", 30):
            pad.do("text", ("あ",))
            self.assertTrue(pad.ime_cut, "切っている間")
            win[0] = "B"
            pad.do("text", ("い",))
            self.assertTrue(pad.ime_cut, "窓が替わって切り直した後も")
            pad.release_all()
        self.assertEqual(seen, [("off", True), ("on", True), ("off", True), ("on", True)])
        self.assertFalse(pad.ime_cut)
        self.inj.ime_off = lambda: None   # 相手の日本語入力が切＝何も切らない
        pad.do("text", ("う",))
        self.assertFalse(pad.ime_cut)

    def wait_after(self, cmd, n):
        """n 字を cmd で打った直後の直接入力のキーが待つ秒。"""
        self.inj.ime_off = lambda: (lambda: None)
        pad = pr.Pad(self.inj, clock=Clock())
        slept = []
        with mock.patch.object(pr, "IME_BACK_S", 30):
            pad.do(cmd, ("あ" * n,))
            with mock.patch.object(pr.time, "sleep", slept.append):
                pad.raw("d", "1e", "pc")
        pad.release_all()
        return slept[0]

    def test_ime_wait_grows_with_the_typed_length(self):
        self.assertAlmostEqual(self.wait_after("text", 1), pr.IME_RAW_GAP_S + pr.IME_RAW_CHAR_S)
        self.assertAlmostEqual(self.wait_after("text", 200), pr.IME_RAW_GAP_S + 200 * pr.IME_RAW_CHAR_S)
        self.assertAlmostEqual(self.wait_after("text", 1000), pr.IME_RAW_MAX_S, msg="上限")
        self.assertAlmostEqual(self.wait_after("paste", 1000), pr.IME_RAW_GAP_S, msg="貼る時は延ばさない")

    def test_lone_alt_and_win_are_masked_when_the_receiver_releases(self):
        mask = [("1d", True), ("1d", False)]
        cleanups = (("release_all", lambda pad: pad.release_all()), ("release_for", lambda pad: pad.release_for("pc", True)),
                    ("drop_owner", lambda pad: pad.drop_owner("pc")), ("rheld", lambda pad: pad.raw_sync("pc")),
                    ("release", lambda pad: pad.do("release", ())))
        for sc in ("38", "e038", "e05b", "e05c"):
            for name, clean in cleanups:
                self.raw("d", sc)
                self.inj.ev.clear()
                clean(self.pad)
                self.assertEqual(scans(self.inj), mask + [(sc, False)], (sc, name))
            self.raw("d", sc)
            self.inj.ev.clear()
            self.raw("u", sc)
            self.assertEqual(scans(self.inj), [(sc, False)], (sc, "端末の利用者が離した時はそのまま"))
            self.raw("d", sc)
            self.clock.t += pr.HOLD + 1
            self.inj.ev.clear()
            self.assertTrue(self.pad.hold_expired())
            self.assertEqual(scans(self.inj), mask + [(sc, False)], (sc, "時間切れ"))

    def test_no_mask_while_ctrl_is_down(self):
        for hold in (lambda: self.raw("d", "e01d", "pc2"), lambda: self.pad.do("mod", ("ctrl", True))):
            hold()
            self.raw("d", "38")
            self.inj.ev.clear()
            self.pad.release_for("pc", True)
            self.assertEqual(scans(self.inj), [("38", False)])
            self.pad.release_all()

    def test_mask_on_retry(self):
        self.raw("d", "38")
        self.inj.scan_ok = False
        self.pad.release_all()
        self.inj.scan_ok = True
        self.inj.ev.clear()
        self.pad.retry()
        self.assertEqual(scans(self.inj), [("1d", True), ("1d", False), ("38", False)])

    def test_stuck_key_pressed_again_is_not_released_by_retry(self):
        self.raw("d", "1e")
        self.inj.scan_ok = False
        self.raw("u", "1e")
        self.assertEqual(self.pad.stuck, {"k:1e"})
        self.inj.scan_ok = True
        self.raw("d", "1e")
        self.assertEqual(self.pad.stuck, set())
        self.inj.ev.clear()
        self.assertEqual(self.pad.retry(), 0)
        self.assertEqual(self.inj.ev, [])
        self.pad.release_all()

    def test_stuck_raw_twin_is_dropped_when_mod_presses_the_same_key(self):
        self.raw("d", "1d")
        self.inj.scan_ok = False
        self.raw("u", "1d")
        self.inj.scan_ok = True
        self.pad.do("mod", ("ctrl", True))
        self.assertEqual(self.pad.stuck, set())
        self.pad.release_all()

    def test_drop_mods_only(self):
        for sc in ("2a", "e01d", "1e"):
            self.raw("d", sc)
        self.inj.ev.clear()
        self.assertEqual(self.pad.raw_drop_mods("pc"), {"k:2a", "k:e01d"})
        self.assertEqual(self.pad.held, {"k:1e"})


class ServerTest(unittest.TestCase):
    def setUp(self):
        self.inj = Inj()
        self.pad = pr.Pad(self.inj)
        self.grab = base.FakeGrab()
        self.keys = {"x7pro": KEY, "pc1": pc_entry()}
        self.log = []
        self.peers = []
        p = mock.patch.object(pr, "log", self.log.append)
        p.start()
        self.addCleanup(p.stop)
        self.srv = self.serve(screen=self.grab)

    def serve(self, idle=3, **kw):
        srv = pr.Server(self.pad, port=0, keys=lambda: self.keys, idle=idle, **kw)
        threading.Thread(target=srv.serve_forever, daemon=True).start()
        self.addCleanup(srv.close)
        return srv

    def tearDown(self):
        for p in self.peers:
            p.close()

    def pc(self, raw=True, srv=None):
        p = Peer((srv or self.srv).port, key=OTHER, dev="pc1")
        self.peers.append(p)
        p.send("ping")
        p.send("pckeys 1")
        if raw:
            p.send("rawkeys 1")
        return p

    def phone(self):
        p = Peer(self.srv.port, key=KEY, dev="x7pro")
        self.peers.append(p)
        p.send("ping")
        return p

    def gone(self, p):
        p.close()
        self.peers.remove(p)

    def test_caps(self):
        self.assertIn("rawkeys", self.pc().caps())
        self.assertIn("rawkeys", self.srv.caps("wifi", "pc1").split(" "))
        self.assertNotIn("rawkeys", self.srv.caps("ble", "x7pro").split(" "))
        self.assertNotIn("rawkeys", self.serve().caps("wifi", "pc1").split(" "), "映せない受け口")
        for inj in (pr.NullInj(), keys.Inj()):
            srv = pr.Server(pr.Pad(inj), port=0, keys=lambda: self.keys, idle=3, screen=self.grab)
            self.addCleanup(srv.close)
            self.assertNotIn("rawkeys", srv.caps("wifi", "pc1").split(" "), "スキャンコードで打てない受け口")

    def test_new_lines_need_the_declarations(self):
        for declare in ((), ("pckeys 1",), ("pckeys 1", "rawkeys 1", "rawkeys 0"), ("pckeys 1", "rawkeys 1", "pckeys 0")):
            for cmd in ("rkey d 1e", "rheld 1e"):
                p = Peer(self.srv.port, key=OTHER, dev="pc1")
                self.peers.append(p)
                p.send("ping")
                for d in declare:
                    p.send(d)
                self.inj.ev.clear()
                self.assertEqual(p.send(cmd), "ng form", (declare, cmd))
                self.assertEqual(self.inj.ev, [])
        p = Peer(self.srv.port, key=OTHER, dev="pc1")
        self.peers.append(p)
        p.send("ping")
        self.assertEqual(p.send("rawkeys 1"), "ng form", "pckeys 1 の前")

    def test_keys_and_refusals(self):
        p = self.pc()
        self.inj.ev.clear()
        p.send("rkey d 1d")
        p.send("rkey d 1e")
        p.send("rkey u 1e")
        p.send("rkey u 1d")
        self.assertEqual(scans(self.inj), [("1d", True), ("1e", True), ("1e", False), ("1d", False)])
        self.assertEqual((p.lines("pno"), self.srv.pressers), ([], {}))
        p.send("rkey d secretkey")
        a = p.c.seq
        p.send("rkey d 1d")
        p.send("rkey d 38")
        p.send("rkey d e053")
        b = p.c.seq
        self.inj.scan_ok = False
        p.send("rkey d 3f")
        c = p.c.seq
        self.inj.scan_ok = True
        p.send("rkey r zz")
        self.assertEqual(p.lines("pno"), ["pno %d name" % a, "pno %d blocked" % b, "pno %d fail" % c])
        self.assertTrue(p.send("ping").startswith("ok"))
        self.assertFalse([x for x in self.log if "secretkey" in x or "3f" in x.split() or "e053" in x], "打ったキーを記録しない")

    def test_rate(self):
        p = self.pc()
        with mock.patch.object(pr.PckLink, "take", lambda self, kind: False):
            p.send("rkey d 1e")
            a = p.c.seq
            p.send("rkey r 1e")
            p.send("rkey u 1e")   # u は上限に掛けない
        self.assertEqual(p.lines("pno"), ["pno %d rate" % a])
        p.send("rkey d 1e")
        with mock.patch.object(pr.PckLink, "take", lambda self, kind: kind != "key"):
            p.send("rkey u 1e")
        self.assertEqual(self.pad.held, set())
        clock = Clock()
        pk = pr.PckLink(clock)
        self.assertEqual(sum(pk.take("rep") for _ in range(1000)), pr.PCK_REP_PER_S)
        self.assertEqual(sum(pk.take("key") for _ in range(1000)), pr.PCK_KEY_PER_S, "d はくり返しと別に数える")

    def test_disconnect_silence_and_stop_release(self):
        p = self.pc()
        p.send("rkey d 1d")
        self.assertEqual(self.srv.pressers, {"pc1": {"k:1d"}})
        self.gone(p)
        self.assertTrue(wait(lambda: not self.pad.held))
        self.assertEqual(scans(self.inj)[-1], ("1d", False))
        self.assertTrue(wait(lambda: not watchers()), "日本語入力の見張りを残さない")
        srv = self.serve(idle=0.8, screen=self.grab)
        p = self.pc(srv=srv)
        p.send("rkey d 2a")
        self.assertTrue(wait(lambda: not self.pad.held, 4), "黙ったら離す")
        self.assertEqual(scans(self.inj)[-1], ("2a", False))

    def test_rawkeys_off_pckeys_off_and_reconnect_release_own(self):
        phone = self.phone()
        phone.send("mod shift 1")
        for off in ("rawkeys 0", "pckeys 0"):
            p = self.pc()
            p.send("rkey d 1e")
            self.assertEqual(self.pad.held, {"shift", "k:1e"})
            p.send(off)
            self.assertEqual(self.pad.held, {"shift"}, off)
            self.assertNotIn("pc1", self.srv.pressers, off)
            self.assertTrue(wait(lambda: not watchers()), off)
        p = self.pc()   # （前の pckeys を言っていない接続が入れ替わると今まで通り全部離れる＝スマホは押し直す）
        phone.send("mod shift 1")
        p.send("rkey d 1e")
        self.pc()
        self.assertEqual(self.pad.held, {"shift"}, "つなぎ直し＝前の接続の自分の分を離す")

    def test_rawkeys_off_keeps_mouse(self):
        p = self.pc()
        p.send("rkey d 1e")
        self.pad.drag(5, 5, "L", "pc1")
        p.send("rawkeys 0")
        self.assertEqual(self.pad.held, {"l"})

    def test_rheld(self):
        p = self.pc()
        p.send("rkey d 1d")
        p.send("rkey d 1e")
        self.pad.last_move -= pr.HOLD - 0.5
        self.inj.ev.clear()
        p.send("rheld 1d,30")
        self.assertEqual(scans(self.inj), [("1e", False)])
        self.assertEqual(self.srv.pressers, {"pc1": {"k:1d"}})
        self.assertLess(time.monotonic() - self.pad.last_move, 5)
        p.send("rheld -")
        self.assertEqual((self.pad.held, self.srv.pressers), (set(), {}))

    def test_timeout_and_others_release_tell_the_pc(self):
        p = self.pc()
        p.send("rkey d 1e")
        self.pad.last_move -= pr.HOLD + 1
        self.assertTrue(wait(lambda: p.send("ping") and p.lines("released")))
        self.assertEqual(self.pad.held, set())
        p.send("rkey d 1e")
        phone = self.phone()
        phone.send("release")
        self.assertTrue(wait(lambda: p.send("ping") and len(p.lines("released")) == 2))
        self.assertEqual(self.pad.held, set())

    def test_other_devices_keys_survive(self):
        p, phone = self.pc(), self.phone()
        p.send("rkey d 1e")
        self.gone(phone)
        time.sleep(0.3)
        self.assertEqual(self.pad.held, {"k:1e"})
        self.assertEqual(p.lines("released"), [])

    def test_busy_while_choosing(self):
        p = self.pc()
        p.send("rkey d 2a")
        self.inj.ev.clear()
        self.assertTrue(self.srv.pick_lock.acquire(blocking=False))
        try:
            p.send("rkey d 1e")
            a = p.c.seq
            p.send("rkey r 2a")
            p.send("rkey u 2a")
            self.assertEqual(p.lines("pno"), ["pno %d busy" % a])
            self.assertEqual(scans(self.inj), [("2a", False)], "離すのは止めない")
            self.assertEqual(self.srv.pressed_while_choosing, {"pc1"})
        finally:
            self.srv.pick_lock.release()

    def test_text_and_paste_drop_own_raw_modifiers_first(self):
        for cmd in ("text", "paste"):
            p = self.pc()
            p.send("rkey d 1d")
            p.send("rkey d 2a")
            self.inj.ev.clear()
            p.send("%s %s" % (cmd, base.b64("ab")))
            self.assertEqual(self.inj.ev[:2], [("scan", "1d", False), ("scan", "2a", False)], cmd)
            self.assertNotIn("char", [e[0] for e in self.inj.ev], "Ctrl＋字にしない")
            self.assertEqual((self.pad.held, self.srv.pressers), (set(), {}))
            self.inj.ev.clear()
            p.send("rkey u 1d")
            self.assertEqual(self.inj.ev, [], "離した後の u は何もしない")
            self.gone(p)

    def test_ime_lines(self):
        with mock.patch.object(pr, "IME_WATCH_S", 0.05):
            p = self.pc()

            def told(want):
                return wait(lambda: p.send("ping") and p.lines("ime") == want)
            self.assertTrue(told(["ime off"]), p.lines("ime"))
            time.sleep(0.2)
            p.send("ping")
            p.send("ping")
            self.assertEqual(p.lines("ime"), ["ime off"], "変わらなければ送らない")
            self.inj.ime = "on"
            self.assertTrue(told(["ime off", "ime on"]), p.lines("ime"))
            self.pad.ime_cut = True   # 字を打つために切っている間
            self.inj.ime = "off"
            time.sleep(0.3)
            p.send("ping")
            p.send("ping")   # 知らせは ok の後に来る＝もう 1 回読む
            self.assertEqual(p.lines("ime"), ["ime off", "ime on"], "打つ間だけ切った物は知らせない")
            self.pad.ime_cut = False
            self.inj.ime = "-"
            self.assertTrue(told(["ime off", "ime on", "ime -"]), p.lines("ime"))

    def test_ime_is_looked_at_soon_after_the_toggle_key(self):
        with mock.patch.object(pr, "IME_WATCH_S", 30):
            p = self.pc()
            self.assertTrue(wait(lambda: p.send("ping") and p.lines("ime") == ["ime off"]))
            self.inj.ime = "on"
            p.send("rkey d 29")
            self.assertTrue(wait(lambda: p.send("ping") and p.lines("ime") == ["ime off", "ime on"]), p.lines("ime"))
            p.send("rawkeys 0")
            self.assertTrue(wait(lambda: not watchers()))

    def two_pcs(self):
        self.keys["pc2"] = pc_entry(bytes(range(4, 36)))
        a = self.pc()
        b = Peer(self.srv.port, key=bytes(range(4, 36)), dev="pc2")
        self.peers.append(b)
        for cmd in ("ping", "pckeys 1", "rawkeys 1"):
            b.send(cmd)
        a.send("rkey d 1e")
        b.send("rkey d 1e")
        self.assertEqual(self.srv.pressers, {"pc1": {"k:1e"}, "pc2": {"k:1e"}})
        return a, b

    def test_two_pcs_holding_the_same_key(self):
        a, b = self.two_pcs()
        self.inj.ev.clear()
        a.send("rkey u 1e")
        self.assertEqual((self.srv.pressers, self.pad.held, self.inj.ev), ({"pc2": {"k:1e"}}, {"k:1e"}, []))
        b.send("rkey u 1e")
        self.assertEqual((self.srv.pressers, self.pad.held), ({}, set()))
        self.assertEqual(scans(self.inj), [("1e", False)])
        for p in (a, b):
            p.send("ping")
            self.assertEqual(p.lines("released"), [], "自分で離した端末には知らせない")

    def test_one_pc_leaving_keeps_the_other_pcs_key(self):
        a, b = self.two_pcs()
        self.inj.ev.clear()
        self.gone(a)
        time.sleep(0.4)
        b.send("ping")
        b.send("ping")
        self.assertEqual((self.pad.held, self.inj.ev, b.lines("released")), ({"k:1e"}, [], []))
        self.assertEqual(self.srv.pressers.get("pc2"), {"k:1e"})

    def test_release_by_a_phone_tells_both_pcs(self):
        a, b = self.two_pcs()
        self.phone().send("release")
        for p in (a, b):
            self.assertTrue(wait(lambda: p.send("ping") and p.lines("released")))
        self.assertEqual((self.pad.held, self.srv.pressers), (set(), {}))

    def test_pending_released_survives_a_new_press(self):
        p = self.pc()
        real = self.pad.raw

        def raw(act, sc, who):
            word = real(act, sc, who)
            self.srv.release_due.add("pc1")   # この間に別のスレッドが「離した」を積んだ
            return word
        with mock.patch.object(self.pad, "raw", raw):
            p.send("rkey d 2a")
        p.send("ping")
        self.assertEqual(p.lines("released"), ["released"], "次の d が消さない")
        self.assertEqual((self.pad.held, self.srv.pressers), (set(), {}), "知らせる時に残りも離してそろえる")

    def replaced_while(self, p, name, run):
        """サーバーが name（pad の口）を打っている間に、同じ端末の新しい接続に入れ替わった形にする。"""
        real = getattr(self.pad, name)

        def swapped(*a, **k):
            got = real(*a, **k)
            if a[0] not in ("up", "u") and a[:2] != ("mod", ("shift", False)):
                self.srv.active["pc1"] = object()
            return got
        self.addCleanup(self.srv.active.clear)
        with mock.patch.object(self.pad, name, swapped):
            run()

    def test_press_that_overlaps_a_reconnect_does_not_stay(self):
        for cmd, name in (("rkey d 1e", "raw"), ("mod shift 1", "do"), ("down l", "do"), ("tap %d 1 1 L", "drag")):
            p = self.pc()
            if "%d" in cmd:
                def got():
                    p.send("view 0 full 60 1280")
                    time.sleep(0.02)
                    return p.lines("frame")
                self.assertTrue(wait(got))
                cmd = cmd % int(p.lines("frame")[-1].split(" ")[1])
            if name == "drag":
                real = self.pad.drag

                def drag(*a):
                    got = real(*a)
                    self.srv.active["pc1"] = object()
                    return got
                self.addCleanup(self.srv.active.clear)
                with mock.patch.object(self.pad, "drag", drag):
                    p.send(cmd)
            else:
                self.replaced_while(p, name, lambda: p.send(cmd))
            self.assertTrue(wait(lambda: not self.pad.held, 1.5), (cmd, self.pad.held))
            self.assertNotIn("pc1", self.srv.pressers, cmd)
            self.gone(p)
            self.srv.active.clear()

    def test_old_devices_get_nothing_new(self):
        with mock.patch.object(pr, "IME_WATCH_S", 0.05):
            phone, pc = self.phone(), self.pc(raw=False)
            phone.send("key enter")
            pc.send("pkey - enter")
            time.sleep(0.4)
            for p in (phone, pc):
                p.send("ping")
                self.assertEqual(p.lines("ime", "pno"), [])
            self.assertEqual(watchers(), [])


class StillTest(unittest.TestCase):
    """直接入力の打つ合間（1 秒の内）に、大きい仕上げを撮らない。"""

    def stills_within(self, raw):
        sc = fix.Screen(self, roi.Grab(), "wifi")
        sc.run(0.1)
        sc.f.note_input(1, raw=raw)
        sc.run(0.8)
        early = [x for x in sc.sent if x[1]]
        sc.run(2.0)
        return early, [x for x in sc.sent if x[1]]

    def test_still_waits_after_raw_key(self):
        early, later = self.stills_within(True)
        self.assertEqual(early, [])
        self.assertTrue(later, "止まれば仕上げは来る")
        early, _ = self.stills_within(False)
        self.assertTrue(early, "直接入力でない入力は今まで通り 0.3 秒")


if __name__ == "__main__":
    unittest.main()
