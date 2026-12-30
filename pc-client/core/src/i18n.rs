//! 画面の字の表と言葉の切り替え（Wa-Ai 英語切り替えと書体 段1）。
//!
//! - 画面に出す字は、キー → 日本語・英語の表（`table.rs`・1か所）に置き、`t("キー")` で今の言葉の字を引く。新しく書く字は必ず表へ。
//! - 言葉は「端末に合わせる（既定）・日本語・English」（`Pref`）。端末に合わせるは、Windows の表示言語が日本語なら日本語・それ以外は English
//!   （表示言語を読むのは app の起動＝`set_system`。何も言わなければ日本語＝試験は前のままの字で通る）。
//! - 切り替えは全体の旗（`set_pref`）。裏の仕事（サーバーの知らせを字にする所）も同じ旗を読む。試験は他の試験と混ざらないよう、
//!   `isolate_thread`／`with_lang` でその試験の道（スレッド）だけの言葉を持てる。
//! - 数や名前の入る字は `{n}`・`{name}` の穴（`tf`）。英語の単数・複数は `キー` と `キー.one`（英語で n が 1 の時だけ後者）を表に並べ、`tn` が選ぶ。
//! - 訳さない物: 会話の中身・会話の題・PC の名前・サーバーから来る中身の字（使用量の枠の名前など）。
//! - 英語は世間のアプリで普通に使う英語（Settings・Archive・Pin 等）にする（`own-ui` の対照表の英語版）。

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

mod table;
pub use table::TABLE;

/// 今の言葉（画面の字を引く時の言葉）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Ja,
    En,
}

/// 設定の「言葉」の選び。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pref {
    /// 端末に合わせる（Windows の表示言語）。
    #[default]
    System,
    Ja,
    En,
}

impl Pref {
    pub const ALL: [Pref; 3] = [Pref::System, Pref::Ja, Pref::En];

    /// settings.json に書く鍵。
    pub fn key(self) -> &'static str {
        match self {
            Pref::System => "system",
            Pref::Ja => "ja",
            Pref::En => "en",
        }
    }

    /// 鍵から（知らない鍵は端末に合わせる）。
    pub fn from_key(key: &str) -> Self {
        Self::ALL.into_iter().find(|p| p.key() == key).unwrap_or_default()
    }

    /// 端末の言葉が `system` の時の、本当に使う言葉。
    pub fn resolve(self, system: Lang) -> Lang {
        match self {
            Pref::System => system,
            Pref::Ja => Lang::Ja,
            Pref::En => Lang::En,
        }
    }
}

/// Windows の言語 ID（LANGID）から端末の言葉を決める。主言語（下位 10 ビット）が 0x11＝日本語なら日本語・それ以外は English。
pub fn lang_from_langid(langid: u16) -> Lang {
    if langid & 0x3ff == 0x11 { Lang::Ja } else { Lang::En }
}

static PREF: AtomicU8 = AtomicU8::new(0);
static SYSTEM_EN: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// 試験用: このスレッドだけの選び（`isolate_thread`）。無ければ全体の旗。
    static LOCAL: Cell<Option<Pref>> = const { Cell::new(None) };
}

fn pref_to_u8(p: Pref) -> u8 {
    match p {
        Pref::System => 0,
        Pref::Ja => 1,
        Pref::En => 2,
    }
}

fn pref_now() -> Pref {
    LOCAL.with(Cell::get).unwrap_or(match PREF.load(Ordering::Relaxed) {
        1 => Pref::Ja,
        2 => Pref::En,
        _ => Pref::System,
    })
}

/// 端末の言葉を教える（app の起動で、Windows の表示言語から 1 回）。
pub fn set_system(l: Lang) {
    SYSTEM_EN.store(l == Lang::En, Ordering::Relaxed);
}

/// 言葉の選びを替える。すぐ全部の `t` に効く（`isolate_thread` したスレッドでは、そのスレッドだけ）。
pub fn set_pref(p: Pref) {
    if LOCAL.with(Cell::get).is_some() {
        LOCAL.with(|c| c.set(Some(p)));
    } else {
        PREF.store(pref_to_u8(p), Ordering::Relaxed);
    }
}

/// 今の言葉の選び（設定画面の光らせる所）。
pub fn pref() -> Pref {
    pref_now()
}

/// 今の言葉。
pub fn lang() -> Lang {
    pref_now().resolve(if SYSTEM_EN.load(Ordering::Relaxed) { Lang::En } else { Lang::Ja })
}

/// 試験用: このスレッドだけ、全体の旗と別に言葉を持つ（日本語から始まる）。他の試験の言葉を動かさない。
pub fn isolate_thread() {
    LOCAL.with(|c| c.set(Some(Pref::Ja)));
}

/// 試験用: このスレッドだけ `l` の言葉で `f` を動かし、終わったら元へ戻す。
pub fn with_lang<R>(l: Lang, f: impl FnOnce() -> R) -> R {
    let before = LOCAL.with(Cell::get);
    LOCAL.with(|c| c.set(Some(if l == Lang::En { Pref::En } else { Pref::Ja })));
    let r = f();
    LOCAL.with(|c| c.set(before));
    r
}

fn index() -> &'static HashMap<&'static str, (&'static str, &'static str)> {
    static INDEX: OnceLock<HashMap<&'static str, (&'static str, &'static str)>> = OnceLock::new();
    INDEX.get_or_init(|| TABLE.iter().map(|(k, ja, en)| (*k, (*ja, *en))).collect())
}

/// 表から今の言葉の字を引く。表に無いキーは、キーそのままを返す（試験が見つける＝画面には出ない作り）。
pub fn t(key: &'static str) -> &'static str {
    lookup(key).unwrap_or(key)
}

/// `t` の、キーが `'static` でない版（実行中に組んだキー）。無ければ None。
pub fn lookup(key: &str) -> Option<&'static str> {
    index().get(key).map(|(ja, en)| if lang() == Lang::En { *en } else { *ja })
}

/// 穴（`{名前}`）を埋めた字。`args` は（穴の名前・入れる字）。
pub fn tf(key: &'static str, args: &[(&str, &str)]) -> String {
    fill(t(key), args)
}

/// 穴を埋める（`{名前}` を `args` で置く）。
pub fn fill(text: &str, args: &[(&str, &str)]) -> String {
    let mut s = text.to_owned();
    for (name, v) in args {
        s = s.replace(&format!("{{{name}}}"), v);
    }
    s
}

/// 数の入る字。英語で `n` が 1 の時は `キー.one`・それ以外は `キー`。穴 `{n}` に数を入れる（ほかの穴は `args`）。
pub fn tn(key: &'static str, n: i64, args: &[(&str, &str)]) -> String {
    let n_text = n.to_string();
    let one = lang() == Lang::En && n == 1;
    let text = if one { index().get(format!("{key}.one").as_str()).map(|(_, en)| *en).unwrap_or_else(|| t(key)) } else { t(key) };
    let mut all: Vec<(&str, &str)> = vec![("n", n_text.as_str())];
    all.extend_from_slice(args);
    fill(text, &all)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn holes(s: &str) -> Vec<String> {
        let mut v: Vec<String> = Vec::new();
        let mut rest = s;
        while let Some(i) = rest.find('{') {
            let Some(j) = rest[i..].find('}') else { break };
            let name = &rest[i + 1..i + j];
            // 穴は `{名前}`（英数字と _ だけ）。コードの見本の `{ ... }` は穴ではない
            if !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                v.push(name.to_owned());
            }
            rest = &rest[i + j + 1..];
        }
        v.sort();
        v
    }

    fn has_cjk(s: &str) -> bool {
        s.chars().any(|c| matches!(c as u32, 0x3040..=0x30ff | 0x3400..=0x9fff | 0xff00..=0xffef))
    }

    /// 英語でも日本語のまま出す物（言葉の名前は、自分の言葉で書くのが世間の決まり）。
    const NATIVE: [&str; 2] = ["lang.ja", "set.sample_ja"];

    #[test]
    fn every_key_has_both_a_japanese_and_an_english_text() {
        let mut seen = HashSet::new();
        for (k, ja, en) in TABLE {
            assert!(seen.insert(*k), "キーが重なっています: {k}");
            assert!(!ja.trim().is_empty() && !en.trim().is_empty(), "{k}: 日本語か英語が空です");
            assert_eq!(holes(ja), holes(en), "{k}: 穴の名前が日本語と英語で違います");
            assert!(k.contains('.') && k.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '_'), "{k}: キーの形（小文字・数字・ . _ のみで . を含む）");
        }
    }

    #[test]
    fn no_english_text_carries_japanese_letters() {
        for (k, _, en) in TABLE {
            if NATIVE.contains(k) {
                continue;
            }
            assert!(!has_cjk(en), "{k}: 英語に日本語の字が入っています: {en}");
        }
    }

    #[test]
    fn plural_keys_come_in_pairs() {
        for (k, _, _) in TABLE {
            if let Some(base) = k.strip_suffix(".one") {
                assert!(TABLE.iter().any(|(b, _, _)| *b == base), "{k}: 複数の側（{base}）がありません");
            }
        }
    }

    #[test]
    fn english_picks_one_or_many_and_japanese_never_splits() {
        with_lang(Lang::En, || {
            assert_eq!(tn("ago.min", 1, &[]), "1 minute ago");
            assert_eq!(tn("ago.min", 2, &[]), "2 minutes ago");
            assert_eq!(tn("ago.min", 0, &[]), "0 minutes ago");
        });
        with_lang(Lang::Ja, || {
            assert_eq!(tn("ago.min", 1, &[]), "1分前");
            assert_eq!(tn("ago.min", 2, &[]), "2分前");
        });
    }

    #[test]
    fn the_device_language_follows_the_windows_ui_language() {
        assert_eq!(lang_from_langid(0x0411), Lang::Ja);
        assert_eq!(lang_from_langid(0x0409), Lang::En);
        assert_eq!(lang_from_langid(0x0809), Lang::En);
        assert_eq!(lang_from_langid(0x0804), Lang::En, "中国語は English");
        assert_eq!(Pref::System.resolve(Lang::Ja), Lang::Ja);
        assert_eq!(Pref::System.resolve(Lang::En), Lang::En);
        assert_eq!(Pref::Ja.resolve(Lang::En), Lang::Ja);
        assert_eq!(Pref::En.resolve(Lang::Ja), Lang::En);
        assert_eq!(Pref::from_key("en"), Pref::En);
        assert_eq!(Pref::from_key("zz"), Pref::System, "知らない鍵は端末に合わせる");
        for p in Pref::ALL {
            assert_eq!(Pref::from_key(p.key()), p);
        }
    }

    #[test]
    fn a_thread_can_have_its_own_language_without_moving_the_others() {
        isolate_thread();
        set_pref(Pref::En);
        assert_eq!(lang(), Lang::En);
        let other = std::thread::spawn(lang).join().unwrap();
        assert_eq!(other, Lang::Ja, "別のスレッドの言葉は動かない");
        set_pref(Pref::Ja);
        assert_eq!(lang(), Lang::Ja);
    }

    #[test]
    fn holes_are_filled_and_a_missing_key_comes_back_as_itself() {
        with_lang(Lang::En, || assert_eq!(tf("ago.min", &[("n", "5")]), "5 minutes ago"));
        assert_eq!(t("no.such.key"), "no.such.key");
        assert_eq!(fill("a {x} b {y}", &[("x", "1"), ("y", "2")]), "a 1 b 2");
    }
}
