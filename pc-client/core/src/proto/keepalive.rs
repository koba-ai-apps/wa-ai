//! 裏の会話の「自動で再起動」の切り替え（サーバー・caps `keepalive`・約束の 7）の行の読みと、頼む命令の作り（入出力なし）。
//!
//! - 端末 → サーバー: `keepalive 1`（この接続は `ka` の行を読む・caps `keepalive` を見たら接続ごとに言う）・`keepalive <会話> on|off`（入れる／外す）。
//! - サーバー → 端末: `ka <会話> <1|0|->`（1＝入っている・0＝入っていない・`-`＝出さない会話。つないだ時は全部・以後は変わった時だけ）と、`kad <会話> <語>`（`keepalive` の訳＝ok・refused・error・nosh）。
//!
//! 形の違う行は `None`（呼ぶ側 `proto::parse` が読み飛ばす）。

use super::{CmdError, Msg, valid_lid};

/// 接続ごとに言う宣言（caps `keepalive`）。
pub const CMD_KEEPALIVE_ON: &str = "keepalive 1";

/// `kad <会話> <語>`。
pub fn parse_kad(p: &[&str]) -> Option<Msg> {
    (p.len() == 3 && valid_lid(p[1]) && (1..=12).contains(&p[2].len()) && p[2].bytes().all(|c| c.is_ascii_lowercase())).then(|| Msg::KeepAliveSaid { lid: p[1].to_owned(), word: p[2].to_owned() })
}

/// `ka <会話> <1|0|->`。
pub fn parse_ka(p: &[&str]) -> Option<Msg> {
    if p.len() != 3 || !valid_lid(p[1]) {
        return None;
    }
    let state = match p[2] {
        "1" => Some(true),
        "0" => Some(false),
        "-" => None,
        _ => return None,
    };
    Some(Msg::KeepAlive { lid: p[1].to_owned(), state })
}

/// `keepalive <会話> on|off`（入れる／外す）。
pub fn cmd_keepalive(lid: &str, on: bool) -> Result<String, CmdError> {
    if !valid_lid(lid) {
        return Err(CmdError::BadId);
    }
    Ok(format!("keepalive {lid} {}", if on { "on" } else { "off" }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::parse;

    const LID: &str = "local_0a1b2c3d-0a1b-4c3d-8a1b-0a1b2c3d4e5f";

    #[test]
    fn kad_and_ka_are_read_and_keepalive_is_built_only_for_a_good_id() {
        assert_eq!(parse(&format!("kad {LID} ok")), Some(Msg::KeepAliveSaid { lid: LID.into(), word: "ok".into() }));
        assert_eq!(parse(&format!("kad {LID} nosh")), Some(Msg::KeepAliveSaid { lid: LID.into(), word: "nosh".into() }));
        for bad in [format!("kad {LID}"), format!("kad {LID} OK"), format!("kad {LID} ok1"), "kad local_x ok".to_owned(), format!("kad {LID} abcdefghijklm")] {
            assert_eq!(parse(&bad), None, "{bad}");
        }
        assert_eq!(parse(&format!("ka {LID} 1")), Some(Msg::KeepAlive { lid: LID.into(), state: Some(true) }));
        assert_eq!(parse(&format!("ka {LID} 0")), Some(Msg::KeepAlive { lid: LID.into(), state: Some(false) }));
        assert_eq!(parse(&format!("ka {LID} -")), Some(Msg::KeepAlive { lid: LID.into(), state: None }));
        for bad in [format!("ka {LID} 2"), format!("ka {LID}"), "ka local_x 1".to_owned(), format!("ka {LID} on")] {
            assert_eq!(parse(&bad), None, "{bad}");
        }
        assert_eq!(cmd_keepalive(LID, true).unwrap(), format!("keepalive {LID} on"));
        assert_eq!(cmd_keepalive(LID, false).unwrap(), format!("keepalive {LID} off"));
        assert_eq!(cmd_keepalive("local_bad", true), Err(CmdError::BadId));
    }
}
