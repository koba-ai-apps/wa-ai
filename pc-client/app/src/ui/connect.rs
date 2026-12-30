//! 「はじめに」の画面（登録が 0 台の公開のビルドで最初に出す）と、設定の「連携」のまとまり。中身の行は同じ物を使う。
//! 行: この PC とつなぐ・スマホを連携・ほかの PC をつなぐ・外出先でも使う（Tailscale）。
//! ここは描いて頼み（`pairing::Request`）を積むだけ（動かすのは `pairing`）。押さない限り何もつながない。

use super::UiState;
use super::settings::{COLUMN_MAX, block, divider, group, hint, label};
use super::skin::{BtnRole, Skin};
use crate::model::Model;
use crate::pairing::{Request, TAILSCALE_URL};
use eframe::egui::{self, Color32, RichText};
use pc_core::i18n::{t, tf};

/// 「はじめに」の画面（真ん中の全面）。「あとで」（何か済んでいれば「閉じる」）か Esc で閉じる。
pub(super) fn welcome(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState) {
    let mut close = st.pending_link.is_none() && ui.input(|i| i.key_pressed(egui::Key::Escape));
    let mut body = |ui: &mut egui::Ui, st: &mut UiState| {
        let view_h = ui.available_height();
        skin.scroll(ui, skin.vscroll().id_salt("welcome").auto_shrink([false, false]), |ui| {
            let avail = ui.available_width();
            let w = avail.min(COLUMN_MAX);
            // 中身がウィンドウより低い時は上下の中央に置く（高い時は上から＝今までどおり送れる）。高さは描くまで分からないので前の回の値で置き、
            // 違った回は捨てて描き直す（`request_discard`＝ずれた画像を見せない）
            let key = ui.id().with("content_h");
            let seen: Option<f32> = ui.data(|d| d.get_temp(key));
            ui.add_space(seen.map_or(0.0, |h| ((view_h - h) / 2.0).floor().max(0.0)));
            let shown = ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(((avail - w) / 2.0).max(0.0));
                ui.vertical(|ui| {
                    ui.set_width(w);
                    groups(ui, skin, model, st, true);
                    ui.add_space(skin.sp(12.0));
                    let done = st.pairing.this_pc(model) || st.pairing.other_pcs(model) || st.pairing.status.is_some_and(|s| s.phone);
                    if skin.btn(ui, true, if done { t("pair.close") } else { t("pair.later") }, BtnRole::Normal).clicked() {
                        close = true;
                    }
                    ui.add_space(skin.sp(12.0));
                });
            });
            let h = shown.response.rect.height();
            if seen.is_none_or(|before| (before - h).abs() > 0.5) {
                ui.data_mut(|d| d.insert_temp(key, h));
                ui.ctx().request_discard("はじめにの中身の高さが変わった");
                ui.ctx().request_repaint();
            }
        });
    };
    if skin.windowed() {
        skin.window_with_bar(ui, |ui| skin.page_title(ui, t("pair.welcome")), |ui| body(ui, st));
    } else {
        ui.vertical_centered(|ui| skin.title_strip(ui, |ui| skin.page_title(ui, t("pair.welcome"))));
        ui.add_space(skin.sp(6.0));
        body(ui, st);
    }
    if close {
        st.welcome_open = false;
    }
}

/// 設定の「連携」のまとまり（「この PC とつなぐ」は、まだつないでいない時だけ）。「はじめに」では手順の番号（1・2・3）が付く。
pub(super) fn groups(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState, welcome: bool) {
    st.pairing_drawn = true;
    let server = st.pairing.status.map(|s| s.server);
    let missing = server == Some(false);
    let this_pc = st.pairing.this_pc(model);
    group(ui, skin, t("pair.group"), |ui| {
        let show_pc = welcome || !this_pc;
        if show_pc {
            step(ui, skin, welcome.then_some(1), |ui| {
                if this_pc {
                    // 番号の右の行なので、ボタンの行と同じ高さにする（`this_pc` のこの行は「はじめに」だけに出る）
                    ui.scope(|ui| {
                        ui.spacing_mut().interact_size.y = first_row_h(ui, skin);
                        done_line(ui, skin, t("pair.pc_btn"));
                    });
                } else {
                    let busy = st.pairing.busy_pc;
                    let text = if busy { t("pair.pc_busy") } else { t("pair.pc_btn") };
                    if skin.btn(ui, !busy && !missing, text, BtnRole::Primary).clicked() {
                        st.request_pairing(Request::ThisPc);
                    }
                }
                hint(ui, skin, t("pair.pc_desc"));
                if missing && !this_pc {
                    no_server(ui, skin, true);
                }
                note(ui, skin, st.pairing.pc_note.as_ref());
            });
            divider(ui, skin);
        }
        step(ui, skin, welcome.then_some(2), |ui| {
            let busy = st.pairing.busy_phone;
            let text = if busy { t("pair.phone_busy") } else { t("pair.phone_btn") };
            done_row(ui, |ui| {
                if skin.btn(ui, !busy && !missing, text, BtnRole::Normal).clicked() {
                    st.request_pairing(Request::Phone);
                }
                if st.pairing.status.is_some_and(|s| s.phone) {
                    done_mark(ui, skin);
                }
            });
            hint(ui, skin, t("pair.phone_desc"));
            if missing {
                // 入れ方は上の行で言っていれば繰り返さない
                no_server(ui, skin, !(show_pc && !this_pc));
            }
            note(ui, skin, st.pairing.phone_note.as_ref());
        });
        divider(ui, skin);
        step(ui, skin, welcome.then_some(3), |ui| {
            done_row(ui, |ui| {
                if skin.btn(ui, true, t("pair.others_btn"), BtnRole::Normal).clicked() {
                    st.request_pairing(Request::Hosts);
                }
                if st.pairing.other_pcs(model) {
                    done_mark(ui, skin);
                }
            });
            hint(ui, skin, t("pair.others_desc"));
            let busy = st.enroll_busy;
            let mut connect = None;
            if let Some(hosts) = st.pairing.hosts.as_mut() {
                if hosts.is_empty() {
                    hint(ui, skin, t("pair.others_none"));
                } else {
                    for (name, on) in hosts.iter_mut() {
                        skin.touch(ui, |ui| ui.checkbox(on, name.as_str()));
                    }
                    let picked: Vec<String> = hosts.iter().filter(|(_, on)| *on).map(|(n, _)| n.clone()).collect();
                    let text = if busy { t("pair.pc_busy") } else { t("pair.others_go") };
                    if skin.btn(ui, !busy && !picked.is_empty(), text, BtnRole::Primary).clicked() {
                        connect = Some(picked);
                    }
                }
            }
            if let Some(hosts) = connect {
                st.request_pairing(Request::Connect(hosts));
            }
            // 結果の行（設定の画面では下の「PC の自動登録」が出す）
            if welcome {
                for l in &st.enroll_lines {
                    hint(ui, skin, l);
                }
            }
        });
    });
    group(ui, skin, t("pair.away"), |ui| {
        block(ui, skin, |ui| match st.pairing.status {
            None => hint(ui, skin, t("pair.checking")),
            Some(s) if s.tailscale => hint(ui, skin, t("pair.ts_ready")),
            Some(_) => {
                hint(ui, skin, t("pair.ts_missing"));
                if skin.btn_wrap(ui, true, t("pair.ts_get"), BtnRole::Normal).clicked() {
                    st.pending_link = Some(TAILSCALE_URL.to_owned());
                }
            }
        });
    });
}

/// 手順の数（番号の列の幅をそろえるのに使う）。
const STEPS: usize = 3;

/// 手順の1行目（ボタンの行）の高さ。番号と済んだ行の字を、ボタンと中央でそろえる（字を大きくするとボタンは `hit()` より高くなる）。
fn first_row_h(ui: &egui::Ui, skin: &Skin) -> f32 {
    let pad = ui.spacing().button_padding.y.max(if skin.double_edge() { 4.0 } else { 0.0 });
    (ui.text_style_height(&egui::TextStyle::Button) + 2.0 * pad).max(skin.hit())
}

/// 手順の1つのブロック。番号があれば（「はじめに」）左の列に番号（1行目のボタンと高さの中央をそろえる）、中身は右の列。
fn step(ui: &mut egui::Ui, skin: &Skin, n: Option<usize>, add: impl FnOnce(&mut egui::Ui)) {
    block(ui, skin, |ui| {
        let Some(n) = n else { return add(ui) };
        // 列の幅は一番広いカードに合わせる（字の幅の違いで、右の列の左端がずれないように）。カードは列の中で左右の中央
        let col = (1..=STEPS).map(|i| skin.pane_badge_width(ui, i)).fold(0.0, f32::max);
        let size = egui::vec2(col, first_row_h(ui, skin));
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(size, egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let side = (col - skin.pane_badge_width(ui, n)) / 2.0;
                ui.add_space(side);
                skin.pane_badge(ui, n, true, &n.to_string());
                ui.add_space(side);
            });
            ui.add_space(skin.sp(10.0));
            ui.vertical(add);
        });
    });
}

fn done_mark(ui: &mut egui::Ui, skin: &Skin) {
    ui.label(RichText::new(t("pair.done")).strong().color(skin.success));
}

/// ボタン（か名前）と「済み」の行。「済み」は標準の隙間だけ離す（はじめにも設定も、左の余白を作るために `item_spacing.x` が 0 のまま届く）。
fn done_row(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = ui.ctx().global_style().spacing.item_spacing.x;
        add(ui);
    });
}

/// 済んだ行: 名前と「済み」。
fn done_line(ui: &mut egui::Ui, skin: &Skin, name: &str) {
    done_row(ui, |ui| {
        label(ui, skin, name);
        done_mark(ui, skin);
    });
}

fn no_server(ui: &mut egui::Ui, skin: &Skin, how: bool) {
    line(ui, t("pair.no_server"), skin.danger);
    if how {
        hint(ui, skin, &tf("pair.no_server_how", &[("file", crate::consts::CURRENT.server_installer)]));
    }
}

fn note(ui: &mut egui::Ui, skin: &Skin, n: Option<&(String, bool)>) {
    if let Some((text, ok)) = n {
        line(ui, text, if *ok { skin.success } else { skin.danger });
    }
}

fn line(ui: &mut egui::Ui, text: &str, color: Color32) {
    ui.add(egui::Label::new(RichText::new(text).small().color(color)).wrap());
}
