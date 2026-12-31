//! 右のサイドバーの「画面共有」のタブと、別のウィンドウ（`screen_window.rs`）: 会話の PC の画面を映す。見るだけか、操作する（`screen_input.rs`）。
//! 画像は欄に縦横の比を保って収めるのが既定。Ctrl＋ホイール・＋／－／全体／100% で拡大し、ドラッグかホイールで見る所を動かす（置き方は `screen_geom`）。
//! 描いた所が「この PC を見ている」（`ScreenWatch`・欲しい画像の画素数と描いた画像の番号）と書き、見回り（`bridge/screen.rs`）がサーバーへ言う。
//! 古いサーバーには、拡大しても画面全体の画像（長い辺 2560 まで）を頼んで見える所を切り出す。範囲を頼めるサーバー（caps `pckeys`）には
//! 見える所だけを頼み、`parea` の範囲に置く（下に全体の画像を敷くので、動かしている間も白くならない）。
//! 描かなかった回（隠した・別のタブ・別の PC の会話・設定・最小化）は何も書かない＝見回りが「やめて」を言う。
//! 別のウィンドウが同じ PC を映している間の欄は、映さずに「ここに表示」を出す。
//! 映せない PC は、映さずに訳を出す。
//! どのウィンドウにも人の入力が無いまま設定の時間（`screen_idle_min`・「停止しない」もある）がたったら一時停止する（「再開」を押すか、欄を開き直すまで映さない）。
//! 見ている途中で相手がロックしても最後の画像が残る（撮れない間、サーバーが何も言わないため＝サーバーの側の限り）。

use super::UiState;
use super::panes::Slot;
use super::remote;
use super::screen_geom::{Layout, View, ZOOM_STEP, Zoom};
use super::screen_input::{self, Operate, PanelKey, Shot};
use super::screen_window::ScreenWin;
use super::skin::{BtnRole, Icon, Skin};
use crate::model::{Model, PcLink, Picture, ScreenOp, ScreenShare, ScreenState, ScreenWatch};
use eframe::egui::{self, RichText};
use pc_core::i18n::{t, tf};
use pc_core::proto::{Area, ROI_UNIT, VIEW_WIDTH_MAX, VIEW_WIDTH_MIN};
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

/// 毎秒の枚数を数える幅。
const FPS_WINDOW: Duration = Duration::from_secs(2);
/// これだけ同じ大きさを頼んでも小さい画像しか届かなければ、それが相手の画面の（届く限りの）大きさ。
const NATIVE_AFTER: Duration = Duration::from_millis(1500);
/// 画像をこれより大きく縮めて見せる所がある時は、細かい段（mipmap）を作る（字がちらつかない）。
const MIPMAP_RATIO: f32 = 1.5;

/// 見ている範囲だけを頼む時に周りに足す割合（少し動かしても空かない）。
const ROI_MARGIN: f32 = 0.1;

/// 全画面の取っ手（PC の名前の付いたカード）: 幅の下限と上限・高さ（指で操作している間は押せる高さに）・画面の上の端から空ける幅
/// （上の端そのものは相手の画面のまま押せる）・全画面にした直後に出しておく時間。
const HANDLE_W: f32 = 56.0;
const HANDLE_W_MAX: f32 = 240.0;
const HANDLE_H: f32 = 20.0;
const HANDLE_H_TOUCH: f32 = 24.0;
const HANDLE_GAP: f32 = 3.0;
const HANDLE_HINT: Duration = Duration::from_secs(3);
/// ポインターが上の端（この近さ）に `HANDLE_DWELL` 留まったら取っ手を出し、この近さにいる間は出したままにする。
const HANDLE_EDGE: f32 = 6.0;
const HANDLE_KEEP: f32 = 48.0;
const HANDLE_DWELL: Duration = Duration::from_millis(300);
/// 全画面で PC の名前を大きく出しておく時間。
const NAME_FOR: Duration = Duration::from_secs(3);
/// 全画面の終わり方の大きい案内を出しておく時間（全画面にした時・その後に操作を始めた時に 1 回）。
const FULL_HINT: Duration = Duration::from_secs(5);
/// ふだんも薄く出しておく細い棒（見るだけ・押しは相手へ通る）。
const THIN_W: f32 = 72.0;
const THIN_H: f32 = 6.0;
const THIN_GAP: f32 = 2.0;
/// 古いサーバーの知らせを出しておく時間（PC ごとに起動して 1 回）。
const OLD_SERVER_FOR: Duration = Duration::from_secs(10);
/// 名前の取っ手の横の「全画面を終了」は、出た直後のこの間の押しを受けない（相手の画面の上の端を押そうとした手が当たる）。
const EXIT_GUARD: Duration = Duration::from_millis(300);
/// 頼んだより小さい画像がこれだけ続いたら「回線に合わせて縮小中」（頼む大きさを替えた直後の前の画像は数えない）。
const SHRUNK_AFTER: Duration = Duration::from_millis(1500);

/// 画像の texture 1 枚。`covers`＝画像に写っている所（全体の 0..1）。
struct Tex {
    seq: u64,
    /// 細かい段（mipmap）を作った。
    mip: bool,
    handle: egui::TextureHandle,
    covers: egui::Rect,
}

/// PC ごとの画像: 全体の画像と、見ている範囲だけの画像（拡大の時・上に重ねる＝範囲を動かしている間も全体の画像が下にあって白くならない）。
#[derive(Default)]
struct Layers {
    whole: Option<Tex>,
    part: Option<Tex>,
}

fn unit() -> egui::Rect {
    egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0))
}

/// `parea` の「画像に写っている所」を全体の 0..1 に。
fn covers_of(area: Option<Area>) -> egui::Rect {
    let Some(a) = area else { return unit() };
    let [x, y, w, h] = a.part.map(|v| v as f32);
    let [fx, fy, fw, fh] = a.full.map(|v| v as f32);
    egui::Rect::from_min_size(egui::pos2((x - fx) / fw, (y - fy) / fh), egui::vec2(w / fw, h / fh))
}

fn is_whole(r: egui::Rect) -> bool {
    r.min.x <= 0.001 && r.min.y <= 0.001 && r.max.x >= 0.999 && r.max.y >= 0.999
}

/// PC ごとの届き方の控え。
#[derive(Default)]
struct Feed {
    /// 新しい画像を出した時（`FPS_WINDOW` の中だけ）。
    arrivals: VecDeque<Instant>,
    /// 今頼んでいる長い辺と、その大きさになった時。
    asked: Option<(u32, Instant)>,
    /// 今の画像の長い辺。
    long: u32,
    /// 相手の画面の（届く限りの）長い辺（分かるまでは None＝サーバーの上限）。
    native: Option<u32>,
    /// 前の回・この回に、大きく縮めて見せた所がある。
    shrunk: bool,
    shrunk_next: bool,
    /// 今の画像は動画の 1 枚。
    video: bool,
    /// 新しい画像を出した時と、その遅れ（ms・撮ってから出すまで）。`FPS_WINDOW` の中だけ。
    delays: VecDeque<(Instant, u32)>,
    /// 頼んだより小さい画像が続き始めた時。
    short_since: Option<Instant>,
}

impl Feed {
    fn native(&self) -> u32 {
        self.native.unwrap_or(VIEW_WIDTH_MAX)
    }

    /// 回の終わりに: 頼んだ大きさ `asked` と届いた画像から、相手の画面の大きさを覚える。
    fn learn(&mut self, asked: u32, now: Instant) {
        match self.asked {
            Some((a, since)) if a == asked => {
                if self.long > 0 && self.long + 2 < a && now.saturating_duration_since(since) >= NATIVE_AFTER {
                    self.native = Some(self.long);
                }
            }
            _ => self.asked = Some((asked, now)),
        }
        if self.native.is_some_and(|n| self.long > n) {
            self.native = None;
        }
    }

    /// 新しい画像を出した: 種類と遅れを覚える（`elapsed`＝画像を受け始めてから今まで・`age`＝サーバーが撮ってから送り始めるまで）。
    fn shown(&mut self, now: Instant, video: bool, age: Option<(Duration, u32)>) {
        self.arrivals.push_back(now);
        self.video = video;
        match age {
            Some((elapsed, sent)) => self.delays.push_back((now, sent.saturating_add(elapsed.as_millis().min(60_000) as u32))),
            None => self.delays.clear(),
        }
        while self.delays.front().is_some_and(|(at, _)| now.saturating_duration_since(*at) > FPS_WINDOW) {
            self.delays.pop_front();
        }
    }

    /// 直近の遅れの中央（分からなければ None）。
    fn delay(&self) -> Option<u32> {
        let mut v: Vec<u32> = self.delays.iter().map(|d| d.1).collect();
        v.sort_unstable();
        v.get(v.len() / 2).copied()
    }

    /// 頼んだ長い辺（相手の画面の画素を越えない分）`want` に対して、届いた画像の長い辺が小さい。返り値＝`SHRUNK_AFTER` 続いた・
    /// まだなら残りの時間。
    fn shrunk_by_server(&mut self, want: u32, now: Instant) -> (bool, Option<Duration>) {
        if self.long + 16 >= want * 19 / 20 {
            self.short_since = None;
            return (false, None);
        }
        let since = *self.short_since.get_or_insert(now);
        let left = SHRUNK_AFTER.saturating_sub(now.saturating_duration_since(since));
        (left.is_zero(), Some(left).filter(|d| !d.is_zero()))
    }

    fn per_second(&mut self, now: Instant) -> u32 {
        while self.arrivals.front().is_some_and(|at| now.saturating_duration_since(*at) > FPS_WINDOW) {
            self.arrivals.pop_front();
        }
        match self.arrivals.len() {
            0 => 0,
            n => ((n as f32 / FPS_WINDOW.as_secs_f32()).round() as u32).max(1),
        }
    }
}

/// 画面共有の欄の、画面の側の控え。
#[derive(Default)]
pub(crate) struct ScreenUi {
    /// この回に描いた PC（見回りが取り出す）。
    watch: HashMap<String, ScreenWatch>,
    /// PC ごとの画像の texture（同じ PC の欄が 2 つでも 1 組）。
    tex: HashMap<String, Layers>,
    /// この回の PC ごとの「全体を見せる時に欲しい長い辺」の一番大きい物（範囲の頼みが欄で違う時はこれで全体を頼む）。
    full_width: HashMap<String, u32>,
    /// PC ごとに選んだ画面の番号（覚えるのは起動している間だけ）。
    pub(super) mon: HashMap<String, u8>,
    /// 「リモート」のウィンドウの PC 選びと全画面の道具の控え。
    pub(super) remote: remote::Remote,
    /// 欄ごと・PC ごと・画面ごとの拡大と見ている所（起動している間だけ）と、その段を決めた時の相手の画面の大きさ。
    views: HashMap<(egui::Id, String, u8), (View, u32)>,
    /// PC ごと・画面ごとの届き方（画面の番号が違えば相手の大きさも違う）。
    feeds: HashMap<(String, u8), Feed>,
    /// 「別のウィンドウで開く」を押された PC（回の終わりの `screen_window::show` が取り出す）。
    pub(super) open_request: Option<String>,
    /// 別のウィンドウ（開いていなければ None・1 つだけ）。
    pub(super) window: Option<ScreenWin>,
    /// 本体が最小化で別のウィンドウが見えている印（`main.rs` の起こし方が見る）。
    pub(super) wake_window: Arc<AtomicBool>,
    /// 時計（None＝`Instant::now`・試験で差し替える）。
    clock: Option<Box<dyn Fn() -> Instant>>,
    /// 最後に人の入力があった時（欄を出した・再開した時も数える）。
    touched: Option<Instant>,
    /// 一時停止している（全部の欄で同じ）。
    paused: bool,
    /// 入力が無いまま一時停止するまでの時間（None＝停止しない）。映している相手の PC は自動でロックしないので、既定は有る。
    limit: Option<Duration>,
    /// この回の始めに全面の画面（設定・新しい会話・はじめに）だった。
    covered: bool,
    /// この回に欄を描いた。
    drawn: bool,
    /// 会話の画面なのに、どこにも欄が無い回があった。その後で押す・打つがあった（両方そろって欄が出たら「開き直した」）。
    gone: bool,
    acted: bool,
    /// 「操作する」の控え。
    pub(super) op: Operate,
    /// 古いサーバーの知らせを出し始めた時（PC ごと・起動している間だけ＝1 回）。
    old_told: HashMap<String, Instant>,
}

impl ScreenUi {
    /// 1 回の描きの始め。`idle_min`＝設定の時間（分・0＝停止しない）・`covered`＝全面の画面が出ている。
    pub(super) fn begin(&mut self, idle_min: u32, covered: bool) {
        self.watch.clear();
        self.full_width.clear();
        self.remote.list_shown = false;
        self.op.begin();
        self.drawn = false;
        self.limit = (idle_min > 0).then(|| Duration::from_secs(u64::from(idle_min) * 60));
        self.covered = covered;
    }

    /// 今のウィンドウ（viewport）に人の入力があれば数える（ウィンドウごとに、そのウィンドウの欄を描く前に呼ぶ）。
    /// 止める時間を越えた後の入力は、先に止めてから数える＝戻って触っただけでは再開しない。
    pub(super) fn input(&mut self, ctx: &egui::Context) {
        use egui::{Event, ImeEvent};
        let (moved, acted) = ctx.input(|i| {
            let moved = i.events.iter().any(|e| {
                matches!(e, Event::PointerMoved(_) | Event::MouseWheel { .. } | Event::Zoom(_) | Event::Text(_) | Event::Ime(ImeEvent::Commit(_)) | Event::Paste(_) | Event::Copy | Event::Cut)
            });
            let acted = i.events.iter().any(|e| {
                matches!(e, Event::PointerButton { .. } | Event::Key { pressed: true, .. } | Event::Touch { .. } | Event::AccessKitActionRequest(_))
            });
            (moved, acted)
        });
        let acted = acted || self.op.raw_typed();
        if !(moved || acted) {
            return;
        }
        self.settle();
        self.touched = Some(self.now());
        self.acted |= acted && self.gone;
    }

    /// 描き終わり: 時間が来ていれば一時停止する。見ていない PC の texture は捨てる（古い画面を残さない）。
    /// 全面の画面の開け閉めは欄の開き直しに数えない（設定を替えただけで再開しない）。
    pub(super) fn end(&mut self, ctx: &egui::Context, covered: bool) {
        if !self.drawn {
            self.gone |= !(self.covered || covered);
        } else if !self.paused {
            self.settle();
            if self.paused {
                ctx.request_repaint();
            }
        }
        if self.paused {
            self.watch.clear();
            self.op.next = None;
        }
        let now = self.now();
        self.op.end(ctx, now);
        self.tex.retain(|pc, _| self.watch.contains_key(pc));
        self.feeds.retain(|(pc, _), _| self.watch.contains_key(pc));
        for ((pc, mon), feed) in &mut self.feeds {
            let Some(w) = self.watch.get(pc) else { continue };
            if w.mon.unwrap_or(0) == *mon {
                feed.learn(w.width.clamp(VIEW_WIDTH_MIN, VIEW_WIDTH_MAX), now);
                feed.shrunk = std::mem::take(&mut feed.shrunk_next);
            } else {
                // 今映していない番号の画面: 覚えた大きさは残し、待ちと古い画像の大きさは捨てる（戻った時に前の画像で決めない）
                (feed.asked, feed.long) = (None, 0);
            }
        }
    }

    pub(super) fn paused(&self) -> bool {
        self.paused
    }

    pub(super) fn now(&self) -> Instant {
        self.clock.as_ref().map_or_else(Instant::now, |clock| clock())
    }

    /// 最後の入力から設定の時間がたっていたら一時停止する。
    fn settle(&mut self) {
        let now = self.now();
        self.paused |= self.limit.zip(self.touched).is_some_and(|(limit, at)| now.saturating_duration_since(at) >= limit);
    }

    pub(super) fn resume(&mut self) {
        (self.paused, self.touched) = (false, Some(self.now()));
    }

    /// 欄を描く所が呼ぶ。欄を開き直した（利用者が押して出した）時は再開する。つなぎ直し等で勝手に出直した時は再開しない。
    pub(super) fn appear(&mut self) {
        if std::mem::take(&mut self.gone) && std::mem::take(&mut self.acted) {
            self.resume();
        }
        let now = self.now();
        self.touched.get_or_insert(now);
        self.drawn = true;
    }

    /// 同じ PC の欄が 2 つなら、幅は大きい方。`full`＝全体を頼む時の長い辺・`part`＝見ている範囲と、その画像の長い辺。
    /// 欄で範囲が違えば、全体を頼む。
    fn note(&mut self, pc: &str, full: u32, part: Option<([u16; 4], u32)>, mon: Option<u8>, shown: Option<u64>) {
        let biggest = self.full_width.entry(pc.to_owned()).or_default();
        *biggest = (*biggest).max(full);
        let (roi, width) = part.map_or((None, full), |(roi, long)| (Some(roi), long));
        let first = !self.watch.contains_key(pc);
        let w = self.watch.entry(pc.to_owned()).or_default();
        if first {
            (w.roi, w.width) = (roi, width);
        } else if w.roi == roi {
            w.width = w.width.max(width);
        } else {
            (w.roi, w.width) = (None, *biggest);
        }
        (w.mon, w.shown) = (mon, w.shown.max(shown));
    }
}

impl UiState {
    /// この回に画面共有の欄を描いた PC（取り出すと空になる）。
    pub fn take_screen_watch(&mut self) -> HashMap<String, ScreenWatch> {
        std::mem::take(&mut self.screen.watch)
    }

    /// この回に画面共有の欄で打たれた操作（PC ごと・取り出すと空になる）。
    pub fn take_screen_ops(&mut self) -> HashMap<String, Vec<ScreenOp>> {
        self.screen.op.take()
    }

    /// この回に画面共有の欄を描いたか。
    pub fn screen_watching(&self) -> bool {
        !self.screen.watch.is_empty()
    }

    /// 画面のロックを見る回か（PC のターミナルが開いている・画面共有を見ている。ロックされたら閉じる・流すのをやめる）。
    pub fn needs_lock_watch(&self, term_open: bool) -> bool {
        term_open || self.screen_watching()
    }

    /// 欄の時計を差し替える（試験用）。
    pub fn set_screen_clock(&mut self, clock: Box<dyn Fn() -> Instant>) {
        self.screen.clock = Some(clock);
    }
}

fn note_line(ui: &mut egui::Ui, skin: &Skin, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).color(skin.text_muted)).wrap());
}

/// 枠の中の最小化（外へ出したウィンドウは、そのウィンドウの最小化を見る）。
fn minimized(ui: &egui::Ui, st: &UiState) -> bool {
    let own = ui.ctx().input(|i| i.viewport().minimized == Some(true));
    let float = match st.cur_slot {
        Some(Slot::Float(k)) => st.panes.floats.get(k).is_some_and(|f| f.hwnd != 0 && crate::winpos::is_minimized(f.hwnd)),
        _ => false,
    };
    own || float
}

/// どこに描くか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Place {
    Panel,
    /// 別のウィンドウ。
    Window { fullscreen: bool },
}

/// 欄の上のボタン。
#[derive(Clone, Copy)]
enum Tool {
    Out,
    In,
    Fit,
    Actual,
    Window,
    Fullscreen,
}

/// `pc`＝今の会話の PC。
pub(super) fn side(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState, pc: Option<&str>) {
    st.screen.appear();
    let Some(pc) = pc else { return note_line(ui, skin, t("screen.offline")) };
    body(ui, skin, model, st, pc, Place::Panel);
}

/// 欄・別のウィンドウの中身。返り値＝全画面の切り替えを押された。
pub(super) fn body(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState, pc: &str, place: Place) -> bool {
    let none = ScreenShare::default();
    let share = model.screens.get(pc).unwrap_or(&none);
    let elsewhere = place == Place::Panel && st.screen_window_shows(pc);
    if share.state == ScreenState::Ready && !st.screen.paused && !elsewhere {
        return view(ui, skin, model, st, pc, share, place);
    }
    // 全画面は余白の無い組み＝字とボタンは端から少し離す
    if place == (Place::Window { fullscreen: true }) {
        return egui::Frame::NONE.inner_margin(skin.margin_all(12.0)).show(ui, |ui| unavailable(ui, skin, model, st, pc, share, place)).inner;
    }
    unavailable(ui, skin, model, st, pc, share, place)
}

/// 画像を出さない時の中身（訳）。返り値＝全画面の切り替えを押された。
fn unavailable(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState, pc: &str, share: &ScreenShare, place: Place) -> bool {
    // 道具の行が無い＝ウィンドウには PC の切り替えと全画面の出口を別に置く
    let mut exit = false;
    if let Place::Window { fullscreen } = place {
        ui.horizontal_wrapped(|ui| {
            remote::switcher(ui, skin, model, st, pc, &[]);
            if fullscreen {
                exit = skin.btn(ui, true, t("screen.fullscreen_exit"), BtnRole::Normal).clicked();
            }
        });
        ui.add_space(skin.sp(6.0));
    }
    // ウィンドウは、つなぎ直している間（本体が最小化で閉じていた接続を張る間も）は「接続しています」
    let connecting = matches!(place, Place::Window { .. }) && model.pc(pc).is_some_and(|p| p.link == PcLink::Connecting);
    // ウィンドウ: 一時停止・切断の後は、勝手に操作にしない（映して、画像を押したら「操作する」）
    if matches!(place, Place::Window { .. }) {
        st.screen.remote.interrupted(pc, connecting);
    }
    match share.state {
        ScreenState::Own => note_line(ui, skin, t("screen.own")),
        ScreenState::Offline | ScreenState::Cut if connecting => note_line(ui, skin, t("screen.connecting")),
        ScreenState::Offline => note_line(ui, skin, t("screen.offline")),
        ScreenState::Cut => note_line(ui, skin, t("screen.cut")),
        ScreenState::Old => note_line(ui, skin, t("screen.old")),
        ScreenState::Ready if st.screen.paused => paused(ui, skin, st),
        ScreenState::Ready => in_window(ui, skin, st),
    }
    exit
}

/// 同じ PC を別のウィンドウが映している間の欄: 映さず（見ている数に入れず）、ウィンドウを前へ出すボタンと、欄へ戻すボタンを出す。
fn in_window(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState) {
    note_line(ui, skin, t("screen.in_window"));
    ui.add_space(skin.sp(6.0));
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(skin.sp(4.0), skin.sp(4.0));
        if skin.btn(ui, true, t("screen.to_front"), BtnRole::Normal).clicked() {
            st.raise_screen_window();
            ui.ctx().request_repaint();
        }
        if skin.btn(ui, true, t("screen.show_here"), BtnRole::Normal).clicked() {
            st.screen.window = None;
            ui.ctx().request_repaint();
        }
    });
}

/// 一時停止の間: 訳と「再開」。何も描き直しを頼まない。
fn paused(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState) {
    note_line(ui, skin, t("screen.paused"));
    ui.add_space(skin.sp(6.0));
    if skin.btn(ui, true, t("screen.resume"), BtnRole::Normal).clicked() {
        st.screen.resume();
        ui.ctx().request_repaint();
    }
}

fn labeled(r: egui::Response, enabled: bool, label: &'static str) -> egui::Response {
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
    r.on_hover_text(label)
}

/// 欄の上の行の 1 つ分。`Pan` は 4 つで 1 組（途中で折れない）。
#[derive(Clone, Copy)]
enum Item {
    /// ウィンドウの PC の名前（押すと PC の一覧・画面の番号）。
    Pc,
    View,
    Operate,
    Fit,
    Actual,
    Out,
    In,
    Keys,
    Paste,
    /// 画面の番号と、今出ている画面か。
    Monitor(u8, bool),
    Window,
    Fullscreen,
    Pan,
}

const PANS: [(&str, &str, egui::Vec2); 4] = [("←", "screen.pan_left", egui::vec2(1.0, 0.0)), ("↑", "screen.pan_up", egui::vec2(0.0, 1.0)), ("↓", "screen.pan_down", egui::vec2(0.0, -1.0)), ("→", "screen.pan_right", egui::vec2(-1.0, 0.0))];

/// 行の状態（見た目と押せるかを決める）。
struct Bar<'a> {
    model: &'a Model,
    /// ウィンドウの PC の名前のボタンの字。
    pc_name: String,
    key: &'a PanelKey,
    share: &'a ScreenShare,
    zoom: Zoom,
    /// 画像がある（拡大のボタンが押せる）。
    have: bool,
    /// 「操作する」を選んでいる。
    on: bool,
    /// 画面の番号と出ているか（2 枚以上の時だけ）。
    monitors: Vec<(u8, bool)>,
    place: Place,
}

/// 押された物（拡大・移動は呼ぶ側が当てる）。
#[derive(Default)]
struct Pressed {
    tool: Option<Tool>,
    pan: Option<egui::Vec2>,
}

impl Bar<'_> {
    fn label(&self, item: Item) -> String {
        match item {
            Item::Pc => self.pc_name.clone(),
            Item::View => t("screen.view_mode").to_owned(),
            Item::Operate => t("screen.operate_mode").to_owned(),
            Item::Fit => t("screen.zoom_fit").to_owned(),
            Item::Actual => "100%".to_owned(),
            Item::Out => "－".to_owned(),
            Item::In => "＋".to_owned(),
            Item::Keys => t("screen.send_keys").to_owned(),
            Item::Paste => t("screen.paste_local").to_owned(),
            Item::Monitor(n, _) => tf("screen.monitor", &[("n", &n.to_string())]),
            Item::Window => t("screen.window").to_owned(),
            Item::Fullscreen => t(if self.place == (Place::Window { fullscreen: true }) { "screen.fullscreen_exit" } else { "screen.fullscreen" }).to_owned(),
            Item::Pan => PANS[0].0.to_owned(),
        }
    }

    /// 行にいつも並べる物（前と後ろ）。ウィンドウはよく使う順（PC の名前・見る／操作する・全体／100%、後ろに全画面）。
    fn fixed(&self) -> (&'static [Item], &'static [Item]) {
        if matches!(self.place, Place::Window { .. }) {
            (&[Item::Pc, Item::View, Item::Operate, Item::Fit, Item::Actual], &[Item::Fullscreen])
        } else {
            (&[Item::View, Item::Operate, Item::Fit, Item::Actual], &[])
        }
    }

    /// 行に入る分だけ並べて、残りは「⋯」へ入れる物。`zoomed`＝拡大している（操作中は見る所を動かすボタン）。
    fn optional(&self, zoomed: bool) -> Vec<Item> {
        let mut optional = vec![Item::Out, Item::In];
        if self.on {
            optional.extend([Item::Keys, Item::Paste]);
        }
        // ウィンドウの画面の番号は PC の名前の中
        if !matches!(self.place, Place::Window { .. }) {
            optional.extend(self.monitors.iter().map(|&(n, shown)| Item::Monitor(n, shown)));
            optional.push(Item::Window);
        }
        if self.on && zoomed {
            optional.push(Item::Pan);
        }
        optional
    }

    /// ボタンの幅の見積もり（行に並べるか「⋯」へ入れるかを決める）。
    fn width(&self, ui: &egui::Ui, skin: &Skin, item: Item) -> f32 {
        let font = egui::TextStyle::Button.resolve(ui.style());
        let size = ui.painter().layout_no_wrap(self.label(item), font, egui::Color32::PLACEHOLDER).size();
        let text = size.x;
        // PC の名前は画像つきのボタン（`Skin::icon_text_btn` の幅）
        if matches!(item, Item::Pc) {
            return text + size.y * 0.9 + 6.0 + 24.0;
        }
        let pad =if skin.double_edge() { ui.spacing().button_padding.x.max(10.0) } else { ui.spacing().button_padding.x };
        let one = text + 2.0 * pad + 1.0;
        if matches!(item, Item::Pan) { 4.0 * one + 3.0 * skin.sp(4.0) } else { one }
    }

    /// 1 つ分を描いて、押されたら当てる。返り値＝押したらメニューを閉じる物を押した。
    fn draw(&self, ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, item: Item, out: &mut Pressed) -> bool {
        let label = self.label(item);
        let (have, on, share) = (self.have, self.on, self.share);
        // ウィンドウで選んだ「見る／操作する」は、PC ごとに覚える（次にその PC を選んだ時の初めの形）
        let remember = matches!(self.place, Place::Window { .. });
        match item {
            Item::Pc => remote::switcher(ui, skin, self.model, st, &self.key.1, &self.monitors),
            Item::View => {
                let r = skin.toggle_btn(ui, true, !on, label);
                if r.clicked() && remember {
                    st.remote_prefer(&self.key.1, true);
                }
                if r.clicked() && on {
                    screen_input::set_mode(ui, st, self.key, false);
                    return true;
                }
            }
            Item::Operate => {
                let r = skin.toggle_btn(ui, share.keys, on, label);
                let r = if share.keys { r } else { r.on_disabled_hover_text(t("screen.need_update")) };
                if r.clicked() && remember {
                    st.remote_prefer(&self.key.1, false);
                }
                if r.clicked() && !on {
                    screen_input::set_mode(ui, st, self.key, true);
                    return true;
                }
            }
            Item::Fit => {
                if skin.toggle_btn(ui, have, have && self.zoom == Zoom::Fit, label).clicked() {
                    out.tool = Some(Tool::Fit);
                }
            }
            Item::Actual => {
                if skin.toggle_btn(ui, have, have && self.zoom == Zoom::Scale(1.0), label).clicked() {
                    out.tool = Some(Tool::Actual);
                }
            }
            Item::Out => {
                if labeled(skin.btn(ui, have, label, BtnRole::Normal), have, t("screen.zoom_out")).clicked() {
                    out.tool = Some(Tool::Out);
                }
            }
            Item::In => {
                if labeled(skin.btn(ui, have, label, BtnRole::Normal), have, t("screen.zoom_in")).clicked() {
                    out.tool = Some(Tool::In);
                }
            }
            Item::Keys => {
                let resp = skin.btn(ui, !share.blocked, label, BtnRole::Normal);
                egui::Popup::menu(&resp).show(|ui| {
                    ui.set_max_width(260.0);
                    keys(ui, skin, st, self.key);
                });
            }
            Item::Paste => {
                if skin.btn(ui, !share.blocked, label, BtnRole::Normal).clicked() {
                    screen_input::paste_local(ui, st, self.key);
                    return true;
                }
            }
            Item::Monitor(n, shown) => {
                // 押された形のボタン（出ている画面）をもう一度押しても何もしない
                if skin.toggle_btn(ui, true, shown, label).clicked() && !shown {
                    st.screen.mon.insert(self.key.1.clone(), n);
                    ui.ctx().request_repaint();
                    return true;
                }
            }
            Item::Window => {
                if skin.btn(ui, true, label, BtnRole::Normal).clicked() {
                    out.tool = Some(Tool::Window);
                    return true;
                }
            }
            Item::Fullscreen => {
                if skin.btn(ui, true, label, BtnRole::Normal).clicked() {
                    out.tool = Some(Tool::Fullscreen);
                    return true;
                }
            }
            Item::Pan => {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = skin.sp(4.0);
                    for (glyph, hover, dir) in PANS {
                        let r = skin.btn(ui, true, glyph, BtnRole::Normal);
                        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, t(hover)));
                        if r.on_hover_text(t(hover)).clicked() {
                            out.pan = Some(dir);
                        }
                    }
                });
            }
        }
        false
    }
}

/// 「キーを送る」のキーを並べる。
fn keys(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, key: &PanelKey) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(skin.sp(4.0), skin.sp(4.0));
        for (i, (label, ..)) in screen_input::MENU_KEYS.iter().enumerate() {
            if skin.btn(ui, true, *label, BtnRole::Normal).clicked() {
                screen_input::send_menu_key(st, key, i);
                ui.close();
            }
        }
    });
}

/// 欄の上の行。よく使う「見る／操作する」「全体・100%」はいつも出し、ほかは 1 行に収まる分だけ並べて、残りは「⋯」のメニューへ。
/// `zoomed`＝拡大している（操作中は見る所を動かすボタンを出す）。
fn tool_row(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, bar: &Bar<'_>, zoomed: bool) -> Pressed {
    let mut out = Pressed::default();
    let gap = skin.sp(4.0);
    let (lead, tail) = bar.fixed();
    let optional = bar.optional(zoomed);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
        let avail = ui.available_width();
        let used: f32 = lead.iter().chain(tail).map(|&i| bar.width(ui, skin, i) + gap).sum::<f32>() - gap;
        let widths: Vec<f32> = optional.iter().map(|&i| bar.width(ui, skin, i) + gap).collect();
        let mut shown = if used + widths.iter().sum::<f32>() <= avail {
            optional.len()
        } else {
            let mut budget = avail - used - gap - skin.hit();
            widths.iter().take_while(|w| {
                budget -= **w;
                budget >= 0.0
            }).count()
        };
        // －と＋は離さない
        if shown > 0 && matches!(optional.get(shown), Some(Item::In)) {
            shown -= 1;
        }
        for &item in lead.iter().chain(&optional[..shown]).chain(tail) {
            bar.draw(ui, skin, st, item, &mut out);
        }
        let rest = &optional[shown..];
        if rest.is_empty() {
            return;
        }
        let more = skin.icon_tile_sized(ui, true, None, Icon::More, t("conv.more"), skin.hit()).on_hover_text(t("conv.more_hover"));
        egui::Popup::menu(&more).id(ui.scope_id().with("screen_more")).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
            ui.set_max_width(260.0);
            // 低いウィンドウ・大きい字では、ウィンドウに収まる高さで中を送る
            let tall = (ui.ctx().content_rect().height() - skin.hit()).max(skin.hit() * 4.0);
            skin.scroll(ui, egui::ScrollArea::vertical().id_salt("screen_more_scroll").max_height(tall), |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
                ui.horizontal_wrapped(|ui| {
                    for &item in rest.iter().filter(|i| !matches!(i, Item::Keys | Item::Pan)) {
                        if bar.draw(ui, skin, st, item, &mut out) {
                            ui.close();
                        }
                    }
                });
                if rest.iter().any(|i| matches!(i, Item::Pan)) {
                    bar.draw(ui, skin, st, Item::Pan, &mut out);
                }
                if rest.iter().any(|i| matches!(i, Item::Keys)) {
                    ui.add(egui::Label::new(RichText::new(t("screen.send_keys")).small().color(skin.text_muted)));
                    ui.add_enabled_ui(!bar.share.blocked, |ui| keys(ui, skin, st, bar.key));
                }
            });
        });
    });
    ui.add_space(skin.sp(6.0));
    out
}

/// 今の映り方（大きさ・毎秒の枚数・倍率・拡大部分）。
fn status_text(st: &mut UiState, key: &(String, u8), zoom: Zoom, size: [usize; 2], part: bool, video: Option<bool>, route: (bool, bool)) -> String {
    let now = st.screen.now();
    let fps = st.screen.feeds.get_mut(key).map_or(0, |f| f.per_second(now));
    let (moving, delay) = st.screen.feeds.get(key).map_or((false, None), |f| (f.video, f.delay()));
    let (w, h) = (size[0].to_string(), size[1].to_string());
    let mut s = match fps {
        0 => tf("screen.status_idle", &[("w", &w), ("h", &h)]),
        n => tf("screen.status", &[("w", &w), ("h", &h), ("n", &n.to_string())]),
    };
    if let Zoom::Scale(z) = zoom {
        s.push_str(&tf("screen.status_zoom", &[("p", &format!("{:.0}", z * 100.0))]));
    }
    if part {
        s.push_str(t("screen.status_part"));
    }
    // 動画で送れるサーバーの時だけ、種類を言う
    match video {
        _ if moving => s.push_str(t("screen.status_video")),
        Some(true) => s.push_str(t("screen.status_still")),
        Some(false) => s.push_str(t("screen.status_no_video")),
        None => {}
    }
    if let Some(ms) = delay {
        s.push_str(&tf("screen.status_delay", &[("ms", &ms.to_string())]));
    }
    let (tailscale, shrunk) = route;
    if tailscale {
        s.push_str(t("screen.status_tailscale"));
    }
    if shrunk {
        s.push_str(t("screen.status_shrunk"));
    }
    s
}

/// 欄の知らせの 1 つ分（`row`＝前の字と別の行にする）。
struct Line {
    text: String,
    color: egui::Color32,
    row: bool,
}

/// 操作の様子・サーバーの断り・古いサーバーの訳（映り方の字は呼ぶ側が足す）。`quiet`＝全画面で道具を隠している間: 断りの知らせだけ。
#[allow(clippy::too_many_arguments)]
fn lines(ui: &egui::Ui, skin: &Skin, st: &mut UiState, panel: &PanelKey, share: &ScreenShare, on: bool, status: Option<String>, quiet: bool) -> Vec<Line> {
    let mut out = Vec::new();
    if on && (share.blocked || !quiet) {
        let (key, color) = if share.blocked {
            ("screen.op_blocked", skin.danger)
        } else if st.screen.op.operating(panel) {
            ("screen.operating", skin.accent_text)
        } else {
            ("screen.click_to_operate", skin.text_muted)
        };
        out.push(Line { text: t(key).to_owned(), color, row: true });
    }
    // 相手の日本語入力の「あ/A」は全画面でも出す（打った字がどう入るかが決まる）
    if let Some(mark) = screen_input::ime_mark(st, panel, share) {
        out.push(Line { text: mark.to_owned(), color: skin.text_main, row: false });
    }
    if let Some(s) = status.filter(|_| !quiet) {
        out.push(Line { text: s, color: skin.text_muted, row: false });
    }
    // 初めての案内は困り事ではないので、赤くしない
    out.extend(screen_input::notes(ui, st, panel, share).into_iter().map(|k| Line { text: t(k).to_owned(), color: if k == "screen.keys_hint" { skin.text_main } else { skin.danger }, row: true }));
    if !share.keys && !quiet {
        out.push(Line { text: t("screen.need_update").to_owned(), color: skin.text_muted, row: true });
    }
    if share.outdated {
        let now = st.screen.now();
        let at = *st.screen.old_told.entry(panel.1.clone()).or_insert(now);
        if let Some(left) = OLD_SERVER_FOR.checked_sub(now.saturating_duration_since(at)).filter(|d| !d.is_zero()) {
            out.push(Line { text: t("screen.old_server").to_owned(), color: skin.text_main, row: true });
            ui.ctx().request_repaint_after(left);
        }
    }
    out
}

/// 知らせを画像に重ねて出す（場所を取らない＝出たり消えたりしても画像は動かない）。画像の下に空きがあればそこへ、無ければ画像の下の端の上へ。
/// 押しは通す（字はホバーだけを受ける）。画像の上に重なる時にポインターを乗せると消える（下のタスクバーが見える）。
fn overlay(ui: &mut egui::Ui, skin: &Skin, area: egui::Rect, visible: egui::Rect, lines: &[Line]) {
    if lines.is_empty() {
        return;
    }
    let (pad, gap) = (skin.sp(4.0), skin.sp(8.0));
    let font = egui::TextStyle::Small.resolve(ui.style());
    let wrap = (area.width() - 2.0 * pad).max(40.0);
    let mut placed = Vec::new();
    let (mut x, mut y, mut row_h, mut width) = (0.0_f32, 0.0_f32, 0.0_f32, 0.0_f32);
    for line in lines {
        let galley = ui.painter().layout(line.text.clone(), font.clone(), line.color, wrap);
        if x > 0.0 && (line.row || x + galley.size().x > wrap) {
            (x, y, row_h) = (0.0, y + row_h + 2.0, 0.0);
        }
        placed.push((egui::vec2(x, y), galley.clone(), line));
        row_h = row_h.max(galley.size().y);
        width = width.max(x + galley.size().x);
        x += galley.size().x + gap;
    }
    let height = y + row_h;
    let below = visible.bottom() + pad + height + 2.0 <= area.bottom();
    let top = if below { visible.bottom() + pad } else { (visible.bottom() - height - pad).max(area.top()) };
    let origin = egui::pos2(area.left() + pad, top);
    let back = egui::Rect::from_min_size(origin, egui::vec2(width, height)).expand2(egui::vec2(pad, 2.0));
    let hidden = ui.input(|i| i.pointer.latest_pos()).is_some_and(|p| back.contains(p) && visible.contains(p));
    if !hidden {
        ui.painter().rect_filled(back, egui::CornerRadius::same(skin.rounding), skin.bg_elev.gamma_multiply(0.9));
    }
    for (n, (at, galley, line)) in placed.into_iter().enumerate() {
        let rect = egui::Rect::from_min_size(origin + at, galley.size());
        if !hidden {
            ui.painter().galley(rect.min, galley, line.color);
        }
        let r = ui.interact(rect, ui.scope_id().with(("screen_overlay", n)), egui::Sense::hover());
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &line.text));
    }
}

/// Ctrl＋ホイール（指の開閉も）で拡大、ドラッグかホイールで見る所を動かす（「見る」の時だけ）。
fn pan_and_zoom(ui: &mut egui::Ui, response: &egui::Response, layout: &Layout, view: &mut View) {
    if let Some(at) = response.hover_pos() {
        let (zoom, scroll) = ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta()));
        if zoom != 1.0 {
            *view = layout.zoom_to(layout.stepped(zoom), at);
            ui.ctx().request_repaint();
        } else if scroll != egui::Vec2::ZERO && layout.overflows() {
            *view = layout.pan(*view, scroll);
            ui.input_mut(|i| i.smooth_scroll_delta = egui::Vec2::ZERO);
            ui.ctx().request_repaint();
        }
    }
    if response.dragged() && layout.overflows() {
        *view = layout.pan(*view, response.drag_delta());
        ui.ctx().request_repaint();
    }
    if layout.overflows() {
        response.clone().on_hover_and_drag_cursor(if response.dragged() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
    }
}

fn view(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState, pc: &str, share: &ScreenShare, place: Place) -> bool {
    // 画面が 2 枚以上の PC は、どれを映すか選べる（選ぶまでは主の画面）
    let chosen = |st: &UiState| st.screen.mon.get(pc).copied().filter(|n| share.monitors.iter().any(|m| m.num == *n));
    let before = chosen(st);
    let window = matches!(place, Place::Window { .. });
    let full_window = place == (Place::Window { fullscreen: true });
    // ウィンドウの欄の名前は固定（全画面の切り替えで組みが替わっても「操作する」と拡大が続く）
    let scope = if window { egui::Id::NULL.with("tact_remote_window") } else { ui.scope_id() };
    // 欄の外を押したら「見る」へ戻す
    let panel: PanelKey = (scope, pc.to_owned());
    screen_input::presses(ui, st, &panel);
    st.screen.op.seen.insert(panel.clone());
    st.screen.op.set_raw(pc, share.raw);
    if share.blocked {
        st.screen.op.blocked.insert(pc.to_owned());
    } else {
        st.screen.op.blocked.remove(pc);
    }
    let max_side = ui.ctx().input(|i| i.max_texture_side);
    // 画面の番号 `mon` の画像と、拡大の今の形。画面を替えた直後の、前の画面の画像は出さない・数えない（押した回はどのサーバーでも・その後は範囲を言うサーバーだけ分かる）
    let shown = |st: &UiState, mon: Option<u8>| {
        let key = (scope, pc.to_owned(), mon.unwrap_or(0));
        let feed_key = (pc.to_owned(), mon.unwrap_or(0));
        let picture = share.picture.latest().filter(|p| mon == before && p.image.width().max(p.image.height()) <= max_side && p.area.is_none_or(|a| a.mon == mon));
        let remote = picture.as_ref().and_then(|p| p.area);
        // 相手の画面の大きさ: 範囲を言うサーバーなら確か・言わないサーバーは届いた画像から覚える
        let native = remote.map_or_else(|| st.screen.feeds.get(&feed_key).map_or(VIEW_WIDTH_MAX, Feed::native), |a| a.full[2].max(a.full[3]) as u32);
        let look = st.screen.views.get(&key).map_or_else(View::default, |(view, was)| view.rebased(*was, native));
        (key, feed_key, picture, remote, native, look)
    };
    let (.., first_picture, _, _, first_look) = shown(st, before);
    // ウィンドウ: PC を選んだ時は、画像が出たら「操作する」。自動で映した・戻った時は、画像を押すと「操作する」（`Remote::begin_for`）
    let begin = if window {
        let may_control = share.keys && !st.remote_view_only(pc);
        let now = st.screen.now();
        st.screen.remote.begin_for(pc, now, first_picture.is_some(), may_control)
    } else {
        remote::Begin::Keep
    };
    if begin == remote::Begin::Operate {
        st.screen.op.modes.insert(panel.clone());
        st.screen.op.focus_request = Some(panel.clone());
    }
    let offer = begin == remote::Begin::Offer && !share.blocked && !st.screen.op.modes.contains(&panel);
    let on = share.keys && st.screen.op.modes.contains(&panel);
    if !share.keys {
        st.screen.op.modes.remove(&panel);
    }
    let bar = Bar {
        model,
        pc_name: if window { remote::switcher_text(model, st, pc) } else { String::new() },
        key: &panel,
        share,
        zoom: first_look.zoom,
        have: first_picture.is_some(),
        on,
        monitors: if share.monitors.len() >= 2 { share.monitors.iter().map(|m| (m.num, before.map_or(m.primary, |n| n == m.num))).collect() } else { Vec::new() },
        place,
    };
    // 全画面は道具の行を出さず、上の端の取っ手を押した時だけ重ねて出す
    let zoomed = first_look.zoom != Zoom::Fit;
    let Pressed { tool, pan } = if full_window { fullscreen_bar(ui, skin, st, &bar, zoomed) } else { tool_row(ui, skin, st, &bar, zoomed) };
    let operate = share.keys && st.screen.op.modes.contains(&panel);
    // 押した回から新しい番号で見る
    let mon = chosen(st);
    let (key, feed_key, picture, remote, native, mut look) = shown(st, mon);
    let size = picture.as_ref().map(|p| p.image.resolution());
    let covers = covers_of(remote);
    let mut fullscreen = false;
    if matches!(tool, Some(Tool::Window)) {
        st.screen.open_request = Some(pc.to_owned());
        ui.ctx().request_repaint();
    } else if matches!(tool, Some(Tool::Fullscreen)) {
        fullscreen = true;
    }

    let area = ui.available_rect_before_wrap();
    let hidden = minimized(ui, st) || (matches!(place, Place::Window { .. }) && st.screen_window_minimized());
    let seen = ui.is_rect_visible(area) && area.width() >= 1.0 && area.height() >= 1.0 && !hidden;
    let ppp = ui.ctx().pixels_per_point();
    // 全体の形と、全体の画像の大きさ（1:1 にそろえる）。見ている範囲だけの画像の時は全体の画像の大きさは無い
    let shape = size.map(|[w, h]| {
        let aspect = remote.map_or(w as f32 / h.max(1) as f32, |a| a.full[2] as f32 / a.full[3].max(1) as f32);
        (aspect, is_whole(covers).then_some([w, h]))
    });
    // ウィンドウは画像を上下の真ん中にも置く（欄は上に詰める）
    let lay = |view: View| shape.map(|(aspect, whole)| Layout::new(area, aspect, ppp, native, view, whole).vertically_centered(window));
    let mut layout = lay(look);
    if let (Some(l), Some(tool)) = (&layout, tool) {
        let to = match tool {
            Tool::Out => Some(l.stepped(1.0 / ZOOM_STEP)),
            Tool::In => Some(l.stepped(ZOOM_STEP)),
            Tool::Fit => Some(Zoom::Fit),
            Tool::Actual => Some(Zoom::Scale(1.0)),
            Tool::Window | Tool::Fullscreen => None,
        };
        if let Some(zoom) = to {
            look = l.zoom_centered(zoom);
            layout = lay(look);
            ui.ctx().request_repaint();
        }
    }
    // 操作中の小さなボタンで見る所を動かす
    if let (Some(l), Some(dir)) = (&layout, pan) {
        look = l.pan(look, dir * l.area.size() * screen_input::PAN_STEP);
        layout = lay(look);
        ui.ctx().request_repaint();
    }
    // 見えている所の四角を先に取って、拡大・移動を当ててから描く（フォーカスが続くように、画像の名札は欄と PC で決める）
    let id = scope.with(("screen_picture", pc));
    let response = layout.map(|l| {
        // ウィンドウは画像のある所そのもの（左右の真ん中に置いた画像と、押せる所をそろえる）
        let rect = if window { ui.allocate_rect(l.visible(), egui::Sense::hover()).rect } else { ui.allocate_exact_size(l.visible().size(), egui::Sense::hover()).0 };
        ui.interact(rect, id, egui::Sense::click_and_drag())
    });
    if let (Some(response), Some(l), false) = (&response, &layout, operate) {
        let before = look;
        pan_and_zoom(ui, response, l, &mut look);
        if look != before {
            layout = lay(look);
        }
    }
    st.screen.views.insert(key, (look, native));
    // 頼むのは画面全体の画像の長い辺（拡大した分は大きく・まだ画像が無い間は欄の幅）。範囲を頼めるサーバーで拡大している時は、見えている所（と周り）だけ
    let cap = |px: f32| (px.round().max(0.0) as u32).min(max_side as u32).min(VIEW_WIDTH_MAX);
    let full = cap(layout.map_or(area.width() * ppp, |l| l.asked_long() as f32));
    let part = layout.filter(|l| share.roi && l.overflows()).map(|l| {
        let unit = f32::from(ROI_UNIT);
        if share.video == Some(true) {
            // 動画: 動かしても大きさを替えない・幅も 16 の倍数（替わるとサーバーの作り手が開き直しになる）
            let [x, y, w, h] = l.steady_part(ROI_MARGIN, ROI_UNIT);
            let want = egui::Rect::from_min_size(egui::pos2(f32::from(x) / unit, f32::from(y) / unit), egui::vec2(f32::from(w) / unit, f32::from(h) / unit));
            return ([x, y, w, h], cap(((l.part(want).size().max_elem() * ppp) / 16.0).ceil() * 16.0));
        }
        let want = l.wanted_part(ROI_MARGIN);
        let (x, y) = ((want.min.x * unit).floor().clamp(0.0, unit - 1.0) as u16, (want.min.y * unit).floor().clamp(0.0, unit - 1.0) as u16);
        let w = ((want.width() * unit).ceil() as u16).clamp(1, ROI_UNIT - x);
        let h = ((want.height() * unit).ceil() as u16).clamp(1, ROI_UNIT - y);
        ([x, y, w, h], cap(l.part(want).size().max_elem() * ppp))
    });
    if seen {
        st.screen.note(pc, full, part, mon, picture.as_ref().map(|p| p.frame_id));
    }
    let (Some(picture), Some(layout), Some(response)) = (picture, layout, response) else {
        // 画像が無い間は、知らせは行で出す
        for line in lines(ui, skin, st, &panel, share, on, None, false) {
            ui.add(egui::Label::new(RichText::new(line.text).small().color(line.color)).wrap());
        }
        let text = if share.blocked {
            t("screen.cant_show")
        } else if share.late {
            t("screen.late")
        } else if share.picture.is_bad() {
            t("screen.bad")
        } else {
            t("screen.connecting")
        };
        note_line(ui, skin, text);
        if full_window {
            pc_name_large(ui, skin, model, st, pc, false);
        }
        return fullscreen;
    };
    // 見えない回（本体の最小化・隠れている欄）は、GPU へ載せない
    if !seen {
        return fullscreen;
    }
    let long = picture.image.resolution().into_iter().max().unwrap_or(0) as u32;
    let drawn = if is_whole(covers) { layout.full } else { layout.part(covers) };
    let now = st.screen.now();
    let feed = st.screen.feeds.entry(feed_key.clone()).or_default();
    feed.long = long;
    feed.shrunk_next |= long as f32 > drawn.size().max_elem() * ppp * MIPMAP_RATIO;
    let mip = feed.shrunk;
    let layers = st.screen.tex.entry(pc.to_owned()).or_default();
    let slot = if is_whole(covers) {
        layers.part = None; // 全体の画像が新しい
        &mut layers.whole
    } else {
        &mut layers.part
    };
    if upload(ui.ctx(), pc, slot, &picture, covers, mip) {
        feed.shown(now, picture.video, picture.age.map(|(since, ms)| (since.elapsed(), ms)));
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, t("screen.picture")));
    let visible = layout.visible();
    if let Some(tex) = &layers.whole {
        egui::Image::from_texture(&tex.handle).uv(layout.uv()).paint_at(ui, visible);
    }
    if let Some(tex) = &layers.part {
        let at = layout.part_snapped(tex.covers, tex.handle.resolution());
        let shown = at.intersect(layout.area);
        if shown.is_positive() {
            let uv = egui::Rect::from_min_max(((shown.min - at.min) / at.size()).to_pos2(), ((shown.max - at.min) / at.size()).to_pos2());
            egui::Image::from_texture(&tex.handle).uv(uv).paint_at(ui, shown);
        }
    }
    ui.painter().rect_stroke(visible, egui::CornerRadius::ZERO, egui::Stroke::new(1.0, skin.border_sub), egui::StrokeKind::Outside);
    // ウィンドウ: 映した PC を覚える（次に開いた時）・選んだばかりの間は押しもキーも送らない
    let held = if window {
        if st.panes.remote.last_pc.as_deref() != Some(pc) {
            st.panes.remote.last_pc = Some(pc.to_owned());
        }
        st.screen.remote.hold_left(pc, now)
    } else {
        None
    };
    st.screen.op.hold_until = held.map(|left| now + left);
    if let Some(left) = held {
        ui.ctx().request_repaint_after(left); // 期限の後、何も届かなくても直接入力を付ける
    }
    let operating = operate && {
        let shot = Shot { frame: picture.frame_id, size: [picture.image.width() as u32, picture.image.height() as u32], covers };
        screen_input::mouse(ui, st, &panel, &response, &layout, &shot, share.blocked)
    };
    // 映すだけの間に画像を押したら「操作する」（この押しは相手へ送らない）。メニューや全画面の道具を閉じる押しでは始めない
    if ui.input(|i| i.pointer.any_pressed()) {
        st.screen.op.press_closes = st.screen.op.popup_open;
    }
    if offer && !operate && response.clicked() && !st.screen.op.press_closes {
        screen_input::set_mode(ui, st, &panel, true);
        st.screen.remote.settled(pc);
    }
    if share.blocked {
        // 撮れない（相手がロック中など）: 最後の画像の上に訳を出す
        let at = egui::Rect::from_center_size(visible.center(), egui::vec2((visible.width() - 24.0).max(80.0), 0.0));
        let mut over = ui.new_child(egui::UiBuilder::new().max_rect(egui::Rect::from_min_max(egui::pos2(at.left(), at.center().y - 30.0), egui::pos2(at.right(), visible.bottom()))));
        skin.card_frame().show(&mut over, |ui| {
            ui.add(egui::Label::new(RichText::new(t("screen.cant_show")).color(skin.text_main)).wrap());
        });
    }
    if operating {
        // 全画面は縁を出さない（相手の画面の端を隠さない）
        if !full_window {
            ui.painter().rect_stroke(visible, egui::CornerRadius::ZERO, egui::Stroke::new(3.0, skin.accent), egui::StrokeKind::Inside);
        }
        // 手元の矢印が相手の形になる（相手の矢印は描かない＝二重に見えない）
        if ui.input(|i| i.pointer.latest_pos()).is_some_and(|p| visible.contains(p)) {
            ui.ctx().set_cursor_icon(share.cursor.map_or(egui::CursorIcon::Default, |c| screen_input::cursor_icon(c.shape)));
        }
        // 直接入力の間は手元の日本語入力を許さない（ウィンドウの IME を切る）
        if !st.screen.op.direct(pc) {
            screen_input::ime(ui, skin, st, visible);
        }
        st.screen.op.next = Some(screen_input::active(ui, st, response.id, panel.clone(), visible));
        if let Some(w) = st.screen.watch.get_mut(pc) {
            w.operate = true;
        }
    } else {
        if let Some(cursor) = share.cursor {
            screen_input::paint_cursor(ui, skin, &layout, cursor);
        }
        if let Some(w) = st.screen.watch.get_mut(pc) {
            w.arrow = true;
        }
    }
    // 頼んだより小さい画像が続いている＝相手が道に合わせて縮めている（範囲を言うサーバーだけ分かる）
    let shrunk = remote.filter(|_| share.roi).is_some_and(|a| {
        let want = part.map_or(full, |(_, w)| w).min(a.part[2].max(a.part[3]).max(0) as u32);
        let (short, again) = st.screen.feeds.get_mut(&feed_key).map_or((false, None), |f| f.shrunk_by_server(want, now));
        if let Some(left) = again {
            ui.ctx().request_repaint_after(left);
        }
        short
    });
    let status = status_text(st, &feed_key, look.zoom, size.unwrap_or_default(), !is_whole(covers), share.video, (share.tailscale, shrunk));
    // 全画面は、道具を出している間（と全画面にした直後）だけ映り方などを出し、ふだんは断りの知らせだけ
    let quiet = full_window && !st.screen.remote.bar_open && !just_fullscreen(ui, st);
    let info = lines(ui, skin, st, &panel, share, on, Some(status), quiet);
    overlay(ui, skin, area, visible, &info);
    let name = if full_window { pc_name_large(ui, skin, model, st, pc, true) } else { None };
    if offer && !operate {
        press_hint(ui, skin, visible, name);
    }
    fullscreen
}

/// 映すだけの画像の上の、薄い「画面を押すと操作を始めます」（押しは下の画像へ通る）。`avoid`＝全画面の大きい PC 名のカード（重なる時はその下へ）。
fn press_hint(ui: &mut egui::Ui, skin: &Skin, visible: egui::Rect, avoid: Option<egui::Rect>) {
    let text = t("remote.press_to_control");
    let font = egui::TextStyle::Body.resolve(ui.style());
    let galley = ui.painter().layout(text.to_owned(), font, skin.text_main, (visible.width() - 32.0).max(40.0));
    let pad = egui::vec2(12.0, 6.0);
    let mut rect = egui::Rect::from_center_size(visible.center(), galley.size());
    if let Some(name) = avoid.filter(|n| n.intersects(rect.expand2(pad))) {
        rect = rect.translate(egui::vec2(0.0, name.bottom() + skin.sp(8.0) + pad.y - rect.top()));
    }
    let painter = ui.painter_at(visible);
    painter.rect_filled(rect.expand2(pad), egui::CornerRadius::same(skin.rounding), skin.bg_elev.to_opaque().gamma_multiply(0.8));
    painter.galley(rect.min, galley, skin.text_main);
    let r = ui.interact(rect, ui.scope_id().with("remote_press_hint"), egui::Sense::hover());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
}

/// 全画面: どの PC か分かるように、名前を大きく重ねて出す（全画面にした時・PC を替えた時）。画像を待つ間は出したまま・画像が出てから `NAME_FOR`。
/// 返り値＝出したカードの場所。
fn pc_name_large(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState, pc: &str, has_picture: bool) -> Option<egui::Rect> {
    if has_picture {
        let now = st.screen.now();
        if st.screen.remote.named.as_ref().is_none_or(|(p, _)| p != pc) {
            st.screen.remote.named = Some((pc.to_owned(), now));
        }
        let left = st.screen.remote.named.as_ref().and_then(|(_, at)| NAME_FOR.checked_sub(now.saturating_duration_since(*at))).filter(|d| !d.is_zero());
        ui.ctx().request_repaint_after(left?);
    } else {
        st.screen.remote.named = None;
    }
    let name = st.pc_label(model, pc);
    let screen = ui.ctx().content_rect();
    let mut font = egui::TextStyle::Heading.resolve(ui.style());
    font.size *= 2.0;
    let galley = ui.painter().layout(name.clone(), font, skin.text_main, (screen.width() - 64.0).max(80.0));
    let rect = egui::Rect::from_center_size(screen.center(), galley.size());
    let back = rect.expand2(egui::vec2(28.0, 14.0));
    let r = egui::CornerRadius::same(skin.rounding);
    ui.painter().rect_filled(back, r, skin.bg_panel.to_opaque());
    ui.painter().rect_stroke(back, r, egui::Stroke::new(2.0, skin.accent), egui::StrokeKind::Inside);
    ui.painter().galley(rect.min, galley, skin.text_main);
    let label = tf("remote.viewing", &[("name", &name)]);
    let resp = ui.interact(rect, ui.scope_id().with("remote_pc_name"), egui::Sense::hover());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &label));
    Some(back)
}

/// 全画面にした直後（取っ手と操作の字をしばらく見せる）。
fn just_fullscreen(ui: &egui::Ui, st: &mut UiState) -> bool {
    let now = st.screen.now();
    let Some(left) = st.screen.remote.full_since.and_then(|at| HANDLE_HINT.checked_sub(now.saturating_duration_since(at))).filter(|d| !d.is_zero()) else { return false };
    ui.ctx().request_repaint_after(left);
    true
}

/// ポインターが上の端に少し留まったか（押している間＝相手の画面で引きずっている間は数えない）。出したら、近くにいる間は出したまま。
fn handle_wanted(ui: &egui::Ui, st: &mut UiState) -> bool {
    let top = ui.ctx().content_rect().top();
    let now = st.screen.now();
    let (pointer, held) = ui.input(|i| (i.pointer.latest_pos(), i.pointer.any_down()));
    let r = &mut st.screen.remote;
    if !pointer.is_some_and(|p| p.y <= top + HANDLE_KEEP) {
        r.handle_out = false;
    }
    if !held && pointer.is_some_and(|p| p.y <= top + HANDLE_EDGE) {
        let since = *r.edge_since.get_or_insert(now);
        let left = HANDLE_DWELL.saturating_sub(now.saturating_duration_since(since));
        if left.is_zero() {
            r.handle_out = true;
        } else {
            ui.ctx().request_repaint_after(left);
        }
    } else {
        r.edge_since = None;
    }
    r.handle_out
}

/// 全画面の時の道具: ふだんは何も出さず、ポインターが上の端に少し留まると真ん中に PC の名前の取っ手を出す。取っ手を押した時だけ、道具の行を重ねて開く。
/// 取っ手は画面の上の端から少し空けて置くので、相手の画面の上の端はそのまま押せる。開いている道具の外を押すと閉じる（その押しは相手へ送らない）。
fn fullscreen_bar(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, bar: &Bar<'_>, zoomed: bool) -> Pressed {
    let ctx = ui.ctx().clone();
    let screen = ctx.content_rect();
    let wanted_by_pointer = handle_wanted(ui, st);
    let fresh = just_fullscreen(ui, st);
    let shown = wanted_by_pointer || skin.touch_mode || st.screen.remote.bar_open || fresh;
    // 名前の取っ手の横の「全画面を終了」（1 回の押しで終了・道具を開いている間は道具の中にある）
    let exit_here = (wanted_by_pointer || fresh) && !st.screen.remote.bar_open;
    let now = st.screen.now();
    let exit_since = exit_here.then(|| *st.screen.remote.exit_since.get_or_insert(now));
    if exit_since.is_none() {
        st.screen.remote.exit_since = None;
    }
    let exit_ready = exit_since.is_some_and(|at| now.saturating_duration_since(at) >= EXIT_GUARD);
    full_hint(ui, skin, st, bar);
    let font = egui::TextStyle::Small.resolve(ui.style());
    let row_h = ui.fonts_mut(|f| f.row_height(&font));
    let height = (row_h + 6.0).max(if skin.touch_mode { HANDLE_H_TOUCH } else { HANDLE_H });
    let mut handle = egui::Rect::NOTHING;
    let mut out = Pressed::default();
    if shown {
        let galley = ui.painter().layout_no_wrap(bar.pc_name.clone(), font.clone(), skin.text_main);
        let width = (galley.size().x + 24.0).clamp(HANDLE_W, HANDLE_W_MAX);
        let exit = exit_here.then(|| ui.painter().layout_no_wrap(t("screen.fullscreen_exit").to_owned(), font, skin.text_main));
        let exit_w = exit.as_ref().map_or(0.0, |g| g.size().x + 24.0);
        let id = egui::Id::NULL.with("remote_handle");
        // 名前の取っ手は真ん中。右に並べた終了がウィンドウからはみ出すなら、左へ寄せる
        let gap = skin.sp(6.0);
        let total = width + exit.as_ref().map_or(0.0, |_| gap + exit_w);
        let left = (screen.center().x - width / 2.0).min(screen.right() - 4.0 - total).max(screen.left() + 2.0);
        let at = egui::pos2(left, screen.top() + HANDLE_GAP);
        let area = egui::Area::new(id).order(egui::Order::Foreground).fixed_pos(at).show(&ctx, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                let name = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::click());
                let leave = exit.is_some().then(|| ui.allocate_exact_size(egui::vec2(exit_w, height), egui::Sense::click()));
                (name, leave)
            })
            .inner
        });
        let ((rect, resp), leave) = area.inner;
        handle = rect;
        let spoken = tf("remote.handle_of", &[("name", &st.pc_label(bar.model, &bar.key.1))]);
        let resp = resp.on_hover_text(t("remote.handle")).on_hover_cursor(egui::CursorIcon::PointingHand);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &spoken));
        // どんな画像の上でも見えるように、塗ったカードに名前
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, id)).with_clip_rect(rect);
        let r = egui::CornerRadius::same(skin.rounding);
        painter.rect_filled(rect, r, skin.bg_panel.to_opaque());
        painter.rect_stroke(rect, r, egui::Stroke::new(if resp.hovered() { 2.0 } else { 1.0 }, if resp.hovered() { skin.accent } else { skin.text_muted.to_opaque() }), egui::StrokeKind::Inside);
        painter.galley(rect.center() - galley.size() / 2.0, galley, skin.text_main);
        if resp.clicked() {
            st.screen.remote.bar_open = !st.screen.remote.bar_open;
            ctx.request_repaint();
        }
        if let (Some(galley), Some((rect, leave))) = (exit, leave) {
            handle = handle.union(rect);
            let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, id)).with_clip_rect(rect);
            painter.rect_filled(rect, r, skin.bg_panel.to_opaque());
            painter.rect_stroke(rect, r, egui::Stroke::new(2.0, skin.accent), egui::StrokeKind::Inside);
            painter.galley(rect.center() - galley.size() / 2.0, galley, skin.text_main);
            let leave = leave.on_hover_text("Ctrl+Alt+Enter").on_hover_cursor(egui::CursorIcon::PointingHand);
            leave.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, t("screen.fullscreen_exit")));
            if leave.clicked() && exit_ready {
                out.tool = Some(Tool::Fullscreen);
            }
        }
    } else {
        // ふだんも薄い細い棒を見せておく（見るだけ＝押しは下の相手の画面へ通る。上の端に留まると名前の取っ手が出る）
        let rect = egui::Rect::from_min_size(egui::pos2(screen.center().x - THIN_W / 2.0, screen.top() + THIN_GAP), egui::vec2(THIN_W, THIN_H));
        // 明るい画像の上でも暗い画像の上でも見える 2 色（地の色の縁に字の色・薄く）
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::NULL.with("remote_thin_handle")));
        let r = egui::CornerRadius::same(skin.rounding.min(3));
        painter.rect_filled(rect, r, skin.bg_panel.to_opaque().gamma_multiply(0.55));
        painter.rect_filled(rect.shrink(skin.sp(1.5)), r, skin.text_muted.to_opaque().gamma_multiply(0.65));
        let resp = ui.interact(rect, ui.scope_id().with("remote_thin_handle_label"), egui::Sense::hover());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, t("remote.thin_handle")));
    }
    if !st.screen.remote.bar_open {
        st.screen.remote.bar_rect = None;
        return out;
    }
    // 前の回の道具の場所の外を押した（開いた直後はまだ場所が無い）
    let outside = st.screen.remote.bar_rect.is_some_and(|bar| ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::PointerButton { pos, pressed: true, .. } if !bar.contains(*pos) && !handle.contains(*pos)))));
    let popup = egui::Popup::is_any_open(&ctx);
    if outside && !popup {
        st.screen.remote.bar_open = false;
        // 道具を閉じるための押しは相手へ送らない
        st.screen.op.popup_open = true;
        ctx.request_repaint();
        return out;
    }
    let gap = skin.sp(4.0);
    let (lead, tail) = bar.fixed();
    let wanted: f32 = lead.iter().chain(tail).copied().chain(bar.optional(zoomed)).map(|i| bar.width(ui, skin, i) + gap).sum::<f32>() + skin.hit() + gap;
    let width = wanted.min(screen.width() - 40.0);
    let top = screen.top() + HANDLE_GAP + height + 4.0;
    let shown = egui::Area::new(egui::Id::NULL.with("remote_bar")).order(egui::Order::Foreground).pivot(egui::Align2::CENTER_TOP).fixed_pos(egui::pos2(screen.center().x, top)).show(&ctx, |ui| {
        skin.card_frame().fill(skin.bg_panel.to_opaque()).show(ui, |ui| {
            ui.set_width(width);
            out = tool_row(ui, skin, st, bar, zoomed);
        });
    });
    st.screen.remote.bar_rect = Some(shown.response.rect);
    out
}

/// 全画面の終わり方の大きい案内（上の寄り・真ん中）。押しは下の画像へ通る。全画面にした時と、その後に操作を始めた時に 1 回。
fn full_hint(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, bar: &Bar<'_>) {
    let now = st.screen.now();
    let operating = st.screen.op.operating(bar.key);
    let r = &mut st.screen.remote;
    let showing = r.hint_at.is_some_and(|at| now.saturating_duration_since(at) < FULL_HINT);
    if r.was_operating == Some(false) && operating && !showing && !r.operate_hinted {
        (r.hint_at, r.operate_hinted) = (Some(now), true);
    }
    r.was_operating = Some(operating);
    let Some(left) = r.hint_at.and_then(|at| FULL_HINT.checked_sub(now.saturating_duration_since(at))).filter(|d| !d.is_zero()) else { return };
    ui.ctx().request_repaint_after(left);
    let screen = ui.ctx().content_rect();
    let text = t("screen.full_hint");
    let mut font = egui::TextStyle::Heading.resolve(ui.style());
    font.size *= 1.15;
    let pad = egui::vec2(20.0, 12.0);
    let galley = ui.painter().layout(text.to_owned(), font, skin.text_main, (screen.width() - 2.0 * pad.x - 16.0).max(80.0));
    // 上の端の取っ手の下から（低いウィンドウでも重ならない）
    let top = (screen.height() * 0.14).max(HANDLE_GAP + HANDLE_H_TOUCH + 20.0) + screen.top();
    let rect = egui::Rect::from_min_size(egui::pos2(screen.center().x - galley.size().x / 2.0, top + pad.y), galley.size());
    let back = rect.expand2(pad);
    let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::NULL.with("remote_full_hint")));
    let round = egui::CornerRadius::same(skin.rounding);
    painter.rect_filled(back, round, skin.bg_panel.to_opaque());
    painter.rect_stroke(back, round, egui::Stroke::new(2.0, skin.accent), egui::StrokeKind::Inside);
    painter.galley(rect.min, galley, skin.text_main);
    let resp = ui.interact(rect, ui.scope_id().with("remote_full_hint_label"), egui::Sense::hover());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
}

/// `slot` の texture を `picture` にする（同じ画像でも細かい段の要る・要らないが替われば載せ直す）。返り値＝新しい画像だった。
fn upload(ctx: &egui::Context, pc: &str, slot: &mut Option<Tex>, picture: &Picture, covers: egui::Rect, mip: bool) -> bool {
    let options = if mip { egui::TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..egui::TextureOptions::LINEAR } } else { egui::TextureOptions::LINEAR };
    match slot {
        Some(tex) => {
            let new = tex.seq != picture.seq;
            if new || tex.mip != mip {
                tex.handle.set(picture.image.clone(), options);
                (tex.seq, tex.mip, tex.covers) = (picture.seq, mip, covers);
            }
            new
        }
        None => {
            let handle = ctx.load_texture(format!("screen:{pc}"), picture.image.clone(), options);
            *slot = Some(Tex { seq: picture.seq, mip, handle, covers });
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_panels_of_one_pc_ask_for_the_wider_one() {
        let mut s = ScreenUi::default();
        s.note("a", 400, None, None, Some(3));
        s.note("a", 900, None, None, None);
        s.note("a", 300, None, None, Some(2));
        assert_eq!(s.watch["a"], ScreenWatch { width: 900, mon: None, shown: Some(3), roi: None, operate: false, arrow: false });
        s.begin(10, false);
        assert!(s.watch.is_empty());
    }

    #[test]
    fn a_range_is_asked_only_when_every_panel_looks_at_the_same_one() {
        let mut s = ScreenUi::default();
        let part = Some(([1000, 1000, 5000, 5000], 700));
        s.note("a", 2560, part, None, None);
        assert_eq!((s.watch["a"].roi, s.watch["a"].width), (Some([1000, 1000, 5000, 5000]), 700));
        // 別の欄が全体を見ている → 全体を大きい方で頼む
        s.note("a", 400, None, None, None);
        assert_eq!((s.watch["a"].roi, s.watch["a"].width), (None, 2560));
        s.note("a", 2560, part, None, None);
        assert_eq!((s.watch["a"].roi, s.watch["a"].width), (None, 2560));
    }

    #[test]
    fn the_part_of_the_screen_in_a_picture_comes_from_the_areas_origin_and_size() {
        assert_eq!(covers_of(None), unit());
        let area = Area { id: 1, mon: Some(2), part: [-1920, 270, 960, 540], full: [-2560, 0, 2560, 1080] };
        let r = covers_of(Some(area));
        assert!((r.min.x - 0.25).abs() < 1e-6 && (r.min.y - 0.25).abs() < 1e-6 && (r.width() - 0.375).abs() < 1e-6 && (r.height() - 0.5).abs() < 1e-6, "{r:?}");
        assert!(!is_whole(r) && is_whole(covers_of(Some(Area { part: area.full, ..area }))));
    }

    #[test]
    fn the_size_of_the_remote_screen_is_learned_from_a_smaller_picture_and_forgotten_when_a_bigger_one_comes() {
        let mut f = Feed::default();
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        f.long = 1920;
        f.learn(2560, at(0));
        f.learn(2560, at(1000));
        assert_eq!(f.native(), 2560, "言い直しが届く前の古い絵では決めない");
        f.learn(2560, at(1600));
        assert_eq!(f.native(), 1920);
        // 頼む大きさを替えても覚えたまま・大きい画像が来れば忘れる
        f.learn(1000, at(1700));
        assert_eq!(f.native(), 1920);
        f.long = 2560;
        f.learn(2560, at(1800));
        assert_eq!(f.native(), 2560);
        // 頼んだ大きさの画像（1 px の丸め）は相手の大きさではない
        f.long = 999;
        f.learn(1000, at(3000));
        f.learn(1000, at(9000));
        assert_eq!(f.native(), 2560);
    }

    #[test]
    fn the_delay_is_the_middle_of_the_last_two_seconds_and_is_unknown_without_the_receivers_part() {
        let mut f = Feed::default();
        let t0 = Instant::now();
        let ms = Duration::from_millis;
        assert_eq!(f.delay(), None);
        for (at, sent, here) in [(0, 500, 5), (2100, 30, 10), (2200, 20, 10), (2300, 80, 10)] {
            f.shown(t0 + ms(at), true, Some((ms(here), sent)));
        }
        assert_eq!(f.delay(), Some(40), "2 秒より前の 505 は数えない");
        assert!(f.video);
        f.shown(t0 + ms(2400), false, None);
        assert_eq!((f.delay(), f.video), (None, false), "言わない受け口の絵が来たら分からない");
    }

    #[test]
    fn the_picture_count_per_second_covers_the_last_two_seconds() {
        let mut f = Feed::default();
        let t0 = Instant::now();
        assert_eq!(f.per_second(t0), 0);
        for k in 0..38 {
            f.arrivals.push_back(t0 + Duration::from_millis(k * 52));
        }
        assert_eq!(f.per_second(t0 + Duration::from_millis(37 * 52)), 19);
        assert_eq!(f.per_second(t0 + Duration::from_secs(10)), 0, "古い分は数えない");
    }
}
