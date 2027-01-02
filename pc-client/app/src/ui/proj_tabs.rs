//! プロジェクトのタブ（枠ごとの会話の頭の上に、同じプロジェクトの会話を並べた帯）と、一覧の見出しの「開く」の元になる並び。
//!
//! - 並べる会話は、一覧のそのプロジェクトの群と同じ規則（並べる順の選び・オフラインを隠す選び・ピン留め・今どこかの枠で開いている会話はいつも出す＝`UiState::list_shows`）。
//!   ただし「星の会話を一番上に」で星の群へ抜けた会話も、プロジェクトの会話としてタブに出す（星はタブの並びを変えない）。
//! - 帯は、出す会話が 2 本以上の時だけ。未分類の会話・古いサーバー（`proj` を言わない PC）の会話・つながりが切れた PC の会話の割り当てが分からない時は出さない。
//! - 2 台以上の PC をまたぐプロジェクトの時だけ、タブに PC の短い名前を添える。
//! - 押した事は `TabCmd` で返し、枠の描き終わりに `panes::show` が適用する（描いている間に枠の並びを変えない）。
//! - 全部の AI の会話で同じ（種類の分岐は無い）。

use super::list::is_urgent;
use super::list_group::{self, ListGroup, ListSort, ListView, PcInfo, ProjMember, ProjTarget};
use super::new_session::pick_row;
use super::skin::{ICON_TILE, Icon, Skin};
use super::title::shown_title;
use super::UiState;
use crate::model::*;
use crate::read_store::Unread;
use eframe::egui::{self, Align, Label, Layout, RichText, Sense};
use std::hash::{Hash, Hasher};
use pc_core::i18n::{t, tf};

/// タブ 1 つの幅の上限（点）。これを越える題は「…」で切る。
const TAB_MAX_W: f32 = 220.0;
/// タブに添える PC の短い名前の字数の上限（これを越えたら「…」・「PC」がちょうど入る）。
const PC_SHORT_CHARS: usize = 7;

/// タブ 1 つ（描くのに要る物だけ・所有する形＝描く間に `UiState` を借りたままにしない）。
#[derive(Clone, Debug, PartialEq)]
pub(super) struct TabItem {
    /// 会話の識別子は PC の id と会話の id の組（タブ・メニューの識別子と操作の対象に使う＝並びが変わっても同じ会話）。
    pub pc_id: String,
    pub id: String,
    pub title: String,
    pub state: SessionState,
    pub online: bool,
    pub can_send: bool,
    pub presence: Presence,
    pub unread: Unread,
    /// PC の画面に出す名前（乗せた時の説明に使う）と、タブに添える短い名前。
    pub pc_full: String,
    pub pc_short: String,
    /// その会話を今開いている枠の番（どの枠にも開いていなければ None）。
    pub in_pane: Option<usize>,
}

/// 1 つの枠のタブの帯。
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Strip {
    pub items: Vec<TabItem>,
    /// 2 台以上の PC の会話が入っている（タブに PC の名前を添える）。
    pub several_pcs: bool,
}

/// タブの帯から出る頼み（描き終わってから適用する）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum TabCmd {
    /// この枠の会話をそのタブの会話に替える（別の枠で開いていればそこへフォーカスを移す）。
    Open(String),
    /// 新しい枠で開く（Ctrl＋クリックと同じ）。
    OpenNew(String),
    /// 枠に並べる: この順（押したタブから・末尾の次は先頭）の会話を、まだどの枠にも開いていない物だけ、空いた枠・足せる枠へ。
    Tile(Vec<String>),
}

// ---------------------------------------------------------------- 並び（画面を描かない）

/// その会話がこのプロジェクト（`members`＝この名前を持つ PC のプロジェクト）に入っているか。
pub fn in_members(model: &Model, members: &[ProjMember], s: &Session) -> bool {
    model.projects.get(&s.pc_id).and_then(|pp| pp.assign.get(&s.id)).is_some_and(|pid| members.iter().any(|m| m.pc_id == s.pc_id && m.id == *pid))
}

/// プロジェクトの会話（`keep` で一覧に出す物だけ・群の中と同じ並べる順）。星の会話も入れる（星の群へ抜けた物も）。
pub fn project_rows<'a>(model: &'a Model, members: &[ProjMember], sort: ListSort, keep: &dyn Fn(&Session) -> bool) -> Vec<&'a Session> {
    let sort = ListView { group: ListGroup::Manual, sort, stars_first: false }.effective_with(model.caps.can_meta, true).sort;
    let mut rows: Vec<&Session> = model.sessions.iter().filter(|s| keep(s) && in_members(model, members, s)).collect();
    list_group::sort_rows(&mut rows, sort);
    rows
}

/// その会話が入っているプロジェクトの会話（無ければ空＝未分類・割り当てが分からない）。
pub fn rows_with<'a>(model: &'a Model, targets: &[ProjTarget], sid: &str, sort: ListSort, keep: &dyn Fn(&Session) -> bool) -> Vec<&'a Session> {
    let Some(s) = model.session(sid) else { return Vec::new() };
    let Some(t) = list_group::current_target(model, targets, s) else { return Vec::new() };
    project_rows(model, &t.members, sort, keep)
}

/// 見出しの「開く」で開く会話: プロジェクトの（`keep` で出す）会話のうち、一番新しく動いた物（ピン留めでも並びの先頭でもない）。
/// 最後に動いた時刻が同じ時は、一覧（`sort` の並べる順）で先に来る方。
pub fn newest_in<'a>(model: &'a Model, members: &[ProjMember], sort: ListSort, keep: &dyn Fn(&Session) -> bool) -> Option<&'a str> {
    let mut best: Option<&Session> = None;
    for s in project_rows(model, members, sort, keep) {
        if best.is_none_or(|b| s.last_ms > b.last_ms) {
            best = Some(s);
        }
    }
    best.map(|s| s.id.as_str())
}

/// PC の短い名前（先頭 `PC_SHORT_CHARS` 字・越えたら「…」）。
pub(super) fn short_pc(name: &str) -> String {
    let head: String = name.chars().take(PC_SHORT_CHARS).collect();
    if name.chars().count() > PC_SHORT_CHARS { format!("{head}…") } else { head }
}

/// 枠ごとのタブの帯（枠の数と同じ長さ・出さない枠は None）。一覧を作る時と同じ材料から、描く前に 1 度だけ作る。
pub(super) fn build(model: &Model, st: &UiState) -> Vec<Option<Strip>> {
    let n = st.panes.list.len();
    if !model.proj_usable() || st.panes.list.iter().all(|p| p.sid.is_none()) {
        return vec![None; n];
    }
    let pcs: Vec<PcInfo> = st.ordered_pcs(model).into_iter().map(|p| PcInfo { id: p.id.clone(), name: st.pc_label(model, &p.id), connected: p.link == PcLink::Connected }).collect();
    let targets = list_group::project_targets(model, &pcs);
    let sort = st.list_view().sort;
    let keep = |s: &Session| st.list_shows(model, s);
    st.panes.list.iter().map(|p| p.sid.as_deref().and_then(|sid| strip_for(model, st, &targets, sort, &keep, sid))).collect()
}

fn strip_for(model: &Model, st: &UiState, targets: &[ProjTarget], sort: ListSort, keep: &dyn Fn(&Session) -> bool, sid: &str) -> Option<Strip> {
    let rows = rows_with(model, targets, sid, sort, keep);
    if rows.len() < 2 || !rows.iter().any(|s| s.id == sid) {
        return None;
    }
    let several_pcs = rows.iter().any(|s| s.pc_id != rows[0].pc_id);
    let items = rows
        .iter()
        .map(|s| {
            let pc_full = st.pc_label(model, &s.pc_id);
            TabItem {
                pc_id: s.pc_id.clone(),
                id: s.id.clone(),
                title: shown_title(s),
                state: s.state,
                online: s.online,
                can_send: super::mark::can_send(model, s, st.selected() == Some(s.id.as_str())),
                presence: s.presence.clone(),
                unread: st.reads.unread_for_list(&s.id, s.last_ms, model.detail(&s.id)),
                pc_short: short_pc(&pc_full),
                pc_full,
                in_pane: st.panes_index_of(&s.id),
            }
        })
        .collect();
    Some(Strip { items, several_pcs })
}

/// 「枠に並べる」の順: 押したタブ（`k` 番目）から並びの順に、末尾の次は先頭へ折り返し、まだどの枠にも開いていない会話だけ。
pub(super) fn tile_order(items: &[TabItem], k: usize) -> Vec<String> {
    let k = k.min(items.len());
    items[k..].iter().chain(items[..k].iter()).filter(|i| i.in_pane.is_none()).map(|i| i.id.clone()).collect()
}

// ---------------------------------------------------------------- 描く

/// タブの帯の高さ（点・押せる高さ＋上下の余白）。
pub(super) fn band_height(skin: &Skin) -> f32 {
    skin.hit().max(ICON_TILE) + skin.sp(8.0)
}

/// 枠の上に、タブの帯を出す（`pui` の上に積む）。押した事を返す。`new_blocked` は枠を足せない訳（足せるなら None）。
pub(super) fn show_panel(pui: &mut egui::Ui, skin: &Skin, strip: &Strip, uid: u64, current: &str, new_blocked: Option<&str>) -> Option<TabCmd> {
    egui::Panel::top(("pane_tabs", uid)).frame(egui::Frame::NONE).resizable(false).exact_size(band_height(skin)).show(pui, |ui| band(ui, skin, strip, uid, current, new_blocked)).inner
}

/// 字の幅（点）。
fn text_w(ui: &egui::Ui, text: &str, font: &egui::FontId) -> f32 {
    ui.painter().layout_no_wrap(text.to_owned(), font.clone(), egui::Color32::PLACEHOLDER).size().x
}

/// 未読の印の幅の見積もり（`Skin::unread_chip` と同じ形）。
fn chip_w(ui: &egui::Ui, unread: Unread, small: &egui::FontId) -> f32 {
    match unread {
        Unread::None => 0.0,
        Unread::Dot => 12.0,
        Unread::Count(n) => (text_w(ui, &if n > 99 { "99+".to_owned() } else { n.to_string() }, small) + 12.0).max(22.0),
    }
}

/// タブ 1 つの幅（題の長さで決め・上限で切る）。
fn tab_width(ui: &egui::Ui, skin: &Skin, it: &TabItem, several: bool) -> f32 {
    let (body, small) = (egui::TextStyle::Body.resolve(ui.style()), egui::TextStyle::Small.resolve(ui.style()));
    let gap = skin.sp(4.0);
    let mark_w = super::mark::size_for(ui.fonts_mut(|f| f.row_height(&body)));
    let mut w = skin.sp(8.0) * 2.0 + mark_w + gap + text_w(ui, &it.title, &body) + 2.0;
    if several {
        w += text_w(ui, &it.pc_short, &small) + gap;
    }
    let chip = chip_w(ui, it.unread, &small);
    if chip > 0.0 {
        w += chip + gap;
    }
    if is_urgent(it.state) {
        w += text_w(ui, "!", &small) + gap;
    }
    w.min(skin.sp(TAB_MAX_W))
}

/// 帯の自動で送る覚え（枠ごと・描くたびに更新する）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Reveal {
    /// 今のタブ・並び・帯の幅の署名（変わったら必ず今のタブを見える位置へ送る）。
    sig: u64,
    /// タブの幅（題・未読・文字の大きさで決まる）の署名（変わった時は、利用者が手で送っていなければ送り直す）。
    wsig: u64,
    /// 前の描きの終わりの送り量（点）。
    off: f32,
    /// 利用者が手で帯を送った（次に今のタブか並びが変わるまで、幅の変わりでは戻さない）。
    manual: bool,
}

/// 今のタブ（`k` 番目）が、見える幅 `view_w` の中に入る最小の送り量。もう見えていれば `cur` のまま。幅は計算済みのタブの幅。
fn reveal_offset(widths: &[f32], gap: f32, k: usize, view_w: f32, cur: f32) -> f32 {
    let left = widths[..k.min(widths.len())].iter().sum::<f32>() + gap * k as f32;
    let right = left + widths.get(k).copied().unwrap_or(0.0);
    if left < cur {
        left.max(0.0)
    } else if right > cur + view_w {
        (right - view_w).max(0.0)
    } else {
        cur
    }
}

/// 会話（PC と id）で決まる子の画面の識別子。egui の自動の識別子は並びの位置で決まり（`push_id` でも変わらない）、並びが変わると別の会話の物になるので、位置によらない識別子を明示する。
fn stable_scope(ui: &egui::Ui, kind: &str, it: &TabItem) -> egui::UiBuilder {
    egui::UiBuilder::new().scope_id(ui.scope_id().with((kind, it.pc_id.as_str(), it.id.as_str())))
}

fn hash_of(v: impl Hash) -> u64 {
    let mut hs = std::collections::hash_map::DefaultHasher::new();
    v.hash(&mut hs);
    hs.finish()
}

fn band(ui: &mut egui::Ui, skin: &Skin, strip: &Strip, uid: u64, current: &str, new_blocked: Option<&str>) -> Option<TabCmd> {
    let h = skin.hit().max(ICON_TILE);
    let avail = ui.available_width();
    let gap = skin.sp(2.0);
    let widths: Vec<f32> = strip.items.iter().map(|it| tab_width(ui, skin, it, strip.several_pcs)).collect();
    let total = widths.iter().sum::<f32>() + gap * strip.items.len().saturating_sub(1) as f32;
    let overflow = total > avail;
    let cur_k = strip.items.iter().position(|i| i.id == current);
    // 今のタブは、並び・ウィンドウの幅が変わった時は必ず見える位置へ送る。タブの幅（題・未読・文字の大きさ）が変わった時は、利用者が手で送っていなければ送り直す
    let key = ui.scope_id().with(("tab_reveal", uid));
    let prev: Reveal = ui.data(|d| d.get_temp::<Reveal>(key)).unwrap_or_default();
    let sig = hash_of((current, avail as i32, strip.items.iter().map(|i| (i.pc_id.as_str(), i.id.as_str())).collect::<Vec<_>>()));
    let wsig = hash_of(widths.iter().map(|w| w.round() as i32).collect::<Vec<_>>());
    let force = prev.sig != sig;
    let follow = force || (prev.wsig != wsig && !prev.manual);
    let mut cmd: Option<TabCmd> = None;
    let mut next = Reveal { sig, wsig, off: prev.off, manual: if force { false } else { prev.manual } };
    ui.add_space(skin.sp(4.0));
    ui.allocate_ui_with_layout(egui::vec2(avail, h), Layout::right_to_left(Align::Center), |ui| {
        if overflow {
            if let Some(c) = more_menu(ui, skin, strip, current) {
                cmd = Some(c);
            }
        }
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            // 縦のホイールでも横に送れる（送れる向きが 1 つだけの帯）
            ui.style_mut().always_scroll_the_only_direction = true;
            let view_w = ui.available_width();
            let mut area = skin.hscroll().id_salt(("tabs_scroll", uid)).auto_shrink([false, false]).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
            let mut commanded = false;
            if let (true, Some(k)) = (follow, cur_k) {
                let to = reveal_offset(&widths, gap, k, view_w, prev.off);
                if (to - prev.off).abs() > 0.5 || force {
                    area = area.horizontal_scroll_offset(to);
                    commanded = true;
                }
            }
            let out = skin.scroll(ui, area, |ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (k, it) in strip.items.iter().enumerate() {
                    // タブ・右クリックの一覧の識別子は会話（PC と id）で持つ＝並びが変わっても、押した（開いた）会話のまま
                    ui.scope_builder(stable_scope(ui, "tab", it), |ui| {
                        let is_current = it.id == current;
                        let resp = tab(ui, skin, it, is_current, widths[k], h, strip.several_pcs);
                        if resp.clicked() && !is_current {
                            let new_pane = ui.input(|i| i.modifiers.ctrl || i.modifiers.command);
                            cmd = Some(if new_pane { TabCmd::OpenNew(it.id.clone()) } else { TabCmd::Open(it.id.clone()) });
                        }
                        resp.context_menu(|ui| {
                            ui.set_min_width(skin.sp(220.0));
                            // 押した会話から数える（並びが変わっても、この会話の次から）
                            let order = tile_order(&strip.items, strip.items.iter().position(|x| x.pc_id == it.pc_id && x.id == it.id).unwrap_or(k));
                            if pick_row(skin, ui, !order.is_empty(), false, t("tabs.to_panes")).clicked() {
                                cmd = Some(TabCmd::Tile(order));
                                ui.close();
                            }
                            // 枠を足せない時（4 枚・幅が足りない）は灰色にして訳を添える（もう枠に開いている会話は、その枠へフォーカスが移るだけなので押せる）
                            let blocked = if it.in_pane.is_some() { None } else { new_blocked };
                            let r = pick_row(skin, ui, blocked.is_none(), false, t("tabs.new_pane"));
                            if let Some(why) = blocked {
                                r.on_disabled_hover_text(why);
                                ui.add(Label::new(RichText::new(why).small().color(skin.text_faint)).wrap());
                            } else if r.clicked() {
                                cmd = Some(TabCmd::OpenNew(it.id.clone()));
                                ui.close();
                            }
                        });
                    });
                }
            });
            let off = out.state.clamped_offset().x;
            let max_off = (out.content_size.x - out.inner_rect.width()).max(0.0);
            // 送っていないのに送り量が動いた（端で止まった分ではない）＝利用者が手で送った
            if !commanded && (off - prev.off).abs() > 0.5 && off < max_off - 0.5 {
                next.manual = true;
            }
            next.off = off;
        });
    });
    ui.data_mut(|d| d.insert_temp(key, next));
    ui.add_space(skin.sp(4.0));
    cmd
}

/// 端の「⋯」: はみ出した時に、プロジェクトの会話を一覧で出して選べる（選んだ会話に替える）。2 台以上の PC をまたぐ時は、PC の短い名前を添える。
fn more_menu(ui: &mut egui::Ui, skin: &Skin, strip: &Strip, current: &str) -> Option<TabCmd> {
    let btn = skin.icon_tile(ui, true, None, Icon::More, t("tabs.list")).on_hover_text(t("tabs.list_hover"));
    let mut cmd = None;
    egui::Popup::menu(&btn).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        ui.set_min_width(skin.sp(260.0));
        skin.scroll(ui, egui::ScrollArea::vertical().max_height(skin.sp(360.0)).auto_shrink([true, true]), |ui| {
            for it in &strip.items {
                // 行の識別子も会話で持つ（並びが変わっても、押した会話が開く）
                ui.scope_builder(stable_scope(ui, "more", it), |ui| {
                    if pick_row(skin, ui, true, it.id == current, &more_label(it, strip.several_pcs)).clicked() {
                        if it.id != current {
                            cmd = Some(TabCmd::Open(it.id.clone()));
                        }
                        ui.close();
                    }
                });
            }
        });
    });
    cmd
}

/// 「⋯」の一覧の 1 行の字: 状態の印・（2 台以上の PC をまたぐ時は PC の短い名前）・題。
pub(super) fn more_label(it: &TabItem, several: bool) -> String {
    let sym = super::mark::StatusMark::of(it.state, it.online).emoji();
    if several { format!("{sym} {} {}", it.pc_short, it.title) } else { format!("{sym} {}", it.title) }
}

/// タブ 1 つ。今のタブは地と下の線で強める・乗せると薄い地。右に未読・要対応の印。押せる範囲はタブ全体。
fn tab(ui: &mut egui::Ui, skin: &Skin, it: &TabItem, current: bool, w: f32, h: f32, several: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, h), Sense::click());
    let name = tf("tabs.tab_label", &[("title", &(it.title).to_string()), ("state", &(it.state.label()).to_string())]);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, current, &name));
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(format!("{}\n{}", it.title, it.pc_full));
    if ui.is_rect_visible(rect) {
        let r = egui::CornerRadius::same(skin.rounding);
        let p = ui.painter();
        if current || resp.is_pointer_button_down_on() {
            p.rect_filled(rect, r, skin.accent_soft);
        } else if resp.hovered() {
            p.rect_filled(rect, r, skin.hover_fill());
        }
        if current {
            let line = egui::Rect::from_min_max(egui::pos2(rect.left() + skin.sp(4.0), rect.bottom() - 2.0), egui::pos2(rect.right() - skin.sp(4.0), rect.bottom()));
            p.rect_filled(line, egui::CornerRadius::ZERO, skin.accent);
        }
        if resp.has_focus() {
            p.rect_stroke(rect, r, egui::Stroke::new(2.0, skin.accent), egui::StrokeKind::Inside);
        }
    }
    // 中身は子の画面に（右の印を先に置き、残りに状態の点・PC の名前・題）
    let inner = rect.shrink2(egui::vec2(skin.sp(8.0), 0.0));
    let mut cui = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(Layout::right_to_left(Align::Center)));
    cui.set_clip_rect(rect.intersect(ui.clip_rect()));
    cui.spacing_mut().item_spacing.x = skin.sp(4.0);
    cui.style_mut().interaction.selectable_labels = false;
    match it.unread {
        Unread::Count(n) => {
            skin.unread_chip(&mut cui, Some(n), &tf("list.unread_n", &[("n", &(n).to_string())]));
        }
        Unread::None => {}
        Unread::Dot => {
            skin.unread_chip(&mut cui, None, t("list.unread_some"));
        }
    }
    if is_urgent(it.state) {
        cui.add(Label::new(RichText::new("!").small().strong().color(skin.accent_text)));
    }
    let (main, muted) = if current { (skin.text_main, skin.text_main) } else { (skin.text_muted, skin.text_faint) };
    cui.with_layout(Layout::left_to_right(Align::Center), |ui| {
        let body = egui::TextStyle::Body.resolve(ui.style());
        let size = super::mark::size_for(ui.fonts_mut(|f| f.row_height(&body)));
        let status = super::mark::StatusMark::of(it.state, it.online);
        super::mark::show(ui, skin, status, size, None, &super::mark::tip(status, &it.presence, it.can_send));
        if several {
            ui.add(Label::new(RichText::new(&it.pc_short).small().color(muted)));
        }
        let title = RichText::new(&it.title).color(main);
        ui.add(Label::new(if current { title.strong() } else { title }).truncate());
    });
    resp
}

#[cfg(test)]
mod tests {
    use super::*;
    use SessionState::*;

    fn s(id: &str, pc: &str, state: SessionState, last_ms: i64) -> Session {
        Session { id: id.into(), pc_id: pc.into(), title: id.into(), ai: AiKind::Claude, state, preview: String::new(), last_ms, model: None, effort: None, starred: false, online: true, presence: Default::default(), keepalive: Default::default(), alias: None, can_alias: false, meta: None }
    }

    fn pp(list: &[(&str, &str)], assign: &[(&str, &str)]) -> PcProjects {
        PcProjects {
            list: list.iter().map(|(i, n)| ProjectItem { id: (*i).into(), name: (*n).into() }).collect(),
            assign: assign.iter().map(|(l, p)| ((*l).into(), (*p).into())).collect(),
            live: true,
            blocked: Default::default(),
            ver: Some(1),
            can_order: false,
            can_pin: false,
        }
    }

    /// 自宅（home）に Koto（a・b・c）と空のほか・加工（shop）に同じ名前の koto（d）。e は未分類。
    fn model() -> Model {
        let mut m = Model {
            sessions: vec![s("a", "home", Done, 10), s("b", "home", Working, 30), s("c", "home", Waiting, 20), s("d", "shop", Done, 25), s("e", "home", Done, 99)],
            ..Model::default()
        };
        m.projects.insert("home".into(), pp(&[("h1", "Koto"), ("h2", "他")], &[("a", "h1"), ("b", "h1"), ("c", "h1")]));
        m.projects.insert("shop".into(), pp(&[("s1", "koto")], &[("d", "s1")]));
        m
    }

    fn pcs() -> Vec<PcInfo> {
        vec![PcInfo { id: "home".into(), name: "自宅メインPC".into(), connected: true }, PcInfo { id: "shop".into(), name: "加工端末".into(), connected: true }]
    }

    fn ids(rows: &[&Session]) -> Vec<String> {
        rows.iter().map(|r| r.id.clone()).collect()
    }

    #[test]
    fn the_tabs_are_the_group_in_the_list_order_across_pcs_and_unclassified_has_none() {
        let m = model();
        let targets = list_group::project_targets(&m, &pcs());
        let all = |_: &Session| true;
        // 最近動いた順（新しい物が先）: b(30)・d(25)・c(20)・a(10)。同じ名前（Koto・koto）は 1 つの群で PC をまたぐ
        assert_eq!(ids(&rows_with(&m, &targets, "a", ListSort::Recent, &all)), ["b", "d", "c", "a"]);
        assert_eq!(ids(&rows_with(&m, &targets, "d", ListSort::Recent, &all)), ["b", "d", "c", "a"], "どのタブからでも同じ並び");
        // 名前順・要対応が先
        assert_eq!(ids(&rows_with(&m, &targets, "a", ListSort::Name, &all)), ["a", "b", "c", "d"]);
        assert_eq!(ids(&rows_with(&m, &targets, "a", ListSort::Urgent, &all)), ["c", "b", "d", "a"]);
        // 未分類の会話・知らない会話は空
        assert!(rows_with(&m, &targets, "e", ListSort::Recent, &all).is_empty());
        assert!(rows_with(&m, &targets, "nobody", ListSort::Recent, &all).is_empty());
    }

    #[test]
    fn offline_rows_follow_the_list_filter_and_a_starred_row_stays_a_tab() {
        let mut m = model();
        m.sessions[1].online = false; // b だけオフライン
        m.sessions[3].starred = true; // d は星（一覧では星の群へ抜けるが、タブには出す）
        let targets = list_group::project_targets(&m, &pcs());
        // 隠す規則は一覧と同じ（keep）: b を隠せば出ない・今開いている会話（keep が通す）は出る
        let hide_b = |x: &Session| x.id != "b";
        assert_eq!(ids(&rows_with(&m, &targets, "a", ListSort::Recent, &hide_b)), ["d", "c", "a"]);
        assert_eq!(ids(&rows_with(&m, &targets, "a", ListSort::Recent, &|_: &Session| true)), ["b", "d", "c", "a"]);
        // 作った順は素性が無いサーバーでは最近動いた順へ寄る
        assert_eq!(ids(&rows_with(&m, &targets, "a", ListSort::Created, &|_: &Session| true)), ["b", "d", "c", "a"]);
    }

    #[test]
    fn the_strip_needs_two_tabs_and_names_the_pc_only_when_it_crosses_pcs() {
        let mut m = model();
        m.pcs = vec![Pc { id: "home".into(), name: "自宅メインPC".into(), link: PcLink::Connected }, Pc { id: "shop".into(), name: "加工端末".into(), link: PcLink::Connected }];
        let st = UiState::new(Some("a".into()));
        let strips = build(&m, &st);
        let strip = strips[0].as_ref().expect("2 本以上なら帯");
        assert!(strip.several_pcs);
        assert_eq!(strip.items.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), ["b", "d", "c", "a"]);
        assert_eq!(strip.items[1].pc_short, "加工端末");
        assert_eq!(strip.items[0].pc_short, "自宅メインPC", "7 字ちょうどはそのまま");
        assert_eq!(strip.items[3].in_pane, Some(0), "枠に開いている会話の印");
        assert_eq!(strip.items[0].in_pane, None);
        // 1 台の PC の中だけなら PC の名前は添えない
        m.projects.get_mut("shop").unwrap().assign.clear();
        let strip = build(&m, &st)[0].clone().expect("home の 3 本");
        assert!(!strip.several_pcs);
        assert_eq!(strip.items.len(), 3);
        // 1 本だけ（残りをオフラインで隠す）なら帯は出ない・未分類の会話でも出ない
        m.sessions[1].online = false;
        m.sessions[2].online = false;
        assert!(build(&m, &st)[0].is_none());
        assert!(build(&m, &UiState::new(Some("e".into())))[0].is_none());
        // 古いサーバー（プロジェクトを言わない）では出さない
        m.projects.clear();
        assert!(build(&m, &st)[0].is_none());
    }

    #[test]
    fn short_pc_names_are_cut_at_seven_chars() {
        assert_eq!(short_pc("加工端末"), "加工端末");
        assert_eq!(short_pc("自宅メインPC"), "自宅メインPC");
        assert_eq!(short_pc("工場サーバーの管理用"), "工場サーバーの…");
    }

    #[test]
    fn tile_order_starts_at_the_pressed_tab_wraps_and_skips_conversations_already_in_a_pane() {
        let item = |id: &str, in_pane: Option<usize>| TabItem { pc_id: String::new(), id: id.into(), title: id.into(), state: Done, online: true, can_send: true, presence: Presence::default(), unread: Unread::None, pc_full: String::new(), pc_short: String::new(), in_pane };
        let items = vec![item("t1", None), item("t2", Some(0)), item("t3", None), item("t4", None)];
        assert_eq!(tile_order(&items, 0), ["t1", "t3", "t4"]);
        assert_eq!(tile_order(&items, 2), ["t3", "t4", "t1"], "末尾まで行ったら先頭へ戻る");
        assert_eq!(tile_order(&items, 1), ["t3", "t4", "t1"], "押したタブがもう開いていれば飛ばす");
        assert_eq!(tile_order(&items, 3), ["t4", "t1", "t3"]);
    }

    #[test]
    fn the_newest_conversation_ignores_pins_and_the_list_order() {
        let m = model();
        let targets = list_group::project_targets(&m, &pcs());
        let members = &targets[0].members;
        let all = |_: &Session| true;
        assert_eq!(newest_in(&m, members, ListSort::Recent, &all), Some("b"));
        assert_eq!(newest_in(&m, members, ListSort::Name, &all), Some("b"), "並べる順が違っても一番新しい物");
        assert_eq!(newest_in(&m, members, ListSort::Recent, &|x: &Session| x.id != "b"), Some("d"));
        assert_eq!(newest_in(&m, &targets[1].members, ListSort::Recent, &all), None, "空のプロジェクトは None（灰色）");
    }

    #[test]
    fn a_tie_in_the_last_activity_goes_to_the_one_the_list_shows_first() {
        // x（題 z）と y（題 a）は同じ時刻。名前順の一覧では y が先・id の順では x が先
        let mut m = Model { sessions: vec![s("x", "home", Done, 50), s("y", "home", Done, 50), s("w", "home", Done, 10)], ..Model::default() };
        m.sessions[0].title = "z".into();
        m.sessions[1].title = "a".into();
        m.projects.insert("home".into(), pp(&[("h1", "Koto")], &[("x", "h1"), ("y", "h1"), ("w", "h1")]));
        let targets = list_group::project_targets(&m, &pcs());
        let members = &targets[0].members;
        let all = |_: &Session| true;
        assert_eq!(newest_in(&m, members, ListSort::Name, &all), Some("y"), "名前順の一覧で先に来る方");
        assert_eq!(newest_in(&m, members, ListSort::Recent, &all), Some("x"), "最近動いた順では同じ時刻は id の順");
    }

    #[test]
    fn the_current_tab_is_brought_into_view_with_the_computed_widths_and_left_alone_when_already_visible() {
        let w = [100.0, 100.0, 100.0, 100.0, 100.0];
        // 幅 250 の帯: 3 番目（200〜300）は右の外 → 右端がちょうど入る位置へ
        assert_eq!(reveal_offset(&w, 0.0, 2, 250.0, 0.0), 50.0);
        // 見えていればそのまま
        assert_eq!(reveal_offset(&w, 0.0, 1, 250.0, 0.0), 0.0);
        assert_eq!(reveal_offset(&w, 0.0, 2, 250.0, 100.0), 100.0);
        // 左の外へ出ていれば左端へ
        assert_eq!(reveal_offset(&w, 0.0, 0, 250.0, 120.0), 0.0);
        // すき間も数える・題が伸びて（幅が変わって）押し出された時も、新しい幅で見える位置へ
        assert_eq!(reveal_offset(&w, 10.0, 2, 250.0, 0.0), 70.0, "左 220・右 320 が見える幅 250 の右端");
        let grown = [100.0, 100.0, 300.0, 100.0, 100.0];
        assert_eq!(reveal_offset(&grown, 0.0, 3, 250.0, 100.0), 350.0, "右端 600 が見える幅 250 の右端に来る位置");
    }

    #[test]
    fn the_end_menu_names_the_pc_only_when_the_project_crosses_pcs() {
        let it = TabItem { pc_id: "p".into(), id: "t".into(), title: "題".into(), state: Done, online: true, can_send: true, presence: Presence::default(), unread: Unread::None, pc_full: "自宅メインPC".into(), pc_short: "自宅メインPC".into(), in_pane: None };
        assert_eq!(more_label(&it, true), format!("{} 自宅メインPC 題", Skin::status_symbol(Done)));
        assert_eq!(more_label(&it, false), format!("{} 題", Skin::status_symbol(Done)));
    }
}
