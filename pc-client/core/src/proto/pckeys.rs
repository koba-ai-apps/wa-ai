//! PC 版の画面共有の操作の行（caps `pckeys`・サーバーの `pckeys 1` を言った接続だけ）。行の形の正は `pc-remote/README.md`「PC 版の画面共有の操作」。
//! 送る行: `tap <絵> <x> <y> m|L|R|d`・`up l|r`・`mod ctrl|shift 1|0`・`wheelf n`・`hwheelf n`・`pkey <修飾|-> <名前>`・`text`・`paste`。
//! 受ける行: `tapped`・`pno`・`pcap`・`cur`（`released` は `Msg::Released`）。
//! 打った字・キーは記録にも `Debug` にも出さない（呼ぶ側が行を記録に書かない）。

use super::{Caps, Msg, URL_SAFE_NO_PAD};
use base64::Engine;

/// 1 行の `text`・`paste` に載せる字の上限（UTF-16 の単位・サーバーの `MAX_TEXT`）。
pub const INPUT_TEXT_MAX: usize = 1000;
/// ホイールの 1 行の量の上限（1/120 段）。
pub const WHEEL_MAX: i32 = 2400;
/// `tap` の位置の上限（サーバーの画像の 1 辺より大きい値は `out`）。
const TAP_MAX: u32 = 4096;

/// `pkey` の名前（サーバーの表と同じ）。
pub const KEY_NAMES: &[&str] = &[
    "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o", "p", "q", "r", "s", "t", "u", "v", "w", "x", "y", "z", "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "f1", "f2", "f3", "f4", "f5", "f6", "f7", "f8", "f9",
    "f10", "f11", "f12", "enter", "esc", "backspace", "tab", "space", "left", "up", "right", "down", "home", "end", "pageup", "pagedown", "insert", "delete", "win", "apps", "plus", "minus", "comma", "period", "slash",
];

/// 矢印の形（`cur` の行の語）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CursorShape {
    #[default]
    Arrow,
    Ibeam,
    Wait,
    Cross,
    Up,
    Nwse,
    Nesw,
    We,
    Ns,
    All,
    No,
    Hand,
    Start,
    Help,
}

/// 相手の矢印の場所。`x`・`y`＝範囲の全体の中の割合（0〜9999）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CursorAt {
    pub x: u16,
    pub y: u16,
    pub shape: CursorShape,
}

/// `tap` の 4 つ目。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tap {
    /// 矢印を動かすだけ。
    Move,
    /// 左を押したまま。
    DownLeft,
    /// 右を押したまま。
    DownRight,
    /// 押したまま動かす。
    Drag,
}

pub fn cmd_tap(frame: u64, x: u32, y: u32, act: Tap) -> String {
    let word = match act {
        Tap::Move => "m",
        Tap::DownLeft => "L",
        Tap::DownRight => "R",
        Tap::Drag => "d",
    };
    format!("tap {frame} {} {} {word}", x.min(TAP_MAX), y.min(TAP_MAX))
}

pub fn cmd_up(left: bool) -> String {
    format!("up {}", if left { "l" } else { "r" })
}

pub fn cmd_mod(ctrl: bool, on: bool) -> String {
    format!("mod {} {}", if ctrl { "ctrl" } else { "shift" }, u8::from(on))
}

/// 縦（+ で上）のホイール。
pub fn cmd_wheel(n: i32) -> String {
    format!("wheelf {}", n.clamp(-WHEEL_MAX, WHEEL_MAX))
}

/// 横（+ で右）のホイール。
pub fn cmd_hwheel(n: i32) -> String {
    format!("hwheelf {}", n.clamp(-WHEEL_MAX, WHEEL_MAX))
}

/// 修飾とキーの組を 1 まとまりで。`name` は `KEY_NAMES` の物。
pub fn cmd_pkey(ctrl: bool, alt: bool, shift: bool, win: bool, name: &str) -> String {
    let mods: Vec<&str> = [(ctrl, "ctrl"), (alt, "alt"), (shift, "shift"), (win, "win")].iter().filter(|(on, _)| *on).map(|(_, w)| *w).collect();
    let mods = if mods.is_empty() { "-".to_owned() } else { mods.join("+") };
    format!("pkey {mods} {name}")
}

/// 打った字・確定した日本語。
pub fn cmd_text(s: &str) -> String {
    format!("text {}", URL_SAFE_NO_PAD.encode(s.as_bytes()))
}

/// クリップボードを通して貼る（改行を含む字・長い字）。
pub fn cmd_paste(s: &str) -> String {
    format!("paste {}", URL_SAFE_NO_PAD.encode(s.as_bytes()))
}

/// 直接入力（caps `rawkeys`・`pckeys 1` の後）の始めと終わり。
pub fn cmd_rawkeys(on: bool) -> String {
    format!("rawkeys {}", u8::from(on))
}

/// `rkey` の 1 つ目。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RKey {
    Down,
    Up,
    /// 長押しのくり返し。
    Repeat,
}

/// スキャンコード（set 1）の字: 2 桁（`1e`）・拡張は 4 桁（`e01d`）・Pause は `e11d`。
pub fn scan_hex(sc: u16) -> String {
    if sc < 0x100 { format!("{sc:02x}") } else { format!("{sc:04x}") }
}

pub fn cmd_rkey(kind: RKey, sc: u16) -> String {
    let k = match kind {
        RKey::Down => "d",
        RKey::Up => "u",
        RKey::Repeat => "r",
    };
    format!("rkey {k} {}", scan_hex(sc))
}

/// 今押している全部（無ければ `-`）。
pub fn cmd_rheld(held: &[u16]) -> String {
    if held.is_empty() {
        return "rheld -".to_owned();
    }
    format!("rheld {}", held.iter().map(|sc| scan_hex(*sc)).collect::<Vec<_>>().join(","))
}

fn scan_ok(s: &str) -> bool {
    matches!(s.len(), 2 | 4) && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn utf16(s: &str) -> usize {
    s.chars().map(char::len_utf16).sum()
}

fn number(s: &str, max: u64) -> bool {
    !s.is_empty() && s.len() <= 19 && s.bytes().all(|b| b.is_ascii_digit()) && s.parse::<u64>().is_ok_and(|v| v <= max)
}

fn mods_ok(s: &str) -> bool {
    if s == "-" {
        return true;
    }
    let mut seen = Vec::new();
    s.split('+').all(|w| matches!(w, "ctrl" | "alt" | "shift" | "win") && !seen.contains(&w) && {
        seen.push(w);
        true
    })
}

fn text_ok(b: &str) -> bool {
    let Ok(raw) = URL_SAFE_NO_PAD.decode(b) else { return false };
    let Ok(s) = String::from_utf8(raw) else { return false };
    !s.is_empty() && utf16(&s) <= INPUT_TEXT_MAX
}

/// 操作の行を今のサーバーへ送ってよいか（`pckeys` を言うサーバーで、サーバーの読める形だけ）。
pub(super) fn input_line_ok(line: &str, caps: &Caps) -> bool {
    if !caps.can_pckeys() {
        return false;
    }
    let p: Vec<&str> = line.split(' ').collect();
    match p[..] {
        ["tap", f, x, y, act] => number(f, u64::MAX) && number(x, u64::from(TAP_MAX)) && number(y, u64::from(TAP_MAX)) && matches!(act, "m" | "L" | "R" | "d"),
        ["up", b] => matches!(b, "l" | "r"),
        ["mod", m, v] => matches!(m, "ctrl" | "shift") && matches!(v, "0" | "1"),
        ["wheelf" | "hwheelf", n] => n.strip_prefix('-').map_or(number(n, WHEEL_MAX as u64), |v| number(v, WHEEL_MAX as u64)),
        ["pkey", mods, name] => mods_ok(mods) && KEY_NAMES.contains(&name),
        ["text" | "paste", b] => text_ok(b),
        ["rawkeys", v] => caps.can_rawkeys() && matches!(v, "0" | "1"),
        ["rkey", k, sc] => caps.can_rawkeys() && matches!(k, "d" | "u" | "r") && scan_ok(sc),
        ["rheld", list] => caps.can_rawkeys() && (list == "-" || list.split(',').all(scan_ok)),
        _ => false,
    }
}

fn seq(s: &str) -> Option<u64> {
    number(s, u64::MAX).then(|| s.parse().ok()).flatten()
}

fn word(s: &str) -> Option<String> {
    (!s.is_empty() && s.len() <= 12 && s.bytes().all(|c| c.is_ascii_lowercase())).then(|| s.to_owned())
}

pub(super) fn parse_tapped(p: &[&str]) -> Option<Msg> {
    let [_, f, w] = p[..] else { return None };
    Some(Msg::Tapped { frame: seq(f)?, word: word(w)? })
}

pub(super) fn parse_pno(p: &[&str]) -> Option<Msg> {
    let [_, n, w] = p[..] else { return None };
    seq(n)?;
    Some(Msg::InputRefused { word: word(w)? })
}

pub(super) fn parse_pcap(p: &[&str]) -> Option<Msg> {
    match p[..] {
        ["pcap", "ok"] => Some(Msg::Capture(true)),
        ["pcap", "no"] => Some(Msg::Capture(false)),
        _ => None,
    }
}

/// `ime on|off|-`: 相手の前のウィンドウの日本語入力の入切（`-`＝分からない）。
pub(super) fn parse_ime(p: &[&str]) -> Option<Msg> {
    match p[..] {
        ["ime", "on"] => Some(Msg::RemoteIme(Some(true))),
        ["ime", "off"] => Some(Msg::RemoteIme(Some(false))),
        ["ime", "-"] => Some(Msg::RemoteIme(None)),
        _ => None,
    }
}

pub(super) fn parse_cur(p: &[&str]) -> Option<Msg> {
    let [_, x, y, shape] = p[..] else { return None };
    if x == "-" && y == "-" && shape == "none" {
        return Some(Msg::Cursor(None));
    }
    let at = |s: &str| number(s, 9999).then(|| s.parse::<u16>().ok()).flatten();
    let shape = match shape {
        "arrow" => CursorShape::Arrow,
        "ibeam" => CursorShape::Ibeam,
        "wait" => CursorShape::Wait,
        "cross" => CursorShape::Cross,
        "up" => CursorShape::Up,
        "nwse" => CursorShape::Nwse,
        "nesw" => CursorShape::Nesw,
        "we" => CursorShape::We,
        "ns" => CursorShape::Ns,
        "all" => CursorShape::All,
        "no" => CursorShape::No,
        "hand" => CursorShape::Hand,
        "start" => CursorShape::Start,
        "help" => CursorShape::Help,
        _ => return None,
    };
    Some(Msg::Cursor(Some(CursorAt { x: at(x)?, y: at(y)?, shape })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::parse;

    fn caps(words: &str) -> Caps {
        Caps(words.split(' ').map(str::to_owned).collect())
    }

    #[test]
    fn every_line_is_built_in_the_shape_the_server_reads_and_passes_the_gate() {
        let keys = caps("conv screen pckeys");
        let lines = [
            cmd_tap(7, 10, 20, Tap::Move),
            cmd_tap(7, 0, 0, Tap::DownLeft),
            cmd_tap(7, 2559, 2879, Tap::DownRight),
            cmd_tap(7, 5, 6, Tap::Drag),
            cmd_up(true),
            cmd_up(false),
            cmd_mod(true, true),
            cmd_mod(false, false),
            cmd_wheel(120),
            cmd_wheel(-9999),
            cmd_hwheel(-120),
            cmd_pkey(true, false, false, false, "c"),
            cmd_pkey(false, false, false, false, "f12"),
            cmd_pkey(true, true, true, true, "slash"),
            cmd_text("abc 日本語"),
            cmd_paste("1 行目\n2 行目"),
        ];
        assert_eq!(lines[0], "tap 7 10 20 m");
        assert_eq!(lines[9], "wheelf -2400", "ホイールは上限まで");
        assert_eq!(lines[13], "pkey ctrl+alt+shift+win slash");
        assert_eq!(lines[12], "pkey - f12");
        for line in &lines {
            assert!(keys.allows(line), "{line}");
            assert!(!caps("conv screen").allows(line), "pckeys を言わない受け口へは送らない: {line}");
            assert!(!caps("conv").allows(line), "{line}");
        }
    }

    #[test]
    fn lines_outside_the_table_are_never_sent() {
        let keys = caps("conv screen pckeys");
        let long = "あ".repeat(INPUT_TEXT_MAX + 1);
        let bad = [
            "tap 7 10 20 l".to_owned(),
            "tap 7 10 20 r".to_owned(),
            "tap -1 10 20 m".to_owned(),
            "tap 7 5000 20 m".to_owned(),
            "tap 7 10 20 m x".to_owned(),
            "up m".to_owned(),
            "mod alt 1".to_owned(),
            "mod ctrl 2".to_owned(),
            "wheelf 2401".to_owned(),
            "wheelf x".to_owned(),
            "pkey meta a".to_owned(),
            "pkey ctrl+ctrl a".to_owned(),
            "pkey - printscreen".to_owned(),
            "pkey - A".to_owned(),
            "text".to_owned(),
            "text !!".to_owned(),
            "text ".to_owned(),
            cmd_text(&long),
            "release".to_owned(),
            "click l".to_owned(),
            "key enter".to_owned(),
        ];
        for line in &bad {
            assert!(!keys.allows(line), "{}", &line[..line.len().min(40)]);
        }
        assert!(keys.allows(&cmd_text(&"あ".repeat(INPUT_TEXT_MAX))), "上限ちょうど");
    }

    #[test]
    fn raw_key_lines_go_only_to_a_server_that_says_rawkeys_and_only_in_the_agreed_shape() {
        let raw = caps("conv screen pckeys rawkeys");
        let lines = [cmd_rawkeys(true), cmd_rawkeys(false), cmd_rkey(RKey::Down, 0x1e), cmd_rkey(RKey::Up, 0xe01d), cmd_rkey(RKey::Repeat, 0xe11d), cmd_rheld(&[]), cmd_rheld(&[0x1d, 0xe038, 0x0f])];
        assert_eq!(lines, ["rawkeys 1", "rawkeys 0", "rkey d 1e", "rkey u e01d", "rkey r e11d", "rheld -", "rheld 1d,e038,0f"].map(String::from));
        assert_eq!(scan_hex(1), "01", "1 桁にしない");
        for line in &lines {
            assert!(raw.allows(line), "{line}");
            assert!(!caps("conv screen pckeys").allows(line), "rawkeys を言わない受け口へは送らない: {line}");
            assert!(!caps("conv screen rawkeys").allows(line), "pckeys の無い受け口へも送らない: {line}");
        }
        for bad in ["rawkeys 2", "rkey x 1e", "rkey d 1", "rkey d 1E", "rkey d 123", "rkey d", "rheld", "rheld 1e,", "rheld 1e 2a"] {
            assert!(!raw.allows(bad), "{bad}");
        }
        for (line, want) in [("ime on", Some(Msg::RemoteIme(Some(true)))), ("ime off", Some(Msg::RemoteIme(Some(false)))), ("ime -", Some(Msg::RemoteIme(None))), ("ime", None), ("ime maybe", None), ("ime on x", None)] {
            assert_eq!(parse(line), want, "{line}");
        }
    }

    #[test]
    fn the_answers_are_read_and_bad_shapes_are_skipped() {
        assert_eq!(parse("tapped 7 busy"), Some(Msg::Tapped { frame: 7, word: "busy".into() }));
        assert_eq!(parse("pno 12 blocked"), Some(Msg::InputRefused { word: "blocked".into() }));
        assert_eq!(parse("pcap no"), Some(Msg::Capture(false)));
        assert_eq!(parse("pcap ok"), Some(Msg::Capture(true)));
        assert_eq!(parse("cur 5000 0 ibeam"), Some(Msg::Cursor(Some(CursorAt { x: 5000, y: 0, shape: CursorShape::Ibeam }))));
        assert_eq!(parse("cur - - none"), Some(Msg::Cursor(None)));
        for bad in ["tapped x ok", "tapped 7", "pno x busy", "pcap maybe", "cur 10000 0 arrow", "cur 1 2 spiral", "cur - - arrow", "cur 1 - none"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }
}
