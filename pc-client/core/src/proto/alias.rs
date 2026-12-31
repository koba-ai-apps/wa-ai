//! 会話の呼び名（Wa-Ai の表示だけ・サーバー・caps `alias`・約束の 9）の行の読みと、頼む命令の作り（入出力なし）。
//!
//! - 端末 → サーバー: `alias <会話> <呼び名の base64url|->`（`-`＝消して本当の名前に戻す・60 字まで・制御の字は作らない）。
//! - 端末 → サーバーの宣言: `alias 1`（caps `alias` を見たら接続ごとに言う）。
//! - サーバー → 端末: `aliasd <会話> <ok|bad|stale>`（訳）と、`al <会話> <base64url|->`（呼び名・`-`は消えた。つないだ時は全部・以後は変わった分だけ・別の接続が変えた分も来る）。
//!
//! 会話そのものの名前（Claude の -n・Codex の題）は変えない。形の違う行は `None`（呼ぶ側 `proto::parse` が読み飛ばす）。

use super::{CmdError, Msg, URL_SAFE_NO_PAD, unb64, valid_lid};
use base64::Engine;

/// 接続ごとに言う宣言（caps `alias`）。
pub const CMD_ALIAS_ON: &str = "alias 1";

/// 呼び名の長さの上限（字）。
pub const ALIAS_MAX: usize = 60;

/// 呼び名の検査（空白だけ・長すぎ・制御の字は不可）。通れば前後の空白を取った形。
pub fn check_alias(s: &str) -> Result<String, CmdError> {
    let t = s.trim();
    if t.is_empty() {
        return Err(CmdError::Empty);
    }
    if t.chars().any(char::is_control) {
        return Err(CmdError::Control);
    }
    if t.chars().count() > ALIAS_MAX {
        return Err(CmdError::TooLong);
    }
    Ok(t.to_owned())
}

/// `alias <会話> <base64url|->`。`None`＝消す。
pub fn cmd_alias(lid: &str, alias: Option<&str>) -> Result<String, CmdError> {
    if !valid_lid(lid) {
        return Err(CmdError::BadId);
    }
    let body = match alias {
        None => "-".to_owned(),
        Some(a) => URL_SAFE_NO_PAD.encode(check_alias(a)?.as_bytes()),
    };
    Ok(format!("alias {lid} {body}"))
}

/// `aliasd <会話> <語>`。
pub fn parse_aliasd(p: &[&str]) -> Option<Msg> {
    (p.len() == 3 && valid_lid(p[1]) && (1..=12).contains(&p[2].len()) && p[2].bytes().all(|c| c.is_ascii_lowercase())).then(|| Msg::AliasSaid { lid: p[1].to_owned(), word: p[2].to_owned() })
}

/// 会話に添える呼び名の行（`al <会話> <base64url|->`）。`-`＝呼び名なし。長すぎる・制御の字の入った物は読み捨てる。
pub fn parse_al(p: &[&str]) -> Option<Msg> {
    if p.len() != 3 || !valid_lid(p[1]) {
        return None;
    }
    let alias = if p[2] == "-" { None } else { Some(check_alias(&unb64(p[2])?).ok()?) };
    Some(Msg::Alias { lid: p[1].to_owned(), alias })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::parse;

    const LID: &str = "local_0a1b2c3d-0a1b-4c3d-8a1b-0a1b2c3d4e5f";

    #[test]
    fn alias_is_built_only_for_a_good_id_and_a_clean_short_name() {
        let b = URL_SAFE_NO_PAD.encode("経理の窓口".as_bytes());
        assert_eq!(cmd_alias(LID, Some(" 経理の窓口 ")).unwrap(), format!("alias {LID} {b}"));
        assert_eq!(cmd_alias(LID, None).unwrap(), format!("alias {LID} -"));
        assert_eq!(cmd_alias("local_bad", Some("a")), Err(CmdError::BadId));
        assert_eq!(cmd_alias(LID, Some("  ")), Err(CmdError::Empty));
        assert_eq!(cmd_alias(LID, Some("a\nb")), Err(CmdError::Control));
        assert!(cmd_alias(LID, Some(&"あ".repeat(60))).is_ok());
        assert_eq!(cmd_alias(LID, Some(&"あ".repeat(61))), Err(CmdError::TooLong));
    }

    #[test]
    fn aliasd_and_the_alias_line_are_read_and_odd_ones_are_dropped() {
        assert_eq!(parse(&format!("aliasd {LID} ok")), Some(Msg::AliasSaid { lid: LID.into(), word: "ok".into() }));
        assert_eq!(parse(&format!("aliasd {LID} stale")), Some(Msg::AliasSaid { lid: LID.into(), word: "stale".into() }));
        for bad in [format!("aliasd {LID}"), format!("aliasd {LID} OK"), "aliasd local_x ok".to_owned()] {
            assert_eq!(parse(&bad), None, "{bad}");
        }
        let b = URL_SAFE_NO_PAD.encode("呼び名".as_bytes());
        assert_eq!(parse(&format!("al {LID} {b}")), Some(Msg::Alias { lid: LID.into(), alias: Some("呼び名".into()) }));
        assert_eq!(parse(&format!("al {LID} -")), Some(Msg::Alias { lid: LID.into(), alias: None }));
        let ctl = URL_SAFE_NO_PAD.encode("a\u{7}b".as_bytes());
        assert_eq!(parse(&format!("al {LID} {ctl}")), None, "制御の字の入った呼び名は読み捨てる");
        assert_eq!(parse(&format!("al {LID}")), None);
    }
}
