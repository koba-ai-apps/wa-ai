//! HTML・アーティファクトのプレビュー（種類 `w` の束）。中の HTML は origin を持たない箱で動かし、PC のブラウザで見る。
//!
//! - `zip`: 束を開いて確かめる（記憶の中だけ・ディスクへ書かない）。
//! - `server`: この PC の中（127.0.0.1）だけで聞く、読むだけの小さな HTTP。
//! - `page`: 外側のページの HTML と、守りの頭（CSP 等）の字。
//!
//! 束は開いた時に読み、配布サーバーの記憶にだけ置く（1 時間か 8 個を越えた古い物は捨てる・アプリを閉じれば無くなる）。

mod page;
mod server;
#[cfg(test)]
mod tests;
pub(crate) mod zip;

use pc_core::i18n::{t as tr, tf};
use std::collections::HashMap;
use std::sync::Arc;

/// 束の説明（`_waai.json`）の大きさの上限。
const META_MAX: usize = 64 * 1024;
/// 題の長さ（字）と、claude.ai の住所の長さ（バイト）の上限。
const TITLE_MAX: usize = 200;
const URL_MAX: usize = 2000;
/// 「claude.ai で開く」で出してよい住所の頭。
const CLAUDE_HEAD: &str = "https://claude.ai/";

/// 束の説明。
#[derive(Debug, Clone, PartialEq)]
pub struct Meta {
    pub title: String,
    /// 始めに出す HTML（束の中の名前）。
    pub entry: String,
    /// claude.ai の住所（無い・形が違う＝空）。
    pub url: String,
    /// 外の部品の数。
    pub ext: u64,
    /// アーティファクトか（そうでなければただの HTML）。
    pub artifact: bool,
}

/// 開いた束。
#[derive(Debug)]
pub struct Bundle {
    pub meta: Meta,
    /// 配るファイル（説明の `_waai.json` は入れない）。
    pub files: HashMap<String, Vec<u8>>,
}

/// claude.ai の住所として出してよいか（頭が `https://claude.ai/`・空白や引用符や制御の字を含まない半角）。
fn claude_url(s: &str) -> bool {
    s.len() <= URL_MAX && s.starts_with(CLAUDE_HEAD) && s.bytes().all(|c| c.is_ascii_graphic() && !b"\"'<>\\`".contains(&c))
}

/// `_waai.json` を読む。形が違えば None。住所だけは、違えば空にする。
fn parse_meta(bytes: &[u8]) -> Option<Meta> {
    let v: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    if v.get("v")?.as_u64()? != 1 {
        return None;
    }
    let title: String = v.get("title")?.as_str()?.chars().map(|c| if c.is_control() { ' ' } else { c }).take(TITLE_MAX).collect();
    let entry = v.get("entry")?.as_str()?.to_owned();
    let lower = entry.to_ascii_lowercase();
    if !zip::valid_name(&entry) || !(lower.ends_with(".html") || lower.ends_with(".htm")) {
        return None;
    }
    let artifact = match v.get("kind")?.as_str()? {
        "artifact" => true,
        "html" => false,
        _ => return None,
    };
    let url = v.get("url").and_then(|u| u.as_str()).filter(|u| claude_url(u)).unwrap_or_default().to_owned();
    Some(Meta { title: title.trim().to_owned(), entry, url, ext: v.get("ext")?.as_u64()?, artifact })
}

impl Bundle {
    /// 束を開いて確かめる。どれか 1 つでも違えば束ごと断る。
    pub fn open(zip_bytes: &[u8]) -> Option<Bundle> {
        let mut files: HashMap<String, Vec<u8>> = zip::read(zip_bytes).ok()?.into_iter().collect();
        let meta = files.remove(zip::META).filter(|m| m.len() <= META_MAX)?;
        let meta = parse_meta(&meta)?;
        files.contains_key(&meta.entry).then_some(Bundle { meta, files })
    }
}

/// ブラウザで住所を開く関数（呼ぶだけ・待たない）。
pub type OpenUrl = Arc<dyn Fn(&str) -> Result<(), String> + Send + Sync>;

/// プレビューを開く所（配布サーバーは初めて開く時に立てる・この値を捨てれば配布サーバーも束も無くなる）。
pub struct Previews {
    open_url: OpenUrl,
    server: Option<server::Server>,
}

impl Previews {
    /// PC の既定のブラウザで開く。
    pub fn system() -> Previews {
        Previews::with_opener(Arc::new(open_in_browser))
    }

    /// 開き方を替える（試験は記録だけの物）。
    pub fn with_opener(open_url: OpenUrl) -> Previews {
        Previews { open_url, server: None }
    }

    /// 束を開いて、ブラウザへ出す。帯に出す字と成功かを返す。`name` は束の説明に題が無い時に使う。
    pub fn open(&mut self, name: &str, zip_bytes: &[u8]) -> (String, bool) {
        let fail = |why: &str| (tf("preview.fail", &[("e", why)]), false);
        let Some(mut bundle) = Bundle::open(zip_bytes) else { return fail(tr("preview.err_broken")) };
        if bundle.meta.title.is_empty() {
            bundle.meta.title = name.to_owned();
        }
        if self.server.is_none() {
            match server::Server::start() {
                Ok(s) => self.server = Some(s),
                Err(e) => return fail(&e.to_string()),
            }
        }
        let Some(server) = &self.server else { return fail("server") };
        let words = page::Words::now(bundle.meta.ext);
        let url = match server.register(bundle, words) {
            Ok(u) => u,
            Err(e) => return fail(&e),
        };
        match (self.open_url)(&url) {
            Ok(()) => (tr("preview.opened").to_owned(), true),
            Err(e) => fail(&e),
        }
    }
}

/// OS の既定のブラウザで開く。渡すのはこの PC の配布サーバーの住所だけ。
#[cfg(windows)]
fn open_in_browser(url: &str) -> Result<(), String> {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::{HSTRING, PCWSTR, w};
    if !url.starts_with("http://127.0.0.1:") {
        return Err("not a local address".to_owned());
    }
    let url = HSTRING::from(url);
    // SAFETY: 渡す字はこの呼びの間生きている（`url` と静的な "open"）・ウィンドウの持ち主は指定しない
    let got = unsafe { ShellExecuteW(None, w!("open"), &url, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
    // 32 以下は失敗の番号
    if got.0 as usize > 32 { Ok(()) } else { Err(format!("ShellExecute {}", got.0 as usize)) }
}

#[cfg(not(windows))]
fn open_in_browser(url: &str) -> Result<(), String> {
    if !url.starts_with("http://127.0.0.1:") {
        return Err("not a local address".to_owned());
    }
    std::process::Command::new("xdg-open").arg(url).spawn().map(|_| ()).map_err(|e| e.to_string())
}
