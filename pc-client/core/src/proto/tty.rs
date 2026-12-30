//! PC のターミナル（PowerShell）へ直に打つ口（サーバー・caps `term2`・正は `pc-remote/README.md` の「ターミナル」の節）。入出力なし。
//!
//! - PC 版 → サーバー: `tnew <番> - <列> <行>`（作業フォルダはホーム）・`tin <番> <base64url>`（UTF-8 のバイト列・1 回 4096 バイトまで）・
//!   `tsize <番> <列> <行>`・`tclose <番>`。
//! - サーバー → PC 版（署名付き）: `tok <番> <方式>`・`terr <番> <語>`・`tout <番> <base64url>`（色の印も含む生のバイト列・UTF-8 の字が行の境で切れることがある）・
//!   `tend <番> <終わりの番号>`（-1＝15 分で閉じた・-2＝tclose・-3＝サーバーが止まる）。
//!
//! caps の `term2` は、鍵の通った TLS の接続で、keys.json の `"admin": true` の端末・config の `"term": true` のサーバーだけが言う（BLE の道では言わない）。
//! 打った字は会話の送る関所（/ @ ! の照らし）を通さない（ターミナルの目的）。中身は記録に残さない（サーバーも PC 版も）。

use super::{CmdError, Msg, URL_SAFE_NO_PAD};
use base64::Engine;

/// `tin` 1 回のバイト数の上限（サーバーの TERM_IN_MAX）。
pub const TTY_IN_MAX: usize = 4096;
/// 列・行の範囲（サーバーの決まり: 列 1〜500・行 1〜200）。
pub const TTY_COLS_MAX: u16 = 500;
pub const TTY_ROWS_MAX: u16 = 200;
/// `tout` の base64 の長さの上限（サーバーは 6000 字までに収める＝それより長い行は偽物として捨てる）。
const TTY_OUT_B64_MAX: usize = 8192;

/// 番号の形（1〜9 桁＝0 は使わない・サーバーは `\d{1,9}`）。
pub fn valid_tty_num(n: u32) -> bool {
    (1..=999_999_999).contains(&n)
}

fn num_ok(n: u32) -> Result<(), CmdError> {
    if valid_tty_num(n) { Ok(()) } else { Err(CmdError::BadId) }
}

/// `tnew <番> - <列> <行>`（作業フォルダはホーム）。列・行は範囲に収める。
pub fn cmd_tnew(num: u32, cols: u16, rows: u16) -> Result<String, CmdError> {
    num_ok(num)?;
    Ok(format!("tnew {num} - {} {}", cols.clamp(1, TTY_COLS_MAX), rows.clamp(1, TTY_ROWS_MAX)))
}

/// `tconv <番> <会話の id> <列> <行>`（サーバー・caps `tconv`）: `tnew` と同じ端末を会話の作業フォルダで開き、その会話の続きを CLI で動かす。返事は `tok`・`terr`。
pub fn cmd_tconv(num: u32, lid: &str, cols: u16, rows: u16) -> Result<String, CmdError> {
    num_ok(num)?;
    if !super::valid_lid(lid) {
        return Err(CmdError::BadId);
    }
    Ok(format!("tconv {num} {lid} {} {}", cols.clamp(1, TTY_COLS_MAX), rows.clamp(1, TTY_ROWS_MAX)))
}

/// `tsize <番> <列> <行>`。
pub fn cmd_tsize(num: u32, cols: u16, rows: u16) -> Result<String, CmdError> {
    num_ok(num)?;
    Ok(format!("tsize {num} {} {}", cols.clamp(1, TTY_COLS_MAX), rows.clamp(1, TTY_ROWS_MAX)))
}

/// `tclose <番>`。
pub fn cmd_tclose(num: u32) -> Result<String, CmdError> {
    num_ok(num)?;
    Ok(format!("tclose {num}"))
}

/// 打った字の行（UTF-8 を `TTY_IN_MAX` バイトずつ・字の途中で切らない）。`enter`＝最後に Enter（`\r`）を足す。空なら `Empty`。
pub fn cmd_tin(num: u32, text: &str, enter: bool) -> Result<Vec<String>, CmdError> {
    num_ok(num)?;
    let mut all = text.as_bytes().to_vec();
    if enter {
        all.push(b'\r');
    }
    if all.is_empty() {
        return Err(CmdError::Empty);
    }
    let mut out = Vec::new();
    let mut i = 0;
    while i < all.len() {
        let mut end = (i + TTY_IN_MAX).min(all.len());
        // 続きのバイト（10xxxxxx）の前で切らない
        while end < all.len() && end > i && all[end] & 0xC0 == 0x80 {
            end -= 1;
        }
        out.push(format!("tin {num} {}", URL_SAFE_NO_PAD.encode(&all[i..end])));
        i = end;
    }
    Ok(out)
}

/// Ctrl+C（中断）の行（`\x03`）。
pub fn cmd_tctrl_c(num: u32) -> Result<String, CmdError> {
    num_ok(num)?;
    Ok(format!("tin {num} {}", URL_SAFE_NO_PAD.encode([3u8])))
}

fn tty_num(s: &str) -> Option<u32> {
    if s.is_empty() || s.len() > 9 || !s.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

/// `tok`・`terr`・`tout`・`tend` の行（`p[0]` が種類）。形が違えば None。
pub(super) fn parse_tty(p: &[&str]) -> Option<Msg> {
    if p.len() != 3 {
        return None;
    }
    let num = tty_num(p[1])?;
    let word = |s: &str| !s.is_empty() && s.len() <= 12 && s.bytes().all(|c| c.is_ascii_lowercase());
    match p[0] {
        "tok" if word(p[2]) => Some(Msg::TtyOk { num, how: p[2].to_owned() }),
        "terr" if word(p[2]) => Some(Msg::TtyErr { num, word: p[2].to_owned() }),
        "tout" => {
            let s = p[2];
            if s.len() > TTY_OUT_B64_MAX || !s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-') {
                return None;
            }
            Some(Msg::TtyOut { num, data: URL_SAFE_NO_PAD.decode(s).ok()? })
        }
        "tend" => {
            let s = p[2];
            let digits = s.strip_prefix('-').unwrap_or(s);
            if digits.is_empty() || digits.len() > 10 || !digits.bytes().all(|c| c.is_ascii_digit()) {
                return None;
            }
            Some(Msg::TtyEnd { num, code: s.parse().ok()? })
        }
        _ => None,
    }
}
