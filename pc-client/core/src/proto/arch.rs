//! 会話のアーカイブの行（サーバー・caps `arch`）の読みと、頼む命令の作り（入出力なし）。
//!
//! 取り決めの正は `pc-remote/README.md` の「会話のアーカイブ」と。
//!
//! - 端末 → サーバー: `arch 1`（アーカイブの行を読む・言う度に全部を送り直す）・`arch 0`・
//!   `proj <n> arch|unarch <lid>`・`proj <n> unarchp <名前b64|->`・`proj <n> delall <id> <版>`（`<n>` は端末が付ける番号・`<版>`＝端末が確かめた `projects.json` の版）。
//! - サーバー → 端末（`arch 1` を言った接続にだけ・1 行に 1 会話）:
//!   `archs begin <版>`・`ar <lid> <元のプロジェクト名b64|-> <at> <会話の名前b64|->`・`archs end <版>`（全部）／
//!   差の `ar … <版>`・`arx <lid> <版>`（版つき・この版は `archived.json` の版で、プロジェクトの版とは別）。
//!   命令の訳は今の `projd <n> <語>`（語に `stale` が足された＝`delall` だけ）。
//!
//! 形の違う行は `None`（呼ぶ側 `proto::parse` が読み飛ばす）。

use super::proj::{valid_proj_id, proj_clean_name};
use super::send::is_format_char;
use super::{CmdError, Msg, num, unb64, valid_lid};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;

/// `arch 1`: この接続でアーカイブの行（`archs`・`ar`・`arx`）を読む。言う度にサーバーは全部を送り直す。
pub const CMD_ARCH_ON: &str = "arch 1";

/// アーカイブの数の上限（サーバーの `ARCH_MAX`）。
pub const ARCH_MAX: usize = 5000;
/// 名前の base64url の長さの上限（40 字×最大 4 バイトの 214 字に余裕）。
const NAME_B64_MAX: usize = 400;
/// 会話の名前（サーバーがカードの名前を 40 字まで）の字数の上限。
pub const ARCH_TITLE_MAX: usize = 40;
/// `delall` の版の桁数の上限（サーバーの `ARCH_VER_RE`＝`\d{1,12}`）。
const VER_DIGITS_MAX: usize = 12;

fn b64(s: &str) -> String {
    URL_SAFE_NO_PAD.encode(s.as_bytes())
}

fn n_ok(n: u32) -> bool {
    (1..=999_999_999).contains(&n)
}

/// `proj <n> arch <lid>`（会話をアーカイブする）。
pub fn cmd_arch(n: u32, lid: &str) -> Result<String, CmdError> {
    if !n_ok(n) || !valid_lid(lid) {
        return Err(CmdError::BadId);
    }
    Ok(format!("proj {n} arch {lid}"))
}

/// `proj <n> unarch <lid>`（アーカイブから戻す・元のプロジェクトがあればそこへ）。
pub fn cmd_unarch(n: u32, lid: &str) -> Result<String, CmdError> {
    if !n_ok(n) || !valid_lid(lid) {
        return Err(CmdError::BadId);
    }
    Ok(format!("proj {n} unarch {lid}"))
}

/// `proj <n> unarchp <名前b64|->`（元のプロジェクト名でまとめて戻す・`None`＝元のプロジェクトが無かった会話を未分類へ）。
pub fn cmd_unarchp(n: u32, name: Option<&str>) -> Result<String, CmdError> {
    if !n_ok(n) {
        return Err(CmdError::BadId);
    }
    Ok(match name {
        Some(x) => format!("proj {n} unarchp {}", b64(&proj_clean_name(x).ok_or(CmdError::BadName)?)),
        None => format!("proj {n} unarchp -"),
    })
}

/// `proj <n> delall <id> <版>`（プロジェクトを消して中の会話をアーカイブする・`ver`＝端末が確かめた時の `projects.json` の版）。
pub fn cmd_delall(n: u32, id: &str, ver: u64) -> Result<String, CmdError> {
    if !n_ok(n) || !valid_proj_id(id) || ver.to_string().len() > VER_DIGITS_MAX {
        return Err(CmdError::BadId);
    }
    Ok(format!("proj {n} delall {id} {ver}"))
}

/// 会話の名前を画面に出せる形にする（制御・書式の字を消し、前後の空白を落とし、40 字まで）。空なら None。
pub fn arch_clean_title(raw: &str) -> Option<String> {
    let s: String = raw.chars().filter(|&c| !c.is_control() && !is_format_char(c) && c != '\u{2028}' && c != '\u{2029}').collect();
    let s: String = s.trim_matches(' ').chars().take(ARCH_TITLE_MAX).collect();
    (!s.is_empty()).then_some(s)
}

// ---------------------------------------------------------------- 受ける行

fn ver_of(s: &str) -> Option<u64> {
    num(s)
}

/// 元のプロジェクトの名前（`-`＝無い）。サーバーは掃除済みを送る＝掃除で変わる名前は偽物として捨てる（`pj` の名前と同じ）。
fn proj_name_of(s: &str) -> Option<Option<String>> {
    if s == "-" {
        return Some(None);
    }
    if s.len() > NAME_B64_MAX {
        return None;
    }
    let raw = unb64(s)?;
    let clean = proj_clean_name(&raw)?;
    (clean == raw).then_some(Some(clean))
}

/// 会話の名前（`-`＝カードが無い）。
fn title_of(s: &str) -> Option<Option<String>> {
    if s == "-" {
        return Some(None);
    }
    if s.len() > NAME_B64_MAX {
        return None;
    }
    Some(arch_clean_title(&unb64(s)?))
}

/// `archs begin <版>`・`archs end <版>`。
pub fn parse_archs(p: &[&str]) -> Option<Msg> {
    if p.len() != 3 {
        return None;
    }
    let v = ver_of(p[2])?;
    match p[1] {
        "begin" => Some(Msg::ArchBegin(v)),
        "end" => Some(Msg::ArchEnd(v)),
        _ => None,
    }
}

/// `ar <lid> <元のプロジェクト名b64|-> <at> <会話の名前b64|-> [<版>]`。
pub fn parse_ar(p: &[&str]) -> Option<Msg> {
    if !(5..=6).contains(&p.len()) || !valid_lid(p[1]) {
        return None;
    }
    let at = i64::try_from(num(p[3])?).ok()?;
    let ver = if p.len() == 6 { Some(ver_of(p[5])?) } else { None };
    Some(Msg::ArchAr { lid: p[1].to_owned(), proj: proj_name_of(p[2])?, at, title: title_of(p[4])?, ver })
}

/// `arx <lid> [<版>]`。
pub fn parse_arx(p: &[&str]) -> Option<Msg> {
    if !(2..=3).contains(&p.len()) || !valid_lid(p[1]) {
        return None;
    }
    let ver = if p.len() == 3 { Some(ver_of(p[2])?) } else { None };
    Some(Msg::ArchArx { lid: p[1].to_owned(), ver })
}

/// `arch …`・`proj <n> arch|unarch|unarchp|delall …` の行（印の前まで）の形が、サーバーの `check_args` の形か（`Caps::allows` の関所）。
/// 形の外を送るとサーバーは接続ごと切る。
pub(super) fn arch_line_ok(line: &str) -> bool {
    let p: Vec<&str> = line.split(' ').collect();
    match p.as_slice() {
        ["arch", "0" | "1"] => true,
        ["proj", n, verb, rest @ ..] if !n.is_empty() && n.len() <= 9 && n.bytes().all(|c| c.is_ascii_digit()) => match (*verb, rest.len()) {
            ("arch" | "unarch", 1) => valid_lid(rest[0]),
            ("unarchp", 1) => !rest[0].is_empty(),
            ("delall", 2) => valid_proj_id(rest[0]) && !rest[1].is_empty() && rest[1].len() <= VER_DIGITS_MAX && rest[1].bytes().all(|c| c.is_ascii_digit()),
            _ => false,
        },
        _ => false,
    }
}
