//! 日本語の字の読み込み。字は exe に入れず、Windows に入っている物を読む。
//! 画面の試験でも同じ関数を使う（本番と同じ字で写真を撮る）。**ここは画面の見た目の担当は触らない**。
//! 日本語＝BIZ UDPゴシック（等幅は Consolas → BIZ UDゴシック）→ 無ければ游ゴシック／絵文字＝Segoe UI Emoji（色付き）→ 記号＝Segoe UI Symbol（egui 0.38 の既定の字には絵文字が無い）。
//!
//! 色付きの絵文字: egui 0.38（epaint）は `color_fonts` 機能を付けると COLR・sbix・CBDT の色付きの字を描ける
//! （`app/Cargo.toml` で付けている）。Segoe UI Emoji は COLR なので、字を**読み込むだけ**で色が出る。
//! 以前は記号の字（seguisym）を読んだ所で打ち切っていて、Segoe UI Emoji が読まれず白黒だった。
//!
//! 利用者が選ぶ字（設定の「本文の字」「等幅の字」）:
//! - 字の置き場は直書きせず、`%WINDIR%\Fonts`（全員向け）と `%LOCALAPPDATA%\Microsoft\Windows\Fonts`（利用者だけに入れた字）から探す。
//! - 字は「ファイル名#番号」の鍵（例 `BIZ-UDGothicR.ttc#1`）で持つ。置き場の道は持たない（別の台でも同じ設定が効く）。空は既定。
//! - 選んだ字は既定の並びの**先頭**へ足す＝選んだ字に無い字（日本語・絵文字・記号）は、今までの後ろの字へ回る。
//! - 一覧は字の名前の表（name）だけをファイルの途中から読んで作る（字の全体は読まない）。字の全体を読むのは選んだ時だけ。
//! - 読めない字（無い・壊れている・輪郭の無い字）は飛ばして既定に戻し、訳を返す（画面は設定に出す）。
//!
//! 書体（設定の「書体」）: 標準／教科書体（Klee One・exe に入れた）／楷書寄り（Kaisei Opti・exe に入れた）／UD デジタル 教科書体（Windows に入っていれば）／
//! 選んだ書体のファイル（この PC の置き場の `fonts` へ写した物）。選んだ書体は本文（Proportional）の**先頭**に置き、欠けた字は今までの並び（標準の日本語の字）が出す。
//! 書体を選んでいる間は「本文の字」の選びより書体が先に効く。等幅（コード・ターミナル）は変えない。
//! Klee One・Kaisei Opti は SIL Open Font License 1.1（`assets/fonts/OFL-*.txt`・公開版の NOTICE に載せる）。

use eframe::egui;
use std::ffi::OsString;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use pc_core::i18n::{t, tf};

/// 何を読めたか（無かった字は None＝その字は四角になる）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Loaded {
    pub japanese: Option<String>,
    pub symbols: Option<String>,
    pub emoji: Option<String>,
    /// 既定の本文の字の名前（設定画面の「既定（…）」に出す）。
    pub default_body: String,
    /// 既定の等幅の字の名前。
    pub default_mono: String,
    /// 選んだ本文の字を読めた時の名前。
    pub body_name: Option<String>,
    /// 選んだ等幅の字を読めた時の名前。
    pub mono_name: Option<String>,
    /// 選んだ本文の字を読めなかった訳（既定の字で動いている）。
    pub body_error: Option<String>,
    /// 選んだ等幅の字を読めなかった訳。
    pub mono_error: Option<String>,
    /// 選んだ書体を読めた時の名前（標準の時は None）。
    pub typeface_name: Option<String>,
    /// 選んだ書体を読めなかった訳（標準の字で動いている）。
    pub typeface_error: Option<String>,
}

// ---------------------------------------------------------------- 書体（設定の「書体」）

/// 同梱の教科書体（Klee One Regular・SIL OFL 1.1・Fontworks）。JIS 第1・第2水準の漢字・かなを全部持つ（試験で数える）。
static KLEE_ONE: &[u8] = include_bytes!("../assets/fonts/KleeOne-Regular.ttf");
/// 同梱の楷書寄り（Kaisei Opti Regular・SIL OFL 1.1・Font-Kai）。JIS 第1・第2水準の漢字・かなを全部持つ（記号の一部は標準の字が出す）。
static KAISEI_OPTI: &[u8] = include_bytes!("../assets/fonts/KaiseiOpti-Regular.ttf");
/// 同梱の教科書体の太い字（Klee One SemiBold・SIL OFL 1.1・Google Fonts `ofl/kleeone`・字の太さの設定が「太い」の時に Regular の代わりに使う）。
static KLEE_ONE_SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/KleeOne-SemiBold.ttf");
/// Windows 付属の「UD デジタル 教科書体」のファイル名と、比例の顔（NP）の番号。
const UD_FILE: &str = "UDDigiKyokashoN-R.ttc";
const UD_FACE: u32 = 1;
/// 選んだ書体のファイルの大きさの上限（バイト）。
const FACE_FILE_MAX: u64 = 150 * 1024 * 1024;

/// 本文の書体の選び。設定には `key()` の字を書く。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Typeface {
    /// 標準（今の本文の字）。
    Standard,
    /// 教科書体（Klee One・同梱）。
    Klee,
    /// 楷書寄り（Kaisei Opti・同梱）。
    Kaisei,
    /// UD デジタル 教科書体（Windows に入っていれば）。
    Ud,
    /// 選んだ書体のファイル（置き場の `fonts` の中のファイル名）。
    File(String),
}

impl Typeface {
    /// settings.json に書く鍵（`` 標準・`klee`・`kaisei`・`ud`・`file:<ファイル名>`）。
    pub fn key(&self) -> String {
        match self {
            Typeface::Standard => String::new(),
            Typeface::Klee => "klee".to_owned(),
            Typeface::Kaisei => "kaisei".to_owned(),
            Typeface::Ud => "ud".to_owned(),
            Typeface::File(name) => format!("file:{name}"),
        }
    }

    /// 鍵から（知らない鍵・道の区切りの入ったファイル名は標準）。
    pub fn from_key(key: &str) -> Self {
        match key {
            "klee" => Typeface::Klee,
            "kaisei" => Typeface::Kaisei,
            "ud" => Typeface::Ud,
            _ => match key.strip_prefix("file:") {
                Some(name) if parse_key(name).is_some() => Typeface::File(name.to_owned()),
                _ => Typeface::Standard,
            },
        }
    }
}

/// UD デジタル 教科書体が入っているか（無ければ設定に出さない）。
pub fn ud_available(dirs: &[PathBuf]) -> bool {
    find_file(dirs, UD_FILE).is_some()
}

/// 同梱の書体（Klee One）のファイルの中身（試験が収録を数える）。
pub fn klee_one_bytes() -> &'static [u8] {
    KLEE_ONE
}

/// 同梱の書体（Klee One SemiBold）のファイルの中身（試験が収録を数える）。
pub fn klee_one_semibold_bytes() -> &'static [u8] {
    KLEE_ONE_SEMIBOLD
}

/// 通常の字のファイル名に対する、太い字のファイル名（Windows 付属・字の太さが「太い」の時に使う。無ければ今のまま）。
fn bold_file_of(regular: &str) -> Option<&'static str> {
    match regular {
        "BIZ-UDGothicR.ttc" => Some("BIZ-UDGothicB.ttc"),
        "YuGothM.ttc" => Some("YuGothB.ttc"),
        "UDDigiKyokashoN-R.ttc" => Some("UDDigiKyokashoN-B.ttc"),
        _ => None,
    }
}

/// 同梱の書体（Kaisei Opti）のファイルの中身。
pub fn kaisei_opti_bytes() -> &'static [u8] {
    KAISEI_OPTI
}

/// 書体のファイルを置き場へ写す。読める輪郭の字（.ttf・.otf・.ttc・.otc）だけ。写した後のファイル名を返す。訳は日本語の文。
/// 同じ名前の物があれば上書き（同じ書体を選び直しても増えない）。
pub fn import_face_file(src: &Path, dir: &Path) -> Result<String, String> {
    let name = src.file_name().and_then(|n| n.to_str()).ok_or_else(|| t("face.err_name").to_owned())?;
    if parse_key(name).is_none() {
        return Err(t("face.err_ext").to_owned());
    }
    let meta = std::fs::metadata(src).map_err(|e| e.to_string())?;
    if meta.len() > FACE_FILE_MAX {
        return Err(t("face.err_big").to_owned());
    }
    let faces = faces_of(src).map_err(|e| e.to_string())?;
    if !faces.iter().any(|f| f.usable) {
        return Err(t("face.err_outline").to_owned());
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let to = dir.join(name);
    if src != to {
        std::fs::copy(src, &to).map_err(|e| e.to_string())?;
    }
    Ok(name.to_owned())
}

/// 選んだ書体の字を読む（名前と一緒）。読めない時は訳。
fn load_typeface(face: &Typeface, dirs: &[PathBuf], face_dir: Option<&Path>, bold: bool) -> Result<(egui::FontData, String), String> {
    let embedded = |bytes: &'static [u8], name: &str| Ok((egui::FontData::from_static(bytes), name.to_owned()));
    match face {
        Typeface::Standard => Err(String::new()),
        Typeface::Klee if bold => embedded(KLEE_ONE_SEMIBOLD, "Klee One SemiBold"),
        Typeface::Klee => embedded(KLEE_ONE, "Klee One"),
        Typeface::Kaisei => embedded(KAISEI_OPTI, "Kaisei Opti"),
        Typeface::Ud => {
            let p = if bold { bold_file_of(UD_FILE).and_then(|b| find_file(dirs, b)) } else { None }.or_else(|| find_file(dirs, UD_FILE)).ok_or_else(|| t("face.err_no_ud").to_owned())?;
            let bytes = std::fs::read(&p).map_err(|e| e.to_string())?;
            let mut fd = egui::FontData::from_owned(bytes);
            fd.index = UD_FACE;
            Ok((fd, t("face.ud").to_owned()))
        }
        Typeface::File(name) => {
            let dir = face_dir.ok_or_else(|| t("face.err_no_dir").to_owned())?;
            let path = dir.join(name);
            if !path.is_file() {
                return Err(tf("face.err_missing", &[("name", &(name).to_string())]));
            }
            let faces = faces_of(&path).map_err(|e| e.to_string())?;
            let Some(face) = faces.iter().find(|f| f.usable) else { return Err(tf("face.err_unusable", &[("name", &(name).to_string())])) };
            if std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0) > FACE_FILE_MAX {
                return Err(t("face.err_big").to_owned());
            }
            let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
            let shown = face.display().map(str::to_owned).unwrap_or_else(|| name.clone());
            let mut fd = egui::FontData::from_owned(bytes);
            fd.index = face.index;
            Ok((fd, shown))
        }
    }
}

// ---------------------------------------------------------------- 字の置き場・鍵

/// 字の置き場（あるものだけ）。`%WINDIR%\Fonts` → `%LOCALAPPDATA%\Microsoft\Windows\Fonts` の順。
pub fn font_dirs() -> Vec<PathBuf> {
    font_dirs_from(std::env::var_os("WINDIR").or_else(|| std::env::var_os("SystemRoot")), std::env::var_os("LOCALAPPDATA"))
}

/// `font_dirs` の元の環境変数を渡せる版（試験用）。空の値は飛ばす。
pub fn font_dirs_from(windir: Option<OsString>, local_app_data: Option<OsString>) -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(w) = windir.filter(|w| !w.is_empty()) {
        v.push(PathBuf::from(w).join("Fonts"));
    }
    if let Some(l) = local_app_data.filter(|l| !l.is_empty()) {
        v.push(PathBuf::from(l).join("Microsoft").join("Windows").join("Fonts"));
    }
    v
}

/// 字のファイルの名前から、置き場の中の道を探す（無ければ None）。
fn find_file(dirs: &[PathBuf], name: &str) -> Option<PathBuf> {
    dirs.iter().map(|d| d.join(name)).find(|p| p.is_file())
}

/// 鍵 `ファイル名#番号` を作る。
pub fn make_key(file: &str, index: u32) -> String {
    format!("{file}#{index}")
}

/// 鍵を「ファイル名・番号」に分ける。道の区切り・親フォルダ・字でない拡張子は断る（settings.json は手で書き換えられる）。
pub fn parse_key(key: &str) -> Option<(&str, u32)> {
    let (file, index) = match key.rsplit_once('#') {
        Some((f, i)) => (f, i.parse::<u32>().ok()?),
        None => (key, 0),
    };
    if file.is_empty() || file.contains(['/', '\\', ':', '\0']) || file == ".." || file == "." {
        return None;
    }
    let ext = Path::new(file).extension()?.to_str()?.to_ascii_lowercase();
    matches!(ext.as_str(), "ttf" | "otf" | "ttc" | "otc").then_some((file, index))
}

// ---------------------------------------------------------------- 字の名前の読み取り（ファイルの途中だけ読む）

/// 字の1つの顔（1つのファイルに複数入る＝ttc）。
#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    pub index: u32,
    /// 画面に使える（輪郭の字で、文字の表がある）。
    pub usable: bool,
    pub name_ja: Option<String>,
    pub name_en: Option<String>,
}

fn be16(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn read_at(f: &mut std::fs::File, offset: u64, len: usize) -> std::io::Result<Vec<u8>> {
    f.seek(SeekFrom::Start(offset))?;
    let mut buf = vec![0u8; len];
    f.read_exact(&mut buf)?;
    Ok(buf)
}

/// name の表の1つの文字列（platform 0・3 は UTF-16BE・platform 1 は半角だけ読む）。
fn decode_name(platform: u16, raw: &[u8]) -> Option<String> {
    match platform {
        0 | 3 => {
            let units: Vec<u16> = raw.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
            let s = String::from_utf16(&units).ok()?;
            let s = s.trim().to_owned();
            (!s.is_empty()).then_some(s)
        }
        1 if raw.is_ascii() => {
            let s = String::from_utf8_lossy(raw).trim().to_owned();
            (!s.is_empty()).then_some(s)
        }
        _ => None,
    }
}

/// name の表から、名前番号 `id` の（日本語・英語）の文字列を拾う。どちらも無ければ、あった物を英語の側へ。
fn pick_name(table: &[u8], id: u16) -> (Option<String>, Option<String>) {
    let count = be16(table, 2).unwrap_or(0) as usize;
    let base = be16(table, 4).unwrap_or(0) as usize;
    let (mut ja, mut en, mut any) = (None, None, None);
    for i in 0..count {
        let r = 6 + i * 12;
        let (Some(platform), Some(lang), Some(nid), Some(len), Some(off)) = (be16(table, r), be16(table, r + 4), be16(table, r + 6), be16(table, r + 8), be16(table, r + 10)) else { break };
        if nid != id {
            continue;
        }
        let Some(raw) = table.get(base + off as usize..base + off as usize + len as usize) else { continue };
        let Some(s) = decode_name(platform, raw) else { continue };
        // 言語: Windows（3）は下位 8 ビットが 0x11＝日本語・0x09＝英語、Mac（1）は 11＝日本語・0＝英語
        let (is_ja, is_en) = match platform {
            3 => (lang & 0xff == 0x11, lang & 0xff == 0x09),
            1 => (lang == 11, lang == 0),
            _ => (false, false),
        };
        if is_ja && ja.is_none() {
            ja = Some(s);
        } else if is_en && en.is_none() {
            en = Some(s);
        } else if any.is_none() {
            any = Some(s);
        }
    }
    (ja, en.or(any))
}

/// 字のファイルの顔を全部読む（名前の表と、使える字かだけ。字の全体は読まない）。字でないファイルは Err。
pub fn faces_of(path: &Path) -> std::io::Result<Vec<Face>> {
    let bad = |why: &str| std::io::Error::new(std::io::ErrorKind::InvalidData, why.to_owned());
    let mut f = std::fs::File::open(path)?;
    let head = read_at(&mut f, 0, 12)?;
    let offsets: Vec<u64> = if &head[..4] == b"ttcf" {
        let n = be32(&head, 8).unwrap_or(0) as usize;
        if n == 0 || n > 64 {
            return Err(bad(t("font.err_count")));
        }
        let list = read_at(&mut f, 12, 4 * n)?;
        (0..n).filter_map(|i| be32(&list, 4 * i).map(u64::from)).collect()
    } else if matches!(&head[..4], [0, 1, 0, 0] | b"OTTO" | b"true") {
        vec![0]
    } else {
        return Err(bad(t("font.err_notfont")));
    };
    let mut faces = Vec::new();
    for (index, off) in offsets.into_iter().enumerate() {
        let hdr = read_at(&mut f, off, 12)?;
        let n_tables = be16(&hdr, 4).unwrap_or(0) as usize;
        if n_tables == 0 || n_tables > 128 {
            return Err(bad(t("font.err_tables")));
        }
        let dir = read_at(&mut f, off + 12, 16 * n_tables)?;
        let table = |tag: &[u8; 4]| -> Option<(u64, usize)> {
            (0..n_tables).find(|i| &dir[16 * i..16 * i + 4] == tag).and_then(|i| Some((u64::from(be32(&dir, 16 * i + 8)?), be32(&dir, 16 * i + 12)? as usize)))
        };
        let has = |tag: &[u8; 4]| table(tag).is_some();
        let usable = has(b"cmap") && (has(b"glyf") || has(b"CFF ") || has(b"CFF2"));
        let (mut name_ja, mut name_en) = (None, None);
        if let Some((o, len)) = table(b"name").filter(|(_, len)| (6..=2_000_000).contains(len)) {
            let t = read_at(&mut f, o, len)?;
            // 4=フルネーム・無ければ 1=ファミリー名
            let (ja4, en4) = pick_name(&t, 4);
            let (ja1, en1) = pick_name(&t, 1);
            name_ja = ja4.or(ja1);
            name_en = en4.or(en1);
        }
        faces.push(Face { index: index as u32, usable, name_ja, name_en });
    }
    Ok(faces)
}

impl Face {
    /// 一覧に出す名前（日本語の名前があればそれ・無ければ英語）。
    pub fn display(&self) -> Option<&str> {
        self.name_ja.as_deref().or(self.name_en.as_deref())
    }
}

// ---------------------------------------------------------------- 入っている字の一覧

/// 一覧の1行。
#[derive(Clone, Debug, PartialEq)]
pub struct FontEntry {
    /// 設定に保存する鍵（`ファイル名#番号`）。
    pub key: String,
    /// 一覧に出す名前。
    pub name: String,
    /// 検索用（小文字・日本語名・英語名・ファイル名をつなげた物）。
    pub search: String,
}

impl FontEntry {
    /// 検索の字（小文字にして空白を外した物）が名前に当たるか。空は全部に当たる。
    pub fn matches(&self, query: &str) -> bool {
        let q = query.trim().to_lowercase();
        q.is_empty() || self.search.contains(&q)
    }
}

/// 置き場の字を名前順に並べる（読めない物・輪郭の無い物は飛ばす）。重い（ファイルを数百開く）ので、画面は裏の仕事で呼ぶ。
pub fn list_in(dirs: &[PathBuf]) -> Vec<FontEntry> {
    let mut out: Vec<FontEntry> = Vec::new();
    for dir in dirs {
        let Ok(rd) = std::fs::read_dir(dir) else { continue };
        for e in rd.flatten() {
            let path = e.path();
            let Some(file) = path.file_name().and_then(|f| f.to_str()).map(str::to_owned) else { continue };
            if parse_key(&file).is_none() {
                continue;
            }
            let Ok(faces) = faces_of(&path) else { continue };
            for face in faces.into_iter().filter(|f| f.usable) {
                let key = make_key(&file, face.index);
                if out.iter().any(|x| x.key == key) {
                    continue; // 同じ名前のファイルが2つの置き場にある時は先の方
                }
                let name = face.display().map(str::to_owned).unwrap_or_else(|| file.clone());
                let search = format!("{} {} {}", face.name_ja.as_deref().unwrap_or(""), face.name_en.as_deref().unwrap_or(""), file).to_lowercase();
                out.push(FontEntry { key, name, search });
            }
        }
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.key.cmp(&b.key)));
    out
}

/// 入っている字の一覧（`font_dirs` の置き場）。
pub fn list_installed() -> Vec<FontEntry> {
    list_in(&font_dirs())
}

/// 字の1つを丸ごと読む。名前と一緒に返す。読めない時は訳（日本語）。
pub fn load_face(key: &str, dirs: &[PathBuf]) -> Result<(egui::FontData, String), String> {
    let Some((file, index)) = parse_key(key) else { return Err(tf("font.err_key", &[("key", &(key).to_string())])) };
    let Some(path) = find_file(dirs, file) else { return Err(tf("font.err_nofile", &[("file", &(file).to_string())])) };
    let faces = faces_of(&path).map_err(|e| tf("font.err_read", &[("file", &(file).to_string()), ("e", &(e).to_string())]))?;
    let Some(face) = faces.iter().find(|f| f.index == index) else { return Err(tf("font.err_noface", &[("file", &(file).to_string()), ("index", &(index).to_string())])) };
    if !face.usable {
        return Err(tf("font.err_unusable_file", &[("file", &(file).to_string())]));
    }
    const MAX_BYTES: u64 = 150 * 1024 * 1024;
    if std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0) > MAX_BYTES {
        return Err(tf("font.err_toobig", &[("file", &(file).to_string())]));
    }
    let bytes = std::fs::read(&path).map_err(|e| tf("font.err_read", &[("file", &(file).to_string()), ("e", &(e).to_string())]))?;
    let name = face.display().map(str::to_owned).unwrap_or_else(|| file.to_owned());
    let mut fd = egui::FontData::from_owned(bytes);
    fd.index = index;
    Ok((fd, name))
}

// ---------------------------------------------------------------- 画面へ入れる

/// 字を足す。`names` の最初に読めた物を `key` の名前で、全部の字の族の**一番後ろ**へ足す。
fn push_first(fonts: &mut egui::FontDefinitions, dirs: &[PathBuf], key: &str, names: &[&str]) -> Option<String> {
    for n in names {
        let Some(p) = find_file(dirs, n) else { continue };
        if let Ok(bytes) = std::fs::read(&p) {
            fonts.font_data.insert(key.to_owned(), Arc::new(egui::FontData::from_owned(bytes)));
            for fam in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                fonts.families.entry(fam).or_default().push(key.to_owned());
            }
            return Some(p.to_string_lossy().replace('\\', "/"));
        }
    }
    None
}

/// 既定の字（本文・等幅）の名前。設定画面の「既定（…）」に出す。字のファイルが有るかだけ見る（読まない）。
pub fn default_names() -> (String, String) {
    default_names_in(&font_dirs())
}

fn default_names_in(dirs: &[PathBuf]) -> (String, String) {
    if find_file(dirs, "BIZ-UDGothicR.ttc").is_some() {
        let mono = if find_file(dirs, "consola.ttf").is_some() { t("font.def_mono_consolas") } else { t("font.def_mono_biz") };
        (t("font.def_biz").to_owned(), mono.to_owned())
    } else if find_file(dirs, "YuGothM.ttc").is_some() {
        (t("font.def_yu").to_owned(), t("font.def_mono_yu").to_owned())
    } else {
        (t("font.def_egui").to_owned(), t("font.def_mono_egui").to_owned())
    }
}

/// 既定の字の並びで、日本語の字と絵文字・記号の字を `ctx` に入れる。
pub fn install(ctx: &egui::Context) -> Loaded {
    install_with(ctx, "", "")
}

/// 日本語の字と絵文字・記号の字を `ctx` に入れる。`body_key`・`mono_key` は利用者が選んだ字の鍵（空は既定）。
/// 並び（UI の決まり の PC の字）: 本文（Proportional）は BIZ UDPゴシック（`BIZ-UDGothicR.ttc` の 1 番）を先頭＝英数字も日本語と同じ字に揃う。
/// 等幅（Monospace）は Consolas → BIZ UDゴシック（同じ ttc の 0 番）。BIZ UD が無い台は、今までどおり游ゴシックを既定の字の次に置く。
/// 利用者が選んだ字は、その前（先頭）へ足す。読めなかった字は飛ばして、訳を `Loaded` の `*_error` に入れる。
pub fn install_with(ctx: &egui::Context, body_key: &str, mono_key: &str) -> Loaded {
    install_in(ctx, &font_dirs(), body_key, mono_key)
}

/// `install_with` の、字の置き場を渡せる版（試験用）。
pub fn install_in(ctx: &egui::Context, dirs: &[PathBuf], body_key: &str, mono_key: &str) -> Loaded {
    install_full(ctx, dirs, body_key, mono_key, &Typeface::Standard, None, false)
}

/// 書体も渡せる版（本番）。`face_dir` は選んだ書体のファイルを写した置き場（`Typeface::File` の時だけ使う）。
/// `bold`＝字の太さが「太い」: 書体に太い字があれば使う（Klee One は SemiBold・標準の本文と UD デジタル 教科書体は Windows の太字がある時だけ・楷書寄りと選んだファイルは今のまま）。
pub fn install_full(ctx: &egui::Context, dirs: &[PathBuf], body_key: &str, mono_key: &str, typeface: &Typeface, face_dir: Option<&Path>, bold: bool) -> Loaded {
    let mut loaded = Loaded::default();
    (loaded.default_body, loaded.default_mono) = default_names_in(dirs);
    let mut fonts = egui::FontDefinitions::default();
    let font = |bytes: Vec<u8>, index: u32| {
        let mut fd = egui::FontData::from_owned(bytes);
        fd.index = index;
        Arc::new(fd)
    };
    let biz = find_file(dirs, "BIZ-UDGothicR.ttc");
    // 太い時の本文は Windows の太字（BIZ UDP ゴシック Bold）があれば、それを比例の字に使う（等幅は今のまま＝コードの幅を変えない）
    let biz_bold = if bold { bold_file_of("BIZ-UDGothicR.ttc").and_then(|b| find_file(dirs, b)).and_then(|p| std::fs::read(p).ok()) } else { None };
    if let Some(bytes) = biz.as_ref().and_then(|p| std::fs::read(p).ok()) {
        fonts.font_data.insert("jp_p".to_owned(), font(biz_bold.unwrap_or_else(|| bytes.clone()), 1));
        fonts.font_data.insert("jp_m".to_owned(), font(bytes, 0));
        fonts.families.entry(egui::FontFamily::Proportional).or_default().insert(0, "jp_p".to_owned());
        let mono = fonts.families.entry(egui::FontFamily::Monospace).or_default();
        mono.insert(0, "jp_m".to_owned());
        if let Some(c) = find_file(dirs, "consola.ttf").and_then(|p| std::fs::read(p).ok()) {
            fonts.font_data.insert("consolas".to_owned(), font(c, 0));
            fonts.families.entry(egui::FontFamily::Monospace).or_default().insert(0, "consolas".to_owned());
        }
        loaded.japanese = biz.map(|p| p.to_string_lossy().replace('\\', "/"));
    } else if let Some((p, bytes)) = (if bold { bold_file_of("YuGothM.ttc").and_then(|b| find_file(dirs, b)) } else { None }).or_else(|| find_file(dirs, "YuGothM.ttc")).and_then(|p| std::fs::read(&p).ok().map(|b| (p, b))) {
        fonts.font_data.insert("jp".to_owned(), font(bytes, 0));
        for fam in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            // 既定の字（英数字）の次に置く＝日本語は jp から、足りない字は後ろの字へ回る
            let list = fonts.families.entry(fam).or_default();
            let at = 1.min(list.len());
            list.insert(at, "jp".to_owned());
        }
        loaded.japanese = Some(p.to_string_lossy().replace('\\', "/"));
    }
    // 絵文字（色付き）を記号より先に置く＝絵文字は色で、そうでない記号だけ白黒の字へ回る
    loaded.emoji = push_first(&mut fonts, dirs, "emoji", &["seguiemj.ttf"]);
    loaded.symbols = push_first(&mut fonts, dirs, "symbols", &["seguisym.ttf"]);
    // 利用者が選んだ字は先頭へ（選んだ字に無い字は、今までの並びの後ろへ回る）
    for (key, fam, slot, name, err) in [
        (body_key, egui::FontFamily::Proportional, "user_body", &mut loaded.body_name, &mut loaded.body_error),
        (mono_key, egui::FontFamily::Monospace, "user_mono", &mut loaded.mono_name, &mut loaded.mono_error),
    ] {
        if key.is_empty() {
            continue;
        }
        match load_face(key, dirs) {
            Ok((fd, n)) => {
                fonts.font_data.insert(slot.to_owned(), Arc::new(fd));
                fonts.families.entry(fam).or_default().insert(0, slot.to_owned());
                *name = Some(n);
            }
            Err(why) => *err = Some(why),
        }
    }
    // 書体は本文の先頭の先頭（本文の字の選びより前）。無い字は後ろの標準の字が出す
    if *typeface != Typeface::Standard {
        match load_typeface(typeface, dirs, face_dir, bold) {
            Ok((fd, name)) => {
                fonts.font_data.insert("user_face".to_owned(), Arc::new(fd));
                fonts.families.entry(egui::FontFamily::Proportional).or_default().insert(0, "user_face".to_owned());
                loaded.typeface_name = Some(name);
            }
            Err(why) => loaded.typeface_error = Some(why),
        }
    }
    ctx.set_fonts(fonts);
    loaded
}

#[cfg(test)]
mod tests {
    use super::*;

    // ------------------------------------------------ 試験用に字のファイルの形を組み立てる

    fn name_table(records: &[(u16, u16, u16, u16, &str)]) -> Vec<u8> {
        let mut strings = Vec::new();
        let mut recs = Vec::new();
        for (platform, enc, lang, id, text) in records {
            let raw: Vec<u8> = if *platform == 1 { text.as_bytes().to_vec() } else { text.encode_utf16().flat_map(|u| u.to_be_bytes()).collect() };
            for v in [*platform, *enc, *lang, *id, raw.len() as u16, strings.len() as u16] {
                recs.extend(v.to_be_bytes());
            }
            strings.extend(raw);
        }
        let mut t = Vec::new();
        for v in [0u16, records.len() as u16, 6 + 12 * records.len() as u16] {
            t.extend(v.to_be_bytes());
        }
        t.extend(recs);
        t.extend(strings);
        t
    }

    /// 1つの顔（表の並び）を、ファイルの `base` の位置に置く形で組む。
    fn sfnt_at(base: usize, tables: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
        let mut out = vec![0, 1, 0, 0];
        out.extend((tables.len() as u16).to_be_bytes());
        out.extend([0u8; 6]);
        let mut at = base + 12 + 16 * tables.len();
        let mut data: Vec<u8> = Vec::new();
        for (tag, body) in tables {
            out.extend(*tag);
            out.extend([0u8; 4]);
            out.extend((at as u32).to_be_bytes());
            out.extend((body.len() as u32).to_be_bytes());
            at += body.len();
            data.extend(body);
        }
        out.extend(data);
        out
    }

    fn good_tables(name: Vec<u8>) -> Vec<(&'static [u8; 4], Vec<u8>)> {
        vec![(b"cmap", vec![0; 4]), (b"glyf", vec![0; 4]), (b"name", name)]
    }

    fn collection(faces: &[Vec<(&'static [u8; 4], Vec<u8>)>]) -> Vec<u8> {
        let mut base = 12 + 4 * faces.len();
        let mut head = b"ttcf".to_vec();
        head.extend([0, 1, 0, 0]);
        head.extend((faces.len() as u32).to_be_bytes());
        let mut body = Vec::new();
        for t in faces {
            head.extend((base as u32).to_be_bytes());
            let one = sfnt_at(base, t);
            base += one.len();
            body.extend(one);
        }
        head.extend(body);
        head
    }

    fn tmp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("tact-fonts-{}-{}", std::process::id(), name));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn real_font_exists(name: &str) -> bool {
        find_file(&font_dirs(), name).is_some()
    }

    // ------------------------------------------------ 置き場・鍵

    #[test]
    fn font_dirs_come_from_the_environment_not_a_fixed_path() {
        let v = font_dirs_from(Some("X:/Win".into()), Some("Y:/Loc".into()));
        assert_eq!(v, [PathBuf::from("X:/Win").join("Fonts"), PathBuf::from("Y:/Loc").join("Microsoft").join("Windows").join("Fonts")]);
        assert_eq!(font_dirs_from(None, Some("Y:/Loc".into())).len(), 1);
        assert!(font_dirs_from(Some("".into()), None).is_empty(), "空の環境変数は置き場にしない");
    }

    #[test]
    fn keys_round_trip_and_refuse_paths_and_non_fonts() {
        assert_eq!(parse_key("BIZ-UDGothicR.ttc#1"), Some(("BIZ-UDGothicR.ttc", 1)));
        assert_eq!(parse_key("consola.ttf"), Some(("consola.ttf", 0)), "番号が無ければ 0 番");
        assert_eq!(parse_key(&make_key("A B.OTF", 3)), Some(("A B.OTF", 3)));
        for bad in ["", "#1", "..\\x.ttf#0", "../x.ttf#0", "C:/x.ttf#0", "x.exe#0", "x.ttf#abc", "x#0", "sub\\x.ttf"] {
            assert_eq!(parse_key(bad), None, "{bad:?} を通した");
        }
    }

    // ------------------------------------------------ 名前の読み取り・一覧

    #[test]
    fn names_are_read_from_a_collection_without_loading_the_whole_font() {
        let ja = |t: &'static str| (3u16, 1u16, 0x0411u16, 4u16, t);
        let en = |t: &'static str| (3u16, 1u16, 0x0409u16, 4u16, t);
        let d = tmp_dir("names");
        let f = collection(&[
            good_tables(name_table(&[en("Alpha Gothic"), ja("アルファゴシック")])),
            good_tables(name_table(&[en("Beta Only English")])),
            vec![(b"name", name_table(&[en("No Outline")])), (b"cmap", vec![0; 4])], // 輪郭が無い
        ]);
        std::fs::write(d.join("x.ttc"), &f).unwrap();
        let faces = faces_of(&d.join("x.ttc")).unwrap();
        assert_eq!(faces.len(), 3);
        assert_eq!(faces[0].display(), Some("アルファゴシック"), "日本語の名前があればそれを出す");
        assert_eq!(faces[0].name_en.as_deref(), Some("Alpha Gothic"));
        assert_eq!(faces[1].display(), Some("Beta Only English"));
        assert!(faces[0].usable && faces[1].usable && !faces[2].usable);
        // 1つの顔だけのファイル・Mac 式の英語名（半角だけ）
        std::fs::write(d.join("y.ttf"), sfnt_at(0, &good_tables(name_table(&[(1, 0, 0, 1, "Mac Family")])))).unwrap();
        let one = faces_of(&d.join("y.ttf")).unwrap();
        assert_eq!((one.len(), one[0].display()), (1, Some("Mac Family")));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn broken_or_non_font_files_are_errors_not_panics() {
        let d = tmp_dir("broken");
        std::fs::write(d.join("text.ttf"), b"this is not a font at all").unwrap();
        std::fs::write(d.join("empty.ttf"), b"").unwrap();
        let mut cut = sfnt_at(0, &good_tables(name_table(&[(3, 1, 0x0409, 4, "Cut Short")])));
        cut.truncate(40); // 表の途中で切れている
        std::fs::write(d.join("cut.ttf"), &cut).unwrap();
        let mut hostile = b"ttcf".to_vec();
        hostile.extend([0, 1, 0, 0, 0xff, 0xff, 0xff, 0xff]); // 顔の数が大きすぎる
        std::fs::write(d.join("hostile.ttc"), &hostile).unwrap();
        for f in ["text.ttf", "empty.ttf", "cut.ttf", "hostile.ttc", "missing.ttf"] {
            assert!(faces_of(&d.join(f)).is_err(), "{f} が読めてしまった");
        }
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn list_is_sorted_by_name_skips_junk_and_unusable_faces_and_searches_every_name() {
        let d = tmp_dir("list");
        let n = |lang: u16, t: &'static str| (3u16, 1u16, lang, 4u16, t);
        std::fs::write(d.join("b.ttf"), sfnt_at(0, &good_tables(name_table(&[n(0x0409, "banana Sans")])))).unwrap();
        std::fs::write(d.join("a.ttc"), collection(&[good_tables(name_table(&[n(0x0409, "Apple Mono"), n(0x0411, "りんご等幅")]))])).unwrap();
        std::fs::write(d.join("c.otf"), sfnt_at(0, &[(b"cmap", vec![0; 4]), (b"name", name_table(&[n(0x0409, "Cherry Bitmap")]))])).unwrap(); // 輪郭が無い
        std::fs::write(d.join("junk.ttf"), b"nope").unwrap();
        std::fs::write(d.join("readme.txt"), b"hello").unwrap();
        let v = list_in(&[d.clone(), d.join("no-such-dir")]);
        let names: Vec<&str> = v.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["banana Sans", "りんご等幅"], "名前順（英字が先・日本語が後）・壊れた字と輪郭の無い字は載らない");
        assert_eq!(v[0].key, "b.ttf#0");
        assert_eq!(v[1].key, "a.ttc#0");
        // 名前の大文字小文字・日本語名・英語名・ファイル名のどれでも当たる
        assert!(v[1].matches("apple") && v[1].matches("りんご") && v[1].matches("  A.TTC ") && !v[1].matches("banana"));
        assert!(v[0].matches("") && v[0].matches("   "));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn same_file_name_in_two_dirs_is_listed_once() {
        let (d1, d2) = (tmp_dir("dup1"), tmp_dir("dup2"));
        let f = sfnt_at(0, &good_tables(name_table(&[(3, 1, 0x0409, 4, "Twin")])));
        std::fs::write(d1.join("t.ttf"), &f).unwrap();
        std::fs::write(d2.join("t.ttf"), &f).unwrap();
        assert_eq!(list_in(&[d1.clone(), d2.clone()]).len(), 1);
        let _ = (std::fs::remove_dir_all(&d1), std::fs::remove_dir_all(&d2));
    }

    #[test]
    fn this_machines_installed_fonts_are_listed_with_readable_names() {
        if !real_font_exists("BIZ-UDGothicR.ttc") {
            eprintln!("SKIP: BIZ UD ゴシックが無い台");
            return;
        }
        let v = list_installed();
        assert!(v.len() >= 10, "字が {} 個しか見つからない", v.len());
        assert!(v.windows(2).all(|w| w[0].name.to_lowercase() <= w[1].name.to_lowercase()), "名前順になっていない");
        let biz = v.iter().find(|e| e.key == "BIZ-UDGothicR.ttc#1").expect("BIZ UDPゴシックが一覧に無い");
        assert!(biz.name.contains("BIZ UD"), "{}", biz.name);
        assert!(v.iter().all(|e| !e.name.is_empty() && parse_key(&e.key).is_some()));
    }

    // ------------------------------------------------ 画面へ入れる

    /// 次のフレームで効いた後の、本文・等幅の字の並び。
    fn families(ctx: &egui::Context) -> (Vec<String>, Vec<String>) {
        let mut out = (Vec::new(), Vec::new());
        let mut o = ctx.run_ui(Default::default(), |ui| {
            out.0 = ui.ctx().fonts(|f| f.definitions().families[&egui::FontFamily::Proportional].clone());
            out.1 = ui.ctx().fonts(|f| f.definitions().families[&egui::FontFamily::Monospace].clone());
        });
        o.textures_delta.clear();
        out
    }

    /// 本文は BIZ UDPゴシックが先頭・等幅は Consolas → BIZ UDゴシック（その字の無い台では飛ばす）。
    #[test]
    fn family_order_follows_own_ui() {
        if !real_font_exists("BIZ-UDGothicR.ttc") {
            eprintln!("SKIP: BIZ UD ゴシックが無い台");
            return;
        }
        let ctx = egui::Context::default();
        let loaded = install(&ctx);
        assert!(loaded.japanese.as_deref().is_some_and(|p| p.contains("BIZ-UDGothicR")));
        assert_eq!((loaded.body_name.as_deref(), loaded.body_error.as_deref()), (None, None), "既定では選んだ字は無い");
        assert_eq!(loaded.default_body, "BIZ UDPゴシック");
        let (prop, mono) = families(&ctx);
        assert_eq!(prop.first().map(String::as_str), Some("jp_p"), "{prop:?}");
        if real_font_exists("consola.ttf") {
            assert_eq!(&mono[..2], ["consolas", "jp_m"], "{mono:?}");
        } else {
            assert_eq!(mono.first().map(String::as_str), Some("jp_m"), "{mono:?}");
        }
    }

    #[test]
    fn chosen_fonts_go_first_and_the_default_stack_stays_behind_them() {
        if !real_font_exists("BIZ-UDGothicR.ttc") || !real_font_exists("segoeui.ttf") || !real_font_exists("consola.ttf") {
            eprintln!("SKIP: 試験に使う字が無い台");
            return;
        }
        let ctx = egui::Context::default();
        let l = install_with(&ctx, "segoeui.ttf#0", "BIZ-UDGothicR.ttc#0");
        assert_eq!((l.body_name.as_deref(), l.body_error.as_deref()), (Some("Segoe UI"), None));
        assert!(l.mono_name.as_deref().is_some_and(|n| n.contains("BIZ UD")), "{:?}", l.mono_name);
        let (prop, mono) = families(&ctx);
        // 選んだ字が先頭・その後ろに今までの並び（日本語・絵文字・記号が回れる）
        assert_eq!(&prop[..2], ["user_body", "jp_p"], "{prop:?}");
        assert!(prop.contains(&"emoji".to_owned()) && prop.contains(&"symbols".to_owned()), "{prop:?}");
        assert_eq!(&mono[..3], ["user_mono", "consolas", "jp_m"], "{mono:?}");
        // 選ばなければ、また既定の並びへ戻る
        let l = install_with(&ctx, "", "");
        assert!(l.body_name.is_none() && l.mono_name.is_none());
        let (prop, mono) = families(&ctx);
        assert_eq!((prop[0].as_str(), mono[0].as_str()), ("jp_p", "consolas"));
    }

    #[test]
    fn unreadable_choice_is_skipped_with_a_reason_and_the_default_stays() {
        if !real_font_exists("BIZ-UDGothicR.ttc") {
            eprintln!("SKIP: BIZ UD ゴシックが無い台");
            return;
        }
        let ctx = egui::Context::default();
        let l = install_with(&ctx, "no-such-font.ttf#0", "../evil.ttf#0");
        assert!(l.body_name.is_none() && l.mono_name.is_none());
        assert!(l.body_error.as_deref().is_some_and(|e| e.contains("no-such-font.ttf") && e.contains("見つかりません")), "{:?}", l.body_error);
        assert!(l.mono_error.is_some(), "道を含む鍵は断る");
        let (prop, mono) = families(&ctx);
        assert_eq!(prop[0], "jp_p", "既定の並びのまま動く");
        assert!(!prop.contains(&"user_body".to_owned()) && !mono.contains(&"user_mono".to_owned()));
    }

    #[test]
    fn load_face_explains_why_a_font_cannot_be_used() {
        let d = tmp_dir("load");
        std::fs::write(d.join("junk.ttf"), b"not a font").unwrap();
        std::fs::write(d.join("flat.otf"), sfnt_at(0, &[(b"cmap", vec![0; 4]), (b"name", name_table(&[(3, 1, 0x0409, 4, "Flat")]))])).unwrap();
        std::fs::write(d.join("ok.ttf"), sfnt_at(0, &good_tables(name_table(&[(3, 1, 0x0409, 4, "Okay")])))).unwrap();
        let dirs = [d.clone()];
        assert!(load_face("junk.ttf#0", &dirs).unwrap_err().contains("読めません"));
        assert!(load_face("flat.otf#0", &dirs).unwrap_err().contains("輪郭"));
        assert!(load_face("ok.ttf#5", &dirs).unwrap_err().contains("5 番"));
        assert!(load_face("gone.ttf#0", &dirs).unwrap_err().contains("見つかりません"));
        assert!(load_face("ok.ttf#x", &dirs).unwrap_err().contains("指定"));
        let (_, name) = load_face("ok.ttf#0", &dirs).unwrap();
        assert_eq!(name, "Okay");
        std::fs::remove_dir_all(&d).unwrap();
    }

    // ------------------------------------------------ 書体

    /// 字の表（cmap）に `c` の字があるか。形式 4・12 だけ読む（同梱の2つの書体を数える試験用の最小の読み手）。
    fn font_has(font: &[u8], c: char) -> bool {
        let be16 = |at: usize| u16::from_be_bytes([font[at], font[at + 1]]) as usize;
        let be32 = |at: usize| u32::from_be_bytes([font[at], font[at + 1], font[at + 2], font[at + 3]]) as usize;
        let n = be16(4);
        let cmap = (0..n).map(|i| 12 + 16 * i).find(|&r| &font[r..r + 4] == b"cmap").map(|r| be32(r + 8)).expect("cmap が無い");
        let subs = be16(cmap + 2);
        let code = c as usize;
        for i in 0..subs {
            let off = cmap + be32(cmap + 4 + 8 * i + 4);
            match be16(off) {
                12 => {
                    let groups = be32(off + 12);
                    for g in 0..groups {
                        let at = off + 16 + 12 * g;
                        if (be32(at)..=be32(at + 4)).contains(&code) {
                            return true;
                        }
                    }
                }
                4 if code <= 0xffff => {
                    let segs = be16(off + 6) / 2;
                    let (end, start, delta, range) = (off + 14, off + 16 + 2 * segs, off + 16 + 4 * segs, off + 16 + 6 * segs);
                    for sgi in 0..segs {
                        if be16(end + 2 * sgi) >= code && be16(start + 2 * sgi) <= code {
                            let ro = be16(range + 2 * sgi);
                            let d = be16(delta + 2 * sgi);
                            let gid = if ro == 0 { (code + d) & 0xffff } else { be16(range + 2 * sgi + ro + 2 * (code - be16(start + 2 * sgi))) };
                            if gid != 0 {
                                return true;
                            }
                            break;
                        }
                    }
                }
                _ => {}
            }
        }
        false
    }

    #[test]
    fn the_bundled_typefaces_cover_kana_ascii_and_every_character_the_japanese_screens_use() {
        // JIS 第1・第2水準の漢字 6355 字と かな の収録は fontTools で数えた（Klee One・Kaisei Opti とも漢字 2965/2965・3390/3390・ひらがな 86/86・カタカナ 90/90）。
        // ここでは同じ事を、画面の日本語の字（表の日本語）の全部の字と、かな・ASCII で確かめる。
        let mut chars: std::collections::BTreeSet<char> = ('\u{3041}'..='\u{3096}').chain('\u{30a1}'..='\u{30fa}').chain(' '..='~').collect();
        for (_, ja, _) in pc_core::i18n::TABLE {
            chars.extend(ja.chars().filter(|c| matches!(*c as u32, 0x3040..=0x30ff | 0x4e00..=0x9fff)));
        }
        for (name, bytes) in [("Klee One", klee_one_bytes()), ("Klee One SemiBold", klee_one_semibold_bytes()), ("Kaisei Opti", kaisei_opti_bytes())] {
            let missing: String = chars.iter().filter(|c| !font_has(bytes, **c)).collect();
            assert!(missing.is_empty(), "{name} に無い字: {missing}");
            assert!(chars.len() > 300, "数える字が少なすぎる: {}", chars.len());
        }
        // 数え方の確かめ（無い字は無いと言う）
        assert!(!font_has(klee_one_bytes(), '\u{1F600}'));
    }

    #[test]
    fn typeface_keys_round_trip_and_odd_keys_fall_back_to_standard() {
        for tf in [Typeface::Standard, Typeface::Klee, Typeface::Kaisei, Typeface::Ud, Typeface::File("sosho.ttf".into())] {
            assert_eq!(Typeface::from_key(&tf.key()), tf);
        }
        assert_eq!(Typeface::from_key("nope"), Typeface::Standard);
        assert_eq!(Typeface::from_key("file:../evil.ttf"), Typeface::Standard, "道の区切りの入った名前は断る");
        assert_eq!(Typeface::from_key("file:readme.txt"), Typeface::Standard, "字でない拡張子は断る");
        assert_eq!(Typeface::from_key(""), Typeface::Standard);
    }

    #[test]
    fn the_ud_typeface_is_offered_only_when_its_file_is_in_a_font_folder() {
        let d = std::env::temp_dir().join(format!("tact-ud-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        assert!(!ud_available(&[d.clone()]), "ファイルが無ければ出さない");
        std::fs::write(d.join(UD_FILE), b"x").unwrap();
        assert!(ud_available(&[d.clone()]));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn importing_a_typeface_file_needs_a_real_outline_font() {
        let d = std::env::temp_dir().join(format!("tact-face-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let (src, dest) = (d.join("src"), d.join("fonts"));
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("not.ttf"), b"not a font at all").unwrap();
        assert!(import_face_file(&src.join("not.ttf"), &dest).is_err(), "字でない中身は断る");
        std::fs::write(src.join("a.txt"), b"x").unwrap();
        assert!(import_face_file(&src.join("a.txt"), &dest).is_err(), "拡張子が字でない物は断る");
        std::fs::write(src.join("klee.ttf"), klee_one_bytes()).unwrap();
        assert_eq!(import_face_file(&src.join("klee.ttf"), &dest).as_deref(), Ok("klee.ttf"));
        assert!(dest.join("klee.ttf").is_file());
        assert_eq!(import_face_file(&src.join("klee.ttf"), &dest).as_deref(), Ok("klee.ttf"), "選び直しても増えない・壊れない");
        assert_eq!(std::fs::read_dir(&dest).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }

}
