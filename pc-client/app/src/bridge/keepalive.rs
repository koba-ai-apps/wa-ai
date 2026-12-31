//! 裏の会話の「自動で再起動」の切り替え（サーバー・caps `keepalive`・約束の 7）の頼みと訳（PC 1 台ぶん・入出力なし）。
//!
//! - 入っているかはサーバーの `ka <会話> <1|0|->`（つないだ時は全部・以後は変わった時だけ・`-`＝出さない会話）。接続ごとに `keepalive 1` と言う（`PcState::hello`）。出すのは、caps `keepalive` を言うサーバーの、`ka` が 1／0 の会話だけ。
//! - 頼み `keepalive <会話> on|off`・訳 `kad <会話> <語>`（ok・refused・error・nosh）。入っているかは一覧の次の更新で変わる（頼んだ直後は訳を帯に出すだけ）。
//! - 頼みを送った直後は訳（`kad`）を帯に出すだけで、入り切りの印は次の `ka` で変わる。

use super::pc::{Effect, PcState, band};
use crate::model as m;
use pc_core::i18n::t;
use pc_core::proto::{self, Msg};

/// `kad` の語 → 画面の字（`on`＝入れる頼みへの訳か）。
pub fn said(word: &str, on: bool) -> (String, bool) {
    match word {
        "ok" if on => (t("ka.said_on").to_owned(), true),
        "ok" => (t("ka.said_off").to_owned(), true),
        "refused" => (t("ka.refused").to_owned(), false),
        "nosh" => (t("ka.nosh").to_owned(), false),
        "error" => (t("ka.error").to_owned(), false),
        w => (super::words::unk("ka.said_fail", w), false),
    }
}

impl PcState {
    /// 一覧の会話の「自動で再起動」の様子（サーバーが `-` と言う・まだ言っていない会話は `Unavailable`）。
    pub(super) fn keepalive_for(&self, s: &proto::Session) -> m::KeepAlive {
        if !self.caps.as_ref().is_some_and(|c| c.can_keepalive()) {
            return m::KeepAlive::Unavailable;
        }
        match self.ka.get(&s.lid) {
            Some(Some(true)) => m::KeepAlive::On,
            Some(Some(false)) => m::KeepAlive::Off,
            _ => m::KeepAlive::Unavailable,
        }
    }

    /// サーバーの `ka`（言わない接続の行は捨てる）。
    pub(super) fn on_ka(&mut self, msg: Msg) {
        if !self.caps.as_ref().is_some_and(|c| c.can_keepalive()) {
            return;
        }
        if let Msg::KeepAlive { lid, state } = msg {
            if self.ka.len() > 4096 {
                self.ka.clear();
            }
            if self.ka.insert(lid, state) != Some(state) {
                self.dirty = true;
            }
        }
    }

    /// サーバーの `kad` を受ける（言わない接続の行は捨てる）。
    pub(super) fn on_kad(&mut self, msg: Msg, out: &mut Vec<Effect>) {
        if !self.caps.as_ref().is_some_and(|c| c.can_keepalive()) {
            return;
        }
        if let Msg::KeepAliveSaid { lid, word } = msg {
            let on = self.ka_asked.remove(&lid).unwrap_or(true);
            let (text, ok) = said(&word, on);
            out.push(band(text, ok));
            self.dirty = true;
        }
    }

    /// 「自動で再起動」を入れる／外す（`keepalive`）。出せない会話・古いサーバーは送らず訳を出す。
    pub fn act_set_keepalive(&mut self, lid: &str, on: bool) -> Vec<Effect> {
        let offered = self.caps.as_ref().is_some_and(|c| c.can_keepalive()) && matches!(self.ka.get(lid), Some(Some(_)));
        if !offered {
            return vec![band(t("ka.unavailable"), false)];
        }
        let Ok(cmd) = proto::cmd_keepalive(lid, on) else { return vec![band(t("ka.unavailable"), false)] };
        let mut out = Vec::new();
        if !self.send(&cmd, &mut out) {
            return vec![band(t("act.not_sent"), false)];
        }
        if self.ka_asked.len() > 64 {
            self.ka_asked.clear();
        }
        self.ka_asked.insert(lid.to_owned(), on);
        out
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

    fn feed(pc: &mut PcState, line: &str) -> Vec<Effect> {
        msg(pc, proto::parse(line).unwrap_or_else(|| panic!("読めない行: {line}")), Instant::now())
    }

    fn sent(fx: &[Effect]) -> Vec<String> {
        fx.iter().filter_map(|e| if let Effect::Send(s) = e { Some(s.clone()) } else { None }).collect()
    }

    /// `ka`（約束の 7）: 1＝入っている・0＝入っていない・`-`＝出さない。頼みは `ka` が 1／0 の会話だけ・訳は入れた／外したの言い方・言わないサーバーの行は捨てる。
    #[test]
    fn ka_decides_the_mark_and_the_menu_and_only_a_known_state_can_be_toggled() {
        let mut old = pc_with(&["clisay"]);
        feed(&mut old, &format!("ka {LID} 1"));
        assert_eq!(old.model_sessions()[0].keepalive, m::KeepAlive::Unavailable, "言わない受け口の行は捨てる");
        let mut pc = pc_with(&["clisay", "keepalive"]);
        assert_eq!(pc.model_sessions()[0].keepalive, m::KeepAlive::Unavailable, "ka が来るまでは出さない");
        let fx = pc.act_set_keepalive(LID, true);
        assert!(sent(&fx).is_empty(), "出ていない会話へは送らない");
        feed(&mut pc, &format!("ka {LID} 0"));
        assert_eq!(pc.model_sessions()[0].keepalive, m::KeepAlive::Off);
        assert_eq!(sent(&pc.act_set_keepalive(LID, true)), vec![format!("keepalive {LID} on")]);
        let fx = feed(&mut pc, &format!("kad {LID} ok"));
        assert!(fx.iter().any(|e| matches!(e, Effect::Band(b) if b.text == t("ka.said_on") && b.ok)));
        feed(&mut pc, &format!("ka {LID} 1"));
        assert_eq!(pc.model_sessions()[0].keepalive, m::KeepAlive::On);
        assert_eq!(sent(&pc.act_set_keepalive(LID, false)), vec![format!("keepalive {LID} off")]);
        let fx = feed(&mut pc, &format!("kad {LID} nosh"));
        assert!(fx.iter().any(|e| matches!(e, Effect::Band(b) if b.text == t("ka.nosh") && !b.ok)));
        feed(&mut pc, &format!("ka {LID} -"));
        assert_eq!(pc.model_sessions()[0].keepalive, m::KeepAlive::Unavailable, "- は出さない");
        pc.on_event(Event::State(State::Down), Instant::now());
        assert!(pc.ka.is_empty());
    }
}
