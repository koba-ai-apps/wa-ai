//! PC のターミナル（PowerShell）を右のサイドバーの「ターミナル」のタブに出す画面（サーバーの口 `term2`・スマホの「⋯」→「ターミナル」と同じ考え）。
//! 前は画面全体に重ねたパネル・「ターミナルで開く」は PC の画面の別のウィンドウだった。
//!
//! - 端末は一度に 1 つ。枠・上下の段・外のウィンドウの 2 か所以上で「ターミナル」のタブを開いていても、出すのは 1 か所＝最後にボタンを押した枠
//!   （`TermPanel::home`）。その枠がタブを出していなければ、先に描いた所（`UiState::term_drawn`）。
//! - 「ターミナルで開く」（会話の続き）も、サーバーが `tconv` を言う PC ではここで開く（`open_conv_term`・言わなければ今まで通り別のウィンドウ）。
//!   端末が開いている間は、閉じてよいか聞いてから替える（`TermPanel::next`）。
//! - サイドバーを閉じる・タブを替える・会話を替える・設定を開いても閉じない（裏で続く）。ウィンドウが狭くてサイドバーを出せない時だけ、押した時に重ねたパネルで出す（`TermPanel::over`・「隠す」で消える）。
//!
//! - 開くのは会話の頭の右の「ターミナル」のボタン（サーバーが `term2` を言う PC がある時だけ出る＝`Model::term_pcs`）。
//! - 開く前に本人の確かめ（Windows Hello・使えなければ確認のボタンを 2 回押す）。確かめは main が呼ぶ（`take_term_verify`→`term_verified`）。
//! - 出すもの: PC の選び・注意の一言・出力（等幅・PowerShell の色つき・カーソルは反転・背景と文字の色は設定の「ターミナルの配色」）・「Ctrl+C（中断）」・
//!   「1 行ずつ入力」（入れると入力欄と「送信」＝最後に Enter）・✕（PC の端末も閉じる）。
//! - 直接入力:
//!   出力の欄をクリックするとフォーカスが付き、打ったキーを 1 つずつそのまま送る（`take_keys`・↑ の履歴・Ctrl+R の逆検索・Tab の補完・←→ の行の直し）。
//!   矢印・Ctrl＋字・Tab・Esc は VT の印（`pc_core::keys`）・日本語は IME で確定した字だけ送る（変換中の字は下の行に出す）。
//!   Ctrl+C は中断・Ctrl+Shift+C は選んだ字のコピー・Ctrl+V と Ctrl+Shift+V は貼り付け（相手が頼めば ESC[200~ で囲む・128KB まで）。
//! - 打った字はここ（`TermPanel::input`）と core のメモリだけ（ファイル・下書きの保存・帯に出さない）。
//! - 閉じるのは ✕ だけ（PC の端末も閉じる）。会話とは別（会話を替えても閉じない）・直接入力の間の Esc は PC へ送る（「1 行ずつ入力」の欄ではフォーカスを外すだけ）。
//!   つながりが切れた・最小化した・画面をロックした・PC が一覧から消えた時は bridge が「閉じました」にする（出力は残す）。
//! - 「1 行ずつ入力」の欄の Ctrl+C: 選んだ字が無ければ中断（`\x03`）・選んでいればコピー。欄の大きさ（列・行）が変わったら `tsize`（開いている間）。

use super::order::{self, Choice, Confirm};
use super::{SideTab, UiState};
use super::skin::{BtnRole, Skin, term_rgb as rgb};
use crate::hello::Verdict;
use crate::model::{Action, Model, TermState};
use pc_core::i18n::{t as tr, tf};
use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{self, RichText};
use pc_core::keys::{self, Key as VtKey, Mods};
use pc_core::screen::{Attr, Span, Theme};

/// 確認のボタンの 1 回目と 2 回目の間（これより早い 2 回目はダブルクリックとみなして数えない・秒）。
pub const CONFIRM_GAP: f64 = 0.5;
/// 欄の大きさがまだ分からない時の列・行。
const COLS_DEFAULT: u16 = 80;
const ROWS_DEFAULT: u16 = 30;
/// これより狭い所では、下のボタンの字を短くする（点・英語でも 2 つ並ぶように）。
const NARROW_W: f32 = 320.0;

/// 出力の欄（直接入力のフォーカスを持つ所）の id。
pub(crate) fn screen_id() -> egui::Id {
    egui::Id::NULL.with("term_screen")
}

/// 重ねた画面の今の段。
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Step {
    /// 本人の確かめ中（Windows Hello の答え待ち）。
    Verifying,
    /// Windows Hello が使えない＝確認のボタンを 2 回押す（1 回目を押した時刻＝egui の秒）。
    Confirm(Option<f64>),
    /// 確かめを通らなかった（訳）。
    Refused(String),
    /// 確かめが済んだ（`sent`＝サーバーへ開くのを頼んだ）。様子は `Model::term`。
    Opened { sent: bool },
}

/// 重ねた画面（開いている間だけ `UiState::term` に Some）。
#[derive(Clone, Debug)]
pub(crate) struct TermPanel {
    pub pc_id: String,
    pub step: Step,
    /// 「1 行ずつ入力」の欄の字（保存しない）。
    pub input: String,
    /// 次の描きでフォーカスを当てる（直接入力なら出力の欄・「1 行ずつ入力」なら入力欄）。
    focus: bool,
    /// 最後に頼んだ列・行の数（開いた時・`tsize`）。欄の大きさから出した数と違えば `TermResize` を積む。
    cols: u16,
    rows: u16,
    /// 「1 行ずつ入力」の欄を使う（既定は直接入力）。
    pub line_mode: bool,
    /// IME で変換中の字（確定するまで送らない・下の行に出す）。
    preedit: String,
    /// 次の描きで出力を一番下へ（打った時）。
    snap: bool,
    /// この端末で続ける会話（無ければふつうの PowerShell）。
    pub conv: Option<String>,
    /// 端末が開いている間に押された「ターミナルで開く」（PC・会話）。閉じてよいか聞いている間だけ Some。
    pub next: Option<(String, String)>,
    /// サイドバーを出せない狭いウィンドウで押された＝重ねたパネルで出す（サイドバーが出せる幅になれば倒す）。
    over: bool,
    /// 出す枠（最後に「ターミナル」「ターミナルで開く」を押した枠の番）。
    home: Option<u64>,
}

impl UiState {
    /// 「ターミナル」のボタン: サイドバーの「ターミナル」のタブを出し、開いていなければ本人の確かめから始める。
    /// PC は `prefer`（見ている会話の PC）が使えればそれ・無ければ使える最初の PC。
    pub fn open_term(&mut self, model: &Model, prefer: &str) {
        if self.term_busy(model) {
            return self.reveal_term();
        }
        let Some(pc) = model.term_pcs.iter().find(|p| *p == prefer).or(model.term_pcs.first()).cloned() else { return };
        self.start_term(model, pc, None);
    }

    /// 「ターミナルで開く」: その会話の続きをサイドバーのターミナルで開く。サーバーが `tconv` を言わない PC は今まで通り PC の画面の別のウィンドウ。
    pub fn open_conv_term(&mut self, model: &Model, sid: &str, pc_id: &str) {
        if !model.term_conv_pcs.iter().any(|p| p == pc_id) {
            return self.push(Action::OpenTerminal { session: sid.to_owned(), pc_id: pc_id.to_owned() });
        }
        if self.term_busy(model) {
            if let Some(t) = self.term.as_mut() {
                let same = t.pc_id == pc_id && t.conv.as_deref() == Some(sid);
                t.next = (!same).then(|| (pc_id.to_owned(), sid.to_owned())); // 動いている命令を黙って止めない＝聞いてから
            }
            return self.reveal_term();
        }
        self.start_term(model, pc_id.to_owned(), Some(sid.to_owned()));
    }

    /// 端末が開いている（開きかけ・本人の確かめの途中も）か。閉じた訳・確かめを通らなかった訳を出しているだけなら偽。
    fn term_busy(&self, model: &Model) -> bool {
        self.term.as_ref().is_some_and(|t| match &t.step {
            Step::Verifying | Step::Confirm(_) | Step::Opened { sent: false } => true,
            Step::Refused(_) => false,
            Step::Opened { sent: true } => !model.term.as_ref().is_some_and(|v| v.pc_id == t.pc_id && matches!(v.state, TermState::Closed(_))),
        })
    }

    /// 今の枠のサイドバーを開いて「ターミナル」のタブを出す（サイドバーを出せない狭いウィンドウでは重ねたパネル）。
    fn reveal_term(&mut self) {
        if !(self.side_two && self.tab2 == SideTab::Shell) {
            self.tab = SideTab::Shell;
        }
        self.side_open = true;
        // 外のウィンドウのサイドバーはいつも出せる（狭ければウィンドウいっぱい）
        let narrow = !self.side_fits && !matches!(self.cur_slot, Some(super::panes::Slot::Float(_)));
        let here = self.cur_uid();
        let mut moved = false;
        if let Some(t) = self.term.as_mut() {
            t.focus = true;
            t.over = narrow;
            moved = t.home != here;
            t.home = here;
        }
        if moved && self.drawer_w < super::TERM_SIDE_W {
            // 自動で広げた幅は覚えない（panes.json には手で決めた幅を書く）
            self.drawer_kept.get_or_insert(self.drawer_w);
            self.drawer_w = super::TERM_SIDE_W;
        }
    }

    /// 端末を新しく始める（前の物は閉じる）。本人の確かめが済んでから開く。
    fn start_term(&mut self, model: &Model, pc: String, conv: Option<String>) {
        self.close_term();
        self.term = Some(TermPanel {
            pc_id: pc.clone(),
            step: Step::Verifying,
            input: String::new(),
            focus: true,
            cols: 0,
            rows: 0,
            line_mode: false,
            preedit: String::new(),
            snap: false,
            conv,
            next: None,
            over: false,
            home: None,
        });
        self.reveal_term();
        self.term_verify = Some(tf("term.verify_note", &[("pc", &self.pc_label(model, &pc))]));
    }

    /// 本人の確かめを頼まれていれば、確かめのウィンドウに出す一言（main が取って Windows Hello を呼ぶ・走っている確かめがある間は取らない）。
    pub fn take_term_verify(&mut self) -> Option<String> {
        self.term_verify.take()
    }

    /// 本人の確かめの答え（main が渡す）。画面が閉じていれば捨てる。
    /// まだ取られていない新しい頼みがある（確かめの最中に閉じて開き直した・PC を替えた）＝この答えは前の頼みの物なので捨てる。
    pub fn term_verified(&mut self, v: Verdict) {
        if self.term_verify.is_some() {
            return;
        }
        let Some(t) = self.term.as_mut() else { return };
        if t.step != Step::Verifying {
            return;
        }
        t.step = match v {
            Verdict::Verified => Step::Opened { sent: false },
            Verdict::Unavailable => Step::Confirm(None),
            Verdict::Refused(why) => Step::Refused(why),
        };
    }

    /// 重ねた画面を閉じる（開いていれば PC の端末も閉じる）。
    pub fn close_term(&mut self) {
        if let Some(t) = self.term.take() {
            if matches!(t.step, Step::Opened { sent: true }) {
                self.push_quiet(Action::TermClose { pc_id: t.pc_id });
            }
        }
        self.term_verify = None;
    }

    /// 頼みを1つ積む（帯に出さない＝ターミナルへ打った字を画面の下に出さない）。
    pub(crate) fn push_quiet(&mut self, action: Action) {
        self.actions.push(action);
    }

    /// 別の PC へ替える（開いていれば閉じて、確かめからやり直す）。
    fn switch_term_pc(&mut self, model: &Model, pc: String) {
        self.start_term(model, pc, None);
    }
}

/// egui のキー → ターミナルの特別なキー。
fn vt_key(k: egui::Key) -> Option<VtKey> {
    use egui::Key as K;
    Some(match k {
        K::ArrowUp => VtKey::Up,
        K::ArrowDown => VtKey::Down,
        K::ArrowLeft => VtKey::Left,
        K::ArrowRight => VtKey::Right,
        K::Home => VtKey::Home,
        K::End => VtKey::End,
        K::PageUp => VtKey::PageUp,
        K::PageDown => VtKey::PageDown,
        K::Insert => VtKey::Insert,
        K::Delete => VtKey::Delete,
        K::Escape => VtKey::Esc,
        K::Tab => VtKey::Tab,
        K::Enter => VtKey::Enter,
        K::Backspace => VtKey::Backspace,
        K::F1 => VtKey::F(1),
        K::F2 => VtKey::F(2),
        K::F3 => VtKey::F(3),
        K::F4 => VtKey::F(4),
        K::F5 => VtKey::F(5),
        K::F6 => VtKey::F(6),
        K::F7 => VtKey::F(7),
        K::F8 => VtKey::F(8),
        K::F9 => VtKey::F(9),
        K::F10 => VtKey::F(10),
        K::F11 => VtKey::F(11),
        K::F12 => VtKey::F(12),
        _ => return None,
    })
}

/// Ctrl と押したキーの字（英字・空白・[ \ ] / -）。Ctrl つきの時は egui が字（`Event::Text`）を出さないのでキーから取る。
fn ctrl_key(k: egui::Key) -> Option<char> {
    use egui::Key as K;
    match k {
        K::Space => Some(' '),
        K::OpenBracket => Some('['),
        K::Backslash => Some('\\'),
        K::CloseBracket => Some(']'),
        K::Slash => Some('/'),
        _ => {
            let n = k.name();
            let mut it = n.chars();
            match (it.next(), it.next()) {
                (Some(c), None) if c.is_ascii_alphabetic() => Some(c.to_ascii_lowercase()),
                _ => None,
            }
        }
    }
}

/// 出力の欄にフォーカスがある間、このコマのキー・字・貼り付けを取って PC へ送る（毎コマの始め・ほかのショートカットより先に呼ぶ）。
/// 取った分は事象の列から外す（Ctrl+B・Ctrl+O・Ctrl+N 等の画面のショートカットにも、会話のキーの読み進めにも渡さない）。
/// Ctrl+Shift+C は選んだ字のコピー（egui のコピーの事象に替えて残す）・Ctrl+Shift+V は貼り付けを頼む（次のコマに貼り付けの事象が来る）。
pub(super) fn take_keys(ctx: &egui::Context, model: &Model, st: &mut UiState) {
    let Some(t) = st.term.as_ref() else { return };
    if t.line_mode || !matches!(t.step, Step::Opened { sent: true }) || !ctx.memory(|m| m.has_focus(screen_id())) {
        return;
    }
    let Some(view) = model.term.as_ref().filter(|v| v.pc_id == t.pc_id && v.state == TermState::Open) else { return };
    let (modes, pc_id) = (view.modes, t.pc_id.clone());
    let mut preedit = t.preedit.clone();
    let mut send = String::new();
    let (mut copy, mut paste_req, mut too_long) = (false, false, false);
    ctx.input_mut(|i| {
        let now = i.modifiers;
        i.events.retain(|e| match e {
            egui::Event::Text(s) => {
                if preedit.is_empty() {
                    send.push_str(&keys::typed(s, false, now.alt && !now.ctrl));
                }
                false
            }
            egui::Event::Ime(egui::ImeEvent::Preedit { text, .. }) => {
                preedit = text.clone();
                false
            }
            egui::Event::Ime(egui::ImeEvent::Commit(s)) => {
                preedit.clear();
                send.push_str(&keys::typed(s, false, false));
                false
            }
            egui::Event::Ime(_) => false,
            egui::Event::Paste(s) => {
                match keys::paste(s, modes.bracketed_paste) {
                    Some(p) => send.push_str(&p),
                    None => too_long = true,
                }
                false
            }
            // Ctrl+C は中断・Ctrl+X は 0x18（egui はコピー・切り取りの事象にする）。コピーのキー（Copy）だけの時は残す
            egui::Event::Copy if now.ctrl => {
                send.push('\x03');
                false
            }
            egui::Event::Cut if now.ctrl => {
                send.push('\x18');
                false
            }
            egui::Event::Key { key, pressed: true, modifiers, .. } => {
                if !preedit.is_empty() {
                    return false; // 変換中のキーは IME の物
                }
                if modifiers.ctrl && modifiers.shift && matches!(key, egui::Key::C | egui::Key::V) {
                    copy |= *key == egui::Key::C;
                    paste_req |= *key == egui::Key::V;
                    return false;
                }
                let m = Mods { ctrl: modifiers.ctrl, alt: modifiers.alt, shift: modifiers.shift };
                if let Some(k) = vt_key(*key) {
                    send.push_str(&keys::key_seq(k, m, modes.app_cursor));
                    return false;
                }
                if modifiers.ctrl {
                    let Some(c) = ctrl_key(*key).and_then(keys::ctrl_char) else { return true }; // Ctrl+, 等は画面のショートカットへ残す
                    if modifiers.alt {
                        send.push('\x1b');
                    }
                    send.push(c);
                }
                false // 字のキーは字（Event::Text）で送る
            }
            _ => true,
        });
        if copy {
            i.events.push(egui::Event::Copy); // 出力の欄の選んだ字を egui がコピーする
        }
    });
    if paste_req {
        ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
    }
    if let Some(t) = st.term.as_mut() {
        t.preedit = preedit;
        t.snap |= !send.is_empty();
    }
    if too_long {
        st.notice = Some(tf("term.paste_too_long", &[("kb", &(keys::PASTE_MAX / 1024).to_string())]));
    }
    if !send.is_empty() {
        st.push_quiet(Action::TermKeys { pc_id, text: send });
    }
}

/// サイドバーの「ターミナル」のタブの中身。`prefer`＝見ている会話の PC（まだ開いていない時に開く先）。
pub(super) fn side(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState, prefer: Option<&str>) {
    if st.term.is_none() {
        ui.label(RichText::new(tr("term.open_note")).color(skin.text_muted));
        ui.add_space(skin.sp(6.0));
        if skin.btn(ui, !model.term_pcs.is_empty(), tr("term.open"), BtnRole::Normal).clicked() {
            st.open_term(model, prefer.unwrap_or_default());
        }
        return;
    }
    // 端末は 1 つ＝もう描いた所（ほかの枠・上の段・重ねたパネル）や、これから描く枠（最後に押した枠）があればここには出さない（2 か所で描くと大きさを取り合う）
    let home = st.term.as_ref().and_then(|t| t.home);
    let other = home.is_some_and(|h| st.cur_uid() != Some(h) && st.pane_shows_term(h));
    if other || std::mem::replace(&mut st.term_drawn, true) {
        ui.label(RichText::new(tr("term.elsewhere")).color(skin.text_faint));
        return;
    }
    let now = ui.input(|i| i.time);
    if body(ui, skin, model, st, now) {
        st.close_term();
    }
}

/// 狭いウィンドウ（サイドバーを出せない）で「ターミナル」を押した時だけ、画面に重ねて出す（毎フレーム呼ぶ）。
pub(super) fn overlay(ctx: &egui::Context, skin: &Skin, model: &Model, st: &mut UiState) {
    let fits = st.side_fits;
    let Some(t) = st.term.as_mut().filter(|t| t.over) else { return };
    if fits {
        t.over = false; // サイドバーに出る
        return;
    }
    if st.settings_open || std::mem::replace(&mut st.term_drawn, true) {
        return;
    }
    // Esc は入力欄のフォーカスを外すだけ（egui の決まり）＝閉じない。閉じるのは ✕ だけ
    let mut close = false;
    let screen = ctx.content_rect();
    let now = ctx.input(|i| i.time);
    egui::Area::new(egui::Id::NULL.with("term_overlay")).order(egui::Order::Foreground).fixed_pos(screen.min).show(ctx, |ui| {
        // 下の会話を押せないよう全面を取る（押しても閉じない＝打ちかけを失わない）
        let (rect, _) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
        ui.painter().rect_filled(rect, 0.0, skin.scrim());
        let w = (rect.width() * 0.92).min(1100.0);
        let h = (rect.height() * 0.88).min(900.0);
        let at = egui::Rect::from_center_size(rect.center(), egui::vec2(w, h));
        let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(at));
        skin.card_frame().show(&mut inner, |ui| {
            ui.set_min_size(ui.available_size());
            if body(ui, skin, model, st, now) {
                close = true;
            }
        });
    });
    if close {
        st.close_term();
    }
}

/// 中身。✕ が押されたら true。
fn body(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState, now: f64) -> bool {
    let mut close = false;
    let Some(panel) = st.term.clone() else { return false };
    // 頭: 題・PC の選び・✕
    skin.row(ui, |ui| {
        if model.term_pcs.len() < 2 {
            ui.label(RichText::new(st.pc_label(model, &panel.pc_id)).color(skin.text_muted)); // 2 台以上なら右のボタンが今の PC を示す
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if skin.icon_btn(ui, true, "×").on_hover_text(tr("term.close_hover")).clicked() {
                close = true;
            }
            if panel.over && skin.btn(ui, true, tr("term.hide"), BtnRole::Normal).on_hover_text(tr("term.hide_hover")).clicked() {
                if let Some(t) = st.term.as_mut() {
                    t.over = false;
                }
            }
            if model.term_pcs.len() > 1 {
                let mut pick = None;
                for pc in model.term_pcs.iter().rev() {
                    let role = if *pc == panel.pc_id { BtnRole::Primary } else { BtnRole::Normal };
                    if skin.btn(ui, *pc != panel.pc_id, st.pc_label(model, pc), role).on_hover_text(tr("term.switch_hover")).clicked() {
                        pick = Some(pc.clone());
                    }
                }
                if let Some(pc) = pick {
                    st.switch_term_pc(model, pc);
                }
            }
        });
    });
    // 開く前は全部を読ませる・開いた後は 1 行（端末の行を取る・乗せると全文）
    let warn = egui::Label::new(RichText::new(tr("term.warn")).small().color(skin.danger));
    if matches!(panel.step, Step::Opened { .. }) {
        ui.add(warn.truncate()).on_hover_text(tr("term.warn"));
    } else {
        ui.add(warn);
    }
    ui.add_space(skin.sp(6.0));
    if !st.term_busy(model) {
        if let Some(t) = st.term.as_mut() {
            t.next = None; // 聞いている間に端末が閉じた＝聞く事が無い（「もう一度開く」か、もう一度「ターミナルで開く」）
        }
    }
    let Some(panel) = st.term.clone() else { return close };
    if let Some((pc, sid)) = &panel.next {
        ui.label(RichText::new(tr("term.replace_note")).color(skin.text_main));
        skin.row(ui, |ui| {
            let id = egui::Id::NULL.with(("term_replace", pc, sid));
            match order::confirm_row(ui, skin, Confirm { id, cancel: tr("term.replace_no"), cancel_role: BtnRole::Normal, run: tr("term.replace_yes"), run_role: BtnRole::Danger, can_run: true, danger: true, esc: true }) {
                Some(Choice::Run) => st.start_term(model, pc.clone(), Some(sid.clone())),
                Some(Choice::Cancel) => {
                    if let Some(t) = st.term.as_mut() {
                        t.next = None;
                    }
                }
                None => {}
            }
        });
        ui.add_space(skin.sp(6.0));
    }
    let Some(panel) = st.term.clone() else { return close };
    match &panel.step {
        Step::Verifying => {
            ui.label(RichText::new(tr("term.verifying")).color(skin.text_muted));
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
        }
        Step::Confirm(first) => {
            ui.label(RichText::new(tr("term.no_hello")).color(skin.text_muted));
            let (text, role) = if first.is_some() { (tr("term.confirm2"), BtnRole::Danger) } else { (tr("term.confirm1"), BtnRole::Normal) };
            if skin.btn(ui, true, text, role).clicked() {
                if let Some(t) = st.term.as_mut() {
                    t.step = match first {
                        Some(at) if now - at >= CONFIRM_GAP => Step::Opened { sent: false },
                        Some(at) => Step::Confirm(Some(*at)), // ダブルクリックは 1 回に数える
                        None => Step::Confirm(Some(now)),
                    };
                }
            }
        }
        Step::Refused(why) => {
            ui.label(RichText::new(why).color(skin.danger));
            if skin.btn(ui, true, tr("term.verify_again"), BtnRole::Normal).clicked() {
                st.start_term(model, panel.pc_id.clone(), panel.conv.clone());
            }
        }
        Step::Opened { sent } => {
            // 列・行は出力の欄の大きさから（等幅の字 1 つの幅・行の高さで割る）
            let fit = Fit::measure(ui, skin, panel.line_mode);
            let (cols, rows) = (fit.cols, fit.rows);
            let open = model.term.as_ref().is_some_and(|v| v.pc_id == panel.pc_id && v.state == TermState::Open);
            if !sent {
                st.push_quiet(Action::TermOpen { pc_id: panel.pc_id.clone(), conv: panel.conv.clone(), cols, rows });
                if let Some(t) = st.term.as_mut() {
                    t.step = Step::Opened { sent: true };
                    t.cols = cols;
                    t.rows = rows;
                }
            } else if open && (cols, rows) != (panel.cols, panel.rows) {
                // ウィンドウの大きさが変わった（開いている間だけ＝開く前の分は開いた後に合わせる）
                st.push_quiet(Action::TermResize { pc_id: panel.pc_id.clone(), cols, rows });
                if let Some(t) = st.term.as_mut() {
                    t.cols = cols;
                    t.rows = rows;
                }
            }
            screen(ui, skin, model, st, &panel, fit.out_h);
        }
    }
    close
}

/// 出力の欄の大きさと、そこに入る列・行。
struct Fit {
    cols: u16,
    rows: u16,
    /// 出力の欄（枠の外側）の高さ。
    out_h: f32,
}

impl Fit {
    fn measure(ui: &egui::Ui, skin: &Skin, line_mode: bool) -> Fit {
        // 下の行（様子の一言・ボタン・「1 行ずつ入力」の欄）の分を残す
        let line = if line_mode { skin.hit() + ui.spacing().item_spacing.y } else { 0.0 };
        let bottom_h = skin.hit() + line + skin.sp(12.0) + ui.text_style_height(&egui::TextStyle::Small);
        let out_h = (ui.available_height() - bottom_h).max(40.0);
        let font = egui::TextStyle::Monospace.resolve(ui.style());
        let g = ui.painter().layout_no_wrap("0".repeat(10), font, skin.text_main).size();
        let margin = skin.code_well_frame().total_margin().sum();
        let (cols, rows) = keys::grid(ui.available_width() - margin.x - 4.0, out_h - 12.0, g.x / 10.0, g.y).unwrap_or((COLS_DEFAULT, ROWS_DEFAULT));
        Fit { cols, rows, out_h }
    }
}

/// 出力と入力（開くのを頼んだ後）。`out_h`＝出力の欄の高さ（`Fit::measure`）。
fn screen(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState, panel: &TermPanel, out_h: f32) {
    let view = model.term.as_ref().filter(|v| v.pc_id == panel.pc_id);
    let state = view.map(|v| v.state.clone()).unwrap_or(TermState::Opening);
    let id = screen_id();
    let direct = !panel.line_mode && state == TermState::Open;
    let open = !matches!(state, TermState::Closed(_));
    // 出力の欄は設定の「ターミナルの配色」の背景（既定は黒・PC のターミナルと同じ）。スキン・明るさには依らない
    let theme = pc_core::screen::theme(st.term_theme);
    let snap = st.term.as_mut().is_some_and(|t| std::mem::take(&mut t.snap));
    let well = skin.code_well_frame().fill(rgb(theme.bg)).show(ui, |ui| {
        skin.scroll(ui, egui::ScrollArea::both().id_salt("term_out").max_height(out_h - 12.0).min_scrolled_height(out_h - 12.0).stick_to_bottom(true).auto_shrink([false, false]), |ui| {
            let text = view.map(|v| v.text.as_str()).unwrap_or("");
            if text.is_empty() && open {
                // 最初の表示が来るまでの案内（PowerShell の起動だけで約 4 秒・重いプロファイルは数十秒以上）
                ui.label(RichText::new(tr("term.wait_note")).color(rgb(theme.faint())));
            } else {
                let font = egui::TextStyle::Monospace.resolve(ui.style());
                let spans = view.map(|v| v.spans.as_slice()).unwrap_or(&[]);
                let r = ui.add(egui::Label::new(colored(text, spans, theme, font)).extend());
                if snap {
                    r.scroll_to_me(Some(egui::Align::BOTTOM)); // 打った＝一番下へ（上へ戻って読んでいても）
                }
            }
        });
    });
    // 直接入力: 欄をクリックするとフォーカス（字を選ぶ・なぞるは出力の字の選び＝コピー用）。フォーカスの間は Tab・矢印・Esc も欄の物
    let rect = well.response.rect;
    if direct {
        let r = ui.interact(rect, id, egui::Sense::click());
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Terminal, true, tr("term.screen_label")));
        let want = st.term.as_mut().is_some_and(|t| std::mem::take(&mut t.focus));
        if r.clicked() || want {
            r.request_focus();
            ui.ctx().request_repaint();
        }
        if ui.memory(|m| m.has_focus(id)) {
            ui.memory_mut(|m| m.set_focus_lock_filter(id, egui::EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true }));
            ui.painter().rect_stroke(rect, 8.0, egui::Stroke::new(2.0, skin.accent), egui::StrokeKind::Inside);
            // 日本語の IME を使えるように（変換のウィンドウは欄の左下）
            let to_global = ui.ctx().layer_transform_to_global(ui.layer_id()).unwrap_or_default();
            let at = egui::Rect::from_min_size(egui::pos2(rect.left() + 12.0, rect.bottom() - 24.0), egui::vec2(2.0, 18.0));
            ui.output_mut(|o| {
                o.ime = Some(egui::output::IMEOutput { purpose: egui::IMEPurpose::Normal, rect: to_global * rect, cursor_rect: to_global * at, should_interrupt_composition: false });
            });
        }
    }
    let focused = direct && ui.memory(|m| m.has_focus(id));
    let (note, color) = match &state {
        TermState::Opening => (tr("term.connecting").to_owned(), skin.text_faint),
        TermState::Open if panel.line_mode => (tr("term.connected_line").to_owned(), skin.text_faint),
        TermState::Open if !panel.preedit.is_empty() => (tf("term.composing", &[("text", &panel.preedit)]), skin.text_main),
        TermState::Open if focused => (tr("term.direct_keys").to_owned(), skin.text_faint),
        TermState::Open => (tr("term.click_to_type").to_owned(), skin.text_faint),
        TermState::Closed(why) => (why.clone(), skin.st_wait_text),
    };
    ui.add(egui::Label::new(RichText::new(&note).small().color(color)).truncate()).on_hover_text(&note); // 狭くても 1 行（下のボタンを押し出さない）
    let mut send = false;
    let mut reopened = false;
    let line_mode = panel.line_mode;
    skin.row(ui, |ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if !open {
                // 閉じた後は「Ctrl+C」の代わりに開き直すボタン（その PC がまだ使える時だけ押せる）
                let pcs = if panel.conv.is_some() { &model.term_conv_pcs } else { &model.term_pcs };
                if skin.btn(ui, pcs.contains(&panel.pc_id), tr("term.reopen"), BtnRole::Normal).clicked() {
                    st.start_term(model, panel.pc_id.clone(), panel.conv.clone());
                    reopened = true;
                }
            } else if skin.btn(ui, open, if ui.available_width() < NARROW_W { "Ctrl+C" } else { tr("term.ctrl_c") }, BtnRole::Normal).on_hover_text(tr("term.ctrl_c_hover")).clicked() {
                st.push_quiet(Action::TermCtrlC { pc_id: panel.pc_id.clone() });
                if let Some(t) = st.term.as_mut() {
                    t.focus = true; // 押した後も続けて打てるようフォーカスを戻す
                }
            }
            if skin.toggle_btn(ui, open, line_mode, tr("term.line_mode")).on_hover_text(tr("term.line_mode_hover")).clicked() {
                if let Some(t) = st.term.as_mut() {
                    t.line_mode = !t.line_mode;
                    t.focus = true;
                    t.preedit.clear();
                }
            }
        });
    });
    // 「1 行ずつ入力」の欄は自分の行（サイドバーの幅でも打てる長さを取る）
    if reopened {
        return;
    }
    if line_mode {
        skin.row(ui, |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if skin.btn(ui, open, tr("input.send"), BtnRole::Primary).on_hover_text(tr("term.send_hover")).clicked() {
                    send = true;
                }
                let id = egui::Id::NULL.with("term_in");
                // 入力欄の Ctrl+C: 選んだ字が無ければ中断・選んでいればコピー（コピーは欄が自分でする）。選びは前の描きの物で見る
                let copy = open
                    && ui.memory(|m| m.has_focus(id))
                    && ui.input(|i| {
                        i.events.iter().any(|e| matches!(e, egui::Event::Copy | egui::Event::Key { key: egui::Key::C, pressed: true, modifiers: egui::Modifiers { command: true, .. }, .. }))
                    });
                if copy && egui::TextEdit::load_state(ui.ctx(), id).and_then(|s| s.cursor.char_range()).is_none_or(|r| r.is_empty()) {
                    st.push_quiet(Action::TermCtrlC { pc_id: panel.pc_id.clone() });
                }
                let Some(t) = st.term.as_mut() else { return };
                let edit = egui::TextEdit::singleline(&mut t.input).id(id).font(egui::TextStyle::Monospace).desired_width(ui.available_width()).hint_text(tr("term.input_hint"));
                let r = ui.add_enabled(open, edit);
                // Enter で送る（一行の欄は Enter でフォーカスを手放す＝その回だけ lost_focus）。送った後も続けて打てるようフォーカスを戻す
                let entered = open && r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if std::mem::take(&mut t.focus) || entered {
                    r.request_focus();
                }
                send |= entered;
            });
        });
    }
    if send && open {
        if let Some(t) = st.term.as_mut() {
            let text = std::mem::take(&mut t.input);
            let pc_id = t.pc_id.clone();
            st.push_quiet(Action::TermInput { pc_id, text });
        }
    }
}

/// 色つきの出力の形（同じ色の続きごとに 1 区切り・実の色は選んだ配色で決める）。続きが字と合わない（空・長さ違い）時は全部 既定の色。
pub(crate) fn colored(text: &str, spans: &[Span], theme: &Theme, font: egui::FontId) -> LayoutJob {
    let fmt = |a: Attr| {
        let (fg, bg) = theme.rgb(a);
        TextFormat { font_id: font.clone(), color: rgb(fg), background: bg.map_or(egui::Color32::TRANSPARENT, rgb), ..Default::default() }
    };
    let mut job = LayoutJob::default();
    let mut ends = spans.iter().scan(0usize, |at, s| {
        *at += s.len;
        Some(*at)
    });
    let fits = spans.iter().map(|s| s.len).sum::<usize>() == text.len() && ends.all(|e| text.is_char_boundary(e));
    if !fits {
        job.append(text, 0.0, fmt(Attr::default()));
        return job;
    }
    let mut at = 0;
    for s in spans {
        job.append(&text[at..at + s.len], 0.0, fmt(s.attr));
        at += s.len;
    }
    job
}

#[cfg(test)]
mod tests {
    use super::*;
    use pc_core::screen::{Color, Screen, theme};

    fn font() -> egui::FontId {
        egui::FontId::monospace(14.0)
    }

    #[test]
    fn colored_sections_follow_the_spans_and_the_theme() {
        let mut sc = Screen::new(40, 5);
        sc.feed("\x1b[31m赤\x1b[0m \x1b[48;2;1;2;3mbg\x1b[m".as_bytes());
        let (text, spans) = sc.styled();
        let dark = colored(&text, &spans, theme("default"), font());
        assert_eq!(dark.text, "赤 bg");
        let s: Vec<_> = dark.sections.iter().map(|x| (&dark.text[x.byte_range.start.0..x.byte_range.end.0], x.format.color, x.format.background)).collect();
        let t = theme("default");
        assert_eq!(
            s,
            vec![("赤", rgb(t.palette[1]), egui::Color32::TRANSPARENT), (" ", rgb(t.fg), egui::Color32::TRANSPARENT), ("bg", rgb(t.fg), egui::Color32::from_rgb(1, 2, 3))]
        );
        let light = colored(&text, &spans, theme("light"), font());
        assert_eq!(light.sections[1].format.color, rgb(theme("light").fg), "配色を替えると既定の字の色が替わる（写しは同じ）");
        assert_eq!(light.sections[0].format.color, rgb(theme("light").palette[1]));
    }

    #[test]
    fn colored_falls_back_to_plain_when_spans_do_not_fit() {
        let t = theme("default");
        let one = |job: LayoutJob| (job.sections.len(), job.sections[0].format.color);
        assert_eq!(one(colored("abc", &[], t, font())), (1, rgb(t.fg)), "色なし（試験・古い形）");
        let bad = [Span { len: 1, attr: Attr { fg: Color::Idx(1), ..Default::default() } }];
        assert_eq!(one(colored("あい", &bad, t, font())), (1, rgb(t.fg)), "長さが合わない・字の途中＝全部 既定の色");
    }
}
