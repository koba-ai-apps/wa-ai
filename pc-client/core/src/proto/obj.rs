//! 会話の「物の塊」（画像・成果物・サーバー・caps `objs`・`sessions 11`）の行の読みと、取る命令（`oget`）の作り（入出力なし）。
//!
//! - `co <番> <通し> <時刻ms> <oid> <種類> <大きさ> <名前b64url>` … 物の塊（**中身は載せない**）。`<番>`・`<通し>` は `cb` と同じ数え方。
//!   同じ物は同じ oid（12 桁の小文字の 16 進）＝同じ oid が再び来たら、新しい大きさ・時刻に置き換える。
//!   種類 `w` だけは後ろに欄が増え得る: `a`＝アーティファクト（無ければ HTML・知らない欄は読み捨てる）。
//! - `oput <会話> <oid> <大きさ> <種類> <名前b64url>` → `odat <oid> <位置> <中身b64url>` … → `oend <oid> <sha256>` … `oget` への返事（中身）。
//! - `oerr <会話> <oid> <語>` … 取れない時（`oput` の前に来る）。
//!
//! 形の違う行は `None`（呼ぶ側 `proto::parse` が読み飛ばす）。

use super::{Msg, URL_SAFE_NO_PAD, epoch_of, lower_word, num, unb64, valid_lid};
use base64::Engine;
use sha2::{Digest, Sha256};

/// 物の種類（`co` の 5 つ目）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjKind {
    /// `i` 画像。
    Image,
    /// `m` Markdown。
    Markdown,
    /// `h` HTML。
    Html,
    /// `p` PDF。
    Pdf,
    /// `f` 汎用ファイル（SendUserFile・caps `objfile`）。
    File,
    /// `w` プレビュー（HTML・アーティファクトの zip の束・caps `preview`・`preview 1` を言った接続だけに来る）。
    Preview,
}

/// `objfile 1`／`objfile 0`: SendUserFile の汎用ファイル（種類 `f`）を受ける宣言。
pub const CMD_OBJFILE_ON: &str = "objfile 1";
pub const CMD_OBJFILE_OFF: &str = "objfile 0";

/// `preview 1`／`preview 0`: HTML・アーティファクトをプレビューの束（種類 `w`）で受ける宣言。
pub const CMD_PREVIEW_ON: &str = "preview 1";
pub const CMD_PREVIEW_OFF: &str = "preview 0";

impl ObjKind {
    pub fn from_char(c: &str) -> Option<ObjKind> {
        match c {
            "i" => Some(ObjKind::Image),
            "m" => Some(ObjKind::Markdown),
            "h" => Some(ObjKind::Html),
            "p" => Some(ObjKind::Pdf),
            "f" => Some(ObjKind::File),
            "w" => Some(ObjKind::Preview),
            _ => None,
        }
    }

    pub fn as_char(self) -> char {
        match self {
            ObjKind::Image => 'i',
            ObjKind::Markdown => 'm',
            ObjKind::Html => 'h',
            ObjKind::Pdf => 'p',
            ObjKind::File => 'f',
            ObjKind::Preview => 'w',
        }
    }
}

/// `co` の 1 行（物のカード）。
#[derive(Debug, Clone, PartialEq)]
pub struct ObjRef {
    pub epoch: u32,
    /// 通し番号（`cb` と共通で 1 ずつ増える）。
    pub seq: u64,
    pub ms: u64,
    pub oid: String,
    pub kind: ObjKind,
    /// 元の大きさ（バイト・画像は縮める前）。
    pub size: u64,
    pub name: String,
    /// アーティファクト（種類 `w` の後ろの欄 `a`）。
    pub artifact: bool,
    /// 取れた中身が今の物かを照らす値（大きさ・種類 `w` は後ろの欄の中身の印＝同じ大きさの書き直しも見分ける）。
    pub key: u64,
}

/// サーバーが 1 つの物として運ぶ大きさの上限（PDF の 20MB＋余裕・サーバーの `OBJ_*` と同じ桁）。これを越える `oput` は断る。
pub const OBJ_MAX_BYTES: u64 = 24 * 1024 * 1024;

/// oid の形（12 桁の小文字の 16 進）。
pub fn valid_oid(s: &str) -> bool {
    s.len() == 12 && s.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

/// `oget <会話> <oid>`: 物の中身を頼む（`sessions 11` を言った接続だけ・ふつうの `ok` が先に返り、中身は `oput`・`odat`・`oend` で来る）。
pub fn cmd_oget(lid: &str, oid: &str) -> Result<String, super::CmdError> {
    if !valid_lid(lid) || !valid_oid(oid) {
        return Err(super::CmdError::BadId);
    }
    Ok(format!("oget {lid} {oid}"))
}

/// 中身の SHA-256（小文字の 16 進・`oend` と照らす）。
pub fn sha256_hex(data: &[u8]) -> String {
    super::hex(&Sha256::digest(data))
}

/// base64url（`=` なし）→ バイト。形が違えば None・`.` は空。
fn unb64_bytes(s: &str) -> Option<Vec<u8>> {
    if s == "." {
        return Some(Vec::new());
    }
    if s.is_empty() || s.len() > 8192 || !s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-') {
        return None;
    }
    URL_SAFE_NO_PAD.decode(s).ok()
}

/// 名前（100 字まで・制御の字は空白に・空なら None）。
fn obj_name(b64: &str) -> Option<String> {
    if b64.len() > 1200 {
        return None;
    }
    clean_name(&unb64(b64)?)
}

fn clean_name(t: &str) -> Option<String> {
    let cleaned: String = t.chars().take(100).map(|c| if c.is_control() { ' ' } else { c }).collect();
    let cleaned = cleaned.trim().to_owned();
    (!cleaned.is_empty()).then_some(cleaned)
}

/// `co …`。
pub fn parse_co(p: &[&str]) -> Option<Msg> {
    if p.len() < 8 || !valid_oid(p[4]) {
        return None;
    }
    let kind = ObjKind::from_char(p[5])?;
    // 後ろの欄を足してよいのは `w` だけ（ほかの種類は今まで通りの形だけ）
    if p.len() > 8 && kind != ObjKind::Preview {
        return None;
    }
    let mut artifact = p[8..].contains(&"a");
    let name = if kind == ObjKind::Preview {
        // 題には制御の字が入らない約束＝タブで区切って欄を足した形（`題⇥a`）で来ても同じに読む
        if p[7].len() > 1200 {
            return None;
        }
        let text = unb64(p[7])?;
        let mut fields = text.split('\t');
        let title = fields.next().unwrap_or("");
        artifact |= fields.any(|f| f == "a");
        clean_name(title)?
    } else {
        obj_name(p[7])?
    };
    let size = num(p[6])?;
    let mark = |f: &&&str| f.len() == 16 && f.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c));
    let key = p[8..].iter().find(mark).and_then(|f| u64::from_str_radix(f, 16).ok()).unwrap_or(size);
    Some(Msg::Obj(ObjRef { epoch: epoch_of(p[1])?, seq: num(p[2])?, ms: num(p[3])?, oid: p[4].to_owned(), kind, size, name, artifact, key }))
}

/// `oput <会話> <oid> <大きさ> <種類> <名前b64url>`。
pub fn parse_oput(p: &[&str]) -> Option<Msg> {
    if p.len() != 6 || !valid_lid(p[1]) || !valid_oid(p[2]) {
        return None;
    }
    let size = num(p[3])?;
    if size > OBJ_MAX_BYTES {
        return None;
    }
    Some(Msg::ObjPut { lid: p[1].to_owned(), oid: p[2].to_owned(), size, kind: ObjKind::from_char(p[4])?, name: obj_name(p[5])? })
}

/// `odat <oid> <始めからの位置> <中身b64url>`。
pub fn parse_odat(p: &[&str]) -> Option<Msg> {
    if p.len() != 4 || !valid_oid(p[1]) {
        return None;
    }
    let data = unb64_bytes(p[3])?;
    Some(Msg::ObjData { oid: p[1].to_owned(), off: num(p[2])?, data })
}

/// `oend <oid> <sha256 の 16 進>`。
pub fn parse_oend(p: &[&str]) -> Option<Msg> {
    if p.len() != 3 || !valid_oid(p[1]) || p[2].len() != 64 || !p[2].bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)) {
        return None;
    }
    Some(Msg::ObjEnd { oid: p[1].to_owned(), sha: p[2].to_owned() })
}

/// `oerr <会話> <oid> <語>`（語＝stop・busy・gone・deny・big・bad・error・timeout…）。
pub fn parse_oerr(p: &[&str]) -> Option<Msg> {
    if p.len() != 4 || !valid_lid(p[1]) || !valid_oid(p[2]) || !lower_word(p[3], 12) {
        return None;
    }
    Some(Msg::ObjErr { lid: p[1].to_owned(), oid: p[2].to_owned(), word: p[3].to_owned() })
}
