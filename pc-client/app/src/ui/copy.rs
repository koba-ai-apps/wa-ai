//! コピーのボタン（乗せた時だけ出る小さなアイコン・押すと少しの間「コピーしました」）。会話の文の右下・コードの枠の右上・ツールの中身の右上・カードの命令の右上。
//! 写す字は `pc_core::copy` が作る（元の Markdown のまま・見えない字は外す）。字をなぞって選び Ctrl+C でも写せる（egui の字の選び＝流れの字は全部 `Label`）。

use super::UiState;
use super::skin::{BtnRole, Icon, Skin};
use eframe::egui::{self, Align2, Pos2, Rect, RichText, Sense, Stroke};
use pc_core::i18n::t;

/// 押した後「コピーしました」を出しておく長さ（秒）。
const DONE_FOR: f64 = 1.5;
/// アイコンの箱の一辺（点）。
pub(super) const SIDE: f32 = 22.0;
/// 押した後の字（スマホと同じ字）。
pub(super) fn copied() -> &'static str {
    t("copy.copied")
}

/// いつも見せる字の「コピー」ボタン（小さいパネルの中用・`name` は読み上げの名前）。押すと写して、少しの間「コピーしました」。
pub(super) fn labeled(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, id: egui::Id, name: &str, text: &str) {
    let now = ui.input(|i| i.time);
    ui.horizontal(|ui| {
        let r = skin.btn(ui, true, t("copy.btn"), BtnRole::Normal);
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
        if r.clicked() {
            ui.ctx().copy_text(text.to_owned());
            st.copied = Some((id, now));
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(DONE_FOR + 0.05));
        }
        if st.copied.is_some_and(|(k, at)| k == id && now - at >= 0.0 && now - at < DONE_FOR) {
            ui.label(RichText::new(copied()).small().color(skin.text_muted));
        }
    });
}

/// `hot` に乗せている間（と押した直後）だけ、`anchor` に `pivot` を合わせてコピーのアイコンを出す。押すと `text()` を写す。
/// 前に重ねる（`Order::Foreground`＝下の行・字に隠れない）。見えている欄（今の `clip_rect`）の外では出さず、はみ出た所は切る。
/// 別のウィンドウ（メニュー・確認の帯）が上に重なっている所では、乗せても出さない。`label` はボタンの名前（乗せた時の説明・読み上げ）。
#[allow(clippy::too_many_arguments)]
pub(super) fn button(ui: &egui::Ui, skin: &Skin, st: &mut UiState, id: egui::Id, hot: Rect, anchor: Pos2, pivot: Align2, label: &str, text: impl FnOnce() -> String) {
    let now = ui.input(|i| i.time);
    let done = st.copied.is_some_and(|(k, at)| k == id && now - at >= 0.0 && now - at < DONE_FOR);
    let clip = ui.clip_rect();
    let icon_rect = pivot.anchor_size(anchor, egui::vec2(SIDE, SIDE));
    if !clip.intersects(icon_rect) {
        return;
    }
    let layer = ui.layer_id();
    let over = ui.input(|i| i.pointer.hover_pos()).is_some_and(|p| {
        clip.contains(p) && (icon_rect.expand(4.0).contains(p) || (hot.contains(p) && ui.ctx().layer_id_at(p).is_none_or(|l| l == layer)))
    });
    if !over && !done {
        return;
    }
    let clicked = egui::Area::new(id.with("copy_area"))
        .order(egui::Order::Foreground)
        .fixed_pos(anchor)
        .pivot(pivot)
        .show(ui.ctx(), |ui| {
            ui.set_clip_rect(clip);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = skin.sp(4.0);
                if done && pivot.x() != egui::Align::Min {
                    ui.label(RichText::new(copied()).small().color(skin.text_muted));
                }
                let (r, resp) = ui.allocate_exact_size(egui::vec2(SIDE, SIDE), Sense::click());
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
                let p = ui.painter();
                p.rect_filled(r, skin.bar_radius(), if resp.hovered() { skin.bg_elev } else { skin.bg_card });
                p.rect_stroke(r, skin.bar_radius(), Stroke::new(1.0, skin.border_sub), egui::StrokeKind::Inside);
                if done {
                    skin.paint_icon(p, Icon::Check, r.center(), 13.0, skin.success);
                } else {
                    skin.paint_icon(p, Icon::Copy, r.center(), 13.0, if resp.hovered() { skin.text_main } else { skin.text_muted });
                }
                let clicked = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(label).clicked();
                if done && pivot.x() == egui::Align::Min {
                    ui.label(RichText::new(copied()).small().color(skin.text_muted));
                }
                clicked
            })
            .inner
        })
        .inner;
    if clicked {
        ui.ctx().copy_text(text());
        st.copied = Some((id, now));
        ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(DONE_FOR + 0.05));
    } else if done {
        let left = DONE_FOR - (now - st.copied.map_or(now, |(_, at)| at));
        ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(left.max(0.0) + 0.05));
    }
}
