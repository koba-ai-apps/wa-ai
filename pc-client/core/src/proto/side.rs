//! 右のサイドバー用の行（サーバー・caps `side`）。見ている会話についてだけ、変わった時に来る（署名付き・入出力なし）。
//!
//! - `ctx <local_id> <使った> <窓|->`（整数・ウィンドウが `-` なら％は出さず数だけ）
//! - `todo <local_id> <JSON の base64url>` … `[{"t":字,"s":"pending|in_progress|completed"}]`（今の全部＝空の配列は「無い」）
//! - `term <local_id> <番> <JSON の base64url>` … `{"c":命令,"o":結果,"ok":真偽,"ms":時刻}`（番で重複を除き番の順に並べるのは呼ぶ側）
//!
//! 形の違う行・大きすぎる行は `None`（呼ぶ側 `proto::parse` が読み飛ばす）。字は掃除する（制御の字・向きを変える字・書式の字・幅の無い字を消す）。

use super::{num, valid_lid, Msg};
use base64::Engine;
use serde_json::Value;

/// JSON の行の base64 の長さの上限（サーバーは行を 6000 字までに収める＝それより長い行は偽物として捨てる）。
pub const SIDE_B64_MAX: usize = 8192;
/// タスクの数の上限（越える分は捨てる）。
pub const TODO_MAX: usize = 50;
/// タスク 1 つの字の上限。
pub const TODO_TEXT_MAX: usize = 200;
/// 命令の字の上限。
pub const TERM_CMD_MAX: usize = 300;
/// 結果の字の上限（越える分は `…` で切る）。
pub const TERM_OUT_MAX: usize = 4000;
/// 持っておく ターミナルの出力の数（古い方から捨てる）。
pub const TERM_KEEP: usize = 200;

/// `ctx`: コンテキストの使用量。
#[derive(Debug, Clone, PartialEq)]
pub struct SideCtx {
    pub lid: String,
    /// 使ったトークン。
    pub used: u64,
    /// ウィンドウの大きさ（`-`・0 は None＝％は出さない）。
    pub window: Option<u64>,
    /// 数字の確かさ（`side 2` の広い形だけ。狭い形はいつも `Exact`）。
    pub basis: CtxBasis,
}

/// `ctx` の数字の確かさ（サーバー・caps `ctxu`・`side 2` を言った接続だけ）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CtxBasis {
    /// AI が言った値（またはこの形を知らない古いサーバーの値）。
    #[default]
    Exact,
    /// ウィンドウはモデル名からの推定（バー・％は出さず、数字と「枠 約 M・推定」だけ）。
    Estimated,
    /// 使った量が不明（圧縮の直後・数字もバーも出さない）。
    UsedUnknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TodoState {
    Pending,
    InProgress,
    Completed,
}

/// `todo` の 1 つ。
#[derive(Debug, Clone, PartialEq)]
pub struct TodoItem {
    pub text: String,
    pub state: TodoState,
}

/// `term` の 1 件。
#[derive(Debug, Clone, PartialEq)]
pub struct TermLine {
    /// サーバーがふる番（重複を除き並べる鍵）。
    pub n: u64,
    pub command: String,
    pub output: String,
    pub ok: bool,
    /// 走った時刻（ms）。
    pub ms: u64,
}

/// 消す字: 書式の字（向きを変える字も）・幅の無い字・私用領域。
fn dropped(c: char) -> bool {
    const ZERO_WIDTH: &str = "ㅤᅟᅠ⠀឴឵᠎ﾠ\u{ad}͏؜";
    ZERO_WIDTH.contains(c) || super::send::is_format_char(c) || c == '\u{FFFD}' || ('\u{e000}'..='\u{f8ff}').contains(&c)
}

fn cut(s: &str, max: usize) -> String {
    let mut it = s.chars();
    let head: String = it.by_ref().take(max).collect();
    if it.next().is_some() { format!("{}…", head.trim_end()) } else { head }
}

/// 1 行の字: 消す字を消し・制御の字と空白は 1 つの空白に・前後の空白を落とす・`max` 字まで。
pub fn clean_line(s: &str, max: usize) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if dropped(c) {
            continue;
        }
        out.push(if c.is_control() || c == '\u{2028}' || c == '\u{2029}' || c.is_whitespace() { ' ' } else { c });
    }
    cut(&out.split(' ').filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" "), max)
}

/// 複数行の字（結果）: 消す字を消し・改行（`\r\n`・`\r`・U+2028・U+2029）は `\n`・タブは空白・ほかの制御の字は消す・行の後ろの空白と前後の空行を落とす・`max` 字まで。
pub fn clean_block(s: &str, max: usize) -> String {
    let u = s.replace("\r\n", "\n").replace(['\r', '\u{2028}', '\u{2029}'], "\n");
    let kept: String = u.chars().filter(|&c| !dropped(c)).filter_map(|c| if c == '\t' { Some(' ') } else if c == '\n' || !c.is_control() { Some(c) } else { None }).collect();
    let lines: Vec<&str> = kept.split('\n').map(|l| l.trim_end()).collect();
    cut(lines.join("\n").trim_matches('\n'), max)
}

/// base64url（`=` なし）の JSON を読む。長すぎる・字が違う・壊れた JSON は None。
fn json_of(b: &str) -> Option<Value> {
    if b.is_empty() || b.len() > SIDE_B64_MAX || !b.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-') {
        return None;
    }
    let raw = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(b).ok()?;
    serde_json::from_slice(&raw).ok()
}

/// `ctx <local_id> <使った> <窓|->`（`side 1`）・`ctx <local_id> <使った|-> <窓|-> <x|e|->`（`side 2`・サーバー・x＝AI が言った値・e＝ウィンドウは推定・`-`＝ウィンドウなし／使った量が不明）。
pub fn parse_ctx(p: &[&str]) -> Option<Msg> {
    if !(p.len() == 4 || p.len() == 5) || !valid_lid(p[1]) {
        return None;
    }
    let wide = p.len() == 5;
    let used_unknown = wide && p[2] == "-";
    let used = if used_unknown { 0 } else { num(p[2])? };
    let window = if p[3] == "-" { None } else { Some(num(p[3])?).filter(|w| *w > 0) };
    let basis = if !wide {
        CtxBasis::Exact
    } else {
        match p[4] {
            "x" | "-" => {}
            "e" => {}
            _ => return None,
        }
        if used_unknown {
            CtxBasis::UsedUnknown
        } else if p[4] == "e" && window.is_some() {
            CtxBasis::Estimated
        } else {
            CtxBasis::Exact
        }
    };
    Some(Msg::Ctx(SideCtx { lid: p[1].to_string(), used, window, basis }))
}

/// `todo <local_id> <JSON の b64>`。最上位が配列でなければ None・形の合わない 1 つ（字が無い・状態が知らない語）は捨てる・50 まで。
pub fn parse_todo(p: &[&str]) -> Option<Msg> {
    if p.len() != 3 || !valid_lid(p[1]) {
        return None;
    }
    let root = json_of(p[2])?;
    let mut items: Vec<TodoItem> = vec![];
    for it in root.as_array()? {
        if items.len() >= TODO_MAX {
            break;
        }
        let Some(o) = it.as_object() else { continue };
        let state = match o.get("s").and_then(Value::as_str) {
            Some("pending") => TodoState::Pending,
            Some("in_progress") => TodoState::InProgress,
            Some("completed") => TodoState::Completed,
            _ => continue,
        };
        let text = clean_line(o.get("t").and_then(Value::as_str).unwrap_or(""), TODO_TEXT_MAX);
        if !text.is_empty() {
            items.push(TodoItem { text, state });
        }
    }
    Some(Msg::Todo { lid: p[1].to_string(), items })
}

/// `term <local_id> <番> <JSON の b64>`。最上位が object でない・c が字でない／空・o が字でない・ok が真偽でない・ms が整数でないは None。
pub fn parse_term(p: &[&str]) -> Option<Msg> {
    if p.len() != 4 || !valid_lid(p[1]) {
        return None;
    }
    let n = num(p[2])?;
    let root = json_of(p[3])?;
    let o = root.as_object()?;
    let command = clean_line(o.get("c")?.as_str()?, TERM_CMD_MAX);
    if command.is_empty() {
        return None;
    }
    let output = clean_block(o.get("o")?.as_str()?, TERM_OUT_MAX);
    let ok = o.get("ok")?.as_bool()?;
    let ms = o.get("ms")?.as_u64()?;
    Some(Msg::Term { lid: p[1].to_string(), line: TermLine { n, command, output, ok, ms } })
}
