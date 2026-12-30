//! 答えを待つカード（許可・選択式の質問・計画の承認・返事のボタン）と、引き継ぎのボタン。
//!
//! - 答えを待っている間のカードは、流れの中ではなく**入力欄のすぐ上に固定**して出す（`pinned`・`flow.rs` が流れから外す）。小さなウィンドウでも、本文（命令など）だけが中で
//!   スクロールして、ボタンの行は切れない（本文の最大の高さは呼び出し側が決める）。答えた後は、流れの中に1行の領収（`receipt`）が残る。
//! - 許可のカード: 主のボタンは2つ（「拒否」と「許可」＝許可は主の色）。「この会話の間は許可」は2行目に見える形で（スマホと同じ置き場）。
//!   拒否の一言の欄は「拒否」を押した時に開き、開いた後の「拒否を送る」で送る（一言は空でもよい）。欄は「キャンセル」か Esc で閉じる（拒否は送らない）。
//!   **Enter＝許可・Esc＝拒否のキーは付けない**（誤操作が怖い）。言葉は共通の表 `pc_core::terms`（許可／拒否・この会話の間）。
//! - 押し間違いの守り: カードが出てから 0.4 秒・**直前のキー入力から 0.4 秒**は、答えのボタンを押せない（打っている途中の押し間違い）。返事のボタンのカードも同じ。
//! - 質問のカード: 数字キー 1〜9 で選べる（入力欄などの文字の欄にフォーカスが無い時・フォーカスの枠だけ）。
//! - 押せるかは `Model::caps`（できる事の旗）で決める。旗が false の時だけ灰色にして、カードの頭に「スマホで答えてください」を出す。
//! - 答えを送ったカードは、答えが届くまで押せない。ただし 10 秒たつか、同じ id のカードが新しい塊として出直したら、押し直せる（答えが届かなかった時に固まらない）。

use super::flow::is_pending_card;
use super::skin::{BtnRole, Edge, Icon, Skin, TitleStyle};
use super::{AskDraft, UiState, copy};
use crate::model::*;
use eframe::egui::{self, Key, Modifiers, RichText, TextEdit};
use pc_core::terms;
use std::time::Duration;
use pc_core::i18n::{t, tf};

/// 答えを送ってから、答え未了のまま押し直せるようにするまでの秒数。
const SENT_UNLOCK_SECS: f64 = 10.0;
/// 答えのボタンを押せるようになるまでの秒数: カードが出てから・直前のキー入力から（押し間違い）。
pub const PRESS_GUARD_SECS: f64 = 0.4;
/// 領収の1行に出す命令の頭の字数（それより後ろは「…」・実際は幅でも切れる）。
const RECEIPT_HEAD: usize = 80;
/// 数字キーの並び（1〜9）。
const NUM_KEYS: [Key; 9] = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9];

/// カード・書きかけの鍵（会話 id/カード id）。
fn key(sid: &str, card_id: &str) -> String {
    format!("{sid}/{card_id}")
}

/// カードの詰め方（枠に残る高さが小さいほど詰める。答えのボタン〈許可・拒否・選択を送る〉は常に見せ、中身だけを送りにする）。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub(crate) enum Dense {
    /// 余裕のある形（今まで通り）。
    Full,
    /// 余白を詰め、ボタンを 1 列にする（質問の数字キーの案内は出さない）。
    Compact,
    /// 題の行にボタンを置く（中身は送り）。質問と返事だけ。
    Tiny,
    /// 本文を 3 行も見せられない枠: カードには「内容を確かめる」（と拒否）だけを置き、全文と答えのボタンは画面の一番上に重ねて出す。
    Review,
}

/// カードに使える高さ。
#[derive(Clone, Copy)]
pub(super) struct CardRoom {
    /// 本文の高さの上限（ウィンドウの約 4 割）。
    pub body_max: f32,
    /// 質問の本文に残したい高さ。
    pub ask_floor: f32,
    /// カードの全部で使ってよい高さ。
    pub room: f32,
}

/// カードの頭: 題＋（答え待ちで押せない時は）「スマホで答えてください」＋会話の名前（枠の頭と同じ名前・長ければ「…」）。
/// `titles` は長い順の言い方（1 行に入る最初の物を使う）。`Dense::Full` は、入らなければ折り返して全部出す。
fn head(ui: &mut egui::Ui, skin: &Skin, caps: Caps, titles: &[String], name: &str, pending: bool, dense: Dense) {
    let phone = pending && !caps.can_answer;
    let gap = skin.sp(if dense == Dense::Full { 6.0 } else { 2.0 });
    if skin.title_style() != TitleStyle::None {
        // 98・レトロウィンドウ: ダイアログのタイトルバー（横グラデーション・白い太字）。「スマホで答えてください」は帯の下に
        let pad = skin.dense_card_frame(dense).inner_margin;
        let title = fit_title(ui, titles, ui.available_width() - name_min_w(ui, skin, name));
        skin.card_title_named(ui, &title, name, egui::vec2(f32::from(pad.left), f32::from(pad.top)));
        ui.add_space(gap);
        if phone {
            ui.label(RichText::new(t("cards.answer_on_phone")).small().strong().color(skin.st_wait_text));
        }
        return;
    }
    let room = ui.available_width() - name_min_w(ui, skin, name) - ui.spacing().item_spacing.x;
    if dense != Dense::Full || title_w(ui, &titles[0]) <= room && !phone {
        // 詰めた形は 1 行（本文の場所を残す・道具の名前を残して短くする）
        ui.horizontal(|ui| title_line(ui, skin, titles, name, phone));
    } else {
        // 長い題は折り返して全部見せる（道具の名前を欠かさない）。会話の名前は次の行
        ui.add(egui::Label::new(RichText::new(&titles[0]).strong().color(skin.text_main)).wrap());
        if phone {
            ui.add(egui::Label::new(RichText::new(t("cards.answer_on_phone")).small().strong().color(skin.st_wait_text)).wrap());
        }
        ui.add(egui::Label::new(RichText::new(name).small().color(skin.text_muted)).truncate());
    }
    ui.add_space(gap);
}

/// 題の字の幅（本文の書体）。
fn title_w(ui: &egui::Ui, text: &str) -> f32 {
    let font = egui::TextStyle::Body.resolve(ui.style());
    ui.painter().layout_no_wrap(text.to_owned(), font, egui::Color32::PLACEHOLDER).size().x + 2.0
}

/// 題の後ろに会話の名前の頭 3 文字ぶんを残すのに要る幅（間を含む）。
fn name_min_w(ui: &egui::Ui, skin: &Skin, name: &str) -> f32 {
    let short: String = name.chars().take(3).collect();
    let font = egui::TextStyle::Small.resolve(ui.style());
    ui.painter().layout_no_wrap(format!("{short}…"), font, egui::Color32::PLACEHOLDER).size().x + 2.0 + skin.sp(6.0)
}

/// `room` に 1 行で入る最初の言い方（どれも入らなければ一番短い物）。
fn fit_title(ui: &egui::Ui, titles: &[String], room: f32) -> String {
    titles.iter().find(|x| title_w(ui, x) <= room).or_else(|| titles.last()).cloned().unwrap_or_default()
}

/// 許可のカードの題の言い方（長い順）。道具の名前を頭に置く（切れても道具が残る）。長い名前（`mcp__サーバー__動作`）は中を省いて動作の名前を残す。
fn perm_titles(tool: &str) -> Vec<String> {
    let mut names = vec![tool.to_owned()];
    if let Some((head, action)) = tool.rsplit_once("__") {
        let head = head.split("__").next().unwrap_or(head);
        names.push(format!("{head}__…__{action}"));
        names.push(format!("…{action}"));
    }
    names.iter().map(|x| tf("cards.perm_waiting", &[("tool", x)])).collect()
}

/// 題の 1 行（題・答えられない時の一言・会話の名前。入らない分は「…」）。
fn title_line(ui: &mut egui::Ui, skin: &Skin, titles: &[String], name: &str, phone: bool) {
    // 狭くても会話の名前に頭の 3 文字ぶんは残す（題の方を先に短くする）
    let name_w = name_min_w(ui, skin, name);
    let extra = skin.sp(6.0);
    let room = ui.available_width() - name_w - ui.spacing().item_spacing.x;
    // 名前を並べると道具の名前が欠ける時は、名前の方を譲る（同じ名前は枠の頭に出ている）
    let fits = room >= name_w && titles.iter().any(|x| title_w(ui, x) <= room);
    let title = fit_title(ui, titles, if fits { room } else { ui.available_width() });
    ui.scope(|ui| {
        if fits {
            ui.set_max_width(room);
        }
        ui.add(egui::Label::new(RichText::new(&title).strong().color(skin.text_main)).truncate());
    });
    if phone {
        ui.add(egui::Label::new(RichText::new(t("cards.answer_on_phone")).small().strong().color(skin.st_wait_text)).truncate());
    }
    if fits && ui.available_width() >= name_w - 0.5 {
        ui.add_space(extra);
        ui.add(egui::Label::new(RichText::new(name).small().color(skin.text_muted)).truncate());
    }
}

/// 詰めたカードの 1 行目: 右にボタン（`buttons` は右の端から左へ）、残りに題と会話の名前。
fn tiny_head(ui: &mut egui::Ui, skin: &Skin, caps: Caps, titles: &[String], name: &str, buttons: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = skin.sp(6.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            buttons(ui);
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| title_line(ui, skin, titles, name, !caps.can_answer));
        });
    });
    ui.add_space(skin.sp(2.0));
}

/// 本文の 1 行の高さ（命令は等幅の字）。
fn body_row(ui: &egui::Ui, skin: &Skin, kind: &BlockKind) -> f32 {
    match kind {
        BlockKind::Permission(_) => skin.mono_row_h(ui),
        // 計画は Markdown の行の高さ（日本語の字でも同じ高さで描く）
        BlockKind::Plan(_) => super::skin::body_line(ui),
        _ => ui.text_style_height(&egui::TextStyle::Body),
    }
}

/// カードの中に答えのボタンを置くのに、本文に最低これだけは見せる高さ: 許可の命令・計画は 3 行・質問は問いと最初の選択肢・返事はボタン 1 段。
fn body_min(ui: &egui::Ui, skin: &Skin, kind: &BlockKind) -> f32 {
    let line = ui.text_style_height(&egui::TextStyle::Body);
    match kind {
        BlockKind::Permission(_) | BlockKind::Plan(_) => body_row(ui, skin, kind) * 3.0 + 2.0,
        BlockKind::Ask(_) => line + skin.hit() + 3.0 * ui.spacing().item_spacing.y,
        _ => skin.hit(),
    }
}

/// 本文（送りの中身）を除いたカードの高さの見積もり（点・測る前の分）。
fn chrome_est(ui: &egui::Ui, skin: &Skin, kind: &BlockKind, dense: Dense) -> f32 {
    let line = ui.text_style_height(&egui::TextStyle::Body);
    let title = if skin.windowed() { line.max(skin.hit()) + 2.0 } else { line };
    let button = (ui.text_style_height(&egui::TextStyle::Button) + ui.spacing().button_padding.y * 2.0).max(skin.hit());
    let gap = ui.spacing().item_spacing.y;
    let pad = 2.0 * f32::from(skin.dense_card_frame(dense).inner_margin.top) + 2.0;
    let session = matches!(kind, BlockKind::Permission(c) if c.session_allow_offered);
    let note = if matches!(kind, BlockKind::Plan(_)) { skin.hit() + skin.sp(6.0) } else { 0.0 };
    // 命令・計画の窪みの余白
    let well = match kind {
        BlockKind::Permission(_) | BlockKind::Plan(_) => {
            if dense == Dense::Full { 16.0 } else { 6.0 }
        }
        _ => 0.0,
    };
    let second = if session { skin.sp(6.0) + button + gap } else { 0.0 };
    match dense {
        Dense::Full => {
            let hint = if matches!(kind, BlockKind::Ask(_)) { ui.text_style_height(&egui::TextStyle::Small) + gap } else { 0.0 };
            pad + title + skin.sp(6.0) + skin.sp(8.0) + button + second + hint + note + well + 3.0 * gap
        }
        Dense::Compact => pad + title + skin.sp(2.0) + skin.sp(4.0) + button + second + note + well + 3.0 * gap,
        Dense::Tiny => pad + title.max(button) + skin.sp(2.0) + 2.0 * gap,
        // 題の行とボタンの行
        Dense::Review => pad + title + button + skin.sp(2.0) + 3.0 * gap,
    }
}

/// 答えを待っているカードを全部、詰めた形（`Dense::Compact`）で出すのに要る高さ。1 枚も無ければ 0。
pub(super) fn min_height(ui: &egui::Ui, skin: &Skin, blocks: &[Block]) -> f32 {
    blocks.iter().filter(|b| is_pending_card(&b.kind)).map(|b| chrome_est(ui, skin, &b.kind, Dense::Compact) + body_min(ui, skin, &b.kind) + skin.sp(8.0) + ui.spacing().item_spacing.y).sum()
}

/// カードを一番詰めた形（本文を出さず、題の行とボタンの行）に要る高さ。
fn least_height(ui: &egui::Ui, skin: &Skin, kind: &BlockKind) -> f32 {
    chrome_est(ui, skin, kind, Dense::Review)
}

/// カードの id。
fn card_id(kind: &BlockKind) -> Option<&str> {
    match kind {
        BlockKind::Permission(c) => Some(&c.id),
        BlockKind::Ask(c) => Some(&c.id),
        BlockKind::Plan(c) => Some(&c.id),
        BlockKind::Reply(c) => Some(&c.id),
        _ => None,
    }
}

/// カードの中身の印（道具と中身の全部）。替われば別のカードとして扱う（番号が同じままでも）。
fn mark_of(kind: &BlockKind) -> u64 {
    match kind {
        BlockKind::Permission(c) => content_mark(&[c.tool.as_str(), c.detail.as_str()]),
        BlockKind::Plan(c) => content_mark(&[c.plan_md.as_str()]),
        BlockKind::Reply(c) => reply_mark(&c.question, &c.options),
        BlockKind::Ask(c) => {
            let parts: Vec<&str> = c.questions.iter().flat_map(|q| [q.header.as_str(), q.question.as_str()].into_iter().chain(q.options.iter().flat_map(|o| [o.label.as_str(), o.description.as_str()]))).collect();
            content_mark(&parts)
        }
        _ => 0,
    }
}

/// 選ばれている表示（答え済み）。
fn chosen_btn(ui: &mut egui::Ui, skin: &Skin, selected: bool, text: impl Into<String>) {
    let _ = skin.toggle_btn(ui, false, selected, text);
}

/// 一言の欄（拒否・直してほしい）。書きかけは `notes` に覚える。中身（前後の空白を除いた物）を返す。`focus` なら、この回にフォーカスを当てる。
fn note_box(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, enabled: bool, k: &str, hint: &str, width: f32, focus: bool) -> String {
    let buf = st.notes.entry(k.to_owned()).or_default();
    skin.touch(ui, |ui| {
        let r = skin.text_field(ui, enabled, TextEdit::singleline(buf).id_salt(("note", k)).hint_text(hint).desired_width(width).align(egui::Align2::LEFT_CENTER));
        if focus {
            r.request_focus();
        }
    });
    buf.trim().to_owned()
}

/// ボタンの字の幅（余白つき・点）。
fn btn_w(ui: &egui::Ui, text: &str) -> f32 {
    let font = egui::TextStyle::Button.resolve(ui.style());
    ui.painter().layout_no_wrap(text.to_owned(), font, egui::Color32::PLACEHOLDER).size().x + ui.spacing().button_padding.x * 2.0
}

/// 答えのボタンの行。`need_w` の幅があれば右寄せ（`add(ui, 0)` が一番右・以後は左へ）・足りなければ左から次の行へ折り返す（重ならない・切れない）。
fn action_row(ui: &mut egui::Ui, skin: &Skin, need_w: f32, n: usize, mut add: impl FnMut(&mut egui::Ui, usize)) {
    if ui.available_width() >= need_w {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = skin.sp(12.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                for i in 0..n {
                    add(ui, i);
                }
            });
        });
    } else {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(skin.sp(12.0), skin.sp(8.0));
            for i in (0..n).rev() {
                add(ui, i);
            }
        });
    }
}

/// 答えのボタンの押しを受けるか。指・マウスの押しは、押し始めが守りの明けた時（`ready`）より後の物だけ
/// （押している間に問いが替わった・出た直後から押していた指は受けない）。
fn taken(ui: &egui::Ui, st: &UiState, r: &egui::Response, ready: f64) -> bool {
    r.clicked() && (!ui.input(|i| i.pointer.any_released()) || st.press_started >= ready)
}

/// 守りが明ける時刻（egui の秒）。
fn ready_at(ui: &egui::Ui, st: &mut UiState, k: &str, seq: u64) -> f64 {
    let left = press_guard(ui, st, k, seq);
    ui.input(|i| i.time) + left
}

/// 1 枚のカードの描きに要る物。
struct Card<'a> {
    sid: &'a str,
    name: &'a str,
    /// 会話 id/カード id（書きかけ・理由の欄の鍵）。
    k: String,
    /// `k` に中身の印を足した物（押し間違いの守り・送った印・送りの位置・部品の番号の鍵）。
    gk: String,
    seq: u64,
    mark: u64,
    dense: Dense,
    /// 本文の高さの上限。
    max_body: f32,
}

/// 答えを送った後の始末（書きかけを捨て・答えが届くまで押せなくする）。`k` は書きかけの鍵・`gk` は中身の印まで含む鍵。
fn sent(ui: &egui::Ui, st: &mut UiState, k: &str, gk: &str, seq: u64) {
    st.notes.remove(k);
    st.ask_drafts.remove(k);
    st.deny_open.remove(k);
    st.sent_cards.insert(gk.to_owned(), (ui.input(|i| i.time), seq));
}

/// このカードは答えを送った後で、答え待ちか。10 秒たつか別の塊（出直したカード）になっていたら、待ちを外して false。
fn locked(ui: &egui::Ui, st: &mut UiState, k: &str, seq: u64) -> bool {
    let now = ui.input(|i| i.time);
    match st.sent_cards.get(k).copied() {
        Some((at, s)) if s == seq && now - at < SENT_UNLOCK_SECS => {
            ui.ctx().request_repaint_after(Duration::from_secs_f64((at + SENT_UNLOCK_SECS - now).clamp(0.05, 1.0)));
            true
        }
        Some(_) => {
            st.sent_cards.remove(k);
            false
        }
        None => false,
    }
}

/// 答えが届いたカード: 答え待ちの印は要らない。
fn settled(st: &mut UiState, k: &str) {
    if !st.sent_cards.is_empty() {
        st.sent_cards.retain(|gk, _| !gk.strip_prefix(k).is_some_and(|rest| rest.starts_with('@')));
    }
}

/// 答えのボタンを押せるまでの残り（秒・押せるなら 0 以下）。カードが初めて描かれてから `PRESS_GUARD_SECS`・直前のキー入力から `PRESS_GUARD_SECS`。
/// 残りがあれば、その時間の後にもう一度描く。入力欄の「止める」も同じ守りを使う（`input.rs`）。
pub(super) fn press_guard(ui: &egui::Ui, st: &mut UiState, k: &str, seq: u64) -> f64 {
    let now = ui.input(|i| i.time);
    let seen = st.card_seen.entry(format!("{k}/{seq}")).or_insert(now);
    if st.settle.hidden_now {
        *seen = now; // 置き場所へ送っている透明のフレームは「出てから」に数えない（見えていない間に待ちが終わらない）
    }
    let by_card = *seen + PRESS_GUARD_SECS - now;
    let by_key = st.last_key_at + PRESS_GUARD_SECS - now;
    let left = by_card.max(by_key);
    if left > 0.0 {
        ui.ctx().request_repaint_after(Duration::from_secs_f64(left));
    }
    left
}

// ---------------------------------------------------------------- 入力欄の上に固定する（答えを待っている物）

/// この会話で答えを待っているカードを、入力欄のすぐ上に出す（`fit` の高さに入るように詰め方と本文の高さを決める）。
/// 古い物から順に積む（普通は1枚）。1枚も無ければ何も描かない。一番詰めても入らない時は、カードの全部を送りにする。出したカードの数を返す。
#[allow(clippy::too_many_arguments)]
pub(super) fn pinned(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, caps: Caps, sid: &str, name: &str, blocks: &[Block], fit: CardRoom) -> usize {
    let cards: Vec<&Block> = blocks.iter().filter(|b| is_pending_card(&b.kind)).collect();
    if cards.is_empty() {
        return 0;
    }
    let space = skin.sp(8.0) + ui.spacing().item_spacing.y;
    let per = fit.room / cards.len() as f32 - space;
    let least: f32 = cards.iter().map(|b| least_height(ui, skin, &b.kind) + space).sum();
    let draw = |ui: &mut egui::Ui, st: &mut UiState| {
        let width = ui.available_width();
        for b in &cards {
            let k = key(sid, card_id(&b.kind).unwrap_or_default());
            let mark = mark_of(&b.kind);
            // 同じ id のまま中身が替わったカード（塊の番号か中身の印が違う）: 前の中身に向けた選び・理由の欄・重ねた画面を捨てる
            if st.card_seq.insert(k.clone(), (b.seq, mark)).is_some_and(|old| old != (b.seq, mark)) {
                st.ask_drafts.remove(&k);
                st.notes.remove(&k);
                st.deny_open.remove(&k);
                if st.review.as_deref() == Some(k.as_str()) {
                    st.review = None;
                }
            }
            let gk = format!("{k}@{mark:x}");
            let shown = st.card_layout.get(&k).copied();
            let line = ui.text_style_height(&egui::TextStyle::Body);
            let row = body_row(ui, skin, &b.kind);
            // 測った高さの覚えの鍵: カード・詰め方・理由の欄を開いているか・字の大きさ
            let deny = st.deny_open.contains(&k);
            let chrome_key = |dense: Dense| (gk.clone(), dense, deny, row.round() as u32);
            // 本文を除いた高さは、同じ幅で測った値があればそれ（ボタンが折り返したカードも数に入る）・無ければ見積もり
            let chrome_of = |ui: &egui::Ui, st: &UiState, dense: Dense| match st.card_chrome.get(&chrome_key(dense)) {
                Some(&(w, h)) if (w - width).abs() < 0.5 => h,
                _ => chrome_est(ui, skin, &b.kind, dense),
            };
            let min = body_min(ui, skin, &b.kind);
            // 「内容を確かめる」からカードの中の答えに戻るのは、1 行ぶん余裕ができてから（境目で行ったり来たりしない）
            let slack = if shown.is_some_and(|(d, _)| d == Dense::Review) { row } else { 0.0 };
            let mut dense = if per - slack >= chrome_of(ui, st, Dense::Full) + min.max(line * 2.0 + 16.0) {
                Dense::Full
            } else if per - slack >= chrome_of(ui, st, Dense::Compact) + min {
                Dense::Compact
            } else {
                Dense::Tiny
            };
            // 命令・計画は、3 行見せられなければカードの中で答えさせない。返事は、問いの 1 行とボタンが入らなければ同じ
            if dense == Dense::Tiny && (matches!(b.kind, BlockKind::Permission(_) | BlockKind::Plan(_)) || matches!(b.kind, BlockKind::Reply(_)) && per - slack < chrome_of(ui, st, Dense::Tiny) + line + skin.hit()) {
                dense = Dense::Review;
            }
            let chrome = chrome_of(ui, st, dense);
            let left = (per - chrome).max(line);
            let max_body = fit.body_max.max(min).min(left);
            // 詰め方が替わると答えのボタンの場所が替わる＝押し間違いの守りを数え直す
            let guard_key = format!("{gk}/{}", b.seq);
            if shown.is_some_and(|(d, _)| d != dense) {
                st.card_seen.remove(&guard_key);
            }
            let card = Card { sid, name, k: k.clone(), gk: gk.clone(), seq: b.seq, mark, dense, max_body };
            let top = ui.cursor().min;
            // 部品の番号に中身の印を入れる（押している間に中身が替わったら、離しても新しいボタンの押しにならない）
            let (frame_h, body_h) = ui
                .push_id((&gk, b.seq), |ui| match &b.kind {
                    BlockKind::Permission(c) => permission_pinned(ui, skin, st, caps, &card, c),
                    BlockKind::Ask(c) => ask_pinned(ui, skin, st, caps, &card, c, fit.body_max.max(fit.ask_floor).max(min).min(left), fit.body_max >= fit.ask_floor),
                    BlockKind::Plan(c) => plan_pinned(ui, skin, st, caps, &card, c),
                    BlockKind::Reply(c) => reply_pinned(ui, skin, st, caps, &card, c),
                    _ => (0.0, 0.0),
                })
                .inner;
            // カードが動いた（上に物が増えた・前のカードが消えた・ウィンドウの大きさが替わった）時も数え直す
            let rect = egui::Rect::from_min_size(top, egui::vec2(width, frame_h));
            if st.card_layout.insert(k.clone(), (dense, rect)).is_some_and(|(_, old)| (old.min - rect.min).length() > 2.0 || (old.max - rect.max).length() > 2.0) {
                st.card_seen.remove(&guard_key);
                ui.ctx().request_repaint();
            }
            // 本文を除いた高さを測って覚える（次の回の本文の高さと詰め方に使う）
            let measured = (frame_h - body_h).max(0.0);
            if body_h > 0.0 && st.card_chrome.insert(chrome_key(dense), (width, measured)).is_none_or(|(w, h)| (w - width).abs() > 0.5 || (h - measured).abs() > 0.5) {
                ui.ctx().request_discard("札の高さが変わった");
                ui.ctx().request_repaint();
            }
            ui.add_space(skin.sp(8.0));
        }
    };
    if least > fit.room {
        let room = fit.room.max(skin.hit() * 2.0);
        skin.scroll(ui, egui::ScrollArea::vertical().id_salt(("dock_cards", sid)).max_height(room).min_scrolled_height(room).auto_shrink([false, true]), |ui| draw(ui, st));
    } else {
        draw(ui, st);
    }
    cards.len()
}

/// 送りの中身の、下に隠れている行の数（`inner` は見えている範囲・`content` は中身の高さ・`offset` は送った量・`row` は 1 行の高さ）。全部見えていれば 0。
fn hidden_rows(inner: egui::Rect, content: f32, offset: f32, row: f32) -> usize {
    if !Skin::has_more_below(inner, egui::vec2(inner.width(), content), offset) {
        return 0;
    }
    ((content - offset - inner.height()) / row).ceil().max(1.0) as usize
}

/// 「▼ 続き（ほか N 行）」。
fn more_label(n: usize) -> String {
    tf("cards.more_lines", &[("n", &n.to_string())])
}

/// 描いた物（`rect`）のうち、画面に実際に見えている高さ。
fn seen_height(ui: &egui::Ui, rect: egui::Rect) -> f32 {
    rect.intersect(ui.clip_rect()).intersect(ui.ctx().content_rect()).height()
}

/// 中身が 3 行（それより低ければ中身の全部）見えているか。
fn three_rows_seen(ui: &egui::Ui, rect: egui::Rect, row: f32) -> bool {
    seen_height(ui, rect) >= rect.height().min(row * 3.0) - 1.0
}

/// 中身を 1 つ続きの印つきで送る（棒はいつも見せる）。返すのは（中身の描きの返り, 送りの見えている高さ, 下に隠れている行の数）。
fn body_scroll<R>(ui: &mut egui::Ui, skin: &Skin, salt: impl std::hash::Hash + std::fmt::Debug, max_h: f32, row: f32, add: impl FnOnce(&mut egui::Ui) -> R) -> (R, f32, usize) {
    let before = ui.spacing().scroll;
    ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
    let out = skin.scroll(ui, egui::ScrollArea::vertical().id_salt(salt).max_height(max_h).min_scrolled_height(max_h).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible).auto_shrink([false, true]), add);
    ui.spacing_mut().scroll = before;
    let hidden = hidden_rows(out.inner_rect, out.content_size.y, out.state.clamped_offset().y, row);
    (out.inner, out.inner_rect.height(), hidden)
}

/// カードの中の命令・計画の窪み（生の字のまま・中でスクロール・最大の高さ `max_body`）。字はなぞって選べる・乗せると右上に「内容をコピー」（全文）。
/// 返すのは（送りの高さ, 下に隠れている行の数, 3 行〈か全部〉見えているか）。
fn body_well(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, id: &str, max_body: f32, dense: Dense, text: &str) -> (f32, usize, bool) {
    let row = skin.mono_row_h(ui);
    let mut out = (0.0, 0, false);
    let r = skin.show_framed(ui, skin.well_frame(dense), Edge::Sunken, |ui| {
        ui.set_width(ui.available_width());
        let (enough, height, hidden) = body_scroll(ui, skin, ("card_body", id), max_body, row, |ui| {
            let r = skin.mono_wrap(ui, text, skin.text_main);
            three_rows_seen(ui, r.rect, row)
        });
        out = (height, hidden, enough);
    });
    let rect = r.response.rect;
    copy::button(ui, skin, st, ui.scope_id().with(("copy_card", id)), rect, rect.right_top() + egui::vec2(-4.0, 4.0), egui::Align2::RIGHT_TOP, t("cards.copy_card"), || pc_core::copy::message(text));
    out
}

/// サーバーが「この会話の間は許可」で覚える内容を中身の後ろに足す時の区切り（`pc_remote.py` の `HOOKPERM_SHOW_HEAD`）。
const RULE_HEAD: &str = "\n―― 「この会話の間は許可」で覚える内容 ――\n";
/// 覚える内容をカードの中に出すのは、この行数・字数まで（長い物は重ねた画面で）。
const RULE_CARD_LINES: usize = 3;
const RULE_CARD_CHARS: usize = 140;

/// 「この会話の間は許可」で覚える内容の写し（最後の区切りより後ろ）。**本文からは外さない**＝命令の中に区切りと同じ行があっても、
/// 全部の字が本文に出る。写しを出すのはサーバーが `allow_session` を受ける問いだけ。
fn rules_of(detail: &str) -> Option<&str> {
    detail.rfind(RULE_HEAD).map(|i| detail[i + RULE_HEAD.len()..].trim_end())
}

/// 覚える内容の字（見出し＋規則）を描く。返すのは全部見えているか。
fn rules_label(ui: &mut egui::Ui, skin: &Skin, rules: &str) -> bool {
    let text = tf("cards.session_rules", &[("rules", rules)]);
    let r = ui.add(egui::Label::new(RichText::new(text).small().color(skin.text_main)).wrap());
    seen_height(ui, r.rect) >= r.rect.height() - 1.0
}

/// サーバーが中身の後ろを切った時の「以下 N 字省略」の N の合計（切った所が何か所あっても全部拾う）。
fn omitted_chars(text: &str) -> Option<u64> {
    let found: Vec<u64> = text
        .split("（以下 ")
        .skip(1)
        .filter_map(|tail| {
            let digits: String = tail.chars().take_while(char::is_ascii_digit).collect();
            tail[digits.len()..].starts_with(" 字省略").then(|| digits.parse().ok()).flatten()
        })
        .collect();
    (!found.is_empty()).then(|| found.iter().sum())
}

/// 中身が切られている・出し切れない時の注意（答えのボタンのすぐ上）。
fn warnings(ui: &mut egui::Ui, skin: &Skin, text: &str, enough: bool) {
    let warn = |ui: &mut egui::Ui, w: String| {
        ui.add(egui::Label::new(RichText::new(w).small().strong().color(skin.danger)).wrap());
    };
    if let Some(n) = omitted_chars(text) {
        warn(ui, tf("cards.omitted", &[("n", &n.to_string())]));
    }
    if !enough {
        warn(ui, t("cards.cannot_show").to_owned());
    }
}

/// ボタンの行の左に続きの印（`more`）を置く。並びきらなければ、印を 1 行にして下にボタンの行。
fn row_with_more(ui: &mut egui::Ui, skin: &Skin, more: usize, need_w: f32, n: usize, mut add: impl FnMut(&mut egui::Ui, usize)) {
    if more == 0 {
        action_row(ui, skin, need_w, n, add);
        return;
    }
    let text = RichText::new(more_label(more)).small().strong().color(skin.text_main);
    let font = egui::TextStyle::Small.resolve(ui.style());
    let w = ui.painter().layout_no_wrap(more_label(more), font, egui::Color32::PLACEHOLDER).size().x;
    if ui.available_width() >= need_w + w + skin.sp(12.0) {
        ui.horizontal(|ui| {
            ui.label(text);
            ui.spacing_mut().item_spacing.x = skin.sp(12.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                for i in 0..n {
                    add(ui, i);
                }
            });
        });
    } else {
        ui.label(text);
        action_row(ui, skin, need_w, n, add);
    }
}

/// 本文を出さない形のカードの中身: 題の行（幅いっぱい＝道具の名前が残る）と、右にボタン（`buttons` は右の端から左へ）・左に本文の頭出し「最初の行 … ほか N 行」の行。
fn review_rows(ui: &mut egui::Ui, skin: &Skin, caps: Caps, titles: &[String], name: &str, text: &str, buttons: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| title_line(ui, skin, titles, name, !caps.can_answer));
    ui.add_space(skin.sp(2.0));
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    let first = lines.next().unwrap_or("").trim().to_owned();
    let rest = lines.count();
    let cut = omitted_chars(text).is_some();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = skin.sp(6.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            buttons(ui);
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let more = if cut { t("cards.omitted_short").to_owned() } else { tf("cards.lines_more", &[("n", &rest.to_string())]) };
                let rest = if cut { rest.max(1) } else { rest };
                let font = egui::TextStyle::Small.resolve(ui.style());
                let more_w = if rest > 0 { ui.painter().layout_no_wrap(more.clone(), font, egui::Color32::PLACEHOLDER).size().x + ui.spacing().item_spacing.x } else { 0.0 };
                let room = ui.available_width() - more_w;
                if room > 24.0 {
                    ui.scope(|ui| {
                        ui.set_max_width(room);
                        ui.add(egui::Label::new(RichText::new(first).small().monospace().color(skin.text_muted)).truncate());
                    });
                }
                if rest > 0 {
                    ui.add(egui::Label::new(RichText::new(more).small().strong().color(skin.text_main)).truncate());
                }
            });
        });
    });
}

// ---------------------------------------------------------------- 重ねた画面（内容を確かめる）

/// 「内容を確かめる」を開く（重ねた画面のボタンは、開いてから少し待って押せる）。
fn open_review(st: &mut UiState, c: &Card<'_>) {
    st.card_seen.remove(&format!("review/{}/{}", c.gk, c.seq));
    st.review_rect = None;
    st.review_foot = ReviewFoot::default();
    st.review_focus = true;
    st.review = Some(c.k.clone());
}

/// 重ねた画面の下（ボタンの行と、入れば注意・理由の欄）の高さの覚え。
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct ReviewFoot {
    /// ボタンの行の高さ。
    buttons: f32,
    /// 注意・理由の欄の高さ（同じ画面の大きさの間の一番高い値＝注意の増減で置き場が行き来しない）。
    extra: f32,
    /// 測った時の画面の大きさ。
    screen: egui::Vec2,
}

/// 画面の一番上に重ねる「内容を確かめる」の画面。上は送り（`body`: 会話の名前・道具・全文）・下はボタン（`foot`）で、ボタンはウィンドウの中に固定する。
/// `extra`（注意・理由の欄）は、入れば下に・入らなければ送りの後ろに置く。閉じる（Esc・外を押す）だけでは何も答えない。返すのは閉じるか。
#[allow(clippy::too_many_arguments)]
fn review_window<T>(
    ui: &egui::Ui,
    skin: &Skin,
    st: &mut UiState,
    c: &Card<'_>,
    row: f32,
    body: impl FnOnce(&mut egui::Ui, &mut UiState) -> T,
    extra: impl Fn(&mut egui::Ui, &mut UiState, &T),
    foot: impl FnOnce(&mut egui::Ui, &mut UiState, T, usize),
) -> bool {
    let ctx = ui.ctx().clone();
    let screen = ctx.content_rect();
    let margin = 8.0;
    let m = egui::Modal::new(egui::Id::NULL.with(("card_review", &c.gk, c.seq))).frame(egui::Frame::NONE).show(&ctx, |ui| {
        let pad = skin.dock_card_frame().inner_margin;
        ui.set_width((screen.width() - 2.0 * margin - f32::from(pad.left) - f32::from(pad.right)).clamp(200.0, 640.0));
        skin.show_framed(ui, skin.dock_card_frame(), Edge::Raised, |ui| {
            ui.set_width(ui.available_width());
            let total = screen.height() - 2.0 * margin - f32::from(pad.top) - f32::from(pad.bottom) - ui.spacing().item_spacing.y * 2.0;
            let measured = if st.review_foot.screen == screen.size() { st.review_foot } else { ReviewFoot::default() };
            // 注意・理由の欄を下に固定すると本文が 3 行取れない時は、送りの後ろへ
            let pinned_extra = measured.buttons + measured.extra + row * 3.0 + 8.0 <= total;
            let fixed = measured.buttons + if pinned_extra { measured.extra } else { 0.0 };
            let room = (total - fixed).max(row);
            let mut extra_h = 0.0;
            let mut draw_extra = |ui: &mut egui::Ui, st: &mut UiState, seen: &T| {
                let top = ui.cursor().top();
                extra(ui, st, seen);
                extra_h = ui.cursor().top() - top;
            };
            let (seen, _, hidden) = body_scroll(ui, skin, ("review", &c.gk), room, row, |ui| {
                let seen = body(ui, st);
                if !pinned_extra {
                    draw_extra(ui, st, &seen);
                }
                seen
            });
            if pinned_extra {
                draw_extra(ui, st, &seen);
            }
            let top = ui.cursor().top();
            foot(ui, st, seen, hidden);
            let now = ReviewFoot { buttons: ui.cursor().top() - top, extra: extra_h.max(measured.extra), screen: screen.size() };
            if (now.buttons - measured.buttons).abs() > 0.5 || (now.extra - measured.extra).abs() > 0.5 {
                st.review_foot = now;
                ui.ctx().request_discard("重ねた画面の下の高さが変わった");
                ui.ctx().request_repaint();
            }
        });
    });
    // 画面の大きさが替わったら、ボタンの場所が替わる＝守りを数え直す
    let rect = m.response.rect;
    if st.review_rect.replace(rect).is_some_and(|old| (old.min - rect.min).length() > 2.0 || (old.max - rect.max).length() > 2.0) {
        st.card_seen.remove(&format!("review/{}/{}", c.gk, c.seq));
        ui.ctx().request_repaint();
    }
    m.should_close()
}

/// 重ねた画面の答えの守りが明ける時刻（開いてから・画面の大きさが替わってから 0.4 秒）。
fn review_ready(ui: &egui::Ui, st: &mut UiState, c: &Card<'_>) -> f64 {
    ready_at(ui, st, &format!("review/{}", c.gk), c.seq)
}

/// 重ねた画面の頭（題〈道具の全部の名前〉・会話の名前）。
fn review_head(ui: &mut egui::Ui, skin: &Skin, title: &str, name: &str) {
    ui.add(egui::Label::new(RichText::new(title).strong().color(skin.text_main)).wrap());
    ui.add(egui::Label::new(RichText::new(name).small().color(skin.text_muted)).wrap());
    ui.add_space(skin.sp(6.0));
}

// ---------------------------------------------------------------- 許可

/// 許可のカードのボタン。
#[derive(Clone, Copy)]
enum PermBtn {
    Allow,
    Deny,
    Cancel,
    Session,
    Review,
}

/// 許可の答えを選ぶボタンの並びの 1 回分（カードの中でも、重ねた画面でも同じ）。
struct PermPress {
    k: String,
    /// 守りが明ける時刻。
    ready: f64,
    now: f64,
    /// 中身が 3 行（か全部）見えている＝許可してよい。
    shown: bool,
    /// 「この会話の間は許可」で覚える内容が見えている。
    rules_shown: bool,
    /// この回に「拒否」へフォーカスを置く（重ねた画面を開いた時）。
    focus_deny: bool,
    /// 理由の欄を開くだけなら守りを待たない（重ねた画面: 開いた直後の 1 回の押しで開く・何も送らない）。
    deny_now: bool,
    can_answer: bool,
    deny_open: bool,
    min_w: f32,
    answer: Option<PermAnswer>,
    cancel: bool,
    review: bool,
}

impl PermPress {
    fn on(&self) -> bool {
        self.can_answer && self.ready <= self.now
    }

    fn deny_label(&self) -> String {
        if self.deny_open { tf("cards.deny_send", &[("deny", &(terms::deny()).to_string())]) } else { terms::deny().to_owned() }
    }

    fn button(&mut self, ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, b: PermBtn) {
        match b {
            PermBtn::Allow => {
                let r = skin.btn_sized(ui, self.on() && self.shown, terms::allow(), BtnRole::Primary, self.min_w);
                if taken(ui, st, &r, self.ready) {
                    self.answer = Some(PermAnswer::Allow);
                }
            }
            PermBtn::Deny => {
                // 「拒否を送る」は守りの後
                let can = if self.deny_now && !self.deny_open { self.can_answer } else { self.on() };
                let r = skin.btn_sized(ui, can, &self.deny_label(), BtnRole::Normal, self.min_w);
                if self.focus_deny {
                    r.request_focus();
                }
                if self.deny_open {
                    if taken(ui, st, &r, self.ready) {
                        let why = st.notes.get(&self.k).map(|t| t.trim().to_owned()).unwrap_or_default();
                        self.answer = Some(PermAnswer::Deny(why));
                    }
                } else if r.clicked() {
                    st.deny_open.insert(self.k.clone());
                    st.deny_focus = Some(self.k.clone());
                }
            }
            PermBtn::Cancel => {
                if skin.btn(ui, self.can_answer, t("common.cancel"), BtnRole::Normal).on_hover_text(t("cards.close_reason_hover")).clicked() {
                    self.cancel = true;
                }
            }
            PermBtn::Session => {
                let r = skin.btn(ui, self.on() && self.shown && self.rules_shown, terms::allow_for_session(), BtnRole::Normal);
                if taken(ui, st, &r, self.ready) {
                    self.answer = Some(PermAnswer::AllowSession);
                }
            }
            PermBtn::Review => {
                if skin.btn(ui, true, t("cards.review"), BtnRole::Primary).clicked() {
                    self.review = true;
                }
            }
        }
    }

    /// 拒否の理由の欄（開いている間だけ）。
    fn note(&self, ui: &mut egui::Ui, skin: &Skin, st: &mut UiState) {
        if !self.deny_open {
            return;
        }
        let focus = st.deny_focus.as_deref() == Some(self.k.as_str());
        note_box(ui, skin, st, self.can_answer, &self.k, &tf("cards.deny_reason", &[("deny", &(terms::deny()).to_string())]), ui.available_width(), focus);
        if focus {
            st.deny_focus = None;
        }
        ui.add_space(skin.sp(6.0));
    }

    /// ボタンの行に要る幅。
    fn need(&self, ui: &egui::Ui) -> f32 {
        2.0 * 88.0f32.max(btn_w(ui, &self.deny_label())) + if self.deny_open { btn_w(ui, t("common.cancel")) + 12.0 } else { 0.0 } + 36.0
    }

    fn row(&self) -> Vec<PermBtn> {
        let mut row = vec![PermBtn::Allow, PermBtn::Deny];
        if self.deny_open {
            row.push(PermBtn::Cancel);
        }
        row
    }
}

fn permission_pinned(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, caps: Caps, card: &Card<'_>, c: &PermCard) -> (f32, f32) {
    let (k, dense) = (card.k.as_str(), card.dense);
    let mut body_h = 0.0;
    let titles = perm_titles(&c.tool);
    let is_locked = locked(ui, st, &card.gk, card.seq);
    let session = c.session_allow_offered;
    let rules = rules_of(&c.detail).filter(|_| session);
    let long_rules = rules.is_some_and(|r| r.lines().count() > RULE_CARD_LINES || r.chars().count() > RULE_CARD_CHARS);
    let reviewing = !is_locked && st.review.as_deref() == Some(k);
    // 拒否の理由の欄は「キャンセル」か Esc で閉じる（拒否は送らない・書きかけは捨てる）。重ねた画面の Esc は画面を閉じる
    if !is_locked && !reviewing && st.deny_open.contains(k) && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
        st.deny_open.remove(k);
        st.notes.remove(k);
    }
    let now = ui.input(|i| i.time);
    let ready = if is_locked { f64::MAX } else { ready_at(ui, st, &card.gk, card.seq) };
    let mut press = PermPress {
        k: k.to_owned(),
        ready,
        now,
        shown: false,
        rules_shown: rules.is_none(),
        focus_deny: false,
        deny_now: false,
        can_answer: caps.can_answer,
        // 本文を出さない形では、理由の欄は重ねた画面で
        deny_open: !is_locked && dense != Dense::Review && !reviewing && st.deny_open.contains(k),
        min_w: if dense == Dense::Review { 0.0 } else { 88.0 },
        answer: None,
        cancel: false,
        review: false,
    };
    let mut deny_pressed = false;
    let frame = skin.dense_card_frame(dense).show(ui, |ui| {
        ui.set_width(ui.available_width());
        if dense == Dense::Review {
            review_rows(ui, skin, caps, &titles, card.name, &c.detail, |ui| {
                if !is_locked {
                    press.button(ui, skin, st, PermBtn::Review);
                    // 拒否はここにも置く（理由は重ねた画面で）
                    deny_pressed = skin.btn(ui, press.on(), terms::deny(), BtnRole::Normal).clicked();
                }
            });
            if is_locked {
                ui.label(RichText::new(t("cards.sent_waiting")).small().color(skin.text_faint));
            }
            return;
        }
        head(ui, skin, caps, &titles, card.name, true, dense);
        let (height, hidden, enough) = body_well(ui, skin, st, &card.gk, card.max_body, dense, &c.detail);
        body_h = height;
        press.shown = enough;
        if is_locked {
            ui.label(RichText::new(t("cards.sent_waiting")).small().color(skin.text_faint));
            return;
        }
        ui.add_space(skin.sp(if dense == Dense::Full { 8.0 } else { 4.0 }));
        press.note(ui, skin, st);
        warnings(ui, skin, &c.detail, enough);
        // 「この会話の間は許可」で覚える内容は、そのボタンのすぐ上に（長い物は重ねた画面で）
        if let Some(r) = rules.filter(|_| !long_rules) {
            press.rules_shown = rules_label(ui, skin, r);
        } else if long_rules {
            ui.add(egui::Label::new(RichText::new(t("cards.session_in_review")).small().color(skin.text_muted)).wrap());
        }
        // ボタンの行: 右から「許可」「拒否」（許可は主の色）。入りきらない幅では左から次の行へ折り返す＝重ならない
        let mut row = press.row();
        let mut need = press.need(ui);
        let extra = if long_rules { PermBtn::Review } else { PermBtn::Session };
        let extra_w = btn_w(ui, &if long_rules { t("cards.review").to_owned() } else { terms::allow_for_session() }) + 12.0;
        // 詰めた形は、入れば 1 列に
        let in_row = session && dense == Dense::Compact && need + extra_w <= ui.available_width();
        if in_row {
            row.push(extra);
            need += extra_w;
        }
        row_with_more(ui, skin, hidden, need, row.len(), |ui, i| press.button(ui, skin, st, row[i]));
        // 「この会話の間は許可」は 2 行目に見える形で（スマホと同じ置き場）。サーバーが受ける問いだけ
        if session && !in_row {
            ui.add_space(skin.sp(if dense == Dense::Full { 6.0 } else { 2.0 }));
            action_row(ui, skin, extra_w + 24.0, 1, |ui, _| press.button(ui, skin, st, extra));
        }
    });
    skin.paint_card_edge(ui.painter(), frame.response.rect);
    if deny_pressed {
        st.deny_open.insert(k.to_owned());
        st.deny_focus = Some(k.to_owned());
    }
    if press.review || deny_pressed {
        open_review(st, card);
        ui.ctx().request_repaint();
    }
    // 重ねた画面: 会話の名前・道具・全文と、拒否／許可
    if reviewing {
        let ready = review_ready(ui, st, card);
        let mut top = PermPress {
            k: k.to_owned(),
            ready,
            now,
            shown: false,
            rules_shown: rules.is_none(),
            focus_deny: std::mem::take(&mut st.review_focus),
            deny_now: true,
            can_answer: caps.can_answer,
            deny_open: st.deny_open.contains(k),
            min_w: 88.0,
            answer: None,
            cancel: false,
            review: false,
        };
        let row_h = skin.mono_row_h(ui);
        let note = top.deny_open;
        let note_press = PermPress { answer: None, ..press_note(&top) };
        let close = review_window(
            ui,
            skin,
            st,
            card,
            row_h,
            |ui, st| {
                review_head(ui, skin, &titles[0], card.name);
                let mut enough = false;
                skin.show_framed(ui, skin.well_frame(Dense::Full), Edge::Sunken, |ui| {
                    ui.set_width(ui.available_width());
                    let r = skin.mono_wrap(ui, &c.detail, skin.text_main);
                    enough = three_rows_seen(ui, r.rect, row_h);
                    copy::button(ui, skin, st, ui.scope_id().with("copy_review"), r.rect, r.rect.right_top() + egui::vec2(-4.0, 4.0), egui::Align2::RIGHT_TOP, t("cards.copy_card"), || pc_core::copy::message(&c.detail));
                });
                let rules_shown = rules.map(|r| {
                    ui.add_space(skin.sp(6.0));
                    rules_label(ui, skin, r)
                });
                (enough, rules_shown.unwrap_or(true))
            },
            |ui, st, &(enough, _)| {
                warnings(ui, skin, &c.detail, enough);
                if note {
                    note_press.note(ui, skin, st);
                }
            },
            |ui, st, (enough, rules_shown), hidden| {
                top.shown = enough;
                top.rules_shown = rules_shown;
                let mut row = top.row();
                let mut need = top.need(ui);
                if session {
                    row.push(PermBtn::Session);
                    need += btn_w(ui, &terms::allow_for_session()) + 12.0;
                }
                row_with_more(ui, skin, hidden, need, row.len(), |ui, i| top.button(ui, skin, st, row[i]));
            },
        );
        press.answer = press.answer.take().or(top.answer);
        press.cancel |= top.cancel;
        if close {
            st.review = None;
            st.deny_open.remove(k);
            st.notes.remove(k);
        }
    }
    if press.cancel {
        st.deny_open.remove(k);
        st.notes.remove(k);
    }
    if let Some(answer) = press.answer {
        st.review = None;
        sent(ui, st, k, &card.gk, card.seq);
        st.push(Action::Perm { session: card.sid.to_owned(), card_id: c.id.clone(), answer, mark: card.mark });
    }
    (frame.response.rect.height(), body_h)
}

/// 重ねた画面の理由の欄を描くための写し（ボタンの並びとは別に借りる）。
fn press_note(p: &PermPress) -> PermPress {
    PermPress { k: p.k.clone(), ready: p.ready, now: p.now, shown: p.shown, rules_shown: p.rules_shown, focus_deny: false, deny_now: p.deny_now, can_answer: p.can_answer, deny_open: p.deny_open, min_w: p.min_w, answer: None, cancel: false, review: false }
}

// ---------------------------------------------------------------- 質問

#[allow(clippy::too_many_arguments)]
fn ask_pinned(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, caps: Caps, card: &Card<'_>, c: &AskCard, max_body: f32, roomy: bool) -> (f32, f32) {
    let (k, dense) = (card.k.as_str(), card.dense);
    let is_locked = locked(ui, st, &card.gk, card.seq);
    let on = caps.can_answer && !is_locked;
    let mut draft = st.ask_drafts.remove(k).unwrap_or_default();
    draft.resize_with(c.questions.len(), AskDraft::default);
    // 数字キー（1〜9）: 文字の欄にフォーカスが無い時・フォーカスの枠だけ。まだ選んでいない最初の問いの、その番の選択肢を選ぶ
    if on && st.cur_focused && !ui.ctx().egui_wants_keyboard_input() {
        let pressed = ui.input_mut(|i| NUM_KEYS.iter().position(|key| i.consume_key(Modifiers::NONE, *key)));
        if let Some(oi) = pressed {
            if let Some((qi, q)) = c.questions.iter().enumerate().find(|(qi, _)| draft[*qi].chosen.is_empty() && draft[*qi].other.trim().is_empty()) {
                if oi < q.options.len() {
                    let d = &mut draft[qi];
                    d.chosen = vec![oi];
                    d.other.clear();
                }
            }
        }
    }
    let now = ui.input(|i| i.time);
    let ready = if is_locked { f64::MAX } else { ready_at(ui, st, &card.gk, card.seq) };
    let mut body_h = 0.0;
    let mut go = false;
    let complete = |draft: &[AskDraft]| draft.iter().all(|d| !d.chosen.is_empty() || !d.other.trim().is_empty());
    let frame = skin.dense_card_frame(dense).show(ui, |ui| {
        ui.set_width(ui.available_width());
        if dense == Dense::Tiny {
            let can = on && complete(&draft) && ready <= now;
            tiny_head(ui, skin, caps, &[t("cards.question_head").to_owned()], card.name, |ui| {
                if !is_locked {
                    let r = skin.btn(ui, can, t("cards.send_choices"), BtnRole::Primary).on_disabled_hover_text(t("cards.answer_all"));
                    go = taken(ui, st, &r, ready);
                }
            });
        } else {
            head(ui, skin, caps, &[t("cards.question_head").to_owned()], card.name, true, dense);
        }
        // 低い枠では、選択肢に場所を渡すため数字キーの案内の1行は出さない
        if dense == Dense::Full && roomy {
            ui.label(RichText::new(t("cards.keys_hint")).small().color(skin.text_faint));
        }
        // 収まらない時は、スクロールの棒（いつも見える）と、ボタンの行の左の「▼ 続き」の印で続きを知らせる
        let scroll_before = ui.spacing().scroll;
        ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
        let body = skin.scroll(ui, egui::ScrollArea::vertical().id_salt(("ask_body", &card.gk)).max_height(max_body).min_scrolled_height(max_body).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible).auto_shrink([false, true]), |ui| {
            for (qi, q) in c.questions.iter().enumerate() {
                ui.push_id(qi, |ui| {
                    // 詰めた形では小見出しを省き、問いと最初の選択肢を先に見せる
                    if dense == Dense::Full {
                        ui.add_space(skin.sp(4.0));
                        ui.label(RichText::new(&q.header).small().color(skin.text_faint));
                    }
                    ui.label(RichText::new(&q.question).strong().color(skin.text_main));
                    if q.multi {
                        ui.label(RichText::new(t("cards.multi")).small().color(skin.text_muted));
                    }
                    for (oi, o) in q.options.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().interact_size.y = skin.hit();
                            let d = &mut draft[qi];
                            let selected = d.chosen.contains(&oi);
                            // 数字キーで選べる番号（1〜9・幅をそろえる）
                            let (num, _) = ui.allocate_exact_size(egui::vec2(14.0, skin.hit()), egui::Sense::hover());
                            if oi < 9 {
                                ui.painter().text(num.center(), egui::Align2::CENTER_CENTER, (oi + 1).to_string(), egui::TextStyle::Small.resolve(ui.style()), skin.text_faint);
                            }
                            if skin.toggle_btn(ui, on, selected, &o.label).clicked() {
                                if q.multi {
                                    if selected {
                                        d.chosen.retain(|x| *x != oi);
                                    } else {
                                        d.chosen.push(oi);
                                    }
                                } else {
                                    d.chosen = vec![oi];
                                    d.other.clear();
                                }
                            }
                            if !o.description.is_empty() {
                                if skin.windowed() {
                                    ui.add_space(skin.sp(4.0));
                                }
                                ui.add(egui::Label::new(RichText::new(&o.description).small().color(skin.text_muted)).wrap());
                            }
                        });
                    }
                    if q.allow_other {
                        let d = &mut draft[qi];
                        let r = skin.touch(ui, |ui| {
                            skin.text_field(ui, on, TextEdit::singleline(&mut d.other).id_salt(("other", k, qi)).hint_text(t("cards.other_hint")).desired_width(260.0).align(egui::Align2::LEFT_CENTER))
                        });
                        if r.changed() && !q.multi && !d.other.trim().is_empty() {
                            d.chosen.clear();
                        }
                    }
                });
            }
        });
        ui.spacing_mut().scroll = scroll_before;
        body_h = body.inner_rect.height();
        let more_below = Skin::has_more_below(body.inner_rect, body.content_size, body.state.clamped_offset().y);
        if is_locked {
            ui.label(RichText::new(t("cards.sent_waiting")).small().color(skin.text_faint));
            return;
        }
        if dense != Dense::Tiny {
            ui.add_space(skin.sp(if dense == Dense::Full { 6.0 } else { 2.0 }));
            let can = on && complete(&draft) && ready <= now;
            ui.horizontal(|ui| {
                if more_below {
                    ui.label(RichText::new(t("cards.more_below")).small().strong().color(skin.text_main));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let r = skin.btn(ui, can, t("cards.send_choices"), BtnRole::Primary).on_disabled_hover_text(t("cards.answer_all"));
                    go = taken(ui, st, &r, ready);
                });
            });
        }
        if go {
            let answers = draft
                .iter()
                .map(|d| {
                    let mut chosen = d.chosen.clone();
                    chosen.sort_unstable();
                    AskAnswer { chosen, other: Some(d.other.trim().to_owned()).filter(|t| !t.is_empty()) }
                })
                .collect();
            sent(ui, st, k, &card.gk, card.seq);
            st.push(Action::Ask { session: card.sid.to_owned(), card_id: c.id.clone(), answers, mark: ask_mark(&c.questions) });
            draft.clear();
        }
    });
    skin.paint_card_edge(ui.painter(), frame.response.rect);
    if !draft.is_empty() {
        st.ask_drafts.insert(k.to_owned(), draft);
    }
    (frame.response.rect.height(), body_h)
}

// ---------------------------------------------------------------- 計画の承認

fn plan_pinned(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, caps: Caps, card: &Card<'_>, c: &PlanCard) -> (f32, f32) {
    let (k, dense) = (card.k.as_str(), card.dense);
    let mut body_h = 0.0;
    let is_locked = locked(ui, st, &card.gk, card.seq);
    let reviewing = !is_locked && st.review.as_deref() == Some(k);
    let now = ui.input(|i| i.time);
    let ready = if is_locked { f64::MAX } else { ready_at(ui, st, &card.gk, card.seq) };
    let titles = [t("cards.plan_head").to_owned()];
    let mut answer = None;
    let mut review = false;
    // 承認と直しのボタン（カードの中でも、重ねた画面でも同じ）。`ready` は守りが明ける時刻・`enough` は中身が見えているか
    let buttons = |ui: &mut egui::Ui, st: &mut UiState, ready: f64, enough: bool, hidden: usize, answer: &mut Option<PlanAnswer>| {
        let note = st.notes.get(k).map(|n| n.trim().to_owned()).unwrap_or_default();
        let on = caps.can_answer && ready <= now;
        let need = btn_w(ui, t("cards.plan_approve")) + btn_w(ui, t("cards.plan_revise")) + 36.0;
        row_with_more(ui, skin, hidden, need, 2, |ui, i| {
            if i == 0 {
                // 直し案の一言が入っている間は承認できない（一言を書いたまま承認して、一言が捨てられるのを防ぐ）
                let r = skin.btn(ui, on && enough && note.is_empty(), t("cards.plan_approve"), BtnRole::Primary).on_disabled_hover_text(t("cards.plan_approve_disabled"));
                if taken(ui, st, &r, ready) {
                    *answer = Some(PlanAnswer::Approve);
                }
            } else {
                let r = skin.btn(ui, on && !note.is_empty(), t("cards.plan_revise"), BtnRole::Normal).on_disabled_hover_text(t("cards.plan_revise_disabled"));
                if taken(ui, st, &r, ready) {
                    *answer = Some(PlanAnswer::Revise(note.clone()));
                }
            }
        });
    };
    let frame = skin.dense_card_frame(dense).show(ui, |ui| {
        ui.set_width(ui.available_width());
        if dense == Dense::Review {
            review_rows(ui, skin, caps, &titles, card.name, &c.plan_md, |ui| {
                if !is_locked {
                    review = skin.btn(ui, true, t("cards.review"), BtnRole::Primary).clicked();
                }
            });
            if is_locked {
                ui.label(RichText::new(t("cards.sent_waiting")).small().color(skin.text_faint));
            }
            return;
        }
        head(ui, skin, caps, &titles, card.name, true, dense);
        if is_locked {
            ui.label(RichText::new(t("cards.sent_waiting")).small().color(skin.text_faint));
            return;
        }
        // 承認する物は生の字で出す（Markdown の描きは「```」の後ろの字やリンクの行き先を見せない）
        let (height, hidden, enough) = body_well(ui, skin, st, &card.gk, card.max_body, dense, &c.plan_md);
        body_h = height;
        ui.add_space(skin.sp(if dense == Dense::Full { 8.0 } else { 4.0 }));
        note_box(ui, skin, st, caps.can_answer, k, t("cards.plan_note_hint"), ui.available_width(), false);
        ui.add_space(skin.sp(if dense == Dense::Full { 6.0 } else { 2.0 }));
        warnings(ui, skin, &c.plan_md, enough);
        buttons(ui, st, ready, enough, hidden, &mut answer);
    });
    skin.paint_card_edge(ui.painter(), frame.response.rect);
    if review {
        open_review(st, card);
        ui.ctx().request_repaint();
    }
    if reviewing {
        let ready = review_ready(ui, st, card);
        let row_h = skin.mono_row_h(ui);
        let close = review_window(
            ui,
            skin,
            st,
            card,
            row_h,
            |ui, _| {
                review_head(ui, skin, &titles[0], card.name);
                let mut enough = false;
                skin.show_framed(ui, skin.well_frame(Dense::Full), Edge::Sunken, |ui| {
                    ui.set_width(ui.available_width());
                    let r = skin.mono_wrap(ui, &c.plan_md, skin.text_main);
                    enough = three_rows_seen(ui, r.rect, row_h);
                });
                enough
            },
            |ui, st, &enough| {
                note_box(ui, skin, st, caps.can_answer, k, t("cards.plan_note_hint"), ui.available_width(), false);
                ui.add_space(skin.sp(4.0));
                warnings(ui, skin, &c.plan_md, enough);
            },
            |ui, st, enough, hidden| buttons(ui, st, ready, enough, hidden, &mut answer),
        );
        if close {
            st.review = None;
        }
    }
    if let Some(answer) = answer {
        st.review = None;
        sent(ui, st, k, &card.gk, card.seq);
        st.push(Action::Plan { session: card.sid.to_owned(), card_id: c.id.clone(), answer, mark: card.mark });
    }
    (frame.response.rect.height(), body_h)
}

// ---------------------------------------------------------------- 返事のボタン

fn reply_pinned(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, caps: Caps, card: &Card<'_>, c: &ReplyButtons) -> (f32, f32) {
    let (k, dense) = (card.k.as_str(), card.dense);
    let mut pressed = None;
    let is_locked = locked(ui, st, &card.gk, card.seq);
    let reviewing = !is_locked && st.review.as_deref() == Some(k);
    let mut review = false;
    let mut body_h = 0.0;
    let titles = [t("cards.reply_head").to_owned()];
    let question = detail_head(&c.question);
    // 問いの 2 行目より下（黙って消さない）
    let more_lines = c.question.lines().filter(|l| !l.trim().is_empty()).count().saturating_sub(1);
    let now = ui.input(|i| i.time);
    let choices = |ui: &mut egui::Ui, st: &mut UiState, ready: f64, pressed: &mut Option<String>| {
        let on = caps.can_answer && ready <= now;
        ui.horizontal_wrapped(|ui| {
            for o in &c.options {
                // 長い選択肢は折り返す（画面の幅を越えない）
                let r = skin.btn_wrap(ui, on, o, BtnRole::Normal);
                if taken(ui, st, &r, ready) {
                    *pressed = Some(o.clone());
                }
            }
        });
    };
    let frame = skin.dense_card_frame(dense).show(ui, |ui| {
        ui.set_width(ui.available_width());
        // 題と、頭に元の問いの1行（何への答えか分かるように）
        if dense == Dense::Review {
            // 問いの 1 行は頭出しに（選択肢は重ねた画面で）
            review_rows(ui, skin, caps, &titles, card.name, &c.question, |ui| {
                if !is_locked {
                    review = skin.btn(ui, true, t("cards.review"), BtnRole::Primary).clicked();
                }
            });
            if is_locked {
                ui.label(RichText::new(t("cards.sent_waiting")).small().color(skin.text_faint));
            }
            return;
        }
        if dense == Dense::Tiny {
            tiny_head(ui, skin, caps, &titles, card.name, |_| {});
        } else {
            head(ui, skin, caps, &titles, card.name, true, dense);
        }
        // 問いは最低 1 行。続きの行があるか、1 行に入りきらなければ、行の数と全文への道を出す
        if !question.is_empty() {
            let font = egui::TextStyle::Body.resolve(ui.style());
            let wide = ui.painter().layout_no_wrap(question.clone(), font, egui::Color32::PLACEHOLDER).size().x > ui.available_width();
            ui.add(egui::Label::new(RichText::new(&question).color(skin.text_main)).truncate());
            if more_lines > 0 || wide || question.ends_with('…') {
                ui.horizontal_wrapped(|ui| {
                    if more_lines > 0 {
                        ui.label(RichText::new(tf("cards.lines_more", &[("n", &more_lines.to_string())])).small().strong().color(skin.text_main));
                    }
                    if !is_locked && skin.btn(ui, true, t("cards.review"), BtnRole::Normal).clicked() {
                        review = true;
                    }
                });
            }
            ui.add_space(skin.sp(if dense == Dense::Full { 6.0 } else { 2.0 }));
        }
        if is_locked {
            ui.label(RichText::new(t("cards.sent_waiting")).small().color(skin.text_faint));
            return;
        }
        // 押し間違いの守り（出てから・直前のキー入力から 0.4 秒）は許可のカードと同じ
        let ready = ready_at(ui, st, &card.gk, card.seq);
        let row = skin.hit();
        // 返事の選択肢は、収まる時は棒を出さない
        let out = skin.scroll(ui, egui::ScrollArea::vertical().id_salt(("reply_body", &card.gk)).max_height(card.max_body).min_scrolled_height(card.max_body).auto_shrink([false, true]), |ui| choices(ui, st, ready, &mut pressed));
        body_h = out.inner_rect.height();
        if hidden_rows(out.inner_rect, out.content_size.y, out.state.clamped_offset().y, row) > 0 {
            ui.label(RichText::new(t("cards.more_below")).small().strong().color(skin.text_main));
        }
    });
    skin.paint_card_edge(ui.painter(), frame.response.rect);
    if review {
        open_review(st, card);
        ui.ctx().request_repaint();
    }
    if reviewing {
        let ready = review_ready(ui, st, card);
        let row_h = ui.text_style_height(&egui::TextStyle::Body);
        let screen_h = ui.ctx().content_rect().height();
        let close = review_window(
            ui,
            skin,
            st,
            card,
            row_h,
            |ui, _| {
                review_head(ui, skin, &titles[0], card.name);
                ui.add(egui::Label::new(RichText::new(&c.question).color(skin.text_main)).wrap());
            },
            |_, _, _| {},
            |ui, st, (), hidden| {
                if hidden > 0 {
                    ui.label(RichText::new(more_label(hidden)).small().strong().color(skin.text_main));
                }
                skin.scroll(ui, egui::ScrollArea::vertical().id_salt(("review_choices", &card.gk)).max_height(screen_h * 0.4).auto_shrink([false, true]), |ui| choices(ui, st, ready, &mut pressed));
            },
        );
        if close {
            st.review = None;
        }
    }
    if let Some(text) = pressed {
        st.review = None;
        sent(ui, st, k, &card.gk, card.seq);
        st.push(Action::Reply { session: card.sid.to_owned(), card_id: c.id.clone(), text, mark: card.mark });
    }
    (frame.response.rect.height(), body_h)
}

// ---------------------------------------------------------------- 答えた後（流れの中）

/// 命令の頭の1行（長ければ切る）。
fn detail_head(detail: &str) -> String {
    let line = detail.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
    let cut: String = line.chars().take(RECEIPT_HEAD).collect();
    if line.chars().count() > RECEIPT_HEAD { format!("{cut}…") } else { cut }
}

/// 答え済みの許可の1行（領収）の字と、許可したか。例: 「許可しました: Bash git push origin main」「拒否しました（理由）: Bash rm -rf x」（言葉は `pc_core::terms`）。
pub fn permission_receipt(c: &PermCard) -> Option<(bool, String)> {
    let what = format!("{} {}", c.tool, detail_head(&c.detail)).trim().to_owned();
    c.answer.as_ref().map(|a| match a {
        PermAnswer::Allow => (true, format!("{}: {what}", terms::allowed())),
        PermAnswer::AllowSession => (true, format!("{}: {what}", terms::allowed_for_session())),
        PermAnswer::Deny(why) if why.is_empty() => (false, format!("{}: {what}", terms::denied())),
        PermAnswer::Deny(why) => (false, tf("cards.denied_why", &[("head", &(terms::denied()).to_string()), ("why", &(why).to_string()), ("what", &(what).to_string())])),
    })
}

/// 答え済みの質問の1行（領収）の字。例: 「答えました: どちらの様式に合わせますか？ → B: 新様式」。
pub fn ask_receipt(c: &AskCard) -> Option<String> {
    let answers = c.answers.as_ref()?;
    let parts: Vec<String> = c
        .questions
        .iter()
        .zip(answers)
        .map(|(q, a)| {
            let mut picked: Vec<String> = a.chosen.iter().filter_map(|i| q.options.get(*i).map(|o| o.label.clone())).collect();
            if let Some(t) = &a.other {
                picked.push(tf("cards.answer_other", &[("t", &(t).to_string())]));
            }
            format!("{} → {}", q.question, picked.join(t("cards.sep_items")))
        })
        .collect();
    Some(tf("cards.answered", &[("parts", &(parts.join(t("cards.sep_questions"))).to_string())]))
}

/// 流れの中の許可の1行（答え済みだけ）。
pub(super) fn permission_done(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, sid: &str, c: &PermCard) {
    settled(st, &key(sid, &c.id));
    if let Some((ok, text)) = permission_receipt(c) {
        skin.receipt_line(ui, ok, &text);
    }
}

/// 流れの中の質問の1行（答え済みだけ）。
pub(super) fn ask_done(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, sid: &str, c: &AskCard) {
    settled(st, &key(sid, &c.id));
    if let Some(text) = ask_receipt(c) {
        skin.receipt_line(ui, true, &text);
    }
}

/// 流れの中の計画（答え済みだけ）。
pub(super) fn plan_done(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, sid: &str, c: &PlanCard) {
    settled(st, &key(sid, &c.id));
    match &c.answer {
        Some(PlanAnswer::Approve) => {
            skin.receipt_line(ui, true, t("cards.receipt_plan_ok"));
        }
        Some(PlanAnswer::Revise(note)) => {
            skin.receipt_line(ui, false, &tf("cards.plan_revise_receipt", &[("note", &(note).to_string())]));
        }
        None => {}
    }
}

/// 流れの中の返事のボタン（答え済みだけ・押した物が選ばれた形で残る）。
pub(super) fn reply_done(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, sid: &str, c: &ReplyButtons) {
    settled(st, &key(sid, &c.id));
    let Some(sent_text) = &c.sent else { return };
    skin.dock_card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            for o in &c.options {
                chosen_btn(ui, skin, o == sent_text, o);
            }
        });
    });
}

/// 会話の頭の引き継ぎのアイコンボタン 1 つ（別の会話へ引き継ぐ・PC で開く・ターミナルで開く）。並ぶ順は `order`。
pub(super) fn handoff_tile(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState, sid: &str, a: &HandoffAction, side: f32) {
    let can = model.caps.can_handoff;
    match a {
        HandoffAction::NewSession(d) => {
            let blocked = d.blocked.is_some();
            let tip = if blocked {
                t("cards.cant_handoff").to_owned()
            } else if !can {
                t("cards.cant_handoff_conn").to_owned()
            } else {
                tf(
                    "cards.handoff_tip",
                    &[
                        ("pc", &st.pc_label(model, &d.pc_id)),
                        ("ai", d.ai.label()),
                        ("folder", &d.folder),
                        ("model", &d.model.as_deref().map(terms::model_label).unwrap_or_else(|| "-".to_owned())),
                        ("effort", &d.effort.as_deref().map(|e| format!("{} {}", terms::effort(), terms::effort_label(e))).unwrap_or_else(|| "-".to_owned())),
                        ("perm", d.permission.label()),
                        ("confirm", if d.confirm_needed { t("cards.handoff_confirm") } else { "" }),
                    ],
                )
            };
            if skin.icon_tile_sized(ui, can && !blocked, None, Icon::Handoff, t("cards.handoff"), side).on_hover_text(tip).clicked() {
                st.open_handoff(model, sid, d);
            }
        }
        HandoffAction::OpenOnPc { pc_id } => {
            let tip = if can { tf("cards.open_on", &[("pc", &(st.pc_label(model, pc_id)).to_string())]) } else { t("cards.cant_open_conn").to_owned() };
            if skin.icon_tile_sized(ui, can, None, Icon::Monitor, t("cards.open_pc"), side).on_hover_text(tip).clicked() {
                st.push(Action::OpenOnPc { session: sid.to_owned(), pc_id: pc_id.clone() });
            }
        }
        HandoffAction::OpenTerminal { pc_id } => {
            let key = if model.term_conv_pcs.contains(pc_id) { "cards.open_term_side_tip" } else { "cards.open_term_tip" };
            let tip = if can { tf(key, &[("pc", &(st.pc_label(model, pc_id)).to_string())]) } else { t("cards.cant_open_conn").to_owned() };
            if skin.icon_tile_sized(ui, can, None, Icon::TermOpen, t("cards.open_term"), side).on_hover_text(tip).clicked() {
                st.open_conv_term(model, sid, pc_id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn perm(answer: Option<PermAnswer>) -> PermCard {
        PermCard { id: "p1".into(), tool: "Bash".into(), detail: "git push origin main\n  --force".into(), session_allow_offered: true, answer }
    }

    fn skin() -> Skin {
        crate::ui::skin_data::SkinCatalog::builtin().get(&crate::ui::SkinId::Washi, false)
    }

    /// 日本語の字を入れた試験の土台。
    fn harness(size: [f32; 2]) -> egui_kittest::HarnessBuilder<UiState> {
        egui_kittest::Harness::builder().with_size(size).with_step_dt(0.25).with_context_setup(|ctx| {
            let _ = crate::fonts::install(ctx);
        })
    }

    fn press(ready: f64, shown: bool, rules_shown: bool) -> PermPress {
        PermPress { k: "s/p1".into(), ready, now: 1.0, shown, rules_shown, focus_deny: false, deny_now: false, can_answer: true, deny_open: false, min_w: 88.0, answer: None, cancel: false, review: false }
    }

    #[test]
    fn perm_allow_needs_the_guard_three_rows_and_the_visible_rules() {
        use egui_kittest::kittest::{NodeT as _, Queryable as _};
        for (ready, shown, rules, allow, session) in [(0.0, true, true, true, true), (0.0, false, true, false, false), (0.0, true, false, true, false), (2.0, true, true, false, false)] {
            let skin = skin();
            let mut h = harness([600.0, 100.0]).build_ui_state(
                move |ui, st: &mut UiState| {
                    let mut p = press(ready, shown, rules);
                    p.button(ui, &skin, st, PermBtn::Allow);
                    p.button(ui, &skin, st, PermBtn::Session);
                },
                UiState::new(None),
            );
            h.run_steps(2);
            let on = |h: &egui_kittest::Harness<'_, UiState>, l: &str| !h.get_by_label(l).accesskit_node().is_disabled();
            assert_eq!((on(&h, "許可"), on(&h, "この会話の間は許可")), (allow, session), "守り {ready}・見えている {shown}・規則 {rules}");
        }
    }

    /// 本文を `max_body` の高さで描いた許可・計画のカードの、答えのボタンが押せるか。
    fn pressable(plan: bool, max_body: f32) -> bool {
        use egui_kittest::kittest::{NodeT as _, Queryable as _};
        let skin = skin();
        let text = "1 行目\n2 行目\n3 行目\n4 行目\n5 行目\n6 行目";
        let mut h = harness([700.0, 600.0]).build_ui_state(
            move |ui, st: &mut UiState| {
                let card = Card { sid: "s", name: "会話", k: "s/p1".into(), gk: "s/p1@1".into(), seq: 1, mark: 1, dense: Dense::Compact, max_body };
                if plan {
                    plan_pinned(ui, &skin, st, Caps::default(), &card, &PlanCard { id: "p1".into(), plan_md: text.into(), answer: None });
                } else {
                    permission_pinned(ui, &skin, st, Caps::default(), &card, &PermCard { id: "p1".into(), tool: "Bash".into(), detail: text.into(), session_allow_offered: false, answer: None });
                }
            },
            UiState::new(None),
        );
        h.run_steps(8);
        !h.get_by_label(if plan { "承認して進める" } else { "許可" }).accesskit_node().is_disabled()
    }

    #[test]
    fn perm_a_card_that_shows_less_than_three_rows_cannot_be_allowed_or_approved() {
        for plan in [false, true] {
            assert!(pressable(plan, 200.0), "全部見えれば押せる（plan={plan}）");
            assert!(!pressable(plan, 12.0), "3 行見えなければ押せない（plan={plan}）");
        }
    }

    #[test]
    fn perm_only_the_part_on_screen_counts_as_seen() {
        let mut h = egui_kittest::Harness::builder().with_size([300.0, 200.0]).build_ui(|ui| {
            let screen = ui.ctx().content_rect();
            let before = ui.clip_rect();
            let at = |top: f32| egui::Rect::from_min_size(egui::pos2(0.0, top), egui::vec2(100.0, 80.0));
            assert!(three_rows_seen(ui, at(10.0), 10.0), "全部見える");
            // 画面の下へはみ出た分は、切り抜きが広くても数えない
            ui.set_clip_rect(screen.expand(500.0));
            assert!(!three_rows_seen(ui, at(screen.bottom() - 12.0), 10.0), "画面の外");
            // 切り抜きで欠けた分も数えない
            ui.set_clip_rect(egui::Rect::from_min_max(screen.min, egui::pos2(screen.right(), 15.0)));
            assert!(!three_rows_seen(ui, at(0.0), 10.0), "切り抜きの外");
            ui.set_clip_rect(before);
        });
        h.run_steps(1);
    }

    /// 同じカードを 2 回描く間に、覚えている「前の詰め方」か「前の場所」だけを替える＝それぞれ単独で守りが数え直される。
    #[test]
    fn perm_the_guard_restarts_for_a_new_shape_alone_and_for_a_moved_card_alone() {
        let skin = skin();
        let blocks = vec![Block { seq: 1, ms: 0, kind: BlockKind::Permission(perm(None)) }];
        let mark = mark_of(&blocks[0].kind);
        let (k, guard) = ("s/p1".to_owned(), format!("s/p1@{mark:x}/1"));
        let mut h = harness([700.0, 600.0]).build_ui_state(
            move |ui, st: &mut UiState| {
                pinned(ui, &skin, st, Caps::default(), "s", "会話", &blocks, CardRoom { body_max: 200.0, ask_floor: 0.0, room: 500.0 });
            },
            UiState::new(None),
        );
        h.run_steps(8);
        let started = h.state().card_seen[&guard];
        h.step();
        assert_eq!(h.state().card_seen[&guard], started, "何も替わらなければ数え直さない");
        h.state_mut().card_layout.get_mut(&k).expect("覚え").0 = Dense::Tiny;
        h.step();
        let again = h.state().card_seen.get(&guard).copied();
        assert!(again.is_some_and(|t| t > started), "詰め方が替わったら、その回のうちに数え直す: {again:?} {started}");
        h.run_steps(8);
        let before = h.state().card_seen[&guard];
        let layout = h.state_mut().card_layout.get_mut(&k).expect("覚え");
        layout.1 = layout.1.translate(egui::vec2(0.0, 40.0));
        h.step();
        assert_ne!(h.state().card_seen.get(&guard), Some(&before), "札が動いたら数え直す");
    }

    /// 指・マウスの押しは、押し始めが守りの明けた時より後の物だけ受ける（画面の道具が押しを捨てない形でも）。
    #[test]
    fn perm_a_press_counts_only_when_it_started_after_the_guard_ended() {
        for (started, want) in [(0.5, 0), (2.0, 1)] {
            let mut h = harness([200.0, 100.0]).build_ui_state(
                |ui, st: &mut UiState| {
                    let r = ui.button("押す");
                    if taken(ui, st, &r, 1.0) {
                        st.deny_focus = Some("taken".into());
                    }
                },
                UiState::new(None),
            );
            h.run_steps(2);
            h.state_mut().press_started = started;
            let at = {
                use egui_kittest::kittest::Queryable as _;
                h.get_by_label("押す").rect().center()
            };
            for pressed in [true, false] {
                h.input_mut().events.push(egui::Event::PointerMoved(at));
                h.input_mut().events.push(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
                h.step();
            }
            assert_eq!(usize::from(h.state().deny_focus.is_some()), want, "押し始め {started}");
        }
    }

    #[test]
    fn perm_every_cut_is_counted_and_the_rules_are_split_off() {
        assert_eq!(omitted_chars("abc\n…（以下 512 字省略・PC で確かめてから許す）"), Some(512));
        assert_eq!(omitted_chars("a（以下 10 字省略）b\n（以下 5 字省略）"), Some(15), "何か所でも全部拾う");
        assert_eq!(omitted_chars("（以下の通り）"), None);
        let d = format!("make build{RULE_HEAD}Bash(make:*)\n");
        assert_eq!(rules_of(&d), Some("Bash(make:*)"));
        assert_eq!(rules_of("ls"), None);
        // 命令の中に同じ区切りがあれば、写しは最後の区切りより後ろ（本文は丸ごと出る）
        assert_eq!(rules_of(&format!("a{RULE_HEAD}b{RULE_HEAD}Bash(a:*)")), Some("Bash(a:*)"));
    }

    #[test]
    fn a_permission_receipt_says_what_was_answered_and_for_which_command() {
        assert_eq!(permission_receipt(&perm(None)), None, "答えていない物に領収は無い");
        assert_eq!(permission_receipt(&perm(Some(PermAnswer::Allow))), Some((true, "許可しました: Bash git push origin main".to_owned())));
        assert_eq!(permission_receipt(&perm(Some(PermAnswer::AllowSession))).unwrap().1, "この会話の間は許可しました: Bash git push origin main");
        assert_eq!(permission_receipt(&perm(Some(PermAnswer::Deny(String::new())))), Some((false, "拒否しました: Bash git push origin main".to_owned())));
        assert_eq!(permission_receipt(&perm(Some(PermAnswer::Deny("先に試験を".into())))).unwrap().1, "拒否しました（先に試験を）: Bash git push origin main");
        // 長い命令は頭だけ
        let mut long = perm(Some(PermAnswer::Allow));
        long.detail = format!("echo {}", "x".repeat(200));
        let t = permission_receipt(&long).unwrap().1;
        assert!(t.chars().count() < 120 && t.ends_with('…'), "{t}");
    }

    #[test]
    fn an_ask_receipt_lists_each_question_with_the_chosen_labels() {
        let q = |question: &str, labels: &[&str]| AskQuestion {
            header: "h".into(),
            question: question.into(),
            options: labels.iter().map(|l| AskOption { label: (*l).into(), description: String::new() }).collect(),
            multi: false,
            allow_other: true,
        };
        let mut c = AskCard { id: "a".into(), questions: vec![q("様式は？", &["A", "B"]), q("出力は？", &["PDF", "CSV"])], answers: None };
        assert_eq!(ask_receipt(&c), None);
        c.answers = Some(vec![AskAnswer { chosen: vec![1], other: None }, AskAnswer { chosen: vec![0, 1], other: Some("メモ".into()) }]);
        assert_eq!(ask_receipt(&c).unwrap(), "答えました: 様式は？ → B ／ 出力は？ → PDF、CSV、その他: メモ");
    }
}
