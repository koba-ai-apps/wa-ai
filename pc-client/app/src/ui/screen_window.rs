//! 「リモート」のウィンドウ（画面共有の別のウィンドウ・1 つだけ）。会話の一覧の頭の「リモート」等（`remote.rs`）か欄の「別のウィンドウで開く」で出し、大きさ・場所・最大化は覚える（panes.json）。
//! - 会話に結び付かない: 中で PC を選び、ウィンドウの上の PC の名前で替える。出した PC のまま（会話を別の PC の物に替えても変わらない）。
//! - F11 か「全画面」で全画面・Esc で抜ける。× で閉じる（閉じれば映すのをやめる）。操作している間の F11・Esc は相手へ送る。全画面の出口は
//!   Ctrl+Alt+Enter（どの道でも効く・相手へは送らない）と、上の端の取っ手（薄い細い取っ手はいつも出る）。
//! - 本体を最小化しても、このウィンドウが見えている間は映し続ける。このウィンドウを最小化したら止める（`main.rs` と `bridge`）。
//! - 作りは外の会話のウィンドウ（`floats.rs`）と同じ egui の別の viewport（本体の描きの途中で描く＝状態も接続も本体の 1 つ）。
//!   受けた番号を言う見回りは本体の回で走るので、描き直しを別にする作り（deferred）にしても速くはならない。

use super::UiState;
use super::floats::{self, Tracked};
use super::panes::Want;
use super::remote;
use super::screen::{self, Place};
use super::skin::Skin;
use crate::model::Model;
use crate::pane_store::ScreenWindowFile;
use crate::winpos::{self, PRect};
use eframe::egui;
use pc_core::i18n::t;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// 覚えが無い時の大きさ（点・画面に入らなければ縮める）。
const DEFAULT_W_PT: f32 = 1100.0;
const DEFAULT_H_PT: f32 = 800.0;
/// 作った最初の 1 コマの題（ウィンドウの取っ手を探す印）。
const MARKER: &str = "tact-screen-window";

/// 別のウィンドウ 1 つ分。
pub(crate) struct ScreenWin {
    /// 映している PC（None＝PC の一覧）。
    pc: Option<String>,
    want: Option<Want>,
    /// ウィンドウを作る時の大きさ（点・毎コマ同じ値を渡す）。
    init: Option<egui::Vec2>,
    hwnd: isize,
    rect: Option<PRect>,
    scale: u32,
    caption: Option<crate::dwm::Caption>,
    caption_redo: u8,
    settled: u8,
    frames: u32,
    fullscreen: bool,
    maximized: bool,
    /// 覚えが最大化だった: 置き終わったら最大化する。
    maximize: bool,
    raise: bool,
}

/// 別のウィンドウの egui の名札。
pub fn viewport_id() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("tact_screen_window")
}

/// 画面の起こし方（`main.rs`）: 本体を描き直す。`flag`（本体が最小化で別のウィンドウが見えている）の間は、そのウィンドウも。
pub fn wake(ctx: egui::Context, flag: Arc<AtomicBool>) -> Arc<dyn Fn() + Send + Sync> {
    Arc::new(move || {
        ctx.request_repaint();
        if flag.load(Ordering::Relaxed) {
            ctx.request_repaint_of(viewport_id());
        }
    })
}

/// `wake` の「少し後でまとめて描き直す」版（相手の矢印が動いた時・`bridge::CURSOR_EVERY` に 1 回まで）。
pub fn wake_soon(ctx: egui::Context, flag: Arc<AtomicBool>) -> Arc<dyn Fn() + Send + Sync> {
    Arc::new(move || {
        ctx.request_repaint_after(crate::bridge::CURSOR_EVERY);
        if flag.load(Ordering::Relaxed) {
            ctx.request_repaint_after_for(crate::bridge::CURSOR_EVERY, viewport_id());
        }
    })
}

impl UiState {
    /// 別のウィンドウの取っ手（開いていない・まだ分からない時は 0）。
    pub(super) fn screen_window_hwnd(&self) -> isize {
        self.screen.window.as_ref().map_or(0, |w| w.hwnd)
    }

    /// 別のウィンドウが全画面。
    pub(super) fn screen_window_fullscreen(&self) -> bool {
        self.screen.window.as_ref().is_some_and(|w| w.fullscreen)
    }

    /// 別のウィンドウで映している PC（開いていない・PC の一覧なら None）。
    pub fn screen_window(&self) -> Option<&str> {
        self.screen.window.as_ref().and_then(|w| w.pc.as_deref())
    }

    /// 別のウィンドウが開いている（PC の一覧の時も）。
    pub fn screen_window_open(&self) -> bool {
        self.screen.window.is_some()
    }

    /// 別のウィンドウが開いていて、最小化していない（取っ手がまだ分からないウィンドウは、見えていると数える）。
    pub(super) fn screen_window_visible(&self, is_minimized: impl Fn(isize) -> bool) -> bool {
        self.screen.window.as_ref().is_some_and(|w| w.hwnd == 0 || !is_minimized(w.hwnd))
    }

    /// 別のウィンドウが見えている時の PC。本体を隠しても、この PC は映し続ける。
    pub fn screen_window_pc(&self, is_minimized: impl Fn(isize) -> bool) -> Option<String> {
        if !self.screen_window_visible(is_minimized) {
            return None;
        }
        self.screen_window().map(str::to_owned)
    }

    /// 開いている別のウィンドウの PC を替える（None＝PC の一覧）。
    pub(super) fn set_screen_window_pc(&mut self, pc: Option<String>) {
        if let Some(w) = &mut self.screen.window {
            w.pc = pc;
        }
    }

    /// 別のウィンドウが `pc` を今映している（最小化の間は映していない）。
    pub(super) fn screen_window_shows(&self, pc: &str) -> bool {
        self.screen_window() == Some(pc) && !self.screen_window_minimized()
    }

    /// 本体が最小化の間の描き直しの印（`main.rs` の起こし方が見る）。
    pub fn set_screen_wake_flag(&mut self, flag: Arc<AtomicBool>) {
        self.screen.wake_window = flag;
    }

    /// 今の印（`set_screen_wake_flag` で入れた物）。
    pub fn screen_wake_flag(&self) -> Arc<AtomicBool> {
        self.screen.wake_window.clone()
    }

    /// 本体の回（`App::logic`・最小化の間も走る）で呼ぶ。
    ///
    /// - eframe は最小化した本体の描き直しを 100 ミリ秒ごとに絞る。別のウィンドウが見えている間は、画像が届いたらそちらも描き直しを頼む印を立てる
    ///   （そのウィンドウの描き直しから本体がすぐ回る＝毎秒 10 枚に絞られない）。
    /// - egui はこのウィンドウの最小化の状態を、描いた時にしか覚え直さない。本体も最小化している間に戻すと描かれないので、覚えを直す。
    /// - 本体もこのウィンドウも最小化の間は中身を描かない＝タスクバーの「閉じる」はここで見て閉じる。
    pub fn screen_window_logic(&mut self, ctx: &egui::Context) {
        let main_min = ctx.input(|i| i.viewport().minimized == Some(true));
        // このウィンドウを操作している間の閉じる知らせは、描く回（`window_ui`）が Alt を見て決める（Alt+F4 では閉じない）
        let operating = self.screen.op.active.as_ref().is_some_and(|a| a.viewport == viewport_id()) && !self.screen_window_minimized();
        if !operating && ctx.input(|i| i.raw.viewports.get(&viewport_id()).is_some_and(|v| v.events.contains(&egui::ViewportEvent::Close))) && self.screen.window.is_some() {
            self.screen.window = None;
            // ウィンドウそのものは次に本体を描く回まで残る＝先に隠す
            ctx.send_viewport_cmd_to(viewport_id(), egui::ViewportCommand::Visible(false));
            ctx.request_repaint();
        }
        // 開く頼みがある: 描かれない形（本体もウィンドウも最小化）なら、描かれるように戻す（戻さないとウィンドウが作れない・前に出せない）
        if self.remote_requested() {
            if self.screen_window_minimized() {
                ctx.send_viewport_cmd_to(viewport_id(), egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd_to(viewport_id(), egui::ViewportCommand::Focus);
                ctx.request_repaint();
            } else if main_min && self.screen.window.is_none() {
                ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Minimized(false));
                ctx.request_repaint();
            }
        }
        let Some(w) = &self.screen.window else {
            self.screen.wake_window.store(false, Ordering::Relaxed);
            return;
        };
        let own_min = w.hwnd != 0 && winpos::is_minimized(w.hwnd);
        self.screen.wake_window.store(main_min && !own_min, Ordering::Relaxed);
        let stale = ctx.input(|i| i.raw.viewports.get(&viewport_id()).and_then(|v| v.minimized)) == Some(true);
        if main_min && w.hwnd != 0 && !own_min && stale {
            ctx.send_viewport_cmd_to(viewport_id(), egui::ViewportCommand::Minimized(false));
            ctx.request_repaint();
        }
    }

    /// 別のウィンドウが最小化されているか（描いている最中の確かめ）。
    pub(super) fn screen_window_minimized(&self) -> bool {
        self.screen.window.as_ref().is_some_and(|w| w.hwnd != 0 && winpos::is_minimized(w.hwnd))
    }

    /// 別のウィンドウを前へ出す（最小化も戻す）。
    pub(super) fn raise_screen_window(&mut self) {
        if let Some(w) = &mut self.screen.window {
            w.raise = true;
        }
    }

    /// 別のウィンドウを出す（もう出ていれば前へ出す）。新しく出した時は PC の一覧。
    fn open_screen_window(&mut self, ctx: &egui::Context) {
        if let Some(w) = &mut self.screen.window {
            w.raise = true;
            return;
        }
        let saved = self.panes.screen_window;
        let want = match saved {
            Some(s) => Want::Restore(s.rect, s.scale),
            None => floats::want_for_menu(ctx, 0, egui::vec2(DEFAULT_W_PT, DEFAULT_H_PT)),
        };
        self.screen.remote.fresh_window();
        self.screen.window = Some(ScreenWin {
            pc: None,
            want: Some(want),
            init: None,
            hwnd: 0,
            rect: saved.map(|s| s.rect),
            scale: saved.map_or(100, |s| s.scale),
            caption: None,
            caption_redo: 4,
            settled: 0,
            frames: 0,
            fullscreen: false,
            maximized: saved.is_some_and(|s| s.maximized),
            maximize: saved.is_some_and(|s| s.maximized),
            // 新しく作る時も前へ出す（2 つ目の起動の `--remote` など、外からの頼みで後ろに隠れない）
            raise: true,
        });
    }
}

/// 別のウィンドウを描く（本体の描きの終わりに呼ぶ）。`skin` は本体と同じ物。
pub(super) fn show(ctx: &egui::Context, skin: &Skin, model: &Model, st: &mut UiState) {
    if let Some(pc) = st.screen.open_request.take() {
        st.open_screen_window(ctx);
        st.remote_select(pc);
    }
    if let Some(target) = remote::take_request(st) {
        let existed = st.screen.window.is_some();
        st.open_screen_window(ctx);
        remote::aim(st, target, existed);
    }
    if st.screen.window.is_none() {
        return;
    }
    remote::resolve(ctx, model, st);
    let builder = builder_for(ctx, st, model);
    let caption = floats::float_caption(skin, st.dark);
    let mut close = false;
    ctx.show_viewport_immediate(viewport_id(), builder, |ui, class| {
        close |= window_ui(ui, class, skin, model, st, caption);
    });
    if close {
        st.screen.window = None;
        ctx.request_repaint();
    }
}

/// ウィンドウを作る・毎コマ渡す材料。位置と大きさはウィンドウを作る時の物を毎コマ同じ値で渡す（変えると利用者の動かした位置とぶつかる）。
fn builder_for(ctx: &egui::Context, st: &mut UiState, model: &Model) -> egui::ViewportBuilder {
    let icon = st.float_icon.clone();
    let name = st.screen_window().map_or_else(|| t("remote.open").to_owned(), |pc| st.pc_label(model, pc));
    let Some(w) = st.screen.window.as_mut() else { return egui::ViewportBuilder::default() };
    if w.init.is_none() {
        let mons = winpos::monitors();
        let (rect, scale) = match w.want {
            Some(Want::Exact(r, s)) => (r, s),
            Some(Want::Restore(r, s)) => {
                let fixed = winpos::restore_rect(r, s, &mons);
                (fixed, floats::scale_of(fixed, &mons))
            }
            None => (PRect::from_size(120, 120, winpos::pts_to_px(DEFAULT_W_PT, 1.0), winpos::pts_to_px(DEFAULT_H_PT, 1.0)), 100),
        };
        w.want = Some(Want::Exact(rect, scale));
        (w.rect, w.scale) = (Some(rect), scale);
        // 点への換算はウィンドウを作る時の目安だけ（位置も大きさも、作った後に物理ピクセルで直に置く）
        let ppp = ctx.native_pixels_per_point().unwrap_or(ctx.pixels_per_point()).max(0.5);
        w.init = Some(egui::vec2(winpos::px_to_pts(rect.w(), ppp), winpos::px_to_pts(rect.h(), ppp)));
    }
    let title = if w.hwnd == 0 && w.frames == 0 && cfg!(windows) { MARKER.to_owned() } else { name };
    let mut b = egui::ViewportBuilder::default()
        .with_title(title)
        .with_inner_size(w.init.unwrap_or(egui::vec2(DEFAULT_W_PT, DEFAULT_H_PT)))
        .with_min_inner_size([winpos::MIN_W_PT, winpos::MIN_H_PT]);
    if let Some(icon) = icon {
        b = b.with_icon(icon);
    }
    b
}

/// ウィンドウの中身。返り値＝閉じる。
fn window_ui(ui: &mut egui::Ui, class: egui::ViewportClass, skin: &Skin, model: &Model, st: &mut UiState, caption: crate::dwm::Caption) -> bool {
    let ctx = ui.ctx().clone();
    let embedded = class == egui::ViewportClass::EmbeddedWindow;
    if !embedded && ctx.input(|i| i.viewport().close_requested()) && !super::screen_input::keep_open(&ctx, st) {
        return true;
    }
    let Some(w) = st.screen.window.as_mut() else { return true };
    if std::mem::take(&mut w.raise) && !embedded {
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    }
    if !embedded {
        track(&ctx, w, caption);
        if w.want.is_none() {
            if let Some(rect) = w.rect {
                st.panes.screen_window = Some(ScreenWindowFile { rect, scale: w.scale, maximized: w.maximized });
            }
        }
    }
    st.screen.input(&ctx);
    let fullscreen = st.screen.window.as_ref().is_some_and(|w| w.fullscreen);
    // 全画面の間の Ctrl+Alt+Enter は、相手へ送らず全画面を終了（操作のキーを取る前に抜く）
    let mut leave = fullscreen && super::screen_input::take_leave_key(&ctx);
    super::screen_input::take_keys(&ctx, st);
    leave |= st.screen.op.take_leave_full() && fullscreen;
    if leave {
        st.screen.op.release_mods();
    }
    let (f11, esc) = ctx.input_mut(|i| (i.consume_key(egui::Modifiers::NONE, egui::Key::F11), fullscreen && i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)));
    let mut toggle = f11 || esc || leave;
    let pc = st.screen_window().map(str::to_owned);
    let full = ctx.content_rect();
    let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(full));
    inner.set_clip_rect(full);
    match pc {
        Some(pc) => {
            let mut draw = |ui: &mut egui::Ui, frame: egui::Frame| {
                egui::CentralPanel::default().frame(frame).show(ui, |ui| {
                    st.screen.appear();
                    toggle |= screen::body(ui, skin, model, st, &pc, Place::Window { fullscreen });
                });
            };
            // 全画面は余白なし（相手の画面を大きく）
            if fullscreen {
                draw(&mut inner, egui::Frame::NONE.fill(skin.bg_base));
            } else {
                skin.detached_frame(&mut inner, |ui| draw(ui, skin.drawer_frame()));
            }
        }
        None => {
            // PC の一覧は全画面にしない
            toggle = fullscreen;
            remote::watch_input(&ctx, st);
            skin.detached_frame(&mut inner, |ui| {
                egui::CentralPanel::default().frame(skin.drawer_frame()).show(ui, |ui| remote::picker(ui, skin, model, st));
            });
        }
    }
    if toggle {
        let now = st.screen.now();
        if let Some(w) = st.screen.window.as_mut() {
            w.fullscreen = !w.fullscreen;
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(w.fullscreen));
            let full = w.fullscreen.then_some(now);
            let r = &mut st.screen.remote;
            (r.bar_open, r.full_since, r.edge_since, r.handle_out, r.named) = (false, full, None, false, None);
            (r.hint_at, r.was_operating, r.operate_hinted, r.exit_since) = (full, None, false, None);
            ctx.request_repaint();
        }
    }
    if !embedded {
        crate::weight::apply(&ctx, st.font_weight);
    }
    false
}

/// 取っ手・位置・帯の色。全画面・最大化の間の大きさは覚えない（戻した時の大きさを残す）。
fn track(ctx: &egui::Context, w: &mut ScreenWin, caption: crate::dwm::Caption) {
    let maximized = ctx.input(|i| i.viewport().maximized == Some(true));
    let placed = w.want.is_none();
    if placed && !w.fullscreen && !w.maximize {
        w.maximized = maximized;
    }
    let record = !w.fullscreen && !maximized;
    let t = Tracked { hwnd: &mut w.hwnd, frames: &mut w.frames, want: &mut w.want, settled: &mut w.settled, rect: &mut w.rect, scale: &mut w.scale, caption: &mut w.caption, caption_redo: &mut w.caption_redo };
    floats::track(ctx, t, MARKER, false, record, caption);
    if w.maximize && w.want.is_none() {
        w.maximize = false;
        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
    }
}
