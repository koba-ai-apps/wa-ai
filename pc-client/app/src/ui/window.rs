//! ウィンドウ（レトロウィンドウ）の部品: タイトルバー付きの立体の箱・ウィンドウのまわりの地・四角い溝と立体のつまみのスクロールバー。
//! `Skin::windowed()`（一重の縁＋タイトルバーあり）の時だけ描き、ほかのスキンは今まで通り（箱も帯も作らず、中身をそのまま出す）。
//! 値（ウィンドウの外・中の余白・行の高さ・字の間の詰め）は `skins/*.toml` の役割（`gap_window`・`pad_window`・`row_h_list`・`space_scale`）。画面（ui/*.rs）は数字を直に書かず、ここの部品か `Skin::sp` を通す。

use super::skin::{Skin, snap_rect};
use crate::model::AiKind;
use eframe::egui::{self, Color32, CornerRadius, CursorIcon, Frame, Margin, Painter, PointerButton, Rect, ResizeDirection, RichText, Sense, Shape, Stroke, Vec2, ViewportCommand, WidgetInfo};
use pc_core::i18n::t;

/// ウィンドウの縁の太さ（点）＝外の線 1＋立体の縁 2。ウィンドウの中身はこの分だけ内に置く。
pub const WINDOW_EDGE: f32 = 3.0;
/// 外のアプリ枠のタイトルバーの高さ（点）。
const APP_TITLE_H: f32 = 28.0;
/// スクロールバーの太さ（点）・つまみの最小の長さ（点）。四角い溝＋立体のつまみ（レトロウィンドウ・98）。
const BAR_W: f32 = 14.0;
const HANDLE_MIN: f32 = 24.0;
/// `ai_badge` の左右の内側余白（点）。
const AI_BADGE_PAD_X: i8 = 4;

/// 和紙の画像（スマホの Wa-Ai と同じ `washi.jpg`・780×780 px＝260 点ごとに繰り返す）。exe に入れる。
const WASHI_JPG: &[u8] = WASHI_BYTES;
/// 和紙の画像の中身（試験が読めるか確かめる）。
pub const WASHI_BYTES: &[u8] = include_bytes!("../../assets/washi.jpg");
/// 画像 1 枚の一辺（点）。スマホは 260dp ごと（3 倍の細かさの画像）。
const WASHI_TILE: f32 = 260.0;

/// 和紙の画像の texture（最初の1回だけ読む）。読めなければ None（地の色だけになる・読めなかった事も覚えて、毎回読み直さない）。
fn washi_texture(ctx: &egui::Context, bytes: &[u8]) -> Option<egui::TextureHandle> {
    let key = egui::Id::NULL.with("tact_washi_tile");
    let failed = egui::Id::NULL.with("tact_washi_failed");
    if let Some(t) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(key)) {
        return Some(t);
    }
    if ctx.data(|d| d.get_temp::<bool>(failed)).unwrap_or(false) {
        return None;
    }
    let Some(img) = image::load_from_memory(bytes).ok().map(|i| i.into_rgba8()) else {
        ctx.data_mut(|d| d.insert_temp(failed, true));
        return None;
    };
    let size = [img.width() as usize, img.height() as usize];
    let opts = egui::TextureOptions {
        magnification: egui::TextureFilter::Linear,
        minification: egui::TextureFilter::Linear,
        wrap_mode: egui::TextureWrapMode::Repeat,
        mipmap_mode: Some(egui::TextureFilter::Linear),
    };
    let tex = ctx.load_texture("washi", egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()), opts);
    ctx.data_mut(|d| d.insert_temp(key, tex.clone()));
    Some(tex)
}

/// `rect` いっぱいに和紙の画像を並べて敷く（左上から 260 点ごと・texture の繰り返し1枚のパネルで描く）。先に地の色 `ground`（`bg_base`）で全面を塗ってから画像を重ねる＝画像が読めなくても地の色になる。
pub fn paint_washi(ui: &egui::Ui, rect: Rect, ground: Color32) {
    paint_washi_from(ui, rect, ground, WASHI_JPG);
}

fn paint_washi_from(ui: &egui::Ui, rect: Rect, ground: Color32, bytes: &[u8]) {
    ui.painter().rect_filled(rect, CornerRadius::ZERO, ground);
    let Some(tex) = washi_texture(ui.ctx(), bytes) else { return };
    let mut mesh = egui::Mesh::with_texture(tex.id());
    let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(rect.width() / WASHI_TILE, rect.height() / WASHI_TILE));
    mesh.add_rect_with_uv(rect, uv, Color32::WHITE);
    ui.painter().add(Shape::mesh(mesh));
}

/// スクロール領域の中身の印（読み上げの木で ScrollView）。画面の部品が「送りの中」か固定の場所かを、読み上げの木をたどって見分けられる。
fn mark_scrolled(ui: &egui::Ui) {
    ui.ctx().accesskit_node_builder(ui.unique_id(), |n| n.set_role(egui::accesskit::Role::ScrollView));
}

impl Skin {
    /// 左の一覧のパネルの枠。ウィンドウの時は、ウィンドウのまわりの地（`bg_base`）＝ウィンドウとウィンドウ・画面の端の間（`gap_window`）をあける。それ以外は `panel_frame`。
    pub fn left_frame(&self) -> Frame {
        if !self.windowed() {
            // 上は詰める（一覧の上の行を低く）
            return self.panel_frame().inner_margin(egui::Margin { left: 8, right: 8, top: 2, bottom: 8 });
        }
        Frame::new().fill(self.bg_base).inner_margin(self.margin_lrtb(self.gap_window, self.gap_window / 2.0, self.gap_window, self.gap_window))
    }

    /// 右のパネル（サイドバー）のまわりの地。ウィンドウの時はウィンドウとウィンドウの間を `gap_window` あける（右は画面の端）。
    pub fn drawer_ground_frame(&self) -> Frame {
        Frame::new().fill(self.bg_base).inner_margin(self.margin_lrtb(self.gap_window / 2.0, self.gap_window, self.gap_window, self.gap_window))
    }

    /// 真ん中の枠（ペイン）が並ぶ全面の地。余白は無い（枠ごとの余白は `center_frame`）。ウィンドウの時は、ウィンドウのまわりの地（`bg_base`）に `gap_window` の間。
    pub fn pane_area_frame(&self) -> Frame {
        if !self.windowed() {
            return Frame::new().fill(self.ground_fill(self.bg_base));
        }
        Frame::new().fill(self.bg_base).inner_margin(self.margin_lrtb(self.gap_window / 2.0, self.gap_window, self.gap_window, self.gap_window))
    }

    /// 真ん中の全面ページ（設定・新しい会話）のまわり。ウィンドウの時はウィンドウのまわりの地（`pane_area_frame`）・それ以外は `center_frame`。
    pub fn page_frame(&self, narrow: bool) -> Frame {
        if self.windowed() { self.pane_area_frame() } else { self.center_frame(narrow) }
    }

    /// 枠（ペイン）1枚の中身の枠（会話の頭と流れ）。ウィンドウの時は落ち着きのある灰ベージュ（`bg_panel`）・余白はウィンドウの中の余白（`pad_window`）。それ以外は `center_frame`。
    pub fn pane_frame(&self, narrow: bool) -> Frame {
        if !self.windowed() {
            return self.center_frame(narrow);
        }
        Frame::new().fill(self.bg_panel).inner_margin(self.margin_xy(self.pad_window, 6.0))
    }

    /// アプリ全体の外枠（自前のレトロ OS タイトルバー＋3D 立体縁＋8方向リサイズ）。ウィンドウでないスキンは何も足さず `add` をそのまま呼ぶ。
    pub fn app_frame(&self, ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
        if !self.windowed() {
            // 和紙: 先に和紙の画像を全面に敷く（地の枠はその上にベールを重ね、中身はさらにその上に載る）
            if self.washi {
                paint_washi(ui, ui.ctx().content_rect(), self.bg_base);
            }
            add(ui);
            return;
        }
        let full = ui.available_rect_before_wrap();
        ui.painter().rect_filled(full, CornerRadius::ZERO, self.bg_base);
        let maximized = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
        let inner = if maximized { full } else { full.shrink(WINDOW_EDGE) };
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
        child.set_clip_rect(inner.intersect(ui.clip_rect()));
        let bar_h = self.sp(APP_TITLE_H);
        egui::Panel::top("app_chrome").frame(Frame::NONE).resizable(false).exact_size(bar_h).show(&mut child, |ui| {
            self.app_title_bar(ui, title, bar_h, maximized);
        });
        add(&mut child);
        if !maximized {
            self.paint_app_outer_edge(ui.painter(), full);
            self.app_resize_handles(ui, full);
        }
        ui.advance_cursor_after_rect(full);
    }

    /// 外のウィンドウ（Wa-Ai のウィンドウの外へ出した会話のウィンドウ）の全面の地: OS の帯をそのまま使うウィンドウなので、自前の帯・縁は付けない。和紙なら和紙の画像・ウィンドウ型ならウィンドウのまわりの地。
    pub fn detached_frame(&self, ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
        let full = ui.ctx().content_rect();
        if self.windowed() {
            ui.painter().rect_filled(full, CornerRadius::ZERO, self.bg_base);
        } else if self.washi {
            paint_washi(ui, full, self.bg_base);
        }
        add(ui);
    }

    fn app_title_bar(&self, ui: &mut egui::Ui, title: &str, h: f32, maximized: bool) {
        let bar = ui.available_rect_before_wrap();
        let bar = Rect::from_min_size(bar.min, Vec2::new(bar.width(), h));
        let ppp = ui.ctx().pixels_per_point();
        let px = 1.0 / ppp;
        let snapped = snap_rect(bar, ppp);
        ui.painter().add(Shape::mesh(self.title_gradient_mesh(snapped)));
        // タイトルバー下の 1px 区切り線
        ui.painter().rect_filled(Rect::from_min_max(egui::pos2(snapped.left(), snapped.bottom() - px), snapped.max), CornerRadius::ZERO, self.bevel_outer_lo);

        let btn_side = (h - 6.0).max(16.0);
        let gap = 3.0;
        let pad_x = 6.0;
        let total_btns_w = btn_side * 3.0 + gap * 2.0 + pad_x;
        let drag_rect = Rect::from_min_max(bar.min, egui::pos2((bar.right() - total_btns_w).max(bar.left()), bar.bottom()));
        let drag = ui.interact(drag_rect, ui.scope_id().with("app_title_drag"), Sense::click_and_drag());
        if drag.double_clicked() {
            ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!maximized));
        } else if drag.drag_started_by(PointerButton::Primary) {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }

        // 左の小さなアプリ印＋太字タイトル
        let icon_rect = Rect::from_center_size(egui::pos2(bar.left() + 14.0, bar.center().y), Vec2::splat(13.0));
        let icon_r = CornerRadius::same(self.rounding.min(2));
        ui.painter().rect_filled(icon_rect, icon_r, self.bg_elev);
        ui.painter().rect_stroke(icon_rect, icon_r, Stroke::new(1.0, self.bevel_outer_lo), egui::StrokeKind::Inside);
        let inner_dot = icon_rect.shrink(3.5);
        ui.painter().rect_filled(inner_dot, CornerRadius::ZERO, self.bg_title);

        let font = egui::TextStyle::Body.resolve(ui.style());
        let g = ui.painter().layout_no_wrap(title.to_owned(), font, self.head_color());
        let tx = icon_rect.right() + 7.0;
        let ty = bar.center().y - g.size().y / 2.0;
        ui.painter().galley(egui::pos2(tx, ty), g.clone(), self.head_color());
        ui.painter().galley(egui::pos2(tx + 0.6, ty), g, self.head_color());

        // 右の 3 つの四角い 3D キャプションボタン（最小化・最大化/元に戻す・閉じる）
        let top = (bar.center().y - btn_side / 2.0).round();
        let mut bx = bar.right() - pad_x - btn_side;
        if self.app_caption_btn(ui, Rect::from_min_size(egui::pos2(bx, top), Vec2::splat(btn_side)), 2, t("win.close")).clicked() {
            ui.ctx().send_viewport_cmd(ViewportCommand::Close);
        }
        bx -= btn_side + gap;
        if self.app_caption_btn(ui, Rect::from_min_size(egui::pos2(bx, top), Vec2::splat(btn_side)), 1, t("win.maximize")).clicked() {
            ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!maximized));
        }
        bx -= btn_side + gap;
        if self.app_caption_btn(ui, Rect::from_min_size(egui::pos2(bx, top), Vec2::splat(btn_side)), 0, t("win.minimize")).clicked() {
            ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true));
        }
        ui.advance_cursor_after_rect(bar);
    }

    fn app_caption_btn(&self, ui: &mut egui::Ui, rect: Rect, kind: u8, label: &str) -> egui::Response {
        let resp = ui.interact(rect, ui.scope_id().with(("app_cap", kind)), Sense::click());
        resp.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, label));
        let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
        if ui.is_rect_visible(rect) {
            let pressed = resp.is_pointer_button_down_on();
            let p = ui.painter();
            let r = CornerRadius::same(self.rounding.min(2));
            let fill = if self.double_edge() { self.bg_elev } else if pressed { self.accent_soft } else if resp.hovered() { self.bg_card } else { self.bg_elev };
            p.rect_filled(rect, r, fill);
            if !self.double_edge() {
                p.rect_stroke(rect, r, Stroke::new(1.0, self.border_strong), egui::StrokeKind::Inside);
            }
            self.paint_bevel(p, rect, !pressed);
            let fg = self.text_main;
            let shift = if pressed { if self.double_edge() { 1.0 / ui.ctx().pixels_per_point() } else { 0.8 } } else { 0.0 };
            let c = rect.center() + Vec2::splat(shift);
            let st = Stroke::new(1.5, fg);
            match kind {
                0 => {
                    // 最小化: 下寄りの横棒
                    p.line_segment([egui::pos2(c.x - 4.5, c.y + 3.0), egui::pos2(c.x + 4.5, c.y + 3.0)], Stroke::new(2.0, fg));
                }
                1 => {
                    // 最大化: 四角（上辺だけ太め）
                    let r = Rect::from_center_size(c, Vec2::splat(9.0));
                    p.rect_stroke(r, CornerRadius::ZERO, st, egui::StrokeKind::Inside);
                    p.line_segment([r.left_top(), r.right_top()], Stroke::new(2.5, fg));
                }
                _ => {
                    // 閉じる: ×
                    p.line_segment([c + Vec2::new(-4.0, -4.0), c + Vec2::new(4.0, 4.0)], st);
                    p.line_segment([c + Vec2::new(-4.0, 4.0), c + Vec2::new(4.0, -4.0)], st);
                }
            }
        }
        resp
    }

    fn paint_app_outer_edge(&self, painter: &Painter, rect: Rect) {
        if self.double_edge() {
            self.paint_bevel(painter, rect, true);
            return;
        }
        let ppp = painter.ctx().pixels_per_point();
        let px = 1.0 / ppp;
        let outer = snap_rect(rect, ppp);
        painter.rect_stroke(outer, CornerRadius::ZERO, Stroke::new(px, self.border_strong), egui::StrokeKind::Inside);
        let inner = outer.shrink(px);
        let bw = 2.0 * px;
        painter.rect_filled(Rect::from_min_max(inner.min, egui::pos2(inner.right(), inner.top() + bw)), CornerRadius::ZERO, self.bevel_outer_hi);
        painter.rect_filled(Rect::from_min_max(inner.min, egui::pos2(inner.left() + bw, inner.bottom())), CornerRadius::ZERO, self.bevel_outer_hi);
        painter.rect_filled(Rect::from_min_max(egui::pos2(inner.left(), inner.bottom() - bw), inner.max), CornerRadius::ZERO, self.bevel_outer_lo);
        painter.rect_filled(Rect::from_min_max(egui::pos2(inner.right() - bw, inner.top()), inner.max), CornerRadius::ZERO, self.bevel_outer_lo);
    }

    fn app_resize_handles(&self, ui: &mut egui::Ui, full: Rect) {
        let edge = 5.0;
        let corner = 10.0;
        let (l, t, r, b) = (full.left(), full.top(), full.right(), full.bottom());
        let zones = [
            ("nw", Rect::from_min_max(egui::pos2(l, t), egui::pos2(l + corner, t + corner)), ResizeDirection::NorthWest, CursorIcon::ResizeNwSe),
            ("ne", Rect::from_min_max(egui::pos2(r - corner, t), egui::pos2(r, t + corner)), ResizeDirection::NorthEast, CursorIcon::ResizeNeSw),
            ("sw", Rect::from_min_max(egui::pos2(l, b - corner), egui::pos2(l + corner, b)), ResizeDirection::SouthWest, CursorIcon::ResizeNeSw),
            ("se", Rect::from_min_max(egui::pos2(r - corner, b - corner), egui::pos2(r, b)), ResizeDirection::SouthEast, CursorIcon::ResizeNwSe),
            ("n", Rect::from_min_max(egui::pos2(l + corner, t), egui::pos2(r - corner, t + edge)), ResizeDirection::North, CursorIcon::ResizeVertical),
            ("s", Rect::from_min_max(egui::pos2(l + corner, b - edge), egui::pos2(r - corner, b)), ResizeDirection::South, CursorIcon::ResizeVertical),
            ("w", Rect::from_min_max(egui::pos2(l, t + corner), egui::pos2(l + edge, b - corner)), ResizeDirection::West, CursorIcon::ResizeHorizontal),
            ("e", Rect::from_min_max(egui::pos2(r - edge, t + corner), egui::pos2(r, b - corner)), ResizeDirection::East, CursorIcon::ResizeHorizontal),
        ];
        for (tag, zone, dir, cursor) in zones {
            let resp = ui.interact(zone, ui.scope_id().with(("app_resize", tag)), Sense::click_and_drag()).on_hover_cursor(cursor);
            if resp.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_pressed()) {
                ui.ctx().send_viewport_cmd(ViewportCommand::BeginResize(dir));
            }
        }
    }

    /// ウィンドウの縁（外の線 1px＋立体の縁 2px・左上 `bevel_outer_hi`／右下 `bevel_outer_lo`・外の線は `border_sub`・角は `rounding`）。`rect` はウィンドウの外形。
    /// 立体の縁は角の丸みの分だけ短く引く（角は外の線の丸みだけ）。ウィンドウでないスキンは何もしない。
    pub fn paint_window_edge(&self, painter: &Painter, rect: Rect) {
        if !self.windowed() || rect.width() < 12.0 || rect.height() < 12.0 {
            return;
        }
        if self.double_edge() {
            self.paint_bevel(painter, rect, true);
            return;
        }
        let ppp = painter.ctx().pixels_per_point();
        let px = 1.0 / ppp;
        let outer = snap_rect(rect, ppp);
        let radius = CornerRadius::same(self.rounding);
        painter.rect_stroke(outer, radius, Stroke::new(px, self.border_sub), egui::StrokeKind::Inside);
        let (inner, bw, cut) = (outer.shrink(px), 2.0 * px, self.rounding as f32);
        let hi = [
            Rect::from_min_max(egui::pos2(inner.left() + cut, inner.top()), egui::pos2(inner.right() - cut, inner.top() + bw)),
            Rect::from_min_max(egui::pos2(inner.left(), inner.top() + cut), egui::pos2(inner.left() + bw, inner.bottom() - cut)),
        ];
        let lo = [
            Rect::from_min_max(egui::pos2(inner.left() + cut, inner.bottom() - bw), egui::pos2(inner.right() - cut, inner.bottom())),
            Rect::from_min_max(egui::pos2(inner.right() - bw, inner.top() + cut), egui::pos2(inner.right(), inner.bottom() - cut)),
        ];
        for r in hi {
            painter.rect_filled(r, CornerRadius::ZERO, self.bevel_outer_hi);
        }
        for r in lo {
            painter.rect_filled(r, CornerRadius::ZERO, self.bevel_outer_lo);
        }
    }

    /// ウィンドウの凹みの縁（外の線 1px＋凹みの立体の縁 2px・左上 `bevel_outer_lo`／右下 `bevel_outer_hi`・外の線は `border_sub`・角は `rounding`）。`rect` は外形。
    /// 立体の縁は角の丸みの分だけ短く引く（角は外の線の丸みだけ）。ウィンドウでないスキンは何もしない。
    pub fn paint_sunken_edge(&self, painter: &Painter, rect: Rect) {
        if !self.windowed() || rect.width() < 8.0 || rect.height() < 8.0 {
            return;
        }
        if self.double_edge() {
            self.paint_bevel(painter, rect, false);
            return;
        }
        let ppp = painter.ctx().pixels_per_point();
        let px = 1.0 / ppp;
        let outer = snap_rect(rect, ppp);
        let radius = CornerRadius::same(self.rounding);
        painter.rect_stroke(outer, radius, Stroke::new(px, self.border_sub), egui::StrokeKind::Inside);
        let (inner, bw, cut) = (outer.shrink(px), 2.0 * px, self.rounding as f32);
        let lo = [
            Rect::from_min_max(egui::pos2(inner.left() + cut, inner.top()), egui::pos2(inner.right() - cut, inner.top() + bw)),
            Rect::from_min_max(egui::pos2(inner.left(), inner.top() + cut), egui::pos2(inner.left() + bw, inner.bottom() - cut)),
        ];
        let hi = [
            Rect::from_min_max(egui::pos2(inner.left() + cut, inner.bottom() - bw), egui::pos2(inner.right() - cut, inner.bottom())),
            Rect::from_min_max(egui::pos2(inner.right() - bw, inner.top() + cut), egui::pos2(inner.right(), inner.bottom() - cut)),
        ];
        for r in lo {
            painter.rect_filled(r, CornerRadius::ZERO, self.bevel_outer_lo);
        }
        for r in hi {
            painter.rect_filled(r, CornerRadius::ZERO, self.bevel_outer_hi);
        }
    }

    /// ウィンドウの地（指定の色 `fill`・角は `rounding`）。中身より先に塗る（縁は中身の後で `paint_window_edge`）。ウィンドウでないスキンは何もしない。
    pub fn paint_window_fill_with(&self, painter: &Painter, rect: Rect, fill: egui::Color32) {
        if self.windowed() {
            painter.rect_filled(snap_rect(rect, painter.ctx().pixels_per_point()), CornerRadius::same(self.rounding), fill);
        }
    }

    /// ウィンドウの地（レトロウィンドウは落ち着いた灰ベージュ `bg_panel`・角は `rounding`）。中身より先に塗る（縁は中身の後で `paint_window_edge`）。ウィンドウでないスキンは何もしない。
    pub fn paint_window_fill(&self, painter: &Painter, rect: Rect) {
        self.paint_window_fill_with(painter, rect, self.bg_panel);
    }

    /// ウィンドウの中身を置く場所（外形から縁の分だけ内）。
    pub fn window_inner(&self, rect: Rect) -> Rect {
        if self.windowed() { rect.shrink(WINDOW_EDGE) } else { rect }
    }

    /// ウィンドウ（タイトルバーの中身を差し替えられる版）: 残りの場所いっぱいに、箱の地 `bg_panel`・縁・タイトルバーを描き、その下に `add` の中身を置く。
    pub fn window_with_bar<R>(&self, ui: &mut egui::Ui, bar: impl FnOnce(&mut egui::Ui), add: impl FnOnce(&mut egui::Ui) -> R) -> R {
        if !self.windowed() {
            return add(ui);
        }
        let outer = ui.available_rect_before_wrap();
        self.paint_window_fill_with(ui.painter(), outer, self.bg_panel);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(self.window_inner(outer).shrink((self.pad_window - WINDOW_EDGE).max(0.0))).layout(egui::Layout::top_down(egui::Align::Min)));
        child.set_clip_rect(outer.intersect(ui.clip_rect()));
        self.title_strip(&mut child, bar);
        child.add_space(self.sp(6.0));
        let out = add(&mut child);
        self.paint_window_edge(ui.painter(), outer);
        ui.advance_cursor_after_rect(outer);
        out
    }

    /// ウィンドウ（タイトルバー付きの立体の箱・背景色を指定）: 残りの場所いっぱいに、箱の地 `fill`・縁・濃紺のタイトルバー（字は `title`）を描き、その下に `add` の中身を置く。
    /// ウィンドウでないスキンは、帯も箱もなく `add` をそのまま出す（今まで通り）。
    pub fn window_with_fill<R>(&self, ui: &mut egui::Ui, title: &str, fill: egui::Color32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
        if !self.windowed() {
            return add(ui);
        }
        let outer = ui.available_rect_before_wrap();
        self.paint_window_fill_with(ui.painter(), outer, fill);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(self.window_inner(outer).shrink((self.pad_window - WINDOW_EDGE).max(0.0))).layout(egui::Layout::top_down(egui::Align::Min)));
        child.set_clip_rect(outer.intersect(ui.clip_rect()));
        self.title_strip(&mut child, |ui| self.page_title(ui, title));
        child.add_space(self.sp(6.0));
        let out = add(&mut child);
        self.paint_window_edge(ui.painter(), outer);
        ui.advance_cursor_after_rect(outer);
        out
    }

    /// ウィンドウ（タイトルバー付きの立体の箱）: 残りの場所いっぱいに、落ち着いた灰ベージュの地（`bg_panel`）・縁・タイトルバー（字は `title`）を描き、その下に `add` の中身を置く。
    /// ウィンドウでないスキンは、帯も箱もなく `add` をそのまま出す（今まで通り）。
    pub fn window<R>(&self, ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
        self.window_with_fill(ui, title, self.bg_panel, add)
    }

    /// AI の種類ごとの識別色（左の一覧の色帯とバッジ用）。サーバーの表（`cli kinds`）の色が先・表が無い時は `legacy_color`（今までの直書き）。
    pub fn ai_color(&self, ai: &AiKind) -> Color32 {
        self.table_color(ai).unwrap_or_else(|| self.legacy_color(ai))
    }

    /// サーバーの表の色（`cli kinds`・地との差はサーバーの試験が見る）。
    /// 表の色で描くのは今まで直書きの無かった種類（`Other`）だけ。Claude・Codex・Antigravity は表の色が今の直書きと
    /// 違う（サーバーの表の色の値が今の直書きの色と別）ため、表があっても `legacy_color` のまま＝見た目を変えない。
    fn table_color(&self, ai: &AiKind) -> Option<Color32> {
        let AiKind::Other(_) = ai else { return None };
        let a = crate::model::ai_entry(ai)?;
        let [r, g, b] = if self.dark { a.dark } else { a.light };
        Some(Color32::from_rgb(r, g, b))
    }

    /// 表が無い時の AI の識別色（Claude・Codex・Antigravity・ローカルの今までの直書き・知らない AI は薄い字）。
    pub fn legacy_color(&self, ai: &AiKind) -> Color32 {
        match (ai, self.dark) {
            (AiKind::Claude, false) => Color32::from_rgb(0x8F, 0x32, 0x12),
            (AiKind::Claude, true) => Color32::from_rgb(0xF6, 0xA2, 0x84),
            (AiKind::Antigravity, false) => Color32::from_rgb(0x18, 0x49, 0xA0),
            (AiKind::Antigravity, true) => Color32::from_rgb(0x8E, 0xC0, 0xFF),
            (AiKind::Codex, false) => Color32::from_rgb(0x13, 0x5B, 0x35),
            (AiKind::Codex, true) => Color32::from_rgb(0x76, 0xDB, 0xA4),
            (AiKind::Local, false) => Color32::from_rgb(0x58, 0x3E, 0x7A),
            (AiKind::Local, true) => Color32::from_rgb(0xC8, 0xAF, 0xF0),
            (AiKind::Other(_), _) => self.text_muted,
        }
    }

    /// 会話枠のタイトルバー用のエージェント別グラデーション色（左端・右端、白文字 `title_fg` と WCAG 4.5:1 以上）。表の色が先・表が無い時は `legacy_title_colors`。
    pub fn ai_title_colors(&self, ai: &AiKind) -> (Color32, Color32) {
        self.table_title_colors(ai).unwrap_or_else(|| self.legacy_title_colors(ai))
    }

    /// サーバーの表の色のタイトルバー（明るい画面の色・白い字と 4.5:1 以上＝サーバーの試験が見る）。`table_color` と同じ訳で `Other` だけ。
    fn table_title_colors(&self, ai: &AiKind) -> Option<(Color32, Color32)> {
        let AiKind::Other(_) = ai else { return None };
        let [r, g, b] = crate::model::ai_entry(ai)?.light;
        Some((Color32::from_rgb(r, g, b), Color32::from_rgb(r, g, b)))
    }

    /// 表が無い時のタイトルバーの色（今までの直書き・知らない AI は今まで通りのタイトルバーの色）。
    pub fn legacy_title_colors(&self, ai: &AiKind) -> (Color32, Color32) {
        match (ai, self.dark) {
            (AiKind::Claude, false) => (Color32::from_rgb(0x7D, 0x2B, 0x14), Color32::from_rgb(0xAE, 0x47, 0x24)),
            (AiKind::Claude, true) => (Color32::from_rgb(0x69, 0x27, 0x15), Color32::from_rgb(0x96, 0x3B, 0x20)),
            (AiKind::Antigravity, false) => (Color32::from_rgb(0x0A, 0x24, 0x6A), Color32::from_rgb(0x3A, 0x6E, 0xA5)),
            (AiKind::Antigravity, true) => (Color32::from_rgb(0x16, 0x33, 0x60), Color32::from_rgb(0x2E, 0x5A, 0x94)),
            (AiKind::Codex, false) => (Color32::from_rgb(0x0F, 0x4A, 0x2C), Color32::from_rgb(0x1E, 0x6B, 0x47)),
            (AiKind::Codex, true) => (Color32::from_rgb(0x13, 0x42, 0x2B), Color32::from_rgb(0x1F, 0x5E, 0x3F)),
            (AiKind::Local, false) => (Color32::from_rgb(0x45, 0x2C, 0x66), Color32::from_rgb(0x6B, 0x4B, 0x94)),
            (AiKind::Local, true) => (Color32::from_rgb(0x3A, 0x26, 0x54), Color32::from_rgb(0x56, 0x3A, 0x7A)),
            (AiKind::Other(_), _) => (self.bg_title, self.bg_title_end),
        }
    }

    /// ロゴの画像を `rect` に貼る（`ui/logo.rs`）。`tint`＝単色の画像を塗る色（None＝画像の色のまま）。
    pub fn paint_logo_picture(&self, painter: &egui::Painter, tex: egui::TextureId, rect: Rect, tint: Option<Color32>) {
        let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        painter.image(tex, rect, uv, tint.unwrap_or(Color32::WHITE));
    }

    /// 状態の印の筆画像（白い型＋透明・`ui/mark.rs`）を `rect` に塗って貼る。`mono`＝色の付いた地の上で 1 色に塗る色（None＝和紙の色 `rgb`）。
    pub fn paint_mark_picture(&self, painter: &egui::Painter, tex: egui::TextureId, rect: Rect, rgb: [u8; 3], mono: Option<Color32>) {
        let tint = mono.unwrap_or_else(|| Color32::from_rgb(rgb[0], rgb[1], rgb[2]));
        let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        painter.image(tex, rect, uv, tint);
    }

    /// 状態の印の絵文字（和紙以外の見た目・`ui/mark.rs`）を `rect` の中央に描く。`mono`＝濃紺の選択行・タイトルバーの上などで、背後に薄い丸を敷いて見分けやすくする色。
    pub fn paint_mark_emoji(&self, painter: &egui::Painter, rect: Rect, emoji: &str, mono: Option<Color32>) {
        if let Some(fg) = mono {
            painter.circle_filled(rect.center(), rect.width() * 0.5, fg.gamma_multiply(0.22));
        }
        let size = (rect.width() * 0.82).clamp(12.0, 18.0);
        let color = mono.unwrap_or(self.text_main);
        painter.text(rect.center(), egui::Align2::CENTER_CENTER, emoji, egui::FontId::proportional(size), color);
    }

    /// 画像の無いロゴ: 会社ごとの色の丸に頭文字。`color` が None の会社（黒い会社）は本文の色の丸。`ring`＝色の付いた地の上で丸の境を出す細い輪の色。
    pub fn paint_logo_circle(&self, painter: &egui::Painter, rect: Rect, color: Option<[u8; 3]>, letters: &str, ring: Option<Color32>) {
        let fill = color.map_or(self.text_main, |[r, g, b]| Color32::from_rgb(r, g, b));
        let r = rect.width() / 2.0;
        painter.circle_filled(rect.center(), r, fill);
        if let Some(c) = ring {
            painter.circle_stroke(rect.center(), r - 0.5, Stroke::new(1.0, c));
        }
        let font = egui::FontId::proportional(rect.width() * if letters.chars().count() > 1 { 0.52 } else { 0.66 });
        painter.text(rect.center(), egui::Align2::CENTER_CENTER, letters, font, readable_on(fill));
    }

    /// `ai_badge` の幅（点）。描く前に幅を見積もる（`list::row`）。
    pub fn ai_badge_width(&self, ui: &egui::Ui, ai: &AiKind) -> f32 {
        let font = egui::TextStyle::Small.resolve(ui.style());
        let w = ui.painter().layout_no_wrap(ai.label().to_owned(), font, Color32::PLACEHOLDER).size().x;
        w + f32::from(AI_BADGE_PAD_X) * 2.0 + 2.0 // 細枠（左右 1 ずつ・ai_badge の Stroke 1.0）
    }

    /// 左の一覧の AI バッジ（薄い色地＋細枠＋太字小文字）。ロゴを持たない AI に使う。
    pub fn ai_badge(&self, ui: &mut egui::Ui, ai: &AiKind) {
        let fg = self.ai_color(ai);
        let base = if self.double_edge() { self.bg_input } else { self.bg_card };
        let fill = blend_color(base, fg, 0.12);
        Frame::new()
            .fill(fill)
            .stroke(Stroke::new(1.0, fg))
            .corner_radius(CornerRadius::same(self.rounding.min(3)))
            .inner_margin(Margin::symmetric(AI_BADGE_PAD_X, 0))
            .show(ui, |ui| {
                ui.add(egui::Label::new(RichText::new(ai.label()).small().strong().color(fg)).selectable(false).wrap_mode(egui::TextWrapMode::Extend));
            });
    }

    /// 会話一覧の行の背景（レトロウィンドウは立体のカード箱 `bg_card`＋左端 AI 色帯／選択時は青系 `accent_soft`＋凹み風）。98・それ以外は `row_bg_shapes`。
    pub fn list_row_bg_shapes(&self, rect: Rect, selected: bool, pressed: bool, hovered: bool, ai: Option<&AiKind>) -> Vec<Shape> {
        if !self.windowed() || self.double_edge() {
            return self.row_bg_shapes(rect, selected, pressed, hovered);
        }
        let r = CornerRadius::same(self.rounding);
        let fill = if selected || pressed {
            self.accent_soft
        } else if hovered {
            self.bg_elev
        } else {
            self.bg_card
        };
        let stroke = if selected {
            Stroke::new(1.5, self.accent)
        } else {
            Stroke::new(1.0, self.border_sub)
        };
        let (tl, br) = if selected || pressed {
            (self.bevel_outer_lo, self.bevel_outer_hi)
        } else {
            (self.bevel_outer_hi, self.bevel_outer_lo)
        };
        let mut out = vec![
            Shape::rect_filled(rect, r, fill),
            Shape::rect_stroke(rect, r, stroke, egui::StrokeKind::Inside),
        ];
        // 上・左のハイライト / 下・右の影（カードの内側 1px）
        let ins = rect.shrink(1.0);
        if ins.width() > 6.0 && ins.height() > 6.0 {
            out.push(Shape::line_segment([ins.left_top(), ins.right_top()], Stroke::new(1.0, tl)));
            out.push(Shape::line_segment([ins.left_top(), ins.left_bottom()], Stroke::new(1.0, tl)));
            out.push(Shape::line_segment([ins.left_bottom(), ins.right_bottom()], Stroke::new(1.0, br)));
            out.push(Shape::line_segment([ins.right_top(), ins.right_bottom()], Stroke::new(1.0, br)));
        }
        if let Some(ai) = ai {
            let stripe = Rect::from_min_max(
                egui::pos2(rect.left() + 2.0, rect.top() + 3.0),
                egui::pos2(rect.left() + 5.5, rect.bottom() - 3.0),
            );
            out.push(Shape::rect_filled(stripe, CornerRadius::same(1), self.ai_color(ai)));
        }
        out
    }

    /// レトロウィンドウ用: 会話の返事・塊を立体のカード箱（`bg_card`＋3D 縁）に入れて描く。98・それ以外は枠なしでそのまま出す。
    pub fn show_retro_card<R>(&self, ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
        if !self.windowed() || self.double_edge() {
            return add(ui);
        }
        let out = Frame::new()
            .fill(self.bg_card)
            .stroke(Stroke::new(1.0, self.border_sub))
            .corner_radius(CornerRadius::same(self.rounding))
            .inner_margin(Margin::symmetric(12, 9))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                add(ui)
            });
        self.paint_bevel(ui.painter(), out.response.rect, true);
        out.inner
    }

    /// レトロウィンドウ用: 道具の行・束・考え中・変更件数を立体の小箱（`bg_card`＋3D 縁）に入れて描く。98・それ以外は枠なしでそのまま出す。
    pub fn show_retro_tool_card<R>(&self, ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
        if !self.windowed() || self.double_edge() {
            return add(ui);
        }
        let out = Frame::new()
            .fill(self.bg_card)
            .stroke(Stroke::new(1.0, self.border_sub))
            .corner_radius(CornerRadius::same(self.rounding))
            .inner_margin(Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                add(ui)
            });
        self.paint_bevel(ui.painter(), out.response.rect, true);
        out.inner
    }

    /// レトロウィンドウ用: 自分の発言のふきだしに 3D ベベルを添える。
    pub fn paint_retro_bubble_edge(&self, painter: &Painter, rect: Rect) {
        if self.windowed() {
            self.paint_bevel(painter, rect, true);
        }
    }

    /// 中身の大きさに合わせたウィンドウ（設定・新しい会話の列）: 箱の地・縁・ウィンドウの中の余白（`pad_window`）。タイトルバーは呼び出し側が先頭で `title_strip` を呼ぶ。
    /// ウィンドウでないスキンは `add` をそのまま出す。幅は残りいっぱい。
    pub fn boxed<R>(&self, ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
        if !self.windowed() {
            return add(ui);
        }
        let out = Frame::new().fill(self.bg_panel).corner_radius(CornerRadius::same(self.rounding)).inner_margin(Margin::same((self.pad_window + 1.0) as i8)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        });
        self.paint_window_edge(ui.painter(), out.response.rect);
        out.inner
    }

    /// 四角い溝と立体のつまみのスクロールバーか（レトロウィンドウ・98）。ほかのスキンは egui の今のスクロールバーのまま。
    pub fn square_scroll(&self) -> bool {
        self.windowed() || self.double_edge()
    }

    /// スクロールバーの見た目（`apply_visuals` が `spacing.scroll` に入れる）。四角い溝のスキンは、溝を取る固い（floating でない）太めの棒・色は溝＝入力欄の色・つまみ＝ボタンの面。
    pub(super) fn scroll_style(&self) -> egui::style::ScrollStyle {
        if !self.square_scroll() {
            return egui::style::ScrollStyle::default();
        }
        egui::style::ScrollStyle {
            bar_width: BAR_W,
            handle_min_length: HANDLE_MIN,
            bar_inner_margin: 0.0,
            active_background_opacity: 1.0,
            interact_background_opacity: 1.0,
            active_handle_opacity: 1.0,
            interact_handle_opacity: 1.0,
            ..egui::style::ScrollStyle::solid()
        }
    }

    /// スクロール領域（`egui::ScrollArea`）を出す。画面（ui/*.rs）は `ScrollArea` を直に `.show` せず、これを通す。
    /// 四角い溝のスキンは、egui が描いた棒の上に、四角い溝（凹み）と立体のつまみ（浮き）を重ねて描く。ほかのスキンは egui のままで何も足さない。
    pub fn scroll<R>(&self, ui: &mut egui::Ui, area: egui::ScrollArea, add: impl FnOnce(&mut egui::Ui) -> R) -> egui::scroll_area::ScrollAreaOutput<R> {
        let out = self.touch_area(area).show(ui, |ui| {
            mark_scrolled(ui);
            add(ui)
        });
        self.paint_scroll_bar(ui, out.inner_rect, out.content_size, out.state.clamped_offset().y);
        out
    }

    /// 指で操作している間は、中身を引いてもスクロールする（マウスの間は、ホイールとスクロールバーだけ＝引くのは字の選び）。
    fn touch_area(&self, area: egui::ScrollArea) -> egui::ScrollArea {
        if self.touch_mode { area.scroll_source(egui::scroll_area::ScrollSource::ALL) } else { area }
    }

    /// 縦のスクロール領域の素（`skin.scroll_viewport` などに渡す）。画面は `egui::ScrollArea` を直に書かない。
    pub fn vscroll(&self) -> egui::ScrollArea {
        egui::ScrollArea::vertical()
    }

    /// 横のスクロール領域の素（`skin.scroll` に渡す）。
    pub fn hscroll(&self) -> egui::ScrollArea {
        egui::ScrollArea::horizontal()
    }

    /// `show_rows` 版（行の高さが決まった長い一覧）。
    pub fn scroll_rows<R>(&self, ui: &mut egui::Ui, area: egui::ScrollArea, row_height: f32, total_rows: usize, add: impl FnOnce(&mut egui::Ui, std::ops::Range<usize>) -> R) -> egui::scroll_area::ScrollAreaOutput<R> {
        let out = self.touch_area(area).show_rows(ui, row_height, total_rows, |ui, rows| {
            mark_scrolled(ui);
            add(ui, rows)
        });
        self.paint_scroll_bar(ui, out.inner_rect, out.content_size, out.state.clamped_offset().y);
        out
    }

    /// `show_viewport` 版（見えている範囲だけ描く長い流れ）。
    pub fn scroll_viewport<R>(&self, ui: &mut egui::Ui, area: egui::ScrollArea, add: impl FnOnce(&mut egui::Ui, Rect) -> R) -> egui::scroll_area::ScrollAreaOutput<R> {
        let out = self.touch_area(area).show_viewport(ui, |ui, view| {
            mark_scrolled(ui);
            add(ui, view)
        });
        self.paint_scroll_bar(ui, out.inner_rect, out.content_size, out.state.clamped_offset().y);
        out
    }

    /// スクロール領域の下に、まだ見えていない中身があるか（枠で切れているのに続きに気づけない事を防ぐ「▼ 続き」の印を出すかの判定）。
    /// 末尾までスクロールした・中身が収まっている時は false。引数は `scroll` の結果の `inner_rect`・`content_size`・`state.clamped_offset().y`。
    pub fn has_more_below(inner: Rect, content: Vec2, offset: f32) -> bool {
        content.y > inner.height() + 1.0 && offset + inner.height() < content.y - 1.0
    }

    fn paint_scroll_bar(&self, ui: &mut egui::Ui, inner: Rect, content: egui::Vec2, offset: f32) {
        if !self.square_scroll() || content.y <= inner.height() + 0.5 || inner.height() < 8.0 {
            return;
        }
        let ppp = ui.ctx().pixels_per_point();
        let track = snap_rect(Rect::from_min_max(egui::pos2(inner.right(), inner.top()), egui::pos2(inner.right() + BAR_W, inner.bottom())), ppp);
        let max_off = (content.y - inner.height()).max(1.0);
        let len = (inner.height() * inner.height() / content.y).max(HANDLE_MIN).min(inner.height());
        let top = inner.top() + (offset / max_off).clamp(0.0, 1.0) * (inner.height() - len);
        let handle = snap_rect(Rect::from_min_max(egui::pos2(track.left(), top), egui::pos2(track.right(), top + len)), ppp);
        let id = ui.scope_id().with(("square_scroll", inner.min.x as i32, inner.min.y as i32));
        let down = ui.interact(handle, id, Sense::hover()).hovered() && ui.input(|i| i.pointer.primary_down());
        let p = ui.painter();
        p.rect_filled(track, CornerRadius::ZERO, self.bg_input);
        self.paint_bevel(p, track, false);
        p.rect_filled(handle, CornerRadius::ZERO, self.bg_elev);
        self.paint_bevel(p, handle, !down);
    }
}

/// 色の地の上で読める方の字の色（白か黒）。
fn readable_on(fill: Color32) -> Color32 {
    let lin = |c: u8| {
        let c = f32::from(c) / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    let l = 0.2126 * lin(fill.r()) + 0.7152 * lin(fill.g()) + 0.0722 * lin(fill.b());
    // 白との比/(l+0.05) と 黒との比 (l+0.05)/0.05 の大きい方
    if 1.05 / (l + 0.05) >= (l + 0.05) / 0.05 { Color32::WHITE } else { Color32::BLACK }
}

fn blend_color(base: Color32, tint: Color32, amount: f32) -> Color32 {
    let t = amount.clamp(0.0, 1.0);
    let mix = |a: u8, b: u8| -> u8 { ((a as f32) * (1.0 - t) + (b as f32) * t).round().clamp(0.0, 255.0) as u8 };
    Color32::from_rgb(mix(base.r(), tint.r()), mix(base.g(), tint.g()), mix(base.b(), tint.b()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 和紙を敷いた時の図形（`bytes` を画像として読む）。
    fn shapes_of(bytes: &[u8], ground: Color32) -> Vec<Shape> {
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(egui::pos2(0.0, 0.0), Vec2::new(300.0, 200.0));
        let mut out = ctx.run_ui(Default::default(), |ui| paint_washi_from(ui, rect, ground, bytes));
        out.textures_delta.clear();
        out.shapes.drain(..).map(|s| s.shape).collect()
    }

    fn flat(shapes: &[Shape]) -> (Vec<Color32>, usize) {
        let mut fills = Vec::new();
        let mut meshes = 0;
        for s in shapes {
            match s {
                Shape::Rect(r) if r.fill != Color32::TRANSPARENT => fills.push(r.fill),
                Shape::Mesh(_) => meshes += 1,
                _ => {}
            }
        }
        (fills, meshes)
    }

    #[test]
    fn the_ground_color_is_painted_first_so_a_washi_picture_that_fails_to_load_leaves_the_ground() {
        let ground = Color32::from_rgb(0xF3, 0xEF, 0xE7);
        // 画像が読めない: 地の色の面だけ（画像のパネルは無い）
        let (fills, meshes) = flat(&shapes_of(b"not an image", ground));
        assert!(fills.contains(&ground), "{fills:?}");
        assert_eq!(meshes, 0);
        // 画像が読める: 地の色の面の上に画像のパネル
        let shapes = shapes_of(WASHI_BYTES, ground);
        let (fills, meshes) = flat(&shapes);
        assert!(fills.contains(&ground));
        assert_eq!(meshes, 1);
        let first_fill = shapes.iter().position(|s| matches!(s, Shape::Rect(r) if r.fill == ground)).unwrap();
        let mesh = shapes.iter().position(|s| matches!(s, Shape::Mesh(_))).unwrap();
        assert!(first_fill < mesh, "地の色が先・絵が後");
    }
}
