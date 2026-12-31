//! 会話の途中のモデル・エフォートの切り替え（サーバー・caps `model`・`cmany`）の行の読みと、頼む命令の作り（入出力なし）。
//!
//! - サーバー → 端末: `cm <会話> <model|-> <effort|->`（見ている会話の今の値）・`cmt <会話> <替え方>`（その会話をどの表で替えるか＝`claude`・CLI の種類の名前・`no`＝替えられない）・
//!   `cmsaid <会話> <語>`（`cmset2` の訳＝ok・ro・badopt・running・noadd・unknown・half・busy・stop・gone など）。見ている会話についてだけ来る。
//! - 端末 → サーバー: `cmset2 <会話> <model|-> <effort|->`（どの AI の会話でも・`-`＝替えない・両方 `-` は送らない）。
//!
//! 形の違う行は `None`（呼ぶ側 `proto::parse` が読み飛ばす）。

use super::{CmdError, Msg, valid_lid};

/// 値（モデル・エフォート）の形（サーバーの `CM_VALUE_RE`＝`[a-z0-9][a-z0-9._\[\]-]{0,47}`）。
fn value_ok(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty() && b.len() <= 48 && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit()) && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'.' | b'_' | b'[' | b']' | b'-'))
}

/// 替え方の語の形（`claude`・`ccli`・`no`・サーバーの表の新しい種類の名前）。
fn how_ok(s: &str) -> bool {
    (1..=16).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
}

/// `cm <会話> <model|-> <effort|->`。
pub fn parse_cm(p: &[&str]) -> Option<Msg> {
    if p.len() != 4 || !valid_lid(p[1]) {
        return None;
    }
    let one = |s: &str| if s == "-" { Some(None) } else { value_ok(s).then(|| Some(s.to_owned())) };
    Some(Msg::CmCur { lid: p[1].to_owned(), model: one(p[2])?, effort: one(p[3])? })
}

/// `cmt <会話> <替え方>`。
pub fn parse_cmt(p: &[&str]) -> Option<Msg> {
    (p.len() == 3 && valid_lid(p[1]) && how_ok(p[2])).then(|| Msg::CmHow { lid: p[1].to_owned(), how: p[2].to_owned() })
}

/// `cmsaid <会話> <語>`。
pub fn parse_cmsaid(p: &[&str]) -> Option<Msg> {
    (p.len() == 3 && valid_lid(p[1]) && (1..=12).contains(&p[2].len()) && p[2].bytes().all(|c| c.is_ascii_lowercase())).then(|| Msg::CmSaid { lid: p[1].to_owned(), word: p[2].to_owned() })
}

/// `cmp <会話> <今|-> <選べる物をカンマで|->`（サーバー・caps `cmperm`）: 見ている会話の今の権限と、今選べる権限（`-`＝なし）。
/// 知らない権限の語は選べる物から外す（形の違う行は読み捨てる）。今の権限の語は表の外でも覚える（画面は知らない語を光らせない）。
pub fn parse_cmp(p: &[&str]) -> Option<Msg> {
    if p.len() != 4 || !valid_lid(p[1]) {
        return None;
    }
    let word = |s: &str| (1..=16).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_lowercase());
    let cur = if p[2] == "-" { None } else if word(p[2]) { Some(p[2].to_owned()) } else { return None };
    let mut opts: Vec<String> = Vec::new();
    if p[3] != "-" {
        for w in p[3].split(',') {
            if !word(w) {
                return None;
            }
            if super::opt_perm_ok(w) && !opts.iter().any(|o| o == w) {
                opts.push(w.to_owned());
            }
        }
    }
    Some(Msg::CmPerm { lid: p[1].to_owned(), cur, opts })
}

/// `cmperm <会話> <ask|auto|plan>`（会話の途中で権限を替える）。表の外の語は作らない（送るとサーバーは接続ごと切る）。
pub fn cmd_cmperm(lid: &str, perm: &str) -> Result<String, CmdError> {
    if !valid_lid(lid) || !super::opt_perm_ok(perm) {
        return Err(CmdError::BadId);
    }
    Ok(format!("cmperm {lid} {perm}"))
}

/// `cmset2 <会話> <model|-> <effort|->`（会話の途中でモデル・エフォートを替える）。両方 None・形の外の値は作らない（送るとサーバーは接続ごと切る）。
pub fn cmd_cmset2(lid: &str, model: Option<&str>, effort: Option<&str>) -> Result<String, CmdError> {
    if !valid_lid(lid) || (model.is_none() && effort.is_none()) || model.is_some_and(|m| !value_ok(m)) || effort.is_some_and(|e| !value_ok(e)) {
        return Err(CmdError::BadId);
    }
    Ok(format!("cmset2 {lid} {} {}", model.unwrap_or("-"), effort.unwrap_or("-")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::parse;

    const LID: &str = "local_0a1b2c3d-0a1b-4c3d-8a1b-0a1b2c3d4e5f";

    #[test]
    fn lines_are_read_in_the_receivers_shape_and_odd_ones_are_dropped() {
        assert_eq!(parse(&format!("cm {LID} opus high")), Some(Msg::CmCur { lid: LID.into(), model: Some("opus".into()), effort: Some("high".into()) }));
        assert_eq!(parse(&format!("cm {LID} claude-opus-5-5[1m] -")), Some(Msg::CmCur { lid: LID.into(), model: Some("claude-opus-5-5[1m]".into()), effort: None }));
        assert_eq!(parse(&format!("cmt {LID} claude")), Some(Msg::CmHow { lid: LID.into(), how: "claude".into() }));
        assert_eq!(parse(&format!("cmt {LID} no")), Some(Msg::CmHow { lid: LID.into(), how: "no".into() }));
        assert_eq!(parse(&format!("cmsaid {LID} running")), Some(Msg::CmSaid { lid: LID.into(), word: "running".into() }));
        for bad in [format!("cm {LID} OPUS -"), format!("cm {LID} opus"), "cm local_x opus -".to_owned(), format!("cmt {LID} Claude"), format!("cmt {LID}"), format!("cmsaid {LID} ok1"), format!("cmsaid {LID} abcdefghijklm")] {
            assert_eq!(parse(&bad), None, "{bad}");
        }
    }

    #[test]
    fn cmp_is_read_and_cmperm_is_built_only_in_the_known_words() {
        assert_eq!(parse(&format!("cmp {LID} ask ask,auto,plan")), Some(Msg::CmPerm { lid: LID.into(), cur: Some("ask".into()), opts: vec!["ask".into(), "auto".into(), "plan".into()] }));
        assert_eq!(parse(&format!("cmp {LID} - -")), Some(Msg::CmPerm { lid: LID.into(), cur: None, opts: vec![] }));
        assert_eq!(parse(&format!("cmp {LID} plan ask,zzz,ask")), Some(Msg::CmPerm { lid: LID.into(), cur: Some("plan".into()), opts: vec!["ask".into()] }), "知らない語・重なりは外す");
        for bad in [format!("cmp {LID} ask"), format!("cmp {LID} ASK ask"), format!("cmp {LID} ask ask,"), "cmp local_x ask ask".to_owned(), format!("cmp {LID} ask ask plan")] {
            assert_eq!(parse(&bad), None, "{bad}");
        }
        assert_eq!(cmd_cmperm(LID, "auto").unwrap(), format!("cmperm {LID} auto"));
        assert_eq!(cmd_cmperm(LID, "accept"), Err(CmdError::BadId));
        assert_eq!(cmd_cmperm("local_bad", "ask"), Err(CmdError::BadId));
    }

    #[test]
    fn cmset2_is_built_only_in_a_safe_shape() {
        assert_eq!(cmd_cmset2(LID, Some("opus"), Some("high")).unwrap(), format!("cmset2 {LID} opus high"));
        assert_eq!(cmd_cmset2(LID, None, Some("low")).unwrap(), format!("cmset2 {LID} - low"));
        assert_eq!(cmd_cmset2(LID, Some("o p"), None), Err(CmdError::BadId));
        assert_eq!(cmd_cmset2(LID, None, None), Err(CmdError::BadId), "両方 - は送らない");
        assert_eq!(cmd_cmset2("local_bad", Some("opus"), None), Err(CmdError::BadId));
    }
}
