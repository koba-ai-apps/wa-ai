//! 会話のアーカイブ（サーバー・caps `arch`）の画面の部品。画面の言葉は一般の用語（アーカイブ・アーカイブから戻す・まとめて戻す）。
//!
//! - 一覧の最後の「アーカイブ」の群（絞りの小ウィンドウの「アーカイブを表示」が入の時だけ・畳んで始める・覚えない）。中は元のプロジェクト名ごとの小見出し
//!   （新しくアーカイブした順・小見出しに「まとめて戻す」）。一覧にある会話は普通の行（開ける）・一覧に無い会話はサーバーが言った名前の灰色の行（開けない）。
//!   「オフラインを隠す」は効かせない。
//! - 会話の右クリックの「アーカイブ」「アーカイブから戻す」（`row_item`）。古いサーバー（arch を言わない）の PC の会話には出さない。
//!
//! 命令の元は `Action::ArchSet`・`Action::ArchRestoreProj`（`bridge/arch.rs` が `proj <n> arch|unarch|unarchp` にする）。
//! 全部の AI の会話で同じ（種類の分岐は無い）。

use super::UiState;
use super::list::{PcCol, RowMetrics, pc_col_width, row};
use super::list_group::{self, ArchRow, ArchSub, PcInfo};
use super::mark::{self, StatusMark};
use super::new_session::pick_row;
use super::skin::{Icon, Skin};
use super::when::ago_short;
use crate::model::*;
use eframe::egui::{self, Sense};
use pc_core::i18n::{t, tf};
use std::collections::HashMap;
use std::sync::Arc;


/// 識別子を会話（PC と id）で決める子の画面（並びが変わっても、押した・開いた会話のまま）。egui の自動の識別子は並びの位置で決まる。
fn stable_scope(ui: &egui::Ui, kind: &str, pc_id: &str, lid: &str) -> egui::UiBuilder {
    egui::UiBuilder::new().scope_id(ui.scope_id().with((kind, pc_id, lid)))
}

/// 1 行に収まるよう、幅 `max_w` で「…」に切った字。
fn fit(ui: &egui::Ui, text: &str, font: egui::FontId, color: egui::Color32, max_w: f32) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::single_section(text.to_owned(), egui::TextFormat::simple(font, color));
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_w);
    ui.painter().layout_job(job)
}

/// 会話の右クリックの「アーカイブ」「アーカイブから戻す」。古いサーバーの PC の会話には何も出さない・つながっていない PC・アーカイブできない会話は灰色＋訳。
pub(super) fn row_item(skin: &Skin, ui: &mut egui::Ui, model: &Model, st: &mut UiState, s: &Session) {
    let archived = model.is_archived(s);
    let label = if archived { t("arch.restore") } else { t("arch.archive") };
    match model.arch_menu(s) {
        ArchMenu::Hidden => {}
        ArchMenu::Gray(why) => {
            pick_row(skin, ui, false, false, label).on_disabled_hover_text(why);
        }
        ArchMenu::Ok => {
            if pick_row(skin, ui, true, false, label).clicked() {
                st.push(Action::ArchSet { session: s.id.clone(), on: !archived });
                ui.close();
            }
        }
    }
}

/// 一覧に無い会話（灰色の行）の右クリック。サーバーはカードの無い会話も戻せる。
fn gray_menu(skin: &Skin, ui: &mut egui::Ui, model: &Model, st: &mut UiState, r: &ArchRow<'_>) {
    ui.set_min_width(skin.sp(200.0));
    let live = model.archive.get(&r.pc_id).is_some_and(|a| a.live);
    let item = pick_row(skin, ui, live, false, t("arch.restore"));
    let item = if live { item } else { item.on_disabled_hover_text(arch_not_live()) };
    if item.clicked() {
        st.push(Action::ArchSet { session: r.lid.clone(), on: false });
        ui.close();
    }
}

/// 一覧に無い会話の灰色の行（開けない・名前はサーバーが言った物・1 行の高さと同じ並び）。右クリックだけ「アーカイブから戻す」。
#[allow(clippy::too_many_arguments)]
fn gray_row(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState, pcs: &[PcInfo], r: &ArchRow<'_>, pc_col: PcCol<'_>) {
    let (body, small) = (egui::TextStyle::Body.resolve(ui.style()), egui::TextStyle::Small.resolve(ui.style()));
    let m = RowMetrics::measure(ui, skin);
    let id = ui.scope_id().with(("arch_gray", &r.pc_id, &r.lid));
    let pc_name = pcs.iter().find(|p| p.id == r.pc_id).map(|p| p.name.clone()).unwrap_or_else(|| model.pc_name(&r.pc_id).to_owned());
    // 読み上げ・乗せた時の説明には PC の全文と「一覧にありません」を入れる
    let sub = if pc_col.is_some() { tf("arch.gray_sub", &[("pc", pc_name.as_str()), ("sub", t("arch.none_in_list"))]) } else { t("arch.none_in_list").to_owned() };
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), m.row_h), Sense::hover());
    let resp = ui.interact(rect, id, Sense::click());
    // 押せない（開けない）行として読み上げる（題＋補足）
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, false, tf("arch.gray_read", &[("title", r.title.as_str()), ("sub", sub.as_str())])));
    if ui.is_rect_visible(rect) {
        let gap = skin.sp(6.0);
        let right = rect.right() - 8.0;
        // 狭い時は PC の名前 → 経過時間の順に隠す（名前に重ねない）
        let title_left = rect.left() + m.pad_l + m.mark_size + gap + m.logo_size + gap;
        let title_min = skin.sp(28.0);
        let show_time = r.at > 0 && right - m.elapsed_w - gap - title_left >= title_min;
        let pc_col = pc_col.filter(|(w, _)| *w > 0.0 && show_time && right - m.elapsed_w - gap - *w - gap - title_left >= title_min);
        let time_left = if show_time { right - m.elapsed_w } else { right + gap };
        let mut title_right = time_left - gap;
        // 左: 状態の印（止まっている）→ ロゴの分の空き → 会話の名前
        let mark_rect = egui::Rect::from_min_size(egui::pos2(rect.left() + m.pad_l, rect.center().y - m.mark_size / 2.0), egui::vec2(m.mark_size, m.mark_size));
        mark::paint(ui, skin, StatusMark::Asleep, mark_rect, None);
        // 右端: アーカイブした経過時間（幅固定・右そろえ）
        if show_time {
            let ago = ui.painter().layout_no_wrap(ago_short(model.now_ms, r.at), small.clone(), skin.text_faint);
            ui.painter().galley(egui::pos2(right - ago.size().x, rect.center().y - ago.size().y / 2.0), ago, skin.text_faint);
        }
        // その左: PC の短い名前（2 台以上の PC の時だけ・幅固定の列・左そろえ）
        if let Some((pc_w, shorts)) = pc_col.filter(|(w, _)| *w > 0.0) {
            let pc_left = time_left - gap - pc_w;
            title_right = pc_left - gap;
            let pc_short = shorts.get(&r.pc_id).map(String::as_str).unwrap_or("");
            let pg = ui.painter().layout_no_wrap(pc_short.to_owned(), small, skin.text_faint);
            ui.painter().galley(egui::pos2(pc_left, rect.center().y - pg.size().y / 2.0), pg, skin.text_faint);
        }
        let max_w = (title_right - title_left).max(0.0);
        let t1 = fit(ui, &r.title, body, skin.text_faint, max_w);
        ui.painter().galley(egui::pos2(title_left, rect.center().y - t1.size().y / 2.0), t1, skin.text_faint);
    }
    let resp = resp.on_hover_text(format!("{}\n{sub}\n{}", r.title, t("arch.gray_hover")));
    resp.context_menu(|ui| gray_menu(skin, ui, model, st, r));
}

/// 小見出し 1 つ（元のプロジェクト名・件数・右に「まとめて戻す」）。
fn sub_heading(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, model: &Model, sub: &ArchSub<'_>) {
    let name = sub.name.as_deref().unwrap_or(t("arch.no_project"));
    let label = tf("arch.sub_heading", &[("name", name), ("n", &sub.rows.len().to_string())]);
    let small = egui::TextStyle::Small.resolve(ui.style());
    let galley = ui.painter().layout_no_wrap(label.clone(), small.clone(), skin.text_faint);
    let (rect, _) = skin.line_row(ui, galley.size().y + skin.sp(8.0), false, &label);
    let left = rect.left() + if skin.double_edge() { 12.0 } else { 0.0 };
    // 右端の「まとめて戻す」
    let side = rect.height().clamp(20.0, 28.0);
    let btn_galley = ui.painter().layout_no_wrap(t("arch.restore_all").to_owned(), small.clone(), skin.text_faint);
    let w = btn_galley.size().x + skin.sp(14.0);
    let at = egui::Rect::from_center_size(egui::pos2(rect.right() - w / 2.0 - 2.0, rect.center().y), egui::vec2(w, side));
    let live: Vec<&str> = sub.restore.iter().filter(|(_, l)| *l).map(|(p, _)| p.as_str()).collect();
    let enabled = !live.is_empty();
    let r = ui.interact(at, ui.scope_id().with(("arch_restore", &sub.key)), Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, t("arch.restore_all")));
    let r = if enabled {
        r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tf("arch.restore_hover", &[("name", name)]))
    } else {
        r.on_hover_text(arch_not_live())
    };
    if enabled && r.hovered() {
        ui.painter().rect_filled(at, egui::CornerRadius::same(skin.rounding), skin.hover_fill());
    }
    let color = if !enabled { skin.text_faint } else if r.hovered() { skin.text_main } else { skin.text_muted };
    ui.painter().galley_with_override_text_color(egui::pos2(at.center().x - btn_galley.size().x / 2.0, at.center().y - btn_galley.size().y / 2.0), btn_galley, color);
    // 名前は「まとめて戻す」の手前までで「…」に切る
    let max_w = (at.left() - (left + 16.0) - skin.sp(4.0)).max(skin.sp(24.0));
    let t = fit(ui, &label, small, skin.text_faint, max_w);
    ui.painter().galley(egui::pos2(left + 16.0, rect.center().y - t.size().y / 2.0), t, skin.text_faint);
    if r.clicked() && enabled {
        for pc in &live {
            st.push(Action::ArchRestoreProj { pc_id: (*pc).to_owned(), name: sub.name.clone() });
        }
        let down: Vec<String> = sub.restore.iter().filter(|(_, l)| !*l).map(|(p, _)| st.pc_label(model, p)).collect();
        if !down.is_empty() {
            st.refuse(tf("arch.restore_down", &[("pcs", &down.join(pc_core::i18n::t("common.list_sep")))]));
        }
    }
}

/// 一覧の最後の「アーカイブ」の群（「アーカイブを表示」が入で、サーバーが arch を言う PC がある時だけ）。見出し（押すと入り切り・畳んで始める）と、中の小見出し・行。
pub(super) fn section(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState, pcs: &[PcInfo], pc_shorts: &HashMap<String, String>, main_pc_w: Option<f32>) {
    if !st.list_show_archive || !model.arch_usable() {
        return;
    }
    let sec = list_group::archive_section(model, pcs, &|s| st.list_shows(model, s));
    ui.add_space(skin.sp(6.0));
    let label = tf("arch.section_title", &[("n", &sec.count.to_string())]);
    let small = egui::TextStyle::Small.resolve(ui.style());
    let galley = ui.painter().layout_no_wrap(label.clone(), small, skin.text_muted);
    let (rect, resp) = skin.line_row(ui, galley.size().y + skin.sp(8.0), true, &label);
    let left = rect.left() + if skin.double_edge() { 12.0 } else { 0.0 };
    skin.paint_icon(ui.painter(), if st.arch_open { Icon::ChevronDown } else { Icon::ChevronRight }, egui::pos2(left + 6.0, rect.center().y), 12.0, skin.text_faint);
    ui.painter().galley(egui::pos2(left + 16.0, rect.center().y - galley.size().y / 2.0), galley, skin.text_muted);
    let resp = resp.on_hover_text(t("arch.section_hover"));
    if resp.clicked() {
        st.arch_open = !st.arch_open;
    }
    if !st.arch_open {
        return;
    }
    if sec.count == 0 {
        ui.add_space(skin.sp(4.0));
        ui.add(egui::Label::new(egui::RichText::new(t("arch.empty")).small().color(skin.text_faint)).wrap());
        return;
    }
    let arch_pc_w = sec.several_pcs.then(|| {
        let w = pc_col_width(ui, pc_shorts, sec.subs.iter().flat_map(|s| s.rows.iter().map(|r| r.pc_id.as_str())));
        w.max(main_pc_w.unwrap_or(0.0))
    });
    let pc_col = arch_pc_w.map(|w| (w, pc_shorts));
    for sub in &sec.subs {
        sub_heading(ui, skin, st, model, sub);
        for r in &sub.rows {
            // 識別子は会話（PC と id）で決める＝アーカイブが増減して並びが動いても、右クリックのメニューは同じ会話のまま
            ui.scope_builder(stable_scope(ui, "arch_row", &r.pc_id, &r.lid), |ui| match r.session {
                Some(s) => row(ui, skin, model, st, pcs, s, false, pc_col),
                None => gray_row(ui, skin, model, st, pcs, r, pc_col),
            });
        }
    }
}
