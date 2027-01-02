//! プレビューの束（zip）の最小の読み手（記憶の中だけ・ディスクへ書かない）。
//!
//! 読むのは「保つ（stored）」と deflate だけ。ZIP64・分割・暗号・始まりや終わりの余りは断る。
//! - 名前は `valid_name` の形だけ（`..`・空・先頭の `/`・`\`・`:`・制御の字は入らない）。1 つでも違えば束ごと断る。重なった名前も断る。
//! - 大きさは**展開して出てきた中身を数えて**止める（頭に書いた数は信じない・違えば断る）。
//! - 詰めた大きさの合計は束の大きさまで（同じ中身を何度も指す束で手間を増やせない）。

use std::collections::HashSet;

/// 束そのものの上限。
pub const ZIP_MAX: usize = 8 * 1024 * 1024;
/// 開いた合計の上限。
pub const TOTAL_MAX: usize = 16 * 1024 * 1024;
/// 1 つのファイルの上限。
pub const FILE_MAX: usize = 6 * 1024 * 1024;
/// ファイルの数の上限（束の説明の `META` は数えない）。
pub const FILES_MAX: usize = 200;
/// 束の説明のファイルの名前。
pub const META: &str = "_waai.json";
/// 名前の長さの上限（バイト）。
const NAME_MAX: usize = 512;

/// 読めない訳。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZipError {
    /// 束・開いた合計・1 つ・数の上限を越えた。
    TooBig,
    /// zip の形が違う（ZIP64・分割・暗号を含む）。
    Format,
    /// 使えない名前。
    Name,
    /// 重なった名前。
    Duplicate,
    /// 知らない詰め方。
    Method,
    /// 頭に書いた大きさと、開いて出てきた大きさが違う。
    Size,
}

/// 名前の 1 本（中身はまだ開いていない）。
pub struct Entry<'a> {
    pub name: String,
    method: u16,
    size: usize,
    data: &'a [u8],
}

impl Entry<'_> {
    /// 中身を開く。`cap` を越える中身は開き切らずに止める。
    pub fn read(&self, cap: usize) -> Result<Vec<u8>, ZipError> {
        let out = match self.method {
            0 => {
                if self.data.len() > cap {
                    return Err(ZipError::TooBig);
                }
                self.data.to_vec()
            }
            8 => miniz_oxide::inflate::decompress_to_vec_with_limit(self.data, cap).map_err(|e| {
                if e.status == miniz_oxide::inflate::TINFLStatus::HasMoreOutput { ZipError::TooBig } else { ZipError::Format }
            })?,
            _ => return Err(ZipError::Method),
        };
        if out.len() != self.size {
            return Err(ZipError::Size);
        }
        Ok(out)
    }
}

/// 束の中で使ってよい名前: 区切りは `/`・各部分は空でなく `.`／`..` でなく、半角は `[A-Za-z0-9 ._@()+,=~-]`・全角は文字と数字だけ。
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= NAME_MAX
        && name.split('/').all(|part| {
            !part.is_empty()
                && part != "."
                && part != ".."
                && part.chars().all(|c| if c.is_ascii() { c.is_ascii_alphanumeric() || " ._@()+,=~-".contains(c) } else { c.is_alphanumeric() })
        })
}

fn u16_at(b: &[u8], at: usize) -> Result<u16, ZipError> {
    b.get(at..at + 2).map(|s| u16::from_le_bytes([s[0], s[1]])).ok_or(ZipError::Format)
}

fn u32_at(b: &[u8], at: usize) -> Result<u32, ZipError> {
    b.get(at..at + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]])).ok_or(ZipError::Format)
}

/// 終わりの記録（EOCD）の位置。後ろに余りがあれば無いとする。
fn end_record(zip: &[u8]) -> Result<usize, ZipError> {
    let last = zip.len().checked_sub(22).ok_or(ZipError::Format)?;
    (last.saturating_sub(u16::MAX as usize)..=last)
        .rev()
        .find(|&i| zip[i..i + 4] == *b"PK\x05\x06" && u16_at(zip, i + 20) == Ok((last - i) as u16))
        .ok_or(ZipError::Format)
}

/// 束の名前の一覧（中身は開かない）。形・名前・重なり・数はここで確かめる。
pub fn entries(zip: &[u8]) -> Result<Vec<Entry<'_>>, ZipError> {
    if zip.len() > ZIP_MAX {
        return Err(ZipError::TooBig);
    }
    let end = end_record(zip)?;
    let (disk, cd_disk, here, count) = (u16_at(zip, end + 4)?, u16_at(zip, end + 6)?, u16_at(zip, end + 8)?, u16_at(zip, end + 10)?);
    if disk != 0 || cd_disk != 0 || here != count {
        return Err(ZipError::Format);
    }
    if count as usize > FILES_MAX + 1 {
        return Err(ZipError::TooBig);
    }
    let (cd_size, cd_at) = (u32_at(zip, end + 12)? as usize, u32_at(zip, end + 16)? as usize);
    if cd_at.checked_add(cd_size) != Some(end) {
        return Err(ZipError::Format);
    }
    let mut out = Vec::with_capacity(count as usize);
    let mut seen = HashSet::new();
    let (mut at, mut packed) = (cd_at, 0usize);
    for _ in 0..count {
        if zip.get(at..at + 4) != Some(&b"PK\x01\x02"[..]) {
            return Err(ZipError::Format);
        }
        let (flags, method) = (u16_at(zip, at + 8)?, u16_at(zip, at + 10)?);
        let (csize, size) = (u32_at(zip, at + 20)? as usize, u32_at(zip, at + 24)? as usize);
        let (name_len, extra_len, note_len) = (u16_at(zip, at + 28)? as usize, u16_at(zip, at + 30)? as usize, u16_at(zip, at + 32)? as usize);
        let local = u32_at(zip, at + 42)? as usize;
        // 暗号（0x1・0x40）は読まない
        if flags & 0x41 != 0 {
            return Err(ZipError::Format);
        }
        if method != 0 && method != 8 {
            return Err(ZipError::Method);
        }
        let raw = zip.get(at + 46..at + 46 + name_len).ok_or(ZipError::Format)?;
        let name = std::str::from_utf8(raw).map_err(|_| ZipError::Name)?;
        if !valid_name(name) {
            return Err(ZipError::Name);
        }
        if !seen.insert(name.to_owned()) {
            return Err(ZipError::Duplicate);
        }
        if size > FILE_MAX {
            return Err(ZipError::TooBig);
        }
        // 中身の置き場: 手前の見出し（名前が一覧と同じ事を確かめる）の後ろで、一覧より前
        if local.checked_add(30).is_none_or(|e| e > cd_at) || zip.get(local..local + 4) != Some(&b"PK\x03\x04"[..]) {
            return Err(ZipError::Format);
        }
        let (local_name, local_extra) = (u16_at(zip, local + 26)? as usize, u16_at(zip, local + 28)? as usize);
        if zip.get(local + 30..local + 30 + local_name) != Some(raw) {
            return Err(ZipError::Format);
        }
        let start = local + 30 + local_name + local_extra;
        let stop = start.checked_add(csize).filter(|&e| e <= cd_at).ok_or(ZipError::Format)?;
        let data = zip.get(start..stop).ok_or(ZipError::Format)?;
        packed += data.len();
        if packed > zip.len() {
            return Err(ZipError::Format);
        }
        out.push(Entry { name: name.to_owned(), method, size, data });
        at += 46 + name_len + extra_len + note_len;
    }
    if at != end {
        return Err(ZipError::Format);
    }
    if out.iter().filter(|e| e.name != META).count() > FILES_MAX {
        return Err(ZipError::TooBig);
    }
    Ok(out)
}

/// 束の全部を開く（名前と中身）。
pub fn read(zip: &[u8]) -> Result<Vec<(String, Vec<u8>)>, ZipError> {
    let mut total = 0;
    let mut out = Vec::new();
    for e in entries(zip)? {
        let data = e.read(FILE_MAX.min(TOTAL_MAX - total))?;
        total += data.len();
        out.push((e.name, data));
    }
    Ok(out)
}

/// 試験で束を作る（本体は読むだけ）。
#[cfg(test)]
pub(crate) mod make {
    /// 1 本。`said` があれば、頭に書く「開いた大きさ」をその数にする（嘘の束）。
    pub struct File<'a> {
        pub name: &'a [u8],
        pub data: &'a [u8],
        pub deflate: bool,
        pub said: Option<u32>,
    }

    pub fn file<'a>(name: &'a str, data: &'a [u8]) -> File<'a> {
        File { name: name.as_bytes(), data, deflate: false, said: None }
    }

    pub fn zip(files: &[File<'_>]) -> Vec<u8> {
        let (mut out, mut dir) = (Vec::new(), Vec::new());
        for f in files {
            let body = if f.deflate { miniz_oxide::deflate::compress_to_vec(f.data, 6) } else { f.data.to_vec() };
            let method: u16 = if f.deflate { 8 } else { 0 };
            let size = f.said.unwrap_or(f.data.len() as u32);
            let at = out.len() as u32;
            let mut fixed = Vec::new();
            fixed.extend(20u16.to_le_bytes()); // 要る版
            fixed.extend(0x800u16.to_le_bytes()); // 名前は UTF-8
            fixed.extend(method.to_le_bytes());
            fixed.extend([0; 4]); // 時刻
            fixed.extend(0u32.to_le_bytes()); // CRC（読み手は束の SHA-256 で確かめた後に読む）
            fixed.extend((body.len() as u32).to_le_bytes());
            fixed.extend(size.to_le_bytes());
            fixed.extend((f.name.len() as u16).to_le_bytes());
            fixed.extend(0u16.to_le_bytes()); // 付け足し
            out.extend(b"PK\x03\x04");
            out.extend(&fixed);
            out.extend(f.name);
            out.extend(&body);
            dir.extend(b"PK\x01\x02");
            dir.extend(20u16.to_le_bytes()); // 作った版
            dir.extend(&fixed);
            dir.extend([0; 10]); // 注記の長さ・分割の番号・属性
            dir.extend(at.to_le_bytes());
            dir.extend(f.name);
        }
        let at = out.len() as u32;
        out.extend(&dir);
        out.extend(b"PK\x05\x06");
        out.extend([0; 4]);
        out.extend((files.len() as u16).to_le_bytes());
        out.extend((files.len() as u16).to_le_bytes());
        out.extend((dir.len() as u32).to_le_bytes());
        out.extend(at.to_le_bytes());
        out.extend(0u16.to_le_bytes());
        out
    }
}
