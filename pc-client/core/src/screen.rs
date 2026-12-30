//! ターミナルの出力（サーバーの `tout`＝ConPTY が送る VT の印つきの生のバイト列）を画面の字にする小さな端末の写し。入出力なし。
//!
//! スマホの `core/Term.Screen`（android-remote）と同じ考え: カーソルの移動・消去・改行と、色（SGR＝`ESC[…m`）を解く。
//! 行は列の数で折り返す。全角の字は 2 列。上へ流れた行は `KEEP_LINES` まで残す。中身はメモリだけ（ファイル・記録に残さない）。
//!
//! 色（→ PowerShell の色を出す・背景と文字の色の組を選ぶ）: 字ごとに文字色・背景色・太字・反転を持つ。
//! 16 色（30〜37・90〜97・40〜47・100〜107）・256 色（38;5;n）・フルカラー（38;2;r;g;b）・既定の色（39・49）・元に戻す（0）。
//! 消す印（K・J・X）は今の背景色で消す（ConPTY は背景色を付けてから消す）。色は `styled` で同じ色の続き（`Span`）にして渡し、
//! 実の色（RGB）は選んだ組（`Theme`）で決める＝組を替えても写しは作り直さない。
//!
//! 直接入力: カーソルの所を反転で描く（`styled_cursor`・`ESC[?25l` の間は描かない）・
//! 相手が頼んだ型（`ESC[?2004h` 貼り付けの型・`ESC[?1h` カーソルキーの型）を `modes` で渡す。カーソルだけ動いた時も `take_changed` が立つ。

/// 画面に残す行（上へ流れた分も含む）。
pub const KEEP_LINES: usize = 2000;

/// 全角の 2 列目の印（字には出さない）。
const WIDE_TAIL: char = '\0';

/// 色（既定・16 色と 256 色の番号・フルカラー）。実の色は `Theme::rgb` で決める。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Color {
    /// 既定（選んだ組の文字色・背景色）。
    #[default]
    Default,
    /// 番号（0〜15＝16 色・16〜255＝256 色）。
    Idx(u8),
    /// フルカラー。
    Rgb(u8, u8, u8),
}

/// 字の色と飾り。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Attr {
    pub fg: Color,
    pub bg: Color,
    /// 太字（16 色の 0〜7 は明るい方の色で出す）。
    pub bold: bool,
    /// 反転（文字色と背景色を入れ替える・oh-my-posh の区切り）。
    pub reverse: bool,
}

impl Attr {
    /// 背景が見える（既定の背景でない）か。行の後ろの空白を落とすかの見分け。
    fn shows_bg(&self) -> bool {
        self.bg != Color::Default || self.reverse
    }
}

/// 1 マス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Cell {
    ch: char,
    a: Attr,
}

const BLANK: Cell = Cell { ch: ' ', a: Attr { fg: Color::Default, bg: Color::Default, bold: false, reverse: false } };

/// 同じ色の続き（`Screen::styled` の字の中の長さ＝バイトの数）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Span {
    pub len: usize,
    pub attr: Attr,
}

/// 背景と文字の色の組（設定で選ぶ・端末ごとに覚える）。16 色の色合いも組に合わせる（暗い組＝暗い背景用・明るい組＝白い背景用）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Theme {
    /// 設定に書く鍵。
    pub key: &'static str,
    /// 設定画面の選択肢の字。
    pub label: &'static str,
    pub bg: [u8; 3],
    pub fg: [u8; 3],
    /// 16 色（0〜7 普通・8〜15 明るい）。
    pub palette: [[u8; 3]; 16],
}

/// 暗い背景用の 16 色（Windows Terminal の既定＝Campbell と同じ）。
const DARK_16: [[u8; 3]; 16] = [
    [12, 12, 12], [197, 15, 31], [19, 161, 14], [193, 156, 0], [0, 55, 218], [136, 23, 152], [58, 150, 221], [204, 204, 204],
    [118, 118, 118], [231, 72, 86], [22, 198, 12], [249, 241, 165], [59, 120, 255], [180, 0, 158], [97, 214, 214], [242, 242, 242],
];
/// 白い背景用の 16 色（白・黄・水色を暗くして読めるように）。
const LIGHT_16: [[u8; 3]; 16] = [
    [12, 12, 12], [197, 15, 31], [16, 124, 16], [138, 109, 0], [0, 55, 218], [136, 23, 152], [14, 120, 138], [90, 90, 90],
    [118, 118, 118], [209, 52, 56], [19, 140, 14], [157, 123, 0], [59, 120, 255], [180, 0, 158], [0, 138, 138], [60, 60, 60],
];
/// Solarized Dark の 16 色。
const SOLARIZED_16: [[u8; 3]; 16] = [
    [7, 54, 66], [220, 50, 47], [133, 153, 0], [181, 137, 0], [38, 139, 210], [211, 54, 130], [42, 161, 152], [238, 232, 213],
    [0, 43, 54], [203, 75, 22], [88, 110, 117], [101, 123, 131], [131, 148, 150], [108, 113, 196], [147, 161, 161], [253, 246, 227],
];

/// 選べる組（先頭が既定＝黒い背景に薄いグレーの字・PC のターミナルと同じ）。スマホの `Term.THEMES` と同じ並び・鍵・色。
pub const THEMES: [Theme; 6] = [
    Theme { key: "default", label: "黒・グレー", bg: [12, 12, 12], fg: [204, 204, 204], palette: DARK_16 },
    Theme { key: "white", label: "黒・白", bg: [0, 0, 0], fg: [255, 255, 255], palette: DARK_16 },
    Theme { key: "green", label: "黒・緑", bg: [0, 0, 0], fg: [51, 255, 102], palette: DARK_16 },
    Theme { key: "amber", label: "黒・アンバー", bg: [0, 0, 0], fg: [255, 176, 0], palette: DARK_16 },
    Theme { key: "light", label: "白・黒", bg: [255, 255, 255], fg: [12, 12, 12], palette: LIGHT_16 },
    Theme { key: "solarized", label: "Solarized", bg: [0, 43, 54], fg: [131, 148, 150], palette: SOLARIZED_16 },
];

/// 鍵から組（知らない鍵は既定）。
pub fn theme(key: &str) -> &'static Theme {
    THEMES.iter().find(|t| t.key == key).unwrap_or(&THEMES[0])
}

impl Theme {
    /// 番号の色（0〜15 は組の 16 色・16〜231 は 6×6×6 の色・232〜255 はグレー）。
    fn idx(&self, i: u8) -> [u8; 3] {
        match i {
            0..=15 => self.palette[i as usize],
            16..=231 => {
                let n = i - 16;
                let lv = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
                [lv(n / 36), lv(n / 6 % 6), lv(n % 6)]
            }
            _ => {
                let g = 8 + (i - 232) * 10;
                [g, g, g]
            }
        }
    }

    /// 字の色と飾りの実の色＝（文字色, 背景色）。背景色が None は組の背景のまま（塗らない）。
    pub fn rgb(&self, a: Attr) -> ([u8; 3], Option<[u8; 3]>) {
        let mut fg = match a.fg {
            Color::Default => self.fg,
            Color::Idx(i) if a.bold && i < 8 => self.idx(i + 8),
            Color::Idx(i) => self.idx(i),
            Color::Rgb(r, g, b) => [r, g, b],
        };
        let mut bg = match a.bg {
            Color::Default => None,
            Color::Idx(i) => Some(self.idx(i)),
            Color::Rgb(r, g, b) => Some([r, g, b]),
        };
        if a.reverse {
            let f = fg;
            fg = bg.unwrap_or(self.bg);
            bg = Some(f);
        }
        (fg, bg)
    }

    /// 薄い字（最初の表示を待つ間の案内）の色＝文字色と背景色の中ほど。
    pub fn faint(&self) -> [u8; 3] {
        let m = |i: usize| ((self.fg[i] as u16 + self.bg[i] as u16) / 2) as u8;
        [m(0), m(1), m(2)]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Esc {
    /// 普通。
    None,
    /// ESC の後。
    Esc,
    /// CSI（ESC [）の中。
    Csi,
    /// OSC（ESC ]）の中。
    Osc,
    /// OSC の中で ESC の後（ESC \ で終わる）。
    OscEsc,
    /// ESC の後の 1 字を捨てる（ESC ( 等の字の組の選び）。
    Skip,
}

/// 端末の写し。
#[derive(Clone, Debug)]
pub struct Screen {
    cols: usize,
    rows: usize,
    /// 全部の行（最後の `rows` 行が今の画面）。
    lines: Vec<Vec<Cell>>,
    /// 今の色と飾り（次に置く字に付く）。
    pen: Attr,
    /// 今の画面の 1 行目が `lines` の何番目か。
    top: usize,
    /// 画面の中のカーソル。
    r: usize,
    c: usize,
    /// 行の境で切れた UTF-8 の字の頭。
    pend: Vec<u8>,
    esc: Esc,
    csi: String,
    /// 右の端に字を置いた後（次の字で折り返す）。
    wrap_next: bool,
    /// 字（`text` の中身）かカーソルが変わったかもしれない（`take_changed` で取って倒す＝変わった時だけ描き直す）。
    changed: bool,
    /// カーソルを出す（相手の `ESC[?25h/l`）。
    cursor_on: bool,
    /// 相手が頼んだ型（貼り付けの型・カーソルキーの型）。
    modes: Modes,
}

/// 相手が頼んだ型。打つ側（キー・貼り付け）が見る。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modes {
    /// 貼り付けの型（`ESC[?2004h`）＝貼る字を `ESC[200~ … ESC[201~` で囲む。
    pub bracketed_paste: bool,
    /// カーソルキーの型（`ESC[?1h`）＝矢印を `ESC O x` で送る。
    pub app_cursor: bool,
}

/// 全角（2 列）の字か（東アジアの幅の広い字のおおよそ）。
fn wide(cp: u32) -> bool {
    cp >= 0x1100
        && (cp <= 0x115F
            || (0x2E80..=0xA4CF).contains(&cp) && cp != 0x303F
            || (0xAC00..=0xD7A3).contains(&cp)
            || (0xF900..=0xFAFF).contains(&cp)
            || (0xFE30..=0xFE4F).contains(&cp)
            || (0xFF00..=0xFF60).contains(&cp)
            || (0xFFE0..=0xFFE6).contains(&cp)
            || (0x1F300..=0x1FAFF).contains(&cp)
            || (0x20000..=0x3FFFD).contains(&cp))
}

/// 私用の字（U+E000〜F8FF・面 15〜16）か。PowerShell の見た目の拡張（oh-my-posh 等）が出す Nerd Font のアイコン・Powerline の区切り。
fn private_use(cp: u32) -> bool {
    (0xE000..=0xF8FF).contains(&cp) || cp >= 0xF0000
}

impl Screen {
    /// 列 1〜500・行 1〜200 に収める。
    pub fn new(cols: u16, rows: u16) -> Screen {
        let cols = cols.clamp(1, crate::proto::TTY_COLS_MAX) as usize;
        let rows = rows.clamp(1, crate::proto::TTY_ROWS_MAX) as usize;
        Screen {
            cols,
            rows,
            lines: vec![Vec::new()],
            pen: Attr::default(),
            top: 0,
            r: 0,
            c: 0,
            pend: Vec::new(),
            esc: Esc::None,
            csi: String::new(),
            wrap_next: false,
            changed: false,
            cursor_on: true,
            modes: Modes::default(),
        }
    }

    /// 相手が頼んだ型（貼り付けの型・カーソルキーの型）。
    pub fn modes(&self) -> Modes {
        self.modes
    }

    /// カーソルを出すか（相手の `ESC[?25h/l`）。
    pub fn cursor_shown(&self) -> bool {
        self.cursor_on
    }

    /// 見える字（空白でない字・背景色の見える所）が 1 つでもあるか。無い間は画面が「接続中…」を出す（カーソルも描かない）。
    pub fn has_text(&self) -> bool {
        self.lines.iter().any(|l| l.iter().any(|c| c.ch != ' ' && c.ch != WIDE_TAIL || c.a.shows_bg()))
    }

    pub fn cols(&self) -> usize {
        self.cols
    }

    pub fn rows(&self) -> usize {
        self.rows
    }

    /// 前に取ってから字が変わったか（取ると倒す）。色を替えるだけ・カーソルだけの出力では立たない（その色の字を置いた時に立つ）。
    pub fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    /// 列・行を替える（ウィンドウの大きさが変わった・`tsize` と合わせる）。今ある行はそのまま（次の出力から新しい幅で折り返す）。
    pub fn resize(&mut self, cols: u16, rows: u16) {
        let cols = cols.clamp(1, crate::proto::TTY_COLS_MAX) as usize;
        let rows = rows.clamp(1, crate::proto::TTY_ROWS_MAX) as usize;
        if (cols, rows) == (self.cols, self.rows) {
            return;
        }
        // 今の画面の下の端を保つ（行が減れば上へ流す）
        let abs = self.top + self.r;
        self.cols = cols;
        self.rows = rows;
        if self.r >= rows {
            self.top = abs + 1 - rows;
            self.r = rows - 1;
        }
        self.c = self.c.min(cols - 1);
        self.wrap_next = false;
        self.changed = true;
    }

    fn line(&mut self, row: usize) -> &mut Vec<Cell> {
        let i = self.top + row;
        while self.lines.len() <= i {
            self.lines.push(Vec::new());
        }
        &mut self.lines[i]
    }

    fn down(&mut self) {
        if self.r < self.rows - 1 {
            self.r += 1;
        } else {
            self.top += 1;
            let r = self.r;
            self.line(r);
        }
        if self.lines.len() > KEEP_LINES + self.rows {
            let drop = (self.lines.len() - KEEP_LINES - self.rows).min(self.top);
            self.lines.drain(..drop);
            self.top -= drop;
            self.changed |= drop > 0;
        }
    }

    /// 行の c 列目に字を置く（行は列の数だけ空白で埋めて持つ・全角の 2 列目は `WIDE_TAIL`）。
    fn put(&mut self, ch: char) {
        // スマホと同じ（PC の本物の ConPTY の出力で確かめた）:
        // 私用の字は PC 版の字の組（Consolas・BIZ UD）にも無く □ に化ける＝空白にする（列は 1 つのまま＝ConPTY の位置と合う）
        let ch = if private_use(ch as u32) { ' ' } else { ch };
        let w = if wide(ch as u32) { 2 } else { 1 };
        if self.wrap_next || self.c + w > self.cols {
            self.c = 0;
            self.wrap_next = false;
            self.down();
        }
        let (r, c, a) = (self.r, self.c, self.pen);
        let ln = self.line(r);
        if ln.len() < c + w {
            ln.resize(c + w, BLANK);
        }
        // 全角の字の片方だけへ書く時は、残る片方を空白にする（半分の字が残って列がずれない・色はそのマスの物のまま）
        if c > 0 && ln[c].ch == WIDE_TAIL {
            ln[c - 1].ch = ' ';
        }
        if c + w < ln.len() && ln[c + w].ch == WIDE_TAIL {
            ln[c + w].ch = ' ';
        }
        // 私用の字を空白にしても、色（oh-my-posh の区切りの背景色）は残す
        ln[c] = Cell { ch, a };
        if w == 2 {
            ln[c + 1] = Cell { ch: WIDE_TAIL, a };
        }
        self.changed = true;
        self.c += w;
        if self.c >= self.cols {
            self.c = self.cols - 1;
            self.wrap_next = true;
        }
    }

    /// 消した所のマス（今の背景色を持つ空白＝背景色で消す）。
    fn blank(&self) -> Cell {
        Cell { ch: ' ', a: Attr { bg: self.pen.bg, ..Attr::default() } }
    }

    /// 行の from 列から終わりまでを消す（既定の背景なら行を縮める・色付きなら右の端まで背景色の空白で埋める）。
    fn erase_from(&mut self, row: usize, from: usize) {
        let (b, cols) = (self.blank(), self.cols);
        let ln = self.line(row);
        ln.truncate(from);
        if b != BLANK {
            ln.resize(from, BLANK); // from まで既定の空白で埋めてから
            ln.resize(cols.max(from), b);
        }
    }

    fn erase_line(&mut self, mode: u32) {
        self.changed = true;
        let (r, c, b) = (self.r, self.c, self.blank());
        match mode {
            0 => self.erase_from(r, c),
            1 => {
                let ln = self.line(r);
                if b != BLANK && ln.len() < c + 1 {
                    ln.resize(c + 1, BLANK);
                }
                for x in ln.iter_mut().take(c + 1) {
                    *x = b;
                }
            }
            _ => self.erase_from(r, 0),
        }
    }

    /// 色（SGR・`ESC[…m`）。引数が無い・0 は元に戻す。38・48 は `;5;n`（256 色）・`;2;r;g;b`（フルカラー）と、`:` で区切った形も読む。
    fn sgr(&mut self, s: &str) {
        let mut ps = s.split(';').peekable();
        let num = |x: &str| if x.is_empty() { Some(0) } else { x.parse::<u32>().ok() };
        let pen = &mut self.pen;
        while let Some(p) = ps.next() {
            if p.contains(':') {
                // 38:5:n・38:2::r:g:b・38:2:r:g:b（ほかの : の形は読み捨てる）
                let v: Vec<u32> = p.split(':').map(|x| num(x).unwrap_or(0)).collect();
                if let (Some(&k @ (38 | 48)), Some(&how)) = (v.first(), v.get(1)) {
                    let col = match how {
                        5 => v.get(2).filter(|n| **n <= 255).map(|n| Color::Idx(*n as u8)),
                        2 if v.len() >= 5 => {
                            let t = &v[v.len() - 3..];
                            t.iter().all(|x| *x <= 255).then(|| Color::Rgb(t[0] as u8, t[1] as u8, t[2] as u8))
                        }
                        _ => None,
                    };
                    if let Some(col) = col {
                        if k == 38 { pen.fg = col } else { pen.bg = col }
                    }
                }
                continue;
            }
            let Some(n) = num(p) else { continue };
            match n {
                0 => *pen = Attr::default(),
                1 => pen.bold = true,
                22 => pen.bold = false,
                7 => pen.reverse = true,
                27 => pen.reverse = false,
                30..=37 => pen.fg = Color::Idx((n - 30) as u8),
                90..=97 => pen.fg = Color::Idx((n - 90 + 8) as u8),
                39 => pen.fg = Color::Default,
                40..=47 => pen.bg = Color::Idx((n - 40) as u8),
                100..=107 => pen.bg = Color::Idx((n - 100 + 8) as u8),
                49 => pen.bg = Color::Default,
                38 | 48 => {
                    let mut next = || ps.next().and_then(num);
                    let col = match next() {
                        Some(5) => next().filter(|n| *n <= 255).map(|n| Color::Idx(n as u8)),
                        Some(2) => match (next(), next(), next()) {
                            (Some(r), Some(g), Some(b)) if r <= 255 && g <= 255 && b <= 255 => Some(Color::Rgb(r as u8, g as u8, b as u8)),
                            _ => None,
                        },
                        _ => None,
                    };
                    if let Some(col) = col {
                        if n == 38 { pen.fg = col } else { pen.bg = col }
                    }
                }
                _ => {} // 下線・斜体・点滅等は読み捨てる
            }
        }
    }

    fn do_csi(&mut self, f: char) {
        let s = std::mem::take(&mut self.csi);
        if let Some(q) = s.strip_prefix('?').filter(|_| matches!(f, 'h' | 'l')) {
            // カーソルを出す（25）・貼り付けの型（2004）・カーソルキーの型（1）だけ読む
            let on = f == 'h';
            for n in q.split(';').filter_map(|x| x.parse::<u32>().ok()) {
                match n {
                    25 => self.cursor_on = on,
                    2004 => self.modes.bracketed_paste = on,
                    1 => self.modes.app_cursor = on,
                    _ => {}
                }
            }
            return;
        }
        if s.starts_with(['?', '>', '=']) {
            return; // ほかの型の切り替えは読み捨てる
        }
        let p: Vec<&str> = s.split(';').collect();
        let arg = |i: usize, def: u32| p.get(i).filter(|x| !x.is_empty()).and_then(|x| x.parse::<u32>().ok()).unwrap_or(def);
        let n1 = arg(0, 1).max(1) as usize;
        let (rows, cols) = (self.rows, self.cols);
        // 折り返し待ち（右の端に字を置いた後）を下ろすのは、カーソルを動かす・消す印だけ。色（m）では下ろさない
        // （下ろすと次の字が右の端の字を上書きする＝本物の出力で「(60%)」が「(60)」に欠けた）
        if "ABCDEFGHJKPXdf@".contains(f) {
            self.wrap_next = false;
        }
        if matches!(f, 'J' | 'X' | 'P' | '@') {
            self.changed = true; // 字を消す・ずらす（K は erase_line で立てる）
        }
        match f {
            'A' => self.r = self.r.saturating_sub(n1),
            'B' => self.r = (self.r + n1).min(rows - 1),
            'C' => self.c = (self.c + n1).min(cols - 1),
            'D' => self.c = self.c.saturating_sub(n1),
            'E' => {
                self.r = (self.r + n1).min(rows - 1);
                self.c = 0;
            }
            'F' => {
                self.r = self.r.saturating_sub(n1);
                self.c = 0;
            }
            'G' => self.c = (n1 - 1).min(cols - 1),
            'd' => self.r = (n1 - 1).min(rows - 1),
            'H' | 'f' => {
                self.r = (arg(0, 1).max(1) as usize - 1).min(rows - 1);
                self.c = (arg(1, 1).max(1) as usize - 1).min(cols - 1);
            }
            'K' => self.erase_line(arg(0, 0)),
            'J' => match arg(0, 0) {
                0 => {
                    self.erase_line(0);
                    for i in self.r + 1..rows {
                        self.erase_from(i, 0);
                    }
                }
                1 => {
                    for i in 0..self.r {
                        self.erase_from(i, 0);
                    }
                    self.erase_line(1);
                }
                // 2・3＝画面を消す（上へ流れた分は残す＝今の画面だけ空にする）
                _ => {
                    for i in 0..rows {
                        self.erase_from(i, 0);
                    }
                }
            },
            'X' => {
                let (r, c, b) = (self.r, self.c, self.blank());
                let ln = self.line(r);
                if b != BLANK && ln.len() < (c + n1).min(cols) {
                    ln.resize((c + n1).min(cols), BLANK);
                }
                for x in ln.iter_mut().skip(c).take(n1) {
                    *x = b;
                }
            }
            'P' => {
                let (r, c) = (self.r, self.c);
                let ln = self.line(r);
                if c < ln.len() {
                    let end = (c + n1).min(ln.len());
                    ln.drain(c..end);
                }
            }
            '@' => {
                let (r, c, b) = (self.r, self.c, self.blank());
                let ln = self.line(r);
                if ln.len() < c {
                    ln.resize(c, BLANK);
                }
                for _ in 0..n1.min(cols) {
                    ln.insert(c, b);
                }
                ln.truncate(cols);
            }
            'm' => self.sgr(&s),
            _ => {} // そのほかは捨てる
        }
    }

    fn ch(&mut self, ch: char) {
        match self.esc {
            Esc::Esc => {
                self.esc = match ch {
                    '[' => Esc::Csi,
                    ']' => Esc::Osc,
                    '(' | ')' | '#' => Esc::Skip,
                    _ => Esc::None,
                };
                self.csi.clear();
                return;
            }
            Esc::Skip => {
                self.esc = Esc::None;
                return;
            }
            Esc::Csi => {
                if ('\u{40}'..='\u{7e}').contains(&ch) {
                    self.esc = Esc::None;
                    self.do_csi(ch);
                } else if self.csi.len() < 64 {
                    self.csi.push(ch);
                } else {
                    self.esc = Esc::None;
                }
                return;
            }
            // OSC（ウィンドウの題など）は BEL か ESC \ まで捨てる
            Esc::Osc | Esc::OscEsc => {
                self.esc = if ch == '\u{7}' || self.esc == Esc::OscEsc && ch == '\\' {
                    Esc::None
                } else if ch == '\u{1b}' {
                    Esc::OscEsc
                } else {
                    Esc::Osc
                };
                return;
            }
            Esc::None => {}
        }
        match ch {
            '\u{1b}' => self.esc = Esc::Esc,
            '\r' => {
                self.c = 0;
                self.wrap_next = false;
            }
            '\n' => {
                self.wrap_next = false;
                self.down();
            }
            '\u{8}' => {
                self.c = self.c.saturating_sub(1);
                self.wrap_next = false;
            }
            '\t' => self.c = ((self.c / 8 + 1) * 8).min(self.cols - 1),
            '\u{7}' => {}
            c if (c as u32) < 0x20 || c == '\u{7f}' || ('\u{80}'..='\u{9f}').contains(&c) => {}
            c => self.put(c),
        }
    }

    /// 出力のバイト列を足す（UTF-8 の字が行の境で切れていても、次の分とつないで読む・壊れたバイトは捨てる）。
    pub fn feed(&mut self, data: &[u8]) {
        // カーソルだけ動いた（← → で行を直す）時も描き直す（カーソルを描くため）
        let before = (self.top + self.r, self.c, self.cursor_on);
        self.feed_bytes(data);
        self.changed |= before != (self.top + self.r, self.c, self.cursor_on);
    }

    fn feed_bytes(&mut self, data: &[u8]) {
        let mut i = 0;
        while i < data.len() {
            let b = data[i];
            if self.pend.is_empty() {
                if b < 0x80 {
                    self.ch(b as char);
                    i += 1;
                    continue;
                }
                if !(0xC0..0xF8).contains(&b) {
                    i += 1; // 頭でないバイト・使わない形＝捨てる
                    continue;
                }
                self.pend.push(b);
                i += 1;
                continue;
            }
            if b & 0xC0 != 0x80 {
                self.pend.clear(); // 途中で頭のバイト＝前の分は捨てて、このバイトから読み直す
                continue;
            }
            self.pend.push(b);
            i += 1;
            let need = match self.pend[0] {
                x if x & 0xE0 == 0xC0 => 2,
                x if x & 0xF0 == 0xE0 => 3,
                _ => 4,
            };
            if self.pend.len() == need {
                let got = std::str::from_utf8(&self.pend).ok().and_then(|s| s.chars().next());
                self.pend.clear();
                if let Some(c) = got {
                    self.ch(c);
                }
            }
        }
    }

    /// 画面の字（上へ流れた分も含む・行の後ろの空白と、最後の空の行は落とす）。
    pub fn text(&self) -> String {
        let row = |l: &Vec<Cell>| -> String {
            let s: String = l.iter().map(|c| c.ch).filter(|c| *c != WIDE_TAIL).collect();
            s.trim_end_matches(' ').to_owned()
        };
        let mut last = self.lines.len().saturating_sub(1);
        while last > 0 && row(&self.lines[last]).trim().is_empty() {
            last -= 1;
        }
        let mut out = String::new();
        for (i, l) in self.lines.iter().take(last + 1).enumerate() {
            if i > 0 {
                out.push('\n');
            }
            out.push_str(&row(l));
        }
        out
    }

    /// 色つきの画面の字＝（字, 同じ色の続き）。続きの長さを足すと字のバイトの数。
    /// `text` と同じく行の後ろの空白と最後の空の行は落とすが、背景色の見える空白（oh-my-posh の帯・背景色で消した所）は残す。
    pub fn styled(&self) -> (String, Vec<Span>) {
        self.styled_with(false)
    }

    /// `styled` にカーソルを反転で描いた物（相手が `ESC[?25l` で隠している間は描かない）。
    /// カーソルが行の終わりより先・最後の字のある行より下でも、そこまで空白・空の行を足して描く（全角の右半分にいる時は字ごと反転）。
    pub fn styled_cursor(&self) -> (String, Vec<Span>) {
        self.styled_with(true)
    }

    fn styled_with(&self, cursor: bool) -> (String, Vec<Span>) {
        let keep = |l: &[Cell]| l.iter().rposition(|c| c.ch != ' ' && c.ch != WIDE_TAIL || c.a.shows_bg()).map_or(0, |i| i + 1);
        let mut last = self.lines.len().saturating_sub(1);
        while last > 0 && keep(&self.lines[last]) == 0 {
            last -= 1;
        }
        let ci = (cursor && self.cursor_on).then_some(self.top + self.r);
        if let Some(ci) = ci {
            last = last.max(ci);
        }
        fn add(spans: &mut Vec<Span>, len: usize, attr: Attr) {
            match spans.last_mut() {
                Some(s) if s.attr == attr => s.len += len,
                _ => spans.push(Span { len, attr }),
            }
        }
        let mut out = String::new();
        let mut spans: Vec<Span> = Vec::new();
        let empty: Vec<Cell> = Vec::new();
        for i in 0..=last {
            let l = self.lines.get(i).unwrap_or(&empty);
            if i > 0 {
                out.push('\n');
                // 改行は前の続きに入れる（背景の見える続きの時だけ既定の色＝改行に背景色を塗らない）
                let a = spans.last().filter(|s| !s.attr.shows_bg()).map_or(Attr::default(), |s| s.attr);
                add(&mut spans, 1, a);
            }
            let mut end = keep(l);
            let mut cc = None;
            if ci == Some(i) {
                let c = if self.c > 0 && l.get(self.c).is_some_and(|x| x.ch == WIDE_TAIL) { self.c - 1 } else { self.c };
                end = end.max(c + 1);
                cc = Some(c);
            }
            for k in 0..end {
                let mut c = l.get(k).copied().unwrap_or(BLANK);
                if c.ch == WIDE_TAIL {
                    continue;
                }
                if cc == Some(k) {
                    c.a.reverse = !c.a.reverse;
                }
                out.push(c.ch);
                add(&mut spans, c.ch.len_utf8(), c.a);
            }
        }
        (out, spans)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fed(cols: u16, rows: u16, s: &[u8]) -> Screen {
        let mut sc = Screen::new(cols, rows);
        sc.feed(s);
        sc
    }

    #[test]
    fn plain_lines_and_colors_dropped() {
        let sc = fed(80, 24, b"PS C:\\> \x1b[32mWrite-Output\x1b[0m hi\r\nhi\r\n");
        assert_eq!(sc.text(), "PS C:\\> Write-Output hi\nhi");
    }

    #[test]
    fn cursor_moves_and_erase() {
        // 2 行目へ移って書く・行の残りを消す・画面を消す
        let sc = fed(20, 5, b"abc\x1b[2;3Hxy\x1b[1;2H\x1b[K");
        assert_eq!(sc.text(), "a\n  xy");
        let sc = fed(20, 5, b"one\r\ntwo\x1b[2J\x1b[Hz");
        assert_eq!(sc.text(), "z");
    }

    #[test]
    fn wraps_at_cols_and_wide_chars_take_two() {
        let sc = fed(4, 5, b"abcdef");
        assert_eq!(sc.text(), "abcd\nef");
        let sc = fed(5, 5, "日本語".as_bytes());
        assert_eq!(sc.text(), "日本\n語", "全角は 2 列＝5 列に 2 字");
    }

    #[test]
    fn utf8_split_across_feeds_and_broken_bytes() {
        let all = "あい".as_bytes();
        let mut sc = Screen::new(80, 24);
        sc.feed(&all[..2]);
        sc.feed(&all[2..4]);
        sc.feed(&all[4..]);
        assert_eq!(sc.text(), "あい", "行の境で切れた字をつなぐ");
        let sc = fed(80, 24, &[b'a', 0xE3, b'b', 0x80, b'c']);
        assert_eq!(sc.text(), "abc", "壊れたバイトは捨てる");
    }

    #[test]
    fn osc_title_and_modes_ignored() {
        let sc = fed(80, 24, b"\x1b]0;title\x07\x1b[?25lA\x1b]2;t\x1b\\B\x1b(BC");
        assert_eq!(sc.text(), "ABC");
    }

    #[test]
    fn scrollback_kept_up_to_limit() {
        let mut sc = Screen::new(10, 3);
        for i in 0..(KEEP_LINES + 50) {
            sc.feed(format!("{i}\r\n").as_bytes());
        }
        let t = sc.text();
        let n = t.lines().count();
        assert!(n <= KEEP_LINES + 3, "残す行は上限まで（{n}）");
        assert!(t.ends_with(&format!("{}", KEEP_LINES + 49)));
        assert!(!t.starts_with("0\n"), "古い行から捨てる");
    }

    #[test]
    fn changed_only_when_the_text_may_change() {
        let mut sc = Screen::new(20, 3);
        assert!(!sc.take_changed(), "まだ何も無い");
        sc.feed(b"\x1b[32m\x1b[0m\x1b]0;t\x07\x1b[?2004h");
        assert!(!sc.take_changed(), "色・題・型だけ＝字もカーソルも変わらない");
        sc.feed(b"\x1b[2;3H");
        assert!(sc.take_changed(), "カーソルが動いた（直接入力の ← → で描き直す）");
        sc.feed(b"\x1b[?25l");
        assert!(sc.take_changed(), "カーソルを隠した");
        sc.feed(b"\x1b[2;3H");
        assert!(!sc.take_changed(), "同じ所へ動いた＝変わらない");
        sc.feed(b"a");
        assert!(sc.take_changed());
        assert!(!sc.take_changed(), "取ると倒れる");
        sc.feed(b"\x1b[K");
        assert!(sc.take_changed(), "消去");
        sc.feed(b"\x1b[2J");
        assert!(sc.take_changed(), "画面を消す");
        sc.resize(30, 3);
        assert!(sc.take_changed(), "大きさを替えた");
        sc.resize(30, 3);
        assert!(!sc.take_changed(), "同じ大きさ＝何もしない");
    }

    #[test]
    fn resize_wraps_new_output_at_the_new_width_and_keeps_the_bottom() {
        let mut sc = Screen::new(10, 5);
        sc.feed(b"1\r\n2\r\n3\r\n4\r\n5");
        sc.resize(4, 2);
        assert_eq!((sc.cols(), sc.rows()), (4, 2));
        sc.feed(b"\r\nabcdef");
        assert_eq!(sc.text(), "1\n2\n3\n4\n5\nabcd\nef", "今ある行は残し、次の出力から新しい幅");
        sc.resize(600, 0);
        assert_eq!((sc.cols(), sc.rows()), (crate::proto::TTY_COLS_MAX as usize, 1), "範囲に収める");
    }

    // カーソルを描く・相手が頼んだ型。

    #[test]
    fn modes_follow_the_private_sequences() {
        let mut sc = Screen::new(20, 3);
        assert_eq!(sc.modes(), Modes::default());
        assert!(sc.cursor_shown(), "既定はカーソルを出す");
        sc.feed(b"\x1b[?2004h\x1b[?1h\x1b[?25l");
        assert_eq!(sc.modes(), Modes { bracketed_paste: true, app_cursor: true });
        assert!(!sc.cursor_shown());
        sc.feed(b"\x1b[?1;2004l\x1b[?25h");
        assert_eq!(sc.modes(), Modes::default(), "並べた形も読む");
        assert!(sc.cursor_shown());
        sc.feed(b"\x1b[?9001h\x1b[?1004h\x1b[?1049h");
        assert_eq!(sc.modes(), Modes::default(), "ほかの型は読み捨てる");
        assert_eq!(sc.text(), "", "型の印は字にしない");
    }

    #[test]
    fn cursor_is_drawn_reversed_where_it_stands() {
        let rev = Attr { reverse: true, ..Attr::default() };
        let sc = fed(20, 5, b"PS> ");
        assert_eq!(runs_c(&sc), vec![("PS> ".into(), Attr::default()), (" ".into(), rev)], "行の終わり＝空白の四角");
        assert_eq!(runs(&sc), vec![("PS>".into(), Attr::default())], "カーソルなしの写しは今まで通り（後ろの空白は落とす）");
        assert_eq!(sc.text(), "PS>", "字だけの写しも今まで通り");
        let sc = fed(20, 5, b"PS> dir\x1b[2D");
        assert_eq!(runs_c(&sc), vec![("PS> d".into(), Attr::default()), ("i".into(), rev), ("r".into(), Attr::default())], "字の上は字を反転");
        let sc = fed(20, 5, b"a\r\n\r\n");
        assert_eq!(sc.styled_cursor().0, "a\n\n ", "最後の字より下の行でも描く");
        let sc = fed(20, 5, "日本\x1b[1;4H".as_bytes());
        assert_eq!(runs_c(&sc), vec![("日".into(), Attr::default()), ("本".into(), rev)], "全角の右半分にいる＝字ごと反転");
        let sc = fed(20, 5, b"PS> \x1b[?25l");
        assert_eq!(runs_c(&sc), vec![("PS>".into(), Attr::default())], "隠している間は描かない");
        let sc = fed(20, 5, b"\x1b[7mX\x1b[m\x1b[1;1H");
        assert_eq!(runs_c(&sc), vec![("X".into(), Attr::default())], "反転の字の上は元に戻して見せる");
        let sc = fed(4, 3, b"abcd");
        assert_eq!(sc.styled_cursor().0, "abcd", "右の端で折り返し待ち＝最後の字の上");
    }

    #[test]
    fn resize_keeps_the_cursor_line() {
        let mut sc = Screen::new(10, 5);
        sc.feed(b"1\r\n2\r\n3\r\n4\r\nPS> ");
        sc.resize(10, 2);
        sc.feed(b"\x1b[1;1Hz");
        assert_eq!(sc.text(), "1\n2\n3\nz\nPS>", "行が減ると上へ流す（カーソルの行は画面の中）");
        let mut sc = Screen::new(10, 5);
        sc.feed(b"abcdefgh\x1b[1;9H");
        sc.resize(4, 5);
        sc.feed(b"Z");
        assert_eq!(sc.text(), "abcZefgh", "列が減るとカーソルは右の端まで");
    }

    #[test]
    fn backspace_tab_and_insert_delete() {
        let sc = fed(20, 3, b"ab\x08c\td");
        assert_eq!(sc.text(), "ac      d");
        let sc = fed(20, 3, b"abcdef\x1b[1;2H\x1b[2P");
        assert_eq!(sc.text(), "adef");
        let sc = fed(20, 3, b"abc\x1b[1;2H\x1b[2@");
        assert_eq!(sc.text(), "a  bc");
    }

    // スマホと同じ: PC の本物の ConPTY の出力の形で。

    #[test]
    fn cjk_split_at_every_byte() {
        let all = "Mode   Name\r\nd----- 日本語フォルダ\r\n-a---- 見積書_テスト.txt\r\n".as_bytes();
        for cut in 1..all.len() {
            let mut sc = Screen::new(80, 30);
            sc.feed(&all[..cut]);
            sc.feed(&all[cut..]);
            assert_eq!(sc.text(), "Mode   Name\nd----- 日本語フォルダ\n-a---- 見積書_テスト.txt", "切れ目 {cut} バイト");
        }
        let q = b"ab\x1b[38;2;1;2;3mcd\x1b[2;5He";
        for cut in 1..q.len() {
            let mut sc = Screen::new(20, 5);
            sc.feed(&q[..cut]);
            sc.feed(&q[cut..]);
            assert_eq!(sc.text(), "abcd\n    e", "CSI の切れ目 {cut}");
        }
    }

    #[test]
    fn private_use_glyphs_become_blank() {
        let s = "\x1b[38;2;254;245;237m\u{e0b2}\x1b[48;2;29;158;117m \u{f108} Test-PC \x1b[7m\u{e0b2}\x1b[27m\u{e0b2} ♥ 17:11 \u{e0b0}\x1b[m\r\n\x1b[29;1H\u{e285}\x1b[29;3Hchcp\r\n";
        let t = fed(80, 30, s.as_bytes()).text();
        assert_eq!(t.lines().next(), Some("    Test-PC    ♥ 17:11"), "私用の字は空白");
        assert_eq!(t.lines().last(), Some("  chcp"), "アイコンの次の列に命令（列がずれない）");
        assert!(!t.chars().any(|c| private_use(c as u32)));
        assert_eq!(fed(80, 3, "a\u{f0082}b".as_bytes()).text(), "a b", "面 15 の私用の字も空白");
    }

    #[test]
    fn color_keeps_pending_wrap() {
        assert_eq!(fed(10, 3, b"123456(60%\x1b[m) - NTFS").text(), "123456(60%\n) - NTFS", "右の端の % を潰さない");
        assert_eq!(fed(10, 3, b"123456789A\x1b[1;5HZ").text(), "1234Z6789A", "動かす印は下ろす");
        assert_eq!(fed(10, 3, b"123456789A\x1b[KZ").text(), "123456789Z", "消す印も下ろす");
    }

    #[test]
    fn writing_over_half_of_wide_char() {
        assert_eq!(fed(10, 3, "日本\x1b[1;2Hx".as_bytes()).text(), " x本", "右半分へ書くと左半分も消える");
        assert_eq!(fed(10, 3, "日本\x1b[1;3Hx".as_bytes()).text(), "日x", "左半分へ書くと右半分も消える");
        assert_eq!(fed(10, 3, "abc\x1b[1;2H語".as_bytes()).text(), "a語");
        assert_eq!(fed(10, 3, "日本語\x1b[1;2H語".as_bytes()).text(), " 語 語", "両側の半分を消す");
    }

    // PowerShell の色を出す・背景と文字の色の組を選ぶ。

    /// 色つきの字を（字, 色）の続きに分ける。
    fn runs(sc: &Screen) -> Vec<(String, Attr)> {
        split(sc.styled())
    }

    /// カーソルを描いた物を（字, 色）の続きに分ける。
    fn runs_c(sc: &Screen) -> Vec<(String, Attr)> {
        split(sc.styled_cursor())
    }

    fn split((t, spans): (String, Vec<Span>)) -> Vec<(String, Attr)> {
        assert_eq!(spans.iter().map(|s| s.len).sum::<usize>(), t.len(), "続きの長さの和は字のバイトの数");
        let mut at = 0;
        spans
            .iter()
            .map(|s| {
                at += s.len;
                (t[at - s.len..at].to_owned(), s.attr)
            })
            .collect()
    }

    fn fg(c: Color) -> Attr {
        Attr { fg: c, ..Attr::default() }
    }

    fn bg(c: Color) -> Attr {
        Attr { bg: c, ..Attr::default() }
    }

    #[test]
    fn sgr_16_256_and_full_colour() {
        let sc = fed(80, 5, b"\x1b[31mR\x1b[92mG\x1b[44mB\x1b[105mM\x1b[39mD\x1b[49mN");
        assert_eq!(
            runs(&sc),
            vec![
                ("R".into(), fg(Color::Idx(1))),
                ("G".into(), fg(Color::Idx(10))),
                ("B".into(), Attr { fg: Color::Idx(10), bg: Color::Idx(4), ..Attr::default() }),
                ("M".into(), Attr { fg: Color::Idx(10), bg: Color::Idx(13), ..Attr::default() }),
                ("D".into(), bg(Color::Idx(13))),
                ("N".into(), Attr::default()),
            ]
        );
        let sc = fed(80, 5, b"\x1b[38;5;196ma\x1b[48;5;21mb\x1b[38;2;1;2;3mc\x1b[48;2;250;251;252md");
        assert_eq!(
            runs(&sc),
            vec![
                ("a".into(), fg(Color::Idx(196))),
                ("b".into(), Attr { fg: Color::Idx(196), bg: Color::Idx(21), ..Attr::default() }),
                ("c".into(), Attr { fg: Color::Rgb(1, 2, 3), bg: Color::Idx(21), ..Attr::default() }),
                ("d".into(), Attr { fg: Color::Rgb(1, 2, 3), bg: Color::Rgb(250, 251, 252), ..Attr::default() }),
            ]
        );
        // 1 つの印に色を並べる・: で区切った形・範囲の外は読み捨てる
        let sc = fed(80, 5, b"\x1b[1;7;38;2;9;8;7;48;5;3mx\x1b[38:2::4:5:6;48:5:9my\x1b[38;5;300;38;2;1;2mz");
        assert_eq!(
            runs(&sc),
            vec![
                ("x".into(), Attr { fg: Color::Rgb(9, 8, 7), bg: Color::Idx(3), bold: true, reverse: true }),
                ("yz".into(), Attr { fg: Color::Rgb(4, 5, 6), bg: Color::Idx(9), bold: true, reverse: true }),
            ],
            "z の前の印は範囲の外・欠け＝色は替わらない"
        );
    }

    #[test]
    fn sgr_bold_reverse_and_reset() {
        let sc = fed(80, 5, b"\x1b[1;31ma\x1b[22mb\x1b[7mc\x1b[27md\x1b[0me\x1b[32mf\x1b[mg");
        assert_eq!(
            runs(&sc),
            vec![
                ("a".into(), Attr { fg: Color::Idx(1), bold: true, ..Attr::default() }),
                ("b".into(), fg(Color::Idx(1))),
                ("c".into(), Attr { fg: Color::Idx(1), reverse: true, ..Attr::default() }),
                ("d".into(), fg(Color::Idx(1))),
                ("e".into(), Attr::default()),
                ("f".into(), fg(Color::Idx(2))),
                ("g".into(), Attr::default()),
            ],
            "0 と引数なしは元に戻す"
        );
        assert_eq!(fed(80, 5, b"\x1b[31;4;3;5mu").styled().1[0].attr, fg(Color::Idx(1)), "下線・斜体・点滅は読み捨てる");
    }

    #[test]
    fn colour_carries_across_feeds_and_cut_escapes() {
        let all = b"\x1b[38;2;10;20;30;48;5;4mab\x1b[0mc";
        for cut in 1..all.len() {
            let mut sc = Screen::new(20, 3);
            sc.feed(&all[..cut]);
            sc.feed(&all[cut..]);
            assert_eq!(
                runs(&sc),
                vec![("ab".into(), Attr { fg: Color::Rgb(10, 20, 30), bg: Color::Idx(4), ..Attr::default() }), ("c".into(), Attr::default())],
                "切れ目 {cut}"
            );
        }
        let mut sc = Screen::new(20, 3);
        sc.feed(b"\x1b[33m");
        sc.feed(b"x\r\n");
        sc.feed(b"y");
        assert_eq!(runs(&sc), vec![("x\ny".into(), fg(Color::Idx(3)))], "色は次の出力・次の行へ続く（改行は前の続きに入る）");
    }

    #[test]
    fn erase_uses_the_current_background() {
        let sc = fed(6, 3, b"ab\x1b[44m\x1b[K\x1b[m");
        assert_eq!(runs(&sc), vec![("ab".into(), Attr::default()), ("    ".into(), bg(Color::Idx(4)))], "背景色で右の端まで消す");
        assert_eq!(sc.text(), "ab", "字だけの写しは後ろの空白を落とす");
        let sc = fed(6, 3, b"ab\x1b[1;5H\x1b[44m\x1b[K");
        assert_eq!(runs(&sc), vec![("ab  ".into(), Attr::default()), ("  ".into(), bg(Color::Idx(4)))], "行の終わりより先から消す＝間は既定の空白");
        let sc = fed(6, 3, b"abcdef\x1b[1;1H\x1b[41m\x1b[2X");
        assert_eq!(runs(&sc), vec![("  ".into(), bg(Color::Idx(1))), ("cdef".into(), Attr::default())]);
        let sc = fed(4, 2, b"\x1b[42m\x1b[2J\x1b[m");
        assert_eq!(runs(&sc), vec![("    ".into(), bg(Color::Idx(2))), ("\n".into(), Attr::default()), ("    ".into(), bg(Color::Idx(2)))], "画面を消す");
        let sc = fed(6, 3, b"abc\x1b[K");
        assert_eq!(runs(&sc), vec![("abc".into(), Attr::default())], "既定の背景は今まで通り縮める");
    }

    /// PC の本物の ConPTY の最初の出力（oh-my-posh のプロンプト・term_timing_probe.py で控えた 617 バイト・ウィンドウの題の利用者名だけ替えた）。
    const OMP: &str = "\x1b[?9001h\x1b[?1004h\x1b[?25l\x1b[2J\x1b[m\x1b[38;2;254;245;237m\x1b[H\u{e0b2}\x1b[38;2;1;22;39m\x1b[48;2;254;245;237m \u{e62a} \x1b[38;2;254;245;237m\x1b[49m\x1b[7m\u{e0b2}\x1b[38;2;29;158;117m\x1b[27m\u{e0b2}\x1b[38;2;255;255;255m\x1b[48;2;29;158;117m \u{f108} Test-PC \x1b[38;2;29;158;117m\x1b[49m\x1b[7m\u{e0b2}\x1b[38;2;254;245;237m\x1b[27m\u{e0b2}\x1b[38;2;1;22;39m\x1b[48;2;254;245;237m \u{2665} 10:49:58 \x1b[38;2;254;245;237m\x1b[49m\x1b[7m\u{e0b2}\x1b[38;2;81;107;235m\x1b[27m\u{e0b2}\x1b[38;2;255;255;255m\x1b[48;2;81;107;235m\u{e266} CPU: 64% | RAM: 20/31GB \u{e266} \x1b[38;2;81;107;235m\x1b[49m\x1b[7m\u{e0b2}\x1b[38;2;87;86;86m\x1b[27m\u{e0b2}\x1b[38;2;214;222;235m\x1b[48;2;87;86;86m 0ms \x1b[38;2;87;86;86m\x1b[49m\u{e0b0}\x1b[38;2;255;175;210m\r\n \u{e5ff} home  \x1b[38;2;0;255;21m\u{eb05} \x1b]0;user\x07\x1b[?25h";

    #[test]
    fn oh_my_posh_prompt_keeps_segment_backgrounds() {
        let sc = fed(80, 30, OMP.as_bytes());
        assert_eq!(sc.text(), "         Test-PC    ♥ 10:49:58     CPU: 64% | RAM: 20/31GB      0ms\n   home", "字は今まで通り（私用の字は空白）");
        let r = runs(&sc);
        let green = Color::Rgb(29, 158, 117);
        assert!(r.contains(&("   Test-PC ".into(), Attr { fg: Color::Rgb(255, 255, 255), bg: green, ..Attr::default() })), "アイコンの空白も帯の背景色: {r:?}");
        assert!(r.contains(&(" ".into(), Attr { fg: green, reverse: true, ..Attr::default() })), "反転の区切りは色の四角");
        assert!(r.contains(&(" ".into(), fg(green))), "反転しない区切りは空白（背景なし）");
        let (t, spans) = sc.styled();
        assert_eq!(t.lines().count(), 2);
        assert_eq!(spans.last().map(|s| s.attr.fg), Some(Color::Rgb(255, 175, 210)), "2 行目の色（後ろの背景の無い空白は落とす）");
        let (f, b) = THEMES[0].rgb(Attr { fg: green, reverse: true, ..Attr::default() });
        assert_eq!((f, b), (THEMES[0].bg, Some([29, 158, 117])), "反転＝字は組の背景・背景は帯の色");
    }

    #[test]
    fn themes_resolve_colours() {
        assert_eq!(theme("nope").key, "default", "知らない鍵は既定");
        assert_eq!(theme("light").key, "light");
        let d = theme("default");
        assert_eq!((d.bg, d.fg), ([12, 12, 12], [204, 204, 204]), "既定は黒い背景に薄いグレーの字");
        assert_eq!(d.rgb(Attr::default()), (d.fg, None), "既定の色は組の色・背景は塗らない");
        assert_eq!(d.rgb(fg(Color::Idx(3))).0, [193, 156, 0], "暗い組の黄");
        assert_eq!(theme("light").rgb(fg(Color::Idx(3))).0, [138, 109, 0], "白い組の黄は暗く（白の上で読める）");
        assert_eq!(theme("solarized").rgb(fg(Color::Idx(4))).0, [38, 139, 210], "Solarized の青");
        assert_eq!(d.rgb(Attr { fg: Color::Idx(1), bold: true, ..Attr::default() }).0, d.palette[9], "太字の 0〜7 は明るい方");
        assert_eq!(d.rgb(Attr { fg: Color::Idx(9), bold: true, ..Attr::default() }).0, d.palette[9]);
        assert_eq!(d.rgb(fg(Color::Idx(196))).0, [255, 0, 0], "256 色の 6×6×6");
        assert_eq!(d.rgb(fg(Color::Idx(16))).0, [0, 0, 0]);
        assert_eq!(d.rgb(fg(Color::Idx(232))).0, [8, 8, 8], "256 色のグレー");
        assert_eq!(d.rgb(fg(Color::Idx(255))).0, [238, 238, 238]);
        assert_eq!(theme("green").rgb(fg(Color::Rgb(1, 2, 3))).0, [1, 2, 3], "フルカラーは組に依らない");
        assert_eq!(d.rgb(Attr { reverse: true, ..Attr::default() }), (d.bg, Some(d.fg)), "既定の色の反転");
        assert_eq!(d.rgb(bg(Color::Idx(2))).1, Some(d.palette[2]));
        assert_eq!(d.faint(), [108, 108, 108]);
        let keys: Vec<&str> = THEMES.iter().map(|t| t.key).collect();
        assert_eq!(keys, ["default", "white", "green", "amber", "light", "solarized"], "スマホの Term.THEMES と同じ並び");
    }
}
