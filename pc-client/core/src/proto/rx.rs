//! 受ける行の型（「打つ・押す・始める」側の返事・知らせ）。スマホの Conv・Reply・Choice・Files と同じ読み（入出力なし）。
//!
//! 形の違う行は `None`（呼ぶ側 `proto::parse` が読み飛ばす）。字は UTF-8 の base64url（空は `.`）。

use super::{lower_word, num, unb64, valid_lid, Msg};
use base64::Engine;
use serde_json::Value;

fn word_ok(s: &str) -> bool {
    lower_word(s, 12)
}

fn valid_live(k: &str) -> bool {
    super::send::is_live_kind(k)
}

fn valid_agent(k: &str) -> bool {
    super::send::is_agent_kind(k)
}

/// `-` か会話のカードの番号。ok の時は番号が要る・ok でない時は番号が無い（スマホの形の照らし）。
fn lid_or_dash(s: &str) -> Option<Option<String>> {
    if s == "-" {
        Some(None)
    } else if valid_lid(s) {
        Some(Some(s.to_string()))
    } else {
        None
    }
}

// ---------------------------------------------------------------- 会話の番（cb・cs を会話へ振り分ける）

/// サーバーが言った「番 → 会話」の表。`cb <番> …`・`cs <番> …` は番だけを持ち、どの会話の物かは `conv <local_id> <番> start` で知る。
/// サーバー（caps `mwatch`）は 1 本の接続で複数の会話を追い、**番は接続の中で会話をまたいで重ならない**＝番だけで会話が決まる。
/// 古いサーバーは 1 本の接続に 1 会話だけ（新しい `conv` の行で前の会話は止まる）。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Epochs(Vec<(String, u32)>);

impl Epochs {
    /// `conv <lid> <番> start` を受けた。`multi`＝複数の会話を追うサーバー（false なら前の会話は止まったので捨てる）。
    /// 同じ会話の始め直しは新しい番に替わる（古い番の塊は読み捨てる）・同じ番を別の会話が名乗ったら新しい方。
    pub fn start(&mut self, lid: &str, epoch: u32, multi: bool) {
        if !multi {
            self.0.clear();
        }
        self.0.retain(|(l, e)| l != lid && *e != epoch);
        self.0.push((lid.to_owned(), epoch));
    }

    /// この番の塊・様子がどの会話の物か（始めの行より前・古い番は None＝読み捨てる）。
    pub fn lid_of(&self, epoch: u32) -> Option<&str> {
        self.0.iter().find(|(_, e)| *e == epoch).map(|(l, _)| l.as_str())
    }

    /// この会話の始めの行を受けている（今追っている）か。
    /// その会話の今の番（`cmore` に添える）。
    pub fn epoch_of(&self, lid: &str) -> Option<u32> {
        self.0.iter().rev().find(|(l, _)| l == lid).map(|(_, e)| *e)
    }

    pub fn has(&self, lid: &str) -> bool {
        self.0.iter().any(|(l, _)| l == lid)
    }

    /// 追う集合から外れた会話を捨てる。
    pub fn keep(&mut self, f: impl Fn(&str) -> bool) {
        self.0.retain(|(l, _)| f(l));
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

// ---------------------------------------------------------------- 会話へ打った訳

/// `csaid <local_id> <語> <候補の頭|.>`: 打った訳（語は ok・gone・ro・unsafe・noadd・running・busy・stop・nohint・noq・…）。
/// 頭は送れた時（ok）だけ・灰色の候補を送った時の先頭 20 字。
pub fn parse_csaid(p: &[&str]) -> Option<Msg> {
    if p.len() != 4 || !valid_lid(p[1]) || !word_ok(p[2]) {
        return None;
    }
    let head = if p[3] == "." { None } else { hint_text(p[3]) };
    // nomodel の head＝元のモデルの名前
    Some(Msg::Csaid { lid: p[1].to_string(), word: p[2].to_string(), head: if p[2] == "ok" || p[2] == "nomodel" { head } else { None } })
}

/// `cfwdd <送り元 local_id> <送り先 local_id> <語>`: 転送の訳（欄は 4 つ・番号の形と語の形が違えば捨てる）。
pub fn parse_cfwdd(p: &[&str]) -> Option<Msg> {
    if p.len() != 4 || !valid_lid(p[1]) || !valid_lid(p[2]) || !word_ok(p[3]) {
        return None;
    }
    Some(Msg::Cfwdd { from: p[1].to_string(), to: p[2].to_string(), word: p[3].to_string() })
}

/// 灰色の候補の頭（空・長い・制御の字・書式の字・壊れた字は None）。スマホの `Reply.hintText`。
fn hint_text(b: &str) -> Option<String> {
    if b.len() > 128 {
        return None;
    }
    let t = unb64(b)?;
    let n = t.encode_utf16().count() - usize::from(t.ends_with('…'));
    if t.is_empty() || n > 20 {
        return None;
    }
    let bad = |c: char| c.is_control() || c == '\u{2028}' || c == '\u{2029}' || c == '\u{FFFD}' || super::send::is_format_char(c);
    if t.chars().any(bad) {
        return None;
    }
    Some(t)
}

/// `said <番号> <語>`: 返事のカード（say・hint）の訳。
pub fn parse_said(p: &[&str]) -> Option<Msg> {
    if p.len() != 3 || !word_ok(p[2]) {
        return None;
    }
    Some(Msg::Said { id: num(p[1])?, word: p[2].to_string() })
}

/// `hinted <語>`: 前に出ている会話の灰色の候補の訳。
pub fn parse_hinted(p: &[&str]) -> Option<Msg> {
    if p.len() != 2 || !word_ok(p[1]) {
        return None;
    }
    Some(Msg::Hinted(p[1].to_string()))
}

/// `answer <番号> <n> <語>`: choose の訳。
pub fn parse_answer(p: &[&str]) -> Option<Msg> {
    if p.len() != 4 || p[2].len() != 1 || !p[2].as_bytes()[0].is_ascii_digit() || !word_ok(p[3]) {
        return None;
    }
    Some(Msg::Answer { id: num(p[1])?, n: p[2].parse().ok()?, word: p[3].to_string() })
}

// ---------------------------------------------------------------- 選択肢・返事のカード

/// 選択肢のボタンの数の上限。
pub const MAX_OPTIONS: usize = 4;
/// `replies` の並びの上限。
pub const MAX_REPLIES: usize = 8;

/// `choices …`: 出ている問い。`kind` が None（options が空）＝出ている問いが無い。
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub id: u64,
    pub kind: Option<String>,
    pub at: u64,
    pub title: String,
    pub question: String,
    pub options: Vec<String>,
}

impl Choice {
    pub fn none(&self) -> bool {
        self.options.is_empty()
    }
}

/// `choices <番号> none` か `choices <番号> <種類> <時刻> <会話の名前> <問い> <選択肢 1〜4>`。
pub fn parse_choices(p: &[&str]) -> Option<Msg> {
    if p.len() < 3 {
        return None;
    }
    let id = num(p[1])?;
    if p.len() == 3 && p[2] == "none" {
        return Some(Msg::Choices(Choice { id, kind: None, at: 0, title: String::new(), question: String::new(), options: vec![] }));
    }
    let kind_ok = !p[2].is_empty() && p[2].len() <= 16 && p[2].bytes().all(|c| c.is_ascii_lowercase() || c == b'_');
    if p.len() < 7 || p.len() > 6 + MAX_OPTIONS || !kind_ok {
        return None;
    }
    let (title, question) = (unb64(p[4])?, unb64(p[5])?);
    let mut options = vec![];
    for o in &p[6..] {
        let t = unb64(o)?;
        if t.is_empty() {
            return None;
        }
        options.push(t);
    }
    Some(Msg::Choices(Choice { id, kind: Some(p[2].to_string()), at: num(p[3])?, title, question, options }))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplyKind {
    /// 区切りの箱（wrap_up）。
    WrapUp,
    /// 問い（AskUserQuestion の4択）。
    Ask,
    /// 読むだけの返事。
    Reply,
}

/// 返事のカード（`reply …`）。
#[derive(Debug, Clone, PartialEq)]
pub struct Reply {
    pub id: u64,
    pub kind: ReplyKind,
    /// 出した時刻（PC の時計の ms）。
    pub at: u64,
    /// 区切り線の四角の色の印（g・b・y・o・r・p・n・w・k・- など）。
    pub mark: char,
    pub title: String,
    pub summary: String,
    pub question: String,
    pub body: String,
    /// ボタン（0〜4。読むだけの返事には無い）。
    pub options: Vec<String>,
}

impl Reply {
    /// 利用者の返事が要る（ボタンがある・会話の名前に ❓）。
    pub fn needs_answer(&self) -> bool {
        !self.options.is_empty() || self.title.contains('❓')
    }
}

/// `reply <番号> <種類> <時刻> <色> <名前> <要約> <問い> <本文> <釦 0〜4>`。
pub fn parse_reply(p: &[&str]) -> Option<Msg> {
    if p.len() < 9 || p.len() > 9 + MAX_OPTIONS {
        return None;
    }
    let kind = match p[2] {
        "wrap_up" => ReplyKind::WrapUp,
        "ask" => ReplyKind::Ask,
        "reply" => ReplyKind::Reply,
        _ => return None,
    };
    let mark = match p[4].as_bytes() {
        [c] if c.is_ascii_lowercase() || *c == b'-' => *c as char,
        _ => return None,
    };
    let (title, summary, question, body) = (unb64(p[5])?, unb64(p[6])?, unb64(p[7])?, unb64(p[8])?);
    let mut options = vec![];
    for o in &p[9..] {
        let t = unb64(o)?;
        if t.is_empty() {
            return None;
        }
        options.push(t);
    }
    if kind == ReplyKind::Reply && !options.is_empty() {
        return None;
    }
    Some(Msg::Reply(Reply { id: num(p[1])?, kind, at: num(p[3])?, mark, title, summary, question, body, options }))
}

/// `replies <番号…>|-`: 今出ているカードの並び（新しい順）。
pub fn parse_replies(p: &[&str]) -> Option<Msg> {
    if p.len() < 2 || p.len() - 1 > MAX_REPLIES {
        return None;
    }
    if p.len() == 2 && p[1] == "-" {
        return Some(Msg::Replies(vec![]));
    }
    p[1..].iter().map(|s| num(s)).collect::<Option<Vec<_>>>().map(Msg::Replies)
}

/// カードの会話（`rmeta` の 3 つ目）。
#[derive(Debug, Clone, PartialEq)]
pub enum ReplyConv {
    /// `-`: アプリの会話に見当たらない（会話のパネルにはボタンが出ない）。
    Missing,
    /// `?`: 分からない。
    Unknown,
    /// カードの会話の番号。
    Lid(String),
}

/// `rmeta <番号> <会話の札の番号|-|?> <釦ごとの注釈 0〜4>`。
pub fn parse_rmeta(p: &[&str]) -> Option<Msg> {
    if p.len() < 3 || p.len() > 3 + MAX_OPTIONS {
        return None;
    }
    let conv = match p[2] {
        "-" => ReplyConv::Missing,
        "?" => ReplyConv::Unknown,
        s if valid_lid(s) => ReplyConv::Lid(s.to_string()),
        _ => return None,
    };
    let notes = p[3..].iter().map(|s| unb64(s)).collect::<Option<Vec<_>>>()?;
    Some(Msg::ReplyMeta { id: num(p[1])?, conv, notes })
}

/// `rother <番号>`: 自分の言葉も受けるカードの印。
pub fn parse_rother(p: &[&str]) -> Option<Msg> {
    if p.len() != 2 {
        return None;
    }
    Some(Msg::ReplyOther { id: num(p[1])? })
}

// ---------------------------------------------------------------- エージェント

/// `agents` の値（0 未導入・1 使える・2 入っているがログインしていない・3 ログイン切れ＝試せる）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentState {
    Missing,
    Ready,
    NoLogin,
    Expired,
}

impl AgentState {
    /// 使える物に数える（未導入だけが使えない）。
    pub fn usable(self) -> bool {
        self != AgentState::Missing
    }
}

/// `agents <種類>,<0|1|2|3> …`（`agents -`＝無い）。種類は claude・gemini・codex・local・gcli。
pub fn parse_agents(p: &[&str]) -> Option<Msg> {
    if p.len() < 2 || p.len() > 7 {
        return None;
    }
    if p.len() == 2 && p[1] == "-" {
        return Some(Msg::Agents(vec![]));
    }
    let mut out: Vec<(String, AgentState)> = vec![];
    for t in &p[1..] {
        let (k, v) = t.split_once(',')?;
        if !(valid_agent(k) || k == "gcli") || out.iter().any(|(x, _)| x == k) {
            return None;
        }
        let st = match v {
            "0" => AgentState::Missing,
            "1" => AgentState::Ready,
            "2" => AgentState::NoLogin,
            "3" => AgentState::Expired,
            _ => return None,
        };
        out.push((k.to_string(), st));
    }
    Some(Msg::Agents(out))
}

/// `anewed <種類> <local_id|-> <語>`: エージェントと始めた訳（ok の時だけ番号がある）。
pub fn parse_anewed(p: &[&str]) -> Option<Msg> {
    if p.len() != 4 || !valid_agent(p[1]) || !word_ok(p[3]) {
        return None;
    }
    let lid = lid_or_dash(p[2])?;
    if (p[3] == "ok") == lid.is_none() {
        return None;
    }
    Some(Msg::Anewed { kind: p[1].to_string(), lid, word: p[3].to_string() })
}

// ---------------------------------------------------------------- ファイル

/// `fsaved <番号> <語> <場所の b64|.>`: 置いた訳（ok の時だけ場所がある・場所は 500 字まで・制御の字なし）。
pub fn parse_fsaved(p: &[&str]) -> Option<Msg> {
    if p.len() != 4 || p[1].len() > 9 || !p[1].bytes().all(|c| c.is_ascii_digit()) || p[1].is_empty() || !word_ok(p[2]) {
        return None;
    }
    let path = if p[3] == "." {
        None
    } else {
        if p[3].len() > 2000 {
            return None;
        }
        let s = unb64(p[3])?;
        if s.is_empty() || s.chars().count() > 500 || s.chars().any(|c| c < ' ') {
            return None;
        }
        Some(s)
    };
    if (p[2] == "ok") != path.is_some() {
        return None;
    }
    Some(Msg::Fsaved { id: p[1].parse().ok()?, word: p[2].to_string(), path })
}

// ---------------------------------------------------------------- CLI の会話

/// 種類ごとのログインの様子（`cli dirs` の種類の後ろの印）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CliAuth {
    /// 印なし。
    Ready,
    /// `!`: 入っているがログインしていない（sessions 9 の接続だけ）。
    NoLogin,
    /// `~`: ログイン切れ（試せる・sessions 10 の接続だけ）。
    Expired,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CliKind {
    /// ccli・xcli・gcli。
    pub kind: String,
    pub auth: CliAuth,
}

/// 作業フォルダの候補。
#[derive(Debug, Clone, PartialEq)]
pub struct DirCand {
    /// 短い名前。
    pub name: String,
    pub path: String,
}

/// `cli dirs …`: 始められる CLI と作業フォルダの候補。
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CliDirs {
    pub kinds: Vec<CliKind>,
    pub dirs: Vec<DirCand>,
}

impl CliDirs {
    pub fn has(&self, kind: &str) -> bool {
        self.kinds.iter().any(|k| k.kind == kind)
    }
}

/// 作業フォルダの候補の数の上限（サーバーの LIVE_DIRS）。
pub const MAX_DIRS: usize = 16;

/// `cli dirs <種類[!|~],…|-> <名前の b64>,<道の b64> …|-`。
fn parse_cli_dirs(p: &[&str]) -> Option<Msg> {
    if p.len() < 4 || p.len() - 3 > MAX_DIRS {
        return None;
    }
    let mut d = CliDirs::default();
    if p[2] != "-" {
        for k in p[2].split(',') {
            let (name, auth) = match k.as_bytes().last() {
                Some(b'!') => (&k[..k.len() - 1], CliAuth::NoLogin),
                Some(b'~') => (&k[..k.len() - 1], CliAuth::Expired),
                _ => (k, CliAuth::Ready),
            };
            if !valid_live(name) || d.has(name) {
                return None;
            }
            d.kinds.push(CliKind { kind: name.to_string(), auth });
        }
    }
    if !(p.len() == 4 && p[3] == "-") {
        for t in &p[3..] {
            let (n, path) = t.split_once(',')?;
            let (n, path) = (unb64(n)?, unb64(path)?);
            if n.is_empty() || path.is_empty() {
                return None;
            }
            d.dirs.push(DirCand { name: n, path });
        }
    }
    Some(Msg::CliDirs(d))
}

/// サーバーの表で知った CLI の会話の種類 1 つ（`cli kinds`・caps `cliacp`）。色は (R, G, B)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliKindInfo {
    /// ccli・xcli・gcli・gemcli…（`send::is_live_kind` の形）。
    pub kind: String,
    /// 画面の名前（Claude・Gemini・Qwen Code…・40 字まで）。
    pub name: String,
    /// 一覧の担当（`sessions` の 6 つ目の欄と同じ形）。
    pub src: String,
    /// 明るい画面の色（白い地と 4.5:1 以上＝サーバーの試験が見る）。
    pub light: [u8; 3],
    /// 暗い画面の色。
    pub dark: [u8; 3],
}

fn rgb_of(s: &str) -> Option<[u8; 3]> {
    if s.len() != 6 || !s.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let v = u32::from_str_radix(s, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

/// `cli kinds <種類>,<名前の b64>,<係>,<明るい画面の色>,<暗い画面の色> …`（形が 1 つでも違えば行ごと読まない）。
fn parse_cli_kinds(p: &[&str]) -> Option<Msg> {
    if p.len() < 3 || p.len() - 2 > 64 {
        return None;
    }
    let mut out: Vec<CliKindInfo> = Vec::new();
    for t in &p[2..] {
        let f: Vec<&str> = t.split(',').collect();
        if f.len() != 5 || !valid_live(f[0]) || !lower_word(f[2], 12) || out.iter().any(|k| k.kind == f[0]) {
            return None;
        }
        let name = unb64(f[1])?;
        if name.is_empty() || name.chars().count() > 40 || name.chars().any(char::is_control) {
            return None;
        }
        out.push(CliKindInfo { kind: f[0].to_string(), name, src: f[2].to_string(), light: rgb_of(f[3])?, dark: rgb_of(f[4])? });
    }
    Some(Msg::CliKinds(out))
}

// ---------------------------------------------------------------- 種類ごとの「できる事の表」（cap・caps `clicap`）

/// `cap` の 1 行の上限（字）・鍵の数・種類の数（種類の数は端末の表の置き場が見る）。
pub const CAP_LINE_MAX: usize = 900;
pub const CAP_KEYS_MAX: usize = 32;
pub const CAP_KINDS_MAX: usize = 64;
/// 値の型 `Text`（鍵名が `_t` で終わる物だけ）を戻した字数の上限。
pub const CAP_TEXT_MAX: usize = 120;

/// `cap` の値の型。真偽 `0|1`・語 `[a-z0-9_-]{1,16}`・数 0〜9999・文（b64url・パディングなし・UTF-8）・語のリスト（`,` 区切り）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapType {
    Bool,
    Word,
    Num,
    Text,
    List,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CapVal {
    Bool(bool),
    Word(String),
    Num(u16),
    Text(String),
    List(Vec<String>),
}

/// 端末が知っている `cap` の鍵と型（**知らない鍵は捨てる**）。後の段の鍵はここへ足す。
/// `login`＝ログインの印の担当（claude・codex・gemini・agy・-）・`usg`＝使用量の群（claude・codex・agy・acp・-）。
/// `perm`＝権限の型（ask・auto・plan の部分集合）・`pk`＝許可の種類の上限（allow_once・allow_session・allow_always・reject_once・reject_always の部分集合・正は問いごとの `cli permk`）・
/// `ask`＝問いの形（choice・text・multi の部分集合か `-`）・`pd_ask_t`／`pd_auto_t`／`pd_plan_t`＝新しい会話の画面の権限の型ごとの説明（文）。
/// `side`＝右のサイドバーの出し物（ctx・todo・term の部分集合か `-`）・`diff`＝道具の差分を出すか・`plan`＝計画の承認のカードを出すか・
/// `topen`＝ターミナルで開く道（attach・resume・fork の部分集合か `-`）・`mdl`＝モデルを替える道（table・session・none）・`sl`＝「/」の一覧を出す所（new・conv の部分集合か `-`）・
/// `cont`＝続き方（resume・none）・`orch`＝オーケストラの語（boost・swarm の部分集合か `-`）・`stop`＝止められるか・`files`＝ファイルを添えられるか・`q`＝預かりの持ち主（srv・own・none）。
pub const CAP_KEYS: &[(&str, CapType)] = &[
    ("login", CapType::Word),
    ("usg", CapType::Word),
    ("perm", CapType::List),
    ("pk", CapType::List),
    ("ask", CapType::List),
    ("pd_ask_t", CapType::Text),
    ("pd_auto_t", CapType::Text),
    ("pd_plan_t", CapType::Text),
    ("side", CapType::List),
    ("diff", CapType::Bool),
    ("plan", CapType::Bool),
    ("topen", CapType::List),
    ("mdl", CapType::Word),
    ("sl", CapType::List),
    ("cont", CapType::Word),
    ("orch", CapType::List),
    ("stop", CapType::Bool),
    ("files", CapType::Bool),
    ("q", CapType::Word),
];

fn cap_key_ok(k: &str) -> bool {
    let b = k.as_bytes();
    (1..=16).contains(&b.len()) && b[0].is_ascii_lowercase() && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'_')
}

fn cap_word_ok(s: &str) -> bool {
    (1..=16).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_' || c == b'-')
}

fn cap_val(ty: CapType, v: &str) -> Option<CapVal> {
    match ty {
        CapType::Bool => match v {
            "0" => Some(CapVal::Bool(false)),
            "1" => Some(CapVal::Bool(true)),
            _ => None,
        },
        CapType::Word => cap_word_ok(v).then(|| CapVal::Word(v.to_string())),
        CapType::Num => (v.len() <= 4 && v.bytes().all(|c| c.is_ascii_digit())).then(|| v.parse().ok()).flatten().map(CapVal::Num),
        CapType::Text => {
            if v.is_empty() || !v.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-') {
                return None;
            }
            let s = String::from_utf8(base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(v).ok()?).ok()?;
            (!s.is_empty() && s.chars().count() <= CAP_TEXT_MAX).then_some(CapVal::Text(s))
        }
        CapType::List => {
            let items: Vec<&str> = v.split(',').collect();
            items.iter().all(|w| cap_word_ok(w)).then(|| CapVal::List(items.iter().map(|w| w.to_string()).collect()))
        }
    }
}

/// `cap <種類> <鍵>=<値> …`（`known` の鍵と型で読む・`parse_cap` は `CAP_KEYS`）。
/// 行ごと捨てるのは、種類名が `cli kinds` の種類の形に合わない時・1 行 900 字・32 鍵を超えた時だけ。
/// 知らない鍵・形の違う飾り・値の型の違う鍵は、その鍵だけ無し扱い（同じ鍵が 2 度来たら先の方）。
pub fn parse_cap_with(p: &[&str], known: &[(&str, CapType)]) -> Option<Msg> {
    if p.len() < 2 || !valid_live(p[1]) {
        return None;
    }
    if p.iter().map(|t| t.len()).sum::<usize>() + p.len() - 1 > CAP_LINE_MAX {
        return None;
    }
    let toks: Vec<&str> = p[2..].iter().copied().filter(|t| !t.is_empty()).collect();
    if toks.len() > CAP_KEYS_MAX {
        return None;
    }
    let mut keys: Vec<(String, CapVal)> = Vec::new();
    for t in toks {
        let Some((k, v)) = t.split_once('=') else { continue };
        if !cap_key_ok(k) || keys.iter().any(|(x, _)| x == k) {
            continue;
        }
        let Some(&(_, ty)) = known.iter().find(|(n, _)| *n == k) else { continue };
        // 文は鍵名が `_t` で終わる物だけ（それ以外の鍵は文の型にしない）
        if (ty == CapType::Text) != k.ends_with("_t") {
            continue;
        }
        if let Some(val) = cap_val(ty, v) {
            keys.push((k.to_string(), val));
        }
    }
    Some(Msg::CliCap { kind: p[1].to_string(), keys })
}

/// `cap` の行を読む（`proto::parse` から・端末が知っている鍵 `CAP_KEYS` で）。
pub fn parse_cap(p: &[&str]) -> Option<Msg> {
    parse_cap_with(p, CAP_KEYS)
}

// ---------------------------------------------------------------- 会話のカードごとの「できる事」（can・caps `clicap`）

/// `can` の 1 行の上限（字）。
pub const CAN_LINE_MAX: usize = 900;
/// 端末がカードの `can` を持つ数の上限（一覧 `sessions` の件数の上限と同じ）。
pub const CAN_MAX: usize = super::MAX_LIST_V4;

/// `can <local_id> <語,…|->` でサーバーが言う、会話のカード 1 枚の「できる事」（`clicap 1` を言った接続にだけ・変わったカードだけ来る）。
/// 語 `send`・`via_orca`・`via_borrow`・`slash`・`model`・`topen`・`perm`・`stop`・`files`・`sug`・`proj`・`arch`（知らない語は捨てる・来なかった語は偽）。
/// **状態（待機中か・考え中か）は印（sessions の印 `o`・`b`）が持つ**＝ここは「そのカードの種類・経路で出来るか」。端末は印と食い違えば厳しい方（両方真の時だけ真）で使う。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CliCan {
    /// 文を送れるカード（種類・経路）。
    pub send: bool,
    /// 送る道が Orca 経由（今の端末は覚えるだけ）。
    pub via_orca: bool,
    /// 送る道が「借りる」（今の端末は覚えるだけ）。
    pub via_borrow: bool,
    /// 「/」の一覧を使える。
    pub slash: bool,
    /// モデルを替えられる（今の PC 版には会話の中でモデルを替える操作が無い＝覚えるだけ）。
    pub model: bool,
    /// 「ターミナルで開く」を使える。
    pub topen: bool,
    /// 許可・計画の問いへ答えられる。
    pub perm: bool,
    /// 止められる。
    pub stop: bool,
    /// ファイルを添えて送れる（📎）。
    pub files: bool,
    /// 入力欄の上に候補を出せる（caps `sug`）。`files` の後ろの語。
    pub sug: bool,
    /// 手で分けるプロジェクトへ入れられる（caps `proj`・サーバーが proj を言う時、一覧に出したカードの全種類に付く＝種類ごとの鍵は無い）。`sug` の後ろの語。
    pub proj: bool,
    /// 会話をアーカイブできる・戻せる（caps `arch`・サーバーが arch を言う時、一覧に出したカードの全種類に付く＝種類ごとの鍵は無い）。`proj` の後ろの語。
    pub arch: bool,
}

/// `can` の語の形（`[a-z0-9_]{1,16}`）。
fn can_word_ok(s: &str) -> bool {
    (1..=16).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
}

/// `can <local_id> <語,…|->`（語が 1 つも無いカードは `-`）。会話のカードの番号の形・欄の数（3）・1 行 900 字・語の形（空の語・大文字・17 字以上は行ごと捨てる）を見る。
/// 知らない語は捨てる（同じ語が 2 度来ても 1 つ）。`-` は他の語と混ぜない。
pub fn parse_can(p: &[&str]) -> Option<Msg> {
    if p.len() != 3 || !valid_lid(p[1]) {
        return None;
    }
    if p.iter().map(|t| t.len()).sum::<usize>() + p.len() - 1 > CAN_LINE_MAX {
        return None;
    }
    let mut can = CliCan::default();
    if p[2] != "-" {
        for w in p[2].split(',') {
            if !can_word_ok(w) {
                return None;
            }
            match w {
                "send" => can.send = true,
                "via_orca" => can.via_orca = true,
                "via_borrow" => can.via_borrow = true,
                "slash" => can.slash = true,
                "model" => can.model = true,
                "topen" => can.topen = true,
                "perm" => can.perm = true,
                "stop" => can.stop = true,
                "files" => can.files = true,
                "sug" => can.sug = true,
                "proj" => can.proj = true,
                "arch" => can.arch = true,
                _ => {}
            }
        }
    }
    Some(Msg::CliCan { lid: p[1].to_string(), can })
}

/// `cli did <local_id> perm|stop <語>` の何について。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CliDid {
    Perm,
    Stop,
    /// `clidlg <会話> close` の訳（サーバー・`cli did <会話> dlg <語>`）。
    Dlg,
}

/// `cli permk` の種類で PC 版が読む物（サーバーの ACP_PERM_KINDS・以前の allow_session と断る一言の印 note）。
pub const PERM_KINDS: [&str; 6] = ["allow_once", "allow_session", "allow_always", "reject_once", "reject_always", "note"];

/// サーバーの `cli …` の行を読む（p[0] は `cli`）。
pub fn parse_cli(p: &[&str]) -> Option<Msg> {
    match *p.get(1)? {
        "dirs" => parse_cli_dirs(p),
        "kinds" => parse_cli_kinds(p),
        "mkdird" => {
            // cli mkdird <結果> <作った道 b64url|->（ok・exists は道が付き・ほかは付かない）
            if p.len() != 4 || !word_ok(p[2]) {
                return None;
            }
            let path = if p[3] == "-" {
                None
            } else {
                Some(unb64(p[3]).filter(|s| !s.is_empty() && !s.chars().any(char::is_control))?)
            };
            if matches!(p[2], "ok" | "exists") != path.is_some() {
                return None;
            }
            Some(Msg::CliMkdird { result: p[2].to_string(), path })
        }
        "newed" => {
            // cli newed <種類> <local_id|-> <語>
            if p.len() != 5 || !valid_live(p[2]) || !word_ok(p[4]) {
                return None;
            }
            let lid = lid_or_dash(p[3])?;
            if (p[4] == "ok") == lid.is_none() {
                return None;
            }
            Some(Msg::CliNewed { kind: p[2].to_string(), lid, word: p[4].to_string() })
        }
        "did" => {
            if p.len() != 5 || !valid_lid(p[2]) || !word_ok(p[4]) {
                return None;
            }
            let what = match p[3] {
                "perm" => CliDid::Perm,
                "stop" => CliDid::Stop,
                "dlg" => CliDid::Dlg,
                _ => return None,
            };
            Some(Msg::CliDid { lid: p[2].to_string(), what, word: p[4].to_string() })
        }
        "perm" => {
            // cli perm <local_id> <p番|-> <字|.>（字＝「道具<TAB>中身」・番が無い時は字も無い）
            if p.len() != 5 || !valid_lid(p[2]) || !(p[3] == "-" || super::send::rid_ok(p[3])) {
                return None;
            }
            let text = unb64(p[4])?;
            if (p[3] == "-") != text.is_empty() {
                return None;
            }
            Some(Msg::CliPerm { lid: p[2].to_string(), rid: (p[3] != "-").then(|| p[3].to_string()), text })
        }
        "permk" => {
            // cli permk <local_id> <p番> <種類,…>（サーバー・その問いで選べる選び肢・問いの行の前に来る）。
            // サーバーの許可のフックの問いは allow_once・allow_session・reject_once と、断る一言を受ける印 note。知らない種類は読み捨てる
            if p.len() != 5 || !valid_lid(p[2]) || !super::send::rid_ok(p[3]) || p[4].is_empty() {
                return None;
            }
            let kinds: Vec<String> = PERM_KINDS.iter().filter(|k| p[4].split(',').any(|x| x == **k)).map(|k| k.to_string()).collect();
            Some(Msg::CliPermKinds { lid: p[2].to_string(), rid: p[3].to_string(), kinds })
        }
        "draft" => {
            // cli draft <local_id> <字|.>（止まった訳は ⚠ で始まる）
            if p.len() != 4 || !valid_lid(p[2]) {
                return None;
            }
            Some(Msg::CliDraft { lid: p[2].to_string(), text: unb64(p[3])? })
        }
        "sug" => parse_cli_sug(p),
        "sgw" => parse_cli_sgw(p),
        "opts" => parse_cli_opts(p),
        _ => None,
    }
}

// ---------------------------------------------------------------- 入力欄の上の候補（caps `sug`）

/// 候補の数・1 件の字数（サーバーの上限と同じ・越える行は行ごと捨てる）。
pub const SUG_MAX: usize = 4;
pub const SUG_CHARS: usize = 40;

/// `cli sug <local_id> <通し> pick|ai <b64url>[,<b64url>…]`（候補）か `cli sug <local_id> <通し> - -`（消す）。
/// 欄の数（6）・カードの番号の形・符号つきの通し・種類（`pick`・`ai` か `-`）・候補の形（1〜4 件・1 件 1〜40 字・制御の字なし・同じ字は 1 つ）を見る。
/// 形の違う行は**行ごと捨てる**（一部だけ読まない）。知らない種類の語（段③で足す物）も行ごと捨てる。
fn parse_cli_sug(p: &[&str]) -> Option<Msg> {
    if p.len() != 6 || !valid_lid(p[2]) {
        return None;
    }
    let seq = super::snum(p[3])?;
    let ai = p[4] == "ai";
    let items = match (p[4], p[5]) {
        ("-", "-") => Vec::new(),
        ("pick" | "ai", list) => {
            let parts: Vec<&str> = list.split(',').collect();
            if parts.len() > SUG_MAX {
                return None;
            }
            let mut items: Vec<String> = Vec::new();
            for b in parts {
                if b == "." {
                    return None; // 空の候補は無い
                }
                let t = unb64(b)?;
                let t = t.trim();
                if t.is_empty() || t.chars().count() > SUG_CHARS || t.chars().any(|c| c.is_control() || c == '\u{FFFD}') {
                    return None;
                }
                if !items.iter().any(|x| x == t) {
                    items.push(t.to_owned());
                }
            }
            items
        }
        _ => return None,
    };
    Some(Msg::CliSug { lid: p[2].to_string(), seq, items, ai })
}

// ---------------------------------------------------------------- 候補が出ない訳（caps `sugw`）

/// 押す前に出す頭の 1 行（画面の文）。詳しい文は `sug_why_full`。
pub fn sug_why_head() -> &'static str {
    crate::i18n::t("sugw.head")
}

/// 訳の語（サーバーが決める・形は小文字 1〜16 字）→ 画面の文（一般の用語・短く）。知らない語は None（出さない）。
/// 設定で自分が選んだ off・own はサーバーが訳にしない（語が無い＝出さない）。
pub fn sug_why_text(word: &str) -> Option<&'static str> {
    use crate::i18n::t;
    Some(match word {
        "agy" => t("sugw.agy"),
        "out" => t("sugw.out"),
        "noplan" => t("sugw.noplan"),
        "nocli" => t("sugw.nocli"),
        "login" => t("sugw.login"),
        "old" => t("sugw.old"),
        "unsafe" => t("sugw.unsafe"),
        "shell" => t("sugw.shell"),
        "paused" => t("sugw.paused"),
        "retry" => t("sugw.retry"),
        "quota" => t("sugw.quota"),
        "cver" => t("sugw.cver"),
        "nostop" => t("sugw.nostop"),
        "dead" => t("sugw.dead"),
        "missed" => t("sugw.missed"),
        _ => return None,
    })
}

/// 押すと出る詳しい 1 行「この会話では AI の候補は出ません：○○」。知らない語は None。
pub fn sug_why_full(word: &str) -> Option<String> {
    sug_why_text(word).map(|t| if crate::i18n::lang() == crate::i18n::Lang::En { format!("{}: {t}", sug_why_head()) } else { format!("{}：{t}", sug_why_head()) })
}

/// `cli sgw <local_id> <通し> <訳の語>` か `cli sgw <local_id> <通し> -`（消す）。欄の数（5）・カードの番号の形・符号つきの通し・語の形（小文字 1〜16 字）を見る。形の違う行は行ごと捨てる。
fn parse_cli_sgw(p: &[&str]) -> Option<Msg> {
    if p.len() != 5 || !valid_lid(p[2]) {
        return None;
    }
    let seq = super::snum(p[3])?;
    let word = match p[4] {
        "-" => None,
        w if (1..=16).contains(&w.len()) && w.bytes().all(|b| b.is_ascii_lowercase()) => Some(w.to_string()),
        _ => return None,
    };
    Some(Msg::CliSugWhy { lid: p[2].to_string(), seq, word })
}

/// 許可の問いの字（「道具<TAB>中身」）→（道具, 中身）。
pub fn perm_parts(text: &str) -> (&str, &str) {
    text.split_once('\t').unwrap_or((text, ""))
}

// ---------------------------------------------------------------- 選択肢の表（cli opts・サーバー）

/// 表の中の 1 つのモデル。
#[derive(Debug, Clone, PartialEq)]
pub struct OptModel {
    pub id: String,
    /// 表示名（40 字まで・空なら id）。
    pub name: String,
    /// 選べる強さ。
    pub efforts: Vec<String>,
    /// そのモデルの既定の強さ（efforts の中の 1 つ）。
    pub def_effort: Option<String>,
}

/// `cli opts <種類> <JSON の base64url>` の中身。
#[derive(Debug, Clone, PartialEq)]
pub struct CliOpts {
    pub kind: String,
    pub models: Vec<OptModel>,
    /// 既定のモデルの id（models の中の 1 つ）。
    pub def_model: Option<String>,
    /// 選べる権限の型（ask＝毎回聞く・plan＝計画だけ）。
    pub perms: Vec<String>,
}

pub const OPTS_MODELS_MAX: usize = 16;
pub const OPTS_EFFORTS_MAX: usize = 8;
pub const OPTS_NAME_MAX: usize = 40;
/// 表の行の base64 の長さの上限（サーバーは行を 6000 字までに収める）。
pub const OPTS_B64_MAX: usize = 8192;

impl CliOpts {
    pub fn model(&self, id: &str) -> Option<&OptModel> {
        self.models.iter().find(|m| m.id == id)
    }

    /// そのモデル（None＝既定のモデル）で選べる強さ。モデルが表に無ければ空。
    pub fn efforts_for(&self, model: Option<&str>) -> &[String] {
        match model.or(self.def_model.as_deref()).and_then(|id| self.model(id)) {
            Some(m) => &m.efforts,
            None => &[],
        }
    }

    /// 選んだ値が表の中か（サーバーの `opts_ok` と同じ・None が「既定」）。表がまだ空の間は model・effort が None の時だけ通る。
    /// 画面が「始める」を灰色にする目安（最後に決めるのはサーバー＝外れは `badopt`）。
    pub fn allows(&self, model: Option<&str>, effort: Option<&str>, perm: &str) -> bool {
        if !self.perms.iter().any(|p| p == perm) {
            return false;
        }
        if self.models.is_empty() {
            return model.is_none() && effort.is_none();
        }
        if model.is_some_and(|m| self.model(m).is_none()) {
            return false;
        }
        effort.is_none_or(|e| self.efforts_for(model).iter().any(|x| x == e))
    }
}

/// 表示名: 制御の字・向きを変える字・幅の無い字を消し・空白は 1 つに・40 字まで（サーバーの `opts_clean_name`）。
fn opt_name(s: &str) -> String {
    const ZERO_WIDTH: &str = "ㅤᅟᅠ⠀឴឵᠎ﾠ\u{ad}͏؜";
    let mut out = String::new();
    for c in s.chars() {
        if ZERO_WIDTH.contains(c) || super::send::is_format_char(c) || ('\u{e000}'..='\u{f8ff}').contains(&c) {
            continue;
        }
        out.push(if c.is_control() || c == '\u{2028}' || c == '\u{2029}' || c.is_whitespace() { ' ' } else { c });
    }
    let t = out.split(' ').filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    t.chars().take(OPTS_NAME_MAX).collect::<String>().trim().to_string()
}

fn opt_value(v: Option<&Value>) -> Option<String> {
    let s = v?.as_str()?;
    super::send::opt_value_ok(s).then(|| s.to_string())
}

/// `cli opts <種類> <JSON の b64>`。形が違えば None（種類・base64・JSON・最上位が object でない）。
/// 欄の値は照らし直す: 形の合わないモデル・段・権限は捨てる（行ごと捨てない）・重なりは先の物・数の上限を越える分は捨てる・
/// 知らない欄は読み飛ばす・def_model が models に無ければ None・def_effort が efforts に無ければ None。
fn parse_cli_opts(p: &[&str]) -> Option<Msg> {
    if p.len() != 4 || !valid_live(p[2]) || p[3].len() > OPTS_B64_MAX || p[3].is_empty() {
        return None;
    }
    if !p[3].bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-') {
        return None;
    }
    let raw = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(p[3]).ok()?;
    let root: Value = serde_json::from_slice(&raw).ok()?;
    let root = root.as_object()?;
    let mut models: Vec<OptModel> = vec![];
    if let Some(list) = root.get("models").and_then(Value::as_array) {
        for m in list {
            if models.len() >= OPTS_MODELS_MAX {
                break;
            }
            let Some(m) = m.as_object() else { continue };
            let Some(id) = opt_value(m.get("id")) else { continue };
            if models.iter().any(|x| x.id == id) {
                continue;
            }
            let name = m.get("name").and_then(Value::as_str).map(opt_name).unwrap_or_default();
            let mut efforts: Vec<String> = vec![];
            if let Some(es) = m.get("efforts").and_then(Value::as_array) {
                for e in es {
                    if let Some(ev) = opt_value(Some(e)) {
                        if !efforts.contains(&ev) && efforts.len() < OPTS_EFFORTS_MAX {
                            efforts.push(ev);
                        }
                    }
                }
            }
            let def_effort = opt_value(m.get("def_effort")).filter(|d| efforts.contains(d));
            models.push(OptModel { name: if name.is_empty() { id.clone() } else { name }, id, efforts, def_effort });
        }
    }
    let def_model = opt_value(root.get("def_model")).filter(|d| models.iter().any(|m| &m.id == d));
    let mut perms: Vec<String> = vec![];
    if let Some(ps) = root.get("perms").and_then(Value::as_array) {
        for o in ps {
            if let Some(s) = o.as_str() {
                if super::send::opt_perm_ok(s) && !perms.iter().any(|x| x == s) {
                    perms.push(s.to_string());
                }
            }
        }
    }
    Some(Msg::CliOpts(CliOpts { kind: p[2].to_string(), models, def_model, perms }))
}

// ---------------------------------------------------------------- 「/」の一覧（サーバー）

/// 「/」の一覧の1つ（スキル・組み込みの命令）。
#[derive(Debug, Clone, PartialEq)]
pub struct SlashItem {
    /// 名前（`/` の後ろ・英数字と `_.:-`）。
    pub name: String,
    /// 説明の頭（60 字まで）。
    pub head: String,
    /// 絞り込みに使う引き金の言葉（説明の「…」）。
    pub keys: String,
    /// 種類（u＝この PC のスキル・p＝作業フォルダのスキル・b＝組み込み）。
    pub kind: char,
}

fn slash_name_ok(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty()
        && b.len() <= 64
        && b[0].is_ascii_alphanumeric()
        && b.iter().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.' | b':' | b'-'))
}

/// 一覧の数の上限（サーバーの `SLASH_MAX`）。
pub const SLASH_MAX: usize = 200;

/// `slash <local_id|-> <印|-> <名前,頭,引き金,種類 …|=|->`: 「/」の一覧。`=`＝こちらが持っている印と同じ（中身は来ない・`items` は None）・
/// `-`＝一覧が無い（エージェントの会話・CLI の会話・読むだけの会話・切ったサーバー）。
pub fn parse_slash(p: &[&str]) -> Option<Msg> {
    if p.len() < 4 {
        return None;
    }
    // new:<種類>＝新しい会話の画面の一覧
    // サーバーの表の種類（new:gemcli 等）も
    let lid = if p[1].strip_prefix("new:").is_some_and(valid_live) { Some(p[1].to_string()) } else { lid_or_dash(p[1])? };
    let sig = if p[2] == "-" {
        None
    } else if p[2].len() == 10 && p[2].bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)) {
        Some(p[2].to_string())
    } else {
        return None;
    };
    // 中身は「名前,頭,引き金,種類」を空白で並べた物＝行を空白で割った残り全部
    let items = match (p.len(), p[3]) {
        (4, "=") => None,
        (4, "-") => Some(vec![]),
        _ => {
            let mut v = Vec::new();
            if p.len() - 3 > SLASH_MAX {
                return None;
            }
            for it in &p[3..] {
                let f: Vec<&str> = it.split(',').collect();
                if f.len() != 4 || !slash_name_ok(f[0]) || f[3].len() != 1 || !matches!(f[3], "u" | "p" | "b") {
                    return None;
                }
                v.push(SlashItem { name: f[0].to_string(), head: unb64(f[1])?, keys: unb64(f[2])?, kind: f[3].chars().next()? });
            }
            Some(v)
        }
    };
    Some(Msg::Slash { lid, sig, items })
}
