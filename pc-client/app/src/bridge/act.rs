//! 画面の頼み（`Action`）→ サーバーの命令。1台ぶんの状態（`PcState`）の上で働く。入出力なし（命令は `Effect::Send` で返す）。
//!
//! | Action | 命令 |
//! |---|---|
//! | Send | `csay <会話> <字> b`（前のウィンドウへ戻す・スマホと同じ） |
//! | SendLater | 預かる（止まって 2 秒落ち着いたら `csay`・スマホの「後で送る」と同じ） |
//! | QueueRemove・QueueMove | 預かった「後で送る」の並びを直す（サーバーへは何も送らない） |
//! | QueueNow | 預かった1つを、止まるのを待たず `csay`（サーバーが断ったら元の番へ戻して訳を帯に出す） |
//! | Stop | `cli stop <会話>`（CLI の会話だけ） |
//! | Perm | `cli perm <会話> <p番> y\|n`（この会話の間は許可＝今回だけと同じ・断る一言は止まってから `csay`）。`cli permk` に allow_session・note がある問いは `allow_session`・`reject_once <一言>` |
//! | Plan | `cli perm`（承認＝y・直してもらう＝n ＋ 一言を止まってから `csay`） |
//! | Ask | 返事のカードのボタン＝`say <札> <釦> <言葉>`／choices の問い＝`choose <番号> <n>`（CLI の会話の選択式はサーバーの段3 待ち） |
//! | Reply | `csay <会話> <言葉> b` |
//! | NewSession・Handoff | `cli new2`（無ければ `cli new`） |
//! | OpenOnPc | `front <会話>`（訳 `fronted` が帯に出る） |
//! | OpenTerminal | `topen <会話> auto`（caps `topen`・訳 `topened` が帯に出る） |

use super::pc::*;
use crate::model::{self as m, AskAnswer, PermAnswer, PermissionMode, PlanAnswer};
use pc_core::proto;
use std::time::Instant;
use pc_core::i18n::{t as tr, tf};

/// 新しい会話の頼み（画面の `Action::NewSession` / `Handoff` を PC ごとに直した形）。
#[derive(Debug, Clone)]
pub struct NewReq {
    pub ai: m::AiKind,
    pub folder: String,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub permission: PermissionMode,
    /// 新しい Antigravity の会話の「オーケストラ」（最初の文の頭に `/boost `・`/swarm ` を付ける）。
    pub orchestra: m::Orchestra,
    pub text: String,
}

fn err(s: impl Into<String>) -> Vec<Effect> {
    vec![band(s, false)]
}

fn cmd_err(e: proto::CmdError, what: &str) -> Vec<Effect> {
    err(tf("act.make_fail", &[("what", &(what).to_string()), ("e", &(e).to_string())]))
}

fn not_sent() -> &'static str {
    tr("act.not_sent")
}
fn queue_changed() -> &'static str {
    tr("act.queue_changed")
}
fn not_yet() -> &'static str {
    tr("act.not_yet")
}

impl PcState {
    // ------------------------------------------------------------ 打つ・後で送る・止める

    pub fn act_send(&mut self, lid: &str, text: &str, later: bool, now: Instant) -> Vec<Effect> {
        let t = proto::clean_text(text);
        if t.is_empty() {
            return err(tr("act.empty"));
        }
        // 頭が @ / ! の文は断る。ただし Claude のアプリの会話の「/」は、サーバーが言った一覧にある名前の時だけ通す（サーバーも同じ照らしをする）
        if self.cli_say_shown(lid) && self.cli_say_bad(lid, &t) {
            return vec![band(super::words::csaid_cli("unsafe").0, false)]; // サーバーと同じ検査（改行・各行の頭の / @ ! #・C1）＝送らずに訳を出す
        }
        if proto::say_unsafe(&t) && !self.slash_allowed(lid, &t) {
            let why = if self.cli_say_shown(lid) { super::words::csaid_cli("unsafe") } else { super::words::csaid("unsafe", false, None) };
            return vec![band(why.0, false)];
        }
        if !self.caps.as_ref().is_some_and(|c| c.can_say()) || self.conn != Conn::Up {
            return err(tr("act.no_server_type"));
        }
        if let Err(e) = proto::cmd_csay(lid, &t, true) {
            return match e {
                proto::CmdError::TooLong => err(tf("act.too_long", &[("max", &(proto::SAY_MAX).to_string()), ("now", &(proto::utf16_len(&t)).to_string())])),
                e => cmd_err(e, tr("act.what_send")),
            };
        }
        // 印 b が外れている間（道具の実行待ちの途中など）の CLI の会話: サーバーへは送らず、会話ごとに 1 つ預かる（印 b が付いたらすぐ送る）
        // サーバーの預かり（caps srvq・srvq 1 を言えた）の間は PC 版で預からずにすぐ送る（サーバーが預かって区切りで送る）
        // 並んだ文が残る会話の「後で送る」は、追い越さないようその後ろへ（区切り待ち・サーバーの預かりへは回さない）
        let behind = later && self.convs.get(lid).is_some_and(|c| !c.queued.is_empty());
        if !behind && !self.srvq && self.cli_held_target(lid) {
            if self.convs.get(lid).is_some_and(|c| c.held.is_some()) {
                return err(tr("act.waiting_break_one"));
            }
            self.hold(lid, t, now, None);
            return vec![band(tr("act.waiting_break"), true)];
        }
        // 考え中の CLI の会話（印 l）は PC 版で預からずサーバーへすぐ送る（サーバーが差し込むか預かる）
        // 考え中の裏の会話も同じ（Claude Code が預かって作業の区切りで読む）
        let later = behind || (later && !self.srvq && !self.cli_qb(lid) && !(self.is_live(lid) && self.caps.as_ref().is_some_and(|c| c.can_cli_queue())));
        if later {
            let c = self.conv_entry(lid);
            c.queue_insert(c.queued.len(), t, false);
            c.dirty = true;
            let paused = (0..c.queued.len()).any(|i| c.queue_paused(i));
            self.dirty = true;
            return vec![band(if paused { tr("act.behind_paused") } else { tr("act.held_later") }, true)];
        }
        if self.say_wait.contains_key(lid) {
            return err(tr("act.prev_pending"));
        }
        let mut out = Vec::new();
        let cmd = self.csay_line(lid, &t).expect("上で確かめた");
        if !self.send(&cmd, &mut out) {
            return err(not_sent());
        }
        // 送った瞬間に会話の末尾へ「送信中」で出す（サーバーから本物の塊が届いたら置き換わる）
        let pend = self.add_pending(lid, &t);
        self.say_wait.insert(lid.to_owned(), SayWait { kind: SayKind::User { empty: false }, at: now, cs_at: self.cs_count(lid), pend: Some(pend), cli: self.is_cli_say(lid) });
        out
    }

    // ------------------------------------------------------------ 転送（caps xfwd・cfwd・cfwdd）

    /// 会話の返事の字を、同じ PC の別の会話へ転送する（`cfwd <送り元> <送り先> <字>`・送り先を選んだらそのまま送る）。
    /// 送らない物: サーバーが `xfwd` を言わない・つながっていない／空／同じ会話／この PC の会話でない・`can` が `send` を言わない送り先／長すぎる字。
    /// 結果はサーバーの `cfwdd` の訳（`on_cfwdd`・ok＝「<題> へ転送しました」・cut＝サーバーが印と引用を足した後で長さの上限を越えた末尾を切った）が帯に出る。
    /// 事前の長さの検査は本文だけ（`SAY_MAX`）＝引用で増える分はサーバーが切って `cut` で知らせる（端末はサーバーの作りを真似て数えない）。
    pub fn act_forward(&mut self, from: &str, to: &str, text: &str) -> Vec<Effect> {
        if !self.caps.as_ref().is_some_and(|c| c.can_xfwd()) || self.conn != Conn::Up {
            return err(tr("act.fwd_no_server"));
        }
        let t = proto::clean_text(text);
        if t.is_empty() {
            return err(tr("act.fwd_empty"));
        }
        if from == to {
            return err(tr("act.fwd_same"));
        }
        // 会話どうしの転送は同じ PC の中だけ・送り先はサーバーが `send` を言う会話だけ
        if !self.owns(from) || !self.owns(to) {
            return err(tr("act.fwd_other_pc"));
        }
        if !self.can.get(to).is_some_and(|c| c.send) {
            return err(tf("act.fwd_cant", &[("to", &(self.session_title(to).filter(|s| !s.is_empty()).unwrap_or(tr("act.that_chat"))).to_string())]));
        }
        let cmd = match proto::cmd_cfwd(from, to, &t) {
            Ok(c) => c,
            Err(proto::CmdError::TooLong) => {
                return err(tf("act.fwd_too_long", &[("max", &(proto::SAY_MAX).to_string()), ("now", &(proto::utf16_len(&t)).to_string())]));
            }
            Err(e) => return cmd_err(e, tr("act.what_forward")),
        };
        let mut out = Vec::new();
        if !self.send(&cmd, &mut out) {
            return err(not_sent());
        }
        out
    }

    // ------------------------------------------------------------ 並んだ文（後で送る）の直し・今すぐ・消す

    /// 並んだ文の `index` 番が `text` ならその番・並びが変わっていれば同じ字の最初の番（無ければ None）。
    fn queue_slot(&self, lid: &str, index: usize, text: &str) -> Option<usize> {
        let q = &self.convs.get(lid)?.queued;
        if q.get(index).is_some_and(|t| t == text) { Some(index) } else { q.iter().position(|t| t == text) }
    }

    pub fn act_queue_remove(&mut self, lid: &str, index: usize, text: &str) -> Vec<Effect> {
        let Some(i) = self.queue_slot(lid, index, text) else { return err(queue_changed()) };
        let c = self.conv_entry(lid);
        c.queue_take(i);
        c.dirty = true;
        self.dirty = true;
        vec![]
    }

    pub fn act_queue_move(&mut self, lid: &str, from: usize, to: usize, text: &str) -> Vec<Effect> {
        let Some(i) = self.queue_slot(lid, from, text) else { return err(queue_changed()) };
        let c = self.conv_entry(lid);
        let (t, paused) = c.queue_take(i);
        c.queue_insert(to, t, paused);
        c.dirty = true;
        self.dirty = true;
        vec![]
    }

    /// 並んだ文を止まるのを待たずに送る（`csay`）。サーバーが断ったら（考え中・別の送信の最中など）並びの元の番へ戻して訳を出す（`on_csaid`）。
    pub fn act_queue_now(&mut self, lid: &str, index: usize, text: &str, now: Instant) -> Vec<Effect> {
        let Some(i) = self.queue_slot(lid, index, text) else { return err(queue_changed()) };
        if self.say_wait.contains_key(lid) {
            return err(tr("act.prev_pending_keep"));
        }
        if !self.caps.as_ref().is_some_and(|c| c.can_say()) || self.conn != Conn::Up {
            return err(tr("act.no_server_type_keep"));
        }
        let t = text.to_owned();
        let Ok(cmd) = self.csay_line(lid, &t) else { return err(tr("act.cant_send_keep")) };
        let mut out = Vec::new();
        if !self.send(&cmd, &mut out) {
            return err(not_sent());
        }
        let c = self.conv_entry(lid);
        let (_, paused) = c.queue_take(i);
        c.dirty = true;
        self.dirty = true;
        let pend = self.add_pending(lid, &t);
        self.say_wait.insert(lid.to_owned(), SayWait { kind: SayKind::Now { text: t, index: i, paused }, at: now, cs_at: self.cs_count(lid), pend: Some(pend), cli: self.is_cli_say(lid) });
        out
    }

    /// サーバーの預かりの 1 件を取り消す（`Del`）・今すぐ送信（`Now`）・止めた会話の預かりを戻す（`Go`＝今すぐ送る）・作業を止めて送信（`Stop`＝`Now` が `confirm` と返った後の確かめを通った時だけ）。
    /// `edit`＝取り消せたら文を入力欄へ戻す（訳 `qed` が来てから）。送っている最中の物・もう無い物は頼まない（画面が古い）。
    pub fn act_srvq(&mut self, lid: &str, id: &str, kind: super::words::SrvAsk, edit: bool) -> Vec<Effect> {
        let Some(it) = self.srvq_items.get(lid).and_then(|v| v.iter().find(|x| x.id == id)).cloned() else {
            return err(tr("act.already_sent"));
        };
        if it.state == proto::SrvState::Sending {
            return err(tr("act.sending_now"));
        }
        if !self.srvq || self.conn != Conn::Up {
            return err(not_sent());
        }
        use super::words::SrvAsk;
        let cmd = match kind {
            SrvAsk::Go => proto::cmd_srvq_go(id),
            SrvAsk::Stop => proto::cmd_srvq_stop(id),
            _ => proto::cmd_srvq_ask(id, kind == SrvAsk::Now),
        };
        let Ok(cmd) = cmd else { return err(tr("act.cant_handle")) };
        let mut out = Vec::new();
        if !self.send(&cmd, &mut out) {
            return err(not_sent());
        }
        self.srvq_asked.insert(id.to_owned(), (kind, ((edit && kind == SrvAsk::Del) || kind == SrvAsk::Now).then(|| (lid.to_owned(), it.text.clone()))));
        out
    }

    /// PC で開いたままの画面（ダイアログ）をサーバーに閉じてもらって預かりを送る（`clidlg <会話> close`・caps `clidlg`・訳は `cli did <会話> dlg <語>`）。
    /// 預かりが `dialog` で待っている会話だけ（画面が古ければ頼まない）。
    pub fn act_srvq_close(&mut self, lid: &str) -> Vec<Effect> {
        if !self.caps.as_ref().is_some_and(|c| c.can_clidlg()) || !self.srvq || self.conn != Conn::Up {
            return err(not_sent());
        }
        if !self.srvq_items.get(lid).is_some_and(|v| v.iter().any(|x| x.state == proto::SrvState::Wait && x.why == "dialog")) {
            return err(tr("act.already_sent"));
        }
        let Ok(cmd) = proto::cmd_clidlg_close(lid) else { return err(tr("act.bad_number")) };
        let mut out = Vec::new();
        if self.send(&cmd, &mut out) { out } else { err(not_sent()) }
    }

    /// 頭が「/」の文が、この会話の「/」の一覧にある名前で始まるか（サーバーの `slash_ok` と同じ照らし）。
    /// 一覧を返す会話だけ: Claude のアプリの会話（caps `slash`）と、CLI の会話（caps `slash2`・一覧が空の会話は通さない）・送れる Codex のアプリの会話（caps `slash3`）。
    /// Antigravity のアプリの会話はサーバーが断る。
    fn slash_allowed(&self, lid: &str, t: &str) -> bool {
        let Some(caps) = self.caps.as_ref() else { return false };
        match self.slash_kind(lid) {
            SlashKind::ClaudeApp if caps.can_slash() => {}
            SlashKind::Cli if caps.can_slash2() => {}
            SlashKind::CliSay if caps.can_cli_say2() => {}
            SlashKind::CodexApp if caps.can_slash3() => {}
            _ => return false,
        }
        let s = t.trim();
        if !s.starts_with('/') || s.chars().any(|c| c != '\n' && (c as u32) < 0x20) {
            return false;
        }
        // 「/」の直後が名前（空白が入ると名前にならない）
        let name = s[1..].split(char::is_whitespace).next().unwrap_or("");
        self.convs.get(lid).and_then(|c| c.slash.as_ref()).is_some_and(|(_, v)| v.iter().any(|i| i.name == name))
    }

    /// 「PC で開く」: `front <会話>`（Claude のアプリの会話を PC の前に出す）。効かない会話（CLI・エージェント等）はサーバーの訳（`fronted cli` 等）がそのまま帯に出る。
    pub fn act_front(&mut self, lid: &str, now: Instant) -> Vec<Effect> {
        if !proto::valid_lid(lid) {
            return err(tr("act.bad_number"));
        }
        let mut out = Vec::new();
        let Ok(cmd) = proto::cmd_front(lid) else { return err(tr("act.bad_number")) };
        if !self.send(&cmd, &mut out) {
            return err(tr("act.no_front"));
        }
        self.front_wait.insert(lid.to_owned(), now);
        out
    }

    /// 「ターミナルで開く」: `topen <会話> auto`（PC の画面にターミナルのウィンドウを開いてその会話を続ける・caps `topen`）。開き方はサーバーが決め、訳（`topened`）が帯に出る。
    pub fn act_topen(&mut self, lid: &str, now: Instant) -> Vec<Effect> {
        let Ok(cmd) = proto::cmd_topen(lid, false) else { return err(tr("act.bad_number")) };
        if !self.caps.as_ref().is_some_and(|c| c.can_topen()) {
            return err(tr("act.no_topen_old"));
        }
        // サーバーがカードの `can` を言っていて、そのカードに `topen` が無ければ送らない（ボタンも出さない＝`handoffs`）
        if !self.can_allows(lid, |c| c.topen) {
            return err(tr("act.no_topen_chat"));
        }
        let mut out = Vec::new();
        if !self.send(&cmd, &mut out) {
            return err(tr("act.no_topen"));
        }
        self.topen_wait.insert(lid.to_owned(), now);
        out
    }

    /// 流れの頭の「もっと前を読む」: `cmore <会話> <番> <今の一番古い通し> 80`（caps `cmore`・追っている会話だけ）。
    /// 返事待ち・始めまで持っている・持ちきれない時は何もしない。送れなければ訳を会話に残す（頭の行に出る）。
    pub fn act_more(&mut self, lid: &str, now: Instant) -> Vec<Effect> {
        let Some(epoch) = self.epochs.epoch_of(lid) else { return vec![] };
        if !self.caps.as_ref().is_some_and(|c| c.can_more()) {
            return err(tr("act.no_more"));
        }
        let seq = {
            let Some(c) = self.convs.get_mut(lid) else { return vec![] };
            c.more_expire(now);
            if c.more.asked.is_some() || c.more.top || c.older.len() >= KEEP_OLDER {
                return vec![];
            }
            let Some(seq) = c.oldest_seq() else { return vec![] };
            seq
        };
        let Ok(cmd) = proto::cmd_cmore(lid, epoch, seq, proto::MORE_ASK) else { return vec![] };
        let mut out = Vec::new();
        let sent = self.send(&cmd, &mut out);
        if let Some(c) = self.convs.get_mut(lid) {
            if sent {
                c.more.asked = Some((seq, now));
                c.more.err = None;
                c.more.incoming.clear();
            } else {
                c.more.err = Some("send".into());
            }
            c.dirty = true;
        }
        self.dirty = true;
        out
    }

    pub fn act_stop(&mut self, lid: &str) -> Vec<Effect> {
        // 入力欄を出している印 `b` の CLI の会話（裏の会話）も止められる
        let bg = self.caps.as_ref().is_some_and(|c| c.can_cli_stop()) && self.cli_say_shown(lid);
        if !self.is_live(lid) && !bg {
            return err(tr("act.cant_stop_cli_only"));
        }
        // サーバーがカードの `can` を言っていて、そのカードに `stop` が無ければ送らない
        if !self.can_allows(lid, |c| c.stop) {
            return err(tr("act.cant_stop"));
        }
        let Ok(cmd) = proto::cmd_cli_stop(lid) else { return err(tr("act.bad_number")) };
        let mut out = Vec::new();
        if self.send(&cmd, &mut out) { out } else { err(tr("act.no_stop_cmd")) }
    }

    // ------------------------------------------------------------ 許可・計画

    /// 許可の問い（番）へ答える。`plan`＝計画のカードから。`session`＝「この会話の間は許可」を押した。
    fn answer_perm(&mut self, lid: &str, card_id: &str, allowed: bool, note: Option<&str>, plan: bool, session: bool) -> Vec<Effect> {
        // サーバーがカードの `can` を言っていて、そのカードに `perm` が無ければ答えを送らない（ボタンも出さない＝`pending_cards`）
        if !self.can_allows(lid, |c| c.perm) {
            return err(tr("act.no_perm_pc"));
        }
        let Some((rid, text)) = self.convs.get(lid).and_then(|c| c.perm.clone()) else {
            return err(tr("act.question_gone"));
        };
        if rid != card_id {
            return err(tr("act.question_gone"));
        }
        // permk に allow_session があれば「この会話の間は許可」をそのまま・note があれば断る一言を
        // 問いへの答えに載せる（AI へ理由として届く＝止まってから csay で送り直さない）。無い問いは今まで通り y|n（＋一言は後から csay）
        let c0 = self.convs.get(lid).expect("上で見つけた");
        let session_sent = session && allowed && !plan && c0.perm_offers(&rid, "allow_session");
        let note_trim = note.map(str::trim).filter(|n| !n.is_empty());
        let note_sent = !allowed && !plan && note_trim.is_some() && c0.perm_offers(&rid, "note");
        let cmd = if session_sent {
            proto::cmd_cli_perm_kind(lid, &rid, "allow_session", None)
        } else if note_sent {
            proto::cmd_cli_perm_kind(lid, &rid, "reject_once", note_trim)
        } else {
            proto::cmd_cli_perm(lid, &rid, allowed)
        };
        let Ok(mut cmd) = cmd else { return err(tr("act.bad_question_number")) };
        // サーバーが caps `permmark` を言う時は、見ている問いの字の印を付ける（サーバーの今の問いと違えば答えない）
        if self.caps.as_ref().is_some_and(|c| c.can_permmark()) {
            cmd = format!("{cmd} m:{}", proto::text_mark(&text));
        }
        let mut out = Vec::new();
        if !self.send(&cmd, &mut out) {
            return err(not_sent());
        }
        let (tool, body) = proto::perm_parts(&text);
        let answer = if session_sent {
            PermAnswer::AllowSession
        } else if allowed {
            PermAnswer::Allow
        } else {
            PermAnswer::Deny(note.unwrap_or("").to_owned())
        };
        let plan_card = self.plan_card_ok(lid);
        {
            let c = self.convs.get_mut(lid).expect("上で見つけた");
            let anchor = c.blocks.last().map(|b| b.seq).unwrap_or(0);
            let mut block = perm_block(&rid, tool, body, Some(answer), plan_card);
            block.ms = c.blocks.last().map(|b| b.ms as i64).unwrap_or(0);
            c.done_cards.push(DoneCard { anchor, block });
            c.perm = None;
            let note = if note_sent { None } else { note.map(str::trim).filter(|n| !n.is_empty()).map(str::to_owned) };
            if let Some(n) = &note {
                c.follow.push(n.clone());
            }
            // 答えの訳（cli did）は送った順に来る＝順に並べて持つ（届かなかったらこの問いのカードだけ答え未了へ戻す）
            c.perm_waits.push(PermWait { rid: rid.clone(), text: text.clone(), note, allowed, plan, session, session_sent, typed: (!allowed).then(|| note_trim.map(str::to_owned)).flatten() });
            c.dirty = true;
        }
        self.dirty = true;
        out
    }

    pub fn act_perm(&mut self, lid: &str, card_id: &str, answer: &PermAnswer) -> Vec<Effect> {
        match answer {
            PermAnswer::Allow => self.answer_perm(lid, card_id, true, None, false, false),
            PermAnswer::AllowSession => self.answer_perm(lid, card_id, true, None, false, true),
            PermAnswer::Deny(why) => self.answer_perm(lid, card_id, false, Some(why), false, false),
        }
    }

    pub fn act_plan(&mut self, lid: &str, card_id: &str, answer: &PlanAnswer) -> Vec<Effect> {
        match answer {
            PlanAnswer::Approve => self.answer_perm(lid, card_id, true, None, true, false),
            PlanAnswer::Revise(note) => self.answer_perm(lid, card_id, false, Some(note), true, false),
        }
    }

    /// 画面に出した中身（`mark`）が、今の許可・計画の問いと違う。問いが無い・番が違う時は false（`answer_perm` が「もう無い」を言う）。
    pub(super) fn question_changed(&self, lid: &str, card_id: &str, mark: u64, plan: bool) -> bool {
        let Some((rid, text)) = self.convs.get(lid).and_then(|c| c.perm.as_ref()) else { return false };
        let (tool, body) = proto::perm_parts(text);
        rid == card_id && mark != if plan { m::content_mark(&[body]) } else { m::content_mark(&[tool, body]) }
    }

    /// 画面に出した返事・質問のカード（`mark`＝問いと選択肢）が、今のカードと違う・もう無い（無いカードの返事をふつうの発言として送らない）。
    pub(super) fn reply_changed(&self, card_id: &str, mark: u64) -> bool {
        self.reply_now(card_id).is_none_or(|(question, options)| mark != m::reply_mark(&question, &options))
    }

    /// 返事のカードの今の（問い, 選択肢）。
    fn reply_now(&self, card_id: &str) -> Option<(String, Vec<String>)> {
        match card_id.split_once('-') {
            Some(("reply", n)) => n.parse::<u64>().ok().and_then(|id| self.replies.get(&id)).map(|x| (if x.r.question.is_empty() { x.r.summary.clone() } else { x.r.question.clone() }, x.r.options.clone())),
            Some(("choice", n)) => n.parse::<u64>().ok().and_then(|id| self.choice.as_ref().filter(|c| c.id == id)).map(|c| (c.question.clone(), c.options.clone())),
            _ => None,
        }
    }

    // ------------------------------------------------------------ 選択式・返事のボタン

    pub fn act_ask(&mut self, lid: &str, card_id: &str, answers: &[AskAnswer]) -> Vec<Effect> {
        let Some(a) = answers.first() else { return err(tr("act.empty_answer")) };
        let (id, source_reply) = match card_id.split_once('-') {
            Some(("reply", n)) => (n.parse::<u64>().ok(), true),
            Some(("choice", n)) => (n.parse::<u64>().ok(), false),
            _ => (None, false),
        };
        let Some(id) = id else { return err(not_yet()) };
        let options: Vec<String> = if source_reply {
            self.replies.get(&id).map(|x| x.r.options.clone()).unwrap_or_default()
        } else {
            self.choice.as_ref().filter(|c| c.id == id).map(|c| c.options.clone()).unwrap_or_default()
        };
        if options.is_empty() {
            return err(tr("act.question_gone2"));
        }
        let other = a.other.as_deref().map(str::trim).filter(|t| !t.is_empty());
        let cmd = match (a.chosen.first(), other, source_reply) {
            (Some(&n), None, true) if n < options.len() && n <= 9 => proto::cmd_say(id, Some(n as u8), &options[n], true),
            (_, Some(t), true) => proto::cmd_say(id, None, &proto::clean_text(t), true),
            (Some(&n), None, false) if n <= 9 => proto::cmd_choose(id, n as u8),
            (_, Some(_), false) => return err(tr("act.no_free_text")),
            _ => return err(tr("act.out_of_range")),
        };
        let cmd = match cmd {
            Ok(c) => c,
            Err(e) => return cmd_err(e, tr("act.what_choose")),
        };
        let mut out = Vec::new();
        if !self.send(&cmd, &mut out) {
            return err(tr("act.no_choose_cmd"));
        }
        // 「その他」に打った文は、断られた時（`said`）に入力欄へ戻せるよう覚える
        match other.filter(|_| source_reply) {
            Some(t) => self.said_typed.insert(id, (lid.to_owned(), t.to_owned())),
            None => self.said_typed.remove(&id),
        };
        // 答え済みのカードにして残す
        let (title, question) = if source_reply {
            self.replies.get(&id).map(|x| (x.r.title.clone(), if x.r.question.is_empty() { x.r.summary.clone() } else { x.r.question.clone() })).unwrap_or_default()
        } else {
            self.choice.as_ref().map(|c| (c.title.clone(), c.question.clone())).unwrap_or_default()
        };
        let seq = if source_reply { super::conv::SEQ_REPLY } else { super::conv::SEQ_CHOICE } | id;
        let c = self.conv_entry(lid);
        let anchor = c.blocks.last().map(|b| b.seq).unwrap_or(0);
        c.answered.insert(card_id.to_owned());
        let q = m::AskQuestion {
            header: title.chars().take(20).collect(),
            question,
            options: options.iter().map(|o| m::AskOption { label: o.clone(), description: String::new() }).collect(),
            multi: false,
            allow_other: false,
        };
        c.done_cards.push(DoneCard {
            anchor,
            block: m::Block { seq, ms: 0, kind: m::BlockKind::Ask(m::AskCard { id: card_id.to_owned(), questions: vec![q], answers: Some(answers.to_vec()) }) },
        });
        c.dirty = true;
        self.dirty = true;
        out
    }

    pub fn act_reply(&mut self, lid: &str, card_id: &str, text: &str, now: Instant) -> Vec<Effect> {
        let (question, options): (String, Vec<String>) = self.reply_now(card_id).unwrap_or_default();
        let mut out = self.act_send(lid, text, false, now);
        // 送れた（命令が出た）時だけ、ボタンを押した済みにして残す
        if out.iter().any(|e| matches!(e, Effect::Send(_))) {
            if let Some(w) = self.say_wait.get_mut(lid) {
                w.kind = SayKind::Reply(card_id.to_owned());
            }
            let seq = card_seq(card_id);
            let c = self.conv_entry(lid);
            let anchor = c.blocks.last().map(|b| b.seq).unwrap_or(0);
            c.answered.insert(card_id.to_owned());
            c.done_cards.push(DoneCard {
                anchor,
                block: m::Block { seq, ms: 0, kind: m::BlockKind::Reply(m::ReplyButtons { id: card_id.to_owned(), question, options, sent: Some(text.to_owned()) }) },
            });
            c.dirty = true;
            self.dirty = true;
        }
        out.retain(|e| !matches!(e, Effect::Band(b) if b.ok));
        out
    }

    // ------------------------------------------------------------ 新しい会話

    pub fn act_new(&mut self, req: &NewReq, now: Instant) -> Vec<Effect> {
        let Some(kind) = kind_of_ai(&req.ai) else {
            return err(tr("act.ai_not_start"));
        };
        let kind = kind.as_str();
        let Some(caps) = self.caps.clone().filter(|_| self.conn == Conn::Up) else { return err(tr("act.not_connected_start")) };
        if !caps.can_cli() {
            return err(tr("act.no_new_cli"));
        }
        if self.dirs.as_ref().is_some_and(|d| !d.kinds.iter().any(|k| k.kind == kind && k.auth != proto::CliAuth::NoLogin)) {
            return err(tf("act.cli_unusable", &[("ai", &(req.ai.label()).to_string())]));
        }
        if self.new_wait.is_some() {
            return err(tr("act.starting_busy"));
        }
        let text = proto::clean_text(&req.text);
        if text.is_empty() {
            return err(tr("act.first_message"));
        }
        // サーバーの表にある値だけ送る（無い・形の違う値は「既定」にする）
        let table = self.opts.get(kind).filter(|o| !o.models.is_empty());
        let model = req.model.as_deref().filter(|v| proto::opt_value_ok(v)).filter(|v| table.is_some_and(|o| o.model(v).is_some())).map(str::to_owned);
        let effort = req
            .effort
            .as_deref()
            .filter(|v| proto::opt_value_ok(v) && model.is_some())
            .filter(|v| table.is_some_and(|o| o.efforts_for(model.as_deref()).iter().any(|x| x == v)))
            .map(str::to_owned);
        // 権限: 毎回聞く（ask）はいつでも・それ以外はサーバーの表が言う物だけ（表がまだ無い間は計画だけ）
        let Some(perm) = token_of_perm(req.permission) else {
            return err(tr("act.no_accept_edits"));
        };
        let perm_ok = perm == "ask"
            || match self.opts.get(kind).filter(|o| !o.perms.is_empty()) {
                Some(o) => o.perms.iter().any(|p| p == perm),
                None => perm == "plan",
            };
        if !perm_ok {
            return err(tf("act.perm_unavailable", &[("perm", &(req.permission.label()).to_string())]));
        }
        // 「オーケストラ」: 新しい会話の最初の文の頭に `/boost `・`/swarm ` を付けて始める（サーバーの表の `orch` が言う語だけ・
        // 表が無いサーバーは今まで通り Antigravity だけ＝サーバー・caps `agyboost`）
        let sent = match req.orchestra {
            m::Orchestra::None => text.clone(),
            o if self.orchestras_for(kind).contains(&o) => {
                format!("{}{text}", if o == m::Orchestra::Boost { proto::BOOST_PREFIX } else { proto::SWARM_PREFIX })
            }
            _ => return err(tr("act.no_orch")),
        };
        let cmd = if caps.can_clinew2() {
            proto::cmd_cli_new2(kind, &req.folder, model.as_deref(), effort.as_deref(), perm, &sent)
        } else if model.is_none() && effort.is_none() && perm == "ask" {
            proto::cmd_cli_new(kind, &req.folder, &sent)
        } else {
            return err(tr("act.no_opts"));
        };
        let cmd = match cmd {
            Ok(c) => c,
            Err(proto::CmdError::TooLong) => return err(tf("act.start_too_long", &[("max", &(proto::SAY_MAX).to_string())])),
            Err(e) => return cmd_err(e, tr("act.what_start")),
        };
        let mut out = Vec::new();
        if !self.send(&cmd, &mut out) {
            return err(not_sent());
        }
        self.new_wait = Some(NewWait { kind: kind.to_owned(), typed: text.clone(), from: None, text, at: now, alias: None });
        out.push(band(tr("act.starting"), true));
        out
    }

    // ------------------------------------------------------------ 新しいフォルダ

    /// 作業フォルダの選びで新しいフォルダを作る（`cli mkdir <親|-> <名前>`・caps `climkdir`・親 None ＝ホーム）。
    /// 送れない時・断った時は帯と画面（`Effect::Mkdir`）の両方へ訳を返す（ダイアログの「作成中」を戻す）。結果は `on_mkdird`。
    pub fn act_mkdir(&mut self, parent: Option<&str>, name: &str, now: Instant) -> Vec<Effect> {
        let fail = |text: String| vec![band(text.clone(), false), Effect::Mkdir { ok: false, path: None, text }];
        let Some(caps) = self.caps.clone().filter(|_| self.conn == Conn::Up) else { return fail(tr("act.mkdir_not_connected").to_owned()) };
        if !caps.can_cli_mkdir() {
            return fail(tr("act.mkdir_old").to_owned());
        }
        if self.mkdir_wait.is_some() {
            return fail(tr("act.mkdir_busy").to_owned());
        }
        let cmd = match proto::cmd_cli_mkdir(parent, name) {
            Ok(c) => c,
            Err(proto::CmdError::BadName) => return fail(proto::check_folder_name_at(parent.is_none(), name).err().map(|e| e.to_string()).unwrap_or_default()),
            Err(e) => return fail(tf("act.mkdir_fail", &[("e", &(e).to_string())])),
        };
        let mut out = Vec::new();
        if !self.send(&cmd, &mut out) {
            return fail(not_sent().to_owned());
        }
        self.mkdir_wait = Some(now);
        out.push(band(tr("act.mkdir_making"), true));
        out
    }

    // ------------------------------------------------------------ 内側の道具

    pub(super) fn conv_entry(&mut self, lid: &str) -> &mut Conv {
        self.convs.entry(lid.to_owned()).or_insert_with(|| Conv { dirty: true, ..Conv::default() })
    }

    /// 答えに失敗した返事のカードを、もう一度押せる形に戻す。
    pub(super) fn undo_card(&mut self, lid: &str, card_id: &str) {
        if let Some(c) = self.convs.get_mut(lid) {
            c.answered.remove(card_id);
            c.done_cards.retain(|d| !card_matches(&d.block, card_id));
            c.dirty = true;
        }
        self.dirty = true;
    }
}

fn card_matches(b: &m::Block, card_id: &str) -> bool {
    match &b.kind {
        m::BlockKind::Ask(c) => c.id == card_id,
        m::BlockKind::Reply(c) => c.id == card_id,
        _ => false,
    }
}

fn card_seq(card_id: &str) -> u64 {
    match card_id.split_once('-') {
        Some(("reply", n)) => super::conv::SEQ_REPLY | n.parse::<u64>().unwrap_or(0),
        Some(("choice", n)) => super::conv::SEQ_CHOICE | n.parse::<u64>().unwrap_or(0),
        _ => super::conv::SEQ_REPLY,
    }
}

#[cfg(test)]
mod tests {
    use super::super::pc::tests::*;
    use super::*;
    use pc_core::link::{Event, State};
    use pc_core::proto::{BlockKind as PK, Msg};
    use std::time::Duration;

    fn sends(fx: &[Effect]) -> Vec<String> {
        fx.iter().filter_map(|e| if let Effect::Send(s) = e { Some(s.clone()) } else { None }).collect()
    }

    fn bands(fx: &[Effect]) -> Vec<(String, bool)> {
        fx.iter().filter_map(|e| if let Effect::Band(b) = e { Some((b.text.clone(), b.ok)) } else { None }).collect()
    }

    fn ready(now: Instant) -> PcState {
        let (mut pc, _) = up(now);
        msg(&mut pc, Msg::Sessions(vec![session(LID, "会話A", 5)]), now);
        msg(&mut pc, Msg::ConvStart { lid: LID.into(), epoch: 1 }, now);
        msg(&mut pc, Msg::Block(blk(1, 1, PK::User, "やって")), now);
        msg(&mut pc, Msg::ConvState { epoch: 1, state: proto::ConvState::Idle }, now);
        pc
    }

    #[test]
    fn send_makes_csay_waits_for_csaid_and_reports() {
        let now = Instant::now();
        let mut pc = ready(now);
        let fx = pc.act_send(LID, "こんにちは\r\n世界", false, now);
        let cmds = sends(&fx);
        assert_eq!(cmds.len(), 1);
        assert!(cmds[0].starts_with(&format!("csay {LID} ")) && cmds[0].ends_with(" b"), "{}", cmds[0]);
        // 答え待ちの間は2本目を打たない
        let fx = pc.act_send(LID, "もう一つ", false, now);
        assert!(sends(&fx).is_empty() && !bands(&fx)[0].1);
        // csaid ok で帯に「送りました」・会話は忙しいと見る
        let fx = msg(&mut pc, Msg::Csaid { lid: LID.into(), word: "ok".into(), head: None }, now);
        assert_eq!(bands(&fx), vec![("PC へ送りました".to_owned(), true)]);
        assert_eq!(pc.convs[LID].state, Some(proto::ConvState::Busy));
        // 失敗の語は成功にならない
        pc.act_send(LID, "x", false, now);
        let fx = msg(&mut pc, Msg::Csaid { lid: LID.into(), word: "running".into(), head: None }, now);
        assert!(!bands(&fx)[0].1 && bands(&fx)[0].0.contains("考え中"));
    }

    #[test]
    fn send_refuses_unsafe_long_and_unconnected() {
        let now = Instant::now();
        let mut pc = ready(now);
        let fx = pc.act_send(LID, "/clear", false, now);
        assert!(!bands(&fx)[0].1 && sends(&fx).is_empty(), "頭が / の文は PC の欄で命令になる");
        assert!(pc.act_send(LID, "@file", false, now).iter().all(|e| !matches!(e, Effect::Send(_))));
        let fx = pc.act_send(LID, &"あ".repeat(1001), false, now);
        assert!(bands(&fx)[0].0.contains("長すぎ") && sends(&fx).is_empty());
        assert!(!bands(&pc.act_send(LID, "   ", false, now))[0].1);
        pc.on_event(Event::State(State::Down), now);
        let fx = pc.act_send(LID, "こんにちは", false, now);
        assert!(sends(&fx).is_empty() && !bands(&fx)[0].1);
    }

    #[test]
    fn later_goes_straight_to_a_cliq_receiver_for_live_conversations() {
        // 考え中の CLI の会話の「後で送る」は PC 版で預からずサーバーへすぐ送る（サーバーが差し込むか預かる）
        let now = Instant::now();
        let mut pc = ready(now);
        let mut c = caps_all();
        c.0.push("cliq".into());
        msg(&mut pc, Msg::Caps(c), now);
        msg(&mut pc, Msg::ConvState { epoch: 1, state: proto::ConvState::Busy }, now);
        let fx = pc.act_send(LID, "考え中に", true, now);
        assert_eq!(sends(&fx).len(), 1, "{fx:?}");
        assert!(sends(&fx)[0].starts_with(&format!("csay {LID} ")));
        assert!(pc.detail(LID, 0).unwrap().queued.is_empty(), "PC 版では預からない");
        assert_eq!(super::super::words::csaid("later", false, None), ("考え中のため、PC が預かりました（答えが終わったら送ります）".to_owned(), true));
    }

    const Q1: &str = "0123456789ab";
    const Q2: &str = "0123456789ac";
    const Q3: &str = "0123456789ad";

    fn srv_item(id: &str, state: proto::SrvState, why: &str, now: bool, text: &str) -> Msg {
        Msg::SrvQ(proto::SrvItem { lid: LID.into(), id: id.into(), state, at: 1, why: why.into(), now, text: text.into() })
    }

    fn srvq_ready(now: Instant) -> (PcState, Vec<Effect>) {
        let mut pc = ready(now);
        let mut c = caps_all();
        c.0.push("srvq".into());
        let fx = msg(&mut pc, Msg::Caps(c), now);
        (pc, fx)
    }

    #[test]
    fn a_srvq_receiver_holds_busy_text_and_shows_every_devices_queue() {
        // サーバーの預かり（caps srvq）: srvq 1 を言い、作業中の「後で送る」も PC 版で預からずにすぐ送る（サーバーが預かる＝閉じても送られる）
        let now = Instant::now();
        let (mut pc, fx) = srvq_ready(now);
        assert!(sends(&fx).iter().any(|s| s == "srvq 1"), "{fx:?}");
        assert!(pc.srvq);
        msg(&mut pc, Msg::ConvState { epoch: 1, state: proto::ConvState::Busy }, now);
        let fx = pc.act_send(LID, "あとで", true, now);
        assert_eq!(sends(&fx).len(), 1, "{fx:?}");
        assert!(sends(&fx)[0].starts_with(&format!("csay {LID} ")));
        assert!(pc.detail(LID, 0).unwrap().queued.is_empty(), "PC 版では預からない");
        let fx = msg(&mut pc, Msg::Csaid { lid: LID.into(), word: "queued".into(), head: None }, now);
        assert_eq!(bands(&fx), vec![("作業中のため、PC が預かりました（区切りが付いたら送信します）".to_owned(), true)]);
        assert!(pc.convs[LID].pending.is_empty(), "仮の表示は外す（預かりのカードに出る）");
        // サーバーの今の預かり（スマホが預けた物も）: qn が来るまで出さない・並びはサーバーの順
        msg(&mut pc, srv_item(Q1, proto::SrvState::Wait, "", true, "あとで"), now);
        msg(&mut pc, srv_item(Q2, proto::SrvState::Failed, "gone", false, "電話から"), now);
        assert!(pc.detail(LID, 0).unwrap().srv_queued.is_empty(), "qn まで出さない");
        msg(&mut pc, Msg::SrvQList { lid: LID.into(), ids: vec![Q1.into(), Q2.into()] }, now);
        let d = pc.detail(LID, 0).unwrap().srv_queued;
        assert_eq!(d.iter().map(|q| q.text.as_str()).collect::<Vec<_>>(), ["あとで", "電話から"]);
        assert!(d[0].can_now && !d[0].failed && d[1].failed && !d[1].can_now);
        assert_eq!(d[1].note, "送れませんでした（会話がありません）");
        // 送れた＝qn から外れる（q は来ない）
        msg(&mut pc, Msg::SrvQList { lid: LID.into(), ids: vec![Q2.into()] }, now);
        assert_eq!(pc.detail(LID, 0).unwrap().srv_queued.len(), 1, "残りは前に受けた q のまま");
        msg(&mut pc, Msg::SrvQList { lid: LID.into(), ids: vec![] }, now);
        assert!(pc.detail(LID, 0).unwrap().srv_queued.is_empty());
        // 「満杯」は送れなかった訳
        pc.act_send(LID, "多すぎ", true, now);
        let fx = msg(&mut pc, Msg::Csaid { lid: LID.into(), word: "full".into(), head: None }, now);
        assert!(!bands(&fx)[0].1 && bands(&fx)[0].0.contains("いっぱい"), "{fx:?}");
    }

    #[test]
    fn srvq_cancel_edit_and_steer_ask_the_receiver_and_edit_restores_only_after_ok() {
        let now = Instant::now();
        let (mut pc, _) = srvq_ready(now);
        msg(&mut pc, srv_item(Q1, proto::SrvState::Wait, "", true, "割り込む文"), now);
        msg(&mut pc, srv_item(Q2, proto::SrvState::Wait, "", false, "直す文"), now);
        msg(&mut pc, srv_item(Q3, proto::SrvState::Sending, "", false, "送信中の文"), now);
        msg(&mut pc, Msg::SrvQList { lid: LID.into(), ids: vec![Q1.into(), Q2.into(), Q3.into()] }, now);
        use super::super::words::SrvAsk;
        let fx = pc.act_srvq(LID, Q1, SrvAsk::Now, false);
        assert_eq!(sends(&fx), vec![format!("qnow {Q1}")]);
        let fx = msg(&mut pc, Msg::SrvQDid { id: Q1.into(), word: "ok".into() }, now);
        assert_eq!(bands(&fx), vec![("今の作業に差し込みました".to_owned(), true)]);
        // 編集: 外せた訳が来てから入力欄へ戻す（送っている最中・送れた後は戻さない）
        let fx = pc.act_srvq(LID, Q2, SrvAsk::Del, true);
        assert_eq!(sends(&fx), vec![format!("qdel {Q2}")]);
        assert!(!fx.iter().any(|e| matches!(e, Effect::Restore { .. })), "まだ戻さない");
        let fx = msg(&mut pc, Msg::SrvQDid { id: Q2.into(), word: "busy".into() }, now);
        assert!(!fx.iter().any(|e| matches!(e, Effect::Restore { .. })) && !bands(&fx)[0].1, "外せなければ戻さない: {fx:?}");
        pc.act_srvq(LID, Q2, SrvAsk::Del, true);
        let fx = msg(&mut pc, Msg::SrvQDid { id: Q2.into(), word: "ok".into() }, now);
        assert!(fx.iter().any(|e| matches!(e, Effect::Restore { session, text } if session == LID && text == "直す文")), "{fx:?}");
        // 頼んでいない訳は使わない・送信中の物・もう無い物は頼まない
        assert!(msg(&mut pc, Msg::SrvQDid { id: Q3.into(), word: "ok".into() }, now).is_empty());
        let fx = pc.act_srvq(LID, Q3, SrvAsk::Del, false);
        assert!(sends(&fx).is_empty() && !bands(&fx)[0].1);
        // 作業を止めて送る会話（ACP の CLI・Antigravity）: 今すぐ送信は confirm が返る＝止めずに画面で確かめる・確かめた後の qstop で止めて送る
        let fx = pc.act_srvq(LID, Q2, SrvAsk::Now, false);
        assert_eq!(sends(&fx), vec![format!("qnow {Q2}")]);
        let fx = msg(&mut pc, Msg::SrvQDid { id: Q2.into(), word: "confirm".into() }, now);
        assert!(fx.iter().any(|e| matches!(e, Effect::StopAsk { session, id, text } if session == LID && id == Q2 && text == "直す文")), "{fx:?}");
        assert!(bands(&fx).is_empty(), "確かめる前は帯に出さない: {fx:?}");
        let fx = pc.act_srvq(LID, Q2, SrvAsk::Stop, false);
        assert_eq!(sends(&fx), vec![format!("qstop {Q2}")]);
        let fx = msg(&mut pc, Msg::SrvQDid { id: Q2.into(), word: "ok".into() }, now);
        assert_eq!(bands(&fx), vec![("作業を止めて送信しました".to_owned(), true)]);
        let fx = pc.act_srvq(LID, "0123456789ff", SrvAsk::Del, false);
        assert!(sends(&fx).is_empty() && !bands(&fx)[0].1);
    }

    #[test]
    fn a_held_queue_after_stop_shows_the_note_and_send_now_asks_qgo() {
        // 止めるボタンで止めた会話の預かり（hold）: 字は「止めたので…」・「今すぐ送る」は qgo
        use super::super::words::SrvAsk;
        let now = Instant::now();
        let (mut pc, _) = srvq_ready(now);
        msg(&mut pc, srv_item(Q1, proto::SrvState::Held, "", false, "止めた後"), now);
        msg(&mut pc, Msg::SrvQList { lid: LID.into(), ids: vec![Q1.into()] }, now);
        let d = pc.detail(LID, 0).unwrap().srv_queued;
        assert!(d[0].held && !d[0].can_now);
        assert_eq!(d[0].note, "止めたので預かりを止めています（送る・キャンセル）");
        let fx = pc.act_srvq(LID, Q1, SrvAsk::Go, false);
        assert_eq!(sends(&fx), vec![format!("qgo {Q1}")]);
        let fx = msg(&mut pc, Msg::SrvQDid { id: Q1.into(), word: "ok".into() }, now);
        assert_eq!(bands(&fx), vec![("預かりを戻しました（区切りで送信します）".to_owned(), true)]);
    }

    /// caps の語（cbq・presence・alias・keepalive）を見たら、接続ごとに `X 1` を 1 行ずつ言う（言わないサーバーには言わない・つなぎ直したら言い直す）。
    #[test]
    fn the_1_89_4_words_are_declared_once_per_connection_only_for_the_caps_the_receiver_says() {
        let now = Instant::now();
        let all = ["cbq 1", "presence 1", "alias 1", "keepalive 1"];
        let mut pc = ready(now);
        let mut c = caps_all();
        c.0.extend(["clisay", "cbq", "presence", "alias", "keepalive"].map(String::from));
        let fx = msg(&mut pc, Msg::Caps(c.clone()), now);
        let s = sends(&fx);
        for w in all {
            assert_eq!(s.iter().filter(|x| *x == w).count(), 1, "{w}: {s:?}");
            assert!(c.allows(w), "関所を通る: {w}");
        }
        pc.on_event(Event::State(State::Down), now);
        pc.on_event(Event::State(State::Up), now);
        let fx = msg(&mut pc, Msg::Caps(c), now);
        for w in all {
            assert_eq!(sends(&fx).iter().filter(|x| *x == w).count(), 1, "つなぎ直しで言い直す: {w}");
        }
        // 言わないサーバー（caps に無い）へは送らない・関所も通さない
        let (mut old, fx) = (ready(now), Vec::<Effect>::new());
        let fx2 = msg(&mut old, Msg::Caps(caps_all()), now);
        assert!(fx.is_empty() && !sends(&fx2).iter().any(|x| all.contains(&x.as_str())), "{fx2:?}");
        assert!(!caps_all().allows("presence 1") && !caps_all().allows("alias 1"));
    }

    #[test]
    fn clidlg_1_is_said_on_every_connection_to_a_receiver_that_has_clidlg_before_the_queue_and_never_to_others() {
        // `clidlg 1` を言った接続にだけ新しい語（dialog・pcwait 等）が返る＝つなぐたびに、預かり（srvq 1）より先に言う
        let now = Instant::now();
        let mut pc = ready(now);
        let mut c = caps_all();
        c.0.push("srvq".into());
        c.0.push("clidlg".into());
        let fx = msg(&mut pc, Msg::Caps(c.clone()), now);
        let s = sends(&fx);
        let (a, b) = (s.iter().position(|x| x == "clidlg 1"), s.iter().position(|x| x == "srvq 1"));
        assert!(a.is_some() && b.is_some() && a < b, "{s:?}");
        assert_eq!(s.iter().filter(|x| *x == "clidlg 1").count(), 1);
        // つなぎ直した接続でも言い直す（接続ごとに覚える）
        pc.on_event(Event::State(State::Down), now);
        pc.on_event(Event::State(State::Up), now);
        let fx = msg(&mut pc, Msg::Caps(c), now);
        assert_eq!(sends(&fx).iter().filter(|x| *x == "clidlg 1").count(), 1);
        // clidlg を言わないサーバー（古い・srvq だけ）へは送らない
        let (_, fx) = srvq_ready(now);
        assert!(!sends(&fx).iter().any(|x| x.starts_with("clidlg")), "{fx:?}");
    }

    #[test]
    fn a_queue_waiting_on_a_dialog_says_so_offers_close_and_send_and_shows_the_reply() {
        // 預かりの訳 dialog＝「PC で画面（ダイアログ）が開いています」＋「閉じて送る」（caps clidlg・clidlg <会話> close）・pcwait は言い方だけ
        let now = Instant::now();
        let mut pc = ready(now);
        let mut c = caps_all();
        c.0.push("srvq".into());
        c.0.push("clidlg".into());
        msg(&mut pc, Msg::Caps(c), now);
        msg(&mut pc, srv_item(Q1, proto::SrvState::Wait, "dialog", false, "画面の後"), now);
        msg(&mut pc, srv_item(Q2, proto::SrvState::Wait, "pcwait", false, "答え待ち"), now);
        msg(&mut pc, srv_item(Q3, proto::SrvState::Wait, "noadd", false, "選ぶ画面"), now);
        msg(&mut pc, Msg::SrvQList { lid: LID.into(), ids: vec![Q1.into(), Q2.into(), Q3.into()] }, now);
        let d = pc.detail(LID, 0).unwrap().srv_queued;
        assert_eq!((d[0].note.as_str(), d[0].can_close), ("PC で画面（ダイアログ）が開いています", true));
        assert_eq!((d[1].note.as_str(), d[1].can_close), ("PC で答えが要る画面です", false), "答えが要る画面は閉じない");
        assert!(d[2].note.starts_with("送れずに待っています（") && !d[2].can_close, "{}", d[2].note);
        let fx = pc.act_srvq_close(LID);
        assert_eq!(sends(&fx), vec![format!("clidlg {LID} close")]);
        let fx = msg(&mut pc, Msg::CliDid { lid: LID.into(), what: proto::CliDid::Dlg, word: "ok".into() }, now);
        assert_eq!(bands(&fx), vec![("画面を閉じて送りました".to_owned(), true)]);
        let fx = msg(&mut pc, Msg::CliDid { lid: LID.into(), what: proto::CliDid::Dlg, word: "pcwait".into() }, now);
        assert!(!bands(&fx)[0].1 && bands(&fx)[0].0.contains("答えが要る画面"), "{fx:?}");
        // サーバーが返す語は全部、送っていない訳（none＝もう開いていない＝そのまま送る側だけ成功）
        for (w, ok) in [("none", true), ("gone", false), ("pcterm", false), ("busy", false), ("stop", false), ("slow", false), ("error", false)] {
            let fx = msg(&mut pc, Msg::CliDid { lid: LID.into(), what: proto::CliDid::Dlg, word: w.into() }, now);
            assert_eq!(bands(&fx)[0].1, ok, "{w}: {fx:?}");
            assert!(!bands(&fx)[0].0.contains("原因が分かりませんでした"), "{w} は専用の訳がある");
        }
        // 10 分以上続いたら知らせを足す
        let later = pc.detail(LID, 11 * 60_000 + 1).unwrap().srv_queued;
        assert!(later[0].stale && later[0].note.contains("11 分以上続いています"), "{}", later[0].note);
        assert!(!later[2].note.is_empty());
        // サーバーが clidlg を言わない・預かりに dialog が無い時は頼まない
        let (mut old, _) = srvq_ready(now);
        msg(&mut old, srv_item(Q1, proto::SrvState::Wait, "dialog", false, "画面の後"), now);
        msg(&mut old, Msg::SrvQList { lid: LID.into(), ids: vec![Q1.into()] }, now);
        assert!(!old.detail(LID, 0).unwrap().srv_queued[0].can_close);
        assert!(sends(&old.act_srvq_close(LID)).is_empty());
        assert!(sends(&pc.act_srvq_close("local_bad")).is_empty());
    }

    #[test]
    fn an_old_receiver_without_srvq_keeps_later_text_in_the_pc_client() {
        // srvq を言わないサーバー: srvq 1 を言わない・今まで通り PC 版が預かる・q の行は使わない
        let now = Instant::now();
        let (mut pc, fx) = up(now);
        assert!(!sends(&fx).iter().any(|s| s.starts_with("srvq")) && !pc.srvq);
        let mut pc2 = ready(now);
        msg(&mut pc2, Msg::ConvState { epoch: 1, state: proto::ConvState::Busy }, now);
        let fx = pc2.act_send(LID, "あとで", true, now);
        assert!(sends(&fx).is_empty());
        assert_eq!(pc2.detail(LID, 0).unwrap().queued, vec!["あとで"]);
        msg(&mut pc, srv_item(Q1, proto::SrvState::Wait, "", false, "x"), now);
        msg(&mut pc, Msg::SrvQList { lid: LID.into(), ids: vec![Q1.into()] }, now);
        assert!(pc.srvq_items.is_empty(), "srvq 1 を言っていない接続の行は使わない");
    }

    #[test]
    fn later_is_queued_and_sent_only_after_idle_settles_one_at_a_time() {
        let now = Instant::now();
        let mut pc = ready(now);
        msg(&mut pc, Msg::ConvState { epoch: 1, state: proto::ConvState::Busy }, now);
        let fx = pc.act_send(LID, "あとで1", true, now);
        pc.act_send(LID, "あとで2", true, now);
        assert!(sends(&fx).is_empty() && bands(&fx)[0].1);
        assert_eq!(pc.detail(LID, 0).unwrap().queued, vec!["あとで1", "あとで2"]);
        let mut fx = vec![];
        pc.tick(now + Duration::from_secs(5), &mut fx);
        assert!(sends(&fx).is_empty(), "考え中の間は送らない");
        // 止まった → 2 秒落ち着くまで待つ
        let t0 = now + Duration::from_secs(10);
        msg(&mut pc, Msg::ConvState { epoch: 1, state: proto::ConvState::Idle }, t0);
        let mut fx = vec![];
        pc.tick(t0 + Duration::from_millis(1500), &mut fx);
        assert!(sends(&fx).is_empty());
        pc.tick(t0 + Duration::from_millis(2100), &mut fx);
        let cmds = sends(&fx);
        assert_eq!(cmds.len(), 1, "{fx:?}");
        assert_eq!(pc.detail(LID, 0).unwrap().queued, vec!["あとで2"]);
        // 答えが来るまで・また忙しくなるまで次は送らない
        let mut fx = vec![];
        pc.tick(t0 + Duration::from_secs(4), &mut fx);
        assert!(sends(&fx).is_empty());
        let fx = msg(&mut pc, Msg::Csaid { lid: LID.into(), word: "ok".into(), head: None }, t0 + Duration::from_secs(4));
        assert!(bands(&fx)[0].0.contains("後で送る"));
        let mut fx = vec![];
        pc.tick(t0 + Duration::from_secs(6), &mut fx);
        assert!(sends(&fx).is_empty(), "送った直後は忙しいと見る");
        msg(&mut pc, Msg::ConvState { epoch: 1, state: proto::ConvState::Idle }, t0 + Duration::from_secs(8));
        pc.tick(t0 + Duration::from_secs(11), &mut fx);
        assert_eq!(sends(&fx).len(), 1);
    }

    #[test]
    fn perm_answer_carries_the_mark_only_to_a_receiver_that_says_permmark() {
        let now = Instant::now();
        for permmark in [false, true] {
            let mut pc = ready(now);
            if permmark {
                let caps = proto::Caps("conv convsay reply choices notify usage clilive cliagy cliauth cliauth2 cliopts clinew2 permmark".split(' ').map(String::from).collect());
                msg(&mut pc, Msg::Caps(caps), now);
            }
            msg(&mut pc, Msg::CliPerm { lid: LID.into(), rid: Some("p12".into()), text: "Bash\techo hi".into() }, now);
            let mark = if permmark { format!(" m:{}", proto::text_mark("Bash\techo hi")) } else { String::new() };
            assert_eq!(sends(&pc.act_perm(LID, "p12", &PermAnswer::Allow)), vec![format!("cli perm {LID} p12 y{mark}")]);
        }
    }

    #[test]
    fn perm_allow_deny_and_plan_send_cli_perm() {
        let now = Instant::now();
        let mut pc = ready(now);
        msg(&mut pc, Msg::CliPerm { lid: LID.into(), rid: Some("p12".into()), text: "Bash\techo hi".into() }, now);
        // 違う番の問いには答えない
        let fx = pc.act_perm(LID, "p99", &PermAnswer::Allow);
        assert!(sends(&fx).is_empty() && !bands(&fx)[0].1);
        let fx = pc.act_perm(LID, "p12", &PermAnswer::Allow);
        assert_eq!(sends(&fx), vec![format!("cli perm {LID} p12 y")]);
        // 答えたカードは答え済みで残り、新しい問いは出ていない
        let d = pc.detail(LID, 0).unwrap();
        assert!(matches!(&d.blocks.last().unwrap().kind, m::BlockKind::Permission(c) if c.answer == Some(PermAnswer::Allow)));
        let fx = msg(&mut pc, Msg::CliDid { lid: LID.into(), what: proto::CliDid::Perm, word: "ok".into() }, now);
        assert_eq!(bands(&fx), vec![("許可しました".to_owned(), true)]);
        // サーバーが問いを消しても答え済みのカードは残る
        msg(&mut pc, Msg::CliPerm { lid: LID.into(), rid: None, text: String::new() }, now);
        assert_eq!(pc.detail(LID, 0).unwrap().blocks.len(), 2);

        // 断る＋一言（止まったら送る）
        msg(&mut pc, Msg::CliPerm { lid: LID.into(), rid: Some("p13".into()), text: "Bash\trm x".into() }, now);
        let fx = pc.act_perm(LID, "p13", &PermAnswer::Deny("やめて".into()));
        assert_eq!(sends(&fx), vec![format!("cli perm {LID} p13 n")]);
        let fx = msg(&mut pc, Msg::CliDid { lid: LID.into(), what: proto::CliDid::Perm, word: "ok".into() }, now);
        assert_eq!(bands(&fx)[0].0, "拒否しました");
        assert_eq!(pc.convs[LID].follow, vec!["やめて"]);

        // この会話の間は許可は今回だけと同じ（その事を帯で言う）
        msg(&mut pc, Msg::CliPerm { lid: LID.into(), rid: Some("p14".into()), text: "Bash\tls".into() }, now);
        let fx = pc.act_perm(LID, "p14", &PermAnswer::AllowSession);
        assert_eq!(sends(&fx), vec![format!("cli perm {LID} p14 y")]);
        let fx = msg(&mut pc, Msg::CliDid { lid: LID.into(), what: proto::CliDid::Perm, word: "ok".into() }, now);
        assert!(bands(&fx)[0].0.contains("今回だけ"), "{:?}", bands(&fx));

        // 計画: 承認＝y・直してもらう＝n ＋ 一言
        msg(&mut pc, Msg::CliPerm { lid: LID.into(), rid: Some("p15".into()), text: "ExitPlanMode\t計画".into() }, now);
        let fx = pc.act_plan(LID, "p15", &PlanAnswer::Revise("ここを直して".into()));
        assert_eq!(sends(&fx), vec![format!("cli perm {LID} p15 n")]);
        assert!(matches!(&pc.detail(LID, 0).unwrap().blocks.iter().find(|b| matches!(b.kind, m::BlockKind::Plan(_))).unwrap().kind, m::BlockKind::Plan(c) if c.answer == Some(PlanAnswer::Revise("ここを直して".into()))));
        assert_eq!(pc.convs[LID].follow, vec!["やめて", "ここを直して"]);
        // 答えが gone の時は成功にしない
        msg(&mut pc, Msg::CliPerm { lid: LID.into(), rid: Some("p16".into()), text: "Bash\tls".into() }, now);
        pc.act_perm(LID, "p16", &PermAnswer::Allow);
        let fx = msg(&mut pc, Msg::CliDid { lid: LID.into(), what: proto::CliDid::Perm, word: "gone".into() }, now);
        assert!(!bands(&fx)[0].1);
    }

    #[test]
    fn hook_perm_session_and_note_go_to_server() {
        // permk に allow_session・note がある問いは、そのままサーバーへ
        let now = Instant::now();
        let mut pc = ready(now);
        let kinds = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        msg(&mut pc, Msg::CliPermKinds { lid: LID.into(), rid: "p21".into(), kinds: kinds(&["allow_once", "allow_session", "reject_once", "note"]) }, now);
        msg(&mut pc, Msg::CliPerm { lid: LID.into(), rid: Some("p21".into()), text: "Bash\tnpm test".into() }, now);
        let offered = |pc: &PcState| {
            pc.detail(LID, 0).unwrap().blocks.iter().any(|b| matches!(&b.kind, m::BlockKind::Permission(c) if c.answer.is_none() && c.session_allow_offered))
        };
        assert!(offered(&pc), "「この会話の間は許可」を出す");
        let fx = pc.act_perm(LID, "p21", &PermAnswer::AllowSession);
        assert_eq!(sends(&fx), vec![format!("cli perm {LID} p21 allow_session")]);
        let fx = msg(&mut pc, Msg::CliDid { lid: LID.into(), what: proto::CliDid::Perm, word: "ok".into() }, now);
        assert_eq!(bands(&fx), vec![("この会話の間は許可しました".to_owned(), true)]);
        assert!(matches!(&pc.detail(LID, 0).unwrap().blocks.last().unwrap().kind, m::BlockKind::Permission(c) if c.answer == Some(PermAnswer::AllowSession)));

        // 断る一言は答えに載せる（止まってから csay で送り直さない）
        msg(&mut pc, Msg::CliPermKinds { lid: LID.into(), rid: "p22".into(), kinds: kinds(&["allow_once", "reject_once", "note"]) }, now);
        msg(&mut pc, Msg::CliPerm { lid: LID.into(), rid: Some("p22".into()), text: "Write\ta.txt".into() }, now);
        assert!(!offered(&pc), "allow_session の無い問いには出さない");
        let fx = pc.act_perm(LID, "p22", &PermAnswer::Deny(" b.txt に\n書いて ".into()));
        let want = proto::cmd_cli_perm_kind(LID, "p22", "reject_once", Some("b.txt に 書いて")).unwrap();
        assert!(want.starts_with(&format!("cli perm {LID} p22 reject_once ")));
        assert_eq!(sends(&fx), vec![want]);
        let fx = msg(&mut pc, Msg::CliDid { lid: LID.into(), what: proto::CliDid::Perm, word: "ok".into() }, now);
        assert_eq!(bands(&fx)[0].0, "拒否しました");
        assert!(pc.convs[LID].follow.is_empty(), "一言は答えと一緒に届いた");
        // 一言なしの拒否は y|n のまま
        msg(&mut pc, Msg::CliPermKinds { lid: LID.into(), rid: "p23".into(), kinds: kinds(&["allow_once", "reject_once", "note"]) }, now);
        msg(&mut pc, Msg::CliPerm { lid: LID.into(), rid: Some("p23".into()), text: "Write\ta.txt".into() }, now);
        assert_eq!(sends(&pc.act_perm(LID, "p23", &PermAnswer::Deny(String::new()))), vec![format!("cli perm {LID} p23 n")]);
        msg(&mut pc, Msg::CliDid { lid: LID.into(), what: proto::CliDid::Perm, word: "ok".into() }, now);
        // 番の違う permk は使わない（今まで通り y＋帯で今回だけと言う）
        msg(&mut pc, Msg::CliPermKinds { lid: LID.into(), rid: "p99".into(), kinds: kinds(&["allow_session", "note"]) }, now);
        msg(&mut pc, Msg::CliPerm { lid: LID.into(), rid: Some("p24".into()), text: "Bash\tls".into() }, now);
        assert!(!offered(&pc));
        assert_eq!(sends(&pc.act_perm(LID, "p24", &PermAnswer::AllowSession)), vec![format!("cli perm {LID} p24 y")]);
        let fx = msg(&mut pc, Msg::CliDid { lid: LID.into(), what: proto::CliDid::Perm, word: "stop".into() }, now);
        assert_eq!(bands(&fx), vec![("サーバーの止めるスイッチがオンのため許可できません（拒否はできます）".to_owned(), false)]);
    }

    #[test]
    fn stop_only_for_cli_conversations() {
        let now = Instant::now();
        let mut pc = ready(now);
        assert_eq!(sends(&pc.act_stop(LID)), vec![format!("cli stop {LID}")]);
        let fx = msg(&mut pc, Msg::CliDid { lid: LID.into(), what: proto::CliDid::Stop, word: "ok".into() }, now);
        assert_eq!(bands(&fx), vec![("止めました".to_owned(), true)]);
        let mut s = session(LID2, "非CLI", 1);
        s.live = false;
        msg(&mut pc, Msg::Sessions(vec![session(LID, "会話A", 5), s]), now);
        let fx = pc.act_stop(LID2);
        assert!(sends(&fx).is_empty() && !bands(&fx)[0].1);
    }

    #[test]
    fn ask_uses_say_for_reply_cards_and_choose_for_choices() {
        let now = Instant::now();
        let mut pc = ready(now);
        let reply = proto::Reply { id: 9, kind: proto::ReplyKind::Ask, at: 1_796_871_600_000, mark: 'b', title: "会話A".into(), summary: "".into(), question: "どれ？".into(), body: "".into(), options: vec!["案1".into(), "案2".into()] };
        msg(&mut pc, Msg::ReplyMeta { id: 9, conv: proto::ReplyConv::Lid(LID.into()), notes: vec![] }, now);
        msg(&mut pc, Msg::Reply(reply), now);
        msg(&mut pc, Msg::Replies(vec![9]), now);
        let ans = |n: usize| vec![AskAnswer { chosen: vec![n], other: None }];
        let fx = pc.act_ask(LID, "reply-9", &ans(1));
        assert_eq!(sends(&fx).len(), 1);
        assert!(sends(&fx)[0].starts_with("say 9 1 ") && sends(&fx)[0].ends_with(" b"), "{:?}", sends(&fx));
        let d = pc.detail(LID, 1_796_871_600_000).unwrap();
        assert!(matches!(&d.blocks.last().unwrap().kind, m::BlockKind::Ask(c) if c.answers.is_some()), "答え済みで残る・もう1枚は出ない: {:?}", d.blocks.last());
        assert_eq!(d.blocks.iter().filter(|b| matches!(b.kind, m::BlockKind::Ask(_))).count(), 1);
        // 範囲の外・知らないカード
        assert!(sends(&pc.act_ask(LID, "reply-9", &ans(7))).is_empty());
        assert!(sends(&pc.act_ask(LID, "reply-77", &ans(0))).is_empty());
        // choices の問い（古い形）は choose
        let mut pc = ready(now);
        let ch = proto::Choice { id: 5, kind: Some("ask".into()), at: 1, title: "会話A".into(), question: "どれ？".into(), options: vec!["はい".into(), "いいえ".into()] };
        msg(&mut pc, Msg::Choices(ch), now);
        let d = pc.detail(LID, 1_796_871_600_000).unwrap();
        assert!(matches!(&d.blocks.last().unwrap().kind, m::BlockKind::Ask(c) if c.id == "choice-5"));
        assert_eq!(sends(&pc.act_ask(LID, "choice-5", &ans(1))), vec!["choose 5 1"]);
        let fx = msg(&mut pc, Msg::Answer { id: 5, n: 1, word: "window".into() }, now);
        assert!(!bands(&fx)[0].1);
    }

    #[test]
    fn a_two_step_ask_shows_the_next_question_after_the_first_answer_and_other_text_goes_as_say() {
        // 問いが 2 つの束は 1 問ずつ（番号が 1 大きいカード）。
        // 1 問目の「その他」（rother の来たカードだけ欄が出る）を答えたら、答えたカードは消え、次の問いのカードが出る
        let now = Instant::now();
        let mut pc = ready(now);
        let ask = |id: u64, q: &str, opts: &[&str]| proto::Reply {
            id,
            kind: proto::ReplyKind::Ask,
            at: 1_796_871_600_000,
            mark: 'b',
            title: "会話A".into(),
            summary: "".into(),
            question: q.into(),
            body: "".into(),
            options: opts.iter().map(|s| s.to_string()).collect(),
        };
        let open = |pc: &PcState| -> Vec<m::AskCard> {
            pc.detail(LID, 1_796_871_600_000).unwrap().blocks.iter().filter_map(|b| match &b.kind {
                m::BlockKind::Ask(c) if c.answers.is_none() => Some(c.clone()),
                _ => None,
            }).collect()
        };
        // サーバーの順は rother → rmeta → reply → replies
        msg(&mut pc, Msg::ReplyOther { id: 9 }, now);
        msg(&mut pc, Msg::ReplyMeta { id: 9, conv: proto::ReplyConv::Lid(LID.into()), notes: vec![] }, now);
        msg(&mut pc, Msg::Reply(ask(9, "（1/2）様式は？", &["A", "B"])), now);
        msg(&mut pc, Msg::Replies(vec![9]), now);
        let c = open(&pc);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].id, "reply-9");
        assert!(c[0].questions[0].allow_other, "rother の来た札には「その他」の欄");
        let fx = pc.act_ask(LID, "reply-9", &[AskAnswer { chosen: vec![], other: Some(" 両方 ".into()) }]);
        assert_eq!(sends(&fx).len(), 1);
        assert!(sends(&fx)[0].starts_with("say 9 - "), "釦の番号なしの say: {:?}", sends(&fx));
        assert!(open(&pc).is_empty(), "答えた札はすぐ答え済みになる");
        // サーバーは次の問い（番号 10・rother なし）のカードに替える
        msg(&mut pc, Msg::ReplyMeta { id: 10, conv: proto::ReplyConv::Lid(LID.into()), notes: vec![] }, now);
        msg(&mut pc, Msg::Reply(ask(10, "（2/2）出力は？", &["PDF", "Excel"])), now);
        msg(&mut pc, Msg::Replies(vec![10]), now);
        let c = open(&pc);
        assert_eq!(c.len(), 1, "次の問いのカードが出る");
        assert_eq!(c[0].id, "reply-10");
        assert!(c[0].questions[0].question.starts_with("（2/2）"));
        assert!(!c[0].questions[0].allow_other, "rother の来ない札には欄を出さない");
        let fx = pc.act_ask(LID, "reply-10", &[AskAnswer { chosen: vec![1], other: None }]);
        assert!(sends(&fx)[0].starts_with("say 10 1 "), "{:?}", sends(&fx));
        // 古いサーバー（rother を言わない）は今まで通り欄なし
        let mut old = ready(now);
        msg(&mut old, Msg::ReplyMeta { id: 9, conv: proto::ReplyConv::Lid(LID.into()), notes: vec![] }, now);
        msg(&mut old, Msg::Reply(ask(9, "どれ？", &["A"])), now);
        msg(&mut old, Msg::Replies(vec![9]), now);
        assert!(!open(&old)[0].questions[0].allow_other);
    }

    #[test]
    fn reply_button_sends_csay_and_failure_gives_the_button_back() {
        let now = Instant::now();
        let mut pc = ready(now);
        let reply = proto::Reply { id: 10, kind: proto::ReplyKind::WrapUp, at: 1_796_871_600_000, mark: 'b', title: "A".into(), summary: "".into(), question: "進める？".into(), body: "".into(), options: vec!["はい".into(), "いいえ".into()] };
        msg(&mut pc, Msg::ReplyMeta { id: 10, conv: proto::ReplyConv::Lid(LID.into()), notes: vec![] }, now);
        msg(&mut pc, Msg::Reply(reply), now);
        let fx = pc.act_reply(LID, "reply-10", "はい", now);
        assert!(sends(&fx)[0].starts_with(&format!("csay {LID} ")));
        let btn = |pc: &PcState| pc.detail(LID, 1_796_871_600_000).unwrap().blocks.iter().find_map(|b| if let m::BlockKind::Reply(r) = &b.kind { Some(r.clone()) } else { None });
        assert_eq!(btn(&pc).unwrap().sent.as_deref(), Some("はい"));
        // サーバーが断ったら、また押せる（未送信に戻る）
        msg(&mut pc, Msg::Csaid { lid: LID.into(), word: "running".into(), head: None }, now);
        assert_eq!(btn(&pc).unwrap().sent, None);
        // 送れたら答え済みのまま
        pc.act_reply(LID, "reply-10", "いいえ", now);
        msg(&mut pc, Msg::Csaid { lid: LID.into(), word: "ok".into(), head: None }, now);
        assert_eq!(btn(&pc).unwrap().sent.as_deref(), Some("いいえ"));
    }

    fn new_ready(now: Instant, caps_new2: bool) -> PcState {
        let mut pc = PcState::new("pc1", "自宅", now);
        pc.on_event(Event::State(State::Up), now);
        let mut caps = caps_all();
        if !caps_new2 {
            caps.0.retain(|w| w != "cliopts" && w != "clinew2");
        }
        pc.on_event(Event::Msg(Msg::Caps(caps)), now);
        let dirs = proto::CliDirs {
            kinds: vec![proto::CliKind { kind: "ccli".into(), auth: proto::CliAuth::Ready }, proto::CliKind { kind: "xcli".into(), auth: proto::CliAuth::NoLogin }],
            dirs: vec![proto::DirCand { name: "作業".into(), path: "C:/w".into() }],
        };
        msg(&mut pc, Msg::CliDirs(dirs), now);
        if caps_new2 {
            let o = proto::CliOpts {
                kind: "ccli".into(),
                models: vec![proto::OptModel { id: "opus".into(), name: "Opus".into(), efforts: vec!["low".into(), "high".into()], def_effort: Some("high".into()) }],
                def_model: Some("opus".into()),
                perms: vec!["ask".into(), "plan".into()],
            };
            msg(&mut pc, Msg::CliOpts(o), now);
        }
        pc
    }

    fn req(model: Option<&str>, effort: Option<&str>, perm: PermissionMode) -> NewReq {
        NewReq { ai: m::AiKind::Claude, folder: "C:/w".into(), model: model.map(str::to_owned), effort: effort.map(str::to_owned), permission: perm, orchestra: m::Orchestra::None, text: "はじめまして".into() }
    }

    #[test]
    fn auto_starts_only_when_the_receivers_table_says_auto() {
        let now = Instant::now();
        let mut pc = new_ready(now, true);
        // 表（ask・plan）に auto が無い: 送らない
        assert!(sends(&pc.act_new(&req(Some("opus"), None, PermissionMode::Auto), now)).is_empty(), "表に無い自動は決め打ちで送らない");
        // 表が auto を返したら送れる
        let o = proto::CliOpts {
            kind: "ccli".into(),
            models: vec![proto::OptModel { id: "opus".into(), name: "Opus".into(), efforts: vec![], def_effort: None }],
            def_model: Some("opus".into()),
            perms: vec!["ask".into(), "auto".into(), "plan".into()],
        };
        msg(&mut pc, Msg::CliOpts(o), now);
        let fx = pc.act_new(&req(Some("opus"), None, PermissionMode::Auto), now);
        let c = sends(&fx);
        assert_eq!(c.len(), 1);
        assert!(c[0].starts_with("cli new2 ccli ") && c[0].contains(" opus - auto "), "{}", c[0]);
    }

    #[test]
    fn new_session_uses_new2_with_table_values_and_new_without() {
        let now = Instant::now();
        let mut pc = new_ready(now, true);
        let fx = pc.act_new(&req(Some("opus"), Some("high"), PermissionMode::Plan), now);
        let c = sends(&fx);
        assert_eq!(c.len(), 1);
        assert!(c[0].starts_with("cli new2 ccli ") && c[0].contains(" opus high plan "), "{}", c[0]);
        // 答え待ちの間は次を始めない
        assert!(sends(&pc.act_new(&req(None, None, PermissionMode::AskEach), now)).is_empty());
        // ok の答え: 帯・会話を選ぶ・仮の行
        let fx = msg(&mut pc, Msg::CliNewed { kind: "ccli".into(), lid: Some(LID2.into()), word: "ok".into() }, now);
        assert!(fx.contains(&Effect::Select(LID2.into())));
        assert!(bands(&fx)[0].1);
        assert_eq!(pc.model_sessions().len(), 1, "受け口の一覧に出るまでは仮の行");
        assert_eq!(pc.model_sessions()[0].id, LID2);
        // 一覧に出たら仮の行は外れる
        msg(&mut pc, Msg::Sessions(vec![session(LID2, "新しい", 9)]), now);
        assert_eq!(pc.model_sessions().len(), 1);
        assert!(pc.prov.is_empty());
        // 「既定」（サーバーの値でない字）・表に無いモデルは既定になる
        let fx = pc.act_new(&req(Some("既定"), Some("high"), PermissionMode::AskEach), now);
        assert!(sends(&fx)[0].contains(" - - ask "), "{}", sends(&fx)[0]);
        msg(&mut pc, Msg::CliNewed { kind: "ccli".into(), lid: None, word: "badopt".into() }, now);
        let fx = pc.act_new(&req(Some("no-such"), None, PermissionMode::AskEach), now);
        assert!(sends(&fx)[0].contains(" - - ask "));
        msg(&mut pc, Msg::CliNewed { kind: "ccli".into(), lid: None, word: "nodir".into() }, now);
        // サーバーが知らない形は断る
        assert!(sends(&pc.act_new(&req(None, None, PermissionMode::AcceptEdits), now)).is_empty());
        let mut r = req(None, None, PermissionMode::AskEach);
        r.ai = m::AiKind::Local;
        assert!(sends(&pc.act_new(&r, now)).is_empty());
        r.ai = m::AiKind::Codex;
        assert!(sends(&pc.act_new(&r, now)).is_empty(), "ログインしていない種類は始めない");
        let mut r = req(None, None, PermissionMode::AskEach);
        r.text = "  ".into();
        assert!(sends(&pc.act_new(&r, now)).is_empty());

        // 古いサーバー（new2 を言わない）: 既定のまま＝cli new・選んだ値は断る
        let mut old = new_ready(now, false);
        let fx = old.act_new(&req(None, None, PermissionMode::AskEach), now);
        assert!(sends(&fx)[0].starts_with("cli new ccli "), "{:?}", sends(&fx));
        old.new_wait = None;
        let fx = old.act_new(&req(None, None, PermissionMode::Plan), now);
        assert!(sends(&fx).is_empty() && !bands(&fx)[0].1);
    }

    #[test]
    fn answers_that_never_come_time_out() {
        let now = Instant::now();
        let mut pc = ready(now);
        pc.act_send(LID, "x", false, now);
        let mut fx = vec![];
        pc.tick(now + Duration::from_secs(31), &mut fx);
        assert!(bands(&fx)[0].0.contains("答えが来ません"));
        assert!(pc.say_wait.is_empty());
    }

    // ---------------------------------------------------------------- 送った字がすぐ出る・「/」・前に出る会話

    /// Claude のアプリの会話（エージェントでない）1 本＋「/」を言えるサーバー。
    fn app_ready(now: Instant) -> PcState {
        let mut pc = PcState::new("pc1", "自宅", now);
        pc.on_event(Event::State(State::Up), now);
        let mut c = caps_all();
        c.0.push("slash".into());
        pc.on_event(Event::Msg(Msg::Caps(c)), now);
        let mut s = session(LID, "会話A", 5);
        s.agent = false;
        s.live = false;
        msg(&mut pc, Msg::Sessions(vec![s]), now);
        msg(&mut pc, Msg::ConvStart { lid: LID.into(), epoch: 1 }, now);
        msg(&mut pc, Msg::Block(blk(1, 1, PK::User, "やって")), now);
        msg(&mut pc, Msg::ConvState { epoch: 1, state: proto::ConvState::Idle }, now);
        pc
    }

    fn sending_of(pc: &PcState) -> Vec<(String, Option<String>)> {
        pc.detail(LID, 0).unwrap().blocks.iter().filter_map(|b| if let m::BlockKind::Sending { text, failed, .. } = &b.kind { Some((text.clone(), failed.clone())) } else { None }).collect()
    }

    #[test]
    fn sent_text_shows_at_once_and_is_replaced_by_the_real_block_or_marked_failed() {
        let now = Instant::now();
        let mut pc = app_ready(now);
        // 同じ字の古い発言があっても、送った後に来た発言でだけ置き換わる
        pc.act_send(LID, "やって", false, now);
        assert_eq!(sending_of(&pc), vec![("やって".to_owned(), None)], "送った瞬間に出る（受け口の答えを待たない）");
        assert!(matches!(pc.detail(LID, 0).unwrap().blocks.last().unwrap().kind, m::BlockKind::Sending { .. }), "末尾");
        msg(&mut pc, Msg::Csaid { lid: LID.into(), word: "ok".into(), head: None }, now);
        assert_eq!(sending_of(&pc).len(), 1, "受け口が受けても、本物の塊が届くまで残る（古い同じ字では消えない）");
        msg(&mut pc, Msg::Block(blk(1, 2, PK::User, "やって")), now);
        assert!(sending_of(&pc).is_empty(), "送った後に届いた同じ字の発言＝本物に置き換わる");
        assert_eq!(pc.detail(LID, 0).unwrap().blocks.iter().filter(|b| matches!(&b.kind, m::BlockKind::User(t) if t == "やって")).count(), 2);
        // 断られた＝「送れませんでした」の訳つき・時間がたつと消える
        pc.act_send(LID, "断られる字", false, now);
        msg(&mut pc, Msg::Csaid { lid: LID.into(), word: "running".into(), head: None }, now);
        let s = sending_of(&pc);
        assert_eq!(s.len(), 1);
        assert!(s[0].1.as_deref().is_some_and(|w| w.contains("考え中")), "{s:?}");
        let mut fx = vec![];
        pc.tick(now + Duration::from_secs(601), &mut fx);
        assert!(sending_of(&pc).is_empty());
        // 受けたのに本物が来ないまま 60 秒でも消える
        pc.act_send(LID, "届かない字", false, now);
        msg(&mut pc, Msg::Csaid { lid: LID.into(), word: "ok".into(), head: None }, now);
        pc.tick(now + Duration::from_secs(59), &mut fx);
        assert_eq!(sending_of(&pc).len(), 1);
        pc.tick(now + Duration::from_secs(61), &mut fx);
        assert!(sending_of(&pc).is_empty());
        // 答えが来ないまま 30 秒＝「サーバーの答えが来ませんでした」
        pc.act_send(LID, "答えが来ない", false, now + Duration::from_secs(100));
        pc.tick(now + Duration::from_secs(135), &mut fx);
        assert!(sending_of(&pc)[0].1.as_deref().is_some_and(|w| w.contains("答えが来ません")));
        // つながりが切れた時に答え待ちだった字は「分かりません」にする
        pc.act_send(LID, "切れる前の字", false, now + Duration::from_secs(200));
        pc.on_event(Event::State(State::Down), now + Duration::from_secs(201));
        assert!(sending_of(&pc).iter().any(|(t, f)| t == "切れる前の字" && f.as_deref().is_some_and(|w| w.contains("分かりません"))));
    }

    #[test]
    fn a_long_text_is_matched_by_its_head_and_later_sends_wait_for_the_real_block() {
        let now = Instant::now();
        let mut pc = app_ready(now);
        let long = format!("{}\n{}", "あ".repeat(60), "い".repeat(30));
        pc.act_send(LID, &long, false, now);
        msg(&mut pc, Msg::Csaid { lid: LID.into(), word: "ok".into(), head: None }, now);
        // サーバーは長い発言を縮めて送ることがある＝頭 40 字が合えば本物
        msg(&mut pc, Msg::Block(blk(1, 2, PK::User, &format!("{}…", "あ".repeat(60)))), now);
        assert!(sending_of(&pc).is_empty());
    }

    #[test]
    fn detail_says_filling_front_on_send_and_the_slash_list_only_for_app_conversations() {
        let now = Instant::now();
        let mut pc = app_ready(now);
        let d = pc.detail(LID, 0).unwrap();
        assert!(!d.filling, "考え中の知らせ cs が来た＝揃っている");
        assert!(d.front_on_send, "Claude のアプリの会話は送ると前に出る");
        assert_eq!(d.slash, Some(vec![]), "一覧を頼む前は空（読み込み中）");
        // 見始め（cs がまだ）は filling
        msg(&mut pc, Msg::ConvStart { lid: LID.into(), epoch: 2 }, now);
        msg(&mut pc, Msg::Block(blk(2, 1, PK::User, "やって")), now);
        assert!(pc.detail(LID, 0).unwrap().filling, "見始めの塊が届いている途中");
        msg(&mut pc, Msg::ConvState { epoch: 2, state: proto::ConvState::Busy }, now);
        assert!(!pc.detail(LID, 0).unwrap().filling);
        // CLI の会話（エージェント・印 a）: 前に出ない・一覧は無い
        let (mut cli, _) = up(now);
        msg(&mut cli, Msg::Sessions(vec![session(LID, "会話A", 5)]), now);
        msg(&mut cli, Msg::ConvStart { lid: LID.into(), epoch: 1 }, now);
        msg(&mut cli, Msg::Block(blk(1, 1, PK::User, "やって")), now);
        let d = cli.detail(LID, 0).unwrap();
        assert!(!d.front_on_send && d.slash.is_none());
    }

    #[test]
    fn slash_list_is_asked_once_for_the_watched_app_conversation_and_gates_slash_sends() {
        let now = Instant::now();
        let mut pc = app_ready(now);
        let mut fx = vec![];
        pc.set_want(Some(LID.to_owned()), &mut fx);
        pc.tick(now, &mut fx);
        assert_eq!(sends(&fx).iter().filter(|s| s.starts_with("slash ")).collect::<Vec<_>>(), vec![&format!("slash {LID} -")], "見ている Claude のアプリの会話について 1 回");
        let mut fx2 = vec![];
        pc.tick(now, &mut fx2);
        assert!(sends(&fx2).iter().all(|s| !s.starts_with("slash ")), "2 回は頼まない");
        // サーバーの一覧が来る
        let body = format!("commit,{},{},u context,{},.,b", b64("変更をコミットする。"), b64("コミット"), b64("文脈"));
        let line = format!("slash {LID} 0123456789 {body}");
        msg(&mut pc, proto::parse(&line).unwrap(), now);
        let names: Vec<String> = pc.detail(LID, 0).unwrap().slash.unwrap().iter().map(|e| e.name.clone()).collect();
        assert_eq!(names, vec!["commit", "context"]);
        // 一覧にある名前の「/」は送る・無い名前・手打ちの @ ! は断る
        let fx = pc.act_send(LID, "/commit 全部", false, now);
        assert!(sends(&fx)[0].starts_with(&format!("csay {LID} ")), "{:?}", bands(&fx));
        msg(&mut pc, Msg::Csaid { lid: LID.into(), word: "ok".into(), head: None }, now);
        for bad in ["/clear", "/commitx", "/ commit", "@commit", "!ls", "／commit"] {
            let fx = pc.act_send(LID, bad, false, now);
            assert!(sends(&fx).is_empty() && !bands(&fx)[0].1, "{bad}");
        }
        // つなぎ直したら頼み直す
        pc.on_event(Event::State(State::Down), now);
        pc.on_event(Event::State(State::Up), now);
        let mut c = caps_all();
        c.0.push("slash".into());
        msg(&mut pc, Msg::Caps(c), now);
        let mut fx3 = vec![];
        pc.set_want(Some(LID.to_owned()), &mut fx3);
        pc.tick(now, &mut fx3);
        assert!(sends(&fx3).iter().any(|s| s.starts_with("slash ")), "{:?}", sends(&fx3));
        // CLI の会話は「/」を送らない（サーバーの一覧も無い）
        let (mut cli, _) = up(now);
        msg(&mut cli, Msg::Sessions(vec![session(LID, "会話A", 5)]), now);
        msg(&mut cli, Msg::ConvStart { lid: LID.into(), epoch: 1 }, now);
        msg(&mut cli, Msg::Slash { lid: Some(LID.into()), sig: None, items: Some(vec![proto::SlashItem { name: "commit".into(), head: String::new(), keys: String::new(), kind: 'u' }]) }, now);
        assert!(sends(&cli.act_send(LID, "/commit", false, now)).is_empty());
    }

    // ---------------------------------------------------------------- （見ていない会話・許可の答え）

    /// 会話 A（考え中・直近に動いた）と B があるサーバー。見ているのは A。
    fn two_convs(now: Instant) -> PcState {
        let (mut pc, _) = up(now);
        let mut a = session(LID, "会話A", 5);
        a.recent = true;
        msg(&mut pc, Msg::Sessions(vec![a, session(LID2, "会話B", 4)]), now);
        msg(&mut pc, Msg::ConvStart { lid: LID.into(), epoch: 1 }, now);
        msg(&mut pc, Msg::Block(blk(1, 1, PK::User, "やって")), now);
        msg(&mut pc, Msg::ConvState { epoch: 1, state: proto::ConvState::Busy }, now);
        pc
    }

    fn open_b(pc: &mut PcState, now: Instant) {
        pc.set_want(Some(LID2.to_owned()), &mut vec![]);
        msg(pc, Msg::ConvStart { lid: LID2.into(), epoch: 2 }, now);
        msg(pc, Msg::Block(blk(2, 1, PK::User, "Bの発言")), now);
        msg(pc, Msg::ConvState { epoch: 2, state: proto::ConvState::Idle }, now);
    }

    #[test]
    fn later_text_waits_in_a_conversation_left_unwatched_and_goes_once_it_is_known_to_be_quiet() {
        let now = Instant::now();
        let mut pc = two_convs(now);
        pc.act_send(LID, "あとで", true, now);
        pc.act_send(LID, "もう一つ", true, now);
        open_b(&mut pc, now); // A を見るのをやめる＝A の cs はもう来ない
        let mut fx = vec![];
        pc.tick(now + Duration::from_secs(10), &mut fx);
        assert!(sends(&fx).iter().all(|s| !s.starts_with("csay")), "A はまだ動いている（一覧の recent）＝送らない: {fx:?}");
        assert_eq!(pc.convs[LID].queued, vec!["あとで", "もう一つ"]);
        // 一覧が「A は 1 分静か」と言う＝止まったと見て送る（1 つずつ）
        let mut a = session(LID, "会話A", 5);
        a.recent = false;
        msg(&mut pc, Msg::Sessions(vec![a.clone(), session(LID2, "会話B", 4)]), now + Duration::from_secs(15));
        let mut fx = vec![];
        pc.tick(now + Duration::from_secs(20), &mut fx);
        let cmds = sends(&fx);
        assert_eq!(cmds.iter().filter(|s| s.starts_with(&format!("csay {LID} "))).count(), 1, "{fx:?}");
        assert_eq!(pc.convs[LID].queued, vec!["もう一つ"]);
        // 本当はまだ考え中でサーバーが running と断ったら、字を失わず戻す
        let fx = msg(&mut pc, Msg::Csaid { lid: LID.into(), word: "running".into(), head: None }, now + Duration::from_secs(21));
        assert_eq!(pc.convs[LID].queued, vec!["あとで", "もう一つ"], "断られた字は先頭へ戻る: {fx:?}");
        assert!(sending_of_lid(&pc, LID).is_empty(), "戻した字の失敗の泡は残さない");
        let mut fx = vec![];
        pc.tick(now + Duration::from_secs(25), &mut fx);
        assert!(sends(&fx).iter().all(|s| !s.starts_with("csay")), "すぐには送り直さない（間をあける）: {fx:?}");
    }

    fn sending_of_lid(pc: &PcState, lid: &str) -> Vec<String> {
        pc.convs.get(lid).map(|c| c.pending.iter().map(|p| p.text.clone()).collect()).unwrap_or_default()
    }

    #[test]
    fn conversations_with_waiting_text_or_answers_are_not_evicted_by_the_lru() {
        let now = Instant::now();
        let mut pc = two_convs(now);
        pc.act_send(LID, "あとで", true, now);
        open_b(&mut pc, now);
        // 他の会話の書きかけの知らせが 6 本来ても、A の「後で送る」は消えない
        for i in 0..6 {
            msg(&mut pc, Msg::CliDraft { lid: format!("local_{i:08x}-0000-4000-8000-0000000000{i:02x}"), text: "x".into() }, now);
        }
        assert_eq!(pc.convs.get(LID).map(|c| c.queued.clone()), Some(vec!["あとで".to_owned()]));
        // 断りの一言（follow）も同じ
        let mut pc = two_convs(now);
        msg(&mut pc, Msg::CliPerm { lid: LID.into(), rid: Some("p1".into()), text: "Bash\tls".into() }, now);
        pc.act_perm(LID, "p1", &PermAnswer::Deny("やめて".into()));
        msg(&mut pc, Msg::CliDid { lid: LID.into(), what: proto::CliDid::Perm, word: "ok".into() }, now);
        open_b(&mut pc, now);
        for i in 0..6 {
            msg(&mut pc, Msg::CliDraft { lid: format!("local_{i:08x}-0000-4000-8000-0000000000{i:02x}"), text: "x".into() }, now);
        }
        assert_eq!(pc.convs.get(LID).map(|c| c.follow.clone()), Some(vec!["やめて".to_owned()]));
        // 何も待っていない会話は今までどおり古い順に捨てる
        assert!(pc.convs.len() <= 7);
    }

    #[test]
    fn a_permission_answer_that_did_not_arrive_gives_the_card_back_and_answers_stay_in_order() {
        let now = Instant::now();
        let mut pc = ready(now);
        let card = |pc: &PcState| pc.detail(LID, 0).unwrap().blocks.iter().find_map(|b| if let m::BlockKind::Permission(c) = &b.kind { Some(c.answer.clone()) } else { None });
        msg(&mut pc, Msg::CliPerm { lid: LID.into(), rid: Some("p12".into()), text: "Bash\tls".into() }, now);
        pc.act_perm(LID, "p12", &PermAnswer::Allow);
        assert_eq!(card(&pc), Some(Some(PermAnswer::Allow)));
        // 届かなかった（stop）＝答え未了のカードに戻る・押し直せる
        let fx = msg(&mut pc, Msg::CliDid { lid: LID.into(), what: proto::CliDid::Perm, word: "stop".into() }, now);
        assert!(!bands(&fx)[0].1);
        assert_eq!(card(&pc), Some(None), "答え未了に戻る");
        assert_eq!(pc.convs[LID].perm.as_ref().map(|p| p.0.as_str()), Some("p12"));
        assert_eq!(sends(&pc.act_perm(LID, "p12", &PermAnswer::Allow)), vec![format!("cli perm {LID} p12 y")]);
        let fx = msg(&mut pc, Msg::CliDid { lid: LID.into(), what: proto::CliDid::Perm, word: "ok".into() }, now);
        assert_eq!(bands(&fx), vec![("許可しました".to_owned(), true)]);
        assert_eq!(card(&pc), Some(Some(PermAnswer::Allow)));

        // 2 つ続けて答える: 答えの訳は送った順に当たる（1 つ目 ok・2 つ目 error）
        msg(&mut pc, Msg::CliPerm { lid: LID.into(), rid: Some("p13".into()), text: "Bash\trm x".into() }, now);
        pc.act_perm(LID, "p13", &PermAnswer::Deny("やめて".into()));
        msg(&mut pc, Msg::CliPerm { lid: LID.into(), rid: Some("p14".into()), text: "Bash\tls -la".into() }, now);
        pc.act_perm(LID, "p14", &PermAnswer::Allow);
        let fx = msg(&mut pc, Msg::CliDid { lid: LID.into(), what: proto::CliDid::Perm, word: "ok".into() }, now);
        assert_eq!(bands(&fx), vec![("拒否しました".to_owned(), true)], "1 つ目の答え＝p13 の断り");
        let fx = msg(&mut pc, Msg::CliDid { lid: LID.into(), what: proto::CliDid::Perm, word: "error".into() }, now);
        assert!(!bands(&fx)[0].1);
        assert_eq!(pc.convs[LID].perm.as_ref().map(|p| p.0.as_str()), Some("p14"), "届かなかった 2 つ目だけ戻る");
        let answers: Vec<(String, Option<PermAnswer>)> = pc.detail(LID, 0).unwrap().blocks.iter().filter_map(|b| if let m::BlockKind::Permission(c) = &b.kind { Some((c.id.clone(), c.answer.clone())) } else { None }).collect();
        assert!(answers.contains(&("p13".to_owned(), Some(PermAnswer::Deny("やめて".into())))) && answers.contains(&("p14".to_owned(), None)), "{answers:?}");
        // 止める答えは許可の答え待ちを食べない
        pc.act_perm(LID, "p14", &PermAnswer::Allow);
        msg(&mut pc, Msg::CliDid { lid: LID.into(), what: proto::CliDid::Stop, word: "ok".into() }, now);
        let fx = msg(&mut pc, Msg::CliDid { lid: LID.into(), what: proto::CliDid::Perm, word: "ok".into() }, now);
        assert_eq!(bands(&fx), vec![("許可しました".to_owned(), true)]);
        // 答え待ちが無いのに ok が来ても「許可しました」と作らない
        let fx = msg(&mut pc, Msg::CliDid { lid: LID.into(), what: proto::CliDid::Perm, word: "ok".into() }, now);
        assert!(bands(&fx).is_empty(), "{fx:?}");
    }

    #[test]
    fn a_provisional_row_that_never_reaches_the_list_is_dropped_with_a_band() {
        let now = Instant::now();
        let mut pc = new_ready(now, true);
        pc.act_new(&req(None, None, PermissionMode::AskEach), now);
        msg(&mut pc, Msg::CliNewed { kind: "ccli".into(), lid: Some(LID2.into()), word: "ok".into() }, now);
        assert_eq!(pc.model_sessions().len(), 1);
        assert!(pc.wake_after(now).is_some(), "仮の行がある間は見回す");
        let mut fx = vec![];
        pc.tick(now + Duration::from_secs(59), &mut fx);
        assert_eq!(pc.model_sessions().len(), 1, "まだ待つ");
        assert!(bands(&fx).iter().all(|(t, _)| !t.contains("一覧に出ません")));
        pc.tick(now + Duration::from_secs(61), &mut fx);
        assert!(pc.model_sessions().is_empty() && pc.prov.is_empty(), "一覧に出ないまま過ぎたら仮の行を消す");
        assert!(bands(&fx).iter().any(|(t, ok)| t.contains("一覧に出ません") && !ok), "{fx:?}");
    }

    /// 考え中の会話に「あ」「い」「う」を並べた物。
    fn queued_abc(now: Instant) -> PcState {
        let mut pc = ready(now);
        msg(&mut pc, Msg::ConvState { epoch: 1, state: proto::ConvState::Busy }, now);
        for t in ["あ", "い", "う"] {
            pc.act_send(LID, t, true, now);
        }
        pc
    }

    #[test]
    fn queue_edit_move_and_remove_keep_the_order_and_ignore_a_stale_view() {
        let now = Instant::now();
        let mut pc = queued_abc(now);
        assert!(pc.act_queue_move(LID, 2, 0, "う").is_empty());
        assert_eq!(pc.convs[LID].queued, ["う", "あ", "い"], "後ろの文を先頭へ");
        assert!(pc.act_queue_move(LID, 0, 99, "う").is_empty());
        assert_eq!(pc.convs[LID].queued, ["あ", "い", "う"], "行き過ぎた番は最後へ");
        assert!(pc.act_queue_remove(LID, 1, "い").is_empty());
        assert_eq!(pc.convs[LID].queued, ["あ", "う"]);
        // 画面が古い（番の字が違う）: 同じ字が別の番にあればそれを・無ければ何も変えず訳を出す
        assert!(pc.act_queue_remove(LID, 0, "う").is_empty());
        assert_eq!(pc.convs[LID].queued, ["あ"], "番がずれていても字で見つける");
        let fx = pc.act_queue_remove(LID, 0, "もう無い字");
        assert!(!bands(&fx)[0].1 && bands(&fx)[0].0.contains("変わっていました"), "{fx:?}");
        assert_eq!(pc.convs[LID].queued, ["あ"], "取り違えて別の文を消さない");
        assert!(!bands(&pc.act_queue_move(LID, 5, 0, "x"))[0].1);
        assert!(!bands(&pc.act_queue_now(LID, 0, "x", now))[0].1);
    }

    #[test]
    fn queue_now_sends_at_once_and_a_refusal_puts_it_back_in_its_place_with_the_reason() {
        let now = Instant::now();
        let mut pc = queued_abc(now);
        let fx = pc.act_queue_now(LID, 1, "い", now);
        let cmds = sends(&fx);
        assert_eq!(cmds.len(), 1, "{fx:?}");
        assert_eq!(cmds[0], proto::cmd_csay(LID, "い", true).unwrap(), "止まるのを待たず csay を送る");
        assert_eq!(pc.convs[LID].queued, ["あ", "う"], "送っている間は並びから外れる");
        assert_eq!(sending_of_lid(&pc, LID), ["い"], "送信中の泡が出る");
        // 答えを待つ間は2本目を送らない・字は残す
        let fx = pc.act_queue_now(LID, 0, "あ", now);
        assert!(sends(&fx).is_empty() && !bands(&fx)[0].1 && pc.convs[LID].queued == ["あ", "う"], "{fx:?}");
        // サーバーが「考え中」と断った: 元の番へ戻り・泡は残らず・訳が出て・作業中のまま
        let fx = msg(&mut pc, Msg::Csaid { lid: LID.into(), word: "running".into(), head: None }, now);
        assert_eq!(pc.convs[LID].queued, ["あ", "い", "う"], "元の番へ戻る");
        assert!(sending_of_lid(&pc, LID).is_empty());
        assert!(bands(&fx).iter().any(|(t, ok)| !ok && t.contains("作業中") && t.contains("並んだ文に戻しました")), "{fx:?}");
        assert_eq!(pc.convs[LID].state, Some(proto::ConvState::Busy));
        // 別の送信の最中（busy）・そのほかの断り（gone）も同じく戻す。訳はサーバーの語から
        for (word, part) in [("busy", "作業中"), ("gone", "しまった会話")] {
            pc.act_queue_now(LID, 2, "う", now);
            assert_eq!(pc.convs[LID].queued, ["あ", "い"]);
            let fx = msg(&mut pc, Msg::Csaid { lid: LID.into(), word: word.into(), head: None }, now);
            assert_eq!(pc.convs[LID].queued, ["あ", "い", "う"], "{word}");
            assert!(bands(&fx).iter().any(|(t, ok)| !ok && t.contains(part)), "{word}: {fx:?}");
        }
        // 通った時: 並びには戻らず、帯で言う
        pc.act_queue_now(LID, 0, "あ", now);
        let fx = msg(&mut pc, Msg::Csaid { lid: LID.into(), word: "ok".into(), head: None }, now);
        assert_eq!(pc.convs[LID].queued, ["い", "う"]);
        assert!(bands(&fx).iter().any(|(t, ok)| *ok && t.contains("今すぐ送りました")), "{fx:?}");
        assert_eq!(pc.convs[LID].state, Some(proto::ConvState::Busy), "送れた＝AI は考え始める");
    }

    #[test]
    fn queue_now_does_not_touch_the_text_when_the_line_cannot_be_sent() {
        let now = Instant::now();
        let mut pc = queued_abc(now);
        pc.on_event(Event::State(State::Down), now);
        let fx = pc.act_queue_now(LID, 0, "あ", now);
        assert!(sends(&fx).is_empty() && !bands(&fx)[0].1);
        assert_eq!(pc.convs[LID].queued, ["あ", "い", "う"], "送れない時は並びのまま");
    }

    #[test]
    fn queued_text_is_snapshotted_and_restored_and_text_of_gone_conversations_is_dropped_with_a_band() {
        let now = Instant::now();
        let pc = queued_abc(now);
        let snap = pc.queue_snapshot();
        assert_eq!(snap.get(LID).map(Vec::as_slice), Some(&["あ".to_owned(), "い".to_owned(), "う".to_owned()][..]));
        assert!(!snap.contains_key(LID2), "空の会話は含めない");
        // 新しい起動: 戻す（形の違う番号・空の字は捨てる）
        let mut fresh = PcState::new("pc1", "自宅メインPC", now);
        let mut q = snap.clone();
        q.insert(LID2.to_owned(), vec!["もう消えた会話の文".to_owned()]);
        q.insert("bad id".to_owned(), vec!["x".to_owned()]);
        fresh.restore_queued(&q);
        assert_eq!(fresh.convs[LID].queued, ["あ", "い", "う"]);
        assert!(!fresh.convs.contains_key("bad id"));
        // 一覧が来た: LID は在る・LID2 は無い＝捨てて知らせる（2回目の一覧では何もしない）
        let (mut up_pc, _) = up(now);
        up_pc.restore_queued(&q);
        let fx = msg(&mut up_pc, Msg::Sessions(vec![session(LID, "会話A", 5)]), now);
        assert_eq!(up_pc.convs[LID].queued, ["あ", "い", "う"]);
        assert!(up_pc.convs[LID2].queued.is_empty());
        assert!(bands(&fx).iter().any(|(t, ok)| !ok && t.contains("1 件を捨てました")), "{fx:?}");
        let fx = msg(&mut up_pc, Msg::Sessions(vec![]), now);
        assert_eq!(up_pc.convs[LID].queued, ["あ", "い", "う"], "戻した分の見張りは最初の一覧だけ: {fx:?}");
        // 戻した文は保留（自動では送らない）＝送るために主の接続を持ち続けない
        assert_eq!(up_pc.detail(LID, 0).unwrap().queued_paused, [true, true, true]);
        assert!(!up_pc.sending_later(), "保留だけなら送る予定は無い");
    }

    /// 前の起動の文「あ」「い」を戻した、止まって落ち着いた会話。
    fn restored_ab(now: Instant) -> PcState {
        let mut pc = ready(now);
        pc.restore_queued(&[(LID.to_owned(), vec!["あ".to_owned(), "い".to_owned()])].into());
        pc
    }

    #[test]
    fn restored_text_is_never_sent_by_itself_and_later_text_waits_behind_it() {
        let now = Instant::now();
        let mut pc = restored_ab(now);
        let at = |s: u64| now + Duration::from_secs(s);
        assert!(csays(&ticked(&mut pc, at(10))).is_empty(), "止まって落ち着いていても送らない");
        // 切断してつなぎ直しても保留のまま
        pc.on_event(Event::State(State::Down), at(11));
        assert_eq!(pc.detail(LID, 0).unwrap().queued_paused, [true, true]);
        let mut pc = restored_ab(now);
        // 後から「後で送る」を足しても追い越さない（訳を言う）
        let fx = pc.act_send(LID, "う", true, now);
        assert!(sends(&fx).is_empty() && bands(&fx)[0].0.contains("前回の起動で残った文の後ろで待ちます"), "{fx:?}");
        assert_eq!(pc.detail(LID, 0).unwrap().queued_paused, [true, true, false]);
        assert!(csays(&ticked(&mut pc, at(20))).is_empty() && !pc.sending_later());
        // 「今すぐ送る」は押した文だけ。次の保留は残り、後ろも待つ
        let fx = pc.act_queue_now(LID, 0, "あ", at(21));
        assert_eq!(csays(&fx), [proto::cmd_csay(LID, "あ", true).unwrap()]);
        msg(&mut pc, Msg::Csaid { lid: LID.into(), word: "ok".into(), head: None }, at(21));
        msg(&mut pc, Msg::ConvState { epoch: 1, state: proto::ConvState::Idle }, at(22));
        assert!(csays(&ticked(&mut pc, at(40))).is_empty(), "続く保留は送らない");
        assert_eq!(pc.convs[LID].queued, ["い", "う"]);
        // 保留を消すと、後ろの文は今まで通り自動で送る
        pc.act_queue_remove(LID, 0, "い");
        assert_eq!(csays(&ticked(&mut pc, at(41))), [proto::cmd_csay(LID, "う", true).unwrap()]);
    }

    #[test]
    fn a_restored_text_pressed_while_the_ai_works_goes_after_the_turn_ahead_of_the_paused_ones() {
        let now = Instant::now();
        let at = |s: u64| now + Duration::from_secs(s);
        for (word, idle_needed) in [("running", true), ("busy", true)] {
            let mut pc = restored_ab(now);
            msg(&mut pc, Msg::ConvState { epoch: 1, state: proto::ConvState::Busy }, now);
            pc.act_queue_now(LID, 1, "い", now);
            msg(&mut pc, Msg::Csaid { lid: LID.into(), word: word.into(), head: None }, now);
            assert_eq!(pc.convs[LID].queued, ["い", "あ"], "{word}: 押した文は保留の前へ");
            assert_eq!(pc.detail(LID, 0).unwrap().queued_paused, [false, true], "{word}");
            assert!(csays(&ticked(&mut pc, at(5))).is_empty() || !idle_needed, "{word}: 考え中は送らない");
            msg(&mut pc, Msg::ConvState { epoch: 1, state: proto::ConvState::Idle }, at(10));
            assert_eq!(csays(&ticked(&mut pc, at(13))), [proto::cmd_csay(LID, "い", true).unwrap()], "{word}: 番が終わったら送る");
            // その自動の送りが断られても、保留にはならず先頭へ戻る
            msg(&mut pc, Msg::Csaid { lid: LID.into(), word: "busy".into(), head: None }, at(13));
            assert_eq!(pc.detail(LID, 0).unwrap().queued_paused, [false, true], "{word}");
            assert_eq!(pc.convs[LID].queued, ["い", "あ"], "{word}");
        }
    }

    #[test]
    fn a_restored_text_refused_for_another_reason_is_paused_again_and_never_resent_by_itself() {
        let now = Instant::now();
        let at = |s: u64| now + Duration::from_secs(s);
        for word in ["gone", "ro", "stop", "unsafe", "fail"] {
            let mut pc = restored_ab(now);
            pc.act_queue_now(LID, 1, "い", now);
            let fx = msg(&mut pc, Msg::Csaid { lid: LID.into(), word: word.into(), head: None }, now);
            assert_eq!(pc.convs[LID].queued, ["あ", "い"], "{word}: 元の番へ");
            assert_eq!(pc.detail(LID, 0).unwrap().queued_paused, [true, true], "{word}: 保留へ戻す");
            assert!(bands(&fx).iter().any(|(t, ok)| !ok && t.contains("今は送れませんでした")), "{word}: 訳を出す {fx:?}");
            msg(&mut pc, Msg::ConvState { epoch: 1, state: proto::ConvState::Idle }, at(1));
            for s in [5, 40, 80] {
                assert!(csays(&ticked(&mut pc, at(s))).is_empty(), "{word}: 勝手に送り直さない（{s} 秒）");
            }
        }
        // スレッドへ渡せなかった時も同じ
        let mut pc = restored_ab(now);
        let cmd = sends(&pc.act_queue_now(LID, 0, "あ", now)).remove(0);
        pc.send_failed(&cmd);
        assert_eq!(pc.detail(LID, 0).unwrap().queued_paused, [true, true]);
    }

    #[test]
    fn a_later_text_does_not_overtake_restored_ones_through_a_srvq_receiver() {
        let now = Instant::now();
        let (mut pc, _) = srvq_ready(now);
        pc.restore_queued(&[(LID.to_owned(), vec!["前の起動".to_owned()])].into());
        msg(&mut pc, Msg::ConvState { epoch: 1, state: proto::ConvState::Busy }, now);
        let fx = pc.act_send(LID, "今の文", true, now);
        assert!(sends(&fx).is_empty(), "受け口へ先に渡さない: {fx:?}");
        assert_eq!(pc.convs[LID].queued, ["前の起動", "今の文"]);
        // 保留が無くなって今の起動の文だけが残っていても、次の「後で送る」はその後ろ
        pc.act_queue_remove(LID, 0, "前の起動");
        assert!(sends(&pc.act_send(LID, "次の文", true, now)).is_empty());
        assert_eq!(pc.convs[LID].queued, ["今の文", "次の文"]);
    }

    /// 止まって落ち着いた会話で、並んだ「あ」「い」の先頭「あ」が自動で送られ、答えを待っている形にする。
    fn later_in_flight(now: Instant) -> (PcState, Instant) {
        let mut pc = ready(now);
        msg(&mut pc, Msg::ConvState { epoch: 1, state: proto::ConvState::Busy }, now);
        pc.act_send(LID, "あ", true, now);
        pc.act_send(LID, "い", true, now);
        let t0 = now + Duration::from_secs(10);
        msg(&mut pc, Msg::ConvState { epoch: 1, state: proto::ConvState::Idle }, t0);
        let mut fx = vec![];
        pc.tick(t0 + Duration::from_millis(2100), &mut fx);
        assert_eq!(sends(&fx).len(), 1, "先頭の1つが送られる: {fx:?}");
        assert_eq!(pc.convs[LID].queued, ["い"]);
        (pc, t0 + Duration::from_millis(2100))
    }

    #[test]
    fn a_later_text_refused_by_the_receiver_is_never_lost_whatever_the_word_is() {
        // 断りの語がどれでも（busy・running・gone・ro・unsafe・noq・error 等）、送れたと確かめられるまで並びに戻す。先頭へ戻り・泡は残らない
        for word in ["busy", "running", "gone", "ro", "noadd", "noq", "nosession", "unsafe", "stop", "nohint", "fail", "zzz"] {
            let now = Instant::now();
            let (mut pc, t) = later_in_flight(now);
            let fx = msg(&mut pc, Msg::Csaid { lid: LID.into(), word: word.into(), head: None }, t);
            assert_eq!(pc.convs[LID].queued, ["あ", "い"], "{word}: 断られた字は先頭へ戻る {fx:?}");
            assert!(sending_of_lid(&pc, LID).is_empty(), "{word}: 戻した字の泡は残さない");
            assert!(!bands(&fx).is_empty(), "{word}: 訳を帯で言う");
            assert!(bands(&fx).iter().all(|(t, _)| t.contains("残しました") || t.contains("戻しました")), "{word}: 並びに残したと言う {fx:?}");
        }
    }

    #[test]
    fn a_refused_later_text_does_not_loop_and_a_busy_one_waits_for_the_next_stop() {
        let now = Instant::now();
        // gone 等（考え中ではない断り）: すぐ送り直す輪にならない。30 秒あけて、また試す
        let (mut pc, t) = later_in_flight(now);
        msg(&mut pc, Msg::Csaid { lid: LID.into(), word: "gone".into(), head: None }, t);
        let mut fx = vec![];
        pc.tick(t + Duration::from_secs(5), &mut fx);
        assert!(sends(&fx).is_empty(), "断られた直後は送り直さない: {fx:?}");
        pc.tick(t + Duration::from_secs(20), &mut fx);
        assert!(sends(&fx).is_empty());
        pc.tick(t + Duration::from_secs(33), &mut fx);
        assert_eq!(sends(&fx).len(), 1, "間をあけて、また送る: {fx:?}");
        assert_eq!(pc.convs[LID].queued, ["い"]);
        // busy（サーバーが別の送信の最中・CLI が答えている最中）: 作業中のまま＝止まったと分かるまで待つ
        let (mut pc, t) = later_in_flight(now);
        msg(&mut pc, Msg::Csaid { lid: LID.into(), word: "busy".into(), head: None }, t);
        assert_eq!(pc.convs[LID].state, Some(proto::ConvState::Busy));
        let mut fx = vec![];
        pc.tick(t + Duration::from_secs(10), &mut fx);
        assert!(sends(&fx).is_empty(), "止まるまで送らない");
        msg(&mut pc, Msg::ConvState { epoch: 1, state: proto::ConvState::Idle }, t + Duration::from_secs(11));
        pc.tick(t + Duration::from_secs(14), &mut fx);
        assert_eq!(sends(&fx).len(), 1, "止まって落ち着いたら、また送る: {fx:?}");
    }

    #[test]
    fn a_text_the_receiver_may_have_is_never_put_back_in_the_queue_or_the_pause() {
        let now = Instant::now();
        let at = |s: u64| now + Duration::from_secs(s);
        // 受け取った語: 並び・保留・欄のどこにも戻さない（自動で送った物・今すぐ送った保留の物）
        for word in ["ok", "later", "queued", "wait", "maybe", "copy"] {
            let (mut pc, t) = later_in_flight(now);
            let fx = msg(&mut pc, Msg::Csaid { lid: LID.into(), word: word.into(), head: None }, t);
            assert_eq!(pc.convs[LID].queued, ["い"], "{word}: 後で送る {fx:?}");
            assert!(restores(&fx).is_empty() && bands(&fx).iter().all(|(t, _)| !t.contains("送れませんでした")), "{word}: {fx:?}");
            let mut pc = restored_ab(now);
            pc.act_queue_now(LID, 0, "あ", now);
            let fx = msg(&mut pc, Msg::Csaid { lid: LID.into(), word: word.into(), head: None }, now);
            assert_eq!(pc.convs[LID].queued, ["い"], "{word}: 今すぐ送る {fx:?}");
            assert!(restores(&fx).is_empty(), "{word}: {fx:?}");
        }
        // 打った後の訳: 並び・保留へは戻さず、入力欄へ（勝手に送り直さない）
        for word in ["nosent", "error", "slow", "diff", "dirty", "half", "unconfirmed"] {
            let (mut pc, t) = later_in_flight(now);
            let fx = msg(&mut pc, Msg::Csaid { lid: LID.into(), word: word.into(), head: None }, t);
            assert_eq!(pc.convs[LID].queued, ["い"], "{word}: 後で送る {fx:?}");
            assert_eq!(restores(&fx), ["あ"], "{word}: 字は欄へ");
            assert!(sending_of_lid(&pc, LID).is_empty() && bands(&fx).iter().any(|(t, ok)| !ok && t.contains("送れたか分からない")), "{word}: {fx:?}");
            let mut pc = restored_ab(now);
            pc.act_queue_now(LID, 0, "あ", now);
            let fx = msg(&mut pc, Msg::Csaid { lid: LID.into(), word: word.into(), head: None }, now);
            assert_eq!(pc.convs[LID].queued, ["い"], "{word}: 今すぐ送る {fx:?}");
            assert_eq!(restores(&fx), ["あ"], "{word}");
            msg(&mut pc, Msg::ConvState { epoch: 1, state: proto::ConvState::Idle }, at(1));
            assert!(csays(&ticked(&mut pc, at(40))).is_empty(), "{word}: 送り直さない（残りは保留）");
        }
    }

    #[test]
    fn a_later_text_the_receiver_took_is_removed_for_good() {
        // 通った（ok）・サーバーの順番待ちに積んだ（wait）時は、並びから外れたまま
        for word in ["ok", "wait"] {
            let now = Instant::now();
            let (mut pc, t) = later_in_flight(now);
            msg(&mut pc, Msg::Csaid { lid: LID.into(), word: word.into(), head: None }, t);
            assert_eq!(pc.convs[LID].queued, ["い"], "{word}");
        }
    }

    // ---------------------------------------------------------------- 全部の会話の「/」（サーバー・caps `slash2`）

    fn caps_slash2(slash2: bool) -> proto::Caps {
        let mut c = caps_all();
        c.0.extend(["slash".to_owned(), "mwatch".to_owned()]);
        if slash2 {
            c.0.push("slash2".into());
        }
        c
    }

    /// 種類の違う会話を並べたサーバー。`slash2` を言うか言わないか。LID＝Claude の CLI・LID2＝Codex の CLI・LID3＝Antigravity の CLI・LID4＝Codex のアプリ・LID5＝Antigravity のアプリ。
    fn many_convs(now: Instant, slash2: bool) -> PcState {
        let mut pc = PcState::new("pc1", "自宅", now);
        pc.on_event(Event::State(State::Up), now);
        pc.on_event(Event::Msg(Msg::Caps(caps_slash2(slash2))), now);
        let mk = |lid: &str, src: &str, cli: bool| {
            let mut s = session(lid, lid, 5);
            s.src = src.into();
            s.agent = cli;
            s.live = cli;
            s
        };
        msg(&mut pc, Msg::Sessions(vec![mk(LID, "claude", true), mk(LID2, "codex", true), mk(LID3, "gemini", true), mk(LID4, "codex", false), mk(LID5, "gemini", false)]), now);
        for (i, lid) in [LID, LID2, LID3, LID4, LID5].into_iter().enumerate() {
            msg(&mut pc, Msg::ConvStart { lid: lid.into(), epoch: i as u32 + 1 }, now);
            msg(&mut pc, Msg::Block(blk(i as u32 + 1, 1, PK::User, "やって")), now);
            msg(&mut pc, Msg::ConvState { epoch: i as u32 + 1, state: proto::ConvState::Idle }, now);
        }
        pc
    }

    fn slash_asks(fx: &[Effect]) -> Vec<String> {
        sends(fx).into_iter().filter(|s| s.starts_with("slash ")).collect()
    }

    fn slash_list_line(lid: &str) -> Msg {
        proto::parse(&format!("slash {lid} 0123456789 grill-me,{},{},u context,{},.,b", b64("問い詰める。"), b64("詰めて"), b64("文脈"))).unwrap()
    }

    #[test]
    fn a_cli_conversation_asks_for_the_slash_list_until_the_receiver_knows_it_and_hides_an_empty_one() {
        let now = Instant::now();
        let mut pc = many_convs(now, true);
        let mut fx = vec![];
        pc.set_wants(vec![LID.into(), LID2.into(), LID3.into(), LID4.into(), LID5.into()], &mut vec![]);
        // 追うのは 4 つまで（サーバーの上限）＝LID5 は追わない。CLI の 3 つ（Claude・Codex・Antigravity）には頼む・Codex のアプリ（LID4）はサーバーが断る＝頼まない
        pc.tick(now, &mut fx);
        assert_eq!(slash_asks(&fx), vec![format!("slash {LID} -"), format!("slash {LID2} -"), format!("slash {LID3} -")]);
        for lid in [LID, LID2, LID3] {
            assert!(pc.detail(lid, 0).unwrap().slash.is_none(), "まだ一覧が来ていない CLI の会話には出さない");
        }
        // 空（`- -`）の返事＝サーバーがまだ一覧を知らない・一覧が無い会話: 出さない・間をあけて頼み直す
        msg(&mut pc, proto::parse(&format!("slash {LID3} - -")).unwrap(), now);
        assert!(pc.detail(LID3, 0).unwrap().slash.is_none(), "空の一覧は出さない");
        let mut fx = vec![];
        pc.tick(now + Duration::from_secs(9), &mut fx);
        assert!(slash_asks(&fx).is_empty(), "9 秒では頼み直さない");
        pc.tick(now + Duration::from_secs(11), &mut fx);
        assert_eq!(slash_asks(&fx), vec![format!("slash {LID} -"), format!("slash {LID2} -"), format!("slash {LID3} -")], "一覧が来るまで 10 秒ごと");
        // 一覧が来た会話はもう頼まない・出す
        msg(&mut pc, slash_list_line(LID3), now + Duration::from_secs(12));
        let names: Vec<String> = pc.detail(LID3, 0).unwrap().slash.unwrap().iter().map(|e| e.name.clone()).collect();
        assert_eq!(names, vec!["grill-me", "context"]);
        let mut fx = vec![];
        pc.tick(now + Duration::from_secs(40), &mut fx);
        assert!(!slash_asks(&fx).contains(&format!("slash {LID3} -")), "{fx:?}");
        // 6 回頼んだ後は 60 秒ごと（空の一覧を何度も聞き続けない）
        let mut t = now + Duration::from_secs(40);
        for _ in 0..3 {
            t += Duration::from_secs(11);
            let mut fx = vec![];
            pc.tick(t, &mut fx);
        }
        let mut fx = vec![];
        pc.tick(t + Duration::from_secs(30), &mut fx);
        assert!(slash_asks(&fx).is_empty(), "6 回目の後は 60 秒あける: {fx:?}");
        pc.tick(t + Duration::from_secs(61), &mut fx);
        assert!(slash_asks(&fx).contains(&format!("slash {LID} -")));
        // Codex・Antigravity のアプリの会話はサーバーが断る＝一覧は無い
        for lid in [LID4, LID5] {
            msg(&mut pc, slash_list_line(lid), now);
            assert!(pc.detail(lid, 0).unwrap().slash.is_none(), "アプリの会話には出さない");
        }
    }

    #[test]
    fn slash_sends_are_gated_by_the_cli_list_and_only_for_a_receiver_that_says_slash2() {
        let now = Instant::now();
        let mut pc = many_convs(now, true);
        for lid in [LID, LID2, LID3] {
            msg(&mut pc, slash_list_line(lid), now);
        }
        // 一覧にある名前は送る（Claude・Codex・Antigravity のどの CLI も）
        for lid in [LID, LID2, LID3] {
            let fx = pc.act_send(lid, "/grill-me この件", false, now);
            assert!(sends(&fx)[0].starts_with(&format!("csay {lid} ")), "{lid}: {:?}", bands(&fx));
            msg(&mut pc, Msg::Csaid { lid: lid.into(), word: "ok".into(), head: None }, now);
            for bad in ["/clear", "/grill-mex", "/ grill-me", "@grill-me", "!ls", "／grill-me"] {
                let fx = pc.act_send(lid, bad, false, now);
                assert!(sends(&fx).is_empty() && !bands(&fx)[0].1, "{lid} {bad}");
            }
        }
        // Codex・Antigravity のアプリの会話は、一覧が来ていても送らない
        for lid in [LID4, LID5] {
            msg(&mut pc, slash_list_line(lid), now);
            assert!(sends(&pc.act_send(lid, "/grill-me", false, now)).is_empty(), "{lid}");
        }
        // 一覧が空の CLI の会話
        msg(&mut pc, proto::parse(&format!("slash {LID} - -")).unwrap(), now);
        assert!(sends(&pc.act_send(LID, "/grill-me", false, now)).is_empty());
        // slash2 を言わないサーバー: CLI の会話へ「/」の一覧を頼まず・出さず・送らない（今まで通り）
        let mut old = many_convs(now, false);
        old.set_wants(vec![LID.into(), LID3.into()], &mut vec![]);
        let mut fx = vec![];
        old.tick(now, &mut fx);
        assert!(slash_asks(&fx).is_empty(), "{fx:?}");
        msg(&mut old, slash_list_line(LID), now);
        assert!(old.detail(LID, 0).unwrap().slash.is_none());
        assert!(sends(&old.act_send(LID, "/grill-me", false, now)).is_empty());
    }

    #[test]
    fn the_codex_app_conversation_gets_the_slash_list_only_from_a_receiver_that_says_slash3() {
        let now = Instant::now();
        let mut pc = many_convs(now, true);
        let mut caps = caps_slash2(true);
        caps.0.push("slash3".into());
        msg(&mut pc, Msg::Caps(caps), now);
        assert!(pc.slash_kind(LID4) == SlashKind::CodexApp && pc.slash_kind(LID5) == SlashKind::None);
        pc.set_wants(vec![LID4.into(), LID5.into()], &mut vec![]);
        let mut fx = vec![];
        pc.tick(now, &mut fx);
        assert_eq!(slash_asks(&fx), vec![format!("slash {LID4} -")], "Codex のアプリには頼む・Antigravity のアプリには頼まない");
        msg(&mut pc, proto::parse(&format!("slash {LID4} - -")).unwrap(), now);
        assert!(pc.detail(LID4, 0).unwrap().slash.is_none(), "空の一覧は出さない");
        let mut fx = vec![];
        pc.tick(now + Duration::from_secs(11), &mut fx);
        assert_eq!(slash_asks(&fx), vec![format!("slash {LID4} -")], "一覧が来るまで頼み直す");
        for lid in [LID4, LID5] {
            msg(&mut pc, slash_list_line(lid), now);
        }
        let names: Vec<String> = pc.detail(LID4, 0).unwrap().slash.unwrap().iter().map(|e| e.name.clone()).collect();
        assert_eq!(names, vec!["grill-me", "context"]);
        assert!(pc.detail(LID5, 0).unwrap().slash.is_none(), "Antigravity のアプリの会話には出さない");
        let fx = pc.act_send(LID4, "/grill-me この件", false, now);
        assert!(sends(&fx)[0].starts_with(&format!("csay {LID4} ")), "{:?}", bands(&fx));
        msg(&mut pc, Msg::Csaid { lid: LID4.into(), word: "ok".into(), head: None }, now);
        for bad in ["/clear", "/grill-mex", "@grill-me", "!ls"] {
            assert!(sends(&pc.act_send(LID4, bad, false, now)).is_empty(), "{bad}");
        }
        assert!(sends(&pc.act_send(LID5, "/grill-me", false, now)).is_empty());
    }

    // ---------------------------------------------------------------- 新しい会話の画面の「/」・添付（サーバー・caps `clinew3`）

    #[test]
    fn the_new_session_slash_list_follows_the_kind_and_folder_and_only_from_a_receiver_that_says_clinew3() {
        let now = Instant::now();
        let mut old = many_convs(now, true);
        let mut fx = vec![];
        old.want_new_slash("ccli", "C:/w", now, &mut fx);
        assert!(slash_asks(&fx).is_empty(), "clinew3 を言わない受け口へは頼まない（形の外として切られる）");
        assert!(old.new_options().slash_pcs.is_empty() && old.new_options().files_pcs.is_empty());
        let mut pc = PcState::new("pc1", "自宅", now);
        pc.on_event(Event::State(State::Up), now);
        let mut caps = caps_slash2(true);
        caps.0.push("clinew3".into());
        pc.on_event(Event::Msg(Msg::Caps(caps)), now);
        pc.dirs = Some(proto::CliDirs { kinds: vec![], dirs: vec![] });
        let mut fx = vec![];
        pc.want_new_slash("ccli", "C:/w", now, &mut fx);
        assert_eq!(slash_asks(&fx), vec![format!("slash new:ccli - {}", b64("C:/w").trim_end_matches('='))]);
        let mut fx = vec![];
        pc.want_new_slash("ccli", "C:/w", now + Duration::from_secs(5), &mut fx);
        assert!(slash_asks(&fx).is_empty(), "同じフォルダは間をあける");
        // 空（まだ知らない）は頼み直す・届いたら画面の候補に出る
        msg(&mut pc, proto::parse("slash new:ccli - -").unwrap(), now);
        assert!(pc.new_slash_items("ccli", "C:/w").is_none());
        let mut fx = vec![];
        pc.want_new_slash("ccli", "C:/w", now + Duration::from_secs(11), &mut fx);
        assert_eq!(slash_asks(&fx).len(), 1, "一覧が来るまで頼み直す");
        msg(&mut pc, slash_list_line("new:ccli"), now);
        assert_eq!(pc.new_slash_items("ccli", "C:/w").map(|v| v.len()), Some(2));
        let o = pc.new_options();
        assert_eq!((o.slash_on("pc1"), o.files_on("pc1")), (true, true));
        assert_eq!(o.slash_of("pc1", &m::AiKind::Claude, "C:/w").map(|v| v[0].name.as_str()), Some("grill-me"));
        assert!(o.slash_of("pc1", &m::AiKind::Claude, "C:/other").is_none(), "別のフォルダの一覧としては使わない");
        // フォルダを替えたらすぐ頼み直す（前の一覧は捨てる）
        let mut fx = vec![];
        pc.want_new_slash("ccli", "C:/other", now + Duration::from_secs(12), &mut fx);
        assert_eq!(slash_asks(&fx), vec![format!("slash new:ccli - {}", b64("C:/other").trim_end_matches('='))]);
        assert!(pc.new_slash_items("ccli", "C:/w").is_none() && pc.new_slash_items("ccli", "C:/other").is_none());
        // 頼んでいない種類の答えは置かない
        msg(&mut pc, slash_list_line("new:xcli"), now);
        assert!(pc.new_slash_items("xcli", "").is_none() && !pc.new_slash.contains_key("xcli"));
    }

    // ---------------------------------------------------------------- Antigravity の新しい会話（サーバー・モデル・強さ・モード・オーケストラ）

    fn agy_ready(now: Instant, boost: bool) -> PcState {
        let mut pc = PcState::new("pc1", "自宅", now);
        pc.on_event(Event::State(State::Up), now);
        let mut caps = caps_all();
        if boost {
            caps.0.push("agyboost".into());
        }
        pc.on_event(Event::Msg(Msg::Caps(caps)), now);
        let dirs = proto::CliDirs {
            kinds: vec![proto::CliKind { kind: "ccli".into(), auth: proto::CliAuth::Ready }, proto::CliKind { kind: "gcli".into(), auth: proto::CliAuth::Ready }],
            dirs: vec![proto::DirCand { name: "作業".into(), path: "C:/w".into() }],
        };
        let fx = msg(&mut pc, Msg::CliDirs(dirs), now);
        assert_eq!(sends(&fx), vec!["cli opts ccli", "cli opts gcli"], "Antigravity の表も頼む");
        let table = |kind: &str, models: &[(&str, &[&str])], perms: &[&str]| proto::CliOpts {
            kind: kind.into(),
            models: models.iter().map(|(id, ef)| proto::OptModel { id: (*id).into(), name: (*id).into(), efforts: ef.iter().map(|e| (*e).to_owned()).collect(), def_effort: ef.first().map(|e| (*e).to_owned()) }).collect(),
            def_model: models.first().map(|(id, _)| (*id).to_owned()),
            perms: perms.iter().map(|p| (*p).to_owned()).collect(),
        };
        msg(&mut pc, Msg::CliOpts(table("ccli", &[("opus", &["low", "high"])], &["ask", "plan"])), now);
        msg(&mut pc, Msg::CliOpts(table("gcli", &[("gemini-3", &["low", "high"]), ("flash", &[])], &["ask", "plan"])), now);
        pc
    }

    fn agy_req(model: Option<&str>, effort: Option<&str>, perm: PermissionMode, orchestra: m::Orchestra) -> NewReq {
        NewReq { ai: m::AiKind::Antigravity, folder: "C:/w".into(), model: model.map(str::to_owned), effort: effort.map(str::to_owned), permission: perm, orchestra, text: "調べて".into() }
    }

    fn text_of_new2(cmd: &str) -> String {
        proto::unb64(cmd.split(' ').last().unwrap()).unwrap()
    }

    #[test]
    fn the_antigravity_tables_models_efforts_and_modes_come_from_cli_opts_gcli() {
        let now = Instant::now();
        let pc = agy_ready(now, true);
        let o = pc.new_options();
        let agy: Vec<(&str, Vec<&str>)> = o.models.iter().filter(|x| x.ai == m::AiKind::Antigravity).map(|x| (x.name.as_str(), x.efforts.iter().map(String::as_str).collect())).collect();
        assert_eq!(agy, vec![("gemini-3", vec!["low", "high"]), ("flash", vec![])]);
        // 型はサーバーの表の物だけ（画面に決め打ちで足さない）
        assert_eq!(o.permissions_of(&m::AiKind::Antigravity), [PermissionMode::Plan, PermissionMode::AskEach]);
        assert_eq!(o.permissions_of(&m::AiKind::Claude), [PermissionMode::Plan, PermissionMode::AskEach]);
        assert_eq!(o.permissions, vec![PermissionMode::Plan, PermissionMode::AskEach]);
        assert_eq!(o.boost_pcs, vec!["pc1".to_owned()]);
        assert!(o.boost_on("pc1") && !o.boost_on("pc2"));
        // agyboost を言わないサーバー: オーケストラは出ない
        assert!(agy_ready(now, false).new_options().boost_pcs.is_empty());
    }

    #[test]
    fn a_new_antigravity_session_sends_the_chosen_model_effort_and_mode_with_cli_new2() {
        let now = Instant::now();
        let mut pc = agy_ready(now, true);
        let fx = pc.act_new(&agy_req(Some("gemini-3"), Some("high"), PermissionMode::Plan, m::Orchestra::None), now);
        assert_eq!(sends(&fx).len(), 1, "{:?}", bands(&fx));
        let cmd = &sends(&fx)[0];
        assert!(cmd.starts_with("cli new2 gcli ") && cmd.contains(" gemini-3 high plan "), "{cmd}");
        assert_eq!(text_of_new2(cmd), "調べて", "オーケストラなしなら文はそのまま");
        pc.new_wait = None;
        let fx = pc.act_new(&agy_req(Some("flash"), None, PermissionMode::AskEach, m::Orchestra::None), now);
        assert!(sends(&fx)[0].contains(" flash - ask "), "{:?}", sends(&fx));
        pc.new_wait = None;
        // サーバーの表に無い型（「直しは聞かない」）は送らない
        let mut claude = agy_req(Some("opus"), None, PermissionMode::AcceptEdits, m::Orchestra::None);
        claude.ai = m::AiKind::Claude;
        let fx = pc.act_new(&claude, now);
        assert!(sends(&fx).is_empty() && !bands(&fx)[0].1, "{fx:?}");
        let fx = pc.act_new(&agy_req(Some("gemini-3"), None, PermissionMode::AcceptEdits, m::Orchestra::None), now);
        assert!(sends(&fx).is_empty() && !bands(&fx)[0].1, "{fx:?}");
    }

    #[test]
    fn the_orchestra_puts_boost_or_swarm_in_front_of_the_first_sentence_only_for_antigravity_on_a_receiver_that_says_agyboost() {
        let now = Instant::now();
        let mut pc = agy_ready(now, true);
        let fx = pc.act_new(&agy_req(Some("gemini-3"), None, PermissionMode::AskEach, m::Orchestra::Boost), now);
        assert_eq!(text_of_new2(&sends(&fx)[0]), "/boost 調べて", "{fx:?}");
        pc.new_wait = None;
        let fx = pc.act_new(&agy_req(None, None, PermissionMode::AskEach, m::Orchestra::Swarm), now);
        assert_eq!(text_of_new2(&sends(&fx)[0]), "/swarm 調べて");
        pc.new_wait = None;
        // 字数: 前に付ける 7 字も含めて 1000 字（UTF-16）まで
        let mut r = agy_req(None, None, PermissionMode::AskEach, m::Orchestra::Boost);
        r.text = "あ".repeat(994);
        assert!(sends(&pc.act_new(&r, now)).is_empty(), "994 字＋「/boost 」の 7 字は 1000 字を越える");
        pc.new_wait = None;
        r.text = "あ".repeat(993);
        assert_eq!(sends(&pc.act_new(&r, now)).len(), 1);
        pc.new_wait = None;
        // Claude・Codex には付けない（断る）・agyboost を言わないサーバーにも付けない
        let mut claude = agy_req(Some("opus"), None, PermissionMode::AskEach, m::Orchestra::Boost);
        claude.ai = m::AiKind::Claude;
        let fx = pc.act_new(&claude, now);
        assert!(sends(&fx).is_empty() && bands(&fx)[0].0.contains("オーケストラ"), "{fx:?}");
        let mut old = agy_ready(now, false);
        let fx = old.act_new(&agy_req(None, None, PermissionMode::AskEach, m::Orchestra::Swarm), now);
        assert!(sends(&fx).is_empty() && bands(&fx)[0].0.contains("オーケストラ"), "{fx:?}");
        // なしなら agyboost が無くても始められる
        assert_eq!(sends(&old.act_new(&agy_req(None, None, PermissionMode::AskEach, m::Orchestra::None), now)).len(), 1);
    }

    // ---------------------------------------------------------------- できる事の表の段⑤（orch・sl の new・plan・side）

    /// サーバーが今出す「できる事の表」の行＝サーバーの一本の表（pc-remote/testdata/cap_table.tsv・全種類）の「cap …」の行＋他社の AI 1 つ（`pccapcli`・表の ACP の担当と同じ値）。
    /// 表はサーバーの試験（test_pc_remote_cap.CapValuesFileTest）が cap_values の全種類の実際の出力と照らす＝手で作った値ではない。
    fn today() -> &'static [&'static str] {
        static T: std::sync::OnceLock<Vec<&'static str>> = std::sync::OnceLock::new();
        T.get_or_init(|| {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../pc-remote/testdata/cap_table.tsv");
            let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("受け口の表が読めない {}: {e}", path.display()));
            let mut v: Vec<&'static str> = text.lines().filter(|l| l.starts_with("cap ")).map(|l| &*Box::leak(l.to_owned().into_boxed_str())).collect();
            assert_eq!(v.len(), 8, "表は受け口の全種類（ccli・xcli・gcli・ACP の 5 つ）");
            v.push("cap pccapcli login=- usg=acp side=ctx diff=0 plan=0 topen=- mdl=session sl=- cont=resume orch=- stop=1 files=1 q=srv");
            v
        })
    }

    /// clicap を言うサーバー（Claude・Codex・Antigravity の CLI と他社の AI 1 つ・agyboost は `boost`）。`lines`＝`cap …` の行（空なら表が来ないサーバー）。
    fn table_ready(now: Instant, boost: bool, lines: &[&str]) -> PcState {
        let mut pc = PcState::new("pc1", "自宅", now);
        pc.on_event(Event::State(State::Up), now);
        let mut caps = caps_slash2(true);
        caps.0.extend(["clicap", "clinew2", "clinew3", "cliacp"].map(String::from));
        if boost {
            caps.0.push("agyboost".into());
        }
        pc.on_event(Event::Msg(Msg::Caps(caps)), now);
        msg(&mut pc, Msg::CliKinds(vec![proto::CliKindInfo { kind: "pccapcli".into(), name: "段⑤の試験の AI".into(), src: "pccapsrc".into(), light: [1, 2, 3], dark: [4, 5, 6] }]), now);
        let ready = |k: &str| proto::CliKind { kind: k.into(), auth: proto::CliAuth::Ready };
        let dirs = proto::CliDirs { kinds: ["ccli", "xcli", "gcli", "pccapcli"].map(ready).to_vec(), dirs: vec![proto::DirCand { name: "作業".into(), path: "C:/w".into() }] };
        msg(&mut pc, Msg::CliDirs(dirs), now);
        for l in lines {
            msg(&mut pc, proto::parse(l).unwrap_or_else(|| panic!("読めない行 {l}")), now);
        }
        pc
    }

    fn orch_req(ai: m::AiKind, orchestra: m::Orchestra) -> NewReq {
        NewReq { ai, folder: "C:/w".into(), model: None, effort: None, permission: PermissionMode::AskEach, orchestra, text: "調べて".into() }
    }

    #[test]
    fn the_orchestra_follows_the_receivers_table_for_any_kind_and_a_missing_table_keeps_the_antigravity_guess() {
        let now = Instant::now();
        // 表あり: Codex には Boost だけ・Claude には両方・Antigravity は agyboost を言っても `orch=-` なら出さない・他社の AI の行に orch が無ければ決め打ち（Antigravity ではない＝無し）
        let mut pc = table_ready(now, true, &["cap xcli orch=boost", "cap ccli orch=boost,swarm", "cap gcli orch=-", "cap pccapcli login=-"]);
        assert_eq!(pc.orchestras_for("xcli"), vec![m::Orchestra::Boost]);
        assert_eq!(pc.orchestras_for("ccli"), vec![m::Orchestra::Boost, m::Orchestra::Swarm]);
        assert!(pc.orchestras_for("gcli").is_empty() && pc.orchestras_for("pccapcli").is_empty());
        let o = pc.new_options();
        assert_eq!(o.orchestras_of("pc1", &m::AiKind::Codex), vec![m::Orchestra::Boost]);
        assert_eq!(o.orchestras_of("pc1", &m::AiKind::Claude), vec![m::Orchestra::Boost, m::Orchestra::Swarm]);
        assert!(o.orchestras_of("pc1", &m::AiKind::Antigravity).is_empty(), "表が `-` と言えば、agyboost を言う受け口でも出さない");
        assert!(o.orchestras_of("pc2", &m::AiKind::Codex).is_empty(), "別の PC の表は使わない");
        // 送る: Codex に Boost は付く・Swarm は表に無い＝断る・Antigravity は断る
        let fx = pc.act_new(&orch_req(m::AiKind::Codex, m::Orchestra::Boost), now);
        assert_eq!(text_of_new2(&sends(&fx)[0]), "/boost 調べて", "{fx:?}");
        pc.new_wait = None;
        let fx = pc.act_new(&orch_req(m::AiKind::Codex, m::Orchestra::Swarm), now);
        assert!(sends(&fx).is_empty() && bands(&fx)[0].0.contains("オーケストラ"), "{fx:?}");
        let fx = pc.act_new(&orch_req(m::AiKind::Antigravity, m::Orchestra::Boost), now);
        assert!(sends(&fx).is_empty() && bands(&fx)[0].0.contains("オーケストラ"), "{fx:?}");
        // 知らない語だけの `orch`（サーバーが新しい）は表が使えない＝今までの決め打ち
        let future = table_ready(now, true, &["cap gcli orch=future", "cap xcli orch=future"]);
        assert_eq!(future.orchestras_for("gcli"), vec![m::Orchestra::Boost, m::Orchestra::Swarm]);
        assert!(future.orchestras_for("xcli").is_empty());
        // 表が来ないサーバー・表に orch の無い行: 今まで通り Antigravity だけ（agyboost を言う時だけ）
        for lines in [&[][..], &["cap gcli login=agy"][..]] {
            let pc = table_ready(now, true, lines);
            assert_eq!(pc.orchestras_for("gcli"), vec![m::Orchestra::Boost, m::Orchestra::Swarm]);
            assert!(pc.orchestras_for("ccli").is_empty() && pc.orchestras_for("xcli").is_empty());
            assert_eq!(pc.new_options().boost_pcs, vec!["pc1".to_owned()]);
            assert!(table_ready(now, false, lines).orchestras_for("gcli").is_empty(), "agyboost を言わない受け口");
        }
    }

    /// サーバーが今出す値の表を入れても入れなくても、Claude・Codex・Antigravity の判断（オーケストラ・新しい会話の「/」・計画のカード）は同じ。
    /// 違うのは、表が「出さない」と言う他社の AI の新しい会話の「/」（今は頼んで「取り込み中」の字が出続ける）だけ。
    #[test]
    fn the_receivers_current_values_decide_the_same_as_the_hardcoded_guesses() {
        let now = Instant::now();
        let kinds = [("ccli", m::AiKind::Claude), ("xcli", m::AiKind::Codex), ("gcli", m::AiKind::Antigravity)];
        for (kind, ai) in &kinds {
            let (mut a, mut b) = (table_ready(now, true, today()), table_ready(now, true, &[]));
            assert_eq!(a.orchestras_for(kind), b.orchestras_for(kind), "{kind} のオーケストラ");
            let (oa, ob) = (a.new_options(), b.new_options());
            assert_eq!(oa.orchestras_of("pc1", ai), ob.orchestras_of("pc1", ai), "{kind} の選び肢");
            assert_eq!(oa.slash_on_for("pc1", ai), ob.slash_on_for("pc1", ai), "{kind} の新しい会話の「/」");
            let (mut fa, mut fb) = (vec![], vec![]);
            a.want_new_slash(kind, "C:/w", now, &mut fa);
            b.want_new_slash(kind, "C:/w", now, &mut fb);
            assert_eq!(slash_asks(&fa), slash_asks(&fb), "{kind} の一覧の頼み");
            assert_eq!(slash_asks(&fa).len(), 1);
            // 始める文: Antigravity の Boost は両方で同じ・ほかは両方で断る
            for o in [m::Orchestra::None, m::Orchestra::Boost, m::Orchestra::Swarm] {
                a.new_wait = None;
                b.new_wait = None;
                assert_eq!(sends(&a.act_new(&orch_req(ai.clone(), o), now)), sends(&b.act_new(&orch_req(ai.clone(), o), now)), "{kind} {o:?}");
            }
        }
        // 他社の AI（表が `sl=-`）: 表があれば頼まない・出さない（表が無ければ今まで通り頼む）
        let ai = m::AiKind::Other("段⑤の試験の AI".into());
        let (mut a, mut b) = (table_ready(now, true, today()), table_ready(now, true, &[]));
        let (mut fa, mut fb) = (vec![], vec![]);
        a.want_new_slash("pccapcli", "C:/w", now, &mut fa);
        b.want_new_slash("pccapcli", "C:/w", now, &mut fb);
        assert!(slash_asks(&fa).is_empty() && slash_asks(&fb).len() == 1);
        assert!(!a.new_options().slash_on_for("pc1", &ai) && b.new_options().slash_on_for("pc1", &ai));
        assert!(a.new_options().slash_on_for("pc1", &m::AiKind::Claude), "ほかの AI には広がらない");
        // 計画のカード: Claude（plan=1）は両方で計画のカード
        let (mut a, mut b) = (table_ready(now, true, today()), table_ready(now, true, &[]));
        for pc in [&mut a, &mut b] {
            msg(pc, Msg::Sessions(vec![session(LID, "会話A", 5)]), now);
            msg(pc, Msg::ConvStart { lid: LID.into(), epoch: 1 }, now);
            msg(pc, Msg::Block(blk(1, 1, PK::User, "やって")), now);
            msg(pc, Msg::CliPerm { lid: LID.into(), rid: Some("p13".into()), text: "ExitPlanMode\t# 計画".into() }, now);
        }
        let kind_of = |pc: &PcState| pc.detail(LID, 0).unwrap().blocks.last().map(|b| matches!(b.kind, m::BlockKind::Plan(_)));
        assert_eq!((kind_of(&a), kind_of(&b)), (Some(true), Some(true)));
    }

    /// サーバーの 8 種類（ccli・xcli・gcli・ACP の 5 つ）が全部使えるサーバー。`cli kinds` は登録しない（他社の AI は種類の字そのままの AI＝試験どうしで登録を共有しない）。
    fn real_ready(now: Instant, boost: bool, lines: &[&str]) -> PcState {
        let mut pc = PcState::new("pc1", "自宅", now);
        pc.on_event(Event::State(State::Up), now);
        let mut caps = caps_slash2(true);
        caps.0.extend(["clicap", "clinew2", "clinew3", "cliacp"].map(String::from));
        if boost {
            caps.0.push("agyboost".into());
        }
        pc.on_event(Event::Msg(Msg::Caps(caps)), now);
        let ready = |k: &str| proto::CliKind { kind: k.into(), auth: proto::CliAuth::Ready };
        let dirs = proto::CliDirs { kinds: REAL_KINDS.map(ready).to_vec(), dirs: vec![proto::DirCand { name: "作業".into(), path: "C:/w".into() }] };
        msg(&mut pc, Msg::CliDirs(dirs), now);
        for l in lines {
            msg(&mut pc, proto::parse(l).unwrap_or_else(|| panic!("読めない行 {l}")), now);
        }
        pc
    }

    const REAL_KINDS: [&str; 8] = ["ccli", "xcli", "gcli", "curcli", "qwencli", "opencli", "goosecli", "kimicli"];

    /// サーバーの表（全種類）を入れた時と入れない時（今の決め打ち）で判断が違う物のうち、**報告済みの変化**（これ以外が出たら試験が落ちる＝報告する）。
    /// 新しい種類（ACP の担当）: 「/」の一覧を持たない＝新しい会話の「/」を出さない・頼まない（今は頼んで「『/』の一覧を取り込み中です…」が出続ける）。
    /// gcli・ACP の担当: ターミナルの出力のタブは表の side に無い＝中身が来ても出さない（空の見出し）。
    /// （Antigravity の使用量のカードは、サーバーで使った量を送るようになり表の side=ctx＝表なしの決め打ちと同じ＝差が無くなった。）
    const REPORTED: [&str; 16] = [
        "gcli サイドバーの札（ターミナルの出力がある時）",
        "curcli 新しい会話の「/」",
        "curcli 「/」の一覧の頼み",
        "curcli サイドバーの札（ターミナルの出力がある時）",
        "qwencli 新しい会話の「/」",
        "qwencli 「/」の一覧の頼み",
        "qwencli サイドバーの札（ターミナルの出力がある時）",
        "opencli 新しい会話の「/」",
        "opencli 「/」の一覧の頼み",
        "opencli サイドバーの札（ターミナルの出力がある時）",
        "goosecli 新しい会話の「/」",
        "goosecli 「/」の一覧の頼み",
        "goosecli サイドバーの札（ターミナルの出力がある時）",
        "kimicli 新しい会話の「/」",
        "kimicli 「/」の一覧の頼み",
        "kimicli サイドバーの札（ターミナルの出力がある時）",
    ];

    /// 報告済みの一覧に無かった変化（要確認・親へ報告済み）: ① 表の side に todo が無い種類（Codex・Antigravity・新しい種類）は、会話にタスクがあってもタスクのタブを出さない
    /// （今は中身がある時だけ出る・表はこれらの種類にタスクが無いと言っている）。② 表の plan が 0 の種類（Claude 以外）は ExitPlanMode を計画のカードにしない
    /// （ExitPlanMode は Claude の CLI の道具＝他の種類では来ない見込み）。
    const UNREPORTED: [&str; 14] = [
        "xcli サイドバーの札（タスクがある時）",
        "xcli 計画のカード",
        "gcli サイドバーの札（タスクがある時）",
        "gcli 計画のカード",
        "curcli サイドバーの札（タスクがある時）",
        "curcli 計画のカード",
        "qwencli サイドバーの札（タスクがある時）",
        "qwencli 計画のカード",
        "opencli サイドバーの札（タスクがある時）",
        "opencli 計画のカード",
        "goosecli サイドバーの札（タスクがある時）",
        "goosecli 計画のカード",
        "kimicli サイドバーの札（タスクがある時）",
        "kimicli 計画のカード",
    ];

    #[test]
    fn the_whole_receiver_table_changes_only_the_reported_decisions() {
        // 覚えた AI の置き場（`OTHER_AIS`）は試験どうしで共有される。bridge::pc の試験が qwencli を「Qwen Code」と覚える（並列で走る）と、この試験の途中で
        // `ai_of_kind("qwencli")` の答えが替わり（new_options の時と、下の表の判断の時でずれ）、qwencli の「新しい会話の「/」」の違いだけ消えて落ちる（以前に確認・
        // 表〈cap_table.tsv〉の値のせいではない＝端末は未知の鍵 sg を読み捨てる）。同じ値を先に覚えておけば、どちらが先に走っても答えは変わらない。
        m::learn_ais(&[m::OtherAi { kind: "qwencli".into(), name: "Qwen Code".into(), src: "qwencli".into(), light: [0x5B, 0x3C, 0xC4], dark: [0xB9, 0xA6, 0xF5] }]);
        let now = Instant::now();
        let lines = today();
        let (mut a, mut b) = (real_ready(now, true, lines), real_ready(now, true, &[]));
        let (oa, ob) = (a.new_options(), b.new_options());
        let table = m::Model { ai_caps: [("pc1".to_owned(), a.ai_caps.clone())].into_iter().collect(), ..m::Model::default() };
        let plain = m::Model::default();
        // 中身のある会話（ターミナルの出力がある・タスクがある＝出るか出ないかは表だけで決まる）
        let with_terminal = m::SessionDetail { terminal: vec![m::TermEntry { command: "ls".into(), output: "a".into(), ms: 1, ok: Some(true) }], ..m::SessionDetail::default() };
        let with_tasks = m::SessionDetail { tasks: vec![m::Task { text: "やる".into(), state: m::TaskState::Pending }], ..m::SessionDetail::default() };
        // 会話（サーバーが起こした CLI の会話）を種類ごとに 1 本
        let mut sess = vec![];
        for (i, k) in REAL_KINDS.iter().enumerate() {
            let mut s = session(&format!("local_{:08x}-0000-4000-8000-{:012x}", i + 1, i + 1), "会話", 5);
            s.src = match *k {
                "ccli" => "claude",
                "xcli" => "codex",
                "gcli" => "gemini",
                o => o,
            }
            .into();
            sess.push(s);
        }
        for pc in [&mut a, &mut b] {
            msg(pc, Msg::Sessions(sess.clone()), now);
        }
        let mut changed: Vec<String> = vec![];
        for (i, k) in REAL_KINDS.iter().enumerate() {
            let ai = ai_of_kind(k);
            let mut diff = |what: &str, x: String, y: String| {
                if x != y {
                    changed.push(format!("{k} {what}"));
                }
            };
            diff("オーケストラ", format!("{:?}", a.orchestras_for(k)), format!("{:?}", b.orchestras_for(k)));
            diff("新しい会話の選び肢", format!("{:?}", oa.orchestras_of("pc1", &ai)), format!("{:?}", ob.orchestras_of("pc1", &ai)));
            diff("新しい会話の「/」", oa.slash_on_for("pc1", &ai).to_string(), ob.slash_on_for("pc1", &ai).to_string());
            let (mut fa, mut fb) = (vec![], vec![]);
            a.want_new_slash(k, "C:/w", now, &mut fa);
            b.want_new_slash(k, "C:/w", now, &mut fb);
            diff("「/」の一覧の頼み", format!("{:?}", slash_asks(&fa)), format!("{:?}", slash_asks(&fb)));
            for o in [m::Orchestra::None, m::Orchestra::Boost, m::Orchestra::Swarm] {
                a.new_wait = None;
                b.new_wait = None;
                diff(&format!("始める文 {o:?}"), format!("{:?}", sends(&a.act_new(&orch_req(ai.clone(), o), now))), format!("{:?}", sends(&b.act_new(&orch_req(ai.clone(), o), now))));
            }
            let (sa, sb) = (table.side_of("pc1", &ai), plain.side_of("pc1", &ai));
            for (what, d) in [("ターミナルの出力がある時", &with_terminal), ("タスクがある時", &with_tasks)] {
                diff(
                    &format!("サイドバーの札（{what}）"),
                    format!("{:?}", crate::ui::SideTab::visible_for(Some(d), true, sa.as_deref())),
                    format!("{:?}", crate::ui::SideTab::visible_for(Some(d), true, sb.as_deref())),
                );
            }
            diff("使用量のカード", sa.as_ref().is_none_or(|s| s.iter().any(|w| w == "ctx")).to_string(), sb.as_ref().is_none_or(|s| s.iter().any(|w| w == "ctx")).to_string());
            diff("計画のカード", a.plan_card_ok(&sess[i].lid).to_string(), b.plan_card_ok(&sess[i].lid).to_string());
        }
        let mut want: Vec<String> = REPORTED.iter().chain(UNREPORTED.iter()).map(|s| s.to_string()).collect();
        let mut got = changed;
        got.sort();
        want.sort();
        assert_eq!(got, want, "表あり／なしで違う判断は報告済みの変化（と UNREPORTED）だけ");
    }

    #[test]
    fn a_table_that_names_orchestras_still_needs_the_agyboost_cap() {
        let now = Instant::now();
        for kind in ["ccli", "gcli"] {
            let on = real_ready(now, true, &["cap ccli orch=boost,swarm", "cap gcli orch=boost,swarm"]);
            assert_eq!(on.orchestras_for(kind), vec![m::Orchestra::Boost, m::Orchestra::Swarm], "{kind}");
            let off = real_ready(now, false, &["cap ccli orch=boost,swarm", "cap gcli orch=boost,swarm"]);
            assert!(off.orchestras_for(kind).is_empty(), "agyboost を言わない受け口は、表が言っても出さない（スマホの orchOk と同じ） {kind}");
            assert!(off.new_options().orchestras_of("pc1", &ai_of_kind(kind)).is_empty(), "{kind}");
        }
    }

    #[test]
    fn app_conversations_do_not_get_the_cli_kind_table() {
        let now = Instant::now();
        let mut pc = real_ready(now, true, today());
        let (cli, perm_app, codex_app) = (LID, LID2, LID3);
        let mut a = session(cli, "CLI の会話", 5);
        a.src = "gemini".into();
        let mut b = session(perm_app, "Antigravity のアプリの会話（許可待ちの間だけ印 a＋l）", 4);
        b.src = "gemini".into();
        let mut c = session(codex_app, "Codex のアプリの会話", 3);
        c.agent = false;
        c.live = false;
        c.src = "codex".into();
        msg(&mut pc, Msg::Sessions(vec![a, b, c]), now);
        // can が来ていない（古いサーバー・まだ来ていない）間は印だけ＝今まで通り（印 l は CLI の会話）
        assert_eq!(pc.app_session_ids(), vec![codex_app.to_owned()]);
        // can が来たら、stop を言う印 l だけが CLI の会話（Antigravity のアプリの会話の許可待ちは stop が無い）
        msg(&mut pc, proto::parse(&format!("can {cli} send,perm,stop")).unwrap(), now);
        msg(&mut pc, proto::parse(&format!("can {perm_app} send,perm")).unwrap(), now);
        let mut ids = pc.app_session_ids();
        ids.sort();
        let mut want = vec![perm_app.to_owned(), codex_app.to_owned()];
        want.sort();
        assert_eq!(ids, want);
        // 許可待ちが済んで印 l が外れても、アプリの会話のまま（種類が出入りしない）
        let s = pc.sessions.iter_mut().find(|s| s.lid == perm_app).unwrap();
        s.live = false;
        s.agent = false;
        assert!(pc.app_session_ids().contains(&perm_app.to_owned()));
    }

    #[test]
    fn a_kind_whose_table_says_no_plan_card_gets_an_ordinary_permission_card_for_exit_plan_mode() {
        let now = Instant::now();
        let mut pc = table_ready(now, false, today());
        let mut codex = session(LID2, "Codex の会話", 4);
        codex.src = "codex".into();
        msg(&mut pc, Msg::Sessions(vec![session(LID, "Claude の会話", 5), codex]), now);
        for lid in [LID, LID2] {
            msg(&mut pc, Msg::ConvStart { lid: lid.into(), epoch: 1 }, now);
            msg(&mut pc, Msg::Block(blk(1, 1, PK::User, "やって")), now);
            msg(&mut pc, Msg::CliPerm { lid: lid.into(), rid: Some("p13".into()), text: "ExitPlanMode\t# 計画\n1. やる".into() }, now);
        }
        assert!(pc.plan_card_ok(LID) && !pc.plan_card_ok(LID2));
        let last = |pc: &PcState, lid: &str| pc.detail(lid, 0).unwrap().blocks.last().unwrap().kind.clone();
        assert!(matches!(last(&pc, LID), m::BlockKind::Plan(_)), "plan=1 は計画のカード");
        assert!(matches!(last(&pc, LID2), m::BlockKind::Permission(c) if c.tool == "ExitPlanMode" && c.id == "p13"), "plan=0 はふつうの許可のカード");
        // 答える: 許可のカードとして y が送られ、答えた後のカードも許可のカードのまま
        let fx = pc.act_perm(LID2, "p13", &PermAnswer::Allow);
        assert_eq!(sends(&fx), vec![format!("cli perm {LID2} p13 y")]);
        assert!(matches!(last(&pc, LID2), m::BlockKind::Permission(c) if c.answer == Some(PermAnswer::Allow)));
        // 一覧に無い会話は今まで通り（計画のカード）
        assert!(pc.plan_card_ok(LID3));
        // 表が来ないサーバー・plan の無い行は今まで通り
        for lines in [&[][..], &["cap xcli login=codex"][..]] {
            let mut other = table_ready(now, false, lines);
            let mut codex = session(LID2, "Codex の会話", 4);
            codex.src = "codex".into();
            msg(&mut other, Msg::Sessions(vec![codex]), now);
            assert!(other.plan_card_ok(LID2), "{lines:?}");
        }
    }

    // ---------------------------------------------------------------- 新しいフォルダ（caps climkdir・cli mkdir・cli mkdird）

    fn mkdir_ready(now: Instant, says_climkdir: bool) -> PcState {
        let mut pc = PcState::new("pc1", "自宅", now);
        pc.on_event(Event::State(State::Up), now);
        let mut caps = caps_all();
        if says_climkdir {
            caps.0.push("climkdir".into());
        }
        pc.on_event(Event::Msg(Msg::Caps(caps)), now);
        let dirs = proto::CliDirs { kinds: vec![proto::CliKind { kind: "ccli".into(), auth: proto::CliAuth::Ready }], dirs: vec![] };
        msg(&mut pc, Msg::CliDirs(dirs), now);
        pc
    }

    fn mkdirs(fx: &[Effect]) -> Vec<(bool, Option<String>, String)> {
        fx.iter().filter_map(|e| if let Effect::Mkdir { ok, path, text } = e { Some((*ok, path.clone(), text.clone())) } else { None }).collect()
    }

    #[test]
    fn a_new_folder_is_asked_with_cli_mkdir_only_when_the_receiver_says_climkdir() {
        let now = Instant::now();
        // 言わないサーバー: 送らない・「作れる」とも言わない・帯と画面へ訳
        let mut old = mkdir_ready(now, false);
        assert!(old.new_options().mkdir_pcs.is_empty());
        let fx = old.act_mkdir(Some("C:/w"), "新", now);
        assert!(sends(&fx).is_empty() && !bands(&fx)[0].1 && mkdirs(&fx).len() == 1 && !mkdirs(&fx)[0].0, "{fx:?}");
        // 言うサーバー
        let mut pc = mkdir_ready(now, true);
        assert_eq!(pc.new_options().mkdir_pcs, vec!["pc1".to_owned()]);
        // 名前が決まりの外なら送らない（画面へ訳）
        let fx = pc.act_mkdir(None, "a/b", now);
        assert!(sends(&fx).is_empty() && pc.mkdir_wait.is_none() && mkdirs(&fx).len() == 1 && !mkdirs(&fx)[0].0 && mkdirs(&fx)[0].2.contains('/'), "{fx:?}");
        // 親あり・ホーム（-）
        let fx = pc.act_mkdir(Some("C:/w"), "新", now);
        assert_eq!(sends(&fx), vec![proto::cmd_cli_mkdir(Some("C:/w"), "新").unwrap()], "{fx:?}");
        assert!(bands(&fx)[0].1 && pc.mkdir_wait.is_some());
        // 答え待ちの間は次を頼まない
        let fx = pc.act_mkdir(None, "二つ目", now);
        assert!(sends(&fx).is_empty() && !mkdirs(&fx)[0].0, "{fx:?}");
        // ok: 帯と画面へ（作った道つき）・待ちは外れる
        let fx = msg(&mut pc, Msg::CliMkdird { result: "ok".into(), path: Some("C:/w/新".into()) }, now);
        assert_eq!(mkdirs(&fx), vec![(true, Some("C:/w/新".to_owned()), "フォルダを作りました".to_owned())]);
        assert!(bands(&fx)[0].1 && pc.mkdir_wait.is_none());
        // 頼んでいない答えは読み捨てる
        assert!(msg(&mut pc, Msg::CliMkdird { result: "ok".into(), path: Some("C:/w/新".into()) }, now).is_empty());
        // exists は成功（有ったフォルダを選ぶ）・失敗の語は短い訳
        for (word, ok, text) in [("exists", true, "同じ名前のフォルダがもうあります（それを選びました）"), ("taken", false, "同じ名前のフォルダがもうあります（別の名前にしてください）"), ("bad", false, "その名前は使えません"), ("noparent", false, "その場所には作れません"), ("fail", false, "作れませんでした"), ("none", false, "作れませんでした"), ("stop", false, "作れませんでした"), ("zzz", false, "作れませんでした（原因が分かりませんでした）")] {
            assert_eq!(sends(&pc.act_mkdir(Some("C:/w"), "x", now)).len(), 1);
            let path = ok.then(|| "C:/w/x".to_owned());
            let fx = msg(&mut pc, Msg::CliMkdird { result: word.into(), path: path.clone() }, now);
            assert_eq!(mkdirs(&fx), vec![(ok, path, text.to_owned())], "{word}");
        }
        // 答えが来ないまま 30 秒を過ぎたら、画面へ失敗を知らせて待ちを外す
        pc.act_mkdir(None, "遅い", now);
        let mut v = Vec::new();
        pc.tick(now + std::time::Duration::from_secs(31), &mut v);
        assert!(mkdirs(&v).len() == 1 && !mkdirs(&v)[0].0 && pc.mkdir_wait.is_none(), "{v:?}");
    }

    // ---------------------------------------------------------------- CLI の会話（印 o・担当 claude）へ送る

    /// CLI の会話のカード（読むだけの印 `o`・担当 claude）1 本。`clisay`＝サーバーがその能力を言うか。
    fn cli_card(now: Instant, clisay: bool) -> PcState {
        cli_card_with(now, if clisay { &["clisay"] } else { &[] })
    }

    fn cli_card_with(now: Instant, words: &[&str]) -> PcState {
        let mut pc = PcState::new("pc1", "自宅", now);
        pc.on_event(Event::State(State::Up), now);
        let mut c = caps_all();
        c.0.extend(words.iter().map(|w| (*w).to_owned()));
        pc.on_event(Event::Msg(Msg::Caps(c)), now);
        let mut s = session(LID, "裏の会話", 5);
        s.agent = false;
        s.live = false;
        s.ro = true;
        s.say = true; // 印 b（待機中＝今送れる）
        msg(&mut pc, Msg::Sessions(vec![s]), now);
        msg(&mut pc, Msg::ConvStart { lid: LID.into(), epoch: 1 }, now);
        msg(&mut pc, Msg::Block(blk(1, 1, PK::User, "やって")), now);
        msg(&mut pc, Msg::ConvState { epoch: 1, state: proto::ConvState::Idle }, now);
        pc
    }

    #[test]
    fn clistop_lets_a_b_card_stop_and_words_are_readable() {
        let now = Instant::now();
        // clistop を言わないサーバー: 印 b のカードは今まで通り止めない
        let mut old = cli_card(now, true);
        let fx = old.act_stop(LID);
        assert!(sends(&fx).is_empty() && !bands(&fx)[0].1, "{fx:?}");
        // 言うサーバー: 入力欄を出している印 b のカードは止める（印 b が外れた考え中の間も）
        let mut pc = cli_card_with(now, &["clisay", "clistop"]);
        pc.sessions[0].say = false;
        assert_eq!(sends(&pc.act_stop(LID)), vec![format!("cli stop {LID}")]);
        for (word, text, good) in [("ok", "止めました", true), ("slow", "止めています…", true), ("idle", "止めるものがありません（もう止まっています）", false)] {
            let fx = msg(&mut pc, Msg::CliDid { lid: LID.into(), what: proto::CliDid::Stop, word: word.into() }, now);
            assert_eq!(bands(&fx), vec![(text.to_owned(), good)], "{word}");
        }
        let fx = msg(&mut pc, Msg::CliDid { lid: LID.into(), what: proto::CliDid::Stop, word: "noadd".into() }, now);
        assert!(bands(&fx)[0].0.starts_with("答え待ちのため止められません"), "{fx:?}");
        // 一度も印 b が付かなかった印 o だけのカードは止めない
        let mut o = cli_card_o_only(now);
        o.on_event(Event::Msg(Msg::Caps({ let mut c = caps_all(); c.0.extend(["clisay".to_owned(), "clistop".to_owned()]); c })), now);
        let fx = o.act_stop(LID);
        assert!(sends(&fx).is_empty(), "{fx:?}");
    }

    /// 印 `o` だけ（`b` が無い＝考え中・答え待ち・済んだ会話）の CLI の会話。
    fn cli_card_o_only(now: Instant) -> PcState {
        let mut pc = cli_card(now, true);
        pc.sessions[0].say = false;
        pc.cli_b_seen.clear(); // 一度も印 b が付かなかった会話
        pc
    }

    /// 会話の流れにある自分の発言の字（本物も仮の表示も）。
    fn user_texts(pc: &PcState) -> Vec<String> {
        pc.detail(LID, 0).unwrap().blocks.iter().filter_map(|b| if let m::BlockKind::User(t) = &b.kind { Some(t.clone()) } else { None }).collect()
    }

    fn slow_of(pc: &PcState) -> Vec<bool> {
        pc.detail(LID, 0).unwrap().blocks.iter().filter_map(|b| if let m::BlockKind::Sending { slow, .. } = &b.kind { Some(*slow) } else { None }).collect()
    }

    #[test]
    fn a_cli_card_takes_text_only_when_the_server_says_clisay() {
        let now = Instant::now();
        let mut pc = cli_card(now, true);
        assert!(pc.is_cli_say(LID));
        let fx = pc.act_send(LID, "続けて 2行目", false, now);
        // 今の csay の行（`b` は付けない）
        assert_eq!(sends(&fx), vec![format!("csay {LID} {}", b64("続けて 2行目"))]);
        assert_eq!(slow_of(&pc), vec![true], "送っている間は「数秒〜30 秒」の添え書きが出る");
        // 言わないサーバー・担当が claude でない・読むだけでない会話は今まで通り（`b` つき・添え書きなし）
        let mut old = cli_card(now, false);
        assert!(!old.is_cli_say(LID));
        let fx = old.act_send(LID, "続けて", false, now);
        assert_eq!(sends(&fx), vec![format!("csay {LID} {} b", b64("続けて"))]);
        assert_eq!(slow_of(&old), vec![false]);
        // 印 o だけ（b が無い）は閲覧のみのまま＝入力欄を出さない（印の形はサーバーが決める）
        let o = cli_card_o_only(now);
        assert!(!o.is_cli_say(LID) && o.cli_read_only(LID));
        assert!(!pc.cli_read_only(LID) && !old.cli_read_only(LID), "b がある札・言わない受け口は対象外");
        let mut codex = cli_card(now, true);
        codex.sessions[0].src = "codex".into();
        assert!(!codex.is_cli_say(LID));
        let mut app = app_ready(now);
        app.on_event(Event::Msg(Msg::Caps({ let mut c = caps_all(); c.0.push("clisay".into()); c })), now);
        assert!(!app.is_cli_say(LID), "ふつうの Claude のアプリの会話は対象外");
    }

    #[test]
    fn a_cli_card_stops_slash_newline_and_hash_before_sending() {
        let now = Instant::now();
        let mut pc = cli_card(now, true);
        // サーバーと同じ検査: 行の頭の / @ ! #（全角も）・改行・C1（改行は 2 行目の頭が命令でなくても止める）
        for t in ["/clear", "@file", "!ls", "  /compact", "#メモ", "＃全角", "ふつう\n!rm", "1 行目\n2 行目", "a\u{85}b"] {
            let fx = pc.act_send(LID, t, false, now);
            assert!(sends(&fx).is_empty(), "{t:?}");
            let b = bands(&fx);
            assert!(!b[0].1 && b[0].0.contains("改行のある文"), "{t:?}: {b:?}");
        }
        assert!(pc.say_wait.is_empty() && slow_of(&pc).is_empty(), "送っていない");
        assert!(!sends(&pc.act_send(LID, "ふつうの文 / @ !", false, now)).is_empty(), "頭でなければ通る");
    }

    #[test]
    fn a_server_that_says_clisaynl_lets_newlines_through_but_still_stops_line_heads() {
        let now = Instant::now();
        // clisaynl を言わないサーバーは今まで通り改行を止める
        let mut old = cli_card(now, true);
        assert!(sends(&old.act_send(LID, "1 行目\n2 行目", false, now)).is_empty());
        // clisaynl を言うサーバー: 改行は通る・各行の頭の / @ ! # は止める
        let mut pc = cli_card_with(now, &["clisay", "clisaynl"]);
        let t = "1 行目\n2 行目\n\n4 行目";
        assert_eq!(sends(&pc.act_send(LID, t, false, now)), vec![format!("csay {LID} {}", b64(t))]);
        for t in ["1 行目\n/clear", "1 行目\n @file", "1 行目\n!ls", "1 行目\n#メモ", "/clear\n続き", "a\u{85}b"] {
            let mut p = cli_card_with(now, &["clisay", "clisaynl"]);
            let fx = p.act_send(LID, t, false, now);
            assert!(sends(&fx).is_empty() && !bands(&fx)[0].1, "{t:?}");
        }
        // clisay2 も言うサーバー: 1 行目の「/一覧にある名前」と添付の行は通る・2 行目以降の「/」は止める
        let mut p2 = cli_card_with(now, &["clisay", "clisay2", "slash", "clisaynl"]);
        slash_items(&mut p2, &["review"], now);
        let t = "/review これを見て\n続きの行\n添付: C:/x/a.png";
        assert_eq!(sends(&p2.act_send(LID, t, false, now)), vec![format!("csay {LID} {}", b64(t))]);
        assert!(sends(&p2.act_send(LID, "見て\n/review", false, now)).is_empty());
    }

    #[test]
    fn a_server_that_says_clisaynl2_stops_only_the_first_line_head() {
        let now = Instant::now();
        // clisaynl2 を言うサーバー: Shift+Enter で入れた改行はそのまま（空白に替えず）csay の文に入る・2 行目からの頭の / @ ! # は通る
        let mut pc = cli_card_with(now, &["clisay", "clisaynl", "clisaynl2"]);
        let t = "1 行目\n/2 行目\n\n  @4 行目\n！5\n#6";
        assert_eq!(sends(&pc.act_send(LID, t, false, now)), vec![format!("csay {LID} {}", b64(t))]);
        // 1 行目の頭・「/」で始まる文の 2 行目の頭・制御の字は今まで通り止める
        for t in ["#メモ\n続き", "@file\n続き", "\n\n!ls\n続き", "/clear\n続き", "/review\n#メモ", " /x\n見て", "a\u{85}b\n/c"] {
            let mut p = cli_card_with(now, &["clisay", "clisaynl", "clisaynl2"]);
            let fx = p.act_send(LID, t, false, now);
            assert!(sends(&fx).is_empty() && !bands(&fx)[0].1, "{t:?}");
        }
        // clisay2 も言うサーバー: 1 行目の「/一覧にある名前」は通る・その 2 行目以降の頭の / # は止める（サーバーが 1 行につなぐ）
        let mut p2 = cli_card_with(now, &["clisay", "clisay2", "slash", "clisaynl", "clisaynl2"]);
        slash_items(&mut p2, &["review"], now);
        let t = "/review これを見て\n続きの行";
        assert_eq!(sends(&p2.act_send(LID, t, false, now)), vec![format!("csay {LID} {}", b64(t))]);
        assert!(sends(&p2.act_send(LID, "/review 見て\n/clear", false, now)).is_empty());
        let mut p3 = cli_card_with(now, &["clisay", "clisay2", "slash", "clisaynl", "clisaynl2"]);
        slash_items(&mut p3, &["review"], now);
        let t = "見て\n/review";
        assert_eq!(sends(&p3.act_send(LID, t, false, now)), vec![format!("csay {LID} {}", b64(t))], "普通の 1 行目なら 2 行目の / は通る");
        // clisaynl だけの古いサーバーは今まで通り全部の行を止める
        let mut old = cli_card_with(now, &["clisay", "clisaynl"]);
        for t in ["見て\n/review", "見て\n  @x", "見て\n！ls\n#メモ"] {
            assert!(sends(&old.act_send(LID, t, false, now)).is_empty(), "{t:?}");
        }
    }

    #[test]
    fn a_cli_say_answer_is_translated_and_ok_or_maybe_count_as_sent() {
        let now = Instant::now();
        // ok・maybe は送った側（仮の表示は「受けた」＝本物が届くまで残る）
        for (word, text) in [("ok", "CLI の会話へ送りました"), ("maybe", "確かめきれませんでした")] {
            let mut pc = cli_card(now, true);
            pc.act_send(LID, "やって", false, now);
            let fx = msg(&mut pc, Msg::Csaid { lid: LID.into(), word: word.into(), head: None }, now);
            let b = bands(&fx);
            assert!(b[0].1 && b[0].0.contains(text), "{word}: {b:?}");
            // 送っている間は薄い「送信中」・ok が来たら普通の発言と同じ見た目（本物の塊が届くまで残る）
            assert!(sending_of(&pc).is_empty(), "{word}: もう送信中の見た目ではない");
            assert_eq!(user_texts(&pc), vec!["やって", "やって"], "{word}: 仮の表示は普通の発言として残る");
            assert_eq!(pc.convs[LID].state, Some(proto::ConvState::Busy), "{word}: 考え始める");
        }
        // 断りの語は一つずつ訳がつき、仮の表示は「送れませんでした（訳）」になる
        for (word, text) in [
            ("stop", "止めています"), ("ro", "終わっている"), ("unsafe", "改行のある文"), ("unknown", "様子が分からない"), ("nohint", "空"), ("busy", "送っている最中"), ("gone", "もう動いていません"),
            ("running", "考え中"), ("noadd", "許可か質問"), ("deelev", "管理者の権限"), ("fail", "準備ができません"), ("none", "claude（CLI）が見つかりません"),
            ("slow", "時間内に出ません"), ("error", "調べられません"),
        ] {
            let mut pc = cli_card(now, true);
            pc.act_send(LID, "やって", false, now);
            let fx = msg(&mut pc, Msg::Csaid { lid: LID.into(), word: word.into(), head: None }, now);
            let b = bands(&fx);
            assert!(!b[0].1 && b[0].0.contains(text), "{word}: {b:?}");
            // 断られた文の仮の表示は消え、訳は帯に（断られた文の頭を添える）
            assert!(sending_of(&pc).is_empty() && user_texts(&pc) == vec!["やって"], "{word}: 仮の表示は消える");
            assert!(b[0].0.contains("「やって」"), "{word}: {b:?}");
            assert!(pc.say_wait.is_empty(), "{word}: 答えが来たので待ちは外れる");
        }
        // 言わないサーバーで今まで通り `ro`＝「閲覧のみ」の言い方
        let mut old = cli_card(now, false);
        old.act_send(LID, "やって", false, now);
        let fx = msg(&mut old, Msg::Csaid { lid: LID.into(), word: "ro".into(), head: None }, now);
        assert!(bands(&fx)[0].0.contains("閲覧のみの会話です"));
    }

    #[test]
    fn a_cli_card_without_the_b_mark_is_not_typed_to_and_old_servers_still_get_the_old_line() {
        let now = Instant::now();
        // b が無いカードへは「送れる」と扱わない＝行も `b` なしにならない（サーバーへ出すなら今まで通り・ただし入力欄は出さない）
        let o = cli_card_o_only(now);
        let line = o.csay_line(LID, "続けて").unwrap();
        assert!(line.ends_with(" b"), "{line}");
        // サーバーが断る文は、行を作らない（待ちの送り出しでも言わずに落とさない）
        let pc = cli_card(now, true);
        assert_eq!(pc.csay_line(LID, "1\n2"), Err(proto::CmdError::Control));
        assert!(pc.csay_line(LID, "1 行").is_ok());
        let mut fx = vec![];
        let mut pc = cli_card(now, true);
        pc.convs.get_mut(LID).unwrap().queued.push("a\nb".into());
        let r = pc.act_queue_now(LID, 0, "a\nb", now);
        fx.extend(r);
        assert!(sends(&fx).is_empty() && bands(&fx)[0].0.contains("送れません"), "{fx:?}");
    }

    /// サーバー（`clisay2`＋`slash`）を言う印 b のカード。
    fn cli_card2(now: Instant) -> PcState {
        cli_card_with(now, &["clisay", "clisay2", "slash"])
    }

    fn slash_items(pc: &mut PcState, names: &[&str], now: Instant) {
        let items = names.iter().map(|n| proto::SlashItem { name: (*n).into(), head: String::new(), keys: String::new(), kind: 'u' }).collect();
        msg(pc, Msg::Slash { lid: Some(LID.into()), sig: None, items: Some(items) }, now);
    }

    #[test]
    fn clisay2_gives_a_b_card_the_slash_list_and_lets_listed_slash_and_attach_lines_through() {
        let now = Instant::now();
        let mut pc = cli_card2(now);
        assert!(pc.is_cli_say2(LID) && pc.slash_kind(LID) == SlashKind::CliSay);
        // 見ている間、一覧が来るまで頼む（`slash <lid> -`）
        let mut fx = vec![];
        pc.set_want(Some(LID.to_owned()), &mut fx);
        pc.tick(now, &mut fx);
        assert!(sends(&fx).contains(&format!("slash {LID} -")), "{:?}", sends(&fx));
        assert_eq!(pc.detail(LID, 0).unwrap().slash, Some(vec![]), "一覧が届くまでは空（＝取り込み中）で出す");
        // 一覧が来る前の「/」は止める・来たら一覧にある名前だけ通す
        assert!(sends(&pc.act_send(LID, "/review", false, now)).is_empty());
        slash_items(&mut pc, &["review"], now);
        assert_eq!(pc.detail(LID, 0).unwrap().slash.unwrap().iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), vec!["review"]);
        for t in ["/review", "/review これを見て", "/review 見て\n添付: C:/x/a.png"] {
            let mut p = cli_card2(now);
            slash_items(&mut p, &["review"], now);
            assert_eq!(sends(&p.act_send(LID, t, false, now)), vec![format!("csay {LID} {}", b64(t))], "{t:?}");
        }
        for t in ["/clear", " /review", "/review\n/review", "/review\n2 行目"] {
            let mut p = cli_card2(now);
            slash_items(&mut p, &["review"], now);
            let fx = p.act_send(LID, t, false, now);
            assert!(sends(&fx).is_empty() && !bands(&fx)[0].1, "{t:?}");
        }
        // 添付の行（📎 が足す形）は通す・それ以外の改行は止める
        let mut p = cli_card2(now);
        let t = "見て\n添付: C:/x/a.png\n添付: C:/x/b.png";
        assert_eq!(sends(&p.act_send(LID, t, false, now)), vec![format!("csay {LID} {}", b64(t))]);
        let mut p = cli_card2(now);
        assert!(sends(&p.act_send(LID, "見て\n続き", false, now)).is_empty());
        assert!(sends(&p.act_send(LID, "見て\n添付:", false, now)).is_empty());
        assert!(sends(&p.act_send(LID, "見て\n添付: a\n続き", false, now)).is_empty());
    }

    #[test]
    fn a_server_without_clisay2_keeps_the_old_check_and_no_slash_for_a_b_card() {
        let now = Instant::now();
        let mut pc = cli_card(now, true);
        assert!(pc.is_cli_say(LID) && !pc.is_cli_say2(LID) && pc.slash_kind(LID) == SlashKind::None);
        let mut fx = vec![];
        pc.set_want(Some(LID.to_owned()), &mut fx);
        pc.tick(now, &mut fx);
        assert!(!sends(&fx).iter().any(|s| s.starts_with("slash ")), "{:?}", sends(&fx));
        for t in ["/review", "見て\n添付: C:/x/a.png"] {
            assert!(sends(&pc.act_send(LID, t, false, now)).is_empty(), "{t:?}");
        }
        // clisay2 だけで slash が無いサーバー: 添付は通る・「/」は出さない
        let mut p = cli_card_with(now, &["clisay", "clisay2"]);
        assert!(p.slash_kind(LID) == SlashKind::None && p.detail(LID, 0).unwrap().slash.is_none());
        assert_eq!(sends(&p.act_send(LID, "見て\n添付: C:/x/a.png", false, now)).len(), 1);
        assert!(sends(&p.act_send(LID, "/review", false, now)).is_empty());
    }

    #[test]
    fn a_cli_say_shows_at_once_dim_then_normal_on_ok_and_vanishes_when_refused() {
        let now = Instant::now();
        let mut pc = cli_card2(now);
        pc.act_send(LID, "やって", false, now);
        // 答えを待たずに流れに出る（送っている間は薄い「送信中」）
        assert_eq!(sending_of(&pc), vec![("やって".to_owned(), None)]);
        msg(&mut pc, Msg::Csaid { lid: LID.into(), word: "ok".into(), head: None }, now);
        assert!(sending_of(&pc).is_empty() && user_texts(&pc).len() == 2, "ok で普通の発言");
        // 本物の塊が届けば仮の表示は入れ替わる
        msg(&mut pc, Msg::Block(blk(1, 2, PK::User, "やって")), now);
        assert_eq!(user_texts(&pc), vec!["やって", "やって"]);
        assert!(pc.convs[LID].pending.is_empty());
        // 断られたら消えて、訳が帯に出る
        let mut pc = cli_card2(now);
        pc.act_send(LID, "やって", false, now);
        let fx = msg(&mut pc, Msg::Csaid { lid: LID.into(), word: "noadd".into(), head: None }, now);
        assert!(pc.convs[LID].pending.is_empty() && bands(&fx)[0].0.contains("許可か質問"));
    }

    #[test]
    fn a_cli_say_waits_45_seconds_for_the_answer_not_30() {
        let now = Instant::now();
        let mut pc = cli_card(now, true);
        pc.act_send(LID, "やって", false, now);
        let mut fx = vec![];
        pc.tick(now + Duration::from_secs(31), &mut fx);
        assert!(pc.say_wait.contains_key(LID) && bands(&fx).is_empty(), "受け口は 30 秒で諦める＝訳（slow）を待つ");
        pc.tick(now + Duration::from_secs(46), &mut fx);
        assert!(pc.say_wait.is_empty() && bands(&fx)[0].0.contains("サーバーの答えが来ませんでした"));
        // ふつうの会話は今まで通り 30 秒
        let mut plain = app_ready(now);
        plain.act_send(LID, "やって", false, now);
        let mut fx = vec![];
        plain.tick(now + Duration::from_secs(31), &mut fx);
        assert!(plain.say_wait.is_empty());
    }

    // ---------------------------------------------------------------- 印 b が外れても入力欄を出し続ける・外れている間の文は預かる

    /// 一覧を受け直して、印 b を付ける・外す（サーバーが会話の様子で付け外しする）。
    fn set_b(pc: &mut PcState, on: bool, now: Instant) {
        let mut s = pc.sessions[0].clone();
        s.say = on;
        msg(pc, Msg::Sessions(vec![s]), now);
    }

    fn held_text(pc: &PcState) -> Option<String> {
        pc.convs[LID].held.as_ref().map(|h| h.text.clone())
    }

    fn held_blocks(pc: &PcState) -> Vec<String> {
        pc.detail(LID, 0).unwrap().blocks.iter().filter_map(|b| if let m::BlockKind::Held(t) = &b.kind { Some(t.clone()) } else { None }).collect()
    }

    #[test]
    fn a_card_that_had_b_once_keeps_its_input_box_when_b_goes_and_one_that_never_had_it_does_not() {
        let now = Instant::now();
        let mut pc = cli_card2(now);
        assert!(pc.cli_b_seen.contains(LID) && !pc.cli_read_only(LID));
        set_b(&mut pc, false, now);
        assert!(!pc.is_cli_say(LID), "今は送れない");
        assert!(pc.cli_say_shown(LID) && pc.cli_say_shown2(LID) && pc.cli_held_target(LID), "入力欄（と 📎・「/」）は出し続ける");
        assert!(!pc.cli_read_only(LID));
        // 一度も印 b が付かない会話には出さない（今まで通り閲覧のみ）
        let never = cli_card_o_only(now);
        assert!(!never.cli_say_shown(LID) && never.cli_read_only(LID));
        // サーバーが言わない（clisay 無し）なら何も変わらない
        let mut old = cli_card(now, false);
        set_b(&mut old, false, now);
        assert!(!old.cli_say_shown(LID));
        // 会話ごとの覚え: 一覧から消えたら捨てる・つなぎ直したら捨てる
        let mut gone = cli_card2(now);
        msg(&mut gone, Msg::Sessions(vec![]), now);
        assert!(gone.cli_b_seen.is_empty());
        pc.on_event(Event::State(State::Down), now);
        assert!(pc.cli_b_seen.is_empty(), "接続が替わったら捨てる");
    }

    #[test]
    fn a_card_whose_b_is_off_still_asks_for_the_slash_list_until_it_arrives_and_only_a_really_empty_list_is_unusable() {
        let now = Instant::now();
        let mut pc = cli_card2(now);
        set_b(&mut pc, false, now); // 開いた時に作業中（印 b が外れている）
        assert!(pc.slash_kind(LID) == SlashKind::CliSay, "一度でも印 b が付いた会話は、外れていても一覧を頼む");
        let mut fx = vec![];
        pc.set_want(Some(LID.to_owned()), &mut fx);
        pc.tick(now, &mut fx);
        assert_eq!(slash_asks(&fx), vec![format!("slash {LID} -")]);
        assert_eq!(pc.detail(LID, 0).unwrap().slash, Some(vec![]), "届くまでは取り込み中");
        let mut fx = vec![];
        pc.tick(now + Duration::from_secs(9), &mut fx);
        assert!(slash_asks(&fx).is_empty(), "9 秒では頼み直さない");
        pc.tick(now + Duration::from_secs(11), &mut fx);
        assert_eq!(slash_asks(&fx), vec![format!("slash {LID} -")], "届くまで間をあけて頼み直す");
        slash_items(&mut pc, &["review"], now);
        assert_eq!(pc.detail(LID, 0).unwrap().slash.unwrap().iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), vec!["review"]);
        // 届いた一覧が本当に空の時だけ使えない
        let mut empty = cli_card2(now);
        set_b(&mut empty, false, now);
        slash_items(&mut empty, &[], now);
        assert_eq!(empty.detail(LID, 0).unwrap().slash, None);
        // 一度も印 b が付かなかった会話には頼まない
        let mut never = cli_card_o_only(now);
        let mut fx = vec![];
        never.set_want(Some(LID.to_owned()), &mut fx);
        never.tick(now, &mut fx);
        assert!(slash_asks(&fx).is_empty());
    }

    #[test]
    fn a_text_typed_while_b_is_off_is_held_not_sent_and_goes_the_moment_b_comes_back() {
        let now = Instant::now();
        let mut pc = cli_card2(now);
        set_b(&mut pc, false, now);
        let fx = pc.act_send(LID, "続けて", false, now);
        assert!(sends(&fx).is_empty(), "受け口へは送らない");
        assert_eq!(bands(&fx), vec![("作業の区切りを待っています。送れるようになったらすぐ送ります".to_owned(), true)]);
        assert_eq!(held_text(&pc).as_deref(), Some("続けて"));
        assert_eq!(held_blocks(&pc), vec!["続けて"], "流れに薄く出す");
        // 「後で送る」の鍵で打っても同じ（外れている間は後で送るの並びへ積まない）
        let fx = pc.act_send(LID, "もう一つ", true, now);
        assert!(sends(&fx).is_empty() && bands(&fx)[0].0.contains("1 つあります") && !bands(&fx)[0].1, "{fx:?}");
        assert!(pc.convs[LID].queued.is_empty() && held_text(&pc).as_deref() == Some("続けて"), "会話ごとに 1 つ");
        // 印 b がまだ無い間は見回りでも送らない
        let mut fx = vec![];
        pc.tick(now + Duration::from_secs(60), &mut fx);
        assert!(sends(&fx).iter().all(|s| !s.starts_with("csay")), "{fx:?}");
        // 印 b が付いたらすぐ csay
        set_b(&mut pc, true, now + Duration::from_secs(61));
        let mut fx = vec![];
        pc.tick(now + Duration::from_secs(61), &mut fx);
        assert_eq!(sends(&fx), vec![format!("csay {LID} {}", b64("続けて"))]);
        assert!(held_text(&pc).is_none() && held_blocks(&pc).is_empty());
        assert_eq!(sending_of(&pc), vec![("続けて".to_owned(), None)], "送っている間は仮の「送信中」");
        let fx = msg(&mut pc, Msg::Csaid { lid: LID.into(), word: "ok".into(), head: None }, now + Duration::from_secs(62));
        assert!(bands(&fx).iter().all(|b| b.1) && held_text(&pc).is_none());
    }

    #[test]
    fn a_held_text_that_is_refused_goes_back_to_held_and_a_forbidden_one_is_refused_up_front() {
        let now = Instant::now();
        let mut pc = cli_card2(now);
        set_b(&mut pc, false, now);
        pc.act_send(LID, "続けて", false, now);
        set_b(&mut pc, true, now);
        let mut fx = vec![];
        pc.tick(now + Duration::from_secs(1), &mut fx);
        assert_eq!(sends(&fx).len(), 1);
        // サーバーが「また作業中」と断った: 字は預かりへ戻る（仮の泡は残さない・すぐ送り直す輪にならない）
        let fx = msg(&mut pc, Msg::Csaid { lid: LID.into(), word: "noadd".into(), head: None }, now + Duration::from_secs(2));
        assert_eq!(held_text(&pc).as_deref(), Some("続けて"), "{fx:?}");
        assert!(pc.convs[LID].pending.is_empty() && bands(&fx).len() == 1 && !bands(&fx)[0].1);
        let mut fx = vec![];
        pc.tick(now + Duration::from_secs(3), &mut fx);
        assert!(sends(&fx).is_empty(), "3 秒は待つ");
        pc.tick(now + Duration::from_secs(6), &mut fx);
        assert_eq!(sends(&fx).len(), 1, "待った後は送り直す");
        // 預かる前に、送れない形（改行・頭の @ など）は欄の字を消さず断る
        let mut p = cli_card2(now);
        set_b(&mut p, false, now);
        let fx = p.act_send(LID, "@file", false, now);
        assert!(held_text(&p).is_none() && !bands(&fx)[0].1);
    }

    #[test]
    fn a_held_text_still_waiting_after_10_minutes_goes_back_to_the_input_box() {
        let now = Instant::now();
        let mut pc = cli_card2(now);
        set_b(&mut pc, false, now);
        pc.act_send(LID, "続けて", false, now);
        let mut fx = vec![];
        pc.tick(now + Duration::from_secs(599), &mut fx);
        assert!(held_text(&pc).is_some() && !fx.iter().any(|e| matches!(e, Effect::Restore { .. })));
        pc.tick(now + Duration::from_secs(600), &mut fx);
        assert!(held_text(&pc).is_none() && held_blocks(&pc).is_empty());
        assert!(fx.contains(&Effect::Restore { session: LID.to_owned(), text: "続けて".to_owned() }), "{fx:?}");
        assert_eq!(bands(&fx), vec![("送れませんでした（PC の会話が作業中のまま）".to_owned(), false)]);
    }

    // ---------------------------------------------------------------- 会話のカードごとの `can`（caps clicap）

    const ALL_CAN: &str = "send,via_orca,via_borrow,slash,model,topen,perm,stop,files";

    /// サーバーが `can <lid> <語,…|->` と言った行（core の読み手を通す）。
    fn can_line(lid: &str, words: &str) -> Msg {
        proto::parse(&format!("can {lid} {words}")).unwrap()
    }

    /// 印 b の CLI の会話（サーバーと同じ能力・止める・ターミナルで開く・できる事の表 clicap）。
    fn can_card(now: Instant) -> PcState {
        cli_card_with(now, &["clisay", "clisay2", "slash", "clistop", "topen", "clicap"])
    }

    fn has_term(pc: &PcState) -> bool {
        pc.detail(LID, 0).unwrap().handoffs.contains(&m::HandoffAction::OpenTerminal { pc_id: "pc1".into() })
    }

    #[test]
    fn can_lines_are_taken_per_connection_per_pc_and_dropped_when_it_ends() {
        let now = Instant::now();
        // clicap を言わないサーバーの can は覚えない（知らない行を送ってくる古いサーバー・caps が来る前）
        let mut old = cli_card(now, true);
        old.dirty = false;
        msg(&mut old, can_line(LID, ALL_CAN), now);
        assert!(old.can.is_empty() && !old.dirty);
        let mut fresh = PcState::new("pc1", "自宅", now);
        msg(&mut fresh, can_line(LID, ALL_CAN), now);
        assert!(fresh.can.is_empty());
        // clicap の接続: 覚える・同じ物でもう一度来ても画面を作り直さない・変われば作り直す
        let mut pc = can_card(now);
        msg(&mut pc, can_line(LID, "send,slash"), now);
        assert_eq!(pc.can[LID], proto::CliCan { send: true, slash: true, ..Default::default() });
        pc.dirty = false;
        msg(&mut pc, can_line(LID, "send,slash"), now);
        assert!(!pc.dirty);
        msg(&mut pc, can_line(LID, "send"), now);
        assert!(pc.dirty && !pc.can[LID].slash);
        // 2 台のサーバーで混ざらない（PC ごとに持つ）
        let other = can_card(now);
        assert!(other.can.is_empty());
        // 切れたら捨てる・つなぎ直し（caps の言い直し）でも空から
        msg(&mut pc, can_line(LID, ALL_CAN), now);
        pc.on_event(Event::State(State::Down), now);
        assert!(pc.can.is_empty());
        let mut pc = can_card(now);
        msg(&mut pc, can_line(LID, ALL_CAN), now);
        pc.on_event(Event::Msg(Msg::Caps({ let mut c = caps_all(); c.0.push("clicap".into()); c })), now);
        assert!(pc.can.is_empty(), "hello で空へ");
        msg(&mut pc, can_line(LID, ALL_CAN), now);
        pc.reset_link(now);
        assert!(pc.can.is_empty());
    }

    #[test]
    fn can_is_kept_up_to_the_list_limit_and_only_unlisted_cards_make_room() {
        let now = Instant::now();
        let lid = |i: usize| format!("local_{i:08x}-0000-4000-8000-000000000000");
        let mut pc = can_card(now);
        // 一覧に出ているカード 64 件ぶん
        let listed: Vec<proto::Session> = (0..proto::CAN_MAX).map(|i| session(&lid(i), "x", 5)).collect();
        msg(&mut pc, Msg::Sessions(listed), now);
        for i in 0..proto::CAN_MAX {
            msg(&mut pc, can_line(&lid(i), "send"), now);
        }
        assert_eq!(pc.can.len(), proto::CAN_MAX);
        // 一覧に無いカードの can は、満杯なら覚えない
        msg(&mut pc, can_line(&lid(1000), "send"), now);
        assert!(pc.can.len() == proto::CAN_MAX && !pc.can.contains_key(&lid(1000)));
        // 覚えているカードの更新は通る
        msg(&mut pc, can_line(&lid(3), "send,stop"), now);
        assert!(pc.can[&lid(3)].stop);
        // 一覧から外れたカードがあれば、その分を空けて新しいカードを覚える（数は上限のまま）
        let mut shorter: Vec<proto::Session> = (1..proto::CAN_MAX).map(|i| session(&lid(i), "x", 5)).collect();
        shorter.push(session(&lid(1000), "x", 5));
        msg(&mut pc, Msg::Sessions(shorter), now);
        msg(&mut pc, can_line(&lid(1000), "send"), now);
        assert!(pc.can.len() == proto::CAN_MAX && pc.can.contains_key(&lid(1000)) && !pc.can.contains_key(&lid(0)));
    }

    #[test]
    fn without_can_every_decision_is_as_before_and_with_all_words_nothing_changes() {
        let now = Instant::now();
        // can の来ていないカード（古いサーバー・clicap を言っても can がまだ来ていないカード）は今まで通り
        let pc = can_card(now);
        assert!(pc.is_cli_say(LID) && pc.cli_say_shown(LID) && !pc.cli_read_only(LID) && pc.slash_kind(LID) == SlashKind::CliSay && has_term(&pc));
        let mut full = can_card(now);
        msg(&mut full, can_line(LID, ALL_CAN), now);
        assert!(full.is_cli_say(LID) && full.cli_say_shown(LID) && !full.cli_read_only(LID) && full.slash_kind(LID) == SlashKind::CliSay && has_term(&full), "全部の語が来ても同じ");
        assert_eq!(sends(&full.act_stop(LID)), vec![format!("cli stop {LID}")]);
        assert_eq!(sends(&full.act_topen(LID, now)), vec![format!("topen {LID} auto")]);
        assert_eq!(sends(&can_card(now).act_stop(LID)), vec![format!("cli stop {LID}")], "can が来ていない札は今まで通り止められる");
    }

    #[test]
    fn a_word_missing_from_can_closes_just_that_decision() {
        let now = Instant::now();
        let with = |words: &str| {
            let mut pc = can_card(now);
            msg(&mut pc, can_line(LID, words), now);
            pc
        };
        // send が無い: 送れるカードとしては扱わない（印 b があっても）
        let p = with("slash,stop,topen,perm,files");
        assert!(!p.is_cli_say(LID) && !p.cli_read_only(LID));
        assert!(p.cli_held_target(LID), "一度でも印 b が付いた札は預かりの札のまま（send を見ない）");
        // slash が無い: 「/」の一覧を頼まない・出さない・送らない
        let mut p = with("send,stop,topen,perm,files");
        assert!(p.is_cli_say(LID) && p.slash_kind(LID) == SlashKind::None && p.detail(LID, 0).unwrap().slash.is_none());
        assert!(sends(&p.act_send(LID, "/review", false, now)).is_empty());
        let mut fx = vec![];
        p.set_want(Some(LID.to_owned()), &mut fx);
        p.tick(now, &mut fx);
        assert!(!sends(&fx).iter().any(|s| s.starts_with("slash ")), "{:?}", sends(&fx));
        // stop が無い: 止める命令を送らない
        let mut p = with("send,slash,topen,perm,files");
        let fx = p.act_stop(LID);
        assert!(sends(&fx).is_empty() && !bands(&fx)[0].1, "{fx:?}");
        // topen が無い: ボタンを出さず・押しても送らない
        let mut p = with("send,slash,stop,perm,files");
        assert!(!has_term(&p));
        let fx = p.act_topen(LID, now);
        assert!(sends(&fx).is_empty() && !bands(&fx)[0].1, "{fx:?}");
        // 語が 1 つも無いカード（`-`）は全部閉じる
        let mut p = with("-");
        assert!(!p.is_cli_say(LID) && p.slash_kind(LID) == SlashKind::None && !has_term(&p) && sends(&p.act_stop(LID)).is_empty() && sends(&p.act_topen(LID, now)).is_empty());
        // 知らない語だけ（サーバーが新しい）も `-` と同じ（来なかった語は偽）
        let p = with("future_word");
        assert!(!p.is_cli_say(LID));
    }

    #[test]
    fn can_never_widens_what_the_marks_say() {
        let now = Instant::now();
        // 印 b が無い（印 o だけ）カードは、can が全部あっても閲覧のみのまま（両方真の時だけ真）
        let mut o = cli_card_o_only(now);
        o.on_event(Event::Msg(Msg::Caps({ let mut c = caps_all(); c.0.extend(["clisay", "clisay2", "slash", "clicap"].map(String::from)); c })), now);
        msg(&mut o, can_line(LID, ALL_CAN), now);
        assert!(!o.is_cli_say(LID) && !o.cli_say_shown(LID), "印 b が無い");
        // 印 o が無い（ふつうの会話）なら CLI の会話の判定には入らない
        let mut app = app_ready(now);
        app.on_event(Event::Msg(Msg::Caps({ let mut c = caps_all(); c.0.extend(["clisay", "slash", "clicap"].map(String::from)); c })), now);
        msg(&mut app, can_line(LID, ALL_CAN), now);
        assert!(!app.is_cli_say(LID));
        // 送れる Claude のアプリの会話: 担当の区別は残す（ClaudeApp）・send と slash の両方が要る
        assert!(app.is_claude_app(LID) && app.slash_kind(LID) == SlashKind::ClaudeApp);
        msg(&mut app, can_line(LID, "slash"), now);
        assert!(!app.is_claude_app(LID) && app.slash_kind(LID) == SlashKind::None, "send が無い");
        msg(&mut app, can_line(LID, "send"), now);
        assert!(app.is_claude_app(LID) && app.slash_kind(LID) == SlashKind::None, "slash が無い");
        // 送れる Codex のアプリの会話: 担当が codex なら CodexApp（slash3 も要る）
        let mut cx = app_ready(now);
        cx.on_event(Event::Msg(Msg::Caps({ let mut c = caps_all(); c.0.extend(["slash", "slash3", "clicap"].map(String::from)); c })), now);
        cx.sessions[0].src = "codex".into();
        assert!(cx.is_codex_app(LID) && !cx.is_claude_app(LID) && cx.slash_kind(LID) == SlashKind::CodexApp);
        msg(&mut cx, can_line(LID, "send,slash"), now);
        assert!(cx.is_codex_app(LID) && cx.slash_kind(LID) == SlashKind::CodexApp);
        msg(&mut cx, can_line(LID, "send"), now);
        assert!(cx.is_codex_app(LID) && cx.slash_kind(LID) == SlashKind::None);
        msg(&mut cx, can_line(LID, "-"), now);
        assert!(!cx.is_codex_app(LID));
    }

    #[test]
    fn can_only_narrows_the_claude_cli_kind_and_the_state_reason_ignores_can() {
        let now = Instant::now();
        // 担当が claude でない印 b のカード: can が send を言っても送れるカードにはならない（担当が claude かつ send＝スマホの markCliSay と同じ AND・can は印を広げない）
        let mut pc = can_card(now);
        pc.sessions[0].src = "gemini".into();
        pc.cli_b_seen.clear(); // 担当が gemini のカードとして届いた（印 b を数えていない）
        assert!(!pc.is_cli_say(LID) && !pc.cli_say_shown(LID));
        msg(&mut pc, can_line(LID, "send"), now);
        assert!(!pc.is_cli_say(LID) && !pc.cli_say_shown(LID) && !pc.cli_b_seen.contains(LID), "can が send を言っても係が claude でなければ送れる札ではない");
        // 担当が claude でも、can に send が無ければ送れるカードではない
        let mut c = can_card(now);
        msg(&mut c, can_line(LID, "slash,stop"), now);
        assert!(!c.is_cli_say(LID));
        // 印 b が外れても入力欄を出し続ける（一度でも送れたカード）のは can の send があるカード
        let mut w = can_card(now);
        msg(&mut w, can_line(LID, ALL_CAN), now);
        set_b(&mut w, false, now);
        assert!(!w.is_cli_say(LID) && w.cli_say_shown(LID) && !w.cli_read_only(LID));
        // 預かりのカード（印 b が外れている）は send を見ない＝can に send が無くても今まで通り預かる
        msg(&mut w, can_line(LID, "slash,stop"), now);
        assert!(w.cli_say_shown(LID) && w.cli_held_target(LID) && !w.cli_read_only(LID), "預かりは send で止めない");
        // 印 o・b が無い（考え中）のカードは、can が send を言っていても閲覧のみ（待機中に限る）
        let mut thinking = cli_card_o_only(now);
        thinking.on_event(Event::Msg(Msg::Caps({ let mut c = caps_all(); c.0.extend(["clisay", "clicap"].map(String::from)); c })), now);
        msg(&mut thinking, can_line(LID, ALL_CAN), now);
        assert!(thinking.cli_read_only(LID) && !thinking.is_cli_say(LID));
        // 状態の訳（cli_read_only）は can を見ない＝can が send を言わない（裏でない CLI の会話）でも「バックグラウンドで待機中の CLI の会話にだけ送れます」の訳が出る
        for words in ["-", "topen", "slash,stop", "send"] {
            msg(&mut thinking, can_line(LID, words), now);
            assert!(thinking.cli_read_only(LID) && !thinking.is_cli_say(LID), "can={words}");
        }
    }

    /// 考え中の裏の会話にも送れる（Claude Code が預かって作業の区切りで読む＝`csaid later`）。
    /// `cliqb` を言わないサーバー・`can` が `send` を言わない裏でない CLI の会話は今のまま閲覧のみ。
    #[test]
    fn a_thinking_background_chat_takes_messages_only_when_the_receiver_says_cliqb() {
        let now = Instant::now();
        let thinking = |words: &[&str]| {
            let mut pc = cli_card_with(now, words);
            pc.sessions[0].say = false; // 印 b が外れている（考え中）
            pc.cli_b_seen.clear();
            msg(&mut pc, Msg::ConvState { epoch: 1, state: proto::ConvState::Busy }, now);
            pc
        };
        // 言わないサーバー: 今まで通り（閲覧のみ・入力欄を開けない・一言も出さない）
        let mut old = thinking(&["clisay", "clicap"]);
        msg(&mut old, can_line(LID, ALL_CAN), now);
        assert!(old.cli_read_only(LID) && !old.is_cli_say(LID) && !old.cli_qb(LID) && !old.detail(LID, 0).unwrap().cli_qb);
        // 言うサーバー: can が send を言う裏の会話は、考え中でも入力欄を開けて送れる
        let mut pc = thinking(&["clisay", "clicap", "cliqb"]);
        assert!(pc.cli_read_only(LID), "can がまだ来ていない（裏の会話かどうか分からない）間は今まで通り");
        msg(&mut pc, can_line(LID, ALL_CAN), now);
        assert!(!pc.cli_read_only(LID) && pc.is_cli_say(LID) && pc.cli_qb(LID) && pc.detail(LID, 0).unwrap().cli_qb);
        assert!(!pc.cli_held_target(LID), "預かりにしない（受け口へすぐ送る）");
        // 送る: 預からず（後で送るにもしない）csay を 1 本・CLI の会話の形（前の会話へ戻す印 b を付けない）
        let fx = pc.act_send(LID, "ついでにこれも", true, now);
        assert_eq!(sends(&fx), vec![proto::cmd_csay(LID, "ついでにこれも", false).unwrap()], "{fx:?}");
        assert!(pc.detail(LID, 0).unwrap().queued.is_empty());
        // 訳 later: 「作業の区切りで読まれます」（送った側）
        let fx = msg(&mut pc, Msg::Csaid { lid: LID.into(), word: "later".into(), head: None }, now);
        assert_eq!(bands(&fx), vec![("作業の区切りで読まれます".to_owned(), true)]);
        // サーバーが断った時（許可・問いの画面が出ている）は今の訳
        let fx = pc.act_send(LID, "答えのつもり", false, now);
        assert_eq!(sends(&fx).len(), 1);
        let fx = msg(&mut pc, Msg::Csaid { lid: LID.into(), word: "noadd".into(), head: None }, now);
        assert!(!bands(&fx)[0].1);
        // can が send を言わない（裏でない CLI の会話）: 閲覧のみのまま
        msg(&mut pc, can_line(LID, "slash,stop"), now);
        assert!(pc.cli_read_only(LID) && !pc.cli_qb(LID));
        // 一度でも印 b が付いた会話は、can が来ていなくても対象（外れている間は考え中）
        let mut seen = thinking(&["clisay", "cliqb"]);
        set_b(&mut seen, true, now);
        set_b(&mut seen, false, now);
        assert!(seen.cli_qb(LID) && seen.is_cli_say(LID) && !seen.cli_read_only(LID));
        // Claude の担当でないカードは対象にしない
        let mut other = thinking(&["clisay", "clicap", "cliqb"]);
        msg(&mut other, can_line(LID, ALL_CAN), now);
        other.sessions[0].src = "gemini".into();
        assert!(!other.cli_qb(LID));
    }

    #[test]
    fn the_permission_card_and_its_answer_need_perm_when_can_is_given() {
        let now = Instant::now();
        let mut pc = ready(now);
        pc.on_event(Event::Msg(Msg::Caps({ let mut c = caps_all(); c.0.push("clicap".into()); c })), now);
        msg(&mut pc, Msg::CliPerm { lid: LID.into(), rid: Some("p12".into()), text: "Bash\techo hi".into() }, now);
        let cards = |pc: &PcState| pc.detail(LID, 0).unwrap().blocks.iter().filter(|b| matches!(&b.kind, m::BlockKind::Permission(c) if c.answer.is_none())).count();
        assert_eq!(cards(&pc), 1, "can が来ていない札は今まで通り");
        // perm が無いカード: カードを出さない・答えも送らない
        msg(&mut pc, can_line(LID, "send,slash,stop"), now);
        assert_eq!(cards(&pc), 0);
        let fx = pc.act_perm(LID, "p12", &PermAnswer::Allow);
        assert!(sends(&fx).is_empty() && !bands(&fx)[0].1, "{fx:?}");
        let fx = pc.act_plan(LID, "p12", &m::PlanAnswer::Approve);
        assert!(sends(&fx).is_empty() && !bands(&fx)[0].1, "{fx:?}");
        // perm があるカード: 出る・答えられる
        msg(&mut pc, can_line(LID, "send,perm"), now);
        assert_eq!(cards(&pc), 1);
        assert_eq!(sends(&pc.act_perm(LID, "p12", &PermAnswer::Allow)), vec![format!("cli perm {LID} p12 y")]);
    }

    #[test]
    fn attach_needs_files_when_can_is_given() {
        let now = Instant::now();
        let mut pc = can_card(now);
        assert!(pc.can_allows(LID, |c| c.files), "can が来ていない札は今まで通り");
        msg(&mut pc, can_line(LID, "send,slash"), now);
        assert!(!pc.can_allows(LID, |c| c.files) && pc.can_allows(LID, |c| c.send));
        msg(&mut pc, can_line(LID, "send,files"), now);
        assert!(pc.can_allows(LID, |c| c.files));
        assert!(pc.can_allows("local_0000000c-0000-4000-8000-00000000000c", |c| c.files), "別の札の can は関係しない");
    }

    // ---------------------------------------------------------------- 会話どうしの転送（caps xfwd・cfwd・cfwdd）

    /// 会話 3 本（LID・LID2・LID3・どれも印 b の裏の会話）のサーバー。`words` は caps へ足す語。
    fn fwd_card(now: Instant, words: &[&str]) -> PcState {
        let mut pc = cli_card_with(now, words);
        let mk = |lid: &str, title: &str, last: u64| {
            let mut s = session(lid, title, last);
            s.agent = false;
            s.live = false;
            s.ro = true;
            s.say = true;
            s
        };
        msg(&mut pc, Msg::Sessions(vec![mk(LID, "元の会話", 5), mk(LID2, "送り先 B", 4), mk(LID3, "送り先 C", 3)]), now);
        pc
    }

    #[test]
    fn forward_targets_are_only_offered_by_an_xfwd_receiver_and_only_the_ones_that_can_send() {
        let now = Instant::now();
        // xfwd を言わないサーバーは出さない（clicap で can が来ていても）
        let mut old = fwd_card(now, &["clisay", "clicap"]);
        msg(&mut old, can_line(LID2, "send"), now);
        assert_eq!(old.fwd_targets(), None);
        // 言うサーバー: can が send を言う会話だけ（can の来ていない会話・send の無い会話は入らない）
        let mut pc = fwd_card(now, &["clisay", "clicap", "xfwd"]);
        assert_eq!(pc.fwd_targets(), Some(Default::default()), "can が 1 つも来ていない間は送り先が無い");
        msg(&mut pc, can_line(LID, "send"), now);
        msg(&mut pc, can_line(LID2, "send,files"), now);
        msg(&mut pc, can_line(LID3, "slash"), now);
        let t = pc.fwd_targets().unwrap();
        assert!(t.contains(LID) && t.contains(LID2) && !t.contains(LID3), "{t:?}");
        // 切れたら出さない
        pc.on_event(Event::State(State::Down), now);
        assert_eq!(pc.fwd_targets(), None);
    }

    #[test]
    fn forward_sends_cfwd_to_a_target_that_can_send_and_refuses_the_rest() {
        let now = Instant::now();
        let mut pc = fwd_card(now, &["clisay", "clicap", "xfwd"]);
        msg(&mut pc, can_line(LID, "send"), now);
        msg(&mut pc, can_line(LID2, "send"), now);
        msg(&mut pc, can_line(LID3, "slash"), now);
        let text = "調べた結果です\n1. 一つ目\n2. 二つ目";
        let fx = pc.act_forward(LID, LID2, text);
        assert_eq!(sends(&fx), vec![proto::cmd_cfwd(LID, LID2, text).unwrap()], "{fx:?}");
        assert!(bands(&fx).is_empty(), "結果は cfwdd の訳が帯に出る");
        // 送らない物（どれも帯に訳）
        for (to, t, why) in [
            (LID, "x", "同じ会話"),
            (LID3, "x", "文を受けられない"),
            ("local_0000000f-0000-4000-8000-00000000000f", "x", "同じ PC"),
            (LID2, "   ", "転送する文がありません"),
        ] {
            let fx = pc.act_forward(LID, to, t);
            assert!(sends(&fx).is_empty() && !bands(&fx)[0].1 && bands(&fx)[0].0.contains(why), "{to}: {fx:?}");
        }
        // 長すぎる（サーバーの SAY_MAX）は送らず、選んで絞るよう言う
        let fx = pc.act_forward(LID, LID2, &"あ".repeat(1001));
        assert!(sends(&fx).is_empty() && bands(&fx)[0].0.contains("長すぎ") && bands(&fx)[0].0.contains("1000"), "{fx:?}");
        assert_eq!(sends(&pc.act_forward(LID, LID2, &"あ".repeat(1000))).len(), 1);
        // 送り元が知らない会話・つながっていない時
        pc.on_event(Event::State(State::Down), now);
        let fx = pc.act_forward(LID, LID2, "x");
        assert!(sends(&fx).is_empty() && !bands(&fx)[0].1);
    }

    #[test]
    fn forward_is_never_sent_to_a_receiver_without_xfwd() {
        let now = Instant::now();
        let mut pc = fwd_card(now, &["clisay", "clicap"]);
        msg(&mut pc, can_line(LID2, "send"), now);
        let fx = pc.act_forward(LID, LID2, "x");
        assert!(sends(&fx).is_empty() && !bands(&fx)[0].1 && bands(&fx)[0].0.contains("転送できません"), "{fx:?}");
    }

    #[test]
    fn cfwdd_words_become_bands_with_the_target_title() {
        let now = Instant::now();
        let mut pc = fwd_card(now, &["clisay", "clicap", "xfwd"]);
        let word = |pc: &mut PcState, w: &str| bands(&msg(pc, Msg::Cfwdd { from: LID.into(), to: LID2.into(), word: w.into() }, now));
        assert_eq!(word(&mut pc, "ok"), vec![("送り先 B へ転送しました".to_owned(), true)]);
        assert_eq!(word(&mut pc, "queued"), vec![("送り先 B は作業中のため PC が預かりました".to_owned(), true)]);
        assert_eq!(word(&mut pc, "cut"), vec![("送り先 B へ転送しました（長いので末尾を切りました）".to_owned(), true)], "受け口が末尾を切った");
        assert_eq!(word(&mut pc, "busy"), vec![("前の転送を送っています（少し待ってからもう一度）".to_owned(), false)]);
        for w in ["full", "nocan", "same", "denied", "running", "gone", "zzz"] {
            let b = word(&mut pc, w);
            assert!(b.len() == 1 && !b[0].1 && !b[0].0.is_empty(), "{w}: {b:?}");
        }
        // CLI の会話へは csaid_cli の言い方（running）
        assert!(word(&mut pc, "running")[0].0.contains("AI が考え中"));
        // この PC の会話でない訳は読み捨てる
        let other = bands(&msg(&mut pc, Msg::Cfwdd { from: "local_0000000f-0000-4000-8000-00000000000f".into(), to: "local_00000010-0000-4000-8000-000000000010".into(), word: "ok".into() }, now));
        assert!(other.is_empty());
    }

    fn b64(s: &str) -> String {
        // csay の行の 3 つ目が base64url の字（空は `.`）＝サーバーの行の字の形と同じ
        proto::cmd_csay(LID, s, false).unwrap().split(' ').nth(2).unwrap().to_owned()
    }

    // ---------------------------------------------------------------- 打った文を失わない

    /// この会話の入力欄へ戻す頼みの字。
    fn restores(fx: &[Effect]) -> Vec<String> {
        fx.iter().filter_map(|e| match e {
            Effect::Restore { session, text } if session == LID => Some(text.clone()),
            _ => None,
        }).collect()
    }

    /// 新しい会話の画面に残す頼み（引き継ぎの元, 文）。
    fn kept(fx: &[Effect]) -> Vec<(Option<String>, String)> {
        fx.iter().filter_map(|e| match e {
            Effect::KeepNew { from, text } => Some((from.clone(), text.clone())),
            _ => None,
        }).collect()
    }

    fn csays(fx: &[Effect]) -> Vec<String> {
        sends(fx).into_iter().filter(|c| c.starts_with("csay ")).collect()
    }

    fn ticked(pc: &mut PcState, at: Instant) -> Vec<Effect> {
        let mut fx = vec![];
        pc.tick(at, &mut fx);
        fx
    }

    #[test]
    fn unanswered_queued_text_goes_back_to_the_input_box_and_is_not_sent_again() {
        let now = Instant::now();
        // 後で送る・今すぐ送信を送った直後の 切断・つなぎ直し・返事なし
        for now_button in [false, true] {
            for end in ["down", "hello", "timeout"] {
                let what = format!("{end} now_button={now_button}");
                let mut pc = ready(now);
                pc.act_send(LID, "あとで", true, now);
                let at = now + Duration::from_secs(10);
                let fx = if now_button { pc.act_queue_now(LID, 0, "あとで", at) } else { ticked(&mut pc, at) };
                assert_eq!(csays(&fx).len(), 1, "{what}");
                assert!(pc.convs[LID].queued.is_empty(), "{what}");
                match end {
                    "down" => {
                        pc.on_event(Event::State(State::Down), at);
                    }
                    "hello" => {
                        msg(&mut pc, Msg::Caps(caps_all()), at);
                    }
                    _ => {}
                }
                let later = at + Duration::from_secs(if end == "timeout" { 100 } else { 1 });
                let fx = ticked(&mut pc, later);
                assert_eq!(restores(&fx), ["あとで"], "{what}");
                assert!(bands(&fx).iter().any(|(t, ok)| !ok && t.contains("送れたか分からない")), "{what}: {fx:?}");
                assert!(csays(&fx).is_empty() && pc.convs[LID].queued.is_empty(), "自動で送り直さない: {what}");
                assert!(restores(&ticked(&mut pc, later + Duration::from_secs(1))).is_empty(), "二重に戻さない: {what}");
            }
        }
        // 画面から打った文は今まで通り（仮の表示の「分かりません」）＝欄へは戻さない
        let mut pc = ready(now);
        pc.act_send(LID, "打った文", false, now);
        pc.on_event(Event::State(State::Down), now);
        assert!(restores(&ticked(&mut pc, now)).is_empty());
        assert!(sending_of(&pc)[0].1.as_deref().is_some_and(|w| w.contains("分かりません")));
    }

    #[test]
    fn a_refused_send_gives_the_text_back_only_when_it_surely_was_not_sent() {
        let now = Instant::now();
        let said = |pc: &mut PcState, word: &str| msg(pc, Msg::Csaid { lid: LID.into(), word: word.into(), head: None }, now);
        for (word, back) in [("running", true), ("busy", true), ("gone", true), ("full", true), ("ro", true), ("zzz", true), ("ok", false), ("queued", false), ("later", false), ("wait", false), ("nosent", false), ("error", false), ("maybe", false)] {
            let mut pc = ready(now);
            pc.act_send(LID, "打った文", false, now);
            assert_eq!(restores(&said(&mut pc, word)) == ["打った文"], back, "アプリの会話 {word}");
        }
        for (word, back) in [("noadd", true), ("gone", true), ("stop", true), ("dialog", true), ("ok", false), ("maybe", false), ("later", false), ("slow", false), ("error", false), ("copy", false)] {
            let mut pc = cli_card(now, true);
            pc.act_send(LID, "打った文", false, now);
            assert_eq!(restores(&said(&mut pc, word)) == ["打った文"], back, "CLI の会話 {word}");
        }
        // 本物の発言がもう届いていた（送れていた）文は戻さない
        let mut pc = ready(now);
        pc.act_send(LID, "届いた文", false, now);
        msg(&mut pc, Msg::Block(blk(1, 2, PK::User, "届いた文")), now);
        assert!(restores(&said(&mut pc, "running")).is_empty());
    }

    #[test]
    fn a_command_the_link_did_not_take_puts_the_text_back_where_it_was() {
        let now = Instant::now();
        // 画面から打った文: 欄へ・仮の表示は消す
        let mut pc = ready(now);
        let cmd = csays(&pc.act_send(LID, "打った文", false, now)).remove(0);
        assert_eq!(restores(&pc.send_failed(&cmd)), ["打った文"]);
        assert!(sending_of(&pc).is_empty() && !pc.say_wait.contains_key(LID));
        // 後で送る・今すぐ送信: 送っていないと分かるので並びへ戻す
        for now_button in [false, true] {
            let mut pc = ready(now);
            pc.act_send(LID, "あとで", true, now);
            let at = now + Duration::from_secs(10);
            let fx = if now_button { pc.act_queue_now(LID, 0, "あとで", at) } else { ticked(&mut pc, at) };
            assert!(pc.send_failed(&csays(&fx)[0]).is_empty());
            assert_eq!(pc.convs[LID].queued, ["あとで"], "now_button={now_button}");
        }
        // 新しい会話
        let mut pc = new_ready(now, true);
        let cmd = sends(&pc.act_new(&req(Some("opus"), None, PermissionMode::AskEach), now)).remove(0);
        assert_eq!(kept(&pc.send_failed(&cmd)), [(None, "はじめまして".to_owned())]);
        assert!(pc.new_wait.is_none());
    }

    #[test]
    fn a_new_chat_that_does_not_start_keeps_the_first_text() {
        let now = Instant::now();
        let start = || {
            let mut pc = new_ready(now, true);
            assert_eq!(sends(&pc.act_new(&req(Some("opus"), None, PermissionMode::AskEach), now)).len(), 1);
            pc
        };
        let text = [(None, "はじめまして".to_owned())];
        // サーバーの断り
        let fx = msg(&mut start(), Msg::CliNewed { kind: "ccli".into(), lid: None, word: "full".into() }, now);
        assert_eq!(kept(&fx), text);
        assert!(bands(&fx)[0].0.contains("書いた文は残っています"), "{fx:?}");
        // 始まった
        let fx = msg(&mut start(), Msg::CliNewed { kind: "ccli".into(), lid: Some(LID2.into()), word: "ok".into() }, now);
        assert!(kept(&fx).is_empty() && !bands(&fx)[0].0.contains("書いた文"), "{fx:?}");
        // 返事なし
        let fx = ticked(&mut start(), now + Duration::from_secs(100));
        assert_eq!(kept(&fx), text);
        assert!(bands(&fx).iter().any(|(t, _)| t.contains("答えが来ません") && t.contains("書いた文は残っています")), "{fx:?}");
        // 切断
        let mut pc = start();
        pc.on_event(Event::State(State::Down), now);
        let fx = ticked(&mut pc, now);
        assert_eq!(kept(&fx), text);
        assert!(bands(&fx).iter().any(|(t, _)| t.contains("始まったか分かりません") && t.contains("書いた文は残っています")), "{fx:?}");
        assert!(kept(&ticked(&mut pc, now)).is_empty(), "二重に残さない");
    }

    #[test]
    fn a_free_text_answer_comes_back_when_the_link_is_lost_before_said() {
        let now = Instant::now();
        for end in ["down", "hello", "minimized"] {
            let mut pc = ready(now);
            msg(&mut pc, Msg::ReplyOther { id: 9 }, now);
            msg(&mut pc, Msg::ReplyMeta { id: 9, conv: proto::ReplyConv::Lid(LID.into()), notes: vec![] }, now);
            msg(&mut pc, Msg::Reply(proto::Reply { id: 9, kind: proto::ReplyKind::Ask, at: 1_796_871_600_000, mark: 'b', title: "会話A".into(), summary: "".into(), question: "様式は？".into(), body: "".into(), options: vec!["A".into()] }), now);
            msg(&mut pc, Msg::Replies(vec![9]), now);
            assert_eq!(sends(&pc.act_ask(LID, "reply-9", &[AskAnswer { chosen: vec![], other: Some("両方".into()) }])).len(), 1);
            assert!(pc.awaiting_answer(), "{end}");
            match end {
                "down" => {
                    pc.on_event(Event::State(State::Down), now);
                }
                "hello" => {
                    msg(&mut pc, Msg::Caps(caps_all()), now);
                }
                _ => pc.reset_link(now),
            }
            let fx = ticked(&mut pc, now);
            assert_eq!(restores(&fx), ["両方"], "{end}");
            assert!(bands(&fx).iter().any(|(t, _)| t.contains("送れたか分からない")), "{end}: {fx:?}");
            assert!(restores(&ticked(&mut pc, now)).is_empty(), "{end}: 二重に戻さない");
        }
    }

    #[test]
    fn a_deny_note_comes_back_when_the_answer_does_not_arrive() {
        let now = Instant::now();
        let asked = || {
            let mut pc = ready(now);
            msg(&mut pc, Msg::CliPerm { lid: LID.into(), rid: Some("p12".into()), text: "Bash\techo hi".into() }, now);
            assert_eq!(sends(&pc.act_perm(LID, "p12", &PermAnswer::Deny("理由".into()))).len(), 1);
            pc
        };
        let did = |word: &str| Msg::CliDid { lid: LID.into(), what: proto::CliDid::Perm, word: word.into() };
        let mut pc = asked();
        assert_eq!(restores(&msg(&mut pc, did("gone"), now)), ["理由"]);
        assert!(pc.convs[LID].follow.is_empty(), "後からは送らない");
        assert!(restores(&msg(&mut asked(), did("ok"), now)).is_empty());
        let mut pc = asked();
        let cmd = format!("cli perm {LID} p12 n");
        assert_eq!(restores(&pc.send_failed(&cmd)), ["理由"]);
        let mut pc = asked();
        pc.on_event(Event::State(State::Down), now);
        assert_eq!(restores(&ticked(&mut pc, now)), ["理由"]);
    }
}
