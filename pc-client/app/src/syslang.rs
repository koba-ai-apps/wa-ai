//! 端末の言葉（Windows の表示言語）を読む。設定の「言葉」の「端末に合わせる」の元（`pc_core::i18n::set_system`）。
//! 読めない・Windows 以外は日本語（今までの字のまま）。

use pc_core::i18n::{Lang, lang_from_langid};

/// Windows の表示言語（そのユーザーの UI の言語）が日本語なら日本語・それ以外は English。
#[cfg(windows)]
pub fn detect() -> Lang {
    // SAFETY: 引数なしで言語 ID（u16）を返すだけの Win32。
    let id = unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() };
    lang_from_langid(id)
}

/// Windows 以外（試験の台など）は日本語。
#[cfg(not(windows))]
pub fn detect() -> Lang {
    Lang::Ja
}
