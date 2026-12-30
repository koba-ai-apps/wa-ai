//! 手で分けるプロジェクトの行（サーバー・caps `proj`）の読みと、頼む命令の作り（入出力なし）。
//!
//! 取り決めの正は `pc-remote/README.md` の「手で分けるプロジェクト」と。
//!
//! - 端末 → サーバー: `proj 1`（読む・接続ごとに 1 回）・`projs get`（全部を取り直す）・`proj <n> new|ren|up|down|del|move|moveto …`（`<n>` は端末が付ける番号）。
//! - サーバー → 端末（`proj 1` を言った接続にだけ・1 行に 1 つ）:
//!   `projs begin <版>`・`pj <id> <順> <名前b64>`・`pa <lid> <id>`・`projs end <版>`（全部）／
//!   差の `pj <id> <順> <名前b64> <版>`・`pjx <id> <版>`・`pa <lid> <id|-> <版>`（版つき）／版のない `pa`（一覧に新しく出た会話の今の値）／
//!   命令の訳 `projd <n> <語> [<id>]`（語＝ok・same・limit・gone・bad）。
//!
//! 形の違う行は `None`（呼ぶ側 `proto::parse` が読み飛ばす）。名前はサーバーが掃除した物だが、端末でも同じ掃除を通す（制御・書式の字を消す）。

use super::send::is_format_char;
use super::{CmdError, Msg, num, unb64, valid_lid};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;

/// `proj 1`: この接続で手で分けるプロジェクトを読む。**接続ごとに 1 回・`sessions` の後に**（サーバーは一覧を作り直し、入れた会話を件数・日数の外に足す）。
pub const CMD_PROJ_ON: &str = "proj 1";
/// `projs get`: プロジェクトの全部（`projs begin`…`projs end`）を取り直す（版が飛んだ時）。
pub const CMD_PROJS_GET: &str = "projs get";

/// プロジェクトの名前の字数の上限（コードポイント・サーバーの `PROJ_NAME_MAX`）。
pub const PROJ_NAME_MAX: usize = 40;
/// プロジェクトの数の上限（サーバーの `PROJ_MAX`）。
pub const PROJ_MAX: usize = 100;
/// 入れた会話の数の上限（サーバーの `PROJ_ASSIGN_MAX`）。
pub const PROJ_ASSIGN_MAX: usize = 5000;
/// 名前の base64url の長さの上限（40 字×最大 4 バイトの 214 字に余裕）。
const NAME_B64_MAX: usize = 400;

/// 命令の訳の語（`projd <n> <語>`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjWord {
    /// できた。
    Ok,
    /// 同じ名前のプロジェクトがある（`new`・`moveto` では、その id が付く）。
    Same,
    /// 上限（プロジェクト 100・入れた会話 5000）。
    Limit,
    /// 無いプロジェクト・カードの無い会話。
    Gone,
    /// 名前の字・形が使えない・このサーバーは使えない。
    Bad,
    /// 確かめた時から版が変わっていた（`proj <n> delall` だけ・サーバー）＝何も変えていない。端末は件数を出し直して聞き直す。
    Stale,
}

/// 名前をサーバーが受ける形にする（ListGroup.clean と同じ）: 制御の字・書式の字・U+2028・U+2029 を消し、前後の空白を落とす。
/// 1〜40 字（コードポイント）でなければ None。サーバーは最後にもう一度確かめる（未割り当ての字はサーバーだけが断る＝訳 `bad`）。
pub fn proj_clean_name(raw: &str) -> Option<String> {
    let s: String = raw.chars().filter(|&c| !c.is_control() && !is_format_char(c) && c != '\u{2028}' && c != '\u{2029}').collect();
    let s = s.trim_matches(' ');
    let n = s.chars().count();
    (1..=PROJ_NAME_MAX).contains(&n).then(|| s.to_owned())
}

/// 名前の同じ・違い（大文字小文字・前後の空白を区別しない・サーバーの `proj_key` と同じ）。
pub fn proj_key(name: &str) -> String {
    name.trim_matches(' ').to_lowercase()
}

/// プロジェクトの番号の形（サーバーの ids は 8 桁の 16 進だが、命令の形は `[A-Za-z0-9_-]{1,32}`）。
pub fn valid_proj_id(s: &str) -> bool {
    (1..=32).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
}

fn b64(s: &str) -> String {
    URL_SAFE_NO_PAD.encode(s.as_bytes())
}

/// 命令の番号（端末が付ける・1〜9 桁）。
fn n_ok(n: u32) -> bool {
    (1..=999_999_999).contains(&n)
}

fn name_arg(name: &str) -> Result<String, CmdError> {
    let clean = proj_clean_name(name).ok_or(CmdError::BadName)?;
    Ok(b64(&clean))
}

/// `proj <n> new <名前b64> [<lid>]`（lid を付けると作ってそのまま入れる）。
pub fn cmd_proj_new(n: u32, name: &str, lid: Option<&str>) -> Result<String, CmdError> {
    if !n_ok(n) || lid.is_some_and(|l| !valid_lid(l)) {
        return Err(CmdError::BadId);
    }
    let name = name_arg(name)?;
    Ok(match lid {
        Some(l) => format!("proj {n} new {name} {l}"),
        None => format!("proj {n} new {name}"),
    })
}

/// `proj <n> ren <id> <名前b64>`。
pub fn cmd_proj_ren(n: u32, id: &str, name: &str) -> Result<String, CmdError> {
    if !n_ok(n) || !valid_proj_id(id) {
        return Err(CmdError::BadId);
    }
    Ok(format!("proj {n} ren {id} {}", name_arg(name)?))
}

/// `proj <n> up|down <id>`（今の並びで隣と入れ替え・端なら何もしない）。
pub fn cmd_proj_shift(n: u32, id: &str, up: bool) -> Result<String, CmdError> {
    if !n_ok(n) || !valid_proj_id(id) {
        return Err(CmdError::BadId);
    }
    Ok(format!("proj {n} {} {id}", if up { "up" } else { "down" }))
}

/// `proj <n> order <版> <id1>,<id2>,…`（プロジェクトを手で並べ替える・サーバー・caps `projo`）。
/// `ids`＝新しい並び（先頭が上）。その PC のプロジェクトの全部をちょうど 1 度ずつ（足りない・余る・重なるはサーバーが `bad` で断る）。
/// `ver`＝画面が並びを見た時の `projects.json` の版（今の版と違えばサーバーは何も変えず `stale`・端末は読み直して見せ直す）。
pub fn cmd_proj_order(n: u32, ver: u64, ids: &[String]) -> Result<String, CmdError> {
    if !n_ok(n) || ver > 999_999_999_999_999_999 || ids.is_empty() || ids.len() > PROJ_MAX || ids.iter().any(|i| !valid_proj_id(i)) {
        return Err(CmdError::BadId);
    }
    Ok(format!("proj {n} order {ver} {}", ids.join(",")))
}

/// `proj <n> del <id>`（中の会話は未分類へ戻る）。
pub fn cmd_proj_del(n: u32, id: &str) -> Result<String, CmdError> {
    if !n_ok(n) || !valid_proj_id(id) {
        return Err(CmdError::BadId);
    }
    Ok(format!("proj {n} del {id}"))
}

/// `proj <n> move <lid> <id|->`（`-`＝未分類へ戻す）。
pub fn cmd_proj_move(n: u32, lid: &str, id: Option<&str>) -> Result<String, CmdError> {
    if !n_ok(n) || !valid_lid(lid) || id.is_some_and(|i| !valid_proj_id(i)) {
        return Err(CmdError::BadId);
    }
    Ok(format!("proj {n} move {lid} {}", id.unwrap_or("-")))
}

/// ピン留めの群の番号（サーバーが決めた物・いつも一番上）。
pub const PROJ_PIN: &str = "pin";

/// `proj <n> pin|unpin <lid>`（ピン留めする・外す＝元のプロジェクトへ戻る・caps `projpin`）。
pub fn cmd_proj_pin(n: u32, lid: &str, on: bool) -> Result<String, CmdError> {
    if !n_ok(n) || !valid_lid(lid) {
        return Err(CmdError::BadId);
    }
    Ok(format!("proj {n} {} {lid}", if on { "pin" } else { "unpin" }))
}

/// `proj <n> moveto <lid> <名前b64>`（その名前が無ければ作って入れる）。
pub fn cmd_proj_moveto(n: u32, lid: &str, name: &str) -> Result<String, CmdError> {
    if !n_ok(n) || !valid_lid(lid) {
        return Err(CmdError::BadId);
    }
    Ok(format!("proj {n} moveto {lid} {}", name_arg(name)?))
}

// ---------------------------------------------------------------- 受ける行

fn id_of(s: &str) -> Option<String> {
    valid_proj_id(s).then(|| s.to_owned())
}

/// 版（1〜18 桁）。
fn ver_of(s: &str) -> Option<u64> {
    num(s)
}

fn name_of(s: &str) -> Option<String> {
    if s.len() > NAME_B64_MAX {
        return None;
    }
    let raw = unb64(s)?;
    let clean = proj_clean_name(&raw)?;
    // サーバーは掃除済みの名前を送る＝掃除で変わる名前は偽物として捨てる
    (clean == raw).then_some(clean)
}

/// `projs begin <版>`・`projs end <版>`。
pub fn parse_projs(p: &[&str]) -> Option<Msg> {
    if p.len() != 3 {
        return None;
    }
    let v = ver_of(p[2])?;
    match p[1] {
        "begin" => Some(Msg::ProjBegin(v)),
        "end" => Some(Msg::ProjEnd(v)),
        _ => None,
    }
}

/// `pj <id> <順> <名前b64> [<版>]`。
pub fn parse_pj(p: &[&str]) -> Option<Msg> {
    if !(4..=5).contains(&p.len()) {
        return None;
    }
    let order = if p[2].len() <= 9 { num(p[2])? as u32 } else { return None };
    let ver = if p.len() == 5 { Some(ver_of(p[4])?) } else { None };
    Some(Msg::ProjPj { id: id_of(p[1])?, order, name: name_of(p[3])?, ver })
}

/// `pjx <id> [<版>]`。
pub fn parse_pjx(p: &[&str]) -> Option<Msg> {
    if !(2..=3).contains(&p.len()) {
        return None;
    }
    let ver = if p.len() == 3 { Some(ver_of(p[2])?) } else { None };
    Some(Msg::ProjPjx { id: id_of(p[1])?, ver })
}

/// `pa <lid> <id|-> [<版>]`（`-`＝未分類）。
pub fn parse_pa(p: &[&str]) -> Option<Msg> {
    if !(3..=4).contains(&p.len()) || !valid_lid(p[1]) {
        return None;
    }
    let pid = if p[2] == "-" { None } else { Some(id_of(p[2])?) };
    let ver = if p.len() == 4 { Some(ver_of(p[3])?) } else { None };
    Some(Msg::ProjPa { lid: p[1].to_owned(), pid, ver })
}

/// `projd <n> <語> [<id>]`。
pub fn parse_projd(p: &[&str]) -> Option<Msg> {
    if !(3..=4).contains(&p.len()) {
        return None;
    }
    let n = if p[1].len() <= 9 { num(p[1])? as u32 } else { return None };
    let word = match p[2] {
        "ok" => ProjWord::Ok,
        "same" => ProjWord::Same,
        "limit" => ProjWord::Limit,
        "gone" => ProjWord::Gone,
        "bad" => ProjWord::Bad,
        "stale" => ProjWord::Stale,
        _ => return None,
    };
    let id = if p.len() == 4 { Some(id_of(p[3])?) } else { None };
    Some(Msg::ProjDone { n, word, id })
}

/// `proj <n> order <版> <id,…>` の引数の形（版は数字 1〜18 桁・id は番号の形で 1〜`PROJ_MAX` 個・コンマ区切り）。
fn order_args_ok(ver: &str, ids: &str) -> bool {
    ver_of(ver).is_some() && !ids.is_empty() && ids.split(',').count() <= PROJ_MAX && ids.split(',').all(valid_proj_id)
}

/// `proj <n> order …` の行か（`Caps::allows` が、並べ替えを言うサーバーにだけ通すため）。
pub(super) fn is_order_line(line: &str) -> bool {
    line.split(' ').nth(2) == Some("order")
}

/// `proj <n> pin|unpin …` の行か（`Caps::allows` が、ピン留めを覚えるサーバーにだけ通すため）。
pub(super) fn is_pin_line(line: &str) -> bool {
    matches!(line.split(' ').nth(2), Some("pin" | "unpin"))
}

/// `proj …` の行（印の前まで）の形が、サーバーの `check_args` の形か（`Caps::allows` の関所）: `proj 1`・`proj 0`・`proj <n> new|ren|up|down|del|move|moveto|order …`。
/// 形の外を送るとサーバーは接続ごと切る。
pub(super) fn proj_line_ok(line: &str) -> bool {
    let p: Vec<&str> = line.split(' ').collect();
    match p.as_slice() {
        ["proj", "0" | "1"] => true,
        ["proj", n, verb, rest @ ..] if !n.is_empty() && n.len() <= 9 && n.bytes().all(|c| c.is_ascii_digit()) => match (*verb, rest.len()) {
            ("new", 1) => !rest[0].is_empty(),
            ("new", 2) => !rest[0].is_empty() && valid_lid(rest[1]),
            ("ren", 2) => valid_proj_id(rest[0]) && !rest[1].is_empty(),
            ("up" | "down" | "del", 1) => valid_proj_id(rest[0]),
            ("order", 2) => order_args_ok(rest[0], rest[1]),
            ("move", 2) => valid_lid(rest[0]) && (rest[1] == "-" || valid_proj_id(rest[1])),
            ("pin" | "unpin", 1) => valid_lid(rest[0]),
            ("moveto", 2) => valid_lid(rest[0]) && !rest[1].is_empty(),
            _ => false,
        },
        _ => false,
    }
}
