//! サーバー1台ぶんの状態（入出力なし・試験できる）。受けた `Event` を畳んで持ち、画面の形（`Model` の一部）を作る。
//! 命令を送る・帯に出す・会話を選ぶ、は `Effect` で返す（スレッドへ流すのは `Bridge`）。

use super::conv;
use super::objs::{self, ObjAfter, ObjSlot, ObjXfer};
use super::words;
use crate::model::{self as m, AiKind, PcLink, PermissionMode, SessionState};
use pc_core::link::{Event, State};
use pc_core::proto::{self, Msg};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};
use pc_core::i18n::{t as tr, tf};

/// 画面の下のバーに出す字。
#[derive(Debug, Clone, PartialEq)]
pub struct Band {
    pub text: String,
    pub ok: bool,
}

/// 状態が外へ頼む事。`Debug` に送る行の中身（打った字・パスワード等も載る）は出さない。
#[derive(Clone, PartialEq)]
pub enum Effect {
    /// サーバーへ送る命令（能力の関所は通してある）。
    Send(String),
    /// 帯に出す。
    Band(Band),
    /// 真ん中に出す会話を替える（始めた会話）。
    Select(String),
    /// 打った文を送れなかった・預かった文を送れないまま時間が来た＝入力欄へ戻す（欄に書きかけがあれば、その前に足す）。
    Restore { session: String, text: String },
    /// 新しい会話・引き継ぎ（`from`＝元の会話）が始まらなかった＝打った最初の文を、次に開く新しい会話の画面に残す。
    KeepNew { from: Option<String>, text: String },
    /// 「今すぐ送信」が作業を止めて送る会話（サーバーの訳 `confirm`）＝画面で「作業を止めて送信しますか？」と確かめる（押されたら `Action::SrvQueueStop`）。
    StopAsk { session: String, id: String, text: String },
    /// 「新しいフォルダ」の結果（`cli mkdird`・失敗や時間切れも）。画面の「新しいフォルダ」ダイアログを閉じる・訳を出す・作ったフォルダを選ぶ。
    /// `ok` は ok・exists（もう有った）。`path` は ok の時だけ作った道。`text` は画面に出す一言。
    Mkdir { ok: bool, path: Option<String>, text: String },
    /// 取れた物を保存する・開く（`Bridge` が書く＝入出力はここでしない）。
    ObjFile { session: String, oid: String, kind: m::ObjKind, name: String, bytes: std::sync::Arc<Vec<u8>>, after: ObjAfter },
}

impl std::fmt::Debug for Effect {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            // 行の先頭の命令の名前だけ
            Effect::Send(line) => write!(f, "Send({} …)", line.split(' ').next().unwrap_or_default()),
            Effect::Band(b) => f.debug_tuple("Band").field(b).finish(),
            Effect::Select(s) => f.debug_tuple("Select").field(s).finish(),
            Effect::Restore { session, text } => f.debug_struct("Restore").field("session", session).field("chars", &text.chars().count()).finish(),
            Effect::KeepNew { from, text } => f.debug_struct("KeepNew").field("from", from).field("chars", &text.chars().count()).finish(),
            Effect::StopAsk { session, id, text } => f.debug_struct("StopAsk").field("session", session).field("id", id).field("chars", &text.chars().count()).finish(),
            Effect::Mkdir { ok, path, text } => f.debug_struct("Mkdir").field("ok", ok).field("path", path).field("text", text).finish(),
            Effect::ObjFile { session, oid, name, bytes, .. } => f.debug_struct("ObjFile").field("session", session).field("oid", oid).field("name", name).field("len", &bytes.len()).finish(),
        }
    }
}

pub fn band(text: impl Into<String>, ok: bool) -> Effect {
    Effect::Band(Band { text: text.into(), ok })
}

/// 失敗の帯に「書いた文は残っています」を足す。失敗の帯があって、打った文があれば true。
pub(super) fn mark_kept(fx: &mut [Effect], typed: &str) -> bool {
    if typed.trim().is_empty() {
        return false;
    }
    let mut failed = false;
    for e in fx {
        if let Effect::Band(b) = e {
            if !b.ok {
                b.text.push_str(tr("pc.text_kept"));
                failed = true;
            }
        }
    }
    failed
}

/// 新しい会話の頼みの結果 `fx` に失敗の帯があれば、打った最初の文を残す頼み（`Effect::KeepNew`）を足す。
pub(super) fn keep_new(mut fx: Vec<Effect>, from: Option<&str>, typed: &str) -> Vec<Effect> {
    if mark_kept(&mut fx, typed) {
        fx.push(Effect::KeepNew { from: from.map(str::to_owned), text: typed.to_owned() });
    }
    fx
}

/// つながりの様子（スレッドの `State` ＋ 起動直後）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Conn {
    /// つなぎ始め（まだ一度も Up になっていない）。
    Starting(Instant),
    Up,
    Down,
    BadPin,
    BadKey,
    BadTime,
}

/// 打った文の答え待ちの種類。
#[derive(Debug, Clone, PartialEq)]
pub enum SayKind {
    /// 画面から打った。
    User { empty: bool },
    /// 返事のボタンの言葉（押したカードの id）。
    Reply(String),
    /// 後で送るに積んだ字（止まったので送った）。
    Later(String),
    /// 断った・直してもらう時の一言。
    Follow(String),
    /// 並んだ文の「今すぐ送る」（止まるのを待たずに送った・断られたら元の番へ戻す・`paused`＝押すまで保留だった文）。
    Now { text: String, index: usize, paused: bool },
    /// 印 b が外れている間に預かった文を、印 b が付いたので送った（断られたら預かりへ戻す・`since`＝預かり始めた時）。
    Held { text: String, since: Instant },
}

/// 印 b の CLI の会話で、印 b が外れている間に打った文の預かり（会話ごとに 1 つ・印 b が付いたらすぐ `csay` で送る）。
#[derive(Debug, Clone)]
pub struct Held {
    pub text: String,
    /// 流れに薄く出す仮の表示の番。
    pub id: u64,
    /// 預かり始めた時（`HELD_MAX` たっても送れなければ欄へ戻す）。
    pub since: Instant,
    pub at_ms: i64,
    /// 断られた直後に、すぐ送り直す輪にならないよう待つ時刻まで。
    pub not_before: Option<Instant>,
}

/// 答えを待っている打ち（会話ごとに 1 つ）。
#[derive(Debug, Clone)]
pub struct SayWait {
    pub kind: SayKind,
    pub at: Instant,
    /// 送った時までに受けた `cs`（考え中の知らせ）の数。答えが来るまでに `cs` が来ていたら、答えの方が遅れて着いたと見る。
    pub cs_at: u32,
    /// 画面に仮の表示（送信中）を出した発言の番（`Conv::pending`）。
    pub pend: Option<u64>,
    /// CLI の会話（印 `o`）へ送った打ち（サーバー）。答えは数秒〜30 秒後＝待つ長さも訳の語も別（`SAY_WAIT_CLI`・`words::csaid_cli`）。
    pub cli: bool,
}

/// 送った自分の発言の仮の表示の様子。
#[derive(Debug, Clone, PartialEq)]
pub enum PendState {
    /// 送った（サーバーの答えを待っている）。
    Sending,
    /// サーバーが受けた（本物の塊が届くまで仮の表示を残す）。
    Sent(Instant),
    /// 断られた・届かなかった（訳・断られた時）。
    Failed(String, Instant),
}

/// 送った自分の発言の仮の表示（サーバーから本物の発言の塊が届いたら置き換える）。
#[derive(Debug, Clone)]
pub struct Pending {
    pub id: u64,
    /// 送った字（`clean_text` を通した物）。
    pub text: String,
    pub at_ms: i64,
    /// 送った時の最後の塊の通し番号（これより後の同じ字の発言が本物）。
    pub last_seq: u64,
    pub state: PendState,
    /// CLI の会話へ送った（届くまで数秒〜30 秒かかる＝「送信中」にそう添える）。
    pub slow: bool,
}

/// 仮の表示を「サーバーが受けたのに本物が届かない」まま残す長さ。
const PEND_SENT_KEEP: Duration = Duration::from_secs(60);
/// 断られた仮の表示を残す長さ。
const PEND_FAILED_KEEP: Duration = Duration::from_secs(600);

/// 照らし合わせる字（空白をまとめた物）。
fn norm(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// 答えを待っている許可の問いの答え（会話ごと・送った順に並べる＝サーバーの `cli did … perm` は送った順に返る）。
#[derive(Debug, Clone)]
pub struct PermWait {
    /// 答えた問いの番（失敗した時にそのカードを答え未了へ戻す）。
    pub rid: String,
    /// 問いの字（道具・中身。戻す時に使う）。
    pub text: String,
    /// 断る時に足した一言（失敗したら取り消す）。
    pub note: Option<String>,
    pub allowed: bool,
    pub plan: bool,
    /// 「この会話の間は許可」を押した（サーバーの段3 が入るまで今回だけと同じ）。
    pub session: bool,
    /// 「この会話の間は許可」をサーバーへそのまま送った（その問いの `cli permk` に allow_session があった）。
    pub session_sent: bool,
    /// 画面で打った一言（断る訳・直し方）。答えが届かなかった時に入力欄へ戻す。
    pub typed: Option<String>,
}

/// 始めた新しい会話の答え待ち。
#[derive(Debug, Clone)]
pub struct NewWait {
    /// 始めた会話に付ける呼び名（引き継ぎで元の会話の呼び名を渡す時だけ）。
    pub alias: Option<String>,
    pub kind: String,
    pub text: String,
    pub at: Instant,
    /// 始まらなかった時に残す、画面で打った最初の文（引き継ぎは足した一言だけ）。
    pub typed: String,
    /// 引き継ぎの元の会話（新しい会話は None）。
    pub from: Option<String>,
}

/// サーバーの答えを待つ間・仮に一覧へ出す会話（始めた直後で、サーバーの一覧にまだ無い）。
#[derive(Debug, Clone)]
pub struct Prov {
    pub lid: String,
    pub title: String,
    pub kind: String,
    pub at_ms: i64,
    /// 始めた時（一覧に出ないまま `PROV_KEEP` 過ぎたら消す）。
    pub at: Instant,
}

/// 自分で答え済みのカード（答えた後も会話の中に残す）。
#[derive(Debug, Clone)]
pub struct DoneCard {
    /// このカードを出した時の最後の塊の通し番号（その後ろに置く）。
    pub anchor: u64,
    pub block: m::Block,
}

/// 会話 1 本の、サーバーから来た中身。
#[derive(Default)]
pub struct Conv {
    pub blocks: Vec<proto::Block>,
    /// 作業中に送った発言の通し（サーバーの `cbq`・`cb` の通しも `cbo` の通しも同じ数え方）。始め直しで捨てる。
    pub mid: std::collections::HashSet<i64>,
    pub state: Option<proto::ConvState>,
    pub idle_since: Option<Instant>,
    /// 受けた `cs` の数。
    pub cs_count: u32,
    /// 自分で「送った」と決めた時から、サーバーの cs が来るまでの見込み。
    pub optimistic_busy: Option<Instant>,
    /// 許可の問い（番・字）。
    pub perm: Option<(String, String)>,
    /// 許可の問いで選べる選び肢（番・`cli permk` の種類）。番が今の問いと合う時だけ使う。
    pub perm_kinds: Option<(String, Vec<String>)>,
    pub draft: String,
    /// 入力欄の上の候補（サーバー `cli sug`・caps `sug`）。（元の塊の通し・候補 1〜4 件）。**この会話の物**＝会話のカード（lid）ごとに持つ。
    pub sug: Option<(i64, Vec<String>)>,
    /// 今の候補の元が AI の候補（`cli sug … ai …`）か。台本の選び肢（`pick`）は偽。`sug` が無い時は偽。
    pub sug_ai: bool,
    /// 候補が出ない訳の語（サーバーの `cli sgw`・caps `sugw`）。None＝訳が無い（出せる・まだ聞いている・候補がある）。画面の文は `proto::sug_why_full` が語から作る。
    pub sug_why: Option<(i64, String)>,
    /// 消した訳の通し（送った・新しい自分の発言の塊）。この通し以下の `cli sgw` は取らない（送った後に遅れて届いた古い訳が戻らない・候補の `sug_floor` と同じ）。サーバーの「-」・始め直し・見始め・つなぎ直しで下ろす。
    pub sug_why_floor: Option<i64>,
    /// 消した候補の通し（送った・新しい自分の発言の塊）。この通し以下の `cli sug` は取らない（遅れて来た古い行で出し直さない・スマホの `Sug.Store` の床と同じ）。
    /// サーバーの「消す」・番の始め直し（通しは 1 から振り直される）・見始め・つなぎ直しで下ろす（None）。
    pub sug_floor: Option<i64>,
    pub done_cards: Vec<DoneCard>,
    /// 答え済みにしたカードの id（`reply-…`・`choice-…`）。
    pub answered: HashSet<String>,
    /// 後で送る（止まったら順に送る）。
    pub queued: Vec<String>,
    /// `queued` の同じ番の「保留」の印（前の起動から戻した文・足りない分は保留でない）。保留の文は、人が「今すぐ送る」を押すまで自動では送らない。
    /// 並びは `queue_insert`・`queue_take` で直す（印がずれない）。
    pub queued_paused: Vec<bool>,
    /// 断った・直してもらう時の一言（止まったら送る・後で送るより先）。
    pub follow: Vec<String>,
    /// 印 b が外れている間に打った文の預かり（サーバーへは送っていない）。
    pub held: Option<Held>,
    /// 答えを送ってまだ訳が来ていない許可の答え（送った順）。
    pub perm_waits: Vec<PermWait>,
    /// 見ていない会話の「後で送る」を、一覧の「静か」を信じて試した最後の時（間をあけて試す）。
    pub probe_at: Option<Instant>,
    /// 後で送る・断りの一言が考え中以外の理由で断られた時刻（`PROBE_EVERY` の間は自動で送り直さない）。
    pub later_hold: Option<Instant>,
    /// 右のサイドバー（サーバー・caps `side`）: コンテキストの使用量。
    pub ctx: Option<proto::SideCtx>,
    /// 同: タスクの今の全部。
    pub todos: Vec<proto::TodoItem>,
    /// 同: ターミナルの出力（番の順・重複なし・`TERM_KEEP` まで）。
    pub terms: Vec<proto::TermLine>,
    /// 送った自分の発言の仮の表示（古い順）。
    pub pending: Vec<Pending>,
    /// 「/」の一覧（印・中身）。サーバーが言った物だけ。
    pub slash: Option<(String, Vec<proto::SlashItem>)>,
    /// 「/」の一覧を頼んだ（つなぎ直したら頼み直す）。
    pub slash_asked: bool,
    /// 「/」の一覧を最後に頼んだ時と、頼んだ回数（CLI の会話はサーバーが一覧をまだ知らない間は空で返る＝空の間は間をあけて頼み直す）。
    pub slash_at: Option<Instant>,
    pub slash_tries: u32,
    /// 会話の流れの中の物の塊（`co`・通し番号の順・同じ oid は 1 つ）と、中身の様子（鍵は oid）。サーバー。
    pub objs: Vec<proto::ObjRef>,
    pub obj_st: HashMap<String, ObjSlot>,
    /// 「もっと前を読む」で読んだ前の方の塊（caps `cmore`・古い順・通しは `older_seq` の印つき）と、頼みの様子。始め直しで捨てる。
    pub older: Vec<proto::Block>,
    pub more: MoreSt,
    pub dirty: bool,
}

/// 「もっと前を読む」の頼みの様子（会話ごと）。
#[derive(Default)]
pub struct MoreSt {
    /// 頼んだ通し（サーバーの通し）と時刻。返事（`cme`）を待っている間だけ。
    pub asked: Option<(i64, Instant)>,
    /// 会話の始めまで持っている。
    pub top: bool,
    /// 最後の失敗の語（more・top 以外の `cme` の語・send・timeout・full）。
    pub err: Option<String>,
    /// `cme` が来るまで溜める前の方の塊。
    pub incoming: Vec<proto::OlderBlock>,
}

/// 前の方を読んで持つ塊の数の上限（越える分は足す物の古い方を捨てる＝「持ちきれません」）。
pub const KEEP_OLDER: usize = 1000;
/// 前の方の返事を待つ長さ（過ぎたら頼み直せる）。
const MORE_WAIT: Duration = Duration::from_secs(20);

/// サーバーの通し（前の方は 0 以下もある）→ 画面の通し番号（`SEQ_OLDER` の印つき・合成の塊と同じく「読んだ」には数えない）。
pub fn older_seq(s: i64) -> u64 {
    m::SEQ_OLDER | (m::OLDER_ZERO as i64 + s).max(0) as u64
}

/// `older_seq` の逆。
fn older_raw(seq: u64) -> i64 {
    (seq & !m::SEQ_OLDER) as i64 - m::OLDER_ZERO as i64
}

/// 「もっと前を読む」の失敗の訳（語 → ふつうの言葉）。
pub fn more_why(word: &str) -> String {
    match word {
        "bad" => tr("pc.more_bad").to_owned(),
        "no" => tr("pc.more_no").to_owned(),
        "gone" => tr("pc.more_gone").to_owned(),
        "send" => tr("pc.more_send").to_owned(),
        "timeout" => tr("pc.more_timeout").to_owned(),
        "full" => tf("pc.more_full", &[("KEEP_OLDER", &(KEEP_OLDER).to_string())]),
        _ => tr("pc.more_other").to_owned(),
    }
}

impl Conv {
    /// 今出している一番古い塊のサーバーの通し（前の方を読んでいればその頭）。
    pub(super) fn oldest_seq(&self) -> Option<i64> {
        self.older.first().map(|b| older_raw(b.seq)).or_else(|| self.blocks.first().map(|b| b.seq as i64))
    }

    /// 返事を待ち過ぎた頼みを捨てる（訳 timeout）。捨てたか。
    pub(super) fn more_expire(&mut self, now: Instant) -> bool {
        if self.more.asked.is_some_and(|(_, at)| now.duration_since(at) >= MORE_WAIT) {
            self.more.asked = None;
            self.more.incoming.clear();
            self.more.err = Some("timeout".into());
            return true;
        }
        false
    }

    /// `cme`: 溜めた前の方の塊のうち、今の一番古い塊より古い物を通しの順に頭へ足す（重なりは捨てる・上限を越える分は古い方を捨てる）。
    fn more_end(&mut self, seq: i64, word: &str) -> bool {
        if self.more.asked.map(|(s, _)| s) != Some(seq) {
            return false;
        }
        self.more.asked = None;
        let first = self.oldest_seq().unwrap_or(i64::MAX);
        let mut add: Vec<proto::OlderBlock> = std::mem::take(&mut self.more.incoming).into_iter().filter(|b| b.seq < first && b.seq > -(m::OLDER_ZERO as i64)).collect();
        add.sort_by_key(|b| b.seq);
        add.dedup_by_key(|b| b.seq);
        if word == "top" {
            self.more.top = true;
        }
        self.more.err = if matches!(word, "more" | "top") { None } else { Some(word.to_owned()) };
        let room = KEEP_OLDER.saturating_sub(self.older.len());
        if add.len() > room {
            add.drain(..add.len() - room);
            self.more.top = false;
            self.more.err = Some("full".into());
        }
        let mut v: Vec<proto::Block> = add.into_iter().map(|b| proto::Block { epoch: b.epoch, seq: older_seq(b.seq), kind: b.kind, ms: b.ms, text: b.text }).collect();
        v.append(&mut self.older);
        self.older = v;
        true
    }
}

/// サーバーが「/」の一覧を返す会話の種類。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlashKind {
    /// Claude のアプリの会話（caps `slash`・見始めに 1 回頼む）。
    ClaudeApp,
    /// CLI の会話（caps `slash2`・一覧が来るまで間をあけて頼む）。
    Cli,
    /// 印 `b` の CLI の会話（caps `clisay2` と `slash`・サーバー・見ている間は一覧が来るまで間をあけて頼む）。この接続で一度でも印 `b` が付いた会話は、今は外れていても（作業中）同じ。一覧はスキルだけ（組み込みは来ない）。
    CliSay,
    /// 送れる Codex のアプリの会話（caps `slash3`・サーバー・一覧が来るまで間をあけて頼む）。一覧はスキルだけ（組み込みは来ない）。
    CodexApp,
    /// 一覧の無い会話（Antigravity のアプリ・`slash3` を言わないサーバーの Codex のアプリ・読むだけ）。
    None,
}

/// CLI の会話の「/」の一覧を、空で返った時に頼み直す間（最初の数回は 10 秒・その後は 60 秒）。
fn slash_retry(tries: u32) -> Duration {
    Duration::from_secs(if tries < 6 { 10 } else { 60 })
}

impl Conv {
    /// サーバーが「/」の一覧（空でない）を返している。
    pub fn slash_listed(&self) -> bool {
        self.slash.as_ref().is_some_and(|(_, v)| !v.is_empty())
    }

    /// 仮の表示のうち、サーバーから本物の発言の塊が届いた物を外す。
    fn resolve_pending(&mut self) {
        let blocks = &self.blocks;
        self.pending.retain(|p| {
            if matches!(p.state, PendState::Failed(..)) {
                return true;
            }
            let want = norm(&p.text);
            let head: String = want.chars().take(40).collect();
            !blocks.iter().any(|b| {
                b.kind == proto::BlockKind::User && b.seq > p.last_seq && {
                    let t = norm(&b.text);
                    t == want || (want.chars().count() > 40 && t.starts_with(&head))
                }
            })
        });
    }

    /// その問い（番）の `cli permk` に種類 `kind`（allow_session・note 等）が出ているか（来ていない・番が違えば偽＝今まで通り）。
    pub fn perm_offers(&self, rid: &str, kind: &str) -> bool {
        self.perm_kinds.as_ref().is_some_and(|(r, k)| r == rid && k.iter().any(|x| x == kind))
    }

    /// 許可の答えが届かなかった: 答え済みのカードを外し、足した一言を取り消す。`restore`＝問いを答え未了へ戻す（押し直せる）。
    /// 返り値＝入力欄へ戻す一言（後から送るはずだった分がもう送り出されていれば戻さない）。
    #[must_use]
    fn undo_perm(&mut self, w: &PermWait, restore: bool) -> Option<String> {
        self.done_cards.retain(|d| !is_perm_card(&d.block, &w.rid));
        let mut back = w.typed.clone();
        if let Some(n) = &w.note {
            match self.follow.iter().position(|f| f == n) {
                Some(i) => {
                    self.follow.remove(i);
                }
                None => back = None,
            }
        }
        if restore && self.perm.is_none() {
            self.perm = Some((w.rid.clone(), w.text.clone()));
        }
        self.dirty = true;
        back
    }

    /// 後で送る・断りの一言を送ろうとして断られた: 字を先頭へ戻す（送れたと確かめられるまで消さない）。
    /// `busy`＝AI が作業中と分かった（考え中・答えている最中）＝次に止まったと分かるまで待つ。そうでない断り（しまった会話・読むだけ等）は、
    /// すぐ送り直す輪にならないよう `PROBE_EVERY` あけて試す（`later_hold`）。
    fn requeue(&mut self, kind: &SayKind, busy: bool, now: Instant) {
        match kind {
            SayKind::Later(t) => self.queue_insert(0, t.clone(), false),
            SayKind::Follow(t) => self.follow.insert(0, t.clone()),
            _ => return,
        }
        if busy {
            self.state = Some(proto::ConvState::Busy);
            self.idle_since = None;
            self.optimistic_busy = None;
        } else {
            self.later_hold = Some(now);
        }
        self.dirty = true;
    }

    /// `queued` の `i` 番が保留か。
    pub fn queue_paused(&self, i: usize) -> bool {
        self.queued_paused.get(i) == Some(&true)
    }

    /// 並びの `i` 番（行き過ぎは最後）へ足す。
    pub fn queue_insert(&mut self, i: usize, text: String, paused: bool) {
        self.queued_paused.resize(self.queued.len(), false);
        let i = i.min(self.queued.len());
        self.queued.insert(i, text);
        self.queued_paused.insert(i, paused);
    }

    /// 並びの `i` 番を抜く（字と保留の印）。
    pub fn queue_take(&mut self, i: usize) -> (String, bool) {
        self.queued_paused.resize(self.queued.len(), false);
        (self.queued.remove(i), self.queued_paused.remove(i))
    }

    /// 自動で送れる文が先頭にあるか（先頭が保留の間は、後ろの文も追い越さずに待つ）。
    fn queue_ready(&self) -> bool {
        !self.queued.is_empty() && !self.queue_paused(0)
    }

    /// 「今すぐ送る」を断られた（か渡せなかった）: 字を元の番へ戻す。`busy`＝AI が作業中と分かった（次に止まったと分かるまで待つ）。
    /// 作業中で断られた物はもう保留でない（前に保留の文があればその前へ戻し、作業が終わったら送る）。
    /// それ以外の訳で断られた保留の文（`paused`）は、保留へ戻す（勝手に送り直さない）。
    fn requeue_at(&mut self, index: usize, text: String, busy: bool, paused: bool) {
        if paused && !busy {
            self.queue_insert(index, text, true);
        } else {
            let first_paused = (0..self.queued.len()).find(|i| self.queue_paused(*i)).unwrap_or(self.queued.len());
            self.queue_insert(index.min(first_paused), text, false);
        }
        if busy {
            self.state = Some(proto::ConvState::Busy);
            self.idle_since = None;
            self.optimistic_busy = None;
        }
        self.dirty = true;
    }

    /// 入力欄の上の候補を消す（新しい自分の発言の塊・送った時）。消した候補の通し以下の行はもう取らない（床）。変わった時だけ描き直す印を付ける。
    pub fn clear_sug(&mut self) {
        self.sug_ai = false;
        if let Some((seq, _)) = self.sug_why.take() {
            self.sug_why_floor = Some(self.sug_why_floor.map_or(seq, |f| f.max(seq))); // 送った＝番が替わる＝前の返事の訳も消し、その通し以下の遅れた行は取らない
            self.dirty = true;
        }
        if let Some((seq, _)) = self.sug.take() {
            self.sug_floor = Some(self.sug_floor.map_or(seq, |f| f.max(seq)));
            self.dirty = true;
        }
    }

    /// 入力欄の上の候補と床を忘れる（サーバーの「消す」・番の始め直し・見る会話の切り替え・つなぎ直し＝通しが振り直される・サーバーが言い直す）。
    pub fn reset_sug(&mut self) {
        self.sug_ai = false;
        if self.sug.take().is_some() {
            self.dirty = true;
        }
        self.sug_floor = None;
    }

    /// `reset_sug` に加えて、候補が出ない訳（`cli sgw`）も忘れる（番の始め直し・見る会話の切り替え・つなぎ直し）。サーバーの「候補を消す」行（`cli sug … - -`）では訳は消さない（別の持ち物）。
    pub fn reset_sug_and_why(&mut self) {
        self.reset_sug();
        self.sug_why_floor = None;
        if self.sug_why.take().is_some() {
            self.dirty = true;
        }
    }

    /// サイドバーの物を空にする（見る会話を言い直した時・つなぎ直した時＝サーバーが今の分を送り直す）。
    pub fn clear_side(&mut self) {
        self.ctx = None;
        self.todos.clear();
        self.terms.clear();
    }

    /// ターミナルの出力を 1 件入れる（同じ番は置き換え・番の順・古い方から捨てる）。
    fn put_term(&mut self, line: proto::TermLine) {
        match self.terms.binary_search_by_key(&line.n, |t| t.n) {
            Ok(i) => self.terms[i] = line,
            Err(i) => self.terms.insert(i, line),
        }
        if self.terms.len() > proto::TERM_KEEP {
            let over = self.terms.len() - proto::TERM_KEEP;
            self.terms.drain(..over);
        }
    }
}

fn is_perm_card(b: &m::Block, rid: &str) -> bool {
    match &b.kind {
        m::BlockKind::Permission(c) => c.id == rid,
        m::BlockKind::Plan(c) => c.id == rid,
        _ => false,
    }
}

/// 返事のカードの控え。
pub struct Rep {
    pub r: proto::Reply,
    pub conv: Option<proto::ReplyConv>,
    /// サーバーの `rother`: ボタンの外の自分の言葉も答えに受けるカード（質問のカードに「その他」の欄を出す）。
    pub other: bool,
}

/// サーバー 1 台の状態。
pub struct PcState {
    pub id: String,
    pub name: String,
    pub host_label: Option<String>,
    pub conn: Conn,
    pub ever_up: bool,
    pub bad: Option<State>,
    pub caps: Option<proto::Caps>,
    /// PC の画面の並び（`mons`・2 枚以上の時だけ・接続ごと）。
    pub mons: Vec<proto::Monitor>,
    pub login_expired: bool,
    pub sessions: Vec<proto::Session>,
    /// この PC から会話の一覧を 1 度でも受け取ったか（起動してから・つなぎ直しても戻さない）。一覧が空の PC でも、受け取った後は真。
    /// 画面のピン留めの 90 日の捨てが「一覧に無い」と言えるかの判定に使う（`Model::listed_pcs`）。
    pub listed: bool,
    /// 会話ごとの素性（`sm`・caps `smeta`）。一覧にある会話の分だけ持つ（一覧から消えた会話の分は捨てる）。
    pub metas: HashMap<String, proto::SessionMeta>,
    /// サーバーが言った「番 → 会話」の表（始めの行 `conv … start` を受けた会話）。cb・cs は番だけを持つので、これで会話へ振り分ける。
    pub epochs: proto::Epochs,
    pub convs: HashMap<String, Conv>,
    pub lru: Vec<String>,
    pub dirs: Option<proto::CliDirs>,
    pub opts: HashMap<String, proto::CliOpts>,
    pub opts_asked: HashSet<String>,
    pub usage: Vec<(String, proto::Usage)>,
    pub usage_asked: Option<Instant>,
    pub replies: HashMap<u64, Rep>,
    pub live_ids: Option<Vec<u64>>,
    pub choice: Option<proto::Choice>,
    /// 画面が追ってほしい会話（最近フォーカスを当てた順）。サーバーが `mwatch` を言えば先頭から `MWATCH_MAX` 個まで全部追う・言わなければ先頭の 1 つだけ。
    pub wants: Vec<String>,
    /// 画面の枠に開いている会話（この PC の分・全部）。古いサーバーは追うのが 1 つだけなので、ほかの枠の会話の控えは追い出さない（`keeps`）。
    pub shown: Vec<String>,
    /// サーバーへ言った追う会話（None＝まだ言っていない）。
    pub watch_sent: Option<Vec<String>>,
    /// サーバーへ言った「入力欄が見えている」（`sugv`・caps `sug`・None＝まだ言っていない・つなぎ直すたびに空へ戻す）。
    pub sug_v: Option<u8>,
    /// ウィンドウを隠している（`Bridge::set_hidden`・接続を作り直しても残る）。
    pub(super) window_hidden: bool,
    /// 網内の道へ乗り換えた（次の `hello` は答え待ちを捨てない: 乗り換えは答え待ちの無い時だけ・その後に言った物は新しい道で届く）。
    moved: bool,
    pub say_wait: HashMap<String, SayWait>,
    pub new_wait: Option<NewWait>,
    /// 答えが来ないまま待ちをやめた文（会話, 文）と新しい会話。次の `tick` で入力欄・新しい会話の画面へ戻す。
    unsent: Vec<(String, String)>,
    lost_new: Option<NewWait>,
    /// 返事のカードの「その他」に打って送った文（カードの番 → 会話, 文）。`said` が断りなら入力欄へ戻す。
    pub(super) said_typed: HashMap<u64, (String, String)>,
    /// 「新しいフォルダ」（`cli mkdir`）を頼んだ時刻（答え `cli mkdird` を待つ間だけ Some・一度に 1 つ・つながりが切れても残し、時間切れで画面へ知らせる）。
    pub mkdir_wait: Option<Instant>,
    /// 「PC で開く」（front）の答え待ち（会話ごと・頼んだ時）。
    pub front_wait: HashMap<String, Instant>,
    /// 「ターミナルで開く」（topen）の答え待ち（会話ごと・頼んだ時）。
    pub topen_wait: HashMap<String, Instant>,
    /// 仮の表示（送信中）の番の数え。
    pub pend_seq: u64,
    pub prov: Vec<Prov>,
    /// サーバーが右のサイドバーの行を送ってくる（caps に `side` があり、`side 1` を言えた＝つなぎ直すまで変えない）。
    pub side: bool,
    /// サーバーの預かり（caps に `srvq` があり、`srvq 1` を言えた＝つなぎ直すまで変えない）。真の間は作業中の文も PC 版で預からずにすぐ送る
    /// （サーバーが預かって区切りで送る＝PC 版を閉じても送られる）。
    pub srvq: bool,
    /// サーバーの預かりの今（会話 → 並びの順・どの端末が預けた物も）と、`qn` を待つ `q` の行。
    pub srvq_items: HashMap<String, Vec<proto::SrvItem>>,
    pub srvq_in: HashMap<String, Vec<proto::SrvItem>>,
    /// 頼んだ `qdel`・`qnow`・`qstop`（番号 → (頼みの種類, 編集で入力欄へ戻す・今すぐ送信の確かめに使う (会話, 文))）。
    pub srvq_asked: HashMap<String, (words::SrvAsk, Option<(String, String)>)>,
    /// 設定の「表示する CLI の会話」の日数（0＝動いている会話だけ・`UiState::cli_all_days`）。サーバーが `cliallsel` を言う接続にだけ、つなぐたびに言う。
    pub cli_all_days: u32,
    /// この接続でサーバーへ言った日数（None＝まだ言っていない・つなぎ直すたびに空へ戻す＝サーバーは接続が切れたら忘れる）。
    pub cli_all_sent: Option<u32>,
    /// 前の起動から戻した「後で送る」の会話（最初の一覧を受けた時に、一覧に無い会話の分を捨てるための控え）。
    pub restored: Option<HashSet<String>>,
    /// この接続で一度でも印 `b`（今送れる）が付いた CLI の会話。印 b が外れても入力欄を出し続ける（つなぎ直したら捨てる）。
    pub cli_b_seen: HashSet<String>,
    /// 物の中身を頼む待ちの列（会話・oid・先に頼んだ物が先頭）と、今運んでいる 1 本（サーバーは 1 接続に同時 1 本）。
    pub obj_queue: Vec<(String, String)>,
    pub obj_inflight: Option<ObjXfer>,
    /// 取れたら保存する・開く（「保存」「保存して開く」を押した物）。
    pub obj_after: HashMap<(String, String), ObjAfter>,
    /// `busy` で頼み直した回数。
    pub obj_tries: HashMap<(String, String), u8>,
    /// 頼み直しを待つ時刻まで（None＝待たない）。
    pub obj_hold: Option<Instant>,
    /// 取れた順の数え（記憶の上限で古い順に捨てる）。
    pub obj_order: u64,
    /// 会話ごとの物の中身の記憶の上限（バイト）と、全部の会話を合わせた上限。
    pub obj_cache_max: usize,
    pub obj_total_max: usize,
    /// つなぎが切れて消えた「保存」「保存して開く」の頼みの数（次の `on_event` の終わりに帯で言う）。
    pub obj_lost: usize,
    /// 新しい会話の画面の「/」の一覧（サーバー・caps `clinew3`）。鍵は種類（ccli・xcli・gcli）。
    pub new_slash: HashMap<String, NewSlash>,
    /// サーバーの種類ごとの「できる事の表」（`cap` の行・caps `clicap`）。この PC・この接続の分だけ（つながりが切れた・つなぎ直したら捨てる）。
    pub ai_caps: m::AiCaps,
    /// 会話のカードごとの「できる事」（`can <local_id> …` の行・caps `clicap`）。この PC・この接続の分だけ（つながりが切れた・つなぎ直したら捨てる・一覧から消えたカードは捨てる）。
    /// カードの数は一覧の上限（`sessions` の 64 件）まで。**来ていないカード・言わないサーバーは今まで通り印と担当で決める**＝`can_allows`・`cli_kind` が見る。
    pub can: HashMap<String, proto::CliCan>,
    /// 手で分けるプロジェクト（サーバー・caps `proj`・`bridge/proj.rs`）。プロジェクトと会話の割り当て・版・訳待ちの命令。
    pub proj: super::proj::ProjSt,
    /// 会話の途中のモデル・エフォートの切り替え（サーバー・caps `model`＋`cmany`・`bridge/cm.rs`）。会話ごとの替え方と今の値・この接続の分だけ。
    pub cm: super::cm::CmSt,
    /// 「自動で再起動」を頼んだ会話と、入れる（true）／外す（false）。訳（`kad`）の字を決める。
    pub ka_asked: HashMap<String, bool>,
    /// サーバーが言っている会話の呼び名（`al`）と、呼び名を頼んだ会話（true＝消す頼み・訳の字を決める）。
    pub aliases: HashMap<String, String>,
    /// サーバーが言っている会話ごとのオンライン・オフライン（`pres`）と、自動で再起動の様子（`ka`・None＝出さない会話）。
    pub pres: HashMap<String, super::presence::PresInfo>,
    pub ka: HashMap<String, Option<bool>>,
    pub alias_asked: HashMap<String, bool>,
    /// 会話のアーカイブ（サーバー・caps `arch`・`bridge/arch.rs`）。アーカイブした会話・版。命令の訳待ちは `proj.asks` と同じ置き場。
    pub arch: super::arch::ArchSt,
    /// 一覧・状態が変わった（Pc の行・会話の一覧を作り直す）。
    pub dirty: bool,
}

/// 新しい会話の画面の「/」の一覧 1 つ（頼んだ作業フォルダ・印・中身・頼んだ時と回数）。答えに作業フォルダは来ない＝替えたら捨てて頼み直す。
#[derive(Debug, Clone, Default)]
pub struct NewSlash {
    pub folder: String,
    pub sig: Option<String>,
    pub items: Option<Vec<proto::SlashItem>>,
    pub at: Option<Instant>,
    pub tries: u32,
}

/// 追う会話を覚えておく数（これを越えたら古い順に捨てる）。
const KEEP_CONVS: usize = 6;
/// 1 本の会話に持つ塊の上限。
const KEEP_BLOCKS: usize = 4000;
/// 打ちの答えを待つ上限。
const SAY_WAIT: Duration = Duration::from_secs(30);
/// CLI の会話へ送った打ちの答えを待つ長さ。サーバーは 30 秒で諦めて `csaid … slow` を返す＝それより少し長く待つ（先に諦めて訳を取りこぼさない）。
const SAY_WAIT_CLI: Duration = Duration::from_secs(45);
/// 印 b が外れている間に預かった文を、印 b が付かないまま待つ上限（過ぎたら欄へ戻す）。
const HELD_MAX: Duration = Duration::from_secs(600);
/// 預かった文が断られた後、送り直すまで待つ間。
const HELD_RETRY: Duration = Duration::from_secs(3);
/// 打った文の答え（csaid・said）の語のうち、送った・順番待ちに積んだ・届いたか分からない物。これ以外の失敗は「送っていない」＝打った文を入力欄へ戻す。
const SENT_OR_UNSURE: [&str; 7] = ["wait", "maybe", "nosent", "error", "slow", "copy", "half"];
/// サーバーの csaid の語のうち、サーバーが文を受け取った物（送った・順番待ちに積んだ・預かった・写しの会話に入った）。
/// 並んだ文・一言・預かりは、この語なら送れた扱い＝並び・預かりへ戻さない。
const TAKEN: [&str; 6] = ["ok", "later", "queued", "wait", "maybe", "copy"];
/// 打った後の訳の語（届いたかもしれない・PC の欄に残ったかもしれない）。並んだ文・一言・預かりは並び・預かりへ戻さず
/// （勝手に送り直すと二重になる）、入力欄へ戻して人が確かめる。ここにも `TAKEN` にも無い語は「送っていない」。
const AFTER_TYPING: [&str; 7] = ["nosent", "error", "slow", "diff", "dirty", "half", "unconfirmed"];
/// 止まってから「後で送る」を送るまで落ち着くのを待つ（スマホの LATER_SETTLE_MS）。
const LATER_SETTLE: Duration = Duration::from_secs(2);
/// 自分で送った後、サーバーが cs を言わない時に止まったと見なすまで。
const OPTIMISTIC_BUSY: Duration = Duration::from_secs(8);
/// 見ていない会話の「後で送る」を、一覧の「静か」を信じて試す間隔（本当はまだ考え中ならサーバーが断る）。
const PROBE_EVERY: Duration = Duration::from_secs(30);
/// 始めた会話が一覧に出ないまま仮の行を残す長さ。
const PROV_KEEP: Duration = Duration::from_secs(60);
/// 使用量を聞き直す間。
const USAGE_EVERY: Duration = Duration::from_secs(60);
/// つなぎ始めを「つなぎ直し中」と見せる長さ。
const STARTING_FOR: Duration = Duration::from_secs(10);

/// CLI の種類 → AI。サーバーの表の種類（`cli kinds` で知った物）はその名前の `Other`（知らない種類は種類の字のまま）。
pub fn ai_of_kind(kind: &str) -> AiKind {
    match kind {
        "ccli" => AiKind::Claude,
        "xcli" => AiKind::Codex,
        "gcli" => AiKind::Antigravity,
        _ => AiKind::Other(m::other_ai(|a| a.kind == kind).map_or_else(|| kind.to_owned(), |a| a.name)),
    }
}

/// AI → CLI の種類（CLI の3つと、サーバーの表の種類＝`cli kinds` で知った名前・知らない種類の字そのもの）。
pub fn kind_of_ai(ai: &AiKind) -> Option<String> {
    match ai {
        AiKind::Claude => Some("ccli".into()),
        AiKind::Codex => Some("xcli".into()),
        AiKind::Antigravity => Some("gcli".into()),
        AiKind::Other(s) => m::other_ai(|a| a.name == *s).map(|a| a.kind).or_else(|| proto::is_live_kind(s).then(|| s.clone())),
        AiKind::Local => None,
    }
}

/// サーバーの権限の型（`cli opts` の `perms`・`cli new2` の権限）→ 画面の権限。
pub fn perm_of_token(t: &str) -> Option<PermissionMode> {
    match t {
        "ask" => Some(PermissionMode::AskEach),
        "plan" => Some(PermissionMode::Plan),
        "auto" => Some(PermissionMode::Auto),
        _ => None,
    }
}

/// 画面の権限 → サーバーの権限の型（サーバーが言わない型＝「直しは聞かない」は None）。
pub fn token_of_perm(p: PermissionMode) -> Option<&'static str> {
    match p {
        PermissionMode::AskEach => Some("ask"),
        PermissionMode::Plan => Some("plan"),
        PermissionMode::Auto => Some("auto"),
        PermissionMode::AcceptEdits => None,
    }
}

/// 一覧の「担当」（claude・codex・gemini…）→ AI。
pub fn ai_of_src(src: &str) -> AiKind {
    match src {
        "claude" => AiKind::Claude,
        "codex" => AiKind::Codex,
        "gemini" | "gcli" => AiKind::Antigravity,
        "local" => AiKind::Local,
        // サーバーの表の種類の担当（cli kinds）はその名前・知らない担当はそのままの字
        o => AiKind::Other(m::other_ai(|a| a.src == o).map_or_else(|| o.to_owned(), |a| a.name)),
    }
}

/// 一覧の2行目の字（Markdown の印を外し・区切り線は「四角 要約」にして・頭の 60 字）。字の中身は変えない（表示だけ）。
fn preview_head(s: &str) -> String {
    let cut: String = s.chars().take(600).collect();
    head(&m::plain_preview(&cut), 60)
}

fn head(s: &str, n: usize) -> String {
    let one: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut it = one.chars();
    let cut: String = it.by_ref().take(n).collect();
    if it.next().is_some() { format!("{cut}…") } else { cut }
}

impl PcState {
    pub fn new(id: &str, name: &str, now: Instant) -> PcState {
        PcState {
            id: id.to_owned(),
            name: name.to_owned(),
            host_label: None,
            conn: Conn::Starting(now),
            ever_up: false,
            bad: None,
            caps: None,
            mons: Vec::new(),
            login_expired: false,
            sessions: vec![],
            listed: false,
            metas: HashMap::new(),
            epochs: proto::Epochs::default(),
            convs: HashMap::new(),
            lru: vec![],
            dirs: None,
            opts: HashMap::new(),
            opts_asked: HashSet::new(),
            usage: vec![],
            usage_asked: None,
            replies: HashMap::new(),
            live_ids: None,
            choice: None,
            wants: Vec::new(),
            shown: Vec::new(),
            watch_sent: None,
            sug_v: None,
            window_hidden: false,
            moved: false,
            say_wait: HashMap::new(),
            new_wait: None,
            unsent: Vec::new(),
            lost_new: None,
            said_typed: HashMap::new(),
            mkdir_wait: None,
            front_wait: HashMap::new(),
            topen_wait: HashMap::new(),
            pend_seq: 0,
            prov: vec![],
            side: false,
            srvq: false,
            srvq_items: HashMap::new(),
            srvq_in: HashMap::new(),
            srvq_asked: HashMap::new(),
            cli_all_days: 0,
            cli_all_sent: None,
            restored: None,
            cli_b_seen: HashSet::new(),
            obj_queue: vec![],
            obj_inflight: None,
            obj_after: HashMap::new(),
            obj_tries: HashMap::new(),
            obj_hold: None,
            obj_order: 0,
            obj_cache_max: objs::OBJ_CACHE_MAX,
            obj_total_max: objs::OBJ_TOTAL_MAX,
            obj_lost: 0,
            new_slash: HashMap::new(),
            ai_caps: m::AiCaps::default(),
            can: HashMap::new(),
            proj: super::proj::ProjSt::default(),
            cm: super::cm::CmSt::default(),
            ka_asked: HashMap::new(),
            aliases: HashMap::new(),
            pres: HashMap::new(),
            ka: HashMap::new(),
            alias_asked: HashMap::new(),
            arch: super::arch::ArchSt::default(),
            dirty: true,
        }
    }

    /// サーバーの表（`cap` の `orch`）がこの種類の新しい会話に付けてよいと言うオーケストラ（`Orchestra::None` は含めない）。
    /// どちらの道でも、サーバーが caps `agyboost` を言う時だけ（サーバー・スマホの `orchOk` と同じ＝表が決める時も AND）。
    /// 表にこの種類の `orch` が来ていればそのとおり（`-` は無し）・無ければ今まで通り Antigravity（gcli）だけ。
    pub fn orchestras_for(&self, kind: &str) -> Vec<m::Orchestra> {
        if !self.caps.as_ref().is_some_and(|c| c.can_agy_boost()) {
            return vec![];
        }
        if let Some(words) = self.ai_caps.orch(kind) {
            return words
                .iter()
                .filter_map(|w| match w.as_str() {
                    "boost" => Some(m::Orchestra::Boost),
                    "swarm" => Some(m::Orchestra::Swarm),
                    _ => None,
                })
                .collect();
        }
        if kind == "gcli" { vec![m::Orchestra::Boost, m::Orchestra::Swarm] } else { vec![] }
    }

    /// 種類の表（`cap`）を当てない会話の id（アプリの会話）。表を引くのは、サーバーが起こした CLI の会話（印 `l`・`can` が来ていれば `stop` も要る）と
    /// cliall のカード（送れる印 `b` を持つか、一度は持った）だけ。許可待ちの間だけ付く印 `a`＋`l`（Antigravity のアプリ・Orca の Codex の会話）は CLI の会話ではない
    /// （`can` に `stop` が無い）＝その間だけ種類が出入りして右のサイドバーの見出しがちらつくのを防ぐ。スマホの `Conv.Item.kind()` と同じ。
    pub fn app_session_ids(&self) -> Vec<String> {
        self.sessions
            .iter()
            .filter(|s| {
                let cli = s.live && self.can_allows(&s.lid, |c| c.stop) || s.say || self.cli_b_seen.contains(&s.lid) || self.cli_held_target(&s.lid);
                !cli
            })
            .map(|s| s.lid.clone())
            .collect()
    }

    /// この会話の種類（サーバーの種類の字・ローカルや形の合わない担当は None）。一覧の担当から決める。
    fn kind_of_session(&self, lid: &str) -> Option<String> {
        let s = self.sessions.iter().find(|s| s.lid == lid)?;
        kind_of_ai(&ai_of_src(&s.src))
    }

    /// 許可の問いの `ExitPlanMode` を計画の承認のカードにするか。サーバーの表の `plan` が偽の AI はふつうの許可のカード・表が無い・この会話の種類が分からない時は今まで通り（する）。
    pub fn plan_card_ok(&self, lid: &str) -> bool {
        self.kind_of_session(lid).and_then(|k| self.ai_caps.plan(&k)).unwrap_or(true)
    }

    /// 新しい会話の画面で選んでいる種類・作業フォルダの「/」の一覧を頼む（サーバー・caps `clinew3`）。
    /// 作業フォルダを替えたらすぐ・空でない一覧が来るまでは間をあけて頼み直す（CLI の会話と同じ `slash_retry`）。
    /// サーバーの表（`sl`）がこの種類に `new` を言わない時は頼まない（表が無ければ今まで通り全部の種類）。
    pub fn want_new_slash(&mut self, kind: &str, folder: &str, now: Instant, out: &mut Vec<Effect>) {
        if self.conn != Conn::Up || !self.caps.as_ref().is_some_and(|c| c.can_clinew3()) || folder.is_empty() {
            return;
        }
        if self.ai_caps.sl(kind).is_some_and(|w| !w.iter().any(|x| x == "new")) {
            return;
        }
        let e = self.new_slash.entry(kind.to_owned()).or_default();
        if e.folder != folder {
            *e = NewSlash { folder: folder.to_owned(), ..NewSlash::default() };
            self.dirty = true;
        }
        let e = &self.new_slash[kind];
        if e.items.as_ref().is_some_and(|v| !v.is_empty()) || e.at.is_some_and(|t| now.duration_since(t) < slash_retry(e.tries)) {
            return;
        }
        let Ok(cmd) = proto::cmd_slash_new(kind, e.sig.as_deref(), folder) else { return };
        if self.send(&cmd, out) {
            let e = self.new_slash.get_mut(kind).expect("上で入れた");
            e.at = Some(now);
            e.tries += 1;
        }
    }

    /// 新しい会話の画面の「/」の一覧（その種類・作業フォルダの物が来ていて空でない時だけ）。
    pub fn new_slash_items(&self, kind: &str, folder: &str) -> Option<&[proto::SlashItem]> {
        self.new_slash.get(kind).filter(|e| e.folder == folder).and_then(|e| e.items.as_deref()).filter(|v| !v.is_empty())
    }

    /// 並んだ文（後で送る）の今の中身（会話の id → 先に送る物が先頭）。空の会話は含めない。保存（`queue_store`）の元。
    pub fn queue_snapshot(&self) -> std::collections::BTreeMap<String, Vec<String>> {
        self.convs.iter().filter(|(_, c)| !c.queued.is_empty()).map(|(l, c)| (l.clone(), c.queued.clone())).collect()
    }

    /// 前の起動の並んだ文を戻す（会話の id → 文の並び）。戻した文は保留（人が押すまで送らない）。形の違う番号・空の字は捨て、すでに並んでいる会話には足さない。
    /// 最初の一覧を受けた時、一覧に無い会話の分は捨てる（`on_msg` の `Sessions`）。
    pub fn restore_queued(&mut self, queues: &std::collections::BTreeMap<String, Vec<String>>) {
        let mut lids = HashSet::new();
        for (lid, texts) in queues {
            if !proto::valid_lid(lid) {
                continue;
            }
            let texts: Vec<String> = texts.iter().map(|t| proto::clean_text(t)).filter(|t| !t.is_empty() && proto::cmd_csay(lid, t, true).is_ok()).collect();
            if texts.is_empty() {
                continue;
            }
            let c = self.conv_mut(lid);
            if c.queued.is_empty() {
                c.queued_paused = vec![true; texts.len()];
                c.queued = texts;
                c.dirty = true;
                lids.insert(lid.clone());
            }
        }
        if !lids.is_empty() {
            self.restored = Some(lids);
            self.dirty = true;
        }
    }

    pub fn display_name(&self) -> &str {
        self.host_label.as_deref().unwrap_or(&self.name)
    }

    pub fn is_up(&self) -> bool {
        self.conn == Conn::Up && self.caps.is_some()
    }

    /// スレッドを作り直した（ウィンドウを戻した等）: 全部やり直す。
    pub fn reset_link(&mut self, now: Instant) {
        self.conn = Conn::Starting(now);
        self.on_down();
        self.dirty = true;
    }

    /// つながりが切れた・作り直した時: 接続ごとの物を捨てる。
    fn on_down(&mut self) {
        self.caps = None;
        self.mons.clear();
        self.ai_caps.clear();
        self.can.clear();
        self.cm.on_down();
        // 接続ごとに言い直してもらう物（つなぎ直したらサーバーが全部送り直す）
        self.pres.clear();
        self.ka.clear();
        self.aliases.clear();
        self.proj.on_down(); // 控え（プロジェクト・割り当て）は残す＝落ちている間も群が消えない。つなぎ直したら新しい全部が置き換える
        self.arch.on_down(); // アーカイブも同じ（控えは残す）
        self.epochs.clear();
        self.watch_sent = None;
        self.sug_v = None;
        self.drop_say_waits();
        self.cli_b_seen.clear();
        self.front_wait.clear();
        self.topen_wait.clear();
        if let Some(w) = self.new_wait.take() {
            self.lost_new = Some(w);
        }
        self.login_expired = false;
        self.obj_reset(false);
        for (lid, c) in self.convs.iter_mut() {
            for p in c.pending.iter_mut().filter(|p| p.state == PendState::Sending) {
                p.state = PendState::Failed(tr("pc.unsure_cut").to_owned(), Instant::now());
            }
            c.perm = None;
            c.perm_kinds = None;
            c.draft.clear();
            c.reset_sug_and_why();
            // 答えの訳が来ないまま切れた＝届いたか分からない。問いが残っていれば、つなぎ直した時にサーバーが問いを送り直す（答え済みのカードは外す）
            for w in std::mem::take(&mut c.perm_waits) {
                if let Some(t) = c.undo_perm(&w, false) {
                    self.unsent.push((lid.clone(), t));
                }
            }
            c.dirty = true;
        }
    }

    /// 打った文の答え待ちをやめる（切断・つなぎ直し）。預かっていた文（後で送る・今すぐ・預かり・一言）は届いたか分からない＝
    /// 自動で送り直さず（二重送信を避ける）、入力欄へ戻す分に回す。画面から打った文は今まで通り仮の表示の「送れたか分かりません」。
    fn drop_say_waits(&mut self) {
        for (lid, w) in std::mem::take(&mut self.say_wait) {
            self.keep_unsure(&lid, w.kind);
        }
        // 返事のカードの「その他」も、答え（`said`）が来ないまま切れた
        self.unsent.extend(std::mem::take(&mut self.said_typed).into_values());
    }

    /// 打った物・頼んだ物の答えを待っている（接続を自分で閉じるのは、これが済んでから）。
    pub(super) fn awaiting_answer(&self) -> bool {
        !self.say_wait.is_empty() || self.new_wait.is_some() || !self.said_typed.is_empty() || self.convs.values().any(|c| !c.perm_waits.is_empty())
    }

    /// 網内の道へ乗り換えた直後で、新しい接続の `caps` がまだ。
    pub(super) fn moving(&self) -> bool {
        self.moved
    }

    /// 網内の道へ乗り換えてよい: 答え待ち・預かり・ファイルの受け取り・フォルダ作り・前へ出す頼みが無い。
    pub(super) fn quiet(&self) -> bool {
        !self.awaiting_answer() && !self.sending_later() && self.obj_inflight.is_none() && self.obj_queue.is_empty() && self.mkdir_wait.is_none() && self.front_wait.is_empty() && self.topen_wait.is_empty()
    }

    /// この PC 版が預かっていて、まだ送り終わっていない文がある（後で送る・一言・区切り待ち・送っている最中）＝主の接続が要る。
    pub(super) fn sending_later(&self) -> bool {
        self.convs.values().any(|c| c.queue_ready() || !c.follow.is_empty() || c.held.is_some())
            || self.say_wait.values().any(|w| !matches!(w.kind, SayKind::User { .. } | SayKind::Reply(_)))
    }

    /// `kind` が預かっていた文なら、入力欄へ戻す分に積んで true。
    fn keep_unsure(&mut self, lid: &str, kind: SayKind) -> bool {
        let text = match kind {
            SayKind::Later(t) | SayKind::Follow(t) => t,
            SayKind::Now { text, .. } | SayKind::Held { text, .. } => text,
            SayKind::User { .. } | SayKind::Reply(_) => return false,
        };
        self.unsent.push((lid.to_owned(), text));
        true
    }

    /// `Effect::Send` がスレッドへ渡せなかった（`Bridge` が知らせる）: 状態を先へ進めたままにしない。返り値＝打った文を戻す頼み。
    pub fn send_failed(&mut self, cmd: &str) -> Vec<Effect> {
        let mut out = Vec::new();
        let mut p = cmd.split(' ');
        match (p.next(), p.next()) {
            (Some("cli"), Some("perm")) => {
                let (Some(lid), Some(rid)) = (p.next(), p.next()) else { return out };
                if let Some(c) = self.convs.get_mut(lid) {
                    if let Some(i) = c.perm_waits.iter().position(|w| w.rid == rid) {
                        let w = c.perm_waits.remove(i);
                        if let Some(text) = c.undo_perm(&w, true) {
                            out.push(Effect::Restore { session: lid.to_owned(), text });
                        }
                        self.dirty = true;
                    }
                }
            }
            (Some("cli"), Some("new" | "new2")) => {
                if let Some(w) = self.new_wait.take().filter(|w| !w.typed.trim().is_empty()) {
                    out.push(Effect::KeepNew { from: w.from, text: w.typed });
                }
            }
            (Some("say"), Some(id)) => {
                if let Some((session, text)) = id.parse().ok().and_then(|id: u64| self.said_typed.remove(&id)) {
                    out.push(Effect::Restore { session, text });
                }
            }
            (Some("csay"), Some(lid)) => {
                let Some(w) = self.say_wait.remove(lid) else { return out };
                // 仮の泡は消す（送っていない）
                let mut typed = None;
                if let Some(c) = self.convs.get_mut(lid) {
                    if let Some(i) = w.pend.and_then(|pid| c.pending.iter().position(|x| x.id == pid)) {
                        typed = Some(c.pending.remove(i).text);
                        c.dirty = true;
                    }
                }
                let now = Instant::now();
                match w.kind {
                    SayKind::User { empty: false } => {
                        if let Some(text) = typed {
                            out.push(Effect::Restore { session: lid.to_owned(), text });
                        }
                    }
                    SayKind::User { empty: true } => {}
                    SayKind::Reply(card) => self.undo_card(lid, &card),
                    // 送っていないと分かるので、元の並び・預かりへ戻す
                    SayKind::Now { text, index, paused } => self.conv_entry(lid).requeue_at(index, text, false, paused),
                    SayKind::Held { text, since } => self.hold(lid, text, since, Some(now + HELD_RETRY)),
                    kind @ (SayKind::Later(_) | SayKind::Follow(_)) => self.conv_entry(lid).requeue(&kind, false, now),
                }
                self.dirty = true;
            }
            _ => {}
        }
        out
    }

    // ------------------------------------------------------------ 受ける

    pub fn on_event(&mut self, ev: Event, now: Instant) -> Vec<Effect> {
        let mut out = Vec::new();
        match ev {
            // 網内の道へ乗り換えた: つながりの表示はそのまま。新しい接続の `caps` で言い直す（`hello`）
            Event::Moved => self.moved = true,
            Event::State(s) => {
                self.moved = false;
                self.dirty = true;
                match s {
                    State::Up => {
                        self.conn = Conn::Up;
                        self.ever_up = true;
                        self.bad = None;
                    }
                    State::Down => {
                        self.on_down();
                        self.conn = if self.bad.is_some() { self.conn } else { Conn::Down };
                    }
                    State::BadPin | State::BadKey | State::BadTime => {
                        self.on_down();
                        self.bad = Some(s);
                        self.conn = match s {
                            State::BadPin => Conn::BadPin,
                            State::BadKey => Conn::BadKey,
                            _ => Conn::BadTime,
                        };
                        out.push(band(words::down(s), false));
                    }
                }
            }
            Event::Ng(why) => {
                if !matches!(why.as_str(), "key" | "time") {
                    out.push(band(words::ng(&why), false));
                }
            }
            Event::Msg(msg) => self.on_msg(msg, now, &mut out),
        }
        if self.obj_lost > 0 {
            self.obj_lost = 0;
            out.push(band(tr("pc.obj_cancelled"), false));
        }
        out
    }

    pub(super) fn conv_mut(&mut self, lid: &str) -> &mut Conv {
        if !self.convs.contains_key(lid) {
            self.convs.insert(lid.to_owned(), Conv { dirty: true, ..Conv::default() });
        }
        self.lru.retain(|l| l != lid);
        self.lru.push(lid.to_owned());
        // 古い順に捨てる。ただし今触っている会話・見ている会話・待っている物（後で送る・断りの一言・答えの訳・打ちの答え）がある会話は残す
        while self.lru.len() > KEEP_CONVS {
            let Some(i) = self.lru.iter().position(|l| l != lid && !self.keeps(l)) else { break };
            let old = self.lru.remove(i);
            self.convs.remove(&old);
        }
        self.convs.get_mut(lid).expect("入れた")
    }

    /// 追い出してはいけない会話か（見ている・追う会話、または送り出す物・答えを待つ物がある）。
    fn keeps(&self, lid: &str) -> bool {
        self.watching(lid)
            || self.wants.iter().any(|l| l == lid)
            || self.shown.iter().any(|l| l == lid)
            || self.say_wait.contains_key(lid)
            || self.convs.get(lid).is_some_and(|c| !c.queued.is_empty() || !c.follow.is_empty() || c.held.is_some() || !c.perm_waits.is_empty() || c.perm.is_some())
    }

    /// 能力の関所を通して送る（通らなければ捨てる）。
    pub fn send(&self, cmd: &str, out: &mut Vec<Effect>) -> bool {
        match &self.caps {
            Some(c) if self.conn == Conn::Up && c.allows(cmd) => {
                out.push(Effect::Send(cmd.to_owned()));
                true
            }
            _ => false,
        }
    }

    fn on_msg(&mut self, msg: Msg, now: Instant, out: &mut Vec<Effect>) {
        match msg {
            Msg::Mons(m) => {
                self.mons = m;
                self.dirty = true;
            }
            Msg::Caps(c) => {
                self.caps = Some(c);
                self.hello(now, out);
                self.dirty = true;
            }
            Msg::Host { label, .. } => {
                if label.is_some() && label != self.host_label {
                    self.host_label = label;
                    self.dirty = true;
                }
            }
            Msg::Sessions(list) => {
                self.sessions = list;
                self.listed = true;
                // 印 b（今送れる）が付いた CLI の会話を覚える（外れても入力欄を出し続ける）・一覧から消えた会話は捨てる
                let gone: Vec<String> = self.cli_b_seen.iter().filter(|l| !self.sessions.iter().any(|s| s.lid == **l)).cloned().collect();
                for l in gone {
                    self.cli_b_seen.remove(&l);
                }
                let waiting: Vec<String> = self.sessions.iter().filter(|s| s.ro && s.say && self.cli_kind(s)).map(|s| s.lid.clone()).collect();
                self.cli_b_seen.extend(waiting);
                // サーバーの一覧に出た会話は仮の行をやめる
                let known: HashSet<&str> = self.sessions.iter().map(|s| s.lid.as_str()).collect();
                self.prov.retain(|p| !known.contains(p.lid.as_str()));
                // 一覧から消えた会話の素性は捨てる
                self.metas.retain(|l, _| known.contains(l.as_str()));
                // 一覧から消えた会話のプロジェクトの割り当ても捨てる（サーバーは一覧に戻ってきた会話の分をまた送る）
                self.proj.prune(&known);
                // 前の起動から戻した並んだ文のうち、一覧に無い会話の分は送れない（サーバーが「しまった会話」と言う）＝捨てて知らせる
                if let Some(restored) = self.restored.take() {
                    let mut dropped = 0;
                    for lid in restored.iter().filter(|l| !known.contains(l.as_str()) && !self.prov.iter().any(|p| p.lid == **l)) {
                        if let Some(c) = self.convs.get_mut(lid) {
                            dropped += c.queued.len();
                            c.queued.clear();
                            c.queued_paused.clear();
                            c.dirty = true;
                        }
                    }
                    if dropped > 0 {
                        out.push(band(tf("pc.dropped_later", &[("dropped", &(dropped).to_string())]), false));
                    }
                }
                self.dirty = true;
            }
            Msg::ConvStart { lid, epoch } => {
                self.epochs.start(&lid, epoch, self.mwatch());
                let c = self.conv_mut(&lid);
                c.blocks.clear();
                c.mid.clear();
                c.state = None;
                c.idle_since = None;
                c.optimistic_busy = None;
                c.perm = None;
                c.draft.clear();
                c.reset_sug_and_why(); // 始め直し: 候補もサーバーが言い直す（通しは 1 から振り直される＝床も下ろす）
                c.objs.clear(); // 始め直し: 今ある物の `co` がもう一度来る（取れた中身は oid で残す）
                c.older.clear(); // 前の方（cmore）は番ごと＝始め直しで捨てる
                c.more = MoreSt::default();
                c.dirty = true;
            }
            // 会話の前の方（caps `cmore`）: `cbo` は `cme` まで溜め、`cme` で頭へ足す（頼んだ通しの返事だけ）
            Msg::Older(b) => {
                let Some(lid) = self.epochs.lid_of(b.epoch).map(str::to_owned) else { return };
                let c = self.conv_mut(&lid);
                if c.more.asked.is_some() && c.more.incoming.len() < (proto::MORE_ASK as usize) * 2 {
                    c.more.incoming.push(b);
                }
            }
            Msg::MoreEnd { epoch, seq, word } => {
                let Some(lid) = self.epochs.lid_of(epoch).map(str::to_owned) else { return };
                let c = self.conv_mut(&lid);
                if c.more_end(seq, &word) {
                    c.dirty = true;
                    self.dirty = true;
                }
            }
            // 会話の素性（`smeta 1` を言った接続だけに来る）。一覧に無い会話の分は捨てる（サーバーは消えた会話の分を送らない）
            Msg::Meta(x) => {
                if self.sessions.iter().any(|s| s.lid == x.lid) && self.metas.get(&x.lid) != Some(&x) {
                    self.metas.insert(x.lid.clone(), x);
                    self.dirty = true;
                }
            }
            // 手で分けるプロジェクト（`proj 1` を言った接続だけに来る・`bridge/proj.rs`）
            m @ (Msg::ProjBegin(_) | Msg::ProjEnd(_) | Msg::ProjPj { .. } | Msg::ProjPjx { .. } | Msg::ProjPa { .. } | Msg::ProjDone { .. }) => self.on_proj(m, out),
            // 会話のアーカイブ（`arch 1` を言った接続だけに来る・`bridge/arch.rs`）
            m @ (Msg::ArchBegin(_) | Msg::ArchEnd(_) | Msg::ArchAr { .. } | Msg::ArchArx { .. }) => self.on_arch(m, out),
            Msg::Obj(r) => self.on_obj(r),
            Msg::ObjPut { lid, oid, size, .. } => self.on_obj_put(&lid, &oid, size),
            Msg::ObjData { oid, off, data } => self.on_obj_data(&oid, off, &data, now, out),
            Msg::ObjEnd { oid, sha } => self.on_obj_end(&oid, &sha, now, out),
            Msg::ObjErr { lid, oid, word } => self.on_obj_err(&lid, &oid, &word, now, out),
            Msg::Block(b) => {
                let Some(lid) = self.epochs.lid_of(b.epoch).map(str::to_owned) else { return };
                let c = self.conv_mut(&lid);
                match c.blocks.iter().position(|x| x.seq == b.seq) {
                    Some(i) => c.blocks[i] = b,
                    None => {
                        // 新しい自分の発言の塊: 元の塊より後なら、候補は古い（始めの塊の読み込みで来る古い発言では消さない）
                        if matches!(b.kind, proto::BlockKind::User)
                            && (c.sug.as_ref().is_some_and(|(s, _)| b.seq as i64 > *s) || c.sug_why.as_ref().is_some_and(|(s, _)| b.seq as i64 > *s))
                        {
                            c.clear_sug();
                        }
                        c.blocks.push(b);
                        if c.blocks.len() > KEEP_BLOCKS {
                            let over = c.blocks.len() - KEEP_BLOCKS;
                            c.blocks.drain(..over);
                            // 流れの頭を捨てた＝前の方とつながらない（前の方は捨て、また読めるようにする）
                            c.older.clear();
                            c.more.top = false;
                        }
                    }
                }
                c.resolve_pending();
                c.dirty = true;
                self.dirty = true;
            }
            // 新しい会話の画面の一覧（頼んだ種類の物だけ・作業フォルダは頼んだ時の物）
            Msg::Slash { lid: Some(lid), sig, items } if lid.starts_with("new:") => {
                if let Some(e) = self.new_slash.get_mut(&lid["new:".len()..]) {
                    match items {
                        Some(v) => {
                            e.sig = sig;
                            e.items = Some(v);
                        }
                        None if sig.is_some() && sig != e.sig => e.at = None, // 印が違う「=」＝受け直す
                        None => {}
                    }
                    self.dirty = true;
                }
            }
            Msg::Slash { lid: Some(lid), sig, items: Some(items) } if self.convs.contains_key(&lid) => {
                let c = self.conv_mut(&lid);
                c.slash = Some((sig.unwrap_or_default(), items));
                c.dirty = true;
                self.dirty = true;
            }
            Msg::ConvState { epoch, state } => {
                let Some(lid) = self.epochs.lid_of(epoch).map(str::to_owned) else { return };
                let c = self.conv_mut(&lid);
                c.state = Some(state);
                c.cs_count = c.cs_count.wrapping_add(1);
                c.optimistic_busy = None;
                c.idle_since = (state == proto::ConvState::Idle).then_some(now);
                c.dirty = true;
                self.dirty = true;
            }
            Msg::CliPerm { lid, rid, text } => {
                let c = self.conv_mut(&lid);
                c.perm = rid.map(|r| (r, text));
                c.dirty = true;
                self.dirty = true;
            }
            Msg::CliPermKinds { lid, rid, kinds } => {
                // 問いの行の前に来る＝番で今の問いに当てる（「この会話の間は許可」・断る一言をサーバーへそのまま送れるか）
                let c = self.conv_mut(&lid);
                c.perm_kinds = Some((rid, kinds));
                c.dirty = true;
                self.dirty = true;
            }
            Msg::CliDraft { lid, text } => {
                let c = self.conv_mut(&lid);
                c.draft = text;
                c.dirty = true;
            }
            // 入力欄の上の候補（caps `sug` を言うサーバーの物だけ・追っている会話の物だけ）。空＝消す（通しに関わらず効く・床も下ろす＝次の候補は小さい通しでも取る）。
            // 元の塊より後の自分の発言が既にある会話の候補（遅れて来た古い候補）・自分が消した通し以下の行（床）は取らない。
            Msg::CliSug { lid, seq, items, ai } if self.caps.as_ref().is_some_and(|c| c.can_sug()) && self.watching(&lid) => {
                let c = self.conv_mut(&lid);
                if items.is_empty() {
                    c.reset_sug();
                } else if c.sug_floor.is_some_and(|f| seq <= f) {
                    // 消した後に遅れて来た古い行
                } else if c.blocks.iter().any(|b| matches!(b.kind, proto::BlockKind::User) && b.seq as i64 > seq) {
                    c.clear_sug();
                } else {
                    c.sug = Some((seq, items));
                    c.sug_ai = ai; // 元（台本の選び肢か AI の候補か）も一緒に替わる
                    c.dirty = true;
                }
                self.dirty = true;
            }
            Msg::CliSug { .. } => {}
            // 候補が出ない訳（caps `sugw` を言うサーバーの物だけ・追っている会話の物だけ）。語が無い（`-`）＝消す。同じ語は何もしない。知らない語は持たない（出さない）。
            // 通し（seq）は候補と同じ扱い: 消す行（`-`）は通しに関わらず効いて床を下ろす・消した通し以下の行と今の訳より古い通しの行は取らない・
            // 元の塊より後の自分の発言が既にある訳（遅れて来た古い訳）は取らない。
            Msg::CliSugWhy { lid, seq, word } if self.caps.as_ref().is_some_and(|c| c.can_sug_why()) && self.watching(&lid) => {
                let explicit_clear = word.is_none();
                let known = word.filter(|w| proto::sug_why_text(w).is_some());
                let c = self.conv_mut(&lid);
                match known {
                    None => {
                        if explicit_clear {
                            c.sug_why_floor = None;
                        }
                        if c.sug_why.take().is_some() {
                            c.dirty = true;
                        }
                    }
                    Some(_) if c.sug_why_floor.is_some_and(|f| seq <= f) => {} // 送った後に遅れて来た古い行
                    Some(_) if c.sug_why.as_ref().is_some_and(|(s, _)| seq < *s) => {}
                    Some(w) => {
                        if c.blocks.iter().any(|b| matches!(b.kind, proto::BlockKind::User) && b.seq as i64 > seq) {
                            c.sug_why_floor = Some(c.sug_why_floor.map_or(seq, |f| f.max(seq))); // 遅れて来た古い訳
                            if c.sug_why.take().is_some() {
                                c.dirty = true;
                            }
                        } else if c.sug_why.as_ref().map(|(_, x)| x) != Some(&w) || c.sug_why.as_ref().is_some_and(|(s, _)| *s != seq) {
                            let changed = c.sug_why.as_ref().map(|(_, x)| x) != Some(&w);
                            c.sug_why = Some((seq, w));
                            if changed {
                                c.dirty = true;
                            }
                        }
                    }
                }
                self.dirty = true;
            }
            Msg::CliSugWhy { .. } => {}
            Msg::CliDid { lid, what, word } => {
                let said: Option<(String, bool)> = match what {
                    proto::CliDid::Perm => {
                        // 訳は答えを送った順に返る＝いちばん古い答え待ちに当てる（待ちが無ければ成功は言わない）
                        let wait = self.convs.get_mut(&lid).and_then(|c| (!c.perm_waits.is_empty()).then(|| c.perm_waits.remove(0)));
                        let (mut t, ok) = words::cli_perm(&word, wait.as_ref().is_none_or(|w| w.allowed));
                        match wait {
                            Some(w) if ok => {
                                if w.session_sent {
                                    t = tr("pc.allow_session_ok").to_owned();
                                } else if w.session {
                                    t = tr("pc.allow_once_only").to_owned();
                                }
                                if w.plan {
                                    t = if w.allowed { tr("pc.plan_ok") } else { tr("pc.plan_revise") }.to_owned();
                                }
                                Some((t, true))
                            }
                            Some(w) => {
                                // 答えが届かなかった＝カードを答え未了に戻す（押し直せる）。中身が替わっていた時は、前の字には戻さない（サーバーが今の問いを送り直す）
                                if let Some(text) = self.convs.get_mut(&lid).and_then(|c| c.undo_perm(&w, word != "changed")) {
                                    out.push(Effect::Restore { session: lid.clone(), text });
                                }
                                self.dirty = true;
                                Some((t, false))
                            }
                            None => (!ok).then_some((t, false)),
                        }
                    }
                    proto::CliDid::Stop => Some(words::cli_stop(&word)),
                    proto::CliDid::Dlg => Some(words::cli_dlg(&word)),
                };
                // 止めた（もう止まっている）＝考え中でない。短い間に busy→idle と変わるとサーバーは cs を言わない事がある
                if what == proto::CliDid::Stop && matches!(word.as_str(), "ok" | "idle") {
                    if let Some(c) = self.convs.get_mut(&lid) {
                        c.state = Some(proto::ConvState::Idle);
                        c.cs_count = c.cs_count.wrapping_add(1);
                        c.optimistic_busy = None;
                        c.idle_since = Some(now);
                        c.draft.clear();
                        c.dirty = true;
                    }
                    self.dirty = true;
                }
                if let Some((text, ok)) = said {
                    out.push(band(text, ok));
                }
            }
            Msg::Csaid { lid, word, head } => self.on_csaid(&lid, &word, head.as_deref(), now, out),
            Msg::Cfwdd { from, to, word } => self.on_cfwdd(&from, &to, &word, out),
            Msg::Answer { word, .. } => {
                let (t, ok) = words::answer(&word);
                out.push(band(t, ok));
            }
            Msg::Said { id, word } => {
                let (t, ok) = words::said(&word);
                out.push(band(t, ok));
                if let Some((session, text)) = self.said_typed.remove(&id).filter(|_| !ok && !SENT_OR_UNSURE.contains(&word.as_str())) {
                    out.push(Effect::Restore { session, text });
                }
            }
            Msg::Choices(c) => {
                self.choice = if c.none() { None } else { Some(c) };
                self.touch_all();
            }
            Msg::Reply(r) => {
                let id = r.id;
                let conv = self.replies.get(&id).and_then(|x| x.conv.clone());
                let other = self.replies.get(&id).is_some_and(|x| x.other);
                self.replies.insert(id, Rep { r, conv, other });
                self.touch_all();
            }
            Msg::ReplyMeta { id, conv, .. } => {
                if let Some(x) = self.replies.get_mut(&id) {
                    x.conv = Some(conv);
                } else {
                    // rmeta は reply の前に来る＝先に控える
                    self.replies.insert(id, Rep { r: placeholder_reply(id), conv: Some(conv), other: false });
                }
                self.touch_all();
            }
            Msg::ReplyOther { id } => {
                // rother も rmeta・reply の前に来る＝先に控える（reply が来ても印は残る）
                if let Some(x) = self.replies.get_mut(&id) {
                    x.other = true;
                } else {
                    self.replies.insert(id, Rep { r: placeholder_reply(id), conv: None, other: true });
                }
                self.touch_all();
            }
            Msg::Replies(ids) => {
                self.replies.retain(|id, _| ids.contains(id));
                self.live_ids = Some(ids);
                self.touch_all();
            }
            Msg::CliDirs(d) => {
                self.login_expired = d.kinds.iter().any(|k| k.auth == proto::CliAuth::Expired);
                self.dirs = Some(d);
                self.ask_opts(out);
                self.dirty = true;
            }
            Msg::CliOpts(o) => {
                self.opts.insert(o.kind.clone(), o);
                self.dirty = true;
            }
            Msg::CliKinds(v) => {
                // サーバーの表の種類の名前・担当・色を覚える（知らない種類にも名前と色が付く）。一覧のカードの名前は次の sessions から
                m::learn_ais(&v.into_iter().map(|k| m::OtherAi { kind: k.kind, name: k.name, src: k.src, light: k.light, dark: k.dark }).collect::<Vec<_>>());
                self.touch_all();
                self.dirty = true;
            }
            // 種類ごとの「できる事の表」は、サーバーが clicap を言った接続の分だけ・この PC の分として覚える（切れたら捨てる）。
            // usg で使用量を引く・pd_*_t を権限の型の説明に使う（perm・pk・ask は覚えるだけ）
            Msg::CliCap { kind, keys } if self.caps.as_ref().is_some_and(|c| c.can_clicap()) => {
                self.ai_caps.put(&kind, &keys);
                self.dirty = true;
            }
            Msg::CliCap { .. } => {}
            // 会話のカードごとの「できる事」も、clicap を言った接続の分だけ（言わないサーバーが送ってきても覚えない）
            Msg::CliCan { lid, can } if self.caps.as_ref().is_some_and(|c| c.can_clicap()) => self.put_can(lid, can),
            Msg::CliCan { .. } => {}
            Msg::CmHow { .. } | Msg::CmCur { .. } | Msg::CmPerm { .. } | Msg::CmSaid { .. } => self.on_cm(msg, out),
            Msg::KeepAliveSaid { .. } => self.on_kad(msg, out),
            Msg::Alias { .. } | Msg::AliasSaid { .. } => self.on_alias(msg, out),
            Msg::Presence { .. } | Msg::MidTurn { .. } => self.on_presence(msg),
            Msg::KeepAlive { .. } => self.on_ka(msg),
            Msg::CliNewed { kind, lid, word } => self.on_newed(&kind, lid, &word, now, out),
            Msg::CliMkdird { result, path } => self.on_mkdird(&result, path, out),
            Msg::Fronted { lid, word } => {
                self.front_wait.remove(&lid);
                let (text, ok) = words::fronted(&word);
                out.push(band(text, ok));
            }
            Msg::Topened { lid, word, how } => {
                self.topen_wait.remove(&lid);
                let (text, ok) = words::topened(&word, how.as_deref());
                out.push(band(text, ok));
            }
            // 右のサイドバー: caps に side が無いサーバーの行は取らない・見ている会話（追うと言った会話）の物だけ
            Msg::Ctx(x) if self.side && self.watching(&x.lid) => {
                let lid = x.lid.clone();
                let c = self.conv_mut(&lid);
                c.ctx = Some(x);
                c.dirty = true;
                self.dirty = true;
            }
            Msg::Todo { lid, items } if self.side && self.watching(&lid) => {
                let c = self.conv_mut(&lid);
                c.todos = items;
                c.dirty = true;
                self.dirty = true;
            }
            Msg::Term { lid, line } if self.side && self.watching(&lid) => {
                let c = self.conv_mut(&lid);
                c.put_term(line);
                c.dirty = true;
                self.dirty = true;
            }
            // サーバーの預かり: srvq 1 を言えた接続の物だけ（q は qn が来るまで溜め、qn で並びを決める＝無い番号は消えた）
            Msg::SrvQ(it) if self.srvq => {
                let v = self.srvq_in.entry(it.lid.clone()).or_default();
                v.retain(|x| x.id != it.id);
                if v.len() < proto::SRVQ_KEEP {
                    v.push(it);
                }
            }
            Msg::SrvQList { lid, ids } if self.srvq => {
                let inc = self.srvq_in.remove(&lid).unwrap_or_default();
                let old = self.srvq_items.remove(&lid).unwrap_or_default();
                let now_v: Vec<proto::SrvItem> =
                    ids.iter().filter_map(|id| inc.iter().find(|x| &x.id == id).or_else(|| old.iter().find(|x| &x.id == id)).cloned()).collect();
                if now_v != old {
                    if let Some(c) = self.convs.get_mut(&lid) {
                        c.dirty = true;
                    }
                    self.dirty = true;
                }
                if !now_v.is_empty() {
                    self.srvq_items.insert(lid, now_v);
                }
            }
            Msg::SrvQDid { id, word } => {
                let Some((kind, edit)) = self.srvq_asked.remove(&id) else { return };
                match (word.as_str(), edit) {
                    ("ok", Some((session, text))) if kind == words::SrvAsk::Del => {
                        out.push(Effect::Restore { session, text }); // 編集＝外せたので入力欄へ戻す（送っている最中・送れた後は戻さない）
                        out.push(band(words::srvq_edited(), true));
                    }
                    ("confirm", Some((session, text))) if kind == words::SrvAsk::Now => {
                        out.push(Effect::StopAsk { session, id, text }); // 作業を止めて送る会話＝止める前に画面で確かめる（文は預かりのまま）
                    }
                    (w, _) => {
                        let (t, ok) = words::srvq_did(w, kind);
                        out.push(band(t, ok));
                    }
                }
            }
            Msg::Usage(u) => self.set_usage("Claude", u),
            Msg::Usage2(groups) => {
                for (name, u) in ["Claude", "Codex", "Antigravity"].into_iter().zip(groups) {
                    self.set_usage(name, u);
                }
            }
            _ => {}
        }
    }

    /// 今見ている会話（始めの行を受けた会話か、追うと言った会話）か。
    fn watching(&self, lid: &str) -> bool {
        self.epochs.has(lid) || self.watch_sent.as_ref().is_some_and(|s| s.iter().any(|l| l == lid))
    }

    /// サーバーが複数の会話を同時に追える（caps `mwatch`・`watchset`）。
    pub fn mwatch(&self) -> bool {
        self.caps.as_ref().is_some_and(|c| c.can_mwatch())
    }

    /// 今のサーバーへ「追う」と言う会話の並び（`mwatch` なら先頭から `MWATCH_MAX` 個・古いサーバーは先頭の 1 つ）。
    fn watch_set(&self) -> Vec<String> {
        let n = if self.mwatch() { proto::MWATCH_MAX } else { 1 };
        let mut v: Vec<String> = Vec::new();
        for l in &self.wants {
            if v.len() >= n {
                break;
            }
            if !v.contains(l) {
                v.push(l.clone()); // 同じ会話の重なりは 1 つに（サーバーは重なりをまとめて受けるが、こちらは言わない）
            }
        }
        v
    }

    fn touch_all(&mut self) {
        for c in self.convs.values_mut() {
            c.dirty = true;
        }
        self.dirty = true;
    }

    fn set_usage(&mut self, name: &str, u: proto::Usage) {
        if u.at == 0 {
            return; // 読めていない群は前の値を残す
        }
        self.usage.retain(|(n, _)| n != name);
        self.usage.push((name.to_owned(), u));
        self.dirty = true;
    }

    /// つないだ最初の言い直し（スマホの RemoteService.convStep と同じ流れ）: sessions 段・watch・cli dirs・usage。
    fn hello(&mut self, now: Instant, out: &mut Vec<Effect>) {
        self.epochs.clear();
        self.watch_sent = None;
        self.sug_v = None; // 入力欄が見えているかも、つなぎ直した接続で言い直す
        self.cli_all_sent = None;
        self.mons.clear(); // この接続で言い直してもらう
        self.dirs = None;
        self.opts_asked.clear();
        self.replies.clear();
        self.live_ids = None;
        self.choice = None;
        // 網内の道への乗り換えは切れていない（暇な時にだけ替える）＝答え待ちは、乗り換えの後に送った物だけ
        let moved = std::mem::take(&mut self.moved);
        if !moved {
            self.drop_say_waits();
        }
        self.cli_b_seen.clear();
        self.obj_reset(true);
        self.new_slash.clear(); // 新しい会話の画面の一覧も頼み直す
        self.ai_caps.clear(); // 種類ごとの表も、この接続で言い直してもらう（clicap 1 のあと cap の行が来る）
        self.can.clear(); // カードごとの「できる事」も（初回は全部来る）
        for c in self.convs.values_mut() {
            c.slash_asked = false;
            c.slash_at = None;
            c.slash_tries = 0;
            // 答えを待っていた仮の表示は、つなぎ直しで答えが来なくなった＝送れたか分からない
            for p in c.pending.iter_mut().filter(|p| !moved && p.state == PendState::Sending) {
                p.state = PendState::Failed(tr("pc.unsure_reconnect").to_owned(), Instant::now());
            }
            c.perm = None;
            c.draft.clear();
            c.reset_sug_and_why();
            c.clear_side();
            c.dirty = true;
        }
        let Some(caps) = self.caps.clone() else { return };
        // 一覧に出す CLI の会話の日数は、一覧を頼む前に言う（サーバーは接続ごとに覚え、言い直すと一覧をすぐ送り直す）
        self.sync_cli_all(out);
        // CLI の会話のカードの印 `b`（待機中＝今送れる）を読む接続にする（言うとサーバーは一覧を送り直す・言わないサーバーへは送らない）
        if caps.can_cli_say() {
            self.send(&proto::cmd_clisay(true), out);
        }
        // 新しい行を読む接続にする（言わない接続には新しい行が来ない・つなぎ直したら言い直す）。会話のパネルが出る接続すべて（`presence`・`cbq`）・呼び名の表が読める時（`alias`）・この台に台本と bash がある時（`keepalive`）
        if caps.can_objfile() {
            self.send(proto::CMD_OBJFILE_ON, out);
        }
        // HTML・アーティファクトをプレビューの束（種類 `w`）で受ける（言わないサーバーへは送らない＝HTML は今まで通り種類 `h`）
        if caps.can_preview() {
            self.send(proto::CMD_PREVIEW_ON, out);
        }
        if caps.can_cbq() {
            self.send(proto::CMD_CBQ_ON, out);
        }
        if caps.can_presence() {
            self.send(proto::CMD_PRESENCE_ON, out);
        }
        if caps.can_alias() {
            self.send(proto::CMD_ALIAS_ON, out);
        }
        if caps.can_keepalive() {
            self.send(proto::CMD_KEEPALIVE_ON, out);
        }
        // 画面（ダイアログ）まわりの新しい語（csaid・cmsaid・q の dialog・pcwait・dlgclosed ほか）を、この接続へ返してもらう（言わない接続へはサーバーが古い語に写す・預かりより先に言う）
        if caps.can_clidlg() {
            self.send(proto::CMD_CLIDLG_ON, out);
        }
        // サーバーの預かり: 言うと、この接続の作業中の文をサーバーが預かり、今の預かりの全部（q・qn）が来る（言わないサーバーへは送らない＝今まで通り PC 版が預かる）
        self.srvq_items.clear();
        self.srvq_in.clear();
        self.srvq_asked.clear();
        self.srvq = caps.can_srvq() && self.send(proto::CMD_SRVQ, out);
        // サーバーの表の種類（Gemini CLI 等）も扱う＝cli kinds が来て、一覧・cli dirs に表の種類も入る（sessions より先に）
        if caps.can_cli_acp() {
            self.send(proto::CMD_CLIACP, out);
        }
        // 種類ごとの「できる事の表」（cap の行）も、cli kinds の後に出してもらう（言わないサーバーへは送らない）
        if caps.can_clicap() {
            self.send(proto::CMD_CLICAP, out);
        }
        let level = caps.sessions_level();
        if level > 0 {
            self.send(&proto::cmd_sessions(level), out);
        }
        // 会話ごとの素性（作業フォルダ・作った時刻・枝）は接続ごとに 1 回頼む（サーバー `smeta`・言わないサーバーには送らない）
        if caps.can_smeta() {
            self.send(proto::CMD_SMETA, out);
        }
        // 手で分けるプロジェクト（サーバー・caps `proj`）は、`sessions` の後に接続ごとに 1 回頼む（言うとサーバーは一覧を作り直し、入れた会話を件数・日数の外に足す＝全部の割り当ても来る）。
        // 言わないサーバー（古い）へは送らない（知らない命令で接続ごと切られる）＝前の接続の控えも捨て、その PC の会話は未分類に出す
        self.proj.on_down();
        if caps.can_proj() {
            self.proj.asked = self.send(proto::CMD_PROJ_ON, out);
        } else {
            self.proj.clear_all();
        }
        // 会話のアーカイブ（サーバー・caps `arch`）も接続ごとに 1 回（言うとサーバーはアーカイブの全部を送る）。言わないサーバーへは送らない＝前の接続の控えも捨てる
        self.arch.on_down();
        if caps.can_arch() {
            self.arch.asked = self.send(proto::CMD_ARCH_ON, out);
        } else {
            self.arch.clear_all();
        }
        // 右のサイドバーの行は「side 1」を言った接続にだけ来る（サーバー）。**watch より先に言う**＝見始めに今の分が来る。
        // つなぎ直すたびに言い直す（この PC 版の主の接続だけ・ウィンドウを隠して監視だけの間は主の接続が無い＝言わない）
        // サーバーが ctxu を言う時だけ「side 2」（ctx の広い形＝ウィンドウの確かさ・圧縮後の不明）・言わない古いサーバーは今の「side 1」
        let side_cmd = if caps.can_ctxu() { proto::cmd_side_wide() } else { proto::cmd_side(true) };
        self.side = caps.can_side() && self.send(&side_cmd, out);
        self.sync_sugv(out); // 入力欄が見えている（`sugv 1`）は watch より先に言う（見始めにサーバーが候補を出せる）
        self.sync_watch(out);
        if caps.can_cli() {
            self.send(&proto::cmd_cli_dirs(), out);
        }
        if caps.can_usage() {
            self.send(proto::CMD_USAGE2, out);
            self.usage_asked = Some(now);
        }
    }

    /// 設定の「表示する CLI の会話」の日数を覚える（言うのは `sync_cli_all`）。選び肢の外は 0。
    pub fn set_cli_all_days(&mut self, days: u32) {
        self.cli_all_days = if proto::CLI_ALL_DAYS.contains(&days) { days } else { 0 };
    }

    /// 日数をサーバーへ言う（`cliall <日数>`・サーバーが `cliallsel` を言い、つながっていて、この接続でまだ言っていないか前と違う時だけ）。
    /// 言わないサーバーへは送らない（送ると接続ごと切られる＝`Caps::allows` の関所）。つなぎ直したら `hello` が空へ戻すので言い直す。
    pub fn sync_cli_all(&mut self, out: &mut Vec<Effect>) {
        if self.cli_all_sent == Some(self.cli_all_days) {
            return;
        }
        let Ok(cmd) = proto::cmd_cliall(self.cli_all_days) else { return };
        if self.send(&cmd, out) {
            self.cli_all_sent = Some(self.cli_all_days);
        }
    }

    /// 型の表（cli opts）を、見つかった CLI の種類ごとに 1 回頼む。
    fn ask_opts(&mut self, out: &mut Vec<Effect>) {
        let Some(d) = self.dirs.clone() else { return };
        for k in &d.kinds {
            if k.auth == proto::CliAuth::NoLogin || self.opts_asked.contains(&k.kind) {
                continue;
            }
            if let Ok(cmd) = proto::cmd_cli_opts(&k.kind) {
                if self.send(&cmd, out) {
                    self.opts_asked.insert(k.kind.clone());
                }
            }
        }
    }

    // ------------------------------------------------------------ 追う会話

    /// 画面の枠に開いている会話（この PC の分・全部）を知らせる。追わない枠の会話（古いサーバー）も、控えは追い出さない（最後に受けた分を見せ続ける）。
    pub fn set_shown(&mut self, shown: Vec<String>) {
        self.shown = shown;
    }

    /// 画面が追ってほしい会話を 1 つに決める（変わった時だけサーバーへ言う・古いサーバーの形）。
    pub fn set_want(&mut self, want: Option<String>, out: &mut Vec<Effect>) {
        self.set_wants(want.into_iter().collect(), out);
    }

    /// 画面が追ってほしい会話の並び（最近フォーカスを当てた順）を決める。サーバーが `mwatch` を言えば全部（4 つまで）を `watchset` で、
    /// 言わなければ先頭の 1 つだけを `watch` で言う（集合が変わった時だけ・フォーカスの移りで並びが替わるだけなら言い直さない）。
    pub fn set_wants(&mut self, wants: Vec<String>, out: &mut Vec<Effect>) {
        self.wants = wants;
        self.sync_sugv(out);
        self.sync_watch(out);
    }

    /// 入力欄が見えているか（`sugv 1|0`・サーバーが caps `sug` を言う時だけ）を、変わった時だけ言う。
    /// 見えている＝この主の接続（ウィンドウが出ている間だけある）で、この PC の会話の枠が 1 つ以上開いている。見る会話は `watch`・`watchset` が言う。
    /// ウィンドウを隠した・最小化した時の `0` は `Bridge::set_hidden` が言う（`sug_v` を見る）。隠している間（`window_hidden`）はずっと 0。
    fn sync_sugv(&mut self, out: &mut Vec<Effect>) {
        let Some(caps) = &self.caps else { return };
        if !caps.can_sug() {
            return;
        }
        // 0＝見えていない・1＝見えている・2＝見えていて、候補が出ない訳（cli sgw）も読める（サーバーが sugw を言う時だけ）
        let want: u8 = if self.window_hidden || self.watch_set().is_empty() { 0 } else if caps.can_sug_why() { 2 } else { 1 };
        if self.sug_v == Some(want) {
            return; // 接続ごとに最初の 1 回は 0 も言う（サーバーの約束）・あとは変わった時だけ
        }
        if self.send(&proto::cmd_sugv_level(want), out) {
            self.sug_v = Some(want);
        }
    }

    fn sync_watch(&mut self, out: &mut Vec<Effect>) {
        let Some(caps) = &self.caps else { return };
        if !caps.can_conv() {
            return;
        }
        let multi = caps.can_mwatch();
        let want = self.watch_set();
        let changed = match &self.watch_sent {
            // 集合を言うサーバーは並びの違いだけでは言い直さない（残す会話はサーバーが始め直さない）
            Some(sent) if multi => sent.len() != want.len() || want.iter().any(|l| !sent.contains(l)),
            Some(sent) => *sent != want,
            None => !want.is_empty(),
        };
        if !changed {
            return;
        }
        let cmd = if multi { proto::cmd_watchset(&want) } else { proto::cmd_watch(want.first().map(String::as_str)) };
        let Ok(cmd) = cmd else { return }; // 形の違う番号は送らない
        if self.send(&cmd, out) {
            let prev = self.watch_sent.replace(want.clone()).unwrap_or_default();
            // 見始め（と外した会話）はサーバーが許可の問い・書きかけ・サイドバーの物を送り直す・止める＝前の問いのボタン・前の会話のサイドバーは出さない（スマホと同じ）。
            // 集合を言うサーバーの「残す会話」は始め直されない＝そのまま（古いサーバーは 1 つが替わるので全部）
            let moved = |lid: &str| !multi || prev.iter().any(|l| l == lid) != want.iter().any(|l| l == lid);
            for (lid, c) in self.convs.iter_mut() {
                if moved(lid) {
                    c.perm = None;
                    c.draft.clear();
                    c.reset_sug_and_why(); // 見始め・外した会話の候補は消す（会話の切り替え・見始めにサーバーが言い直す）
                    c.clear_side();
                    c.dirty = true;
                }
            }
            // 追わなくなった会話の番は捨てる（サーバーはもう送らない）
            self.epochs.keep(|l| want.iter().any(|w| w == l));
        }
    }

    // ------------------------------------------------------------ 打った訳・始めた訳

    /// `cfwdd` の訳（転送）: この PC の会話の転送の訳だけ帯に出す（送り先の題を入れる）。待ち状態は持たない（訳は送り元・送り先の番号つきで来る）。
    fn on_cfwdd(&mut self, from: &str, to: &str, word: &str, out: &mut Vec<Effect>) {
        if !self.owns(from) && !self.owns(to) {
            return;
        }
        let (text, ok) = words::cfwdd(word, self.session_title(to).unwrap_or(""), self.is_cli_say(to));
        out.push(band(text, ok));
    }

    fn on_csaid(&mut self, lid: &str, word: &str, head_text: Option<&str>, now: Instant, out: &mut Vec<Effect>) {
        let Some(w) = self.say_wait.remove(lid) else { return };
        // サーバーの預かり（caps srvq）: 作業中の文をサーバーが預かった＝送った側。仮の表示（送信中）は外し、一番下の「後で送る」のカードに出す
        if word == "queued" {
            if let Some(c) = self.convs.get_mut(lid) {
                if let Some(pid) = w.pend {
                    c.pending.retain(|p| p.id != pid);
                }
                c.dirty = true;
            }
            let (t, ok) = words::csaid(word, false, None);
            out.push(band(t, ok));
            self.dirty = true;
            return;
        }
        // CLI の会話（サーバー）は訳の語も言い方も別（`maybe`＝送ったが届いたか確かめきれない＝送った側）
        // later＝考え中の CLI の会話の文をサーバーが預かった（番の終わりに送る）＝送った側
        // この PC 版が預かっていた文（並んだ文・一言・区切り待ち）は、サーバーが受け取った語なら全部「送れた」
        let ours = matches!(w.kind, SayKind::Later(_) | SayKind::Follow(_) | SayKind::Now { .. } | SayKind::Held { .. });
        let accepted = if ours { TAKEN.contains(&word) } else { word == "ok" || word == "later" || (w.cli && word == "maybe") };
        // 考え中の裏の会話へ送った文は Claude Code が預かり、今の作業の区切りで読む（later）
        let qb = w.cli && self.cli_qb(lid);
        let note = |word: &str, empty: bool, head: Option<&str>| {
            if qb && word == "later" {
                (tr("words.cli_later").to_owned(), true)
            } else if w.cli {
                words::csaid_cli(word)
            } else {
                words::csaid(word, empty, head)
            }
        };
        // 打った後の訳: 並び・預かりへは戻さず（二重送信にしない）、字は入力欄へ
        if ours && AFTER_TYPING.contains(&word) {
            if let Some(c) = self.convs.get_mut(lid) {
                if let Some(pid) = w.pend {
                    c.pending.retain(|p| p.id != pid);
                }
                c.dirty = true;
            }
            let why = note(word, false, None).0;
            if let SayKind::Later(text) | SayKind::Follow(text) | SayKind::Now { text, .. } | SayKind::Held { text, .. } = w.kind {
                out.push(Effect::Restore { session: lid.to_owned(), text });
            }
            out.push(band(why, false));
            out.push(band(tr("pc.unsure_back").to_owned(), false));
            self.dirty = true;
            return;
        }
        // 並んだ文の「今すぐ送る」が断られた: 字を失わず元の番へ戻し、仮の泡も残さない。訳は帯に出す
        if let (SayKind::Now { text, index, paused }, false) = (&w.kind, accepted) {
            let busy = matches!(word, "running" | "busy");
            let why = if busy { tr("pc.ai_working").to_owned() } else { note(word, false, None).0 };
            if let Some(c) = self.convs.get_mut(lid) {
                if let Some(pid) = w.pend {
                    c.pending.retain(|p| p.id != pid);
                }
                c.requeue_at(*index, text.clone(), busy, *paused);
                c.probe_at = Some(now);
            }
            out.push(band(tf("pc.now_failed_back", &[("why", &(why).to_string())]), false));
            self.dirty = true;
            return;
        }
        // 預かった文の送りが断られた（印 b がまた外れた等）: 字を失わず預かりへ戻し、仮の泡も残さない（時間は預かり始めからの物を引き継ぐ）
        if let (SayKind::Held { text, since }, false) = (&w.kind, accepted) {
            if let Some(c) = self.convs.get_mut(lid) {
                if let Some(pid) = w.pend {
                    c.pending.retain(|p| p.id != pid);
                }
            }
            self.hold(lid, text.clone(), *since, Some(now + HELD_RETRY));
            let (why, _) = note(word, false, None);
            out.push(band(tf("pc.now_failed_wait", &[("why", &(why).to_string())]), false));
            return;
        }
        // 後で送る・断りの一言が断られた（考え中・別の送信の最中・しまった会話…）: サーバーが受け取った語（`TAKEN`）なら並びから外れたまま。
        // 打っていない語は字を失わず元の先頭へ戻し、仮の泡も残さない
        if !accepted && matches!(w.kind, SayKind::Later(_) | SayKind::Follow(_)) {
            let busy = matches!(word, "running" | "busy");
            if let Some(c) = self.convs.get_mut(lid) {
                if let Some(pid) = w.pend {
                    c.pending.retain(|p| p.id != pid);
                }
                c.requeue(&w.kind, busy, now);
                c.probe_at = Some(now);
            }
            let (kind_name, t) = match &w.kind {
                SayKind::Later(t) => (tr("pc.kind_later"), t),
                SayKind::Follow(t) => (tr("pc.kind_follow"), t),
                _ => ("", &String::new()),
            };
            if busy && word == "running" {
                out.push(band(tr("pc.still_thinking"), true));
            } else if busy {
                out.push(band(tf("pc.busy_kept", &[("text", &(head_text_of(t)).to_string()), ("kind_name", &(kind_name).to_string())]), true));
            } else {
                let (why, _) = note(word, false, None);
                out.push(band(tf("pc.refused_kept", &[("secs", &(PROBE_EVERY.as_secs()).to_string()), ("text", &(head_text_of(t)).to_string()), ("kind_name", &(kind_name).to_string()), ("why", &(why).to_string())]), false));
            }
            self.dirty = true;
            return;
        }
        let empty = matches!(w.kind, SayKind::User { empty: true });
        let (text, ok) = note(word, empty, head_text);
        // 預かっていた文は、サーバーが受け取った語なら送れた扱い（訳の字はサーバーの語のまま）
        let taken_other = ours && accepted && !ok;
        let ok = ok || taken_other;
        // アプリの会話の訳の表に無い語（maybe・copy）は、CLI の会話の言い方を使う（「送れませんでした」にしない）
        let text = if ours && !w.cli && matches!(word, "maybe" | "copy") { words::csaid_cli(word).0 } else { text };
        // 画面から打った文が断られた（送っていないと分かる語）＝入力欄へ戻す。仮の表示がもう無い（本物の塊が届いた）・
        // 送った／届いたか分からない語の時は戻さない
        let back: Option<String> = (!ok && !accepted && !SENT_OR_UNSURE.contains(&word) && matches!(w.kind, SayKind::User { empty: false }))
            .then(|| w.pend.and_then(|pid| self.convs.get(lid)?.pending.iter().find(|p| p.id == pid).map(|p| p.text.clone())))
            .flatten();
        // 画面の仮の表示（送信中）: サーバーが受けた＝本物の塊が届くまで残す・断られた＝訳をつけて「送れませんでした」にする。
        // CLI の会話（サーバーは Enter を送れた所で ok を返す）は断られたら仮の表示を消し、訳だけを帯に出す（断られた文の頭を添える）
        let mut cli_refused: Option<String> = None;
        if let Some(pid) = w.pend {
            if let Some(c) = self.convs.get_mut(lid) {
                if w.cli && !ok {
                    if let Some(i) = c.pending.iter().position(|p| p.id == pid) {
                        cli_refused = Some(c.pending.remove(i).text);
                        c.dirty = true;
                    }
                } else if let Some(p) = c.pending.iter_mut().find(|p| p.id == pid) {
                    p.state = if ok { PendState::Sent(now) } else { PendState::Failed(text.clone(), now) };
                    c.dirty = true;
                }
            }
        }
        match (&w.kind, ok) {
            _ if taken_other => out.push(band(text, true)),
            (SayKind::Later(t), false) => out.push(band(tf("pc.later_fail", &[("head", &(head_text_of(t)).to_string()), ("text", &(text).to_string())]), false)),
            (SayKind::Follow(t), false) => out.push(band(tf("pc.follow_fail", &[("head", &(head_text_of(t)).to_string()), ("text", &(text).to_string())]), false)),
            (SayKind::Later(_), true) => out.push(band(tr("pc.later_sent"), true)),
            (SayKind::Now { .. }, _) => out.push(band(tr("pc.now_sent"), true)),
            (SayKind::Follow(_), true) => out.push(band(tr("pc.follow_sent"), true)),
            _ if cli_refused.is_some() => out.push(band(tf("pc.refused_plain", &[("head", &(head_text_of(cli_refused.as_deref().unwrap_or(""))).to_string()), ("text", &(text).to_string())]), false)),
            _ => out.push(band(text, ok)),
        }
        if let Some(text) = back {
            out.push(Effect::Restore { session: lid.to_owned(), text });
        }
        if let (SayKind::Reply(cid), false) = (&w.kind, ok) {
            self.undo_card(lid, cid); // 断られたボタンは、もう一度押せる形に戻す
        }
        if ok && !matches!(w.kind, SayKind::User { empty: true }) {
            // 打てた＝AI は考え始める（cs が来るまでは忙しいと見る）。送ってから cs が来ていたら、その知らせの方が新しい
            if let Some(c) = self.convs.get_mut(lid).filter(|c| c.cs_count == w.cs_at) {
                c.optimistic_busy = Some(now);
                c.idle_since = None;
                c.state = Some(proto::ConvState::Busy);
                c.dirty = true;
            }
        }
        self.dirty = true;
    }

    fn on_newed(&mut self, kind: &str, lid: Option<String>, word: &str, now: Instant, out: &mut Vec<Effect>) {
        let Some(w) = self.new_wait.take() else { return };
        if w.kind != kind {
            self.new_wait = Some(w);
            return;
        }
        let (text, ok) = words::cli_newed(word);
        out.extend(keep_new(vec![band(text, ok)], w.from.as_deref(), &w.typed));
        if let (true, Some(lid)) = (ok, lid) {
            self.prov.push(Prov { lid: lid.clone(), title: head(&w.text, 30), kind: kind.to_owned(), at_ms: unix_ms(), at: now });
            // 引き継ぎで始めた会話には、元の会話の呼び名を付ける
            if let Some(a) = w.alias.as_deref() {
                if self.can_alias() {
                    if let Ok(cmd) = proto::cmd_alias(&lid, Some(a)) {
                        let _ = self.send(&cmd, out);
                        self.alias_asked.insert(lid.clone(), false);
                    }
                }
            }
            out.push(Effect::Select(lid));
        }
        self.dirty = true;
    }

    /// `cli mkdird` の訳: 頼んでいない物は読み捨てる。ok・exists（もう有った）は作った道を画面へ渡して選ばせる（候補の行はサーバーが `cli dirs` で送り直す）。
    fn on_mkdird(&mut self, result: &str, path: Option<String>, out: &mut Vec<Effect>) {
        if self.mkdir_wait.take().is_none() {
            return;
        }
        let (text, ok) = words::cli_mkdird(result);
        out.push(band(text.clone(), ok));
        out.push(Effect::Mkdir { ok, path: path.filter(|_| ok), text });
        self.dirty = true;
    }

    // ------------------------------------------------------------ 毎フレームの見回り

    /// 後で送るの送り出し・使用量の聞き直し・答え待ちの時間切れ。
    pub fn tick(&mut self, now: Instant, out: &mut Vec<Effect>) {
        // 答えが来ない打ちは諦める（帯に出す）
        let stale: Vec<String> =
            self.say_wait.iter().filter(|(_, w)| now.duration_since(w.at) > if w.cli { SAY_WAIT_CLI } else { SAY_WAIT }).map(|(l, _)| l.clone()).collect();
        for l in stale {
            let Some(w) = self.say_wait.remove(&l) else { continue };
            if let Some(c) = w.pend.and_then(|pid| self.convs.get_mut(&l).map(|c| (c, pid))) {
                if let Some(p) = c.0.pending.iter_mut().find(|p| p.id == c.1) {
                    p.state = PendState::Failed(tr("pc.no_reply_send").to_owned(), now);
                    c.0.dirty = true;
                }
            }
            // 預かっていた文は入力欄へ戻す（帯は下でまとめて）
            if !self.keep_unsure(&l, w.kind) {
                out.push(band(tr("pc.no_reply_send"), false));
            }
        }
        // 仮の表示の掃除: 受けたのに本物が届かないまま 60 秒・断られたまま 10 分で外す
        for c in self.convs.values_mut() {
            let n = c.pending.len();
            c.pending.retain(|p| match &p.state {
                PendState::Sending => true,
                PendState::Sent(t) => now.duration_since(*t) <= PEND_SENT_KEEP,
                PendState::Failed(_, t) => now.duration_since(*t) <= PEND_FAILED_KEEP,
            });
            if c.pending.len() != n {
                c.dirty = true;
                self.dirty = true;
            }
            // 「もっと前を読む」の返事が来ないまま MORE_WAIT＝待つのをやめる（頭の行に訳・押し直せる）
            if c.more_expire(now) {
                c.dirty = true;
                self.dirty = true;
            }
        }
        let stale: Vec<String> = self.front_wait.iter().filter(|(_, t)| now.duration_since(**t) > SAY_WAIT).map(|(l, _)| l.clone()).collect();
        for l in stale {
            self.front_wait.remove(&l);
            out.push(band(tr("pc.no_reply_front"), false));
        }
        let stale: Vec<String> = self.topen_wait.iter().filter(|(_, t)| now.duration_since(**t) > SAY_WAIT).map(|(l, _)| l.clone()).collect();
        for l in stale {
            self.topen_wait.remove(&l);
            out.push(band(tr("pc.no_reply_term"), false));
        }
        if self.new_wait.as_ref().is_some_and(|w| now.duration_since(w.at) > SAY_WAIT) {
            let w = self.new_wait.take().expect("上で見た");
            out.extend(keep_new(vec![band(tr("pc.no_reply_new"), false)], w.from.as_deref(), &w.typed));
        }
        // 切断・つなぎ直し・時間切れで待ちをやめた文と新しい会話を戻す
        if !self.unsent.is_empty() {
            for (session, text) in std::mem::take(&mut self.unsent) {
                out.push(Effect::Restore { session, text });
            }
            out.push(band(tr("pc.unsure_back"), false));
        }
        if let Some(w) = self.lost_new.take().filter(|w| !w.typed.trim().is_empty()) {
            out.extend(keep_new(vec![band(tr("pc.unsure_new"), false)], w.from.as_deref(), &w.typed));
        }
        if self.mkdir_wait.is_some_and(|at| now.duration_since(at) > SAY_WAIT) {
            self.mkdir_wait = None;
            let text = tr("pc.no_reply_mkdir").to_owned();
            out.push(band(text.clone(), false));
            out.push(Effect::Mkdir { ok: false, path: None, text });
        }
        // 始めた会話が一覧に出ないまま長くたった＝仮の行を消して知らせる（始まらなかったかもしれない）
        let mut lost: Vec<String> = Vec::new();
        self.prov.retain(|p| {
            let keep = now.duration_since(p.at) <= PROV_KEEP;
            if !keep {
                lost.push(p.title.clone());
            }
            keep
        });
        if !lost.is_empty() {
            self.dirty = true;
            out.push(band(tf("pc.start_lost", &[("names", &(lost.join(tr("pc.names_sep"))).to_string())]), false));
        }
        // 預かった文が、印 b が付かないまま長くたった＝預かりをやめて入力欄へ戻す
        let expired: Vec<String> = self.convs.iter().filter(|(_, c)| c.held.as_ref().is_some_and(|h| now.duration_since(h.since) >= HELD_MAX)).map(|(l, _)| l.clone()).collect();
        for lid in expired {
            if let Some(h) = self.convs.get_mut(&lid).and_then(|c| c.held.take()) {
                out.push(Effect::Restore { session: lid.clone(), text: h.text });
                out.push(band(tr("pc.still_working"), false));
                self.conv_entry(&lid).dirty = true;
                self.dirty = true;
            }
        }
        if self.caps.is_none() || self.conn != Conn::Up {
            return;
        }
        // サーバーが cs を言わないまま 8 秒たったら止まったと見る（見ていない会話は cs が来ない＝止まったかは一覧の「静か」で見る）
        let lids: Vec<String> = self.convs.keys().cloned().collect();
        for lid in &lids {
            let watched = self.watching(lid);
            let c = self.convs.get_mut(lid).expect("キー");
            if c.optimistic_busy.is_some_and(|t| now.duration_since(t) > OPTIMISTIC_BUSY) {
                c.optimistic_busy = None;
                if watched {
                    c.state = Some(proto::ConvState::Idle);
                    c.idle_since = Some(now);
                }
                c.dirty = true;
            }
        }
        // 止まって落ち着いた会話へ、断った一言→後で送るの順に 1 つずつ送る
        let can_say = self.caps.as_ref().is_some_and(|c| c.can_say());
        // 預かった文: 印 b が付いたらすぐ送る（サーバーが断ったら預かりへ戻す＝`on_csaid`）
        if can_say {
            for lid in &lids {
                if self.say_wait.contains_key(lid) || !self.is_cli_say(lid) {
                    continue;
                }
                let Some(h) = self.convs.get(lid).and_then(|c| c.held.clone()) else { continue };
                if h.not_before.is_some_and(|t| now < t) {
                    continue;
                }
                match self.csay_line(lid, &h.text) {
                    Ok(cmd) => {
                        if !self.send(&cmd, out) {
                            continue;
                        }
                        self.conv_entry(lid).held = None;
                        let pend = self.add_pending(lid, &h.text);
                        self.say_wait.insert(lid.clone(), SayWait { kind: SayKind::Held { text: h.text, since: h.since }, at: now, cs_at: self.cs_count(lid), pend: Some(pend), cli: true });
                    }
                    Err(_) => {
                        // サーバーが断る形の文（預かった後で一覧が変わった等）: 預かりをやめて欄へ戻す
                        self.conv_entry(lid).held = None;
                        out.push(Effect::Restore { session: lid.clone(), text: h.text });
                        out.push(band(tr("pc.held_unsendable"), false));
                    }
                }
                self.conv_entry(lid).dirty = true;
                self.dirty = true;
            }
        }
        if can_say {
            for lid in &lids {
                if self.say_wait.contains_key(lid) {
                    continue;
                }
                let watched = self.watching(lid);
                // 見ていない会話は cs（考え中の知らせ）が来ない。一覧が「1 分動いていない」と言う間は、止まったと見て試す（間をあけて）
                let quiet = self.sessions.iter().find(|s| s.lid == *lid).is_some_and(|s| !s.recent);
                let c = self.convs.get_mut(lid).expect("キー");
                let settled = c.state == Some(proto::ConvState::Idle) && c.idle_since.is_some_and(|t| now.duration_since(t) >= LATER_SETTLE);
                let probe = !settled && !watched && quiet && c.state != Some(proto::ConvState::Idle) && c.probe_at.is_none_or(|t| now.duration_since(t) >= PROBE_EVERY);
                if !(settled || probe) || (c.follow.is_empty() && !c.queue_ready()) {
                    continue;
                }
                // 考え中以外の理由で断られた直後は、輪にならないよう間をあける
                if c.later_hold.is_some_and(|t| now.duration_since(t) < PROBE_EVERY) {
                    continue;
                }
                if probe {
                    c.probe_at = Some(now);
                }
                let (text, kind) = if !c.follow.is_empty() {
                    let t = c.follow.remove(0);
                    (t.clone(), SayKind::Follow(t))
                } else {
                    let t = c.queue_take(0).0;
                    (t.clone(), SayKind::Later(t))
                };
                c.dirty = true;
                match self.csay_line(lid, &text) {
                    Ok(cmd) if self.send(&cmd, out) => {
                        let pend = self.add_pending(lid, &text);
                        self.say_wait.insert(lid.clone(), SayWait { kind, at: now, cs_at: self.cs_count(lid), pend: Some(pend), cli: self.is_cli_say(lid) });
                    }
                    _ => {
                        out.push(band(tf("pc.later_fail_plain", &[("head", &(head_text_of(&text)).to_string())]), false));
                        out.push(Effect::Restore { session: lid.clone(), text });
                    }
                }
                self.dirty = true;
            }
        }
        // 「/」の一覧: 見ている会話について頼む。Claude のアプリの会話は見始めに 1 回。CLI の会話（サーバーが `slash2` を言う）は、サーバーがまだ一覧を知らない間は
        // 空（`- -`）で返る＝一覧が来るまで間をあけて頼み直す（Antigravity のアプリの会話はサーバーが断る＝頼まない・Codex のアプリは `slash3` のサーバーだけ）
        for lid in self.watch_set() {
            let kind = self.slash_kind(&lid);
            let can = self.caps.as_ref().is_some_and(|c| match kind {
                SlashKind::ClaudeApp => c.can_slash(),
                SlashKind::Cli => c.can_slash2(),
                SlashKind::CliSay => c.can_cli_say2() && c.can_slash(),
                SlashKind::CodexApp => c.can_slash3(),
                SlashKind::None => false,
            });
            let Some(c) = self.convs.get(&lid).filter(|_| can) else { continue };
            let due = match kind {
                SlashKind::ClaudeApp => !c.slash_asked,
                SlashKind::Cli | SlashKind::CliSay | SlashKind::CodexApp => {
                    !c.slash_listed() && c.slash_at.is_none_or(|t| now.duration_since(t) >= slash_retry(c.slash_tries))
                }
                SlashKind::None => false,
            };
            if !due {
                continue;
            }
            if let Ok(cmd) = proto::cmd_slash(Some(&lid), None) {
                if self.send(&cmd, out) {
                    if let Some(c) = self.convs.get_mut(&lid) {
                        c.slash_asked = true;
                        c.slash_at = Some(now);
                        c.slash_tries += 1;
                    }
                }
            }
        }
        self.obj_tick(now, out);
        if self.caps.as_ref().is_some_and(|c| c.can_usage()) && self.usage_asked.is_none_or(|t| now.duration_since(t) >= USAGE_EVERY) {
            self.usage_asked = Some(now);
            self.send(proto::CMD_USAGE2, out);
        }
    }

    // ------------------------------------------------------------ 画面の形を作る

    /// 印 b が外れている間に打った文を預かる（会話ごとに 1 つ・流れに薄く出す）。
    pub(crate) fn hold(&mut self, lid: &str, text: String, since: Instant, not_before: Option<Instant>) {
        self.pend_seq += 1;
        let id = self.pend_seq;
        let c = self.conv_entry(lid);
        c.held = Some(Held { text, id, since, at_ms: unix_ms(), not_before });
        c.dirty = true;
        self.dirty = true;
    }

    /// 画面が何も受けなくても、この時間の後にもう一度見回してほしい（後で送る・答えの時間切れ・つなぎ直しの表示・使用量の聞き直し）。
    pub fn wake_after(&self, now: Instant) -> Option<Duration> {
        let busy = !self.say_wait.is_empty()
            || !self.front_wait.is_empty()
            || !self.topen_wait.is_empty()
            || self.new_wait.is_some()
            || self.mkdir_wait.is_some()
            || !self.prov.is_empty()
            || self.obj_busy()
            || self.convs.values().any(|c| c.queue_ready() || !c.follow.is_empty() || c.held.is_some() || c.optimistic_busy.is_some());
        let mut d = busy.then_some(Duration::from_secs(1));
        // CLI の会話の「/」の一覧がまだ空（サーバーが知らない間）: 頼み直す間を見回る
        if self.conn == Conn::Up
            && self.caps.as_ref().is_some_and(|c| c.can_slash2() || c.can_cli_say2() || c.can_slash3())
            && self
                .watch_set()
                .iter()
                .any(|l| matches!(self.slash_kind(l), SlashKind::Cli | SlashKind::CliSay | SlashKind::CodexApp) && self.convs.get(l).is_some_and(|c| !c.slash_listed()))
        {
            d = Some(d.map_or(Duration::from_secs(5), |x| x.min(Duration::from_secs(5))));
        }
        if let Conn::Starting(t) = self.conn {
            let left = STARTING_FOR.saturating_sub(now.duration_since(t)) + Duration::from_millis(50);
            d = Some(d.map_or(left, |x| x.min(left)));
        }
        if self.conn == Conn::Up && self.caps.as_ref().is_some_and(|c| c.can_usage()) {
            let left = self.usage_asked.map_or(Duration::ZERO, |t| USAGE_EVERY.saturating_sub(now.duration_since(t))) + Duration::from_millis(50);
            d = Some(d.map_or(left, |x| x.min(left)));
        }
        d
    }

    pub fn pc_link(&self, now: Instant) -> PcLink {
        match self.conn {
            Conn::Starting(t) if now.duration_since(t) < STARTING_FOR => PcLink::Connecting,
            Conn::Starting(_) | Conn::Down => PcLink::Down(words::down(State::Down)),
            Conn::Up if self.caps.is_none() => PcLink::Connecting,
            Conn::Up if self.login_expired => PcLink::LoginExpired,
            Conn::Up => PcLink::Connected,
            Conn::BadPin => PcLink::Down(words::down(State::BadPin)),
            Conn::BadKey => PcLink::Down(words::down(State::BadKey)),
            Conn::BadTime => PcLink::Down(words::down(State::BadTime)),
        }
    }

    pub fn pc(&self, now: Instant) -> m::Pc {
        m::Pc { id: self.id.clone(), name: self.display_name().to_owned(), link: self.pc_link(now) }
    }

    /// 返事の要るカードがある会話のカードの番号（会話の番号 → カード）。
    fn reply_for(&self, lid: &str) -> Option<&Rep> {
        self.replies
            .values()
            .filter(|x| matches!(&x.conv, Some(proto::ReplyConv::Lid(l)) if l == lid))
            .filter(|x| self.live_ids.as_ref().is_none_or(|ids| ids.contains(&x.r.id)))
            .filter(|x| x.r.needs_answer() || !x.r.options.is_empty())
            .max_by_key(|x| x.r.id)
    }

    pub(super) fn session_state(&self, s: &proto::Session) -> SessionState {
        let conv = self.convs.get(&s.lid);
        if conv.is_some_and(|c| c.perm.is_some()) || s.rid.is_some() || s.asks() {
            return SessionState::Waiting;
        }
        if let Some(c) = conv {
            match c.state {
                Some(proto::ConvState::Busy) => return SessionState::Working,
                Some(proto::ConvState::Bad) => return SessionState::Failed,
                Some(proto::ConvState::Gone) => return SessionState::Stopped,
                _ => {}
            }
            if c.draft.starts_with('⚠') {
                return SessionState::Failed;
            }
            if c.state == Some(proto::ConvState::Idle) {
                return SessionState::Done;
            }
        }
        if s.recent { SessionState::Working } else { SessionState::Done }
    }

    fn preview(&self, s: &proto::Session) -> String {
        if let Some(c) = self.convs.get(&s.lid) {
            if let Some((_, t)) = &c.perm {
                let (tool, body) = proto::perm_parts(t);
                return head(&tf("pc.ask_run", &[("tool", &(tool).to_string()), ("body", &(body).to_string())]), 60);
            }
            if !c.draft.is_empty() && c.state == Some(proto::ConvState::Busy) {
                return preview_head(&c.draft);
            }
        }
        if let Some(r) = self.reply_for(&s.lid) {
            let q = if r.r.question.is_empty() { &r.r.summary } else { &r.r.question };
            if !q.is_empty() {
                return preview_head(q);
            }
        }
        if let Some(c) = self.convs.get(&s.lid) {
            if let Some(b) = c.blocks.iter().rev().find(|b| b.kind == proto::BlockKind::Assistant) {
                return preview_head(&b.text);
            }
        }
        String::new()
    }

    pub fn model_sessions(&self) -> Vec<m::Session> {
        let mut v: Vec<m::Session> = self
            .sessions
            .iter()
            .map(|s| m::Session {
                id: s.lid.clone(),
                pc_id: self.id.clone(),
                title: s.title.clone(),
                ai: ai_of_src(&s.src),
                state: self.session_state(s),
                preview: self.preview(s),
                last_ms: s.last as i64,
                model: None,
                effort: None,
                starred: s.starred,
                online: self.online_of(s),
                presence: self.presence_for(s),
                keepalive: self.keepalive_for(s),
                alias: self.alias_of(&s.lid).map(str::to_owned),
                can_alias: self.can_alias(),
                meta: self.metas.get(&s.lid).map(|x| m::SessionMeta { cwd: x.cwd.clone(), created_ms: x.created.map(|c| c as i64), branch: x.branch.clone() }),
            })
            .collect();
        for p in &self.prov {
            v.push(m::Session {
                id: p.lid.clone(),
                pc_id: self.id.clone(),
                title: p.title.clone(),
                ai: ai_of_kind(&p.kind),
                state: SessionState::Working,
                preview: tr("pc.starting_dots").to_owned(),
                last_ms: p.at_ms,
                model: None,
                effort: None,
                starred: false,
                online: true, // 始めている最中の会話（サーバーの一覧にはまだ無い）
                presence: m::Presence::default(),
                keepalive: m::KeepAlive::Unavailable,
                alias: None,
                can_alias: false,
                meta: None,
            });
        }
        v
    }

    pub fn cs_count(&self, lid: &str) -> u32 {
        self.convs.get(lid).map(|c| c.cs_count).unwrap_or(0)
    }

    pub fn session_title(&self, lid: &str) -> Option<&str> {
        self.sessions.iter().find(|s| s.lid == lid).map(|s| s.title.as_str()).or_else(|| self.prov.iter().find(|p| p.lid == lid).map(|p| p.title.as_str()))
    }

    /// 転送（caps `xfwd`）を受けられる会話の id。サーバーが `xfwd` を言わない・つながっていない時は None（右クリックに「転送」を出さない）。
    /// サーバーが `can` で `send` を言う会話だけ（一覧にある会話の中で）。`can` が来ていない会話・`send` の無い会話は入らない。
    pub fn fwd_targets(&self) -> Option<HashSet<String>> {
        if !self.is_up() || !self.caps.as_ref().is_some_and(|c| c.can_xfwd()) {
            return None;
        }
        Some(self.sessions.iter().filter(|s| self.can.get(&s.lid).is_some_and(|c| c.send)).map(|s| s.lid.clone()).collect())
    }

    pub fn owns(&self, lid: &str) -> bool {
        self.sessions.iter().any(|s| s.lid == lid) || self.prov.iter().any(|p| p.lid == lid) || self.convs.contains_key(lid)
    }

    /// カード 1 枚の `can` を覚える（同じ物なら何もしない）。数は一覧の上限（`proto::CAN_MAX`）まで: 満杯の時、新しいカードは、一覧に無いカードの分を 1 つ空けられた時だけ覚える
    /// （一覧から一時的に外れたカードの `can` は、サーバーが言い直さないので急には捨てない）。
    fn put_can(&mut self, lid: String, can: proto::CliCan) {
        if self.can.get(&lid) == Some(&can) {
            return;
        }
        if !self.can.contains_key(&lid) && self.can.len() >= proto::CAN_MAX {
            let Some(old) = self.can.keys().find(|l| !self.sessions.iter().any(|s| &s.lid == *l)).cloned() else { return };
            self.can.remove(&old);
        }
        if let Some(c) = self.convs.get_mut(&lid) {
            c.dirty = true; // 「/」の一覧・許可のカード・ボタンが変わる
        }
        self.can.insert(lid.clone(), can);
        // 印 `b` が先に来ていて `can` が後から来たカードも、「一度でも送れた」に数える（一覧が次に来るまで待たない）
        if self.sessions.iter().any(|s| s.lid == lid && s.ro && s.say && self.cli_kind(s)) {
            self.cli_b_seen.insert(lid);
        }
        self.dirty = true;
    }

    /// カードの `can` で許すか。**`can` が来ていないカード（古いサーバー・まだ来ていない）は許す＝今まで通り印と担当だけで決める**・来ているカードは、その語が真の時だけ許す（`can` に無い語は偽）。
    /// 呼ぶ側は印で決めた結果と `&&` で重ねる＝印と食い違えば厳しい方（両方真の時だけ真）。
    pub fn can_allows(&self, lid: &str, word: impl Fn(&proto::CliCan) -> bool) -> bool {
        self.can.get(lid).is_none_or(word)
    }

    /// 一覧の印 `o`・`b` を持つ CLI の会話の「送れる種類」か。担当が claude で、`can` が来ているカードは `send` も要る（印と食い違えば厳しい方＝スマホの `Conv.markCliSay` と同じ AND）・
    /// 来ていないカードは今まで通り担当が claude だけ。
    fn cli_kind(&self, s: &proto::Session) -> bool {
        s.src == "claude" && self.can_allows(&s.lid, |c| c.send)
    }

    /// Claude のアプリの会話か（エージェント＝CLI・読むだけでない Claude の会話・`can` が来ていれば `send` も要る）。担当の区別は残す（どちらの命令を送るかを決める）。
    pub fn is_claude_app(&self, lid: &str) -> bool {
        self.sessions.iter().find(|s| s.lid == lid).is_some_and(|s| !s.agent && !s.ro && s.src == "claude") && self.can_allows(lid, |c| c.send)
    }

    /// 送れる Codex のアプリの会話か（サーバーが印 o を外した Codex のカード・エージェントでない・`can` が来ていれば `send` も要る）。
    pub fn is_codex_app(&self, lid: &str) -> bool {
        self.sessions.iter().find(|s| s.lid == lid).is_some_and(|s| !s.agent && !s.ro && s.src == "codex") && self.can_allows(lid, |c| c.send)
    }

    /// サーバーが「/」の一覧を返す会話の種類。Claude のアプリの会話（caps `slash`）と、CLI の会話＝Claude・Codex・Antigravity の CLI（caps `slash2`・印 l と、始めた直後の仮の行）。
    /// 送れる Codex のアプリの会話は caps `slash3`（サーバー）。Antigravity のアプリの会話・読むだけの会話はサーバーが断る＝None。
    /// `can` が来ているカードは、`slash` が無ければ（印が何でも）None。ClaudeApp と CodexApp の区別（どちらの命令を送るか）は担当で残す。
    pub fn slash_kind(&self, lid: &str) -> SlashKind {
        match self.slash_kind_by_marks(lid) {
            SlashKind::None => SlashKind::None,
            k if self.can_allows(lid, |c| c.slash) => k,
            _ => SlashKind::None,
        }
    }

    fn slash_kind_by_marks(&self, lid: &str) -> SlashKind {
        if self.is_claude_app(lid) {
            SlashKind::ClaudeApp
        } else if self.is_live(lid) {
            SlashKind::Cli
        } else if self.cli_say_shown2(lid) && self.caps.as_ref().is_some_and(|c| c.can_slash()) {
            // 印 b が今付いている会話だけでなく、この接続で一度でも付いて今は外れている会話（作業中）も＝一覧を頼む・出す
            SlashKind::CliSay
        } else if self.is_codex_app(lid) && self.caps.as_ref().is_some_and(|c| c.can_slash3()) {
            SlashKind::CodexApp
        } else {
            SlashKind::None
        }
    }

    /// 印 `b` の CLI の会話で、サーバーが以前の `clisay2` も言う（📎 と「/」を出してよい）か。
    pub fn is_cli_say2(&self, lid: &str) -> bool {
        self.is_cli_say(lid) && self.caps.as_ref().is_some_and(|c| c.can_cli_say2())
    }

    /// 印 `b` の CLI の会話へ送れない文か。`clisay2` を言うサーバーは以前の検査（一覧にある「/名前」・「添付: 」の行は通す）・言わないサーバーは今まで通り。
    pub fn cli_say_bad(&self, lid: &str, text: &str) -> bool {
        // 改行は止めない（各行の頭の / @ ! # は今まで通り止める・「/名前」は一覧にある時だけ 1 行目に通す）
        // 改行を保ったまま打つ＝各行の頭の止めは 1 行目だけ（`clisaynl` だけのサーバーは全部の行）
        if self.caps.as_ref().is_some_and(|c| c.can_cli_say_nl()) {
            let nl2 = self.caps.as_ref().is_some_and(|c| c.can_cli_say_nl2());
            let check = |t: &str, l: Option<&dyn Fn(&str) -> bool>| if nl2 { proto::cli_say_unsafe_nl2(t, l) } else { proto::cli_say_unsafe_nl(t, l) };
            if self.cli_say_shown2(lid) {
                let items = self.convs.get(lid).and_then(|c| c.slash.as_ref()).map(|(_, v)| v.as_slice()).unwrap_or(&[]);
                let can_slash = self.caps.as_ref().is_some_and(|c| c.can_slash());
                let listed = |n: &str| can_slash && items.iter().any(|i| i.name == n && i.kind != 'b');
                return check(text, Some(&listed));
            }
            return check(text, None);
        }
        if self.cli_say_shown2(lid) {
            let items = self.convs.get(lid).and_then(|c| c.slash.as_ref()).map(|(_, v)| v.as_slice()).unwrap_or(&[]);
            let can_slash = self.caps.as_ref().is_some_and(|c| c.can_slash());
            proto::cli_say_unsafe2(text, |n| can_slash && items.iter().any(|i| i.name == n && i.kind != 'b'))
        } else {
            proto::cli_say_unsafe(text)
        }
    }

    /// CLI の会話（一覧の印 `o`・担当 `claude` のカード＝バックグラウンドの会話）で、今送れる会話か（印 `b`＝待機中・サーバーが `clisay` を言い `clisay 1` を言った接続だけに付く）。
    /// 印 `o` だけ（考え中・答え待ち・済んだ会話）は閲覧のみのまま＝入力欄を出さない。言わないサーバーは今まで通り閲覧のみ。
    pub fn is_cli_say(&self, lid: &str) -> bool {
        self.caps.as_ref().is_some_and(|c| c.can_cli_say()) && self.sessions.iter().find(|s| s.lid == lid).is_some_and(|s| s.ro && (s.say || self.cli_qb(&s.lid)) && self.cli_kind(s))
    }

    /// サーバーが考え中でも送ってよいと言う裏の会話（サーバー・caps `cliqb`）か。印 `b` が今無い（考え中・答え待ち・止まっている）Claude の CLI の会話で、
    /// この接続で一度は印 `b` が付いた・または `can` が `send` をはっきり言っている会話だけ（`can` が `send` を言わない＝裏でない CLI の会話は対象外）。
    /// 送った文は Claude Code が預かって今の作業の区切りで読む（訳は `csaid later`）＝PC 版では預からず、サーバーへすぐ送る。
    pub fn cli_qb(&self, lid: &str) -> bool {
        self.caps.as_ref().is_some_and(|c| c.can_cli_qb())
            && self.sessions.iter().find(|s| s.lid == lid).is_some_and(|s| s.ro && !s.say && s.src == "claude")
            && (self.cli_b_seen.contains(lid) || self.can.get(lid).is_some_and(|c| c.send))
    }

    /// サーバーが CLI の会話へ送れると言っているのに、今は送れない CLI の会話（印 `o` だけで `b` が無い＝考え中・答え待ち・済んだ会話）か。入力欄を出さない。
    /// 状態の訳なので `can` は見ない（担当が claude のカードで決める＝裏でない CLI の会話の訳「この会話には今は送れません…」が今のまま出る）。
    /// ただしこの接続で一度でも印 `b` が付いた会話は、外れても入力欄を出し続ける（`cli_say_shown`）＝ここでは対象にしない。
    pub fn cli_read_only(&self, lid: &str) -> bool {
        self.caps.as_ref().is_some_and(|c| c.can_cli_say()) && !self.cli_b_seen.contains(lid) && !self.cli_qb(lid) && self.sessions.iter().find(|s| s.lid == lid).is_some_and(|s| s.ro && !s.say && s.src == "claude")
    }

    /// 入力欄（と 📎・「/」）を出す CLI の会話か。今印 `b` が付いている会話と、この接続で一度でも付いて今は外れている会話（道具の実行待ちの途中など）。
    /// 今送れるかは `is_cli_say`（外れている間に打った文は預かる＝`Held`）。
    /// 預かりのカード（一度でも印 `b` が付いて今は外れている）は `can` の `send` を見ない＝今まで通り預かる（`send` で止めると入力欄が出たり消えたりする・サーバーは預かり中も `send` を付けたままにする約束）。
    pub fn cli_say_shown(&self, lid: &str) -> bool {
        self.is_cli_say(lid)
            || (self.caps.as_ref().is_some_and(|c| c.can_cli_say()) && self.cli_b_seen.contains(lid) && self.sessions.iter().find(|s| s.lid == lid).is_some_and(|s| s.ro && s.src == "claude"))
    }

    /// `cli_say_shown` で、サーバーが以前の `clisay2` も言う（📎 と「/」を出してよい）か。
    pub fn cli_say_shown2(&self, lid: &str) -> bool {
        self.cli_say_shown(lid) && self.caps.as_ref().is_some_and(|c| c.can_cli_say2())
    }

    /// 入力欄は出ているが今は印 `b` が無い CLI の会話か（打った文はサーバーへ送らず預かる）。
    pub fn cli_held_target(&self, lid: &str) -> bool {
        self.cli_say_shown(lid) && !self.is_cli_say(lid)
    }

    /// `csay` の行。CLI の会話へは `b`（送れた後に前の会話へ戻す）を付けない（今の `csay <番号> <文>` のまま）。
    /// CLI の会話へは、サーバーが断る文（改行・各行の頭の `/` `@` `!` `#`・DEL・C1）を作らない（`Control`）。
    pub(crate) fn csay_line(&self, lid: &str, text: &str) -> Result<String, proto::CmdError> {
        let cli = self.is_cli_say(lid);
        if cli && self.cli_say_bad(lid, text) {
            return Err(proto::CmdError::Control);
        }
        proto::cmd_csay(lid, text, !cli)
    }

    /// 送ると PC の画面で一瞬前に出る会話か（アプリの会話＝エージェントでも読むだけでもない）。CLI の会話（印 a）は子の標準入力へ送る＝前に出ない。
    pub fn front_on_send(&self, lid: &str) -> bool {
        self.sessions.iter().find(|s| s.lid == lid).is_some_and(|s| !s.agent && !s.ro)
    }

    /// 送った発言の仮の表示を足す（番を返す）。
    pub fn add_pending(&mut self, lid: &str, text: &str) -> u64 {
        self.pend_seq += 1;
        let id = self.pend_seq;
        let slow = self.is_cli_say(lid);
        let c = self.conv_entry(lid);
        let last_seq = c.blocks.iter().map(|b| b.seq).max().unwrap_or(0);
        c.pending.push(Pending { id, text: text.to_owned(), at_ms: unix_ms(), last_seq, state: PendState::Sending, slow });
        c.dirty = true;
        self.dirty = true;
        id
    }

    /// CLI の会話か（「止める」「/」のボタンを出せる）。一覧の印 `l` だけで決める（`a` の有無は見ない＝Antigravity のアプリの許可待ちの間だけ付く `a`＋`l` に左右されない）。
    pub fn is_live(&self, lid: &str) -> bool {
        self.sessions.iter().find(|s| s.lid == lid).is_some_and(|s| s.live) || self.prov.iter().any(|p| p.lid == lid)
    }

    /// 会話の中身を画面の形にする（キャッシュを作り直す）。
    pub fn detail(&self, lid: &str, now_ms: i64) -> Option<m::SessionDetail> {
        let c = self.convs.get(lid)?;
        if c.cur_unloaded() {
            return None;
        }
        let mut cv = conv::convert_with(&c.blocks, &|b| c.mid.contains(&(b.seq as i64)));
        if !c.older.is_empty() {
            // 「もっと前を読む」で読んだ前の方を頭へ（右のサイドバーのファイル・ターミナルには数えない）
            let mut oc = conv::convert_with(&c.older, &|b| c.mid.contains(&older_raw(b.seq)));
            cv.mid_turn.extend(oc.mid_turn.drain());
            oc.blocks.append(&mut cv.blocks);
            cv.blocks = oc.blocks;
        }
        // 物の塊（画像・成果物）はサーバーの通し番号の順に混ぜる
        objs::merge_objs(&mut cv.blocks, c.obj_blocks());
        // 答え済みのカードは、出した時の最後の塊の後ろへ
        for d in &c.done_cards {
            let at = cv.blocks.iter().position(|b| b.seq == d.anchor && !matches!(b.kind, m::BlockKind::DiffCard { .. }));
            let mut idx = at.map(|i| i + 1).unwrap_or(cv.blocks.len());
            if at.is_some() && cv.blocks.get(idx).is_some_and(|b| b.seq == (conv::SEQ_DIFF | d.anchor)) {
                idx += 1;
            }
            cv.blocks.insert(idx, d.block.clone());
        }
        // 今送った自分の発言（本物の塊が届くまでの仮の表示）
        for p in &c.pending {
            // CLI の会話はサーバーが ok を返した（Enter を送れた）後は普通の発言と同じ見た目（本物の塊が届けば入れ替わる）
            if p.slow && matches!(p.state, PendState::Sent(_)) {
                cv.blocks.push(m::Block { seq: conv::SEQ_PENDING | p.id, ms: p.at_ms, kind: m::BlockKind::User(p.text.clone()) });
                continue;
            }
            let failed = if let PendState::Failed(why, _) = &p.state { Some(why.clone()) } else { None };
            cv.blocks.push(m::Block { seq: conv::SEQ_PENDING | p.id, ms: p.at_ms, kind: m::BlockKind::Sending { text: p.text.clone(), failed, slow: p.slow } });
        }
        // 印 b が外れている間に預かった文（サーバーへはまだ送っていない）
        if let Some(h) = &c.held {
            cv.blocks.push(m::Block { seq: conv::SEQ_PENDING | h.id, ms: h.at_ms, kind: m::BlockKind::Held(h.text.clone()) });
        }
        for b in self.pending_cards(lid, c, now_ms) {
            cv.blocks.push(b);
        }
        // 考え中・書きかけ・止まった訳
        let last_ms = cv.blocks.last().map(|b| b.ms).unwrap_or(0);
        if c.state == Some(proto::ConvState::Busy) {
            let text = if c.draft.is_empty() { tr("pc.thinking_dots").to_owned() } else { c.draft.clone() };
            cv.blocks.push(m::Block { seq: conv::SEQ_TAIL, ms: last_ms, kind: m::BlockKind::Thinking(text) });
        } else if c.draft.starts_with('⚠') {
            cv.blocks.push(m::Block { seq: conv::SEQ_TAIL | 1, ms: last_ms, kind: m::BlockKind::Assistant(c.draft.clone()) });
        }
        // 右のサイドバー: side を言うサーバーはサーバーが送る物（ターミナルは Bash の説明でなく命令と結果）・言わないサーバーは今までどおり
        let terminal = if self.side {
            c.terms.iter().map(|t| m::TermEntry { command: t.command.clone(), output: t.output.clone(), ms: t.ms as i64, ok: Some(t.ok) }).collect()
        } else {
            cv.terminal
        };
        let sug = self.sug_entries(lid, c);
        let sug_ai = c.sug_ai && !sug.is_empty();
        let sug_why = if sug.is_empty() { self.sug_why_of(lid, c) } else { None };
        Some(m::SessionDetail {
            blocks: cv.blocks,
            files: cv.files,
            docs: cv.docs,
            mid_turn: cv.mid_turn,
            terminal,
            context: c.ctx.as_ref().map(|x| m::ContextUsage { used: x.used, window: x.window, basis: x.basis }),
            tasks: c.todos.iter().map(|t| m::Task { text: t.text.clone(), state: task_state(t.state) }).collect(),
            handoffs: self.handoffs(lid),
            queued: c.queued.clone(),
            queued_paused: (0..c.queued.len()).map(|i| c.queue_paused(i)).collect(),
            srv_queued: self.srvq_items.get(lid).map(|v| v.iter().map(|x| srv_queued(x, now_ms, self.caps.as_ref().is_some_and(|c| c.can_clidlg()))).collect()).unwrap_or_default(),
            filling: c.state.is_none(),
            front_on_send: self.front_on_send(lid),
            slash: self.slash_entries(lid, c),
            sug,
            sug_ai,
            sug_why,
            more: self.more_view(lid, c),
            model_pick: self.model_pick(lid),
            cli_qb: self.cli_qb(lid),
        })
    }

    /// 入力欄の上に出す候補。サーバーが caps `sug` を言い、この会話の `can` が `sug` を言っていて、この会話を追っている時だけ
    /// （`can` が来ていない会話は出さない＝新しい機能なので「今まで通り」が無い）。会話ごとに別の物を返す。
    fn sug_entries(&self, lid: &str, c: &Conv) -> Vec<String> {
        let ok = self.caps.as_ref().is_some_and(|x| x.can_sug()) && self.can.get(lid).is_some_and(|x| x.sug) && self.watching(lid);
        match &c.sug {
            Some((_, items)) if ok => items.clone(),
            _ => Vec::new(),
        }
    }

    /// 入力欄の上に出す「候補が出ない訳」の文。サーバーが caps `sugw` を言い、この会話の `can` が `sug` を言っていて、この会話を追っている時だけ（候補と同じ条件）。
    fn sug_why_of(&self, lid: &str, c: &Conv) -> Option<String> {
        let ok = self.caps.as_ref().is_some_and(|x| x.can_sug_why()) && self.can.get(lid).is_some_and(|x| x.sug) && self.watching(lid);
        c.sug_why.as_ref().filter(|_| ok).and_then(|(_, w)| proto::sug_why_full(w))
    }

    /// 自分が文を送った会話の候補を消す（送ったら古い候補。サーバーの「消す」を待たない）。
    pub fn clear_sug_of(&mut self, lid: &str) {
        if let Some(c) = self.convs.get_mut(lid) {
            c.clear_sug();
            self.dirty = true;
        }
    }

    /// 流れの頭の「もっと前を読む」の様子（caps `cmore` のサーバーで、この会話を追っていて塊がある時だけ）。
    fn more_view(&self, lid: &str, c: &Conv) -> Option<m::MoreView> {
        if !self.caps.as_ref().is_some_and(|x| x.can_more()) || !self.epochs.has(lid) || c.oldest_seq().is_none() {
            return None;
        }
        let late = c.more.asked.is_some_and(|(_, at)| at.elapsed() >= MORE_WAIT);
        let busy = c.more.asked.is_some() && !late;
        let full = c.older.len() >= KEEP_OLDER;
        let word = if late { Some("timeout") } else if full { Some("full") } else { c.more.err.as_deref() };
        Some(m::MoreView { busy, top: c.more.top, err: word.map(more_why), can: !busy && !c.more.top && !full && word != Some("no") })
    }

    /// 入力欄の「/」の一覧（サーバーが言う物だけ）。None＝この会話では使えない・空＝まだ読み込み中。
    fn slash_entries(&self, lid: &str, c: &Conv) -> Option<Vec<m::SlashEntry>> {
        let caps = self.caps.as_ref()?;
        let items = c.slash.as_ref().map(|(_, v)| v.as_slice()).unwrap_or(&[]);
        match self.slash_kind(lid) {
            SlashKind::ClaudeApp if caps.can_slash() => {}
            // CLI の会話: サーバーが一覧を返した（空でない）時だけ出す（`- -`＝一覧が無い会話には出さない）
            SlashKind::Cli if caps.can_slash2() && !items.is_empty() => {}
            // 印 b の CLI の会話: 一覧がまだ届いていない間は空（＝画面に「取り込み中」を出す）・届いた一覧が本当に空の時だけ使えない
            SlashKind::CliSay if caps.can_cli_say2() && (c.slash.is_none() || !items.is_empty()) => {}
            SlashKind::CodexApp if caps.can_slash3() && !items.is_empty() => {}
            _ => return None,
        }
        Some(items.iter().map(|i| m::SlashEntry { name: i.name.clone(), head: i.head.clone(), keys: i.keys.clone(), builtin: i.kind == 'b' }).collect())
    }

    /// 答えを待っているカード（許可・計画・選択式・返事のボタン）。
    fn pending_cards(&self, lid: &str, c: &Conv, now_ms: i64) -> Vec<m::Block> {
        let mut out = Vec::new();
        // `can` が来ているカードは `perm` が無ければ許可・計画のカードを出さない（答えるボタンを出さない・サーバーの言うとおり）
        if let Some((rid, text)) = c.perm.as_ref().filter(|_| self.can_allows(lid, |x| x.perm)) {
            let (tool, body) = proto::perm_parts(text);
            let mut b = perm_block(rid, tool, body, None, self.plan_card_ok(lid));
            if let m::BlockKind::Permission(p) = &mut b.kind {
                p.session_allow_offered = c.perm_offers(rid, "allow_session");   // サーバーが「この会話の間は許可」を受ける問いだけ
            }
            out.push(b);
        }
        let title = self.session_title(lid).unwrap_or("");
        let mut seen_ids: Vec<u64> = Vec::new();
        let mut reps: Vec<&Rep> = self
            .replies
            .values()
            .filter(|x| matches!(&x.conv, Some(proto::ReplyConv::Lid(l)) if l == lid))
            .filter(|x| self.live_ids.as_ref().is_none_or(|ids| ids.contains(&x.r.id)))
            .collect();
        reps.sort_by_key(|x| x.r.id);
        for x in reps {
            let r = &x.r;
            seen_ids.push(r.id);
            let cid = format!("reply-{}", r.id);
            if r.options.is_empty() || c.answered.contains(&cid) || (r.at > 0 && now_ms - (r.at as i64) > 3 * 3_600_000) {
                continue;
            }
            let seq = conv::SEQ_REPLY | r.id;
            let ms = r.at as i64;
            let q = if r.question.is_empty() { r.summary.clone() } else { r.question.clone() };
            match r.kind {
                proto::ReplyKind::Ask => out.push(m::Block {
                    seq,
                    ms,
                    kind: m::BlockKind::Ask(m::AskCard {
                        id: cid,
                        questions: vec![ask_question(&r.title, &q, &r.options, x.other)],
                        answers: None,
                    }),
                }),
                _ => out.push(m::Block { seq, ms, kind: m::BlockKind::Reply(m::ReplyButtons { id: cid, question: q, options: r.options.clone(), sent: None }) }),
            }
        }
        // choices（フックが replies を書かない PC の古い形）: 会話の名前が合う 1 本にだけ
        if let Some(ch) = &self.choice {
            let cid = format!("choice-{}", ch.id);
            let unique = self.sessions.iter().filter(|s| s.title == ch.title).count() == 1;
            if !seen_ids.contains(&ch.id) && !c.answered.contains(&cid) && unique && title == ch.title && !self.replies.contains_key(&ch.id) {
                let seq = conv::SEQ_CHOICE | ch.id;
                let kind = if ch.kind.as_deref() == Some("ask") {
                    m::BlockKind::Ask(m::AskCard { id: cid, questions: vec![ask_question(&ch.title, &ch.question, &ch.options, false)], answers: None })
                } else {
                    m::BlockKind::Reply(m::ReplyButtons { id: cid, question: ch.question.clone(), options: ch.options.clone(), sent: None })
                };
                out.push(m::Block { seq, ms: ch.at as i64, kind });
            }
        }
        out
    }

    fn handoffs(&self, lid: &str) -> Vec<m::HandoffAction> {
        let mut out = Vec::new();
        if let Some(d) = &self.dirs {
            self.new_session_handoffs(d, lid, &mut out);
        }
        // 「PC で開く」（front）は会話のパネルがあれば出す（効かない会話はサーバーの訳が帯に出る）
        if self.caps.as_ref().is_some_and(|c| c.can_conv()) {
            out.push(m::HandoffAction::OpenOnPc { pc_id: self.id.clone() });
        }
        // 「ターミナルで開く」（topen）はサーバーが caps topen を言う時だけ（開けない会話はサーバーの訳が帯に出る）。`can` が来ているカードは `topen` も要る
        if self.caps.as_ref().is_some_and(|c| c.can_topen()) && self.can_allows(lid, |c| c.topen) {
            out.push(m::HandoffAction::OpenTerminal { pc_id: self.id.clone() });
        }
        out
    }

    fn new_session_handoffs(&self, d: &proto::CliDirs, lid: &str, out: &mut Vec<m::HandoffAction>) {
        // 「引き継いで新しい会話を始める」は会話 1 つにつき 1 個（どの PC・AI にするかは新しい会話の画面で選ぶ）。
        // 初めの AI は元の会話と同じ（CLI が使えなければ使える先頭の CLI）
        let from = self.sessions.iter().find(|s| s.lid == lid).map(|s| ai_of_src(&s.src));
        let usable: Vec<&proto::CliKind> = d.kinds.iter().filter(|k| k.auth != proto::CliAuth::NoLogin).collect();
        let Some(k) = usable.iter().find(|k| from.as_ref().is_some_and(|f| *f == ai_of_kind(&k.kind))).or(usable.first()) else { return };
        let ai = ai_of_kind(&k.kind);
        // 最初の値は、元の会話の今の状態（同じ AI へ渡す時だけ・別の AI は既定のまま＝新しい会話の画面で選ぶ）
        let same_ai = from.as_ref().is_some_and(|f| *f == ai);
        let (model, effort) = if same_ai { self.handoff_model(lid, &k.kind) } else { self.default_model(&k.kind) };
        let permission = if same_ai { self.handoff_perm(lid, &k.kind) } else { PermissionMode::AskEach };
        let folder = if same_ai { self.handoff_folder(lid) } else { String::new() };
        out.push(m::HandoffAction::NewSession(m::HandoffDraft {
            pc_id: self.id.clone(),
            ai: ai.clone(),
            folder,
            model,
            effort,
            permission,
            alias: self.alias_of(lid).map(str::to_owned),
            confirm_needed: from.as_ref().is_some_and(|f| *f != ai),
            blocked: None,
        }));
    }

    /// 引き継ぎの最初のモデル・強さ: 元の会話の今の値（`cm`）が、その種類の表（`cli opts`）にあればそれ（強さが表に無ければその型の既定の強さ）。今の値が無い・表に無い・表がまだ無い時は既定。
    fn handoff_model(&self, lid: &str, kind: &str) -> (Option<String>, Option<String>) {
        let Some((Some(cur), cur_effort)) = self.cm.cur_of(lid) else { return self.default_model(kind) };
        let Some(o) = self.opts.get(kind) else { return self.default_model(kind) };
        // サーバーの今の値（claude-opus-5-5 など）は、表の id（opus）へ寄せる（`model_pick` と同じ）
        let Some(x) = o.models.iter().find(|x| cur == x.id || cur.starts_with(&format!("claude-{}", x.id))) else { return self.default_model(kind) };
        let effort = cur_effort.filter(|e| x.efforts.contains(e)).or_else(|| x.def_effort.clone().or_else(|| x.efforts.first().cloned()));
        (Some(x.id.clone()), effort)
    }

    /// 引き継ぎの最初の権限: 元の会話の今の権限（`cmp`）が、その種類の表で選べればそれ・無ければ「毎回聞く」（広い方へ寄せない）。
    fn handoff_perm(&self, lid: &str, kind: &str) -> PermissionMode {
        let Some(cur) = self.cm.perm_of(lid) else { return PermissionMode::AskEach };
        let allowed = self.opts.get(kind).is_some_and(|o| o.perms.iter().filter_map(|p| perm_of_token(p)).any(|p| p == cur));
        if allowed { cur } else { PermissionMode::AskEach }
    }

    /// 引き継ぎの最初の作業フォルダ: 元の会話の作業フォルダ（`sm`・ホーム `~` と分からない時は空＝新しい会話の画面で選ぶ）。
    fn handoff_folder(&self, lid: &str) -> String {
        self.metas.get(lid).and_then(|x| x.cwd.clone()).filter(|c| !c.is_empty() && c != "~").unwrap_or_default()
    }

    /// その種類の既定のモデルと強さ（表がまだ無ければ両方 None＝サーバーの既定）。
    pub fn default_model(&self, kind: &str) -> (Option<String>, Option<String>) {
        let Some(o) = self.opts.get(kind) else { return (None, None) };
        let model = o.def_model.clone().or_else(|| o.models.first().map(|x| x.id.clone()));
        let effort = model.as_deref().and_then(|id| o.model(id)).and_then(|x| x.def_effort.clone().or_else(|| x.efforts.first().cloned()));
        (model, effort)
    }

    /// 「新しい会話」の候補（この PC の分）。
    pub fn new_options(&self) -> m::NewSessionOptions {
        let mut folders = Vec::new();
        let mut models = Vec::new();
        let mut perms: Vec<PermissionMode> = Vec::new();
        let mut ai_perms: Vec<(AiKind, Vec<PermissionMode>)> = Vec::new();
        let mut boost_pcs: Vec<String> = Vec::new();
        let Some(d) = &self.dirs else { return m::NewSessionOptions { folders, models, permissions: perms, ai_permissions: ai_perms, boost_pcs, ..Default::default() } };
        for dc in &d.dirs {
            folders.push(m::FolderChoice { pc_id: self.id.clone(), path: dc.path.clone() });
        }
        // 「オーケストラ」（Boost・Swarm）で Antigravity を始められる PC（サーバー・caps `agyboost`）
        if self.caps.as_ref().is_some_and(|c| c.can_agy_boost()) && d.kinds.iter().any(|k| k.kind == "gcli" && k.auth != proto::CliAuth::NoLogin) {
            boost_pcs.push(self.id.clone());
        }
        // サーバーの表が言う、種類ごとのオーケストラ（`orch`）と、新しい会話の「/」を出さない種類（`sl` に `new` が無い）。表が無い種類は今まで通り
        let mut orchestras: Vec<(String, AiKind, Vec<m::Orchestra>)> = Vec::new();
        let mut no_new_slash: Vec<(String, AiKind)> = Vec::new();
        for k in d.kinds.iter().filter(|k| k.auth != proto::CliAuth::NoLogin) {
            let ai = ai_of_kind(&k.kind);
            if self.ai_caps.orch(&k.kind).is_some() {
                orchestras.push((self.id.clone(), ai.clone(), self.orchestras_for(&k.kind)));
            }
            if self.ai_caps.sl(&k.kind).is_some_and(|w| !w.iter().any(|x| x == "new")) {
                no_new_slash.push((self.id.clone(), ai.clone()));
            }
            match self.opts.get(&k.kind).filter(|o| !o.models.is_empty()) {
                Some(o) => {
                    // 既定のモデルを先頭に
                    let mut ms: Vec<&proto::OptModel> = o.models.iter().collect();
                    ms.sort_by_key(|x| Some(x.id.as_str()) != o.def_model.as_deref());
                    for x in ms {
                        models.push(m::ModelChoice { ai: ai.clone(), name: x.id.clone(), efforts: x.efforts.clone() });
                    }
                }
                // 表がまだ無い・古いサーバー＝既定だけ（名前がサーバーの値の形でないので、送る時は「既定」になる）
                None => models.push(m::ModelChoice { ai: ai.clone(), name: DEFAULT_MODEL.to_owned(), efforts: vec![] }),
            }
            if let Some(o) = self.opts.get(&k.kind) {
                // その AI の表の権限（サーバーの表の物だけ）。全体の物は表が無い AI が使う
                let mut mine: Vec<PermissionMode> = o.perms.iter().filter_map(|p| perm_of_token(p)).fold(Vec::new(), |mut v, p| {
                    if !v.contains(&p) {
                        v.push(p);
                    }
                    v
                });
                // 並びは 計画・毎回聞く・自動（サーバーの表の並びによらない）
                mine.sort_by_key(|p| p.order());
                // 全体の物（表が無い AI が使う）に「自動」は入れない＝自動は、その AI の表が言った時だけ出す
                for p in mine.iter().filter(|p| **p != PermissionMode::Auto) {
                    if !perms.contains(p) {
                        perms.push(*p);
                    }
                }
                perms.sort_by_key(|p| p.order());
                if !mine.is_empty() {
                    ai_perms.push((ai.clone(), mine));
                }
            }
        }
        if perms.is_empty() {
            perms.push(PermissionMode::AskEach);
        }
        // 新しい会話の画面の「/」・添付（サーバー・caps `clinew3`）
        let tools = self.caps.as_ref().is_some_and(|c| c.can_clinew3());
        let slash_pcs = if tools { vec![self.id.clone()] } else { vec![] };
        // 作業フォルダの選びの「新しいフォルダ」（caps `climkdir`）
        let mkdir_pcs = if self.caps.as_ref().is_some_and(|c| c.can_cli_mkdir()) { vec![self.id.clone()] } else { vec![] };
        let files_pcs = if tools && self.caps.as_ref().is_some_and(|c| c.can_files()) { vec![self.id.clone()] } else { vec![] };
        let slash = if !tools {
            vec![]
        } else {
            self.new_slash
                .iter()
                .filter_map(|(kind, e)| {
                    let items = e.items.as_ref().filter(|v| !v.is_empty())?;
                    Some(m::NewSlashList {
                        pc_id: self.id.clone(),
                        ai: ai_of_kind(kind),
                        folder: e.folder.clone(),
                        items: items.iter().map(|i| m::SlashEntry { name: i.name.clone(), head: i.head.clone(), keys: i.keys.clone(), builtin: i.kind == 'b' }).collect(),
                    })
                })
                .collect()
        };
        m::NewSessionOptions { folders, models, permissions: perms, ai_permissions: ai_perms, boost_pcs, orchestras, slash_pcs, no_new_slash, files_pcs, mkdir_pcs, slash }
    }

    /// 使用量（名前ごと）。
    pub fn accounts(&self) -> Vec<(String, proto::Usage)> {
        self.usage.clone()
    }
}

/// 表が無い間の「既定」の名前（サーバーの値の形に合わない字＝送る時は None になる）。
pub const DEFAULT_MODEL: &str = "既定"; // 選びの値（名前の取り違えを避けるため訳さない・画面の字は新しい会話の `model_text` が今の言葉で出す）

impl Conv {
    /// 始めの行をまだ受けていない（会話の中身がまだ無い）。
    fn cur_unloaded(&self) -> bool {
        self.blocks.is_empty() && self.state.is_none() && self.perm.is_none() && self.done_cards.is_empty() && self.queued.is_empty()
    }
}

/// サーバーの預かりの 1 件 → 画面のカードの 1 行。
fn srv_queued(x: &proto::SrvItem, now_ms: i64, can_dlg: bool) -> m::SrvQueued {
    let note = words::srvq_note(x.state, &x.why, x.now);
    // 同じ訳の待ちが 10 分以上続いたら知らせを足す（預かった時刻からの長さ・訳は預かった直後に付くので同じ物として数える）
    let long = words::srvq_long_note(x.state, &x.why, now_ms - x.at as i64, &note);
    m::SrvQueued {
        id: x.id.clone(),
        text: x.text.clone(),
        stale: long.is_some(),
        note: long.unwrap_or(note),
        can_close: can_dlg && x.state == proto::SrvState::Wait && x.why == "dialog",
        failed: x.state == proto::SrvState::Failed,
        sending: x.state == proto::SrvState::Sending,
        held: x.state == proto::SrvState::Held,
        can_now: x.now && x.state == proto::SrvState::Wait,
    }
}

fn task_state(s: proto::TodoState) -> m::TaskState {
    match s {
        proto::TodoState::Pending => m::TaskState::Pending,
        proto::TodoState::InProgress => m::TaskState::InProgress,
        proto::TodoState::Completed => m::TaskState::Done,
    }
}

fn head_text_of(s: &str) -> String {
    head(s, 24)
}

pub fn unix_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn ask_question(header: &str, question: &str, options: &[String], allow_other: bool) -> m::AskQuestion {
    m::AskQuestion {
        header: head(header, 20),
        question: question.to_owned(),
        options: options.iter().map(|o| m::AskOption { label: o.clone(), description: String::new() }).collect(),
        multi: false,
        allow_other,
    }
}

/// 画面に出した中身と今の問いが違うので、答えを送らなかった知らせ。
pub(super) fn content_changed() -> Vec<Effect> {
    vec![band(tr("act.content_changed").to_owned(), false)]
}

/// `rmeta`・`rother` が `reply` より先に来た時に控える、中身の無いカード（`reply` が来たら置き換わる）。
fn placeholder_reply(id: u64) -> proto::Reply {
    proto::Reply {
        id,
        kind: proto::ReplyKind::Reply,
        at: 0,
        mark: '-',
        title: String::new(),
        summary: String::new(),
        question: String::new(),
        body: String::new(),
        options: vec![],
    }
}

/// 試験の返事のカード（中身の無い物から作る）。
#[cfg(test)]
pub(super) fn reply_for_tests(id: u64) -> proto::Reply {
    placeholder_reply(id)
}

/// 許可の問い（道具・中身）→ 許可のカードか計画のカード（ExitPlanMode）。`plan_card`＝この会話の AI が計画の承認のカードを出す
/// （サーバーの表の `plan`・無ければ今まで通り true＝`PcState::plan_card_ok`）。false の AI の ExitPlanMode は、ふつうの許可のカードにする。
pub fn perm_block(rid: &str, tool: &str, body: &str, answer: Option<m::PermAnswer>, plan_card: bool) -> m::Block {
    let n: u64 = rid.trim_start_matches('p').parse().unwrap_or(0);
    let seq = conv::SEQ_PERM | n;
    if tool == "ExitPlanMode" && plan_card {
        let ans = answer.map(|a| match a {
            m::PermAnswer::Deny(why) => m::PlanAnswer::Revise(why),
            _ => m::PlanAnswer::Approve,
        });
        return m::Block { seq, ms: 0, kind: m::BlockKind::Plan(m::PlanCard { id: rid.to_owned(), plan_md: body.to_owned(), answer: ans }) };
    }
    m::Block {
        seq,
        ms: 0,
        kind: m::BlockKind::Permission(m::PermCard { id: rid.to_owned(), tool: tool.to_owned(), detail: body.to_owned(), session_allow_offered: false, answer }),
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use proto::{Block, BlockKind as PK, Caps, ConvState};

    pub const LID: &str = "local_0000000a-0000-4000-8000-00000000000a";
    pub const LID2: &str = "local_0000000b-0000-4000-8000-00000000000b";

    #[test]
    fn the_debug_of_an_effect_does_not_carry_the_line_it_sends() {
        let typed = [pc_core::proto::cmd_text("hunter2-secret"), pc_core::proto::cmd_paste("hunter2-secret"), "pkey ctrl v".to_owned()];
        for line in typed {
            let shown = format!("{:?}", Effect::Send(line.clone()));
            let rest = line.split_once(' ').unwrap().1;
            assert!(!shown.contains(rest), "{shown}");
            assert!(shown.starts_with("Send("), "{shown}");
        }
        let shown = format!("{:?}", Effect::Restore { session: "s".into(), text: "hunter2-secret".into() });
        assert!(!shown.contains("hunter2"), "{shown}");
    }

    pub fn caps_all() -> Caps {
        Caps("conv convsay files reply choices hint fb notify usage agents afiles native nsay cxnote clilive cliagy cliauth cliauth2 cliopts clinew2".split(' ').map(String::from).collect())
    }

    /// サーバー（複数の会話を同時に追える）の能力。
    pub fn caps_mwatch() -> Caps {
        let mut c = caps_all();
        c.0.push("mwatch".into());
        c
    }

    pub fn session(lid: &str, title: &str, last: u64) -> proto::Session {
        proto::Session {
            lid: lid.into(),
            title: title.into(),
            last,
            starred: false,
            recent: false,
            agent: true,
            files: false,
            ro: false,
            say: false,
            live: true,
            rid: None,
            src: "claude".into(),
        }
    }

    pub fn up(now: Instant) -> (PcState, Vec<Effect>) {
        let mut pc = PcState::new("pc1", "自宅", now);
        let mut fx = pc.on_event(Event::State(State::Up), now);
        fx.extend(pc.on_event(Event::Msg(Msg::Caps(caps_all())), now));
        (pc, fx)
    }

    pub fn msg(pc: &mut PcState, m: Msg, now: Instant) -> Vec<Effect> {
        pc.on_event(Event::Msg(m), now)
    }

    pub fn blk(epoch: u32, seq: u64, kind: PK, text: &str) -> Block {
        Block { epoch, seq, kind, ms: 1_000 * seq, text: text.into() }
    }

    fn sends(fx: &[Effect]) -> Vec<&str> {
        fx.iter().filter_map(|e| if let Effect::Send(s) = e { Some(s.as_str()) } else { None }).collect()
    }

    #[test]
    fn hello_after_caps_says_sessions_dirs_usage_and_watch_when_wanted() {
        let now = Instant::now();
        let (pc, fx) = up(now);
        assert_eq!(sends(&fx), vec!["sessions 10", "cli dirs", "usage2"]);
        assert_eq!(pc.pc_link(now), PcLink::Connected);
        // 追う会話を決めると、変わった時だけ watch を言う
        let mut pc = pc;
        let mut fx = vec![];
        pc.set_want(Some(LID.into()), &mut fx);
        assert_eq!(sends(&fx), vec![format!("watch {LID}").as_str()]);
        let mut fx = vec![];
        pc.set_want(Some(LID.into()), &mut fx);
        assert!(fx.is_empty(), "同じ会話は言い直さない");
        pc.set_want(None, &mut fx);
        assert_eq!(sends(&fx), vec!["watch -"]);
        // つなぎ直したら（新しい Caps）言い直す
        pc.set_want(Some(LID.into()), &mut vec![]);
        pc.on_event(Event::State(State::Down), now);
        assert!(matches!(pc.pc_link(now), PcLink::Down(_) | PcLink::Connecting));
        pc.on_event(Event::State(State::Up), now);
        let fx = pc.on_event(Event::Msg(Msg::Caps(caps_all())), now);
        assert_eq!(sends(&fx), vec!["sessions 10".to_string(), format!("watch {LID}"), "cli dirs".to_string(), "usage2".to_string()]);
    }

    /// 網内の道へ乗り換えた直後（`Moved` から `Caps` まで）に送った文の仮の表示は、新しい接続で送られる＝失敗にしない。
    #[test]
    fn a_message_sent_right_after_moving_to_the_lan_is_not_marked_as_failed() {
        let now = Instant::now();
        for moved in [true, false] {
            let (mut pc, _) = up(now);
            if moved {
                pc.on_event(Event::Moved, now);
            }
            pc.add_pending(LID, "乗り換えの直後の文");
            pc.on_event(Event::Msg(Msg::Caps(caps_all())), now);
            assert_eq!(pc.convs[LID].pending[0].state == PendState::Sending, moved);
        }
    }

    pub const LID3: &str = "local_0000000c-0000-4000-8000-00000000000c";
    pub const LID4: &str = "local_0000000d-0000-4000-8000-00000000000d";
    pub const LID5: &str = "local_0000000e-0000-4000-8000-00000000000e";

    fn up_mwatch(now: Instant) -> PcState {
        let mut pc = PcState::new("pc1", "自宅", now);
        pc.on_event(Event::State(State::Up), now);
        pc.on_event(Event::Msg(Msg::Caps(caps_mwatch())), now);
        pc
    }

    #[test]
    fn mwatch_server_gets_one_watchset_for_all_panes_and_only_when_the_set_changes() {
        let now = Instant::now();
        let mut pc = up_mwatch(now);
        let mut fx = vec![];
        pc.set_wants(vec![LID.into(), LID2.into()], &mut fx);
        assert_eq!(sends(&fx), vec![format!("watchset {LID} {LID2}").as_str()]);
        // フォーカスが移って並びが替わるだけ（集合は同じ）なら言い直さない
        let mut fx = vec![];
        pc.set_wants(vec![LID2.into(), LID.into()], &mut fx);
        assert!(fx.is_empty(), "集合が同じなら言い直さない（受け口が残す会話を始め直さない）: {fx:?}");
        // 1 つ外す・足す
        pc.set_wants(vec![LID2.into()], &mut fx);
        assert_eq!(sends(&fx), vec![format!("watchset {LID2}").as_str()]);
        let mut fx = vec![];
        pc.set_wants(vec![LID2.into(), LID3.into(), LID4.into(), LID5.into(), LID.into()], &mut fx);
        assert_eq!(sends(&fx), vec![format!("watchset {LID2} {LID3} {LID4} {LID5}").as_str()], "5 つ目は言わない（最大 4）");
        // 全部やめる
        let mut fx = vec![];
        pc.set_wants(vec![], &mut fx);
        assert_eq!(sends(&fx), vec!["watchset -"]);
        let mut fx = vec![];
        pc.set_wants(vec![], &mut fx);
        assert!(fx.is_empty());
    }

    #[test]
    fn duplicates_in_the_wanted_list_are_said_once() {
        let now = Instant::now();
        let mut pc = up_mwatch(now);
        let mut fx = vec![];
        pc.set_wants(vec![LID.into(), LID.into(), LID2.into(), LID.into()], &mut fx);
        assert_eq!(sends(&fx), vec![format!("watchset {LID} {LID2}").as_str()]);
        assert_eq!(pc.watch_sent, Some(vec![LID.to_owned(), LID2.to_owned()]));
        // 重なりを除いてから 4 つまで
        let mut fx = vec![];
        pc.set_wants(vec![LID.into(), LID.into(), LID2.into(), LID3.into(), LID4.into(), LID5.into()], &mut fx);
        assert_eq!(sends(&fx), vec![format!("watchset {LID} {LID2} {LID3} {LID4}").as_str()]);
    }

    #[test]
    fn epochs_may_arrive_out_of_order_and_still_route() {
        // サーバーは番を届く順に増やすが、こちらは「小さい番を捨てる」判定を持たない（番は等しいかだけで引く）＝順が崩れても振り分けは変わらない
        let now = Instant::now();
        let mut pc = up_mwatch(now);
        pc.set_wants(vec![LID.into(), LID2.into(), LID3.into()], &mut vec![]);
        msg(&mut pc, Msg::ConvStart { lid: LID3.into(), epoch: 9 }, now);
        msg(&mut pc, Msg::ConvStart { lid: LID.into(), epoch: 2 }, now);
        msg(&mut pc, Msg::ConvStart { lid: LID2.into(), epoch: 5 }, now);
        for (e, t) in [(2, "A"), (5, "B"), (9, "C")] {
            msg(&mut pc, Msg::Block(blk(e, 1, PK::User, t)), now);
        }
        let first = |l: &str| pc.convs[l].blocks.first().map(|b| b.text.clone());
        assert_eq!((first(LID), first(LID2), first(LID3)), (Some("A".into()), Some("B".into()), Some("C".into())));
    }

    #[test]
    fn old_server_gets_only_the_first_pane_by_watch_and_never_watchset() {
        let now = Instant::now();
        let (mut pc, _) = up(now); // caps_all＝mwatch なし
        let mut fx = vec![];
        pc.set_wants(vec![LID.into(), LID2.into()], &mut fx);
        assert_eq!(sends(&fx), vec![format!("watch {LID}").as_str()], "古い受け口には watch で先頭の 1 つだけ");
        let mut fx = vec![];
        pc.set_wants(vec![LID2.into(), LID.into()], &mut fx);
        assert_eq!(sends(&fx), vec![format!("watch {LID2}").as_str()], "焦点が移れば追う会話が替わる（今まで通り）");
        assert!(!pc.mwatch());
    }

    #[test]
    fn hello_on_a_mwatch_server_says_side_then_watchset_for_every_wanted_conversation() {
        let now = Instant::now();
        let mut pc = PcState::new("pc1", "自宅", now);
        pc.on_event(Event::State(State::Up), now);
        let mut c = caps_mwatch();
        c.0.push("side".into());
        let mut fx = vec![];
        pc.wants = vec![LID.into(), LID2.into()]; // つなぐ前から開いていた枠
        fx.extend(pc.on_event(Event::Msg(Msg::Caps(c)), now));
        assert_eq!(
            sends(&fx),
            vec!["sessions 10".to_string(), "side 1".to_string(), format!("watchset {LID} {LID2}"), "cli dirs".to_string(), "usage2".to_string()],
            "side 1 は watchset より先"
        );
    }

    #[test]
    fn blocks_and_states_go_to_the_conversation_of_their_epoch() {
        let now = Instant::now();
        let mut pc = up_mwatch(now);
        msg(&mut pc, Msg::Sessions(vec![session(LID, "会話A", 5), session(LID2, "会話B", 4)]), now);
        pc.set_wants(vec![LID.into(), LID2.into()], &mut vec![]);
        // 始めの行の前の塊は捨てる
        msg(&mut pc, Msg::Block(blk(1, 1, PK::User, "捨てる")), now);
        msg(&mut pc, Msg::ConvStart { lid: LID.into(), epoch: 1 }, now);
        msg(&mut pc, Msg::ConvStart { lid: LID2.into(), epoch: 2 }, now);
        msg(&mut pc, Msg::Block(blk(1, 1, PK::User, "Aの発言")), now);
        msg(&mut pc, Msg::Block(blk(2, 1, PK::User, "Bの発言")), now);
        msg(&mut pc, Msg::Block(blk(2, 2, PK::Assistant, "Bの返事")), now);
        msg(&mut pc, Msg::Block(blk(1, 2, PK::Assistant, "Aの返事")), now);
        msg(&mut pc, Msg::Block(blk(9, 3, PK::Assistant, "知らない番")), now);
        let texts = |pc: &PcState, l: &str| pc.convs[l].blocks.iter().map(|b| b.text.clone()).collect::<Vec<_>>();
        assert_eq!(texts(&pc, LID), ["Aの発言", "Aの返事"]);
        assert_eq!(texts(&pc, LID2), ["Bの発言", "Bの返事"], "両方の会話に新しい塊が届く（一方が他方を止めない）");
        msg(&mut pc, Msg::ConvState { epoch: 2, state: ConvState::Busy }, now);
        msg(&mut pc, Msg::ConvState { epoch: 1, state: ConvState::Idle }, now);
        assert_eq!((pc.convs[LID].state, pc.convs[LID2].state), (Some(ConvState::Idle), Some(ConvState::Busy)));
        // 片方の始め直し（新しい番）: もう片方の番は動かない・古い番の塊は読み捨てる
        msg(&mut pc, Msg::ConvStart { lid: LID.into(), epoch: 5 }, now);
        assert!(pc.convs[LID].blocks.is_empty() && texts(&pc, LID2).len() == 2, "始め直したのは A だけ");
        msg(&mut pc, Msg::Block(blk(1, 3, PK::Assistant, "古い番")), now);
        msg(&mut pc, Msg::Block(blk(5, 1, PK::User, "Aの新しい発言")), now);
        msg(&mut pc, Msg::Block(blk(2, 3, PK::Assistant, "Bの続き")), now);
        assert_eq!(texts(&pc, LID), ["Aの新しい発言"]);
        assert_eq!(texts(&pc, LID2), ["Bの発言", "Bの返事", "Bの続き"]);
    }

    #[test]
    fn an_old_server_keeps_only_the_last_started_conversation() {
        let now = Instant::now();
        let (mut pc, _) = up(now);
        pc.set_want(Some(LID.into()), &mut vec![]);
        msg(&mut pc, Msg::ConvStart { lid: LID.into(), epoch: 1 }, now);
        pc.set_want(Some(LID2.into()), &mut vec![]);
        msg(&mut pc, Msg::ConvStart { lid: LID2.into(), epoch: 2 }, now);
        msg(&mut pc, Msg::Block(blk(1, 1, PK::User, "前の会話の塊")), now);
        msg(&mut pc, Msg::Block(blk(2, 1, PK::User, "今の会話の塊")), now);
        assert!(pc.convs.get(LID).is_none_or(|c| c.blocks.is_empty()), "古い受け口は前の会話の番を捨てる");
        assert_eq!(pc.convs[LID2].blocks.len(), 1);
    }

    #[test]
    fn dropping_one_pane_clears_only_that_conversations_ask_and_side_and_keeps_the_others() {
        let now = Instant::now();
        let mut pc = up_mwatch(now);
        pc.set_wants(vec![LID.into(), LID2.into()], &mut vec![]);
        msg(&mut pc, Msg::ConvStart { lid: LID.into(), epoch: 1 }, now);
        msg(&mut pc, Msg::ConvStart { lid: LID2.into(), epoch: 2 }, now);
        for l in [LID, LID2] {
            let c = pc.conv_mut(l);
            c.perm = Some(("p1".into(), "Bash\tls".into()));
            c.draft = "書きかけ".into();
        }
        // B の枠を閉じる: サーバーは B を止める（残す A は始め直さない＝許可の問いも書きかけもそのまま）
        let mut fx = vec![];
        pc.set_wants(vec![LID.into()], &mut fx);
        assert_eq!(sends(&fx), vec![format!("watchset {LID}").as_str()]);
        assert!(pc.convs[LID].perm.is_some() && pc.convs[LID].draft == "書きかけ", "残した会話は触らない");
        assert!(pc.convs[LID2].perm.is_none() && pc.convs[LID2].draft.is_empty(), "外した会話の問い・書きかけは消す");
        assert_eq!(pc.epochs.lid_of(1), Some(LID));
        assert_eq!(pc.epochs.lid_of(2), None, "外した会話の番は捨てる");
        // 足すと足した会話だけ消す（サーバーが見始めに送り直す）
        pc.conv_mut(LID2).perm = Some(("p2".into(), "x".into()));
        pc.set_wants(vec![LID.into(), LID2.into()], &mut vec![]);
        assert!(pc.convs[LID].perm.is_some(), "残る A は触らない");
        assert!(pc.convs[LID2].perm.is_none(), "足した会話は見始め＝送り直し");
    }

    #[test]
    fn conversations_open_in_other_panes_are_not_evicted_from_the_cache_but_unshown_ones_are() {
        let now = Instant::now();
        let (mut pc, _) = up(now);
        // 画面の枠に開いている会話（追っていない枠の会話）は、控えが KEEP_CONVS を越えても追い出さない
        pc.set_shown(vec!["keepme".into()]);
        pc.conv_mut("keepme");
        pc.conv_mut("dropme");
        for i in 0..(KEEP_CONVS + 3) {
            pc.conv_mut(&format!("other{i}"));
        }
        assert!(pc.convs.contains_key("keepme"), "枠に開いている会話の控えは残る");
        assert!(!pc.convs.contains_key("dropme"), "枠に開いていない古い会話は、これまで通り古い順に捨てる");
        assert!(pc.convs.len() <= KEEP_CONVS + 1);
        // 追う会話は shown とは別（watch を言うのは want の1つだけ）
        let mut fx = vec![];
        pc.set_want(Some(LID.into()), &mut fx);
        assert_eq!(sends(&fx), vec![format!("watch {LID}").as_str()]);
    }

    #[test]
    fn old_server_gets_no_unknown_commands() {
        let now = Instant::now();
        let mut pc = PcState::new("p", "p", now);
        pc.on_event(Event::State(State::Up), now);
        let fx = pc.on_event(Event::Msg(Msg::Caps(Caps(vec!["conv".into(), "convsay".into()]))), now);
        assert_eq!(sends(&fx), vec!["sessions 1"], "cli dirs・usage2 は能力が無いので言わない");
        let mut fx = vec![];
        assert!(!pc.send("cli opts ccli", &mut fx) && fx.is_empty());
    }

    #[test]
    fn a_conversation_is_online_when_the_list_marks_it_running_or_a_live_cli_one_and_offline_otherwise() {
        let now = Instant::now();
        let (mut pc, _) = up(now);
        let l = |n: u32| format!("local_{n:08x}-0000-4000-8000-{n:012x}");
        let mk = |lid: &str, recent: bool, live: bool, src: &str, starred: bool, asks: bool| {
            let mut s = session(lid, if asks { "待ち ❓" } else { "会話" }, 1);
            s.recent = recent;
            s.live = live;
            s.src = src.into();
            s.starred = starred;
            s
        };
        msg(
            &mut pc,
            Msg::Sessions(vec![
                mk(LID, true, false, "claude", false, false),   // r だけ
                mk(LID2, false, true, "claude", false, false),  // l だけ（生きている CLI の会話）
                mk(LID3, false, false, "claude", false, false), // どちらも無い
                mk(&l(4), false, false, "codex", false, false),     // 種類（Codex）で分けない
                mk(&l(5), false, false, "gemini", true, false),       // 星付きでも動いていなければオフライン
                mk(&l(6), false, false, "claude", false, true),       // 要対応でも動いていなければオフライン
                mk(&l(7), true, true, "codex", false, false),
            ]),
            now,
        );
        let v = pc.model_sessions();
        let on = |id: &str| v.iter().find(|s| s.id == id).unwrap().online;
        assert_eq!((on(LID), on(LID2), on(LID3)), (true, true, false));
        assert_eq!((on(&l(4)), on(&l(5)), on(&l(6)), on(&l(7))), (false, false, false, true));
        let ask = v.iter().find(|s| s.id == l(6)).unwrap();
        assert_eq!(ask.state, SessionState::Waiting, "状態は要対応のまま（オフラインかどうかとは別）");
    }

    #[test]
    fn sessions_become_model_sessions_with_state_and_ai() {
        let now = Instant::now();
        let (mut pc, _) = up(now);
        let mut a = session(LID, "会話A", 5_000);
        a.recent = true;
        let mut b = session(LID2, "会話B ❓", 4_000);
        b.src = "codex".into();
        msg(&mut pc, Msg::Sessions(vec![a, b]), now);
        let v = pc.model_sessions();
        assert_eq!(v.len(), 2);
        assert_eq!((v[0].id.as_str(), v[0].state, v[0].ai.clone(), v[0].pc_id.as_str()), (LID, SessionState::Working, AiKind::Claude, "pc1"));
        assert_eq!((v[1].state, v[1].ai.clone()), (SessionState::Waiting, AiKind::Codex));
        assert_eq!(v[0].last_ms, 5_000);
    }

    #[test]
    fn watched_conversation_blocks_state_and_thinking() {
        let now = Instant::now();
        let (mut pc, _) = up(now);
        msg(&mut pc, Msg::Sessions(vec![session(LID, "会話A", 5)]), now);
        // 始めの行の前の塊・別の番の塊は捨てる
        msg(&mut pc, Msg::Block(blk(7, 1, PK::User, "捨てる")), now);
        msg(&mut pc, Msg::ConvStart { lid: LID.into(), epoch: 7 }, now);
        msg(&mut pc, Msg::Block(blk(7, 1, PK::User, "Aの発言")), now);
        msg(&mut pc, Msg::Block(blk(6, 2, PK::User, "古い番")), now);
        msg(&mut pc, Msg::Block(blk(7, 2, PK::Assistant, "返事")), now);
        msg(&mut pc, Msg::ConvState { epoch: 7, state: ConvState::Busy }, now);
        let d = pc.detail(LID, 0).expect("会話の中身");
        let kinds: Vec<&m::BlockKind> = d.blocks.iter().map(|b| &b.kind).collect();
        assert_eq!(kinds.len(), 3, "{kinds:?}");
        assert!(matches!(kinds[2], m::BlockKind::Thinking(_)));
        assert_eq!(pc.model_sessions()[0].state, SessionState::Working);
        assert_eq!(pc.model_sessions()[0].preview, "返事");
        msg(&mut pc, Msg::ConvState { epoch: 7, state: ConvState::Idle }, now);
        assert_eq!(pc.model_sessions()[0].state, SessionState::Done);
        assert_eq!(pc.detail(LID, 0).unwrap().blocks.len(), 2);
        // 同じ通し番号の塊は置き換え（取り消した文など）
        msg(&mut pc, Msg::Block(blk(7, 2, PK::Assistant, "直した")), now);
        assert_eq!(pc.detail(LID, 0).unwrap().blocks.len(), 2);
        // 見ていない会話は読み込み中（detail が無い）
        assert!(pc.detail(LID2, 0).is_none());
    }

    #[test]
    fn cli_permission_becomes_a_card_and_plan_card_for_exit_plan_mode() {
        let now = Instant::now();
        let (mut pc, _) = up(now);
        msg(&mut pc, Msg::Sessions(vec![session(LID, "会話A", 5)]), now);
        msg(&mut pc, Msg::ConvStart { lid: LID.into(), epoch: 1 }, now);
        msg(&mut pc, Msg::Block(blk(1, 1, PK::User, "やって")), now);
        msg(&mut pc, Msg::CliPerm { lid: LID.into(), rid: Some("p12".into()), text: "Bash\tgit push".into() }, now);
        let d = pc.detail(LID, 0).unwrap();
        let last = d.blocks.last().unwrap();
        assert!(matches!(&last.kind, m::BlockKind::Permission(c) if c.id == "p12" && c.tool == "Bash" && c.detail == "git push" && c.answer.is_none()), "{last:?}");
        assert_eq!(pc.model_sessions()[0].state, SessionState::Waiting);
        assert!(pc.model_sessions()[0].preview.contains("git push"));
        // 計画
        msg(&mut pc, Msg::CliPerm { lid: LID.into(), rid: Some("p13".into()), text: "ExitPlanMode\t# 計画\n1. やる".into() }, now);
        let d = pc.detail(LID, 0).unwrap();
        assert!(matches!(&d.blocks.last().unwrap().kind, m::BlockKind::Plan(c) if c.id == "p13" && c.plan_md.contains("1. やる")));
        // サーバーが問いを消せばカードも消える
        msg(&mut pc, Msg::CliPerm { lid: LID.into(), rid: None, text: String::new() }, now);
        assert_eq!(pc.detail(LID, 0).unwrap().blocks.len(), 1);
        assert_eq!(pc.model_sessions()[0].state, SessionState::Done);
    }

    #[test]
    fn reply_cards_follow_rmeta_conversation_and_live_list() {
        let now = Instant::now();
        let (mut pc, _) = up(now);
        msg(&mut pc, Msg::Sessions(vec![session(LID, "会話A", 5)]), now);
        msg(&mut pc, Msg::ConvStart { lid: LID.into(), epoch: 1 }, now);
        msg(&mut pc, Msg::Block(blk(1, 1, PK::Assistant, "どちらにしますか")), now);
        let reply = |id: u64, kind: proto::ReplyKind, opts: &[&str]| proto::Reply {
            id,
            kind,
            at: now_ms_for_test() as u64,
            mark: 'b',
            title: "会話A".into(),
            summary: "要約".into(),
            question: "どれにする？".into(),
            body: String::new(),
            options: opts.iter().map(|s| s.to_string()).collect(),
        };
        msg(&mut pc, Msg::ReplyMeta { id: 9, conv: proto::ReplyConv::Lid(LID.into()), notes: vec![] }, now);
        msg(&mut pc, Msg::Reply(reply(9, proto::ReplyKind::Ask, &["案1", "案2"])), now);
        msg(&mut pc, Msg::Replies(vec![9]), now);
        let d = pc.detail(LID, now_ms_for_test()).unwrap();
        match &d.blocks.last().unwrap().kind {
            m::BlockKind::Ask(c) => {
                assert_eq!(c.id, "reply-9");
                assert_eq!(c.questions[0].options.len(), 2);
                assert_eq!(c.questions[0].question, "どれにする？");
            }
            k => panic!("{k:?}"),
        }
        // 判断の箱（wrap_up）は返事のボタン
        msg(&mut pc, Msg::ReplyMeta { id: 10, conv: proto::ReplyConv::Lid(LID.into()), notes: vec![] }, now);
        msg(&mut pc, Msg::Reply(reply(10, proto::ReplyKind::WrapUp, &["はい", "いいえ"])), now);
        msg(&mut pc, Msg::Replies(vec![10, 9]), now);
        let d = pc.detail(LID, now_ms_for_test()).unwrap();
        assert!(d.blocks.iter().any(|b| matches!(&b.kind, m::BlockKind::Reply(r) if r.id == "reply-10" && r.options == ["はい", "いいえ"])));
        assert_eq!(pc.model_sessions()[0].preview, "どれにする？");
        // 別の会話のカード・並びから外れたカードは出ない
        msg(&mut pc, Msg::Replies(vec![]), now);
        assert!(!pc.detail(LID, now_ms_for_test()).unwrap().blocks.iter().any(|b| matches!(b.kind, m::BlockKind::Ask(_) | m::BlockKind::Reply(_))));
    }

    fn now_ms_for_test() -> i64 {
        1_796_871_600_000
    }

    #[test]
    fn usage_maps_to_named_accounts_and_ignores_unread_groups() {
        let now = Instant::now();
        let (mut pc, _) = up(now);
        let w = |l: &str, p: f64| proto::Win { label: l.into(), pct: p, reset: Some(9) };
        let u = |at: u64, wins: Vec<proto::Win>| proto::Usage { at, src: 'l', wins };
        msg(&mut pc, Msg::Usage2(vec![u(5, vec![w("5時間", 42.0)]), u(0, vec![]), u(7, vec![w("週", 3.0)])]), now);
        let a = pc.accounts();
        assert_eq!(a.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(), vec!["Claude", "Antigravity"]);
    }

    #[test]
    fn dirs_and_opts_make_new_session_candidates() {
        let now = Instant::now();
        let (mut pc, _) = up(now);
        let dirs = proto::CliDirs {
            kinds: vec![proto::CliKind { kind: "ccli".into(), auth: proto::CliAuth::Ready }, proto::CliKind { kind: "xcli".into(), auth: proto::CliAuth::NoLogin }],
            dirs: vec![proto::DirCand { name: "作業".into(), path: "C:/w".into() }],
        };
        let fx = msg(&mut pc, Msg::CliDirs(dirs), now);
        assert_eq!(sends(&fx), vec!["cli opts ccli"], "ログインしていない種類の表は頼まない");
        let (f, ms, ps) = { let o = pc.new_options(); (o.folders, o.models, o.permissions) };
        assert_eq!(f, vec![m::FolderChoice { pc_id: "pc1".into(), path: "C:/w".into() }]);
        assert_eq!(ms.len(), 1);
        assert_eq!(ms[0].name, DEFAULT_MODEL, "表が来るまでは既定だけ");
        assert_eq!(ps, vec![PermissionMode::AskEach]);
        let o = proto::CliOpts {
            kind: "ccli".into(),
            models: vec![
                proto::OptModel { id: "sonnet".into(), name: "Sonnet".into(), efforts: vec!["low".into(), "high".into()], def_effort: Some("high".into()) },
                proto::OptModel { id: "opus".into(), name: "Opus".into(), efforts: vec![], def_effort: None },
            ],
            def_model: Some("opus".into()),
            perms: vec!["ask".into(), "plan".into()],
        };
        msg(&mut pc, Msg::CliOpts(o), now);
        let (ms, ps) = { let o = pc.new_options(); (o.models, o.permissions) };
        assert_eq!(ms.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), vec!["opus", "sonnet"], "既定のモデルが先頭");
        assert_eq!(ps, vec![PermissionMode::Plan, PermissionMode::AskEach]);
        assert_eq!(pc.default_model("ccli"), (Some("opus".into()), None));
    }

    #[test]
    fn handoff_buttons_are_one_new_session_and_one_open_on_pc_per_conversation() {
        let now = Instant::now();
        let (mut pc, _) = up(now);
        let mut codex = session(LID2, "会話B", 4);
        codex.src = "codex".into();
        msg(&mut pc, Msg::Sessions(vec![session(LID, "会話A", 5), codex]), now);
        for lid in [LID, LID2] {
            msg(&mut pc, Msg::ConvStart { lid: lid.into(), epoch: 1 }, now);
            msg(&mut pc, Msg::Block(blk(1, 1, PK::User, "やって")), now);
        }
        let kinds = ["ccli", "xcli", "gcli"].map(|k| proto::CliKind { kind: k.into(), auth: if k == "gcli" { proto::CliAuth::NoLogin } else { proto::CliAuth::Ready } });
        msg(&mut pc, Msg::CliDirs(proto::CliDirs { kinds: kinds.to_vec(), dirs: vec![] }), now);
        // 会話 1 つにつき「引き継いで新しい会話」1 個と「PC で開く」1 個だけ（AI・PC ごとに増やさない＝どれにするかは新しい会話の画面で選ぶ）
        for (lid, ai) in [(LID, AiKind::Claude), (LID2, AiKind::Codex)] {
            let h = pc.detail(lid, 0).unwrap().handoffs;
            assert_eq!(h.len(), 2, "{h:?}");
            assert!(matches!(&h[0], m::HandoffAction::NewSession(d) if d.ai == ai && !d.confirm_needed && d.blocked.is_none()), "元の会話と同じ AI から始める: {h:?}");
            assert_eq!(h[1], m::HandoffAction::OpenOnPc { pc_id: "pc1".into() });
        }
        // 元の AI の CLI が使えない時は、使える先頭の CLI（別の会社なら確認つき）。ログインしていない Antigravity は選ばない
        let kinds = ["gcli", "xcli"].map(|k| proto::CliKind { kind: k.into(), auth: if k == "gcli" { proto::CliAuth::NoLogin } else { proto::CliAuth::Ready } });
        msg(&mut pc, Msg::CliDirs(proto::CliDirs { kinds: kinds.to_vec(), dirs: vec![] }), now);
        let h = pc.detail(LID, 0).unwrap().handoffs;
        assert!(matches!(&h[0], m::HandoffAction::NewSession(d) if d.ai == AiKind::Codex && d.confirm_needed), "{h:?}");
        // 使える CLI が 1 つも無ければ「PC で開く」だけ
        msg(&mut pc, Msg::CliDirs(proto::CliDirs { kinds: vec![], dirs: vec![] }), now);
        assert_eq!(pc.detail(LID, 0).unwrap().handoffs, vec![m::HandoffAction::OpenOnPc { pc_id: "pc1".into() }]);
    }

    /// 引き継ぎの最初の値は元の会話の今の状態: モデル・強さ（その種類の表にある時）・権限（その種類で選べる時）・作業フォルダ（ホーム `~` は空）。表に無い物は既定・広い方へ寄せない。
    #[test]
    fn the_handoff_starts_from_the_conversations_current_model_permission_and_folder() {
        let now = Instant::now();
        let mut pc = PcState::new("pc1", "自宅", now);
        pc.on_event(Event::State(State::Up), now);
        let mut c = caps_all();
        c.0.extend(["model", "cmany", "cmperm", "smeta"].map(String::from));
        msg(&mut pc, Msg::Caps(c), now);
        msg(&mut pc, Msg::Sessions(vec![session(LID, "会話A", 5)]), now);
        msg(&mut pc, Msg::ConvStart { lid: LID.into(), epoch: 1 }, now);
        msg(&mut pc, Msg::Block(blk(1, 1, PK::User, "やって")), now);
        msg(&mut pc, Msg::CliDirs(proto::CliDirs { kinds: vec![proto::CliKind { kind: "ccli".into(), auth: proto::CliAuth::Ready }], dirs: vec![] }), now);
        let opts = proto::CliOpts {
            kind: "ccli".into(),
            models: vec![
                proto::OptModel { id: "opus".into(), name: "Opus".into(), efforts: vec!["low".into(), "high".into()], def_effort: Some("low".into()) },
                proto::OptModel { id: "sonnet".into(), name: "Sonnet".into(), efforts: vec!["low".into(), "high".into()], def_effort: Some("low".into()) },
            ],
            def_model: Some("opus".into()),
            perms: vec!["ask".into(), "plan".into()],
        };
        msg(&mut pc, Msg::CliOpts(opts), now);
        let draft = |pc: &PcState| match pc.detail(LID, 0).unwrap().handoffs.into_iter().next() {
            Some(m::HandoffAction::NewSession(d)) => d,
            other => panic!("{other:?}"),
        };
        // 何も来ていない: 今まで通り（既定・毎回聞く・空）
        let d = draft(&pc);
        assert_eq!((d.model.as_deref(), d.effort.as_deref(), d.permission, d.folder.as_str()), (Some("opus"), Some("low"), PermissionMode::AskEach, ""));
        // 今の状態が来た
        msg(&mut pc, Msg::CmCur { lid: LID.into(), model: Some("claude-sonnet-5-5".into()), effort: Some("high".into()) }, now);
        msg(&mut pc, Msg::CmPerm { lid: LID.into(), cur: Some("plan".into()), opts: vec!["ask".into(), "plan".into()] }, now);
        msg(&mut pc, Msg::Meta(proto::SessionMeta { lid: LID.into(), cwd: Some("C:/w/app".into()), created: None, branch: None }), now);
        let d = draft(&pc);
        assert_eq!((d.model.as_deref(), d.effort.as_deref(), d.permission, d.folder.as_str()), (Some("sonnet"), Some("high"), PermissionMode::Plan, "C:/w/app"));
        // その種類に無い物は使える物へ落とす: 表に無いモデルは既定・表に無い強さはそのモデルの既定・選べない権限（自動）は毎回聞く・ホームは空
        msg(&mut pc, Msg::CmCur { lid: LID.into(), model: Some("claude-sonnet-5-5".into()), effort: Some("max".into()) }, now);
        msg(&mut pc, Msg::CmPerm { lid: LID.into(), cur: Some("auto".into()), opts: vec!["ask".into(), "auto".into()] }, now);
        msg(&mut pc, Msg::Meta(proto::SessionMeta { lid: LID.into(), cwd: Some("~".into()), created: None, branch: None }), now);
        let d = draft(&pc);
        assert_eq!((d.model.as_deref(), d.effort.as_deref(), d.permission, d.folder.as_str()), (Some("sonnet"), Some("low"), PermissionMode::AskEach, ""));
        msg(&mut pc, Msg::CmCur { lid: LID.into(), model: Some("gpt-9".into()), effort: None }, now);
        let d = draft(&pc);
        assert_eq!((d.model.as_deref(), d.effort.as_deref()), (Some("opus"), Some("low")), "表に無いモデルは既定");
    }

    fn up_side(now: Instant) -> PcState {
        let mut pc = PcState::new("pc1", "自宅", now);
        pc.on_event(Event::State(State::Up), now);
        let mut c = caps_all();
        c.0.push("side".into());
        pc.on_event(Event::Msg(Msg::Caps(c)), now);
        pc
    }

    fn term(n: u64, cmd: &str, out: &str, ok: bool) -> proto::TermLine {
        proto::TermLine { n, command: cmd.into(), output: out.into(), ok, ms: 1_000 * n }
    }

    #[test]
    fn side_lines_fill_the_sidebar_of_the_watched_conversation() {
        let now = Instant::now();
        let mut pc = up_side(now);
        msg(&mut pc, Msg::Sessions(vec![session(LID, "会話A", 5), session(LID2, "会話B", 4)]), now);
        pc.set_want(Some(LID.into()), &mut vec![]);
        msg(&mut pc, Msg::ConvStart { lid: LID.into(), epoch: 1 }, now);
        msg(&mut pc, Msg::Block(blk(1, 1, PK::Tool, "Bash\t説明だけ")), now);
        msg(&mut pc, Msg::Ctx(proto::SideCtx { lid: LID.into(), used: 118_400, window: Some(200_000), basis: Default::default() }), now);
        msg(
            &mut pc,
            Msg::Todo {
                lid: LID.into(),
                items: vec![
                    proto::TodoItem { text: "調べる".into(), state: proto::TodoState::Completed },
                    proto::TodoItem { text: "直す".into(), state: proto::TodoState::InProgress },
                    proto::TodoItem { text: "試す".into(), state: proto::TodoState::Pending },
                ],
            },
            now,
        );
        // 番の順に並べ・同じ番は置き換え・古い方から捨てる
        msg(&mut pc, Msg::Term { lid: LID.into(), line: term(2, "b", "B", true) }, now);
        msg(&mut pc, Msg::Term { lid: LID.into(), line: term(1, "a", "A", false) }, now);
        msg(&mut pc, Msg::Term { lid: LID.into(), line: term(2, "b", "B2", true) }, now);
        let d = pc.detail(LID, 0).unwrap();
        assert_eq!(d.context, Some(m::ContextUsage { used: 118_400, window: Some(200_000), basis: Default::default() }));
        assert_eq!(d.tasks.iter().map(|t| (t.text.as_str(), t.state)).collect::<Vec<_>>(), vec![("調べる", m::TaskState::Done), ("直す", m::TaskState::InProgress), ("試す", m::TaskState::Pending)]);
        assert_eq!(d.terminal.iter().map(|t| (t.command.as_str(), t.output.as_str(), t.ok, t.ms)).collect::<Vec<_>>(), vec![("a", "A", Some(false), 1000), ("b", "B2", Some(true), 2000)], "Bash の説明でなく term の行");
        for n in 3..=(proto::TERM_KEEP as u64 + 10) {
            msg(&mut pc, Msg::Term { lid: LID.into(), line: term(n, "c", "", true) }, now);
        }
        let t = &pc.detail(LID, 0).unwrap().terminal;
        assert_eq!((t.len(), t[0].ms), (proto::TERM_KEEP, 11_000), "最大 200 件・古い方から捨てる");
        // ウィンドウが分からなければ数だけ
        msg(&mut pc, Msg::Ctx(proto::SideCtx { lid: LID.into(), used: 5, window: None, basis: Default::default() }), now);
        assert_eq!(pc.detail(LID, 0).unwrap().context.unwrap().percent(), None);
        // 空の todo ＝ 無い
        msg(&mut pc, Msg::Todo { lid: LID.into(), items: vec![] }, now);
        assert!(pc.detail(LID, 0).unwrap().tasks.is_empty());

        // 見ていない会話の行は取らない
        msg(&mut pc, Msg::Ctx(proto::SideCtx { lid: LID2.into(), used: 9, window: None, basis: Default::default() }), now);
        assert!(pc.convs.get(LID2).is_none_or(|c| c.ctx.is_none()));
        // 会話を替えたら前の会話の物は消える（サーバーが新しい会話の分を送る）
        let mut fx = vec![];
        pc.set_want(Some(LID2.into()), &mut fx);
        msg(&mut pc, Msg::ConvStart { lid: LID2.into(), epoch: 2 }, now);
        msg(&mut pc, Msg::Block(blk(2, 1, PK::User, "B")), now);
        msg(&mut pc, Msg::Ctx(proto::SideCtx { lid: LID2.into(), used: 9, window: Some(10), basis: Default::default() }), now);
        assert!(pc.convs.get(LID).is_some_and(|c| c.ctx.is_none() && c.terms.is_empty() && c.todos.is_empty()));
        assert_eq!(pc.detail(LID2, 0).unwrap().context, Some(m::ContextUsage { used: 9, window: Some(10), basis: Default::default() }));
        // 前の会話の遅れて来た行は取らない
        msg(&mut pc, Msg::Ctx(proto::SideCtx { lid: LID.into(), used: 1, window: None, basis: Default::default() }), now);
        assert!(pc.convs.get(LID).is_some_and(|c| c.ctx.is_none()));
        // つなぎ直す（新しい caps）と全部消える
        pc.on_event(Event::State(State::Down), now);
        pc.on_event(Event::State(State::Up), now);
        let mut c = caps_all();
        c.0.push("side".into());
        pc.on_event(Event::Msg(Msg::Caps(c)), now);
        assert!(pc.convs.values().all(|c| c.ctx.is_none() && c.terms.is_empty() && c.todos.is_empty()));
    }

    #[test]
    fn side_1_is_said_after_caps_before_watch_and_only_when_the_server_has_side() {
        let now = Instant::now();
        let mut pc = PcState::new("pc1", "自宅", now);
        pc.set_want(Some(LID.into()), &mut vec![]);
        pc.on_event(Event::State(State::Up), now);
        let mut c = caps_all();
        c.0.push("side".into());
        let fx = pc.on_event(Event::Msg(Msg::Caps(c.clone())), now);
        assert_eq!(sends(&fx), vec!["sessions 10".to_string(), "side 1".to_string(), format!("watch {LID}"), "cli dirs".to_string(), "usage2".to_string()], "side 1 は watch より先");
        assert!(pc.side);
        // つなぎ直すたびに言い直す（新しい接続は言っていない）
        pc.on_event(Event::State(State::Down), now);
        pc.on_event(Event::State(State::Up), now);
        let fx = pc.on_event(Event::Msg(Msg::Caps(c)), now);
        assert!(sends(&fx).contains(&"side 1"));
        // side を言わないサーバーには送らない（知らない命令は接続ごと切られる）・行も取らない
        let (mut old, fx) = up(now);
        assert!(!sends(&fx).contains(&"side 1") && !old.side);
        msg(&mut old, Msg::ConvStart { lid: LID.into(), epoch: 1 }, now);
        old.set_want(Some(LID.into()), &mut vec![]);
        msg(&mut old, Msg::Ctx(proto::SideCtx { lid: LID.into(), used: 1, window: None, basis: Default::default() }), now);
        assert!(old.convs.get(LID).is_none_or(|c| c.ctx.is_none()));
        // つながっていない間は言えない＝行を取らない
        let mut down = PcState::new("p", "p", now);
        let mut c2 = caps_all();
        c2.0.push("side".into());
        down.on_event(Event::Msg(Msg::Caps(c2)), now);
        assert!(!down.side);
    }

    #[test]
    fn side_2_is_said_instead_of_side_1_only_when_the_server_has_ctxu() {
        let now = Instant::now();
        let mut pc = PcState::new("pc1", "自宅", now);
        pc.set_want(Some(LID.into()), &mut vec![]);
        pc.on_event(Event::State(State::Up), now);
        let mut c = caps_all();
        c.0.push("side".into());
        c.0.push("ctxu".into());
        let fx = pc.on_event(Event::Msg(Msg::Caps(c)), now);
        assert!(sends(&fx).contains(&"side 2") && !sends(&fx).contains(&"side 1"), "ctxu を言う受け口には side 2");
        assert!(pc.side);
        // 広い形の行（使った量が不明・ウィンドウが推定）は詳細へそのまま渡る
        msg(&mut pc, Msg::Sessions(vec![session(LID, "会話A", 5)]), now);
        msg(&mut pc, Msg::ConvStart { lid: LID.into(), epoch: 1 }, now);
        msg(&mut pc, Msg::Block(blk(1, 1, PK::Tool, "Bash\t説明だけ")), now);
        msg(&mut pc, Msg::Ctx(proto::SideCtx { lid: LID.into(), used: 0, window: Some(200_000), basis: proto::CtxBasis::UsedUnknown }), now);
        let ctx = pc.detail(LID, 0).unwrap().context.unwrap();
        assert!(!ctx.used_known() && ctx.percent().is_none(), "不明は数字もバーも出さない");
        msg(&mut pc, Msg::Ctx(proto::SideCtx { lid: LID.into(), used: 100_000, window: Some(200_000), basis: proto::CtxBasis::Estimated }), now);
        let ctx = pc.detail(LID, 0).unwrap().context.unwrap();
        assert_eq!((ctx.percent(), ctx.basis, ctx.is_estimate()), (Some(50.0), proto::CtxBasis::Estimated, true), "窓が推定でもバーは出す（灰色・「推定」つき）");
        // 使った量が 20 万を超えた 100 万の推定は枠が必ず 100 万＝確かなウィンドウと同じ（推定の印を付けない）・20 万以下の 100 万の推定・20 万の推定は推定のまま
        msg(&mut pc, Msg::Ctx(proto::SideCtx { lid: LID.into(), used: 250_000, window: Some(1_000_000), basis: proto::CtxBasis::Estimated }), now);
        let ctx = pc.detail(LID, 0).unwrap().context.unwrap();
        assert_eq!((ctx.percent(), ctx.is_estimate()), (Some(25.0), false));
        msg(&mut pc, Msg::Ctx(proto::SideCtx { lid: LID.into(), used: 200_000, window: Some(1_000_000), basis: proto::CtxBasis::Estimated }), now);
        assert!(pc.detail(LID, 0).unwrap().context.unwrap().is_estimate(), "ちょうど 20 万は超えていない");
        msg(&mut pc, Msg::Ctx(proto::SideCtx { lid: LID.into(), used: 250_000, window: Some(200_000), basis: proto::CtxBasis::Estimated }), now);
        assert!(pc.detail(LID, 0).unwrap().context.unwrap().is_estimate(), "窓が 20 万の推定は推定のまま");
        msg(&mut pc, Msg::Ctx(proto::SideCtx { lid: LID.into(), used: 250_000, window: Some(1_000_000), basis: proto::CtxBasis::Exact }), now);
        assert!(!pc.detail(LID, 0).unwrap().context.unwrap().is_estimate());
    }

    fn up_smeta(now: Instant) -> (PcState, Vec<Effect>) {
        let mut pc = PcState::new("pc1", "自宅", now);
        let mut fx = pc.on_event(Event::State(State::Up), now);
        let mut c = caps_all();
        c.0.push("smeta".into());
        fx.extend(pc.on_event(Event::Msg(Msg::Caps(c)), now));
        (pc, fx)
    }

    fn meta(lid: &str, cwd: Option<&str>, created: Option<u64>) -> proto::SessionMeta {
        proto::SessionMeta { lid: lid.into(), cwd: cwd.map(String::from), created, branch: Some("main".into()) }
    }

    #[test]
    fn smeta_1_is_said_once_per_connection_and_only_to_a_receiver_that_has_the_cap() {
        let now = Instant::now();
        let (mut pc, fx) = up_smeta(now);
        assert_eq!(sends(&fx), vec!["sessions 10", "smeta 1", "cli dirs", "usage2"], "sessions の次に 1 回");
        assert!(pc.caps.as_ref().is_some_and(|c| c.can_smeta()));
        // 追う会話を替えても言い直さない
        let mut fx = vec![];
        pc.set_want(Some(LID.into()), &mut fx);
        assert!(!sends(&fx).contains(&"smeta 1"));
        // つなぎ直したら（新しい接続）言い直す
        pc.on_event(Event::State(State::Down), now);
        pc.on_event(Event::State(State::Up), now);
        let mut c = caps_all();
        c.0.push("smeta".into());
        let fx = pc.on_event(Event::Msg(Msg::Caps(c)), now);
        assert_eq!(sends(&fx).iter().filter(|s| **s == "smeta 1").count(), 1);
        // 言わないサーバーには送らない（知らない命令は接続ごと切られる）
        let (_, fx) = up(now);
        assert!(!sends(&fx).contains(&"smeta 1"));
    }

    /// cliacp 1 は sessions より先に 1 回・言わないサーバーへは送らない／cli kinds でサーバーの表の種類に名前と色が付き、
    /// 新しい会話の AI の並びは cli dirs の並び・始める行はその種類。
    #[test]
    fn cliacp_learns_the_receivers_kinds_and_new_sessions_follow_its_list() {
        let now = Instant::now();
        let mut pc = PcState::new("pc1", "自宅", now);
        pc.on_event(Event::State(State::Up), now);
        let mut c = caps_all();
        c.0.push("cliacp".into());
        let fx = pc.on_event(Event::Msg(Msg::Caps(c)), now);
        assert_eq!(sends(&fx), vec!["cliacp 1", "sessions 10", "cli dirs", "usage2"], "sessions より先に 1 回");
        let (_, fx) = up(now);
        assert!(!sends(&fx).contains(&"cliacp 1"), "言わない受け口には送らない（知らない命令は接続ごと切られる）");
        // 覚える前の種類は種類の字のまま（薄い字）
        assert_eq!(ai_of_kind("kimicli"), AiKind::Other("kimicli".into()));
        msg(&mut pc, Msg::CliKinds(vec![
            proto::CliKindInfo { kind: "ccli".into(), name: "Claude".into(), src: "claude".into(), light: [1, 2, 3], dark: [4, 5, 6] },
            proto::CliKindInfo { kind: "qwencli".into(), name: "Qwen Code".into(), src: "qwencli".into(), light: [0x5B, 0x3C, 0xC4], dark: [0xB9, 0xA6, 0xF5] },
        ]), now);
        assert_eq!(ai_of_kind("ccli"), AiKind::Claude, "今までの種類は今まで通り");
        assert_eq!(ai_of_kind("qwencli"), AiKind::Other("Qwen Code".into()));
        assert_eq!(ai_of_src("qwencli"), AiKind::Other("Qwen Code".into()), "一覧の係も同じ名前");
        assert_eq!(kind_of_ai(&AiKind::Other("Qwen Code".into())).as_deref(), Some("qwencli"));
        assert_eq!(kind_of_ai(&AiKind::Other("知らない".into())), None);
        assert_eq!(kind_of_ai(&AiKind::Antigravity).as_deref(), Some("gcli"));
        // ccli・xcli・gcli も表に覚える（ただし AiKind は今まで通り・色と名前の見た目は変えない）
        assert_eq!(m::other_ai(|a| a.kind == "ccli").map(|a| a.light), Some([1, 2, 3]), "ccli も覚える");
        // 新しい会話の AI の並び＝サーバーの cli dirs の並び（表の種類も）
        let dirs = proto::CliDirs {
            kinds: ["ccli", "qwencli", "xcli"].map(|k| proto::CliKind { kind: k.into(), auth: proto::CliAuth::Ready }).to_vec(),
            dirs: vec![proto::DirCand { name: "w".into(), path: "C:/w".into() }],
        };
        msg(&mut pc, Msg::CliDirs(dirs), now);
        let o = pc.new_options();
        let mut ais: Vec<AiKind> = Vec::new();
        for x in &o.models {
            if !ais.contains(&x.ai) {
                ais.push(x.ai.clone());
            }
        }
        assert_eq!(ais, [AiKind::Claude, AiKind::Other("Qwen Code".into()), AiKind::Codex]);
    }

    /// `clicap 1` は `cliacp 1` の後・sessions より先に 1 回・caps に clicap の無いサーバーへは送らない
    /// （cliacp だけのサーバーにも送らない＝綴りの似た別の語）。
    #[test]
    fn clicap_is_said_once_after_cliacp_and_only_to_receivers_that_offer_it() {
        let now = Instant::now();
        let hello = |extra: &[&str]| {
            let mut pc = PcState::new("pc1", "自宅", now);
            pc.on_event(Event::State(State::Up), now);
            let mut c = caps_all();
            c.0.extend(extra.iter().map(|w| w.to_string()));
            let fx = pc.on_event(Event::Msg(Msg::Caps(c)), now);
            sends(&fx).into_iter().map(String::from).collect::<Vec<_>>()
        };
        assert_eq!(hello(&["cliacp", "clicap"]), ["cliacp 1", "clicap 1", "sessions 10", "cli dirs", "usage2"]);
        assert_eq!(hello(&["clicap"]), ["clicap 1", "sessions 10", "cli dirs", "usage2"]);
        assert_eq!(hello(&["cliacp"]), ["cliacp 1", "sessions 10", "cli dirs", "usage2"], "clicap の無い受け口には言わない");
        let (_, fx) = up(now);
        assert!(!sends(&fx).contains(&"clicap 1"), "古い受け口には言わない（知らない命令は接続ごと切られる）");
    }

    /// `clicap` を言うサーバーにつないだ状態（`cap` の行を受けてよい接続）。
    fn up_clicap(now: Instant) -> PcState {
        let mut pc = PcState::new("pc1", "自宅", now);
        pc.on_event(Event::State(State::Up), now);
        let mut c = caps_all();
        c.0.push("clicap".into());
        pc.on_event(Event::Msg(Msg::Caps(c)), now);
        assert!(pc.caps.as_ref().is_some_and(|c| c.can_clicap()));
        pc
    }

    /// `cap <種類> …` の行を種類ごとに覚える・同じ種類は置き換え・知らない語は無し扱い。
    #[test]
    fn cap_lines_are_remembered_per_kind() {
        let now = Instant::now();
        let mut pc = up_clicap(now);
        let w = |k: &str, v: &str| (k.to_string(), proto::CapVal::Word(v.to_string()));
        msg(&mut pc, Msg::CliCap { kind: "capgcli".into(), keys: vec![w("login", "agy"), w("usg", "agy")] }, now);
        msg(&mut pc, Msg::CliCap { kind: "capcurcli".into(), keys: vec![w("login", "-"), w("usg", "acp")] }, now);
        assert_eq!((pc.ai_caps.login("capgcli"), pc.ai_caps.usg("capgcli")), (Some("agy"), Some("agy")));
        assert_eq!((pc.ai_caps.login("capcurcli"), pc.ai_caps.usg("capcurcli")), (Some("-"), Some("acp")));
        assert_eq!(pc.ai_caps.login("capnocli"), None, "表に無い種類");
        // 同じ種類は置き換え・知らない語（サーバーが新しい）・語でない値は無し扱い
        msg(&mut pc, Msg::CliCap { kind: "capgcli".into(), keys: vec![w("login", "future"), ("usg".into(), proto::CapVal::Bool(true))] }, now);
        assert_eq!((pc.ai_caps.login("capgcli"), pc.ai_caps.usg("capgcli")), (None, None));
        assert!(pc.ai_caps.has("capgcli"), "行は残る（鍵が使えなくても）");
    }

    /// 段②の直し(b): `cap` の行は caps に clicap を言う接続だけ受ける（言わないサーバーが送ってきても覚えない）。
    #[test]
    fn cap_lines_are_taken_only_from_a_connection_that_offers_clicap() {
        let now = Instant::now();
        let (mut old, _) = up(now);
        let w = |k: &str, v: &str| (k.to_string(), proto::CapVal::Word(v.to_string()));
        old.dirty = false;
        msg(&mut old, Msg::CliCap { kind: "ccli".into(), keys: vec![w("usg", "codex")] }, now);
        assert!(old.ai_caps.is_empty() && !old.dirty, "clicap を言わない受け口の表は捨てる");
        // caps が来る前（まだつながっていない）も捨てる
        let mut fresh = PcState::new("pc1", "自宅", now);
        msg(&mut fresh, Msg::CliCap { kind: "ccli".into(), keys: vec![w("usg", "codex")] }, now);
        assert!(fresh.ai_caps.is_empty());
        let mut new = up_clicap(now);
        new.dirty = false;
        msg(&mut new, Msg::CliCap { kind: "ccli".into(), keys: vec![w("usg", "codex")] }, now);
        assert_eq!(new.ai_caps.usg("ccli"), Some("codex"));
        assert!(new.dirty, "表が変わったので画面を作り直す（使用量・説明が変わる）");
    }

    /// 段②の直し(a): 表は接続ごと＝つながりが切れたら・つなぎ直したら捨てる（前の接続の表を次の接続へ持ち越さない）。
    #[test]
    fn the_table_is_dropped_when_the_link_drops_or_comes_back() {
        let now = Instant::now();
        let w = |k: &str, v: &str| (k.to_string(), proto::CapVal::Word(v.to_string()));
        let keys = || vec![w("usg", "claude")];
        let mut pc = up_clicap(now);
        msg(&mut pc, Msg::CliCap { kind: "ccli".into(), keys: keys() }, now);
        pc.on_event(Event::State(State::Down), now);
        assert!(pc.ai_caps.is_empty(), "切れたら捨てる");
        // つなぎ直し（Up の後の caps）でも、前の接続の表は空から始まる
        pc.on_event(Event::State(State::Up), now);
        let mut c = caps_all();
        c.0.push("clicap".into());
        pc.on_event(Event::Msg(Msg::Caps(c.clone())), now);
        assert!(pc.ai_caps.is_empty());
        msg(&mut pc, Msg::CliCap { kind: "ccli".into(), keys: keys() }, now);
        assert!(!pc.ai_caps.is_empty());
        // 切れずに caps が言い直された（hello）場合も空から
        pc.on_event(Event::Msg(Msg::Caps(c)), now);
        assert!(pc.ai_caps.is_empty(), "hello で空へ");
        // ウィンドウを戻した等のスレッドの作り直し・鍵の違いで切れた時も
        msg(&mut pc, Msg::CliCap { kind: "ccli".into(), keys: keys() }, now);
        pc.reset_link(now);
        assert!(pc.ai_caps.is_empty());
        let mut pc = up_clicap(now);
        msg(&mut pc, Msg::CliCap { kind: "ccli".into(), keys: keys() }, now);
        pc.on_event(Event::State(State::BadKey), now);
        assert!(pc.ai_caps.is_empty());
    }

    #[test]
    fn sm_lines_become_the_meta_of_listed_conversations_only_and_follow_the_list() {
        let now = Instant::now();
        let (mut pc, _) = up_smeta(now);
        let mut starred = session(LID2, "星の会話", 4);
        starred.starred = true;
        msg(&mut pc, Msg::Sessions(vec![session(LID, "会話A", 5), starred]), now);
        // 一覧に無い会話の素性は捨てる
        msg(&mut pc, Msg::Meta(meta(LID3, Some("C:/x"), Some(1))), now);
        assert!(pc.metas.is_empty());
        msg(&mut pc, Msg::Meta(meta(LID, Some("C:/Users/a/own-tools"), Some(1_000))), now);
        let v = pc.model_sessions();
        let a = v.iter().find(|s| s.id == LID).unwrap();
        assert_eq!(a.meta, Some(m::SessionMeta { cwd: Some("C:/Users/a/own-tools".into()), created_ms: Some(1_000), branch: Some("main".into()) }));
        assert!(!a.starred);
        let b = v.iter().find(|s| s.id == LID2).unwrap();
        assert!(b.starred && b.meta.is_none(), "星は一覧の印から・素性がまだ来ない会話は None");
        // 変わった時の差し替え
        msg(&mut pc, Msg::Meta(meta(LID, Some("~"), None)), now);
        assert_eq!(pc.model_sessions().iter().find(|s| s.id == LID).unwrap().meta.as_ref().unwrap().cwd.as_deref(), Some("~"));
        // 一覧から消えた会話の素性は捨てる
        msg(&mut pc, Msg::Sessions(vec![session(LID2, "星の会話", 4)]), now);
        assert!(pc.metas.is_empty());
        // 仮の行（始めたばかりの会話）に素性は無い
        assert!(pc.model_sessions().iter().all(|s| s.meta.is_none()));
    }

    #[test]
    fn the_list_preview_has_no_markdown_marks_but_the_stored_text_is_untouched() {
        let now = Instant::now();
        let (mut pc, _) = up(now);
        msg(&mut pc, Msg::Sessions(vec![session(LID, "会話A", 5)]), now);
        pc.set_want(Some(LID.into()), &mut vec![]);
        msg(&mut pc, Msg::ConvStart { lid: LID.into(), epoch: 1 }, now);
        let text = "| 🟩 **済みました** 🟩 |\n|:---:|\n\n**太字**の `説明` です";
        msg(&mut pc, Msg::Block(blk(1, 1, PK::Assistant, text)), now);
        let v = pc.model_sessions();
        assert_eq!(v[0].preview, "🟩 済みました 太字の 説明 です");
        // サーバーの字（会話の塊）はそのまま＝区切り線も ** も残る（ほかの仕組みが読む）
        assert_eq!(pc.convs.get(LID).unwrap().blocks[0].text, text);
    }

    #[test]
    fn auto_is_offered_only_from_the_receivers_table_in_the_order_plan_ask_auto() {
        let now = Instant::now();
        let (mut pc, _) = up(now);
        let dirs = proto::CliDirs {
            kinds: vec![proto::CliKind { kind: "ccli".into(), auth: proto::CliAuth::Ready }, proto::CliKind { kind: "xcli".into(), auth: proto::CliAuth::Ready }],
            dirs: vec![proto::DirCand { name: "作業".into(), path: "C:/w".into() }],
        };
        msg(&mut pc, Msg::CliDirs(dirs), now);
        let table = |kind: &str, perms: &[&str]| proto::CliOpts { kind: kind.into(), models: vec![proto::OptModel { id: "m".into(), name: "m".into(), efforts: vec![], def_effort: None }], def_model: Some("m".into()), perms: perms.iter().map(|s| s.to_string()).collect() };
        // Claude の表だけが auto を言う（サーバーの並びは plan が先でも、画面は 確認しながら・自動・計画）
        msg(&mut pc, Msg::CliOpts(table("ccli", &["plan", "auto", "ask"])), now);
        msg(&mut pc, Msg::CliOpts(table("xcli", &["ask", "plan"])), now);
        let o = pc.new_options();
        assert_eq!(o.permissions_of(&AiKind::Claude), [PermissionMode::Plan, PermissionMode::AskEach, PermissionMode::Auto]);
        assert_eq!(o.permissions_of(&AiKind::Codex), [PermissionMode::Plan, PermissionMode::AskEach], "表に無い AI には出さない");
        assert!(!o.permissions.contains(&PermissionMode::Auto), "全体の物（表の無い AI が使う）には入れない");
        // 表が auto を返さない時は、始める時に断る（決め打ちで送らない）
        assert_eq!(token_of_perm(PermissionMode::Auto), Some("auto"));
    }

    #[test]
    fn without_the_side_cap_the_sidebar_stays_as_before() {
        let now = Instant::now();
        let (mut pc, _) = up(now);
        msg(&mut pc, Msg::Sessions(vec![session(LID, "会話A", 5)]), now);
        pc.set_want(Some(LID.into()), &mut vec![]);
        msg(&mut pc, Msg::ConvStart { lid: LID.into(), epoch: 1 }, now);
        msg(&mut pc, Msg::Block(blk(1, 1, PK::Tool, "Bash\tテストを走らせる")), now);
        msg(&mut pc, Msg::Ctx(proto::SideCtx { lid: LID.into(), used: 1, window: Some(2), basis: Default::default() }), now);
        msg(&mut pc, Msg::Todo { lid: LID.into(), items: vec![proto::TodoItem { text: "x".into(), state: proto::TodoState::Pending }] }, now);
        msg(&mut pc, Msg::Term { lid: LID.into(), line: term(1, "ls", "out", true) }, now);
        let d = pc.detail(LID, 0).unwrap();
        assert!(d.context.is_none() && d.tasks.is_empty(), "side を言わない受け口の行は取らない");
        assert_eq!(d.terminal.len(), 1);
        assert_eq!((d.terminal[0].command.as_str(), d.terminal[0].output.as_str(), d.terminal[0].ok), ("テストを走らせる", "", None), "今までどおり Bash の説明");
    }

    #[test]
    fn open_on_pc_sends_front_and_shows_the_servers_word() {
        let now = Instant::now();
        let (mut pc, _) = up(now);
        msg(&mut pc, Msg::Sessions(vec![session(LID, "会話A", 5)]), now);
        let fx = pc.act_front(LID, now);
        assert_eq!(sends(&fx), vec![format!("front {LID}").as_str()]);
        let bands = |fx: &[Effect]| fx.iter().filter_map(|e| if let Effect::Band(b) = e { Some((b.text.clone(), b.ok)) } else { None }).collect::<Vec<_>>();
        assert_eq!(bands(&msg(&mut pc, Msg::Fronted { lid: LID.into(), word: "ok".into() }, now)), vec![("PC で前に出しました".to_owned(), true)]);
        // 効かない会話（CLI など）はサーバーの訳がそのまま帯に出る
        pc.act_front(LID, now);
        let b = bands(&msg(&mut pc, Msg::Fronted { lid: LID.into(), word: "cli".into() }, now));
        assert_eq!(b.len(), 1);
        assert!(b[0].0.contains("CLI") && !b[0].1, "{b:?}");
        // 答えが来なければ時間切れ
        pc.act_front(LID, now);
        assert!(pc.wake_after(now).is_some());
        let mut fx = vec![];
        pc.tick(now + SAY_WAIT + Duration::from_secs(1), &mut fx);
        assert!(bands(&fx).iter().any(|(t, ok)| t.contains("PC の答えが来ません") && !ok));
        // 会話のパネルが無いサーバー・つながっていない時は送らない
        let mut old = PcState::new("p", "p", now);
        old.on_event(Event::State(State::Up), now);
        assert!(sends(&old.act_front(LID, now)).is_empty());
        assert!(pc.act_front("local_bad", now).iter().all(|e| matches!(e, Effect::Band(b) if !b.ok)));
        // 一覧の会話に「PC で開く」のボタンが付く
        msg(&mut pc, Msg::ConvStart { lid: LID.into(), epoch: 1 }, now);
        msg(&mut pc, Msg::Block(blk(1, 1, PK::User, "やって")), now);
        assert!(pc.detail(LID, 0).unwrap().handoffs.contains(&m::HandoffAction::OpenOnPc { pc_id: "pc1".into() }));
    }

    #[test]
    fn open_in_terminal_only_on_a_topen_receiver_and_shows_how_it_opened() {
        let now = Instant::now();
        let (mut pc, _) = up(now);
        msg(&mut pc, Msg::Sessions(vec![session(LID, "会話A", 5)]), now);
        msg(&mut pc, Msg::ConvStart { lid: LID.into(), epoch: 1 }, now);
        msg(&mut pc, Msg::Block(blk(1, 1, PK::User, "やって")), now);
        let term = m::HandoffAction::OpenTerminal { pc_id: "pc1".into() };
        // topen を言わないサーバー: ボタンは出さず、押しても送らない（知らない命令で切られる）
        assert!(!pc.detail(LID, 0).unwrap().handoffs.contains(&term));
        let fx = pc.act_topen(LID, now);
        assert!(sends(&fx).is_empty() && fx.iter().all(|e| matches!(e, Effect::Band(b) if !b.ok)));
        msg(&mut pc, Msg::Caps({ let mut c = caps_all(); c.0.push("topen".into()); c }), now);
        assert!(pc.detail(LID, 0).unwrap().handoffs.contains(&term), "受け口が topen を言えば「ターミナルで開く」");
        assert_eq!(sends(&pc.act_topen(LID, now)), vec![format!("topen {LID} auto").as_str()]);
        let bands = |fx: &[Effect]| fx.iter().filter_map(|e| if let Effect::Band(b) = e { Some((b.text.clone(), b.ok)) } else { None }).collect::<Vec<_>>();
        let topened = |pc: &mut PcState, word: &str, how: Option<&str>| bands(&msg(pc, Msg::Topened { lid: LID.into(), word: word.into(), how: how.map(String::from) }, now));
        assert_eq!(topened(&mut pc, "ok", Some("fork")), vec![("別の会話として開きました（元の会話はそのまま）".to_owned(), true)]);
        assert_eq!(topened(&mut pc, "ok", Some("attach")), vec![("PC のターミナルで開きました（同じ会話）".to_owned(), true)]);
        assert_eq!(topened(&mut pc, "nocli", None), vec![("このAIはターミナルで続けられません".to_owned(), false)]);
        // 答えが来なければ時間切れ
        pc.act_topen(LID, now);
        assert!(pc.wake_after(now).is_some());
        let mut fx = vec![];
        pc.tick(now + SAY_WAIT + Duration::from_secs(1), &mut fx);
        assert!(bands(&fx).iter().any(|(t, ok)| t.contains("ターミナルが開いたか") && !ok));
        assert!(pc.act_topen("local_bad", now).iter().all(|e| matches!(e, Effect::Band(b) if !b.ok)));
    }

    #[test]
    fn link_states_map_to_pc_links() {
        let now = Instant::now();
        let mut pc = PcState::new("p", "自宅", now);
        assert_eq!(pc.pc_link(now), PcLink::Connecting);
        pc.on_event(Event::State(State::BadPin), now);
        assert!(matches!(pc.pc_link(now), PcLink::Down(w) if w.contains("証明書")));
        pc.on_event(Event::State(State::BadTime), now);
        assert!(matches!(pc.pc_link(now), PcLink::Down(w) if w.contains("時計")));
        pc.on_event(Event::State(State::Up), now);
        assert_eq!(pc.pc_link(now), PcLink::Connecting, "caps が来るまでは使えない");
        pc.on_event(Event::Msg(Msg::Caps(caps_all())), now);
        assert_eq!(pc.pc_link(now), PcLink::Connected);
        let d = proto::CliDirs { kinds: vec![proto::CliKind { kind: "ccli".into(), auth: proto::CliAuth::Expired }], dirs: vec![] };
        msg(&mut pc, Msg::CliDirs(d), now);
        assert_eq!(pc.pc_link(now), PcLink::LoginExpired);
        pc.on_event(Event::State(State::Down), now);
        assert!(matches!(pc.pc_link(now), PcLink::Down(_)));
    }

    // ---------------------------------------------------------------- 表示する CLI の会話の日数（cliall）

    fn up_cliall(now: Instant, days: u32) -> (PcState, Vec<Effect>) {
        let mut pc = PcState::new("pc1", "自宅", now);
        pc.set_cli_all_days(days);
        let mut fx = pc.on_event(Event::State(State::Up), now);
        let mut c = caps_all();
        c.0.push("cliallsel".into());
        fx.extend(pc.on_event(Event::Msg(Msg::Caps(c)), now));
        (pc, fx)
    }

    #[test]
    fn cliall_is_said_before_sessions_on_every_connection_with_the_setting() {
        let now = Instant::now();
        // 既定（0）も言う＝サーバーの config の既定に左右されない
        let (mut pc, fx) = up_cliall(now, 0);
        assert_eq!(sends(&fx), vec!["cliall 0", "sessions 10", "cli dirs", "usage2"], "一覧を頼む前に言う");
        // 毎フレームの見回りでは言い直さない
        let mut fx = vec![];
        pc.sync_cli_all(&mut fx);
        assert!(fx.is_empty());
        // つなぎ直したら（新しい接続は忘れている）設定の日数で言い直す
        pc.set_cli_all_days(7);
        pc.on_event(Event::State(State::Down), now);
        pc.on_event(Event::State(State::Up), now);
        let mut c = caps_all();
        c.0.push("cliallsel".into());
        let fx = pc.on_event(Event::Msg(Msg::Caps(c)), now);
        assert_eq!(sends(&fx)[0], "cliall 7");
        assert_eq!(sends(&fx).iter().filter(|s| s.starts_with("cliall")).count(), 1);
    }

    #[test]
    fn cliall_is_said_again_only_when_the_setting_changes_while_connected() {
        let now = Instant::now();
        let (mut pc, _) = up_cliall(now, 0);
        // (設定の日数, 言う行)。同じ日数を続けても言い直さない
        for (d, line) in [(3, Some("cliall 3")), (3, None), (30, Some("cliall 30")), (0, Some("cliall 0"))] {
            pc.set_cli_all_days(d);
            let mut fx = vec![];
            pc.sync_cli_all(&mut fx);
            assert_eq!(sends(&fx), line.into_iter().map(String::from).collect::<Vec<_>>(), "{d}");
            assert_eq!(pc.cli_all_sent, Some(d));
        }
        // 選び肢の外は 0 へ寄せる（言うとサーバーは接続ごと切る）
        pc.set_cli_all_days(2);
        assert_eq!(pc.cli_all_days, 0);
        pc.set_cli_all_days(365);
        assert_eq!(pc.cli_all_days, 0);
    }

    #[test]
    fn clisay_1_is_said_once_per_connection_after_cliall_and_before_sessions_and_only_to_a_server_that_has_clisay() {
        let now = Instant::now();
        let mut pc = PcState::new("pc1", "自宅", now);
        pc.set_cli_all_days(3);
        let mut fx = pc.on_event(Event::State(State::Up), now);
        let mut c = caps_all();
        c.0.extend(["cliallsel".into(), "clisay".into()]);
        fx.extend(pc.on_event(Event::Msg(Msg::Caps(c.clone())), now));
        assert_eq!(sends(&fx), vec!["cliall 3", "clisay 1", "sessions 10", "cli dirs", "usage2"]);
        // つなぎ直したら言い直す（接続ごと）
        pc.on_event(Event::State(State::Down), now);
        pc.on_event(Event::State(State::Up), now);
        let fx = pc.on_event(Event::Msg(Msg::Caps(c)), now);
        assert_eq!(sends(&fx).iter().filter(|s| **s == "clisay 1").count(), 1);
        // 言わないサーバー（cliallsel だけ・clisay なし）へは送らない
        let (_, fx) = up_cliall(now, 0);
        assert!(!sends(&fx).iter().any(|s| s.starts_with("clisay")), "{fx:?}");
    }

    #[test]
    fn cliall_is_never_said_to_a_server_that_does_not_have_cliallsel_or_while_down() {
        let now = Instant::now();
        // 言わないサーバー（古い版・Linux の conv-serve）: 設定が 30 日でも送らない
        let mut old = PcState::new("pc1", "自宅", now);
        old.set_cli_all_days(30);
        let mut fx = old.on_event(Event::State(State::Up), now);
        fx.extend(old.on_event(Event::Msg(Msg::Caps(caps_all())), now));
        assert!(!sends(&fx).iter().any(|s| s.starts_with("cliall")), "{fx:?}");
        let mut fx = vec![];
        old.sync_cli_all(&mut fx);
        assert!(fx.is_empty() && old.cli_all_sent.is_none());
        // つながっていない間は言えない（言ったことにしない）
        let mut down = PcState::new("p", "p", now);
        down.set_cli_all_days(1);
        let mut c = caps_all();
        c.0.push("cliallsel".into());
        down.on_event(Event::Msg(Msg::Caps(c)), now);
        let mut fx = vec![];
        down.sync_cli_all(&mut fx);
        assert!(fx.is_empty() && down.cli_all_sent.is_none());
    }

    // ---- 「もっと前を読む」（caps `cmore`）

    fn up_more(now: Instant, cmore: bool) -> PcState {
        let mut pc = PcState::new("pc1", "自宅", now);
        pc.on_event(Event::State(State::Up), now);
        let mut c = caps_all();
        if cmore {
            c.0.push("cmore".into());
        }
        pc.on_event(Event::Msg(Msg::Caps(c)), now);
        msg(&mut pc, Msg::Sessions(vec![session(LID, "会話", 5)]), now);
        pc.set_want(Some(LID.into()), &mut vec![]);
        msg(&mut pc, Msg::ConvStart { lid: LID.into(), epoch: 3 }, now);
        for s in 1..=80 {
            msg(&mut pc, Msg::Block(blk(3, s, PK::Assistant, &format!("x{s}"))), now);
        }
        msg(&mut pc, Msg::ConvState { epoch: 3, state: ConvState::Idle }, now);
        pc
    }

    fn older(seq: i64, text: &str) -> Msg {
        Msg::Older(proto::OlderBlock { epoch: 3, seq, kind: PK::User, ms: 1, text: text.into() })
    }

    fn texts(d: &m::SessionDetail) -> Vec<String> {
        d.blocks.iter().filter_map(|b| match &b.kind {
            m::BlockKind::User(t) | m::BlockKind::Assistant(t) => Some(t.clone()),
            _ => None,
        }).collect()
    }

    #[test]
    fn more_reads_older_blocks_into_the_head_and_keeps_numbers() {
        let now = Instant::now();
        let mut pc = up_more(now, true);
        assert_eq!(pc.detail(LID, 0).unwrap().more, Some(m::MoreView { busy: false, top: false, err: None, can: true }));
        let fx = pc.act_more(LID, now);
        assert_eq!(sends(&fx), vec![format!("cmore {LID} 3 1 80").as_str()], "今の一番古い通しより前を 80 個");
        assert!(pc.detail(LID, 0).unwrap().more.unwrap().busy, "読み込み中");
        assert!(sends(&pc.act_more(LID, now)).is_empty(), "返事待ちの間は頼み直さない");
        for s in -79..=0 {
            msg(&mut pc, older(s, &format!("y{s}")), now);
        }
        msg(&mut pc, older(5, "今ある通し"), now);
        msg(&mut pc, Msg::MoreEnd { epoch: 3, seq: 7, word: "more".into() }, now);
        assert!(pc.detail(LID, 0).unwrap().more.unwrap().busy, "頼んでいない通しの終わりは捨てる");
        msg(&mut pc, Msg::MoreEnd { epoch: 3, seq: 1, word: "more".into() }, now);
        let d = pc.detail(LID, 0).unwrap();
        let t = texts(&d);
        assert_eq!(t.len(), 160, "重なり（今ある通し）は捨てた");
        assert_eq!(t[0], "y-79");
        assert_eq!(t[79], "y0");
        assert_eq!(t[80], "x1", "前の方の後に今までの流れ");
        assert!(d.blocks[0].is_history() && !d.blocks[0].is_real(), "前の方は読んだ数に入れない（読んでいた所の目印には使う）");
        assert!(d.blocks[0].seq < d.blocks[79].seq, "通し番号の順");
        assert_eq!(d.more, Some(m::MoreView { busy: false, top: false, err: None, can: true }));
        // 次は前の方の頭から・始めまで読んだら頼まない
        let fx = pc.act_more(LID, now);
        assert_eq!(sends(&fx), vec![format!("cmore {LID} 3 -79 80").as_str()]);
        msg(&mut pc, older(-80, "始め"), now);
        msg(&mut pc, Msg::MoreEnd { epoch: 3, seq: -79, word: "top".into() }, now);
        let d = pc.detail(LID, 0).unwrap();
        assert_eq!(texts(&d)[0], "始め");
        assert_eq!(d.more, Some(m::MoreView { busy: false, top: true, err: None, can: false }), "最初まで読みました");
        assert!(sends(&pc.act_more(LID, now)).is_empty());
        // 流れの塊はそのまま後ろへ
        msg(&mut pc, Msg::Block(blk(3, 81, PK::User, "新")), now);
        assert_eq!(texts(&pc.detail(LID, 0).unwrap()).last().map(String::as_str), Some("新"));
        // 始め直し（新しい番）で前の方は捨てる
        msg(&mut pc, Msg::ConvStart { lid: LID.into(), epoch: 4 }, now);
        msg(&mut pc, Msg::Block(blk(4, 1, PK::User, "一")), now);
        let d = pc.detail(LID, 0).unwrap();
        assert_eq!(texts(&d), vec!["一"]);
        assert_eq!(d.more, Some(m::MoreView { busy: false, top: false, err: None, can: true }));
    }

    #[test]
    fn more_needs_the_cap_and_tells_failures() {
        let now = Instant::now();
        let mut pc = up_more(now, false);
        assert_eq!(pc.detail(LID, 0).unwrap().more, None, "cmore を言わない受け口では出さない");
        assert!(sends(&pc.act_more(LID, now)).is_empty(), "送らない（知らない命令で切られる）");
        let mut pc = up_more(now, true);
        pc.act_more(LID, now);
        msg(&mut pc, Msg::MoreEnd { epoch: 3, seq: 1, word: "bad".into() }, now);
        let mv = pc.detail(LID, 0).unwrap().more.unwrap();
        assert_eq!((mv.err.as_deref(), mv.can), (Some(more_why("bad").as_str()), true), "失敗の訳・押し直せる");
        // 返事が来ないまま MORE_WAIT
        pc.act_more(LID, now);
        pc.tick(now + MORE_WAIT, &mut vec![]);
        let mv = pc.detail(LID, 0).unwrap().more.unwrap();
        assert_eq!((mv.busy, mv.err.as_deref(), mv.can), (false, Some(more_why("timeout").as_str()), true));
        msg(&mut pc, Msg::MoreEnd { epoch: 3, seq: 1, word: "more".into() }, now);
        assert_eq!(pc.detail(LID, 0).unwrap().more.unwrap().err.as_deref(), Some(more_why("timeout").as_str()), "諦めた後の返事は使わない");
        // 読めない会話
        pc.act_more(LID, now);
        msg(&mut pc, Msg::MoreEnd { epoch: 3, seq: 1, word: "no".into() }, now);
        assert!(!pc.detail(LID, 0).unwrap().more.unwrap().can, "読めない会話は押し直しを勧めない");
    }

    #[test]
    fn more_keeps_at_most_keep_older() {
        let now = Instant::now();
        let mut pc = up_more(now, true);
        let mut low = 1i64;
        for _ in 0..(KEEP_OLDER / 80 + 2) {
            if sends(&pc.act_more(LID, now)).is_empty() {
                break;
            }
            for s in 1..=80 {
                msg(&mut pc, older(low - s, "z"), now);
            }
            msg(&mut pc, Msg::MoreEnd { epoch: 3, seq: low, word: "more".into() }, now);
            low -= 80;
        }
        let d = pc.detail(LID, 0).unwrap();
        assert_eq!(d.blocks.iter().filter(|b| b.is_history()).count(), KEEP_OLDER);
        let mv = d.more.clone().unwrap();
        assert_eq!(mv.err, Some(more_why("full")));
        assert!(!mv.can, "持ちきれない間は押せない");
        assert_eq!(texts(&d).last().map(String::as_str), Some("x80"), "流れの塊は捨てない");
    }

    // ---------------------------------------------------------------- 入力欄の上の候補（caps sug・sugv・cli sug）

    /// `sug` を言うサーバーにつないだ状態（`mwatch` つき）。会話 2 つが一覧にある。
    fn up_sug(now: Instant, sug: bool) -> PcState {
        let mut pc = PcState::new("pc1", "自宅", now);
        pc.on_event(Event::State(State::Up), now);
        let mut c = caps_mwatch();
        c.0.push("clicap".into());
        if sug {
            c.0.push("sug".into());
        }
        pc.on_event(Event::Msg(Msg::Caps(c)), now);
        msg(&mut pc, Msg::Sessions(vec![session(LID, "会話", 5), session(LID2, "別の会話", 4)]), now);
        pc
    }

    fn can_sug(pc: &mut PcState, lid: &str, on: bool, now: Instant) {
        msg(pc, Msg::CliCan { lid: lid.into(), can: proto::CliCan { send: true, sug: on, ..Default::default() } }, now);
    }

    fn sug_line(lid: &str, seq: i64, items: &[&str]) -> Msg {
        Msg::CliSug { lid: lid.into(), seq, items: items.iter().map(|s| s.to_string()).collect(), ai: false }
    }

    fn sug_of(pc: &PcState, lid: &str) -> Vec<String> {
        pc.detail(lid, 0).map(|d| d.sug).unwrap_or_default()
    }

    /// 元が AI の候補（`cli sug … ai …`）の行。
    fn sug_ai_line(lid: &str, seq: i64, item: &str) -> Msg {
        Msg::CliSug { lid: lid.into(), seq, items: vec![item.to_string()], ai: true }
    }

    fn sug_is_ai(pc: &PcState, lid: &str) -> bool {
        pc.detail(lid, 0).map(|d| d.sug_ai).unwrap_or(false)
    }

    /// AI の候補は台本の選び肢と同じ道（見ている会話だけ・can の語 sug・消す・床）で出て、元（sug_ai）が一緒に替わる。
    #[test]
    fn an_ai_candidate_is_marked_and_follows_the_same_rules_as_script_choices() {
        let now = Instant::now();
        let mut pc = up_sug(now, true);
        pc.set_wants(vec![LID.into()], &mut vec![]);
        msg(&mut pc, Msg::ConvStart { lid: LID.into(), epoch: 1 }, now);
        can_sug(&mut pc, LID, true, now);
        msg(&mut pc, Msg::Block(blk(1, 5, PK::Assistant, "完了しました。")), now);
        assert!(!sug_is_ai(&pc, LID), "候補が無い間は偽");
        msg(&mut pc, sug_ai_line(LID, 5, "テストを回して"), now);
        assert_eq!(sug_of(&pc, LID), ["テストを回して"]);
        assert!(sug_is_ai(&pc, LID), "元が AI の候補");
        // 台本の選び肢に替わると元も替わる（同じ通しでも）
        msg(&mut pc, sug_line(LID, 5, &["はい", "いいえ"]), now);
        assert_eq!(sug_of(&pc, LID), ["はい", "いいえ"]);
        assert!(!sug_is_ai(&pc, LID), "台本の選び肢は AI でない");
        msg(&mut pc, sug_ai_line(LID, 6, "続けて"), now);
        assert!(sug_is_ai(&pc, LID));
        // サーバーの「消す」で候補も元も消える
        msg(&mut pc, sug_line(LID, 6, &[]), now);
        assert!(sug_of(&pc, LID).is_empty() && !sug_is_ai(&pc, LID));
        // 送った＝消す・床以下の遅れた AI の行は取らない・新しい自分の発言の塊より前の通しの候補は取らない
        msg(&mut pc, Msg::Block(blk(1, 7, PK::Assistant, "完了しました。")), now);
        msg(&mut pc, sug_ai_line(LID, 7, "続けて"), now);
        pc.clear_sug_of(LID);
        assert!(sug_of(&pc, LID).is_empty() && !sug_is_ai(&pc, LID));
        msg(&mut pc, sug_ai_line(LID, 7, "遅れた"), now);
        assert!(sug_of(&pc, LID).is_empty(), "床の通しの AI の行は取らない");
        msg(&mut pc, Msg::Block(blk(1, 8, PK::User, "x")), now);
        msg(&mut pc, sug_line(LID, 7, &[]), now); // サーバーの「消す」で床を下ろす
        msg(&mut pc, sug_ai_line(LID, 7, "さらに遅れた"), now);
        assert!(sug_of(&pc, LID).is_empty(), "自分の発言の塊（8）より前の通し（7）の候補は取らない");
        // can の語 sug が無い会話・追っていない会話・sug を言わないサーバーには出ない
        can_sug(&mut pc, LID, false, now);
        msg(&mut pc, sug_ai_line(LID, 9, "出ない"), now);
        assert!(!sug_is_ai(&pc, LID) && sug_of(&pc, LID).is_empty());
        let mut old = up_sug(now, false);
        old.set_wants(vec![LID.into()], &mut vec![]);
        can_sug(&mut old, LID, true, now);
        msg(&mut old, sug_ai_line(LID, 1, "取らない"), now);
        assert!(old.convs.get(LID).is_none_or(|c| c.sug.is_none() && !c.sug_ai), "取らない（会話の控えも作らない）");
        // つながりの切れ・見る会話の外し・始め直しでも元が残らない
        let mut pc = up_sug(now, true);
        pc.set_wants(vec![LID.into()], &mut vec![]);
        msg(&mut pc, Msg::ConvStart { lid: LID.into(), epoch: 1 }, now);
        can_sug(&mut pc, LID, true, now);
        msg(&mut pc, Msg::Block(blk(1, 3, PK::Assistant, "完了しました。")), now);
        msg(&mut pc, sug_ai_line(LID, 3, "続けて"), now);
        assert!(sug_is_ai(&pc, LID));
        msg(&mut pc, Msg::ConvStart { lid: LID.into(), epoch: 2 }, now);
        assert!(!pc.convs[LID].sug_ai && pc.convs[LID].sug.is_none(), "始め直しで消える");
        msg(&mut pc, sug_ai_line(LID, 1, "また"), now);
        pc.on_event(Event::State(State::Down), now);
        assert!(!pc.convs[LID].sug_ai && pc.convs[LID].sug.is_none(), "切れたら消える");
    }

    #[test]
    fn sugv_is_said_only_to_a_receiver_that_says_sug_and_only_when_it_changes() {
        let now = Instant::now();
        // sug を言わないサーバーへは sugv を送らない（知らない命令で接続ごと切られる）
        let mut old = up_sug(now, false);
        let mut fx = vec![];
        old.set_wants(vec![LID.into()], &mut fx);
        assert_eq!(sends(&fx), vec![format!("watchset {LID}").as_str()]);
        assert_eq!(old.sug_v, None);
        assert!(!sends(&old.on_event(Event::Msg(Msg::Caps(caps_mwatch())), now)).contains(&"sugv 0"), "sug を言わない受け口へは 0 も送らない");
        // sug を言うサーバーへは、つないだ最初に 0 も 1 回言う（watchset より先）
        let mut fresh = PcState::new("pc1", "自宅", now);
        fresh.on_event(Event::State(State::Up), now);
        let mut c = caps_mwatch();
        c.0.push("sug".into());
        let s = sends(&fresh.on_event(Event::Msg(Msg::Caps(c)), now)).iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(s.iter().filter(|x| x.starts_with("sugv")).collect::<Vec<_>>(), ["sugv 0"], "{s:?}");
        // sug を言うサーバー: 入力欄が見えた（会話の枠が開いた）ら sugv 1 を watchset より先に・同じ間は言い直さない
        let mut pc = up_sug(now, true);
        assert_eq!(pc.sug_v, Some(0), "つないだ最初に 0 も 1 回言う（枠が開いていなくても）");
        let mut fx = vec![];
        pc.set_wants(vec![], &mut fx);
        assert!(sends(&fx).is_empty(), "変わらない間は言い直さない");
        pc.set_wants(vec![LID.into()], &mut fx);
        assert_eq!(sends(&fx), vec!["sugv 1".to_string(), format!("watchset {LID}")]);
        let mut fx = vec![];
        pc.set_wants(vec![LID.into(), LID2.into()], &mut fx);
        assert_eq!(sends(&fx), vec![format!("watchset {LID} {LID2}").as_str()], "枠が増えても sugv は言い直さない");
        // 全部閉じたら sugv 0
        let mut fx = vec![];
        pc.set_wants(vec![], &mut fx);
        assert_eq!(sends(&fx), vec!["sugv 0", "watchset -"]);
        assert_eq!(pc.sug_v, Some(0));
        // つなぎ直したら（新しい caps）言い直す
        pc.set_wants(vec![LID.into()], &mut vec![]);
        pc.on_event(Event::State(State::Down), now);
        assert_eq!(pc.sug_v, None, "切れたら忘れる");
        pc.on_event(Event::State(State::Up), now);
        let mut c = caps_mwatch();
        c.0.extend(["clicap".to_string(), "sug".to_string()]);
        let fx = pc.on_event(Event::Msg(Msg::Caps(c)), now);
        let s = sends(&fx);
        let (i_v, i_w) = (s.iter().position(|x| *x == "sugv 1"), s.iter().position(|x| x.starts_with("watchset")));
        assert!(i_v.is_some() && i_v < i_w, "つなぎ直しでも sugv 1 は watchset より先に言う: {s:?}");
        // ウィンドウを隠している間（主の接続が残る PC）は、会話の枠が開いていても 0 のまま
        pc.window_hidden = true;
        pc.sug_v = Some(0);
        let mut fx = vec![];
        pc.set_wants(vec![LID.into()], &mut fx);
        assert!(!sends(&fx).iter().any(|x| x.starts_with("sugv")), "{fx:?}");
    }

    // ---------------------------------------------------------------- 候補が出ない訳（caps sugw・sugv 2・cli sgw）

    /// `sug` と `sugw` を言うサーバーにつないだ状態。
    fn up_sug_why(now: Instant) -> PcState {
        let mut pc = PcState::new("pc1", "自宅", now);
        pc.on_event(Event::State(State::Up), now);
        let mut c = caps_mwatch();
        c.0.extend(["clicap".to_string(), "sug".to_string(), "sugw".to_string()]);
        pc.on_event(Event::Msg(Msg::Caps(c)), now);
        msg(&mut pc, Msg::Sessions(vec![session(LID, "会話", 5), session(LID2, "別の会話", 4)]), now);
        pc
    }

    fn why_line(lid: &str, seq: i64, word: Option<&str>) -> Msg {
        Msg::CliSugWhy { lid: lid.into(), seq, word: word.map(str::to_string) }
    }

    fn why_of(pc: &PcState, lid: &str) -> Option<String> {
        pc.detail(lid, 0).and_then(|d| d.sug_why)
    }

    /// 見ている・can が sug の会話を 1 本用意する。
    fn watch_for_why(pc: &mut PcState, now: Instant) {
        pc.set_wants(vec![LID.into()], &mut vec![]);
        msg(pc, Msg::ConvStart { lid: LID.into(), epoch: 1 }, now);
        can_sug(pc, LID, true, now);
        msg(pc, Msg::Block(blk(1, 5, PK::Assistant, "完了しました。")), now);
    }

    #[test]
    fn sugv_says_two_only_to_a_receiver_that_says_sugw_and_one_to_the_others() {
        let now = Instant::now();
        // sugw を言うサーバー: つないだ最初は 0・枠が開けば 2（watchset より先）・全部閉じたら 0・つなぎ直しで言い直す
        let mut pc = up_sug_why(now);
        assert_eq!(pc.sug_v, Some(0));
        let mut fx = vec![];
        pc.set_wants(vec![LID.into()], &mut fx);
        assert_eq!(sends(&fx), vec!["sugv 2".to_string(), format!("watchset {LID}")]);
        assert_eq!(pc.sug_v, Some(2));
        let mut fx = vec![];
        pc.set_wants(vec![LID.into(), LID2.into()], &mut fx);
        assert_eq!(sends(&fx), vec![format!("watchset {LID} {LID2}").as_str()], "枠が増えても言い直さない");
        let mut fx = vec![];
        pc.set_wants(vec![], &mut fx);
        assert_eq!(sends(&fx), vec!["sugv 0", "watchset -"]);
        pc.set_wants(vec![LID.into()], &mut vec![]);
        pc.on_event(Event::State(State::Down), now);
        assert_eq!(pc.sug_v, None, "切れたら忘れる");
        pc.on_event(Event::State(State::Up), now);
        let mut c = caps_mwatch();
        c.0.extend(["clicap".to_string(), "sug".to_string(), "sugw".to_string()]);
        let s = sends(&pc.on_event(Event::Msg(Msg::Caps(c)), now)).iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let (i_v, i_w) = (s.iter().position(|x| x == "sugv 2"), s.iter().position(|x| x.starts_with("watchset")));
        assert!(i_v.is_some() && i_v < i_w, "つなぎ直しでも sugv 2 は watchset より先: {s:?}");
        // sug だけのサーバー（sugw が無い）へは今まで通り 1
        let mut old = up_sug(now, true);
        let mut fx = vec![];
        old.set_wants(vec![LID.into()], &mut fx);
        assert_eq!(sends(&fx), vec!["sugv 1".to_string(), format!("watchset {LID}")], "sugw を言わない受け口へ 2 は送らない");
        assert_eq!(old.sug_v, Some(1));
    }

    #[test]
    fn the_reason_shows_only_for_a_watched_conversation_whose_can_says_sug_and_never_mixes_conversations() {
        let now = Instant::now();
        let mut pc = up_sug_why(now);
        pc.set_wants(vec![LID.into(), LID2.into()], &mut vec![]);
        msg(&mut pc, Msg::ConvStart { lid: LID.into(), epoch: 1 }, now);
        msg(&mut pc, Msg::ConvStart { lid: LID2.into(), epoch: 2 }, now);
        msg(&mut pc, Msg::Block(blk(1, 1, PK::Assistant, "どちらにしますか")), now);
        msg(&mut pc, Msg::Block(blk(2, 1, PK::Assistant, "続けますか")), now);
        msg(&mut pc, why_line(LID, 1, Some("agy")), now);
        msg(&mut pc, why_line(LID2, 1, Some("login")), now);
        assert!(why_of(&pc, LID).is_none() && why_of(&pc, LID2).is_none(), "can が来ていない会話には出さない（候補と同じ）");
        can_sug(&mut pc, LID, true, now);
        can_sug(&mut pc, LID2, false, now);
        assert_eq!(why_of(&pc, LID).as_deref(), Some("この会話では AI の候補は出ません：Antigravity の利用の許可がありません（設定で有効にできます）"));
        assert!(why_of(&pc, LID2).is_none(), "sug が偽の会話には出さない");
        can_sug(&mut pc, LID2, true, now);
        assert_eq!(why_of(&pc, LID2).as_deref(), Some("この会話では AI の候補は出ません：ログインが切れています"), "会話ごとに自分の訳");
        assert_eq!(why_of(&pc, LID).as_deref().map(|t| t.contains("Antigravity")), Some(true), "もう一方は変わらない");
        // 同じ語は変わらない・語が替われば替わる・「-」で消す（その会話だけ）
        msg(&mut pc, why_line(LID, 1, Some("retry")), now);
        assert_eq!(why_of(&pc, LID).as_deref(), Some("この会話では AI の候補は出ません：一時的な失敗のため、しばらく止めています（10 分後に再開）"));
        msg(&mut pc, why_line(LID, 1, None), now);
        assert!(why_of(&pc, LID).is_none());
        assert!(why_of(&pc, LID2).is_some());
        // 知らない語は持たない（出さない）。設定で自分が選んだ off・own はサーバーが訳にしないので、来ても出さない
        for w in ["zzz", "off", "own"] {
            msg(&mut pc, why_line(LID, 1, Some(w)), now);
            assert!(why_of(&pc, LID).is_none() && pc.convs[LID].sug_why.is_none(), "{w}");
        }
        msg(&mut pc, why_line(LID, 1, Some("zzz")), now);
        assert!(why_of(&pc, LID).is_none() && pc.convs[LID].sug_why.is_none());
        // 追っていない会話の行は取らない・外した会話の訳は消える
        let mut fx = vec![];
        pc.set_wants(vec![LID.into()], &mut fx);
        assert!(why_of(&pc, LID2).is_none(), "外した会話の訳は消える");
        msg(&mut pc, why_line(LID2, 1, Some("retry")), now);
        assert!(why_of(&pc, LID2).is_none(), "追っていない会話の行は取らない");
    }

    #[test]
    fn the_reason_is_ignored_by_a_receiver_without_sugw_and_never_sits_beside_a_candidate() {
        let now = Instant::now();
        let mut old = up_sug(now, true); // sug はあるが sugw が無い
        watch_for_why(&mut old, now);
        msg(&mut old, why_line(LID, 5, Some("agy")), now);
        assert!(old.convs[LID].sug_why.is_none() && why_of(&old, LID).is_none(), "sugw を言わない受け口の行は取らない");
        let mut none = up_sug(now, false); // sug も無い
        watch_for_why(&mut none, now);
        msg(&mut none, why_line(LID, 5, Some("agy")), now);
        assert!(why_of(&none, LID).is_none());
        // 候補がある間は訳を出さない（候補が先）・候補が消えれば出る
        let mut pc = up_sug_why(now);
        watch_for_why(&mut pc, now);
        msg(&mut pc, why_line(LID, 5, Some("quota")), now);
        assert!(why_of(&pc, LID).is_some());
        msg(&mut pc, sug_line(LID, 5, &["はい"]), now);
        assert!(why_of(&pc, LID).is_none() && sug_of(&pc, LID) == ["はい"], "候補がある間は訳は出ない");
        msg(&mut pc, sug_line(LID, 5, &[]), now);
        assert!(why_of(&pc, LID).is_some(), "候補が消えれば訳が出る（訳は別に持っている）");
    }

    #[test]
    fn the_reason_is_cleared_by_a_send_a_restart_a_disconnect_and_a_change_of_the_watched_conversations() {
        let now = Instant::now();
        let mut pc = up_sug_why(now);
        watch_for_why(&mut pc, now);
        msg(&mut pc, why_line(LID, 5, Some("login")), now);
        assert!(why_of(&pc, LID).is_some());
        pc.clear_sug_of(LID); // 送った＝番が替わる
        assert!(why_of(&pc, LID).is_none(), "送ったら前の返事の訳は消える");
        assert_eq!(pc.convs[LID].sug_why_floor, Some(5), "消した通しが床になる");
        msg(&mut pc, Msg::ConvStart { lid: LID.into(), epoch: 2 }, now);
        assert!(pc.convs[LID].sug_why_floor.is_none(), "始め直しで床も下りる");
        msg(&mut pc, why_line(LID, 1, Some("login")), now);
        assert!(pc.convs[LID].sug_why.is_some(), "始め直しの後の小さい通しの訳は取る");
        msg(&mut pc, Msg::ConvStart { lid: LID.into(), epoch: 3 }, now);
        assert!(pc.convs[LID].sug_why.is_none(), "始め直しで消える");
        msg(&mut pc, why_line(LID, 1, Some("login")), now);
        pc.on_event(Event::State(State::Down), now);
        assert!(pc.convs[LID].sug_why.is_none() && pc.convs[LID].sug_why_floor.is_none(), "切れたら消える");
    }

    /// 送った後に遅れて届いた古い訳は戻らない（候補の床と同じ）。サーバーの「-」で床が下りる・今の訳より古い通しは取らない・元の塊より後の自分の発言がある訳は取らない。
    #[test]
    fn a_late_reason_for_a_sent_or_older_reply_is_not_taken_until_the_receiver_clears() {
        let now = Instant::now();
        let mut pc = up_sug_why(now);
        watch_for_why(&mut pc, now); // 会話 LID・can の sug・塊 5
        msg(&mut pc, why_line(LID, 5, Some("agy")), now);
        assert!(why_of(&pc, LID).is_some());
        pc.clear_sug_of(LID); // 送った
        msg(&mut pc, why_line(LID, 5, Some("agy")), now);
        msg(&mut pc, why_line(LID, 4, Some("login")), now);
        assert!(why_of(&pc, LID).is_none(), "送った後に遅れて届いた古い訳（通し 5 以下）は戻らない");
        msg(&mut pc, Msg::Block(blk(1, 7, PK::Assistant, "次の返事")), now);
        msg(&mut pc, why_line(LID, 7, Some("login")), now);
        assert!(why_of(&pc, LID).as_deref().is_some_and(|t| t.contains("ログイン")), "次の返事（床より新しい通し）の訳は取る");
        msg(&mut pc, why_line(LID, 6, Some("old")), now);
        assert!(why_of(&pc, LID).as_deref().is_some_and(|t| t.contains("ログイン")), "今の訳より古い通しは取らない");
        // サーバーの「-」は通しに関わらず効き、床も下ろす
        msg(&mut pc, why_line(LID, 7, None), now);
        assert!(why_of(&pc, LID).is_none() && pc.convs[LID].sug_why_floor.is_none());
        msg(&mut pc, why_line(LID, 1, Some("quota")), now);
        assert!(why_of(&pc, LID).is_some(), "床が下りたので小さい通しの訳も取る");
        // 元の塊（7）より後の自分の発言が既にある＝遅れて来た古い訳は取らない
        msg(&mut pc, why_line(LID, 7, None), now);
        msg(&mut pc, Msg::Block(blk(1, 8, PK::User, "はい")), now);
        msg(&mut pc, why_line(LID, 7, Some("agy")), now);
        assert!(why_of(&pc, LID).is_none(), "自分の発言の塊（8）より前の通し（7）の訳は取らない");
        // 新しい自分の発言の塊で、出ていた訳も消える
        msg(&mut pc, why_line(LID, 8, None), now);
        msg(&mut pc, Msg::Block(blk(1, 9, PK::Assistant, "返事")), now);
        msg(&mut pc, why_line(LID, 9, Some("agy")), now);
        assert!(why_of(&pc, LID).is_some());
        msg(&mut pc, Msg::Block(blk(1, 10, PK::User, "また")), now);
        assert!(why_of(&pc, LID).is_none(), "新しい自分の発言の塊で消える");
        msg(&mut pc, why_line(LID, 9, Some("agy")), now);
        assert!(why_of(&pc, LID).is_none(), "消した通し以下の遅れた行は取らない");
    }

    #[test]
    fn sug_shows_only_for_a_watched_conversation_whose_can_says_sug_and_never_mixes_conversations() {
        let now = Instant::now();
        let mut pc = up_sug(now, true);
        pc.set_wants(vec![LID.into(), LID2.into()], &mut vec![]);
        msg(&mut pc, Msg::ConvStart { lid: LID.into(), epoch: 1 }, now);
        msg(&mut pc, Msg::ConvStart { lid: LID2.into(), epoch: 2 }, now);
        msg(&mut pc, Msg::Block(blk(1, 1, PK::Assistant, "どちらにしますか")), now);
        msg(&mut pc, Msg::Block(blk(2, 1, PK::Assistant, "続けますか")), now);
        msg(&mut pc, sug_line(LID, 1, &["A 案", "B 案"]), now);
        msg(&mut pc, sug_line(LID2, 1, &["はい", "いいえ"]), now);
        // `can` が来ていない会話は出さない（新しい機能＝今まで通りが無い）
        assert!(sug_of(&pc, LID).is_empty() && sug_of(&pc, LID2).is_empty());
        // `can` の語 sug が真の会話だけ出す・会話ごとに自分の候補（取り違えない）
        can_sug(&mut pc, LID, true, now);
        can_sug(&mut pc, LID2, false, now);
        assert_eq!(sug_of(&pc, LID), ["A 案", "B 案"]);
        assert!(sug_of(&pc, LID2).is_empty(), "sug が偽の会話には出さない");
        can_sug(&mut pc, LID2, true, now);
        assert_eq!(sug_of(&pc, LID2), ["はい", "いいえ"]);
        assert_eq!(sug_of(&pc, LID), ["A 案", "B 案"], "もう一方の会話の候補は変わらない");
        // 消す（空）は、その会話だけ
        msg(&mut pc, sug_line(LID, 1, &[]), now);
        assert!(sug_of(&pc, LID).is_empty());
        assert_eq!(sug_of(&pc, LID2), ["はい", "いいえ"]);
        // 追っていない会話の候補は取らない
        let mut fx = vec![];
        pc.set_wants(vec![LID.into()], &mut fx);
        assert!(sug_of(&pc, LID2).is_empty(), "外した会話の候補は消える");
        msg(&mut pc, sug_line(LID2, 2, &["x"]), now);
        assert!(sug_of(&pc, LID2).is_empty(), "追っていない会話の行は取らない");
    }

    #[test]
    fn sug_is_ignored_by_a_receiver_without_sug_and_cleared_by_a_new_user_block_a_send_a_restart_and_a_disconnect() {
        let now = Instant::now();
        // sug を言わないサーバーが送ってきても取らない
        let mut old = up_sug(now, false);
        old.set_wants(vec![LID.into()], &mut vec![]);
        msg(&mut old, Msg::ConvStart { lid: LID.into(), epoch: 1 }, now);
        can_sug(&mut old, LID, true, now);
        msg(&mut old, sug_line(LID, 1, &["はい"]), now);
        assert!(old.convs[LID].sug.is_none() && sug_of(&old, LID).is_empty());

        let mut pc = up_sug(now, true);
        pc.set_wants(vec![LID.into()], &mut vec![]);
        msg(&mut pc, Msg::ConvStart { lid: LID.into(), epoch: 1 }, now);
        can_sug(&mut pc, LID, true, now);
        msg(&mut pc, Msg::Block(blk(1, 5, PK::Assistant, "続けますか")), now);
        msg(&mut pc, sug_line(LID, 5, &["はい"]), now);
        assert_eq!(sug_of(&pc, LID), ["はい"]);
        // 元の塊より前の自分の発言（始めの塊の読み込み）では消さない
        msg(&mut pc, Msg::Block(blk(1, 3, PK::User, "前の発言")), now);
        assert_eq!(sug_of(&pc, LID), ["はい"], "古い発言の塊では消さない");
        // 新しい自分の発言の塊で消える
        msg(&mut pc, Msg::Block(blk(1, 6, PK::User, "はい")), now);
        assert!(sug_of(&pc, LID).is_empty());
        // 遅れて来た古い候補（元の塊より後の自分の発言が既にある）は取らない
        msg(&mut pc, sug_line(LID, 5, &["遅れた"]), now);
        assert!(sug_of(&pc, LID).is_empty(), "古い候補は取らない");
        msg(&mut pc, Msg::Block(blk(1, 9, PK::Assistant, "もう 1 つ")), now);
        msg(&mut pc, sug_line(LID, 9, &["A", "B"]), now);
        assert_eq!(sug_of(&pc, LID), ["A", "B"]);
        // 送った（文を送る頼み）で消える
        pc.clear_sug_of(LID);
        assert!(sug_of(&pc, LID).is_empty());
        // 始め直し・つながりの切れで消える
        msg(&mut pc, Msg::Block(blk(1, 12, PK::Assistant, "もう 1 つ")), now);
        msg(&mut pc, sug_line(LID, 12, &["A"]), now);
        assert_eq!(sug_of(&pc, LID), ["A"]);
        msg(&mut pc, Msg::ConvStart { lid: LID.into(), epoch: 2 }, now);
        assert!(pc.convs[LID].sug.is_none(), "始め直しで消える");
        msg(&mut pc, Msg::Block(blk(2, 1, PK::Assistant, "読み直した")), now);
        msg(&mut pc, sug_line(LID, 9, &["A"]), now);
        assert_eq!(sug_of(&pc, LID), ["A"]);
        pc.on_event(Event::State(State::Down), now);
        assert!(pc.convs[LID].sug.is_none(), "切れたら消える");
    }

    #[test]
    fn a_late_line_for_a_cleared_candidate_is_not_taken_until_the_receiver_clears_or_restarts() {
        let now = Instant::now();
        let mut pc = up_sug(now, true);
        pc.set_wants(vec![LID.into()], &mut vec![]);
        msg(&mut pc, Msg::ConvStart { lid: LID.into(), epoch: 1 }, now);
        can_sug(&mut pc, LID, true, now);
        msg(&mut pc, Msg::Block(blk(1, 5, PK::Assistant, "続けますか")), now);
        msg(&mut pc, sug_line(LID, 5, &["はい"]), now);
        assert_eq!(sug_of(&pc, LID), ["はい"]);
        // 送った＝消す・消した通し（5）以下の遅れた行は取らない（出し直さない）
        pc.clear_sug_of(LID);
        assert!(sug_of(&pc, LID).is_empty());
        assert_eq!(pc.convs[LID].sug_floor, Some(5));
        msg(&mut pc, sug_line(LID, 5, &["はい"]), now);
        msg(&mut pc, sug_line(LID, 4, &["x"]), now);
        assert!(sug_of(&pc, LID).is_empty(), "床以下の行は取らない");
        // 床より新しい通し（次の返事）は取る
        msg(&mut pc, Msg::Block(blk(1, 7, PK::Assistant, "どちらにしますか")), now);
        msg(&mut pc, sug_line(LID, 7, &["A", "B"]), now);
        assert_eq!(sug_of(&pc, LID), ["A", "B"]);
        // 新しい自分の発言の塊で消えた候補の通しも床になる
        msg(&mut pc, Msg::Block(blk(1, 8, PK::User, "A")), now);
        assert!(sug_of(&pc, LID).is_empty());
        assert_eq!(pc.convs[LID].sug_floor, Some(7));
        msg(&mut pc, sug_line(LID, 7, &["遅れた"]), now);
        assert!(sug_of(&pc, LID).is_empty());
        // 消していない候補が無い時の送りは床を変えない
        pc.clear_sug_of(LID);
        assert_eq!(pc.convs[LID].sug_floor, Some(7));
        // サーバーの「消す」（通しに関わらず）は床を下ろす＝次の候補は小さい通しでも取る
        msg(&mut pc, sug_line(LID, 7, &[]), now);
        assert_eq!(pc.convs[LID].sug_floor, None);
        msg(&mut pc, Msg::Block(blk(1, 9, PK::Assistant, "次の返事")), now);
        msg(&mut pc, sug_line(LID, 9, &["C"]), now);
        assert_eq!(sug_of(&pc, LID), ["C"]);
        // 番の始め直し（通しは 1 から振り直される）も床を下ろす
        pc.clear_sug_of(LID);
        assert_eq!(pc.convs[LID].sug_floor, Some(9));
        msg(&mut pc, Msg::ConvStart { lid: LID.into(), epoch: 2 }, now);
        assert_eq!(pc.convs[LID].sug_floor, None);
        msg(&mut pc, Msg::Block(blk(2, 1, PK::Assistant, "読み直した")), now);
        msg(&mut pc, sug_line(LID, 1, &["D"]), now);
        assert_eq!(sug_of(&pc, LID), ["D"], "始め直した後は小さい通しも取る");
        // つながりの切れでも下ろす
        pc.clear_sug_of(LID);
        assert_eq!(pc.convs[LID].sug_floor, Some(1));
        pc.on_event(Event::State(State::Down), now);
        assert_eq!(pc.convs[LID].sug_floor, None);
    }
}
