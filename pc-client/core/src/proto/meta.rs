//! 会話の「素性」の行（`sm`・サーバーの caps `smeta`）の読みと、頼む命令（`smeta 1`）の作り（入出力なし）。
//!
//! - `smeta 1` … 接続ごとに 1 回言う。言った接続にだけ、一覧の会話ごとに `sm` の行が来る（変わった時だけ・一覧から消えた会話の分は来ない）。
//! - `sm <local_id> <cwd b64url|-> <作った ms|-> <枝 b64url|->` … 作業フォルダ（ホームなら `~`）・会話を作った時刻・git の枝。分からない欄は `-`。
//!
//! 形の違う行は `None`（呼ぶ側 `proto::parse` が読み飛ばす）。字は掃除する（制御の字・向きを変える字・書式の字・幅の無い字を消す）。

use super::{Msg, clean_line, num, unb64, valid_lid};

/// 作業フォルダの字の上限（越える分は切る）。
pub const SM_CWD_MAX: usize = 500;
/// 枝の名前の字の上限。
pub const SM_BRANCH_MAX: usize = 200;
/// base64 の長さの上限（サーバーは行を 6000 字までに収める＝それより長い欄は偽物として捨てる）。
const B64_MAX: usize = 2400;

/// 会話 1 本の素性（`sm` の 1 行）。
#[derive(Debug, Clone, PartialEq)]
pub struct SessionMeta {
    pub lid: String,
    /// 作業フォルダ（ホームは `~`・分からなければ None）。
    pub cwd: Option<String>,
    /// 会話を作った時刻（ms・分からなければ None）。
    pub created: Option<u64>,
    /// git の枝（無ければ None）。
    pub branch: Option<String>,
}

/// `smeta 1`: 会話ごとの素性（`sm`）を頼む。**接続ごとに 1 回**（caps `smeta` を言うサーバーにだけ）。
pub const CMD_SMETA: &str = "smeta 1";

/// 字の欄（`-` か base64url）。形が違えば Err・`-`・空は Ok(None)。
fn text_field(s: &str, max: usize) -> Result<Option<String>, ()> {
    if s == "-" {
        return Ok(None);
    }
    if s.len() > B64_MAX {
        return Err(());
    }
    let t = clean_line(&unb64(s).ok_or(())?, max);
    Ok((!t.is_empty()).then_some(t))
}

/// `sm <local_id> <cwd b64url|~|-> <ms|-> <枝 b64url|->`。
pub fn parse_sm(p: &[&str]) -> Option<Msg> {
    if p.len() != 5 || !valid_lid(p[1]) {
        return None;
    }
    // ホームそのものはサーバーが生の `~` で書く（base64url の字には `~` が無い＝b64 で読まずにそのまま通す）
    let cwd = if p[2] == "~" { Some("~".to_string()) } else { text_field(p[2], SM_CWD_MAX).ok()? };
    let created = if p[3] == "-" { None } else { Some(num(p[3])?) };
    let branch = text_field(p[4], SM_BRANCH_MAX).ok()?;
    Some(Msg::Meta(SessionMeta { lid: p[1].to_string(), cwd, created, branch }))
}
