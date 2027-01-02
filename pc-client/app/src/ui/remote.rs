//! 「リモート」のウィンドウの中の PC 選び（一覧・ウィンドウの上の切り替え）・出す PC の決め方・操作の始め方。ウィンドウそのものは `screen_window.rs`・映した画像と道具の行は `screen.rs`。
//! - 開く: 会話の一覧の頭の「リモート」（一覧を閉じている間は会話の頭）・Ctrl+Shift+R・起動の引数 `--remote [PC]`・右の欄の「別のウィンドウで開く」・下のバーの PC 名の右クリック。
//! - 利用者が PC を選んだ時は、画像が出たら「操作する」（「見る」を選んだ PC は覚えて「見る」）。予約は `PICK_FOR` で切れ、一時停止・切断を描いた時にも捨てる。
//! - 前に見ていた PC がつながっていれば、開いた時にそのまま映す（起動の直後はつながるのを少し待つ・待つ間に一覧で何か押す・打つと映さない）。
//!   自動で映した時と、一時停止・切断から戻った時は映すだけで、画像を押すと「操作する」（その 1 回は相手へ送らない）。

use super::UiState;
use super::skin::{BtnRole, Icon, Skin};
use crate::model::{Model, Pc, PcLink, ScreenShare, ScreenState};
use eframe::egui::{self, RichText};
use pc_core::i18n::{t, tf};
use std::time::{Duration, Instant};

/// 前に見ていた PC がつながるのを待つ時間。
const WAIT_LAST: Duration = Duration::from_secs(10);
/// 利用者が PC を選んだ時の「操作する」の予約が切れるまで（後で画像が出て、勝手に操作にならない）。
const PICK_FOR: Duration = Duration::from_secs(10);
/// 選んで最初の画像が出てから、新しい押しとキーを相手へ送らない時間（一覧の行のダブルクリックの 2 回目が相手へ行かない）。
const PRESS_HOLD: Duration = Duration::from_millis(500);
/// 一覧の列の幅の上限（点）。
const LIST_MAX: f32 = 560.0;
/// 切り替えの一覧の幅（点）。
const MENU_W: f32 = 320.0;
/// ウィンドウの上の PC の名前の長さ（字）。
const NAME_CHARS: usize = 12;

/// まだ出せていない行き先。
enum Pending {
    /// 起動の引数の PC の名前か id（PC の一覧が来てから照らす）。
    Named(String),
    /// 前に見ていた PC（この時まで、つながるのを待つ）。
    Last(Instant),
}

/// ウィンドウで出した PC の「操作する」の始め方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Start {
    /// 利用者が選んだ: 画像が出たら「操作する」。`until` を過ぎたら映すだけ（`Auto`）。
    Picked { until: Instant },
    /// 前の PC を自動で映した・一時停止や切断から戻った: 映すだけ。画像を 1 回押すと「操作する」。
    Auto,
}

/// この回の画像の欄の始め方（`Remote::begin_for`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Begin {
    Keep,
    /// 「操作する」にする。
    Operate,
    /// 映すだけ。画像を押すと「操作する」。
    Offer,
}

/// 一覧で押された物。
pub(super) enum Choice {
    Pc(String),
    /// PC の一覧へ戻る。
    List,
}

/// ウィンドウの PC 選びの控え。
#[derive(Default)]
pub(super) struct Remote {
    /// 開く頼み（中身は行き先・次の描きで `screen_window::show` が取る）。
    request: Option<Option<String>>,
    pending: Option<Pending>,
    /// 一覧で押された物（次の描きの始めに当てる）。
    choice: Option<Choice>,
    /// 出した PC と、その「操作する」の始め方。
    start: Option<(String, Start)>,
    /// 選んだばかりの PC と、最初の画像が出た時（`PRESS_HOLD` の間は押しを送らない）。
    hold: Option<(String, Option<Instant>)>,
    /// この回に PC の一覧を出した（一覧の間は、全部の PC へつないでおく＝`bridge`）。
    pub(super) list_shown: bool,
    /// 指定した名前の PC が無かった。
    missing: Option<String>,
    /// 一覧の中身の高さ（ウィンドウの真ん中に寄せるのに、前の回の値を使う）。
    list_h: f32,
    /// 「接続しています…」の行の高さ（消えた後も空けておく＝押している最中に下の行がずれない）。
    wait_h: f32,
    /// 全画面の道具を開いている・その場所・全画面にした時。
    pub(super) bar_open: bool,
    pub(super) bar_rect: Option<egui::Rect>,
    pub(super) full_since: Option<Instant>,
    /// 全画面の終わり方の大きい案内を出し始めた時・前の回に操作していたか・操作を始めた時の 1 回を出した。
    pub(super) hint_at: Option<Instant>,
    pub(super) was_operating: Option<bool>,
    pub(super) operate_hinted: bool,
    /// 名前の取っ手の横の「全画面を終了」が出た時（直後の押しは受けない）。
    pub(super) exit_since: Option<Instant>,
    /// 全画面でポインターが上の端に来た時・取っ手を出している。
    pub(super) edge_since: Option<Instant>,
    pub(super) handle_out: bool,
    /// 全画面で大きく名前を出した PC と、その時。
    pub(super) named: Option<(String, Instant)>,
}

impl Remote {
    /// 画像の欄の描きの始めに: `has_picture`＝画像がある・`may_control`＝操作できて「見る」を選んでいない。
    pub(super) fn begin_for(&mut self, pc: &str, now: Instant, has_picture: bool, may_control: bool) -> Begin {
        let Some((_, start)) = self.start.as_mut().filter(|(p, _)| p == pc) else { return Begin::Keep };
        if let Start::Picked { until } = *start {
            if now <= until {
                if may_control && !has_picture {
                    return Begin::Keep;
                }
                self.start = None;
                return if may_control { Begin::Operate } else { Begin::Keep };
            }
            *start = Start::Auto;
        }
        if may_control { Begin::Offer } else { Begin::Keep }
    }

    /// 利用者が `pc` の「見る／操作する」を決めた（予約と「押すと操作」は終わり）。
    pub(super) fn settled(&mut self, pc: &str) {
        if self.start.as_ref().is_some_and(|(p, _)| p == pc) {
            self.start = None;
        }
    }

    /// 画像を出せない（一時停止・切断など）のを描いた: 予約は捨て、戻った時は映すだけ。
    /// `connecting`＝つなぎ直している最中（選んだばかりの予約は、つながるまで残す）。
    pub(super) fn interrupted(&mut self, pc: &str, connecting: bool) {
        let picked = self.start.as_ref().is_some_and(|(p, s)| p == pc && matches!(s, Start::Picked { .. }));
        if !(connecting && picked) {
            self.start = Some((pc.to_owned(), Start::Auto));
        }
    }

    /// 画像を出した回: まだ押しもキーも相手へ送らないなら、残りの時間。
    pub(super) fn hold_left(&mut self, pc: &str, now: Instant) -> Option<Duration> {
        let (_, at) = self.hold.as_mut().filter(|(p, _)| p == pc)?;
        let at = *at.get_or_insert(now);
        let left = PRESS_HOLD.checked_sub(now.saturating_duration_since(at)).filter(|d| !d.is_zero());
        if left.is_none() {
            self.hold = None;
        }
        left
    }

    /// ウィンドウを新しく作った: 前のウィンドウの控えは持ち越さない。
    pub(super) fn fresh_window(&mut self) {
        (self.start, self.hold, self.missing) = (None, None, None);
        (self.bar_open, self.list_h, self.wait_h, self.named) = (false, 0.0, 0.0, None);
    }
}

impl UiState {
    /// 「リモート」のウィンドウを出す頼み。`target`＝映す PC の名前か id（None なら、ウィンドウがあれば前へ出すだけ・無ければ前に見ていた PC か一覧）。
    pub fn open_remote(&mut self, target: Option<String>) {
        self.screen.remote.request = Some(target);
    }

    /// まだ出していない頼みがある（最小化した本体を戻すのに `screen_window_logic` が見る）。
    pub(super) fn remote_requested(&self) -> bool {
        self.screen.remote.request.is_some()
    }

    /// 「リモート」のウィンドウの PC の一覧が見えている（この間は、全部の PC へつないでおく）。
    pub fn screen_picker_visible(&self, is_minimized: impl Fn(isize) -> bool) -> bool {
        self.screen.remote.list_shown && self.screen_window_visible(is_minimized)
    }

    /// その PC を選ぶと「見る」で始まるか。
    pub(super) fn remote_view_only(&self, pc: &str) -> bool {
        self.panes.remote.view_only.iter().any(|p| p == pc)
    }

    /// か「操作する」を選んだ。
    pub(super) fn remote_prefer(&mut self, pc: &str, view: bool) {
        let list = &mut self.panes.remote.view_only;
        list.retain(|p| p != pc);
        if view {
            list.push(pc.to_owned());
        }
        self.screen.remote.settled(pc);
    }

    /// 利用者が PC を選んだ（一覧・切り替え・起動の引数・右の欄の「別のウィンドウで開く」）: 映して、一時停止は解き、画像が出たら「操作する」。
    pub(super) fn remote_select(&mut self, pc: String) {
        let until = self.screen.now() + PICK_FOR;
        let r = &mut self.screen.remote;
        (r.start, r.hold) = (Some((pc.clone(), Start::Picked { until })), Some((pc.clone(), None)));
        self.remote_show(pc);
    }

    /// 前に見ていた PC を自動で映す: 映すだけで、画像を押すと「操作する」。
    fn remote_auto(&mut self, pc: String) {
        let r = &mut self.screen.remote;
        (r.start, r.hold) = (Some((pc.clone(), Start::Auto)), None);
        self.remote_show(pc);
    }

    fn remote_show(&mut self, pc: String) {
        let r = &mut self.screen.remote;
        (r.pending, r.missing) = (None, None);
        self.screen.resume();
        self.set_screen_window_pc(Some(pc));
    }
}

/// 開く頼みを取る（ウィンドウが無ければ呼ぶ側が先に作る）。中の Some は行き先の名前。
pub(super) fn take_request(st: &mut UiState) -> Option<Option<String>> {
    st.screen.remote.request.take()
}

/// 開いた時の行き先を決める。`existed`＝ウィンドウはもう出ていた。
pub(super) fn aim(st: &mut UiState, target: Option<String>, existed: bool) {
    let now = st.screen.now();
    let r = &mut st.screen.remote;
    match target {
        Some(name) => (r.pending, r.missing) = (Some(Pending::Named(name)), None),
        None if !existed => (r.pending, r.missing) = (Some(Pending::Last(now + WAIT_LAST)), None),
        None => {}
    }
}

fn find(model: &Model, st: &UiState, name: &str) -> Option<String> {
    let want = name.trim().to_lowercase();
    let by_id = model.pcs.iter().find(|p| p.id == name);
    by_id.or_else(|| model.pcs.iter().find(|p| p.id.to_lowercase() == want || st.pc_label(model, &p.id).to_lowercase() == want || p.name.to_lowercase() == want)).map(|p| p.id.clone())
}

fn ready(model: &Model, id: &str) -> bool {
    model.pc(id).is_some_and(|p| p.link == PcLink::Connected) && model.screens.get(id).is_some_and(|s| s.state == ScreenState::Ready)
}

/// ウィンドウを描く前に: 一覧で押された物・待っている行き先・無くなった PC を当てる。
pub(super) fn resolve(ctx: &egui::Context, model: &Model, st: &mut UiState) {
    match st.screen.remote.choice.take() {
        Some(Choice::Pc(id)) => st.remote_select(id),
        Some(Choice::List) => {
            let r = &mut st.screen.remote;
            (r.pending, r.missing, r.start, r.hold) = (None, None, None, None);
            r.wait_h = 0.0;
            st.set_screen_window_pc(None);
        }
        None => {}
    }
    let now = st.screen.now();
    match st.screen.remote.pending.take() {
        Some(Pending::Named(name)) => {
            if model.pcs.is_empty() {
                st.screen.remote.pending = Some(Pending::Named(name));
            } else if let Some(id) = find(model, st, &name) {
                st.remote_select(id);
            } else {
                st.screen.remote.missing = Some(name);
                st.set_screen_window_pc(None);
            }
        }
        Some(Pending::Last(until)) => {
            if let Some(id) = st.panes.remote.last_pc.clone() {
                if ready(model, &id) {
                    st.remote_auto(id);
                } else if now < until && (model.pcs.is_empty() || model.pc(&id).is_some_and(|p| p.link == PcLink::Connecting || p.link == PcLink::Connected)) {
                    st.screen.remote.pending = Some(Pending::Last(until));
                    ctx.request_repaint_after(until - now);
                }
            }
        }
        None => {}
    }
    if st.screen_window().is_some_and(|pc| model.pc(pc).is_none()) {
        st.set_screen_window_pc(None);
    }
}

/// 一覧を出しているウィンドウで、描く前に: 何か押した・打ったら、前に見ていた PC を自動で映すのをやめる。
pub(super) fn watch_input(ctx: &egui::Context, st: &mut UiState) {
    use egui::{Event, Key};
    let acted = ctx.input(|i| {
        i.events.iter().any(|e| match e {
            Event::PointerButton { pressed: true, .. } | Event::Text(_) | Event::Paste(_) => true,
            Event::Key { key, pressed: true, repeat: false, .. } => !matches!(key, Key::ShiftLeft | Key::ShiftRight | Key::ControlLeft | Key::ControlRight | Key::AltLeft | Key::AltRight | Key::SuperLeft | Key::SuperRight),
            _ => false,
        })
    });
    if acted && matches!(st.screen.remote.pending, Some(Pending::Last(_))) {
        st.screen.remote.pending = None;
        ctx.request_repaint();
    }
}

/// 一覧の 1 台の様子と、押せるか。
fn status(pc: &Pc, share: &ScreenShare) -> (String, bool) {
    if share.state == ScreenState::Own {
        return (t("remote.own").to_owned(), false);
    }
    match &pc.link {
        PcLink::Connecting => (t("remote.connecting").to_owned(), false),
        PcLink::Down(why) => (tf("list.link_down", &[("head", pc_core::terms::cant_connect()), ("why", why.as_str())]), false),
        PcLink::LoginExpired => (t("list.login_expired").to_owned(), false),
        PcLink::Connected => match share.state {
            ScreenState::Ready if share.blocked => (t("remote.locked").to_owned(), true),
            ScreenState::Ready if share.keys => (t("remote.ready_control").to_owned(), true),
            ScreenState::Ready => (t("remote.ready_view").to_owned(), true),
            ScreenState::Old => (t("remote.old").to_owned(), false),
            _ => (t("remote.offline").to_owned(), false),
        },
    }
}

/// 一覧の 1 台分のカード。
struct Card<'a> {
    name: String,
    note: String,
    link: &'a PcLink,
    usable: bool,
    /// 切り替えの一覧で、今映している PC。
    current: bool,
    /// 前に見ていた PC。
    last: bool,
}

/// カードを描く。押されたら true。
fn card(ui: &mut egui::Ui, skin: &Skin, c: &Card<'_>) -> bool {
    let body = egui::TextStyle::Body.resolve(ui.style());
    let small = egui::TextStyle::Small.resolve(ui.style());
    let name_font = egui::TextStyle::Heading.resolve(ui.style());
    let (pad, gap) = (skin.sp(10.0), skin.sp(6.0));
    let w = ui.available_width();
    // 名前は、つながりの印の右に間を空けて（印の幅は字の大きさで変わる）
    let (mark, mark_color, _) = super::list::link_view(skin, c.link);
    let mark = ui.painter().layout_no_wrap(mark.to_owned(), body, mark_color);
    let left = pad + mark.size().x + skin.sp(8.0);
    let badge = c.last.then(|| ui.painter().layout_no_wrap(t("remote.last").to_owned(), small.clone(), skin.accent_text));
    let badge_w = badge.as_ref().map_or(0.0, |g| g.size().x + skin.sp(12.0));
    let ink = if c.usable { skin.text_main } else { skin.text_faint };
    let top = ui.painter().layout(c.name.clone(), name_font, ink, (w - left - pad - badge_w).max(40.0));
    let low = ui.painter().layout(c.note.clone(), small, skin.text_muted, (w - left - pad).max(40.0));
    let h = (2.0 * pad + top.size().y + gap + low.size().y).max(skin.hit() * 1.6);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, h), if c.usable { egui::Sense::click() } else { egui::Sense::hover() });
    let label = tf("remote.row", &[("name", &c.name), ("status", &c.note)]);
    resp.widget_info(|| egui::WidgetInfo::labeled(if c.usable { egui::Role::Button } else { egui::Role::Label }, true, &label));
    let resp = if c.usable { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp };
    let r = egui::CornerRadius::same(skin.rounding);
    let pressed = c.usable && resp.is_pointer_button_down_on();
    if c.usable {
        let fill = if pressed { skin.accent_soft } else if resp.hovered() { skin.hover_fill() } else { skin.bg_card };
        ui.painter().rect_filled(rect, r, fill);
    }
    if skin.double_edge() {
        skin.paint_bevel(ui.painter(), rect, c.usable && !pressed);
    } else {
        ui.painter().rect_stroke(rect, r, egui::Stroke::new(1.0, skin.border_sub), egui::StrokeKind::Inside);
    }
    if c.current || resp.has_focus() {
        ui.painter().rect_stroke(rect, r, egui::Stroke::new(2.0, skin.accent), egui::StrokeKind::Inside);
    }
    let y = rect.center().y - (top.size().y + gap + low.size().y) / 2.0;
    ui.painter().galley(egui::pos2(rect.left() + pad, y + (top.size().y - mark.size().y) / 2.0), mark, mark_color);
    let name_h = top.size().y;
    ui.painter().galley(egui::pos2(rect.left() + left, y), top, ink);
    ui.painter().galley(egui::pos2(rect.left() + left, y + name_h + gap), low, skin.text_muted);
    if let Some(badge) = badge {
        let at = egui::pos2(rect.right() - pad - badge.size().x, y + (name_h - badge.size().y) / 2.0);
        let back = egui::Rect::from_min_size(at, badge.size()).expand2(egui::vec2(skin.sp(6.0), 2.0));
        ui.painter().rect_stroke(back, r, egui::Stroke::new(1.0, skin.accent_text), egui::StrokeKind::Inside);
        ui.painter().galley(at, badge, skin.accent_text);
        let mark = ui.interact(back, resp.id.with("last"), egui::Sense::hover());
        mark.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, t("remote.last")));
    }
    resp.clicked()
}

/// PC の一覧（1 台ずつのカード）。返り値＝押された PC。
fn rows(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &UiState, current: Option<&str>) -> Option<String> {
    let mut hit = None;
    let none = ScreenShare::default();
    for (n, pc) in st.ordered_pcs(model).into_iter().enumerate() {
        if n > 0 {
            ui.add_space(skin.sp(8.0));
        }
        let (note, usable) = status(pc, model.screens.get(&pc.id).unwrap_or(&none));
        let current = current == Some(pc.id.as_str());
        // 今映している PC には「前回表示」を付けない
        let last = !current && st.panes.remote.last_pc.as_deref() == Some(pc.id.as_str());
        let c = Card { name: st.pc_label(model, &pc.id), note, link: &pc.link, usable, current, last };
        if card(ui, skin, &c) {
            hit = Some(pc.id.clone());
        }
    }
    hit
}

/// ウィンドウの中の PC の一覧の画面（PC を選んでいない時）。
pub(super) fn picker(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState) {
    st.screen.remote.list_shown = true;
    let body = |ui: &mut egui::Ui, st: &mut UiState| {
        let avail = ui.available_width();
        let w = avail.min(LIST_MAX);
        skin.scroll(ui, skin.vscroll().id_salt("remote_list").auto_shrink([false, false]), |ui| {
            // ウィンドウの真ん中へ（高さは前の回に測った物）
            let top = ((ui.available_height() - st.screen.remote.list_h) / 2.0).max(0.0);
            ui.add_space(top);
            let column = w - skin.sp(16.0);
            let drawn = ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(((avail - column) / 2.0).max(0.0));
                ui.vertical(|ui| {
                    ui.set_width(column);
                    list_body(ui, skin, model, st);
                });
            });
            let h = drawn.response.rect.height();
            if (h - st.screen.remote.list_h).abs() > 0.5 {
                st.screen.remote.list_h = h;
                ui.ctx().request_discard("PC の一覧の高さが変わった");
                ui.ctx().request_repaint();
            }
        });
    };
    if skin.windowed() {
        skin.window_with_bar(ui, |ui| skin.page_title(ui, t("remote.open")), |ui| body(ui, st));
    } else {
        ui.vertical_centered(|ui| skin.title_strip(ui, |ui| skin.page_title(ui, t("remote.open"))));
        ui.add_space(skin.sp(8.0));
        body(ui, st);
    }
}

fn list_body(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState) {
    let line = |ui: &mut egui::Ui, text: String, color: egui::Color32| ui.add(egui::Label::new(RichText::new(text).color(color)).wrap());
    let waiting = st.panes.remote.last_pc.as_ref().filter(|_| matches!(st.screen.remote.pending, Some(Pending::Last(_)))).map(|id| st.pc_label(model, id));
    if let Some(name) = waiting {
        let drawn = ui.vertical(|ui| {
            line(ui, tf("remote.waiting", &[("name", &name)]), skin.text_main);
            ui.add_space(skin.sp(4.0));
            if skin.btn(ui, true, t("remote.stop_waiting"), BtnRole::Normal).clicked() {
                st.screen.remote.pending = None;
                ui.ctx().request_repaint();
            }
            ui.add_space(skin.sp(12.0));
        });
        st.screen.remote.wait_h = drawn.response.rect.height();
    } else if st.screen.remote.wait_h > 0.0 {
        ui.allocate_space(egui::vec2(ui.available_width(), st.screen.remote.wait_h));
    }
    if model.pcs.is_empty() {
        line(ui, t("remote.none").to_owned(), skin.text_muted);
        ui.add_space(skin.sp(8.0));
        if skin.btn_wrap(ui, true, t("remote.setup"), BtnRole::Primary).clicked() {
            // 本体の「はじめに」（新しい会話の画面が開いていれば、書きかけを残して設定の「連携」）を開いて前へ出す
            if st.new_session.is_none() {
                (st.settings_open, st.welcome_open) = (false, true);
            } else {
                st.settings_open = true;
            }
            st.raise_main = true;
            ui.ctx().request_repaint();
        }
        return;
    }
    if let Some(name) = st.screen.remote.missing.clone() {
        line(ui, tf("remote.not_found", &[("name", &name)]), skin.danger);
        ui.add_space(skin.sp(4.0));
    }
    line(ui, t("remote.choose").to_owned(), skin.text_muted);
    ui.add_space(skin.sp(8.0));
    if let Some(id) = rows(ui, skin, model, st, None) {
        st.screen.remote.choice = Some(Choice::Pc(id));
        ui.ctx().request_repaint();
    }
}

/// ウィンドウの上の PC の名前のボタンに出す字（長い名前は切る）。
pub(super) fn switcher_text(model: &Model, st: &UiState, pc: &str) -> String {
    let name = st.pc_label(model, pc);
    let mut chars = name.chars();
    let short: String = chars.by_ref().take(NAME_CHARS).collect();
    if chars.next().is_some() { format!("{short}…") } else { short }
}

/// ウィンドウの上の PC の名前のボタン。押すと PC の一覧（と、画面が 2 枚以上ならその番号）。`monitors`＝画面の番号と出ているか。
pub(super) fn switcher(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState, pc: &str, monitors: &[(u8, bool)]) {
    let name = st.pc_label(model, pc);
    let short = switcher_text(model, st, pc);
    let resp = skin.icon_text_btn(ui, true, Icon::ChevronDown, &short, BtnRole::Normal, false);
    let spoken = tf("remote.switch", &[("name", &name)]);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &spoken));
    let resp = resp.on_hover_text(spoken.clone());
    egui::Popup::menu(&resp).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        st.screen.remote.list_shown = true;
        ui.set_width(MENU_W.min(ui.ctx().content_rect().width() - 24.0));
        // PC の行だけを送る（下の画面の番号と「PC の一覧」はいつも見える）。低いウィンドウではウィンドウに収まる高さで
        let footer = skin.hit() * if monitors.is_empty() { 1.5 } else { 3.2 };
        let tall = (ui.ctx().content_rect().height() - 2.0 * skin.hit() - footer).max(skin.hit() * 1.8);
        // 下限も同じ高さにする（前の回の大きさに合わせると、下の行の分だけ毎回ふくらんで押す所が動く）
        skin.scroll(ui, egui::ScrollArea::vertical().id_salt("remote_switch").max_height(tall).min_scrolled_height(tall), |ui| {
            if let Some(id) = rows(ui, skin, model, st, Some(pc)) {
                st.screen.remote.choice = Some(Choice::Pc(id));
                ui.ctx().request_repaint();
                ui.close();
            }
        });
        if !monitors.is_empty() {
            skin.separator(ui, None);
            ui.add(egui::Label::new(RichText::new(t("remote.displays")).small().color(skin.text_muted)));
            ui.horizontal_wrapped(|ui| {
                for &(n, shown) in monitors {
                    // 押された形のボタン（出ている画面）をもう一度押しても何もしない
                    if skin.toggle_btn(ui, true, shown, tf("screen.monitor", &[("n", &n.to_string())])).clicked() && !shown {
                        st.screen.mon.insert(pc.to_owned(), n);
                        ui.ctx().request_repaint();
                        ui.close();
                    }
                }
            });
        }
        skin.separator(ui, None);
        if skin.btn(ui, true, t("remote.list"), BtnRole::Normal).clicked() {
            st.screen.remote.choice = Some(Choice::List);
            ui.ctx().request_repaint();
            ui.close();
        }
    });
}
