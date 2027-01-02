//! スキンのデータ（役割の名前 → 値）の読み込み。スキンは**データだけ**で、並び・機能・文字は持たない。
//!
//! - 同梱: `skins/*.toml`（`include_str!` で exe に入れる）。既定の `classic_warm.toml` に**全部の役割**が書いてある（役割の一覧の正）。
//! - 足す: `<置き場>\skins\*.toml`（起動時に読む）。同梱と同じ形。`base = "<鍵>"` で書いていない役割を受け継ぐ。
//! - 壊れたファイル（読めない・知らない役割名・色の形が違う・数の範囲が外れている・base が無い／読めなかった・同じ鍵が先にある）は、
//!   そのファイルだけ飛ばして既定で動く（`skipped` にファイル名と理由を残す）。同じ鍵が2つある時は先に読んだ方が生きる。
//! - 旧名（`bevel_hi`・`bevel_lo`・`bg_title`）は消さない。新しい役割（`bevel_outer_hi` 等・`bg_title_end`）が書いていなければ旧名から作る（`Theme::apply`・順は「新しい名前＞旧名から作る＞base」）。
//! - 新しい役割を足す時は、下の `roles!` の表と `skin.rs` の `Skin` の欄と `skins/classic_warm.toml` に1つずつ足す（他のスキンは受け継ぐので触らない）。

use super::skin::{SelectStyle, Skin, TOUCH_H};
use eframe::egui::Color32;
use pc_core::i18n::{t as tr, tf};
use serde::Deserialize;
use std::borrow::Cow;
use std::path::{Path, PathBuf};

/// 既定のスキンの鍵（settings.json に鍵が無い・知らない鍵・選べなくなった鍵（クラシック暖色）の時はこれになる＝和紙。前はレトロウィンドウ）。見た目を替える時はここだけ（利用者のスキンの受け継ぎ元は `INHERIT_KEY`＝動かさない）。
pub const DEFAULT_KEY: &str = "washi";

/// 利用者の `*.toml` が `base` を書かなかった時に受け継ぐ元の鍵。既定のスキンが替わっても、今までの利用者のスキンの見た目が変わらないよう、既定とは別に持つ。
pub const INHERIT_KEY: &str = "classic_warm";

/// 同梱のスキン（受け継ぎの元になる順＝組む順。設定画面の並びは `DISPLAY_ORDER`）。
const BUNDLED: [(&str, &str); 5] = [
    ("classic_warm.toml", include_str!("skins/classic_warm.toml")),
    ("classic_retro.toml", include_str!("skins/classic_retro.toml")),
    ("flat_warm.toml", include_str!("skins/flat_warm.toml")),
    ("retro_window.toml", include_str!("skins/retro_window.toml")),
    ("washi.toml", include_str!("skins/washi.toml")),
];

/// 設定画面に出す同梱スキンの並び（和紙・フラット暖色・レトロ（ウィンドウ風）・クラシック原色 98。利用者）。
/// 足したスキン（`<保存先>\skins\*.toml`）はこの後ろ。鍵は settings.json に残る字なので、並びを替えても今選んでいるスキンは替わらない。
const DISPLAY_ORDER: [&str; 4] = ["washi", "flat_warm", "retro_window", "classic_retro"];

/// 選べる一覧には出さないが、受け継ぎの元として残す同梱スキン（クラシック暖色＝全部の役割の正・利用者のスキンの `base` 先）。
/// 設定にこの鍵が残っている人は、画面では既定のスキン（和紙）になる（`resolve`）。
const HIDDEN_KEYS: [&str; 1] = ["classic_warm"];

/// スキンの鍵（settings.json に書く字＝変えると前の設定が読めなくなる）。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SkinId(Cow<'static, str>);

#[allow(non_upper_case_globals)]
impl SkinId {
    /// 同梱の5つ（試験と既定の指定に使う）。
    pub const ClassicWarm: SkinId = SkinId(Cow::Borrowed("classic_warm"));
    pub const ClassicRetro: SkinId = SkinId(Cow::Borrowed("classic_retro"));
    pub const FlatWarm: SkinId = SkinId(Cow::Borrowed("flat_warm"));
    pub const RetroWindow: SkinId = SkinId(Cow::Borrowed("retro_window"));
    pub const Washi: SkinId = SkinId(Cow::Borrowed("washi"));

    pub fn new(key: &str) -> Self {
        SkinId(Cow::Owned(key.to_owned()))
    }

    pub fn key(&self) -> &str {
        &self.0
    }
}

impl Default for SkinId {
    fn default() -> Self {
        SkinId(Cow::Borrowed(DEFAULT_KEY))
    }
}

/// "#RRGGBB"（または "#RRGGBBAA"）の色。
#[derive(Clone, Copy, Debug)]
struct Hex(Color32);

impl<'de> Deserialize<'de> for Hex {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        parse_hex(&s).map(Hex).ok_or_else(|| serde::de::Error::custom(tf("skin.err_color", &[("s", &s)])))
    }
}

fn parse_hex(s: &str) -> Option<Color32> {
    let h = s.strip_prefix('#')?;
    // from_str_radix は "+1" も通すので、全部が16進の字であることを先に確かめる
    if !h.chars().all(|c| c.is_ascii_hexdigit()) || !(h.len() == 6 || h.len() == 8) {
        return None;
    }
    let b = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    let (r, g, bl) = (b(0)?, b(2)?, b(4)?);
    Some(if h.len() == 8 { Color32::from_rgba_unmultiplied(r, g, bl, b(6)?) } else { Color32::from_rgb(r, g, bl) })
}

/// 役割の表（ここが「ファイルに書ける役割」の全部）。Theme（書きかけの1つの表）・全部そろった Skin への組み立て・
/// 受け継ぎ（`apply`）が、この1枚から作られる。`Skin` の欄と同じ名前で書く。
macro_rules! roles {
    (bool: [$($b:ident),* $(,)?], choice: [$($h:ident: $ht:ty),* $(,)?], u8: [$($u:ident),* $(,)?], f32: [$($f:ident),* $(,)?], color: [$($c:ident),* $(,)?]) => {
        /// `[dark]` か `[light]` の1つの表。書いていない役割は None（base から受け継ぐ）。
        #[derive(Deserialize, Default)]
        #[serde(deny_unknown_fields)]
        struct Theme {
            $($b: Option<bool>,)*
            $($h: Option<$ht>,)*
            $($u: Option<u8>,)*
            $($f: Option<f32>,)*
            $($c: Option<Hex>,)*
        }

        impl Theme {
            /// 書いてある役割だけ上書きする（旧名からの引き継ぎは `apply` が足す）。
            fn apply_roles(&self, s: &mut Skin) {
                $(if let Some(v) = self.$b { s.$b = v; })*
                $(if let Some(v) = self.$h { s.$h = v; })*
                $(if let Some(v) = self.$u { s.$u = v; })*
                $(if let Some(v) = self.$f { s.$f = v; })*
                $(if let Some(v) = self.$c { s.$c = v.0; })*
            }

            /// base が無い時: 全部の役割が書いてあることを確かめて Skin にする。足りない役割は名前を並べて返す。
            fn complete(&self, dark: bool) -> Result<Skin, String> {
                let mut missing: Vec<&str> = Vec::new();
                $(if self.$b.is_none() { missing.push(stringify!($b)); })*
                $(if self.$h.is_none() { missing.push(stringify!($h)); })*
                $(if self.$u.is_none() { missing.push(stringify!($u)); })*
                $(if self.$f.is_none() { missing.push(stringify!($f)); })*
                $(if self.$c.is_none() { missing.push(stringify!($c)); })*
                if !missing.is_empty() {
                    return Err(tf("skin.err_missing", &[("roles", &missing.join(tr("common.list_sep")))]));
                }
                Ok(Skin {
                    dark,
                    touch_mode: false,
                    washi_skin: false,
                    $($b: self.$b.unwrap_or_default(),)*
                    $($h: self.$h.unwrap_or_default(),)*
                    $($u: self.$u.unwrap_or_default(),)*
                    $($f: self.$f.unwrap_or_default(),)*
                    $($c: self.$c.map(|v| v.0).unwrap_or_default(),)*
                })
            }
        }

        /// 役割の名前の一覧（README・試験用）。
        pub const ROLES: &[&str] = &[$(stringify!($b),)* $(stringify!($h),)* $(stringify!($u),)* $(stringify!($f),)* $(stringify!($c),)*];
    };
}

roles! {
    bool: [bevel, title_bar, bevel_double, btn_default_outline, washi, lift],
    choice: [select_style: SelectStyle],
    u8: [rounding, bar_rounding],
    f32: [btn_height, btn_height_mouse, msg_max_width, space_scale, gap_window, pad_window, row_h_list],
    color: [
        bg_base, bg_panel, bg_card, bg_elev, bg_input, bg_user, washi_veil, bg_title, bg_title_end, title_fg,
        border_sub, border_strong, bevel_hi, bevel_lo,
        bevel_outer_hi, bevel_inner_hi, bevel_outer_lo, bevel_inner_lo, outline_color,
        text_main, text_muted, text_faint,
        accent, accent_fg, accent_text, accent_soft,
        st_wait, st_wait_text, st_attn, st_work, st_fail, st_done,
        danger, danger_soft, success, success_soft,
    ]
}

impl Theme {
    /// 書いてある役割で上書きする。旧名（`bevel_hi`・`bevel_lo`・`bg_title`）だけ書いてある時は、
    /// 新しい役割（縁の外・内、タイトルバーの右端）をそこから作る＝今までの利用者のスキンが飛ばされず、見た目も変わらない。
    /// 順は「新しい名前が書いてある＞旧名から作る＞base から受け継ぐ」。
    fn apply(&self, s: &mut Skin) {
        self.apply_roles(s);
        if let Some(v) = self.bevel_hi {
            if self.bevel_outer_hi.is_none() {
                s.bevel_outer_hi = v.0;
            }
            if self.bevel_inner_hi.is_none() {
                s.bevel_inner_hi = v.0;
            }
        }
        if let Some(v) = self.bevel_lo {
            if self.bevel_outer_lo.is_none() {
                s.bevel_outer_lo = v.0;
            }
            if self.bevel_inner_lo.is_none() {
                s.bevel_inner_lo = v.0;
            }
        }
        if let (Some(v), None) = (self.bg_title, self.bg_title_end) {
            s.bg_title_end = v.0;
        }
        // 字に使う主の色は、書いていなければ主の色（accent）と同じ（今までの利用者のスキンはそのまま）
        if let (Some(v), None) = (self.accent, self.accent_text) {
            s.accent_text = v.0;
        }
        // 字に使う「待ち」の色も同じ（書いていなければ st_wait と同じ＝今までのスキンはそのまま）
        if let (Some(v), None) = (self.st_wait, self.st_wait_text) {
            s.st_wait_text = v.0;
        }
    }
}

/// スキンファイル1枚の形。
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSkin {
    /// 鍵（無ければファイル名の `.toml` の前）。
    key: Option<String>,
    /// 設定画面に出す名前（無ければ鍵）。
    label: Option<String>,
    /// 受け継ぐ元のスキンの鍵（無ければ既定）。
    base: Option<String>,
    dark: Option<Theme>,
    light: Option<Theme>,
}

/// 選べる1つのスキン（明暗の両方が出来上がっている）。
#[derive(Clone, Debug)]
pub struct SkinEntry {
    pub id: SkinId,
    pub label: String,
    dark: Skin,
    light: Skin,
}

impl SkinEntry {
    pub fn skin(&self, dark: bool) -> &Skin {
        if dark { &self.dark } else { &self.light }
    }
}

/// 読めなかったスキンファイル。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkippedSkin {
    pub file: String,
    pub reason: String,
}

/// 選べるスキンの一覧（同梱＋読めた物）と、読めなかった物。
#[derive(Clone, Debug)]
pub struct SkinCatalog {
    /// 選べるスキン（設定画面の並び）。
    entries: Vec<SkinEntry>,
    /// 選べないが受け継ぎの元として残すスキン（`HIDDEN_KEYS`）。
    hidden: Vec<SkinEntry>,
    pub skipped: Vec<SkippedSkin>,
}

/// 文字から（まだ受け継ぎを解いていない）スキンファイルを読む。
/// 失敗の理由は1行（「3行目: …」）。
fn parse(text: &str) -> Result<RawSkin, String> {
    toml::from_str::<RawSkin>(text).map_err(|e| {
        let msg = one_line(e.message());
        match e.span() {
            Some(sp) => tf("skin.err_line", &[("n", &(text[..sp.start.min(text.len())].matches('\n').count() + 1).to_string()), ("msg", &msg)]),
            None => msg,
        }
    })
}

/// 改行・続く空白を1つの空白にする（設定画面に1行で出すため）。
fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// ファイル名の最後の拡張子（`.toml`・大文字小文字は問わない）を1回だけ取る。
fn stem_of(name: &str) -> String {
    Path::new(name).file_stem().map_or_else(|| name.to_owned(), |s| s.to_string_lossy().into_owned())
}

/// 数の役割の範囲を確かめる（外れていると、描画が壊れる・押せない・NaN で止まる）。
fn validate(s: &Skin) -> Result<(), String> {
    let theme = if s.dark { "dark" } else { "light" };
    let num = |name: &str, v: f32, min: f32| -> Result<(), String> {
        if !v.is_finite() {
            return Err(tf("skin.err_nan", &[("theme", theme), ("name", name), ("v", &v.to_string())]));
        }
        if v < min {
            return Err(tf("skin.err_small", &[("theme", theme), ("name", name), ("min", &min.to_string()), ("v", &v.to_string())]));
        }
        Ok(())
    };
    // 押せる所の高さは2つの役割: btn_height（旧名＝タッチの高さ）は UI の決まり の 44 以上・btn_height_mouse（マウスの高さ）は 28 以上。
    // 発言の幅は狭すぎると字が読めない
    num("btn_height", s.btn_height, TOUCH_H)?;
    num("btn_height_mouse", s.btn_height_mouse, MIN_MOUSE_H)?;
    num("msg_max_width", s.msg_max_width, MIN_MSG_WIDTH)?;
    // 余白の詰め具合は 0.5〜2 倍・ウィンドウの外と中の余白は 0 以上・一覧の行は押せる行として潰れない高さ
    num("space_scale", s.space_scale, 0.5)?;
    if s.space_scale > 2.0 {
        return Err(tf("skin.err_big", &[("theme", theme), ("v", &s.space_scale.to_string())]));
    }
    num("gap_window", s.gap_window, 0.0)?;
    num("pad_window", s.pad_window, 0.0)?;
    num("row_h_list", s.row_h_list, MIN_MOUSE_H)
}

/// マウスの高さの下限（点）。押せる所として潰れない最小。
const MIN_MOUSE_H: f32 = 28.0;

/// 発言の幅の上限の下限（点）。
const MIN_MSG_WIDTH: f32 = 320.0;

/// base（あれば）に重ねて、明暗の出来上がりを作る。
fn build(raw: &RawSkin, base: Option<&SkinEntry>) -> Result<(Skin, Skin), String> {
    let make = |dark: bool, t: &Option<Theme>| -> Result<Skin, String> {
        match base {
            Some(b) => {
                let mut s = b.skin(dark).clone();
                s.dark = dark;
                if let Some(t) = t {
                    t.apply(&mut s);
                }
                Ok(s)
            }
            None => t.as_ref().ok_or_else(|| tf("skin.err_no_table", &[("theme", if dark { "dark" } else { "light" })]))?.complete(dark).map_err(|e| format!("[{}] {e}", if dark { "dark" } else { "light" })),
        }
    };
    let (mut dark, mut light) = (make(true, &raw.dark)?, make(false, &raw.light)?);
    let washi_skin = dark.washi || light.washi;
    dark.washi_skin = washi_skin;
    light.washi_skin = washi_skin;
    validate(&dark)?;
    validate(&light)?;
    Ok((dark, light))
}

impl SkinCatalog {
    /// 同梱のスキンだけ（試験・起動直後の既定）。
    pub fn builtin() -> Self {
        let mut c = SkinCatalog { entries: Vec::new(), hidden: Vec::new(), skipped: Vec::new() };
        for (file, text) in BUNDLED {
            let raw = parse(text).unwrap_or_else(|e| panic!("同梱のスキン {file} が読めません: {e}"));
            let base = raw.base.as_deref().map(|k| c.find(k).unwrap_or_else(|| panic!("同梱のスキン {file} の base が見つかりません")));
            let (dark, light) = build(&raw, base).unwrap_or_else(|e| panic!("同梱のスキン {file} が組めません: {e}"));
            let key = raw.key.clone().unwrap_or_else(|| stem_of(file));
            let e = SkinEntry { id: SkinId::new(&key), label: raw.label.clone().unwrap_or_default(), dark, light };
            if HIDDEN_KEYS.contains(&key.as_str()) { c.hidden.push(e) } else { c.entries.push(e) }
        }
        // 組み終えてから設定画面の並びへ（組む順は受け継ぎの元が先・見せる順は DISPLAY_ORDER）
        c.entries.sort_by_key(|e| DISPLAY_ORDER.iter().position(|k| *k == e.id.key()).unwrap_or(usize::MAX));
        c
    }

    /// 同梱＋`dir` の `*.toml`（フォルダが無ければ同梱だけ・読めなかった物は `skipped` へ）。
    pub fn load_dir(dir: &Path) -> Self {
        let mut c = Self::builtin();
        let Ok(rd) = std::fs::read_dir(dir) else { return c };
        let mut files: Vec<PathBuf> = rd.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.is_file() && p.extension().is_some_and(|x| x.eq_ignore_ascii_case("toml"))).collect();
        files.sort();
        // 飛ばした物の鍵（ファイル名の前・中の key）。これを base に指した物は「base が読めなかった」と出す
        let mut failed: Vec<String> = Vec::new();
        let mut pending: Vec<(String, RawSkin)> = Vec::new();
        for p in files {
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            match std::fs::read_to_string(&p).map_err(|e| tf("skin.err_read", &[("e", &one_line(&e.to_string()))])).and_then(|t| parse(&t)) {
                Ok(raw) => pending.push((name, raw)),
                Err(reason) => {
                    failed.push(stem_of(&name));
                    c.skipped.push(SkippedSkin { file: name, reason });
                }
            }
        }
        // 受け継ぎの元が先に出来上がっている物から順に組む（ファイル同士の受け継ぎも通す・元が無い／ぐるぐる回る物は飛ばす）
        loop {
            let before = pending.len();
            let mut rest = Vec::new();
            for (name, raw) in pending {
                let base_key = raw.base.clone().unwrap_or_else(|| INHERIT_KEY.to_owned());
                let Some(base) = c.find(&base_key) else {
                    rest.push((name, raw));
                    continue;
                };
                let key = raw.key.clone().unwrap_or_else(|| stem_of(&name));
                let reason = if key.trim().is_empty() {
                    Some(tr("skin.err_empty_key").to_owned())
                } else if c.find(&key).is_some() {
                    Some(tf("skin.err_dup_key", &[("key", &key)]))
                } else {
                    match build(&raw, Some(base)) {
                        Ok((dark, light)) => {
                            let label = raw.label.clone().filter(|l| !l.trim().is_empty()).unwrap_or_else(|| key.clone());
                            c.entries.push(SkinEntry { id: SkinId::new(&key), label, dark, light });
                            None
                        }
                        Err(reason) => Some(reason),
                    }
                };
                if let Some(reason) = reason {
                    failed.push(stem_of(&name));
                    failed.push(key);
                    c.skipped.push(SkippedSkin { file: name, reason });
                }
            }
            pending = rest;
            if pending.is_empty() || pending.len() == before {
                break;
            }
            // 今回飛ばした物を base にしている物は、次の回で「base が読めなかった」になる（下で拾う）
        }
        for (name, raw) in pending {
            let b = raw.base.unwrap_or_default();
            let reason = if failed.contains(&b) {
                tf("skin.err_base_failed", &[("b", &b)])
            } else {
                tf("skin.err_base_missing", &[("b", &b)])
            };
            c.skipped.push(SkippedSkin { file: name, reason });
        }
        c
    }

    /// 受け継ぎの元・同じ鍵の確かめ・描画の引きに使う（選べない同梱も含む）。
    fn find(&self, key: &str) -> Option<&SkinEntry> {
        self.entries.iter().chain(&self.hidden).find(|e| e.id.key() == key)
    }

    /// 選べるスキン（同梱が先・足した物は後ろ。クラシック暖色は含まない）。
    pub fn entries(&self) -> &[SkinEntry] {
        &self.entries
    }

    pub fn labels(&self) -> Vec<&str> {
        self.entries.iter().map(|e| e.label.as_str()).collect()
    }

    /// 鍵からスキンの番号。知らない鍵は None。
    pub fn position(&self, id: &SkinId) -> Option<usize> {
        self.entries.iter().position(|e| e.id == *id)
    }

    /// 鍵から id へ。知らない鍵は既定。
    /// 選べない鍵（クラシック暖色）も既定になる。
    pub fn resolve(&self, key: &str) -> SkinId {
        self.entries.iter().find(|e| e.id.key() == key).map(|e| e.id.clone()).unwrap_or_default()
    }

    /// 次のスキン（一覧の最後の次は最初）。
    pub fn next(&self, id: &SkinId) -> SkinId {
        let i = self.position(id).map_or(0, |i| (i + 1) % self.entries.len());
        self.entries[i].id.clone()
    }

    /// スキンと明暗に合う描画定数の組。知らない鍵は既定のスキン。
    pub fn get(&self, id: &SkinId, dark: bool) -> Skin {
        self.find(id.key()).or_else(|| self.find(DEFAULT_KEY)).expect("既定のスキンは同梱").skin(dark).clone()
    }
}

impl Default for SkinCatalog {
    fn default() -> Self {
        Self::builtin()
    }
}

/// 足したスキンの置き場（自分用は `<置き場>\skins`・置き場は `consts::data_dir`）。分からなければ None。
pub fn default_dir() -> Option<PathBuf> {
    crate::consts::data_dir().map(|d| d.join("skins"))
}

#[cfg(test)]
mod tests {
    use super::*;

    // 作り替え前の skin.rs に直書きだった値（順は colors の並び）。
    // 段 B（見た目の順13）で、読みにくかった役割だけ値を直した（それ以外は作り替え前のまま）:
    //  - text_faint（薄い字）を地に対して 4.5:1 以上に: 暖色の暗い #847D72→#9A9285・暖色の明るい #8A8275→#716A5F・原色の暗い #8E939E→#9AA0AB・原色の明るい #75726B→#5F5C56
    //    （st_done＝済みの灰の印は「状態の色は今の役割のまま」なので動かさない＝下の表では st_done の列が text_faint と違う）
    //  - accent を塗りに使う所（送信ボタン・未読の丸薬・スイッチ）の字を 4.5:1 以上に: 暖色の明るい accent #C45E3B→#B4532F（白字 4.98:1）。
    //    暗い画面は朱・青を字や線に使う面が多いので accent は動かさず、塗りの上の字 accent_fg を暗い色に（暖色の暗い #1B1A18・原色の暗い #101214）
    const OLD: &[(&str, bool, [u32; 27])] = &[
        ("classic_warm", true, [0x1E1D1B, 0x252320, 0x2C2925, 0x35322D, 0x191816, 0x332D25, 0x4A3C31, 0xFFFFFF, 0x3E3A34, 0x645D53, 0x585147, 0x12110F, 0xF0ECE4, 0xB0A89B, 0x9A9285, 0xD97757, 0x1B1A18, 0x442E26, 0xE5A039, 0x76A9E0, 0x6EB87D, 0xE06C6C, 0x847D72, 0xE06C6C, 0x3E2626, 0x6EB87D, 0x253629]),
        ("classic_warm", false, [0xFAF8F5, 0xF4F1EA, 0xFFFFFF, 0xEBE6DC, 0xFFFFFF, 0xF3EDE4, 0x5A4A3E, 0xFFFFFF, 0xD8D1C5, 0xA89E8E, 0xFFFFFF, 0xB8AFA2, 0x23201C, 0x5C554B, 0x716A5F, 0xB4532F, 0xFFFFFF, 0xF4DFD5, 0xB86C0B, 0x2B6CB0, 0x2F855A, 0xC53030, 0x8A8275, 0xC53030, 0xFCE8E8, 0x2F855A, 0xE6F4EC]),
        ("classic_retro", true, [0x2B2C30, 0x2B2C30, 0x2B2C30, 0x2B2C30, 0x0E0E10, 0x383A40, 0x000080, 0xFFFFFF, 0x4A4C55, 0x7C7F8A, 0x7C7F8A, 0x0A0A0C, 0xC8C8CC, 0xB0B0B8, 0xA4A4AC, 0x7FB0FF, 0x101214, 0x42444D, 0xE8B04A, 0x7FB0FF, 0x6FCF8A, 0xFF7B7B, 0x9A9AA4, 0xFF7B7B, 0x2B2C30, 0x6FCF8A, 0x2B2C30]),
        ("classic_retro", false, [0xC0C0C0, 0xC0C0C0, 0xC0C0C0, 0xC0C0C0, 0xFFFFFF, 0xDFDFDF, 0x000080, 0xFFFFFF, 0x808080, 0x404040, 0xFFFFFF, 0x0A0A0A, 0x000000, 0x404040, 0x4D4D4D, 0x000080, 0xFFFFFF, 0xDFDFDF, 0x6A4600, 0x0000FF, 0x005800, 0xA00000, 0x4D4D4D, 0xA00000, 0xC0C0C0, 0x005800, 0xC0C0C0]),
    ];

    fn colors(s: &Skin) -> [Color32; 27] {
        [
            s.bg_base, s.bg_panel, s.bg_card, s.bg_elev, s.bg_input, s.bg_user, s.bg_title, s.title_fg,
            s.border_sub, s.border_strong, s.bevel_hi, s.bevel_lo,
            s.text_main, s.text_muted, s.text_faint,
            s.accent, s.accent_fg, s.accent_soft,
            s.st_wait, s.st_attn, s.st_work, s.st_fail, s.st_done,
            s.danger, s.danger_soft, s.success, s.success_soft,
        ]
    }

    fn hex(v: u32) -> Color32 {
        Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
    }

    #[test]
    fn bundled_skins_have_exactly_the_old_values() {
        let cat = SkinCatalog::builtin();
        for (key, dark, expect) in OLD {
            // flat_warm は色が classic_warm と同じ（形だけ違う）
            for k in if *key == "classic_warm" { vec!["classic_warm", "flat_warm"] } else { vec![*key] } {
                let s = cat.get(&SkinId::new(k), *dark);
                let want: Vec<Color32> = expect.iter().map(|v| hex(*v)).collect();
                assert_eq!(colors(&s).to_vec(), want, "{k} dark={dark}");
                assert_eq!(s.dark, *dark);
                // 押せる所の高さは2つの役割: btn_height（旧名＝タッチ）44 と btn_height_mouse（マウス）34
                assert_eq!((s.btn_height, s.btn_height_mouse, s.msg_max_width), (44.0, 34.0, 720.0), "{k}");
                let flat = k == "flat_warm";
                // 角の丸み: 暖色は 2・フラット暖色は 8（バーは 2）・クラシック原色（98）は 0
                let (round, bar) = if k == "classic_retro" { (0, 0) } else { (if flat { 8 } else { 2 }, 2) };
                // タイトルバーは 98（classic_retro）だけ（暖色・フラットは今まで描いていない＝役割を title_style に分けた時に false へそろえた）
                assert_eq!((s.bevel, s.title_bar, s.rounding, s.bar_rounding), (!flat, k == "classic_retro", round, bar), "{k} dark={dark}");
            }
        }
    }

    /// WCAG の相対輝度から出すコントラスト比。
    fn contrast(a: Color32, b: Color32) -> f32 {
        let lum = |c: Color32| {
            let f = |v: u8| {
                let v = v as f32 / 255.0;
                if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
        };
        let (la, lb) = (lum(a), lum(b));
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }

    #[test]
    fn faint_text_and_text_on_accent_fills_meet_4_5_to_1_in_every_bundled_skin() {
        // 順13: 薄い字（text_faint）は、字が乗る3つの地（会話・パネル・カード）に対して 4.5:1 以上・
        // 朱（accent）で塗る所の字（accent_fg）は accent に対して 4.5:1 以上
        let cat = SkinCatalog::builtin();
        for e in cat.entries() {
            for dark in [true, false] {
                let s = e.skin(dark);
                for (name, bg) in [("bg_base", s.bg_base), ("bg_panel", s.bg_panel), ("bg_card", s.bg_card)] {
                    let c = contrast(s.text_faint, bg);
                    assert!(c >= 4.5, "{} dark={dark}: text_faint が {name} に対して {c:.2}:1", e.id.key());
                }
                let c = contrast(s.accent_fg, s.accent);
                assert!(c >= 4.5, "{} dark={dark}: accent_fg が accent に対して {c:.2}:1", e.id.key());
            }
        }
    }

    /// コンテキストに使う色（丸・「詳細」の棒・ステータスバー: ふつうの藍・黄・赤・推定の灰）は、描く地（丸のボタンの地と開いている時の地・
    /// カード・棒の溝・ステータスバー）のどれに対しても 3:1 以上。全部の見た目・明暗。
    #[test]
    fn every_context_color_meets_3_to_1_on_every_ground_it_is_drawn_on() {
        use crate::ui::skin::{UsageLevel, contrast};
        let cat = SkinCatalog::builtin();
        let mut bad = Vec::new();
        // 同梱の全部（一覧から隠した classic_warm も）
        for id in [SkinId::Washi, SkinId::FlatWarm, SkinId::RetroWindow, SkinId::ClassicRetro, SkinId::ClassicWarm] {
            for dark in [false, true] {
                let s = cat.get(&id, dark);
                let colors = [("normal", s.context_color(UsageLevel::Normal)), ("warn", s.context_color(UsageLevel::Warn)), ("full", s.context_color(UsageLevel::Full)), ("estimate", s.text_muted), ("estimate_bar", s.text_faint)];
                let grounds = [("bg_base", s.bg_base), ("bg_panel", s.bg_panel), ("bg_card", s.bg_card), ("bg_elev", s.bg_elev), ("bg_input", s.bg_input), ("accent_soft", s.bg_panel.blend(s.accent_soft)), ("track", s.progress_track_color())];
                for (color_name, color) in colors {
                    let low = grounds.iter().map(|(name, bg)| (contrast(color, *bg), name)).filter(|(c, _)| *c < 3.0).min_by(|a, b| a.0.total_cmp(&b.0));
                    if let Some((c, name)) = low {
                        bad.push(format!("{} dark={dark} {color_name} {color:?}: {c:.2} on {name}", id.key()));
                    }
                }
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }

    /// 同梱の見た目の藍の実際の値（明るい地は全部 `#165E83`・暗い地は `#3E80A3` を足りない分だけ明るくした物＝スマホも同じ値）。
    #[test]
    fn the_context_blue_values_of_the_bundled_looks() {
        use crate::ui::skin::UsageLevel;
        let cat = SkinCatalog::builtin();
        let hex = |id: &SkinId, dark| {
            let c = cat.get(id, dark).context_color(UsageLevel::Normal);
            format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())
        };
        let ids = [SkinId::Washi, SkinId::FlatWarm, SkinId::RetroWindow, SkinId::ClassicRetro, SkinId::ClassicWarm];
        assert_eq!(ids.each_ref().map(|i| hex(i, false)), [0; 5].map(|_| "#165E83".to_owned()));
        assert_eq!(ids.each_ref().map(|i| hex(i, true)), ["#3E80A3", "#3F83A6", "#4690B7", "#5097BD", "#3F83A6"].map(str::to_owned));
    }

    #[test]
    fn usage_levels_switch_at_80_and_95_percent() {
        use crate::ui::skin::{usage_level, UsageLevel};
        for (p, l) in [(0.0, UsageLevel::Normal), (79.9, UsageLevel::Normal), (80.0, UsageLevel::Warn), (94.9, UsageLevel::Warn), (95.0, UsageLevel::Full), (100.0, UsageLevel::Full), (130.0, UsageLevel::Full)] {
            assert_eq!(usage_level(p), l, "{p}%");
        }
    }

    #[test]
    fn usage_fill_is_proportional_has_a_3_point_floor_and_is_empty_only_at_zero() {
        use crate::ui::skin::{usage_fill_px, USAGE_FILL_MIN};
        let w = 100.0;
        assert_eq!(usage_fill_px(0.0, w), 0.0, "0% は塗らない");
        assert_eq!(usage_fill_px(-5.0, w), 0.0);
        assert_eq!(usage_fill_px(f32::NAN, w), 0.0);
        assert_eq!(usage_fill_px(0.5, w), USAGE_FILL_MIN, "0% 以外は最小幅");
        assert_eq!(usage_fill_px(2.0, w), USAGE_FILL_MIN);
        assert_eq!(usage_fill_px(4.0, w), 4.0);
        assert_eq!(usage_fill_px(61.0, w), 61.0);
        assert_eq!(usage_fill_px(100.0, w), 100.0, "100% は全幅");
        assert_eq!(usage_fill_px(180.0, w), 100.0, "100% を超えても全幅");
        assert_eq!(usage_fill_px(50.0, 2.0), 2.0, "最小幅が全幅を超えるなら全幅");
        assert_eq!(usage_fill_px(1.0, 2.0), 2.0, "最小幅も全幅を超えない");
        assert_eq!(usage_fill_px(50.0, 0.0), 0.0);
    }

    #[test]
    fn usage_bar_colors_follow_the_levels_and_stay_light_enough_to_read_in_every_skin() {
        use crate::ui::skin::{UsageLevel, USAGE_HOVER_UP};
        let cat = SkinCatalog::builtin();
        for e in cat.entries() {
            for dark in [true, false] {
                let s = e.skin(dark);
                let k = format!("{} dark={dark}", e.id.key());
                assert_eq!(s.usage_level_color(UsageLevel::Normal), s.accent, "{k}");
                assert_eq!(s.usage_level_color(UsageLevel::Warn), s.st_wait, "{k}");
                assert_eq!(s.usage_level_color(UsageLevel::Full), s.st_fail, "{k}");
                for level in [UsageLevel::Normal, UsageLevel::Warn, UsageLevel::Full] {
                    let a = s.usage_fill_alpha(level);
                    // 塗りの不透明度は 35% 以下（乗せて +7% した時も 45% 以下＝`usage_chip` の上限）
                    assert!(a > 0.0 && a <= 0.35, "{k} {level:?}: {a}");
                    // 地（凹み）に塗りを重ねた色の上でも、字が 4.5:1 以上
                    let base = s.usage_level_color(level);
                    let mix = |bg: u8, fg: u8, a: f32| (bg as f32 * (1.0 - a) + fg as f32 * a).round() as u8;
                    for hover in [0.0, USAGE_HOVER_UP] {
                        let a = (a + hover).min(0.45);
                        let under = Color32::from_rgb(mix(s.bg_input.r(), base.r(), a), mix(s.bg_input.g(), base.g(), a), mix(s.bg_input.b(), base.b(), a));
                        let c = contrast(s.text_main, under);
                        assert!(c >= 4.5, "{k} {level:?} hover={hover}: text_main が塗りの上で {c:.2}:1");
                    }
                }
                // 和紙は通常の塗りが薄め（地の風合いを残す）
                if s.washi {
                    assert!(s.usage_fill_alpha(UsageLevel::Normal) <= 0.18, "{k}");
                }
            }
        }
    }

    #[test]
    fn mouse_and_touch_heights_are_two_roles_and_the_old_name_keeps_its_44_floor() {
        let d = tmp_dir("heights");
        let w = |n: &str, t: &str| std::fs::write(d.join(n), t).unwrap();
        w("a_mouse_ok.toml", "[dark]\nbtn_height_mouse = 30\n");
        w("b_mouse_small.toml", "[dark]\nbtn_height_mouse = 20\n");
        w("c_touch_43.toml", "[dark]\nbtn_height = 43\n");
        w("d_mouse_nan.toml", "[dark]\nbtn_height_mouse = nan\n");
        let cat = SkinCatalog::load_dir(&d);
        let skipped: Vec<&str> = cat.skipped.iter().map(|s| s.file.as_str()).collect();
        assert_eq!(skipped, ["b_mouse_small.toml", "c_touch_43.toml", "d_mouse_nan.toml"], "{:?}", cat.skipped);
        assert_eq!(cat.get(&SkinId::new("a_mouse_ok"), true).btn_height_mouse, 30.0);
        // 書かない側は base のまま（旧名だけの利用者のスキンも飛ばされない）
        assert_eq!(cat.get(&SkinId::new("a_mouse_ok"), false).btn_height_mouse, 34.0);
        // 使う高さは「タッチを見つけたか」で切り替わる（skin.hit()）
        let mut s = cat.get(&SkinId::new("a_mouse_ok"), true);
        assert_eq!(s.hit(), 30.0);
        s.touch_mode = true;
        assert_eq!(s.hit(), 44.0);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn bundled_skins_new_roles_equal_what_the_old_names_drew() {
        // 段 E1: 役割を足しただけで見た目は変わらない（二重の縁・タイトルの横グラデーション・主のボタンの外枠は全部「無し」）
        // （クラシック原色 98 は段 E2 で二重の縁・タイトルのグラデーション・主のボタンの外枠を使う・レトロウィンドウは自分の色の組＝この表から外し、下の試験で見る）
        let cat = SkinCatalog::builtin();
        for e in cat.entries().iter().filter(|e| !matches!(e.id.key(), "classic_retro" | "retro_window")) {
            for dark in [true, false] {
                let s = e.skin(dark);
                let k = format!("{} dark={dark}", e.id.key());
                assert!(!s.bevel_double && !s.btn_default_outline, "{k}");
                assert_eq!((s.bevel_outer_hi, s.bevel_inner_hi), (s.bevel_hi, s.bevel_hi), "{k}");
                assert_eq!((s.bevel_outer_lo, s.bevel_inner_lo), (s.bevel_lo, s.bevel_lo), "{k}");
                assert_eq!(s.bg_title_end, s.bg_title, "{k}");
                assert_eq!(s.outline_color, Color32::BLACK, "{k}");
            }
        }
    }

    fn retro(dark: bool) -> Skin {
        SkinCatalog::builtin().get(&SkinId::ClassicRetro, dark)
    }

    #[test]
    fn retro_light_is_the_windows_98_css_values() {
        // 段 E2: 明るい画面は 98.css（MIT）の値
        let s = retro(false);
        assert!(s.bevel && s.bevel_double && s.btn_default_outline && s.title_bar, "二重の縁・主のボタンの外枠");
        assert_eq!((s.rounding, s.bar_rounding), (0, 0), "角の丸みは 0");
        for face in [s.bg_base, s.bg_panel, s.bg_card, s.bg_elev] {
            assert_eq!(face, hex(0xC0C0C0), "地は #C0C0C0");
        }
        assert_eq!(s.bg_input, hex(0xFFFFFF), "入力欄・一覧・会話の箱は白地");
        // 浮き＝外 左上 #FFFFFF／右下 #0A0A0A・内 左上 #DFDFDF／右下 #808080
        assert_eq!((s.bevel_outer_hi, s.bevel_outer_lo, s.bevel_inner_hi, s.bevel_inner_lo), (hex(0xFFFFFF), hex(0x0A0A0A), hex(0xDFDFDF), hex(0x808080)));
        // タイトルバー #000080→#1084D0・白字。選んだ行も #000080 地に白字（タイトルバーの左端と同じ色）
        assert_eq!((s.bg_title, s.bg_title_end, s.title_fg), (hex(0x000080), hex(0x1084D0), hex(0xFFFFFF)));
        assert!(s.title_is_gradient());
        assert_eq!((s.select_bg(), s.select_fg()), (hex(0x000080), hex(0xFFFFFF)));
        // 字 #000000・補足 #404040（灰の上で 5.7:1）・主のボタンの外枠は黒
        assert_eq!((s.text_main, s.text_muted, s.outline_color), (hex(0x000000), hex(0x404040), hex(0x000000)));
        assert!(contrast(s.text_muted, s.bg_panel) >= 5.69, "補足の #404040 は灰の上で 5.7:1");
        // 色の数を絞る（灰・白・濃紺・黒と状態の色だけ）: 暖色のベージュ・朱は無い
        for c in [s.bg_user, s.accent_soft, s.border_sub, s.border_strong] {
            assert!(c.r() == c.g() && c.g() == c.b() || c == hex(0x000080), "灰・白・黒・濃紺だけ: {c:?}");
        }
    }

    #[test]
    fn retro_dark_is_a_dark_grey_ground_with_the_double_edge() {
        let s = retro(true);
        assert!(s.bevel && s.bevel_double && s.btn_default_outline);
        assert_eq!((s.rounding, s.bar_rounding), (0, 0));
        assert_eq!(s.bg_base, hex(0x2B2C30), "暗い灰の地");
        assert_eq!(s.bg_input, hex(0x0E0E10), "入力欄・一覧・会話の箱は黒地");
        assert_eq!((s.bevel_outer_hi, s.bevel_outer_lo), (hex(0x7C7F8A), hex(0x0A0A0C)), "二重の縁は 明・暗");
        assert_eq!((s.bg_title, s.bg_title_end, s.title_fg), (hex(0x000080), hex(0x0B5F9E), hex(0xFFFFFF)), "タイトルは #000080→#0B5F9E");
        assert_eq!((s.select_bg(), s.select_fg()), (hex(0x000080), hex(0xFFFFFF)), "選んだ行は #000080 地に白字");
    }

    #[test]
    fn win98_skins_meet_4_5_to_1_for_every_text_pair_and_3_to_1_for_outlines() {
        for dark in [true, false] {
            let s = retro(dark);
            let k = if dark { "暗い" } else { "明るい" };
            let faces = [("bg_base", s.bg_base), ("bg_panel", s.bg_panel), ("bg_card", s.bg_card), ("bg_elev", s.bg_elev), ("bg_input", s.bg_input), ("bg_user", s.bg_user)];
            let ok = |what: &str, fg: Color32, bg: Color32, min: f32| {
                let c = contrast(fg, bg);
                assert!(c >= min, "{k}: {what} {c:.2}:1（{min}:1 に届かない）");
            };
            // 字: 本文・補足・薄い字は、字が乗る全部の地（会話・パネル・カード・ボタンの面・入力欄・自分の発言）で 4.5:1
            for (tn, t) in [("text_main", s.text_main), ("text_muted", s.text_muted), ("text_faint", s.text_faint)] {
                for (fname, f) in faces {
                    ok(&format!("{tn} が {fname} に"), t, f, 4.5);
                }
            }
            // 状態の色・アクセントの字: ステータスバー（panel）・カード・ボタンの面・一覧と会話の箱（input）で 4.5:1。リンクは自分の発言の上にも出る
            for (cn, c) in [("accent", s.accent), ("st_wait", s.st_wait), ("st_attn", s.st_attn), ("st_work", s.st_work), ("st_fail", s.st_fail), ("st_done", s.st_done), ("danger", s.danger), ("success", s.success)] {
                for (fname, f) in [("bg_panel", s.bg_panel), ("bg_card", s.bg_card), ("bg_elev", s.bg_elev), ("bg_input", s.bg_input)] {
                    ok(&format!("{cn} が {fname} に"), c, f, 4.5);
                }
            }
            ok("accent が bg_user に", s.accent, s.bg_user, 4.5);
            ok("accent_fg が accent に", s.accent_fg, s.accent, 4.5);
            ok("danger が danger_soft に", s.danger, s.danger_soft, 4.5);
            ok("success が success_soft に", s.success, s.success_soft, 4.5);
            // タイトル・選んだ行の字は白: タイトルの左端（#000080）と選んだ行は 4.5:1・右端（グラデーションの先）は大きい太字（見出し 20pt）の 3:1
            ok("title_fg が bg_title に", s.title_fg, s.bg_title, 4.5);
            ok("title_fg が bg_title_end に（大きい太字）", s.title_fg, s.bg_title_end, 3.0);
            ok("選んだ行の字が地に", s.select_fg(), s.select_bg(), 4.5);
            // 輪郭 3.0:1: ボタン・カードの縁（明か暗のどちらか）が面に・入力欄の縁がその白地（黒地）に・強い線・主のボタンの外枠・選んだ行の輪郭・フォーカスの輪（accent）が地に
            for (fname, f) in [("bg_panel", s.bg_panel), ("bg_card", s.bg_card), ("bg_elev", s.bg_elev)] {
                let edge = contrast(s.bevel_outer_hi, f).max(contrast(s.bevel_outer_lo, f));
                assert!(edge >= 3.0, "{k}: 縁が {fname} に {edge:.2}:1");
                ok(&format!("border_strong が {fname} に"), s.border_strong, f, 3.0);
                ok(&format!("outline_color（主のボタンの外枠）が {fname} に"), s.outline_color, f, 3.0);
                ok(&format!("accent（焦点の輪）が {fname} に"), s.accent, f, 3.0);
            }
            let field = contrast(s.bevel_outer_hi, s.bg_input).max(contrast(s.bevel_outer_lo, s.bg_input));
            assert!(field >= 3.0, "{k}: 入力欄の縁が箱に {field:.2}:1");
            ok("選んだ行の輪郭（outline_color）が箱に", s.outline_color, s.bg_input, 3.0);
        }
    }

    #[test]
    fn old_role_names_make_the_new_ones_and_the_new_names_win() {
        let d = tmp_dir("compat");
        let w = |n: &str, t: &str| std::fs::write(d.join(n), t).unwrap();
        // 旧名だけ（今までの利用者のスキン）: 新しい役割はそこから作る
        w("a_old.toml", "[dark]\nbevel_hi = \"#112233\"\nbevel_lo = \"#445566\"\nbg_title = \"#778899\"\n");
        // 新しい名前が書いてあればそちらが勝つ（書いていない方だけ旧名から）
        w("b_mixed.toml", "[dark]\nbevel_hi = \"#112233\"\nbevel_outer_hi = \"#AABBCC\"\nbg_title = \"#778899\"\nbg_title_end = \"#001122\"\n");
        // 新しい名前だけ: 旧名は base のまま・もう一方の新しい名前も base のまま
        w("c_new_only.toml", "[light]\nbevel_inner_lo = \"#010203\"\n");
        // 何も書かない側は base のまま
        w("d_none.toml", "[dark]\naccent = \"#000001\"\n");
        // 受け継ぎの先でも、作られた値が受け継がれる
        w("e_child.toml", "base = \"a_old\"\n[dark]\naccent = \"#000002\"\n");
        let cat = SkinCatalog::load_dir(&d);
        assert!(cat.skipped.is_empty(), "{:?}", cat.skipped);
        let a = cat.get(&SkinId::new("a_old"), true);
        assert_eq!((a.bevel_hi, a.bevel_lo), (hex(0x112233), hex(0x445566)));
        assert_eq!((a.bevel_outer_hi, a.bevel_inner_hi), (hex(0x112233), hex(0x112233)));
        assert_eq!((a.bevel_outer_lo, a.bevel_inner_lo), (hex(0x445566), hex(0x445566)));
        assert_eq!((a.bg_title, a.bg_title_end), (hex(0x778899), hex(0x778899)));
        // 明るい側は何も書いていない＝既定のまま
        let al = cat.get(&SkinId::new("a_old"), false);
        assert_eq!((al.bevel_outer_hi, al.bevel_inner_hi, al.bg_title_end), (hex(0xFFFFFF), hex(0xFFFFFF), hex(0x5A4A3E)));
        let b = cat.get(&SkinId::new("b_mixed"), true);
        assert_eq!((b.bevel_outer_hi, b.bevel_inner_hi), (hex(0xAABBCC), hex(0x112233)));
        assert_eq!((b.bg_title, b.bg_title_end), (hex(0x778899), hex(0x001122)));
        let c = cat.get(&SkinId::new("c_new_only"), false);
        assert_eq!((c.bevel_inner_lo, c.bevel_lo, c.bevel_outer_lo), (hex(0x010203), hex(0xB8AFA2), hex(0xB8AFA2)));
        let dd = cat.get(&SkinId::new("d_none"), true);
        assert_eq!((dd.bevel_outer_hi, dd.bevel_inner_hi, dd.bg_title_end), (hex(0x585147), hex(0x585147), hex(0x4A3C31)));
        let e = cat.get(&SkinId::new("e_child"), true);
        assert_eq!((e.bevel_outer_hi, e.bevel_inner_lo, e.bg_title_end), (hex(0x112233), hex(0x445566), hex(0x778899)));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn new_roles_can_be_set_by_a_user_skin_and_need_the_right_types() {
        let d = tmp_dir("newroles");
        let w = |n: &str, t: &str| std::fs::write(d.join(n), t).unwrap();
        w("a_ok.toml", "[dark]\nbevel_double = true\nbtn_default_outline = true\noutline_color = \"#010101\"\n");
        w("b_bad.toml", "[dark]\nbevel_double = \"yes\"\n");
        let cat = SkinCatalog::load_dir(&d);
        let a = cat.get(&SkinId::new("a_ok"), true);
        assert!(a.bevel_double && a.btn_default_outline);
        assert_eq!(a.outline_color, hex(0x010101));
        assert_eq!(cat.skipped.len(), 1);
        assert_eq!(cat.skipped[0].file, "b_bad.toml");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn builtin_catalog_order_labels_and_keys() {
        let cat = SkinCatalog::builtin();
        // 和紙・フラット暖色・レトロ（ウィンドウ風）・クラシック原色 98（クラシック暖色は選べる一覧から外した＝受け継ぎの元としては残る）
        assert_eq!(cat.labels(), ["和紙", "フラット暖色", "レトロ（ウィンドウ風）", "クラシック原色 98"]);
        let keys: Vec<&str> = cat.entries().iter().map(|e| e.id.key()).collect();
        assert_eq!(keys, ["washi", "flat_warm", "retro_window", "classic_retro"]);
        assert!(cat.skipped.is_empty());
        assert_eq!(cat.resolve("flat_warm"), SkinId::FlatWarm);
        assert_eq!(cat.resolve("retro_window"), SkinId::RetroWindow, "今選んでいるスキンは替わらない");
        assert_eq!(cat.resolve("classic_retro"), SkinId::ClassicRetro);
        assert_eq!(cat.resolve("nothing_like_this"), SkinId::Washi);
        // 前にクラシック暖色を選んでいた人は既定（和紙）になる
        assert_eq!(cat.resolve("classic_warm"), SkinId::Washi);
        assert!(cat.position(&SkinId::ClassicWarm).is_none());
        assert_eq!(cat.next(&SkinId::Washi), SkinId::FlatWarm);
        assert_eq!(cat.next(&SkinId::FlatWarm), SkinId::RetroWindow);
        assert_eq!(cat.next(&SkinId::RetroWindow), SkinId::ClassicRetro);
        assert_eq!(cat.next(&SkinId::ClassicRetro), SkinId::Washi);
    }

    #[test]
    fn washi_is_the_phone_palette_with_a_paper_ground_only_on_the_light_side() {
        let cat = SkinCatalog::builtin();
        let (l, d) = (cat.get(&SkinId::Washi, false), cat.get(&SkinId::Washi, true));
        // 明るい画面だけ和紙の画像を敷く・暗い画面は地の色を塗るだけ（スマホと同じ）。ほかのスキンは敷かない
        assert!(l.washi && !d.washi);
        for k in [SkinId::ClassicWarm, SkinId::ClassicRetro, SkinId::FlatWarm, SkinId::RetroWindow] {
            assert!(!cat.get(&k, false).washi && !cat.get(&k, true).washi, "{}", k.key());
        }
        // 色はスマホの「和紙（標準）」（UD すっきり）の組
        assert_eq!((l.bg_base, l.bg_card, l.text_main, l.accent, l.accent_text), (hex(0xF3EFE7), hex(0xFBF8F2), hex(0x222226), hex(0xB4472F), hex(0x8F3522)));
        assert_eq!((d.bg_base, d.bg_card, d.text_main, d.accent, d.accent_text), (hex(0x121315), hex(0x1E2025), hex(0xF3F1ED), hex(0xB8503A), hex(0xEE8A6F)));
        // 形はフラット（縁なし・タイトルバーなし・丸み）
        assert!(!l.bevel && !l.title_bar && !d.bevel && !d.title_bar && l.rounding == 8);
        // 地の枠は和紙の間だけ塗らない（画像が見える）・窪み・カードは塗る
        assert_eq!(l.ground_fill(l.bg_base), l.washi_veil);
        // ベールは無い（完全に透明）＝スマホと同じ濃さで画像がそのまま見える
        assert_eq!(l.washi_veil, Color32::TRANSPARENT);
        assert_eq!(l.ground_fill(l.bg_card), l.bg_card);
        // 薄い影で浮かせ・押すと沈む形（lift）は和紙だけ（暗い画面にも）
        assert!(l.lift && d.lift);
        for k in [SkinId::ClassicWarm, SkinId::ClassicRetro, SkinId::FlatWarm, SkinId::RetroWindow] {
            assert!(!cat.get(&k, false).lift && !cat.get(&k, true).lift, "{}", k.key());
            assert_eq!(cat.get(&k, false).lift_shadow(), eframe::egui::Shadow::NONE);
        }
        assert_ne!(l.lift_shadow(), eframe::egui::Shadow::NONE);
        assert_eq!((l.lift_sink(true), l.lift_sink(false), cat.get(&SkinId::FlatWarm, false).lift_sink(true)), (1.0, 0.0, 0.0));
        assert_eq!(d.ground_fill(d.bg_base), d.bg_base);
        // 画像は exe に入っていて読める（780×780）
        let img = image::load_from_memory(super::super::window::WASHI_BYTES).expect("washi.jpg");
        assert_eq!((img.width(), img.height()), (780, 780));
    }

    /// 画像の一番暗い所の色（実物の `washi.jpg` から）。1 点（画像では 3 px 四角）の平均で測る＝1 画素だけの暗い粒（輝度 176 まで落ちるが字の太さに満たない）で字の色を決めない。
    /// ベールは無い（和紙は画像そのまま・スマホと同じ濃さ）ので、地の色は画像の素のまま。
    fn darkest_paper() -> Color32 {
        let img = image::load_from_memory(super::super::window::WASHI_BYTES).unwrap().into_rgb8();
        let (w, h) = (img.width() as i32, img.height() as i32);
        let lum = |m: [f32; 3]| 0.2126 * m[0] + 0.7152 * m[1] + 0.0722 * m[2];
        let mut best: Option<[f32; 3]> = None;
        for y in 1..h - 1 {
            for x in 1..w - 1 {
                let mut m = [0.0f32; 3];
                for (dx, dy) in (-1..=1).flat_map(|a| (-1..=1).map(move |b| (a, b))) {
                    let p = img.get_pixel((x + dx) as u32, (y + dy) as u32);
                    for i in 0..3 {
                        m[i] += p[i] as f32 / 9.0;
                    }
                }
                if best.is_none_or(|b| lum(m) < lum(b)) {
                    best = Some(m);
                }
            }
        }
        let b = best.unwrap();
        Color32::from_rgb(b[0].round() as u8, b[1].round() as u8, b[2].round() as u8)
    }

    #[test]
    fn washi_text_stays_readable_on_the_darkest_paper() {
        // 明るい和紙: 地の枠は画像そのまま（ベールなし・スマホと同じ濃さ）。画像の一番暗い点の上でも、地に直に載る字は 4.5:1・枠は 3.0:1 以上
        let s = SkinCatalog::builtin().get(&SkinId::Washi, false);
        let g = darkest_paper();
        for (name, c) in [
            ("text_main", s.text_main), ("text_muted", s.text_muted), ("text_faint", s.text_faint), ("accent_text", s.accent_text),
            ("st_wait_text", s.st_wait_text), ("st_attn", s.st_attn), ("st_work", s.st_work), ("st_fail", s.st_fail), ("danger", s.danger), ("success", s.success),
        ] {
            assert!(contrast(c, g) >= 4.5, "{name} {c:?} on {g:?} = {:.2}", contrast(c, g));
        }
        assert!(contrast(s.border_strong, g) >= 3.0, "border_strong on the darkest paper = {:.2}", contrast(s.border_strong, g));
        // ベールは無いので、地は画像の素の一番暗い点そのもの
        assert_eq!(s.ground_fill(s.bg_base), Color32::TRANSPARENT);
    }

    #[test]
    fn a_user_skin_that_bases_on_the_hidden_classic_warm_still_works() {
        let d = tmp_dir("hidden_base");
        std::fs::write(d.join("a.toml"), "label = \"A\"\nbase = \"classic_warm\"\n[dark]\naccent = \"#112233\"\n").unwrap();
        std::fs::write(d.join("b.toml"), "label = \"B\"\n[light]\nbg_base = \"#FFEEDD\"\n").unwrap();
        std::fs::write(d.join("classic_warm.toml"), "label = \"同じ鍵\"\n").unwrap();
        let cat = SkinCatalog::load_dir(&d);
        // base 指定あり・なし（なしは INHERIT_KEY＝classic_warm）とも動く。同じ鍵（classic_warm）は今まで通り断る
        assert_eq!(cat.labels(), ["和紙", "フラット暖色", "レトロ（ウィンドウ風）", "クラシック原色 98", "A", "B"]);
        assert_eq!(cat.skipped.len(), 1);
        assert!(cat.skipped[0].reason.contains("同じキー"), "{:?}", cat.skipped);
        let a = cat.get(&SkinId::new("a"), true);
        assert_eq!((a.accent, a.bg_base, a.bevel), (Color32::from_rgb(0x11, 0x22, 0x33), hex(0x1E1D1B), true));
        assert_eq!(cat.get(&SkinId::new("b"), false).bg_base, hex(0xFFEEDD));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_user_skin_with_the_washi_key_is_refused_with_the_reason_shown_in_settings() {
        // 利用者のスキンの鍵（ファイル名）が同梱と同じ washi なら断る（同梱が黙って消えない）。断った訳は `skipped` に残り、設定の「読めなかったスキン」に出る
        let d = tmp_dir("washi_key");
        std::fs::write(d.join("washi.toml"), "label = \"自分の和紙\"\n").unwrap();
        let cat = SkinCatalog::load_dir(&d);
        assert_eq!(cat.labels().first(), Some(&"和紙"), "同梱の和紙のまま");
        assert_eq!(cat.skipped.len(), 1);
        assert_eq!(cat.skipped[0].file, "washi.toml");
        assert!(cat.skipped[0].reason.contains("同じキー \"washi\" が先にある"), "{:?}", cat.skipped);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn default_and_inherited_keys_are_two_constants_and_both_name_a_bundled_skin() {
        // 既定（settings.json の知らない鍵がなる物）と、利用者のスキンが base を書かない時の受け継ぎ元は別の定数（既定を替えても利用者のスキンの見た目は動かない）
        let cat = SkinCatalog::builtin();
        // 受け継ぎ元（classic_warm）は選べる一覧に出さないが、同梱のスキンとして残っている
        assert!(cat.position(&SkinId::new(DEFAULT_KEY)).is_some() && cat.position(&SkinId::new(INHERIT_KEY)).is_none());
        assert!(cat.find(INHERIT_KEY).is_some());
        assert_eq!(DEFAULT_KEY, "washi");
        assert_eq!(SkinId::default().key(), DEFAULT_KEY);
        assert_eq!(cat.resolve("nothing_like_this").key(), DEFAULT_KEY);
        assert_eq!(INHERIT_KEY, "classic_warm", "受け継ぎ元は今までの利用者のスキンが見ていた物のまま");
    }

    #[test]
    fn edge_title_and_select_styles_split_the_four_bundled_skins() {
        use super::super::skin::{EdgeStyle::*, SelectStyle as Sel, TitleStyle as Ttl};
        let cat = SkinCatalog::builtin();
        // （縁・タイトルバー・選んだ行の形・ウィンドウで描くか）。ウィンドウで描くのはレトロウィンドウと 98
        for (id, want) in [
            (SkinId::ClassicWarm, (Single, Ttl::None, Sel::Bar, false)),
            (SkinId::FlatWarm, (None, Ttl::None, Sel::Bar, false)),
            (SkinId::ClassicRetro, (Double, Ttl::Gradient, Sel::Solid, true)),
            (SkinId::RetroWindow, (Single, Ttl::Gradient, Sel::Soft, true)),
        ] {
            for dark in [true, false] {
                let s = cat.get(&id, dark);
                assert_eq!((s.edge_style(), s.title_style(), s.select_style, s.windowed()), want, "{} dark={dark}", id.key());
            }
        }
    }

    #[test]
    fn retro_window_has_the_sample_values() {
        // 明るめオフホワイト＋クラシック OS 横グラデーションタイトルバー
        let cat = SkinCatalog::builtin();
        let l = cat.get(&SkinId::RetroWindow, false);
        assert_eq!((l.bg_base, l.bg_card, l.bg_panel, l.bg_elev, l.bg_input), (hex(0xDAD6CE), hex(0xF7F5F0), hex(0xEAE7E0), hex(0xE2DFD7), hex(0xFCFBF8)), "地・箱・パネル・ボタンの面・窪み");
        assert_eq!((l.bg_title, l.bg_title_end, l.title_fg), (hex(0x0A246A), hex(0x3A6EA5), hex(0xFFFFFF)), "タイトルバーはクラシック OS の横グラデーションに白字");
        assert_eq!((l.accent_soft, l.accent, l.accent_fg), (hex(0xD2E0F2), hex(0x1A4684), hex(0xFFFFFF)), "選んだ札は薄い青・主は濃紺塗りに白字");
        assert_eq!((l.bevel_outer_hi, l.bevel_outer_lo, l.rounding), (hex(0xFFFFFF), hex(0x6A665C), 4), "一重の縁は左上 白／右下 濃い灰・角 4");
        let d = cat.get(&SkinId::RetroWindow, true);
        assert_eq!((d.bg_base, d.bg_card, d.bg_input), (hex(0x1E2023), hex(0x31343A), hex(0x191B1E)));
        assert_eq!((d.bg_title, d.bg_title_end, d.accent_soft, d.accent, d.accent_fg), (hex(0x163360), hex(0x2E5A94), hex(0x263954), hex(0x5588CC), hex(0x101214)));
        // 字は本文が黒（暗い画面は明るい灰）
        assert!(l.text_main.r() < 0x30 && d.text_main.r() > 0xD0);
    }

    #[test]
    fn retro_window_text_pairs_are_readable() {
        let cat = SkinCatalog::builtin();
        for dark in [true, false] {
            let s = cat.get(&SkinId::RetroWindow, dark);
            let k = if dark { "暗い" } else { "明るい" };
            let faces = [("bg_base", s.bg_base), ("bg_panel", s.bg_panel), ("bg_card", s.bg_card), ("bg_elev", s.bg_elev), ("bg_input", s.bg_input), ("bg_user", s.bg_user)];
            let ok = |what: &str, fg: Color32, bg: Color32, min: f32| {
                let c = contrast(fg, bg);
                assert!(c >= min, "{k}: {what} {c:.2}:1（{min}:1 に届かない）");
            };
            for (tn, t) in [("text_main", s.text_main), ("text_muted", s.text_muted), ("text_faint", s.text_faint)] {
                for (fname, f) in faces {
                    ok(&format!("{tn} が {fname} に"), t, f, 4.5);
                }
            }
            for (cn, c) in [("st_wait", s.st_wait), ("st_attn", s.st_attn), ("st_work", s.st_work), ("st_fail", s.st_fail), ("danger", s.danger), ("success", s.success)] {
                for (fname, f) in [("bg_panel", s.bg_panel), ("bg_card", s.bg_card), ("bg_elev", s.bg_elev), ("bg_input", s.bg_input)] {
                    ok(&format!("{cn} が {fname} に"), c, f, 4.5);
                }
            }
            ok("accent_fg が accent に", s.accent_fg, s.accent, 4.5);
            ok("title_fg が bg_title に", s.title_fg, s.bg_title, 4.5);
            ok("title_fg が bg_title_end に", s.title_fg, s.bg_title_end, 4.5);
            ok("字が選んだ札（accent_soft）に", s.text_main, s.accent_soft, 4.5);
            // 字に使う主の色（accent_text＝リンク・要対応の字）は、全部の面で 4.5:1。主の塗り（accent）は暗い画面で #5588CC のまま（見本の値）＝箱の上で 3:1 台なので、字には accent_text を使う
            for (fname, f) in faces {
                ok(&format!("accent_text が {fname} に"), s.accent_text, f, 4.5);
            }
            ok("accent（塗り）が bg_card に（線・塗りの 3:1）", s.accent, s.bg_card, 3.0);
        }
    }

    #[test]
    fn retro_window_edges_and_outlines_meet_3_to_1() {
        // 縁の線: ボタン・カード・パネルの面の上で、立体の縁の明か暗のどちらか・強い線・選んだカードの輪郭が 3:1 以上。入力欄の縁がその窪みに 3:1
        let cat = SkinCatalog::builtin();
        for dark in [true, false] {
            let s = cat.get(&SkinId::RetroWindow, dark);
            let k = if dark { "暗い" } else { "明るい" };
            for (fname, f) in [("bg_panel", s.bg_panel), ("bg_card", s.bg_card), ("bg_elev", s.bg_elev), ("bg_base", s.bg_base)] {
                let edge = contrast(s.bevel_outer_hi, f).max(contrast(s.bevel_outer_lo, f));
                assert!(edge >= 3.0, "{k}: 縁が {fname} に {edge:.2}:1");
                assert!(contrast(s.border_strong, f) >= 3.0, "{k}: border_strong が {fname} に {:.2}:1", contrast(s.border_strong, f));
                assert!(contrast(s.outline_color, f) >= 3.0, "{k}: outline_color が {fname} に {:.2}:1", contrast(s.outline_color, f));
            }
            let field = contrast(s.bevel_outer_hi, s.bg_input).max(contrast(s.bevel_outer_lo, s.bg_input));
            assert!(field >= 3.0, "{k}: 入力欄の縁が窪みに {field:.2}:1");
            // 選んだカードの縁（accent）がカードの地（accent_soft）と箱の上で 3:1（カードが箱から見分けられる）
            assert!(contrast(s.accent, s.bg_card) >= 3.0, "{k}: accent が箱に");
            assert!(contrast(s.accent, s.accent_soft) >= 3.0, "{k}: accent が選んだ札の地に {:.2}:1", contrast(s.accent, s.accent_soft));
        }
    }

    #[test]
    fn every_builtin_skin_reads_the_wait_text_and_the_disabled_button_text_at_the_ratios() {
        let cat = SkinCatalog::builtin();
        for id in [SkinId::ClassicWarm, SkinId::FlatWarm, SkinId::ClassicRetro, SkinId::RetroWindow] {
            for dark in [true, false] {
                let s = cat.get(&id, dark);
                let k = format!("{} {}", id.key(), if dark { "暗い" } else { "明るい" });
                // 要対応 N など、「待ち」の色を字に使う所（ステータスバー＝panel・カード・ボタンの面・入力欄）: 4.5:1 以上
                for (fname, f) in [("bg_panel", s.bg_panel), ("bg_card", s.bg_card), ("bg_elev", s.bg_elev), ("bg_input", s.bg_input), ("bg_base", s.bg_base)] {
                    let c = contrast(s.st_wait_text, f);
                    assert!(c >= 4.5, "{k}: st_wait_text が {fname} に {c:.2}:1");
                }
                // 無効のボタン（面 bg_elev・字 text_faint）の字: 3:1 以上
                let c = contrast(s.text_faint, s.bg_elev);
                assert!(c >= 3.0, "{k}: 無効の字が面に {c:.2}:1");
            }
        }
        // 書いていなければ st_wait と同じ（今までのスキンはそのまま）
        let d = tmp_dir("wait_text");
        std::fs::write(d.join("mine.toml"), "base = \"classic_warm\"\n[light]\nst_wait = \"#112233\"\n").unwrap();
        let cat = SkinCatalog::load_dir(&d);
        assert_eq!(cat.get(&SkinId::new("mine"), false).st_wait_text, hex(0x112233));
    }

    #[test]
    fn default_skin_file_lists_every_role() {
        // 既定のファイルに全部の役割が書いてあること（役割を足したのに既定へ書き忘れる事故を止める）
        let text = BUNDLED[0].1;
        let v: toml::Table = toml::from_str(text).unwrap();
        for theme in ["dark", "light"] {
            let t = v[theme].as_table().unwrap();
            for r in ROLES {
                assert!(t.contains_key(*r), "[{theme}] に役割 {r} が無い");
            }
            assert_eq!(t.len(), ROLES.len(), "[{theme}] に知らない役割がある");
        }
    }

    fn tmp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("tact-skins-{}-{}", std::process::id(), name));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn user_skin_inherits_from_base_and_adds_to_the_list() {
        let d = tmp_dir("ok");
        std::fs::write(d.join("midnight.toml"), "label = \"真夜中\"\nbase = \"flat_warm\"\n[dark]\naccent = \"#112233\"\nrounding = 12\n").unwrap();
        std::fs::write(d.join("child.toml"), "key = \"kid\"\nbase = \"midnight\"\n[light]\nbg_base = \"#FFEEDD80\"\n").unwrap();
        std::fs::write(d.join("memo.txt"), "toml ではない").unwrap();
        let cat = SkinCatalog::load_dir(&d);
        assert!(cat.skipped.is_empty(), "{:?}", cat.skipped);
        assert_eq!(cat.labels(), ["和紙", "フラット暖色", "レトロ（ウィンドウ風）", "クラシック原色 98", "真夜中", "kid"]);
        let m = cat.get(&SkinId::new("midnight"), true);
        assert_eq!(m.accent, Color32::from_rgb(0x11, 0x22, 0x33));
        assert_eq!(m.rounding, 12);
        // 書いていない役割は base（フラット暖色＝形）とその base（既定＝色）から受け継ぐ
        assert!(!m.bevel && m.bg_base == hex(0x1E1D1B));
        assert_eq!(cat.get(&SkinId::new("midnight"), false).rounding, 8);
        // 子は midnight の暗い側をそのまま受け継ぎ、明るい側だけ変わる（透ける色も読める）
        assert_eq!(cat.get(&SkinId::new("kid"), true).accent, m.accent);
        assert_eq!(cat.get(&SkinId::new("kid"), false).bg_base, Color32::from_rgba_unmultiplied(0xFF, 0xEE, 0xDD, 0x80));
        // 鍵は変わらず・同梱の値も変わらない
        assert_eq!(cat.get(&SkinId::ClassicWarm, true).accent, hex(0xD97757));
        assert_eq!(cat.resolve("kid"), SkinId::new("kid"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn broken_user_files_are_skipped_with_a_reason_and_the_rest_still_work() {
        let d = tmp_dir("bad");
        let w = |n: &str, t: &str| std::fs::write(d.join(n), t).unwrap();
        w("a_syntax.toml", "[dark\n");
        w("b_unknown_role.toml", "[dark]\nbg_basee = \"#000000\"\n");
        w("c_bad_color.toml", "[dark]\naccent = \"red\"\n");
        w("d_bad_type.toml", "[dark]\nrounding = \"big\"\n");
        w("e_no_base.toml", "base = \"nowhere\"\n");
        w("f_same_key.toml", "key = \"classic_warm\"\n");
        w("g_loop1.toml", "key = \"l1\"\nbase = \"l2\"\n");
        w("h_loop2.toml", "key = \"l2\"\nbase = \"l1\"\n");
        w("i_unknown_top.toml", "color = 3\n");
        w("z_fine.toml", "label = \"生きている\"\n[dark]\naccent = \"#010203\"\n");
        let cat = SkinCatalog::load_dir(&d);
        for n in ["a_syntax.toml", "b_unknown_role.toml", "c_bad_color.toml", "d_bad_type.toml", "e_no_base.toml", "f_same_key.toml", "g_loop1.toml", "h_loop2.toml", "i_unknown_top.toml"] {
            let s = cat.skipped.iter().find(|s| s.file == n).unwrap_or_else(|| panic!("{n} が飛ばされていない: {:?}", cat.skipped));
            assert!(!s.reason.is_empty(), "{n}");
        }
        assert_eq!(cat.skipped.len(), 9);
        assert!(cat.skipped.iter().find(|s| s.file == "b_unknown_role.toml").unwrap().reason.contains("bg_basee"));
        assert!(cat.skipped.iter().find(|s| s.file == "c_bad_color.toml").unwrap().reason.contains("色の形"));
        // 生きているスキンは使え、同梱は変わらない
        assert_eq!(cat.labels().last(), Some(&"生きている"));
        assert_eq!(cat.get(&SkinId::new("z_fine"), true).accent, Color32::from_rgb(1, 2, 3));
        assert_eq!(cat.entries().len(), 5);
        // 理由は1行・場所（行）つき・同じ鍵は「先にある」と出る
        for s in &cat.skipped {
            assert!(!s.reason.contains('\n'), "{}: {}", s.file, s.reason);
        }
        assert!(cat.skipped.iter().find(|s| s.file == "b_unknown_role.toml").unwrap().reason.starts_with("2行目:"));
        assert!(cat.skipped.iter().find(|s| s.file == "f_same_key.toml").unwrap().reason.contains("同じキー \"classic_warm\" が先にある"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn spacing_roles_scale_the_margins_and_the_old_skins_keep_one_to_one() {
        // 余白の役割: 同梱は全部 1 倍・ウィンドウの外 8・ウィンドウの中 8・一覧の行 52（今までの値）。足したスキンの space_scale で余白が詰まる・広がる。範囲外のファイルは飛ばす
        let cat = SkinCatalog::builtin();
        for e in cat.entries() {
            for dark in [true, false] {
                let s = e.skin(dark);
                assert_eq!((s.space_scale, s.gap_window, s.pad_window, s.row_h_list), (1.0, 8.0, 8.0, 52.0), "{}", e.id.key());
                assert_eq!(s.sp(6.0), 6.0);
            }
        }
        let d = tmp_dir("spacing");
        std::fs::write(d.join("tight.toml"), "[dark]\nspace_scale = 0.5\ngap_window = 2\n").unwrap();
        std::fs::write(d.join("huge.toml"), "[dark]\nspace_scale = 3\n").unwrap();
        std::fs::write(d.join("flat_rows.toml"), "[light]\nrow_h_list = 10\n").unwrap();
        let cat = SkinCatalog::load_dir(&d);
        let skipped: Vec<&str> = cat.skipped.iter().map(|s| s.file.as_str()).collect();
        assert_eq!(skipped, ["flat_rows.toml", "huge.toml"], "{:?}", cat.skipped);
        let t = cat.get(&SkinId::new("tight"), true);
        assert_eq!((t.sp(10.0), t.gap_window, t.margin_xy(8.0, 4.0).left, t.margin_xy(8.0, 4.0).top), (5.0, 2.0, 4, 2));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn accent_text_follows_accent_unless_the_skin_says_otherwise() {
        // 字に使う主の色: 書いていなければ主の色と同じ（今までのスキンの見た目はそのまま）・レトロウィンドウの暗い画面だけ字を明るく
        let cat = SkinCatalog::builtin();
        for (id, dark) in [(SkinId::ClassicWarm, true), (SkinId::ClassicWarm, false), (SkinId::FlatWarm, true), (SkinId::ClassicRetro, true), (SkinId::ClassicRetro, false), (SkinId::RetroWindow, false)] {
            let s = cat.get(&id, dark);
            assert_eq!(s.accent_text, s.accent, "{} dark={dark}", id.key());
        }
        let d = cat.get(&SkinId::RetroWindow, true);
        assert_eq!((d.accent, d.accent_text), (hex(0x5588CC), hex(0x8EC0FF)));
        let dir = tmp_dir("accent_text");
        std::fs::write(dir.join("mine.toml"), "[dark]\naccent = \"#112233\"\n").unwrap();
        let cat = SkinCatalog::load_dir(&dir);
        assert_eq!(cat.get(&SkinId::new("mine"), true).accent_text, hex(0x112233), "accent だけ書いた利用者のスキンは字も同じ色");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn out_of_range_numbers_skip_the_file() {
        let d = tmp_dir("numbers");
        let w = |n: &str, t: &str| std::fs::write(d.join(n), t).unwrap();
        w("a_nan.toml", "[dark]
btn_height = nan
");
        w("b_zero.toml", "[light]
btn_height = 0
");
        w("c_neg.toml", "[dark]
msg_max_width = -5
");
        w("d_43.toml", "[dark]
btn_height = 43
");
        w("e_inf.toml", "[dark]
msg_max_width = inf
");
        w("f_narrow.toml", "[light]
msg_max_width = 100
");
        w("g_ok_44.toml", "[dark]
btn_height = 44
msg_max_width = 320
");
        w("h_bigger.toml", "[dark]
btn_height = 52.5
");
        let cat = SkinCatalog::load_dir(&d);
        let skipped: Vec<&str> = cat.skipped.iter().map(|s| s.file.as_str()).collect();
        assert_eq!(skipped, ["a_nan.toml", "b_zero.toml", "c_neg.toml", "d_43.toml", "e_inf.toml", "f_narrow.toml"], "{:?}", cat.skipped);
        assert!(cat.skipped.iter().all(|s| s.reason.contains("btn_height") || s.reason.contains("msg_max_width")), "{:?}", cat.skipped);
        assert_eq!(cat.get(&SkinId::new("g_ok_44"), true).btn_height, 44.0);
        assert_eq!(cat.get(&SkinId::new("h_bigger"), true).btn_height, 52.5);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn base_that_was_skipped_is_named_and_odd_file_names_still_work() {
        let d = tmp_dir("detail");
        let w = |n: &str, t: &str| std::fs::write(d.join(n), t).unwrap();
        w("broken.toml", "[dark
");
        w("child_of_broken.toml", "base = \"broken\"
");
        w("Upper.TOML", "label = \"大文字の拡張子\"
");
        w("dup.toml.toml", "label = \"二重\"
");
        let cat = SkinCatalog::load_dir(&d);
        let r = |f: &str| cat.skipped.iter().find(|s| s.file == f).map(|s| s.reason.clone());
        assert_eq!(r("child_of_broken.toml").as_deref(), Some("base の \"broken\" が読めなかった"));
        assert!(cat.entries().iter().any(|e| e.id.key() == "Upper" && e.label == "大文字の拡張子"), "{:?}", cat.labels());
        // 拡張子は1回だけ取る（鍵は dup.toml）
        assert!(cat.entries().iter().any(|e| e.id.key() == "dup.toml"), "{:?}", cat.labels());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn hex_colors_must_be_all_hex_digits() {
        assert_eq!(parse_hex("#0A1b2C"), Some(Color32::from_rgb(0x0A, 0x1B, 0x2C)));
        assert!(parse_hex("#+1+1+1").is_none());
        assert!(parse_hex("#12345g").is_none());
        assert!(parse_hex("#12345").is_none());
        assert!(parse_hex("123456").is_none());
        assert!(parse_hex("#-12345").is_none());
    }

    #[test]
    fn missing_folder_is_just_the_bundled_skins() {
        let cat = SkinCatalog::load_dir(&std::env::temp_dir().join("tact-skins-this-folder-does-not-exist"));
        assert_eq!(cat.entries().len(), 4);
        assert_eq!(cat.find("classic_warm").map(|e| e.label.as_str()), Some("クラシック暖色"));
        assert!(cat.skipped.is_empty());
    }

    #[test]
    fn unknown_skin_id_falls_back_to_the_default() {
        let cat = SkinCatalog::builtin();
        let s = cat.get(&SkinId::new("removed_skin"), true);
        assert_eq!(s.accent, hex(0xB8503A), "既定は和紙");
        assert!(cat.get(&SkinId::new("removed_skin"), false).washi);
    }
}
