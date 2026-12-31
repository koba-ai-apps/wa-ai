//! 画面共有（見る）の行。サーバーの `view`（映して）と、サーバーから来る `frame`（画像）・`mons`（画面の並び）。
//! サーバーは `view` を 1 秒ごとに受けている間だけ撮る（2.5 秒来なければ止める）。受けた番号を言うまで次の画像を作らない（多くて 2 枚）。
//! 操作（`tap`・`pkey` ほか）の行は `pckeys.rs`。

use super::{Caps, Msg};
use std::time::Instant;

/// 頼む画像の質（JPEG）。60 は色の付いた字のまわりがにじむ（字の多い作った画像で 80 は差が約 3 dB・大きさ約 1.4 倍・92 はさらに 1.5 倍で見た目はほぼ同じ）。
/// Tailscale の道はサーバーが 60・1280 に絞る。`pckeys` のサーバーは、止まったら仕上げの 1 枚（質 90 以上・ふつうの `frame`）を送る。
/// 古いサーバーは動いていない画面を送り直さないので、この質がそのまま止まった時の 1 枚。
pub const VIEW_QUALITY: u8 = 80;
/// 頼んでよい質の上限（これより上は 1 行が `frame` の行の上限を超えうる）と下限（サーバーの下限）。
pub const VIEW_QUALITY_MAX: u8 = 80;
const VIEW_QUALITY_MIN: u8 = 20;
/// 頼む長い辺の下限と上限（px・サーバーの `SCREEN_MIN_W`・`SCREEN_MAX_W`）。
pub const VIEW_WIDTH_MIN: u32 = 320;
pub const VIEW_WIDTH_MAX: u32 = 2560;
/// 画面の番号の上限（`\\.\DISPLAYn` の n）。
const MON_NUM_MAX: u8 = 99;
/// `mons` の行で数える画面の上限（サーバーの `MON_MAX`）。
const MON_COUNT_MAX: usize = 16;

/// 画像がどの範囲の画像か（`parea <絵> <範囲> <x> <y> <w> <h> <fx> <fy> <fw> <fh>`・caps `pckeys` のサーバーが `pckeys 1` の接続へ、`frame` の直前に送る）。
/// 画面の px。`x y w h`＝画像に写っている所・`fx fy fw fh`＝範囲の全体（左・上は負もある）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    pub id: u64,
    /// その画像を撮った時の範囲の番号（None＝主の画面の `full`・`full:N` の N）。
    pub mon: Option<u8>,
    pub part: [i32; 4],
    pub full: [i32; 4],
}

/// 画面の座標・大きさの上限（これを超える `parea` は捨てる）。
const AREA_MAX: i32 = 1_000_000;

fn coord(s: &str) -> Option<i32> {
    let (neg, body) = s.strip_prefix('-').map_or((false, s), |b| (true, b));
    let v = i32::try_from(digits(body, 7)?).ok().filter(|v| *v <= AREA_MAX)?;
    Some(if neg { -v } else { v })
}

pub(super) fn parse_area(p: &[&str]) -> Option<Msg> {
    if p.len() != 11 {
        return None;
    }
    let mon = match p[2] {
        "full" => None,
        other => Some(u8::try_from(digits(other.strip_prefix("full:")?, 2)?).ok().filter(|n| (1..=MON_NUM_MAX).contains(n))?),
    };
    let mut v = [0i32; 8];
    for (to, s) in v.iter_mut().zip(&p[3..]) {
        *to = coord(s)?;
    }
    let (part, full) = ([v[0], v[1], v[2], v[3]], [v[4], v[5], v[6], v[7]]);
    // 大きさは正・写っている所は全体の中
    let inside = part[2] > 0 && part[3] > 0 && full[2] > 0 && full[3] > 0 && part[0] >= full[0] && part[1] >= full[1] && part[0] + part[2] <= full[0] + full[2] && part[1] + part[3] <= full[1] + full[3];
    inside.then(|| Msg::Area(Area { id: digits(p[1], 18).unwrap_or(0), mon, part, full })).filter(|_| digits(p[1], 18).is_some())
}

/// 画像 1 枚（`frame <番号> <幅> <高さ> <base64 の JPEG>`）。中身はメモリだけ＝`Debug` にも出さない。
#[derive(Clone, PartialEq, Eq)]
pub struct ScreenFrame {
    pub id: u64,
    pub w: u32,
    pub h: u32,
    /// 直前の `parea`（番号の合う物・古いサーバーは None＝範囲の全体）。
    pub area: Option<Area>,
    /// サーバーが撮ってから送り始めるまで（`vage`・ms）。
    pub age_ms: Option<u32>,
    data: String,
}

impl ScreenFrame {
    pub fn new(id: u64, w: u32, h: u32, data: String) -> ScreenFrame {
        ScreenFrame { id, w, h, area: None, age_ms: None, data }
    }

    /// JPEG から作る（試験・見本。サーバーの行と同じ base64 で持つ）。
    pub fn from_jpeg(id: u64, w: u32, h: u32, jpeg: &[u8]) -> ScreenFrame {
        use base64::Engine;
        ScreenFrame::new(id, w, h, base64::engine::general_purpose::STANDARD.encode(jpeg))
    }

    /// 中身の base64 の字（偽のサーバーへ画像を置く試験用）。
    pub fn base64(&self) -> &str {
        &self.data
    }

    /// base64 を戻した JPEG（形が違えば None）。
    pub fn jpeg(&self) -> Option<Vec<u8>> {
        use base64::Engine;
        base64::engine::general_purpose::STANDARD.decode(&self.data).ok()
    }
}

impl std::fmt::Debug for ScreenFrame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ScreenFrame {{ id: {}, w: {}, h: {}, data: <{} bytes> }}", self.id, self.w, self.h, self.data.len())
    }
}

/// 動画の 1 枚の頭（`vframe <番号> <幅> <高さ> <鍵の絵 0|1> <長さ> <中身の sha256>`・caps `pcvideo`）。
/// この行のすぐ後に中身（H.264 の 1 こま・Annex B）が二進のまま `len` バイト続く。印は sha256 を含む頭に付く＝中身の差し替えも見破れる。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoHead {
    pub id: u64,
    pub w: u32,
    pub h: u32,
    pub key: bool,
    pub len: usize,
    pub sha: [u8; 32],
}

/// 動画の 1 枚の中身の上限（バイト・サーバーの速さ（50 Mbps まで）の鍵の画像はこれより小さい）。
pub const VIDEO_MAX_BYTES: usize = 8 << 20;
/// 動画の 1 辺の下限（サーバーの作り手は 16 未満を作らない）。
const VIDEO_MIN_SIDE: u64 = 16;

/// 届き切った動画の 1 枚。中身はメモリだけ＝`Debug` にも出さない。
#[derive(Clone)]
pub struct VideoFrame {
    pub id: u64,
    pub w: u32,
    pub h: u32,
    pub key: bool,
    pub data: Vec<u8>,
    /// 直前の `parea`（番号の合う物）。
    pub area: Option<Area>,
    /// サーバーが撮ってから送り始めるまで（`vage`・ms）。
    pub age_ms: Option<u32>,
    /// 頭の行を受けた時（手元の時計）。
    pub since: Instant,
}

impl std::fmt::Debug for VideoFrame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "VideoFrame {{ id: {}, w: {}, h: {}, key: {}, data: <{} bytes> }}", self.id, self.w, self.h, self.key, self.data.len())
    }
}

fn hex32(s: &str) -> Option<[u8; 32]> {
    let b = s.as_bytes();
    if b.len() != 64 || !b.iter().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(c)) {
        return None;
    }
    let mut out = [0u8; 32];
    for (to, pair) in out.iter_mut().zip(b.chunks_exact(2)) {
        *to = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(out)
}

pub(super) fn parse_vframe(p: &[&str]) -> Option<Msg> {
    if p.len() != 7 {
        return None;
    }
    let side = |s: &str| digits(s, 4).filter(|v| (VIDEO_MIN_SIDE..=u64::from(VIEW_WIDTH_MAX)).contains(v)).map(|v| v as u32);
    let key = match p[4] {
        "0" => false,
        "1" => true,
        _ => return None,
    };
    let len = digits(p[5], 8).filter(|n| (1..=VIDEO_MAX_BYTES as u64).contains(n))? as usize;
    Some(Msg::VideoHead(VideoHead { id: digits(p[1], 18)?, w: side(p[2])?, h: side(p[3])?, key, len, sha: hex32(p[6])? }))
}

/// `vage <絵> <ms>`: 次の画像を撮ってから送り始めるまで（`pckeys 1` の接続へ・画像の行の直前）。
pub(super) fn parse_vage(p: &[&str]) -> Option<Msg> {
    match p {
        ["vage", id, ms] => Some(Msg::Age { id: digits(id, 18)?, ms: digits(ms, 7)? as u32 }),
        _ => None,
    }
}

/// PC の画面 1 枚（左からの並び）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Monitor {
    pub num: u8,
    pub primary: bool,
}

fn digits(s: &str, max: usize) -> Option<u64> {
    (!s.is_empty() && s.len() <= max && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse().ok()).flatten()
}

pub(super) fn parse_frame(p: &[&str]) -> Option<Msg> {
    if p.len() != 5 || p[4].is_empty() {
        return None;
    }
    let (id, w, h) = (digits(p[1], 18)?, digits(p[2], 6)?, digits(p[3], 6)?);
    Some(Msg::Frame(ScreenFrame::new(id, w as u32, h as u32, p[4].to_owned())))
}

/// `mons 1*,2`（左からの並び・`*` は主の画面）・`mons -`（1 枚以下）。
pub(super) fn parse_mons(p: &[&str]) -> Option<Msg> {
    if p.len() != 2 {
        return None;
    }
    if p[1] == "-" {
        return Some(Msg::Mons(Vec::new()));
    }
    let mut out = Vec::new();
    for w in p[1].split(',') {
        let (n, primary) = match w.strip_suffix('*') {
            Some(n) => (n, true),
            None => (w, false),
        };
        let num = u8::try_from(digits(n, 2)?).ok().filter(|n| (1..=MON_NUM_MAX).contains(n))?;
        if out.len() >= MON_COUNT_MAX || out.iter().any(|m: &Monitor| m.num == num) {
            return None;
        }
        out.push(Monitor { num, primary });
    }
    Some(Msg::Mons(out))
}

/// 映して: `view <受けた絵の番号> full|full:N <質> <長い辺>`。`mon`＝None は主の画面。
pub fn cmd_view(ack: u64, mon: Option<u8>, width: u32) -> String {
    let w = width.clamp(VIEW_WIDTH_MIN, VIEW_WIDTH_MAX);
    match mon.filter(|n| (1..=MON_NUM_MAX).contains(n)) {
        Some(n) => format!("view {ack} full:{n} {VIEW_QUALITY} {w}"),
        None => format!("view {ack} full {VIEW_QUALITY} {w}"),
    }
}

/// 見ている範囲 `roi`（全体を `ROI_UNIT` とした x,y,w,h）だけを映して: `view … r x,y,w,h`（`pckeys 1` の後だけ・外れた値はサーバーが切る）。
/// サーバーは切らないこともある（全体が元の画素で収まる時など）＝画像の位置は、頼んだ値でなく画像の `parea` で決める。
pub fn cmd_view_roi(ack: u64, mon: Option<u8>, width: u32, roi: [u16; 4]) -> String {
    let [x, y, w, h] = roi;
    format!("{} r {x},{y},{w},{h}", cmd_view(ack, mon, width))
}

/// 動画（H.264）で映して（caps `pcvideo`）: `view … <幅> v|vk [r x,y,w,h]`。`vk`＝鍵の画像（それだけで戻せる画像）をください。
pub fn cmd_view_video(ack: u64, mon: Option<u8>, width: u32, roi: Option<[u16; 4]>, key: bool) -> String {
    let line = format!("{} {}", cmd_view(ack, mon, width), if key { "vk" } else { "v" });
    match roi {
        Some([x, y, w, h]) => format!("{line} r {x},{y},{w},{h}"),
        None => line,
    }
}

/// 見ている範囲の割合の分母（サーバーの `ROI_UNIT`）。
pub const ROI_UNIT: u16 = 10000;

/// やめる: `view <受けた絵の番号> off 0 0`。
pub fn cmd_view_off(ack: u64) -> String {
    format!("view {ack} off 0 0")
}

/// PC 版の画面共有の行を使う（`pckeys 1`）。言うとサーバーは `parea` などを送る。操作の行（`tap`・`pkey`）は送らない。
pub fn cmd_pckeys(on: bool) -> String {
    format!("pckeys {}", u8::from(on))
}

/// この `view` の行を今のサーバーへ送ってよいか（形の外はサーバーが接続ごと切る）。
pub(super) fn view_line_ok(line: &str, caps: &Caps) -> bool {
    let mut p: Vec<&str> = line.split(' ').collect();
    // 見ている範囲の頼み（`pckeys` のサーバーだけ）: 後ろの `r x,y,w,h` を確かめてから、前の語を今の形として見る
    if p.len() >= 7 && p[p.len() - 2] == "r" {
        if !caps.can_pckeys() || !roi_ok(p[p.len() - 1]) || p[2] == "off" {
            return false;
        }
        p.truncate(p.len() - 2);
    }
    // 動画の頼み（`pcvideo` のサーバーだけ）
    if p.len() == 6 {
        if !caps.can_pcvideo() || !matches!(p[5], "v" | "vk") || p[2] == "off" {
            return false;
        }
        p.truncate(5);
    }
    if p.len() != 5 || p[0] != "view" || digits(p[1], 18).is_none() {
        return false;
    }
    if p[2] == "off" {
        return p[3] == "0" && p[4] == "0";
    }
    let mode = p[2] == "full"
        || caps.can_mons() && p[2].strip_prefix("full:").and_then(|n| digits(n, 2).filter(|v| (1..=u64::from(MON_NUM_MAX)).contains(v) && !n.starts_with('0'))).is_some();
    mode && digits(p[3], 3).is_some_and(|q| (u64::from(VIEW_QUALITY_MIN)..=u64::from(VIEW_QUALITY_MAX)).contains(&q))
        && digits(p[4], 4).is_some_and(|w| (u64::from(VIEW_WIDTH_MIN)..=u64::from(VIEW_WIDTH_MAX)).contains(&w))
}

/// `x,y,w,h`（0〜`ROI_UNIT`・大きさは 1 以上・全体の中）。
fn roi_ok(s: &str) -> bool {
    let v: Vec<Option<u64>> = s.split(',').map(|n| digits(n, 5)).collect();
    let [Some(x), Some(y), Some(w), Some(h)] = v[..] else { return false };
    let unit = u64::from(ROI_UNIT);
    (1..=unit).contains(&w) && (1..=unit).contains(&h) && x + w <= unit && y + h <= unit
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::parse;

    fn caps(words: &str) -> Caps {
        Caps(words.split(' ').map(str::to_owned).collect())
    }

    #[test]
    fn frame_and_mons_lines_are_read_and_bad_shapes_are_skipped() {
        let Some(Msg::Frame(f)) = parse("frame 7 4 2 AQID") else { panic!("frame") };
        assert_eq!((f.id, f.w, f.h, f.jpeg()), (7, 4, 2, Some(vec![1, 2, 3])));
        assert!(!format!("{f:?}").contains("AQID"), "中身は Debug に出さない");
        assert_eq!(ScreenFrame::new(1, 1, 1, "!!".into()).jpeg(), None, "base64 でない");
        for bad in ["frame 7 4 2", "frame 7 4 2 ", "frame x 4 2 AQID", "frame 7 -4 2 AQID", "frame 7 4 2 AQ ID"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
        assert_eq!(parse("mons -"), Some(Msg::Mons(vec![])));
        assert_eq!(parse("mons 2,1*"), Some(Msg::Mons(vec![Monitor { num: 2, primary: false }, Monitor { num: 1, primary: true }])));
        for bad in ["mons", "mons 0", "mons 1,1", "mons a", "mons 100", "mons 1,"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn parea_is_read_with_negative_origins_and_bad_shapes_are_skipped() {
        let Some(Msg::Area(a)) = parse("parea 7 full:2 -2560 0 1280 720 -2560 0 2560 1440") else { panic!("parea") };
        assert_eq!((a.id, a.mon, a.part, a.full), (7, Some(2), [-2560, 0, 1280, 720], [-2560, 0, 2560, 1440]));
        let Some(Msg::Area(a)) = parse("parea 1 full 0 0 1920 1080 0 0 1920 1080") else { panic!("parea") };
        assert_eq!((a.mon, a.part), (None, a.full));
        for bad in [
            "parea 1 full 0 0 1920 1080 0 0 1920",
            "parea x full 0 0 1 1 0 0 1 1",
            "parea 1 app 0 0 1 1 0 0 1 1",
            "parea 1 full:0 0 0 1 1 0 0 1 1",
            "parea 1 full 0 0 0 1 0 0 1 1",
            "parea 1 full 0 0 -1 1 0 0 1 1",
            "parea 1 full 10 0 1920 1080 0 0 1920 1080",
            "parea 1 full -1 0 1 1 0 0 1920 1080",
            "parea 1 full 0 0 1 1 0 0 2000000 1",
            "parea 1 full 0 0 1.5 1 0 0 1920 1080",
        ] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn pckeys_and_the_range_request_go_only_to_a_server_that_says_pckeys() {
        let (plain, keys) = (caps("conv screen mons"), caps("conv screen mons pckeys"));
        assert_eq!(cmd_pckeys(true), "pckeys 1");
        assert!(keys.allows("pckeys 1") && keys.allows("pckeys 0"));
        assert!(!plain.allows("pckeys 1"), "pckeys を言わない受け口へは送らない（接続ごと切られる）");
        assert!(!keys.allows("pckeys 2") && !keys.allows("pckeys 1 x"));
        let roi = cmd_view_roi(3, Some(2), 800, [100, 200, 5000, 4000]);
        assert_eq!(roi, "view 3 full:2 80 800 r 100,200,5000,4000");
        assert!(keys.allows(&roi), "{roi}");
        assert!(keys.allows("view 3 full 80 800 r 9999,0,1,10000"), "端ちょうど");
        assert!(!plain.allows(&roi));
        for bad in ["view 3 full 80 800 r 0,0,0,1", "view 3 full 80 800 r 9999,0,2,1", "view 3 full 80 800 r 1,2,3", "view 3 full 80 800 r 1,2,3,4,5", "view 3 full 80 800 v 0,0,1,1", "view 3 off 0 0 r 0,0,1,1", "view 3 full 80 800 - r 0,0,1,1"] {
            assert!(!keys.allows(bad), "{bad}");
        }
        // 操作の行は pckeys のサーバーへだけ（形は `pckeys.rs` の関所）
        assert!(keys.allows("tap 1 2 3 L") && keys.allows("pkey ctrl v"));
        assert!(!plain.allows("tap 1 2 3 L") && !plain.allows("pkey ctrl v"));
    }

    #[test]
    fn view_is_sent_only_to_a_server_that_says_screen_and_only_in_a_shape_it_reads() {
        let (old, plain, mons) = (caps("conv"), caps("conv screen"), caps("conv screen mons"));
        assert_eq!(cmd_view(3, None, 1280), "view 3 full 80 1280");
        assert_eq!(cmd_view(0, Some(2), 9999), "view 0 full:2 80 2560", "長い辺は上限まで");
        assert_eq!(cmd_view(0, Some(0), 1), "view 0 full 80 320", "番号の外は主の画面・下限まで");
        assert_eq!(cmd_view_off(5), "view 5 off 0 0");
        for line in [cmd_view(3, None, 1280), cmd_view_off(3)] {
            assert!(plain.allows(&line) && mons.allows(&line), "{line}");
            assert!(!old.allows(&line), "screen を言わない受け口へは送らない（知らない命令で接続ごと切られる）: {line}");
        }
        assert!(!plain.allows(&cmd_view(0, Some(2), 640)), "mons を言わない受け口へ full:N は送らない");
        assert!(mons.allows(&cmd_view(0, Some(2), 640)));
        for bad in ["view 0 app 60 640", "view 0 full 81 640", "view 0 full 60 2561", "view 0 full 60 319", "view x full 60 640", "view 0 full 60 640 v", "view 0 off 60 320"] {
            assert!(!mons.allows(bad), "{bad}");
        }
        for num in ["0", "02", "100"] {
            assert!(!mons.allows(&format!("view 0 full:{num} 60 640")), "画面の番号 {num}");
        }
        // 操作（次の段）はまだ送らない
        assert!(!mons.allows("tap 1 2 3 l"));
    }
}
