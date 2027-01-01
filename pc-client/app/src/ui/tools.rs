//! 会話の流れの中の道具まわり: 道具の1行・ツールの束の開閉・考え中の1行・番の終わりの「変更 N 件 +12 −1」。
//! 行の高さはマウス 28・タッチは押せる高さ（`Skin::tool_row_h`）。動詞は薄く・対象（ファイル名・説明）は普通の色・[] は付けない。
//! 開き閉じは `UiState::tool_open`（会話の id と塊の番号）。表示レベルが「全部」の間は全部開いている（個別には閉じない）。
//! 束の見出しは種類ごとの文（「ファイルを 3 件読み、1 件を編集しました」・動いている間は進行形＋横に最後の呼び出し「実行中: npm test」）、
//! 1行は「動詞  対象」（1つだけの命令は命令そのもの）。文と動詞は `pc_core::tool_run`（Orca の決まりを訳した純粋な関数）が決め、ここは描くだけ。
//! 済んだ束に ✓ を付けない（#35）・動いている印は回る印と「実行中…」の字（推測の断りは読み上げだけ・#36）・
//! 考え終わったら「考えた内容」・中身が空なら開閉の印なしで押せない（#4）・番の終わりは「この番の変更 N 件」（#37）。

use super::copy;
use super::flow::{self, Changes};
use super::skin::{Edge, Icon, Skin};
use super::{SideTab, UiState};
use crate::model::*;
use eframe::egui::{self, FontId, Rect, RichText};
use pc_core::tool_run::{self, Call};
use pc_core::i18n::{t, tn};

/// 行の左右の内側の余白（点）。字の左の端を、AI の文・ふきだしの端にそろえる（乗せた時の地は、その外へ少しはみ出す＝`Skin::line_row`）。
const PAD: f32 = 2.0;
/// 開閉の山の大きさ（点）。
const CHEVRON: f32 = 12.0;
/// 山と字の間（点）。
const AFTER_CHEVRON: f32 = 8.0;
/// 連なりの中の行・開いた中身のインデント（点）。
const INDENT: f32 = 18.0;
/// 実行中の印の大きさ（点）。
const RUNNING: f32 = 14.0;
/// 実行中の印の横の字（スマホと同じ字）。
fn running_text() -> &'static str {
    t("tools.running")
}
/// 実行中の行の読み上げに添える断り（サーバーは結果を送らない＝動いているかは推測）。画面には出さない。
fn running_spoken() -> &'static str {
    t("tools.running_spoken")
}

/// 右端に実行中の印（回る印＋「実行中…」の薄い字）を描き、使った幅（右の余白を含む）を返す。`right_reserved` はさらに右に空けておく幅。
fn paint_running_mark(ui: &egui::Ui, skin: &Skin, rect: Rect, right_reserved: f32) -> f32 {
    let p = ui.painter();
    let g = p.layout_no_wrap(running_text().to_owned(), font_small(ui), skin.text_faint);
    let text_x = rect.right() - PAD - right_reserved - g.size().x;
    p.galley(egui::pos2(text_x, rect.center().y - g.size().y / 2.0), g.clone(), skin.text_faint);
    let c = egui::pos2(text_x - 6.0 - RUNNING / 2.0, rect.center().y);
    skin.paint_running(p, c, RUNNING, skin.st_work, ui.input(|i| i.time));
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(80));
    right_reserved + g.size().x + 6.0 + RUNNING + 8.0
}

fn font_small(ui: &egui::Ui) -> FontId {
    egui::TextStyle::Small.resolve(ui.style())
}

fn font_mono(ui: &egui::Ui) -> FontId {
    egui::TextStyle::Monospace.resolve(ui.style())
}

/// 右端に「+12 −1」（等幅・緑と赤）を描き、使った幅（右の余白を含む）を返す。
pub(super) fn paint_counts(ui: &egui::Ui, skin: &Skin, rect: Rect, added: u32, removed: u32) -> f32 {
    let font = font_mono(ui);
    let mut x = rect.right() - PAD;
    for (text, color) in [(format!("−{removed}"), skin.danger), (format!("+{added}"), skin.success)] {
        let g = ui.painter().layout_no_wrap(text, font.clone(), color);
        x -= g.size().x;
        ui.painter().galley(egui::pos2(x, rect.center().y - g.size().y / 2.0), g, color);
        x -= 8.0;
    }
    rect.right() - x
}

/// 左から山（開閉できる行だけ）・動詞・対象を描く（対象は残りの幅で「…」に切る）。`right_reserved` は右に空けておく幅。
fn paint_label(ui: &egui::Ui, skin: &Skin, rect: Rect, chevron: Option<bool>, verb: &str, target: &str, right_reserved: f32) {
    let p = ui.painter();
    if let Some(open) = chevron {
        skin.paint_icon(p, if open { Icon::ChevronDown } else { Icon::ChevronRight }, egui::pos2(rect.left() + PAD + CHEVRON / 2.0, rect.center().y), CHEVRON, skin.text_faint);
    }
    let font = font_small(ui);
    let mut x = rect.left() + PAD + CHEVRON + AFTER_CHEVRON;
    if !verb.is_empty() {
        let verb_g = p.layout_no_wrap(verb.to_owned(), font.clone(), skin.text_muted);
        p.galley(egui::pos2(x, rect.center().y - verb_g.size().y / 2.0), verb_g.clone(), skin.text_muted);
        x += verb_g.size().x + 8.0;
    }
    let room = rect.right() - PAD - right_reserved - x;
    if !target.is_empty() && room > 24.0 {
        let mut job = egui::text::LayoutJob::simple_singleline(target.to_owned(), font, skin.text_main);
        job.wrap = egui::text::TextWrapping::truncate_at_width(room);
        let g = p.layout_job(job);
        p.galley(egui::pos2(x, rect.center().y - g.size().y / 2.0), g, skin.text_main);
    }
}

/// 開いた中身（差分の行は緑・赤・それ以外は薄い等幅）。字はなぞって選べる・乗せると右上に「コピー」（対象の1行と中身＝`pc_core::copy::tool`）。
fn body_box(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, id: egui::Id, name: &str, summary: &str, body: &str) {
    let r = skin.show_framed(ui, skin.sunken_frame(), Edge::Sunken, |ui| {
        ui.set_width(ui.available_width());
        if flow::diff_counts(name, body).is_some() {
            for line in body.lines() {
                let color = match line.chars().next() {
                    Some('+') => skin.success,
                    Some('-') => skin.danger,
                    Some('⋯') => skin.text_faint,
                    _ => skin.text_muted,
                };
                skin.mono_wrap(ui, line, color);
            }
        } else {
            skin.mono_wrap(ui, body, skin.text_muted);
        }
    });
    let rect = r.response.rect;
    copy::button(ui, skin, st, id, rect, rect.right_top() + egui::vec2(-4.0, 4.0), egui::Align2::RIGHT_TOP, t("tools.copy"), || pc_core::copy::tool(name, summary, body));
}

/// 左に `indent` 空けて描く。
fn indented<R>(ui: &mut egui::Ui, indent: f32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    if indent <= 0.0 {
        return add(ui);
    }
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(indent);
        ui.vertical(|ui| add(ui)).inner
    })
    .inner
}

/// 開き閉じを切り替える（`key` が入っていれば外す・無ければ入れる）。
fn toggle(st: &mut UiState, key: (String, u64)) {
    let opening = !st.tool_open.remove(&key);
    if opening {
        st.tool_open.insert(key);
    }
    st.fold_event = Some(opening); // 見ている位置の守り（`fold.rs`）
}

/// 道具1つの行（束の中＝`indent` あり・1つだけ＝`indent` 0）。`running` は実行中の印を出すか・`all` は表示レベル「全部」（中身まで開く）。
pub(super) fn tool_row(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, sid: &str, b: &Block, indent: f32, running: bool, all: bool) {
    let BlockKind::Tool { name, summary, body } = &b.kind else { return };
    let key = (sid.to_owned(), b.seq);
    let open = all || st.tool_open.contains(&key);
    let has_body = !body.is_empty() && body != summary;
    let call = Call::new(name, summary);
    // 1つだけの命令は命令そのもの（動詞なし）・それ以外は「動詞  対象」
    let verb = if indent == 0.0 { tool_run::lone_verb(&call) } else { tool_run::verb(name) };
    let mut label = tool_run::join(&verb, call.target);
    if running {
        label.push_str(running_spoken());
    }
    indented(ui, indent, |ui| {
        let mut draw = |ui: &mut egui::Ui| {
            let (rect, resp) = skin.line_row(ui, skin.tool_row_h(), !all && has_body, &label);
            let mut reserved = 0.0;
            if let Some((a, r)) = flow::diff_counts(name, body) {
                reserved = paint_counts(ui, skin, rect, a, r) + 4.0;
            }
            if running {
                reserved = paint_running_mark(ui, skin, rect, reserved);
            }
            paint_label(ui, skin, rect, has_body.then_some(open), &verb, call.target, reserved);
            if resp.clicked() && !all && has_body {
                toggle(st, key.clone());
            }
            if open && has_body {
                ui.add_space(skin.sp(2.0));
                let id = ui.scope_id().with(("copy_tool", b.seq));
                indented(ui, INDENT, |ui| body_box(ui, skin, st, id, name, summary, body));
            }
        };
        if indent == 0.0 {
            skin.show_retro_tool_card(ui, draw);
        } else {
            draw(ui);
        }
    });
}

/// 束の見出し: 山・文（動いている間は普通の色・済んだら薄く）・動いている間は横に最後の呼び出し（薄く）。文は幅の 72% まで（最後の呼び出しがある時）。
fn paint_heading(ui: &egui::Ui, skin: &Skin, rect: Rect, open: bool, heading: &str, latest: &str, live: bool, right_reserved: f32) {
    let p = ui.painter();
    skin.paint_icon(p, if open { Icon::ChevronDown } else { Icon::ChevronRight }, egui::pos2(rect.left() + PAD + CHEVRON / 2.0, rect.center().y), CHEVRON, skin.text_faint);
    let font = font_small(ui);
    let mut x = rect.left() + PAD + CHEVRON + AFTER_CHEVRON;
    let room = rect.right() - PAD - right_reserved - x;
    let color = if live { skin.text_main } else { skin.text_muted };
    let mut job = egui::text::LayoutJob::simple_singleline(heading.to_owned(), font.clone(), color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(if latest.is_empty() { room } else { room * 0.72 }.max(0.0));
    let g = p.layout_job(job);
    p.galley(egui::pos2(x, rect.center().y - g.size().y / 2.0), g.clone(), color);
    x += g.size().x + 10.0;
    let rest = rect.right() - PAD - right_reserved - x;
    if !latest.is_empty() && rest > 24.0 {
        let mut job = egui::text::LayoutJob::simple_singleline(latest.to_owned(), font, skin.text_faint);
        job.wrap = egui::text::TextWrapping::truncate_at_width(rest);
        let g = p.layout_job(job);
        p.galley(egui::pos2(x, rect.center().y - g.size().y / 2.0), g, skin.text_faint);
    }
}

/// 続いた道具の束の1行（見出しは種類ごとの文・開くと中は1行ずつ）。`members` は連なりの塊の番号。`running` は実行中に見える道具の塊の番号。
pub(super) fn tool_group(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, sid: &str, blocks: &[Block], members: &[usize], running: Option<usize>, all: bool) {
    let Some(&first) = members.first() else { return };
    let key = (sid.to_owned(), blocks[first].seq);
    let open = all || st.tool_open.contains(&key);
    let calls: Vec<Call> = members
        .iter()
        .filter_map(|&i| match &blocks[i].kind {
            BlockKind::Tool { name, summary, .. } => Some(Call::new(name, summary)),
            _ => None,
        })
        .collect();
    let is_running = running.is_some_and(|r| members.contains(&r));
    let heading = tool_run::heading(&calls, is_running);
    // 動いている間は横に最後の呼び出し（開いている間は、中の行に実行中の印が出る）
    let latest = if is_running && !open { tool_run::latest(&calls) } else { String::new() };
    let mut label = tool_run::join(&heading, &latest);
    if is_running && !open {
        label.push_str(running_spoken());
    }
    skin.show_retro_tool_card(ui, |ui| {
        let (rect, resp) = skin.line_row(ui, skin.tool_row_h(), !all, &label);
        let mut reserved = 0.0;
        if is_running && !open {
            reserved = paint_running_mark(ui, skin, rect, 0.0);
        }
        paint_heading(ui, skin, rect, open, &heading, &latest, is_running, reserved);
        if resp.clicked() && !all {
            toggle(st, key);
        }
        if open {
            ui.spacing_mut().item_spacing.y = skin.sp(2.0);
            for &i in members {
                tool_row(ui, skin, st, sid, &blocks[i], INDENT, running == Some(i), all);
            }
        }
    });
}

/// 考えている所の1行（箱・斜体なし・薄い字）。考えている間は「考え中」・済んだら「考えた内容」。開くと中身（CLI の書きかけなど）。
/// 中身が空の時は開閉の印を出さず押せない（開いても何も無い、を作らない）。`live` は今まさに考えている（作業中で、この後に塊が来ていない）か。
pub(super) fn thinking_row(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, sid: &str, b: &Block, text: &str, live: bool, all: bool) {
    let key = (sid.to_owned(), b.seq);
    let has_body = !text.trim().is_empty();
    let open = has_body && (all || st.tool_open.contains(&key));
    let title = if live { t("tools.thinking") } else { t("tools.thought") };
    skin.show_retro_tool_card(ui, |ui| {
        let (rect, resp) = skin.line_row(ui, skin.tool_row_h(), !all && has_body, title);
        let p = ui.painter();
        if has_body {
            skin.paint_icon(p, if open { Icon::ChevronDown } else { Icon::ChevronRight }, egui::pos2(rect.left() + PAD + CHEVRON / 2.0, rect.center().y), CHEVRON, skin.text_faint);
        }
        let g = p.layout_no_wrap(title.to_owned(), font_small(ui), skin.text_faint);
        p.galley(egui::pos2(rect.left() + PAD + CHEVRON + AFTER_CHEVRON, rect.center().y - g.size().y / 2.0), g, skin.text_faint);
        if resp.clicked() && !all && has_body {
            toggle(st, key);
        }
        if open {
            indented(ui, INDENT + PAD, |ui| {
                ui.add(egui::Label::new(RichText::new(text).small().color(skin.text_muted)).wrap());
            });
        }
    });
}

/// 番の終わりの「この番の変更 N 件 +12 −1」（押すとサイドバーの変わったファイル＝会話全体の数）。サイドバーが出せない幅では押せない。
pub(super) fn changes_row(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, c: Changes) {
    let fits = st.side_fits;
    let text = tn("tools.changes", c.files as i64, &[]);
    let label = format!("{text} +{} −{}", c.added, c.removed);
    skin.show_retro_tool_card(ui, |ui| {
        let (rect, resp) = skin.line_row(ui, skin.tool_row_h(), fits, &label);
        if !fits {
            // 押せない間は、読み上げにも「押せないボタン」として伝える
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, false, &label));
        }
        let resp = if fits { resp.on_hover_text(t("tools.see_diff")) } else { resp.on_hover_text(t("tools.narrow")) };
        let p = ui.painter();
        let mut x = rect.left() + PAD;
        let g = p.layout_no_wrap(text, font_small(ui), skin.text_muted);
        p.galley(egui::pos2(x, rect.center().y - g.size().y / 2.0), g.clone(), skin.text_muted);
        x += g.size().x + 10.0;
        for (t, color) in [(format!("+{}", c.added), skin.success), (format!("−{}", c.removed), skin.danger)] {
            let g = p.layout_no_wrap(t, font_mono(ui), color);
            p.galley(egui::pos2(x, rect.center().y - g.size().y / 2.0), g.clone(), color);
            x += g.size().x + 8.0;
        }
        if fits {
            skin.paint_icon(p, Icon::ChevronRight, egui::pos2(x + CHEVRON / 2.0, rect.center().y), CHEVRON, skin.text_faint);
        }
        if resp.clicked() && fits {
            st.tab = SideTab::Files;
            st.side_open = true;
        }
    });
}
