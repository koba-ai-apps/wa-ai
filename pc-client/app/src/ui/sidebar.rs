//! 右のサイドバー。タブで切り替え・描くのは開いているタブだけ。
//! カードの並びは 変わったファイル・ターミナル・ファイル・タスク・詳細。変わったファイルは会話を選んでいる間いつも（先頭・既定で開く）・ターミナル・ファイル（文書と添付ファイル）・タスクは中身がある時だけ・詳細はいつも。
//! カードの字の右に数のバッジ（変わったファイルの数・添付ファイルの数・やる事の残り）。

use super::skin::{BtnRole, CONTEXT_FULL_AT, Edge, Icon, Skin, usage_level_at};
use super::{SideTab, UiState, conversation, copy, jump, md, objects, screen, terminal as shell, tools, when};
use crate::model::*;
use eframe::egui::{self, Color32, FontId, RichText};
use pc_core::terms;
use pc_core::i18n::{t, tf};

/// 上下に分けた時の、1 つの段の高さの下限（点・タブの行＋中身の数行）。
const SEC_MIN_H: f32 = 120.0;
/// 上下の境をつかめる高さ（点・段と段の間のすき間）。
const SEC_GRAB: f32 = 8.0;
/// 上の段の「⋯」の一覧に出す、上下に分ける・戻す項目の字。
pub(super) fn split_on() -> &'static str {
    t("side.split_on")
}
pub(super) fn split_off() -> &'static str {
    t("side.split_off")
}

/// `sid`＝このサイドバーが見せる会話（枠が 1 枚ならフォーカスの枠の会話・複数なら、その枠の会話）。
/// 上下に分けている間（`st.side_two`）は、上と下に段を並べ、それぞれにタブを持つ（上＝`st.tab`・下＝`st.tab2`）。境をドラッグで高さを変える（ダブルクリックで半分に戻る）。
pub(super) fn show(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState, sid: Option<&str>) {
    if !st.side_two {
        return section(ui, skin, model, st, sid, false);
    }
    let whole = ui.available_rect_before_wrap();
    let y = split_y(whole, st.side_split);
    let top = egui::Rect::from_min_max(whole.min, egui::pos2(whole.right(), y - SEC_GRAB / 2.0));
    let bottom = egui::Rect::from_min_max(egui::pos2(whole.left(), y + SEC_GRAB / 2.0), whole.max);
    for (lower, r) in [(false, top), (true, bottom)] {
        // 段ごとに id を分ける（タブ・スクロールの位置・差分の開き具合の部品が上と下で重ならない）
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r).id_salt(("side_sec", lower)).layout(egui::Layout::top_down(egui::Align::Min)));
        child.set_clip_rect(r.intersect(ui.clip_rect()));
        section(&mut child, skin, model, st, sid, lower);
    }
    let grab = egui::Rect::from_min_max(egui::pos2(whole.left(), y - SEC_GRAB / 2.0), egui::pos2(whole.right(), y + SEC_GRAB / 2.0));
    let r = ui.interact(grab, ui.scope_id().with("side_split"), egui::Sense::click_and_drag()).on_hover_and_drag_cursor(egui::CursorIcon::ResizeVertical);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Splitter, true, t("side.splitter")));
    if r.double_clicked() {
        st.side_split = super::SIDE_SPLIT;
    } else if let (true, Some(p)) = (r.dragged(), r.interact_pointer_pos()) {
        st.side_split = ((p.y - whole.top()) / whole.height().max(1.0)).clamp(0.0, 1.0);
        ui.ctx().request_repaint();
    }
    skin.paint_pane_divider(ui.painter(), false, y, whole.left(), whole.right(), r.hovered() || r.dragged());
    ui.advance_cursor_after_rect(whole);
}

/// 上下の境の y（上の段の高さの割合 `frac`・どちらの段も `SEC_MIN_H` を切らない＝場所が足りなければ半分ずつ）。
fn split_y(whole: egui::Rect, frac: f32) -> f32 {
    let min = SEC_MIN_H.min(whole.height() / 2.0);
    (whole.top() + whole.height() * frac).clamp(whole.top() + min, whole.bottom() - min)
}

/// 段 1 つ（タブの行と中身）。`lower`＝下の段（タブは `st.tab2`）。上の段の「⋯」の一覧の最後に「上下に分割」（分けている間は「上下の分割を解除」）。
fn section(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState, sid: Option<&str>, lower: bool) {
    let detail = sid.and_then(|id| model.detail(id));
    let own = sid.and_then(|id| model.session(id));
    let mut tab = if lower { st.side_tab2_of(model, sid) } else { st.side_tab_of(model, sid) };
    let sid = sid.unwrap_or_default().to_owned();
    // 1段の下線タブ（入りきらない分は右の「⋯」）。出すカードは今の会話に中身がある物だけ
    let tabs = super::side_tabs(model, Some(&sid));
    let labels: Vec<&str> = tabs.iter().map(|t| t.label()).collect();
    let badges: Vec<Option<usize>> = tabs.iter().map(|t| t.badge(detail)).collect();
    // 上の段の「⋯」の一覧の最後に、上下に分ける・戻す項目（タブの行の幅は使わない）
    let extra = (!lower).then_some(if st.side_two { split_off() } else { split_on() });
    match skin.tab_strip(ui, &labels, &badges, tabs.iter().position(|t| *t == tab).unwrap_or(0), extra) {
        Some(i) if i == tabs.len() => st.side_two = !st.side_two,
        Some(i) => {
            if lower {
                st.tab2 = tabs[i];
            } else {
                st.tab = tabs[i];
            }
            tab = tabs[i];
        }
        None => {}
    }
    let mut content = |ui: &mut egui::Ui| {
        if tab == SideTab::Shell {
            return shell::side(ui, skin, model, st, own.map(|s| s.pc_id.as_str())); // 端末は自分のスクロールを持つ（外側のスクロールに入れない）
        }
        if tab == SideTab::Screen {
            return screen::side(ui, skin, model, st, own.map(|s| s.pc_id.as_str())); // 画面の画像は欄の大きさに収める（スクロールしない）
        }
        skin.scroll(ui, egui::ScrollArea::vertical().auto_shrink([false, false]), |ui| match tab {
            SideTab::Files => files(ui, skin, st, &sid, detail),
            SideTab::Shell | SideTab::Screen => {}
            SideTab::Terminal => terminal(ui, skin, model, detail),
            SideTab::Docs => docs(ui, skin, st, &sid, detail),
            SideTab::Tasks => tasks(ui, skin, detail),
            SideTab::Toc => toc(ui, skin, st, &sid, detail, model.now_ms),
            SideTab::Details => details(ui, skin, model, st, detail, own, super::side_of(model, Some(&sid)).is_none_or(|s| s.iter().any(|w| w == "ctx"))),
        });
    };
    if skin.double_edge() {
        // 98: 中身はタブのページ（縁つき・`tab_strip` が引いた）の内側に置く
        let inner = ui.available_rect_before_wrap().shrink(skin.sp(8.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
        child.set_clip_rect(inner.intersect(ui.clip_rect()));
        content(&mut child);
    } else {
        ui.add_space(skin.sp(8.0));
        content(ui);
    }
}

fn empty(ui: &mut egui::Ui, skin: &Skin, what: &str) {
    ui.label(RichText::new(tf("side.none", &[("what", &what.to_lowercase())])).color(skin.text_faint));
}

/// 変わったファイル: 件数と +行・−行（緑・赤の等幅）・ファイルごとに1行（名前を太字・右に薄く道・右端に +行 −行）。押すと差分が開く（箱は差分の1つだけ）。
fn files(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, sid: &str, detail: Option<&SessionDetail>) {
    let Some(d) = detail.filter(|d| !d.files.is_empty()) else { return empty(ui, skin, t("tab.files")) };
    let (a, r): (u32, u32) = d.files.iter().fold((0, 0), |(a, r), f| (a + f.added, r + f.removed));
    ui.horizontal(|ui| {
        ui.label(RichText::new(tf("side.chat_files", &[("n", &(d.files.len()).to_string())])).small().color(skin.text_muted));
        ui.label(RichText::new(format!("+{a}")).monospace().color(skin.success));
        ui.label(RichText::new(format!("−{r}")).monospace().color(skin.danger));
    });
    ui.add_space(skin.sp(4.0));
    ui.spacing_mut().item_spacing.y = skin.sp(2.0);
    for (i, f) in d.files.iter().enumerate() {
        ui.push_id(i, |ui| file_row(ui, skin, st, sid, f, i == 0));
    }
}

/// ファイルの道を（名前・フォルダ）に分ける（`/` も `\` も区切り）。フォルダは末尾の区切りなし・無ければ空。
fn split_path(path: &str) -> (&str, &str) {
    let p = path.trim_end_matches(['/', '\\']);
    match p.rfind(['/', '\\']) {
        Some(i) => (&p[i + 1..], p[..i].trim_end_matches(['/', '\\'])),
        None => (p, ""),
    }
}

/// 道の頭を「…」で切って、字が `max_w` に収まるようにする（収まるならそのまま）。後ろ（親に近い側）を残す。
fn fit_tail(ui: &egui::Ui, font: &FontId, text: &str, max_w: f32) -> String {
    let width = |t: &str| ui.painter().layout_no_wrap(t.to_owned(), font.clone(), Color32::PLACEHOLDER).size().x;
    if width(text) <= max_w {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    for start in 1..chars.len() {
        let t: String = std::iter::once('…').chain(chars[start..].iter().copied()).collect();
        if width(&t) <= max_w {
            return t;
        }
    }
    "…".to_owned()
}

fn file_row(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, sid: &str, f: &ChangedFile, default_open: bool) {
    let key = (sid.to_owned(), f.path.clone());
    let open = st.file_open.get(&key).copied().unwrap_or(default_open);
    let (name, dir) = split_path(&f.path);
    let label = format!("{name}  {dir}  +{} −{}", f.added, f.removed);
    let (rect, resp) = skin.line_row(ui, skin.hit(), true, &label);
    let (body, small) = (egui::TextStyle::Body.resolve(ui.style()), egui::TextStyle::Small.resolve(ui.style()));
    let p = ui.painter();
    skin.paint_icon(p, if open { Icon::ChevronDown } else { Icon::ChevronRight }, egui::pos2(rect.left() + 8.0, rect.center().y), 12.0, skin.text_faint);
    let counts_w = tools::paint_counts(ui, skin, rect, f.added, f.removed);
    let mut x = rect.left() + 22.0;
    let name_g = p.layout_no_wrap(name.to_owned(), body, skin.text_main);
    let name_h = name_g.size().y;
    let name_w = name_g.size().x.min((rect.right() - counts_w - x).max(40.0));
    // 名前は太字（同じ字を 0.6 点ずらして重ねる）
    p.with_clip_rect(egui::Rect::from_min_max(egui::pos2(x, rect.top()), egui::pos2(x + name_w + 1.0, rect.bottom()))).galley(egui::pos2(x, rect.center().y - name_h / 2.0), name_g.clone(), skin.text_main);
    p.with_clip_rect(egui::Rect::from_min_max(egui::pos2(x, rect.top()), egui::pos2(x + name_w + 1.0, rect.bottom()))).galley(egui::pos2(x + 0.6, rect.center().y - name_h / 2.0), name_g, skin.text_main);
    x += name_w + 8.0;
    let room = rect.right() - counts_w - 8.0 - x;
    if !dir.is_empty() && room > 24.0 {
        let t = fit_tail(ui, &small, dir, room);
        let g = ui.painter().layout_no_wrap(t, small, skin.text_faint);
        ui.painter().galley(egui::pos2(x, rect.center().y - g.size().y / 2.0), g, skin.text_faint);
    }
    if resp.clicked() {
        st.file_open.insert(key, !open);
    }
    if open {
        ui.add_space(skin.sp(2.0));
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(skin.sp(18.0));
            ui.vertical(|ui| {
                let r = skin.show_framed(ui, skin.sunken_frame(), Edge::Sunken, |ui| {
                    ui.set_width(ui.available_width());
                    for line in &f.diff {
                        let (prefix, color) = match line.kind {
                            DiffKind::Add => ("+ ", skin.success),
                            DiffKind::Remove => ("- ", skin.danger),
                            DiffKind::Context => ("  ", skin.text_muted),
                            DiffKind::Skip => ("", skin.text_faint),
                        };
                        skin.mono_wrap(ui, &format!("{prefix}{}", line.text), color);
                    }
                });
                // 乗せると右上に「差分をコピー」（道の1行と差分の行＝頭は +・-・空白の1字＝ふつうの差分の形）
                let rect = r.response.rect;
                copy::button(ui, skin, st, ui.scope_id().with(("copy_diff", &f.path)), rect, rect.right_top() + egui::vec2(-4.0, 4.0), egui::Align2::RIGHT_TOP, t("side.copy_diff"), || {
                    let body: Vec<String> = f
                        .diff
                        .iter()
                        .map(|l| match l.kind {
                            DiffKind::Add => format!("+{}", l.text),
                            DiffKind::Remove => format!("-{}", l.text),
                            DiffKind::Context => format!(" {}", l.text),
                            DiffKind::Skip => l.text.clone(),
                        })
                        .collect();
                    pc_core::copy::tool("", &f.path, &body.join("\n"))
                });
            });
        });
        ui.add_space(skin.sp(4.0));
    }
}

/// 段の中の見出し（「ファイル」の中の「文書」「添付ファイル」）。
fn heading(ui: &mut egui::Ui, skin: &Skin, text: &str) {
    ui.label(RichText::new(text).strong().color(skin.text_main));
    ui.add_space(skin.sp(4.0));
}

/// ファイル: 文書（Markdown）と添付ファイル（その会話の物の塊）を、見出しで分けて上下に並べる。添付ファイルを開いている間は、そのファイルだけを大きく出す（「添付ファイルの一覧へ」で戻る）。
fn docs(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, sid: &str, detail: Option<&SessionDetail>) {
    let Some(d) = detail else { return empty(ui, skin, t("tab.docs")) };
    let has_objs = d.blocks.iter().any(|b| matches!(b.kind, BlockKind::Object(_)));
    if d.docs.is_empty() && !has_objs {
        return empty(ui, skin, t("tab.docs"));
    }
    let opened = st.obj_sel.get(sid).is_some_and(|oid| d.blocks.iter().any(|b| matches!(&b.kind, BlockKind::Object(c) if &c.oid == oid)));
    if opened {
        return object_list(ui, skin, st, sid, detail);
    }
    if !d.docs.is_empty() {
        heading(ui, skin, t("side.docs_head"));
        markdown(ui, skin, detail, st, sid);
    }
    if has_objs {
        if !d.docs.is_empty() {
            ui.add_space(skin.sp(12.0));
        }
        heading(ui, skin, t("side.attachments"));
        ui.push_id("objects", |ui| object_list(ui, skin, st, sid, detail));
    }
}

fn markdown(ui: &mut egui::Ui, skin: &Skin, detail: Option<&SessionDetail>, st: &mut UiState, sid: &str) {
    let Some(d) = detail.filter(|d| !d.docs.is_empty()) else { return empty(ui, skin, "Markdown") };
    // 選んでいる文書は会話ごとに覚える（別の会話へ移って戻っても、その会話の選びが残る）
    let sid = sid.to_owned();
    let cur = st.md_index.get(&sid).copied().unwrap_or(0).min(d.docs.len() - 1);
    ui.horizontal_wrapped(|ui| {
        for (i, doc) in d.docs.iter().enumerate() {
            if skin.toggle_btn(ui, true, cur == i, &doc.title).clicked() {
                st.md_index.insert(sid.clone(), i);
            }
        }
    });
    skin.separator(ui, None);
    // 本文は `d`（サーバーの控え）を借りて描く＝毎フレームの丸ごとの複製はしない
    let body = d.docs[st.md_index.get(&sid).copied().unwrap_or(0).min(d.docs.len() - 1)].body.as_str();
    skin.show_framed(ui, skin.card_frame(), Edge::Groove, |ui| {
        ui.set_width(ui.available_width());
        md::show(ui, skin, st, body);
    });
}

fn terminal(ui: &mut egui::Ui, skin: &Skin, model: &Model, detail: Option<&SessionDetail>) {
    let Some(d) = detail.filter(|d| !d.terminal.is_empty()) else { return empty(ui, skin, t("side.terminal_output")) };
    for (i, t) in d.terminal.iter().enumerate() {
        ui.push_id(i, |ui| {
            if i > 0 {
                ui.add_space(skin.sp(6.0));
            }
            ui.horizontal(|ui| {
                ui.label(RichText::new(elapsed_label(model.now_ms, t.ms)).small().color(skin.text_faint));
                match t.ok {
                    Some(true) => {
                        ui.label(RichText::new(pc_core::i18n::t("side.ok")).small().color(skin.success));
                    }
                    Some(false) => {
                        ui.label(RichText::new(pc_core::i18n::t("side.failed")).small().color(skin.danger));
                    }
                    None => {}
                }
            });
            skin.mono_wrap(ui, &format!("$ {}", t.command), skin.text_main);
            skin.show_framed(ui, skin.sunken_frame(), Edge::Sunken, |ui| {
                ui.set_width(ui.available_width());
                skin.mono_wrap(ui, &t.output, skin.text_muted);
            });
        });
    }
}

fn quota_bar(ui: &mut egui::Ui, skin: &Skin, pct: f32, text: String) {
    let fill = if pct >= 70.0 { skin.st_wait } else { skin.accent };
    skin.progress_bar(ui, pct / 100.0, fill, &text);
}

/// 数を 3 桁ごとの「,」で区切る（118400 → 118,400）。
fn grouped(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn context(ui: &mut egui::Ui, skin: &Skin, model: &Model, detail: Option<&SessionDetail>, own: Option<&Session>, show_ctx: bool) {
    if show_ctx {
        skin.show_framed(ui, skin.card_frame(), Edge::Groove, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(t("side.context")).strong().color(skin.text_main));
            match detail.and_then(|d| d.context) {
                // 使った量が不明（サーバー・圧縮の直後）: 数字もバーも出さない
                Some(c) if !c.used_known() => {
                    ui.label(RichText::new(t("side.ctx_unused")).color(skin.text_muted));
                }
                Some(c) => match c.percent() {
                    // ウィンドウが推定（サーバー・e）でもバーは出す（20 万を超えた 100 万は確かなウィンドウ）。推定のままの時は色を付けない灰色の塗りで、数字の後ろに「推定」
                    Some(p) if c.is_estimate() => {
                        skin.progress_bar(ui, p / 100.0, skin.text_faint, &tf("side.ctx_pct_est", &[("p", &format!("{p:.0}")), ("used", &grouped(c.used)), ("window", &grouped(c.window.unwrap_or(0)))]));
                    }
                    // 色は頭の丸・下のステータスバーと同じ（藍・80% から黄・90% から赤）
                    Some(p) => {
                        let fill = skin.context_color(usage_level_at(p, CONTEXT_FULL_AT));
                        skin.progress_bar(ui, p / 100.0, fill, &tf("side.ctx_pct", &[("p", &format!("{p:.0}")), ("used", &grouped(c.used)), ("window", &grouped(c.window.unwrap_or(0)))]));
                    }
                    None => {
                        ui.label(RichText::new(tf("side.tokens_unknown", &[("n", &(grouped(c.used)).to_string())])).color(skin.text_muted));
                    }
                },
                // サーバーがまだ使用量を送っていない（無いのではなく、まだ分からない）
                None => {
                    ui.label(RichText::new(t("side.usage_unknown")).color(skin.text_faint));
                }
            }
        });
        ui.add_space(skin.sp(8.0));
    }
    skin.show_framed(ui, skin.card_frame(), Edge::Groove, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(t("usage.title")).strong().color(skin.text_main));
        match own {
            // 会話を選んでいる間は、その会話の AI の使用量だけ（枠はサーバーが返した名前のまま・全部）
            Some(s) => match model.usage_groups_of(&s.pc_id, &s.ai).into_iter().next() {
                Some(u) => {
                    ui.add_space(skin.sp(4.0));
                    ui.label(RichText::new(&u.name).strong().color(skin.text_muted));
                    for w in &u.wins {
                        let back = w.resets_ms.map(|r| tf("usage.resets_in", &[("when", &(until_label(model.now_ms, r)).to_string())])).unwrap_or_default();
                        quota_bar(ui, skin, w.percent, format!("{} {:.0}%{back}", short_usage_label(&w.label), w.percent));
                    }
                }
                None => {
                    ui.add_space(skin.sp(4.0));
                    ui.label(RichText::new(tf("usage.unknown", &[("ai", &(s.ai.label()).to_string())])).small().color(skin.text_faint));
                }
            },
            None => {
                for acc in &model.accounts {
                    ui.add_space(skin.sp(4.0));
                    ui.label(RichText::new(&acc.name).strong().color(skin.text_muted));
                    // 返ってきた枠だけ（5時間・週・そのほか）。プランに無い枠の空の行は出さない
                    let fixed = [(t("usage.five_hour").to_owned(), acc.five_hour), (t("usage.weekly").to_owned(), acc.week)];
                    let others = acc.others.iter().map(|(l, q)| (short_usage_label(l), Some(*q)));
                    for (label, q) in fixed.into_iter().chain(others) {
                        let Some(q) = q else { continue };
                        let back = q.resets_ms.map(|r| tf("usage.resets_in", &[("when", &(until_label(model.now_ms, r)).to_string())])).unwrap_or_default();
                        quota_bar(ui, skin, q.percent, format!("{label} {:.0}%{back}", q.percent));
                    }
                }
            }
        }
    });
}

fn tasks(ui: &mut egui::Ui, skin: &Skin, detail: Option<&SessionDetail>) {
    let Some(d) = detail.filter(|d| !d.tasks.is_empty()) else { return empty(ui, skin, t("tab.tasks")) };
    for t in &d.tasks {
        let (mark, mark_col, text) = match t.state {
            TaskState::Pending => ("○", skin.text_muted, RichText::new(&t.text).color(skin.text_main)),
            TaskState::InProgress => ("◐", skin.st_work, RichText::new(&t.text).strong().color(skin.text_main)),
            TaskState::Done => ("✓", skin.success, RichText::new(&t.text).strikethrough().color(skin.text_faint)),
        };
        skin.show_framed(ui, skin.card_frame().inner_margin(skin.margin_xy(8.0, 6.0)), Edge::Groove, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(mark).strong().color(mark_col));
                ui.label(text);
            });
        });
        ui.add_space(skin.sp(3.0));
    }
}

/// 目次の 1 行の高さ（点・題と時刻の 2 段）。
const TOC_ROW_H: f32 = 44.0;

/// 目次: 会話の飛び先（自分の発言・返事の区切り線）を新しい順に並べる。押すと、流れのその塊が一番上に来る所へ移る（少し光る）。
/// 一番下（＝いちばん古い所）に、前の方を読める会話だけ「もっと前を読む」。
fn toc(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, sid: &str, detail: Option<&SessionDetail>, now_ms: i64) {
    let Some(d) = detail else { return empty(ui, skin, t("tab.toc")) };
    let ts = jump::targets(&d.blocks);
    if ts.is_empty() {
        return empty(ui, skin, t("tab.toc"));
    }
    ui.label(RichText::new(tf("side.toc_count", &[("n", &(ts.len()).to_string())])).small().color(skin.text_muted));
    ui.add_space(skin.sp(4.0));
    ui.spacing_mut().item_spacing.y = skin.sp(2.0);
    for t in ts.iter().rev() {
        ui.push_id(t.seq, |ui| toc_row(ui, skin, st, sid, t, now_ms));
    }
    if let Some(m) = &d.more {
        ui.add_space(skin.sp(6.0));
        let text = conversation::more_text(m);
        let click = m.can && !m.busy;
        ui.horizontal(|ui| {
            if m.busy {
                ui.add(egui::Spinner::new());
            }
            if skin.btn(ui, click, &text, BtnRole::Normal).clicked() {
                st.push(Action::More { session: sid.to_owned() });
            }
        });
    }
}

fn toc_row(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, sid: &str, t: &jump::Target, now_ms: i64) {
    let sep = t.kind == jump::Kind::Separator;
    let title = t.title();
    let label = format!("{}{}", if sep { pc_core::i18n::t("side.reply_break") } else { pc_core::i18n::t("side.your_message") }, title);
    let (rect, resp) = skin.line_row(ui, TOC_ROW_H, true, &label);
    let resp = resp.on_hover_text(pc_core::i18n::t("side.toc_hover"));
    if ui.is_rect_visible(rect) {
        let x = rect.left() + if sep { 12.0 } else { 0.0 };
        let (body, small) = (egui::TextStyle::Body.resolve(ui.style()), egui::TextStyle::Small.resolve(ui.style()));
        let color = if sep { skin.accent_text } else { skin.text_main };
        let mut job = egui::text::LayoutJob::simple_singleline(title, body, color);
        job.wrap = egui::text::TextWrapping::truncate_at_width((rect.right() - x).max(40.0));
        let name = ui.painter().layout_job(job);
        let when = ui.painter().layout_no_wrap(when::bubble_time(now_ms, t.ms), small, skin.text_faint);
        let y0 = rect.center().y - (name.size().y + when.size().y + 2.0) / 2.0;
        let when_y = y0 + name.size().y + 2.0;
        ui.painter().galley(egui::pos2(x, y0), name, color);
        ui.painter().galley(egui::pos2(x, when_y), when, skin.text_faint);
    }
    if resp.clicked() {
        st.jump_to_top(sid, t.seq);
        ui.ctx().request_repaint();
    }
}

/// 物の行の画像の枠（点・正方形）。
const OBJ_THUMB: f32 = 44.0;

/// 物: その会話の物の塊（画像・Markdown・HTML・PDF）を会話の流れの順に並べる。押すと、その物をこのパネルで大きく出す（「物の一覧へ」で一覧へ戻る・「会話の中で見る」で流れのその物へ飛ぶ）。
fn object_list(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, sid: &str, detail: Option<&SessionDetail>) {
    let Some(d) = detail else { return empty(ui, skin, t("side.attachments")) };
    let cards: Vec<(u64, &ObjCard)> = d.blocks.iter().filter_map(|b| if let BlockKind::Object(c) = &b.kind { Some((b.seq, c)) } else { None }).collect();
    if cards.is_empty() {
        return empty(ui, skin, t("side.attachments"));
    }
    // 開いているファイル（その会話で選んだファイルが今もあれば）
    if let Some((seq, c)) = st.obj_sel.get(sid).and_then(|oid| cards.iter().find(|(_, c)| &c.oid == oid)).copied() {
        return object_detail(ui, skin, st, sid, seq, c);
    }
    ui.label(RichText::new(tf("side.att_count", &[("n", &(cards.len()).to_string())])).small().color(skin.text_muted));
    ui.add_space(skin.sp(4.0));
    ui.spacing_mut().item_spacing.y = skin.sp(2.0);
    for (seq, c) in cards {
        ui.push_id((seq, &c.oid), |ui| object_row(ui, skin, st, sid, c));
    }
}

/// 開いている物 1 つ: 上に「物の一覧へ」「会話の中で見る」・名前・種類と大きさ・種類ごとの中身（`objects::detail_body`）。
fn object_detail(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, sid: &str, seq: u64, c: &ObjCard) {
    let mut back = false;
    ui.horizontal_wrapped(|ui| {
        if skin.btn(ui, true, t("side.all_attachments"), BtnRole::Normal).clicked() {
            back = true;
        }
        if skin.btn(ui, true, t("side.see_in_chat"), BtnRole::Normal).on_hover_text(t("side.see_in_chat_hover")).clicked() {
            st.jump_to_block(sid, seq);
        }
    });
    ui.add_space(skin.sp(6.0));
    ui.add(egui::Label::new(RichText::new(&c.name).strong().color(skin.text_main)).wrap());
    ui.label(RichText::new(tf("common.pair", &[("a", &(c.kind_label()).to_string()), ("b", &(size_label(c.size)).to_string())])).small().color(skin.text_faint));
    ui.add_space(skin.sp(6.0));
    objects::detail_body(ui, skin, st, sid, seq, c);
    if back {
        st.obj_sel.remove(sid);
    }
}

fn object_row(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, sid: &str, c: &ObjCard) {
    let label = tf("side.view_named", &[("name", &(c.name).to_string())]);
    let (rect, resp) = skin.line_row(ui, OBJ_THUMB + 12.0, true, &label);
    let resp = resp.on_hover_text(t("side.click_zoom"));
    // 見えている画像は、サーバーへ中身を頼む（会話の流れと同じ＝頼み済みの間は頼み直さない）
    let visible = ui.is_rect_visible(rect);
    if visible && c.kind == ObjKind::Image {
        objects::ask_when_idle(st, sid, c);
    }
    let thumb = egui::Rect::from_min_size(egui::pos2(rect.left(), rect.center().y - OBJ_THUMB / 2.0), egui::vec2(OBJ_THUMB, OBJ_THUMB));
    if visible {
        let p = ui.painter();
        p.rect_filled(thumb, egui::CornerRadius::same(skin.rounding), skin.bg_elev);
        let tex = match (&c.kind, &c.state) {
            (ObjKind::Image, ObjState::Ready(bytes)) => st.obj_tex.get(ui.ctx(), sid, &c.oid, bytes),
            _ => None,
        };
        match tex {
            Some(t) => {
                // 枠の中に縦横の比を保って収める
                let res = t.resolution();
                let scale = (OBJ_THUMB / res[0] as f32).min(OBJ_THUMB / res[1] as f32);
                let size = egui::vec2(res[0] as f32 * scale, res[1] as f32 * scale);
                let at = egui::Rect::from_center_size(thumb.center(), size);
                egui::Image::from_texture(&t).paint_at(ui, at);
            }
            None => {
                // 画像でない物・まだ取れていない画像・開けない画像: 種類の字を枠の中に
                let short = match c.kind {
                    ObjKind::Image => t("obj.image"),
                    ObjKind::Markdown => "MD",
                    ObjKind::Html => "HTML",
                    ObjKind::Pdf => "PDF",
                    ObjKind::File => "FILE",
                    ObjKind::Preview => "HTML",
                };
                let g = ui.painter().layout_no_wrap(short.to_owned(), egui::TextStyle::Small.resolve(ui.style()), skin.text_muted);
                let pos = egui::Align2::CENTER_CENTER.align_size_within_rect(g.size(), thumb).min;
                ui.painter().galley(pos, g, skin.text_muted);
            }
        }
        ui.painter().rect_stroke(thumb, egui::CornerRadius::same(skin.rounding), egui::Stroke::new(1.0, skin.border_sub), egui::StrokeKind::Inside);
        // 名前（太字）と、種類・大きさ・取れていない訳
        let x = thumb.right() + 10.0;
        let (body, small) = (egui::TextStyle::Body.resolve(ui.style()), egui::TextStyle::Small.resolve(ui.style()));
        let max_w = (rect.right() - x).max(40.0);
        let mut job = egui::text::LayoutJob::simple_singleline(c.name.clone(), body, skin.text_main);
        job.wrap = egui::text::TextWrapping::truncate_at_width(max_w);
        let name = ui.painter().layout_job(job);
        let note = match &c.state {
            ObjState::Failed(why) => tf("side.obj_failed", &[("kind", &(c.kind_label()).to_string()), ("size", &(size_label(c.size)).to_string()), ("why", &(why).to_string())]),
            _ => tf("common.pair", &[("a", &(c.kind_label()).to_string()), ("b", &(size_label(c.size)).to_string())]),
        };
        let mut job2 = egui::text::LayoutJob::simple_singleline(note, small, if matches!(c.state, ObjState::Failed(_)) { skin.danger } else { skin.text_faint });
        job2.wrap = egui::text::TextWrapping::truncate_at_width(max_w);
        let sub = ui.painter().layout_job(job2);
        let total = name.size().y + sub.size().y + 2.0;
        let y0 = rect.center().y - total / 2.0;
        let sub_y = y0 + name.size().y + 2.0;
        ui.painter().galley(egui::pos2(x, y0), name, skin.text_main);
        ui.painter().galley(egui::pos2(x, sub_y), sub, skin.text_faint);
    }
    if resp.clicked() {
        st.open_object(sid, &c.oid);
    }
}

/// 詳細: この会話のカード（会話を選んでいる間）・コンテキスト・アカウントの枠のカードを縦に並べる。
/// `ctx`＝コンテキストのカードを出すか（サーバーの表の `side` に `ctx` がある・表が無ければ今まで通り出す）。利用上限のカードは表の `usg` が決める（ここでは変えない）。
fn details(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &UiState, detail: Option<&SessionDetail>, own: Option<&Session>, ctx: bool) {
    if own.is_some() {
        about(ui, skin, model, st, own);
        ui.add_space(skin.sp(8.0));
    }
    context(ui, skin, model, detail, own, ctx);
}

/// この会話: PC・AI・モデル・エフォート・（サーバーが素性を言う時は）作業フォルダ・作った時刻。
fn about(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &UiState, own: Option<&Session>) {
    let Some(s) = own else { return empty(ui, skin, t("side.chat")) };
    let meta = s.meta.as_ref();
    let mut rows: Vec<(&str, Option<String>)> = vec![
        ("PC", Some(st.pc_label(model, &s.pc_id))),
        ("AI", Some(s.ai.label().to_owned())),
        (t("side.model"), s.model.as_deref().map(terms::model_label)),
        (terms::effort(), s.effort.as_deref().map(terms::effort_label)),
    ];
    // 作業フォルダ・作った時刻は、サーバーが素性を教える会話だけ
    if let Some(m) = meta {
        rows.push((t("side.folder"), m.cwd.clone()));
        if let Some(b) = m.branch.clone().filter(|b| !b.trim().is_empty()) {
            rows.push((t("side.branch"), Some(b)));
        }
        rows.push((t("side.created"), m.created_ms.map(when::full_date_time)));
    }
    skin.show_framed(ui, skin.card_frame(), Edge::Groove, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(super::title::shown_title(s)).strong().color(skin.text_main));
        ui.add_space(skin.sp(4.0));
        for (k, v) in rows {
            ui.horizontal_top(|ui| {
                ui.scope(|ui| {
                    ui.set_min_width(skin.sp(88.0));
                    ui.label(RichText::new(k).small().color(skin.text_faint));
                });
                match v {
                    Some(v) => ui.add(egui::Label::new(RichText::new(v).color(skin.text_main)).wrap()),
                    None => ui.label(RichText::new("—").color(skin.text_faint)),
                };
            });
        }
    });
}

/// 「あと○分」の字（枠が戻るまで）。
pub(super) fn until_label(now_ms: i64, at_ms: i64) -> String {
    super::when::until(now_ms, at_ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_counts_are_grouped_by_three_digits() {
        assert_eq!(grouped(118400), "118,400");
        assert_eq!(grouped(200000), "200,000");
        assert_eq!(grouped(1_000_000), "1,000,000");
        assert_eq!(grouped(999), "999");
        assert_eq!(grouped(0), "0");
    }

    #[test]
    fn a_path_splits_into_the_name_and_the_folder_in_either_separator() {
        assert_eq!(split_path("pc-client/app/src/model.rs"), ("model.rs", "pc-client/app/src"));
        assert_eq!(split_path("C:\\Users\\x\\a.md"), ("a.md", "C:\\Users\\x"));
        assert_eq!(split_path("README.md"), ("README.md", ""));
        assert_eq!(split_path("dir/sub/"), ("sub", "dir"), "末尾の区切りは無い物として");
        assert_eq!(split_path(""), ("", ""));
    }
}
