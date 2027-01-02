//! Windows の呼びが渡す値の読み替え（純粋な関数だけ・`win` はここで決めた通りに呼ぶ）。

use super::Raw;

/// サーバーが SendInput で入れた物の印（`dwExtraInfo`・`pc_remote.OWN_MARK` と同じ値）。この印のキーは相手へ送らない。
pub const RECEIVER_MARK: usize = 0x5741_4149;
/// 付けたフックが呼ばれるかの確かめに、この PC の自分が打つ物の印。フックは呑み、ウィンドウの手続きは相手へ送らない。
pub const PROBE_MARK: usize = 0x5741_4150;
/// 確かめに打つ仮想キー（割り当ての無い番号・どのアプリも字やメニューにしない）。
pub const PROBE_VK: u16 = 0xE8;

/// 利用者が操作を始めたとみなす、直前の入力の古さ（ms）。
const USER_RECENT_MS: u32 = 2000;
/// 確かめの打ちそのものも OS の「一番新しい入力」になる: 打ってからこれ以内の入力は、利用者の物と数えない（ms）。
const PROBE_ECHO_MS: i32 = 100;

/// 確かめの打ちを出してよい程、利用者が今操作したか。`last_input`＝OS の一番新しい入力の時刻・`probed`＝前の確かめの打ちの時刻。
pub fn user_acted(now: u32, last_input: Option<u32>, probed: Option<u32>) -> bool {
    let Some(at) = last_input else { return true };
    now.wrapping_sub(at) <= USER_RECENT_MS && probed.is_none_or(|p| at.wrapping_sub(p) as i32 > PROBE_ECHO_MS)
}

/// 確かめの打ちの印か。
pub fn is_probe(extra: usize) -> bool {
    extra == PROBE_MARK
}

/// この PC のウィンドウ・フックが相手へ送らない印（サーバーの打ちと、自分の確かめの打ち）。
fn is_own(extra: usize) -> bool {
    extra == RECEIVER_MARK || is_probe(extra)
}

const LLKHF_EXTENDED: u32 = 0x01;
const LLKHF_ALTDOWN: u32 = 0x20;
const LLKHF_UP: u32 = 0x80;

/// 低水準キーボードフックの値 → 事象。
pub fn raw_from_hook(vk: u32, scan: u32, flags: u32, time: u32, extra: usize) -> Raw {
    Raw { vk, scan, extended: flags & LLKHF_EXTENDED != 0, up: flags & LLKHF_UP != 0, alt_down: flags & LLKHF_ALTDOWN != 0, time, own: is_own(extra) }
}

/// ウィンドウの `WM_KEYDOWN` 等の値 → 事象（`lparam` の番号・拡張の印・Alt の印）。
pub fn raw_from_message(vk: u32, lparam: u32, up: bool, time: u32, extra: usize) -> Raw {
    Raw { vk, scan: (lparam >> 16) & 0xFF, extended: lparam & (1 << 24) != 0, up, alt_down: lparam & (1 << 29) != 0, time, own: is_own(extra) }
}

/// 低水準マウスフックで見る物: ボタンの押し・離しとホイール（動きは見ない）。
pub fn is_hook_mouse(msg: u32) -> bool {
    matches!(msg, 0x0201 | 0x0202 | 0x0204 | 0x0205 | 0x0207 | 0x0208 | 0x020A | 0x020B | 0x020C | 0x020E)
}

/// 低水準マウスフックのボタンの押し。
pub fn is_button_down(msg: u32) -> bool {
    matches!(msg, 0x0201 | 0x0204 | 0x0207 | 0x020B)
}

/// 低水準マウスフックのボタンの押しとホイール（相手へ操作が行く物）。
pub fn is_press_or_wheel(msg: u32) -> bool {
    is_button_down(msg) || matches!(msg, 0x020A | 0x020E)
}

/// 相手のウィンドウに届いたマウスの事象。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    /// ウィンドウの中の点（描く所の px）を押した。
    At(i32, i32),
    /// ウィンドウの枠（題の帯など）を押した。
    Frame,
    /// 押しでない物（離し・ホイール・指とペン）。
    Other,
}

/// ウィンドウの手続きの伝言 → マウスの事象（マウスでなければ None）。
pub fn window_click(msg: u32, lparam: u32) -> Option<Click> {
    match msg {
        0x0201 | 0x0203 | 0x0204 | 0x0206 | 0x0207 | 0x0209 | 0x020B | 0x020D => Some(Click::At(i32::from(lparam as u16 as i16), i32::from((lparam >> 16) as u16 as i16))),
        0x00A1 | 0x00A4 | 0x00A7 | 0x00AB => Some(Click::Frame),
        // 離し・ホイール・指とペン（WM_POINTER*）
        0x0202 | 0x0205 | 0x0208 | 0x020A | 0x020C | 0x020E | 0x00A2 | 0x00A5 | 0x00A8 | 0x00AC | 0x0246 | 0x0247 | 0x024E | 0x024F => Some(Click::Other),
        _ => None,
    }
}

/// Windows のキーボードの速さ（0〜31＝毎秒 2.5〜30 回）→ 長押しのくり返しの間隔（ms）。
pub fn repeat_every_ms(speed: u32) -> u32 {
    62_000 / (155 + 55 * speed.min(31))
}

/// 日本語入力のキー（半角/全角・かな・変換・無変換・英数の番号と、IME の仮想キー）。試しの道具の控えで使う（`trace::seen`）。
/// `VK_PACKET`（0xE7）の番号は打った字そのものなので、数が重なっても含めない。
pub fn is_ime_trace(vk: u32, scan: u32) -> bool {
    vk != 0xE7 && (matches!(scan, 0x29 | 0x70 | 0x79 | 0x7B | 0x3A) || matches!(vk, 0x15 | 0x19 | 0x1C | 0x1D | 0xF0..=0xF6))
}

/// 点が四角（左・上・右・下・右と下は含まない）の中か。
pub fn inside(area: [i32; 4], x: i32, y: i32) -> bool {
    x >= area[0] && y >= area[1] && x < area[2] && y < area[3]
}

/// 押した点で一番上のウィンドウ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Top {
    /// 相手のウィンドウ。
    Target,
    /// この PC のアプリの別のウィンドウ。
    Own,
    /// ほかのアプリのウィンドウ。
    Other,
    /// 相手のウィンドウの上に重なった、ほかのアプリの透けるウィンドウ（押しが通り抜けて相手のウィンドウに届く事がある）。
    Overlay,
    /// 見つからない。
    Nothing,
}

/// ほかのアプリのウィンドウが一番上の時。`exstyle`＝そのウィンドウの拡張の形・`on_target`＝押した点が相手のウィンドウの四角の中。
/// `WS_EX_LAYERED` のウィンドウは、`WS_EX_TRANSPARENT` でなくても、透けた所の押しが下のウィンドウへ届く。
pub fn other_top(exstyle: u32, on_target: bool) -> Top {
    if on_target && exstyle & 0x0008_0000 != 0 { Top::Overlay } else { Top::Other }
}

/// ボタンを押した所が欄の中か。`top`＝その点で一番上のウィンドウ・`in_area`＝欄の四角の中。
/// Some(true)＝欄の中・Some(false)＝欄の外（打った字は手元へ）・None＝ほかのアプリ（画面のキーボードなど・今の形を変えない）。
/// 透ける重ねウィンドウは、欄の外なら「欄の外」にする（下の入力欄に打つ字が相手へ行かない側）。
pub fn place(top: Top, in_area: bool) -> Option<bool> {
    match top {
        Top::Target => Some(in_area),
        Top::Own => Some(false),
        Top::Overlay if !in_area => Some(false),
        Top::Overlay | Top::Other | Top::Nothing => None,
    }
}

/// その点のウィンドウとして数えるか（`exstyle`＝ウィンドウの拡張の形・`cloaked`＝隠されている）。押しが通り抜ける重ね表示（`WS_EX_LAYERED` と
/// `WS_EX_TRANSPARENT`）と、隠されたウィンドウは数えない。
pub fn hittable(exstyle: u32, cloaked: bool) -> bool {
    const THROUGH: u32 = 0x0008_0000 | 0x0000_0020;
    !cloaked && exstyle & THROUGH != THROUGH
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hook_and_window_values_are_read_the_same_way() {
        let a = raw_from_hook(0x1B, 0x01, 0x01 | 0x20 | 0x80, 7, 0);
        assert!(a.extended && a.alt_down && a.up && !a.own && a.vk == 0x1B && a.scan == 1 && a.time == 7);
        assert!(!raw_from_hook(0x41, 0x1E, 0, 0, 1).own, "ほかの道具の作り物は拾う");
        assert!(raw_from_hook(0x41, 0x1E, 0, 0, RECEIVER_MARK).own);
        let b = raw_from_message(0xA3, (0x1D << 16) | (1 << 24) | (1 << 29), true, 9, RECEIVER_MARK);
        assert!(b.scan == 0x1D && b.extended && b.alt_down && b.up && b.own && b.time == 9);
        let c = raw_from_message(0x41, 0x1E << 16, false, 0, 0);
        assert!(c.scan == 0x1E && !c.extended && !c.alt_down && !c.up && !c.own);
        // 確かめの打ちの印: ウィンドウの手続きは相手へ送らない（割り当ての無い仮想キー）
        assert!(is_probe(PROBE_MARK) && !is_probe(RECEIVER_MARK) && !is_probe(0));
        assert!(raw_from_message(u32::from(PROBE_VK), 0, false, 0, PROBE_MARK).own && raw_from_hook(u32::from(PROBE_VK), 0, 0, 0, PROBE_MARK).own);
        assert_eq!(PROBE_VK, 0xE8);
    }

    #[test]
    fn a_probe_is_only_for_an_operation_the_user_started() {
        assert!(user_acted(5000, None, None), "分からなければ打つ");
        assert!(user_acted(5000, Some(4000), None) && user_acted(5000, Some(3000), Some(100)));
        assert!(!user_acted(5000, Some(2999), None), "無人");
        assert!(!user_acted(5000, Some(4990), Some(4950)), "一番新しい入力は自分の打ち");
        assert!(user_acted(5000, Some(4990), Some(4000)));
        // 時刻が 32 ビットを一周しても
        assert!(user_acted(100, Some(u32::MAX - 100), Some(u32::MAX - 5000)));
    }

    #[test]
    fn the_repeat_interval_follows_the_keyboard_speed_setting() {
        assert_eq!((repeat_every_ms(0), repeat_every_ms(31), repeat_every_ms(99)), (400, 33, 33));
    }

    #[test]
    fn only_japanese_input_keys_are_traced() {
        for (vk, scan) in [(0xF3, 0x29), (0xF4, 0x29), (0xF2, 0x70), (0x1C, 0x79), (0x1D, 0x7B), (0xF0, 0x3A), (0x14, 0x3A), (0x19, 0), (0x15, 0), (0xF5, 0), (0xF6, 0)] {
            assert!(is_ime_trace(vk, scan), "{vk:#x} {scan:#x}");
        }
        // 字・数字・修飾・空白・Enter は控えない
        for (vk, scan) in [(0x41, 0x1E), (0x31, 0x02), (0xA2, 0x1D), (0xA0, 0x2A), (0x20, 0x39), (0x0D, 0x1C), (0xE7, 0x41), (0xE7, 0x70), (0xE7, 0x29)] {
            assert!(!is_ime_trace(vk, scan), "{vk:#x} {scan:#x}");
        }
    }

    #[test]
    fn mouse_messages_and_places() {
        for m in [0x0201, 0x0204, 0x0207, 0x020B] {
            assert!(is_hook_mouse(m) && is_button_down(m), "{m:#x}");
        }
        for m in [0x0202, 0x020A, 0x020E] {
            assert!(is_hook_mouse(m) && !is_button_down(m), "{m:#x}");
        }
        assert!(!is_hook_mouse(0x0200), "動きは見ない");
        assert_eq!(window_click(0x0201, 0x0010_0020), Some(Click::At(0x20, 0x10)));
        assert_eq!(window_click(0x0204, 0xFFFF_FFFF), Some(Click::At(-1, -1)));
        assert_eq!(window_click(0x00A1, 0), Some(Click::Frame));
        assert_eq!(window_click(0x0246, 0), Some(Click::Other));
        assert_eq!(window_click(0x0200, 0), None);
        assert!(inside([10, 20, 30, 40], 10, 20) && inside([10, 20, 30, 40], 29, 39));
        assert!(!inside([10, 20, 30, 40], 30, 20) && !inside([10, 20, 30, 40], 10, 40) && !inside([0; 4], 0, 0));
        // その点で一番上のウィンドウ: 相手のウィンドウ（欄の中・外）・この PC のアプリの別のウィンドウ・ほかのアプリ（画面のキーボードなど）
        assert_eq!(place(Top::Target, true), Some(true));
        assert_eq!(place(Top::Target, false), Some(false), "同じ窓の会話の入力欄・題の帯");
        assert_eq!(place(Top::Own, true), Some(false), "欄の上に重なった自分の別の窓");
        assert_eq!(place(Top::Own, false), Some(false));
        for in_area in [true, false] {
            assert_eq!(place(Top::Other, in_area), None, "画面のキーボードが欄の内外どこに重なっても変えない");
            assert_eq!(place(Top::Nothing, in_area), None);
        }
        // ほかのアプリの透ける重ねウィンドウ: 相手のウィンドウの上で欄の外なら、欄の外にする。透けないウィンドウ・相手のウィンドウの外は今の形のまま
        assert_eq!(other_top(0x0008_0000, true), Top::Overlay);
        assert_eq!(other_top(0x0008_0008, false), Top::Other, "相手の窓の外");
        assert_eq!(other_top(0x0800_0008, true), Top::Other, "透けない窓");
        assert_eq!(place(Top::Overlay, false), Some(false));
        assert_eq!(place(Top::Overlay, true), None);
        for m in [0x0201, 0x0204, 0x0207, 0x020B, 0x020A, 0x020E] {
            assert!(is_press_or_wheel(m), "{m:#x}");
        }
        for m in [0x0200, 0x0202, 0x0205, 0x0208, 0x020C] {
            assert!(!is_press_or_wheel(m), "{m:#x}");
        }
        // 押しが通り抜けるウィンドウ（重ね表示）と隠されたウィンドウは数えない
        assert!(hittable(0, false) && hittable(0x20, false) && hittable(0x0008_0000, false));
        assert!(!hittable(0x0008_0020, false), "通り抜ける重ね表示");
        assert!(!hittable(0, true), "別の仮想デスクトップなどで隠された窓");
    }
}
