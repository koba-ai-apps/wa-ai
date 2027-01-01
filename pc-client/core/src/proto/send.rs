//! 送る命令の作り（入出力なし）。形・字数の上限はサーバー（pc_remote.py の `check_args`）とスマホ（Conv・Reply・Files・Proto）と同じ。
//!
//! どれも「印の前まで」の命令の字（`csay …`）を返す。通し番号・時刻・印は `Chan::line`／`Link::send` が付ける。
//! 形の外（長すぎ・空・制御の字・番号の形）は `CmdError`＝**サーバーへ送らない**（サーバーは形の違う行を `ng form` で断って接続ごと切る）。
//! 字数は UTF-16 の数（サーバーとスマホが数える単位）。

use super::{valid_lid, URL_SAFE_NO_PAD};
use crate::i18n::t as tr;
use base64::Engine;
use sha2::{Digest, Sha256};
use std::fmt;

/// 文（csay・say・cli new・anew）の字数の上限（UTF-16・サーバーの SAY_MAX）。
pub const SAY_MAX: usize = 1000;
/// 作業フォルダの道の字数の上限（UTF-16・サーバーの cli new の 400）。
pub const DIR_MAX: usize = 400;
/// 「直してほしい」の字数の上限（サーバーの FB_MAX＝Python の字数＝符号位置）。
pub const FB_MAX: usize = 300;
/// ファイル 1 個の上限（サーバーの FILE_MAX）。
pub const FILE_MAX: u64 = 20 * 1024 * 1024;
/// `fdat` 1 行の中身（バイト）＝base64url で 6000 字（サーバーの FILE_CHUNK）に収まる大きさ（スマホと同じ）。
pub const FILE_CHUNK: usize = 4500;
/// ファイル名の上限（符号位置・サーバーは 240 まで）。
pub const FILE_NAME_MAX: usize = 120;

/// 命令を作れなかった訳（送らない）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CmdError {
    /// 会話のカードの番号・許可の問いの番・カードの番号の形が違う。
    BadId,
    /// 種類（ccli・xcli・gcli／claude・gemini・codex・local）が違う。
    BadKind,
    /// モデル・強さの字の形が違う。
    BadValue,
    /// 権限の型（ask・plan）が違う。
    BadPerm,
    /// 空（送る物が無い）。
    Empty,
    /// 長すぎる。
    TooLong,
    /// 制御の字が入っている（改行の外）。
    Control,
    /// ファイルの大きさが 0 か上限の外。
    BadSize,
    /// ボタンの番号の形が違う。
    BadButton,
    /// 新しいフォルダの名前が使えない（`check_folder_name` の外）。
    BadName,
}

impl fmt::Display for CmdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            CmdError::BadId => tr("cmd.bad_id"),
            CmdError::BadKind => tr("cmd.bad_kind"),
            CmdError::BadValue => tr("cmd.bad_value"),
            CmdError::BadPerm => tr("cmd.bad_perm"),
            CmdError::Empty => tr("cmd.empty"),
            CmdError::TooLong => tr("cmd.too_long"),
            CmdError::Control => tr("cmd.control"),
            CmdError::BadSize => tr("cmd.bad_size"),
            CmdError::BadButton => tr("cmd.bad_button"),
            CmdError::BadName => tr("cmd.bad_name"),
        })
    }
}

impl std::error::Error for CmdError {}

fn b64(s: &str) -> String {
    URL_SAFE_NO_PAD.encode(s.as_bytes())
}

/// UTF-16 の字数。
pub fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

/// 文の字の確かめ: 改行（\n）の外の制御の字（0x20 未満・0x7f）は断る。長さは UTF-16 で `max` まで。
fn check_text(s: &str, max: usize) -> Result<(), CmdError> {
    if s.chars().any(|c| (c < ' ' && c != '\n') || c == '\u{7f}') {
        return Err(CmdError::Control);
    }
    if utf16_len(s) > max {
        return Err(CmdError::TooLong);
    }
    Ok(())
}

fn check_nonempty_text(s: &str, max: usize) -> Result<(), CmdError> {
    if s.is_empty() {
        return Err(CmdError::Empty);
    }
    check_text(s, max)
}

/// 欄の字を送る前にそろえる（スマホの `Reply.clean`）: 改行は \n に・タブは空白に・ほかの制御の字は落とす・
/// 行の後ろの空白と前後の空行を落とす。
pub fn clean_text(s: &str) -> String {
    let u = s.replace("\r\n", "\n").replace('\r', "\n").replace('\t', " ");
    let kept: String = u.chars().filter(|&c| c == '\n' || (c >= ' ' && c != '\u{7f}')).collect();
    let lines: Vec<&str> = kept.split('\n').map(|l| l.trim_end()).collect();
    lines.join("\n").trim_matches('\n').to_string()
}

/// CLI の会話（印 `o`・`b`）へ送らない文か（サーバーの`cli_say_unsafe` と同じ検査・当たればサーバーは `csaid … unsafe` で断る）。
/// 改行（実機で 1 つの発言になるかを確かめるまで送らない）・空・改行以外の制御の字（DEL・C1＝0x80〜0x9f も）・各行の頭（空白を除いた後）が `/` `@` `!` `#`（全角も）。
pub fn cli_say_unsafe(text: &str) -> bool {
    if text.trim().is_empty() || text.contains('\n') || text.contains('\r') || text.chars().any(|c| c.is_control()) {
        return true;
    }
    text.split('\n').any(|l| matches!(l.trim().chars().next(), Some('/' | '@' | '!' | '#' | '／' | '＠' | '！' | '＃')))
}

/// 添付の行の頭（スマホの `Files.withPaths`・PC 版の `text_with_paths` と同じ・サーバーの`CLI_SAY_ATTACH_PREFIX`）。
pub const ATTACH_PREFIX: &str = "添付: ";

/// `cli_say_unsafe` のサーバー（caps `clisay2`）版。`listed`＝「/」の一覧にある名前か（一覧が無い・空なら常に false を返す）。
/// 1 行目: 頭に空白の無い「/名前」（か「/名前 …」）で、一覧にある名前だけ通す（` /x`・一覧に無い・全角の `／` は止める）。ほかは今まで通り頭が `@` `!` `#`（全角も）・`/` は止める。
/// 2 行目から: どれも「添付: ＋中身」（頭に空白なし・中身が空白だけでない）の時だけ通す（サーバーは空白で 1 行につないで打つ）。それ以外の改行は止める。
pub fn cli_say_unsafe2(text: &str, listed: impl Fn(&str) -> bool) -> bool {
    if text.trim().is_empty() || text.contains('\r') || text.chars().any(|c| c.is_control() && c != '\n') {
        return true;
    }
    let mut lines = text.split('\n');
    let first = lines.next().unwrap_or("");
    if lines.any(|l| l.strip_prefix(ATTACH_PREFIX).is_none_or(|rest| rest.trim().is_empty())) {
        return true;
    }
    if let Some(rest) = first.strip_prefix('/') {
        let name = rest.split(char::is_whitespace).next().unwrap_or("");
        return name.is_empty() || !listed(name);
    }
    matches!(first.trim().chars().next(), Some('/' | '@' | '!' | '#' | '／' | '＠' | '！' | '＃'))
}

/// サーバー（caps `clisaynl`）版: 改行のある文も通す（サーバーが改行を空白につないで 1 行で打つ）。空・`\r`・改行以外の制御の字・各行の頭（空白を除いた後）が `/` `@` `!` `#`（全角も）の文は今まで通り止める。
/// `listed`＝`Some`（`clisay2` のサーバー）なら、1 行目だけ頭に空白の無い「/名前」で一覧にある名前を通す（ほかの行の頭の `/` は止める）。`None` なら「/」の頭は全部止める。
pub fn cli_say_unsafe_nl(text: &str, listed: Option<&dyn Fn(&str) -> bool>) -> bool {
    if text.trim().is_empty() || text.contains('\r') || text.chars().any(|c| c.is_control() && c != '\n') {
        return true;
    }
    text.split('\n').enumerate().any(|(i, l)| {
        if let (0, Some(listed), Some(rest)) = (i, listed, l.strip_prefix('/')) {
            let name = rest.split(char::is_whitespace).next().unwrap_or("");
            return name.is_empty() || !listed(name);
        }
        matches!(l.trim().chars().next(), Some('/' | '@' | '!' | '#' | '／' | '＠' | '！' | '＃'))
    })
}

/// サーバー（caps `clisaynl2`）版: サーバーが改行を空白にせず貼り付けの中の改行のまま打つ＝各行の頭の `/` `@` `!` `#` を止めるのは 1 行目（頭の空行を除いた先頭）だけ。
/// 空・`\r`・改行以外の制御の字は今まで通り止める。空白の後が `/` で始まる文はサーバーが今まで通り 1 行につなぐ＝`cli_say_unsafe_nl` と同じに全部の行を見る（`listed` も同じ）。
pub fn cli_say_unsafe_nl2(text: &str, listed: Option<&dyn Fn(&str) -> bool>) -> bool {
    if text.trim_start().starts_with('/') {
        return cli_say_unsafe_nl(text, listed);
    }
    if text.trim().is_empty() || text.contains('\r') || text.chars().any(|c| c.is_control() && c != '\n') {
        return true;
    }
    let first = text.trim_matches('\n').split('\n').next().unwrap_or("");
    matches!(first.trim().chars().next(), Some('/' | '@' | '!' | '#' | '／' | '＠' | '！' | '＃'))
}

/// 頭が `@` `/` `!`（全角も）の文か（PC の欄では候補・命令になる＝スマホは送らない）。空も真。
/// `csay` はサーバーが「/」の一覧にある名前の時だけ通す＝ここは目安（作る側は断らない）。
pub fn say_unsafe(text: &str) -> bool {
    match text.trim().chars().next() {
        None => true,
        Some(c) => matches!(c, '@' | '/' | '!' | '＠' | '／' | '！'),
    }
}

/// 数の字（1〜18 桁）。
fn id_ok(n: u64) -> bool {
    n.to_string().len() <= 18
}

/// `cliacp 1`（caps `cliacp`）: サーバーの表の種類の CLI の会話も扱う＝`cli kinds` の行が来て、一覧・`cli dirs` に表の種類も入る。
/// **接続ごとに 1 回・`sessions` より先に**（最初の `cli dirs` から表の種類が入る）。言わないサーバーへは送らない（`Caps::allows`）。
pub const CMD_CLIACP: &str = "cliacp 1";

/// `clicap 1`（caps `clicap`）: 種類ごとの「できる事の表」の行（`cap <種類> <鍵>=<値> …`）を、`cli kinds` の行の直後に出してもらう。
/// **接続ごとに 1 回・`cliacp 1` の後・`sessions` より先に**。言わないサーバーへは送らない（`Caps::allows`）。
pub const CMD_CLICAP: &str = "clicap 1";

/// 担当の種類（cli の会話）。サーバーの `ACP_KIND_RE`（`[a-z][a-z0-9]{0,10}cli`）と同じ形＝ccli・xcli・gcli と、
/// サーバーの表の種類（Gemini CLI 等・caps `cliacp`・`cliacp 1` を言った接続にだけ来る・名前と色は `cli kinds`）。
pub fn is_live_kind(k: &str) -> bool {
    let Some(head) = k.strip_suffix("cli") else { return false };
    let b = head.as_bytes();
    (1..=11).contains(&b.len()) && b[0].is_ascii_lowercase() && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
}

/// エージェントの種類（anew）。
pub fn is_agent_kind(k: &str) -> bool {
    matches!(k, "claude" | "gemini" | "codex" | "local")
}

/// モデル・強さの字の形（サーバーの CM_VALUE_RE ＝ `[a-z0-9][a-z0-9._\[\]-]{0,47}`）。
pub fn opt_value_ok(v: &str) -> bool {
    let b = v.as_bytes();
    !b.is_empty()
        && b.len() <= 48
        && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
        && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"._[]-".contains(c))
}

/// 権限の型（`ask`＝毎回聞く・`plan`＝計画だけ・`auto`＝AI が判断して進める）。どれを選べるかは `cli opts <種類>` の表の `perms` が言う。
pub fn opt_perm_ok(p: &str) -> bool {
    matches!(p, "ask" | "plan" | "auto")
}

/// 新しい Antigravity の会話の最初の文の頭に付ける「オーケストラ」の命令（サーバー・caps `agyboost`）。
pub const BOOST_PREFIX: &str = "/boost ";
pub const SWARM_PREFIX: &str = "/swarm ";

/// 許可の問いの番（`p` と数字 1〜9 桁）。
pub fn rid_ok(r: &str) -> bool {
    r.len() >= 2 && r.len() <= 10 && r.starts_with('p') && r[1..].bytes().all(|c| c.is_ascii_digit())
}

// ---------------------------------------------------------------- 一覧・追う・前に出す・監視・生きている

/// `sessions <段>`: 会話の一覧を頼む。段は 1〜11（4＝Codex 等も・7＝CLI の会話も・10＝ログイン切れの知らせまで・11＝会話の物の塊 `co` も）。0＝やめる。
pub fn cmd_sessions(level: u8) -> String {
    format!("sessions {level}")
}

/// `watch <local_id>`（None＝`watch -`＝やめる）: その会話の流れを追う。番号の形が違えば `BadId`（送らない）。
pub fn cmd_watch(lid: Option<&str>) -> Result<String, CmdError> {
    if lid.is_some_and(|l| !valid_lid(l)) {
        return Err(CmdError::BadId);
    }
    Ok(format!("watch {}", lid.unwrap_or("-")))
}

/// 1 本の接続で同時に追える会話の数の上限（サーバーの`MWATCH_MAX`・caps `mwatch`）。
pub const MWATCH_MAX: usize = 4;

/// `watchset <local_id> …`（サーバー・caps `mwatch`）: 追う会話の**集合**を言う（空＝`watchset -`＝全部やめる）。
/// サーバーは前の集合と比べ、残す会話はそのまま・外す会話は止め・足す会話を新しい番で始める。
/// 5 個以上は `TooLong`・番号の形が違う・同じ会話が重なるのは `BadId`（送らない＝サーバーは断って接続ごと切る）。
pub fn cmd_watchset<S: AsRef<str>>(lids: &[S]) -> Result<String, CmdError> {
    if lids.len() > MWATCH_MAX {
        return Err(CmdError::TooLong);
    }
    for (i, l) in lids.iter().enumerate() {
        if !valid_lid(l.as_ref()) || lids[..i].iter().any(|x| x.as_ref() == l.as_ref()) {
            return Err(CmdError::BadId);
        }
    }
    if lids.is_empty() {
        return Ok("watchset -".to_owned());
    }
    Ok(format!("watchset {}", lids.iter().map(AsRef::as_ref).collect::<Vec<&str>>().join(" ")))
}

/// 1 回の `cmore` で頼む塊の数の上限（サーバーの `CMORE_MAX`）。
pub const MORE_ASK: u32 = 80;

/// `cmore <local_id> <番> <今の一番古い通し> <数>`（caps `cmore`）: 見ている会話の、その通しより前の塊を頼む（答えは `cbo`…・`cme`）。
/// 番号の形が違えば `BadId`・数が 1〜`MORE_ASK` の外は `BadValue`（送らない＝サーバーは断って接続ごと切る）。
pub fn cmd_cmore(lid: &str, epoch: u32, seq: i64, n: u32) -> Result<String, CmdError> {
    if !valid_lid(lid) || epoch > 999_999_999 || seq.unsigned_abs() > 999_999_999_999_999_999 {
        return Err(CmdError::BadId);
    }
    if !(1..=MORE_ASK).contains(&n) {
        return Err(CmdError::BadValue);
    }
    Ok(format!("cmore {lid} {epoch} {seq} {n}"))
}

/// `side 1|0`（サーバー・caps `side`）: 右のサイドバーの行（ctx・todo・term）を受ける・やめる。**言った接続にだけ**行が来る
/// （言わない接続＝監視・スマホには来ない）。`1` を言うと見ている会話の今の分が送り直される＝`watch` より先に言う。
pub fn cmd_side(on: bool) -> String {
    format!("side {}", u8::from(on))
}

/// `side 2`（サーバー・caps `ctxu`）: `side 1` に加えて、`ctx` の行を広い形（ウィンドウの確かさ・圧縮後の不明）で受ける。caps に `ctxu` のサーバーへだけ言う（`Caps::allows`）。
pub fn cmd_side_wide() -> String {
    "side 2".to_string()
}

/// `sugv 1|0`（caps `sug`）: この接続の入力欄が見えている（ウィンドウが出ていて、追っている会話の枠が開いている）か。見る会話は `watch`・`watchset`。
/// ウィンドウを隠した・最小化した時は `0`（主の接続を閉じる前に言う）。言わないサーバーへは送らない（`Caps::allows`）。
pub fn cmd_sugv(on: bool) -> String {
    cmd_sugv_level(u8::from(on))
}

/// `sugv 0|1|2`: 2＝見えていて、候補が出ない訳の行（`cli sgw`・caps `sugw`）も読める（サーバーが `sugw` を言う時だけ・言わないサーバーへは `Caps::allows` が断る）。
/// 0 と 1 以外の値（2 の他）は 1 と同じ扱いにならないよう 0 に落とす。
pub fn cmd_sugv_level(level: u8) -> String {
    format!("sugv {}", if level == 1 || level == 2 { level } else { 0 })
}

/// 一覧に出す CLI の会話の日数の選び肢（サーバーの`cliall`・0＝動いている会話だけ）。ほかの値を言うとサーバーは接続ごと切る。
pub const CLI_ALL_DAYS: [u32; 5] = [0, 1, 3, 7, 30];

/// `cliall <日数>`（サーバー・caps `cliallsel`）: この接続の一覧に出す CLI の会話の日数（0・1・3・7・30）。接続ごとに言い、切れたら忘れる。
/// 言うとサーバーは一覧（`sessions` の行）をすぐ送り直す。選び肢の外は `BadValue`（送らない）。
pub fn cmd_cliall(days: u32) -> Result<String, CmdError> {
    if !CLI_ALL_DAYS.contains(&days) {
        return Err(CmdError::BadValue);
    }
    Ok(format!("cliall {days}"))
}

/// `clisay 1|0`（サーバー・caps `clisay`）: この接続で CLI の会話のカードの印 `b`（バックグラウンドで待機していて今送れる）を読む・読まない。
/// 言うとサーバーは一覧（`sessions`）をすぐ送り直す。0・1 以外はサーバーが接続ごと切る。言わないサーバーへは送らない。
pub fn cmd_clisay(on: bool) -> String {
    format!("clisay {}", u8::from(on))
}

/// `front <local_id>`: その会話を PC の画面の前に出す。番号の形が違えば `BadId`（送らない）。
pub fn cmd_front(lid: &str) -> Result<String, CmdError> {
    if !valid_lid(lid) {
        return Err(CmdError::BadId);
    }
    Ok(format!("front {lid}"))
}

/// `topen <local_id> auto|fork`（caps `topen`）: その会話を PC の画面のターミナルのウィンドウで続ける（`fork`＝いつも別の会話として開く）。
/// 訳は `topened <local_id> <語> <開き方|->`。番号の形が違えば `BadId`（送らない）。
pub fn cmd_topen(lid: &str, fork: bool) -> Result<String, CmdError> {
    if !valid_lid(lid) {
        return Err(CmdError::BadId);
    }
    Ok(format!("topen {lid} {}", if fork { "fork" } else { "auto" }))
}

/// `slash <local_id|-> <印|->`（サーバー・caps `slash`）: 「/」の一覧を頼む。印＝こちらが持っている一覧の印（同じなら中身の代わりに `=` が来る）・
/// 会話が None＝`-`＝作業フォルダの無い一覧（この PC のスキルと組み込み）。
pub fn cmd_slash(lid: Option<&str>, have: Option<&str>) -> Result<String, CmdError> {
    if lid.is_some_and(|l| !valid_lid(l)) {
        return Err(CmdError::BadId);
    }
    if have.is_some_and(|h| h.len() != 10 || !h.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))) {
        return Err(CmdError::BadId);
    }
    Ok(format!("slash {} {}", lid.unwrap_or("-"), have.unwrap_or("-")))
}

/// `slash new:<種類> <印|-> <作業フォルダ b64|->`（サーバー・caps `clinew3`）: 新しい会話の画面の「/」の一覧を頼む。
/// 答えは `slash new:<種類> <印> <中身|=|->`（作業フォルダは返らない＝替えたら印を捨てて頼み直す）。フォルダが空なら `-`。
pub fn cmd_slash_new(kind: &str, have: Option<&str>, dir: &str) -> Result<String, CmdError> {
    if !is_live_kind(kind) {
        return Err(CmdError::BadKind);
    }
    if have.is_some_and(|h| h.len() != 10 || !h.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))) {
        return Err(CmdError::BadId);
    }
    let d = if dir.is_empty() { "-".to_owned() } else { dir_arg(dir)? };
    Ok(format!("slash new:{kind} {} {d}", have.unwrap_or("-")))
}

/// 監視専用の接続の最初の行。
pub const CMD_NOTIFY: &str = "notify 1";
pub const CMD_PING: &str = "ping";
pub const CMD_USAGE: &str = "usage";
pub const CMD_USAGE2: &str = "usage2";

// ---------------------------------------------------------------- 会話へ打つ（caps: convsay）

/// `csay <local_id> <base64url|.> [b]`: 見ている会話へ打つ。空の文＝`.`＝「送る」だけ（PC の灰色の候補）。
/// `back`＝送れた後に前の会話へ戻す。字は `clean_text` を通した物を渡す事（制御の字は断る）。
pub fn cmd_csay(lid: &str, text: &str, back: bool) -> Result<String, CmdError> {
    if !valid_lid(lid) {
        return Err(CmdError::BadId);
    }
    check_text(text, SAY_MAX)?;
    let body = if text.is_empty() { ".".to_string() } else { b64(text) };
    Ok(format!("csay {lid} {body}{}", if back { " b" } else { "" }))
}

/// `cfwd <送り元 local_id> <送り先 local_id> <base64url>`（caps `xfwd`・会話どうしの転送）: 送り元の会話の字を、送り先の会話へ「転送」の印つきで打つ。
/// 字の検査は `csay` と同じ（`SAY_MAX`・制御の字は断る）。空は送れない（`csay` の `.` は無い）。送り元と送り先が同じ会話でも作れる（サーバーが `same` で断る）。
/// 訳は `cfwdd <送り元> <送り先> <語>`。
pub fn cmd_cfwd(from: &str, to: &str, text: &str) -> Result<String, CmdError> {
    if !valid_lid(from) || !valid_lid(to) {
        return Err(CmdError::BadId);
    }
    check_nonempty_text(text, SAY_MAX)?;
    Ok(format!("cfwd {from} {to} {}", b64(text)))
}

/// `say <札の番号> <釦の番号|-> <base64url> [b]`: 返事のカードの会話へ書いた文（空は送れない＝灰色の候補は `hint`）。
/// ボタンの番号は 0〜9（ボタンの言葉をそのまま送る時にその番号・書いた文なら None）。
pub fn cmd_say(id: u64, button: Option<u8>, text: &str, back: bool) -> Result<String, CmdError> {
    if !id_ok(id) {
        return Err(CmdError::BadId);
    }
    if button.is_some_and(|n| n > 9) {
        return Err(CmdError::BadButton);
    }
    check_nonempty_text(text, SAY_MAX)?;
    let n = button.map_or("-".to_string(), |n| n.to_string());
    Ok(format!("say {id} {n} {}{}", b64(text), if back { " b" } else { "" }))
}

/// `hint <札の番号>|- [b]`: 欄が空の「送る」（PC の灰色の候補）。`-`＝今前に出ている会話（`back` はカードの時だけ）。
pub fn cmd_hint(id: Option<u64>, back: bool) -> Result<String, CmdError> {
    match id {
        None => Ok("hint -".to_string()),
        Some(n) if id_ok(n) => Ok(format!("hint {n}{}", if back { " b" } else { "" })),
        Some(_) => Err(CmdError::BadId),
    }
}

/// `choose <札の番号> <n>`: 選択肢の n 番（0〜9）を選ぶ（訳は `answer`）。
pub fn cmd_choose(id: u64, n: u8) -> Result<String, CmdError> {
    if !id_ok(id) {
        return Err(CmdError::BadId);
    }
    if n > 9 {
        return Err(CmdError::BadButton);
    }
    Ok(format!("choose {id} {n}"))
}

// ---------------------------------------------------------------- 直してほしい

pub(crate) fn is_format_char(c: char) -> bool {
    // Unicode の Cf（書式の字）。ZWJ（200D）・旗のタグ（E0020〜E007F）はスマホと同じく残す側で扱う。
    matches!(c as u32,
        0x00AD | 0x0600..=0x0605 | 0x061C | 0x06DD | 0x070F | 0x0890..=0x0891 | 0x08E2 | 0x180E
        | 0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x2064 | 0x2066..=0x206F | 0xFEFF | 0xFFF9..=0xFFFB
        | 0x110BD | 0x110CD | 0x13430..=0x1343F | 0x1BCA0..=0x1BCA3 | 0x1D173..=0x1D17A | 0xE0001 | 0xE0020..=0xE007F)
}

/// 「直してほしい」の字の掃除（サーバーと同じ）: `\r\n` は空白 1 つ・制御の字（Cc）と書式の字（Cf）は空白に
/// （絵文字をつなぐ ZWJ と旗のタグは残す）・前後の空白を落とす。
pub fn fb_clean(s: &str) -> String {
    let u = s.replace("\r\n", " ");
    let m: String = u
        .chars()
        .map(|c| {
            if c.is_control() || (is_format_char(c) && c != '\u{200d}' && !(0xE0020..=0xE007F).contains(&(c as u32))) {
                ' '
            } else {
                c
            }
        })
        .collect();
    m.trim().to_string()
}

/// `fb <base64url>`: 直してほしい（300 字まで・掃除した後で数える）。掃除の後に空なら Empty（サーバーは空を書かない）。
pub fn cmd_fb(text: &str) -> Result<String, CmdError> {
    let t = fb_clean(text);
    if t.is_empty() {
        return Err(CmdError::Empty);
    }
    if t.chars().count() > FB_MAX {
        return Err(CmdError::TooLong);
    }
    Ok(format!("fb {}", b64(&t)))
}

// ---------------------------------------------------------------- CLI の会話（caps: clilive・cliopts・clinew2）

/// `cli dirs`: 始められる CLI と作業フォルダの候補を頼む。
pub fn cmd_cli_dirs() -> String {
    "cli dirs".to_string()
}

fn dir_arg(dir: &str) -> Result<String, CmdError> {
    if dir.is_empty() {
        return Err(CmdError::Empty);
    }
    if dir.chars().any(|c| c < ' ' || c == '\u{7f}') {
        return Err(CmdError::Control);
    }
    if utf16_len(dir) > DIR_MAX {
        return Err(CmdError::TooLong);
    }
    Ok(b64(dir))
}

/// 新しいフォルダの名前の字数の上限（UTF-16・サーバーと同じ）。
pub const FOLDER_NAME_MAX: usize = 100;

/// 新しいフォルダの名前が使えない訳（`check_folder_name`・画面の一言は `Display`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderNameError {
    Empty,
    TooLong,
    /// `/` `\` が入っている（作れるのは 1 つの階層だけ）。
    Separator,
    /// `<>:"|?*` か制御の字。
    BadChar,
    /// `.` で始まる（`..` も）。
    LeadingDot,
    /// 末尾が空白か `.`。
    TrailingSpace,
    /// Windows の予約名（CON・PRN・AUX・NUL・COM1-9・LPT1-9・`CON.txt` のように拡張子つきも）。
    Reserved,
    /// 一時フォルダ用の名前（`temp`・`tmp`・`fleet-work` で始まる名前・大文字小文字は問わない・サーバーの `cli_dir_skip` が断る名前）。
    Temporary,
    /// ホームに直に作る時の `AppData`（設定の置き場・大文字小文字は問わない・サーバーが bad で断る）。
    HomeSettings,
}

impl fmt::Display for FolderNameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            FolderNameError::Empty => tr("fname.empty"),
            FolderNameError::TooLong => tr("fname.too_long"),
            FolderNameError::Separator => tr("fname.separator"),
            FolderNameError::BadChar => tr("fname.bad_char"),
            FolderNameError::LeadingDot => tr("fname.leading_dot"),
            FolderNameError::TrailingSpace => tr("fname.trailing_space"),
            FolderNameError::Reserved => tr("fname.reserved"),
            FolderNameError::Temporary => tr("fname.temporary"),
            FolderNameError::HomeSettings => tr("fname.home_settings"),
        })
    }
}

/// 新しいフォルダの名前の決まり（`cli mkdir` を送る前に端末でも見る・サーバーも同じ決まりで断る）:
/// 1 つの階層だけ（`/` `\` なし）・`.` で始まらない（`..` 不可）・`<>:"|?*` と制御文字なし・末尾が空白や `.` でない・
/// Windows の予約名（CON PRN AUX NUL COM1-9 LPT1-9・拡張子つきも）でない・UTF-16 で 1〜100 字。
/// 制御文字は C1（U+0080〜009F）も不可・末尾で見る空白は半角の空白だけ（サーバーの `mkdir_name_ok`・スマホの `Conv.mkdirNameOk` と同じ表）。
/// サーバーの `cli_dir_skip` が断る名前（`temp`・`tmp`・`fleet-work` で始まる名前・大文字小文字は問わない）もここで断る（スマホの `Conv.mkdirNameTemp` と同じ）。
pub fn check_folder_name(name: &str) -> Result<(), FolderNameError> {
    if name.is_empty() {
        return Err(FolderNameError::Empty);
    }
    if utf16_len(name) > FOLDER_NAME_MAX {
        return Err(FolderNameError::TooLong);
    }
    if name.contains(['/', '\\']) {
        return Err(FolderNameError::Separator);
    }
    if name.chars().any(|c| c.is_control() || "<>:\"|?*".contains(c)) {
        return Err(FolderNameError::BadChar);
    }
    if name.starts_with('.') {
        return Err(FolderNameError::LeadingDot);
    }
    if name.ends_with('.') || name.ends_with(' ') {
        return Err(FolderNameError::TrailingSpace);
    }
    // 予約名は最初の `.` の前（`CON.txt`・`nul.x.y` も）。前の空白は Windows が落とすので落として見る
    let stem = name.split('.').next().unwrap_or("").trim_end_matches(' ').to_ascii_uppercase();
    let b = stem.as_bytes();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") || (b.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && (b'1'..=b'9').contains(&b[3]));
    if reserved {
        return Err(FolderNameError::Reserved);
    }
    let low = name.to_lowercase();
    if low == "temp" || low == "tmp" || low.starts_with("fleet-work") {
        return Err(FolderNameError::Temporary);
    }
    Ok(())
}

/// `check_folder_name` に、置く場所の決まりを足す: ホーム（親なし）の直下の `AppData` は断る（サーバーが `OBJ_DENY_HOME` の名前を bad にする・
/// 点で始まる鍵の置き場の名前は上で断っている）。親が選んだフォルダの時は場所の中身を端末は知らない＝サーバーが `bad`・`noparent` で断る。
pub fn check_folder_name_at(at_home: bool, name: &str) -> Result<(), FolderNameError> {
    check_folder_name(name)?;
    if at_home && name.eq_ignore_ascii_case("AppData") {
        return Err(FolderNameError::HomeSettings);
    }
    Ok(())
}

/// `cli mkdir <親の道の b64url|-> <名前の b64url>`（caps `climkdir`）: 親の下に 1 つ新しいフォルダを作る。
/// `parent` が None ＝ `-`＝ホーム。名前は `check_folder_name` の決まり（外は `CmdError::BadName`＝送らない）。
/// 訳は `cli mkdird <結果> <作った道|->`（ok・exists の後にサーバーが新しい `cli dirs` を送り直す）。
pub fn cmd_cli_mkdir(parent: Option<&str>, name: &str) -> Result<String, CmdError> {
    check_folder_name_at(parent.is_none(), name).map_err(|_| CmdError::BadName)?;
    let p = match parent {
        Some(p) => dir_arg(p)?,
        None => "-".to_string(),
    };
    Ok(format!("cli mkdir {p} {}", b64(name)))
}

/// `cli new <種類> <作業フォルダの b64> <最初の文の b64>`（古い形＝モデル・強さ・権限はサーバーの既定）。
/// 作業フォルダは `cli dirs` の候補の道（サーバーは候補に無い道を `nodir` で断る）。
pub fn cmd_cli_new(kind: &str, dir: &str, text: &str) -> Result<String, CmdError> {
    if !is_live_kind(kind) {
        return Err(CmdError::BadKind);
    }
    let d = dir_arg(dir)?;
    check_nonempty_text(text, SAY_MAX)?;
    Ok(format!("cli new {kind} {d} {}", b64(text)))
}

/// `cli new2 <種類> <作業フォルダ b64> <model|-> <effort|-> <ask|plan> <最初の文 b64>`（サーバー・caps に `clinew2`）。
/// model・effort は None＝既定（`-`）。値は `cli opts` の表の中から選ぶ（表の外はサーバーが `badopt` で断る）。
pub fn cmd_cli_new2(kind: &str, dir: &str, model: Option<&str>, effort: Option<&str>, perm: &str, text: &str) -> Result<String, CmdError> {
    if !is_live_kind(kind) {
        return Err(CmdError::BadKind);
    }
    if model.is_some_and(|v| !opt_value_ok(v)) || effort.is_some_and(|v| !opt_value_ok(v)) {
        return Err(CmdError::BadValue);
    }
    if !opt_perm_ok(perm) {
        return Err(CmdError::BadPerm);
    }
    let d = dir_arg(dir)?;
    check_nonempty_text(text, SAY_MAX)?;
    Ok(format!("cli new2 {kind} {d} {} {} {perm} {}", model.unwrap_or("-"), effort.unwrap_or("-"), b64(text)))
}

/// `cli opts <種類>`: 新しい会話の選択肢（モデル・強さ・権限）の表を頼む（サーバー・caps に `cliopts`）。
/// 表が出来ていなければ空で返り、出来たら同じ接続へ送り直される。
pub fn cmd_cli_opts(kind: &str) -> Result<String, CmdError> {
    if !is_live_kind(kind) {
        return Err(CmdError::BadKind);
    }
    Ok(format!("cli opts {kind}"))
}

/// `cli perm <local_id> <p番> y|n`: CLI の会話の許可の問いへ答える（y＝許す・n＝断る）。
pub fn cmd_cli_perm(lid: &str, rid: &str, yes: bool) -> Result<String, CmdError> {
    if !valid_lid(lid) || !rid_ok(rid) {
        return Err(CmdError::BadId);
    }
    Ok(format!("cli perm {lid} {rid} {}", if yes { "y" } else { "n" }))
}

/// 許可の問いの字（サーバーが送った「道具<TAB>中身」そのまま）の印: SHA-256 の頭 16 桁（サーバーの `perm_mark` と同じ）。
pub fn text_mark(text: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(text.as_bytes()).iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// 断る一言の字数の上限（サーバーの HOOKPERM_NOTE_MAX）。
pub const PERM_NOTE_MAX: usize = 200;

/// `cli perm <local_id> <p番> <種類> [一言の b64]`（サーバー・その問いの `cli permk` に出た種類だけ）: allow_session＝この会話の間は許可・
/// reject_once に一言＝断る理由として AI へ（permk に note がある問いだけ・1 行にまとめ、上限の字数で切る）。
pub fn cmd_cli_perm_kind(lid: &str, rid: &str, kind: &str, note: Option<&str>) -> Result<String, CmdError> {
    if !valid_lid(lid) || !rid_ok(rid) {
        return Err(CmdError::BadId);
    }
    if !matches!(kind, "allow_once" | "allow_session" | "allow_always" | "reject_once" | "reject_always") {
        return Err(CmdError::BadKind);
    }
    let note: String = note.map(|n| n.split_whitespace().collect::<Vec<_>>().join(" ")).unwrap_or_default();
    let note: String = note.chars().filter(|c| !c.is_control()).collect();
    let mut cut = String::new();
    for ch in note.chars() {
        if cut.encode_utf16().count() + ch.len_utf16() > PERM_NOTE_MAX {
            break;
        }
        cut.push(ch);
    }
    if cut.is_empty() {
        return Ok(format!("cli perm {lid} {rid} {kind}"));
    }
    if kind != "reject_once" {
        return Err(CmdError::BadKind);
    }
    Ok(format!("cli perm {lid} {rid} {kind} {}", b64(&cut)))
}

/// `cli stop <local_id>`: CLI の会話の今の番を止める。
pub fn cmd_cli_stop(lid: &str) -> Result<String, CmdError> {
    if !valid_lid(lid) {
        return Err(CmdError::BadId);
    }
    Ok(format!("cli stop {lid}"))
}

// ---------------------------------------------------------------- エージェント（caps: agents）

/// `agents`: 使えるエージェントの並びを頼む。
pub fn cmd_agents() -> String {
    "agents".to_string()
}

/// `anew <claude|gemini|codex|local> <base64url>`: エージェントと新しい会話を始める（訳は `anewed`）。
pub fn cmd_anew(kind: &str, text: &str) -> Result<String, CmdError> {
    if !is_agent_kind(kind) {
        return Err(CmdError::BadKind);
    }
    check_nonempty_text(text, SAY_MAX)?;
    Ok(format!("anew {kind} {}", b64(text)))
}

// ---------------------------------------------------------------- ファイル（caps: files）

/// 名前を行に載せる形へ（制御の字は `_`・長ければ拡張子を残して切る・空は `file`）。スマホの `Files.cleanName`。
pub fn clean_file_name(name: &str) -> String {
    let s: String = name.trim().chars().map(|c| if c < ' ' || c == '\u{7f}' { '_' } else { c }).collect();
    if s.is_empty() {
        return "file".to_string();
    }
    if s.chars().count() <= FILE_NAME_MAX {
        return s;
    }
    let ext = match s.rfind('.') {
        Some(i) if i > 0 && s[i..].chars().count() <= 12 => &s[i..],
        _ => "",
    };
    let head: String = s.chars().take(FILE_NAME_MAX - ext.chars().count()).collect();
    format!("{head}{ext}")
}

/// `fput <番号> <大きさ> <名前の b64>`: ファイルを送り始める（番号は 1〜999999999・大きさは 1〜20MiB）。
pub fn cmd_fput(fid: u32, size: u64, name: &str) -> Result<String, CmdError> {
    if fid == 0 || fid > 999_999_999 {
        return Err(CmdError::BadId);
    }
    if size == 0 || size > FILE_MAX {
        return Err(CmdError::BadSize);
    }
    Ok(format!("fput {fid} {size} {}", b64(&clean_file_name(name))))
}

/// `fdat <番号> <位置> <中身の b64>`: `data` の `off` から `FILE_CHUNK` バイトまでの 1 行。`off` が終わりを越えれば None。
pub fn cmd_fdat(fid: u32, data: &[u8], off: usize) -> Option<String> {
    if off >= data.len() {
        return None;
    }
    let end = (off + FILE_CHUNK).min(data.len());
    Some(format!("fdat {fid} {off} {}", URL_SAFE_NO_PAD.encode(&data[off..end])))
}

/// `fend <番号> <sha256>`: 終わり（全体の SHA-256 の小文字の16進）。
pub fn cmd_fend(fid: u32, data: &[u8]) -> String {
    format!("fend {fid} {}", super::hex(&Sha256::digest(data)))
}
