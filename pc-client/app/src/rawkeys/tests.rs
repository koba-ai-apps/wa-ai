//! 直接入力の試験。本物のキーもフックも使わない: 偽の事象を `hook_key` に入れ、偽の送り先に出た行を見る。

use super::*;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

const HWND: isize = 100;

#[derive(Clone, Default)]
pub(super) struct Link {
    pub(super) lines: Arc<Mutex<Vec<String>>>,
    pub(super) down: Arc<AtomicBool>,
    pending: Arc<AtomicUsize>,
}

impl KeySink for Link {
    fn send(&self, line: &str) -> bool {
        if self.down.load(Ordering::SeqCst) {
            return false;
        }
        self.lines.lock().unwrap().push(line.to_owned());
        true
    }

    fn is_up(&self) -> bool {
        !self.down.load(Ordering::SeqCst)
    }

    fn pending(&self) -> usize {
        self.pending.load(Ordering::SeqCst)
    }
}

#[derive(Clone, Default)]
pub(super) struct Os {
    calls: Arc<Mutex<Vec<String>>>,
    /// 手元で押している物（仮想キー）。
    pub(super) held: Arc<Mutex<Vec<u32>>>,
    tick: Arc<AtomicUsize>,
    /// 一番手前のウィンドウ（0＝分からない）。
    pub(super) front: Arc<AtomicUsize>,
    /// キーボードの Raw Input の登録が外れない。
    stuck: Arc<AtomicBool>,
    /// くり返しの間隔（0＝33）。
    every: Arc<AtomicUsize>,
    /// OS の一番新しい入力の時刻（None＝分からない）。
    input: Arc<Mutex<Option<u32>>>,
}

impl Platform for Os {
    fn free_keyboard(&self) -> bool {
        self.calls.lock().unwrap().push("free".into());
        !self.stuck.load(Ordering::SeqCst)
    }

    fn watch(&self, hwnd: isize) {
        self.calls.lock().unwrap().push(format!("watch {hwnd}"));
    }

    fn hook(&self, hwnd: isize) {
        self.calls.lock().unwrap().push(format!("hook {hwnd}"));
    }

    fn unhook(&self) {
        self.calls.lock().unwrap().push("unhook".into());
    }

    fn held_keys(&self) -> VkSet {
        let mut set = [0; 4];
        for vk in self.held.lock().unwrap().iter() {
            vk_set(&mut set, *vk);
        }
        set
    }

    fn repeat_ms(&self) -> u32 {
        600
    }

    fn repeat_every_ms(&self) -> u32 {
        match self.every.load(Ordering::SeqCst) {
            0 => 33,
            every => every as u32,
        }
    }

    fn last_input_ms(&self) -> Option<u32> {
        *self.input.lock().unwrap()
    }

    fn foreground_window(&self) -> Option<isize> {
        Some(HWND)
    }

    fn tick_ms(&self) -> u32 {
        self.tick.load(Ordering::SeqCst) as u32
    }

    fn front_window(&self) -> Option<isize> {
        match self.front.load(Ordering::SeqCst) {
            0 => None,
            w => Some(w as isize),
        }
    }
}

struct Rig {
    keys: Arc<RawKeys>,
    now: Arc<AtomicU64>,
    link: Link,
    os: Os,
    dec: Decider,
    fg: isize,
    wakes: Arc<AtomicUsize>,
    time: u32,
    /// フックが見て、ウィンドウの手続きがまだ受けていないマウスの事象の時刻。
    pending_mouse: Option<u32>,
}

impl Rig {
    fn idle() -> Rig {
        let (now, wakes) = (Arc::new(AtomicU64::new(10_000)), Arc::new(AtomicUsize::new(0)));
        let (os, link) = (Os::default(), Link::default());
        let (n, w) = (now.clone(), wakes.clone());
        let keys = RawKeys::manual(Box::new(os.clone()), Box::new(move || n.load(Ordering::SeqCst)), Arc::new(move || {
            w.fetch_add(1, Ordering::SeqCst);
        }));
        Rig { keys, now, link, os, dec: Decider::new(), fg: HWND, wakes, time: 1000, pending_mouse: None }
    }

    fn armed() -> Rig {
        let mut r = Rig::idle();
        r.arm(true);
        r.take();
        r
    }

    fn arm(&mut self, send_win: bool) {
        self.keys.set_area([0, 0, 800, 600]);
        self.keys.apply(Some((Want { pc: "a".into(), hwnd: HWND, send_win }, Box::new(self.link.clone()))));
    }

    fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.link.lines.lock().unwrap())
    }

    fn advance(&mut self, ms: u64) {
        self.now.fetch_add(ms, Ordering::SeqCst);
        self.time += ms as u32;
    }

    fn raw(&mut self, vk: u32, scan: u32, extended: bool, up: bool) -> Raw {
        self.time += 1;
        Raw { vk, scan, extended, up, alt_down: false, time: self.time, own: false }
    }

    /// フックの 1 回（送りのスレッドは回さない）。返り値＝手元へ渡さない。
    fn hook(&mut self, vk: u32, scan: u32, extended: bool, up: bool) -> bool {
        let raw = self.raw(vk, scan, extended, up);
        self.keys.hook_key(&mut self.dec, raw, self.fg)
    }

    fn down(&mut self, k: (u32, u32, bool)) -> bool {
        let s = self.hook(k.0, k.1, k.2, false);
        self.keys.tick();
        s
    }

    fn up(&mut self, k: (u32, u32, bool)) -> bool {
        let s = self.hook(k.0, k.1, k.2, true);
        self.keys.tick();
        s
    }

    fn tap(&mut self, k: (u32, u32, bool)) {
        self.down(k);
        self.up(k);
    }

    /// 欄の中の押し・離し: フックが見て、ウィンドウの伝言も届く（画面の回はまだ）。
    fn click(&mut self, press: bool) {
        self.time += 1;
        self.keys.hook_mouse(HWND, self.time, press.then_some(true));
        self.pending_mouse = Some(self.time);
    }

    /// ボタンの押し・ホイール（本番の順: 押し直し → 印）。
    fn press_mouse(&mut self, place: Option<bool>) {
        self.time += 1;
        self.keys.hook_press(&mut self.dec, self.fg, place);
        self.keys.hook_mouse(self.fg, self.time, place);
        self.pending_mouse = Some(self.time);
        self.keys.tick();
    }

    /// 手元の OS が押していると言う物（呑んだ押しは入らない）。
    fn os_holds(&self, vks: &[u32]) {
        *self.os.held.lock().unwrap() = vks.to_vec();
    }

    /// 画面のスレッドが固まる（送りのスレッドは回って、相手の押したままを離す）。
    fn freeze(&mut self) {
        self.advance(UI_STALE_MS + 1);
        self.keys.tick();
    }

    /// 固まっている間の長押しのくり返しで手元へ移り、戻る。
    fn repeat_while_frozen(&mut self, k: (u32, u32, bool)) {
        self.freeze();
        assert!(!self.down(k), "くり返しは手元へ");
        self.keys.beat();
        self.os_holds(&[k.0]);
    }

    /// 画面の回の始め（届いているマウスの伝言はウィンドウの手続きが先に受けている）。
    fn frame(&mut self) {
        if let Some(t) = self.pending_mouse.take() {
            self.keys.window_mouse(t, None);
        }
        self.keys.frame_start();
    }
}

const LCTRL: (u32, u32, bool) = (0xA2, 0x1D, false);
const RCTRL: (u32, u32, bool) = (0xA3, 0x1D, true);
const LSHIFT: (u32, u32, bool) = (0xA0, 0x2A, false);
const LALT: (u32, u32, bool) = (0xA4, 0x38, false);
const RALT: (u32, u32, bool) = (0xA5, 0x38, true);
const LWIN: (u32, u32, bool) = (0x5B, 0x5B, true);
const A: (u32, u32, bool) = (0x41, 0x1E, false);
const E: (u32, u32, bool) = (0x45, 0x12, false);
const Q: (u32, u32, bool) = (0x51, 0x10, false);
const V: (u32, u32, bool) = (0x56, 0x2F, false);
const TAB: (u32, u32, bool) = (0x09, 0x0F, false);
const F4: (u32, u32, bool) = (0x73, 0x3E, false);
const DEL: (u32, u32, bool) = (0x2E, 0x53, true);
const HANKAKU: (u32, u32, bool) = (0xF3, 0x29, false);

fn has_letters(lines: &[String]) -> bool {
    lines.iter().any(|l| l.ends_with(" 1e"))
}

// ------------------------------------------------------------ キーボードの全部のキー

/// （名前, 仮想キー, スキャンコード, 拡張, 送る字）。
type Key = (&'static str, u32, u32, bool, &'static str);

/// US と JIS で同じ所。
const COMMON: &[Key] = &[
    ("Esc", 0x1B, 0x01, false, "01"), ("F1", 0x70, 0x3B, false, "3b"), ("F2", 0x71, 0x3C, false, "3c"), ("F3", 0x72, 0x3D, false, "3d"), ("F4", 0x73, 0x3E, false, "3e"), ("F5", 0x74, 0x3F, false, "3f"), ("F6", 0x75, 0x40, false, "40"),
    ("F7", 0x76, 0x41, false, "41"), ("F8", 0x77, 0x42, false, "42"), ("F9", 0x78, 0x43, false, "43"), ("F10", 0x79, 0x44, false, "44"), ("F11", 0x7A, 0x57, false, "57"), ("F12", 0x7B, 0x58, false, "58"),
    ("PrintScreen", 0x2C, 0x37, true, "e037"), ("ScrollLock", 0x91, 0x46, false, "46"), ("Pause", 0x13, 0x45, false, "e11d"),
    ("1", 0x31, 0x02, false, "02"), ("2", 0x32, 0x03, false, "03"), ("3", 0x33, 0x04, false, "04"), ("4", 0x34, 0x05, false, "05"), ("5", 0x35, 0x06, false, "06"), ("6", 0x36, 0x07, false, "07"), ("7", 0x37, 0x08, false, "08"),
    ("8", 0x38, 0x09, false, "09"), ("9", 0x39, 0x0A, false, "0a"), ("0", 0x30, 0x0B, false, "0b"), ("Backspace", 0x08, 0x0E, false, "0e"), ("Tab", 0x09, 0x0F, false, "0f"),
    ("Q", 0x51, 0x10, false, "10"), ("W", 0x57, 0x11, false, "11"), ("E", 0x45, 0x12, false, "12"), ("R", 0x52, 0x13, false, "13"), ("T", 0x54, 0x14, false, "14"), ("Y", 0x59, 0x15, false, "15"), ("U", 0x55, 0x16, false, "16"),
    ("I", 0x49, 0x17, false, "17"), ("O", 0x4F, 0x18, false, "18"), ("P", 0x50, 0x19, false, "19"), ("Enter", 0x0D, 0x1C, false, "1c"), ("A", 0x41, 0x1E, false, "1e"), ("S", 0x53, 0x1F, false, "1f"), ("D", 0x44, 0x20, false, "20"),
    ("F", 0x46, 0x21, false, "21"), ("G", 0x47, 0x22, false, "22"), ("H", 0x48, 0x23, false, "23"), ("J", 0x4A, 0x24, false, "24"), ("K", 0x4B, 0x25, false, "25"), ("L", 0x4C, 0x26, false, "26"),
    ("LShift", 0xA0, 0x2A, false, "2a"), ("Z", 0x5A, 0x2C, false, "2c"), ("X", 0x58, 0x2D, false, "2d"), ("C", 0x43, 0x2E, false, "2e"), ("V", 0x56, 0x2F, false, "2f"), ("B", 0x42, 0x30, false, "30"), ("N", 0x4E, 0x31, false, "31"),
    ("M", 0x4D, 0x32, false, "32"), (",", 0xBC, 0x33, false, "33"), (".", 0xBE, 0x34, false, "34"), ("/", 0xBF, 0x35, false, "35"), ("RShift", 0xA1, 0x36, true, "36"),
    ("LCtrl", 0xA2, 0x1D, false, "1d"), ("LWin", 0x5B, 0x5B, true, "e05b"), ("LAlt", 0xA4, 0x38, false, "38"), ("Space", 0x20, 0x39, false, "39"), ("RAlt", 0xA5, 0x38, true, "e038"), ("RWin", 0x5C, 0x5C, true, "e05c"),
    ("Apps", 0x5D, 0x5D, true, "e05d"), ("RCtrl", 0xA3, 0x1D, true, "e01d"),
    ("Insert", 0x2D, 0x52, true, "e052"), ("Home", 0x24, 0x47, true, "e047"), ("PageUp", 0x21, 0x49, true, "e049"), ("Delete", 0x2E, 0x53, true, "e053"), ("End", 0x23, 0x4F, true, "e04f"), ("PageDown", 0x22, 0x51, true, "e051"),
    ("Up", 0x26, 0x48, true, "e048"), ("Left", 0x25, 0x4B, true, "e04b"), ("Down", 0x28, 0x50, true, "e050"), ("Right", 0x27, 0x4D, true, "e04d"),
    ("NumLock", 0x90, 0x45, true, "45"), ("Num/", 0x6F, 0x35, true, "e035"), ("Num*", 0x6A, 0x37, false, "37"), ("Num-", 0x6D, 0x4A, false, "4a"), ("Num7", 0x67, 0x47, false, "47"), ("Num8", 0x68, 0x48, false, "48"),
    ("Num9", 0x69, 0x49, false, "49"), ("Num+", 0x6B, 0x4E, false, "4e"), ("Num4", 0x64, 0x4B, false, "4b"), ("Num5", 0x65, 0x4C, false, "4c"), ("Num6", 0x66, 0x4D, false, "4d"), ("Num1", 0x61, 0x4F, false, "4f"),
    ("Num2", 0x62, 0x50, false, "50"), ("Num3", 0x63, 0x51, false, "51"), ("NumEnter", 0x0D, 0x1C, true, "e01c"), ("Num0", 0x60, 0x52, false, "52"), ("Num.", 0x6E, 0x53, false, "53"),
];

const US_ONLY: &[Key] = &[
    ("`", 0xC0, 0x29, false, "29"), ("-", 0xBD, 0x0C, false, "0c"), ("=", 0xBB, 0x0D, false, "0d"), ("[", 0xDB, 0x1A, false, "1a"), ("]", 0xDD, 0x1B, false, "1b"), ("\\", 0xDC, 0x2B, false, "2b"), ("CapsLock", 0x14, 0x3A, false, "3a"),
    (";", 0xBA, 0x27, false, "27"), ("'", 0xDE, 0x28, false, "28"),
];

const JIS_ONLY: &[Key] = &[
    ("半角/全角", 0xF3, 0x29, false, "29"), ("-", 0xBD, 0x0C, false, "0c"), ("^", 0xDE, 0x0D, false, "0d"), ("¥", 0xDC, 0x7D, false, "7d"), ("@", 0xC0, 0x1A, false, "1a"), ("[", 0xDB, 0x1B, false, "1b"), ("英数", 0xF0, 0x3A, false, "3a"),
    (";", 0xBB, 0x27, false, "27"), (":", 0xBA, 0x28, false, "28"), ("]", 0xDD, 0x2B, false, "2b"), ("ろ", 0xE2, 0x73, false, "73"), ("無変換", 0x1D, 0x7B, false, "7b"), ("変換", 0x1C, 0x79, false, "79"), ("かな", 0xF2, 0x70, false, "70"),
];

#[test]
fn every_key_of_a_us_and_a_jis_keyboard_is_sent_with_its_scan_code_and_swallowed() {
    let caps = pc_core::proto::Caps("conv screen pckeys rawkeys".split(' ').map(str::to_owned).collect());
    for (kind, extra, count) in [("US", US_ONLY, 104), ("JIS", JIS_ONLY, 109)] {
        let all: Vec<Key> = COMMON.iter().chain(extra).copied().collect();
        assert_eq!(all.len(), count, "{kind} の数");
        let codes: std::collections::HashSet<&str> = all.iter().map(|k| k.4).collect();
        assert_eq!(codes.len(), count, "{kind}: 番号が重なっていない");
        for (name, vk, sc, ext, want) in all {
            let got = scan::normalize(vk, sc, ext).unwrap_or_else(|| panic!("{kind} {name}: 拾わない"));
            assert_eq!(pc_core::proto::scan_hex(got), want, "{kind} {name}");
            // 1 キーずつ、新しい回で押して離す
            let mut r = Rig::armed();
            assert!(r.down((vk, sc, ext)), "{kind} {name}: 押しは呑む");
            assert!(r.up((vk, sc, ext)), "{kind} {name}: 離しも呑む");
            let lines = r.take();
            assert_eq!(lines, [format!("rkey d {want}"), format!("rkey u {want}")], "{kind} {name}");
            assert!(lines.iter().all(|l| caps.allows(l)), "{kind} {name}: 送る所の関所を通る");
        }
    }
}

#[test]
fn media_keys_stay_on_this_pc_and_fake_keys_are_thrown_away() {
    let mut r = Rig::armed();
    for vk in [0xADu32, 0xAE, 0xAF, 0xB0, 0xB1, 0xB2, 0xB3, 0xA6, 0xAC, 0xB4, 0x5F] {
        assert!(!r.down((vk, 0x20, true)), "{vk:#x} は手元");
        assert!(!r.up((vk, 0x20, true)));
    }
    // AltGr の偽の左 Ctrl（0x21d）・偽の Shift（0x22a）の押しは呑んで送らない。離しは手元へ（押しを見ていない事があるので）
    for fake in [(0xA2u32, 0x21Du32, false), (0xA0, 0x22A, false)] {
        assert!(r.down(fake));
        assert!(!r.up(fake));
    }
    assert!(!r.down((0xFF, 0x00, false)));
    assert!(r.take().is_empty());
}

#[test]
fn a_key_up_that_was_never_pressed_here_goes_to_this_pc() {
    let mut r = Rig::armed();
    assert!(!r.up(A), "始める前から押していた物");
    assert!(r.take().is_empty());
}

#[test]
fn unicode_keys_from_tools_become_text_in_order() {
    let mut r = Rig::armed();
    r.tap(A);
    for unit in "あ😀".encode_utf16() {
        assert!(r.down((0xE7, u32::from(unit), false)));
        assert!(!r.up((0xE7, u32::from(unit), false)), "離しは手元へ（何も起きない）");
    }
    r.tap(E);
    let t = |s: &str| pc_core::proto::cmd_text(s);
    assert_eq!(r.take(), ["rkey d 1e".to_owned(), "rkey u 1e".to_owned(), t("あ"), t("😀"), "rkey d 12".to_owned(), "rkey u 12".to_owned()]);
}

/// 字（`text`・`paste`）を送るとサーバーは持っている修飾を離す: 覚えも合わせ、押したままの次のキーの前に押し直す。
#[test]
fn after_text_the_modifiers_the_other_pc_let_go_are_forgotten_and_pressed_again_before_the_next_key() {
    let mut r = Rig::armed();
    r.down(LSHIFT);
    r.down(A);
    r.take();
    r.keys.text_sent();
    for _ in 0..3 {
        r.advance(1000);
        r.keys.beat();
        r.keys.tick();
    }
    assert_eq!(r.take(), ["rheld 1e", "rheld 1e", "rheld 1e"], "離された Shift は言わない");
    r.tap(E);
    assert_eq!(r.take(), ["rkey d 2a", "rkey d 12", "rkey u 12"]);
    r.keys.text_sent();
    r.up(LSHIFT);
    r.up(A);
    assert_eq!(r.take(), ["rkey u 1e"], "打たずに離した修飾は何も言わない");
    // Unicode の字の道も同じ
    r.down(LCTRL);
    r.down((0xE7, 0x3042, false));
    r.tap(E);
    assert_eq!(r.take(), ["rkey d 1d".to_owned(), pc_core::proto::cmd_text("あ"), "rkey d 1d".to_owned(), "rkey d 12".to_owned(), "rkey u 12".to_owned()]);
}

/// やめた後は、遅れて何も出ない（サーバーは `rawkeys 0` の後の `rkey`・`rheld` で接続を切る）。
#[test]
fn nothing_is_sent_late_after_control_was_given_up() {
    let mut r = Rig::armed();
    r.down(LSHIFT);
    r.hook(A.0, A.1, A.2, false); // まだ送りのスレッドが取っていない
    r.click(true);
    r.hook(E.0, E.1, E.2, false); // マウスの後ろで待っている
    r.take();
    r.keys.apply(None);
    let lines = r.take();
    assert_eq!(lines.last().map(String::as_str), Some("rheld -"), "{lines:?}");
    r.keys.frame_start();
    r.keys.flush_before_mouse();
    r.keys.mouse_done();
    r.keys.window_mouse(r.time, Some(true));
    let mut dec = Decider::new();
    let raw = r.raw(A.0, A.1, A.2, true);
    r.keys.fallback_key(&mut dec, raw);
    r.keys.text_sent();
    for _ in 0..5 {
        r.advance(1500);
        r.tap(A);
        r.tap(LSHIFT);
    }
    assert!(r.take().is_empty());
}

// ------------------------------------------------------------ 抜けるキー

fn orders(keys: [(u32, u32, bool); 3]) -> Vec<[(u32, u32, bool); 3]> {
    let [a, b, c] = keys;
    vec![[a, b, c], [a, c, b], [b, a, c], [b, c, a], [c, a, b], [c, b, a]]
}

#[test]
fn ctrl_alt_q_leaves_in_every_order_that_ends_with_q_and_never_leaves_ctrl_or_alt_behind() {
    for ctrl in [LCTRL, RCTRL] {
        for alt in [LALT, RALT] {
            for order in orders([ctrl, alt, Q]) {
                let mut r = Rig::armed();
                for k in order {
                    r.down(k);
                }
                let lines = r.take();
                let exits = order[2] == Q;
                assert_eq!(!r.keys.armed(), exits, "{order:?}");
                assert_eq!(r.keys.take_exit(), exits, "{order:?}");
                if exits {
                    assert!(!lines.iter().any(|l| l.ends_with(" 10")), "Q は送らない: {lines:?}");
                    assert_eq!(lines.last().map(String::as_str), Some("rheld -"), "{lines:?}");
                    let held: Vec<String> = [ctrl, alt].iter().map(|k| pc_core::proto::scan_hex(scan::normalize(k.0, k.1, k.2).unwrap())).collect();
                    for sc in &held {
                        assert!(lines.contains(&format!("rkey d {sc}")) && lines.contains(&format!("rkey u {sc}")), "{sc} を離す: {lines:?}");
                    }
                    let at = |want: String| lines.iter().position(|l| *l == want).unwrap();
                    assert!(at(format!("rkey u {}", held[1])) < at(format!("rkey u {}", held[0])), "Ctrl を押したまま Alt を離す（メニューを開かない）: {lines:?}");
                    // この後は全部手元へ
                    assert!(!r.down(A) && !r.up(A) && !r.up(ctrl) && !r.up(alt));
                    assert!(r.take().is_empty());
                }
            }
        }
    }
}

#[test]
fn ctrl_alt_q_also_works_when_ctrl_or_alt_were_already_held_before_control_started() {
    let mut r = Rig::idle();
    r.os.held.lock().unwrap().push(0xA2); // 左 Ctrl を押したまま戻った
    r.arm(true);
    r.take();
    let raw = Raw { alt_down: true, ..r.raw(Q.0, Q.1, Q.2, false) };
    assert!(r.keys.hook_key(&mut r.dec, raw, HWND));
    r.keys.tick();
    assert!(r.keys.take_exit());
    assert_eq!(r.take(), ["rkey u 1d", "rheld -"]);
}

// ------------------------------------------------------------ 全画面の終了（Ctrl+Alt+Enter）

const ENTER: (u32, u32, bool) = (0x0D, 0x1C, false);
const PAD_ENTER: (u32, u32, bool) = (0x0D, 0x1C, true);

#[test]
fn ctrl_alt_enter_in_full_screen_is_not_sent_and_leaves_no_modifier_on_the_other_pc() {
    for (ctrl, alt, enter) in [(LCTRL, LALT, ENTER), (RCTRL, RALT, PAD_ENTER)] {
        for order in [[ctrl, alt], [alt, ctrl]] {
            let mut r = Rig::armed();
            r.keys.set_fullscreen(true);
            for k in order {
                assert!(r.down(k));
            }
            assert!(r.down(enter), "Enter は呑む");
            assert!(r.keys.take_leave_full() && r.keys.armed(), "操作は続ける");
            let lines = r.take();
            let sc = |k: (u32, u32, bool)| pc_core::proto::scan_hex(scan::normalize(k.0, k.1, k.2).unwrap());
            let at = |want: String| lines.iter().position(|l| *l == want).unwrap_or_else(|| panic!("{want}: {lines:?}"));
            assert!(at(format!("rkey u {}", sc(alt))) < at(format!("rkey u {}", sc(ctrl))), "Ctrl を押したまま Alt を離す: {lines:?}");
            assert!(!lines.iter().any(|l| l.ends_with(&format!(" {}", sc(enter)))), "Enter は送らない: {lines:?}");
            // 手元で押したままの離し・くり返しは黙って呑む（相手へは何も送らない）
            assert!(r.down(alt) && r.down(enter));
            assert!(r.up(enter) && r.up(alt) && r.up(ctrl));
            assert!(r.take().iter().all(|l| l.starts_with("rheld")));
            assert!(!r.keys.take_leave_full());
        }
    }
}

#[test]
fn ctrl_alt_enter_goes_to_the_other_pc_unless_the_window_is_full_screen() {
    let mut r = Rig::armed();
    for k in [LCTRL, LALT, ENTER] {
        r.down(k);
    }
    assert!(!r.keys.take_leave_full());
    assert_eq!(r.take().last().map(String::as_str), Some("rkey d 1c"));
    // 全画面でも Ctrl だけ・Alt だけの Enter は相手へ
    for held in [LCTRL, LALT] {
        let mut r = Rig::armed();
        r.keys.set_fullscreen(true);
        r.down(held);
        r.down(ENTER);
        assert!(!r.keys.take_leave_full());
        assert_eq!(r.take().last().map(String::as_str), Some("rkey d 1c"));
    }
}

#[test]
fn ctrl_alt_enter_works_on_the_window_path_too() {
    let mut r = Rig::armed();
    r.keys.set_fullscreen(true);
    r.keys.hook_result(false);
    r.keys.tick();
    assert!(r.keys.fallback());
    let mut window = Decider::new();
    for k in [LCTRL, LALT] {
        let raw = r.raw(k.0, k.1, k.2, false);
        r.keys.fallback_key(&mut window, raw);
    }
    r.take();
    let raw = r.raw(ENTER.0, ENTER.1, ENTER.2, false);
    assert!(r.keys.fallback_key(&mut window, raw), "egui へは渡さない");
    assert!(r.keys.take_leave_full());
    let lines = r.take();
    assert!(lines.contains(&"rkey u 38".to_owned()) && lines.contains(&"rkey u 1d".to_owned()) && !lines.iter().any(|l| l.ends_with(" 1c")), "{lines:?}");
}

// ------------------------------------------------------------ 固まった時・手前でない時

/// `stall`（何かが固まる）の後、手元のキーは生きていて、呑んで送った物は相手に残らない。
fn escapes(stall: impl Fn(&mut Rig), what: &str) {
    let mut r = Rig::armed();
    r.down(LSHIFT);
    r.take();
    stall(&mut r);
    assert!(!r.hook(A.0, A.1, A.2, false), "{what}: 押しは手元へ");
    assert!(!r.hook(A.0, A.1, A.2, true), "{what}: 離しも手元へ");
    assert!(!r.hook(LSHIFT.0, LSHIFT.1, LSHIFT.2, true), "{what}: 呑んでいた物の離しも手元へ通す");
    // 抜けるキーはこの間も効く
    for k in [LCTRL, LALT, Q] {
        assert!(!r.hook(k.0, k.1, k.2, false), "{what}");
    }
    assert!(r.keys.take_exit() && !r.keys.armed(), "{what}");
    r.keys.tick();
    let lines = r.take();
    assert!(!has_letters(&lines), "{what}: {lines:?}");
    assert_eq!(lines.first().map(String::as_str), Some("rkey u 2a"), "{what}: 相手の Shift は離す: {lines:?}");
    assert_eq!(lines.last().map(String::as_str), Some("rheld -"), "{what}");
}

#[test]
fn a_frozen_screen_thread_or_sender_thread_or_another_window_lets_keys_through() {
    escapes(
        |r| {
            r.advance(UI_STALE_MS + 1);
            r.keys.tick(); // 送りのスレッドは生きている・画面のスレッドの鼓動だけが無い
        },
        "画面の糸の鼓動が無い",
    );
    escapes(
        |r| {
            r.advance(SENDER_STALE_MS + 1);
            r.keys.beat(); // 画面のスレッドは生きている・送りのスレッドだけ止まった（`tick` を回さない）
        },
        "送りの糸が止まった",
    );
    escapes(|r| r.fg = HWND + 1, "別の窓が手前");
}

#[test]
fn a_frozen_screen_thread_makes_the_sender_release_what_the_other_pc_holds() {
    let mut r = Rig::armed();
    r.down(LCTRL);
    r.take();
    r.advance(UI_STALE_MS + 1);
    r.keys.tick();
    assert_eq!(r.take(), ["rkey u 1d", "rheld -"]);
    // 鼓動が戻れば続けて使える（押し続けている Ctrl は押し直す）
    r.keys.beat();
    r.tap(A);
    assert_eq!(r.take(), ["rkey d 1d", "rkey d 1e", "rkey u 1e"]);
}

#[test]
fn the_beat_keeps_the_hook_working() {
    let mut r = Rig::armed();
    for _ in 0..20 {
        r.advance(300);
        r.keys.beat();
        r.keys.tick();
        assert!(r.hook(A.0, A.1, A.2, false));
        r.hook(A.0, A.1, A.2, true);
    }
}

#[test]
fn losing_focus_disarming_and_a_lost_link_release_or_drop() {
    // ウィンドウが後ろへ回った（ウィンドウの手続き）: 次の送りの回で離してフックを外す
    let mut r = Rig::armed();
    r.down(LCTRL);
    r.keys.focus_lost(HWND + 1);
    assert!(r.keys.armed(), "別の窓の焦点は関係ない");
    r.keys.focus_lost(HWND);
    assert!(!r.hook(A.0, A.1, A.2, false), "すぐ素通し");
    r.take();
    r.keys.tick();
    assert_eq!(r.take(), ["rkey u 1d", "rheld -"]);
    assert_eq!(r.os.calls.lock().unwrap().last().map(String::as_str), Some("unhook"));
    // また操作すれば付け直す
    r.arm(true);
    assert_eq!(r.take(), ["rheld -"]);
    r.tap(A);
    assert_eq!(r.take(), ["rkey d 1e", "rkey u 1e"]);

    // フォーカスの知らせ無しに手前が替わった（管理者の確認・ロックの画面）: 送りの回で離す
    let mut r = Rig::armed();
    r.os.front.store(HWND as usize, Ordering::SeqCst);
    r.down(LSHIFT);
    r.take();
    r.os.front.store(HWND as usize + 1, Ordering::SeqCst);
    r.keys.tick();
    assert_eq!(r.take(), ["rkey u 2a", "rheld -"]);
    assert!(!r.keys.armed() && !r.down(A));

    // 画面の回がやめた（見る・一時停止・画面や PC の切り替え）
    let mut r = Rig::armed();
    r.down(LSHIFT);
    r.take();
    r.keys.apply(None);
    assert_eq!(r.take(), ["rkey u 2a", "rheld -"]);
    assert!(!r.keys.armed() && !r.down(A) && r.take().is_empty());
    r.keys.apply(None);
    assert!(r.take().is_empty(), "2 度は言わない");

    // 切断: 何も送れない。すぐ素通し
    let mut r = Rig::armed();
    r.down(LSHIFT);
    r.take();
    r.link.down.store(true, Ordering::SeqCst);
    r.keys.tick();
    assert!(!r.keys.armed() && !r.down(A));
    assert!(r.take().is_empty());
    assert!(r.wakes.load(Ordering::SeqCst) > 0);
}

#[test]
fn ctrl_alt_del_releases_the_other_pc_and_stays_with_windows() {
    let mut r = Rig::armed();
    r.down(LCTRL);
    r.down(LALT);
    r.take();
    assert!(!r.down(DEL), "Del は手元（Windows が取る）");
    assert_eq!(r.take(), ["rkey u 38", "rkey u 1d", "rheld -"]);
    assert!(!r.up(DEL) && !r.up(LCTRL) && !r.up(LALT));
    assert!(r.take().is_empty());
}

#[test]
fn nothing_is_looked_at_while_not_controlling() {
    let mut r = Rig::idle();
    assert!(!r.down(A) && !r.up(A));
    r.keys.hook_mouse(HWND, 1, Some(true));
    r.keys.tick();
    assert!(r.take().is_empty() && r.keys.queue.pop().is_none());
    assert!(r.os.calls.lock().unwrap().is_empty(), "フックも付けない");
}

// ------------------------------------------------------------ 修飾の後始末

#[test]
fn modifiers_still_held_when_control_starts_are_pressed_on_the_other_pc_and_their_release_reaches_this_pc() {
    let mut r = Rig::idle();
    r.os.held.lock().unwrap().extend([0xA3, 0xA1]); // 右 Ctrl と右 Shift
    r.arm(true);
    assert_eq!(r.take(), ["rkey d e01d", "rkey d 36", "rheld e01d,36"]);
    assert!(!r.up(RCTRL), "手元の Windows も離れたと知る");
    assert!(!r.up((0xA1, 0x36, true)));
    assert_eq!(r.take(), ["rkey u e01d", "rkey u 36"]);
}

#[test]
fn releasing_alt_or_win_that_was_pressed_alone_does_not_open_their_menu() {
    for (key, code) in [(LALT, "38"), (LWIN, "e05b")] {
        let mut r = Rig::armed();
        r.down(key);
        r.take();
        r.keys.apply(None);
        assert_eq!(r.take(), ["rkey d 1d".to_owned(), "rkey u 1d".to_owned(), format!("rkey u {code}"), "rheld -".to_owned()]);
    }
    let mut r = Rig::armed();
    r.down(LALT);
    r.tap(A);
    r.take();
    r.keys.apply(None);
    assert_eq!(r.take(), ["rkey u 38", "rheld -"], "ほかのキーを打った後は、そのまま離す");
    // 自分で Alt だけを打った時は、そのまま（相手のメニューは打った人の意図）
    let mut r = Rig::armed();
    r.tap(LALT);
    assert_eq!(r.take(), ["rkey d 38", "rkey u 38"]);
}

#[test]
fn what_is_held_is_said_about_every_second() {
    let mut r = Rig::armed();
    r.down(LSHIFT);
    r.take();
    for _ in 0..30 {
        r.advance(100);
        r.keys.beat();
        r.keys.tick();
    }
    assert_eq!(r.take(), ["rheld 2a", "rheld 2a", "rheld 2a"]);
    r.up(LSHIFT);
    r.take();
    r.advance(5000);
    r.keys.beat();
    r.keys.tick();
    assert!(r.take().is_empty(), "何も押していなければ言わない");
}

#[test]
fn repeats_are_thrown_away_while_the_link_is_backed_up_but_presses_and_releases_never_are() {
    let mut r = Rig::armed();
    r.down(A);
    r.down(A);
    assert_eq!(r.take(), ["rkey d 1e", "rkey r 1e"]);
    r.link.pending.store(BUSY_AT + 1, Ordering::SeqCst);
    for _ in 0..30 {
        r.down(A);
    }
    assert!(r.take().is_empty(), "詰まっている間のくり返しは捨てる");
    r.up(A);
    r.tap(E);
    assert_eq!(r.take(), ["rkey u 1e", "rkey d 12", "rkey u 12"]);
    r.link.pending.store(BUSY_AT, Ordering::SeqCst);
    r.down(A);
    r.down(A);
    assert_eq!(r.take(), ["rkey d 1e", "rkey r 1e"]);
}

// ------------------------------------------------------------ 日本語の IME のキー

#[test]
fn ime_keys_are_one_tap_even_without_a_release() {
    let mut r = Rig::armed();
    assert!(r.down(HANKAKU));
    assert_eq!(r.take(), ["rkey d 29", "rkey u 29"]);
    // 離しが来なくても、間を空けてもう一度押せば打つ
    r.advance(700);
    r.keys.beat();
    r.down(HANKAKU);
    assert_eq!(r.take(), ["rkey d 29", "rkey u 29"]);
    // 離しが来れば黙って呑み、人の速さ（60ms より空く）ならすぐもう一度打てる
    assert!(r.up(HANKAKU));
    r.advance(120);
    r.keys.beat();
    r.down(HANKAKU);
    r.up(HANKAKU);
    r.tap(A);
    r.advance(120);
    r.keys.beat();
    r.down(HANKAKU);
    assert_eq!(r.take(), ["rkey d 29", "rkey u 29", "rkey d 1e", "rkey u 1e", "rkey d 29", "rkey u 29"]);
    r.up(HANKAKU);
    r.keys.apply(None);
    assert_eq!(r.take(), ["rheld -"], "相手に残さない");
}

// ------------------------------------------------------------ 貼り付けと Windows のキー

#[test]
fn ctrl_shift_v_releases_the_modifiers_and_asks_for_the_local_text_instead_of_sending_v() {
    let mut r = Rig::armed();
    r.down(LCTRL);
    r.down(LSHIFT);
    r.take();
    assert!(r.down(V));
    assert_eq!(r.take(), ["rkey u 1d", "rkey u 2a"]);
    assert!(r.keys.take_paste());
    assert!(r.down(V), "くり返しは何もしない");
    assert!(r.up(V));
    assert!(r.take().is_empty() && !r.keys.take_paste());
    // Ctrl を押したまま別のキー: 押し直す
    r.down(A);
    assert_eq!(r.take(), ["rkey d 1d", "rkey d 2a", "rkey d 1e"]);
    r.up(A);
    r.up(LCTRL);
    r.up(LSHIFT);
    assert_eq!(r.take(), ["rkey u 1e", "rkey u 1d", "rkey u 2a"]);
    // 打たずに離すと、何も言わない
    r.down(LCTRL);
    r.down(LSHIFT);
    r.down(V);
    r.take();
    r.up(LCTRL);
    r.up(LSHIFT);
    r.up(V);
    assert!(r.take().is_empty());
    // Ctrl+V はそのまま相手の貼り付け
    r.keys.take_paste();
    r.down(LCTRL);
    r.tap(V);
    r.up(LCTRL);
    assert_eq!(r.take(), ["rkey d 1d", "rkey d 2f", "rkey u 2f", "rkey u 1d"]);
    assert!(!r.keys.take_paste());
}

#[test]
fn win_alt_tab_alt_f4_and_print_screen_go_to_the_other_pc_when_windows_keys_are_sent() {
    let mut r = Rig::armed();
    for k in [LWIN, E] {
        assert!(r.down(k));
    }
    r.up(E);
    r.up(LWIN);
    r.down(LALT);
    assert!(r.down(TAB) && r.up(TAB));
    assert!(r.down(F4) && r.up(F4));
    r.up(LALT);
    assert!(r.down((0x2C, 0x37, true)));
    assert_eq!(r.take()[..6], ["rkey d e05b", "rkey d 12", "rkey u 12", "rkey u e05b", "rkey d 38", "rkey d 0f"]);
}

#[test]
fn when_windows_keys_stay_here_win_and_alt_tab_go_to_this_pc() {
    let mut r = Rig::idle();
    r.arm(false);
    r.take();
    // Win と Win の組は手元
    assert!(!r.down(LWIN) && !r.down(E) && !r.up(E) && !r.up(LWIN));
    assert!(r.take().is_empty());
    // Alt は両方へ。Alt+Tab は手元へ通し、相手の Alt は離す（Alt だけの押し離しにしない）
    assert!(!r.down(LALT));
    assert_eq!(r.take(), ["rkey d 38"]);
    assert!(!r.down(TAB));
    assert_eq!(r.take(), ["rkey d 1d", "rkey u 1d", "rkey u 38"]);
    assert!(!r.up(TAB) && !r.up(LALT));
    assert!(r.take().is_empty());
    // Alt＋ほかのキー（Alt+F4 も）は相手へ
    r.down(LALT);
    assert!(r.down(F4));
    r.up(F4);
    r.up(LALT);
    assert_eq!(r.take(), ["rkey d 38", "rkey d 3e", "rkey u 3e", "rkey u 38"]);
}

#[test]
fn the_three_settings_for_windows_keys() {
    assert!(WinKeys::Always.send(false) && WinKeys::Always.send(true));
    assert!(!WinKeys::Fullscreen.send(false) && WinKeys::Fullscreen.send(true));
    assert!(!WinKeys::Never.send(false) && !WinKeys::Never.send(true));
    for w in WinKeys::ALL {
        assert_eq!(WinKeys::from_key(w.key()), w);
    }
    assert_eq!(WinKeys::from_key("?"), WinKeys::Always);
}

// ------------------------------------------------------------ マウスとの順

#[test]
fn keys_after_a_click_wait_for_the_screen_frame_to_send_the_click() {
    let mut r = Rig::armed();
    // Ctrl を押して → クリック → Ctrl を離す、が画面の 1 回より先に全部起きる
    r.down(LCTRL);
    r.click(true); // 押し
    r.click(false); // 離し
    r.up(LCTRL);
    r.tap(A);
    assert_eq!(r.take(), ["rkey d 1d"], "クリックより後のキーは待つ");
    // 画面の回: 始め → マウスより前のキーを流す → マウスの行 → 済み
    r.frame();
    r.keys.flush_before_mouse();
    r.link.send("tap 1 10 10 L");
    r.link.send("up l");
    r.keys.mouse_done();
    assert_eq!(r.take(), ["tap 1 10 10 L", "up l", "rkey u 1d", "rkey d 1e", "rkey u 1e"]);
}

#[test]
fn a_click_after_the_frame_started_stays_a_barrier_and_a_click_nobody_takes_is_dropped_after_a_while() {
    let mut r = Rig::armed();
    r.keys.frame_start();
    r.click(true); // この回の始めの後に押した
    r.tap(A);
    r.keys.flush_before_mouse();
    r.keys.mouse_done();
    assert!(r.take().is_empty(), "この回のマウスではない");
    // 次の回で済む
    r.frame();
    r.keys.mouse_done();
    assert_eq!(r.take(), ["rkey d 1e", "rkey u 1e"]);
    // 画面の回が来ないまま: 上限の後は流す
    r.click(true);
    r.tap(E);
    assert!(r.take().is_empty());
    r.advance(HOLD_MS + 1);
    r.keys.beat();
    r.keys.tick();
    assert_eq!(r.take(), ["rkey d 12", "rkey u 12"]);
    // 別のウィンドウが手前の時のマウスは数えない
    r.keys.hook_mouse(HWND + 1, r.time, None);
    r.tap(A);
    assert_eq!(r.take(), ["rkey d 1e", "rkey u 1e"]);
}

// ------------------------------------------------------------ 落ちた道

fn fallback_rig() -> (Rig, Decider) {
    let r = Rig::armed();
    r.keys.hook_result(false);
    r.keys.tick();
    assert!(r.keys.fallback());
    r.take();
    (r, Decider::new())
}

fn window(r: &mut Rig, dec: &mut Decider, k: (u32, u32, bool), up: bool) -> bool {
    let raw = r.raw(k.0, k.1, k.2, up);
    r.keys.fallback_key(dec, raw)
}

#[test]
fn without_the_hook_the_window_keys_are_sent_the_same_way_except_alt_f4_and_windows_keys() {
    let (mut r, mut dec) = fallback_rig();
    assert!(window(&mut r, &mut dec, A, false) && window(&mut r, &mut dec, A, true));
    assert_eq!(r.take(), ["rkey d 1e", "rkey u 1e"]);
    // Win は手元のまま
    assert!(!window(&mut r, &mut dec, LWIN, false));
    assert!(!window(&mut r, &mut dec, LWIN, true));
    assert!(r.take().is_empty());
    // Alt+F4 は送らず、手元のウィンドウも閉じない（呑む）
    assert!(!window(&mut r, &mut dec, LALT, false), "Alt は手元へも通す");
    assert!(window(&mut r, &mut dec, F4, false) && window(&mut r, &mut dec, F4, true));
    assert!(r.keys.take_alt_f4());
    assert_eq!(r.take(), ["rkey d 38"]);
    window(&mut r, &mut dec, LALT, true);
    r.take();
    // 抜けるキー
    for k in [LCTRL, LALT, Q] {
        window(&mut r, &mut dec, k, false);
    }
    r.keys.tick();
    assert!(r.keys.take_exit() && !r.keys.armed() && !r.keys.fallback());
    assert_eq!(r.take().last().map(String::as_str), Some("rheld -"));
}

#[test]
fn a_hook_that_was_removed_is_noticed_from_the_keys_reaching_the_window() {
    let mut r = Rig::armed();
    r.keys.hook_result(true);
    // フックが見たキー: ウィンドウに同じ時刻で届いても、落ちた道にしない
    r.hook(A.0, A.1, A.2, false);
    r.keys.window_key(r.time);
    assert!(!r.keys.fallback());
    // 始める前に押されて列に残っていた古いキー
    r.keys.window_key(0);
    assert!(!r.keys.fallback());
    // フックが見ていない後のキー: 外された
    r.keys.window_key(r.time + 500);
    assert!(r.keys.fallback());
    assert!(r.os.calls.lock().unwrap().iter().any(|c| c == "unhook"));
    // 低水準の側は何もしない（二重に送らない）
    assert!(!r.hook(E.0, E.1, E.2, false));
}

// ------------------------------------------------------------ 押されたまま残さない

/// 重要 1: 画面のスレッドが固まって戻る。固まっている間のくり返しで手元へ通った押しは、離しも手元へ通る。
#[test]
fn a_modifier_that_repeated_while_the_screen_was_frozen_is_released_on_this_pc_too() {
    for key in [LSHIFT, LCTRL, A] {
        let mut r = Rig::armed();
        assert!(r.down(key));
        r.advance(UI_STALE_MS + 1);
        r.keys.tick();
        assert!(!r.down(key), "固まっている間のくり返しは手元へ");
        r.keys.beat();
        assert!(!r.up(key), "手元へ通した押しの離しは手元へ通る: {key:?}");
        r.take();
        r.keys.apply(None);
        let lines = r.take();
        assert!(!lines.iter().any(|l| l.starts_with("rkey d")), "{lines:?}");
    }
}

/// 重要 3: フックが外されて落ちた道へ移る時、相手に修飾を残さない。
#[test]
fn moving_to_the_fallback_releases_everything_on_the_other_pc() {
    // フックが外された（ウィンドウに届いた）
    let mut r = Rig::armed();
    r.keys.hook_result(true);
    r.down(LSHIFT);
    r.down(LCTRL);
    r.take();
    r.keys.window_key(r.time + 500);
    r.keys.tick();
    assert!(r.keys.fallback());
    let lines = r.take();
    assert!(lines.contains(&"rkey u 2a".to_owned()) && lines.contains(&"rkey u 1d".to_owned()), "移る瞬間に全部離す: {lines:?}");
    r.advance(5000);
    r.keys.beat();
    r.keys.tick();
    assert!(r.take().is_empty(), "rheld で押したままにしない");
    // フックが付かない: 合わせた修飾も離す。ウィンドウの側は古い覚えを使わない
    let mut r = Rig::idle();
    r.os.held.lock().unwrap().push(0xA2);
    r.arm(true);
    assert_eq!(r.take(), ["rkey d 1d", "rheld 1d"]);
    r.keys.hook_result(false);
    r.keys.tick();
    assert_eq!(r.take(), ["rkey u 1d", "rheld -"]);
    let mut dec = Decider::new();
    assert!(!window(&mut r, &mut dec, LCTRL, true), "合わせた覚えは無い");
    assert!(r.take().is_empty());
}

/// 重要 4: やめる時は、済んでいないマウスの印より後ろを送らない（押した先の欄に打った字が相手へ行かない）。
#[test]
fn stopping_drops_the_keys_typed_after_a_click_that_the_screen_has_not_handled() {
    let mut r = Rig::armed();
    r.tap(E);
    r.take();
    r.click(true);
    r.hook(A.0, A.1, A.2, false);
    r.hook(A.0, A.1, A.2, true);
    r.keys.apply(None);
    let lines = r.take();
    assert!(!has_letters(&lines), "{lines:?}");
    // 送りのスレッドが止める時も同じ（手前のウィンドウが替わった）
    let mut r = Rig::armed();
    r.os.front.store(HWND as usize, Ordering::SeqCst);
    r.click(true);
    r.hook(A.0, A.1, A.2, false);
    r.os.front.store(HWND as usize + 1, Ordering::SeqCst);
    r.keys.tick();
    let lines = r.take();
    assert!(!has_letters(&lines), "{lines:?}");
}

/// 重要 2: 始める前から手元で押していた Alt・ふつうのキー・Win は、手元の物のまま（相手へ打たない・離しは手元へ）。
#[test]
fn keys_already_held_when_control_starts_stay_on_this_pc() {
    const E_VK: u32 = 0x45;
    let mut r = Rig::idle();
    r.os.held.lock().unwrap().extend([0xA4, E_VK, 0x5B, 0x01, 0x12, 0xF3]); // 左 Alt・E・左 Win（と、数えないマウス・Alt の総称・IME）
    r.arm(true);
    assert_eq!(r.take(), ["rheld -"], "相手へは何も押さない");
    for k in [LALT, E, LWIN] {
        assert!(!r.down(k), "くり返しは手元へ: {k:?}");
        assert!(!r.up(k), "離しは手元へ: {k:?}");
    }
    assert!(r.take().is_empty());
    // 離した後は、ふつうに相手へ
    r.tap(E);
    assert_eq!(r.take(), ["rkey d 12", "rkey u 12"]);
    // 始める前から押していた Alt でも、抜けるキーは効く
    let mut r = Rig::idle();
    r.os.held.lock().unwrap().push(0xA4);
    r.arm(true);
    r.take();
    r.down(LCTRL);
    r.down(Q);
    assert!(r.keys.take_exit());
}

/// 軽微 c: 始めた後、フックが付くまでに離した修飾は、付いた時に相手でも離す。押し始めた物は合わせる。
#[test]
fn modifiers_let_go_before_the_hook_is_in_are_released_when_it_is() {
    let mut r = Rig::idle();
    r.os.held.lock().unwrap().extend([0xA2, 0xA0]);
    r.arm(true);
    assert_eq!(r.take(), ["rkey d 1d", "rkey d 2a", "rheld 1d,2a"]);
    *r.os.held.lock().unwrap() = vec![0xA0, 0xA3]; // Ctrl を離し、右 Ctrl を押した
    r.keys.hook_result(true);
    r.keys.tick();
    assert_eq!(r.take(), ["rkey u 1d", "rkey d e01d"]);
    assert!(!r.up((0xA1, 0x36, true)), "右 Shift は押していない: 手元へ");
    assert!(!r.up(LSHIFT) && !r.up(RCTRL));
    assert_eq!(r.take(), ["rkey u 2a", "rkey u e01d"]);
}

/// 重要 4: 欄の外（会話の入力欄など）を押した後に打った字は、相手へ行かず手元へ届く。合言葉の頭が漏れない。
#[test]
fn a_click_outside_the_panel_sends_what_is_typed_next_to_this_pc_not_the_other_one() {
    const S: (u32, u32, bool) = (0x53, 0x1F, false);
    const E_: (u32, u32, bool) = E;
    const C: (u32, u32, bool) = (0x43, 0x2E, false);
    const R: (u32, u32, bool) = (0x52, 0x13, false);
    let mut r = Rig::armed();
    r.tap(A);
    r.take();
    r.time += 1;
    r.keys.hook_mouse(HWND, r.time, Some(false)); // 欄の外を押した（画面の回はまだ何もしていない）
    for k in [S, E_, C, R] {
        assert!(!r.down(k), "手元へ届く: {k:?}");
        assert!(!r.up(k));
    }
    assert!(r.take().is_empty(), "相手へは 1 つも行かない");
    // 画面の回が「操作をやめる」と決める: やめても、打った字は出ない
    r.keys.apply(None);
    assert_eq!(r.take(), ["rheld -"]);
    // 画面の回が「操作を続ける」と決めた時（道具の行など）は、戻る
    let mut r = Rig::armed();
    r.time += 1;
    r.keys.hook_mouse(HWND, r.time, Some(false));
    assert!(!r.down(A) && !r.up(A));
    r.keys.window_mouse(r.time, None);
    r.keys.frame_start();
    r.keys.mouse_done();
    r.tap(A);
    assert_eq!(r.take(), ["rkey d 1e", "rkey u 1e"]);
    // 画面の回がまだ受け取っていない押しでは戻らない
    let mut r = Rig::armed();
    r.keys.frame_start();
    r.time += 10;
    r.keys.hook_mouse(HWND, r.time, Some(false));
    r.keys.mouse_done();
    assert!(!r.down(A) && !r.up(A) && r.take().is_empty());
    // 欄の中をもう一度押せば、すぐ戻る。ほかのアプリ（画面のキーボードなど）の押しでは変わらない
    r.keys.hook_mouse(HWND, r.time + 1, None);
    assert!(!r.down(E) && !r.up(E));
    r.keys.hook_mouse(HWND, r.time + 2, Some(true));
    r.keys.window_mouse(r.time + 2, None);
    r.keys.frame_start();
    r.keys.mouse_done();
    r.tap(A);
    assert_eq!(r.take(), ["rkey d 1e", "rkey u 1e"]);
    // 欄の外を押した後も、抜けるキーは効く
    r.keys.hook_mouse(HWND, r.time + 100, Some(false));
    for k in [LCTRL, LALT, Q] {
        assert!(!r.down(k));
    }
    assert!(r.keys.take_exit());
}

/// 重要 4（落ちた道）: ウィンドウの手続きで欄の外の押しを見ても同じ。
#[test]
fn a_click_outside_the_panel_also_stops_the_fallback_from_sending() {
    let (mut r, mut dec) = fallback_rig();
    r.time += 1;
    r.keys.window_mouse(r.time, Some(false));
    assert!(!window(&mut r, &mut dec, A, false) && !window(&mut r, &mut dec, A, true));
    assert!(r.take().is_empty());
}

/// 重要 5: サーバーが入れたキー（印）は相手へ送らない。2 台が互いを操作しても回らない。
#[test]
fn keys_the_server_typed_are_never_sent_back() {
    let mut r = Rig::armed();
    for up in [false, true] {
        let raw = Raw { own: true, ..r.raw(A.0, A.1, A.2, up) };
        assert!(!r.keys.hook_key(&mut r.dec, raw, HWND), "手元へ通す");
        r.keys.tick();
    }
    assert!(r.take().is_empty());
    let (mut r, mut dec) = fallback_rig();
    let raw = Raw { own: true, ..r.raw(A.0, A.1, A.2, false) };
    assert!(!r.keys.fallback_key(&mut dec, raw));
    assert!(r.take().is_empty());
}

/// 軽微 b: 素通しで手元へ通った AltGr の偽の左 Ctrl の押しは、離しも通る。
#[test]
fn a_fake_ctrl_that_passed_to_this_pc_is_released_on_this_pc() {
    const FAKE: (u32, u32, bool) = (0xA2, 0x21D, false);
    let mut r = Rig::armed();
    r.advance(SENDER_STALE_MS + 1);
    r.keys.beat();
    assert!(!r.hook(FAKE.0, FAKE.1, FAKE.2, false));
    r.keys.tick();
    r.keys.beat();
    assert!(!r.up(FAKE), "離しも手元へ");
    // AltGr を押したまま始めて合わせた左 Ctrl は、偽の離しで相手でも離れる
    let mut r = Rig::idle();
    r.os.held.lock().unwrap().push(0xA2);
    r.arm(true);
    r.take();
    assert!(!r.up(FAKE));
    assert_eq!(r.take(), ["rkey u 1d"]);
}

/// 軽微 e: 英数（F0）・Alt+かなのローマ字の切り替え（F5・F6）も 1 回打ち（長押しは 2 回まで）。
#[test]
fn the_other_japanese_input_keys_are_one_tap_too() {
    for vk in [0xF0u32, 0xF5, 0xF6] {
        let mut r = Rig::armed();
        r.down((vk, 0x70, false));
        assert_eq!(r.take(), ["rkey d 70", "rkey u 70"], "{vk:#x}");
        r.advance(498);
        for _ in 0..20 {
            r.keys.beat();
            r.down((vk, 0x70, false));
            r.advance(32);
        }
        assert!(r.take().len() <= 2, "{vk:#x}");
    }
}

/// 軽微 f: Win を押しながらの L は相手へ送らない（サーバーは打てない）。Win を離す前に Ctrl をはさみ、相手のスタートを開かない。
#[test]
fn win_l_is_not_sent_and_letting_go_of_win_does_not_open_the_start_menu() {
    const L: (u32, u32, bool) = (0x4C, 0x26, false);
    let mut r = Rig::armed();
    r.down(LWIN);
    assert!(r.down(L) && r.down(L) && r.up(L));
    r.up(LWIN);
    assert_eq!(r.take(), ["rkey d e05b", "rkey d 1d", "rkey u 1d", "rkey u e05b"]);
    // Ctrl を押していればはさまない
    let mut r = Rig::armed();
    r.down(LCTRL);
    r.down(LWIN);
    r.tap(L);
    r.up(LWIN);
    assert_eq!(r.take(), ["rkey d 1d", "rkey d e05b", "rkey u e05b"]);
    r.up(LCTRL);
    // Win を押していなければ L はふつうのキー
    r.take();
    r.tap(L);
    assert_eq!(r.take(), ["rkey d 26", "rkey u 26"]);
}

/// 軽微 g: フックが見ても画面の回がまだ受け取っていない押しは、その回では済みにしない（数え過ぎない）。
#[test]
fn a_click_the_screen_has_not_received_yet_is_still_a_barrier_after_the_frame() {
    let mut r = Rig::armed();
    r.time += 5;
    r.keys.hook_mouse(HWND, r.time, Some(true));
    r.tap(A);
    r.keys.frame_start(); // ウィンドウの伝言はまだ届いていない
    r.keys.mouse_done();
    assert!(r.take().is_empty());
    r.keys.window_mouse(r.time, None);
    r.keys.frame_start();
    r.keys.mouse_done();
    assert_eq!(r.take(), ["rkey d 1e", "rkey u 1e"]);
}

/// 軽微 h: 落ちた道の PrintScreen は離しだけが来る: 1 回打ち。
#[test]
fn print_screen_in_the_window_way_is_one_tap() {
    const PRTSC: (u32, u32, bool) = (0x2C, 0x37, true);
    let (mut r, mut dec) = fallback_rig();
    assert!(window(&mut r, &mut dec, PRTSC, true));
    assert_eq!(r.take(), ["rkey d e037", "rkey u e037"]);
    // 押しの来る道では、今まで通り
    let mut r = Rig::armed();
    r.tap(PRTSC);
    assert_eq!(r.take(), ["rkey d e037", "rkey u e037"]);
}

/// 軽微 i: 素通しの間の字の仮のキー（VK_PACKET）は、字の番号を別のキー（Shift の 2a など）と取り違えない。
#[test]
fn a_unicode_key_during_passthrough_does_not_touch_the_other_keys() {
    let mut r = Rig::armed();
    r.down(LSHIFT);
    r.take();
    r.advance(SENDER_STALE_MS + 1);
    r.keys.beat();
    assert!(!r.hook(0xE7, 0x2A, false, false), "'*' の字の番号は左 Shift と同じ");
    assert!(!r.hook(0xE7, 0x2A, false, true));
    r.keys.tick();
    assert!(!r.take().iter().any(|l| l == "rkey u 2a"), "相手の Shift は触らない");
}

/// 軽微 j: 応答が遅れて手元へ通した事は、画面の回に 1 回だけ伝える。別のウィンドウが手前・欄の外の押しは知らせない。
#[test]
fn going_back_to_this_pc_because_of_a_stall_is_told_to_the_screen_once() {
    let mut r = Rig::armed();
    r.fg = HWND + 1;
    r.down(A);
    r.up(A);
    r.fg = HWND;
    r.keys.hook_mouse(HWND, r.time, Some(false));
    r.down(A);
    r.up(A);
    assert!(!r.keys.take_stalled());
    let mut r = Rig::armed();
    r.advance(UI_STALE_MS + 1);
    r.keys.tick();
    let woke = r.wakes.load(Ordering::SeqCst);
    r.down(A);
    r.up(A);
    assert!(r.wakes.load(Ordering::SeqCst) > woke, "画面を起こす");
    assert!(r.keys.take_stalled() && !r.keys.take_stalled());
}

/// 軽微 l: 操作していない間は、送りのスレッドは寝たまま（定期的に起きない）。
#[test]
fn the_sender_thread_sleeps_while_nothing_is_controlled() {
    let keys = RawKeys::new(Box::new(Os::default()), Arc::new(|| {}));
    std::thread::sleep(std::time::Duration::from_millis(300));
    let idle = keys.ticks.load(Ordering::SeqCst);
    std::thread::sleep(std::time::Duration::from_millis(600));
    assert_eq!(keys.ticks.load(Ordering::SeqCst), idle);
    assert!(idle <= 1, "{idle}");
    keys.apply(Some((Want { pc: "a".into(), hwnd: HWND, send_win: true }, Box::new(Link::default()))));
    std::thread::sleep(std::time::Duration::from_millis(100));
    assert!(keys.ticks.load(Ordering::SeqCst) > idle + 2, "操作中は回る");
    keys.apply(None);
}

/// 列があふれて事象を落とした時は、相手の押したままを全部離す。
#[test]
fn a_full_queue_makes_the_sender_let_go_of_everything() {
    let mut r = Rig::armed();
    r.down(LSHIFT);
    r.take();
    while r.keys.queue.push(Ev::Repeat(0x99)) {} // 列が満杯（送りのスレッドを回さない）
    r.hook(LSHIFT.0, LSHIFT.1, LSHIFT.2, true); // この離しは落ちる
    r.keys.tick();
    let lines = r.take();
    assert!(lines.contains(&"rkey u 2a".to_owned()), "{lines:?}");
    assert_eq!(lines.last().map(String::as_str), Some("rheld -"));
}


/// IME のキーの普通の速さ（150〜400ms）の 2 回押しは、必ず 2 回送る（離しの来る形も来ない形も）。
#[test]
fn an_ime_key_pressed_twice_at_a_normal_speed_is_sent_twice() {
    for gap in [80u64, 150, 250, 400] {
        for released in [true, false] {
            let mut r = Rig::armed();
            r.down(HANKAKU);
            if released {
                r.up(HANKAKU);
            }
            r.advance(gap);
            r.keys.beat();
            r.down(HANKAKU);
            assert_eq!(r.take(), ["rkey d 29", "rkey u 29", "rkey d 29", "rkey u 29"], "gap {gap} released {released}");
        }
    }
    // 速く何度押しても、離しが見えれば全部送る
    let mut r = Rig::armed();
    for _ in 0..6 {
        r.down(HANKAKU);
        r.up(HANKAKU);
        r.advance(120);
        r.keys.beat();
    }
    assert_eq!(r.take().len(), 12);
}

/// IME のキーの長押しは連打にならない: 離しが来ない形も、配列が仮想キーを切り替える離しが押しと一緒に来る形も、送るのは 2 回まで。
#[test]
fn holding_an_ime_key_does_not_toggle_over_and_over() {
    for switching in [false, true] {
        let mut r = Rig::armed();
        r.down(HANKAKU);
        r.advance(498); // 最初の間（500ms）
        for i in 0..60u32 {
            r.keys.beat();
            let (now, before) = if i % 2 == 0 { (0xF4, 0xF3) } else { (0xF3, 0xF4) };
            if switching {
                // 前の仮想キーの離しと次の押しは同じ時刻
                r.time -= 1;
                r.up((before, 0x29, false));
                r.time -= 1;
                r.down((now, 0x29, false));
            } else {
                r.down(HANKAKU);
            }
            r.advance(32);
        }
        let sent = r.take().iter().filter(|l| *l == "rkey d 29").count();
        assert_eq!(sent, 1, "switching {switching}: 1 回の長押しは 1 回の切り替え");
        // 離して押し直せばすぐ送る
        r.up(HANKAKU);
        r.advance(200);
        r.keys.beat();
        r.down(HANKAKU);
        assert_eq!(r.take(), ["rkey d 29", "rkey u 29"]);
    }
}

/// Win のキーを手元に残す設定で Alt+Tab・Alt+Esc: 相手に Alt だけの押し離し（メニューが開く）を残さない。
#[test]
fn handing_alt_tab_to_this_pc_does_not_leave_a_lone_alt_on_the_other_one() {
    const ESC_: (u32, u32, bool) = (0x1B, 0x01, false);
    for key in [TAB, ESC_] {
        let mut r = Rig::idle();
        r.arm(false);
        r.take();
        r.down(LALT);
        r.down(key);
        assert_eq!(r.take(), ["rkey d 38", "rkey d 1d", "rkey u 1d", "rkey u 38"], "{key:?}");
    }
    // 固まって、くり返しの Alt が手元へ通る時も
    let mut r = Rig::armed();
    r.down(LALT);
    r.take();
    r.advance(SENDER_STALE_MS + 1);
    r.keys.beat();
    assert!(!r.down(LALT));
    assert_eq!(r.take(), ["rkey d 1d", "rkey u 1d", "rkey u 38"]);
}

/// 画面のスレッドが 800ms 固まって戻っても、押し続けている Ctrl・Shift は次のキーの前に相手でも押し直す。
#[test]
fn modifiers_still_held_after_a_stall_are_pressed_again_before_the_next_key() {
    let mut r = Rig::armed();
    r.down(LCTRL);
    r.down(LSHIFT);
    r.take();
    r.advance(UI_STALE_MS + 1);
    r.keys.tick();
    assert_eq!(r.take().last().map(String::as_str), Some("rheld -"));
    r.keys.beat();
    r.tap(A);
    assert_eq!(r.take(), ["rkey d 1d", "rkey d 2a", "rkey d 1e", "rkey u 1e"]);
    // 固まっている間に離した物は押し直さない
    let mut r = Rig::armed();
    r.down(LCTRL);
    r.down(LSHIFT);
    r.advance(UI_STALE_MS + 1);
    r.keys.tick();
    r.up(LCTRL);
    r.take();
    r.keys.beat();
    r.tap(A);
    assert_eq!(r.take(), ["rkey d 2a", "rkey d 1e", "rkey u 1e"]);
    // 列があふれた時も
    let mut r = Rig::armed();
    r.down(LCTRL);
    r.down(LSHIFT);
    r.take();
    while r.keys.queue.push(Ev::Repeat(0x99)) {}
    r.hook(LSHIFT.0, LSHIFT.1, LSHIFT.2, true); // Shift の離しは落ちる
    r.keys.tick();
    r.take();
    r.tap(A);
    assert_eq!(r.take(), ["rkey d 1d", "rkey d 1e", "rkey u 1e"], "落ちた離しの物は押し直さない");
}

// ------------------------------------------------------------ 固まった後の修飾

const C: (u32, u32, bool) = (0x43, 0x2E, false);
const RSHIFT: (u32, u32, bool) = (0xA1, 0x36, true);
const MODIFIERS: [((u32, u32, bool), &str); 4] = [(LCTRL, "1d"), (RCTRL, "e01d"), (LSHIFT, "2a"), (RSHIFT, "36")];

fn typed_c() -> [String; 2] {
    ["rkey d 2e".to_owned(), "rkey u 2e".to_owned()]
}

/// 固まっている間のくり返しで手元へ移った Ctrl・Shift は、戻った後の次のキーの前に相手へ押し直す（Ctrl+C が c にならない）。
#[test]
fn a_modifier_moved_to_this_pc_by_its_repeat_is_pressed_again_before_the_next_key() {
    for (key, code) in MODIFIERS {
        let mut r = Rig::armed();
        r.down(key);
        r.repeat_while_frozen(key);
        r.take();
        r.tap(C);
        let [d, u] = typed_c();
        assert_eq!(r.take(), [format!("rkey d {code}"), d, u], "{code}");
        // 戻った後のくり返しは手元へ（相手は押したまま）
        assert!(!r.down(key));
        assert!(!r.up(key), "離しは手元へも通る: {code}");
        assert_eq!(r.take(), [format!("rkey u {code}")]);
        r.os_holds(&[]);
        r.tap(C);
        assert_eq!(r.take(), typed_c(), "離した後は押し直さない");
        // 打たずに離せば、何も押さない
        let mut r = Rig::armed();
        r.down(key);
        r.repeat_while_frozen(key);
        assert!(!r.up(key));
        r.take();
        r.tap(C);
        assert_eq!(r.take(), typed_c(), "{code}");
    }
}

/// フックが離しを見落とした（手元の OS はもう押していないと言う）修飾は、押し直さない。
#[test]
fn a_modifier_whose_release_was_missed_is_not_pressed_again() {
    for (key, code) in MODIFIERS {
        let mut r = Rig::armed();
        r.down(key);
        r.repeat_while_frozen(key);
        r.os_holds(&[]); // 離しはフックに来なかった
        r.take();
        r.tap(C);
        assert_eq!(r.take(), typed_c(), "{code}");
        r.press_mouse(Some(true));
        assert!(r.take().is_empty(), "{code}: クリックでも押さない");
    }
}

/// 送りのスレッドが長く回らなかった（PC が寝ていた）後は、呑んだだけの修飾（手元の OS では確かめられない）を押し直さない。
#[test]
fn after_a_long_sleep_nothing_that_was_only_swallowed_is_pressed_again() {
    let gone = ["rkey u 1d".to_owned(), "rheld -".to_owned()];
    // 眠りの間に離した（フックは見ていない）
    let mut r = Rig::armed();
    r.down(LCTRL);
    r.take();
    r.advance(AWAY_MS + 1);
    r.keys.tick();
    assert_eq!(r.take(), gone);
    r.keys.beat();
    r.tap(C);
    assert_eq!(r.take(), typed_c());
    r.press_mouse(Some(true));
    assert!(r.take().is_empty());
    // 次に押せば、新しい押しとして送る（覚えの残りで 1 回落ちない）
    r.frame();
    r.keys.mouse_done();
    r.down(LCTRL);
    r.up(LCTRL);
    assert_eq!(r.take(), ["rkey d 1d", "rkey u 1d"]);
    // 固まって離した後に眠った時も、押し直す覚えを残さない
    let mut r = Rig::armed();
    r.down(LCTRL);
    r.freeze();
    r.advance(AWAY_MS + 1);
    r.keys.tick();
    r.keys.beat();
    r.take();
    r.tap(C);
    assert_eq!(r.take(), typed_c());
}

/// 長い空きの後も、手元が知っている Ctrl（始める前から押していた・くり返しで移った）は、手がまだ押していれば押し直し、離しは手元へ通る。
#[test]
fn after_a_long_sleep_a_modifier_this_pc_knows_is_pressed_again_only_while_the_hand_holds_it() {
    for (synced, held) in [(true, true), (true, false), (false, true), (false, false)] {
        let mut r = if synced {
            let mut r = Rig::idle();
            r.os_holds(&[LCTRL.0]);
            r.arm(true);
            r
        } else {
            let mut r = Rig::armed();
            r.down(LCTRL);
            r.repeat_while_frozen(LCTRL);
            r.tap(C);
            r
        };
        r.take();
        r.advance(AWAY_MS + 1);
        r.keys.tick();
        r.keys.beat();
        r.os_holds(if held { &[0xA2] } else { &[] });
        r.take();
        r.tap(C);
        let [d, u] = typed_c();
        let want = if held { vec!["rkey d 1d".to_owned(), d, u] } else { vec![d, u] };
        assert_eq!(r.take(), want, "synced {synced} held {held}");
        assert!(!r.up(LCTRL), "手元の Ctrl を残さない: synced {synced} held {held}");
    }
}

/// 固まった後の Ctrl／Shift＋クリック・ホイールも、相手に修飾を押し直してから（くり返しで移った物も、呑んだままの物も）。
#[test]
fn a_click_or_wheel_after_a_stall_presses_the_held_modifiers_first() {
    for (key, code) in MODIFIERS {
        for repeated in [true, false] {
            for place in [Some(true), None] {
                let mut r = Rig::armed();
                r.down(key);
                if repeated {
                    r.repeat_while_frozen(key);
                } else {
                    r.freeze();
                    r.keys.beat();
                }
                r.take();
                r.press_mouse(place);
                r.frame();
                r.keys.flush_before_mouse();
                r.link.send("click");
                r.keys.mouse_done();
                assert_eq!(r.take(), [format!("rkey d {code}"), "click".to_owned()], "{code} repeated {repeated} {place:?}");
                r.up(key);
                assert_eq!(r.take(), [format!("rkey u {code}")]);
            }
        }
    }
    // 欄の外の押し・固まっている間の押し・別のウィンドウが手前の時は、押し直さない
    for case in 0..3 {
        let mut r = Rig::armed();
        r.down(LCTRL);
        r.repeat_while_frozen(LCTRL);
        r.take();
        let mut place = Some(true);
        match case {
            0 => place = Some(false),
            1 => r.advance(SENDER_STALE_MS + 1),
            _ => r.fg = HWND + 1,
        }
        r.time += 1;
        r.keys.hook_press(&mut r.dec, r.fg, place);
        assert!(r.keys.queue.pop().is_none(), "case {case}");
    }
}

/// Alt・Win だけの長押し（くり返しを送った後）も、手で離す前に全部離す時は Ctrl を 1 打ちはさむ（相手のメニューを開かない）。
#[test]
fn a_long_press_of_alt_or_win_alone_still_gets_a_ctrl_tap_before_being_released_for_the_user() {
    for (key, code) in [(LALT, "38"), (LWIN, "e05b")] {
        let mut r = Rig::armed();
        r.down(key);
        r.down(key);
        assert_eq!(r.take(), [format!("rkey d {code}"), format!("rkey r {code}")]);
        r.keys.apply(None);
        assert_eq!(r.take(), ["rkey d 1d".to_owned(), "rkey u 1d".to_owned(), format!("rkey u {code}"), "rheld -".to_owned()]);
    }
}

// ------------------------------------------------------------ 記録に出さない

#[test]
fn typed_keys_never_show_up_in_debug_output() {
    let ev = [Ev::Down(0x1e), Ev::Up(0xe01d), Ev::Char(0x3042), Ev::Repeat(0x1e), Ev::Tap(0x29)];
    let text = format!("{ev:?}");
    assert_eq!(text, "[Down, Up, Char, Repeat, Tap]");
}

// ------------------------------------------------------------ 速さ

fn percentile(mut v: Vec<u128>) -> (u128, u128, u128) {
    v.sort_unstable();
    (v[v.len() / 2], v[v.len() * 95 / 100], v[v.len() - 1])
}

/// フックの判断（1 回・列へ積んで起こすまで）の時間。
#[test]
fn the_hook_decides_in_well_under_a_millisecond() {
    let mut r = Rig::armed();
    let mut took = Vec::with_capacity(40_000);
    for i in 0..20_000u64 {
        for up in [false, true] {
            let raw = r.raw(A.0, A.1, A.2, up);
            let t = std::time::Instant::now();
            std::hint::black_box(r.keys.hook_key(&mut r.dec, raw, HWND));
            took.push(t.elapsed().as_nanos());
        }
        if i % 60 == 0 {
            r.keys.tick();
            r.take();
        }
    }
    let (mid, p95, max) = percentile(took);
    println!("hook_key: 中央 {mid} ns・95% {p95} ns・最大 {max} ns");
    assert!(mid < 100_000 && p95 < 1_000_000, "{mid} {p95} {max}");
}

/// 拾ってから送り先へ行が出るまで（本物の送りのスレッドを起こして測る）。
#[test]
fn a_line_reaches_the_link_within_a_few_milliseconds_of_the_key() {
    #[derive(Clone)]
    struct Timed(Arc<Mutex<Vec<std::time::Instant>>>);
    impl KeySink for Timed {
        fn send(&self, line: &str) -> bool {
            if line.starts_with("rkey") {
                self.0.lock().unwrap().push(std::time::Instant::now());
            }
            true
        }
        fn is_up(&self) -> bool {
            true
        }
        fn pending(&self) -> usize {
            0
        }
    }
    let keys = RawKeys::new(Box::new(Os::default()), Arc::new(|| {}));
    let got = Timed(Arc::default());
    keys.apply(Some((Want { pc: "a".into(), hwnd: HWND, send_win: true }, Box::new(got.clone()))));
    let mut dec = Decider::new();
    let mut took = Vec::new();
    for i in 0..400u32 {
        keys.beat();
        std::thread::sleep(std::time::Duration::from_millis(2));
        let before = got.0.lock().unwrap().len();
        let t = std::time::Instant::now();
        keys.hook_key(&mut dec, Raw { vk: 0x41, scan: 0x1E, up: i % 2 == 1, time: i, ..Default::default() }, HWND);
        let end = t + std::time::Duration::from_secs(2);
        loop {
            if let Some(at) = got.0.lock().unwrap().get(before) {
                took.push(at.duration_since(t).as_micros());
                break;
            }
            assert!(std::time::Instant::now() < end, "行が出ない");
            std::hint::spin_loop();
        }
    }
    let (mid, p95, max) = percentile(took);
    println!("拾ってから行が出るまで: 中央 {mid} µs・95% {p95} µs・最大 {max} µs");
    assert!(mid < 5_000, "{mid} {p95} {max}");
}

// ------------------------------------------------------------ 試しの道具の記録（道と、外れた訳）

#[test]
fn the_route_says_whether_the_hook_was_attached_refused_or_removed() {
    use trace::Route;
    assert_eq!(Rig::idle().keys.route(), Route::Off);
    let r = Rig::armed();
    assert_eq!(r.keys.route(), Route::Waiting);
    r.keys.hook_result(true);
    assert_eq!(r.keys.route(), Route::Hook);
    r.keys.window_key(r.time + 1000);
    assert_eq!(r.keys.route(), Route::Removed);
    let r = Rig::armed();
    r.keys.hook_result(false);
    assert_eq!(r.keys.route(), Route::Failed);
    r.keys.tick();
    assert_eq!(r.keys.route(), Route::Failed);
}

#[test]
fn a_release_outside_the_screen_turn_keeps_its_reason() {
    use trace::Dropped;
    let mut r = Rig::armed();
    r.os.tick.store(77, Ordering::SeqCst);
    r.keys.focus_lost(HWND);
    r.keys.tick();
    assert_eq!(r.keys.take_dropped(), Some((Dropped::Focus, 77)), "送りの糸が後から手前を見ても、先の訳のまま");
    assert_eq!(r.keys.take_dropped(), None);
    r.arm(true);
    r.os.front.store(HWND as usize + 1, Ordering::SeqCst);
    r.keys.tick();
    assert_eq!(r.keys.take_dropped(), Some((Dropped::Front, 77)));
    r.os.front.store(0, Ordering::SeqCst);
    r.arm(true);
    r.keys.focus_lost(HWND);
    r.arm(true);
    assert_eq!(r.keys.take_dropped(), None, "付け直したら古い訳は残さない");
    r.keys.apply(None);
    assert_eq!(r.keys.take_dropped(), None, "画面の回でやめた物は、道具の側が訳を知っている");
}

// ------------------------------------------------------------ 本物のキーボードの記録（日本語 106/109）

/// 半角/全角の押しの時刻（記録の ms）。押しごとに「前の仮想キーの離し＋別の仮想キー（F4・F3 の順）の押し」が同じ時刻に来て、手を離した時の
/// 離しは来ない。中身は、速い 2 回（234ms）・ゆっくりの 2 回・長押し 1 回（500ms の後、約 31ms ごと）＝利用者が押したのは 5 回。
const REAL_HANKAKU_MS: &[u32] = &[
    8344, 8578, 9938, 11188, 13172, 13672, 13703, 13735, 13766, 13797, 13844, 13875, 13906, 13938, 13969, 14000, 14031, 14078, 14110, 14141,
    14172, 14203, 14235, 14266, 14313, 14344, 14375, 14406, 14438, 14453, 14500, 14531, 14563, 14594, 14625, 14656, 14688, 14719, 14766, 14797,
    14828, 14860, 14891, 14922, 14953, 15000, 15031, 15063, 15094, 15125, 15156, 15188, 15235, 15266, 15297, 15328, 15360, 15391, 15422, 15469,
    15485, 15516, 15547, 15578, 15610,
];

/// 半角/全角の 1 つの組の順。
#[derive(Clone, Copy, PartialEq, Debug)]
enum Pair {
    /// 前の仮想キーの離し → 次の押し（記録の形）。
    ReleaseFirst,
    /// 次の押し → 前の仮想キーの離し（別の配列・IME）。
    PressFirst,
}

impl Rig {
    /// 時刻 `t` まで時計を進める（送りのスレッドは 10ms ごとに回り、画面のスレッドは鼓動する）。
    fn run_to(&mut self, t: u32) {
        while self.time < t {
            let step = (t - self.time).min(10);
            self.advance(step.into());
            self.keys.beat();
            self.keys.tick();
        }
    }

    /// 時刻 `t` の事象。
    fn at(&mut self, t: u32, k: (u32, u32, bool), up: bool) -> bool {
        self.time = t - 1;
        let swallowed = self.hook(k.0, k.1, k.2, up);
        self.keys.tick();
        swallowed
    }

    /// 半角/全角の押しの組を時刻の並びで入れる（`i` 番目の押しは F4・F3 の順）。最後の後は 500ms 回す。
    fn hankaku(&mut self, times: &[u32], pair: Pair) {
        for (i, &t) in times.iter().enumerate() {
            let (now, before) = if i % 2 == 0 { (0xF4, 0xF3) } else { (0xF3, 0xF4) };
            let (now, before) = ((now, 0x29, false), (before, 0x29, false));
            self.run_to(t - 1);
            match pair {
                Pair::ReleaseFirst => {
                    self.at(t, before, true);
                    assert!(self.at(t, now, false), "押しは呑む");
                }
                Pair::PressFirst => {
                    assert!(self.at(t, now, false), "押しは呑む");
                    self.at(t, before, true);
                }
            }
        }
        self.run_to(self.time + 500);
    }

    /// 半角/全角の打ちの数（押す・離すの組がそろっている事も見る）。
    fn toggles(&self) -> usize {
        let lines: Vec<String> = self.take().into_iter().filter(|l| l.ends_with(" 29")).collect();
        for two in lines.chunks(2) {
            assert_eq!(two, ["rkey d 29", "rkey u 29"], "{lines:?}");
        }
        lines.len() / 2
    }
}

/// 記録の時刻を、試験の時刻（始まりは 2000）へ。
fn real_times(range: std::ops::Range<usize>) -> Vec<u32> {
    REAL_HANKAKU_MS[range].iter().map(|t| t - 8344 + 2000).collect()
}

#[test]
fn the_real_keyboard_record_of_the_half_full_key_is_five_toggles_in_both_orders() {
    assert_eq!(REAL_HANKAKU_MS.len(), 65);
    for pair in [Pair::ReleaseFirst, Pair::PressFirst] {
        // 速い 2 回・ゆっくりの 2 回・長押し 1 回 ＝ 5 回
        let mut r = Rig::armed();
        r.hankaku(&real_times(0..65), pair);
        assert_eq!(r.toggles(), 5, "{pair:?}");
        // それぞれだけでも
        for (range, count) in [(0..2, 2), (2..4, 2), (4..65, 1)] {
            let mut r = Rig::armed();
            r.hankaku(&real_times(range.clone()), pair);
            assert_eq!(r.toggles(), count, "{pair:?} {range:?}");
        }
    }
}

#[test]
fn one_more_press_after_a_long_press_is_sent_whatever_the_gap() {
    for pair in [Pair::ReleaseFirst, Pair::PressFirst] {
        for gap in [80u32, 234, 500, 1000] {
            let mut r = Rig::armed();
            let mut times = real_times(4..65);
            times.push(times[times.len() - 1] + gap);
            r.hankaku(&times, pair);
            assert_eq!(r.toggles(), 2, "{pair:?} 長押しの {gap}ms 後");
        }
    }
}

/// 最初の間（500ms の前後 40ms）に当たる 2 回目の押しは、短く待ってから打つ。次の速い押しが無ければ打つ＝回数は変わらない。
#[test]
fn a_press_at_the_first_repeat_time_is_held_briefly_and_then_sent() {
    for gap in [460u32, 500, 540, 459, 541] {
        let held = (460..=540).contains(&gap);
        let mut r = Rig::armed();
        r.at(2000, HANKAKU, false);
        assert_eq!(r.toggles(), 1, "最初の押しはすぐ");
        r.run_to(1999 + gap);
        r.at(2000 + gap, HANKAKU, false);
        assert_eq!(r.toggles(), usize::from(!held), "{gap}ms: 待つ間は出さない");
        r.run_to(2000 + gap + 100);
        assert_eq!(r.toggles(), usize::from(held), "{gap}ms: 待った後は出る");
    }
}

/// 待たせている打ちは、後のキーより先に出る。やめる時も落とさない。素通しになった時の速い押しは取り消す。
#[test]
fn a_held_toggle_keeps_its_place_and_is_not_lost() {
    let held = |r: &mut Rig| {
        r.at(2000, HANKAKU, false);
        r.run_to(2499);
        r.at(2500, HANKAKU, false);
        assert_eq!(r.take(), ["rkey d 29", "rkey u 29"]);
    };
    let mut r = Rig::armed();
    held(&mut r);
    r.at(2510, A, false);
    assert_eq!(r.take(), ["rkey d 29", "rkey u 29", "rkey d 1e"], "字より先");
    r.at(2520, A, true);
    let mut r = Rig::armed();
    held(&mut r);
    r.keys.apply(None);
    assert_eq!(r.take(), ["rkey d 29", "rkey u 29", "rheld -"], "やめる時も打つ");
    let mut r = Rig::armed();
    held(&mut r);
    r.fg = HWND + 1;
    r.at(2531, HANKAKU, false);
    r.run_to(2700);
    assert!(r.take().is_empty(), "手前でなくなった回の速い押しは、長押しのくり返し");
}

/// 連なりの中のくり返しの幅は、キーボードの速さの設定から（間隔の前後）。
#[test]
fn the_repeat_window_follows_the_keyboard_speed() {
    let window = |speed: u32| decide::ime_repeat_window(winmsg::repeat_every_ms(speed));
    assert_eq!((window(31), window(4), window(3), window(0)), ((0, 75), (123, 207), (151, 235), (320, 480)));
}

/// 間隔が `every` ms の設定で操作を始めた物。
fn speed_rig(every: usize) -> Rig {
    let mut r = Rig::idle();
    r.os.every.store(every, Ordering::SeqCst);
    r.arm(true);
    r.take();
    r
}

/// どの速さの設定でも、長押しは 1 回の切り替え。人の速い 2 回押し（100〜200ms）と 500ms ごとの押しは落とさない。
#[test]
fn a_long_press_is_one_toggle_at_every_repeat_speed() {
    for every in [33u32, 165, 200, 300, 400] {
        for pair in [Pair::ReleaseFirst, Pair::PressFirst] {
            for jitter in [-15i32, 0, 15] {
                let mut times: Vec<u32> = vec![2000, 2500];
                for _ in 0..8 {
                    times.push(times[times.len() - 1].saturating_add_signed(every as i32 + jitter));
                }
                let mut r = speed_rig(every as usize);
                r.hankaku(&times, pair);
                assert_eq!(r.toggles(), 1, "間隔 {every} ずれ {jitter} {pair:?}");
            }
            for gap in [100u32, 150, 200] {
                let mut r = speed_rig(every as usize);
                r.hankaku(&[2000, 2000 + gap], pair);
                assert_eq!(r.toggles(), 2, "間隔 {every}: {gap}ms の 2 回押し {pair:?}");
            }
            let mut r = speed_rig(every as usize);
            r.hankaku(&[2000, 2500, 3000], pair);
            assert_eq!(r.toggles(), 3, "間隔 {every}: 500ms ごと {pair:?}");
        }
    }
}

/// 連なりに入った後は、重い時の 60ms を少し超える間もくり返し。
#[test]
fn a_late_repeat_inside_a_long_press_is_still_a_repeat() {
    for (times, count) in [
        (&[2000u32, 2500, 2570][..], 1),
        (&[2000, 2500, 2531, 2601, 2632, 2707], 1),
        // 最初のくり返しが遅れて見分けられなくても、その後は続けて打たない
        (&[2000, 2545, 2576, 2646, 2720], 2),
        // 連なりの外では 60ms を超えれば打つ
        (&[2000, 2070], 2),
    ] {
        let mut r = Rig::armed();
        r.hankaku(times, Pair::ReleaseFirst);
        assert_eq!(r.toggles(), count, "{times:?}");
    }
}

// ------------------------------------------------------------ Alt+半角/全角の離し

const KANJI: (u32, u32, bool) = (0x19, 0x29, false);

/// Alt+半角/全角の後の離しは、同じ仮想キー・半角/全角の仮想キー・来ない、のどれでも、Alt が先でも後でも、相手に残さない。
#[test]
fn alt_half_full_is_let_go_whatever_ends_it_and_in_either_order() {
    for end in [Some(0x19u32), Some(0xF3), Some(0xF4), None] {
        for alt_first in [true, false] {
            let mut r = Rig::armed();
            let half = |r: &mut Rig| {
                if let Some(vk) = end {
                    r.up((vk, 0x29, false));
                }
            };
            for round in 0..2 {
                r.down(LALT);
                r.down(KANJI);
                assert_eq!(r.take(), ["rkey d 38", "rkey d 29"], "{end:?} alt_first {alt_first} {round}");
                r.advance(120);
                r.keys.beat();
                if alt_first {
                    r.up(LALT);
                    half(&mut r);
                } else {
                    half(&mut r);
                    r.up(LALT);
                }
                assert_eq!(r.take(), ["rkey u 29", "rkey u 38"], "{end:?} alt_first {alt_first} {round}");
                r.advance(700);
                r.keys.beat();
                // 覚えが残っていない: 次の半角/全角は打てる
                r.down((0xF3, 0x29, false));
                assert_eq!(r.take(), ["rkey d 29", "rkey u 29"], "{end:?} alt_first {alt_first} {round}");
                r.advance(700);
                r.keys.beat();
            }
            r.keys.apply(None);
            assert_eq!(r.take(), ["rheld -"]);
        }
    }
}

/// 素通しの間に手元へ通った Alt+半角/全角も、覚えが残らない（次の半角/全角が打てる）。
#[test]
fn alt_half_full_that_went_to_this_pc_leaves_nothing_behind() {
    for end in [Some(0x19u32), Some(0xF4), None] {
        for alt_first in [true, false] {
            let mut r = Rig::armed();
            r.down(LALT);
            r.freeze();
            assert!(!r.down(KANJI), "手元へ");
            r.keys.beat();
            let half = |r: &mut Rig| {
                if let Some(vk) = end {
                    assert!(!r.up((vk, 0x29, false)), "手元へ通した押しの離しは手元へ: {vk:#x}");
                }
            };
            if alt_first {
                r.up(LALT);
                half(&mut r);
            } else {
                half(&mut r);
                r.up(LALT);
            }
            r.take();
            r.advance(700);
            r.keys.beat();
            assert!(r.down((0xF3, 0x29, false)), "{end:?} alt_first {alt_first}");
            assert_eq!(r.take(), ["rkey d 29", "rkey u 29"], "{end:?} alt_first {alt_first}");
        }
    }
}

/// Alt が 2 つなら、最後の 1 つを離すまで押したまま。
#[test]
fn alt_half_full_stays_while_another_alt_is_held() {
    let mut r = Rig::armed();
    r.down(LALT);
    r.down(RALT);
    r.down(KANJI);
    r.take();
    r.up(RALT);
    assert_eq!(r.take(), ["rkey u e038"]);
    r.up(LALT);
    assert_eq!(r.take(), ["rkey u 29", "rkey u 38"]);
}

/// Alt+半角/全角を押し続けたまま Alt を先に離すと、くり返しが半角/全角の仮想キーの組になる: 切り替えを打たない。
#[test]
fn letting_go_of_alt_first_while_the_key_repeats_does_not_toggle() {
    let mut r = Rig::armed();
    r.down(LALT);
    r.down(KANJI);
    r.advance(500);
    r.keys.beat();
    for _ in 0..3 {
        r.down(KANJI);
        r.advance(31);
        r.keys.beat();
    }
    r.up(LALT);
    let from = r.time;
    let times: Vec<u32> = (1..8).map(|i| from + i * 31).collect();
    r.hankaku(&times, Pair::ReleaseFirst);
    let lines = r.take();
    assert_eq!(lines.iter().filter(|l| *l == "rkey d 29").count(), 1, "{lines:?}");
    assert_eq!(&lines[lines.len() - 2..], ["rkey u 29", "rkey u 38"], "{lines:?}");
    r.keys.apply(None);
    assert_eq!(r.take(), ["rheld -"]);
}

/// Alt+半角/全角（漢字・0x19）と変換・無変換はふつうのキー: 押しで d・離しで u。半角/全角の打ちの覚えが残っていても混ざらない。
#[test]
fn alt_half_full_henkan_and_muhenkan_are_ordinary_keys() {
    const KANJI: (u32, u32, bool) = (0x19, 0x29, false);
    const HENKAN: (u32, u32, bool) = (0x1C, 0x79, false);
    const MUHENKAN: (u32, u32, bool) = (0x1D, 0x7B, false);
    for after_toggle in [false, true] {
        let mut r = Rig::armed();
        if after_toggle {
            // 離しの来ない打ちの後（覚えは残る）
            r.down((0xF4, 0x29, false));
            r.advance(700);
            r.keys.beat();
            r.take();
        }
        r.down(LALT);
        assert!(r.down(KANJI));
        assert_eq!(r.take(), ["rkey d 38", "rkey d 29"], "after_toggle {after_toggle}");
        r.advance(125);
        r.keys.beat();
        assert!(r.up(KANJI));
        r.advance(391);
        r.keys.beat();
        r.tap(KANJI);
        r.up(LALT);
        assert_eq!(r.take(), ["rkey u 29", "rkey d 29", "rkey u 29", "rkey u 38"]);
    }
    let mut r = Rig::armed();
    for k in [HENKAN, MUHENKAN] {
        r.down(k);
        r.advance(125);
        r.keys.beat();
        r.up(k);
    }
    assert_eq!(r.take(), ["rkey d 79", "rkey u 79", "rkey d 7b", "rkey u 7b"]);
    // ふつうのキーで押している途中に半角/全角に替わっても、相手に残さない
    r.down(KANJI);
    r.advance(700);
    r.keys.beat();
    r.down(HANKAKU);
    r.up(HANKAKU);
    assert_eq!(r.take(), ["rkey d 29", "rkey u 29", "rkey d 29", "rkey u 29"]);
    r.keys.apply(None);
    assert_eq!(r.take(), ["rheld -"]);
}

#[test]
fn the_fallback_way_also_toggles_once_for_a_long_press() {
    let (mut r, mut dec) = fallback_rig();
    for (i, t) in real_times(0..65).into_iter().enumerate() {
        r.run_to(t - 1);
        let (now, before) = if i % 2 == 0 { (0xF4, 0xF3) } else { (0xF3, 0xF4) };
        for (vk, up) in [(before, true), (now, false)] {
            r.time = t - 1;
            window(&mut r, &mut dec, (vk, 0x29, false), up);
        }
    }
    r.run_to(r.time + 500);
    assert_eq!(r.toggles(), 5);
}

// ------------------------------------------------------------ フックが呼ばれる事の確かめ

#[test]
fn a_hook_that_is_never_called_is_noticed_by_the_probe() {
    // 見えた: そのまま
    let r = Rig::armed();
    assert_eq!(r.keys.hook_works(), None);
    r.keys.hook_result(true);
    r.keys.probe_begin();
    assert_eq!(r.keys.hook_works(), None, "確かめている間");
    assert!(!r.keys.hook_probe(0) && !r.keys.hook_probe(winmsg::RECEIVER_MARK), "ほかの物は確かめの打ちではない");
    assert!(r.keys.hook_probe(winmsg::PROBE_MARK), "呑む");
    assert_eq!(r.keys.hook_works(), Some(true));
    r.keys.probe_timeout();
    r.keys.tick();
    assert!(!r.keys.fallback() && r.keys.hook_works() == Some(true));
    // 見えない: 予備の道
    let r = Rig::armed();
    r.keys.hook_result(true);
    r.keys.probe_begin();
    r.keys.probe_timeout();
    r.keys.tick();
    assert!(r.keys.fallback());
    assert_eq!(r.keys.hook_works(), Some(false));
    assert_eq!(r.keys.route(), trace::Route::Failed);
    assert!(r.keys.hook_probe(winmsg::PROBE_MARK), "遅れて届いた打ちも呑む");
    assert_eq!(r.keys.hook_works(), Some(false));
    // 付け直せば確かめ直し・やめた後は何も言わない
    let mut r = r;
    r.keys.apply(None);
    assert_eq!(r.keys.hook_works(), None);
    r.arm(true);
    assert_eq!(r.keys.hook_works(), None);
    // 確かめの期限が、確かめていない時に来ても何もしない
    r.keys.probe_timeout();
    r.keys.tick();
    assert!(!r.keys.fallback());
}

/// 始めるたびに、まずキーボードの Raw Input の登録を外す。外れない時はフックを付けず、予備の道にする。
#[test]
fn the_keyboard_raw_input_is_removed_before_each_attach() {
    let mut r = Rig::armed();
    assert_eq!(r.os.calls.lock().unwrap().clone(), ["free", "hook 100"]);
    r.keys.apply(None);
    r.os.calls.lock().unwrap().clear();
    r.arm(true);
    assert_eq!(r.os.calls.lock().unwrap().clone(), ["free", "hook 100"], "毎回");
    r.keys.apply(None);
    r.os.calls.lock().unwrap().clear();
    r.os.stuck.store(true, Ordering::SeqCst);
    r.arm(true);
    assert_eq!(r.os.calls.lock().unwrap().clone(), ["free", "watch 100"]);
    r.keys.tick();
    assert!(r.keys.fallback(), "予備の道");
}

/// 確かめの打ちは、利用者が操作を始めた時だけ。無人の始め直し（つながり直しなど）は前の結果を使う。
#[test]
fn an_unattended_restart_reuses_the_last_probe_result() {
    let mut r = Rig::armed();
    let again = |r: &mut Rig, now: usize, input: u32| {
        r.keys.apply(None);
        r.os.tick.store(now, Ordering::SeqCst);
        *r.os.input.lock().unwrap() = Some(input);
        r.arm(true);
        r.keys.hook_result(true);
        r.keys.probe_begin()
    };
    // 前の結果が無ければ打つ（入力が古くても）
    assert!(again(&mut r, 10_000, 100));
    assert!(r.keys.hook_probe(winmsg::PROBE_MARK));
    // 無人: 前の結果（効いている）のまま
    assert!(!again(&mut r, 60_000, 50_000));
    assert_eq!(r.keys.hook_works(), Some(true));
    // 利用者が今操作した
    assert!(again(&mut r, 70_000, 69_900));
    assert!(r.keys.hook_probe(winmsg::PROBE_MARK));
    // 一番新しい入力が自分の打ち: 利用者の物ではない
    assert!(!again(&mut r, 70_500, 70_000));
    // 効かなかった時: 無人の始め直しは、打たずに予備の道
    assert!(again(&mut r, 80_000, 79_900));
    r.keys.probe_timeout();
    assert!(!again(&mut r, 120_000, 90_000));
    r.keys.tick();
    assert!(r.keys.fallback());
    assert_eq!(r.keys.hook_works(), Some(false));
    // 利用者の操作なら確かめ直す
    assert!(again(&mut r, 130_000, 129_900));
    assert!(r.keys.hook_probe(winmsg::PROBE_MARK));
    r.keys.tick();
    assert!(!r.keys.fallback());
}
