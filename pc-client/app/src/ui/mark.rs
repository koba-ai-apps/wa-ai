//! 会話の状態の印（5 つ・全部の種類の AI の会話で同じ）: 一覧の行・会話の頭・プロジェクトのタブで同じ部品を使う。
//!
//! - 和紙（明るい和紙も暗い和紙も）: 筆で描いた専用の画像（`tact-icon/marks/*.png`・128px・白い型＋透明）を実ピクセルへ縮め、状態の色で塗って貼る。
//! - 和紙以外の見た目: 色付きの絵文字（✋⚠️⏳💤🟢）。
//! - 大きさは字の行に合わせる（18〜20 点）。全行で同じ幅の正方形を取り、後ろのロゴ・名前の左端が縦にそろう。

use super::skin::Skin;
use crate::model::{Model, PcLink, Presence, Revive, Session, SessionState};
use eframe::egui::{self, Color32, Rect, Sense, TextureHandle, TextureOptions, pos2, vec2};
use pc_core::i18n::t;

/// 印の大きさの下限と上限（点）。字の行の高さに合わせる。
const MIN: f32 = 18.0;
const MAX: f32 = 20.0;
/// 和紙の `ready`（若葉）は画像の余白が大きいので、中心から拡大してほかの印と釣り合わせる。
const READY_ZOOM: f32 = 1.35;

const ART_WAITING: &[u8] = include_bytes!("../../../../tact-icon/marks/waiting.png");
const ART_FAILED: &[u8] = include_bytes!("../../../../tact-icon/marks/failed.png");
const ART_WORKING: &[u8] = include_bytes!("../../../../tact-icon/marks/working.png");
const ART_ASLEEP: &[u8] = include_bytes!("../../../../tact-icon/marks/asleep.png");
const ART_READY: &[u8] = include_bytes!("../../../../tact-icon/marks/ready.png");

/// 字の行の高さ `line_h` に合わせた印の大きさ（点・18〜20）。
pub fn size_for(line_h: f32) -> f32 {
    line_h.clamp(MIN, MAX)
}

/// 会話の状態の 5 つの印。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StatusMark {
    /// あなたの返事待ち（入力待ち・見てほしい）。
    Waiting,
    /// 失敗。
    Failed,
    /// 作業中。
    Working,
    /// 止まっている（止めた・またはオフライン）。
    Asleep,
    /// 待機中（オンライン）。
    Ready,
}

impl StatusMark {
    /// 状態とオンラインの有無から 5 つの印のどれかを決める（描画と分けた純粋な関数）。
    /// 先に当たる順: 返事待ち → 失敗 → 作業中 → 止まっている（`Stopped` またはオフライン）→ 待機中（オンライン）。
    pub fn of(state: SessionState, online: bool) -> Self {
        match state {
            SessionState::Waiting | SessionState::Attention => StatusMark::Waiting,
            SessionState::Failed => StatusMark::Failed,
            SessionState::Working => StatusMark::Working,
            SessionState::Stopped => StatusMark::Asleep,
            SessionState::Done => {
                if online {
                    StatusMark::Ready
                } else {
                    StatusMark::Asleep
                }
            }
        }
    }

    /// 画像のファイル名・キャッシュの鍵。
    pub fn key(self) -> &'static str {
        match self {
            StatusMark::Waiting => "waiting",
            StatusMark::Failed => "failed",
            StatusMark::Working => "working",
            StatusMark::Asleep => "asleep",
            StatusMark::Ready => "ready",
        }
    }

    /// 和紙以外の見た目で出す絵文字。
    pub fn emoji(self) -> &'static str {
        match self {
            StatusMark::Waiting => "✋",
            StatusMark::Failed => "⚠️",
            StatusMark::Working => "⏳",
            StatusMark::Asleep => "💤",
            StatusMark::Ready => "🟢",
        }
    }

    /// 和紙スキンで筆画像を塗る RGB の色。
    pub fn washi_rgb(self) -> [u8; 3] {
        match self {
            StatusMark::Waiting => [0xDB, 0x49, 0x32],
            StatusMark::Failed => [0xC4, 0x7C, 0x18],
            StatusMark::Working => [0x33, 0x79, 0xAB],
            StatusMark::Asleep => [0x85, 0x7E, 0x74],
            StatusMark::Ready => [0x5D, 0x8B, 0x65],
        }
    }

    fn bytes(self) -> &'static [u8] {
        match self {
            StatusMark::Waiting => ART_WAITING,
            StatusMark::Failed => ART_FAILED,
            StatusMark::Working => ART_WORKING,
            StatusMark::Asleep => ART_ASLEEP,
            StatusMark::Ready => ART_READY,
        }
    }

    /// 和紙の筆画像を描く時の中心からの拡大率（`ready` の若葉だけ余白が大きいので拡大する）。
    fn washi_zoom(self) -> f32 {
        if self == StatusMark::Ready { READY_ZOOM } else { 1.0 }
    }
}

/// 待機中の説明に「すぐ送れます」を付けてよいか（読むだけ・送れない会話・切れた PC では付けない）。
pub(super) fn can_send(model: &Model, s: &Session, open: bool) -> bool {
    if matches!(s.presence.revive, Revive::Cannot(_)) {
        return false;
    }
    if model.pc(&s.pc_id).is_some_and(|p| p.link != PcLink::Connected) {
        return false;
    }
    if let Some(c) = model.pane_caps.get(&s.id) {
        return c.can_send;
    }
    if open {
        return model.caps.can_send;
    }
    if let Some(targets) = model.fwd_targets.get(&s.pc_id) {
        return targets.contains(&s.id);
    }
    true
}

/// 印に乗せた時・読み上げの説明。止まっている時はオフラインの説明（起こし直し・Remote Control）。
/// 待機中は送れる時（`can_send`）だけ「待機中（すぐ送れます）」、読むだけ・送れない会話は「待機中」。
pub(super) fn tip(mark: StatusMark, p: &Presence, can_send: bool) -> String {
    if mark == StatusMark::Asleep {
        return super::presence::offline_tip(p);
    }
    let base = match mark {
        StatusMark::Waiting => t("mark.waiting"),
        StatusMark::Failed => t("mark.failed"),
        StatusMark::Working => t("mark.working"),
        StatusMark::Ready => t(if can_send { "mark.ready" } else { "mark.ready_plain" }),
        StatusMark::Asleep => unreachable!(),
    };
    match super::presence::rc_note(p) {
        Some(rc) => format!("{base}{}{rc}", t("common.dot_sep")),
        None => base.to_owned(),
    }
}

/// 状態の印を `rect` に描くだけ（場所の確保・読み上げ・乗せた時の説明は呼ぶ側が持つ）。
pub(super) fn paint(ui: &egui::Ui, skin: &Skin, mark: StatusMark, rect: Rect, mono: Option<Color32>) {
    if !(skin.washi_skin && paint_art(ui, skin, mark, rect, mono)) {
        skin.paint_mark_emoji(ui.painter(), rect, mark.emoji(), mono);
    }
}

/// 状態の印を 1 つ置く（`size` 点の正方形・全行で同じ幅を取る）。乗せると `tip`（読み上げの名前も同じ）。
/// `mono` は色の付いた地（タイトルバー・選んだ行が濃紺の見た目）の上で読めるようにする色（None＝通常の色）。
pub(super) fn show(ui: &mut egui::Ui, skin: &Skin, mark: StatusMark, size: f32, mono: Option<Color32>, tip: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return resp;
    }
    paint(ui, skin, mark, rect, mono);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, tip));
    resp.on_hover_text(tip)
}

/// 和紙用の筆画像を貼る。画像が読めない時は false（絵文字で出す）。
fn paint_art(ui: &egui::Ui, skin: &Skin, mark: StatusMark, rect: Rect, mono: Option<Color32>) -> bool {
    let ppp = ui.ctx().pixels_per_point();
    let px = (rect.width() * ppp).round().max(1.0) as u32;
    // 実のピクセルの境に揃える（半端な位置だとぼやける）
    let min = pos2((rect.left() * ppp).round() / ppp, (rect.top() * ppp).round() / ppp);
    let at = Rect::from_min_size(min, vec2(px as f32 / ppp, px as f32 / ppp));
    let Some(tex) = texture(ui.ctx(), mark, px) else { return false };
    skin.paint_mark_picture(ui.painter(), tex.id(), at, mark.washi_rgb(), mono);
    true
}

/// 白い型＋透明の PNG を `px` 角に縮めた画像にする（透明度を掛けた形で縮める＝ふちが黒くならない）。
/// `zoom` が 1 より大きい時は中心から切り出してから縮める（場所の幅を変えず、はみ出さずに拡大する）。
fn scaled(bytes: &[u8], px: u32, zoom: f32) -> Option<egui::ColorImage> {
    let mut img = image::load_from_memory_with_format(bytes, image::ImageFormat::Png).ok()?.to_rgba8();
    for p in img.pixels_mut() {
        let a = p[3];
        p[0] = a;
        p[1] = a;
        p[2] = a;
    }
    let small = if zoom > 1.0 {
        let (w, h) = img.dimensions();
        let cw = ((w as f32 / zoom).round() as u32).clamp(1, w);
        let ch = ((h as f32 / zoom).round() as u32).clamp(1, h);
        let sub = image::imageops::crop_imm(&img, (w - cw) / 2, (h - ch) / 2, cw, ch).to_image();
        image::imageops::resize(&sub, px, px, image::imageops::FilterType::Triangle)
    } else {
        image::imageops::resize(&img, px, px, image::imageops::FilterType::Triangle)
    };
    Some(egui::ColorImage::from_rgba_premultiplied([px as usize, px as usize], small.as_raw()))
}

fn texture(ctx: &egui::Context, mark: StatusMark, px: u32) -> Option<TextureHandle> {
    let id = egui::Id::NULL.with(("tact-status-mark", mark, px));
    if let Some(t) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
        return Some(t);
    }
    let t = ctx.load_texture(format!("mark-{}", mark.key()), scaled(mark.bytes(), px, mark.washi_zoom())?, TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    Some(t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{AiKind, Caps, Pc, RcState};
    use crate::ui::skin_data::{SkinCatalog, SkinId};
    use pc_core::i18n::{self, Lang};
    use std::collections::HashSet;

    #[test]
    fn status_mark_decides_all_five_marks_in_priority_order() {
        use SessionState::*;
        use StatusMark as M;
        // 返事待ち・失敗・作業中はオンライン／オフラインより先に当たる
        assert_eq!(M::of(Waiting, true), M::Waiting);
        assert_eq!(M::of(Waiting, false), M::Waiting);
        assert_eq!(M::of(Attention, true), M::Waiting);
        assert_eq!(M::of(Attention, false), M::Waiting);
        assert_eq!(M::of(Failed, true), M::Failed);
        assert_eq!(M::of(Failed, false), M::Failed);
        assert_eq!(M::of(Working, true), M::Working);
        assert_eq!(M::of(Working, false), M::Working);
        // Stopped はオンラインでも止まっている・Done はオンラインなら待機中、オフラインなら止まっている
        assert_eq!(M::of(Stopped, true), M::Asleep);
        assert_eq!(M::of(Stopped, false), M::Asleep);
        assert_eq!(M::of(Done, false), M::Asleep);
        assert_eq!(M::of(Done, true), M::Ready);

        // 絵文字・画像の名前・和紙の色
        let all = [
            (M::Waiting, "waiting", "✋", [0xDB, 0x49, 0x32]),
            (M::Failed, "failed", "⚠️", [0xC4, 0x7C, 0x18]),
            (M::Working, "working", "⏳", [0x33, 0x79, 0xAB]),
            (M::Asleep, "asleep", "💤", [0x85, 0x7E, 0x74]),
            (M::Ready, "ready", "🟢", [0x5D, 0x8B, 0x65]),
        ];
        for (m, key, emoji, rgb) in all {
            assert_eq!((m.key(), m.emoji(), m.washi_rgb()), (key, emoji, rgb));
        }
        assert_eq!((size_for(12.0), size_for(19.0), size_for(30.0)), (18.0, 19.0, 20.0));
    }

    #[test]
    fn every_washi_png_is_readable_and_scales_to_the_requested_size() {
        for m in [StatusMark::Waiting, StatusMark::Failed, StatusMark::Working, StatusMark::Asleep, StatusMark::Ready] {
            let img = scaled(m.bytes(), 19, m.washi_zoom()).unwrap_or_else(|| panic!("{} の絵が読めない", m.key()));
            assert_eq!(img.resolution(), [19, 19], "{}", m.key());
        }
        assert!(scaled(b"not a png", 19, 1.0).is_none());
        // ready（若葉）は中心から 1.35 倍ほど拡大され、場所からはみ出さない
        assert_eq!(StatusMark::Ready.washi_zoom(), READY_ZOOM);
        for m in [StatusMark::Waiting, StatusMark::Failed, StatusMark::Working, StatusMark::Asleep] {
            assert_eq!(m.washi_zoom(), 1.0);
        }
        let plain = scaled(StatusMark::Ready.bytes(), 20, 1.0).unwrap();
        let zoomed = scaled(StatusMark::Ready.bytes(), 20, READY_ZOOM).unwrap();
        let ink = |img: &egui::ColorImage| img.pixels().iter().filter(|p| p.a() > 0).count();
        assert!(ink(&zoomed) > ink(&plain), "若葉が大きくなる: {} <= {}", ink(&zoomed), ink(&plain));
        let edge_ink = (0..20).any(|i| zoomed.pixels()[i].a() > 0 || zoomed.pixels()[19 * 20 + i].a() > 0 || zoomed.pixels()[i * 20].a() > 0 || zoomed.pixels()[i * 20 + 19].a() > 0);
        assert!(!edge_ink, "若葉が四角からはみ出さない");
    }

    #[test]
    fn washi_uses_brush_marks_in_both_light_and_dark_and_other_skins_use_emoji() {
        let cat = SkinCatalog::builtin();
        assert!(cat.get(&SkinId::Washi, false).washi_skin);
        assert!(cat.get(&SkinId::Washi, true).washi_skin);
        for id in [SkinId::ClassicWarm, SkinId::FlatWarm, SkinId::RetroWindow, SkinId::ClassicRetro] {
            assert!(!cat.get(&id, false).washi_skin, "{} light", id.key());
            assert!(!cat.get(&id, true).washi_skin, "{} dark", id.key());
        }
    }

    #[test]
    fn tips_cover_all_five_marks_and_offline_details_in_both_languages() {
        i18n::isolate_thread();
        let plain = Presence::default();
        assert_eq!(tip(StatusMark::Waiting, &plain, true), "返事待ち");
        assert_eq!(tip(StatusMark::Failed, &plain, true), "失敗");
        assert_eq!(tip(StatusMark::Working, &plain, true), "作業中");
        assert_eq!(tip(StatusMark::Ready, &plain, true), "待機中（すぐ送れます）");
        assert_eq!(tip(StatusMark::Ready, &plain, false), "待機中");
        assert_eq!(tip(StatusMark::Asleep, &plain, true), "オフライン");

        let off_revive = Presence { rc: RcState::Disconnected, revive: Revive::Can };
        let s = tip(StatusMark::Asleep, &off_revive, true);
        assert!(s.contains("オフライン") && s.contains("Remote Control") && s.contains("送ると起こし直します"), "{s}");

        let off_cannot = Presence { rc: RcState::Unknown, revive: Revive::Cannot("作業フォルダが見つかりません".into()) };
        assert!(tip(StatusMark::Asleep, &off_cannot, false).contains("作業フォルダが見つかりません"));

        let on_rc = Presence { rc: RcState::Connected, revive: Revive::Unknown };
        let s = tip(StatusMark::Ready, &on_rc, true);
        assert!(s.contains("待機中（すぐ送れます）") && s.contains("Remote Control"), "{s}");
        let ro_rc = tip(StatusMark::Ready, &on_rc, false);
        assert_eq!(ro_rc, "待機中 ・ Remote Control つながっている");

        i18n::with_lang(Lang::En, || {
            assert_eq!(tip(StatusMark::Waiting, &plain, true), "Waiting for reply");
            assert_eq!(tip(StatusMark::Failed, &plain, true), "Failed");
            assert_eq!(tip(StatusMark::Working, &plain, true), "Working");
            assert_eq!(tip(StatusMark::Ready, &plain, true), "Ready (can send now)");
            assert_eq!(tip(StatusMark::Ready, &plain, false), "Ready");
            assert_eq!(tip(StatusMark::Ready, &on_rc, false), "Ready · Remote Control connected");
            assert_eq!(tip(StatusMark::Asleep, &plain, true), "Offline");
        });
    }

    #[test]
    fn can_send_reflects_pc_link_pane_caps_open_caps_fwd_targets_and_revive() {
        let mut model = Model {
            pcs: vec![Pc { id: "p".into(), name: "PC".into(), link: PcLink::Connected }],
            ..Model::default()
        };
        let mut sess = Session {
            id: "a".into(),
            pc_id: "p".into(),
            title: "a".into(),
            ai: AiKind::Claude,
            state: SessionState::Done,
            preview: String::new(),
            last_ms: 0,
            model: None,
            effort: None,
            starred: false,
            online: true,
            meta: None,
            presence: Presence::default(),
            keepalive: Default::default(),
            alias: None,
            can_alias: false,
        };
        assert!(can_send(&model, &sess, false));
        assert!(can_send(&model, &sess, true));

        // 枠ごとの Caps（読むだけ・送れない会話）
        model.pane_caps.insert("a".into(), Caps { can_send: false, send_closed_by_can: true, ..Caps::default() });
        assert!(!can_send(&model, &sess, false));
        assert!(!can_send(&model, &sess, true));
        model.pane_caps.clear();

        // 開いている会話は model.caps を見る
        model.caps.can_send = false;
        assert!(!can_send(&model, &sess, true));
        assert!(can_send(&model, &sess, false), "別の開いている会話の caps には引きずられない");
        model.caps.can_send = true;

        // 転送先（can.send の一覧）に無い会話は送れない
        model.fwd_targets.insert("p".into(), HashSet::from(["other".to_owned()]));
        assert!(!can_send(&model, &sess, false));
        model.fwd_targets.insert("p".into(), HashSet::from(["a".to_owned()]));
        assert!(can_send(&model, &sess, false));
        model.fwd_targets.clear();

        // PC が切れていれば送れない
        model.pcs[0].link = PcLink::Down("切れた".into());
        assert!(!can_send(&model, &sess, false));
        model.pcs[0].link = PcLink::Connected;

        // 起こし直し不可（読むだけ等）は送れない
        sess.presence.revive = Revive::Cannot("読むだけの会話です".into());
        assert!(!can_send(&model, &sess, false));
    }
}
