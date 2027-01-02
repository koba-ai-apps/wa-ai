//! 物の塊（AI が出した・貼られた画像や成果物＝サーバー）の描き方。
//!
//! - 会話の流れの中: **1 行の小さなカード**（種類の字か縮み画像・名前・大きさ・高さは道具の行と同じ）。大きな画像や箱では描かない。
//!   カードを押すと右のサイドバーを開いて「物」のカードに切り替え、その物を大きく出す（`UiState::open_object`）。右の「物」のカードの一覧からも同じく選べる。
//!   （Orca の native-chat-tool-viewed-images）: **画像だけはカードの下に画像をそのまま出す**（高さ `FLOW_IMG_H` まで・
//!   道具が読んだ画像・貼った画像・AI が書いた画像）。画像を押すと画面いっぱいに拡大（`zoom_overlay`）。Markdown・HTML・PDF は 1 行のカードのまま。
//! - 右の「物」のカードの中身（`detail_body`）:
//!   - 画像: 幅いっぱい（押すと画面いっぱいに拡大・`zoom_overlay`）と「保存」。見える所に来たら中身を頼む（`Action::ObjFetch`）。壊れた画像・読めない画像では落ちず、短い訳を出す。
//!   - Markdown: 今の Markdown の描き方で中を出す（長ければ畳む）と「保存」。見える所に来たら中身を頼む。
//!   - HTML・PDF: 「保存して開く」だけ（押した時だけ取り、保存して OS の既定のアプリで開く）。**HTML の中身を Wa-Ai の中では動かさない**。
//!   - プレビュー（caps `preview` のサーバーの HTML・アーティファクト）: 流れのカードに「プレビュー」のボタン。押した時だけ束を取り、保存せずに
//!     ブラウザの切り離した表示で開く（`crate::preview`・頼みは `ObjOpen` のまま）。
//! - 取れなかった時は短い訳と「もう一度」。

use super::conversation;
use super::skin::{BtnRole, Icon, Skin};
use super::{UiState, attach};
use crate::model::*;
use pc_core::i18n::{t as tr, tf};
use eframe::egui::{self, ColorImage, RichText, TextureHandle};

/// 右のパネルの画像の高さの上限（点・幅いっぱいにして、これを越える縦長の画像は高さで止める）。
const BIG_H: f32 = 900.0;
/// 流れの中のカードの下に出す画像の高さの上限（点・幅は字の列まで・小さな画像は大きくしない）。
const FLOW_IMG_H: f32 = 240.0;
/// 流れの中のカードの左の縮み画像（点・高さは道具の行から少し引く）と、画像でない物の種類の字の枠の幅。
const CHIP_PAD: f32 = 2.0;
const CHIP_TAG_W: f32 = 48.0;
/// 画像の読み込みの上限（幅・高さ・メモリ）。サーバーは 1600 までに縮めるが、縮めない小さな画像は頭の形だけ確かめて渡す＝ここでも守る。
const DECODE_EDGE: u32 = 8192;
const DECODE_ALLOC: u64 = 256 * 1024 * 1024;
/// 画面に載せる画像の長辺の上限（これより大きければ縮めて載せる）。
const TEX_EDGE: u32 = 2048;
/// 控える画像の大きさの合計の上限（バイト・画面に載せた画像＝縦×横×4）と、控えの数の上限（壊れた画像も数える）。古い物から捨てる。
const TEX_BYTES_MAX: usize = 96 * 1024 * 1024;
const TEX_COUNT_MAX: usize = 256;

/// 画像を開いた結果の控え（鍵は 会話・oid・中身の同じさ）。`None`＝開けなかった（壊れた画像）。
pub(crate) struct TexCache {
    entries: Vec<((String, String, usize), Option<TextureHandle>)>,
    max_bytes: usize,
}

impl Default for TexCache {
    fn default() -> Self {
        TexCache { entries: Vec::new(), max_bytes: TEX_BYTES_MAX }
    }
}

fn tex_bytes(t: &Option<TextureHandle>) -> usize {
    t.as_ref().map_or(0, |t| {
        let r = t.resolution();
        r[0] * r[1] * 4
    })
}

impl TexCache {
    /// 控えている画像の大きさの合計（バイト）。
    fn bytes(&self) -> usize {
        self.entries.iter().map(|(_, t)| tex_bytes(t)).sum()
    }

    pub(super) fn get(&mut self, ctx: &egui::Context, sid: &str, oid: &str, bytes: &ObjBytes) -> Option<TextureHandle> {
        let key = (sid.to_owned(), oid.to_owned(), std::sync::Arc::as_ptr(&bytes.0) as usize);
        if let Some((_, t)) = self.entries.iter().find(|(k, _)| *k == key) {
            return t.clone();
        }
        let tex = decode(&bytes.0).map(|img| ctx.load_texture(format!("obj-{oid}"), img, egui::TextureOptions::LINEAR));
        self.entries.push((key, tex.clone()));
        // 枚数でなくバイト数で数える（最新の 1 枚は上限を越えても残す）
        while self.entries.len() > 1 && (self.entries.len() > TEX_COUNT_MAX || self.bytes() > self.max_bytes) {
            self.entries.remove(0);
        }
        tex
    }
}

/// 画像の中身 → 画面の画像（読めなければ None・大きすぎる・壊れた画像も None）。
pub(crate) fn decode(bytes: &[u8]) -> Option<ColorImage> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(DECODE_EDGE);
    limits.max_image_height = Some(DECODE_EDGE);
    limits.max_alloc = Some(DECODE_ALLOC);
    reader.limits(limits);
    let img = reader.decode().ok()?;
    let img = if img.width().max(img.height()) > TEX_EDGE { img.thumbnail(TEX_EDGE, TEX_EDGE) } else { img };
    Some(attach::color_image_of(&img))
}

/// 種類の短い字（縮み画像が無い時のカードの左の枠・右の一覧の画像の枠に出す）。
pub(super) fn short_label(kind: &ObjKind) -> &'static str {
    match kind {
        ObjKind::Image => tr("obj.image"),
        ObjKind::Markdown => "MD",
        ObjKind::Html => "HTML",
        ObjKind::Pdf => "PDF",
        ObjKind::File => "FILE",
        ObjKind::Preview => "HTML",
    }
}

/// 物の塊 1 つを、字の列の中に **1 行のカード**で描く（縮み画像か種類の字＋名前＋大きさ）。押すと右のパネルの「物」で大きく出す。
/// 汎用ファイル（`ObjKind::File`）は押すとダウンロードフォルダへ保存し、保存後に「フォルダを開く」を出す。
/// 右のパネルが出せない幅では、HTML・PDF だけは押すと「保存して開く」（画像・Markdown は押せない＝広げると見られる）。
pub(super) fn show(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, sid: &str, _b: &Block, c: &ObjCard) {
    if c.kind == ObjKind::Preview {
        return preview_chip(ui, skin, st, sid, c);
    }
    // 縮み画像のために、画像だけは見える所に来たら中身を頼む（Markdown・HTML・PDF・汎用ファイルは押した時に頼む）
    if c.kind == ObjKind::Image {
        ask_when_idle(st, sid, c);
    }
    let fits = st.side_fits;
    let direct_open = !fits && matches!(c.kind, ObjKind::Html | ObjKind::Pdf);
    let direct_save = c.kind == ObjKind::File;
    let clickable = fits || direct_open || direct_save;
    let label = tf("face.file_named", &[("name", &c.name)]);
    skin.show_retro_tool_card(ui, |ui| {
        let h = skin.tool_row_h();
        let (rect, resp) = skin.line_row(ui, h, clickable, &label);
        if !clickable {
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, false, &label));
        }
        let resp = if direct_save {
            resp.on_hover_text(tr("objv.hover_download"))
        } else {
            match (fits, direct_open) {
                (true, _) => resp.on_hover_text(tr("objv.hover_side")),
                (false, true) => resp.on_hover_text(tr("objv.hover_open")),
                _ => resp.on_hover_text(tr("objv.hover_narrow")),
            }
        };
        if ui.is_rect_visible(rect) {
            let side = h - 6.0;
            let tex = match (&c.kind, &c.state) {
                (ObjKind::Image, ObjState::Ready(bytes)) => st.obj_tex.get(ui.ctx(), sid, &c.oid, bytes),
                _ => None,
            };
            let slot = egui::Rect::from_min_size(egui::pos2(rect.left() + CHIP_PAD, rect.center().y - side / 2.0), egui::vec2(if tex.is_some() { side } else { CHIP_TAG_W }, side));
            let cr = egui::CornerRadius::same(skin.rounding);
            ui.painter().rect_filled(slot, cr, skin.bg_elev);
            match &tex {
                Some(t) => {
                    let res = t.resolution();
                    let scale = (side / res[0] as f32).min(side / res[1] as f32);
                    let at = egui::Rect::from_center_size(slot.center(), egui::vec2(res[0] as f32 * scale, res[1] as f32 * scale));
                    egui::Image::from_texture(t).paint_at(ui, at);
                }
                None => {
                    let g = ui.painter().layout_no_wrap(short_label(&c.kind).to_owned(), egui::TextStyle::Small.resolve(ui.style()), skin.text_muted);
                    let pos = egui::Align2::CENTER_CENTER.align_size_within_rect(g.size(), slot).min;
                    ui.painter().galley(pos, g, skin.text_muted);
                }
            }
            ui.painter().rect_stroke(slot, cr, egui::Stroke::new(1.0, skin.border_sub), egui::StrokeKind::Inside);
            // 名前・大きさ（取れなかった物は短い訳）・右の山
            let chevron = if clickable { 16.0 } else { 0.0 };
            let x = slot.right() + 8.0;
            let size_note = match &c.state {
                ObjState::Failed(_) => tf("objv.size_failed", &[("size", &size_label(c.size))]),
                _ => size_label(c.size),
            };
            let small = egui::TextStyle::Small.resolve(ui.style());
            let note = ui.painter().layout_no_wrap(size_note, small.clone(), if matches!(c.state, ObjState::Failed(_)) { skin.danger } else { skin.text_faint });
            let note_w = note.size().x;
            let max_w = (rect.right() - chevron - note_w - 8.0 - x).max(40.0);
            let mut job = egui::text::LayoutJob::simple_singleline(c.name.clone(), small, skin.text_main);
            job.wrap = egui::text::TextWrapping::truncate_at_width(max_w);
            let name = ui.painter().layout_job(job);
            let nx = x + name.size().x + 8.0;
            ui.painter().galley(egui::pos2(x, rect.center().y - name.size().y / 2.0), name, skin.text_main);
            ui.painter().galley(egui::pos2(nx, rect.center().y - note.size().y / 2.0), note, skin.text_faint);
            if clickable {
                skin.paint_icon(ui.painter(), Icon::ChevronRight, egui::pos2(rect.right() - 8.0, rect.center().y), 12.0, skin.text_faint);
            }
        }
        if resp.clicked() {
            if direct_save {
                if fits {
                    st.open_object(sid, &c.oid);
                }
                if c.state != ObjState::Loading {
                    st.push(Action::ObjSave { session: sid.to_owned(), oid: c.oid.clone() });
                }
            } else if fits {
                st.open_object(sid, &c.oid);
            } else if direct_open {
                st.push(Action::ObjOpen { session: sid.to_owned(), oid: c.oid.clone() });
            }
        }
        if direct_save {
            if let Some(saved) = st.obj_saved.get(&(sid.to_owned(), c.oid.clone())).cloned() {
                ui.add_space(skin.sp(4.0));
                ui.horizontal_wrapped(|ui| {
                    if skin.btn(ui, true, tr("objv.open_folder"), BtnRole::Normal).on_hover_text(tr("objv.open_folder_hover")).clicked() {
                        st.push(Action::ObjReveal { path: saved });
                    }
                });
            }
        }
        // 画像はカードの下に画像をそのまま（束を開かなくても見える）。押すと画面いっぱいに拡大
        if let (ObjKind::Image, ObjState::Ready(bytes)) = (&c.kind, &c.state)
            && let Some(tex) = st.obj_tex.get(ui.ctx(), sid, &c.oid, bytes)
        {
            let size = flow_image_size(tex.resolution(), ui.available_width());
            ui.add_space(skin.sp(4.0));
            let img = egui::Image::from_texture(&tex).fit_to_exact_size(size).sense(egui::Sense::click()).alt_text(tf("objv.alt_chat_image", &[("name", &c.name)]));
            if ui.add(img).on_hover_text(tr("objv.hover_zoom")).clicked() {
                st.obj_zoom = Some((sid.to_owned(), c.oid.clone()));
            }
        }
    });
}

/// プレビューのカード: アイコン＋題（長ければ詰める）＋小さな字（アーティファクト・取れなかった）＋右に「プレビュー」のボタン。
/// 行を押すと右のパネルで出す（出せない幅では、そのまま開く）。
fn preview_chip(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, sid: &str, c: &ObjCard) {
    let fits = st.side_fits;
    let label = tf("face.file_named", &[("name", &c.name)]);
    let loading = c.state == ObjState::Loading;
    skin.show_retro_tool_card(ui, |ui| {
        let h = skin.tool_row_h().max(skin.hit());
        let (rect, resp) = skin.line_row(ui, h, true, &label);
        let resp = resp.on_hover_text(tr(if fits { "objv.hover_side" } else { "preview.hover" }));
        // ボタンは行の後に置く＝重なる所はボタンが受ける
        let mut right = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::right_to_left(egui::Align::Center)));
        let button = skin.btn(&mut right, !loading, tr("preview.button"), BtnRole::Normal).on_hover_text(tr("preview.hover"));
        if ui.is_rect_visible(rect) {
            let icon = egui::pos2(rect.left() + 10.0, rect.center().y);
            skin.paint_icon(ui.painter(), Icon::Monitor, icon, 14.0, skin.text_muted);
            let x = rect.left() + 24.0;
            let end = button.rect.left() - 8.0;
            let small = egui::TextStyle::Small.resolve(ui.style());
            let failed = matches!(c.state, ObjState::Failed(_));
            let mut notes = Vec::new();
            if c.artifact {
                notes.push(tr("preview.artifact"));
            }
            if failed {
                notes.push(tr("preview.failed"));
            }
            let note = (!notes.is_empty()).then(|| ui.painter().layout_no_wrap(notes.join(" · "), small.clone(), if failed { skin.danger } else { skin.text_faint }));
            // 題が読めないほど狭ければ、小さな字のほうを出さない
            let note = note.filter(|n| end - x - n.size().x - 8.0 >= 60.0);
            let note_w = note.as_ref().map_or(0.0, |n| n.size().x + 8.0);
            let mut job = egui::text::LayoutJob::simple_singleline(c.name.clone(), small, skin.text_main);
            job.wrap = egui::text::TextWrapping::truncate_at_width((end - x - note_w).max(0.0));
            let name = ui.painter().layout_job(job);
            let nx = x + name.size().x + 8.0;
            ui.painter().galley(egui::pos2(x, rect.center().y - name.size().y / 2.0), name, skin.text_main);
            if let Some(n) = note {
                ui.painter().galley(egui::pos2(nx, rect.center().y - n.size().y / 2.0), n, skin.text_faint);
            }
        }
        if button.clicked() || (resp.clicked() && !fits && !loading) {
            st.push(Action::ObjOpen { session: sid.to_owned(), oid: c.oid.clone() });
        } else if resp.clicked() && fits {
            st.open_object(sid, &c.oid);
        }
    });
}

/// 流れの中の画像の大きさ（点）。高さ `FLOW_IMG_H`・幅 `avail` に収め、小さな画像は大きくしない。
fn flow_image_size(res: [usize; 2], avail: f32) -> egui::Vec2 {
    let (w, h) = (res[0].max(1) as f32, res[1].max(1) as f32);
    let scale = (avail.max(1.0) / w).min(FLOW_IMG_H / h).min(1.0);
    egui::vec2(w * scale, h * scale)
}

/// 右のパネルの「物」で選んだ物 1 つの中身（種類で違う）。見える所に来た画像・Markdown は中身を頼む。
pub(super) fn detail_body(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, sid: &str, seq: u64, c: &ObjCard) {
    ask_when_idle(st, sid, c);
    match c.kind {
        ObjKind::Image => image_body(ui, skin, st, sid, c),
        ObjKind::Markdown => markdown_body(ui, skin, st, sid, seq, c),
        ObjKind::Html | ObjKind::Pdf => open_body(ui, skin, st, sid, c),
        ObjKind::File => file_body(ui, skin, st, sid, c),
        ObjKind::Preview => preview_body(ui, skin, st, sid, c),
    }
}

/// 拡大した画像（画面いっぱいに重ねる・押すか Esc で閉じる）。毎フレーム呼ぶ（開いていなければ何もしない）。物が無くなった・画像が開けない時は閉じる。
pub(super) fn zoom_overlay(ctx: &egui::Context, skin: &Skin, model: &Model, st: &mut UiState) {
    let Some((sid, oid)) = st.obj_zoom.clone() else { return };
    let card = model.detail(&sid).and_then(|d| d.blocks.iter().find_map(|b| if let BlockKind::Object(c) = &b.kind { (c.oid == oid).then_some(c) } else { None }));
    let tex = match card.map(|c| &c.state) {
        Some(ObjState::Ready(bytes)) => st.obj_tex.get(ctx, &sid, &oid, bytes),
        _ => None,
    };
    let Some(tex) = tex else {
        st.obj_zoom = None;
        return;
    };
    let screen = ctx.content_rect();
    let mut close = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    egui::Area::new(egui::Id::NULL.with("obj_zoom")).order(egui::Order::Foreground).fixed_pos(screen.min).show(ctx, |ui| {
        let (rect, resp) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tr("objv.close_zoom")));
        ui.painter().rect_filled(rect, 0.0, skin.scrim());
        let res = tex.resolution();
        let (w, h) = (res[0] as f32, res[1] as f32);
        let scale = ((rect.width() * 0.94) / w).min((rect.height() * 0.9) / h).min(4.0);
        let at = egui::Rect::from_center_size(rect.center(), egui::vec2(w * scale, h * scale));
        egui::Image::from_texture(&tex).paint_at(ui, at);
        let g = ui.painter().layout_no_wrap(tr("objv.close_hint").to_owned(), egui::TextStyle::Small.resolve(ui.style()), skin.text_faint);
        let pos = egui::pos2(rect.center().x - g.size().x / 2.0, rect.bottom() - g.size().y - 8.0);
        ui.painter().galley(pos, g, skin.text_faint);
        if resp.clicked() {
            close = true;
        }
    });
    if close {
        st.obj_zoom = None;
    }
}

/// 見える所に来た（描かれた）画像・Markdown は中身を頼む。頼み済みの間は頼み直さない（様子が変われば外す＝後で取り直せる）。
/// 会話の流れの中のカードと、右のパネルの「物」の画像の行が使う（同じ物を両方が見ても頼みは 1 回）。
pub(super) fn ask_when_idle(st: &mut UiState, sid: &str, c: &ObjCard) {
    let key = (sid.to_owned(), c.oid.clone());
    if c.state == ObjState::Idle && c.kind.auto_fetch() {
        if st.obj_asked.insert(key) {
            st.push(Action::ObjFetch { session: sid.to_owned(), oid: c.oid.clone() });
        }
    } else {
        st.obj_asked.remove(&key);
    }
}

/// 取れていない間の字（頼んでいない・運んでいる・取れなかった）。取れた時は false。取れなかった時は「もう一度」も出す。
fn waiting(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, sid: &str, c: &ObjCard) -> bool {
    match &c.state {
        ObjState::Ready(_) => return false,
        ObjState::Idle => {
            ui.label(RichText::new(tr("objv.requesting")).small().color(skin.text_faint));
        }
        ObjState::Loading => {
            ui.label(RichText::new(tr("objv.loading")).small().color(skin.text_faint));
        }
        ObjState::Failed(why) => {
            ui.add(egui::Label::new(RichText::new(tf("objv.fetch_fail", &[("why", &why.to_string())])).small().color(skin.danger)).wrap());
            if skin.btn(ui, true, tr("objv.retry"), BtnRole::Normal).clicked() {
                st.push(Action::ObjFetch { session: sid.to_owned(), oid: c.oid.clone() });
            }
        }
    }
    true
}

fn image_body(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, sid: &str, c: &ObjCard) {
    if waiting(ui, skin, st, sid, c) {
        return;
    }
    let ObjState::Ready(bytes) = &c.state else { return };
    match st.obj_tex.get(ui.ctx(), sid, &c.oid, bytes) {
        Some(tex) => {
            // 幅いっぱい（小さな画像は 2 倍まで・縦長は高さで止める）。押すと画面いっぱいに拡大
            let res = tex.resolution();
            let (w, h) = (res[0] as f32, res[1] as f32);
            let scale = (ui.available_width() / w).min(BIG_H / h).min(2.0);
            let img = egui::Image::from_texture(&tex).fit_to_exact_size(egui::vec2(w * scale, h * scale)).sense(egui::Sense::click()).alt_text(tf("objv.alt_image", &[("name", &c.name)]));
            if ui.add(img).on_hover_text(tr("objv.hover_zoom")).clicked() {
                st.obj_zoom = Some((sid.to_owned(), c.oid.clone()));
            }
        }
        None => {
            ui.add(egui::Label::new(RichText::new(tr("objv.broken_image")).small().color(skin.danger)).wrap());
        }
    }
    ui.add_space(skin.sp(4.0));
    ui.horizontal_wrapped(|ui| {
        if skin.btn(ui, true, tr("objv.save"), BtnRole::Normal).on_hover_text(tr("objv.save_hover")).clicked() {
            st.push(Action::ObjSave { session: sid.to_owned(), oid: c.oid.clone() });
        }
    });
}

fn markdown_body(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, sid: &str, seq: u64, c: &ObjCard) {
    if waiting(ui, skin, st, sid, c) {
        return;
    }
    let ObjState::Ready(bytes) = &c.state else { return };
    let text = String::from_utf8_lossy(&bytes.0).into_owned();
    conversation::show_collapsible_text(ui, skin, st, sid, seq, &text, true);
    ui.add_space(skin.sp(4.0));
    ui.horizontal_wrapped(|ui| {
        if skin.btn(ui, true, tr("objv.save"), BtnRole::Normal).on_hover_text(tr("objv.save_hover")).clicked() {
            st.push(Action::ObjSave { session: sid.to_owned(), oid: c.oid.clone() });
        }
    });
}

/// HTML・PDF: カードと「保存して開く」だけ。押した時だけ取って、一時の置き場へ保存し、OS の既定のアプリで開く。
fn open_body(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, sid: &str, c: &ObjCard) {
    let loading = c.state == ObjState::Loading;
    ui.horizontal_wrapped(|ui| {
        if skin.btn(ui, !loading, tr("objv.save_open"), BtnRole::Normal).on_hover_text(tr("objv.save_open_hover")).clicked() {
            st.push(Action::ObjOpen { session: sid.to_owned(), oid: c.oid.clone() });
        }
        match &c.state {
            ObjState::Loading => {
                ui.label(RichText::new(tr("objv.loading")).small().color(skin.text_faint));
            }
            ObjState::Failed(why) => {
                ui.add(egui::Label::new(RichText::new(tf("objv.fetch_fail", &[("why", &why.to_string())])).small().color(skin.danger)).wrap());
            }
            _ => {}
        }
    });
}

/// プレビュー: 「プレビュー」だけ（押した時だけ束を取り、ブラウザで開く・保存しない）。
fn preview_body(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, sid: &str, c: &ObjCard) {
    let loading = c.state == ObjState::Loading;
    ui.horizontal_wrapped(|ui| {
        if skin.btn(ui, !loading, tr("preview.button"), BtnRole::Normal).on_hover_text(tr("preview.hover")).clicked() {
            st.push(Action::ObjOpen { session: sid.to_owned(), oid: c.oid.clone() });
        }
        match &c.state {
            ObjState::Loading => {
                ui.label(RichText::new(tr("objv.loading")).small().color(skin.text_faint));
            }
            ObjState::Failed(why) => {
                ui.add(egui::Label::new(RichText::new(tf("objv.fetch_fail", &[("why", &why.to_string())])).small().color(skin.danger)).wrap());
            }
            _ => {}
        }
    });
}

/// 汎用ファイル（SendUserFile）: ダウンロードフォルダへ保存し、保存後に「フォルダを開く」を出す。
fn file_body(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, sid: &str, c: &ObjCard) {
    let loading = c.state == ObjState::Loading;
    let saved = st.obj_saved.get(&(sid.to_owned(), c.oid.clone())).cloned();
    ui.horizontal_wrapped(|ui| {
        if skin.btn(ui, !loading, tr("objv.download"), BtnRole::Normal).on_hover_text(tr("objv.download_hover")).clicked() {
            st.push(Action::ObjSave { session: sid.to_owned(), oid: c.oid.clone() });
        }
        if let Some(path) = saved {
            if skin.btn(ui, true, tr("objv.open_folder"), BtnRole::Normal).on_hover_text(tr("objv.open_folder_hover")).clicked() {
                st.push(Action::ObjReveal { path });
            }
        }
        match &c.state {
            ObjState::Loading => {
                ui.label(RichText::new(tr("objv.loading")).small().color(skin.text_faint));
            }
            ObjState::Failed(why) => {
                ui.add(egui::Label::new(RichText::new(tf("objv.fetch_fail", &[("why", &why.to_string())])).small().color(skin.danger)).wrap());
            }
            _ => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut out = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(w, h, image::Rgba([200, 60, 60, 255]))).write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn a_good_picture_is_decoded_and_a_huge_one_is_shrunk_to_the_texture_edge() {
        let img = decode(&png(80, 40)).expect("読める絵");
        assert_eq!(img.resolution(), [80, 40]);
        let big = decode(&png(3000, 100)).expect("大きい絵");
        assert_eq!(big.resolution()[0], TEX_EDGE as usize);
    }

    #[test]
    fn a_picture_in_the_flow_fits_the_height_and_the_column_and_is_never_enlarged() {
        assert_eq!(flow_image_size([800, 1200], 600.0), egui::vec2(160.0, FLOW_IMG_H), "縦長は高さで止める");
        assert_eq!(flow_image_size([2000, 400], 500.0), egui::vec2(500.0, 100.0), "横長は字の列の幅で止める");
        assert_eq!(flow_image_size([40, 30], 500.0), egui::vec2(40.0, 30.0), "小さな絵は大きくしない");
        assert!(flow_image_size([0, 0], 0.0).x.is_finite(), "大きさ 0 でも落ちない");
    }

    #[test]
    fn a_broken_picture_is_none_not_a_panic() {
        let good = png(64, 64);
        for (what, bytes) in [
            ("途中で切れた PNG", good[..good.len() / 2].to_vec()),
            ("頭だけ PNG の形", good[..12].to_vec()),
            ("でたらめ", (0..500u32).map(|i| (i * 31 % 251) as u8).collect()),
            ("空", vec![]),
            ("PNG の頭＋でたらめ", [&good[..8], &[0xFFu8; 64][..]].concat()),
            ("JPEG の頭だけ", vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 16]),
        ] {
            assert!(decode(&bytes).is_none(), "{what}");
        }
    }

    #[test]
    fn the_texture_cache_remembers_a_broken_picture_and_counts_bytes_not_pictures() {
        let ctx = egui::Context::default();
        let mut cache = TexCache::default();
        let bad = ObjBytes(std::sync::Arc::new(vec![1, 2, 3]));
        assert!(cache.get(&ctx, "s", "o", &bad).is_none());
        assert_eq!(cache.entries.len(), 1, "壊れた絵も控える＝毎フレーム開き直さない");
        // 4×4 の画像は 64 バイト。上限を 5 枚分にすると、古い方から捨てて 5 枚まで
        cache.max_bytes = 64 * 5;
        for i in 0..8 {
            let b = ObjBytes(std::sync::Arc::new(png(4, 4)));
            assert!(cache.get(&ctx, "s", &format!("n{i}"), &b).is_some());
        }
        assert!(cache.bytes() <= 64 * 5, "{}", cache.bytes());
        assert_eq!(cache.entries.iter().filter(|(_, t)| t.is_some()).count(), 5);
        // 大きな画像 1 枚で小さな画像が何枚も出ていく（枚数でなくバイト数）・最新の 1 枚は上限を越えても残す
        let big = ObjBytes(std::sync::Arc::new(png(20, 20)));
        assert!(cache.get(&ctx, "s", "big", &big).is_some());
        assert!(cache.entries.last().is_some_and(|(k, _)| k.1 == "big") && cache.entries.iter().filter(|(_, t)| t.is_some()).count() < 5);
    }

    #[test]
    fn file_card_labels_work_in_ja_and_en() {
        assert_eq!(short_label(&ObjKind::File), "FILE");
        assert_eq!(ObjKind::File.label(), "ファイル");
        assert_eq!(tr("objv.download"), "ダウンロード");
        assert_eq!(tr("objv.open_folder"), "フォルダを開く");
        pc_core::i18n::with_lang(pc_core::i18n::Lang::En, || {
            assert_eq!(short_label(&ObjKind::File), "FILE");
            assert_eq!(ObjKind::File.label(), "File");
            assert_eq!(tr("objv.download"), "Download");
            assert_eq!(tr("objv.open_folder"), "Open folder");
        });
    }
}
