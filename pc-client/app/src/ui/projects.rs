//! 手で分けるプロジェクト（サーバー・caps `proj`）の画面の部品。画面の言葉は一般の用語（プロジェクト・移動・名前を変更・削除・未分類）。
//!
//! - 会話の行の右クリック「プロジェクトへ移動」（一覧・今入っている所に印・新しいプロジェクト・未分類に戻す）。古いサーバー・つながっていない PC・入れられない会話は灰色＋訳。
//! - 群の見出しの「⋯」（名前を変更・上へ・下へ・削除＝控えめで 2 回押し）。2 台以上の PC の同じ名前の群は、その群を持つ**今つながっている PC にだけ**送る（残りは一言で知らせる）。
//! - 行を見出しへドラッグして移す（`DragRow`）。
//! - 名前を決めるダイアログ（新しいプロジェクト・名前を変更）。
//!
//! 命令の元は `Action::Proj*`（`bridge/proj.rs` が `proj <n> new|ren|up|down|del|move|moveto` にする）。

use super::order::{self, Choice, Confirm, RowItem};
use super::UiState;
use super::archive;
use super::list_group::{self, Group, PcInfo, ProjTarget};
use super::new_session::pick_row;
use super::skin::{BtnRole, Edge, Icon, Skin};
use crate::model::*;
use eframe::egui::{self, Key, RichText, TextEdit};
use pc_core::proto::{proj_clean_name, proj_key};
use std::collections::HashMap;
use pc_core::i18n::{t, tf};

/// 行をドラッグしている間の荷物（会話の id）。
#[derive(Clone, Debug, PartialEq)]
pub(super) struct DragRow(pub String);

/// 名前の字の訳。
fn name_rule() -> &'static str {
    t("proj.name_rule")
}
fn name_same() -> &'static str {
    t("proj.name_same")
}

/// プロジェクトの画面の状態（開いているダイアログ・削除を 1 度押した群）。
#[derive(Default)]
pub(crate) struct ProjUi {
    dialog: Option<Dialog>,
    /// 削除を 1 度押した群の鍵（もう 1 度押すと削除・メニューを閉じたら戻す）。
    armed: Option<String>,
    /// PC ごとに、画面が見た「プロジェクトを削除して会話をアーカイブ」の `stale` の回数（増えた時だけ、件数を出し直して聞き直す）。
    stale_seen: HashMap<String, u64>,
    /// 「≡」で持ち上げている群の鍵（並べ替えのドラッグ中）。
    order_drag: Option<String>,
    /// 今のコマで描いた群の縦の範囲（一覧が描く度に作り直す・`order_finish` が落とす位置を決める）。
    pub(super) spans: Vec<GroupSpan>,
}

impl ProjUi {
    /// 名前のダイアログを開いているか（試験が見る）。
    #[cfg(test)]
    pub(crate) fn dialog_open(&self) -> bool {
        self.dialog.is_some()
    }
}

struct Dialog {
    kind: Kind,
    name: String,
    focus: bool,
}

enum Kind {
    /// 新しいプロジェクト（`pc_id` のサーバーへ・`session` があれば作ってそのまま入れる）。
    New { pc_id: String, session: Option<String> },
    /// 名前を変更（`targets`＝その群を持つ今つながっている PC の (PC の id, プロジェクトの番号)）。
    Rename { targets: Vec<(String, String)> },
    /// プロジェクトを削除して会話をアーカイブする確かめ（`targets`＝その群を持つ今つながっている PC の (PC の id, プロジェクトの番号)・名前は `Dialog::name`）。
    /// 件数は描く度にモデルから数える（`stale` で版が変わっていたら、出し直した件数で聞き直す）。
    DeleteAll { targets: Vec<(String, String)> },
}

impl UiState {
    /// 新しいプロジェクトの名前を決めるダイアログを開く。`session` があればその会話の PC に作って入れる・無ければ（分け方のパネルの「新しいプロジェクト」）今つながっている最初の PC に作る。
    pub(super) fn open_proj_new(&mut self, model: &Model, session: Option<&str>) {
        let pc_id = match session {
            Some(sid) => model.session(sid).map(|s| s.pc_id.clone()),
            None => {
                // 設定の PC の並びで、今つながっていて proj を言う最初の PC（登録の表に無い PC は後ろ）
                let mut ids: Vec<String> = self.ordered_pcs(model).into_iter().map(|p| p.id.clone()).collect();
                let mut extra: Vec<&String> = model.projects.keys().filter(|k| !ids.contains(k)).collect();
                extra.sort();
                ids.extend(extra.into_iter().cloned());
                ids.into_iter().find(|id| model.projects.get(id).is_some_and(|x| x.live))
            }
        };
        let Some(pc_id) = pc_id else {
            self.notice = Some(t("proj.cant_create").to_owned());
            return;
        };
        self.proj_ui.dialog = Some(Dialog { kind: Kind::New { pc_id, session: session.map(str::to_owned) }, name: String::new(), focus: true });
    }

    /// プロジェクトの画面（ダイアログ）の状態を試験に見せる。
    #[cfg(test)]
    pub(crate) fn proj_ui(&self) -> &ProjUi {
        &self.proj_ui
    }
}

/// 分け方のパネルの「新しいプロジェクト」（プロジェクト別を選んでいる時だけ出す）。
pub(super) fn new_button(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState) {
    let live = model.projects.values().any(|p| p.live);
    let r = pick_row(skin, ui, live, false, t("proj.new_plus"));
    let r = if live { r } else { r.on_disabled_hover_text(t("proj.cant_create")) };
    if r.clicked() {
        st.open_proj_new(model, None);
        ui.close();
    }
}

/// 移す: その会話の PC にそのプロジェクトがあれば番号で（`move`）・無ければ名前で（`moveto`＝サーバーが作って入れる）。
fn move_to(st: &mut UiState, s: &Session, t: &ProjTarget) {
    match t.id_on(&s.pc_id) {
        Some(id) => st.push(Action::ProjMove { session: s.id.clone(), to: Some(id.to_owned()) }),
        None => st.push(Action::ProjMoveTo { session: s.id.clone(), name: t.name.clone() }),
    }
}

/// 会話の行の右クリックのメニュー（行の応答に付ける）。並びは `order::ROW_MENU`（群の間に区切り線）。
pub(super) fn row_menu(skin: &Skin, model: &Model, st: &mut UiState, pcs: &[PcInfo], resp: &egui::Response, s: &Session) {
    resp.context_menu(|ui| {
        ui.set_min_width(skin.sp(220.0));
        let shown = |item: RowItem| match item {
            RowItem::OpenTab | RowItem::OpenWindow | RowItem::Pin => true,
            // アーカイブした会話はプロジェクトへ移せない（戻すと元のプロジェクトへ入る）
            RowItem::Move => !model.is_archived(s),
            // 会話の呼び名（Wa-Ai の表示だけ・サーバーが caps `alias` を言う PC の会話だけ）
            RowItem::Rename => s.can_alias,
            // 裏の会話の「自動で再起動」（サーバーが caps `keepalive` を言い、裏の会話の時だけ）
            RowItem::Keepalive => s.keepalive != crate::model::KeepAlive::Unavailable,
            // アーカイブ（サーバーが arch を言う PC の会話だけ）
            RowItem::Archive => !matches!(model.arch_menu(s), ArchMenu::Hidden),
        };
        let mut drawn = false;
        for group in order::ROW_MENU {
            let items: Vec<RowItem> = group.iter().copied().filter(|&i| shown(i)).collect();
            if items.is_empty() {
                continue;
            }
            if drawn {
                ui.separator();
            }
            drawn = true;
            for item in items {
                row_menu_item(ui, skin, model, st, pcs, s, item);
            }
        }
    });
}

fn row_menu_item(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState, pcs: &[PcInfo], s: &Session, item: RowItem) {
    match item {
        // 新しいタブ（枠）・新しいウィンドウで開く。どの種類の会話にも出す
        RowItem::OpenTab => {
            if pick_row(skin, ui, true, false, t("list.open_tab")).on_hover_text(t("list.open_tab_hover")).clicked() {
                st.settings_open = false;
                st.open_in_new_pane(s.id.clone());
                ui.close();
            }
        }
        RowItem::OpenWindow => {
            if pick_row(skin, ui, true, false, t("list.open_window")).on_hover_text(t("float.open_hover")).clicked() {
                st.settings_open = false;
                st.open_in_window(ui.ctx(), s.id.clone());
                ui.close();
            }
        }
        // ピン留め（一番上の「ピン留め」の群に入れ、オフラインでもいつも出す・サーバーが覚える。古いサーバーではこの PC だけの覚え）
        RowItem::Pin => {
            let pinned = st.pinned(model, s);
            if pick_row(skin, ui, true, false, if pinned { t("proj.unpin") } else { t("proj.pin") }).clicked() {
                st.set_pin(model, s, !pinned);
                ui.close();
            }
        }
        RowItem::Move => {
            // 古いサーバー・つながっていない PC・入れられない会話: 項目を灰色にして訳を出す
            if let Some(why) = model.proj_move_block(&s.id) {
                pick_row(skin, ui, false, false, t("proj.move_to")).on_disabled_hover_text(why);
                ui.add(egui::Label::new(RichText::new(why).small().color(skin.text_faint)).wrap());
                return;
            }
            // 移し先の名前の並びは長くなる＝下の段に。行の見た目はほかの行と同じで、右の端に下の段の印
            let row = pick_row(skin, ui, true, false, t("proj.move_to"));
            let mark = egui::pos2(row.rect.right() - 10.0, row.rect.center().y);
            ui.painter().text(mark, egui::Align2::CENTER_CENTER, "▸", egui::TextStyle::Body.resolve(ui.style()), skin.text_muted);
            egui::containers::menu::SubMenu::default().show(ui, &row, |ui| {
                ui.set_min_width(skin.sp(220.0));
                let targets = list_group::project_targets(model, pcs);
                let current = list_group::current_target(model, &targets, s).map(|t| t.key.clone());
                for t in targets.iter().filter(|t| !t.is_pin()) {
                    if pick_row(skin, ui, true, current.as_deref() == Some(t.key.as_str()), &t.name).clicked() {
                        move_to(st, s, t);
                    }
                }
                if pick_row(skin, ui, true, false, t("proj.new_dots")).clicked() {
                    st.open_proj_new(model, Some(&s.id));
                }
                if pick_row(skin, ui, current.is_some(), false, t("proj.to_unsorted")).clicked() {
                    st.push(Action::ProjMove { session: s.id.clone(), to: None });
                }
            });
        }
        RowItem::Rename => {
            if pick_row(skin, ui, true, s.alias.is_some(), t("alias.menu")).on_hover_text(t("alias.menu_hover")).clicked() {
                st.open_alias(s);
                ui.close();
            }
        }
        RowItem::Keepalive => {
            let on = s.keepalive == crate::model::KeepAlive::On;
            if pick_row(skin, ui, true, on, t("ka.menu")).on_hover_text(t("ka.menu_hover")).clicked() {
                st.push(Action::SetKeepalive { session: s.id.clone(), on: !on });
                ui.close();
            }
        }
        RowItem::Archive => archive::row_item(skin, ui, model, st, s),
    }
}

/// 群の見出しの位置（上へ・下へを出せるか）。
#[derive(Clone, Copy, Debug)]
pub(super) struct HeadPos {
    pub first: bool,
    pub last: bool,
}

/// つながっていない PC の分を送れなかった事を一言で知らせる。
fn note_skipped(st: &mut UiState, model: &Model, g: &Group<'_>) {
    let Some(pg) = &g.proj else { return };
    let down: Vec<String> = pg.members.iter().filter(|m| !m.live).map(|m| st.pc_label(model, &m.pc_id)).collect();
    if !down.is_empty() {
        st.notice = Some(tf("proj.down_pcs", &[("pcs", &(down.join(t("common.list_sep"))).to_string())]));
    }
}

/// 見出しの「開く」の字と押せる範囲（「⋯」の左）。`rect` は見出しの行の範囲。
fn open_geometry(ui: &egui::Ui, skin: &Skin, rect: egui::Rect) -> (std::sync::Arc<egui::Galley>, egui::Rect) {
    let side = rect.height().clamp(20.0, 28.0);
    let font = egui::TextStyle::Small.resolve(ui.style());
    let galley = ui.painter().layout_no_wrap(t("proj.open").to_owned(), font, skin.text_faint);
    let w = galley.size().x + skin.sp(14.0);
    let right = rect.right() - side - 2.0 - skin.sp(2.0);
    let at = egui::Rect::from_center_size(egui::pos2(right - w / 2.0, rect.center().y), egui::vec2(w, side));
    (galley, at)
}

/// 見出しの右端に置く「開く」「⋯」が取る幅（点・名前を描く幅から引く）。ボタンの出ない群（未分類・プロジェクト別でない群）は 0。
/// `grip`＝「≡」も出す群か（`grip_on`）。
pub(super) fn heading_reserved(ui: &egui::Ui, skin: &Skin, g: &Group<'_>, rect: egui::Rect, grip: bool) -> f32 {
    if !g.proj.as_ref().is_some_and(|p| !p.unclassified) {
        return 0.0;
    }
    let (_, at) = open_geometry(ui, skin, rect);
    let left = if grip { grip_rect(skin, rect, at).left() } else { at.left() };
    rect.right() - left + skin.sp(4.0)
}

/// 見出しの「≡」（並べ替えの持ち手）を出す群か: プロジェクト別の群（未分類を除く）で、群を持つ PC のどれかが手で並べ替えられる（サーバーが caps `projo`）・今つながっている。
pub(super) fn grip_on(model: &Model, g: &Group<'_>) -> bool {
    g.proj.as_ref().is_some_and(|p| !p.unclassified && !list_group::is_pin(&p.members) && p.members.iter().any(|m| m.live && model.projects.get(&m.pc_id).is_some_and(|pp| pp.can_order)))
}

/// 「≡」の押せる範囲（「開く」の左）。
fn grip_rect(skin: &Skin, rect: egui::Rect, open_at: egui::Rect) -> egui::Rect {
    let side = rect.height().clamp(20.0, 28.0);
    egui::Rect::from_center_size(egui::pos2(open_at.left() - side / 2.0 - skin.sp(2.0), rect.center().y), egui::vec2(side, side))
}

/// 群 1 つの縦の範囲（並べ替えのドラッグで落とす位置を決める・描いた順に `ProjUi::spans` へ積む）。
#[derive(Clone, Debug, PartialEq)]
pub(super) struct GroupSpan {
    pub key: String,
    /// 見出しの上（点）。落とす位置の線は、この上に引く。
    pub top: f32,
    /// 見出しの縦の真ん中。ポインターがこれより上なら、その群の前に入る。
    pub head_mid: f32,
    /// 群（見出しと行）の下。
    pub bottom: f32,
    /// 並べ替えられる群か（プロジェクト別の群で未分類でない物）。未分類はいつも最後で動かさない。
    pub sortable: bool,
}

/// 見出しの「≡」: 押して持ち上げ（ドラッグ）、落とす位置の線が出る。ここでは始めるだけ（落とす・線は `order_finish`）。
pub(super) fn heading_grip(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState, g: &Group<'_>, rect: egui::Rect) {
    if !grip_on(model, g) {
        return;
    }
    let (_, open_at) = open_geometry(ui, skin, rect);
    let at = grip_rect(skin, rect, open_at);
    let r = ui.interact(at, ui.scope_id().with(("proj_grip", &g.key)), egui::Sense::drag()).on_hover_cursor(egui::CursorIcon::Grab).on_hover_text(t("proj.reorder"));
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, t("proj.reorder")));
    let dragging = st.proj_ui.order_drag.as_deref() == Some(g.key.as_str());
    let color = if dragging || r.hovered() { skin.text_main } else { skin.text_faint };
    skin.paint_icon(ui.painter(), Icon::Lines, at.center(), 16.0, color);
    if r.drag_started() {
        st.proj_ui.order_drag = Some(g.key.clone());
    }
}

/// 並べ替えのドラッグの後始末（群を全部描いた後に 1 度呼ぶ）: 落とす位置の線を引き、指を離したら全部の順を PC ごとに `order` で送る。
/// 落とす位置＝見出しの縦の真ん中がポインターより下にある最初の群の前（無ければ未分類の前＝最後）。Esc・一覧の外で離したら何もしない。
pub(super) fn order_finish(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState, groups: &[Group<'_>]) {
    let Some(key) = st.proj_ui.order_drag.clone() else {
        return;
    };
    let spans: Vec<GroupSpan> = st.proj_ui.spans.iter().filter(|s| s.sortable).cloned().collect();
    let ptr = ui.ctx().pointer_latest_pos();
    let Some(ptr) = ptr.filter(|_| !ui.input(|i| i.key_pressed(Key::Escape)) && spans.iter().any(|s| s.key == key)) else {
        st.proj_ui.order_drag = None;
        return;
    };
    let down = ui.input(|i| i.pointer.primary_down());
    let from = spans.iter().position(|s| s.key == key).expect("上で確かめた");
    let to = order_slot(&spans, ptr.y);
    let inside = ui.clip_rect().contains(ptr);
    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    if down {
        // 持っている間: 落とす位置の線（今の場所のままなら薄く）
        let y = match spans.get(to) {
            Some(s) => s.top - skin.sp(3.0),
            None => spans.last().map_or(0.0, |s| s.bottom),
        };
        let r = ui.max_rect();
        let color = if to == from || to == from + 1 { skin.text_faint } else { skin.accent };
        if inside {
            ui.painter().line_segment([egui::pos2(r.left(), y), egui::pos2(r.right(), y)], egui::Stroke::new(2.0, color));
        }
        ui.ctx().request_repaint();
        return;
    }
    // 離した
    st.proj_ui.order_drag = None;
    if !inside || to == from || to == from + 1 {
        return;
    }
    let mut keys: Vec<&str> = spans.iter().map(|s| s.key.as_str()).collect();
    let moved = keys.remove(from);
    keys.insert(if to > from { to - 1 } else { to }, moved);
    let actions = order_actions(model, groups, &keys);
    if actions.is_empty() {
        return;
    }
    for a in actions {
        st.push(a);
    }
    if let Some(g) = groups.iter().find(|g| g.key == key) {
        note_skipped(st, model, g);
    }
}

/// 落とす位置（並べ替えられる群の前から数えた 0..=個数）。ポインターの高さ `y` より下に見出しの真ん中がある最初の群の前・無ければ最後。
pub(super) fn order_slot(spans: &[GroupSpan], y: f32) -> usize {
    spans.iter().position(|s| y < s.head_mid).unwrap_or(spans.len())
}

/// 群の新しい並び（`keys`＝並べ替えられる群の鍵）を、PC ごとの `order` の頼みにする。手で並べ替えられる・全部を受けている PC だけ・その PC の並びが変わる時だけ。
/// 各 PC のプロジェクトは、その PC のプロジェクトが入っている群の新しい並びの順（同じ群の中は今の順のまま）。
pub(super) fn order_actions(model: &Model, groups: &[Group<'_>], keys: &[&str]) -> Vec<Action> {
    let rank = |pc: &str, id: &str| {
        keys.iter().position(|k| groups.iter().find(|g| g.key == *k).and_then(|g| g.proj.as_ref()).is_some_and(|p| p.members.iter().any(|m| m.pc_id == pc && m.id == id))).unwrap_or(usize::MAX)
    };
    let mut pcs: Vec<&String> = model.projects.keys().collect();
    pcs.sort();
    pcs.into_iter()
        .filter_map(|pc| {
            let pp = model.projects.get(pc)?;
            let ver = pp.ver.filter(|_| pp.can_order && pp.live)?;
            let mut ids: Vec<(usize, &str)> = pp.list.iter().map(|p| (rank(pc, &p.id), p.id.as_str())).collect();
            ids.sort_by_key(|(r, id)| (*id != pc_core::proto::PROJ_PIN, *r)); // ピン留めはいつも一番上
            let ids: Vec<String> = ids.into_iter().map(|(_, id)| id.to_owned()).collect();
            let same = ids.iter().map(String::as_str).eq(pp.list.iter().map(|p| p.id.as_str()));
            (!same).then(|| Action::ProjOrder { pc_id: pc.clone(), ver, ids })
        })
        .collect()
}

/// 見出しの「開く」（「⋯」の左）: フォーカスの枠に、そのプロジェクトで一番新しく動いた会話を開く（押すとタブの帯が出る）。見出しは畳まない（畳んだ見出しからも押せる）。
/// 出す会話が 0 本（空のプロジェクト・全部オフラインで隠れている）なら灰色。未分類の見出し・プロジェクト別でない群には出さない。`rect` は見出しの行の範囲。
pub(super) fn heading_open(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState, g: &Group<'_>, rect: egui::Rect) {
    let Some(pg) = g.proj.as_ref().filter(|p| !p.unclassified) else { return };
    let newest = super::proj_tabs::newest_in(model, &pg.members, st.list_view().sort, &|s| st.list_shows(model, s)).map(str::to_owned);
    let (galley, at) = open_geometry(ui, skin, rect);
    let enabled = newest.is_some();
    // 灰色でも押しは受ける（下の見出しを畳ませない）。押したら訳を知らせの帯に出す
    let r = ui.interact(at, ui.scope_id().with(("proj_open", &g.key)), egui::Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, t("proj.open")));
    let r = if enabled { r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(t("proj.open_hover")) } else { r.on_hover_text(t("proj.nothing_to_open")) };
    if enabled && r.hovered() {
        ui.painter().rect_filled(at, egui::CornerRadius::same(skin.rounding), skin.hover_fill());
    }
    let color = if !enabled { skin.text_faint } else if r.hovered() { skin.text_main } else { skin.text_muted };
    ui.painter().galley_with_override_text_color(egui::pos2(at.center().x - galley.size().x / 2.0, at.center().y - galley.size().y / 2.0), galley, color);
    if r.clicked() {
        match newest {
            Some(id) => {
                st.settings_open = false;
                st.select(id);
            }
            None => st.notice = Some(t("proj.nothing_to_open").to_owned()),
        }
    }
}

/// 見出しの右の「⋯」（名前を変更・上へ・下へ・削除）。未分類の見出し・プロジェクト別でない群には出さない。`rect` は見出しの行の範囲。
pub(super) fn heading_more(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState, g: &Group<'_>, rect: egui::Rect, pos: HeadPos) {
    let Some(pg) = g.proj.as_ref().filter(|p| !p.unclassified && !list_group::is_pin(&p.members)) else { return }; // ピン留めの群は名前も場所も決まっている
    let side = rect.height().clamp(20.0, 28.0);
    let at = egui::Rect::from_center_size(egui::pos2(rect.right() - side / 2.0 - 2.0, rect.center().y), egui::vec2(side, side));
    let r = ui.interact(at, ui.scope_id().with(("proj_more", &g.key)), egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(t("proj.actions"));
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, t("proj.actions")));
    let color = if r.hovered() { skin.text_main } else { skin.text_faint };
    skin.paint_icon(ui.painter(), Icon::More, at.center(), 16.0, color);
    let live: Vec<(String, String)> = pg.members.iter().filter(|m| m.live).map(|m| (m.pc_id.clone(), m.id.clone())).collect();
    let shown = egui::Popup::menu(&r).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        ui.set_min_width(skin.sp(200.0));
        let any = !live.is_empty();
        if pick_row(skin, ui, any, false, t("proj.rename_dots")).clicked() {
            st.proj_ui.dialog = Some(Dialog { kind: Kind::Rename { targets: live.clone() }, name: g.name.clone(), focus: true });
            ui.close();
        }
        for (up, label) in [(true, t("proj.up")), (false, t("proj.down"))] {
            let edge = if up { pos.first } else { pos.last };
            if pick_row(skin, ui, any && !edge, false, label).clicked() {
                for (pc_id, id) in &live {
                    st.push(Action::ProjShift { pc_id: pc_id.clone(), id: id.clone(), up });
                }
                note_skipped(st, model, g);
                ui.close();
            }
        }
        if !any {
            ui.add(egui::Label::new(RichText::new(t("proj.pc_down")).small().color(skin.text_faint)).wrap());
        }
        // プロジェクトだけ削除は控えめに（小さく・2 回押し）。中の会話は未分類へ戻る（会話は消えない）
        ui.add_space(skin.sp(4.0));
        let armed = st.proj_ui.armed.as_deref() == Some(g.key.as_str());
        let label = if armed { t("proj.delete_confirm") } else { t("proj.delete_only") };
        let del = pick_row(skin, ui, any, armed, label);
        if del.clicked() {
            if armed {
                for (pc_id, id) in &live {
                    st.push(Action::ProjDelete { pc_id: pc_id.clone(), id: id.clone() });
                }
                note_skipped(st, model, g);
                st.proj_ui.armed = None;
                ui.close();
            } else {
                st.proj_ui.armed = Some(g.key.clone());
            }
        }
        delete_all_item(ui, skin, model, st, g, pg);
    });
    if shown.is_none() && st.proj_ui.armed.as_deref() == Some(g.key.as_str()) {
        st.proj_ui.armed = None; // メニューを閉じたら、削除の 1 度目は無かった事に
    }
}

/// 「プロジェクトを削除して会話をアーカイブ」を送れる (PC の id, プロジェクトの番号, 確かめた版)。その PC が今つながっていて、プロジェクトの全部を受けていて（版がある）、アーカイブの命令も送れる物だけ。
fn delall_targets(model: &Model, members: &[&list_group::ProjMember]) -> Vec<(String, String, u64)> {
    members
        .iter()
        .filter(|m| m.live && model.archive.get(&m.pc_id).is_some_and(|a| a.live))
        .filter_map(|m| Some((m.pc_id.clone(), m.id.clone(), model.projects.get(&m.pc_id)?.ver?)))
        .collect()
}

/// 見出しの「⋯」の「プロジェクトを削除して会話をアーカイブ…」（押すと件数つきの確かめの小ウィンドウ）。
/// サーバーが arch を言う PC がこの群を持つ時だけ出し（古いサーバーでは出さない）、会話が 1 本も無いプロジェクトでは出さない（その時は「プロジェクトだけ削除」で足りる）。
/// 件数は隠れている会話（オフライン等）も含めたそのプロジェクトの全部。2 台以上の PC でまとめた群は、その群を持つ今つながっている PC ごとに送る。
fn delete_all_item(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState, g: &Group<'_>, pg: &list_group::ProjGroup) {
    let members: Vec<&list_group::ProjMember> = pg.members.iter().filter(|m| model.archive.contains_key(&m.pc_id)).collect();
    if members.iter().map(|m| model.project_conv_count(&m.pc_id, &m.id)).sum::<usize>() == 0 {
        return;
    }
    let targets = delall_targets(model, &members);
    let enabled = !targets.is_empty();
    let r = pick_row(skin, ui, enabled, false, t("proj.delete_archive_dots"));
    let r = if enabled { r } else { r.on_disabled_hover_text(t("proj.delete_archive_blocked")) };
    if r.clicked() {
        let targets = targets.into_iter().map(|(pc, id, _)| (pc, id)).collect();
        st.proj_ui.dialog = Some(Dialog { kind: Kind::DeleteAll { targets }, name: g.name.clone(), focus: false });
        note_skipped(st, model, g);
        ui.close();
    }
}

/// 「プロジェクトを削除して会話をアーカイブ」が `stale`（確かめた時から版が変わっていた）で断られたら、件数を出し直して聞き直す（小ウィンドウを開き直す）。
fn watch_stale(model: &Model, st: &mut UiState) {
    for (pc_id, a) in &model.archive {
        // 最初に見た時の回数は覚えるだけ（前からあった物で小ウィンドウを開かない）
        let seen = st.proj_ui.stale_seen.entry(pc_id.clone()).or_insert(a.stale_seq);
        if a.stale_seq <= *seen {
            *seen = a.stale_seq;
            continue;
        }
        *seen = a.stale_seq;
        let Some(pid) = &a.stale_proj else { continue };
        if let Some(item) = model.projects.get(pc_id).and_then(|p| p.list.iter().find(|x| x.id == *pid)) {
            st.proj_ui.dialog = Some(Dialog { kind: Kind::DeleteAll { targets: vec![(pc_id.clone(), pid.clone())] }, name: item.name.clone(), focus: false });
        }
    }
}

/// 「プロジェクトを削除して会話をアーカイブ」の確かめの小ウィンドウ。件数は毎回モデルから数える（隠れている会話も含む・版が変わって出し直した時も同じ）。
fn show_delete_all(ctx: &egui::Context, skin: &Skin, model: &Model, st: &mut UiState, d: Dialog) {
    let Kind::DeleteAll { targets } = &d.kind else { return };
    // まだ送れる物だけ（プロジェクトが消えた・PC が落ちた・取り直し中は外す）
    let live: Vec<(String, String, u64)> = targets
        .iter()
        .filter(|(pc, id)| model.projects.get(pc).is_some_and(|p| p.list.iter().any(|x| x.id == *id)))
        .filter_map(|(pc, id)| {
            let ok = model.projects.get(pc).is_some_and(|p| p.live) && model.archive.get(pc).is_some_and(|a| a.live);
            let ver = model.projects.get(pc)?.ver?;
            ok.then(|| (pc.clone(), id.clone(), ver))
        })
        .collect();
    if !targets.iter().any(|(pc, id)| model.projects.get(pc).is_some_and(|p| p.list.iter().any(|x| x.id == *id))) {
        st.notice = Some(t("proj.not_found").to_owned());
        return; // 閉じる
    }
    let count: usize = live.iter().map(|(pc, id, _)| model.project_conv_count(pc, id)).sum();
    let mut decided = false;
    let mut close = false;
    let m = egui::Modal::new(egui::Id::NULL.with("proj_delall_dialog")).frame(egui::Frame::NONE).show(ctx, |ui| {
        ui.set_width(360.0);
        skin.show_framed(ui, skin.dock_card_frame(), Edge::Raised, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(t("proj.delete_archive_title")).strong().color(skin.text_main));
            ui.add_space(skin.sp(8.0));
            let text = if count > 0 {
                tf("proj.delete_dlg_body", &[("name", &(d.name).to_string()), ("count", &(count).to_string())])
            } else if live.is_empty() {
                t("proj.cant_send_now").to_owned()
            } else {
                tf("proj.delete_dlg_empty", &[("name", &(d.name).to_string())])
            };
            ui.add(egui::Label::new(RichText::new(text).color(skin.text_main)).wrap());
            ui.add_space(skin.sp(10.0));
            ui.horizontal(|ui| {
                match order::confirm_row(ui, skin, Confirm { id: egui::Id::NULL.with("proj_delall_dialog"), cancel: t("common.cancel"), cancel_role: BtnRole::Normal, run: t("proj.delete_and_archive"), run_role: BtnRole::Danger, can_run: count > 0, danger: true, esc: false }) {
                    Some(Choice::Run) => decided = true,
                    Some(Choice::Cancel) => close = true,
                    None => {}
                }
            });
        });
    });
    if decided {
        for (pc_id, id, ver) in live {
            st.push(Action::ProjDeleteAll { pc_id, id, ver });
        }
        return; // 閉じる
    }
    if !(close || m.should_close()) {
        st.proj_ui.dialog = Some(d);
    }
}

/// 見出しへ行を落とした（`DragRow`）: その群へ移す。未分類の見出しなら戻す・その PC にその名前が無ければ `moveto`。
pub(super) fn drop_on(model: &Model, st: &mut UiState, g: &Group<'_>, sid: &str) {
    let Some(pg) = &g.proj else { return };
    let Some(s) = model.session(sid) else { return };
    if g.rows.iter().any(|r| r.id == sid) {
        return; // もうそこにいる
    }
    if let Some(why) = model.proj_move_block(sid) {
        st.notice = Some(tf("proj.cant_move", &[("why", &(why).to_string())]));
        return;
    }
    if list_group::is_pin(&pg.members) {
        st.set_pin(model, s, true); // その PC にまだピン留めの群が無くてもサーバーが作る
    } else if pg.unclassified {
        st.push(Action::ProjMove { session: s.id.clone(), to: None });
    } else {
        match pg.members.iter().find(|m| m.pc_id == s.pc_id) {
            Some(m) => st.push(Action::ProjMove { session: s.id.clone(), to: Some(m.id.clone()) }),
            None => st.push(Action::ProjMoveTo { session: s.id.clone(), name: g.name.clone() }),
        }
    }
}

/// ドラッグ中の行の名前を、指の近くに浮かせる。
pub(super) fn drag_ghost(ctx: &egui::Context, skin: &Skin, title: &str) {
    let Some(p) = ctx.pointer_interact_pos() else { return };
    ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
    let layer = egui::LayerId::new(egui::Order::Tooltip, egui::Id::NULL.with("proj_drag_ghost"));
    let painter = ctx.layer_painter(layer);
    let galley = painter.layout_no_wrap(title.to_owned(), egui::FontId::proportional(14.0), skin.text_main);
    let rect = egui::Rect::from_min_size(p + egui::vec2(14.0, 10.0), galley.size()).expand2(egui::vec2(8.0, 4.0));
    painter.rect_filled(rect, egui::CornerRadius::same(skin.rounding), skin.bg_elev);
    painter.rect_stroke(rect, egui::CornerRadius::same(skin.rounding), egui::Stroke::new(1.0, skin.accent), egui::StrokeKind::Inside);
    painter.galley(rect.min + egui::vec2(8.0, 4.0), galley, skin.text_main);
}

/// 名前の確かめ。Ok＝サーバーへ送る名前（掃除済み）・Err＝画面に出す訳（空のうちは訳なし）。
fn check_name(model: &Model, d: &Dialog) -> Result<String, Option<&'static str>> {
    let Some(name) = proj_clean_name(&d.name) else {
        return Err((!d.name.trim().is_empty()).then_some(name_rule()));
    };
    let key = proj_key(&name);
    let taken = |pc_id: &str, except: &[&str]| model.projects.get(pc_id).is_some_and(|p| p.list.iter().any(|x| proj_key(&x.name) == key && !except.contains(&x.id.as_str())));
    match &d.kind {
        // 会話を入れる時は、同じ名前があればそこへ移すだけ（サーバーが `same` で返し、端末がその番号へ移し直す）
        Kind::New { pc_id, session: None } if taken(pc_id, &[]) => Err(Some(name_same())),
        Kind::New { .. } => Ok(name),
        Kind::Rename { targets } => {
            // 自分の群の大文字小文字だけの変更は通す・ほかのプロジェクトと同じ名前は断る
            if targets.iter().any(|(pc_id, id)| taken(pc_id, &[id.as_str()])) { Err(Some(name_same())) } else { Ok(name) }
        }
        Kind::DeleteAll { .. } => Err(None), // 名前は決めない（確かめの小ウィンドウ）
    }
}

/// 名前を決めるダイアログ（新しいプロジェクト・名前を変更）。Enter でも決める・Esc か外を押すと閉じる。
pub(super) fn show_dialog(ctx: &egui::Context, skin: &Skin, model: &Model, st: &mut UiState) {
    watch_stale(model, st);
    let Some(mut d) = st.proj_ui.dialog.take() else { return };
    if matches!(d.kind, Kind::DeleteAll { .. }) {
        return show_delete_all(ctx, skin, model, st, d);
    }
    let (title, ok_label) = match &d.kind {
        Kind::DeleteAll { .. } => unreachable!("上で渡した"),
        Kind::New { session: Some(_), .. } => (t("proj.dlg_new_move"), t("proj.dlg_new_move_ok")),
        Kind::New { .. } => (t("proj.dlg_new"), t("proj.dlg_new_ok")),
        Kind::Rename { .. } => (t("proj.dlg_rename"), t("proj.dlg_rename_ok")),
    };
    let composing = st.composing;
    let mut decided: Option<String> = None;
    let mut close = false;
    let m = egui::Modal::new(egui::Id::NULL.with("proj_dialog")).frame(egui::Frame::NONE).show(ctx, |ui| {
        ui.set_width(340.0);
        skin.show_framed(ui, skin.dock_card_frame(), Edge::Raised, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).strong().color(skin.text_main));
            ui.add_space(skin.sp(8.0));
            ui.label(RichText::new(t("proj.name_label")).small().color(skin.text_faint));
            let r = skin.touch(ui, |ui| skin.text_field(ui, true, TextEdit::singleline(&mut d.name).id_salt("proj_name").hint_text(t("proj.name_hint")).desired_width(f32::INFINITY).align(egui::Align2::LEFT_CENTER)));
            if d.focus {
                r.request_focus();
                d.focus = false;
            }
            let checked = check_name(model, &d);
            if let Err(Some(why)) = &checked {
                ui.add(egui::Label::new(RichText::new(*why).small().color(skin.danger)).wrap());
            }
            ui.add_space(skin.sp(10.0));
            let enter = r.lost_focus() && !composing && ui.input(|i| i.key_pressed(Key::Enter));
            ui.horizontal(|ui| {
                let choice = order::confirm_row(ui, skin, Confirm { id: egui::Id::NULL.with("proj_dialog"), cancel: t("common.cancel"), cancel_role: BtnRole::Normal, run: ok_label, run_role: BtnRole::Primary, can_run: checked.is_ok(), danger: false, esc: false });
                if let (true, Ok(name)) = (choice == Some(Choice::Run) || enter, &checked) {
                    decided = Some(name.clone());
                }
                if choice == Some(Choice::Cancel) {
                    close = true;
                }
            });
        });
    });
    if let Some(name) = decided {
        match &d.kind {
            Kind::New { pc_id, session } => st.push(Action::ProjNew { pc_id: pc_id.clone(), name, session: session.clone() }),
            Kind::Rename { targets } => {
                for (pc_id, id) in targets {
                    st.push(Action::ProjRename { pc_id: pc_id.clone(), id: id.clone(), name: name.clone() });
                }
            }
            Kind::DeleteAll { .. } => {}
        }
        return; // 閉じる
    }
    if !(close || m.should_close()) {
        st.proj_ui.dialog = Some(d);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn model_with(list: &[(&str, &str)]) -> Model {
        let pp = PcProjects { list: list.iter().map(|(i, n)| ProjectItem { id: (*i).into(), name: (*n).into() }).collect(), live: true, ..PcProjects::default() };
        Model { projects: HashMap::from([("pc1".to_owned(), pp)]), ..Model::default() }
    }

    fn dialog(kind: Kind, name: &str) -> Dialog {
        Dialog { kind, name: name.into(), focus: false }
    }

    /// 並べ替えのドラッグ: 落とす位置は「見出しの真ん中がポインターより下にある最初の群の前」・無ければ最後（未分類の前）。
    #[test]
    fn the_drop_slot_is_before_the_first_group_whose_heading_middle_is_below_the_pointer() {
        let span = |key: &str, top: f32| GroupSpan { key: key.into(), top, head_mid: top + 14.0, bottom: top + 100.0, sortable: true };
        let spans = [span("a", 0.0), span("b", 100.0), span("c", 200.0)];
        assert_eq!(order_slot(&spans, -5.0), 0);
        assert_eq!(order_slot(&spans, 10.0), 0, "a の見出しの上半分＝a の前");
        assert_eq!(order_slot(&spans, 50.0), 1, "a の行の上＝a の後ろ（b の前）");
        assert_eq!(order_slot(&spans, 120.0), 2);
        assert_eq!(order_slot(&spans, 999.0), 3, "一番下＝最後（未分類の前）");
    }

    /// 群の新しい並びは、PC ごとの `order`（その PC のプロジェクトの全部）になる。手で並べ替えられない PC・つながっていない PC・並びが変わらない PC には送らない。
    /// 2 台の PC で同じ名前の群はまとまっている＝それぞれの PC の順は、群の並びの順。
    #[test]
    fn a_new_group_order_becomes_each_pcs_full_order_and_only_for_pcs_that_can_and_change() {
        let pp = |list: &[(&str, &str)], can_order: bool, live: bool| PcProjects {
            list: list.iter().map(|(i, n)| ProjectItem { id: (*i).into(), name: (*n).into() }).collect(),
            live,
            ver: Some(7),
            can_order,
            can_pin: false,
            ..PcProjects::default()
        };
        let mut model = Model::default();
        model.projects.insert("pc1".into(), pp(&[("a1", "A"), ("b1", "B"), ("c1", "C")], true, true));
        model.projects.insert("pc2".into(), pp(&[("a2", "A"), ("c2", "C")], true, true));
        model.projects.insert("pc3".into(), pp(&[("x3", "A")], false, true));
        model.projects.insert("pc4".into(), pp(&[("a4", "A"), ("c4", "C")], true, false));
        let member = |pc: &str, id: &str| list_group::ProjMember { pc_id: pc.into(), id: id.into(), live: true };
        let group = |key: &str, members: Vec<list_group::ProjMember>| Group { key: key.into(), name: key.into(), rows: vec![], dim: false, hint: None, proj: Some(list_group::ProjGroup { unclassified: false, members }) };
        let groups = vec![
            group("A", vec![member("pc1", "a1"), member("pc2", "a2"), member("pc3", "x3"), member("pc4", "a4")]),
            group("B", vec![member("pc1", "b1")]),
            group("C", vec![member("pc1", "c1"), member("pc2", "c2"), member("pc4", "c4")]),
        ];
        // C を先頭へ
        let acts = order_actions(&model, &groups, &["C", "A", "B"]);
        assert_eq!(
            acts,
            vec![
                Action::ProjOrder { pc_id: "pc1".into(), ver: 7, ids: vec!["c1".into(), "a1".into(), "b1".into()] },
                Action::ProjOrder { pc_id: "pc2".into(), ver: 7, ids: vec!["c2".into(), "a2".into()] },
            ],
            "pc3 は並べ替えられない・pc4 はつながっていない"
        );
        // B と C だけ入れ替えると、B を持たない pc2 の並びは変わらない＝送らない
        let acts = order_actions(&model, &groups, &["A", "C", "B"]);
        assert_eq!(acts, vec![Action::ProjOrder { pc_id: "pc1".into(), ver: 7, ids: vec!["a1".into(), "c1".into(), "b1".into()] }]);
        // 変わらない並びは何も送らない
        assert!(order_actions(&model, &groups, &["A", "B", "C"]).is_empty());
        // 「≡」は、並べ替えられてつながっている PC を持つ群だけ・未分類には出さない
        assert!(grip_on(&model, &groups[0]) && grip_on(&model, &groups[1]));
        let mut only3 = groups[0].clone();
        only3.proj = Some(list_group::ProjGroup { unclassified: false, members: vec![member("pc3", "x3")] });
        assert!(!grip_on(&model, &only3), "projo を言わない PC だけの群には出さない");
        let mut unsorted = groups[0].clone();
        unsorted.proj = Some(list_group::ProjGroup { unclassified: true, members: vec![] });
        assert!(!grip_on(&model, &unsorted));
    }

    #[test]
    fn a_new_name_is_cleaned_and_checked_for_the_same_name_on_that_pc() {
        let m = model_with(&[("p1", "Koto"), ("p2", "むす日")]);
        let new = |name: &str, session: Option<&str>| dialog(Kind::New { pc_id: "pc1".into(), session: session.map(str::to_owned) }, name);
        assert_eq!(check_name(&m, &new("  つむぎ ", None)), Ok("つむぎ".to_owned()));
        assert_eq!(check_name(&m, &new("koto", None)), Err(Some(name_same())), "大文字小文字は区別しない");
        assert_eq!(check_name(&m, &new(" KOTO ", None)), Err(Some(name_same())), "前後の空白も");
        assert_eq!(check_name(&m, &new("", None)), Err(None), "空のうちは訳を出さない（作成が押せないだけ）");
        assert_eq!(check_name(&m, &new("   ", None)), Err(None));
        assert_eq!(check_name(&m, &new("\u{200b}", None)), Err(Some(name_rule())), "消えて空になる字");
        assert_eq!(check_name(&m, &new(&"あ".repeat(41), None)), Err(Some(name_rule())));
        // 会話を入れる時は、同じ名前があってもよい（そこへ移す）
        assert_eq!(check_name(&m, &new("Koto", Some("local_x"))), Ok("Koto".to_owned()));
    }

    #[test]
    fn a_rename_may_change_only_the_case_but_not_take_another_projects_name() {
        let m = model_with(&[("p1", "Koto"), ("p2", "むす日")]);
        let rename = |name: &str| dialog(Kind::Rename { targets: vec![("pc1".into(), "p1".into())] }, name);
        assert_eq!(check_name(&m, &rename("KOTO")), Ok("KOTO".to_owned()), "自分の名前の大文字小文字だけの変更は通す");
        assert_eq!(check_name(&m, &rename("むす日")), Err(Some(name_same())));
        assert_eq!(check_name(&m, &rename("新しい名前")), Ok("新しい名前".to_owned()));
        assert_eq!(check_name(&m, &rename("")), Err(None));
    }

    #[test]
    fn a_drop_moves_to_the_group_asks_moveto_when_the_pc_lacks_the_name_and_unclassified_returns() {
        let mk = |id: &str, pc: &str| Session {
            id: id.into(),
            pc_id: pc.into(),
            title: id.into(),
            ai: AiKind::Claude,
            state: SessionState::Done,
            preview: String::new(),
            last_ms: 0,
            model: None,
            effort: None,
            starred: false,
            online: true,
            presence: Default::default(),
            keepalive: Default::default(),
            alias: None,
            can_alias: false,
            meta: None,
        };
        let mut model = model_with(&[("p1", "Koto")]);
        model.projects.insert("pc2".into(), PcProjects { list: vec![], live: true, ..PcProjects::default() });
        model.sessions = vec![mk("a", "pc1"), mk("b", "pc2")];
        let group = |unclassified: bool, members: Vec<list_group::ProjMember>| Group {
            key: "mp:p1".into(),
            name: "Koto".into(),
            rows: vec![],
            dim: false,
            hint: None,
            proj: Some(list_group::ProjGroup { unclassified, members }),
        };
        let member = |pc: &str, id: &str| list_group::ProjMember { pc_id: pc.into(), id: id.into(), live: true };
        let mut st = UiState::new(None);
        let g = group(false, vec![member("pc1", "p1")]);
        drop_on(&model, &mut st, &g, "a");
        drop_on(&model, &mut st, &g, "b"); // pc2 に Koto が無い
        drop_on(&model, &mut st, &group(true, vec![]), "a");
        // もうそこにいる会話・知らない会話は何もしない
        let mut here = group(false, vec![member("pc1", "p1")]);
        let a = mk("a", "pc1");
        here.rows = vec![&a];
        drop_on(&model, &mut st, &here, "a");
        drop_on(&model, &mut st, &g, "zzz");
        assert_eq!(
            st.take_actions(),
            vec![
                Action::ProjMove { session: "a".into(), to: Some("p1".into()) },
                Action::ProjMoveTo { session: "b".into(), name: "Koto".into() },
                Action::ProjMove { session: "a".into(), to: None },
            ]
        );
        // 入れられない会話（古いサーバーの PC）は送らずに訳
        let mut old = model.clone();
        old.projects.remove("pc2");
        drop_on(&old, &mut st, &g, "b");
        assert!(st.take_actions().is_empty());
        assert!(st.notice.as_deref().is_some_and(|n| n.contains("サーバーが新しくなると使えます")), "{:?}", st.notice);
    }

    #[test]
    fn the_new_button_opens_the_dialog_on_the_first_live_pc_or_says_why_not() {
        let model = model_with(&[]);
        let mut st = UiState::new(None);
        st.open_proj_new(&model, None);
        assert!(st.proj_ui().dialog_open());
        let mut st = UiState::new(None);
        st.open_proj_new(&Model::default(), None);
        assert!(!st.proj_ui().dialog_open());
        assert!(st.notice.as_deref().is_some_and(|n| n.contains("作れる PC がありません")));
    }
}
