//! 発言・返事の右クリックのメニュー: 「コピー」（選んだ字があればその範囲・無ければその発言全体）と、返事だけ「転送」
//! （会話どうしのやり取り・caps `xfwd`）。
//!
//! 転送の流れ: AI の返事を右クリック → 「転送」→ 送り先の会話の一覧（同じ PC で文を受けられる会話・今の会話は除く・種類の色と題）→ 選んだら**そのまま送る**（`Action::Forward`）。
//! 結果はサーバーの `cfwdd` の訳が下のバーに出る（`bridge`）。サーバーが `xfwd` を言わない PC（`Model::fwd_targets` に無い）の返事には右クリックのメニューを出さない。
//!
//! 転送する字: 返事の字を**選んでいればその範囲**（見えている字のまま）・無ければ**その返事全体**（元の Markdown のまま・コピーと同じ）。
//! egui は選んでいる字を直には教えない＝選び終わった時に出す知らせ（`OutputCommand::TextSelectionSettled`）を `SelWatch`（egui の `Plugin`）で覚える。
//! 右ボタンを押すと egui は選びを崩す（押した所へ移る）ため、右ボタンを押した回の**頭**（崩れる前）の選びを控えておき、離した時（右クリック）にそれを使う。
//! 選びが今の返事の中で始まった物かは、左ボタンを押した所（どの返事か）で見分ける（ほかの返事・自分の発言で選んだ字は使わない）。

use super::UiState;
use super::skin::Skin;
use crate::model::{Action, Model, Session};
use eframe::egui::{self, Align, Layout, Pos2, Rect, Sense};
use pc_core::i18n::t;

/// 転送先が無い時の帯の字。
pub(super) fn no_target() -> &'static str {
    t("fwd.no_target")
}

/// egui が「選び終わった」と知らせた字を覚える（`Plugin`・最後の1つ）。
#[derive(Default)]
pub(super) struct SelWatch {
    last: Option<String>,
}

impl egui::Plugin for SelWatch {
    fn debug_name(&self) -> &'static str {
        "SelWatch"
    }

    fn output_hook(&mut self, _ctx: &egui::Context, output: &mut egui::FullOutput) {
        for c in &output.platform_output.commands {
            if let egui::OutputCommand::TextSelectionSettled(t) = c {
                self.last = Some(t.clone());
            }
        }
    }
}

/// 今選んでいる字（egui の選びがあって、選び終わっている物）。
fn live_selection(ctx: &egui::Context) -> Option<String> {
    let has = ctx.plugin_opt::<egui::text_selection::LabelSelectionState>().is_some_and(|p| p.lock().has_selection());
    if !has {
        return None;
    }
    ctx.plugin_opt::<SelWatch>().and_then(|p| p.lock().last.clone()).filter(|t| !t.trim().is_empty())
}

/// 右ボタンを押した回の頭の控え（選んでいた字と、その選びを始めた返事）。
#[derive(Clone, Debug, Default)]
struct RightPress {
    sel: Option<String>,
    owner: Option<(String, u64)>,
}

/// 開いているメニュー。
#[derive(Clone, Debug)]
struct Menu {
    /// 転送元の会話の id。
    from: String,
    /// メニューを出す場所。
    pos: Pos2,
    /// 転送する字（選んでいればその範囲・無ければ返事全体）。
    text: String,
    /// 選んだ範囲か（見出しの字を分ける）。
    selected: bool,
    /// 「転送」を出すか（AI の返事で、サーバーが転送を言う PC の会話だけ）。
    can_forward: bool,
    /// 送り先の一覧まで進んだか（最初は「転送」の1行だけ）。
    pick: bool,
    /// 開いた回の通し番号（開き直したメニューは別のウィンドウとして扱う＝前のメニューを閉じる外押しで巻き込まない）。
    serial: u64,
    /// メニューを開いた OS のウィンドウ（本体か、外へ出したウィンドウ）。ほかのウィンドウの描きでは出さない・取らない。
    viewport: egui::ViewportId,
}

/// 画面の状態（`UiState` が持つ）。
#[derive(Default)]
pub(crate) struct FwdUi {
    /// 今選んでいる字（何も押していない間だけ更新する）。
    sel_live: Option<String>,
    /// 左ボタンを押した場所と、その回に押したか。
    press_pos: Option<Pos2>,
    primary_now: bool,
    /// 今の選びを始めた返事（左ボタンを押した場所の返事）。
    sel_owner: Option<(String, u64)>,
    /// 右ボタンを押した回の頭の控え。
    right: RightPress,
    menu: Option<Menu>,
    serial: u64,
}

/// 毎フレームの頭（返事を描く前＝egui が選びを動かす前）に呼ぶ。選びの控えを取り、`SelWatch` を入れる。
pub(super) fn begin_frame(ctx: &egui::Context, st: &mut UiState) {
    ctx.plugin_or_default::<SelWatch>();
    let (primary, secondary, down, pos) =
        ctx.input(|i| (i.pointer.primary_pressed(), i.pointer.secondary_pressed(), i.pointer.any_down(), i.pointer.interact_pos()));
    let f = &mut st.fwd;
    f.primary_now = primary;
    if primary {
        // 新しい選びが始まる（前の選びの字は捨てる・どの返事で始まるかは返事を描く時に決める）
        f.press_pos = pos;
        f.sel_owner = None;
        if let Some(p) = ctx.plugin_opt::<SelWatch>() {
            p.lock().last = None;
        }
        f.sel_live = None;
    }
    if secondary {
        // 右ボタンを押した回の頭: 画面が選びを崩す前の控え
        f.right = RightPress { sel: f.sel_live.clone(), owner: f.sel_owner.clone() };
        // 右ボタンを押すと egui は選びを崩す（押した所へ移る）＝見えている選びも無くなる。控えは上で取った
        f.sel_live = None;
        if let Some(p) = ctx.plugin_opt::<SelWatch>() {
            p.lock().last = None;
        }
    }
    if !down && !primary && !secondary {
        f.sel_live = live_selection(ctx);
    }
}

/// 発言・返事 1 つを描いた後に呼ぶ。`area` はその場所・`whole` は全文（元の Markdown）。`reply`＝AI の返事（自分の発言には「転送」を出さない）。
/// 左ボタンを押した場所がここなら、今の選びはこの発言で始まった物。右クリックされたらメニュー（コピー・転送）を開く。
#[allow(clippy::too_many_arguments)]
pub(super) fn on_reply(ui: &egui::Ui, model: &Model, st: &mut UiState, sid: &str, seq: u64, whole: &str, area: Rect, reply: bool) {
    let clip = ui.clip_rect();
    let layer = ui.layer_id();
    let top = |p: Pos2| clip.contains(p) && ui.ctx().layer_id_at(p).is_none_or(|l| l == layer);
    if st.fwd.primary_now && st.fwd.press_pos.is_some_and(|p| area.contains(p) && top(p)) {
        st.fwd.sel_owner = Some((sid.to_owned(), seq));
    }
    let clicked = ui.input(|i| i.pointer.secondary_clicked());
    if !clicked {
        return;
    }
    let Some(pos) = ui.input(|i| i.pointer.interact_pos()) else { return };
    if !area.contains(pos) || !top(pos) {
        return;
    }
    let can_forward = reply && model.forward_targets(sid).is_some();
    let key = (sid.to_owned(), seq);
    let sel = st.fwd.right.sel.clone().filter(|_| st.fwd.right.owner.as_ref() == Some(&key));
    let selected = sel.is_some();
    let text = sel.unwrap_or_else(|| pc_core::copy::message(whole));
    st.fwd.serial += 1;
    st.fwd.menu = Some(Menu { from: sid.to_owned(), pos, text, selected, can_forward, pick: false, serial: st.fwd.serial, viewport: ui.ctx().viewport_id() });
}

/// 送り先の1行（種類の色の丸＋題・行全体が押せる）。
fn target_row(ui: &mut egui::Ui, skin: &Skin, s: &Session) -> egui::Response {
    let title = super::shown_title(s);
    let title = if title.is_empty() { t("fwd.untitled").to_owned() } else { title };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), skin.hit()), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &title));
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        if resp.hovered() {
            p.rect_filled(rect, egui::CornerRadius::same(skin.rounding), skin.hover_fill());
        }
        p.circle_filled(egui::pos2(rect.left() + 14.0, rect.center().y), 5.0, skin.ai_color(&s.ai));
        let font = egui::TextStyle::Body.resolve(ui.style());
        let mut job = egui::text::LayoutJob::single_section(title, egui::TextFormat::simple(font, skin.text_main));
        job.wrap.max_width = (rect.width() - 34.0).max(40.0);
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        let galley = p.layout_job(job);
        p.galley(egui::pos2(rect.left() + 28.0, rect.center().y - galley.size().y / 2.0), galley, skin.text_main);
    }
    resp
}

/// 開いているメニューを描く（毎フレームの終わりに 1 回）。送り先を選んだら `Action::Forward` を積んで閉じる。
pub(super) fn show_menu(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState) {
    // 別のウィンドウ（外へ出したウィンドウ）で開いたメニューは、そのウィンドウの描きで出す
    if st.fwd.menu.as_ref().is_some_and(|m| m.viewport != ui.ctx().viewport_id()) {
        return;
    }
    let Some(mut menu) = st.fwd.menu.take() else { return };
    // 転送を受けられなくなった（つながりが切れた・サーバーが替わった・会話が消えた）時は、「転送」を出さない（コピーは残す）
    let targets = model.forward_targets(&menu.from).filter(|_| menu.can_forward);
    if menu.pick && targets.is_none() {
        return;
    }
    let targets = targets.unwrap_or_default();
    let can_forward = menu.can_forward && model.forward_targets(&menu.from).is_some();
    let mut copied = false;
    let mut open = true;
    let mut chosen: Option<String> = None;
    let mut none_target = false;
    let id = egui::Id::new(("tact_forward_menu", menu.serial));
    egui::Popup::new(id, ui.ctx().clone(), egui::PopupAnchor::Position(menu.pos), ui.layer_id())
        .kind(egui::PopupKind::Menu)
        .layout(Layout::top_down_justified(Align::Min))
        .gap(0.0)
        .open_bool(&mut open)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_min_width(skin.sp(260.0));
            ui.set_max_width(skin.sp(360.0));
            if !menu.pick {
                // コピー: 選んだ字があればその範囲・無ければその発言全体
                if skin.select_row(ui, true, false, if menu.selected { t("fwd.copy_selection") } else { t("fwd.copy_message") }).clicked() {
                    copied = true;
                }
                if can_forward && skin.select_row(ui, true, false, t("fwd.forward")).clicked() {
                    if targets.is_empty() {
                        none_target = true;
                    } else {
                        menu.pick = true;
                    }
                }
                return;
            }
            let head = if menu.selected { t("fwd.to_selection") } else { t("fwd.to_reply") };
            ui.label(egui::RichText::new(head).small().color(skin.text_muted));
            skin.scroll(ui, skin.vscroll().max_height(skin.sp(320.0)).auto_shrink([false, true]), |ui| {
                for s in &targets {
                    if target_row(ui, skin, s).clicked() {
                        chosen = Some(s.id.clone());
                    }
                }
            });
        });
    if copied {
        ui.ctx().copy_text(menu.text.clone());
        st.notice = Some(super::copy::copied().to_owned());
        st.notice_shown = None;
        return;
    }
    if let Some(to) = chosen {
        st.push(Action::Forward { from: menu.from.clone(), to, text: menu.text.clone() });
        return;
    }
    if none_target {
        st.refuse(no_target().to_owned());
        return;
    }
    if open && st.fwd.menu.is_none() {
        st.fwd.menu = Some(menu);
    }
}
