//! Wa-Ai のウィンドウの外へ出した会話のウィンドウ（Claude のアプリのように）。
//!
//! - 出し方: 枠の頭をつかんで Wa-Ai のウィンドウの外で離す・頭の右クリックか「ほかの操作」の「別のウィンドウで開く」。戻し方: ウィンドウの頭の「Wa-Ai に戻す」。
//!   ウィンドウの×（OS の閉じる）はそのウィンドウを閉じるだけ（会話は一覧に残る・どの枠にも開いていない状態に戻る）。Wa-Ai 本体を閉じると、出しているウィンドウの位置を覚えて、次に開いた時に戻す（panes.json）。
//! - 作り: egui の別の viewport（`show_viewport_immediate`＝本体の描きの途中でその場で描く）。本体と同じ `UiState`・`Model` を使う＝サーバーの接続は本体の 1 本のまま（ウィンドウごとに作らない）。
//!   ウィンドウの中は本体の枠と同じ描き（`panes::draw_pane`）。枠ごとの状態（流れ・入力欄・サイドバー）は枠について行く（`Pane` をそのままウィンドウへ移す）。
//! - 位置: 覚えた位置が今のモニターに見えなければ見える所へ寄せる（`winpos::restore_rect`）。ウィンドウの取っ手（HWND）は、ウィンドウを作る最初の 1 コマだけ目印の題を付けて探し、以後は物理ピクセルで直に置く・測る
//!   （モニターごとに DPI が違っても、egui の点を通さないのでずれない）。吸い付きは `winpos`（ウィンドウの手続きで `WM_MOVING` を直す）。
//! - 見た目: 帯の色は本体と同じ（`dwm`）・地は本体と同じ（和紙など）。字の大きさ・言葉の設定は全体で共通。

use super::panes::{self, Float, MAX_FLOATS, PaneCmd, Slot, Want};
use super::skin::Skin;
use super::title::shown_title;
use super::{TitleStyle, UiState, forward, input, is_narrow};
use crate::model::Model;
use crate::winpos::{self, Monitor, PRect};
use eframe::egui;
use pc_core::i18n::t;

/// ウィンドウの頭をつかんで離した所が、本体のウィンドウの外形から何点離れていれば「外」か。端に近い所で離しただけの取り違えを避ける。
const OUTSIDE_MARGIN: f32 = 6.0;
/// メニューから出すウィンドウの、斜めにずらす幅（点）。
const CASCADE_PT: f32 = 36.0;
/// 出すウィンドウの大きさの既定（点・枠の大きさが分からない時）。
const DEFAULT_W_PT: f32 = 900.0;
const DEFAULT_H_PT: f32 = 720.0;

/// ウィンドウの中の頼み（描き終わってから適用する）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FloatCmd {
    /// Wa-Ai のウィンドウへ戻す。
    Dock,
    /// ウィンドウを閉じる。
    Close,
}

/// 離した点 `pos`（本体のウィンドウの中の座標・無ければウィンドウの外へ出ている）が、ウィンドウの外形 `area` から `margin` 点より外か。
pub(super) fn outside_window(pos: Option<egui::Pos2>, area: egui::Rect, margin: f32) -> bool {
    match pos {
        None => true,
        Some(p) => !area.expand(margin).contains(p),
    }
}

/// ポインターが本体のウィンドウ（OS の帯も含めた外形）の外か。ウィンドウの位置が分からない時（試験）は、ウィンドウの中身の四角で見る。
pub(super) fn pointer_outside(ctx: &egui::Context, pos: Option<egui::Pos2>) -> bool {
    let (inner, outer, content) = ctx.input(|i| (i.viewport().inner_rect, i.viewport().outer_rect, i.content_rect()));
    let area = match (inner, outer) {
        (Some(inner), Some(outer)) => outer.translate(-inner.min.to_vec2()),
        _ => content,
    };
    outside_window(pos, area, OUTSIDE_MARGIN)
}

/// 外のウィンドウを本体のウィンドウの上で離した時の落とす先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DockTarget {
    /// 本体の枠（番）へ。
    Pane(usize),
    /// 空いている枠が無い: 新しい枠へ。
    New,
}

/// 落とす先: ポインターの下の枠が空いていればそこ・そうでなければ最初の空いている枠・空きが無ければ新しい枠。
pub(super) fn pick_dock(rects: &[(usize, egui::Rect)], is_empty: &dyn Fn(usize) -> bool, pos: egui::Pos2) -> DockTarget {
    if let Some((i, _)) = rects.iter().find(|(i, r)| r.contains(pos) && is_empty(*i)) {
        return DockTarget::Pane(*i);
    }
    match rects.iter().map(|(i, _)| *i).find(|i| is_empty(*i)) {
        Some(i) => DockTarget::Pane(i),
        None => DockTarget::New,
    }
}

/// 外のウィンドウの頭（OS の帯）をつかんで動かしている間・離した時に、本体のウィンドウの上かを見て、落とす先を縁取る／本体へ戻す。
/// `hover`＝動かしているウィンドウとポインターの位置・`dropped`＝離したウィンドウと位置（`winpos` がウィンドウの動きから渡す）。
fn dock_by_drag(ctx: &egui::Context, skin: &Skin, st: &mut UiState) {
    let over_main = |cx: i32, cy: i32| -> Option<egui::Pos2> {
        let ppp = ctx.pixels_per_point();
        let (inner, minimized) = ctx.input(|i| (i.viewport().inner_rect, i.viewport().minimized.unwrap_or(false)));
        let inner = inner?;
        if minimized || !winpos::point_in(main_rect_px(ctx), cx, cy) {
            return None;
        }
        Some(egui::pos2(winpos::px_to_pts(cx, ppp) - inner.min.x, winpos::px_to_pts(cy, ppp) - inner.min.y))
    };
    let target_at = |st: &UiState, pos: egui::Pos2| {
        let empty = |i: usize| st.panes.list.get(i).is_some_and(|p| p.sid.is_none());
        pick_dock(&st.dock_rects, &empty, pos)
    };
    if let Some((h, cx, cy)) = winpos::drag_hover() {
        if st.panes.floats.iter().any(|f| f.hwnd == h) {
            if let Some(pos) = over_main(cx, cy) {
                let r = match target_at(st, pos) {
                    DockTarget::Pane(i) => st.dock_rects.iter().find(|(k, _)| *k == i).map(|(_, r)| *r).unwrap_or(st.dock_total),
                    DockTarget::New => st.dock_total,
                };
                let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::NULL.with("float_dock_hint")));
                skin.paint_dock_target(&painter, r);
            }
        }
    }
    if let Some((h, cx, cy)) = winpos::take_dropped() {
        if let (Some(k), Some(pos)) = (st.panes.floats.iter().position(|f| f.hwnd == h), over_main(cx, cy)) {
            let target = match target_at(st, pos) {
                DockTarget::Pane(i) => Some(i),
                DockTarget::New => None,
            };
            st.dock_float_to(k, target);
            ctx.request_repaint();
        }
    }
}

/// 本体のウィンドウの外形（物理ピクセル）。分からなければ画面の左上寄りの既定。
fn main_rect_px(ctx: &egui::Context) -> PRect {
    let ppp = ctx.pixels_per_point();
    match ctx.input(|i| i.viewport().outer_rect) {
        Some(r) => PRect::new(winpos::pts_to_px(r.min.x, ppp), winpos::pts_to_px(r.min.y, ppp), winpos::pts_to_px(r.max.x, ppp), winpos::pts_to_px(r.max.y, ppp)),
        None => PRect::from_size(80, 80, 1280, 800),
    }
}

pub(super) fn scale_of(r: PRect, mons: &[Monitor]) -> u32 {
    winpos::monitor_of(r, mons).map_or(100, |m| m.scale)
}

/// ウィンドウの大きさ（点）を、物理ピクセルへ（下限つき）。
fn size_px(size: egui::Vec2, ppp: f32) -> (i32, i32) {
    (winpos::pts_to_px(size.x.max(winpos::MIN_W_PT), ppp), winpos::pts_to_px(size.y.max(winpos::MIN_H_PT), ppp))
}

/// メニューの「別のウィンドウで開く」: 本体のウィンドウから斜めにずらした位置（`k` は今出しているウィンドウの数）。
pub(super) fn want_for_menu(ctx: &egui::Context, k: usize, pane: egui::Vec2) -> Want {
    let ppp = ctx.pixels_per_point();
    let mons = winpos::monitors();
    let size = if pane.x >= winpos::MIN_W_PT && pane.y >= winpos::MIN_H_PT { pane } else { egui::vec2(DEFAULT_W_PT, DEFAULT_H_PT) };
    let r = winpos::cascade_rect(main_rect_px(ctx), k, size_px(size, ppp), winpos::pts_to_px(CASCADE_PT, ppp), &mons);
    Want::Exact(r, scale_of(r, &mons))
}

/// 頭をつかんで Wa-Ai のウィンドウの外で離した: ポインターの位置にウィンドウを置く（大きさは枠と同じ・モニターの拡大率が違えば換算する）。
pub(super) fn want_for_drop(ctx: &egui::Context, pane: egui::Vec2) -> Want {
    let Some((cx, cy)) = winpos::cursor() else { return want_for_menu(ctx, 0, pane) };
    let ppp = ctx.pixels_per_point();
    let mons = winpos::monitors();
    let (mut w, mut h) = size_px(pane, ppp);
    if let Some(m) = winpos::monitor_at(cx, cy, &mons) {
        let here = (ctx.native_pixels_per_point().unwrap_or(1.0) * 100.0).round() as u32;
        (w, h) = (winpos::rescale(w, here, m.scale), winpos::rescale(h, here, m.scale));
    }
    let r = winpos::float_rect_at(cx, cy, (w, h), &mons);
    Want::Exact(r, scale_of(r, &mons))
}

impl UiState {
    /// 枠 `i` を「別のウィンドウ」にできるか（会話を開いていて、ウィンドウが上限に達していない）。
    pub fn can_float(&self, i: usize) -> bool {
        self.panes.list.get(i).is_some_and(|p| p.sid.is_some()) && self.panes.floats.len() < MAX_FLOATS
    }

    /// 外のウィンドウのウィンドウのアイコン（本体と同じ・起動の時に 1 回入れる）。
    pub fn set_float_icon(&mut self, icon: egui::IconData) {
        self.float_icon = Some(std::sync::Arc::new(icon));
    }
}

/// 外のウィンドウを全部描く（本体の描きの終わりに呼ぶ）。`skin` は本体と同じ物。
pub(super) fn show_all(ctx: &egui::Context, skin: &Skin, model: &Model, st: &mut UiState) {
    // 「Wa-Ai に戻す」を押した後など、本体のウィンドウを前に出す
    if std::mem::take(&mut st.raise_main) {
        ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Focus);
    }
    if st.panes.floats.is_empty() {
        st.panes.raise = None;
        return;
    }
    dock_by_drag(ctx, skin, st);
    if st.panes.floats.is_empty() {
        return;
    }
    let raise = st.panes.raise.take();
    let caption = float_caption(skin, st.dark);
    let mut k = 0;
    while k < st.panes.floats.len() {
        let id = st.panes.floats[k].viewport_id();
        let builder = builder_for(ctx, st, k, model);
        let raised = raise == Some(st.panes.floats[k].pane.uid);
        let mut out: Option<FloatCmd> = None;
        ctx.show_viewport_immediate(id, builder, |ui, class| {
            if let Some(c) = float_ui(ui, class, skin, model, st, k, raised, caption) {
                out = Some(c);
            }
        });
        match out {
            Some(FloatCmd::Dock) => st.dock_float(k),
            Some(FloatCmd::Close) => st.close_float(k),
            None => k += 1,
        }
    }
}

/// OS の帯に当てる色（本体と同じ決め）。外のウィンドウはいつも OS の帯を使う（ウィンドウ型のスキンでも）。
pub(super) fn float_caption(skin: &Skin, dark: bool) -> crate::dwm::Caption {
    let bar = (skin.title_style() != TitleStyle::None).then_some((skin.bg_title, skin.title_fg));
    crate::dwm::Caption::of(bar, skin.bg_base, skin.text_main, dark)
}

/// ウィンドウの題（会話の題・会話がまだ読めていなければ Wa-Ai だけ）。
fn window_title(model: &Model, sid: Option<&str>) -> String {
    match sid.and_then(|id| model.session(id)) {
        Some(s) => {
            let name = shown_title(s);
            if name.is_empty() { "Wa-Ai".to_owned() } else { format!("{name} - Wa-Ai") }
        }
        None => "Wa-Ai".to_owned(),
    }
}

/// ウィンドウを作る・毎コマ渡す材料。位置と大きさはウィンドウを作る時の物を毎コマ同じ値で渡す（変えるとウィンドウへ命令が行って、利用者の動かした位置とぶつかる）。
fn builder_for(ctx: &egui::Context, st: &mut UiState, k: usize, model: &Model) -> egui::ViewportBuilder {
    let icon = st.float_icon.clone();
    let title = {
        let f = &st.panes.floats[k];
        // ウィンドウの取っ手が見つかるまで（作った最初の 1 コマ）は、目印の題
        if f.hwnd == 0 && f.frames == 0 && cfg!(windows) { f.marker_title() } else { window_title(model, f.pane.sid.as_deref()) }
    };
    if st.panes.floats[k].init.is_none() {
        let mons = winpos::monitors();
        let ppp = ctx.pixels_per_point();
        let f = &mut st.panes.floats[k];
        let (rect, scale) = match f.want {
            Some(Want::Exact(r, s)) => (r, s),
            Some(Want::Restore(r, s)) => {
                let fixed = winpos::restore_rect(r, s, &mons);
                (fixed, scale_of(fixed, &mons))
            }
            None => {
                let r = f.rect.unwrap_or_else(|| PRect::from_size(120, 120, winpos::pts_to_px(DEFAULT_W_PT, ppp), winpos::pts_to_px(DEFAULT_H_PT, ppp)));
                (r, f.scale)
            }
        };
        f.want = Some(Want::Exact(rect, scale));
        f.rect = Some(rect);
        f.scale = scale;
        // 点への換算は、ウィンドウを作る時の目安だけ（位置も大きさも、作った後に物理ピクセルで直に置く・`track_window`）
        let ppp = ctx.native_pixels_per_point().unwrap_or(ppp).max(0.5);
        f.init = Some(egui::vec2(winpos::px_to_pts(rect.w(), ppp), winpos::px_to_pts(rect.h(), ppp)));
    }
    let size = st.panes.floats[k].init.unwrap_or(egui::vec2(DEFAULT_W_PT, DEFAULT_H_PT));
    let mut b = egui::ViewportBuilder::default()
        .with_title(title)
        .with_inner_size(size)
        .with_min_inner_size([winpos::MIN_W_PT, winpos::MIN_H_PT]);
    if let Some(icon) = icon {
        b = b.with_icon(icon);
    }
    b
}

/// ウィンドウ 1 枚の中身。本体の枠 1 枚と同じ描き（`panes::draw_pane`）で、右のサイドバーは枠ごと。
#[allow(clippy::too_many_arguments)]
fn float_ui(ui: &mut egui::Ui, class: egui::ViewportClass, skin: &Skin, model: &Model, st: &mut UiState, k: usize, raised: bool, caption: crate::dwm::Caption) -> Option<FloatCmd> {
    let ctx = ui.ctx().clone();
    let embedded = class == egui::ViewportClass::EmbeddedWindow;
    // 画面共有を操作中の Alt+F4 では閉じない
    if !embedded && ctx.input(|i| i.viewport().close_requested()) && !super::screen_input::keep_open(&ctx, st) {
        return Some(FloatCmd::Close);
    }
    if raised && !embedded {
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    }
    if !embedded {
        track_window(&ctx, st, k, caption);
    }
    // ウィンドウが前に出た時は、追う会話の順をこのウィンドウの会話が先になるよう更新する
    let focused = ctx.input(|i| i.focused);
    if focused && !st.panes.floats[k].was_focused {
        st.panes.touch_float(k);
    }
    st.panes.floats[k].was_focused = focused;

    // 本体の描きの頭（`show_in`）と同じ、このウィンドウの入力まわりの用意
    forward::begin_frame(&ctx, st);
    st.screen.input(&ctx);
    super::screen_input::take_keys(&ctx, st);
    input::track_ime(ui, st);
    if ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { pressed: true, .. } | egui::Event::Text(_) | egui::Event::Ime(_) | egui::Event::Paste(_)))) {
        st.last_key_at = ui.input(|i| i.time);
    }
    if ui.input(|i| i.pointer.any_pressed()) {
        st.press_started = ui.input(|i| i.time);
    }
    super::terminal::take_keys(ui.ctx(), model, st); // このウィンドウのサイドバーのターミナルへ直接入力している間（フォーカスはウィンドウごと）
    if ctx.input_mut(|i| i.consume_shortcut(&super::REMOTE_KEY)) {
        st.open_remote(None);
    }
    let saved_jump = st.jump_key.take();
    st.jump_key = if ctx.input_mut(|i| i.consume_shortcut(&egui::KeyboardShortcut::new(egui::Modifiers::ALT, egui::Key::ArrowUp))) {
        Some(-1)
    } else if ctx.input_mut(|i| i.consume_shortcut(&egui::KeyboardShortcut::new(egui::Modifiers::ALT, egui::Key::ArrowDown))) {
        Some(1)
    } else {
        None
    };
    let saved_fits = std::mem::replace(&mut st.side_fits, true);
    let narrow = is_narrow(&ctx);

    let full = ctx.content_rect();
    let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(full));
    inner.set_clip_rect(full);
    let mut cmd: Option<PaneCmd> = None;
    skin.detached_frame(&mut inner, |ui| {
        // 状態欄が無いウィンドウの代わりに、送れなかった知らせ等を下に 1 行（このウィンドウが前にある間だけ・押すと消える）
        if focused {
            notice_strip(ui, skin, st);
        }
        egui::CentralPanel::default().frame(skin.pane_area_frame()).show(ui, |ui| {
            let rect = ui.available_rect_before_wrap();
            cmd = panes::draw_pane(ui, skin, model, st, Slot::Float(k), rect, rect, false, narrow, None).0;
        });
    });
    forward::show_menu(&mut inner, skin, model, st);

    st.side_fits = saved_fits;
    st.jump_key = saved_jump;
    // 字の太さの段の重ね描き（このウィンドウの分・ウィンドウの外の別のウィンドウの時だけ＝本体のウィンドウの中に出すウィンドウは本体の分で当たる）
    if !embedded {
        crate::weight::apply(&ctx, st.font_weight);
    }
    (cmd == Some(PaneCmd::Dock)).then_some(FloatCmd::Dock)
}

/// 外のウィンドウの下の知らせ（本体の状態欄の知らせと同じ物・失敗は差し色）。押すと消す。
fn notice_strip(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState) {
    let Some(text) = st.notice.clone() else { return };
    let color = if st.notice_fail_for.as_deref() == Some(text.as_str()) { skin.st_fail } else { skin.text_main };
    let resp = egui::Panel::bottom("float_notice")
        .frame(skin.card_frame().fill(skin.bg_panel.to_opaque()))
        .resizable(false)
        .show(ui, |ui| {
            ui.add(egui::Label::new(egui::RichText::new(&text).small().color(color)).wrap().sense(egui::Sense::click()))
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(t("status.notice_close_hover"))
        })
        .inner;
    if resp.clicked() {
        st.notice = None;
        st.notice_fail_for = None;
        st.notice_shown = None;
        st.notice_open = false;
        ui.ctx().request_repaint();
    }
}

/// 外の会話のウィンドウの取っ手・位置・帯の色。
fn track_window(ctx: &egui::Context, st: &mut UiState, k: usize, caption: crate::dwm::Caption) {
    let f: &mut Float = &mut st.panes.floats[k];
    let marker = f.marker_title();
    let w = Tracked { hwnd: &mut f.hwnd, frames: &mut f.frames, want: &mut f.want, settled: &mut f.settled, rect: &mut f.rect, scale: &mut f.scale, caption: &mut f.caption, caption_redo: &mut f.caption_redo };
    track(ctx, w, &marker, true, true, caption);
}

/// 自分で置く別の OS のウィンドウ（会話のウィンドウ・画面共有のウィンドウ）の覚え。
pub(super) struct Tracked<'a> {
    pub hwnd: &'a mut isize,
    pub frames: &'a mut u32,
    pub want: &'a mut Option<Want>,
    pub settled: &'a mut u8,
    pub rect: &'a mut Option<PRect>,
    pub scale: &'a mut u32,
    pub caption: &'a mut Option<crate::dwm::Caption>,
    pub caption_redo: &'a mut u8,
}

/// ウィンドウの取っ手を見つけて置く・位置を覚える・OS の帯の色を当てる（Windows の本物のウィンドウだけ）。
/// `marker`＝作った最初の 1 コマの題（取っ手を探す）・`snap`＝縁の吸い付き・`record`＝今の位置を覚える（全画面・最大化の間は覚えない）。
pub(super) fn track(ctx: &egui::Context, f: Tracked<'_>, marker: &str, snap: bool, record: bool, caption: crate::dwm::Caption) {
    *f.frames = f.frames.saturating_add(1);
    if *f.hwnd == 0 && *f.frames <= 3 {
        if let Some(h) = winpos::find_window(marker) {
            *f.hwnd = h;
            if snap {
                winpos::install_snap(h);
            }
        }
    }
    if *f.hwnd != 0 && !winpos::is_window(*f.hwnd) {
        *f.hwnd = 0;
        *f.frames = 4; // 取っ手が古くなった（探し直さない）
    }
    let hwnd = *f.hwnd;
    if hwnd != 0 {
        if let Some(Want::Exact(target, _)) = *f.want {
            // 置く（物理ピクセルのまま直に）。モニターの拡大率が違う所へ置くと OS が大きさを換算し直すので、収まったのを 2 コマ続けて確かめるまで置き直す
            if winpos::window_rect(hwnd) == Some(target) {
                *f.settled += 1;
                if *f.settled >= 2 {
                    *f.want = None;
                }
            } else if *f.frames > 40 {
                *f.want = None; // 収まらないウィンドウ（大きさの下限など）は諦めて、今ある位置を覚える
            } else {
                *f.settled = 0;
                winpos::place(hwnd, target);
            }
            ctx.request_repaint();
        } else if record && !winpos::is_minimized(hwnd) {
            if let Some(r) = winpos::window_rect(hwnd) {
                if *f.rect != Some(r) {
                    *f.rect = Some(r);
                    *f.scale = scale_of(r, &winpos::monitors());
                }
            }
        }
    } else if record {
        // 取っ手が見つからない時（Windows 以外・試験）: egui が知るウィンドウの位置で代える
        let ppp = ctx.pixels_per_point();
        if let Some(o) = ctx.input(|i| i.viewport().outer_rect) {
            let r = PRect::new(winpos::pts_to_px(o.min.x, ppp), winpos::pts_to_px(o.min.y, ppp), winpos::pts_to_px(o.max.x, ppp), winpos::pts_to_px(o.max.y, ppp));
            if r.is_sane() {
                *f.rect = Some(r);
            }
        }
    }
    // 帯の色: 作った直後は OS がウィンドウの様式を整え終わるまで数コマ続けて当てる・以後は変わった時だけ
    if hwnd != 0 {
        let redo = *f.caption_redo > 0;
        if redo || *f.caption != Some(caption) {
            *f.caption_redo = f.caption_redo.saturating_sub(1);
            *f.caption = Some(caption);
            crate::dwm::apply_hwnd(hwnd, caption);
            if *f.caption_redo > 0 {
                ctx.request_repaint();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_dropped_on_the_main_window_goes_to_the_empty_pane_under_it_else_the_first_empty_one_else_a_new_pane() {
        let r = |l: f32, rr: f32| egui::Rect::from_min_max(egui::pos2(l, 0.0), egui::pos2(rr, 500.0));
        let rects = [(0, r(0.0, 500.0)), (1, r(500.0, 1000.0)), (2, r(1000.0, 1500.0))];
        let empty = |i: usize| i == 1 || i == 2;
        assert_eq!(pick_dock(&rects, &empty, egui::pos2(700.0, 100.0)), DockTarget::Pane(1), "下の枠が空いている");
        assert_eq!(pick_dock(&rects, &empty, egui::pos2(1200.0, 100.0)), DockTarget::Pane(2));
        assert_eq!(pick_dock(&rects, &empty, egui::pos2(100.0, 100.0)), DockTarget::Pane(1), "下の枠が埋まっていれば最初の空き");
        assert_eq!(pick_dock(&rects, &|_| false, egui::pos2(100.0, 100.0)), DockTarget::New, "空きが無ければ新しい枠");
        assert_eq!(pick_dock(&[], &|_| false, egui::pos2(0.0, 0.0)), DockTarget::New);
    }

    #[test]
    fn a_release_outside_the_main_window_is_outside_and_one_inside_or_near_the_edge_is_not() {
        let area = egui::Rect::from_min_size(egui::pos2(0.0, -32.0), egui::vec2(1600.0, 932.0)); // 帯を含む外形（ウィンドウの中身の座標）
        assert!(!outside_window(Some(egui::pos2(800.0, 400.0)), area, OUTSIDE_MARGIN), "中");
        assert!(!outside_window(Some(egui::pos2(-4.0, 400.0)), area, OUTSIDE_MARGIN), "縁から数点はみ出しただけは外としない");
        assert!(outside_window(Some(egui::pos2(-40.0, 400.0)), area, OUTSIDE_MARGIN), "左の外");
        assert!(outside_window(Some(egui::pos2(1700.0, 400.0)), area, OUTSIDE_MARGIN), "右の外");
        assert!(outside_window(Some(egui::pos2(800.0, 1000.0)), area, OUTSIDE_MARGIN), "下の外");
        assert!(outside_window(None, area, OUTSIDE_MARGIN), "ポインターが窓から出ていれば外");
    }
}
