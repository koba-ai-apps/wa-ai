//! 下の入力欄: **1つの箱**（添付のカード・字の欄・下の1行のアイコンと丸い送信）・複数行・日本語入力の守り・送る（Ctrl+Enter か丸い送信ボタン）。
//! 丸い送信ボタンはいつも。作業中は送信の左に別の丸い「止める」（■・控えめな色・
//! 押し間違いの守り 0.4 秒＝許可のカードと同じ）が出る。作業中に送ると断らずに並びへ入れる＝「後で送る」（`Action::SendLater`・送るキーも同じ）。
//! 変換中の断り「変換中（確定するまで送りません）」は箱の下の1行（アイコンの並び）に出す＝出入りで入力欄が上下に動かない。
//! 字の欄は押しただけでは開かず、字が入ったら 1 行で開いて書くほど伸び、最大 `INPUT_MAX_ROWS` 行（その先は欄の中でスクロール）。
//! 書きかけは会話ごとに `UiState::drafts` が覚える（強制終了・再起動でも残るよう、変わってから 250ms 後に `draft_store` が drafts.json へ書く）。押したら `Action` を1つ積むだけ（サーバーへ送るのは core）。
//! 日本語入力の守り（見本 `pc-client/spike-egui`）: 変換中（`ImeEvent::Preedit` の字が空でない間）と、
//! その回に IME の事象があった時は、Ctrl+Enter でも送らない（確定の Enter と送る操作を取り違えない）。
//! 毎フレームの `request_focus` はしない（変換が切れる＝egui #8813）。
//! 送るキーは設定（`UiState::send_key`）: Ctrl+Enter（既定・Enter は改行）か Enter（Shift+Enter で改行）。どちらでも Ctrl+Enter と丸い送信ボタンで送れる。
//!
//! - 欄が空の間は、サーバーが台本で拾った「候補」（`SessionDetail::sug`・最大 4）のチップを欄の上に1列出す。押すと欄に字が入る（送らない・直して送る）。字が入れば引っ込む。
//! - 頭が「/」の間は、サーバーが言う「/」の一覧（`SessionDetail::slash`）を欄の上に出して選べる（↑↓・Tab か Enter で入れる・押しても入る）。

use super::UiState;
use super::attach;
use super::new_session::pick_row;
use pc_core::terms;
use super::skin::{ChipFit, Edge, INPUT_MAX_H, INPUT_MIN_ROWS, Icon, Skin};

/// 開いた字の欄が伸びる上限の行数（その先は欄の中でスクロール）。
const INPUT_MAX_ROWS: usize = 3;
use crate::model::*;
use eframe::egui::text::{CCursorRange, CharIndex};
use eframe::egui::text_edit::TextEditState;
use eframe::egui::{self, Key, Modifiers, RichText, TextBuffer, TextEdit};
// 字数の上限（UTF-16 で 1000）・頭の字の断りは、サーバーへ送る側（bridge）が断る物と同じ物を使う（値を写さない）
use pc_core::proto::{SAY_MAX, clean_text, say_unsafe, utf16_len};
use pc_core::i18n::{t, tf};

/// 残りの字数をこの字数を越えたら出す。
const COUNT_FROM: usize = 900;

/// この回の入力の事象を見て、変換中かどうかを `st.composing` に控える（毎フレーム・`show` の頭で呼ぶ）。
pub(super) fn track_ime(ui: &egui::Ui, st: &mut UiState) {
    let mut any = false;
    let mut composing = st.composing;
    let mut preedit = None;
    ui.input(|i| {
        for ev in &i.events {
            if let egui::Event::Ime(ime) = ev {
                any = true;
                match ime {
                    egui::ImeEvent::Preedit { text, .. } => {
                        composing = !text.is_empty();
                        preedit = Some(composing);
                    }
                    egui::ImeEvent::Commit(_) => {
                        composing = false;
                        preedit = Some(false);
                    }
                    _ => {}
                }
            }
        }
    });
    st.composing = composing;
    st.ime_this_frame = any;
    // 変換中の字がある欄（このウィンドウでフォーカスのある欄）。`composing` は別の欄の描きで落ちる事があるので、欄の id で持つ
    if let Some(on) = preedit {
        st.ime_field = if on { ui.memory(|m| m.focused()) } else { None };
    }
}

/// 戻すのを待っている文を、この欄の字 `buf` の頭へ足す。欄で変換中の間は足さない（egui は変換中の字を字の番号の選びで持つ＝ずれて消える・二重になる）。
/// この欄に打っている最中なら、カーソルは打っていた字の所のまま。何にもフォーカスが無い時だけ、フォーカスの枠の欄へフォーカスを置く（ほかの欄からは奪わない）。
fn take_restore(ui: &egui::Ui, st: &mut UiState, sid: &str, field_id: egui::Id, buf: &mut String) {
    if !st.restores.contains_key(sid) {
        return;
    }
    let focused = ui.memory(|m| m.focused());
    if st.ime_this_frame {
        ui.ctx().request_repaint(); // 確定した次の回で足す
        return;
    }
    if focused == Some(field_id) && st.ime_field == Some(field_id) {
        return;
    }
    let Some(head) = st.restores.remove(sid) else { return };
    let typed = buf.chars().count();
    let kept = !buf.trim().is_empty();
    *buf = super::join_restored(&head, std::mem::take(buf));
    st.restored_at = Some((sid.to_owned(), ui.input(|i| i.time)));
    if let Some(mut state) = egui::text_edit::TextEditState::load(ui.ctx(), field_id) {
        let total = buf.chars().count();
        let range = match state.cursor.char_range() {
            // 打っていた字があれば、足した分だけ後ろへ
            Some(mut r) if kept => {
                let added = total.saturating_sub(typed);
                r.primary = r.primary + added;
                r.secondary = r.secondary + added;
                r
            }
            _ => egui::text::CCursorRange::one(egui::text::CCursor::new(total)),
        };
        state.cursor.set_char_range(Some(range));
        state.store(ui.ctx(), field_id);
    }
    if focused.is_none() && st.cur_focused {
        st.focus_input = Some(sid.to_owned());
    }
}

/// 修飾キーなしの Enter を押した事象を取り出す（取り出した分は欄へ渡らない＝改行が入らない）。
/// Shift・Alt・Ctrl（command）つきは取らない。
fn take_plain_enter(i: &mut egui::InputState) -> bool {
    let mut found = false;
    i.events.retain(|e| match e {
        egui::Event::Key { key: Key::Enter, pressed: true, modifiers, .. } if !modifiers.any() => {
            found = true;
            false
        }
        _ => true,
    });
    found
}

/// 欄の字が「/名前」を打っている途中（頭が `/` で空白がまだ無い）なら、その名前の部分。
pub(super) fn slash_query(buf: &str) -> Option<&str> {
    let q = buf.strip_prefix('/')?;
    (!q.contains(char::is_whitespace)).then_some(q)
}

/// 一覧を打った字で絞る（名前が全部合う物→名前の頭が合う物→名前に含む物→説明・引き金に含む物の順）。
pub(super) fn slash_matches<'a>(items: &'a [SlashEntry], q: &str) -> Vec<&'a SlashEntry> {
    let q = q.to_lowercase();
    let mut scored: Vec<(u8, &SlashEntry)> = items
        .iter()
        .filter_map(|e| {
            let n = e.name.to_lowercase();
            if !q.is_empty() && n == q {
                Some((0, e))
            } else if n.starts_with(&q) {
                Some((1, e))
            } else if n.contains(&q) {
                Some((2, e))
            } else if e.head.to_lowercase().contains(&q) || e.keys.to_lowercase().contains(&q) {
                Some((3, e))
            } else {
                None
            }
        })
        .collect();
    scored.sort_by_key(|(s, _)| *s);
    scored.into_iter().map(|(_, e)| e).take(50).collect()
}

/// サーバーの「/」の一覧に、この文の頭の「/名前」があるか（bridge の `slash_allowed` と同じ照らし）。
fn slash_listed(text: &str, items: Option<&[SlashEntry]>) -> bool {
    let s = text.trim();
    if !s.starts_with('/') || s.chars().any(|c| c != '\n' && (c as u32) < 0x20) {
        return false;
    }
    let name = s[1..].split(char::is_whitespace).next().unwrap_or("");
    items.is_some_and(|v| v.iter().any(|i| i.name == name))
}

/// 送れない形の文（送る前に画面で断る＝断られた後で欄の字が消えない）。
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Bad {
    /// 頭が `@` `!`（全角も）。
    Head(char),
    /// 頭が `/` で、一覧にある名前ではない。
    Slash(String),
    /// 長すぎる（UTF-16 の字数）。
    TooLong(usize),
}

impl Bad {
    /// 欄の下に出す訳（長さは字数の表示が言うので出さない）。
    pub(super) fn reason(&self) -> Option<String> {
        match self {
            Bad::Head(c) => Some(tf("input.bad_head", &[("c", &(c).to_string())])),
            Bad::Slash(name) => Some(tf("input.bad_slash", &[("name", &(name).to_string())])),
            Bad::TooLong(_) => None,
        }
    }
}

/// 欄の字を確かめる（空は別の訳＝ここでは通す）。
pub(super) fn check_text(buf: &str, slash: Option<&[SlashEntry]>) -> Result<(), Bad> {
    let t = clean_text(buf);
    if t.is_empty() {
        return Ok(());
    }
    if say_unsafe(&t) && !slash_listed(&t, slash) {
        let first = t.trim().chars().next().unwrap_or('@');
        return Err(if matches!(first, '/' | '／') {
            Bad::Slash(t.trim()[first.len_utf8()..].split(char::is_whitespace).next().unwrap_or("").to_owned())
        } else {
            Bad::Head(first)
        });
    }
    let n = utf16_len(&t);
    if n > SAY_MAX {
        return Err(Bad::TooLong(n));
    }
    Ok(())
}

/// 候補を「…」で切る時の 1 つの幅の下限（点）。
const SUG_MIN_W: f32 = 190.0;

/// 入力欄の上の候補の列（チップは高さ固定 `SUG_CHIP_H`）。全部が元の長さで 1 段に入ればそのまま、入らなければ 2 段に分けて幅を分ける
/// （「…」・乗せると全文）。それで 1 つが `SUG_MIN_W` を割る狭い枠は段を増やす（横に送って隠さない）。段は `rows_max` まで。押した候補の字を返す。
fn sug_row(ui: &mut egui::Ui, skin: &Skin, sid: &str, items: &[String], ai: bool, rows_max: usize) -> Option<String> {
    let mut picked = None;
    let avail = ui.available_width();
    let gap = skin.sp(8.0);
    let max_w = (avail * 0.7).clamp(skin.sp(160.0), skin.sp(320.0));
    let natural: Vec<f32> = items.iter().map(|t| skin.suggest_chip_width(ui, t, ai).min(max_w)).collect();
    let rows = if natural.iter().sum::<f32>() + gap * items.len().saturating_sub(1) as f32 <= avail {
        1
    } else {
        let per_row = (((avail + gap) / (skin.sp(SUG_MIN_W) + gap)) as usize).clamp(1, items.len().div_ceil(2).max(1));
        items.len().div_ceil(per_row)
    };
    let rows = rows.min(rows_max.max(1));
    let per_row = items.len().div_ceil(rows).max(1);
    for (row, (chunk, widths)) in items.chunks(per_row).zip(natural.chunks(per_row)).enumerate() {
        if row > 0 {
            ui.add_space(skin.sp(4.0));
        }
        // 短い候補は自分の幅のまま、残りを長い候補で分ける
        let mut left = avail - gap * (chunk.len() as f32 - 1.0);
        let mut order: Vec<usize> = (0..chunk.len()).collect();
        order.sort_by(|a, b| widths[*a].total_cmp(&widths[*b]));
        let mut caps = vec![0.0; chunk.len()];
        for (k, &i) in order.iter().enumerate() {
            caps[i] = widths[i].min(left / (order.len() - k) as f32);
            left -= caps[i];
        }
        ui.push_id(("sug_row", sid, row), |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (t, w) in chunk.iter().zip(&caps) {
                    if skin.suggest_chip(ui, true, t, *w, ai).clicked() {
                        picked = Some(t.clone());
                    }
                }
            });
        });
    }
    picked
}

/// 入力欄の右クリックのメニュー（切り取り・コピー・貼り付け・すべて選択）。egui の字の欄には右クリックのメニューが無く、マウスだけでは貼り付けられなかった
/// キーの Ctrl+V・Ctrl+C・Ctrl+X・Ctrl+A は今まで通り欄が受ける。
/// 右クリックを押すと egui は選びを押した所の 1 点へ畳む＝押す前の選びを控えておき、右クリックを押している間は戻す（選んだ字を切り取り・コピーできる）。
/// 貼り付けは OS の貼り付けを頼む（次のコマに `Event::Paste` が来て、フォーカスのある欄が受ける）。
fn edit_menu(ui: &mut egui::Ui, skin: &Skin, r: &egui::Response, buf: &mut String) {
    let ctx = ui.ctx().clone();
    let keep_id = r.id.with("sel_before_right_click");
    let now = TextEditState::load(&ctx, r.id).and_then(|s| s.cursor.char_range());
    if r.hovered() && ui.input(|i| i.pointer.secondary_down()) {
        if let (Some(kept), Some(mut state)) = (ui.data(|d| d.get_temp::<CCursorRange>(keep_id)), TextEditState::load(&ctx, r.id)) {
            state.cursor.set_char_range(Some(kept));
            state.store(&ctx, r.id);
        }
    } else if let (Some(now), false) = (now, r.context_menu_opened()) {
        // メニューを開いている間は控えを替えない（メニューのボタンを押すと欄のフォーカスが外れ、egui が選びを 1 点へ畳む＝切り取り・コピーの対象が消えないように）
        ui.data_mut(|d| d.insert_temp(keep_id, now));
    }
    let id = r.id;
    r.context_menu(|ui| {
        ui.set_min_width(skin.sp(160.0));
        let sel = ui.data(|d| d.get_temp::<CCursorRange>(keep_id)).filter(|c| !c.is_empty() && c.primary.index.max(c.secondary.index) <= CharIndex(buf.chars().count()));
        let set_cursor = |ui: &egui::Ui, range: CCursorRange| {
            if let Some(mut state) = TextEditState::load(ui.ctx(), id) {
                state.cursor.set_char_range(Some(range));
                state.store(ui.ctx(), id);
            }
        };
        if skin.toggle_btn(ui, sel.is_some(), false, t("input.cut")).clicked() {
            if let Some(range) = sel {
                ui.ctx().copy_text(range.slice_str(buf).to_owned());
                let at = buf.delete_selected(&range);
                set_cursor(ui, CCursorRange::one(at));
                ui.memory_mut(|m| m.request_focus(id));
            }
        }
        if skin.toggle_btn(ui, sel.is_some(), false, t("input.copy")).clicked() {
            if let Some(range) = sel {
                ui.ctx().copy_text(range.slice_str(buf).to_owned());
            }
        }
        if skin.toggle_btn(ui, true, false, t("input.paste")).clicked() {
            ui.memory_mut(|m| m.request_focus(id));
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestPaste);
        }
        if skin.toggle_btn(ui, !buf.is_empty(), false, t("input.select_all")).clicked() {
            set_cursor(ui, CCursorRange::select_all_str(buf));
            ui.memory_mut(|m| m.request_focus(id));
        }
    });
}

/// 下の行の選びの詰め方の段（間・ボタンの詰め・高さを小さくするか）。広い順＝間を詰める → ボタンと画像を小さくする → 見出しを外す。
const CHIP_STAGES: [(f32, ChipFit, bool); 4] = [
    (6.0, ChipFit::DEFAULT, false),
    (3.0, ChipFit { pad: 5.0, ..ChipFit::DEFAULT }, false),
    (2.0, ChipFit { pad: 4.0, chev: 9.0, ..ChipFit::DEFAULT }, true),
    (2.0, ChipFit { pad: 4.0, chev: 9.0, caption: false, ..ChipFit::DEFAULT }, true),
];
/// 値を「…」で切る時に残す値の幅の下限（点）。これも入らなければ 2 段に折り返す。
const CHIP_VALUE_MIN: f32 = 26.0;
/// 下の行の選びの高さの下限（点・押せる大きさ）。
const CHIP_H_MIN: f32 = 24.0;

/// 下の行の選びを `room` の幅に収める詰め方: (間, 詰め方, 高さ, 値ごとの上限の幅, 2 段に折り返すか)。
fn fit_chips(ui: &egui::Ui, skin: &Skin, chips: &[(&str, String)], room: f32) -> (f32, ChipFit, f32, Vec<f32>, bool) {
    let font = egui::TextStyle::Small.resolve(ui.style());
    let values: Vec<f32> = chips.iter().map(|(_, v)| ui.painter().layout_no_wrap(v.clone(), font.clone(), skin.text_main).size().x).collect();
    let height = |small: bool| if small && !skin.touch_mode { CHIP_H_MIN } else { skin.aux_chip_h() };
    let total = |gap: f32, fit: ChipFit, values: &[f32]| chips.iter().zip(values).map(|((c, _), w)| skin.chip_width(ui, c, *w, fit)).sum::<f32>() + gap * chips.len().saturating_sub(1) as f32;
    for (gap, fit, small) in CHIP_STAGES {
        if total(gap, fit, &values) <= room {
            return (gap, fit, height(small), vec![fit.max_val; chips.len()], false);
        }
    }
    // 値を「…」で切る: 短い値はそのまま、残りの幅を長い値で分ける
    let (gap, fit, small) = CHIP_STAGES[CHIP_STAGES.len() - 1];
    let fixed = total(gap, fit, &vec![0.0; chips.len()]);
    let mut left = room - fixed;
    let mut caps = vec![0.0; chips.len()];
    let mut order: Vec<usize> = (0..chips.len()).collect();
    order.sort_by(|a, b| values[*a].total_cmp(&values[*b]));
    for (k, &i) in order.iter().enumerate() {
        caps[i] = values[i].min((left / (order.len() - k) as f32).max(0.0));
        left -= caps[i];
    }
    let wrap = caps.iter().zip(&values).any(|(c, v)| *c < v.min(CHIP_VALUE_MIN));
    if wrap {
        caps = vec![fit.max_val; chips.len()];
    }
    (gap, fit, height(small), caps, wrap)
}

/// 乗せた時の説明（詰めて見出し・値が欠けた選びには、頭に全部の字を足す）。
fn chip_tip(full: &str, tip: &str, fit: ChipFit, cut: bool) -> String {
    if fit.caption && !cut { tip.to_owned() } else { format!("{full}\n{tip}") }
}

/// 入力欄の下の 1 行: 左にモデル・エフォート・権限の選び（サーバーが替え方を言った会話だけ）、右の端（送信ボタンの真下）にコンテキストの輪。
/// 選びの無い会話でも輪があれば行を出す。狭い所は間を詰める → 小さくする → 見出しを外す → 値を「…」 → 2 段。
/// `ring_in_box`（低い枠）なら、輪は入力欄の箱の中にあるのでここには出さない。
#[allow(clippy::too_many_arguments)]
fn under_bar(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState, session: &Session, pick: Option<&ModelPick>, ring_in_box: bool) {
    let ring_h = skin.aux_chip_h();
    let ring = if ring_in_box { None } else { super::ctx_ring::measure(ui, skin, model, session, ring_h) };
    if pick.is_none() && ring.is_none() {
        return;
    }
    ui.add_space(skin.sp(1.0));
    // 送信ボタンは入力の箱の内側の余白（12）の中の右端＝輪の中央をその中央にそろえる
    let right_pad = (12.0 + (skin.aux_btn() - ring_h) / 2.0).max(0.0);
    let ring_w = ring.as_ref().map_or(0.0, |r| r.side + right_pad + skin.sp(4.0));
    let room = (ui.available_width() - ring_w).max(0.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().interact_size.y = ring_h;
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.allocate_ui_with_layout(egui::vec2(room, ring_h), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.set_width(room);
            if let Some(pick) = pick {
                model_chips(ui, skin, st, &session.id, pick, &session.ai, model.ai_caps.get(&session.pc_id), room);
            }
        });
        if let Some(r) = &ring {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(right_pad);
                super::ctx_ring::show(ui, skin, model, st, &session.id, r);
            });
        }
    });
}

/// 下の行の選びの（見出し, 今の値）の並びと、選べるエフォートの段・エフォートを出すか。
fn chip_values(pick: &ModelPick) -> (Vec<(&'static str, String)>, &[String], bool) {
    let cur = pick.model.as_deref().and_then(|v| pick.models.iter().find(|m| m.id == v));
    let shown = match (cur, pick.model.as_deref()) {
        (Some(m), _) => m.label.clone(),
        (None, Some(v)) => terms::model_label(v),
        (None, None) => t("mp.default").to_owned(),
    };
    // エフォート: 選んだモデルの段だけ（今のモデルが分からない間は、先頭のモデルの段ではなく出さない）
    let efforts: &[String] = cur.map(|m| m.efforts.as_slice()).unwrap_or(&[]);
    let show_effort = !efforts.is_empty() || (pick.why.is_some() && pick.models.is_empty());
    let mut chips: Vec<(&str, String)> = vec![(t("mp.model"), shown)];
    if show_effort {
        chips.push((terms::effort(), pick.effort.as_deref().map(terms::effort_label).unwrap_or_else(|| t("mp.default").to_owned())));
    }
    if let Some(pp) = &pick.perm {
        chips.push((t("mp.perm"), pp.cur.map(PermissionMode::label).unwrap_or_else(|| t("mp.default")).to_owned()));
    }
    (chips, efforts, show_effort)
}

/// 入力欄の高さの見積もり（点・返事の候補は含めない）。
pub(super) struct HeightEst {
    /// 輪が下の行にある形。
    pub full: f32,
    /// 輪を箱へ入れた形（下の行は選びがある時だけ）。
    pub tight: f32,
    /// `full`・`tight` のうち、字の欄が開いた分。
    pub field: f32,
}

/// 入力欄（知らせ・箱・下の行）の高さを描く前に見積もる（`width` は字の列の幅）。
pub(super) fn height_est(ui: &egui::Ui, skin: &Skin, model: &Model, st: &UiState, sid: &str, width: f32) -> HeightEst {
    let Some(session) = model.session(sid) else {
        return HeightEst { full: 0.0, tight: 0.0, field: 0.0 };
    };
    let detail = model.detail(sid);
    let caps = model.caps_for(sid);
    let row = ui.text_style_height(&egui::TextStyle::Body);
    let small = ui.text_style_height(&egui::TextStyle::Small);
    let gap = ui.spacing().item_spacing.y;
    let (n_files, _) = attach::state(st, sid);
    let has_text = st.drafts.get(sid).is_some_and(|d| !d.is_empty());
    // 箱: 上下の余白 5×2・下の1行（字の欄を畳んだ形）。字か添付があれば欄が上に開く
    let mut boxed = 10.0 + skin.aux_btn().max(row + 4.0) + gap;
    let mut field = 0.0;
    if has_text || n_files > 0 {
        field = row + 4.0;
        boxed += field + skin.sp(3.0) + skin.sp(4.0) + gap;
    }
    if n_files > 0 {
        boxed += skin.hit() + gap;
    }
    let working = session.state == SessionState::Working;
    let notes = usize::from(!caps.can_send) + usize::from(caps.can_send && super::presence::offline_note(session).is_some()) + usize::from(caps.can_send && working && detail.is_some_and(|d| d.cli_qb));
    boxed += notes as f32 * (small + skin.sp(4.0) + gap);
    // 下の行: 選び（狭くて 2 段になる時はその分）。輪だけの行
    let chip_h = skin.aux_chip_h();
    let pick = detail.and_then(|d| d.model_pick.as_ref());
    let ring = super::ctx_ring::ring_of(model, session).is_some();
    let chips_h = pick.map(|p| {
        let room = width - if ring { chip_h + 20.0 } else { 0.0 };
        let wrap = fit_chips(ui, skin, &chip_values(p).0, room.max(0.0)).4;
        chip_h * if wrap { 2.0 } else { 1.0 } + if wrap { skin.sp(4.0) } else { 0.0 } + skin.sp(1.0) + gap * 2.0
    });
    let ring_row = if ring { chip_h + skin.sp(1.0) + gap * 2.0 } else { 0.0 };
    HeightEst { full: boxed + chips_h.unwrap_or(ring_row), tight: boxed + chips_h.unwrap_or(0.0), field }
}

/// 入力欄が使ってよい高さ。
#[derive(Clone, Copy)]
pub(super) struct InputFit {
    /// 字の欄が伸びてよい高さ（点・ウィンドウが小さい時や、上に許可・並んだ文が載る時は `INPUT_MAX_H` より小さい）。
    pub text_max: f32,
    /// 返事の候補に使える高さ。足りなければ候補は出さない（欄の中の灰色の候補は出る）。
    pub sug_room: f32,
    /// 低い枠: 輪を箱の中（送信の左）に入れて、下の行を減らす。
    pub tight: bool,
    /// 「/」の一覧の高さの上限。
    pub slash_max: f32,
}

/// 「/」の一覧が出る形か（欄の頭が「/」で、サーバーの一覧がある）。一覧の分の高さを先に空ける。
pub(super) fn slash_open(model: &Model, st: &UiState, sid: &str) -> bool {
    st.drafts.get(sid).is_some_and(|d| slash_query(d).is_some()) && model.detail(sid).is_some_and(|d| d.slash.as_ref().is_some_and(|v| !v.is_empty()))
}

/// 下の行のモデル・エフォート・権限の選び（小さな選びのボタン。権限はサーバーが caps `cmperm` を言う時だけ）。選ぶと `Action::SetModel`・`Action::SetPerm`（サーバーが表の値だけを受ける）。
/// 替えられない時（`pick.why`・権限は `perm.why`）は灰色にして、訳は乗せた時と押した時に重ねて出す（行は足さない＝入力欄の位置は替えられる会話と同じ）。
#[allow(clippy::too_many_arguments)]
fn model_chips(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, sid: &str, pick: &ModelPick, ai: &AiKind, ai_caps: Option<&AiCaps>, room: f32) {
    let enabled = pick.why.is_none() && !pick.models.is_empty();
    let (chips, efforts, show_effort) = chip_values(pick);
    let (gap, fit, ch, caps, wrap) = fit_chips(ui, skin, &chips, room);
    let font = egui::TextStyle::Small.resolve(ui.style());
    // 2 段に折り返す時は、幅を超える所で次の段へ
    let mut rows: Vec<Vec<usize>> = vec![Vec::new()];
    let mut used = 0.0;
    for (i, (caption, value)) in chips.iter().enumerate() {
        let w = skin.chip_width(ui, caption, ui.painter().layout_no_wrap(value.clone(), font.clone(), skin.text_main).size().x, ChipFit { max_val: caps[i], ..fit });
        if wrap && used + w > room && !rows.last().is_some_and(Vec::is_empty) {
            rows.push(Vec::new());
            used = 0.0;
        }
        used += w + gap;
        rows.last_mut().expect("段").push(i);
    }
    ui.spacing_mut().item_spacing = egui::vec2(gap, skin.sp(4.0));
    let chip = |ui: &mut egui::Ui, i: usize, id: &str, enabled: bool| {
        let (caption, value) = &chips[i];
        let fit = ChipFit { max_val: caps[i], ..fit };
        let cut = ui.painter().layout_no_wrap(value.clone(), font.clone(), skin.text_main).size().x > caps[i] + 0.5;
        let r = ui.push_id((id, sid), |ui| skin.choice_chip_fit(ui, enabled, caption, value, ch, fit)).inner;
        (r, format!("{caption}: {value}"), cut)
    };
    // 灰色の選びには、乗せた時と押した時に訳（サーバーの訳・無ければ今は替えられない）を出す
    let grey_why = |r: egui::Response, why: Option<&String>, full: &str, cut: bool| {
        let why = why.cloned().unwrap_or_else(|| t("mp.cant_now").to_owned());
        let r = r.interact(egui::Sense::click()).on_hover_text(chip_tip(full, &why, fit, cut));
        // 押した時の小ウィンドウは選びの一覧と別の id（開いたまま替えられるようになっても一覧へ化けない）
        egui::Popup::menu(&r).id(r.id.with("why")).show(|ui| {
            ui.set_min_width(skin.sp(240.0));
            ui.add(egui::Label::new(RichText::new(&why).color(skin.text_main)).wrap());
        });
        r
    };
    let mut draw = |ui: &mut egui::Ui, at: usize| {
    let kind = if at == 0 { 0 } else if show_effort && at == 1 { 1 } else { 2 };
    if kind == 0 {
    let (r, full, cut) = chip(ui, 0, "mp_model", enabled);
    let r = if enabled { r.on_hover_text(chip_tip(&full, t("mp.hover"), fit, cut)) } else { grey_why(r, pick.why.as_ref(), &full, cut) };
    if enabled {
        egui::Popup::menu(&r).show(|ui| {
            ui.set_min_width(skin.sp(160.0));
            for m in &pick.models {
                if pick_row(skin, ui, true, pick.model.as_deref() == Some(m.id.as_str()), &m.label).clicked() {
                    st.push(Action::SetModel { session: sid.to_owned(), model: Some(m.id.clone()), effort: None });
                    ui.close();
                }
            }
        });
    }
    }
    if kind == 1 {
        let (r, full, cut) = chip(ui, at, "mp_effort", enabled && !efforts.is_empty());
        let r = if enabled && !efforts.is_empty() {
            if fit.caption && !cut { r } else { r.on_hover_text(&full) }
        } else {
            grey_why(r, pick.why.as_ref(), &full, cut)
        };
        if enabled {
            egui::Popup::menu(&r).show(|ui| {
                ui.set_min_width(skin.sp(140.0));
                for e in efforts {
                    if pick_row(skin, ui, true, pick.effort.as_deref() == Some(e.as_str()), &terms::effort_label(e)).clicked() {
                        st.push(Action::SetModel { session: sid.to_owned(), model: None, effort: Some(e.clone()) });
                        ui.close();
                    }
                }
            });
        }
    }
    // 権限（毎回聞く・自動・計画のうちサーバーが今選べると言う物）: 今の権限を光らせる。自動を選ぶ時は新しい会話の画面と同じ一言（サーバーの表の説明を先に）
    if let Some(pp) = pick.perm.as_ref().filter(|_| kind == 2) {
        let enabled = pp.why.is_none() && !pp.options.is_empty();
        let (r, full, cut) = chip(ui, at, "mp_perm", enabled);
        let r = if enabled { r.on_hover_text(chip_tip(&full, t("mp.perm_hover"), fit, cut)) } else { grey_why(r, pp.why.as_ref(), &full, cut) };
        if enabled {
            egui::Popup::menu(&r).show(|ui| {
                ui.set_min_width(skin.sp(160.0));
                for p in &pp.options {
                    if pick_row(skin, ui, true, pp.cur == Some(*p), p.label()).clicked() {
                        st.push(Action::SetPerm { session: sid.to_owned(), perm: *p });
                        ui.close();
                    }
                    if *p == PermissionMode::Auto {
                        if let Some(note) = p.caution(ai, ai_caps) {
                            ui.add(egui::Label::new(RichText::new(note).small().color(skin.st_wait_text)).wrap());
                        }
                    }
                }
            });
        }
    }
    };
    for row in rows {
        ui.horizontal(|ui| {
            ui.spacing_mut().interact_size.y = ch;
            for at in row {
                draw(ui, at);
            }
        });
    }
}

/// 字の欄（`rows` 行から・幅 `w`）。案内の字は 1 行で切る（畳んだ 1 行の欄で折り返して高くならない）。
#[allow(clippy::too_many_arguments)]
fn draft_field(ui: &mut egui::Ui, skin: &Skin, buf: &mut String, id: egui::Id, can: bool, rows: usize, w: f32, hint: &str) -> egui::Response {
    let row_h = ui.text_style_height(&egui::TextStyle::Body);
    // 1 行の時は、下の1行のボタンと同じ高さで、字を縦の中央に
    let min_h = if rows == 1 { skin.aux_btn() } else { (row_h + 4.0) * rows as f32 };
    let edit = TextEdit::multiline(buf).id(id).frame(egui::Frame::NONE).desired_rows(rows).min_size(egui::vec2(0.0, min_h)).desired_width(w);
    let edit = if rows == 1 { edit.align(egui::Align2::LEFT_CENTER) } else { edit };
    let edit = if rows == 1 {
        let mut job = egui::text::LayoutJob::single_section(hint.to_owned(), egui::TextFormat::simple(egui::TextStyle::Body.resolve(ui.style()), skin.text_faint));
        job.wrap = egui::text::TextWrapping::truncate_at_width((w - 8.0).max(24.0));
        edit.hint_text(ui.painter().layout_job(job))
    } else {
        edit.hint_text(hint)
    };
    ui.add_enabled(can, edit)
}

/// 枠1枚の下の入力欄。`sid` はその枠の会話（送る先・書きかけはこの会話の物）。`fit` は使ってよい高さ。返すのは描いた高さ（返事の候補と「/」の一覧を除く）。
/// 枠が複数でも、キー（Ctrl+Enter・Enter・「/」の一覧）・変換中の印・貼り付けは、フォーカスの枠（`st.cur_focused`）の入力欄だけが受ける。
pub(super) fn show(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState, sid: Option<&str>, fit: InputFit) -> f32 {
    let top = ui.cursor().top();
    let Some(session) = sid.and_then(|id| model.session(id)) else {
        ui.label(RichText::new(t("input.pick_chat")).color(skin.text_faint));
        return ui.cursor().top() - top;
    };
    let sid = session.id.clone();
    let detail = model.detail(&sid);
    // 見始めの塊が届く前の「推測の作業中」では後で送るにしない（サーバーの考え中の知らせ cs が来てから決める）
    let working = session.state == SessionState::Working && !detail.is_some_and(|d| d.filling);
    // サーバーが考え中でも送ってよいと言う裏の会話（caps cliqb）: 後で送るに預けず、そのまま送る（Claude Code が預かって作業の区切りで読む）
    let qb = detail.is_some_and(|d| d.cli_qb);
    let later_mode = working && !qb;
    // この枠の会話の旗（分割表示で、フォーカスの枠の旗を使うと左右が連動する）
    let caps = model.caps_for(&sid);
    let can = caps.can_send;
    // 添付: この会話の PC のサーバーが files を言い、送れる時だけ（貼り付け・ドロップ・「添付」ボタン）。送れない会話でも files を言うサーバーなら、「添付」ボタンだけは灰色で出す（なぜ無いか分かるように）
    let files_ok = can && caps.can_files;
    attach::begin(ui, st, &sid, files_ok, st.cur_focused);
    // 前の起動で付けていた添付を、この会話を開いて添付を受けられる時に戻す（字は起動の時に `drafts` へ戻してある）
    if files_ok {
        st.restore_draft_files(&sid);
    }

    if !can {
        let why = caps.cannot_send_reason();
        ui.label(RichText::new(why).small().color(skin.st_wait_text));
    }

    let (n_files, busy) = attach::state(st, &sid);

    let mut buf = st.drafts.remove(&sid).unwrap_or_default();
    take_restore(ui, st, &sid, ui.make_persistent_id(("draft_field", &sid)), &mut buf);

    // 「/」の一覧（サーバーが言う物だけ）
    let query = slash_query(&buf).map(str::to_owned);
    let cands: Vec<SlashEntry> = match (&query, detail.and_then(|d| d.slash.as_ref())) {
        (Some(q), Some(items)) => slash_matches(items, q).into_iter().cloned().collect(),
        _ => vec![],
    };
    // 打った名前が変わったら、選びは先頭へ戻す
    let typed = query.clone().unwrap_or_default();
    if st.slash_last != typed {
        st.slash_sel = 0;
        st.slash_last = typed;
    }
    let mut pick: Option<usize> = None;
    let mut moved = false;
    // 一覧のキーは、この入力欄にフォーカスがある時だけ取る（他の欄・ボタンの Tab・Enter・矢印を横取りしない）
    let input_focused = st.input_edit_id.is_some_and(|id| ui.memory(|m| m.has_focus(id)));
    if !cands.is_empty() && can && input_focused && !st.composing && !st.ime_this_frame {
        st.slash_sel = st.slash_sel.min(cands.len() - 1);
        let mut sel = st.slash_sel;
        ui.input_mut(|i| {
            if i.consume_key(Modifiers::NONE, Key::ArrowDown) {
                sel = (sel + 1).min(cands.len() - 1);
                moved = true;
            }
            if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
                sel = sel.saturating_sub(1);
                moved = true;
            }
            if i.consume_key(Modifiers::NONE, Key::Tab) || i.consume_key(Modifiers::NONE, Key::Enter) {
                pick = Some(sel);
            }
        });
        st.slash_sel = sel;
    }
    let slash_top = ui.cursor().top();
    if let Some(q) = &query {
        match detail.and_then(|d| d.slash.as_ref()) {
            None => {
                ui.label(RichText::new(t("input.slash_unavailable")).small().color(skin.text_faint));
            }
            Some(items) if items.is_empty() => {
                ui.label(RichText::new(t("input.slash_loading")).small().color(skin.text_faint));
            }
            Some(_) if cands.is_empty() => {
                ui.label(RichText::new(tf("input.slash_none", &[("q", &(q).to_string())])).small().color(skin.text_faint));
            }
            Some(_) => {
                skin.show_framed(ui, skin.sunken_frame().inner_margin(skin.margin_all(4.0)), Edge::Sunken, |ui| {
                    ui.set_width(ui.available_width());
                    skin.scroll(ui, egui::ScrollArea::vertical().id_salt("slash_list").max_height(fit.slash_max).auto_shrink([false, true]), |ui| {
                        for (i, c) in cands.iter().enumerate() {
                            let text = if c.head.is_empty() { format!("/{}", c.name) } else { format!("/{}  {}", c.name, c.head) };
                            let r = skin.select_row(ui, true, i == st.slash_sel, &text);
                            if moved && i == st.slash_sel {
                                r.scroll_to_me(None);
                            }
                            if r.clicked() {
                                pick = Some(i);
                            }
                        }
                    });
                });
                ui.add_space(skin.sp(6.0));
            }
        }
    }

    let slash_h = ui.cursor().top() - slash_top;

    // 入力欄の上の「候補」（サーバーが台本で拾った選び肢）: 打てる会話で、欄が空の時だけ・**この枠の会話の物だけ**（`detail` は `sid` の会話＝枠ごとに別の候補）。
    // 押すと欄に字が入る（送らない・直して送る）。字が入れば欄が空でなくなり、次のコマから引っ込む
    let sug_items: &[String] = detail.map(|d| d.sug.as_slice()).unwrap_or(&[]);
    let sug_shown = can && buf.is_empty() && !sug_items.is_empty();
    // 候補に使える段の数（低い枠で 1 段も入らなければ出さない）
    let sug_rows = ((fit.sug_room - skin.sp(6.0)) / (super::skin::SUG_CHIP_H + skin.sp(4.0))).floor().max(0.0) as usize;
    let sug_top = ui.cursor().top();
    if sug_shown && sug_rows > 0 {
        if let Some(t) = sug_row(ui, skin, &sid, sug_items, detail.is_some_and(|d| d.sug_ai), sug_rows) {
            buf = t;
            st.focus_input = Some(sid.clone()); // 欄へフォーカス・字の終わりへ（下の「直す」で戻した字と同じ道）
        }
        ui.add_space(skin.sp(6.0));
    } else if let Some(full) = detail.and_then(|d| d.sug_why.as_deref()).filter(|_| sug_rows > 0 && can && buf.is_empty() && sug_items.is_empty()) {
        // 候補が無く、サーバーが「出ない訳」を言っている時だけ、同じ場所に薄い 1 行（高さは候補と同じ・押すと同じ高さで訳まで・もう一度押すと戻る）
        let open = st.sug_why_open.get(&sid).is_some_and(|t| t == full);
        if skin.suggest_why(ui, pc_core::proto::sug_why_head(), full, open).clicked() {
            if open {
                st.sug_why_open.remove(&sid);
            } else {
                st.sug_why_open.insert(sid.clone(), full.to_owned());
            }
        }
        ui.add_space(skin.sp(6.0));
    }

    let sug_h = ui.cursor().top() - sug_top;

    // 止まっている会話（オフライン）へ送る時の一言（起こし直せる／起こし直せない訳が分かる時だけ）
    if can {
        if let Some(note) = super::presence::offline_note(session) {
            ui.label(RichText::new(note).small().color(skin.text_faint));
            ui.add_space(skin.sp(4.0));
        }
    }

    // 考え中の裏の会話（cliqb）: 入力欄の上に一言（送った文は今の作業の区切りで読まれる）
    if can && working && qb {
        ui.label(RichText::new(t("input.qb_note")).small().color(skin.text_faint));
        ui.add_space(skin.sp(4.0));
    }

    // 入力欄の中の灰色の候補: 欄が空でフォーカスがあり、変換中でなければ、一番上の候補を欄の中に薄く重ねて出す。
    // Tab で黒い字として欄に入れて確定（送らない・カーソルは末尾）・Esc でこの候補を消す。候補が出ている時だけ Tab・Esc を取る（ほかの Tab の働き＝フォーカスの移動と取り合わない）
    let ghost: Option<String> = sug_items
        .first()
        .filter(|g| can && buf.is_empty() && !st.composing && !st.ime_this_frame && st.sug_ghost_off.get(&sid) != Some(*g))
        .cloned();
    // 前のコマで欄にフォーカスがあったか（Esc は egui がフォーカスを外すので、押した回にはもうフォーカスが無い）
    let focus_now = st.input_edit_id.is_some_and(|id| ui.memory(|m| m.has_focus(id)));
    let focus_before = st.ghost_focus_prev.insert(sid.clone(), focus_now).unwrap_or(false);
    if let Some(g) = &ghost {
        if focus_now && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Tab)) {
            buf = g.clone();
            st.focus_input = Some(sid.clone());
        } else if (focus_now || focus_before) && ui.input(|i| i.key_pressed(Key::Escape)) {
            st.sug_ghost_off.insert(sid.clone(), g.clone());
        }
    }
    let ghost_now = ghost.filter(|_| buf.is_empty());

    // Ctrl+Enter は入力欄が見る前に取り出しておく（入力欄の中へ改行が入らないように）。枠が複数でも、この枠の欄にフォーカスがある時だけ取る（別の枠の分を先に取らない）
    let this_input_focused = st.input_edit_id.is_some_and(|id| ui.memory(|m| m.has_focus(id)));
    let mut ctrl_enter = this_input_focused && ui.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::Enter));
    // 送るキーが Enter の設定: 欄にフォーカスがある時の Enter だけ（Shift・Alt・Ctrl つきは別）も同じに取る。Shift+Enter はそのまま欄へ渡って改行になる。
    // 変換中・この回に IME の事象がある時は取らない（確定の Enter は IME に任せる）
    let enter_mode = st.send_key == SendKey::Enter;
    if enter_mode && !st.composing && !st.ime_this_frame && st.input_edit_id.is_some_and(|id| ui.memory(|m| m.has_focus(id))) {
        ctrl_enter |= ui.input_mut(take_plain_enter);
    }
    let send_name = st.send_key.label();
    let slash_items = detail.and_then(|d| d.slash.as_deref());
    let slash_on = detail.is_some_and(|d| d.slash.is_some());
    let mut click_send = false;
    let mut click_stop = false;
    let mut has_focus = false;
    let mut edit_id = None;
    let newline = if enter_mode { t("input.newline_suffix") } else { "" };
    let hint = if let Some(g) = &ghost_now {
        g.clone() // 灰色の候補（欄が空の間は、案内の字の代わりに候補を薄く出す）
    } else if later_mode {
        tf("input.hint_working", &[("newline", &(newline).to_string())])
    } else if slash_on {
        tf("input.hint_slash", &[("send_name", &(send_name).to_string()), ("newline", &(newline).to_string())])
    } else {
        tf("input.hint", &[("send_name", &(send_name).to_string()), ("newline", &(newline).to_string())])
    };
    // 1つの箱: 添付のカード・字の欄・下の1行（添付・「/」・丸い送信か止める）。
    // 打っていない間（フォーカスが無く字も添付も無い）は、下の1行の中に字の欄を置いて 1 行に畳む＝会話の本文を広く使う（約束の 16）。
    // フォーカスが入ると字の欄が上に開き（2 行から・書くほど伸びて最大 `INPUT_MAX_H`・それより長い字は欄の中でスクロール）、字が入っていればフォーカスが外れても字の分の高さ。
    // 箱は下に置いてあるので、畳んでも開いても下の1行のボタンは動かない（開いた欄のまま押しても、押した先がずれない）
    let row_h = ui.text_style_height(&egui::TextStyle::Body);
    let field_id = ui.make_persistent_id(("draft_field", &sid));
    let focused = ui.memory(|m| m.has_focus(field_id)) || st.focus_input.as_deref() == Some(sid.as_str());
    //   押しただけ（フォーカスだけ）では畳んだ 1 行のまま・字か添付が入ったら上に 1 行で開き、書くほど伸びて INPUT_MAX_ROWS 行で止まる（その先は欄の中でスクロール）
    let _ = (INPUT_MIN_ROWS, INPUT_MAX_H);
    let open = !buf.is_empty() || n_files > 0;
    let rows = 1;
    let min_h = row_h + 4.0;
    // 上限＝欄の中の字の INPUT_MAX_ROWS 行ぶん（実際に並べて測る・字の箱の高さ×3 だと 3.5 行見えた）
    let rows_h = {
        let font = egui::TextStyle::Body.resolve(ui.style());
        let sample = vec!["A"; INPUT_MAX_ROWS].join("\n");   // 欄の行の高さ＝本文の書体の行（日本語の予備の書体で測ると高く出る）
        ui.painter().layout_no_wrap(sample, font, egui::Color32::PLACEHOLDER).size().y
    };
    let max_h = fit.text_max.min(rows_h + 4.0).max(min_h);
    let mut open_slash = false;
    let mut click_voice = false;
    // 「止める」の押し間違いの守り: 出てから 0.4 秒・直前のキー入力から 0.4 秒は押せない（許可のカードと同じ）。作業中でない間は「出た時刻」を捨てる＝次に出た時から数え直す
    let stop_key = format!("stop/{sid}");
    let stop_on = if working {
        can && super::cards::press_guard(ui, st, &stop_key, 0) <= 0.0
    } else {
        st.card_seen.remove(&format!("{stop_key}/0"));
        false
    };
    let composing_here = st.composing && st.cur_focused;
    let mut field: Option<egui::Response> = None;
    let boxed = skin.input_box_frame(input_focused).show(ui, |ui| {
        ui.set_width(ui.available_width());
        attach::chips(ui, skin, st, &sid, files_ok);
        if open {
            // 開いた欄の字が箱の上の縁に貼り付かないように
            ui.add_space(skin.sp(3.0));
            let w = ui.available_width();
            let r = skin
                .scroll(ui, egui::ScrollArea::vertical().id_salt(("draft_scroll", &sid)).max_height(max_h).auto_shrink([false, true]), |ui| {
                    ui.set_min_height(min_h);
                    draft_field(ui, skin, &mut buf, field_id, can, rows, w, &hint)
                })
                .inner;
            field = Some(r);
            ui.add_space(skin.sp(4.0));
        }
        // 下の1行
        let can_send_now = can && !busy && (!buf.trim().is_empty() || n_files > 0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = skin.sp(4.0);
            let aux = skin.aux_btn();
            ui.spacing_mut().interact_size.y = aux;
            attach::pick_button(ui, skin, st, &sid, caps.can_files, files_ok);
            // 「/」のボタンは出さない＝欄で「/」を打つと一覧が開く（全部の種類の会話で同じ・サーバーの slash 表）
            let _ = slash_on;
            // マイク: 入力欄にフォーカスを置いて、Windows の音声入力（Win+H）を呼ぶ（押せるのは Windows だけ・自前の音声認識は無い）
            if crate::voice::available() && skin.icon_tile_sized(ui, can, None, Icon::Mic, t("input.voice"), aux).on_hover_text(t("input.voice_hover")).clicked() {
                click_voice = true;
            }
            // 下の1行の案内（同じ場所で入れ替える＝入力欄の高さは変わらない）: 変換中の断りが先・作業中は「後で送る」
            if open && composing_here {
                ui.add(egui::Label::new(RichText::new(t("input.composing")).small().color(skin.st_wait_text)).truncate());
            } else if open && later_mode {
                ui.add(egui::Label::new(RichText::new(tf("input.send_later", &[("send_name", &(send_name).to_string())])).small().color(skin.text_faint)).truncate());
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // 送信はいつも「↑」（作業中は並びへ入れて止まってから送る）。作業中は左に別の「止める」
                let send_tip = if later_mode { tf("input.send_later_tip", &[("send_name", &(send_name).to_string())]) } else { tf("input.send_tip", &[("send_name", &(send_name).to_string())]) };
                let send_r = skin.round_btn_sized(ui, can_send_now, true, Icon::ArrowUp, t("input.send"), aux).on_hover_text(send_tip);
                // 送れない見た目（灰色）の ↑ も押せる＝押すと理由を 1 行出す
                click_send = send_r.clicked() || (!can_send_now && send_r.hovered() && ui.input(|i| i.pointer.primary_clicked()));
                if working {
                    click_stop = skin.round_btn_sized(ui, stop_on, false, Icon::Stop, t("input.stop"), aux).on_hover_text(t("input.stop_hover")).clicked();
                }
                // 低い枠: コンテキストの輪は下の行ではなくここ（送信の左）
                if fit.tight {
                    if let Some(r) = super::ctx_ring::measure(ui, skin, model, session, aux) {
                        super::ctx_ring::show(ui, skin, model, st, &sid, &r);
                    }
                }
                // 残りの字数（900 字を越えたら）。上限を越えたら赤で、何字超えたかを出す
                let n = utf16_len(&clean_text(&buf));
                if n > COUNT_FROM {
                    let (text, color) = if n > SAY_MAX { (tf("input.over", &[("n", &(n - SAY_MAX).to_string())]), skin.danger) } else { (tf("input.left", &[("n", &(SAY_MAX - n).to_string())]), skin.text_muted) };
                    ui.add(egui::Label::new(RichText::new(text).small().color(color)).wrap());
                }
                // 畳んでいる間の字の欄（1 行）: 残りの幅いっぱい＝押すと開く
                if !open {
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        let w = ui.available_width();
                        field = Some(draft_field(ui, skin, &mut buf, field_id, can, 1, w, &hint));
                    });
                }
            });
        });
        if let Some(r) = &field {
            has_focus = r.has_focus();
            edit_id = Some(r.id);
            // 灰色の候補が出ている印: 欄の右上に小さく「Tab」・乗せると「Tab で確定・Esc で消す」
            if open && ghost_now.is_some() {
                let font = egui::TextStyle::Small.resolve(ui.style());
                ui.painter().text(egui::pos2(r.rect.right() - 4.0, r.rect.top() + 2.0), egui::Align2::RIGHT_TOP, t("input.ghost_key"), font, skin.text_faint);
                r.clone().on_hover_text(t("input.ghost_hover"));
            }
            st.input_edit_id = edit_id;
            if can {
                edit_menu(ui, skin, r, &mut buf);
            }
            // 並んだ文の「直す」で戻した字: フォーカスを当てて、字の終わりへ
            if st.focus_input.as_deref() == Some(sid.as_str()) {
                st.focus_input = None;
                r.request_focus();
                let mut state = egui::text_edit::TextEditState::load(ui.ctx(), r.id).unwrap_or_default();
                state.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(buf.chars().count()))));
                state.store(ui.ctx(), r.id);
            }
            // フォーカスが入った・外れた回は、開いた形（畳んだ形）をすぐ次のコマで描く
            if has_focus != focused {
                ui.ctx().request_repaint();
            }
        }
    });
    skin.paint_input_box_edge(ui.painter(), boxed.response.rect, input_focused);
    // 入力欄の下の行: 会話の途中のモデル・エフォート・権限の選びと、右の端にコンテキストの輪
    under_bar(ui, skin, model, st, session, detail.and_then(|d| d.model_pick.as_ref()), fit.tight);
    // 「/」のボタン: 欄が空なら「/」を入れてフォーカスを当てる（一覧が開く）
    if open_slash {
        if buf.trim().is_empty() {
            buf = "/".to_owned();
            if let Some(id) = edit_id {
                ui.memory_mut(|m| m.request_focus(id));
                let mut state = egui::text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
                state.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(1))));
                state.store(ui.ctx(), id);
            }
        } else {
            st.notice = Some(t("input.slash_how").to_owned());
        }
    }
    // マイク: 欄にフォーカスを置いて（指を置く）、main が Windows の音声入力を呼ぶ
    if click_voice {
        if let Some(id) = edit_id {
            ui.memory_mut(|m| m.request_focus(id));
        }
        st.request_voice();
    }
    // 送れない形（頭が @ ! ・一覧に無い「/」）は、欄の下に理由を出す（欄の字は消さない）
    let problem = check_text(&buf, slash_items);
    if let Some(why) = problem.as_ref().err().and_then(Bad::reason) {
        ui.label(RichText::new(why).small().color(skin.danger));
    }
    // 一覧から選んだ「/名前 」を欄に入れ、続きを打てるよう欄へ戻して字の終わりへ
    if let (Some(i), Some(id)) = (pick, edit_id) {
        if let Some(c) = cands.get(i) {
            buf = format!("/{} ", c.name);
            st.slash_sel = 0;
            ui.memory_mut(|m| m.request_focus(id));
            let mut state = egui::text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
            state.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(buf.chars().count()))));
            state.store(ui.ctx(), id);
        }
    }

    // Ctrl+Enter が送信になるのは「変換中でない」かつ「この回に IME の事象が無い」時だけ。ボタンは変換中でなければ送る。
    let has_content = !buf.trim().is_empty() || n_files > 0;
    let keyed = ctrl_enter && has_focus && !st.ime_this_frame;
    // 文が戻った直後のキーの送りは受けない（打っていた Enter で、戻った文まで送らない）。ボタンは押せる
    let just_restored = st.restored_at.as_ref().is_some_and(|(s, at)| *s == sid && ui.input(|i| i.time) - at < super::cards::PRESS_GUARD_SECS);
    if keyed && just_restored {
        st.refuse(t("input.restored_check").to_owned());
    }
    let attempt = click_send || (keyed && !just_restored);
    // 押したのに送れない時は、黙らずに訳を出す（変換中は「変換中」の表示が訳）
    if attempt && !st.composing {
        if !can {
            // 押した時の帯: 訳を分ける＝閲覧のみ（答え待ち・考え中で預かれない CLI の会話）・サーバーの can が送信を言わない・PC の状態（再接続中・つながらない・ログイン切れ）・それ以外
            let link = model.pc(&session.pc_id).map(|p| p.link.clone());
            let why = if caps.cli_read_only {
                caps.cannot_send_reason().to_owned()
            } else if caps.send_closed_by_can {
                crate::model::no_send().to_owned()
            } else {
                match link {
                    Some(PcLink::Connecting) => t("input.pc_connecting").to_owned(),
                    Some(PcLink::Down(why)) => tf("input.pc_down", &[("why", &why)]),
                    Some(PcLink::LoginExpired) => t("input.login_expired").to_owned(),
                    _ => t("input.cant_type").to_owned(),
                }
            };
            st.refuse(why);
        } else if busy {
            st.refuse(t("input.busy_files").to_owned());
        } else if !has_content {
            st.refuse(t("input.nothing").to_owned());
        }
    }
    let text_ok = problem.is_ok();
    let want = can && !busy && !st.composing && has_content && text_ok && attempt;
    if want {
        let text = std::mem::take(&mut buf).trim_end().to_owned();
        if n_files > 0 {
            attach::send(st, &sid, text, later_mode); // カードつき: ファイルを置いてから文を送る（`Action::SendFiles`）
        } else {
            st.push(if later_mode { Action::SendLater { session: sid.clone(), text } } else { Action::Send { session: sid.clone(), text } });
        }
    }
    if click_stop {
        st.push(Action::Stop { session: sid.clone() });
    }
    // 欄から離れて 1 回見送った後も「変換中」のままなら、変換の終わりの知らせが来なかった＝終わらせる（「変換中」で止まったまま送れなくなるのを防ぐ）
    if !has_focus && st.composing && !click_send && st.cur_focused {
        st.composing = false;
    }
    // 候補を出した回に字が入った（打ち始めた・候補を押した）: 候補はこの回の頭で出した後なので、もう 1 コマ描いて引っ込める（次の入力・カーソルの点滅を待たない）
    if sug_shown && !buf.is_empty() {
        ui.ctx().request_repaint();
    }
    if !buf.is_empty() {
        st.drafts.insert(sid, buf);
    }
    ui.cursor().top() - top - sug_h - slash_h
}


#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str) -> SlashEntry {
        SlashEntry { name: name.into(), head: String::new(), keys: String::new(), builtin: false }
    }

    #[test]
    fn check_text_uses_utf16_length_and_the_head_character_rule() {
        // 1000 字（UTF-16）ちょうどは通り・1001 字は断る。絵文字は 2 字
        assert_eq!(check_text(&"あ".repeat(1000), None), Ok(()));
        assert_eq!(check_text(&"あ".repeat(1001), None), Err(Bad::TooLong(1001)));
        assert_eq!(check_text(&"😀".repeat(500), None), Ok(()));
        assert_eq!(check_text(&"😀".repeat(501), None), Err(Bad::TooLong(1002)));
        // 空は別の訳（ここでは通す）
        assert_eq!(check_text("  
 ", None), Ok(()));
        // 頭が @ ! （全角も）は断る
        for (t, c) in [("@a", '@'), ("!a", '!'), ("＠a", '＠'), ("！a", '！'), ("  @a", '@')] {
            assert_eq!(check_text(t, None), Err(Bad::Head(c)), "{t}");
        }
        // 「/」は一覧にある名前だけ
        let items = vec![entry("commit")];
        assert_eq!(check_text("/commit 全部", Some(&items)), Ok(()));
        assert_eq!(check_text("/review", Some(&items)), Err(Bad::Slash("review".into())));
        assert_eq!(check_text("/commit", None), Err(Bad::Slash("commit".into())));
        assert_eq!(check_text("／commit", Some(&items)), Err(Bad::Slash("commit".into())), "全角の「／」は受け口も断る");
        assert_eq!(check_text("ふつうの文 @あと", None), Ok(()));
    }

    #[test]
    fn slash_matches_puts_the_exact_name_first() {
        let items = vec![entry("commit"), entry("context"), entry("co"), entry("bco")];
        let names: Vec<&str> = slash_matches(&items, "co").into_iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["co", "commit", "context", "bco"]);
    }
}
