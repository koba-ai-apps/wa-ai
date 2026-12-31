//! 並んだ文（後で送る）のカード。入力欄のすぐ上に、1件1行で並べる（上から順に送る）。
//! 1行に: つかむ所（ドラッグで並べ替え）・文の頭（1行）・「直す」（入力欄へ戻して並びから外す）・「今すぐ送る」（止まるのを待たずに送る・サーバーが断ったら並びへ戻って訳が帯に出る）・「消す」。
//! 並びの持ち主は bridge（サーバーとのやり取りと保存がそちら）＝ここは `Action`（`QueueRemove`・`QueueMove`・`QueueNow`）を積むだけ。
//! 番ずれ（描いてから押すまでに並びが変わった）は、頼みに文を添えて bridge が照らす。

use super::order::{self, QueueBtn};
use super::skin::{BtnRole, Icon, Skin};
use super::UiState;
use crate::model::*;
use eframe::egui::{self, RichText, Sense};
use pc_core::i18n::{t, tf};

/// 並びの欄を見せる行数の上限（それより多い分は中でスクロール）。
const SHOW_ROWS: f32 = 4.0;

/// 並べ替えのつかみ中（どの会話の何番を）。
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct QueueDrag {
    pub sid: String,
    pub from: usize,
}

/// 行の並びの中で、`y` に落とすと入る番（動かす行 `from` を除いた並びの中の番＝`QueueMove::to`）。`mids` は各行の縦の中心。
pub(crate) fn drop_index(mids: &[f32], from: usize, y: f32) -> usize {
    mids.iter().enumerate().filter(|(i, m)| *i != from && **m < y).count()
}

/// カードを描く。`queued` は `SessionDetail::queued`（先に送る物が先頭）。空なら何も描かない。
/// `paused`（`SessionDetail::queued_paused`）の文がある時は、見出しの説明を「前回の起動で残った文です…」に替え、その行の字の色を替える。
pub(super) fn show(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, sid: &str, queued: &[String], paused: &[bool], can: bool) {
    if queued.is_empty() {
        if st.queue_drag.as_ref().is_some_and(|d| d.sid == sid) {
            st.queue_drag = None;
        }
        return;
    }
    let frame = skin.queue_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        let is_paused = |i: usize| paused.get(i) == Some(&true);
        // 保留の文がある間は「止まったら上から順に送ります」と言わない（折り返して全部見せる）
        let paused_note = (0..queued.len()).any(is_paused).then(|| egui::Label::new(RichText::new(t("queue.paused_note")).small().color(skin.st_wait_text)).wrap());
        if skin.windowed() {
            // レトロウィンドウ: 並んだ文のカードもウィンドウ（頭は「後で送る」）
            skin.card_title(ui, &tf("queue.title", &[("n", &(queued.len()).to_string())]));
            match paused_note {
                Some(note) => ui.add(note),
                None => ui.add(egui::Label::new(RichText::new(t("queue.hint_short")).small().color(skin.text_muted)).truncate()),
            };
        } else if let Some(note) = paused_note {
            ui.add(egui::Label::new(RichText::new(tf("queue.title", &[("n", &(queued.len()).to_string())])).small().color(skin.text_muted)).truncate());
            ui.add(note);
        } else {
            ui.add(egui::Label::new(RichText::new(tf("queue.title_inline", &[("n", &(queued.len()).to_string())])).small().color(skin.text_muted)).truncate());
        }
        let row_h = skin.hit();
        let n = queued.len();
        let mut mids: Vec<f32> = Vec::with_capacity(n);
        let mut rows: Vec<egui::Rect> = Vec::with_capacity(n);
        let mut grip_released: Option<usize> = None;
        let mut grip_dragging: Option<usize> = None;
        let mut draw_rows = |ui: &mut egui::Ui| {
            for (i, text) in queued.iter().enumerate() {
                ui.push_id(i, |ui| {
                    let (row, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), row_h), Sense::hover());
                    let mut cell = ui.new_child(egui::UiBuilder::new().max_rect(row).layout(egui::Layout::left_to_right(egui::Align::Center)));
                    cell.spacing_mut().item_spacing.x = skin.sp(2.0);
                    // つかむ所（ドラッグで並べ替え）
                    let (grip, g) = cell.allocate_exact_size(egui::vec2(22.0, row_h), if can { Sense::drag() } else { Sense::hover() });
                    g.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, can, tf("queue.move_label", &[("text", &(head(text)).to_string())])));
                    let g = if can { g.on_hover_cursor(egui::CursorIcon::Grab).on_hover_text(t("queue.grab_hover")) } else { g };
                    let dragging = can && g.dragged();
                    skin.paint_icon(cell.painter(), Icon::Grip, grip.center(), 16.0, if dragging { skin.text_main } else { skin.text_faint });
                    if g.dragged() {
                        grip_dragging = Some(i);
                    }
                    if g.drag_stopped() {
                        grip_released = Some(i);
                    }
                    // 右の3つのアイコン（残りの幅を文に譲る）
                    let icons_w = 3.0 * skin.hit().max(super::skin::ICON_TILE) + 2.0 * 2.0;
                    let text_w = (cell.available_width() - icons_w - 4.0).max(40.0);
                    cell.allocate_ui_with_layout(egui::vec2(text_w, row_h), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.set_min_size(egui::vec2(text_w, row_h));
                        let color = if dragging { skin.text_faint } else if is_paused(i) { skin.st_wait_text } else { skin.text_main };
                        ui.add(egui::Label::new(RichText::new(first_line(text)).color(color)).truncate());
                    });
                    for b in order::QUEUE_LOCAL {
                        match b {
                            QueueBtn::Edit => {
                                if skin.icon_tile(&mut cell, can, None, Icon::Pencil, &tf("queue.edit_label", &[("text", &(head(text)).to_string())])).on_hover_text(t("queue.edit_hover")).clicked() {
                                    let t = text.clone();
                                    st.edit_queued(sid, i, t);
                                }
                            }
                            // 送信の「↑」と同じ形にしない（上へ動かすに見える）＝稲妻
                            QueueBtn::Now => {
                                if skin.icon_tile(&mut cell, can, None, Icon::Bolt, &tf("queue.now_label", &[("text", &(head(text)).to_string())])).on_hover_text(t("queue.now_hover")).clicked() {
                                    st.push(Action::QueueNow { session: sid.to_owned(), index: i, text: text.clone() });
                                }
                            }
                            QueueBtn::Remove => {
                                if skin.icon_tile(&mut cell, can, None, Icon::Close, &tf("queue.remove_label", &[("text", &(head(text)).to_string())])).on_hover_text(t("queue.remove_hover")).clicked() {
                                    st.push(Action::QueueRemove { session: sid.to_owned(), index: i, text: text.clone() });
                                }
                            }
                            QueueBtn::CloseSend => {}
                        }
                    }
                    mids.push(row.center().y);
                    rows.push(row);
                });
            }
        };
        // 多い時だけ中でスクロール（少ない時は包まない＝高さが測り直しでぶれない）
        if n as f32 > SHOW_ROWS {
            skin.scroll(ui, egui::ScrollArea::vertical().id_salt(("queue_rows", sid)).max_height(row_h * SHOW_ROWS).auto_shrink([false, true]), |ui| draw_rows(ui));
        } else {
            draw_rows(ui);
        }
        // 並べ替え: つかんでいる間は入る所に線・離したらその番へ
        if let Some(from) = grip_dragging.or(grip_released) {
            if rows.len() == n {
                if let Some(y) = ui.input(|i| i.pointer.latest_pos()).map(|p| p.y) {
                    let to = drop_index(&mids, from, y);
                    let others: Vec<&egui::Rect> = rows.iter().enumerate().filter(|(i, _)| *i != from).map(|(_, r)| r).collect();
                    let line_y = match (others.get(to), others.last()) {
                        (Some(r), _) => r.top(),
                        (None, Some(r)) => r.bottom(),
                        _ => rows[from].top(),
                    };
                    if grip_released.is_none() && to != from {
                        skin.paint_drop_line(ui.painter(), rows[0].left(), rows[0].right(), line_y);
                    }
                    if grip_released.is_some() && to != from {
                        st.push(Action::QueueMove { session: sid.to_owned(), from, to, text: queued[from].clone() });
                    }
                }
                st.queue_drag = grip_dragging.map(|from| QueueDrag { sid: sid.to_owned(), from });
            }
        }
    });
    skin.paint_card_edge(ui.painter(), frame.response.rect);
}

/// サーバー（PC 側）が預かっている文のカード（caps `srvq`・どの端末が預けた物も・並びの順）。1件1行: 文の頭・様子（後で送ります・送信中…・
/// 送れませんでした（訳））・「今すぐ送信」（サーバーが今すぐ送れると言った時だけ）・「編集」（入力欄へ戻して預かりから外す）・「キャンセル」。並べ替えは無い（サーバーの順）。
/// 空なら何も描かない。押した物は `Action`（`SrvQueueCancel`・`SrvQueueNow`）を積むだけ（訳はサーバーの `qed` で帯に出る）。
pub(super) fn show_srv(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, sid: &str, items: &[SrvQueued], can: bool) {
    if items.is_empty() {
        return;
    }
    let frame = skin.queue_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        let title = tf("queue.srv_title", &[("n", &(items.len()).to_string())]);
        if skin.windowed() {
            skin.card_title(ui, &title);
            ui.add(egui::Label::new(RichText::new(t("queue.srv_hint")).small().color(skin.text_muted)).truncate());
        } else {
            ui.add(egui::Label::new(RichText::new(title).small().color(skin.text_muted)).truncate());
        }
        let row_h = skin.hit();
        let mut draw_rows = |ui: &mut egui::Ui| {
            for q in items {
                ui.push_id(("srvq", &q.id), |ui| {
                    let (row, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), row_h), Sense::hover());
                    let mut cell = ui.new_child(egui::UiBuilder::new().max_rect(row).layout(egui::Layout::left_to_right(egui::Align::Center)));
                    cell.spacing_mut().item_spacing.x = skin.sp(2.0);
                    let act = can && !q.sending;
                    // 止めるボタンで止めた会話の預かり（held）は「今すぐ送る」と「キャンセル」だけ・ほかは「今すぐ送信」（今すぐ送れる時）・「編集」・「キャンセル」
                    let icons = if q.held { 2.0 } else { 2.0 + f32::from(u8::from(q.can_now)) };
                    let close_w = if q.can_close { text_button_w(&cell, t("queue.srv_close_send")) + 4.0 } else { 0.0 };
                    let icons_w = icons * skin.hit().max(super::skin::ICON_TILE) + 2.0 * 2.0 + close_w;
                    let text_w = (cell.available_width() - icons_w - 4.0).max(40.0);
                    cell.allocate_ui_with_layout(egui::vec2(text_w, row_h), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.set_min_size(egui::vec2(text_w, row_h));
                        let color = if q.failed || q.stale { skin.st_wait_text } else if q.sending { skin.text_faint } else { skin.text_main };
                        // 待っている物は文だけ（見出しが「後で送ります」）・送信中と送れなかった物は様子を頭に
                        // （今すぐ送信できない考え中の会話の待ちも訳を頭に＝「作業中は差し込めないため、区切りで PC が送信します」）
                        // 知らない語の訳は、語を乗せた時の説明だけに出す（`words::unk`）
                        let (note, code) = (q.note.as_str(), crate::bridge::words::code_of(&q.note));
                        let line = if q.failed || q.sending || q.held || q.stale || q.note == crate::bridge::words::srvq_later() { format!("{note} {}", first_line(&q.text)) } else { first_line(&q.text).to_owned() };
                        let hover = match code {
                            Some(c) => tf("status.notice_code_hover", &[("code", &c)]),
                            None => note.to_owned(),
                        };
                        ui.add(egui::Label::new(RichText::new(line).color(color)).truncate()).on_hover_text(hover);
                    });
                    for b in order::QUEUE_PC {
                        match b {
                            QueueBtn::Edit => {
                                if !q.held && skin.icon_tile(&mut cell, act, None, Icon::Pencil, &tf("queue.srv_edit_label", &[("text", &(head(&q.text)).to_string())])).on_hover_text(t("queue.srv_edit_hover")).clicked() {
                                    st.push(Action::SrvQueueCancel { session: sid.to_owned(), id: q.id.clone(), edit: true });
                                }
                            }
                            // PC で画面（ダイアログ）が開いて待っている預かり: サーバーに閉じてもらって送る（caps `clidlg`）
                            QueueBtn::CloseSend => {
                                if q.can_close && skin.btn(&mut cell, act, t("queue.srv_close_send"), BtnRole::Primary).on_hover_text(t("queue.srv_close_hover")).clicked() {
                                    st.push(Action::SrvQueueClose { session: sid.to_owned() });
                                }
                            }
                            // 止めた会話の預かりは再開・ほかは今すぐ送る（サーバーが送れると言った時だけ）
                            QueueBtn::Now => {
                                if q.held {
                                    if skin.icon_tile(&mut cell, act, None, Icon::Bolt, &tf("queue.now_label", &[("text", &(head(&q.text)).to_string())])).on_hover_text(t("queue.srv_resume_hover")).clicked() {
                                        st.push(Action::SrvQueueGo { session: sid.to_owned(), id: q.id.clone() });
                                    }
                                } else if q.can_now && skin.icon_tile(&mut cell, act, None, Icon::Bolt, &tf("queue.srv_now_label", &[("text", &(head(&q.text)).to_string())])).on_hover_text(t("queue.srv_now_hover")).clicked() {
                                    st.push(Action::SrvQueueNow { session: sid.to_owned(), id: q.id.clone() });
                                }
                            }
                            QueueBtn::Remove => {
                                if skin.icon_tile(&mut cell, act, None, Icon::Close, &tf("queue.srv_cancel_label", &[("text", &(head(&q.text)).to_string())])).on_hover_text(t("queue.srv_cancel_hover")).clicked() {
                                    st.push(Action::SrvQueueCancel { session: sid.to_owned(), id: q.id.clone(), edit: false });
                                }
                            }
                        }
                    }
                });
            }
        };
        if items.len() as f32 > SHOW_ROWS {
            skin.scroll(ui, egui::ScrollArea::vertical().id_salt(("srvq_rows", sid)).max_height(row_h * SHOW_ROWS).auto_shrink([false, true]), |ui| draw_rows(ui));
        } else {
            draw_rows(ui);
        }
    });
    skin.paint_card_edge(ui.painter(), frame.response.rect);
}

/// 文字のボタンの幅（字の幅＋左右の余白）。行の字の置き場を先に決めるのに使う。
fn text_button_w(ui: &egui::Ui, text: &str) -> f32 {
    let font = egui::TextStyle::Button.resolve(ui.style());
    ui.painter().layout_no_wrap(text.to_owned(), font, ui.visuals().text_color()).size().x + 2.0 * ui.spacing().button_padding.x + 2.0
}

/// 文の1行目（改行より前）。
fn first_line(text: &str) -> &str {
    text.lines().next().unwrap_or("")
}

/// 読み上げ・ホバーに使う文の頭（20 字まで）。
fn head(text: &str) -> String {
    let one: String = first_line(text).chars().take(20).collect();
    if first_line(text).chars().count() > 20 { format!("{one}…") } else { one }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_drop_index_counts_the_other_rows_above_the_pointer() {
        let mids = [10.0, 50.0, 90.0];
        // 先頭の行を、真ん中の行と下の行の間へ
        assert_eq!(drop_index(&mids, 0, 70.0), 1);
        assert_eq!(drop_index(&mids, 0, 5.0), 0, "自分より上へ戻しても同じ番");
        assert_eq!(drop_index(&mids, 0, 500.0), 2, "一番下より下は最後の番");
        // 最後の行を一番上へ
        assert_eq!(drop_index(&mids, 2, 0.0), 0);
        assert_eq!(drop_index(&mids, 2, 30.0), 1);
        // 真ん中の行は、自分の中心の位置のままなら動かない
        assert_eq!(drop_index(&mids, 1, 50.0), 1);
    }

    #[test]
    fn the_head_is_the_first_line_cut_at_twenty_characters() {
        assert_eq!(head("短い"), "短い");
        assert_eq!(head("一行目\n二行目"), "一行目");
        assert_eq!(head(&"あ".repeat(25)), format!("{}…", "あ".repeat(20)));
    }
}
