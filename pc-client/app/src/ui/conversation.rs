//! 真ん中の会話。塊は**見えている所の前後だけ**描く（高さは描いた時に控える・未計測の塊は見積もりの高さ）。

use super::flow::{self, Flow, Slot};
use super::fold;
use super::jump;
use super::list;
use super::order::{self, HeadHas, HeadItem};
use super::panes::{PaneCmd, PaneView};
use super::skin::{BtnRole, HEAD_H, Icon, Skin, body_line};
use super::title::{real_name_hover, shown_title};
use super::{DetailLevel, UiState, cards, copy, forward, md, objects, tools, when};
use crate::model::*;
use eframe::egui::{self, Rect, RichText};
use pc_core::terms;
use pc_core::i18n::{t, tf};

/// 未計測の塊の見積もりの高さ（点・空きは別に足す）。AI の文1〜2行・道具の行・自分のふきだしの真ん中あたり。
const EST_HEIGHT: f32 = 34.0;
/// 自分の発言（ふきだし）の幅の上限（字の列に対する割合）。
const USER_MAX: f32 = 0.8;
/// 長い自分の発言を畳む高さ（点）。これを越えると、この高さで切って「全部見る」を出す。
const USER_FOLD_H: f32 = 176.0;
/// 見えている範囲の前後に余分に描く高さ（点）。
const MARGIN: f32 = 240.0;
/// 長文を折りたたむしきい値（文字数・行数）。
const LONG_CHARS: usize = 500;
const LONG_LINES: usize = 10;

/// 見始めの塊が揃うまで流れを隠す長さの上限（スマホ① `CONV_SETTLE_MS`）。サーバーは見始めの塊を 0.1 秒に 16 ずつ送り、送り切った後に `cs` を送る。
pub const SETTLE_MAX: std::time::Duration = std::time::Duration::from_millis(1500);
/// 隠し終わった後、置き場所（一番下・未読の塊・覚えた位置）へ送り直す回数（高さの見積もりが測った高さに替わる分）。
const PIN_FRAMES: u8 = 3;
/// 未読の塊・覚えた位置へ置く時の回数（手前の塊の高さが測れるまで、一番下より1回多く）。
const PIN_FRAMES_AT: u8 = 4;
/// 一番下から、この距離（点）以内に戻ったら追従を再開する（Orca と同じ 4px。前は 60px で、少し上を読みたいのに吸い付いた）。
pub const FOLLOW_ZONE: f32 = 4.0;
/// 「読み込み中です…」を出すまで待つ長さ（すぐ揃う時にちらつかない）。
const LOADING_DELAY: std::time::Duration = std::time::Duration::from_millis(250);
/// 未読から開く時、最初の未読の塊の上に見せる文脈の高さ（点）。
pub(super) const UNREAD_CONTEXT: f32 = 96.0;
/// 目次・「↑ ↓」・「次の未読へ」で飛んだ塊を一番上に置く時の、上に残す空き（点）。
pub(super) const JUMP_GAP: f32 = 12.0;
/// 飛んだ塊を光らせておく長さと、消えるまでの長さ（秒）。
const FLASH_HOLD: f64 = 0.5;
const FLASH_FADE: f64 = 0.9;
/// 途中まで読み進んでいる（塊の頭が画面の上に出ている）とみなす量（点）。
const INSIDE_MIN: f32 = 8.0;
/// 「↑ ↓」を会話の欄の下の中央の丸薬と並べられる最低の幅（点）。これより狭い欄では右の端の縦並びにする。
const JUMP_PAIR_MIN_W: f32 = 480.0;

/// 流れを動かす頼み（会話・塊の通し番号・塊の上端からのずれ・飛んだ塊を光らせるか）。
#[derive(Clone, Debug)]
pub(crate) struct JumpReq {
    pub sid: String,
    pub seq: u64,
    pub delta: f32,
    pub flash: bool,
}

/// 飛んだ塊を少し光らせる控え。`start` は光らせ始めた時刻（egui の秒・流れが置き終わってから決める）。
#[derive(Clone, Debug)]
pub(crate) struct Flash {
    pub sid: String,
    pub seq: u64,
    start: Option<f64>,
}
/// 「↓ 新着」の丸薬の、流れの下端からの空き（点）。
const TO_BOTTOM_MARGIN: f32 = 4.0;
/// 流れの下の丸薬（高さ 32）を出すのに要る、流れの場所の高さの下限（点）。これより低い（下の置き場が枠より伸びて流れの場所が無い）時は出さない。
const PILL_ROOM: f32 = 32.0;
/// 追従の位置合わせで、続けて描き直しを頼む回数の上限（収まらなくても止まらない）。
const CATCH_UP_FRAMES: u8 = 6;

/// 下への追従は「読み手の意思」で決める（手本 #1）。一番下にいる間は新しい字に付いて行き、上へ動かしたら切り、
/// 一番下から `FOLLOW_ZONE` 以内に戻ったら再開する。プログラムが動かしたスクロール（高さの見直しなど）では変えない。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Follow {
    pub on: bool,
    /// 切ってから、一度 `FOLLOW_ZONE` より遠くへ離れたか（少し上へ動かしただけの時は、そこに居続けられる）。
    left_zone: bool,
}

impl Default for Follow {
    fn default() -> Self {
        Self { on: true, left_zone: false }
    }
}

impl Follow {
    pub fn off() -> Self {
        Self { on: false, left_zone: false }
    }

    /// `dist` は一番下までの距離（点）・`user_up` は読み手が上へ動かした事（ホイール・つまみ・ドラッグ）。
    pub fn update(&mut self, dist: f32, user_up: bool) {
        if user_up {
            self.on = false;
            self.left_zone = dist > FOLLOW_ZONE;
        } else if !self.on {
            if dist > FOLLOW_ZONE {
                self.left_zone = true;
            }
            // 一番下まで戻った・遠くへ離れた後で FOLLOW_ZONE 以内に戻った
            if dist <= 1.0 || (self.left_zone && dist <= FOLLOW_ZONE) {
                *self = Self::default();
            }
        }
    }
}

/// 会話を開いた時に置く所。
#[derive(Clone, Copy, Debug, PartialEq)]
enum Target {
    Bottom,
    /// この通し番号の塊の上端から `delta` 点ずらした所（未読は少し上の文脈・覚えた位置はその塊の中の位置）。
    At { seq: u64, delta: f32 },
}

/// 会話ごとに覚える読んでいた位置（別の会話へ移って戻った時に同じ所で開く＝手本 #2）。一番上に見えていた塊と、その塊の上端からのずれ。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ViewPos {
    seq: u64,
    intra: f32,
}

/// 会話を開いた時の「流れを隠す・揃ったら置き場所へ送ってから見せる」の控えと、開いている間の追従・未読の線。
#[derive(Clone, Debug, Default)]
pub struct Settle {
    /// 今見ている会話。
    sid: String,
    /// この会話の中身（detail）が最初に見えた時（None＝まだ読み込み中）。
    since: Option<std::time::Instant>,
    /// 読み込み（中身が無い・見始めの塊が揃うのを待つ）を待ち始めた時刻（egui の秒・「読み込み中です…」を 250ms 遅らせて出す）。
    waiting: Option<f64>,
    /// 前のフレームで隠していたか。
    hidden: bool,
    /// 置き場所へ送る残りの回数。
    pin: u8,
    /// 流れの ScrollArea の鍵に混ぜる世代（開き直す・見せ始める度に進める＝新しい状態から始める）。
    generation: u32,
    /// 下への追従（読み手の意思）。
    pub(super) follow: Follow,
    /// 開いた時に置く所（None＝まだ決めていない＝中身が揃ってから決める）。
    target: Option<Target>,
    /// 「ここから未読」の線を引く塊の通し番号（この会話を開いている間は残す）。
    divider: Option<u64>,
    /// 流れの欄の高さ（前のフレームの物）。
    view_h: f32,
    /// 追従の位置合わせで続けて描き直しを頼んだ回数。
    catch: u8,
    /// 一番下までの距離（点・前のフレームの物）。
    pub(super) dist: f32,
    /// このフレームの流れは透明（置き場所へ送っている間）。
    pub(super) hidden_now: bool,
    /// 前のフレームの塊の数（増えたら位置合わせを数え直す）。
    last_n: usize,
    /// キー（PageUp 等）で頼まれた、次のコマで置くスクロールの位置。
    key_scroll: Option<f32>,
    /// 折りたたみを開閉した塊の通し番号・押した時のその塊の上端の画面での位置（流れの上端から）・開いたか。次のコマで上端を同じ所に置く（`fold.rs`）。
    fold: Option<(u64, f32, bool)>,
}

impl Settle {
    /// 中身が揃うまで・揃い直した時（置き場所をもう一度決める）。
    fn restart(&mut self) {
        self.pin = PIN_FRAMES;
        self.generation = self.generation.wrapping_add(1);
        self.target = None;
        self.divider = None;
        self.follow = Follow::default();
        self.catch = 0;
        self.last_n = 0;
    }
}

/// 枠の頭（会話の題の帯。会話を選んでいない枠はその頭）。低い枠でも題と×が消えないように、下の置き場（カード・入力欄）より先に場所を取る。
pub(super) fn show_head(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState, view: &PaneView<'_>) -> Option<PaneCmd> {
    let Some(session) = view.sid.and_then(|id| model.session(id)) else {
        // 会話を選んでいない枠（分けた直後・消えた会話）: 枠が複数なら閉じられる頭だけを出す
        // 一覧を閉じている間・レトロウィンドウは、1枚でも頭を出す＝閉じたまま開けなくなる・設定へ行けなくなるのを防ぐ
        return if view.multi || skin.windowed() || !st.left_open { empty_header(ui, skin, st, view) } else { None };
    };
    header(ui, skin, model, session, st, view)
}

/// 頭より下（頭と下の置き場の残り）: 流れ。会話を選んでいない枠は、中央に「選ぶか始める」を出す。
pub(super) fn show_body(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState, view: &PaneView<'_>) {
    let Some(session) = view.sid.and_then(|id| model.session(id)) else {
        empty_screen(ui, skin, model, st, view.sid.is_some());
        return;
    };
    if st.settle.sid != session.id {
        let mut fresh = Settle { sid: session.id.clone(), generation: st.settle.generation, ..Settle::default() };
        fresh.restart();
        st.settle = fresh;
    }
    body(ui, skin, model, st, session, view);
}

/// 何も選んでいない時の画面: 中央にアイコン・「会話を選ぶか、新しい会話を始めます」・「要対応 N 件を開く」「新しい会話 Ctrl+N」。
/// `gone` は前に開いていた会話が一覧に無い（読み込み中か消えた）時。
fn empty_screen(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState, gone: bool) {
    let urgent = list::urgent_count(model, &|s| st.list_shows(model, s));
    let avail = ui.available_rect_before_wrap();
    // 縦の中央（中身の高さの見積もり: アイコン 48＋字 2 行分＋ボタン）
    let content_h = 48.0 + 16.0 + 28.0 + 20.0 + skin.hit() + if gone { 28.0 } else { 0.0 };
    ui.allocate_ui_with_layout(avail.size(), egui::Layout::top_down(egui::Align::Center), |ui| {
        ui.add_space(((avail.height() - content_h) / 2.0).max(16.0));
        let (rect, _) = ui.allocate_exact_size(egui::vec2(48.0, 48.0), egui::Sense::hover());
        skin.paint_icon(ui.painter(), Icon::Chat, rect.center(), 48.0, skin.text_faint);
        ui.add_space(skin.sp(12.0));
        ui.label(RichText::new(t("conv.empty_head")).color(skin.text_muted));
        if gone {
            ui.label(RichText::new(t("conv.empty_loading")).small().color(skin.text_faint));
        }
        ui.add_space(skin.sp(16.0));
        ui.horizontal(|ui| {
            // 2つのボタンを中央に（幅は字から測る）
            let font = egui::TextStyle::Button.resolve(ui.style());
            let pad = ui.spacing().button_padding.x * 2.0;
            let w = |t: &str| ui.painter().layout_no_wrap(t.to_owned(), font.clone(), skin.text_main).size().x + pad;
            let (urgent_text, new_text) = (tf("conv.urgent_open", &[("urgent", &(urgent).to_string())]), t("conv.new_ctrl_n"));
            let total = (if urgent > 0 { w(&urgent_text) + ui.spacing().item_spacing.x } else { 0.0 }) + w(new_text);
            ui.add_space(((ui.available_width() - total) / 2.0).max(0.0));
            if urgent > 0 && skin.btn(ui, true, &urgent_text, BtnRole::Normal).clicked() {
                if let Some(id) = list::next_urgent(model, None, &|s| st.list_shows(model, s)) {
                    st.settings_open = false;
                    st.select(id.to_owned());
                }
            }
            if skin.btn(ui, model.caps.can_handoff, new_text, BtnRole::Normal).clicked() {
                st.settings_open = false;
                st.open_new_session(model);
            }
        });
        // つないでいる PC が無い（「はじめに」を「あとで」で閉じた後など）: 連携への入口
        if model.pcs.is_empty() {
            ui.add_space(skin.sp(12.0));
            if skin.btn(ui, true, t("pair.group"), BtnRole::Primary).clicked() {
                st.welcome_open = true;
            }
        }
    });
}

/// 頭より下: 流れ。
fn body(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState, session: &Session, view: &PaneView<'_>) {
    let Some(detail) = model.detail(&session.id) else {
        st.settle.since = None;
        st.settle.restart();
        if !view.live {
            ui.label(RichText::new(t("conv.click_to_load")).color(skin.text_faint));
            return;
        }
        // すぐ届く時にちらつかないよう、「読み込み中です…」は 250ms たってから出す
        loading_text(ui, skin, st);
        return;
    };
    // 見始めの塊が届いている間（サーバーが cs を送るまで・長くても SETTLE_MAX）は流れを隠し、揃ったら一番下へ送ってから見せる
    let since = *st.settle.since.get_or_insert_with(std::time::Instant::now);
    let left = SETTLE_MAX.saturating_sub(since.elapsed());
    let hide = detail.filling && !left.is_zero();
    if st.settle.hidden && !hide {
        st.settle.restart();
    }
    st.settle.hidden = hide;
    if hide {
        ui.ctx().request_repaint_after(left + std::time::Duration::from_millis(30));
        loading_text(ui, skin, st);
        return;
    }
    st.settle.waiting = None;
    // 右のパネルの「物」から頼まれた移動: この会話の流れを、その物の塊の所へ置き直す（下への追従は切る）
    if st.jump_to.as_ref().is_some_and(|r| r.sid == session.id) {
        if let Some(r) = st.jump_to.take().filter(|r| detail.blocks.iter().any(|b| b.seq == r.seq)) {
            let divider = st.settle.divider;
            st.settle.restart();
            if r.flash {
                // 目次・「↑ ↓」・「次の未読へ」: 「ここから未読」の線は残し、飛んだ塊を光らせる
                st.settle.divider = divider;
                st.flash = Some(Flash { sid: r.sid.clone(), seq: r.seq, start: None });
            }
            st.settle.follow = Follow::off();
            st.settle.pin = PIN_FRAMES_AT;
            st.settle.target = Some(Target::At { seq: r.seq, delta: r.delta });
        }
    }
    if st.settle.target.is_none() {
        decide_open(st, &session.id, &detail.blocks);
    }
    blocks(ui, skin, model, st, session, &detail.blocks, detail.more.as_ref());
}

/// 「読み込み中です…」（読み込みを待ち始めてから `LOADING_DELAY` たつまでは字を出さない・時刻は egui の秒）。
fn loading_text(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState) {
    let now = ui.input(|i| i.time);
    let from = *st.settle.waiting.get_or_insert(now);
    let left = LOADING_DELAY.as_secs_f64() - (now - from);
    if left <= 0.0 {
        ui.label(RichText::new(t("conv.loading")).color(skin.text_faint));
    } else {
        ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(left + 0.01));
    }
}

/// 会話の中身が揃った時に、置き場所を決める（手本 #1〜#3）: 未読があれば最初の未読の塊から（線を引く）・
/// 無ければ前に読んでいた位置・それも無ければ（初めて開く会話は）一番下。
fn decide_open(st: &mut UiState, sid: &str, blocks: &[Block]) {
    st.reads.reconcile(sid, blocks);
    let target = if let Some(i) = st.reads.first_unread(sid, blocks) {
        st.settle.divider = Some(blocks[i].seq);
        st.settle.follow = Follow::off();
        st.settle.pin = PIN_FRAMES_AT;
        Target::At { seq: blocks[i].seq, delta: -UNREAD_CONTEXT }
    } else if let Some(vp) = st.view_pos.get(sid).filter(|vp| blocks.iter().any(|b| b.seq == vp.seq)) {
        st.settle.follow = Follow::off();
        st.settle.pin = PIN_FRAMES_AT;
        Target::At { seq: vp.seq, delta: vp.intra }
    } else {
        st.settle.follow = Follow::default();
        Target::Bottom
    };
    st.settle.target = Some(target);
}

/// 枠の頭の下地: 頭をつかんで別の枠へ落とすと中身が入れ替わり、Wa-Ai のウィンドウの外で離すと別のウィンドウになる（つかんだ事は `UiState::pane_drag` に入れ、落とす所の描きと入れ替え・ウィンドウにするのは `panes::show`）。
/// 右クリックの一覧に「左の枠と入れ替える」等と「別のウィンドウで開く」（外のウィンドウの頭では「Wa-Ai に戻す」）。
/// 頭の中のボタンより先に登録する（後から描いたボタンが上になる＝ボタンは今まで通り押せる）。入れ替えもウィンドウの外へ出すのもできない枠（空の 1 枚・ウィンドウが上限）では何も足さない。
fn head_grab(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, view: &PaneView<'_>) -> Option<PaneCmd> {
    let draggable = !view.swap_dirs.is_empty() || view.can_float;
    if !draggable && !view.float {
        return None;
    }
    let h = if skin.windowed() { skin.hit() + 2.0 } else { HEAD_H.max(skin.hit() + 2.0) };
    let rect = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(ui.available_width(), h));
    // 識別子は枠の名札（並びが変わっても同じ枠の物）・右クリックの一覧もこの識別子から決まる
    let id = ui.scope_id().with(("pane_head_grab", view.uid));
    let resp = ui.interact(rect, id, if view.float { egui::Sense::click() } else { egui::Sense::click_and_drag() });
    let resp = if view.float { resp } else { resp.on_hover_cursor(egui::CursorIcon::Grab) };
    if resp.drag_started() && draggable {
        st.pane_drag = Some(view.idx);
    }
    let mut cmd = None;
    resp.context_menu(|ui| {
        ui.set_min_width(skin.sp(220.0));
        for d in &view.swap_dirs {
            if super::new_session::pick_row(skin, ui, true, false, d.label()).clicked() {
                cmd = Some(PaneCmd::Swap(*d));
                ui.close();
            }
        }
        if view.can_float && super::new_session::pick_row(skin, ui, true, false, t("float.open")).clicked() {
            cmd = Some(PaneCmd::Float);
            ui.close();
        }
        if view.float && super::new_session::pick_row(skin, ui, true, false, t("float.dock")).clicked() {
            cmd = Some(PaneCmd::Dock);
            ui.close();
        }
    });
    cmd
}

/// 枠の頭の「分ける」「×」「Wa-Ai に戻す」の 1 つ。押された頼みを返す。
fn pane_button(ui: &mut egui::Ui, skin: &Skin, view: &PaneView<'_>, item: HeadItem, side: f32) -> Option<PaneCmd> {
    match item {
        // 足せない時は押せない（訳は乗せた時に出る）。押せる時は、空の枠が右に増え、次に一覧で選んだ会話がそこへ開く
        HeadItem::Split => {
            let blocked = view.split_blocked.as_deref();
            skin.icon_tile_sized(ui, blocked.is_none(), None, Icon::Split, t("conv.split"), side).on_hover_text(blocked.unwrap_or(split_tip())).clicked().then_some(PaneCmd::Split)
        }
        HeadItem::Close => skin.icon_tile_sized(ui, true, None, Icon::Close, "×", side).on_hover_text(t("conv.close_pane_hover")).clicked().then_some(PaneCmd::Close),
        // 外のウィンドウ: 閉じるのは OS のウィンドウの×（会話は一覧に残る）
        HeadItem::Dock => skin.icon_tile_sized(ui, true, None, Icon::Dock, t("float.dock"), side).on_hover_text(t("float.dock_hover")).clicked().then_some(PaneCmd::Dock),
        _ => None,
    }
}

/// 頭の 1 段を、左の部分と、右の端に寄せた幅 `right_w` の部分に分ける（呼ぶ側は左→右の順に作る＝読み上げと Tab の順も見た目と同じ）。
fn split_row(ui: &egui::Ui, right_w: f32, gap: f32) -> (egui::Rect, egui::Rect) {
    let row = ui.available_rect_before_wrap();
    let at = (row.right() - right_w).max(row.left());
    let left = egui::Rect::from_min_max(row.min, egui::pos2((at - gap).max(row.left()), row.bottom()));
    (left, egui::Rect::from_min_max(egui::pos2(at, row.top()), row.max))
}

/// 右の部分に使う幅（ボタン `n` 個・間 `gap`）。
fn buttons_w(n: usize, side: f32, gap: f32) -> f32 {
    (n as f32 * (side + gap) - gap).max(0.0)
}

/// 左→右に並べる子の画面。
fn row_at(rect: egui::Rect) -> egui::UiBuilder {
    egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::left_to_right(egui::Align::Center))
}

/// 会話の無い枠の頭の右の端（分ける・×。外のウィンドウは「Wa-Ai に戻す」）。
fn empty_buttons(ui: &mut egui::Ui, skin: &Skin, view: &PaneView<'_>, side: f32) -> Option<PaneCmd> {
    let has = HeadHas { float: view.float, can_close: view.can_close, ..HeadHas::default() };
    let items: Vec<HeadItem> = order::head(&has, false, false).into_iter().filter(|i| matches!(i, HeadItem::Split | HeadItem::Close | HeadItem::Dock)).collect();
    let gap = ui.spacing().item_spacing.x;
    let (_, right) = split_row(ui, buttons_w(items.len(), side, gap), gap);
    ui.scope_builder(row_at(right), |ui| {
        ui.spacing_mut().item_spacing.x = gap;
        items.into_iter().fold(None, |cmd, item| pane_button(ui, skin, view, item, side).or(cmd))
    })
    .inner
}

/// 「分ける」の説明。
fn split_tip() -> &'static str {
    t("conv.split_tip")
}
/// 題の右の細目（PC・モデル・エフォート）を出すのに要る幅の下限（点）。
const META_MIN_W: f32 = 48.0;
/// 会話の頭で、題に残す幅の下限（点）。アイコンを全部並べるとこれを割る狭い頭では、使う事の少ないアイコンを「⋯」へ入れる。
const HEAD_TITLE_MIN: f32 = 160.0;
/// どんなに狭くても題に残す字の数（超える分は「…」・スマホと同じ決まり）。
const HEAD_TITLE_CHARS: usize = 3;
/// 狭い頭で小さくするボタンの一辺の下限（点・押せる大きさ。タッチの間は小さくしない）と、詰めた時の間。
const TILE_MIN: f32 = 24.0;
const TILE_GAP_TIGHT: f32 = 1.0;

/// 「⋯」でもまだ題の 3 文字が入らない頭で、ほかに畳んだ物（畳む順はサイドバーのボタン〈輪でも開ける〉→ AI のロゴ → 「リモート」〈一覧を閉じている間〉→ 一覧の開け閉め）。
#[derive(Clone, Copy, Default)]
struct Folded {
    side: bool,
    logo: bool,
    remote: bool,
    list: bool,
}

/// 題の最初の `HEAD_TITLE_CHARS` 字＋「…」の幅（題がそれより短ければ題の幅）。
fn title_min_w(ui: &egui::Ui, title: &str) -> f32 {
    let head: String = title.chars().take(HEAD_TITLE_CHARS).collect();
    let shown = if head.len() < title.len() { format!("{head}…") } else { head };
    let font = egui::TextStyle::Heading.resolve(ui.style());
    ui.painter().layout_no_wrap(shown, font, egui::Color32::PLACEHOLDER).size().x + 2.0
}

/// 引き継ぎの並びの中の、頭の項目に当たる物。
fn handoff_of(handoffs: &[HandoffAction], item: HeadItem) -> Option<&HandoffAction> {
    handoffs.iter().find(|a| handoff_item(a) == item)
}

fn handoff_item(a: &HandoffAction) -> HeadItem {
    match a {
        HandoffAction::NewSession(_) => HeadItem::Handoff,
        HandoffAction::OpenOnPc { .. } => HeadItem::OpenOnPc,
        HandoffAction::OpenTerminal { .. } => HeadItem::OpenTerminal,
    }
}

/// 狭い頭の「⋯」: 頭に入らない物を、頭と同じ順（`order::HEAD_ORDER`）の字の一覧で。群の間は区切り線。押された枠の頼みを返す。
#[allow(clippy::too_many_arguments)]
fn header_more(ui: &mut egui::Ui, skin: &Skin, model: &Model, s: &Session, st: &mut UiState, view: &PaneView<'_>, handoffs: &[HandoffAction], has: &HeadHas, folded: Folded, side: f32) -> Option<PaneCmd> {
    let mut cmd = None;
    let r = skin.icon_tile_sized(ui, true, None, Icon::More, t("conv.more"), side).on_hover_text(t("conv.more_hover"));
    egui::Popup::menu(&r).show(|ui| {
        ui.set_min_width(skin.sp(220.0));
        // 頭の左端から畳んだ一覧の開け閉めは、いちばん上
        if folded.list && skin.toggle_btn(ui, true, st.left_open, t("conv.sidebar_left")).clicked() {
            st.left_open = !st.left_open;
        }
        if folded.remote && skin.toggle_btn(ui, true, false, t("remote.open")).on_hover_text(t("remote.open_hover")).clicked() {
            st.open_remote(None);
            ui.ctx().request_repaint();
        }
        let mut group = (folded.list || folded.remote).then_some(0);
        let can = model.caps.can_handoff;
        for item in order::menu(has, folded.side) {
            if group.is_some_and(|g| g != item.group()) {
                skin.separator(ui, None);
            }
            group = Some(item.group());
            match item {
                HeadItem::Level => {
                    let level = st.detail_level;
                    if skin.toggle_btn(ui, true, level == DetailLevel::All, &tf("conv.level_btn", &[("level", &(level.label()).to_string())])).on_hover_text(tf("conv.level_switch", &[("level", &(level.other().label()).to_string())])).clicked() {
                        st.detail_level = level.other();
                    }
                }
                HeadItem::OpenOnPc | HeadItem::OpenTerminal | HeadItem::Handoff => match handoff_of(handoffs, item) {
                    Some(HandoffAction::NewSession(d)) => {
                        if skin.toggle_btn(ui, can && d.blocked.is_none(), false, t("cards.handoff")).clicked() {
                            st.open_handoff(model, &s.id, d);
                        }
                    }
                    Some(HandoffAction::OpenOnPc { pc_id }) => {
                        if skin.toggle_btn(ui, can, false, t("cards.open_pc")).clicked() {
                            st.push(Action::OpenOnPc { session: s.id.clone(), pc_id: pc_id.clone() });
                        }
                    }
                    Some(HandoffAction::OpenTerminal { pc_id }) => {
                        if skin.toggle_btn(ui, can, false, t("cards.open_term")).on_hover_text(t("conv.term_continue")).clicked() {
                            st.open_conv_term(model, &s.id, pc_id);
                        }
                    }
                    None => {}
                },
                HeadItem::Terminal => {
                    if skin.toggle_btn(ui, true, st.term.is_some(), t("conv.terminal")).on_hover_text(t("conv.terminal_hover")).clicked() {
                        st.open_term(model, &s.pc_id);
                    }
                }
                HeadItem::Sidebar => {
                    if skin.toggle_btn(ui, st.side_fits, st.side_open && st.side_fits, t("conv.sidebar")).clicked() {
                        st.side_open = !st.side_open;
                    }
                }
                HeadItem::Split => {
                    let blocked = view.split_blocked.as_deref();
                    if skin.toggle_btn(ui, blocked.is_none(), false, t("conv.split")).on_hover_text(blocked.unwrap_or(split_tip())).clicked() {
                        cmd = Some(PaneCmd::Split);
                    }
                }
                HeadItem::Swap => {
                    for d in &view.swap_dirs {
                        if skin.toggle_btn(ui, true, false, d.label()).clicked() {
                            cmd = Some(PaneCmd::Swap(*d));
                        }
                    }
                }
                HeadItem::Float => {
                    if skin.toggle_btn(ui, true, false, t("float.open")).on_hover_text(t("float.open_hover")).clicked() {
                        cmd = Some(PaneCmd::Float);
                    }
                }
                // いつも頭に出ている物は「⋯」に重ねて出さない
                HeadItem::More | HeadItem::Dock | HeadItem::Close => {}
            }
        }
    });
    cmd
}

/// 左のサイドバー（会話の一覧）を閉じる・開くボタン（頭の左端）。枠が複数の時はフォーカスの枠の頭にだけ出す（Ctrl+B も同じ）。
/// 一覧を閉じている間は、一覧の頭の「リモート」の代わりをその右に出す（`remote`＝false なら「⋯」へ畳んだ）。
fn left_toggle(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, view: &PaneView<'_>, side: f32, remote: bool) {
    if view.float || (view.multi && !view.focused) {
        return; // 外のウィンドウには一覧が無い
    }
    let tip = if st.left_open { t("conv.list_close") } else { t("conv.list_open") };
    if skin.icon_tile_sized(ui, true, Some(st.left_open), Icon::SidebarLeft, t("conv.sidebar_left"), side).on_hover_text(tip).clicked() {
        st.left_open = !st.left_open;
    }
    let hover = || format!("{}\n{}", t("remote.open"), t("remote.open_hover"));
    if remote && !st.left_open && skin.icon_tile_sized(ui, true, None, Icon::Remote, t("remote.open"), side).on_hover_text(hover()).clicked() {
        st.open_remote(None);
        ui.ctx().request_repaint();
    }
}

/// 会話の無い枠の頭: 左に一覧の開け閉め・（枠が複数の時は）右に「分ける」「×」。設定の歯車は下のステータスバーの左端に固定（ここには置かない）。
fn empty_header(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, view: &PaneView<'_>) -> Option<PaneCmd> {
    let mut cmd = None;
    let grab = head_grab(ui, skin, st, view);
    let side = skin.hit().max(super::skin::ICON_TILE);
    // レトロウィンドウ: 会話の無い枠もウィンドウ（頭は「会話を選ぶ」・右に「分ける」「×」）
    if skin.windowed() {
        skin.title_strip(ui, |ui| {
            let gap = ui.spacing().item_spacing.x;
            let (left, _) = split_row(ui, buttons_w(2, side, gap), gap);
            ui.scope_builder(row_at(left), |ui| {
                ui.spacing_mut().item_spacing.x = skin.sp(8.0);
                left_toggle(ui, skin, st, view, side, true);
                let font = egui::TextStyle::Heading.resolve(ui.style());
                skin.bold_text(ui, t("conv.select_chat"), font, skin.head_color());
            });
            cmd = empty_buttons(ui, skin, view, side);
        });
        ui.add_space(skin.sp(6.0));
        return cmd.or(grab);
    }
    head_row(ui, skin, |ui| {
        left_toggle(ui, skin, st, view, side, true);
        if view.multi {
            cmd = empty_buttons(ui, skin, view, side);
        }
    });
    cmd.or(grab)
}

/// 頭の1段（高さ `HEAD_H`・タッチでは押せる高さに合わせて少し高く）。
fn head_row<R>(ui: &mut egui::Ui, skin: &Skin, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.scope(|ui| {
        ui.spacing_mut().interact_size.y = HEAD_H.max(skin.hit() + 2.0);
        ui.spacing_mut().item_spacing.x = skin.sp(4.0);
        ui.horizontal(add).inner
    })
    .inner
}

/// 会話の頭に出すブランチ名の字の上限と、隠す前に縮める下限（超える分は途中を「…」）。
const BRANCH_MAX: usize = 24;
const BRANCH_MIN: usize = 10;

/// 会話の頭の作業場所。
struct Place {
    /// 頭に出す短い名前（`place_names`）。
    folder: Option<String>,
    branch: Option<String>,
    /// 全部の字（小さいパネル・乗せた説明・写す字）。
    path: Option<String>,
    git: Option<String>,
}

impl Place {
    fn of(s: &Session) -> Place {
        let (folder, branch) = s.meta.as_ref().map(place_names).unwrap_or_default();
        let full = |v: Option<&String>| v.map(|x| x.trim().to_owned()).filter(|x| !x.is_empty());
        Place { folder, branch, path: full(s.meta.as_ref().and_then(|m| m.cwd.as_ref())), git: full(s.meta.as_ref().and_then(|m| m.branch.as_ref())) }
    }

    /// 全部を 1 つの字に（乗せた説明・読み上げの名前）。
    fn tip(&self) -> String {
        let lines = [self.path.as_ref().map(|p| tf("head.place", &[("path", p)])), self.git.as_ref().map(|b| tf("head.branch", &[("branch", b)]))];
        lines.into_iter().flatten().collect::<Vec<_>>().join("\n")
    }
}

/// 題の右の細目（`parts`: 先の `lead` 個が PC・モデル・エフォート、後ろがフォルダ・ブランチ）。入らない分は後ろから隠し、
/// 隠した物があれば題に乗せると全部出る。フォルダ・ブランチの字は押すと小さいパネル（全部の字とコピー）。
#[allow(clippy::too_many_arguments)]
fn head_meta(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, sid: &str, parts: &[String], lead: usize, place: &Place, title: egui::Response) {
    let sep = t("common.dot_sep");
    let color = if skin.windowed() { skin.head_color() } else { skin.text_faint };
    let font = egui::TextStyle::Small.resolve(ui.style());
    let room = ui.available_width();
    let too_wide = |v: &[String]| ui.painter().layout_no_wrap(v.join(sep), font.clone(), color).size().x > room - 1.0;
    let mut shown = parts.to_vec();
    if let (Some(branch), true) = (&place.branch, too_wide(&shown)) {
        for max in (BRANCH_MIN..BRANCH_MAX).rev() {
            if let Some(last) = shown.last_mut() {
                *last = elide_middle(branch, max);
            }
            if !too_wide(&shown) {
                break;
            }
        }
    }
    while shown.len() > 1 && too_wide(&shown) {
        shown.pop();
    }
    let visible = room >= META_MIN_W;
    if !visible || shown.len() < parts.len() {
        let mut all = parts[..lead].join(sep);
        let tip = place.tip();
        if !tip.is_empty() {
            all = if all.is_empty() { tip } else { format!("{all}\n{tip}") };
        }
        title.on_hover_text(all);
    }
    st.head_shown.insert(sid.to_owned(), if visible { shown.clone() } else { Vec::new() });
    if !visible {
        return;
    }
    ui.spacing_mut().item_spacing.x = 0.0;
    let cut = lead.min(shown.len());
    if cut > 0 {
        ui.add(egui::Label::new(RichText::new(shown[..cut].join(sep)).small().color(color)).truncate());
    }
    if shown.len() == cut {
        return;
    }
    let text = format!("{}{}", if cut > 0 { sep } else { "" }, shown[cut..].join(sep));
    let name = place.tip();
    let r = ui.add(egui::Label::new(RichText::new(text).small().color(color)).truncate().selectable(false).sense(egui::Sense::click()));
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
    let r = r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(&name);
    egui::Popup::menu(&r).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        ui.set_min_width(skin.sp(220.0));
        ui.set_max_width(skin.sp(360.0));
        let rows = [("path", t("side.folder"), t("head.copy_path"), &place.path), ("branch", t("side.branch"), t("head.copy_branch"), &place.git)];
        for (key, head, copy_name, value) in rows {
            let Some(value) = value else { continue };
            ui.label(RichText::new(head).small().color(skin.text_muted));
            let mut job = egui::text::LayoutJob::single_section(value.clone(), egui::TextFormat::simple(egui::TextStyle::Body.resolve(ui.style()), skin.text_main));
            job.wrap.break_anywhere = true;
            ui.add(egui::Label::new(job).wrap());
            copy::labeled(ui, skin, st, egui::Id::unique(("head_place", sid, key)), copy_name, value);
        }
    });
}

/// 会話の頭（高さ約 36 の1段）:状態の点＋題（見出しの大きさ・太字）・右に引き継ぐ・PC で開く・サイドバー・分ける・×・表示レベルのアイコンボタン。
/// 状態の言葉は点にマウスを乗せた時に出す（頭に何度も書かない）。PC・AI の種類は、枠が1枚なら下のステータスバーにあるので出さない（複数の枠では枠ごとに PC の名前を題の右に）。
/// PC の名前・モデル・エフォートは題の右に小さく（別の行を取らない）。題を先に置き、残りが狭ければ題に乗せると出る。AI は頭のロゴで分かる（ロゴを持たない AI だけ字で足す）。
fn header(ui: &mut egui::Ui, skin: &Skin, model: &Model, s: &Session, st: &mut UiState, view: &PaneView<'_>) -> Option<PaneCmd> {
    let mut cmd = None;
    let handoffs: &[HandoffAction] = model.detail(&s.id).map(|d| d.handoffs.as_slice()).unwrap_or(&[]);
    // レトロウィンドウ: 頭はウィンドウのタイトルバー（濃紺の帯・字は白・状態の点も白＝形の記号で見分ける）。それ以外は今までの1段
    let windowed = skin.windowed();
    let grab = head_grab(ui, skin, st, view);
    let mut parts: Vec<String> = Vec::new();
    if view.multi {
        parts.push(st.pc_label(model, &s.pc_id));
        if super::logo::brand(&s.ai).is_none() {
            parts.push(s.ai.label().to_owned());
        }
    }
    // モデルは頭を大文字（opus → Opus）・エフォートは「エフォート 高」（共通の言葉の表 `pc_core::terms`）
    parts.extend(s.model.as_deref().map(terms::model_label));
    parts.extend(s.effort.as_deref().map(|e| format!("{} {}", terms::effort(), terms::effort_label(e))));
    // 続けて作業フォルダの名前とブランチ名（分かる物だけ）。並びの後ろから隠す＝ブランチ → フォルダ → エフォート → モデル
    let lead = parts.len();
    let place = Place::of(s);
    parts.extend(place.folder.clone());
    parts.extend(place.branch.as_deref().map(|b| elide_middle(b, BRANCH_MAX)));
    let head = |ui: &mut egui::Ui| {
        // 狭い頭は、間を詰める → ボタンを小さくする（一辺 24 まで）→ それでも題の 3 文字が入らなければ「⋯」へ畳む。左の部品＝一覧の開け閉め・状態の印・AI のロゴ
        let normal = skin.hit().max(super::skin::ICON_TILE);
        let small = if skin.touch_mode { normal } else { TILE_MIN };
        let gap = ui.spacing().item_spacing.x;
        let gap8 = skin.sp(8.0);
        let font = egui::TextStyle::Heading.resolve(ui.style());
        let row_h = ui.fonts_mut(|f| f.row_height(&font));
        let toggles = !(view.float || (view.multi && !view.focused));
        let logo_w = if super::logo::brand(&s.ai).is_some() { super::logo::size_for(row_h) + gap8 } else { 0.0 };
        let title_w = title_min_w(ui, &shown_title(s));
        // 一覧を閉じている間は、開け閉めの右に「リモート」も並ぶ
        let remote_icons = if toggles && !st.left_open { 1.0 } else { 0.0 };
        let left_w = |side: f32| if toggles { side + gap8 } else { 0.0 } + remote_icons * (side + gap8) + super::mark::size_for(row_h) + gap8 + logo_w;
        let has = HeadHas {
            open_on_pc: handoff_of(handoffs, HeadItem::OpenOnPc).is_some(),
            open_terminal: handoff_of(handoffs, HeadItem::OpenTerminal).is_some(),
            handoff: handoff_of(handoffs, HeadItem::Handoff).is_some(),
            terminal: !model.term_pcs.is_empty(),
            float: view.float,
            can_close: view.can_close,
            can_float: view.can_float,
            swap: !view.swap_dirs.is_empty(),
        };
        // 実際に並ぶ右のボタンの数（`order` の表から）
        let n_full = order::head(&has, false, false).len();
        let n_icons = n_full + 1;
        // レトロウィンドウのタイトルバーは左右の余白の中
        let room = ui.available_width();
        let fits = |side: f32, gap: f32| room >= (side + gap) * n_full as f32 + left_w(side) + title_w;
        let (side, gap, compact) = if room >= (normal + gap) * n_icons as f32 + HEAD_TITLE_MIN && fits(normal, gap) {
            (normal, gap, false)
        } else if fits(normal, TILE_GAP_TIGHT) {
            (normal, TILE_GAP_TIGHT, false)
        } else if fits(small, TILE_GAP_TIGHT) {
            (small, TILE_GAP_TIGHT, false)
        } else {
            (small, TILE_GAP_TIGHT, true)
        };
        ui.spacing_mut().item_spacing.x = gap;
        ui.spacing_mut().interact_size.y = side;
        let mut folded = Folded::default();
        if compact {
            // 「⋯」・サイドバー・閉じる
            let mut need = (side + gap) * order::head(&has, true, false).len() as f32 + left_w(side) + title_w;
            if need > room {
                folded.side = true;
                need -= side + gap;
            }
            if need > room && logo_w > 0.0 {
                folded.logo = true;
                need -= logo_w;
            }
            if need > room && remote_icons > 0.0 {
                folded.remote = true;
                need -= side + gap8;
            }
            folded.list = need > room && toggles;
        }
        let items = order::head(&has, compact, folded.side);
        let (left, right) = split_row(ui, buttons_w(items.len(), side, gap), gap);
        // 左: 一覧の開け閉め・状態の印・AI のロゴ・題
        ui.scope_builder(row_at(left), |ui| {
            ui.spacing_mut().item_spacing.x = skin.sp(8.0);
            if !folded.list {
                left_toggle(ui, skin, st, view, side, !folded.remote);
            }
            let title_color = if windowed { skin.head_color() } else if view.multi && !view.focused { skin.text_muted } else { skin.text_main };
            let font = egui::TextStyle::Heading.resolve(ui.style());
            let row_h = ui.fonts_mut(|f| f.row_height(&font));
            let status = super::mark::StatusMark::of(s.state, s.online);
            let tip = super::mark::tip(status, &s.presence, super::mark::can_send(model, s, true));
            super::mark::show(ui, skin, status, super::mark::size_for(row_h), windowed.then(|| skin.head_color()), &tip);
            // どの AI の会話かはロゴで（乗せると名前・タイトルバーの色の上では 1 色で）
            let mark_size = super::logo::size_for(row_h);
            if !folded.logo {
                super::logo::show(ui, skin, &s.ai, mark_size, windowed.then(|| skin.head_color()));
            }
            let mut r = skin.bold_text(ui, &shown_title(s), font, title_color);
            // 呼び名を付けた会話は、乗せると本当の名前も出す
            if let Some(real) = real_name_hover(s) {
                r = r.on_hover_text(real);
            }
            if !parts.is_empty() {
                head_meta(ui, skin, st, &s.id, &parts, lead, &place, r);
            }
        });
        // 右: 表の順のボタン（左→右）。群の境目は、間に細い線を引く（幅は足さない＝右の端の物の位置は変わらない）
        ui.scope_builder(row_at(right), |ui| {
            ui.spacing_mut().item_spacing.x = gap;
            let mut group = None;
            for item in items {
                if group.is_some_and(|g| g != item.group()) {
                    let x = ui.cursor().left() - gap / 2.0;
                    let y = right.center().y;
                    let color = if windowed { skin.head_color().gamma_multiply(0.45) } else { skin.border_strong };
                    ui.painter().vline(x, egui::Rangef::new(y - side * 0.3, y + side * 0.3), egui::Stroke::new(1.0, color));
                }
                group = Some(item.group());
                match item {
                    HeadItem::More => cmd = header_more(ui, skin, model, s, st, view, handoffs, &has, folded, side).or(cmd),
                    HeadItem::Level => {
                        let level = st.detail_level;
                        let tip = tf("conv.level_tip", &[("cur", &(level.label()).to_string()), ("other", &(level.other().label()).to_string())]);
                        if skin.icon_tile_sized(ui, true, Some(level == DetailLevel::All), Icon::Lines, t("conv.level"), side).on_hover_text(tip).clicked() {
                            st.detail_level = level.other();
                        }
                    }
                    HeadItem::OpenOnPc | HeadItem::OpenTerminal | HeadItem::Handoff => {
                        if let Some(a) = handoff_of(handoffs, item) {
                            cards::handoff_tile(ui, skin, model, st, &s.id, a, side);
                        }
                    }
                    // PC のターミナル（サーバーが term2 を言う PC がある時だけ）
                    HeadItem::Terminal => {
                        if skin.icon_tile_sized(ui, true, Some(st.term.is_some()), Icon::Terminal, t("conv.terminal"), side).on_hover_text(t("conv.terminal_hover")).clicked() {
                            st.open_term(model, &s.pc_id);
                        }
                    }
                    HeadItem::Sidebar => {
                        // 右のパネルが入る幅（枠の数に応じた最小幅を割らない）でなければ出せない（開け閉めを押せるのに何も起きない、を作らない）。
                        // 枠が 2 枚以上の時は枠ごと（この枠の会話のサイドバー・開き具合もこの枠の物＝`with_pane` が `side_open` に入れ替えている）
                        let fits = st.side_fits;
                        let on = st.side_open && fits;
                        let tip = if !fits {
                            t("conv.side_narrow")
                        } else if view.multi {
                            if on { t("conv.side_close_pane") } else { t("conv.side_open_pane") }
                        } else if on {
                            t("conv.side_close")
                        } else {
                            t("conv.side_open")
                        };
                        if skin.icon_tile_sized(ui, fits, Some(on), Icon::Sidebar, t("conv.sidebar"), side).on_hover_text(tip).clicked() {
                            st.side_open = !st.side_open;
                        }
                    }
                    HeadItem::Split | HeadItem::Dock | HeadItem::Close => cmd = pane_button(ui, skin, view, item, side).or(cmd),
                    HeadItem::Swap | HeadItem::Float => {}
                }
            }
        });
    };
    if windowed {
        skin.title_strip_for_ai(ui, &s.ai, head);
        ui.add_space(skin.sp(6.0));
    } else {
        head_row(ui, skin, head);
        skin.separator(ui, Some(0.0));
    }
    // サーバーが追っていない枠（同じ PC の別の会話が追われている）: 見せているのは最後に受けた分
    if !view.live {
        ui.add(egui::Label::new(RichText::new(t("conv.not_live_note")).small().color(skin.st_wait_text)).wrap());
    }
    ui.add_space(skin.sp(2.0));
    cmd.or(grab)
}

/// 塊の並び。見えている所だけ描き、手前・奥は空きで埋める。
///
/// 位置は自分で決める（egui の stick_to_bottom は使わない）:
/// - 開いた直後・見せ始めた直後は、置き場所（未読の塊・覚えた位置・一番下）へ数フレーム送り直す（高さの見積もりが測った高さに替わる分）。透明にして途中の位置を見せない。
/// - 以後は `Follow`（読み手の意思）が入っている間だけ一番下へ付いて行く。上へ動かしたら切れて、プログラムの補正では切れない。
/// - 見えた塊は、ウィンドウが前にある時だけ「読んだ」にする。
///
/// 行は塊より少ない: 続いた道具は先頭の塊が「道具 N 件」の1行を描き（残りは高さ 0）・差分のカードは描かない（`flow.rs`）。
fn blocks(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState, session: &Session, blocks: &[Block], more: Option<&MoreView>) {
    let sid = session.id.as_str();
    let n = blocks.len();
    let flow = flow::plan(blocks, session.state == SessionState::Working);
    let all = st.detail_level == DetailLevel::All;
    let mut heights = st.heights.remove(sid).unwrap_or_default();
    // 「もっと前を読む」で頭に塊が足された（前のフレームの頭の塊が後ろへずれ、その前が前の方の塊だけ）: 控えの高さを後ろへずらし、
    // 読んでいた所（一番上に見えていた塊）が同じ所に見えるように置き直す（下を追っている間は今まで通り一番下）
    let head = blocks.first().map_or(0, |b| b.seq);
    let prev = st.flow_head.get(sid).copied();
    if prev != Some(head) {
        st.flow_head.insert(sid.to_owned(), head);
    }
    let keep = match prev {
        Some(prev) if prev != head => blocks.iter().position(|b| b.seq == prev).filter(|&k| k > 0 && blocks[..k].iter().all(|b| b.seq & SEQ_OLDER != 0)),
        _ => None,
    };
    if let Some(k) = keep {
        let mut v = vec![0.0; k];
        v.append(&mut heights);
        heights = v;
    }
    heights.resize(n, 0.0);
    // 描かない塊は高さ 0・測った事のない塊は見積もり・測った塊は控えの高さ（空きを含む）
    let height = |i: usize, h: f32| if flow.slots[i] == Slot::Hidden { 0.0 } else if h > 0.0 { h } else { EST_HEIGHT + flow.gap[i] };
    if keep.is_some() && !st.settle.follow.on {
        if let Some(vp) = st.view_pos.get(sid).copied() {
            if let Some(idx) = blocks.iter().position(|b| b.seq == vp.seq) {
                st.settle.key_scroll = Some(((0..idx).map(|i| height(i, heights[i])).sum::<f32>() + vp.intra).max(0.0));
            }
        }
    }
    let mut drawn = 0;
    let front = ui.input(|i| i.focused);
    let settling = st.settle.pin > 0;
    st.settle.hidden_now = settling;

    // ウィンドウが後ろの間・上へ読み戻している間に新しい塊が来たら、その手前に「ここから未読」の線を引く
    if !settling && st.settle.divider.is_none() && (!front || !st.settle.follow.on) {
        if let Some(i) = st.reads.first_unread(sid, blocks) {
            st.settle.divider = Some(blocks[i].seq);
        }
    }

    // 今のフレームで置く位置（None＝動かさない）。高さは前のフレームまでに測った物（未計測は見積もり）。流れの一番下の「最終更新」の行の高さも入れる
    let foot_h = footer_h(ui, skin, session);
    let total: f32 = heights.iter().enumerate().map(|(i, &h)| height(i, h)).sum::<f32>() + foot_h;
    let view_h = if st.settle.view_h > 0.0 { st.settle.view_h } else { ui.available_height() };
    let bottom_off = (total - view_h).max(0.0);
    // 前のコマで折りたたみを開閉した: 押した塊の上端を同じ所に置く（開く＝下へ伸びる・閉じる＝上端を動かさない）。追従は押した時に切ってある
    if let Some((seq, screen_y, opening)) = st.settle.fold.take() {
        if !settling {
            if let Some(idx) = blocks.iter().position(|b| b.seq == seq) {
                let top: f32 = (0..idx).map(|i| height(i, heights[i])).sum();
                st.settle.key_scroll = Some(fold::anchor_offset(top, screen_y, opening, if opening { f32::MAX } else { bottom_off }));
            }
        }
    }
    let desired = if settling {
        Some(match st.settle.target.unwrap_or(Target::Bottom) {
            Target::Bottom => bottom_off,
            Target::At { seq, delta } => match blocks.iter().position(|b| b.seq == seq) {
                Some(idx) => (heights[..idx].iter().enumerate().map(|(i, &h)| height(i, h)).sum::<f32>() + delta).clamp(0.0, bottom_off),
                None => bottom_off,
            },
        })
    } else if let Some(off) = st.settle.key_scroll.take() {
        Some(off)
    } else if st.settle.follow.on {
        Some(bottom_off)
    } else {
        None
    };

    // 追従中は egui の「一番下に付く」も併せて使う（高さを測り終えた後の一番下に、同じフレームの中で合う）。読み手が動かせば egui の側も切れる
    let mut area = skin.vscroll()
        .id_salt(("conversation", sid, st.settle.generation))
        .auto_shrink([false, false])
        .stick_to_bottom(st.settle.follow.on);
    if let Some(off) = desired {
        area = area.vertical_scroll_offset(off);
    }
    if settling {
        st.settle.pin -= 1;
        ui.ctx().request_repaint();
    }
    // 「ここから未読」の線は、その塊（描かない塊なら、それを含む行）の手前に
    let divider = st.settle.divider.and_then(|seq| blocks.iter().position(|b| b.seq == seq)).map(|mut i| {
        while i > 0 && flow.slots[i] == Slot::Hidden {
            i -= 1;
        }
        blocks[i].seq
    });
    // 見えている塊のうちサーバーの番号が一番大きい物（読んだ所）と、一番上に見えている塊（読んでいた位置）
    let mut vis_max: Option<(u64, i64)> = None;
    let mut top: Option<ViewPos> = None;
    // 高さが前に控えた（未計測なら見積もりの）高さと違った塊があったか（まだ測っていない所があるので、一番下は動く）
    let mut moved = false;
    // このコマで折りたたみを開閉したか（開閉した瞬間は、一番下にいても追従を戻さない）
    let mut folded_now = false;
    st.fold_event = None;
    let room = ui.available_rect_before_wrap();
    // 98 は流れを白地の凹みの箱の中に置く（それ以外は箱なし）
    let out = skin.list_box(ui, |ui| {
        ui.scope(|ui| {
            if settling {
                ui.set_opacity(0.0);
            }
            // 端を越えて弾む動き（ゴム）は切る＝置いた位置が見積もりで端を越えても、弾まず端に収まる
            ui.spacing_mut().scroll.kinetic.rubber_band = false;
            skin.scroll_viewport(ui, area, |ui, viewport| {
                // 会話の欄はウィンドウ（右のパネル）の幅いっぱい・字の列（`column`）はその中の中央に置く
                ui.spacing_mut().item_spacing.y = 0.0;
                // 見えている所の手前まで飛ばす
                let (mut y, mut i) = (0.0, 0);
                while i < n && y + height(i, heights[i]) < viewport.min.y - MARGIN {
                    y += height(i, heights[i]);
                    i += 1;
                }
                ui.add_space(y);
                // 見えている所（と少し奥）を描く
                while i < n && y < viewport.max.y + MARGIN {
                    if flow.slots[i] == Slot::Hidden {
                        heights[i] = 0.0;
                        i += 1;
                        continue;
                    }
                    let seq = blocks[i].seq;
                    let gap = flow.gap[i];
                    let r = ui.push_id(seq, |ui| {
                        ui.spacing_mut().item_spacing.y = skin.sp(4.0);
                        row(ui, skin, model, st, session, blocks, &flow, i, all, gap, divider == Some(seq));
                    });
                    // この行で折りたたみを開閉した: 追従を切り（一番下に付いたままだと下端が動かず上へ伸びる）、この行の上端の画面での位置を控える
                    if let Some(opening) = st.fold_event.take() {
                        st.settle.follow = Follow::off();
                        st.settle.fold = Some((seq, y - viewport.min.y, opening));
                        folded_now = true;
                    }
                    ui.add_space(gap);
                    let h = r.response.rect.height() + gap;
                    if (height(i, heights[i]) - h).abs() > 1.0 {
                        moved = true;
                    }
                    heights[i] = h;
                    // 連なりの先頭が見えていれば、連なり全部（描かない塊）も見えた事にする
                    let seen = match &flow.slots[i] {
                        Slot::Group(members) => members.last().copied().unwrap_or(i),
                        _ => i,
                    };
                    if blocks[seen].is_real() && y + h - gap > viewport.min.y && y < viewport.max.y {
                        vis_max = Some(vis_max.map_or((blocks[seen].seq, blocks[seen].ms), |(s, m)| if blocks[seen].seq > s { (blocks[seen].seq, blocks[seen].ms) } else { (s, m) }));
                        if blocks[i].is_real() || blocks[i].is_history() {
                            top.get_or_insert(ViewPos { seq, intra: viewport.min.y - y });
                        }
                    }
                    y += h;
                    i += 1;
                    drawn += 1;
                }
                // 奥は空きで埋める（スクロールの長さを保つ）
                let rest: f32 = (i..n).map(|k| height(k, heights[k])).sum();
                ui.add_space(rest);
                // 流れの一番下（最後の発言の後）に、この会話の最終更新（一覧の行が持つ最後に動いた時刻）
                // 中身が欄より短い時は下まで延ばす＝「最終更新」は右下の「↑ ↓」と同じ高さのまま
                footer(ui, skin, model, session, foot_h + (view_h - total).max(0.0));
            })
        })
        .inner
    });
    st.heights.insert(sid.to_owned(), heights);
    st.drawn_blocks += drawn;

    // 置いた後の様子（一番下までの距離）。追従の入り切りは読み手の動きだけで決める
    let off = out.state.clamped_offset().y;
    let vh = out.inner_rect.height();
    let dist = (out.content_size.y - vh - off).max(0.0);
    st.settle.view_h = vh;
    st.settle.dist = dist;
    if settling {
        return;
    }
    let (wheel_up, dragging) = ui.input(|i| (i.raw.events.iter().any(|e| matches!(e, egui::Event::MouseWheel { delta, .. } if delta.y > 0.0)), i.pointer.primary_down() && i.pointer.delta().length_sq() > 0.0));
    let over = ui.rect_contains_pointer(out.inner_rect.expand(14.0));
    // キーで読み進める・戻す（PageUp・PageDown・Home・End・↑・↓）: 文字の欄にフォーカスが無い時・フォーカスの枠だけ（入力欄の中の ↑ は数えない）。
    // 上へ動かすキーは追従を切る。動かす先は次のコマで置く（egui の ScrollArea はキーで動かない）
    let mut key_up = false;
    if st.cur_focused && !ui.ctx().egui_wants_keyboard_input() {
        let line = 40.0;
        let page = (vh * 0.9).max(line);
        let max_off = (out.content_size.y - vh).max(0.0);
        let to = ui.input(|i| {
            if i.key_pressed(egui::Key::Home) {
                Some(0.0)
            } else if i.key_pressed(egui::Key::PageUp) {
                Some(off - page)
            } else if i.key_pressed(egui::Key::ArrowUp) {
                Some(off - line)
            } else if i.key_pressed(egui::Key::End) {
                Some(max_off)
            } else if i.key_pressed(egui::Key::PageDown) {
                Some(off + page)
            } else if i.key_pressed(egui::Key::ArrowDown) {
                Some(off + line)
            } else {
                None
            }
        });
        if let Some(to) = to {
            key_up = to < off;
            st.settle.key_scroll = Some(to.clamp(0.0, max_off));
            ui.ctx().request_repaint();
        }
    }
    let user_up = key_up || (over && (wheel_up || (st.settle.follow.on && dragging && dist > 2.0)));
    if !folded_now {
        st.settle.follow.update(dist, user_up);
    }
    // 上へ送って一番上に着いた（ホイール・ドラッグ・キー）＝前の方を読む（失敗の後は押した時だけ）
    if more.is_some_and(|m| m.can && m.err.is_none()) && off <= 1.0 && (key_up || (over && (wheel_up || dragging))) {
        st.push(Action::More { session: sid.to_owned() });
    }

    // ウィンドウが前にある時だけ、見えた所まで（一番下まで見たら全部）読んだ事にする
    if front {
        if let Some((seq, ms)) = vis_max {
            st.reads.advance(sid, seq, ms);
        }
        if dist <= 2.0 {
            if let Some(last) = blocks.iter().rev().find(|b| b.is_real()) {
                st.reads.advance(sid, last.seq, last.ms);
                st.reads.advance_ms(sid, session.last_ms);
            }
        }
    }
    // 読んでいた位置（追従している会話は覚えない＝戻れば一番下）
    if st.settle.follow.on {
        st.view_pos.remove(sid);
    } else if let Some(vp) = top {
        st.view_pos.insert(sid.to_owned(), vp);
    }
    // 追従中に高さの見積もりが替わって一番下からずれた分は、描き直して合わせる（収まらなくても数回で止める）
    if st.settle.follow.on {
        if n != st.settle.last_n {
            st.settle.last_n = n;
            st.settle.catch = 0;
        }
        if (dist > 1.0 || moved) && st.settle.catch < CATCH_UP_FRAMES {
            st.settle.catch += 1;
            ui.ctx().request_repaint();
        } else if dist <= 1.0 && !moved {
            st.settle.catch = 0;
        }
    }
    // 画面の一番上に見えている塊の番号と、その塊の途中まで読み進んでいるか（前へ・次への選びの元）
    let here = top.and_then(|vp| blocks.iter().position(|b| b.seq == vp.seq).map(|i| (i, vp.intra > INSIDE_MIN)));
    // 下の置き場（質問・許可のカードが何枚も重なる等）が高くて枠より伸びると、置き場は上へはみ出して流れの場所を食う（流れの場所は 0 に近い）。
    // スクロール枠は最小の高さ（egui の既定 64）で居座るので、丸薬を `out.inner_rect` に置くと置き場のカードの見出しに重なっていた（利用者）。
    // 流れを描く前に残っていた場所（`room`）が丸薬の高さにも満たない時は、丸薬・「↑ ↓」を出さない（カードの場所を取らない）
    let pill_ok = room.height() >= PILL_ROOM;
    if pill_ok {
        to_bottom_button(ui, skin, st, sid, blocks, &flow, out.inner_rect);
    }
    more_button(ui, skin, st, sid, more, out.inner_rect, off);
    if pill_ok {
        jump_controls(ui, skin, st, sid, blocks, more, out.inner_rect, off, here);
    }
}

/// 「↑ ↓」のタイル 1 つの一辺（点・入力欄の下のボタンと同じ小さめ・タッチは 44）。
fn jump_side(skin: &Skin) -> f32 {
    skin.aux_btn()
}

/// 「↑ ↓」の入れ物の幅（点・タイル 2 つ＋枠の余白）。
fn jump_box_w(skin: &Skin) -> f32 {
    2.0 * jump_side(skin) + skin.sp(2.0) + 4.0
}

/// 「↑ ↓」・丸薬の高さ（点）。流れの一番下に、この高さの空きを取る（最後の字・「最終更新」に被らない）。
fn tail_h(skin: &Skin) -> f32 {
    jump_side(skin).max(super::skin::PILL_H) + 2.0 + TO_BOTTOM_MARGIN
}

/// 流れの一番下の空き（「↑ ↓」と丸薬の分）と「最終更新 1/20 11:14」の行の高さ。会話に時刻が無くても空きは取る（最後の字に「↑ ↓」が被らないように）。
fn footer_h(ui: &egui::Ui, skin: &Skin, session: &Session) -> f32 {
    let text = if session.last_ms <= 0 { 0.0 } else { ui.text_style_height(&egui::TextStyle::Small) + skin.sp(16.0) };
    tail_h(skin).max(text)
}

/// 流れの欄が「↑ ↓」を丸薬と並べられない狭さか。しきい値は本文の字の大きさに合わせて広げる。
fn jump_narrow(ui: &egui::Ui, width: f32) -> bool {
    let scale = (egui::TextStyle::Body.resolve(ui.style()).size / 16.0).max(1.0);
    width < JUMP_PAIR_MIN_W * scale
}

/// 流れの一番下の小さな字「最終更新 1/20 11:14」（今日は時刻だけ・昨日は「昨日 11:14」・英語は「Last updated Dec 20, 11:14」＝`when::bubble_time`）。動いている間は一覧の時刻が変わるたびに替わる。
/// 広い欄では「↑ ↓」の左（右寄せ・「↑ ↓」と同じ高さ）に置く。狭い欄では「↑ ↓」は右の端の縦並びなので、中央に置く。
fn footer(ui: &mut egui::Ui, skin: &Skin, model: &Model, session: &Session, h: f32) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, h), egui::Sense::hover());
    if session.last_ms <= 0 {
        return;
    }
    let text = tf("conv.last_updated", &[("when", &when::bubble_time(model.now_ms, session.last_ms))]);
    let font = egui::TextStyle::Small.resolve(ui.style());
    let size = ui.painter().layout_no_wrap(text.clone(), font, skin.text_faint).size();
    let side = jump_side(skin);
    let center_y = rect.bottom() - TO_BOTTOM_MARGIN - side / 2.0 - 2.0;
    let (anchor, pos) = if jump_narrow(ui, width) {
        (egui::Align2::CENTER_CENTER, egui::pos2(rect.center().x, center_y))
    } else {
        (egui::Align2::RIGHT_CENTER, egui::pos2(rect.right() - 12.0 - jump_box_w(skin) - 12.0, center_y))
    };
    let r = anchor.anchor_size(pos, size);
    ui.put(r.expand2(egui::vec2(2.0, 0.0)), egui::Label::new(RichText::new(text).small().color(skin.text_faint)).wrap_mode(egui::TextWrapMode::Extend));
}

/// 「もっと前を読む」の字（読み込み中・最初まで読みました・失敗の訳・もっと前を読む）。右のパネルの目次の終わりの行も同じ字。
pub(super) fn more_text(mv: &MoreView) -> String {
    if mv.busy {
        t("conv.more_loading").to_owned()
    } else if mv.top {
        t("conv.more_top").to_owned()
    } else if let Some(e) = &mv.err {
        if mv.can { tf("conv.more_retry", &[("e", &(e).to_string())]) } else { e.clone() }
    } else {
        t("conv.more_older").to_owned()
    }
}

/// 流れの頭の近くまで読み戻した時だけ出す「もっと前を読む」の位置（上端からの量・点）。
const MORE_SHOW: f32 = 80.0;

/// 「もっと前を読む」（サーバーが caps `cmore` を言う会話だけ）: 流れの上の中央の丸薬。押すと前の 80 個を頭へ足す（読んでいる所は動かさない）。
/// 読み込み中は回る印・始めまで読んだら「最初まで読みました」・失敗はその訳（押し直せる物は押すともう一度）。
fn more_button(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, sid: &str, more: Option<&MoreView>, view: Rect, off: f32) {
    let Some(mv) = more else { return };
    if off > MORE_SHOW && !mv.busy {
        return;
    }
    let text = more_text(mv);
    let clicked = egui::Area::new(ui.scope_id().with(("more", sid)))
        .order(egui::Order::Foreground)
        .fixed_pos(egui::pos2(view.center().x, view.top() + TO_BOTTOM_MARGIN))
        .pivot(egui::Align2::CENTER_TOP)
        .show(ui.ctx(), |ui| {
            ui.horizontal(|ui| {
                if mv.busy {
                    ui.add(egui::Spinner::new());
                }
                skin.pill(ui, Icon::ArrowUp, &text, &text, mv.can && !mv.busy).clicked()
            })
            .inner
        })
        .inner;
    if clicked && mv.can && !mv.busy {
        st.push(Action::More { session: sid.to_owned() });
        ui.ctx().request_repaint();
    }
}

/// 追従していない時だけ、流れの下の中央に出す丸薬（高さ 32）。読んでいない塊がある時は、左に「未読 N」（押すと、最初の未読の塊を画面の一番上へ置く＝
/// 見えた塊は読んだ事になるので、続けて押すと次の未読へ順に送れる）・右に「一番下へ」（読まずに一番下へ戻って追従を再開）。間は広めにあけて押し間違えを防ぐ。
fn to_bottom_button(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, sid: &str, blocks: &[Block], flow: &Flow, view: egui::Rect) {
    if st.settle.follow.on || blocks.is_empty() {
        return;
    }
    let unread = st.reads.unread_count(sid, blocks);
    // 読んでいない塊が無く、残りが一番下の空き（「↑ ↓」・丸薬の分）だけなら、最後の字は全部見えている＝丸薬は要らない
    if unread == 0 && st.settle.dist <= tail_h(skin) + FOLLOW_ZONE {
        return;
    }
    let head = if unread > 0 { jump::unread_head(blocks, flow, st.reads.first_unread(sid, blocks)) } else { None };
    let (to_unread, to_bottom) = egui::Area::new(ui.scope_id().with(("to_bottom", sid)))
        .order(egui::Order::Foreground)
        .fixed_pos(egui::pos2(view.center().x, view.bottom() - TO_BOTTOM_MARGIN))
        .pivot(egui::Align2::CENTER_BOTTOM)
        .show(ui.ctx(), |ui| {
            ui.horizontal(|ui| {
                // 枠が狭くて入らなければ、間を詰めて見出しを外す（未読は数だけ・一番下へは画像だけ。全部の字は乗せた時と読み上げ）
                let unread_text = tf("conv.unread_pill", &[("unread", &(unread).to_string())]);
                let pill_w = |ui: &egui::Ui, text: &str| ui.painter().layout_no_wrap(text.to_owned(), egui::TextStyle::Small.resolve(ui.style()), skin.text_main).size().x + 48.0;
                let need = pill_w(ui, t("conv.to_bottom")) + if head.is_some() { pill_w(ui, &unread_text) + PILL_GAP } else { 0.0 };
                let short = need > view.width() - 8.0;
                ui.spacing_mut().item_spacing.x = if short { 4.0 } else { PILL_GAP };
                let unread_short = unread.to_string();
                let unread_hit = head.is_some() && skin.pill(ui, Icon::ArrowDown, if short { &unread_short } else { &unread_text }, &tf("conv.unread_pill_arrow", &[("unread", &(unread).to_string())]), true).on_hover_text(t("conv.next_unread_hover")).clicked();
                let bottom = skin.pill(ui, Icon::ArrowDown, if short { "" } else { t("conv.to_bottom") }, t("conv.to_bottom_arrow"), false);
                let bottom = if short { bottom.on_hover_text(t("conv.to_bottom")) } else { bottom };
                let bottom_hit = bottom.clicked();
                (unread_hit, bottom_hit)
            })
            .inner
        })
        .inner;
    if let (true, Some(seq)) = (to_unread, head) {
        st.jump_to_top(sid, seq);
        ui.ctx().request_repaint();
    } else if to_bottom {
        st.settle.follow = Follow::default();
        st.settle.catch = 0;
        ui.ctx().request_repaint();
    }
}

/// 「未読 N」と「一番下へ」の間（点）。
const PILL_GAP: f32 = 12.0;

/// 前の区切りへ・次の区切りへ（自分の発言と返事の区切り線＝目次）。流れの右下の「↑ ↓」とキー（Alt+↑・Alt+↓）。
/// 前の区切りが無い時の ↑ は流れの一番上まで（一番上なら「もっと前を読む」）・次の区切りが無い時の ↓ は一番下まで（追従を再開）。
/// 欄が狭い（中央の丸薬と並べられない）時は、右の端の縦並び。
#[allow(clippy::too_many_arguments)]
fn jump_controls(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, sid: &str, blocks: &[Block], more: Option<&MoreView>, view: Rect, off: f32, here: Option<(usize, bool)>) {
    let ts = jump::targets(blocks);
    if ts.is_empty() {
        return;
    }
    let (cur, inside) = here.map_or((None, false), |(i, inside)| (Some(i), inside));
    let (prev, next) = (jump::prev(&ts, cur, inside), jump::next(&ts, cur));
    let can_more = more.is_some_and(|m| m.can && !m.busy);
    let (up_on, down_on) = (prev.is_some() || off > 1.0 || can_more, next.is_some() || !st.settle.follow.on);
    let mut go: Option<i8> = if st.cur_focused { st.jump_key.take() } else { None };
    let narrow = jump_narrow(ui, view.width());
    let (pos, pivot) = if narrow {
        (egui::pos2(view.right() - 8.0, view.center().y), egui::Align2::RIGHT_CENTER)
    } else {
        (egui::pos2(view.right() - 12.0, view.bottom() - TO_BOTTOM_MARGIN), egui::Align2::RIGHT_BOTTOM)
    };
    let tiles = |ui: &mut egui::Ui| -> Option<i8> {
        let mut hit = None;
        if skin.icon_tile_sized(ui, up_on, None, Icon::ArrowUp, t("conv.prev_break"), jump_side(skin)).on_hover_text(t("conv.prev_break_hover")).clicked() {
            hit = Some(-1);
        }
        if skin.icon_tile_sized(ui, down_on, None, Icon::ArrowDown, t("conv.next_break"), jump_side(skin)).on_hover_text(t("conv.next_break_hover")).clicked() {
            hit = Some(1);
        }
        hit
    };
    let clicked = egui::Area::new(ui.scope_id().with(("jump", sid)))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .pivot(pivot)
        .show(ui.ctx(), |ui| {
            skin.float_frame()
                .inner_margin(skin.margin_all(1.0))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(skin.sp(2.0), skin.sp(2.0));
                    if narrow { ui.vertical(tiles).inner } else { ui.horizontal(tiles).inner }
                })
                .inner
        })
        .inner;
    go = go.or(clicked);
    match go {
        Some(-1) => {
            if let Some(k) = prev {
                st.jump_to_top(sid, ts[k].seq);
            } else if off > 1.0 {
                st.settle.follow = Follow::off();
                st.settle.key_scroll = Some(0.0);
            } else if can_more {
                st.push(Action::More { session: sid.to_owned() });
            }
            ui.ctx().request_repaint();
        }
        Some(1) => {
            if let Some(k) = next {
                st.jump_to_top(sid, ts[k].seq);
            } else if !st.settle.follow.on {
                st.settle.follow = Follow::default();
                st.settle.catch = 0;
            }
            ui.ctx().request_repaint();
        }
        _ => {}
    }
}

/// 飛んだ塊を少し光らせる（置き終わってから `FLASH_HOLD` 秒そのまま・`FLASH_FADE` 秒で消える）。列の箱 `col` に朱を薄く重ねる。
fn paint_flash(ui: &egui::Ui, skin: &Skin, st: &mut UiState, sid: &str, seq: u64, col: Rect) {
    if st.settle.hidden_now {
        return;
    }
    let Some(f) = st.flash.as_mut().filter(|f| f.seq == seq && f.sid == sid) else { return };
    let now = ui.input(|i| i.time);
    let t = now - *f.start.get_or_insert(now);
    if t >= FLASH_HOLD + FLASH_FADE {
        st.flash = None;
        return;
    }
    let a = if t < FLASH_HOLD { 1.0 } else { 1.0 - (t - FLASH_HOLD) / FLASH_FADE };
    ui.painter().rect_filled(col.expand(6.0), egui::CornerRadius::same(skin.rounding.max(6)), skin.accent.gamma_multiply(0.22 * a as f32));
    ui.ctx().request_repaint();
}

/// 字の列（読みやすさの上限 `max`＝設定の「会話の幅」・標準はスキンの `msg_max_width`・全幅は上限なし）を、会話の欄の中央に置く。中の行は全部この列の中（`add` の中の幅＝列の幅）。
/// 列の箱（時刻を乗せる所・当たり判定）は `add` の戻りと一緒に返す。
pub(super) fn in_column<R>(ui: &mut egui::Ui, max: f32, add: impl FnOnce(&mut egui::Ui, f32) -> R) -> (R, Rect) {
    let avail = ui.available_width();
    let w = max.min(avail);
    let off = ((avail - w) / 2.0).max(0.0);
    let out = ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(off);
        ui.vertical(|ui| {
            ui.set_width(w);
            add(ui, w)
        })
    });
    let inner = out.inner;
    (inner.inner, inner.response.rect)
}

/// 畳んだ時に見せる頭: 行の切れ目で `max` 字までで切る（最初の1行が `max` より長ければ、その行を字の途中で切る）。
fn head_of(text: &str, max: usize) -> String {
    let mut out = String::new();
    let mut n = 0;
    for line in text.lines() {
        let len = line.chars().count();
        if n + len > max {
            if out.is_empty() {
                out = line.chars().take(max).collect();
            }
            break;
        }
        out.push_str(line);
        out.push('\n');
        n += len + 1;
    }
    out.trim_end().to_owned()
}

/// 本文の字（和文の行間 1.6 倍）。
fn plain_text(ui: &mut egui::Ui, text: impl Into<String>, color: egui::Color32) {
    // 字は左そろえ（右寄せのふきだしの中も＝egui の Label は、置く列の寄せ［右］に字の行をそろえてしまう）
    ui.add(egui::Label::new(RichText::new(text).line_height(Some(body_line(ui))).color(color)).halign(egui::Align::LEFT));
}

/// 長文（AI の文）を折りたたんで描く（短い文はそのまま）。
pub(super) fn show_collapsible_text(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, sid: &str, seq: u64, text: &str, use_md: bool) {
    let is_long = text.chars().count() > LONG_CHARS || text.lines().count() > LONG_LINES;
    if !is_long {
        if use_md {
            md::show(ui, skin, st, text);
        } else {
            plain_text(ui, text, skin.text_main);
        }
        return;
    }
    let key = (sid.to_owned(), seq);
    let expanded = st.expanded_long.contains(&key);
    if expanded {
        if use_md {
            md::show(ui, skin, st, text);
        } else {
            plain_text(ui, text, skin.text_main);
        }
        if skin.subtle_btn(ui, t("conv.collapse")).clicked() {
            st.expanded_long.remove(&key);
            st.fold_event = Some(false);
        }
    } else {
        // 畳んでいる間も、Markdown として描く（`**`・`- ` をそのまま見せない）。行の切れ目で切る
        let head = head_of(text, 320);
        if use_md {
            md::show_src(ui, skin, st, &head, text);
            ui.label(RichText::new("…").color(skin.text_faint));
        } else {
            plain_text(ui, format!("{head}…"), skin.text_main);
        }
        if skin.subtle_btn(ui, t("conv.read_more")).clicked() {
            st.expanded_long.insert(key);
            st.fold_event = Some(true);
        }
    }
}

/// 自分の発言（右寄せのふきだし・幅は字の列の 80% まで）。約 176pt を越える長い発言は、その高さで切って「全部見る」（開くと「たたむ」）。
/// 返すのは、ふきだしの箱。
fn user_bubble(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, sid: &str, seq: u64, text: &str, color: egui::Color32, col_w: f32) -> Rect {
    let outer_max = (col_w * USER_MAX).floor();
    let margin = 24.0; // ふきだしの左右の余白（12×2）
    let key = (sid.to_owned(), seq);
    let expanded = st.expanded_long.contains(&key);
    let mut toggle = false;
    let rect = ui
        .with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
            ui.set_max_width(outer_max);
            skin.bubble_frame()
                .show(ui, |ui| {
                    // 畳むかは、本文を同じ幅・同じ行間で組んだ高さで決める
                    let line_h = body_line(ui);
                    let font = egui::TextStyle::Body.resolve(ui.style());
                    let mut fmt = egui::TextFormat::simple(font, color);
                    fmt.line_height = Some(line_h);
                    let mut job = egui::text::LayoutJob::single_section(text.to_owned(), fmt);
                    job.wrap.max_width = (outer_max - margin).max(40.0);
                    let galley = ui.painter().layout_job(job);
                    let long = galley.size().y > USER_FOLD_H + line_h;
                    if long && !expanded {
                        // 畳んでいる間も、見えている字は引いて選べる（指の間は引くとスクロール＝選ばない）
                        let selectable = ui.style().interaction.selectable_labels;
                        let sense = if selectable { egui::Sense::click_and_drag() - egui::Sense::FOCUSABLE } else { egui::Sense::hover() };
                        let (rect, resp) = ui.allocate_exact_size(egui::vec2(galley.size().x, USER_FOLD_H), sense);
                        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
                        if selectable {
                            let clip = ui.clip_rect();
                            ui.set_clip_rect(rect.intersect(clip));
                            egui::text_selection::LabelSelectionState::label_text_selection(ui, &resp, rect.min, galley, color, egui::Stroke::NONE);
                            ui.set_clip_rect(clip);
                        } else {
                            ui.painter().with_clip_rect(rect).galley(rect.min, galley, color);
                        }
                        if skin.link(ui, t("conv.show_all")).clicked() {
                            toggle = true;
                        }
                    } else {
                        plain_text(ui, text, color);
                        if long && skin.link(ui, t("conv.fold")).clicked() {
                            toggle = true;
                        }
                    }
                })
                .response
                .rect
        })
        .inner;
    if toggle {
        st.fold_event = Some(!expanded);
        if expanded {
            st.expanded_long.remove(&key);
        } else {
            st.expanded_long.insert(key);
        }
    }
    skin.paint_retro_bubble_edge(ui.painter(), rect);
    rect
}

/// 行に乗せた時だけ出す時刻（薄い字）。`at` は字の右の端（x）と中心（y）。
fn hover_time(ui: &egui::Ui, skin: &Skin, now_ms: i64, ms: i64, hot: Rect, right: f32, center_y: f32) {
    if ms <= 0 || !ui.rect_contains_pointer(hot) {
        return;
    }
    let font = egui::TextStyle::Small.resolve(ui.style());
    let g = ui.painter().layout_no_wrap(when::bubble_time(now_ms, ms), font, skin.text_faint);
    ui.painter().galley(egui::pos2(right - g.size().x, center_y - g.size().y / 2.0), g, skin.text_faint);
}

/// 行1つ（塊1つ・続いた道具は先頭の塊が連なり全部）。字の列の中央に置き、番の終わりなら「変更 N 件」の見出しを下に付ける。`unread_line` なら、手前に「ここから未読」の線（列の幅）。
#[allow(clippy::too_many_arguments)]
fn row(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState, session: &Session, blocks: &[Block], flow: &Flow, i: usize, all: bool, gap: f32, unread_line: bool) {
    // 98: 白地の凹みの箱の中なので、字の列は箱の縁から 12 以上あける（ウィンドウが狭くて列が箱いっぱいになる時）
    let col_max = if skin.double_edge() { st.conv_width.max_width(skin.msg_max_width).min(ui.available_width() - 24.0) } else { st.conv_width.max_width(skin.msg_max_width) };
    let sid = session.id.as_str();
    let b = &blocks[i];
    let ((), col) = in_column(ui, col_max, |ui, col_w| {
        if unread_line {
            skin.unread_divider(ui, t("conv.unread_from_here"));
        }
        match &flow.slots[i] {
            Slot::Group(members) => tools::tool_group(ui, skin, st, sid, blocks, members, flow.running, all),
            _ => {
                // 道具は実行中に見える物・考えている所は作業中でその後に塊が来ていない物（済んだら「考えた内容」）
                let live = flow.running == Some(i)
                    || (matches!(b.kind, BlockKind::Thinking(_)) && session.state == SessionState::Working && blocks[i + 1..].iter().all(|x| matches!(x.kind, BlockKind::DiffCard { .. })));
                block(ui, skin, model, st, session, b, col_w, live, all)
            }
        }
        if let Some(c) = flow.changes[i] {
            ui.add_space(skin.sp(4.0));
            tools::changes_row(ui, skin, st, c);
        }
    });
    paint_flash(ui, skin, st, sid, b.seq, col);
    // AI の文の時刻は、行の下（空きの中）の右に・自分の発言の時刻はふきだしの左（`block`）。
    // 乗せている間は、行の下の右端に「コピー」のアイコン（返事の全文＝畳んでいても全部・元の Markdown のまま）・時刻はその左
    if let BlockKind::Assistant(text) = &b.kind {
        let hot = Rect::from_min_max(col.min, egui::pos2(col.max.x, col.max.y + gap));
        let mid = col.max.y + gap / 2.0;
        copy::button(ui, skin, st, ui.scope_id().with(("copy_msg", b.seq)), hot, egui::pos2(col.max.x, mid), egui::Align2::RIGHT_CENTER, t("conv.copy_message"), || pc_core::copy::message(text));
        hover_time(ui, skin, model.now_ms, b.ms, hot, col.max.x - copy::SIDE - 8.0, mid);
        // 右クリックで「転送」（サーバーが caps xfwd を言う PC の会話だけ・選んだ字があればその範囲）
        forward::on_reply(ui, model, st, sid, b.seq, text, col, true);
    }
}

/// 塊1つ。字の列の幅 `col_w` の中に描く。
#[allow(clippy::too_many_arguments)]
fn block(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState, session: &Session, b: &Block, col_w: f32, running: bool, all: bool) {
    let sid = session.id.as_str();
    match &b.kind {
        BlockKind::User(text) => {
            let start = ui.cursor().top();
            let bubble = user_bubble(ui, skin, st, sid, b.seq, text, skin.text_main, col_w);
            let hot = Rect::from_min_max(egui::pos2(ui.min_rect().left(), start), egui::pos2(ui.min_rect().right(), bubble.bottom()));
            hover_time(ui, skin, model.now_ms, b.ms, hot, bubble.left() - 8.0, bubble.center().y);
            // 作業中に送った発言（サーバーが印を付けた時だけ）は、ふきだしの下に小さく
            if model.detail(sid).is_some_and(|d| d.mid_turn.contains(&b.seq)) {
                ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| ui.label(RichText::new(t("conv.mid_turn")).small().color(skin.text_faint)));
            }
            // 乗せている間は、ふきだしの下の右端に「コピー」のアイコン（自分の発言の後の空きはいつも GAP_SPEECH）
            let mid = bubble.bottom() + flow::GAP_SPEECH / 2.0;
            let hot = Rect::from_min_max(hot.min, egui::pos2(hot.max.x, bubble.bottom() + flow::GAP_SPEECH));
            copy::button(ui, skin, st, ui.scope_id().with(("copy_msg", b.seq)), hot, egui::pos2(bubble.right(), mid), egui::Align2::RIGHT_CENTER, t("conv.copy_message"), || pc_core::copy::message(text));
            // 右クリックで「コピー」（選んだ字があればその範囲・無ければこの発言全体）
            forward::on_reply(ui, model, st, sid, b.seq, text, bubble, false);
        }
        BlockKind::Sending { text, failed, slow } => {
            // 今送った発言: サーバーから本物の塊が届くまでの仮の表示（断られたら「送れませんでした（訳）」）
            user_bubble(ui, skin, st, sid, b.seq, text, skin.text_muted, col_w);
            ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| match failed {
                None if *slow => ui.label(RichText::new(t("conv.sending_slow")).small().color(skin.text_faint)),
                None => ui.label(RichText::new(t("conv.sending")).small().color(skin.text_faint)),
                Some(why) => ui.add(egui::Label::new(RichText::new(tf("conv.send_failed", &[("why", &(why).to_string())])).small().color(skin.danger)).wrap()),
            });
        }
        BlockKind::Held(text) => {
            // 印 b が外れている間に打った発言: サーバーへはまだ送っていない預かり（薄く出す）
            user_bubble(ui, skin, st, sid, b.seq, text, skin.text_faint, col_w);
            ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| ui.label(RichText::new(t("conv.waiting_break")).small().color(skin.text_faint)));
        }
        BlockKind::Assistant(text) => skin.show_retro_card(ui, |ui| {
            ui.set_width(ui.available_width());
            show_collapsible_text(ui, skin, st, sid, b.seq, text, true);
        }),
        BlockKind::Tool { .. } => tools::tool_row(ui, skin, st, sid, b, 0.0, running, all),
        // 物の塊（画像・成果物）: 見える所に来たら中身を頼み、小さな画像・Markdown・「保存して開く」のカードで出す
        BlockKind::Object(c) => objects::show(ui, skin, st, sid, b, c),
        BlockKind::Thinking(text) => tools::thinking_row(ui, skin, st, sid, b, text, running, all),
        // 差分のカードは番の終わりの「変更 N 件」に替わった（`flow.rs`）
        BlockKind::DiffCard { .. } => {}
        // 答えを待っているカードは入力欄のすぐ上に固定して出す（`cards::pinned`・`flow.rs` が流れから外す）＝ここへ来るのは答えた後の物（許可・質問は1行の領収）
        BlockKind::Permission(c) => cards::permission_done(ui, skin, st, sid, c),
        BlockKind::Ask(c) => cards::ask_done(ui, skin, st, sid, c),
        BlockKind::Plan(c) => cards::plan_done(ui, skin, st, sid, c),
        BlockKind::Reply(c) => cards::reply_done(ui, skin, st, sid, c),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follow_is_cut_by_the_reader_and_comes_back_only_near_the_bottom() {
        let mut f = Follow::default();
        assert!(f.on);
        // プログラムの補正で一番下からずれても（読み手が動かしていない）切れない
        f.update(250.0, false);
        assert!(f.on, "意思が無ければ変えない");
        // 読み手が少しだけ上へ動かした（4px 以内）
        f.update(3.0, true);
        assert!(!f.on);
        // 少し上にいるだけなら、そこに居続けられる（勝手に引き戻さない）
        f.update(3.0, false);
        assert!(!f.on, "4px 以内でも、遠くへ離れていなければ戻さない");
        // 一番下まで戻れば再開
        f.update(0.5, false);
        assert!(f.on);
        // 遠くへ離れ、まだ遠い間は再開しない・4px 以内に入ったら再開（前の 60px では 30px 上でも吸い付いた）
        f.update(400.0, true);
        f.update(200.0, false);
        f.update(30.0, false);
        assert!(!f.on, "30px 上は吸い付かない");
        f.update(5.0, false);
        assert!(!f.on);
        f.update(3.0, false);
        assert!(f.on && !f.left_zone);
    }
}
