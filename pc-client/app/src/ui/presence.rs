//! 会話ごとのオンライン・オフラインの説明と、止まっている会話へ送る時の一言（約束の 5）。
//! 印そのものの画像は `ui/mark.rs`。オンライン／オフラインは `Session::online`・詳しい様子（Remote Control・起こし直せるか）は `Session::presence`
//! （サーバーの `pres` から決める所は `bridge/presence.rs` の `presence_for` の 1 か所）。

use crate::model::{Presence, RcState, Revive, Session};
use pc_core::i18n::{t, tf};

/// Remote Control のつながりの説明（分かる時だけ）。
pub(super) fn rc_note(p: &Presence) -> Option<&'static str> {
    match p.rc {
        RcState::Connected => Some(t("presence.rc_on")),
        RcState::Disconnected => Some(t("presence.rc_off")),
        RcState::Unknown => None,
    }
}

/// 止まっている（オフライン）印に乗せた時の説明。「オフライン」「オフライン ・ Remote Control つながっていない ・ 送ると起こし直します」等。
pub(super) fn offline_tip(p: &Presence) -> String {
    let mut parts: Vec<String> = vec![t("presence.offline").to_owned()];
    if let Some(rc) = rc_note(p) {
        parts.push(rc.to_owned());
    }
    match &p.revive {
        Revive::Can => parts.push(t("presence.revive").to_owned()),
        Revive::Cannot(why) => parts.push(tf("presence.cannot", &[("why", why)])),
        Revive::Unknown => {}
    }
    parts.join(t("common.dot_sep"))
}

/// 入力欄の上に出す一言（止まっている会話へ送る時）。起こし直せる／起こし直せない訳が分かる時だけ（分からない時は何も約束しない）。
pub(super) fn offline_note(s: &Session) -> Option<String> {
    if s.online {
        return None;
    }
    match &s.presence.revive {
        Revive::Can => Some(t("presence.note_revive").to_owned()),
        Revive::Cannot(why) => Some(tf("presence.note_cannot", &[("why", why)])),
        Revive::Unknown => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_offline_tip_adds_the_remote_control_and_restart_notes_only_when_known() {
        let p = Presence::default();
        assert_eq!(offline_tip(&p), t("presence.offline"), "分からない物は言わない");
        let off = Presence { rc: RcState::Disconnected, revive: Revive::Can };
        let s = offline_tip(&off);
        assert!(s.contains(t("presence.rc_off")) && s.contains(t("presence.revive")), "{s}");
        let no = Presence { rc: RcState::Unknown, revive: Revive::Cannot("作業フォルダが無い".into()) };
        assert!(offline_tip(&no).contains("作業フォルダが無い"));
    }
}
