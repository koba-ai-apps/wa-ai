//! 会話の呼び名（Wa-Ai の表示だけ・約束の 9）の「名前を変更…」の小ウィンドウ。右クリックの項目から開き、決めると `Action::SetAlias`（空＝呼び名を消して本当の名前に戻す）。
//! 会話そのものの名前は変えない（一覧と頭に出す名前だけ）。サーバーが caps `alias` を言わない PC の会話には出さない（`Session::can_alias`）。

use super::order::{self, Choice, Confirm};
use super::skin::{BtnRole, Edge, Skin};
use super::UiState;
use crate::model::{Action, Model};
use eframe::egui::{self, Key, RichText, TextEdit};
use pc_core::i18n::t;

/// 開いている小ウィンドウの状態。
pub(crate) struct AliasDialog {
    pub session: String,
    pub text: String,
    pub focus: bool,
}

impl UiState {
    /// 「名前を変更…」を開く（今の呼び名・無ければ空から）。
    pub(super) fn open_alias(&mut self, s: &crate::model::Session) {
        self.alias_dialog = Some(AliasDialog { session: s.id.clone(), text: s.alias.clone().unwrap_or_default(), focus: true });
    }
}

/// 小ウィンドウを描く（開いている時だけ）。会話が一覧から消えた・呼び名を付けられなくなった時は閉じる。
pub(super) fn show_dialog(ctx: &egui::Context, skin: &Skin, model: &Model, st: &mut UiState) {
    let Some(mut d) = st.alias_dialog.take() else { return };
    let Some(s) = model.session(&d.session).filter(|s| s.can_alias) else { return };
    let composing = st.composing;
    let mut decided: Option<Option<String>> = None;
    let mut close = false;
    let m = egui::Modal::new(egui::Id::NULL.with("alias_dialog")).frame(egui::Frame::NONE).show(ctx, |ui| {
        ui.set_width(340.0);
        skin.show_framed(ui, skin.dock_card_frame(), Edge::Raised, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(t("alias.dlg_title")).strong().color(skin.text_main));
            ui.add_space(skin.sp(8.0));
            ui.label(RichText::new(t("alias.label")).small().color(skin.text_faint));
            let r = skin.touch(ui, |ui| skin.text_field(ui, true, TextEdit::singleline(&mut d.text).id_salt("alias_name").hint_text(shown_real(s)).char_limit(pc_core::proto::ALIAS_MAX).desired_width(f32::INFINITY).align(egui::Align2::LEFT_CENTER)));
            if d.focus {
                r.request_focus();
                d.focus = false;
            }
            ui.add(egui::Label::new(RichText::new(t("alias.dlg_note")).small().color(skin.text_faint)).wrap());
            ui.add_space(skin.sp(10.0));
            let enter = r.lost_focus() && !composing && ui.input(|i| i.key_pressed(Key::Enter));
            ui.horizontal(|ui| {
                let choice = order::confirm_row(ui, skin, Confirm { id: egui::Id::NULL.with("alias_dialog"), cancel: t("common.cancel"), cancel_role: BtnRole::Normal, run: t("alias.dlg_ok"), run_role: BtnRole::Primary, can_run: true, danger: false, esc: false });
                if choice == Some(Choice::Run) || enter {
                    let name = d.text.trim();
                    decided = Some((!name.is_empty()).then(|| name.to_owned()));
                }
                if choice == Some(Choice::Cancel) {
                    close = true;
                }
            });
        });
    });
    if let Some(alias) = decided {
        st.push(Action::SetAlias { session: d.session.clone(), alias });
        return;
    }
    if !(close || m.should_close()) {
        st.alias_dialog = Some(d);
    }
}

/// 欄の薄い字: 本当の名前（空にすると、これに戻る）。
fn shown_real(s: &crate::model::Session) -> String {
    super::display_title(&s.title)
}
