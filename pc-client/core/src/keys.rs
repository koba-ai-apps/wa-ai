//! ターミナルへ直に打つキー → 送る字（VT の印）。入出力なし。スマホの `core/Term`（`keySeq`・`ctrlChar`・`typed`・`paste`・`grid`）と同じ字。
//!
//! 打ったキーを 1 つずつそのまま ConPTY へ送る（PSReadLine の ↑ の履歴・Ctrl+R の逆検索・Tab の補完・←→ の行の直しが効く）。
//! キーは xterm と同じ印にする（ConPTY はこの印を Windows のキーに戻す）。

/// 特別なキー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Esc,
    Tab,
    Enter,
    Backspace,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Insert,
    Delete,
    /// F1〜F12（1〜12）。
    F(u8),
}

/// 修飾キー。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

impl Mods {
    /// xterm の `ESC[1;<番>A` の番（1＋Shift 1＋Alt 2＋Ctrl 4）。修飾なしは 1。
    fn num(self) -> u8 {
        1 + u8::from(self.shift) + 2 * u8::from(self.alt) + 4 * u8::from(self.ctrl)
    }
}

/// 1 回に貼り付けられる長さ（UTF-8 のバイト・サーバーの送り待ちは 4096 バイト × 64 行まで＝その半分）。
pub const PASTE_MAX: usize = 128 * 1024;
/// 列・行の小さい方の限り（これより狭い欄でも、この数で開く）。
pub const COLS_MIN: u16 = 20;
pub const ROWS_MIN: u16 = 5;

/// キー → 送る字。`app_cursor`＝相手がカーソルキーの型（`ESC[?1h`）を頼んだ時（修飾なしの矢印・Home・End は `ESC O x`）。
/// Backspace は DEL（0x7f・Ctrl つきは 0x08）・Enter は CR・Shift+Tab は `ESC[Z`。修飾つきの矢印等は `ESC[1;<番>x`。
pub fn key_seq(k: Key, m: Mods, app_cursor: bool) -> String {
    let n = m.num();
    let pre = if m.alt { "\x1b" } else { "" };
    let cursor = |f: char| {
        if n != 1 {
            format!("\x1b[1;{n}{f}")
        } else if app_cursor {
            format!("\x1bO{f}")
        } else {
            format!("\x1b[{f}")
        }
    };
    let tilde = |x: u8| if n == 1 { format!("\x1b[{x}~") } else { format!("\x1b[{x};{n}~") };
    match k {
        Key::Esc => format!("{pre}\x1b"),
        Key::Tab if m.shift => "\x1b[Z".to_owned(),
        Key::Tab => format!("{pre}\t"),
        Key::Enter => format!("{pre}\r"),
        Key::Backspace => format!("{pre}{}", if m.ctrl { "\x08" } else { "\x7f" }),
        Key::Up => cursor('A'),
        Key::Down => cursor('B'),
        Key::Right => cursor('C'),
        Key::Left => cursor('D'),
        Key::Home => cursor('H'),
        Key::End => cursor('F'),
        Key::Insert => tilde(2),
        Key::Delete => tilde(3),
        Key::PageUp => tilde(5),
        Key::PageDown => tilde(6),
        Key::F(i @ 1..=4) => {
            let f = (b'P' + i - 1) as char;
            if n == 1 { format!("\x1bO{f}") } else { format!("\x1b[1;{n}{f}") }
        }
        Key::F(i) => tilde(match i {
            5 => 15,
            6 => 17,
            7 => 18,
            8 => 19,
            9 => 20,
            10 => 21,
            11 => 23,
            _ => 24,
        }),
    }
}

/// Ctrl＋字 → 制御の字（a〜z・A〜Z＝1〜26・@ と空白と 2＝0・[ と 3＝ESC・\ と 4・] と 5・^ と 6・_ と 7 と /・? と 8＝DEL）。
pub fn ctrl_char(c: char) -> Option<char> {
    Some(match c {
        'a'..='z' | 'A'..='Z' => ((c as u8) & 0x1f) as char,
        '@' | ' ' | '2' => '\0',
        '[' | '3' => '\x1b',
        '\\' | '4' => '\x1c',
        ']' | '5' => '\x1d',
        '^' | '6' => '\x1e',
        '_' | '7' | '/' => '\x1f',
        '?' | '8' => '\x7f',
        _ => return None,
    })
}

/// 打った字（キーボードの確定した字）→ 送る字。改行は CR。ctrl・alt は最初の 1 字にだけ当てる（Ctrl＋r＝0x12・Alt＝ESC を前に）。
pub fn typed(text: &str, ctrl: bool, alt: bool) -> String {
    let s = text.replace("\r\n", "\r").replace('\n', "\r");
    let mut it = s.chars();
    let Some(first) = it.next() else { return String::new() };
    let head = if ctrl { ctrl_char(first).unwrap_or(first) } else { first };
    let mut out = String::with_capacity(s.len() + 1);
    if alt {
        out.push('\x1b');
    }
    out.push(head);
    out.extend(it);
    out
}

/// 貼り付ける字 → 送る字。改行は CR・制御の字（タブと改行のほか・ESC も）は落とす（貼った字が印として動かない）。
/// `bracketed`＝相手が貼り付けの型（`ESC[?2004h`）を頼んだ時は `ESC[200~ … ESC[201~` で囲む。長すぎる（`PASTE_MAX` を超える）時は None。
pub fn paste(text: &str, bracketed: bool) -> Option<String> {
    let s = text.replace("\r\n", "\r").replace('\n', "\r");
    let body: String = s.chars().filter(|c| !(c.is_control() && *c != '\t' && *c != '\r')).collect();
    let out = if bracketed { format!("\x1b[200~{body}\x1b[201~") } else { body };
    (out.len() <= PASTE_MAX).then_some(out)
}

/// 欄の大きさ（字を置ける幅・高さ）と字 1 つの幅・行の高さ → (列, 行)。まだ並んでいない（0 以下）時は None。
pub fn grid(width: f32, height: f32, char_w: f32, line_h: f32) -> Option<(u16, u16)> {
    if width <= 0.0 || height <= 0.0 || char_w <= 0.0 || line_h <= 0.0 {
        return None;
    }
    let fit = |v: f32, lo: u16, hi: u16| (v.floor().clamp(0.0, f32::from(hi)) as u16).clamp(lo, hi);
    Some((fit(width / char_w, COLS_MIN, crate::proto::TTY_COLS_MAX), fit(height / line_h, ROWS_MIN, crate::proto::TTY_ROWS_MAX)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const C: Mods = Mods { ctrl: true, alt: false, shift: false };
    const N: Mods = Mods { ctrl: false, alt: false, shift: false };

    #[test]
    fn arrows_and_editing_keys() {
        assert_eq!(key_seq(Key::Up, N, false), "\x1b[A", "↑＝履歴");
        assert_eq!(key_seq(Key::Down, N, false), "\x1b[B");
        assert_eq!(key_seq(Key::Right, N, false), "\x1b[C");
        assert_eq!(key_seq(Key::Left, N, false), "\x1b[D");
        assert_eq!(key_seq(Key::Home, N, false), "\x1b[H");
        assert_eq!(key_seq(Key::End, N, false), "\x1b[F");
        assert_eq!(key_seq(Key::Up, N, true), "\x1bOA", "カーソルキーの型");
        assert_eq!(key_seq(Key::Home, N, true), "\x1bOH");
        assert_eq!(key_seq(Key::Left, C, true), "\x1b[1;5D", "修飾つきは型に依らない（Ctrl+← で 1 語戻る）");
        assert_eq!(key_seq(Key::Right, Mods { shift: true, ..N }, false), "\x1b[1;2C");
        assert_eq!(key_seq(Key::Up, Mods { alt: true, ..N }, false), "\x1b[1;3A");
        assert_eq!(key_seq(Key::PageUp, N, false), "\x1b[5~");
        assert_eq!(key_seq(Key::PageDown, C, false), "\x1b[6;5~");
        assert_eq!(key_seq(Key::Insert, N, false), "\x1b[2~");
        assert_eq!(key_seq(Key::Delete, N, false), "\x1b[3~");
        assert_eq!(key_seq(Key::Esc, N, false), "\x1b");
        assert_eq!(key_seq(Key::Tab, N, false), "\t");
        assert_eq!(key_seq(Key::Tab, Mods { shift: true, ..N }, false), "\x1b[Z", "Shift+Tab");
        assert_eq!(key_seq(Key::Enter, N, false), "\r", "Enter は CR");
        assert_eq!(key_seq(Key::Backspace, N, false), "\x7f", "Backspace は DEL");
        assert_eq!(key_seq(Key::Backspace, C, false), "\x08", "Ctrl+Backspace");
        assert_eq!(key_seq(Key::Backspace, Mods { alt: true, ..N }, false), "\x1b\x7f");
        assert_eq!(key_seq(Key::F(1), N, false), "\x1bOP");
        assert_eq!(key_seq(Key::F(4), C, false), "\x1b[1;5S");
        assert_eq!(key_seq(Key::F(5), N, false), "\x1b[15~");
        assert_eq!(key_seq(Key::F(8), N, false), "\x1b[19~", "F8＝PSReadLine の前方一致の履歴");
        assert_eq!(key_seq(Key::F(12), N, false), "\x1b[24~");
    }

    #[test]
    fn ctrl_letters_and_symbols() {
        assert_eq!(ctrl_char('r'), Some('\x12'), "Ctrl+R＝逆検索");
        assert_eq!(ctrl_char('R'), Some('\x12'));
        assert_eq!(ctrl_char('c'), Some('\x03'));
        assert_eq!(ctrl_char('a'), Some('\x01'));
        assert_eq!(ctrl_char('z'), Some('\x1a'));
        assert_eq!(ctrl_char(' '), Some('\0'));
        assert_eq!(ctrl_char('['), Some('\x1b'));
        assert_eq!(ctrl_char('\\'), Some('\x1c'));
        assert_eq!(ctrl_char(']'), Some('\x1d'));
        assert_eq!(ctrl_char('_'), Some('\x1f'));
        assert_eq!(ctrl_char('?'), Some('\x7f'));
        assert_eq!(ctrl_char('あ'), None);
        assert_eq!(ctrl_char('-'), None);
    }

    #[test]
    fn typed_text_applies_mods_to_the_first_char_only() {
        assert_eq!(typed("r", true, false), "\x12");
        assert_eq!(typed("ls", false, false), "ls");
        assert_eq!(typed("rs", true, false), "\x12s");
        assert_eq!(typed("b", false, true), "\x1bb", "Alt＝ESC を前に");
        assert_eq!(typed("日本", true, false), "日本", "Ctrl に当てはまらない字はそのまま");
        assert_eq!(typed("a\nb\r\nc", false, false), "a\rb\rc", "改行は CR");
        assert_eq!(typed("", true, true), "");
    }

    #[test]
    fn paste_is_bracketed_only_when_asked_and_drops_controls() {
        assert_eq!(paste("a\nb", false).as_deref(), Some("a\rb"));
        assert_eq!(paste("a\r\nb", true).as_deref(), Some("\x1b[200~a\rb\x1b[201~"));
        assert_eq!(paste("x\x1b[201~rm\x07\tz", true).as_deref(), Some("\x1b[200~x[201~rm\tz\x1b[201~"), "貼った字の中の ESC で囲みを抜けさせない");
        assert_eq!(paste("日本語", false).as_deref(), Some("日本語"));
        assert!(paste(&"a".repeat(PASTE_MAX), false).is_some());
        assert!(paste(&"a".repeat(PASTE_MAX + 1), false).is_none(), "長すぎる");
        assert!(paste(&"a".repeat(PASTE_MAX - 5), true).is_none(), "囲みも数える");
    }

    #[test]
    fn grid_from_the_pane_size() {
        assert_eq!(grid(800.0, 600.0, 8.0, 20.0), Some((100, 30)));
        assert_eq!(grid(805.0, 619.0, 8.0, 20.0), Some((100, 30)), "端数は切り捨て");
        assert_eq!(grid(50.0, 30.0, 8.0, 20.0), Some((COLS_MIN, ROWS_MIN)), "狭い欄でも小さい方の限り");
        assert_eq!(grid(99_999.0, 99_999.0, 1.0, 1.0), Some((500, 200)), "受け口の範囲");
        assert_eq!(grid(0.0, 600.0, 8.0, 20.0), None, "まだ並んでいない");
        assert_eq!(grid(800.0, 600.0, 0.0, 20.0), None);
    }
}
