//! 会話の途中のモデル・エフォートの切り替え（サーバー・caps `model`＋`cmany`）の受け取りと頼み（PC 1 台ぶん・入出力なし）。
//!
//! - サーバーは、見ている会話ごとに `cmt <会話> <替え方>`（替え方＝`claude`〈モデルの表が決まっている〉・CLI の種類の名前〈その種類の `cli opts` の表〉・`no`＝替えられない）と、
//!   今の値 `cm <会話> <model|-> <effort|->` を送る。端末は `cmset2 <会話> <model|-> <effort|->` で替え、訳は `cmsaid <会話> <語>`。
//! - 選べる物: 替え方が `claude` ならサーバーの固定の表（`CM_MODELS`・`CM_EFFORTS`＝Claude のアプリの会話・CLI の裏の会話）・CLI の種類ならサーバーの `cli opts` の表（その種類の models・efforts）。
//! - 替えられない種類・状態（`no`・考え中・答え待ち・古いサーバー）は、選びを灰色にして訳を出す（`ModelPick::why`）。
//!
//! - 権限も替えられる。サーバーは `cmp <会話> <今|-> <選べる物をカンマで|->` を同じ時に送り、端末は `cmperm <会話> <ask|auto|plan>` で替える（訳は同じ `cmsaid`）。
//!   選べる物が無い（`-`）・考え中・答え待ちは灰色にして訳を出す（`PermPick::why`）。
//!
//! 画面へは `SessionDetail::model_pick`（`PcState::model_pick`）で渡す。

use super::pc::{Effect, PcState, band};
use crate::model as m;
use pc_core::i18n::t;
use pc_core::proto::{self, Msg};
use std::collections::{HashMap, HashSet};

/// サーバーの `CM_MODELS`・`CM_EFFORTS`（替え方が `claude` の時の選び肢）。
const CLAUDE_MODELS: [(&str, &str); 4] = [("opus", "Opus"), ("sonnet", "Sonnet"), ("haiku", "Haiku"), ("fable", "Fable")];
const CLAUDE_EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];
/// 覚える会話の数の上限（見ている会話だけ来る＝数は小さい）。
const KEEP_MAX: usize = 128;

/// 会話ごとの「替え方」と今の値（この接続の分だけ）。
#[derive(Debug, Default)]
pub struct CmSt {
    how: HashMap<String, String>,
    cur: HashMap<String, (Option<String>, Option<String>)>,
    /// 会話ごとの今の権限と、今選べる権限（`cmp`・サーバー）。
    perm: HashMap<String, (Option<String>, Vec<String>)>,
    /// 権限を替える頼み（`cmperm`）を送って、訳（`cmsaid`）を待っている会話＝訳の字を権限の言い方にする（モデルの頼みを送ったら外す）。
    ask_perm: HashSet<String>,
}

impl CmSt {
    /// 会話の今のモデル・強さ（`cm` が来ていれば）。引き継ぎの最初の値に使う。
    pub fn cur_of(&self, lid: &str) -> Option<(Option<String>, Option<String>)> {
        self.cur.get(lid).cloned()
    }

    /// 会話の今の権限（`cmp` が来ていて、知っている語なら）。引き継ぎの最初の値に使う。
    pub fn perm_of(&self, lid: &str) -> Option<m::PermissionMode> {
        self.perm.get(lid).and_then(|(cur, _)| cur.as_deref()).and_then(mode_of)
    }

    /// つながりが切れた・つなぎ直した（接続ごとに言い直してもらう）。
    pub fn on_down(&mut self) {
        self.how.clear();
        self.cur.clear();
        self.perm.clear();
        self.ask_perm.clear();
    }
}

/// サーバーの `cmsaid` の語 → 画面の字（`ok` と、替える物が `cli opts` の表の CLI の会話の `ok`＝覚えた値で次の文から効く）。
pub fn said(word: &str, how: Option<&str>) -> (String, bool) {
    let live = how.is_some_and(|h| !matches!(h, "claude" | "no"));
    match word {
        "ok" if live => (t("mp.said_live").to_owned(), true),
        "ok" => (t("mp.said_ok").to_owned(), true),
        "half" => (t("mp.said_half").to_owned(), false),
        "ro" => (t("mp.ro").to_owned(), false),
        "badopt" => (t("mp.badopt").to_owned(), false),
        "noadd" => (t("mp.waiting").to_owned(), false),
        "running" => (t("mp.running").to_owned(), false),
        "unknown" => (t("mp.unknown").to_owned(), false),
        "busy" => (t("mp.busy").to_owned(), false),
        "stop" => (t("mp.stop").to_owned(), false),
        "gone" => (t("mp.gone").to_owned(), false),
        w => (super::words::unk("mp.said_fail", w), false),
    }
}

/// 権限を替えた時の `cmsaid` の語 → 画面の字（モデルの `said` の権限版）。
pub fn said_perm(word: &str) -> (String, bool) {
    match word {
        "ok" => (t("mp.perm_said_ok").to_owned(), true),
        "ro" => (t("mp.perm_ro").to_owned(), false),
        "badopt" => (t("mp.perm_badopt").to_owned(), false),
        "deelev" => (t("mp.perm_deelev").to_owned(), false),
        "noadd" => (t("mp.waiting").to_owned(), false),
        "running" => (t("mp.running").to_owned(), false),
        "unknown" => (t("mp.unknown").to_owned(), false),
        "busy" => (t("mp.busy").to_owned(), false),
        "stop" => (t("mp.stop").to_owned(), false),
        "gone" => (t("mp.gone").to_owned(), false),
        w => (super::words::unk("mp.perm_said_fail", w), false),
    }
}

/// サーバーの権限の語 → 画面の型。知らない語は None。
fn mode_of(word: &str) -> Option<m::PermissionMode> {
    match word {
        "ask" => Some(m::PermissionMode::AskEach),
        "auto" => Some(m::PermissionMode::Auto),
        "plan" => Some(m::PermissionMode::Plan),
        _ => None,
    }
}

impl PcState {
    /// サーバーの行（`cm`・`cmt`・`cmp`・`cmsaid`）を受ける。言わない接続（古いサーバー）の行は覚えない。
    pub(super) fn on_cm(&mut self, msg: Msg, out: &mut Vec<Effect>) {
        if !self.caps.as_ref().is_some_and(|c| c.can_cm()) {
            return;
        }
        if self.cm.how.len() > KEEP_MAX || self.cm.cur.len() > KEEP_MAX || self.cm.perm.len() > KEEP_MAX {
            self.cm.on_down();
        }
        match msg {
            Msg::CmHow { lid, how } => {
                if self.cm.how.insert(lid, how.clone()).as_deref() != Some(how.as_str()) {
                    self.dirty = true;
                }
            }
            Msg::CmCur { lid, model, effort } => {
                if self.cm.cur.insert(lid, (model.clone(), effort.clone())) != Some((model, effort)) {
                    self.dirty = true;
                }
            }
            Msg::CmPerm { lid, cur, opts } => {
                if self.caps.as_ref().is_some_and(|c| c.can_cmperm()) && self.cm.perm.insert(lid, (cur.clone(), opts.clone())) != Some((cur, opts)) {
                    self.dirty = true;
                }
            }
            Msg::CmSaid { lid, word } => {
                let (text, ok) = if self.cm.ask_perm.remove(&lid) { said_perm(&word) } else { said(&word, self.cm.how.get(&lid).map(String::as_str)) };
                out.push(band(text, ok));
                self.dirty = true;
            }
            _ => {}
        }
    }

    /// 入力欄の下に出すモデル・エフォートの選び（見ている会話・`cmt` が来た会話だけ・古いサーバーは灰色で訳）。
    pub fn model_pick(&self, lid: &str) -> Option<m::ModelPick> {
        let mut pick = self.model_pick_models(lid)?;
        pick.perm = self.perm_pick(lid);
        Some(pick)
    }

    /// 権限の選び（caps `cmperm` を言うサーバーで、`cmp` が来た会話だけ）。選べる物が無い・考え中・答え待ちは灰色で訳。
    fn perm_pick(&self, lid: &str) -> Option<m::PermPick> {
        if !self.caps.as_ref().is_some_and(|c| c.can_cmperm()) {
            return None;
        }
        let (cur, opts) = self.cm.perm.get(lid)?;
        let mut options: Vec<m::PermissionMode> = opts.iter().filter_map(|w| mode_of(w)).collect();
        options.sort_by_key(|p| p.order());
        let cur = cur.as_deref().and_then(mode_of);
        let why = if options.is_empty() {
            Some(t("mp.perm_ro").to_owned())
        } else if self.cli_held_target(lid) {
            // 入力欄は出ているが今は動いていない会話（印 b が無い）: 打つ先が無いので、先に灰色にして訳を言う
            Some(t("mp.not_running").to_owned())
        } else {
            match self.sessions.iter().find(|s| s.lid == lid).map(|s| self.session_state(s)) {
                Some(m::SessionState::Working) => Some(t("mp.running").to_owned()),
                Some(m::SessionState::Waiting) => Some(t("mp.waiting").to_owned()),
                _ => None,
            }
        };
        Some(m::PermPick { options, cur, why })
    }

    fn model_pick_models(&self, lid: &str) -> Option<m::ModelPick> {
        let caps = self.caps.as_ref().filter(|c| c.can_conv())?;
        let grey = |why: String| Some(m::ModelPick { why: Some(why), ..m::ModelPick::default() });
        if !caps.can_cm() {
            return grey(t("mp.old_server").to_owned());
        }
        let how = self.cm.how.get(lid)?;
        if how == "no" || !self.can_allows(lid, |c| c.model) {
            return grey(t("mp.ro").to_owned());
        }
        let models: Vec<m::ModelOpt> = if how == "claude" {
            CLAUDE_MODELS.iter().map(|(id, label)| m::ModelOpt { id: (*id).to_owned(), label: (*label).to_owned(), efforts: CLAUDE_EFFORTS.iter().map(|e| (*e).to_owned()).collect() }).collect()
        } else {
            match self.opts.get(how.as_str()) {
                Some(o) => o.models.iter().map(|x| m::ModelOpt { id: x.id.clone(), label: if x.name.is_empty() { x.id.clone() } else { x.name.clone() }, efforts: x.efforts.clone() }).collect(),
                None => vec![],
            }
        };
        if models.is_empty() {
            return grey(t("mp.no_table").to_owned());
        }
        let (model, effort) = self.cm.cur.get(lid).cloned().unwrap_or((None, None));
        // サーバーの今の値（claude-opus-5-5 など）は、選び肢の id（opus）へ寄せる
        let model = model.map(|v| models.iter().find(|x| v == x.id || v.starts_with(&format!("claude-{}", x.id))).map(|x| x.id.clone()).unwrap_or(v));
        // 考え中・答え待ちは替えない（サーバーが `running`・`noadd` で断る＝先に灰色にして訳）。動いていない会話（打つ先が無い）も同じ
        let why = if self.cli_held_target(lid) { Some(t("mp.not_running").to_owned()) } else { None };
        let why = why.or_else(|| match self.sessions.iter().find(|s| s.lid == lid).map(|s| self.session_state(s)) {
            Some(m::SessionState::Working) => Some(t("mp.running").to_owned()),
            Some(m::SessionState::Waiting) => Some(t("mp.waiting").to_owned()),
            _ => None,
        });
        Some(m::ModelPick { models, model, effort, why, perm: None })
    }

    /// モデル・エフォートを替える（`cmset2`）。送る前に、サーバーが言う替え方・表で確かめる（外れはサーバーが `badopt` で断る）。
    pub fn act_set_model(&mut self, lid: &str, model: Option<&str>, effort: Option<&str>) -> Vec<Effect> {
        let Some(pick) = self.model_pick(lid) else { return vec![band(t("mp.ro"), false)] };
        if let Some(why) = pick.why {
            return vec![band(why, false)];
        }
        let Ok(cmd) = proto::cmd_cmset2(lid, model, effort) else { return vec![band(t("mp.badopt"), false)] };
        let mut out = Vec::new();
        if !self.send(&cmd, &mut out) {
            return vec![band(t("act.not_sent"), false)];
        }
        self.cm.ask_perm.remove(lid);
        out
    }

    /// 権限を替える（`cmperm`）。送る前に、サーバーが言った選べる物で確かめる（灰色の間・表の外は送らず訳を出す）。訳はサーバーの `cmsaid`。
    pub fn act_set_perm(&mut self, lid: &str, perm: m::PermissionMode) -> Vec<Effect> {
        let Some(pp) = self.model_pick(lid).and_then(|p| p.perm) else { return vec![band(t("mp.perm_ro"), false)] };
        if let Some(why) = pp.why {
            return vec![band(why, false)];
        }
        let Some(word) = crate::bridge::pc::token_of_perm(perm).filter(|_| pp.options.contains(&perm)) else { return vec![band(t("mp.perm_badopt"), false)] };
        let Ok(cmd) = proto::cmd_cmperm(lid, word) else { return vec![band(t("mp.perm_badopt"), false)] };
        let mut out = Vec::new();
        if !self.send(&cmd, &mut out) {
            return vec![band(t("act.not_sent"), false)];
        }
        self.cm.ask_perm.insert(lid.to_owned());
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use super::super::pc::tests::{LID, caps_all, msg, session};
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

    /// 替え方が `claude` ならサーバーの固定の表・CLI の種類なら `cli opts` の表・`no` は灰色で訳。古いサーバーは灰色で訳。替える頼みは `cmset2`。
    #[test]
    fn the_model_pick_comes_from_the_receivers_how_and_table_and_is_grey_when_it_cant_change() {
        // 古いサーバー（cmany を言わない）: 灰色で訳（黙って欠けさせない）
        let old = pc_with(&["model"]);
        let p = old.model_pick(LID).expect("訳を出す");
        assert!(p.models.is_empty() && p.why.as_deref() == Some(t("mp.old_server")));
        let mut pc = pc_with(&["model", "cmany"]);
        assert!(pc.model_pick(LID).is_none(), "替え方が来るまでは出さない");
        feed(&mut pc, &format!("cmt {LID} claude"));
        feed(&mut pc, &format!("cm {LID} claude-opus-5-5 high"));
        let p = pc.model_pick(LID).unwrap();
        assert_eq!(p.models.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["opus", "sonnet", "haiku", "fable"]);
        assert_eq!((p.model.as_deref(), p.effort.as_deref(), p.why.as_deref()), (Some("opus"), Some("high"), None), "claude-opus-5-5 は opus へ寄せる");
        // 替える: cmset2（モデルだけ・強さだけ）
        let fx = pc.act_set_model(LID, Some("sonnet"), None);
        assert_eq!(sent(&fx), vec![format!("cmset2 {LID} sonnet -")]);
        let fx = pc.act_set_model(LID, None, Some("low"));
        assert_eq!(sent(&fx), vec![format!("cmset2 {LID} - low")]);
        // 訳（cmsaid）は帯に
        let fx = feed(&mut pc, &format!("cmsaid {LID} running"));
        assert!(fx.iter().any(|e| matches!(e, Effect::Band(b) if b.text == t("mp.running"))));
        // 替えられない種類
        feed(&mut pc, &format!("cmt {LID} no"));
        let p = pc.model_pick(LID).unwrap();
        assert!(p.models.is_empty() && p.why.as_deref() == Some(t("mp.ro")));
        assert!(sent(&pc.act_set_model(LID, Some("opus"), None)).is_empty(), "灰色の間は送らない");
        // CLI の種類: サーバーの表から（その種類の models・efforts）
        feed(&mut pc, &format!("cmt {LID} ccli"));
        assert_eq!(pc.model_pick(LID).unwrap().why.as_deref(), Some(t("mp.no_table")), "表がまだ無い");
        pc.opts.insert("ccli".into(), proto::CliOpts { kind: "ccli".into(), models: vec![proto::OptModel { id: "m1".into(), name: "M1".into(), efforts: vec!["low".into(), "high".into()], def_effort: None }], def_model: Some("m1".into()), perms: vec![] });
        let p = pc.model_pick(LID).unwrap();
        assert_eq!((p.models[0].id.as_str(), p.models[0].efforts.len(), p.why.as_deref()), ("m1", 2, None));
        // 切れたら覚えを捨てる
        pc.on_event(Event::State(State::Down), Instant::now());
        assert!(pc.cm.how.is_empty());
    }

    /// 権限も替えられる。選べる物は `cmp` が言う物だけ・今の権限を覚える・灰色で訳（選べる物なし・考え中）・訳は権限の言い方。
    #[test]
    fn the_permission_pick_follows_cmp_and_is_grey_when_it_cant_change() {
        use m::PermissionMode as P;
        // 言わないサーバー（cmperm なし）: 権限の選びは出さない・頼みも送らない
        let mut old = pc_with(&["model", "cmany"]);
        feed(&mut old, &format!("cmt {LID} claude"));
        feed(&mut old, &format!("cmp {LID} ask ask,auto,plan"));
        assert!(old.model_pick(LID).unwrap().perm.is_none());
        assert!(!old.caps.as_ref().unwrap().allows(&format!("cmperm {LID} ask")));
        let mut pc = pc_with(&["model", "cmany", "cmperm"]);
        feed(&mut pc, &format!("cmt {LID} claude"));
        assert!(pc.model_pick(LID).unwrap().perm.is_none(), "cmp が来るまでは出さない");
        feed(&mut pc, &format!("cmp {LID} plan plan,ask,auto"));
        let pp = pc.model_pick(LID).unwrap().perm.unwrap();
        assert_eq!((pp.options.clone(), pp.cur, pp.why.clone()), (vec![P::Plan, P::AskEach, P::Auto], Some(P::Plan), None), "並びは 計画・毎回聞く・自動");
        // 替える: cmperm（選べる物の外・形の外は送らず訳）
        assert_eq!(sent(&pc.act_set_perm(LID, P::Auto)), vec![format!("cmperm {LID} auto")]);
        assert!(sent(&pc.act_set_perm(LID, P::AcceptEdits)).is_empty());
        feed(&mut pc, &format!("cmp {LID} plan ask,plan"));
        let fx = pc.act_set_perm(LID, P::Auto);
        assert!(sent(&fx).is_empty() && matches!(&fx[0], Effect::Band(b) if b.text == t("mp.perm_badopt") && !b.ok), "選べる物に無い");
        // 訳（cmsaid）は権限の言い方（モデルの頼みを送ったらモデルの言い方へ戻る）
        assert_eq!(sent(&pc.act_set_perm(LID, P::AskEach)).len(), 1);
        let fx = feed(&mut pc, &format!("cmsaid {LID} deelev"));
        assert!(fx.iter().any(|e| matches!(e, Effect::Band(b) if b.text == t("mp.perm_deelev") && !b.ok)));
        assert_eq!(sent(&pc.act_set_perm(LID, P::AskEach)).len(), 1);
        let fx = feed(&mut pc, &format!("cmsaid {LID} ok"));
        assert!(fx.iter().any(|e| matches!(e, Effect::Band(b) if b.text == t("mp.perm_said_ok") && b.ok)));
        assert_eq!(sent(&pc.act_set_perm(LID, P::AskEach)).len(), 1);
        assert_eq!(sent(&pc.act_set_model(LID, Some("opus"), None)).len(), 1, "モデルの頼み");
        let fx = feed(&mut pc, &format!("cmsaid {LID} ro"));
        assert!(fx.iter().any(|e| matches!(e, Effect::Band(b) if b.text == t("mp.ro"))), "モデルの訳に戻る");
        // 灰色: 選べる物が無い（cmp が -）・ro
        feed(&mut pc, &format!("cmp {LID} - -"));
        let pp = pc.model_pick(LID).unwrap().perm.unwrap();
        assert!(pp.options.is_empty() && pp.why.as_deref() == Some(t("mp.perm_ro")) && pp.cur.is_none());
        assert!(sent(&pc.act_set_perm(LID, P::Plan)).is_empty());
        // 考え中は灰色で訳（running）・答え待ちは waiting
        feed(&mut pc, &format!("cmp {LID} ask ask,auto,plan"));
        msg(&mut pc, Msg::ConvStart { lid: LID.into(), epoch: 1 }, Instant::now());
        msg(&mut pc, Msg::ConvState { epoch: 1, state: proto::ConvState::Busy }, Instant::now());
        let pp = pc.model_pick(LID).unwrap().perm.unwrap();
        assert_eq!(pp.why.as_deref(), Some(t("mp.running")));
        assert!(sent(&pc.act_set_perm(LID, P::Auto)).is_empty());
        // 切れたら覚えを捨てる
        pc.on_event(Event::State(State::Down), Instant::now());
        assert!(pc.cm.perm.is_empty() && pc.cm.ask_perm.is_empty());
    }

    #[test]
    fn said_words_are_plain_and_a_live_cli_ok_says_the_value_applies_from_the_next_message() {
        assert_eq!(said("ok", Some("claude")), (t("mp.said_ok").to_owned(), true));
        assert_eq!(said("ok", Some("ccli")), (t("mp.said_live").to_owned(), true));
        assert_eq!(said("running", None).0, t("mp.running"));
        assert!(!said("noadd", None).1);
        assert!(said("zzz", None).0.contains("原因が分かりませんでした") && !said("zzz", None).0.contains("zzz"), "知らない語は字に出さない");
        assert_eq!(super::super::words::code_of(&said("zzz", None).0).as_deref(), Some("zzz"), "語は乗せた時の説明だけ");
    }
}
