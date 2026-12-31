//! 会話の呼び名（Wa-Ai の表示だけ・サーバー・caps `alias`・約束の 9）の頼みと訳（PC 1 台ぶん・入出力なし）。
//!
//! - 呼び名はサーバーが PC ごとに覚え、会話に添えて送ってくる（`Msg::Alias`・行の形は core `proto/alias.rs` の `parse_al` の 1 か所）。ここは `aliases` に控えるだけ（`alias_of`＝画面へ渡す唯一の読み口）。
//! - 頼み `alias <会話> <b64|->`・訳 `aliasd <会話> <ok|bad|stale>`。会話そのものの名前は変えない。
//! - 引き継ぎで始めた会話には、元の会話の呼び名（画面で変えた物）を付ける（`NewWait::alias`＝始めた会話の番号が分かった時に 1 回頼む）。

use super::pc::{Effect, PcState, band};
use pc_core::i18n::t;
use pc_core::proto::{self, Msg};

/// `aliasd` の語 → 画面の字（`cleared`＝消す頼みへの訳か）。
pub fn said(word: &str, cleared: bool) -> (String, bool) {
    match word {
        "ok" if cleared => (t("alias.said_cleared").to_owned(), true),
        "ok" => (t("alias.said_ok").to_owned(), true),
        "bad" => (t("alias.bad").to_owned(), false),
        "stale" => (t("alias.stale").to_owned(), false),
        w => (super::words::unk("alias.said_fail", w), false),
    }
}

impl PcState {
    /// その会話の呼び名（サーバーが言っている物だけ）。
    pub fn alias_of(&self, lid: &str) -> Option<&str> {
        self.aliases.get(lid).map(String::as_str)
    }

    /// 呼び名を付けられるサーバーか（caps `alias`）。
    pub fn can_alias(&self) -> bool {
        self.caps.as_ref().is_some_and(|c| c.can_alias())
    }

    /// サーバーの `al`（呼び名の差）・`aliasd`（訳）を受ける。言わない接続の行は捨てる。
    pub(super) fn on_alias(&mut self, msg: Msg, out: &mut Vec<Effect>) {
        if !self.can_alias() {
            return;
        }
        match msg {
            Msg::Alias { lid, alias } => {
                if self.aliases.len() > 4096 {
                    self.aliases.clear();
                }
                let changed = match alias {
                    Some(a) => self.aliases.insert(lid, a.clone()).as_deref() != Some(a.as_str()),
                    None => self.aliases.remove(&lid).is_some(),
                };
                if changed {
                    self.dirty = true;
                }
            }
            Msg::AliasSaid { lid, word } => {
                let cleared = self.alias_asked.remove(&lid).unwrap_or(false);
                let (text, ok) = said(&word, cleared);
                out.push(band(text, ok));
                self.dirty = true;
            }
            _ => {}
        }
    }

    /// 呼び名を付ける・消す（`alias`）。古いサーバー・形の外は送らず訳を出す。`alias` が None＝消す。
    pub fn act_set_alias(&mut self, lid: &str, alias: Option<&str>) -> Vec<Effect> {
        if !self.can_alias() {
            return vec![band(t("alias.old_server"), false)];
        }
        let cmd = match proto::cmd_alias(lid, alias) {
            Ok(c) => c,
            Err(proto::CmdError::TooLong) => return vec![band(pc_core::i18n::tf("alias.too_long", &[("max", &proto::ALIAS_MAX.to_string())]), false)],
            Err(_) => return vec![band(t("alias.bad"), false)],
        };
        let mut out = Vec::new();
        if !self.send(&cmd, &mut out) {
            return vec![band(t("act.not_sent"), false)];
        }
        if self.alias_asked.len() > 64 {
            self.alias_asked.clear();
        }
        self.alias_asked.insert(lid.to_owned(), alias.is_none());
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

    /// 呼び名: 言うサーバーだけ・会話に添える・付ける／消す頼みと訳・本当の名前（`title`）は変えない。
    #[test]
    fn the_alias_follows_the_receivers_word_and_is_set_and_cleared_only_with_the_cap() {
        let b = "57WM55CG44Gu56qT5Y-j"; // 「業務の窓口」の base64url
        // 言わないサーバー: 行も頼みも通らない・訳を出す
        let mut old = pc_with(&[]);
        feed(&mut old, &format!("al {LID} {b}"));
        assert_eq!(old.alias_of(LID), None);
        let fx = old.act_set_alias(LID, Some("経理の窓口"));
        assert!(sent(&fx).is_empty() && matches!(&fx[0], Effect::Band(x) if x.text == t("alias.old_server") && !x.ok));
        assert!(!old.model_sessions()[0].can_alias);
        // 言うサーバー
        let mut pc = pc_with(&["alias"]);
        assert!(pc.model_sessions()[0].can_alias && pc.model_sessions()[0].alias.is_none());
        feed(&mut pc, &format!("al {LID} {b}"));
        let s = &pc.model_sessions()[0];
        assert_eq!((s.alias.as_deref(), s.title.as_str()), (Some("経理の窓口"), "会話A"), "呼び名を添える・本当の名前は変えない");
        assert_eq!(sent(&pc.act_set_alias(LID, Some("経理の窓口"))), vec![format!("alias {LID} {b}")]);
        assert_eq!(sent(&pc.act_set_alias(LID, None)), vec![format!("alias {LID} -")]);
        // 形の外は送らず訳（長すぎ・制御の字）
        assert!(sent(&pc.act_set_alias(LID, Some(&"あ".repeat(61)))).is_empty());
        assert!(sent(&pc.act_set_alias(LID, Some("a\nb"))).is_empty());
        // 訳: 消す頼みへの ok は消した言い方・付ける頼みは変えた言い方
        pc.act_set_alias(LID, None);
        let fx = feed(&mut pc, &format!("aliasd {LID} ok"));
        assert!(fx.iter().any(|e| matches!(e, Effect::Band(x) if x.text == t("alias.said_cleared") && x.ok)));
        pc.act_set_alias(LID, Some("x"));
        let fx = feed(&mut pc, &format!("aliasd {LID} stale"));
        assert!(fx.iter().any(|e| matches!(e, Effect::Band(x) if x.text == t("alias.stale") && !x.ok)));
        // 差の行 `-` で呼び名が消える
        feed(&mut pc, &format!("al {LID} -"));
        assert_eq!(pc.alias_of(LID), None);
    }
}
