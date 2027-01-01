//! ウィンドウの一番上のバー（OS のタイトルバー）の色を、今のスキンに合わせる（Windows 11 の DWM）。
//! - 帯の色（DWMWA_CAPTION_COLOR＝35）・帯の字の色（DWMWA_TEXT_COLOR＝36）・色は COLORREF（0x00BBGGRR）。明暗（DWMWA_USE_IMMERSIVE_DARK_MODE＝20）も合わせる。
//! - 効くのは Windows 11（ビルド 22000 以降）。Windows 10 などで効かなければ、何も起きない（失敗は捨てる＝落とさない）。
//! - 自前の帯を描くウィンドウ型のスキンは OS の帯が無い＝何も当てない（`Caption` を作らない）。
//! - 色の決め方（`Caption::of`）は画面に依らない部品で、試験できる。ウィンドウの取り方・DWM の呼びだけが Windows 専用。

use eframe::egui::Color32;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

/// OS の帯に当てる色と明暗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Caption {
    /// 帯の色（COLORREF＝0x00BBGGRR）。
    pub bg: u32,
    /// 帯の字の色（COLORREF）。
    pub fg: u32,
    /// 暗い画面か（OS の帯の既定の明暗＝ボタンの色・字の色）。
    pub dark: bool,
}

/// `Color32` → COLORREF（0x00BBGGRR・透明度は捨てる）。
pub fn colorref(c: Color32) -> u32 {
    let [r, g, b, _] = c.to_array();
    (b as u32) << 16 | (g as u32) << 8 | r as u32
}

impl Caption {
    /// 帯の色: スキンに自前の帯（タイトルバーの色）があればそれ・無ければ地の色。字はその上で読める色（帯の字・本文の字）。
    pub fn of(bar: Option<(Color32, Color32)>, base: Color32, text: Color32, dark: bool) -> Self {
        match bar {
            Some((bg, fg)) => Self { bg: colorref(bg), fg: colorref(fg), dark },
            None => Self { bg: colorref(base), fg: colorref(text), dark },
        }
    }
}

/// ウィンドウ（eframe の `Frame`）の帯に色を当てる。ウィンドウの取り方が分からない・OS が知らない設定の時は何もしない。
#[cfg(windows)]
pub fn apply(window: &impl HasWindowHandle, c: Caption) {
    let Ok(h) = window.window_handle() else { return };
    let RawWindowHandle::Win32(w) = h.as_raw() else { return };
    apply_hwnd(w.hwnd.get(), c);
}

/// ウィンドウの取っ手（HWND）の帯に色を当てる（Wa-Ai のウィンドウの外へ出したウィンドウ・`ui/floats.rs`）。取っ手が古ければ何もしない。
#[cfg(windows)]
pub fn apply_hwnd(hwnd: isize, c: Caption) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{DWMWINDOWATTRIBUTE, DwmSetWindowAttribute};
    let hwnd = HWND(hwnd as *mut core::ffi::c_void);
    let set = |attr: i32, v: u32| {
        // SAFETY: `v` はこの呼びの間だけ生きる 4 バイトの値・`hwnd` は eframe のウィンドウ。失敗（古い Windows）は捨てる
        let _ = unsafe { DwmSetWindowAttribute(hwnd, DWMWINDOWATTRIBUTE(attr), &v as *const u32 as *const core::ffi::c_void, 4) };
    };
    set(DWMWA_USE_IMMERSIVE_DARK_MODE, u32::from(c.dark));
    set(DWMWA_CAPTION_COLOR, c.bg);
    set(DWMWA_TEXT_COLOR, c.fg);
}

#[cfg(not(windows))]
pub fn apply(_window: &impl HasWindowHandle, _c: Caption) {}

#[cfg(not(windows))]
pub fn apply_hwnd(_hwnd: isize, _c: Caption) {}

const DWMWA_USE_IMMERSIVE_DARK_MODE: i32 = 20;
const DWMWA_CAPTION_COLOR: i32 = 35;
const DWMWA_TEXT_COLOR: i32 = 36;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colorref_is_bgr_and_drops_alpha() {
        assert_eq!(colorref(Color32::from_rgb(0x12, 0x34, 0x56)), 0x0056_3412);
        assert_eq!(colorref(Color32::from_rgb(255, 0, 0)), 0x0000_00FF);
        assert_eq!(colorref(Color32::WHITE), 0x00FF_FFFF);
    }

    #[test]
    fn caption_uses_the_skin_bar_and_falls_back_to_the_ground() {
        let bar = (Color32::from_rgb(1, 2, 3), Color32::WHITE);
        let c = Caption::of(Some(bar), Color32::from_rgb(9, 9, 9), Color32::BLACK, true);
        assert_eq!(c, Caption { bg: 0x0003_0201, fg: 0x00FF_FFFF, dark: true });
        let c = Caption::of(None, Color32::from_rgb(0xF4, 0xEC, 0xD8), Color32::from_rgb(0x20, 0x20, 0x20), false);
        assert_eq!(c, Caption { bg: 0x00D8_ECF4, fg: 0x0020_2020, dark: false });
    }
}
