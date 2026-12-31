//! 物理キー → 送るスキャンコード（set 1）。低水準フックとウィンドウの手続きが言う値は、キーボードの本来の値と少しずれる所があるのでここで直す。
//! 字の形（`1e`・`e01d`・`e11d`）は `pc_core::proto::scan_hex`。
//!
//! - **Pause**: フックは拡張の印の無い 0x45 で言う → `e11d`。
//! - **Num Lock**: フックは拡張の印を付けた 0x45 で言う → 本来の `45`。
//! - **右 Shift**: 拡張の印が付く事がある → `36`。
//! - **偽のキー**（AltGr の左 Ctrl の 0x21d・テンキーまわりの偽の Shift の 0x22a など・0x100 以上）は拾わない＝相手の Windows が作り直す。

pub const PAUSE: u16 = 0xE11D;

pub const LCTRL: u16 = 0x1D;
pub const RCTRL: u16 = 0xE01D;
pub const LSHIFT: u16 = 0x2A;
pub const RSHIFT: u16 = 0x36;
pub const LALT: u16 = 0x38;
pub const RALT: u16 = 0xE038;
pub const LWIN: u16 = 0xE05B;
pub const RWIN: u16 = 0xE05C;
pub const TAB: u16 = 0x0F;
pub const ESC: u16 = 0x01;
pub const F4: u16 = 0x3E;

pub const CTRL: [u16; 2] = [LCTRL, RCTRL];
pub const SHIFT: [u16; 2] = [LSHIFT, RSHIFT];
pub const ALT: [u16; 2] = [LALT, RALT];
pub const WIN: [u16; 2] = [LWIN, RWIN];

pub const VK_PAUSE: u32 = 0x13;
pub const VK_NUMLOCK: u32 = 0x90;
/// Unicode の字を入れる道具（画面のキーボード・音声入力など）が使う仮のキー。
pub const VK_PACKET: u32 = 0xE7;

pub fn is_ctrl(sc: u16) -> bool {
    CTRL.contains(&sc)
}

pub fn is_shift(sc: u16) -> bool {
    SHIFT.contains(&sc)
}

pub fn is_alt(sc: u16) -> bool {
    ALT.contains(&sc)
}

pub fn is_win(sc: u16) -> bool {
    WIN.contains(&sc)
}

pub fn is_modifier(sc: u16) -> bool {
    is_ctrl(sc) || is_shift(sc) || is_alt(sc) || is_win(sc)
}

/// 音量・再生・ブラウザ・メール・スリープなどのメディアのキーは手元のまま。
pub fn is_local_media(vk: u32) -> bool {
    matches!(vk, 0x5F | 0xA6..=0xB7)
}

/// 日本語キーボードの IME のキー（半角/全角・英数・かな・Alt+かなのローマ字の切り替え）。押しだけで離しが来ない物があるので、押しを 1 回の打ちにする。
/// Alt+半角/全角（漢字・0x19）と変換・無変換は、押しと離しがふつうに来るので含めない（番号が同じ 0x29 でも仮想キーで分ける）。
pub fn is_ime_toggle(vk: u32) -> bool {
    matches!(vk, 0xF0..=0xF6)
}

/// フック・ウィンドウの手続きの値 → スキャンコード。None＝拾わない（偽のキー・番号の無いキー）。
pub fn normalize(vk: u32, scan: u32, extended: bool) -> Option<u16> {
    if vk == VK_PAUSE && !extended {
        return Some(PAUSE);
    }
    if vk == VK_NUMLOCK {
        return Some(0x45);
    }
    if scan == 0 || scan > 0xFF {
        return None;
    }
    let scan = scan as u16;
    if scan == RSHIFT {
        return Some(RSHIFT);
    }
    Some(if extended { 0xE000 | scan } else { scan })
}

/// ビットの集まりの中の場所（0..576）。
pub(super) fn index(sc: u16) -> usize {
    match sc {
        PAUSE => 0x200,
        0xE000.. => 0x100 | usize::from(sc & 0xFF),
        _ => usize::from(sc & 0xFF),
    }
}
