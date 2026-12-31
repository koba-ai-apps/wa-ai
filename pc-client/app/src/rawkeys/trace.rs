//! 試しの道具（spike-rawkeys）だけの控え（組みの機能 `ime-trace` と試験だけ・配る exe には入らない）。
//! 控える値は**日本語入力のキー**と、操作中の**字にならないキー**だけ（`seen`）。字になるキーは番号も控えない。
//! 入れる側はフックのスレッドと画面のスレッド（ウィンドウの手続き）の 2 本で、輪を分ける（どちらも 1 本が入れて画面のスレッドが出す・待たない・錠を取らない）。

use super::{Raw, winmsg};
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};

const CAP: usize = 512;

/// どの道で見えたか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Via {
    /// 低水準フック。
    Hook,
    /// 予備の道（ウィンドウの手続き・フックが付かない／外された）。
    Fallback,
    /// フックで操作中だが、ウィンドウにも届いた（手元へ通した）。
    Passed,
    /// 操作していない（始める前・外れた後）のウィンドウの手続き。
    Idle,
}

impl Via {
    const ALL: [Via; 4] = [Via::Hook, Via::Fallback, Via::Passed, Via::Idle];

    pub fn mark(self) -> &'static str {
        match self {
            Via::Hook => "フック",
            Via::Fallback => "予備の道",
            Via::Passed => "手元へ通った",
            Via::Idle => "操作前",
        }
    }
}

/// 控えた 1 つの事象。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seen {
    pub via: Via,
    /// 日本語入力のキー（偽なら、字にならないほかのキー）。
    pub ime: bool,
    pub vk: u32,
    pub scan: u32,
    /// `KBDLLHOOKSTRUCT` の印の並び（0x01 拡張・0x10 作り物・0x20 Alt・0x80 離し）。
    pub flags: u32,
    /// サーバーが入れた物。
    pub own: bool,
    /// 事象の時刻（ms）。
    pub time: u32,
}

/// 字になるキー（英字・数字・記号・テンキーの字のキー・字そのものを入れる `VK_PACKET`）。番号の側でも見る（`VK_PROCESSKEY` 等）。
fn is_text_key(vk: u32, scan: u32, extended: bool) -> bool {
    matches!(vk, 0x30..=0x39 | 0x41..=0x5A | 0x60..=0x6F | 0xBA..=0xC0 | 0xDB..=0xDF | 0xE2 | 0xE7)
        || if extended { scan == 0x35 } else { matches!(scan, 0x02..=0x0D | 0x10..=0x1B | 0x1E..=0x29 | 0x2B..=0x35 | 0x37 | 0x47..=0x53 | 0x56 | 0x73 | 0x7D | 0x7E) }
}

/// 字にならないと分かっているキー（ここに無い番号は控えない）。
fn is_named_key(vk: u32, scan: u32) -> bool {
    matches!(vk, 0x08 | 0x09 | 0x0C | 0x0D | 0x10..=0x14 | 0x1B | 0x20..=0x28 | 0x2C..=0x2F | 0x5B..=0x5D | 0x5F | 0x70..=0x87 | 0x90 | 0x91 | 0xA0..=0xB7)
        || (vk == 0xE5 && scan != 0)
}

/// 控える物を選ぶ（控えないなら None）。字にならないキーは操作中だけ。
pub fn seen(via: Via, vk: u32, scan: u32, flags: u32, time: u32, own: bool) -> Option<Seen> {
    let ime = winmsg::is_ime_trace(vk, scan);
    let other = via != Via::Idle && !is_text_key(vk, scan, flags & 0x01 != 0) && is_named_key(vk, scan);
    (ime || other).then_some(Seen { via, ime, vk, scan, flags, own, time })
}

/// ウィンドウの手続きに届いたキーの道。`here`＝このウィンドウで操作中・`front`＝このウィンドウが手前。操作していない間は、手前の時だけ控える。
pub fn window_via(here: bool, fallback: bool, front: bool) -> Option<Via> {
    match (here, fallback) {
        (true, true) => Some(Via::Fallback),
        (true, false) => Some(Via::Passed),
        (false, _) => front.then_some(Via::Idle),
    }
}

/// ウィンドウの伝言の事象の印（フックの印と同じ並び）。
pub fn message_flags(raw: &Raw) -> u32 {
    u32::from(raw.extended) | u32::from(raw.alt_down) << 5 | u32::from(raw.up) << 7
}

/// 記録の 1 行。`prev`＝前の事象の時刻。
pub fn line(s: &Seen, prev: Option<u32>) -> String {
    let since = prev.map_or(0, |t| s.time.wrapping_sub(t));
    let kind = if s.ime { "IMEキー" } else { "字でないキー" };
    let what = if s.flags & 0x80 != 0 { "離す" } else { "押す" };
    let own = if s.own { "（受け口）" } else { "" };
    format!("{kind}［{}］{what} vk={:#04x} sc={:#04x} 印={:#04x}{own} 前から {since}ms", s.via.mark(), s.vk, s.scan, s.flags)
}

/// 日本語入力のキーが届いた数（画面に出す）。
#[derive(Default)]
pub struct Tally {
    pub count: u32,
    last: Option<(u32, u32)>,
    /// 押しを数えて、離しがまだの番号。
    held: Vec<u32>,
}

impl Tally {
    /// 押しを 1 回と数える（押しを見ていない離しも 1 回）。手元へ通った物はフックで数え済み。
    pub fn add(&mut self, s: &Seen) {
        if !s.ime || s.own || s.via == Via::Passed {
            return;
        }
        self.last = Some((s.vk, s.scan));
        let was = self.held.iter().position(|sc| *sc == s.scan);
        if s.flags & 0x80 == 0 {
            self.count += 1;
            if was.is_none() {
                self.held.push(s.scan);
            }
        } else if let Some(i) = was {
            self.held.swap_remove(i);
        } else {
            self.count += 1;
        }
    }

    pub fn line(&self) -> String {
        let last = self.last.map_or_else(|| "なし".to_owned(), |(vk, scan)| format!("vk={vk:#04x} sc={scan:#04x}"));
        format!("半角/全角など: {} 回届きました（最後 {last}）", self.count)
    }
}

/// 今の道。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Route {
    /// 操作していない。
    #[default]
    Off,
    /// フックの返事を待っている。
    Waiting,
    Hook,
    /// フックが付かず予備の道。
    Failed,
    /// 途中でフックが外されて予備の道。
    Removed,
}

/// 画面の回の外で操作が外れた訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dropped {
    Focus = 1,
    Front = 2,
}

impl Dropped {
    pub fn why(self) -> &'static str {
        match self {
            Dropped::Focus => "窓が手前でなくなった: 焦点を失った知らせ",
            Dropped::Front => "窓が手前でなくなった: 手前の窓が替わった",
        }
    }
}

/// 操作の始まり・外れ・道の移り変わりを記録の行にする。
#[derive(Default)]
pub struct Watch {
    route: Route,
    started: u32,
    hooked: u32,
    failed: u32,
    removed: u32,
}

impl Watch {
    /// 今の道を見て、変わった分の行を返す。`why`＝操作が外れた訳（`now` が `Off` の時だけ使う）。
    pub fn see(&mut self, now: Route, why: &str) -> Vec<String> {
        let was = std::mem::replace(&mut self.route, now);
        let mut out = Vec::new();
        if was == now {
            return out;
        }
        if now == Route::Off {
            out.push(format!("操作が外れた（訳: {why}）"));
            return out;
        }
        if was == Route::Off {
            self.started += 1;
            out.push("操作を始めた".to_owned());
        }
        let route = match now {
            Route::Hook => {
                self.hooked += 1;
                "道: フックが付いた"
            }
            Route::Failed => {
                self.failed += 1;
                "道: 予備の道（フックが付かない）"
            }
            Route::Removed => {
                self.removed += 1;
                "道: フック → 予備の道（途中でフックが外された）"
            }
            Route::Off | Route::Waiting => return out,
        };
        out.push(route.to_owned());
        out
    }

    pub fn summary(&self) -> Vec<String> {
        let changed = if self.removed > 0 { "はい" } else { "いいえ" };
        vec![
            format!("操作を始めた回数: {}", self.started),
            format!("道: フックが付いた {} 回・付かず予備の道 {} 回・途中で外され予備の道 {} 回（途中で道が変わった: {changed}）", self.hooked, self.failed, self.removed),
        ]
    }
}

// ------------------------------------------------------------ 輪

/// 1 本が入れて 1 本が出す輪（いっぱいなら捨てる）。
pub struct Ring {
    values: [AtomicU64; CAP],
    times: [AtomicU32; CAP],
    head: AtomicUsize,
    tail: AtomicUsize,
}

impl Ring {
    #[allow(clippy::new_without_default)]
    pub const fn new() -> Ring {
        Ring { values: [const { AtomicU64::new(0) }; CAP], times: [const { AtomicU32::new(0) }; CAP], head: AtomicUsize::new(0), tail: AtomicUsize::new(0) }
    }

    pub fn push(&self, s: Seen) {
        let tail = self.tail.load(Ordering::Relaxed);
        if tail.wrapping_sub(self.head.load(Ordering::Acquire)) >= CAP {
            return;
        }
        let via = Via::ALL.iter().position(|v| *v == s.via).unwrap_or(0) as u64;
        let value = u64::from(s.vk & 0xFF) | u64::from(s.scan & 0xFFFF) << 8 | u64::from(s.flags & 0xFF) << 24 | u64::from(s.own) << 32 | u64::from(s.ime) << 33 | via << 34;
        self.values[tail % CAP].store(value, Ordering::Relaxed);
        self.times[tail % CAP].store(s.time, Ordering::Relaxed);
        self.tail.store(tail.wrapping_add(1), Ordering::Release);
    }

    pub fn drain(&self, out: &mut Vec<Seen>) {
        let mut head = self.head.load(Ordering::Relaxed);
        while head != self.tail.load(Ordering::Acquire) {
            let v = self.values[head % CAP].load(Ordering::Relaxed);
            let time = self.times[head % CAP].load(Ordering::Relaxed);
            out.push(Seen { via: Via::ALL[(v >> 34) as usize & 3], ime: v >> 33 & 1 != 0, vk: v as u32 & 0xFF, scan: (v >> 8) as u32 & 0xFFFF, flags: (v >> 24) as u32 & 0xFF, own: v >> 32 & 1 != 0, time });
            head = head.wrapping_add(1);
            self.head.store(head, Ordering::Release);
        }
    }
}

/// フックのスレッドが入れる輪・画面のスレッド（ウィンドウの手続き）が入れる輪。
static HOOK: Ring = Ring::new();
static WINDOW: Ring = Ring::new();

/// 控える物なら控える。`Via::Hook` はフックのスレッドだけ、ほかは画面のスレッドだけが呼ぶ。
#[cfg(all(windows, feature = "ime-trace"))]
pub(super) fn record(via: Via, vk: u32, scan: u32, flags: u32, time: u32, own: bool) {
    if let Some(s) = seen(via, vk, scan, flags, time, own) {
        if via == Via::Hook { &HOOK } else { &WINDOW }.push(s);
    }
}

/// 控えた物を時刻の順に取り出す。
pub fn take() -> Vec<Seen> {
    let mut out = Vec::new();
    HOOK.drain(&mut out);
    WINDOW.drain(&mut out);
    out.sort_by(|a, b| (a.time.wrapping_sub(b.time) as i32).cmp(&0));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_VIA: [Via; 4] = [Via::Hook, Via::Fallback, Via::Passed, Via::Idle];
    const HALF: (u32, u32) = (0xF3, 0x29);

    fn ev(via: Via, vk: u32, scan: u32, up: bool, time: u32) -> Seen {
        seen(via, vk, scan, if up { 0x80 } else { 0 }, time, false).expect("控える物")
    }

    #[test]
    fn character_keys_are_never_recorded() {
        // 英字・数字・記号・テンキー・字そのもの（番号が IME のキーと同じ字 p ) y { : も）・IME が受けた字のキー
        let text = [
            (0x41, 0x1E, 0), (0x5A, 0x2C, 0), (0x30, 0x0B, 0), (0x39, 0x0A, 0), (0xBA, 0x27, 0), (0xBF, 0x35, 0), (0xDB, 0x1A, 0), (0xE2, 0x56, 0), (0xDC, 0x7D, 0), (0xE2, 0x73, 0),
            (0x60, 0x52, 0), (0x6B, 0x4E, 0), (0x6F, 0x35, 1), (0x24, 0x47, 0), (0x26, 0x48, 0),
            (0xE7, 0x41, 0), (0xE7, 0x70, 0), (0xE7, 0x29, 0), (0xE7, 0x79, 0), (0xE7, 0x7B, 0), (0xE7, 0x3A, 0),
            (0xE5, 0x1E, 0), (0xE5, 0x02, 0), (0xE5, 0x33, 0), (0xE5, 0, 0),
        ];
        for via in ALL_VIA {
            for (vk, scan, flags) in text {
                assert_eq!(seen(via, vk, scan, flags, 1, false), None, "{via:?} {vk:#x} {scan:#x}");
            }
            // 知らない番号も控えない
            assert_eq!(seen(via, 0xFF, 0x60, 0, 1, false), None, "{via:?}");
        }
    }

    #[test]
    fn other_keys_are_recorded_only_while_operating() {
        // Enter・テンキーの Enter・空白・Tab・Esc・BS・左 Ctrl・右 Shift・右 Alt・Caps でない F13・矢印・Win・IME が受けた空白
        let named = [(0x0D, 0x1C, 0), (0x0D, 0x1C, 1), (0x20, 0x39, 0), (0x09, 0x0F, 0), (0x1B, 0x01, 0), (0x08, 0x0E, 0), (0xA2, 0x1D, 0), (0xA1, 0x36, 0), (0xA5, 0x38, 1), (0x7C, 0x64, 0), (0x26, 0x48, 1), (0x5B, 0x5B, 1), (0xE5, 0x39, 0)];
        for (vk, scan, flags) in named {
            for via in [Via::Hook, Via::Fallback, Via::Passed] {
                let s = seen(via, vk, scan, flags, 1, false).expect("操作中は控える");
                assert!(!s.ime, "{vk:#x}");
            }
            assert_eq!(seen(Via::Idle, vk, scan, flags, 1, false), None, "操作前は日本語入力のキーだけ {vk:#x}");
        }
        for via in ALL_VIA {
            assert!(ev(via, HALF.0, HALF.1, false, 1).ime, "{via:?}");
            assert!(ev(via, 0xE5, 0x29, false, 1).ime, "{via:?}");
        }
    }

    #[test]
    fn the_window_records_outside_an_operation_only_while_in_front() {
        assert_eq!(window_via(true, true, true), Some(Via::Fallback));
        assert_eq!(window_via(true, false, true), Some(Via::Passed));
        assert_eq!(window_via(false, false, true), Some(Via::Idle));
        assert_eq!(window_via(false, true, true), Some(Via::Idle));
        assert_eq!(window_via(false, false, false), None, "手前でなければ控えない");
    }

    #[test]
    fn marks_and_values_survive_the_ring_and_show_in_the_line() {
        let ring = Ring::new();
        let raw = Raw { vk: 0xF4, scan: 0x29, extended: true, up: true, alt_down: true, time: 30, own: false };
        assert_eq!(message_flags(&raw), 0x01 | 0x20 | 0x80);
        let put = [ev(Via::Hook, 0xF3, 0x29, false, 10), seen(Via::Fallback, 0x0D, 0x1C, 0x01, 20, true).unwrap(), seen(Via::Idle, raw.vk, raw.scan, message_flags(&raw), raw.time, false).unwrap(), ev(Via::Passed, 0x1C, 0x79, false, 40)];
        for s in put {
            ring.push(s);
        }
        let mut got = Vec::new();
        ring.drain(&mut got);
        assert_eq!(got, put);
        assert_eq!(line(&got[0], None), "IMEキー［フック］押す vk=0xf3 sc=0x29 印=0x00 前から 0ms");
        assert_eq!(line(&got[1], Some(10)), "字でないキー［予備の道］押す vk=0x0d sc=0x1c 印=0x01（受け口） 前から 10ms");
        assert_eq!(line(&got[2], Some(20)), "IMEキー［操作前］離す vk=0xf4 sc=0x29 印=0xa1 前から 10ms");
        assert!(line(&got[3], None).contains("［手元へ通った］"));
    }

    #[test]
    fn the_count_on_screen_is_of_japanese_input_keys() {
        let mut t = Tally::default();
        assert_eq!(t.line(), "半角/全角など: 0 回届きました（最後 なし）");
        // 押して離すで 1 回
        t.add(&ev(Via::Idle, 0xF3, 0x29, false, 1));
        t.add(&ev(Via::Idle, 0xF3, 0x29, true, 2));
        assert_eq!(t.count, 1);
        // 押しの無い離し（半角/全角の癖）も 1 回・くり返しも届いた数
        t.add(&ev(Via::Hook, 0xF4, 0x29, true, 3));
        t.add(&ev(Via::Fallback, 0xF3, 0x29, false, 4));
        t.add(&ev(Via::Fallback, 0xF3, 0x29, false, 5));
        t.add(&ev(Via::Fallback, 0x1C, 0x79, true, 6));
        assert_eq!(t.line(), "半角/全角など: 5 回届きました（最後 vk=0x1c sc=0x79）");
        // 手元へ通った物（フックで数え済み）・サーバーの物・ほかのキーは数えない
        t.add(&ev(Via::Passed, 0xF3, 0x29, false, 7));
        t.add(&seen(Via::Hook, 0xF3, 0x29, 0, 8, true).unwrap());
        t.add(&ev(Via::Hook, 0x0D, 0x1C, false, 9));
        assert_eq!(t.line(), "半角/全角など: 5 回届きました（最後 vk=0x1c sc=0x79）");
    }

    #[test]
    fn starting_releasing_and_route_changes_make_lines() {
        let mut w = Watch::default();
        assert!(w.see(Route::Off, "x").is_empty());
        assert_eq!(w.see(Route::Waiting, ""), ["操作を始めた"]);
        assert_eq!(w.see(Route::Hook, ""), ["道: フックが付いた"]);
        assert!(w.see(Route::Hook, "").is_empty());
        assert!(w.summary()[1].ends_with("途中で道が変わった: いいえ）"));
        assert_eq!(w.see(Route::Removed, ""), ["道: フック → 予備の道（途中でフックが外された）"]);
        assert_eq!(w.see(Route::Off, "欄の外を押した"), ["操作が外れた（訳: 欄の外を押した）"]);
        assert_eq!(w.see(Route::Failed, ""), ["操作を始めた", "道: 予備の道（フックが付かない）"]);
        assert_eq!(w.summary(), ["操作を始めた回数: 2", "道: フックが付いた 1 回・付かず予備の道 1 回・途中で外され予備の道 1 回（途中で道が変わった: はい）"]);
    }
}
