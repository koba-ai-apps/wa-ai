//! 真ん中の会話の欄を、1〜4 枚の枠（ペイン）に分ける。各枠が1つの会話を持ち、頭・流れ・入力欄・未読・追従・書きかけ・「↓ 新着」を枠ごとに持つ。
//!
//! - 並べ方: 1枚＝全面・2〜3枚＝横並び・4枚＝2×2。枠1枚の幅は 360pt を切らない（切るなら枠を足せない）。境目はドラッグで動かせて、ダブルクリックで均等に戻る。
//! - 右のサイドバー: 枠が 1 枚なら今まで通り右に 1 つ（`UiState::side_open`）。2 枚以上なら枠ごと（`Pane::side_open`・幅 `side_w`・上下の分け方も枠ごと・枠の幅が `PANE_SIDE_INLINE` 以上なら右に並べ、足りなければ会話に重ねて枠いっぱいに出す）。
//! - フォーカスの枠: 一覧の選び・キー・ステータスバーが効く枠。枠の中を押す・入力欄を押すと移る。2枚以上の時だけ、頭に細い線（`skin.paint_pane_head_line`）で分かる。
//! - 流れ（`Settle`）・「/」の一覧の選び・入力欄の id は枠ごとに持つ。描く間だけ `UiState` の同じ名前の欄へ入れ替える（`UiState::with_pane`）＝1枚だった頃の描き方を、そのまま枠1枚の描き方に使う。
//! - 同じ会話は2つの枠に開かない（開こうとすると、その枠へフォーカスが移る）。書きかけ・読んだ所・位置・カードの状態は会話ごとなので、枠が動いても残る。
//! - サーバーの監視（`watch`）は1本の接続に1会話＝同じ PC の会話は同時に1つしか追えない。追うのは最近フォーカスを当てた枠の会話（`Panes::watch_order`）で、
//!   ほかの枠は最後に受けた分を見せて「フォーカスを当てると新しくなる」と言う（古いサーバーの PC だけ・`Model::one_watch_pcs`）。サーバーが `mwatch` を言えば同じ PC の会話も並んで新しくなる。PC が違う会話は並んで新しくなる。

use super::conversation::{self, Settle};
use super::proj_tabs::{self, TabCmd};
use super::skin::{Icon, Skin};
use super::title::shown_title;
use super::{DRAWER_MIN, DRAWER_W, SIDE_SPLIT, SIDE_TAB2, SideTab, UiState, cards, input, queue, sidebar};
use crate::model::Model;
use crate::pane_store::{FloatFile, PaneFile, RemoteFile, ScreenWindowFile};
use crate::winpos::PRect;
use eframe::egui;
use pc_core::i18n::{t, tf};

/// 枠の数の上限。
pub const MAX_PANES: usize = 4;
/// 枠1枚の幅の下限（点）。これを切るなら枠を足せない・境目も寄せられない。
pub const PANE_MIN_W: f32 = 360.0;
/// 2×2 の時の枠1枚の高さの下限（点）。
pub const PANE_MIN_H: f32 = 280.0;
/// 境目をつかめる幅（点・線の左右に半分ずつ）。
const GRAB: f32 = 8.0;
/// 枠の中に会話と並べてサイドバーを出せる、枠の幅の下限（点）＝会話の最小（`PANE_MIN_W`）＋サイドバーの下限。これより狭い枠では、サイドバーを会話に重ねて（枠いっぱいに）出す。
pub const PANE_SIDE_INLINE: f32 = PANE_MIN_W + DRAWER_MIN;

/// 枠1枚。
pub(crate) struct Pane {
    /// 枠の名札（並びが変わっても、画面の部品の id が変わらないように）。
    pub uid: u64,
    /// 開いている会話の id（空の枠は None）。
    pub sid: Option<String>,
    /// 流れの控え（追従・未読の線・置き場所）。
    pub settle: Settle,
    /// 入力欄の頭の「/」の一覧で選んでいる行と、前の回の「/名前」の字。
    pub slash_sel: usize,
    pub slash_last: String,
    /// 入力欄の egui の id（前の回の物）。
    pub input_edit_id: Option<egui::Id>,
    /// フォーカスを当てた順（大きいほど最近）。
    pub focus_seq: u64,
    /// この枠のサイドバーを開いているか・開いているカード（枠が 2 枚以上の間だけ使う＝枠が 1 枚の間は `UiState::side_open`・`tab`）。
    pub side_open: bool,
    pub side_tab: SideTab,
    /// この枠のサイドバーの幅（点・280 以上・会話の最小を残す所まで）・上下に分けているか・下側のタブ・上側の高さの割合（同じく枠が 2 枚以上の間だけ＝1 枚の間は `UiState::drawer_w`・`side_two`・`tab2`・`side_split`）。
    pub side_w: f32,
    /// ターミナルで自動に広げた時の、手で決めた幅（`UiState::drawer_kept` の枠ごとの分）。
    side_kept: Option<f32>,
    pub side_two: bool,
    pub side_tab2: SideTab,
    pub side_split: f32,
}

/// Wa-Ai のウィンドウの外へ出せるウィンドウの数の上限。
pub const MAX_FLOATS: usize = 8;

/// 枠を描く場所: 本体のウィンドウの中の枠（番）か、外へ出したウィンドウ（番）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Slot {
    Tiled(usize),
    Float(usize),
}

/// 外へ出したウィンドウを、どこへ置くか（物理ピクセルの外形と、そのモニターの拡大率〈％〉）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Want {
    /// 出した時に決めた位置（そのまま置く）。
    Exact(PRect, u32),
    /// 前の起動で覚えた位置（今のモニターに見えなければ、見える所へ寄せてから置く＝`winpos::restore_rect`）。
    Restore(PRect, u32),
}

/// Wa-Ai のウィンドウの外へ出した会話のウィンドウ 1 枚。中身は枠と同じ物（`pane`）で、ウィンドウの位置・大きさは OS のウィンドウが持つ（ここは覚えと置き場所だけ）。
pub(crate) struct Float {
    pub pane: Pane,
    /// 最後に見たウィンドウの外形（物理ピクセル）と、そのモニターの拡大率（％）。覚える物（panes.json）。
    pub rect: Option<PRect>,
    pub scale: u32,
    /// まだ置いていないウィンドウの置き場所（置いたら None）。
    pub want: Option<Want>,
    /// ウィンドウを作る時の大きさ（点・毎コマ同じ値を渡す＝ウィンドウへ余計な命令が行かない）。位置は作った後に物理ピクセルで直に置く。
    pub init: Option<egui::Vec2>,
    /// ウィンドウの取っ手（見つかるまで 0）。ウィンドウの題を最初の 1 コマだけ目印にして探す。
    pub hwnd: isize,
    /// 前のコマでウィンドウが前にあったか（前に出た時に、追う会話の順を最新にする）。
    pub was_focused: bool,
    /// OS の帯に最後に当てた色（変わった時だけ当て直す）と、作った直後に数コマ続けて当てる残り。
    pub caption: Option<crate::dwm::Caption>,
    pub caption_redo: u8,
    /// 置いた位置にウィンドウが収まったのを確かめた回数（モニターの拡大率が違う所へ置くと、OS が大きさを換算し直すので、収まるまで置き直す）。
    pub settled: u8,
    /// ウィンドウを作ってからのコマ数（最初の数コマは位置を置き直す・帯の色を当てる）。
    pub frames: u32,
}

/// 枠の並びとフォーカス・境目の比。
pub(crate) struct Panes {
    pub list: Vec<Pane>,
    pub focus: usize,
    /// 横の比（列ごと・足すと 1）。
    pub cols: Vec<f32>,
    /// 2×2 の時の上の段の高さの比。
    pub row: f32,
    /// Wa-Ai のウィンドウの外へ出したウィンドウ（会話を開いている物だけ・枠の数には入らない）。
    pub floats: Vec<Float>,
    /// 一覧などで選ばれて、前へ出す外のウィンドウの名札（次のコマでウィンドウを前に出す）。
    pub raise: Option<u64>,
    /// 画面共有の別のウィンドウの大きさと場所（開いたことがあれば）。
    pub screen_window: Option<ScreenWindowFile>,
    /// 「リモート」のウィンドウの覚え（前に見ていた PC・「見る」を選んだ PC）。
    pub remote: RemoteFile,
    next_uid: u64,
    next_seq: u64,
}

impl Float {
    pub fn new(pane: Pane, rect: Option<PRect>, scale: u32, want: Option<Want>) -> Self {
        Float { pane, rect, scale, want, init: None, hwnd: 0, was_focused: false, caption: None, caption_redo: 4, settled: 0, frames: 0 }
    }

    /// OS のウィンドウの題が決まるまでの目印（ウィンドウの取っ手を探すのに使う・最初の 1 コマだけの題）。
    pub fn marker_title(&self) -> String {
        format!("tact-float-{}", self.pane.uid)
    }

    /// このウィンドウを呼ぶ egui のウィンドウの名札（枠の名札から決まる＝ウィンドウの並びが変わっても同じウィンドウ）。
    pub fn viewport_id(&self) -> egui::ViewportId {
        egui::ViewportId::from_hash_of(("tact_float", self.pane.uid))
    }
}

/// 枠の数に対する（列の数, 段の数）。1枚＝全面・2〜3枚＝横並び・4枚＝2×2。
pub fn grid_of(n: usize) -> (usize, usize) {
    match n {
        0 | 1 => (1, 1),
        2 => (2, 1),
        3 => (3, 1),
        _ => (2, 2),
    }
}

/// 幅 `w`・高さ `h`（点）の真ん中に、枠が `n` 枚入るか。
pub fn fits(n: usize, w: f32, h: f32) -> bool {
    match n {
        0 | 1 => true,
        2 | 3 => w >= n as f32 * PANE_MIN_W,
        _ => w >= 2.0 * PANE_MIN_W && h >= 2.0 * PANE_MIN_H,
    }
}

/// 枠を足せない訳（足せるなら None）。`len` は今の枠の数。
pub fn add_blocked_reason(len: usize, w: f32, h: f32) -> Option<String> {
    if len >= MAX_PANES {
        return Some(tf("panes.max", &[("n", &MAX_PANES.to_string())]));
    }
    let n = len + 1;
    if fits(n, w, h) {
        return None;
    }
    let (cols, _) = grid_of(n);
    if w < cols as f32 * PANE_MIN_W {
        Some(tf("panes.too_narrow", &[("min_w", &format!("{PANE_MIN_W:.0}")), ("w", &format!("{w:.0}"))]))
    } else {
        Some(tf("panes.too_short", &[("min_h", &format!("{:.0}", 2.0 * PANE_MIN_H)), ("h", &format!("{h:.0}"))]))
    }
}

/// 枠を入れ替える向き（隣の枠の側）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    Left,
    Right,
    Up,
    Down,
}

impl Dir {
    pub const ALL: [Dir; 4] = [Dir::Left, Dir::Right, Dir::Up, Dir::Down];

    /// 画面に出す字（右クリックの一覧・「⋯」の一覧）。
    pub fn label(self) -> &'static str {
        t(match self {
            Dir::Left => "panes.swap_left",
            Dir::Right => "panes.swap_right",
            Dir::Up => "panes.swap_up",
            Dir::Down => "panes.swap_down",
        })
    }
}

/// 枠 `i`（全 `n` 枚）の `dir` 側に隣り合う枠の番（無ければ None）。並びは `grid_of`＝2〜3枚は横一列（左右だけ）・4枚は 2×2（上下左右）。
pub fn neighbor(n: usize, i: usize, dir: Dir) -> Option<usize> {
    if i >= n {
        return None;
    }
    let (nc, _) = grid_of(n);
    let (col, row) = (i % nc, i / nc);
    let j = match dir {
        Dir::Left if col > 0 => i - 1,
        Dir::Right if col + 1 < nc => i + 1,
        Dir::Up if row > 0 => i - nc,
        Dir::Down => i + nc,
        _ => return None,
    };
    (j < n).then_some(j)
}

/// 枠 `i` から入れ替えられる向き（枠が 1 枚なら空）。
pub fn swap_dirs(n: usize, i: usize) -> Vec<Dir> {
    if n < 2 {
        return Vec::new();
    }
    Dir::ALL.into_iter().filter(|d| neighbor(n, i, *d).is_some()).collect()
}

/// 点 `pos` が入る枠の番（どの枠にも入らない＝枠の外なら None）。
pub fn drop_target(rects: &[egui::Rect], pos: egui::Pos2) -> Option<usize> {
    rects.iter().position(|r| r.contains(pos))
}

/// つかんだ枠 `from` を `target` に落とした時の入れ替え（同じ枠・枠の外・枠が 1 枚以下なら None）。
pub fn swap_pair(from: usize, target: Option<usize>, n: usize) -> Option<(usize, usize)> {
    let t = target?;
    (n >= 2 && from < n && t < n && from != t).then_some((from, t))
}

fn equal(n: usize) -> Vec<f32> {
    vec![1.0 / n as f32; n]
}

/// 比を、足して 1 にそろえる（形の違う・0 以下・数でない物は均等に戻す）。
fn normalized(mut v: Vec<f32>, n: usize) -> Vec<f32> {
    if v.len() != n || v.iter().any(|x| !x.is_finite() || *x <= 0.0) {
        return equal(n);
    }
    let sum: f32 = v.iter().sum();
    if (sum - 1.0).abs() > 1e-4 {
        for x in &mut v {
            *x /= sum;
        }
    }
    v
}

/// 覚えた右の欄の幅（無い・数でない時は既定・下限より狭い物は下限・ウィンドウより広い分は描く時に縮む）。
fn kept_side_w(v: Option<f32>) -> f32 {
    v.filter(|w| w.is_finite()).map_or(DRAWER_W, |w| w.clamp(DRAWER_MIN, SIDE_W_MAX))
}

/// 覚える幅の上限（点・壊れた大きな値を残さない）。
const SIDE_W_MAX: f32 = 4000.0;

/// 点の座標を整数の点にそろえる（境目の線がにじまない）。
fn snap(v: f32) -> f32 {
    v.round()
}

/// 枠ごとの場所。`cols`・`row` は比（`grid_of(n)` の列の数・2×2 の上の段）。並びは左から右・上から下。
pub fn pane_rects(total: egui::Rect, n: usize, cols: &[f32], row: f32) -> Vec<egui::Rect> {
    let (nc, nr) = grid_of(n);
    let xs = col_edges(total, nc, cols);
    let ys = row_edges(total, nr, row);
    (0..n.max(1)).map(|i| egui::Rect::from_min_max(egui::pos2(xs[i % nc], ys[i / nc]), egui::pos2(xs[i % nc + 1], ys[i / nc + 1]))).collect()
}

/// 列の境の x（先頭は左端・最後は右端）。
fn col_edges(total: egui::Rect, nc: usize, cols: &[f32]) -> Vec<f32> {
    let cols = normalized(cols.to_vec(), nc);
    let mut xs = vec![total.left()];
    let mut acc = 0.0;
    for c in &cols[..nc - 1] {
        acc += c;
        xs.push(snap(total.left() + total.width() * acc));
    }
    xs.push(total.right());
    xs
}

/// 段の境の y（2×2 の時だけ真ん中に境がある）。
fn row_edges(total: egui::Rect, nr: usize, row: f32) -> Vec<f32> {
    if nr == 1 {
        return vec![total.top(), total.bottom()];
    }
    vec![total.top(), snap(total.top() + total.height() * row), total.bottom()]
}

impl Panes {
    /// 枠1枚（会話は `sid`）。
    pub fn new(sid: Option<String>) -> Self {
        let mut p = Panes { list: Vec::new(), focus: 0, cols: vec![1.0], row: 0.5, floats: Vec::new(), raise: None, screen_window: None, remote: Default::default(), next_uid: 0, next_seq: 0 };
        let pane = p.make(sid);
        p.list.push(pane);
        p.focus_at(0);
        p
    }

    fn make(&mut self, sid: Option<String>) -> Pane {
        self.next_uid += 1;
        Pane {
            uid: self.next_uid,
            sid,
            settle: Settle::default(),
            slash_sel: 0,
            slash_last: String::new(),
            input_edit_id: None,
            focus_seq: 0,
            side_open: false,
            side_tab: SideTab::Files,
            side_w: DRAWER_W,
            side_kept: None,
            side_two: false,
            side_tab2: SIDE_TAB2,
            side_split: SIDE_SPLIT,
        }
    }

    /// 保存した並びから（壊れた所は既定へ寄せる）。
    pub fn from_file(f: &PaneFile) -> Self {
        let mut p = Panes::new(None);
        p.list.clear();
        for sid in f.panes.iter().take(MAX_PANES) {
            let pane = p.make(sid.clone().filter(|s| !s.is_empty()));
            p.list.push(pane);
        }
        if p.list.is_empty() {
            let pane = p.make(None);
            p.list.push(pane);
        }
        let n = p.list.len();
        for (i, pane) in p.list.iter_mut().enumerate() {
            pane.focus_seq = i as u64 + 1;
            pane.side_w = kept_side_w(f.side_widths.get(i).copied().flatten());
        }
        p.next_seq = n as u64;
        p.cols = normalized(f.cols.clone(), grid_of(n).0);
        p.row = if f.row.is_finite() { f.row.clamp(0.2, 0.8) } else { 0.5 };
        p.focus_at(f.focus.min(n - 1));
        // 外へ出していたウィンドウ（同じ会話は2つ開かない・上限まで・位置が壊れた物は捨てる）。置き場所はウィンドウを作る時に、今のモニターに合わせて決める
        for ff in f.floats.iter().take(MAX_FLOATS) {
            if ff.sid.is_empty() || p.holds(&ff.sid) || !ff.rect.is_sane() {
                continue;
            }
            let mut pane = p.make(Some(ff.sid.clone()));
            pane.side_w = kept_side_w(ff.side_w);
            p.floats.push(Float::new(pane, Some(ff.rect), ff.scale, Some(Want::Restore(ff.rect, ff.scale))));
        }
        p.screen_window = f.screen_window.filter(|w| w.rect.is_sane());
        p.remote = f.remote.clone();
        p
    }

    /// 保存する形。
    pub fn to_file(&self) -> PaneFile {
        PaneFile {
            version: 1,
            panes: self.list.iter().map(|p| p.sid.clone()).collect(),
            focus: self.focus,
            cols: self.cols.clone(),
            row: self.row,
            floats: self
                .floats
                .iter()
                .filter_map(|f| {
                    let sid = f.pane.sid.clone()?;
                    let rect = f.rect.or_else(|| f.want.map(|w| match w {
                        Want::Exact(r, _) | Want::Restore(r, _) => r,
                    }))?;
                    Some(FloatFile { sid, rect, scale: f.scale, side_w: Some(f.pane.side_kept.unwrap_or(f.pane.side_w)) })
                })
                .collect(),
            screen_window: self.screen_window,
            side_widths: self.list.iter().map(|p| Some(p.side_kept.unwrap_or(p.side_w))).collect(),
            remote: self.remote.clone(),
        }
    }

    pub fn focus_at(&mut self, i: usize) {
        if i < self.list.len() {
            self.focus = i;
            self.next_seq += 1;
            self.list[i].focus_seq = self.next_seq;
        }
    }

    /// その会話を開いている枠の番（本体のウィンドウの中の枠だけ）。
    pub fn index_of(&self, sid: &str) -> Option<usize> {
        self.list.iter().position(|p| p.sid.as_deref() == Some(sid))
    }

    /// その会話を開いている外のウィンドウの番。
    pub fn float_of(&self, sid: &str) -> Option<usize> {
        self.floats.iter().position(|f| f.pane.sid.as_deref() == Some(sid))
    }

    /// その会話を、本体の枠か外のウィンドウのどちらかに開いているか（同じ会話は2つ開かない）。
    pub fn holds(&self, sid: &str) -> bool {
        self.index_of(sid).is_some() || self.float_of(sid).is_some()
    }

    /// 本体の枠と外のウィンドウを全部（本体の枠が先）。
    pub fn all_panes(&self) -> impl Iterator<Item = &Pane> {
        self.list.iter().chain(self.floats.iter().map(|f| &f.pane))
    }

    pub fn pane_ref(&self, slot: Slot) -> Option<&Pane> {
        match slot {
            Slot::Tiled(i) => self.list.get(i),
            Slot::Float(k) => self.floats.get(k).map(|f| &f.pane),
        }
    }

    pub fn pane_mut(&mut self, slot: Slot) -> &mut Pane {
        match slot {
            Slot::Tiled(i) => &mut self.list[i],
            Slot::Float(k) => &mut self.floats[k].pane,
        }
    }

    pub fn focused_sid(&self) -> Option<&str> {
        self.list.get(self.focus).and_then(|p| p.sid.as_deref())
    }

    /// 外のウィンドウの位置を、OS のウィンドウから今の物へ測り直す（Wa-Ai を閉じる前に覚えを新しくする・描き直しの合間に動かされた分）。
    pub fn refresh_float_rects(&mut self) {
        let mons = crate::winpos::monitors();
        for f in &mut self.floats {
            if f.hwnd != 0 && f.want.is_none() && crate::winpos::is_window(f.hwnd) && !crate::winpos::is_minimized(f.hwnd) {
                if let Some(r) = crate::winpos::window_rect(f.hwnd) {
                    f.rect = Some(r);
                    f.scale = crate::winpos::monitor_of(r, &mons).map_or(f.scale, |m| m.scale);
                }
            }
        }
    }

    /// 外のウィンドウ `k` が前に出た（最近フォーカスを当てた順＝追う会話の順を、このウィンドウの会話が先になるよう更新する）。
    pub fn touch_float(&mut self, k: usize) {
        if k < self.floats.len() {
            self.next_seq += 1;
            self.floats[k].pane.focus_seq = self.next_seq;
        }
    }

    /// 枠 `i` を外へ出す: 会話を持つ枠だけ（空の枠は出さない）。外のウィンドウが上限・同じ会話がもう外にある時は出さない。枠が 1 枚なら、空の枠が1枚残る。出したら true。
    /// 枠の中身（流れ・書きかけの欄・右のサイドバーの状態）はウィンドウへついて行く。
    pub fn detach(&mut self, i: usize, want: Want) -> bool {
        if i >= self.list.len() || self.floats.len() >= MAX_FLOATS || self.list[i].sid.is_none() {
            return false;
        }
        let pane = if self.list.len() > 1 {
            match self.take(i) {
                Some(p) => p,
                None => return false,
            }
        } else {
            let empty = self.make(None);
            let old = std::mem::replace(&mut self.list[0], empty);
            self.focus_at(0);
            old
        };
        let (rect, scale) = match want {
            Want::Exact(r, s) | Want::Restore(r, s) => (r, s),
        };
        self.floats.push(Float::new(pane, Some(rect), scale, Some(want)));
        self.touch_float(self.floats.len() - 1);
        true
    }

    /// 外のウィンドウ `k` を取り除いて、その枠を返す（戻す・閉じる）。
    pub fn take_float(&mut self, k: usize) -> Option<Pane> {
        (k < self.floats.len()).then(|| self.floats.remove(k).pane)
    }

    /// フォーカスの枠にその会話を開く（別の枠に開いていれば、その枠へフォーカスを移すだけ・外のウィンドウに開いていれば、そのウィンドウを前に出す）。
    pub fn open(&mut self, sid: String) {
        if let Some(i) = self.index_of(&sid) {
            self.focus_at(i);
            return;
        }
        if let Some(k) = self.float_of(&sid) {
            self.raise = Some(self.floats[k].pane.uid);
            return;
        }
        let f = self.focus;
        self.list[f].sid = Some(sid);
        self.focus_at(f);
    }

    /// 新しい枠にその会話を開く（別の枠に開いていれば、その枠へフォーカスを移すだけ）。`room` が false（上限・幅の不足）なら、フォーカスの枠に開く。
    pub fn open_new(&mut self, sid: String, room: bool) {
        if let Some(i) = self.index_of(&sid) {
            self.focus_at(i);
        } else if let Some(k) = self.float_of(&sid) {
            self.raise = Some(self.floats[k].pane.uid);
        } else if room && self.list.len() < MAX_PANES {
            self.insert_after_focus(Some(sid));
        } else {
            self.open(sid);
        }
    }

    /// フォーカスの枠の右（次）に枠を足して、そこへフォーカスを移す。
    pub fn insert_after_focus(&mut self, sid: Option<String>) {
        if self.list.len() >= MAX_PANES {
            return;
        }
        let before = self.list.len();
        let at = (self.focus + 1).min(before);
        let pane = self.make(sid);
        self.list.insert(at, pane);
        if before >= 3 {
            self.cols = equal(2);
            self.row = 0.5;
        } else {
            let share = 1.0 / (before + 1) as f32;
            let others: f32 = self.cols.iter().sum::<f32>().max(f32::MIN_POSITIVE);
            for c in &mut self.cols {
                *c *= (1.0 - share) / others;
            }
            self.cols.insert(at.min(self.cols.len()), share);
            self.cols = normalized(std::mem::take(&mut self.cols), before + 1);
        }
        self.focus_at(at);
    }

    /// 枠 `a` と `b` の中身（会話・流れ・書きかけの欄・右のサイドバーの開閉や幅など枠ごとの状態）を入れ替える。枠の大きさ（境目の比）は場所のまま。
    /// フォーカスは中身について行く（フォーカスの枠を動かせば、動いた先がフォーカスの枠）。入れ替えたら true。
    pub fn swap(&mut self, a: usize, b: usize) -> bool {
        if a == b || a >= self.list.len() || b >= self.list.len() {
            return false;
        }
        self.list.swap(a, b);
        if self.focus == a {
            self.focus = b;
        } else if self.focus == b {
            self.focus = a;
        }
        true
    }

    /// 枠を閉じる（最後の1枚は閉じない）。フォーカスは隣へ。
    pub fn close(&mut self, i: usize) {
        let _ = self.take(i);
    }

    /// 枠を取り除いて返す（最後の1枚は取り除かない）。境目の比・フォーカスは `close` と同じに直す。
    fn take(&mut self, i: usize) -> Option<Pane> {
        if self.list.len() <= 1 || i >= self.list.len() {
            return None;
        }
        let before = self.list.len();
        let was_focus = self.focus == i;
        let pane = self.list.remove(i);
        if before > 3 {
            self.cols = equal(grid_of(before - 1).0);
        } else {
            self.cols.remove(i.min(self.cols.len() - 1));
            self.cols = normalized(std::mem::take(&mut self.cols), before - 1);
        }
        if was_focus {
            // 閉じた枠の左隣（無ければ新しい先頭）
            self.focus = i.saturating_sub(1);
            self.focus_at(self.focus);
        } else if self.focus > i {
            self.focus -= 1;
        }
        Some(pane)
    }

    /// 条件に合う会話を開いている枠を空にする（PC の登録を消した時など）。外のウィンドウは閉じる（空のウィンドウは残さない）。
    pub fn drop_where(&mut self, gone: impl Fn(&str) -> bool) {
        for p in &mut self.list {
            if p.sid.as_deref().is_some_and(&gone) {
                p.sid = None;
            }
        }
        self.floats.retain(|f| !f.pane.sid.as_deref().is_some_and(&gone));
    }

    /// サーバーに追ってもらう会話の順（最近フォーカスを当てた枠・ウィンドウが先。外のウィンドウの会話も追う）。
    pub fn watch_order(&self) -> Vec<String> {
        let mut v: Vec<&Pane> = self.all_panes().filter(|p| p.sid.is_some()).collect();
        v.sort_by_key(|p| std::cmp::Reverse(p.focus_seq));
        v.into_iter().filter_map(|p| p.sid.clone()).collect()
    }

    /// 境目 `k`（列 k-1 と列 k の間）を、画面の x（点）まで動かす。両隣の幅は `PANE_MIN_W` を切らない。
    pub fn drag_col(&mut self, k: usize, x: f32, total: egui::Rect) {
        let nc = grid_of(self.list.len()).0;
        if k == 0 || k >= nc {
            return;
        }
        let xs = col_edges(total, nc, &self.cols);
        let (lo, hi) = (xs[k - 1] + PANE_MIN_W, xs[k + 1] - PANE_MIN_W);
        let x = if lo <= hi { x.clamp(lo, hi) } else { (xs[k - 1] + xs[k + 1]) / 2.0 };
        let (a, b) = (self.cols[k - 1] + self.cols[k], total.width().max(1.0));
        self.cols[k - 1] = ((x - xs[k - 1]) / b).clamp(0.05, a - 0.05);
        self.cols[k] = a - self.cols[k - 1];
    }

    /// 2×2 の上下の境を、画面の y（点）まで動かす。
    pub fn drag_row(&mut self, y: f32, total: egui::Rect) {
        let (lo, hi) = (total.top() + PANE_MIN_H, total.bottom() - PANE_MIN_H);
        let y = if lo <= hi { y.clamp(lo, hi) } else { total.center().y };
        self.row = ((y - total.top()) / total.height().max(1.0)).clamp(0.2, 0.8);
    }

    /// 境目を均等に戻す。
    pub fn equalize(&mut self) {
        self.cols = equal(grid_of(self.list.len()).0);
        self.row = 0.5;
    }
}

// ---------------------------------------------------------------- 画面の状態の入口（UiState の枠まわり）

impl UiState {
    /// フォーカスの枠の会話の id（無ければ None）。
    pub fn selected(&self) -> Option<&str> {
        self.panes.focused_sid()
    }

    /// 枠の数。
    pub fn pane_count(&self) -> usize {
        self.panes.list.len()
    }

    /// フォーカスの枠の番（0 始まり）。
    pub fn focused_pane(&self) -> usize {
        self.panes.focus
    }

    /// その会話を開いている枠の番。
    pub fn panes_index_of(&self, sid: &str) -> Option<usize> {
        self.panes.index_of(sid)
    }

    /// 枠 `i` が開いている会話。
    pub fn pane_session(&self, i: usize) -> Option<&str> {
        self.panes.list.get(i).and_then(|p| p.sid.as_deref())
    }

    /// 枠 `i` のサイドバーを開いているか（枠が 2 枚以上の間は枠ごと・1 枚の間は `side_open`）。
    pub fn pane_side_open(&self, i: usize) -> bool {
        if self.panes.list.len() > 1 { self.panes.list.get(i).is_some_and(|p| p.side_open) } else { self.side_open }
    }

    /// 枠 `i` の会話が、一番下に付いて行く状態か（枠ごと）。
    pub fn pane_following(&self, i: usize) -> bool {
        self.panes.list.get(i).is_some_and(|p| p.settle.follow.on)
    }

    /// 枠 `i` の会話の、一番下までの距離（点・枠ごと）。
    pub fn pane_bottom_distance(&self, i: usize) -> f32 {
        self.panes.list.get(i).map_or(0.0, |p| p.settle.dist)
    }

    /// 境目の比（列ごと・足すと 1）と、2×2 の上の段の比。
    pub fn pane_ratios(&self) -> (Vec<f32>, f32) {
        (self.panes.cols.clone(), self.panes.row)
    }

    /// サーバーに追ってもらう会話（最近フォーカスを当てた枠が先・空の枠は無い）。
    pub fn watch_order(&self) -> Vec<String> {
        self.panes.watch_order()
    }

    /// 枠を足せない訳（足せるなら None）。真ん中の幅・高さは直近のフレームの物（まだ描いていなければ足せる）。
    pub fn add_pane_blocked(&self) -> Option<String> {
        // 枠が 1 枚の間の右のサイドバーは、分けると枠の中へ移る。640 より広げた分は、分ける判定では無いものと数える（広げても枠を足せなくならない）
        let w = if self.center_w > 0.0 { self.center_w + self.drawer_extra } else { f32::INFINITY };
        let h = if self.center_h > 0.0 { self.center_h } else { f32::INFINITY };
        add_blocked_reason(self.panes.list.len(), w, h)
    }

    /// 一覧の Ctrl＋クリック: その会話を新しい枠に開く（足せなければフォーカスの枠に開き、足せない訳を帯に出す）。書きかけの文がある新しい会話の画面が開いていれば、先に聞く。
    pub fn open_in_new_pane(&mut self, id: String) {
        if self.form_dirty() {
            self.pending_switch = Some(super::Switch::OpenNew(id));
            return;
        }
        self.open_in_new_pane_now(id);
    }

    /// その会話を Wa-Ai のウィンドウの外の別のウィンドウで開く。
    /// もう別のウィンドウで開いていれば何もしない（同じ会話のウィンドウを 2 つ作らない）。枠に開いてから、その枠を別のウィンドウにする（枠の「別のウィンドウで開く」と同じ道）。
    pub fn open_in_window(&mut self, ctx: &egui::Context, id: String) {
        if self.panes.floats.iter().any(|f| f.pane.sid.as_deref() == Some(id.as_str())) {
            return;
        }
        // 先に出せるかを全部確かめてから動く＝書きかけを捨てない・今の枠の会話を置き換えたまま残さない
        if self.panes.floats.len() >= MAX_FLOATS {
            self.notice = Some(tf("float.max", &[("n", &MAX_FLOATS.to_string())]));
            return;
        }
        if self.form_dirty() {
            self.notice = Some(t("list.open_window_dirty").to_owned());
            return;
        }
        let held = self.panes.list.iter().position(|p| p.sid.as_deref() == Some(id.as_str()));
        if held.is_none() && self.panes.list.len() >= MAX_PANES {
            self.notice = Some(t("list.open_window_full").to_owned());
            return;
        }
        if held.is_none() {
            // すぐウィンドウへ出す＝幅が足りなくても枠を足す（今の枠の会話を置き換えない）
            self.new_session = None;
            self.pending_switch = None;
            self.side_to_pane();
            self.panes.open_new(id.clone(), true);
        }
        if let Some(i) = self.panes.list.iter().position(|p| p.sid.as_deref() == Some(id.as_str())) {
            let want = super::floats::want_for_menu(ctx, self.panes.floats.len(), egui::vec2(900.0, 700.0));
            self.detach_pane(i, want);
        }
    }

    pub(super) fn open_in_new_pane_now(&mut self, id: String) {
        self.new_session = None;
        self.pending_switch = None;
        let blocked = self.add_pane_blocked();
        if !self.panes.holds(&id) && self.panes.list.len() < MAX_PANES {
            if let Some(why) = &blocked {
                self.notice = Some(why.clone());
            }
        }
        self.side_to_pane();
        self.panes.open_new(id, blocked.is_none());
    }

    /// 枠 `i` を「分ける」: 空の枠を右に足して、そこへフォーカスを移す（次に一覧で選んだ会話がそこへ開く）。足せない時は何もせず、訳を帯に出す。
    pub fn split_pane(&mut self, i: usize) {
        if let Some(why) = self.add_pane_blocked() {
            self.notice = Some(why);
            return;
        }
        self.side_to_pane();
        self.panes.focus_at(i);
        self.panes.insert_after_focus(None);
    }

    /// タブの帯から出た頼みを適用する（`i` は押した帯の枠の番）。切り替えは一覧の行を押した時と同じ道（書きかけの文がある時は先に聞く）。
    pub(super) fn apply_tab_cmd(&mut self, i: usize, cmd: TabCmd) {
        self.panes.focus_at(i);
        match cmd {
            TabCmd::Open(id) => self.select(id),
            TabCmd::OpenNew(id) => self.open_in_new_pane(id),
            TabCmd::Tile(ids) => self.tile_tabs(ids),
        }
    }

    /// 「枠に並べる」: `ids`（押したタブから並びの順・末尾の次は先頭）のうち、まだどの枠にも開いていない会話だけを、空いている枠 → 足せる枠の順に開く。
    /// 今ある枠は閉じない（空でない枠は置き換えない）。枠が足りず開けなかった本数は知らせの帯に 1 行。終わったら、最初に開いた会話の枠へフォーカスを移す。
    pub fn tile_tabs(&mut self, ids: Vec<String>) {
        if self.form_dirty() {
            // 書きかけの文がある新しい会話の画面の間は、枠を動かさない（画面が閉じてから）。黙って何もしないと壊れたように見えるので訳を出す
            self.notice = Some(t("panes.draft_block").to_owned());
            return;
        }
        let mut left: Vec<String> = Vec::new();
        for id in ids {
            if !self.panes.holds(&id) && !left.contains(&id) {
                left.push(id);
            }
        }
        if left.is_empty() {
            return;
        }
        let want = left.len();
        self.new_session = None;
        self.pending_switch = None;
        self.side_to_pane();
        let mut first: Option<String> = None;
        let mut last_filled: Option<usize> = None;
        // 空いている枠から（左から右・上から下）
        for k in 0..self.panes.list.len() {
            if left.is_empty() {
                break;
            }
            if self.panes.list[k].sid.is_none() {
                let id = left.remove(0);
                self.panes.list[k].sid = Some(id.clone());
                first.get_or_insert(id);
                last_filled = Some(k);
            }
        }
        // 足す枠は、最後に埋めた枠の右から続ける（並びの順が崩れない）
        if let Some(k) = last_filled {
            self.panes.focus_at(k);
        }
        // 足せる枠へ（フォーカスの枠の右に・足すたびにフォーカスがそこへ移る＝並びの順に右へ並ぶ）
        let mut why = None;
        while !left.is_empty() {
            if let Some(w) = self.add_pane_blocked() {
                why = Some(w);
                break;
            }
            let id = left.remove(0);
            self.panes.insert_after_focus(Some(id.clone()));
            first.get_or_insert(id);
        }
        if let Some(id) = first {
            if let Some(i) = self.panes.index_of(&id) {
                self.panes.focus_at(i);
            }
        }
        if let Some(why) = why {
            self.notice = Some(if left.len() == want {
                tf("panes.none_opened", &[("why", &why)]) // 1 本も開けなかった（「並べました」とは言わない）
            } else {
                tf("panes.arranged", &[("want", &want.to_string()), ("left", &left.len().to_string()), ("why", &why)])
            });
        }
    }

    /// 枠 `i` を `dir` 側の隣の枠と入れ替える（隣が無ければ何もしない）。
    pub fn swap_pane_dir(&mut self, i: usize, dir: Dir) {
        if let Some(j) = neighbor(self.panes.list.len(), i, dir) {
            self.panes.swap(i, j);
        }
    }

    /// 枠 `i` を閉じる（最後の1枚は閉じない）。
    pub fn close_pane(&mut self, i: usize) {
        self.panes.close(i);
        self.side_from_pane();
    }

    /// 開いている会話の枠を空にする（その PC の登録を消した時など）。外のウィンドウは閉じる。
    pub fn drop_sessions_where(&mut self, gone: impl Fn(&str) -> bool) {
        self.panes.drop_where(gone);
    }

    /// 本体の枠にも外のウィンドウにも開いている会話（サーバーの旗を会話ごとに出すのに使う・本体の枠が先）。
    pub fn open_sessions(&self) -> Vec<String> {
        self.panes.all_panes().filter_map(|p| p.sid.clone()).collect()
    }

    /// 外へ出しているウィンドウの数。
    pub fn float_count(&self) -> usize {
        self.panes.floats.len()
    }

    /// 外のウィンドウ `k` が開いている会話。
    pub fn float_session(&self, k: usize) -> Option<&str> {
        self.panes.floats.get(k).and_then(|f| f.pane.sid.as_deref())
    }

    /// 枠 `i` を Wa-Ai のウィンドウの外へ出す（会話を持つ枠だけ・上限まで）。出せない時は訳を帯に出す。出したら true。
    pub(crate) fn detach_pane(&mut self, i: usize, want: Want) -> bool {
        if self.panes.list.get(i).is_none_or(|p| p.sid.is_none()) {
            return false;
        }
        if self.panes.floats.len() >= MAX_FLOATS {
            self.notice = Some(tf("float.max", &[("n", &MAX_FLOATS.to_string())]));
            return false;
        }
        let before = self.panes.list.len();
        self.side_to_pane();
        let ok = self.panes.detach(i, want);
        if ok && before > 1 {
            self.side_from_pane();
        }
        ok
    }

    /// 外のウィンドウ `k` を Wa-Ai のウィンドウへ戻す（空いている枠があればそこへ・無ければ新しい枠・足せなければフォーカスの枠へ）。本体のウィンドウを前に出す。
    pub(crate) fn dock_float(&mut self, k: usize) {
        self.dock_float_to(k, None);
    }

    /// `dock_float` の、落とす枠を決める形（外のウィンドウの頭をつかんで本体のウィンドウの上で離した時）。`target` が空いている枠ならそこへ・そうでなければ最初の空いている枠・無ければ新しい枠。
    pub(crate) fn dock_float_to(&mut self, k: usize, target: Option<usize>) {
        let Some(pane) = self.panes.take_float(k) else { return };
        self.raise_main = true;
        let Some(sid) = pane.sid else { return };
        self.settings_open = false;
        if !self.form_dirty() {
            let chosen = target.filter(|i| self.panes.list.get(*i).is_some_and(|p| p.sid.is_none()));
            if let Some(i) = chosen.or_else(|| self.panes.list.iter().position(|p| p.sid.is_none())) {
                self.panes.list[i].sid = Some(sid);
                self.panes.focus_at(i);
                return;
            }
        }
        self.open_in_new_pane(sid);
    }

    /// 外のウィンドウ `k` を閉じる（会話は一覧に残る・どの枠にも開いていない状態になる）。
    pub(crate) fn close_float(&mut self, k: usize) {
        let _ = self.panes.take_float(k);
    }

    /// サーバーの接続の扱いで「ウィンドウを隠した」か: 本体が最小化され、見えている外のウィンドウも無い（外のウィンドウで会話を使っている間は、主の接続を閉じない）。
    /// `is_minimized`＝ウィンドウの取っ手が最小化されているか。取っ手がまだ分からない外のウィンドウは、見えていると数える。
    pub fn hidden_for_links(&self, main_minimized: bool, is_minimized: impl Fn(isize) -> bool) -> bool {
        main_minimized && self.panes.floats.iter().all(|f| f.hwnd != 0 && is_minimized(f.hwnd))
    }

    /// 枠 `i` の会話を、サーバーが今追っているか。その PC が `Model::one_watch_pcs` に入っていない（`mwatch` を言うサーバー・偽のデータ）なら true。
    /// 入っている（1会話しか追えない古いサーバーの）時は、同じ PC の会話を開いている枠・ウィンドウのうち、いちばん最近フォーカスを当てた物だけが true。
    pub fn pane_is_live(&self, model: &Model, i: usize) -> bool {
        self.slot_is_live(model, Slot::Tiled(i))
    }

    pub(crate) fn slot_is_live(&self, model: &Model, slot: Slot) -> bool {
        if model.one_watch_pcs.is_empty() {
            return true;
        }
        let pc_of = |p: &Pane| p.sid.as_deref().and_then(|l| model.session(l)).map(|s| s.pc_id.as_str());
        let Some(me) = self.panes.pane_ref(slot) else { return true };
        let Some(mine) = pc_of(me) else { return true };
        if !model.one_watch_pcs.contains(mine) {
            return true;
        }
        let best = self.panes.all_panes().filter(|p| pc_of(p) == Some(mine)).max_by_key(|p| p.focus_seq).map(|p| p.uid);
        best == Some(me.uid)
    }

    /// 枠 `slot` の描く間だけ、その枠の流れ・「/」の選び・入力欄の id（枠が 2 枚以上なら、サイドバーの開き具合・カードも）を `UiState` の欄へ入れ替える（終われば戻す）。
    /// 外のウィンドウの枠は、いつも枠ごとのサイドバー・いつもフォーカスがある。
    pub(super) fn with_slot<R>(&mut self, slot: Slot, f: impl FnOnce(&mut Self) -> R) -> R {
        self.swap_regs(slot);
        self.cur_focused = match slot {
            Slot::Tiled(idx) => self.panes.focus == idx,
            Slot::Float(_) => true,
        };
        self.cur_slot = Some(slot);
        let r = f(self);
        self.cur_slot = None;
        self.swap_regs(slot);
        self.cur_focused = false;
        r
    }

    /// 今描いている枠の番（枠の外＝枠が 1 枚の時の右のサイドバーは、その 1 枚の番）。
    pub(super) fn cur_uid(&self) -> Option<u64> {
        self.panes.pane_ref(self.cur_slot.unwrap_or(Slot::Tiled(0))).map(|p| p.uid)
    }

    /// 今描いている枠でない枠 `uid` が、サイドバーに「ターミナル」のタブを出しているか（枠ごとのサイドバーの間だけ分かる＝
    /// 枠が 1 枚の時は偽＝先に描いた所が優先）。
    pub(super) fn pane_shows_term(&self, uid: u64) -> bool {
        let shows = |p: &Pane| p.uid == uid && p.side_open && (p.side_tab == SideTab::Shell || p.side_two && p.side_tab2 == SideTab::Shell);
        self.panes.floats.iter().any(|f| shows(&f.pane)) || !self.settings_open && self.panes.list.len() > 1 && self.panes.list.iter().any(shows)
    }

    fn swap_regs(&mut self, slot: Slot) {
        let per_pane = matches!(slot, Slot::Float(_)) || self.panes.list.len() > 1;
        let p = self.panes.pane_mut(slot);
        std::mem::swap(&mut self.settle, &mut p.settle);
        std::mem::swap(&mut self.slash_sel, &mut p.slash_sel);
        std::mem::swap(&mut self.slash_last, &mut p.slash_last);
        std::mem::swap(&mut self.input_edit_id, &mut p.input_edit_id);
        // サイドバーは枠が 2 枚以上の間（と外のウィンドウ）だけ枠ごと（1 枚の間は `UiState` の値がそのまま 1 枚の枠の値）
        if per_pane {
            let p = self.panes.pane_mut(slot);
            std::mem::swap(&mut self.side_open, &mut p.side_open);
            std::mem::swap(&mut self.tab, &mut p.side_tab);
            std::mem::swap(&mut self.drawer_w, &mut p.side_w);
            std::mem::swap(&mut self.drawer_kept, &mut p.side_kept);
            std::mem::swap(&mut self.side_two, &mut p.side_two);
            std::mem::swap(&mut self.tab2, &mut p.side_tab2);
            std::mem::swap(&mut self.side_split, &mut p.side_split);
        }
    }

    /// 枠が 1 枚から 2 枚になる前に、1 枚の間の値（`side_open`・`tab`・幅・上下の分け方）を今の枠へ渡す（足した枠は閉じて・既定の幅で始まる）。
    fn side_to_pane(&mut self) {
        if self.panes.list.len() == 1 {
            let p = &mut self.panes.list[0];
            (p.side_open, p.side_tab, p.side_w) = (self.side_open, self.tab, self.drawer_w);
            p.side_kept = self.drawer_kept;
            (p.side_two, p.side_tab2, p.side_split) = (self.side_two, self.tab2, self.side_split);
        }
    }

    /// 枠が 1 枚に戻った時、残った枠のサイドバーの値を `side_open`・`tab`・幅・上下の分け方へ戻す。
    fn side_from_pane(&mut self) {
        if self.panes.list.len() == 1 {
            let p = &self.panes.list[0];
            (self.side_open, self.tab, self.drawer_w) = (p.side_open, p.side_tab, p.side_w);
            self.drawer_kept = p.side_kept;
            (self.side_two, self.tab2, self.side_split) = (p.side_two, p.side_tab2, p.side_split);
        }
    }

    /// 下のバーの段の数。
    pub fn status_rows(&self) -> u8 {
        self.status_rows
    }

    /// この会話のカードの「内容を確かめる」の画面を開く（カードの「内容を確かめる」と同じ形・画面の試験も使う）。
    pub fn open_review_of(&mut self, sid: &str, card_id: &str) {
        self.review = Some(format!("{sid}/{card_id}"));
        self.review_focus = true;
        self.review_rect = None;
        self.review_foot = Default::default();
        self.card_seen.retain(|k, _| !(k.starts_with("review/") && k.contains(&format!("{sid}/{card_id}@"))));
    }

    /// 重ねた画面を閉じる（何も答えない）。
    pub fn close_review(&mut self) {
        self.review = None;
    }

    /// 前のコマで描いた、この会話のコンテキストの輪の数字: (字の大きさ, 字の幅, 輪の内側の直径)。
    pub fn ring_number(&self, sid: &str) -> Option<(f32, f32, f32)> {
        self.ring_numbers.get(sid).copied()
    }

    /// 直近に描いた枠の範囲（点・並びの順）。
    pub fn drawn_pane_rects(&self) -> Vec<egui::Rect> {
        self.dock_rects.iter().map(|(_, r)| *r).collect()
    }

    /// 枠 `i` のサイドバーの幅（点・枠が 2 枚以上の間は枠ごと・1 枚の間は `drawer_w`）。
    pub fn pane_side_width(&self, i: usize) -> f32 {
        if self.panes.list.len() > 1 { self.panes.list.get(i).map_or(DRAWER_W, |p| p.side_w) } else { self.drawer_w }
    }

    /// 枠 `i` のサイドバーを上下に分けているか（枠が 2 枚以上の間は枠ごと・1 枚の間は `side_two`）。
    pub fn pane_side_two(&self, i: usize) -> bool {
        if self.panes.list.len() > 1 { self.panes.list.get(i).is_some_and(|p| p.side_two) } else { self.side_two }
    }
}

// ---------------------------------------------------------------- 描く

/// 枠の頭から出る頼み（描き終わってから適用する＝描いている間に並びを変えない）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PaneCmd {
    Split,
    Close,
    /// 隣の枠（その向き）と入れ替える。
    Swap(Dir),
    /// Wa-Ai のウィンドウの外の、別のウィンドウで開く（本体の枠の頭から）。
    Float,
    /// Wa-Ai のウィンドウへ戻す（外のウィンドウの頭から）。
    Dock,
}

/// 枠1枚を描く時の材料。
pub(super) struct PaneView<'a> {
    /// 枠の番と名札（頭をつかむ所・右クリックの一覧の識別子に使う）。
    pub idx: usize,
    pub uid: u64,
    /// 入れ替えられる向き（枠が 2 枚以上で、全部の枠を並べて出している時だけ）。
    pub swap_dirs: Vec<Dir>,
    pub sid: Option<&'a str>,
    /// 枠が2枚以上か（頭を詰めた形にする・フォーカスの線を引く）。外のウィンドウも true（PC・AI の小さな1行を出す）。
    pub multi: bool,
    pub focused: bool,
    /// サーバーがこの枠の会話を今追っているか。
    pub live: bool,
    /// 「分ける」を押せない訳（押せるなら None）。
    pub split_blocked: Option<String>,
    pub can_close: bool,
    /// Wa-Ai のウィンドウの外へ出したウィンドウの中の枠か（頭に「Wa-Ai に戻す」・一覧の開け閉め・分ける・×・入れ替えは出さない）。
    pub float: bool,
    /// 「別のウィンドウで開く」を出せるか（本体の枠で、会話を開いていて、外のウィンドウが上限に達していない）。頭をつかんでウィンドウの外へ出すのもこの時だけ。
    pub can_float: bool,
}

/// 真ん中の全面に、枠を並べて描く。
pub(super) fn show(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState, narrow: bool) {
    let total = ui.available_rect_before_wrap();
    let n = st.panes.list.len();
    // 幅（高さ）が枠の数に足りないウィンドウ（広げる前・狭めた後）では、フォーカスの枠だけを出す（ほかの枠は残る・広げると戻る）
    let all = n == 1 || fits(n, total.width(), total.height());
    let shown: Vec<usize> = if all { (0..n).collect() } else { vec![st.panes.focus] };
    let rects = if all { pane_rects(total, n, &st.panes.cols, st.panes.row) } else { vec![total] };
    st.dock_rects = shown.iter().copied().zip(rects.iter().copied()).collect();
    st.dock_total = total;

    // 枠の中を押したら、その枠へフォーカスを移す（境目の押しは枠の外＝境目の幅の中でも、押した点が入る枠へ移るだけ）
    let pressed = ui.input(|i| if i.pointer.any_pressed() { i.pointer.interact_pos() } else { None });
    if let Some(pos) = pressed {
        if let Some(k) = rects.iter().position(|r| r.contains(pos)) {
            if st.panes.focus != shown[k] {
                st.panes.focus_at(shown[k]);
            }
        }
    }

    // プロジェクトのタブ（枠ごと・一覧を作る時と同じ材料から描く前に 1 度だけ作る）
    let strips = proj_tabs::build(model, st);
    let mut cmds: Vec<(usize, PaneCmd)> = Vec::new();
    let mut tab_cmds: Vec<(usize, TabCmd)> = Vec::new();
    for (k, &idx) in shown.iter().enumerate() {
        let (cmd, tab_cmd) = draw_pane(ui, skin, model, st, Slot::Tiled(idx), rects[k], total, all && n > 1, narrow, strips[idx].as_ref());
        if let Some(cmd) = cmd {
            cmds.push((idx, cmd));
        }
        if let Some(c) = tab_cmd {
            tab_cmds.push((idx, c));
        }
    }
    if all && n > 1 {
        dividers(ui, skin, st, total, n, skin.pane_gap(n, total.width()));
    }
    // 枠の頭をつかんで動かしている間: 落とす先を縁取りで示し、離したら入れ替える（並べて出していない・枠が減った時は取り消す）
    // 離した所が Wa-Ai のウィンドウの外なら、その会話を別のウィンドウにする（枠が 1 枚でも）。枠が 1 枚の時は入れ替えない
    let dropped = if all { pane_drag(ui, skin, model, st, &rects) } else { st.pane_drag = None; None };
    // 押した事は描き終わってから適用する（描いている間に枠の並びを変えない）。タブを押した回は、枠の頭の頼みは使わない（番がずれるので）
    if !tab_cmds.is_empty() {
        for (idx, c) in tab_cmds {
            st.apply_tab_cmd(idx, c);
        }
        return;
    }
    if cmds.is_empty() {
        match dropped {
            Some(PaneDrop::Swap(a, b)) => {
                st.panes.swap(a, b);
            }
            Some(PaneDrop::Float(i, want)) => {
                st.detach_pane(i, want);
            }
            None => {}
        }
    }
    for (idx, cmd) in cmds {
        match cmd {
            PaneCmd::Split => st.split_pane(idx),
            PaneCmd::Close => st.close_pane(idx),
            PaneCmd::Swap(dir) => st.swap_pane_dir(idx, dir),
            PaneCmd::Float => {
                let size = shown.iter().position(|&s| s == idx).and_then(|k| rects.get(k)).map_or(egui::vec2(900.0, 700.0), |r| r.size());
                let want = super::floats::want_for_menu(ui.ctx(), st.panes.floats.len(), size);
                st.detach_pane(idx, want);
            }
            PaneCmd::Dock => {}
        }
    }
}

/// 枠の頭をつかんで離した時の決め。
enum PaneDrop {
    /// 2 つの枠の中身を入れ替える。
    Swap(usize, usize),
    /// その枠を、Wa-Ai のウィンドウの外の別のウィンドウにする（置き場所つき）。
    Float(usize, Want),
}

/// 枠の頭をつかんで動かしている間の描きと、離した時の決め。落とす先の枠は縁取りで示し、動かしている枠の題を指に添える。
/// 離した（または Esc で取り消した）回に決まっていれば、入れ替える（つかんだ枠, 落とした枠）か、ウィンドウの外へ出す（つかんだ枠・置き場所）を返す。
/// 同じ枠・本体のウィンドウの中で枠の外に離したら何もしない。Wa-Ai のウィンドウの外で離したら別のウィンドウにする。
fn pane_drag(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState, rects: &[egui::Rect]) -> Option<PaneDrop> {
    let from = st.pane_drag?;
    let n = st.panes.list.len();
    if from >= n || rects.len() != n {
        st.pane_drag = None;
        return None;
    }
    let (pos, down, esc) = ui.input(|i| (i.pointer.latest_pos(), i.pointer.primary_down(), i.key_pressed(egui::Key::Escape)));
    let target = pos.and_then(|p| drop_target(rects, p));
    if esc {
        st.pane_drag = None;
        return None;
    }
    if !down {
        st.pane_drag = None;
        if st.can_float(from) && super::floats::pointer_outside(ui.ctx(), pos) {
            return Some(PaneDrop::Float(from, super::floats::want_for_drop(ui.ctx(), rects[from].size())));
        }
        return swap_pair(from, target, n).map(|(a, b)| PaneDrop::Swap(a, b));
    }
    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    ui.ctx().request_repaint();
    let sid = st.panes.list[from].sid.as_deref();
    let name = sid.and_then(|id| model.session(id)).map(shown_title).unwrap_or_else(|| t("conv.select_chat").to_owned());
    let font = egui::TextStyle::Body.resolve(ui.style());
    skin.paint_pane_drag(ui.painter(), rects[from], target.filter(|to| *to != from).map(|to| rects[to]), pos, &name, font);
    None
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_pane(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState, slot: Slot, rect: egui::Rect, total: egui::Rect, multi: bool, narrow: bool, strip: Option<&proj_tabs::Strip>) -> (Option<PaneCmd>, Option<TabCmd>) {
    let float = matches!(slot, Slot::Float(_));
    // 枠どうしの隙間: 隣り合う辺を半分ずつ内へ寄せる（外の辺はそのまま）。レトロウィンドウ・98 はウィンドウどうしの間の描きなので寄せない
    let rect = if multi { inset_for_gap(rect, total, skin.pane_gap(st.panes.list.len(), total.width())) } else { rect };
    let (uid, sid) = {
        let p = st.panes.pane_ref(slot).expect("枠が無い");
        (p.uid, p.sid.clone())
    };
    let idx = match slot {
        Slot::Tiled(i) => i,
        Slot::Float(_) => 0,
    };
    let focused = float || st.panes.focus == idx;
    let view = PaneView {
        idx,
        uid,
        swap_dirs: if multi && !float { swap_dirs(st.panes.list.len(), idx) } else { Vec::new() },
        sid: sid.as_deref(),
        multi: multi || float,
        focused,
        live: st.slot_is_live(model, slot),
        split_blocked: if float { None } else { st.add_pane_blocked() },
        can_close: !float && st.panes.list.len() > 1,
        float,
        can_float: !float && sid.is_some() && st.panes.floats.len() < MAX_FLOATS,
    };
    // レトロウィンドウの時は、枠1枚が1つのウィンドウ（箱の地・縁・タイトルバー＝会話の頭）。中身は縁の分だけ内に置く（複数の枠ではウィンドウの間を少しあける）
    let window = if multi && skin.windowed() { rect.shrink(skin.sp(1.0)) } else { rect };
    skin.paint_window_fill(ui.painter(), window);
    let plain_multi = multi && !skin.windowed();
    if plain_multi {
        skin.paint_pane_surface(ui.painter(), rect, focused);
    }
    let mut pui = ui.new_child(egui::UiBuilder::new().max_rect(skin.window_inner(window)).id_salt(("pane", uid)));
    pui.set_clip_rect(skin.window_inner(window).intersect(ui.clip_rect()));
    // プロジェクトのタブの帯（枠の一番上＝会話の頭の上・枠のサイドバーの上まで通す）。この枠の会話が 2 本以上のプロジェクトに入っている時だけ
    let strip = strip.filter(|_| sid.as_deref().is_some_and(|id| model.session(id).is_some()));
    let tab_cmd = match (strip, sid.as_deref()) {
        (Some(strip), Some(cur)) => proj_tabs::show_panel(&mut pui, skin, strip, uid, cur, view.split_blocked.as_deref()),
        _ => None,
    };
    let pane_h = rect.height() - if strip.is_some() { proj_tabs::band_height(skin) } else { 0.0 };
    let cmd = st.with_slot(slot, |st| {
        // 枠が 2 枚以上の間（と外のウィンドウ）は、サイドバーは枠ごと（この枠の会話の物・開き具合もこの枠の物）。枠が広ければ右に並べ、狭ければ会話に重ねて枠いっぱいに出す
        if (float || st.panes.list.len() > 1) && st.side_open {
            if let Some(id) = sid.as_deref().filter(|id| model.session(id).is_some()) {
                let inner = pui.max_rect();
                if inner.width() >= PANE_SIDE_INLINE {
                    side_inline(&mut pui, skin, model, st, uid, id, inner.width());
                } else {
                    egui::CentralPanel::default().frame(skin.drawer_frame()).show(&mut pui, |ui| side_cover(ui, skin, model, st, id));
                    return None;
                }
            }
        }
        // 会話の頭を先に場所を取る（低い枠でも題と×が消えない）→ 下の置き場（入力欄は全部・カードは残りに合わせて詰める）→ 残りが流れ
        let (head_frame, body_frame) = skin.split_head_body(skin.pane_frame(narrow));
        let cmd = head_frame
            .show(&mut pui, |ui| {
                ui.set_min_width(ui.available_width());
                conversation::show_head(ui, skin, model, st, &view)
            })
            .inner;
        // 入力欄・許可のカード・並んだ文は枠の下（会話を開いている枠だけ）
        if let Some(id) = sid.as_deref().filter(|id| model.session(id).is_some()) {
            let dock_frame = skin.dock_frame(narrow);
            let room = (pui.available_height() - dock_frame.total_margin().sum().y).max(0.0);
            let shown = egui::Panel::bottom(("pane_input", uid)).frame(dock_frame).resizable(false).show(&mut pui, |ui| {
                dock(ui, skin, model, st, id, pane_h, room);
                ui.min_rect().height()
            });
            // 置き場の高さは1コマ前の中身の高さで決まる（egui のパネル）＝中身の高さが変わった（並んだ文・書き足した字・許可のカード・候補・訳の 1 行）回は、すぐもう1コマ描いて合わせる
            // （次の入力・マウスの動きを待つと、1コマの間はボタンが枠の外へはみ出して見える・押せない）
            // 段④（入力欄の上の「候補が出ない訳」の 1 行・候補のチップも同じ）: 中身の高さが変わった回は、パネルがまだ前の高さのまま描いた回＝入力欄が 1 コマだけ下へずれて見える。
            // その回の描き（パス）は捨て、すぐもう 1 回描き直す（`request_discard`）＝ずれた画像を見せない（出入りしても入力欄は動かない）
            let h = shown.inner;
            if st.dock_h.insert(uid, h).is_none_or(|before| (before - h).abs() > 0.5) {
                pui.ctx().request_discard("入力欄の下の置き場の高さが変わった");
                pui.ctx().request_repaint();
            }
        }
        egui::CentralPanel::default().frame(body_frame).show(&mut pui, |ui| conversation::show_body(ui, skin, model, st, &view));
        cmd
    });
    skin.paint_window_edge(ui.painter(), window);
    if plain_multi {
        skin.paint_pane_edge(ui.painter(), rect, focused);
    }
    if multi {
        skin.paint_pane_head_line(pui.painter(), rect, focused);
    }
    (cmd, tab_cmd)
}

/// 枠の右に並べて出すサイドバー（枠の幅が `PANE_SIDE_INLINE` 以上の時）。幅は `drawer_w`（`with_pane` がこの枠の `side_w` を入れている＝枠ごと・会話の最小幅 360 を割らない範囲）・左の縁をドラッグでこの枠の幅だけ変える。
fn side_inline(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState, uid: u64, sid: &str, avail_w: f32) {
    let w = st.drawer_w.min(avail_w - PANE_MIN_W);
    let title = st.side_tab_of(model, Some(sid)).label();
    let side = egui::Panel::right(("pane_side", uid)).frame(skin.drawer_frame()).resizable(false).exact_size(w).show(ui, |ui| {
        skin.window(ui, title, |ui| sidebar::show(ui, skin, model, st, Some(sid)));
    });
    let rect = side.response.rect;
    skin.paint_drawer_edge(ui.painter(), rect);
    let grab = egui::Rect::from_min_max(egui::pos2(rect.left(), rect.top()), egui::pos2(rect.left() + 8.0, rect.bottom()));
    let edge = ui.interact(grab, ui.scope_id().with(("pane_drawer_edge", uid)), egui::Sense::drag()).on_hover_and_drag_cursor(egui::CursorIcon::ResizeHorizontal);
    if let (true, Some(p)) = (edge.dragged(), edge.interact_pointer_pos()) {
        st.drawer_w = (rect.right() - p.x).clamp(DRAWER_MIN, (avail_w - PANE_MIN_W).max(DRAWER_MIN));
        st.drawer_kept = None;
    }
}

/// 枠が狭い時のサイドバー: 会話（流れ・入力欄）に重ねて枠いっぱいに出す。上のバーの左のボタンか、会話の題の帯のサイドバーのボタンで閉じる。
fn side_cover(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState, sid: &str) {
    let name = model.session(sid).map(shown_title).unwrap_or_default();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = skin.sp(8.0);
        if skin.icon_tile(ui, true, Some(true), Icon::Sidebar, t("conv.sidebar")).on_hover_text(t("panes.side_close_back")).clicked() {
            st.side_open = false;
        }
        ui.add(egui::Label::new(egui::RichText::new(name).strong().color(skin.text_main)).truncate());
    });
    ui.add_space(skin.sp(4.0));
    let title = st.side_tab_of(model, Some(sid)).label();
    skin.window(ui, title, |ui| sidebar::show(ui, skin, model, st, Some(sid)));
}

/// 許可・質問のカードの本文の、ウィンドウの高さに対する最大の割合。
const CARD_BODY_FRAC: f32 = 0.4;
/// 枠の中で、会話の頭と流れのために必ず残す高さ（点・頭 48＋流れの少し）。下の置き場がこれを越えて伸びない。
const KEEP_FOR_FLOW: f32 = 140.0;
/// 質問のカードの本文に最低の高さを確保する、枠（ペイン）の高さの下限（点）。
const ASK_FLOOR_MIN_PANE_H: f32 = 380.0;
/// カードの本文以外（題・窪みの余白・ボタンの行・枠の余白）の高さの見積もり（点）。
const CARD_CHROME: f32 = 130.0;

/// 会話の下の置き場: 答えを待っているカード（許可・質問・計画）→ 並んだ文のカード → 入力欄の1つの箱、の順に積む（字の列の幅・中央）。
/// `room` は会話の頭を取った残りの高さ。高さは、入力欄の箱と下の行（全部見える）→ カード（答えのボタンは必ず見せ、中身だけを送りにする）→
/// 流れ、の順に分ける。低い枠はカードを詰め（`cards::Dense`）、それでも足りなければ輪を入力欄の箱へ入れて下の行を減らし、並んだ文は送りにする。
/// 余裕のある枠では今まで通り: カードの本文はウィンドウの約 4 割まで・字の欄は `INPUT_MAX_H` まで（どちらも中でスクロール）。
fn dock(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState, sid: &str, pane_h: f32, room: f32) {
    let col_max = st.conv_width.max_width(skin.msg_max_width);
    let win_h = ui.ctx().content_rect().height();
    let detail = model.detail(sid);
    let blocks: &[crate::model::Block] = detail.map(|d| d.blocks.as_slice()).unwrap_or(&[]);
    let queued: &[String] = detail.map(|d| d.queued.as_slice()).unwrap_or(&[]);
    let srv_queued: &[crate::model::SrvQueued] = detail.map(|d| d.srv_queued.as_slice()).unwrap_or(&[]); // サーバーが預かっている文（caps srvq）
    let pending = blocks.iter().filter(|b| super::flow::is_pending_card(&b.kind)).count();
    let name = model.session(sid).map(shown_title).unwrap_or_default();
    // 下の置き場に使ってよい高さ（枠の高さから、頭と流れの分を引く）
    let budget = (pane_h - KEEP_FOR_FLOW.min(pane_h * 0.25)).max(0.0);
    // 入力欄の最小の高さ（箱の余白・2行・下の1行）と、並んだ文（見出し＋最大4行）の見積もり
    let row_h = ui.text_style_height(&egui::TextStyle::Body);
    let input_min = (row_h + 4.0) * super::skin::INPUT_MIN_ROWS as f32 + skin.hit().max(super::skin::ICON_TILE) + 40.0;
    let queued_paused: &[bool] = detail.map(|d| d.queued_paused.as_slice()).unwrap_or(&[]);
    // 保留の文の説明は折り返す（狭い枠では 2〜3 行）＝その分も見積もる
    let note_h = if queued_paused.contains(&true) {
        let font = egui::TextStyle::Small.resolve(ui.style());
        let width = (col_max.min(ui.available_width()) - 32.0).max(80.0);
        ui.painter().layout(t("queue.paused_note").to_owned(), font, skin.st_wait_text, width).size().y
    } else {
        0.0
    };
    let queue_h = if queued.is_empty() { 0.0 } else { 28.0 + note_h + queued.len().min(4) as f32 * skin.hit() + 12.0 }
        + if srv_queued.is_empty() { 0.0 } else { 28.0 + srv_queued.len().min(4) as f32 * skin.hit() + 12.0 };
    let body_cap = (win_h * CARD_BODY_FRAC).min(budget - input_min - queue_h - CARD_CHROME * pending as f32).max(48.0);
    // 質問のカードの本文の最低の高さ（問いの見出し・問い・選択肢1つ＋次の選択肢が覗く分）。枠が低くて 48 の下限でも選択肢が切れていた（複数の枠の 1 枚）ので、枠が `ASK_FLOOR_MIN_PANE_H` 以上ある時は下限を上げる。
    // それより低いウィンドウ（小さなウィンドウ・大きな字・拡大）は今まで通り、答えのボタンと送信がウィンドウの外へ出ない事を先にする（収まらない分はスクロールの棒と「▼ 続き」で知らせる）。
    let ask_floor = if pane_h >= ASK_FLOOR_MIN_PANE_H { skin.hit() + row_h * 3.0 } else { 0.0 };
    conversation::in_column(ui, col_max, |ui, w| {
        let top = ui.cursor().top();
        let caps = model.caps_for(sid); // この枠の会話の旗（フォーカスの枠の旗ではない）
        let est = input::height_est(ui, skin, model, st, sid, w);
        let cards_min = cards::min_height(ui, skin, blocks);
        // 並んだ文は、カードに場所を譲って 1 行まで縮める（中は送り）
        let queue_min = if queue_h > 0.0 { queue_h.min(skin.hit()) } else { 0.0 };
        // カードを一番詰めても入らない低い枠は、輪を入力欄の箱へ入れて下の行を減らす
        let tight = pending > 0 && room < est.full + cards_min + queue_min;
        // 前のコマで測った入力欄の高さ（同じ詰め方の時だけ）。無ければ見積もり
        let input_h = match st.input_h.get(sid) {
            Some(&(t, h)) if t == tight => h,
            _ => if tight { est.tight } else { est.full },
        };
        let queue_room = if queue_h > 0.0 { queue_h.min((room - input_h - cards_min).max(queue_min)) } else { 0.0 };
        // 「/」の一覧の高さは、見積もりだけで決める（カードや入力欄の前のコマの高さに頼ると、数コマ伸び縮みする）
        let slash_max = if input::slash_open(model, st, sid) {
            let normal = if tight { est.tight } else { est.full };
            (room - normal - cards_min - queue_min - 12.0).clamp(skin.hit(), 168.0)
        } else {
            0.0
        };
        let card_room = (room - input_h - queue_room - if slash_max > 0.0 { slash_max + 12.0 } else { 0.0 }).max(0.0);
        cards::pinned(ui, skin, st, caps, sid, &name, blocks, cards::CardRoom { body_max: body_cap, ask_floor, room: card_room });
        let queues = |ui: &mut egui::Ui, st: &mut UiState| {
            queue::show(ui, skin, st, sid, queued, queued_paused, caps.can_send);
            if !queued.is_empty() {
                ui.add_space(skin.sp(8.0));
            }
            queue::show_srv(ui, skin, st, sid, srv_queued, caps.can_send);
            if !srv_queued.is_empty() {
                ui.add_space(skin.sp(8.0));
            }
        };
        if queue_h > queue_room + 1.0 {
            skin.scroll(ui, egui::ScrollArea::vertical().id_salt(("dock_queue", sid)).max_height(queue_room).min_scrolled_height(queue_room).auto_shrink([false, true]), |ui| queues(ui, st));
        } else {
            queues(ui, st);
        }
        let used = ui.cursor().top() - top;
        // 字の欄が伸びてよい高さ: 残りから、箱の余白・下の1行・入力欄の下の知らせ（訳の1行）を引く。低い枠は入力欄が切れない所まで
        let text_max = (budget - used - skin.hit().max(super::skin::ICON_TILE) - 56.0).clamp((row_h + 4.0) * super::skin::INPUT_MIN_ROWS as f32, super::skin::INPUT_MAX_H);
        let fixed = if tight { est.tight } else { est.full } - est.field;
        let text_max = text_max.min((room - used - fixed).max(row_h + 4.0));
        let sug_room = (room - used - if tight { est.tight } else { est.full }).max(0.0);
        let measured = input::show(ui, skin, model, st, Some(sid), input::InputFit { text_max, sug_room, tight, slash_max });
        if st.input_h.insert(sid.to_owned(), (tight, measured)).is_none_or(|(t, h)| t != tight || (h - measured).abs() > 0.5) {
            ui.ctx().request_discard("入力欄の高さが変わった");
            ui.ctx().request_repaint();
        }
    });
}

/// 枠の四角を、隣り合う辺だけ `gap` の半分ずつ内へ寄せる（`total` の端に接している辺はそのまま）。
pub fn inset_for_gap(rect: egui::Rect, total: egui::Rect, gap: f32) -> egui::Rect {
    let h = gap / 2.0;
    let near = |a: f32, b: f32| (a - b).abs() < 0.5;
    egui::Rect::from_min_max(
        egui::pos2(rect.left() + if near(rect.left(), total.left()) { 0.0 } else { h }, rect.top() + if near(rect.top(), total.top()) { 0.0 } else { h }),
        egui::pos2(rect.right() - if near(rect.right(), total.right()) { 0.0 } else { h }, rect.bottom() - if near(rect.bottom(), total.bottom()) { 0.0 } else { h }),
    )
}

fn handle_state(r: &egui::Response) -> super::skin::HandleState {
    if r.dragged() {
        super::skin::HandleState::Drag
    } else if r.hovered() {
        super::skin::HandleState::Hover
    } else {
        super::skin::HandleState::Idle
    }
}

/// 境目（線・つかむ所）。線は1物理ピクセル・つかんでいる間と乗せている間は強い線。ドラッグで動かし、ダブルクリックで均等に戻す。
fn dividers(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, total: egui::Rect, n: usize, gap: f32) {
    let grab_w = gap.max(GRAB);
    let (nc, nr) = grid_of(n);
    let xs = col_edges(total, nc, &st.panes.cols);
    for (k, &x) in xs.iter().enumerate().take(nc).skip(1) {
        let grab = egui::Rect::from_min_max(egui::pos2(x - grab_w / 2.0, total.top()), egui::pos2(x + grab_w / 2.0, total.bottom()));
        let r = ui.interact(grab, ui.scope_id().with(("pane_divider_col", k)), egui::Sense::click_and_drag()).on_hover_and_drag_cursor(egui::CursorIcon::ResizeHorizontal);
        if r.double_clicked() {
            st.panes.equalize();
        } else if let (true, Some(p)) = (r.dragged(), r.interact_pointer_pos()) {
            st.panes.drag_col(k, p.x, total);
            ui.ctx().request_repaint();
        }
        skin.paint_pane_handle(ui.painter(), true, x, total.top(), total.bottom(), handle_state(&r));
    }
    if nr == 2 {
        let y = row_edges(total, nr, st.panes.row)[1];
        let grab = egui::Rect::from_min_max(egui::pos2(total.left(), y - grab_w / 2.0), egui::pos2(total.right(), y + grab_w / 2.0));
        let r = ui.interact(grab, ui.scope_id().with("pane_divider_row"), egui::Sense::click_and_drag()).on_hover_and_drag_cursor(egui::CursorIcon::ResizeVertical);
        if r.double_clicked() {
            st.panes.equalize();
        } else if let (true, Some(p)) = (r.dragged(), r.interact_pointer_pos()) {
            st.panes.drag_row(p.y, total);
            ui.ctx().request_repaint();
        }
        skin.paint_pane_handle(ui.painter(), false, y, total.left(), total.right(), handle_state(&r));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(w: f32, h: f32) -> egui::Rect {
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(w, h))
    }

    fn panes(n: usize) -> Panes {
        let mut p = Panes::new(Some("a".into()));
        for k in 1..n {
            p.insert_after_focus(Some(format!("s{k}")));
        }
        p
    }

    #[test]
    fn grid_is_one_then_a_row_then_two_by_two_and_fit_needs_360_each() {
        assert_eq!([1, 2, 3, 4].map(grid_of), [(1, 1), (2, 1), (3, 1), (2, 2)]);
        assert!(fits(1, 100.0, 100.0), "1枚はどんな窓でも");
        assert!(fits(2, 720.0, 100.0) && !fits(2, 719.0, 900.0));
        assert!(fits(3, 1080.0, 100.0) && !fits(3, 1079.0, 900.0));
        assert!(fits(4, 720.0, 560.0) && !fits(4, 719.0, 900.0) && !fits(4, 1600.0, 559.0), "4枚は 2×2＝幅 720・高さ 560");
        assert!(add_blocked_reason(1, 719.0, 900.0).unwrap().contains("360pt"));
        assert!(add_blocked_reason(1, 1000.0, 900.0).is_none());
        assert!(add_blocked_reason(4, 4000.0, 4000.0).unwrap().contains("4 枚"));
        assert!(add_blocked_reason(3, 1200.0, 500.0).unwrap().contains("高さ"));
    }

    #[test]
    fn rects_tile_the_area_with_no_gap_and_no_overlap() {
        let total = rect(1314.0, 872.0);
        for n in 1..=4 {
            let p = panes(n);
            let rs = pane_rects(total, n, &p.cols, p.row);
            assert_eq!(rs.len(), n);
            let area: f32 = rs.iter().map(|r| r.width() * r.height()).sum();
            assert!((area - total.width() * total.height()).abs() < 1.0, "n={n}: 面積 {area}");
            for (i, a) in rs.iter().enumerate() {
                assert!(total.contains_rect(*a), "n={n}: はみ出す {a:?}");
                for b in &rs[i + 1..] {
                    assert!(a.intersect(*b).area() < 0.5, "n={n}: 重なる {a:?} {b:?}");
                }
            }
        }
        // 4枚は 2×2・順は左上・右上・左下・右下
        let p = panes(4);
        let rs = pane_rects(total, 4, &p.cols, p.row);
        assert!(rs[0].top() == rs[1].top() && rs[2].top() == rs[3].top() && rs[0].left() == rs[2].left() && rs[1].left() == rs[3].left());
        assert!(rs[1].left() > rs[0].left() && rs[2].top() > rs[0].top());
    }

    #[test]
    fn adding_keeps_the_ratios_summing_to_one_and_closing_gives_the_share_back() {
        let mut p = panes(2);
        assert_eq!(p.cols.len(), 2);
        p.drag_col(1, 300.0, rect(1000.0, 800.0));
        let before = p.cols.clone();
        p.insert_after_focus(Some("x".into()));
        assert_eq!(p.cols.len(), 3);
        assert!((p.cols.iter().sum::<f32>() - 1.0).abs() < 1e-4);
        assert!((p.cols[p.focus] - 1.0 / 3.0).abs() < 1e-4, "足した枠は 1/3");
        // もとの2枚の比（の向き）は保つ
        let others: Vec<f32> = p.cols.iter().enumerate().filter(|(i, _)| *i != p.focus).map(|(_, c)| *c).collect();
        assert!((others[0] / others[1] - before[0] / before[1]).abs() < 1e-3, "{others:?} {before:?}");
        // 4枚（2×2）は均等・4枚から3枚へ戻ると均等な3列
        p.insert_after_focus(Some("y".into()));
        assert_eq!((p.cols.clone(), p.row), (vec![0.5, 0.5], 0.5));
        p.close(0);
        assert_eq!(p.list.len(), 3);
        assert!(p.cols.iter().all(|c| (c - 1.0 / 3.0).abs() < 1e-4));
        p.close(0);
        p.close(0);
        p.close(0);
        assert_eq!(p.list.len(), 1, "最後の1枚は閉じない");
        assert_eq!(p.cols, vec![1.0]);
    }

    #[test]
    fn dragging_a_divider_keeps_both_neighbours_at_360_or_more_and_leaves_the_rest() {
        let total = rect(1200.0, 800.0);
        let mut p = panes(3); // 400・400・400
        let w = |p: &Panes| pane_rects(total, 3, &p.cols, p.row).iter().map(|r| r.width()).collect::<Vec<_>>();
        p.drag_col(1, 0.0, total); // 左へ寄せすぎても、左の枠は 360
        let ws = w(&p);
        assert!((ws[0] - 360.0).abs() < 1.5 && (ws[0] + ws[1] - 800.0).abs() < 1.5 && (ws[2] - 400.0).abs() < 1.5, "{ws:?}");
        p.drag_col(1, 5000.0, total); // 右へ寄せすぎても、右の枠（真ん中の枠）は 360
        let ws = w(&p);
        assert!((ws[1] - 360.0).abs() < 1.5 && (ws[2] - 400.0).abs() < 1.5, "{ws:?}");
        p.equalize();
        assert!(w(&p).iter().all(|x| (x - 400.0).abs() < 1.5), "ダブルクリックで均等");
        // 2×2 の上下
        let mut q = panes(4);
        q.drag_row(0.0, total);
        assert!((q.row * total.height() - PANE_MIN_H).abs() < 1.0);
    }

    #[test]
    fn open_new_focuses_an_open_conversation_replaces_at_the_limit_and_inserts_after_focus() {
        let mut p = Panes::new(Some("a".into()));
        p.open_new("b".into(), true);
        assert_eq!((p.list.len(), p.focus, p.focused_sid()), (2, 1, Some("b")));
        p.open_new("a".into(), true);
        assert_eq!((p.list.len(), p.focus), (2, 0), "もう開いている会話は、その枠へ焦点が移るだけ");
        p.open_new("c".into(), true);
        assert_eq!(p.list.iter().map(|x| x.sid.clone().unwrap()).collect::<Vec<_>>(), ["a", "c", "b"], "焦点の枠の右に入る");
        p.open_new("d".into(), true);
        assert_eq!(p.list.len(), 4);
        let focused = p.focus;
        p.open_new("e".into(), true);
        assert_eq!((p.list.len(), p.focused_sid(), p.focus), (4, Some("e"), focused), "4枚の時は焦点の枠を置き換える");
        p.open_new("f".into(), false);
        assert_eq!((p.list.len(), p.focused_sid()), (4, Some("f")), "足せない時も置き換え");
        // 普通のクリックも、フォーカスの枠を置き換える（別の枠に開いていればそこへ移る）
        p.open("a".into());
        assert_eq!(p.focused_sid(), Some("a"));
    }

    #[test]
    fn closing_moves_focus_to_the_neighbour_and_watch_order_is_most_recent_focus_first() {
        let mut p = panes(3); // a, s2?, ... の順（足すたびにフォーカスの右へ）
        let ids: Vec<String> = p.list.iter().map(|x| x.sid.clone().unwrap()).collect();
        p.focus_at(0);
        p.focus_at(2);
        p.focus_at(1);
        assert_eq!(p.watch_order(), [ids[1].clone(), ids[2].clone(), ids[0].clone()]);
        p.close(1); // フォーカスの枠を閉じる→左隣
        assert_eq!(p.focus, 0);
        p.focus_at(1);
        p.close(0); // フォーカスより左を閉じる→番がずれても同じ枠
        assert_eq!(p.focused_sid(), Some(ids[2].as_str()));
        // 空の枠は追わない
        p.insert_after_focus(None);
        assert_eq!(p.watch_order().len(), 1);
    }

    #[test]
    fn neighbours_follow_the_grid_and_a_single_pane_has_no_swap() {
        assert!(swap_dirs(1, 0).is_empty(), "枠が1つの時は入れ替えを出さない");
        assert_eq!(swap_dirs(2, 0), [Dir::Right]);
        assert_eq!(swap_dirs(2, 1), [Dir::Left]);
        assert_eq!(swap_dirs(3, 1), [Dir::Left, Dir::Right]);
        // 2×2: 左上・右上・左下・右下
        assert_eq!(swap_dirs(4, 0), [Dir::Right, Dir::Down]);
        assert_eq!(swap_dirs(4, 1), [Dir::Left, Dir::Down]);
        assert_eq!(swap_dirs(4, 2), [Dir::Right, Dir::Up]);
        assert_eq!(swap_dirs(4, 3), [Dir::Left, Dir::Up]);
        assert_eq!((neighbor(4, 0, Dir::Down), neighbor(4, 3, Dir::Up), neighbor(3, 2, Dir::Right), neighbor(2, 0, Dir::Left)), (Some(2), Some(1), None, None));
        assert_eq!(neighbor(2, 5, Dir::Left), None, "範囲外の番");
    }

    #[test]
    fn drop_target_and_swap_pair_decide_what_a_drop_does() {
        let total = rect(1200.0, 800.0);
        let rs = pane_rects(total, 3, &equal(3), 0.5);
        assert_eq!(drop_target(&rs, egui::pos2(10.0, 10.0)), Some(0));
        assert_eq!(drop_target(&rs, egui::pos2(1190.0, 790.0)), Some(2));
        assert_eq!(drop_target(&rs, egui::pos2(-5.0, 10.0)), None, "枠の外");
        assert_eq!(drop_target(&rs, egui::pos2(600.0, 900.0)), None, "枠の外（下）");
        assert_eq!(swap_pair(0, Some(2), 3), Some((0, 2)));
        assert_eq!(swap_pair(1, Some(1), 3), None, "同じ枠に落とす");
        assert_eq!(swap_pair(1, None, 3), None, "枠の外で離す");
        assert_eq!(swap_pair(0, Some(1), 1), None, "枠が1つ");
        assert_eq!(swap_pair(0, Some(7), 3), None, "範囲外");
    }

    #[test]
    fn swapping_moves_the_contents_with_the_focus_and_keeps_widths_in_place_and_survives_a_restart() {
        let mut p = panes(3);
        p.drag_col(1, 500.0, rect(1200.0, 800.0));
        let cols = p.cols.clone();
        p.list[0].side_open = true;
        p.list[0].side_w = 555.0;
        let uid0 = p.list[0].uid;
        p.focus_at(0);
        let ids: Vec<String> = p.list.iter().map(|x| x.sid.clone().unwrap()).collect();
        assert!(p.swap(0, 2));
        assert_eq!(p.list.iter().map(|x| x.sid.clone().unwrap()).collect::<Vec<_>>(), [ids[2].clone(), ids[1].clone(), ids[0].clone()]);
        assert_eq!(p.focus, 2, "焦点は動かした枠について行く");
        assert!(p.list[2].side_open && p.list[2].side_w == 555.0 && p.list[2].uid == uid0, "サイドバーの開閉・幅など枠ごとの状態も一緒に動く");
        assert!(!p.list[0].side_open);
        assert_eq!(p.cols, cols, "境目の位置（枠の幅）は場所のまま");
        assert!(!p.swap(1, 1) && !p.swap(0, 3), "同じ枠・範囲外は何もしない");
        // フォーカスでない枠どうしの入れ替えではフォーカスはそのまま
        p.focus_at(1);
        p.swap(0, 2);
        assert_eq!(p.focus, 1);
        // 保存した並びに入れ替えが残る（再起動で戻る）
        assert_eq!(Panes::from_file(&p.to_file()).to_file().panes, p.to_file().panes);
        assert_eq!(p.to_file().panes[0].as_deref(), Some(ids[0].as_str()));
    }

    #[test]
    fn swapping_an_empty_pane_works_and_watch_order_follows_the_conversation() {
        let mut p = panes(2);
        p.insert_after_focus(None);
        let n = p.list.len();
        p.focus_at(0);
        p.focus_at(1);
        let before = p.watch_order();
        let empty = p.list.iter().position(|x| x.sid.is_none()).unwrap();
        p.swap(0, empty);
        assert!(p.list[0].sid.is_none() && p.list.len() == n);
        assert_eq!(p.watch_order(), before, "どの枠に出していても、追う順は会話ごと");
    }

    fn want() -> Want {
        Want::Exact(PRect::new(100, 100, 1000, 800), 100)
    }

    #[test]
    fn detaching_a_pane_makes_a_window_and_the_rest_keeps_its_widths_and_focus() {
        let mut p = panes(3);
        let ids: Vec<String> = p.list.iter().map(|x| x.sid.clone().unwrap()).collect();
        let uid1 = p.list[1].uid;
        p.focus_at(2);
        assert!(p.detach(1, want()));
        assert_eq!(p.list.len(), 2);
        assert_eq!(p.floats.len(), 1);
        assert_eq!(p.floats[0].pane.sid.as_deref(), Some(ids[1].as_str()));
        assert_eq!(p.floats[0].pane.uid, uid1, "枠の中身（名札・流れ・書きかけの欄）は窓へついて行く");
        assert_eq!(p.list.iter().map(|x| x.sid.clone().unwrap()).collect::<Vec<_>>(), [ids[0].clone(), ids[2].clone()]);
        assert!((p.cols.iter().sum::<f32>() - 1.0).abs() < 1e-4 && p.cols.len() == 2, "{:?}", p.cols);
        assert_eq!(p.focused_sid(), Some(ids[2].as_str()), "焦点は同じ会話のまま");
        // 同じ会話は2つ開かない: 枠にもウィンドウにも開いている物として数える・開こうとすればウィンドウを前へ出す
        assert!(p.holds(&ids[1]) && p.index_of(&ids[1]).is_none() && p.float_of(&ids[1]) == Some(0));
        p.open(ids[1].clone());
        assert_eq!(p.raise, Some(uid1), "窓にある会話を開こうとすると、その窓を前へ出す");
        assert_eq!(p.list.len(), 2, "枠は増えない");
        p.open_new(ids[1].clone(), true);
        assert_eq!(p.list.len(), 2, "新しい枠にも開かない");
        // 追う会話の順にウィンドウの会話も入る（最近フォーカスを当てた順）
        assert!(p.watch_order().contains(&ids[1]));
        p.touch_float(0);
        assert_eq!(p.watch_order()[0], ids[1], "窓が前に出ると、その会話が先");
    }

    #[test]
    fn detaching_the_only_pane_leaves_one_empty_pane_and_an_empty_or_over_the_limit_detach_is_refused() {
        let mut p = Panes::new(Some("a".into()));
        assert!(p.detach(0, want()));
        assert_eq!((p.list.len(), p.list[0].sid.clone(), p.floats.len()), (1, None, 1), "本体には空の枠が1枚残る");
        assert!(!p.detach(0, want()), "空の枠は出せない");
        // ウィンドウの上限
        let mut q = Panes::new(Some("s0".into()));
        for k in 1..=MAX_FLOATS {
            q.open(format!("s{k}"));
            assert!(q.detach(0, want()), "{k} 枚目");
        }
        q.open("last".into());
        assert_eq!(q.floats.len(), MAX_FLOATS);
        assert!(!q.detach(0, want()), "上限を越えては出せない");
    }

    #[test]
    fn closing_or_taking_a_float_and_dropping_sessions_keep_the_panes_consistent() {
        let mut p = panes(2);
        let sid = p.list[1].sid.clone().unwrap();
        p.detach(1, want());
        assert!(p.take_float(5).is_none());
        let pane = p.take_float(0).unwrap();
        assert_eq!(pane.sid.as_deref(), Some(sid.as_str()));
        assert!(p.floats.is_empty() && !p.holds(&sid), "閉じた会話はどの枠にも開いていない");
        // PC の登録を消した時は、その会話のウィンドウも閉じる
        p.open("x".into());
        p.detach(0, want());
        p.drop_where(|s| s == "x");
        assert!(p.floats.is_empty());
    }

    #[test]
    fn the_float_windows_are_saved_and_come_back_and_broken_or_duplicate_ones_are_dropped() {
        let mut p = panes(2);
        let moved = PRect::new(2200, 40, 3000, 700);
        p.detach(1, Want::Exact(PRect::new(100, 100, 900, 800), 150));
        p.floats[0].rect = Some(moved);
        p.floats[0].want = None;
        let f = p.to_file();
        assert_eq!(f.floats.len(), 1);
        assert_eq!((f.floats[0].rect, f.floats[0].scale), (moved, 150), "動かした後の位置を覚える");
        let q = Panes::from_file(&f);
        assert_eq!(q.floats.len(), 1);
        assert_eq!(q.floats[0].pane.sid, p.floats[0].pane.sid);
        assert_eq!(q.floats[0].want, Some(Want::Restore(moved, 150)), "戻す時に、今のモニターに見えるかを確かめる");
        assert_eq!(q.to_file(), f, "保存→読み→保存で変わらない");
        // 壊れた位置・空の会話・枠と同じ会話・同じ会話の2つ目は読まない
        let mut bad = f.clone();
        let tiled = bad.panes[0].clone().unwrap();
        bad.floats = vec![
            FloatFile { sid: String::new(), rect: moved, scale: 100, side_w: None },
            FloatFile { sid: "w1".into(), rect: PRect::new(0, 0, 0, 0), scale: 100, side_w: None },
            FloatFile { sid: tiled, rect: moved, scale: 100, side_w: None },
            FloatFile { sid: "w2".into(), rect: moved, scale: 100, side_w: None },
            FloatFile { sid: "w2".into(), rect: moved, scale: 100, side_w: None },
        ];
        let r = Panes::from_file(&bad);
        assert_eq!(r.floats.iter().map(|f| f.pane.sid.clone().unwrap()).collect::<Vec<_>>(), ["w2"]);
        // 前の版が書いた panes.json（floats が無い）も読める
        let old: PaneFile = serde_json::from_str(r#"{"version":1,"panes":["a"],"focus":0,"cols":[1.0],"row":0.5}"#).unwrap();
        assert!(old.floats.is_empty() && Panes::from_file(&old).floats.is_empty());
    }

    #[test]
    fn ui_state_detaches_a_pane_and_docks_it_back_into_an_empty_pane_or_a_new_one() {
        let mut st = UiState::new(Some("a".into()));
        st.panes.insert_after_focus(Some("b".into()));
        assert!(st.can_float(1) && st.detach_pane(1, want()));
        assert_eq!((st.pane_count(), st.float_count(), st.float_session(0)), (1, 1, Some("b")));
        assert_eq!(st.open_sessions(), ["a", "b"], "枠にも窓にも開いている会話（受け口の旗を会話ごとに出すのに使う）");
        // ウィンドウを戻す: 本体の枠が1枚だけなら新しい枠へ
        st.dock_float(0);
        assert_eq!((st.pane_count(), st.float_count()), (2, 0));
        assert_eq!(st.pane_session(1), Some("b"));
        assert!(st.raise_main, "戻したら本体の窓を前に出す");
        // 空の枠があればそこへ
        st.detach_pane(1, want());
        st.split_pane(0);
        assert_eq!(st.pane_session(1), None);
        st.dock_float(0);
        assert_eq!((st.pane_count(), st.pane_session(1)), (2, Some("b")), "空の枠に入る");
        // 空の枠・ウィンドウが無い・範囲外は何もしない
        assert!(!st.detach_pane(7, want()));
        st.dock_float(3);
        st.close_float(3);
    }

    #[test]
    fn a_minimized_window_counts_as_hidden_only_when_no_floating_chat_window_is_seen() {
        let mut st = UiState::new(Some("a".into()));
        st.panes.insert_after_focus(Some("b".into()));
        let shown = |_: isize| false;
        let gone = |_: isize| true;
        assert!(st.hidden_for_links(true, shown), "外の窓が無ければ、最小化＝隠れた");
        assert!(!st.hidden_for_links(false, gone));
        st.detach_pane(1, want());
        assert!(!st.hidden_for_links(true, gone), "取っ手がまだ分からない窓は見えていると数える");
        st.panes.floats[0].hwnd = 5;
        assert!(!st.hidden_for_links(true, shown), "外の窓が見えている間は隠れていない");
        assert!(st.hidden_for_links(true, gone), "外の窓も最小化したら隠れた");
        st.close_float(0);
        assert!(st.hidden_for_links(true, shown), "閉じたら隠れた");
        // 入り口（`main.rs`）がこの決め方を使っている
        assert!(include_str!("../main.rs").contains("self.ui.hidden_for_links("));
    }

    #[test]
    fn a_float_registers_swap_with_its_own_sidebar_and_is_live_unless_an_old_server_follows_a_newer_pane() {
        let mut st = UiState::new(Some("a".into()));
        st.panes.insert_after_focus(Some("b".into()));
        st.detach_pane(1, want());
        st.panes.floats[0].pane.side_open = true;
        st.panes.floats[0].pane.side_w = 555.0;
        // ウィンドウの枠を描く間だけ、その枠のサイドバーの値が入る（本体の枠が 1 枚でも）
        st.with_slot(Slot::Float(0), |st| {
            assert!(st.side_open && st.drawer_w == 555.0 && st.cur_focused);
        });
        assert!(!st.side_open && st.drawer_w != 555.0, "描き終われば戻る");
        let model = crate::model::Model::default();
        assert!(st.slot_is_live(&model, Slot::Float(0)) && st.slot_is_live(&model, Slot::Tiled(0)), "古い受け口の印が無ければ、どちらも新しくなる");
    }

    #[test]
    fn file_round_trip_and_a_broken_file_falls_back() {
        let mut p = panes(3);
        p.drag_col(1, 500.0, rect(1200.0, 800.0));
        p.focus_at(2);
        let f = p.to_file();
        let q = Panes::from_file(&f);
        assert_eq!(q.to_file(), f);
        // 比がおかしい・枠が多すぎる・フォーカスが範囲外でも落ちない
        let bad = PaneFile { version: 1, panes: (0..9).map(|i| Some(format!("s{i}"))).collect(), focus: 99, cols: vec![-1.0, f32::NAN], row: f32::NAN, floats: Vec::new(), screen_window: Some(ScreenWindowFile::default()), side_widths: vec![Some(-5.0), Some(f32::INFINITY), Some(1.0e9), Some(555.0)], remote: Default::default() };
        let r = Panes::from_file(&bad);
        assert_eq!((r.list.len(), r.focus, r.cols.len(), r.row), (4, 3, 2, 0.5));
        assert_eq!(r.cols, vec![0.5, 0.5]);
        assert_eq!(r.screen_window, None, "壊れた大きさは捨てる");
        assert_eq!(r.list.iter().map(|p| p.side_w).collect::<Vec<_>>(), [DRAWER_MIN, DRAWER_W, SIDE_W_MAX, 555.0], "読めない幅・外れた幅は収める");
    }
}
