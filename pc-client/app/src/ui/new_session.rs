//! 新しい会話の画面（左の一覧の「＋ 新しい会話」・引き継ぎのボタンから開く）。
//! PC → AI → フォルダ（候補から・検索）→ モデル → エフォート（選んだモデルの段だけ）→ 権限 → 最初の文 → 始める。
//! 候補は `Model::new_session`（サーバーが教えた物）。始めると `Action::NewSession`（引き継ぎから開いた時は `Action::Handoff`）を1つ積む。
//! 最初の文の欄はふだんの入力欄と同じ道具: 添付（貼り付け・ドロップ・ファイル選び）・「/」（選んでいる AI と作業フォルダのスキルの一覧）・マイク（Win+H）。
//! 添付と「/」はサーバーが `clinew3` を言う PC だけ（サーバー・引き継ぎの画面には出さない）。

use super::order::{self, Choice, Confirm};
use super::UiState;
use super::skin::{BtnRole, Edge, Icon, Skin, TitleStyle};
use super::{attach, input};
use eframe::egui::{Key, Modifiers};
use crate::preset_store::Preset;
use crate::model::*;
use eframe::egui::{self, RichText, TextEdit};
use pc_core::i18n::{t as tr, tf};
use pc_core::terms;

/// 新しい会話の入力の書きかけ（開いている間だけ `UiState::new_session` に入る）。
#[derive(Clone, Debug)]
pub struct NewSessionForm {
    /// 引き継ぎで開いた時の、引き継ぐ元の会話 id。
    pub from: Option<String>,
    /// 引き継ぎで開いた時の元の初期値（別の会社の AI へ渡す確認が要るかを見る）。
    pub handoff: Option<HandoffDraft>,
    pub pc_id: String,
    pub ai: AiKind,
    pub folder: String,
    /// フォルダの候補を絞る字。
    pub folder_query: String,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub permission: PermissionMode,
    /// 新しい Antigravity の会話の「オーケストラ」（サーバーが `agyboost` を言う PC だけ・最初の文の頭に `/boost `・`/swarm ` を付けて始める）。
    pub orchestra: Orchestra,
    /// 最初の文。
    pub text: String,
    /// 別の会社の AI へ渡す確認のチェック。
    pub confirmed: bool,
    /// 引き継ぎで開いた時の、元の会話の AI（今選んでいる AI と違えば別の会社へ渡す確認が要る）。元の会話が見つからない時は None。
    pub from_ai: Option<AiKind>,
    /// 最初の文が入力欄の書きかけから来た物か（「キャンセル」で元の入力欄へ戻す）。
    pub carried: bool,
    /// 「書いた字を捨てる」の確認を出した時刻（egui の秒・3 秒で戻る）。
    pub quit_armed: Option<f64>,
    /// プリセットの削除の確認を出した物（何番目・出した時刻＝egui の秒・3 秒で戻る）。
    pub preset_del_armed: Option<(usize, f64)>,
    /// 最初の文が空のまま「始める」を押した（押すまでは「最初の文を書いてください」を出さない）。
    pub start_tried: bool,
    /// 「新しいフォルダ」のダイアログ（開いている間だけ Some・サーバーが caps `climkdir` を言う PC だけ）。
    pub mkdir: Option<MkdirDialog>,
    /// 作ったフォルダの道（サーバーが送り直す `cli dirs` の候補に出たら選ぶ・自分で選び直したら捨てる）。
    pub want_folder: Option<String>,
    /// 引き継ぎで始める会話の呼び名（元の会話の呼び名から・変えられる・空なら付けない・サーバーが呼び名を言う時だけ画面に出す）。
    pub alias: String,
}

/// 「新しいフォルダ」のダイアログの入力。
#[derive(Clone, Debug)]
pub struct MkdirDialog {
    /// 場所を今選んでいるフォルダにするか（false ＝ホーム）。
    pub in_selected: bool,
    pub name: String,
    /// 頼んで答えを待っている間（作成を押せない）。
    pub busy: bool,
    /// サーバーが断った・つながらなかった訳（名前を直すと消える）。
    pub error: Option<String>,
    /// 開いた直後に名前の欄へフォーカスを置く。
    focus: bool,
}

impl MkdirDialog {
    /// `has_folder`＝フォルダを選んでいる（選んでいれば場所の初めはそのフォルダ・無ければホーム）。
    pub fn new(has_folder: bool) -> Self {
        Self { in_selected: has_folder, name: String::new(), busy: false, error: None, focus: true }
    }
}

/// 最初の文が空の時の訳（押した時だけ出す）。
fn need_text() -> &'static str {
    tr("act.first_message")
}

/// モデルの選びの画面の字。表が来るまでの「既定」（`DEFAULT_MODEL`・選びの値は日本語のまま変えない）だけ今の言葉で出す。
fn model_text(value: &str) -> String {
    if value == crate::bridge::pc::DEFAULT_MODEL { tr("ns.default").to_owned() } else { terms::model_label(value) }
}

/// 「キャンセル」・プリセットの削除の確認が戻るまでの秒数・確認を出してから次の1回を受けるまでの秒数（UI の決まり の2回押し）。
const QUIT_CONFIRM_SECS: f64 = 3.0;
const QUIT_GUARD_SECS: f64 = 0.4;

impl NewSessionForm {
    /// 何も決めていない状態（PC・AI・モデルは先頭・フォルダと文は空）。
    pub fn blank(model: &Model) -> Self {
        let opts = &model.new_session;
        let pc_id = model.pcs.iter().find(|p| p.link == PcLink::Connected).or(model.pcs.first()).map(|p| p.id.clone()).unwrap_or_default();
        let ai = opts.ais().into_iter().next().unwrap_or(AiKind::Claude);
        let (model_name, effort) = opts.models_of(&ai).next().map(|m| (Some(m.name.clone()), m.default_effort())).unwrap_or((None, None));
        let permission = PermissionMode::default_of(opts.permissions_of(&ai));
        Self {
            from: None,
            handoff: None,
            pc_id,
            ai,
            folder: String::new(),
            folder_query: String::new(),
            model: model_name,
            effort,
            permission,
            orchestra: Orchestra::None,
            text: String::new(),
            confirmed: false,
            from_ai: None,
            carried: false,
            quit_armed: None,
            preset_del_armed: None,
            start_tried: false,
            mkdir: None,
            want_folder: None,
            alias: String::new(),
        }
    }

    /// 引き継ぎの初期値から開く。
    pub fn from_handoff(model: &Model, from: &str, d: &HandoffDraft) -> Self {
        let mut f = Self::blank(model);
        f.from = Some(from.to_owned());
        f.from_ai = model.session(from).map(|s| s.ai.clone());
        f.handoff = Some(d.clone());
        f.pc_id = d.pc_id.clone();
        f.ai = d.ai.clone();
        f.folder = d.folder.clone();
        f.model = d.model.clone();
        f.effort = d.effort.clone();
        f.permission = d.permission;
        f.alias = d.alias.clone().unwrap_or_default();
        f
    }

    /// 別の会社の AI へ渡す確認が要るか。元の会話の AI と今の AI を毎回比べる（AI を替えたら変わる）。
    /// 元の会話が見つからない時だけ、引き継ぎの初期値が言う確認の要否に従う。
    pub fn confirm_needed(&self) -> bool {
        match (&self.handoff, &self.from_ai) {
            (None, _) => false,
            (Some(_), Some(from_ai)) => *from_ai != self.ai,
            (Some(d), None) => d.confirm_needed,
        }
    }

    /// 始められない訳（始められるなら None）。
    pub fn missing(&self, model: &Model) -> Option<String> {
        self.missing_with(model, 0)
    }

    /// 始められない訳（`files`＝付けて用意のできたファイルの数・付けていれば最初の文は空でもよい＝サーバー）。
    pub fn missing_with(&self, model: &Model, files: usize) -> Option<String> {
        if !model.caps.can_handoff {
            return Some(tr("ns.no_handoff").to_owned());
        }
        if let Some(why) = self.handoff.as_ref().and_then(|d| d.blocked.as_ref()) {
            return Some(tf("ns.cant_hand_off", &[("why", &why.to_string())]));
        }
        if !model.pc(&self.pc_id).is_some_and(|p| p.link == PcLink::Connected) {
            return Some(tf("ns.pc_cant_connect", &[("cant", terms::cant_connect())]));
        }
        if self.folder.is_empty() {
            return Some(tr("ns.pick_folder").to_owned());
        }
        if self.from.is_none() && self.text.trim().is_empty() && files == 0 {
            return Some(need_text().to_owned());
        }
        // オーケストラは文が要る（ファイルだけだと「/boost 」の後ろが添付の行になり、サーバーが断る）
        if self.from.is_none() && self.text.trim().is_empty() && self.orchestra != Orchestra::None {
            return Some(tr("ns.orch_needs_text").to_owned());
        }
        if self.confirm_needed() && !self.confirmed {
            return Some(tr("ns.need_confirm").to_owned());
        }
        None
    }
}
/// 画面の字の列の幅の上限（点）。真ん中に置く入力欄の箱・選びのボタンの幅。
const COLUMN_MAX: f32 = 760.0;
/// 最初の文の欄の最小の行数・最大の高さ（点）。
const FIRST_ROWS: usize = 5;
const FIRST_MAX_H: f32 = 320.0;

/// 選びの一覧（`Popup::menu`）の中の1行（選んでいる物は選んだ形）。押されたら true。
pub(super) fn pick_row(skin: &Skin, ui: &mut egui::Ui, enabled: bool, selected: bool, text: &str) -> egui::Response {
    // 98 は一覧の行（平らな行・選んだ行は #000080 地に白字）・それ以外は今までの切り替えボタン
    if skin.double_edge() { skin.select_row(ui, enabled, selected, text) } else { skin.toggle_btn(ui, enabled, selected, text) }
}

/// フォルダの末尾の名前（「C:/Users/x/リポジトリ」→「リポジトリ」）。
fn folder_tail(path: &str) -> &str {
    path.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or(path)
}

/// 今の選びをプリセットの形にする（フォルダが決まっていない時は None）。
fn preset_of(f: &NewSessionForm) -> Option<Preset> {
    (!f.folder.is_empty()).then(|| Preset {
        pc_id: f.pc_id.clone(),
        ai: f.ai.label().to_owned(),
        folder: f.folder.clone(),
        model: f.model.clone(),
        effort: f.effort.clone(),
        // 「自動」も覚える。使う時にその AI・その時の表に自動が無ければ「毎回聞く」に落とす（広い方へは寄せない・`apply_preset`）
        permission: f.permission.label().to_owned(),
    })
}

/// AI・PC を替えた後、その AI で選べない権限・その PC で出せないオーケストラは外す（権限は先頭の物へ）。
fn keep_choices_valid(f: &mut NewSessionForm, opts: &NewSessionOptions) {
    if !opts.permissions_of(&f.ai).contains(&f.permission) {
        f.permission = PermissionMode::default_of(opts.permissions_of(&f.ai));
    }
    if f.from.is_some() || !opts.orchestras_of(&f.pc_id, &f.ai).contains(&f.orchestra) {
        f.orchestra = Orchestra::None;
    }
}

/// プリセットを選びへ戻す（表に無い AI・モデル・エフォートは、その AI の先頭の物にする）。
/// 覚えた権限が「自動」なのに、今のその AI の表に自動が無い時は「毎回聞く」に落とし、true を返す（呼ぶ側が短い知らせを出す）。
fn apply_preset(f: &mut NewSessionForm, opts: &NewSessionOptions, p: &Preset) -> bool {
    f.pc_id = p.pc_id.clone();
    if let Some(ai) = opts.ais().into_iter().find(|a| a.label() == p.ai) {
        f.ai = ai;
    }
    f.folder = p.folder.clone();
    let model = opts.models_of(&f.ai).find(|m| Some(&m.name) == p.model.as_ref()).or_else(|| opts.models_of(&f.ai).next());
    f.model = model.map(|m| m.name.clone());
    f.effort = model.and_then(|m| p.effort.clone().filter(|e| m.efforts.contains(e)).or_else(|| m.default_effort()));
    let mut downgraded = false;
    if let Some(perm) = [PermissionMode::AskEach, PermissionMode::AcceptEdits, PermissionMode::Auto, PermissionMode::Plan].into_iter().find(|m| m.label() == p.permission) {
        f.permission = perm;
        if perm == PermissionMode::Auto && !opts.permissions_of(&f.ai).contains(&PermissionMode::Auto) {
            f.permission = PermissionMode::AskEach;
            downgraded = true;
        }
    }
    keep_choices_valid(f, opts);
    f.orchestra = Orchestra::None;
    f.confirmed = false;
    f.want_folder = None;
    downgraded
}

/// 同じフォルダか（`/` と `\` の違い・終わりの `/`・大文字小文字は同じと見る＝サーバーの候補の書き方に頼らない）。
fn same_folder(a: &str, b: &str) -> bool {
    let norm = |s: &str| s.replace('\\', "/").trim_end_matches('/').to_lowercase();
    norm(a) == norm(b)
}

impl UiState {
    /// 「新しいフォルダ」の結果（core がサーバーの `cli mkdird`・失敗・時間切れを渡す）。作れた（もう有った）なら、ダイアログを閉じて、
    /// 作ったフォルダを選ぶ（候補の行が来たら＝`want_folder`）。作れなかったなら、ダイアログに訳を出して押し直せるようにする。
    pub fn mkdir_done(&mut self, pc_id: &str, ok: bool, path: Option<String>, text: String) {
        let Some(f) = self.new_session.as_mut().filter(|f| f.pc_id == pc_id) else { return };
        if ok {
            f.mkdir = None;
            f.want_folder = path;
        } else if let Some(d) = f.mkdir.as_mut() {
            d.busy = false;
            d.error = Some(text);
        }
    }
}

/// 「新しいフォルダ」のダイアログ（場所＝今選んでいるフォルダ／ホーム・フォルダ名・作成・キャンセル）。作成を押したら頼みを返す。
/// だめな名前はその場で一言出して、作成を押せなくする（送らない）。Enter でも作成・Esc か外を押すと閉じる。
fn mkdir_dialog(ctx: &egui::Context, skin: &Skin, f: &mut NewSessionForm, composing: bool) -> Option<Action> {
    let (pc, folder) = (f.pc_id.clone(), f.folder.clone());
    let d = f.mkdir.as_mut()?;
    if folder.is_empty() {
        d.in_selected = false; // 選んでいるフォルダが無ければホームだけ
    }
    let mut action = None;
    let mut close = false;
    let m = egui::Modal::new(egui::Id::NULL.with("mkdir_dialog")).frame(egui::Frame::NONE).show(ctx, |ui| {
        ui.set_width(340.0);
        skin.show_framed(ui, skin.dock_card_frame(), Edge::Raised, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(tr("ns.new_folder")).strong().color(skin.text_main));
            ui.add_space(skin.sp(8.0));
            // 場所
            ui.label(RichText::new(tr("ns.location")).small().color(skin.text_faint));
            if folder.is_empty() {
                ui.label(tr("ns.home"));
            } else {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(skin.sp(6.0), skin.sp(6.0));
                    if skin.toggle_btn(ui, !d.busy, d.in_selected, tf("ns.selected_folder", &[("folder", folder_tail(&folder))])).clicked() {
                        d.in_selected = true;
                    }
                    if skin.toggle_btn(ui, !d.busy, !d.in_selected, tr("ns.home")).clicked() {
                        d.in_selected = false;
                    }
                });
            }
            ui.add_space(skin.sp(8.0));
            // フォルダ名（前後の半角の空白は落として見る）
            ui.label(RichText::new(tr("ns.folder_name")).small().color(skin.text_faint));
            let before = d.name.clone();
            let r = skin.touch(ui, |ui| skin.text_field(ui, !d.busy, TextEdit::singleline(&mut d.name).id_salt("mkdir_name").hint_text(tr("ns.new_folder_hint")).desired_width(f32::INFINITY).align(egui::Align2::LEFT_CENTER)));
            if d.focus {
                r.request_focus();
                d.focus = false;
            }
            if d.name != before {
                d.error = None;
            }
            let name = d.name.trim_matches(' ').to_owned(); // 前後の半角の空白は落として見る（末尾の空白はサーバーが断る形）
            let check = pc_core::proto::check_folder_name_at(!(d.in_selected && !folder.is_empty()), &name);
            // 打ち始めたらすぐ、使えない訳を出す（空のうちは出さない）
            let why = match (&d.error, &check) {
                (Some(e), _) => Some(e.clone()),
                (None, Err(e)) if !name.is_empty() => Some(e.to_string()),
                _ => None,
            };
            if let Some(why) = why {
                ui.add(egui::Label::new(RichText::new(why).small().color(skin.danger)).wrap());
            }
            if d.busy {
                ui.label(RichText::new(tr("ns.creating")).small().color(skin.text_faint));
            }
            ui.add_space(skin.sp(10.0));
            let can_make = !d.busy && check.is_ok();
            let enter = r.lost_focus() && !composing && ui.input(|i| i.key_pressed(Key::Enter));
            ui.horizontal(|ui| {
                let choice = order::confirm_row(ui, skin, Confirm { id: egui::Id::NULL.with("mkdir_dialog"), cancel: tr("common.cancel"), cancel_role: BtnRole::Normal, run: tr("tool.v_create"), run_role: BtnRole::Primary, can_run: can_make, danger: false, esc: false });
                if (choice == Some(Choice::Run) || enter) && can_make {
                    d.busy = true;
                    d.error = None;
                    action = Some(Action::MakeFolder { pc: pc.clone(), parent: (d.in_selected && !folder.is_empty()).then(|| folder.clone()), name: name.clone() });
                }
                if choice == Some(Choice::Cancel) {
                    close = true;
                }
            });
        });
    });
    if close || m.should_close() {
        f.mkdir = None;
    }
    action
}

pub(super) fn show(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState) {
    let Some(mut f) = st.new_session.take() else { return };
    let opts = &model.new_session;
    let mut start = false;
    let mut close = false;
    let mut resolve: Option<bool> = None;
    let now = ui.input(|i| i.time);
    // 作ったフォルダの行が候補に来たら選ぶ（サーバーは作った後に新しい `cli dirs` を送り直す）
    if let Some(p) = f.want_folder.clone() {
        if let Some(c) = opts.folders_of(&f.pc_id).find(|c| same_folder(&c.path, &p)) {
            f.folder = c.path.clone();
            f.folder_query.clear();
            f.want_folder = None;
        }
    }
    let col_max = COLUMN_MAX.min(st.conv_width.max_width(skin.msg_max_width).max(COLUMN_MAX));
    // 最初の文の欄にも 添付・「/」・マイク（ふだんの入力欄と同じ）。引き継ぎは文の頭が引き継ぎ書＝「/」と添付は出さない
    let first_id = egui::Id::NULL.with("new_session_first_text");
    let fresh = f.from.is_none();
    let files_ok = fresh && opts.files_on(&f.pc_id);
    let slash_on = fresh && opts.slash_on_for(&f.pc_id, &f.ai) && !f.folder.is_empty();
    let slash_items: Option<&[SlashEntry]> = if slash_on { opts.slash_of(&f.pc_id, &f.ai, &f.folder) } else { None };
    st.input_edit_id = Some(first_id); // 貼り付け（画像・Ctrl+V のファイル）は、この欄にフォーカスがある時だけ受ける
    attach::begin(ui, st, NEW_ATTACH_KEY, files_ok, true);
    let (n_files, attach_busy) = if files_ok { attach::state(st, NEW_ATTACH_KEY) } else { (0, false) };
    let focused = ui.memory(|m| m.has_focus(first_id));
    // 「/」の一覧（頭が「/」の間・サーバーが言った物だけ）。↑↓で選び、Tab か Enter で入れる（ふだんの入力欄と同じ）
    let query = if slash_on { input::slash_query(&f.text).map(str::to_owned) } else { None };
    let cands: Vec<SlashEntry> = match (&query, slash_items) {
        (Some(q), Some(items)) => input::slash_matches(items, q).into_iter().cloned().collect(),
        _ => vec![],
    };
    let typed = query.clone().unwrap_or_default();
    if st.slash_last != typed {
        st.slash_sel = 0;
        st.slash_last = typed;
    }
    let mut pick: Option<usize> = None;
    let mut moved = false;
    if !cands.is_empty() && focused && !st.composing && !st.ime_this_frame {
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
    let mut open_slash = false;
    let mut click_voice = false;

    skin.scroll(ui, egui::ScrollArea::vertical().auto_shrink([false, false]), |ui| {
        // 真ん中に寄せる（広いウィンドウでは上から少し下げる）
        ui.add_space((ui.available_height() * 0.18).clamp(8.0, 180.0));
        // レトロウィンドウ: 列全体が1つのウィンドウ（タイトルバー＝見出しの行）。ほかのスキンは `boxed` が何もしない
        super::conversation::in_column(ui, col_max, |ui, _w| skin.boxed(ui, |ui| {
            // 見出しの行: 題・（引き継ぎなら元の会話）・右に「キャンセル」
            // 98 は見出しの行がタイトルバー（左 #000080 → 右 #1084D0 の帯・白い太字・右の「キャンセル」は浮きのボタン）
            skin.title_strip(ui, |ui| ui.horizontal(|ui| {
                skin.page_title(ui, if f.from.is_some() { tr("ns.title_handoff") } else { tr("list.new") });
                if let Some(from) = f.from.as_deref().and_then(|id| model.session(id)) {
                    ui.label(RichText::new(tf("ns.from", &[("title", &from.title)])).small().color(if skin.title_style() != TitleStyle::None { skin.head_color() } else { skin.text_faint }));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // 書いた字がある時の「キャンセル」は2回押し（入力欄から持ってきた字は元の欄へ戻すので確かめない）
                    let armed = f.quit_armed.is_some_and(|t| now - t <= QUIT_CONFIRM_SECS);
                    if !armed {
                        f.quit_armed = None;
                    }
                    let has_text = !f.text.trim().is_empty();
                    let returns = f.carried && f.from.is_some() && has_text;
                    let (label, role) = if armed { (tr("ns.discard_armed"), BtnRole::Danger) } else { (tr("common.cancel"), BtnRole::Normal) };
                    if skin.btn(ui, true, label, role).clicked() {
                        if returns || !has_text {
                            close = true;
                        } else if !armed {
                            f.quit_armed = Some(now);
                        } else if f.quit_armed.is_some_and(|t| now - t >= QUIT_GUARD_SECS) {
                            close = true;
                        }
                    }
                    if armed {
                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
                    }
                });
            }));
            ui.add_space(if skin.title_style() != TitleStyle::None { 8.0 } else { 0.0 });
            // 始めるのは CLI の会話（PC の画面にウィンドウを出さずに裏で動く・送る時も前に出ない）
            ui.label(RichText::new(tr("ns.background_note")).small().color(skin.text_faint));
            ui.add_space(skin.sp(10.0));
            // 書きかけの文がある画面から、別の画面へ移ろうとして止めた時の確認
            if st.pending_switch.is_some() {
                skin.show_framed(ui, skin.dock_card_frame(), Edge::Raised, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(tr("ns.draft_warn")).strong().color(skin.danger));
                    ui.horizontal(|ui| {
                        let choice = order::confirm_row(ui, skin, Confirm { id: egui::Id::NULL.with("ns_discard"), cancel: tr("ns.back_continue"), cancel_role: BtnRole::Primary, run: tr("ns.discard_move"), run_role: BtnRole::Danger, can_run: true, danger: true, esc: true });
                        resolve = choice.map(|c| c == Choice::Run).or(resolve);
                    });
                });
                ui.add_space(skin.sp(10.0));
            }

            // 最初の文: 大きな入力欄の箱。右下の丸いボタンが「始める」（会話の入力欄の「送信」と同じ形）
            // 送れない形（頭が @ ! ・一覧に無い「/」・長すぎる）は欄の下に訳を出して始めない（ふだんの入力欄と同じ照らし・引き継ぎの一言は照らさない）
            let problem = if fresh { input::check_text(&f.text, slash_items) } else { Ok(()) };
            let missing = f.missing_with(model, n_files).or_else(|| attach_busy.then(|| tr("ns.attach_busy").to_owned()));
            let can_start = missing.is_none() && problem.is_ok();
            // 最初の文が空なだけの間は、「始める」を押すまで訳を出さない（何も打たないうちから叱らない）。押せる形にしておき、押したら訳を出す
            let only_text = missing.as_deref() == Some(need_text());
            let shown_missing = missing.clone().filter(|_| !only_text || f.start_tried);
            let ctrl_enter = focused && ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::Enter));
            if ctrl_enter && only_text {
                f.start_tried = true;
            }
            // 「/」の一覧（欄の上）
            if let Some(q) = &query {
                match slash_items {
                    None => {
                        ui.label(RichText::new(tr("ns.slash_loading")).small().color(skin.text_faint));
                    }
                    Some(_) if cands.is_empty() => {
                        ui.label(RichText::new(tf("input.slash_none", &[("q", &q.to_string())])).small().color(skin.text_faint));
                    }
                    Some(_) => {
                        skin.show_framed(ui, skin.sunken_frame().inner_margin(skin.margin_all(4.0)), Edge::Sunken, |ui| {
                            ui.set_width(ui.available_width());
                            skin.scroll(ui, egui::ScrollArea::vertical().id_salt("new_slash_list").max_height(168.0).auto_shrink([false, true]), |ui| {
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
            let boxed = skin.input_box_frame(focused).show(ui, |ui| {
                ui.set_width(ui.available_width());
                attach::chips(ui, skin, st, NEW_ATTACH_KEY, files_ok);
                let row_h = ui.text_style_height(&egui::TextStyle::Body);
                let min_h = (row_h + 4.0) * FIRST_ROWS as f32;
                let hint = if f.from.is_some() {
                    tr("ns.hint_handoff")
                } else if slash_items.is_some() {
                    tr("ns.hint_slash")
                } else {
                    tr("ns.hint_plain")
                };
                let w = ui.available_width();
                skin.scroll(ui, egui::ScrollArea::vertical().id_salt("first_scroll").max_height(FIRST_MAX_H).auto_shrink([false, true]), |ui| {
                    ui.set_min_height(min_h);
                    ui.add(TextEdit::multiline(&mut f.text).id(first_id).frame(egui::Frame::NONE).desired_rows(FIRST_ROWS).min_size(egui::vec2(0.0, min_h)).desired_width(w).hint_text(hint));
                });
                ui.add_space(skin.sp(4.0));
                ui.horizontal(|ui| {
                    let aux = skin.aux_btn();
                    ui.spacing_mut().interact_size.y = aux;
                    ui.spacing_mut().item_spacing.x = skin.sp(4.0);
                    // ふだんの入力欄と同じ並び: 添付・「/」・マイク（サーバー。マイクは Windows の音声入力＝サーバーに依らない）
                    attach::pick_button(ui, skin, st, NEW_ATTACH_KEY, files_ok, true);
                    if slash_items.is_some() && skin.icon_tile_sized(ui, true, None, Icon::Slash, tr("input.skills"), aux).on_hover_text(tr("input.skills_hover")).clicked() {
                        open_slash = true;
                    }
                    if crate::voice::available() && skin.icon_tile_sized(ui, true, None, Icon::Mic, tr("input.voice"), aux).on_hover_text(tr("input.voice_hover")).clicked() {
                        click_voice = true;
                    }
                    if let Some(why) = &shown_missing {
                        ui.add(egui::Label::new(RichText::new(why.as_str()).small().color(skin.text_faint)).truncate());
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let r = skin.round_btn_sized(ui, can_start || (only_text && problem.is_ok()), true, Icon::ArrowUp, tr("ns.start"), aux);
                        start = match &missing {
                            Some(_) if only_text => {
                                if r.clicked() {
                                    f.start_tried = true;
                                }
                                false
                            }
                            Some(why) => {
                                r.on_disabled_hover_text(why.as_str());
                                false
                            }
                            None if problem.is_err() => false,
                            None => r.on_hover_text(tr("ns.start_hover")).clicked(),
                        };
                    });
                });
            });
            skin.paint_input_box_edge(ui.painter(), boxed.response.rect, focused);
            if let Some(why) = problem.as_ref().err().and_then(input::Bad::reason) {
                ui.label(RichText::new(why).small().color(skin.danger));
            }
            if ctrl_enter && can_start {
                start = true;
            }
            ui.add_space(skin.sp(10.0));

            // 選び（小さなボタン・押すと一覧が開く）。1行に入りきらない分は次の行へ
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(skin.sp(6.0), skin.sp(6.0));
                // プリセット（選びの先頭の小さなメニュー）
                let r = skin.icon_tile(ui, true, None, Icon::More, tr("ns.presets")).on_hover_text(tr("ns.presets_hover"));
                // 削除の2回押しの間に閉じないよう、外を押した時だけ閉じる（選んだ時は `ui.close()`）
                egui::Popup::menu(&r).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                    ui.set_min_width(260.0);
                    let cur = preset_of(&f);
                    let can_save = cur.as_ref().is_some_and(|c| !st.presets.contains(c));
                    if pick_row(skin, ui, can_save, false, tr("ns.preset_save")).on_disabled_hover_text(tr("ns.preset_save_hover")).clicked() {
                        if let Some(c) = cur {
                            st.add_preset(c);
                        }
                    }
                    if !st.presets.is_empty() {
                        skin.separator(ui, None);
                    }
                    let mut apply: Option<usize> = None;
                    let mut remove: Option<usize> = None;
                    // 削除は2回押し（1回目で「もう一度押すと削除」に変わる・0.4 秒未満の連打は無視・3 秒で戻る＝UI の決まり）
                    let armed = f.preset_del_armed.filter(|(_, t)| now - t <= QUIT_CONFIRM_SECS);
                    f.preset_del_armed = armed;
                    if armed.is_some() {
                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
                    }
                    for (i, p) in st.presets.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = skin.sp(4.0);
                            if skin.toggle_btn(ui, true, false, p.title()).clicked() {
                                apply = Some(i);
                            }
                            match armed {
                                Some((j, t)) if j == i => {
                                    if skin.btn(ui, true, tr("set.delete_again"), BtnRole::Danger).clicked() && now - t >= QUIT_GUARD_SECS {
                                        remove = Some(i);
                                    }
                                }
                                _ => {
                                    if skin.icon_tile(ui, true, None, Icon::Close, &tf("ns.preset_delete", &[("title", &p.title())])).on_hover_text(tr("ns.preset_delete_hover")).clicked() {
                                        f.preset_del_armed = Some((i, now));
                                    }
                                }
                            }
                        });
                    }
                    if let Some(i) = apply {
                        let p = st.presets[i].clone();
                        if apply_preset(&mut f, opts, &p) {
                            st.notice = Some(tr("ns.preset_auto_off").to_owned());
                        }
                        ui.close();
                    }
                    if let Some(i) = remove {
                        st.remove_preset(i);
                        f.preset_del_armed = None;
                    }
                });
                // PC
                let pc_name = model.pc(&f.pc_id).map(|_| st.pc_label(model, &f.pc_id)).unwrap_or_else(|| tr("ns.unselected").to_owned());
                let r = skin.choice_chip(ui, true, "PC", &pc_name);
                egui::Popup::menu(&r).show(|ui| {
                    ui.set_min_width(200.0);
                    for pc in st.ordered_pcs(model) {
                        let usable = pc.link == PcLink::Connected;
                        let c = pick_row(skin, ui, usable, f.pc_id == pc.id, &st.pc_label(model, &pc.id)).on_disabled_hover_text(tf("ns.now_cant", &[("cant", terms::cant_connect())]));
                        if c.clicked() && f.pc_id != pc.id {
                            f.pc_id = pc.id.clone();
                            f.want_folder = None;
                            f.mkdir = None;
                            if !opts.folders_of(&f.pc_id).any(|c| c.path == f.folder) {
                                f.folder.clear();
                            }
                            keep_choices_valid(&mut f, opts);
                        }
                    }
                });
                // AI
                let r = skin.choice_chip(ui, true, "AI", f.ai.label());
                egui::Popup::menu(&r).show(|ui| {
                    ui.set_min_width(160.0);
                    for ai in opts.ais() {
                        if pick_row(skin, ui, true, f.ai == ai, ai.label()).clicked() && f.ai != ai {
                            let first = opts.models_of(&ai).next();
                            f.model = first.map(|m| m.name.clone());
                            f.effort = first.and_then(|m| m.default_effort());
                            f.ai = ai;
                            keep_choices_valid(&mut f, opts); // その AI で選べない権限・オーケストラは外す
                            f.confirmed = false; // 渡す先が変わった＝前のチェックを持ち越さない
                        }
                    }
                });
                // フォルダ（候補から・検索）
                let folder_value = if f.folder.is_empty() { tr("ns.unselected").to_owned() } else { folder_tail(&f.folder).to_owned() };
                let r = skin.choice_chip(ui, true, tr("ns.folder"), &folder_value);
                let r = if f.folder.is_empty() { r } else { r.on_hover_text(f.folder.as_str()) };
                egui::Popup::menu(&r).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                    ui.set_width(380.0);
                    skin.touch(ui, |ui| {
                        skin.text_field(ui, true, TextEdit::singleline(&mut f.folder_query).id_salt("folder_query").hint_text(tr("ns.folder_search")).desired_width(f32::INFINITY).align(egui::Align2::LEFT_CENTER));
                    });
                    let q = f.folder_query.trim().to_lowercase();
                    skin.scroll(ui, egui::ScrollArea::vertical().id_salt("folders").max_height(240.0).auto_shrink([false, true]), |ui| {
                        let mut shown = 0;
                        if !f.folder.is_empty() && !opts.folders_of(&f.pc_id).any(|c| c.path == f.folder) {
                            let _ = pick_row(skin, ui, true, true, &f.folder.clone());
                            shown += 1;
                        }
                        for c in opts.folders_of(&f.pc_id).filter(|c| q.is_empty() || c.path.to_lowercase().contains(&q)) {
                            if pick_row(skin, ui, true, f.folder == c.path, &c.path).clicked() {
                                f.folder = c.path.clone();
                                f.want_folder = None;
                                ui.close();
                            }
                            shown += 1;
                        }
                        if shown == 0 {
                            ui.label(RichText::new(tr("ns.folder_none")).color(skin.text_faint));
                        }
                    });
                    // 新しいフォルダを作る（サーバーが caps `climkdir` を言う PC だけ）。ダイアログは一覧を閉じてから開く
                    if opts.mkdir_on(&f.pc_id) {
                        skin.separator(ui, None);
                        if pick_row(skin, ui, true, false, tr("ns.plus_folder")).on_hover_text(tr("ns.plus_folder_hover")).clicked() {
                            f.mkdir = Some(MkdirDialog::new(!f.folder.is_empty()));
                            ui.close();
                        }
                    }
                });
                // モデル
                let model_name = f.model.as_deref().map(model_text).unwrap_or_else(|| tr("ns.default").to_owned());
                let r = skin.choice_chip(ui, true, tr("side.model"), &model_name);
                egui::Popup::menu(&r).show(|ui| {
                    ui.set_min_width(160.0);
                    for m in opts.models_of(&f.ai.clone()) {
                        if pick_row(skin, ui, true, f.model.as_deref() == Some(m.name.as_str()), &model_text(&m.name)).clicked() {
                            f.model = Some(m.name.clone());
                            f.effort = m.default_effort();
                        }
                    }
                });
                // エフォート（選んだモデルの段だけ）
                let efforts: Vec<String> = opts.models_of(&f.ai).find(|m| Some(m.name.as_str()) == f.model.as_deref()).map(|m| m.efforts.clone()).unwrap_or_default();
                if !efforts.is_empty() {
                    let effort_name = f.effort.as_deref().map(terms::effort_label).unwrap_or_else(|| tr("ns.default").to_owned());
                    let r = skin.choice_chip(ui, true, terms::effort(), &effort_name);
                    egui::Popup::menu(&r).show(|ui| {
                        ui.set_min_width(140.0);
                        for e in &efforts {
                            if pick_row(skin, ui, true, f.effort.as_deref() == Some(e.as_str()), &terms::effort_label(e)).clicked() {
                                f.effort = Some(e.clone());
                            }
                        }
                    });
                }
                // 権限
                let r = skin.choice_chip(ui, true, tr("ns.permission"), f.permission.label());
                egui::Popup::menu(&r).show(|ui| {
                    ui.set_min_width(180.0);
                    let mut modes = opts.permissions_of(&f.ai).to_vec();
                    if !modes.contains(&f.permission) {
                        modes.insert(0, f.permission);
                    }
                    for p in modes {
                        if pick_row(skin, ui, true, f.permission == p, p.label()).clicked() {
                            f.permission = p;
                        }
                    }
                });
                // オーケストラ（新しい会話だけ・選び肢はサーバーの表の `orch` が言う物＝表が無いサーバーは Antigravity だけ・`agyboost` を言う PC だけ）。
                // 選ぶと最初の文の頭に `/boost `・`/swarm ` を付けて始める
                let orchestras = opts.orchestras_of(&f.pc_id, &f.ai);
                if f.from.is_none() && !orchestras.is_empty() {
                    let r = skin.choice_chip(ui, true, tr("ns.orchestra"), f.orchestra.label());
                    egui::Popup::menu(&r).show(|ui| {
                        ui.set_min_width(220.0);
                        for o in std::iter::once(Orchestra::None).chain(orchestras.iter().copied()) {
                            if pick_row(skin, ui, true, f.orchestra == o, o.label()).clicked() {
                                f.orchestra = o;
                            }
                        }
                    });
                }
            });
            // 権限の型の説明（選び肢の下・サーバーの表の説明を先に・無ければ自動だけ今の直書き）
            if let Some(note) = f.permission.caution(&f.ai, model.ai_caps.get(&f.pc_id)) {
                ui.add_space(skin.sp(6.0));
                ui.add(egui::Label::new(RichText::new(note).small().color(skin.st_wait_text)).wrap());
            }
            // この AI の表に「自動」が無い（Cursor・OpenCode など・昇格したまま外して起こせない PC）: 選び肢に出ない訳を一言
            if !opts.permissions_of(&f.ai).contains(&PermissionMode::Auto) {
                ui.add_space(skin.sp(4.0));
                ui.add(egui::Label::new(RichText::new(tr("ns.no_auto")).small().color(skin.text_faint)).wrap());
            }
            if f.confirm_needed() {
                ui.add_space(skin.sp(6.0));
                skin.touch(ui, |ui| ui.checkbox(&mut f.confirmed, tr("ns.confirm_box")));
            }
            // 引き継ぎで始める会話の呼び名（サーバーが呼び名を言う時だけ・元の会話の呼び名が初めから入る・消すと付けない）
            if f.from.as_deref().and_then(|id| model.session(id)).is_some_and(|s| s.can_alias) {
                ui.add_space(skin.sp(8.0));
                ui.label(RichText::new(tr("alias.label")).small().color(skin.text_faint));
                skin.touch(ui, |ui| skin.text_field(ui, true, TextEdit::singleline(&mut f.alias).id_salt("ns_alias").hint_text(tr("alias.hint")).char_limit(pc_core::proto::ALIAS_MAX).desired_width(f32::INFINITY).align(egui::Align2::LEFT_CENTER)));
            }
        }));
        ui.add_space(skin.sp(24.0));
    });

    // 欄にフォーカスを置き、字の終わり（at＝字の数）へ指を置く
    let focus_at = |ui: &egui::Ui, at: usize| {
        ui.memory_mut(|m| m.request_focus(first_id));
        let mut state = egui::text_edit::TextEditState::load(ui.ctx(), first_id).unwrap_or_default();
        state.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(at))));
        state.store(ui.ctx(), first_id);
    };
    // 「/」のボタン: 欄が空なら「/」を入れてフォーカスを当てる（一覧が開く）
    if open_slash {
        if f.text.trim().is_empty() {
            f.text = "/".to_owned();
            focus_at(ui, 1);
        } else {
            st.notice = Some(tr("input.slash_how").to_owned());
        }
    }
    // 一覧から選んだ「/名前 」を欄の頭に入れ、続きを打てるよう欄へ戻す
    if let Some(c) = pick.and_then(|i| cands.get(i)) {
        f.text = format!("/{} ", c.name);
        st.slash_sel = 0;
        focus_at(ui, f.text.chars().count());
    }
    // マイク: 欄にフォーカスを置いて（指を置く）、main が Windows の音声入力を呼ぶ
    if click_voice {
        ui.memory_mut(|m| m.request_focus(first_id));
        st.request_voice();
    }
    // 「新しいフォルダ」のダイアログ（開いている時だけ）。作成を押したら頼みを積む
    if f.mkdir.is_some() {
        if let Some(a) = mkdir_dialog(ui.ctx(), skin, &mut f, st.composing || st.ime_this_frame) {
            st.push(a);
        }
    }

    if start {
        let text = f.text.trim().to_owned();
        let model_name = f.model.clone();
        let effort = f.effort.clone().filter(|_| model_name.is_some());
        let action = match (&f.from, &f.handoff) {
            (Some(from), Some(_)) => Action::Handoff {
                from_session: from.clone(),
                draft: HandoffDraft {
                    pc_id: f.pc_id.clone(),
                    ai: f.ai.clone(),
                    folder: f.folder.clone(),
                    model: model_name,
                    effort,
                    permission: f.permission,
                    confirm_needed: f.confirm_needed(),
                    blocked: None,
                    alias: Some(f.alias.trim().to_owned()).filter(|a| !a.is_empty() && model.session(from).is_some_and(|s| s.can_alias)),
                },
                text,
            },
            _ => Action::NewSession {
                pc: f.pc_id.clone(),
                ai: f.ai.clone(),
                folder: f.folder.clone(),
                model: model_name,
                effort,
                permission: f.permission,
                orchestra: if opts.orchestras_of(&f.pc_id, &f.ai).contains(&f.orchestra) { f.orchestra } else { Orchestra::None },
                // 付けたファイル（サーバー）: core が PC に置いてから、置いた場所を最初の文の後ろに足して始める
                files: if files_ok && n_files > 0 { attach::take_for_new(st, NEW_ATTACH_KEY, &text) } else { vec![] },
                text,
            },
        };
        st.pending_switch = None;
        st.push(action);
    } else if close {
        st.pending_switch = None;
        // 入力欄から持ってきた字は、元の入力欄へ戻す
        if let (true, Some(from)) = (f.carried, f.from.as_ref()) {
            if !f.text.trim().is_empty() {
                let d = st.drafts.entry(from.clone()).or_default();
                if d.trim().is_empty() {
                    *d = f.text.clone();
                } else {
                    d.push('\n');
                    d.push_str(&f.text);
                }
            }
        }
    } else {
        st.new_session = Some(f);
    }
    if let Some(go) = resolve {
        st.resolve_switch(model, go);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(permission: PermissionMode) -> NewSessionForm {
        NewSessionForm {
            from: None,
            handoff: None,
            pc_id: "pc1".into(),
            ai: AiKind::Claude,
            folder: "C:/Users/x/proj".into(),
            folder_query: String::new(),
            model: None,
            effort: None,
            permission,
            orchestra: Orchestra::None,
            text: String::new(),
            confirmed: false,
            from_ai: None,
            carried: false,
            quit_armed: None,
            preset_del_armed: None,
            start_tried: false,
            mkdir: None,
            want_folder: None,
            alias: String::new(),
        }
    }

    #[test]
    fn a_made_folder_is_found_among_the_candidates_however_the_receiver_writes_the_path() {
        assert!(same_folder("C:/Users/x/新しい", "C:\\Users\\x\\新しい\\"));
        assert!(same_folder("C:/Users/X/proj", "c:/users/x/proj/"));
        assert!(!same_folder("C:/Users/x/proj", "C:/Users/x/proj2"));
    }

    #[test]
    fn the_result_of_a_new_folder_closes_the_dialog_or_gives_it_back_with_the_reason() {
        let mut st = UiState::new(None);
        st.new_session = Some(NewSessionForm { mkdir: Some(MkdirDialog { busy: true, ..MkdirDialog::new(true) }), ..form(PermissionMode::AskEach) });
        // 別の PC の結果は取らない
        st.mkdir_done("pc2", true, Some("C:/a".into()), "x".into());
        assert!(st.new_session.as_ref().unwrap().mkdir.as_ref().is_some_and(|d| d.busy));
        // 失敗: 押し直せる形に戻って訳が出る
        st.mkdir_done("pc1", false, None, "その名前は使えません".into());
        let d = st.new_session.as_ref().unwrap().mkdir.clone().unwrap();
        assert!(!d.busy && d.error.as_deref() == Some("その名前は使えません"));
        // 作れた: 閉じて、作ったフォルダを選ぶ待ちになる
        st.mkdir_done("pc1", true, Some("C:/w/新".into()), "フォルダを作りました".into());
        let f = st.new_session.as_ref().unwrap();
        assert!(f.mkdir.is_none() && f.want_folder.as_deref() == Some("C:/w/新"));
        // 画面が閉じていれば何もしない
        st.new_session = None;
        st.mkdir_done("pc1", true, Some("C:/w/新".into()), String::new());
    }

    #[test]
    fn orchestra_needs_a_first_text_even_with_files() {
        let model = crate::fake::model(0);
        let mut f = form(PermissionMode::AskEach);
        f.pc_id = model.pcs.iter().find(|p| p.link == PcLink::Connected).unwrap().id.clone();
        f.ai = AiKind::Antigravity;
        assert_eq!(f.missing_with(&model, 1), None, "オーケストラなし＝ファイルだけで始められる");
        f.orchestra = Orchestra::Boost;
        assert!(f.missing_with(&model, 1).is_some_and(|w| w.contains("オーケストラ")), "オーケストラは文が要る");
        f.text = "調べて".into();
        assert_eq!(f.missing_with(&model, 1), None);
    }

    #[test]
    fn a_preset_keeps_auto_and_falls_back_to_ask_each_with_a_notice_only_when_the_table_has_no_auto() {
        // 保存: 「自動」もそのまま覚える
        assert_eq!(preset_of(&form(PermissionMode::Auto)).unwrap().permission, PermissionMode::Auto.label());
        assert_eq!(preset_of(&form(PermissionMode::Plan)).unwrap().permission, PermissionMode::Plan.label());
        assert_eq!(preset_of(&form(PermissionMode::AcceptEdits)).unwrap().permission, PermissionMode::AcceptEdits.label());
        // 戻す: 表に自動があれば自動のまま・知らせなし
        let mut opts = crate::fake::model(0).new_session;
        opts.ai_permissions = vec![(AiKind::Claude, vec![PermissionMode::AskEach, PermissionMode::Auto, PermissionMode::Plan])];
        let auto = Preset { pc_id: "pc1".into(), ai: "Claude".into(), folder: "C:/Users/x/proj".into(), model: None, effort: None, permission: PermissionMode::Auto.label().to_owned() };
        let mut f = form(PermissionMode::Plan);
        assert!(!apply_preset(&mut f, &opts, &auto));
        assert_eq!(f.permission, PermissionMode::Auto);
        // 表に自動が無ければ（その AI・その時の PC）「毎回聞く」に落とし、知らせる（広い方の「計画」などへは寄せない）
        opts.ai_permissions = vec![(AiKind::Claude, vec![PermissionMode::Plan, PermissionMode::AskEach])];
        assert!(apply_preset(&mut f, &opts, &auto));
        assert_eq!(f.permission, PermissionMode::AskEach);
        // 自動でない権限は知らせない
        let plan = Preset { permission: PermissionMode::Plan.label().to_owned(), ..auto };
        assert!(!apply_preset(&mut f, &opts, &plan));
        assert_eq!(f.permission, PermissionMode::Plan);
    }
}
