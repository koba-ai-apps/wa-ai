//! サーバー（pc-remote/pc_remote.py）の行の取り決め（入出力なし）。
//!
//! 取り決めの正は `pc-remote/README.md`（「守り」「命令」と）。スマホ（android-remote の Proto・Link・Conv・Note）と同じ事を、
//! 表と行の形から作り直した物。
//!
//! - 送る行: `端末の名前 通し番号 時刻(ms) 命令 [引数…] 印`。印 = HMAC-SHA256(鍵, 合言葉 + "\n" + 印の前まで) の16進。
//! - サーバーの返事: `ok <通し番号> <印>`・`released <印>`・知らせの行。どれも末尾に印（HMAC(鍵, "S" 改行 合言葉 改行 本文)）。
//!   印の無い・合わない行は偽物として捨てる（`ng …` だけは印が無い＝サーバーが鍵を確かめる前に断る行）。
//! - 知らない行（これから足される種類）は読み飛ばす（印は確かめてから）。

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use std::net::Ipv4Addr;

type HmacSha256 = Hmac<Sha256>;

/// サーバーの既定の番号。
pub const PORT: u16 = 18777;
/// 鍵（32バイト）。
pub type Key = [u8; 32];

// ---------------------------------------------------------------- 印

pub fn hex(b: &[u8]) -> String {
    let mut s = String::with_capacity(b.len() * 2);
    for x in b {
        s.push_str(&format!("{x:02x}"));
    }
    s
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    let b = s.as_bytes();
    if b.len() % 2 != 0 {
        return None;
    }
    let nib = |c: u8| match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        _ => None, // サーバーの印は小文字の16進だけ
    };
    let mut out = Vec::with_capacity(b.len() / 2);
    for p in b.chunks(2) {
        out.push(nib(p[0])? << 4 | nib(p[1])?);
    }
    Some(out)
}

/// 64字の16進の鍵 → 32バイト（keys.json の形）。形が違えば None。
pub fn parse_key(s: &str) -> Option<Key> {
    if s.len() != 64 {
        return None;
    }
    let v = unhex(&s.to_ascii_lowercase())?;
    v.try_into().ok()
}

fn mac_of(key: &[u8], nonce: &str, body: &str) -> HmacSha256 {
    let mut m = HmacSha256::new_from_slice(key).expect("HMAC は鍵の長さを選ばない");
    m.update(nonce.as_bytes());
    m.update(b"\n");
    m.update(body.as_bytes());
    m
}

/// 行の印（16進64桁）= HMAC-SHA256(鍵, 合言葉 + "\n" + 本文)。
pub fn sign(key: &[u8], nonce: &str, body: &str) -> String {
    hex(&mac_of(key, nonce, body).finalize().into_bytes())
}

/// サーバーの返事の印。頭の "S" と改行で、こちらの行の印と取り違えない。
pub fn sign_reply(key: &[u8], nonce: &str, body: &str) -> String {
    sign(key, &format!("S\n{nonce}"), body)
}

/// サーバーの返事の行（`本文 印`）の印が合っているか。合えば本文を返す。比べるのは定数時間（hmac の verify_slice）。
pub fn open_reply<'a>(line: &'a str, key: &[u8], nonce: &str) -> Option<&'a str> {
    let sp = line.rfind(' ')?;
    if sp == 0 {
        return None;
    }
    let (body, mac) = (&line[..sp], &line[sp + 1..]);
    if mac.len() != 64 {
        return None;
    }
    let want = unhex(mac)?;
    let ok = mac_of(key, &format!("S\n{nonce}"), body).verify_slice(&want).is_ok();
    ok.then_some(body)
}

/// 端末の名前の形（keys.json の名前・`[a-z0-9][a-z0-9_-]{0,31}`）。
pub fn valid_dev(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty()
        && b.len() <= 32
        && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
        && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'_' || *c == b'-')
}

/// 合言葉（nonce）の形（32字の小文字の16進）。
pub fn valid_nonce(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

// ---------------------------------------------------------------- 送る行・受ける行の入れ物

/// 1本の接続の「行の入れ物」（合言葉・端末の名前・鍵・通し番号）。通し番号はつなぐたびに 1 から。
pub struct Chan {
    dev: String,
    key: Key,
    nonce: String,
    seq: u64,
}

/// サーバーから来た1行の仕分け。
#[derive(Debug, PartialEq)]
pub enum Inbound {
    /// 印の合った行（知らない種類は `Skip`）。
    Msg(Msg),
    /// 印の合った行だが、知らない種類・形の違う行（読み飛ばす）。
    Skip,
    /// `ng <訳>`（サーバーが断った行・印は無い）。訳は `key`・`time`・`seq`・`form`・`addr`・`watch`・`notify` など。
    Ng(String),
    /// 印が無い・合わない（偽のサーバーか壊れた流れ）。呼んだ側は切る。
    Forged,
}

impl Chan {
    pub fn new(dev: &str, key: Key, nonce: &str) -> Chan {
        Chan { dev: dev.to_string(), key, nonce: nonce.to_string(), seq: 0 }
    }

    /// 次の1行（通し番号を1つ進める）。`now_ms` は壁の時計（サーバーの時計と ±30 秒に収まる事）。
    pub fn line(&mut self, cmd: &str, now_ms: u64) -> String {
        self.seq += 1;
        let body = format!("{} {} {} {}", self.dev, self.seq, now_ms, cmd);
        let mac = sign(&self.key, &self.nonce, &body);
        format!("{body} {mac}")
    }

    /// 今までに作った行の数（最後の通し番号）。
    pub fn seq(&self) -> u64 {
        self.seq
    }

    /// サーバーから来た1行を確かめて読む。
    pub fn open(&self, raw: &str) -> Inbound {
        if raw == "ng" || raw.starts_with("ng ") {
            return Inbound::Ng(raw.get(3..).unwrap_or("").trim().to_string());
        }
        match open_reply(raw, &self.key, &self.nonce) {
            None => Inbound::Forged,
            Some(body) => parse(body).map(Inbound::Msg).unwrap_or(Inbound::Skip),
        }
    }
}

// 送る命令の作り（`send`）・受ける行の型の読み（`rx`）・能力の宣言から出来る事（`caps`）。
mod alias;
mod arch;
mod caps;
mod cm;
mod keepalive;
mod presence;
mod meta;
mod obj;
mod pckeys;
mod proj;
mod rx;
mod send;
mod side;
mod srvq;
mod tty;
mod view;

pub use arch::*;
pub use alias::{ALIAS_MAX, CMD_ALIAS_ON, check_alias, cmd_alias};
pub use cm::*;
pub use keepalive::{CMD_KEEPALIVE_ON, cmd_keepalive};
pub use presence::{CMD_CBQ_ON, CMD_PRESENCE_ON};
pub use meta::*;
pub use obj::*;
pub use pckeys::{CursorAt, CursorShape, INPUT_TEXT_MAX, KEY_NAMES, RKey, Tap, WHEEL_MAX, cmd_hwheel, cmd_mod, cmd_paste, cmd_pkey, cmd_rawkeys, cmd_rheld, cmd_rkey, cmd_tap, cmd_text, cmd_up, cmd_wheel, scan_hex};
pub use proj::*;
pub use rx::*;
pub use send::*;
pub use side::*;
pub use srvq::*;
pub use tty::*;
pub use view::{Area, Monitor, ROI_UNIT, ScreenFrame, VIDEO_MAX_BYTES, VIEW_QUALITY, VIEW_QUALITY_MAX, VIEW_WIDTH_MAX, VIEW_WIDTH_MIN, VideoFrame, VideoHead, cmd_pckeys, cmd_view, cmd_view_off, cmd_view_roi, cmd_view_video};

// ---------------------------------------------------------------- 受ける行の型

#[derive(Debug, Clone, PartialEq)]
pub enum Msg {
    /// `ok <通し番号>`（Link が状態を決めるのに使う）。
    Ok(u64),
    /// `released`: サーバーが押したままを離した。
    Released,
    Caps(Caps),
    /// PC の id と短い名前。
    Host { id: String, label: Option<String> },
    /// サーバーの今の住所。
    Addrs(Vec<Cand>),
    /// しまっていない会話の一覧（新しく動いた順）。
    Sessions(Vec<Session>),
    /// `conv <local_id> <番> start`: 見ている会話の流れの始め（パネルを空にする）。
    ConvStart { lid: String, epoch: u32 },
    Block(Block),
    /// `cbo <番> <通し> <u|a|t> <時刻ms> <字>`（caps `cmore`・`cmore` の答え）: 会話の前の方の塊（通しは 0 以下もある・古い順に来る）。
    Older(OlderBlock),
    /// `cme <番> <頼んだ通し> <語>`（同上）: 前の方の頼みの終わり（語＝more・top・gone・bad・no）。
    MoreEnd { epoch: u32, seq: i64, word: String },
    /// `cs <番> busy|idle|bad|gone`: 考え中か。
    ConvState { epoch: u32, state: ConvState },
    /// `fronted <local_id> <語>`: 前に出した訳。
    Fronted { lid: String, word: String },
    /// `cm <会話> <model|-> <effort|->`（caps `model`）: 見ている会話の今のモデル・エフォート（`None`＝分からない・既定）。
    CmCur { lid: String, model: Option<String>, effort: Option<String> },
    /// `cmt <会話> <替え方>`（caps `cmany`）: その会話のモデル・エフォートをどの表で替えるか（`claude`・CLI の種類の名前・`no`＝替えられない）。
    CmHow { lid: String, how: String },
    /// `cmsaid <会話> <語>`: `cmset2` の訳。
    CmSaid { lid: String, word: String },
    /// `cmp <会話> <今|-> <選べる物をカンマで|->`（caps `cmperm`）: 見ている会話の今の権限（ask・auto・plan・`None`＝分からない）と、今選べる権限（空＝替えられない）。
    CmPerm { lid: String, cur: Option<String>, opts: Vec<String> },
    /// `kad <会話> <語>`（caps `keepalive`）: `keepalive`（自動で再起動の入り切り）の訳（ok・refused・error・nosh）。
    KeepAliveSaid { lid: String, word: String },
    /// `ka <会話> <1|0|->`（caps `keepalive`）: 自動で再起動が入っているか（`None`＝出さない会話）。
    KeepAlive { lid: String, state: Option<bool> },
    /// `pres <会話> <on|off> <起こし直し|-> <rc>`（caps `presence`）: オンライン・オフライン（`revive`＝wake・nodir・ro・running・`None`＝不明）と Remote Control のつながり（`None`＝不明）。
    Presence { lid: String, on: bool, revive: Option<String>, rc: Option<bool> },
    /// `cbq <番> <通し>`（caps `cbq`）: 直前の `cb`／`cbo`（u）が作業中に送った発言。
    MidTurn { epoch: u32, seq: i64 },
    /// `aliasd <会話> <語>`（caps `alias`）: `alias`（会話の呼び名の変更）の訳（ok・bad・stale）。
    AliasSaid { lid: String, word: String },
    /// `al <会話> <base64url|->`（caps `alias`）: 会話の呼び名（`None`＝呼び名なし）。
    Alias { lid: String, alias: Option<String> },
    /// `topened <local_id> <語> <開き方|->`（caps `topen`）: ターミナルのウィンドウで開いた訳。開き方＝attach・resume（同じ会話）・fork（別の会話）・None（`-`＝開いていない）。
    Topened { lid: String, word: String, how: Option<String> },
    Usage(Usage),
    /// `usage2`: Claude・Codex・Gemini の3群（読めない群は at=0 で wins 空）。
    Usage2(Vec<Usage>),
    /// 通知（監視の接続）。
    Note(Note),
    /// `csaid <local_id> <語> <候補の頭|.>`: csay の訳（頭は灰色の候補を送れた時だけ）。
    Csaid { lid: String, word: String, head: Option<String> },
    /// `cfwdd <送り元 local_id> <送り先 local_id> <語>`（caps `xfwd`）: `cfwd` の訳（ok・cut＝送ったが末尾を切った・queued・busy＝前の転送が走っている・full・nocan・same・denied・ほかは csay の語）。
    Cfwdd { from: String, to: String, word: String },
    /// `said <番号> <語>`: 返事のカード（say・hint）の訳。
    Said { id: u64, word: String },
    /// `hinted <語>`: 前に出ている会話の灰色の候補（`hint -`）の訳。
    Hinted(String),
    /// `answer <番号> <n> <語>`: choose の訳。
    Answer { id: u64, n: u8, word: String },
    /// `choices …`: 出ている問い（`none()`＝無い）。
    Choices(Choice),
    /// `reply …`: 返事のカード。
    Reply(Reply),
    /// `replies <番号…>|-`: 今出ているカードの並び（新しい順）。
    Replies(Vec<u64>),
    /// `rmeta …`: カードの会話とボタンごとの注釈。
    ReplyMeta { id: u64, conv: ReplyConv, notes: Vec<String> },
    /// `rother <番号>`: そのカードはボタンの外の自分の言葉も答えに受ける（質問のカードに「その他」の欄を出す）。`rmeta`・`reply` の前に来る。
    ReplyOther { id: u64 },
    /// `agents <種類>,<値> …`: 使えるエージェント。
    Agents(Vec<(String, AgentState)>),
    /// `anewed <種類> <local_id|-> <語>`: anew の訳。
    Anewed { kind: String, lid: Option<String>, word: String },
    /// `fsaved <番号> <語> <場所>`: ファイルを置いた訳。
    Fsaved { id: u32, word: String, path: Option<String> },
    /// `cli dirs …`: 始められる CLI と作業フォルダの候補。
    CliDirs(CliDirs),
    /// `cli kinds <種類>,<名前の b64>,<係>,<明るい画面の色>,<暗い画面の色> …`（caps `cliacp`・`cliacp 1` を言った接続だけ）:
    /// サーバーが知っている CLI の会話の種類の全部（並びは新しい会話の画面の並び・使えるかは `cli dirs`）。
    CliKinds(Vec<CliKindInfo>),
    /// `cap <種類> <鍵>=<値> …`（caps `clicap`・`clicap 1` を言った接続だけ・`cli kinds` の行の直後に種類ごとに 1 行）:
    /// その種類の「できる事の表」。知らない鍵・型の違う鍵は読み捨てた後の物（`rx::CAP_KEYS`）。
    CliCap { kind: String, keys: Vec<(String, CapVal)> },
    /// `can <local_id> <語,…|->`（caps `clicap`・`clicap 1` を言った接続だけ・変わったカードだけ・初回は全部）:
    /// 会話のカード 1 枚の「できる事」（`rx::CliCan`・知らない語は読み捨てた後の物）。
    CliCan { lid: String, can: CliCan },
    /// `cli mkdird <結果> <作った道の b64url|->`（caps `climkdir`）: `cli mkdir` の訳。
    /// 結果は ok・exists（前に作った物か空の物がもう有った）・taken（元から有る別のフォルダ＝選ばない）・bad（名前が使えない）・noparent（親が許されない）・fail。ok・exists の時は作った道が付き、その後に新しい `cli dirs` が来る。
    CliMkdird { result: String, path: Option<String> },
    /// `cli newed <種類> <local_id|-> <語>`: cli new・new2 の訳（語に badopt＝表の外）。
    CliNewed { kind: String, lid: Option<String>, word: String },
    /// `cli did <local_id> perm|stop <語>`: 許す・断る・止めるの訳。
    CliDid { lid: String, what: CliDid, word: String },
    /// `cli perm <local_id> <p番|-> <字|.>`: 見ている CLI の会話の許可の問い（字＝「道具<TAB>中身」・無ければ rid None・text 空）。
    CliPerm { lid: String, rid: Option<String>, text: String },
    /// `cli permk <local_id> <p番> <種類,…>`（サーバー）: その問いで選べる選び肢（知っている種類だけ・`rx::PERM_KINDS`）。
    CliPermKinds { lid: String, rid: String, kinds: Vec<String> },
    /// `cli draft <local_id> <字|.>`: 見ている CLI の会話の書きかけ（止まった訳は ⚠ で始まる）。
    CliDraft { lid: String, text: String },
    /// `cli sug <local_id> <通し> pick|ai <b64url>[,<b64url>…]`（caps `sug`）: 見ている会話の入力欄の上に出す「候補」（pick＝台本で拾った選び肢 1〜4 件・
    /// ai＝AI の候補〈Claude・Codex が作る次の文・1 件〉）。`ai` は元が AI の候補か（枠＋小さく「AI」で出す）。
    /// 空の `items`＝`cli sug <local_id> <通し> - -`（消す）。通しは、その候補の元になった最後の塊の通し（これより後の自分の発言の塊が来たら古い候補）。
    CliSug { lid: String, seq: i64, items: Vec<String>, ai: bool },
    /// `cli sgw <local_id> <通し> <訳の語|->`（caps `sugw`）: 見ている会話に候補が出ない訳（サーバーが決めた語・`rx::sug_why_text` が画面の文にする）。
    /// `seq`＝その訳を言った時の最後の塊の通し（`cli sug` と同じ＝送った後、その通し以下の遅れた行は取らない〈床〉）。`word` が None＝消す（`-`・通しは消す物の通し）。
    /// 「`sugv 2`」を言った接続にだけ来る。本文は無い（語だけ）。
    CliSugWhy { lid: String, seq: i64, word: Option<String> },
    /// `cli opts <種類> <JSON>`（サーバー）: 新しい会話の選択肢の表。
    CliOpts(CliOpts),
    /// `slash <local_id|-> <印|-> <中身|=|->`（サーバー・caps `slash`）: 「/」の一覧。`items` が None＝持っている印と同じ。
    /// `lid` が `new:<種類>`＝新しい会話の画面の一覧（`cmd_slash_new` の答え）。
    Slash { lid: Option<String>, sig: Option<String>, items: Option<Vec<SlashItem>> },
    /// `ctx <local_id> <使った> <窓|->`（サーバー・caps `side`）: 見ている会話のコンテキストの使用量。
    Ctx(SideCtx),
    /// `todo <local_id> <JSON>`（同上）: 見ている会話のタスクの今の全部（空＝無い）。
    Todo { lid: String, items: Vec<TodoItem> },
    /// `term <local_id> <番> <JSON>`（同上）: 見ている会話のターミナルの出力の 1 件。
    Term { lid: String, line: TermLine },
    /// `co <番> <通し> <時刻ms> <oid> <種類> <大きさ> <名前>`（サーバー・`sessions 11`）: 会話の流れの中の「物の塊」（中身は載せない）。
    Obj(ObjRef),
    /// `oput <会話> <oid> <大きさ> <種類> <名前>`（同上）: `oget` への返事の始め（送る中身の大きさ・名前）。
    ObjPut { lid: String, oid: String, size: u64, kind: ObjKind, name: String },
    /// `odat <oid> <位置> <中身>`（同上）: 中身の 1 かたまり（位置は 0 から順）。
    ObjData { oid: String, off: u64, data: Vec<u8> },
    /// `oend <oid> <sha256>`（同上）: 中身の終わり（全体の SHA-256 の小文字の 16 進）。
    ObjEnd { oid: String, sha: String },
    /// `oerr <会話> <oid> <語>`（同上）: 取れない時（`oput` の前に来る）。
    ObjErr { lid: String, oid: String, word: String },
    /// `sm <local_id> <cwd|-> <作った ms|-> <枝|->`（caps `smeta`・`smeta 1` を言った接続だけ）: 会話の素性（作業フォルダ・作った時刻・枝）。
    Meta(SessionMeta),
    /// `projs begin <版>`（caps `proj`・`proj 1` を言った接続だけ）: プロジェクトの全部の始め（次の `projs end` までの `pj`・`pa` が全部の中身）。
    ProjBegin(u64),
    /// `projs end <版>`: 全部の終わり（ここで持っている物を置き換える）。
    ProjEnd(u64),
    /// `pj <id> <順> <名前b64> [<版>]`: プロジェクト 1 つ（版つき＝差の行）。
    ProjPj { id: String, order: u32, name: String, ver: Option<u64> },
    /// `pjx <id> [<版>]`: プロジェクトが消えた（版つき＝差の行）。
    ProjPjx { id: String, ver: Option<u64> },
    /// `pa <lid> <id|-> [<版>]`: 会話の割り当て（`-`＝未分類・版なし＝一覧に新しく出た会話の今の値）。
    ProjPa { lid: String, pid: Option<String>, ver: Option<u64> },
    /// `projd <n> <語> [<id>]`: 命令の訳（`new`・`moveto` の ok・`new` の same には id が付く）。
    ProjDone { n: u32, word: ProjWord, id: Option<String> },
    /// `archs begin <版>`（caps `arch`・`arch 1` を言った接続だけ）: アーカイブの全部の始め（次の `archs end` までの `ar` が全部の中身）。版は `archived.json` の版（プロジェクトの版とは別）。
    ArchBegin(u64),
    /// `archs end <版>`: 全部の終わり（ここで持っている物を置き換える）。
    ArchEnd(u64),
    /// `ar <lid> <元のプロジェクト名b64|-> <at> <会話の名前b64|-> [<版>]`: アーカイブした会話 1 本（版つき＝差の行）。`at`＝アーカイブした時刻（ms）。
    ArchAr { lid: String, proj: Option<String>, at: i64, title: Option<String>, ver: Option<u64> },
    /// `arx <lid> [<版>]`: アーカイブから外れた（戻した・自動で戻した・番号が変わって移した）。
    ArchArx { lid: String, ver: Option<u64> },
    /// `tok <番> <方式>`（caps `term2`）: ターミナルが開いた（方式＝conpty・pipe）。
    TtyOk { num: u32, how: String },
    /// `terr <番> <語>`（同上）: 開けない・打てない（off・dup・conn・full・fail・deelev・none・busy）。
    TtyErr { num: u32, word: String },
    /// `tout <番> <base64url>`（同上）: 出力の生のバイト列（色の印も含む・UTF-8 の字が行の境で切れることがある）。
    TtyOut { num: u32, data: Vec<u8> },
    /// `tend <番> <終わりの番号>`（同上）: 終わった（-1＝15 分で閉じた・-2＝tclose・-3＝サーバーが止まる・0 以上は子の終わりの番号）。
    TtyEnd { num: u32, code: i64 },
    /// `q …`（caps `srvq`・`srvq 1` を言った接続だけ）: サーバーが預かっている文の 1 件（どの端末が預けた物も）。
    SrvQ(SrvItem),
    /// `qn <local_id> <番号,…|->`（同上）: その会話の預かりの今の全部（並びの順・無い番号は消えた）。
    SrvQList { lid: String, ids: Vec<String> },
    /// `qed <番号> <語>`（同上）: `qdel`・`qnow` の訳。
    SrvQDid { id: String, word: String },
    /// `frame <番号> <幅> <高さ> <base64>`（caps `screen`・`view` を言っている接続だけ）: 画面の画像。`link` は Event に積まず、置き場（`frames::FrameSlot`）へ移す。
    Frame(ScreenFrame),
    /// `vframe …`: 動画の 1 枚の頭（`link` が後ろの二進の中身を読んで置き場へ移す・`Event` には積まない）。
    VideoHead(VideoHead),
    /// `vage …`: 次の画像の撮ってから送り始めるまで（`link` が画像に付ける・`Event` には積まない）。
    Age { id: u64, ms: u32 },
    /// `mons 1*,2|-`（caps `mons`）: PC の画面の並び（1 枚以下は空）。
    Mons(Vec<Monitor>),
    /// `parea …`（caps `pckeys`・`pckeys 1` を言った接続だけ）: 次の `frame` がどの範囲の画像か。`link` が画像に付けて置き場へ移す（`Event` には積まない）。
    Area(Area),
    /// `tapped <絵> <語>`（caps `pckeys`）: `tap … L|R` の訳（ok・old・out・moved・fail・busy）。
    Tapped { frame: u64, word: String },
    /// `pno <通し番号> <訳>`（同上）: `pkey`・ホイールを打たなかった（name・blocked・busy・rate・fail）。
    InputRefused { word: String },
    /// `pcap ok|no`（同上）: 相手の画面が撮れる・撮れない（ロック・管理者の確認の画面など）。
    Capture(bool),
    /// `cur <x> <y> <形>`（caps `cursor`・映している間だけ）: 相手の矢印の場所。None＝出ていない・範囲の外。
    Cursor(Option<CursorAt>),
    /// `ime on|off|-`（caps `rawkeys`）: 相手の前のウィンドウの日本語入力の入切。None＝分からない。
    RemoteIme(Option<bool>),
}

/// サーバーができる事（`caps` の言葉）。
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Caps(pub Vec<String>);

impl Caps {
    pub fn has(&self, word: &str) -> bool {
        self.0.iter().any(|w| w == word)
    }
}

/// 一覧の1行。
#[derive(Debug, Clone, PartialEq)]
pub struct Session {
    pub lid: String,
    pub title: String,
    /// 最後に動いた時刻（ms）。
    pub last: u64,
    pub starred: bool,
    /// 1 分の内に動いた（推測の目安）。
    pub recent: bool,
    /// エージェントの会話（印 a）。
    pub agent: bool,
    /// その会話へもファイルを送れる（印 f）。
    pub files: bool,
    /// 読むだけ（印 o）。
    pub ro: bool,
    /// CLI の会話のうち、バックグラウンドで待機していて今送れる物（印 b・サーバー・`clisay 1` を言った接続にだけ付く＝印の並びの最後）。
    pub say: bool,
    /// CLI の会話（印 l・`l` だけで決める＝`a` の有無は見ない）。
    pub live: bool,
    /// 返事のカードの番号（返事の要る会話）。
    pub rid: Option<u64>,
    /// どの担当の会話か（claude・codex・gemini…）。5欄の古い形は claude。
    pub src: String,
}

impl Session {
    /// 名前に ❓（利用者の返事・判断待ち）。
    pub fn asks(&self) -> bool {
        self.title.contains('❓')
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockKind {
    /// 利用者の発言（u）。
    User,
    /// Claude の文（a）。
    Assistant,
    /// 道具（t）: 「名前<TAB>説明」。
    Tool,
    /// サーバーの知らせ（n・取り消した文など）。
    Notice,
}

/// 会話の前の方の塊（`cbo`・caps `cmore`）。通しは今の番の中で `cb` の通しと続く（`cb` の一番古い通しより小さい・0 以下もある）。
#[derive(Debug, Clone, PartialEq)]
pub struct OlderBlock {
    pub epoch: u32,
    pub seq: i64,
    pub kind: BlockKind,
    pub ms: u64,
    pub text: String,
}

/// 会話の塊（`cb`）。
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub epoch: u32,
    pub seq: u64,
    pub kind: BlockKind,
    pub ms: u64,
    pub text: String,
}

impl Block {
    /// 道具の名前（`名前<TAB>説明` の前）。
    pub fn tool_name(&self) -> &str {
        self.text.split('\t').next().unwrap_or("")
    }

    /// 道具の説明（最初の改行まで）。
    pub fn tool_desc(&self) -> &str {
        match self.text.split_once('\t') {
            None => "",
            Some((_, rest)) => rest.split('\n').next().unwrap_or(""),
        }
    }

    /// Edit・Write の差分の行（`+新`・`-旧`・` 前後`・`⋯`）。
    pub fn diff(&self) -> Vec<&str> {
        match self.text.split_once('\n') {
            None => vec![],
            Some((_, rest)) => rest.split('\n').filter(|l| !l.is_empty()).collect(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConvState {
    Busy,
    Idle,
    Bad,
    Gone,
}

/// 使用量の枠。
#[derive(Debug, Clone, PartialEq)]
pub struct Win {
    pub label: String,
    pub pct: f64,
    /// 戻る時刻（ms・分からなければ None）。
    pub reset: Option<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Usage {
    /// 読んだ時刻（ms・0＝読めていない）。
    pub at: u64,
    /// 元: p＝配布サーバー・t＝Linux サーバー・l＝その PC のアプリ（読めていない時は '-'）。
    pub src: char,
    pub wins: Vec<Win>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteKind {
    /// CLI の会話が許可を聞いて答えが無い。
    Perm,
    /// 返事の要るカードが済みにならない。
    Ask,
    /// CLI の失敗・長く動かない。
    Stop,
    /// ログイン切れ。
    Login,
    /// サーバーが預かった文を送れなかった・24 時間で取り消した（caps `srvq`）。
    QFail,
}

/// 通知（nt・nx・ne）。載るのは題と種類だけ（本文・道具の入力は来ない）。
#[derive(Debug, Clone, PartialEq)]
pub enum Note {
    /// 出ている（接続直後は今の全部）。
    Shown { id: String, kind: NoteKind, lid: Option<String>, title: String, since: u64 },
    /// 消えた。
    Gone { id: String },
    /// 今の全部を送り終えた。
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CandKind {
    /// 拠点・家の網。
    Lan,
    /// Tailscale。
    Ts,
}

/// サーバーの住所の候補（`addrs wifi=… ts=…`）。
#[derive(Debug, Clone, PartialEq)]
pub struct Cand {
    pub kind: CandKind,
    pub ip: Ipv4Addr,
}

// ---------------------------------------------------------------- 読み

fn all_digits(s: &str, max: usize) -> bool {
    !s.is_empty() && s.len() <= max && s.bytes().all(|c| c.is_ascii_digit())
}

fn num(s: &str) -> Option<u64> {
    if all_digits(s, 18) { s.parse().ok() } else { None }
}

fn epoch_of(s: &str) -> Option<u32> {
    if all_digits(s, 9) { s.parse().ok() } else { None }
}

/// base64url（= なし）の UTF-8。`.` は空。形が違えば None。
pub fn unb64(s: &str) -> Option<String> {
    if s == "." {
        return Some(String::new());
    }
    if s.is_empty() || !s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-') {
        return None;
    }
    let b = URL_SAFE_NO_PAD.decode(s).ok()?;
    Some(String::from_utf8_lossy(&b).into_owned())
}

/// 会話のカードの番号 `local_` + 8-4-4-4-12 の16進。
pub fn valid_lid(s: &str) -> bool {
    let Some(r) = s.strip_prefix("local_") else { return false };
    let parts: Vec<&str> = r.split('-').collect();
    parts.len() == 5
        && [8usize, 4, 4, 4, 12].iter().zip(&parts).all(|(n, p)| p.len() == *n && p.bytes().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()))
}

fn lower_word(s: &str, max: usize) -> bool {
    !s.is_empty() && s.len() <= max && s.bytes().all(|c| c.is_ascii_lowercase())
}

/// 署名を外した本文（`ok 3`・`sessions …` など）を読む。知らない種類・形の違う行は None。
pub fn parse(body: &str) -> Option<Msg> {
    let p: Vec<&str> = body.split(' ').collect();
    match p[0] {
        "ok" if p.len() == 2 => num(p[1]).map(Msg::Ok),
        "released" if p.len() == 1 => Some(Msg::Released),
        "tapped" => pckeys::parse_tapped(&p),
        "pno" => pckeys::parse_pno(&p),
        "pcap" => pckeys::parse_pcap(&p),
        "cur" => pckeys::parse_cur(&p),
        "ime" => pckeys::parse_ime(&p),
        "caps" => Some(Msg::Caps(Caps(p[1..].iter().filter(|w| !w.is_empty()).map(|w| w.to_string()).collect()))),
        "host" => parse_host(&p),
        "addrs" => parse_addrs(&p),
        "sessions" => parse_sessions(&p),
        "conv" if p.len() == 4 && valid_lid(p[1]) && p[3] == "start" => Some(Msg::ConvStart { lid: p[1].to_string(), epoch: epoch_of(p[2])? }),
        "cb" => parse_block(&p),
        "cbo" => parse_older(&p),
        "cme" if p.len() == 4 && matches!(p[3], "more" | "top" | "gone" | "bad" | "no") => {
            Some(Msg::MoreEnd { epoch: epoch_of(p[1])?, seq: snum(p[2])?, word: p[3].to_string() })
        }
        "cs" if p.len() == 3 => {
            let state = match p[2] {
                "busy" => ConvState::Busy,
                "idle" => ConvState::Idle,
                "bad" => ConvState::Bad,
                "gone" => ConvState::Gone,
                _ => return None,
            };
            Some(Msg::ConvState { epoch: epoch_of(p[1])?, state })
        }
        "cm" => cm::parse_cm(&p),
        "cmt" => cm::parse_cmt(&p),
        "cmsaid" => cm::parse_cmsaid(&p),
        "cmp" => cm::parse_cmp(&p),
        "kad" => keepalive::parse_kad(&p),
        "ka" => keepalive::parse_ka(&p),
        "pres" => presence::parse_pres(&p),
        "cbq" => presence::parse_cbq(&p),
        "aliasd" => alias::parse_aliasd(&p),
        "al" => alias::parse_al(&p),
        "fronted" if p.len() == 3 && valid_lid(p[1]) && lower_word(p[2], 12) => Some(Msg::Fronted { lid: p[1].to_string(), word: p[2].to_string() }),
        "topened" if p.len() == 4 && valid_lid(p[1]) && lower_word(p[2], 12) && (p[3] == "-" || matches!(p[3], "attach" | "fork" | "resume")) => {
            Some(Msg::Topened { lid: p[1].to_string(), word: p[2].to_string(), how: (p[3] != "-").then(|| p[3].to_string()) })
        }
        "usage" => parse_usage(&p).map(Msg::Usage),
        "usage2" => parse_usage2(&p),
        "nt" | "nx" | "ne" => parse_note(&p).map(Msg::Note),
        "csaid" => rx::parse_csaid(&p),
        "cfwdd" => rx::parse_cfwdd(&p),
        "slash" => rx::parse_slash(&p),
        "said" => rx::parse_said(&p),
        "hinted" => rx::parse_hinted(&p),
        "answer" => rx::parse_answer(&p),
        "choices" => rx::parse_choices(&p),
        "reply" => rx::parse_reply(&p),
        "replies" => rx::parse_replies(&p),
        "rmeta" => rx::parse_rmeta(&p),
        "rother" => rx::parse_rother(&p),
        "agents" => rx::parse_agents(&p),
        "anewed" => rx::parse_anewed(&p),
        "fsaved" => rx::parse_fsaved(&p),
        "cli" => rx::parse_cli(&p),
        "cap" => rx::parse_cap(&p),
        "can" => rx::parse_can(&p),
        "ctx" => side::parse_ctx(&p),
        "todo" => side::parse_todo(&p),
        "term" => side::parse_term(&p),
        "co" => obj::parse_co(&p),
        "oput" => obj::parse_oput(&p),
        "odat" => obj::parse_odat(&p),
        "oend" => obj::parse_oend(&p),
        "oerr" => obj::parse_oerr(&p),
        "sm" => meta::parse_sm(&p),
        "projs" => proj::parse_projs(&p),
        "pj" => proj::parse_pj(&p),
        "pjx" => proj::parse_pjx(&p),
        "pa" => proj::parse_pa(&p),
        "projd" => proj::parse_projd(&p),
        "archs" => arch::parse_archs(&p),
        "ar" => arch::parse_ar(&p),
        "arx" => arch::parse_arx(&p),
        "q" => srvq::parse_q(&p),
        "frame" => view::parse_frame(&p),
        "vframe" => view::parse_vframe(&p),
        "vage" => view::parse_vage(&p),
        "mons" => view::parse_mons(&p),
        "parea" => view::parse_area(&p),
        "qn" => srvq::parse_qn(&p),
        "qed" => srvq::parse_qed(&p),
        "tok" | "terr" | "tout" | "tend" => tty::parse_tty(&p),
        _ => None,
    }
}

/// PC の id の形（`host` の行・登録の塊の host）。
pub fn valid_host_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 16 && s != "main" && s.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
}

/// 短い名前の形（1〜4 字・字と数字と - _）。
pub fn valid_label(s: &str) -> bool {
    let n = s.chars().count();
    (1..=4).contains(&n) && s.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_')
}

fn parse_host(p: &[&str]) -> Option<Msg> {
    if p.len() != 3 || !valid_host_id(p[1]) {
        return None;
    }
    let label = if p[2].len() <= 64 { unb64(p[2]).filter(|l| valid_label(l)) } else { None };
    Some(Msg::Host { id: p[1].to_string(), label })
}

/// 網として受ける住所（私的な住所だけ）。
pub fn is_lan(ip: Ipv4Addr) -> bool {
    ip.is_private()
}

/// Tailscale の帯（100.64.0.0/10）。
pub fn is_tailnet(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    o[0] == 100 && (64..=127).contains(&o[1])
}

fn parse_addrs(p: &[&str]) -> Option<Msg> {
    let mut out: Vec<Cand> = Vec::new();
    for t in &p[1..] {
        let Some((k, ip)) = t.split_once('=') else { continue };
        let Ok(ip) = ip.parse::<Ipv4Addr>() else { continue };
        let kind = match k {
            "wifi" if is_lan(ip) => CandKind::Lan,
            "ts" if is_tailnet(ip) => CandKind::Ts,
            _ => continue,
        };
        let c = Cand { kind, ip };
        if !out.contains(&c) {
            out.push(c);
        }
        if out.len() >= 4 {
            break;
        }
    }
    if out.is_empty() { None } else { Some(Msg::Addrs(out)) }
}

/// 一覧の行の最大。サーバーの `SESSIONS_MAX`（64）に、`proj 1` を言った接続だけが受ける「入れた会話」（件数の外・最大 `PROJ_EXTRA_MAX`＝200）を足した数
/// （264）より大きく取る（足りないと一覧ごと捨てる＝画面が空になる）。行の形で `proj` の接続か見分けない（サーバーが言う数だけが来る）。
const MAX_LIST_V4: usize = 64 + 200 + 36;
const MAX_LIST_V3: usize = 24;

fn flags_ok(f: &str, v4: bool) -> bool {
    if f == "-" {
        return true;
    }
    // 決まった順（s r a f [o l b]）の文字の部分列だけ（b はサーバー＝`clisay 1` を言った接続だけに付く最後の印）
    let all: &[u8] = if v4 { b"srafolb" } else { b"sraf" };
    let mut i = 0;
    for c in f.bytes() {
        match all[i..].iter().position(|x| *x == c) {
            Some(k) => i += k + 1,
            None => return false,
        }
    }
    true
}

fn parse_sessions(p: &[&str]) -> Option<Msg> {
    if p.len() < 2 || p.len() - 1 > MAX_LIST_V4 {
        return None;
    }
    if p.len() == 2 && p[1] == "-" {
        return Some(Msg::Sessions(vec![]));
    }
    let v4 = p[1].split(',').count() == 6; // 6 欄＝sessions 4 以上の形
    if !v4 && p.len() - 1 > MAX_LIST_V3 {
        return None;
    }
    let mut out = Vec::new();
    for t in &p[1..] {
        let f: Vec<&str> = t.split(',').collect();
        if f.len() != if v4 { 6 } else { 5 } || !valid_lid(f[0]) || num(f[2]).is_none() || !flags_ok(f[3], v4) {
            return None;
        }
        let rid = if f[4] == "-" { None } else { Some(num(f[4])?) };
        let src = if v4 {
            if !lower_word(f[5], 12) {
                return None;
            }
            f[5].to_string()
        } else {
            "claude".to_string()
        };
        let has = |c: char| f[3].contains(c);
        let agent = has('a');
        out.push(Session {
            lid: f[0].to_string(),
            title: unb64(f[1])?,
            last: num(f[2])?,
            starred: has('s'),
            recent: has('r'),
            agent,
            files: agent && has('f'),
            ro: v4 && has('o'),
            say: v4 && has('b'),
            // 印 l だけで読む（`a` が一緒でなくてもよい）。Antigravity のアプリの許可待ちの間だけ付く印 `a`＋`l` に左右されない形
            live: v4 && has('l'),
            rid,
            src,
        });
    }
    Some(Msg::Sessions(out))
}

fn parse_block(p: &[&str]) -> Option<Msg> {
    if p.len() != 6 {
        return None;
    }
    let kind = match p[3] {
        "u" => BlockKind::User,
        "a" => BlockKind::Assistant,
        "t" => BlockKind::Tool,
        "n" => BlockKind::Notice,
        _ => return None,
    };
    Some(Msg::Block(Block { epoch: epoch_of(p[1])?, seq: num(p[2])?, kind, ms: num(p[4])?, text: unb64(p[5])? }))
}

/// 符号つきの通し（`-` ＋ 1〜18 桁）。
fn snum(s: &str) -> Option<i64> {
    let d = s.strip_prefix('-').unwrap_or(s);
    if all_digits(d, 18) { s.parse().ok() } else { None }
}

/// `cbo <番> <通し> <u|a|t> <時刻ms> <字>`（前の方には物・知らせは来ない）。
fn parse_older(p: &[&str]) -> Option<Msg> {
    if p.len() != 6 {
        return None;
    }
    let kind = match p[3] {
        "u" => BlockKind::User,
        "a" => BlockKind::Assistant,
        "t" => BlockKind::Tool,
        _ => return None,
    };
    Some(Msg::Older(OlderBlock { epoch: epoch_of(p[1])?, seq: snum(p[2])?, kind, ms: num(p[4])?, text: unb64(p[5])? }))
}

fn parse_win(t: &str) -> Option<Win> {
    let f: Vec<&str> = t.split(',').collect();
    if f.len() != 3 {
        return None;
    }
    // 百分率: 整数 1〜4 桁（＋小数 1〜3 桁）
    let (ip, fp) = match f[1].split_once('.') {
        Some((a, b)) => (a, Some(b)),
        None => (f[1], None),
    };
    if !all_digits(ip, 4) || fp.is_some_and(|b| !all_digits(b, 3)) {
        return None;
    }
    let reset = if f[2] == "-" { None } else { Some(num(f[2])?) };
    let label = if f[0].len() <= 200 { unb64(f[0]).filter(|l| !l.is_empty())? } else { return None };
    Some(Win { label, pct: f[1].parse().ok()?, reset })
}

/// `usage …`（`usage -`＝読めていない）。
fn parse_usage(p: &[&str]) -> Option<Usage> {
    if p.len() == 2 && p[1] == "-" {
        return Some(Usage { at: 0, src: '-', wins: vec![] });
    }
    if p.len() < 4 || p.len() > 10 || p[2].len() != 1 || !"ptl".contains(p[2]) {
        return None;
    }
    let wins = p[3..].iter().map(|t| parse_win(t)).collect::<Option<Vec<_>>>()?;
    Some(Usage { at: all_digits(p[1], 15).then(|| p[1].parse().ok()).flatten()?, src: p[2].chars().next()?, wins })
}

/// `usage2 <群> <群> <群>`（群＝`usage` の中身を ':' でつないだ物か `-`）。
fn parse_usage2(p: &[&str]) -> Option<Msg> {
    if p.len() != 4 {
        return None;
    }
    let mut groups = Vec::new();
    for g in &p[1..] {
        let words: Vec<&str> = std::iter::once("usage").chain(g.split(':')).collect();
        let u = parse_usage(&words)?;
        if u.at == 0 && *g != "-" {
            return None;
        }
        groups.push(u);
    }
    Some(Msg::Usage2(groups))
}

const TITLE_MAX: usize = 60;

fn note_id_ok(s: &str) -> bool {
    !s.is_empty() && s.len() <= 40 && s.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b":._-".contains(&c))
}

fn parse_note(p: &[&str]) -> Option<Note> {
    match (p[0], p.len()) {
        ("ne", 1) => Some(Note::End),
        ("nx", 2) if note_id_ok(p[1]) => Some(Note::Gone { id: p[1].to_string() }),
        ("nt", 6) if note_id_ok(p[1]) => {
            let kind = match p[2] {
                "perm" => NoteKind::Perm,
                "ask" => NoteKind::Ask,
                "stop" => NoteKind::Stop,
                "login" => NoteKind::Login,
                "qfail" => NoteKind::QFail,
                _ => return None,
            };
            let lid_ok = p[3] == "-" || (!p[3].is_empty() && p[3].len() <= 80 && p[3].bytes().all(|c| c.is_ascii_alphanumeric() || b"_.-".contains(&c)));
            if !lid_ok || !all_digits(p[5], 15) {
                return None;
            }
            let title: String = unb64(p[4])?.chars().take(TITLE_MAX).map(|c| if (c as u32) < 0x20 || c as u32 == 0x7f { ' ' } else { c }).collect();
            Some(Note::Shown {
                id: p[1].to_string(),
                kind,
                lid: (p[3] != "-").then(|| p[3].to_string()),
                title: title.trim().to_string(),
                since: p[5].parse().ok()?,
            })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_arch;
#[cfg(test)]
mod tests_cmd;
#[cfg(test)]
mod tests_meta;
#[cfg(test)]
mod tests_more;
#[cfg(test)]
mod tests_obj;
#[cfg(test)]
mod tests_proj;
#[cfg(test)]
mod tests_side;
#[cfg(test)]
mod tests_srvq;
#[cfg(test)]
mod tests_topen;
#[cfg(test)]
mod tests_tty;
