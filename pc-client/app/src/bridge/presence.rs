//! 会話ごとのオンライン・オフライン（`pres`・caps `presence`）と作業中に送った発言の印（`cbq`・caps `cbq`）の受け取り（サーバー・約束の 5・8・PC 1 台ぶん・入出力なし）。
//!
//! - `pres <会話> <on|off> <起こし直し> <rc>`: つないだ時は全部・以後は変わった分だけ。`presence` を言った接続では、一覧の「オフラインを隠す」とオンラインの印は `pres` の on/off を使う
//!   （サーバーの on の方が広い＝動いている idle の裏の会話も on）。言わない接続は今まで通り一覧の印（r・l）。
//! - 起こし直し（off の時だけ）＝`wake`（送ると起こし直す）・`nodir`・`ro`・`running`（起こし直せない訳）・不明。rc＝Remote Control のつながり（Claude の会話だけ・不明は出さない）。
//! - `cbq <番> <通し>`: 直前の `cb`／`cbo`（u）が作業中に送った発言（`Conv::mid`）。
//! - 接続ごとの宣言（`presence 1`・`cbq 1`）は `PcState::hello` が言う。

use super::pc::PcState;
use crate::model as m;
use pc_core::i18n::t;
use pc_core::proto::{self, Msg};

/// サーバーが言った会話 1 つの様子。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PresInfo {
    pub on: bool,
    /// 起こし直し（off の時だけ）: wake・nodir・ro・running・None＝不明。
    pub revive: Option<String>,
    pub rc: Option<bool>,
}

/// 起こし直しの語 → 画面の型（読み替えはここだけ）。
fn revive_of(word: Option<&str>) -> m::Revive {
    match word {
        Some("wake") => m::Revive::Can,
        Some("nodir") => m::Revive::Cannot(t("presence.why_nodir").to_owned()),
        Some("ro") => m::Revive::Cannot(t("presence.why_ro").to_owned()),
        Some("running") => m::Revive::Cannot(t("presence.why_running").to_owned()),
        _ => m::Revive::Unknown,
    }
}

impl PcState {
    /// この接続は会話ごとのオンライン・オフラインを言う（`presence` を言った）か。
    pub(super) fn presence_on(&self) -> bool {
        self.caps.as_ref().is_some_and(|c| c.can_presence())
    }

    /// 一覧の会話が動いているか（オフラインを隠す判定・印）。`pres` が来ていればその on/off・無ければ一覧の印（r＝最近動いた・l＝生きている）。
    pub(super) fn online_of(&self, s: &proto::Session) -> bool {
        match self.pres.get(&s.lid).filter(|_| self.presence_on()) {
            Some(p) => p.on,
            None => s.recent || s.live,
        }
    }

    /// 一覧の会話のオンライン・オフラインの詳しい様子を決める唯一の所（約束の 5）。`pres` が来ていなければ、起こし直せるかだけ今の預かりのカード（`cli_held_target`）から導く。
    pub(super) fn presence_for(&self, s: &proto::Session) -> m::Presence {
        match self.pres.get(&s.lid).filter(|_| self.presence_on()) {
            Some(p) => m::Presence {
                rc: match p.rc {
                    Some(true) => m::RcState::Connected,
                    Some(false) => m::RcState::Disconnected,
                    None => m::RcState::Unknown,
                },
                revive: if p.on { m::Revive::Unknown } else { revive_of(p.revive.as_deref()) },
            },
            None => {
                let online = s.recent || s.live;
                let revive = if !online && self.cli_held_target(&s.lid) { m::Revive::Can } else { m::Revive::Unknown };
                m::Presence { rc: m::RcState::Unknown, revive }
            }
        }
    }

    /// サーバーの `pres`・`cbq` を受ける（言わない接続の行は捨てる）。
    pub(super) fn on_presence(&mut self, msg: Msg) {
        match msg {
            Msg::Presence { lid, on, revive, rc } if self.presence_on() => {
                if self.pres.len() > 4096 {
                    self.pres.clear();
                }
                let p = PresInfo { on, revive, rc };
                if self.pres.insert(lid, p.clone()) != Some(p) {
                    self.dirty = true;
                }
            }
            Msg::MidTurn { epoch, seq } if self.caps.as_ref().is_some_and(|c| c.can_cbq()) => {
                let Some(lid) = self.epochs.lid_of(epoch).map(str::to_owned) else { return };
                let c = self.conv_mut(&lid);
                if c.mid.len() > 4000 {
                    c.mid.clear();
                }
                if c.mid.insert(seq) {
                    c.dirty = true;
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::pc::tests::{LID, caps_all, msg, session};
    use super::*;
    use pc_core::link::{Event, State};
    use std::time::Instant;

    fn pc_with(extra: &[&str]) -> PcState {
        let mut c = caps_all();
        c.0.extend(extra.iter().map(|s| (*s).to_owned()));
        let mut pc = PcState::new("a", "PC a", Instant::now());
        let now = Instant::now();
        pc.on_event(Event::State(State::Up), now);
        pc.on_event(Event::Msg(Msg::Caps(c)), now);
        msg(&mut pc, Msg::Sessions(vec![session(LID, "会話A", 5)]), now);
        pc
    }

    fn feed(pc: &mut PcState, line: &str) {
        msg(pc, proto::parse(line).unwrap_or_else(|| panic!("読めない行: {line}")), Instant::now());
    }

    /// `pres`（約束の 5）: 言うサーバーでは on/off が一覧の印（オフラインを隠す判定）を決める・起こし直し／つながりを説明に出す・言わないサーバーの行は捨てる。
    #[test]
    fn pres_decides_online_and_carries_the_revive_word_and_the_remote_control_link() {
        let mut old = pc_with(&[]);
        feed(&mut old, &format!("pres {LID} off wake 1"));
        assert!(old.model_sessions()[0].online, "言わない受け口の行は捨てる＝一覧の印（session() は live）のまま");
        let mut pc = pc_with(&["presence"]);
        assert!(pc.model_sessions()[0].online, "pres が来るまでは一覧の印");
        feed(&mut pc, &format!("pres {LID} off wake 1"));
        let s = &pc.model_sessions()[0];
        assert!(!s.online, "受け口の off");
        assert_eq!((s.presence.rc, s.presence.revive.clone()), (m::RcState::Connected, m::Revive::Can));
        feed(&mut pc, &format!("pres {LID} off nodir 0"));
        let s = &pc.model_sessions()[0];
        assert_eq!((s.presence.rc, s.presence.revive.clone()), (m::RcState::Disconnected, m::Revive::Cannot(t("presence.why_nodir").to_owned())));
        feed(&mut pc, &format!("pres {LID} on - -"));
        let s = &pc.model_sessions()[0];
        assert!(s.online && s.presence == m::Presence::default(), "on は起こし直しを言わない・rc 不明は出さない");
        feed(&mut pc, &format!("pres {LID} off - -"));
        assert_eq!(pc.model_sessions()[0].presence.revive, m::Revive::Unknown);
        // つなぎ直したら覚えを捨てる
        pc.on_event(Event::State(State::Down), Instant::now());
        assert!(pc.pres.is_empty());
    }

    /// `cbq`（約束の 8）: 直前の発言の通しに印が付き、画面の `mid_turn` に出る。始め直しで捨てる・言わないサーバーの印は捨てる。
    #[test]
    fn cbq_marks_the_user_block_with_that_seq() {
        use pc_core::proto::{Block, BlockKind};
        let now = Instant::now();
        for (caps, marked) in [(&["cbq"][..], true), (&[][..], false)] {
            let mut pc = pc_with(caps);
            msg(&mut pc, Msg::ConvStart { lid: LID.into(), epoch: 1 }, now);
            msg(&mut pc, Msg::Block(Block { epoch: 1, seq: 1, kind: BlockKind::User, ms: 1000, text: "先に送った".into() }), now);
            msg(&mut pc, Msg::Block(Block { epoch: 1, seq: 2, kind: BlockKind::User, ms: 2000, text: "作業中に送った".into() }), now);
            feed(&mut pc, "cbq 1 2");
            let d = pc.detail(LID, 0).unwrap();
            assert_eq!(d.mid_turn.contains(&2), marked);
            assert!(!d.mid_turn.contains(&1));
            assert_eq!(d.blocks.len(), 2, "印が無くても発言は流れに出る");
            if marked {
                msg(&mut pc, Msg::ConvStart { lid: LID.into(), epoch: 2 }, now);
                assert!(pc.convs[LID].mid.is_empty(), "始め直しで捨てる");
            }
        }
    }
}
