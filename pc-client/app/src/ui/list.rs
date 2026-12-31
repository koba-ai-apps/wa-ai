//! 左の一覧: 「新しい会話」と絞りのボタン（分け方・並べる順を選ぶ小ウィンドウ）＋会話を群に分けた枠なしの1行の並び。設定のボタンは真ん中の会話の頭の一番右（`conversation.rs`）。各 PC のつながりはステータスバー。
//! 群の分け方と並べる順は `list_group.rs`（既定は今まで通りの「要対応 → 作業中 → 済み」）。群の見出しを押すと畳める（畳みは覚える）。
//! 会話の行は**行全体が1つのボタン**（どの場所を押しても開く）。高さは全部同じ（1行ぶん・マウスで 34pt 前後）。
//! 左から: 状態の印・AI のロゴ・会話の名前・枠の番号・ピン留め・自動で再起動・未読の数・（一覧に 2 台以上の PC が混ざる時かつ PC 別の PC 見出し以外の時だけ PC の短い名前、幅固定・左そろえ）・右端に経過時間（幅固定・右そろえ）。様子の文と PC 名は行の説明（乗せた時）。選んだ行と乗せた行だけ地の色。
//! 見た目（スキン・明暗）の切り替えは設定（`settings.rs`・真ん中の全面）。

use super::UiState;
use super::archive;
use super::list_group::{self, Group, ListGroup, ListSort, PcInfo};
use super::new_session::pick_row;
use super::projects::{self, DragRow, HeadPos};
use super::skin::{BtnRole, Icon, SelectStyle, Skin};
use super::title::{real_name_hover, shown_title};
use crate::model::*;
use crate::read_store::Unread;
use eframe::egui::{self, Align, Label, Layout, RichText, Sense};
use pc_core::i18n::{t, tf, tn};
use pc_core::terms;
use std::collections::{HashMap, HashSet};

/// 経過時間の欄の幅を決める、いちばん長くなる見本（今の言葉で）。
fn elapsed_samples() -> [String; 4] {
    [t("agos.now").to_owned(), tf("agos.min", &[("n", "59")]), tf("agos.hour", &[("n", "23")]), tf("agos.day", &[("n", "99")])]
}

/// PC の短い名前の幅（半角 1・全角 2 の数え方）: 全角 2 字ぶん以上・全角 4 字ぶんまで。
const PC_SHORT_MIN_W: usize = 4;
const PC_SHORT_MAX_W: usize = 8;

/// 1 字の見た目の幅（半角 ASCII・半角カナは 1、全角の字は 2）。
fn pc_char_w(c: char) -> usize {
    if c.is_ascii() || ('\u{FF61}'..='\u{FF9F}').contains(&c) { 1 } else { 2 }
}

/// 先頭から幅 `max_w` 以内に収まる頭を返す（末尾の空白は落とす）。
fn prefix_within(s: &str, max_w: usize) -> String {
    let mut out = String::new();
    let mut w = 0;
    for c in s.chars() {
        let cw = pc_char_w(c);
        if w + cw > max_w {
            break;
        }
        out.push(c);
        w += cw;
    }
    out.trim_end().to_owned()
}

/// 全部の PC の名前 `names` の中で見分けがつく一番短い頭（全角 2 字ぶん以上・全角 4 字ぶんまで）を決める（純粋な関数）。
/// それでも見分けがつかなければ全角 4 字ぶんで切る。
pub(super) fn short_pc_names(names: &[&str]) -> Vec<String> {
    let trimmed: Vec<&str> = names.iter().map(|s| s.trim()).collect();
    let lowers: Vec<String> = trimmed.iter().map(|s| s.to_lowercase()).collect();
    trimmed
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let mut out = String::new();
            let mut w = 0;
            let mut best: Option<String> = None;
            for c in name.chars() {
                let cw = pc_char_w(c);
                if w + cw > PC_SHORT_MAX_W {
                    break;
                }
                out.push(c);
                w += cw;
                if w >= PC_SHORT_MIN_W && !c.is_whitespace() {
                    let cand_low = out.to_lowercase();
                    let unique = lowers.iter().enumerate().all(|(j, other)| j == i || !other.starts_with(&cand_low));
                    if unique {
                        best = Some(out.clone());
                        break;
                    }
                }
            }
            best.unwrap_or_else(|| prefix_within(name, PC_SHORT_MAX_W))
        })
        .collect()
}

/// 各 PC（登録済みの PC と、一覧・アーカイブに現れる PC）の id → 短い名前。
fn build_pc_shorts<'a>(model: &Model, st: &UiState, pcs: &[PcInfo], extra_ids: impl IntoIterator<Item = &'a str>) -> HashMap<String, String> {
    let mut entries: Vec<(String, String)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for p in pcs {
        if seen.insert(p.id.clone()) {
            entries.push((p.id.clone(), p.name.clone()));
        }
    }
    for id in extra_ids {
        if seen.insert(id.to_owned()) {
            entries.push((id.to_owned(), st.pc_label(model, id)));
        }
    }
    let names: Vec<&str> = entries.iter().map(|(_, n)| n.as_str()).collect();
    let shorts = short_pc_names(&names);
    entries.into_iter().zip(shorts).map(|((id, _), short)| (id, short)).collect()
}

/// 表示する行に現れる PC の短い名前のうち、いちばん広い幅（点）。
pub(super) fn pc_col_width<'a>(ui: &egui::Ui, shorts: &HashMap<String, String>, pc_ids: impl IntoIterator<Item = &'a str>) -> f32 {
    let small = egui::TextStyle::Small.resolve(ui.style());
    let mut seen = HashSet::new();
    let mut max_w = 0.0_f32;
    for id in pc_ids {
        if seen.insert(id) {
            if let Some(s) = shorts.get(id) {
                let w = ui.painter().layout_no_wrap(s.clone(), small.clone(), egui::Color32::PLACEHOLDER).size().x;
                max_w = max_w.max(w);
            }
        }
    }
    max_w
}

/// PC の短い名前の列の設定（出す時だけ `Some((列の幅, pc_id → 短い名前))`）。
pub(super) type PcCol<'a> = Option<(f32, &'a HashMap<String, String>)>;

/// 1 行の行の高さ・印とロゴの大きさ・右の経過時間列の幅（`list::row` と `archive::gray_row` でそろえる）。
pub(super) struct RowMetrics {
    pub(super) row_h: f32,
    pub(super) inner_h: f32,
    pub(super) mark_size: f32,
    pub(super) logo_size: f32,
    pub(super) elapsed_w: f32,
    pub(super) pad_l: f32,
}

impl RowMetrics {
    pub(super) fn measure(ui: &egui::Ui, skin: &Skin) -> Self {
        let (body, small) = (egui::TextStyle::Body.resolve(ui.style()), egui::TextStyle::Small.resolve(ui.style()));
        let line_h = |f: &egui::FontId| ui.painter().layout_no_wrap("あ".to_owned(), f.clone(), egui::Color32::PLACEHOLDER).size().y;
        let (body_h, small_h) = (line_h(&body), line_h(&small));
        let mark_size = super::mark::size_for(body_h);
        let logo_size = super::logo::size_for(body_h);
        let inner_h = body_h.max(mark_size).max(logo_size).max(small_h + 4.0);
        let pad_y = skin.sp(if skin.windowed() { 6.0 } else { 5.0 });
        let row_h = (inner_h + pad_y * 2.0).max(skin.hit());
        let elapsed_w = elapsed_samples().into_iter().map(|t| ui.painter().layout_no_wrap(t, small.clone(), egui::Color32::PLACEHOLDER).size().x).fold(0.0, f32::max);
        let pad_l = if skin.windowed() && !skin.double_edge() { 14.0 } else { 10.0 };
        Self { row_h, inner_h, mark_size, logo_size, elapsed_w, pad_l }
    }
}

/// 要対応か（入力待ち・見てほしい・失敗）。
pub(super) fn is_urgent(s: SessionState) -> bool {
    matches!(s, SessionState::Waiting | SessionState::Attention | SessionState::Failed)
}

/// 同じ分けの中の会話を、状態の順（入力待ちが先）→ 新しく動いた順に並べる（「次の要対応」を決める並び＝一覧の並べる順の選びには従わない）。
/// `keep` は一覧に出す会話（`UiState::list_shows`＝隠したオフラインの会話は数えない・飛ばない）。
fn group_rows<'a>(model: &'a Model, member: fn(SessionState) -> bool, keep: &dyn Fn(&Session) -> bool) -> Vec<&'a Session> {
    let mut rows: Vec<&Session> = model.sessions.iter().filter(|s| member(s.state) && keep(s)).collect();
    rows.sort_by_key(|s| (s.state.rank(), -s.last_ms));
    rows
}

/// 要対応の会話の数（ステータスバーの「要対応 N」）。一覧に出ている会話だけ（`keep`）＝動いていない会話を隠している間は数えない。
pub(super) fn urgent_count(model: &Model, keep: &dyn Fn(&Session) -> bool) -> usize {
    model.sessions.iter().filter(|s| is_urgent(s.state) && keep(s)).count()
}

/// 今の会話の次の要対応の会話（入力待ち → 見てほしい → 失敗・新しい順で次・最後の次は最初）。今の会話が要対応でなければ最初。要対応が無ければ None。
/// 一覧に出ている会話だけ（`keep`）＝隠したオフラインの会話へは飛ばない。
pub(super) fn next_urgent<'a>(model: &'a Model, current: Option<&str>, keep: &dyn Fn(&Session) -> bool) -> Option<&'a str> {
    let rows = group_rows(model, is_urgent, keep);
    if rows.is_empty() {
        return None;
    }
    let next = current.and_then(|c| rows.iter().position(|s| s.id == c)).map_or(0, |i| (i + 1) % rows.len());
    Some(rows[next].id.as_str())
}

pub(super) fn show(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState) {
    // 1段目: 「新しい会話」（残りの幅いっぱい）・「リモート」・右端の絞りのボタン（分け方・並べる順の小ウィンドウ）
    let side = skin.hit().max(super::skin::ICON_TILE);
    ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), side), Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = skin.sp(4.0);
        view_menu(ui, skin, model, st);
        remote_button(ui, skin, st, side);
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            // 狭い一覧で字が入らなければ画像だけ（下の行まで押し広げてはみ出さない。全部の字は乗せた時と読み上げ）
            let label = t("list.new");
            let r = if text_button_w(ui, skin, label, NEW_PAD) <= ui.available_width() {
                skin.icon_text_btn_pad(ui, model.caps.can_handoff, Icon::Plus, label, BtnRole::Normal, true, NEW_PAD)
            } else {
                skin.icon_tile_sized(ui, model.caps.can_handoff, None, Icon::Plus, label, side).on_hover_text(label)
            };
            if r.clicked() {
                st.settings_open = false;
                st.open_new_session(model);
            }
        });
    });
    // 上の行のボタンは当たりの中で見える高さを内へ寄せてある＝下の空きは足さない
    // 98 は白地の凹みの箱の中に一覧を置く（箱の縁と余白の分だけ、中の高さを減らす）
    let box_pad = if skin.double_edge() { 6.0 } else { 0.0 };
    let list_h = (ui.available_height() - box_pad).max(40.0);
    skin.list_box(ui, |ui| {
        skin.scroll(ui, egui::ScrollArea::vertical().max_height(list_h).auto_shrink([false, false]), |ui| {
            ui.spacing_mut().item_spacing.y = skin.sp(if skin.windowed() { 3.0 } else { 2.0 });
            let pcs: Vec<PcInfo> = st.ordered_pcs(model).into_iter().map(|p| PcInfo { id: p.id.clone(), name: st.pc_label(model, &p.id), connected: p.link == PcLink::Connected }).collect();
            // 動いていない会話（オフライン）は既定で隠す（ピン留め・今開いている会話は残す）
            let (groups, hidden) = list_group::build_with(model, st.list_view(), &pcs, &|s| st.list_shows(model, s));
            // プロジェクト別の時だけ、行を見出しへドラッグして移せる（移せない会話・古いサーバーの PC の会話は行を持てない）
            let effective_group = st.list_view().effective_with(model.caps.can_meta, model.proj_usable()).group;
            let manual = effective_group == ListGroup::Manual;
            let pc_grouped = effective_group == ListGroup::Pc;
            let heads: Vec<usize> = groups.iter().enumerate().filter(|(_, g)| g.proj.as_ref().is_some_and(|p| !p.unclassified)).map(|(i, _)| i).collect();
            let several_pcs = has_multiple_pcs(groups.iter().flat_map(|g| g.rows.iter().copied()));
            let pc_shorts = build_pc_shorts(
                model,
                st,
                &pcs,
                groups.iter().flat_map(|g| g.rows.iter().map(|s| s.pc_id.as_str())).chain(model.archive.keys().map(String::as_str)),
            );
            let pc_col_w = several_pcs.then(|| pc_col_width(ui, &pc_shorts, groups.iter().flat_map(|g| g.rows.iter().map(|s| s.pc_id.as_str()))));
            st.proj_ui.spans.clear();
            for (gi, g) in groups.iter().enumerate() {
                // 要対応の群は畳めない（前に畳んだ覚えが残っていても開いたまま）
                let collapsed = g.collapsible() && st.list_group_collapsed(&g.key);
                // PC 別の分け方で見出しが PC の名前の時は、行に PC の名前を出さない
                let pc_col = if pc_grouped && g.key.starts_with("pc:") { None } else { pc_col_w.map(|w| (w, &pc_shorts)) };
                ui.add_space(skin.sp(6.0));
                // つながっていない PC の群は薄く（見出しも行も）
                ui.scope(|ui| {
                    if g.dim {
                        ui.set_opacity(0.55);
                    }
                    let top = ui.cursor().min.y;
                    let pos = HeadPos { first: heads.first() == Some(&gi), last: heads.last() == Some(&gi) };
                    let head = heading(ui, skin, model, st, g, collapsed, pos);
                    if !collapsed {
                        for s in &g.rows {
                            row(ui, skin, model, st, &pcs, s, manual, pc_col);
                        }
                    }
                    // 並べ替えのドラッグ用に、この群の縦の範囲を控える（プロジェクト別の群だけ）
                    if g.proj.is_some() {
                        let sortable = g.proj.as_ref().is_some_and(|p| !p.unclassified);
                        st.proj_ui.spans.push(projects::GroupSpan { key: g.key.clone(), top, head_mid: head.center().y, bottom: ui.cursor().min.y, sortable });
                    }
                });
            }
            projects::order_finish(ui, skin, model, st, &groups);
            // 隠した会話があれば、一覧の最後に件数（押すと「オフラインを表示」に切り替わる）。全部隠れた時は、その上に「動いている会話はありません」
            if hidden > 0 {
                if groups.iter().all(|g| g.rows.is_empty()) {
                    ui.add_space(skin.sp(12.0));
                    ui.vertical_centered(|ui| {
                        ui.add(Label::new(RichText::new(no_active()).color(skin.text_muted)).wrap());
                    });
                }
                hidden_line(ui, skin, st, hidden);
            }
            // 一覧の最後の「アーカイブ」の群（「アーカイブを表示」が入の時だけ・古いサーバーの PC だけなら出さない）
            archive::section(ui, skin, model, st, &pcs, &pc_shorts, pc_col_w);
        });
    });
}

/// 一覧の頭の字つきのボタンの左右の余白（ふだんの幅の一覧に、字の 2 つが並ぶように詰める。「新しい会話」は残りの幅いっぱいなので、見た目は変わらない）。
const NEW_PAD: f32 = 4.0;
const REMOTE_PAD: f32 = 6.0;

/// 画像と字のボタン（`Skin::icon_text_btn_pad`）の幅の見積もり。
fn text_button_w(ui: &egui::Ui, skin: &Skin, label: &str, pad: f32) -> f32 {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let size = ui.painter().layout_no_wrap(label.to_owned(), font, skin.text_main).size();
    size.x + size.y * 0.9 + 6.0 + 2.0 * pad
}

/// 「リモート」（ほかの PC の画面）。字は「新しい会話」の字と並べて入る時だけ・入らなければ画像だけ（字は乗せた時の説明と読み上げ）。
fn remote_button(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, side: f32) {
    let label = t("remote.open");
    let both = text_button_w(ui, skin, t("list.new"), NEW_PAD) + text_button_w(ui, skin, label, REMOTE_PAD) + ui.spacing().item_spacing.x;
    let r = if both <= ui.available_width() {
        skin.icon_text_btn_pad(ui, true, Icon::Remote, label, BtnRole::Normal, false, REMOTE_PAD)
    } else {
        skin.icon_tile_sized(ui, true, None, Icon::Remote, label, side)
    };
    if r.on_hover_text(format!("{label}\n{}", t("remote.open_hover"))).clicked() {
        st.open_remote(None);
        ui.ctx().request_repaint();
    }
}

/// 動いている会話が 1 本も出ていない時（隠した物だけ）の一言（スマホと同じ）。
fn no_active() -> &'static str {
    t("list.no_active")
}

/// 一覧の最後の「N 件のオフラインを非表示」。押すと隠すのをやめる（絞りの小ウィンドウの「オフラインを表示」と同じ）。
/// 狭い幅では字を行の幅で切って「…」にする（右へはみ出さない・押す名前は全文のまま）。
fn hidden_line(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, hidden: usize) {
    let label = tn("list.hidden_offline", hidden as i64, &[]);
    ui.add_space(skin.sp(6.0));
    let small = egui::TextStyle::Small.resolve(ui.style());
    let indent = skin.sp(if skin.double_edge() { 12.0 } else { 0.0 }) + skin.sp(16.0);
    let max_w = (ui.available_width() - indent - skin.sp(8.0)).max(skin.sp(24.0));
    let mut job = egui::text::LayoutJob::single_section(label.clone(), egui::TextFormat::simple(small, skin.text_faint));
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_w);
    let galley = ui.painter().layout_job(job);
    let (rect, resp) = skin.line_row(ui, galley.size().y + skin.sp(10.0), true, &label);
    let resp = resp.on_hover_text(t("list.hidden_offline_hover"));
    let left = rect.left() + skin.sp(if skin.double_edge() { 12.0 } else { 0.0 });
    let color = if resp.hovered() { skin.text_main } else { skin.text_faint };
    ui.painter().galley_with_override_text_color(egui::pos2(left + skin.sp(16.0), rect.center().y - galley.size().y / 2.0), galley, color);
    if resp.clicked() {
        st.list_show_offline = true;
    }
}

/// 1 行の字 `galley`（`text` を `font`・`color` で 1 行に置いた物）が `max_w` を越える時は、幅に収まるよう「…」で切った物にする。
fn fit_galley(ui: &egui::Ui, galley: std::sync::Arc<egui::Galley>, text: &str, font: egui::FontId, color: egui::Color32, max_w: f32) -> std::sync::Arc<egui::Galley> {
    if galley.size().x <= max_w {
        return galley;
    }
    let mut job = egui::text::LayoutJob::single_section(text.to_owned(), egui::TextFormat::simple(font, color));
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_w);
    ui.painter().layout_job(job)
}

/// 群の見出し「名前（件数）」。押すと畳み・もう一度押すと開く（畳みは覚える）。左に開閉の山。作業フォルダの群は乗せると道が出る。
fn heading(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState, g: &Group<'_>, collapsed: bool, pos: HeadPos) -> egui::Rect {
    let label = tf("list.heading", &[("name", g.name.as_str()), ("n", &g.rows.len().to_string())]);
    let small = egui::TextStyle::Small.resolve(ui.style());
    let galley = ui.painter().layout_no_wrap(label.clone(), small.clone(), skin.text_muted);
    let can_fold = g.collapsible();
    let (rect, resp) = skin.line_row(ui, galley.size().y + skin.sp(8.0), can_fold, &label);
    // 名前は、右端の「開く」「⋯」の手前までで「…」に切る（ボタンと重ねない）
    let text_left = rect.left() + if skin.double_edge() { 12.0 } else { 0.0 } + 16.0;
    let max_w = (rect.right() - projects::heading_reserved(ui, skin, g, rect, projects::grip_on(model, g)) - text_left).max(skin.sp(24.0));
    let galley = fit_galley(ui, galley, &label, small, skin.text_muted, max_w);
    let resp = match &g.hint {
        Some(h) => resp.on_hover_text(h),
        None => resp,
    };
    // 98: 一覧の箱の中の見出しは、行の字と左をそろえる
    let left = rect.left() + if skin.double_edge() { 12.0 } else { 0.0 };
    // 畳める群だけ開閉の山を付ける（要対応の群は山なし・字は同じ位置）
    if can_fold {
        skin.paint_icon(ui.painter(), if collapsed { Icon::ChevronRight } else { Icon::ChevronDown }, egui::pos2(left + 6.0, rect.center().y), 12.0, skin.text_faint);
    }
    ui.painter().galley(egui::pos2(left + 16.0, rect.center().y - galley.size().y / 2.0), galley, skin.text_muted);
    if can_fold && resp.clicked() {
        st.toggle_list_group(&g.key);
    }
    // プロジェクト別: 行をこの見出しへ落とすと移る（落とせる間は縁を出す）・右に「⋯」（名前を変更・上へ・下へ・削除）
    if g.proj.is_some() {
        if resp.dnd_hover_payload::<DragRow>().is_some() {
            ui.painter().rect_stroke(rect.expand2(egui::vec2(6.0, 0.0)), egui::CornerRadius::same(skin.rounding), egui::Stroke::new(2.0, skin.accent), egui::StrokeKind::Inside);
        }
        if let Some(p) = resp.dnd_release_payload::<DragRow>() {
            projects::drop_on(model, st, g, &p.0);
        }
        projects::heading_more(ui, skin, model, st, g, rect, pos);
        projects::heading_open(ui, skin, model, st, g, rect);
        projects::heading_grip(ui, skin, model, st, g, rect);
    }
    rect
}

/// 絞りのボタンと、その小ウィンドウ（分け方・並べる順・星を一番上に）。選びは settings.json に残る。サーバーが素性を言わない間、作業フォルダ別・作った順は薄くして選べない。
fn view_menu(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState) {
    let changed = st.list_group != ListGroup::default() || st.list_sort != ListSort::default() || st.list_show_offline || (st.list_show_archive && model.arch_usable());
    let btn = skin.icon_tile(ui, true, Some(changed), Icon::Filter, t("list.view")).on_hover_text(t("list.view_hover"));
    egui::Popup::menu(&btn).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        ui.set_min_width(skin.sp(220.0));
        ui.label(RichText::new(t("list.group_by")).small().color(skin.text_muted));
        for g in ListGroup::ALL {
            let usable = (!g.needs_meta() || model.caps.can_meta) && (!g.needs_proj() || model.proj_usable());
            let r = pick_row(skin, ui, usable, st.list_group == g, g.label());
            if r.on_disabled_hover_text(t("list.needs_new_server")).clicked() {
                st.list_group = g;
            }
        }
        // プロジェクト別を選んでいる時だけ、下に「新しいプロジェクト」
        if st.list_group == ListGroup::Manual && model.proj_usable() {
            projects::new_button(ui, skin, model, st);
        }
        ui.add_space(skin.sp(4.0));
        ui.label(RichText::new(t("list.sort_within")).small().color(skin.text_muted));
        for o in ListSort::ALL {
            let usable = !o.needs_meta() || model.caps.can_meta;
            let r = pick_row(skin, ui, usable, st.list_sort == o, o.label());
            if r.on_disabled_hover_text(t("list.needs_new_server")).clicked() {
                st.list_sort = o;
            }
        }
        ui.add_space(skin.sp(4.0));
        if pick_row(skin, ui, true, st.list_stars_first, t("list.stars_first")).clicked() {
            st.list_stars_first = !st.list_stars_first;
        }
        // 動いていない会話（オフライン）を隠すか（既定は隠す・ピン留めと今開いている会話は隠さない）
        if pick_row(skin, ui, true, st.list_show_offline, t("list.show_offline")).clicked() {
            st.list_show_offline = !st.list_show_offline;
        }
        // アーカイブした会話を一覧の最後の「アーカイブ」の群に出すか（サーバーが arch を言わない間は出さない＝古いサーバーでは項目を出さない）
        if model.arch_usable() && pick_row(skin, ui, true, st.list_show_archive, t("list.show_archive")).clicked() {
            st.list_show_archive = !st.list_show_archive;
        }
        if !model.caps.can_meta {
            ui.add_space(skin.sp(4.0));
            ui.add(Label::new(RichText::new(t("list.needs_meta_note")).small().color(skin.text_faint)).wrap());
        }
        if !model.proj_usable() {
            ui.add_space(skin.sp(4.0));
            ui.add(Label::new(RichText::new(t("list.needs_proj_note")).small().color(skin.text_faint)).wrap());
        }
    });
}


/// PC のつながりの見え方（印・色・字）。一覧と設定画面で同じ物を使う。
pub(super) fn link_view(skin: &Skin, link: &PcLink) -> (&'static str, egui::Color32, String) {
    match link {
        PcLink::Connected => ("●", skin.st_work, terms::connected().to_owned()),
        PcLink::Connecting => ("○", skin.st_wait_text, terms::reconnecting().to_owned()),
        PcLink::Down(why) => ("×", skin.st_fail, tf("list.link_down", &[("head", terms::cant_connect()), ("why", why.as_str())])),
        PcLink::LoginExpired => ("!", skin.st_fail, t("list.login_expired").to_owned()),
    }
}

/// 一覧に 2 台以上の PC の会話が混ざるか（混ざる時だけ、行に PC の短い名前を添える）。
pub(super) fn has_multiple_pcs<'a>(sessions: impl IntoIterator<Item = &'a Session>) -> bool {
    let mut first: Option<&str> = None;
    for s in sessions {
        match first {
            None => first = Some(s.pc_id.as_str()),
            Some(id) if id != s.pc_id => return true,
            _ => {}
        }
    }
    false
}

/// 会話の行の右側に並べる部品の種類。
/// 残す優先順位（`fit_row_parts` に渡す順）: 未読の印 → 枠の番号 → 経過時間 → ピン留めの印 → 自動で再起動の印 → PC の短い名前。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RowPart {
    Unread,
    Pane,
    Elapsed,
    Pin,
    KeepAlive,
    Pc,
}

/// 行の内側の幅 `avail` から左に要る最小の幅 `left_min` を引いた残りに、右側の候補 `(部品, 幅)` を先頭（大事な順）から入るだけ入れる（純粋な関数）。
/// 各部品は左との間 `gap` を含めた `w + gap` を使う。優先順位の高い部品が入らない時点で打ち切り、狭めるにつれ単調に減る。
fn fit_row_parts(avail: f32, left_min: f32, gap: f32, parts: &[(RowPart, f32)]) -> Vec<RowPart> {
    let budget = (avail - left_min).max(0.0);
    let mut used = 0.0_f32;
    let mut kept = Vec::with_capacity(parts.len());
    for &(part, w) in parts {
        let cost = w.max(0.0) + gap;
        if used + cost <= budget {
            kept.push(part);
            used += cost;
        } else {
            break;
        }
    }
    kept
}

/// 行の左側に描く部品の組（幅が極端に狭い時は重ねずに落とす・最後まで残すのは状態の印）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct LeftFit {
    mark: bool,
    ai: bool,
    title: bool,
}

/// 右側を除いた左側の残り幅 `left_avail` に、状態の印・AI のロゴ（かカード）・会話の名前が入るかを決める（純粋な関数）。
/// 状態の印は最後まで残す。ロゴ（かカード）と名前は収まる時だけ描く。
fn fit_left_parts(left_avail: f32, mark_w: f32, ai_w: f32, title_draw_min: f32, gap: f32) -> LeftFit {
    if left_avail <= 0.0 {
        return LeftFit { mark: false, ai: false, title: false };
    }
    let ai = mark_w + gap + ai_w <= left_avail;
    let title = ai && mark_w + gap + ai_w + gap + title_draw_min <= left_avail;
    LeftFit { mark: true, ai, title }
}

/// 行の説明（乗せた時）: 題が切れた時は全文・呼び名がある時は本当の名前・状態の説明・様子の文（返事待ちの問いの頭も含む）・幅が狭くて隠した印の説明・PC と AI の名前。
fn row_hover(model: &Model, st: &UiState, s: &Session, title: &str, title_cut: bool, hidden: &[String]) -> String {
    let status = super::mark::StatusMark::of(s.state, s.online);
    let mut lines: Vec<String> = Vec::new();
    if title_cut {
        lines.push(title.to_owned());
    }
    if let Some(real) = real_name_hover(s) {
        lines.push(real);
    }
    let sendable = super::mark::can_send(model, s, st.selected() == Some(s.id.as_str()));
    lines.push(super::mark::tip(status, &s.presence, sendable));
    let preview = s.preview.trim();
    if !preview.is_empty() {
        lines.push(preview.to_owned());
    }
    if !hidden.is_empty() {
        lines.push(hidden.join(t("common.dot_sep")));
    }
    lines.push(tf("common.pair", &[("a", &st.pc_label(model, &s.pc_id)), ("b", s.ai.label())]));
    lines.join("\n")
}

/// 会話1本の行（1行）。**行全体を押すと**真ん中がその会話に替わる（設定の間なら設定を閉じて会話へ）。
#[allow(clippy::too_many_arguments)]
pub(super) fn row(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState, pcs: &[PcInfo], s: &Session, drag: bool, pc_col: PcCol<'_>) {
    let selected = st.new_session.is_none() && !st.settings_open && st.selected() == Some(s.id.as_str());
    // 枠が2枚以上の時、この会話を開いている枠の番（無ければ None）。行の題のあとに小さな印を出す
    let in_pane = (st.pane_count() > 1 && st.new_session.is_none() && !st.settings_open).then(|| st.panes_index_of(&s.id)).flatten();
    // 98: 選んだ行は #000080 地に白字（印も白＝紺の上で読めない色を作らない）
    let on_sel = skin.select_style == SelectStyle::Solid && selected;
    let (c_main, c_muted, c_faint) = if on_sel { (skin.select_fg(), skin.select_fg(), skin.select_fg()) } else { (skin.text_main, skin.text_muted, skin.text_faint) };
    let title = shown_title(s);
    // 1行ぶんの高さ（全部の行で同じ・字の大きさに合わせて伸び、窮屈に見えない余白）
    let body = egui::TextStyle::Body.resolve(ui.style());
    let m = RowMetrics::measure(ui, skin);

    let id = ui.scope_id().with(("row", &s.id));
    // 題が「…」で切れた・または狭くて隠れたか（その時だけ、乗せると全文）
    let mut title_cut = false;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), m.row_h), Sense::hover());
    // 地は場所だけ先に取り（中身より下）、押せる範囲を中身の後に重ねてから入れる
    let bg = ui.painter().add(egui::Shape::Noop);
    let inner = egui::Rect::from_min_max(
        egui::pos2(rect.left() + m.pad_l, rect.center().y - m.inner_h / 2.0),
        egui::pos2(rect.right() - 8.0, rect.center().y + m.inner_h / 2.0),
    );
    let status = super::mark::StatusMark::of(s.state, s.online);
    let sendable = super::mark::can_send(model, s, st.selected() == Some(s.id.as_str()));
    let mark_tip = super::mark::tip(status, &s.presence, sendable);
    // 狭い幅では右の部品を大事な順（未読 → 枠番号 → 経過時間 → ピン → 自動再起動 → PC 名）に入るだけ残し、左とも重ねない
    let avail = inner.width().max(0.0);
    // 右の物の間は 4・左の印・ロゴ・名前の間は 3
    let gap = skin.sp(4.0);
    let lgap = skin.sp(3.0);
    let icon_w = skin.sp(12.0);
    let unread = st.reads.unread_for_list(&s.id, s.last_ms, model.detail(&s.id));
    let unread_opt = match unread {
        Unread::Count(n) => Some(Some(n)),
        Unread::None => None,
        Unread::Dot => Some(None),
    };
    let pinned = st.pinned(model, s);
    let keepalive = s.keepalive == crate::model::KeepAlive::On;
    let pc_shown = pc_col.filter(|(w, _)| *w > 0.0);
    let ai_w = if super::logo::brand(&s.ai).is_some() { m.logo_size } else { skin.ai_badge_width(ui, &s.ai) };
    let left_min = m.mark_size + lgap + ai_w + lgap + skin.sp(28.0);
    let mut right_parts: Vec<(RowPart, f32)> = Vec::with_capacity(6);
    if let Some(count) = unread_opt {
        right_parts.push((RowPart::Unread, skin.unread_chip_width(ui, count)));
    }
    if let Some(i) = in_pane {
        right_parts.push((RowPart::Pane, skin.pane_badge_width(ui, i + 1)));
    }
    right_parts.push((RowPart::Elapsed, m.elapsed_w));
    if pinned {
        right_parts.push((RowPart::Pin, icon_w));
    }
    if keepalive {
        right_parts.push((RowPart::KeepAlive, icon_w));
    }
    if let Some((pc_w, _)) = pc_shown {
        right_parts.push((RowPart::Pc, pc_w));
    }
    let kept = fit_row_parts(avail, left_min, gap, &right_parts);
    let has = |p: RowPart| kept.contains(&p);
    let right_used: f32 = right_parts.iter().filter(|(p, _)| kept.contains(p)).map(|(_, w)| w + gap).sum();
    let left = fit_left_parts(avail - right_used, m.mark_size, ai_w, skin.sp(16.0), lgap);
    let unread_label = |count: Option<usize>| match count {
        Some(n) => tf("list.unread_n", &[("n", &n.to_string())]),
        None => t("list.unread_some").to_owned(),
    };
    let mut hidden_hover: Vec<String> = Vec::new();
    for &(part, _) in &right_parts {
        if has(part) {
            continue;
        }
        match part {
            RowPart::Unread => {
                if let Some(count) = unread_opt {
                    hidden_hover.push(unread_label(count));
                }
            }
            RowPart::Pane => {
                if let Some(i) = in_pane {
                    hidden_hover.push(tf("list.pane_badge", &[("n", &(i + 1).to_string())]));
                }
            }
            RowPart::Elapsed => {} // 詳しい時刻は下でいつも足す
            RowPart::Pin => hidden_hover.push(t("list.pinned").to_owned()),
            RowPart::KeepAlive => hidden_hover.push(t("ka.on_hover").to_owned()),
            RowPart::Pc => {} // PC 名は row_hover の最後の行に既に出る
        }
    }
    // 行の時刻は短い字（4h・5m）＝乗せた説明にはいつも詳しい時刻（「4時間前（1/24 09:12）」）
    if s.last_ms > 0 {
        hidden_hover.push(tf("list.when_full", &[("ago", &super::when::ago(model.now_ms, s.last_ms)), ("at", &super::when::month_day_time(s.last_ms))]));
    }
    // 中身は子の画面に描く（`scope_builder` は終わりに親の位置を巻き戻すので使わない＝行が重なる）
    {
        let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(inner));
        ui.set_clip_rect(rect.intersect(ui.clip_rect()));
        ui.spacing_mut().item_spacing = egui::vec2(gap, 0.0);
        // 字を選ぶ操作が押す操作を横取りしない
        ui.style_mut().interaction.selectable_labels = false;
        ui.allocate_ui_with_layout(egui::vec2(avail, m.inner_h), Layout::right_to_left(Align::Center), |ui| {
            // 右端: 経過時間（幅固定・右そろえ）
            if has(RowPart::Elapsed) {
                let (time_cell, _) = ui.allocate_exact_size(egui::vec2(m.elapsed_w, m.inner_h), Sense::hover());
                let mut cui = ui.new_child(egui::UiBuilder::new().max_rect(time_cell).layout(Layout::right_to_left(Align::Center)));
                cui.add(Label::new(RichText::new(super::when::ago_short(model.now_ms, s.last_ms)).small().color(c_muted)).wrap_mode(egui::TextWrapMode::Extend));
            }
            // その左: PC の短い名前（一覧に 2 台以上の PC の会話が混ざる時・PC 別の PC 見出し以外・幅固定の列・左そろえ）
            if let Some((pc_w, shorts)) = pc_shown.filter(|_| has(RowPart::Pc)) {
                let (pc_cell, _) = ui.allocate_exact_size(egui::vec2(pc_w, m.inner_h), Sense::hover());
                let pc_short = shorts.get(&s.pc_id).map(String::as_str).unwrap_or("");
                let mut cui = ui.new_child(egui::UiBuilder::new().max_rect(pc_cell).layout(Layout::left_to_right(Align::Center)));
                cui.add(Label::new(RichText::new(pc_short).small().color(c_faint)).wrap_mode(egui::TextWrapMode::Extend));
            }
            // その左: 未読・自動で再起動・ピン留め・枠の番号（ある時かつ入る時だけ・無ければ会話の名前が使う）
            if let Some(count) = unread_opt.filter(|_| has(RowPart::Unread)) {
                skin.unread_chip(ui, count, &unread_label(count));
            }
            if keepalive && has(RowPart::KeepAlive) {
                let (r, resp) = ui.allocate_exact_size(egui::vec2(icon_w, m.inner_h), Sense::hover());
                skin.paint_icon(ui.painter(), Icon::Refresh, r.center(), icon_w, c_muted);
                resp.on_hover_text(t("ka.on_hover"));
            }
            if pinned && has(RowPart::Pin) {
                let (r, resp) = ui.allocate_exact_size(egui::vec2(icon_w, m.inner_h), Sense::hover());
                skin.paint_icon(ui.painter(), Icon::Pin, r.center(), icon_w, c_muted);
                resp.on_hover_text(t("list.pinned"));
            }
            if let Some(i) = in_pane.filter(|_| has(RowPart::Pane)) {
                skin.pane_badge(ui, i + 1, i == st.focused_pane(), &tf("list.pane_badge", &[("n", &(i + 1).to_string())]));
            }
            // 左から: 状態の印 → AI のロゴ（ロゴを持たない AI は短い字のカード）→ 会話の名前（余った幅を全部・入らなければ …）
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = lgap;
                if left.mark {
                    super::mark::show(ui, skin, status, m.mark_size, on_sel.then_some(c_main), &mark_tip);
                }
                if left.ai {
                    let marked = super::logo::show(ui, skin, &s.ai, m.logo_size, on_sel.then_some(c_faint)).is_some();
                    if !marked {
                        skin.ai_badge(ui, &s.ai);
                    }
                }
                if left.title {
                    let r = ui.add(Label::new(RichText::new(&title).strong().color(c_main)).truncate());
                    let full_w = ui.painter().layout_no_wrap(title.clone(), body.clone(), c_main).size().x;
                    title_cut = full_w > r.rect.width() + 1.0;
                } else {
                    title_cut = !title.is_empty();
                }
            });
        });
    }
    // プロジェクト別で、移せる会話だけドラッグできる（見出しへ落とすと移る）。ほかの分け方・移せない会話は今まで通り押すだけ
    let draggable = drag && model.proj_move_block(&s.id).is_none();
    let resp = ui.interact(rect, id, if draggable { Sense::click_and_drag() } else { Sense::click() });
    if draggable {
        if resp.drag_started() {
            egui::DragAndDrop::set_payload(ui.ctx(), DragRow(s.id.clone()));
        }
        if resp.dragged() {
            projects::drag_ghost(ui.ctx(), skin, &title);
        }
    }
    // 右クリック: 「プロジェクトへ移動」（どの分け方でも・全部の AI の会話）
    projects::row_menu(skin, model, st, pcs, &resp, s);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, tf("list.row_read", &[("state", &(s.state.label()).to_string()), ("title", &(title).to_string())])));
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(row_hover(model, st, s, &title, title_cut, &hidden_hover));
    ui.painter().set(bg, egui::Shape::Vec(skin.list_row_bg_shapes(rect, selected, resp.is_pointer_button_down_on(), resp.hovered(), Some(&s.ai))));
    if resp.has_focus() {
        ui.painter().rect_stroke(rect, egui::CornerRadius::same(skin.rounding), egui::Stroke::new(2.0, skin.accent), egui::StrokeKind::Inside);
    }
    if resp.clicked() {
        st.settings_open = false;
        // Ctrl＋クリック: 新しい枠に開く（4枚の時・幅が足りない時はフォーカスの枠を置き換える）。普通のクリック: フォーカスの枠に開く
        if ui.input(|i| i.modifiers.ctrl || i.modifiers.command) {
            st.open_in_new_pane(s.id.clone());
        } else {
            st.select(s.id.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(id: &str, state: SessionState, last_ms: i64) -> Session {
        Session { id: id.into(), pc_id: "p".into(), title: id.into(), ai: AiKind::Claude, state, preview: String::new(), last_ms, model: None, effort: None, starred: false, online: true, presence: Default::default(), keepalive: Default::default(), alias: None, can_alias: false, meta: None }
    }

    #[test]
    fn next_urgent_walks_the_urgent_group_in_list_order_and_wraps() {
        use SessionState::*;
        let model = Model {
            sessions: vec![s("done", Done, 9), s("fail", Failed, 5), s("wait_old", Waiting, 1), s("work", Working, 8), s("wait_new", Waiting, 7), s("look", Attention, 6)],
            ..Model::default()
        };
        // 並び: 入力待ち（新しい順）→ 見てほしい → 失敗
        let all = |_: &Session| true;
        let order: Vec<&str> = group_rows(&model, is_urgent, &all).iter().map(|x| x.id.as_str()).collect();
        assert_eq!(order, ["wait_new", "wait_old", "look", "fail"]);
        assert_eq!(urgent_count(&model, &all), 4);
        assert_eq!(next_urgent(&model, None, &all), Some("wait_new"));
        assert_eq!(next_urgent(&model, Some("work"), &all), Some("wait_new"), "要対応でない会話からは最初");
        assert_eq!(next_urgent(&model, Some("wait_new"), &all), Some("wait_old"));
        assert_eq!(next_urgent(&model, Some("fail"), &all), Some("wait_new"), "最後の次は最初");
        assert_eq!(next_urgent(&Model::default(), None, &all), None);
    }

    #[test]
    fn hidden_conversations_are_neither_counted_nor_walked_to_as_urgent() {
        use SessionState::*;
        let model = Model {
            sessions: vec![s("wait_new", Waiting, 7), s("wait_old", Waiting, 1), s("look", Attention, 6), s("fail", Failed, 5)],
            ..Model::default()
        };
        // 隠すのは wait_new と fail（動いていない）
        let keep = |x: &Session| x.id != "wait_new" && x.id != "fail";
        assert_eq!(urgent_count(&model, &keep), 2);
        assert_eq!(next_urgent(&model, None, &keep), Some("wait_old"));
        assert_eq!(next_urgent(&model, Some("wait_old"), &keep), Some("look"));
        assert_eq!(next_urgent(&model, Some("look"), &keep), Some("wait_old"), "隠した会話を飛ばして最初へ戻る");
        assert_eq!(next_urgent(&model, Some("fail"), &keep), Some("wait_old"), "今の会話が隠れていても（開いている会話は keep が通す形で来る）最初から");
        assert_eq!(urgent_count(&model, &|_: &Session| false), 0);
        assert_eq!(next_urgent(&model, None, &|_: &Session| false), None);
    }

    #[test]
    fn row_hover_includes_state_preview_pc_and_title_details() {
        pc_core::i18n::isolate_thread();
        let model = Model { pcs: vec![Pc { id: "p".into(), name: "自宅メインPC".into(), link: PcLink::Connected }], ..Model::default() };
        let mut st = UiState::new(None);
        let mut a = s("a", SessionState::Done, 0);
        // オンライン・様子なし: 待機中の説明＋PC・AI
        assert_eq!(row_hover(&model, &st, &a, "a", false, &[]), "待機中（すぐ送れます）\n自宅メインPC ・ Claude");
        // 空白だけの様子は省く
        a.preview = "  ".into();
        assert_eq!(row_hover(&model, &st, &a, "a", false, &[]), "待機中（すぐ送れます）\n自宅メインPC ・ Claude");
        // 様子（返事待ちの問いの頭など）が入る
        a.state = SessionState::Waiting;
        a.preview = "進めてよいですか？".into();
        assert_eq!(row_hover(&model, &st, &a, "a", false, &[]), "返事待ち\n進めてよいですか？\n自宅メインPC ・ Claude");
        // 題が切れた時は全文、呼び名があれば本当の名前も先頭へ・手で付けた PC 名が先
        a.alias = Some("別名".into());
        st.rename_pc("p", "うち");
        assert_eq!(row_hover(&model, &st, &a, "別名", true, &[]), "別名\n名前: a\n返事待ち\n進めてよいですか？\nうち ・ Claude");
        // 幅が狭くて隠した印の説明は、様子の下・PC と AI の前に入る
        let hidden = vec!["3分前".to_owned(), "ピン留め中".to_owned()];
        assert_eq!(
            row_hover(&model, &st, &a, "別名", true, &hidden),
            "別名\n名前: a\n返事待ち\n進めてよいですか？\n3分前 ・ ピン留め中\nうち ・ Claude"
        );
        // オフラインの時はオフラインの説明（起こし直し等）
        a.state = SessionState::Done;
        a.online = false;
        a.preview.clear();
        a.alias = None;
        a.presence.revive = Revive::Can;
        assert_eq!(row_hover(&model, &st, &a, "a", false, &[]), "オフライン ・ 送ると起こし直します\nうち ・ Claude");
    }

    #[test]
    fn fit_row_parts_drops_right_parts_in_priority_order_and_protects_left_min() {
        use RowPart::*;
        let left_min = 78.0;
        let gap = 6.0;
        // 優先順位（残す順）: 未読 → 枠番号 → 経過時間 → ピン → 自動再起動 → PC 名
        // 各コスト (w + gap): 30, 26, 50, 18, 18, 38（合計 180）
        let parts = [(Unread, 24.0), (Pane, 20.0), (Elapsed, 44.0), (Pin, 12.0), (KeepAlive, 12.0), (Pc, 32.0)];

        // 広い時は全部残る
        assert_eq!(fit_row_parts(260.0, left_min, gap, &parts), vec![Unread, Pane, Elapsed, Pin, KeepAlive, Pc]);
        assert_eq!(fit_row_parts(258.0, left_min, gap, &parts), vec![Unread, Pane, Elapsed, Pin, KeepAlive, Pc]);
        // 狭くなるにつれ PC 名 → 自動再起動 → ピン → 経過時間 → 枠番号 → 未読 の順で消える
        assert_eq!(fit_row_parts(257.0, left_min, gap, &parts), vec![Unread, Pane, Elapsed, Pin, KeepAlive]);
        assert_eq!(fit_row_parts(219.0, left_min, gap, &parts), vec![Unread, Pane, Elapsed, Pin]);
        assert_eq!(fit_row_parts(201.0, left_min, gap, &parts), vec![Unread, Pane, Elapsed]);
        // 経過時間が落ちた時、より小さいピンや自動再起動が隙間に入って復活しない（未読と枠番号が残る）
        assert_eq!(fit_row_parts(180.0, left_min, gap, &parts), vec![Unread, Pane]);
        assert_eq!(fit_row_parts(134.0, left_min, gap, &parts), vec![Unread, Pane]);
        assert_eq!(fit_row_parts(133.0, left_min, gap, &parts), vec![Unread]);
        assert_eq!(fit_row_parts(108.0, left_min, gap, &parts), vec![Unread]);
        // 極端に狭い時は右を全部落とし、左の最小幅を一切食い込まない
        assert!(fit_row_parts(107.0, left_min, gap, &parts).is_empty());
        assert!(fit_row_parts(left_min, left_min, gap, &parts).is_empty());
        assert!(fit_row_parts(40.0, left_min, gap, &parts).is_empty());
        assert!(fit_row_parts(0.0, left_min, gap, &parts).is_empty());
        assert!(fit_row_parts(-10.0, left_min, gap, &parts).is_empty());

        // 幅を 300 → 0 へ縮める間、消費幅が常に left_min を侵さず、単調に減る（先頭一致の縮小のみ）
        let mut prev = fit_row_parts(300.0, left_min, gap, &parts);
        for w in (0..=300).rev() {
            let avail = w as f32;
            let cur = fit_row_parts(avail, left_min, gap, &parts);
            let used: f32 = parts.iter().filter(|(p, _)| cur.contains(p)).map(|(_, pw)| pw + gap).sum();
            assert!(used <= (avail - left_min).max(0.0) + 1e-4, "avail={avail}: used={used} が余りを超えた");
            assert!(cur.len() <= prev.len(), "avail={avail}: 狭めたのに増えた ({cur:?} vs {prev:?})");
            assert_eq!(&prev[..cur.len()], cur.as_slice(), "avail={avail}: 消えた部品が復活した ({cur:?} vs {prev:?})");
            prev = cur;
        }
    }

    #[test]
    fn fit_left_parts_drops_title_then_ai_and_keeps_status_mark_last() {
        let (mark_w, ai_w, title_draw_min, gap) = (19.0, 19.0, 16.0, 6.0);
        // 19 + 6 + 19 + 6 + 16 = 66 以上なら全部描く
        assert_eq!(fit_left_parts(80.0, mark_w, ai_w, title_draw_min, gap), LeftFit { mark: true, ai: true, title: true });
        assert_eq!(fit_left_parts(66.0, mark_w, ai_w, title_draw_min, gap), LeftFit { mark: true, ai: true, title: true });
        // タイトルが入らなければタイトルだけ落とす（19 + 6 + 19 = 44 以上）
        assert_eq!(fit_left_parts(65.0, mark_w, ai_w, title_draw_min, gap), LeftFit { mark: true, ai: true, title: false });
        assert_eq!(fit_left_parts(44.0, mark_w, ai_w, title_draw_min, gap), LeftFit { mark: true, ai: true, title: false });
        // ロゴも入らなければ状態の印だけ残す
        assert_eq!(fit_left_parts(43.0, mark_w, ai_w, title_draw_min, gap), LeftFit { mark: true, ai: false, title: false });
        assert_eq!(fit_left_parts(10.0, mark_w, ai_w, title_draw_min, gap), LeftFit { mark: true, ai: false, title: false });
        // 幅 0 以下は何も描かない
        assert_eq!(fit_left_parts(0.0, mark_w, ai_w, title_draw_min, gap), LeftFit { mark: false, ai: false, title: false });
        assert_eq!(fit_left_parts(-5.0, mark_w, ai_w, title_draw_min, gap), LeftFit { mark: false, ai: false, title: false });
    }

    #[test]
    fn row_part_width_helpers_match_drawn_widths_across_all_skins() {
        pc_core::i18n::isolate_thread();
        let cat = super::super::skin_data::SkinCatalog::builtin();
        let skins = [
            super::super::SkinId::Washi,
            super::super::SkinId::FlatWarm,
            super::super::SkinId::RetroWindow,
            super::super::SkinId::ClassicRetro,
        ];
        let mut model = Model {
            pcs: vec![
                Pc { id: "p".into(), name: "自宅メインPC".into(), link: PcLink::Connected },
                Pc { id: "q".into(), name: "加工端末".into(), link: PcLink::Connected },
            ],
            now_ms: 1_000_000,
            ..Model::default()
        };
        let mut sess = s("a", SessionState::Waiting, 900_000);
        sess.title = "とても長い会話の名前テスト".into();
        sess.keepalive = crate::model::KeepAlive::On;
        model.sessions.push(sess.clone());
        let pcs = vec![
            PcInfo { id: "p".into(), name: "自宅メインPC".into(), connected: true },
            PcInfo { id: "q".into(), name: "加工端末".into(), connected: true },
        ];
        let shorts = HashMap::from([("p".to_owned(), "自宅".to_owned()), ("q".to_owned(), "加工".to_owned())]);

        let ctx = egui::Context::default();
        for id in &skins {
            for dark in [false, true] {
                let skin = cat.get(id, dark);
                let mut st = UiState::new(None);
                st.reads.ensure_started(100);
                st.toggle_pin("p", "a", 1_000_000);
                let mut out = ctx.run_ui(Default::default(), |ui| {
                    skin.apply_visuals(ui, super::super::TextSizes::DEFAULT);
                    // 未読チップ・枠番号・AI バッジの測る関数と実際の描画幅が一致する
                    for count in [None, Some(3), Some(120)] {
                        let est = skin.unread_chip_width(ui, count);
                        let got = skin.unread_chip(ui, count, "u").rect.width();
                        assert!((est - got).abs() < 0.5, "{id:?} dark={dark} count={count:?}: est={est} got={got}");
                    }
                    for n in [1, 2, 4] {
                        let est = skin.pane_badge_width(ui, n);
                        let got = skin.pane_badge(ui, n, n == 1, "p").rect.width();
                        assert!((est - got).abs() < 0.5, "{id:?} dark={dark} n={n}: est={est} got={got}");
                    }
                    let est_ai = skin.ai_badge_width(ui, &AiKind::Local);
                    let got_ai = ui.horizontal(|ui| skin.ai_badge(ui, &AiKind::Local)).response.rect.width();
                    assert!((est_ai - got_ai).abs() < 1.5, "{id:?} dark={dark}: est_ai={est_ai} got_ai={got_ai}");
                    // 広い幅から極端に狭い幅まで全スキンで行が壊れず描ける
                    let pc_w = pc_col_width(ui, &shorts, ["p", "q"]);
                    for w in [320.0_f32, 180.0, 120.0, 70.0, 30.0] {
                        ui.push_id(w.to_bits(), |ui| {
                            ui.allocate_ui_with_layout(egui::vec2(w, 60.0), Layout::top_down(Align::Min), |ui| {
                                row(ui, &skin, &model, &mut st, &pcs, &sess, false, Some((pc_w, &shorts)));
                            });
                        });
                    }
                });
                out.textures_delta.clear();
            }
        }
    }

    #[test]
    fn short_pc_names_pick_the_shortest_unique_prefix_between_two_and_four_fullwidth_chars() {
        assert_eq!(short_pc_names(&["自宅メインPC", "加工端末"]), ["自宅", "加工"]);
        assert_eq!(short_pc_names(&["工場サーバー", "工場補助機", "自宅メインPC"]), ["工場サ", "工場補", "自宅"]);
        assert_eq!(short_pc_names(&["工場サーバー", "工場補助機", "工場のPi5"]), ["工場サ", "工場補", "工場の"]);
        // 全角 4 字ぶんでも見分けがつかなければ 4 字ぶんで切る
        assert_eq!(short_pc_names(&["自宅メインPC", "自宅メインPC2"]), ["自宅メイ", "自宅メイ"]);
        // 半角は 2 文字で全角 1 字ぶん（全角 2 字ぶん＝半角 4 字〜全角 4 字ぶん＝半角 8 字）
        assert_eq!(short_pc_names(&["Home-PC", "OFFICE-PC"]), ["Home", "OFFI"]);
        assert_eq!(short_pc_names(&["garage-server", "garage-aux"]), ["garage-s", "garage-a"]);
        assert_eq!(short_pc_names(&["PC1", "PC2"]), ["PC1", "PC2"]);
        // 片方がもう片方の頭と一致する時・途中の空白で切らない
        assert_eq!(short_pc_names(&["自宅", "自宅PC"]), ["自宅", "自宅P"]);
        assert_eq!(short_pc_names(&["工場 PC", "工場サーバー"]), ["工場 P", "工場サ"]);
        assert_eq!(short_pc_names(&["", "自宅メインPC"]), ["", "自宅"]);
    }

    #[test]
    fn multiple_pcs_is_true_only_when_two_or_more_pcs_appear_in_the_list() {
        let a = s("a", SessionState::Done, 0);
        let b = s("b", SessionState::Working, 1);
        let mut c = s("c", SessionState::Done, 2);
        c.pc_id = "q".into();
        assert!(!has_multiple_pcs(std::iter::empty()), "0 件は偽");
        assert!(!has_multiple_pcs([&a]), "1 台だけ（1 本）は偽");
        assert!(!has_multiple_pcs([&a, &b]), "1 台だけ（複数本）は偽");
        assert!(has_multiple_pcs([&a, &c]), "2 台混ざれば真");
        assert!(has_multiple_pcs([&a, &b, &c]));
    }

    #[test]
    fn a_long_heading_name_is_cut_before_the_right_buttons_and_a_group_without_buttons_reserves_nothing() {
        let skin = super::super::skin_data::SkinCatalog::builtin().get(&super::super::SkinId::new("washi"), false);
        let group = |proj: Option<list_group::ProjGroup>| Group { key: "k".into(), name: "A very very long project name that cannot fit before the buttons".into(), rows: vec![], dim: false, hint: None, proj };
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(Default::default(), |ui| {
            let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(220.0, 28.0));
            let proj = group(Some(list_group::ProjGroup { unclassified: false, members: vec![] }));
            let reserved = projects::heading_reserved(ui, &skin, &proj, rect, false);
            assert!(reserved > 28.0, "「開く」と「⋯」の幅を取る: {reserved}");
            assert_eq!(projects::heading_reserved(ui, &skin, &group(Some(list_group::ProjGroup { unclassified: true, members: vec![] })), rect, true), 0.0, "未分類にはボタンが無い");
            assert_eq!(projects::heading_reserved(ui, &skin, &group(None), rect, true), 0.0);
            assert!(projects::heading_reserved(ui, &skin, &proj, rect, true) > reserved + 16.0, "「≡」の幅も取る");
            // 名前を描く幅（右端 − ボタンの幅 − 左）に収まる・収まる名前はそのまま
            let font = egui::TextStyle::Small.resolve(ui.style());
            let max_w = rect.right() - reserved - 16.0;
            let long = ui.painter().layout_no_wrap(proj.name.clone(), font.clone(), egui::Color32::BLACK);
            assert!(long.size().x > max_w);
            let cut = fit_galley(ui, long, &proj.name, font.clone(), egui::Color32::BLACK, max_w);
            assert!(cut.size().x <= max_w + 0.5, "{} > {max_w}", cut.size().x);
            assert!(cut.rows.last().and_then(|r| r.glyphs.last()).is_some_and(|g| g.chr == '…'), "「…」で切る");
            let short = ui.painter().layout_no_wrap("短い".to_owned(), font.clone(), egui::Color32::BLACK);
            let w = short.size().x;
            assert_eq!(fit_galley(ui, short, "短い", font, egui::Color32::BLACK, max_w).size().x, w);
        });
        out.textures_delta.clear();
    }
}
