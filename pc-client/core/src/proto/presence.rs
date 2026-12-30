//! 会話ごとのオンライン・オフライン（`pres`）と、作業中に送った発言の印（`cbq`）（サーバー・caps `presence`・`cbq`・約束の 5・8）の行の読み（入出力なし）。
//!
//! - `pres <会話> <on|off> <起こし直し> <rc>`: 起こし直し（off の時だけ・on は `-`）＝`wake`（送ると起こし直す）・`nodir`・`ro`・`running`（起こし直せない訳）・`-`（不明）。
//!   rc＝Remote Control: `1` つながっている・`0` つながっていない・`-` 不明。つないだ時は全部・以後は変わった分だけ。
//! - `cbq <番> <通し>`: 直前の `cb`／`cbo`（種類は u のまま）が、作業中に送った発言という印。
//! - 端末 → サーバーの宣言: `presence 1`・`cbq 1`（caps を見たら接続ごとに言う）。
//!
//! 形の違う行は `None`（呼ぶ側 `proto::parse` が読み飛ばす）。

use super::{Msg, epoch_of, lower_word, snum, valid_lid};

/// 接続ごとに言う宣言。
pub const CMD_PRESENCE_ON: &str = "presence 1";
pub const CMD_CBQ_ON: &str = "cbq 1";

/// `pres <会話> <on|off> <起こし直し|-> <rc>`。
pub fn parse_pres(p: &[&str]) -> Option<Msg> {
    if p.len() != 5 || !valid_lid(p[1]) {
        return None;
    }
    let on = match p[2] {
        "on" => true,
        "off" => false,
        _ => return None,
    };
    let revive = match p[3] {
        "-" => None,
        w if lower_word(w, 12) => Some(w.to_owned()),
        _ => return None,
    };
    let rc = match p[4] {
        "1" => Some(true),
        "0" => Some(false),
        "-" => None,
        _ => return None,
    };
    Some(Msg::Presence { lid: p[1].to_owned(), on, revive, rc })
}

/// `cbq <番> <通し>`。
pub fn parse_cbq(p: &[&str]) -> Option<Msg> {
    (p.len() == 3).then(|| Some(Msg::MidTurn { epoch: epoch_of(p[1])?, seq: snum(p[2])? })).flatten()
}

#[cfg(test)]
mod tests {
    use crate::proto::{Msg, parse};

    const LID: &str = "local_0a1b2c3d-0a1b-4c3d-8a1b-0a1b2c3d4e5f";

    #[test]
    fn pres_and_cbq_are_read_in_the_receivers_shape_and_odd_ones_are_dropped() {
        assert_eq!(parse(&format!("pres {LID} on - 1")), Some(Msg::Presence { lid: LID.into(), on: true, revive: None, rc: Some(true) }));
        assert_eq!(parse(&format!("pres {LID} off wake 0")), Some(Msg::Presence { lid: LID.into(), on: false, revive: Some("wake".into()), rc: Some(false) }));
        assert_eq!(parse(&format!("pres {LID} off nodir -")), Some(Msg::Presence { lid: LID.into(), on: false, revive: Some("nodir".into()), rc: None }));
        assert_eq!(parse(&format!("pres {LID} off - -")), Some(Msg::Presence { lid: LID.into(), on: false, revive: None, rc: None }));
        for bad in [format!("pres {LID} maybe - -"), format!("pres {LID} off Wake -"), format!("pres {LID} off wake 2"), format!("pres {LID} off wake"), "pres local_x on - 1".to_owned()] {
            assert_eq!(parse(&bad), None, "{bad}");
        }
        assert_eq!(parse("cbq 3 12"), Some(Msg::MidTurn { epoch: 3, seq: 12 }));
        assert_eq!(parse("cbq 3 -2"), Some(Msg::MidTurn { epoch: 3, seq: -2 }), "前の方（cbo）の通しは 0 以下もある");
        for bad in ["cbq 3", "cbq x 1", "cbq 3 1 2"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }
}
