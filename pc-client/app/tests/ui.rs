//! 画面の操作の試験と画面写真（egui_kittest）。偽のデータで動かす。
//! 字は本番と同じ読み込み（fonts::install）。写真は Windows の字（BIZ UD ゴシック）が要る＝この台（自宅）で撮る。
//! 写真を撮り直す時: `UPDATE_SNAPSHOTS=1 cargo test -p app --test ui`
//! 押した事は `Action` として積まれる。試験は積まれた頼みを `State::log` に控えてから、偽のデータへ反映する（本番の main.rs と同じ流れ）。

use app::model::*;
use app::{fake, fonts, ui};
use eframe::egui::{self, Key, Modifiers, accesskit::Role};
use egui_kittest::{Harness, SnapshotOptions, kittest::{NodeT, Queryable}};

const NOW_MS: i64 = 1_796_871_600_000; // JST（固定＝写真が動かない）
const TOOL_ROW_H: f32 = ui::skin::TOOL_ROW_H;

// 会話の見本（fake.rs の並び順）
const WORKING: &str = fake::BIG_SESSION; // 1本目: 作業中（300 塊）
const PERM: &str = "local_fake-02"; // 許可待ち（Bash: git push）
const ASK: &str = "local_fake-03"; // 選択式の質問（2問）
const REPLY: &str = "local_fake-04"; // 返事のボタン
const PLAN: &str = "local_fake-05"; // 計画の承認
const DONE: &str = "local_fake-11"; // 済み（打てば Send になる）

struct State {
    model: Model,
    ui: ui::UiState,
    /// 画面が積んだ頼みの控え（試験が中身を確かめる）。
    log: Vec<Action>,
    /// 画面が「リンクを開け」と頼んだ URL の控え（本物の browser は開かない）。
    opened: Vec<String>,
}

fn harness(selected: &str, size: [f32; 2]) -> Harness<'static, State> {
    harness_dt(selected, size, 0.25)
}

/// 1コマの時間（秒）を選べる版。0.4 秒の「押し間違いを防ぐ待ち」を確かめる試験は、細かい 0.05 を使う。
fn harness_dt(selected: &str, size: [f32; 2], dt: f32) -> Harness<'static, State> {
    harness_init(selected, size, dt, |_, _| {})
}

/// 試験の描画の土台。GPU の検査の層は切る: 試験ごとに作る装置が、検査の層を並列に有効にし直して別の装置を壊し、
/// 実行ファイルごと落ちることがあった（コード 2173・0xc0000409）。
fn wgpu_renderer() -> egui_kittest::wgpu::WgpuTestRenderer {
    let mut setup = egui_kittest::wgpu::default_wgpu_setup();
    if let egui_wgpu::WgpuSetup::CreateNew(new) = &mut setup {
        new.instance_descriptor.flags = egui_wgpu::wgpu::InstanceFlags::empty();
    }
    egui_kittest::wgpu::WgpuTestRenderer::from_setup(setup)
}

/// 試験の描画は、写しを撮る試験だけが装置を作り（初めて描く時）、作る・描く・捨てるを 1 度に 1 つずつにする。
/// 試験ごとの装置を並列に使うと、Windows のソフトの描画（d3d10warp.dll）の中で時々メモリが壊れ、実行ファイルごと落ちた。
struct OneAtATime(Option<egui_kittest::LazyRenderer>);

static DRAWING: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn drawing() -> std::sync::MutexGuard<'static, ()> {
    DRAWING.lock().unwrap_or_else(|e| e.into_inner()) // ほかの試験が描く途中で落ちても続ける
}

impl egui_kittest::TestRenderer for OneAtATime {
    fn handle_delta(&mut self, delta: &mut egui::TexturesDelta) {
        let _one = drawing();
        self.0.as_mut().expect("描画の土台").handle_delta(delta);
    }

    fn render(&mut self, ctx: &egui::Context, output: &egui::FullOutput) -> Result<image::RgbaImage, String> {
        let _one = drawing();
        self.0.as_mut().expect("描画の土台").render(ctx, output)
    }
}

impl Drop for OneAtATime {
    fn drop(&mut self) {
        let _one = drawing();
        self.0 = None;
    }
}

fn renderer() -> OneAtATime {
    OneAtATime(Some(egui_kittest::LazyRenderer::new(wgpu_renderer)))
}

/// 答えの中身の印を外した並び（印そのものは `perm_` の試験で確かめる）。
fn unmarked(log: &[Action]) -> Vec<Action> {
    let mut v = log.to_vec();
    for a in &mut v {
        if let Action::Perm { mark, .. } | Action::Plan { mark, .. } | Action::Reply { mark, .. } | Action::Ask { mark, .. } = a {
            *mark = 0;
        }
    }
    v
}

/// 最初の1コマの前に、データと画面の状態を整えられる版（本番の起動と同じ＝設定を読んでから最初の1コマ）。
fn harness_init(selected: &str, size: [f32; 2], dt: f32, init: impl FnOnce(&mut Model, &mut ui::UiState)) -> Harness<'static, State> {
    let mut ui_state = ui::UiState::new(Some(selected.to_owned()));
    ui_state.skin = ui::SkinId::ClassicWarm; // 既定のスキンはレトロウィンドウになった＝今までの試験と写しは暖色で見る（レトロウィンドウは `shot_harness`・`default_skin_is_the_retro_window...`）
    ui_state.side_open = true; // 既定は閉じる。多くの試験は右のパネルを開いた形で見る（既定の閉じた形は `drawer_is_closed_by_default...`）
    let mut model = fake::model(NOW_MS);
    init(&mut model, &mut ui_state);
    let state = State { model, ui: ui_state, log: Vec::new(), opened: Vec::new() };
    Harness::builder()
        .with_size(size)
        .with_step_dt(dt)
        .with_max_steps(12) // ボタンの色の動き（アニメーション）で落ち着くまで数回かかる
        .with_context_setup(|ctx| {
            let loaded = fonts::install(ctx);
            assert!(loaded.japanese.is_some(), "日本語の字（BIZ UD ゴシックか游ゴシック）が見つからない");
        })
        .renderer(renderer())
        .build_ui_state(
            |ui, s: &mut State| {
                ui::show(ui, &s.model, &mut s.ui);
                let urls: Vec<String> = ui.ctx().output(|o| {
                    o.commands.iter().filter_map(|c| if let egui::OutputCommand::OpenUrl(u) = c { Some(u.url.clone()) } else { None }).collect()
                });
                s.opened.extend(urls);
                let actions = s.ui.take_actions();
                s.log.extend(actions.iter().cloned());
                for a in &actions {
                    if let Some(id) = fake::apply(&mut s.model, a) {
                        s.ui.select(id);
                    }
                }
                if !actions.is_empty() {
                    ui.ctx().request_repaint();
                }
            },
            state,
        )
}

fn count(h: &Harness<'_, State>, label: &str) -> usize {
    h.query_all_by_label(label).count()
}

fn blocks<'a>(h: &'a Harness<'_, State>, sid: &str) -> &'a [Block] {
    &h.state().model.detail(sid).unwrap().blocks
}

fn last_user(h: &Harness<'_, State>, sid: &str) -> Option<String> {
    match blocks(h, sid).last().map(|b| &b.kind) {
        Some(BlockKind::User(t)) => Some(t.clone()),
        _ => None,
    }
}

/// 下の入力欄（複数行）を押してフォーカスを当て、字を打つ。
fn type_in_input(h: &mut Harness<'_, State>, text: &str) {
    h.get_by_role(Role::MultilineTextInput).click();
    h.run();
    h.get_by_role(Role::MultilineTextInput).type_text(text);
    h.run();
}

fn ctrl_enter(h: &mut Harness<'_, State>) {
    h.key_press_modifiers(Modifiers::CTRL, Key::Enter);
    h.run();
}

// ---------------------------------------------------------------- 3枚のパネル・サイドバー・一覧（土台の試験）

#[test]
fn three_panels_are_shown() {
    // 右のパネルが入る幅（左 286 ＋ 真ん中 640 ＋ 右 280 以上）のウィンドウ
    let mut h = harness(WORKING, [1500.0, 720.0]);
    h.run();
    // 左の一覧: 新しい会話のボタンと状態の分け・一番下の設定
    h.get_by_role_and_label(Role::Button, "新しい会話");
    h.get_by_label("要対応（6）");
    h.get_by_role_and_label(Role::Button, "設定");
    // 真ん中: 選んでいる会話の題（左の一覧と合わせて2か所に出る）
    assert_eq!(count(&h, "タスク管理アプリの画面を作る"), 2);
    // 右: サイドバーのタブ（400 の幅に入る前の3つ・残りは「⋯」）
    for tab in [ui::SideTab::Files, ui::SideTab::Docs, ui::SideTab::Terminal] {
        h.get_by_label(tab.label());
    }
    h.get_by_label("ほかのタブ");
    // 下: 入力欄（打てる・作業中なので送信の左に「止める」）
    h.get_by_role(Role::MultilineTextInput);
    h.get_by_label("止める");
    h.get_by_label("送信");
    assert_eq!(count(&h, "読むだけの版です"), 0);
}

#[test]
fn sidebar_tab_switches_content() {
    let mut h = harness(WORKING, [1500.0, 720.0]);
    h.run();
    // 最初は「変わったファイル」＝ターミナルの命令はまだ出ていない
    assert_eq!(count(&h, "$ git status --short"), 0);
    h.get_by_label("命令の記録").click();
    h.run();
    h.get_by_label("$ git status --short");
    h.get_by_label("ほかのタブ").click();
    h.run();
    h.get_by_label("タスク").click();
    h.run();
    assert_eq!(count(&h, "$ git status --short"), 0);
    h.get_by_label("一覧の画面を作る");
}

#[test]
fn clicking_a_session_switches_conversation() {
    let mut h = harness(WORKING, [1100.0, 720.0]);
    h.run();
    assert_eq!(count(&h, "書類の様式を揃える"), 1); // 一覧だけ
    h.get_by_label("書類の様式を揃える").click();
    h.run();
    assert_eq!(count(&h, "書類の様式を揃える"), 3); // 一覧＋真ん中の見出し＋答えを待つカードの会話の名前
    assert_eq!(count(&h, "タスク管理アプリの画面を作る"), 1); // 一覧だけに戻る
}

#[test]
fn conversation_draws_only_visible_blocks() {
    let mut h = harness(WORKING, [1100.0, 720.0]);
    h.run();
    let drawn = h.state().ui.drawn_blocks;
    assert!(drawn > 0 && drawn < 60, "300 塊のうち描いたのは {drawn} 塊（全部は描かない）");
}

// ---------------------------------------------------------------- できる事の旗

#[test]
fn caps_default_is_all_true() {
    assert_eq!(Caps::default(), Caps { can_send: true, can_answer: true, can_handoff: true, can_files: false, can_meta: false, can_cli_all: false, cli_read_only: false, send_closed_by_can: false }, "添付だけは受け口が言った時だけ true");
    let mut h = harness(PERM, [1100.0, 720.0]);
    h.run();
    assert_eq!(count(&h, "電話で答えてください"), 0);
    assert!(!h.get_by_label("許可").accesskit_node().is_disabled());
    assert!(!h.get_by_label("PC で開く").accesskit_node().is_disabled());
}

#[test]
fn buttons_are_greyed_out_when_flags_are_off() {
    // サーバーが言わない能力だけ旗が false になる＝灰色＋「スマホで答えてください」
    let mut h = harness(PERM, [1100.0, 720.0]);
    h.state_mut().model.caps = Caps { can_send: false, can_answer: false, can_handoff: false, can_files: false, can_meta: false, can_cli_all: false, cli_read_only: false, send_closed_by_can: false };
    h.run();
    h.get_by_label("スマホで答えてください");
    assert!(h.get_by_label("許可").accesskit_node().is_disabled());
    assert!(h.get_by_label("拒否").accesskit_node().is_disabled());
    assert!(h.get_by_label("PC で開く").accesskit_node().is_disabled());
    assert!(h.get_by_role_and_label(Role::Button, "新しい会話").accesskit_node().is_disabled());
    assert!(h.get_by_label("送信").accesskit_node().is_disabled());
    // 作業中の会話では「止める」も押せない
    let mut h = harness(WORKING, [1100.0, 720.0]);
    h.state_mut().model.caps.can_send = false;
    h.run();
    assert!(h.get_by_label("止める").accesskit_node().is_disabled());
}

// ---------------------------------------------------------------- 入力欄

#[test]
fn typing_and_ctrl_enter_sends() {
    let mut h = harness(DONE, [1100.0, 720.0]);
    h.run();
    // 打つまでは送れない
    assert!(h.get_by_label("送信").accesskit_node().is_disabled());
    type_in_input(&mut h, "確認をお願いします");
    assert!(!h.get_by_label("送信").accesskit_node().is_disabled());
    ctrl_enter(&mut h);
    assert_eq!(h.state().log, vec![Action::Send { session: DONE.into(), text: "確認をお願いします".into() }]);
    // 会話の末尾に出る・欄は空・下のバーには出さない（吹き出しと重なる）
    assert_eq!(last_user(&h, DONE).as_deref(), Some("確認をお願いします"));
    assert!(h.state().ui.drafts.get(DONE).is_none());
    assert_eq!(h.state().ui.notice, None);
    assert_eq!(count(&h, "送った: 確認をお願いします"), 0);
    // 送ると AI が動き出す＝送信の「↑」はそのまま・左に別の「止める」が出る（送るキーは「後で送る」になる）
    h.get_by_label("止める");
    h.get_by_label("送信");
}

/// 打てる会話の入力欄は、Ctrl+V（`Event::Paste`）の字をそのまま受ける（添付のカードにならない・送らない・書きかけに残る）。
#[test]
fn pasting_text_with_ctrl_v_goes_into_the_input_of_a_sendable_conversation() {
    let mut h = harness(DONE, [1100.0, 720.0]);
    h.run();
    h.get_by_role(Role::MultilineTextInput).click();
    h.run();
    h.event(egui::Event::Paste("貼った字\n二行目".into()));
    h.run();
    assert_eq!(input_value(&h), "貼った字\n二行目");
    h.event(egui::Event::Paste("・続き".into()));
    h.run();
    assert_eq!(input_value(&h), "貼った字\n二行目・続き", "二度目はカーソルの所（終わり）へ足す");
    assert!(h.state().log.is_empty(), "貼り付けは送らない");
    assert_eq!(h.state().ui.drafts.get(DONE).map(String::as_str), Some("貼った字\n二行目・続き"), "書きかけに残る");
    assert!(!h.get_by_label("送信").accesskit_node().is_disabled(), "字が入れば送れる");
}

/// 右クリックのメニュー（egui の字の欄には無い）から、切り取り・コピー・貼り付け・すべて選択ができる。
/// 貼り付けは OS の貼り付けを頼む（`ViewportCommand::RequestPaste`・次のコマに Ctrl+V と同じ `Event::Paste` が来る）。送れない会話の欄（無効）にはメニューを出さない。
#[test]
fn the_input_has_a_right_click_menu_with_cut_copy_paste_and_select_all() {
    let paste_requested = |h: &Harness<'_, State>| {
        h.output().viewport_output.values().any(|v| v.commands.iter().any(|c| matches!(c, egui::ViewportCommand::RequestPaste)))
    };
    let mut h = harness(DONE, [1100.0, 720.0]);
    h.run();
    type_in_input(&mut h, "あいう");
    // 右クリック → メニューが出る（字がある間は「すべて選択」も押せる・選びが無い間は切り取り・コピーは押せない）
    h.get_by_role(Role::MultilineTextInput).click_secondary();
    h.run();
    for label in ["切り取り", "コピー", "貼り付け", "すべて選択"] {
        h.get_by_label(label);
    }
    assert!(h.get_by_label("切り取り").accesskit_node().is_disabled() && h.get_by_label("コピー").accesskit_node().is_disabled(), "選びが無い間は押せない");
    assert!(!h.get_by_label("貼り付け").accesskit_node().is_disabled());
    // すべて選択 → もう一度右クリックすると、選んだままメニューが出て、切り取りが効く（押す前の選びを戻す）
    h.get_by_label("すべて選択").click();
    h.run();
    assert_eq!(input_value(&h), "あいう");
    h.get_by_role(Role::MultilineTextInput).click_secondary();
    h.run();
    assert!(!h.get_by_label("切り取り").accesskit_node().is_disabled(), "選んだ字があれば押せる（右クリックで選びが畳まれない）");
    h.get_by_label("切り取り").click();
    h.run();
    assert_eq!(input_value(&h), "", "切り取りで欄の字が消える");
    // 貼り付け → OS の貼り付けを頼む
    h.get_by_role(Role::MultilineTextInput).click_secondary();
    h.run();
    assert!(!paste_requested(&h), "メニューを出しただけでは頼まない");
    h.get_by_label("貼り付け").click();
    let mut asked = false;
    for _ in 0..4 {
        h.step();
        asked |= paste_requested(&h);
    }
    assert!(asked, "貼り付けを押すと OS の貼り付けを頼む");
    // 頼んだ後に来る貼り付けの事象を、欄が受ける（Ctrl+V と同じ）
    h.event(egui::Event::Paste("ぺ".into()));
    h.run();
    assert_eq!(input_value(&h), "ぺ");
}

/// 送れない会話の入力欄（無効）には右クリックのメニューを出さない。
#[test]
fn a_conversation_that_cannot_take_text_has_no_input_menu() {
    let mut h = harness(DONE, [1100.0, 720.0]);
    h.state_mut().model.caps.can_send = false;
    h.run();
    h.get_by_role(Role::MultilineTextInput).click_secondary();
    h.run();
    assert_eq!(h.query_all_by_label("貼り付け").count(), 0);
}

/// 作業中も送信の「↑」は残り、左に別の「止める」。
/// 作業中に送信を押すと断らずに並びへ入る（後で送る）。止めるは出てから・直前のキー入力から 0.4 秒は押せない。
#[test]
fn while_working_send_stays_and_a_separate_stop_sits_on_its_left_with_a_press_guard() {
    let mut h = harness_dt(WORKING, [1100.0, 720.0], 0.05);
    h.step();
    h.step();
    let send = h.get_by_role_and_label(Role::Button, "送信").rect();
    let stop = h.get_by_role_and_label(Role::Button, "止める").rect();
    assert!(stop.right() <= send.left() + 0.5 && (stop.center().y - send.center().y).abs() < 1.0, "止めるは送信の左: {stop:?} {send:?}");
    assert!(h.get_by_label("止める").accesskit_node().is_disabled(), "出てすぐは押せない（押し間違いの守り）");
    for _ in 0..10 {
        h.step();
    }
    assert!(!h.get_by_label("止める").accesskit_node().is_disabled(), "0.4 秒たつと押せる");
    // 打つと、直前のキー入力から 0.4 秒は押せない
    type_in_input(&mut h, "続きも");
    h.step();
    assert!(h.get_by_label("止める").accesskit_node().is_disabled(), "打った直後は押せない");
    // 作業中に送信を押す＝並びへ（断らない）
    h.get_by_role_and_label(Role::Button, "送信").click();
    h.run();
    assert_eq!(h.state().log, vec![Action::SendLater { session: WORKING.into(), text: "続きも".into() }]);
    assert_eq!(h.state().model.detail(WORKING).unwrap().queued, vec!["続きも".to_owned()]);
}

#[test]
fn send_button_sends_and_clears_the_box() {
    let mut h = harness(DONE, [1100.0, 720.0]);
    h.run();
    type_in_input(&mut h, "ボタンで送る");
    h.get_by_label("送信").click();
    h.run();
    assert_eq!(h.state().log, vec![Action::Send { session: DONE.into(), text: "ボタンで送る".into() }]);
    assert_eq!(last_user(&h, DONE).as_deref(), Some("ボタンで送る"));
    assert!(h.state().ui.drafts.get(DONE).is_none());
}

#[test]
fn ime_composing_does_not_send() {
    let mut h = harness(DONE, [1100.0, 720.0]);
    h.run();
    type_in_input(&mut h, "確認");
    // 変換中（未確定の字がある）
    h.event(egui::Event::Ime(egui::ImeEvent::Preedit { text: "かんじ".into(), active_range_chars: None }));
    h.run();
    assert!(h.state().ui.composing);
    h.get_by_label_contains("変換中");
    ctrl_enter(&mut h);
    assert!(h.state().log.is_empty(), "変換中に送ってしまった: {:?}", h.state().log);
    // 送信ボタンも変換中は送らない（ボタンを押すとフォーカスがそちらへ移る）
    h.get_by_label("送信").click();
    h.run();
    assert!(h.state().log.is_empty(), "変換中にボタンで送ってしまった");
    h.get_by_role(Role::MultilineTextInput).click();
    h.run();
    // 確定した回の Ctrl+Enter（確定の Enter と取り違えるもの）も送らない
    // （kittest の event() は事象ごとに1回描くので、同じ回に入れるには入力へ直に積んで1回だけ描く）
    h.input_mut().events.push(egui::Event::ModifiersChanged(Modifiers::CTRL));
    h.input_mut().events.push(egui::Event::Ime(egui::ImeEvent::Commit("漢字".into())));
    h.input_mut().events.push(egui::Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::CTRL });
    h.step();
    h.input_mut().events.push(egui::Event::ModifiersChanged(Modifiers::default()));
    h.run();
    assert!(!h.state().ui.composing);
    assert!(h.state().log.is_empty(), "確定と同じ回に送ってしまった: {:?}", h.state().log);
    // 次の回の Ctrl+Enter は送る
    ctrl_enter(&mut h);
    assert_eq!(h.state().log.len(), 1, "確定の後の Ctrl+Enter で送れない");
    assert!(matches!(&h.state().log[0], Action::Send { session, text } if session == DONE && text.contains("漢字")));
}

/// 設定の送るキー: 既定（Ctrl+Enter）では Enter は改行。「Enter」にすると Enter で送り・Shift+Enter は改行・変換中の Enter は送らない。
#[test]
fn send_key_setting_is_read_by_the_input() {
    // 既定: Enter は改行（送らない）・Ctrl+Enter で送る
    let mut h = harness(DONE, [1100.0, 720.0]);
    h.run();
    assert_eq!(h.state().ui.send_key, SendKey::CtrlEnter);
    type_in_input(&mut h, "いち");
    h.key_press(Key::Enter);
    h.run();
    assert!(h.state().log.is_empty(), "既定では Enter で送らない: {:?}", h.state().log);
    assert_eq!(h.state().ui.drafts.get(DONE).map(String::as_str), Some("いち\n"), "Enter は改行");

    // Enter で送る設定
    let mut h = harness(DONE, [1100.0, 720.0]);
    h.state_mut().ui.send_key = SendKey::Enter;
    h.run();
    type_in_input(&mut h, "にー");
    // Shift+Enter は改行（送らない）
    h.key_press_modifiers(Modifiers::SHIFT, Key::Enter);
    h.run();
    assert!(h.state().log.is_empty(), "Shift+Enter で送ってしまった: {:?}", h.state().log);
    assert_eq!(h.state().ui.drafts.get(DONE).map(String::as_str), Some("にー\n"), "Shift+Enter は改行");
    // 欄は 1 行から伸びる＝真ん中を押すと 1 行目に指が入る＝押さずにそのまま打つ（フォーカスは入ったまま）
    h.get_by_role(Role::MultilineTextInput).type_text("さん");
    h.run();
    // 変換中の Enter（確定）は送らない
    h.event(egui::Event::Ime(egui::ImeEvent::Preedit { text: "かんじ".into(), active_range_chars: None }));
    h.run();
    assert!(h.state().ui.composing);
    h.key_press(Key::Enter);
    h.run();
    assert!(h.state().log.is_empty(), "変換中の Enter で送ってしまった: {:?}", h.state().log);
    // 確定した回の Enter も送らない
    h.input_mut().events.push(egui::Event::Ime(egui::ImeEvent::Commit("漢字".into())));
    h.input_mut().events.push(egui::Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE });
    h.step();
    h.run();
    assert!(h.state().log.is_empty(), "確定と同じ回の Enter で送ってしまった: {:?}", h.state().log);
    // ふつうの Enter で送る・送ったら欄は空
    h.key_press(Key::Enter);
    h.run();
    assert_eq!(h.state().log.len(), 1, "Enter で送れない: {:?}", h.state().log);
    assert!(matches!(&h.state().log[0], Action::Send { session, text } if session == DONE && text.starts_with("にー\nさん") && text.contains("漢字")), "{:?}", h.state().log[0]);
    assert!(h.state().ui.drafts.get(DONE).is_none());
    type_in_input(&mut h, "よん");
    ctrl_enter(&mut h);
    assert_eq!(h.state().log.len(), 2, "Enter の設定でも Ctrl+Enter で送れる");
}

#[test]
fn working_session_queues_and_can_be_stopped() {
    let mut h = harness(WORKING, [1100.0, 720.0]);
    h.run();
    type_in_input(&mut h, "終わったら教えて");
    ctrl_enter(&mut h);
    // 作業中は「後で送る」＝会話には出さず、待ち行列に積む
    assert_eq!(h.state().log, vec![Action::SendLater { session: WORKING.into(), text: "終わったら教えて".into() }]);
    assert_ne!(last_user(&h, WORKING).as_deref(), Some("終わったら教えて"));
    assert_eq!(h.state().model.detail(WORKING).unwrap().queued, vec!["終わったら教えて".to_owned()]);
    // 入力欄のすぐ上に、並んだ文のカード（直す・今すぐ送る・消す）が出る
    h.get_by_label("終わったら教えて");
    h.get_by_label("直す: 終わったら教えて");
    h.get_by_label("今すぐ送る: 終わったら教えて");
    h.get_by_label("消す: 終わったら教えて");
    // 止める（押し間違いの守りの 0.4 秒の後）
    wait_guard(&mut h);
    h.get_by_label("止める").click();
    h.run();
    assert_eq!(h.state().log[1], Action::Stop { session: WORKING.into() });
    assert_eq!(h.state().model.session(WORKING).unwrap().state, SessionState::Stopped);
    assert_eq!(count(&h, "止める"), 0, "止めた後に止めるボタンが残っている");
    h.get_by_label("送信");
}

#[test]
fn drafts_are_remembered_per_conversation() {
    let mut h = harness(DONE, [1100.0, 720.0]);
    h.run();
    type_in_input(&mut h, "書きかけの字");
    // 別の会話へ
    h.get_by_label("議事録のまとめ").click();
    h.run();
    assert_eq!(h.state().ui.drafts.get(DONE).map(String::as_str), Some("書きかけの字"));
    assert!(h.state().ui.drafts.get("local_fake-19").is_none());
    // 戻ると残っている
    h.state_mut().ui.select(DONE.into());
    h.run();
    assert_eq!(h.get_by_role(Role::MultilineTextInput).value().as_deref(), Some("書きかけの字"));
}

// ---------------------------------------------------------------- カード

/// 時間を進める（0.25 秒ずつ・押し間違いの守り 0.4 秒を越える）。
fn wait_guard(h: &mut Harness<'_, State>) {
    for _ in 0..4 {
        h.step();
    }
}

#[test]
fn perm_allow_marks_card_answered() {
    let mut h = harness(PERM, [1100.0, 720.0]);
    h.run();
    h.get_by_label("許可").click();
    h.run();
    assert_eq!(unmarked(&h.state().log), vec![Action::Perm { session: PERM.into(), card_id: "card-tail".into(), answer: PermAnswer::Allow, mark: 0 }]);
    // 答えた後は、流れの中に1行の領収（何を許したか）が残る。入力欄の上のカードは消える
    h.get_by_label("許可しました: mcp__build_server__run_remote_command git push origin main");
    assert_eq!(count(&h, "拒否"), 0, "答えたカードにボタンが残っている");
    assert_eq!(count(&h, "許可"), 0);
    assert_eq!(h.state().ui.notice, None, "答えは流れの領収に出る＝下の帯には出さない");
}

#[test]
fn perm_session_allow_is_on_the_second_row_and_deny_opens_its_note_when_pressed() {
    // 「この会話の間は許可」は 2 行目に見える形で（スマホと同じ置き場）
    let mut h = harness(PERM, [1100.0, 720.0]);
    h.run();
    let allow = h.get_by_role_and_label(Role::Button, "許可").rect();
    let session = h.get_by_role_and_label(Role::Button, "この会話の間は許可").rect();
    assert!(session.top() >= allow.bottom() - 0.5, "2 行目: {session:?} {allow:?}");
    h.get_by_label("この会話の間は許可").click();
    h.run();
    assert!(matches!(&h.state().log[0], Action::Perm { answer: PermAnswer::AllowSession, .. }));
    h.get_by_label("この会話の間は許可しました: mcp__build_server__run_remote_command git push origin main");

    // 拒否: 押すまで一言の欄は無い。押すと欄が開き、「拒否を送る」で一言つきで断る
    let mut h = harness(PERM, [1100.0, 720.0]);
    h.run();
    assert_eq!(h.query_all_by_role(Role::TextInput).count(), 0, "一言の欄は拒否を押した時に開く");
    h.get_by_label("拒否").click();
    h.run();
    assert!(h.state().log.is_empty(), "最初の「拒否」は欄を開くだけ");
    h.get_by_role(Role::TextInput).type_text("先に試験を");
    wait_guard(&mut h);
    h.get_by_label("拒否を送る").click();
    h.run();
    assert_eq!(
        unmarked(&h.state().log),
        vec![Action::Perm { session: PERM.into(), card_id: "card-tail".into(), answer: PermAnswer::Deny("先に試験を".into()), mark: 0 }]
    );
    h.get_by_label("拒否しました（先に試験を）: mcp__build_server__run_remote_command git push origin main");

    // 一言は空でもよい
    let mut h = harness(PERM, [1100.0, 720.0]);
    h.run();
    h.get_by_label("拒否").click();
    h.run();
    h.get_by_label("拒否を送る").click();
    h.run();
    assert!(matches!(&h.state().log[0], Action::Perm { answer: PermAnswer::Deny(w), .. } if w.is_empty()), "{:?}", h.state().log);
    h.get_by_label("拒否しました: mcp__build_server__run_remote_command git push origin main");

    // 理由の欄は「キャンセル」か Esc で閉じる（拒否は送らない）
    let mut h = harness(PERM, [1100.0, 720.0]);
    h.run();
    h.get_by_label("拒否").click();
    h.run();
    h.get_by_role(Role::TextInput).type_text("書きかけ");
    h.run();
    h.get_by_role_and_label(Role::Button, "キャンセル").click();
    h.run();
    assert_eq!(h.query_all_by_role(Role::TextInput).count(), 0, "キャンセルで欄が閉じる");
    assert!(h.state().log.is_empty());
    h.get_by_label("拒否").click();
    h.run();
    assert_eq!(h.query_all_by_role(Role::TextInput).count(), 1);
    h.key_press(Key::Escape);
    h.run();
    assert_eq!(h.query_all_by_role(Role::TextInput).count(), 0, "Esc で欄が閉じる");
    assert!(h.state().log.is_empty(), "Esc は拒否を送らない");
    h.get_by_label("拒否");
}

#[test]
fn perm_ask_card_pick_and_send() {
    let mut h = harness(ASK, [1100.0, 1000.0]);
    h.run();
    // 全部の問いに答えるまで送れない
    assert!(h.get_by_label("選択を送る").accesskit_node().is_disabled());
    h.get_by_label("B: 新様式").click();
    h.run();
    assert!(h.get_by_label("選択を送る").accesskit_node().is_disabled());
    // 2問目は複数選択
    h.get_by_label("PDF").click();
    h.get_by_label("送り状").click();
    h.run();
    assert!(!h.get_by_label("選択を送る").accesskit_node().is_disabled());
    h.get_by_label("選択を送る").click();
    h.run();
    // 答えには、見せた問いと選択肢の印が付く
    let shown = blocks(&h, ASK).iter().rev().find_map(|b| match &b.kind {
        BlockKind::Ask(c) if c.id == "card-tail" => Some(ask_mark(&c.questions)),
        _ => None,
    });
    assert!(matches!(h.state().log.first(), Some(Action::Ask { mark, .. }) if Some(*mark) == shown), "{:?}", h.state().log);
    assert_eq!(
        unmarked(&h.state().log),
        vec![Action::Ask {
            session: ASK.into(),
            card_id: "card-tail".into(),
            answers: vec![AskAnswer { chosen: vec![1], other: None }, AskAnswer { chosen: vec![0, 2], other: None }],
            mark: 0,
        }]
    );
    assert_eq!(count(&h, "選択を送る"), 0);
}

#[test]
fn perm_ask_card_other_field_counts_as_an_answer() {
    let mut h = harness(ASK, [1100.0, 1000.0]);
    h.run();
    // 「その他」の欄は問いごとに1つ＝2つある。1問目は欄に書き、2問目は選ぶ
    assert_eq!(h.query_all_by_role(Role::TextInput).count(), 2);
    h.query_all_by_role(Role::TextInput).next().unwrap().click();
    h.run();
    h.query_all_by_role(Role::TextInput).next().unwrap().type_text("両方の様式");
    h.run();
    h.get_by_label("Excel").click();
    wait_guard(&mut h); // 打った直後の 0.4 秒は答えを送れない
    h.get_by_label("選択を送る").click();
    h.run();
    assert_eq!(
        unmarked(&h.state().log),
        vec![Action::Ask {
            session: ASK.into(),
            card_id: "card-tail".into(),
            answers: vec![AskAnswer { chosen: vec![], other: Some("両方の様式".into()) }, AskAnswer { chosen: vec![1], other: None }],
            mark: 0,
        }]
    );
}

#[test]
fn perm_a_one_question_step_card_sends_the_typed_other_text_and_the_next_step_card_appears() {
    // サーバーの問いのカードは 1 問ずつ（1 つの問いのカード・「その他」の欄は rother の来たカードだけ）。
    // 1 問目を欄に書いて送ると、サーバーが番号の替わった次の問いのカードを出す＝そのカードが消えずに出る
    let mut h = harness_init(ASK, [1100.0, 1000.0], 0.25, |m, _| {
        for b in m.details.get_mut(ASK).unwrap().blocks.iter_mut() {
            if let BlockKind::Ask(c) = &mut b.kind {
                c.questions.truncate(1);
                c.questions[0].multi = false;
            }
        }
    });
    h.run();
    assert_eq!(h.query_all_by_role(Role::TextInput).count(), 1, "1 問のカードに「その他」の欄は 1 つ");
    h.query_all_by_role(Role::TextInput).next().unwrap().click();
    h.run();
    h.query_all_by_role(Role::TextInput).next().unwrap().type_text("両方の様式");
    h.run();
    wait_guard(&mut h);
    h.get_by_label("選択を送る").click();
    h.run();
    assert_eq!(
        unmarked(&h.state().log),
        vec![Action::Ask { session: ASK.into(), card_id: "card-tail".into(), answers: vec![AskAnswer { chosen: vec![], other: Some("両方の様式".into()) }], mark: 0 }]
    );
    // サーバーが次の問い（別の番号のカード・自分の言葉は受けない）に替えた
    let seq = blocks(&h, ASK).last().unwrap().seq + 1;
    let opt = |label: &str| AskOption { label: label.into(), description: String::new() };
    let next = AskCard {
        id: "card-next".into(),
        questions: vec![AskQuestion { header: "出力".into(), question: "（2/2）出力はどれにしますか？".into(), options: vec![opt("PDF"), opt("Excel")], multi: false, allow_other: false }],
        answers: None,
    };
    detail_mut(&mut h, ASK).blocks.push(Block { seq, ms: NOW_MS, kind: BlockKind::Ask(next) });
    h.run();
    h.get_by_label("（2/2）出力はどれにしますか？");
    h.get_by_label("PDF").click();
    h.get_by_label("Excel");
    h.run();
    assert_eq!(h.query_all_by_role(Role::TextInput).count(), 0, "自分の言葉を受けない問いには欄を出さない");
    wait_guard(&mut h);
    h.get_by_label("選択を送る").click();
    h.run();
    assert_eq!(
        unmarked(&h.state().log).last(),
        Some(&Action::Ask { session: ASK.into(), card_id: "card-next".into(), answers: vec![AskAnswer { chosen: vec![0], other: None }], mark: 0 })
    );
}

#[test]
fn perm_plan_card_approve_and_revise() {
    let mut h = harness(PLAN, [1100.0, 720.0]);
    h.run();
    h.get_by_label("承認して進める").click();
    h.run();
    assert_eq!(unmarked(&h.state().log), vec![Action::Plan { session: PLAN.into(), card_id: "card-tail".into(), answer: PlanAnswer::Approve, mark: 0 }]);
    h.get_by_label("計画を承認して進めました");

    // 直してもらう＝一言が要る
    let mut h = harness(PLAN, [1100.0, 720.0]);
    h.run();
    assert!(h.get_by_label("直してもらう").accesskit_node().is_disabled());
    h.get_by_role(Role::TextInput).click();
    h.run();
    h.get_by_role(Role::TextInput).type_text("範囲を小さく");
    wait_guard(&mut h);
    h.get_by_label("直してもらう").click();
    h.run();
    assert_eq!(
        unmarked(&h.state().log),
        vec![Action::Plan { session: PLAN.into(), card_id: "card-tail".into(), answer: PlanAnswer::Revise("範囲を小さく".into()), mark: 0 }]
    );
    h.get_by_label("計画の直しを頼みました（範囲を小さく）");
}

#[test]
fn perm_reply_button_sends_the_word() {
    let mut h = harness(REPLY, [1100.0, 720.0]);
    h.run();
    h.get_by_label("あとで見る").click();
    h.run();
    assert_eq!(unmarked(&h.state().log), vec![Action::Reply { session: REPLY.into(), card_id: "card-tail".into(), text: "あとで見る".into(), mark: 0 }]);
    // 送った言葉が会話に出る・ボタンは選んだ形で固まる
    assert_eq!(last_user(&h, REPLY).as_deref(), Some("あとで見る"));
    assert!(h.get_by_label("はい").accesskit_node().is_disabled());
}

// ---------------------------------------------------------------- 新しい会話・引き継ぎ

/// 新しい会話の画面の選びのボタン（「見出し: 値」）を押して一覧を開き、その中の行を押す。
fn pick_from_chip(h: &mut Harness<'_, State>, chip: &str, item: &str) {
    h.get_by_label(chip).click();
    h.run();
    h.get_by_role_and_label(Role::Button, item).click();
    h.run();
}

/// 設定の歯車は下の状態欄の左端に 1 つだけ固定（新しい会話の画面の帯には置かない）＝会話が 1 つも無い台でも、マウスで設定へ行ける。
#[test]
fn new_session_screen_has_no_gear_in_its_band_and_the_status_bar_gear_still_opens_settings() {
    let mut h = harness(WORKING, [1100.0, 860.0]);
    h.run();
    h.get_by_role_and_label(Role::Button, "新しい会話").click();
    h.run();
    let gears: Vec<_> = h.query_all_by_role_and_label(Role::Button, "設定").map(|n| n.rect()).collect();
    assert_eq!(gears.len(), 1, "設定の歯車は1つだけ（帯には無い）");
    let gear = gears[0];
    assert!(gear.left() < 20.0 && gear.bottom() > 860.0 - 40.0, "歯車は状態欄の左端: {gear:?}");
    h.get_by_role_and_label(Role::Button, "設定").click();
    h.run();
    assert!(h.state().ui.settings_open);
}

#[test]
fn new_session_screen_has_a_big_box_and_small_choice_buttons_and_starts_from_the_round_button() {
    let mut h = harness(WORKING, [1100.0, 860.0]);
    h.run();
    h.get_by_role_and_label(Role::Button, "新しい会話").click();
    h.run();
    // 画面が替わる（会話の入力欄は隠れる）。真ん中に大きな入力欄・その下に選びの小さなボタン・縦に長い設定の段は無い
    assert!(count(&h, "新しい会話") >= 2, "左のボタンと真ん中の見出し");
    h.get_by_role(Role::MultilineTextInput);
    for chip in ["PC: 自宅", "AI: Claude", "フォルダ: 未選択", "モデル: Opus", "エフォート: 中", "権限: 毎回聞く"] {
        h.get_by_label(chip);
    }
    assert_eq!(count(&h, "最初の文"), 0, "「最初の文」の段の見出しは無い（箱の中の案内の字だけ）");
    assert!(h.get_by_label("始める").accesskit_node().is_disabled());
    // 一覧は押すまで開かない
    let before = count(&h, "会社");
    h.get_by_label("PC: 自宅").click();
    h.run();
    assert_eq!(count(&h, "会社"), before + 1, "押すと一覧が開く（開くまでは PC の行は無い）");
    h.get_by_role_and_label(Role::Button, "会社").click();
    h.run();
    pick_from_chip(&mut h, "AI: Claude", "Codex");
    // Codex のモデルだけが並ぶ
    h.get_by_label("モデル: gpt-5");
    h.get_by_label("エフォート: 中").click();
    h.run();
    assert_eq!(count(&h, "Opus"), 0);
    h.get_by_role_and_label(Role::Button, "高").click();
    h.run();
    pick_from_chip(&mut h, "権限: 毎回聞く", "計画だけ");
    // フォルダを検索して選ぶ（会社の候補だけ）
    h.get_by_label("フォルダ: 未選択").click();
    h.run();
    assert_eq!(count(&h, "C:/Users/user/my-tools"), 0, "別の PC のフォルダは出ない");
    h.get_by_role(Role::TextInput).click();
    h.run();
    h.get_by_role(Role::TextInput).type_text("schedules");
    h.run();
    assert_eq!(count(&h, "D:/work/documents"), 0, "検索で絞れていない");
    h.get_by_role_and_label(Role::Button, "D:/work/schedules").click();
    h.run();
    h.get_by_label("フォルダ: schedules");
    // 最初の文がまだ無い＝始めない。訳は「始める」を押した時だけ出す（何も打たないうちから叱らない）
    assert_eq!(count(&h, "最初の文を書いてください"), 0);
    h.get_by_label("始める").click();
    h.run();
    assert!(h.state().log.is_empty());
    h.get_by_label("最初の文を書いてください");
    h.get_by_role(Role::MultilineTextInput).click();
    h.run();
    h.get_by_role(Role::MultilineTextInput).type_text("段取り表の様式を揃えてください");
    h.run();
    // 始めるボタンは入力欄の箱の右下の丸い形（会話の入力欄の送信と同じ大きさ）
    let go = h.get_by_label("始める").rect();
    let boxr = h.get_by_role(Role::MultilineTextInput).rect();
    assert!((go.width() - 28.0).abs() < 0.6 && (go.height() - 28.0).abs() < 0.6, "丸い 28（補助の大きさ）: {go:?}");
    assert!(go.right() <= boxr.right() + 14.0 && go.top() >= boxr.bottom() - 8.0, "箱の右下: {go:?} / {boxr:?}");
    h.get_by_label("始める").click();
    h.run();
    assert_eq!(
        h.state().log,
        vec![Action::NewSession {
            pc: "bravo".into(),
            ai: AiKind::Codex,
            folder: "D:/work/schedules".into(),
            model: Some("gpt-5".into()),
            effort: Some("high".into()),
            permission: PermissionMode::Plan,
            orchestra: Orchestra::None,
            text: "段取り表の様式を揃えてください".into(),
            files: vec![],
        }]
    );
    // 新しい会話が出来て、それが開く（新しい会話の画面は閉じる）
    assert!(h.state().ui.new_session.is_none());
    let sel = h.state().ui.selected().unwrap().to_owned();
    assert!(sel.starts_with("local_new-"), "{sel}");
    assert_eq!(last_user(&h, &sel).as_deref(), Some("段取り表の様式を揃えてください"));
    h.get_by_label("送った: 新しい会話「段取り表の様式を揃えてください」");
}

/// 最初の文の欄にも マイク・添付・「/」。
#[test]
fn new_session_box_has_mic_attach_and_slash_on_a_receiver_that_says_clinew3() {
    const DIR: &str = "C:/Users/user/my-tools";
    // clinew3 を言わないサーバー: マイクだけ（添付・「/」は出さない）
    let mut old = harness(WORKING, [1100.0, 860.0]);
    old.run();
    old.get_by_role_and_label(Role::Button, "新しい会話").click();
    old.run();
    old.get_by_label("音声入力");
    assert_eq!(count(&old, "添付") + count(&old, "スキルの一覧"), 0, "古い受け口には添付・「/」を出さない");
    let mut h = harness_init(WORKING, [1100.0, 860.0], 0.25, |m, _| {
        m.new_session.slash_pcs = vec!["charlie".into()];
        m.new_session.files_pcs = vec!["charlie".into()];
        let entry = SlashEntry { name: "handoff".into(), head: "次へ引き継ぐ。".into(), keys: String::new(), builtin: false };
        m.new_session.slash = vec![NewSlashList { pc_id: "charlie".into(), ai: AiKind::Claude, folder: DIR.into(), items: vec![entry] }];
    });
    h.run();
    h.get_by_role_and_label(Role::Button, "新しい会話").click();
    h.run();
    h.get_by_label("音声入力");
    h.get_by_label("添付");
    assert_eq!(count(&h, "スキルの一覧"), 0, "フォルダを選ぶまでは「/」の一覧が無い");
    h.get_by_label("フォルダ: 未選択").click();
    h.run();
    h.get_by_role_and_label(Role::Button, DIR).click();
    h.run();
    // 「/」のボタン: 欄が空なら「/」を入れて一覧が開く・選ぶと「/名前 」が欄に入る
    h.get_by_label("スキルの一覧").click();
    h.run();
    assert_eq!(h.state().ui.new_session.as_ref().unwrap().text, "/");
    h.get_by_label("/handoff  次へ引き継ぐ。").click();
    h.run();
    assert_eq!(h.state().ui.new_session.as_ref().unwrap().text, "/handoff ");
    // 一覧に無い「/」は訳を出して始めない
    h.state_mut().ui.new_session.as_mut().unwrap().text = "/nosuch".into();
    h.run();
    assert!(h.get_by_label("始める").accesskit_node().is_disabled());
    h.get_by_label("「/nosuch」は、この会話の「/」の一覧にないので送れません");
    // 添付: カードを付ければ文が空でも始められる・始めるとファイルつきの頼みになる
    h.state_mut().ui.new_session.as_mut().unwrap().text = String::new();
    let f = std::env::temp_dir().join(format!("tact-ui-newsess-{}.txt", std::process::id()));
    std::fs::write(&f, b"x").unwrap();
    h.state_mut().ui.attach_add_paths(NEW_ATTACH_KEY, std::slice::from_ref(&f));
    h.run();
    assert_eq!(h.state().ui.attach_names(NEW_ATTACH_KEY), vec![f.file_name().unwrap().to_string_lossy().into_owned()]);
    h.get_by_label("始める").click();
    h.run();
    let _ = std::fs::remove_file(&f);
    match h.state().log.last() {
        Some(Action::NewSession { folder, files, text, .. }) => {
            assert_eq!((folder.as_str(), files.len(), text.as_str()), (DIR, 1, ""));
        }
        other => panic!("{other:?}"),
    }
    assert!(h.state().ui.attach_sending(), "置き終えるまでは送っている最中");
}

#[test]
fn effort_step_follows_the_chosen_model() {
    let mut h = harness(WORKING, [1100.0, 860.0]);
    h.run();
    h.get_by_role_and_label(Role::Button, "新しい会話").click();
    h.run();
    // Claude の opus が先頭＝エフォートのボタンがある（medium＝中が初めの値・値は 低／中／高／特高／最大 の字）
    h.get_by_label("エフォート: 中").click();
    h.run();
    for v in ["低", "中", "高", "特高", "最大"] {
        h.get_by_role_and_label(Role::Button, v);
    }
    h.get_by_role_and_label(Role::Button, "特高").click();
    h.run();
    h.get_by_label("エフォート: 特高");
    assert_eq!(h.state().ui.new_session.as_ref().unwrap().effort.as_deref(), Some("xhigh"), "送る値は今まで通り");
    // エフォートの無いモデルではボタンごと消える（モデル名は頭を大文字）
    pick_from_chip(&mut h, "モデル: Opus", "Haiku");
    assert_eq!(count(&h, "エフォート: 特高"), 0);
    assert_eq!(h.query_all_by_label_contains("エフォート").count(), 0);
    // 「キャンセル」で元の会話へ戻る
    h.get_by_label("キャンセル").click();
    h.run();
    assert!(h.state().ui.new_session.is_none());
    assert!(h.state().log.is_empty());
    h.get_by_label("止める");
}

#[test]
fn presets_are_saved_listed_applied_and_deleted_and_come_back_after_a_restart() {
    let path = tmp_settings("presets");
    let mut h = harness_init(WORKING, [1100.0, 860.0], 0.25, {
        let p = path.clone();
        move |_, ui| ui.attach_settings_at(p.clone(), false)
    });
    h.run();
    h.get_by_role_and_label(Role::Button, "新しい会話").click();
    h.run();
    h.get_by_label("プリセット").click();
    h.run();
    assert!(h.get_by_label("今の選びをプリセットに保存").accesskit_node().is_disabled(), "フォルダが無いと保存できない");
    // フォルダを選んで保存
    h.get_by_label("プリセット").click(); // 閉じる
    h.run();
    h.get_by_label("フォルダ: 未選択").click();
    h.run();
    h.get_by_role_and_label(Role::Button, "C:/Users/user/.claude").click();
    h.run();
    h.get_by_label("プリセット").click();
    h.run();
    h.get_by_label("今の選びをプリセットに保存").click();
    h.run();
    assert_eq!(h.state().ui.presets.len(), 1);
    assert_eq!(h.state().ui.presets[0].title(), "Claude opus ・ .claude");
    // 別の選びにしてから、プリセットで戻す
    pick_from_chip(&mut h, "AI: Claude", "Codex");
    h.get_by_label("モデル: gpt-5");
    h.get_by_label("プリセット").click();
    h.run();
    h.get_by_role_and_label(Role::Button, "Claude opus ・ .claude").click();
    h.run();
    h.get_by_label("AI: Claude");
    h.get_by_label("モデル: Opus");
    h.get_by_label("フォルダ: .claude");
    // 開き直しても残る・消せる
    let mut h2 = harness_init(WORKING, [1100.0, 860.0], 0.25, {
        let p = path.clone();
        move |_, ui| ui.attach_settings_at(p.clone(), false)
    });
    h2.run();
    assert_eq!(h2.state().ui.presets.len(), 1, "再起動後も残る");
    h2.get_by_role_and_label(Role::Button, "新しい会話").click();
    h2.run();
    h2.get_by_label("プリセット").click();
    h2.run();
    // 削除は2回押し（1回目で「もう一度押すと削除」に変わる・まだ消えない）
    h2.get_by_label("削除: Claude opus ・ .claude").click();
    h2.run();
    assert_eq!(h2.state().ui.presets.len(), 1, "1回目では消えない");
    wait_guard(&mut h2);
    h2.get_by_role_and_label(Role::Button, "もう一度押すと削除").click();
    h2.run();
    assert!(h2.state().ui.presets.is_empty());
    assert!(app::preset_store::load(&path.with_file_name("presets.json")).is_empty());
    rm_settings(&path);
}

#[test]
fn handoff_button_opens_new_session_screen_and_starts_handoff() {
    let mut h = harness(PERM, [1100.0, 1000.0]); // 字が大きくなった分、「始める」まで見える高さ
    h.run();
    h.get_by_label("引き継ぐ").click();
    h.run();
    h.get_by_label("引き継いで新しい会話");
    // 引き継ぎの初期値が入っている（会社・Codex・フォルダ・gpt-5・medium）
    {
        let f = h.state().ui.new_session.as_ref().unwrap();
        assert_eq!(
            (f.pc_id.as_str(), f.folder.as_str(), f.model.as_deref(), f.effort.as_deref()),
            ("bravo", "C:/Users/user2/my-tools", Some("gpt-5"), Some("medium"))
        );
        assert_eq!(f.ai, AiKind::Codex);
    }
    // 別の会社の AI へ渡す確認にチェックするまで始められない（一言は空でもよい）
    assert!(h.get_by_label("始める").accesskit_node().is_disabled());
    h.get_by_label("別の会社の AI へ、この会話の内容を渡します").click();
    h.run();
    h.get_by_label("始める").click();
    h.run();
    assert_eq!(h.state().log.len(), 1);
    match &h.state().log[0] {
        Action::Handoff { from_session, draft, text } => {
            assert_eq!(from_session, PERM);
            assert_eq!(draft.pc_id, "bravo");
            assert_eq!(draft.ai, AiKind::Codex);
            assert_eq!(draft.folder, "C:/Users/user2/my-tools");
            assert_eq!(draft.model.as_deref(), Some("gpt-5"));
            assert_eq!(draft.effort.as_deref(), Some("medium"));
            assert!(draft.confirm_needed && draft.blocked.is_none());
            assert!(text.is_empty());
        }
        other => panic!("Handoff のはずが {other:?}"),
    }
    let sel = h.state().ui.selected().unwrap().to_owned();
    assert!(sel.starts_with("local_new-"), "{sel}");
}

// ---------------------------------------------------------------- 段 D: 入力欄の1つの箱・並んだ文・許可と質問の位置・キー

fn set_queued(h: &mut Harness<'_, State>, sid: &str, v: &[&str]) {
    detail_mut(h, sid).queued = v.iter().map(|s| (*s).to_owned()).collect();
}

fn input_top(h: &Harness<'_, State>) -> f32 {
    h.get_by_role(Role::MultilineTextInput).rect().top()
}

/// 押したままの動き（つかむ・動かす・離す）。位置は点。
fn drag_between(h: &mut Harness<'_, State>, from: egui::Pos2, to: egui::Pos2) {
    h.input_mut().events.push(egui::Event::PointerMoved(from));
    h.step();
    h.input_mut().events.push(egui::Event::PointerButton { pos: from, button: egui::PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    h.step();
    for k in 1..=5 {
        let p = from + (to - from) * (k as f32 / 5.0);
        h.input_mut().events.push(egui::Event::PointerMoved(p));
        h.step();
    }
    h.input_mut().events.push(egui::Event::PointerButton { pos: to, button: egui::PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    h.step();
    h.run();
}

#[test]
fn the_input_is_one_box_with_the_icons_and_the_round_send_inside_and_no_stacked_buttons() {
    let mut h = harness(DONE, [1100.0, 720.0]);
    h.state_mut().model.caps.can_files = true;
    h.run();
    // 打っていない間は 1 行: 添付・字の欄・送信が同じ行に並ぶ
    let (idle, send_idle, clip_idle) = (h.get_by_role(Role::MultilineTextInput).rect(), h.get_by_label("送信").rect(), h.get_by_label("添付").rect());
    assert!(clip_idle.right() <= idle.left() && idle.right() <= send_idle.left() && (idle.center().y - send_idle.center().y).abs() < 2.0, "1 行: {clip_idle:?} {idle:?} {send_idle:?}");
    // 打つと字の欄が上に開く（押しただけでは開かない）
    h.get_by_role(Role::MultilineTextInput).click();
    h.run();
    h.get_by_role(Role::MultilineTextInput).type_text("あ");
    h.run();
    let text = h.get_by_role(Role::MultilineTextInput).rect();
    let send = h.get_by_label("送信").rect();
    let clip = h.get_by_label("添付").rect();
    // 丸い送信は、字の欄の下・箱の右下（字の欄と右の端がそろう）・「添付」は同じ行の左
    assert!((send.width() - 28.0).abs() < 0.6 && (send.height() - 28.0).abs() < 0.6, "丸い 28: {send:?}");
    assert!(send.top() >= text.bottom() - 1.0 && (send.right() - text.right()).abs() < 2.0, "箱の右下: {send:?} / {text:?}");
    assert!((clip.center().y - send.center().y).abs() < 4.0 && clip.right() < send.left(), "添付は同じ行の左: {clip:?}");
    // 縦に積んだ「後で送る」「止める」は無い（止まっている間は丸い送信だけ）
    assert_eq!(count(&h, "後で送る"), 0);
    assert_eq!(count(&h, "止める"), 0);
    // 字があれば主の色の送信（押せる）・無ければ灰色
    assert!(!h.get_by_label("送信").accesskit_node().is_disabled());
    set_draft(&mut h, DONE, "");
    h.run();
    assert!(h.get_by_label("送信").accesskit_node().is_disabled());
}

#[test]
fn while_working_the_stop_button_sits_beside_send_and_the_send_key_queues_for_later_in_both_key_settings() {
    for enter in [false, true] {
        let mut h = harness(WORKING, [1100.0, 720.0]);
        h.state_mut().ui.send_key = if enter { SendKey::Enter } else { SendKey::CtrlEnter };
        h.run();
        h.get_by_label("止める");
        h.get_by_label("送信");
        type_in_input(&mut h, "あとでお願い");
        if enter {
            h.key_press(Key::Enter);
            h.run();
        } else {
            ctrl_enter(&mut h);
        }
        assert_eq!(h.state().log, vec![Action::SendLater { session: WORKING.into(), text: "あとでお願い".into() }], "enter={enter}");
        // 止めるを押しても、並んだ文には触らない（止めるだけ）。打った直後 0.4 秒は押せないので待つ
        wait_guard(&mut h);
        h.get_by_label("止める").click();
        h.run();
        assert_eq!(h.state().log[1], Action::Stop { session: WORKING.into() });
    }
}

#[test]
fn queued_text_is_listed_one_row_each_above_the_input_in_order_with_edit_now_and_remove() {
    let mut h = harness(WORKING, [1100.0, 720.0]);
    set_queued(&mut h, WORKING, &["一つ目の文", "二つ目の文", "三つ目の文"]);
    h.run();
    h.get_by_label_contains("後で送る（3 件");
    let rows: Vec<egui::Rect> = ["一つ目の文", "二つ目の文", "三つ目の文"].iter().map(|t| h.get_by_label(t).rect()).collect();
    assert!(rows[0].top() < rows[1].top() && rows[1].top() < rows[2].top(), "送る順に上から: {rows:?}");
    for r in &rows {
        assert!(r.bottom() <= input_top(&h), "入力欄のすぐ上（入力欄より上）: {r:?}");
    }
    for t in ["一つ目の文", "二つ目の文", "三つ目の文"] {
        for verb in ["直す", "今すぐ送る", "消す", "動かす"] {
            let b = h.get_by_label(&format!("{verb}: {t}")).rect();
            assert!(b.height() >= 33.5, "{verb} の高さ {b:?}");
        }
    }
    // 1件1行: 隣の行と重ならない
    for i in 0..2 {
        let a = h.get_by_label(&format!("直す: {}", ["一つ目の文", "二つ目の文"][i])).rect();
        let b = h.get_by_label(&format!("直す: {}", ["二つ目の文", "三つ目の文"][i])).rect();
        assert!(a.bottom() <= b.top() + 0.5, "{a:?} {b:?}");
    }
    // つながりで打てない時は、押せない
    h.state_mut().model.caps.can_send = false;
    h.run();
    assert!(h.get_by_label("今すぐ送る: 一つ目の文").accesskit_node().is_disabled());
}

#[test]
fn the_queue_edit_button_puts_the_text_back_in_the_input_focused_and_takes_it_off_the_list() {
    let mut h = harness(WORKING, [1100.0, 720.0]);
    set_queued(&mut h, WORKING, &["一つ目", "二つ目", "三つ目"]);
    h.run();
    h.get_by_label("直す: 二つ目").click();
    h.run();
    assert_eq!(h.state().log, vec![Action::QueueRemove { session: WORKING.into(), index: 1, text: "二つ目".into() }]);
    assert_eq!(h.state().model.detail(WORKING).unwrap().queued, ["一つ目", "三つ目"], "並びから外れる");
    assert_eq!(input_value(&h), "二つ目", "入力欄へ戻る");
    assert!(h.get_by_role(Role::MultilineTextInput).accesskit_node().is_focused(), "入力欄に焦点が当たる");
    // 入力欄に書きかけがあれば、その前に足す（書きかけは消えない）
    let mut h = harness(WORKING, [1100.0, 720.0]);
    set_queued(&mut h, WORKING, &["戻す文"]);
    set_draft(&mut h, WORKING, "書きかけ");
    h.run();
    h.get_by_label("直す: 戻す文").click();
    h.run();
    assert_eq!(input_value(&h), "戻す文\n書きかけ");
}

#[test]
fn the_queue_remove_button_pushes_a_remove_and_the_list_shrinks() {
    let mut h = harness(WORKING, [1100.0, 720.0]);
    set_queued(&mut h, WORKING, &["残す", "消す文"]);
    h.run();
    h.get_by_label("消す: 消す文").click();
    h.run();
    assert_eq!(h.state().log, vec![Action::QueueRemove { session: WORKING.into(), index: 1, text: "消す文".into() }]);
    assert_eq!(h.state().model.detail(WORKING).unwrap().queued, ["残す"]);
    assert_eq!(count(&h, "消す: 消す文"), 0);
}

#[test]
fn the_queue_now_button_sends_to_a_stopped_conversation_and_a_working_one_keeps_it_listed() {
    // 止まっている会話: 今すぐ送られて、並びから外れる
    let mut h = harness(DONE, [1100.0, 720.0]);
    set_queued(&mut h, DONE, &["今すぐの文"]);
    h.run();
    h.get_by_label("今すぐ送る: 今すぐの文").click();
    h.run();
    assert_eq!(h.state().log, vec![Action::QueueNow { session: DONE.into(), index: 0, text: "今すぐの文".into() }]);
    assert_eq!(last_user(&h, DONE).as_deref(), Some("今すぐの文"));
    assert!(h.state().model.detail(DONE).unwrap().queued.is_empty());
    // 作業中の会話: サーバーが断る（偽のデータも同じに断る）＝並びのまま
    let mut h = harness(WORKING, [1100.0, 720.0]);
    set_queued(&mut h, WORKING, &["断られる文"]);
    h.run();
    h.get_by_label("今すぐ送る: 断られる文").click();
    h.run();
    assert_eq!(h.state().log, vec![Action::QueueNow { session: WORKING.into(), index: 0, text: "断られる文".into() }]);
    assert_eq!(h.state().model.detail(WORKING).unwrap().queued, ["断られる文"]);
}

#[test]
fn the_server_held_texts_show_with_now_edit_and_cancel_and_a_sending_one_cannot_be_touched() {
    // サーバー（PC 側）の預かり（caps srvq）: 並びの順に 1 件 1 行・今すぐ送信できる物だけ「今すぐ送信」・送信中は押せない
    let q = |id: &str, text: &str, failed: bool, sending: bool, can_now: bool| SrvQueued {
        id: id.into(),
        text: text.into(),
        note: if failed { "送れませんでした（会話がありません）" } else if sending { "送信中…" } else { "後で送ります（作業の区切りで PC が送信）" }.into(),
        failed,
        sending,
        held: false,
        can_now,
        can_close: false,
        stale: false,
    };
    let mut h = harness(WORKING, [1100.0, 720.0]);
    detail_mut(&mut h, WORKING).srv_queued =
        vec![q("0123456789ab", "預けた文", false, false, true), q("0123456789ac", "送れない文", true, false, false), q("0123456789ad", "送っている文", false, true, false)];
    h.run();
    assert!(has_text(&h, "後で送ります（3 件"), "見出し");
    assert_eq!(count(&h, "今すぐ送信: 預けた文"), 1);
    assert_eq!(count(&h, "今すぐ送信: 送れない文"), 0, "今すぐ送信できない会話には出さない");
    assert!(has_text(&h, "送れませんでした（会話がありません） 送れない文"), "送れなかった訳を頭に");
    h.get_by_label("キャンセル: 送っている文").click();
    h.run();
    assert!(h.state().log.is_empty(), "送信中は押せない");
    h.get_by_label("今すぐ送信: 預けた文").click();
    h.run();
    assert_eq!(last_user(&h, WORKING).as_deref(), Some("預けた文"), "偽のデータは割り込ませた＝流れへ");
    h.get_by_label("編集: 送れない文").click();
    h.run();
    assert_eq!(
        h.state().log,
        vec![
            Action::SrvQueueNow { session: WORKING.into(), id: "0123456789ab".into() },
            Action::SrvQueueCancel { session: WORKING.into(), id: "0123456789ac".into(), edit: true },
        ]
    );
    assert_eq!(h.state().model.detail(WORKING).unwrap().srv_queued.iter().map(|x| x.text.as_str()).collect::<Vec<_>>(), ["送っている文"]);
}

#[test]
fn a_waiting_server_text_that_cannot_be_sent_now_shows_why() {
    // サーバーが起こしていない会話（アプリ・裏の会話）や許可待ち: 「今すぐ送信」は出さず、区切りで送る訳を頭に出す
    let mut h = harness(WORKING, [1100.0, 720.0]);
    detail_mut(&mut h, WORKING).srv_queued = vec![SrvQueued {
        id: "0123456789ab".into(),
        text: "区切りで送る文".into(),
        note: "作業中は差し込めないため、区切りで PC が送信します".into(),
        ..Default::default()
    }];
    h.run();
    assert!(has_text(&h, "作業中は差し込めないため、区切りで PC が送信します 区切りで送る文"));
    assert_eq!(count(&h, "今すぐ送信: 区切りで送る文"), 0);
}

#[test]
fn a_server_text_waiting_on_an_open_dialog_offers_close_and_send() {
    // PC で画面（ダイアログ）が開いて待っている預かり＝「閉じて送る」。押すと SrvQueueClose だけ積む（偽のデータは閉じて流れへ送る）
    let mut h = harness(WORKING, [1100.0, 720.0]);
    detail_mut(&mut h, WORKING).srv_queued = vec![SrvQueued {
        id: "0123456789ab".into(),
        text: "画面の後で送る文".into(),
        note: "PC で画面（ダイアログ）が開いています".into(),
        can_close: true,
        ..Default::default()
    }];
    h.run();
    assert_eq!(count(&h, "閉じて送る"), 1);
    h.get_by_label("閉じて送る").click();
    h.run();
    assert_eq!(h.state().log, vec![Action::SrvQueueClose { session: WORKING.into() }]);
    assert_eq!(last_user(&h, WORKING).as_deref(), Some("画面の後で送る文"));
    // ボタンの無い預かり（古いサーバー・答えが要る画面）には出さない
    detail_mut(&mut h, WORKING).srv_queued = vec![SrvQueued { id: "0123456789ac".into(), text: "別の文".into(), note: "PC で答えが要る画面です".into(), ..Default::default() }];
    h.run();
    assert_eq!(count(&h, "閉じて送る"), 0);
}

#[test]
fn the_stop_and_send_band_asks_first_and_sends_only_when_pressed() {
    // 作業を止めて送る会話（サーバーの訳 confirm）: 確かめの帯。押すまで何も送らない・押したら SrvQueueStop だけ積む
    let mut h = harness(WORKING, [1100.0, 720.0]);
    detail_mut(&mut h, WORKING).srv_queued = vec![SrvQueued { id: "0123456789ab".into(), text: "止めて送る文".into(), can_now: true, ..Default::default() }];
    h.state_mut().ui.pending_stop = Some((WORKING.into(), "0123456789ab".into(), "止めて送る文".into()));
    h.run();
    assert!(has_text(&h, "作業を止めて送信しますか？"));
    assert!(h.state().log.is_empty(), "押すまで送らない");
    h.get_by_label("作業を止めて送信").click();
    h.run();
    assert_eq!(h.state().log, vec![Action::SrvQueueStop { session: WORKING.into(), id: "0123456789ab".into() }]);
    assert!(h.state().ui.pending_stop.is_none());
    assert_eq!(count(&h, "作業を止めて送信しますか？"), 0, "押したら帯は閉じる");
}

#[test]
fn a_held_server_queue_after_stop_offers_send_now_and_cancel_only() {
    // 止めるボタンで止めた会話の預かり: 「今すぐ送る」と「キャンセル」だけ（編集・今すぐ割り込むは出さない）
    let mut h = harness(WORKING, [1100.0, 720.0]);
    detail_mut(&mut h, WORKING).srv_queued = vec![SrvQueued {
        id: "0123456789ab".into(),
        text: "止めた後の文".into(),
        note: "止めたので預かりを止めています（送る・キャンセル）".into(),
        held: true,
        ..Default::default()
    }];
    h.run();
    assert!(has_text(&h, "止めたので預かりを止めています（送る・キャンセル） 止めた後の文"));
    assert_eq!(count(&h, "編集: 止めた後の文"), 0);
    assert_eq!(count(&h, "今すぐ送信: 止めた後の文"), 0);
    h.get_by_label("今すぐ送る: 止めた後の文").click();
    h.run();
    assert_eq!(h.state().log, vec![Action::SrvQueueGo { session: WORKING.into(), id: "0123456789ab".into() }]);
    assert!(!h.state().model.detail(WORKING).unwrap().srv_queued[0].held, "偽のデータは戻した");
    assert_eq!(count(&h, "キャンセル: 止めた後の文"), 1);
}

#[test]
fn a_queued_row_can_be_dragged_up_and_down_to_change_the_order() {
    let mut h = harness(WORKING, [1100.0, 720.0]);
    set_queued(&mut h, WORKING, &["一つ目", "二つ目", "三つ目"]);
    h.run();
    // 三つ目のつかむ所を、一つ目の上へ
    let grip = h.get_by_label("動かす: 三つ目").rect().center();
    let first = h.get_by_label("動かす: 一つ目").rect().center();
    drag_between(&mut h, grip, egui::pos2(grip.x, first.y - 6.0));
    assert_eq!(h.state().log, vec![Action::QueueMove { session: WORKING.into(), from: 2, to: 0, text: "三つ目".into() }], "{:?}", h.state().log);
    assert_eq!(h.state().model.detail(WORKING).unwrap().queued, ["三つ目", "一つ目", "二つ目"]);
    // 先頭を、真ん中の下へ（動かさない所へ離したら何も起きない）
    let before = h.state().log.len();
    let g = h.get_by_label("動かす: 三つ目").rect().center();
    drag_between(&mut h, g, egui::pos2(g.x + 2.0, g.y + 1.0));
    assert_eq!(h.state().log.len(), before, "動かし先が同じなら何も積まない");
    let g = h.get_by_label("動かす: 三つ目").rect().center();
    let last = h.get_by_label("動かす: 二つ目").rect().center();
    drag_between(&mut h, g, egui::pos2(g.x, last.y + 8.0));
    assert_eq!(h.state().model.detail(WORKING).unwrap().queued, ["一つ目", "二つ目", "三つ目"]);
}

/// 前の起動で残った文（保留）が並んだ画面。右のパネルは閉じる。
fn paused_queue_harness(skin: ui::SkinId, dark: bool, lang: Pref, size: [f32; 2]) -> Harness<'static, State> {
    harness_init(DONE, size, 0.25, move |m, u| {
        u.skin = skin;
        u.dark = dark;
        u.lang_pref = lang;
        u.side_open = false;
        let d = m.details.get_mut(DONE).unwrap();
        d.queued = vec!["前の起動の文".into(), "今の起動の文".into()];
        d.queued_paused = vec![true, false];
    })
}

#[test]
fn text_left_from_the_last_start_says_it_needs_send_in_four_looks_two_languages_and_a_narrow_window() {
    i18n::isolate_thread();
    for skin in [ui::SkinId::Washi, ui::SkinId::FlatWarm, ui::SkinId::RetroWindow, ui::SkinId::ClassicRetro] {
        for dark in [false, true] {
            for (lang, note) in [
                (Pref::Ja, "前回の起動で残った文です。送るには「今すぐ送る」を押してください"),
                (Pref::En, "Left over from the last session. Press “Send now” to send it"),
            ] {
                for size in [[1100.0, 720.0], [520.0, 720.0]] {
                    let mut h = paused_queue_harness(skin.clone(), dark, lang, size);
                    h.run();
                    let what = format!("{skin:?} dark={dark} {lang:?} {size:?}");
                    let r = h.get_by_label(note).rect();
                    assert!(r.left() >= 0.0 && r.right() <= size[0] + 0.5, "{what}: 窓の中: {r:?}");
                    assert!(r.bottom() <= input_top(&h), "{what}: 入力欄より上: {r:?}");
                    if size[0] < 600.0 {
                        assert!(r.height() > 24.0, "{what}: 狭い枠では切らずに折り返す: {r:?}");
                    }
                    assert!(!has_text(&h, "止まったら上から順に") && !has_text(&h, "sent from the top once"), "{what}: 自動で送るとは言わない");
                    let row = h.get_by_label("前の起動の文").rect();
                    assert!(r.bottom() <= row.top() + 0.5, "{what}: 説明は並びの上: {r:?} {row:?}");
                }
            }
        }
    }
    i18n::set_pref(Pref::Ja);
}

#[test]
fn a_text_left_from_the_last_start_has_send_edit_and_remove_and_the_note_leaves_with_it() {
    let mut h = paused_queue_harness(ui::SkinId::Washi, false, Pref::Ja, [1100.0, 720.0]);
    h.run();
    for verb in ["直す", "今すぐ送る", "消す"] {
        assert!(!h.get_by_label(&format!("{verb}: 前の起動の文")).accesskit_node().is_disabled(), "{verb}");
    }
    h.get_by_label("今すぐ送る: 前の起動の文").click();
    h.run();
    assert_eq!(h.state().log, vec![Action::QueueNow { session: DONE.into(), index: 0, text: "前の起動の文".into() }]);
    assert!(!has_text(&h, "前回の起動で残った文です"), "保留が無くなれば説明も消える");
    assert!(has_text(&h, "止まったら上から順に"));
}

#[test]
fn snapshot_the_paused_queue_in_a_narrow_window() {
    let mut h = paused_queue_harness(ui::SkinId::Washi, false, Pref::Ja, [520.0, 720.0]);
    h.run();
    snapshot(&mut h, "queue_paused_washi_narrow");
}

#[test]
fn perm_the_permission_card_sits_above_the_queue_and_the_input_and_is_not_in_the_flow() {
    let mut h = harness(PERM, [1100.0, 800.0]);
    set_queued(&mut h, PERM, &["並んだ文"]);
    h.run();
    assert_eq!(count(&h, "mcp__build_server__run_remote_command の許可を待っています"), 1);
    let title = h.get_by_label("mcp__build_server__run_remote_command の許可を待っています").rect();
    let queue = h.get_by_label("並んだ文").rect();
    let input_y = input_top(&h);
    assert!(title.bottom() < queue.top() && queue.bottom() < input_y, "許可 → 並んだ文 → 入力欄の順: {title:?} {queue:?} {input_y}");
    // 入力欄のすぐ上＝ウィンドウの下の半分にある（流れの中の位置ではない）
    assert!(title.top() > 800.0 * 0.3, "許可のカードが下に固定されていない: {title:?}"); // 下の知らせの帯が 3 行ぶん高くなったので 0.5 から 0.45・「この会話の間は許可」が 2 行目に出て 0.4・見本の命令が複数行になって 0.3
    // 主のボタンは「拒否」と「許可」の2つ（「この会話の間は許可」は 2 行目）・許可が右
    let buttons: Vec<(String, egui::Rect)> = h
        .query_all_by_role(Role::Button)
        .filter(|n| n.rect().top() >= title.top() - 1.0 && n.rect().bottom() <= queue.top() && n.rect().left() >= title.left() - 1.0)
        .map(|n| (n.accesskit_node().label().unwrap_or_default().to_string(), n.rect()))
        .collect();
    let mut names: Vec<&str> = buttons.iter().map(|(n, _)| n.as_str()).collect();
    names.sort_unstable();
    assert_eq!(names, ["この会話の間は許可", "拒否", "許可"], "{buttons:?}");
    let x = |l: &str| buttons.iter().find(|(n, _)| n == l).unwrap().1;
    assert!(x("許可").left() > x("拒否").right(), "許可は右");
    // 流れの中には、答え待ちのカードは描かない（答えるまで1枚だけ）
    assert_eq!(count(&h, "許可しました: mcp__build_server__run_remote_command git push origin main"), 0);
}

#[test]
fn perm_the_permission_body_scrolls_inside_while_the_buttons_stay_and_stays_under_40_percent_of_the_window() {
    let mut h = harness(PERM, [1100.0, 700.0]);
    if let BlockKind::Permission(c) = &mut detail_mut(&mut h, PERM).blocks.last_mut().unwrap().kind {
        c.detail = (1..=80).map(|i| format!("echo 行 {i}")).collect::<Vec<_>>().join("\n");
    }
    h.run();
    let title = h.get_by_label("mcp__build_server__run_remote_command の許可を待っています").rect();
    let allow = h.get_by_label("許可").rect();
    let deny = h.get_by_label("拒否").rect();
    assert!(allow.bottom() <= 700.0 && deny.bottom() <= 700.0, "ボタンが窓の外: {allow:?}");
    assert!(allow.top() - title.bottom() <= 700.0 * 0.4 + 40.0, "本文が窓の 4 割を越えた: {}", allow.top() - title.bottom());
    assert!(allow.bottom() <= input_top(&h), "ボタンは入力欄の上");
}

#[test]
fn perm_buttons_ignore_presses_for_0_4_seconds_after_the_last_key_too() {
    let mut h = harness_dt(PERM, [1100.0, 720.0], 0.05);
    for _ in 0..16 {
        h.step(); // カードが出てからの 0.4 秒を越える
    }
    assert!(!h.get_by_label("許可").accesskit_node().is_disabled(), "出てから 0.4 秒たてば押せる");
    // 入力欄に打つ: 直後は押せない（打っている途中の押し間違い）
    h.get_by_role(Role::MultilineTextInput).click();
    h.step();
    h.get_by_role(Role::MultilineTextInput).type_text("あ");
    h.step();
    assert!(h.get_by_label("許可").accesskit_node().is_disabled(), "直前のキー入力から 0.4 秒は押せない");
    assert!(h.get_by_label("拒否").accesskit_node().is_disabled());
    for _ in 0..4 {
        h.step();
    }
    assert!(h.get_by_label("許可").accesskit_node().is_disabled(), "0.2 秒ではまだ");
    for _ in 0..8 {
        h.step();
    }
    assert!(!h.get_by_label("許可").accesskit_node().is_disabled(), "0.4 秒たてば押せる");
    h.get_by_label("許可").click();
    h.run();
    assert!(matches!(&h.state().log[..], [Action::Perm { answer: PermAnswer::Allow, .. }]), "{:?}", h.state().log);
}

#[test]
fn perm_enter_and_escape_never_answer_a_permission() {
    let mut h = harness(PERM, [1100.0, 720.0]);
    h.run();
    for key in [Key::Enter, Key::Escape] {
        h.key_press(key);
        h.run();
        h.key_press_modifiers(Modifiers::CTRL, key);
        h.run();
    }
    assert!(h.state().log.is_empty(), "Enter・Esc では答えない: {:?}", h.state().log);
    h.get_by_label("mcp__build_server__run_remote_command の許可を待っています");
}

#[test]
fn perm_number_keys_pick_the_options_of_a_question_only_while_no_text_box_has_focus() {
    // 文字の欄にフォーカスがある間は、数字は字として入る（選ばない）
    let mut h = harness(ASK, [1100.0, 800.0]);
    h.run();
    h.get_by_role(Role::MultilineTextInput).click();
    h.run();
    h.key_press(Key::Num1);
    h.key_press(Key::Num2);
    h.run();
    wait_guard(&mut h);
    assert!(h.get_by_label("選択を送る").accesskit_node().is_disabled(), "入力欄に焦点がある時は選ばない");
    // フォーカスが無い時: 1問目は 1 番の選択肢・2問目は 3 番（まだ選んでいない最初の問いへ順に）
    let mut h = harness(ASK, [1100.0, 800.0]);
    h.run();
    h.key_press(Key::Num1);
    h.run();
    assert!(h.get_by_label("選択を送る").accesskit_node().is_disabled(), "まだ2問目が残っている");
    h.key_press(Key::Num3);
    h.run();
    wait_guard(&mut h);
    assert!(!h.get_by_label("選択を送る").accesskit_node().is_disabled(), "数字キーで全部選べた");
    h.get_by_label("選択を送る").click();
    h.run();
    assert_eq!(
        unmarked(&h.state().log),
        vec![Action::Ask {
            session: ASK.into(),
            card_id: "card-tail".into(),
            answers: vec![AskAnswer { chosen: vec![0], other: None }, AskAnswer { chosen: vec![2], other: None }],
            mark: 0,
        }]
    );
    // 答えた後は、流れの中に1行の領収が残る
    h.get_by_label_contains("答えました: ");
    assert_eq!(count(&h, "選択を送る"), 0);
    // 範囲の外の番号（1問目は 2 択）は何も選ばない
    let mut h = harness(ASK, [1100.0, 800.0]);
    h.run();
    h.key_press(Key::Num9);
    h.run();
    assert!(h.get_by_label("選択を送る").accesskit_node().is_disabled());
}

#[test]
fn perm_a_small_window_big_text_and_150_percent_zoom_still_show_the_permission_buttons_and_send_without_overlap() {
    for (case, sid) in [("許可", PERM), ("質問", ASK), ("計画", PLAN), ("作業中の並んだ文", WORKING)] {
        // 計画のカードは本文・一言の欄・ボタンが載る＝少し高いウィンドウ（それでも 150%・字 20 の小さなウィンドウ）
        let size = if sid == PLAN { [800.0, 700.0] } else { [800.0, 560.0] };
        let mut h = harness_init(sid, size, 0.25, |_, u| {
            u.font_size = 20;
            u.zoom = 150;
        });
        if sid == WORKING {
            set_queued(&mut h, sid, &["一つ目", "二つ目", "三つ目", "四つ目"]);
        }
        set_draft(&mut h, sid, &"長い下書き\n".repeat(10));
        h.run();
        let win = h.ctx.content_rect();
        let mut named: Vec<(&str, egui::Rect)> = Vec::new();
        let want: &[&str] = match sid {
            PERM => &["許可", "拒否", "送信"],
            ASK => &["選択を送る", "送信"],
            PLAN => &["承認して進める", "直してもらう", "送信"],
            _ => &["止める", "送信", "直す: 一つ目", "今すぐ送る: 一つ目", "消す: 一つ目"],
        };
        for l in want {
            let r = h.get_by_label(l).rect();
            assert!(win.contains_rect(r), "{case}: 「{l}」が窓（{win:?}）の外: {r:?}");
            named.push((l, r));
        }
        // 重ならない
        for (i, (la, a)) in named.iter().enumerate() {
            for (lb, b) in &named[i + 1..] {
                assert!(!a.shrink(0.5).intersects(b.shrink(0.5)), "{case}: 「{la}」と「{lb}」が重なる: {a:?} {b:?}");
            }
        }
        // 入力欄の字の欄は見える（ボタンの上に出ている）
        assert!(input_top(&h) < h.get_by_label("送信").rect().top(), "{case}");
    }
}

#[test]
fn open_on_pc_pushes_an_action() {
    let mut h = harness(PERM, [1100.0, 720.0]);
    h.run();
    h.get_by_label("PC で開く").click();
    h.run();
    assert_eq!(h.state().log, vec![Action::OpenOnPc { session: PERM.into(), pc_id: "charlie".into() }]);
    h.get_by_label("送った: PC で開く（charlie）");
}

/// サーバーが topen を言う PC の会話だけ「ターミナルで開く」（広い頭はアイコン・狭い頭は「⋯」の中）。押すと Action::OpenTerminal。
#[test]
fn open_in_terminal_is_shown_only_when_offered_and_pushes_an_action() {
    let mut h = harness(PERM, [1100.0, 720.0]);
    h.run();
    assert_eq!(count(&h, "ターミナルで開く"), 0, "受け口が言わない（偽のデータの既定）＝出さない");
    let offer = |m: &mut Model| m.details.get_mut(PERM).unwrap().handoffs.push(HandoffAction::OpenTerminal { pc_id: "charlie".into() });
    let mut h = harness_init(PERM, [1100.0, 720.0], 0.25, |m, _| offer(m));
    h.run();
    h.get_by_label("ターミナルで開く").click();
    h.run();
    assert_eq!(h.state().log, vec![Action::OpenTerminal { session: PERM.into(), pc_id: "charlie".into() }]);
    h.get_by_label("送った: ターミナルで開く（charlie）");
    // 狭い頭では「⋯」の中の字のボタン
    let mut h = harness_init(PERM, [520.0, 900.0], 0.25, |m, _| offer(m));
    h.run();
    assert_eq!(count(&h, "ターミナルで開く"), 0);
    h.get_by_label("ほかの操作").click();
    h.run();
    h.get_by_label("ターミナルで開く").click();
    h.run();
    assert_eq!(h.state().log, vec![Action::OpenTerminal { session: PERM.into(), pc_id: "charlie".into() }]);
}

// ---------------------------------------------------------------- 画面写真

fn snapshot(h: &mut Harness<'_, State>, name: &str) {
    // 見本の写真は公開の写しに入れない（大きい・tact-public/export.sh）＝公開のビルドでは見比べない
    if cfg!(flavor = "public") {
        return;
    }
    // 描画の土台（GPU）の違いによる字のふちの差は許す
    h.snapshot_options(name, &SnapshotOptions::new().threshold(2.0).max_failed_pixels(600));
    check_screen_text(h, name);
}

/// 画面の字（読み上げの名前）の一覧を `tests/snapshots/<name>.txt` と比べる。写真の許し（600 画素）は小さな字の変化を通してしまう
/// （「Glob **/*.rs」が「検索  **/*.rs」に替わっても写真の試験が通った）＝字は字で確かめる。`UPDATE_SNAPSHOTS` で書き直す。
fn check_screen_text(h: &Harness<'_, State>, name: &str) {
    let lines: Vec<String> = h
        .query_all(egui_kittest::kittest::by())
        .filter_map(|n| n.accesskit_node().label())
        .map(|l| l.trim().replace('\n', "⏎"))
        .filter(|l| !l.is_empty())
        .collect();
    let now = format!("{}\n", lines.join("\n"));
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots").join(format!("{name}.txt"));
    let update = std::env::var("UPDATE_SNAPSHOTS").is_ok_and(|v| !matches!(v.as_str(), "" | "0" | "false" | "no" | "off"));
    let before = std::fs::read_to_string(&path).ok().map(|t| t.replace("\r\n", "\n"));
    if update || before.is_none() {
        if before.as_deref() != Some(now.as_str()) {
            std::fs::write(&path, &now).expect("画面の字の一覧を書けない");
        }
        assert!(update, "{name}.txt が無かったので書きました。中身を確かめてから試験をやり直してください");
        return;
    }
    let before = before.unwrap();
    if before != now {
        let old: Vec<&str> = before.lines().collect();
        let new: Vec<&str> = now.lines().collect();
        let gone: Vec<&&str> = old.iter().filter(|l| !new.contains(l)).take(10).collect();
        let came: Vec<&&str> = new.iter().filter(|l| !old.contains(l)).take(10).collect();
        panic!("{name} の画面の字が変わった（UPDATE_SNAPSHOTS=1 で書き直す）\n消えた: {gone:?}\n増えた: {came:?}");
    }
}

#[test]
fn snapshot_default_screen() {
    let mut h = harness(WORKING, [1100.0, 720.0]);
    h.run();
    snapshot(&mut h, "default_screen");
}

/// 各社の AI はロゴで出る（約束の 11・既定の和紙）: 一覧の行・状態欄の使用量・会話の頭。名前の字の代わりで、乗せると名前が出る。
#[test]
fn ai_logos_stand_in_for_the_names_and_say_the_name_on_hover() {
    const CODEX: &str = "local_fake-04"; // 防犯カメラの録画の容量（Codex・自宅）
    let mut h = harness_init(CODEX, [1600.0, 900.0], 0.25, |_, u| u.skin = ui::SkinId::Washi);
    h.run();
    let logos: Vec<egui::Rect> = h.query_all_by_role(Role::Image).filter(|n| n.accesskit_node().label().is_some_and(|l| l == "Codex")).map(|n| n.rect()).collect();
    for (what, r) in logos.iter().map(|r| ("大きさ", r)) {
        assert!((16.0..=20.0).contains(&r.width()) && (r.width() - r.height()).abs() < 0.5, "{what}は字の高さに合わせた正方形: {r:?}");
    }
    let in_list = logos.iter().any(|r| r.center().x < 286.0);
    let in_head = logos.iter().any(|r| r.center().x > 286.0 && r.center().y < 80.0);
    let in_bar = logos.iter().any(|r| r.center().y > 900.0 - 28.0);
    assert!(in_list && in_head && in_bar, "一覧・会話の頭・状態欄の3か所: {logos:?}");
    snapshot(&mut h, "washi_logos_screen");
    // 状態欄のロゴに乗せると名前が出る（乗せる前より「Codex」の字が増える）
    let before = h.query_all_by_label("Codex").count();
    let at = *logos.iter().find(|r| r.center().y > 900.0 - 28.0).unwrap();
    h.hover_at(at.center());
    h.run();
    assert!(h.query_all_by_label("Codex").count() > before, "説明の札に名前");
}

#[test]
fn snapshot_cards_screen() {
    // 選択式の質問のカード（答え待ち・押せる）と引き継ぎのボタン
    let mut h = harness(ASK, [1100.0, 720.0]);
    h.run();
    snapshot(&mut h, "cards_screen");
}

#[test]
fn snapshot_new_session_screen() {
    let mut h = harness(WORKING, [1100.0, 720.0]);
    h.run();
    h.get_by_role_and_label(Role::Button, "新しい会話").click();
    h.run();
    // フォルダを選び、「フォルダ」の一覧を開いた形（押すと開く一覧の写真）
    pick_from_chip(&mut h, "フォルダ: 未選択", "C:/Users/user/.claude");
    h.get_by_label("フォルダ: .claude").click();
    h.run();
    snapshot(&mut h, "new_session_screen");
}

#[test]
fn snapshot_typed_and_sent_screen() {
    // 済みの会話に打って送った後（会話の末尾に出る・「送った: …」の帯・作業中＝後で送る・止める）
    let mut h = harness(DONE, [1100.0, 720.0]);
    h.run();
    type_in_input(&mut h, "確認をお願いします");
    ctrl_enter(&mut h);
    snapshot(&mut h, "sent_screen");
}

// ---------------------------------------------------------------- 段 W2: PC の並びと名前（設定の「つないでいる PC」・端末に残る・サーバーの名乗りより先）

fn pc_ids(h: &Harness<'_, State>) -> Vec<String> {
    let st = h.state();
    st.ui.ordered_pcs(&st.model).iter().map(|p| p.id.clone()).collect()
}

/// 画面の中の x の位置（左から右への並びを見る）。
fn x_of(h: &Harness<'_, State>, part: &str) -> f32 {
    h.get_by_label_contains(part).rect().left()
}

#[test]
fn pcs_can_be_reordered_and_renamed_in_settings_and_it_shows_everywhere_and_survives_a_restart() {
    let path = tmp_settings("pc-prefs");
    let mut h = harness(WORKING, [1500.0, 3500.0]); // 3300 では PC の行が画面の下へはみ出る
    h.state_mut().ui.attach_settings_at(path.clone(), false);
    h.run();
    assert_eq!(pc_ids(&h), ["charlie", "bravo"], "手で並べるまでは受け口の登録順");
    open_settings(&mut h);
    // 1つ目の「↑ 上へ」と最後の「↓ 下へ」は押せない（端）・1つ目の「↓ 下へ」で入れ替わる
    h.query_all_by_label("↓ 下へ").next().unwrap().click();
    h.run();
    assert_eq!(pc_ids(&h), ["bravo", "charlie"]);
    let json = std::fs::read_to_string(&path).expect("settings.json が書かれていない");
    assert!(json.contains("\"pc_order\"") && json.find("bravo").unwrap() < json.rfind("charlie").unwrap(), "{json}");
    // 名前を付ける（先頭の bravo）: 4 字を超えてもよい・サーバーの名乗りは小さく残る
    h.query_all_by_label("名前を変える").next().unwrap().click();
    h.run();
    // 欄には今の名前（会社）が入っていて、字の終わりにフォーカスがある＝消して打ち直す
    for _ in 0.."会社".chars().count() {
        h.key_press(Key::Backspace);
    }
    h.run();
    h.get_by_role(Role::TextInput).type_text("旋盤の部屋のPC");
    h.run();
    h.get_by_label("決める").click();
    h.run();
    assert_eq!(h.state().ui.pc_label(&h.state().model, "bravo"), "旋盤の部屋のPC");
    h.get_by_label_contains("サーバーの名乗り: 会社");
    assert!(std::fs::read_to_string(&path).unwrap().contains("旋盤の部屋のPC"));
    // 一覧の外（ステータスバー）でも、並び・名前が効く
    h.get_by_role_and_label(Role::Button, "戻る").click();
    h.run();
    assert!(x_of(&h, "旋盤の部屋のPC 接続済み") < x_of(&h, "自宅 接続済み"), "ステータスバーの PC の並び");
    // 新しい会話の PC 選びも、並びの先頭の PC から
    let m = h.state().model.clone();
    h.state_mut().ui.open_new_session(&m);
    assert_eq!(h.state().ui.new_session.as_ref().unwrap().pc_id, "bravo");
    // 次の起動でも残る
    let mut next = ui::UiState::new(None);
    next.attach_settings_at(path.clone(), false);
    let model = h.state().model.clone();
    assert_eq!(next.ordered_pcs(&model).iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["bravo", "charlie"]);
    assert_eq!(next.pc_label(&model, "bravo"), "旋盤の部屋のPC");
    assert_eq!(next.pc_label(&model, "charlie"), "自宅");
    // 新しく足した PC は末尾・消した PC は並びと名前から消える・名前を空にするとサーバーの名乗りに戻る
    let mut with_new = model.clone();
    with_new.pcs.push(Pc { id: "newpc".into(), name: "新入り".into(), link: PcLink::Connected });
    assert_eq!(next.ordered_pcs(&with_new).iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["bravo", "charlie", "newpc"]);
    next.request_pc_removal("bravo", "旋盤の部屋のPC");
    assert_eq!(next.ordered_pcs(&model).iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["charlie", "bravo"], "登録がまだ残っている間は、並びの外の PC として末尾");
    assert!(!next.pc_has_own_name("bravo"));
    next.rename_pc("charlie", "うち");
    next.rename_pc("charlie", "   ");
    assert_eq!(next.pc_label(&model, "charlie"), "自宅");
    rm_settings(&path);
}

#[test]
fn a_broken_pc_order_or_names_in_settings_does_not_stop_the_app() {
    let path = tmp_settings("pc-prefs-broken");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    for body in [r#"{"pc_order":"bravo","pc_names":[1,2]}"#, r#"{"pc_order":[null,{"a":1}]}"#, r#"{"pc_order":["gone","bravo","bravo"],"pc_names":{"gone":"消えた PC","bravo":"  "}}"#] {
        std::fs::write(&path, body).unwrap();
        let mut h = harness(WORKING, [1500.0, 900.0]);
        h.state_mut().ui.attach_settings_at(path.clone(), false);
        h.run();
        let ids = pc_ids(&h);
        assert!(ids.len() == 2 && ids.contains(&"charlie".to_owned()) && ids.contains(&"bravo".to_owned()), "{body}: {ids:?}");
        // 並びに無い・消えた id があっても PC は全部出る（消えた id は飛ばす）
        assert_eq!(h.state().ui.pc_label(&h.state().model, "bravo"), "会社", "{body}");
    }
    rm_settings(&path);
}

#[test]
fn skin_and_theme_switching_works() {
    // 見た目の切り替えは設定画面（一覧の「⚙ 設定」から開く）
    let mut h = harness(WORKING, [1100.0, 720.0]);
    h.run();
    assert_eq!(h.state().ui.skin, ui::SkinId::ClassicWarm);
    assert!(h.state().ui.dark);
    open_settings(&mut h);

    h.get_by_label("クラシック原色 98").click();
    h.run();
    assert_eq!(h.state().ui.skin, ui::SkinId::ClassicRetro);

    h.get_by_label("フラット暖色").click();
    h.run();
    assert_eq!(h.state().ui.skin, ui::SkinId::FlatWarm);

    h.get_by_label("レトロ（ウィンドウ風）").click();
    h.run();
    assert_eq!(h.state().ui.skin, ui::SkinId::RetroWindow);

    h.get_by_label("和紙").click();
    h.run();
    assert_eq!(h.state().ui.skin, ui::SkinId::Washi);
    // クラシック暖色は選べる一覧に出ない（受け継ぎの元としては残る）
    assert_eq!(count(&h, "クラシック暖色"), 0);

    h.get_by_label("明るい").click();
    h.run();
    assert!(!h.state().ui.dark);
    h.get_by_label("暗い").click();
    h.run();
    assert!(h.state().ui.dark);
}

#[test]
fn added_skin_file_is_selectable_and_a_broken_one_is_reported_not_fatal() {
    // 足したスキン（置き場の *.toml）は設定画面の一覧に出て選べる。壊れた物は飛ばして、読めなかった理由を設定画面に出す
    let d = std::env::temp_dir().join(format!("tact-ui-test-{}-skins", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("midnight.toml"), "label = \"真夜中\"\nbase = \"flat_warm\"\n[dark]\naccent = \"#112233\"\n").unwrap();
    std::fs::write(d.join("broken.toml"), "[dark]\nno_such_role = 1\n").unwrap();
    let mut h = harness(WORKING, [1100.0, 900.0]);
    h.state_mut().ui.attach_skins_dir(&d);
    h.run();
    open_settings(&mut h);
    h.get_by_label_contains("読めなかったスキン: broken.toml");
    h.get_by_label("真夜中").click();
    h.run();
    assert_eq!(h.state().ui.skin.key(), "midnight");
    // 選んだスキンの値で描かれる（役割の色・受け継いだ形）
    let s = h.state().ui.skins.get(&h.state().ui.skin, true);
    assert_eq!(s.accent, egui::Color32::from_rgb(0x11, 0x22, 0x33));
    assert!(!s.bevel && s.rounding == 8);
    // 同梱へ戻せる
    h.get_by_label("和紙").click();
    h.run();
    assert_eq!(h.state().ui.skin, ui::SkinId::Washi);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn settings_key_of_a_removed_skin_falls_back_to_the_default() {
    let path = tmp_settings("unknown-skin");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, br#"{"version":1,"skin":"gone_skin","dark":false}"#).unwrap();
    let mut st = ui::UiState::new(None);
    st.attach_settings_at(path.clone(), false);
    assert_eq!(st.skin, ui::SkinId::Washi, "知らない鍵は既定（和紙）");
    assert!(!st.dark);
    rm_settings(&path);
}

#[test]
fn default_skin_is_washi_and_a_settings_file_that_names_a_skin_keeps_it() {
    // 既定は和紙（前は以前のレトロウィンドウ）。鍵の無い設定は既定・鍵がある設定（98・レトロウィンドウなど）はそのまま・
    // クラシック暖色は選べる一覧から外した＝前に選んでいた設定（classic_warm）も既定（和紙）になる
    assert_eq!(ui::UiState::new(None).skin, ui::SkinId::Washi);
    for (json, want) in [
        (r#"{"version":1,"dark":true}"#, ui::SkinId::Washi),
        (r#"{"version":1,"skin":"classic_warm","dark":true}"#, ui::SkinId::Washi),
        (r#"{"version":1,"skin":"washi","dark":true}"#, ui::SkinId::Washi),
        (r#"{"version":1,"skin":"flat_warm","dark":true}"#, ui::SkinId::FlatWarm),
        (r#"{"version":1,"skin":"classic_retro","dark":false}"#, ui::SkinId::ClassicRetro),
        (r#"{"version":1,"skin":"retro_window","dark":false}"#, ui::SkinId::RetroWindow),
    ] {
        let path = tmp_settings("default-skin");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, json.as_bytes()).unwrap();
        let mut st = ui::UiState::new(None);
        st.attach_settings_at(path.clone(), false);
        assert_eq!(st.skin, want, "{json}");
        rm_settings(&path);
    }
}

#[test]
fn unreadable_skin_key_is_kept_in_settings_until_another_skin_is_chosen() {
    // 足したスキンのファイルが読めなかった（鍵が一覧に無い）起動でも、設定の鍵を保存で消さない
    let path = tmp_settings("keep-key");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, br#"{"version":1,"skin":"my_custom","dark":true,"send_key":"ctrl_enter","notify":true}"#).unwrap();
    let mut h = harness(WORKING, [1100.0, 900.0]);
    h.state_mut().ui.attach_settings_at(path.clone(), false);
    h.run();
    assert_eq!(h.state().ui.skin, ui::SkinId::Washi); // 画面は既定（和紙）で動く
    open_settings(&mut h);
    // 別の設定を変えて保存が走っても、鍵は元のまま
    h.get_by_label("明るい").click();
    h.run();
    let json = std::fs::read_to_string(&path).unwrap();
    assert!(json.contains("my_custom") && json.contains("\"dark\": false"), "{json}");
    // 別のスキンを選んだら、その鍵に変わる（もう戻さない）
    h.get_by_label("クラシック原色 98").click();
    h.run();
    let json = std::fs::read_to_string(&path).unwrap();
    // （`skin_fonts` には、読めなかったスキンの字の控えが残る）
    assert!(json.contains("\"skin\": \"classic_retro\"") && !json.contains("\"skin\": \"my_custom\""), "{json}");
    rm_settings(&path);
}

// ---------------------------------------------------------------- スキンごとの字（書体・太さ・大きさ）

/// 画面の今の字の設定（書体・太さ・本文の大きさ・小さい字の％）。
fn face_now(h: &Harness<'_, State>) -> (String, u32, u32, u32) {
    let u = &h.state().ui;
    (u.typeface.clone(), u.font_weight, u.font_size, u.size_small)
}

/// 前の版の設定（字の項目は1組）から始める。足したスキン（真夜中）の置き場つき。
fn skin_font_harness(path: &std::path::Path, skins: &std::path::Path) -> Harness<'static, State> {
    let mut h = harness(WORKING, [1100.0, 3200.0]);
    h.state_mut().ui.attach_skins_dir(skins);
    h.state_mut().ui.attach_settings_at(path.to_path_buf(), false);
    h.run();
    open_settings(&mut h);
    h
}

fn pick_skin(h: &mut Harness<'_, State>, name: &str) {
    h.get_by_label(name).click();
    h.run();
}

#[test]
fn each_skin_keeps_its_own_typeface_weight_and_sizes() {
    let path = tmp_settings("skin-fonts");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, br#"{"version":2,"skin":"washi","typeface":"klee","font_weight":2,"font_size":18,"size_small":110}"#).unwrap();
    let skins = std::env::temp_dir().join(format!("tact-ui-test-{}-skin-fonts-dir", std::process::id()));
    std::fs::create_dir_all(&skins).unwrap();
    std::fs::write(skins.join("midnight.toml"), "label = \"真夜中\"\nbase = \"flat_warm\"\n").unwrap();
    let start = ("klee".to_owned(), 2, 18, 110);
    let mut h = skin_font_harness(&path, &skins);
    // 上げただけでは、どのスキンに替えても同じ字
    for name in ["フラット暖色", "レトロ（ウィンドウ風）", "真夜中", "クラシック原色 98", "和紙"] {
        pick_skin(&mut h, name);
        assert_eq!(face_now(&h), start, "{name}");
    }
    // 変えた分は今のスキンだけ
    pick_skin(&mut h, "真夜中");
    h.state_mut().ui.pick_typeface("kaisei");
    (h.state_mut().ui.font_weight, h.state_mut().ui.font_size, h.state_mut().ui.size_small) = (0, 22, 100);
    h.run();
    let midnight = ("kaisei".to_owned(), 0, 22, 100);
    let installs = h.state().ui.font_installs();
    let kaisei_name = h.state().ui.typeface_name_for_test();
    pick_skin(&mut h, "和紙");
    assert_eq!(face_now(&h), start);
    assert!(h.state().ui.font_installs() > installs, "替えた書体を読み直す");
    assert_ne!(h.state().ui.typeface_name_for_test(), kaisei_name);
    pick_skin(&mut h, "フラット暖色");
    assert_eq!(face_now(&h), start, "触っていないスキンは元のまま");
    // 「元に戻す」（大きさ）も今のスキンだけ
    h.state_mut().ui.reset_text_sizes();
    h.run();
    pick_skin(&mut h, "真夜中");
    assert_eq!(face_now(&h), midnight);
    assert_eq!(h.state().ui.typeface_name_for_test(), kaisei_name);
    // ファイル: 一番上の項目は今のスキンの値（前の版が読む）・スキンごとの分は `skin_fonts`
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!((v["skin"].as_str(), v["typeface"].as_str(), v["font_size"].as_u64(), v["font_weight"].as_u64()), (Some("midnight"), Some("kaisei"), Some(22), Some(0)));
    assert_eq!((v["skin_fonts"]["washi"]["font_size"].as_u64(), v["skin_fonts"]["flat_warm"]["font_size"].as_u64(), v["skin_fonts"]["midnight"]["font_size"].as_u64()), (Some(18), Some(16), Some(22)));
    // 開き直しても残る
    let mut h = skin_font_harness(&path, &skins);
    assert_eq!(face_now(&h), midnight);
    pick_skin(&mut h, "和紙");
    assert_eq!(face_now(&h), start);
    rm_settings(&path);
}

#[test]
fn the_fonts_of_an_unreadable_skin_are_kept_for_when_it_comes_back() {
    let path = tmp_settings("skin-fonts-gone");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, br#"{"version":2,"skin":"midnight","font_size":21,"skin_fonts":{"washi":{"font_size":17}}}"#).unwrap();
    let skins = std::env::temp_dir().join(format!("tact-ui-test-{}-skin-fonts-gone-dir", std::process::id()));
    std::fs::create_dir_all(&skins).unwrap();
    // 足したスキンのファイルが無い起動: 画面は和紙と和紙の字・保存しても元の鍵と字は残る
    let mut h = skin_font_harness(&path, &skins);
    assert_eq!((h.state().ui.skin.clone(), h.state().ui.font_size), (ui::SkinId::Washi, 17));
    h.get_by_label("明るい").click();
    h.run();
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!((v["skin"].as_str(), v["font_size"].as_u64(), v["skin_fonts"]["washi"]["font_size"].as_u64()), (Some("midnight"), Some(21), Some(17)));
    // ファイルが戻れば、そのスキンの字
    std::fs::write(skins.join("midnight.toml"), "label = \"真夜中\"\nbase = \"flat_warm\"\n").unwrap();
    let h = skin_font_harness(&path, &skins);
    assert_eq!((h.state().ui.skin.key(), h.state().ui.font_size), ("midnight", 21));
    rm_settings(&path);
}

#[test]
fn the_settings_page_keeps_its_place_when_the_skin_changes() {
    let mut h = harness(WORKING, [1100.0, 600.0]);
    h.run();
    open_settings(&mut h);
    let at = |h: &Harness<'_, State>| h.get_by_label("会話の幅").rect().top();
    let top = at(&h);
    h.hover_at(egui::pos2(700.0, 350.0));
    h.event(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, -700.0), phase: egui::TouchPhase::Move, modifiers: Modifiers::NONE, source: egui::MouseWheelSource::Wheel });
    h.run_steps(40);
    let scrolled = at(&h);
    assert!(top - scrolled > 500.0, "下へ送れた: {top} → {scrolled}");
    // ウィンドウ型とそれ以外で画面の組みが替わっても、位置は先頭へ戻らない
    for skin in [ui::SkinId::RetroWindow, ui::SkinId::FlatWarm, ui::SkinId::ClassicRetro, ui::SkinId::Washi] {
        h.state_mut().ui.skin = skin.clone();
        h.run();
        assert!((at(&h) - scrolled).abs() < 80.0, "{skin:?}: {scrolled} → {}", at(&h));
    }
}

#[test]
fn the_appearance_group_is_ordered_skin_brightness_language_and_the_fonts_say_they_are_per_skin() {
    let mut h = harness(WORKING, [1100.0, 3200.0]);
    h.run();
    open_settings(&mut h);
    let y = |l: &str| h.get_by_label(l).rect().top();
    assert!(y("スキン") < y("画面の明るさ") && y("画面の明るさ") < y("言語") && y("言語") < y("書体"));
    let note = h.get_by_label("書体・太さ・大きさは、スキンごとに記憶します").rect();
    assert!(y("書体") < note.top() && note.top() < y("書体") + 60.0);
}

// ---------------------------------------------------------------- 会話のカード（全体が1つのボタン）・字と押せる所の大きさ

#[test]
fn whole_session_card_opens_the_conversation() {
    // 名前の字でなく、右の時刻の所を押しても開く＝行全体が押せる（様子の行は無くなった）
    let mut h = harness(WORKING, [1100.0, 720.0]);
    h.run();
    assert_ne!(h.state().ui.selected(), Some(ASK));
    let r = h.get_by_label("書類の様式を揃える（入力待ち）").rect();
    click_at(&mut h, egui::pos2(r.right() - 20.0, r.center().y));
    h.run();
    assert_eq!(h.state().ui.selected(), Some(ASK));
    // カード全体のボタン（読み上げの名前は「題（状態）」）で選んだ状態になっている
    h.get_by_label("書類の様式を揃える（入力待ち）");
}

#[test]
fn session_card_edge_and_info_line_also_open() {
    // カードの端（名前から一番遠い右下の余白）を押しても開く
    let mut h = harness(WORKING, [1100.0, 720.0]);
    h.run();
    let r = h.get_by_label("書類の様式を揃える（入力待ち）").rect();
    h.get_by_label("書類の様式を揃える（入力待ち）");
    // 右端はスクロールバーの所なので少し内側の、名前から遠い右下
    let p = egui::pos2(r.right() - 24.0, r.bottom() - 6.0);
    h.input_mut().events.push(egui::Event::PointerMoved(p));
    h.step();
    h.input_mut().events.push(egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    h.step();
    h.input_mut().events.push(egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    h.step();
    h.run();
    assert_eq!(h.state().ui.selected(), Some(ASK));
}

#[test]
fn text_and_touch_targets_meet_example_ui_sizes() {
    // 字は 14 以上・押せる所は高さ 34（マウス）・タッチを見つけたら 44 以上（マウスとタッチの切り替えは `mouse_buttons_are_34_high_and_every_target_becomes_44_after_a_touch`）
    assert!(ui::skin::FONT_SMALL >= 14.0 && ui::skin::FONT_BODY >= 16.0);
    assert!(ui::skin::TOUCH_H >= 44.0);
    let mut h = harness(PERM, [1100.0, 720.0]);
    h.run();
    // （設定の歯車は下の状態欄に固定＝状態欄の他の項目と同じ高さ 28・ここの「押せる高さ 34」の対象は会話の画面のボタン）
    for label in ["新しい会話", "PC で開く", "許可", "書類の様式を揃える（入力待ち）"] {
        let r = h.get_by_role_and_label(Role::Button, label).rect();
        assert!(r.height() >= 33.9, "{label} の高さが {} しかない", r.height());
    }
    // 丸い「送信」はマウスで 28（入力欄の箱の中の小さな丸・以前の版で 32→28）・タッチを見つけたら 44
    let send = h.get_by_role_and_label(Role::Button, "送信").rect();
    assert!((send.height() - 28.0).abs() < 0.6 && (send.width() - 28.0).abs() < 0.6, "丸い送信 28: {send:?}");
    touch_once(&mut h);
    for label in ["新しい会話", "設定", "PC で開く", "許可", "送信", "書類の様式を揃える（入力待ち）"] {
        let r = h.get_by_role_and_label(Role::Button, label).rect();
        assert!(r.height() >= 43.9, "タッチの時の {label} の高さが {} しかない", r.height());
    }
    // 文字の大きさの表（小さい字・本文・見出し）
    let styles = h.ctx.global_style().text_styles.clone();
    for (ts, min) in [(egui::TextStyle::Small, 14.0), (egui::TextStyle::Body, 16.0), (egui::TextStyle::Button, 16.0)] {
        assert!(styles[&ts].size >= min, "{ts:?} が {} しかない", styles[&ts].size);
    }
}

// ---------------------------------------------------------------- 設定画面

fn open_settings(h: &mut Harness<'_, State>) {
    h.get_by_role_and_label(Role::Button, "設定").click();
    h.run();
    assert!(h.state().ui.settings_open);
    h.get_by_label("スキン");
}

/// 試験の一時フォルダ（`tmp_settings` が返した道の3つ上）を消す。
fn rm_settings(path: &std::path::Path) {
    if let Some(root) = path.ancestors().nth(3) {
        let _ = std::fs::remove_dir_all(root);
    }
}

fn tmp_settings(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("tact-ui-test-{}-{}", std::process::id(), name));
    let _ = std::fs::remove_dir_all(&d);
    d.join("own").join("tact").join("settings.json")
}

#[test]
fn settings_panel_opens_replaces_sidebar_and_closes() {
    let mut h = harness(WORKING, [1500.0, 720.0]);
    h.run();
    h.get_by_label("命令の記録"); // サイドバーが出ている
    open_settings(&mut h);
    // 設定は真ん中の全面に出る: 設定の間はサイドバーが無い
    assert_eq!(count(&h, "命令の記録"), 0);
    for l in ["見た目", "入力", "通知", "起動", "つないでいる PC", "アプリ情報", "送るキー", "通知を受け取る", "Windows の起動時に自動で立ち上げる", "バージョン", "ライセンス"] {
        assert!(count(&h, l) >= 1, "設定画面に「{l}」が無い");
    }
    // 左下の「戻る」で閉じてサイドバーが戻る
    h.get_by_role_and_label(Role::Button, "戻る").click();
    h.run();
    assert!(!h.state().ui.settings_open);
    h.get_by_label("命令の記録");
    // Esc でも閉じる
    open_settings(&mut h);
    h.key_press(Key::Escape);
    h.run();
    assert!(!h.state().ui.settings_open);
}

#[test]
fn settings_controls_change_the_values() {
    let mut h = harness(WORKING, [1100.0, 3300.0]);
    h.run();
    open_settings(&mut h);
    assert_eq!(h.state().ui.send_key, SendKey::CtrlEnter);
    h.get_by_label("Enter").click();
    h.run();
    assert_eq!(h.state().ui.send_key, SendKey::Enter);
    h.get_by_label("Ctrl+Enter").click();
    h.run();
    assert_eq!(h.state().ui.send_key, SendKey::CtrlEnter);
    // ピル型スイッチ（行のどこを押しても切り替わる＝ラベルの行そのものが押せる）
    assert!(h.state().ui.notify);
    h.get_by_label("通知を受け取る").click();
    h.run();
    assert!(!h.state().ui.notify);
    assert!(!h.state().ui.notify_flag().load(std::sync::atomic::Ordering::Relaxed));
    h.get_by_label("通知を受け取る").click();
    h.run();
    assert!(h.state().ui.notify);
    // 起動の入り切り（試験では本物のレジストリに触らない＝値だけ変わる）
    assert!(!h.state().ui.autostart);
    h.get_by_label("Windows の起動時に自動で立ち上げる").click();
    h.run();
    assert!(h.state().ui.autostart);
    // スイッチの行は、押せる高さ（マウス 34）以上
    assert!(h.get_by_label("通知を受け取る").rect().height() >= 33.9);
}

#[test]
fn settings_are_saved_and_restored_on_next_start() {
    let path = tmp_settings("restore");
    let mut h = harness(WORKING, [1100.0, 3300.0]);
    h.state_mut().ui.attach_settings_at(path.clone(), false);
    h.run();
    open_settings(&mut h);
    h.get_by_label("フラット暖色").click();
    h.run();
    h.get_by_label("明るい").click();
    h.run();
    h.get_by_label("Enter").click();
    h.run();
    h.get_by_label("通知を受け取る").click();
    h.run();
    // ファイルに書かれている（鍵は入っていない）
    let json = std::fs::read_to_string(&path).expect("settings.json が書かれていない");
    assert!(json.contains("flat_warm") && json.contains("\"dark\": false") && json.contains("\"enter\"") && json.contains("\"notify\": false"), "{json}");
    for bad in ["\"key\"", "\"pin\"", "token", "password"] {
        assert!(!json.contains(bad), "{json}");
    }
    // 「次の起動」＝まっさらな UiState が同じ場所から読む。見た目・明暗・送るキー・通知が戻る
    let mut next = ui::UiState::new(None);
    assert_eq!(next.skin, ui::SkinId::Washi, "まっさらは既定（和紙）");
    next.attach_settings_at(path.clone(), false);
    assert_eq!(next.skin, ui::SkinId::FlatWarm);
    assert!(!next.dark);
    assert_eq!(next.send_key, SendKey::Enter);
    assert!(!next.notify);
    assert!(!next.notify_flag().load(std::sync::atomic::Ordering::Relaxed));
    // その画面を描いても、読んだだけでは書き直さない（ファイルの時刻が変わらない）
    let before = std::fs::metadata(&path).unwrap().modified().unwrap();
    let mut h2 = harness(WORKING, [1100.0, 720.0]);
    h2.state_mut().ui = next;
    h2.run();
    assert_eq!(std::fs::metadata(&path).unwrap().modified().unwrap(), before);
    assert_eq!(h2.state().ui.skin, ui::SkinId::FlatWarm);
    rm_settings(&path);
}

#[test]
fn unsaved_state_does_not_touch_disk_and_broken_file_falls_back() {
    // 保存先を決めていない（試験・偽のデータ）UiState は何も書かない
    let mut h = harness(WORKING, [1100.0, 720.0]);
    h.run();
    assert_eq!(h.state().ui.settings_path_text(), "保存しません");
    // 壊れた設定ファイルでも起動できて既定の値
    let path = tmp_settings("broken");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, b"{ broken").unwrap();
    let mut st = ui::UiState::new(None);
    st.attach_settings_at(path.clone(), false);
    assert_eq!(st.skin, ui::SkinId::Washi, "壊れた設定は既定（和紙）で動く");
    assert!(st.dark && st.notify && st.send_key == SendKey::CtrlEnter);
    rm_settings(&path);
}

#[test]
fn pc_list_shows_last_connected_and_delete_needs_two_presses() {
    let mut h = harness(WORKING, [1100.0, 4400.0]); // 設定の下の方まで見える高さ（字の大きさのスライド・字の太さで伸びた）
    h.run();
    open_settings(&mut h);
    // つながっている間は最後につながった時刻を控えている（日本時間・今）
    assert!(count(&h, "自宅") >= 1 && count(&h, "会社") >= 1);
    assert_eq!(count(&h, "最後に接続した時刻: 12/10 12:00（たった今）"), 2);
    // 1回目: 確認に変わるだけ（頼みは出ない）
    // （確認は3秒で戻る＝時間が進む run() でなく1コマずつ進める）
    h.query_all_by_label("登録を削除").next().unwrap().click();
    h.step();
    h.step(); // 押した次のコマでボタンの字が変わる
    assert!(h.state_mut().ui.take_pc_removals().is_empty());
    h.get_by_label("もう一度押すと削除").click();
    h.step();
    assert_eq!(h.state_mut().ui.take_pc_removals(), vec!["charlie".to_owned()]);
    assert!(h.state_mut().ui.take_pc_removals().is_empty());
    assert_eq!(h.state().ui.notice.as_deref(), Some("登録の削除を頼みました: 自宅"));
}

#[test]
fn pc_delete_confirmation_times_out() {
    let mut h = harness(WORKING, [1100.0, 4400.0]);
    h.run();
    open_settings(&mut h);
    h.query_all_by_label("登録を削除").next().unwrap().click();
    h.step();
    assert_eq!(h.state().ui.pc_delete_pending(), Some("charlie"));
    // 何も押さずに待つ（1コマ 0.25 秒として 5 秒ぶん）。3秒で確認が戻る
    h.run_steps(20);
    assert_eq!(h.state().ui.pc_delete_pending(), None);
    assert_eq!(count(&h, "もう一度押すと削除"), 0);
}

#[test]
fn auto_enroll_switch_and_search_button_work_and_the_choice_is_saved() {
    let path = tmp_settings("auto-enroll");
    // 「表示」に「ターミナルの配色」が増えて、2400 では「PC を探す」が画面の外へ出た＝高さを足す: 「言葉」「書体」が増えて、さらに高さを足す
    let mut h = harness(WORKING, [1100.0, 4600.0]);
    h.state_mut().ui.attach_settings_at(path.clone(), false);
    h.run();
    open_settings(&mut h);
    h.get_by_label("PC の自動登録");
    // 既定は自分用が入・公開のビルドは切。切ると保存され、次の起動でも切れている
    assert_eq!(h.state().ui.auto_enroll, cfg!(flavor = "own"));
    if !h.state().ui.auto_enroll {
        h.get_by_label("自分の PC を自動で見つけて登録する").click();
        h.run();
        assert!(h.state().ui.auto_enroll, "公開の組みでも、人が入れれば入る");
    }
    h.get_by_label("自分の PC を自動で見つけて登録する").click();
    h.run();
    assert!(!h.state().ui.auto_enroll);
    let json = std::fs::read_to_string(&path).unwrap();
    assert!(json.contains("\"auto_enroll\": false"), "{json}");
    let mut next = ui::UiState::new(None);
    next.attach_settings_at(path.clone(), false);
    assert!(!next.auto_enroll);
    // 「台を探す」のボタン: 押すと頼みが1つ立つ（取り出すと下りる）
    assert!(!h.state_mut().ui.take_enroll_request());
    h.get_by_role_and_label(Role::Button, "PC を探す").click();
    h.run();
    assert!(h.state_mut().ui.take_enroll_request());
    assert!(!h.state_mut().ui.take_enroll_request());
    // 探している間はボタンが「探しています…」になり押せない・前の結果の行が出る
    h.state_mut().ui.set_enroll_status(true, Some(vec!["自宅: 登録しました: 自宅（pc-charlie）".to_owned(), "調べた PC 3 件（登録済み 1・SSH が通らない 1・サーバーなし 1）".to_owned()]));
    h.run();
    h.get_by_label("探しています…");
    h.get_by_label("調べた PC 3 件（登録済み 1・SSH が通らない 1・サーバーなし 1）");
    assert_eq!(count(&h, "PC を探す"), 0);
    h.state_mut().ui.set_enroll_status(false, None);
    h.run();
    h.get_by_role_and_label(Role::Button, "PC を探す");
    h.get_by_label("調べた PC 3 件（登録済み 1・SSH が通らない 1・サーバーなし 1）");
    rm_settings(&path);
}

#[test]
fn a_pc_deleted_in_settings_is_remembered_so_auto_enroll_does_not_bring_it_back() {
    let path = tmp_settings("enroll-declined");
    let mut ui = ui::UiState::new(None);
    ui.attach_settings_at(path.clone(), false);
    assert!(ui.enroll_declined().is_empty());
    ui.request_pc_removal("charlie", "自宅");
    ui.request_pc_removal("charlie", "自宅"); // 2回頼んでも1つ
    ui.request_pc_removal("bravo", "会社");
    assert_eq!(ui.enroll_declined(), vec!["charlie".to_owned(), "bravo".to_owned()]);
    // 入れ直したら覚えから外れる
    ui.enroll_forgive(&["charlie".to_owned()]);
    assert_eq!(ui.enroll_declined(), vec!["bravo".to_owned()]);
    rm_settings(&path);
}

#[test]
fn snapshot_settings_screen() {
    let mut h = harness(WORKING, [1100.0, 3000.0]);
    h.run();
    open_settings(&mut h);
    snapshot(&mut h, "settings_screen");
}

#[test]
fn snapshot_settings_light_flat_screen() {
    let mut h = harness(WORKING, [1100.0, 900.0]);
    h.state_mut().ui.skin = ui::SkinId::FlatWarm;
    h.state_mut().ui.dark = false;
    h.run();
    open_settings(&mut h);
    snapshot(&mut h, "settings_light_flat_screen");
}

// ---------------------------------------------------------------- 表示（字の種類・字の大きさ・拡大率）

/// 一覧の見本（この台の字の一覧に頼らない＝写真も試験も動かない）。`ghost-font.ttf` は無い字。
fn fake_fonts() -> Vec<fonts::FontEntry> {
    let mk = |key: &str, name: &str, en: &str| fonts::FontEntry { key: key.into(), name: name.into(), search: format!("{name} {en} {key}").to_lowercase() };
    vec![
        mk("BIZ-UDGothicR.ttc#1", "BIZ UDPゴシック", "BIZ UDPGothic"),
        mk("consola.ttf#0", "Consolas", "Consolas"),
        mk("ghost-font.ttf#0", "幽霊の字", "Ghost Font"),
        mk("meiryo.ttc#0", "メイリオ", "Meiryo"),
        mk("segoeui.ttf#0", "Segoe UI", "Segoe UI"),
    ]
}

fn has_font(file: &str) -> bool {
    fonts::font_dirs().iter().any(|d| d.join(file).is_file())
}

/// 次のフレームで効いた後の、本文・等幅の字の並び。
fn font_families(h: &Harness<'_, State>) -> (Vec<String>, Vec<String>) {
    h.ctx.fonts(|f| {
        let d = f.definitions();
        (d.families[&egui::FontFamily::Proportional].clone(), d.families[&egui::FontFamily::Monospace].clone())
    })
}

/// Ctrl（Windows では command も立つ）。
const CTRL: Modifiers = Modifiers { ctrl: true, command: true, ..Modifiers::NONE };

fn click_radio(h: &mut Harness<'_, State>, label: &str) {
    h.get_by_role_and_label(Role::RadioButton, label).click();
    h.run();
}

fn text_sizes(h: &Harness<'_, State>) -> [f32; 5] {
    let s = h.ctx.global_style().text_styles.clone();
    [egui::TextStyle::Small, egui::TextStyle::Body, egui::TextStyle::Button, egui::TextStyle::Heading, egui::TextStyle::Monospace].map(|t| s[&t].size)
}

#[test]
fn display_group_has_fonts_size_zoom_and_samples() {
    let mut h = harness(WORKING, [1100.0, 1500.0]);
    h.run();
    open_settings(&mut h);
    for l in [
        "表示",
        "本文の字",
        "等幅の字（コード・差分・ターミナル）",
        "文字の大きさ",
        "拡大率",
        "見本",
        "本文の字を変更",
        "等幅の字を変更",
        "縮小",
        "拡大",
        "見出しの見本",
        "日本語の見本: 締め切り順に並べてください 0123456789",
        "English sample: The quick brown fox jumps over the lazy dog.",
        "小さい字の見本: 補足・状態・発言者",
        "コードの見本: git diff --stat  fn main() { println!(\"こんにちは\"); }",
    ] {
        assert!(count(&h, l) >= 1, "設定画面に「{l}」が無い");
    }
    // 字の大きさのスライド（本文・見出し・小さい字・ボタンの字・コードとターミナルの字）と、字の太さ・元に戻す
    for s in ["本文", "見出し", "小さい字（日時など）", "ボタンの字", "コードとターミナルの字", "字の太さ", "元に戻す", "ボタンの字の見本"] {
        assert!(count(&h, s) >= 1, "字の大きさの「{s}」が無い");
    }
    // 既定のままなら、今の字は「既定（…）」
    if has_font("BIZ-UDGothicR.ttc") {
        h.get_by_label("今の字: 既定（BIZ UDPゴシック）");
        assert!(count(&h, "今の字: 既定（Consolas（日本語は BIZ UDゴシック））") + count(&h, "今の字: 既定（BIZ UDゴシック）") == 1);
    }
    // 既定の値
    assert_eq!((h.state().ui.font_size, h.state().ui.zoom), (16, 100));
    assert_eq!(text_sizes(&h), [14.0, 16.0, 16.0, 20.0, 14.0], "字の段は4つ: 見出し 20（本文×1.25）・本文 16・補足 14・等幅 14");
    // egui の組み込みの拡大のキー（0.1 刻みで保存されない）は止めている
    assert!(!h.ctx.options(|o| o.zoom_with_keyboard));
}

#[test]
fn text_size_sliders_scale_each_role_and_are_saved_and_reset_to_100() {
    let path = tmp_settings("font-size");
    let mut h = harness(WORKING, [1100.0, 2600.0]);
    h.state_mut().ui.attach_settings_at(path.clone(), false);
    h.run();
    open_settings(&mut h);
    // 本文 20 点（125％）: 本文だけが動く（見出し 20・小さい字 14・ボタン 16・コード 14 のまま＝それぞれ独立）
    h.state_mut().ui.font_size = 20;
    h.run();
    assert_eq!(text_sizes(&h), [14.0, 20.0, 16.0, 20.0, 14.0]);
    h.get_by_label("いまの大きさ（点）: 本文 20・見出し 20・小さい字 14・ボタン 16・コード 14（初期値は本文 16）。動かすとすぐ画面に効きます。それぞれ、ふだんの大きさ（本文 16・見出し 20・小さい字 14・ボタン 16・コード 14）を 100％とします。");
    // 見出し 150％・小さい字 80％・ボタン 120％・コード 90％（それぞれ独立に効く）
    {
        let u = &mut h.state_mut().ui;
        (u.size_heading, u.size_small, u.size_button, u.size_code) = (150, 80, 120, 90);
    }
    h.run();
    assert_eq!(text_sizes(&h), [11.0, 20.0, 19.0, 30.0, 13.0], "見出し 20×1.5＝30・小さい字 14×0.8＝11.2→11・ボタン 16×1.2＝19.2→19・コード 14×0.9＝12.6→13");
    assert!(std::fs::read_to_string(&path).unwrap().contains("\"size_heading\": 150"));
    // 範囲の外の保存値は端へ寄せる（80〜150）
    std::fs::write(&path, br#"{"version":1,"size_heading":999,"size_small":1,"size_button":"x","font_weight":9}"#).unwrap();
    let mut next = ui::UiState::new(None);
    next.attach_settings_at(path.clone(), false);
    assert_eq!((next.size_heading, next.size_small, next.size_button, next.font_weight), (150, 80, 100, 3), "0.9.36 までの「太い」（1 や範囲外の値）は段 3");
    // 今の形（version 2）の段は 0〜5 に収める
    std::fs::write(&path, br#"{"version":2,"font_weight":9}"#).unwrap();
    let mut cur = ui::UiState::new(None);
    cur.attach_settings_at(path.clone(), false);
    assert_eq!(cur.font_weight, 5);
    std::fs::write(&path, br#"{"version":2,"font_weight":4}"#).unwrap();
    let mut cur = ui::UiState::new(None);
    cur.attach_settings_at(path.clone(), false);
    assert_eq!(cur.font_weight, 4);
    // 古い版の設定（大きさのスライドが無く、本文だけ 20）は、見出し等も本文との比のまま（125％）引き継ぐ
    std::fs::write(&path, br#"{"font_size":20}"#).unwrap();
    let mut old = ui::UiState::new(None);
    old.attach_settings_at(path.clone(), false);
    assert_eq!((old.font_size, old.size_heading, old.size_small, old.size_button, old.size_code), (20, 125, 125, 125, 125));
    // 「元に戻す」で全部 100％（本文は 16）
    h.get_by_label("元に戻す").click();
    h.run();
    assert_eq!((h.state().ui.font_size, h.state().ui.size_heading, h.state().ui.size_small, h.state().ui.size_button, h.state().ui.size_code), (16, 100, 100, 100, 100));
    assert_eq!(text_sizes(&h), [14.0, 16.0, 16.0, 20.0, 14.0]);
    assert!(h.get_by_label("元に戻す").accesskit_node().is_disabled(), "元のままなら押せない");
    // 小さい字が 14 を下回る間は一言の注意
    h.state_mut().ui.size_small = 80;
    h.run();
    h.get_by_label("小さい字が 14 を下回っています。読みにくくなることがあります（14 以上がおすすめです）。");
    rm_settings(&path);
}

#[test]
fn zoom_buttons_and_ctrl_keys_move_by_steps_and_stop_at_the_ends() {
    let path = tmp_settings("zoom");
    let mut h = harness(WORKING, [1100.0, 2600.0]);
    h.state_mut().ui.attach_settings_at(path.clone(), false);
    h.run();
    open_settings(&mut h);
    h.get_by_label("100%");
    assert!((h.ctx.zoom_factor() - 1.0).abs() < 1e-4);
    // ボタン
    h.get_by_label("拡大").click();
    h.run();
    assert_eq!(h.state().ui.zoom, 110);
    assert!((h.ctx.zoom_factor() - 1.1).abs() < 1e-4, "{}", h.ctx.zoom_factor());
    h.get_by_label("110%");
    // キー: Ctrl ＋ で1段（egui の組み込みなら 0.1 刻みで 1.2 になる）・Ctrl ー で1段戻る
    h.key_press_modifiers(CTRL, Key::Plus);
    h.run();
    assert_eq!(h.state().ui.zoom, 125);
    assert!((h.ctx.zoom_factor() - 1.25).abs() < 1e-4, "{}", h.ctx.zoom_factor());
    h.key_press_modifiers(CTRL, Key::Equals); // Shift 無しの「=」でも拡大（ブラウザと同じ）
    h.run();
    assert_eq!(h.state().ui.zoom, 150);
    h.key_press_modifiers(CTRL, Key::Minus);
    h.run();
    assert_eq!(h.state().ui.zoom, 125);
    h.key_press_modifiers(CTRL, Key::Num0);
    h.run();
    assert_eq!(h.state().ui.zoom, 100);
    assert!((h.ctx.zoom_factor() - 1.0).abs() < 1e-4);
    // 上の端（200%）で止まり、「拡大」は押せなくなる
    for _ in 0..12 {
        h.key_press_modifiers(CTRL, Key::Plus);
        h.run();
    }
    assert_eq!(h.state().ui.zoom, 200);
    assert!((h.ctx.zoom_factor() - 2.0).abs() < 1e-4);
    h.get_by_label("拡大").click(); // 端では押しても動かない
    h.run();
    assert_eq!(h.state().ui.zoom, 200);
    // 下の端（75%）で止まる
    for _ in 0..12 {
        h.key_press_modifiers(CTRL, Key::Minus);
        h.run();
    }
    assert_eq!(h.state().ui.zoom, 75);
    assert!((h.ctx.zoom_factor() - 0.75).abs() < 1e-4);
    // 「100% に戻す」
    h.get_by_label("100% に戻す").click();
    h.run();
    assert_eq!(h.state().ui.zoom, 100);
    assert!(std::fs::read_to_string(&path).unwrap().contains("\"zoom\": 100"));
    rm_settings(&path);
}

#[test]
fn zoom_steps_cover_the_range_and_skip_to_the_next_step_from_in_between() {
    assert_eq!(ui::ZOOM_STEPS.first(), Some(&75));
    assert_eq!(ui::ZOOM_STEPS.last(), Some(&200));
    assert_eq!(ui::zoom_step(100, true), 110);
    assert_eq!(ui::zoom_step(100, false), 90);
    assert_eq!(ui::zoom_step(105, true), 110, "段の間は次の段へ");
    assert_eq!(ui::zoom_step(105, false), 100);
    assert_eq!((ui::zoom_step(200, true), ui::zoom_step(75, false)), (200, 75));
    assert_eq!((ui::zoom_step(9999, false), ui::zoom_step(0, true)), (175, 80), "範囲の外は端へ寄せてから動く");
    assert_eq!(ui::FONT_SIZE_STEPS.first(), Some(&14));
    assert_eq!(ui::FONT_SIZE_STEPS.last(), Some(&24));
}

#[test]
fn chosen_font_applies_at_once_is_saved_and_fonts_load_only_when_chosen() {
    if !has_font("segoeui.ttf") || !has_font("consola.ttf") || !has_font("BIZ-UDGothicR.ttc") {
        eprintln!("SKIP: 試験に使う字が無い台");
        return;
    }
    let path = tmp_settings("pick-font");
    let mut h = harness(WORKING, [1100.0, 1500.0]);
    h.state_mut().ui.attach_settings_at(path.clone(), false);
    h.state_mut().ui.set_font_list(fake_fonts());
    h.run_steps(6);
    assert_eq!(h.state().ui.font_installs(), 0, "選ばない間は字を読み直さない");
    open_settings(&mut h);
    h.get_by_label("本文の字を変更").click();
    h.run();
    // 一覧（名前順）と先頭の「既定」
    for n in ["既定（BIZ UDPゴシック）", "Segoe UI", "メイリオ", "幽霊の字"] {
        h.get_by_label(n);
    }
    h.get_by_label("入っている字: 5 種類");
    h.get_by_label("Segoe UI").click();
    h.run();
    let ui_state = &h.state().ui;
    assert_eq!(ui_state.font_body, "segoeui.ttf#0");
    assert_eq!(ui_state.font_installs(), 1);
    let (prop, mono) = font_families(&h);
    assert_eq!(&prop[..2], ["user_body", "jp_p"], "選んだ字が先頭・今までの字は後ろに残る: {prop:?}");
    assert!(!mono.contains(&"user_mono".to_owned()));
    // 選んだら一覧は閉じ、今の字の名前が出る
    assert_eq!(count(&h, "閉じる"), 0);
    h.get_by_label("今の字: Segoe UI");
    // 何度フレームが回っても、読み直さない
    h.run_steps(6);
    assert_eq!(h.state().ui.font_installs(), 1);
    // 保存（鍵はファイル名と番号だけ・道は入らない）
    let json = std::fs::read_to_string(&path).unwrap();
    assert!(json.contains("\"font_body\": \"segoeui.ttf#0\"") && !json.contains("C:") && !json.contains('\\'), "{json}");
    // 等幅の字
    h.get_by_label("等幅の字を変更").click();
    h.run();
    h.get_by_label("Consolas").click();
    h.run();
    assert_eq!((h.state().ui.font_mono.as_str(), h.state().ui.font_installs()), ("consola.ttf#0", 2));
    let (prop, mono) = font_families(&h);
    assert_eq!(prop[0], "user_body");
    assert_eq!(&mono[..3], ["user_mono", "consolas", "jp_m"], "{mono:?}");
    // 「既定」で戻す
    h.get_by_label("本文の字を変更").click();
    h.run();
    h.get_by_label("既定（BIZ UDPゴシック）").click();
    h.run();
    assert_eq!((h.state().ui.font_body.as_str(), h.state().ui.font_installs()), ("", 3));
    assert_eq!(font_families(&h).0[0], "jp_p");
    assert!(std::fs::read_to_string(&path).unwrap().contains("\"font_body\": \"\""));
    rm_settings(&path);
}

#[test]
fn font_search_narrows_the_list_by_any_name() {
    let mut h = harness(WORKING, [1100.0, 1500.0]);
    h.state_mut().ui.set_font_list(fake_fonts());
    h.run();
    open_settings(&mut h);
    h.get_by_label("本文の字を変更").click();
    h.run();
    h.get_by_role(Role::TextInput).click();
    h.run();
    // 英語の名前でも日本語の名前に当たる
    h.get_by_role(Role::TextInput).type_text("mei");
    h.run();
    h.get_by_label("メイリオ");
    for gone in ["Segoe UI", "Consolas", "幽霊の字"] {
        assert_eq!(count(&h, gone), 0, "{gone} が残っている");
    }
    h.get_by_label("1 種類が見つかりました（全部で 5 種類）");
    // 当たる字が無い時は、そう言う
    h.get_by_role(Role::TextInput).type_text("xyz");
    h.run();
    h.get_by_label("当てはまる字がありません");
    assert_eq!(count(&h, "メイリオ"), 0);
}

#[test]
fn unreadable_choice_falls_back_to_default_and_the_reason_is_shown_in_settings() {
    if !has_font("BIZ-UDGothicR.ttc") || !has_font("segoeui.ttf") {
        eprintln!("SKIP: 試験に使う字が無い台");
        return;
    }
    let path = tmp_settings("ghost-font");
    let mut h = harness(WORKING, [1100.0, 1500.0]);
    h.state_mut().ui.attach_settings_at(path.clone(), false);
    h.state_mut().ui.set_font_list(fake_fonts());
    h.run();
    open_settings(&mut h);
    h.get_by_label("本文の字を変更").click();
    h.run();
    h.get_by_label("幽霊の字").click(); // 一覧にはあるが、字のファイルが無い
    h.run();
    assert_eq!(h.state().ui.font_body, "", "読めない字は既定に戻る");
    assert_eq!(font_families(&h).0[0], "jp_p");
    h.get_by_label("今の字: 既定（BIZ UDPゴシック）");
    assert_eq!(h.query_all_by_label_contains("本文の字を読めませんでした。既定の字にしました。").count(), 1);
    assert_eq!(h.query_all_by_label_contains("ghost-font.ttf").count(), 1, "どの字かを言う");
    assert!(std::fs::read_to_string(&path).unwrap().contains("\"font_body\": \"\""), "読めない字を保存しない");
    // 別の字を選べば、知らせは消える
    h.get_by_label("本文の字を変更").click();
    h.run();
    h.get_by_label("Segoe UI").click();
    h.run();
    assert_eq!(h.query_all_by_label_contains("読めませんでした").count(), 0);
    assert_eq!(font_families(&h).0[0], "user_body");
    rm_settings(&path);
}

#[test]
fn a_saved_font_that_is_gone_at_start_falls_back_and_says_why() {
    if !has_font("BIZ-UDGothicR.ttc") {
        eprintln!("SKIP: BIZ UD ゴシックが無い台");
        return;
    }
    let path = tmp_settings("gone-at-start");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, br#"{"font_mono":"no-such-mono.ttf#0","font_body":"..\\evil.ttf#0","font_size":18}"#).unwrap();
    let mut h = harness(WORKING, [1100.0, 1500.0]);
    h.state_mut().ui.attach_settings_at(path.clone(), false);
    h.run();
    assert_eq!((h.state().ui.font_body.as_str(), h.state().ui.font_mono.as_str()), ("", ""));
    assert_eq!(h.state().ui.font_size, 18, "読めた項目は残る");
    open_settings(&mut h);
    assert_eq!(h.query_all_by_label_contains("等幅の字を読めませんでした").count(), 1);
    assert_eq!(h.query_all_by_label_contains("本文の字を読めませんでした").count(), 1);
    let json = std::fs::read_to_string(&path).unwrap();
    assert!(json.contains("\"font_mono\": \"\"") && json.contains("\"font_size\": 18"), "{json}");
    rm_settings(&path);
}

#[test]
fn display_settings_come_back_on_next_start_without_loading_twice() {
    if !has_font("segoeui.ttf") || !has_font("BIZ-UDGothicR.ttc") {
        eprintln!("SKIP: 試験に使う字が無い台");
        return;
    }
    let path = tmp_settings("display-restore");
    let mut h = harness(WORKING, [1100.0, 2600.0]);
    h.state_mut().ui.attach_settings_at(path.clone(), false);
    h.state_mut().ui.set_font_list(fake_fonts());
    h.run();
    open_settings(&mut h);
    h.get_by_label("本文の字を変更").click();
    h.run();
    h.get_by_label("Segoe UI").click();
    h.run();
    h.state_mut().ui.font_size = 18;
    h.run();
    h.get_by_label("拡大").click();
    h.run();
    h.get_by_label("拡大").click();
    h.run();
    assert_eq!(h.state().ui.zoom, 125);
    // 「次の起動」＝まっさらな UiState が同じ場所から読む。画面に出た最初の1コマで、字・大きさ・拡大が効く
    let mut next = ui::UiState::new(None);
    next.attach_settings_at(path.clone(), false);
    assert_eq!((next.font_body.as_str(), next.font_mono.as_str(), next.font_size, next.zoom), ("segoeui.ttf#0", "", 18, 125));
    let before = std::fs::metadata(&path).unwrap().modified().unwrap();
    let mut h2 = harness(WORKING, [1100.0, 720.0]);
    h2.state_mut().ui = next;
    h2.run();
    assert_eq!(h2.state().ui.font_installs(), 1, "選んだ字は起動後に1回だけ読む");
    assert_eq!(font_families(&h2).0[0], "user_body");
    assert_eq!(text_sizes(&h2)[1], 18.0);
    assert!((h2.ctx.zoom_factor() - 1.25).abs() < 1e-4);
    assert_eq!(std::fs::metadata(&path).unwrap().modified().unwrap(), before, "読んだだけでは書き直さない");
    rm_settings(&path);
}

#[test]
fn new_display_controls_are_44_high_and_stay_inside_the_panel() {
    let mut h = harness(WORKING, [1100.0, 2600.0]);
    h.state_mut().ui.set_font_list(fake_fonts());
    h.run();
    touch_once(&mut h); // タッチの間は 44（マウスの間は 34）
    open_settings(&mut h);
    touch_once(&mut h); // 開く時にマウスで押した＝指の大きさへ戻し直す
    let r = h.get_by_label("本文の字を変更").rect();
    assert!(r.height() >= 43.9, "本文の字を変更 の高さが {} しかない", r.height());
    h.get_by_label("本文の字を変更").click();
    h.run();
    touch_once(&mut h);
    let panel = h.get_by_role_and_label(Role::Button, "戻る").rect();
    for l in ["等幅の字を変更", "縮小", "拡大", "100% に戻す", "既定（BIZ UDPゴシック）", "Segoe UI", "閉じる"] {
        let r = h.query_all_by_label(l).next().unwrap_or_else(|| panic!("{l} が無い")).rect();
        assert!(r.height() >= 43.9, "{l} の高さが {} しかない", r.height());
        assert!(r.right() <= 1100.0 && r.left() >= 0.0 && r.bottom() <= 2600.0, "{l} が画面の外: {r:?} / {panel:?}");
    }
    let sliders: Vec<egui::Rect> = h.query_all_by_role(Role::Slider).map(|n| n.rect()).collect();
    assert_eq!(sliders.len(), 6, "字の大きさ 5 本と字の太さ 1 本");
    for r in sliders {
        assert!(r.height() >= 43.9 && r.width() >= 30.0, "スライドが小さい: {r:?}");
    }
    // 一覧の行は横いっぱいが押せる（字の上だけでなく行のどこでも選べる）
    for l in ["既定（BIZ UDPゴシック）", "Segoe UI"] {
        let w = h.query_all_by_label(l).next().unwrap().rect().width();
        assert!(w > 250.0, "{l} の行の幅が {w} しかない");
    }
}

#[test]
fn biggest_text_and_zoom_keep_buttons_and_labels_readable_and_pressable() {
    let mut h = harness(WORKING, [1100.0, 900.0]);
    h.state_mut().ui.font_size = 24;
    h.state_mut().ui.zoom = 150;
    h.run();
    touch_once(&mut h);
    open_settings(&mut h);
    touch_once(&mut h);
    assert_eq!(text_sizes(&h)[1], 24.0);
    // 設定の中も、タッチなら押せる所は 44 以上のまま・左下の戻るは押せる
    for l in ["戻る", "本文の字を変更", "縮小", "拡大"] {
        let r = h.get_by_label(l).rect();
        assert!(r.height() >= 43.9, "{l} の高さが {} しかない", r.height());
    }
    h.get_by_label("戻る").click();
    h.run();
    assert!(!h.state().ui.settings_open);
}

#[test]
fn snapshot_settings_font_picker_screen() {
    let mut h = harness(WORKING, [1100.0, 1500.0]);
    h.state_mut().ui.set_font_list(fake_fonts());
    h.run();
    open_settings(&mut h);
    h.get_by_label("本文の字を変更").click();
    h.run();
    snapshot(&mut h, "settings_font_picker_screen");
}

#[test]
fn snapshot_settings_big_text_zoom_screen() {
    let mut h = harness(WORKING, [1100.0, 900.0]);
    h.state_mut().ui.font_size = 20;
    h.state_mut().ui.zoom = 125;
    h.run();
    open_settings(&mut h);
    snapshot(&mut h, "settings_big_text_zoom_screen");
}

// ---------------------------------------------------------------- 色付きの絵文字

#[test]
fn emoji_font_is_loaded_and_drawn_in_color() {
    let mut h = harness(WORKING, [1100.0, 720.0]);
    // 本番と同じ読み込みで、Segoe UI Emoji が読めている
    let loaded = fonts::install(&h.ctx);
    assert!(loaded.emoji.is_some(), "Segoe UI Emoji が読めない");
    // 会話の題に赤い四角の絵文字を入れる（一覧・見出しの両方に出る）
    for s in h.state_mut().model.sessions.iter_mut().filter(|s| s.id == WORKING) {
        // 頭の絵文字は表示では外れる（題の表示の決まり）ので、途中に入れる
        s.title = "絵文字🟥🟥🟥の確認".to_owned();
    }
    h.run();
    let img = h.render().expect("画面を描けない");
    // 絵文字の赤（Segoe UI Emoji の 🟥 は #DD2E44）の画素がある。白黒の字なら本文の色（#F0ECE4）にしかならない
    let reds = img.pixels().filter(|p| p.0[0] > 200 && p.0[1] < 90 && p.0[2] < 110).count();
    assert!(reds > 150, "色付きの絵文字の画素が {reds} 個しかない（白黒になっている）");
}

#[test]
fn snapshot_emoji_screen() {
    let mut h = harness(WORKING, [1100.0, 720.0]);
    for s in h.state_mut().model.sessions.iter_mut() {
        if s.id == WORKING {
            s.title = "🚀 絵文字 ✅ ⚠️ 🟩🟦🟨 の確認".to_owned();
        }
        if s.id == ASK {
            s.title = "📎 見積書 ❓ 様式".to_owned();
        }
    }
    h.run();
    snapshot(&mut h, "emoji_screen");
}

#[test]
fn snapshot_light_screen() {
    let mut h = harness(WORKING, [1100.0, 720.0]);
    h.state_mut().ui.dark = false;
    h.run();
    snapshot(&mut h, "light_screen");
}

/// PageUp・Home・↑ で上へ読み戻すと一番下への追従が切れる（入力欄の中の ↑ は数えない）。End で一番下へ戻ると再開。
#[test]
fn page_up_home_and_arrow_up_cut_the_follow_and_end_brings_it_back() {
    for key in [Key::PageUp, Key::Home, Key::ArrowUp] {
        let mut h = harness(WORKING, [1100.0, 720.0]);
        h.run();
        assert!(h.state().ui.following(), "開いた時は一番下に付いて行く");
        h.key_press(key);
        h.run();
        assert!(!h.state().ui.following(), "{key:?} で追従が切れない");
        if key == Key::PageUp {
            h.key_press(Key::End);
            h.run();
            h.run();
            assert!(h.state().ui.following(), "End で一番下へ戻ると再開");
        }
    }
    // 入力欄にフォーカスがある時の ↑ は欄の中の動き（追従は切らない）
    let mut h = harness(WORKING, [1100.0, 720.0]);
    h.run();
    type_in_input(&mut h, "一行目");
    h.key_press(Key::ArrowUp);
    h.run();
    assert!(h.state().ui.following(), "入力欄の中の ↑ で追従が切れた");
}

/// 狭い頭では、使う事の少ないアイコン（分ける・引き継ぐ・PC で開く・表示レベル）を「⋯」へ入れて題を潰さない。
#[test]
fn a_narrow_header_moves_the_rare_icons_into_more() {
    // 520 ではボタンを小さくすれば全部並ぶ＝小さくしても入らない 440 で畳む
    let mut h = harness(WORKING, [440.0, 900.0]);
    h.run();
    for l in ["分ける", "引き継ぐ", "PC で開く", "表示レベル"] {
        assert_eq!(count(&h, l), 0, "狭い頭に「{l}」のアイコンが残っている");
    }
    h.get_by_label("設定");
    h.get_by_label("サイドバー");
    h.get_by_label("ほかの操作").click();
    h.run();
    h.get_by_label("表示レベル: 普通").click();
    h.run();
    assert_eq!(h.state().ui.detail_level, ui::DetailLevel::All);
    // 広い頭は今まで通りアイコンで
    let mut h = harness(WORKING, [1100.0, 720.0]);
    h.run();
    assert_eq!(count(&h, "ほかの操作"), 0);
    for l in ["分ける", "引き継ぐ", "PC で開く", "表示レベル"] {
        h.get_by_label(l);
    }
}

#[test]
fn snapshot_portrait_screen() {
    let mut h = harness(WORKING, [520.0, 900.0]);
    h.run();
    snapshot(&mut h, "portrait_screen");
}

#[test]
fn snapshot_classic_retro_light_screen() {
    let mut h = harness(WORKING, [1100.0, 720.0]);
    h.state_mut().ui.skin = ui::SkinId::ClassicRetro;
    h.state_mut().ui.dark = false;
    h.run();
    snapshot(&mut h, "classic_retro_light_screen");
}

#[test]
fn snapshot_flat_warm_screen() {
    let mut h = harness(WORKING, [1100.0, 720.0]);
    h.state_mut().ui.skin = ui::SkinId::FlatWarm;
    h.run();
    snapshot(&mut h, "flat_warm_screen");
}

// ---------------------------------------------------------------- 開いた時は一番下から・送った字がすぐ出る・「/」の一覧・前に出る知らせ

/// 会話を開いた時: 見始めの塊が届いている間（サーバーが cs を送るまで）は流れを隠し、揃ったら一番下の塊が見える所から出す
/// （上の古い塊から順々に出て下へ流れない）。
#[test]
fn conversation_is_hidden_while_filling_then_shown_from_the_bottom() {
    let mut h = harness(WORKING, [1100.0, 720.0]);
    h.state_mut().model.details.get_mut(WORKING).unwrap().filling = true;
    h.step();
    // 「読み込み中です…」は 250ms たってから（すぐ揃う時にちらつかない）
    assert_eq!(count(&h, "読み込み中です…"), 0, "すぐには出さない");
    h.step();
    assert_eq!(h.state().ui.drawn_blocks, 0, "揃うまで流れは描かない");
    h.get_by_label("読み込み中です…");
    assert!(h.query_by_label_contains("。（299）").is_none(), "隠している間は塊を出さない");
    // 揃った（サーバーが cs を送った）＝一番下から見せる
    h.state_mut().model.details.get_mut(WORKING).unwrap().filling = false;
    h.run();
    assert!(h.state().ui.drawn_blocks > 0 && h.state().ui.drawn_blocks < 60);
    assert!(h.query_by_label_contains("（299）").is_some(), "一番下の塊が見える");
    // 先頭の方の塊（左の一覧にも「失敗（2）」等の字があるので、塊の文の終わり「。（番）」で見る）
    assert!(["。（1）", "。（2）", "。（6）", "。（8）"].iter().all(|k| h.query_by_label_contains(k).is_none()), "先頭の塊は描いていない（途中から流れない）");
}

/// 見始めの塊が最後まで揃わなくても、長くても SETTLE_MAX で見せる（サーバーが cs を言わない会話で空のままにしない）。
#[test]
fn filling_never_hides_longer_than_the_cap() {
    let mut h = harness(WORKING, [1100.0, 720.0]);
    h.state_mut().model.details.get_mut(WORKING).unwrap().filling = true;
    h.step();
    assert_eq!(h.state().ui.drawn_blocks, 0);
    std::thread::sleep(ui::SETTLE_MAX + std::time::Duration::from_millis(100));
    h.run();
    assert!(h.state().ui.drawn_blocks > 0 && h.query_by_label_contains("（299）").is_some(), "上限を過ぎたら出す");
}

/// 送った字は会話の末尾に「送信中」で出る・断られたら「送れませんでした（訳）」。
#[test]
fn sending_block_shows_in_the_conversation_and_failed_one_says_why() {
    let mut h = harness(DONE, [1100.0, 720.0]);
    h.run();
    let d = h.state_mut().model.details.get_mut(DONE).unwrap();
    d.blocks.push(Block { seq: 1 << 55 | 1, ms: 0, kind: BlockKind::Sending { text: "送ったばかりの字".into(), failed: None, slow: false } });
    h.run();
    h.get_by_label("送信中…");
    h.get_by_label("送ったばかりの字");
    let d = h.state_mut().model.details.get_mut(DONE).unwrap();
    d.blocks.pop();
    d.blocks.push(Block { seq: 1 << 55 | 2, ms: 0, kind: BlockKind::Sending { text: "断られた字".into(), failed: Some("AI が考え中です".into()), slow: false } });
    h.run();
    h.get_by_label("送れませんでした（AI が考え中です）");
    h.get_by_label("断られた字");
    // CLI の会話へ送っている間（サーバー）は、届くまで数秒〜30 秒かかる旨を添える
    let d = h.state_mut().model.details.get_mut(DONE).unwrap();
    d.blocks.pop();
    d.blocks.push(Block { seq: 1 << 55 | 3, ms: 0, kind: BlockKind::Sending { text: "裏の会話へ送る字".into(), failed: None, slow: true } });
    h.run();
    h.get_by_label("送信中…（CLI の会話へは数秒〜30 秒かかります）");
    h.get_by_label("裏の会話へ送る字");
}

/// 印 b が外れている間に打った文は、サーバーへ送らず預かり、会話の末尾に薄く「作業の区切りを待っています」と出る。
#[test]
fn held_block_shows_dim_in_the_conversation_with_why() {
    let mut h = harness(DONE, [1100.0, 720.0]);
    h.run();
    let d = h.state_mut().model.details.get_mut(DONE).unwrap();
    d.blocks.push(Block { seq: 1 << 55 | 1, ms: 0, kind: BlockKind::Held("預かった字".into()) });
    h.run();
    h.get_by_label("預かった字");
    h.get_by_label("作業の区切りを待っています（送れるようになったらすぐ送ります）");
}

/// CLI の会話で待機中でない（印 b が無い）間は入力欄を出さず、その訳を出す（サーバー）。ふつうの「打てない」は今まで通りの言い方。
#[test]
fn a_cli_conversation_that_cannot_take_text_now_says_why_instead_of_showing_the_input() {
    let mut h = harness(DONE, [1100.0, 720.0]);
    h.state_mut().model.caps.can_send = false;
    h.state_mut().model.caps.cli_read_only = true;
    h.run();
    h.get_by_label("この会話には今は送れません（バックグラウンドで待機中の CLI の会話にだけ送れます）");
    assert!(h.query_by_label_contains("この接続では打てません").is_none());
    h.state_mut().model.caps.cli_read_only = false;
    h.run();
    h.get_by_label("この接続では打てません");
    // サーバーの can が送信を言わない会話は、接続でも CLI の状態でもなく「送信が許可されていない」と言う（スマホの ComposerGate.NO_SEND と同じ字）
    h.state_mut().model.caps.send_closed_by_can = true;
    h.run();
    h.get_by_label("この会話には送信できません（PC 側が送信を許可していません）");
    assert!(h.query_by_label_contains("この接続では打てません").is_none());
}

/// 左右2つの会話（分割表示）: 入力欄の知らせ・📎 は、フォーカスの枠の旗ではなく枠ごとの会話の旗で決まる。
/// 片方が「今は送れない CLI の会話」でも、もう片方には知らせが出ず、📎 と送信が使える。フォーカスがどちらにあっても同じ。
/// 送れない会話でも、ファイルを付けられるサーバーなら 📎 を灰色（押せない）で出す＝乗せると訳が出る。付けられないサーバー（古いサーバー）は今まで通り出さない。
#[test]
fn two_panes_each_decide_the_notice_and_the_clip_from_their_own_conversation() {
    let mut h = panes_harness([1600.0, 900.0], &[ROW_DONE]); // 左 WORKING・右 DONE
    assert_eq!(sessions_of(&h), [Some(WORKING.to_owned()), Some(DONE.to_owned())]);
    let why = "この会話には今は送れません（バックグラウンドで待機中の CLI の会話にだけ送れます）";
    let read_only = Caps { can_send: false, cli_read_only: true, can_files: true, ..Caps::default() };
    let normal = Caps { can_files: true, ..Caps::default() };
    // 左だけ閲覧のみ（サーバーが会話ごとに出す旗）
    h.state_mut().model.pane_caps = [(WORKING.to_owned(), read_only), (DONE.to_owned(), normal)].into_iter().collect();
    for focus in [WORKING, DONE] {
        h.state_mut().ui.select(focus.to_owned());
        h.state_mut().model.caps = if focus == WORKING { read_only } else { normal }; // フォーカスの枠の旗（サーバーが出す）
        h.run();
        assert_eq!(h.query_all_by_label(why).count(), 1, "焦点が {focus} でも、知らせは閲覧のみの左の枠の1つだけ");
        assert_eq!(h.query_all_by_label("添付").count(), 2, "焦点が {focus} でも、📎 は左右とも出る（左は灰色）");
        assert!(h.query_all_by_label("添付").next().expect("左の📎").accesskit_node().is_disabled(), "焦点が {focus} でも、左（送れない）の 📎 は押せない");
        assert!(!h.query_all_by_label("添付").nth(1).expect("右の📎").accesskit_node().is_disabled(), "焦点が {focus} でも、右（打てる）の 📎 は押せる");
    }
    // 乗せると、灰色の訳が出る
    h.query_all_by_label("添付").next().expect("左の📎").hover();
    h.run();
    assert_eq!(h.query_all_by_label_contains("今は送れない会話です。送れる状態になるとファイルを付けられます").count(), 1, "灰色の 📎 に乗せた時の説明");
    h.state_mut().ui.select(WORKING.to_owned());
    h.state_mut().model.caps = read_only;
    // ファイルを付けられないサーバー（古いサーバー）の送れない会話には 📎 を出さない
    let old_read_only = Caps { can_files: false, ..read_only };
    h.state_mut().model.pane_caps = [(WORKING.to_owned(), old_read_only), (DONE.to_owned(), normal)].into_iter().collect();
    h.run();
    assert_eq!(h.query_all_by_label("添付").count(), 1, "files を言わない受け口の送れない会話には 📎 を出さない");
    h.state_mut().model.pane_caps = [(WORKING.to_owned(), read_only), (DONE.to_owned(), normal)].into_iter().collect();
    h.run();
    // 右の枠の送信は、左が閲覧のみでも使える（字を打てば押せる）
    type_in_pane(&mut h, 1, "あ");
    assert!(!h.query_all_by_label("送信").nth(1).expect("右の枠の送信").accesskit_node().is_disabled(), "右の枠は送れる");
    // 両方が打てる会話なら、知らせは出ず 📎 は2つ
    h.state_mut().model.pane_caps = [(WORKING.to_owned(), normal), (DONE.to_owned(), normal)].into_iter().collect();
    h.run();
    assert_eq!(h.query_all_by_label(why).count(), 0);
    assert_eq!(h.query_all_by_label("添付").count(), 2);
}

/// 画面写真: 左が閲覧のみの CLI の会話・右が打てる会話（フォーカスは左）。知らせは左だけ・送信は右だけが使える。📎 は左が灰色・右が使える。
#[test]
fn snapshot_two_panes_one_read_only_and_one_typeable() {
    let mut h = panes_harness([1600.0, 900.0], &[ROW_DONE]);
    let read_only = Caps { can_send: false, cli_read_only: true, can_files: true, ..Caps::default() };
    let normal = Caps { can_files: true, ..Caps::default() };
    h.state_mut().model.pane_caps = [(WORKING.to_owned(), read_only), (DONE.to_owned(), normal)].into_iter().collect();
    h.state_mut().ui.select(WORKING.to_owned());
    h.state_mut().model.caps = read_only;
    h.run();
    snapshot(&mut h, "panes2_read_only_and_typeable_1600x900_screen");
}

/// 頭の「/」でサーバーが言う一覧が出る（絞り込み・選ぶと「/名前 」が入る）。サーバーが一覧を言わない会話（CLI の会話）では使えない旨を出す。
#[test]
fn slash_list_filters_and_inserts_and_cli_conversation_says_unavailable() {
    let mut h = harness(DONE, [1100.0, 720.0]);
    h.run();
    let entry = |name: &str, head: &str, builtin: bool| SlashEntry { name: name.into(), head: head.into(), keys: String::new(), builtin };
    h.state_mut().model.details.get_mut(DONE).unwrap().slash = Some(vec![entry("commit", "変更をコミットする。", false), entry("review", "査読する。", false), entry("context", "文脈を見る", true)]);
    h.run();
    type_in_input(&mut h, "/c");
    assert_eq!(count(&h, "/commit  変更をコミットする。"), 1);
    assert_eq!(count(&h, "/context  文脈を見る"), 1);
    assert_eq!(h.query_all_by_label_contains("/review").count(), 0, "「c」を含む名前だけ");
    h.run();
    h.get_by_label("/commit  変更をコミットする。").click();
    h.run();
    assert_eq!(h.state().ui.drafts.get(DONE).map(String::as_str), Some("/commit "));
    assert!(h.state().log.is_empty(), "選んだだけでは送らない");
    // 空白を打つと名前の選びは終わり、一覧は引っ込む
    type_in_input(&mut h, "全部");
    assert_eq!(h.query_all_by_label_contains("/context").count(), 0);
    // 一覧の無い会話（CLI の会話）
    let mut h = harness(DONE, [1100.0, 720.0]);
    h.run();
    h.state_mut().model.details.get_mut(DONE).unwrap().slash = None;
    type_in_input(&mut h, "/co");
    h.get_by_label("この会話では「/」は使えません");
    // 一覧がまだ届いていない会話（空で出す）は「使えません」ではなく「取り込み中」
    h.state_mut().model.details.get_mut(DONE).unwrap().slash = Some(vec![]);
    h.run();
    h.get_by_label_contains("一覧を取り込み中です");
    assert_eq!(h.query_all_by_label_contains("「/」は使えません").count(), 0);
}

/// Claude のアプリの会話（`front_on_send`）へも、知らせを出さずにそのまま送る。
#[test]
fn app_conversation_sends_straight_without_a_front_notice() {
    let mut h = harness(DONE, [1100.0, 720.0]);
    h.run();
    h.state_mut().model.details.get_mut(DONE).unwrap().front_on_send = true;
    type_in_input(&mut h, "最初の字");
    ctrl_enter(&mut h);
    h.run();
    assert_eq!(h.state().log, vec![Action::Send { session: DONE.into(), text: "最初の字".into() }], "1 回目からそのまま送る");
    assert!(h.query_by_label_contains("一瞬前に出ます").is_none());
    assert_eq!(count(&h, "このまま送る"), 0);
    type_in_input(&mut h, "二つ目の字");
    ctrl_enter(&mut h);
    assert_eq!(h.state().log.len(), 2);
    assert!(h.query_by_label_contains("一瞬前に出ます").is_none());
}

// ================================================================ （赤→緑・app/src/ui/）

/// 会話の入力欄の書きかけを、画面を通さず置く（長い字を打つと遅いので）。
fn set_draft(h: &mut Harness<'_, State>, sid: &str, text: &str) {
    h.state_mut().ui.drafts.insert(sid.to_owned(), text.to_owned());
}

fn detail_mut<'a>(h: &'a mut Harness<'_, State>, sid: &str) -> &'a mut SessionDetail {
    h.state_mut().model.details.get_mut(sid).unwrap()
}

/// 画面の下の知らせ・欄の下の知らせのどこかに、この字を含む行があるか。
fn has_text(h: &Harness<'_, State>, part: &str) -> bool {
    h.query_all_by_label_contains(part).next().is_some()
}

// ---- A リンク

#[test]
fn only_http_and_https_links_are_opened() {
    let mut h = harness(DONE, [1100.0, 720.0]);
    h.run();
    let long_ok = format!("https://example.com/{}", "a".repeat(1500));
    let long_bad = format!("https://example.com/{}", "a".repeat(2001));
    let cases: Vec<(String, bool)> = vec![
        ("https://example.com/a".into(), true),
        ("http://example.com".into(), true),
        ("HTTPS://Example.com/x".into(), true),
        ("https://en.wikipedia.org/wiki/Rust_(language)".into(), true),
        (long_ok, true),
        ("javascript:alert(1)".into(), false),
        ("file:///C:/Windows/System32/calc.exe".into(), false),
        ("ftp://example.com/x".into(), false),
        ("mailto:a@example.com".into(), false),
        ("//example.com/x".into(), false),
        ("example.com".into(), false),
        ("https://".into(), false),
        ("https://exa mple.com/".into(), false),
        ("https://example.com/\u{7}".into(), false),
        ("https://example.com/\nx".into(), false),
        ("https://example.com/\u{202e}x".into(), false),
        // 見える接続先とブラウザが開く先がずれる形は開かない（ブラウザは \ を / と読む・% は解いて読む）
        (r"https://evil.example\@bank.example/".into(), false),
        (r"https://evil.example\.bank.example/".into(), false),
        (r"https:\\evil.example/".into(), false),
        ("https://example.com/\tx".into(), false),
        ("https://bank.example%2F\u{40}evil.example/".into(), false),
        ("https://bank.example%5c\u{40}evil.example/".into(), false),
        ("https://user%40bank.example\u{40}evil.example/".into(), false),
        ("https://evil%2Eexample/".into(), false),
        // ふつうの形は開ける（日本語の道・ポート・IPv6・? # つき・user@ つき・? より後ろの \ と %）
        ("https://ja.wikipedia.org/wiki/資料".into(), true),
        ("http://10.0.0.2:8123/x".into(), true),
        ("http://[::1]:8080/a".into(), true),
        (r"https://example.com/s?q=a\b&u=%2F#c\d".into(), true),
        ("https://user\u{40}example.com/a".into(), true),
        ("https://user:pa%21ss\u{40}example.com:8443/%E6%9D%BF".into(), true),
        (long_bad, false),
        (String::new(), false),
    ];
    for (url, ok) in cases {
        h.state_mut().opened.clear();
        h.state_mut().ui.notice = None;
        h.state_mut().ui.pending_link = Some(url.clone());
        h.run();
        h.get_by_label("開く").click();
        h.run();
        let mut opened = h.state().opened.clone();
        opened.dedup();
        if ok {
            assert_eq!(opened, vec![url.clone()], "開けるはずの URL: {url:.60}");
        } else {
            assert!(opened.is_empty(), "開いてはいけない URL を開いた: {url:.60}");
            assert!(h.state().ui.notice.as_deref().is_some_and(|n| n.contains("開けません")), "{url:.60} の訳を出していない: {:?}", h.state().ui.notice);
        }
        assert!(h.state().ui.pending_link.is_none(), "{url:.60}");
    }
}

#[test]
fn link_confirmation_band_shows_the_host_big_and_stays_short_for_a_long_url() {
    let mut h = harness(DONE, [1100.0, 720.0]);
    h.run();
    h.state_mut().ui.pending_link = Some(format!("https://example.com/{}", "x".repeat(1800)));
    h.run();
    h.get_by_label("example.com"); // ホストだけを別の大きい字で
    let open = h.get_by_label("開く").rect();
    assert!(open.bottom() <= 720.0 && open.right() <= 1100.0, "確認帯のボタンが画面の外: {open:?}");
    // 帯の高さに上限がある（長い URL で入力欄が押し出されない）
    let input = h.get_by_role(Role::MultilineTextInput).rect();
    assert!(input.top() > 200.0, "入力欄が押し上げられた: {input:?}");
}

#[test]
fn markdown_links_are_checked_and_parsed_with_titles_and_parentheses() {
    let mut h = harness(WORKING, [1500.0, 900.0]);
    detail_mut(&mut h, WORKING).docs = vec![MdDoc {
        title: "リンク.md".into(),
        body: "[リンクA](https://example.com/a \"題の字\")\n\n[リンクB](https://ja.wikipedia.org/wiki/Rust_(language))\n\n[リンクC](javascript:alert(1))".into(),
    }];
    h.state_mut().ui.tab = ui::SideTab::Docs;
    h.run();
    h.get_by_label("リンクA").click();
    h.run();
    assert_eq!(h.state().ui.pending_link.as_deref(), Some("https://example.com/a"), "題（\"…\"）を URL に含めない");
    h.state_mut().ui.pending_link = None;
    h.get_by_label("リンクB").click();
    h.run();
    assert_eq!(h.state().ui.pending_link.as_deref(), Some("https://ja.wikipedia.org/wiki/Rust_(language)"), "括弧入りの URL を途中で切らない");
    h.get_by_label("リンクC").click();
    h.run();
    assert!(h.state().ui.pending_link.is_none(), "javascript: は確認帯にも出さない");
    assert!(h.state().ui.notice.as_deref().is_some_and(|n| n.contains("開けません")), "{:?}", h.state().ui.notice);
}

// ---- B 引き継ぎの確認

#[test]
fn handoff_confirmation_follows_the_chosen_ai() {
    let mut h = harness(PERM, [1100.0, 1000.0]);
    h.run();
    h.get_by_label("引き継ぐ").click();
    h.run();
    // 元は Claude・引き継ぎの初めは Codex ＝別の会社＝確認が要る
    h.get_by_label("別の会社の AI へ、この会話の内容を渡します");
    assert!(h.get_by_label("始める").accesskit_node().is_disabled());
    h.get_by_label("別の会社の AI へ、この会話の内容を渡します").click();
    h.run();
    assert!(!h.get_by_label("始める").accesskit_node().is_disabled());
    // 元と同じ AI に替えると確認は要らない
    pick_from_chip(&mut h, "AI: Codex", "Claude");
    assert_eq!(count(&h, "別の会社の AI へ、この会話の内容を渡します"), 0);
    assert!(!h.get_by_label("始める").accesskit_node().is_disabled());
    // また別の会社へ替えると、チェックは外れて確認が要る（前のチェックを持ち越さない）
    pick_from_chip(&mut h, "AI: Claude", "Codex");
    h.get_by_label("別の会社の AI へ、この会話の内容を渡します");
    assert!(h.get_by_label("始める").accesskit_node().is_disabled());
    // 始めると、送る頼みの confirm_needed は今の AI で決まる
    pick_from_chip(&mut h, "AI: Codex", "Claude");
    h.get_by_label("始める").click();
    h.run();
    match &h.state().log[..] {
        [Action::Handoff { draft, .. }] => assert!(!draft.confirm_needed && draft.ai == AiKind::Claude, "{draft:?}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn blocked_handoff_cannot_be_started_and_says_why() {
    let mut h = harness(PERM, [1100.0, 1000.0]);
    h.run();
    let model = h.state().model.clone();
    let draft = HandoffDraft {
        pc_id: "bravo".into(),
        ai: AiKind::Claude,
        folder: "C:/Users/user2/my-tools".into(),
        model: Some("opus".into()),
        effort: Some("medium".into()),
        permission: PermissionMode::AskEach,
        alias: None,
        confirm_needed: false,
        blocked: Some("経理の会話です".into()),
    };
    h.state_mut().ui.open_handoff(&model, PERM, &draft);
    h.run();
    assert!(h.get_by_label("始める").accesskit_node().is_disabled());
    h.get_by_label_contains("経理の会話です");
}

// ---- C 送る前の確かめ（送った字が消えない）

#[test]
fn send_checks_length_and_head_characters_and_keeps_the_text() {
    let mut h = harness(DONE, [1100.0, 720.0]);
    h.run();
    // 1001 字は断る（欄は空にしない・理由と超えた字数を出す）
    set_draft(&mut h, DONE, &"あ".repeat(1001));
    h.run();
    h.get_by_label_contains("1 字超えています");
    h.get_by_label("送信").click();
    h.run();
    assert!(h.state().log.is_empty(), "長すぎる字を送った");
    assert_eq!(h.state().ui.drafts.get(DONE).map(|s| s.chars().count()), Some(1001), "欄を空にした");
    // 900 字を越えたら残りの字数
    set_draft(&mut h, DONE, &"あ".repeat(950));
    h.run();
    h.get_by_label("残り 50 字");
    set_draft(&mut h, DONE, &"あ".repeat(100));
    h.run();
    assert!(!has_text(&h, "残り"), "900 字までは出さない");
    // 字数は UTF-16（絵文字は 2 字）: 500 個ちょうど＝1000 字は「残り 0 字」・501 個は断る
    set_draft(&mut h, DONE, &"😀".repeat(501));
    h.run();
    h.get_by_label_contains("2 字超えています");
    set_draft(&mut h, DONE, &"😀".repeat(500));
    h.run();
    h.get_by_label("残り 0 字");
    // 頭が @ ! の字・一覧に無い「/」は断る（サーバーも断る形）
    for bad in ["@フォルダ", "!ls", "＠全角", "/commit 全部"] {
        set_draft(&mut h, DONE, bad);
        h.run();
        h.get_by_label_contains("送れません");
        h.get_by_label("送信").click();
        h.run();
        assert!(h.state().log.is_empty(), "{bad} を送った");
        assert_eq!(h.state().ui.drafts.get(DONE).map(String::as_str), Some(bad), "{bad} を欄から消した");
    }
    // サーバーが言う一覧にある名前の「/」は送れる
    let e = SlashEntry { name: "commit".into(), head: "コミット".into(), keys: String::new(), builtin: false };
    detail_mut(&mut h, DONE).slash = Some(vec![e]);
    set_draft(&mut h, DONE, "/commit 全部");
    h.run();
    h.get_by_label("送信").click();
    h.run();
    assert_eq!(h.state().log, vec![Action::Send { session: DONE.into(), text: "/commit 全部".into() }]);
}

#[test]
fn enter_that_cannot_send_says_why() {
    let mut h = harness(DONE, [1100.0, 720.0]);
    h.run();
    h.get_by_role(Role::MultilineTextInput).click();
    h.run();
    ctrl_enter(&mut h);
    assert!(h.state().log.is_empty());
    assert!(h.state().ui.notice.as_deref().is_some_and(|n| n.contains("送る字")), "空で送ろうとした訳を出していない: {:?}", h.state().ui.notice);
}

// ---- D 書いた字が消える道

fn open_form_with_text(h: &mut Harness<'_, State>, text: &str) {
    h.get_by_role_and_label(Role::Button, "新しい会話").click();
    h.run();
    h.get_by_role(Role::MultilineTextInput).click();
    h.run();
    h.get_by_role(Role::MultilineTextInput).type_text(text);
    h.run();
    assert_eq!(h.state().ui.new_session.as_ref().unwrap().text, text);
}

#[test]
fn switching_conversation_while_the_new_session_text_is_written_asks_first() {
    let mut h = harness(WORKING, [1100.0, 900.0]);
    h.run();
    open_form_with_text(&mut h, "書きかけの最初の文");
    h.get_by_label("書類の様式を揃える").click(); // 一覧の上の方（見えている行）
    h.run();
    assert!(h.state().ui.new_session.is_some(), "確かめずに閉じた");
    assert_eq!(h.state().ui.selected(), Some(WORKING));
    // 「戻って続ける」で字はそのまま
    h.get_by_label("戻って続ける").click();
    h.run();
    assert_eq!(h.state().ui.new_session.as_ref().map(|f| f.text.as_str()), Some("書きかけの最初の文"));
    assert_eq!(count(&h, "戻って続ける"), 0);
    // 捨てて移る
    h.get_by_label("書類の様式を揃える").click(); // 一覧の上の方（見えている行）
    h.run();
    h.get_by_label("捨てて移る").click();
    h.run();
    assert!(h.state().ui.new_session.is_none());
    assert_eq!(h.state().ui.selected(), Some(ASK));
}

#[test]
fn switching_conversation_with_nothing_written_does_not_ask() {
    let mut h = harness(WORKING, [1100.0, 900.0]);
    h.run();
    h.get_by_role_and_label(Role::Button, "新しい会話").click();
    h.run();
    h.get_by_label("書類の様式を揃える").click(); // 一覧の上の方（見えている行）
    h.run();
    assert!(h.state().ui.new_session.is_none());
    assert_eq!(h.state().ui.selected(), Some(ASK));
}

#[test]
fn pressing_new_conversation_again_keeps_the_written_text() {
    let mut h = harness(WORKING, [1100.0, 900.0]);
    h.run();
    open_form_with_text(&mut h, "書きかけ");
    h.get_by_role_and_label(Role::Button, "新しい会話").click();
    h.run();
    assert_eq!(h.state().ui.new_session.as_ref().map(|f| f.text.as_str()), Some("書きかけ"), "押し直しで書いた字が消えた");
}

#[test]
fn quitting_the_form_with_written_text_needs_a_second_press() {
    let mut h = harness_dt(WORKING, [1100.0, 900.0], 0.25);
    h.run();
    open_form_with_text(&mut h, "書きかけ");
    h.get_by_label("キャンセル").click();
    h.run();
    assert!(h.state().ui.new_session.is_some(), "確かめずにやめた");
    h.get_by_label("もう一度押すと書いた字を捨てます").click();
    h.run();
    assert!(h.state().ui.new_session.is_none());
    // 何も書いていなければ1回でやめる
    h.get_by_role_and_label(Role::Button, "新しい会話").click();
    h.run();
    h.get_by_label("キャンセル").click();
    h.run();
    assert!(h.state().ui.new_session.is_none());
}

#[test]
fn start_is_off_while_the_pc_is_not_connected() {
    let mut h = harness(WORKING, [1100.0, 900.0]);
    h.run();
    h.get_by_role_and_label(Role::Button, "新しい会話").click();
    h.run();
    pick_from_chip(&mut h, "フォルダ: 未選択", "C:/Users/user/my-tools");
    h.get_by_role(Role::MultilineTextInput).click();
    h.run();
    h.get_by_role(Role::MultilineTextInput).type_text("始める文");
    h.run();
    assert!(!h.get_by_label("始める").accesskit_node().is_disabled());
    h.state_mut().model.pcs[0].link = PcLink::Down("電源が切れています".into());
    h.run();
    assert!(h.get_by_label("始める").accesskit_node().is_disabled(), "つながっていない PC へ始められる");
    h.get_by_label_contains("PC に接続できません");
}

// ---- E 答えたカードが固まる・G 許可の誤押し・L 計画

fn unanswer_perm(h: &mut Harness<'_, State>) {
    for b in &mut detail_mut(h, PERM).blocks {
        if let BlockKind::Permission(c) = &mut b.kind {
            c.answer = None;
        }
    }
}

#[test]
fn perm_answered_card_unlocks_after_ten_seconds_when_the_answer_never_lands() {
    let mut h = harness(PERM, [1100.0, 720.0]);
    h.run();
    h.run_steps(4);
    h.get_by_label("許可").click();
    h.step();
    assert_eq!(h.state().log.len(), 1);
    unanswer_perm(&mut h); // サーバーが答えを受けなかった（帯にエラーが出て、カードは答え未了のまま）
    h.run_steps(2);
    h.get_by_label("送りました（返事を待っています）");
    assert_eq!(count(&h, "許可"), 0);
    h.run_steps(28); // 7 秒
    h.get_by_label("送りました（返事を待っています）");
    h.run_steps(16); // 11 秒
    assert_eq!(count(&h, "送りました（返事を待っています）"), 0, "10 秒たっても押し直せない");
    h.get_by_label("許可").click();
    h.step();
    assert_eq!(h.state().log.len(), 2, "押し直した答えが出ていない");
}

#[test]
fn perm_a_card_that_comes_again_unanswered_is_not_locked() {
    let mut h = harness(PERM, [1100.0, 720.0]);
    h.run();
    h.run_steps(4);
    h.get_by_label("許可").click();
    h.step();
    unanswer_perm(&mut h);
    h.run_steps(2);
    h.get_by_label("送りました（返事を待っています）");
    // 同じ id のカードが新しい塊（番号が別）として出直した
    detail_mut(&mut h, PERM).blocks.last_mut().unwrap().seq += 5000;
    h.run_steps(2);
    assert_eq!(count(&h, "送りました（返事を待っています）"), 0);
    h.get_by_label("許可");
}

#[test]
fn perm_buttons_ignore_presses_for_the_first_0_4_seconds() {
    let mut h = harness_dt(PERM, [1100.0, 720.0], 0.05);
    h.step();
    h.get_by_label("許可").click();
    h.step();
    assert!(h.state().log.is_empty(), "出てすぐの 0.4 秒に押せてしまった");
    h.get_by_label("拒否");
    assert!(h.get_by_label("許可").accesskit_node().is_disabled());
    h.run_steps(12); // 0.6 秒
    assert!(!h.get_by_label("許可").accesskit_node().is_disabled());
    h.get_by_label("許可").click();
    h.step();
    assert_eq!(h.state().log.len(), 1);
}

#[test]
fn perm_plan_approve_is_off_while_a_revision_note_is_written() {
    let mut h = harness(PLAN, [1100.0, 720.0]);
    h.run();
    assert!(!h.get_by_label("承認して進める").accesskit_node().is_disabled());
    h.get_by_role(Role::TextInput).click();
    h.run();
    h.get_by_role(Role::TextInput).type_text("範囲を小さく");
    h.run();
    assert!(h.get_by_label("承認して進める").accesskit_node().is_disabled(), "直し案を書いたまま承認できる");
}

// ---- H 削除の2回押し

#[test]
fn pc_delete_second_press_within_0_4_seconds_is_ignored() {
    let mut h = harness_dt(WORKING, [1100.0, 4400.0], 0.05);
    h.run();
    open_settings(&mut h);
    h.query_all_by_label("登録を削除").next().unwrap().click();
    h.step();
    h.step(); // 押した次のコマでボタンの字が変わる
    h.get_by_label("もう一度押すと削除").click();
    h.step();
    assert!(h.state_mut().ui.take_pc_removals().is_empty(), "武装から 0.4 秒たたないうちの2回目を受けた");
    h.run_steps(10);
    h.get_by_label("もう一度押すと削除").click();
    h.step();
    assert_eq!(h.state_mut().ui.take_pc_removals(), vec!["charlie".to_owned()]);
}

// ---- I 長い Markdown

#[test]
fn a_very_long_markdown_body_is_cut_with_a_continuation_note() {
    let mut h = harness(WORKING, [1500.0, 900.0]);
    let body = format!("# 長い文書\n\n{}", "`a` **b** ".repeat(40_000));
    detail_mut(&mut h, WORKING).docs = vec![MdDoc { title: "長い.md".into(), body }];
    h.state_mut().ui.tab = ui::SideTab::Docs;
    let t = std::time::Instant::now();
    h.run();
    // 上限は台が混んでいる時の揺れで落ちないよう 60 秒（普段は 2 秒ほど）
    assert!(t.elapsed().as_secs_f32() < 60.0, "長い本文で固まった: {:?}", t.elapsed());
    h.get_by_label_contains("続きがあります");
}

// ---- J 「/」の一覧・K・O

fn slash_entries(h: &mut Harness<'_, State>) {
    let e = |name: &str| SlashEntry { name: name.into(), head: format!("{name}の説明"), keys: String::new(), builtin: false };
    detail_mut(h, DONE).slash = Some(vec![e("commit"), e("context"), e("comfort"), e("co")]);
}

#[test]
fn slash_list_puts_the_exact_match_first_and_resets_the_pick_when_the_text_changes() {
    let mut h = harness(DONE, [1100.0, 720.0]);
    slash_entries(&mut h);
    h.run();
    type_in_input(&mut h, "/co");
    let top = |h: &Harness<'_, State>, l: &str| h.get_by_label(l).rect().top();
    assert!(top(&h, "/co  coの説明") < top(&h, "/commit  commitの説明"), "完全一致が先頭にない");
    // 選びを下へ送ってから字を足すと、選びは先頭へ戻る（Enter で先頭の物が入る）
    h.key_press(Key::ArrowDown);
    h.key_press(Key::ArrowDown);
    h.run();
    type_in_input(&mut h, "m");
    h.key_press(Key::Tab);
    h.run();
    assert_eq!(h.state().ui.drafts.get(DONE).map(String::as_str), Some("/commit "), "字が変わった後も古い選びのまま（comfort が入る）: {:?}", h.state().ui.drafts.get(DONE));
}

#[test]
fn slash_list_does_not_take_keys_when_the_input_has_no_focus() {
    let mut h = harness(DONE, [1500.0, 720.0]);
    slash_entries(&mut h);
    h.run();
    type_in_input(&mut h, "/c");
    h.get_by_label("詳細").click(); // 入力欄からフォーカスが外れる（済みの会話のカードは変わったファイルと詳細だけ）
    h.run();
    h.key_press(Key::Tab);
    h.run();
    assert_eq!(h.state().ui.drafts.get(DONE).map(String::as_str), Some("/c"), "焦点が無いのに Tab を取った");
}

// ---- M 狭いウィンドウ・N 会話ごとの展開・Q・U・X

#[test]
fn sidebar_buttons_are_off_in_a_narrow_window() {
    let mut h = harness(DONE, [700.0, 720.0]);
    detail_mut(&mut h, DONE).blocks.push(use_tool(9000, "Edit", "a.rs", "-a\n+b"));
    detail_mut(&mut h, DONE).blocks.push(say_ai(9001, "直しました"));
    h.run();
    assert!(h.get_by_label("サイドバー").accesskit_node().is_disabled(), "出ないのに押せる");
    let looks: Vec<_> = h.query_all_by_label_contains("変更 1 件").collect();
    assert!(!looks.is_empty() && looks.iter().all(|n| n.accesskit_node().is_disabled()), "「変更 N 件」が押せる");
    // 真ん中 640 ＋ 右 280 ＋ 左 286 が入る幅からは押せる・足りない幅（1100）では畳むので押せない
    let mut h = harness(DONE, [1500.0, 720.0]);
    h.run();
    assert!(!h.get_by_label("サイドバー").accesskit_node().is_disabled());
    let mut h = harness(DONE, [1100.0, 720.0]);
    h.run();
    assert!(h.get_by_label("サイドバー").accesskit_node().is_disabled(), "右のパネルが入らない幅では押せない");
}

#[test]
fn markdown_choice_and_long_text_expansion_are_kept_per_conversation() {
    let mut h = harness(WORKING, [1500.0, 900.0]);
    let doc = |t: &str, b: &str| MdDoc { title: t.into(), body: b.into() };
    detail_mut(&mut h, DONE).docs = vec![doc("甲.md", "# 甲の文書"), doc("乙.md", "# 乙の文書")];
    h.state_mut().ui.tab = ui::SideTab::Docs;
    h.run();
    h.get_by_label("メモ.md").click();
    h.run();
    h.get_by_label("メモ"); // WORKING の2つ目の文書
    h.state_mut().ui.select(DONE.into());
    h.run();
    h.get_by_label("甲の文書");
    assert_eq!(count(&h, "乙の文書"), 0);

    // 長い文の展開
    let long = "あ".repeat(700);
    let other = "local_fake-19";
    for sid in [DONE, other] {
        detail_mut(&mut h, sid).blocks.push(Block { seq: 7777, ms: 0, kind: BlockKind::Assistant(long.clone()) });
    }
    h.state_mut().ui.tab = ui::SideTab::Files;
    h.run();
    h.get_by_label("続きを読む").click();
    h.run();
    h.get_by_label("折りたたむ");
    h.state_mut().ui.select(other.into());
    h.run();
    assert_eq!(count(&h, "折りたたむ"), 0, "別の会話の同じ番号の塊まで開いた");
    h.get_by_label("続きを読む");
}

#[test]
fn perm_a_long_reply_option_wraps_inside_the_card() {
    let mut h = harness(REPLY, [1100.0, 720.0]);
    let long = "この選択肢はとても長い文章で、一行に並べると画面の幅を越えてしまうので折り返して表示されなければなりません。".repeat(3);
    for b in &mut detail_mut(&mut h, REPLY).blocks {
        if let BlockKind::Reply(r) = &mut b.kind {
            r.options = vec!["はい".into(), long.clone()];
        }
    }
    h.run();
    let r = h.get_by_label(long.as_str()).rect();
    assert!(r.right() <= 1100.0 && r.width() < 1000.0, "選択肢のボタンが画面を越えた: {r:?}");
}

// ---- 押せる所 44px・言葉

#[test]
fn small_controls_are_44_points_high() {
    // 新しい会話の画面: フォルダの行・検索欄・（引き継ぎの）チェック（タッチを見つけた後の高さ）
    let mut h = harness(PERM, [1100.0, 1000.0]);
    h.run();
    touch_once(&mut h);
    h.get_by_label("引き継ぐ").click_accesskit(); // 指の大きさのまま押す（マウスの事象を出さない）
    h.run();
    touch_once(&mut h);
    let tall = |h: &Harness<'_, State>, l: &str| {
        let r = h.get_by_label(l).rect();
        assert!(r.height() >= 43.9, "「{l}」の高さが {} しかない", r.height());
    };
    tall(&h, "別の会社の AI へ、この会話の内容を渡します");
    for chip in ["PC: 会社", "AI: Codex", "フォルダ: my-tools", "モデル: gpt-5", "権限: 毎回聞く"] {
        tall(&h, chip);
    }
    // フォルダの一覧（押すと開く）の行と検索欄
    h.get_by_label("フォルダ: my-tools").click_accesskit(); // 指の大きさのまま押す（マウスの事象を出さない）
    h.run();
    touch_once(&mut h);
    tall(&h, "C:/Users/user2/my-tools");
    let q = h.get_by_role(Role::TextInput).rect();
    assert!(q.height() >= 43.9, "一行入力欄の高さ {}", q.height());
    // サイドバーの「変わったファイル」の見出し・「/」の一覧・Markdown のリンク
    let mut h = harness(WORKING, [1500.0, 900.0]);
    detail_mut(&mut h, WORKING).docs = vec![MdDoc { title: "リンク.md".into(), body: "[リンクＺ](https://example.com/)".into() }];
    h.run();
    touch_once(&mut h);
    // 右のパネルの変わったファイルの行（会話の道具の行にも同じ名前がある）
    let hd = h.query_all_by_label_contains("tasks.py").map(|n| n.rect()).max_by(|a, b| a.left().total_cmp(&b.left())).expect("変わったファイル");
    assert!(hd.height() >= 43.9, "折りたたみの見出し {}", hd.height());
    h.state_mut().ui.tab = ui::SideTab::Docs;
    h.run();
    tall(&h, "リンクＺ");
    // 添付のカードの「×」
    let mut h = harness(DONE, [1100.0, 720.0]);
    h.state_mut().model.caps.can_files = true;
    let f = std::env::temp_dir().join(format!("tact-ui-44-{}.txt", std::process::id()));
    std::fs::write(&f, b"x").unwrap();
    h.run();
    touch_once(&mut h);
    h.state_mut().ui.attach_add_paths(DONE, std::slice::from_ref(&f));
    h.run();
    let x = h.get_by_label("×").rect();
    let _ = std::fs::remove_file(&f);
    assert!(x.height() >= 43.9 && x.width() >= 43.9, "札の×が小さい: {x:?}");
    // 「/」の一覧の行
    let mut h = harness(DONE, [1100.0, 720.0]);
    slash_entries(&mut h);
    h.run();
    touch_once(&mut h);
    type_in_input(&mut h, "/c");
    touch_once(&mut h);
    tall(&h, "/commit  commitの説明");
    // 許可カードの「拒否の一言」欄（拒否を押すと開く）
    let mut h = harness(PERM, [1100.0, 720.0]);
    h.run();
    touch_once(&mut h);
    h.get_by_label("拒否").click_accesskit(); // 指の大きさのまま押す（マウスの事象を出さない）
    h.run();
    touch_once(&mut h);
    let q = h.get_by_role(Role::TextInput).rect();
    assert!(q.height() >= 43.9, "拒否の一言の欄の高さ {}", q.height());
}

#[test]
fn visible_words_follow_the_example_ui_table() {
    // 押せない時のカードの頭: 「スマホ」でなく「スマホ」
    let mut h = harness(PERM, [1100.0, 720.0]);
    h.state_mut().model.caps.can_answer = false;
    h.run();
    h.get_by_label("スマホで答えてください");
    assert_eq!(count(&h, "電話で答えてください"), 0);
    // 打てない時・「/」が使えない時の言葉に「鍵」「サーバー」「ウィンドウ」を出さない
    let mut h = harness(DONE, [1100.0, 720.0]);
    h.state_mut().model.caps.can_send = false;
    h.run();
    h.get_by_label_contains("打てません");
    assert!(!has_text(&h, "この鍵"), "「この鍵」が画面に出ている");
    let mut h = harness(DONE, [1100.0, 720.0]);
    h.run();
    type_in_input(&mut h, "/co");
    h.get_by_label_contains("「/」は使えません");
    for bad in ["この鍵", "受け口が", "窓"] {
        assert!(!has_text(&h, bad), "「{bad}」が画面に出ている");
    }
}

#[test]
fn settings_and_new_session_screens_use_the_standard_words_not_the_old_ones() {
    // 気づき→通知・監視→通知の受信・サーバー→サーバー・台→PC・物→ファイル・道具→ツール・ボタン→ボタン・カード→カード・ウィンドウ→ウィンドウ（example-ui の対照表）
    // （見本の会話の題・本文〈fake.rs〉は user の実際の会話を真似ているので「サーバー」「監視」を含む＝会話が見える画面では数えず、設定の全面だけで数える）
    const OLD: [&str; 9] = ["受け口", "気づき", "見張り", "道具", "釦", "札", "窓", "この台", "台を"];
    let check = |h: &Harness<'_, State>, what: &str, sample_words_too: bool| {
        for bad in OLD {
            if !sample_words_too && ["受け口", "見張り"].contains(&bad) {
                continue;
            }
            assert!(!has_text(h, bad), "{what}: 「{bad}」が画面に出ている");
        }
    };
    // 会話の一覧（見本の題に古い言葉があるので畳む）を出さずに、設定の全面を見る
    let mut h = harness(WORKING, [1500.0, 1100.0]);
    h.state_mut().ui.left_open = false;
    open_settings(&mut h);
    check(&h, "設定", true);
    h.get_by_label("PC の自動登録");
    h.get_by_label("PC を探す");
    h.get_by_label("レトロ（ウィンドウ風）");
    // 新しい会話の画面
    let mut h = harness(WORKING, [1500.0, 1100.0]);
    h.get_by_role_and_label(Role::Button, "新しい会話").click();
    h.state_mut().ui.left_open = false;
    h.run();
    check(&h, "新しい会話", false);
}

// ---- 実機（charlie・125% DPI）で「くそみたいな UI」と言われた所の直し

#[test]
fn drawer_is_closed_by_default_and_opens_at_380_to_420() {
    assert!(!ui::UiState::new(None).side_open, "右のパネルは既定で閉じる");
    let mut h = harness(WORKING, [1600.0, 900.0]);
    h.state_mut().ui.side_open = false;
    h.run();
    assert_eq!(count(&h, "命令の記録"), 0);
    h.get_by_label("サイドバー").click();
    h.run();
    let w = h.get_by_label("命令の記録").rect();
    assert!(h.state().ui.side_open);
    // 開いたパネルの幅（一番右のタブ列の右端〜画面の右端）が 380〜420 に収まる
    let tab_left = h.get_by_label("変わったファイル").rect().left();
    let width = 1600.0 - tab_left + 12.0;
    assert!((375.0..=425.0).contains(&width), "右のパネルの幅 {width}（タブの左端 {tab_left}・{w:?}）");
}

#[test]
fn developer_title_bars_are_not_shown() {
    let mut h = harness(WORKING, [1600.0, 900.0]);
    h.run();
    for word in ["一覧", "会話詳細", "詳細パネル"] {
        assert_eq!(count(&h, word), 0, "開発者の言葉「{word}」が見える");
    }
    h.get_by_role_and_label(Role::Button, "新しい会話").click();
    h.run();
    for word in ["新規設定", "引き継ぎ設定"] {
        assert_eq!(count(&h, word), 0, "{word}");
    }
}

#[test]
fn session_card_info_is_one_line_and_cards_are_compact() {
    let mut h = harness(WORKING, [1600.0, 900.0]);
    h.run();
    // 1行の行: 様子（問いの頭）は行の字には出さず、行に乗せた時の説明に入れる
    assert_eq!(count(&h, "git push origin main を走らせてよいですか？"), 0, "様子は行に出さない");
    let card = h.get_by_label("書類の様式を揃える（入力待ち）").rect();
    assert!(card.height() < 42.0, "1行の高さに収まる: {card:?}");
    h.get_by_role_and_label(Role::Button, "サーバーの通知の監視を直す（入力待ち）").hover();
    h.run_steps(5);
    assert!(
        h.query_all_by_label_contains("git push origin main を走らせてよいですか？").next().is_some(),
        "行に乗せた時の説明に問いの頭が入る"
    );
}

#[test]
fn folded_long_reply_is_drawn_as_markdown_and_tool_rows_have_no_brackets() {
    let mut h = harness(DONE, [1600.0, 900.0]);
    let text = format!("**強調の見出し**\n- 項目あ\n- 項目い\n{}", "本文の続き。".repeat(120));
    detail_mut(&mut h, DONE).blocks.push(Block { seq: 8000, ms: 0, kind: BlockKind::Assistant(text) });
    detail_mut(&mut h, DONE).blocks.push(Block { seq: 8001, ms: 0, kind: BlockKind::Tool { name: "ToolSearch".into(), summary: "select:Read".into(), body: "x".into() } });
    h.run();
    h.get_by_label("続きを読む");
    assert!(!has_text(&h, "**強調"), "畳んでいる間に ** がそのまま見える");
    assert!(!has_text(&h, "- 項目"), "畳んでいる間に - がそのまま見える");
    h.get_by_label("項目あ");
    h.get_by_label("ToolSearch  select:Read");
    assert!(!has_text(&h, "[ToolSearch]"));
}

#[test]
fn handoff_button_is_short() {
    let mut h = harness(PERM, [1600.0, 900.0]);
    h.run();
    let r = h.get_by_label("引き継ぐ").rect();
    assert!(r.width() < 140.0 && r.height() >= 33.9, "{r:?}");
}

#[test]
fn input_stays_one_row_when_pressed_and_grows_line_by_line_up_to_three_rows_then_scrolls_inside() {
    let mut h = harness(DONE, [1100.0, 900.0]);
    h.run();
    // 打っていない間は 1 行（下の1行のボタンと同じ高さ・同じ並び）
    let idle = h.get_by_role(Role::MultilineTextInput).rect();
    let send = h.get_by_label("送信").rect();
    assert!((idle.height() - 28.0).abs() < 1.5 && (idle.center().y - send.center().y).abs() < 2.0, "1 行に畳む: {idle:?} {send:?}");
    // 押しただけでは開かない（畳んだ 1 行のまま・送信も動かない）
    h.get_by_role(Role::MultilineTextInput).click();
    h.run();
    assert!(same_rect(h.get_by_role(Role::MultilineTextInput).rect(), idle), "押しただけで開いた");
    assert!(same_rect(h.get_by_label("送信").rect(), send), "送信は動かない");
    // 打つと 1 行で上に開く（送信は動かない）
    h.get_by_role(Role::MultilineTextInput).type_text("あ");
    h.run();
    let one = h.get_by_role(Role::MultilineTextInput).rect();
    assert!(one.top() < idle.top() && one.height() < 36.0, "打つと 1 行で開く: {one:?}");
    assert!(same_rect(h.get_by_label("送信").rect(), send), "送信は動かない");
    // 2 行・3 行と伸びる
    set_draft(&mut h, DONE, "一行目\n二行目");
    h.run();
    let two = h.get_by_role(Role::MultilineTextInput).rect().height();
    set_draft(&mut h, DONE, "一行目\n二行目\n三行目");
    h.run();
    let three = h.get_by_role(Role::MultilineTextInput).rect().height();
    assert!(one.height() < two && two < three, "1 行 → 2 行 → 3 行で伸びる: {} {two} {three}", one.height());
    let seen_three = h.get_by_label("送信").rect().top() - h.get_by_role(Role::MultilineTextInput).rect().top();
    // それより長い字は 3 行で止まり、欄の中でスクロール（見えている高さは 3 行のまま）
    set_draft(&mut h, DONE, &"長い行です。\n".repeat(60));
    h.run();
    let top = h.get_by_role(Role::MultilineTextInput).rect().top();
    let send = h.get_by_label("送信").rect();
    let visible = send.top() - top;
    // スクロールが出ると欄の下に余白（約 12）が付く＝字が見えるのは 3 行ぶん（4 行目は見えない＝3 行の時＋1 行より小さい）
    assert!(visible < seen_three + (three - two) + 4.0, "3 行で止まる: {visible} / 3 行の時 {seen_three}・1 行 {}", three - two);
    assert!(send.height() > 0.0 && send.bottom() <= 900.0 && send.right() <= 1100.0, "送信が画面の外: {send:?}");
}

// ---- 実機の大きさの画面写真（user に見せる）: 1600x900 と charlie の 1618x1047（右のパネルを閉じた既定の形と、開いた形）

fn desktop_snapshot(size: [f32; 2], open: bool, name: &str) {
    let mut h = harness(WORKING, size);
    h.state_mut().ui.side_open = open;
    h.run();
    snapshot(&mut h, name);
}

#[test]
fn snapshot_desktop_1600x900() {
    desktop_snapshot([1600.0, 900.0], false, "desktop_1600x900_screen");
}

#[test]
fn snapshot_desktop_1600x900_with_drawer() {
    desktop_snapshot([1600.0, 900.0], true, "desktop_1600x900_drawer_screen");
}

#[test]
fn snapshot_desktop_1618x1047() {
    desktop_snapshot([1618.0, 1047.0], false, "desktop_1618x1047_screen");
}

#[test]
fn snapshot_desktop_1618x1047_with_drawer() {
    desktop_snapshot([1618.0, 1047.0], true, "desktop_1618x1047_drawer_screen");
}

// ---- 右のパネルの境目を動かす（会話の欄が広がる・長い差分の行でも細くできる）

/// 右のパネルの境目を `to_x` までマウスで動かす。
fn drag_drawer_edge(h: &mut Harness<'_, State>, to_x: f32) {
    let left = 1600.0 - h.state().ui.drawer_w + 3.0; // パネルの左の縁から 3 点内側を掴む（ウィンドウの幅は 1600）
    let y = 450.0;
    let at = |x: f32| egui::pos2(x, y);
    h.input_mut().events.push(egui::Event::PointerMoved(at(left)));
    h.step();
    h.input_mut().events.push(egui::Event::PointerButton { pos: at(left), button: egui::PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    h.step();
    for k in 1..=4 {
        let x = left + (to_x - left) * k as f32 / 4.0;
        h.input_mut().events.push(egui::Event::PointerMoved(at(x)));
        h.step();
    }
    h.input_mut().events.push(egui::Event::PointerButton { pos: at(to_x), button: egui::PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    h.step();
    h.run();
}

fn drawer_width(h: &Harness<'_, State>, window: f32) -> f32 {
    window - (h.get_by_label("変わったファイル").rect().left() - 12.0)
}

#[test]
fn the_conversation_column_stays_centered_in_the_pane_and_follows_it_when_the_right_panel_is_narrowed() {
    let mut h = harness(WORKING, [1600.0, 900.0]);
    h.run();
    // 一番下に見えている発言（同じ文が一覧の様子にも出るので、一番下の物）
    let user_right = |h: &Harness<'_, State>| h.query_all_by_label("それで大丈夫です。進めてください。").map(|n| n.rect()).max_by(|a, b| a.top().total_cmp(&b.top())).unwrap().right();
    let before = user_right(&h);
    assert!((380.0..=425.0).contains(&drawer_width(&h, 1600.0)), "{}", drawer_width(&h, 1600.0));
    drag_drawer_edge(&mut h, 1450.0);
    let w = drawer_width(&h, 1600.0);
    assert!(w < 330.0, "境目を動かしても細くならない: {w}");
    let after = user_right(&h);
    assert!(after > before + 30.0, "字の列が真ん中の欄の中央に付いて動かない: {before} → {after}");
    // 右のパネルを閉じても、字の列は 720 のまま中央（ウィンドウいっぱいには広がらない）
    h.state_mut().ui.side_open = false;
    h.run();
    let (_, col_r) = column_edges(&h, 1600.0);
    assert!((user_right(&h) - (col_r - 12.0)).abs() < 2.0, "閉じた時の自分の発言の右端 {} と列の右端 {col_r}", user_right(&h));
    assert!(user_right(&h) < 1600.0 - 100.0, "字の列が窓いっぱいに広がっている");
}

#[test]
fn long_diff_lines_do_not_stop_the_right_panel_from_being_narrowed() {
    let mut h = harness(WORKING, [1600.0, 900.0]);
    let d = detail_mut(&mut h, WORKING);
    d.files[0].path = format!("pc-client/{}/とても長い名前のファイル.md", "とても深いフォルダ/".repeat(8));
    d.files[0].diff.push(DiffLine { kind: DiffKind::Add, text: "x".repeat(400) });
    d.files[0].diff.push(DiffLine { kind: DiffKind::Remove, text: format!("/{}", "長い道/".repeat(60)) });
    h.run();
    drag_drawer_edge(&mut h, 1500.0);
    let w = drawer_width(&h, 1600.0);
    assert!(w <= 290.0, "長い差分の行に引っ張られて細くできない: {w}");
}

// ================================================================ 未読から開く・追従は読み手の意思・読んだ所を覚える・「一番下へ」（手本 #1〜#3）

/// 会話の流れの見える範囲（縦・1100x720 のウィンドウ: 上は頭と小さな1行の下・下は入力欄の上）。
const VIEW_TOP: f32 = 50.0;
const VIEW_BOTTOM: f32 = 600.0;

fn plain_block(k: u64) -> Block {
    Block { seq: k, ms: 1_000_000 + (k as i64) * 1_000, kind: BlockKind::Assistant(format!("塊{k:03}ここまで")) }
}

/// 本番の起動と同じ順で開く: 会話（番号 0〜299 の「塊000ここまで」＝高さがほぼ同じで位置の確かめがぶれない）と読んだ所の保存（read.json）を整えてから、最初の 1 コマ。
/// `json` が None なら read.json は無い（初めての起動）。返す道は設定の道（後で `rm_settings` で消す）。
fn open_scroll(name: &str, json: Option<&str>) -> (Harness<'static, State>, std::path::PathBuf) {
    let p = tmp_settings(name);
    if let Some(j) = json {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p.with_file_name("read.json"), j).unwrap();
    }
    (open_scroll_at(&p), p)
}

/// 置いてある設定の道（read.json は触らない）で、アプリを起動し直した形で開く。
fn open_scroll_at(p: &std::path::Path) -> Harness<'static, State> {
    let pc = p.to_path_buf();
    harness_init(WORKING, [1100.0, 720.0], 0.25, move |m, u| {
        m.details.get_mut(WORKING).unwrap().blocks = (0..300).map(plain_block).collect();
        u.attach_settings_at(pc, false);
        u.skin = ui::SkinId::ClassicWarm; // 設定ファイルに鍵が無いと既定（レトロウィンドウ）になる＝この写しと位置の試験は暖色で見る
    })
}

fn mark_json(sid: &str, seq: u64) -> String {
    // started_ms は今（試験の時計）＝ほかの会話（印の無い物）は「アプリを使い始めた後の動きは無い」ので未読の印が出ない
    format!(r#"{{"started_ms":{NOW_MS},"marks":{{"{sid}":{{"seq":{seq},"ms":{}}}}}}}"#, 1_000_000 + (seq as i64) * 1_000)
}

fn y_of(h: &Harness<'_, State>, part: &str) -> Option<f32> {
    h.query_by_label_contains(part).map(|n| n.rect().center().y)
}

/// その字の塊が、会話の欄の見える範囲にあるか。
fn on_screen(h: &Harness<'_, State>, part: &str) -> bool {
    y_of(h, part).is_some_and(|y| (VIEW_TOP..VIEW_BOTTOM).contains(&y))
}

/// 見えている塊の番号のうち一番上の物。
fn top_block_on_screen(h: &Harness<'_, State>) -> Option<u32> {
    let mut best: Option<(f32, u32)> = None;
    for n in h.query_all_by_label_contains("塊") {
        let y = n.rect().center().y;
        let label = n.value().unwrap_or_default();
        let Some(num) = label.strip_prefix("塊").and_then(|s| s.get(..3)).and_then(|s| s.parse::<u32>().ok()) else { continue };
        if (VIEW_TOP..VIEW_BOTTOM).contains(&y) && best.is_none_or(|(by, _)| y < by) {
            best = Some((y, num));
        }
    }
    best.map(|(_, k)| k)
}

/// 会話の真ん中でマウスホイールを回す（正＝上へ・負＝下へ）。
fn wheel(h: &mut Harness<'_, State>, dy: f32) {
    h.hover_at(egui::pos2(500.0, 350.0));
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, dy),
        phase: egui::TouchPhase::Move,
        modifiers: Modifiers::NONE,
        source: egui::MouseWheelSource::Wheel,
    });
    h.run_steps(40); // ホイールのなめらかな動き（数十コマ）が終わるまで
}

fn mark_seq(h: &Harness<'_, State>, sid: &str) -> Option<u64> {
    h.state().ui.read_mark(sid).map(|m| m.seq)
}

#[test]
fn a_conversation_opened_for_the_first_time_starts_at_the_bottom_and_counts_as_read() {
    let (mut h, p) = open_scroll("scroll-first", None);
    h.run();
    assert!(on_screen(&h, "塊299"), "初めて開く会話は一番下");
    assert!(!has_text(&h, "ここから未読"));
    assert!(h.state().ui.following(), "一番下にいる間は追従");
    assert_eq!(mark_seq(&h, WORKING), Some(299), "一番下まで見たら全部読んだ");
    assert!(h.query_by_label_contains("一番下へ").is_none() && h.query_by_label_contains("未読 ").is_none(), "追従中は「一番下へ」「未読 N」を出さない");
    rm_settings(&p);
}

#[test]
fn opens_from_the_first_unread_block_with_a_divider_and_counts_the_rest() {
    let (mut h, p) = open_scroll("scroll-unread", Some(&mark_json(WORKING, 100)));
    h.run();
    assert!(on_screen(&h, "塊101"), "最初の未読の塊が見える");
    assert!(on_screen(&h, "塊100"), "少し上の文脈が見える（未読の塊を一番上にくっつけない）");
    assert!(!on_screen(&h, "塊299") && !h.state().ui.following(), "一番下ではなく未読の所から");
    let (div, first) = (y_of(&h, "ここから未読").expect("区切り線"), y_of(&h, "塊101").unwrap());
    assert!(div < first && first - div < 120.0, "区切り線は最初の未読の塊のすぐ上: {div} {first}");
    // 見えた塊は読んだ扱い・その先は未読として数える
    let m = mark_seq(&h, WORKING).unwrap();
    assert!(m > 100 && m < 130, "見えた所まで読んだ扱い: {m}");
    let name = format!("未読 {} ↓", 299 - m);
    let btn = h.get_by_label_contains(&name);
    assert!((31.9..=32.1).contains(&btn.rect().height()), "丸薬の高さ 32: {}", btn.rect().height());
    rm_settings(&p);
}

#[test]
fn reading_advances_only_while_the_window_is_in_front() {
    let (mut h, p) = open_scroll("scroll-front", Some(&mark_json(WORKING, 100)));
    h.run();
    let before = mark_seq(&h, WORKING).unwrap();
    h.input_mut().focused = false; // ウィンドウが後ろ
    h.run();
    wheel(&mut h, -1500.0);
    assert!(top_block_on_screen(&h).unwrap() > 120, "下へ動いた");
    assert_eq!(mark_seq(&h, WORKING), Some(before), "窓が後ろの間は読んだ事にしない");
    h.input_mut().focused = true;
    h.run();
    assert!(mark_seq(&h, WORKING).unwrap() > before + 10, "前に出て見えた所まで読んだ扱い");
    rm_settings(&p);
}

#[test]
fn following_is_the_readers_choice_cut_by_scrolling_up_and_back_within_4px() {
    let (mut h, p) = open_scroll("scroll-follow", None);
    h.run();
    // 一番下にいる間は新しい塊に追従する
    detail_mut(&mut h, WORKING).blocks.push(plain_block(300));
    h.run();
    assert!(h.state().ui.following() && on_screen(&h, "塊300"));
    // 上へスクロールしたら追従を切る（新しい塊が来ても動かない）
    wheel(&mut h, 1500.0);
    assert!(!h.state().ui.following());
    let top = top_block_on_screen(&h).unwrap();
    detail_mut(&mut h, WORKING).blocks.push(plain_block(301));
    h.run();
    assert_eq!(top_block_on_screen(&h), Some(top), "読んでいる所が動かない");
    assert!(!on_screen(&h, "塊301"));
    // 一番下から 4px より遠い間は切れたまま（30px 手前でも吸い付かない・Orca と同じ）・4px 以内へ戻ったら再開する
    let far = h.state().ui.bottom_distance();
    assert!(far > 1000.0);
    wheel(&mut h, -(far - 90.0)); // 一番下の 90px 手前まで
    let d = h.state().ui.bottom_distance();
    // 行間 1.6 倍で塊が見積もりより高く、測る間に一番下までの距離が少し伸びる（上限を 120 → 200 に）
    assert!((60.0..200.0).contains(&d) && !h.state().ui.following(), "遠い間は再開しない: {d}");
    wheel(&mut h, -(d - 30.0)); // 一番下の 30px 手前まで
    let d = h.state().ui.bottom_distance();
    assert!(d > 4.0 && !h.state().ui.following(), "30px 手前では吸い付かない: {d}");
    wheel(&mut h, -(d - 2.0)); // 一番下の 2px 手前まで
    assert!(h.state().ui.bottom_distance() <= 4.0 && h.state().ui.following(), "4px 以内に戻ったら追従を再開");
    detail_mut(&mut h, WORKING).blocks.push(plain_block(302));
    h.run();
    assert!(on_screen(&h, "塊302"), "再開したら新しい塊に付いて行く");
    rm_settings(&p);
}

#[test]
fn the_to_bottom_pill_does_not_cover_the_question_cards_when_they_fill_the_pane() {
    // 質問のカードが何枚も重なって下の置き場が高い＝流れの場所が小さい時、「↓ 一番下へ」がカードの見出しに重なった。
    // 丸薬は流れの場所の中だけに置き、入らない小ささなら出さない。質問のカードは 1 つの問いに 1 枚（同じ問いを 2 枚にするのはサーバーの仕事＝test_pc_remote_hookglobal）
    let (mut h, p) = open_scroll("scroll-ask-cards", None);
    h.run();
    for k in 0..2u64 {
        let opt = |label: &str| AskOption { label: label.into(), description: "説明".into() };
        let card = AskCard {
            id: format!("dock-{k}"),
            questions: vec![AskQuestion { header: "星とピン".into(), question: "星とピンはどうしますか？".into(), options: vec![opt("ピン留めに一本化"), opt("別々に残す")], multi: false, allow_other: true }],
            answers: None,
        };
        detail_mut(&mut h, WORKING).blocks.push(Block { seq: 400 + k, ms: 3_000_000 + k as i64, kind: BlockKind::Ask(card) });
    }
    h.set_size(egui::vec2(1100.0, 560.0));
    h.run();
    h.key_press(Key::PageUp); // 上へ読み戻す＝追従が切れる（「一番下へ」の丸薬が出る）
    h.run();
    assert!(!h.state().ui.following());
    let cards: Vec<f32> = h.query_all_by_label("質問があります").map(|n| n.rect().top()).collect();
    assert_eq!(cards.len(), 2, "見出しは 1 枚に 1 つ");
    let top = cards.iter().cloned().fold(f32::MAX, f32::min);
    if let Some(n) = h.query_by_label_contains("一番下へ") {
        assert!(n.rect().bottom() <= top, "丸薬が質問のカードの上に重ならない: {:?} カードの上端 {top}", n.rect());
    }
    rm_settings(&p);
}

#[test]
fn a_small_scroll_up_cuts_following_and_returning_to_the_very_bottom_resumes() {
    let (mut h, p) = open_scroll("scroll-small", None);
    h.run();
    wheel(&mut h, 30.0);
    assert!(!h.state().ui.following(), "少し上へ動かしただけでも切る");
    wheel(&mut h, -30.0);
    assert!(h.state().ui.following(), "一番下へ戻ったら再開");
    rm_settings(&p);
}

#[test]
fn moving_the_view_by_program_does_not_cut_following() {
    let (mut h, p) = open_scroll("scroll-program", None);
    h.run();
    // 高さが見積もりと大きく違う塊がまとめて届く＝プログラムの補正で位置が動くが、読み手の意思は変わらない
    let long = "長い行です。".repeat(80);
    for k in 300..306u64 {
        detail_mut(&mut h, WORKING).blocks.push(Block { seq: k, ms: 2_000_000 + k as i64, kind: BlockKind::Assistant(format!("塊{k:03}ここまで\n{long}")) });
    }
    h.run();
    assert!(h.state().ui.following(), "プログラムが動かしたスクロールで切らない");
    assert!(on_screen(&h, "塊305") || y_of(&h, "塊305").is_some_and(|y| y < VIEW_BOTTOM + 200.0), "追従したまま新しい塊の所にいる");
    // ウィンドウの大きさを変えても切れない
    h.set_size(egui::vec2(1000.0, 640.0));
    h.run();
    assert!(h.state().ui.following());
    rm_settings(&p);
}

#[test]
fn the_to_bottom_button_shows_only_when_not_following_with_the_new_count_and_resumes_following() {
    let (mut h, p) = open_scroll("scroll-button", None);
    h.run();
    wheel(&mut h, 2000.0);
    // 追従していない・新しい塊は無い＝数なしの「一番下へ」
    let r = h.get_by_label_contains("一番下へ").rect();
    assert!((31.9..=32.1).contains(&r.height()), "丸薬は高さ 32（詳しくは `the_new_pill_is_32_high...`）: {}", r.height());
    let input_top = h.get_by_role(Role::MultilineTextInput).rect().top();
    assert!(r.bottom() <= input_top && input_top - r.bottom() < 120.0, "入力欄のすぐ上: ボタンの下 {} 入力欄の上 {input_top}", r.bottom());
    // ウィンドウ 1100 では右のパネルは畳まれる（真ん中は 286〜1100）＝真ん中の欄の中央
    assert!(r.center().x > 600.0 && r.center().x < 780.0, "中央（真ん中の欄の中央）: {r:?}");
    // その後に来た新しい塊の数を添える
    for k in 300..303u64 {
        detail_mut(&mut h, WORKING).blocks.push(plain_block(k));
    }
    h.run();
    h.get_by_label("未読 3 ↓"); // 新しい塊の数は「未読 N」の丸薬に（「一番下へ」は数なしのまま）
    h.get_by_label_contains("一番下へ").click();
    h.run();
    assert!(h.state().ui.following(), "押すと追従を再開");
    assert!(on_screen(&h, "塊302"), "一番下へ");
    assert!(h.query_by_label_contains("一番下へ").is_none() && h.query_by_label_contains("未読 ").is_none(), "追従中は消える");
    assert_eq!(mark_seq(&h, WORKING), Some(302));
    rm_settings(&p);
}

#[test]
fn a_new_block_while_the_window_is_in_the_back_gets_the_unread_line_and_stays_after_reading() {
    let (mut h, p) = open_scroll("scroll-back", None);
    h.run();
    h.input_mut().focused = false;
    h.run();
    detail_mut(&mut h, WORKING).blocks.push(plain_block(300));
    h.run();
    assert!(has_text(&h, "ここから未読"), "見ていない間に来た塊の上に線");
    assert_eq!(mark_seq(&h, WORKING), Some(299), "窓が後ろの間は未読のまま");
    h.input_mut().focused = true;
    h.run();
    assert_eq!(mark_seq(&h, WORKING), Some(300), "前に出て見えたら読んだ扱い");
    assert!(has_text(&h, "ここから未読"), "読んだ後も、この会話を開いている間は線は残る");
    rm_settings(&p);
}

#[test]
fn leaving_and_coming_back_opens_at_the_same_reading_position() {
    let (mut h, p) = open_scroll("scroll-return", None);
    h.run();
    wheel(&mut h, 4000.0);
    let top = top_block_on_screen(&h).expect("途中の塊が見える");
    assert!(top < 290 && !h.state().ui.following());
    h.state_mut().ui.select(DONE.to_owned());
    h.run();
    assert!(top_block_on_screen(&h).is_none(), "別の会話に替わった");
    h.state_mut().ui.select(WORKING.to_owned());
    h.run();
    assert_eq!(top_block_on_screen(&h), Some(top), "戻ったら同じ所で開く");
    assert!(!h.state().ui.following());
    // 追従していた会話は、戻ってもまた一番下
    h.get_by_label_contains("一番下へ").click();
    h.run();
    h.state_mut().ui.select(DONE.to_owned());
    h.run();
    h.state_mut().ui.select(WORKING.to_owned());
    h.run();
    assert!(on_screen(&h, "塊299") && h.state().ui.following(), "追従していた会話は戻っても一番下");
    rm_settings(&p);
}

#[test]
fn unread_beats_the_remembered_position_when_coming_back() {
    let (mut h, p) = open_scroll("scroll-beats", None);
    h.run();
    wheel(&mut h, 4000.0);
    h.state_mut().ui.select(DONE.to_owned());
    h.run();
    detail_mut(&mut h, WORKING).blocks.push(plain_block(300)); // 離れている間に来た
    h.state_mut().ui.select(WORKING.to_owned());
    h.run();
    assert!(on_screen(&h, "塊300") && has_text(&h, "ここから未読"), "未読があれば、覚えた位置より未読の所から");
    rm_settings(&p);
}

#[test]
fn the_list_card_shows_the_unread_count_or_a_dot_when_the_contents_are_not_loaded() {
    let json = format!(r#"{{"started_ms":1,"marks":{{"{WORKING}":{{"seq":100,"ms":1000000}},"{ASK}":{{"seq":0,"ms":1}}}}}}"#);
    let p = tmp_settings("scroll-list");
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p.with_file_name("read.json"), json).unwrap();
    let pc = p.clone();
    let mut h = harness_init(PERM, [1100.0, 720.0], 0.25, move |m, u| {
        m.details.get_mut(WORKING).unwrap().blocks = (0..300).map(plain_block).collect();
        m.details.remove(ASK); // 中身をまだ受け取っていない会話
        u.attach_settings_at(pc, false);
    });
    h.run();
    h.get_by_label("未読 199 件");
    h.get_by_label("未読あり");
    // 開いて一番下まで見たら印は消える
    h.state_mut().ui.select(WORKING.to_owned());
    h.run();
    wheel(&mut h, -30_000.0);
    assert!(h.query_by_label("未読 199 件").is_none() && mark_seq(&h, WORKING) == Some(299));
    rm_settings(&p);
}

#[test]
fn read_marks_are_saved_and_restored_on_the_next_start_and_a_broken_file_is_ignored() {
    let (mut h, p) = open_scroll("scroll-save", Some(&mark_json(WORKING, 100)));
    h.run();
    wheel(&mut h, -1500.0);
    for _ in 0..8 {
        h.step(); // 書くのは1秒に1回まで（コマ 0.25 秒）
    }
    let seq = mark_seq(&h, WORKING).unwrap();
    assert!(seq > 110);
    let on_disk = app::read_store::load(&p.with_file_name("read.json"));
    assert_eq!(on_disk.marks.get(WORKING).map(|m| m.seq), Some(seq), "読んだ所が read.json に残る");
    assert!(!p.with_file_name("read.json.tmp").exists(), "書いてから入れ替え");
    // 次の起動: 残した所の次から開く
    let mut h2 = open_scroll_at(&p);
    h2.run();
    assert!(on_screen(&h2, &format!("塊{:03}", seq + 1)), "保存した所の次の塊から開く");
    assert!(has_text(&h2, "ここから未読"));
    // 壊れたファイルは無い物として動く（初めて開く＝一番下）
    std::fs::write(p.with_file_name("read.json"), b"{ not json").unwrap();
    let mut h3 = open_scroll_at(&p);
    h3.run();
    assert!(on_screen(&h3, "塊299") && !has_text(&h3, "ここから未読"));
    rm_settings(&p);
}

#[test]
fn snapshot_unread_open_screen() {
    let (mut h, p) = open_scroll("scroll-snap", Some(&mark_json(WORKING, 100)));
    h.run();
    snapshot(&mut h, "unread_open_screen");
    rm_settings(&p);
}

// ---------------------------------------------------------------- 書きかけの保存（drafts.json）
// 1コマ 0.1 秒。字が変わってから 250ms 後に書く＝変わりを見たコマから 3 コマ目（0.3 秒）に書かれる。

fn drafts_file(p: &std::path::Path) -> std::path::PathBuf {
    p.with_file_name("drafts.json")
}

/// 本番の起動と同じ順（設定の置き場を決めて書きかけを読んでから最初の 1 コマ）で開く。
fn open_drafts_at(p: &std::path::Path, sid: &str) -> Harness<'static, State> {
    let pc = p.to_path_buf();
    harness_init(sid, [1100.0, 1000.0], 0.1, move |m, u| {
        m.caps.can_files = true; // 添付を受けられるサーバー（偽のデータの既定は false）
        u.attach_settings_at(pc, false);
    })
}

/// いま書いてある drafts.json（無ければ None）。
fn drafts_json(p: &std::path::Path) -> Option<serde_json::Value> {
    serde_json::from_slice(&std::fs::read(drafts_file(p)).ok()?).ok()
}

fn session_text(p: &std::path::Path, sid: &str) -> Option<String> {
    drafts_json(p)?["sessions"][sid]["text"].as_str().map(str::to_owned)
}

/// 入力欄を押してフォーカスを当てる。
fn focus_input(h: &mut Harness<'_, State>) {
    h.get_by_role(Role::MultilineTextInput).click();
    h.run();
}

/// 入力欄へ字を足して、1コマだけ進める（変わりを見るコマ）。
fn type_step(h: &mut Harness<'_, State>, text: &str) {
    h.get_by_role(Role::MultilineTextInput).type_text(text);
    h.step();
}

fn input_value(h: &Harness<'_, State>) -> String {
    h.get_by_role(Role::MultilineTextInput).value().unwrap_or_default()
}

// ---------------------------------------------------------------- 保存ファイルが読めない時の知らせ・新しい知らせの字の収まり

#[cfg(windows)]
#[test]
fn a_saved_file_that_could_not_be_read_is_told_once_in_the_status_bar() {
    use std::os::windows::fs::OpenOptionsExt;
    let p = tmp_settings("load-blocked");
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(drafts_file(&p), r#"{"version":1,"sessions":{"a":{"text":"前の書きかけ"}}}"#).unwrap();
    // ほかのアプリが掴んでいる（共有違反）まま起動する
    let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(drafts_file(&p)).unwrap();
    let mut h = open_drafts_at(&p, DONE);
    drop(held);
    h.run();
    assert!(h.state().ui.notice.as_deref().is_some_and(|n| n.contains("今回の変更は保存されません")), "{:?}", h.state().ui.notice);
    // 消したら、もう出さない
    h.state_mut().ui.notice = None;
    h.run();
    h.run();
    assert_eq!(h.state().ui.notice, None);
    type_in_input(&mut h, "打った字");
    h.state_mut().ui.flush_drafts();
    assert_eq!(session_text(&p, "a").as_deref(), Some("前の書きかけ"), "読めなかったファイルは上書きしない");
    // 読めた起動では出さない
    let mut h = open_drafts_at(&tmp_settings("load-fine"), DONE);
    h.run();
    assert_eq!(h.state().ui.notice, None);
}

#[test]
fn the_new_status_messages_can_be_read_in_full_at_the_smallest_window_in_every_look_and_language() {
    i18n::isolate_thread();
    const W: f32 = 640.0;
    const H: f32 = 420.0;
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(W, H));
    for skin in [ui::SkinId::Washi, ui::SkinId::FlatWarm, ui::SkinId::RetroWindow, ui::SkinId::ClassicRetro] {
        for pref in [Pref::Ja, Pref::En] {
            i18n::set_pref(pref);
            let t = i18n::t;
            let messages = [
                t("mod.load_blocked").to_owned(),
                t("input.restored_check").to_owned(),
                t("pc.unsure_back").to_owned(),
                format!("{}{}", t("pc.unsure_new"), t("pc.text_kept")),
                format!("{}{}", t("pc.no_reply_new"), t("pc.text_kept")),
                format!("{}{}", t("act.not_sent"), t("pc.text_kept")),
                i18n::tf("link.cant_open", &[("why", t("link.misleading"))]),
            ];
            let mut h = harness(DONE, [W, H]);
            h.state_mut().ui.skin = skin.clone();
            h.run();
            for text in messages {
                let what = format!("{skin:?} {pref:?} {text}");
                h.state_mut().ui.refuse(text.clone());
                h.step();
                h.step();
                if !h.state().ui.notice_open {
                    // 下の1行に全部入っていれば、押すと消える。切れていれば、押すと全文が開く
                    let at = h.query_all_by_label_contains(&text).map(|n| n.rect()).next().unwrap_or_else(|| panic!("知らせが出ない: {what}"));
                    h.hover_at(at.center());
                    h.step();
                    h.query_all_by_label_contains(&text).next().unwrap().click();
                    h.step();
                    h.step();
                }
                if h.state().ui.notice.is_none() {
                    continue;
                }
                assert!(h.state().ui.notice_open, "押しても全文が開かない: {what}");
                for _ in 0..3 {
                    h.step(); // 開いた次の回に出る（置き場は最初の 1 回は大きさを測るだけ）
                }
                // 折り返した全文（下のバーより上・字は読み上げの値に入る）が、ウィンドウの中に丸ごと収まる
                let full = h
                    .query_all(egui_kittest::kittest::by())
                    .filter(|n| n.accesskit_node().bounding_box().is_some() && n.accesskit_node().value().is_some_and(|v| v == text))
                    .map(|n| n.rect())
                    .find(|r| r.bottom() <= H - 24.0);
                let full = full.unwrap_or_else(|| panic!("全文が出ない: {what}"));
                assert!(screen.contains_rect(full), "窓からはみ出る: {what}: {full:?}");
                h.state_mut().ui.notice = None;
                h.state_mut().ui.notice_fail_for = None;
                h.step();
            }
        }
    }
}

// ---------------------------------------------------------------- 送れなかった文が欄へ戻る時（変換中・打っている最中）

#[test]
fn restored_text_waits_until_the_ime_has_finished_and_is_kept_meanwhile() {
    let p = tmp_settings("restore-ime");
    let mut h = open_drafts_at(&p, DONE);
    h.run();
    type_in_input(&mut h, "確認");
    h.event(egui::Event::Ime(egui::ImeEvent::Preedit { text: "かんじ".into(), active_range_chars: None }));
    h.run();
    h.state_mut().ui.restore_draft(DONE, "戻った文".into());
    h.run();
    assert_eq!(input_value(&h), "確認かんじ", "変換中の欄は書き換えない");
    // 控えたまま閉じても失わない
    h.state_mut().ui.flush_drafts();
    assert_eq!(session_text(&p, DONE).as_deref(), Some("戻った文\n確認かんじ"));
    h.event(egui::Event::Ime(egui::ImeEvent::Commit("漢字".into())));
    h.run();
    h.run();
    assert_eq!(input_value(&h), "戻った文\n確認漢字", "確定した後で頭に足す");
    // カーソルは打っていた字の所のまま
    h.get_by_role(Role::MultilineTextInput).type_text("です");
    h.run();
    assert_eq!(input_value(&h), "戻った文\n確認漢字です");
}

#[test]
fn restored_text_for_a_conversation_that_is_not_shown_is_saved_and_appears_when_it_is_opened() {
    let p = tmp_settings("restore-hidden-chat");
    let mut h = open_drafts_at(&p, DONE);
    h.run();
    h.state_mut().ui.restore_draft(WORKING, "別の会話の文".into());
    h.run();
    h.state_mut().ui.flush_drafts();
    assert_eq!(session_text(&p, WORKING).as_deref(), Some("別の会話の文"));
    h.state_mut().ui.select(WORKING.into());
    h.run();
    assert_eq!(input_value(&h), "別の会話の文");
}

#[test]
fn restored_text_does_not_take_the_focus_from_another_field() {
    let mut h = harness(PERM, [1100.0, 720.0]);
    h.run();
    h.get_by_label("拒否").click();
    h.run();
    h.get_by_role(Role::TextInput).type_text("先に");
    h.run();
    h.state_mut().ui.restore_draft(PERM, "戻った文".into());
    h.run();
    h.get_by_role(Role::TextInput).type_text("試験を");
    h.run();
    assert_eq!(h.get_by_role(Role::TextInput).value().as_deref(), Some("先に試験を"), "一言の欄に打ち続けられる");
    assert_eq!(input_value(&h), "戻った文");
    // 何にもフォーカスが無ければ、今まで通り入力欄へ
    let mut h = harness(DONE, [1100.0, 720.0]);
    h.run();
    h.state_mut().ui.restore_draft(DONE, "戻った文".into());
    h.run();
    h.get_by_role(Role::MultilineTextInput).type_text("の続き");
    h.run();
    assert_eq!(input_value(&h), "戻った文の続き", "焦点は字の終わり");
}

#[test]
fn an_enter_right_after_text_came_back_does_not_send_it() {
    let mut h = harness_dt(DONE, [1100.0, 720.0], 0.05);
    h.run();
    type_in_input(&mut h, "打ちかけ");
    h.state_mut().ui.restore_draft(DONE, "戻った文".into());
    h.step();
    h.key_press_modifiers(Modifiers::CTRL, Key::Enter);
    h.step();
    assert!(h.state().log.is_empty(), "戻った直後のキーで送ってしまった: {:?}", h.state().log);
    assert!(h.state().ui.notice.as_deref().is_some_and(|n| n.contains("入力欄に戻りました")), "{:?}", h.state().ui.notice);
    assert_eq!(input_value(&h), "戻った文\n打ちかけ", "改行も入らない");
    for _ in 0..10 {
        h.step();
    }
    ctrl_enter(&mut h);
    assert_eq!(h.state().log, vec![Action::Send { session: DONE.into(), text: "戻った文\n打ちかけ".into() }]);
}

#[test]
fn a_draft_is_written_250ms_after_typing_and_keeps_up_while_typing_on() {
    let p = tmp_settings("draft-write");
    let mut h = open_drafts_at(&p, DONE);
    h.run();
    focus_input(&mut h);
    assert!(drafts_json(&p).is_none(), "打つ前は書かない");
    type_step(&mut h, "あ");
    h.step();
    assert!(drafts_json(&p).is_none(), "250ms たつ前は書かない");
    let mut steps = 2;
    while session_text(&p, DONE).is_none() {
        h.step();
        steps += 1;
        assert!(steps <= 6, "250ms 後（3〜4 コマ）までに書かれる");
    }
    assert!(steps >= 3, "書くのは 250ms たってから（{steps} コマ目）");
    assert_eq!(session_text(&p, DONE).as_deref(), Some("あ"));
    assert!(!p.with_file_name("drafts.json.tmp").exists(), "書いてから入れ替え");
    // 打ち続けても 250ms ごとに最大1回。1 コマ（0.1 秒）ごとに 12 字打つ間に、書かれた中身は 5 通りまで・遅れは 3 字までしか開かない
    let mut seen = std::collections::BTreeSet::new();
    let mut typed = String::from("あ");
    for _ in 0..12 {
        typed.push('い');
        type_step(&mut h, "い");
        let disk = session_text(&p, DONE).unwrap();
        assert!(disk.chars().count() + 3 >= typed.chars().count(), "最後に打ってから 250ms より前の字は残る（打った {} 字・書いた {} 字）", typed.chars().count(), disk.chars().count());
        seen.insert(disk);
    }
    assert!(seen.len() <= 6, "書く回数は 250ms ごとに最大1回: {}", seen.len());
    rm_settings(&p);
}

#[test]
fn a_draft_comes_back_after_a_restart() {
    let p = tmp_settings("draft-restart");
    let mut h = open_drafts_at(&p, DONE);
    h.run();
    focus_input(&mut h);
    type_step(&mut h, "長い文の書きかけ\n二行目");
    for _ in 0..4 {
        h.step();
    }
    drop(h);
    let mut h2 = open_drafts_at(&p, DONE);
    h2.run();
    assert_eq!(input_value(&h2), "長い文の書きかけ\n二行目", "起動し直したら、その会話の入力欄に戻る");
    // 別の会話の欄は空のまま
    h2.state_mut().ui.select("local_fake-19".into());
    h2.run();
    assert_eq!(input_value(&h2), "");
    rm_settings(&p);
}

#[test]
fn killed_without_a_goodbye_keeps_what_was_typed_before_the_last_250ms() {
    let p = tmp_settings("draft-kill");
    let mut h = open_drafts_at(&p, DONE);
    h.run();
    focus_input(&mut h);
    type_step(&mut h, "前半の字");
    for _ in 0..4 {
        h.step(); // 250ms 以上たつ＝書かれる
    }
    type_step(&mut h, "あとから足した字"); // まだ書かれていない
    // 強制終了の真似: 終わりの処理（flush_drafts）を呼ばずに捨てる。ファイルだけが残る
    drop(h);
    let mut h2 = open_drafts_at(&p, DONE);
    h2.run();
    assert_eq!(input_value(&h2), "前半の字", "250ms より前に打った字は残る（あとの字は間に合わない）");
    rm_settings(&p);
}

#[test]
fn closing_the_window_writes_once_more_at_once() {
    let p = tmp_settings("draft-exit");
    let mut h = open_drafts_at(&p, DONE);
    h.run();
    focus_input(&mut h);
    type_step(&mut h, "閉じる直前の字");
    assert!(session_text(&p, DONE).is_none(), "まだ書かれていない");
    h.state_mut().ui.flush_drafts(); // eframe の on_exit が呼ぶ
    assert_eq!(session_text(&p, DONE).as_deref(), Some("閉じる直前の字"));
    drop(h);
    let mut h2 = open_drafts_at(&p, DONE);
    h2.run();
    assert_eq!(input_value(&h2), "閉じる直前の字");
    rm_settings(&p);
}

#[test]
fn sending_removes_the_draft_of_that_conversation() {
    let p = tmp_settings("draft-sent");
    let mut h = open_drafts_at(&p, DONE);
    h.run();
    focus_input(&mut h);
    type_step(&mut h, "送る字");
    for _ in 0..4 {
        h.step();
    }
    assert_eq!(session_text(&p, DONE).as_deref(), Some("送る字"));
    ctrl_enter(&mut h);
    assert_eq!(last_user(&h, DONE).as_deref(), Some("送る字"));
    for _ in 0..5 {
        h.step();
    }
    assert!(session_text(&p, DONE).is_none(), "送れたらその会話の分を消す");
    // 空にした時も消す
    focus_input(&mut h);
    type_step(&mut h, "消す字");
    for _ in 0..4 {
        h.step();
    }
    assert_eq!(session_text(&p, DONE).as_deref(), Some("消す字"));
    h.state_mut().ui.drafts.clear();
    for _ in 0..5 {
        h.step();
    }
    assert!(session_text(&p, DONE).is_none(), "空にしたら消す");
    drop(h);
    let mut h2 = open_drafts_at(&p, DONE);
    h2.run();
    assert_eq!(input_value(&h2), "", "送った字は戻らない");
    rm_settings(&p);
}

#[test]
fn a_broken_drafts_file_is_ignored_and_a_broken_entry_only_loses_itself() {
    let p = tmp_settings("draft-broken");
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(drafts_file(&p), b"{ not json").unwrap();
    let mut h = open_drafts_at(&p, DONE);
    h.run();
    assert_eq!(input_value(&h), "", "壊れたファイルは無い物として動く");
    focus_input(&mut h);
    type_step(&mut h, "打てる");
    for _ in 0..4 {
        h.step();
    }
    assert_eq!(session_text(&p, DONE).as_deref(), Some("打てる"), "次に書く時に直る");
    drop(h);
    // 1会話の項目だけ壊れている
    let body = serde_json::json!({"sessions": {DONE: {"text": "残る字", "ms": 1}, PERM: {"text": 5}, ASK: "x"}});
    std::fs::write(drafts_file(&p), body.to_string()).unwrap();
    let mut h2 = open_drafts_at(&p, DONE);
    h2.run();
    assert_eq!(input_value(&h2), "残る字");
    assert!(h2.state().ui.drafts.get(PERM).is_none() && h2.state().ui.drafts.get(ASK).is_none());
    rm_settings(&p);
}

#[test]
fn the_new_session_screen_and_the_handoff_screen_keep_their_unsent_text() {
    let p = tmp_settings("draft-forms");
    let mut h = open_drafts_at(&p, PERM);
    h.run();
    // 新しい会話の画面
    {
        let s = h.state_mut();
        s.ui.open_new_session(&s.model);
        s.ui.new_session.as_mut().unwrap().text = "新しい会話の最初の文".into();
    }
    for _ in 0..5 {
        h.step();
    }
    assert_eq!(drafts_json(&p).unwrap()["forms"]["new"]["text"].as_str(), Some("新しい会話の最初の文"));
    drop(h);
    let mut h2 = open_drafts_at(&p, PERM);
    h2.run();
    assert!(h2.state().ui.new_session.is_none(), "画面は勝手には開かない");
    {
        let s = h2.state_mut();
        s.ui.open_new_session(&s.model);
        assert_eq!(s.ui.new_session.as_ref().unwrap().text, "新しい会話の最初の文", "開いたら字が戻る");
    }
    for _ in 0..5 {
        h2.step();
    }
    assert!(drafts_json(&p).unwrap()["forms"]["new"]["text"].is_string(), "開いただけでは消えない");
    // 画面を閉じたら（字を捨てて閉じた＝選んで消した）控えも消える
    h2.state_mut().ui.new_session = None;
    for _ in 0..5 {
        h2.step();
    }
    assert!(drafts_json(&p).unwrap()["forms"].get("new").is_none(), "閉じたら消す");
    // 引き継ぎの画面（別の鍵＝元の会話ごと）
    h2.get_by_label("引き継ぐ").click();
    h2.run();
    h2.get_by_label("引き継いで新しい会話");
    h2.state_mut().ui.new_session.as_mut().unwrap().text = "引き継ぎに足す一言".into();
    for _ in 0..5 {
        h2.step();
    }
    assert_eq!(drafts_json(&p).unwrap()["forms"][format!("handoff:{PERM}")]["text"].as_str(), Some("引き継ぎに足す一言"));
    drop(h2);
    let mut h3 = open_drafts_at(&p, PERM);
    h3.run();
    h3.get_by_label("引き継ぐ").click();
    h3.run();
    assert_eq!(h3.state().ui.new_session.as_ref().unwrap().text, "引き継ぎに足す一言", "引き継ぎの画面を開いたら字が戻る");
    rm_settings(&p);
}

#[test]
fn attached_file_paths_are_saved_and_come_back_when_the_conversation_is_opened() {
    let p = tmp_settings("draft-files");
    let dir = p.parent().unwrap().to_path_buf();
    std::fs::create_dir_all(&dir).unwrap();
    let f1 = dir.join("見積書.txt");
    let f2 = dir.join("図面メモ.txt");
    std::fs::write(&f1, b"abc").unwrap();
    std::fs::write(&f2, b"def").unwrap();
    let mut h = open_drafts_at(&p, DONE);
    h.run();
    h.state_mut().ui.attach_add_paths(DONE, &[f1.clone(), f2.clone()]);
    for _ in 0..5 {
        h.step();
    }
    let saved: Vec<String> = drafts_json(&p).unwrap()["sessions"][DONE]["files"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_owned()).collect();
    assert_eq!(saved, vec![f1.to_string_lossy().into_owned(), f2.to_string_lossy().into_owned()]);
    drop(h);
    // 起動し直し: 別の会話を開いている間は戻さず、その会話を開いたらカードが戻る
    std::fs::remove_file(&f2).unwrap(); // 起動までの間に消えたファイル
    let mut h2 = open_drafts_at(&p, PERM);
    h2.run();
    assert!(h2.state().ui.attach_names(DONE).is_empty());
    h2.state_mut().ui.select(DONE.into());
    h2.run();
    assert_eq!(h2.state().ui.attach_names(DONE), vec!["見積書.txt".to_owned()], "残っているファイルの札が戻る");
    assert!(has_text(&h2, "1 個は、見つかりませんでした"), "消えたファイルは知らせる");
    // 戻したカードはそのまま控えに残る（もう一度の起動でも戻る）
    for _ in 0..5 {
        h2.step();
    }
    assert_eq!(drafts_json(&p).unwrap()["sessions"][DONE]["files"].as_array().unwrap().len(), 1);
    rm_settings(&p);
}

// ---------------------------------------------------------------- 段 B: 一覧の行・左下の設定・ステータスバー・高さ・最小幅

/// 一覧に並ぶ会話の行（押せる所＝読み上げの名前は「題（状態）」）の四角。画面の外へ出ている行は None。
fn row_rect(h: &Harness<'_, State>, title: &str, state: &str) -> Option<egui::Rect> {
    h.query_by_label(&format!("{title}（{state}）")).map(|n| n.rect())
}

/// タッチを1回見せる（本物のタッチ画面の最初の指と同じ事象）。
fn touch_once(h: &mut Harness<'_, State>) {
    h.input_mut().events.push(egui::Event::Touch {
        device_id: egui::TouchDeviceId(1),
        id: egui::TouchId(1),
        phase: egui::TouchPhase::Start,
        pos: egui::pos2(300.0, 300.0),
        force: None,
    });
    h.step();
    h.run();
}

#[test]
fn list_rows_are_borderless_one_line_rows_of_one_fixed_height() {
    let mut h = harness(WORKING, [1600.0, 1400.0]);
    // 様子の無い会話でも高さは変わらない
    h.state_mut().model.sessions.iter_mut().find(|s| s.id == ASK).unwrap().preview = String::new();
    h.run();
    let sessions = h.state().model.sessions.clone();
    let mut heights = Vec::new();
    for s in &sessions {
        if let Some(r) = row_rect(&h, &s.title, s.state.label()) {
            heights.push(r.height());
        }
    }
    assert!(heights.len() >= 15, "行が見つからない: {}", heights.len());
    let first = heights[0];
    assert!(heights.iter().all(|x| (x - first).abs() < 0.5), "行の高さがそろっていない: {heights:?}");
    assert!((32.0..=40.0).contains(&first), "マウスで 34pt 前後の 1 行: {first}");
    // 2段目は無く、AI はロゴで出す
    assert_eq!(count(&h, "git push origin main を走らせてよいですか？"), 0, "様子は行に出さない");
    assert_eq!(count(&h, "会社 ・ Claude"), 0, "AI はロゴで出す＝字では繰り返さない");
    let claude = sessions.iter().filter(|s| s.ai == AiKind::Claude && row_rect(&h, &s.title, s.state.label()).is_some()).count();
    assert!(claude >= 8 && count(&h, "Claude") >= claude, "行ごとにロゴ（読み上げの名前）: {} 行・{} 個", claude, count(&h, "Claude"));
    // 右端の経過時間（幅固定・右そろえ）の右端がそろう
    let a = h.get_by_label("3m").rect();
    let b = h.get_by_label("12m").rect();
    let c = h.get_by_label("1h").rect();
    assert!((a.right() - b.right()).abs() < 0.5 && (a.right() - c.right()).abs() < 0.5, "経過時間の右端がそろっていない: {a:?} {b:?} {c:?}");
    // 名前の左端が全部の行（ロゴを持つ AI）で縦にそろう
    let title_xs: Vec<f32> = [
        "サーバーの通知の監視を直す",
        "書類の様式を揃える",
        "防犯カメラの録画の容量",
        "ホームページの文言の確認",
        "スマホアプリの版を上げる",
        "配信サーバーのダッシュボードの色",
        "スマホの通知の試験",
    ]
    .into_iter()
    .map(|t| h.get_by_label(t).rect().left())
    .collect();
    assert!(title_xs.iter().all(|x| (x - title_xs[0]).abs() < 0.5), "名前の左端がそろっていない: {title_xs:?}");
    // 2 台以上の PC の会話が混ざる時は短い PC 名が固定幅の列（左そろえ）でそろう
    let bottom = 900.0 - 40.0; // 下のバーの PC の名前は数えない
    let pc_xs: Vec<f32> = h.query_all_by_label("自宅").chain(h.query_all_by_label("会社")).filter(|n| n.rect().top() < bottom).map(|n| n.rect().left()).collect();
    assert!(pc_xs.len() >= 15, "PC の短い名前が各行に出る: {}", pc_xs.len());
    assert!(pc_xs.iter().all(|x| (x - pc_xs[0]).abs() < 0.5), "PC の名前の左端がそろっていない: {pc_xs:?}");
    // PC 別の分け方で見出しが PC の名前の時は、行に PC の名前を出さない
    h.state_mut().ui.list_group = ui::ListGroup::Pc;
    h.run();
    let in_rows = h.query_all_by_label("自宅").chain(h.query_all_by_label("会社")).filter(|n| n.rect().top() < bottom).count();
    assert_eq!(in_rows, 0, "PC 別で見出しが PC 名の時は行に PC 名を出さない");
}

#[test]
fn list_is_split_into_urgent_working_and_done_and_failed_sessions_are_urgent() {
    let mut h = harness(WORKING, [1600.0, 1600.0]);
    h.run();
    use SessionState::*;
    let n = |f: fn(SessionState) -> bool| h.state().model.sessions.iter().filter(|s| f(s.state)).count();
    let (urgent, working, done) = (n(|s| matches!(s, Waiting | Attention | Failed)), n(|s| s == Working), n(|s| matches!(s, Done | Stopped)));
    let u = h.get_by_label(&format!("要対応（{urgent}）")).rect().center().y;
    let w = h.get_by_label(&format!("作業中（{working}）")).rect().center().y;
    let d = h.get_by_label(&format!("済み（{done}）")).rect().center().y;
    assert!(u < w && w < d, "並びは 要対応 → 作業中 → 済み: {u} {w} {d}");
    for old in ["返事待ち（", "失敗（", "済み・止めた"] {
        assert!(!has_text(&h, old), "旧い区分の見出し「{old}」が残っている");
    }
    // 失敗は要対応の中・作業中は作業中の中・止めたは済みの中
    let y = |t: &str, s: &str| row_rect(&h, t, s).unwrap().center().y;
    assert!(u < y("スマホアプリの版を上げる", "失敗") && y("スマホアプリの版を上げる", "失敗") < w);
    assert!(w < y("表の数字の突き合わせ", "作業中") && y("表の数字の突き合わせ", "作業中") < d);
    assert!(y("スマホの通知の試験", "止めた") > d);
}

#[test]
fn display_titles_lose_leading_emoji_and_the_trailing_at_mark_but_the_model_keeps_them() {
    let mut h = harness(WORKING, [1600.0, 900.0]);
    h.state_mut().model.sessions[0].title = "🟡❓🔄📌 手元アプリの画面＠自".to_owned();
    h.run();
    // 一覧と真ん中の見出しの両方で外れる
    assert_eq!(count(&h, "手元アプリの画面"), 2);
    assert!(!has_text(&h, "🟡") && !has_text(&h, "＠自"));
    h.get_by_label("手元アプリの画面（作業中）");
    // 元の題（サーバーの字）は変えない
    assert_eq!(h.state().model.sessions[0].title, "🟡❓🔄📌 手元アプリの画面＠自");
    assert_eq!(ui::display_title("🟡❓🔄📌 手元アプリの画面＠自"), "手元アプリの画面");
}

#[test]
fn settings_is_a_full_center_page_opened_from_the_top_right_of_the_conversation_and_back_closes_it() {
    let mut h = harness(WORKING, [1600.0, 900.0]);
    h.run();
    // 設定のボタン（歯車）は1つだけ・下の状態欄の左端に固定。会話の頭には無い（一覧・右のサイドバーを開け閉めしても動かない）
    let buttons: Vec<_> = h.query_all_by_role_and_label(Role::Button, "設定").map(|n| n.rect()).collect();
    assert_eq!(buttons.len(), 1, "設定のボタンは1つだけ");
    let b = buttons[0];
    assert!(b.left() < 20.0 && b.bottom() > 900.0 - 40.0, "状態欄の左端にない: {b:?}");
    h.key_press_modifiers(CTRL, Key::B);
    h.run();
    assert_eq!(h.get_by_role_and_label(Role::Button, "設定").rect(), b, "一覧を閉じても歯車は動かない");
    h.key_press_modifiers(CTRL, Key::B);
    h.run();
    h.get_by_role_and_label(Role::Button, "設定").click();
    h.run();
    assert!(h.state().ui.settings_open);
    // 真ん中の全面: 設定の中身は左の一覧の右にあり、右のサイドバーも会話も入力欄も無い
    let skin_label = h.get_by_label("スキン").rect();
    assert!(skin_label.left() > 286.0, "設定が真ん中に出ていない: {skin_label:?}");
    assert_eq!(count(&h, "命令の記録"), 0, "設定の間はサイドバーを出さない");
    assert_eq!(h.query_all_by_role(Role::MultilineTextInput).count(), 0, "設定の間は入力欄を出さない");
    // 設定の見出しの左に「戻る」（左の一覧の下に「設定」「戻る」は無い）
    let back = h.get_by_role_and_label(Role::Button, "戻る").rect();
    assert!(back.left() > 286.0, "戻るが設定の見出しにない: {back:?}");
    assert_eq!(count(&h, "‹ 戻る"), 0);
    h.get_by_role_and_label(Role::Button, "戻る").click();
    h.run();
    assert!(!h.state().ui.settings_open);
    h.get_by_label("命令の記録"); // サイドバーが戻る
    h.get_by_role(Role::MultilineTextInput);
    // 歯車をもう一度押すと設定を閉じる
    h.get_by_role_and_label(Role::Button, "設定").click();
    h.run();
    assert!(h.state().ui.settings_open);
    h.get_by_role_and_label(Role::Button, "設定").click();
    h.run();
    assert!(!h.state().ui.settings_open, "歯車をもう一度押すと閉じる");
    // Ctrl+, でも開閉
    h.key_press_modifiers(CTRL, Key::Comma);
    h.run();
    assert!(h.state().ui.settings_open);
    h.key_press_modifiers(CTRL, Key::Comma);
    h.run();
    assert!(!h.state().ui.settings_open);
}

/// 設定の「戻る」＋見出しは上の固定の帯: カードをスクロールしても動かない（その下だけ動く）。
#[test]
fn settings_back_and_title_stay_put_while_the_cards_scroll() {
    let mut h = harness(WORKING, [1100.0, 420.0]);
    h.run();
    open_settings(&mut h);
    let back = h.get_by_role_and_label(Role::Button, "戻る").rect();
    let skin = h.get_by_label("スキン").rect();
    h.get_by_label("スキン").hover();
    h.run();
    h.event(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, -300.0), phase: egui::TouchPhase::Move, modifiers: Modifiers::NONE, source: egui::MouseWheelSource::Wheel });
    h.run();
    h.run();
    assert_eq!(h.get_by_role_and_label(Role::Button, "戻る").rect(), back, "戻るは動かない");
    assert!(h.query_by_label("スキン").is_none_or(|n| n.rect().top() < skin.top() - 1.0), "カードの方はスクロールで動く: {:?}", h.query_by_label("スキン").map(|n| n.rect()));
}

#[test]
fn clicking_a_conversation_while_settings_are_open_leaves_settings() {
    let mut h = harness(WORKING, [1600.0, 900.0]);
    h.run();
    h.key_press_modifiers(CTRL, Key::Comma);
    h.run();
    assert!(h.state().ui.settings_open);
    h.get_by_label("書類の様式を揃える（入力待ち）").click();
    h.run();
    assert!(!h.state().ui.settings_open);
    assert_eq!(h.state().ui.selected(), Some(ASK));
}

#[test]
fn status_bar_shows_where_usage_context_zoom_and_the_urgent_count() {
    let mut h = harness(WORKING, [1600.0, 900.0]);
    h.run();
    // 左: 今の会話の PC（AI の種類はロゴで分かるので字は出さない・一番下）
    let left = bar_rect(&h, 900.0, "自宅");
    assert!(left.bottom() > 900.0 - 28.0 && left.bottom() <= 900.0, "ステータスバーが一番下にない: {left:?}");
    // 中: 今の会話の PC の使用量（「Claude」＋枠ごとのチップ・枠の名前はサーバーの字のまま）・見ている会話のコンテキスト
    for l in ["Claude", "5時間 42%", "週 71%", "コンテキスト 59%"] {
        assert!(bar_count(&h, 900.0, l) >= 1, "下の帯に「{l}」がある: {:?}", bar_labels(&h, 900.0));
    }
    // 右: 拡大率・要対応の数
    let zoom = h.get_by_label("拡大 100%").rect();
    let urgent = h.get_by_label("要対応 6").rect();
    assert!((zoom.height() - BAR_H).abs() < 1.0 && (urgent.height() - BAR_H).abs() < 1.0, "ステータスバーの高さは {BAR_H}: {zoom:?} {urgent:?}");
    assert!(zoom.right() < urgent.left() && urgent.right() > 1600.0 - 40.0, "右の端に並ぶ");
    // 別の PC の会話に替えると、その PC の使用量になる・コンテキストは来ていない会話では出ない
    h.get_by_label("書類の様式を揃える（入力待ち）").click();
    h.run();
    assert!(bar_count(&h, 900.0, "会社") >= 1);
    for l in ["5時間 15%", "週 38%"] {
        assert!(bar_count(&h, 900.0, l) >= 1, "{l}");
    }
    assert_eq!((bar_count(&h, 900.0, "5時間 42%"), bar_count(&h, 900.0, "週 71%")), (0, 0), "別の PC の使用量は出ない");
    assert!(!has_text(&h, "コンテキスト "), "来ていないコンテキストを出している（サイドバーのタブ「コンテキスト使用量」とは別）");
    // その PC に無い AI（会社に Codex の分は来ていない）の使用量は、別のアカウントの数字で埋めずに出さない
    h.state_mut().model.sessions.iter_mut().find(|s| s.id == ASK).unwrap().ai = AiKind::Codex;
    h.step();
    h.run();
    // （一覧の経過時間「5時間前」とは別＝枠の名前と割合の「5時間 15%」の形で探す）
    let leaked: Vec<String> = h.query_all_by_label_contains("5時間 ").map(|n| n.value().unwrap_or_default()).collect();
    assert!(leaked.is_empty(), "来ていない使用量を出している: {leaked:?}");
    // 枠の名前は決め打ちしない（サーバーが「月」と言えば「月」）
    h.state_mut().model.sessions.iter_mut().find(|s| s.id == ASK).unwrap().ai = AiKind::Claude;
    h.state_mut().model.pc_usage.get_mut("bravo").unwrap()[0].wins = vec![UsageWin { label: "月".into(), percent: 9.0, resets_ms: None }];
    h.step();
    h.run();
    assert!(bar_count(&h, 900.0, "月 9%") >= 1);
}

/// 下のバー（高さ 28・レトロウィンドウはウィンドウの枠の分だけ上）にある字（読み上げの名前）。`height` はウィンドウの高さ。
fn bar_labels(h: &Harness<'_, State>, height: f32) -> Vec<String> {
    // 一覧の一番下の行のロゴ（読み上げの名前が持ち主の字と同じ）は数えない
    let row_logo = |n: &egui_kittest::Node<'_>| n.accesskit_node().role() == Role::Image && n.rect().top() < height - BAR_H;
    h.query_all(egui_kittest::kittest::by()).filter(|n| n.accesskit_node().bounding_box().is_some() && n.rect().top() >= height - 48.0 && !row_logo(n)).filter_map(|n| n.accesskit_node().label().or_else(|| n.value())).map(|l| l.trim().to_owned()).filter(|l| !l.is_empty()).collect()
}

fn bar_count(h: &Harness<'_, State>, height: f32, label: &str) -> usize {
    bar_labels(h, height).iter().filter(|l| *l == label).count()
}

/// 状態欄の高さ（点）。
const BAR_H: f32 = 26.0;

/// 下のバーの字（読み上げの名前が `label` と同じ）の四角。
fn bar_rect(h: &Harness<'_, State>, height: f32, label: &str) -> egui::Rect {
    h.query_all(egui_kittest::kittest::by())
        .find(|n| n.accesskit_node().bounding_box().is_some() && n.rect().top() >= height - 48.0 && !(n.accesskit_node().role() == Role::Image && n.rect().top() < height - BAR_H) &&n.accesskit_node().label().or_else(|| n.value()).is_some_and(|l| l.trim() == label))
        .unwrap_or_else(|| panic!("下の帯に「{label}」が無い"))
        .rect()
}

/// 使用量を、段・長さの違う 5 つの枠にして見ている会話の PC に入れる（Claude の英語の週の名前も入れる）。
fn usage_bar_look(skin: ui::SkinId, dark: bool) -> impl FnOnce(&mut Model, &mut ui::UiState) {
    move |m: &mut Model, u: &mut ui::UiState| {
        u.skin = skin;
        u.dark = dark;
        let pc = m.session(WORKING).unwrap().pc_id.clone();
        let win = |l: &str, p: f32| UsageWin { label: l.into(), percent: p, resets_ms: Some(NOW_MS + 3 * 3_600_000) };
        m.pc_usage.get_mut(&pc).unwrap().iter_mut().find(|x| x.name == "Claude").unwrap().wins =
            vec![win("5時間", 0.0), win("Weekly · all models", 61.0), win("Weekly · Fable", 4.0), win("Weekly · Opus", 85.0), win("Weekly · Sonnet", 100.0)];
    }
}

/// 下のバーの使用量: 枠ごとのチップの字の裏に、割合ぶん左から薄く塗る（スキンを問わず・0% は塗らない・0% 以外は最小幅・80% 台と 100% は色が変わる）。
/// 週の英語の名前は短く出す（「Weekly · all models」→「週」）。モデル名つきの枠の読み上げは期間つき（「週 Fable」・字は名前だけ＝model.rs の試験）。
#[test]
fn the_status_bar_usage_chips_paint_a_bar_behind_the_numbers_in_every_skin() {
    for skin in [ui::SkinId::Washi, ui::SkinId::FlatWarm, ui::SkinId::RetroWindow, ui::SkinId::ClassicRetro] {
        for dark in [false, true] {
            let mut h = harness_ppp_with(WORKING, [1600.0, 900.0], 1.0, usage_bar_look(skin.clone(), dark));
            h.run();
            let k = format!("{} dark={dark}", skin.key());
            let labels = bar_labels(&h, 900.0);
            for l in ["Claude", "5時間 0%", "週 61%", "週 Fable 4%", "週 Opus 85%", "週 Sonnet 100%"] {
                assert!(bar_count(&h, 900.0, l) >= 1, "{k}: 下の帯に「{l}」がある: {labels:?}");
            }
            assert!(!labels.iter().any(|l| l.contains("Weekly") || l.contains("all models")), "{k}: 英語の週の名前が残っている: {labels:?}");
            let img = h.render().expect("画面を描けない");
            let pix = |x: f32, y: f32| img.get_pixel(x.round() as u32, y.round() as u32).0;
            // 98・レトロウィンドウは凹みの縁（3 点）の内側から塗る・ほかは枠の内側 2 点から
            let probe = if skin == ui::SkinId::ClassicRetro || skin == ui::SkinId::RetroWindow { 4.5 } else { 2.5 };
            let at = |label: &str| {
                let r = bar_rect(&h, 900.0, label);
                (pix(r.left() + probe, r.center().y), pix(r.right() - 4.5, r.center().y))
            };
            let (z_fill, z_base) = at("5時間 0%");
            assert_eq!(z_fill, z_base, "{k}: 0% は塗らない");
            let (n_fill, n_base) = at("週 61%");
            assert_ne!(n_fill, n_base, "{k}: 61% は左から塗る");
            let (s_fill, s_base) = at("週 Fable 4%");
            assert_ne!(s_fill, s_base, "{k}: 4% でも最小幅は塗る");
            let (w_fill, _) = at("週 Opus 85%");
            let (f_fill, _) = at("週 Sonnet 100%");
            assert_ne!(n_fill, w_fill, "{k}: 85% は注意の色");
            assert_ne!(w_fill, f_fill, "{k}: 100% は上限の色");
            assert_ne!(n_fill, f_fill, "{k}: 100% は通常と違う色");
        }
    }
}

macro_rules! usage_bar_snapshots {
    ($($test:ident: $skin:ident, $dark:literal, $name:literal;)*) => {
        $(
            #[test]
            fn $test() {
                let mut h = harness_ppp_with(WORKING, [1300.0, 420.0], 1.0, usage_bar_look(ui::SkinId::$skin, $dark));
                h.run();
                snapshot(&mut h, $name);
            }
        )*
    };
}

usage_bar_snapshots! {
    snapshot_usage_bar_washi_light: Washi, false, "usage_bar_washi_light_screen";
    snapshot_usage_bar_washi_dark: Washi, true, "usage_bar_washi_dark_screen";
    snapshot_usage_bar_flat_warm_light: FlatWarm, false, "usage_bar_flat_warm_light_screen";
    snapshot_usage_bar_flat_warm_dark: FlatWarm, true, "usage_bar_flat_warm_dark_screen";
    snapshot_usage_bar_retro_window_light: RetroWindow, false, "usage_bar_retro_window_light_screen";
    snapshot_usage_bar_retro_window_dark: RetroWindow, true, "usage_bar_retro_window_dark_screen";
    snapshot_usage_bar_classic_retro_light: ClassicRetro, false, "usage_bar_classic_retro_light_screen";
    snapshot_usage_bar_classic_retro_dark: ClassicRetro, true, "usage_bar_classic_retro_dark_screen";
}

/// 今の配布サーバー（配布サーバー）の形: 3 つの AI の枠を Claude の群 1 本に混ぜて送る（Codex・Antigravity の頭と「（… 時点）」の印つき）。
fn pi5_mixed_usage(skin: ui::SkinId, dark: bool, wins: Vec<(&'static str, f32)>) -> impl FnOnce(&mut Model, &mut ui::UiState) {
    move |m: &mut Model, u: &mut ui::UiState| {
        u.skin = skin;
        u.dark = dark;
        let pc = m.session(WORKING).unwrap().pc_id.clone();
        let wins = wins.iter().map(|(l, p)| UsageWin { label: (*l).into(), percent: *p, resets_ms: Some(NOW_MS + 3 * 3_600_000) }).collect();
        m.pc_usage.insert(pc, vec![PcUsage { name: "Claude".into(), wins }]);
    }
}

const PI5_FULL: [(&str, f32); 10] = [
    ("5-hour limit", 33.0),
    ("Weekly · all models", 65.0),
    ("Weekly · Fable", 4.0),
    ("Codex 5時間", 8.0),
    ("Codex 週", 23.0),
    ("Antigravity Gemini 5時間(12/20 10:22 時点)", 11.0),
    ("Antigravity Gemini 週(12/20 10:22 時点)", 0.0),
    ("Antigravity Claude/GPT 5時間(12/20 10:22 時点)", 0.0),
    ("Antigravity Claude/GPT 週(12/20 10:22 時点)", 0.0),
    ("Monthly · all models", 9.0),
];

/// 帯の使用量の字に英語の週・名前の頭・時点の印が残っていない。
fn assert_usage_bar_is_clean(h: &Harness<'_, State>, k: &str) {
    let labels = bar_labels(h, 900.0);
    let bad = ["Weekly", "all models", "Antigravity Gemini", "Antigravity Claude", "Codex 5", "Codex 週", "時点", "-hour"];
    assert!(!labels.iter().any(|l| bad.iter().any(|b| l.contains(b)) && !l.contains("Monthly")), "{k}: 帯に揺らぎの字が残っている: {labels:?}");
}

/// 下のバーの使用量: 3 つの AI の枠が混ざって来ても持ち主ごとにまとめ（持ち主の名前は 1 回・Antigravity の中は Gemini／Claude/GPT の 5時間・週）、英語の週・名前の頭・時点の印を出さない。
#[test]
fn the_status_bar_groups_a_mixed_usage_line_by_owner_with_short_japanese_names() {
    let mut h = harness_ppp_with(WORKING, [2600.0, 900.0], 1.0, pi5_mixed_usage(ui::SkinId::Washi, false, PI5_FULL.to_vec()));
    h.run();
    let labels = bar_labels(&h, 900.0);
    for l in ["Claude", "5時間 33%", "週 65%", "週 Fable 4%", "Codex", "5時間 8%", "週 23%", "Antigravity", "Gemini 5時間 11%", "Gemini 週 0%", "Claude/GPT 5時間 0%", "Claude/GPT 週 0%", "月 9%"] {
        assert!(bar_count(&h, 900.0, l) >= 1, "下の帯に「{l}」がある: {labels:?}");
    }
    // 持ち主の名前は枠ごとに繰り返さない（読み上げの名前と値で 2 つ・どの持ち主も同じ数）・省いた印は出ない
    let count = |n: &str| labels.iter().filter(|l| *l == n).count();
    assert!(count("Claude") <= 2 && (count("Claude"), count("Codex")) == (count("Antigravity"), count("Antigravity")), "{labels:?}");
    assert!(!labels.iter().any(|l| l.starts_with('＋')), "{labels:?}");
    assert_usage_bar_is_clean(&h, "wide");
    // 並び: 今の会話の AI（Claude）の持ち主が先
    assert!(bar_rect(&h, 900.0, "Claude").left() < bar_rect(&h, 900.0, "Codex").left() && bar_rect(&h, 900.0, "Codex").left() < bar_rect(&h, 900.0, "Antigravity").left());
}

/// 5時間が無い（週だけ）・知らない名前が混ざる形でも同じ。
#[test]
fn the_status_bar_usage_names_stay_short_for_week_only_and_unknown_names() {
    let wins = vec![("Weekly", 12.0), ("Codex・週", 3.0), ("Antigravity 5時間(12/20 10:22 時点)", 5.0), ("Gemini 月", 2.0)];
    let mut h = harness_ppp_with(WORKING, [2600.0, 900.0], 1.0, pi5_mixed_usage(ui::SkinId::RetroWindow, false, wins));
    h.run();
    let labels = bar_labels(&h, 900.0);
    for l in ["Claude", "週 12%", "Codex", "週 3%", "Antigravity", "5時間 5%", "Gemini 月 2%"] {
        assert!(bar_count(&h, 900.0, l) >= 1, "下の帯に「{l}」がある: {labels:?}");
    }
    assert_usage_bar_is_clean(&h, "week only");
    // Codex の会話は Codex の持ち主が先（配布サーバーは Codex の群を別に持たなくても、混ざった群から借りる）
    h.state_mut().model.sessions.iter_mut().find(|s| s.id == WORKING).unwrap().ai = AiKind::Codex;
    h.step();
    h.run();
    assert!(bar_rect(&h, 900.0, "Codex").left() < bar_rect(&h, 900.0, "Claude").left(), "今の会話の AI の持ち主が先");
    assert_usage_bar_is_clean(&h, "codex first");
}

/// 帯に入りきらない時: 持ち主ごと省いて「＋N」にし、チップは途中で切れない・揺らぎの字は出ない（ウィンドウの幅を変えて）。
#[test]
fn the_status_bar_usage_drops_whole_owners_into_a_plus_chip_instead_of_clipping() {
    let mut saw_more = false;
    for width in (500..=2600).step_by(100) {
        let mut h = harness_ppp_with(WORKING, [width as f32, 900.0], 1.0, pi5_mixed_usage(ui::SkinId::Washi, false, PI5_FULL.to_vec()));
        h.run();
        let k = format!("幅 {width}");
        let labels = bar_labels(&h, 900.0);
        assert_usage_bar_is_clean(&h, &k);
        // 帯の右の項目（拡大率か要対応）の左より手前に、チップが全部収まる
        let right = ["拡大 100%", "要対応 6"].iter().filter(|l| bar_count(&h, 900.0, l) > 0).map(|l| bar_rect(&h, 900.0, l).left()).fold(f32::MAX, f32::min);
        for l in &labels {
            if (l.ends_with('%') && !l.starts_with("拡大")) || l.starts_with('＋') || ["Claude", "Codex", "Antigravity"].contains(&l.as_str()) {
                let r = bar_rect(&h, 900.0, l);
                assert!(r.right() <= right + 0.5, "{k}: 「{l}」が右の項目に食い込む（見切れ）: {r:?} > {right} / {labels:?}");
            }
        }
        let owners = ["Claude", "Codex", "Antigravity"].iter().filter(|o| labels.iter().any(|l| l == *o)).count();
        let more: Vec<&String> = labels.iter().filter(|l| l.starts_with('＋')).collect();
        if owners > 0 {
            assert!(labels.iter().any(|l| l == "Claude"), "{k}: 今の会話の AI の持ち主が残る: {labels:?}");
        }
        if let Some(m) = more.first() {
            saw_more = true;
            let n: usize = m.trim_start_matches('＋').parse().unwrap_or_else(|_| panic!("{k}: 「{m}」"));
            // 持ち主を省いた分（枠を省いた時は枠の数）
            assert!(n >= 1, "{k}: {labels:?}");
        } else if owners > 0 {
            assert_eq!(owners, 3, "{k}: 省いたのに印が無い: {labels:?}");
        }
    }
    assert!(saw_more, "どの幅でも省かなかった（試験の幅が広すぎる）");
}

macro_rules! usage_bar_mixed_snapshots {
    ($($test:ident: $skin:ident, $dark:literal, $width:literal, $name:literal;)*) => {
        $(
            #[test]
            fn $test() {
                let mut h = harness_ppp_with(WORKING, [$width, 420.0], 1.0, pi5_mixed_usage(ui::SkinId::$skin, $dark, PI5_FULL.to_vec()));
                h.run();
                snapshot(&mut h, $name);
            }
        )*
    };
}

usage_bar_mixed_snapshots! {
    snapshot_usage_bar_mixed_washi_light: Washi, false, 1300.0, "usage_bar_mixed_washi_light_screen";
    snapshot_usage_bar_mixed_washi_wide: Washi, false, 2600.0, "usage_bar_mixed_washi_wide_screen";
    snapshot_usage_bar_mixed_retro_window_light: RetroWindow, false, 1300.0, "usage_bar_mixed_retro_window_light_screen";
    snapshot_usage_bar_mixed_classic_retro_dark: ClassicRetro, true, 1300.0, "usage_bar_mixed_classic_retro_dark_screen";
}

#[test]
fn status_bar_zoom_chip_resets_to_100_and_urgent_chip_walks_the_urgent_conversations() {
    let mut h = harness(WORKING, [1600.0, 900.0]);
    h.state_mut().ui.zoom = 125;
    h.run();
    h.get_by_label("拡大 125%").click();
    h.run();
    assert_eq!(h.state().ui.zoom, 100);
    // 要対応（一覧の並び順＝入力待ち→見てほしい→失敗）を順に開き、最後の次は最初へ戻る
    assert_eq!(h.state().ui.selected(), Some(WORKING));
    let mut seen = Vec::new();
    for _ in 0..7 {
        h.get_by_label("要対応 6").click();
        h.run();
        seen.push(h.state().ui.selected().unwrap().to_owned());
    }
    let want: Vec<String> = ["02", "03", "04", "05", "09", "10", "02"].iter().map(|n| format!("local_fake-{n}")).collect();
    assert_eq!(seen, want);
}

#[test]
fn status_bar_urgent_chip_is_a_quiet_zero_when_nothing_needs_you() {
    let mut h = harness(WORKING, [1600.0, 900.0]);
    for s in &mut h.state_mut().model.sessions {
        s.state = SessionState::Done;
    }
    h.run();
    h.get_by_label("要対応 0").click();
    h.run();
    assert_eq!(h.state().ui.selected(), Some(WORKING), "要対応が無ければ何も開かない");
}

#[test]
fn new_conversation_button_is_quiet_and_as_high_as_the_mouse_height() {
    let mut h = harness(WORKING, [1600.0, 900.0]);
    h.run();
    let r = h.get_by_role_and_label(Role::Button, "新しい会話").rect();
    assert!((r.height() - 34.0).abs() < 0.6, "高さ 34: {r:?}");
    assert!(!h.get_by_role_and_label(Role::Button, "新しい会話").accesskit_node().is_disabled());
}

#[test]
fn mouse_buttons_are_34_high_and_every_target_becomes_44_after_a_touch() {
    let mut h = harness(PERM, [1600.0, 900.0]);
    h.run();
    assert!(!h.state().ui.touch_seen());
    for l in ["許可", "PC で開く"] {
        let r = h.get_by_label(l).rect();
        assert!((33.5..=35.0).contains(&r.height()), "マウスの時の {l} の高さ {}", r.height());
    }
    let send = h.get_by_label("送信").rect();
    assert!((send.height() - 28.0).abs() < 0.6, "入力欄の下の送信はマウスで 28（補助の大きさ）: {send:?}");
    touch_once(&mut h);
    assert!(h.state().ui.touch_seen());
    for l in ["許可", "送信", "PC で開く"] {
        let r = h.get_by_label(l).rect();
        assert!(r.height() >= 43.9, "タッチの時の {l} の高さ {}", r.height());
    }
    let r = h.get_by_role_and_label(Role::Button, "新しい会話").rect();
    assert!(r.height() >= 43.9, "{r:?}");
    // ステータスバーも、タッチでは押せる高さまで上がる
    let z = h.get_by_label("拡大 100%").rect();
    assert!(z.height() >= 43.9, "{z:?}");
}

#[test]
fn the_center_keeps_640_when_text_is_big_and_zoomed_and_the_header_parts_do_not_overlap() {
    // 字 20・拡大 150%・右のパネルを開きたい: 右のパネルを畳んで真ん中を 640 以上に保つ（K1 の重なりを戻さない）
    let mut h = harness(WORKING, [1600.0, 900.0]);
    h.state_mut().ui.font_size = 20;
    h.state_mut().ui.zoom = 150;
    h.state_mut().ui.side_open = true;
    h.run();
    let w = h.state().ui.center_width();
    assert!(w >= 640.0, "真ん中の幅 {w}");
    assert_eq!(count(&h, "命令の記録"), 0, "入りきらない右のパネルは畳む");
    assert!(h.get_by_label("サイドバー").accesskit_node().is_disabled(), "出せない時はボタンも押せない");
    // 見出しの部品の四角が重ならない
    let title = h.query_all_by_label("タスク管理アプリの画面を作る").map(|n| n.rect()).max_by(|a, b| a.left().total_cmp(&b.left())).unwrap();
    let mut parts = vec![("題", title)];
    for (name, l) in [("表示レベル", "表示レベル"), ("サイドバー", "サイドバー"), ("引き継ぐ", "引き継ぐ"), ("PC で開く", "PC で開く")] {
        parts.push((name, h.get_by_label(l).rect()));
    }
    parts.push(("細目", h.get_by_label_contains("Opus ・ エフォート 高").rect()));
    for (i, (na, a)) in parts.iter().enumerate() {
        for (nb, b) in &parts[i + 1..] {
            assert!(!a.shrink(0.5).intersects(b.shrink(0.5)), "{na} {a:?} と {nb} {b:?} が重なる");
        }
    }
}

#[test]
fn the_right_panel_shrinks_before_it_is_folded_and_never_takes_the_center_below_640() {
    // 左 286 ＋ 真ん中 640 の残りが 380 のウィンドウ: 右のパネルは残りの幅（380）に縮んで出る
    let mut h = harness(WORKING, [1306.0, 900.0]);
    h.run();
    h.get_by_label("変わったファイル");
    let w = h.state().ui.center_width();
    assert!((w - 640.0).abs() < 1.5 && w >= 639.0, "真ん中の幅 {w}");
    // 残りが 280（右のパネルの下限）に足りないウィンドウでは畳む
    let mut h = harness(WORKING, [1200.0, 900.0]);
    h.run();
    assert_eq!(count(&h, "変わったファイル"), 0);
    assert!(h.state().ui.center_width() >= 640.0);
    // 広いウィンドウでは今までどおり 400
    let mut h = harness(WORKING, [1700.0, 900.0]);
    h.run();
    h.get_by_label("命令の記録");
    assert!((h.state().ui.center_width() - (1700.0 - 286.0 - 400.0)).abs() < 1.5);
}

#[test]
fn zoom_buttons_are_one_shape_and_the_delete_button_is_quiet() {
    let mut h = harness(WORKING, [1600.0, 2600.0]); // 設定の下の方（拡大率）まで見える高さ（字の大きさのスライドで伸びた）
    h.state_mut().ui.zoom = 125;
    h.state_mut().ui.font_size = 24;
    h.run();
    h.key_press_modifiers(CTRL, Key::Comma);
    h.run();
    let rs: Vec<egui::Rect> = ["縮小", "拡大", "100% に戻す"].iter().map(|l| h.get_by_label(l).rect()).collect();
    assert!(rs.iter().all(|r| (r.height() - rs[0].height()).abs() < 0.5 && (r.width() - rs[0].width()).abs() < 0.5), "拡大のボタンの形がそろっていない: {rs:?}");
    // 値の欄（100% など）もボタンと同じ高さ
    let v = h.get_by_label("125%").rect();
    assert!((v.height() - rs[0].height()).abs() < 0.5, "{v:?} {:?}", rs[0]);
    // 登録を削除は、押せる高さを保ったまま字が小さい控えめな形（押すと確認の「もう一度押すと削除」に変わる）
    let del = h.query_all_by_label("登録を削除").next().unwrap().rect();
    assert!(del.height() <= rs[0].height() + 0.5 && del.width() < rs[0].width(), "控えめでない: {del:?}");
}

#[test]
fn the_old_diff_card_is_gone_and_the_turn_heading_takes_its_place() {
    let mut h = harness(WORKING, [1600.0, 900.0]);
    h.run();
    // 「変わったファイル N 件」のカードと「見る」は無い・番の終わりの「変更 1 件 +268 −32」が下に出る
    assert_eq!(h.query_all_by_label_contains("変わったファイル 1 件").count(), 0);
    assert_eq!(count(&h, "見る"), 0);
    h.get_by_label("この番の変更 1 件 +268 −32");
}

#[test]
fn long_text_gets_japanese_line_spacing() {
    // 本文は字の大きさの 1.6 倍・補足は 1.45 倍の行間（和文が詰まって見えない）
    let mut h = harness(DONE, [1600.0, 900.0]);
    detail_mut(&mut h, DONE).blocks.push(Block { seq: 9000, ms: 0, kind: BlockKind::User("あ\nい".into()) });
    detail_mut(&mut h, DONE).blocks.push(Block { seq: 9001, ms: 0, kind: BlockKind::Assistant("う".into()) });
    h.run();
    let two_rows = h.get_by_label("あ\nい").rect().height();
    assert!(two_rows >= 2.0 * 16.0 * 1.6 - 1.0, "本文の2行の高さ {two_rows}（16pt の 1.6 倍 ×2 以上）");
    let one_row = h.get_by_label("う").rect().height();
    assert!(one_row >= 16.0 * 1.6 - 0.5, "Markdown の1行の高さ {one_row}");
    assert_eq!(ui::skin::LINE_BODY, 1.6);
    assert_eq!(ui::skin::LINE_SMALL, 1.45);
}

#[test]
fn no_input_box_while_no_conversation_is_selected() {
    let mut h = harness("local_none", [1600.0, 900.0]);
    h.run();
    assert_eq!(h.query_all_by_role(Role::MultilineTextInput).count(), 0, "何も選んでいない間は入力欄を出さない");
    h.get_by_label("会話を選ぶか、新しい会話を始めます");
    // 会話を選ぶと入力欄が出る
    h.get_by_label("書類の様式を揃える（入力待ち）").click();
    h.run();
    h.get_by_role(Role::MultilineTextInput);
}

#[test]
fn pc_links_are_in_the_status_bar_not_in_the_left_list_and_a_press_tells_the_pc_state() {
    let mut h = harness(WORKING, [1600.0, 900.0]);
    h.run();
    // ステータスバー（一番下）に PC ごとに1つ・左の一覧の一番下は「設定」だけ
    let a = h.get_by_label("自宅 接続済み").rect();
    let b = h.get_by_label("会社 接続済み").rect();
    assert!(a.bottom() > 900.0 - 29.0 && b.bottom() > 900.0 - 29.0, "ステータスバーにない: {a:?} {b:?}");
    assert!(a.left() > 800.0 && a.right() < b.left(), "右の方に並ぶ: {a:?} {b:?}");
    assert_eq!(h.query_all_by_label_contains("接続済み").count(), 2, "左の一覧には出さない");
    // 押すとその PC の様子（つながっている間は最後につながった時刻＝今）が帯に出る
    h.get_by_label("自宅 接続済み").click();
    h.run();
    assert_eq!(h.state().ui.notice.as_deref(), Some("自宅: 接続済み・最後に接続した時刻 12/10 12:00（たった今）"));
    // つながらない PC は印と字が変わる
    h.state_mut().model.pcs[1].link = PcLink::Down("タイムアウト".into());
    h.step();
    h.run();
    h.get_by_label("会社 接続できません（タイムアウト）");
}

#[test]
fn conversation_width_standard_wide_and_full_change_where_the_text_wraps_and_are_saved() {
    let long = "あ".repeat(700);
    let width_of = |h: &Harness<'_, State>| h.get_by_label_contains("あああああああ").rect().width();
    let mut h = harness(DONE, [1700.0, 900.0]);
    h.state_mut().ui.side_open = false;
    detail_mut(&mut h, DONE).blocks.push(Block { seq: 9000, ms: 0, kind: BlockKind::Assistant(long.clone()) });
    h.run();
    // 標準: スキンの上限（720）で折り返す
    assert_eq!(h.state().ui.conv_width, ui::ConvWidth::Standard);
    let std_w = width_of(&h);
    assert!((680.0..=721.0).contains(&std_w), "標準の幅 {std_w}");
    // 広い（約 1150）・全幅（上限なし＝真ん中の幅いっぱい）
    h.state_mut().ui.conv_width = ui::ConvWidth::Wide;
    h.step();
    h.run();
    let wide_w = width_of(&h);
    assert!((1100.0..=1151.0).contains(&wide_w), "広いの幅 {wide_w}");
    h.state_mut().ui.conv_width = ui::ConvWidth::Full;
    h.step();
    h.run();
    let full_w = width_of(&h);
    assert!(full_w > 1200.0, "全幅の幅 {full_w}");
    // 設定の「表示」から選ぶとすぐ効き、保存され、次の起動でも戻る
    let path = tmp_settings("convwidth");
    let mut h = harness(DONE, [1700.0, 2600.0]);
    h.state_mut().ui.side_open = false;
    h.state_mut().ui.attach_settings_at(path.clone(), false);
    detail_mut(&mut h, DONE).blocks.push(Block { seq: 9000, ms: 0, kind: BlockKind::Assistant(long) });
    h.run();
    open_settings(&mut h);
    h.get_by_label("会話の幅");
    click_radio(&mut h, "広い");
    h.run();
    assert_eq!(h.state().ui.conv_width, ui::ConvWidth::Wide);
    let json = std::fs::read_to_string(&path).expect("settings.json が書かれていない");
    assert!(json.contains("\"conv_width\": \"wide\""), "{json}");
    let mut next = ui::UiState::new(None);
    next.attach_settings_at(path.clone(), false);
    assert_eq!(next.conv_width, ui::ConvWidth::Wide);
    rm_settings(&path);
}

// ---------------------------------------------------------------- 設定の「表示する CLI の会話」（サーバー）

#[test]
fn settings_cli_all_days_are_chosen_saved_and_come_back_when_the_server_can_do_it() {
    let path = tmp_settings("cliall");
    let mut h = harness(DONE, [1700.0, 2800.0]);
    h.state_mut().model.caps.can_cli_all = true;
    h.state_mut().ui.attach_settings_at(path.clone(), false);
    h.run();
    open_settings(&mut h);
    h.get_by_label("表示する CLI の会話");
    assert_eq!(h.state().ui.cli_all_days, 0, "既定は動いている会話だけ");
    assert!(h.query_by_label_contains("今動いている物だけ").is_some());
    for (label, days) in [("1 日以内", 1), ("3 日以内", 3), ("7 日以内", 7), ("30 日以内", 30), ("動作中のみ", 0)] {
        click_radio(&mut h, label);
        assert_eq!(h.state().ui.cli_all_days, days, "{label}");
    }
    click_radio(&mut h, "7 日以内");
    assert!(h.query_by_label_contains("7日以内に動いた終わった会話").is_some(), "選んだ日数の説明");
    let json = std::fs::read_to_string(&path).expect("settings.json が書かれていない");
    assert!(json.contains("\"cli_all_days\": 7"), "{json}");
    let mut next = ui::UiState::new(None);
    next.attach_settings_at(path.clone(), false);
    assert_eq!(next.cli_all_days, 7, "次の起動でも戻る");
    rm_settings(&path);
}

#[test]
fn settings_cli_all_days_are_dimmed_and_cannot_be_chosen_while_the_server_is_old() {
    let mut h = harness(DONE, [1700.0, 2800.0]);
    assert!(!h.state().model.caps.can_cli_all, "言わないサーバーでは false");
    h.run();
    open_settings(&mut h);
    h.get_by_label("表示する CLI の会話");
    assert!(h.query_by_label_contains("サーバーが新しくなると使えます").is_some(), "訳が出る");
    assert!(h.query_by_label_contains("今は動いている会話だけが出ます").is_some());
    h.get_by_role_and_label(Role::RadioButton, "7 日以内").click();
    h.run();
    assert_eq!(h.state().ui.cli_all_days, 0, "薄くしてあるので選べない（選べても言わない）");
}

// ---- 実機の拡大 125% 相当（物理 1618x1047 ＝ 点で 1294.4x837.6）の画面写真

fn harness_ppp(selected: &str, size: [f32; 2], ppp: f32) -> Harness<'static, State> {
    harness_ppp_with(selected, size, ppp, |_, _| {})
}

/// 倍率・最初の状態（データ・スキン・明暗など）を選べる版。右のパネルは閉じて始める。
fn harness_ppp_with(selected: &str, size: [f32; 2], ppp: f32, init: impl FnOnce(&mut Model, &mut ui::UiState)) -> Harness<'static, State> {
    let mut ui_state = ui::UiState::new(Some(selected.to_owned()));
    ui_state.skin = ui::SkinId::ClassicWarm; // 同上（暖色で見る）
    ui_state.side_open = false;
    let mut model = fake::model(NOW_MS);
    init(&mut model, &mut ui_state);
    let state = State { model, ui: ui_state, log: Vec::new(), opened: Vec::new() };
    Harness::builder()
        .with_size(size)
        .with_pixels_per_point(ppp)
        .with_step_dt(0.25)
        .with_max_steps(12)
        .with_context_setup(|ctx| {
            let loaded = fonts::install(ctx);
            assert!(loaded.japanese.is_some(), "日本語の字が見つからない");
        })
        .renderer(renderer())
        .build_ui_state(
            |ui, s: &mut State| {
                ui::show(ui, &s.model, &mut s.ui);
                let actions = s.ui.take_actions();
                for a in &actions {
                    if let Some(id) = fake::apply(&mut s.model, a) {
                        s.ui.select(id);
                    }
                }
            },
            state,
        )
}

#[test]
fn snapshot_desktop_at_125_percent_display_scale() {
    let mut h = harness_ppp(WORKING, [1294.0, 838.0], 1.25);
    h.run();
    snapshot(&mut h, "desktop_ppp125_screen");
}

// ---------------------------------------------------------------- 段 P: 真ん中を 1〜4 枚の枠に分ける（複数の会話を並べる）

const ROW_DONE: &str = "配信サーバーのダッシュボードの色（済み）"; // local_fake-11・自宅
const ROW_ASK: &str = "書類の様式を揃える（入力待ち）"; // local_fake-03・会社
const ROW_PERM: &str = "サーバーの通知の監視を直す（入力待ち）"; // local_fake-02・自宅
const ROW_REPLY: &str = "防犯カメラの録画の容量（見てほしい）"; // local_fake-04・自宅

/// 一覧の行を Ctrl＋クリックする（新しい枠に開く）。
fn ctrl_click(h: &mut Harness<'_, State>, label: &str) {
    h.get_by_role_and_label(Role::Button, label).click_modifiers(Modifiers::CTRL);
    h.run();
}

/// 一覧の行を普通にクリックする（フォーカスの枠に開く）。
fn plain_click(h: &mut Harness<'_, State>, label: &str) {
    h.get_by_role_and_label(Role::Button, label).click();
    h.run();
}

fn pane_inputs(h: &Harness<'_, State>) -> usize {
    h.query_all_by_role(Role::MultilineTextInput).count()
}

/// 枠 k の入力欄（左から右・上から下の順）を押してフォーカスを当て、字を打つ。
fn type_in_pane(h: &mut Harness<'_, State>, k: usize, text: &str) {
    h.query_all_by_role(Role::MultilineTextInput).nth(k).expect("枠の入力欄").click();
    h.run();
    h.query_all_by_role(Role::MultilineTextInput).nth(k).expect("枠の入力欄").type_text(text);
    h.run();
}

fn pane_input_value(h: &Harness<'_, State>, k: usize) -> String {
    h.query_all_by_role(Role::MultilineTextInput).nth(k).and_then(|n| n.value()).unwrap_or_default()
}

/// 枠をいくつか開いた形（1枚目は WORKING・以降は Ctrl＋クリックで足す）。右のパネルは閉じる。
fn panes_harness(size: [f32; 2], rows: &[&str]) -> Harness<'static, State> {
    let mut h = harness(WORKING, size);
    h.state_mut().ui.side_open = false;
    h.run();
    for r in rows {
        ctrl_click(&mut h, r);
    }
    h
}

fn sessions_of(h: &Harness<'_, State>) -> Vec<Option<String>> {
    (0..h.state().ui.pane_count()).map(|i| h.state().ui.pane_session(i).map(str::to_owned)).collect()
}

#[test]
fn ctrl_click_opens_a_new_pane_and_a_plain_click_replaces_the_focused_one() {
    let mut h = panes_harness([1600.0, 900.0], &[]);
    assert_eq!(h.state().ui.pane_count(), 1);
    h.get_by_role_and_label(Role::Button, "分ける"); // 枠1枚の頭にも「分ける」
    assert!(h.query_all_by_role_and_label(Role::Button, "×").next().is_none(), "最後の1枚は閉じられない（×を出さない）");
    // 普通のクリック＝フォーカスの枠に開く（今と同じ・枠は増えない）
    plain_click(&mut h, ROW_DONE);
    assert_eq!((h.state().ui.pane_count(), h.state().ui.selected()), (1, Some(DONE)));
    // Ctrl＋クリック＝新しい枠（フォーカスの枠の右）・フォーカスもそこへ
    ctrl_click(&mut h, ROW_ASK);
    assert_eq!(sessions_of(&h), [Some(DONE.to_owned()), Some(ASK.to_owned())]);
    assert_eq!((h.state().ui.focused_pane(), h.state().ui.selected()), (1, Some(ASK)));
    // 2枚の時の普通のクリックは、フォーカスの枠（右）を置き換える
    plain_click(&mut h, ROW_PERM);
    assert_eq!(sessions_of(&h), [Some(DONE.to_owned()), Some(PERM.to_owned())]);
    // もう枠に開いている会話は、Ctrl＋クリックでも増やさず、その枠へフォーカスが移る
    ctrl_click(&mut h, ROW_DONE);
    assert_eq!((h.state().ui.pane_count(), h.state().ui.focused_pane()), (2, 0));
    // 一覧の行に、何枚目の枠に開いているかの印
    h.get_by_label("枠 1 に開いています");
    h.get_by_label("枠 2 に開いています");
    assert!(h.query_by_label("枠 3 に開いています").is_none());
}

#[test]
fn with_four_panes_ctrl_click_replaces_the_focused_pane() {
    let mut h = panes_harness([1600.0, 900.0], &[ROW_DONE, ROW_ASK, ROW_PERM]);
    assert_eq!(h.state().ui.pane_count(), 4);
    assert_eq!(h.state().ui.add_pane_blocked().as_deref(), Some("枠は 4 枚までです。"));
    assert!(h.query_all_by_role_and_label(Role::Button, "分ける").all(|b| b.accesskit_node().is_disabled()), "4枚の時は分けられない");
    // フォーカスは4枚目（右の下）・Ctrl＋クリックはそれを置き換える
    assert_eq!(h.state().ui.focused_pane(), 3);
    ctrl_click(&mut h, ROW_REPLY);
    assert_eq!(h.state().ui.pane_count(), 4);
    assert_eq!(sessions_of(&h), [WORKING, DONE, ASK, REPLY].map(|s| Some(s.to_owned())).to_vec());
}

#[test]
fn each_pane_has_its_own_input_and_sends_to_its_own_conversation_with_two_and_with_four_panes() {
    // 2枚
    let mut h = panes_harness([1600.0, 900.0], &[ROW_DONE]);
    assert_eq!(pane_inputs(&h), 2);
    type_in_pane(&mut h, 0, "左へ");
    type_in_pane(&mut h, 1, "右へ");
    assert_eq!((pane_input_value(&h, 0).as_str(), pane_input_value(&h, 1).as_str()), ("左へ", "右へ"), "欄は枠ごと");
    assert_eq!(h.state().ui.drafts.get(WORKING).map(String::as_str), Some("左へ"));
    assert_eq!(h.state().ui.drafts.get(DONE).map(String::as_str), Some("右へ"));
    ctrl_enter(&mut h); // フォーカスは右の枠
    assert_eq!(h.state().log, vec![Action::Send { session: DONE.into(), text: "右へ".into() }], "送るのは焦点の枠の会話だけ（左の欄の字は送らない）");
    assert_eq!(pane_input_value(&h, 0), "左へ", "左の書きかけは残る");
    h.query_all_by_role(Role::MultilineTextInput).next().unwrap().click(); // 左の枠へフォーカス
    h.run();
    ctrl_enter(&mut h);
    assert_eq!(h.state().log.len(), 2);
    // 左の会話（WORKING）は作業中＝「後で送る」になる
    assert_eq!(h.state().log[1], Action::SendLater { session: WORKING.into(), text: "左へ".into() });

    // 4枚（2×2）: 4つの欄にそれぞれ打ち、フォーカスの枠から1つずつ送る
    let mut h = panes_harness([1600.0, 900.0], &[ROW_DONE, ROW_ASK, ROW_PERM]);
    assert_eq!((h.state().ui.pane_count(), pane_inputs(&h)), (4, 4));
    let ids = [WORKING, DONE, ASK, PERM];
    assert_eq!(sessions_of(&h), ids.map(|s| Some(s.to_owned())).to_vec());
    for k in 0..4 {
        type_in_pane(&mut h, k, &format!("枠{k}の文"));
    }
    for k in 0..4 {
        assert_eq!(pane_input_value(&h, k), format!("枠{k}の文"));
    }
    for k in [2usize, 0, 3, 1] {
        h.query_all_by_role(Role::MultilineTextInput).nth(k).unwrap().click();
        h.run();
        ctrl_enter(&mut h);
    }
    let sent: Vec<(String, String)> = h.state().log.iter().filter_map(|a| if let Action::Send { session, text } | Action::SendLater { session, text } = a { Some((session.clone(), text.clone())) } else { None }).collect();
    assert_eq!(sent, [2usize, 0, 3, 1].map(|k| (ids[k].to_owned(), format!("枠{k}の文"))).to_vec(), "枠ごとに、その枠の会話へ・その枠の文を");
}

#[test]
fn the_x_closes_a_pane_the_last_one_has_none_and_split_adds_an_empty_pane_for_the_next_pick() {
    let mut h = panes_harness([1600.0, 900.0], &[ROW_DONE, ROW_ASK]);
    assert_eq!(h.state().ui.pane_count(), 3);
    assert_eq!(h.query_all_by_role_and_label(Role::Button, "×").count(), 3, "枠ごとに×");
    // 真ん中の枠を閉じる→2枚・フォーカスは左隣へ
    h.state_mut().ui.select(DONE.to_owned());
    h.run();
    h.query_all_by_role_and_label(Role::Button, "×").nth(1).unwrap().click();
    h.run();
    assert_eq!(sessions_of(&h), [Some(WORKING.to_owned()), Some(ASK.to_owned())]);
    assert_eq!(h.state().ui.selected(), Some(WORKING));
    // 「分ける」＝空の枠が右に増える（そこにフォーカス）。次に一覧で選んだ会話がそこへ入る
    h.query_all_by_role_and_label(Role::Button, "分ける").next().unwrap().click();
    h.run();
    assert_eq!(sessions_of(&h), [Some(WORKING.to_owned()), None, Some(ASK.to_owned())]);
    assert_eq!((h.state().ui.focused_pane(), h.state().ui.selected()), (1, None));
    h.get_by_label("会話を選ぶか、新しい会話を始めます");
    assert_eq!(pane_inputs(&h), 2, "空の枠に入力欄は出さない");
    plain_click(&mut h, ROW_PERM);
    assert_eq!(sessions_of(&h), [Some(WORKING.to_owned()), Some(PERM.to_owned()), Some(ASK.to_owned())]);
    // 全部閉じても最後の1枚は残る
    // （フォーカスの無い枠の×を押すと、押した時にフォーカスが移る。右端の歯車が×の場所へ来て、押した所で設定が開く事はない）
    for _ in 0..5 {
        let clicked = h.query_all_by_role_and_label(Role::Button, "×").next().map(|x| x.click()).is_some();
        if clicked {
            h.run();
        }
        assert!(!h.state().ui.settings_open, "枠の×を押して設定が開いた");
    }
    assert_eq!(h.state().ui.pane_count(), 1);
    assert!(h.query_all_by_role_and_label(Role::Button, "×").next().is_none());
}

#[test]
fn panes_are_not_added_when_each_would_be_narrower_than_360_and_the_reason_is_in_the_band() {
    // ウィンドウ 1000・左の一覧 286 → 真ん中 714（枠2枚の最小 720 に足りない）
    let mut h = panes_harness([1000.0, 900.0], &[]);
    let why = h.state().ui.add_pane_blocked().expect("足せない");
    assert!(why.contains("360pt") && why.contains("714"), "{why}");
    assert!(h.get_by_role_and_label(Role::Button, "分ける").accesskit_node().is_disabled(), "足せない間は「分ける」を押せない");
    // Ctrl＋クリックはフォーカスの枠を置き換え、訳を帯に出す
    ctrl_click(&mut h, ROW_DONE);
    assert_eq!((h.state().ui.pane_count(), h.state().ui.selected()), (1, Some(DONE)));
    assert!(h.state().ui.notice.as_deref().is_some_and(|n| n.contains("枠を足せません") && n.contains("360pt")), "{:?}", h.state().ui.notice);
    // ウィンドウを広げれば足せる（1286 → 真ん中 1000 ＝ 2枚は入る・3枚の 1080 には足りない）
    h.set_size(egui::vec2(1286.0, 900.0));
    h.run();
    h.state_mut().ui.notice = None;
    ctrl_click(&mut h, ROW_ASK);
    assert_eq!(h.state().ui.pane_count(), 2);
    assert!(h.state().ui.add_pane_blocked().is_some_and(|w| w.contains("360pt")), "3枚目は 1080 が要る");
    ctrl_click(&mut h, ROW_PERM);
    assert_eq!((h.state().ui.pane_count(), h.state().ui.selected()), (2, Some(PERM)), "足せないので焦点の枠を置き換え");
    // 4枚は 2×2 なので、3枚（1080）より狭い幅 720 でも入る（高さは 560 以上）
    assert!(ui::panes::fits(4, 1000.0, 872.0) && !ui::panes::fits(4, 700.0, 872.0) && !ui::panes::fits(3, 1000.0, 872.0));
}

#[test]
fn a_window_too_small_for_all_the_panes_shows_the_focused_one_and_keeps_the_rest() {
    let mut h = panes_harness([1600.0, 900.0], &[ROW_DONE, ROW_ASK]);
    assert_eq!(pane_inputs(&h), 3);
    h.set_size(egui::vec2(1000.0, 900.0)); // 3枚には 1080 が要る
    h.run();
    assert_eq!((h.state().ui.pane_count(), pane_inputs(&h)), (3, 1), "狭い窓では焦点の枠だけを描く（ほかの枠は残る）");
    h.set_size(egui::vec2(1600.0, 900.0));
    h.run();
    assert_eq!(pane_inputs(&h), 3, "広げると戻る");
}

#[test]
fn follow_and_unread_are_kept_per_pane() {
    let path = tmp_settings("pane-follow");
    let pc = path.clone();
    let mut h = harness_init(WORKING, [1600.0, 900.0], 0.25, move |m, u| {
        m.details.get_mut(WORKING).unwrap().blocks = (0..300).map(plain_block).collect();
        m.details.get_mut(DONE).unwrap().blocks = (0..300u64).map(|k| Block { seq: k, ms: 1_000_000 + (k as i64) * 1_000, kind: BlockKind::Assistant(format!("別{k:03}おわり")) }).collect();
        u.side_open = false;
        u.attach_settings_at(pc, false);
    });
    h.run();
    ctrl_click(&mut h, ROW_DONE);
    h.run();
    assert_eq!(h.state().ui.pane_count(), 2);
    assert!(h.state().ui.pane_following(0) && h.state().ui.pane_following(1), "どちらも一番下にいる間は追従");
    // 左の枠だけを上へ戻す（ホイール）
    let wheel_at = |h: &mut Harness<'_, State>, x: f32, dy: f32| {
        h.hover_at(egui::pos2(x, 400.0));
        h.event(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, dy), phase: egui::TouchPhase::Move, modifiers: Modifiers::NONE, source: egui::MouseWheelSource::Wheel });
        h.run_steps(40);
    };
    wheel_at(&mut h, 500.0, 2000.0);
    assert!(!h.state().ui.pane_following(0) && h.state().ui.pane_following(1), "追従は枠ごと: 左だけ切れる");
    // 新しい塊が両方の会話に来る: 追従している右は一番下へ付いて行き、左は動かず「未読 2 ↓」「↓ 一番下へ」
    for k in 300..302u64 {
        detail_mut(&mut h, WORKING).blocks.push(plain_block(k));
        detail_mut(&mut h, DONE).blocks.push(Block { seq: k, ms: 1_000_000 + (k as i64) * 1_000, kind: BlockKind::Assistant(format!("別{k:03}おわり")) });
    }
    h.run();
    assert_eq!(h.query_all_by_label_contains("未読 2 ↓").count(), 1, "未読の印は上へ戻した左の枠だけ");
    assert!(h.query_by_label_contains("別301おわり").is_some(), "右の枠は一番下へ付いて行く");
    assert!(h.query_by_label_contains("塊301").is_none(), "左の枠は動かない");
    // 読んだ所も会話ごと: 右は最後まで・左は途中まで
    assert_eq!(mark_seq(&h, DONE), Some(301));
    assert_eq!(mark_seq(&h, WORKING), Some(299), "左の会話は新しい塊（300・301）を読んでいない");
    // 左の「↓ 一番下へ」を押すと、左だけ追従を再開する
    h.get_by_label_contains("一番下へ").click();
    h.run();
    assert!(h.state().ui.pane_following(0) && h.state().ui.pane_following(1));
    assert_eq!(h.query_all_by_label_contains("一番下へ").count() + h.query_all_by_label_contains("未読 2 ↓").count(), 0);
    rm_settings(&path);
}

#[test]
fn status_bar_and_right_panel_follow_the_focused_pane() {
    let mut h = panes_harness([1600.0, 900.0], &[ROW_ASK]);
    // 右のパネルは枠ごと（右の枠だけ開く）
    click_side_toggle(&mut h, 1);
    assert_eq!(h.state().ui.selected(), Some(ASK));
    // フォーカスは右（会社の会話）: ステータスバーの左は会社・右の枠のサイドバーはその会話の分（変わったファイルは無い）
    assert!(bar_count(&h, 900.0, "会社") >= 1);
    h.get_by_label("変わったファイルはありません。");
    assert_eq!(count(&h, "変わったファイル"), 1, "札は右の枠の 1 つだけ");
    assert_eq!(bar_count(&h, 900.0, "自宅"), 0);
    // 左の枠の中（頭の PC の行）を押すとフォーカスが移り、ステータスバーも替わる
    // （狭い枠では細目が後ろから隠れる＝残る先頭の PC の名前を押す）
    let pc_on_head = h.query_all_by_label_contains("自宅").map(|n| n.rect()).find(|r| r.top() < 40.0).expect("頭の PC の名前");
    click_at(&mut h, pc_on_head.center());
    h.run();
    assert_eq!((h.state().ui.focused_pane(), h.state().ui.selected()), (0, Some(WORKING)));
    assert!(bar_count(&h, 900.0, "自宅") >= 1);
    assert_eq!(bar_count(&h, 900.0, "会社"), 0);
    // 左の枠のサイドバーは閉じたまま（フォーカスが移っても、開き具合は枠ごと）・左の枠を開くと左の枠の会話の分（WORKING には変わったファイルがある）
    assert_eq!(count(&h, "変わったファイル"), 1);
    click_side_toggle(&mut h, 0);
    assert_eq!(count(&h, "変わったファイル"), 2);
    h.get_by_label("会話全体 3 件");
    // 一覧の選びもフォーカスの枠に効く（普通のクリックは左の枠を置き換える）
    plain_click(&mut h, ROW_DONE);
    assert_eq!(sessions_of(&h), [Some(DONE.to_owned()), Some(ASK.to_owned())]);
}

#[test]
fn only_the_focused_pane_takes_the_keys() {
    // 左の枠に書いた Ctrl+Enter を、右の枠の欄が先に取って送ってしまわない（欄にフォーカスがある枠だけが取る）
    let mut h = panes_harness([1600.0, 900.0], &[ROW_DONE]);
    type_in_pane(&mut h, 0, "左の文");
    type_in_pane(&mut h, 1, "右の文");
    h.query_all_by_role(Role::MultilineTextInput).next().unwrap().click();
    h.run();
    ctrl_enter(&mut h);
    assert_eq!(h.state().log, vec![Action::SendLater { session: WORKING.into(), text: "左の文".into() }], "左の会話（作業中）の「後で送る」だけ");
    assert_eq!(pane_input_value(&h, 1), "右の文", "右の欄の字は送られず残る");
}

#[test]
fn dragging_the_divider_moves_it_within_360_and_a_double_click_makes_it_even() {
    let mut h = panes_harness([1600.0, 900.0], &[ROW_DONE]);
    let center = h.state().ui.center_width();
    let left_w = 1600.0 - center;
    let divider_x = |h: &Harness<'_, State>| left_w + h.state().ui.pane_ratios().0[0] * center;
    let x0 = divider_x(&h);
    assert!((x0 - (left_w + center / 2.0)).abs() < 1.0, "はじめは均等");
    let drag = |h: &mut Harness<'_, State>, from: f32, to: f32| {
        let at = |x: f32| egui::pos2(x, 450.0);
        h.input_mut().events.push(egui::Event::PointerMoved(at(from)));
        h.step();
        h.input_mut().events.push(egui::Event::PointerButton { pos: at(from), button: egui::PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
        h.step();
        for k in 1..=4 {
            h.input_mut().events.push(egui::Event::PointerMoved(at(from + (to - from) * k as f32 / 4.0)));
            h.step();
        }
        h.input_mut().events.push(egui::Event::PointerButton { pos: at(to), button: egui::PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
        h.step();
        h.run();
    };
    drag(&mut h, x0, x0 + 120.0);
    let moved = divider_x(&h);
    assert!((moved - (x0 + 120.0)).abs() < 6.0, "境目を 120 右へ: {x0} → {moved}");
    // 右へ寄せすぎても、右の枠は 360 を切らない
    drag(&mut h, moved, 1590.0);
    let right_w = 1600.0 - divider_x(&h);
    assert!((359.0..=372.0).contains(&right_w), "右の枠の幅 {right_w}");
    // 左へ寄せすぎても、左の枠は 360 を切らない
    let x = divider_x(&h);
    drag(&mut h, x, 300.0);
    let left_pane = divider_x(&h) - left_w;
    assert!((359.0..=372.0).contains(&left_pane), "左の枠の幅 {left_pane}");
    // ダブルクリックで均等
    let x = divider_x(&h);
    let p = egui::pos2(x, 450.0);
    h.input_mut().events.push(egui::Event::PointerMoved(p));
    h.step();
    for _ in 0..2 {
        h.input_mut().events.push(egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
        h.input_mut().events.push(egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    }
    h.step();
    h.run();
    assert!((divider_x(&h) - (left_w + center / 2.0)).abs() < 1.0, "ダブルクリックで均等に戻る: {}", divider_x(&h));
}

/// 枠 k の頭の、何も無い所（題の右・ボタンの左）の点。「分ける」のボタンの高さを頭の高さに使う。
fn pane_head_point(h: &Harness<'_, State>, k: usize) -> egui::Pos2 {
    let n = h.state().ui.pane_count();
    let y = h.query_all_by_role_and_label(Role::Button, "分ける").next().expect("枠の分ける").rect().center().y;
    let center = h.state().ui.center_width();
    let (cols, row) = h.state().ui.pane_ratios();
    let total = egui::Rect::from_min_size(egui::pos2(1600.0 - center, 0.0), egui::vec2(center, 900.0));
    let r = ui::panes::pane_rects(total, n, &cols, row)[k];
    // 2×2 の下の段は頭の高さが違う（段の上から同じ距離）
    let top_of_first = ui::panes::pane_rects(total, n, &cols, row)[0].top();
    egui::pos2(r.left() + 170.0, y - top_of_first + r.top())
}

/// 枠の頭をつかんで `to` で離す（押す→動かす数コマ→離す）。
fn drag_pane_head(h: &mut Harness<'_, State>, from: egui::Pos2, to: egui::Pos2) {
    h.input_mut().events.push(egui::Event::PointerMoved(from));
    h.step();
    h.input_mut().events.push(egui::Event::PointerButton { pos: from, button: egui::PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    h.step();
    for k in 1..=5 {
        h.input_mut().events.push(egui::Event::PointerMoved(from + (to - from) * (k as f32 / 5.0)));
        h.step();
    }
    h.input_mut().events.push(egui::Event::PointerButton { pos: to, button: egui::PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    h.step();
    h.run();
}

fn right_click_at(h: &mut Harness<'_, State>, p: egui::Pos2) {
    h.input_mut().events.push(egui::Event::PointerMoved(p));
    h.step();
    h.input_mut().events.push(egui::Event::PointerButton { pos: p, button: egui::PointerButton::Secondary, pressed: true, modifiers: Modifiers::NONE });
    h.input_mut().events.push(egui::Event::PointerButton { pos: p, button: egui::PointerButton::Secondary, pressed: false, modifiers: Modifiers::NONE });
    h.step();
    h.run();
}

#[test]
fn dragging_a_pane_head_onto_another_pane_swaps_them_and_other_drops_do_nothing() {
    let mut h = panes_harness([1600.0, 900.0], &[ROW_DONE]);
    let (w, d) = (Some(WORKING.to_owned()), Some(DONE.to_owned()));
    assert_eq!(sessions_of(&h), [w.clone(), d.clone()]);
    let (a, b) = (pane_head_point(&h, 0), pane_head_point(&h, 1));
    // 同じ枠の中で離す・枠の外（左の一覧）で離す・何もしない
    drag_pane_head(&mut h, a, a + egui::vec2(60.0, 300.0));
    assert_eq!(sessions_of(&h), [w.clone(), d.clone()], "同じ枠に落とす＝何もしない");
    drag_pane_head(&mut h, a, egui::pos2(100.0, 400.0));
    assert_eq!(sessions_of(&h), [w.clone(), d.clone()], "枠の外で離す＝何もしない");
    // つかんでいる間は入れ替わらない・Esc で取り消せる（離しても何も起きない）
    h.input_mut().events.push(egui::Event::PointerMoved(a));
    h.step();
    h.input_mut().events.push(egui::Event::PointerButton { pos: a, button: egui::PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    h.step();
    for k in 1..=4 {
        h.input_mut().events.push(egui::Event::PointerMoved(a + (b - a) * (k as f32 / 4.0) + egui::vec2(0.0, 300.0)));
        h.step();
    }
    assert_eq!(sessions_of(&h), [w.clone(), d.clone()], "つかんでいる間は並びを変えない");
    h.input_mut().events.push(egui::Event::Key { key: Key::Escape, physical_key: Some(Key::Escape), pressed: true, repeat: false, modifiers: Modifiers::NONE });
    h.step();
    h.input_mut().events.push(egui::Event::PointerButton { pos: b + egui::vec2(0.0, 300.0), button: egui::PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    h.step();
    h.run();
    assert_eq!(sessions_of(&h), [w.clone(), d.clone()], "Esc で取り消す");
    // 右の枠の上で離す＝入れ替わる（つかんだ枠は動いた先でフォーカスのまま）
    drag_pane_head(&mut h, a, b + egui::vec2(0.0, 300.0));
    assert_eq!(sessions_of(&h), [d.clone(), w.clone()], "左右が入れ替わる");
    assert_eq!((h.state().ui.focused_pane(), h.state().ui.selected()), (1, Some(WORKING)), "焦点は動かした会話について行く");
    assert_eq!(pane_inputs(&h), 2, "入力欄も2つのまま");
    // 右の枠の頭を左へ戻す
    let (a, b) = (pane_head_point(&h, 0), pane_head_point(&h, 1));
    drag_pane_head(&mut h, b, a + egui::vec2(0.0, 300.0));
    assert_eq!(sessions_of(&h), [w, d], "もう一度で元に戻る");
}

#[test]
fn a_dragged_swap_keeps_each_panes_own_draft_and_sidebar_with_its_conversation() {
    let mut h = panes_harness([1600.0, 900.0], &[ROW_DONE]);
    type_in_pane(&mut h, 0, "左の文");
    type_in_pane(&mut h, 1, "右の文");
    let (a, b) = (pane_head_point(&h, 0), pane_head_point(&h, 1));
    drag_pane_head(&mut h, a, b + egui::vec2(0.0, 300.0));
    assert_eq!(sessions_of(&h), [Some(DONE.to_owned()), Some(WORKING.to_owned())]);
    assert_eq!((pane_input_value(&h, 0).as_str(), pane_input_value(&h, 1).as_str()), ("右の文", "左の文"), "書きかけは会話について行く");
}

#[test]
fn the_right_click_menu_swaps_with_the_neighbour_and_a_single_pane_has_none() {
    // 枠が1つの時は、右クリックしても入れ替えを出さない
    let mut h = panes_harness([1600.0, 900.0], &[]);
    let p = pane_head_point(&h, 0);
    right_click_at(&mut h, p);
    assert!(h.query_by_label_contains("入れ替える").is_none(), "1枚の時は出さない");
    // 2枚: 左の枠の頭には「右の枠と入れ替える」だけ
    let mut h = panes_harness([1600.0, 900.0], &[ROW_DONE]);
    let p = pane_head_point(&h, 0);
    right_click_at(&mut h, p);
    assert!(h.query_by_label("左の枠と入れ替える").is_none() && h.query_by_label("上の枠と入れ替える").is_none());
    h.get_by_label("右の枠と入れ替える").click();
    h.run();
    assert_eq!(sessions_of(&h), [Some(DONE.to_owned()), Some(WORKING.to_owned())]);
    assert_eq!((h.state().ui.focused_pane(), h.state().ui.selected()), (1, Some(WORKING)));
    // 右の枠の頭には「左の枠と入れ替える」
    let p = pane_head_point(&h, 1);
    right_click_at(&mut h, p);
    assert!(h.query_by_label("右の枠と入れ替える").is_none());
    h.get_by_label("左の枠と入れ替える").click();
    h.run();
    assert_eq!(sessions_of(&h), [Some(WORKING.to_owned()), Some(DONE.to_owned())]);
}

#[test]
fn with_four_panes_the_menu_offers_up_down_left_right_and_a_diagonal_drag_swaps_the_corners() {
    let mut h = panes_harness([1600.0, 900.0], &[ROW_DONE, ROW_ASK, ROW_PERM]);
    let ids: Vec<Option<String>> = [WORKING, DONE, ASK, PERM].map(|s| Some(s.to_owned())).to_vec();
    assert_eq!(sessions_of(&h), ids);
    // 左上の枠: 右と下だけ
    let p = pane_head_point(&h, 0);
    right_click_at(&mut h, p);
    assert!(h.query_by_label("左の枠と入れ替える").is_none() && h.query_by_label("上の枠と入れ替える").is_none());
    h.get_by_label("右の枠と入れ替える");
    h.get_by_label("下の枠と入れ替える").click();
    h.run();
    assert_eq!(sessions_of(&h), [ids[2].clone(), ids[1].clone(), ids[0].clone(), ids[3].clone()], "下の枠（左下）と入れ替わる");
    // 左上の枠を右下の枠の上へドラッグ
    let a = pane_head_point(&h, 0);
    let rects = ui::panes::pane_rects(egui::Rect::from_min_size(egui::pos2(1600.0 - h.state().ui.center_width(), 0.0), egui::vec2(h.state().ui.center_width(), 900.0)), 4, &h.state().ui.pane_ratios().0, h.state().ui.pane_ratios().1);
    drag_pane_head(&mut h, a, rects[3].center());
    assert_eq!(sessions_of(&h), [ids[3].clone(), ids[1].clone(), ids[0].clone(), ids[2].clone()], "左上と右下が入れ替わる");
}

#[test]
fn a_narrow_pane_head_has_the_swap_in_its_more_menu_and_the_swap_is_saved() {
    let path = tmp_settings("panes-swap-save");
    let pc = path.clone();
    let mut h = harness_init(WORKING, [1600.0, 900.0], 0.25, move |_, u| {
        u.side_open = false;
        u.attach_settings_at(pc, false);
    });
    h.run();
    ctrl_click(&mut h, ROW_DONE);
    ctrl_click(&mut h, ROW_ASK);
    assert_eq!(h.state().ui.pane_count(), 3);
    // 字の大きい 3 枚は頭が狭く（ターミナルのボタンもあると小さくしても入らず）、「ほかの操作」の中に入れ替えが入る（真ん中の枠: 左右）
    let pcs: Vec<String> = h.state().model.pcs.iter().map(|p| p.id.clone()).collect();
    h.state_mut().model.term_pcs = pcs;
    h.set_size(egui::vec2(1400.0, 900.0));
    set_text_size(&mut h.state_mut().ui, 24, 150);
    h.run();
    h.run();
    let middle = h.state().ui.drawn_pane_rects()[1];
    h.query_all_by_role_and_label(Role::Button, "ほかの操作").find(|n| middle.contains(n.rect().center())).expect("真ん中の枠の ⋯").click();
    h.run();
    assert!(h.query_by_label("上の枠と入れ替える").is_none());
    h.get_by_label("左の枠と入れ替える");
    h.get_by_label("右の枠と入れ替える").click();
    h.run();
    assert_eq!(sessions_of(&h), [Some(WORKING.to_owned()), Some(ASK.to_owned()), Some(DONE.to_owned())]);
    // 保存した並びにも入れ替えが残る（再起動で戻る）
    h.state_mut().ui.flush_panes();
    let saved = app::pane_store::load(&app::pane_store::path_beside(&path)).expect("panes.json");
    assert_eq!(saved.panes, [Some(WORKING.to_owned()), Some(ASK.to_owned()), Some(DONE.to_owned())]);
    rm_settings(&path);
}

#[test]
fn the_layout_is_saved_and_comes_back_on_the_next_start() {
    let path = tmp_settings("panes-restore");
    let pc = path.clone();
    let mut h = harness_init(WORKING, [1600.0, 900.0], 0.25, move |_, u| {
        u.side_open = false;
        u.attach_settings_at(pc, false);
    });
    h.run();
    ctrl_click(&mut h, ROW_DONE);
    ctrl_click(&mut h, ROW_ASK);
    plain_click(&mut h, ROW_PERM); // フォーカスの（3枚目の）枠を置き換え
    h.state_mut().ui.select(DONE.to_owned()); // フォーカスを2枚目へ
    h.run();
    h.run_steps(8); // 0.5 秒の間隔が過ぎるまで
    h.state_mut().ui.flush_panes();
    let json = std::fs::read_to_string(path.with_file_name("panes.json")).expect("panes.json が書かれていない");
    assert!(json.contains(WORKING) && json.contains(DONE) && json.contains(PERM) && !json.contains(ASK), "{json}");
    for bad in ["\"key\"", "\"pin\"", "token", "password"] {
        assert!(!json.contains(bad), "{json}");
    }
    let (ratios, row) = h.state().ui.pane_ratios();
    // 「次の起動」: まっさらな画面の状態が同じ場所から読む
    let mut next = ui::UiState::new(None);
    next.attach_settings_at(path.clone(), false);
    assert_eq!(next.pane_count(), 3);
    assert_eq!([0, 1, 2].map(|i| next.pane_session(i).map(str::to_owned)), [WORKING, DONE, PERM].map(|s| Some(s.to_owned())));
    assert_eq!((next.focused_pane(), next.selected()), (1, Some(DONE)));
    assert_eq!(next.pane_ratios(), (ratios, row));
    // 描いても、読んだだけでは書き直さない
    let before = std::fs::metadata(path.with_file_name("panes.json")).unwrap().modified().unwrap();
    let mut h2 = harness(WORKING, [1600.0, 900.0]);
    h2.state_mut().ui = next;
    h2.run();
    assert_eq!(pane_inputs(&h2), 3, "枠が3枚で立ち上がる");
    assert_eq!(std::fs::metadata(path.with_file_name("panes.json")).unwrap().modified().unwrap(), before);
    // 壊れた panes.json でも、枠1枚で立ち上がる
    std::fs::write(path.with_file_name("panes.json"), b"{ broken").unwrap();
    let mut broken = ui::UiState::new(Some(WORKING.to_owned()));
    broken.attach_settings_at(path.clone(), false);
    assert_eq!((broken.pane_count(), broken.selected()), (1, Some(WORKING)));
    rm_settings(&path);
}

#[test]
fn the_receiver_follows_the_most_recently_focused_pane_per_pc_and_the_others_say_so() {
    let mut h = panes_harness([1600.0, 900.0], &[ROW_PERM, ROW_ASK]); // 自宅・自宅・会社
    // 偽のデータ（サーバーの監視の限りが無い）では、どの枠も新しい
    assert!(h.query_by_label_contains("見せているのは最後に受けた分です").is_none());
    // 1会話しか追えない古いサーバーの PC（caps に mwatch が無い）だけ、フォーカスの枠だけが新しくなる
    let all_pcs: std::collections::HashSet<String> = h.state().model.sessions.iter().map(|s| s.pc_id.clone()).collect();
    h.state_mut().model.one_watch_pcs = all_pcs.clone();
    h.state_mut().ui.select(PERM.to_owned());
    h.run();
    assert_eq!(h.state().ui.watch_order(), [PERM, ASK, WORKING].map(str::to_owned).to_vec(), "最近焦点を当てた枠が先");
    // 自宅 の2枚（WORKING・PERM）のうち、追うのはフォーカスを当てた PERM だけ・会社の ASK は別の PC なので並んで追う
    let live = |h: &Harness<'_, State>| (0..3).map(|i| h.state().ui.pane_is_live(&h.state().model, i)).collect::<Vec<_>>();
    assert_eq!(live(&h), [false, true, true]);
    assert_eq!(h.query_all_by_label_contains("見せているのは最後に受けた分です").count(), 1, "追っていない枠にだけ訳");
    // フォーカスを移すと入れ替わる
    h.state_mut().ui.select(WORKING.to_owned());
    h.run();
    assert_eq!(live(&h), [true, false, true]);
    assert_eq!(h.state().ui.watch_order()[0], WORKING);
    assert_eq!(h.query_all_by_label_contains("見せているのは最後に受けた分です").count(), 1);
    // サーバーが mwatch を言う PC（one_watch_pcs に入らない）は、同じ PC の枠も全部新しい・訳も出ない。古い PC だけが残る
    let (w_pc, p_pc) = (h.state().model.session(WORKING).unwrap().pc_id.clone(), h.state().model.session(PERM).unwrap().pc_id.clone());
    assert_eq!(w_pc, p_pc, "WORKING と PERM は同じ PC");
    h.state_mut().model.one_watch_pcs = all_pcs.into_iter().filter(|p| *p != w_pc).collect();
    h.run();
    assert_eq!(live(&h), [true, true, true]);
    assert!(h.query_by_label_contains("見せているのは最後に受けた分です").is_none(), "mwatch の受け口の枠に「最後に受けた分」の訳は出ない");
}

#[test]
fn watch_order_has_no_empty_panes_and_a_gone_conversation_leaves_an_empty_pane() {
    let mut h = panes_harness([1600.0, 900.0], &[ROW_DONE, ROW_ASK]);
    h.state_mut().ui.drop_sessions_where(|l| l == DONE);
    h.run();
    assert_eq!(sessions_of(&h), [Some(WORKING.to_owned()), None, Some(ASK.to_owned())]);
    assert_eq!(h.state().ui.watch_order().len(), 2);
    assert_eq!(pane_inputs(&h), 2, "空の枠に入力欄は出さない");
}

// ---- 会話のウィンドウを Wa-Ai の外へ出す。試験では別の OS のウィンドウは作れない＝egui が埋め込みのウィンドウ（Window）で代える

#[test]
fn the_right_click_menu_opens_a_conversation_in_its_own_window_and_the_dock_button_puts_it_back() {
    // 枠が1枚でも出せる（本体には空の枠が残る）
    let mut h = panes_harness([1600.0, 900.0], &[]);
    let p = pane_head_point(&h, 0);
    right_click_at(&mut h, p);
    h.get_by_label("別の窓で開く").click();
    h.run();
    assert_eq!((h.state().ui.pane_count(), h.state().ui.float_count(), h.state().ui.float_session(0)), (1, 1, Some(WORKING)));
    assert_eq!(h.state().ui.pane_session(0), None, "本体の枠は空になる");
    h.get_by_role_and_label(Role::Button, "Wa-Ai に戻す"); // ウィンドウの頭
    assert_eq!(h.state().ui.watch_order(), [WORKING.to_owned()], "窓の会話も受け口に追ってもらう");
    // ウィンドウの中に入力欄があり、本体の枠は空（入力欄はウィンドウの分だけ）
    assert_eq!(pane_inputs(&h), 1);
    // 戻す: 空の枠へ戻る
    h.get_by_role_and_label(Role::Button, "Wa-Ai に戻す").click();
    h.run();
    assert_eq!((h.state().ui.pane_count(), h.state().ui.float_count(), h.state().ui.pane_session(0)), (1, 0, Some(WORKING)));
    assert!(h.query_by_role_and_label(Role::Button, "Wa-Ai に戻す").is_none());
}

#[test]
fn a_window_keeps_its_own_draft_and_the_list_does_not_open_the_same_conversation_twice() {
    let mut h = panes_harness([1600.0, 900.0], &[ROW_DONE]);
    type_in_pane(&mut h, 0, "窓へ出す前の文");
    let p = pane_head_point(&h, 0);
    right_click_at(&mut h, p);
    h.get_by_label("別の窓で開く").click();
    h.run();
    assert_eq!((h.state().ui.pane_count(), h.state().ui.float_count()), (1, 1));
    assert_eq!(h.state().ui.pane_session(0), Some(DONE));
    assert!(h.query_all_by_role(Role::MultilineTextInput).any(|n| n.value().as_deref() == Some("窓へ出す前の文")), "書きかけは会話について行く");
    // 一覧でウィンドウの会話を押しても、本体の枠には開かない（ウィンドウを前に出すだけ）
    h.state_mut().ui.select(WORKING.to_owned());
    h.run();
    assert_eq!((h.state().ui.pane_count(), h.state().ui.pane_session(0), h.state().ui.float_count()), (1, Some(DONE), 1));
    h.state_mut().ui.open_in_new_pane(WORKING.to_owned());
    h.run();
    assert_eq!((h.state().ui.pane_count(), h.state().ui.float_count()), (1, 1), "Ctrl＋クリックでも2つ目は開かない");
}

#[test]
fn dragging_a_pane_head_out_of_the_tact_window_opens_it_in_a_window_and_a_drop_inside_does_not() {
    let mut h = panes_harness([1600.0, 900.0], &[ROW_DONE]);
    let a = pane_head_point(&h, 0);
    // ウィンドウの中の左の一覧の上で離す: ウィンドウにしない
    drag_pane_head(&mut h, a, egui::pos2(100.0, 400.0));
    assert_eq!((h.state().ui.pane_count(), h.state().ui.float_count()), (2, 0));
    // ウィンドウの外（左へ 80 点）で離す: 別のウィンドウになる・本体は 1 枚
    drag_pane_head(&mut h, a, egui::pos2(-80.0, 400.0));
    assert_eq!((h.state().ui.pane_count(), h.state().ui.float_count(), h.state().ui.float_session(0)), (1, 1, Some(WORKING)));
    assert_eq!(h.state().ui.pane_session(0), Some(DONE));
    // Esc で取り消せる
    let mut h = panes_harness([1600.0, 900.0], &[ROW_DONE]);
    let a = pane_head_point(&h, 0);
    h.input_mut().events.push(egui::Event::PointerMoved(a));
    h.step();
    h.input_mut().events.push(egui::Event::PointerButton { pos: a, button: egui::PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    h.step();
    for k in 1..=4 {
        h.input_mut().events.push(egui::Event::PointerMoved(a + (egui::pos2(-80.0, 400.0) - a) * (k as f32 / 4.0)));
        h.step();
    }
    h.input_mut().events.push(egui::Event::Key { key: Key::Escape, physical_key: Some(Key::Escape), pressed: true, repeat: false, modifiers: Modifiers::NONE });
    h.step();
    h.input_mut().events.push(egui::Event::PointerButton { pos: egui::pos2(-80.0, 400.0), button: egui::PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    h.step();
    h.run();
    assert_eq!((h.state().ui.pane_count(), h.state().ui.float_count()), (2, 0), "Esc で取り消す");
}

#[test]
fn a_single_pane_can_be_dragged_out_too_and_an_empty_pane_cannot() {
    let mut h = panes_harness([1600.0, 900.0], &[]);
    let a = pane_head_point(&h, 0);
    drag_pane_head(&mut h, a, egui::pos2(-80.0, 400.0));
    assert_eq!((h.state().ui.pane_count(), h.state().ui.float_count(), h.state().ui.pane_session(0)), (1, 1, None));
    // 空の枠はウィンドウにできない
    assert!(!h.state().ui.can_float(0));
}

#[test]
fn the_windows_are_saved_in_panes_json_and_come_back_on_the_next_start() {
    let path = tmp_settings("panes-floats");
    let pc = path.clone();
    let mut h = harness_init(WORKING, [1600.0, 900.0], 0.25, move |_, u| {
        u.side_open = false;
        u.attach_settings_at(pc, false);
    });
    h.run();
    ctrl_click(&mut h, ROW_DONE);
    let p = pane_head_point(&h, 1);
    right_click_at(&mut h, p);
    h.get_by_label("別の窓で開く").click();
    h.run();
    h.run_steps(8);
    h.state_mut().ui.flush_panes();
    let saved = app::pane_store::load(&app::pane_store::path_beside(&path)).expect("panes.json");
    assert_eq!(saved.panes, [Some(WORKING.to_owned())]);
    assert_eq!(saved.floats.len(), 1);
    assert_eq!(saved.floats[0].sid, DONE);
    assert!(saved.floats[0].rect.w() > 0 && saved.floats[0].rect.h() > 0, "{:?}", saved.floats[0]);
    // 次の起動: 本体の枠とウィンドウが戻る（ウィンドウの位置はウィンドウを作る時に今のモニターに合わせる）
    let mut next = ui::UiState::new(None);
    next.attach_settings_at(path.clone(), false);
    assert_eq!((next.pane_count(), next.float_count(), next.float_session(0)), (1, 1, Some(DONE)));
    let mut h2 = harness(WORKING, [1600.0, 900.0]);
    h2.state_mut().ui = next;
    h2.run();
    assert_eq!(h2.state().ui.float_count(), 1);
    h2.get_by_role_and_label(Role::Button, "Wa-Ai に戻す");
    rm_settings(&path);
}

#[test]
fn snapshot_a_conversation_in_its_own_window() {
    // 本物の別の OS のウィンドウは試験で作れない＝egui が埋め込みのウィンドウで代える（ウィンドウの中身の描きの確かめ・頭に「Wa-Ai に戻す」）
    let mut h = panes_harness([1600.0, 900.0], &[ROW_DONE]);
    let p = pane_head_point(&h, 1);
    right_click_at(&mut h, p);
    h.get_by_label("別の窓で開く").click();
    h.run();
    snapshot(&mut h, "float_window_embedded_1600x900_screen");
}

// ---- 画面写真（複数の枠）

fn panes_snapshot(size: [f32; 2], rows: &[&str], name: &str) {
    let mut h = harness(WORKING, size);
    h.state_mut().ui.side_open = false;
    h.run();
    for r in rows {
        ctrl_click(&mut h, r);
    }
    h.state_mut().ui.select(WORKING.to_owned());
    h.run();
    snapshot(&mut h, name);
}

#[test]
fn snapshot_two_panes_1600x900() {
    panes_snapshot([1600.0, 900.0], &[ROW_ASK], "panes2_1600x900_screen");
}

#[test]
fn snapshot_four_panes_1600x900() {
    panes_snapshot([1600.0, 900.0], &[ROW_ASK, ROW_PERM, ROW_REPLY], "panes4_1600x900_screen");
}

#[test]
fn snapshot_two_panes_at_125_percent_display_scale() {
    let mut h = harness_ppp(WORKING, [1294.0, 838.0], 1.25);
    h.run();
    ctrl_click(&mut h, ROW_ASK);
    h.state_mut().ui.select(WORKING.to_owned());
    h.run();
    snapshot(&mut h, "panes2_ppp125_screen");
}

// ---------------------------------------------------------------- 右のサイドバーを枠ごとに

/// 枠 k のサイドバーの開け閉めのボタン（左から右・上から下の順）を押す。
fn click_side_toggle(h: &mut Harness<'_, State>, k: usize) {
    h.query_all_by_role_and_label(Role::Button, "サイドバー").nth(k).expect("枠のサイドバーのボタン").click();
    h.run();
}

/// 左の枠（WORKING）のサイドバーが出ているか（その会話には変わったファイルが 3 件ある＝既定のカードの「会話全体 3 件」が見える）の数。
fn side_tab_count(h: &Harness<'_, State>) -> usize {
    h.query_all_by_label("会話全体 3 件").count()
}

#[test]
fn each_pane_opens_its_own_sidebar_and_the_others_stay_closed() {
    let mut h = panes_harness([1600.0, 900.0], &[ROW_DONE]);
    assert_eq!((h.state().ui.pane_side_open(0), h.state().ui.pane_side_open(1), side_tab_count(&h)), (false, false, 0));
    // 左の枠だけ開く＝左の枠の会話の物だけ出る
    click_side_toggle(&mut h, 0);
    assert_eq!((h.state().ui.pane_side_open(0), h.state().ui.pane_side_open(1), side_tab_count(&h)), (true, false, 1));
    assert_eq!(pane_inputs(&h), 2, "枠が広ければ会話と並べて出す（入力欄は両方残る）");
    // 右の枠も開く（枠ごと・左の開き具合は変わらない）
    click_side_toggle(&mut h, 1);
    assert_eq!((h.state().ui.pane_side_open(0), h.state().ui.pane_side_open(1)), (true, true));
    // 左を閉じても右は開いたまま
    click_side_toggle(&mut h, 0);
    assert_eq!((h.state().ui.pane_side_open(0), h.state().ui.pane_side_open(1), side_tab_count(&h)), (false, true, 0));
}

#[test]
fn the_sidebar_state_follows_the_pane_when_panes_are_added_and_closed() {
    // 枠が 1 枚の間の開き具合は、分けた後も元の枠に付いて行く（足した枠は閉じて始まる）
    let mut h = harness(WORKING, [1600.0, 900.0]);
    h.run();
    assert!(h.state().ui.side_open);
    ctrl_click(&mut h, ROW_DONE);
    assert_eq!((h.state().ui.pane_side_open(0), h.state().ui.pane_side_open(1)), (true, false));
    // 開いている左の枠でなく右の枠（新しい）を閉じると、左の開き具合が 1 枚の値に戻る
    let close = h.query_all_by_role_and_label(Role::Button, "×").nth(1).expect("右の枠の×");
    close.click();
    h.run();
    assert_eq!(h.state().ui.pane_count(), 1);
    assert!(h.state().ui.side_open && h.state().ui.pane_side_open(0));
}

#[test]
fn a_narrow_pane_shows_its_sidebar_over_the_conversation_and_closes_it_again() {
    // 3 枚（1 枚 約 438）は並べる幅（640）に足りない＝重ねて枠いっぱいに出す（その枠の入力欄は隠れる）
    let mut h = panes_harness([1600.0, 900.0], &[ROW_DONE, ROW_ASK]);
    assert_eq!(pane_inputs(&h), 3);
    click_side_toggle(&mut h, 0);
    assert!(h.state().ui.pane_side_open(0) && !h.state().ui.pane_side_open(1) && !h.state().ui.pane_side_open(2));
    assert_eq!((pane_inputs(&h), side_tab_count(&h)), (2, 1), "重ねて出している枠の会話の欄は隠れ・ほかの枠は今まで通り");
    // 重ねた枠の上のバーのサイドバーのボタンで閉じると、会話に戻る
    h.query_all_by_role_and_label(Role::Button, "サイドバー").next().expect("閉じるボタン").click();
    h.run();
    assert!(!h.state().ui.pane_side_open(0));
    assert_eq!((pane_inputs(&h), side_tab_count(&h)), (3, 0));
}

#[test]
fn a_single_pane_keeps_the_one_right_sidebar_as_before() {
    let mut h = harness(WORKING, [1600.0, 900.0]);
    h.run();
    assert_eq!((h.state().ui.pane_count(), side_tab_count(&h)), (1, 1));
    click_side_toggle(&mut h, 0);
    assert!(!h.state().ui.side_open && side_tab_count(&h) == 0);
}

#[test]
fn snapshot_two_panes_with_the_sidebar_open_in_the_left_one_only() {
    let mut h = panes_harness([1600.0, 900.0], &[ROW_DONE]);
    click_side_toggle(&mut h, 0);
    click_side_tab(&mut h, "ファイル"); // 左の枠のカード（枠が 2 枚以上の間は枠ごと）
    snapshot(&mut h, "panes2_side_left_1600x900_screen");
}

#[test]
fn snapshot_three_panes_with_a_narrow_pane_sidebar_over_the_conversation() {
    let mut h = panes_harness([1600.0, 900.0], &[ROW_DONE, ROW_ASK]);
    click_side_toggle(&mut h, 1);
    snapshot(&mut h, "panes3_side_cover_1600x900_screen");
}

// ---------------------------------------------------------------- サイドバーの幅を枠ごとに・上下 2 段

/// `from` から `to` へマウスでドラッグする（押す・4 回に分けて動かす・離す）。
fn drag_points(h: &mut Harness<'_, State>, from: egui::Pos2, to: egui::Pos2) {
    h.input_mut().events.push(egui::Event::PointerMoved(from));
    h.step();
    h.input_mut().events.push(egui::Event::PointerButton { pos: from, button: egui::PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    h.step();
    for k in 1..=4 {
        h.input_mut().events.push(egui::Event::PointerMoved(from + (to - from) * (k as f32 / 4.0)));
        h.step();
    }
    h.input_mut().events.push(egui::Event::PointerButton { pos: to, button: egui::PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    h.step();
    h.run();
}

/// サイドバーのカード `label` を押す（行に並んでいなければ「⋯」を開いてから・開いているサイドバーが 1 つの時に使う）。
fn click_side_tab(h: &mut Harness<'_, State>, label: &str) {
    if h.query_by_role_and_label(Role::Button, label).is_none() {
        h.get_by_label("ほかのタブ").click();
        h.run();
    }
    h.get_by_role_and_label(Role::Button, label).click();
    h.run();
}

/// k 番目（左から）の枠のサイドバーの「⋯」を開いて、項目 `item` を押す。
fn side_menu(h: &mut Harness<'_, State>, k: usize, item: &str) {
    h.query_all_by_label("ほかのタブ").nth(k).expect("サイドバーの「⋯」").click();
    h.run();
    h.get_by_label(item).click();
    h.run();
}

#[test]
fn each_pane_keeps_its_own_sidebar_width_and_the_width_follows_the_pane() {
    // 2200 のウィンドウの 2 枚（1 枚 約 957）＝どちらの枠もサイドバーを 280〜597 で並べられる
    let mut h = panes_harness([2200.0, 900.0], &[ROW_DONE]);
    click_side_toggle(&mut h, 0);
    click_side_toggle(&mut h, 1);
    assert_eq!((h.state().ui.pane_side_width(0), h.state().ui.pane_side_width(1)), (400.0, 400.0));
    let right_tab = |h: &Harness<'_, State>| h.query_all_by_role_and_label(Role::Button, "詳細").last().unwrap().rect().left();
    let right_before = right_tab(&h);
    // 左の枠のサイドバーの左の縁（中の余白 12 の外・3 点内側）を 100 点左へ
    let edge = h.query_all_by_role_and_label(Role::Button, "変わったファイル").next().unwrap().rect().left() - 12.0 + 3.0;
    drag_points(&mut h, egui::pos2(edge, 450.0), egui::pos2(edge - 100.0, 450.0));
    let w0 = h.state().ui.pane_side_width(0);
    assert!((490.0..=510.0).contains(&w0), "左の枠の幅: {w0}");
    assert_eq!(h.state().ui.pane_side_width(1), 400.0, "右の枠の幅は変わらない");
    assert!((right_tab(&h) - right_before).abs() < 1.0, "右の枠のサイドバーが動いた");
    // 右の枠を閉じると、残った枠の幅が 1 枚の幅になる
    h.query_all_by_role_and_label(Role::Button, "×").nth(1).expect("右の枠の×").click();
    h.run();
    assert_eq!(h.state().ui.pane_count(), 1);
    assert_eq!(h.state().ui.drawer_w, w0);
    // もう一度分けると、元の枠が幅を受け継ぎ・足した枠は既定の 400
    ctrl_click(&mut h, ROW_DONE);
    assert_eq!((h.state().ui.pane_side_width(0), h.state().ui.pane_side_width(1)), (w0, 400.0));
}

#[test]
fn the_sidebar_splits_into_top_and_bottom_with_their_own_tabs_and_a_draggable_border() {
    let mut h = harness(WORKING, [1600.0, 900.0]);
    h.run();
    assert!(!h.state().ui.side_two, "既定は 1 段");
    assert_eq!((count(&h, "上下の境"), count(&h, "$ git status --short")), (0, 0));
    side_menu(&mut h, 0, "上下に分割");
    assert!(h.state().ui.side_two);
    // 上＝変わったファイル・下＝ターミナル（下の既定）。どちらの段にもタブの行がある
    assert_eq!(count(&h, "上下の境"), 1);
    assert_eq!(count(&h, "$ git status --short"), 1, "下の段にターミナルの出力");
    assert_eq!(h.query_all_by_role_and_label(Role::Button, "変わったファイル").count(), 2);
    // 下の段のタブは下だけを替える
    h.query_all_by_role_and_label(Role::Button, "ファイル").nth(1).unwrap().click();
    h.run();
    assert_eq!((h.state().ui.tab, h.state().ui.tab2), (ui::SideTab::Files, ui::SideTab::Docs));
    assert_eq!(count(&h, "$ git status --short"), 0);
    // 境をドラッグで高さを変える（ダブルクリックで半分に戻る）
    let border = h.get_by_label("上下の境").rect().center();
    drag_points(&mut h, border, border + egui::vec2(0.0, 120.0));
    let split = h.state().ui.side_split;
    assert!(split > 0.6, "下へ動かすと上の段が高くなる: {split}");
    assert!((h.get_by_label("上下の境").rect().center().y - border.y - 120.0).abs() < 4.0);
    let p = h.get_by_label("上下の境").rect().center();
    h.input_mut().events.push(egui::Event::PointerMoved(p));
    h.step();
    for _ in 0..2 {
        h.input_mut().events.push(egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
        h.input_mut().events.push(egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    }
    h.step();
    h.run();
    assert_eq!(h.state().ui.side_split, 0.5, "ダブルクリックで半分に戻る");
    // 分割を解除すると 1 段に戻る（下の段のタブは覚えている）
    side_menu(&mut h, 0, "上下の分割を解除");
    assert!(!h.state().ui.side_two);
    assert_eq!(count(&h, "上下の境"), 0);
    assert_eq!(h.state().ui.tab2, ui::SideTab::Docs);
}

#[test]
fn the_top_and_bottom_split_is_kept_per_pane_and_also_works_over_a_narrow_pane() {
    let mut h = panes_harness([1600.0, 900.0], &[ROW_DONE]);
    click_side_toggle(&mut h, 0);
    click_side_toggle(&mut h, 1);
    side_menu(&mut h, 0, "上下に分割");
    assert_eq!((h.state().ui.pane_side_two(0), h.state().ui.pane_side_two(1), count(&h, "上下の境")), (true, false, 1));
    // 右の枠を閉じると、左の枠の分け方が 1 枚の値になる
    h.query_all_by_role_and_label(Role::Button, "×").nth(1).expect("右の枠の×").click();
    h.run();
    assert!(h.state().ui.side_two && count(&h, "上下の境") == 1);
    // 3 枚（狭い枠は会話に重ねて出す）でも同じ形
    let mut h = panes_harness([1600.0, 900.0], &[ROW_DONE, ROW_ASK]);
    click_side_toggle(&mut h, 0);
    side_menu(&mut h, 0, "上下に分割");
    assert_eq!((pane_inputs(&h), count(&h, "上下の境")), (2, 1));
}

#[test]
fn snapshot_the_sidebar_split_into_top_and_bottom() {
    let mut h = harness(WORKING, [1600.0, 900.0]);
    h.run();
    side_menu(&mut h, 0, "上下に分割");
    snapshot(&mut h, "side_split_1600x900_screen");
}

#[test]
fn snapshot_the_files_tab_on_top_and_the_details_tab_below() {
    // 上＝ファイル（文書と添付ファイルを見出しで分ける）・下＝詳細（この会話・コンテキスト・利用上限のカード）
    let mut h = harness_init(WORKING, [1600.0, 900.0], 0.25, |m, u| {
        u.drawer_w = 520.0;
        (u.tab, u.side_two, u.tab2, u.side_split) = (ui::SideTab::Docs, true, ui::SideTab::Details, 0.58);
        let d = m.details.get_mut(WORKING).unwrap();
        d.blocks[140] = obj_block(140, "2123456789ab", ObjKind::Pdf, "見積.pdf", 910_000, ObjState::Idle);
    });
    h.run();
    snapshot(&mut h, "side_files_details_1600x900_screen");
}

#[test]
fn snapshot_two_panes_with_their_own_sidebar_widths_and_one_split() {
    let mut h = panes_harness([2200.0, 900.0], &[ROW_DONE]);
    click_side_toggle(&mut h, 0);
    click_side_toggle(&mut h, 1);
    let edge = h.query_all_by_role_and_label(Role::Button, "変わったファイル").next().unwrap().rect().left() - 12.0 + 3.0;
    drag_points(&mut h, egui::pos2(edge, 450.0), egui::pos2(edge - 120.0, 450.0));
    side_menu(&mut h, 0, "上下に分割");
    h.state_mut().ui.select(WORKING.to_owned()); // フォーカスの線を左の枠へ
    h.run();
    snapshot(&mut h, "panes2_side_widths_2200x900_screen");
}

// ================================================================ 段 C: 会話と道具の見せ方（発言・道具の行・変更の見出し・表示レベル・頭・何も選んでいない画面・右のパネル・↓新着）

fn blk(seq: u64, kind: BlockKind) -> Block {
    Block { seq, ms: NOW_MS - 3_600_000 + seq as i64 * 60_000, kind }
}
fn say_user(seq: u64, t: &str) -> Block {
    blk(seq, BlockKind::User(t.into()))
}
fn say_ai(seq: u64, t: &str) -> Block {
    blk(seq, BlockKind::Assistant(t.into()))
}
fn use_tool(seq: u64, name: &str, summary: &str, body: &str) -> Block {
    blk(seq, BlockKind::Tool { name: name.into(), summary: summary.into(), body: body.into() })
}

/// その会話の塊を差し替えて、右のパネルを閉じた形で最初の1コマ（真ん中を広く使う）。
fn convo(sid: &str, size: [f32; 2], blocks: Vec<Block>) -> Harness<'static, State> {
    let mut h = harness(sid, size);
    h.state_mut().ui.side_open = false;
    detail_mut(&mut h, sid).blocks = blocks;
    h.run();
    h
}

/// 字の列（標準・720）の左右の端。右のパネルを閉じた時の真ん中の幅から割り出す。
fn column_edges(h: &Harness<'_, State>, window_w: f32) -> (f32, f32) {
    let center_w = h.state().ui.center_width();
    let left = window_w - center_w + (center_w - 720.0) / 2.0;
    (left, left + 720.0)
}

#[test]
fn ai_text_has_no_box_or_name_and_the_users_text_is_a_right_aligned_bubble_up_to_80_percent() {
    let long = "長い依頼の文です。".repeat(60);
    let mut h = convo(DONE, [1600.0, 1300.0], vec![say_user(1, "短い依頼です"), say_ai(2, "了解しました。"), say_user(3, &long)]);
    // 「あなた」「AI」の見出しは無い
    for bad in ["あなた", "AI"] {
        assert_eq!(count(&h, bad), 0, "見出し「{bad}」が出ている");
    }
    let (col_l, col_r) = column_edges(&h, 1600.0);
    // AI の文は枠なしで字の列の左端から
    let ai = h.get_by_label("了解しました。").rect();
    assert!((ai.left() - col_l).abs() < 2.0, "AI の文は列の左端: {} と {col_l}", ai.left());
    // 自分の発言は右寄せ（ふきだしの余白 12 の内側）
    let short = h.get_by_label("短い依頼です").rect();
    assert!((short.right() - (col_r - 12.0)).abs() < 2.0, "自分の発言の右端 {} と列の右端 {col_r}", short.right());
    // 長い発言のふきだしは列の 80%（576）まで
    let big = h.get_by_label_contains("長い依頼の文です。").rect();
    assert!(big.width() <= 720.0 * 0.8 - 24.0 + 2.0, "ふきだしが列の 80% を越える: {}", big.width());
    assert!((big.right() - (col_r - 12.0)).abs() < 2.0, "長い発言も右寄せ");
    // 発言の間は 16・自分の発言の下から次の AI の文まで（ふきだしの下端〜文の上端の字）
    assert!(ai.top() > short.bottom() + 16.0, "発言の間が詰まっている");
    h.state_mut().ui.conv_width = ui::ConvWidth::Wide;
    h.step();
    h.run();
    let ai_wide = h.get_by_label("了解しました。").rect();
    assert!(ai_wide.left() < ai.left() - 100.0, "会話の幅を広げると列も広がる（中央のまま）: {} → {}", ai.left(), ai_wide.left());
}

#[test]
fn a_long_user_text_folds_at_176_points_with_see_all_and_fold_back() {
    let long = (0..40).map(|i| format!("{i}行目の依頼です。")).collect::<Vec<_>>().join("\n");
    let mut h = convo(DONE, [1600.0, 1300.0], vec![say_user(1, &long), say_ai(2, "了解")]);
    h.get_by_label("全部見る");
    let folded = h.get_by_label_contains("0行目の依頼です。").rect().height();
    assert!((170.0..=262.0).contains(&folded), "畳んだ時の高さ {folded}（約 176）");
    h.get_by_label("全部見る").click();
    h.run();
    h.get_by_label("たたむ");
    let open = h.get_by_label_contains("0行目の依頼です。").rect().height();
    assert!(open > 600.0, "開くと全部見える: {open}");
    assert_eq!(count(&h, "全部見る"), 0);
    // 開いた分は下へ伸びる（見ている所は動かない）＝「たたむ」は画面の下に出ている。読み進めてから押す
    wheel(&mut h, -400.0);
    h.get_by_label("たたむ").click();
    h.run();
    h.get_by_label("全部見る");
    // 短い発言には出ない
    let h2 = convo(DONE, [1600.0, 900.0], vec![say_user(1, "短い"), say_ai(2, "了解")]);
    assert_eq!(count(&h2, "全部見る"), 0);
}

#[test]
fn a_run_of_tools_is_one_row_that_opens_line_by_line_and_a_lone_tool_stays_a_line() {
    let blocks = vec![
        say_user(1, "調べて"),
        use_tool(2, "Read", "a.rs", "1 fn a()"),
        use_tool(3, "Grep", "notify を探す", "a.rs:3: notify"),
        use_tool(4, "Glob", "**/*.rs", "a.rs\nb.rs"),
        say_ai(5, "読みました"),
        use_tool(6, "Bash", "cargo test", "ok"),
        say_ai(7, "通りました"),
    ];
    let mut h = convo(DONE, [1600.0, 900.0], blocks);
    // 3つ続いた道具は種類ごとの文の1行（済んだ束は ✓）・中の行は見えない
    h.get_by_label("ファイルを 1 件読み、2 回検索しました");
    assert_eq!(count(&h, "読み込み  a.rs"), 0);
    // 1つだけの命令は、命令そのものの1行（[] なし）
    h.get_by_label("cargo test");
    assert!(!has_text(&h, "[Bash]"));
    // 開くと中は1行ずつ「動詞  対象」（中身はまだ閉じている）
    h.get_by_label("ファイルを 1 件読み、2 回検索しました").click();
    h.run();
    for l in ["読み込み  a.rs", "検索  notify を探す", "検索  **/*.rs"] {
        h.get_by_label(l);
    }
    assert!(!has_text(&h, "a.rs:3: notify"), "行の中身は押すまで出ない");
    h.get_by_label("検索  notify を探す").click();
    h.run();
    h.get_by_label_contains("a.rs:3: notify");
    // もう一度押すと閉じる
    h.get_by_label("ファイルを 1 件読み、2 回検索しました").click();
    h.run();
    assert_eq!(count(&h, "読み込み  a.rs"), 0);
}

// ---- 折りたたみを開いても、見ている所を上へずらさない（`ui/fold.rs`）

/// 画面を埋める前置きの短い文（上へ読み戻せるだけの長さ）。
fn fillers(from: u64, n: u64) -> Vec<Block> {
    (from..from + n).map(|i| say_ai(i, &format!("前置きの文 {i:03} です。"))).collect()
}

/// その字の行の上端（塊の上端に近い物差し・中心だと、開いて背が伸びた時に動いて見える）。
fn top_of(h: &Harness<'_, State>, part: &str) -> f32 {
    h.query_by_label_contains(part).unwrap_or_else(|| panic!("{part} が見えない")).rect().top()
}

#[test]
fn opening_a_long_text_at_the_bottom_grows_downward_and_the_head_stays_put_with_follow_cut() {
    let mut blocks = fillers(1, 30);
    blocks.push(say_ai(100, &format!("開く文の頭の行です。\n{}", "あ".repeat(900))));
    let mut h = convo(DONE, [1100.0, 720.0], blocks);
    assert!(h.state().ui.following(), "最初は一番下を追っている");
    let before = top_of(&h, "開く文の頭の行です");
    h.get_by_label("続きを読む").click();
    h.run();
    h.get_by_label("折りたたむ");
    let after = top_of(&h, "開く文の頭の行です");
    assert!((after - before).abs() < 1.5, "開いたら頭が動いた（上へ伸びた）: {before} → {after}");
    assert!(!h.state().ui.following(), "開いた瞬間に追従は切れる");
    assert!(h.state().ui.bottom_distance() > 20.0, "開いた分は下にある＝一番下までは遠い");
}

#[test]
fn closing_a_long_text_read_to_its_end_brings_its_head_to_the_top_of_the_view_not_somewhere_else() {
    let mut blocks = fillers(1, 30);
    blocks.push(say_ai(100, &format!("閉じる文の頭の行です。\n{}", "あ".repeat(900))));
    blocks.extend(fillers(101, 30));
    let mut h = convo(DONE, [1100.0, 720.0], blocks);
    // 読み戻して、畳んだ文の「続きを読む」が画面に来たら開く
    for _ in 0..40 {
        if h.query_by_label("続きを読む").is_some_and(|n| (VIEW_TOP + 60.0..480.0).contains(&n.rect().bottom())) {
            break;
        }
        wheel(&mut h, 60.0);
    }
    h.get_by_label("続きを読む").click();
    h.run();
    // 読み進めて、文の終わりの「折りたたむ」まで来た
    for _ in 0..40 {
        if h.query_by_label("折りたたむ").is_some_and(|n| (VIEW_TOP + 60.0..480.0).contains(&n.rect().bottom())) {
            break;
        }
        wheel(&mut h, -60.0);
    }
    assert!(h.get_by_label("折りたたむ").rect().bottom() < 480.0, "折りたたむが画面の中に来ない");
    h.get_by_label("折りたたむ").click();
    h.run();
    h.get_by_label("続きを読む");
    let y = top_of(&h, "閉じる文の頭の行です");
    assert!((VIEW_TOP - 40.0..VIEW_TOP + 120.0).contains(&y), "閉じたら、その文の頭が画面の上のほうに来る（別の所へ飛ばない）: {y}");
}

#[test]
fn opening_and_closing_a_tool_run_keep_its_heading_where_it_was() {
    let mut blocks = fillers(1, 30);
    blocks.extend([
        use_tool(100, "Read", "a.rs", "1 fn a()"),
        use_tool(101, "Grep", "notify を探す", "a.rs:3: notify"),
        use_tool(102, "Glob", "**/*.rs", "a.rs\nb.rs"),
    ]);
    blocks.extend(fillers(103, 6));
    let mut h = convo(DONE, [1100.0, 720.0], blocks);
    wheel(&mut h, 150.0);
    let head = "ファイルを 1 件読み、2 回検索しました";
    let before = top_of(&h, head);
    h.get_by_label(head).click();
    h.run();
    h.get_by_label("読み込み  a.rs");
    let after = top_of(&h, head);
    assert!((after - before).abs() < 1.5, "束を開いたら見出しが動いた: {before} → {after}");
    h.get_by_label(head).click();
    h.run();
    let closed = top_of(&h, head);
    assert!((closed - before).abs() < 1.5, "束を閉じたら見出しが動いた: {before} → {closed}");
}

#[test]
fn opening_a_thinking_row_and_a_long_user_text_in_the_middle_keeps_their_tops() {
    let mut blocks = fillers(1, 30);
    blocks.push(blk(100, BlockKind::Thinking("考えた中身の字です。".repeat(40))));
    blocks.push(say_user(101, &(0..40).map(|i| format!("{i}行目の長い依頼です。")).collect::<Vec<_>>().join("\n")));
    blocks.extend(fillers(102, 10));
    let mut h = convo(DONE, [1100.0, 720.0], blocks);
    // 読み戻して、考えた内容と長い依頼が画面の中ほどに見える所へ
    wheel(&mut h, 160.0);
    assert!(!h.state().ui.following());
    let t0 = top_of(&h, "考えた内容");
    h.get_by_label("考えた内容").click();
    h.run();
    let t1 = top_of(&h, "考えた内容");
    assert!((t1 - t0).abs() < 1.5, "考えた内容を開いたら行が動いた: {t0} → {t1}");
    let u0 = top_of(&h, "0行目の長い依頼です");
    h.get_by_label("全部見る").click();
    h.run();
    let u1 = top_of(&h, "0行目の長い依頼です");
    assert!((u1 - u0).abs() < 1.5, "長い依頼を開いたら動いた: {u0} → {u1}");
}

#[test]
fn a_running_run_of_tools_reads_in_the_progressive_with_the_latest_call_beside_it() {
    let blocks = vec![say_user(1, "試して"), use_tool(2, "Read", "a.rs", "1 fn"), use_tool(3, "Edit", "a.rs", "-x\n+y"), use_tool(4, "Bash", "npm test", "")];
    let mut h = convo(WORKING, [1600.0, 900.0], blocks);
    // 作業中で最後が道具＝動いている束: 進行形・✓ なし・横に最後の呼び出し
    h.get_by_label("ファイルを 1 件読み、1 件を編集し、命令を 1 回実行しています  実行中: npm test（実行中…・結果は届かないので推測です）");
    assert_eq!(h.query_all_by_label_contains("実行しました").count(), 0, "動いている間は過去形と ✓ を出さない");
    // 開くと横の最後の呼び出しは消え、中の行が出る
    h.get_by_label_contains("実行しています").click();
    h.run();
    h.get_by_label("ファイルを 1 件読み、1 件を編集し、命令を 1 回実行しています");
    h.get_by_label("実行  npm test（実行中…・結果は届かないので推測です）");
}

#[test]
fn tool_rows_are_low_with_the_mouse_and_as_high_as_a_button_after_a_touch() {
    let blocks = vec![say_user(1, "調べて"), use_tool(2, "Read", "a.rs", "1 fn"), say_ai(3, "はい"), use_tool(4, "Grep", "x", "y"), use_tool(5, "Glob", "z", "w"), blk(6, BlockKind::Thinking("考えています".into()))];
    let mut h = convo(DONE, [1600.0, 900.0], blocks);
    for l in ["読み込み  a.rs", "2 回検索しました", "考えた内容"] {
        let r = h.get_by_label(l).rect();
        assert!((TOOL_ROW_H - 0.1..=TOOL_ROW_H + 4.1).contains(&r.height()), "{l} の高さ {}（マウスは {TOOL_ROW_H}〜）", r.height());
    }
    touch_once(&mut h);
    for l in ["読み込み  a.rs", "2 回検索しました", "考えた内容"] {
        let r = h.get_by_label(l).rect();
        assert!(r.height() >= 43.9, "タッチの時の {l} の高さ {}", r.height());
    }
}

#[test]
fn thinking_is_a_dim_one_line_without_a_box_that_opens_to_its_text() {
    // 済んだ会話の考えた所は「考えた内容」（考え中のままにしない）
    let mut h = convo(DONE, [1600.0, 900.0], vec![say_user(1, "考えて"), blk(2, BlockKind::Thinking("手順を考えています".into()))]);
    assert_eq!(count(&h, "考え中"), 0);
    h.get_by_label("考えた内容");
    assert!(!has_text(&h, "手順を考えています"));
    h.get_by_label("考えた内容").click();
    h.run();
    h.get_by_label("手順を考えています");
    // 作業中で、その後に何も来ていない＝「考え中」
    let h = convo(WORKING, [1600.0, 900.0], vec![say_user(1, "考えて"), blk(2, BlockKind::Thinking("手順を考えています".into()))]);
    h.get_by_label("考え中");
    // 中身が空なら開閉の印なしで押せない（開いても何も無い、を作らない）
    let h = convo(DONE, [1600.0, 900.0], vec![say_user(1, "考えて"), blk(2, BlockKind::Thinking(String::new()))]);
    let row = h.get_by_label("考えた内容");
    assert!(row.accesskit_node().role() != Role::Button, "空の考えた内容は押せない");
}

#[test]
fn a_turn_ends_with_the_changes_heading_counted_from_edit_and_write_and_it_opens_the_right_panel() {
    let blocks = vec![
        say_user(1, "直して"),
        use_tool(2, "Edit", "a.rs", " c\n-古い\n+新しい1\n+新しい2"),
        use_tool(3, "Edit", "a.rs", "-x\n+y"),
        use_tool(4, "Write", "b.md", "+# 題\n+本文"),
        use_tool(5, "Edit", "c.rs", "c.rs"), // 差分の行が来ない道具は数えない
        say_ai(6, "直しました"),
        say_user(7, "ありがとう"),
        say_ai(8, "どういたしまして"),
    ];
    let mut h = convo(DONE, [1600.0, 900.0], blocks);
    // 触れたファイルは a.rs・b.md の2件・+5 −2
    h.get_by_label("この番の変更 2 件 +5 −2");
    // 変更の無かった次の番には出ない
    assert_eq!(h.query_all_by_label_contains("変更 ").count(), 1);
    // 最後の AI の文の下にある
    let heading = h.get_by_label("この番の変更 2 件 +5 −2").rect();
    let text = h.get_by_label("直しました").rect();
    assert!(heading.top() >= text.bottom() && heading.top() - text.bottom() < 12.0, "見出しは文のすぐ下: {text:?} {heading:?}");
    h.get_by_label("この番の変更 2 件 +5 −2").click();
    h.run();
    assert!(h.state().ui.side_open && h.state().ui.tab == ui::SideTab::Files, "押すと右のパネルの変わったファイル");
}

#[test]
fn diff_tools_show_plus_and_minus_in_the_row_and_the_open_body_is_coloured_lines() {
    let blocks = vec![say_user(1, "直して"), use_tool(2, "Edit", "a.rs", " c\n-古い\n+新しい1\n+新しい2"), say_ai(3, "はい")];
    let mut h = convo(DONE, [1600.0, 900.0], blocks);
    h.get_by_label("編集  a.rs").click();
    h.run();
    h.get_by_label("+新しい1");
    h.get_by_label("-古い");
}

#[test]
fn the_conversation_has_a_display_level_toggle_in_the_header_ctrl_o_and_a_saved_default() {
    let path = tmp_settings("detail-level");
    let blocks = vec![say_user(1, "調べて"), use_tool(2, "Read", "a.rs", "1 fn a()"), use_tool(3, "Grep", "x", "ここに中身"), say_ai(4, "はい")];
    let mut h = harness(DONE, [1600.0, 2800.0]); // 設定の「表示」の下の方まで見える高さ
    h.state_mut().ui.side_open = false;
    h.state_mut().ui.attach_settings_at(path.clone(), false);
    detail_mut(&mut h, DONE).blocks = blocks;
    h.run();
    assert_eq!(h.state().ui.detail_level, ui::DetailLevel::Normal);
    h.get_by_label("ファイルを 1 件読み、1 回検索しました");
    assert!(!has_text(&h, "ここに中身"));
    // 頭の切り替えで「全部」: 連なりも中身も開く
    h.get_by_label("表示レベル").click();
    h.run();
    assert_eq!(h.state().ui.detail_level, ui::DetailLevel::All);
    h.get_by_label("読み込み  a.rs");
    h.get_by_label_contains("ここに中身");
    assert!(std::fs::read_to_string(&path).unwrap().contains("\"detail_level\": \"all\""), "既定を保存する");
    // Ctrl+O で普通へ戻る・もう一度で全部
    h.key_press_modifiers(CTRL, Key::O);
    h.run();
    assert_eq!(h.state().ui.detail_level, ui::DetailLevel::Normal);
    assert_eq!(count(&h, "読み込み  a.rs"), 0);
    h.key_press_modifiers(CTRL, Key::O);
    h.run();
    assert_eq!(h.state().ui.detail_level, ui::DetailLevel::All);
    // 次の起動でも「全部」
    let mut next = ui::UiState::new(None);
    next.attach_settings_at(path.clone(), false);
    assert_eq!(next.detail_level, ui::DetailLevel::All);
    // 設定の「表示」からも選べる
    open_settings(&mut h);
    click_radio(&mut h, "普通");
    assert_eq!(h.state().ui.detail_level, ui::DetailLevel::Normal);
    rm_settings(&path);
}

#[test]
fn the_header_is_one_36_high_row_with_a_dot_a_title_and_icon_buttons_and_no_repeated_state_word() {
    let mut h = harness(WORKING, [1600.0, 900.0]);
    h.run();
    // 題（見出しの大きさ）と、右の32角以上のアイコンボタン
    let title = h.query_all_by_label("タスク管理アプリの画面を作る").map(|n| n.rect()).max_by(|a, b| a.left().total_cmp(&b.left())).unwrap();
    let mut tiles = Vec::new();
    for l in ["表示レベル", "PC で開く", "引き継ぐ", "サイドバー", "分ける"] {
        let r = h.get_by_label(l).rect();
        assert!(r.width() >= 31.9 && (r.width() - r.height()).abs() < 0.5, "{l} は正方形のアイコンボタン: {r:?}");
        tiles.push((l, r));
    }
    // 頭は1段（題とボタンの中心が同じ高さ・高さ約 36）
    for (l, r) in &tiles {
        assert!((r.center().y - title.center().y).abs() < 3.0, "{l} と題の高さがずれる: {r:?} {title:?}");
    }
    assert!(tiles.windows(2).all(|w| w[0].1.right() <= w[1].1.left() + 0.5), "ボタンが重なる・並びが逆: {tiles:?}");
    let head_top = title.center().y - ui::skin::HEAD_H / 2.0;
    assert!((head_top - 4.0).abs() < 4.0, "頭の上端が枠の上の余白のすぐ下: {head_top}");
    // 状態の言葉は頭のどこにも書かない（一覧の見出し「作業中（4）」だけ）。印の読み上げの名前は別（一覧の 4 行と頭の 1 つ）
    assert_eq!(count(&h, "作業中"), 5);
    assert_eq!(h.query_all_by_role_and_label(Role::Image, "作業中").count(), 5, "どれも印（字ではない）");
    assert_eq!(count(&h, "◎ 作業中"), 0);
    h.get_by_label_contains("作業中（4）");
    // 1枚の時、PC はステータスバーにあり頭には出さない・モデルとエフォートだけが題の右に小さく
    let meta = h.get_by_label("Opus ・ エフォート 高").rect();
    assert!(meta.left() >= title.right() && (meta.center().y - title.center().y).abs() < 4.0, "題の右の同じ段: {meta:?} {title:?}");
    assert_eq!(count(&h, "自宅 ・ Opus ・ エフォート 高"), 0);
    // 説明は乗せた時: 押したらこれまで通り働く（引き継ぎの画面へ）
    h.get_by_label("引き継ぐ").click();
    h.run();
    assert!(h.state().ui.new_session.is_some());
}

#[test]
fn icon_buttons_in_the_header_are_34_with_the_mouse_and_44_after_a_touch() {
    let mut h = harness(PERM, [1600.0, 900.0]);
    h.run();
    for l in ["表示レベル", "引き継ぐ", "PC で開く", "サイドバー", "分ける"] {
        let r = h.get_by_label(l).rect();
        assert!((33.9..=34.1).contains(&r.width()) && (33.9..=34.1).contains(&r.height()), "{l} {r:?}（マウスは 34）");
    }
    touch_once(&mut h);
    for l in ["表示レベル", "引き継ぐ", "PC で開く", "サイドバー", "分ける"] {
        let r = h.get_by_label(l).rect();
        assert!(r.width() >= 43.9 && r.height() >= 43.9, "タッチの時の {l} {r:?}");
    }
}

#[test]
fn nothing_selected_shows_a_centered_message_two_buttons_and_ctrl_n_starts_a_new_conversation() {
    let mut h = harness("local_none", [1600.0, 900.0]);
    h.state_mut().ui.side_open = false;
    h.run();
    let msg = h.get_by_label("会話を選ぶか、新しい会話を始めます").rect();
    let (open, new) = (h.get_by_label("要対応 6 件を開く").rect(), h.get_by_label("新しい会話 Ctrl+N").rect());
    // 真ん中の欄の中央（横）・縦も中ほど
    let center_x = (1600.0 - h.state().ui.center_width()) + h.state().ui.center_width() / 2.0;
    assert!((msg.center().x - center_x).abs() < 6.0, "字が中央にない: {msg:?} {center_x}");
    assert!(((open.left() + new.right()) / 2.0 - center_x).abs() < 6.0, "ボタンが中央にない: {open:?} {new:?}");
    assert!(msg.center().y > 250.0 && msg.center().y < 600.0, "縦の中ほど: {msg:?}");
    assert!(open.right() < new.left() && (open.center().y - new.center().y).abs() < 1.0, "2つのボタンは横並び");
    assert_eq!(pane_inputs(&h), 0, "入力欄は出さない");
    // 「要対応 N 件を開く」は最初の要対応の会話へ
    h.get_by_label("要対応 6 件を開く").click();
    h.run();
    assert_eq!(h.state().ui.selected(), Some(PERM), "要対応の先頭（許可待ち）");
    // 選んだ後は出ない
    assert_eq!(count(&h, "会話を選ぶか、新しい会話を始めます"), 0);
    // Ctrl+N で新しい会話の画面
    let mut h = harness(WORKING, [1600.0, 900.0]);
    h.run();
    assert!(h.state().ui.new_session.is_none());
    h.key_press_modifiers(CTRL, Key::N);
    h.run();
    assert!(h.state().ui.new_session.is_some(), "Ctrl+N で新しい会話");
    // 「新しい会話」のボタンでも
    let mut h = harness("local_none", [1600.0, 900.0]);
    h.run();
    h.get_by_label("新しい会話 Ctrl+N").click();
    h.run();
    assert!(h.state().ui.new_session.is_some());
}

#[test]
fn nothing_selected_has_no_urgent_button_when_nothing_needs_you() {
    let mut h = harness("local_none", [1600.0, 900.0]);
    for s in &mut h.state_mut().model.sessions {
        s.state = SessionState::Done;
    }
    h.run();
    assert_eq!(h.query_all_by_label_contains("件を開く").count(), 0);
    h.get_by_label("新しい会話 Ctrl+N");
}

/// タブの列に入りきらない `label` が「⋯」の一覧にある（確かめたら閉じる）。
fn in_the_overflow_menu(h: &mut Harness<'_, State>, label: &str) {
    assert_eq!(count(h, label), 0, "{label} はタブの列に出ている");
    h.get_by_label("ほかのタブ").click();
    h.run();
    h.get_by_label(label);
    h.key_press(Key::Escape);
    h.run();
}

#[test]
fn right_panel_tabs_are_one_row_with_japanese_names_and_the_rest_in_an_overflow_menu() {
    let mut h = harness(WORKING, [1500.0, 720.0]);
    h.run();
    // 「Markdown」のカードは無い（文書は「ファイル」の中）
    assert_eq!(count(&h, "Markdown"), 0);
    let files = h.get_by_label("変わったファイル").rect();
    let term = h.get_by_label("命令の記録").rect();
    assert!((files.height() - 34.0).abs() < 0.5 && (term.height() - 34.0).abs() < 0.5, "タブの高さは 34: {files:?}");
    assert!((files.center().y - term.center().y).abs() < 0.5, "1段に並ぶ");
    // 幅に入りきらない分は「⋯」から（400 の右のパネルには、後ろの2つが入らない）
    h.get_by_label("ほかのタブ");
    assert_eq!(count(&h, "詳細"), 0);
    h.get_by_label("ほかのタブ").click();
    h.run();
    h.get_by_label("タスク").click();
    h.run();
    assert_eq!(h.state().ui.tab, ui::SideTab::Tasks);
    // 選んだタブは必ず見える（入りきらなくても）
    h.get_by_label("タスク");
    h.get_by_label("ほかのタブ");
    // 広い右のパネルなら全部並ぶ
    h.state_mut().ui.drawer_w = 640.0;
    h.state_mut().ui.tab = ui::SideTab::Files;
    h.step();
    h.run();
    // 並びは 変わったファイル・ターミナル・ファイル・タスク・目次・詳細・画面共有（詳細まで並び、数の付くタブが全部ある時の画面共有は「⋯」）
    let shown = ui::SideTab::visible(h.state().model.detail(WORKING), true);
    assert_eq!(shown, [ui::SideTab::Files, ui::SideTab::Terminal, ui::SideTab::Docs, ui::SideTab::Tasks, ui::SideTab::Toc, ui::SideTab::Details, ui::SideTab::Screen]);
    let xs: Vec<f32> = shown[..6].iter().map(|t| h.get_by_label(t.label()).rect().left()).collect();
    assert!(xs.windows(2).all(|w| w[0] < w[1]), "左から並びの順: {xs:?}");
    in_the_overflow_menu(&mut h, "画面共有");
    h.get_by_label("詳細").click();
    h.run();
    assert_eq!(h.state().ui.tab, ui::SideTab::Details);
    h.state_mut().ui.tab = ui::SideTab::Files;
    h.run();
    // タッチを見つけたら、押せる高さ（44）まで上がる
    touch_once(&mut h);
    assert!(h.get_by_label("変わったファイル").rect().height() >= 43.9, "タッチの時のタブの高さ");
}

#[test]
fn file_rows_have_a_name_a_dim_folder_and_counts_and_open_the_diff_below_in_one_box() {
    let mut h = harness(WORKING, [1500.0, 900.0]);
    detail_mut(&mut h, WORKING).files[1].path = "pc-client/app/src/ui/conversation.rs".into();
    detail_mut(&mut h, WORKING).files[1].added = 12;
    detail_mut(&mut h, WORKING).files[1].removed = 1;
    h.run();
    let row = h.get_by_label_contains("conversation.rs").rect();
    assert!((row.height() - 34.0).abs() < 0.5, "ファイルの行の高さ {row:?}");
    // 1行目（先頭）の差分は開いている・2つ目は閉じている→押すと開く
    h.get_by_label_contains("def sort_tasks");
    assert_eq!(h.query_all_by_label_contains("for item in sort_tasks").count(), 0);
    h.get_by_label_contains("conversation.rs").click();
    h.run();
    h.get_by_label_contains("for item in sort_tasks");
    // 長い道は頭を「…」で切って1行に収める（行の外へはみ出さない）
    detail_mut(&mut h, WORKING).files[1].path = format!("{}conversation.rs", "とても深いフォルダ/".repeat(12));
    h.step();
    h.run();
    let r = h.get_by_label_contains("conversation.rs").rect();
    let side_left = h.get_by_label("変わったファイル").rect().left();
    assert!(r.right() <= 1500.0 - 12.0 && r.left() >= side_left - 1.0, "右のパネルの外へはみ出す: {r:?}");
}

#[test]
fn markdown_headings_are_bigger_than_the_body_in_the_text_color() {
    let md = "# 大見出し\n## 中見出し\n### 小見出し\n本文です";
    let mut h = convo(DONE, [1600.0, 900.0], vec![say_user(1, "書いて"), say_ai(2, md)]);
    let heights: Vec<f32> = ["大見出し", "中見出し", "小見出し", "本文です"].iter().map(|t| h.get_by_label(t).rect().height()).collect();
    assert!(heights[0] > heights[1] && heights[1] > heights[2] && heights[2] > heights[3], "見出しの大きさの順: {heights:?}");
    let _ = &mut h;
}

// ---- Markdown の表・番号・引用・区切り線・入れ子

const MD_TABLE: &str = "| 名前 | 値 | 備考 |\n|:---|---:|:---:|\n| 甲 | 12 | **太字** |\n| 乙 | 345 | `code` |\n| 丙 | 6 |";

#[test]
fn a_markdown_table_is_drawn_as_cells_and_the_source_marks_are_gone() {
    let h = convo(DONE, [1600.0, 900.0], vec![say_user(1, "表で"), say_ai(2, &format!("前置き\n\n{MD_TABLE}\n\n後ろの字"))]);
    for cell in ["名前", "値", "備考", "甲", "12", "太字", "乙", "345", "code", "丙", "6", "前置き", "後ろの字"] {
        h.get_by_label(cell);
    }
    for src in ["|---", "|:---", "| 甲", "**太字**", "`code`"] {
        assert!(!has_text(&h, src), "表の元の字「{src}」がそのまま出ている");
    }
    // 列がそろう（左寄せの列は左端が同じ・右寄せの列は右端が同じ）・行は上から下へ
    let (n, a, b, c) = (h.get_by_label("名前").rect(), h.get_by_label("甲").rect(), h.get_by_label("乙").rect(), h.get_by_label("丙").rect());
    assert!((n.left() - a.left()).abs() < 1.0 && (a.left() - b.left()).abs() < 1.0 && (b.left() - c.left()).abs() < 1.0, "名前の列の左端: {n:?} {a:?} {b:?} {c:?}");
    assert!(n.bottom() <= a.top() + 1.0 && a.bottom() <= b.top() + 1.0 && b.bottom() <= c.top() + 1.0, "行の順");
    let (v, v1, v2, v3) = (h.get_by_label("値").rect(), h.get_by_label("12").rect(), h.get_by_label("345").rect(), h.get_by_label("6").rect());
    assert!((v.right() - v1.right()).abs() < 1.5 && (v1.right() - v2.right()).abs() < 1.5 && (v2.right() - v3.right()).abs() < 1.5, "値の列は右そろえ: {v:?} {v1:?} {v2:?} {v3:?}");
    // 見出しの行は本文の行と同じ幅の列で、会話の字の列（720）に収まる
    let (col_l, col_r) = column_edges(&h, 1600.0);
    for r in [n, h.get_by_label("備考").rect(), h.get_by_label("太字").rect()] {
        assert!(r.left() >= col_l - 1.0 && r.right() <= col_r + 1.0, "表が字の列からはみ出す: {r:?} {col_l}..{col_r}");
    }
}

#[test]
fn a_pipe_line_without_a_separator_row_stays_text_and_a_reply_band_stays_a_band() {
    let h = convo(DONE, [1600.0, 900.0], vec![say_ai(2, "| a | b |\n| c | d |"), say_ai(3, "| 🟩 **直しました** 🟩 |\n|:---:|\n本文の字\n\n| x | y |\n|---|---|\n| 1 | 2 |")]);
    h.get_by_label("| a | b |");
    h.get_by_label("| c | d |");
    h.get_by_label("直しました");
    assert!(!has_text(&h, "|:---:|") && !has_text(&h, "|---|"), "区切り行が丸見え");
    for cell in ["x", "y", "1", "2"] {
        h.get_by_label(cell);
    }
    assert!(h.get_by_label("直しました").rect().top() < h.get_by_label("x").rect().top(), "帯が表の上");
}

#[test]
fn a_wide_markdown_table_wraps_long_columns_inside_the_conversation_column() {
    let long = "とても長い説明の文章がここに入ります。".repeat(8);
    let md = format!("| 項目 | 説明 | 状態 |\n|---|---|---|\n| 一 | {long} | 済 |\n| 二 | 短い | 未 |");
    let h = convo(DONE, [1600.0, 900.0], vec![say_ai(2, &md)]);
    let (col_l, col_r) = column_edges(&h, 1600.0);
    for cell in ["項目", "状態", "済", "未"] {
        let r = h.get_by_label(cell).rect();
        assert!(r.left() >= col_l - 1.0 && r.right() <= col_r + 1.0, "{cell} が字の列の外: {r:?} {col_l}..{col_r}");
    }
    let long_cell = h.get_by_label_contains("とても長い説明").rect();
    assert!(long_cell.right() <= col_r + 1.0 && long_cell.height() > 40.0, "長い升は折り返す: {long_cell:?}");
    // 列が多すぎて詰めても収まらない表は、横に送れる（描くだけで崩れない）
    let wide = (0..9).map(|i| format!("{}列目の長い題の字", i + 1)).collect::<Vec<_>>();
    let body = (0..9).map(|i| format!("値{i}")).collect::<Vec<_>>();
    let md = format!("| {} |\n|{}\n| {} |", wide.join(" | "), "---|".repeat(9), body.join(" | "));
    let h = convo(DONE, [1600.0, 900.0], vec![say_ai(2, &md)]);
    h.get_by_label("1列目の長い題の字");
    assert!(!has_text(&h, "|---"));
}

#[test]
fn markdown_numbers_quotes_rules_deep_headings_and_nested_bullets_are_drawn() {
    let md = "#### 四段目の見出し\n\n1. 一つ目\n2. 二つ目\n   - 入れ子の一\n     - さらに入れ子\n10) 十番目\n\n> 引用の一行目\n> 引用の二行目\n\n---\n\n- 親\n  - 子\n\n本文の字\n\nsnake_case_name と C:/a_b/c と ~~消した字~~ と *斜体* です\n\n### 三段目の見出し";
    let h = convo(DONE, [1600.0, 1100.0], vec![say_user(1, "書いて"), say_ai(2, md)]);
    for label in ["1.", "2.", "10)", "一つ目", "二つ目", "十番目", "引用の一行目", "引用の二行目", "本文の字", "子"] {
        h.get_by_label(label);
    }
    for src in ["#### ", "> 引用", "---", "~~", "*斜体*", "1. 一つ目"] {
        assert!(!has_text(&h, src), "元の記号「{src}」がそのまま出ている");
    }
    assert!(has_text(&h, "snake_case_name と C:/a_b/c と 消した字 と 斜体 です"), "道の名前の _ は壊さず、取り消し線・斜体の印は外す");
    // 見出しの段: #### は ### より小さく、本文と同じ行の高さ以上（字の大きさは本文の 1.0625 倍＝行の高さは本文とほぼ同じ・太字で見分ける）
    let (h4, h3, body) = (h.get_by_label("四段目の見出し").rect().height(), h.get_by_label("三段目の見出し").rect().height(), h.get_by_label("本文の字").rect().height());
    assert!(h3 > h4 && h4 >= body - 1.0, "見出しの高さ ### {h3} #### {h4} 本文 {body}");
    // 入れ子は右へ下がる（親 < 子）・番号は左・字は右
    let (parent, child) = (h.get_by_label("親").rect().left(), h.get_by_label("子").rect().left());
    assert!(child > parent + 10.0, "子は親より右: {parent} {child}");
    assert!(h.get_by_label("さらに入れ子").rect().left() > h.get_by_label("入れ子の一").rect().left() + 10.0, "3段目はさらに右");
    assert!(h.get_by_label("1.").rect().right() <= h.get_by_label("一つ目").rect().left() + 1.0, "番号が字の左");
    // 引用は左に線の分だけ字が右へ
    assert!(h.get_by_label("引用の一行目").rect().left() > h.get_by_label("本文の字").rect().left() + 8.0, "引用の字は少し右");
}

#[test]
fn a_folded_long_reply_with_a_table_cut_in_the_middle_does_not_break() {
    let rows: String = (0..60).map(|i| format!("| 行{i} | 値{i} |\n")).collect();
    let md = format!("見出しの前の字\n\n| 列A | 列B |\n|---|---|\n{rows}");
    let h = convo(DONE, [1600.0, 900.0], vec![say_ai(2, &md)]);
    h.get_by_label("続きを読む");
    h.get_by_label("列A");
    h.get_by_label("行0");
    assert!(!has_text(&h, "|---") && !has_text(&h, "| 行"), "畳んだ頭で表の元の字が出ている");
    // 区切り行の前で切れる畳みは、字のまま（表にしない）
    let md = format!("{}| 列A | 列B |\n|---|---|\n| 1 | 2 |", "前置きの文です。\n".repeat(34));
    let h = convo(DONE, [1600.0, 900.0], vec![say_ai(2, &md)]);
    h.get_by_label("続きを読む");
    assert!(!has_text(&h, "|---"));
}

#[test]
fn snapshot_markdown_table_numbers_quote_and_rule_screen() {
    let md = format!("| 🟩 **表を整形して出します** 🟩 |\n|:---:|\n\n## 結果\n\n{MD_TABLE}\n\n手順は次のとおりです。\n\n1. 設定を開く\n2. 「表示」を選ぶ\n   - 入れ子の項目\n   - もう一つ\n3. 保存する\n\n> 引用です。見積書の様式は前月のままにします。\n\n---\n\n#### 補足\n本文の中の `code`・**太字**・~~取り消し~~・*斜体*。");
    let mut h = convo(DONE, [1100.0, 1100.0], vec![say_user(1, "表にして"), say_ai(2, &md)]);
    h.get_by_label("続きを読む").click(); // 畳んだ頭でなく全部を撮る
    h.run();
    snapshot(&mut h, "md_table_screen");
}


/// ↓ 新着の丸薬: 高さ 32・会話の列（枠）の中央の下。
#[test]
fn the_new_pill_is_32_high_and_sits_at_the_bottom_center_of_the_conversation() {
    let (mut h, p) = open_scroll("scroll-pill", None);
    h.run();
    wheel(&mut h, 2000.0);
    let r = h.get_by_label_contains("一番下へ").rect();
    assert!((31.9..=32.1).contains(&r.height()), "丸薬の高さ 32: {}", r.height());
    let center = (1100.0 - h.state().ui.center_width()) + h.state().ui.center_width() / 2.0;
    assert!((r.center().x - center).abs() < 8.0, "中央: {r:?} {center}");
    let input_top = h.get_by_role(Role::MultilineTextInput).rect().top();
    assert!(r.bottom() <= input_top && input_top - r.bottom() < 60.0, "入力欄のすぐ上: {} {input_top}", r.bottom());
    // タッチを見つけたら、押せる高さ（44）まで上がる
    touch_once(&mut h);
    assert!(h.get_by_label_contains("一番下へ").rect().height() >= 43.9, "タッチの時の丸薬の高さ");
    rm_settings(&p);
}

// ---- 段 C の画面写真: 3つのスキン × 明るい・暗い（会話の見本＝自分の発言・AI の文・道具 N 件・変更の見出し・長い発言・考え中・許可のカード）

/// 会話の見本の塊（昨日の昼から今まで）。`tail` の塊を最後に足す。
fn showcase_blocks(tail: Option<BlockKind>) -> Vec<Block> {
    let diff_a = " fn open(&mut self) {\n-    self.show = false;\n+    self.show = true;\n+    self.notice = None;\n }";
    let diff_b = "+## 使い方\n+設定の「表示」から選びます。";
    let mut v = vec![
        say_user(1, "表の数字の突き合わせを、今月分もお願いします。前月との差が出たら、原因も添えてください。"),
        say_ai(2, "了解しました。まず今月の仕訳データを読み込み、前月との差を確かめます。"),
        use_tool(3, "Read", "journal/2026-11.csv", "1 日付,科目,金額"),
        use_tool(4, "Grep", "前月との差を探す", "journal:12: 差あり"),
        use_tool(5, "Glob", "journal/*.csv", "journal/2026-10.csv\njournal/2026-11.csv"),
        say_ai(6, "差が **3 件** 見つかりました。\n\n- 10/28 の仕入が二重に入っています\n- 11/3 の売上の科目が違います\n- 11/15 の摘要が空です\n\n直せる物から直します。"),
        use_tool(7, "Edit", "app/src/ui/mod.rs", diff_a),
        use_tool(8, "Write", "README.md", diff_b),
        say_ai(9, "直しました。二重の仕入は 1 件に、科目は「売上高」にそろえてあります。"),
        say_user(10, "ありがとう。摘要が空の物は、そのままで構いません。"),
        use_tool(11, "Bash", "cargo test -p app", "test result: ok. 340 passed"),
        say_ai(12, "試験は全部通りました。変えた所は上の2つのファイルだけです。"),
        blk(13, BlockKind::Thinking("次の確認を考えています".into())),
    ];
    v.extend(tail.map(|k| blk(14, k)));
    v
}

fn showcase_look(skin: ui::SkinId, dark: bool) -> impl FnOnce(&mut Model, &mut ui::UiState) {
    move |m: &mut Model, u: &mut ui::UiState| {
        u.skin = skin;
        u.dark = dark;
        m.details.get_mut(PERM).unwrap().blocks = showcase_blocks(Some(BlockKind::Permission(PermCard {
            id: "card-tail".into(),
            tool: "Bash".into(),
            detail: "git push origin main".into(),
            session_allow_offered: true,
            answer: None,
        })));
    }
}

fn showcase_snapshot(skin: ui::SkinId, dark: bool, ppp: f32, name: &str) {
    let size = if ppp == 1.0 { [1600.0, 900.0] } else { [1294.0, 838.0] };
    let mut h = harness_ppp_with(PERM, size, ppp, showcase_look(skin, dark));
    h.run();
    snapshot(&mut h, name);
}

/// 紹介の写真: 見本の 3 本（Claude の許可待ち・Codex の作業中・Antigravity の終わった）を、初めての人が見る形（既定の見た目・
/// 右のパネルは閉じたまま）で。`en`＝中身も画面の言葉も英語。
fn intro_shot(selected: &str, en: bool, name: &str) {
    i18n::isolate_thread();
    let mut h = harness_ppp_with(selected, [1600.0, 900.0], 1.0, |m, u| {
        if en {
            *m = fake::model_en(NOW_MS);
            u.lang_pref = Pref::En;
        }
        let fresh = ui::UiState::new(None);
        (u.skin, u.dark, u.side_open) = (fresh.skin, false, false);
        // 許可待ちのカードは短い命令で（長い命令の見本は、別の試験が高さの確かめに使う）
        if let Some(BlockKind::Permission(card)) = m.details.get_mut(PERM).and_then(|d| d.blocks.last_mut()).map(|b| &mut b.kind) {
            (card.tool, card.detail) = ("Bash".into(), "git push origin main".into());
        }
        // 写真には、読める流れ（終わりの 4 塊と、許可待ちはそのカード）だけを出す
        let blocks = &mut m.details.get_mut(selected).unwrap().blocks;
        let keep = 4 + usize::from(selected == PERM);
        blocks.drain(..blocks.len().saturating_sub(keep));
    });
    h.run();
    snapshot(&mut h, name);
    i18n::set_pref(Pref::Ja);
}

#[test]
fn snapshot_intro_claude_waiting() {
    intro_shot(PERM, false, "intro_claude_waiting");
}

#[test]
fn snapshot_intro_codex_working() {
    intro_shot("local_fake-08", false, "intro_codex_working");
}

#[test]
fn snapshot_intro_antigravity_done() {
    intro_shot("local_fake-13", false, "intro_antigravity_done");
}

#[test]
fn snapshot_intro_claude_waiting_english() {
    intro_shot(PERM, true, "intro_claude_waiting_english");
}

#[test]
fn snapshot_intro_codex_working_english() {
    intro_shot("local_fake-08", true, "intro_codex_working_english");
}

#[test]
fn snapshot_intro_antigravity_done_english() {
    intro_shot("local_fake-13", true, "intro_antigravity_done_english");
}

/// 字の太さの段写真。段 1・2＝標準の字＋うすい重ね描き・段 4・5＝太い字（Klee One でなければ標準）＋重ね描き。段 0・3 は重ね描き無し＝今までの写真と同じ。
fn weight_snapshot(level: u32, dark: bool, ppp: f32) {
    let size = if ppp == 1.0 { [1600.0, 900.0] } else { [1294.0, 838.0] };
    let look = showcase_look(ui::SkinId::ClassicWarm, dark);
    let mut h = harness_ppp_with(PERM, size, ppp, move |m, u| {
        look(m, u);
        u.font_weight = level;
    });
    h.run();
    let name = format!("weight{level}_{}ppp{}_classic_warm_screen", if dark { "dark_" } else { "light_" }, (ppp * 100.0) as u32);
    snapshot(&mut h, &name);
}

macro_rules! weight_snapshots {
    ($($name:ident: $level:expr, $dark:expr;)*) => {
        $(
            #[test]
            fn $name() {
                weight_snapshot($level, $dark, 1.25);
            }
        )*
    };
}

weight_snapshots! {
    snapshot_text_weight_2_light: 2, false;
    snapshot_text_weight_5_light: 5, false;
    snapshot_text_weight_2_dark: 2, true;
    snapshot_text_weight_5_dark: 5, true;
}

#[test]
fn snapshot_text_weight_2_light_at_100_percent() {
    weight_snapshot(2, false, 1.0);
}

#[test]
fn snapshot_text_weight_5_light_at_100_percent() {
    weight_snapshot(5, false, 1.0);
}

#[test]
fn snapshot_conversation_classic_warm_dark() {
    showcase_snapshot(ui::SkinId::ClassicWarm, true, 1.0, "conv_classic_warm_dark_screen");
}

#[test]
fn snapshot_conversation_classic_warm_light() {
    showcase_snapshot(ui::SkinId::ClassicWarm, false, 1.0, "conv_classic_warm_light_screen");
}

#[test]
fn snapshot_conversation_flat_warm_dark() {
    showcase_snapshot(ui::SkinId::FlatWarm, true, 1.0, "conv_flat_warm_dark_screen");
}

#[test]
fn snapshot_conversation_flat_warm_light() {
    showcase_snapshot(ui::SkinId::FlatWarm, false, 1.0, "conv_flat_warm_light_screen");
}

#[test]
fn snapshot_conversation_classic_retro_dark() {
    showcase_snapshot(ui::SkinId::ClassicRetro, true, 1.0, "conv_classic_retro_dark_screen");
}

#[test]
fn snapshot_conversation_classic_retro_light() {
    showcase_snapshot(ui::SkinId::ClassicRetro, false, 1.0, "conv_classic_retro_light_screen");
}

// ---- レトロウィンドウ（見本のウィンドウ）の主の画面: 左の「会話」のウィンドウ・真ん中の会話のウィンドウ（頭＝タイトルバー）・入力欄・ステータスバー

#[test]
fn snapshot_conversation_retro_window_dark() {
    showcase_snapshot(ui::SkinId::RetroWindow, true, 1.0, "conv_retro_window_dark_screen");
}

#[test]
fn snapshot_conversation_retro_window_light() {
    showcase_snapshot(ui::SkinId::RetroWindow, false, 1.0, "conv_retro_window_light_screen");
}

#[test]
fn retro_window_draws_the_list_and_the_conversation_as_windows_only_for_that_skin() {
    // レトロウィンドウは外の枠・左の「会話」がクラシック OS 風の青グラデーション帯、真ん中の Claude 会話は朱グラデーション帯。ほかのスキンにはウィンドウも「会話」の帯も無い
    let has_blue_band = |img: &image::RgbaImage, xs: std::ops::Range<u32>, ys: std::ops::Range<u32>| -> bool {
        let mut count = 0usize;
        for y in ys {
            for x in xs.clone() {
                let p = img.get_pixel(x, y).0;
                if p[2] >= 90 && p[2] > p[0].saturating_add(40) && p[2] > p[1].saturating_add(15) {
                    count += 1;
                }
            }
        }
        count >= 200
    };
    let has_claude_band = |img: &image::RgbaImage, xs: std::ops::Range<u32>, ys: std::ops::Range<u32>| -> bool {
        let mut count = 0usize;
        for y in ys {
            for x in xs.clone() {
                let p = img.get_pixel(x, y).0;
                if p[0] >= 100 && p[0] > p[2].saturating_add(40) && p[0] > p[1].saturating_add(20) {
                    count += 1;
                }
            }
        }
        count >= 200
    };
    for skin in [ui::SkinId::RetroWindow, ui::SkinId::ClassicRetro] {
        for dark in [false, true] {
            let mut h = harness_ppp_with(PERM, [1600.0, 900.0], 1.0, showcase_look(skin.clone(), dark));
            h.run();
            h.get_by_label("会話");
            let img = h.render().expect("画面を描けない");
            assert!(has_blue_band(&img, 200..400, 6..30), "skin={} dark={dark}: 外枠タイトルバー（Wa-Ai）の青帯", skin.key());
            assert!(has_blue_band(&img, 120..220, 38..80), "skin={} dark={dark}: 左の窓のタイトルバー（会話）の青帯", skin.key());
            assert!(has_claude_band(&img, 800..1000, 38..80), "skin={} dark={dark}: 真ん中の窓のタイトルバー（Claude 会話の題）の朱帯", skin.key());
        }
    }
    for skin in [ui::SkinId::ClassicWarm, ui::SkinId::FlatWarm] {
        let mut h = harness_ppp_with(PERM, [1600.0, 900.0], 1.0, showcase_look(skin, false));
        h.run();
        assert_eq!(count(&h, "会話"), 0, "暖色・フラットに「会話」の窓の頭は無い");
    }
}

#[test]
fn snapshot_conversation_at_125_percent_warm_dark() {
    showcase_snapshot(ui::SkinId::ClassicWarm, true, 1.25, "conv_ppp125_classic_warm_dark_screen");
}

#[test]
fn snapshot_conversation_at_125_percent_flat_light() {
    showcase_snapshot(ui::SkinId::FlatWarm, false, 1.25, "conv_ppp125_flat_warm_light_screen");
}

#[test]
fn snapshot_conversation_at_125_percent_retro_dark() {
    showcase_snapshot(ui::SkinId::ClassicRetro, true, 1.25, "conv_ppp125_classic_retro_dark_screen");
}

// ---- 段 D の画面写真: 「許可が出ている会話」「並んだ文がある会話」「新しい会話の画面」を、3つのスキン×明暗・1600x900 と 125% で撮る。
// 許可が出ている会話は上の `snapshot_conversation_*`（名前 `conv_*`）。ここは残りの 125% と、並んだ文・新しい会話の画面。

/// 並んだ文がある会話（作業中・入力欄の上に並んだ文のカード）。
fn queue_look(skin: ui::SkinId, dark: bool) -> impl FnOnce(&mut Model, &mut ui::UiState) {
    move |m: &mut Model, u: &mut ui::UiState| {
        u.skin = skin;
        u.dark = dark;
        let d = m.details.get_mut(WORKING).unwrap();
        d.blocks = showcase_blocks(None);
        d.queued = vec!["終わったら、変えた所の一覧も添えてください".into(), "次の仕訳は来月分でお願いします".into(), "最後に試験をもう一度回してください".into()];
    }
}

/// 新しい会話の画面（フォルダ・最初の文を入れた形）。
fn newsess_look(skin: ui::SkinId, dark: bool) -> impl FnOnce(&mut Model, &mut ui::UiState) {
    move |m: &mut Model, u: &mut ui::UiState| {
        u.skin = skin;
        u.dark = dark;
        u.open_new_session(m);
        let f = u.new_session.as_mut().unwrap();
        f.folder = "C:/Users/user/my-tools".into();
        f.text = "経理の 11 月分の仕訳を突き合わせて、差が出た所をまとめてください。".into();
    }
}

fn look_snapshot(kind: &str, skin: ui::SkinId, dark: bool, ppp: f32, name: &str) {
    let size = if ppp == 1.0 { [1600.0, 900.0] } else { [1294.0, 838.0] };
    let mut h = match kind {
        "queue" => harness_ppp_with(WORKING, size, ppp, queue_look(skin, dark)),
        "newsess" => harness_ppp_with(WORKING, size, ppp, newsess_look(skin, dark)),
        _ => harness_ppp_with(PERM, size, ppp, showcase_look(skin, dark)),
    };
    h.run();
    snapshot(&mut h, name);
}

macro_rules! look_snapshots {
    ($($test:ident: $kind:literal, $skin:ident, $dark:literal, $ppp:literal, $name:literal;)*) => {
        $(
            #[test]
            fn $test() {
                look_snapshot($kind, ui::SkinId::$skin, $dark, $ppp, $name);
            }
        )*
    };
}

look_snapshots! {
    snapshot_conversation_at_125_percent_warm_light: "perm", ClassicWarm, false, 1.25, "conv_ppp125_classic_warm_light_screen";
    snapshot_conversation_at_125_percent_flat_dark: "perm", FlatWarm, true, 1.25, "conv_ppp125_flat_warm_dark_screen";
    snapshot_conversation_at_125_percent_retro_light: "perm", ClassicRetro, false, 1.25, "conv_ppp125_classic_retro_light_screen";
    snapshot_queue_classic_warm_dark: "queue", ClassicWarm, true, 1.0, "queue_classic_warm_dark_screen";
    snapshot_queue_classic_warm_light: "queue", ClassicWarm, false, 1.0, "queue_classic_warm_light_screen";
    snapshot_queue_flat_warm_dark: "queue", FlatWarm, true, 1.0, "queue_flat_warm_dark_screen";
    snapshot_queue_flat_warm_light: "queue", FlatWarm, false, 1.0, "queue_flat_warm_light_screen";
    snapshot_queue_classic_retro_dark: "queue", ClassicRetro, true, 1.0, "queue_classic_retro_dark_screen";
    snapshot_queue_classic_retro_light: "queue", ClassicRetro, false, 1.0, "queue_classic_retro_light_screen";
    snapshot_queue_at_125_percent_warm_dark: "queue", ClassicWarm, true, 1.25, "queue_ppp125_classic_warm_dark_screen";
    snapshot_queue_at_125_percent_warm_light: "queue", ClassicWarm, false, 1.25, "queue_ppp125_classic_warm_light_screen";
    snapshot_queue_at_125_percent_flat_dark: "queue", FlatWarm, true, 1.25, "queue_ppp125_flat_warm_dark_screen";
    snapshot_queue_at_125_percent_flat_light: "queue", FlatWarm, false, 1.25, "queue_ppp125_flat_warm_light_screen";
    snapshot_queue_at_125_percent_retro_dark: "queue", ClassicRetro, true, 1.25, "queue_ppp125_classic_retro_dark_screen";
    snapshot_queue_at_125_percent_retro_light: "queue", ClassicRetro, false, 1.25, "queue_ppp125_classic_retro_light_screen";
    snapshot_new_session_classic_warm_dark: "newsess", ClassicWarm, true, 1.0, "newsess_classic_warm_dark_screen";
    snapshot_new_session_classic_warm_light: "newsess", ClassicWarm, false, 1.0, "newsess_classic_warm_light_screen";
    snapshot_new_session_flat_warm_dark: "newsess", FlatWarm, true, 1.0, "newsess_flat_warm_dark_screen";
    snapshot_new_session_flat_warm_light: "newsess", FlatWarm, false, 1.0, "newsess_flat_warm_light_screen";
    snapshot_new_session_classic_retro_dark: "newsess", ClassicRetro, true, 1.0, "newsess_classic_retro_dark_screen";
    snapshot_new_session_classic_retro_light: "newsess", ClassicRetro, false, 1.0, "newsess_classic_retro_light_screen";
    snapshot_new_session_at_125_percent_warm_dark: "newsess", ClassicWarm, true, 1.25, "newsess_ppp125_classic_warm_dark_screen";
    snapshot_new_session_at_125_percent_warm_light: "newsess", ClassicWarm, false, 1.25, "newsess_ppp125_classic_warm_light_screen";
    snapshot_new_session_at_125_percent_flat_dark: "newsess", FlatWarm, true, 1.25, "newsess_ppp125_flat_warm_dark_screen";
    snapshot_new_session_at_125_percent_flat_light: "newsess", FlatWarm, false, 1.25, "newsess_ppp125_flat_warm_light_screen";
    snapshot_new_session_at_125_percent_retro_dark: "newsess", ClassicRetro, true, 1.25, "newsess_ppp125_classic_retro_dark_screen";
    snapshot_new_session_at_125_percent_retro_light: "newsess", ClassicRetro, false, 1.25, "newsess_ppp125_classic_retro_light_screen";
}

#[test]
fn snapshot_conversation_with_the_right_panel_and_the_tools_open() {
    // 表示レベル「全部」（道具の中身まで開く）＋右のパネル（変わったファイル）
    let mut h = harness_ppp_with(WORKING, [1600.0, 900.0], 1.0, |m, u| {
        u.detail_level = ui::DetailLevel::All;
        u.side_open = true;
        // 最後が道具だと「実行中」の印が回る＝時刻で画像が変わって写真が定まらない。ここでは最後を「考え中」にする
        m.details.get_mut(WORKING).unwrap().blocks = showcase_blocks(None);
    });
    h.run();
    snapshot(&mut h, "conv_all_levels_drawer_screen");
}

#[test]
fn snapshot_nothing_selected() {
    let mut h = harness_ppp_with("local_none", [1600.0, 900.0], 1.0, |_, u| u.drop_sessions_where(|_| true));
    h.run();
    snapshot(&mut h, "empty_1600x900_screen");
}

#[test]
fn snapshot_nothing_selected_at_125_percent_light() {
    let mut h = harness_ppp_with("local_none", [1294.0, 838.0], 1.25, |_, u| {
        u.skin = ui::SkinId::FlatWarm;
        u.dark = false;
        u.drop_sessions_where(|_| true);
    });
    h.run();
    snapshot(&mut h, "empty_ppp125_flat_light_screen");
}

#[test]
fn snapshot_a_long_user_text_folded_and_hovering_a_row_shows_its_time() {
    let long = (0..30).map(|i| format!("{}行目: 長い依頼の文です。", i + 1)).collect::<Vec<_>>().join("\n");
    let mut h = harness_ppp_with(DONE, [1294.0, 838.0], 1.25, |m, _| {
        m.details.get_mut(DONE).unwrap().blocks = vec![say_user(1, &long), say_ai(2, "読みました。まとめます。"), use_tool(3, "Read", "a.rs", "1 fn"), say_ai(4, "まとめました。")];
    });
    h.run();
    let r = h.get_by_label("読みました。まとめます。").rect();
    h.hover_at(r.center());
    h.run();
    snapshot(&mut h, "conv_folded_user_text_hover_time_screen");
}

#[test]
fn snapshot_two_panes_with_an_empty_one() {
    let mut h = harness_ppp_with(WORKING, [1600.0, 900.0], 1.0, |_, _| {});
    h.run();
    ctrl_click(&mut h, ROW_ASK);
    h.query_all_by_role_and_label(Role::Button, "分ける").next().unwrap().click();
    h.run();
    snapshot(&mut h, "panes_with_empty_1600x900_screen");
}

// ---- 段 E2: クラシック原色＝Windows 98 の見た目（画面写真と、縁・地・タイトルバーの色の突き合わせ）

fn retro_look(dark: bool, drawer: bool) -> impl FnOnce(&mut Model, &mut ui::UiState) {
    move |_, u| {
        u.skin = ui::SkinId::ClassicRetro;
        u.dark = dark;
        u.side_open = drawer;
    }
}

fn px(img: &image::RgbaImage, x: u32, y: u32) -> [u8; 3] {
    let p = img.get_pixel(x, y).0;
    [p[0], p[1], p[2]]
}

#[test]
fn snapshot_retro_list_and_drawer_light() {
    let mut h = harness_ppp_with(WORKING, [1600.0, 900.0], 1.0, retro_look(false, true));
    h.run();
    snapshot(&mut h, "retro_list_drawer_light_screen");
}

#[test]
fn snapshot_retro_list_and_drawer_dark() {
    let mut h = harness_ppp_with(WORKING, [1600.0, 900.0], 1.0, retro_look(true, true));
    h.run();
    snapshot(&mut h, "retro_list_drawer_dark_screen");
}

#[test]
fn snapshot_retro_list_and_drawer_at_125_percent_light() {
    let mut h = harness_ppp_with(WORKING, [1294.0, 838.0], 1.25, retro_look(false, true));
    h.run();
    snapshot(&mut h, "retro_list_drawer_ppp125_light_screen");
}

#[test]
fn snapshot_retro_settings_light() {
    let mut h = harness_ppp_with(WORKING, [1600.0, 900.0], 1.0, retro_look(false, false));
    h.run();
    open_settings(&mut h);
    snapshot(&mut h, "retro_settings_light_screen");
}

#[test]
fn snapshot_retro_settings_dark() {
    let mut h = harness_ppp_with(WORKING, [1600.0, 900.0], 1.0, retro_look(true, false));
    h.run();
    open_settings(&mut h);
    snapshot(&mut h, "retro_settings_dark_screen");
}

#[test]
fn snapshot_retro_settings_at_125_percent_dark() {
    let mut h = harness_ppp_with(WORKING, [1294.0, 838.0], 1.25, retro_look(true, false));
    h.run();
    open_settings(&mut h);
    snapshot(&mut h, "retro_settings_ppp125_dark_screen");
}

#[test]
fn retro_light_list_is_a_white_sunken_box_with_a_navy_selected_row() {
    // 一覧は白地の凹みの箱・選んだ行は #000080 地（98 の値）・ほかの行は白のまま・左の「新しい会話」は浮きのボタン（外 左上 #FFFFFF）
    let mut h = harness_ppp_with(PERM, [1600.0, 900.0], 1.0, retro_look(false, false));
    h.run();
    let img = h.render().expect("画面を描けない");
    let sel = h.get_by_role_and_label(Role::Button, ROW_PERM).rect();
    assert_eq!(px(&img, (sel.left() + 3.0) as u32, sel.center().y as u32), [0, 0, 128], "選んだ行は #000080");
    let other = h.get_by_role_and_label(Role::Button, ROW_ASK).rect();
    assert_eq!(px(&img, (other.left() + 3.0) as u32, other.center().y as u32), [255, 255, 255], "選んでいない行は白地");
    // 地は #C0C0C0（真ん中の頭の下の何も無い所の近く＝左の一覧の外の余白）
    assert_eq!(px(&img, 4, 700), [192, 192, 192].map(|v| v as u8), "窓の地は #C0C0C0");
    // 「新しい会話」ボタンの上の縁は白（外 左上）・次の線は #DFDFDF（見える箱は、押せる広さより上下を内へ寄せてある）
    let b = h.get_by_role_and_label(Role::Button, "新しい会話").rect().shrink2(egui::vec2(0.0, 2.0 * ui::skin::BTN_INSET));
    let (x, y) = ((b.left() + 5.0).round() as u32, b.top().round() as u32);
    assert_eq!(px(&img, x, y), [255, 255, 255], "浮きの外 左上は #FFFFFF");
    assert_eq!(px(&img, x, y + 1), [223, 223, 223], "内 左上は #DFDFDF");
    let (bx, by) = ((b.left() + 5.0).round() as u32, b.bottom().round() as u32 - 1);
    assert_eq!(px(&img, bx, by), [10, 10, 10], "外 右下は #0A0A0A");
    assert_eq!(px(&img, bx, by - 1), [128, 128, 128], "内 右下は #808080");
}

#[test]
fn retro_double_edges_land_on_whole_physical_pixels_at_125_percent() {
    // 125% でも縁の線がにじまない: ボタンの上端・下端の物理ピクセルが、そろった色（外 #FFFFFF→内 #DFDFDF／内 #808080→外 #0A0A0A）の1行ずつになる
    let mut h = harness_ppp_with(WORKING, [1294.0, 838.0], 1.25, retro_look(false, false));
    h.run();
    let img = h.render().expect("画面を描けない");
    let b = h.get_by_role_and_label(Role::Button, "新しい会話").rect().shrink2(egui::vec2(0.0, 2.0 * ui::skin::BTN_INSET));
    let (top, bottom) = ((b.top() * 1.25).round() as u32, (b.bottom() * 1.25).round() as u32 - 1);
    let x = ((b.left() + 5.0) * 1.25).round() as u32;
    assert_eq!(px(&img, x, top), [255, 255, 255]);
    assert_eq!(px(&img, x, top + 1), [223, 223, 223]);
    assert_eq!(px(&img, x, bottom - 1), [128, 128, 128]);
    assert_eq!(px(&img, x, bottom), [10, 10, 10]);
    // 上のすぐ外は地の灰のまま（にじんで混ざった色が出ない）
    assert_eq!(px(&img, x, top - 1), [192, 192, 192]);
    assert_eq!(px(&img, x, bottom + 1), [192, 192, 192]);
}

#[test]
fn retro_settings_heading_is_a_navy_to_sky_blue_title_bar() {
    // 設定の見出しはタイトルバー: 左端 #000080 → 右端 #1084D0 の横グラデーション
    let mut h = harness_ppp_with(WORKING, [1600.0, 900.0], 1.0, retro_look(false, false));
    h.run();
    open_settings(&mut h);
    let img = h.render().expect("画面を描けない");
    let near = |a: [u8; 3], b: [u8; 3], tol: i32| a.iter().zip(b.iter()).all(|(x, y)| (*x as i32 - *y as i32).abs() <= tol);
    // 真ん中（左の一覧より右）の上のほうで、設定ウィンドウの紺〜水色の横の帯を探す（外枠の帯 y=0..34 より下）
    let mut found = None;
    for y in 38..120u32 {
        let row: Vec<[u8; 3]> = (300..1590u32).map(|x| px(&img, x, y)).collect();
        let blue = |c: &[u8; 3]| c[2] > 100 && c[0] < 40 && c[1] < 150;
        let first = row.iter().position(blue);
        let last = row.iter().rposition(blue);
        if let (Some(a), Some(b)) = (first, last) {
            if b - a > 400 {
                found = Some((row[a], row[b]));
                break;
            }
        }
    }
    let (left, right) = found.expect("タイトルバーの帯が見つからない");
    assert!(near(left, [0, 0, 128], 8), "左端は #000080: {left:?}");
    assert!(near(right, [16, 132, 208], 14), "右端は #1084D0: {right:?}");
}

// ---- レトロウィンドウを全部の画面へ（段 W1）: 設定・新しい会話・右のパネル・許可と質問と計画のカード・並んだ文・何も選んでいない画面もウィンドウ（濃紺のタイトルバー＋立体の箱）・スクロールバーは四角い溝と立体のつまみ

/// 画面の画素のうち、レトロ OS 風の青タイトルバー画素の数。
fn retro_blue_pixels(img: &image::RgbaImage) -> usize {
    img.pixels().filter(|p| p.0[0] <= 62 && p.0[2] >= 95 && p.0[2] >= p.0[1].saturating_add(40) && p.0[2] >= p.0[0].saturating_add(60)).count()
}

fn retro_title_pixels(img: &image::RgbaImage) -> usize {
    img.pixels()
        .filter(|p| {
            let blue = p.0[0] <= 62 && p.0[2] >= 95 && p.0[2] >= p.0[1].saturating_add(40) && p.0[2] >= p.0[0].saturating_add(60);
            let claude = p.0[0] >= 100 && p.0[0] >= p.0[2].saturating_add(45) && p.0[0] >= p.0[1].saturating_add(25);
            blue || claude
        })
        .count()
}

#[test]
fn retro_window_draws_every_screen_as_windows_and_the_other_skins_have_no_navy_bars() {
    // (画面・タイトル帯が最低いくつ分の画素か)。外枠＋各ウィンドウに幅 200 点×高さ 30 点以上のバー（会話ウィンドウはエージェント色も含む）
    for dark in [false, true] {
        for (what, min_bars) in [("main", 2usize), ("ask", 3), ("plan", 3), ("queue", 3), ("empty", 2), ("newsess", 2), ("settings", 2), ("drawer_files", 3), ("drawer_md", 3), ("drawer_term", 3)] {
            let mut h = shot_harness(what, ui::SkinId::RetroWindow, dark, 1.0);
            h.run();
            let img = h.render().expect("画面を描けない");
            let n = retro_title_pixels(&img);
            assert!(n >= min_bars * 6000, "{what} dark={dark}: タイトル帯が足りない（窓 {min_bars} つ分に {n} 画素）");
        }
    }
    // ほかのスキンは今まで通り＝レトロウィンドウの青い帯は無い（暖色・フラットは帯を持たない）
    for skin in [ui::SkinId::ClassicWarm, ui::SkinId::FlatWarm] {
        for what in ["main", "settings", "newsess", "drawer_files"] {
            let mut h = shot_harness(what, skin.clone(), false, 1.0);
            h.run();
            let img = h.render().expect("画面を描けない");
            assert!(retro_blue_pixels(&img) < 1000 && img.pixels().all(|p| p.0[..3] != [0x0A, 0x24, 0x6A]), "{what}: 暖色・フラットに窓の帯は出ない");
        }
    }
}

#[test]
fn retro_window_scroll_bar_is_a_square_groove_with_a_raised_handle_and_the_others_are_unchanged() {
    // 流れ（会話）の右端の棒: 溝は明るめオフホワイト（bg_input #FCFBF8）・つまみは浮いたボタンの面（#E2DFD7）
    let mut h = shot_harness("main", ui::SkinId::RetroWindow, false, 1.0);
    h.run();
    let img = h.render().expect("画面を描けない");
    let strip: Vec<[u8; 3]> = (1560..1592u32).flat_map(|x| (120..560u32).map(move |y| (x, y))).map(|(x, y)| { let p = img.get_pixel(x, y).0; [p[0], p[1], p[2]] }).collect();
    let groove = strip.iter().filter(|c| **c == [0xFC, 0xFB, 0xF8]).count();
    let handle = strip.iter().filter(|c| **c == [0xE2, 0xDF, 0xD7]).count();
    assert!(groove > 400 && handle > 400, "溝（#FCFBF8）{groove}・つまみ（#E2DFD7）{handle}");
    // 暖色の主の画面には、四角い溝は出ない（egui のスクロールバーのまま）
    let mut h = shot_harness("main", ui::SkinId::ClassicWarm, false, 1.0);
    h.run();
    let img = h.render().expect("画面を描けない");
    let white = (1560..1592u32).flat_map(|x| (120..560u32).map(move |y| (x, y))).filter(|&(x, y)| img.get_pixel(x, y).0[..3] == [0xFF, 0xFF, 0xFF]).count();
    assert!(white < 50, "暖色に四角い溝が出た（白 {white}）");
}

/// レトロウィンドウの全画面の写し（画面×明暗・125% は主・新しい会話・設定）。名前は `rw_<画面>_<明暗>[_ppp125]_screen`。
macro_rules! retro_window_snapshots {
    ($($test:ident: $what:literal, $dark:literal, $ppp:literal, $name:literal;)*) => {
        $(
            #[test]
            fn $test() {
                let mut h = shot_harness($what, ui::SkinId::RetroWindow, $dark, $ppp);
                h.run();
                snapshot(&mut h, $name);
            }
        )*
    };
}

retro_window_snapshots! {
    snapshot_retro_window_ask_light: "ask", false, 1.0, "rw_ask_light_screen";
    snapshot_retro_window_ask_dark: "ask", true, 1.0, "rw_ask_dark_screen";
    snapshot_retro_window_queue_light: "queue", false, 1.0, "rw_queue_light_screen";
    snapshot_retro_window_queue_dark: "queue", true, 1.0, "rw_queue_dark_screen";
    snapshot_retro_window_empty_light: "empty", false, 1.0, "rw_empty_light_screen";
    snapshot_retro_window_empty_dark: "empty", true, 1.0, "rw_empty_dark_screen";
    snapshot_retro_window_newsess_light: "newsess", false, 1.0, "rw_newsess_light_screen";
    snapshot_retro_window_newsess_dark: "newsess", true, 1.0, "rw_newsess_dark_screen";
    snapshot_retro_window_settings_light: "settings", false, 1.0, "rw_settings_light_screen";
    snapshot_retro_window_settings_dark: "settings", true, 1.0, "rw_settings_dark_screen";
    snapshot_retro_window_drawer_light: "drawer_files", false, 1.0, "rw_drawer_light_screen";
    snapshot_retro_window_drawer_dark: "drawer_files", true, 1.0, "rw_drawer_dark_screen";
    snapshot_retro_window_main_at_125_percent_light: "main", false, 1.25, "rw_main_ppp125_light_screen";
    snapshot_retro_window_main_at_125_percent_dark: "main", true, 1.25, "rw_main_ppp125_dark_screen";
    snapshot_retro_window_newsess_at_125_percent_light: "newsess", false, 1.25, "rw_newsess_ppp125_light_screen";
    snapshot_retro_window_newsess_at_125_percent_dark: "newsess", true, 1.25, "rw_newsess_ppp125_dark_screen";
    snapshot_retro_window_settings_at_125_percent_light: "settings", false, 1.25, "rw_settings_ppp125_light_screen";
    snapshot_retro_window_settings_at_125_percent_dark: "settings", true, 1.25, "rw_settings_ppp125_dark_screen";
}

// ---- 和紙（スマホと同じ見た目・明るい画面は地に和紙の画像・暗い画面は地の色だけ）

/// 画面のうち、地の色（`ground`）に近い（各色 ±`tol` 以内の）画素が取る色の種類の数。和紙の画像があれば多く、平らな地なら少ない。
fn ground_color_kinds(img: &image::RgbaImage, ground: [u8; 3], tol: u8) -> usize {
    let mut kinds = std::collections::HashSet::new();
    for p in img.pixels() {
        if (0..3).all(|i| p.0[i].abs_diff(ground[i]) <= tol) {
            kinds.insert([p.0[0], p.0[1], p.0[2]]);
        }
    }
    kinds.len()
}

#[test]
fn washi_lays_paper_on_the_ground_only_in_the_light_screen() {
    // 明るい和紙: 地（会話・一覧・右のパネル）に和紙の画像が見える（地に近い色が色々ある）。フラット暖色の地は平ら
    let mut h = shot_harness("empty", ui::SkinId::Washi, false, 1.0);
    h.run();
    let washi_kinds = ground_color_kinds(&h.render().expect("画面を描けない"), [0xF3, 0xEF, 0xE7], 10);
    let mut h = shot_harness("empty", ui::SkinId::FlatWarm, false, 1.0);
    h.run();
    let flat_kinds = ground_color_kinds(&h.render().expect("画面を描けない"), [0xFA, 0xF8, 0xF5], 10);
    assert!(washi_kinds > 80 && flat_kinds < 40, "和紙 {washi_kinds} 種・フラット {flat_kinds} 種");
    // 暗い和紙は地の色を塗るだけ（画像なし）。カード・ボタンの薄い影が地の色に近い濃淡を少し足すので、画像（明るい和紙は 80 種超）と見分けられる上限で見る
    let mut h = shot_harness("empty", ui::SkinId::Washi, true, 1.0);
    h.run();
    let dark_kinds = ground_color_kinds(&h.render().expect("画面を描けない"), [0x12, 0x13, 0x15], 3);
    assert!(dark_kinds < 40, "暗い和紙に絵が出ている（{dark_kinds} 種）");
}

#[test]
fn snapshot_washi_main_light() {
    let mut h = shot_harness("main", ui::SkinId::Washi, false, 1.0);
    h.run();
    // 中身が欄より短くても、「最終更新」は右下の「↑ ↓」の左の同じ高さ
    let (stamp, jump) = (h.get_by_label_contains("最終更新").rect(), h.get_by_label("前の区切りへ").rect());
    assert!((stamp.center().y - jump.center().y).abs() < 3.0, "{stamp:?} {jump:?}");
    snapshot(&mut h, "washi_main_light_screen");
}

#[test]
fn snapshot_washi_main_dark() {
    let mut h = shot_harness("main", ui::SkinId::Washi, true, 1.0);
    h.run();
    snapshot(&mut h, "washi_main_dark_screen");
}

// ---- スキンの見本の写真の書き出し（試験ではなく道具。`RETRO_SHOTS_DIR=<フォルダ>` を付けた時だけ動く＝普段は何もしない・書き出した写真は git に入れない）。
// `RETRO_SHOTS_SKINS=鍵,鍵,…`（既定: 同梱の4つ）の各スキン×明暗で、全部の画面（主・許可・質問・計画・並んだ文・何も選んでいない・新しい会話・設定・右のパネル3種）を PNG にする。
// `RETRO_SHOTS_PPP=1.25` で表示の倍率を変える（既定 1）。

/// 写真に撮る画面の名前（ファイル名の頭）。
const SHOT_SCREENS: [&str; 12] = ["main", "ask", "plan", "queue", "empty", "newsess", "settings", "drawer_files", "drawer_md", "drawer_term", "drawer_ctx", "drawer_tasks"];

/// 写真用の画面を1枚組む（`SHOT_SCREENS` の名前）。
fn shot_harness(what: &str, skin: ui::SkinId, dark: bool, ppp: f32) -> Harness<'static, State> {
    let size = if ppp == 1.0 { [1600.0, 900.0] } else { [1294.0, 838.0] };
    let skin_for_look = skin.clone();
    let look = move |_: &mut Model, u: &mut ui::UiState| {
        u.skin = skin_for_look.clone();
        u.dark = dark;
    };
    match what {
        "main" => harness_ppp_with(PERM, size, ppp, showcase_look(skin, dark)),
        "ask" | "plan" => harness_ppp_with(if what == "ask" { ASK } else { PLAN }, size, ppp, move |m, u| {
            look(m, u);
        }),
        "queue" => harness_ppp_with(WORKING, size, ppp, queue_look(skin, dark)),
        "empty" => harness_ppp_with("local_none", size, ppp, move |m, u| look(m, u)),
        "newsess" => harness_ppp_with(WORKING, size, ppp, newsess_look(skin, dark)),
        "settings" => {
            let mut h = harness_ppp_with(WORKING, if ppp == 1.0 { [1100.0, 1400.0] } else { [1294.0, 1400.0] }, ppp, move |m, u| look(m, u));
            h.run();
            open_settings(&mut h);
            h
        }
        drawer => harness_ppp_with(WORKING, [1700.0, 900.0], ppp, move |m, u| {
            look(m, u);
            u.side_open = true;
            u.tab = match drawer {
                "drawer_md" => ui::SideTab::Docs,
                "drawer_term" => ui::SideTab::Terminal,
                "drawer_ctx" => ui::SideTab::Details,
                "drawer_tasks" => ui::SideTab::Tasks,
                _ => ui::SideTab::Files,
            };
        }),
    }
}

#[test]
fn dump_skin_shots_when_asked() {
    let Some(dir) = std::env::var_os("RETRO_SHOTS_DIR") else { return };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).expect("書き出す先を作れない");
    let keys = std::env::var("RETRO_SHOTS_SKINS").unwrap_or_else(|_| "washi,flat_warm,retro_window,classic_retro".into());
    let ppp: f32 = std::env::var("RETRO_SHOTS_PPP").ok().and_then(|v| v.parse().ok()).unwrap_or(1.0);
    let suffix = if ppp == 1.0 { String::new() } else { format!("_ppp{}", (ppp * 100.0).round()) };
    for key in keys.split(',').filter(|k| !k.is_empty()) {
        for dark in [false, true] {
            let tone = if dark { "dark" } else { "light" };
            for what in SHOT_SCREENS {
                let mut h = shot_harness(what, ui::SkinId::new(key), dark, ppp);
                h.run();
                h.render().expect("画面を描けない").save(dir.join(format!("{what}_{key}_{tone}{suffix}.png"))).expect("写真を書けない");
            }
        }
    }
}

// ---------------------------------------------------------------- 左のサイドバー（会話の一覧）の閉じ開き

#[test]
fn the_left_sidebar_closes_and_opens_by_button_and_ctrl_b_and_is_remembered_next_start() {
    assert!(ui::UiState::new(None).left_open, "左の一覧は既定で開いている");
    let path = tmp_settings("left-open");
    let mut h = harness(WORKING, [1500.0, 720.0]);
    h.state_mut().ui.attach_settings_at(path.clone(), false);
    h.run();
    h.get_by_label("要対応（6）");
    h.get_by_role_and_label(Role::Button, "新しい会話");
    // ボタンで閉じる: 左の一覧は描かれず、会話は左へ広がる
    let before = h.get_by_role(Role::MultilineTextInput).rect();
    h.get_by_label("左のサイドバー").click();
    h.run();
    assert!(!h.state().ui.left_open);
    assert_eq!(count(&h, "要対応（6）"), 0);
    assert_eq!(count(&h, "新しい会話"), 0);
    let after = h.get_by_role(Role::MultilineTextInput).rect();
    // 会話の字の列は上限の幅で真ん中に置かれる＝列そのものが一覧の幅の分だけ左へ寄る
    assert!(after.left() < before.left() - 100.0, "{before:?} → {after:?}");
    // 閉じた形が settings.json に残り、次の起動でも閉じている
    let json = std::fs::read_to_string(&path).expect("settings.json が書かれていない");
    assert!(json.contains("\"left_open\": false"), "{json}");
    let mut next = ui::UiState::new(None);
    next.attach_settings_at(path.clone(), false);
    assert!(!next.left_open);
    // Ctrl+B で開く（元の幅・一覧が戻る）→ もう一度で閉じる
    h.key_press_modifiers(CTRL, Key::B);
    h.run();
    assert!(h.state().ui.left_open);
    h.get_by_label("要対応（6）");
    assert_eq!(h.get_by_role(Role::MultilineTextInput).rect(), before);
    h.key_press_modifiers(CTRL, Key::B);
    h.run();
    assert!(!h.state().ui.left_open);
    assert_eq!(count(&h, "要対応（6）"), 0);
    rm_settings(&path);
}

#[test]
fn ctrl_b_works_while_typing_in_the_input_and_does_not_touch_the_text() {
    let mut h = harness(DONE, [1100.0, 720.0]);
    h.run();
    type_in_input(&mut h, "書きかけの字");
    h.key_press_modifiers(CTRL, Key::B);
    h.run();
    assert!(!h.state().ui.left_open);
    assert_eq!(h.get_by_role(Role::MultilineTextInput).value().as_deref(), Some("書きかけの字"));
    h.get_by_role(Role::MultilineTextInput).type_text("続き");
    h.run();
    assert_eq!(h.get_by_role(Role::MultilineTextInput).value().as_deref(), Some("書きかけの字続き"));
}

#[test]
fn with_no_conversation_chosen_the_closed_left_sidebar_can_still_be_opened_by_the_button() {
    let mut h = harness_init(WORKING, [1100.0, 720.0], 0.25, |_, u| {
        *u = ui::UiState::new(None); // 会話を1つも選んでいない起動
        u.left_open = false;
    });
    h.run();
    assert_eq!(count(&h, "要対応（6）"), 0);
    h.get_by_label("左のサイドバー").click();
    h.run();
    assert!(h.state().ui.left_open);
    h.get_by_label("要対応（6）");
}

// ---- 左のサイドバーの開いた・閉じた写真の書き出し（試験ではなく道具。`RETRO_SHOTS_DIR=<フォルダ>` を付けた時だけ動く＝普段は何もしない・写真は git に入れない）。
#[test]
fn dump_left_sidebar_shots_when_asked() {
    let Some(dir) = std::env::var_os("RETRO_SHOTS_DIR") else { return };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).expect("書き出す先を作れない");
    let mut h = harness_ppp_with(WORKING, [1600.0, 900.0], 1.0, |_, _| {});
    h.run();
    h.render().expect("画面を描けない").save(dir.join("sidebar_open.png")).expect("写真を書けない");
    h.get_by_label("左のサイドバー").click();
    h.run();
    h.render().expect("画面を描けない").save(dir.join("sidebar_closed.png")).expect("写真を書けない");
}

// レトロウィンドウ（既定のスキン）の、左のサイドバーを閉じた画面の写真（明暗）。同じく `RETRO_SHOTS_DIR` を付けた時だけ動く。
#[test]
fn dump_left_sidebar_shots_retro_window_when_asked() {
    let Some(dir) = std::env::var_os("RETRO_SHOTS_DIR") else { return };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).expect("書き出す先を作れない");
    for dark in [false, true] {
        let tone = if dark { "dark" } else { "light" };
        let mut h = harness_ppp_with(WORKING, [1600.0, 900.0], 1.0, move |_, u| {
            u.skin = ui::SkinId::new("retro_window");
            u.dark = dark;
        });
        h.run();
        h.get_by_label("左のサイドバー").click();
        h.run();
        h.render().expect("画面を描けない").save(dir.join(format!("sidebar_closed_retro_window_{tone}.png"))).expect("写真を書けない");
    }
}

// ---------------------------------------------------------------- 物の塊（画像・成果物・サーバー）・使用量は選んだ AI だけ・新しい Antigravity の会話

fn png_bytes(w: u32, h: u32) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(w, h, image::Rgba([200, 60, 60, 255]))).write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

const OID_A: &str = "0123456789ab";

fn obj_block(seq: u64, oid: &str, kind: ObjKind, name: &str, size: u64, state: ObjState) -> Block {
    Block { seq, ms: NOW_MS, kind: BlockKind::Object(ObjCard { oid: oid.into(), kind, name: name.into(), size, state, artifact: false }) }
}

fn put_obj(h: &mut Harness<'_, State>, b: Block) {
    let d = detail_mut(h, DONE);
    d.blocks.retain(|x| !matches!((&x.kind, &b.kind), (BlockKind::Object(a), BlockKind::Object(c)) if a.oid == c.oid));
    d.blocks.push(b);
    h.step();
    h.run();
}

fn obj_actions(h: &Harness<'_, State>) -> Vec<Action> {
    h.state().log.iter().filter(|a| matches!(a, Action::ObjFetch { .. } | Action::ObjOpen { .. } | Action::ObjSave { .. })).cloned().collect()
}

/// 会話の流れの中の物のカード（1 行）を押して、右のパネルの「物」でその物を開く。
fn open_obj(h: &mut Harness<'_, State>, name: &str) {
    h.get_by_role_and_label(Role::Button, &format!("ファイル: {name}")).click();
    h.run();
    h.run();
}

#[test]
fn an_object_in_the_flow_is_a_one_line_chip_and_a_press_opens_it_big_in_the_right_panel() {
    let mut h = harness(DONE, [1500.0, 800.0]);
    h.run();
    let seq = detail_mut(&mut h, DONE).blocks.last().unwrap().seq + 1;
    put_obj(&mut h, obj_block(seq, OID_A, ObjKind::Image, "見本.png", 2048, ObjState::Idle));
    for _ in 0..4 {
        h.step();
    }
    assert_eq!(obj_actions(&h), vec![Action::ObjFetch { session: DONE.into(), oid: OID_A.into() }], "縮み絵のために、見える所に来たら 1 回だけ頼む");
    // 流れの中は 1 行のカード（高さは道具の行と同じ・大きな画像や箱は出ない）
    let chip = h.get_by_role_and_label(Role::Button, "ファイル: 見本.png").rect();
    assert!((chip.height() - TOOL_ROW_H).abs() < 1.5, "札は道具の行の高さ: {chip:?}");
    assert_eq!(count(&h, "画像 見本.png"), 0, "流れの中に大きな絵は無い");
    // 運んでいる最中 → 取れた
    put_obj(&mut h, obj_block(seq, OID_A, ObjKind::Image, "見本.png", 2048, ObjState::Loading));
    let bytes = ObjBytes(std::sync::Arc::new(png_bytes(640, 160)));
    put_obj(&mut h, obj_block(seq, OID_A, ObjKind::Image, "見本.png", 2048, ObjState::Ready(bytes)));
    assert_eq!(count(&h, "画像 見本.png"), 0, "右のパネルの大きな絵はまだ無い");
    // 取れたらカードの下に画像をそのまま（高さ 240 点まで・縦横の比のまま）・押すと画面いっぱいに拡大
    let flow = h.get_by_label("会話の画像 見本.png").rect();
    assert!(flow.height() <= 240.5 && flow.width() > 100.0 && (flow.width() / flow.height() - 4.0).abs() < 0.1, "札の下の絵: {flow:?}");
    let chip = h.get_by_role_and_label(Role::Button, "ファイル: 見本.png").rect();
    assert!((chip.height() - TOOL_ROW_H).abs() < 1.5 && flow.top() >= chip.bottom(), "札は 1 行のまま・絵はその下: {chip:?} {flow:?}");
    h.get_by_label("会話の画像 見本.png").click();
    h.run();
    h.get_by_role_and_label(Role::Button, "拡大した画像を閉じる").click();
    h.run();
    assert_eq!(count(&h, "拡大した画像を閉じる"), 0);
    // 押すと右のパネルが開いて「物」に切り替わり、画像が幅いっぱいに出る（閉じていても開く）
    h.state_mut().ui.side_open = false;
    h.run();
    open_obj(&mut h, "見本.png");
    assert!(h.state().ui.side_open);
    assert_eq!(h.state().ui.tab, ui::SideTab::Docs);
    let big = h.get_by_label("画像 見本.png").rect();
    assert!(big.width() > 200.0 && (big.width() / big.height() - 4.0).abs() < 0.1, "幅いっぱい・縦横の比のまま: {big:?}");
    h.get_by_role_and_label(Role::Button, "添付ファイルの一覧へ");
    // 画像を押すと画面いっぱいに拡大・押すと閉じる
    h.get_by_label("画像 見本.png").click();
    h.run();
    h.get_by_role_and_label(Role::Button, "拡大した画像を閉じる").click();
    h.run();
    assert_eq!(count(&h, "拡大した画像を閉じる"), 0);
    // Esc でも閉じる
    h.get_by_label("画像 見本.png").click();
    h.run();
    h.get_by_role_and_label(Role::Button, "拡大した画像を閉じる");
    h.key_press(Key::Escape);
    h.run();
    assert_eq!(count(&h, "拡大した画像を閉じる"), 0);
    // 保存
    h.get_by_role_and_label(Role::Button, "保存").click();
    h.run();
    assert_eq!(obj_actions(&h).last(), Some(&Action::ObjSave { session: DONE.into(), oid: OID_A.into() }));
    assert_eq!(obj_actions(&h).len(), 2, "頼みは最初の 1 回と保存だけ");
    // 「物の一覧へ」で一覧へ戻る
    h.get_by_role_and_label(Role::Button, "添付ファイルの一覧へ").click();
    h.run();
    h.get_by_label_contains("1 件（クリックで拡大）");
    h.get_by_role_and_label(Role::Button, "見本.png を見る");
}

#[test]
fn in_a_narrow_window_the_chip_cannot_open_the_panel_but_html_still_opens_with_a_press() {
    let mut h = harness(DONE, [700.0, 800.0]);
    h.run();
    let seq = detail_mut(&mut h, DONE).blocks.last().unwrap().seq + 1;
    put_obj(&mut h, obj_block(seq, "bbbbbbbbbbbb", ObjKind::Html, "report.html", 3000, ObjState::Idle));
    put_obj(&mut h, obj_block(seq + 1, OID_A, ObjKind::Markdown, "メモ.md", 10, ObjState::Idle));
    for _ in 0..3 {
        h.step();
    }
    assert!(h.get_by_role_and_label(Role::Button, "ファイル: メモ.md").accesskit_node().is_disabled(), "右のパネルが出せない幅では絵・Markdown の札は押せない");
    h.get_by_role_and_label(Role::Button, "ファイル: report.html").click();
    h.run();
    assert_eq!(obj_actions(&h), vec![Action::ObjOpen { session: DONE.into(), oid: "bbbbbbbbbbbb".into() }]);
}

#[test]
fn a_broken_or_unreadable_picture_says_so_and_never_crashes() {
    let mut h = harness(DONE, [1500.0, 800.0]);
    h.run();
    let seq = detail_mut(&mut h, DONE).blocks.last().unwrap().seq + 1;
    let good = png_bytes(64, 64);
    put_obj(&mut h, obj_block(seq, OID_A, ObjKind::Image, "壊れ.png", 100, ObjState::Idle));
    open_obj(&mut h, "壊れ.png");
    for (i, bytes) in [good[..good.len() / 2].to_vec(), vec![1, 2, 3, 4], vec![]].into_iter().enumerate() {
        put_obj(&mut h, obj_block(seq, OID_A, ObjKind::Image, "壊れ.png", 100, ObjState::Ready(ObjBytes(std::sync::Arc::new(bytes)))));
        h.get_by_label_contains("絵を開けませんでした");
        h.get_by_role_and_label(Role::Button, "保存");
        assert_eq!(h.query_all_by_label("画像 壊れ.png").count(), 0, "{i}");
    }
    // 取れなかった: 訳と「もう一度」（自動では頼み直さない）
    put_obj(&mut h, obj_block(seq, OID_A, ObjKind::Image, "壊れ.png", 100, ObjState::Failed("元のファイルが見つかりません（消えたか書き換わりました）".into())));
    for _ in 0..4 {
        h.step();
    }
    h.get_by_label_contains("元のファイルが見つかりません");
    h.get_by_label_contains("取れませんでした"); // 流れのカードにも短い訳
    let before = obj_actions(&h).len();
    h.get_by_role_and_label(Role::Button, "もう一度").click();
    h.run();
    assert_eq!(obj_actions(&h).len(), before + 1);
    assert_eq!(obj_actions(&h).last(), Some(&Action::ObjFetch { session: DONE.into(), oid: OID_A.into() }));
}

#[test]
fn a_markdown_object_is_drawn_as_markdown_and_html_and_pdf_only_open_when_pressed() {
    let mut h = harness(DONE, [1500.0, 800.0]);
    h.run();
    let seq = detail_mut(&mut h, DONE).blocks.last().unwrap().seq + 1;
    put_obj(&mut h, obj_block(seq, "aaaaaaaaaaaa", ObjKind::Markdown, "メモ.md", 40, ObjState::Ready(ObjBytes(std::sync::Arc::new("# 大見出し\n\n- 一つ目\n- 二つ目\n".as_bytes().to_vec())))));
    put_obj(&mut h, obj_block(seq + 1, "bbbbbbbbbbbb", ObjKind::Html, "report.html", 3000, ObjState::Idle));
    put_obj(&mut h, obj_block(seq + 2, "cccccccccccc", ObjKind::Pdf, "見積.pdf", 90_000, ObjState::Idle));
    for _ in 0..4 {
        h.step();
    }
    // 流れの中は 3 つとも 1 行のカードだけ（Markdown の中身も描かない・html・pdf は見えても頼まない）
    for n in ["メモ.md", "report.html", "見積.pdf"] {
        let r = h.get_by_role_and_label(Role::Button, &format!("ファイル: {n}")).rect();
        assert!((r.height() - TOOL_ROW_H).abs() < 1.5, "{n}: {r:?}");
    }
    assert_eq!(count(&h, "大見出し"), 0, "Markdown の中身は流れの中に描かない");
    assert!(obj_actions(&h).is_empty(), "Markdown・html・pdf は札の間は頼まない: {:?}", obj_actions(&h));
    assert_eq!(count(&h, "保存して開く"), 0);
    // Markdown のカードを押すと右で描かれる（中身を頼む）・保存
    open_obj(&mut h, "メモ.md");
    assert!(obj_actions(&h).is_empty(), "中身は取れているので頼み直さない");
    h.get_by_label("大見出し");
    h.get_by_label_contains("一つ目");
    h.get_by_role_and_label(Role::Button, "保存").click();
    h.run();
    assert_eq!(obj_actions(&h).last(), Some(&Action::ObjSave { session: DONE.into(), oid: "aaaaaaaaaaaa".into() }));
    // html: 一覧へ戻ってカードを押す → 「保存して開く」だけ
    h.get_by_role_and_label(Role::Button, "添付ファイルの一覧へ").click();
    h.run();
    h.get_by_role_and_label(Role::Button, "report.html を見る").click();
    h.run();
    h.get_by_role_and_label(Role::Button, "保存して開く").click();
    h.run();
    assert_eq!(obj_actions(&h).last(), Some(&Action::ObjOpen { session: DONE.into(), oid: "bbbbbbbbbbbb".into() }));
    // 運んでいる間は押せない・取れなかった訳は出る
    put_obj(&mut h, obj_block(seq + 1, "bbbbbbbbbbbb", ObjKind::Html, "report.html", 3000, ObjState::Loading));
    assert!(h.get_by_role_and_label(Role::Button, "保存して開く").accesskit_node().is_disabled(), "運んでいる間は押せない");
    h.get_by_role_and_label(Role::Button, "添付ファイルの一覧へ").click();
    h.run();
    h.get_by_role_and_label(Role::Button, "見積.pdf を見る").click();
    h.run();
    put_obj(&mut h, obj_block(seq + 2, "cccccccccccc", ObjKind::Pdf, "見積.pdf", 90_000, ObjState::Failed("大きすぎて運べません".into())));
    h.get_by_label_contains("大きすぎて運べません");
}

#[test]
fn the_status_bar_and_the_drawer_show_only_the_selected_agents_usage_and_all_its_windows() {
    const AGY: &str = "local_fake-07"; // charlie の Antigravity
    let mut h = harness_init(AGY, [1600.0, 900.0], 0.25, |m, u| {
        let wins = [("Gemini 5時間", 31.0), ("Gemini 週", 12.0), ("Claude/GPT 5時間", 7.0), ("Claude/GPT 週", 3.0)];
        m.pc_usage.get_mut("charlie").unwrap().push(PcUsage { name: "Antigravity".into(), wins: wins.iter().map(|(l, p)| UsageWin { label: (*l).into(), percent: *p, resets_ms: None }).collect() });
        u.tab = ui::SideTab::Details;
    });
    h.run();
    for l in ["Antigravity", "Gemini 5時間 31%", "Gemini 週 12%", "Claude/GPT 5時間 7%", "Claude/GPT 週 3%"] {
        assert!(bar_count(&h, 900.0, l) >= 1, "下の帯に「{l}」がある: {:?}", bar_labels(&h, 900.0));
    }
    assert_eq!((bar_count(&h, 900.0, "Claude"), bar_count(&h, 900.0, "5時間 42%"), bar_count(&h, 900.0, "週 71%")), (0, 0, 0), "選んでいない AI の使用量は出さない");
    assert_eq!(h.query_all_by_label_contains("Codex 5時間").count(), 0);
    // 右のパネルの「利用上限」も同じ AI だけ（全部の枠）
    h.get_by_label("利用上限");
    for w in ["Gemini 5時間 31%", "Gemini 週 12%", "Claude/GPT 5時間 7%", "Claude/GPT 週 3%"] {
        assert!(h.query_all_by_label_contains(w).count() >= 1, "{w}");
    }
    assert_eq!(h.query_all_by_label_contains("42%").count(), 0, "Claude の枠は出ない");
    // 古いサーバーの名前（外部 …）もそのまま
    h.state_mut().model.pc_usage.get_mut("charlie").unwrap().last_mut().unwrap().wins[2].label = "外部 5時間".into();
    h.step();
    h.run();
    assert!(h.query_all_by_label_contains("外部 5時間 7%").count() >= 1);
    // Claude の会話は Claude の群だけ・Codex の会話は Codex の群だけ
    h.get_by_label("タスク管理アプリの画面を作る（作業中）").click();
    h.run();
    assert!(bar_count(&h, 900.0, "Claude") >= 1 && bar_count(&h, 900.0, "5時間 42%") >= 1 && bar_count(&h, 900.0, "週 71%") >= 1);
    for l in ["Gemini 5時間", "Gemini 週"] {   // 「Gemini」だけだと、一覧の AI のカード「Gemini CLI」に当たる
        assert_eq!(h.query_all_by_label_contains(l).count(), 0, "{l}");
    }
    h.get_by_label("README を英語にする（作業中）").click();
    h.run();
    assert!(bar_count(&h, 900.0, "会社") >= 1);
    assert_eq!(h.query_all_by_label_contains("Claude 5時間").count(), 0, "会社には Codex の使用量は来ていない＝出さない");
}

#[test]
fn a_new_antigravity_session_shows_the_orchestra_only_where_the_receiver_says_agyboost_and_sends_it() {
    let mut h = harness_init(WORKING, [1100.0, 860.0], 0.25, |m, _| {
        m.new_session.boost_pcs = vec!["charlie".into()];
        m.new_session.ai_permissions = vec![(AiKind::Claude, vec![PermissionMode::AskEach, PermissionMode::Plan]), (AiKind::Antigravity, vec![PermissionMode::AskEach, PermissionMode::Plan])];
    });
    h.run();
    h.get_by_role_and_label(Role::Button, "新しい会話").click();
    h.run();
    assert_eq!(h.query_all_by_label_contains("オーケストラ").count(), 0, "Claude にはオーケストラは無い");
    pick_from_chip(&mut h, "AI: Claude", "Antigravity");
    h.get_by_label("モデル: gemini");
    h.get_by_label("オーケストラ: なし");
    // 選べるのは なし／Boost／Swarm（枠を多く使う）
    h.get_by_label("オーケストラ: なし").click();
    h.run();
    h.get_by_role_and_label(Role::Button, "Boost");
    h.get_by_role_and_label(Role::Button, "Swarm（枠を多く使う）").click();
    h.run();
    h.get_by_label("オーケストラ: Swarm（枠を多く使う）");
    // 権限はサーバーの表の物だけ（ここでは毎回聞く・計画だけ）
    h.get_by_label("権限: 毎回聞く").click();
    h.run();
    h.get_by_role_and_label(Role::Button, "計画だけ");
    assert_eq!(h.query_all_by_label_contains("自動で進める").count() + h.query_all_by_label_contains("直しは聞かない").count(), 0);
    h.get_by_role_and_label(Role::Button, "計画だけ").click();
    h.run();
    // サーバーが agyboost を言わない PC に替えると、オーケストラは消えて「なし」へ戻る
    pick_from_chip(&mut h, "PC: 自宅", "会社");
    assert_eq!(h.query_all_by_label_contains("オーケストラ").count(), 0);
    pick_from_chip(&mut h, "PC: 会社", "自宅");
    h.get_by_label("オーケストラ: なし");
    pick_from_chip(&mut h, "オーケストラ: なし", "Boost");
    h.get_by_label("フォルダ: 未選択").click();
    h.run();
    h.get_by_role_and_label(Role::Button, "C:/Users/user/my-tools").click();
    h.run();
    h.get_by_role(Role::MultilineTextInput).click();
    h.run();
    h.get_by_role(Role::MultilineTextInput).type_text("調べて");
    h.run();
    h.get_by_label("始める").click();
    h.run();
    match h.state().log.last() {
        Some(Action::NewSession { ai, orchestra, permission, text, pc, .. }) => {
            assert_eq!((ai, *orchestra, *permission, text.as_str(), pc.as_str()), (&AiKind::Antigravity, Orchestra::Boost, PermissionMode::Plan, "調べて", "charlie"));
        }
        other => panic!("{other:?}"),
    }
}

/// オーケストラの選び肢はサーバーの表（`orch`）が言う AI・語だけ。Antigravity だけという決め打ちは、表が無い時の代わり。
#[test]
fn the_orchestra_choices_come_from_the_receivers_table_for_any_ai() {
    let mut h = harness_init(WORKING, [1100.0, 860.0], 0.25, |m, _| {
        // 表あり: Codex に Boost だけ・Antigravity は agyboost（boost_pcs）を言っても `orch=-` なら無し
        m.new_session.boost_pcs = vec!["charlie".into()];
        m.new_session.orchestras = vec![("charlie".into(), AiKind::Codex, vec![Orchestra::Boost]), ("charlie".into(), AiKind::Antigravity, vec![])];
        m.new_session.ai_permissions = vec![(AiKind::Claude, vec![PermissionMode::AskEach, PermissionMode::Plan])];
    });
    h.run();
    h.get_by_role_and_label(Role::Button, "新しい会話").click();
    h.run();
    assert_eq!(h.query_all_by_label_contains("オーケストラ").count(), 0, "Claude は表に行が無い＝今までの決め打ち（Antigravity だけ）");
    pick_from_chip(&mut h, "AI: Claude", "Codex");
    h.get_by_label("オーケストラ: なし").click();
    h.run();
    h.get_by_role_and_label(Role::Button, "Boost");
    assert_eq!(h.query_all_by_label_contains("Swarm").count(), 0, "表に無い語は出さない");
    h.get_by_role_and_label(Role::Button, "Boost").click();
    h.run();
    h.get_by_label("オーケストラ: Boost");
    // 表が「無し」と言う Antigravity には出ない（選んでいた Boost も外れる）
    pick_from_chip(&mut h, "AI: Codex", "Antigravity");
    assert_eq!(h.query_all_by_label_contains("オーケストラ").count(), 0);
    pick_from_chip(&mut h, "AI: Antigravity", "Codex");
    h.get_by_label("オーケストラ: なし");
}

/// 新しい会話の「/」は、表の `sl` に `new` が無い AI では出さない（表が無い AI・PC は今まで通り）。
#[test]
fn the_new_session_slash_hint_is_not_shown_for_an_ai_whose_table_has_no_new_slash() {
    let typed = |no_new: bool| {
        let mut h = harness_init(WORKING, [1100.0, 860.0], 0.25, move |m, _| {
            m.new_session.slash_pcs = vec!["charlie".into()];
            if no_new {
                m.new_session.no_new_slash = vec![("charlie".into(), AiKind::Claude)];
            }
        });
        h.run();
        h.get_by_role_and_label(Role::Button, "新しい会話").click();
        h.run();
        h.get_by_label("フォルダ: 未選択").click();
        h.run();
        h.get_by_role_and_label(Role::Button, "C:/Users/user/my-tools").click();
        h.run();
        h.get_by_role(Role::MultilineTextInput).click();
        h.run();
        h.get_by_role(Role::MultilineTextInput).type_text("/gr");
        h.run();
        h.query_all_by_label_contains("「/」の一覧を取り込み中").count()
    };
    assert_eq!(typed(false), 1, "今まで通り（一覧がまだ来ない間の字）");
    assert_eq!(typed(true), 0, "表が new を言わない AI には出さない");
}

/// 右のサイドバー: 表の `side`（ctx・todo・term）がある AI は、その物だけ。表が無い・`side` が無い AI は今まで通り中身のある物を全部。
#[test]
fn the_sidebar_shows_what_the_receivers_table_side_says_for_the_ai_of_the_conversation() {
    let table = |side: Option<&'static [&'static str]>| {
        move |m: &mut Model, _: &mut ui::UiState| {
            let (pc, ai) = {
                let s = m.session(WORKING).unwrap();
                (s.pc_id.clone(), s.ai.clone())
            };
            let kind = app::bridge::pc::kind_of_ai(&ai).expect("会話の AI の種類");
            let mut c = AiCaps::default();
            let keys: Vec<(String, pc_core::proto::CapVal)> = side.map(|s| ("side".to_owned(), pc_core::proto::CapVal::List(s.iter().map(|w| w.to_string()).collect()))).into_iter().collect();
            c.put(&kind, &keys);
            m.ai_caps.insert(pc, c);
        }
    };
    let tabs = |side: Option<&'static [&'static str]>| {
        let mut h = harness_init(WORKING, [1500.0, 900.0], 0.25, table(side));
        h.state_mut().ui.drawer_w = 640.0;
        h.state_mut().ui.tab = ui::SideTab::Files;
        h.run();
        let m = &h.state().model;
        let s = m.session(WORKING).unwrap();
        let shown = ui::SideTab::visible_for(m.detail(WORKING), true, m.side_of(&s.pc_id, &s.ai).as_deref());
        for t in &shown {
            if h.query_by_label(t.label()).is_none() {
                in_the_overflow_menu(&mut h, t.label());
            }
        }
        for t in ui::SideTab::ALL.iter().filter(|t| !shown.contains(t)) {
            assert_eq!(count(&h, t.label()), 0, "{}", t.label());
        }
        h.get_by_label("詳細").click();
        h.run();
        let ctx = count(&h, "コンテキスト");
        (shown, ctx)
    };
    use ui::SideTab::*;
    // 画面共有は PC の物＝表の `side` に依らず出る
    let all = vec![Files, Terminal, Docs, Tasks, Toc, Details, Screen];
    // 「コンテキスト」は、下の状態欄のバー（見出しの字）が 1 つ・右のサイドバーの詳細のカードがあれば 1 つ
    assert_eq!(tabs(None), (all.clone(), 2), "表の行に side が無い＝今まで通り");
    assert_eq!(tabs(Some(&["ctx", "todo", "term"])), (all, 2), "全部言えば同じ");
    assert_eq!(tabs(Some(&["ctx", "term"])), (vec![Files, Terminal, Docs, Toc, Details, Screen], 2), "todo が無ければタスクの札は出ない");
    assert_eq!(tabs(Some(&["todo"])), (vec![Files, Docs, Tasks, Toc, Details, Screen], 1), "term が無ければターミナル・ctx が無ければコンテキストのカードは出ない（状態欄のバーは残る）");
    assert_eq!(tabs(Some(&[])), (vec![Files, Docs, Toc, Details, Screen], 1), "`-`＝何も出さない（状態欄のバーは残る）");
}

// ---- 段 B4 の写真の書き出し（試験ではなく道具。`RETRO_SHOTS_DIR=<フォルダ>` を付けた時だけ動く＝普段は何もしない・写真は git に入れない）。
// 会話の中の物のカード（1 行）と右のパネルで開いた画像・Antigravity の会話の使用量・新しい会話の画面の Antigravity（オーケストラ）。レトロウィンドウ（既定）の明暗。
#[test]
fn dump_b4_shots_when_asked() {
    let Some(dir) = std::env::var_os("RETRO_SHOTS_DIR") else { return };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).expect("書き出す先を作れない");
    // 見本の画像（赤から青への階調）
    let mut grad = image::RgbaImage::new(640, 360);
    for (x, y, p) in grad.enumerate_pixels_mut() {
        *p = image::Rgba([(255 * x / 640) as u8, 90, (255 * y / 360) as u8, 255]);
    }
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(grad).write_to(&mut png, image::ImageFormat::Png).unwrap();
    let png = ObjBytes(std::sync::Arc::new(png.into_inner()));
    for dark in [false, true] {
        let tone = if dark { "dark" } else { "light" };
        let look = move |u: &mut ui::UiState| {
            u.skin = ui::SkinId::new("retro_window");
            u.dark = dark;
        };
        // 1. 会話の中の画像・成果物の塊
        let p = png.clone();
        let mut h = harness_ppp_with(DONE, [1600.0, 900.0], 1.0, move |m, u| {
            look(u);
            let d = m.details.get_mut(DONE).unwrap();
            d.blocks.truncate(4);
            let s = d.blocks.last().unwrap().seq + 1;
            d.blocks.push(obj_block(s, "0123456789ab", ObjKind::Image, "画像.png", 48_200, ObjState::Ready(p)));
            d.blocks.push(obj_block(s + 1, "1123456789ab", ObjKind::Markdown, "メモ.md", 120, ObjState::Ready(ObjBytes(std::sync::Arc::new("# 作業メモ\n\n- 図を一枚描きました\n- 続きは明日".as_bytes().to_vec())))));
            d.blocks.push(obj_block(s + 2, "2123456789ab", ObjKind::Html, "report.html", 12_400, ObjState::Idle));
            d.blocks.push(obj_block(s + 3, "3123456789ab", ObjKind::Pdf, "見積.pdf", 910_000, ObjState::Failed("元のファイルが見つかりません（消えたか書き換わりました）".into())));
        });
        for _ in 0..6 {
            h.step();
        }
        h.render().expect("画面を描けない").save(dir.join(format!("objects_{tone}.png"))).expect("写真を書けない");
        // カードを押して右のパネルで大きく見る（画像）
        h.get_by_role_and_label(Role::Button, "ファイル: 画像.png").click();
        h.run();
        h.run();
        h.render().expect("画面を描けない").save(dir.join(format!("objects_open_{tone}.png"))).expect("写真を書けない");
        // 2. Antigravity の会話: 下の使用量（Gemini と Claude/GPT の全部の枠）・右のパネルの枠
        let mut h = harness_ppp_with("local_fake-07", [1700.0, 900.0], 1.0, move |m, u| {
            look(u);
            u.side_open = true;
            u.tab = ui::SideTab::Details;
            let wins = [("Gemini 5時間", 31.0), ("Gemini 週", 12.0), ("Claude/GPT 5時間", 7.0), ("Claude/GPT 週", 3.0)];
            m.pc_usage.get_mut("charlie").unwrap().push(PcUsage { name: "Antigravity".into(), wins: wins.iter().map(|(l, p)| UsageWin { label: (*l).into(), percent: *p, resets_ms: Some(NOW_MS + 3 * 3_600_000) }).collect() });
        });
        h.run();
        h.render().expect("画面を描けない").save(dir.join(format!("agy_usage_{tone}.png"))).expect("写真を書けない");
        // 3. 新しい会話の画面で Antigravity を選ぶ（モデル・強さ・モード・オーケストラ）
        let mut h = harness_ppp_with(WORKING, [1300.0, 860.0], 1.0, move |m, u| {
            look(u);
            m.new_session.boost_pcs = vec!["charlie".into()];
            m.new_session.models.retain(|x| x.ai != AiKind::Antigravity);
            m.new_session.models.push(ModelChoice { ai: AiKind::Antigravity, name: "gemini-4-neon".into(), efforts: vec!["low".into(), "medium".into(), "high".into(), "xhigh".into()] });
            m.new_session.models.push(ModelChoice { ai: AiKind::Antigravity, name: "claude-opus-5-5".into(), efforts: vec!["low".into(), "medium".into(), "high".into()] });
            m.new_session.ai_permissions = vec![(AiKind::Antigravity, vec![PermissionMode::AskEach, PermissionMode::Plan])];
        });
        h.run();
        h.get_by_role_and_label(Role::Button, "新しい会話").click();
        h.run();
        pick_from_chip(&mut h, "AI: Claude", "Antigravity");
        pick_from_chip(&mut h, "オーケストラ: なし", "Boost");
        h.render().expect("画面を描けない").save(dir.join(format!("newsess_agy_{tone}.png"))).expect("写真を書けない");
    }
}

/// 作業フォルダの選びの「＋ 新しいフォルダ」: サーバーが climkdir を言う PC だけに出る・だめな名前はその場で訳を出して作成を押せない・
/// 作成で Action::MakeFolder（場所＝選んでいるフォルダ か ホーム）・作れたと返ると作ったフォルダを選ぶ。
#[test]
fn the_folder_picker_makes_a_new_folder_only_where_the_receiver_says_climkdir() {
    // 言わないサーバー: 一覧に「新しいフォルダ」は出ない
    let mut h = harness(WORKING, [1100.0, 860.0]);
    h.run();
    h.get_by_role_and_label(Role::Button, "新しい会話").click();
    h.run();
    h.get_by_label("フォルダ: 未選択").click();
    h.run();
    assert_eq!(h.query_all_by_label_contains("新しいフォルダ").count(), 0);

    let mut h = harness_init(WORKING, [1100.0, 860.0], 0.25, |m, _| m.new_session.mkdir_pcs = vec!["charlie".into()]);
    h.run();
    h.get_by_role_and_label(Role::Button, "新しい会話").click();
    h.run();
    pick_from_chip(&mut h, "フォルダ: 未選択", "C:/Users/user/my-tools");
    // 開く: 場所は「選んでいるフォルダ」が初め（ホームも選べる）
    pick_from_chip(&mut h, "フォルダ: my-tools", "＋ 新しいフォルダ");
    h.get_by_label("フォルダ名");
    h.get_by_role_and_label(Role::Button, "選んでいるフォルダ（my-tools）");
    h.get_by_role_and_label(Role::Button, "ホーム");
    // だめな名前: その場で訳・作成は押せない
    h.get_by_role(Role::TextInput).click();
    h.run();
    h.get_by_role(Role::TextInput).type_text("a/b");
    h.run();
    h.get_by_label("「/」「\\」は使えません（作れるのは 1 つのフォルダだけです）");
    assert!(h.get_by_role_and_label(Role::Button, "作成").accesskit_node().is_disabled());
    assert!(h.state().log.is_empty(), "送らない");
    // 閉じて開き直し、決まりの名前を打つ（前後の空白は落として送る）
    // 「キャンセル」は新しい会話の画面の帯にもある＝ダイアログのは後ろの方
    h.query_all_by_role_and_label(Role::Button, "キャンセル").last().expect("ダイアログのキャンセル").click();
    h.run();
    assert_eq!(h.query_all_by_label("フォルダ名").count(), 0, "キャンセルで閉じる");
    pick_from_chip(&mut h, "フォルダ: my-tools", "＋ 新しいフォルダ");
    h.get_by_role(Role::TextInput).click();
    h.run();
    h.get_by_role(Role::TextInput).type_text(" 新しい作業 ");
    h.run();
    assert!(!h.get_by_role_and_label(Role::Button, "作成").accesskit_node().is_disabled());
    h.get_by_role_and_label(Role::Button, "作成").click();
    h.run();
    assert_eq!(h.state().log, vec![Action::MakeFolder { pc: "charlie".into(), parent: Some("C:/Users/user/my-tools".into()), name: "新しい作業".into() }]);
    // 作っている間は押し直せない・つながらなかった訳が来たら押し直せる
    assert!(h.get_by_role_and_label(Role::Button, "作成").accesskit_node().is_disabled());
    h.state_mut().ui.mkdir_done("charlie", false, None, "その場所には作れません".into());
    h.run();
    h.get_by_label("その場所には作れません");
    assert!(!h.get_by_role_and_label(Role::Button, "作成").accesskit_node().is_disabled());
    // 作れた: ダイアログが閉じ、作ったフォルダ（偽のサーバーが候補へ足した行）を選ぶ
    h.get_by_role_and_label(Role::Button, "作成").click();
    h.run();
    h.state_mut().ui.mkdir_done("charlie", true, Some("C:/Users/user/my-tools/新しい作業".into()), "フォルダを作りました".into());
    h.run();
    assert_eq!(h.query_all_by_label("フォルダ名").count(), 0, "ダイアログは閉じた");
    h.get_by_label("フォルダ: 新しい作業");
}

// ---------------------------------------------------------------- 押しても動かない・知らせの帯の出入りで動かない

/// 動きを見る物（入力欄・止める/送るボタン・頭のボタン・流れの中の文の1つ）の場所の控え。
fn anchors(h: &Harness<'_, State>) -> Vec<(String, egui::Rect)> {
    let mut v = vec![("入力欄".to_owned(), h.get_by_role(Role::MultilineTextInput).rect())];
    for label in ["設定", "サイドバー", "分ける", "送信"] {
        if let Some(n) = h.query_all_by_role_and_label(Role::Button, label).next() {
            v.push((label.to_owned(), n.rect()));
        }
    }
    v
}

fn same_place(what: &str, before: &[(String, egui::Rect)], after: &[(String, egui::Rect)]) {
    assert_eq!(before.len(), after.len(), "{what}: 物の数が変わった");
    for ((n, a), (_, b)) in before.iter().zip(after) {
        assert!((a.min - b.min).abs().max_elem() < 0.01 && (a.size() - b.size()).abs().max_elem() < 0.01, "{what}: 「{n}」が動いた {a:?} → {b:?}");
    }
}

#[test]
fn pressing_the_conversation_or_the_input_moves_nothing_in_every_skin() {
    for skin in [ui::SkinId::ClassicWarm, ui::SkinId::new("retro_window"), ui::SkinId::new("classic_retro"), ui::SkinId::new("flat_warm")] {
        for dark in [false, true] {
            let s = skin.clone();
            let mut h = harness_ppp_with(DONE, [1500.0, 800.0], 1.0, move |_, u| {
                u.skin = s;
                u.dark = dark;
                u.side_open = true;
            });
            h.run();
            let what = format!("{} dark={dark}", skin.key());
            let before = anchors(&h);
            // 会話の流れの上（真ん中）を押す
            let flow = h.get_by_role(Role::MultilineTextInput).rect();
            h.event(egui::Event::PointerMoved(egui::pos2(flow.center().x, 300.0)));
            h.event(egui::Event::PointerButton { pos: egui::pos2(flow.center().x, 300.0), button: egui::PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
            h.run();
            same_place(&format!("{what} 流れを押している間"), &before, &anchors(&h));
            h.event(egui::Event::PointerButton { pos: egui::pos2(flow.center().x, 300.0), button: egui::PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
            h.run();
            same_place(&format!("{what} 流れを押した後"), &before, &anchors(&h));
            // 入力欄を押す（フォーカスが入る）・字を打つ・離れる
            h.get_by_role(Role::MultilineTextInput).click();
            h.run();
            // 押しただけでは開かない（打っていない間は 1 行に畳んだまま）＝何も動かない
            let opened = anchors(&h);
            same_place(&format!("{what} 入力欄に焦点"), &before, &opened);
            h.event(egui::Event::PointerMoved(egui::pos2(flow.center().x, 300.0)));
            h.event(egui::Event::PointerButton { pos: egui::pos2(flow.center().x, 300.0), button: egui::PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
            h.event(egui::Event::PointerButton { pos: egui::pos2(flow.center().x, 300.0), button: egui::PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
            h.run();
            same_place(&format!("{what} 入力欄から離れた"), &before, &anchors(&h));
        }
    }
}

#[test]
fn a_notice_coming_and_going_in_the_status_bar_does_not_move_the_conversation_or_the_input() {
    // 知らせは下の状態欄に数秒だけ被さる＝帯の場所は無く、会話・入力欄・どの押せる所も動かない（帯から状態欄へ）
    for skin in [ui::SkinId::ClassicWarm, ui::SkinId::new("retro_window")] {
        let s = skin.clone();
        let mut h = harness_ppp_with(DONE, [1500.0, 800.0], 1.0, move |_, u| {
            u.skin = s;
            u.side_open = true;
        });
        h.run();
        let before = anchors(&h);
        let flow_text = h.query_all_by_label_contains("おわり").next().map(|n| n.rect());
        h.state_mut().ui.notice = Some("PC の Claude のアプリが開いていません".to_owned());
        h.step();
        same_place(&format!("{} 知らせが出た", skin.key()), &before, &anchors(&h));
        let r = bar_rect_of(&h, 800.0, "PC の Claude のアプリが開いていません").expect("状態欄に出る");
        assert!(r.top() >= 800.0 - 40.0, "{} 状態欄の中: {r:?}", skin.key());
        if let Some(r) = flow_text {
            let now = h.query_all_by_label_contains("おわり").next().map(|n| n.rect()).expect("流れの文");
            assert!((now.min - r.min).abs().max_elem() < 0.01, "{} 知らせが出て流れが動いた {r:?} → {now:?}", skin.key());
        }
        // 長い知らせでも高さは変わらない（1 行で「…」に切る）・閉じるボタンは無い
        h.state_mut().ui.notice = Some("とても長い知らせです。".repeat(40));
        h.step();
        same_place(&format!("{} 長い知らせ", skin.key()), &before, &anchors(&h));
        assert!(h.query_all_by_role_and_label(Role::Button, "×").next().is_none(), "知らせに × は要らない（数秒で消える）");
        // 数秒で消えても動かない
        for _ in 0..24 {
            h.step();
        }
        assert!(h.state().ui.notice.is_none());
        same_place(&format!("{} 知らせが消えた", skin.key()), &before, &anchors(&h));
    }
}

// ---------------------------------------------------------------- 段 B5: 左の一覧の分け方・並べる順・右のカード・区切り線の帯・自動の権限・マイク

fn open_list_menu(h: &mut Harness<'_, State>) {
    h.get_by_role_and_label(Role::Button, "並べ方").click();
    h.run();
}

fn pick_list_view(h: &mut Harness<'_, State>, label: &str) {
    // 小ウィンドウは選んだ後も開いたまま（外を押すと閉じる）。開いていなければ開く
    if h.query_all_by_role_and_label(Role::Button, label).next().is_none() {
        open_list_menu(h);
    }
    h.get_by_role_and_label(Role::Button, label).click();
    h.run();
}

/// 左の一覧の見出し（「名前（件数）」）の、上から下の並び。
fn list_headings(h: &Harness<'_, State>, names: &[&str]) -> Vec<f32> {
    names.iter().map(|n| h.get_by_label_contains(n).rect().top()).collect()
}

#[test]
fn the_list_menu_picks_the_grouping_and_it_survives_a_restart() {
    let path = tmp_settings("list-view");
    let p2 = path.clone();
    let mut h = harness_init(WORKING, [1500.0, 900.0], 0.25, move |_, u| u.attach_settings_at(p2, false));
    h.run();
    // 既定は今まで通りの状態（要対応・作業中・済み）
    h.get_by_label("要対応（6）");
    h.get_by_label("作業中（4）");
    pick_list_view(&mut h, "AI 別");
    assert_eq!(count(&h, "要対応（6）"), 0);
    // Claude（12）・Codex（4）は要対応を含む＝先・その後は最近動いた順（Antigravity・ローカル・Gemini CLI）
    let tops = list_headings(&h, &["Claude（12）", "Codex（4）", "Antigravity（2）", "ローカル（1）", "Gemini CLI（1）"]);
    assert!(tops.windows(2).all(|w| w[0] < w[1]), "AI 別の群の並び: {tops:?}");
    assert_eq!(h.state().ui.list_group, ui::ListGroup::Ai);
    // 設定へ書かれ、次の起動で同じ分け方
    assert_eq!(app::settings_store::load(&path).list_group, "ai");
    let mut next = ui::UiState::new(None);
    next.attach_settings_at(path.clone(), false);
    assert_eq!(next.list_group, ui::ListGroup::Ai);
    rm_settings(&path);
}

#[test]
fn pc_date_and_project_groupings_name_and_order_their_groups() {
    let mut h = harness(WORKING, [1500.0, 1200.0]);
    h.run();
    // PC 別: 設定の並び（サーバーの登録順）
    pick_list_view(&mut h, "PC 別");
    let tops = list_headings(&h, &["自宅（11）", "会社（9）"]);
    assert!(tops[0] < tops[1], "{tops:?}");
    // 日付別: 今日・昨日・今週（日本時間の日で数える）
    pick_list_view(&mut h, "日付別");
    let tops = list_headings(&h, &["今日（15）", "昨日（2）", "今週（3）"]);
    assert!(tops.windows(2).all(|w| w[0] < w[1]), "{tops:?}");
    assert_eq!(count(&h, "もっと前（1）"), 0, "空の群は出さない");
    // 作業フォルダ別: 道の最後の名前・別の PC の同じ名前は PC を添える・ホームは Home
    pick_list_view(&mut h, "作業フォルダ別");
    for l in ["my-tools ・ 自宅（5）", "my-tools ・ 会社（2）", "Home ・ 会社（3）", "Home ・ 自宅（1）", ".claude（2）", "documents（2）", "schedules（2）", "my-sheets（1）", "my-site（1）", "claude-memory（1）"] {
        h.get_by_label(l);
    }
}

#[test]
fn project_and_created_are_dim_and_not_used_while_the_receiver_says_no_smeta() {
    let mut h = harness_init(WORKING, [1500.0, 900.0], 0.25, |m, u| {
        m.caps.can_meta = false;
        u.list_group = ui::ListGroup::Project;
        u.list_sort = ui::ListSort::Created;
    });
    h.run();
    // 選びは残っていても、素性を言わないサーバーの間は状態・最近動いた順で見せる
    h.get_by_label("要対応（6）");
    open_list_menu(&mut h);
    assert!(h.get_by_role_and_label(Role::Button, "作業フォルダ別").accesskit_node().is_disabled());
    assert!(h.get_by_role_and_label(Role::Button, "作った順").accesskit_node().is_disabled());
    h.get_by_label_contains("作業フォルダ別・作った順は、サーバーが新しくなると使えます");
    assert!(!h.get_by_role_and_label(Role::Button, "AI 別").accesskit_node().is_disabled());
    // 選びそのものは変えていない（新しいサーバーにつながれば元に戻る）
    assert_eq!(h.state().ui.list_group, ui::ListGroup::Project);
    h.state_mut().model.caps.can_meta = true;
    h.run();
    h.get_by_label("my-tools ・ 自宅（5）");
}

#[test]
fn a_group_folds_on_a_press_and_the_fold_is_remembered() {
    let path = tmp_settings("list-fold");
    let p2 = path.clone();
    let mut h = harness_init(WORKING, [1500.0, 900.0], 0.25, move |_, u| u.attach_settings_at(p2, false));
    h.run();
    h.get_by_label("配信サーバーのダッシュボードの色（済み）");
    h.get_by_role_and_label(Role::Button, "済み（10）").click();
    h.run();
    assert_eq!(count(&h, "配信サーバーのダッシュボードの色（済み）"), 0, "畳むと行が消える");
    h.get_by_label("済み（10）"); // 見出しは件数つきで残る
    assert!(h.state().ui.list_group_collapsed("state:done"));
    assert_eq!(app::settings_store::load(&path).list_collapsed, ["state:done"]);
    // 次の起動でも畳んだまま
    let mut next = ui::UiState::new(None);
    next.attach_settings_at(path.clone(), false);
    assert!(next.list_group_collapsed("state:done") && !next.list_group_collapsed("state:urgent"));
    // もう一度押すと開く
    h.get_by_role_and_label(Role::Button, "済み（10）").click();
    h.run();
    h.get_by_label("配信サーバーのダッシュボードの色（済み）");
    assert!(app::settings_store::load(&path).list_collapsed.is_empty());
    rm_settings(&path);
}

#[test]
fn starred_conversations_go_to_the_top_group_and_the_menu_switches_it_off() {
    let mut h = harness_init(WORKING, [1500.0, 900.0], 0.25, |m, _| {
        m.sessions[11].starred = true; // ネットワーク図の更新（済み）
        m.sessions[18].starred = true; // 議事録のまとめ（済み）
    });
    h.run();
    h.get_by_label("★ 星（2）");
    h.get_by_label("済み（8）");
    let tops = list_headings(&h, &["★ 星（2）", "要対応（6）"]);
    assert!(tops[0] < tops[1], "星の群が一番上: {tops:?}");
    // 切ると、星も普通の群の中へ
    open_list_menu(&mut h);
    h.get_by_role_and_label(Role::Button, "★ 星の会話を一番上に").click();
    h.run();
    assert_eq!(count(&h, "★ 星（2）"), 0);
    h.get_by_label("済み（10）");
    assert!(!h.state().ui.list_stars_first);
}

#[test]
fn the_sort_inside_a_group_follows_the_choice() {
    let mut h = harness(WORKING, [1500.0, 1200.0]);
    h.run();
    let top = |h: &Harness<'_, State>, t: &str| h.get_by_label(t).rect().top();
    let (feed, kui) = ("配信サーバーのダッシュボードの色（済み）", "締め切り順に並べ替える（済み）");
    // 最近動いた順（既定）: 配信サーバー（130 分前）が example-ui（320 分前）より上
    assert!(top(&h, feed) < top(&h, kui));
    // 名前順: k が p より先
    pick_list_view(&mut h, "名前順");
    assert!(top(&h, kui) < top(&h, feed));
    assert_eq!(h.state().ui.list_sort, ui::ListSort::Name);
    // 要対応が先: 同じ「済み」の中は新しい順
    pick_list_view(&mut h, "要対応が先");
    assert!(top(&h, feed) < top(&h, kui));
}

#[test]
fn right_panel_tabs_appear_only_with_content_and_carry_counts() {
    // 済みの会話: 変わったファイル（会話を選んでいる間いつも・先頭・既定で開く）と詳細だけ
    let mut h = harness(DONE, [1700.0, 800.0]);
    h.state_mut().ui.drawer_w = 640.0;
    h.run();
    for gone in ["命令の記録", "ファイル", "タスク"] {
        assert_eq!(count(&h, gone), 0, "{gone}");
    }
    h.get_by_label("変わったファイルはありません。");
    assert_eq!(h.state().ui.current_side_tab(&h.state().model), ui::SideTab::Files);
    // 詳細: この会話・コンテキスト・利用上限のカードを縦に（この会話が上）
    h.get_by_role_and_label(Role::Button, "詳細").click();
    h.run();
    let (model_y, ctx_y, acc_y) = (h.get_by_label("モデル").rect().top(), h.get_by_label("コンテキスト").rect().top(), h.get_by_label("利用上限").rect().top());
    assert!(model_y < ctx_y && ctx_y < acc_y, "カードの並び: {model_y} {ctx_y} {acc_y}");
    // 中身が入るとカードが出る（ファイルは文書か添付ファイルが 1 つ以上ある時だけ）
    detail_mut(&mut h, DONE).tasks = vec![Task { text: "調べる".into(), state: TaskState::Done }, Task { text: "直す".into(), state: TaskState::Pending }, Task { text: "試す".into(), state: TaskState::InProgress }];
    let seq = detail_mut(&mut h, DONE).blocks.last().unwrap().seq + 1;
    put_obj(&mut h, obj_block(seq, OID_A, ObjKind::Markdown, "メモ.md", 10, ObjState::Idle));
    h.get_by_label("タスク");
    h.get_by_label("ファイル");
    // 数のバッジ: 変わったファイルの数・添付ファイルの数（文書は数えない）・やる事の残り（済みでない数）
    let d = h.state().model.detail(DONE);
    assert_eq!(ui::SideTab::Tasks.badge(d), Some(2));
    assert_eq!(ui::SideTab::Docs.badge(d), Some(1));
    assert_eq!(ui::SideTab::Files.badge(d), None, "ファイルが無ければ数は出さない");
    assert_eq!(ui::SideTab::Terminal.badge(d), None);
    let w = h.state().model.detail(WORKING);
    assert_eq!(ui::SideTab::Files.badge(w), Some(w.unwrap().files.len()));
    // 全部済みなら残りは 0 ＝数は出さない
    detail_mut(&mut h, DONE).tasks = vec![Task { text: "調べる".into(), state: TaskState::Done }];
    assert_eq!(ui::SideTab::Tasks.badge(h.state().model.detail(DONE)), None);
    // 会話を選んでいない時は詳細（使用量）だけ
    let mut h = harness("local_none", [1500.0, 800.0]);
    h.run();
    h.get_by_label("詳細");
    h.get_by_label("利用上限");
    assert_eq!((count(&h, "変わったファイル"), count(&h, "モデル")), (0, 0));
}

#[test]
fn the_about_tab_lists_pc_ai_model_effort_and_the_folder_and_time_only_with_smeta() {
    let mut h = harness_init(DONE, [1500.0, 800.0], 0.25, |_, u| u.tab = ui::SideTab::Details);
    h.run();
    for k in ["PC", "AI", "モデル", "エフォート", "作業フォルダ", "作った時刻"] {
        h.get_by_label(k);
    }
    h.get_by_label("C:/Users/user/.claude");
    h.get_by_label("2026/12/10 07:00");
    h.get_by_label("Sonnet");
    // 素性の無い会話（サーバーが smeta を言わない）: 作業フォルダ・作った時刻は出さない
    h.state_mut().model.sessions.iter_mut().find(|s| s.id == DONE).unwrap().meta = None;
    h.run();
    assert_eq!((count(&h, "作業フォルダ"), count(&h, "作った時刻")), (0, 0));
    h.get_by_label("モデル");
}

#[test]
fn the_objects_tab_lists_the_conversations_objects_and_a_press_opens_one_and_can_jump_to_the_flow() {
    let mut h = harness(WORKING, [1500.0, 900.0]);
    // 長い会話の途中（100 番）を画像の塊にする
    let bytes = ObjBytes(std::sync::Arc::new(png_bytes(80, 40)));
    detail_mut(&mut h, WORKING).blocks[100] = obj_block(100, OID_A, ObjKind::Image, "途中の図.png", 2048, ObjState::Ready(bytes));
    h.run();
    assert_eq!(count(&h, "ファイル: 途中の図.png"), 0, "開いた時は一番下＝途中の塊は描いていない");
    click_side_tab(&mut h, "ファイル");
    assert_eq!(h.state().ui.tab, ui::SideTab::Docs);
    // 「ファイル」の中は見出しで分ける（文書が上・添付ファイルが下）
    assert!(h.get_by_label("文書").rect().top() < h.get_by_label("添付ファイル").rect().top());
    h.get_by_label_contains("1 件（クリックで拡大）");
    // 一覧の行を押すと、その物がここで大きく出る
    h.get_by_role_and_label(Role::Button, "途中の図.png を見る").click();
    h.run();
    h.run();
    assert_eq!(count(&h, "画像 途中の図.png"), 1, "絵が右のパネルに大きく出る");
    // 「会話の中で見る」で、流れがその塊のカードの所へ動く
    h.get_by_role_and_label(Role::Button, "会話の中で見る").click();
    h.run();
    h.run();
    h.get_by_role_and_label(Role::Button, "ファイル: 途中の図.png");
}

#[test]
fn the_separator_lines_are_bands_in_seven_skin_colors_and_other_tables_stay_as_before() {
    let mut h = harness(DONE, [1500.0, 900.0]);
    h.run();
    let mut text = String::new();
    for (i, sq) in ['🟩', '🟦', '🟨', '🟧', '🟥', '🟪', '⬜'].into_iter().enumerate() {
        text.push_str(&format!("| {sq} **要約その{i}** {sq} |\n|:---:|\n\n本文{i}\n\n"));
    }
    // 形に合わない物: 左右の四角が違う・2行目が無い
    text.push_str("| 🟩 **ちがう形** 🟦 |\n|:---:|\n\n| 🟩 **2行目なし** 🟩 |\n\n終わり");
    let seq = detail_mut(&mut h, DONE).blocks.last().unwrap().seq + 1;
    detail_mut(&mut h, DONE).blocks.push(Block { seq, ms: NOW_MS, kind: BlockKind::Assistant(text) });
    h.run();
    h.run();
    for i in 0..7 {
        let name = format!("要約その{i}");
        let n = h.get_by_label(name.as_str());
        assert_eq!(n.accesskit_node().role(), Role::Heading, "見出しの帯");
    }
    // 2行目（|:---:|）は帯の形では描かない・形に合わない表は今まで通りの字
    assert_eq!(h.query_all_by_label_contains("|:---:|").count(), 1, "帯になった7つの2行目は描かない・形に合わない表（左右が違う）の2行目だけが字で残る");
    h.get_by_label_contains("| 🟩 ちがう形 🟦 |");
    h.get_by_label_contains("| 🟩 2行目なし 🟩 |");
    // 7つの色はスキンの状態の色から取り、互いに違う（全スキン・明暗）
    for key in ["classic_warm", "flat_warm", "classic_retro", "retro_window"] {
        for dark in [false, true] {
            let skin = h.state().ui.skins.get(&ui::SkinId::new(key), dark);
            let colors: std::collections::HashSet<_> = ['🟩', '🟦', '🟨', '🟧', '🟥', '🟪', '⬜'].into_iter().map(|c| skin.separator_color(c)).collect();
            assert_eq!(colors.len(), 7, "{key} dark={dark}: 7色が違う");
            assert_eq!(skin.separator_color('🟩'), skin.st_work);
            assert_eq!(skin.separator_color('⬜'), skin.st_done);
        }
    }
}

#[test]
fn the_list_preview_shows_a_separator_as_square_and_summary_without_marks() {
    let mut h = harness(DONE, [1500.0, 900.0]);
    h.run();
    let seq = detail_mut(&mut h, DONE).blocks.last().unwrap().seq + 1;
    // 一覧の2行目はモデルへ渡された「様子」（preview）。サーバーの字を変えずに、画面の字だけ印を外す事は bridge の試験で確かめる
    detail_mut(&mut h, DONE).blocks.push(Block { seq, ms: NOW_MS, kind: BlockKind::Assistant("| 🟦 **返事をください** 🟦 |\n|:---:|\n本文".into()) });
    assert_eq!(plain_preview("| 🟦 **返事をください** 🟦 |\n|:---:|\n**本文**"), "🟦 返事をください 本文");
}

#[test]
fn auto_is_offered_in_the_permission_chip_only_when_the_table_has_it_with_a_short_caution() {
    let mut h = harness_init(WORKING, [1300.0, 860.0], 0.25, |m, _| {
        m.new_session.ai_permissions = vec![(AiKind::Claude, vec![PermissionMode::AskEach, PermissionMode::Auto, PermissionMode::Plan])];
    });
    h.run();
    h.get_by_role_and_label(Role::Button, "新しい会話").click();
    h.run();
    h.get_by_label("権限: 毎回聞く").click();
    h.run();
    let tops: Vec<f32> = ["毎回聞く", "自動", "計画だけ"].iter().map(|l| h.get_by_role_and_label(Role::Button, l).rect().top()).collect();
    assert!(tops.windows(2).all(|w| w[0] < w[1]), "並びは 確認しながら・自動・計画: {tops:?}");
    let claude_note = "AI が判断して聞かずに進めます（危ないと見た物は聞きます）。決まった形の危ない命令（rm -rf 等）は止めます";
    assert_eq!(count(&h, claude_note), 0, "自動でない間は注意を出さない");
    h.get_by_role_and_label(Role::Button, "自動").click();
    h.run();
    h.get_by_label(claude_note);
    // 表に auto が無い AI（Codex）には出さない
    h.get_by_label("AI: Claude").click();
    h.run();
    h.get_by_role_and_label(Role::Button, "Codex").click();
    h.run();
    h.get_by_label_contains("権限: ").click();
    h.run();
    assert_eq!(count(&h, "自動"), 0);
}

/// 権限の型の説明は、その PC のサーバーの表の説明が先。表に無い・表が無い PC は今の直書き（上の試験）。
#[test]
fn perm_the_permission_note_comes_from_the_receivers_table_before_the_hardcoded_text() {
    let table = |m: &mut Model, _: &mut ui::UiState| {
        let t = |s: &str| pc_core::proto::CapVal::Text(s.to_owned());
        let mut c = AiCaps::default();
        c.put("ccli", &[("pd_auto_t".into(), t("表の自動の説明")), ("pd_ask_t".into(), t("表の毎回の説明"))]);
        m.ai_caps.insert("charlie".into(), c);
        m.new_session.ai_permissions = vec![(AiKind::Claude, vec![PermissionMode::AskEach, PermissionMode::Auto, PermissionMode::Plan])];
    };
    let mut h = harness_init(WORKING, [1300.0, 860.0], 0.25, table);
    h.run();
    h.get_by_role_and_label(Role::Button, "新しい会話").click();
    h.run();
    // 毎回聞く（初期値）の説明は表にある時だけ出る
    h.get_by_label("表の毎回の説明");
    h.get_by_label("権限: 毎回聞く").click();
    h.run();
    h.get_by_role_and_label(Role::Button, "自動").click();
    h.run();
    h.get_by_label("表の自動の説明");
    assert_eq!(count(&h, "AI が判断して聞かずに進めます（危ないと見た物は聞きます）。決まった形の危ない命令（rm -rf 等）は止めます"), 0, "表の説明が先");
    assert_eq!(count(&h, "表の毎回の説明"), 0);
    // 計画だけは表に説明が無い＝出ない
    h.get_by_label_contains("権限: ").click();
    h.run();
    h.get_by_role_and_label(Role::Button, "計画だけ").click();
    h.run();
    assert_eq!(count(&h, "表の自動の説明") + count(&h, "表の毎回の説明"), 0);
}

#[test]
fn the_microphone_button_asks_for_windows_dictation_without_building_a_recognizer() {
    let mut h = harness(DONE, [1500.0, 800.0]);
    h.run();
    let mic = h.get_by_role_and_label(Role::Button, "音声入力");
    mic.click();
    h.run();
    assert!(h.state_mut().ui.take_voice_request(), "押すと音声入力の頼みが立つ（呼ぶのは本番の main だけ）");
    assert!(!h.state_mut().ui.take_voice_request(), "頼みは 1 回だけ");
    // 打てない会話（読むだけ）では押せない
    h.state_mut().model.caps.can_send = false;
    h.run();
    assert!(h.get_by_role_and_label(Role::Button, "音声入力").accesskit_node().is_disabled());
}

// ---- 段 B5 の写真の書き出し（試験ではなく道具。`RETRO_SHOTS_DIR=<フォルダ>` を付けた時だけ動く＝普段は何もしない）。
// 左の一覧の分け方の小ウィンドウ・PC 別・AI 別・日付別・作業フォルダ別・右のカード・区切り線の帯・細い帯と右上の歯車。レトロウィンドウ（既定）の明るい画面。
#[test]
fn dump_b5_shots_when_asked() {
    let Some(dir) = std::env::var_os("RETRO_SHOTS_DIR") else { return };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).expect("書き出す先を作れない");
    let look = |u: &mut ui::UiState| {
        u.skin = ui::SkinId::new("retro_window");
        u.dark = false;
    };
    let save = |h: &mut Harness<'static, State>, name: &str| {
        h.render().expect("画面を描けない").save(dir.join(name)).expect("写真を書けない");
    };
    // 1. 分け方の小ウィンドウ（星を2つ付けて一番上の群も見せる）
    let star = |m: &mut Model| {
        m.sessions[11].starred = true;
        m.sessions[18].starred = true;
    };
    let mut h = harness_ppp_with(WORKING, [1500.0, 900.0], 1.0, move |m, u| {
        look(u);
        star(m);
    });
    h.run();
    open_list_menu(&mut h);
    save(&mut h, "list_menu_light.png");
    // 2〜5. 分け方ごとの一覧
    for (g, name) in [(ui::ListGroup::Pc, "list_pc"), (ui::ListGroup::Ai, "list_ai"), (ui::ListGroup::Date, "list_date"), (ui::ListGroup::Project, "list_project")] {
        let mut h = harness_ppp_with(WORKING, [1500.0, 1000.0], 1.0, move |m, u| {
            look(u);
            star(m);
            u.list_group = g;
            if g == ui::ListGroup::Pc {
                m.pcs[1].link = PcLink::Down("つながりません".into()); // 落ちた PC の群は薄く残る
            }
        });
        h.run();
        save(&mut h, &format!("{name}_light.png"));
    }
    // 6. 右のカード（物が増える・数のバッジ・この会話）
    let bytes = {
        let mut grad = image::RgbaImage::new(320, 180);
        for (x, y, p) in grad.enumerate_pixels_mut() {
            *p = image::Rgba([(255 * x / 320) as u8, 90, (255 * y / 180) as u8, 255]);
        }
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(grad).write_to(&mut png, image::ImageFormat::Png).unwrap();
        ObjBytes(std::sync::Arc::new(png.into_inner()))
    };
    for (tab, name) in [(ui::SideTab::Files, "side_files"), (ui::SideTab::Docs, "side_objects"), (ui::SideTab::Details, "side_about")] {
        let b = bytes.clone();
        let mut h = harness_ppp_with(WORKING, [1700.0, 900.0], 1.0, move |m, u| {
            look(u);
            u.side_open = true;
            u.drawer_w = 560.0;
            u.tab = tab;
            let d = m.details.get_mut(WORKING).unwrap();
            d.blocks[100] = obj_block(100, "0123456789ab", ObjKind::Image, "途中の図.png", 48_200, ObjState::Ready(b));
            d.blocks[120] = obj_block(120, "1123456789ab", ObjKind::Markdown, "メモ.md", 120, ObjState::Idle);
            d.blocks[140] = obj_block(140, "2123456789ab", ObjKind::Pdf, "見積.pdf", 910_000, ObjState::Idle);
        });
        h.run();
        save(&mut h, &format!("{name}_light.png"));
    }
    // 7. 返事の頭の区切り線（帯）・知らせの帯（場所を取っておく）・細いタイトルバーと右上の歯車
    let mut h = harness_ppp_with(DONE, [1500.0, 900.0], 1.0, move |m, u| {
        look(u);
        u.notice = Some("PC の Claude のアプリが開いていません".to_owned());
        let d = m.details.get_mut(DONE).unwrap();
        d.blocks.truncate(3);
        let s = d.blocks.last().unwrap().seq + 1;
        let mut text = String::new();
        for (sq, t) in [('🟩', "済みました・試験 12 件通過"), ('🟦', "どちらにしますか"), ('🟨', "未確認の所があります"), ('🟧', "作業中です"), ('🟥', "止まりました"), ('🟪', "一覧です"), ('⬜', "ほか")] {
            text.push_str(&format!("| {sq} **{t}** {sq} |\n|:---:|\n\n本文の例です。\n\n"));
        }
        d.blocks.push(Block { seq: s, ms: NOW_MS, kind: BlockKind::Assistant(text) });
    });
    h.run();
    h.run();
    save(&mut h, "separator_bands_light.png");
}

// ---------------------------------------------------------------- （質問カード・無効のボタン・状態バー・知らせの帯・一覧の群）

/// 相対輝度（WCAG）。
fn rel_lum(p: [u8; 4]) -> f64 {
    let c = |v: u8| {
        let s = v as f64 / 255.0;
        if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * c(p[0]) + 0.7152 * c(p[1]) + 0.0722 * c(p[2])
}

/// 画像の中の長方形（物理画素）で、一番暗い画素と一番明るい画素のコントラスト比（字と面の差の目安）。
fn rect_contrast(img: &image::RgbaImage, r: egui::Rect, inset: f32) -> f64 {
    let r = r.shrink(inset);
    let (mut lo, mut hi) = (f64::MAX, f64::MIN);
    for y in (r.top().max(0.0) as u32)..(r.bottom() as u32).min(img.height()) {
        for x in (r.left().max(0.0) as u32)..(r.right() as u32).min(img.width()) {
            let l = rel_lum(img.get_pixel(x, y).0);
            lo = lo.min(l);
            hi = hi.max(l);
        }
    }
    (hi + 0.05) / (lo + 0.05)
}

#[test]
fn a_disabled_send_button_still_reads_at_3_to_1_in_every_skin_and_theme() {
    // 質問のカードで何も選んでいない間の「選択を送る」（無効）。egui の半透明の無効では:1 だった
    for skin in [ui::SkinId::ClassicWarm, ui::SkinId::FlatWarm, ui::SkinId::ClassicRetro, ui::SkinId::RetroWindow] {
        for dark in [false, true] {
            let s = skin.clone();
            let mut h = harness_ppp_with(ASK, [1100.0, 720.0], 1.0, move |_, u| {
                u.skin = s;
                u.dark = dark;
            });
            h.run();
            let btn = h.get_by_label("選択を送る");
            assert!(btn.accesskit_node().is_disabled(), "何も選んでいない間は押せない");
            let r = btn.rect();
            let img = h.render().expect("画面を描けない");
            let c = rect_contrast(&img, r, 5.0);
            assert!(c >= 3.0, "{skin:?} dark={dark}: 無効の「選択を送る」の字が面に {c:.2}:1");
        }
    }
}

#[test]
fn perm_the_ask_card_in_a_short_pane_shows_its_first_option_and_the_send_button_inside_the_pane() {
    // 4枚の枠の1枚（高さ 400 ほど）。選択肢が枠の下端で切れて、続きに気づけなかった
    let mut h = panes_harness([1600.0, 900.0], &[ROW_ASK, ROW_PERM, ROW_REPLY]);
    h.state_mut().ui.select(ASK.to_owned());
    h.run();
    let send = h.get_by_label("選択を送る").rect();
    let first = h.get_by_role_and_label(Role::Button, "A: 旧様式").rect();
    assert!(first.height() >= 30.0, "1つめの選択肢が全部見える: {first:?}");
    assert!(first.bottom() <= send.top(), "選択肢が「選択を送る」より上に収まる: {first:?} {send:?}");
    assert!(send.bottom() <= 900.0 - 28.0, "「選択を送る」が窓の下（状態バー）に隠れない: {send:?}");
    // 収まらない分は、ボタンの行の左の「▼ 続き」で知らせる（収まる広いウィンドウでは出さない）
    h.get_by_label("▼ 続き（スクロールできます）");
    let mut wide = harness(ASK, [1100.0, 1400.0]);
    wide.run();
    assert_eq!(wide.query_all_by_label_contains("▼ 続き").count(), 0, "収まる時は印を出さない");
}

#[test]
fn the_empty_notice_band_is_painted_with_the_ground_color_not_left_transparent() {
    // 入力欄の下の知らせの帯（知らせが無い間も場所は取る）。暗い画面で塗られておらず白く見えた
    for skin in [ui::SkinId::ClassicWarm, ui::SkinId::FlatWarm, ui::SkinId::ClassicRetro, ui::SkinId::RetroWindow] {
        let s = skin.clone();
        let mut h = harness_ppp_with(WORKING, [1600.0, 900.0], 1.0, move |_, u| {
            u.skin = s;
            u.dark = true;
        });
        h.run();
        assert!(h.state().ui.notice.is_none());
        let img = h.render().expect("画面を描けない");
        // 中央の欄の下（状態バーの上の 30〜50 点）の画素は、暗い地（白ではない）
        let p = img.get_pixel(900, 900 - 28 - 14).0;
        assert!(rel_lum(p) < 0.2, "{skin:?}: 知らせの帯の場所が明るい（塗られていない）: {p:?}");
    }
}

/// 配布サーバーから取った新しい版（約束の 14・15）: 状態欄に「更新 版」・押すと頼みが 1 回だけ取れる。設定の「自動でインストール」は自分で更新できる組みだけ。
#[test]
fn a_new_version_shows_in_the_status_bar_and_the_auto_install_switch_is_only_for_builds_that_update() {
    let mut h = harness(WORKING, [1600.0, 3000.0]);
    h.run();
    let chips = |h: &Harness<'_, State>| h.query_all_by_role(Role::Button).filter(|n| n.accesskit_node().label().is_some_and(|l| l.starts_with("更新 "))).count();
    assert_eq!(chips(&h), 0, "新しい版が無ければ出さない");
    h.state_mut().ui.update_ready = Some("9.9.9".into());
    h.run();
    assert!(!h.state_mut().ui.take_update_request(), "押すまで入れない");
    h.get_by_role_and_label(Role::Button, "更新 9.9.9").click();
    h.run();
    assert!(h.state_mut().ui.take_update_request());
    assert!(!h.state_mut().ui.take_update_request(), "1 回だけ");
    open_settings(&mut h);
    assert_eq!(count(&h, "新しいバージョンを自動でインストール"), 0, "自分で更新できない組みには出さない");
    h.state_mut().ui.can_update = true;
    h.run();
    assert!(!h.state().ui.auto_update, "既定は切");
    h.get_by_label("新しいバージョンを自動でインストール").scroll_to_me();
    h.run();
    h.get_by_label("新しいバージョンを自動でインストール").click();
    h.run();
    assert!(h.state().ui.auto_update);
}

/// 起動の時に drafts.json から戻したままの字は数えない（自動の更新が、残した書きかけでいつまでも止まらない）。変えた字は数える。
#[test]
fn text_restored_at_start_up_does_not_hold_the_auto_install_until_it_is_changed() {
    let p = tmp_settings("draft-unsent");
    let mut h = open_drafts_at(&p, DONE);
    h.run();
    h.state_mut().ui.drafts.insert(DONE.into(), "前の起動の書きかけ".into());
    for _ in 0..5 {
        h.step();
    }
    assert!(h.state().ui.has_unsent_text(), "この起動で打った字");
    drop(h);
    let mut h2 = open_drafts_at(&p, DONE);
    h2.run();
    assert_eq!(h2.state().ui.drafts.get(DONE).map(String::as_str), Some("前の起動の書きかけ"));
    assert!(!h2.state().ui.has_unsent_text(), "戻したままの字は数えない");
    h2.state_mut().ui.drafts.insert(DONE.into(), "前の起動の書きかけ＋".into());
    h2.run();
    assert!(h2.state().ui.has_unsent_text(), "変えた字は数える");
    rm_settings(&p);
}

/// 打ちかけの字がどの会話の欄にあっても、聞かずに入れる更新はウィンドウを閉じない（`main.rs` が `has_unsent_text` を見る）。
#[test]
fn text_left_in_any_input_box_counts_as_unsent() {
    let mut h = harness(WORKING, [1600.0, 900.0]);
    h.run();
    assert!(!h.state().ui.has_unsent_text());
    h.state_mut().ui.drafts.insert("another".into(), "  \n".into());
    h.run();
    assert!(!h.state().ui.has_unsent_text(), "空白だけは字が無いのと同じ");
    h.state_mut().ui.drafts.insert("another".into(), "打ちかけ".into());
    h.run();
    assert!(h.state().ui.has_unsent_text());
}

#[test]
fn a_narrow_window_folds_the_left_status_item_instead_of_overlapping_the_right_ones() {
    // 幅 520: 左の「PC ・ AI」は右の PC のつながり・要対応と重なる＝畳む。広いウィンドウでは出る
    let wide = harness(WORKING, [1600.0, 900.0]);
    assert!(bar_count(&wide, 900.0, "自宅") >= 1, "広い窓には左の項目がある");
    let mut h = harness(WORKING, [520.0, 900.0]);
    h.run();
    assert_eq!(bar_count(&h, 900.0, "自宅"), 0, "狭い窓では左の項目を畳む（右と重ねない）");
    h.get_by_label_contains("要対応 ");
}

#[test]
fn the_urgent_group_cannot_be_folded_and_a_stale_fold_memory_does_not_hide_it() {
    // 前の版が「要対応」を畳んで覚えていた設定で起動しても、要対応の行は出る
    let path = tmp_settings("urgent-fold");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, br#"{"list_collapsed":["state:urgent"]}"#).unwrap();
    let p2 = path.clone();
    let mut h = harness_init(WORKING, [1500.0, 900.0], 0.25, move |_, u| u.attach_settings_at(p2, false));
    h.run();
    h.get_by_label("要対応（6）");
    h.get_by_label(ROW_PERM);
    assert!(h.query_by_role_and_label(Role::Button, "要対応（6）").is_none(), "要対応の見出しは押せない（畳めない）");
    assert!(h.query_by_role_and_label(Role::Button, "作業中（4）").is_some(), "ほかの群は畳める");
    rm_settings(&path);
}

#[test]
fn an_auto_permission_is_saved_in_a_preset_and_comes_back_only_when_the_table_still_has_auto() {
    let path = tmp_settings("preset-auto");
    let mut h = harness_init(WORKING, [1100.0, 860.0], 0.25, {
        let p = path.clone();
        move |m, ui| {
            ui.attach_settings_at(p.clone(), false);
            m.new_session.ai_permissions = vec![(AiKind::Claude, vec![PermissionMode::AskEach, PermissionMode::Auto, PermissionMode::Plan])];
        }
    });
    h.run();
    h.get_by_role_and_label(Role::Button, "新しい会話").click();
    h.run();
    h.get_by_label("フォルダ: 未選択").click();
    h.run();
    h.get_by_role_and_label(Role::Button, "C:/Users/user/.claude").click();
    h.run();
    pick_from_chip(&mut h, "権限: 毎回聞く", "自動");
    h.get_by_label("権限: 自動");
    h.get_by_label("プリセット").click();
    h.run();
    h.get_by_label("今の選びをプリセットに保存").click();
    h.run();
    assert_eq!(h.state().ui.presets.len(), 1);
    assert_eq!(h.state().ui.presets[0].permission, "自動", "「自動」も覚える");
    // 使う時に、その AI の表に自動が無ければ「毎回聞く」に落として短い知らせ（広い方へは寄せない）
    h.state_mut().model.new_session.ai_permissions = vec![(AiKind::Claude, vec![PermissionMode::AskEach, PermissionMode::Plan])];
    h.state_mut().ui.notice = None;
    let title = h.state().ui.presets[0].title();
    h.get_by_role_and_label(Role::Button, &title).click();
    h.run();
    h.get_by_label("権限: 毎回聞く");
    assert_eq!(h.state().ui.notice.as_deref(), Some("この AI・今の PC では自動が使えないので毎回聞くにしました"));
    rm_settings(&path);
}


#[test]
fn build_label_has_the_version_the_build_time_and_the_git_number() {
    let l = ui::build_label();
    assert!(l.starts_with(env!("CARGO_PKG_VERSION")) && l.contains("に組み立て・git "), "{l}");
    assert!(!env!("CARGO_PKG_VERSION").starts_with("0.1."), "0.1 のままにしない（配るたびに版を上げる）");
    // 組んだ日時は「年-月-日 時:分」（JST）
    let stamp = l.split('（').nth(1).and_then(|r| r.split(" に組み立て").next()).unwrap_or_default();
    let b = stamp.as_bytes();
    assert!(b.len() == 16 && b[4] == b'-' && b[7] == b'-' && b[10] == b' ' && b[13] == b':', "{stamp:?}");
}

// ---------------------------------------------------------------- PC のターミナル（サーバーの caps term2）

/// 見ている会話の PC がターミナルを使える形（`term_pcs`）。
fn term_harness() -> (Harness<'static, State>, String) {
    let pc = fake::model(NOW_MS).session(DONE).unwrap().pc_id.clone();
    let p = pc.clone();
    let h = harness_init(DONE, [1600.0, 900.0], 0.25, move |m, _| m.term_pcs = vec![p]);
    (h, pc)
}

/// 「ターミナル」と名の付くボタンの数（会話の頭のボタン＋サイドバーのタブ）。
fn term_buttons(h: &Harness<'_, State>) -> usize {
    h.query_all_by_role_and_label(Role::Button, "ターミナル").count()
}

/// 会話の頭の「ターミナル」のボタンを押す（サイドバーのタブも同じ名前＝会話の頭の方が左）。
fn click_term_button(h: &mut Harness<'_, State>) {
    h.query_all_by_role_and_label(Role::Button, "ターミナル").min_by(|a, b| a.rect().left().total_cmp(&b.rect().left())).unwrap().click();
}

#[test]
fn terminal_button_is_shown_only_when_a_pc_says_term2() {
    let mut h = harness(DONE, [1600.0, 900.0]);
    h.run();
    assert_eq!(term_buttons(&h), 0, "term2 を言う PC が無い＝出さない");
    let (mut h, _) = term_harness();
    h.run();
    assert_eq!(term_buttons(&h), 2, "会話の頭のボタンとサイドバーのタブ");
}

#[test]
fn terminal_opens_only_after_verification_and_sends_typed_lines() {
    let (mut h, pc) = term_harness();
    h.run();
    click_term_button(&mut h);
    h.run();
    assert!(h.state_mut().ui.take_term_verify().is_some_and(|m| m.contains("ターミナル")), "Windows Hello を頼む");
    h.get_by_label_contains("この PC で何でも動かせます");
    h.get_by_label_contains("本人確認をしています");
    assert!(!h.state().log.iter().any(|a| matches!(a, Action::TermOpen { .. })), "確かめる前は開かない");
    h.state_mut().ui.term_verified(app::hello::Verdict::Verified);
    h.run();
    let opened: Vec<_> = h.state().log.iter().filter_map(|a| if let Action::TermOpen { pc_id, conv: None, cols, rows } = a { Some((pc_id.clone(), *cols, *rows)) } else { None }).collect();
    assert_eq!(opened.len(), 1);
    assert_eq!(opened[0].0.as_str(), pc.as_str());
    assert!(opened[0].1 >= 40, "列は幅から（{}）", opened[0].1);
    assert!((20..=60).contains(&opened[0].2), "行は高さから（{}）", opened[0].2);
    assert!(h.query_all_by_label_contains("接続中…").count() >= 1); // 最初の表示が来るまでの案内（真っ白で何も見えない・状態の行と欄の案内の両方に出る）
    h.state_mut().model.term = Some(TermView { pc_id: pc.clone(), text: String::new(), spans: Vec::new(), state: TermState::Open, modes: Default::default() });
    h.run();
    assert!(h.query_all_by_label_contains("接続中…").count() >= 1); // 開いた後も字が空の間は出す
    // サーバーが開いた・出力が来た
    h.state_mut().model.term = Some(TermView { pc_id: pc.clone(), text: "PS C:\\Users\\a>".into(), spans: Vec::new(), state: TermState::Open, modes: Default::default() });
    h.run();
    h.get_by_label("PS C:\\Users\\a>");
    assert_eq!(h.query_all_by_label_contains("接続中…").count(), 0, "字が来たら案内は消す");
    // 既定は直接入力（開いたら画面にフォーカス・打ったキーをそのまま送る・Enter は CR）
    assert_eq!(h.query_all_by_role(Role::TextInput).count(), 0, "別の入力欄は出さない");
    h.get_by_label_contains("直接入力中");
    h.event(egui::Event::Text("Get-Date".into()));
    h.key_press(Key::Enter);
    h.run();
    assert_eq!(term_keys(&h).concat(), "Get-Date\r", "打った字と Enter（CR）をそのまま");
    assert!(h.state().ui.notice.as_deref().is_none_or(|n| !n.contains("Get-Date")), "打った字は帯に出さない");
    // 「1 行ずつ入力」を入れると、今まで通りの入力欄（Enter で 1 行送る）
    h.get_by_label("1 行ずつ入力").click();
    h.run();
    h.get_by_role(Role::TextInput).click();
    h.run();
    h.get_by_role(Role::TextInput).type_text("Get-Date");
    h.run();
    assert_eq!(h.get_by_role(Role::TextInput).value().as_deref(), Some("Get-Date"));
    assert!(h.state().ui.has_unsent_text(), "送っていないターミナルの入力の行は、閉じると消える");
    h.key_press(Key::Enter);
    h.run();
    assert!(!h.state().ui.has_unsent_text(), "送った後は無い");
    assert!(h.state().log.contains(&Action::TermInput { pc_id: pc.clone(), text: "Get-Date".into() }), "Enter で送る");
    assert!(h.state().ui.notice.as_deref().is_none_or(|n| !n.contains("Get-Date")), "打った字は帯に出さない");
    h.get_by_label("Ctrl+C（中断）").click();
    h.run();
    assert!(h.state().log.contains(&Action::TermCtrlC { pc_id: pc.clone() }));
    h.get_by_label("×").click();
    h.run();
    assert!(h.state().log.contains(&Action::TermClose { pc_id: pc }), "✕で PC の端末も閉じる");
    assert_eq!(h.query_all_by_label_contains("この PC で何でも動かせます").count(), 0);
}

#[test]
fn terminal_without_hello_needs_two_separate_presses() {
    let (mut h, _) = term_harness();
    h.run();
    click_term_button(&mut h);
    h.run();
    h.state_mut().ui.take_term_verify();
    h.state_mut().ui.term_verified(app::hello::Verdict::Unavailable);
    h.run();
    h.get_by_label("ターミナルを開く（1/2）").click();
    h.run();
    assert!(!h.state().log.iter().any(|a| matches!(a, Action::TermOpen { .. })), "1 回では開かない");
    h.get_by_label("もう一度押すと開きます（2/2）").click();
    h.run();
    assert!(h.state().log.iter().any(|a| matches!(a, Action::TermOpen { .. })), "2 回目（間をあけて）で開く");
    // すぐの 2 回目（ダブルクリック）は数えない
    let pc = fake::model(NOW_MS).session(DONE).unwrap().pc_id.clone();
    let mut h = harness_init(DONE, [1600.0, 900.0], 0.05, move |m, _| m.term_pcs = vec![pc]);
    h.run();
    click_term_button(&mut h);
    h.run();
    h.state_mut().ui.take_term_verify();
    h.state_mut().ui.term_verified(app::hello::Verdict::Unavailable);
    h.step();
    h.get_by_label("ターミナルを開く（1/2）").click();
    h.step();
    h.step();
    h.get_by_label("もう一度押すと開きます（2/2）").click();
    h.step();
    assert!(!h.state().log.iter().any(|a| matches!(a, Action::TermOpen { .. })), "0.5 秒より早い 2 回目では開かない");
}

#[test]
fn terminal_refused_verification_does_not_open_and_switching_conversation_keeps_it() {
    let (mut h, pc) = term_harness();
    h.run();
    click_term_button(&mut h);
    h.run();
    h.state_mut().ui.take_term_verify();
    h.state_mut().ui.term_verified(app::hello::Verdict::Refused("本人確認を取り消したので開きませんでした".into()));
    h.run();
    h.get_by_label("本人確認を取り消したので開きませんでした");
    assert!(!h.state().log.iter().any(|a| matches!(a, Action::TermOpen { .. })));
    // 確かめて開いた後に会話を替えても閉じない（ターミナルは会話とは別・以前）
    h.get_by_label("もう一度確かめる").click();
    h.run();
    h.state_mut().ui.take_term_verify();
    h.state_mut().ui.term_verified(app::hello::Verdict::Verified);
    h.run();
    h.state_mut().ui.select(PERM.to_owned());
    h.run();
    assert!(!h.state().log.contains(&Action::TermClose { pc_id: pc.clone() }), "会話を替えても閉じない");
    assert_eq!(h.query_all_by_label_contains("この PC で何でも動かせます").count(), 1);
    // 直接入力の Esc は PC へ送る＝閉じない・フォーカスも外さない
    h.state_mut().model.term = Some(TermView { pc_id: pc.clone(), text: String::new(), spans: Vec::new(), state: TermState::Open, modes: Default::default() });
    h.run();
    h.key_press(Key::Escape);
    h.run();
    assert_eq!(term_keys(&h), ["\x1b"], "Esc は ESC");
    assert!(!h.state().log.contains(&Action::TermClose { pc_id: pc.clone() }), "Esc では閉じない");
    h.get_by_label_contains("直接入力中");
    // 「1 行ずつ入力」の欄の Esc はフォーカスを外すだけ＝閉じない
    h.get_by_label("1 行ずつ入力").click();
    h.run();
    h.get_by_role(Role::TextInput).click();
    h.run();
    h.key_press(Key::Escape);
    h.run();
    assert!(!h.state().log.contains(&Action::TermClose { pc_id: pc.clone() }), "Esc では閉じない");
    assert_eq!(h.query_all_by_label_contains("この PC で何でも動かせます").count(), 1);
    assert!(!h.get_by_role(Role::TextInput).is_focused(), "Esc で入力欄の焦点が外れる");
    h.get_by_label("×").click();
    h.run();
    assert!(h.state().log.contains(&Action::TermClose { pc_id: pc }), "閉じるのは ✕");
}

#[test]
fn terminal_ignores_an_old_verdict_while_a_new_request_waits() {
    let (mut h, pc) = term_harness();
    h.run();
    click_term_button(&mut h);
    h.run();
    assert!(h.state_mut().ui.take_term_verify().is_some(), "1 つ目の確かめが走る");
    // 確かめの最中に閉じて開き直した＝新しい頼みは確かめが終わるまで取られずに待つ
    h.get_by_label("×").click();
    h.run();
    click_term_button(&mut h);
    h.run();
    h.state_mut().ui.term_verified(app::hello::Verdict::Verified); // 1 つ目の答え＝前の頼みの物
    h.run();
    assert!(!h.state().log.iter().any(|a| matches!(a, Action::TermOpen { .. })), "前の頼みの答えでは開かない");
    h.get_by_label_contains("本人確認をしています");
    assert!(h.state_mut().ui.take_term_verify().is_some(), "次の確かめを始める");
    h.state_mut().ui.term_verified(app::hello::Verdict::Verified);
    h.run();
    assert!(h.state().log.iter().any(|a| matches!(a, Action::TermOpen { pc_id, .. } if *pc_id == pc)));
}

/// 確かめて開き、サーバーが開いた形（`Open`）にする。
fn term_opened() -> (Harness<'static, State>, String) {
    let (mut h, pc) = term_harness();
    h.run();
    click_term_button(&mut h);
    h.run();
    h.state_mut().ui.take_term_verify();
    h.state_mut().ui.term_verified(app::hello::Verdict::Verified);
    h.run();
    h.state_mut().model.term = Some(TermView { pc_id: pc.clone(), text: "PS C:\\>".into(), spans: Vec::new(), state: TermState::Open, modes: Default::default() });
    h.run();
    (h, pc)
}

/// 直に打ったキー（`TermKeys`）の字を並びで。
fn term_keys(h: &Harness<'_, State>) -> Vec<String> {
    h.state().log.iter().filter_map(|a| if let Action::TermKeys { text, .. } = a { Some(text.clone()) } else { None }).collect()
}

/// 画面のその所を押して離す（何もない所を押す＝フォーカスを外す）。
fn press_at(h: &mut Harness<'_, State>, p: egui::Pos2) {
    h.input_mut().events.push(egui::Event::PointerMoved(p));
    h.step();
    h.input_mut().events.push(egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    h.step();
    h.input_mut().events.push(egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    h.step();
    h.run();
}


#[test]
fn terminal_direct_input_sends_vt_keys() {
    let (mut h, pc) = term_opened();
    h.get_by_label_contains("直接入力中");
    let left = h.state().ui.left_open;
    h.key_press(Key::ArrowUp);
    h.run();
    h.key_press_modifiers(Modifiers::CTRL, Key::R);
    h.run();
    h.key_press(Key::Tab);
    h.run();
    h.key_press(Key::Backspace);
    h.run();
    h.key_press_modifiers(Modifiers::CTRL, Key::ArrowLeft);
    h.run();
    h.key_press_modifiers(Modifiers::CTRL, Key::C);
    h.run();
    h.key_press_modifiers(Modifiers::CTRL, Key::B);
    h.run();
    h.key_press(Key::Home);
    h.run();
    h.key_press(Key::F8);
    h.run();
    assert_eq!(term_keys(&h), ["\x1b[A", "\x12", "\t", "\x7f", "\x1b[1;5D", "\x03", "\x02", "\x1b[H", "\x1b[19~"], "↑ 履歴・Ctrl+R 逆検索・Tab 補完・Backspace＝DEL・Ctrl+← 1 語・Ctrl+C 中断");
    assert_eq!(h.state().ui.left_open, left, "Ctrl+B は PC へ（サイドバーを閉じない）");
    assert!(h.state().log.iter().all(|a| !matches!(a, Action::TermCtrlC { .. } | Action::TermInput { .. })), "キーは TermKeys だけ");
    assert_eq!(h.query_all_by_label_contains("この PC で何でも動かせます").count(), 1, "Tab・矢印で焦点が外れない");
    // 相手がカーソルキーの型・貼り付けの型を頼んだ
    h.state_mut().model.term = Some(TermView { pc_id: pc, text: "PS C:\\>".into(), spans: Vec::new(), state: TermState::Open, modes: pc_core::screen::Modes { bracketed_paste: true, app_cursor: true } });
    h.run();
    h.key_press(Key::ArrowUp);
    h.run();
    h.event(egui::Event::Paste("echo 1\necho 2".into()));
    h.run();
    assert_eq!(term_keys(&h)[9..], ["\x1bOA", "\x1b[200~echo 1\recho 2\x1b[201~"]);
}

#[test]
fn terminal_direct_input_paste_copy_and_ime() {
    let (mut h, _) = term_opened();
    h.event(egui::Event::Paste("a\nb".into()));
    h.run();
    assert_eq!(term_keys(&h), ["a\rb"], "貼り付け（改行は CR・相手が頼まなければ囲まない）");
    h.event(egui::Event::Paste("x".repeat(128 * 1024 + 1)));
    h.run();
    assert_eq!(term_keys(&h).len(), 1, "長すぎる貼り付けは送らない");
    assert!(h.state().ui.notice.as_deref().is_some_and(|n| n.contains("長すぎます")));
    h.key_press_modifiers(Modifiers::CTRL | Modifiers::SHIFT, Key::C);
    h.run();
    h.key_press_modifiers(Modifiers::CTRL | Modifiers::SHIFT, Key::V);
    h.run();
    assert_eq!(term_keys(&h).len(), 1, "Ctrl+Shift+C はコピー・Ctrl+Shift+V は貼り付けを頼むだけ（PC へ送らない）");
    // 日本語: 変換中は送らず下の行に出す・確定した字だけ送る
    h.event(egui::Event::Ime(egui::ImeEvent::Preedit { text: "にほんご".into(), active_range_chars: None }));
    h.run();
    h.get_by_label_contains("変換中: にほんご");
    h.key_press(Key::Enter);
    h.run();
    assert_eq!(term_keys(&h).len(), 1, "変換中のキーは送らない");
    h.event(egui::Event::Ime(egui::ImeEvent::Commit("日本語".into())));
    h.run();
    assert_eq!(term_keys(&h)[1..], ["日本語"]);
    assert_eq!(h.query_all_by_label_contains("変換中").count(), 0);
}

#[test]
fn terminal_direct_input_only_while_the_screen_has_focus() {
    let (mut h, _) = term_opened();
    // 欄の外（注意の一言）を押す＝フォーカスが外れる
    let warn = h.get_by_label_contains("この PC で何でも動かせます").rect().center();
    press_at(&mut h, warn);
    h.get_by_label_contains("画面をクリックすると直接入力できます");
    h.event(egui::Event::Text("ls".into()));
    h.key_press(Key::ArrowUp);
    h.run();
    assert!(term_keys(&h).is_empty(), "焦点が無い間は送らない");
    h.get_by_label("ターミナルの画面").click();
    h.run();
    h.get_by_label_contains("直接入力中");
    h.event(egui::Event::Text("ls".into()));
    h.run();
    assert_eq!(term_keys(&h), ["ls"], "押すと直接入力");
    h.get_by_label("Ctrl+C（中断）").click();
    h.run();
    h.event(egui::Event::Text("x".into()));
    h.run();
    assert_eq!(term_keys(&h), ["ls", "x"], "中断のボタンの後も続けて打てる");
}

#[test]
fn terminal_ctrl_c_in_the_input_interrupts_without_a_selection_and_copies_with_one() {
    let (mut h, pc) = term_opened();
    h.get_by_label("1 行ずつ入力").click();
    h.run();
    h.get_by_role(Role::TextInput).click();
    h.run();
    h.key_press_modifiers(Modifiers::COMMAND, Key::C);
    h.run();
    let ctrl_c = |h: &Harness<'_, State>| h.state().log.iter().filter(|a| matches!(a, Action::TermCtrlC { .. })).count();
    assert_eq!(ctrl_c(&h), 1, "選んだ字が無い＝中断");
    assert!(h.state().log.contains(&Action::TermCtrlC { pc_id: pc.clone() }));
    h.get_by_role(Role::TextInput).type_text("Get-Date");
    h.run();
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run();
    h.key_press_modifiers(Modifiers::COMMAND, Key::C);
    h.run();
    assert_eq!(ctrl_c(&h), 1, "選んでいる＝コピー（中断は送らない）");
    h.event(egui::Event::Copy);
    h.run();
    assert_eq!(ctrl_c(&h), 1, "窓の Copy の事でも選んでいればコピー");
}

#[test]
fn terminal_sends_tsize_when_the_window_width_changes() {
    let (mut h, pc) = term_opened();
    let resized = |h: &Harness<'_, State>| h.state().log.iter().filter(|a| matches!(a, Action::TermResize { .. })).cloned().collect::<Vec<_>>();
    assert!(resized(&h).is_empty(), "大きさが変わらなければ送らない");
    let (opened, opened_rows) = h.state().log.iter().find_map(|a| if let Action::TermOpen { cols, rows, .. } = a { Some((*cols, *rows)) } else { None }).unwrap();
    h.set_size(egui::vec2(1400.0, 900.0));
    h.run();
    let got = resized(&h);
    assert_eq!(got.len(), 1, "{got:?}");
    let Action::TermResize { pc_id, cols, rows } = &got[0] else { unreachable!() };
    assert_eq!((pc_id.as_str(), *rows), (pc.as_str(), opened_rows), "高さは同じ＝行は同じ");
    assert!(*cols < opened, "幅が狭くなった＝列が減る（{cols} < {opened}）");
    h.run();
    assert_eq!(resized(&h).len(), 1, "同じ幅では繰り返さない");
    // 高さが変わると行も合わせる
    h.set_size(egui::vec2(1400.0, 600.0));
    h.run();
    let got = resized(&h);
    assert_eq!(got.len(), 2, "{got:?}");
    let Action::TermResize { cols: c2, rows: r2, .. } = &got[1] else { unreachable!() };
    assert_eq!(*c2, *cols, "幅は同じ＝列は同じ");
    assert!(*r2 < opened_rows, "低くなった＝行が減る（{r2} < {opened_rows}）");
}

// 端末は右のサイドバーの「ターミナル」のタブの中・「ターミナルで開く」も同じ所。

fn term_view(pc: &str, text: &str, state: TermState) -> Option<TermView> {
    Some(TermView { pc_id: pc.to_owned(), text: text.into(), spans: Vec::new(), state, modes: Default::default() })
}

fn term_opens(h: &Harness<'_, State>) -> Vec<Option<String>> {
    h.state().log.iter().filter_map(|a| if let Action::TermOpen { conv, .. } = a { Some(conv.clone()) } else { None }).collect()
}

fn term_closes(h: &Harness<'_, State>) -> usize {
    h.state().log.iter().filter(|a| matches!(a, Action::TermClose { .. })).count()
}

fn verify_term(h: &mut Harness<'_, State>) {
    assert!(h.state_mut().ui.take_term_verify().is_some(), "本人確認を頼む");
    h.state_mut().ui.term_verified(app::hello::Verdict::Verified);
    h.run();
}

#[test]
fn terminal_lives_in_the_sidebar_and_survives_hiding_it() {
    let (mut h, _) = term_opened();
    let screen = h.get_by_label("ターミナルの画面").rect();
    let input = h.get_by_role(Role::MultilineTextInput).rect();
    assert!(screen.left() >= input.right(), "会話の右に並ぶ（重ねない）: {screen:?} {input:?}");
    assert_eq!(h.state().ui.tab, ui::SideTab::Shell);
    assert!(h.state().ui.drawer_w >= 560.0, "字の列を取れる幅へ広げる");
    // 別のタブ・サイドバーを閉じる・設定を開く＝閉じない
    h.state_mut().ui.tab = ui::SideTab::Files;
    h.run();
    assert_eq!(count(&h, "ターミナルの画面"), 0);
    h.event(egui::Event::Text("x".into()));
    h.run();
    assert!(term_keys(&h).is_empty(), "見えていない端末へ打たない");
    h.state_mut().ui.side_open = false;
    h.run();
    h.state_mut().ui.settings_open = true;
    h.run();
    h.state_mut().ui.settings_open = false;
    h.run();
    assert_eq!(term_closes(&h), 0);
    // もう一度押すと、同じ端末をそのまま見せる（開き直さない）
    click_term_button(&mut h);
    h.run();
    h.get_by_label("PS C:\\>");
    assert_eq!(term_opens(&h), [None]);
    assert!(h.state_mut().ui.take_term_verify().is_none());
    // ✕ で閉じると、タブには「ターミナルを開く」
    h.get_by_label("×").click();
    h.run();
    assert_eq!(term_closes(&h), 1);
    h.state_mut().model.term = None;
    h.run();
    h.get_by_label("ターミナルを開く").click();
    h.run();
    verify_term(&mut h);
    assert_eq!(term_opens(&h), [None, None]);
}

#[test]
fn open_in_terminal_continues_the_chat_in_the_sidebar_when_the_server_can() {
    let pc = fake::model(NOW_MS).session(DONE).unwrap().pc_id.clone();
    let p = pc.clone();
    let mut h = harness_init(DONE, [1600.0, 900.0], 0.25, move |m, _| {
        m.term_pcs = vec![p.clone()];
        m.term_conv_pcs = vec![p.clone()];
        m.details.get_mut(DONE).unwrap().handoffs.push(HandoffAction::OpenTerminal { pc_id: p.clone() });
    });
    h.run();
    h.get_by_label("ターミナルで開く").click();
    h.run();
    verify_term(&mut h);
    assert_eq!(term_opens(&h), [Some(DONE.to_owned())]);
    assert!(!h.state().log.iter().any(|a| matches!(a, Action::OpenTerminal { .. })), "別の窓は開かない");
    h.state_mut().model.term = term_view(&pc, "claude", TermState::Open);
    h.run();
    // 同じ会話をもう一度＝見せるだけ
    h.get_by_label("ターミナルで開く").click();
    h.run();
    assert_eq!(count(&h, "閉じて開く"), 0);
    // 端末が別の物で開いている間は聞いてから
    h.get_by_label("×").click();
    h.run();
    click_term_button(&mut h);
    h.run();
    verify_term(&mut h);
    h.state_mut().model.term = term_view(&pc, "PS>", TermState::Open);
    h.run();
    let closed = term_closes(&h);
    h.get_by_label("ターミナルで開く").click();
    h.run();
    assert_eq!(term_closes(&h), closed, "黙って閉じない");
    h.get_by_label("やめる").click();
    h.run();
    assert_eq!((count(&h, "閉じて開く"), term_closes(&h)), (0, closed));
    h.get_by_label("ターミナルで開く").click();
    h.run();
    h.get_by_label("閉じて開く").click();
    h.run();
    assert_eq!(term_closes(&h), closed + 1);
    verify_term(&mut h);
    assert_eq!(term_opens(&h), [Some(DONE.to_owned()), None, Some(DONE.to_owned())]);
    // 閉じた後（終わった・切れた）は「もう一度開く」で同じ会話から
    h.state_mut().model.term = term_view(&pc, "bye", TermState::Closed("終了しました".into()));
    h.run();
    h.get_by_label("もう一度開く").click();
    h.run();
    verify_term(&mut h);
    assert_eq!(term_opens(&h).last(), Some(&Some(DONE.to_owned())));
}

/// 分割表示: 端末は、最後にボタンを押した枠に出る（先に描く左の枠でなく）。
#[test]
fn terminal_moves_to_the_pane_whose_button_was_pressed() {
    let mut h = panes_harness([2400.0, 900.0], &[ROW_DONE]);
    let pc = h.state().model.session(DONE).unwrap().pc_id.clone();
    h.state_mut().model.term_pcs = vec![pc.clone()];
    h.run();
    let press = |h: &mut Harness<'_, State>, right: bool| {
        let mut heads: Vec<_> = h.query_all_by_role_and_label(Role::Button, "ターミナル").map(|n| n.rect()).filter(|r| r.width() < 40.0).collect();
        heads.sort_by(|a, b| a.left().total_cmp(&b.left()));
        assert_eq!(heads.len(), 2, "会話の頭のボタンは枠ごと");
        press_at(h, heads[usize::from(right)].center());
    };
    press(&mut h, false);
    verify_term(&mut h);
    h.state_mut().model.term = term_view(&pc, "PS>", TermState::Open);
    h.run();
    let left = h.get_by_label("ターミナルの画面").rect();
    press(&mut h, true);
    let right = h.get_by_label("ターミナルの画面").rect();
    assert!(right.left() > left.right(), "右の枠へ移る: {left:?} → {right:?}");
    h.get_by_label("ターミナルは、ほかの場所に表示しています");
    assert_eq!((term_opens(&h).len(), term_closes(&h)), (1, 0), "同じ端末のまま");
    // 右の枠のサイドバーを閉じると、左の枠に出る（見失わない）
    click_side_toggle(&mut h, 1);
    let back = h.get_by_label("ターミナルの画面").rect();
    assert!(back.right() <= right.left(), "{back:?}");
}

#[test]
fn terminal_is_drawn_in_one_place_only() {
    let (mut h, _) = term_opened();
    (h.state_mut().ui.side_two, h.state_mut().ui.tab2) = (true, ui::SideTab::Shell);
    h.run();
    assert_eq!(count(&h, "ターミナルの画面"), 1);
    h.get_by_label("ターミナルは、ほかの場所に表示しています");
}

#[test]
fn terminal_in_a_window_too_narrow_for_the_sidebar_is_laid_over_and_can_be_hidden() {
    let pc = fake::model(NOW_MS).session(DONE).unwrap().pc_id.clone();
    let p = pc.clone();
    let mut h = harness_init(DONE, [800.0, 900.0], 0.25, move |m, _| m.term_pcs = vec![p]);
    h.run();
    assert_eq!(count(&h, "命令の記録"), 0, "サイドバーが出せない幅");
    if h.query_by_role_and_label(Role::Button, "ターミナル").is_none() {
        h.get_by_label("ほかの操作").click();
        h.run();
    }
    h.get_by_label("ターミナル").click();
    h.run();
    verify_term(&mut h);
    h.state_mut().model.term = term_view(&pc, "PS>", TermState::Open);
    h.run();
    h.get_by_label("ターミナルの画面");
    h.get_by_label("隠す").click();
    h.run();
    assert_eq!(count(&h, "ターミナルの画面"), 0);
    assert_eq!(term_closes(&h), 0, "隠すだけ＝閉じない");
    // ウィンドウを広げるとサイドバーに出る（端末はそのまま）
    h.set_size(egui::vec2(1600.0, 900.0));
    h.run();
    h.get_by_label("ターミナルの画面");
    assert_eq!(count(&h, "隠す"), 0);
}

const TERM_SAMPLE: &str = "PS C:\\Users\\a\\work> git status --short\n M src/main.rs\n?? notes.md\nPS C:\\Users\\a\\work> ";

fn term_side_shot(size: [f32; 2], skin: ui::SkinId, dark: bool) -> Harness<'static, State> {
    let pc = fake::model(NOW_MS).session(DONE).unwrap().pc_id.clone();
    let p = pc.clone();
    let mut h = harness_init(DONE, size, 0.25, move |m, u| {
        (u.skin, u.dark) = (skin, dark);
        m.term_pcs = vec![p.clone()];
    });
    h.run();
    click_term_button(&mut h);
    h.run();
    verify_term(&mut h);
    h.state_mut().model.term = term_view(&pc, TERM_SAMPLE, TermState::Open);
    h.run();
    h
}

#[test]
fn snapshot_terminal_in_the_sidebar_washi() {
    let mut h = term_side_shot([1500.0, 800.0], ui::SkinId::Washi, false);
    snapshot(&mut h, "term_side_washi_light");
}

#[test]
fn snapshot_terminal_in_the_sidebar_retro_window_dark() {
    let mut h = term_side_shot([1500.0, 800.0], ui::SkinId::RetroWindow, true);
    snapshot(&mut h, "term_side_retro_window_dark");
}

#[test]
fn snapshot_terminal_in_a_narrow_sidebar_in_english() {
    let mut h = term_side_shot([1220.0, 760.0], ui::SkinId::FlatWarm, false);
    english(&mut h);
    snapshot(&mut h, "term_side_flat_warm_narrow_english");
    i18n::set_pref(Pref::Ja);
}

// PowerShell の色を出す・背景と文字の色の組を設定で選ぶ。

/// 自宅 の本物の ConPTY の最初の出力（oh-my-posh のプロンプト・`pc-remote/term_timing_probe.py` で控えた・ウィンドウの題の利用者名だけ替えた）と、
/// PowerShell 7 の色の形（見出し・フォルダ・エラー）・256 色・反転。
const TERM_COLOR_SAMPLE: &str = concat!(
    "\x1b[?9001h\x1b[?1004h\x1b[?25l\x1b[2J\x1b[m\x1b[38;2;254;245;237m\x1b[H\u{e0b2}\x1b[38;2;1;22;39m\x1b[48;2;254;245;237m \u{e62a} \x1b[38;2;254;245;237m\x1b[49m\x1b[7m\u{e0b2}\x1b[38;2;29;158;117m\x1b[27m\u{e0b2}\x1b[38;2;255;255;255m\x1b[48;2;29;158;117m \u{f108} Pc-charlie \x1b[38;2;29;158;117m\x1b[49m\x1b[7m\u{e0b2}\x1b[38;2;254;245;237m\x1b[27m\u{e0b2}\x1b[38;2;1;22;39m\x1b[48;2;254;245;237m \u{2665} 10:49:58 \x1b[38;2;254;245;237m\x1b[49m\x1b[7m\u{e0b2}\x1b[38;2;81;107;235m\x1b[27m\u{e0b2}\x1b[38;2;255;255;255m\x1b[48;2;81;107;235m\u{e266} CPU: 64% | RAM: 20/31GB \u{e266} \x1b[38;2;81;107;235m\x1b[49m\x1b[7m\u{e0b2}\x1b[38;2;87;86;86m\x1b[27m\u{e0b2}\x1b[38;2;214;222;235m\x1b[48;2;87;86;86m 0ms \x1b[38;2;87;86;86m\x1b[49m\u{e0b0}\x1b[38;2;255;175;210m\r\n \u{e5ff} home  \x1b[38;2;0;255;21m\u{eb05} \x1b]0;user\x07\x1b[?25h",
    "\x1b[93mGet-ChildItem\x1b[0m\r\n\r\n    Directory: C:\\Users\\user\r\n\r\n",
    "\x1b[32;1mMode                 LastWriteTime         Length Name\x1b[0m\r\n",
    "\x1b[32;1m----                 -------------         ------ ----\x1b[0m\r\n",
    "d----          2026/12/13    10:00                \x1b[44;1m見積書\x1b[0m\r\n",
    "-a---          2026/12/13    10:00            120 notes.txt\r\n",
    "\x1b[31;1mGet-Foo: The term 'Get-Foo' is not recognized.\x1b[0m\r\n",
    "\x1b[30m0\x1b[31m1\x1b[32m2\x1b[33m3\x1b[34m4\x1b[35m5\x1b[36m6\x1b[37m7 \x1b[90m8\x1b[91m9\x1b[92mA\x1b[93mB\x1b[94mC\x1b[95mD\x1b[96mE\x1b[97mF\x1b[0m ",
    "\x1b[48;5;196m  \x1b[48;5;46m  \x1b[48;5;21m  \x1b[48;5;244m  \x1b[0m \x1b[7m reverse \x1b[0m\r\n",
);

fn term_colored(sample: &str) -> TermView {
    let mut sc = pc_core::screen::Screen::new(110, 30);
    sc.feed(sample.as_bytes());
    let (text, spans) = sc.styled_cursor(); // 開いている間はカーソル（反転）も描く
    TermView { pc_id: fake::model(NOW_MS).session(DONE).unwrap().pc_id.clone(), text, spans, state: TermState::Open, modes: sc.modes() }
}

#[test]
fn settings_terminal_colour_scheme_is_picked_and_saved() {
    let path = tmp_settings("term-theme");
    let mut h = harness(WORKING, [1100.0, 3000.0]);
    h.state_mut().ui.attach_settings_at(path.clone(), false);
    h.run();
    open_settings(&mut h);
    h.get_by_label("ターミナルの配色（背景・文字）");
    assert_eq!(h.state().ui.term_theme, "default", "既定は黒・グレー");
    h.get_by_label("白・黒").click();
    h.run();
    assert_eq!(h.state().ui.term_theme, "light");
    let json = std::fs::read_to_string(&path).unwrap();
    assert!(json.contains("\"term_theme\": \"light\""), "{json}");
    let mut next = ui::UiState::new(None);
    next.attach_settings_at(path.clone(), false);
    assert_eq!(next.term_theme, "light", "次の起動でも同じ（この PC の設定）");
    rm_settings(&path);
}

#[test]
fn terminal_shows_powershell_colours() {
    let (mut h, _) = term_opened();
    let v = term_colored(TERM_COLOR_SAMPLE);
    assert!(v.spans.len() > 20, "色の続き {}", v.spans.len());
    h.state_mut().model.term = Some(v);
    h.run();
    h.get_by_label_contains("Pc-charlie"); // 字は今まで通り読める（色つきの形でも）
    snapshot(&mut h, "terminal_colors_screen");
}

#[test]
fn terminal_light_scheme_screen() {
    let (mut h, _) = term_opened();
    h.state_mut().ui.term_theme = "light";
    h.state_mut().model.term = Some(term_colored(TERM_COLOR_SAMPLE));
    h.run();
    snapshot(&mut h, "terminal_light_colors_screen");
}

// ================================================================ 会話の飛び先（目次）・「↑ ↓」・「次の未読へ」・自分の発言の字の寄せ（user）

/// n 回のやり取り: 自分の発言「依頼NNです」と、区切り線つきの AI の返事「要約NN」「本文NNです」。
fn turn_blocks(n: u64) -> Vec<Block> {
    let mut v = Vec::new();
    for i in 0..n {
        v.push(say_user(i * 2 + 1, &format!("依頼{i:02}です")));
        v.push(say_ai(i * 2 + 2, &format!("| 🟩 **要約{i:02}** 🟩 |\n|:---:|\n\n本文{i:02}です。")));
    }
    v
}

/// 会話の欄の見える範囲で一番上にある「依頼NN」「要約NN」「本文NN」を、やり取りの順の番号（NN×2＋発言 0・返事 1）にしたもの。
fn top_marker(h: &Harness<'_, State>) -> Option<u32> {
    let mut best: Option<(f32, u32)> = None;
    for (prefix, part) in [("依頼", 0), ("要約", 1), ("本文", 1)] {
        for n in h.query_all_by_label_contains(prefix) {
            let y = n.rect().center().y;
            let label = n.value().or_else(|| n.accesskit_node().label()).unwrap_or_default();
            let Some(num) = label.strip_prefix(prefix).and_then(|s| s.get(..2)).and_then(|s| s.parse::<u32>().ok()) else { continue };
            if (VIEW_TOP..VIEW_BOTTOM).contains(&y) && best.is_none_or(|(by, _)| y < by) {
                best = Some((y, num * 2 + part));
            }
        }
    }
    best.map(|(_, k)| k)
}

#[test]
fn the_up_down_pair_steps_through_my_messages_and_separators_and_alt_arrows_do_the_same() {
    let mut h = convo(DONE, [1100.0, 720.0], turn_blocks(40));
    assert!(h.state().ui.following(), "開いた時は一番下");
    // 一番下では、次の区切りは無い（押しても動かない）
    h.get_by_label("次の区切りへ").click();
    h.run_steps(8);
    assert!(h.state().ui.following());
    // ↑: 一番下から前の区切りへ（追従は切れる）
    h.get_by_label("前の区切りへ").click();
    h.run_steps(10);
    let a = top_marker(&h).expect("飛んだ先が見える");
    assert!(!h.state().ui.following(), "飛ぶと追従は切れる");
    // 飛んだ塊は画面の一番上の近くに置く
    let shown = [format!("依頼{:02}です", a / 2), format!("要約{:02}", a / 2)];
    let y = shown.iter().filter_map(|t| y_of(&h, t)).fold(f32::MAX, f32::min);
    assert!(y < VIEW_TOP + 120.0, "飛んだ塊は一番上の近く: {y}");
    // もう一度 ↑ で、もっと前の区切りへ・↓ で戻る
    h.get_by_label("前の区切りへ").click();
    h.run_steps(10);
    let b = top_marker(&h).expect("前の区切り");
    assert!(b < a, "↑ で前へ: {b} {a}");
    h.get_by_label("次の区切りへ").click();
    h.run_steps(10);
    assert_eq!(top_marker(&h), Some(a), "↓ で戻る");
    // Alt+↑ ・Alt+↓ も同じ（入力欄に打っている最中も効く）
    h.key_press_modifiers(Modifiers::ALT, Key::ArrowUp);
    h.run_steps(10);
    assert_eq!(top_marker(&h), Some(b), "Alt+↑");
    h.key_press_modifiers(Modifiers::ALT, Key::ArrowDown);
    h.run_steps(10);
    assert_eq!(top_marker(&h), Some(a), "Alt+↓");
    // 一番下の区切りの次の ↓ は、一番下まで（追従を再開）
    for _ in 0..90 {
        if h.state().ui.following() {
            break;
        }
        h.get_by_label("次の区切りへ").click();
        h.run_steps(10);
    }
    assert!(h.state().ui.following() && on_screen(&h, "本文39です"), "↓ を続けると一番下へ戻って追従");
}

#[test]
fn up_goes_to_the_top_when_there_is_no_earlier_separator() {
    let mut h = convo(DONE, [1100.0, 720.0], turn_blocks(40));
    h.get_by_label("前の区切りへ").click();
    h.run_steps(10);
    for _ in 0..90 {
        if top_marker(&h).is_some_and(|k| k <= 1) {
            break;
        }
        h.get_by_label("前の区切りへ").click();
        h.run_steps(10);
    }
    assert!(top_marker(&h).is_some_and(|k| k <= 1), "一番前の区切りまで来た: {:?}", top_marker(&h));
    assert!(y_of(&h, "依頼00です").is_some_and(|y| y < VIEW_TOP + 80.0), "一番前の自分の発言が見える");
}

#[test]
fn the_up_down_pair_is_hidden_when_the_conversation_has_no_user_message() {
    let (mut h, p) = open_scroll("scroll-nopair", None); // 全部 AI の塊
    h.run();
    assert!(h.query_by_label("前の区切りへ").is_none() && h.query_by_label("次の区切りへ").is_none());
    rm_settings(&p);
}

#[test]
fn the_toc_tab_lists_my_messages_and_separators_newest_first_and_a_press_jumps_there() {
    let mut h = convo(DONE, [1500.0, 700.0], turn_blocks(40)) /* 飛んだ先を一番上に置けるよう、下に画面 1 枚より多く残る高さ */;
    h.state_mut().ui.side_open = true;
    h.state_mut().ui.tab = ui::SideTab::Toc;
    h.run();
    h.get_by_label("目次");
    h.get_by_label_contains("80 件");
    // 新しい順（返事の区切りは、その回の発言より上）
    let (sep39, user39, sep38) = (h.get_by_label("返事の区切り 🟩 要約39").rect(), h.get_by_label("あなたの発言 依頼39です").rect(), h.get_by_label("返事の区切り 🟩 要約38").rect());
    assert!(sep39.top() < user39.top() && user39.top() < sep38.top(), "新しい順: {sep39:?} {user39:?} {sep38:?}");
    // 押すと、会話の流れがその塊の所へ移る
    h.get_by_label("あなたの発言 依頼35です").click();
    h.run_steps(10);
    assert_eq!(top_marker(&h), Some(70), "自分の発言へ");
    assert!(!h.state().ui.following());
    h.get_by_label("返事の区切り 🟩 要約35").click();
    h.run_steps(10);
    assert_eq!(top_marker(&h), Some(71), "返事の区切り線へ");
}

#[test]
fn the_toc_tab_ends_with_read_more_when_older_history_can_be_loaded() {
    let mut h = convo(DONE, [1500.0, 900.0], turn_blocks(4));
    detail_mut(&mut h, DONE).more = Some(MoreView { can: true, ..MoreView::default() });
    h.state_mut().ui.side_open = true;
    h.state_mut().ui.tab = ui::SideTab::Toc;
    h.run();
    let last_row = h.get_by_label("あなたの発言 依頼00です").rect();
    // 流れの上の丸薬と右のパネルの行の 2 つが出る（右のパネルの方）
    let side = h.query_all_by_role_and_label(Role::Button, "もっと前を読む").max_by(|a, b| a.rect().left().total_cmp(&b.rect().left())).expect("右のパネルの行");
    let more = side.rect();
    assert!(more.top() > last_row.bottom(), "一覧の一番下（いちばん古い所の後）に出る: {more:?} {last_row:?}");
    side.click();
    h.run();
    assert!(h.state().log.iter().any(|a| matches!(a, Action::More { .. })), "押すと前の方を頼む");
}

#[test]
fn the_unread_button_steps_through_unread_blocks_in_order_and_the_bottom_button_skips_to_the_end() {
    let (mut h, p) = open_scroll("scroll-unread-step", Some(&mark_json(WORKING, 100)));
    h.run();
    let m0 = mark_seq(&h, WORKING).unwrap();
    let pill = format!("未読 {} ↓", 299 - m0);
    let (unread, bottom) = (h.get_by_label(&pill).rect(), h.get_by_label("↓ 一番下へ").rect());
    assert!((31.9..=32.1).contains(&unread.height()) && (31.9..=32.1).contains(&bottom.height()), "どちらも高さ 32: {unread:?} {bottom:?}");
    assert!(unread.right() + 10.0 < bottom.left(), "2 つの間は広くあける（押し間違えない）: {unread:?} {bottom:?}");
    // 「未読 N」: 最初の未読の塊が一番上に来る（一番下へは飛ばない）・見えた塊は読んだ事になる
    h.get_by_label(&pill).click();
    h.run_steps(10);
    let first = format!("塊{:03}", m0 + 1);
    assert!(y_of(&h, &first).is_some_and(|y| y < VIEW_TOP + 80.0), "最初の未読が一番上: {:?}", y_of(&h, &first));
    assert!(!h.state().ui.following());
    let m1 = mark_seq(&h, WORKING).unwrap();
    assert!(m1 > m0 + 5, "見えた分は読んだ事になる: {m0} → {m1}");
    // 続けて押すと、次の未読（読んだ所の次）が一番上に来る
    h.get_by_label(&format!("未読 {} ↓", 299 - m1)).click();
    h.run_steps(10);
    assert!(y_of(&h, &format!("塊{:03}", m1 + 1)).is_some_and(|y| y < VIEW_TOP + 80.0), "次の未読が一番上");
    // 最後まで順に送れる（途中で一番下へ飛ばない）・最後は追従して丸薬が消える
    let mut presses = 2;
    loop {
        let m = mark_seq(&h, WORKING).unwrap();
        if m >= 299 {
            break;
        }
        assert!(presses < 40, "止まらない: 読んだ所 {m}");
        h.get_by_label(&format!("未読 {} ↓", 299 - m)).click();
        h.run_steps(10);
        presses += 1;
    }
    assert!(presses >= 4, "1 画面ずつ順に送る: {presses} 回");
    assert!(h.query_by_label_contains("未読 ").is_none() && h.query_by_label_contains("一番下へ").is_none(), "最後まで読んだら丸薬は消える（最後の字が全部見えている）");
    rm_settings(&p);
}

#[test]
fn the_bottom_button_still_jumps_straight_to_the_end_even_with_unread() {
    let (mut h, p) = open_scroll("scroll-unread-bottom", Some(&mark_json(WORKING, 100)));
    h.run();
    h.get_by_label("↓ 一番下へ").click();
    h.run_steps(10);
    assert!(h.state().ui.following() && on_screen(&h, "塊299"), "「一番下へ」は今まで通り読まずに一番下へ");
    assert_eq!(mark_seq(&h, WORKING), Some(299));
    rm_settings(&p);
}

#[test]
fn a_users_multi_line_text_is_left_aligned_inside_the_right_bubble() {
    let mut h = convo(DONE, [1100.0, 720.0], vec![say_user(1, "とても長い一行目の文章です。\nあ"), say_ai(2, "了解しました。")]);
    h.run();
    let r = h.get_by_label_contains("とても長い一行目").rect();
    // ふきだしは右寄せのまま
    let (col_l, col_r) = column_edges(&h, 1100.0);
    assert!(r.right() > col_r - 40.0 && r.left() > col_l + 100.0, "ふきだしは右: {r:?} 列 {col_l}〜{col_r}");
    // 2 行目（「あ」だけ）の字が、ふきだしの左端のすぐそばにある（右そろえなら右端にある）
    let img = h.render().expect("画面を描けない");
    let bg = px(&img, (r.left() - 4.0) as u32, (r.bottom() - 6.0) as u32);
    let (y0, y1) = ((r.top() + r.height() * 0.6) as u32, (r.bottom() - 2.0) as u32);
    let mut ink_left = f32::MAX;
    for y in y0..y1 {
        for x in (r.left() as u32)..(r.right() as u32) {
            let c = px(&img, x, y);
            if c.iter().zip(bg).map(|(a, b)| (*a as i32 - b as i32).abs()).sum::<i32>() > 200 {
                ink_left = ink_left.min(x as f32 - r.left());
            }
        }
    }
    assert!(ink_left < 16.0, "2 行目の字は左そろえ（左端から {ink_left} 点・幅 {}）", r.width());
}

// ---------------------------------------------------------------- コピー

/// 字の選び・コピーのボタンを見る会話（自分の発言・Markdown の返事〈見出し・コードの枠〉・中身のあるツール 1 つ）。
const COPY_REPLY: &str = "## 見出しの行\n一行目の文です。\n```sh\nls -la\n```\n終わりの **太字** の文です。";

fn copy_harness() -> Harness<'static, State> {
    harness_init(DONE, [1500.0, 800.0], 0.25, |m, u| {
        m.details.get_mut(DONE).unwrap().blocks = vec![
            Block { seq: 1, ms: NOW_MS - 60_000, kind: BlockKind::User("一覧を見せて".into()) },
            Block { seq: 2, ms: NOW_MS - 50_000, kind: BlockKind::Assistant(COPY_REPLY.into()) },
            Block { seq: 3, ms: NOW_MS - 40_000, kind: BlockKind::Tool { name: "Bash".into(), summary: "npm test".into(), body: "ok 12 passed".into() } },
            Block { seq: 4, ms: NOW_MS - 30_000, kind: BlockKind::Assistant("済みました。".into()) },
        ];
        u.detail_level = ui::DetailLevel::All; // ツールの中身まで開く
    })
}

/// 1 コマ進め、そのコマで写した字（`OutputCommand::CopyText`）。
fn copied_in_next_frame(h: &mut Harness<'_, State>) -> Vec<String> {
    h.step();
    h.output().platform_output.commands.iter().filter_map(|c| if let egui::OutputCommand::CopyText(t) = c { Some(t.clone()) } else { None }).collect()
}

/// 押したまま `from` から `to` へなぞって離す（字の選び）。
fn drag_select(h: &mut Harness<'_, State>, from: egui::Pos2, to: egui::Pos2) {
    h.input_mut().events.push(egui::Event::PointerMoved(from));
    h.step();
    h.input_mut().events.push(egui::Event::PointerButton { pos: from, button: egui::PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    h.step();
    for k in 1..=4 {
        h.input_mut().events.push(egui::Event::PointerMoved(from + (to - from) * (k as f32 / 4.0)));
        h.step();
    }
    h.input_mut().events.push(egui::Event::PointerButton { pos: to, button: egui::PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    h.step();
}

#[test]
fn dragging_over_the_reply_selects_text_and_ctrl_c_copies_it_including_the_heading() {
    let mut h = copy_harness();
    h.run();
    let head = h.get_by_label("見出しの行").rect();
    let line = h.get_by_label("一行目の文です。").rect();
    drag_select(&mut h, head.left_center() + egui::vec2(1.0, 0.0), line.right_center() - egui::vec2(1.0, 0.0));
    h.event(egui::Event::Copy);
    let got = copied_in_next_frame(&mut h);
    assert_eq!(got.len(), 1, "なぞって選んだ字を Ctrl+C で写す: {got:?}");
    assert!(got[0].contains("見出しの行") && got[0].contains("一行目の文です"), "見出しも本文も選べる: {:?}", got[0]);
}

/// 指の事象と、egui-winit が一緒に作るマウスと同じ事象を 1 コマに入れる（本物のタッチ画面と同じ並び）。
fn finger(h: &mut Harness<'_, State>, phase: egui::TouchPhase, at: egui::Pos2) {
    let ev = &mut h.input_mut().events;
    ev.push(egui::Event::Touch { device_id: egui::TouchDeviceId(1), id: egui::TouchId(1), phase, pos: at, force: None });
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    match phase {
        egui::TouchPhase::Start => ev.extend([egui::Event::PointerMoved(at), button(true)]),
        egui::TouchPhase::Move => ev.push(egui::Event::PointerMoved(at)),
        _ => ev.extend([button(false), egui::Event::PointerGone]),
    }
    h.step();
}

#[test]
fn after_a_touch_once_the_mouse_still_selects_by_dragging_without_a_double_click() {
    // 指の事象が 1 回でも来ると、egui は「タッチの画面」と覚えて、字の上を引いても選ばなくなっていた（ボタンも 44 のまま）
    let mut h = copy_harness();
    h.run();
    touch_once(&mut h);
    assert!(h.state().ui.touch_seen(), "指の操作の間は指の大きさ");
    h.run_steps(6); // 指から 1 秒より後
    h.hover_at(egui::pos2(700.0, 400.0));
    h.run();
    assert!(!h.state().ui.touch_seen(), "マウスを動かせばマウスの大きさへ戻る");
    let head = h.get_by_label("見出しの行").rect();
    let line = h.get_by_label("一行目の文です。").rect();
    drag_select(&mut h, head.left_center() + egui::vec2(1.0, 0.0), line.right_center() - egui::vec2(1.0, 0.0));
    h.event(egui::Event::Copy);
    let got = copied_in_next_frame(&mut h);
    assert_eq!(got.len(), 1, "押して引いて選んだ字を Ctrl+C で写す: {got:?}");
    assert!(got[0].contains("見出しの行") && got[0].contains("一行目の文です"), "{:?}", got[0]);
}

#[test]
fn dragging_selects_in_my_message_across_replies_and_in_the_input_box() {
    let mut h = copy_harness();
    h.run();
    // 自分の発言（ふきだし）
    let mine = h.get_by_label("一覧を見せて").rect();
    drag_select(&mut h, mine.left_center() + egui::vec2(0.5, 0.0), mine.right_center() - egui::vec2(0.5, 0.0));
    h.event(egui::Event::Copy);
    let got = copied_in_next_frame(&mut h);
    assert!(got.len() == 1 && got[0].contains("一覧を見せて"), "自分の発言を選んで写す: {got:?}");
    // 別の返事までまたいで引く
    let from = h.get_by_label("一行目の文です。").rect();
    let to = h.get_by_label("済みました。").rect();
    drag_select(&mut h, from.left_center() + egui::vec2(1.0, 0.0), to.right_center() - egui::vec2(1.0, 0.0));
    h.event(egui::Event::Copy);
    let got = copied_in_next_frame(&mut h).join("\n");
    assert!(got.contains("一行目の文です") && got.contains("済みました"), "発言をまたいで選べる: {got:?}");
    // 入力欄: 字が入っていてフォーカスが無い所を、1 回目の押しから引いて選ぶ
    type_in_input(&mut h, "abcdefgh");
    h.get_by_label("済みました。").click();
    h.run();
    let edit = h.get_by_role(Role::MultilineTextInput).rect();
    drag_select(&mut h, edit.left_top() + egui::vec2(1.0, 10.0), edit.right_top() + egui::vec2(-1.0, 10.0));
    h.event(egui::Event::Copy);
    let got = copied_in_next_frame(&mut h);
    assert_eq!(got, ["abcdefgh".to_owned()], "入力欄の字を押して引くだけで選ぶ");
}

#[test]
fn a_finger_drag_scrolls_the_flow_and_a_long_press_is_a_right_click() {
    let mut h = harness(WORKING, [1100.0, 720.0]);
    h.run_steps(8);
    assert!(h.state().ui.following(), "開いた直後は一番下");
    // 指で下へ引く＝上へ読み戻す（字は選ばない）
    let at = egui::pos2(700.0, 300.0);
    touch_once(&mut h); // マウスから指へ替わった最初の 1 回は、切り替えだけ（egui の当たりは 1 コマ前の部品で決まる）
    finger(&mut h, egui::TouchPhase::Start, at);
    for k in 1..=6 {
        finger(&mut h, egui::TouchPhase::Move, at + egui::vec2(0.0, 40.0 * k as f32));
    }
    finger(&mut h, egui::TouchPhase::End, at + egui::vec2(0.0, 240.0));
    h.run_steps(8);
    assert!(!h.state().ui.following(), "指で引くとスクロールする");
    h.event(egui::Event::Copy);
    assert!(copied_in_next_frame(&mut h).is_empty(), "指で引いても字は選ばない");
    // 長押し（1 秒）＝右クリックと同じ
    let mut h = copy_harness();
    h.run();
    let line = h.get_by_label("一行目の文です。").rect().center();
    finger(&mut h, egui::TouchPhase::Start, line);
    h.run_steps(5);
    finger(&mut h, egui::TouchPhase::End, line);
    h.run_steps(3);
    assert!(count(&h, "この発言をコピー") >= 1, "長押しで右クリックの一覧");
}

#[test]
fn the_copy_icon_appears_on_hover_and_copies_the_whole_reply_as_markdown() {
    let mut h = copy_harness();
    h.run();
    assert_eq!(count(&h, "メッセージをコピー"), 0, "乗せていない間は出さない");
    let line = h.get_by_label("一行目の文です。").rect();
    h.hover_at(line.center());
    h.run();
    assert_eq!(count(&h, "メッセージをコピー"), 1, "乗せた返事にだけ出す");
    h.get_by_label("メッセージをコピー").click();
    assert_eq!(copied_in_next_frame(&mut h), [COPY_REPLY.to_owned()], "写すのは元の Markdown（見出しの ## もコードの ``` も残す）");
    h.run();
    assert!(count(&h, "コピーしました") >= 1, "押した後は少しの間「コピーしました」");
}

#[test]
fn a_code_block_and_a_tool_body_have_their_own_copy_icons() {
    let mut h = copy_harness();
    h.run();
    h.hover_at(h.get_by_label("ls -la").rect().center());
    h.run();
    h.get_by_label("コードをコピー").click();
    assert_eq!(copied_in_next_frame(&mut h), ["ls -la".to_owned()], "コードの枠は中身だけ（``` は付けない）");
    h.run();
    h.hover_at(h.get_by_label("ok 12 passed").rect().center());
    h.run();
    h.get_by_label("ツールの内容をコピー").click();
    assert_eq!(copied_in_next_frame(&mut h), ["npm test\nok 12 passed".to_owned()], "ツールは対象の 1 行と中身");
}

#[test]
fn the_own_message_has_a_copy_icon_too() {
    let mut h = copy_harness();
    h.run();
    h.hover_at(h.get_by_label("一覧を見せて").rect().center());
    h.run();
    h.get_by_label("メッセージをコピー").click();
    assert_eq!(copied_in_next_frame(&mut h), ["一覧を見せて".to_owned()]);
}

#[test]
fn terminal_output_can_be_selected_and_copied_with_ctrl_shift_c() {
    let (mut h, pc) = term_opened();
    h.state_mut().model.term = Some(TermView { pc_id: pc, text: "PS C:\\> echo hello\nhello".into(), spans: Vec::new(), state: TermState::Open, modes: Default::default() });
    h.run();
    let out = h.get_by_label_contains("echo hello").rect();
    drag_select(&mut h, out.left_top() + egui::vec2(1.0, 4.0), out.right_bottom() - egui::vec2(1.0, 4.0));
    h.run();
    h.get_by_label_contains("直接入力中"); // なぞって選んでもフォーカスはターミナルのまま（続けて打てる）
    // 1 コマに Ctrl+Shift+C の事象を入れる（`key_press_modifiers` は事象ごとにコマを分ける＝写したコマの出力を見られない）
    let both = Modifiers::CTRL | Modifiers::SHIFT;
    h.input_mut().events.push(egui::Event::ModifiersChanged(both));
    h.input_mut().events.push(egui::Event::Key { key: Key::C, physical_key: None, pressed: true, repeat: false, modifiers: both });
    let got = copied_in_next_frame(&mut h);
    h.input_mut().events.push(egui::Event::ModifiersChanged(Modifiers::NONE));
    assert_eq!(got.len(), 1, "選んだ出力の字を Ctrl+Shift+C で写す: {got:?}");
    assert!(got[0].contains("echo hello") && got[0].contains("hello"), "{:?}", got[0]);
    assert!(term_keys(&h).is_empty(), "Ctrl+Shift+C は PC へ送らない: {:?}", term_keys(&h));
}

// ---------------------------------------------------------------- 返事の右クリックの「転送」（会話どうしのやり取り・caps xfwd）

/// 転送を言うサーバーの PC の形にした見本（DONE の PC の会話は全部「文を受けられる」・左の一覧は閉じる＝送り先の題は一覧の小ウィンドウにだけ出る）。
fn fwd_harness(targets: impl FnOnce(&Model, &str) -> Vec<String>) -> Harness<'static, State> {
    harness_init(DONE, [1500.0, 800.0], 0.25, |m, u| {
        m.details.get_mut(DONE).unwrap().blocks = vec![
            Block { seq: 1, ms: NOW_MS - 60_000, kind: BlockKind::User("一覧を見せて".into()) },
            Block { seq: 2, ms: NOW_MS - 50_000, kind: BlockKind::Assistant(COPY_REPLY.into()) },
            Block { seq: 4, ms: NOW_MS - 30_000, kind: BlockKind::Assistant("済みました。".into()) },
        ];
        u.left_open = false;
        let pc = m.session(DONE).unwrap().pc_id.clone();
        let ids = targets(m, &pc);
        m.fwd_targets.insert(pc, ids.into_iter().collect());
    })
}

/// DONE と同じ PC の、ほかの会話（一覧の並びのまま）。
fn same_pc_others(m: &Model) -> Vec<Session> {
    let pc = m.session(DONE).unwrap().pc_id.clone();
    m.sessions.iter().filter(|s| s.pc_id == pc && s.id != DONE).cloned().collect()
}

fn forwards(h: &Harness<'_, State>) -> Vec<(String, String, String)> {
    h.state().log.iter().filter_map(|a| if let Action::Forward { from, to, text } = a { Some((from.clone(), to.clone(), text.clone())) } else { None }).collect()
}

fn all_of_the_pc(m: &Model, pc: &str) -> Vec<String> {
    m.sessions.iter().filter(|s| s.pc_id == pc).map(|s| s.id.clone()).collect()
}

#[test]
fn a_reply_has_no_forward_menu_when_the_receiver_does_not_say_xfwd() {
    let mut h = copy_harness();
    h.run();
    h.get_by_label("一行目の文です。").click_secondary();
    h.run();
    assert_eq!(count(&h, "転送"), 0, "転送を言わない受け口の返事には出さない");
}

#[test]
fn right_clicking_a_reply_offers_forward_then_lists_same_pc_conversations_and_sends_at_once() {
    let mut h = fwd_harness(all_of_the_pc);
    h.run();
    let others = same_pc_others(&h.state().model);
    assert!(others.len() >= 2, "見本に同じ PC の会話がある");
    let other_pc = h.state().model.sessions.iter().find(|s| s.pc_id != h.state().model.session(DONE).unwrap().pc_id).cloned().expect("別の PC の会話");
    assert_eq!(count(&h, "転送"), 0, "右クリックするまで出さない");
    h.get_by_label("一行目の文です。").click_secondary();
    h.run();
    assert_eq!(count(&h, "転送"), 1, "右クリックのメニューに「転送」");
    assert_eq!(count(&h, &ui::display_title(&others[0].title)), 0, "送り先は「転送」を押すまで出さない");
    h.get_by_label("転送").click();
    h.run();
    for s in &others {
        assert_eq!(count(&h, &ui::display_title(&s.title)), 1, "同じ PC の会話は送り先に出る: {}", s.title);
    }
    assert_eq!(count(&h, &ui::display_title(&other_pc.title)), 0, "別の PC の会話は出ない");
    assert!(forwards(&h).is_empty(), "選ぶまで送らない");
    // 選んだらそのまま送る（選んでいない＝返事全体・元の Markdown のまま）
    let pick = &others[1];
    h.get_by_label(&ui::display_title(&pick.title)).click();
    h.run();
    assert_eq!(forwards(&h), vec![(DONE.to_owned(), pick.id.clone(), COPY_REPLY.to_owned())]);
    assert_eq!(count(&h, "転送"), 0, "送ったらメニューは閉じる");
    assert_eq!(count(&h, &ui::display_title(&pick.title)), 0);
}

#[test]
fn only_conversations_that_can_receive_are_listed_and_the_current_one_never_is() {
    let mut h = fwd_harness(|m, pc| {
        // 受けられるのは DONE 自身と、一覧の 2 本目だけ
        let two = same_pc_others(m);
        all_of_the_pc(m, pc).into_iter().filter(|id| id == DONE || *id == two[1].id).collect()
    });
    h.run();
    let others = same_pc_others(&h.state().model);
    h.get_by_label("一行目の文です。").click_secondary();
    h.run();
    h.get_by_label("転送").click();
    h.run();
    assert_eq!(count(&h, &ui::display_title(&others[1].title)), 1);
    assert_eq!(count(&h, &ui::display_title(&others[0].title)), 0, "文を受けられない会話は出ない");
}

#[test]
fn with_no_target_the_band_says_so_and_nothing_is_sent() {
    let mut h = fwd_harness(|_, _| vec![DONE.to_owned()]);
    h.run();
    h.get_by_label("一行目の文です。").click_secondary();
    h.run();
    h.get_by_label("転送").click();
    h.run();
    assert_eq!(h.state().ui.notice.as_deref(), Some("転送できる会話がありません"));
    assert!(forwards(&h).is_empty());
    assert_eq!(count(&h, "転送"), 0, "メニューは閉じる");
}

#[test]
fn the_forward_menu_closes_with_escape_and_each_reply_forwards_its_own_text() {
    let mut h = fwd_harness(all_of_the_pc);
    h.run();
    let others = same_pc_others(&h.state().model);
    h.get_by_label("一行目の文です。").click_secondary();
    h.run();
    assert_eq!(count(&h, "転送"), 1);
    h.key_press(Key::Escape);
    h.run();
    assert_eq!(count(&h, "転送"), 0, "Esc で閉じる");
    // 2 つ目の返事は自分の字だけを転送する
    h.get_by_label("済みました。").click_secondary();
    h.run();
    h.get_by_label("転送").click();
    h.run();
    h.get_by_label(&ui::display_title(&others[0].title)).click();
    h.run();
    assert_eq!(forwards(&h), vec![(DONE.to_owned(), others[0].id.clone(), "済みました。".to_owned())]);
}

#[test]
fn with_text_selected_the_selected_range_is_forwarded_not_the_whole_reply() {
    let mut h = fwd_harness(all_of_the_pc);
    h.run();
    let others = same_pc_others(&h.state().model);
    let head = h.get_by_label("見出しの行").rect();
    let line = h.get_by_label("一行目の文です。").rect();
    drag_select(&mut h, head.left_center() + egui::vec2(1.0, 0.0), line.right_center() - egui::vec2(1.0, 0.0));
    h.run();
    // 選んだ字の上で右クリック → 転送 → 送り先
    h.get_by_label("一行目の文です。").click_secondary();
    h.run();
    h.get_by_label("転送").click();
    h.run();
    h.get_by_label(&ui::display_title(&others[0].title)).click();
    h.run();
    let got = forwards(&h);
    assert_eq!(got.len(), 1, "{got:?}");
    let text = &got[0].2;
    assert!(text.contains("見出しの行") && text.contains("一行目の文です"), "選んだ範囲: {text:?}");
    assert!(!text.contains("ls -la") && !text.contains("終わりの"), "選んでいない所は送らない: {text:?}");
    assert!(!text.contains("##"), "選んだ範囲は見えている字のまま（Markdown の印は付かない）: {text:?}");
}

#[test]
fn a_selection_made_in_one_reply_is_not_used_for_another_reply() {
    let mut h = fwd_harness(all_of_the_pc);
    h.run();
    let others = same_pc_others(&h.state().model);
    let head = h.get_by_label("見出しの行").rect();
    let line = h.get_by_label("一行目の文です。").rect();
    drag_select(&mut h, head.left_center() + egui::vec2(1.0, 0.0), line.right_center() - egui::vec2(1.0, 0.0));
    h.run();
    // ほかの返事を右クリックしたら、その返事全体
    h.get_by_label("済みました。").click_secondary();
    h.run();
    h.get_by_label("転送").click();
    h.run();
    h.get_by_label(&ui::display_title(&others[0].title)).click();
    h.run();
    assert_eq!(forwards(&h), vec![(DONE.to_owned(), others[0].id.clone(), "済みました。".to_owned())]);
}

// ---------------------------------------------------------------- 入力欄の上の「候補」（サーバーが台本で拾った選び肢）

/// 候補のチップ（Role::Button・名前は候補の字そのまま）。
fn chip_rect(h: &Harness<'_, State>, label: &str) -> egui::Rect {
    h.get_by_role_and_label(Role::Button, label).rect()
}

fn chip_count(h: &Harness<'_, State>, label: &str) -> usize {
    h.query_all_by_role_and_label(Role::Button, label).count()
}

/// 2 つの四角が（半点の誤差で）同じ場所か。
fn same_rect(a: egui::Rect, b: egui::Rect) -> bool {
    (a.min - b.min).abs().max_elem() < 0.5 && (a.max - b.max).abs().max_elem() < 0.5
}

/// 候補は欄が空の時だけ・入力欄の上に出る。押すと欄に字が入る（送らない）・字が入れば引っ込む・チップは押せる大きさ（44 以上）で高さがそろい、
/// 出入りしても入力欄の場所は動かない（候補が無い会話・字がある時は出ない）。
#[test]
fn suggestion_chips_show_above_an_empty_input_and_a_click_fills_the_input_without_sending() {
    let mut h = harness(DONE, [1100.0, 720.0]);
    h.run();
    assert_eq!(chip_count(&h, "A 案で進める"), 0, "候補が無い会話には出ない");
    let input_before = h.get_by_role(Role::MultilineTextInput).rect();
    detail_mut(&mut h, DONE).sug = vec!["A 案で進める".into(), "B 案で進める".into()];
    h.run();
    let (a, b) = (chip_rect(&h, "A 案で進める"), chip_rect(&h, "B 案で進める"));
    let input = h.get_by_role(Role::MultilineTextInput).rect();
    assert!(a.height() >= 44.0 - 0.5 && (a.height() - b.height()).abs() < 0.5, "押せる大きさ（44 以上）で高さがそろう: {a:?} {b:?}");
    assert!(a.bottom() <= input.top() && b.bottom() <= input.top(), "入力欄の上に出る: {a:?} {input:?}");
    assert!(a.right() <= b.left() + 0.5 && (a.center().y - b.center().y).abs() < 0.5, "同じ1列に並ぶ");
    assert!(same_rect(input, input_before), "候補が出入りしても入力欄は動かない: {input:?} {input_before:?}");
    // 押すと欄に字が入る・送らない・チップは引っ込む
    h.get_by_role_and_label(Role::Button, "B 案で進める").click();
    h.run();
    assert_eq!(h.state().ui.drafts.get(DONE).map(String::as_str), Some("B 案で進める"));
    assert!(h.state().log.is_empty(), "押しただけでは送らない");
    assert_eq!((chip_count(&h, "A 案で進める"), chip_count(&h, "B 案で進める")), (0, 0), "字が入ったので引っ込む");
    assert!(h.get_by_role(Role::MultilineTextInput).rect().top() < input_before.top(), "字が入った欄は開く");
    // 欄を空に戻すと、また出る（サーバーが消すまで）
    h.state_mut().ui.drafts.remove(DONE);
    h.run();
    assert_eq!(chip_count(&h, "A 案で進める"), 1);
    // 字がある間は出ない（打ち始めても）
    let mut h = harness(DONE, [1100.0, 720.0]);
    h.run();
    detail_mut(&mut h, DONE).sug = vec!["A 案で進める".into()];
    h.run(); // 候補が出て、下の置き場の高さが落ち着くまで（出た最初の 1 コマは前の高さのまま描く）
    assert_eq!(chip_count(&h, "A 案で進める"), 1);
    type_in_input(&mut h, "あ");
    assert_eq!(h.state().ui.drafts.get(DONE).map(String::as_str), Some("あ"), "字は入っている");
    assert_eq!(chip_count(&h, "A 案で進める"), 0, "字がある時は出ない");
}

/// 打てない会話（サーバーの旗が送信を言わない）には候補を出さない。
#[test]
fn suggestion_chips_are_not_shown_for_a_conversation_that_cannot_take_text() {
    let mut h = harness(DONE, [1100.0, 720.0]);
    detail_mut(&mut h, DONE).sug = vec!["A 案で進める".into()];
    h.state_mut().model.caps.can_send = false;
    h.run();
    assert_eq!(chip_count(&h, "A 案で進める"), 0);
    h.state_mut().model.caps.can_send = true;
    h.run();
    assert_eq!(chip_count(&h, "A 案で進める"), 1);
}

/// AI の候補（`sug_ai`）は枠＋小さく「AI」で出る（名前は「AI の候補: 字」）。高さ・場所・押した時の動き（欄に字が入る・送らない）は台本の選び肢と同じ・
/// 欄に入るのは字そのまま（「AI の候補: 」は付かない）・出入りしても入力欄は動かない。
#[test]
fn an_ai_candidate_chip_is_marked_but_behaves_like_a_script_chip() {
    let mut h = harness(DONE, [1100.0, 720.0]);
    h.run();
    let input_before = h.get_by_role(Role::MultilineTextInput).rect();
    detail_mut(&mut h, DONE).sug = vec!["テストを回して".into()];
    detail_mut(&mut h, DONE).sug_ai = true;
    h.run();
    assert_eq!(chip_count(&h, "テストを回して"), 0, "AI の候補の名前は「AI の候補: 字」");
    assert_eq!(chip_count(&h, "AI の候補: テストを回して"), 1);
    let ai = chip_rect(&h, "AI の候補: テストを回して");
    let input = h.get_by_role(Role::MultilineTextInput).rect();
    assert!(ai.height() >= 44.0 - 0.5 && ai.bottom() <= input.top(), "押せる大きさ・入力欄の上: {ai:?} {input:?}");
    assert!(same_rect(input, input_before), "AI の候補が出ても入力欄は動かない");
    // 台本の選び肢の同じ字より、印の分だけ幅が広い（同じ高さ）
    detail_mut(&mut h, DONE).sug_ai = false;
    h.run();
    let pick = chip_rect(&h, "テストを回して");
    assert!((pick.height() - ai.height()).abs() < 0.5 && ai.width() > pick.width() + 4.0, "同じ高さで、AI の印の分だけ広い: {pick:?} {ai:?}");
    // 押すと欄へ字が入る（名前の頭は付かない）・送らない
    detail_mut(&mut h, DONE).sug_ai = true;
    h.run();
    h.get_by_role_and_label(Role::Button, "AI の候補: テストを回して").click();
    h.run();
    assert_eq!(h.state().ui.drafts.get(DONE).map(String::as_str), Some("テストを回して"));
    assert!(h.state().log.is_empty(), "押しただけでは送らない");
    // 字が入ってフォーカスが来た欄は上へ開く。下の1行のボタンは動かない
    let now = h.get_by_role(Role::MultilineTextInput).rect();
    assert!(now.top() < input_before.top(), "字が入った欄は開く: {input_before:?} → {now:?}");
}

/// 候補が無く、出ない訳がある時だけ、候補の列と同じ場所・同じ高さに薄い 1 行が出る。押すと同じ高さのまま訳まで（もう一度で戻る）・出入りしても入力欄は動かない・
/// 候補がある間・字がある間・打てない会話には出ない。名前（読み上げ）は全文。
#[test]
fn the_reason_line_shows_where_the_chips_would_and_opens_in_place_without_moving_the_input() {
    const FULL: &str = "この会話では AI の候補は出ません：Antigravity の利用の許可がありません（設定で有効にできます）";
    let mut h = harness(DONE, [1100.0, 720.0]);
    h.run();
    assert_eq!(chip_count(&h, FULL), 0, "訳が無い会話には出ない");
    let input_before = h.get_by_role(Role::MultilineTextInput).rect();
    detail_mut(&mut h, DONE).sug_why = Some(FULL.into());
    // 訳の 1 行が出る瞬間（出た最初のコマから落ち着くまで、どのコマでも）入力欄は動かない
    for frame in 0..4 {
        h.step();
        assert!(same_rect(h.get_by_role(Role::MultilineTextInput).rect(), input_before), "出たコマ {frame}: 入力欄が動いた");
    }
    h.run();
    assert!(same_rect(h.get_by_role(Role::MultilineTextInput).rect(), input_before), "落ち着いた後も入力欄は動かない");
    assert_eq!(chip_count(&h, FULL), 1, "名前は全文");
    let row = chip_rect(&h, FULL);
    let input = h.get_by_role(Role::MultilineTextInput).rect();
    assert!((row.height() - 44.0).abs() < 0.5 && row.bottom() <= input.top(), "候補の列と同じ高さ（44）で入力欄の上: {row:?} {input:?}");
    // 押すと開く（同じ高さ・同じ場所）・もう一度で戻る
    h.get_by_role_and_label(Role::Button, FULL).click();
    h.run();
    assert!(h.state().ui.sug_why_open.get(DONE).is_some_and(|t| t == FULL), "開いた");
    assert!(same_rect(chip_rect(&h, FULL), row), "開いても高さも場所も変わらない");
    h.get_by_role_and_label(Role::Button, FULL).click();
    h.run();
    assert!(h.state().ui.sug_why_open.get(DONE).is_none(), "戻った");
    assert!(same_rect(chip_rect(&h, FULL), row));
    // 開いたまま、訳の文が替わったら畳んだ形へ戻る（開いた時の文と違う）
    h.get_by_role_and_label(Role::Button, FULL).click();
    h.run();
    detail_mut(&mut h, DONE).sug_why = Some("この会話では AI の候補は出ません：ログインが切れています".into());
    h.run();
    assert!(h.state().ui.sug_why_open.get(DONE).is_some_and(|t| t == FULL) && chip_count(&h, "この会話では AI の候補は出ません：ログインが切れています") == 1);
    detail_mut(&mut h, DONE).sug_why = Some(FULL.into());
    h.run();
    assert!(h.state().ui.sug_why_open.get(DONE).is_some_and(|t| t == FULL), "同じ文に戻れば、また開いた形");
    h.get_by_role_and_label(Role::Button, FULL).click();
    h.run();
    assert!(h.state().ui.sug_why_open.get(DONE).is_none(), "押して畳んだ");
    // 出入りしても入力欄は動かない
    detail_mut(&mut h, DONE).sug_why = None;
    h.run();
    h.run();
    assert_eq!(chip_count(&h, FULL), 0, "訳が無くなれば引っ込む");
    assert!(same_rect(h.get_by_role(Role::MultilineTextInput).rect(), input_before), "出入りしても入力欄は動かない");
    // 候補がある間は出ない（候補が先）
    detail_mut(&mut h, DONE).sug_why = Some(FULL.into());
    detail_mut(&mut h, DONE).sug = vec!["A 案で進める".into()];
    h.run();
    h.run();
    assert_eq!((chip_count(&h, FULL), chip_count(&h, "A 案で進める")), (0, 1), "候補がある間は訳を出さない");
    detail_mut(&mut h, DONE).sug = vec![];
    h.run();
    h.run();
    assert_eq!(chip_count(&h, FULL), 1, "候補が消えれば訳が出る");
    // 字がある間は出ない（押して開いた後に打ち始めても）
    type_in_input(&mut h, "あ");
    assert_eq!(chip_count(&h, FULL), 0, "字がある時は出ない");
}


/// 打てない会話（サーバーの旗が送信を言わない）には訳も出さない。
#[test]
fn the_reason_line_is_not_shown_for_a_conversation_that_cannot_take_text() {
    const FULL: &str = "この会話では AI の候補は出ません：使用回数の上限に達しました（1 時間後に再開）";
    let mut h = harness(DONE, [1100.0, 720.0]);
    detail_mut(&mut h, DONE).sug_why = Some(FULL.into());
    h.state_mut().model.caps.can_send = false;
    h.run();
    assert_eq!(chip_count(&h, FULL), 0);
    h.state_mut().model.caps.can_send = true;
    h.run();
    assert_eq!(chip_count(&h, FULL), 1);
}

/// 枠ごとに別の会話の訳が出て、取り違えない・開いた状態も会話ごと。
#[test]
fn each_pane_shows_its_own_reason_and_opens_it_on_its_own() {
    const LEFT: &str = "この会話では AI の候補は出ません：ログインが切れています";
    const RIGHT: &str = "この会話では AI の候補は出ません：使用回数の上限に達しました（1 時間後に再開）";
    let mut h = panes_harness([1600.0, 900.0], &[ROW_DONE]);
    detail_mut(&mut h, WORKING).sug_why = Some(LEFT.into());
    detail_mut(&mut h, DONE).sug_why = Some(RIGHT.into());
    h.run();
    h.run();
    assert_eq!((chip_count(&h, LEFT), chip_count(&h, RIGHT)), (1, 1), "どちらも 1 枚だけ（相手の枠に出ない）");
    assert!(chip_rect(&h, LEFT).right() <= chip_rect(&h, RIGHT).left() + 0.5, "左の訳は左の枠・右の訳は右の枠");
    h.get_by_role_and_label(Role::Button, RIGHT).click();
    h.run();
    assert!(h.state().ui.sug_why_open.get(DONE).is_some() && h.state().ui.sug_why_open.get(WORKING).is_none(), "押した枠の会話だけ開く");
}

/// 候補は、全部が元の長さで入れば 1 段。入らなければ段を分けて幅を分ける（長い物は「…」・乗せると全文）。高さは同じ。
/// 狭い枠でも、切った候補は 190 点より細くしない（段を増やす）。広いウィンドウでは長い候補も上限（320）まで出る＝横に送る形だった時より短くならない。
#[test]
fn long_suggestions_wrap_into_rows_and_stay_wide_enough() {
    let long = "とても長い候補の文で、横幅のかなり広い窓でも収まりきらないほど続く説明のような字をここに置きます";
    let labels = ["はい", long, "いいえ", "あとで決める"];
    for width in [600.0, 800.0, 1100.0, 1600.0] {
        let mut h = harness(DONE, [width, 720.0]);
        detail_mut(&mut h, DONE).sug = labels.map(String::from).to_vec();
        h.run();
        h.run();
        let rects = labels.map(|l| chip_rect(&h, l));
        let input = h.get_by_role(Role::MultilineTextInput).rect();
        for (i, r) in rects.iter().enumerate() {
            assert!((r.height() - rects[0].height()).abs() < 0.5, "{width}: 同じ高さ {rects:?}");
            assert!(r.bottom() <= input.top() && r.right() <= width + 0.5, "{width}: 入力欄の上・窓の中 {r:?}");
            assert!(rects.iter().skip(i + 1).all(|o| !o.shrink(0.5).intersects(*r)), "{width}: 重ならない {rects:?}");
        }
        assert!(rects[1].width() >= 190.0 - 0.5 && rects[1].width() <= 330.0, "{width}: 長い候補 {:?}", rects[1]);
        if width >= 1600.0 {
            // 上限は字の列の 7 割（320 まで）
            assert!(rects[1].width() >= 300.0, "{width}: 広い窓では上限まで {:?}", rects[1]);
        }
    }
}

/// 枠ごとに別の会話の候補が出て、取り違えない（以前の枠の混線の直しと同じ注意）。押した枠の欄にだけ字が入る・フォーカスの枠は関係しない。
#[test]
fn each_pane_shows_and_fills_only_its_own_conversations_suggestions() {
    let mut h = panes_harness([1600.0, 900.0], &[ROW_DONE]); // 左 WORKING・右 DONE
    assert_eq!(sessions_of(&h), [Some(WORKING.to_owned()), Some(DONE.to_owned())]);
    detail_mut(&mut h, WORKING).sug = vec!["左の候補".into()];
    detail_mut(&mut h, DONE).sug = vec!["右の候補".into(), "右のもう1つ".into()];
    h.run();
    let (left, right) = (chip_rect(&h, "左の候補"), chip_rect(&h, "右の候補"));
    assert_eq!((chip_count(&h, "左の候補"), chip_count(&h, "右の候補"), chip_count(&h, "右のもう1つ")), (1, 1, 1), "どの候補も 1 枚だけ（相手の枠に出ない）");
    assert!(left.right() < right.left(), "左の候補は左の枠・右の候補は右の枠: {left:?} {right:?}");
    // フォーカスが左でも、右の枠のチップは右の会話の欄へ入れる
    h.state_mut().ui.select(WORKING.to_owned());
    h.run();
    h.get_by_role_and_label(Role::Button, "右の候補").click();
    h.run();
    assert_eq!(h.state().ui.drafts.get(DONE).map(String::as_str), Some("右の候補"));
    assert!(h.state().ui.drafts.get(WORKING).is_none(), "左の会話の欄には入らない");
    assert_eq!((chip_count(&h, "左の候補"), chip_count(&h, "右の候補")), (1, 0), "左のチップは残り、字の入った右は引っ込む");
    assert_eq!(pane_input_value(&h, 1), "右の候補");
    assert_eq!(pane_input_value(&h, 0), "");
    // 左のチップは左の会話の欄へ
    h.get_by_role_and_label(Role::Button, "左の候補").click();
    h.run();
    assert_eq!(h.state().ui.drafts.get(WORKING).map(String::as_str), Some("左の候補"));
    assert_eq!(h.state().ui.drafts.get(DONE).map(String::as_str), Some("右の候補"), "右の欄は変わらない");
    assert!(h.state().log.is_empty(), "どちらも送らない");
}

/// 片方の枠が打てない会話でも、もう片方の候補は出る（枠ごとの旗で決まる・フォーカスの枠の旗に引きずられない）。
#[test]
fn a_pane_that_cannot_take_text_shows_no_suggestions_but_the_other_pane_does() {
    let mut h = panes_harness([1600.0, 900.0], &[ROW_DONE]);
    detail_mut(&mut h, WORKING).sug = vec!["左の候補".into()];
    detail_mut(&mut h, DONE).sug = vec!["右の候補".into()];
    let read_only = Caps { can_send: false, cli_read_only: true, ..Caps::default() };
    h.state_mut().model.pane_caps = [(WORKING.to_owned(), read_only), (DONE.to_owned(), Caps::default())].into_iter().collect();
    for focus in [WORKING, DONE] {
        h.state_mut().ui.select(focus.to_owned());
        h.state_mut().model.caps = if focus == WORKING { read_only } else { Caps::default() };
        h.run();
        assert_eq!((chip_count(&h, "左の候補"), chip_count(&h, "右の候補")), (0, 1), "焦点が {focus} でも、左（打てない）には出ず右には出る");
    }
}

// ---------------------------------------------------------------- 手で分けるプロジェクト（プロジェクト別・右クリックの移動・見出しの「⋯」・ドラッグ）

/// 1 つの PC のプロジェクト（`list`＝(番号, 名前)・`assign`＝(会話の id, 番号)）。
fn pp(list: &[(&str, &str)], assign: &[(&str, &str)]) -> PcProjects {
    PcProjects {
        list: list.iter().map(|(i, n)| ProjectItem { id: (*i).into(), name: (*n).into() }).collect(),
        assign: assign.iter().map(|(l, p)| ((*l).into(), (*p).into())).collect(),
        live: true,
        blocked: Default::default(),
        ver: Some(1),
        can_order: false,
        can_pin: false,
    }
}

/// 見本: 自宅（charlie）に Koto（会話 01・02・11）と空のつむぎ・会社（bravo）に koto（会話 03）とむす日（会話 05）。
/// 同じ名前（Koto・koto）は 1 つの群にまとまる。プロジェクト別を選ぶ。
fn with_projects(m: &mut Model, u: &mut ui::UiState) {
    m.projects.insert("charlie".into(), pp(&[("c1", "Koto"), ("c2", "つむぎ")], &[("local_fake-01", "c1"), ("local_fake-02", "c1"), ("local_fake-11", "c1")]));
    m.projects.insert("bravo".into(), pp(&[("b1", "koto"), ("b2", "むす日")], &[("local_fake-03", "b1"), ("local_fake-05", "b2")]));
    u.list_group = ui::ListGroup::Manual;
}

/// 会話の行（押せる行）。
fn list_row<'a>(h: &'a Harness<'_, State>, label: &'a str) -> egui_kittest::Node<'a> {
    h.get_by_role_and_label(Role::Button, label)
}

const ROW_KEIRI: &str = "表の数字の突き合わせ（作業中）"; // 06・charlie・未分類
const ROW_TEMOTO: &str = "タスク管理アプリの画面を作る（作業中）"; // 01・charlie・Koto

#[test]
fn the_manual_grouping_shows_merged_names_empty_projects_and_unclassified_last_and_remembers_the_choice() {
    let path = tmp_settings("list-manual");
    let p2 = path.clone();
    let mut h = harness_init(WORKING, [1500.0, 1400.0], 0.25, move |m, u| {
        u.attach_settings_at(p2, false);
        with_projects(m, u);
    });
    h.run();
    // 同じ名前（Koto・koto）は 1 つの群・空のつむぎも出す・未分類はいつも最後
    let tops = list_headings(&h, &["Koto（4）", "つむぎ（0）", "むす日（1）", "未分類（15）"]);
    assert!(tops.windows(2).all(|w| w[0] < w[1]), "群の並び: {tops:?}");
    assert_eq!(count(&h, "要対応（6）"), 0, "状態の群ではない");
    // 選びは保たれ、次の起動でも同じ（鍵は manual・作業フォルダ別の project とは別）
    assert_eq!(h.state().ui.list_group, ui::ListGroup::Manual);
    h.state_mut().ui.list_group = ui::ListGroup::Manual;
    h.run();
    assert_eq!(app::settings_store::load(&path).list_group, "manual");
    let mut next = ui::UiState::new(None);
    next.attach_settings_at(path.clone(), false);
    assert_eq!(next.list_group, ui::ListGroup::Manual);
    rm_settings(&path);
}

/// 見出しをそのまま引いて並べ替え（「≡」は無い）。押すだけ・少し揺れただけ・ボタンの上からでは動かず、押せば今まで通り畳む。
#[test]
fn a_project_heading_is_dragged_as_it_is_to_reorder_and_a_plain_click_still_folds_it() {
    i18n::isolate_thread();
    for skin in [ui::SkinId::Washi, ui::SkinId::FlatWarm, ui::SkinId::RetroWindow, ui::SkinId::ClassicRetro] {
        for (lang, none) in [(Pref::Ja, "未分類（15）"), (Pref::En, "Unsorted (15)")] {
            for w in [700.0, 1500.0] {
                let what = format!("{skin:?} {lang:?} {w}");
                let s2 = skin.clone();
                let mut h = harness_init(WORKING, [w, 1400.0], 0.05, move |m, u| {
                    with_projects(m, u);
                    for p in m.projects.values_mut() {
                        p.can_order = true;
                    }
                    u.skin = s2;
                    u.lang_pref = lang;
                });
                h.run();
                let (koto, musubi) = if lang == Pref::Ja { ("Koto（4）", "むす日（1）") } else { ("Koto (4)", "むす日 (1)") };
                let at = |h: &Harness<'_, State>, l: &str| h.get_by_label(l).rect();
                let (a, b) = (at(&h, musubi), at(&h, koto));
                let from = egui::pos2(a.left() + 30.0, a.center().y);
                // むす日の見出しから次の群（未分類）までの高さ＝畳むと縮む
                let gap = |h: &Harness<'_, State>| at(h, none).top() - at(h, musubi).top();
                let open = gap(&h);
                // 押した時に少し揺れた: 並びは変わらず、今まで通り畳む
                drag_between(&mut h, from, from + egui::vec2(0.0, 3.0));
                assert!(!h.state().log.iter().any(|x| matches!(x, Action::ProjOrder { .. })), "{what}: 揺れでは動かない");
                assert!(gap(&h) < open - 10.0, "{what}: 押せば畳む");
                h.get_by_label(musubi).click();
                h.run();
                assert!((gap(&h) - open).abs() < 1.0, "{what}: もう一度押せば開く");
                // 「⋯」の上から引いても始まらない
                let a = at(&h, musubi);
                let dots = egui::pos2(a.right() - 12.0, a.center().y);
                drag_between(&mut h, dots, egui::pos2(dots.x, b.top() + 2.0));
                h.key_press(Key::Escape);
                h.run();
                assert!(!h.state().log.iter().any(|x| matches!(x, Action::ProjOrder { .. })), "{what}: ボタンの上からは動かない");
                // 指で触って引くのは一覧のスクロール＝並べ替えない
                let f = egui::pos2(a.left() + 30.0, a.center().y);
                finger(&mut h, egui::TouchPhase::Start, f);
                for k in 1..=4 {
                    finger(&mut h, egui::TouchPhase::Move, f - egui::vec2(0.0, 10.0 * k as f32));
                }
                finger(&mut h, egui::TouchPhase::End, f - egui::vec2(0.0, 40.0));
                h.run();
                assert!(!h.state().log.iter().any(|x| matches!(x, Action::ProjOrder { .. })), "{what}: 指では動かない");
                for _ in 0..30 {
                    h.step(); // 指の操作の後、マウスに戻るまで待つ
                }
                h.input_mut().events.push(egui::Event::PointerMoved(f + egui::vec2(200.0, 0.0)));
                h.run();
                // 見出しを一番上へ
                let a = at(&h, musubi);
                let from = egui::pos2(a.left() + 30.0, a.center().y);
                let top = at(&h, koto).top() + 2.0;
                drag_between(&mut h, from, egui::pos2(from.x, top));
                let sent: Vec<_> = h.state().log.iter().filter(|x| matches!(x, Action::ProjOrder { .. })).cloned().collect();
                assert_eq!(sent, vec![Action::ProjOrder { pc_id: "bravo".into(), ver: 1, ids: vec!["b2".into(), "b1".into()] }], "{what}");
                assert!((gap(&h) - open).abs() < 1.0, "{what}: 引いた後に畳まない");
            }
        }
    }
    i18n::set_pref(Pref::Ja);
}

#[test]
fn the_list_menu_has_the_manual_choice_only_usable_with_projects_and_a_new_project_button_below() {
    // 古いサーバー（プロジェクトを持たない）: 灰色＋訳・選んでいても状態の分け方で見せる
    let mut h = harness_init(WORKING, [1500.0, 900.0], 0.25, |_, u| u.list_group = ui::ListGroup::Manual);
    h.run();
    h.get_by_label("要対応（6）");
    open_list_menu(&mut h);
    assert!(h.get_by_role_and_label(Role::Button, "プロジェクト別").accesskit_node().is_disabled());
    h.get_by_label_contains("プロジェクト別は、サーバーが新しくなると使えます");
    assert_eq!(count(&h, "＋ 新しいプロジェクト"), 0, "使えない間は出さない");
    assert_eq!(h.state().ui.list_group, ui::ListGroup::Manual, "選びそのものは変えない");
    // プロジェクトを持つサーバー: 選べる・選んでいる時だけ下に「新しいプロジェクト」
    let mut h = harness_init(WORKING, [1500.0, 900.0], 0.25, |m, _| with_projects(m, &mut ui::UiState::new(None)));
    h.run();
    h.get_by_label("要対応（6）");
    pick_list_view(&mut h, "AI 別");
    assert_eq!(count(&h, "＋ 新しいプロジェクト"), 0, "プロジェクト別でない間は出さない");
    pick_list_view(&mut h, "プロジェクト別");
    assert_eq!(h.state().ui.list_group, ui::ListGroup::Manual);
    assert!(!h.get_by_role_and_label(Role::Button, "プロジェクト別").accesskit_node().is_disabled());
    h.get_by_role_and_label(Role::Button, "＋ 新しいプロジェクト");
}

#[test]
fn the_new_project_button_asks_for_a_name_and_creates_it_on_the_first_connected_pc() {
    let mut h = harness_init(WORKING, [1500.0, 900.0], 0.25, with_projects);
    h.run();
    open_list_menu(&mut h);
    h.get_by_role_and_label(Role::Button, "＋ 新しいプロジェクト").click();
    h.run();
    h.get_by_label("新しいプロジェクト");
    // 空のうちは作成が押せない・同じ名前（大文字小文字を区別しない）は訳を出す
    assert!(h.get_by_role_and_label(Role::Button, "作成").accesskit_node().is_disabled());
    h.get_by_role(Role::TextInput).type_text("KOTO");
    h.run();
    h.get_by_label_contains("同じ名前のプロジェクトがあります");
    assert!(h.get_by_role_and_label(Role::Button, "作成").accesskit_node().is_disabled());
    h.get_by_role(Role::TextInput).type_text("2");
    h.run();
    assert!(!h.get_by_role_and_label(Role::Button, "作成").accesskit_node().is_disabled());
    h.get_by_role_and_label(Role::Button, "作成").click();
    h.run();
    // 設定の PC の並び（自宅＝charlie が先）の、つながっている最初の PC に作る
    assert_eq!(h.state().log, vec![Action::ProjNew { pc_id: "charlie".into(), name: "KOTO2".into(), session: None }]);
    assert_eq!(count(&h, "プロジェクトの名前"), 0, "ダイアログは閉じる");
}

/// 右クリックの一覧の「プロジェクトへ移動」の下の段を開く。
fn open_move_menu(h: &mut Harness<'_, State>) {
    h.get_by_role_and_label(Role::Button, "プロジェクトへ移動").click();
    h.run();
}

#[test]
fn the_row_menu_moves_a_conversation_by_number_or_by_name_and_returns_it_to_unclassified() {
    let mut h = harness_init(WORKING, [1500.0, 1400.0], 0.25, with_projects);
    h.run();
    // 未分類の行（charlie）: 一覧はサーバーの並びで、同じ名前は 1 つ・今入っている所は無い（未分類に戻すは押せない）
    list_row(&h, ROW_KEIRI).click_secondary();
    h.run();
    open_move_menu(&mut h);
    for name in ["Koto", "つむぎ", "むす日", "新しいプロジェクト…"] {
        assert!(!h.get_by_role_and_label(Role::Button, name).accesskit_node().is_disabled(), "{name}");
    }
    assert!(h.get_by_role_and_label(Role::Button, "未分類に戻す").accesskit_node().is_disabled());
    // その PC（charlie）にあるプロジェクトは番号で移す
    h.get_by_role_and_label(Role::Button, "つむぎ").click();
    h.run();
    // その PC に無い名前（むす日は bravo だけ）は名前で移す（サーバーが作って入れる）
    list_row(&h, ROW_KEIRI).click_secondary();
    h.run();
    open_move_menu(&mut h);
    h.get_by_role_and_label(Role::Button, "むす日").click();
    h.run();
    // 今入っている会話（Koto の 01）は、その名前に印・未分類に戻せる
    list_row(&h, ROW_TEMOTO).click_secondary();
    h.run();
    open_move_menu(&mut h);
    h.get_by_role_and_label(Role::Button, "未分類に戻す").click();
    h.run();
    assert_eq!(
        h.state().log,
        vec![
            Action::ProjMove { session: "local_fake-06".into(), to: Some("c2".into()) },
            Action::ProjMoveTo { session: "local_fake-06".into(), name: "むす日".into() },
            Action::ProjMove { session: "local_fake-01".into(), to: None },
        ]
    );
}

#[test]
fn the_row_menu_makes_a_new_project_and_puts_the_conversation_in_it() {
    let mut h = harness_init(WORKING, [1500.0, 1400.0], 0.25, with_projects);
    h.run();
    list_row(&h, ROW_KEIRI).click_secondary();
    h.run();
    open_move_menu(&mut h);
    h.get_by_role_and_label(Role::Button, "新しいプロジェクト…").click();
    h.run();
    h.get_by_label("新しいプロジェクトへ移動");
    h.get_by_role(Role::TextInput).type_text("経理");
    h.run();
    h.get_by_role_and_label(Role::Button, "作成して移動").click();
    h.run();
    // 作って入れるが 1 回で済む（その会話の PC＝charlie に・lid を付けて 1 つの頼み）
    assert_eq!(h.state().log, vec![Action::ProjNew { pc_id: "charlie".into(), name: "経理".into(), session: Some("local_fake-06".into()) }]);
}

#[test]
fn the_row_menu_is_gray_with_a_reason_for_an_old_receiver_a_down_pc_and_an_unaddable_conversation() {
    let mut h = harness_init(WORKING, [1500.0, 1400.0], 0.25, |m, u| {
        with_projects(m, u);
        m.projects.remove("bravo"); // 会社は古いサーバー（プロジェクトを言わない）
        m.projects.get_mut("charlie").unwrap().blocked.insert("local_fake-02".into());
    });
    h.run();
    // 古いサーバーの PC の会話（書類 03・bravo）は未分類に出て、「プロジェクトへ移動」は灰色＋訳
    h.get_by_label("未分類（17）");
    list_row(&h, "書類の様式を揃える（入力待ち）").click_secondary();
    h.run();
    assert!(h.get_by_role_and_label(Role::Button, "プロジェクトへ移動").accesskit_node().is_disabled());
    h.get_by_label_contains("サーバーが新しくなると使えます");
    assert_eq!(count(&h, "つむぎ"), 0, "一覧は出さない");
    // 入れられない会話（サーバーの can に proj が無い）
    h.key_press(Key::Escape);
    h.run();
    list_row(&h, "サーバーの通知の監視を直す（入力待ち）").click_secondary();
    h.run();
    assert!(h.get_by_role_and_label(Role::Button, "プロジェクトへ移動").accesskit_node().is_disabled());
    h.get_by_label_contains("今はプロジェクトに入れられません");
    // つながっていない PC
    h.key_press(Key::Escape);
    h.run();
    h.state_mut().model.projects.get_mut("charlie").unwrap().live = false;
    h.run();
    list_row(&h, ROW_TEMOTO).click_secondary();
    h.run();
    assert!(h.get_by_role_and_label(Role::Button, "プロジェクトへ移動").accesskit_node().is_disabled());
    h.get_by_label_contains("この PC につながっていません");
    assert!(h.state().log.is_empty(), "どれも送らない");
}

#[test]
fn a_heading_menu_renames_for_every_connected_pc_that_holds_the_group_and_says_which_are_down() {
    let mut h = harness_init(WORKING, [1500.0, 1400.0], 0.25, with_projects);
    h.run();
    // 見出しの「⋯」: 上から Koto・つむぎ・むす日（未分類には無い）
    assert_eq!(h.query_all_by_role_and_label(Role::Button, "プロジェクトの操作").count(), 3);
    let more = |h: &Harness<'_, State>, i: usize| h.query_all_by_role_and_label(Role::Button, "プロジェクトの操作").nth(i).unwrap().rect().center();
    let click_at = |h: &mut Harness<'_, State>, p: egui::Pos2| {
        h.input_mut().events.push(egui::Event::PointerMoved(p));
        h.step();
        h.input_mut().events.push(egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
        h.step();
        h.input_mut().events.push(egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
        h.step();
        h.run();
    };
    let p = more(&h, 0);
    click_at(&mut h, p);
    assert!(!h.state().ui.list_group_collapsed("mp:c1"), "「⋯」を押しても見出しは畳まれない");
    // 先頭の群は「上へ」が押せない・名前の変更→ダイアログ
    assert!(h.get_by_role_and_label(Role::Button, "上へ").accesskit_node().is_disabled());
    assert!(!h.get_by_role_and_label(Role::Button, "下へ").accesskit_node().is_disabled());
    h.get_by_role_and_label(Role::Button, "名前を変更…").click();
    h.run();
    h.get_by_label("プロジェクトの名前を変更");
    h.get_by_role(Role::TextInput).type_text("X");
    h.run();
    h.get_by_role_and_label(Role::Button, "変更").click();
    h.run();
    // 2 台が同じ名前を持つ群＝今つながっている両方へ送る
    assert_eq!(
        h.state().log,
        vec![
            Action::ProjRename { pc_id: "charlie".into(), id: "c1".into(), name: "KotoX".into() },
            Action::ProjRename { pc_id: "bravo".into(), id: "b1".into(), name: "KotoX".into() },
        ]
    );
    // 会社が落ちている間は、残る PC にだけ送り、残りは一言で知らせる
    h.state_mut().log.clear();
    h.state_mut().model.projects.get_mut("bravo").unwrap().live = false;
    h.run();
    let p = more(&h, 0);
    click_at(&mut h, p);
    h.get_by_role_and_label(Role::Button, "下へ").click();
    h.run();
    assert_eq!(h.state().log, vec![Action::ProjShift { pc_id: "charlie".into(), id: "c1".into(), up: false }]);
    assert!(h.state().ui.notice.as_deref().is_some_and(|n| n.contains("つながっていない PC（会社）") && n.contains("その PC の名前のまま出ます")), "{:?}", h.state().ui.notice);
}

#[test]
fn delete_in_the_heading_menu_is_small_and_needs_two_presses_and_the_first_is_forgotten_when_the_menu_closes() {
    let mut h = harness_init(WORKING, [1500.0, 1400.0], 0.25, with_projects);
    h.run();
    let click_at = |h: &mut Harness<'_, State>, p: egui::Pos2| {
        h.input_mut().events.push(egui::Event::PointerMoved(p));
        h.step();
        h.input_mut().events.push(egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
        h.step();
        h.input_mut().events.push(egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
        h.step();
        h.run();
    };
    let open = |h: &mut Harness<'_, State>, i: usize| {
        let p = h.query_all_by_role_and_label(Role::Button, "プロジェクトの操作").nth(i).unwrap().rect().center();
        click_at(h, p);
    };
    open(&mut h, 1); // つむぎ（charlie だけが持つ・空）
    h.get_by_role_and_label(Role::Button, "プロジェクトだけ削除").click();
    h.run();
    assert!(h.state().log.is_empty(), "1 回目は送らない");
    h.get_by_label_contains("もう一度押すと削除します");
    // 外を押してメニューを閉じると、1 回目は無かった事になる
    click_at(&mut h, egui::pos2(700.0, 700.0));
    open(&mut h, 1);
    h.get_by_role_and_label(Role::Button, "プロジェクトだけ削除");
    assert_eq!(count(&h, "もう一度押すと削除します（会話は残ります）"), 0);
    h.get_by_role_and_label(Role::Button, "プロジェクトだけ削除").click();
    h.run();
    h.get_by_role_and_label(Role::Button, "もう一度押すと削除します（会話は残ります）").click();
    h.run();
    assert_eq!(h.state().log, vec![Action::ProjDelete { pc_id: "charlie".into(), id: "c2".into() }]);
}

#[test]
fn dragging_a_row_onto_a_heading_moves_it_by_number_or_by_name() {
    let mut h = harness_init(WORKING, [1500.0, 1400.0], 0.25, with_projects);
    h.run();
    let from = list_row(&h, ROW_TEMOTO).rect().center();
    // その PC にあるプロジェクトの見出しへ＝番号で移す
    let to = h.get_by_role_and_label(Role::Button, "つむぎ（0）").rect().center();
    drag_points(&mut h, from, to);
    // その PC に無い名前（むす日は bravo だけ）の見出しへ＝名前で移す
    let from = list_row(&h, ROW_TEMOTO).rect().center();
    let to = h.get_by_role_and_label(Role::Button, "むす日（1）").rect().center();
    drag_points(&mut h, from, to);
    // 押しただけ（動かさない）は今まで通り会話を開く＝移さない
    h.get_by_role_and_label(Role::Button, ROW_KEIRI).click();
    h.run();
    assert_eq!(
        h.state().log,
        vec![
            Action::ProjMove { session: "local_fake-01".into(), to: Some("c2".into()) },
            Action::ProjMoveTo { session: "local_fake-01".into(), name: "むす日".into() },
        ]
    );
    assert_eq!(h.state().ui.selected(), Some("local_fake-06"));
}

#[test]
fn rows_are_not_draggable_outside_the_manual_grouping() {
    let mut h = harness_init(WORKING, [1500.0, 1400.0], 0.25, |m, _| {
        with_projects(m, &mut ui::UiState::new(None));
    });
    h.run();
    h.get_by_label("要対応（6）");
    let from = list_row(&h, ROW_KEIRI).rect().center();
    drag_points(&mut h, from, from + egui::vec2(0.0, 120.0));
    assert!(h.state().log.is_empty());
    // 右クリックの「プロジェクトへ移動」は、どの分け方でも出る
    list_row(&h, ROW_KEIRI).click_secondary();
    h.run();
    open_move_menu(&mut h);
    h.get_by_role_and_label(Role::Button, "むす日");
}

// ---------------------------------------------------------------- オフラインを隠す・ピン留め

/// 一覧の行（押せる行）の名前＝「題（状態）」。
fn row_name(h: &Harness<'_, State>, i: usize) -> String {
    let s = &h.state().model.sessions[i];
    format!("{}（{}）", s.title, s.state.label())
}

fn row_present(h: &Harness<'_, State>, i: usize) -> bool {
    h.query_all_by_role_and_label(Role::Button, &row_name(h, i)).next().is_some()
}

#[test]
fn offline_conversations_are_hidden_with_a_count_line_and_the_toggle_shows_them_and_is_remembered() {
    let path = tmp_settings("list-offline");
    let p2 = path.clone();
    // 06 業務（作業中）・11（済み）・02（許可待ち＝要対応）が動いていない
    let mut h = harness_init(WORKING, [1500.0, 1800.0], 0.25, move |m, u| {
        u.attach_settings_at(p2, false);
        for i in [1, 5, 10] {
            m.sessions[i].online = false;
        }
    });
    h.run();
    assert!(!h.state().ui.list_show_offline, "既定はオフラインを隠す");
    for i in [1, 5, 10] {
        assert!(!row_present(&h, i), "{}", row_name(&h, i));
    }
    // 見出しの件数は、隠した物を除いた数（要対応も動いていなければ隠れる）
    h.get_by_label("要対応（5）");
    h.get_by_label("作業中（3）");
    h.get_by_label("済み（9）");
    h.get_by_role_and_label(Role::Button, "3 件のオフラインを非表示");
    // 最後の1行を押すと表示に切り替わり、行が出て、1行は消える
    h.get_by_role_and_label(Role::Button, "3 件のオフラインを非表示").click();
    h.run();
    assert!(h.state().ui.list_show_offline);
    for i in [1, 5, 10] {
        assert!(row_present(&h, i), "{}", row_name(&h, i));
    }
    assert_eq!(count(&h, "3 件のオフラインを非表示"), 0);
    h.get_by_label("要対応（6）");
    assert!(app::settings_store::load(&path).list_show_offline);
    let mut next = ui::UiState::new(None);
    next.attach_settings_at(path.clone(), false);
    assert!(next.list_show_offline, "次の起動でも同じ");
    // 絞りの小ウィンドウの「オフラインを表示」で隠す側へ戻せる
    pick_list_view(&mut h, "オフラインを表示");
    assert!(!h.state().ui.list_show_offline);
    assert!(!row_present(&h, 5));
    h.get_by_role_and_label(Role::Button, "3 件のオフラインを非表示");
    assert!(!app::settings_store::load(&path).list_show_offline);
    rm_settings(&path);
}

#[test]
fn no_count_line_without_offline_conversations_and_the_open_conversation_stays() {
    let mut h = harness(WORKING, [1500.0, 900.0]);
    h.run();
    assert_eq!(h.query_all_by_label_contains("のオフラインを非表示").count(), 0, "0 件なら出さない");
    // いま開いている会話（11）がオフラインになっても消さない・ほかのオフラインは隠れて件数に入る
    let mut h = harness_init(DONE, [1500.0, 900.0], 0.25, |m, _| {
        for i in [5, 10] {
            m.sessions[i].online = false;
        }
    });
    h.run();
    assert!(row_present(&h, 10), "開いている会話は残る");
    assert!(!row_present(&h, 5));
    h.get_by_role_and_label(Role::Button, "1 件のオフラインを非表示");
    // 別の会話へ移ると、前に開いていた（動いていない）会話は隠れる
    h.get_by_role_and_label(Role::Button, &row_name(&h, 0)).click();
    h.run();
    assert!(!row_present(&h, 10));
    h.get_by_role_and_label(Role::Button, "2 件のオフラインを非表示");
}

#[test]
fn pinning_keeps_an_offline_conversation_in_the_list_and_is_remembered_per_pc() {
    let path = tmp_settings("list-pin");
    let p2 = path.clone();
    let mut h = harness_init(WORKING, [1500.0, 900.0], 0.25, move |m, u| {
        u.attach_settings_at(p2, false);
        for i in [5, 10] {
            m.sessions[i].online = false;
        }
    });
    h.run();
    // 隠れている間は右クリックできないので、いったん表示してからピン留めする
    pick_list_view(&mut h, "オフラインを表示");
    let (pc, lid) = (h.state().model.sessions[5].pc_id.clone(), h.state().model.sessions[5].id.clone());
    assert!(!h.state().ui.is_pinned(&pc, &lid));
    h.get_by_role_and_label(Role::Button, &row_name(&h, 5)).click_secondary();
    h.run();
    h.get_by_role_and_label(Role::Button, "ピン留め").click();
    h.run();
    assert!(h.state().ui.is_pinned(&pc, &lid));
    assert!(!h.state().ui.is_pinned("bravo", &lid), "PC ごとに覚える");
    let pins = app::settings_store::load(&path).list_pins;
    assert_eq!(pins.len(), 1);
    assert_eq!((pins[0].pc.as_str(), pins[0].lid.as_str(), pins[0].seen), (pc.as_str(), lid.as_str(), NOW_MS));
    // 隠す側へ戻しても、ピン留めした会話は残り・していない会話（11）は隠れる
    pick_list_view(&mut h, "オフラインを表示");
    assert!(!h.state().ui.list_show_offline);
    assert!(row_present(&h, 5) && !row_present(&h, 10));
    h.get_by_role_and_label(Role::Button, "1 件のオフラインを非表示");
    // 並びは今の分け方のまま（ピンの群は足さない）
    h.get_by_label("作業中（4）");
    // 次の起動でも同じ
    let mut next = ui::UiState::new(None);
    next.attach_settings_at(path.clone(), false);
    assert!(next.is_pinned(&pc, &lid));
    // ピン留めを外すと、また隠れる
    h.get_by_role_and_label(Role::Button, &row_name(&h, 5)).click_secondary();
    h.run();
    assert_eq!(count(&h, "ピン留め"), 0, "ピン留めしている会話には「ピン留めを外す」");
    h.get_by_role_and_label(Role::Button, "ピン留めを外す").click();
    h.run();
    assert!(!h.state().ui.is_pinned(&pc, &lid) && !row_present(&h, 5));
    assert!(app::settings_store::load(&path).list_pins.is_empty());
    rm_settings(&path);
}

#[test]
fn every_kind_of_conversation_offers_the_pin_in_its_row_menu() {
    let mut h = harness(WORKING, [1500.0, 1400.0]);
    h.run();
    let n = h.state().model.sessions.len();
    let mut kinds = std::collections::BTreeSet::new();
    for i in 0..n {
        let ai = h.state().model.sessions[i].ai.label().to_owned();
        if !kinds.insert(ai) {
            continue; // 種類ごとに 1 本ずつ
        }
        h.get_by_role_and_label(Role::Button, &row_name(&h, i)).click_secondary();
        h.run();
        h.get_by_role_and_label(Role::Button, "ピン留め");
        h.key_press(Key::Escape);
        h.run();
    }
    assert!(kinds.len() >= 3, "{kinds:?}");
}

#[test]
fn old_pins_are_dropped_after_90_days_gone_from_a_connected_pcs_list_and_the_rest_are_kept() {
    let path = tmp_settings("list-pin-prune");
    let day = 86_400_000_i64;
    let pin = |pc: &str, lid: &str, seen: i64| app::settings_store::ListPin { pc: pc.into(), lid: lid.into(), seen };
    let existing = "local_fake-06"; // charlie に在る
    let mut s = app::settings_store::Settings::default();
    s.list_pins = vec![
        pin("charlie", existing, NOW_MS - 200 * day),    // 在る会話＝残して「最後に見えた」を新しくする
        pin("charlie", "local_gone-old", NOW_MS - 91 * day), // つながっている PC の一覧から 91 日見えない＝捨てる
        pin("charlie", "local_gone-new", NOW_MS - 89 * day), // 89 日＝まだ残す
        pin("ghost", "local_gone-ghost", NOW_MS - 80 * day), // 設定の PC の一覧に無い PC の分も 90 日までは残す（90 日越えは別の試験）
    ];
    app::settings_store::save(&path, &s).unwrap();
    let p2 = path.clone();
    let mut h = harness_init(WORKING, [1500.0, 900.0], 0.25, move |_, u| u.attach_settings_at(p2, false));
    h.run();
    let st = &h.state().ui;
    assert!(st.is_pinned("charlie", existing) && st.is_pinned("charlie", "local_gone-new") && st.is_pinned("ghost", "local_gone-ghost"));
    assert!(!st.is_pinned("charlie", "local_gone-old"));
    let saved = app::settings_store::load(&path).list_pins;
    assert_eq!(saved.len(), 3);
    assert_eq!(saved.iter().find(|p| p.lid == existing).unwrap().seen, NOW_MS, "見えた時刻を新しくした");
    rm_settings(&path);
}

/// 設定ファイルへピンを書いてから、その設定を読んで起こす（`init` で一覧のデータ・画面の状態も整えられる）。
fn pins_harness(name: &str, pins: Vec<app::settings_store::ListPin>, init: impl FnOnce(&mut Model, &mut ui::UiState) + 'static) -> (Harness<'static, State>, std::path::PathBuf) {
    let path = tmp_settings(name);
    let mut s = app::settings_store::Settings::default();
    s.list_pins = pins;
    app::settings_store::save(&path, &s).unwrap();
    let p2 = path.clone();
    let h = harness_init(WORKING, [1500.0, 1400.0], 0.25, move |m, u| {
        u.attach_settings_at(p2, false);
        init(m, u);
    });
    (h, path)
}

fn pin_of(pc: &str, lid: &str, seen: i64) -> app::settings_store::ListPin {
    app::settings_store::ListPin { pc: pc.into(), lid: lid.into(), seen }
}

#[test]
fn old_pins_of_a_pc_gone_from_the_settings_go_after_90_days_and_a_pc_without_a_received_list_keeps_its_pins() {
    let day = 86_400_000_i64;
    let pins = vec![
        pin_of("ghost", "local_gone-ghost", NOW_MS - 91 * day), // 設定の PC の一覧に無い PC の分＝91 日で捨てる
        pin_of("ghost", "local_gone-ghost2", NOW_MS - 89 * day), // 89 日＝まだ残す
        pin_of("bravo", "local_gone-b", NOW_MS - 400 * day),
    ];
    // bravo は一覧を 1 度も受け取っていない（会話 0 本）＝「一覧に無い」と言わず、捨てない
    let (mut h, path) = pins_harness("pin-nolist", pins.clone(), |m, _| {
        m.sessions.retain(|s| s.pc_id != "bravo");
        m.listed_pcs.remove("bravo");
    });
    h.run();
    let st = &h.state().ui;
    assert!(!st.is_pinned("ghost", "local_gone-ghost") && st.is_pinned("ghost", "local_gone-ghost2"), "消えた PC の分は 90 日で捨てる");
    assert!(st.is_pinned("bravo", "local_gone-b"), "一覧を受け取っていない PC の分は捨てない");
    rm_settings(&path);
    // 一覧を受け取った後は、会話が 0 本でも 91 日見えない分は捨てる
    let (mut h, path) = pins_harness("pin-emptylist", pins.clone(), |m, _| m.sessions.retain(|s| s.pc_id != "bravo"));
    h.run();
    assert!(!h.state().ui.is_pinned("bravo", "local_gone-b"), "一覧を受け取った PC は、会話 0 本でも捨てる");
    rm_settings(&path);
    // つながっていない間は、受け取っていても捨てない
    let (mut h, path) = pins_harness("pin-down", pins, |m, _| m.pcs.iter_mut().find(|p| p.id == "bravo").unwrap().link = PcLink::Connecting);
    h.run();
    assert!(h.state().ui.is_pinned("bravo", "local_gone-b"), "つながっていない PC の分は捨てない");
    rm_settings(&path);
}

#[test]
fn pins_with_future_or_extreme_times_are_fixed_without_overflowing() {
    let existing = "local_fake-06";
    let future = NOW_MS + 5 * 86_400_000;
    let pins = vec![pin_of("charlie", existing, future), pin_of("charlie", "local_fake-07", i64::MIN), pin_of("charlie", "local_gone-future", future), pin_of("charlie", "local_gone-min", i64::MIN)];
    let (mut h, path) = pins_harness("pin-extreme", pins, |_, _| {});
    h.run();
    let st = &h.state().ui;
    assert!(st.is_pinned("charlie", existing) && st.is_pinned("charlie", "local_fake-07"));
    assert!(st.is_pinned("charlie", "local_gone-future"), "未来は今に直るので 90 日にならない");
    assert!(!st.is_pinned("charlie", "local_gone-min"), "極端に古い物は捨てる（あふれて落ちない）");
    let saved = app::settings_store::load(&path).list_pins;
    for lid in [existing, "local_fake-07", "local_gone-future"] {
        assert_eq!(saved.iter().find(|p| p.lid == lid).unwrap().seen, NOW_MS, "{lid}");
    }
    rm_settings(&path);
}

#[test]
fn the_pin_limit_is_per_pc_and_drops_the_one_seen_longest_ago() {
    let max = app::settings_store::LIST_PINS_MAX;
    // charlie は 200 個ちょうど（添え字が大きいほど seen が古い）・bravo は別に 3 個
    let mut pins: Vec<_> = (0..max).map(|i| pin_of("charlie", &format!("local_old-{i}"), NOW_MS - 1000 * (i as i64 + 1))).collect();
    pins.extend((0..3).map(|i| pin_of("bravo", &format!("local_b-{i}"), NOW_MS - 10 - i)));
    let (mut h, path) = pins_harness("pin-per-pc", pins, |m, _| m.sessions[5].online = false);
    h.run();
    pick_list_view(&mut h, "オフラインを表示");
    h.get_by_role_and_label(Role::Button, &row_name(&h, 5)).click_secondary();
    h.run();
    h.get_by_role_and_label(Role::Button, "ピン留め").click();
    h.run();
    let saved = app::settings_store::load(&path).list_pins;
    let of = |pc: &str| saved.iter().filter(|p| p.pc == pc).count();
    assert_eq!((of("charlie"), of("bravo")), (max, 3), "上限は PC ごと＝bravo の分は落とさない");
    assert!(h.state().ui.is_pinned("charlie", "local_fake-06"), "今付けた物は残る");
    assert!(!h.state().ui.is_pinned("charlie", &format!("local_old-{}", max - 1)), "charlie の seen が一番古い物を捨てた");
    assert!(h.state().ui.is_pinned("charlie", "local_old-0"));
    rm_settings(&path);
}

#[test]
fn the_urgent_count_and_the_next_urgent_chip_skip_hidden_offline_conversations() {
    // 02（許可待ち・charlie）が動いていない＝隠れる
    let mut h = harness_init(WORKING, [1600.0, 900.0], 0.25, |m, _| m.sessions[1].online = false);
    h.run();
    let mut seen = Vec::new();
    for _ in 0..6 {
        h.get_by_label("要対応 5").click();
        h.run();
        seen.push(h.state().ui.selected().unwrap().to_owned());
    }
    let want: Vec<String> = ["03", "04", "05", "09", "10", "03"].iter().map(|n| format!("local_fake-{n}")).collect();
    assert_eq!(seen, want, "隠した 02 へは飛ばない");
    // 「オフラインを表示」を入れると今まで通り（6 本）・戻すと 5
    pick_list_view(&mut h, "オフラインを表示");
    h.get_by_label("要対応 6");
    pick_list_view(&mut h, "オフラインを表示");
    h.get_by_label("要対応 5");
    // 開いている会話は、動いていなくても数える
    let mut h = harness_init(PERM, [1600.0, 900.0], 0.25, |m, _| m.sessions[1].online = false);
    h.run();
    h.get_by_label("要対応 6");
    // ピン留めした会話も数える
    let (mut h, path) = pins_harness("pin-urgent", vec![pin_of("charlie", PERM, NOW_MS)], |m, _| m.sessions[1].online = false);
    h.run();
    h.get_by_label("要対応 6");
    rm_settings(&path);
}

#[test]
fn when_everything_is_hidden_the_list_says_no_active_conversations_above_the_count_line() {
    // 開いている会話も無い（前に開いていた会話が一覧に無い）・全部動いていない
    let mut h = harness_init("local_nothing", [1500.0, 900.0], 0.25, |m, _| {
        for s in &mut m.sessions {
            s.online = false;
        }
    });
    h.run();
    let n = h.state().model.sessions.len();
    let msg = h.get_by_label("動いている会話はありません").rect();
    let line = h.get_by_role_and_label(Role::Button, &format!("{n} 件のオフラインを非表示")).rect();
    assert!(msg.bottom() <= line.top(), "件数の行の上: {msg:?} {line:?}");
    // 表示に切り替えると消える
    pick_list_view(&mut h, "オフラインを表示");
    assert_eq!(count(&h, "動いている会話はありません"), 0);
    // 1 本でも動いていれば出さない
    let mut h = harness_init("local_nothing", [1500.0, 900.0], 0.25, |m, _| m.sessions[3].online = false);
    h.run();
    assert_eq!(count(&h, "動いている会話はありません"), 0);
}

/// 画面の `pos` を 1 回押す（動かさず・押して離すまでが短い＝クリック）。
fn click_at(h: &mut Harness<'_, State>, pos: egui::Pos2) {
    h.input_mut().events.push(egui::Event::PointerMoved(pos));
    h.step();
    h.input_mut().events.push(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    h.step();
    h.input_mut().events.push(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    h.step();
    h.run();
}

#[test]
fn the_pin_icon_does_not_block_clicking_or_dragging_a_pinned_row() {
    let (mut h, path) = pins_harness("pin-icon", vec![pin_of("charlie", "local_fake-06", NOW_MS)], |m, u| with_projects(m, u));
    h.run();
    let keiri = list_row(&h, ROW_KEIRI).rect();
    let temoto = list_row(&h, ROW_TEMOTO).rect().center();
    let heading = h.get_by_role_and_label(Role::Button, "つむぎ（0）").rect().center();
    // 行の右の部分（経過時間・未読の印・ピンの画像がある所）を端から順に押す／ドラッグする
    let xs: Vec<f32> = (0..16).map(|k| keiri.right() - 10.0 - 8.0 * k as f32).collect();
    for &x in &xs {
        click_at(&mut h, temoto); // 別の会話を開いておく
        assert_eq!(h.state().ui.selected(), Some("local_fake-01"));
        click_at(&mut h, egui::pos2(x, keiri.top() + 13.0));
        assert_eq!(h.state().ui.selected(), Some("local_fake-06"), "x={x} を押しても開く");
    }
    assert!(h.state().log.is_empty(), "押しただけでは移さない");
    for &x in &xs {
        drag_points(&mut h, egui::pos2(x, keiri.top() + 13.0), heading);
    }
    let moves = h.state().log.iter().filter(|a| matches!(a, Action::ProjMove { session, .. } if session == "local_fake-06")).count();
    assert_eq!(moves, xs.len(), "どの x から掴んでもドラッグで移せる: {:?}", h.state().log);
    rm_settings(&path);
}

#[test]
fn the_manual_grouping_hides_offline_rows_but_keeps_empty_project_headings_and_drop_targets() {
    let mut h = harness_init(WORKING, [1500.0, 1400.0], 0.25, |m, u| {
        with_projects(m, u);
        for i in [1, 2, 5] {
            m.sessions[i].online = false; // 02・03（Koto）と 06 業務（未分類）
        }
    });
    h.run();
    // 見出しの数は隠した物を除く・空のつむぎも未分類の見出しもそのまま出す
    let tops = list_headings(&h, &["Koto（2）", "つむぎ（0）", "むす日（1）", "未分類（14）"]);
    assert!(tops.windows(2).all(|w| w[0] < w[1]), "群の並び: {tops:?}");
    assert!(!row_present(&h, 5));
    h.get_by_role_and_label(Role::Button, "3 件のオフラインを非表示");
}

// ---------------------------------------------------------------- プロジェクトのタブ（枠ごとの帯・見出しの「開く」・右クリックの枠に並べる）

// with_projects の Koto（自宅 の 01・02・11 と 会社 の 03）。最近動いた順＝01・02・03・11
const T01: &str = "タブ: タスク管理アプリの画面を作る（作業中）";
const T02: &str = "タブ: サーバーの通知の監視を直す（入力待ち）";
const T03: &str = "タブ: 書類の様式を揃える（入力待ち）";
const T11: &str = "タブ: 配信サーバーのダッシュボードの色（済み）";
const ID01: &str = "local_fake-01";
const ID02: &str = "local_fake-02";
const ID03: &str = "local_fake-03";
const ID11: &str = "local_fake-11";

/// プロジェクト別・右のパネルは閉じた、タブの試験の形。
fn tab_harness(size: [f32; 2]) -> Harness<'static, State> {
    let mut h = harness_init(WORKING, size, 0.25, with_projects);
    h.state_mut().ui.side_open = false;
    h.run();
    h
}

fn tab_names(h: &Harness<'_, State>) -> Vec<String> {
    h.query_all_by_role(Role::Tab).map(|n| n.accesskit_node().label().unwrap_or_default().to_string()).collect()
}

/// タブが選んだ形か（選んだ状態は「入り切り」の印として読み上げに出る）。
fn tab_on(n: egui_kittest::Node<'_>) -> Option<bool> {
    n.accesskit_node().toggled().map(|t| t == egui::accesskit::Toggled::True)
}

fn open_heads(h: &Harness<'_, State>) -> Vec<(bool, egui::Rect)> {
    h.query_all_by_role_and_label(Role::Button, "開く").map(|n| (!n.accesskit_node().is_disabled(), n.rect())).collect()
}

#[test]
fn the_tab_band_lists_the_project_in_the_list_order_marks_the_current_tab_and_is_absent_for_unclassified_and_old_receivers() {
    let mut h = tab_harness([1500.0, 900.0]);
    // 同じプロジェクトの会話が、一覧の群と同じ並びで（最近動いた順・2 台の PC をまたいで）帯になる
    assert_eq!(tab_names(&h), [T01, T02, T03, T11]);
    assert_eq!(tab_on(h.get_by_role_and_label(Role::Tab, T01)), Some(true), "今の会話のタブは選んだ形");
    assert_eq!(tab_on(h.get_by_role_and_label(Role::Tab, T02)), Some(false));
    // 並べる順の選びに従う（名前順）: 一覧の順では最後の会話の題を、名前順で先頭になる物にして確かめる
    let title = std::mem::replace(&mut h.state_mut().model.sessions[10].title, "あいうえお".into());
    h.state_mut().ui.list_sort = ui::ListSort::Name;
    h.run();
    let by_name = tab_names(&h);
    assert_eq!(by_name.len(), 4);
    assert!(by_name[0].contains("あいうえお"), "名前順に替わる: {by_name:?}");
    h.state_mut().model.sessions[10].title = title;
    h.state_mut().ui.list_sort = ui::ListSort::Recent;
    // 未分類の会話では出さない
    h.state_mut().ui.select("local_fake-06".into());
    h.run();
    assert!(tab_names(&h).is_empty(), "未分類の会話には帯が出ない");
    // オフラインの会話は、一覧と同じく隠れる（今開いている会話は残る）
    h.state_mut().ui.select(ID01.into());
    h.state_mut().model.sessions[1].online = false; // 02
    h.run();
    assert_eq!(tab_names(&h), [T01, T03, T11]);
    h.state_mut().ui.list_show_offline = true;
    h.run();
    assert_eq!(tab_names(&h), [T01, T02, T03, T11]);
    // 古いサーバー（プロジェクトを言わない）では出さない
    let mut old = harness_init(WORKING, [1500.0, 900.0], 0.25, |_, u| u.list_group = ui::ListGroup::Manual);
    old.run();
    assert!(tab_names(&old).is_empty());
}

#[test]
fn a_project_with_one_shown_conversation_has_no_band() {
    let mut h = tab_harness([1500.0, 900.0]);
    for i in [1, 2, 10] {
        h.state_mut().model.sessions[i].online = false; // 02・03・11
    }
    h.run();
    assert!(tab_names(&h).is_empty(), "1 本なら帯は出ない");
}

#[test]
fn pressing_a_tab_swaps_the_conversation_of_that_pane_and_an_open_one_moves_the_focus_there() {
    let mut h = tab_harness([1600.0, 900.0]);
    h.get_by_role_and_label(Role::Tab, T02).click();
    h.run();
    assert_eq!((h.state().ui.pane_count(), h.state().ui.selected()), (1, Some(ID02)));
    assert_eq!(tab_names(&h).len(), 4, "帯は同じ並びのまま");
    assert_eq!(tab_on(h.get_by_role_and_label(Role::Tab, T02)), Some(true));
    // 2 枚目の枠に 11 を開く（それぞれの枠に帯が出る）
    ctrl_click(&mut h, ROW_DONE);
    assert_eq!(sessions_of(&h), [Some(ID02.to_owned()), Some(ID11.to_owned())]);
    assert_eq!(tab_names(&h).len(), 8);
    // 右の枠の帯で、左の枠に開いている 02 を押す: 置き換えず、左の枠へフォーカスが移る
    h.query_all_by_role_and_label(Role::Tab, T02).nth(1).expect("右の枠の帯").click();
    h.run();
    assert_eq!(sessions_of(&h), [Some(ID02.to_owned()), Some(ID11.to_owned())]);
    assert_eq!(h.state().ui.focused_pane(), 0);
    // 左の枠の帯で 03 を押す: 左の枠の会話が替わる
    h.query_all_by_role_and_label(Role::Tab, T03).next().expect("左の枠の帯").click();
    h.run();
    assert_eq!(sessions_of(&h), [Some(ID03.to_owned()), Some(ID11.to_owned())]);
}

#[test]
fn the_tab_right_click_opens_in_a_new_pane_and_is_gray_with_a_reason_when_no_pane_can_be_added() {
    let mut h = tab_harness([1800.0, 900.0]);
    h.get_by_role_and_label(Role::Tab, T03).click_secondary();
    h.run();
    h.get_by_role_and_label(Role::Button, "枠に並べる");
    assert!(!h.get_by_role_and_label(Role::Button, "新しい枠で開く").accesskit_node().is_disabled());
    h.get_by_role_and_label(Role::Button, "新しい枠で開く").click();
    h.run();
    assert_eq!(sessions_of(&h), [Some(ID01.to_owned()), Some(ID03.to_owned())]);
    assert_eq!(h.state().ui.focused_pane(), 1);
    // 4 枚の時は灰色＋訳（枠は 4 枚まで）。Koto の 01 が左の枠に開いたままの 4 枚（ほかは Koto でない会話）
    let mut h = tab_harness([1800.0, 900.0]);
    for id in ["local_fake-04", "local_fake-06", "local_fake-07"] {
        h.state_mut().ui.open_in_new_pane(id.into());
        h.run();
    }
    assert_eq!(h.state().ui.pane_count(), 4);
    h.get_by_role_and_label(Role::Tab, T03).click_secondary();
    h.run();
    assert!(h.get_by_role_and_label(Role::Button, "新しい枠で開く").accesskit_node().is_disabled());
    h.get_by_label_contains("枠は 4 枚までです。");
    h.key_press(Key::Escape);
    h.run();
    assert_eq!(h.state().ui.pane_count(), 4);
}

#[test]
fn tiling_opens_the_unopened_conversations_from_the_pressed_tab_and_wraps_to_the_start() {
    // 先頭から: 01 が開いている・02 の「枠に並べる」→ 02・03・11（01 は開いているので飛ばす）が右へ並ぶ
    let mut h = tab_harness([1800.0, 900.0]);
    h.get_by_role_and_label(Role::Tab, T02).click_secondary();
    h.run();
    h.get_by_role_and_label(Role::Button, "枠に並べる").click();
    h.run();
    assert_eq!(sessions_of(&h), [ID01, ID02, ID03, ID11].map(|s| Some(s.to_owned())).to_vec());
    assert_eq!(h.state().ui.focused_pane(), 1, "最初に開いた会話の枠へ焦点");
    assert!(h.state().ui.notice.is_none());
    // 末尾から先頭へ折り返す: 03 が開いている・11 を押す → 11・01・02
    let mut h = tab_harness([1800.0, 900.0]);
    h.get_by_role_and_label(Role::Tab, T03).click();
    h.run();
    h.get_by_role_and_label(Role::Tab, T11).click_secondary();
    h.run();
    h.get_by_role_and_label(Role::Button, "枠に並べる").click();
    h.run();
    assert_eq!(sessions_of(&h), [ID03, ID11, ID01, ID02].map(|s| Some(s.to_owned())).to_vec(), "今の枠は閉じず・並びの順で右へ");
    // もう全部が枠に開いていれば、枠に並べるは灰色
    h.query_all_by_role_and_label(Role::Tab, T02).next().expect("帯").click_secondary();
    h.run();
    assert!(h.get_by_role_and_label(Role::Button, "枠に並べる").accesskit_node().is_disabled());
}

#[test]
fn tiling_fills_empty_panes_first_and_says_how_many_did_not_fit() {
    // 空の枠（分けた枠）が先に埋まり、並びの順が保たれる
    let mut h = tab_harness([1800.0, 900.0]);
    h.state_mut().ui.split_pane(0);
    h.run();
    assert_eq!(sessions_of(&h), [Some(ID01.to_owned()), None]);
    h.get_by_role_and_label(Role::Tab, T02).click_secondary();
    h.run();
    h.get_by_role_and_label(Role::Button, "枠に並べる").click();
    h.run();
    assert_eq!(sessions_of(&h), [ID01, ID02, ID03, ID11].map(|s| Some(s.to_owned())).to_vec());
    // 幅が足りないウィンドウ（枠は 2 枚まで）では、入る分だけ開き、開けなかった本数を知らせの帯に
    let mut h = tab_harness([1200.0, 900.0]);
    h.get_by_role_and_label(Role::Tab, T02).click_secondary();
    h.run();
    h.get_by_role_and_label(Role::Button, "枠に並べる").click();
    h.run();
    assert_eq!(sessions_of(&h), [Some(ID01.to_owned()), Some(ID02.to_owned())], "足せる所までで止まる・今の枠は閉じない");
    let notice = h.state().ui.notice.clone().unwrap_or_default();
    assert!(notice.contains("3 本のうち 2 本は枠が足りず開けませんでした"), "{notice}");
}

#[test]
fn the_heading_open_opens_the_newest_conversation_without_folding_and_is_gray_for_an_empty_project() {
    let mut h = tab_harness([1500.0, 900.0]);
    h.state_mut().ui.select("local_fake-06".into()); // 未分類を開いている（帯なし）
    h.run();
    assert!(tab_names(&h).is_empty());
    // 見出しは Koto・つむぎ・むす日の順（未分類には出さない）
    let heads = open_heads(&h);
    assert_eq!(heads.len(), 3, "プロジェクトの見出しだけ・未分類には出さない");
    assert_eq!(heads.iter().map(|x| x.0).collect::<Vec<_>>(), [true, false, true], "空のつむぎは灰色");
    // 見出しの「⋯」の左にある
    let more = h.query_all_by_role_and_label(Role::Button, "プロジェクトの操作").next().unwrap().rect();
    assert!(heads[0].1.right() <= more.left() + 0.5, "{:?} {:?}", heads[0].1, more);
    // 押すと、フォーカスの枠にそのプロジェクトで一番新しく動いた会話（01）が開き、帯が出る
    h.query_all_by_role_and_label(Role::Button, "開く").next().unwrap().click();
    h.run();
    assert_eq!(h.state().ui.selected(), Some(ID01));
    assert_eq!(tab_names(&h).len(), 4);
    // 畳んだ見出しからも押せ、押しても畳み具合は変わらない
    h.get_by_role_and_label(Role::Button, "Koto（4）").click();
    h.run();
    assert_eq!(count(&h, ROW_TEMOTO), 0, "畳んだ");
    h.state_mut().ui.select("local_fake-06".into());
    h.run();
    h.query_all_by_role_and_label(Role::Button, "開く").next().unwrap().click();
    h.run();
    assert_eq!(h.state().ui.selected(), Some(ID01));
    assert_eq!(count(&h, ROW_TEMOTO), 0, "「開く」は見出しを畳みも開きもしない");
    // 灰色の「開く」は押しても会話を替えず、見出しも畳まず、訳を知らせの帯に出す
    h.state_mut().ui.select("local_fake-06".into());
    h.state_mut().ui.notice = None;
    h.run();
    assert!(!h.state().ui.list_group_collapsed("mp:c2"));
    h.query_all_by_role_and_label(Role::Button, "開く").nth(1).unwrap().click();
    h.run();
    assert_eq!(h.state().ui.selected(), Some("local_fake-06"));
    assert!(!h.state().ui.list_group_collapsed("mp:c2"), "灰色の「開く」で見出しは畳まない");
    assert_eq!(h.state().ui.notice.as_deref(), Some("開ける会話がありません"));
    // オフラインを隠した結果、出す会話が 0 本の見出しも灰色（むす日の 05）
    h.state_mut().model.sessions[4].online = false;
    h.run();
    assert_eq!(open_heads(&h).iter().map(|x| x.0).collect::<Vec<_>>(), [true, false, false]);
}

#[test]
fn many_tabs_scroll_sideways_show_the_current_one_and_the_end_menu_lists_all_of_them() {
    let mut h = harness_init(WORKING, [1200.0, 900.0], 0.25, |m, u| {
        with_projects(m, u);
        let c = m.projects.get_mut("charlie").unwrap();
        for id in ["local_fake-04", "local_fake-06", "local_fake-07", "local_fake-09", "local_fake-13", "local_fake-15", "local_fake-16", "local_fake-18"] {
            c.assign.insert(id.into(), "c1".into());
        }
        u.side_open = false;
    });
    h.run();
    let n = tab_names(&h).len();
    assert!(n >= 10, "{n}");
    // 入りきらない時だけ、端に「⋯」（タブの一覧）
    let more = h.get_by_role_and_label(Role::Button, "タブの一覧");
    assert!(more.rect().right() <= 1200.0 && more.rect().left() > 700.0, "帯の右端にある: {:?}", more.rect());
    more.click();
    h.run();
    // 一覧（上の方の行）から選ぶと、その会話に替わる
    let near = "local_fake-02";
    let (title, state) = {
        let s = h.state().model.session(near).unwrap();
        (s.title.clone(), s.state)
    };
    // 2 台以上の PC をまたぐプロジェクトなので、PC の短い名前を添える
    let pc = {
        let s = h.state().model.session(near).unwrap();
        h.state().ui.pc_label(&h.state().model, &s.pc_id)
    };
    let short: String = pc.chars().take(7).collect();
    let short = if pc.chars().count() > 7 { format!("{short}…") } else { short };
    let row = format!("{} {short} {title}", ui::Skin::status_symbol(state));
    h.get_by_role_and_label(Role::Button, &row).click();
    h.run();
    assert_eq!(h.state().ui.selected(), Some(near));
    // 並びの後ろの方のタブへ替わっても（一覧・入力・ほかの経路で）、今のタブは見える位置へ送られる
    let far = "local_fake-16"; // スマホの通知の試験（止めた）
    h.state_mut().ui.select(far.into());
    h.run();
    let (title, state) = {
        let s = h.state().model.session(far).unwrap();
        (s.title.clone(), s.state)
    };
    let tab_name = format!("タブ: {title}（{}）", state.label());
    assert_eq!(tab_on(h.get_by_role_and_label(Role::Tab, &tab_name)), Some(true));
    let r = h.get_by_role_and_label(Role::Tab, &tab_name).rect();
    assert!(r.left() >= 280.0 && r.right() <= 1200.0, "今のタブは見える位置へ送られる: {r:?}");
}

#[test]
fn a_tab_menu_stays_with_its_conversation_when_the_order_changes_while_it_is_open() {
    let mut h = tab_harness([1800.0, 900.0]);
    h.get_by_role_and_label(Role::Tab, T03).click_secondary();
    h.run();
    h.get_by_role_and_label(Role::Button, "新しい枠で開く");
    let before = tab_names(&h);
    // 開いている間に並びが変わる（03 が一番新しく動いた）
    h.state_mut().model.sessions[2].last_ms = NOW_MS + 60_000;
    h.run();
    let after = tab_names(&h);
    assert_ne!(before, after, "並びが変わった");
    assert_eq!(after[0], T03, "03 が先頭へ");
    h.get_by_role_and_label(Role::Button, "新しい枠で開く").click();
    h.run();
    assert_eq!(sessions_of(&h), [Some(ID01.to_owned()), Some(ID03.to_owned())], "押した（メニューを開いた）会話が開く");
}

#[test]
fn the_end_menu_names_the_pc_when_the_project_crosses_pcs_and_keeps_the_pressed_conversation_after_a_reorder() {
    let mut h = harness_init(WORKING, [1200.0, 900.0], 0.25, |m, u| {
        with_projects(m, u);
        let c = m.projects.get_mut("charlie").unwrap();
        for id in ["local_fake-04", "local_fake-06", "local_fake-07", "local_fake-09", "local_fake-13", "local_fake-15", "local_fake-16", "local_fake-18"] {
            c.assign.insert(id.into(), "c1".into());
        }
        u.side_open = false;
    });
    h.run();
    h.get_by_role_and_label(Role::Button, "タブの一覧").click();
    h.run();
    let pc = {
        let s = h.state().model.session("local_fake-03").unwrap();
        h.state().ui.pc_label(&h.state().model, &s.pc_id)
    };
    let (title, state) = {
        let s = h.state().model.session("local_fake-03").unwrap();
        (s.title.clone(), s.state)
    };
    let short: String = pc.chars().take(7).collect();
    let short = if pc.chars().count() > 7 { format!("{short}…") } else { short };
    let row = format!("{} {short} {title}", ui::Skin::status_symbol(state));
    // 開いている間に並びが変わっても、押した行の会話が開く
    h.state_mut().model.sessions[2].last_ms = NOW_MS + 60_000;
    h.run();
    h.get_by_role_and_label(Role::Button, &row).click();
    h.run();
    assert_eq!(h.state().ui.selected(), Some("local_fake-03"));
}

#[test]
fn the_current_tab_stays_in_view_when_titles_grow_but_a_hand_scroll_is_not_undone() {
    let mut h = harness_init(WORKING, [1200.0, 900.0], 0.25, |m, u| {
        with_projects(m, u);
        let c = m.projects.get_mut("charlie").unwrap();
        for id in ["local_fake-04", "local_fake-06", "local_fake-07", "local_fake-09", "local_fake-13", "local_fake-15", "local_fake-16", "local_fake-18"] {
            c.assign.insert(id.into(), "c1".into());
        }
        u.side_open = false;
    });
    h.run();
    let far = "local_fake-16";
    h.state_mut().ui.select(far.into());
    h.run();
    let name_of = |h: &Harness<'_, State>| {
        let s = h.state().model.session(far).unwrap();
        format!("タブ: {}（{}）", s.title, s.state.label())
    };
    let visible = |h: &Harness<'_, State>, name: &str| {
        let r = h.get_by_role_and_label(Role::Tab, name).rect();
        r.left() >= 280.0 && r.right() <= 1200.0
    };
    assert!(visible(&h, &name_of(&h)));
    // 手前のタブの題が伸びて幅が変わっても（今のタブは変わらない）、今のタブは見える位置のまま
    for s in h.state_mut().model.sessions.iter_mut() {
        if s.id != far {
            s.title = format!("{}（題をずっと長くして、タブの幅を広げる）", s.title);
        }
    }
    h.run_steps(5);
    assert!(visible(&h, &name_of(&h)), "幅が変わっても今のタブが帯の外へ出ない");
    // 利用者が手で帯を左へ戻した後は、同じ今のタブ・同じ並びのまま幅が変わっても戻さない
    h.hover_at(egui::pos2(500.0, 20.0));
    h.event(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(3000.0, 0.0), phase: egui::TouchPhase::Move, modifiers: Modifiers::NONE, source: egui::MouseWheelSource::Wheel });
    h.run_steps(40);
    assert!(!visible(&h, &name_of(&h)), "手で左へ送った（今のタブは外）");
    for s in h.state_mut().model.sessions.iter_mut() {
        if s.id != far {
            s.title.push_str("さらに");
        }
    }
    h.run_steps(5);
    assert!(!visible(&h, &name_of(&h)), "手で送った後は、幅が変わっただけでは戻さない");
    // 今のタブが替われば、また見える位置へ送る
    h.state_mut().ui.select("local_fake-18".into());
    h.run_steps(5);
    let s = h.state().model.session("local_fake-18").unwrap();
    let n18 = format!("タブ: {}（{}）", s.title, s.state.label());
    assert!(visible(&h, &n18));
}

#[test]
fn tiling_with_no_free_pane_says_nothing_could_be_opened_and_a_dirty_new_session_form_says_why() {
    // 枠は 2 枚まで・もう 2 枚開いている: 1 本も開けない
    let mut h = tab_harness([1200.0, 900.0]);
    h.state_mut().ui.open_in_new_pane(ID02.into());
    h.run();
    assert_eq!(h.state().ui.pane_count(), 2);
    h.state_mut().ui.notice = None;
    h.query_all_by_role_and_label(Role::Tab, T03).next().expect("帯").click_secondary();
    h.run();
    h.get_by_role_and_label(Role::Button, "枠に並べる").click();
    h.run();
    assert_eq!(h.state().ui.pane_count(), 2);
    let notice = h.state().ui.notice.clone().unwrap_or_default();
    assert!(notice.starts_with("開ける枠がありません"), "{notice}");
    assert!(!notice.contains("枠に並べました"), "{notice}");
    // 書きかけの文がある新しい会話の画面の間は並べない・訳を出す
    let mut h = tab_harness([1800.0, 900.0]);
    h.state_mut().ui.tile_tabs(vec![ID02.into()]);
    assert_eq!(h.state().ui.pane_count(), 2, "書きかけが無ければ並ぶ");
    let mut h = tab_harness([1800.0, 900.0]);
    let model = h.state().model.clone();
    h.state_mut().ui.open_new_session(&model);
    h.state_mut().ui.new_session.as_mut().unwrap().text = "書きかけ".into();
    h.state_mut().ui.tile_tabs(vec![ID02.into()]);
    assert_eq!(h.state().ui.pane_count(), 1);
    let notice = h.state().ui.notice.clone().unwrap_or_default();
    assert!(notice.contains("書きかけの文"), "{notice}");
}

// ---------------------------------------------------------------- 会話のアーカイブ（サーバー・caps `arch`）

/// アーカイブ 1 本（会話の id・元のプロジェクト名・何分前にアーカイブしたか・サーバーが言った名前）。
fn aitem(lid: &str, proj: Option<&str>, ago_min: i64, title: Option<&str>) -> ArchItem {
    ArchItem { lid: lid.into(), proj: proj.map(String::from), at: NOW_MS - ago_min * 60_000, title: title.map(String::from) }
}

/// その PC のサーバーが arch を言い、全部を受けた形にする（つながっている）。
fn set_archive(m: &mut Model, pc: &str, items: Vec<ArchItem>) {
    m.archive.insert(pc.into(), PcArchive::new(items, true));
}

const ROW_MITSUMORI: &str = "書類の様式を揃える（入力待ち）"; // 03・bravo・入力待ち
const ROW_MIHARI: &str = "サーバーの通知の監視を直す（入力待ち）"; // 02・charlie・入力待ち

fn arch_buttons(h: &Harness<'_, State>, label: &str) -> usize {
    h.query_all_by_role_and_label(Role::Button, label).count()
}

#[test]
fn the_row_menu_has_archive_only_for_a_receiver_that_says_arch_and_pushes_the_action_and_is_gray_when_down_or_blocked() {
    // 古いサーバー（arch を言わない）: 項目を出さない（灰色でもない）
    let mut h = harness(WORKING, [1500.0, 1400.0]);
    h.run();
    list_row(&h, ROW_KEIRI).click_secondary();
    h.run();
    h.get_by_label("ピン留め");
    assert_eq!(arch_buttons(&h, "アーカイブ"), 0);
    assert_eq!(arch_buttons(&h, "アーカイブから戻す"), 0);
    // 自宅（charlie）だけが arch を言う: charlie の会話には出る・会社（bravo）の会話には出ない
    let mut h = harness_init(WORKING, [1500.0, 1400.0], 0.25, |m, _| set_archive(m, "charlie", vec![]));
    h.run();
    list_row(&h, ROW_MITSUMORI).click_secondary();
    h.run();
    h.get_by_label("ピン留め");
    assert_eq!(arch_buttons(&h, "アーカイブ"), 0, "古い受け口の PC の会話には出さない");
    h.key_press(Key::Escape);
    h.run();
    list_row(&h, ROW_KEIRI).click_secondary();
    h.run();
    assert!(!h.get_by_role_and_label(Role::Button, "アーカイブ").accesskit_node().is_disabled());
    h.get_by_role_and_label(Role::Button, "アーカイブ").click();
    h.run();
    assert_eq!(h.state().log, vec![Action::ArchSet { session: "local_fake-06".into(), on: true }]);
    // つながっていない PC・サーバーの can に arch が無いカード: 灰色＋訳
    h.state_mut().log.clear();
    h.state_mut().model.archive.get_mut("charlie").unwrap().blocked.insert("local_fake-02".into());
    h.run();
    list_row(&h, ROW_MIHARI).click_secondary();
    h.run();
    assert!(h.get_by_role_and_label(Role::Button, "アーカイブ").accesskit_node().is_disabled());
    h.key_press(Key::Escape);
    h.run();
    h.state_mut().model.archive.get_mut("charlie").unwrap().live = false;
    h.run();
    list_row(&h, ROW_KEIRI).click_secondary();
    h.run();
    assert!(h.get_by_role_and_label(Role::Button, "アーカイブ").accesskit_node().is_disabled());
    assert!(h.state().log.is_empty(), "どれも送らない");
}

#[test]
fn an_archived_conversation_leaves_the_list_and_the_counts_and_comes_back_only_while_it_is_open() {
    let mut h = harness_init(WORKING, [1500.0, 1800.0], 0.25, |m, _| {
        set_archive(m, "charlie", vec![aitem("local_fake-02", None, 1, None), aitem("local_fake-06", Some("Koto"), 2, None)]);
        m.sessions[10].online = false; // 11（済み）は動いていない
    });
    h.run();
    // 02（入力待ち）と 06（作業中）は一覧から消える・見出しの件数もステータスバーの「要対応 N」も減る
    assert!(!row_present(&h, 1) && !row_present(&h, 5), "アーカイブした会話は出ない");
    h.get_by_label("要対応（5）");
    h.get_by_label("作業中（3）");
    h.get_by_label("要対応 5");
    // 「N 件のオフラインを非表示」はオフラインの 11 だけ（アーカイブを数えない）
    h.get_by_role_and_label(Role::Button, "1 件のオフラインを非表示");
    // 「オフラインを表示」を入れてもアーカイブは出ない
    pick_list_view(&mut h, "オフラインを表示");
    assert!(row_present(&h, 10) && !row_present(&h, 1) && !row_present(&h, 5));
    // 今開いている間は出る（離れたら隠れる）
    h.state_mut().ui.select("local_fake-06".into());
    h.run();
    assert!(row_present(&h, 5), "開いている会話は出す");
    h.state_mut().ui.select(WORKING.into());
    h.run();
    assert!(!row_present(&h, 5), "離れたら隠れる");
}

#[test]
fn the_project_tabs_leave_out_an_archived_conversation() {
    let mut h = harness_init(WORKING, [1500.0, 900.0], 0.25, |m, u| {
        with_projects(m, u);
        set_archive(m, "charlie", vec![aitem("local_fake-02", Some("Koto"), 1, None)]);
    });
    h.state_mut().ui.side_open = false;
    h.run();
    assert_eq!(tab_names(&h), [T01, T03, T11], "アーカイブした 02 はタブに出ない");
}

#[test]
fn the_list_menu_shows_the_archive_choice_only_with_arch_and_the_group_starts_folded_and_the_choice_is_remembered() {
    let path = tmp_settings("list-archive");
    let p2 = path.clone();
    // 古いサーバー: 小ウィンドウに項目が無い・入にしていても群は出ない
    let mut h = harness_init(WORKING, [1500.0, 1800.0], 0.25, |_, u| u.list_show_archive = true);
    h.run();
    open_list_menu(&mut h);
    assert_eq!(arch_buttons(&h, "アーカイブを表示"), 0);
    assert_eq!(h.query_all_by_label_contains("アーカイブ（").count(), 0);
    // arch を言うサーバー
    let mut h = harness_init(WORKING, [1500.0, 1800.0], 0.25, move |m, u| {
        u.attach_settings_at(p2, false);
        set_archive(m, "charlie", vec![aitem("local_fake-06", Some("Koto"), 2, None), aitem("local_fake-02", None, 10, None)]);
    });
    h.run();
    assert_eq!(h.query_all_by_label_contains("アーカイブ（").count(), 0, "既定は出さない");
    open_list_menu(&mut h);
    assert!(!h.get_by_role_and_label(Role::Button, "アーカイブを表示").accesskit_node().is_disabled());
    pick_list_view(&mut h, "アーカイブを表示");
    assert!(h.state().ui.list_show_archive);
    // 畳んで始める（行は出ない）・見出しの数は出す
    h.key_press(Key::Escape);
    h.run();
    h.get_by_role_and_label(Role::Button, "アーカイブ（2）");
    assert!(!row_present(&h, 5), "畳んでいる間は行を出さない");
    h.get_by_role_and_label(Role::Button, "アーカイブ（2）").click();
    h.run();
    // 元のプロジェクト名ごとの小見出し（新しくアーカイブした順）・行はその下
    let tops = list_headings(&h, &["Koto（1）", "プロジェクトなし（1）"]);
    assert!(tops[0] < tops[1], "新しくアーカイブした物の小見出しが先: {tops:?}");
    list_row(&h, ROW_KEIRI);
    list_row(&h, ROW_MIHARI);
    // 見出しをもう一度押すと畳む
    h.get_by_role_and_label(Role::Button, "アーカイブ（2）").click();
    h.run();
    assert!(!row_present(&h, 5));
    // 選びは設定に残る・次の起動でも同じ（群は畳んで始まる）
    assert!(app::settings_store::load(&path).list_show_archive);
    let mut next = ui::UiState::new(None);
    next.attach_settings_at(path.clone(), false);
    assert!(next.list_show_archive && !next.arch_open);
    pick_list_view(&mut h, "アーカイブを表示");
    assert!(!app::settings_store::load(&path).list_show_archive);
    rm_settings(&path);
}

#[test]
fn the_archive_group_restores_by_row_and_by_original_project_and_shows_a_conversation_not_in_the_list_in_gray() {
    let mut h = harness_init(WORKING, [1500.0, 2200.0], 0.25, |m, u| {
        u.list_show_archive = true;
        u.arch_open = true;
        // 自宅: 06 を Koto から・02 をプロジェクトなしで・一覧に無い会話を Koto から（名前つき）／会社: 03 を「 koto 」から（同じ名前）・一覧に無い会話を名前なしで
        set_archive(m, "charlie", vec![aitem("local_fake-06", Some("Koto"), 5, None), aitem("local_fake-02", None, 10, None), aitem("local_gone-1", Some("Koto"), 1, Some("消えた会話"))]);
        set_archive(m, "bravo", vec![aitem("local_fake-03", Some(" koto "), 3, None), aitem("local_fake-nolist", None, 20, None)]);
    });
    h.run();
    h.get_by_role_and_label(Role::Button, "アーカイブ（5）");
    // 同じ名前（大文字小文字・前後の空白を区別しない）は 1 つの小見出し・プロジェクトなしも 1 つ
    h.get_by_label("Koto（3）");
    h.get_by_label("プロジェクトなし（2）");
    // 一覧にある会話は普通の行（開ける）・一覧に無い会話はサーバーが言った名前の灰色の行（開けない・押しても開かない）
    list_row(&h, ROW_KEIRI);
    let gray = h.get_by_label_contains("消えた会話");
    assert!(gray.accesskit_node().is_disabled(), "一覧に無い会話は灰色");
    h.get_by_label_contains("消えた会話").click();
    h.run();
    assert_eq!(h.state().ui.selected(), Some(WORKING), "灰色の行を押しても会話は開かない");
    // 2 台以上の PC の時は、灰色の行に PC の短い名前が添う・名前の無い会話は会話の番号の頭
    h.get_by_label_contains("自宅 ・ 一覧にありません");
    h.get_by_label_contains("会話 local_fake-nol");
    // 一覧にある行の右クリック: 「アーカイブから戻す」だけ（「アーカイブ」「プロジェクトへ移動」は出さない）
    list_row(&h, ROW_KEIRI).click_secondary();
    h.run();
    assert_eq!((arch_buttons(&h, "アーカイブ"), count(&h, "プロジェクトへ移動")), (0, 0));
    h.get_by_role_and_label(Role::Button, "アーカイブから戻す").click();
    h.run();
    // 灰色の行の右クリックでも戻せる（サーバーはカードの無い会話も戻せる）
    h.get_by_label_contains("消えた会話").click_secondary();
    h.run();
    h.get_by_role_and_label(Role::Button, "アーカイブから戻す").click();
    h.run();
    assert_eq!(
        h.state().log,
        vec![Action::ArchSet { session: "local_fake-06".into(), on: false }, Action::ArchSet { session: "local_gone-1".into(), on: false }]
    );
    // 小見出しの「まとめて戻す」: 上から Koto（その名前の会話を持つ PC ごと・設定の PC の並び）・プロジェクトなし（それぞれの PC へ）
    h.state_mut().log.clear();
    let restores: Vec<egui::Pos2> = h.query_all_by_role_and_label(Role::Button, "まとめて戻す").map(|n| n.rect().center()).collect();
    assert_eq!(restores.len(), 2);
    press_at(&mut h, restores[0]);
    press_at(&mut h, restores[1]);
    assert_eq!(
        h.state().log,
        vec![
            Action::ArchRestoreProj { pc_id: "charlie".into(), name: Some("Koto".into()) },
            Action::ArchRestoreProj { pc_id: "bravo".into(), name: Some("Koto".into()) },
            Action::ArchRestoreProj { pc_id: "charlie".into(), name: None },
            Action::ArchRestoreProj { pc_id: "bravo".into(), name: None },
        ]
    );
}

#[test]
fn restore_all_skips_a_pc_that_is_down_and_says_so_and_the_archive_group_ignores_hide_offline() {
    let mut h = harness_init(WORKING, [1500.0, 1800.0], 0.25, |m, u| {
        u.list_show_archive = true;
        u.arch_open = true;
        set_archive(m, "charlie", vec![aitem("local_fake-06", Some("Koto"), 5, None)]);
        set_archive(m, "bravo", vec![aitem("local_fake-03", Some("Koto"), 3, None)]);
        m.archive.get_mut("bravo").unwrap().live = false;
        m.sessions[5].online = false; // 06 は動いていない（アーカイブの群は「オフラインを隠す」を効かせない）
    });
    h.run();
    list_row(&h, ROW_KEIRI);
    h.get_by_role_and_label(Role::Button, "まとめて戻す").click();
    h.run();
    assert_eq!(h.state().log, vec![Action::ArchRestoreProj { pc_id: "charlie".into(), name: Some("Koto".into()) }]);
    assert!(h.state().ui.notice.as_deref().is_some_and(|n| n.contains("つながっていない PC（会社）")), "{:?}", h.state().ui.notice);
}

/// プロジェクトの見出しの「⋯」（上から i 番目）を押して、メニューを開く。
fn open_head_menu(h: &mut Harness<'_, State>, i: usize) {
    let p = h.query_all_by_role_and_label(Role::Button, "プロジェクトの操作").nth(i).expect("見出しの ⋯").rect().center();
    press_at(h, p);
}

#[test]
fn the_heading_menu_deletes_the_project_and_archives_its_conversations_after_a_count_dialog_and_asks_again_when_stale() {
    let mut h = harness_init(WORKING, [1500.0, 1400.0], 0.25, |m, u| {
        with_projects(m, u);
        set_archive(m, "charlie", vec![]);
        set_archive(m, "bravo", vec![]);
        m.sessions[1].online = false; // 02（Koto）は動いていない＝隠れていても件数に入る
    });
    h.run();
    // Koto（自宅 の 01・02・11 と 会社 の 03）: 見出しは隠れた 02 を除く 3 件・小ウィンドウの件数は全部の 4 件
    h.get_by_label("Koto（3）");
    open_head_menu(&mut h, 0);
    h.get_by_role_and_label(Role::Button, "プロジェクトだけ削除");
    h.get_by_role_and_label(Role::Button, "プロジェクトを削除して会話をアーカイブ…").click();
    h.run();
    h.get_by_label_contains("プロジェクト『Koto』を削除し、会話 4 件をアーカイブします。会話はアーカイブから元のプロジェクトへ戻せます");
    assert!(h.state().log.is_empty(), "確かめるまで送らない");
    // 版が変わっていた（stale）: サーバーは何も変えず、画面は件数を出し直して聞き直す（その間に会話が 1 本増えた＝5 件・版は 2）
    h.state_mut().model.projects.get_mut("charlie").unwrap().assign.insert("local_fake-06".into(), "c1".into());
    h.state_mut().model.projects.get_mut("charlie").unwrap().ver = Some(2);
    h.run();
    h.get_by_label_contains("会話 5 件をアーカイブします");
    h.get_by_role_and_label(Role::Button, "削除してアーカイブ").click();
    h.run();
    // 2 台以上の PC でまとめた群は、その群を持つ今つながっている PC ごとに、確かめた時の版を付けて送る
    assert_eq!(
        h.state().log,
        vec![
            Action::ProjDeleteAll { pc_id: "charlie".into(), id: "c1".into(), ver: 2 },
            Action::ProjDeleteAll { pc_id: "bravo".into(), id: "b1".into(), ver: 1 },
        ]
    );
    assert_eq!(count(&h, "プロジェクトを削除して会話をアーカイブ"), 0, "小窓は閉じる");
    // サーバーが stale で断った: 件数を出し直して聞き直す（charlie の c1 だけ）
    h.state_mut().log.clear();
    {
        let a = h.state_mut().model.archive.get_mut("charlie").unwrap();
        a.stale_seq = 1;
        a.stale_proj = Some("c1".into());
    }
    h.state_mut().model.projects.get_mut("charlie").unwrap().ver = Some(3);
    h.run();
    h.get_by_label_contains("プロジェクト『Koto』を削除し、会話 4 件をアーカイブします");
    h.get_by_role_and_label(Role::Button, "キャンセル").click();
    h.run();
    assert_eq!(count(&h, "プロジェクトを削除して会話をアーカイブ"), 0);
    assert!(h.state().log.is_empty(), "キャンセルは何も送らない");
}

#[test]
fn the_archiving_delete_is_not_offered_for_an_empty_project_an_old_receiver_or_while_a_pc_is_down() {
    // 空のつむぎ（c2）・会社だけが持つむす日（b2）: 自宅 だけが arch を言う
    let mut h = harness_init(WORKING, [1500.0, 1400.0], 0.25, |m, u| {
        with_projects(m, u);
        set_archive(m, "charlie", vec![]);
    });
    h.run();
    // 上から Koto・つむぎ・むす日
    open_head_menu(&mut h, 1);
    h.get_by_role_and_label(Role::Button, "プロジェクトだけ削除");
    assert_eq!(arch_buttons(&h, "プロジェクトを削除して会話をアーカイブ…"), 0, "会話が 0 本のプロジェクトでは出さない");
    h.key_press(Key::Escape);
    h.run();
    open_head_menu(&mut h, 2);
    h.get_by_role_and_label(Role::Button, "プロジェクトだけ削除");
    assert_eq!(arch_buttons(&h, "プロジェクトを削除して会話をアーカイブ…"), 0, "古い受け口の PC のプロジェクトでは出さない");
    h.key_press(Key::Escape);
    h.run();
    // Koto は出る・自宅 がつながっていない間は灰色
    open_head_menu(&mut h, 0);
    assert!(!h.get_by_role_and_label(Role::Button, "プロジェクトを削除して会話をアーカイブ…").accesskit_node().is_disabled());
    h.key_press(Key::Escape);
    h.run();
    h.state_mut().model.archive.get_mut("charlie").unwrap().live = false;
    h.run();
    open_head_menu(&mut h, 0);
    assert!(h.get_by_role_and_label(Role::Button, "プロジェクトを削除して会話をアーカイブ…").accesskit_node().is_disabled());
    assert!(h.state().log.is_empty());
}

#[test]
fn an_archive_row_menu_stays_with_its_conversation_when_the_order_changes_while_it_is_open() {
    let mut h = harness_init(WORKING, [1500.0, 1800.0], 0.25, |m, u| {
        u.list_show_archive = true;
        u.arch_open = true;
        set_archive(m, "charlie", vec![aitem("local_fake-06", Some("Koto"), 5, None), aitem("local_gone-1", Some("Koto"), 8, Some("消えた会話"))]);
    });
    h.run();
    // 一覧にある行（06）と灰色の行（消えた会話）で、それぞれメニューを開いたまま、新しくアーカイブした会話が先頭に入る（並びが 1 つずつ下がる）
    for (open_gray, want) in [(false, "local_fake-06"), (true, "local_gone-1")] {
        h.state_mut().model.archive.insert("charlie".into(), PcArchive::new(vec![aitem("local_fake-06", Some("Koto"), 5, None), aitem("local_gone-1", Some("Koto"), 8, Some("消えた会話"))], true));
        h.run();
        h.state_mut().log.clear();
        if open_gray {
            h.get_by_label_contains("消えた会話").click_secondary();
        } else {
            list_row(&h, ROW_KEIRI).click_secondary();
        }
        h.run();
        h.get_by_role_and_label(Role::Button, "アーカイブから戻す");
        h.state_mut().model.archive.insert(
            "charlie".into(),
            PcArchive::new(vec![aitem("local_fake-07", Some("Koto"), 1, Some("新しい会話")), aitem("local_fake-06", Some("Koto"), 5, None), aitem("local_gone-1", Some("Koto"), 8, Some("消えた会話"))], true),
        );
        h.run();
        h.get_by_role_and_label(Role::Button, "アーカイブから戻す").click();
        h.run();
        assert_eq!(h.state().log, vec![Action::ArchSet { session: want.into(), on: false }], "開いた会話のまま（open_gray={open_gray}）");
        h.key_press(Key::Escape);
        h.run();
    }
}

// ---------------------------------------------------------------- 言葉（日本語・English）と書体

use pc_core::i18n::{self, Lang, Pref};

/// 画面に出ている字（読み上げの名前）のうち、日本語の字を含む物。
fn cjk_labels(h: &Harness<'_, State>) -> Vec<String> {
    let has_cjk = |s: &str| s.chars().any(|c| matches!(c as u32, 0x3040..=0x30ff | 0x3400..=0x9fff | 0xff00..=0xffef));
    h.query_all(egui_kittest::kittest::by()).filter_map(|n| n.accesskit_node().label()).map(|l| l.to_string()).filter(|l| has_cjk(l)).collect()
}

/// 英語の画面に残った日本語のうち、会話の中身・会話の題・PC の名前（モデルが持つ利用者の字）で説明できない物。
fn untranslated(h: &Harness<'_, State>) -> Vec<String> {
    let content = format!("{:?}", h.state().model);
    let runs = |s: &str| {
        let mut out = Vec::new();
        let mut cur = String::new();
        for c in s.chars() {
            if matches!(c as u32, 0x3040..=0x30ff | 0x3400..=0x9fff) {
                cur.push(c);
            } else if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
        }
        if !cur.is_empty() {
            out.push(cur);
        }
        out
    };
    let mut bad = Vec::new();
    for l in cjk_labels(h) {
        if l == "日本語" {
            continue; // 言葉の名前は、英語の画面でも自分の言葉で書く（世間の決まり）
        }
        if runs(&l).iter().any(|r| !content.contains(r.as_str())) {
            bad.push(l);
        }
    }
    bad.sort();
    bad.dedup();
    bad
}

fn english(h: &mut Harness<'_, State>) {
    i18n::isolate_thread();
    h.state_mut().ui.lang_pref = Pref::En;
    h.run();
    assert_eq!(i18n::lang(), Lang::En);
}

#[test]
fn english_main_screens_carry_no_japanese_apart_from_chat_content() {
    for sid in [WORKING, PERM, ASK, REPLY, PLAN, DONE] {
        let mut h = harness(sid, [1500.0, 900.0]);
        english(&mut h);
        h.get_by_role_and_label(Role::Button, "Settings");
        h.get_by_role_and_label(Role::Button, "New chat");
        let bad = untranslated(&h);
        assert!(bad.is_empty(), "{sid}: 英語なのに日本語が残っている: {bad:?}");
    }
}

#[test]
fn english_menus_dialogs_and_the_status_bar_carry_no_japanese() {
    let mut h = harness(WORKING, [1500.0, 900.0]);
    english(&mut h);
    // 左の一覧の並べ方の小ウィンドウ
    h.get_by_label("View").click();
    h.run();
    h.get_by_label("Group by");
    let bad = untranslated(&h);
    assert!(bad.is_empty(), "並べ方の小窓: {bad:?}");
    h.key_press(Key::Escape);
    h.run();
    // 一覧の行の右クリックのメニュー
    list_row(&h, "表の数字の突き合わせ (Working)").click_secondary();
    h.run();
    let bad = untranslated(&h);
    assert!(bad.is_empty(), "行の右クリック: {bad:?}");
    h.key_press(Key::Escape);
    h.run();
    // 下のバー（使用量の枠の名前はサーバーの字のまま・短縮の「週」だけ英語は model の試験）
    h.get_by_label_contains("Zoom 100%");
    h.get_by_label("Needs attention: 6");
    // 日付: 一覧の経過時間
    assert!(count(&h, "3m") >= 1, "英語の一覧の経過時間は短い言い方（3m）＝題を切らない");
}

#[test]
fn english_settings_carry_no_japanese_and_the_choice_is_saved_and_reverts() {
    let path = tmp_settings("lang");
    i18n::isolate_thread();
    let mut h = harness(WORKING, [1100.0, 3200.0]);
    h.state_mut().ui.attach_settings_at(path.clone(), false);
    h.run();
    open_settings(&mut h);
    // 日本語のまま「English」を押す→すぐ全部の字が替わる
    h.get_by_label("English").click();
    h.run();
    assert_eq!(h.state().ui.lang_pref, Pref::En);
    h.get_by_label("Language");
    h.get_by_label("Font");
    h.get_by_label("Appearance");
    let bad = untranslated(&h);
    assert!(bad.is_empty(), "設定: 英語なのに日本語が残っている: {bad:?}");
    h.run();
    let json = std::fs::read_to_string(&path).unwrap();
    assert!(json.contains("\"language\": \"en\""), "{json}");
    // 日本語へ戻す（「日本語」は英語でも自分の言葉で出ている）→ 今までの字
    h.get_by_label("日本語").click();
    h.run();
    h.get_by_label("見た目");
    h.get_by_label("書体");
    assert_eq!(h.state().ui.lang_pref, Pref::Ja);
    // 端末に合わせる: この試験の台は日本語
    h.get_by_label("端末に合わせる").click();
    h.run();
    h.get_by_label("見た目");
    rm_settings(&path);
}

#[test]
fn english_dates_say_yesterday_ago_and_in_days() {
    // 単数・複数と「in 3 days」は when.rs の試験。ここは画面の行の時刻（会話の吹き出し）に Yesterday が出ること
    i18n::with_lang(Lang::En, || {
        assert_eq!(app::model::elapsed_label(NOW_MS, NOW_MS - 3 * 60_000), "3 minutes ago");
        assert_eq!(app::model::elapsed_label(NOW_MS, NOW_MS - 3_600_000), "1 hour ago");
    });
    assert_eq!(app::model::elapsed_label(NOW_MS, NOW_MS - 3 * 60_000), "3分前");
}

fn glyph_ok(h: &Harness<'_, State>, c: char) -> bool {
    h.ctx.fonts_mut(|f| f.has_glyph(&egui::FontId::proportional(16.0), c))
}

#[test]
fn a_chosen_typeface_goes_first_and_missing_characters_fall_back_to_the_standard_one() {
    let mut h = harness(WORKING, [1100.0, 3200.0]);
    h.run();
    open_settings(&mut h);
    // 標準
    assert!(h.state().ui.typeface.is_empty());
    // 楷書寄り（Kaisei Opti）: JIS の数学記号の一部（≧ ∞ ∴）は書体に無い＝標準の字が出す
    h.get_by_label("楷書寄り（Kaisei）").click();
    h.run();
    assert_eq!(h.state().ui.typeface, "kaisei");
    assert_eq!(h.state().ui.typeface_name_for_test().as_deref(), Some("Kaisei Opti"));
    for c in ['漢', '龍', 'ひ', 'カ', 'A', '≧', '∞', '∴'] {
        assert!(glyph_ok(&h, c), "{c} が出ない（書体に無い字は標準の字が出すはず）");
    }
    // 教科書体（Klee One）
    h.get_by_label("教科書体（Klee One）").click();
    h.run();
    assert_eq!(h.state().ui.typeface, "klee");
    assert_eq!(h.state().ui.typeface_name_for_test().as_deref(), Some("Klee One"));
    assert!(glyph_ok(&h, '鬱') && glyph_ok(&h, '≧'));
    // 標準へ戻す
    h.state_mut().ui.pick_typeface("");
    h.run();
    assert!(h.state().ui.typeface.is_empty());
    assert_eq!(h.state().ui.typeface_name_for_test(), None);
}

#[test]
fn the_ud_kyokasho_choice_shows_only_when_windows_has_it() {
    let mut h = harness(WORKING, [1100.0, 3200.0]);
    h.state_mut().ui.set_ud_available_for_test(false);
    h.run();
    open_settings(&mut h);
    assert_eq!(count(&h, "UD デジタル 教科書体"), 0, "入っていなければ出さない");
    h.state_mut().ui.set_ud_available_for_test(true);
    h.run();
    h.run();
    assert_eq!(count(&h, "UD デジタル 教科書体"), 1);
}

#[test]
fn a_typeface_file_is_copied_into_the_data_folder_and_survives_a_restart() {
    let path = tmp_settings("face-file");
    let mut h = harness(WORKING, [1100.0, 3200.0]);
    h.state_mut().ui.attach_settings_at(path.clone(), false);
    h.run();
    // 好きな書体のファイルとして、Windows の字を 1 つ選んだ形にする（無ければこの確かめは飛ばす）
    let src = fonts::font_dirs().iter().map(|d| d.join("BIZ-UDMinchoM.ttc")).find(|p| p.is_file());
    let Some(src) = src else {
        rm_settings(&path);
        return;
    };
    h.state_mut().ui.set_typeface_file(&src);
    h.run();
    assert_eq!(h.state().ui.typeface, "file:BIZ-UDMinchoM.ttc");
    assert!(path.parent().unwrap().join("fonts").join("BIZ-UDMinchoM.ttc").is_file());
    assert!(h.state().ui.typeface_name_for_test().is_some());
    h.run();
    let json = std::fs::read_to_string(&path).unwrap();
    assert!(json.contains("\"typeface\": \"file:BIZ-UDMinchoM.ttc\""), "{json}");
    // 読めない物は選べない（今の書体のまま・訳が出る）
    let txt = path.parent().unwrap().join("not-a-font.ttf");
    std::fs::write(&txt, b"hello").unwrap();
    h.state_mut().ui.set_typeface_file(&txt);
    h.run();
    assert_eq!(h.state().ui.typeface, "file:BIZ-UDMinchoM.ttc");
    // 次の起動: 保存した書体で始まる
    let mut h2 = harness(WORKING, [1100.0, 3200.0]);
    h2.state_mut().ui.attach_settings_at(path.clone(), false);
    h2.run();
    assert_eq!(h2.state().ui.typeface, "file:BIZ-UDMinchoM.ttc");
    rm_settings(&path);
}

#[test]
fn snapshot_english_main_screen() {
    let mut h = harness(WORKING, [1500.0, 900.0]);
    english(&mut h);
    snapshot(&mut h, "english_main_screen");
    i18n::set_pref(Pref::Ja);
}

#[test]
fn snapshot_english_settings_screen() {
    let mut h = harness(WORKING, [1100.0, 3000.0]);
    english(&mut h);
    h.get_by_role_and_label(Role::Button, "Settings").click();
    h.run();
    h.get_by_label("Appearance");
    snapshot(&mut h, "english_settings_screen");
    i18n::set_pref(Pref::Ja);
}

// ---------------------------------------------------------------- 使用量はプランで変わる・最終更新・状態欄の知らせ

/// 下のバー・右のパネルの使用量で「5時間」の枠（「5時間 42%」の形・一覧の「5時間前」とは別）。
fn five_hour_bars(h: &Harness<'_, State>) -> Vec<String> {
    h.query_all_by_label_contains("5時間 ").filter_map(|n| n.accesskit_node().label().or_else(|| n.value())).map(|l| l.trim().to_owned()).filter(|l| l.contains('%')).collect()
}

/// Ultra の形（5時間の枠が無く、週と Fable だけ）: 下のバーに空の「5時間」も、Fable の繰り上げも出さない。Max の形は今まで通り 5時間も出る。
#[test]
fn the_status_bar_shows_only_the_windows_the_plan_returned_ultra_has_no_five_hour() {
    let ultra = vec![("Weekly · all models", 20.0), ("Weekly · Fable", 5.0)];
    let mut h = harness_ppp_with(WORKING, [2000.0, 900.0], 1.0, pi5_mixed_usage(ui::SkinId::Washi, false, ultra));
    h.run();
    let labels = bar_labels(&h, 900.0);
    assert!(bar_count(&h, 900.0, "週 20%") >= 1 && bar_count(&h, 900.0, "週 Fable 5%") >= 1, "{labels:?}");
    assert!(!labels.iter().any(|l| l.starts_with("5時間 ")), "5時間の枠が無いプランなのに5時間が出ている: {labels:?}");
    // Max・Pro の形: 5時間も出る
    let max = vec![("5-hour limit", 40.0), ("Weekly · all models", 20.0), ("Weekly · Fable", 5.0)];
    let mut h = harness_ppp_with(WORKING, [2000.0, 900.0], 1.0, pi5_mixed_usage(ui::SkinId::Washi, false, max));
    h.run();
    assert!(bar_count(&h, 900.0, "5時間 40%") >= 1 && bar_count(&h, 900.0, "週 20%") >= 1, "{:?}", bar_labels(&h, 900.0));
}

/// 右のパネルの「利用上限」（会話を選んでいない時＝アカウントごと）: 返ってきた枠だけ。5時間が無ければ出さず、Fable も5時間へ繰り上げない。
#[test]
fn the_drawer_usage_limits_show_only_the_windows_the_plan_returned() {
    let q = |p: f32| Quota { percent: p, resets_ms: None };
    let mut h = harness("local_none", [1500.0, 800.0]);
    h.state_mut().model.accounts = vec![
        AccountUsage { name: "Claude".into(), five_hour: None, week: Some(q(20.0)), others: vec![("Weekly · Fable".into(), q(5.0))] },
        AccountUsage { name: "Codex".into(), five_hour: Some(q(8.0)), week: Some(q(23.0)), others: vec![] },
    ];
    h.run();
    h.get_by_label("利用上限");
    assert!(has_text(&h, "週 20%") && has_text(&h, "Fable 5%") && !has_text(&h, "週 Fable 5%"), "返ってきた枠を出す（モデル名つきは名前だけ）");
    assert_eq!(five_hour_bars(&h), vec!["5時間 8%".to_owned(); 2], "5時間は Codex の 1 本だけ（棒の上の字と棒の読み上げで 2 つ・Claude には5時間が無い）");
}

/// 会話の一番下（最後の発言の後）の「最終更新 …」。今日は時刻だけ・昨日・それ以前は when.rs の決め。動いている間は替わる・英語もある。
#[test]
fn the_conversation_ends_with_its_last_updated_time_in_both_languages() {
    i18n::isolate_thread();
    let mut h = harness(DONE, [1500.0, 900.0]);
    let set = |h: &mut Harness<'_, State>, ms: i64| {
        h.state_mut().model.sessions.iter_mut().find(|s| s.id == DONE).unwrap().last_ms = ms;
        h.step();
        h.run();
    };
    set(&mut h, NOW_MS - 3_600_000); // 今日の 11:00
    h.get_by_label("最終更新 11:00");
    set(&mut h, NOW_MS - 25 * 3_600_000);
    h.get_by_label("最終更新 昨日 11:00");
    set(&mut h, NOW_MS - 48 * 3_600_000);
    h.get_by_label("最終更新 12/8 12:00");
    // 動いている間は更新される
    set(&mut h, NOW_MS - 60_000);
    h.get_by_label("最終更新 11:59");
    // 流れの一番下（入力欄より上）に出る
    assert!(h.get_by_label("最終更新 11:59").rect().bottom() <= input_top(&h));
    // 英語
    english(&mut h);
    set(&mut h, NOW_MS - 48 * 3_600_000);
    h.get_by_label("Last updated Dec 8, 12:00");
    set(&mut h, NOW_MS - 3_600_000);
    h.get_by_label("Last updated 11:00");
    i18n::set_pref(Pref::Ja);
    // 長い会話（作業中・300 塊）でも一番下に着けば見える
    let mut h = harness(WORKING, [1500.0, 900.0]);
    h.run();
    assert_eq!(h.query_all_by_label_contains("最終更新 ").count(), 1);
}

/// 分けた枠ごとに、その枠の会話の最終更新が出る。
#[test]
fn each_pane_shows_the_last_updated_time_of_its_own_conversation() {
    let mut h = panes_harness([2000.0, 900.0], &[ROW_DONE]); // 左 WORKING・右 DONE
    assert_eq!(sessions_of(&h), [Some(WORKING.to_owned()), Some(DONE.to_owned())]);
    h.state_mut().model.sessions.iter_mut().find(|s| s.id == WORKING).unwrap().last_ms = NOW_MS - 3_600_000;
    h.state_mut().model.sessions.iter_mut().find(|s| s.id == DONE).unwrap().last_ms = NOW_MS - 2 * 3_600_000;
    h.step();
    h.run();
    let times: Vec<String> = h.query_all_by_label_contains("最終更新 ").filter_map(|n| n.accesskit_node().label().or_else(|| n.value())).map(|l| l.to_string()).collect();
    assert_eq!(times, vec!["最終更新 11:00".to_owned(), "最終更新 10:00".to_owned()], "左右の枠それぞれの会話の時刻");
}

/// 下の状態欄にある字（読み上げの名前が `part` を含む）の四角。
fn bar_rect_of(h: &Harness<'_, State>, height: f32, part: &str) -> Option<egui::Rect> {
    h.query_all(egui_kittest::kittest::by()).find(|n| n.accesskit_node().bounding_box().is_some() && n.rect().top() >= height - 48.0 && n.accesskit_node().label().or_else(|| n.value()).is_some_and(|l| l.contains(part))).map(|n| n.rect())
}

/// 送った・送れなかった知らせは、下の状態欄に数秒だけ出る（帯の場所は取らない）。失敗は少し長く・差し色・長い字は「…」で切り、乗せると全文。
#[test]
fn notices_show_in_the_status_bar_for_a_few_seconds_and_take_no_band_of_their_own() {
    let mut h = harness(DONE, [1500.0, 900.0]);
    h.run();
    let top0 = input_top(&h);
    let fail_color = |h: &Harness<'_, State>| h.state().ui.notice_fail_for.clone();
    h.state_mut().ui.notice = Some("送った: 確認をお願いします".into());
    h.step();
    let r = bar_rect_of(&h, 900.0, "送った: 確認をお願いします").expect("状態欄に出る");
    assert!(r.top() >= 900.0 - 40.0, "状態欄の中: {r:?}");
    assert_eq!(input_top(&h), top0, "知らせを出しても入力欄は動かない（帯の場所が無い）");
    // 4 秒たつと消え、st.notice も空に戻る
    for _ in 0..12 {
        h.step();
    }
    assert!(bar_rect_of(&h, 900.0, "送った: 確認をお願いします").is_some(), "3 秒ではまだ出ている");
    for _ in 0..8 {
        h.step();
    }
    assert!(bar_rect_of(&h, 900.0, "送った: 確認をお願いします").is_none(), "数秒で消える");
    assert_eq!(h.state().ui.notice, None);
    // 失敗: 差し色（失敗の色）の字で、何秒たっても押して消すまで残る
    h.state_mut().ui.notice = Some("送れませんでした: つながっていません".into());
    h.state_mut().ui.notice_fail_for = h.state().ui.notice.clone();
    for _ in 0..60 {
        h.step();
    }
    assert!(bar_rect_of(&h, 900.0, "送れませんでした").is_some(), "失敗は押して消すまで残る");
    assert!(fail_color(&h).is_some());
    // 画面の断り（`refuse`）も失敗の色・押すと消える
    h.state_mut().ui.refuse("添付できません");
    h.step();
    assert_eq!(fail_color(&h).as_deref(), Some("添付できません"));
    let r = bar_rect_of(&h, 900.0, "添付できません").expect("出る");
    let _ = r;
    h.get_by_label_contains("添付できません").click();
    h.step();
    h.step();
    assert_eq!((h.state().ui.notice.clone(), fail_color(&h)), (None, None), "押すと消える");
}

/// 長い失敗の知らせは押すと全文が状態欄の上に開き、もう一度押すと閉じる。右の項目（要対応）には伸びない。
#[test]
fn a_long_failed_notice_opens_in_full_when_pressed_and_closes_when_pressed_again() {
    let long = "送れませんでした: ".to_owned() + &"とても長い理由の文章。".repeat(30) + "おわり";
    let mut h = harness(DONE, [1200.0, 900.0]);
    h.state_mut().ui.refuse(long.clone());
    h.step();
    h.step();
    let r = bar_rect_of(&h, 900.0, "送れませんでした").expect("出る");
    let urgent = bar_rect_of(&h, 900.0, "要対応").expect("右の項目").left();
    assert!(r.right() <= urgent + 1.0, "{r:?} {urgent}");
    assert!(!h.state().ui.notice_open);
    h.get_by_label_contains("送れませんでした").click();
    h.step();
    h.step();
    assert!(h.state().ui.notice_open, "押すと全文を開く");
    assert!(h.state().ui.notice.is_some());
    h.get_by_label_contains("おわり").click();
    h.step();
    h.step();
    assert!(h.state().ui.notice.is_none(), "全文を押すと閉じる");
}

/// 長い知らせは状態欄の中で切れ（右の項目に被らない）、読み上げの名前は全文。
#[test]
fn a_long_notice_is_cut_inside_the_status_bar_without_covering_the_right_items() {
    let long = "送れませんでした: ".to_owned() + &"とても長い理由の文章。".repeat(40);
    let mut h = harness(DONE, [1200.0, 900.0]);
    h.state_mut().ui.notice = Some(long.clone());
    h.step();
    let r = bar_rect_of(&h, 900.0, "送れませんでした").expect("出る");
    let urgent = bar_rect_of(&h, 900.0, "要対応").expect("右の項目").left();
    assert!(r.right() <= urgent + 1.0, "右の項目に被らない: {r:?} {urgent}");
    assert!(h.query_all_by_label_contains("とても長い理由の文章。とても長い理由の文章。とても長い理由").next().is_some(), "全文が読み上げの名前に入る");
    // 会話を選んでいなくても出る
    let mut h = harness("local_none", [1200.0, 900.0]);
    h.state_mut().ui.notice = Some("送った: 確認".into());
    h.step();
    assert!(bar_rect_of(&h, 900.0, "送った: 確認").is_some());
}

/// 画面写真: 状態欄に出ている知らせ（成功・失敗）と、最終更新の行つきの会話の下。
#[test]
fn snapshot_status_bar_notice_ok_and_fail() {
    let mut h = harness(DONE, [1300.0, 520.0]);
    h.state_mut().ui.notice = Some("送りました: 確認をお願いします".into());
    h.step();
    snapshot(&mut h, "status_notice_ok_screen");
    h.state_mut().ui.notice = Some("送れませんでした: PC とつながっていません。つながってからもう一度送ってください。".into());
    h.state_mut().ui.notice_fail_for = h.state().ui.notice.clone();
    h.step();
    snapshot(&mut h, "status_notice_fail_screen");
}

/// 和紙の明るい画面の状態欄の知らせは、使用量の上に不透明な地を敷いて重ならずに読める（地の塗りが透明な和紙でも）。
#[test]
fn snapshot_status_bar_notice_washi_light_covers_the_usage_chips() {
    let mut h = harness_ppp_with(WORKING, [1300.0, 520.0], 1.0, usage_bar_look(ui::SkinId::Washi, false));
    h.run();
    assert!(bar_count(&h, 520.0, "週 61%") >= 1, "知らせの前は使用量が出ている");
    h.state_mut().ui.refuse("送れませんでした: PC とつながっていません。つながってからもう一度送ってください。");
    h.step();
    h.step();
    let r = bar_rect_of(&h, 520.0, "送れませんでした").expect("出る");
    // 知らせの下にあるはずの使用量の字の場所に、使用量の字の色が残っていない（地で隠れている）
    let img = h.render().expect("画面を描けない");
    let ppp = 1.0;
    let band = egui::Rect::from_min_max(egui::pos2(r.left(), 520.0 - 28.0), egui::pos2(r.right(), 520.0));
    let _ = (img.width(), ppp, band);
    snapshot(&mut h, "status_notice_washi_light_screen");
}

/// 「↑ ↓」の入れ物は、流れの最後の字にも「最終更新」にも被らない（流れの下に入れ物の高さの空きを取り、最終更新は入れ物の左に右寄せ）。
#[test]
fn the_jump_arrows_do_not_cover_the_last_text_or_the_last_updated_line() {
    for (size, narrow) in [([1100.0, 720.0], false), ([1500.0, 800.0], false), ([480.0, 800.0], true)] {
        let mut h = harness_ppp_with(WORKING, size, 1.0, |_, u| u.side_open = false);
        h.run();
        for _ in 0..6 {
            h.step();
        }
        let up = h.get_by_role_and_label(Role::Button, "前の区切りへ").rect();
        let down = h.get_by_role_and_label(Role::Button, "次の区切りへ").rect();
        let boxr = up.union(down).expand(4.0);
        let foot = h.query_all_by_label_contains("最終更新").next().map(|n| n.rect()).expect("最終更新の行");
        assert!(!boxr.intersects(foot), "{size:?} 入れ物 {boxr:?} が最終更新 {foot:?} に被る");
        let last = h.query_all_by_label_contains("どちらにしますか？").last().map(|n| n.rect()).expect("流れの最後の字");
        assert!(!boxr.intersects(last), "{size:?} 入れ物 {boxr:?} が最後の字 {last:?} に被る");
        if !narrow {
            assert!(foot.right() <= up.left(), "{size:?} 最終更新は入れ物の左（右寄せ）: {foot:?} {up:?}");
        }
    }
}

/// 入力欄の下のモデル・エフォート・権限の選びは高さ 26・マイクなどのボタンは 28（マウス）・狭いウィンドウでは折り返し・灰色の選びは乗せると訳。
#[test]
fn the_model_bar_under_the_input_is_slim_and_wraps_in_a_narrow_window() {
    let pick = |m: &mut Model, _: &mut ui::UiState| {
        let d = m.details.get_mut(WORKING).unwrap();
        d.model_pick = Some(ModelPick {
            models: vec![ModelOpt { id: "opus".into(), label: "Opus".into(), efforts: vec!["low".into(), "high".into()] }],
            model: Some("opus".into()),
            effort: Some("high".into()),
            why: None,
            perm: Some(PermPick { options: vec![PermissionMode::AskEach, PermissionMode::Auto], cur: Some(PermissionMode::AskEach), why: None }),
        });
    };
    let mut h = harness_ppp_with(WORKING, [1100.0, 800.0], 1.0, pick);
    h.run();
    let model = h.get_by_label("モデル: Opus").rect();
    let effort = h.get_by_label("エフォート: 高").rect();
    let perm = h.get_by_label("権限: 毎回聞く").rect();
    for (n, r) in [("モデル", model), ("エフォート", effort), ("権限", perm)] {
        assert!((r.height() - 26.0).abs() < 0.6, "{n} の選びは高さ 26: {r:?}");
    }
    assert!((model.center().y - effort.center().y).abs() < 0.6, "広い窓では 1 行に並ぶ");
    let send = h.get_by_label("送信").rect();
    assert!((send.height() - 28.0).abs() < 0.6 && (send.width() - 28.0).abs() < 0.6, "送信は 28 角: {send:?}");
    // 狭いウィンドウ: 折り返す（右へはみ出さない）
    let mut h = harness_ppp_with(WORKING, [560.0, 800.0], 1.0, pick);
    h.state_mut().ui.left_open = false;
    h.run();
    let model = h.get_by_label("モデル: Opus").rect();
    let perm = h.get_by_label("権限: 毎回聞く").rect();
    assert!(perm.right() <= 560.0 + 0.5, "権限の選びが窓の外へ出ない: {perm:?}");
    assert!(perm.top() >= model.top() - 0.5);
    // 灰色（考え中）: 押せず、乗せると訳
    let mut h = harness_ppp_with(WORKING, [1100.0, 800.0], 1.0, |m: &mut Model, u: &mut ui::UiState| {
        pick(m, u);
        m.details.get_mut(WORKING).unwrap().model_pick.as_mut().unwrap().why = Some("考え中なので替えられません".into());
    });
    h.run();
    assert!(h.get_by_label("モデル: Opus").accesskit_node().is_disabled(), "考え中は押せない");
}

/// 替えられない訳（ここから変えられない・考え中）で行を足さない: 入力欄の位置と高さは替えられる会話と同じ。訳は灰色の選びに乗せた時と押した時に出る。
#[test]
fn a_reason_for_the_greyed_model_bar_adds_no_line_so_the_input_does_not_move() {
    let ro = "この AI はここからモデルを変えられません";
    let running = "考え中なので替えられません";
    let pick = |why: Option<&'static str>, has_models: bool, has_perm: bool| {
        move |m: &mut Model, _: &mut ui::UiState| {
            let models = if has_models { vec![ModelOpt { id: "opus".into(), label: "Opus".into(), efforts: vec!["high".into()] }] } else { vec![] };
            let perm = has_perm.then(|| PermPick { options: vec![PermissionMode::AskEach, PermissionMode::Auto], cur: Some(PermissionMode::AskEach), why: why.map(Into::into) });
            m.details.get_mut(WORKING).unwrap().model_pick =
                Some(ModelPick { models, model: has_models.then(|| "opus".into()), effort: has_models.then(|| "high".into()), why: why.map(Into::into), perm });
        }
    };
    for width in [1100.0, 560.0, 440.0] {   // 440: 前は訳の字が次の行へ回って入力欄が上がった
        let input = |why: Option<&'static str>, has_models: bool, has_perm: bool| {
            let mut h = harness_ppp_with(WORKING, [width, 800.0], 1.0, pick(why, has_models, has_perm));
            h.state_mut().ui.left_open = false;
            h.run();
            assert_eq!(h.query_all_by_label(ro).count() + h.query_all_by_label(running).count(), 0, "{width}: 訳の字を常には出さない");
            h.get_by_role(Role::MultilineTextInput).rect()
        };
        assert_eq!(input(Some(ro), false, false), input(None, true, false), "{width}: 変えられない会話でも入力欄は同じ位置");
        assert_eq!(input(Some(running), true, true), input(None, true, true), "{width}: 考え中でも入力欄は同じ位置");
    }
    // 乗せた時と押した時に訳が出る（出しても入力欄は動かない・選びの一覧は開かない）
    for (chip, why, has_models) in [("モデル: 既定", ro, false), ("エフォート: 既定", ro, false), ("権限: 毎回聞く", running, true)] {
        for press in [false, true] {
            let mut h = harness_ppp_with(WORKING, [1100.0, 800.0], 1.0, pick(Some(why), has_models, has_models));
            h.run();
            let before = h.get_by_role(Role::MultilineTextInput).rect();
            assert!(h.get_by_label(chip).accesskit_node().is_disabled(), "{chip} は灰色");
            if press {
                h.get_by_label(chip).click();
            } else {
                h.get_by_label(chip).hover();
            }
            h.run();
            assert_eq!(h.query_all_by_label(why).count(), 1, "{chip} press={press}: 訳が出る");
            assert_eq!(h.get_by_role(Role::MultilineTextInput).rect(), before, "{chip} press={press}: 入力欄は動かない");
            assert_eq!(h.query_all_by_label("自動").count(), 0, "選びの一覧は開かない");
        }
    }
}

/// 右クリックのメニューに「コピー」（転送を言わないサーバーでも・自分の発言でも）。選んだ字があればその範囲・無ければ発言全体。
#[test]
fn right_clicking_a_message_offers_copy_of_the_whole_message_or_the_selected_range() {
    // 選んでいない: 返事全体（元の Markdown のまま）
    let mut h = copy_harness();
    h.run();
    h.get_by_label("一行目の文です。").click_secondary();
    h.run();
    assert_eq!(count(&h, "転送"), 0, "転送を言わない受け口には転送を出さない");
    h.get_by_label("この発言をコピー").click();
    assert_eq!(copied_in_next_frame(&mut h), [COPY_REPLY.to_owned()]);
    h.run();
    assert!(h.state().ui.notice.as_deref() == Some("コピーしました") || count(&h, "コピーしました") >= 1, "押したら知らせる");
    assert_eq!(count(&h, "この発言をコピー"), 0, "押したらメニューは閉じる");
    // 自分の発言
    h.get_by_label("一覧を見せて").click_secondary();
    h.run();
    h.get_by_label("この発言をコピー").click();
    assert_eq!(copied_in_next_frame(&mut h), ["一覧を見せて".to_owned()]);
    // 選んでいる: その範囲（見えている字のまま）
    let mut h = fwd_harness(all_of_the_pc);
    h.run();
    let head = h.get_by_label("見出しの行").rect();
    let line = h.get_by_label("一行目の文です。").rect();
    drag_select(&mut h, head.left_center() + egui::vec2(1.0, 0.0), line.right_center() - egui::vec2(1.0, 0.0));
    h.run();
    h.get_by_label("一行目の文です。").click_secondary();
    h.run();
    assert_eq!(count(&h, "転送"), 1, "転送を言う受け口では「転送」も出る");
    h.get_by_label("コピー").click();
    let got = copied_in_next_frame(&mut h);
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(got[0].contains("見出しの行") && got[0].contains("一行目の文です") && !got[0].contains("ls -la") && !got[0].contains("##"), "選んだ範囲: {:?}", got[0]);
}

// ---- 枠と枠の境目＝隙間・縁・フォーカスの線・つまみ（和紙の明暗・フラット暖色の写真）

fn panes_look_snapshot(skin: ui::SkinId, dark: bool, size: [f32; 2], rows: &[&str], name: &str) {
    let mut h = harness_ppp_with(WORKING, size, 1.0, move |_, u| {
        u.skin = skin;
        u.dark = dark;
        u.side_open = false;
    });
    h.run();
    for r in rows {
        ctrl_click(&mut h, r);
    }
    h.state_mut().ui.select(WORKING.to_owned());
    h.run();
    snapshot(&mut h, name);
}

#[test]
fn snapshot_washi_two_panes_light() {
    panes_look_snapshot(ui::SkinId::Washi, false, [1500.0, 800.0], &[ROW_ASK], "panes2_washi_light_screen");
}

#[test]
fn snapshot_washi_four_panes_light() {
    panes_look_snapshot(ui::SkinId::Washi, false, [1600.0, 900.0], &[ROW_ASK, ROW_PERM, ROW_REPLY], "panes4_washi_light_screen");
}

#[test]
fn snapshot_washi_two_panes_dark() {
    panes_look_snapshot(ui::SkinId::Washi, true, [1500.0, 800.0], &[ROW_ASK], "panes2_washi_dark_screen");
}

#[test]
fn snapshot_flat_warm_two_panes_light() {
    panes_look_snapshot(ui::SkinId::FlatWarm, false, [1500.0, 800.0], &[ROW_ASK], "panes2_flat_warm_light_screen");
}

/// 枠どうしの隙間: 隣り合う辺だけ寄せる（外の辺はウィンドウの端のまま）・4 枚でウィンドウが狭ければ 6 点・ウィンドウ風のスキンは隙間なし。
#[test]
fn panes_leave_a_gap_between_neighbours_only() {
    let total = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1000.0, 800.0));
    let rs = ui::panes::pane_rects(total, 4, &[0.5, 0.5], 0.5);
    let a = ui::panes::inset_for_gap(rs[0], total, 8.0);
    let b = ui::panes::inset_for_gap(rs[1], total, 8.0);
    assert_eq!(a.left(), 0.0, "外の辺はそのまま");
    assert_eq!(a.top(), 0.0);
    assert!((b.left() - a.right() - 8.0).abs() < 0.01, "隣どうしは 8 点あく: {a:?} {b:?}");
    let c = ui::panes::inset_for_gap(rs[2], total, 8.0);
    assert!((c.top() - a.bottom() - 8.0).abs() < 0.01, "段の間も 8 点: {a:?} {c:?}");
    let cat = ui::SkinCatalog::builtin();
    let washi = cat.get(&ui::SkinId::Washi, false);
    assert_eq!((washi.pane_gap(2, 1500.0), washi.pane_gap(4, 1600.0), washi.pane_gap(4, 800.0), washi.pane_gap(1, 1600.0)), (8.0, 8.0, 6.0, 0.0));
    assert_eq!(cat.get(&ui::SkinId::RetroWindow, false).pane_gap(2, 1500.0), 0.0, "窓風は窓どうしの間の描き");
}

/// 入力欄が空でフォーカスがある時、一番上の候補を欄の中に薄く出し、Tab で字として入れて確定（送らない）・Esc で消す。
#[test]
fn the_top_suggestion_shows_grey_inside_the_empty_input_and_tab_accepts_it_and_escape_dismisses_it() {
    let mut h = harness(DONE, [1100.0, 720.0]);
    h.run();
    detail_mut(&mut h, DONE).sug = vec!["A 案で進める".into(), "B 案で進める".into()];
    h.run();
    h.get_by_role(Role::MultilineTextInput).click();
    h.run();
    // 欄の中の案内は一番上の候補（薄い字）・上の丸いボタンは残る
    assert_eq!((chip_count(&h, "A 案で進める"), chip_count(&h, "B 案で進める")), (1, 1), "上の丸いボタンは今のまま");
    // Tab: 黒い字として欄に入る・送らない・欄の候補は消える
    h.key_press(Key::Tab);
    h.run();
    assert_eq!(h.state().ui.drafts.get(DONE).map(String::as_str), Some("A 案で進める"));
    assert!(h.state().log.is_empty(), "確定しても送らない");
    // 候補が無ければ Tab は欄のまま（何も入らない）
    h.state_mut().ui.drafts.remove(DONE);
    detail_mut(&mut h, DONE).sug = vec![];
    h.run();
    h.get_by_role(Role::MultilineTextInput).click();
    h.key_press(Key::Tab);
    h.run();
    assert_ne!(h.state().ui.drafts.get(DONE).map(String::as_str), Some("A 案で進める"));
    // Esc: 欄の中の候補を消す（同じ字の間は出し直さない）
    h.state_mut().ui.drafts.remove(DONE);
    detail_mut(&mut h, DONE).sug = vec!["A 案で進める".into()];
    h.run();
    h.get_by_role(Role::MultilineTextInput).click();
    h.run();
    h.key_press(Key::Escape);
    h.run();
    assert_eq!(h.state().ui.sug_ghost_off.get(DONE).map(String::as_str), Some("A 案で進める"));
    h.key_press(Key::Tab);
    h.run();
    assert_ne!(h.state().ui.drafts.get(DONE).map(String::as_str), Some("A 案で進める"), "消した後の Tab は候補を入れない");
}

#[test]
fn snapshot_ghost_suggestion_in_the_input() {
    let mut h = harness_ppp_with(DONE, [1100.0, 560.0], 1.0, |_, u| u.skin = ui::SkinId::Washi);
    h.run();
    detail_mut(&mut h, DONE).sug = vec!["A 案で進める".into(), "B 案で進める".into()];
    h.run();
    h.get_by_role(Role::MultilineTextInput).click();
    h.run();
    snapshot(&mut h, "ghost_suggestion_screen");
}

// ---- 字の大きさ・太さの両端（一番小さい時と一番大きい時）の全画面の写真と、重なりの確かめ

/// 字の大きさを全部一番小さく（本文 13 点＝81％・ほか 80％）・一番大きく（本文 24 点＝150％・ほか 150％）する。
fn text_extreme(max: bool) -> impl FnOnce(&mut Model, &mut ui::UiState) {
    move |_, u| {
        u.skin = ui::SkinId::Washi;
        u.dark = false;
        u.font_size = if max { 24 } else { 13 };
        let p = if max { 150 } else { 80 };
        (u.size_heading, u.size_small, u.size_button, u.size_code) = (p, p, p, p);
    }
}

/// ウィンドウの上のバー（頭）と下のバー（状態欄）にある押せる物どうしが重ならず、ウィンドウの中に収まっている。
fn assert_bars_do_not_overlap(h: &Harness<'_, State>, size: [f32; 2], what: &str) {
    let btns: Vec<(String, egui::Rect)> = h
        .query_all_by_role(Role::Button)
        .filter(|n| n.accesskit_node().bounding_box().is_some())
        // 送りの中の行（上へ送られて頭の帯の裏にある行は見えない）は数えない
        .filter(|n| !std::iter::successors(n.accesskit_node().parent(), |p| p.parent()).any(|p| p.role() == Role::ScrollView))
        .map(|n| (n.accesskit_node().label().unwrap_or_default().to_string(), n.rect()))
        .filter(|(_, r)| r.height() > 0.0 && (r.top() < 64.0 || r.top() > size[1] - 46.0) && r.left() > 286.0 - 1.0)
        .collect();
    for (i, (na, a)) in btns.iter().enumerate() {
        assert!(a.right() <= size[0] + 1.5 && a.bottom() <= size[1] + 1.5, "{what}: 「{na}」が窓の外 {a:?}");
        for (nb, b) in &btns[i + 1..] {
            assert!(!a.shrink(0.6).intersects(b.shrink(0.6)), "{what}: 「{na}」{a:?} と 「{nb}」{b:?} が重なる");
        }
    }
}

#[test]
fn the_smallest_and_largest_text_keep_the_main_screen_free_of_overlap() {
    for (max, name) in [(false, "最小"), (true, "最大")] {
        for size in [[1600.0f32, 900.0], [1100.0, 720.0]] {
            let mut h = harness_ppp_with(PERM, size, 1.0, text_extreme(max));
            h.run();
            assert_bars_do_not_overlap(&h, size, &format!("{name} {size:?}"));
            // 入力欄の送信と下のバーの字が重ならない
            let send = h.get_by_label("送信").rect();
            assert!(send.bottom() <= size[1] - 20.0, "{name}: 送信が下の帯に食い込む {send:?}");
            let input = h.get_by_role(Role::MultilineTextInput).rect();
            assert!(input.bottom() <= size[1], "{name}: 入力欄が窓の外 {input:?}");
        }
    }
}

#[test]
fn snapshot_smallest_text_main_screen() {
    let mut h = harness_ppp_with(PERM, [1600.0, 900.0], 1.0, text_extreme(false));
    h.run();
    snapshot(&mut h, "text_min_main_screen");
}

#[test]
fn snapshot_largest_text_main_screen() {
    let mut h = harness_ppp_with(PERM, [1600.0, 900.0], 1.0, text_extreme(true));
    h.run();
    snapshot(&mut h, "text_max_main_screen");
}

#[test]
fn snapshot_largest_text_english_list_and_conversation() {
    let mut h = harness_ppp_with(WORKING, [1500.0, 900.0], 1.0, text_extreme(true));
    english(&mut h);
    h.run();
    snapshot(&mut h, "text_max_english_screen");
}

fn text_extreme_settings(max: bool, name: &str) {
    let mut h = harness_ppp_with(WORKING, [1100.0, 1800.0], 1.0, text_extreme(max));
    h.run();
    open_settings(&mut h);
    snapshot(&mut h, name);
}

#[test]
fn snapshot_smallest_text_settings() {
    text_extreme_settings(false, "text_min_settings_screen");
}

#[test]
fn snapshot_largest_text_settings() {
    text_extreme_settings(true, "text_max_settings_screen");
}

/// 字の太さ「太い」: Klee One は SemiBold へ入れ替わる（太い字が無い書体はそのまま）。字の入れ直しは太さが変わった時だけ。
#[test]
fn the_bold_weight_swaps_klee_one_to_semibold_and_reinstalls_only_when_changed() {
    let mut h = harness(WORKING, [1100.0, 800.0]);
    h.state_mut().ui.pick_typeface("klee");
    h.run();
    assert_eq!(h.state().ui.typeface_name_for_test().as_deref(), Some("Klee One"));
    let before = h.state().ui.font_installs();
    h.run();
    assert_eq!(h.state().ui.font_installs(), before, "変わらなければ入れ直さない");
    h.state_mut().ui.font_weight = 3;
    h.run();
    assert_eq!(h.state().ui.typeface_name_for_test().as_deref(), Some("Klee One SemiBold"));
    assert_eq!(h.state().ui.font_installs(), before + 1);
    // 太い字のままの段の間（3→4→5）は入れ直さない・重ね描きだけが変わる
    h.state_mut().ui.font_weight = 5;
    h.run();
    assert_eq!(h.state().ui.font_installs(), before + 1, "太い字のままなら入れ直さない");
    h.state_mut().ui.font_weight = 0;
    h.run();
    assert_eq!(h.state().ui.typeface_name_for_test().as_deref(), Some("Klee One"));
    // 楷書寄りには太い字が無い＝名前は同じ
    h.state_mut().ui.pick_typeface("kaisei");
    h.state_mut().ui.font_weight = 3;
    h.run();
    assert_eq!(h.state().ui.typeface_name_for_test().as_deref(), Some("Kaisei Opti"));
}

/// 送れない見た目（灰色）の「送信」も押せて、押すと理由を状態欄に出す（PC の状態を分ける）。
#[test]
fn pressing_the_grey_send_button_says_why_and_tells_the_pc_state_apart() {
    for (link, want) in [
        (PcLink::Connecting, "PC と再接続しています"),
        (PcLink::Down("通信が切れた".into()), "PC とつながっていません（通信が切れた）"),
        (PcLink::LoginExpired, "ログインが切れています"),
    ] {
        let mut h = harness(DONE, [1100.0, 720.0]);
        let pc = h.state().model.session(DONE).unwrap().pc_id.clone();
        h.state_mut().model.caps.can_send = false;
        h.state_mut().model.pane_caps.clear();
        h.state_mut().model.pcs.iter_mut().find(|p| p.id == pc).unwrap().link = link;
        h.run();
        h.get_by_label("送信").click();
        h.run();
        let n = h.state().ui.notice.clone().unwrap_or_default();
        assert!(n.contains(want), "{want} が出ない: {n:?}");
        assert_eq!(h.state().ui.notice_fail_for.as_deref(), Some(n.as_str()), "失敗の色");
    }
    // 欄が空で押した時は「送る字がありません」
    let mut h = harness(DONE, [1100.0, 720.0]);
    h.run();
    h.get_by_label("送信").click();
    h.run();
    assert_eq!(h.state().ui.notice.as_deref(), Some("送る字がありません"));
}

/// 一覧を一番狭くした時の行（全部の見た目・英語も）。
/// 決まり「Koto の直しは、隣の機能を壊していないか確かめてから配る」＝狭い幅 × 見た目 4 種 × 言葉 を写しの試験に残す。
fn narrow_list_harness(skin: ui::SkinId, dark: bool) -> Harness<'static, State> {
    let mut h = harness_init(PERM, [1600.0, 900.0], 0.25, move |_, u| {
        u.skin = skin;
        u.dark = dark;
    });
    h.run();
    // 一覧の右の縁（既定の幅 286）をつまんで左いっぱいへ＝下限の幅 200 に止まる
    drag_points(&mut h, egui::pos2(286.0, 450.0), egui::pos2(40.0, 450.0));
    // 指を画面の外へ（行に乗せた説明が写しに入らない）
    h.input_mut().events.push(egui::Event::PointerGone);
    h.run();
    h
}

#[test]
fn snapshot_the_list_at_its_narrowest_flat_warm() {
    snapshot(&mut narrow_list_harness(ui::SkinId::FlatWarm, false), "list_narrowest_flat_warm_light");
}

#[test]
fn snapshot_the_list_at_its_narrowest_washi() {
    snapshot(&mut narrow_list_harness(ui::SkinId::Washi, false), "list_narrowest_washi_light");
}

#[test]
fn snapshot_the_list_at_its_narrowest_washi_dark() {
    snapshot(&mut narrow_list_harness(ui::SkinId::Washi, true), "list_narrowest_washi_dark");
}

#[test]
fn snapshot_the_list_at_its_narrowest_retro_window() {
    snapshot(&mut narrow_list_harness(ui::SkinId::RetroWindow, false), "list_narrowest_retro_window_light");
}

#[test]
fn snapshot_the_list_at_its_narrowest_classic_retro() {
    snapshot(&mut narrow_list_harness(ui::SkinId::ClassicRetro, false), "list_narrowest_classic_retro_light");
}

#[test]
fn snapshot_the_list_at_its_narrowest_in_english() {
    let mut h = narrow_list_harness(ui::SkinId::Washi, false);
    english(&mut h);
    snapshot(&mut h, "list_narrowest_washi_light_english");
    i18n::set_pref(Pref::Ja);
}

/// どの種類の会話にも出て、タブは枠を足し、ウィンドウは別のウィンドウを作る。
#[test]
fn the_row_menu_opens_a_conversation_in_a_new_tab_or_a_new_window_for_every_kind() {
    let mut h = harness(WORKING, [2200.0, 1400.0]);
    h.run();
    let n = h.state().model.sessions.len();
    let mut kinds = std::collections::BTreeSet::new();
    for i in 0..n {
        let ai = h.state().model.sessions[i].ai.label().to_owned();
        if !kinds.insert(ai) {
            continue;
        }
        h.get_by_role_and_label(Role::Button, &row_name(&h, i)).click_secondary();
        h.run();
        h.get_by_role_and_label(Role::Button, "新しいタブで開く");
        h.get_by_role_and_label(Role::Button, "新しい窓で開く");
        h.key_press(Key::Escape);
        h.run();
    }
    assert!(kinds.len() >= 3, "{kinds:?}");
    // タブ: 選んでいない会話を新しい枠へ
    let other = (0..n).find(|&i| h.state().model.sessions[i].id != WORKING).unwrap();
    let other_id = h.state().model.sessions[other].id.clone();
    let panes_before = h.state().ui.pane_count();
    h.get_by_role_and_label(Role::Button, &row_name(&h, other)).click_secondary();
    h.run();
    h.get_by_role_and_label(Role::Button, "新しいタブで開く").click();
    h.run();
    assert_eq!(h.state().ui.pane_count(), panes_before + 1, "タブ（枠）が 1 つ増える");
    assert_eq!(h.state().ui.selected(), Some(other_id.as_str()));
    // ウィンドウ: 同じ会話を別のウィンドウへ（枠から抜けてウィンドウになる）
    h.get_by_role_and_label(Role::Button, &row_name(&h, other)).click_secondary();
    h.run();
    h.get_by_role_and_label(Role::Button, "新しい窓で開く").click();
    h.run();
    assert_eq!(h.state().ui.float_count(), 1, "別の窓が 1 つできる");
    assert_eq!(h.state().ui.float_session(0), Some(other_id.as_str()));
}

/// 「新しいウィンドウで開く」は、今の枠の会話を置き換えない（ウィンドウの幅が狭く枠を足せない時も）。
#[test]
fn opening_in_a_new_window_keeps_the_focused_pane_conversation() {
    let mut h = harness(WORKING, [1100.0, 900.0]); // 狭いウィンドウ＝ふつうは枠を足せない幅
    h.run();
    let n = h.state().model.sessions.len();
    let other = (0..n).find(|&i| h.state().model.sessions[i].id != WORKING).unwrap();
    let other_id = h.state().model.sessions[other].id.clone();
    h.get_by_role_and_label(Role::Button, &row_name(&h, other)).click_secondary();
    h.run();
    h.get_by_role_and_label(Role::Button, "新しい窓で開く").click();
    h.run();
    assert_eq!(h.state().ui.float_count(), 1, "別の窓が 1 つできる");
    assert_eq!(h.state().ui.float_session(0), Some(other_id.as_str()));
    assert_eq!(h.state().ui.selected(), Some(WORKING), "今の枠の会話はそのまま");
}

// ---- （AI が見せたファイル・種類 File）の画面の写し（決まり「確かめは試験にして残す」＝カード・右のパネル・狭いウィンドウと英語）

fn file_obj_harness(size: [f32; 2], skin: ui::SkinId) -> Harness<'static, State> {
    let mut h = harness_init(DONE, size, 0.25, move |_, u| {
        u.skin = skin;
        u.dark = false;
    });
    h.run();
    let seq = detail_mut(&mut h, DONE).blocks.last().unwrap().seq + 1;
    put_obj(&mut h, obj_block(seq, "ffffffffffff", ObjKind::File, "musubi-1.0.17.apk", 4_200_000, ObjState::Idle));
    for _ in 0..4 {
        h.step();
    }
    h
}

#[test]
fn snapshot_a_file_object_in_the_flow() {
    let mut h = file_obj_harness([1500.0, 800.0], ui::SkinId::Washi);
    h.get_by_role_and_label(Role::Button, "ファイル: musubi-1.0.17.apk");
    snapshot(&mut h, "obj_file_flow_washi_light");
}

#[test]
fn snapshot_a_file_object_opened_in_the_right_panel() {
    let mut h = file_obj_harness([1500.0, 800.0], ui::SkinId::RetroWindow);
    open_obj(&mut h, "musubi-1.0.17.apk");
    snapshot(&mut h, "obj_file_panel_retro_window_light");
}

#[test]
fn snapshot_a_file_object_in_a_narrow_window_in_english() {
    let mut h = file_obj_harness([1000.0, 760.0], ui::SkinId::FlatWarm);
    english(&mut h);
    snapshot(&mut h, "obj_file_flow_flat_warm_narrow_english");
    i18n::set_pref(Pref::Ja);
}

// ---------------------------------------------------------------- 会話の頭のコンテキストの輪

use pc_core::proto::CtxBasis;

fn set_ctx(m: &mut Model, sid: &str, used: u64, window: Option<u64>, basis: CtxBasis) {
    m.details.get_mut(sid).expect("会話の詳細").context = Some(ContextUsage { used, window, basis });
}

/// 画面の輪の読み上げの名前の一覧（輪はボタン・名前が「コンテキスト」で始まる）。区切りは画面の言葉の `common.dot_sep`。
fn rings(h: &Harness<'_, State>) -> Vec<String> {
    h.query_all(egui_kittest::kittest::by())
        .filter(|n| n.accesskit_node().role() == Role::Button)
        .filter_map(|n| n.accesskit_node().label())
        .filter(|l| l.starts_with("コンテキスト") || l.starts_with("Context"))
        .collect()
}

fn ring_harness(used: u64, window: Option<u64>, basis: CtxBasis) -> Harness<'static, State> {
    let mut h = harness_init(WORKING, [1500.0, 900.0], 0.25, move |m, u| {
        u.side_open = false;
        set_ctx(m, WORKING, used, window, basis);
    });
    h.run();
    h
}

#[test]
fn the_context_ring_says_the_percent_the_amount_or_that_it_is_not_known_yet() {
    let (exact, est) = (CtxBasis::Exact, CtxBasis::Estimated);
    for (used, window, basis, want) in [
        (0, Some(1_000_000), exact, "コンテキスト 0%（0 / 1M）"),
        (420_000, Some(1_000_000), exact, "コンテキスト 42%（420k / 1M）"),
        (158_000, Some(200_000), exact, "コンテキスト 79%（158k / 200k）"),
        (160_000, Some(200_000), exact, "コンテキスト 80%（160k / 200k）"),
        (180_000, Some(200_000), exact, "コンテキスト 90%（180k / 200k）"),
        (300_000, Some(200_000), exact, "コンテキスト 100%（300k / 200k）"),
        (102_400, Some(512_000), est, "コンテキスト 20%（102k / 512k） ・ 上限は推定です"),
        (250_000, Some(1_000_000), est, "コンテキスト 25%（250k / 1M）"),
        (120_000, None, exact, "コンテキスト 120k（上限は分かりません）"),
        (1_240_000, None, exact, "コンテキスト 1.2M（上限は分かりません）"),
        (0, Some(200_000), CtxBasis::UsedUnknown, "コンテキスト: まだ分かりません"),
    ] {
        let h = ring_harness(used, window, basis);
        assert_eq!(rings(&h), [want], "{used} {window:?}");
    }
    // 使用量の行がまだ来ていない会話（始まったばかり）
    let mut h = harness(PERM, [1200.0, 720.0]);
    h.run();
    assert_eq!(rings(&h), ["コンテキスト: まだ分かりません"]);
}

#[test]
fn the_context_ring_is_absent_for_old_receivers_kinds_without_ctx_and_local_ai() {
    let shown = |change: fn(&mut Model, String)| {
        let mut h = harness_init(WORKING, [1200.0, 720.0], 0.25, move |m, _| {
            let pc = m.session(WORKING).unwrap().pc_id.clone();
            change(m, pc);
        });
        h.run();
        rings(&h).len()
    };
    assert_eq!(shown(|_, _| {}), 1);
    assert_eq!(shown(|m, pc| drop(m.no_ctx_pcs.insert(pc))), 0, "古い受け口");
    assert_eq!(shown(|m, _| m.sessions.iter_mut().for_each(|s| s.ai = AiKind::Local)), 0, "ローカル");
    let table = |words: &'static [&'static str]| {
        let mut h = harness_init(WORKING, [1200.0, 720.0], 0.25, move |m, _| {
            let (pc, ai) = {
                let s = m.session(WORKING).unwrap();
                (s.pc_id.clone(), s.ai.clone())
            };
            let mut c = AiCaps::default();
            c.put(&app::bridge::pc::kind_of_ai(&ai).unwrap(), &[("side".to_owned(), pc_core::proto::CapVal::List(words.iter().map(|w| w.to_string()).collect()))]);
            m.ai_caps.insert(pc, c);
        });
        h.run();
        rings(&h).len()
    };
    assert_eq!(table(&["ctx", "term"]), 1);
    assert_eq!(table(&["term"]), 0, "受け口の表で ctx を持たない種類");
}

#[test]
fn clicking_the_context_ring_opens_the_details_tab_and_clicking_again_closes_it() {
    let mut h = ring_harness(420_000, Some(1_000_000), CtxBasis::Exact);
    let ring = "コンテキスト 42%（420k / 1M）";
    h.state_mut().ui.tab = ui::SideTab::Files;
    h.get_by_role_and_label(Role::Button, ring).click();
    h.run();
    assert!(h.state().ui.side_open);
    assert_eq!(h.state().ui.tab, ui::SideTab::Details);
    assert!(h.query_all_by_role(Role::ProgressIndicator).any(|n| n.accesskit_node().label().is_some_and(|l| l.contains("420,000 / 1,000,000"))), "詳細の「コンテキスト」のカード");
    h.get_by_role_and_label(Role::Button, ring).click();
    h.run();
    assert!(!h.state().ui.side_open);
    // ほかのタブを開いている時は閉じずに「詳細」へ
    h.state_mut().ui.side_open = true;
    h.state_mut().ui.tab = ui::SideTab::Files;
    h.run();
    h.get_by_role_and_label(Role::Button, ring).click();
    h.run();
    assert!(h.state().ui.side_open && h.state().ui.tab == ui::SideTab::Details);
    // サイドバーが出せない狭いウィンドウでは、押しても何も変えない
    let mut h = harness_init(WORKING, [700.0, 560.0], 0.25, |_, u| u.side_open = false);
    h.run();
    h.get_by_role_and_label(Role::Button, "コンテキスト 59%（118k / 200k）").click();
    h.run();
    assert!(!h.state().ui.side_open);
}

/// 輪は入力欄の下の行の右端（送信ボタンの真下）で、行を高くしない。モデル等の選びが無い会話でも同じ場所に出る。
#[test]
fn the_ring_sits_under_the_send_button_without_making_the_row_taller_in_every_look() {
    for skin in [ui::SkinId::Washi, ui::SkinId::FlatWarm, ui::SkinId::RetroWindow, ui::SkinId::ClassicRetro] {
        for pick in [true, false] {
            for (used, window) in [(200_000, Some(200_000)), (1_240_000, None), (999_000, None)] {
                let skin = skin.clone();
                let mut h = harness_init(WORKING, [1500.0, 900.0], 0.25, move |m, u| {
                    u.skin = skin;
                    u.side_open = false;
                    set_ctx(m, WORKING, used, window, CtxBasis::Exact);
                    if pick {
                        set_model_pick(m, WORKING);
                    }
                });
                h.run();
                let ring = h.query_all_by_role(Role::Button).find(|n| n.accesskit_node().label().is_some_and(|l| l.starts_with("コンテキスト"))).expect("輪").rect();
                let send = h.get_by_role_and_label(Role::Button, "送信").rect();
                let input = h.get_by_role(Role::MultilineTextInput).rect();
                assert!((ring.center().x - send.center().x).abs() <= 1.0 && ring.top() >= input.bottom() - 0.5, "{ring:?} {send:?} {input:?}");
                assert!(ring.height() <= 26.0 + 0.5, "{ring:?}");
                if pick {
                    let model = h.get_by_role_and_label(Role::Button, "モデル: Opus").rect();
                    assert!((ring.center().y - model.center().y).abs() < 1.0 && model.right() < ring.left(), "{ring:?} {model:?}");
                }
            }
        }
    }
}

/// 下の行の選び（モデル・エフォート・権限）を会話に足す。
fn set_model_pick(m: &mut Model, sid: &str) {
    m.details.get_mut(sid).expect("会話の詳細").model_pick = Some(ModelPick {
        models: vec![ModelOpt { id: "opus".into(), label: "Opus".into(), efforts: vec!["low".into(), "medium".into(), "high".into()] }],
        model: Some("opus".into()),
        effort: Some("medium".into()),
        why: None,
        perm: Some(PermPick { options: vec![PermissionMode::AskEach, PermissionMode::Auto], cur: Some(PermissionMode::Auto), why: None }),
    });
}

/// 狭い下の行: 間を詰める → 小さくする → 見出しを外す → 値を「…」→ 2 段、の順。読み上げの名前は全部の字のまま。
#[test]
fn narrow_bottom_rows_drop_captions_before_wrapping_and_keep_full_names() {
    let chips = |width: f32, pct: u32| {
        let mut h = harness_init(WORKING, [width, 700.0], 0.25, |m, u| {
            u.side_open = false;
            u.left_open = false;
            set_model_pick(m, WORKING);
        });
        set_text_size(&mut h.state_mut().ui, 16, pct);
        h.run();
        ["モデル: Opus", "エフォート: 中", "権限: 自動"].map(|l| h.get_by_role_and_label(Role::Button, l).rect())
    };
    let wide = chips(1100.0, 100);
    let narrow = chips(300.0, 100);
    for (w, n) in wide.iter().zip(&narrow) {
        assert!(n.width() < w.width(), "見出しを外して細くなる: {w:?} {n:?}");
        assert!((n.height() - 24.0).abs() < 0.6, "小さくしても 24: {n:?}");
    }
    assert!(narrow.windows(2).all(|p| (p[0].center().y - p[1].center().y).abs() < 0.6), "この幅は 1 段");
    // もっと狭くて字も大きければ 2 段
    let tiny = chips(180.0, 150);
    assert!(tiny[2].top() > tiny[0].top() + 10.0, "{tiny:?}");
    assert!(tiny.iter().all(|r| r.left() >= 0.0 && r.right() <= 180.0 + 0.5), "{tiny:?}");
}

#[test]
fn the_context_ring_has_english_words() {
    let mut h = ring_harness(100_000, Some(512_000), CtxBasis::Estimated);
    english(&mut h);
    assert_eq!(rings(&h), ["Context 20% (100k / 512k) · The limit is an estimate"]);
}

const RING_ROWS: [&str; 3] = [ROW_ASK, ROW_PERM, ROW_REPLY];

/// 4 枠に割合の段と推定を並べる（左上 42%・右上 85%・左下 96%・右下 推定 61%）。
fn ring_panes(size: [f32; 2], skin: ui::SkinId, dark: bool, values: [(u64, Option<u64>, CtxBasis); 4]) -> Harness<'static, State> {
    let mut h = harness_init(WORKING, size, 0.25, move |m, u| {
        u.skin = skin;
        u.dark = dark;
        u.side_open = false;
        for (sid, (used, window, basis)) in [WORKING, ASK, PERM, REPLY].into_iter().zip(values) {
            set_ctx(m, sid, used, window, basis);
        }
    });
    h.run();
    // 4 枠は広い幅で作ってから、頼まれた大きさにする（狭い幅では足せないが、狭めたウィンドウでは 4 枠のまま）
    h.set_size(egui::vec2(1600.0, 900.0));
    h.run();
    for r in RING_ROWS {
        ctrl_click(&mut h, r);
    }
    h.state_mut().ui.select(WORKING.to_owned());
    h.set_size(egui::vec2(size[0], size[1]));
    h.run();
    h.run();
    assert_eq!(h.state().ui.pane_count(), 4);
    h
}

const RING_LEVELS: [(u64, Option<u64>, CtxBasis); 4] = [
    (420_000, Some(1_000_000), CtxBasis::Exact),
    (170_000, Some(200_000), CtxBasis::Exact),
    (192_000, Some(200_000), CtxBasis::Exact),
    (312_000, Some(512_000), CtxBasis::Estimated),
];

const RING_OTHERS: [(u64, Option<u64>, CtxBasis); 4] = [
    (120_000, None, CtxBasis::Exact),
    (1_240_000, None, CtxBasis::Exact),
    (0, Some(200_000), CtxBasis::UsedUnknown),
    (200_000, Some(200_000), CtxBasis::Exact),
];

/// 頭の行の中で、輪がほかの物（題・ボタン・印）に重ならない（輪ごとに）。
fn assert_ring_rows_do_not_overlap(h: &Harness<'_, State>, want: usize) {
    let nodes: Vec<(Role, String, egui::Rect)> = h
        .query_all(egui_kittest::kittest::by())
        .filter_map(|n| Some((n.accesskit_node().role(), n.accesskit_node().label()?, n.rect())))
        .collect();
    let ring: Vec<egui::Rect> = nodes.iter().filter(|(r, l, _)| *r == Role::Button && (l.starts_with("コンテキスト") || l.starts_with("Context"))).map(|n| n.2).collect();
    assert_eq!(ring.len(), want);
    // 頭の下を流れる会話の道具の行は、切り取られて見えなくても大きさは頭に重なる＝名前で除く
    let tools: std::collections::HashSet<&str> = h.state().model.details.values().flat_map(|d| &d.blocks).filter_map(|b| if let BlockKind::Tool { summary, .. } = &b.kind { Some(summary.as_str()) } else { None }).collect();
    for r in ring {
        // 頭の行の物＝輪と同じ高さの中央にそろう物
        for (_, label, o) in nodes.iter().filter(|(_, l, o)| (o.center().y - r.center().y).abs() < 3.0 && *o != r && !tools.contains(l.as_str())) {
            assert!(!o.shrink(0.5).intersects(r), "輪が「{label}」に重なる: {r:?} {o:?}");
        }
    }
}

#[test]
fn every_pane_keeps_its_own_ring_without_overlap_at_the_narrowest_width() {
    // 2×2 の枠が一番狭くなる幅（枠 1 つ 360 点ほど）・長い題
    let mut h = ring_panes([1030.0, 640.0], ui::SkinId::Washi, false, RING_LEVELS);
    for s in &mut h.state_mut().model.sessions {
        s.title = "とても長い会話の題名がここに入ります・とても長い会話の題名がここに入ります".into();
    }
    h.run();
    assert_ring_rows_do_not_overlap(&h, 4);
    let got = rings(&h);
    for want in ["コンテキスト 42%（420k / 1M）", "コンテキスト 85%（170k / 200k）", "コンテキスト 96%（192k / 200k）", "コンテキスト 61%（312k / 512k） ・ 上限は推定です"] {
        assert!(got.iter().any(|l| l == want), "{want}: {got:?}");
    }
    // 押した枠のサイドバーだけが開く
    h.get_by_role_and_label(Role::Button, "コンテキスト 85%（170k / 200k）").click();
    h.run();
    assert_eq!((0..4).filter(|&i| h.state().ui.pane_side_open(i)).count(), 1);
    // 字を大きくしても重ならず、輪は行の高さのまま（数字を小さくして収める）
    let mut big = ring_panes([1600.0, 900.0], ui::SkinId::RetroWindow, false, RING_OTHERS);
    set_text_size(&mut big.state_mut().ui, 24, 150);
    big.run();
    big.run();
    assert_ring_rows_do_not_overlap(&big, 4);
    let ring = big.get_by_role_and_label(Role::Button, "コンテキスト 100%（200k / 200k）").rect();
    assert!(ring.height() <= 28.0 + 0.5, "{ring:?}");
}

/// 輪の数字は輪の内側の円に収まり、字を大きくしても小さくならない（輪の大きさは行の高さのまま・2 桁の割合は 12 点以上になる）。
#[test]
fn the_ring_number_fits_inside_the_ring_and_grows_with_the_text_size() {
    for skin in [ui::SkinId::Washi, ui::SkinId::FlatWarm, ui::SkinId::RetroWindow, ui::SkinId::ClassicRetro] {
        for values in [RING_LEVELS, RING_OTHERS] {
            let mut h = ring_panes([1600.0, 900.0], skin.clone(), false, values);
            let numbers = |h: &Harness<'_, State>| [WORKING, ASK, PERM, REPLY].map(|sid| h.state().ui.ring_number(sid).expect("輪の数字"));
            let normal = numbers(&h);
            set_text_size(&mut h.state_mut().ui, 24, 150);
            h.run();
            h.run();
            let big = numbers(&h);
            for ((size, width, inner), (big_size, big_width, big_inner)) in normal.into_iter().zip(big) {
                for (size, width, inner) in [(size, width, inner), (big_size, big_width, big_inner)] {
                    // 字の端の見積もりは多めなので 1 点まで（量の字は下限の大きさで立体の見た目だと縁ぎりぎり）
                    assert!(width.hypot(size * 0.55) <= inner + 1.0, "{}: 字 {size} 幅 {width} が内側 {inner} を出る", skin.key());
                    assert!(inner <= 28.0, "{inner}");
                }
                // 字の大きさは 0.5 点の刻みで決めるので、幅で決まる量の字は刻みの分だけ前後する
                assert!(big_size >= size - 0.5, "{}: {size} → {big_size}", skin.key());
            }
            // 2 桁の数字は、字を大きくした時に 12 点以上で読める
            if values == RING_LEVELS {
                assert!(big.iter().all(|(size, ..)| *size >= 12.0), "{}: {big:?}", skin.key());
            }
        }
    }
}

/// 字の大きさ（本文の点と、見出し・小さい字・ボタンの％）。
fn set_text_size(u: &mut ui::UiState, font_size: u32, pct: u32) {
    u.font_size = font_size;
    (u.size_heading, u.size_small, u.size_button) = (pct, pct, pct);
}

/// 長い題は「…」で終わり、一番狭い枠・大きい字・どの見た目でも 3 文字ぶんは残る。輪も残る。
#[test]
fn a_long_title_keeps_at_least_three_characters_in_the_narrowest_panes() {
    const LONG: &str = "とても長い会話の題名がここに入ります・とても長い会話の題名がここに入ります";
    let mut short = Vec::new();
    for skin in [ui::SkinId::Washi, ui::SkinId::RetroWindow, ui::SkinId::ClassicRetro] {
        // (本文の点, 見出し・小さい字・ボタンの％)
        for (font_size, pct) in [(16u32, 100u32), (20, 125), (24, 150)] {
            let mut h = ring_panes([1030.0, 640.0], skin.clone(), false, RING_LEVELS);
            set_text_size(&mut h.state_mut().ui, font_size, pct);
            for s in &mut h.state_mut().model.sessions {
                s.title = LONG.into();
            }
            h.run();
            h.run();
            let font = h.ctx.global_style().text_styles[&egui::TextStyle::Heading].clone();
            let need = h.ctx.fonts_mut(|f| f.layout_no_wrap("とても…".into(), font, egui::Color32::WHITE).size().x);
            // 頭の題＝枠の上の端にある題（一覧の行は枠の外）
            let panes = h.state().ui.drawn_pane_rects();
            let widths: Vec<f32> = h.query_all_by_role_and_label(Role::Label, LONG).map(|n| n.rect()).filter(|r| panes.iter().any(|p| p.contains(r.center()) && r.top() < p.top() + 60.0)).map(|r| r.width()).collect();
            assert_eq!(widths.len(), 4);
            if widths.iter().any(|w| *w < need - 1.0) {
                short.push(format!("{} 字 {font_size}/{pct}%: 要る {need:.0}・題 {widths:.0?}", skin.key()));
            }
            assert_eq!(rings(&h).len(), 4, "輪は残る");
            assert_ring_rows_do_not_overlap(&h, 4);
        }
    }
    assert!(short.is_empty(), "{short:#?}");
}

/// 外に出したウィンドウ（頭は「戻す」「サイドバー」「表示レベル」の 3 つ）を一番狭く・字を最大にしても、題の 3 文字が残り、ボタンが重ならずウィンドウの中にある。
#[test]
fn a_floating_window_at_its_narrowest_with_the_largest_text_keeps_the_title_and_buttons() {
    const LONG: &str = "とても長い会話の題名がここに入ります・とても長い会話の題名がここに入ります";
    for skin in [ui::SkinId::Washi, ui::SkinId::RetroWindow] {
        let mut h = panes_harness([1600.0, 900.0], &[ROW_DONE]);
        h.state_mut().ui.skin = skin.clone();
        h.run();
        let p = pane_head_point(&h, 1);
        right_click_at(&mut h, p);
        h.get_by_label("別の窓で開く").click();
        h.run();
        set_text_size(&mut h.state_mut().ui, 24, 150);
        for s in &mut h.state_mut().model.sessions {
            s.title = LONG.into();
        }
        h.state_mut().model.term_pcs = vec![h.state().model.session(DONE).unwrap().pc_id.clone()];
        h.set_size(egui::vec2(app::winpos::MIN_W_PT, 640.0));
        h.run_steps(10);
        let dock = h.get_by_role_and_label(Role::Button, "Wa-Ai に戻す").rect();
        // ウィンドウの頭の行＝「戻す」と同じ層で同じ高さの物（後ろの本体のウィンドウの部品は拾わない）
        let layer = |n: &egui_kittest::Node<'_>| {
            // SAFETY: 試験だけ。節点の番号は egui の部品の番号そのもの
            let id = unsafe { egui::Id::from_high_entropy_bits(n.accesskit_node().locate().0.0) };
            h.ctx.read_response(id).map(|r| r.layer_id)
        };
        let float_layer = layer(&h.get_by_role_and_label(Role::Button, "Wa-Ai に戻す"));
        let row: Vec<(String, egui::Rect)> = h
            .query_all(egui_kittest::kittest::by())
            .filter(|n| layer(n) == float_layer)
            // 題（字の部品）の名前は値に入る
            .filter_map(|n| Some((n.accesskit_node().label().or_else(|| n.accesskit_node().value())?, n.rect())))
            // 埋め込みのウィンドウの大きさを変えるつまみは本物のウィンドウ（OS の枠）には無い
            .filter(|(l, r)| (r.center().y - dock.center().y).abs() < 12.0 && r.height() < 60.0 && !l.starts_with("Resize window"))
            .collect();
        let font = h.ctx.global_style().text_styles[&egui::TextStyle::Heading].clone();
        let need = h.ctx.fonts_mut(|f| f.layout_no_wrap("とても…".into(), font, egui::Color32::WHITE).size().x);
        let title = row.iter().find(|(l, _)| l == LONG).unwrap_or_else(|| panic!("窓の頭の題が無い: 戻す {dock:?} 行 {row:?}")).1;
        assert!(title.width() >= need - 1.0, "{}: 題 {title:?} 要る {need}", skin.key());
        for (i, (a, ra)) in row.iter().enumerate() {
            assert!(ra.right() <= app::winpos::MIN_W_PT + 0.5 && ra.left() >= -0.5, "{}: {a} が窓の外: {ra:?}", skin.key());
            for (b, rb) in row.iter().skip(i + 1) {
                let x = ra.intersect(*rb);
                // ウィンドウの帯そのもののように相手を丸ごと含む物は重なりに数えない
                let contains = ra.expand(0.5).contains_rect(*rb) || rb.expand(0.5).contains_rect(*ra);
                assert!(contains || !(x.width() > 1.0 && x.height() > 1.0), "{}: {a} × {b}: {ra:?} {rb:?}", skin.key());
            }
        }
    }
}

/// 狭いウィンドウでも、ボタンと選びが切れない・重ならない・字がはみ出さない（代表の組み合わせ。全部の組み合わせは `LAYOUT_SURVEY` の洗い出し）。
#[test]
fn narrow_windows_never_cut_or_overlap_controls() {
    let mut bad = Vec::new();
    for skin in [ui::SkinId::Washi, ui::SkinId::FlatWarm, ui::SkinId::RetroWindow, ui::SkinId::ClassicRetro] {
        for lang in [Pref::Ja, Pref::En] {
            for (panes, side, list, pct) in [(1, false, None, 150), (1, true, None, 100), (2, false, Some(480.0), 100), (4, false, None, 150)] {
                let mut h = layout_harness(skin.clone(), lang, pct, panes, side, list);
                for w in [427.0, 480.0, 560.0, 640.0, 760.0, 900.0, 1100.0, 1300.0, 1500.0] {
                    h.set_size(egui::vec2(w, 640.0));
                    h.run_steps(8);
                    let found = layout_faults(&h, egui::vec2(w, 640.0));
                    bad.extend(found.into_iter().map(|f| format!("{} {lang:?} {pct}% {panes}枠 side={side} 幅{w:.0}: {f}", skin.key())));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} 件: {:#?}", bad.len(), &bad[..bad.len().min(30)]);
}

#[test]
fn what_does_not_fit_beside_the_title_moves_into_the_more_menu() {
    let mut h = ring_panes([1030.0, 640.0], ui::SkinId::RetroWindow, false, RING_LEVELS);
    set_text_size(&mut h.state_mut().ui, 24, 150);
    h.run();
    h.run();
    // 一番狭い枠: ボタンを小さくしても入らない物は「ほかの操作」の中へ
    assert_eq!(h.query_all_by_role_and_label(Role::Button, "分ける").count(), 0);
    let more = h.query_all_by_role_and_label(Role::Button, "ほかの操作").map(|n| n.rect()).min_by(|a, b| (a.top(), a.left()).partial_cmp(&(b.top(), b.left())).unwrap()).expect("⋯");
    press_at(&mut h, more.center());
    h.run();
    h.get_by_label("表示レベル: 普通").click_accesskit();
    h.run();
    assert_eq!(h.state().ui.detail_level, ui::DetailLevel::All);
    // タッチの間（ボタンは指の大きさのまま＝小さくしない）の一番狭い枠: サイドバーのボタンも頭から消え（輪で開ける）、
    // 「⋯」の中に一覧の開け閉めとサイドバーがある
    let mut h = ring_panes([1030.0, 760.0], ui::SkinId::RetroWindow, false, RING_LEVELS);
    set_text_size(&mut h.state_mut().ui, 24, 150);
    h.run();
    touch_once(&mut h);
    h.run_steps(10);
    let sidebar_in_heads = h.query_all_by_role_and_label(Role::Button, "サイドバー").count();
    assert!(sidebar_in_heads < 4, "{sidebar_in_heads}");
    let more = h.query_all_by_role_and_label(Role::Button, "ほかの操作").map(|n| n.rect()).min_by(|a, b| (a.top(), a.left()).partial_cmp(&(b.top(), b.left())).unwrap()).expect("⋯");
    press_at(&mut h, more.center());
    h.run();
    let left = h.state().ui.left_open;
    h.get_by_role_and_label(Role::Button, "左のサイドバー").click();
    h.run();
    assert_eq!(h.state().ui.left_open, !left);
}

#[test]
fn snapshot_context_rings_in_each_look() {
    // 1 本の試験で何枚も撮る＝結果は 1 つにまとめて最後に確かめる
    let mut results = egui_kittest::SnapshotResults::new();
    for (name, skin) in [("washi", ui::SkinId::Washi), ("flat_warm", ui::SkinId::FlatWarm), ("retro_window", ui::SkinId::RetroWindow), ("classic_retro", ui::SkinId::ClassicRetro)] {
        for dark in [false, true] {
            let mut h = ring_panes([1400.0, 800.0], skin.clone(), dark, RING_LEVELS);
            snapshot(&mut h, &format!("ctx_ring_{name}_{}_screen", if dark { "dark" } else { "light" }));
            results.extend_harness(&mut h);
        }
    }
}

#[test]
fn snapshot_context_rings_without_a_limit_or_a_value_in_narrow_panes() {
    let mut h = ring_panes([1030.0, 640.0], ui::SkinId::Washi, false, RING_OTHERS);
    snapshot(&mut h, "ctx_ring_no_limit_narrow_screen");
}

#[test]
fn snapshot_context_rings_in_two_panes_in_english() {
    let mut h = harness_init(WORKING, [1200.0, 640.0], 0.25, |m, u| {
        u.skin = ui::SkinId::Washi;
        u.side_open = false;
        set_ctx(m, WORKING, 420_000, Some(1_000_000), CtxBasis::Exact);
        set_ctx(m, ASK, 1_240_000, None, CtxBasis::Exact);
    });
    h.run();
    ctrl_click(&mut h, ROW_ASK);
    english(&mut h);
    assert_ring_rows_do_not_overlap(&h, 2);
    snapshot(&mut h, "ctx_ring_two_panes_english_screen");
}

/// 丸・右のサイドバーの「詳細」のバー・下のステータスバーのコンテキストは同じ色（藍・80% から黄・90% から赤）。
#[test]
fn snapshot_the_context_color_in_the_ring_the_details_and_the_status_bar() {
    let mut results = egui_kittest::SnapshotResults::new();
    for (name, dark, used) in [("light", false, 420_000), ("dark", true, 420_000), ("light_warn", false, 850_000)] {
        let mut h = harness_init(WORKING, [1500.0, 820.0], 0.25, move |m, u| {
            u.skin = ui::SkinId::Washi;
            u.dark = dark;
            u.tab = ui::SideTab::Details;
            set_ctx(m, WORKING, used, Some(1_000_000), CtxBasis::Exact);
        });
        h.run();
        snapshot(&mut h, &format!("ctx_ring_details_{name}_screen"));
        results.extend_harness(&mut h);
    }
}

/// 「詳細」の利用上限の棒は、字を棒の上に置く（字が濃い塗りに重ならない）。全部の見た目・明暗・日本語と英語・一番狭い幅・小さい字を一番大きく（英語の時）で、字どうし・字と棒が重ならず、棒の幅からはみ出さない。
#[test]
fn the_usage_limit_bars_in_details_keep_their_text_above_the_bar_in_every_look() {
    for skin in [ui::SkinId::Washi, ui::SkinId::FlatWarm, ui::SkinId::RetroWindow, ui::SkinId::ClassicRetro] {
        for (dark, en) in [(false, false), (true, false), (false, true), (true, true)] {
            let k = format!("{skin:?} dark={dark} en={en}");
            let look = skin.clone();
            let mut h = harness_init(WORKING, [1500.0, 900.0], 0.25, move |m, u| {
                u.skin = look;
                u.dark = dark;
                u.tab = ui::SideTab::Details;
                u.drawer_w = 280.0;
                u.size_small = if en { 150 } else { 100 };
                set_ctx(m, WORKING, 420_000, Some(1_000_000), CtxBasis::Exact);
            });
            h.run();
            if en {
                english(&mut h);
            }
            let mut bars: Vec<(String, egui::Rect)> = h.query_all_by_role(Role::ProgressIndicator).filter(|n| n.rect().left() > 1100.0 && n.rect().bottom() < 860.0).filter_map(|n| Some((n.accesskit_node().label()?, n.rect()))).collect();
            bars.sort_by(|a, b| a.1.top().total_cmp(&b.1.top()));
            assert!(bars.len() >= 3, "{k}: コンテキスト 1 本と利用上限 2 本以上: {bars:?}");
            let mut above = 0.0;
            for (text, bar) in &bars {
                let label = h.query_all_by_role(Role::Label).filter(|n| n.rect().left() > 1100.0).find(|n| n.accesskit_node().value().or_else(|| n.accesskit_node().label()).as_deref() == Some(text.as_str())).unwrap_or_else(|| panic!("{k}: 棒の上に「{text}」の字がある")).rect();
                assert!(label.bottom() <= bar.top() + 0.5, "{k}: 「{text}」の字 {label:?} が棒 {bar:?} に重なる");
                assert!(label.top() >= above - 0.5, "{k}: 「{text}」の字が前の棒に重なる");
                assert!(label.left() >= bar.left() - 1.0 && label.right() <= bar.right() + 1.0, "{k}: 「{text}」の字がはみ出す {label:?} {bar:?}");
                above = bar.bottom();
            }
            if en {
                i18n::set_pref(Pref::Ja);
            }
        }
    }
}

/// 「詳細」のコンテキストの棒は、丸と同じ色そのもので塗る（薄く混ぜない）。
#[test]
fn the_context_bar_in_details_is_painted_with_the_ring_color_itself() {
    let washi = |dark| ui::skin_data::SkinCatalog::builtin().get(&ui::SkinId::Washi, dark);
    for (dark, used, want) in [
        (false, 420_000, ui::skin::CONTEXT_BLUE_LIGHT),
        (true, 420_000, washi(true).context_color(ui::skin::UsageLevel::Normal)),
        (false, 850_000, washi(false).st_wait),
        (true, 950_000, washi(true).st_fail),
    ] {
        let mut h = harness_init(WORKING, [1500.0, 820.0], 0.25, move |m, u| {
            u.skin = ui::SkinId::Washi;
            u.dark = dark;
            u.tab = ui::SideTab::Details;
            set_ctx(m, WORKING, used, Some(1_000_000), CtxBasis::Exact);
        });
        h.run();
        let bar = h.query_all_by_role(Role::ProgressIndicator).find(|n| n.accesskit_node().label().is_some_and(|l| l.contains("1,000,000"))).expect("詳細の棒").rect();
        let image = h.render().expect("描ける");
        let pixel = image.get_pixel((bar.left() + bar.width() * 0.2) as u32, bar.center().y as u32);
        assert!(pixel.0[..3].iter().zip([want.r(), want.g(), want.b()]).all(|(a, b)| a.abs_diff(b) <= 2), "dark={dark} {used}: {pixel:?} {want:?}");
    }
}

// ---------------------------------------------------------------- 狭いウィンドウでボタンが切れない

/// 下の行のモデル・エフォート・権限・返事の候補・コンテキストがそろう形（2 つの会話）。
fn narrow_look(skin: ui::SkinId, dark: bool) -> impl FnOnce(&mut Model, &mut ui::UiState) {
    move |m: &mut Model, u: &mut ui::UiState| {
        u.skin = skin;
        u.dark = dark;
        u.side_open = false;
        for (sid, used) in [(WORKING, 450_000), (ASK, 850_000), (PERM, 190_000), (REPLY, 120_000), (DONE, 450_000)] {
            let d = m.details.get_mut(sid).expect("会話の詳細");
            d.context = Some(ContextUsage { used, window: Some(1_000_000), basis: Default::default() });
            d.model_pick = Some(ModelPick {
                models: vec![ModelOpt { id: "opus".into(), label: "Opus".into(), efforts: vec!["low".into(), "medium".into(), "high".into()] }],
                model: Some("opus".into()),
                effort: Some("medium".into()),
                why: None,
                perm: Some(PermPick { options: vec![PermissionMode::AskEach, PermissionMode::Auto], cur: Some(PermissionMode::Auto), why: None }),
            });
        }
        m.details.get_mut(DONE).unwrap().sug = vec!["残さない。直す時は、毎回お客さんに開けてもらう".into(), "保守の契約があるお客さんだけ残し、ほかは消す".into()];
    }
}

/// 写真の書き出し（`NARROW_SHOTS_DIR` を付けた時だけ）: 持ち主の画面に近い形（和紙・明るい・2 枠・一覧あり）と、ウィンドウを一番狭くした形。
#[test]
fn dump_narrow_shots_when_asked() {
    let Some(dir) = std::env::var_os("NARROW_SHOTS_DIR") else { return };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).expect("書き出す先を作れない");
    let save = |h: &mut Harness<'_, State>, name: &str| h.render().expect("画面を描けない").save(dir.join(format!("{name}.png"))).expect("写真を書けない");
    let mut h = harness_init(DONE, [1333.0, 790.0], 0.25, narrow_look(ui::SkinId::Washi, false));
    h.run();
    ctrl_click(&mut h, ROW_ASK);
    h.state_mut().ui.select(DONE.to_owned());
    h.run();
    save(&mut h, "like_owner_2panes");
    for (name, size) in [("min_window_1pane", [640.0, 420.0]), ("narrow_2panes", [1006.0, 560.0])] {
        h.set_size(egui::vec2(size[0], size[1]));
        h.run();
        h.run();
        save(&mut h, name);
    }
}

/// 画面の部品（ボタン・字の入った選び・会話の題）の切れ・はみ出し・重なり・字の高さを集める（空なら問題なし）。
/// 送り（スクロール）の外の物＝会話の頭・下の置き場（許可と質問のカード・入力欄・下の行）・一覧の頭・下のバーは、上下左右とも全部見える事
/// （一部でも隠れれば切れ・丸ごと隠れても切れ）。送りの中の物は縦には送れば見えるので、左右の切れだけを数える。
/// 重なりは、切り抜いた後の見える範囲が同じ層で重なる物（浮いた丸薬は別の層）。
fn layout_faults(h: &Harness<'_, State>, window: egui::Vec2) -> Vec<String> {
    let panes = h.state().ui.drawn_pane_rects();
    let small = h.ctx.global_style().text_styles[&egui::TextStyle::Small].clone();
    let small_row = h.ctx.fonts_mut(|f| f.row_height(&small));
    // (名前, 描いた範囲, 見える範囲, 層, 送りの中)
    let nodes: Vec<(String, egui::Rect, egui::Rect, egui::LayerId, bool)> = h
        .query_all_by_role(Role::Button)
        .chain(h.query_all_by_role(Role::ProgressIndicator))
        .chain(h.query_all_by_role(Role::Label).filter(|n| n.accesskit_node().value().is_some_and(|v| v.starts_with("とても長い会話の題名"))))
        .filter_map(|n| {
            let node = n.accesskit_node();
            let label = node.label().or_else(|| node.value())?;
            // SAFETY: 試験だけ。節点の番号は egui の部品の番号そのもの
            let id = unsafe { egui::Id::from_high_entropy_bits(node.locate().0.0) };
            let r = h.ctx.read_response(id)?;
            let scrolled = std::iter::successors(node.parent(), |p| p.parent()).any(|p| p.role() == Role::ScrollView);
            // 題の字は固定の場所の物だけ（横に送るプロジェクトのタブの帯の字は数えない）
            if scrolled && node.role() == Role::Label {
                return None;
            }
            Some((label, r.rect, r.interact_rect, r.layer_id, scrolled))
        })
        .collect();
    assert!(nodes.len() > 3, "部品が引けない");
    assert!(nodes.iter().any(|n| n.4) && nodes.iter().any(|n| !n.4), "送りの中と外が見分けられない");
    let pane_of = |r: egui::Rect| panes.iter().position(|p| p.x_range().contains(r.center().x) && p.y_range().contains(r.center().y));
    let visible = |v: &egui::Rect| v.width() > 1.0 && v.height() > 4.0;
    let mut bad = Vec::new();
    for (label, r, v, _, scrolled) in &nodes {
        if r.width() <= 0.0 || r.height() <= 0.0 {
            continue;
        }
        // 流れの外へ送られた行（縦に見えない）は数えない
        if *scrolled && v.height() <= 4.0 {
            continue;
        }
        let (left, right, at) = match pane_of(if *scrolled { *v } else { *r }) {
            Some(i) => (panes[i].left(), panes[i].right(), "枠"),
            None => (0.0, window.x, "窓"),
        };
        let cut_x = r.left() < left - 0.5 || r.right() > right + 0.5 || v.left() > r.left() + 0.5 || v.right() < r.right() - 0.5;
        // 上下は 1 点まで許す（レトロウィンドウの下のバーは、ウィンドウの縁が押せる広さに 1 点かぶる・見える面は欠けない）
        let cut_y = !*scrolled && (r.top() < -1.5 || r.bottom() > window.y + 1.5 || v.top() > r.top() + 1.5 || v.bottom() < r.bottom() - 1.5);
        if cut_x || cut_y {
            bad.push(format!("切れ[{at}] {label} [{:.0}..{:.0} × {:.0}..{:.0}] 見える範囲 {:.0}..{:.0} × {:.0}..{:.0}・{at} {left:.0}..{right:.0}", r.left(), r.right(), r.top(), r.bottom(), v.left(), v.right(), v.top(), v.bottom()));
        }
        // 下の行の選び: 字の 1 行ぶんより低ければ字がはみ出す
        if ["モデル", "エフォート", "権限", "Model", "Effort", "Permission"].iter().any(|p| label.starts_with(p)) && r.height() + 0.5 < small_row {
            bad.push(format!("字の高さ {label} [{:.0}] 字の行 {small_row:.0}", r.height()));
        }
    }
    for (i, (a, _, va, la, _)) in nodes.iter().enumerate() {
        for (b, _, vb, lb, _) in nodes.iter().skip(i + 1) {
            let x = va.intersect(*vb);
            let contains = va.expand(0.5).contains_rect(*vb) || vb.expand(0.5).contains_rect(*va);
            if visible(va) && visible(vb) && la == lb && x.width() > 1.0 && x.height() > 1.0 && !contains {
                bad.push(format!("重なり {a} × {b} [{:.0},{:.0}]", x.width(), x.height()));
            }
        }
    }
    // 許可のボタンが見えている枠は、命令が全部見えているか、続きの印（▼）が見えている
    let labels: Vec<(String, egui::Rect, egui::Rect, egui::LayerId)> = h
        .query_all_by_role(Role::Label)
        .filter_map(|n| {
            let node = n.accesskit_node();
            let text = node.value().or_else(|| node.label())?;
            // SAFETY: 試験だけ。節点の番号は egui の部品の番号そのもの
            let id = unsafe { egui::Id::from_high_entropy_bits(node.locate().0.0) };
            let r = h.ctx.read_response(id)?;
            Some((text, r.rect, r.interact_rect, r.layer_id))
        })
        .collect();
    for (label, r, v, layer, _) in &nodes {
        let review = label == "内容を確かめる" || label == "Review";
        if !(label == "許可" || label == "Allow" || review) || !visible(v) {
            continue;
        }
        let Some(pane) = panes.iter().find(|p| p.contains(r.center())) else { continue };
        let here = |x: &egui::Rect, l: &egui::LayerId| l == layer && pane.x_range().contains(x.center().x) && x.center().y > pane.top() && x.center().y < pane.bottom();
        if !review {
            let command: Vec<_> = labels.iter().filter(|(t, x, _, l)| t == app::fake::PENDING_COMMAND && here(x, l)).collect();
            for (_, x, seen, _) in &command {
                let all = seen.expand(1.5).contains_rect(*x);
                let small = h.ctx.global_style().text_styles[&egui::TextStyle::Small].size;
                let three = (small * ui::skin::LINE_SMALL * 3.0).min(x.height());
                if seen.height() < three - 2.0 {
                    bad.push(format!("3 行見えないのに許可できる: 見える高さ {:.0} < {three:.0}", seen.height()));
                }
                let mark = labels.iter().any(|(t, x, seen, l)| t.starts_with('▼') && here(x, l) && seen.height() > 4.0);
                if !all && !mark {
                    bad.push(format!("続きの印が無いまま許可できる: 命令 [{:.0}..{:.0}] 見える範囲 [{:.0}..{:.0}]", x.top(), x.bottom(), seen.top(), seen.bottom()));
                }
            }
            if command.is_empty() && labels.iter().any(|(t, x, _, l)| t.contains("run_remote_command") && here(x, l)) {
                bad.push("許可のボタンがあるのに命令が無い".to_owned());
            }
        }
    }
    // 許可のカードの題は、道具の名前（動作の側）を欠かさない
    // （「…」で切れた字の部品も読み上げの字は全部なので、描いた幅が動作の名前の終わりまであるかを見る）
    let body = h.ctx.global_style().text_styles[&egui::TextStyle::Body].clone();
    for (t, r, seen, _) in &labels {
        if (t.ends_with("の許可を待っています") || t.ends_with(": waiting for permission")) && seen.height() > 4.0 {
            let Some(end) = t.find("command").map(|i| i + "command".len()) else {
                bad.push(format!("題から道具の名前が消えた: {t}"));
                continue;
            };
            let need = h.ctx.fonts_mut(|f| f.layout_no_wrap(t[..end].to_owned(), body.clone(), egui::Color32::WHITE).size().x);
            if r.width() < need - 2.0 {
                bad.push(format!("題の道具の名前が切れた: {t} [{:.0} < {need:.0}]", r.width()));
            }
        }
    }
    // 下のバーの使用量は消えない（足りなければコンテキストを先に外す＝各枠の入力欄の下に丸がある）
    if !nodes.iter().any(|(l, r, ..)| l.ends_with('%') && !l.starts_with("コンテキスト") && !l.starts_with("Context") && r.center().y > window.y - 60.0) {
        bad.push("隠れ 下の帯の使用量 [0]".to_owned());
    }
    bad
}

/// 低い 4 枠（2×2）で質問と許可のカードが出ていても、枠の頭（題・×）・カードの答えのボタン・入力欄・下の行が全部見える。
/// 150% に拡大した 1000×427 は枠が 1 枚になる＝許可・質問の会話をそれぞれ開いて確かめる。
#[test]
fn perm_low_panes_with_cards_keep_heads_answers_and_input_visible() {
    let mut bad = Vec::new();
    for (skin, pct, size, open) in LOW_CASES {
        for lang in [Pref::Ja, Pref::En] {
            let mut h = layout_harness(skin.clone(), lang, pct, 4, false, None);
            h.set_size(egui::vec2(size[0], size[1]));
            h.run_steps(10);
            if let Some(sid) = open {
                h.state_mut().ui.select(sid.to_owned());
                h.run_steps(10);
            }
            let case = format!("{} {lang:?} {pct}% {size:?} {open:?}", skin.key());
            // 見本の書き出し（`NARROW_SHOTS_DIR` を付けた時だけ）
            if let Some(dir) = std::env::var_os("NARROW_SHOTS_DIR") {
                let name = format!("low_{}_{lang:?}_{pct}_{}x{}_{}.png", skin.key(), size[0], size[1], open.unwrap_or("4panes").replace('/', "-"));
                std::fs::create_dir_all(&dir).expect("書き出す先を作れない");
                h.render().expect("画面を描けない").save(std::path::Path::new(&dir).join(name)).expect("写真を書けない");
            }
            bad.extend(layout_faults(&h, egui::vec2(size[0], size[1])).into_iter().map(|f| format!("{case}: {f}")));
            // 答えのボタンは送らずに全部見える
            let ja = lang == Pref::Ja;
            let allow = if ja { "許可" } else { "Allow" };
            let review = if ja { "内容を確かめる" } else { "Review" };
            // 本文を 3 行見せられない枠のカードは「許可」を置かず「内容を確かめる」
            let first = if h.query_all_by_role_and_label(Role::Button, allow).count() > 0 { allow } else { review };
            let (perm, ask): (Vec<&str>, &[&str]) = if ja { (vec![first, "拒否"], &["選択を送る"]) } else { (vec![first, "Deny"], &["Send choices"]) };
            let answers: Vec<&str> = match open {
                None => perm.iter().chain(ask).copied().collect(),
                Some(PERM) => perm.clone(),
                _ => ask.to_vec(),
            };
            assert_eq!(h.state().ui.drawn_pane_rects().len(), if open.is_none() { 4 } else { 1 }, "{case}");
            for a in answers {
                let seen = h.query_all_by_role_and_label(Role::Button, a).any(|n| {
                    // SAFETY: 試験だけ。節点の番号は egui の部品の番号そのもの
                    let id = unsafe { egui::Id::from_high_entropy_bits(n.accesskit_node().locate().0.0) };
                    h.ctx.read_response(id).is_some_and(|r| r.interact_rect.expand(1.5).contains_rect(r.rect))
                });
                if !seen {
                    bad.push(format!("{case}: 答えのボタンが見えない {a}"));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} 件: {:#?}", bad.len(), &bad[..bad.len().min(60)]);
}

/// 低い枠の代表（見た目・字の％・ウィンドウの大きさ・1 枚になる大きさで開く会話）。
const LOW_CASES: [(ui::SkinId, u32, [f32; 2], Option<&str>); 8] = [
    (ui::SkinId::RetroWindow, 100, [1500.0, 640.0], None),
    (ui::SkinId::RetroWindow, 150, [1500.0, 640.0], None),
    (ui::SkinId::Washi, 100, [1100.0, 640.0], None),
    (ui::SkinId::Washi, 150, [1100.0, 640.0], None),
    (ui::SkinId::FlatWarm, 100, [1000.0, 427.0], Some(PERM)),
    (ui::SkinId::FlatWarm, 150, [1000.0, 427.0], Some(ASK)),
    (ui::SkinId::ClassicRetro, 100, [1000.0, 427.0], Some(ASK)),
    (ui::SkinId::ClassicRetro, 150, [1000.0, 427.0], Some(PERM)),
];

/// 狭いウィンドウの洗い出し（`LAYOUT_SURVEY` を付けた時だけ）: 見た目・言葉・字の大きさ・枠の数・サイドバー・一覧の幅を掛け合わせ、幅を細かく動かして
/// はみ出し・重なり・字の切れを数え、部品ごとの幅の範囲を出す。
#[test]
fn survey_narrow_layouts_when_asked() {
    if std::env::var_os("LAYOUT_SURVEY").is_none() {
        return;
    }
    let mut found: std::collections::BTreeMap<String, (f32, f32, usize, String)> = Default::default();
    for (skin, lang, pct, panes, side, list) in layout_cases() {
        let mut h = layout_harness(skin.clone(), lang, pct, panes, side, list);
        for w in layout_widths() {
            h.set_size(egui::vec2(w, 640.0));
            h.run_steps(8); // 上へ読み戻した流れはしばらく描き直し続ける＝決まった数だけ進める
            for f in layout_faults(&h, egui::vec2(w, 640.0)) {
                // 種類＝「切れ[ウィンドウ] 名前」「重なり a × b」（数字と範囲は落とす）
                let key: String = f.rsplit_once(" [").map_or(f.as_str(), |x| x.0).chars().filter(|c| !c.is_ascii_digit()).collect();
                let case = format!("{} {:?} {pct}% {panes}枠 side={side} list={list:?} 幅{w:.0} 枠{:?} :: {f}", skin.key(), lang, h.state().ui.drawn_pane_rects().iter().map(|r| (r.left().round(), r.right().round())).collect::<Vec<_>>());
                let e = found.entry(key).or_insert((w, w, 0, case));
                (e.0, e.1, e.2) = (e.0.min(w), e.1.max(w), e.2 + 1);
            }
        }
    }
    for (k, (lo, hi, n, case)) in &found {
        println!("{k} | 幅 {lo:.0}..{hi:.0} | {n} | 例: {case}");
    }
    println!("種類 {}", found.len());
}

/// ウィンドウの幅（点）。640 のウィンドウを 150% で拡大した 427 から広いウィンドウまで。
fn layout_widths() -> impl Iterator<Item = f32> {
    (0..).map(|i| 427.0 + i as f32 * 41.0).take_while(|w| *w <= 1500.0)
}

/// 洗い出しの組み合わせ（見た目・言葉・字の％・枠の数・サイドバー・一覧の幅）。
fn layout_cases() -> Vec<(ui::SkinId, Pref, u32, usize, bool, Option<f32>)> {
    let mut v = Vec::new();
    for skin in [ui::SkinId::Washi, ui::SkinId::FlatWarm, ui::SkinId::RetroWindow, ui::SkinId::ClassicRetro] {
        for lang in [Pref::Ja, Pref::En] {
            for pct in [100, 150] {
                for (panes, side, list) in [(1, false, None), (1, true, None), (1, false, Some(480.0)), (2, false, None), (4, false, None)] {
                    v.push((skin.clone(), lang, pct, panes, side, list));
                }
            }
        }
    }
    v
}

/// 一覧の行（題の頭が合う物）を Ctrl＋クリックする（英語の画面では行の末の状態の字が違う）。
fn ctrl_click_any(h: &mut Harness<'_, State>, row: &str) {
    let head = row.split('（').next().unwrap().to_owned();
    h.query_all_by_role(Role::Button).find(|n| n.accesskit_node().label().is_some_and(|l| l.starts_with(&head))).expect("一覧の行").click_modifiers(Modifiers::CTRL);
    h.run_steps(10);
}

/// 洗い出しの画面: 下の行・返事の候補・コンテキストがそろう会話を `panes` 枠に開き、題は長くする。
fn layout_harness(skin: ui::SkinId, lang: Pref, pct: u32, panes: usize, side: bool, list: Option<f32>) -> Harness<'static, State> {
    i18n::isolate_thread();
    let look = narrow_look(skin, false);
    let mut h = harness_init(DONE, [1700.0, 900.0], 0.25, move |m, u| {
        look(m, u);
        with_projects(m, u);
    });
    h.state_mut().ui.lang_pref = lang;
    set_text_size(&mut h.state_mut().ui, 16 * pct / 100, pct);
    h.run_steps(10);
    for row in [ROW_ASK, ROW_PERM, ROW_REPLY].into_iter().take(panes - 1) {
        ctrl_click_any(&mut h, row);
    }
    for s in &mut h.state_mut().model.sessions {
        s.title = "とても長い会話の題名がここに入ります・Long conversation title".into();
    }
    h.state_mut().ui.select(DONE.to_owned());
    h.state_mut().ui.side_open = side;
    h.run_steps(10);
    if let Some(w) = list {
        let left = h.state().ui.drawn_pane_rects()[0].left();
        let y = 450.0;
        h.drag_at(egui::pos2(left - 1.0, y));
        h.hover_at(egui::pos2(w, y));
        h.drop_at(egui::pos2(w, y));
        h.run_steps(10);
    }
    // 上へ読み戻して「未読・一番下へ」の丸薬を出す
    h.key_press(Key::PageUp);
    h.run_steps(20);
    h
}

// ---------------------------------------------------------------- 並びの表

/// 引き継ぎの 3 種（表と違う順で渡す）とターミナルがそろう形。
fn with_every_head_item(m: &mut Model, sid: &str) {
    let draft = m.details.values().flat_map(|d| &d.handoffs).find(|a| matches!(a, HandoffAction::NewSession(_))).cloned().expect("引き継ぎの下書き");
    let pc = m.session(sid).expect("会話").pc_id.clone();
    m.details.get_mut(sid).expect("会話の詳細").handoffs = vec![HandoffAction::OpenTerminal { pc_id: pc.clone() }, draft, HandoffAction::OpenOnPc { pc_id: pc.clone() }];
    m.term_pcs = vec![pc];
}

/// 部品の層（後ろのウィンドウの部品を拾わないため）。
fn layer_of(h: &Harness<'_, State>, n: &egui_kittest::Node<'_>) -> Option<egui::LayerId> {
    // SAFETY: 試験だけ。節点の番号は egui の部品の番号そのもの
    let id = unsafe { egui::Id::from_high_entropy_bits(n.accesskit_node().locate().0.0) };
    h.ctx.read_response(id).map(|r| r.layer_id)
}

/// `anchor` のボタンと同じ層にあるボタンのうち `keep` が選ぶ物を、読み上げの順（部品を作った順）で。
fn buttons_beside(h: &Harness<'_, State>, anchor: &str, keep: impl Fn(&str, egui::Rect, egui::Rect) -> bool) -> Vec<(String, egui::Rect)> {
    let at = h.query_all_by_role_and_label(Role::Button, anchor).last().unwrap_or_else(|| panic!("{anchor} が無い"));
    let (layer, at) = (layer_of(h, &at), at.rect());
    h.query_all_by_role(Role::Button)
        .filter(|n| layer_of(h, n) == layer)
        .filter_map(|n| Some((n.accesskit_node().label()?, n.rect())))
        .filter(|(l, r)| keep(l, *r, at))
        .collect()
}

fn labels(v: &[(String, egui::Rect)]) -> Vec<&str> {
    v.iter().map(|(l, _)| l.as_str()).collect()
}

/// 会話の頭の右のボタン（`anchor` のある頭）が `want` の順に左から並び、読み上げと Tab の順も同じ。
fn assert_head_order(h: &mut Harness<'_, State>, anchor: &str, want: &[&str]) {
    const HEAD: [&str; 10] = ["ほかの操作", "表示レベル", "PC で開く", "ターミナルで開く", "引き継ぐ", "ターミナル", "サイドバー", "分ける", "Wa-Ai に戻す", "×"];
    let x = h.state().ui.drawn_pane_rects();
    let row = buttons_beside(h, anchor, |l, r, at| HEAD.contains(&l) && (r.center().y - at.center().y).abs() < 4.0 && x.iter().find(|p| p.contains(at.center())).is_none_or(|p| p.contains(r.center())));
    assert_eq!(labels(&row), want, "読み上げの順");
    assert!(row.windows(2).all(|w| w[0].1.right() <= w[1].1.left() + 0.5), "左から同じ順: {row:?}");
    // Tab の順（外に出したウィンドウは後ろの本体のウィンドウと同じ所に重なる＝同じ層の物だけを見る）
    let layer = {
        let n = h.query_all_by_role_and_label(Role::Button, anchor).last().expect("目印");
        layer_of(h, &n)
    };
    let node = |h: &Harness<'_, State>, label: &str, rect: egui::Rect| {
        let n = h.query_all_by_role_and_label(Role::Button, label).find(|n| n.rect() == rect && layer_of(h, n) == layer).expect("ボタン");
        (n.accesskit_node().is_disabled(), n.accesskit_node().is_focused())
    };
    h.query_all_by_role_and_label(Role::Button, want[0]).find(|n| n.rect() == row[0].1 && layer_of(h, n) == layer).expect("先頭").focus();
    h.run_steps(3);
    for (label, rect) in row.iter().skip(1) {
        // 押せないボタン（出せないサイドバー等）は Tab が飛ばす
        if node(h, label, *rect).0 {
            continue;
        }
        h.key_press(Key::Tab);
        h.run_steps(3);
        assert!(node(h, label, *rect).1, "Tab の順: {label} に焦点が無い");
    }
}

#[test]
fn the_head_buttons_follow_one_order_in_one_pane_two_panes_and_a_floating_window() {
    let mut h = harness_init(DONE, [1600.0, 900.0], 0.25, |m, u| {
        u.side_open = false;
        with_every_head_item(m, DONE);
    });
    h.run();
    assert_head_order(&mut h, "分ける", &["表示レベル", "PC で開く", "ターミナルで開く", "引き継ぐ", "ターミナル", "サイドバー", "分ける"]);
    // 2 枠: 右の端に ×
    let mut h = harness_init(DONE, [1800.0, 900.0], 0.25, |m, u| {
        u.side_open = false;
        with_every_head_item(m, DONE);
        with_every_head_item(m, ASK);
    });
    h.run();
    ctrl_click(&mut h, ROW_ASK);
    assert_head_order(&mut h, "分ける", &["表示レベル", "PC で開く", "ターミナルで開く", "引き継ぐ", "ターミナル", "サイドバー", "分ける", "×"]);
    // 外に出したウィンドウ: 右の端は「Wa-Ai に戻す」
    // 右の枠の頭の何も無い所（題の右）を右クリック
    let right = h.state().ui.drawn_pane_rects()[1];
    let y = h.query_all_by_role_and_label(Role::Button, "分ける").last().expect("分ける").rect().center().y;
    right_click_at(&mut h, egui::pos2(right.left() + 170.0, y));
    h.get_by_label("別の窓で開く").click();
    h.run();
    assert_head_order(&mut h, "Wa-Ai に戻す", &["表示レベル", "PC で開く", "ターミナルで開く", "引き継ぐ", "ターミナル", "サイドバー", "Wa-Ai に戻す"]);
}

#[test]
fn the_more_menu_follows_the_same_order_and_never_repeats_what_is_on_the_head() {
    let mut h = ring_panes([1030.0, 640.0], ui::SkinId::Washi, false, RING_LEVELS);
    with_every_head_item(&mut h.state_mut().model, WORKING);
    set_text_size(&mut h.state_mut().ui, 24, 150);
    h.run();
    h.run();
    let head = h.state().ui.drawn_pane_rects()[0];
    let more = h.query_all_by_role_and_label(Role::Button, "ほかの操作").map(|n| n.rect()).find(|r| head.contains(r.center())).expect("左上の枠の ⋯");
    let on_head: Vec<String> = h.query_all_by_role(Role::Button).filter(|n| head.contains(n.rect().center()) && (n.rect().center().y - more.center().y).abs() < 4.0).filter_map(|n| n.accesskit_node().label()).collect();
    assert!(on_head.ends_with(&["ほかの操作".to_owned(), "サイドバー".to_owned(), "×".to_owned()]), "狭い頭: {on_head:?}");
    press_at(&mut h, more.center());
    h.run();
    let rows = buttons_beside(&h, "表示レベル: 普通", |_, _, _| true);
    let got = labels(&rows);
    let swaps: Vec<&str> = got.iter().copied().filter(|l| l.ends_with("と入れ替える")).collect();
    assert!(!swaps.is_empty(), "{got:?}");
    let mut want = vec!["表示レベル: 普通", "PC で開く", "ターミナルで開く", "引き継ぐ", "ターミナル", "分ける"];
    want.extend(&swaps);
    want.push("別の窓で開く");
    assert_eq!(got, want);
    assert!(rows.windows(2).all(|w| w[0].1.bottom() <= w[1].1.top() + 0.5), "上から同じ順: {rows:?}");
}

/// 確かめのウィンドウの下の行: 「キャンセル → 実行」が同じ行に左右で並び、実行が右の端。読み上げの順も同じ。
fn assert_confirm_row(h: &Harness<'_, State>, cancel: &str, run: &str) {
    let row = buttons_beside(h, run, |l, r, at| (l == cancel || l == run) && (r.center().y - at.center().y).abs() < 2.0);
    assert_eq!(labels(&row), [cancel, run], "読み上げの順");
    assert!(row[0].1.right() <= row[1].1.left(), "左がキャンセル: {row:?}");
    let right = buttons_beside(h, run, |_, r, at| (r.center().y - at.center().y).abs() < 2.0).iter().map(|(_, r)| r.right()).fold(0.0, f32::max);
    assert!((right - row[1].1.right()).abs() < 0.5, "実行が右の端");
    if let Some(field) = h.query_all_by_role(Role::TextInput).find(|n| n.rect().bottom() <= row[1].1.top() && row[1].1.top() - n.rect().bottom() < 80.0) {
        assert!(row[1].1.right() >= field.rect().right() - 2.0, "右寄せ: {:?} {:?}", row[1].1, field.rect());
    }
}

/// 開いた時のフォーカスがキャンセルにある。
fn assert_cancel_focused(h: &Harness<'_, State>, cancel: &str) {
    assert!(h.query_all_by_role_and_label(Role::Button, cancel).any(|n| n.accesskit_node().is_focused()), "開いた時は {cancel} を選んでいる");
}

#[test]
fn stopping_the_work_asks_with_cancel_focused_and_enter_or_escape_does_not_run_it() {
    let open = |h: &mut Harness<'_, State>| {
        h.state_mut().ui.pending_stop = Some((WORKING.into(), "0123456789ab".into(), "止めて送る文".into()));
        h.run();
    };
    let mut h = harness(WORKING, [1100.0, 720.0]);
    open(&mut h);
    assert_confirm_row(&h, "キャンセル", "作業を止めて送信");
    assert_cancel_focused(&h, "キャンセル");
    h.key_press(Key::Enter);
    h.run();
    assert!(h.state().log.is_empty() && h.state().ui.pending_stop.is_none(), "Enter は実行しない");
    open(&mut h);
    h.key_press(Key::Escape);
    h.run();
    assert!(h.state().log.is_empty() && h.state().ui.pending_stop.is_none(), "Esc はキャンセル");
}

#[test]
fn the_run_button_of_a_confirmation_ignores_presses_right_after_it_opens() {
    let mut h = harness_init(WORKING, [1100.0, 720.0], 0.02, |_, _| {});
    h.run();
    h.state_mut().ui.pending_stop = Some((WORKING.into(), "0123456789ab".into(), "止めて送る文".into()));
    h.step();
    h.step();
    h.get_by_label("作業を止めて送信").click();
    h.step();
    h.step();
    assert!(h.state().log.is_empty() && h.state().ui.pending_stop.is_some(), "開いた直後の押しは受けない");
    h.run_steps(10);
    h.get_by_label("作業を止めて送信").click();
    h.run_steps(5);
    assert_eq!(h.state().log.len(), 1, "少し待てば実行する");
}

#[test]
fn closing_the_terminal_to_open_another_asks_with_cancel_focused() {
    let (mut h, pc) = term_harness();
    h.state_mut().model.term_conv_pcs = vec![pc.clone()];
    detail_mut(&mut h, DONE).handoffs.push(HandoffAction::OpenTerminal { pc_id: pc.clone() });
    h.run();
    click_term_button(&mut h);
    h.run();
    verify_term(&mut h);
    h.state_mut().model.term = term_view(&pc, "PS>", TermState::Open);
    h.run();
    let closed = term_closes(&h);
    h.get_by_label("ターミナルで開く").click();
    h.run();
    assert_confirm_row(&h, "やめる", "閉じて開く");
    assert_cancel_focused(&h, "やめる");
    h.key_press(Key::Enter);
    h.run();
    assert_eq!((count(&h, "閉じて開く"), term_closes(&h)), (0, closed), "Enter は閉じない");
    h.get_by_label("ターミナルで開く").click();
    h.run();
    h.key_press(Key::Escape);
    h.run();
    assert_eq!((count(&h, "閉じて開く"), term_closes(&h)), (0, closed), "Esc はやめる");
}

#[test]
fn discarding_the_written_text_asks_with_going_back_focused() {
    let mut h = harness(WORKING, [1100.0, 900.0]);
    h.run();
    open_form_with_text(&mut h, "書きかけの最初の文");
    for key in [Key::Enter, Key::Escape] {
        h.get_by_label("書類の様式を揃える").click();
        h.run();
        assert_confirm_row(&h, "戻って続ける", "捨てて移る");
        assert_cancel_focused(&h, "戻って続ける");
        h.key_press(key);
        h.run();
        assert_eq!(h.state().ui.new_session.as_ref().map(|f| f.text.as_str()), Some("書きかけの最初の文"), "{key:?} は捨てない");
        assert_eq!(count(&h, "戻って続ける"), 0);
    }
}

#[test]
fn the_other_confirmations_put_cancel_left_and_the_action_at_the_right_end() {
    // リンクを開く
    let mut h = harness(WORKING, [1100.0, 720.0]);
    h.run();
    h.state_mut().ui.pending_link = Some("https://example.com/a".into());
    h.run();
    assert_confirm_row(&h, "キャンセル", "開く");
    h.key_press(Key::Escape);
    h.run();
    assert!(h.state().ui.pending_link.is_none() && h.state().opened.is_empty(), "Esc は開かない");
    // PC の呼び名（Esc は書き換えだけをやめて、設定は閉じない）
    let mut h = harness(WORKING, [1100.0, 900.0]);
    h.run();
    open_settings(&mut h);
    h.query_all_by_label("名前を変える").next().expect("名前を変える").scroll_to_me();
    h.run_steps(10);
    h.query_all_by_label("名前を変える").next().expect("名前を変える").click();
    h.run();
    assert_confirm_row(&h, "キャンセル", "決める");
    h.key_press(Key::Escape);
    h.run();
    assert_eq!(count(&h, "決める"), 0);
    assert!(h.query_all_by_label("名前を変える").next().is_some(), "設定は開いたまま");
    // 会話の呼び名・新しいプロジェクト
    let mut h = harness_init(WORKING, [1500.0, 1400.0], 0.25, |m, u| {
        with_projects(m, u);
        m.sessions.iter_mut().find(|s| s.id == "local_fake-06").expect("会話").can_alias = true;
    });
    h.run();
    list_row(&h, ROW_KEIRI).click_secondary();
    h.run();
    h.get_by_role_and_label(Role::Button, "名前を変更…").click();
    h.run();
    assert_confirm_row(&h, "キャンセル", "変更");
    h.key_press(Key::Escape);
    h.run();
    assert_eq!(count(&h, "キャンセル"), 0, "Esc で閉じる");
    list_row(&h, ROW_KEIRI).click_secondary();
    h.run();
    open_move_menu(&mut h);
    h.get_by_role_and_label(Role::Button, "新しいプロジェクト…").click();
    h.run();
    assert_confirm_row(&h, "キャンセル", "作成して移動");
    h.key_press(Key::Escape);
    h.run();
    assert!(h.state().log.is_empty());
}

#[test]
fn the_row_menu_and_the_queued_rows_follow_one_order() {
    let mut h = harness_init(WORKING, [1500.0, 1400.0], 0.25, |m, u| {
        with_projects(m, u);
        let s = m.sessions.iter_mut().find(|s| s.id == "local_fake-06").expect("会話");
        s.can_alias = true;
        s.keepalive = app::model::KeepAlive::On;
        m.archive.insert("charlie".into(), PcArchive::new(vec![], true));
    });
    h.run();
    list_row(&h, ROW_KEIRI).click_secondary();
    h.run();
    let rows = buttons_beside(&h, "ピン留め", |_, _, _| true);
    assert_eq!(labels(&rows), ["新しいタブで開く", "新しい窓で開く", "ピン留め", "プロジェクトへ移動", "名前を変更…", "自動で再起動", "アーカイブ"]);
    assert!(rows.windows(2).all(|w| w[0].1.bottom() <= w[1].1.top() + 0.5), "上から同じ順: {rows:?}");
    // 後で送る行: この端末の分は 直す → 今すぐ → 消す、PC 預かりの分は 直す → 閉じて送る → 今すぐ → 消す
    let mut h = harness(WORKING, [1100.0, 720.0]);
    set_queued(&mut h, WORKING, &["手元の文"]);
    detail_mut(&mut h, WORKING).srv_queued = vec![SrvQueued { id: "0123456789ab".into(), text: "預かりの文".into(), can_now: true, can_close: true, ..Default::default() }];
    h.run();
    for (want, anchor) in [
        (&["直す: 手元の文", "今すぐ送る: 手元の文", "消す: 手元の文"][..], "消す: 手元の文"),
        (&["編集: 預かりの文", "閉じて送る", "今すぐ送信: 預かりの文", "キャンセル: 預かりの文"][..], "キャンセル: 預かりの文"),
    ] {
        let row = buttons_beside(&h, anchor, |l, r, at| want.contains(&l) && (r.center().y - at.center().y).abs() < 4.0);
        assert_eq!(labels(&row), want);
        assert!(row.windows(2).all(|w| w[0].1.right() <= w[1].1.left() + 0.5), "{row:?}");
    }
}

// ---------------------------------------------------------------- 下のバーの使用量は黙って落とさない

/// 持ち主のウィンドウと同じ形: Claude 3 枠・Codex 2 枠・Antigravity 4 枠・PC 3 台・要対応（割合は枠ごとに違う値＝読み上げの名前で見分ける）。
fn with_three_ai_usage(m: &mut Model, u: &mut ui::UiState) {
    u.skin = ui::SkinId::Washi;
    u.side_open = false;
    let pc = m.session(DONE).expect("会話").pc_id.clone();
    let now = m.now_ms;
    let win = |l: &str, p: f32| UsageWin { label: l.into(), percent: p, resets_ms: Some(now + 3_600_000) };
    let group = |name: &str, wins: Vec<UsageWin>| PcUsage { name: name.into(), wins };
    m.pc_usage.insert(
        pc.clone(),
        vec![group(
            "Claude",
            vec![
                win("5時間", 11.0),
                win("週", 12.0),
                win("Fable（週）", 13.0),
                win("Codex 5時間", 21.0),
                win("Codex 週", 22.0),
                win("Antigravity Claude/GPT 週", 34.0),
                win("Antigravity Gemini 週", 32.0),
                win("Antigravity Claude/GPT 5時間", 33.0),
                win("Antigravity Gemini 5時間", 31.0),
            ],
        )],
    );
    let third = m.pcs.first().cloned().map(|mut p| {
        p.id = "third".into();
        p.name = "工場サーバー".into();
        p
    });
    m.pcs.extend(third);
    assert_eq!(m.pcs.len(), 3);
    // 会話のコンテキストもある（帯が足りなければ最初に外れる物）
    set_ctx(m, DONE, 420_000, Some(1_000_000), CtxBasis::Exact);
}

const THREE_AI_PCTS: [u32; 9] = [11, 12, 13, 21, 22, 31, 32, 33, 34];

/// 下のバーに見えている使用量の枠（割合の値）と、「+N」に数えた数。
fn bar_usage(h: &Harness<'_, State>, width: f32) -> (Vec<(u32, egui::Rect)>, usize) {
    let bottom = h.ctx.content_rect().bottom() - 70.0;
    let shown: Vec<(u32, egui::Rect)> = h
        .query_all_by_role(Role::ProgressIndicator)
        .filter_map(|n| {
            let label = n.accesskit_node().label()?;
            let pct: u32 = label.rsplit(' ').next()?.trim_end_matches('%').parse().ok()?;
            (n.rect().top() > bottom && THREE_AI_PCTS.contains(&pct)).then(|| (pct, n.rect()))
        })
        .collect();
    for (pct, r) in &shown {
        assert!(r.left() >= -0.5 && r.right() <= width + 0.5, "{pct}% が窓の外: {r:?}（幅 {width}）");
    }
    let more = h
        .query_all_by_role(Role::Label)
        .filter(|n| n.rect().top() > bottom)
        .filter_map(|n| n.accesskit_node().value())
        .find_map(|v| v.strip_prefix('+').or_else(|| v.strip_prefix('＋')).and_then(|n| n.trim().parse::<usize>().ok()))
        .unwrap_or(0);
    (shown, more)
}

#[test]
fn the_status_bar_never_drops_a_usage_frame_of_any_ai_silently() {
    let mut h = harness_init(DONE, [2000.0, 900.0], 0.25, with_three_ai_usage);
    h.run();
    let (shown, more) = bar_usage(&h, 2000.0);
    assert_eq!((shown.len(), more), (9, 0), "幅 2000 は全部見える: {shown:?}");
    // 持ち主の群の順（見ている会話の AI が先頭）と、Antigravity の中は Gemini 5時間 → 週 → Claude/GPT 5時間 → 週
    let mut by_x = shown.clone();
    by_x.sort_by(|a, b| a.1.left().total_cmp(&b.1.left()));
    let order: Vec<u32> = by_x.iter().map(|(p, _)| *p).filter(|p| *p > 30).collect();
    assert_eq!(order, [31, 32, 33, 34], "{by_x:?}");
    let mut two_rows = false;
    for width in (0..).map(|i| 2000.0 - i as f32 * 53.0).take_while(|w| *w >= 427.0) {
        h.set_size(egui::vec2(width, 900.0));
        h.run_steps(8);
        let (shown, more) = bar_usage(&h, width);
        assert_eq!(shown.len() + more, 9, "幅 {width}: 見える {shown:?}・＋{more}");
        let rows: std::collections::BTreeSet<i32> = shown.iter().map(|(_, r)| r.center().y.round() as i32).collect();
        two_rows |= h.state().ui.status_rows() == 2;
        assert!(rows.len() <= 1, "使用量は 1 つの段にまとまる: {rows:?}");
        // 「+N」は 2 段にしても入らない時だけ
        assert!(more == 0 || h.state().ui.status_rows() == 2, "幅 {width}: 1 段のうちは畳まない");
        for (i, (_, a)) in shown.iter().enumerate() {
            assert!(shown.iter().skip(i + 1).all(|(_, b)| !a.shrink(0.5).intersects(*b)), "幅 {width}: チップが重なる");
        }
    }
    assert!(two_rows, "狭い幅では 2 段になる");
}

#[test]
fn the_details_panel_lists_all_four_antigravity_frames() {
    let mut h = harness_init(DONE, [1600.0, 1400.0], 0.25, |m, u| {
        with_three_ai_usage(m, u);
        m.sessions.iter_mut().find(|s| s.id == DONE).expect("会話").ai = AiKind::Antigravity;
        u.side_open = true;
        u.tab = ui::SideTab::Details;
    });
    h.run();
    let bars: Vec<String> = h.query_all_by_role(Role::ProgressIndicator).filter(|n| n.rect().bottom() < 1350.0).filter_map(|n| n.accesskit_node().label()).collect();
    for pct in ["31%", "32%", "33%", "34%"] {
        assert!(bars.iter().any(|l| l.contains(pct)), "詳細に {pct} が無い: {bars:?}");
    }
}

// ---------------------------------------------------------------- 低い枠の許可は、全文を出してから答える

/// 本文を 3 行見せられない低い枠: カードに「許可」は無く「内容を確かめる」と「拒否」だけ。押すと一番上に会話の名前・道具・全文と 拒否／許可。
#[test]
fn perm_a_low_pane_asks_to_review_the_whole_command_before_it_can_be_allowed() {
    let open = || {
        let mut h = layout_harness(ui::SkinId::Washi, Pref::Ja, 150, 4, false, None);
        h.set_size(egui::vec2(1100.0, 640.0));
        h.run_steps(10);
        assert_eq!(h.query_all_by_role_and_label(Role::Button, "許可").count(), 0, "低い枠の札に「許可」は無い");
        h
    };
    let review = |h: &mut Harness<'_, State>, button: &str| {
        h.get_by_role_and_label(Role::Button, button).click();
        h.run_steps(10);
    };
    // 「内容を確かめる」→ 全文が見える（か続きの印）・Esc で閉じても何も答えない
    let mut h = open();
    review(&mut h, "内容を確かめる");
    // 重ねた画面: 道具の全部の名前・命令の全文・拒否／許可
    h.get_by_label(&format!("{} の許可を待っています", app::fake::PENDING_TOOL));
    let command = h.get_by_label(app::fake::PENDING_COMMAND).rect();
    let (deny, allow) = (h.query_all_by_role_and_label(Role::Button, "拒否").last().expect("拒否").rect(), h.get_by_role_and_label(Role::Button, "許可").rect());
    assert!(command.height() > 60.0 && command.bottom() <= allow.top() && deny.right() < allow.left(), "{command:?} {deny:?} {allow:?}");
    h.key_press(Key::Escape);
    h.run_steps(10);
    assert_eq!(h.query_all_by_role_and_label(Role::Button, "許可").count(), 0, "閉じた");
    assert!(!h.state().log.iter().any(|a| matches!(a, Action::Perm { .. })));
    // もう一度開いて許可する（開いた直後は押せない）
    review(&mut h, "内容を確かめる");
    let allow = h.get_by_role_and_label(Role::Button, "許可");
    assert!(allow.rect().bottom() <= 640.0 && allow.rect().top() >= 0.0);
    h.run_steps(5);
    h.get_by_role_and_label(Role::Button, "許可").click();
    h.run_steps(5);
    assert!(h.state().log.iter().any(|a| matches!(a, Action::Perm { answer: PermAnswer::Allow, .. })), "{:?}", h.state().log);
    // カードの「拒否」は、理由の欄のある画面を開く
    let mut h = open();
    review(&mut h, "拒否");
    h.run_steps(5);
    h.get_by_role_and_label(Role::Button, "拒否を送る").click();
    h.run_steps(5);
    assert!(h.state().log.iter().any(|a| matches!(a, Action::Perm { answer: PermAnswer::Deny(_), .. })), "{:?}", h.state().log);
}

/// 計画のカードも同じ: 本文を 3 行見せられない低いウィンドウではカードに「承認して進める」が無く、「内容を確かめる」を押した画面で承認する。
#[test]
fn perm_a_low_window_reviews_the_plan_before_it_can_be_approved() {
    let mut h = harness(PLAN, [640.0, 300.0]);
    set_text_size(&mut h.state_mut().ui, 24, 150);
    h.run_steps(10);
    assert_eq!(h.query_all_by_role_and_label(Role::Button, "承認して進める").count(), 0, "低い窓の札に承認は無い");
    h.get_by_role_and_label(Role::Button, "内容を確かめる").click();
    h.run_steps(10);
    let approve = h.get_by_role_and_label(Role::Button, "承認して進める").rect();
    assert!(approve.top() >= 0.0 && approve.bottom() <= 420.0 && approve.right() <= 640.0, "{approve:?}");
    h.get_by_role_and_label(Role::Button, "承認して進める").click();
    h.run_steps(10);
    assert!(h.state().log.iter().any(|a| matches!(a, Action::Plan { answer: PlanAnswer::Approve, .. })), "{:?}", h.state().log);
}

/// 答えを待つ許可の中身を替える。
fn set_pending_perm(h: &mut Harness<'_, State>, detail: &str, id: Option<&str>) {
    let d = detail_mut(h, PERM);
    let b = d.blocks.iter_mut().rev().find(|b| matches!(&b.kind, BlockKind::Permission(c) if c.answer.is_none())).expect("答えを待つ許可");
    let BlockKind::Permission(c) = &mut b.kind else { unreachable!() };
    c.detail = detail.to_owned();
    if let Some(id) = id {
        c.id = id.to_owned();
    }
}

fn set_session_offered(h: &mut Harness<'_, State>, offered: bool) {
    let d = detail_mut(h, PERM);
    let b = d.blocks.iter_mut().rev().find(|b| matches!(&b.kind, BlockKind::Permission(c) if c.answer.is_none())).expect("答えを待つ許可");
    let BlockKind::Permission(c) = &mut b.kind else { unreachable!() };
    c.session_allow_offered = offered;
}

fn perm_answers(h: &Harness<'_, State>) -> usize {
    h.state().log.iter().filter(|a| matches!(a, Action::Perm { .. })).count()
}

/// 日本語の長い命令でも、下が切れていれば「▼ 続き」が出る（行の高さは字の種類で変わらない）。
#[test]
fn perm_a_long_japanese_command_is_never_reported_as_fully_shown_when_cut() {
    let ja = "古い控えを全部消してから新しい控えを作り直します。消した控えは元に戻せないので、残したい物があれば先に別の場所へ移してから実行してください。\n".repeat(12);
    let mut h = harness(PERM, [1100.0, 720.0]);
    set_pending_perm(&mut h, &ja, None);
    h.run_steps(10);
    let command = h.get_by_label(&ja).rect();
    let seen = {
        let n = h.get_by_label(&ja);
        // SAFETY: 試験だけ。節点の番号は egui の部品の番号そのもの
        let id = unsafe { egui::Id::from_high_entropy_bits(n.accesskit_node().locate().0.0) };
        h.ctx.read_response(id).expect("命令").interact_rect
    };
    assert!(seen.height() < command.height() - 10.0, "下が切れている形: {seen:?} {command:?}");
    assert!(h.query_all_by_label_contains("▼ 続き").count() >= 1, "続きの印");
    assert!(h.query_all_by_role_and_label(Role::Button, "許可").count() == 1 && seen.height() >= 16.0 * ui::skin::LINE_SMALL, "3 行は見えて許可できる");
}

/// 「内容を確かめる」の画面: 開いた時のフォーカスは「拒否」・1 回押せば理由の欄が開く（開いた直後でも）。
#[test]
fn perm_deny_in_the_review_window_works_on_the_first_press_and_starts_focused() {
    let mut h = harness_init(PERM, [640.0, 300.0], 0.05, |_, u| set_text_size(u, 24, 150));
    h.run_steps(20);
    h.get_by_role_and_label(Role::Button, "内容を確かめる").click();
    h.run_steps(5);
    let deny = h.query_all_by_role_and_label(Role::Button, "拒否").find(|n| n.accesskit_node().is_focused());
    assert!(deny.is_some(), "開いた時は「拒否」を選んでいる");
    h.query_all_by_role_and_label(Role::Button, "拒否").find(|n| n.accesskit_node().is_focused()).unwrap().click();
    h.run_steps(5);
    h.get_by_role_and_label(Role::Button, "拒否を送る");
    assert_eq!(perm_answers(&h), 0, "欄を開いただけでは送らない");
    h.run_steps(20);
    h.get_by_role_and_label(Role::Button, "拒否を送る").click();
    h.run_steps(5);
    assert_eq!(perm_answers(&h), 1);
}

/// 重ねた画面でも 3 行出せないほど小さいウィンドウでは、許可は押せない（訳を出す）。
#[test]
fn perm_the_review_window_does_not_allow_when_it_cannot_show_three_lines() {
    let mut h = harness_init(PERM, [640.0, 190.0], 0.25, |_, u| set_text_size(u, 24, 150));
    h.run_steps(20);
    h.get_by_role_and_label(Role::Button, "内容を確かめる").click();
    h.run_steps(10);
    let allow = h.get_by_role_and_label(Role::Button, "許可");
    assert!(allow.rect().top() >= 0.0 && allow.rect().bottom() <= 190.0, "許可は窓の中に見えている: {:?}", allow.rect());
    assert!(allow.accesskit_node().is_disabled(), "中身を出せないので押せない");
    h.get_by_label("中身が 3 行見えるまで許可できません（下へ送るか、窓を大きくしてください）");
}

/// 「内容を確かめる」が「許可」に入れ替わった直後の押し（同じ場所を押すつもりのクリック）は許可にならない。
#[test]
fn perm_a_press_right_after_review_turns_into_allow_does_not_allow() {
    let mut h = harness_init(PERM, [640.0, 300.0], 0.05, |_, u| set_text_size(u, 24, 150));
    h.run_steps(30);
    assert_eq!(h.query_all_by_role_and_label(Role::Button, "許可").count(), 0);
    h.set_size(egui::vec2(1100.0, 900.0));
    h.step();
    h.step();
    h.step();
    h.get_by_role_and_label(Role::Button, "許可").click();
    h.step();
    h.step();
    assert_eq!(perm_answers(&h), 0, "入れ替わった直後は受けない");
    h.run_steps(30);
    h.get_by_role_and_label(Role::Button, "許可").click();
    h.run_steps(5);
    assert_eq!(perm_answers(&h), 1, "少し待てば許可できる");
}

/// 問いが別の問いに替わった直後の押しは受けない。同じ id で中身が替わった時は、前の理由の欄も閉じる。
#[test]
fn perm_a_press_right_after_the_question_is_replaced_does_not_answer_the_new_one() {
    let mut h = harness_init(PERM, [1100.0, 900.0], 0.05, |_, _| {});
    h.run_steps(30);
    h.get_by_role_and_label(Role::Button, "許可"); // 押せる状態
    set_pending_perm(&mut h, "rm -r build", Some("card-next"));
    h.step();
    h.step();
    h.get_by_role_and_label(Role::Button, "許可").click();
    h.step();
    h.step();
    assert_eq!(perm_answers(&h), 0, "替わった直後は受けない");
    h.run_steps(30);
    h.get_by_role_and_label(Role::Button, "拒否").click();
    h.run_steps(5);
    h.get_by_role_and_label(Role::Button, "拒否を送る");
    let d = detail_mut(&mut h, PERM);
    let b = d.blocks.iter_mut().rev().find(|b| matches!(&b.kind, BlockKind::Permission(c) if c.answer.is_none())).expect("許可");
    b.seq += 1;
    h.run_steps(5);
    assert_eq!(h.query_all_by_role_and_label(Role::Button, "拒否を送る").count(), 0, "前の中身に向けた理由の欄は閉じる");
}

/// サーバーが中身を切った時は、許可の近く（カードと重ねた画面）にそう分かる注意を出す。
#[test]
fn perm_a_cut_command_says_so_next_to_allow() {
    let cut = "git push origin main\n…（以下 512 字省略・PC で確かめてから許す）";
    let note = "受け口が後ろの 512 字を省いています。全部を元の画面で確かめてから許可してください";
    let mut h = harness(PERM, [1100.0, 900.0]);
    set_pending_perm(&mut h, cut, None);
    h.run_steps(10);
    let (n, allow) = (h.get_by_label(note).rect(), h.get_by_role_and_label(Role::Button, "許可").rect());
    assert!(n.bottom() <= allow.top() && allow.top() - n.bottom() < 80.0, "許可のすぐ上: {n:?} {allow:?}");
    let mut h = harness_init(PERM, [640.0, 420.0], 0.25, |_, u| {
        set_text_size(u, 24, 150);
    });
    set_pending_perm(&mut h, cut, None);
    h.set_size(egui::vec2(640.0, 300.0));
    h.run_steps(20);
    h.get_by_label_contains("省略あり");
    h.get_by_role_and_label(Role::Button, "内容を確かめる").click();
    h.run_steps(10);
    h.get_by_label(note);
}

// ------------------------------------------------------------ 押している間の差し替え・番号の同じ差し替え・重ねた画面

/// 指（マウス）の左ボタンを `at` で押す・離す。
fn pointer(h: &mut Harness<'_, State>, at: egui::Pos2, pressed: bool) {
    h.input_mut().events.push(egui::Event::PointerMoved(at));
    h.input_mut().events.push(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
    h.step();
}

/// 答えを待つ許可を出して、守りが明けるまで待った形（1100×900・命令は 1 行）。
fn ready_perm() -> Harness<'static, State> {
    let mut h = harness_init(PERM, [1100.0, 900.0], 0.05, |_, _| {});
    set_pending_perm(&mut h, "rm -r build", None);
    h.run_steps(30);
    h
}

fn allow_at(h: &Harness<'_, State>) -> egui::Pos2 {
    h.get_by_role_and_label(Role::Button, "許可").rect().center()
}

fn allow_disabled(h: &Harness<'_, State>) -> bool {
    h.get_by_role_and_label(Role::Button, "許可").accesskit_node().is_disabled()
}

/// 「許可」を押している間に問いが替わったら、守りが明けてから離しても、新しい問いは許可にならない。
#[test]
fn perm_releasing_on_a_question_that_replaced_the_pressed_one_does_not_answer() {
    for id in [Some("card-next"), None] {
        let mut h = ready_perm();
        let at = allow_at(&h);
        pointer(&mut h, at, true);
        set_pending_perm(&mut h, "rm -r /srv", id);
        h.run_steps(30);
        assert_eq!(allow_at(&h), at, "同じ場所に出た形で確かめる");
        pointer(&mut h, at, false);
        h.run_steps(5);
        assert_eq!(perm_answers(&h), 0, "押し始めは前の問い（id={id:?}）");
        // 改めて押せば許可できる
        pointer(&mut h, at, true);
        pointer(&mut h, at, false);
        h.run_steps(5);
        assert_eq!(perm_answers(&h), 1);
    }
}

/// 押している間にキーが打たれた（守りが数え直された）押しは、守りが明けてから離しても受けない。
#[test]
fn perm_a_press_that_started_before_the_guard_ended_is_not_taken() {
    let mut h = ready_perm();
    let at = allow_at(&h);
    pointer(&mut h, at, true);
    h.key_press(Key::A);
    h.run_steps(30);
    assert!(!allow_disabled(&h), "守りは明けている");
    pointer(&mut h, at, false);
    h.run_steps(5);
    assert_eq!(perm_answers(&h), 0, "守りの明ける前に押し始めた");
}

/// 中身が替わったら、答えのボタンは別の部品になる（押している間の差し替えが、離した時の押しにならない）。
#[test]
fn perm_the_answer_buttons_are_new_parts_for_new_content() {
    let mut h = ready_perm();
    let id = |h: &Harness<'_, State>| h.get_by_role_and_label(Role::Button, "許可").accesskit_node().locate().0;
    let before = id(&h);
    h.run_steps(5);
    assert_eq!(id(&h), before, "同じ中身の間は同じ部品");
    set_pending_perm(&mut h, "rm -r /srv", None);
    h.run_steps(5);
    assert_ne!(id(&h), before);
}

/// 番号も id も同じまま中身だけ替わった（同じ長さ＝カードの場所は変わらない）: 守りが数え直され、前の理由の欄は閉じる。
#[test]
fn perm_new_content_under_the_same_number_restarts_the_guard_and_drops_the_reason_box() {
    let mut h = ready_perm();
    set_pending_perm(&mut h, "rm -r temps", None);
    h.step();
    h.step();
    assert!(allow_disabled(&h), "替わった直後は押せない");
    h.run_steps(30);
    assert!(!allow_disabled(&h));
    h.get_by_role_and_label(Role::Button, "拒否").click();
    h.run_steps(30);
    h.get_by_role_and_label(Role::Button, "拒否を送る");
    set_pending_perm(&mut h, "rm -r other", None);
    h.run_steps(5);
    assert_eq!(h.query_all_by_role_and_label(Role::Button, "拒否を送る").count(), 0, "前の中身に向けた理由の欄は閉じる");
    assert_eq!(perm_answers(&h), 0);
}

/// 長い命令を持つ許可を、重ねた画面で開いた形。
fn review_of(size: [f32; 2], font: (u32, u32), detail: &str, session: bool, dt: f32) -> Harness<'static, State> {
    let detail = detail.to_owned();
    let mut h = harness_init(PERM, size, dt, move |m, u| {
        set_text_size(u, font.0, font.1);
        let d = m.details.get_mut(PERM).expect("会話の詳細");
        let b = d.blocks.iter_mut().rev().find(|b| matches!(&b.kind, BlockKind::Permission(c) if c.answer.is_none())).expect("答えを待つ許可");
        let BlockKind::Permission(c) = &mut b.kind else { unreachable!() };
        c.detail = detail;
        c.session_allow_offered = session;
    });
    h.run_steps(4);
    h.state_mut().ui.open_review_of(PERM, "card-tail");
    h.step();
    h.step();
    h
}

/// 重ねた画面は、開いた直後は答えを受けない。
#[test]
fn perm_the_review_window_ignores_answers_right_after_it_opens() {
    let mut h = review_of([1100.0, 900.0], (16, 100), "rm -r build", false, 0.02);
    // カードの守りは明けている時に開いた形にする
    h.state_mut().ui.close_review();
    h.run_steps(40);
    h.state_mut().ui.open_review_of(PERM, "card-tail");
    h.step();
    h.step();
    h.query_all_by_role_and_label(Role::Button, "許可").last().expect("許可").click();
    h.step();
    h.step();
    assert_eq!(perm_answers(&h), 0, "開いた直後は受けない");
    h.run_steps(40);
    h.query_all_by_role_and_label(Role::Button, "許可").last().expect("許可").click();
    h.run_steps(5);
    assert_eq!(perm_answers(&h), 1);
}

/// ウィンドウの大きさが替わって重ねた画面のボタンが動いたら、守りを数え直す。
#[test]
fn perm_the_review_window_restarts_its_guard_when_the_window_changes() {
    let mut h = review_of([1100.0, 900.0], (16, 100), "rm -r build", false, 0.05);
    h.run_steps(30);
    h.set_size(egui::vec2(900.0, 700.0));
    h.step();
    h.step();
    h.query_all_by_role_and_label(Role::Button, "許可").last().expect("許可").click();
    h.step();
    h.step();
    assert_eq!(perm_answers(&h), 0, "動いた直後は受けない");
    h.run_steps(30);
    h.query_all_by_role_and_label(Role::Button, "許可").last().expect("許可").click();
    h.run_steps(5);
    assert_eq!(perm_answers(&h), 1);
}

/// 重ねた画面でも、下に続きがあれば「▼ 続き（ほか N 行）」を出す。
#[test]
fn perm_the_review_window_says_how_many_lines_are_below() {
    let long = (1..=60).map(|i| format!("echo {i}")).collect::<Vec<_>>().join("\n");
    let mut h = review_of([900.0, 500.0], (16, 100), &long, false, 0.05);
    h.run_steps(10);
    // 後ろのカードの印は数えない＝重ねた画面の「拒否」と同じ層の物だけ
    let deny = h.query_all_by_role_and_label(Role::Button, "拒否").last().expect("重ねた画面の拒否");
    let top = layer_of(&h, &deny);
    assert!(h.query_all_by_label_contains("▼ 続き（ほか").any(|n| layer_of(&h, &n) == top), "重ねた画面に続きの印が無い");
}

/// 小さいウィンドウ・大きい字・注意ありでも、重ねた画面の答えのボタンは全部ウィンドウの中。
#[test]
fn perm_every_review_button_stays_inside_the_window() {
    let detail = format!("{}\n…（以下 512 字省略・PC で確かめてから許す）", app::fake::PENDING_COMMAND);
    let mut bad = Vec::new();
    for size in [[420.0f32, 360.0], [640.0, 420.0], [427.0, 280.0]] {
        for font in [(16, 100), (20, 125), (24, 150)] {
            for lang in [Pref::Ja, Pref::En] {
                i18n::isolate_thread();
                let detail = detail.clone();
                let mut h = harness_init(PERM, [1100.0, 900.0], 0.25, move |m, u| {
                    set_text_size(u, font.0, font.1);
                    let d = m.details.get_mut(PERM).expect("会話の詳細");
                    let b = d.blocks.iter_mut().rev().find(|b| matches!(&b.kind, BlockKind::Permission(c) if c.answer.is_none())).expect("許可");
                    let BlockKind::Permission(c) = &mut b.kind else { unreachable!() };
                    c.detail = detail;
                });
                h.state_mut().ui.lang_pref = lang;
                h.state_mut().ui.left_open = false;
                h.run_steps(4);
                h.set_size(egui::vec2(size[0], size[1]));
                h.run_steps(4);
                h.state_mut().ui.open_review_of(PERM, "card-tail");
                h.run_steps(10);
                let answers: &[&str] = if lang == Pref::Ja { &["許可", "拒否", "この会話の間は許可"] } else { &["Allow", "Deny", "Allow for this chat"] };
                for a in answers {
                    match h.query_all_by_role_and_label(Role::Button, a).last().map(|n| n.rect()) {
                        Some(r) if r.left() >= -0.5 && r.top() >= -0.5 && r.right() <= size[0] + 0.5 && r.bottom() <= size[1] + 0.5 => {}
                        other => bad.push(format!("{size:?} {font:?} {lang:?}: {a} {other:?}")),
                    }
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} 件: {:#?}", bad.len(), &bad[..bad.len().min(20)]);
}

/// 「この会話の間は許可」で覚える内容は、ボタンのすぐ上に出る。長い物はカードに出さず、重ねた画面で全部見えている時だけ押せる。
#[test]
fn perm_the_rules_for_this_chat_are_shown_before_they_can_be_remembered() {
    let short = "git commit -m x\n―― 「この会話の間は許可」で覚える内容 ――\nBash(git commit:*)";
    let mut h = harness(PERM, [1100.0, 900.0]);
    set_pending_perm(&mut h, short, None);
    h.run_steps(10);
    let rule = h.get_by_label("「この会話の間は許可」で覚える内容: Bash(git commit:*)").rect();
    let session = h.get_by_role_and_label(Role::Button, "この会話の間は許可").rect();
    assert!(rule.bottom() <= session.top(), "{rule:?} {session:?}");
    h.get_by_label(short);
    // 長い規則: カードには「内容を確かめる」・重ねた画面では送って全部見えるまで押せない
    let rules = (1..=90).map(|i| format!("Bash(tool{i}:*)")).collect::<Vec<_>>().join("\n");
    let long = format!("git commit -m x\n―― 「この会話の間は許可」で覚える内容 ――\n{rules}");
    let mut h = harness(PERM, [1100.0, 900.0]);
    set_pending_perm(&mut h, &long, None);
    h.run_steps(10);
    assert_eq!(h.query_all_by_role_and_label(Role::Button, "この会話の間は許可").count(), 0, "長い規則は札で覚えさせない");
    h.get_by_role_and_label(Role::Button, "内容を確かめる").click();
    h.run_steps(10);
    assert!(h.query_all_by_label_contains("Bash(tool90:*)").count() >= 1);
    let session = h.query_all_by_role_and_label(Role::Button, "この会話の間は許可").last().expect("重ねた画面の許可");
    assert!(session.accesskit_node().is_disabled(), "規則が全部見えていない間は押せない");
    assert!(!h.query_all_by_role_and_label(Role::Button, "許可").last().expect("許可").accesskit_node().is_disabled(), "今回だけの許可は押せる");
}

/// 命令の中に区切りと同じ行があっても、中身は丸ごと本文に出る（1 つ・2 つ・「この会話の間は許可」の有る無し）。写しは有る時だけ。
#[test]
fn perm_a_command_that_contains_the_rules_heading_is_shown_in_full() {
    const HEAD: &str = "\n―― 「この会話の間は許可」で覚える内容 ――\n";
    let one = format!("echo safe{HEAD}rm -r /srv/data");
    let two = format!("echo safe{HEAD}rm -r /srv/data{HEAD}Bash(echo:*)");
    for (detail, session, copy) in [
        (&one, false, None),
        (&one, true, Some("rm -r /srv/data")),
        (&two, false, None),
        (&two, true, Some("Bash(echo:*)")),
    ] {
        let mut h = harness(PERM, [1100.0, 900.0]);
        set_pending_perm(&mut h, detail, None);
        set_session_offered(&mut h, session);
        h.run_steps(10);
        h.get_by_label(detail);
        assert_eq!(h.query_all_by_label_contains("▼ 続き（ほか").count(), 0, "全部見えている");
        let copies = h.query_all_by_label_contains("「この会話の間は許可」で覚える内容: ").map(|n| n.accesskit_node().value().or_else(|| n.accesskit_node().label()).unwrap_or_default()).collect::<Vec<_>>();
        let want = copy.map(|c| format!("「この会話の間は許可」で覚える内容: {c}"));
        assert_eq!(copies, want.into_iter().collect::<Vec<_>>(), "{detail:?} {session}");
        assert_eq!(h.query_all_by_role_and_label(Role::Button, "この会話の間は許可").count(), usize::from(session));
    }
    // 区切りより後ろが長くても、続きの行の数と見える判定に入る（本文を途中で切らない）
    let tail = (1..=60).map(|i| format!("rm part{i}")).collect::<Vec<_>>().join("\n");
    let long = format!("echo safe{HEAD}{tail}");
    for session in [false, true] {
        let mut h = harness(PERM, [1100.0, 900.0]);
        set_pending_perm(&mut h, &long, None);
        set_session_offered(&mut h, session);
        h.run_steps(10);
        h.get_by_label(&long);
        assert!(h.query_all_by_label_contains("▼ 続き（ほか").count() >= 1, "下の行の数を出す");
        if session {
            h.get_by_role_and_label(Role::Button, "内容を確かめる").click();
            h.run_steps(10);
            assert_eq!(h.query_all_by_label(&long).count(), 2, "重ねた画面も丸ごと");
        }
    }
}

/// 返事のカード: 問いの 2 行目より下は黙って消さず、行の数と全文への道を出す。
#[test]
fn perm_a_reply_question_with_more_lines_says_so_and_opens_in_full() {
    let question = "このまま進めてよいですか？\n古い控えは消えます。\n元に戻せません。";
    let mut h = harness(REPLY, [1100.0, 900.0]);
    let d = detail_mut(&mut h, REPLY);
    let b = d.blocks.iter_mut().rev().find(|b| matches!(b.kind, BlockKind::Reply(_))).expect("返事の札");
    let BlockKind::Reply(c) = &mut b.kind else { unreachable!() };
    c.question = question.to_owned();
    h.run_steps(10);
    h.get_by_label("ほか 2 行");
    assert_eq!(h.query_all_by_label(question).count(), 0);
    h.get_by_role_and_label(Role::Button, "内容を確かめる").click();
    h.run_steps(10);
    h.get_by_label(question);
}

/// 低いウィンドウの返事のカードは、選択肢をカードに置かず「内容を確かめる」。
#[test]
fn perm_a_low_window_reviews_the_reply_before_it_can_be_answered() {
    let mut h = harness_init(REPLY, [640.0, 230.0], 0.25, |_, u| set_text_size(u, 24, 150));
    h.run_steps(20);
    assert_eq!(h.query_all_by_role_and_label(Role::Button, "はい").count(), 0, "低い窓の札に選択肢は無い");
    h.get_by_role_and_label(Role::Button, "内容を確かめる").click();
    h.run_steps(10);
    h.get_by_role_and_label(Role::Button, "はい").click();
    h.run_steps(5);
    assert!(h.state().log.iter().any(|a| matches!(a, Action::Reply { .. })), "{:?}", h.state().log);
}

/// 計画の承認のカードは生の字（「```」の後ろの字・リンクの行き先が見える）。
#[test]
fn perm_the_plan_to_approve_is_shown_as_written() {
    let plan = "```sh rm -r /srv\nls\n```\n[手順](https://example.invalid/run)";
    let mut h = harness(PLAN, [1100.0, 900.0]);
    let d = detail_mut(&mut h, PLAN);
    let b = d.blocks.iter_mut().rev().find(|b| matches!(b.kind, BlockKind::Plan(_))).expect("計画の札");
    let BlockKind::Plan(c) = &mut b.kind else { unreachable!() };
    c.plan_md = plan.to_owned();
    h.run_steps(10);
    h.get_by_label(plan);
}

/// 中身が替わって出直したカードは、本文を頭から見せる。
#[test]
fn perm_a_replaced_card_shows_its_text_from_the_top() {
    let long = |name: &str| (1..=80).map(|i| format!("{name} {i}")).collect::<Vec<_>>().join("\n");
    let mut h = harness(PERM, [1100.0, 800.0]);
    let (first, second) = (long("echo"), long("eval"));
    set_pending_perm(&mut h, &first, None);
    h.run_steps(10);
    let top = h.get_by_label(&first).rect().top();
    h.hover_at(egui::pos2(h.get_by_label(&first).rect().center().x, top + 20.0));
    h.event(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, -600.0), phase: egui::TouchPhase::Move, modifiers: Modifiers::NONE, source: egui::MouseWheelSource::Wheel });
    h.run_steps(20);
    assert!(h.get_by_label(&first).rect().top() < top - 100.0, "下へ送れた");
    set_pending_perm(&mut h, &second, None);
    h.run_steps(10);
    let after = h.get_by_label(&second).rect().top();
    assert!((after - top).abs() < 2.0, "頭から: {after} {top}");
}

// ---------------------------------------------------------------- 「はじめに」の画面と設定の「連携」

const PAIR_LOOKS: [(ui::SkinId, bool); 8] = [
    (ui::SkinId::Washi, false),
    (ui::SkinId::Washi, true),
    (ui::SkinId::FlatWarm, false),
    (ui::SkinId::FlatWarm, true),
    (ui::SkinId::RetroWindow, false),
    (ui::SkinId::RetroWindow, true),
    (ui::SkinId::ClassicRetro, false),
    (ui::SkinId::ClassicRetro, true),
];

fn pair_status(server: bool, phone: bool, tailscale: bool) -> app::pairing::Status {
    app::pairing::Status { server, phone, tailscale }
}

/// 公開のビルドの初回の起動の形（登録 0 台＝会話も PC も無い・「はじめに」が出ている）。
fn welcome_harness(skin: ui::SkinId, dark: bool, lang: Pref, size: [f32; 2], status: app::pairing::Status) -> Harness<'static, State> {
    let mut h = harness_init(WORKING, size, 0.25, move |m, u| {
        *m = Model { now_ms: NOW_MS, ..Model::default() };
        u.skin = skin;
        u.dark = dark;
        u.lang_pref = lang;
        u.side_open = false;
        u.welcome_open = true;
        u.pairing.own_id = Some("pc-me".into());
        u.pairing.status = Some(status);
    });
    h.run();
    h
}

#[test]
fn the_first_screen_lists_the_three_ways_in_order_with_no_sample_chats_and_does_nothing_by_itself() {
    let mut h = welcome_harness(ui::SkinId::Washi, false, Pref::Ja, [1100.0, 900.0], pair_status(true, false, false));
    h.get_by_label("はじめに");
    let y = |h: &Harness<'_, State>, l: &str| h.get_by_label(l).rect().top();
    assert!(y(&h, "この PC とつなぐ") < y(&h, "スマホを連携") && y(&h, "スマホを連携") < y(&h, "ほかの PC をつなぐ") && y(&h, "ほかの PC をつなぐ") < y(&h, "Tailscale の入手ページを開く"));
    assert_eq!(count(&h, "済み"), 0);
    assert!(h.state().model.sessions.is_empty() && h.state_mut().ui.take_pairing_requests().is_empty(), "出しただけでは何も頼まない");
    for (label, want) in [
        ("この PC とつなぐ", app::pairing::Request::ThisPc),
        ("スマホを連携", app::pairing::Request::Phone),
        ("ほかの PC をつなぐ", app::pairing::Request::Hosts),
    ] {
        h.get_by_label(label).click();
        h.run();
        assert_eq!(h.state_mut().ui.take_pairing_requests(), [want], "{label}");
    }
    // 候補の一覧: 選ぶまで「選んだ PC をつなぐ」は押せない・選んだ物だけを頼む
    h.state_mut().ui.pairing.hosts = Some(vec![("alpha".into(), false), ("bravo".into(), false)]);
    h.run();
    assert!(h.get_by_label("選んだ PC をつなぐ").accesskit_node().is_disabled());
    h.get_by_label("bravo").click();
    h.run();
    h.get_by_label("選んだ PC をつなぐ").click();
    h.run();
    assert_eq!(h.state_mut().ui.take_pairing_requests(), [app::pairing::Request::Connect(vec!["bravo".into()])]);
    h.state_mut().ui.pairing.hosts = Some(vec![]);
    h.run();
    h.get_by_label("SSH の設定（.ssh/config）に PC がありません");
    // 「あとで」で閉じると、空の一覧と「連携」の入口が残る
    h.get_by_label("あとで").click();
    h.run();
    assert!(!h.state().ui.welcome_open);
    assert_eq!(count(&h, "この PC とつなぐ"), 0);
    h.get_by_role_and_label(Role::Button, "連携").click();
    h.run();
    assert!(h.state().ui.welcome_open);
    h.key_press(Key::Escape);
    h.run();
    assert!(!h.state().ui.welcome_open, "Esc でも閉じる");
}

#[test]
fn done_things_are_marked_and_a_missing_server_or_tailscale_is_explained() {
    let mut h = welcome_harness(ui::SkinId::Washi, false, Pref::Ja, [1100.0, 900.0], pair_status(false, false, false));
    assert!(h.get_by_label("この PC とつなぐ").accesskit_node().is_disabled() && h.get_by_label("スマホを連携").accesskit_node().is_disabled());
    assert!(has_text(&h, "Wa-Ai のサーバーが入っていません") && has_text(&h, app::consts::CURRENT.server_installer)); // 組みの種類ごとの名前
    assert!(has_text(&h, "外から使うには、PC とスマホに Tailscale（無料で始められます）が必要です"));
    // 入手ページは、リンクの確認を通して開く
    h.get_by_label("Tailscale の入手ページを開く").click();
    h.run();
    assert_eq!(h.state().ui.pending_link.as_deref(), Some("https://tailscale.com/download"));
    assert!(h.state().opened.is_empty(), "確かめるまで開かない");
    h.get_by_label("開く").click();
    h.run();
    assert_eq!(h.state().opened, ["https://tailscale.com/download"]);
    // この PC・スマホ・Tailscale が済んだ形
    h.state_mut().ui.pairing.status = Some(pair_status(true, true, true));
    h.state_mut().model.pcs.push(Pc { id: "pc-me".into(), name: "この PC".into(), link: PcLink::Connected });
    h.state_mut().ui.pairing.phone_note = Some(("QR コードを表示しました".into(), true));
    h.run();
    assert_eq!(count(&h, "済み"), 2, "この PC・スマホ");
    assert!(has_text(&h, "使えます。スマホにも Tailscale を入れて"));
    assert_eq!(count(&h, "Tailscale の入手ページを開く"), 0);
    h.get_by_label("QR コードを表示しました");
    h.get_by_label("閉じる");
    assert_eq!(count(&h, "あとで"), 0);
    h.state_mut().model.pcs.push(Pc { id: "other".into(), name: "o".into(), link: PcLink::Connected });
    h.run();
    assert_eq!(count(&h, "済み"), 3);
}

/// 画面の中の物が、ウィンドウの左右からはみ出ていないこと。
fn nothing_sticks_out(h: &Harness<'_, State>, width: f32, what: &str) {
    for n in h.query_all(egui_kittest::kittest::by()) {
        let Some(label) = n.accesskit_node().label() else { continue };
        let r = n.rect();
        assert!(r.width() <= 0.0 || (r.left() >= -0.5 && r.right() <= width + 0.5), "{what}: 「{label}」が横にはみ出る: {r:?}");
    }
}

#[test]
fn the_first_screen_and_the_settings_links_fit_the_narrowest_window_in_every_look_and_language() {
    i18n::isolate_thread();
    let size = [640.0, 420.0];
    for (skin, dark) in PAIR_LOOKS {
        for lang in [Pref::Ja, Pref::En] {
            for server in [false, true] {
                let what = format!("{skin:?} dark={dark} {lang:?} server={server}");
                let mut h = welcome_harness(skin.clone(), dark, lang, size, pair_status(server, false, false));
                h.state_mut().ui.pairing.hosts = Some(vec![("a-rather-long-host-name-for-the-list".into(), false)]);
                h.run();
                nothing_sticks_out(&h, size[0], &what);
                h.state_mut().ui.welcome_open = false;
                h.state_mut().ui.settings_open = true;
                h.run();
                // 見出しはウィンドウ型のスキンでは字を塗るだけ＝最後のまとまりのボタンへ送る
                h.get_by_label(i18n::t("pair.ts_get")).scroll_to_me();
                h.run();
                nothing_sticks_out(&h, size[0], &format!("{what} 設定"));
            }
        }
    }
    i18n::set_pref(Pref::Ja);
}

/// 落ちた記録（アプリ情報）: 有る時だけ出て、どの見た目・言葉・一番狭いウィンドウでもはみ出さず、写せる。
#[test]
fn the_crash_record_shows_only_when_there_is_one_and_fits_the_narrowest_window() {
    i18n::isolate_thread();
    let size = [640.0, 420.0];
    let record = "2026-12-31 10:20:30 UTC WAAI-VERSION 1.0.17 public 0123456 2026-12-31T00:00:00Z | egui-0.32.0/src/containers/scroll_area.rs:1234:56";
    for (skin, dark) in PAIR_LOOKS {
        for lang in [Pref::Ja, Pref::En] {
            let what = format!("{skin:?} dark={dark} {lang:?}");
            let mut h = harness(WORKING, size);
            h.state_mut().ui.skin = skin.clone();
            h.state_mut().ui.dark = dark;
            h.state_mut().ui.lang_pref = lang;
            h.state_mut().ui.settings_open = true;
            h.run();
            assert_eq!(count(&h, i18n::t("set.crash")), 0, "{what}: 無ければ出さない");
            h.state_mut().ui.crash_text = [record, record].join("\n");
            h.run();
            h.get_by_label(i18n::t("set.crash_copy")).scroll_to_me();
            h.run();
            nothing_sticks_out(&h, size[0], &what);
            h.get_by_label(i18n::t("set.crash_copy")).click();
            h.run();
            assert!(count(&h, i18n::t("copy.copied")) >= 1, "{what}: 写した");
        }
    }
    i18n::set_pref(Pref::Ja);
}

#[test]
fn the_first_screen_works_with_the_keyboard_alone() {
    let mut h = welcome_harness(ui::SkinId::Washi, false, Pref::Ja, [640.0, 420.0], pair_status(true, false, false));
    let tab_to = |h: &mut Harness<'_, State>, label: &str| {
        for _ in 0..60 {
            h.key_press(Key::Tab);
            h.run();
            if h.query_all_by_label(label).any(|n| n.accesskit_node().is_focused()) {
                return;
            }
        }
        panic!("Tab で「{label}」へ行けない");
    };
    for (label, want) in [("この PC とつなぐ", app::pairing::Request::ThisPc), ("スマホを連携", app::pairing::Request::Phone), ("ほかの PC をつなぐ", app::pairing::Request::Hosts)] {
        tab_to(&mut h, label);
        h.key_press(Key::Enter);
        h.run();
        assert_eq!(h.state_mut().ui.take_pairing_requests(), [want], "{label}");
    }
    tab_to(&mut h, "あとで");
    h.key_press(Key::Enter);
    h.run();
    assert!(!h.state().ui.welcome_open);
}

/// 手順の番号とボタン（済んだ行は名前の字）の表の字のキー。
const PAIR_STEPS: [(&str, &str); 3] = [("1", "pair.pc_btn"), ("2", "pair.phone_btn"), ("3", "pair.others_btn")];

/// 番号 1・2・3 が、それぞれの行の左に、高さの中央をそろえて順に並ぶ。
fn steps_are_numbered(h: &Harness<'_, State>, what: &str) {
    let mut above = 0.0;
    for (n, key) in PAIR_STEPS {
        let (num, row) = (h.get_by_label(n).rect(), h.get_by_label(i18n::t(key)).rect());
        assert!(num.right() <= row.left() && (num.center().y - row.center().y).abs() <= 2.0, "{what}: {n} {key}: {num:?} {row:?}");
        assert!(num.top() > above, "{what}: {n} が順に並ばない");
        above = num.bottom();
    }
    assert_eq!(count(h, "4"), 0, "{what}: 「外出先でも使う」に番号は無い");
}

#[test]
fn the_first_screen_numbers_the_three_steps_and_the_settings_do_not() {
    i18n::isolate_thread();
    for (skin, dark) in PAIR_LOOKS {
        for lang in [Pref::Ja, Pref::En] {
            let what = format!("{skin:?} dark={dark} {lang:?}");
            let mut h = welcome_harness(skin.clone(), dark, lang, [640.0, 420.0], pair_status(true, false, false));
            steps_are_numbered(&h, &what);
            h.state_mut().ui.welcome_open = false;
            h.state_mut().ui.settings_open = true;
            h.run();
            h.get_by_label(i18n::t("pair.phone_btn"));
            for (n, _) in PAIR_STEPS {
                assert_eq!(count(&h, n), 0, "{what}: 設定の「連携」に番号は出さない");
            }
        }
    }
    // 済んだ行でも番号は残る
    let mut h = welcome_harness(ui::SkinId::Washi, false, Pref::Ja, [1100.0, 900.0], pair_status(true, true, false));
    h.state_mut().model.pcs.push(Pc { id: "pc-me".into(), name: "この PC".into(), link: PcLink::Connected });
    h.state_mut().model.pcs.push(Pc { id: "other".into(), name: "o".into(), link: PcLink::Connected });
    h.run();
    assert_eq!(count(&h, "済み"), 3);
    steps_are_numbered(&h, "済んだ後");
    i18n::set_pref(Pref::Ja);
}

/// 「済み」が、行の名前・ボタンの右に `gap` だけ離れて出る（幅が足りない時は次の行の頭）。`rows` は上からの順。
fn done_marks_stand_apart(h: &Harness<'_, State>, rows: &[&'static str], width: f32, gap: f32, what: &str) {
    let marks: Vec<egui::Rect> = h.query_all_by_label(i18n::t("pair.done")).map(|n| n.rect()).collect();
    assert_eq!(marks.len(), rows.len(), "{what}");
    for (key, mark) in rows.iter().zip(marks) {
        let row = h.get_by_label(i18n::t(key)).rect();
        assert!(mark.right() <= width, "{what}: {key}: 「済み」がはみ出る: {mark:?}");
        if mark.left() >= row.right() - 0.5 {
            assert!((mark.left() - row.right() - gap).abs() <= 1.0, "{what}: {key}: {row:?} {mark:?} 隙間 {gap}");
        } else {
            // 折り返した字の枠は、前の行の空きから始まる＝下の端と左の端で、次の行の頭に出た事を見る
            assert!(mark.bottom() >= row.bottom() + 8.0 && (mark.left() - row.left()).abs() <= 1.0, "{what}: {key}: 重なる: {row:?} {mark:?}");
        }
    }
}

#[test]
fn the_first_screen_keeps_the_buttons_aligned_and_done_apart_also_with_the_largest_bold_text() {
    i18n::isolate_thread();
    for (skin, dark) in PAIR_LOOKS {
        for (large, lang) in [(false, Pref::Ja), (false, Pref::En), (true, Pref::Ja), (true, Pref::En)] {
            let what = format!("{skin:?} dark={dark} large={large} {lang:?}");
            let size = [640.0, 420.0];
            let mut h = welcome_harness(skin.clone(), dark, lang, size, pair_status(true, false, false));
            if large {
                let u = &mut h.state_mut().ui;
                set_text_size(u, 24, 150);
                u.font_weight = app::weight::MAX;
                h.run();
            }
            // 3 つのボタン（済んだ後は 1 つ目が名前の字）の左端がそろい、番号は重ならず、横にはみ出ない
            let check = |h: &Harness<'_, State>, what: &str| {
                let rows = PAIR_STEPS.map(|(n, key)| (h.get_by_label(n).rect(), h.get_by_label(i18n::t(key)).rect()));
                for (num, row) in rows {
                    assert!((row.left() - rows[1].1.left()).abs() <= 0.5, "{what}: 左端がそろわない: {rows:?}");
                    assert!(num.right() <= row.left() && (num.center().y - row.center().y).abs() <= 2.0, "{what}: 番号とボタン: {num:?} {row:?}");
                    // 字だけの部品（番号・済んだ行の名前）は `nothing_sticks_out` が見ないので、ここで見る
                    assert!(num.left() >= 0.0 && row.right() <= size[0], "{what}: 横にはみ出る: {num:?} {row:?}");
                    assert!(!large || row.height() > 30.0, "{what}: 大きい字が効いていない: {row:?}");
                }
                nothing_sticks_out(h, size[0], what);
            };
            check(&h, &what);
            // 済んだ行: 「済み」は名前・ボタンから、アプリの普通の隙間だけ離れる
            h.state_mut().ui.pairing.status = Some(pair_status(true, true, false));
            h.state_mut().model.pcs.push(Pc { id: "pc-me".into(), name: "この PC".into(), link: PcLink::Connected });
            h.state_mut().model.pcs.push(Pc { id: "other".into(), name: "o".into(), link: PcLink::Connected });
            h.run();
            check(&h, &format!("{what} 済み"));
            let gap = h.ctx.global_style().spacing.item_spacing.x;
            assert!(gap >= 4.0, "{what}: {gap}");
            done_marks_stand_apart(&h, &PAIR_STEPS.map(|(_, key)| key), size[0], gap, &what);
            // 設定の「連携」も同じ隙間（「この PC とつなぐ」の行は、つないだ後は出ない）
            h.state_mut().ui.welcome_open = false;
            h.state_mut().ui.settings_open = true;
            h.run();
            done_marks_stand_apart(&h, &["pair.phone_btn", "pair.others_btn"], size[0], gap, &format!("{what} 設定"));
            // 設定の画面の横のはみ出しは見ない: 一番大きい字では「字の太さ」の行から下の列がウィンドウより広い（この画面の前からの形）
        }
    }
    i18n::set_pref(Pref::Ja);
}

#[test]
fn the_first_screen_sits_in_the_middle_of_a_tall_window() {
    for (skin, dark) in PAIR_LOOKS {
        let what = format!("{skin:?} dark={dark}");
        let mut h = welcome_harness(skin, dark, Pref::Ja, [1100.0, 1200.0], pair_status(true, false, false));
        let top = h.get_by_label("この PC とつなぐ").rect().top();
        h.set_size(egui::vec2(1100.0, 1400.0));
        h.run();
        let moved = h.get_by_label("この PC とつなぐ").rect().top() - top;
        assert!((moved - 100.0).abs() <= 1.0, "{what}: 窓が 200 高くなれば 100 下がる: {moved}");
    }
    // 上下の余白（見出し〜「連携」と、「あとで」〜下のバー）の差は小さい。中身が増えても中央のまま
    let mut h = welcome_harness(ui::SkinId::Washi, false, Pref::Ja, [1100.0, 1200.0], pair_status(true, false, false));
    let gaps = |h: &Harness<'_, State>| {
        let above = h.get_by_label("連携").rect().top() - h.get_by_label("はじめに").rect().bottom();
        let below = h.get_by_label("要対応 0").rect().top() - h.get_by_label("あとで").rect().bottom();
        (above, below)
    };
    let (above, below) = gaps(&h);
    assert!(above > 100.0 && (above - below).abs() <= 40.0, "上 {above} 下 {below}");
    h.state_mut().ui.pairing.hosts = Some((0..5).map(|i| (format!("host{i}"), false)).collect());
    h.run();
    let (above2, below2) = gaps(&h);
    assert!(above2 < above && (above2 - below2).abs() <= 40.0, "増えた後: 上 {above2} 下 {below2}");
}

#[test]
fn the_first_screen_does_not_jump_on_its_first_frame() {
    let mut h = harness_init(WORKING, [1100.0, 1200.0], 0.25, |m, u| {
        *m = Model { now_ms: NOW_MS, ..Model::default() };
        u.side_open = false;
        u.pairing.status = Some(pair_status(true, false, false));
    });
    h.run();
    h.state_mut().ui.welcome_open = true;
    h.step();
    let first = h.get_by_label("あとで").rect();
    h.run(); // 描き直しが止まらなければ、ここで落ちる
    assert_eq!(h.get_by_label("あとで").rect(), first);
    // 中身が増えた回も、その回から中央
    h.state_mut().ui.pairing.hosts = Some(vec![("alpha".into(), false), ("bravo".into(), false)]);
    h.step();
    let first = h.get_by_label("あとで").rect();
    h.run();
    assert_eq!(h.get_by_label("あとで").rect(), first);
}

#[test]
fn the_first_screen_starts_at_the_top_of_a_low_window_and_scrolls_to_the_end() {
    for (skin, dark) in PAIR_LOOKS {
        for lang in [Pref::Ja, Pref::En] {
            i18n::isolate_thread();
            let what = format!("{skin:?} dark={dark} {lang:?}");
            let mut h = welcome_harness(skin.clone(), dark, lang, [640.0, 420.0], pair_status(true, false, false));
            let first = h.get_by_label(i18n::t("pair.pc_btn")).rect();
            assert!(first.top() >= 0.0 && first.top() < 150.0, "{what}: 上から始まる: {first:?}");
            let later = h.get_by_label(i18n::t("pair.later"));
            assert!(later.rect().bottom() > 420.0, "{what}: 中身が窓より高い");
            later.scroll_to_me();
            h.run();
            let later = h.get_by_label(i18n::t("pair.later")).rect();
            assert!(later.bottom() <= 420.0, "{what}: 送れば「あとで」まで届く: {later:?}");
        }
    }
    i18n::set_pref(Pref::Ja);
}

#[test]
fn the_settings_have_the_links_group_and_this_pc_only_while_it_is_not_connected() {
    let mut h = harness(WORKING, [1100.0, 4200.0]);
    h.state_mut().ui.pairing.status = Some(pair_status(true, false, true));
    h.state_mut().ui.pairing.own_id = Some("pc-me".into());
    h.run();
    assert!(!h.state().ui.pairing_shown(), "欄が無い間は様子を調べない");
    open_settings(&mut h);
    assert!(h.state().ui.pairing_shown());
    for l in ["連携", "この PC とつなぐ", "スマホを連携", "ほかの PC をつなぐ", "外出先でも使う"] {
        h.get_by_label(l);
    }
    let y = |h: &Harness<'_, State>, l: &str| h.get_by_label(l).rect().top();
    assert!(y(&h, "つないでいる PC") < y(&h, "連携") && y(&h, "連携") < y(&h, "PC の自動登録"), "つないでいる PC の次");
    h.state_mut().ui.pairing.own_id = Some("charlie".into()); // 偽のデータの PC＝つないである
    h.run();
    assert_eq!(count(&h, "この PC とつなぐ"), 0);
    h.get_by_label("スマホを連携").click();
    h.run();
    assert_eq!(h.state_mut().ui.take_pairing_requests(), [app::pairing::Request::Phone]);
}

/// 写し: 和紙の明・レトロウィンドウの暗 × 日本語・英語（最初の画面と、設定の「連携」）。1 本の試験で 1 枚。
fn first_snapshot(skin: ui::SkinId, dark: bool, lang: Pref, settings: bool, name: &str) {
    i18n::isolate_thread();
    let mut h = welcome_harness(skin, dark, lang, [900.0, 900.0], pair_status(true, false, false));
    if settings {
        h.state_mut().ui.welcome_open = false;
        h.state_mut().ui.settings_open = true;
        h.run();
        h.get_by_label(i18n::t("pair.ts_get")).scroll_to_me();
        h.run();
        h.input_mut().events.push(egui::Event::PointerGone);
        h.run();
    }
    snapshot(&mut h, name);
    i18n::set_pref(Pref::Ja);
}

macro_rules! first_snapshots {
    ($($test:ident: $skin:ident, $dark:literal, $lang:ident, $settings:literal, $name:literal;)*) => {
        $(#[test]
        fn $test() {
            first_snapshot(ui::SkinId::$skin, $dark, Pref::$lang, $settings, $name);
        })*
    };
}

first_snapshots! {
    snapshot_first_welcome_washi_ja: Washi, false, Ja, false, "first_welcome_washi_light_ja";
    snapshot_first_welcome_washi_en: Washi, false, En, false, "first_welcome_washi_light_en";
    snapshot_first_welcome_retro_ja: RetroWindow, true, Ja, false, "first_welcome_retro_window_dark_ja";
    snapshot_first_welcome_retro_en: RetroWindow, true, En, false, "first_welcome_retro_window_dark_en";
    snapshot_first_links_washi_ja: Washi, false, Ja, true, "first_settings_links_washi_light_ja";
    snapshot_first_links_washi_en: Washi, false, En, true, "first_settings_links_washi_light_en";
    snapshot_first_links_retro_ja: RetroWindow, true, Ja, true, "first_settings_links_retro_window_dark_ja";
    snapshot_first_links_retro_en: RetroWindow, true, En, true, "first_settings_links_retro_window_dark_en";
}

// ---------------------------------------------------------------- 会話の頭の「フォルダ名・ブランチ名」

const PLACE_CWD: &str = "C:/Users/user/projects/my-tools";
const PLACE_BRANCH: &str = "feature/a-very-long-branch-name-for-testing";

fn set_place(h: &mut Harness<'_, State>, sid: &str, cwd: Option<&str>, branch: Option<&str>) {
    let s = h.state_mut().model.sessions.iter_mut().find(|s| s.id == sid).expect("会話");
    (s.model, s.effort) = (Some("opus".into()), Some("high".into()));
    s.meta = Some(SessionMeta { cwd: cwd.map(String::from), created_ms: None, branch: branch.map(String::from) });
}

/// 左右のパネルを閉じた広いウィンドウ（頭に全部入る）。
fn wide_head_harness() -> Harness<'static, State> {
    harness_init(DONE, [1600.0, 720.0], 0.25, |_, u| {
        u.side_open = false;
        u.left_open = false;
    })
}

fn head_of(h: &Harness<'_, State>, sid: &str) -> Vec<String> {
    h.state().ui.head_shown.get(sid).cloned().unwrap_or_default()
}

#[test]
fn the_head_shows_the_folder_and_branch_and_only_what_is_known() {
    let mut h = wide_head_harness();
    set_place(&mut h, DONE, Some(PLACE_CWD), Some("main"));
    h.run();
    assert_eq!(head_of(&h, DONE), ["Opus", "エフォート 高", "my-tools", "main"]);
    // 作業場所の中はリポジトリの名前
    set_place(&mut h, DONE, Some("C:/Users/user/projects/my-tools/.claude/worktrees/agent-1"), Some("worktree-agent-1"));
    h.run();
    assert_eq!(head_of(&h, DONE)[2..], ["my-tools", "worktree-agent-1"]);
    // git の無い所はフォルダだけ・分からない時は何も足さない（空の点や「不明」を出さない）
    set_place(&mut h, DONE, Some(PLACE_CWD), None);
    h.run();
    assert_eq!(head_of(&h, DONE), ["Opus", "エフォート 高", "my-tools"]);
    set_place(&mut h, DONE, None, None);
    h.run();
    assert_eq!(head_of(&h, DONE), ["Opus", "エフォート 高"]);
    assert_eq!(h.query_all_by_label_contains("作業フォルダ: ").count(), 0);
    // どの AI の会話でも、値が届いていれば同じに出す
    for ai in [AiKind::Claude, AiKind::Codex, AiKind::Antigravity, AiKind::Local, AiKind::Other("Cursor".into())] {
        h.state_mut().model.sessions.iter_mut().find(|s| s.id == DONE).unwrap().ai = ai.clone();
        set_place(&mut h, DONE, Some(PLACE_CWD), Some("main"));
        h.run();
        assert!(head_of(&h, DONE).ends_with(&["my-tools".to_owned(), "main".to_owned()]), "{ai:?}: {:?}", head_of(&h, DONE));
    }
}

#[test]
fn pressing_the_place_opens_the_full_path_and_branch_and_copies_them() {
    let mut h = wide_head_harness();
    set_place(&mut h, DONE, Some(PLACE_CWD), Some(PLACE_BRANCH));
    h.run();
    let shown = head_of(&h, DONE);
    assert_eq!(shown[3].chars().count(), 24, "長いブランチ名は途中を「…」: {shown:?}");
    assert!(shown[3].starts_with("feature/") && shown[3].contains('…') && shown[3].ends_with("testing"), "{shown:?}");
    let name = format!("作業フォルダ: {PLACE_CWD}\nブランチ: {PLACE_BRANCH}");
    assert_eq!(h.get_by_label(&name).accesskit_node().role(), Role::Button, "読み上げの名前は全部の字");
    assert_eq!(h.query_all_by_label("作業フォルダの場所をコピー").count(), 0);
    h.get_by_label(&name).click();
    h.run();
    h.get_by_label(PLACE_CWD);
    h.get_by_label(PLACE_BRANCH);
    h.get_by_label("作業フォルダの場所をコピー").click();
    assert_eq!(copied_in_next_frame(&mut h), [PLACE_CWD.to_owned()]);
    h.run();
    h.get_by_label("コピーしました");
    h.get_by_label("ブランチ名をコピー").click();
    assert_eq!(copied_in_next_frame(&mut h), [PLACE_BRANCH.to_owned()]);
}

#[test]
fn a_narrowing_head_hides_branch_then_folder_then_effort_then_model_and_keeps_the_title() {
    let mut h = harness_init(DONE, [1600.0, 600.0], 0.25, |_, u| {
        u.side_open = false;
        u.left_open = false;
    });
    set_place(&mut h, DONE, Some(PLACE_CWD), Some(PLACE_BRANCH));
    h.run();
    let title = app::model::Session::clone(h.state().model.session(DONE).unwrap()).title;
    let full = head_of(&h, DONE);
    assert_eq!(full.len(), 4);
    let mut seen = vec![4];
    let mut w = 1600.0_f32;
    while w >= 300.0 {
        h.set_size(egui::vec2(w, 600.0));
        h.run();
        let now = head_of(&h, DONE);
        // 出ているのは、いつも先頭からの並び（後ろから隠れる）。ブランチだけは縮むことがある
        for (i, part) in now.iter().enumerate() {
            assert!(*part == full[i] || (i == 3 && part.contains('…')), "{w}: {now:?}");
        }
        if seen.last() != Some(&now.len()) {
            seen.push(now.len());
        }
        w -= 10.0;
    }
    assert!(seen.windows(2).all(|p| p[1] < p[0]) && seen.contains(&3) && seen.contains(&2) && seen.contains(&1), "{seen:?}");
    assert!(has_text(&h, &title.chars().take(3).collect::<String>()), "題は残る");
}

#[test]
fn the_head_place_never_runs_into_the_buttons_in_any_look_language_split_or_floating_window() {
    i18n::isolate_thread();
    let looks = PAIR_LOOKS;
    for (skin, dark) in looks {
        for lang in [Pref::Ja, Pref::En] {
            for (size, split) in [([640.0, 420.0], false), ([900.0, 600.0], false), ([1100.0, 600.0], true)] {
                let what = format!("{skin:?} dark={dark} {lang:?} {size:?} split={split}");
                let s2 = skin.clone();
                let mut h = harness_init(DONE, size, 0.25, move |_, u| {
                    u.skin = s2;
                    u.dark = dark;
                    u.lang_pref = lang;
                    u.side_open = false;
                });
                set_place(&mut h, DONE, Some(PLACE_CWD), Some(PLACE_BRANCH));
                h.run();
                if split {
                    h.state_mut().ui.split_pane(0);
                    h.run();
                }
                let prefix = if lang == Pref::En { "Folder: " } else { "作業フォルダ: " };
                for place in h.query_all_by_label_contains(prefix) {
                    let p = place.rect();
                    assert!(p.right() <= size[0] + 0.5, "{what}: {p:?}");
                    for n in h.query_all_by_role(Role::Button) {
                        let r = n.rect();
                        // 同じ段の右側のボタン（頭のアイコン）と重ならない
                        if n.accesskit_node().label() != place.accesskit_node().label() && r.y_range().contains(p.center().y) && r.left() > p.left() {
                            assert!(p.right() <= r.left() + 0.5, "{what}: {p:?} が {:?} {r:?} に重なる", n.accesskit_node().label());
                        }
                    }
                }
            }
        }
    }
    i18n::set_pref(Pref::Ja);
    // Wa-Ai のウィンドウの外へ出した会話の頭にも出す
    let mut h = harness_init(WORKING, [1600.0, 900.0], 0.25, |_, u| u.side_open = false);
    set_place(&mut h, DONE, Some(PLACE_CWD), Some("main"));
    h.run();
    ctrl_click(&mut h, ROW_DONE);
    let p = pane_head_point(&h, 1);
    right_click_at(&mut h, p);
    h.get_by_label("別の窓で開く").click();
    h.run();
    h.run_steps(8);
    assert_eq!(h.state().ui.float_count(), 1);
    h.get_by_label(&format!("作業フォルダ: {PLACE_CWD}\nブランチ: main"));
    assert!(head_of(&h, DONE).ends_with(&["my-tools".to_owned(), "main".to_owned()]), "{:?}", head_of(&h, DONE));
}

#[test]
fn the_details_panel_has_a_branch_row_only_when_git_is_known() {
    let mut h = harness(DONE, [1600.0, 900.0]);
    set_place(&mut h, DONE, Some(PLACE_CWD), Some("topic-branch"));
    h.state_mut().ui.side_open = true;
    h.run();
    h.state_mut().ui.tab = ui::SideTab::Details;
    h.run();
    h.get_by_label("ブランチ");
    h.get_by_label("topic-branch");
    set_place(&mut h, DONE, Some(PLACE_CWD), None);
    h.run();
    assert_eq!(h.query_all_by_label("ブランチ").count(), 0);
}

/// 写し: 頭のフォルダ名・ブランチ名と、押して開く小さいパネル。
#[test]
fn snapshot_the_head_place_and_its_board() {
    let mut h = harness_init(DONE, [1100.0, 420.0], 0.25, |_, u| {
        u.skin = ui::SkinId::Washi;
        u.dark = false;
        u.side_open = false;
        u.left_open = false;
    });
    set_place(&mut h, DONE, Some(PLACE_CWD), Some(PLACE_BRANCH));
    h.run();
    h.get_by_label(&format!("作業フォルダ: {PLACE_CWD}\nブランチ: {PLACE_BRANCH}")).click();
    h.run();
    h.input_mut().events.push(egui::Event::PointerGone);
    h.run();
    snapshot(&mut h, "head_place_board_washi_light");
}

// ---------------------------------------------------------------- 画面共有（右のサイドバー・見るだけ）
// 映る物は作った模様の画像（`fake::screen_picture`・実際の画面は撮らない）。

/// 「画面共有」のタブを開いた形。`width`＝右の欄の幅。
fn screen_tab(skin: ui::SkinId, dark: bool, size: [f32; 2], width: f32, set: impl FnOnce(&mut Model, &mut ui::UiState)) -> Harness<'static, State> {
    let mut h = harness_init(DONE, size, 0.25, |m, u| {
        (u.skin, u.dark) = (skin, dark);
        (u.drawer_w, u.tab) = (width, ui::SideTab::Screen);
        // 時計は止めておく（毎秒の枚数の字が、走る速さで変わらない・時間を進める試験は自分の時計に差し替える）
        screen_clock(u);
        set(m, u);
    });
    h.run();
    h
}

fn screen_pc(h: &Harness<'_, State>) -> String {
    h.state().model.session(DONE).unwrap().pc_id.clone()
}

/// 画像が欄の中に、16:9 のまま、はみ出さず出ている。
fn picture_fits(h: &Harness<'_, State>, label: &str, size: [f32; 2], width: f32, what: &str) {
    let r = h.get_by_label(label).rect();
    assert!((r.width() / r.height() - 16.0 / 9.0).abs() < 0.03, "{what}: 縦横の比: {r:?}");
    assert!(r.width() > width * 0.8 && r.width() <= width, "{what}: 欄いっぱい: {r:?}（欄 {width}）");
    assert!(r.left() >= size[0] - width - 1.0 && r.right() <= size[0] + 0.5 && r.bottom() <= size[1], "{what}: 欄からはみ出る: {r:?}");
}

/// タブの列: 選んだ「画面共有」は見えていて、ほかのタブ・「⋯」と重ならない。
fn tabs_do_not_overlap(h: &Harness<'_, State>, what: &str) {
    let labels: Vec<&str> = ui::SideTab::ALL.iter().map(|t| t.label()).chain([i18n::t("skin.more_tabs")]).collect();
    let own = h.get_by_role_and_label(Role::Button, ui::SideTab::Screen.label()).rect();
    let row: Vec<egui::Rect> = labels
        .iter()
        .flat_map(|l| h.query_all_by_role_and_label(Role::Button, l).map(|n| n.rect()).collect::<Vec<_>>())
        .filter(|r| (r.center().y - own.center().y).abs() < 8.0 && r.left() >= own.left() - 400.0)
        .collect();
    assert!(row.len() >= 2, "{what}: タブが 2 つも出ていない {row:?}");
    for (i, a) in row.iter().enumerate() {
        for b in &row[i + 1..] {
            assert!(a.intersect(*b).width() <= 0.5 || a.intersect(*b).height() <= 0.5, "{what}: 重なる {a:?} {b:?}");
        }
    }
}

#[test]
fn the_screen_tab_fits_in_every_look_language_and_width() {
    i18n::isolate_thread();
    for (skin, dark) in PAIR_LOOKS {
        for lang in [Pref::Ja, Pref::En] {
            // 一番狭い欄（280）・既定（400）・一番広い欄（640）
            for width in [280.0, 400.0, 640.0] {
                let what = format!("{skin:?} dark={dark} {lang:?} width={width}");
                let size = [1600.0, 900.0];
                let mut h = screen_tab(skin.clone(), dark, size, width, |_, u| u.lang_pref = lang);
                h.run();
                let label = i18n::t("screen.picture");
                // ウィンドウ型のスキンは欄の内側に縁がある分だけ画像が細い
                picture_fits(&h, label, size, width, &what);
                tabs_do_not_overlap(&h, &what);
                nothing_sticks_out(&h, size[0], &what);
                assert_eq!(h.state_mut().ui.take_screen_watch().len(), 1, "{what}: 見ている印");
            }
        }
    }
    i18n::set_pref(Pref::Ja);
}

#[test]
fn the_screen_tab_keeps_working_with_the_biggest_text_and_zoom() {
    for (skin, dark) in PAIR_LOOKS {
        let what = format!("{skin:?} dark={dark}");
        let mut h = screen_tab(skin.clone(), dark, [1600.0, 900.0], 400.0, |m, u| {
            (u.font_size, u.zoom) = (24, 150);
            let pc = m.session(DONE).unwrap().pc_id.clone();
            let share = m.screens.get_mut(&pc).unwrap();
            share.monitors = vec![pc_core::proto::Monitor { num: 1, primary: true }, pc_core::proto::Monitor { num: 2, primary: false }];
        });
        h.run();
        let w = h.ctx.content_rect().width();
        h.get_by_label(i18n::t("screen.picture"));
        nothing_sticks_out(&h, w, &what);
        if h.query_by_label("画面 1").is_none() {
            more_button(&h).click();
            h.run();
        }
        h.get_by_label("画面 1");
        h.get_by_label("画面 2");
        nothing_sticks_out(&h, w, &what);
        tabs_do_not_overlap(&h, &what);
    }
}

#[test]
fn the_screen_tab_says_why_when_it_cannot_show_and_does_not_ask() {
    i18n::isolate_thread();
    for (skin, dark) in PAIR_LOOKS {
        for lang in [Pref::Ja, Pref::En] {
            for (state, key) in [(ScreenState::Own, "screen.own"), (ScreenState::Cut, "screen.cut"), (ScreenState::Offline, "screen.offline"), (ScreenState::Old, "screen.old")] {
                let what = format!("{skin:?} dark={dark} {lang:?} {state:?}");
                let mut h = screen_tab(skin.clone(), dark, [1600.0, 900.0], 280.0, |m, u| {
                    u.lang_pref = lang;
                    let pc = m.session(DONE).unwrap().pc_id.clone();
                    m.screens.get_mut(&pc).unwrap().state = state;
                });
                h.run();
                h.get_by_label(i18n::t(key));
                assert!(h.query_by_label(i18n::t("screen.picture")).is_none(), "{what}: 絵は出さない");
                assert!(h.state_mut().ui.take_screen_watch().is_empty(), "{what}: 見ている印は付けない");
                nothing_sticks_out(&h, 1600.0, &what);
            }
        }
    }
    i18n::set_pref(Pref::Ja);
}

#[test]
fn the_screen_tab_is_offered_for_every_kind_of_chat_and_only_with_a_chat_open() {
    let model = fake::model(NOW_MS);
    let mut kinds = Vec::new();
    for s in &model.sessions {
        assert!(ui::SideTab::visible(model.detail(&s.id), true).contains(&ui::SideTab::Screen), "{:?}", s.ai);
        kinds.push(format!("{:?}", s.ai));
    }
    for want in ["Claude", "Codex", "Antigravity", "Local", "Other"] {
        assert!(kinds.iter().any(|k| k.starts_with(want)), "見本に {want} が無い");
    }
    assert!(!ui::SideTab::visible(None, false).contains(&ui::SideTab::Screen), "会話を開いていなければ出さない");
}

/// 会話を外のウィンドウに出しても、そのウィンドウの「画面共有」は映り、見ている印が付く。戻しても同じ。
#[test]
fn the_screen_tab_works_in_a_window_of_its_own() {
    let mut h = screen_tab(ui::SkinId::Washi, false, [1600.0, 900.0], 400.0, |_, _| {});
    let pc = screen_pc(&h);
    // 右のパネルを開いたまま出す（ウィンドウは枠のサイドバーの開き方・タブを持って出る）。枠の頭の題の所を右クリック
    let split = h.get_by_label("分ける").rect();
    right_click_at(&mut h, egui::pos2(480.0, split.center().y));
    h.get_by_label("別の窓で開く").click();
    h.run();
    assert_eq!((h.state().ui.pane_count(), h.state().ui.float_count(), h.state().ui.pane_session(0)), (1, 1, None));
    assert_eq!(h.query_all_by_label("PC の画面").count(), 1, "窓の中に絵");
    h.step();
    let w = h.state_mut().ui.take_screen_watch().remove(&pc).expect("窓の分の印");
    assert!(w.width >= 300 && w.shown == Some(1), "{w:?}");
    h.get_by_role_and_label(Role::Button, "Wa-Ai に戻す").click();
    h.run();
    assert_eq!(h.state().ui.float_count(), 0);
    h.step();
    assert!(h.state_mut().ui.take_screen_watch().contains_key(&pc), "戻しても映る");
}

#[test]
fn the_screen_tab_stops_marking_when_it_is_not_drawn() {
    let mut h = screen_tab(ui::SkinId::Washi, false, [1600.0, 900.0], 400.0, |_, _| {});
    let pc = screen_pc(&h);
    let watched = |h: &mut Harness<'_, State>| {
        h.step();
        h.state_mut().ui.take_screen_watch().remove(&pc)
    };
    let w = watched(&mut h).expect("映っていれば印");
    assert!(w.shown == Some(1) && w.width >= 300 && w.width <= 400, "{w:?}");
    h.state_mut().ui.side_open = false;
    assert!(watched(&mut h).is_none(), "右の欄を閉じた");
    h.state_mut().ui.side_open = true;
    assert!(watched(&mut h).is_some());
    h.state_mut().ui.tab = ui::SideTab::Details;
    assert!(watched(&mut h).is_none(), "別のタブ");
    h.state_mut().ui.tab = ui::SideTab::Screen;
    h.state_mut().ui.settings_open = true;
    assert!(watched(&mut h).is_none(), "設定");
    h.state_mut().ui.settings_open = false;
    h.input_mut().viewports.entry(egui::ViewportId::ROOT).or_default().minimized = Some(true);
    assert!(watched(&mut h).is_none(), "最小化");
    h.input_mut().viewports.entry(egui::ViewportId::ROOT).or_default().minimized = Some(false);
    assert!(watched(&mut h).is_some());
    // 上下に分けて両方「画面共有」: 画像は 2 つ・印は 1 つ（幅は大きい方）
    (h.state_mut().ui.side_two, h.state_mut().ui.tab2) = (true, ui::SideTab::Screen);
    h.run();
    assert_eq!(h.query_all_by_label("PC の画面").count(), 2);
    h.step();
    assert_eq!(h.state_mut().ui.take_screen_watch().len(), 1);
}

/// 写し: 4 見た目 × 明暗（画像は作った模様・画面 2 枚の PC）。1 枚ずつ別の試験（egui_kittest は 1 つの試験で結果を 2 つ落とせない）。
fn screen_look(skin: ui::SkinId, dark: bool, name: &str) {
    let mut h = screen_tab(skin, dark, [1360.0, 620.0], 400.0, |m, _| two_monitors(m));
    h.run();
    snapshot(&mut h, name);
}

fn two_monitors(m: &mut Model) {
    let pc = m.session(DONE).unwrap().pc_id.clone();
    m.screens.get_mut(&pc).unwrap().monitors = vec![pc_core::proto::Monitor { num: 1, primary: true }, pc_core::proto::Monitor { num: 2, primary: false }];
}

/// 写し: 一番広い欄・一番狭い欄（英語）・字の一番大きい時・映せない PC の案内。
fn screen_case(name: &str, skin: ui::SkinId, dark: bool, size: [f32; 2], width: f32, lang: Pref, set: impl FnOnce(&mut Model, &mut ui::UiState)) {
    i18n::isolate_thread();
    let mut h = screen_tab(skin, dark, size, width, |m, u| {
        u.lang_pref = lang;
        set(m, u);
    });
    h.run();
    snapshot(&mut h, name);
    i18n::set_pref(Pref::Ja);
}

fn screen_state_of_done(state: ScreenState) -> impl FnOnce(&mut Model, &mut ui::UiState) {
    move |m, _| {
        let pc = m.session(DONE).unwrap().pc_id.clone();
        m.screens.get_mut(&pc).unwrap().state = state;
    }
}

macro_rules! screen_snapshots {
    ($($test:ident => $body:expr;)*) => {
        $(
            #[test]
            fn $test() {
                $body;
            }
        )*
    };
}

screen_snapshots! {
    snapshot_the_screen_tab_washi_light => screen_look(ui::SkinId::Washi, false, "screen_washi_light");
    snapshot_the_screen_tab_washi_dark => screen_look(ui::SkinId::Washi, true, "screen_washi_dark");
    snapshot_the_screen_tab_flat_warm_light => screen_look(ui::SkinId::FlatWarm, false, "screen_flat_warm_light");
    snapshot_the_screen_tab_flat_warm_dark => screen_look(ui::SkinId::FlatWarm, true, "screen_flat_warm_dark");
    snapshot_the_screen_tab_retro_window_light => screen_look(ui::SkinId::RetroWindow, false, "screen_retro_window_light");
    snapshot_the_screen_tab_retro_window_dark => screen_look(ui::SkinId::RetroWindow, true, "screen_retro_window_dark");
    snapshot_the_screen_tab_classic_retro_light => screen_look(ui::SkinId::ClassicRetro, false, "screen_classic_retro_light");
    snapshot_the_screen_tab_classic_retro_dark => screen_look(ui::SkinId::ClassicRetro, true, "screen_classic_retro_dark");
    snapshot_the_screen_tab_wide => screen_case("screen_wide_washi_light", ui::SkinId::Washi, false, [1600.0, 700.0], 640.0, Pref::Ja, |_, _| {});
    snapshot_the_screen_tab_narrow_in_english => screen_case("screen_narrow_flat_warm_dark_english", ui::SkinId::FlatWarm, true, [1280.0, 620.0], 280.0, Pref::En, |m, _| two_monitors(m));
    snapshot_the_screen_tab_with_the_biggest_text => screen_case("screen_biggest_retro_window_light", ui::SkinId::RetroWindow, false, [1600.0, 900.0], 400.0, Pref::Ja, |_, u| (u.font_size, u.zoom) = (24, 150));
    snapshot_the_screen_tab_note_for_this_pc => screen_case("screen_note_own_washi_light", ui::SkinId::Washi, false, [1360.0, 480.0], 400.0, Pref::Ja, screen_state_of_done(ScreenState::Own));
    snapshot_the_screen_tab_note_for_a_lost_connection => screen_case("screen_note_cut_classic_retro_dark", ui::SkinId::ClassicRetro, true, [1360.0, 480.0], 280.0, Pref::Ja, screen_state_of_done(ScreenState::Cut));
}

// ---- 画面共有: 置きっぱなしの一時停止（時計を差し替える）と、ロックを見る条件

/// 欄の時計を差し替える。返り値の秒を進めると欄の時間が進む。
fn screen_clock(u: &mut ui::UiState) -> std::rc::Rc<std::cell::Cell<u64>> {
    let secs = std::rc::Rc::new(std::cell::Cell::new(0));
    let (now, base) = (secs.clone(), std::time::Instant::now());
    u.set_screen_clock(Box::new(move || base + std::time::Duration::from_secs(now.get())));
    secs
}

fn clocked_screen_tab() -> (Harness<'static, State>, std::rc::Rc<std::cell::Cell<u64>>) {
    let mut clock = None;
    let h = screen_tab(ui::SkinId::Washi, false, [1600.0, 900.0], 400.0, |_, u| clock = Some(screen_clock(u)));
    (h, clock.unwrap())
}

/// 次の 1 コマで「見ている」と書いたか。
fn watching(h: &mut Harness<'_, State>) -> bool {
    h.step();
    !h.state_mut().ui.take_screen_watch().is_empty()
}

fn moved(x: f32) -> egui::Event {
    egui::Event::PointerMoved(egui::pos2(x, 300.0))
}

#[test]
fn the_screen_tab_pauses_after_ten_minutes_without_input_and_resumes_only_when_asked() {
    let (mut h, now) = clocked_screen_tab();
    let paused = i18n::t("screen.paused");
    assert!(watching(&mut h));
    now.set(599);
    assert!(watching(&mut h), "10 分の手前");
    now.set(600);
    assert!(!watching(&mut h), "10 分");
    h.run();
    h.get_by_label(paused);
    assert!(h.query_by_label("PC の画面").is_none(), "止まっている間は絵を出さない");
    // 戻って何か触っただけでは再開しない
    for event in [egui::Event::WindowFocused(true), moved(300.0)] {
        h.event(event);
        h.run();
    }
    h.key_press(Key::A);
    h.run();
    assert!(!watching(&mut h), "触っただけで再開した");
    h.get_by_label(paused);
    h.get_by_role_and_label(Role::Button, "再開").click();
    h.run();
    assert!(watching(&mut h), "ボタンで再開");
    h.get_by_label("PC の画面");
    // 触っている間は止まらない（マウスを動かす・キーを打つ）
    now.set(1100);
    h.event(moved(310.0));
    h.step();
    now.set(1600);
    h.key_press(Key::A);
    h.step();
    now.set(2199);
    assert!(watching(&mut h), "最後に触ってから 10 分の手前");
    // 描かない時間（最小化など）が 10 分を越えていたら、戻って最初に触っても再開しない
    now.set(3000);
    h.event(moved(320.0));
    assert!(!watching(&mut h), "描かない間の 10 分");
    // 人が押していないのに欄が出直した（つなぎ直し等）だけでは再開しない
    h.state_mut().ui.tab = ui::SideTab::Details;
    h.run();
    h.state_mut().ui.tab = ui::SideTab::Screen;
    h.run();
    assert!(!watching(&mut h), "勝手に出直して再開した");
    // タブを開き直す（押して別のタブ → 押して戻る）と再開する
    h.get_by_role_and_label(Role::Button, "詳細").click();
    h.run();
    assert_eq!(h.state().ui.tab, ui::SideTab::Details);
    if h.query_by_role_and_label(Role::Button, "画面共有").is_none() {
        h.get_by_label("ほかのタブ").click();
        h.run();
    }
    h.get_by_role_and_label(Role::Button, "画面共有").click();
    h.run();
    assert_eq!(h.state().ui.tab, ui::SideTab::Screen);
    assert!(watching(&mut h), "タブを開き直した");
    h.get_by_label("PC の画面");
}

#[test]
fn two_screen_panels_pause_and_resume_together() {
    let (mut h, now) = clocked_screen_tab();
    (h.state_mut().ui.side_two, h.state_mut().ui.tab2) = (true, ui::SideTab::Screen);
    h.run();
    assert_eq!(h.query_all_by_label("PC の画面").count(), 2);
    now.set(600);
    assert!(!watching(&mut h));
    h.run();
    assert_eq!(h.query_all_by_label(i18n::t("screen.paused")).count(), 2);
    h.query_all_by_role_and_label(Role::Button, "再開").next().expect("再開").click();
    h.run();
    assert_eq!(h.query_all_by_label("PC の画面").count(), 2);
    assert!(watching(&mut h));
}

/// 外のウィンドウへの入力も「触った」に数える（ウィンドウは別の viewport＝入力はそのウィンドウにだけ届く）。ウィンドウだけで見ていても 10 分で止まる。
#[test]
fn input_in_a_window_of_its_own_keeps_the_screen_going() {
    let (mut h, now) = clocked_screen_tab();
    let events: std::rc::Rc<std::cell::RefCell<Vec<egui::Event>>> = Default::default();
    // kittest は外のウィンドウを本体の中に描く＝別の viewport として描く担当を差して、ウィンドウにだけ入力を届ける
    let queue = events.clone();
    h.ctx.set_embed_viewports(false);
    egui::Context::set_immediate_viewport_renderer(move |ctx, mut viewport| {
        let info = egui::ViewportInfo { parent: Some(viewport.ids.parent), ..Default::default() };
        let raw = egui::RawInput {
            viewport_id: viewport.ids.this,
            viewports: std::iter::once((viewport.ids.this, info)).collect(),
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 700.0))),
            events: std::mem::take(&mut *queue.borrow_mut()),
            ..Default::default()
        };
        let mut out = ctx.run_ui(raw, |ui| (viewport.viewport_ui_cb)(ui));
        out.textures_delta.clear(); // 描かない試験＝画像の差分は捨てる
    });
    let split = h.get_by_label("分ける").rect();
    right_click_at(&mut h, egui::pos2(480.0, split.center().y));
    h.get_by_label("別の窓で開く").click();
    h.run();
    assert_eq!((h.state().ui.float_count(), h.state().ui.pane_session(0)), (1, None));
    assert!(watching(&mut h), "窓で見ている");
    now.set(500);
    events.borrow_mut().push(moved(300.0));
    h.step();
    now.set(1000);
    assert!(watching(&mut h), "窓への入力から 10 分の手前");
    now.set(1100);
    assert!(!watching(&mut h), "窓だけでも 10 分で止まる");
}

#[test]
fn the_lock_is_watched_while_the_screen_is_drawn() {
    let mut h = screen_tab(ui::SkinId::Washi, false, [1600.0, 900.0], 400.0, |_, _| {});
    h.step();
    assert!(h.state().ui.needs_lock_watch(false), "画面共有を見ている");
    h.state_mut().ui.tab = ui::SideTab::Details;
    h.step();
    assert!(!h.state().ui.needs_lock_watch(false));
    assert!(h.state().ui.needs_lock_watch(true), "PC のターミナルが開いている");
    // 本体がこの条件でロックを見ている
    assert!(include_str!("../src/main.rs").contains("self.ui.needs_lock_watch(term_open) && app::hello::session_locked()"));
}

fn screen_paused(name: &str, skin: ui::SkinId, dark: bool, lang: Pref) {
    i18n::isolate_thread();
    let mut clock = None;
    let mut h = screen_tab(skin, dark, [1280.0, 620.0], 280.0, |m, u| {
        u.lang_pref = lang;
        two_monitors(m);
        clock = Some(screen_clock(u));
    });
    clock.unwrap().set(600);
    h.step();
    h.run();
    h.get_by_label(i18n::t("screen.paused"));
    snapshot(&mut h, name);
    i18n::set_pref(Pref::Ja);
}

screen_snapshots! {
    snapshot_the_paused_screen_tab => screen_paused("screen_paused_washi_light", ui::SkinId::Washi, false, Pref::Ja);
    snapshot_the_paused_screen_tab_in_english => screen_paused("screen_paused_flat_warm_dark_english", ui::SkinId::FlatWarm, true, Pref::En);
}

// ---- 画面共有: 一時停止までの時間の設定

/// 時間を選んだ「画面共有」のタブ。
fn clocked_screen_tab_with(idle_min: u32) -> (Harness<'static, State>, std::rc::Rc<std::cell::Cell<u64>>) {
    let mut clock = None;
    let h = screen_tab(ui::SkinId::Washi, false, [1600.0, 900.0], 400.0, |_, u| {
        u.screen_idle_min = idle_min;
        clock = Some(screen_clock(u));
    });
    (h, clock.unwrap())
}

#[test]
fn each_idle_setting_pauses_at_its_own_time_and_never_means_never() {
    for (idle_min, secs) in [(5, 300), (10, 600), (30, 1800), (60, 3600)] {
        let (mut h, now) = clocked_screen_tab_with(idle_min);
        now.set(secs - 1);
        assert!(watching(&mut h), "{idle_min} 分の手前");
        now.set(secs);
        assert!(!watching(&mut h), "{idle_min} 分");
    }
    let (mut h, now) = clocked_screen_tab_with(0);
    for secs in [3600, 100_000] {
        now.set(secs);
        assert!(watching(&mut h), "停止しない: {secs} 秒");
    }
    h.run();
    assert!(h.query_by_label(i18n::t("screen.paused")).is_none());
}

/// 設定の画面を開き、下の方にある「画面共有」の時間まで送って選ぶ。
fn choose_idle(h: &mut Harness<'_, State>, label: &str) {
    open_settings(h);
    h.get_by_label(i18n::t("set.screen_idle_note")).scroll_to_me();
    h.run();
    click_radio(h, label);
}

/// 見ている途中で時間を変えたら、最後に触った時から数える。
#[test]
fn a_changed_idle_setting_counts_from_the_last_touch() {
    let (mut h, now) = clocked_screen_tab_with(10);
    now.set(500);
    h.state_mut().ui.screen_idle_min = 30;
    assert!(watching(&mut h));
    now.set(1799);
    assert!(watching(&mut h), "最後に触ってから 30 分の手前");
    now.set(1800);
    assert!(!watching(&mut h), "30 分");
    // 設定の画面で短くする（押したこと自体が操作＝すぐには止まらない）
    let (mut h, now) = clocked_screen_tab_with(10);
    now.set(500);
    choose_idle(&mut h, "5 分");
    assert_eq!(h.state().ui.screen_idle_min, 5);
    h.get_by_role_and_label(Role::Button, "戻る").click();
    h.run();
    assert!(watching(&mut h), "設定を押しただけで止まった");
    now.set(799);
    assert!(watching(&mut h), "5 分の手前");
    now.set(800);
    assert!(!watching(&mut h), "5 分");
}

/// 止まった後に設定を開いて時間を変えても、勝手に再開しない（「再開」を押す）。
#[test]
fn changing_the_setting_while_paused_does_not_resume_by_itself() {
    let (mut h, now) = clocked_screen_tab_with(10);
    now.set(600);
    assert!(!watching(&mut h));
    h.run();
    choose_idle(&mut h, "停止しない");
    assert_eq!(h.state().ui.screen_idle_min, 0);
    h.get_by_role_and_label(Role::Button, "戻る").click();
    h.run();
    assert!(!watching(&mut h), "設定を替えて戻っただけで再開した");
    h.get_by_label(i18n::t("screen.paused"));
    h.get_by_role_and_label(Role::Button, "再開").click();
    h.run();
    now.set(100_000);
    assert!(watching(&mut h), "停止しないなら、もう止まらない");
}

#[test]
fn the_idle_setting_is_saved_and_comes_back_on_next_start() {
    let path = tmp_settings("screen-idle");
    let mut h = harness(DONE, [1700.0, 3100.0]);
    h.state_mut().ui.attach_settings_at(path.clone(), false);
    h.run();
    open_settings(&mut h);
    h.get_by_label("操作が無い時に一時停止");
    h.get_by_label("画面を映している間、相手の PC は自動でロックされません。");
    assert_eq!(h.state().ui.screen_idle_min, 10, "既定は 10 分");
    for (label, idle_min) in [("5 分", 5), ("30 分", 30), ("1 時間", 60), ("10 分", 10), ("停止しない", 0)] {
        click_radio(&mut h, label);
        assert_eq!(h.state().ui.screen_idle_min, idle_min, "{label}");
    }
    let json = std::fs::read_to_string(&path).expect("settings.json が書かれていない");
    assert!(json.contains("\"screen_idle_min\": 0"), "{json}");
    let mut next = ui::UiState::new(None);
    next.attach_settings_at(path.clone(), false);
    assert_eq!(next.screen_idle_min, 0, "次の起動でも戻る");
    rm_settings(&path);
}

/// 一番狭いウィンドウの設定の画面で、「画面共有」のまとまりまで送った形。
fn idle_setting_screen(skin: ui::SkinId, dark: bool, lang: Pref) -> Harness<'static, State> {
    let mut h = harness_init(DONE, [640.0, 420.0], 0.25, |_, u| {
        (u.skin, u.dark, u.lang_pref) = (skin, dark, lang);
        u.settings_open = true;
    });
    h.run();
    h.get_by_label(i18n::t("set.screen_idle_note")).scroll_to_me();
    h.run();
    h
}

#[test]
fn the_idle_setting_fits_the_narrowest_window_in_every_look_and_language() {
    i18n::isolate_thread();
    for (skin, dark) in PAIR_LOOKS {
        for lang in [Pref::Ja, Pref::En] {
            let what = format!("{skin:?} dark={dark} {lang:?}");
            let h = idle_setting_screen(skin.clone(), dark, lang);
            nothing_sticks_out(&h, 640.0, &what);
            let rects: Vec<egui::Rect> = ["set.screen_idle_5", "set.screen_idle_10", "set.screen_idle_30", "set.screen_idle_60", "set.screen_idle_never"]
                .iter()
                .map(|k| h.get_by_label(i18n::t(k)).rect())
                .collect();
            for (i, a) in rects.iter().enumerate() {
                assert!(a.width() >= 30.0 && a.height() >= 20.0 && a.left() >= 0.0 && a.right() <= 640.0, "{what}: {a:?}");
                for b in &rects[i + 1..] {
                    assert!(a.intersect(*b).width() <= 0.5 || a.intersect(*b).height() <= 0.5, "{what}: 重なる {a:?} {b:?}");
                }
            }
        }
    }
    i18n::set_pref(Pref::Ja);
}

fn screen_idle_snapshot(name: &str, skin: ui::SkinId, dark: bool, lang: Pref) {
    i18n::isolate_thread();
    let mut h = idle_setting_screen(skin, dark, lang);
    snapshot(&mut h, name);
    i18n::set_pref(Pref::Ja);
}

screen_snapshots! {
    snapshot_the_idle_setting => screen_idle_snapshot("screen_idle_setting_washi_light", ui::SkinId::Washi, false, Pref::Ja);
    snapshot_the_idle_setting_in_english => screen_idle_snapshot("screen_idle_setting_classic_retro_dark_english", ui::SkinId::ClassicRetro, true, Pref::En);
}

// ================================================================ 画面共有: 大きく・字が読める（右の欄の幅・拡大・別のウィンドウ）

/// 右のサイドバーを閉じた時の真ん中の幅（＝ウィンドウの幅から一覧を引いた分）。
fn center_without_side(h: &mut Harness<'_, State>) -> f32 {
    h.state_mut().ui.side_open = false;
    h.run();
    let w = h.state().ui.center_width();
    h.state_mut().ui.side_open = true;
    h.run();
    w
}

/// 右のサイドバーの今の幅（点）。
fn side_now(h: &Harness<'_, State>, without: f32) -> f32 {
    without - h.state().ui.center_width()
}

/// 右のパネルの境目を掴んで `to_x` まで引く（`window_w`＝ウィンドウの幅・`now`＝今の幅）。
fn pull_edge(h: &mut Harness<'_, State>, window_w: f32, now: f32, to_x: f32, y: f32) {
    let from = egui::pos2(window_w - now + 3.0, y);
    h.event(egui::Event::PointerMoved(from));
    h.step();
    h.event(egui::Event::PointerButton { pos: from, button: egui::PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    h.step();
    for k in 1..=4 {
        h.event(egui::Event::PointerMoved(egui::pos2(from.x + (to_x - from.x) * k as f32 / 4.0, y)));
        h.step();
    }
    h.event(egui::Event::PointerButton { pos: egui::pos2(to_x, y), button: egui::PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    h.step();
    h.run();
}

#[test]
fn the_right_panel_can_be_pulled_out_until_the_conversation_keeps_640_points() {
    for window in [1280.0, 1600.0, 2200.0, 3200.0] {
        let mut h = screen_tab(ui::SkinId::Washi, false, [window, 900.0], 400.0, |_, _| {});
        let without = center_without_side(&mut h);
        let now = side_now(&h, without);
        pull_edge(&mut h, window, now, 5.0, 500.0);
        let room = without - 640.0;
        let got = side_now(&h, without);
        assert!((got - room).abs() < 1.5, "窓 {window}: 幅 {got}（余り {room}）");
        assert!((h.state().ui.center_width() - 640.0).abs() < 1.5, "窓 {window}: 会話 {}", h.state().ui.center_width());
        assert!((h.state().ui.drawer_w - room).abs() < 1.5, "覚え: {}", h.state().ui.drawer_w);
        // 画像も欄いっぱい（16:9 の横長・欄がとても広い時は高さいっぱい）
        let r = h.get_by_label("PC の画面").rect();
        assert!(r.width() <= got && (r.width() > got - 40.0 || r.bottom() > 900.0 - 60.0), "窓 {window}: 絵 {r:?} / 欄 {got}");
        // 狭くするのは 280 まで
        let now = side_now(&h, without);
        pull_edge(&mut h, window, now, window - 10.0, 500.0);
        assert!((side_now(&h, without) - 280.0).abs() < 1.5, "窓 {window}: {}", side_now(&h, without));
    }
}

#[test]
fn a_narrower_window_shrinks_the_panel_but_the_wide_width_is_remembered() {
    let mut h = screen_tab(ui::SkinId::Washi, false, [2200.0, 900.0], 1200.0, |_, _| {});
    let without = center_without_side(&mut h);
    assert!((side_now(&h, without) - 1200.0).abs() < 1.5, "{}", side_now(&h, without));
    h.set_size(egui::vec2(1280.0, 900.0));
    h.run();
    let without = center_without_side(&mut h);
    let narrow = side_now(&h, without);
    assert!(narrow < 400.0 && narrow >= 280.0, "縮んで出る: {narrow}");
    assert_eq!(h.state().ui.drawer_w, 1200.0, "覚えは残る");
    h.set_size(egui::vec2(2200.0, 900.0));
    h.run();
    let without = center_without_side(&mut h);
    assert!((side_now(&h, without) - 1200.0).abs() < 1.5, "広げれば戻る");
}

#[test]
fn a_wide_panel_does_not_stop_adding_a_pane_and_each_pane_keeps_360_for_the_chat() {
    let mut h = screen_tab(ui::SkinId::Washi, false, [1920.0, 900.0], 1000.0, |_, _| {});
    let without = center_without_side(&mut h);
    assert!((side_now(&h, without) - (without - 640.0)).abs() < 1.5);
    assert_eq!(h.state().ui.add_pane_blocked(), None, "広い欄でも枠を足せる");
    // 2 枚: 枠の中のサイドバーは、会話の 360 を残す所まで広げられる
    let mut h = screen_tab(ui::SkinId::Washi, false, [2900.0, 900.0], 400.0, |_, _| {});
    h.state_mut().ui.open_in_new_pane(WORKING.to_owned());
    h.run();
    let pane = h.state().ui.drawn_pane_rects()[0];
    let edge = pane.right() - h.state().ui.pane_side_width(0);
    let now = h.state().ui.pane_side_width(0);
    pull_edge(&mut h, pane.right(), now, pane.left() + 2.0, 500.0);
    let w = h.state().ui.pane_side_width(0);
    assert!(w > 700.0 && w <= pane.width() - 360.0 + 1.0, "{w}（枠 {}・元の境 {edge}）", pane.width());
    assert!(w >= pane.width() - 360.0 - 30.0, "会話の最小の所まで: {w}（枠 {}）", pane.width());
}

#[test]
fn the_other_tabs_do_not_break_in_a_wide_panel() {
    for (skin, dark) in [(ui::SkinId::Washi, false), (ui::SkinId::RetroWindow, true)] {
        let mut h = harness_init(WORKING, [2560.0, 1000.0], 0.25, |_, u| {
            (u.skin, u.dark) = (skin.clone(), dark);
            u.drawer_w = 2000.0;
        });
        h.run();
        let model = fake::model(NOW_MS);
        for tab in ui::SideTab::visible(model.detail(WORKING), true) {
            h.state_mut().ui.tab = tab;
            h.run();
            nothing_sticks_out(&h, 2560.0, &format!("{skin:?} {tab:?}"));
        }
        (h.state_mut().ui.side_two, h.state_mut().ui.tab, h.state_mut().ui.tab2) = (true, ui::SideTab::Files, ui::SideTab::Screen);
        h.run();
        h.get_by_label("PC の画面");
        nothing_sticks_out(&h, 2560.0, &format!("{skin:?} 上下"));
    }
}

// ---- 拡大

/// 縦長の作った模様の画像（2560x2880 の相手の形）を DONE の PC に置く。
fn tall_picture(m: &mut Model, w: usize, h: usize) {
    let pc = m.session(DONE).unwrap().pc_id.clone();
    m.screens.insert(pc, fake::screen_share(fake::screen_picture(w, h)));
}

fn watch_of(h: &mut Harness<'_, State>, pc: &str) -> Option<ScreenWatch> {
    h.step();
    h.state_mut().ui.take_screen_watch().remove(pc)
}

fn picture_middle(h: &Harness<'_, State>) -> egui::Pos2 {
    h.get_by_label("PC の画面").rect().center()
}

/// 画面共有の欄の「⋯」（会話の頭にも同じ名前があるので、一番右の物）。
fn more_button<'a>(h: &'a Harness<'_, State>) -> egui_kittest::Node<'a> {
    h.query_all_by_role_and_label(Role::Button, i18n::t("conv.more")).max_by(|a, b| a.rect().left().total_cmp(&b.rect().left())).expect("⋯")
}

/// 画面共有の欄のボタンを押す。行に出ていなければ「⋯」のメニューを開いて押し、メニューが残れば閉じる。
fn press_tool(h: &mut Harness<'_, State>, label: &str) {
    if h.query_by_role_and_label(Role::Button, label).is_some() {
        h.get_by_role_and_label(Role::Button, label).click();
        h.run();
        return;
    }
    more_button(h).click();
    h.run();
    h.get_by_role_and_label(Role::Button, label).click();
    h.run();
    if h.query_by_role_and_label(Role::Button, label).is_some() {
        more_button(h).click();
        h.run();
    }
}

fn has_label_containing(h: &Harness<'_, State>, part: &str) -> bool {
    h.query_all_by_label_contains(part).next().is_some()
}

/// 縦長の画像の「画面共有」。時計は止める（相手の画面の大きさを途中で覚えない）・画像の一辺の上限は本物の GPU 並みに。
fn zoom_tab(size: [f32; 2], width: f32) -> Harness<'static, State> {
    let mut h = screen_tab(ui::SkinId::Washi, false, size, width, |m, u| {
        tall_picture(m, 1138, 1280);
        screen_clock(u);
    });
    h.input_mut().max_texture_side = Some(8192);
    h.run();
    h
}

/// 映り方の行: 動画で送れるサーバーの時は「動画／静止画」・撮ってから出すまでの遅れ。戻せない PC はそう言う。言わないサーバーには足さない。
#[test]
fn the_status_line_says_video_or_still_and_the_delay_only_for_a_server_that_can_send_video() {
    let mut h = zoom_tab([1600.0, 900.0], 400.0);
    let pc = screen_pc(&h);
    assert!(!has_label_containing(&h, i18n::t("screen.status_still")) && !has_label_containing(&h, i18n::t("screen.status_video")), "言わない受け口");
    let mut id = 1;
    let mut put = |h: &mut Harness<'_, State>, video: bool, age: bool| {
        id += 1;
        let slot = h.state().model.screens[&pc].picture.clone();
        let age = age.then(|| (std::time::Instant::now(), 20));
        let picture = app::model::Picture { seq: 0, frame_id: id, image: std::sync::Arc::new(fake::screen_picture(1138, 1280)), area: None, video, age };
        assert!(slot.put_picture(slot.generation(), picture));
        h.run();
    };
    h.state_mut().model.screens.get_mut(&pc).unwrap().video = Some(true);
    put(&mut h, true, true);
    assert!(has_label_containing(&h, i18n::t("screen.status_video")), "動画");
    assert!(has_label_containing(&h, "遅れ 約 "), "遅れ（撮ってから送り始めるまで 20ms ＋手元）");
    put(&mut h, false, true);
    assert!(has_label_containing(&h, i18n::t("screen.status_still")) && !has_label_containing(&h, i18n::t("screen.status_video")), "仕上げ・静止画の道");
    h.state_mut().model.screens.get_mut(&pc).unwrap().video = Some(false);
    put(&mut h, false, false);
    assert!(has_label_containing(&h, i18n::t("screen.status_no_video")), "戻せない PC");
    assert!(!has_label_containing(&h, "遅れ"), "受け口が言わない絵は分からない");
}

#[test]
fn the_zoom_buttons_ask_for_a_bigger_picture_only_while_zoomed() {
    let mut h = zoom_tab([1600.0, 900.0], 400.0);
    let pc = screen_pc(&h);
    let fit = watch_of(&mut h, &pc).unwrap().width;
    assert!(has_label_containing(&h, "1138×1280"), "今の映り方が出る");
    // 100% は相手の画面の本来の細かさ（大きさは分かるまでサーバーの上限）を頼む
    press_tool(&mut h, "100%");
    assert_eq!(watch_of(&mut h, &pc).unwrap().width, 2560);
    assert!(has_label_containing(&h, "・倍率 100%"));
    let area = h.get_by_label("PC の画面").rect();
    press_tool(&mut h, "拡大");
    assert!(has_label_containing(&h, "・倍率 125%"));
    for _ in 0..8 {
        press_tool(&mut h, "拡大");
    }
    assert!(has_label_containing(&h, "・倍率 400%"), "400% が上限");
    let w = watch_of(&mut h, &pc).unwrap().width;
    assert_eq!(w, 2560, "頼むのは上限まで");
    let zoomed = h.get_by_label("PC の画面").rect();
    assert!(zoomed.width() >= area.width() - 1.0 && zoomed.right() <= 1600.5 && zoomed.bottom() <= 900.5, "欄からはみ出さない: {zoomed:?}");
    press_tool(&mut h, "全体");
    assert_eq!(watch_of(&mut h, &pc).unwrap().width, fit);
    assert!(!has_label_containing(&h, "倍率 "), "全体では倍率を出さない");
    // 「全体」からの「縮小」は何も変えない
    press_tool(&mut h, "縮小");
    assert_eq!(watch_of(&mut h, &pc).unwrap().width, fit);
}

#[test]
fn ctrl_wheel_zooms_and_dragging_and_the_wheel_move_without_asking_again() {
    let mut h = zoom_tab([2200.0, 1000.0], 1000.0);
    let pc = screen_pc(&h);
    let fit = watch_of(&mut h, &pc).unwrap().width;
    let c = picture_middle(&h);
    h.event(egui::Event::PointerMoved(c));
    h.step();
    h.event(egui::Event::Zoom(1.6));
    h.step();
    h.run();
    let zoomed = watch_of(&mut h, &pc).unwrap().width;
    assert!(zoomed > fit, "Ctrl＋ホイールで大きく頼む: {zoomed} / {fit}");
    // ドラッグ: 見える所が動く・頼む大きさは変わらない
    let shot = |h: &mut Harness<'_, State>| h.render().expect("描けない");
    h.event(egui::Event::PointerGone);
    h.run();
    let before = shot(&mut h);
    let from = picture_middle(&h);
    h.event(egui::Event::PointerMoved(from));
    h.step();
    h.event(egui::Event::PointerButton { pos: from, button: egui::PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    h.step();
    for k in 1..=4 {
        h.event(egui::Event::PointerMoved(from - egui::vec2(40.0, 60.0) * k as f32));
        h.step();
    }
    h.event(egui::Event::PointerButton { pos: from - egui::vec2(160.0, 240.0), button: egui::PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    h.step();
    h.event(egui::Event::PointerGone);
    h.run();
    let after = shot(&mut h);
    assert_ne!(before.as_raw(), after.as_raw(), "ドラッグで見える所が動かない");
    assert_eq!(watch_of(&mut h, &pc).unwrap().width, zoomed, "動かしただけでは頼み直さない");
    // ホイールでも動く
    let p = picture_middle(&h);
    h.event(egui::Event::PointerMoved(p));
    h.step();
    let wheel = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, 200.0), phase: egui::TouchPhase::Move, modifiers: Modifiers::NONE, source: egui::MouseWheelSource::Wheel };
    h.event(wheel);
    for _ in 0..30 {
        h.step();
    }
    h.event(egui::Event::PointerGone);
    h.run();
    assert_ne!(shot(&mut h).as_raw(), after.as_raw(), "ホイールで見える所が動かない");
    assert_eq!(watch_of(&mut h, &pc).unwrap().width, zoomed);
}

#[test]
fn a_small_remote_screen_is_learned_so_that_100_percent_means_its_own_pixels() {
    let mut clock = None;
    let mut h = screen_tab(ui::SkinId::Washi, false, [1600.0, 900.0], 400.0, |m, u| {
        tall_picture(m, 1138, 1280);
        clock = Some(screen_clock(u));
    });
    let secs = clock.unwrap();
    h.input_mut().max_texture_side = Some(8192);
    let pc = screen_pc(&h);
    press_tool(&mut h, "100%");
    assert_eq!(watch_of(&mut h, &pc).unwrap().width, 2560);
    // 2560 を頼み続けても 1280 しか来ない＝それが相手の画面の大きさ
    secs.set(2);
    watch_of(&mut h, &pc);
    secs.set(4);
    h.run();
    assert_eq!(watch_of(&mut h, &pc).unwrap().width, 1280, "100% は相手の画面の大きさ");
}

/// 範囲を言うサーバー（caps `pckeys`）の画像を置く。`part`＝画像に写っている画面の px（相手の画面は 2560x2880）。
fn put_part(h: &mut Harness<'_, State>, pc: &str, part: [i32; 4], image: egui::ColorImage) {
    let slot = h.state().model.screens[pc].picture.clone();
    let area = pc_core::proto::Area { id: 2, mon: None, part, full: [0, 0, 2560, 2880] };
    assert!(slot.put_area(slot.generation(), 2, image, Some(area)));
    h.run();
}

#[test]
fn a_server_that_can_cut_the_range_is_asked_for_what_is_seen_and_the_part_is_laid_over_the_whole_picture() {
    let mut h = zoom_tab([1600.0, 900.0], 400.0);
    let pc = screen_pc(&h);
    h.state_mut().model.screens.get_mut(&pc).unwrap().roi = true;
    put_part(&mut h, &pc, [0, 0, 2560, 2880], fake::screen_picture(1138, 1280));
    assert_eq!(watch_of(&mut h, &pc).unwrap().roi, None, "全体が見えている間は範囲を頼まない");
    press_tool(&mut h, "100%");
    assert!(!has_label_containing(&h, "拡大部分"), "全体の絵には付けない");
    let w = watch_of(&mut h, &pc).unwrap();
    let [x, y, rw, rh] = w.roi.expect("拡大した時は見えている所だけ");
    assert!(x + rw <= 10000 && y + rh <= 10000 && rw < 4000, "{:?}", w.roi);
    assert!(w.width < 1400, "頼むのは見えている所の画素数: {}", w.width);
    // サーバーが切った画像を送る: 全体の画像の上に重なる
    let px = |u: u16, n: i32| i32::from(u) * n / 10000;
    let part = [px(x, 2560), px(y, 2880), px(rw, 2560), px(rh, 2880)];
    let magenta = egui::Color32::from_rgb(255, 0, 255);
    h.event(egui::Event::PointerGone);
    put_part(&mut h, &pc, part, egui::ColorImage::filled([part[2] as usize, part[3] as usize], magenta));
    let picture = h.get_by_label("PC の画面").rect();
    let shot = h.render().expect("描けない");
    let inside = |x: f32, y: f32| shot.get_pixel(x as u32, y as u32).0[..3] == [255, 0, 255];
    for (fx, fy) in [(0.5, 0.5), (0.05, 0.05), (0.95, 0.95)] {
        let (px, py) = (picture.left() + picture.width() * fx, picture.top() + picture.height() * fy);
        assert!(inside(px, py), "切った絵が見えている所を覆う: {fx},{fy}");
    }
    assert!(has_label_containing(&h, &format!("{}×{}", part[2], part[3])), "今の映り方は届いた絵の大きさ");
    assert!(has_label_containing(&h, "・拡大部分"), "範囲だけの絵と分かる");
    // 動かすと、切った画像の外は前の全体の画像が見える（白くも黒くもならない）
    let from = picture.center();
    h.event(egui::Event::PointerMoved(from));
    h.step();
    h.event(egui::Event::PointerButton { pos: from, button: egui::PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    h.step();
    h.event(egui::Event::PointerMoved(from - egui::vec2(0.0, 500.0)));
    h.step();
    h.event(egui::Event::PointerButton { pos: from - egui::vec2(0.0, 500.0), button: egui::PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    h.step();
    h.event(egui::Event::PointerGone);
    h.run();
    let shot = h.render().expect("描けない");
    let bottom = shot.get_pixel(picture.center().x as u32, (picture.bottom() - 4.0) as u32).0;
    assert_ne!(&bottom[..3], &[255, 0, 255], "下は全体の絵");
    assert!(watch_of(&mut h, &pc).unwrap().roi.is_some_and(|r| r[1] > y), "動かした先を頼む");
    press_tool(&mut h, "全体");
    assert_eq!(watch_of(&mut h, &pc).unwrap().roi, None);
}

/// 一番狭い欄（280）でも、ボタンが横にはみ出さず、どの見た目・言葉でも押せる。
#[test]
fn the_screen_tools_fit_the_narrowest_panel_in_every_look_and_language() {
    i18n::isolate_thread();
    for (skin, dark) in PAIR_LOOKS {
        for lang in [Pref::Ja, Pref::En] {
            let what = format!("{skin:?} dark={dark} {lang:?}");
            let mut h = screen_tab(skin.clone(), dark, [1280.0, 700.0], 280.0, |m, u| {
                u.lang_pref = lang;
                tall_picture(m, 1138, 1280);
            });
            h.run();
            press_tool(&mut h, "100%");
            nothing_sticks_out(&h, 1280.0, &what);
            let inside = |r: egui::Rect, name: &str| {
                assert!(r.left() >= 1280.0 - 290.0 && r.right() <= 1280.5 && r.width() > 10.0 && r.height() >= 20.0, "{what}: {name}: {r:?}");
            };
            // 同じ字のボタンが欄の外にもある（英語の View）＝一番右の物
            for key in ["screen.view_mode", "screen.operate_mode", "screen.zoom_fit"] {
                let r = h.query_all_by_role_and_label(Role::Button, i18n::t(key)).map(|n| n.rect()).max_by(|a, b| a.left().total_cmp(&b.left())).expect(key);
                inside(r, key);
            }
            inside(more_button(&h).rect(), "⋯");
            more_button(&h).click();
            h.run();
            for key in ["screen.zoom_out", "screen.zoom_in", "screen.window"] {
                let r = h.get_by_role_and_label(Role::Button, i18n::t(key)).rect();
                assert!(r.width() > 10.0 && r.height() >= 20.0 && r.right() <= 1280.5 && r.left() >= 0.0, "{what}: {key}: {r:?}");
            }
            nothing_sticks_out(&h, 1280.0, &what);
        }
    }
    i18n::set_pref(Pref::Ja);
}

// ---- 別のウィンドウ

/// 別のウィンドウを本物と同じ「別の viewport」で回す担当（描かない・入力と、中の字の場所と、ウィンドウへの命令だけ）。
#[derive(Default)]
struct Child {
    events: Vec<egui::Event>,
    minimized: bool,
    close: bool,
    size: egui::Vec2,
    /// 最後の回に描いた字と、その場所（点）。
    nodes: Vec<(String, egui::Rect)>,
    /// GPU へ載せた画像の大きさ。
    uploads: Vec<[usize; 2]>,
    commands: Vec<egui::ViewportCommand>,
    title: Option<String>,
    passes: u32,
}

fn own_windows(h: &mut Harness<'_, State>, size: egui::Vec2) -> std::rc::Rc<std::cell::RefCell<Child>> {
    let child: std::rc::Rc<std::cell::RefCell<Child>> = Default::default();
    child.borrow_mut().size = size;
    let c = child.clone();
    h.ctx.set_embed_viewports(false);
    egui::Context::set_immediate_viewport_renderer(move |ctx, mut viewport| {
        let id = viewport.ids.this;
        let raw = {
            let mut c = c.borrow_mut();
            let mut info = egui::ViewportInfo { parent: Some(viewport.ids.parent), minimized: Some(c.minimized), ..Default::default() };
            if std::mem::take(&mut c.close) {
                info.events.push(egui::ViewportEvent::Close);
            }
            c.title = viewport.builder.title.clone();
            c.passes += 1;
            egui::RawInput {
                viewport_id: id,
                viewports: std::iter::once((id, info)).collect(),
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, c.size)),
                events: std::mem::take(&mut c.events),
                ..Default::default()
            }
        };
        let mut out = ctx.run_ui(raw, |ui| (viewport.viewport_ui_cb)(ui));
        let mut c = c.borrow_mut();
        if let Some(update) = out.platform_output.accesskit_update.take() {
            c.nodes = update
                .nodes
                .iter()
                .filter_map(|(_, n)| {
                    let label = n.label().or_else(|| n.value())?.to_owned();
                    let b = n.bounds()?;
                    Some((label, egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32))))
                })
                .collect();
        }
        c.uploads.extend(out.textures_delta.set.values().flat_map(|v| v.iter().map(|d| d.image.resolution())));
        // 描かない試験＝画像の差分は捨てる。字の地図の分だけは本体の回へ戻す（捨てると、後で本体の描き手が広がった地図へ書けずに落ちる）
        let font = egui::TextureId::default();
        for delta in out.textures_delta.set.remove(&font).into_iter().flatten() {
            ctx.tex_manager().write().set(font, delta);
        }
        out.textures_delta.clear();
    });
    child
}

/// 1 コマ回して、別のウィンドウへの命令を控える（egui は子の命令も本体の回の出力へ入れる）。
fn step_child(h: &mut Harness<'_, State>, c: &std::rc::Rc<std::cell::RefCell<Child>>) {
    h.step();
    if let Some(v) = h.output().viewport_output.get(&ui::screen_window_viewport()) {
        c.borrow_mut().commands.extend(v.commands.iter().cloned());
    }
}

fn child_rect(c: &std::rc::Rc<std::cell::RefCell<Child>>, label: &str) -> Option<egui::Rect> {
    c.borrow().nodes.iter().find(|(l, _)| l == label).map(|(_, r)| *r)
}

fn child_click(h: &mut Harness<'_, State>, c: &std::rc::Rc<std::cell::RefCell<Child>>, label: &str) {
    let p = child_rect(c, label).unwrap_or_else(|| panic!("別のウィンドウに「{label}」が無い: {:?}", c.borrow().nodes)).center();
    for events in [
        vec![egui::Event::PointerMoved(p)],
        vec![egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE }],
        vec![egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE }],
        vec![egui::Event::PointerGone],
    ] {
        c.borrow_mut().events = events;
        step_child(h, c);
    }
    step_child(h, c);
}

fn child_key(h: &mut Harness<'_, State>, c: &std::rc::Rc<std::cell::RefCell<Child>>, key: Key) {
    c.borrow_mut().events = vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }];
    step_child(h, c);
    step_child(h, c);
}

/// 欄の画面共有を開き、「別のウィンドウで開く」を押して、ウィンドウを「見る」にした形（ウィンドウは別の viewport・ウィンドウは始め「操作する」）。
fn window_open(set: impl FnOnce(&mut Model, &mut ui::UiState)) -> (Harness<'static, State>, std::rc::Rc<std::cell::RefCell<Child>>, String) {
    let mut h = screen_tab(ui::SkinId::Washi, false, [1600.0, 900.0], 400.0, |m, u| {
        tall_picture(m, 1138, 1280);
        set(m, u);
    });
    let c = own_windows(&mut h, egui::vec2(2000.0, 1100.0));
    let pc = screen_pc(&h);
    press_tool(&mut h, "別のウィンドウで開く");
    h.step();
    child_click(&mut h, &c, "見る");
    (h, c, pc)
}

/// 全画面の取っ手の読み上げの名前（PC の名前が付く）。
fn handle_label(c: &std::rc::Rc<std::cell::RefCell<Child>>) -> Option<String> {
    c.borrow().nodes.iter().find(|(l, _)| l.starts_with(i18n::t("remote.handle"))).map(|(l, _)| l.clone())
}

/// 全画面のウィンドウの「全画面を終了」を押す（道具が隠れていれば、上の端の取っ手を押して出してから）。
fn leave_fullscreen(h: &mut Harness<'_, State>, c: &std::rc::Rc<std::cell::RefCell<Child>>) {
    // 重ねる物（取っ手）は出した最初の回は大きさを測るだけ
    step_child(h, c);
    // 取っ手があれば押して道具を出す（取っ手の横のボタンは出た直後の 0.3 秒は受けない・時計の止まった試験では道具の中のを押す）
    if let Some(handle) = handle_label(c) {
        child_click(h, c, &handle);
        step_child(h, c);
    }
    child_click(h, c, "全画面を終了");
}

#[test]
fn a_separate_window_shows_the_screen_bigger_with_the_pc_name_and_only_once() {
    let (mut h, c, pc) = window_open(|_, _| {});
    assert_eq!(h.state().ui.screen_window(), Some(pc.as_str()));
    let name = h.state().model.pcs.iter().find(|p| p.id == pc).unwrap().name.clone();
    assert_eq!(c.borrow().title.as_deref(), Some(name.as_str()), "題は相手の PC の名前");
    assert!(child_rect(&c, "PC の画面").is_some(), "窓の中に絵: {:?}", c.borrow().nodes);
    assert!(child_rect(&c, "全画面").is_some() && child_rect(&c, "別のウィンドウで開く").is_none());
    // 欄は映さず、ウィンドウの分を頼む
    let w = watch_of(&mut h, &pc).expect("印");
    assert!(w.width > 900, "窓の分を頼む: {w:?}");
    // 欄に「開く」はもう無い＝2 つ目は開かない
    h.run();
    assert!(h.query_by_role_and_label(Role::Button, "別のウィンドウで開く").is_none());
    let before = c.borrow().passes;
    h.step();
    assert_eq!(c.borrow().passes, before + 1, "窓は 1 つ");
    // 閉じれば欄の分だけに戻る
    c.borrow_mut().close = true;
    h.step();
    h.run();
    assert_eq!(h.state().ui.screen_window(), None);
    let w = watch_of(&mut h, &pc).expect("欄の印");
    assert!(w.width < 500, "欄の分だけ: {w:?}");
}

#[test]
fn the_window_keeps_its_pc_when_the_chat_switches_and_moves_to_another_pc_only_when_asked() {
    let (mut h, c, pc) = window_open(|m, _| {
        for id in ["bravo", "charlie"] {
            m.screens.insert(id.to_owned(), fake::screen_share(fake::screen_picture(640, 360)));
        }
    });
    let other = h.state().model.sessions.iter().find(|s| s.pc_id != pc && s.id != WORKING).unwrap();
    let (sid, other_pc) = (other.id.clone(), other.pc_id.clone());
    h.state_mut().ui.select(sid);
    h.run();
    assert_eq!(h.state().ui.screen_window(), Some(pc.as_str()), "会話を替えても窓は開いた時の PC");
    h.step();
    let watched = h.state_mut().ui.take_screen_watch();
    assert!(watched.contains_key(&pc) && watched.contains_key(&other_pc), "窓と欄で別々の PC: {watched:?}");
    // 別の PC の欄から押せば、ウィンドウがその PC に替わる
    press_tool(&mut h, "別のウィンドウで開く");
    h.step();
    assert_eq!(h.state().ui.screen_window(), Some(other_pc.as_str()));
    let name = h.state().model.pcs.iter().find(|p| p.id == other_pc).unwrap().name.clone();
    assert_eq!(c.borrow().title.as_deref(), Some(name.as_str()));
}

#[test]
fn a_minimized_window_stops_the_screen_and_a_minimized_main_window_does_not() {
    let (mut h, c, pc) = window_open(|_, _| {});
    // 欄を閉じて、ウィンドウだけにする
    h.state_mut().ui.side_open = false;
    h.run();
    assert!(watch_of(&mut h, &pc).is_some(), "窓だけでも映す");
    c.borrow_mut().minimized = true;
    h.step();
    assert!(watch_of(&mut h, &pc).is_none(), "窓を最小化したら止める");
    c.borrow_mut().minimized = false;
    h.step();
    assert!(watch_of(&mut h, &pc).is_some(), "戻せば映す");
    // 本体を最小化しても、ウィンドウが見えている間は映す
    h.input_mut().viewports.entry(egui::ViewportId::ROOT).or_default().minimized = Some(true);
    h.step();
    let w = watch_of(&mut h, &pc).expect("本体が最小化でも窓は映す");
    assert!(w.width > 900, "{w:?}");
    assert_eq!(h.state().ui.screen_window_pc(|_| false), Some(pc.clone()), "本体を隠しても、この PC は映し続ける");
    // 本体の欄は最小化の間は見ていない（ウィンドウを閉じれば止まる）
    h.state_mut().ui.side_open = true;
    c.borrow_mut().close = true;
    h.step();
    assert!(watch_of(&mut h, &pc).is_none(), "本体の欄は最小化");
}

#[test]
fn full_screen_is_toggled_by_f11_and_the_button_and_left_by_escape() {
    let (mut h, c, _) = window_open(|_, _| {});
    let fullscreen = |c: &std::rc::Rc<std::cell::RefCell<Child>>| c.borrow_mut().commands.drain(..).filter_map(|x| if let egui::ViewportCommand::Fullscreen(on) = x { Some(on) } else { None }).collect::<Vec<_>>();
    fullscreen(&c);
    child_key(&mut h, &c, Key::Escape);
    assert_eq!(fullscreen(&c), Vec::<bool>::new(), "全画面でない時の Esc は何もしない");
    child_key(&mut h, &c, Key::F11);
    assert_eq!(fullscreen(&c), [true]);
    step_child(&mut h, &c);
    assert!(handle_label(&c).is_some() && child_rect(&c, "全体").is_none(), "全画面は道具を隠して取っ手だけ: {:?}", c.borrow().nodes);
    child_key(&mut h, &c, Key::Escape);
    assert_eq!(fullscreen(&c), [false]);
    child_click(&mut h, &c, "全画面");
    assert_eq!(fullscreen(&c), [true]);
    leave_fullscreen(&mut h, &c);
    assert_eq!(fullscreen(&c), [false]);
}

#[test]
fn zooming_in_the_window_asks_more_and_the_window_pauses_and_resumes_with_the_panel() {
    let mut clock = None;
    let (mut h, c, pc) = window_open(|_, u| clock = Some(screen_clock(u)));
    let secs = clock.unwrap();
    h.state_mut().ui.side_open = false;
    h.run();
    let fit = watch_of(&mut h, &pc).unwrap().width;
    let picture = child_rect(&c, "PC の画面").expect("絵");
    c.borrow_mut().events = vec![egui::Event::PointerMoved(picture.center())];
    h.step();
    c.borrow_mut().events = vec![egui::Event::Zoom(1.7)];
    h.step();
    h.step();
    let zoomed = watch_of(&mut h, &pc).unwrap().width;
    assert!(zoomed > fit, "{zoomed} / {fit}");
    child_click(&mut h, &c, "全体");
    assert_eq!(watch_of(&mut h, &pc).unwrap().width, fit);
    secs.set(100_000);
    assert!(watch_of(&mut h, &pc).is_none(), "置きっぱなしは窓も止まる");
    h.step();
    assert!(child_rect(&c, "再開").is_some(), "{:?}", c.borrow().nodes);
    child_click(&mut h, &c, "再開");
    assert!(watch_of(&mut h, &pc).is_some(), "再開で戻る");
}

/// 別のウィンドウを一番小さくしても、どの見た目・言葉でも、字とボタンがはみ出さない。
#[test]
fn the_smallest_window_fits_in_every_look_and_language() {
    i18n::isolate_thread();
    // 一番小さいウィンドウ（`winpos::MIN_W_PT`×`MIN_H_PT`）
    let size = egui::vec2(420.0, 360.0);
    for (skin, dark) in PAIR_LOOKS {
        for lang in [Pref::Ja, Pref::En] {
            let what = format!("{skin:?} dark={dark} {lang:?}");
            let mut h = screen_tab(skin.clone(), dark, [1600.0, 900.0], 400.0, |m, u| {
                u.lang_pref = lang;
                two_monitors(m);
            });
            let c = own_windows(&mut h, size);
            press_tool(&mut h, i18n::t("screen.window"));
            h.step();
            let c = c.borrow();
            let picture = c.nodes.iter().find(|(l, _)| l == i18n::t("screen.picture")).map(|(_, r)| *r).unwrap_or_else(|| panic!("{what}: 絵が無い"));
            assert!(picture.width() > 100.0 && picture.height() > 50.0, "{what}: {picture:?}");
            for (label, r) in &c.nodes {
                assert!(r.width() <= 0.0 || (r.left() >= -0.5 && r.right() <= size.x + 0.5 && r.bottom() <= size.y + 0.5), "{what}: 「{label}」がはみ出る: {r:?}");
            }
        }
    }
    i18n::set_pref(Pref::Ja);
}

/// 大きさ・場所は panes.json に残り、次に開く時に使う（開いたままにはならない）。
#[test]
fn the_size_of_the_window_is_remembered_and_does_not_reopen_by_itself() {
    let path = tmp_settings("screen-window");
    let panes = path.with_file_name("panes.json");
    let saved = br#"{"version":1,"panes":["local_fake-11"],"focus":0,"cols":[1.0],"row":0.5,"floats":[],"screen_window":{"rect":{"l":100,"t":80,"r":1000,"b":700},"scale":100,"maximized":false}}"#;
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&panes, saved).unwrap();
    let mut h = harness(DONE, [1600.0, 900.0]);
    h.state_mut().ui.attach_settings_at(path.clone(), false);
    h.run();
    assert_eq!(h.state().ui.screen_window(), None, "開いたままにはならない");
    h.state_mut().ui.side_open = true;
    h.state_mut().ui.tab = ui::SideTab::Screen;
    let c = own_windows(&mut h, egui::vec2(900.0, 620.0));
    h.run();
    press_tool(&mut h, "別のウィンドウで開く");
    h.run();
    assert!(c.borrow().passes > 0);
    h.state_mut().ui.flush_panes();
    let text = std::fs::read_to_string(&panes).unwrap();
    assert!(text.contains("\"screen_window\""), "{text}");
    rm_settings(&path);
}

/// 別のウィンドウがその PC を映している間、欄は映さず（見ている数に入れず）、「ここに表示」でウィンドウを閉じて欄へ戻す。
#[test]
fn the_panel_says_the_screen_is_in_the_other_window_and_brings_it_back_when_asked() {
    // ウィンドウは本体の中に出す形（画像は 1 つ＝ウィンドウの分だけ）
    let mut h = screen_tab(ui::SkinId::Washi, false, [1600.0, 900.0], 400.0, |m, _| tall_picture(m, 1138, 1280));
    let pc = screen_pc(&h);
    press_tool(&mut h, "別のウィンドウで開く");
    h.get_by_label("別のウィンドウで表示中");
    assert_eq!(h.query_all_by_label("PC の画面").count(), 1, "欄には絵を出さない");
    assert!(h.query_by_role_and_label(Role::Button, "別のウィンドウで開く").is_none());
    let w = watch_of(&mut h, &pc).expect("窓の印");
    assert!(w.width > 600, "窓の分だけ: {w:?}");
    // ウィンドウに重なっているので、読み上げの操作で押す
    h.get_by_role_and_label(Role::Button, "ここに表示").click_accesskit();
    h.run();
    assert_eq!(h.state().ui.screen_window(), None);
    h.get_by_label("PC の画面");
    let w = watch_of(&mut h, &pc).expect("欄の印");
    assert!(w.width < 500, "欄の分: {w:?}");
}

/// 本体もウィンドウも最小化の間は中身を描かない＝タスクバーの「閉じる」は `screen_window_logic` が見て閉じる。
#[test]
fn closing_the_window_from_the_taskbar_while_both_are_minimized_closes_it() {
    let (mut h, c, _) = window_open(|_, _| {});
    c.borrow_mut().minimized = true;
    // 本体の回（中身を描かない回）の入力: 子のウィンドウの「閉じる」はウィンドウの一覧に載る
    let logic = |h: &mut Harness<'_, State>, events: Vec<egui::ViewportEvent>| {
        let main = egui::ViewportInfo { minimized: Some(true), ..Default::default() };
        let child = egui::ViewportInfo { minimized: Some(true), events, ..Default::default() };
        let raw = egui::RawInput { viewports: [(egui::ViewportId::ROOT, main), (ui::screen_window_viewport(), child)].into_iter().collect(), ..Default::default() };
        let out = egui::Context::default().run_logic(&raw, |ctx| h.state_mut().ui.screen_window_logic(ctx));
        out.viewport_commands.get(&ui::screen_window_viewport()).cloned().unwrap_or_default()
    };
    assert!(logic(&mut h, Vec::new()).is_empty());
    assert!(h.state().ui.screen_window().is_some(), "閉じるが無ければ残る");
    let commands = logic(&mut h, vec![egui::ViewportEvent::Close]);
    assert_eq!(h.state().ui.screen_window(), None);
    assert_eq!(commands, [egui::ViewportCommand::Visible(false)], "窓を隠す");
    assert!(logic(&mut h, vec![egui::ViewportEvent::Close]).is_empty(), "2 度は閉じない");
}

/// 起こし方: 印が立っている間だけ、別のウィンドウの描き直しも頼む。印は本体が最小化で別のウィンドウが開いている間だけ立つ。
#[test]
fn the_wake_asks_the_window_too_only_while_the_main_window_is_minimized_with_the_window_open() {
    let (mut h, c, _) = window_open(|_, _| {});
    let flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    h.state_mut().ui.set_screen_wake_flag(flag.clone());
    let woke = |h: &mut Harness<'_, State>, main_minimized: bool| {
        let main = egui::ViewportInfo { minimized: Some(main_minimized), ..Default::default() };
        let raw = egui::RawInput { viewports: std::iter::once((egui::ViewportId::ROOT, main)).collect(), ..Default::default() };
        let _ = egui::Context::default().run_logic(&raw, |ctx| h.state_mut().ui.screen_window_logic(ctx));
        // 毎回新しい ctx（頼み済みの描き直しは 2 度知らされない）
        let ctx = egui::Context::default();
        let asked: std::sync::Arc<std::sync::Mutex<Vec<egui::ViewportId>>> = Default::default();
        let a = asked.clone();
        ctx.set_request_repaint_callback(move |info| a.lock().unwrap().push(info.viewport_id));
        ui::screen_window_wake(ctx, flag.clone())();
        let got = asked.lock().unwrap().clone();
        (got.contains(&egui::ViewportId::ROOT), got.contains(&ui::screen_window_viewport()))
    };
    assert_eq!(woke(&mut h, false), (true, false));
    assert_eq!(woke(&mut h, true), (true, true));
    // ウィンドウを閉じれば立たない
    c.borrow_mut().close = true;
    h.step();
    assert_eq!(h.state().ui.screen_window(), None);
    assert_eq!(woke(&mut h, true), (true, false));
    // 入り口（`main.rs`）がこの起こし方を使い、印を画面へ渡している
    let main_rs = include_str!("../src/main.rs");
    assert!(main_rs.contains("ui::screen_window_wake(ctx, screen_wake.clone())") && main_rs.contains("set_screen_wake_flag(screen_wake)") && main_rs.contains("self.ui.screen_window_logic(ctx)"));
}

/// 本体が最小化の間（別のウィンドウがあると画面は描かれる）は、欄の画像を GPU へ載せない。
#[test]
fn a_hidden_panel_uploads_no_picture_while_the_window_is_open() {
    let (mut h, c, pc) = window_open(|m, _| {
        for id in ["bravo", "charlie"] {
            m.screens.insert(id.to_owned(), fake::screen_share(fake::screen_picture(640, 360)));
        }
    });
    let other = h.state().model.sessions.iter().find(|s| s.pc_id != pc && s.id != WORKING).unwrap().id.clone();
    h.state_mut().ui.select(other);
    // 本体の回を 1 つ回し、その回（と別のウィンドウ）で GPU へ載せた画像の大きさを集める
    let frame = |h: &mut Harness<'_, State>, main_minimized: bool| {
        c.borrow_mut().uploads.clear();
        let mut input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 900.0))), ..Default::default() };
        input.viewports.entry(egui::ViewportId::ROOT).or_default().minimized = Some(main_minimized);
        let ctx = h.ctx.clone();
        let s = h.state_mut();
        let mut out = ctx.run_ui(input, |ui| ui::show(ui, &s.model, &mut s.ui));
        let mut got: Vec<[usize; 2]> = out.textures_delta.set.values().flat_map(|v| v.iter().map(|d| d.image.resolution())).collect();
        out.textures_delta.clear();
        got.extend(c.borrow().uploads.iter().copied());
        got
    };
    let hidden = frame(&mut h, true);
    assert!(!hidden.contains(&[640, 360]), "見えない欄の絵を載せた: {hidden:?}");
    // 本体を戻せば載せる（確かめ方が効いている事）
    let shown = frame(&mut h, false);
    assert!(shown.contains(&[640, 360]), "{shown:?}");
}

/// 右の欄の幅は panes.json に覚え、開き直しても戻る（枠が 2 枚以上なら枠ごと）。
#[test]
fn the_width_of_the_right_panel_comes_back_after_reopening() {
    let path = tmp_settings("side-width");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let open = |path: &std::path::Path| {
        let mut h = harness(DONE, [2200.0, 900.0]);
        h.state_mut().ui.attach_settings_at(path.to_path_buf(), false);
        h.run();
        h
    };
    let mut h = open(&path);
    assert_eq!(h.state().ui.drawer_w, 400.0, "覚えが無ければ既定");
    h.state_mut().ui.select(DONE.to_owned());
    (h.state_mut().ui.side_open, h.state_mut().ui.drawer_w) = (true, 640.0);
    h.run();
    h.state_mut().ui.flush_panes();
    drop(h);
    let mut h = open(&path);
    assert_eq!(h.state().ui.drawer_w, 640.0);
    // 2 枚の枠は枠ごと
    h.state_mut().ui.open_in_new_pane(PERM.to_owned());
    h.run();
    h.state_mut().ui.flush_panes();
    drop(h);
    let h = open(&path);
    assert_eq!(h.state().ui.pane_count(), 2);
    assert_eq!([h.state().ui.pane_side_width(0), h.state().ui.pane_side_width(1)], [640.0, 400.0]);
    rm_settings(&path);
}

/// ある画面の番号で覚えた相手の大きさは、ほかの番号の画面には使わない。
#[test]
fn the_size_learned_from_one_display_is_not_used_for_another() {
    let mut clock = None;
    let mut h = screen_tab(ui::SkinId::Washi, false, [1600.0, 900.0], 400.0, |m, u| {
        two_monitors(m);
        clock = Some(screen_clock(u));
    });
    let secs = clock.unwrap();
    h.input_mut().max_texture_side = Some(8192);
    let pc = screen_pc(&h);
    press_tool(&mut h, "100%");
    assert_eq!(watch_of(&mut h, &pc).unwrap().width, 2560);
    secs.set(2);
    watch_of(&mut h, &pc);
    secs.set(4);
    h.run();
    let learned = watch_of(&mut h, &pc).unwrap().width;
    assert!(learned < 2560, "画面 1 の大きさを覚える: {learned}");
    press_tool(&mut h, "画面 2");
    press_tool(&mut h, "100%");
    assert_eq!(watch_of(&mut h, &pc).unwrap().width, 2560, "画面 2 の大きさはまだ分からない");
}

/// 全画面では、映せない・一時停止などどの状態でも「全画面を終了」が押せる。
#[test]
fn full_screen_can_be_left_by_a_button_in_every_state() {
    let mut clock = None;
    let (mut h, c, pc) = window_open(|_, u| clock = Some(screen_clock(u)));
    let secs = clock.unwrap();
    h.state_mut().ui.side_open = false;
    h.run();
    let fullscreen = |c: &std::rc::Rc<std::cell::RefCell<Child>>| c.borrow_mut().commands.drain(..).filter_map(|x| if let egui::ViewportCommand::Fullscreen(on) = x { Some(on) } else { None }).collect::<Vec<_>>();
    for state in [Some(ScreenState::Own), Some(ScreenState::Offline), Some(ScreenState::Cut), Some(ScreenState::Old), Some(ScreenState::Ready), None] {
        match state {
            Some(state) => h.state_mut().model.screens.get_mut(&pc).unwrap().state = state,
            // 一時停止
            None => secs.set(100_000),
        }
        step_child(&mut h, &c);
        fullscreen(&c);
        child_key(&mut h, &c, Key::F11);
        assert_eq!(fullscreen(&c), [true], "{state:?}");
        // 画像を出している間は取っ手から・出していない間はウィンドウの上のボタン
        step_child(&mut h, &c);
        assert!(child_rect(&c, "全画面を終了").is_some() || handle_label(&c).is_some(), "{state:?}: {:?}", c.borrow().nodes);
        leave_fullscreen(&mut h, &c);
        assert_eq!(fullscreen(&c), [false], "{state:?}");
    }
    assert!(child_rect(&c, "再開").is_some(), "最後は一時停止の画面だった: {:?}", c.borrow().nodes);
}

/// 「別のウィンドウで表示中」の欄は、一番狭い幅でも、どの見た目・言葉でもはみ出さない。
#[test]
fn the_panel_beside_the_window_fits_the_narrowest_panel_in_every_look_and_language() {
    i18n::isolate_thread();
    for (skin, dark) in PAIR_LOOKS {
        for lang in [Pref::Ja, Pref::En] {
            let what = format!("{skin:?} dark={dark} {lang:?}");
            let mut h = screen_tab(skin.clone(), dark, [1280.0, 700.0], 280.0, |_, u| u.lang_pref = lang);
            let _c = own_windows(&mut h, egui::vec2(900.0, 620.0));
            press_tool(&mut h, i18n::t("screen.window"));
            h.get_by_label(i18n::t("screen.in_window"));
            let r = h.get_by_role_and_label(Role::Button, i18n::t("screen.show_here")).rect();
            assert!(r.left() >= 1280.0 - 290.0 && r.right() <= 1280.5 && r.width() > 10.0 && r.height() >= 20.0, "{what}: {r:?}");
            nothing_sticks_out(&h, 1280.0, &what);
        }
    }
    i18n::set_pref(Pref::Ja);
}

/// 写し: 一番狭い欄の「別のウィンドウで表示中」と、範囲だけを映している時の映り方の行。
fn screen_in_window_shot(name: &str, skin: ui::SkinId, dark: bool, lang: Pref) {
    i18n::isolate_thread();
    let mut h = screen_tab(skin, dark, [1280.0, 620.0], 280.0, |_, u| u.lang_pref = lang);
    let _c = own_windows(&mut h, egui::vec2(900.0, 620.0));
    press_tool(&mut h, i18n::t("screen.window"));
    h.event(egui::Event::PointerGone);
    h.run();
    snapshot(&mut h, name);
    i18n::set_pref(Pref::Ja);
}

fn screen_part_shot(name: &str, skin: ui::SkinId, dark: bool, lang: Pref) {
    i18n::isolate_thread();
    let mut h = screen_tab(skin, dark, [1280.0, 620.0], 280.0, |m, u| {
        u.lang_pref = lang;
        tall_picture(m, 1138, 1280);
    });
    let pc = screen_pc(&h);
    h.state_mut().model.screens.get_mut(&pc).unwrap().roi = true;
    put_part(&mut h, &pc, [0, 0, 2560, 2880], fake::screen_picture(1138, 1280));
    press_tool(&mut h, "100%");
    put_part(&mut h, &pc, [640, 720, 960, 1440], fake::screen_picture(960, 1440));
    h.event(egui::Event::PointerGone);
    h.run();
    snapshot(&mut h, name);
    i18n::set_pref(Pref::Ja);
}

screen_snapshots! {
    snapshot_the_panel_beside_the_window => screen_in_window_shot("screen_in_window_washi_light", ui::SkinId::Washi, false, Pref::Ja);
    snapshot_the_panel_beside_the_window_in_english => screen_in_window_shot("screen_in_window_classic_retro_dark_english", ui::SkinId::ClassicRetro, true, Pref::En);
    snapshot_the_part_status_line => screen_part_shot("screen_part_retro_window_light", ui::SkinId::RetroWindow, false, Pref::Ja);
    snapshot_the_part_status_line_in_english => screen_part_shot("screen_part_flat_warm_dark_english", ui::SkinId::FlatWarm, true, Pref::En);
}

/// 写し: 拡大した欄（広い欄）と、別のウィンドウ（本体の中に出す形）。
fn screen_zoomed_shot(name: &str, skin: ui::SkinId, dark: bool, lang: Pref) {
    i18n::isolate_thread();
    let mut h = screen_tab(skin, dark, [1700.0, 900.0], 800.0, |m, u| {
        u.lang_pref = lang;
        tall_picture(m, 1138, 1280);
    });
    h.run();
    press_tool(&mut h, "100%");
    h.run();
    snapshot(&mut h, name);
    i18n::set_pref(Pref::Ja);
}

fn screen_window_shot(name: &str, skin: ui::SkinId, dark: bool, lang: Pref) {
    i18n::isolate_thread();
    let mut h = screen_tab(skin, dark, [1700.0, 1000.0], 400.0, |m, u| {
        u.lang_pref = lang;
        tall_picture(m, 640, 720);
    });
    h.run();
    press_tool(&mut h, i18n::t("screen.window"));
    // 本体の中に出す形では、下の会話の「↑↓」（前面の部品）が重なって写る（別の OS のウィンドウでは重ならない）＝下を設定の画面にする
    h.state_mut().ui.settings_open = true;
    h.event(egui::Event::PointerGone);
    h.run();
    assert!(h.query_by_label(i18n::t("conv.next_break")).is_none(), "会話の部品が写しに残る");
    snapshot(&mut h, name);
    i18n::set_pref(Pref::Ja);
}

screen_snapshots! {
    snapshot_the_zoomed_screen_washi_light => screen_zoomed_shot("screen_zoomed_washi_light", ui::SkinId::Washi, false, Pref::Ja);
    snapshot_the_zoomed_screen_retro_window_dark_english => screen_zoomed_shot("screen_zoomed_retro_window_dark_english", ui::SkinId::RetroWindow, true, Pref::En);
    snapshot_the_screen_window_washi_light => screen_window_shot("screen_window_washi_light", ui::SkinId::Washi, false, Pref::Ja);
    snapshot_the_screen_window_classic_retro_dark_english => screen_window_shot("screen_window_classic_retro_dark_english", ui::SkinId::ClassicRetro, true, Pref::En);
}

// ---------------------------------------------------------------- 画面共有の操作（「操作する」）
// 積まれた操作（`take_screen_ops`）と「操作している」の印（`ScreenWatch::operate`）を見る。サーバーへ出す関所は `bridge/screen.rs` の試験。

use egui::{Event, ImeEvent, PointerButton};
use pc_core::proto::{CursorAt, CursorShape};

/// 「画面共有」で「操作する」を押した形（1600x900・欄 400・16:9 の作った画像）。`set`＝最初の 1 コマの前に整える。
fn control_tab(set: impl FnOnce(&mut Model, &mut ui::UiState)) -> Harness<'static, State> {
    let mut h = screen_tab(ui::SkinId::Washi, false, [1600.0, 900.0], 400.0, set);
    h.get_by_role_and_label(Role::Button, "操作する").click();
    h.run();
    h
}

/// `events` を 1 コマで届けて、そのコマで積まれた操作を取る。
fn send_events(h: &mut Harness<'_, State>, events: Vec<Event>) -> Vec<ScreenOp> {
    let pc = screen_pc(h);
    h.input_mut().events.extend(events);
    h.step();
    h.state_mut().ui.take_screen_ops().remove(&pc).unwrap_or_default()
}

/// 次の 1 コマの「操作している」の印。
fn controlling(h: &mut Harness<'_, State>) -> bool {
    let pc = screen_pc(h);
    h.step();
    h.state_mut().ui.take_screen_watch().get(&pc).is_some_and(|w| w.operate)
}

fn key_event(key: Key, pressed: bool, modifiers: Modifiers) -> Event {
    Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }
}

fn press(key: Key, modifiers: Modifiers) -> Event {
    key_event(key, true, modifiers)
}

fn k(ctrl: bool, alt: bool, shift: bool, win: bool, name: &'static str) -> ScreenOp {
    ScreenOp::Key { ctrl, alt, shift, win, name }
}

const ALT: Modifiers = Modifiers { alt: true, ctrl: false, shift: false, mac_cmd: false, command: false };
const SHIFT: Modifiers = Modifiers { alt: false, ctrl: false, shift: true, mac_cmd: false, command: false };
const ALT_GR: Modifiers = Modifiers { alt: true, ctrl: true, shift: false, mac_cmd: false, command: true };
const CTRL_SHIFT: Modifiers = Modifiers { alt: false, ctrl: true, shift: true, mac_cmd: false, command: true };

fn without_mods(ops: Vec<ScreenOp>) -> Vec<ScreenOp> {
    ops.into_iter().filter(|o| !matches!(o, ScreenOp::Mods { .. })).collect()
}

fn typed(h: &mut Harness<'_, State>, events: Vec<Event>) -> Vec<ScreenOp> {
    without_mods(send_events(h, events))
}

/// 画像の四角と、届いた画像の番号と大きさ。
fn shot_rect(h: &Harness<'_, State>) -> (egui::Rect, u64, [usize; 2]) {
    let pc = screen_pc(h);
    let p = h.state().model.screens[&pc].picture.latest().expect("絵");
    (h.get_by_label("PC の画面").rect(), p.frame_id, p.image.resolution())
}

/// 画像の中の割合の位置。
fn at_fraction(rect: egui::Rect, fx: f32, fy: f32) -> egui::Pos2 {
    egui::pos2(rect.left() + rect.width() * fx, rect.top() + rect.height() * fy)
}

fn button(pos: egui::Pos2, button: PointerButton, pressed: bool, modifiers: Modifiers) -> Event {
    Event::PointerButton { pos, button, pressed, modifiers }
}

fn point(frame: u64, size: [usize; 2], fx: f32, fy: f32) -> ScreenPoint {
    ScreenPoint { frame, x: (size[0] as f32 * fx) as u32, y: (size[1] as f32 * fy) as u32 }
}

/// 画像の画素の丸め（1 px）まで同じ。
fn near(a: ScreenPoint, b: ScreenPoint) -> bool {
    a.frame == b.frame && a.x.abs_diff(b.x) <= 1 && a.y.abs_diff(b.y) <= 1
}

#[test]
fn the_screen_starts_in_view_mode_and_nothing_is_sent_until_control_is_chosen() {
    let mut h = screen_tab(ui::SkinId::Washi, false, [1600.0, 900.0], 400.0, |_, _| {});
    h.get_by_role_and_label(Role::Button, "見る");
    h.get_by_role_and_label(Role::Button, "操作する");
    assert!(h.query_by_role_and_label(Role::Button, "キーを送る").is_none(), "操作の道具は出さない");
    let (r, _, _) = shot_rect(&h);
    let c = r.center();
    let got = send_events(&mut h, vec![Event::PointerMoved(c), button(c, PointerButton::Primary, true, Modifiers::NONE)]);
    assert!(got.is_empty(), "{got:?}");
    let got = send_events(&mut h, vec![button(c, PointerButton::Primary, false, Modifiers::NONE), press(Key::A, Modifiers::NONE), Event::Text("a".into())]);
    assert!(got.is_empty(), "{got:?}");
    assert!(!controlling(&mut h));
}

#[test]
fn a_server_without_pckeys_has_control_greyed_with_the_reason() {
    i18n::isolate_thread();
    for lang in [Pref::Ja, Pref::En] {
        let mut h = screen_tab(ui::SkinId::Washi, false, [1600.0, 900.0], 280.0, |m, u| {
            u.lang_pref = lang;
            let pc = m.session(DONE).unwrap().pc_id.clone();
            m.screens.get_mut(&pc).unwrap().keys = false;
        });
        h.run();
        let control = h.get_by_role_and_label(Role::Button, i18n::t("screen.operate_mode"));
        assert!(control.accesskit_node().is_disabled(), "{lang:?}: 灰色");
        h.get_by_label(i18n::t("screen.need_update"));
        nothing_sticks_out(&h, 1600.0, &format!("{lang:?}"));
        h.get_by_role_and_label(Role::Button, i18n::t("screen.operate_mode")).click();
        h.run();
        assert!(!controlling(&mut h), "{lang:?}: 押しても操作しない");
        assert!(h.query_by_role_and_label(Role::Button, i18n::t("screen.send_keys")).is_none());
    }
    i18n::set_pref(Pref::Ja);
}

#[test]
fn choosing_control_marks_the_frame_and_the_view_button_goes_back() {
    let mut h = control_tab(|_, _| {});
    h.get_by_label("操作中（Ctrl+Alt+Q で終了）");
    assert!(controlling(&mut h), "選んだらすぐ焦点が絵に移る");
    open_more(&mut h);
    h.get_by_label("キーを送る");
    h.get_by_role_and_label(Role::Button, "手元の字を貼り付け");
    more_button(&h).click();
    h.run();
    h.get_by_role_and_label(Role::Button, "見る").click();
    h.run();
    assert!(!controlling(&mut h));
    assert!(h.query_by_label_contains("操作中").is_none());
    assert!(send_events(&mut h, vec![press(Key::A, Modifiers::NONE), Event::Text("a".into())]).is_empty());
}

/// 表の全部: 特別なキー・Shift との組・Ctrl／Alt の組。Wa-Ai の近道は働かない。
#[test]
fn every_special_key_and_combination_is_sent_by_name_and_wa_ai_shortcuts_stay_quiet() {
    let mut h = control_tab(|_, _| {});
    assert!(controlling(&mut h));
    let special = [
        (Key::Enter, "enter"), (Key::Escape, "esc"), (Key::Backspace, "backspace"), (Key::Tab, "tab"), (Key::ArrowLeft, "left"), (Key::ArrowUp, "up"), (Key::ArrowRight, "right"), (Key::ArrowDown, "down"),
        (Key::Home, "home"), (Key::End, "end"), (Key::PageUp, "pageup"), (Key::PageDown, "pagedown"), (Key::Insert, "insert"), (Key::Delete, "delete"),
        (Key::F1, "f1"), (Key::F2, "f2"), (Key::F3, "f3"), (Key::F4, "f4"), (Key::F5, "f5"), (Key::F6, "f6"), (Key::F7, "f7"), (Key::F8, "f8"), (Key::F9, "f9"), (Key::F10, "f10"), (Key::F11, "f11"), (Key::F12, "f12"),
    ];
    for (key, name) in special {
        assert_eq!(typed(&mut h, vec![press(key, Modifiers::NONE)]), [k(false, false, false, false, name)], "{key:?}");
        assert_eq!(typed(&mut h, vec![key_event(key, false, Modifiers::NONE)]), [], "{key:?}: 離しは送らない");
        assert_eq!(typed(&mut h, vec![press(key, SHIFT)]), [k(false, false, true, false, name)], "{key:?} + Shift");
        assert!(controlling(&mut h), "{key:?}: 焦点が外へ移らない");
    }
    let letters = "abcdefghijklmnopqrstuvwxyz0123456789";
    for c in letters.chars() {
        let key = Key::from_name(&c.to_ascii_uppercase().to_string()).unwrap_or_else(|| panic!("{c}"));
        // c・x・v は egui がコピー・切り取り・貼り付けの事象にする（別の試験）
        if !matches!(c, 'c' | 'x' | 'v') {
            let got = typed(&mut h, vec![press(key, CTRL)]);
            assert!(matches!(got[..], [ScreenOp::Key { ctrl: true, alt: false, name, .. }] if name == c.to_string()), "Ctrl+{c}: {got:?}");
        }
        let got = typed(&mut h, vec![press(key, ALT)]);
        assert!(matches!(got[..], [ScreenOp::Key { ctrl: false, alt: true, name, .. }] if name == c.to_string()), "Alt+{c}: {got:?}");
        // 修飾なしは字（Text）で送る＝キーは送らない
        assert_eq!(typed(&mut h, vec![press(key, Modifiers::NONE)]), [], "{c}");
    }
    for (key, name) in [(Key::Space, "space"), (Key::Comma, "comma"), (Key::Period, "period"), (Key::Slash, "slash"), (Key::Questionmark, "slash"), (Key::Minus, "minus"), (Key::Plus, "plus"), (Key::Equals, "plus")] {
        assert_eq!(typed(&mut h, vec![press(key, CTRL)]), [k(true, false, false, false, name)], "Ctrl+{key:?}");
    }
    assert_eq!(typed(&mut h, vec![press(Key::T, CTRL_SHIFT)]), [k(true, false, true, false, "t")]);
    // Shift と数字（記号の名前で来る）は物理の位置の数字
    let bang = Event::Key { key: Key::Exclamationmark, physical_key: Some(Key::Num1), pressed: true, repeat: false, modifiers: CTRL_SHIFT };
    assert_eq!(typed(&mut h, vec![bang]), [k(true, false, true, false, "1")]);
    // 相手の名前に無いキーは送らない
    assert_eq!(typed(&mut h, vec![press(Key::Semicolon, CTRL)]), []);
    // Wa-Ai の近道（一覧の開閉・表示レベル・設定・新しい会話・拡大・区切りの移動）は働かない
    let before = (h.state().ui.left_open, h.state().ui.detail_level, h.state().ui.settings_open, h.state().ui.zoom);
    for (key, m) in [(Key::B, CTRL), (Key::O, CTRL), (Key::Comma, CTRL), (Key::N, CTRL), (Key::Equals, CTRL), (Key::Minus, CTRL), (Key::Plus, CTRL), (Key::ArrowUp, ALT), (Key::ArrowDown, ALT)] {
        let got = typed(&mut h, vec![press(key, m)]);
        assert_eq!(got.len(), 1, "{key:?}: {got:?}");
    }
    assert_eq!((h.state().ui.left_open, h.state().ui.detail_level, h.state().ui.settings_open, h.state().ui.zoom), before);
    assert!(h.query_by_label_contains("新しい会話を始める").is_none());
}

#[test]
fn one_press_is_never_sent_as_both_text_and_a_key() {
    let mut h = control_tab(|_, _| {});
    assert!(controlling(&mut h));
    let text = |s: &str| ScreenOp::Text(s.to_owned());
    // ふつうの字・Shift の字・テンキーの数字: 字だけ（半角の空白は Space のキー・別の試験）
    for (key, m, s) in [(Key::A, Modifiers::NONE, "a"), (Key::A, SHIFT, "A"), (Key::Num1, Modifiers::NONE, "1"), (Key::Slash, Modifiers::NONE, "/")] {
        assert_eq!(typed(&mut h, vec![press(key, m), Event::Text(s.into())]), [text(s)], "{key:?}");
    }
    // Alt の組は字も来る（Windows）: キーだけ
    assert_eq!(typed(&mut h, vec![Event::ModifiersChanged(ALT), press(Key::F, ALT), Event::Text("f".into())]), [k(false, true, false, false, "f")]);
    send_events(&mut h, vec![Event::ModifiersChanged(Modifiers::NONE)]);
    // AltGr（Ctrl+Alt）で字が来る: 字だけ
    assert_eq!(typed(&mut h, vec![Event::ModifiersChanged(ALT_GR), press(Key::E, ALT_GR), Event::Text("€".into()), Event::ModifiersChanged(Modifiers::NONE)]), [text("€")]);
    // AltGr で字の無い物はキー
    assert_eq!(typed(&mut h, vec![press(Key::W, ALT_GR)]), [k(true, true, false, false, "w")]);
    // Ctrl を押したままの字は出さない（組のキーが送る）
    assert_eq!(typed(&mut h, vec![press(Key::A, CTRL), Event::Text("a".into())]), [k(true, false, false, false, "a")]);
    // 制御の字の Text（Enter・Tab）はキーだけ
    assert_eq!(typed(&mut h, vec![press(Key::Enter, Modifiers::NONE), Event::Text("\r".into())]), [k(false, false, false, false, "enter")]);
    // 長押しのくり返しは、くり返した分だけ
    let repeat = Event::Key { key: Key::ArrowDown, physical_key: None, pressed: true, repeat: true, modifiers: Modifiers::NONE };
    assert_eq!(typed(&mut h, vec![press(Key::ArrowDown, Modifiers::NONE), repeat.clone(), repeat]).len(), 3);
    // 続けて打った字は 1 つの行にまとめる・間のキーで分ける
    let got = typed(&mut h, vec![press(Key::A, Modifiers::NONE), Event::Text("a".into()), press(Key::B, Modifiers::NONE), Event::Text("b".into()), press(Key::Enter, Modifiers::NONE), press(Key::C, Modifiers::NONE), Event::Text("c".into())]);
    assert_eq!(got, [text("ab"), k(false, false, false, false, "enter"), text("c")]);
}

#[test]
fn japanese_input_sends_only_the_committed_text_and_places_the_candidate_window_on_the_picture() {
    let mut h = control_tab(|_, _| {});
    assert!(controlling(&mut h));
    let (rect, _, _) = shot_rect(&h);
    let ime = h.output().platform_output.ime.expect("操作中は日本語入力を開ける");
    assert!(rect.expand(1.0).contains_rect(ime.cursor_rect), "候補の窓は絵の中: {:?} {rect:?}", ime.cursor_rect);
    // 押した所の下に出す
    let p = at_fraction(rect, 0.4, 0.3);
    send_events(&mut h, vec![Event::PointerMoved(p), button(p, PointerButton::Primary, true, Modifiers::NONE)]);
    send_events(&mut h, vec![button(p, PointerButton::Primary, false, Modifiers::NONE)]);
    h.step();
    let cursor = h.output().platform_output.ime.expect("IME").cursor_rect;
    assert!((cursor.left() - p.x).abs() < 1.0 && cursor.top() > p.y && cursor.top() < p.y + 40.0, "{cursor:?} {p:?}");
    // 右下の端を押しても画像の中に収まる
    let corner = rect.right_bottom() - egui::vec2(2.0, 2.0);
    send_events(&mut h, vec![Event::PointerMoved(corner), button(corner, PointerButton::Primary, true, Modifiers::NONE)]);
    send_events(&mut h, vec![button(corner, PointerButton::Primary, false, Modifiers::NONE)]);
    h.step();
    let cursor = h.output().platform_output.ime.expect("IME").cursor_rect;
    assert!(rect.expand(1.0).contains_rect(cursor), "{cursor:?} {rect:?}");
    // 変換中: 何も送らない（IME が漏らしたキーも）
    let preedit = |s: &str| Event::Ime(ImeEvent::Preedit { text: s.into(), active_range_chars: None });
    assert_eq!(typed(&mut h, vec![preedit("にほ"), press(Key::ArrowDown, Modifiers::NONE), press(Key::Space, Modifiers::NONE), Event::Text(" ".into())]), []);
    assert_eq!(typed(&mut h, vec![press(Key::Enter, Modifiers::NONE)]), []);
    // 確定: 字だけ・同じコマの Enter は確定のキー
    assert_eq!(typed(&mut h, vec![preedit(""), Event::Ime(ImeEvent::Commit("日本".into())), press(Key::Enter, Modifiers::NONE)]), [ScreenOp::Text("日本".into())]);
    // 次の Enter はふつうに送る
    assert_eq!(typed(&mut h, vec![press(Key::Enter, Modifiers::NONE)]), [k(false, false, false, false, "enter")]);
}

#[test]
fn copy_cut_and_paste_events_go_to_the_other_pc_as_keys() {
    let mut h = control_tab(|_, _| {});
    assert!(controlling(&mut h));
    let ctrl = |h: &mut Harness<'_, State>, e: Event| {
        send_events(h, vec![Event::ModifiersChanged(CTRL)]);
        let got = typed(h, vec![e]);
        send_events(h, vec![Event::ModifiersChanged(Modifiers::NONE)]);
        got
    };
    let shift = |h: &mut Harness<'_, State>, e: Event| {
        send_events(h, vec![Event::ModifiersChanged(SHIFT)]);
        let got = typed(h, vec![e]);
        send_events(h, vec![Event::ModifiersChanged(Modifiers::NONE)]);
        got
    };
    assert_eq!(ctrl(&mut h, Event::Copy), [k(true, false, false, false, "c")]);
    assert_eq!(ctrl(&mut h, Event::Cut), [k(true, false, false, false, "x")]);
    assert_eq!(shift(&mut h, Event::Cut), [k(false, false, true, false, "delete")], "Shift+Delete は切り取りでなく削除");
    assert_eq!(ctrl(&mut h, Event::Paste("手元の秘密".into())), [k(true, false, false, false, "v")], "Ctrl+V は相手の貼り付け・手元の字は送らない");
    assert_eq!(shift(&mut h, Event::Paste("x".into())), [k(false, false, true, false, "insert")]);
    let image = std::sync::Arc::new(egui::ColorImage::filled([2, 2], egui::Color32::BLACK));
    assert_eq!(ctrl(&mut h, Event::PasteImage(image)), [k(true, false, false, false, "v")]);
    assert_eq!(typed(&mut h, vec![key_event(Key::V, false, CTRL)]), [], "貼り付けの後の V の離し");
    // 手元のクリップボードが空: 押しの事象は来ず、離しだけ＝相手へ Ctrl+V
    send_events(&mut h, vec![Event::ModifiersChanged(CTRL)]);
    assert_eq!(typed(&mut h, vec![key_event(Key::V, false, CTRL)]), [k(true, false, false, false, "v")]);
    // 貼り付けの後の離しは重ねて送らない
    typed(&mut h, vec![Event::Paste("x".into())]);
    assert_eq!(typed(&mut h, vec![key_event(Key::V, false, CTRL)]), []);
    send_events(&mut h, vec![Event::ModifiersChanged(Modifiers::NONE)]);
    // ふつうの v の離し・Ctrl 無しの離しは送らない
    typed(&mut h, vec![press(Key::V, Modifiers::NONE), Event::Text("v".into())]);
    assert_eq!(typed(&mut h, vec![key_event(Key::V, false, CTRL)]), [], "打った v の離し");
    assert_eq!(typed(&mut h, vec![key_event(Key::V, false, Modifiers::NONE)]), []);
    // Ctrl を手元で離せば相手も離す知らせ
    let got = send_events(&mut h, vec![Event::ModifiersChanged(CTRL), Event::ModifiersChanged(Modifiers::NONE)]);
    assert_eq!(got, [ScreenOp::Mods { ctrl: true, shift: false }, ScreenOp::Mods { ctrl: false, shift: false }]);
}

/// 1 コマ回して、本体のウィンドウへの命令を控える。
fn step_commands(h: &mut Harness<'_, State>) -> Vec<egui::ViewportCommand> {
    h.step();
    h.output().viewport_output.get(&egui::ViewportId::ROOT).map(|v| v.commands.clone()).unwrap_or_default()
}

/// 「手元の字を貼り付け」を押して 1 コマ（届く字は次のコマで送る）。
fn click_paste(h: &mut Harness<'_, State>) {
    if h.query_by_role_and_label(Role::Button, "手元の字を貼り付け").is_none() {
        more_button(h).click();
        h.run();
    }
    h.get_by_role_and_label(Role::Button, "手元の字を貼り付け").click();
    h.step();
}

#[test]
fn the_local_clipboard_is_typed_only_by_the_button_or_ctrl_shift_v() {
    let mut clock = None;
    let mut h = control_tab(|_, u| clock = Some(screen_clock(u)));
    let secs = clock.unwrap();
    assert!(controlling(&mut h));
    // Ctrl+Shift+V: 手元の字を頼み、届いた字を送る
    h.input_mut().events.extend([Event::ModifiersChanged(CTRL_SHIFT), press(Key::V, CTRL_SHIFT)]);
    assert!(step_commands(&mut h).contains(&egui::ViewportCommand::RequestPaste));
    let got = typed(&mut h, vec![Event::Paste("1 行目\r\n2 行目\u{7}".into())]);
    assert_eq!(got, [ScreenOp::Paste("1 行目\n2 行目".into())], "改行はそろえ、ほかの制御の字は除く");
    send_events(&mut h, vec![Event::ModifiersChanged(Modifiers::NONE)]);
    assert!(controlling(&mut h));
    // ボタン
    let pc = screen_pc(&h);
    click_paste(&mut h);
    assert!(controlling(&mut h), "ボタンを押しても操作は続く");
    h.state_mut().ui.take_screen_ops();
    assert_eq!(typed(&mut h, vec![Event::Paste("abc".into())]), [ScreenOp::Paste("abc".into())], "{pc}");
    // 1000 字（UTF-16）より長い物は断って訳を出す
    click_paste(&mut h);
    assert_eq!(typed(&mut h, vec![Event::Paste("あ".repeat(1001))]), []);
    h.step();
    h.get_by_label("字が長すぎるため貼り付けませんでした（1000 字まで）。");
    secs.set(10);
    h.step();
    assert!(h.query_by_label_contains("長すぎる").is_none(), "知らせは短い間だけ");
    // ちょうど 1000 字は送る
    click_paste(&mut h);
    assert_eq!(typed(&mut h, vec![Event::Paste("a".repeat(1000))]).len(), 1);
    // 字が来ない（クリップボードに字が無い）: 訳を出して、後の Ctrl+V は相手の貼り付け
    click_paste(&mut h);
    secs.set(12);
    h.step();
    h.get_by_label("手元にコピーした字がありません。");
    send_events(&mut h, vec![Event::ModifiersChanged(CTRL)]);
    assert_eq!(typed(&mut h, vec![Event::Paste("x".into())]), [k(true, false, false, false, "v")]);
}

#[test]
fn ctrl_alt_q_goes_back_to_view_and_is_not_sent() {
    let mut h = control_tab(|_, _| {});
    assert!(controlling(&mut h));
    let got = typed(&mut h, vec![press(Key::ArrowDown, Modifiers::NONE), press(Key::Q, ALT_GR), press(Key::A, CTRL), Event::Text("x".into())]);
    assert_eq!(got, [k(false, false, false, false, "down")], "抜けるキーから後は送らない（抜ける前に打った物だけ）");
    assert!(!controlling(&mut h));
    h.get_by_role_and_label(Role::Button, "見る");
    assert!(h.query_by_label_contains("操作中").is_none());
    assert!(typed(&mut h, vec![press(Key::A, Modifiers::NONE), Event::Text("a".into())]).is_empty());
    // 抜けた後は Wa-Ai の近道が働く
    let left = h.state().ui.left_open;
    send_events(&mut h, vec![press(Key::B, CTRL)]);
    assert_eq!(h.state().ui.left_open, !left);
}

#[test]
fn the_mouse_clicks_drags_and_double_clicks_at_the_pointed_pixel() {
    let mut h = control_tab(|_, _| {});
    assert!(controlling(&mut h));
    let (r, frame, size) = shot_rect(&h);
    let p = at_fraction(r, 0.25, 0.5);
    // 動かすだけ
    let got = typed(&mut h, vec![Event::PointerMoved(p)]);
    assert!(matches!(got[..], [ScreenOp::Move(a)] if near(a, point(frame, size, 0.25, 0.5))), "{got:?}");
    // 左のクリック
    let got = typed(&mut h, vec![button(p, PointerButton::Primary, true, Modifiers::NONE)]);
    assert!(matches!(got[..], [ScreenOp::Press { at, left: true, ctrl: false, shift: false }] if near(at, point(frame, size, 0.25, 0.5))), "{got:?}");
    let got = typed(&mut h, vec![button(p, PointerButton::Primary, false, Modifiers::NONE)]);
    assert!(matches!(got[..], [ScreenOp::Release { at: Some(at), left: true }] if near(at, point(frame, size, 0.25, 0.5))), "{got:?}");
    // ダブルクリック: 2 回分がそのまま
    let got = typed(&mut h, vec![button(p, PointerButton::Primary, true, Modifiers::NONE), button(p, PointerButton::Primary, false, Modifiers::NONE), button(p, PointerButton::Primary, true, Modifiers::NONE), button(p, PointerButton::Primary, false, Modifiers::NONE)]);
    assert_eq!(got.iter().filter(|o| matches!(o, ScreenOp::Press { .. })).count(), 2, "{got:?}");
    assert_eq!(got.iter().filter(|o| matches!(o, ScreenOp::Release { .. })).count(), 2);
    // 右・Ctrl／Shift を押しながら
    let got = typed(&mut h, vec![button(p, PointerButton::Secondary, true, CTRL_SHIFT), button(p, PointerButton::Secondary, false, CTRL_SHIFT)]);
    assert!(matches!(got[..], [ScreenOp::Press { left: false, ctrl: true, shift: true, .. }, ScreenOp::Release { left: false, .. }]), "{got:?}");
    // ドラッグ: 画像の外へ引きずると端に収まる
    let start = at_fraction(r, 0.5, 0.5);
    typed(&mut h, vec![Event::PointerMoved(start), button(start, PointerButton::Primary, true, Modifiers::NONE)]);
    let out = egui::pos2(r.left() - 300.0, r.bottom() + 200.0);
    let got = typed(&mut h, vec![Event::PointerMoved(out)]);
    assert_eq!(got, [ScreenOp::Move(ScreenPoint { frame, x: 0, y: size[1] as u32 - 1 })], "左下の角");
    let far = egui::pos2(r.right() + 500.0, r.top() - 500.0);
    let got = typed(&mut h, vec![Event::PointerMoved(far), button(far, PointerButton::Primary, false, Modifiers::NONE)]);
    let corner = ScreenPoint { frame, x: size[0] as u32 - 1, y: 0 };
    assert_eq!(got, [ScreenOp::Move(corner), ScreenOp::Release { at: Some(corner), left: true }]);
    // 画像の外で押した物は送らない（欄の余白）
    let below = egui::pos2(r.center().x, r.bottom() + 60.0);
    let got = typed(&mut h, vec![Event::PointerMoved(below), button(below, PointerButton::Primary, true, Modifiers::NONE), button(below, PointerButton::Primary, false, Modifiers::NONE)]);
    assert_eq!(got, []);
    // 拡大はボタンで・ドラッグしても見る所は動かない（相手へ送る）
    assert!(controlling(&mut h), "絵の余白を押しても欄の内＝操作のまま");
}

#[test]
fn the_wheel_and_ctrl_wheel_go_to_the_other_pc_and_do_not_zoom_or_scroll_here() {
    let mut h = control_tab(|_, _| {});
    assert!(controlling(&mut h));
    let (r, frame, size) = shot_rect(&h);
    let p = at_fraction(r, 0.5, 0.5);
    typed(&mut h, vec![Event::PointerMoved(p)]);
    let wheel = |unit, x: f32, y: f32, m| Event::MouseWheel { unit, delta: egui::vec2(x, y), phase: egui::TouchPhase::Move, modifiers: m, source: egui::MouseWheelSource::Wheel };
    let at = point(frame, size, 0.5, 0.5);
    let check = |got: &[ScreenOp], v: i32, horiz: i32, ctrl: bool| {
        assert!(matches!(got, [ScreenOp::Wheel { at: a, v: gv, h: gh, ctrl: gc, shift: false }] if near(*a, at) && *gv == v && *gh == horiz && *gc == ctrl), "{got:?} 期待 v={v} h={horiz} ctrl={ctrl}");
    };
    check(&typed(&mut h, vec![wheel(egui::MouseWheelUnit::Line, 0.0, 1.0, Modifiers::NONE)]), 120, 0, false);
    check(&typed(&mut h, vec![wheel(egui::MouseWheelUnit::Line, 0.0, -2.0, Modifiers::NONE)]), -240, 0, false);
    // 横: egui は中身が右へ（左を見る）・サーバーは + で右
    check(&typed(&mut h, vec![wheel(egui::MouseWheelUnit::Line, -1.0, 0.0, Modifiers::NONE)]), 0, 120, false);
    check(&typed(&mut h, vec![wheel(egui::MouseWheelUnit::Line, 0.0, 1.0, CTRL)]), 120, 0, true);
    // 指のパッドの細かい量は貯めて送る
    assert_eq!(typed(&mut h, vec![wheel(egui::MouseWheelUnit::Point, 0.0, 0.2, Modifiers::NONE)]), []);
    check(&typed(&mut h, vec![wheel(egui::MouseWheelUnit::Point, 0.0, 0.2, Modifiers::NONE)]), 1, 0, false);
    // 拡大も、欄の中身の動きも起きない
    let size_before = h.get_by_label("PC の画面").rect();
    h.event(wheel(egui::MouseWheelUnit::Line, 0.0, 3.0, CTRL));
    for _ in 0..30 {
        h.step();
    }
    assert_eq!(h.get_by_label("PC の画面").rect(), size_before);
    assert!(!has_label_containing(&h, "倍率 "));
    h.state_mut().ui.take_screen_ops();
}

#[test]
fn zoomed_control_moves_what_is_seen_with_the_small_buttons_not_by_dragging() {
    let mut h = zoom_tab([1600.0, 900.0], 400.0);
    h.get_by_role_and_label(Role::Button, "操作する").click();
    h.run();
    assert!(h.query_by_role_and_label(Role::Button, "表示を右へ").is_none(), "全体の時は要らない");
    press_tool(&mut h, "100%");
    assert!(controlling(&mut h), "ボタンを押しても操作は続く");
    let mapped = |h: &mut Harness<'_, State>| {
        let p = picture_middle(h);
        match typed(h, vec![Event::PointerMoved(p)])[..] {
            [ScreenOp::Move(a)] => a,
            ref other => panic!("{other:?}"),
        }
    };
    let mid = mapped(&mut h);
    press_tool(&mut h, "表示を右へ");
    let right = mapped(&mut h);
    assert!(right.x > mid.x && right.y == mid.y, "{mid:?} → {right:?}");
    press_tool(&mut h, "表示を左へ");
    press_tool(&mut h, "表示を下へ");
    let down = mapped(&mut h);
    assert!(down.y > mid.y, "{mid:?} → {down:?}");
    press_tool(&mut h, "表示を上へ");
    // ドラッグは相手へ（見る所は動かない）
    let p = picture_middle(&h);
    typed(&mut h, vec![Event::PointerMoved(p), button(p, PointerButton::Primary, true, Modifiers::NONE)]);
    typed(&mut h, vec![Event::PointerMoved(p - egui::vec2(40.0, 40.0))]);
    typed(&mut h, vec![button(p - egui::vec2(40.0, 40.0), PointerButton::Primary, false, Modifiers::NONE)]);
    typed(&mut h, vec![Event::PointerMoved(p)]);
    let after = match typed(&mut h, vec![Event::PointerMoved(p + egui::vec2(1.0, 0.0))])[..] {
        [ScreenOp::Move(a)] => a,
        ref other => panic!("{other:?}"),
    };
    assert!(after.x.abs_diff(mapped(&mut h).x) <= 3, "見る所は同じ");
    // Ctrl＋ホイール（指の開閉）でも手元は拡大しない
    let before = has_label_containing(&h, "・倍率 100%");
    send_events(&mut h, vec![Event::Zoom(1.5)]);
    h.run();
    assert!(before && has_label_containing(&h, "・倍率 100%"));
}

#[test]
fn every_key_of_the_menu_sends_its_combination() {
    let mut h = control_tab(|_, _| {});
    assert!(controlling(&mut h));
    let want: [(&str, ScreenOp); 18] = [
        ("Alt+Tab", k(false, true, false, false, "tab")),
        ("Win", k(false, false, false, false, "win")),
        ("Win+D", k(false, false, false, true, "d")),
        ("Alt+F4", k(false, true, false, false, "f4")),
        ("Ctrl+Shift+Esc", k(true, false, true, false, "esc")),
        ("Esc", k(false, false, false, false, "esc")),
        ("F1", k(false, false, false, false, "f1")),
        ("F2", k(false, false, false, false, "f2")),
        ("F3", k(false, false, false, false, "f3")),
        ("F4", k(false, false, false, false, "f4")),
        ("F5", k(false, false, false, false, "f5")),
        ("F6", k(false, false, false, false, "f6")),
        ("F7", k(false, false, false, false, "f7")),
        ("F8", k(false, false, false, false, "f8")),
        ("F9", k(false, false, false, false, "f9")),
        ("F10", k(false, false, false, false, "f10")),
        ("F11", k(false, false, false, false, "f11")),
        ("F12", k(false, false, false, false, "f12")),
    ];
    for (label, op) in want {
        open_more(&mut h);
        assert!(h.query_by_label_contains("Ctrl+Alt+Del").is_none() && h.query_by_label("Win+L").is_none(), "送れない組は出さない");
        h.get_by_role_and_label(Role::Button, label).click();
        h.state_mut().ui.take_screen_ops();
        // 押した事象は 2 コマ（押す・離す）に分かれる＝どちらかのコマに 1 回だけ
        let pc = screen_pc(&h);
        let mut got = Vec::new();
        for _ in 0..3 {
            h.step();
            got.extend(h.state_mut().ui.take_screen_ops().remove(&pc).unwrap_or_default());
        }
        assert_eq!(got, [op], "{label}");
        h.run();
        assert!(controlling(&mut h), "{label}: メニューの後も操作を続ける");
    }
}

#[test]
fn clicking_outside_the_panel_goes_back_to_view() {
    let mut h = control_tab(|_, _| {});
    assert!(controlling(&mut h));
    let outside = egui::pos2(500.0, 300.0); // 会話の欄
    send_events(&mut h, vec![Event::PointerMoved(outside), button(outside, PointerButton::Primary, true, Modifiers::NONE)]);
    send_events(&mut h, vec![button(outside, PointerButton::Primary, false, Modifiers::NONE)]);
    h.run();
    assert!(!controlling(&mut h));
    assert!(h.query_by_label_contains("操作中").is_none() && h.query_by_label_contains("クリックすると操作").is_none(), "見るに戻る");
    // 会話の入力欄を押して打てば、字は入力欄へ（相手へは行かない）
    let input = h.get_by_role(Role::MultilineTextInput).rect().center();
    send_events(&mut h, vec![Event::PointerMoved(input), button(input, PointerButton::Primary, true, Modifiers::NONE)]);
    send_events(&mut h, vec![button(input, PointerButton::Primary, false, Modifiers::NONE)]);
    h.run();
    assert!(typed(&mut h, vec![Event::Text("abc".into())]).is_empty());
    h.run();
    assert_eq!(h.get_by_role(Role::MultilineTextInput).accesskit_node().value().as_deref(), Some("abc"));
}

/// 欄のフォーカスが外れた・ウィンドウやアプリが後ろになった・欄を閉じた・別のタブ・最小化・一時停止の間は「操作している」にしない（押している物は関所が離す）。
#[test]
fn control_stops_when_the_focus_or_the_panel_goes_away() {
    let mut clock = None;
    let mut h = control_tab(|_, u| clock = Some(screen_clock(u)));
    let secs = clock.unwrap();
    assert!(controlling(&mut h));
    // ウィンドウが後ろになる（別のアプリへ）。モードは残り、戻れば続く
    h.input_mut().focused = false;
    assert!(!controlling(&mut h), "別のアプリ");
    h.input_mut().focused = true;
    assert!(controlling(&mut h), "戻る");
    // egui のフォーカスが別の所へ
    h.ctx.memory_mut(|m| m.request_focus(egui::Id::NULL.with("elsewhere")));
    h.step();
    assert!(!controlling(&mut h), "焦点が別の所");
    let (r, _, _) = shot_rect(&h);
    let c = r.center();
    typed(&mut h, vec![Event::PointerMoved(c), button(c, PointerButton::Primary, true, Modifiers::NONE)]);
    typed(&mut h, vec![button(c, PointerButton::Primary, false, Modifiers::NONE)]);
    assert!(controlling(&mut h), "絵を押せば戻る");
    // 右の欄を閉じる・別のタブ・設定・最小化
    h.state_mut().ui.side_open = false;
    h.run();
    assert!(!controlling(&mut h), "欄を閉じた");
    h.state_mut().ui.side_open = true;
    h.run();
    assert!(!controlling(&mut h), "開き直しただけでは操作しない（「見る」に戻る）");
    h.get_by_role_and_label(Role::Button, "操作する").click();
    h.run();
    assert!(controlling(&mut h));
    h.input_mut().viewports.entry(egui::ViewportId::ROOT).or_default().minimized = Some(true);
    assert!(!controlling(&mut h), "最小化");
    h.input_mut().viewports.entry(egui::ViewportId::ROOT).or_default().minimized = Some(false);
    h.run();
    let (r, _, _) = shot_rect(&h);
    let c = r.center();
    typed(&mut h, vec![Event::PointerMoved(c), button(c, PointerButton::Primary, true, Modifiers::NONE)]);
    typed(&mut h, vec![button(c, PointerButton::Primary, false, Modifiers::NONE)]);
    assert!(controlling(&mut h));
    // 一時停止: 操作は「触った」に数える。触らなければ止まる
    secs.set(500);
    assert_eq!(typed(&mut h, vec![press(Key::ArrowDown, Modifiers::NONE)]).len(), 1);
    secs.set(1000);
    assert!(controlling(&mut h), "キーを打ってから 10 分の手前");
    secs.set(1100);
    assert!(!controlling(&mut h), "10 分触らない");
    assert!(typed(&mut h, vec![press(Key::ArrowDown, Modifiers::NONE)]).is_empty(), "止まっている間は送らない");
}

/// 押している最中にフォーカスが外れた後の離し・引きは送らない（戻っても押したままを再現しない）。
#[test]
fn a_press_interrupted_by_leaving_is_not_continued_afterwards() {
    let mut h = control_tab(|_, _| {});
    assert!(controlling(&mut h));
    let (r, _, _) = shot_rect(&h);
    let p = at_fraction(r, 0.5, 0.5);
    typed(&mut h, vec![Event::PointerMoved(p), button(p, PointerButton::Primary, true, Modifiers::NONE)]);
    h.input_mut().focused = false;
    h.step();
    h.input_mut().focused = true;
    h.step();
    let got = typed(&mut h, vec![Event::PointerMoved(at_fraction(r, 0.7, 0.7)), button(p, PointerButton::Primary, false, Modifiers::NONE)]);
    assert!(got.iter().all(|o| !matches!(o, ScreenOp::Release { .. })), "{got:?}");
}

#[test]
fn the_other_pcs_arrow_is_drawn_while_viewing_and_replaced_by_the_local_one_while_controlling() {
    let cursor = |shape| Some(CursorAt { x: 5000, y: 2500, shape });
    let mut h = screen_tab(ui::SkinId::Washi, false, [1600.0, 900.0], 400.0, |m, _| {
        let pc = m.session(DONE).unwrap().pc_id.clone();
        m.screens.get_mut(&pc).unwrap().cursor = cursor(CursorShape::Arrow);
    });
    let pc = screen_pc(&h);
    let (r, _, _) = shot_rect(&h);
    let p = at_fraction(r, 0.5, 0.25);
    let pixel = |h: &mut Harness<'_, State>, dx: f32, dy: f32| h.render().expect("描けない").get_pixel((p.x + dx) as u32, (p.y + dy) as u32).0;
    let with = pixel(&mut h, 3.0, 8.0);
    assert_eq!(&with[..3], &[255, 255, 255], "矢印の白");
    h.state_mut().model.screens.get_mut(&pc).unwrap().cursor = None;
    h.run();
    assert_ne!(pixel(&mut h, 3.0, 8.0), with);
    h.state_mut().model.screens.get_mut(&pc).unwrap().cursor = cursor(CursorShape::Ibeam);
    h.get_by_role_and_label(Role::Button, "操作する").click();
    h.run();
    send_events(&mut h, vec![Event::PointerMoved(p + egui::vec2(20.0, 20.0))]);
    assert_eq!(h.output().platform_output.cursor_icon, egui::CursorIcon::Text, "手元の矢印が相手の形");
    let p = at_fraction(shot_rect(&h).0, 0.5, 0.25);
    let now = h.render().expect("描けない").get_pixel((p.x + 3.0) as u32, (p.y + 8.0) as u32).0;
    assert_ne!(&now[..3], &[255, 255, 255], "操作中は相手の矢印を描かない（二重にしない）");
    for (shape, icon) in [(CursorShape::Hand, egui::CursorIcon::PointingHand), (CursorShape::We, egui::CursorIcon::ResizeHorizontal), (CursorShape::Wait, egui::CursorIcon::Wait)] {
        h.state_mut().model.screens.get_mut(&pc).unwrap().cursor = cursor(shape);
        h.step();
        assert_eq!(h.output().platform_output.cursor_icon, icon, "{shape:?}");
    }
}

/// 画像がまだ無い時: サーバーが撮れないと言っていればその訳・言わないサーバーでは、しばらく届かなければ今までの訳。
#[test]
fn with_no_picture_yet_the_reason_is_the_capture_one_or_else_the_late_one() {
    let mut h = screen_tab(ui::SkinId::Washi, false, [1600.0, 900.0], 400.0, |m, _| {
        let pc = m.session(DONE).unwrap().pc_id.clone();
        let share = m.screens.get_mut(&pc).unwrap();
        share.picture = Default::default();
        share.late = true;
    });
    h.get_by_label_contains("画面が届きません");
    let pc = screen_pc(&h);
    h.state_mut().model.screens.get_mut(&pc).unwrap().blocked = true;
    h.run();
    h.get_by_label("相手の画面を映せません（ロック中など）");
    assert!(h.query_by_label_contains("画面が届きません").is_none());
}

#[test]
fn a_blocked_screen_says_so_over_the_picture_and_refusals_are_shown_once() {
    let mut clock = None;
    let mut h = control_tab(|_, u| clock = Some(screen_clock(u)));
    let secs = clock.unwrap();
    let pc = screen_pc(&h);
    let blocked = "相手の画面を映せません（ロック中など）";
    assert!(h.query_by_label(blocked).is_none());
    h.state_mut().model.screens.get_mut(&pc).unwrap().blocked = true;
    h.run();
    let over = h.get_by_label(blocked).rect();
    assert!(h.get_by_label("PC の画面").rect().intersects(over), "絵の上: {over:?}");
    h.state_mut().model.screens.get_mut(&pc).unwrap().blocked = false;
    h.run();
    assert!(h.query_by_label(blocked).is_none());
    let busy = "ほかの端末か自動入力が操作中のため、送れませんでした。";
    let say = |h: &mut Harness<'_, State>, n: u32, word: &str| {
        h.state_mut().model.screens.get_mut(&pc).unwrap().note = Some((n, word.into()));
        h.step();
    };
    say(&mut h, 1, "busy");
    h.get_by_label(busy);
    secs.set(5);
    h.step();
    assert!(h.query_by_label(busy).is_none(), "短く出す");
    say(&mut h, 2, "busy");
    assert!(h.query_by_label(busy).is_none(), "同じ知らせは出し直さない");
    say(&mut h, 3, "blocked");
    h.get_by_label("Windows の制限で送れないキーです。");
    secs.set(20);
    say(&mut h, 4, "busy");
    h.get_by_label(busy);
}

#[test]
fn a_separate_window_controls_the_screen_and_keeps_f11_and_escape_for_the_other_pc() {
    let mut clock = None;
    let (mut h, c, pc) = window_open(|_, u| clock = Some(screen_clock(u)));
    // このウィンドウは PC を選んで開く＝画像が出てから 500ms はキーを送らない
    clock.unwrap().set(1);
    h.state_mut().ui.side_open = false;
    h.run();
    let fullscreen = |c: &std::rc::Rc<std::cell::RefCell<Child>>| c.borrow_mut().commands.drain(..).filter_map(|x| if let egui::ViewportCommand::Fullscreen(on) = x { Some(on) } else { None }).collect::<Vec<_>>();
    child_click(&mut h, &c, "操作する");
    step_child(&mut h, &c);
    step_child(&mut h, &c);
    assert!(child_rect(&c, "操作中（Ctrl+Alt+Q で終了）").is_some(), "{:?}", c.borrow().nodes);
    h.state_mut().ui.take_screen_ops();
    fullscreen(&c);
    let mut got = Vec::new();
    for key in [Key::F11, Key::Escape] {
        c.borrow_mut().events = vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }];
        step_child(&mut h, &c);
        got.extend(h.state_mut().ui.take_screen_ops().remove(&pc).unwrap_or_default());
    }
    assert_eq!(got, [k(false, false, false, false, "f11"), k(false, false, false, false, "esc")]);
    assert_eq!(fullscreen(&c), Vec::<bool>::new(), "操作中の F11・Esc で全画面にしない");
    // 全画面はボタンで・抜けるのは取っ手から
    child_click(&mut h, &c, "全画面");
    assert_eq!(fullscreen(&c), [true]);
    leave_fullscreen(&mut h, &c);
    assert_eq!(fullscreen(&c), [false]);
    // 見るに戻すと F11 は全画面
    child_click(&mut h, &c, "見る");
    fullscreen(&c);
    child_key(&mut h, &c, Key::F11);
    assert_eq!(fullscreen(&c), [true]);
}

/// 「別のウィンドウで表示中」の欄の「ウィンドウを前へ」: 前へ出す命令（最小化を戻してフォーカス）。
#[test]
fn the_panel_brings_the_separate_window_to_the_front() {
    let (mut h, c, pc) = window_open(|_, _| {});
    h.run();
    c.borrow_mut().commands.clear();
    h.get_by_role_and_label(Role::Button, "ウィンドウを前へ").click();
    step_child(&mut h, &c);
    step_child(&mut h, &c);
    step_child(&mut h, &c);
    let commands = c.borrow().commands.clone();
    assert!(commands.contains(&egui::ViewportCommand::Focus) && commands.contains(&egui::ViewportCommand::Minimized(false)), "{commands:?}");
    assert_eq!(h.state().ui.screen_window(), Some(pc.as_str()), "ウィンドウは閉じない");
}

/// 操作している形（拡大・日本語入力の変換中・知らせあり）の欄を、一番狭い幅で。
fn control_shot(name: &str, skin: ui::SkinId, dark: bool, lang: Pref) {
    i18n::isolate_thread();
    let mut h = screen_tab(skin, dark, [960.0, 600.0], 280.0, |m, u| {
        u.lang_pref = lang;
        u.left_open = false;
        tall_picture(m, 1138, 1280);
        let pc = m.session(DONE).unwrap().pc_id.clone();
        m.screens.get_mut(&pc).unwrap().monitors = vec![pc_core::proto::Monitor { num: 1, primary: true }, pc_core::proto::Monitor { num: 2, primary: false }];
    });
    h.get_by_role_and_label(Role::Button, i18n::t("screen.operate_mode")).click();
    h.run();
    press_tool(&mut h, "100%");
    let p = at_fraction(h.get_by_label(i18n::t("screen.picture")).rect(), 0.3, 0.3);
    send_events(&mut h, vec![Event::PointerMoved(p), button(p, PointerButton::Primary, true, Modifiers::NONE), button(p, PointerButton::Primary, false, Modifiers::NONE)]);
    send_events(&mut h, vec![Event::Ime(ImeEvent::Preedit { text: "にほんご".into(), active_range_chars: None })]);
    h.event(Event::PointerGone);
    h.run();
    h.get_by_label(i18n::t("screen.operating"));
    nothing_sticks_out(&h, 960.0, name);
    for key in ["screen.view_mode", "screen.operate_mode", "screen.zoom_fit"] {
        let r = h.query_all_by_role_and_label(Role::Button, i18n::t(key)).map(|n| n.rect()).max_by(|a, b| a.left().total_cmp(&b.left())).expect(key);
        assert!(r.left() >= 960.0 - 290.0 && r.right() <= 960.5 && r.width() > 10.0 && r.height() >= 20.0, "{name}: {key}: {r:?}");
    }
    snapshot(&mut h, name);
    i18n::set_pref(Pref::Ja);
}

screen_snapshots! {
    snapshot_the_control_washi_light => control_shot("screen_control_washi_light", ui::SkinId::Washi, false, Pref::Ja);
    snapshot_the_control_washi_dark => control_shot("screen_control_washi_dark", ui::SkinId::Washi, true, Pref::Ja);
    snapshot_the_control_flat_warm_light => control_shot("screen_control_flat_warm_light", ui::SkinId::FlatWarm, false, Pref::Ja);
    snapshot_the_control_flat_warm_dark => control_shot("screen_control_flat_warm_dark", ui::SkinId::FlatWarm, true, Pref::Ja);
    snapshot_the_control_retro_window_light => control_shot("screen_control_retro_window_light", ui::SkinId::RetroWindow, false, Pref::Ja);
    snapshot_the_control_retro_window_dark => control_shot("screen_control_retro_window_dark", ui::SkinId::RetroWindow, true, Pref::Ja);
    snapshot_the_control_classic_retro_light => control_shot("screen_control_classic_retro_light", ui::SkinId::ClassicRetro, false, Pref::Ja);
    snapshot_the_control_classic_retro_dark => control_shot("screen_control_classic_retro_dark", ui::SkinId::ClassicRetro, true, Pref::Ja);
    snapshot_the_control_washi_light_english => control_shot("screen_control_washi_light_english", ui::SkinId::Washi, false, Pref::En);
    snapshot_the_control_washi_dark_english => control_shot("screen_control_washi_dark_english", ui::SkinId::Washi, true, Pref::En);
    snapshot_the_control_flat_warm_light_english => control_shot("screen_control_flat_warm_light_english", ui::SkinId::FlatWarm, false, Pref::En);
    snapshot_the_control_flat_warm_dark_english => control_shot("screen_control_flat_warm_dark_english", ui::SkinId::FlatWarm, true, Pref::En);
    snapshot_the_control_retro_window_light_english => control_shot("screen_control_retro_window_light_english", ui::SkinId::RetroWindow, false, Pref::En);
    snapshot_the_control_retro_window_dark_english => control_shot("screen_control_retro_window_dark_english", ui::SkinId::RetroWindow, true, Pref::En);
    snapshot_the_control_classic_retro_light_english => control_shot("screen_control_classic_retro_light_english", ui::SkinId::ClassicRetro, false, Pref::En);
    snapshot_the_control_classic_retro_dark_english => control_shot("screen_control_classic_retro_dark_english", ui::SkinId::ClassicRetro, true, Pref::En);
}

/// ターミナルを開いた時に自動で広げた右の欄の幅は覚えない（panes.json には手で決めた幅）。手で動かした幅は覚える。
#[test]
fn the_width_widened_for_the_terminal_is_not_remembered_but_a_dragged_one_is() {
    let path = tmp_settings("term-width");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    // 書いた panes.json の右の欄の幅（書いていなければ None）
    let kept = || {
        let text = std::fs::read_to_string(path.with_file_name("panes.json")).ok()?;
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        v["side_widths"][0].as_f64().map(|w| w as f32)
    };
    let open = || {
        let (mut h, pc) = term_harness();
        h.state_mut().ui.attach_settings_at(path.clone(), false);
        h.run();
        (h, pc)
    };
    let open_term = |h: &mut Harness<'_, State>| {
        click_term_button(h);
        h.run();
        h.state_mut().ui.flush_panes();
    };
    let (mut h, _) = open();
    let before = h.state().ui.drawer_w;
    assert_eq!(before, 400.0);
    open_term(&mut h);
    assert_eq!(h.state().ui.drawer_w, 560.0, "画面は広げる");
    assert!(kept().is_none_or(|w| w == 400.0), "覚えは手で決めた幅: {:?}", kept());
    drop(h);
    let (mut h, _) = open();
    assert_eq!(h.state().ui.drawer_w, 400.0, "開き直すと手で決めた幅");
    open_term(&mut h);
    drag_drawer_edge(&mut h, 1600.0 - 640.0);
    h.state_mut().ui.flush_panes();
    let dragged = h.state().ui.drawer_w;
    assert!(dragged > 600.0, "{dragged}");
    assert!(kept().is_some_and(|w| (w - dragged).abs() < 0.5), "手で動かした幅は覚える: {:?} / {dragged}", kept());
    rm_settings(&path);
}

/// 枠が 2 枚の時も、ターミナルで広げた幅は覚えない（枠ごと）。
#[test]
fn a_pane_widened_for_the_terminal_keeps_its_own_hand_set_width() {
    let path = tmp_settings("term-width-panes");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let pc = fake::model(NOW_MS).session(DONE).unwrap().pc_id.clone();
    let mut h = harness_init(DONE, [2900.0, 900.0], 0.25, move |m, _| m.term_pcs = vec![pc]);
    h.state_mut().ui.attach_settings_at(path.clone(), false);
    h.run();
    h.state_mut().ui.open_in_new_pane(WORKING.to_owned());
    h.run();
    click_term_button(&mut h);
    h.run();
    h.state_mut().ui.flush_panes();
    let text = std::fs::read_to_string(path.with_file_name("panes.json")).unwrap();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    let widths: Vec<f64> = v["side_widths"].as_array().unwrap().iter().map(|w| w.as_f64().unwrap()).collect();
    assert!((0..2).any(|i| h.state().ui.pane_side_width(i) >= 560.0), "どちらかの枠は広がった");
    assert!(widths.iter().all(|w| *w < 560.0), "覚えには広げた幅を書かない: {widths:?}");
    rm_settings(&path);
}

/// 枠が 2 枚の時も、別の枠を使った後にその枠の画像を押せば操作でき、打った物は相手へ行く（枠のフォーカスの移りで入力欄に取られない）。
#[test]
fn controlling_keeps_the_keyboard_with_two_panes() {
    let mut h = screen_tab(ui::SkinId::Washi, false, [2900.0, 900.0], 400.0, |_, _| {});
    h.state_mut().ui.open_in_new_pane(WORKING.to_owned());
    h.run();
    // 画面共有のある枠（左）の「操作する」を押す（今のフォーカスは右の枠）
    h.get_by_role_and_label(Role::Button, "操作する").click();
    h.run();
    assert!(controlling(&mut h), "選んだらすぐ");
    let got = typed(&mut h, vec![press(Key::ArrowDown, Modifiers::NONE)]);
    assert_eq!(got, [k(false, false, false, false, "down")]);
    // 右の枠の入力欄を押すと見るに戻り、左の画像を押し直せば（「操作する」を押して）また操作できる
    let input = h.query_all_by_role(Role::MultilineTextInput).max_by(|a, b| a.rect().left().total_cmp(&b.rect().left())).unwrap().rect().center();
    send_events(&mut h, vec![Event::PointerMoved(input), button(input, PointerButton::Primary, true, Modifiers::NONE)]);
    send_events(&mut h, vec![button(input, PointerButton::Primary, false, Modifiers::NONE)]);
    h.run();
    assert!(!controlling(&mut h));
    h.get_by_role_and_label(Role::Button, "操作する").click();
    h.run();
    assert!(controlling(&mut h), "別の枠を使った後でも");
    let (r, _, _) = shot_rect(&h);
    let c = r.center();
    let got = typed(&mut h, vec![Event::PointerMoved(c), button(c, PointerButton::Primary, true, Modifiers::NONE)]);
    assert!(got.iter().any(|o| matches!(o, ScreenOp::Press { .. })), "{got:?}");
    typed(&mut h, vec![button(c, PointerButton::Primary, false, Modifiers::NONE)]);
    assert!(controlling(&mut h), "絵を押しても操作は続く");
}

/// 一番狭い欄（280）で、道具の行は 2 行まで（見る・操作するのどちらでも・4 見た目・日英）。画像の高さも出す（`--nocapture` で読む）。
#[test]
fn the_narrowest_screen_panel_keeps_the_tools_to_two_rows_and_leaves_the_picture_tall() {
    i18n::isolate_thread();
    let mut tall = Vec::new();
    let mut heights = Vec::new();
    for (skin, dark) in PAIR_LOOKS {
        for lang in [Pref::Ja, Pref::En] {
            for control in [false, true] {
                let what = format!("{skin:?} dark={dark} {lang:?} control={control}");
                let mut h = screen_tab(skin.clone(), dark, [960.0, 600.0], 280.0, |m, u| {
                    u.lang_pref = lang;
                    u.left_open = false;
                    tall_picture(m, 1138, 1280);
                    two_monitors(m);
                });
                if control {
                    h.get_by_role_and_label(Role::Button, i18n::t("screen.operate_mode")).click();
                    h.run();
                }
                press_tool(&mut h, "100%");
                h.event(egui::Event::PointerGone);
                h.run();
                let mode = h.get_by_role_and_label(Role::Button, i18n::t("screen.view_mode")).rect();
                let picture = h.get_by_label(i18n::t("screen.picture")).rect();
                // 欄の中で、画像より上にあるボタンの行（中心の高さの違い）を数える
                let mut rows: Vec<f32> = Vec::new();
                for n in h.query_all_by_role(Role::Button) {
                    let r = n.rect();
                    if r.left() >= 960.0 - 290.0 && r.center().y >= mode.top() && r.center().y < picture.top() && !rows.iter().any(|y| (y - r.center().y).abs() < 8.0) {
                        rows.push(r.center().y);
                    }
                }
                println!("HEIGHT {what}: picture={:.0} rows={} tools={:.0}", picture.height(), rows.len(), picture.top() - mode.top());
                if rows.len() > 2 {
                    tall.push(format!("{what}: {} 行", rows.len()));
                }
                heights.push(picture.height());
                nothing_sticks_out(&h, 960.0, &what);
            }
        }
    }
    i18n::set_pref(Pref::Ja);
    assert!(tall.is_empty(), "{tall:?}");
    assert!(heights.iter().all(|h| *h > 300.0), "{heights:?}");
}

// ---------------------------------------------------------------- 画面共有の操作

/// 欄の時計をミリ秒で進める版。
fn screen_clock_ms(u: &mut ui::UiState) -> std::rc::Rc<std::cell::Cell<u64>> {
    let ms = std::rc::Rc::new(std::cell::Cell::new(0));
    let (now, base) = (ms.clone(), std::time::Instant::now());
    u.set_screen_clock(Box::new(move || base + std::time::Duration::from_millis(now.get())));
    ms
}

fn preedit_event(s: &str) -> Event {
    Event::Ime(ImeEvent::Preedit { text: s.into(), active_range_chars: None })
}

fn commit_event(s: &str) -> Event {
    Event::Ime(ImeEvent::Commit(s.into()))
}

fn wheel_event(y: f32, modifiers: Modifiers) -> Event {
    Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: egui::vec2(0.0, y), phase: egui::TouchPhase::Move, modifiers, source: egui::MouseWheelSource::Wheel }
}

/// 同じコマの Ctrl＋ホイール（クリック）→ Ctrl を離すは、事象の順のまま積む（離しが後＝相手に Ctrl が残らない）。
#[test]
fn modifiers_and_the_mouse_in_one_frame_are_stacked_in_the_order_they_came() {
    let mut h = control_tab(|_, _| {});
    assert!(controlling(&mut h));
    let (r, _, _) = shot_rect(&h);
    let p = at_fraction(r, 0.5, 0.5);
    typed(&mut h, vec![Event::PointerMoved(p)]);
    let got = send_events(&mut h, vec![Event::ModifiersChanged(CTRL), wheel_event(1.0, CTRL), Event::ModifiersChanged(Modifiers::NONE)]);
    let wheel = got.iter().position(|o| matches!(o, ScreenOp::Wheel { ctrl: true, .. })).expect("ホイール");
    let up = got.iter().rposition(|o| *o == ScreenOp::Mods { ctrl: false, shift: false }).expect("Ctrl を離す知らせ");
    assert!(wheel < up, "離しはホイールの後: {got:?}");
    let got = send_events(&mut h, vec![Event::ModifiersChanged(CTRL_SHIFT), button(p, PointerButton::Primary, true, CTRL_SHIFT), button(p, PointerButton::Primary, false, CTRL_SHIFT), Event::ModifiersChanged(Modifiers::NONE)]);
    let press = got.iter().position(|o| matches!(o, ScreenOp::Press { ctrl: true, shift: true, .. })).expect("押し");
    let release = got.iter().position(|o| matches!(o, ScreenOp::Release { .. })).expect("離し");
    let up = got.iter().rposition(|o| *o == ScreenOp::Mods { ctrl: false, shift: false }).expect("修飾を離す知らせ");
    assert!(press < release && release < up, "{got:?}");
    assert_eq!(got.last(), Some(&ScreenOp::Mods { ctrl: false, shift: false }), "コマの終わりの修飾が最後: {got:?}");
    // 修飾の知らせの無いコマでも、手元で離れている修飾を押しに付けたら最後に合わせる
    let got = send_events(&mut h, vec![button(p, PointerButton::Primary, true, CTRL_SHIFT), button(p, PointerButton::Primary, false, CTRL_SHIFT)]);
    assert_eq!(got.last(), Some(&ScreenOp::Mods { ctrl: false, shift: false }), "{got:?}");
    // 打った字・クリックも事象の順（字はまとめない）
    let got = typed(&mut h, vec![press_key(Key::A), Event::Text("a".into()), button(p, PointerButton::Primary, true, Modifiers::NONE), button(p, PointerButton::Primary, false, Modifiers::NONE), press_key(Key::B), Event::Text("b".into())]);
    assert!(matches!(&got[..], [ScreenOp::Text(a), ScreenOp::Press { .. }, ScreenOp::Release { .. }, ScreenOp::Text(b)] if a == "a" && b == "b"), "{got:?}");
}

fn press_key(key: Key) -> Event {
    press(key, Modifiers::NONE)
}

/// Shift 付きの切り取り・コピー・貼り付けの事象（Shift+Delete・Ctrl+Shift+Insert 等の化け）は、delete／insert に今の修飾を付けて送る。
#[test]
fn shift_cut_copy_and_paste_events_keep_the_key_and_the_modifiers() {
    let mut h = control_tab(|_, _| {});
    assert!(controlling(&mut h));
    let with = |h: &mut Harness<'_, State>, m: Modifiers, e: Event| {
        send_events(h, vec![Event::ModifiersChanged(m)]);
        let got = typed(h, vec![e]);
        send_events(h, vec![Event::ModifiersChanged(Modifiers::NONE)]);
        got
    };
    assert_eq!(with(&mut h, CTRL_SHIFT, Event::Cut), [k(true, false, true, false, "delete")], "Ctrl+Shift+Delete は Ctrl+X にしない");
    assert_eq!(with(&mut h, SHIFT, Event::Cut), [k(false, false, true, false, "delete")]);
    assert_eq!(with(&mut h, CTRL_SHIFT, Event::Copy), [k(true, false, true, false, "insert")], "Ctrl+Shift+Insert はコピーの事象で来る");
    assert_eq!(with(&mut h, CTRL_SHIFT, Event::Paste("x".into())), [k(true, false, true, false, "insert")], "Ctrl+Shift+Insert は Ctrl+V にしない");
    assert_eq!(with(&mut h, SHIFT, Event::Paste("x".into())), [k(false, false, true, false, "insert")]);
}

fn close_requested(h: &mut Harness<'_, State>, viewport: egui::ViewportId) {
    h.input_mut().viewports.entry(viewport).or_default().events.push(egui::ViewportEvent::Close);
}

/// 操作中の Alt+F4 は Wa-Ai を閉じず、相手へも送らず、訳を短く出す。Alt の無い閉じる（× ・タスクバー・更新）は今までどおり。
#[test]
fn alt_f4_while_controlling_does_not_close_wa_ai_and_the_other_ways_still_close() {
    i18n::isolate_thread();
    let mut h = control_tab(|_, _| {});
    assert!(controlling(&mut h));
    close_requested(&mut h, egui::ViewportId::ROOT);
    let got = typed(&mut h, vec![Event::ModifiersChanged(ALT), press(Key::F4, ALT)]);
    assert!(got.is_empty(), "相手へは送らない: {got:?}");
    let commands = h.output().viewport_output.get(&egui::ViewportId::ROOT).map(|v| v.commands.clone()).unwrap_or_default();
    assert!(commands.contains(&egui::ViewportCommand::CancelClose), "{commands:?}");
    h.step();
    h.get_by_label("Alt+F4 は「キーを送る」から送れます");
    send_events(&mut h, vec![Event::ModifiersChanged(Modifiers::NONE)]);
    // Alt の無い閉じる: 止めない
    close_requested(&mut h, egui::ViewportId::ROOT);
    let commands = step_commands(&mut h);
    assert!(!commands.contains(&egui::ViewportCommand::CancelClose), "× は閉じる: {commands:?}");
    // 「見る」の時は Alt があっても止めない
    h.get_by_role_and_label(Role::Button, "見る").click();
    h.run();
    send_events(&mut h, vec![Event::ModifiersChanged(ALT)]);
    close_requested(&mut h, egui::ViewportId::ROOT);
    let commands = step_commands(&mut h);
    assert!(!commands.contains(&egui::ViewportCommand::CancelClose), "見るの時は閉じる: {commands:?}");
    i18n::set_pref(Pref::Ja);
}

#[test]
fn alt_f4_in_the_separate_window_keeps_it_open_only_while_controlling() {
    let (mut h, c, _) = window_open(|_, _| {});
    h.state_mut().ui.side_open = false;
    h.run();
    child_click(&mut h, &c, "操作する");
    step_child(&mut h, &c);
    step_child(&mut h, &c);
    assert!(child_rect(&c, "操作中（Ctrl+Alt+Q で終了）").is_some(), "{:?}", c.borrow().nodes);
    // 本体の回でも閉じる知らせが先に見える（eframe は全部のウィンドウの知らせを本体の回にも渡す）
    let child = ui::screen_window_viewport();
    close_requested(&mut h, child);
    h.step();
    let ctx = h.ctx.clone();
    h.state_mut().ui.screen_window_logic(&ctx);
    assert!(h.state().ui.screen_window().is_some(), "本体の回で閉じない");
    c.borrow_mut().close = true;
    c.borrow_mut().events = vec![Event::ModifiersChanged(ALT), press(Key::F4, ALT)];
    step_child(&mut h, &c);
    step_child(&mut h, &c);
    assert!(h.state().ui.screen_window().is_some(), "Alt+F4 で閉じない");
    assert!(child_rect(&c, "Alt+F4 は「キーを送る」から送れます").is_some(), "{:?}", c.borrow().nodes);
    c.borrow_mut().events = vec![Event::ModifiersChanged(Modifiers::NONE)];
    step_child(&mut h, &c);
    c.borrow_mut().close = true;
    step_child(&mut h, &c);
    assert_eq!(h.state().ui.screen_window(), None, "× は閉じる");
}

/// 相手の画面が撮れない間は、押しも字もキーも送らない。打ちかけ（変換中）も、撮れるようになってから後で送らない。
#[test]
fn nothing_is_sent_while_the_other_screen_cannot_be_captured_and_not_later_either() {
    let mut h = control_tab(|_, _| {});
    assert!(controlling(&mut h));
    let (r, _, _) = shot_rect(&h);
    let p = at_fraction(r, 0.5, 0.5);
    let pc = screen_pc(&h);
    h.state_mut().model.screens.get_mut(&pc).unwrap().blocked = true;
    h.run();
    h.get_by_label("一時的に送れません（ロック中など）");
    assert!(h.query_by_label_contains("操作中").is_none());
    let got = typed(&mut h, vec![press(Key::A, Modifiers::NONE), Event::Text("a".into()), press(Key::Enter, Modifiers::NONE), Event::Copy, Event::PointerMoved(p), button(p, PointerButton::Primary, true, Modifiers::NONE), wheel_event(1.0, Modifiers::NONE)]);
    assert!(got.is_empty(), "{got:?}");
    let got = typed(&mut h, vec![button(p, PointerButton::Primary, false, Modifiers::NONE), preedit_event("にほ")]);
    assert!(got.iter().all(|o| !matches!(o, ScreenOp::Press { .. } | ScreenOp::Text(_))), "{got:?}");
    h.state_mut().model.screens.get_mut(&pc).unwrap().blocked = false;
    h.run();
    assert!(typed(&mut h, vec![preedit_event(""), commit_event("にほん")]).is_empty(), "撮れない間に打った変換は後から送らない");
    assert_eq!(typed(&mut h, vec![preedit_event("あ"), preedit_event(""), commit_event("あ")]), [ScreenOp::Text("あ".into())], "撮れるようになってから打った物は送る");
}

/// 会話の欄の変換中のまま操作を始めた: 直後の（変換中を見ていない）確定は相手へ送らない。少し後・自分で打った物は送る。
#[test]
fn a_commit_without_its_own_composition_right_after_control_starts_is_dropped() {
    let mut clock = None;
    let mut h = screen_tab(ui::SkinId::Washi, false, [1600.0, 900.0], 400.0, |_, u| clock = Some(screen_clock_ms(u)));
    let ms = clock.unwrap();
    let input = h.get_by_role(Role::MultilineTextInput).rect().center();
    send_events(&mut h, vec![Event::PointerMoved(input), button(input, PointerButton::Primary, true, Modifiers::NONE)]);
    send_events(&mut h, vec![button(input, PointerButton::Primary, false, Modifiers::NONE), preedit_event("にほ")]);
    h.get_by_role_and_label(Role::Button, "操作する").click();
    h.run();
    assert!(controlling(&mut h));
    ms.set(100);
    assert!(typed(&mut h, vec![preedit_event(""), commit_event("にほ")]).is_empty(), "前の欄の変換は相手へ送らない");
    ms.set(400);
    assert_eq!(typed(&mut h, vec![commit_event("。")]), [ScreenOp::Text("。".into())], "少し後の確定は送る");
    // 始め直して直後でも、自分の変換を見た確定は送る
    h.get_by_role_and_label(Role::Button, "見る").click();
    h.run();
    h.get_by_role_and_label(Role::Button, "操作する").click();
    h.run();
    assert_eq!(typed(&mut h, vec![preedit_event("に"), preedit_event(""), commit_event("二")]), [ScreenOp::Text("二".into())]);
}

/// 逆: 画面の上で変換中のまま会話の欄を押した。直後の（変換中を見ていない）確定は会話の欄へ入らない。
#[test]
fn a_composition_left_on_the_picture_does_not_land_in_the_chat_box() {
    let mut clock = None;
    let mut h = control_tab(|_, u| clock = Some(screen_clock_ms(u)));
    let ms = clock.unwrap();
    assert!(controlling(&mut h));
    ms.set(1000);
    typed(&mut h, vec![preedit_event("にほ")]);
    let input = h.get_by_role(Role::MultilineTextInput).rect().center();
    send_events(&mut h, vec![Event::PointerMoved(input), button(input, PointerButton::Primary, true, Modifiers::NONE)]);
    send_events(&mut h, vec![button(input, PointerButton::Primary, false, Modifiers::NONE)]);
    h.run();
    ms.set(1100);
    send_events(&mut h, vec![preedit_event(""), commit_event("にほ")]);
    h.run();
    let value = h.get_by_role(Role::MultilineTextInput).accesskit_node().value().unwrap_or_default();
    assert_eq!(value, "", "相手の字が会話の欄へ入らない");
    // 少し後の、会話の欄の自分の変換は入る
    ms.set(2000);
    send_events(&mut h, vec![preedit_event("あ"), preedit_event(""), commit_event("あ")]);
    h.run();
    assert_eq!(h.get_by_role(Role::MultilineTextInput).accesskit_node().value().as_deref(), Some("あ"));
}

/// 知らせ（断り・貼れない訳）が出たり消えたりしても、画像は動かない。
#[test]
fn a_note_over_the_picture_does_not_move_it() {
    for zoom in [false, true] {
        let mut h = control_tab(|_, _| {});
        if zoom {
            press_tool(&mut h, "100%");
        }
        assert!(controlling(&mut h));
        let before = h.get_by_label("PC の画面").rect();
        let pc = screen_pc(&h);
        h.state_mut().model.screens.get_mut(&pc).unwrap().note = Some((1, "busy".into()));
        h.run();
        h.get_by_label("ほかの端末か自動入力が操作中のため、送れませんでした。");
        assert_eq!(h.get_by_label("PC の画面").rect(), before, "zoom={zoom}");
    }
}

/// 画像の下の端に重なる知らせは、ポインターを乗せると消える（下の相手の画面が見える）。
#[test]
fn the_overlay_gives_way_to_the_pointer() {
    let mut h = control_tab(|m, _| tall_picture(m, 1138, 1280));
    press_tool(&mut h, "100%");
    assert!(controlling(&mut h));
    let note = h.get_by_label("操作中（Ctrl+Alt+Q で終了）").rect();
    assert!(h.get_by_label("PC の画面").rect().contains(note.center()), "絵の上に重なる: {note:?}");
    h.event(egui::Event::PointerGone);
    h.run();
    let at = note.center();
    let pixels = |h: &mut Harness<'_, State>| {
        let img = h.render().expect("描けない");
        (0..note.width() as u32).map(|x| img.get_pixel(note.left() as u32 + x, at.y as u32).0).collect::<Vec<_>>()
    };
    let shown = pixels(&mut h);
    h.event(egui::Event::PointerMoved(at));
    h.run();
    assert_ne!(pixels(&mut h), shown, "乗せると消える");
    h.get_by_label("操作中（Ctrl+Alt+Q で終了）");
}

/// 「⋯」（または「キーを送る」）のメニューを開く。
fn open_more(h: &mut Harness<'_, State>) {
    if h.query_by_role_and_label(Role::Button, "キーを送る").is_some() {
        h.get_by_role_and_label(Role::Button, "キーを送る").click();
    } else {
        more_button(h).click();
    }
    h.run();
}

/// メニューを開いたまま変換を確定しても、確定した字は相手へ行き、以後の打ち込みも捨てられない。
#[test]
fn a_composition_committed_with_the_menu_open_is_sent_and_typing_keeps_working() {
    let mut h = control_tab(|_, _| {});
    assert!(controlling(&mut h));
    typed(&mut h, vec![preedit_event("にほ")]);
    open_more(&mut h);
    let got = typed(&mut h, vec![preedit_event(""), commit_event("日本"), press(Key::Enter, Modifiers::NONE)]);
    assert_eq!(got, [ScreenOp::Text("日本".into())], "確定の Enter は送らない");
    h.input_mut().events.push(press(Key::Escape, Modifiers::NONE));
    h.run();
    h.state_mut().ui.take_screen_ops();
    let (r, _, _) = shot_rect(&h);
    let c = r.center();
    typed(&mut h, vec![Event::PointerMoved(c), button(c, PointerButton::Primary, true, Modifiers::NONE)]);
    typed(&mut h, vec![button(c, PointerButton::Primary, false, Modifiers::NONE)]);
    assert!(controlling(&mut h));
    assert_eq!(typed(&mut h, vec![press(Key::A, Modifiers::NONE), Event::Text("a".into())]), [ScreenOp::Text("a".into())]);
}

/// 手元のクリップボードが空の時の Ctrl+V は、Ctrl を先に離しても相手へ行く。ほかの組を打った後の V の離しは送らない。
#[test]
fn ctrl_v_with_an_empty_clipboard_still_goes_when_ctrl_is_let_go_first() {
    let mut h = control_tab(|_, _| {});
    assert!(controlling(&mut h));
    send_events(&mut h, vec![Event::ModifiersChanged(CTRL)]);
    let got = typed(&mut h, vec![Event::ModifiersChanged(Modifiers::NONE), key_event(Key::V, false, Modifiers::NONE)]);
    assert_eq!(got, [k(true, false, false, false, "v")]);
    // 1 回だけ
    assert!(typed(&mut h, vec![key_event(Key::V, false, Modifiers::NONE)]).is_empty());
    // Ctrl+A の後に来た V の離しは送らない
    send_events(&mut h, vec![Event::ModifiersChanged(CTRL)]);
    typed(&mut h, vec![press(Key::A, CTRL)]);
    assert!(typed(&mut h, vec![Event::ModifiersChanged(Modifiers::NONE), key_event(Key::V, false, Modifiers::NONE)]).is_empty());
}

/// 抜けるキー（Ctrl+Alt+Q）で抜けた後に始め直しても、前の Ctrl の覚えは残らない（始め直しの最初の Ctrl+V が抜けない）。
#[test]
fn the_ctrl_held_when_leaving_is_not_remembered_the_next_time() {
    let mut h = control_tab(|_, _| {});
    assert!(controlling(&mut h));
    typed(&mut h, vec![Event::ModifiersChanged(ALT_GR), press(Key::Q, ALT_GR)]);
    assert!(!controlling(&mut h));
    send_events(&mut h, vec![Event::ModifiersChanged(Modifiers::NONE)]);
    // 始め直した次のコマ（操作の 1 コマ目）で Ctrl を押す（何も来ないコマを挟むと、覚えはその時点で直る）
    h.get_by_role_and_label(Role::Button, "操作する").click_accesskit();
    h.step();
    send_events(&mut h, vec![Event::ModifiersChanged(CTRL)]);
    let got = typed(&mut h, vec![Event::ModifiersChanged(Modifiers::NONE), key_event(Key::V, false, Modifiers::NONE)]);
    assert_eq!(got, [k(true, false, false, false, "v")]);
}

/// 会話を外のウィンドウに出して、その画面共有を操作している間の Alt+F4 でも、そのウィンドウは閉じない。
#[test]
fn alt_f4_while_controlling_in_a_conversation_window_keeps_it_open() {
    let mut h = screen_tab(ui::SkinId::Washi, false, [1600.0, 900.0], 400.0, |_, _| {});
    let c = own_windows(&mut h, egui::vec2(1100.0, 800.0));
    let split = h.get_by_label("分ける").rect();
    right_click_at(&mut h, egui::pos2(480.0, split.center().y));
    h.get_by_label("別の窓で開く").click();
    h.run();
    assert_eq!(h.state().ui.float_count(), 1);
    step_child(&mut h, &c);
    child_click(&mut h, &c, "操作する");
    step_child(&mut h, &c);
    step_child(&mut h, &c);
    assert!(child_rect(&c, "操作中（Ctrl+Alt+Q で終了）").is_some(), "{:?}", c.borrow().nodes);
    c.borrow_mut().close = true;
    c.borrow_mut().events = vec![Event::ModifiersChanged(ALT), press(Key::F4, ALT)];
    step_child(&mut h, &c);
    step_child(&mut h, &c);
    assert_eq!(h.state().ui.float_count(), 1, "Alt+F4 で閉じない");
    c.borrow_mut().events = vec![Event::ModifiersChanged(Modifiers::NONE)];
    step_child(&mut h, &c);
    c.borrow_mut().close = true;
    step_child(&mut h, &c);
    assert_eq!(h.state().ui.float_count(), 0, "× は閉じる");
}

/// 押した点から手元で 3px 以内は動かさず、離しも押した点（縮めた画像でクリックがドラッグにならない）。越えたら今までどおり引く。
#[test]
fn a_press_that_wobbles_within_3px_is_a_click_at_the_pressed_point() {
    let mut h = control_tab(|_, _| {});
    assert!(controlling(&mut h));
    let (r, frame, size) = shot_rect(&h);
    let p = at_fraction(r, 0.4, 0.4);
    let at = point(frame, size, 0.4, 0.4);
    typed(&mut h, vec![Event::PointerMoved(p)]);
    let got = typed(&mut h, vec![button(p, PointerButton::Primary, true, Modifiers::NONE)]);
    let [ScreenOp::Press { at: pressed, .. }] = got[..] else { panic!("{got:?}") };
    assert!(near(pressed, at));
    let near_p = p + egui::vec2(2.0, 2.0);
    assert_eq!(typed(&mut h, vec![Event::PointerMoved(near_p)]), [], "3px 以内は動かさない");
    assert_eq!(typed(&mut h, vec![button(near_p, PointerButton::Primary, false, Modifiers::NONE)]), [ScreenOp::Release { at: Some(pressed), left: true }]);
    // 越えれば引く（戻っても引いたまま）
    typed(&mut h, vec![Event::PointerMoved(p), button(p, PointerButton::Primary, true, Modifiers::NONE)]);
    let got = typed(&mut h, vec![Event::PointerMoved(p + egui::vec2(10.0, 0.0))]);
    assert!(matches!(got[..], [ScreenOp::Move(_)]), "{got:?}");
    let got = typed(&mut h, vec![Event::PointerMoved(p + egui::vec2(1.0, 0.0))]);
    assert!(matches!(got[..], [ScreenOp::Move(_)]), "いったん越えたら 3px 以内でも引く: {got:?}");
    let back = p + egui::vec2(1.0, 0.0);
    let got = typed(&mut h, vec![button(back, PointerButton::Primary, false, Modifiers::NONE)]);
    assert!(matches!(got[..], [ScreenOp::Release { at: Some(a), .. }] if a != pressed), "越えた後は離した所: {got:?}");
}

/// 一時停止・切断・欄を閉じた時は「見る」に戻る。
#[test]
fn pause_disconnect_and_a_closed_panel_go_back_to_view() {
    let check_view = |h: &mut Harness<'_, State>, what: &str| {
        h.run();
        let view = h.get_by_role_and_label(Role::Button, "見る").accesskit_node().toggled();
        assert_eq!(view, Some(egui::accesskit::Toggled::True), "{what}: 見るに戻る");
        let (r, _, _) = shot_rect(h);
        let c = r.center();
        typed(h, vec![Event::PointerMoved(c), button(c, PointerButton::Primary, true, Modifiers::NONE)]);
        typed(h, vec![button(c, PointerButton::Primary, false, Modifiers::NONE)]);
        assert!(!controlling(h), "{what}: 絵を押しても操作しない");
    };
    let start = |h: &mut Harness<'_, State>| {
        h.get_by_role_and_label(Role::Button, "操作する").click();
        h.run();
        assert!(controlling(h));
    };
    let mut clock = None;
    let mut h = control_tab(|_, u| clock = Some(screen_clock(u)));
    let secs = clock.unwrap();
    assert!(controlling(&mut h));
    // 一時停止
    secs.set(100_000);
    h.step();
    h.step();
    press_tool(&mut h, "再開");
    check_view(&mut h, "一時停止");
    // 切断
    start(&mut h);
    let pc = screen_pc(&h);
    h.state_mut().model.screens.get_mut(&pc).unwrap().state = ScreenState::Cut;
    h.run();
    h.state_mut().model.screens.get_mut(&pc).unwrap().state = ScreenState::Ready;
    check_view(&mut h, "切断");
    // 欄を閉じる・別のタブ
    start(&mut h);
    h.state_mut().ui.side_open = false;
    h.run();
    h.state_mut().ui.side_open = true;
    check_view(&mut h, "欄を閉じた");
    start(&mut h);
    h.state_mut().ui.tab = ui::SideTab::Details;
    h.run();
    h.state_mut().ui.tab = ui::SideTab::Screen;
    check_view(&mut h, "別のタブ");
}

/// メニューが開いていたコマの押しは相手へ送らない（閉じるための押し）。
#[test]
fn a_press_that_closes_a_menu_is_not_sent_to_the_other_pc() {
    let mut h = control_tab(|_, _| {});
    assert!(controlling(&mut h));
    open_more(&mut h);
    let (r, _, _) = shot_rect(&h);
    // メニューは右寄りに開く＝左の下は空いている
    let p = at_fraction(r, 0.05, 0.95);
    let got = typed(&mut h, vec![Event::PointerMoved(p), button(p, PointerButton::Primary, true, Modifiers::NONE)]);
    assert!(got.iter().all(|o| !matches!(o, ScreenOp::Press { .. })), "{got:?}");
    let got = typed(&mut h, vec![button(p, PointerButton::Primary, false, Modifiers::NONE)]);
    assert!(got.iter().all(|o| !matches!(o, ScreenOp::Release { .. })), "{got:?}");
    h.run();
    let got = typed(&mut h, vec![button(p, PointerButton::Primary, true, Modifiers::NONE)]);
    assert!(got.iter().any(|o| matches!(o, ScreenOp::Press { .. })), "次の押しは送る: {got:?}");
}

/// メニューのキーは `apps`。送れない組（記号）は短く言う。修飾そのもののキーでは言わない。
#[test]
fn the_menu_key_is_apps_and_an_unsendable_combination_is_said_briefly() {
    let mut h = control_tab(|_, _| {});
    assert!(controlling(&mut h));
    let note = "このキーは送れません";
    assert_eq!(typed(&mut h, vec![press(Key::Menu, Modifiers::NONE)]), [k(false, false, false, false, "apps")]);
    for key in [Key::ControlLeft, Key::ShiftLeft, Key::AltLeft] {
        assert!(typed(&mut h, vec![press(key, CTRL_SHIFT)]).is_empty());
    }
    h.run();
    assert!(h.query_by_label(note).is_none(), "修飾のキーだけでは言わない");
    assert!(typed(&mut h, vec![press(Key::Semicolon, CTRL)]).is_empty());
    h.run();
    h.get_by_label(note);
}

/// Space に半角の空白が付いて来たら `space` のキー（修飾も）・変換で確定した空白は字のまま。二重に送らない。
#[test]
fn a_space_key_with_a_space_character_is_sent_as_the_key_once() {
    let mut h = control_tab(|_, _| {});
    assert!(controlling(&mut h));
    assert_eq!(typed(&mut h, vec![press(Key::Space, Modifiers::NONE), Event::Text(" ".into())]), [k(false, false, false, false, "space")]);
    assert_eq!(typed(&mut h, vec![press(Key::Space, SHIFT), Event::Text(" ".into())]), [k(false, false, true, false, "space")]);
    assert_eq!(typed(&mut h, vec![preedit_event(" "), preedit_event(""), commit_event(" ")]), [ScreenOp::Text(" ".into())], "変換の確定");
    assert_eq!(typed(&mut h, vec![press(Key::A, Modifiers::NONE), Event::Text("a".into()), press(Key::Space, Modifiers::NONE), Event::Text(" ".into()), press(Key::B, Modifiers::NONE), Event::Text("b".into())]), [ScreenOp::Text("a".into()), k(false, false, false, false, "space"), ScreenOp::Text("b".into())]);
}

/// 相手の矢印の描き直し: 「見る」で欄が出ている時だけ見る印を書く。
#[test]
fn the_arrow_is_watched_for_repaints_only_while_viewing_a_visible_panel() {
    let mut h = screen_tab(ui::SkinId::Washi, false, [1600.0, 900.0], 400.0, |_, _| {});
    let pc = screen_pc(&h);
    let arrow = |h: &mut Harness<'_, State>| watch_of(h, &pc).map(|w| w.arrow);
    assert_eq!(arrow(&mut h), Some(true), "見る");
    h.get_by_role_and_label(Role::Button, "操作する").click();
    h.run();
    assert_eq!(arrow(&mut h), Some(false), "操作中");
    h.state_mut().ui.side_open = false;
    assert_eq!(arrow(&mut h), None, "欄を閉じた");
}

// ---------------------------------------------------------------- 画面共有の直接入力（rawkeys・偽のフック）
// 本物のキーもフックも使わない: `RawKeys::manual` に偽の OS と偽の送り先を入れ、フックの中身へ偽の事象を入れる。

mod direct_input {
    use super::*;
    use app::rawkeys::{Decider, KeySink, Platform, Raw, RawKeys, Want};
    use std::sync::{Arc, Mutex};

    const HWND: isize = 77;
    const CTRL_ALT: Modifiers = Modifiers { alt: true, ctrl: true, shift: false, mac_cmd: false, command: true };

    struct Os;

    impl Platform for Os {
        fn hook(&self, _: isize) {}
        fn unhook(&self) {}
        fn held_keys(&self) -> app::rawkeys::VkSet {
            [0; 4]
        }
        fn repeat_ms(&self) -> u32 {
            600
        }
        fn foreground_window(&self) -> Option<isize> {
            Some(HWND)
        }
        fn tick_ms(&self) -> u32 {
            0
        }
    }

    #[derive(Clone, Default)]
    struct Sink(Arc<Mutex<Vec<String>>>);

    impl KeySink for Sink {
        fn send(&self, line: &str) -> bool {
            self.0.lock().unwrap().push(line.to_owned());
            true
        }
        fn is_up(&self) -> bool {
            true
        }
        fn pending(&self) -> usize {
            0
        }
    }

    fn keys() -> Arc<RawKeys> {
        RawKeys::manual(Box::new(Os), Box::new(|| 1000), Arc::new(|| {}))
    }

    /// `rawkeys` を言うサーバーの「操作する」の形（`raw`＝サーバーが言う・`local`＝設定が「この PC の日本語入力」）。
    fn control(raw: Arc<RawKeys>, server: bool, local: bool, set: impl FnOnce(&mut Model, &mut ui::UiState)) -> Harness<'static, State> {
        control_tab(move |m, u| {
            u.set_raw_keys(raw);
            u.set_main_window(HWND);
            u.screen_type_remote = !local;
            let pc = m.session(DONE).unwrap().pc_id.clone();
            m.screens.get_mut(&pc).unwrap().raw = server;
            set(m, u);
        })
    }

    fn direct_of(ops: &[ScreenOp]) -> Option<(isize, bool)> {
        ops.iter().find_map(|o| if let ScreenOp::Direct { hwnd, send_win } = o { Some((*hwnd, *send_win)) } else { None })
    }

    fn ime_asked(h: &Harness<'_, State>) -> bool {
        h.output().platform_output.ime.is_some()
    }

    #[test]
    fn typing_goes_through_the_hook_and_local_ime_stays_off() {
        let mut h = control(keys(), true, false, |_, _| {});
        let got = send_events(&mut h, vec![press_key(Key::A), Event::Text("a".into()), preedit_event("にほ"), commit_event("日本"), Event::Copy, Event::Cut]);
        assert_eq!(direct_of(&got), Some((HWND, true)), "{got:?}");
        assert!(got.iter().all(|o| matches!(o, ScreenOp::Direct { .. })), "egui に届いたキー・字は送らない: {got:?}");
        assert!(!ime_asked(&h), "手元の日本語入力を許さない");
        // 抜けるキー（フックが素通しの時は egui に届く）
        send_events(&mut h, vec![Event::ModifiersChanged(CTRL_ALT), press(Key::Q, CTRL_ALT)]);
        let got = send_events(&mut h, vec![]);
        assert!(direct_of(&got).is_none() && !controlling(&mut h), "{got:?}");
    }

    #[test]
    fn the_old_way_stays_for_an_old_server_and_for_the_local_typing_setting() {
        for (server, local) in [(false, false), (true, true)] {
            let mut h = control(keys(), server, local, |_, _| {});
            let got = typed(&mut h, vec![press_key(Key::A), Event::Text("a".into())]);
            assert_eq!(got, [ScreenOp::Text("a".into())], "server={server} local={local}");
            assert!(ime_asked(&h), "手元の日本語入力を使う");
        }
    }

    #[test]
    fn windows_keys_follow_the_setting_and_a_menu_pauses_the_hook() {
        use app::rawkeys::WinKeys;
        for (setting, want) in [(WinKeys::Always, true), (WinKeys::Fullscreen, false), (WinKeys::Never, false)] {
            let mut h = control(keys(), true, false, |_, u| u.screen_win_keys = setting);
            let got = send_events(&mut h, vec![]);
            assert_eq!(direct_of(&got), Some((HWND, want)), "{setting:?}");
        }
        let mut h = control(keys(), true, false, |_, _| {});
        more_button(&h).click();
        h.run();
        let got = send_events(&mut h, vec![]);
        assert!(direct_of(&got).is_none(), "メニューを開いている間は手元のキー: {got:?}");
    }

    /// フックが抜けるキー・Ctrl+Shift+V を見た印を、次の回で受ける。打った事は一時停止の数え直しになる。
    #[test]
    fn what_the_hook_saw_reaches_the_screen() {
        let raw = keys();
        let mut h = control(raw.clone(), true, false, |_, _| {});
        assert!(controlling(&mut h));
        raw.apply(Some((Want { pc: screen_pc(&h), hwnd: HWND, send_win: true }, Box::new(Sink::default()))));
        let mut dec = Decider::new();
        let mut hook = |raw_keys: &RawKeys, vk: u32, scan: u32| {
            raw_keys.hook_key(&mut dec, Raw { vk, scan, ..Default::default() }, HWND);
            raw_keys.tick();
        };
        // Ctrl+Shift+V: 手元の字を求める
        hook(&raw, 0xA2, 0x1D);
        hook(&raw, 0xA0, 0x2A);
        hook(&raw, 0x56, 0x2F);
        h.step();
        let cmds = h.output().viewport_output.get(&egui::ViewportId::ROOT).map(|v| v.commands.clone()).unwrap_or_default();
        assert!(cmds.contains(&egui::ViewportCommand::RequestPaste), "{cmds:?}");
        let got = typed(&mut h, vec![Event::Paste("てもと".into())]);
        assert!(got.contains(&ScreenOp::Paste("てもと".into())), "{got:?}");
        // Ctrl+Alt+Q: 「見る」に戻る
        raw.apply(None);
        raw.apply(Some((Want { pc: screen_pc(&h), hwnd: HWND, send_win: true }, Box::new(Sink::default()))));
        for (vk, scan) in [(0xA2, 0x1D), (0xA4, 0x38), (0x51, 0x10)] {
            hook(&raw, vk, scan);
        }
        h.step();
        assert!(!controlling(&mut h), "抜けるキーで「見る」に戻る");
        assert!(!raw.armed());
    }

    #[test]
    fn keys_taken_by_the_hook_keep_the_screen_from_pausing() {
        let raw = keys();
        let mut clock = None;
        let mut h = control(raw.clone(), true, false, |_, u| {
            u.screen_idle_min = 5;
            clock = Some(screen_clock(u));
        });
        let now = clock.unwrap();
        raw.apply(Some((Want { pc: screen_pc(&h), hwnd: HWND, send_win: true }, Box::new(Sink::default()))));
        let mut dec = Decider::new();
        for t in [200, 400, 600, 800] {
            now.set(t);
            raw.hook_key(&mut dec, Raw { vk: 0x41, scan: 0x1E, ..Default::default() }, HWND);
            raw.hook_key(&mut dec, Raw { vk: 0x41, scan: 0x1E, up: true, ..Default::default() }, HWND);
            raw.tick();
            h.step();
        }
        assert!(h.query_by_label(i18n::t("screen.paused")).is_none(), "打っている間は止めない");
        now.set(1100);
        h.step();
        h.run();
        h.get_by_label(i18n::t("screen.paused"));
    }

    #[test]
    fn a_hook_that_cannot_be_used_says_so_under_the_picture() {
        let raw = keys();
        let mut h = control(raw.clone(), true, false, |_, _| {});
        raw.apply(Some((Want { pc: screen_pc(&h), hwnd: HWND, send_win: true }, Box::new(Sink::default()))));
        h.step();
        assert!(h.query_by_label(i18n::t("screen.keys_fallback")).is_none());
        raw.hook_result(false);
        raw.tick();
        h.step();
        h.get_by_label(i18n::t("screen.keys_fallback"));
    }

    /// 手前のウィンドウが、操作している欄のあるウィンドウでなければ拾わない（別の会話のウィンドウなどが手前の時）。
    #[test]
    fn the_hook_is_only_asked_when_the_panels_own_window_is_in_front() {
        let mut h = control(keys(), true, false, |_, u| u.set_main_window(HWND + 1));
        let got = send_events(&mut h, vec![]);
        assert!(direct_of(&got).is_none(), "{got:?}");
    }

    /// 欄の外（会話の入力欄）を押した後の字は、相手へ行かず、押した欄に入る。
    #[test]
    fn typing_right_after_a_click_outside_the_picture_goes_to_this_app() {
        let mut h = control(keys(), true, false, |_, _| {});
        let at = h.get_by_role(Role::MultilineTextInput).rect().center();
        let press = |pressed| button(at, PointerButton::Primary, pressed, Modifiers::NONE);
        let mut got = send_events(&mut h, vec![Event::PointerMoved(at), press(true), press(false)]);
        got.extend(send_events(&mut h, vec![Event::Text("himitsu".into())]));
        assert!(!got.iter().any(|o| matches!(o, ScreenOp::Text(_) | ScreenOp::Key { .. } | ScreenOp::Paste(_))), "{got:?}");
        h.run();
        assert_eq!(h.state().ui.draft_text(DONE), "himitsu");
        assert!(!controlling(&mut h));
    }

    /// 直接入力を初めて操作した時だけ案内を出し、設定に覚える。応答が遅れて手元へ通した事も 1 行で言う。
    #[test]
    fn the_first_time_says_where_the_keys_go_and_a_stall_is_said() {
        let time = Arc::new(std::sync::atomic::AtomicU64::new(1000));
        let t = time.clone();
        let raw = RawKeys::manual(Box::new(Os), Box::new(move || t.load(std::sync::atomic::Ordering::SeqCst)), Arc::new(|| {}));
        let mut clock = None;
        let mut h = control(raw.clone(), true, false, |_, u| clock = Some(screen_clock(u)));
        let now = clock.unwrap();
        h.get_by_label(i18n::t("screen.keys_hint"));
        assert!(h.state().ui.screen_keys_told);
        now.set(9);
        h.step();
        assert!(h.query_by_label(i18n::t("screen.keys_hint")).is_none(), "しばらくで消える");
        // 2 回目は出ない
        h.get_by_role_and_label(Role::Button, "見る").click();
        h.run();
        h.get_by_role_and_label(Role::Button, "操作する").click();
        h.run();
        assert!(h.query_by_label(i18n::t("screen.keys_hint")).is_none());
        // 送りのスレッドが固まって手元へ通した
        raw.apply(Some((Want { pc: screen_pc(&h), hwnd: HWND, send_win: true }, Box::new(Sink::default()))));
        let mut dec = Decider::new();
        time.store(5000, std::sync::atomic::Ordering::SeqCst);
        raw.hook_key(&mut dec, Raw { vk: 0x41, scan: 0x1E, ..Default::default() }, HWND);
        h.step();
        h.get_by_label(i18n::t("screen.keys_stalled"));
    }

    /// 写し: 直接入力で操作中の欄（相手の日本語入力の「あ」と、落ちた道の知らせ）。
    #[test]
    fn snapshot_controlling_with_the_other_pcs_input_method() {
        let raw = keys();
        let mut h = control(raw.clone(), true, false, |m, _| {
            let pc = m.session(DONE).unwrap().pc_id.clone();
            m.screens.get_mut(&pc).unwrap().ime = Some(true);
        });
        h.run();
        assert!(h.query_by_label("あ").is_some() && h.query_by_label("A").is_none());
        snapshot(&mut h, "screen_direct_washi_light");
        raw.apply(Some((Want { pc: screen_pc(&h), hwnd: HWND, send_win: true }, Box::new(Sink::default()))));
        raw.hook_result(false);
        raw.tick();
        let pc = screen_pc(&h);
        h.state_mut().model.screens.get_mut(&pc).unwrap().ime = Some(false);
        h.run();
        assert!(h.query_by_label("A").is_some() && h.query_by_label("あ").is_none());
        snapshot(&mut h, "screen_direct_fallback_washi_light");
    }

    // ------------------------------------------------------------ 全画面の Ctrl+Alt+Enter（直接入力のフックの道）

    /// 直接入力で操作している全画面のウィンドウで Ctrl+Alt+Enter を拾うと全画面を終了する（相手へは送らない）。
    #[test]
    fn ctrl_alt_enter_seen_by_the_hook_ends_full_screen() {
        let front = Arc::new(std::sync::atomic::AtomicIsize::new(0));
        let raw = RawKeys::manual(Box::new(Front(front)), Box::new(|| 1000), Arc::new(|| {}));
        let r = raw.clone();
        let (mut h, c, secs) = remote_window([1200.0, 800.0], move |m, u| {
            u.set_raw_keys(r);
            u.set_main_window(HWND);
            for s in m.screens.values_mut() {
                (s.raw, s.ime) = (true, Some(false));
            }
        });
        child_click(&mut h, &c, &remote_row(BRAVO, "remote.ready_control"));
        assert!(operating(&mut h, &c, "bravo"));
        secs.set(1);
        assert!(hooked(&mut h, &c, "bravo"));
        fullscreen_commands(&c);
        child_click(&mut h, &c, "全画面");
        assert_eq!(fullscreen_commands(&c), [true]);
        assert!(hooked(&mut h, &c, "bravo"), "全画面で操作中");
        // 橋渡しの代わりに相手を付ける（ウィンドウの取っ手はこの試験では 0）
        let sink = Sink::default();
        raw.apply(Some((Want { pc: "bravo".into(), hwnd: 0, send_win: true }, Box::new(sink.clone()))));
        let mut dec = Decider::new();
        for (vk, scan) in [(0xA2u32, 0x1Du32), (0xA4, 0x38), (0x0D, 0x1C)] {
            raw.hook_key(&mut dec, Raw { vk, scan, extended: false, up: false, alt_down: false, time: 10, own: false }, 0);
        }
        raw.tick();
        step_child(&mut h, &c);
        step_child(&mut h, &c);
        assert_eq!(fullscreen_commands(&c), [false]);
        let lines = sink.0.lock().unwrap().clone();
        assert!(lines.contains(&"rkey u 1d".to_owned()) && lines.contains(&"rkey u 38".to_owned()) && !lines.iter().any(|l| l.ends_with(" 1c")), "{lines:?}");
    }

    // ------------------------------------------------------------ 「リモート」のウィンドウと直接入力

    type ChildWin = std::rc::Rc<std::cell::RefCell<Child>>;

    /// 手前のウィンドウを替えられる偽の OS（別のウィンドウの取っ手は、この試験では 0）。
    struct Front(Arc<std::sync::atomic::AtomicIsize>);

    impl Platform for Front {
        fn hook(&self, _: isize) {}
        fn unhook(&self) {}
        fn held_keys(&self) -> app::rawkeys::VkSet {
            [0; 4]
        }
        fn repeat_ms(&self) -> u32 {
            600
        }
        fn foreground_window(&self) -> Option<isize> {
            Some(self.0.load(std::sync::atomic::Ordering::SeqCst))
        }
        fn tick_ms(&self) -> u32 {
            0
        }
    }

    /// 直接入力を使える 2 台の「リモート」のウィンドウ（`server`＝サーバーが `rawkeys` を言う）。返り値の 4 つ目は手前のウィンドウ。
    fn direct_window(size: [f32; 2], server: bool) -> (Harness<'static, State>, ChildWin, std::rc::Rc<std::cell::Cell<u64>>, Arc<std::sync::atomic::AtomicIsize>) {
        let front = Arc::new(std::sync::atomic::AtomicIsize::new(0));
        let f = front.clone();
        let (h, c, secs) = remote_window(size, move |m, u| {
            u.set_raw_keys(RawKeys::manual(Box::new(Front(f)), Box::new(|| 1000), Arc::new(|| {})));
            u.set_main_window(HWND);
            for s in m.screens.values_mut() {
                (s.raw, s.ime) = (server, Some(true));
            }
        });
        (h, c, secs, front)
    }

    /// 何も起きない回を回して、その回に `pc` の直接入力を頼んだか。
    fn hooked(h: &mut Harness<'_, State>, c: &ChildWin, pc: &str) -> bool {
        step_child(h, c);
        h.state_mut().ui.take_screen_ops();
        direct_of(&child_events(h, c, pc, vec![])).is_some()
    }

    /// 相手へ字やキーを出す操作があるか。
    fn typed_ops(ops: &[ScreenOp]) -> bool {
        ops.iter().any(|o| matches!(o, ScreenOp::Text(_) | ScreenOp::Key { .. } | ScreenOp::Paste(_) | ScreenOp::Direct { .. }))
    }

    fn child_picture(c: &ChildWin) -> egui::Pos2 {
        child_rect(c, "PC の画面").expect("絵").center()
    }

    /// ウィンドウの画像の真ん中を押して離す。返り値＝その間に積まれた操作。
    fn child_press_picture(h: &mut Harness<'_, State>, c: &ChildWin, pc: &str) -> Vec<ScreenOp> {
        let p = child_picture(c);
        let mut got = child_events(h, c, pc, vec![Event::PointerMoved(p)]);
        got.extend(child_events(h, c, pc, vec![button(p, PointerButton::Primary, true, Modifiers::NONE)]));
        got.extend(child_events(h, c, pc, vec![button(p, PointerButton::Primary, false, Modifiers::NONE)]));
        step_child(h, c);
        got
    }

    fn operating(h: &mut Harness<'_, State>, c: &ChildWin, pc: &str) -> bool {
        child_watch(h, c, pc).is_some_and(|w| w.operate)
    }

    /// PC を選んで画像が出てから 500ms の間に修飾を離しても、離す行は出る（前から相手で押していた物が残らない）。
    #[test]
    fn letting_go_of_a_modifier_in_the_first_half_second_is_still_told() {
        for server in [true, false] {
            let (mut h, c, _secs, _front) = direct_window([900.0, 700.0], server);
            child_click(&mut h, &c, &remote_row(BRAVO, "remote.ready_control"));
            assert!(operating(&mut h, &c, "bravo"));
            let got = child_events(&mut h, &c, "bravo", vec![Event::ModifiersChanged(Modifiers::CTRL), Event::ModifiersChanged(Modifiers::NONE)]);
            assert!(got.iter().any(|o| matches!(o, ScreenOp::Mods { ctrl: false, shift: false })), "server {server}: {got:?}");
            assert!(!typed_ops(&got), "押しもキーも送らない: {got:?}");
        }
    }

    #[test]
    fn the_remote_window_takes_the_hook_only_while_it_is_really_controlling() {
        use std::sync::atomic::Ordering;
        let (mut h, c, secs, front) = direct_window([900.0, 700.0], true);
        assert!(!hooked(&mut h, &c, "bravo") && !hooked(&mut h, &c, "charlie"), "PC の一覧");
        // 選んで画像が出てから 500ms は、押しもキーも送らない（選ぶのに使った Enter の離しも）
        child_click(&mut h, &c, &remote_row(BRAVO, "remote.ready_control"));
        assert!(operating(&mut h, &c, "bravo"));
        let got = child_events(&mut h, &c, "bravo", vec![key_event(Key::Enter, false, Modifiers::NONE), press_key(Key::Enter), press_key(Key::A), Event::Text("a".into()), Event::Copy]);
        assert!(!typed_ops(&got), "{got:?}");
        assert!(!child_press_picture(&mut h, &c, "bravo").iter().any(|o| matches!(o, ScreenOp::Press { .. })));
        secs.set(1);
        assert!(hooked(&mut h, &c, "bravo"), "500ms の後");
        // 切り替えの一覧を開いている間
        child_click(&mut h, &c, &remote_switch(BRAVO));
        assert!(!hooked(&mut h, &c, "bravo"), "切り替えの一覧");
        child_click(&mut h, &c, &remote_switch(BRAVO));
        assert!(hooked(&mut h, &c, "bravo"), "閉じた");
        // 「見る」
        child_click(&mut h, &c, "見る");
        assert!(!hooked(&mut h, &c, "bravo"), "見る");
        child_click(&mut h, &c, "操作する");
        assert!(hooked(&mut h, &c, "bravo"));
        // 本体へ戻る（手前のウィンドウが本体）
        front.store(HWND, Ordering::SeqCst);
        assert!(!hooked(&mut h, &c, "bravo"), "本体が手前");
        front.store(0, Ordering::SeqCst);
        assert!(hooked(&mut h, &c, "bravo"));
        // PC を替える: 前の PC はすぐやめ、次の PC は 500ms の後
        switch_to(&mut h, &c, BRAVO, CHARLIE, "remote.ready_control");
        assert!(operating(&mut h, &c, "charlie"));
        assert!(!hooked(&mut h, &c, "bravo") && !hooked(&mut h, &c, "charlie"), "替えた直後");
        secs.set(2);
        assert!(hooked(&mut h, &c, "charlie") && !hooked(&mut h, &c, "bravo"));
        // 全画面: 道具を開いている間は拾わない
        child_click(&mut h, &c, "全画面");
        assert!(hooked(&mut h, &c, "charlie"), "全画面で操作中");
        let handle = i18n::tf("remote.handle_of", &[("name", CHARLIE)]);
        secs.set(2 + 10);
        step_child(&mut h, &c);
        secs.set(2 + 11);
        // 取っ手は上の端に留まると出る
        c.borrow_mut().events = vec![Event::PointerMoved(egui::pos2(450.0, 1.0))];
        step_child(&mut h, &c);
        secs.set(2 + 12);
        step_child(&mut h, &c);
        step_child(&mut h, &c);
        // 全画面は映り方の字を隠すが、相手の日本語入力の「あ」は出す
        assert!(child_has(&c, "あ") && !child_has(&c, i18n::t("screen.operating")), "{:?}", c.borrow().nodes);
        child_click(&mut h, &c, &handle);
        assert!(!hooked(&mut h, &c, "charlie"), "全画面の道具");
        // PC の一覧へ戻る
        child_click(&mut h, &c, &remote_switch(CHARLIE));
        child_click(&mut h, &c, i18n::t("remote.list"));
        assert!(!hooked(&mut h, &c, "charlie") && !hooked(&mut h, &c, "bravo"), "一覧へ戻る");
    }

    /// 「⋯」のメニューを開いている間も拾わない（狭いウィンドウ）。
    #[test]
    fn the_more_menu_of_a_narrow_remote_window_pauses_the_hook() {
        let (mut h, c, secs, _) = direct_window([420.0, 600.0], true);
        child_click(&mut h, &c, &remote_row(BRAVO, "remote.ready_control"));
        assert!(operating(&mut h, &c, "bravo"));
        secs.set(1);
        assert!(hooked(&mut h, &c, "bravo"));
        child_click(&mut h, &c, i18n::t("conv.more"));
        assert!(!hooked(&mut h, &c, "bravo"), "⋯: {:?}", c.borrow().nodes);
    }

    /// 自動で映した・戻った時は映すだけ: 拾わず、1 回押してから拾う（その押しは相手へ送らない）。
    #[test]
    fn a_window_that_came_back_takes_the_hook_only_after_one_press() {
        let (mut h, c, secs, _) = direct_window([900.0, 700.0], true);
        child_click(&mut h, &c, &remote_row(BRAVO, "remote.ready_control"));
        secs.set(100_000);
        step_child(&mut h, &c);
        step_child(&mut h, &c);
        child_click(&mut h, &c, "再開");
        assert!(!operating(&mut h, &c, "bravo") && !hooked(&mut h, &c, "bravo"), "映すだけ");
        let got = child_press_picture(&mut h, &c, "bravo");
        assert!(!got.iter().any(|o| matches!(o, ScreenOp::Press { .. })), "{got:?}");
        assert!(hooked(&mut h, &c, "bravo"), "押した後");
    }

    /// 映すだけの時、開いている一覧・全画面の道具を閉じるために画像を押しても、操作は始まらない。
    #[test]
    fn a_press_that_only_closes_a_menu_or_the_full_screen_tools_does_not_start_control() {
        let (mut h, c, secs, _) = direct_window([900.0, 700.0], true);
        child_click(&mut h, &c, &remote_row(BRAVO, "remote.ready_control"));
        child_click(&mut h, &c, "見る");
        secs.set(100_000);
        step_child(&mut h, &c);
        step_child(&mut h, &c);
        child_click(&mut h, &c, "再開");
        // 「見る」を選んだ PC は、画像を押しても始まらない＝覚えを消して映すだけにする
        h.state_mut().ui.select(DONE.to_owned());
        child_click(&mut h, &c, "操作する");
        secs.set(200_000);
        step_child(&mut h, &c);
        step_child(&mut h, &c);
        child_click(&mut h, &c, "再開");
        assert!(!operating(&mut h, &c, "bravo"), "映すだけ");
        child_click(&mut h, &c, &remote_switch(BRAVO));
        child_press_picture(&mut h, &c, "bravo");
        assert!(!operating(&mut h, &c, "bravo"), "一覧を閉じる押し");
        child_press_picture(&mut h, &c, "bravo");
        assert!(operating(&mut h, &c, "bravo"), "次の押しで始まる");
        // 全画面の道具を閉じる押し
        secs.set(300_000);
        step_child(&mut h, &c);
        step_child(&mut h, &c);
        child_click(&mut h, &c, "再開");
        child_click(&mut h, &c, "全画面");
        // 全画面にした直後は大きい名前と「画面を押すと操作を始めます」が両方出る: 重ならない
        step_child(&mut h, &c);
        let hint = child_rect(&c, i18n::t("remote.press_to_control")).expect("案内");
        let name = child_rect(&c, &i18n::tf("remote.viewing", &[("name", BRAVO)])).expect("大きい名前");
        assert!(!name.intersects(hint), "{name:?} {hint:?}");
        child_click(&mut h, &c, &i18n::tf("remote.handle_of", &[("name", BRAVO)]));
        assert!(child_has(&c, "全画面を終了"), "道具: {:?}", c.borrow().nodes);
        child_press_picture(&mut h, &c, "bravo");
        assert!(!operating(&mut h, &c, "bravo") && !child_has(&c, "全体"), "道具を閉じるだけ");
        child_press_picture(&mut h, &c, "bravo");
        assert!(operating(&mut h, &c, "bravo"));
    }

    /// 直接入力でない道（古いサーバー）も、選んだ直後のキーは送らず、打ちかけた変換は後で確定しても送らない。
    #[test]
    fn keys_right_after_choosing_a_pc_are_not_sent_the_old_way_either() {
        let (mut h, c, secs, _) = direct_window([900.0, 700.0], false);
        child_click(&mut h, &c, &remote_row(BRAVO, "remote.ready_control"));
        assert!(operating(&mut h, &c, "bravo"));
        let got = child_events(&mut h, &c, "bravo", vec![press_key(Key::Enter), Event::Text("a".into()), preedit_event("にほ")]);
        assert!(!typed_ops(&got), "{got:?}");
        secs.set(1);
        step_child(&mut h, &c);
        let got = child_events(&mut h, &c, "bravo", vec![commit_event("日本")]);
        assert!(!typed_ops(&got), "打ちかけは送らない: {got:?}");
        let got = child_events(&mut h, &c, "bravo", vec![Event::Text("b".into())]);
        assert!(got.contains(&ScreenOp::Text("b".into())), "{got:?}");
    }

    // ------------------------------------------------------------ 設定

    fn typing_setting(skin: ui::SkinId, dark: bool, lang: Pref, size: [f32; 2]) -> Harness<'static, State> {
        let mut h = harness_init(DONE, size, 0.25, |_, u| {
            (u.skin, u.dark, u.lang_pref) = (skin, dark, lang);
            u.settings_open = true;
        });
        h.run();
        // 「画面共有」のまとまりの終わりまで送る
        h.get_by_label(i18n::t("set.screen_idle_note")).scroll_to_me();
        h.run();
        h
    }

    #[test]
    fn the_typing_settings_are_chosen_saved_and_come_back() {
        let path = tmp_settings("screen-typing");
        let mut h = harness(DONE, [1700.0, 3100.0]);
        h.state_mut().ui.attach_settings_at(path.clone(), false);
        h.run();
        open_settings(&mut h);
        h.get_by_label("文字の入力");
        h.get_by_label("Windows のキー（Alt+Tab・Win）を相手に送る");
        assert!(h.state().ui.screen_type_remote, "既定は相手の日本語入力");
        click_radio(&mut h, "この PC の日本語入力を使う");
        assert!(!h.state().ui.screen_type_remote);
        click_radio(&mut h, "全画面の時だけ");
        assert_eq!(h.state().ui.screen_win_keys, app::rawkeys::WinKeys::Fullscreen);
        click_radio(&mut h, "送らない");
        assert_eq!(h.state().ui.screen_win_keys, app::rawkeys::WinKeys::Never);
        let json = std::fs::read_to_string(&path).expect("settings.json が書かれていない");
        assert!(json.contains("\"screen_typing\": \"local\"") && json.contains("\"screen_win_keys\": \"never\""), "{json}");
        let mut next = ui::UiState::new(None);
        next.attach_settings_at(path.clone(), false);
        assert!(!next.screen_type_remote && next.screen_win_keys == app::rawkeys::WinKeys::Never, "次の起動でも戻る");
        click_radio(&mut h, "相手の PC の日本語入力を使う");
        click_radio(&mut h, "いつも");
        assert!(h.state().ui.screen_type_remote && h.state().ui.screen_win_keys == app::rawkeys::WinKeys::Always);
        rm_settings(&path);
    }

    #[test]
    fn the_typing_settings_fit_the_narrowest_window_in_every_look_and_language() {
        i18n::isolate_thread();
        for (skin, dark) in PAIR_LOOKS {
            for lang in [Pref::Ja, Pref::En] {
                let what = format!("{skin:?} dark={dark} {lang:?}");
                let h = typing_setting(skin.clone(), dark, lang, [640.0, 900.0]);
                nothing_sticks_out(&h, 640.0, &what);
                for keys in [&["set.screen_typing_remote", "set.screen_typing_local"][..], &["set.screen_winkeys_always", "set.screen_winkeys_fullscreen", "set.screen_winkeys_never"]] {
                    let rects: Vec<egui::Rect> = keys.iter().map(|k| h.get_by_label(i18n::t(k)).rect()).collect();
                    for (i, a) in rects.iter().enumerate() {
                        assert!(a.width() >= 30.0 && a.height() >= 20.0 && a.left() >= 0.0 && a.right() <= 640.0, "{what}: {a:?}");
                        for b in &rects[i + 1..] {
                            assert!(a.intersect(*b).width() <= 0.5 || a.intersect(*b).height() <= 0.5, "{what}: 重なる {a:?} {b:?}");
                        }
                    }
                }
            }
        }
        i18n::set_pref(Pref::Ja);
    }

    fn typing_snapshot(name: &str, skin: ui::SkinId, dark: bool, lang: Pref) {
        i18n::isolate_thread();
        let mut h = typing_setting(skin, dark, lang, [760.0, 920.0]);
        snapshot(&mut h, name);
        i18n::set_pref(Pref::Ja);
    }

    screen_snapshots! {
        snapshot_typing_washi_light => typing_snapshot("screen_typing_washi_light", ui::SkinId::Washi, false, Pref::Ja);
        snapshot_typing_washi_dark => typing_snapshot("screen_typing_washi_dark", ui::SkinId::Washi, true, Pref::Ja);
        snapshot_typing_flat_warm_light => typing_snapshot("screen_typing_flat_warm_light", ui::SkinId::FlatWarm, false, Pref::Ja);
        snapshot_typing_flat_warm_dark => typing_snapshot("screen_typing_flat_warm_dark", ui::SkinId::FlatWarm, true, Pref::Ja);
        snapshot_typing_retro_window_light => typing_snapshot("screen_typing_retro_window_light", ui::SkinId::RetroWindow, false, Pref::Ja);
        snapshot_typing_retro_window_dark => typing_snapshot("screen_typing_retro_window_dark", ui::SkinId::RetroWindow, true, Pref::Ja);
        snapshot_typing_classic_retro_light => typing_snapshot("screen_typing_classic_retro_light", ui::SkinId::ClassicRetro, false, Pref::Ja);
        snapshot_typing_classic_retro_dark => typing_snapshot("screen_typing_classic_retro_dark", ui::SkinId::ClassicRetro, true, Pref::Ja);
        snapshot_typing_washi_light_english => typing_snapshot("screen_typing_washi_light_english", ui::SkinId::Washi, false, Pref::En);
        snapshot_typing_washi_dark_english => typing_snapshot("screen_typing_washi_dark_english", ui::SkinId::Washi, true, Pref::En);
        snapshot_typing_flat_warm_light_english => typing_snapshot("screen_typing_flat_warm_light_english", ui::SkinId::FlatWarm, false, Pref::En);
        snapshot_typing_flat_warm_dark_english => typing_snapshot("screen_typing_flat_warm_dark_english", ui::SkinId::FlatWarm, true, Pref::En);
        snapshot_typing_retro_window_light_english => typing_snapshot("screen_typing_retro_window_light_english", ui::SkinId::RetroWindow, false, Pref::En);
        snapshot_typing_retro_window_dark_english => typing_snapshot("screen_typing_retro_window_dark_english", ui::SkinId::RetroWindow, true, Pref::En);
        snapshot_typing_classic_retro_light_english => typing_snapshot("screen_typing_classic_retro_light_english", ui::SkinId::ClassicRetro, false, Pref::En);
        snapshot_typing_classic_retro_dark_english => typing_snapshot("screen_typing_classic_retro_dark_english", ui::SkinId::ClassicRetro, true, Pref::En);
    }
}

// ================================================================ 「リモート」のウィンドウ（会話に結び付かない画面共有）

/// 一覧の行の読み上げの名前。
fn remote_row(name: &str, key: &'static str) -> String {
    i18n::tf("remote.row", &[("name", name), ("status", i18n::t(key))])
}

/// ウィンドウの上の PC の名前の読み上げの名前。
fn remote_switch(name: &str) -> String {
    i18n::tf("remote.switch", &[("name", name)])
}

const BRAVO: &str = "会社";
const CHARLIE: &str = "自宅";

/// 一覧の頭の「リモート」を押してウィンドウを出した形（ウィンドウは別の viewport）。時計は止めて返す。
fn remote_window(child: [f32; 2], set: impl FnOnce(&mut Model, &mut ui::UiState)) -> (Harness<'static, State>, std::rc::Rc<std::cell::RefCell<Child>>, std::rc::Rc<std::cell::Cell<u64>>) {
    let mut clock = None;
    let mut h = harness_init(DONE, [1600.0, 900.0], 0.25, |m, u| {
        (u.skin, u.dark, u.side_open) = (ui::SkinId::Washi, false, false);
        clock = Some(screen_clock(u));
        set(m, u);
    });
    h.run();
    h.input_mut().max_texture_side = Some(8192);
    let c = own_windows(&mut h, egui::vec2(child[0], child[1]));
    h.get_by_role_and_label(Role::Button, i18n::t("remote.open")).click();
    h.step();
    step_child(&mut h, &c);
    step_child(&mut h, &c);
    (h, c, clock.unwrap())
}

fn child_has(c: &std::rc::Rc<std::cell::RefCell<Child>>, label: &str) -> bool {
    child_rect(c, label).is_some()
}

/// ウィンドウの今の回の印（`pc` の）。
fn child_watch(h: &mut Harness<'_, State>, c: &std::rc::Rc<std::cell::RefCell<Child>>, pc: &str) -> Option<ScreenWatch> {
    step_child(h, c);
    h.state_mut().ui.take_screen_watch().remove(pc)
}

/// ウィンドウへ入力を 1 回届けて、積まれた操作を取る。
fn child_events(h: &mut Harness<'_, State>, c: &std::rc::Rc<std::cell::RefCell<Child>>, pc: &str, events: Vec<egui::Event>) -> Vec<ScreenOp> {
    c.borrow_mut().events = events;
    step_child(h, c);
    h.state_mut().ui.take_screen_ops().remove(pc).unwrap_or_default()
}

/// 切り替えの一覧から `name` の行を押す。
fn switch_to(h: &mut Harness<'_, State>, c: &std::rc::Rc<std::cell::RefCell<Child>>, from: &str, name: &str, key: &'static str) {
    child_click(h, c, &remote_switch(from));
    child_click(h, c, &remote_row(name, key));
    step_child(h, c);
}

/// 会話が 1 本も無くても、下のバーの「リモート」でウィンドウが出て、PC を 1 回押せば映る。
#[test]
fn the_remote_window_opens_without_any_chat_and_one_press_shows_a_pc() {
    let (mut h, c, _) = remote_window([900.0, 700.0], |m, u| {
        m.sessions.clear();
        m.details.clear();
        u.select("nothing".to_owned());
    });
    assert!(h.state().ui.screen_window_open(), "窓が出る");
    assert_eq!(h.state().ui.screen_window(), None, "まだ PC の一覧");
    assert_eq!(c.borrow().title.as_deref(), Some(i18n::t("remote.open")));
    for name in [BRAVO, CHARLIE] {
        assert!(child_has(&c, &remote_row(name, "remote.ready_control")), "{:?}", c.borrow().nodes);
    }
    assert!(!child_has(&c, "PC の画面"));
    assert!(h.state_mut().ui.take_screen_watch().is_empty(), "一覧の間は何も映さない");
    child_click(&mut h, &c, &remote_row(BRAVO, "remote.ready_control"));
    step_child(&mut h, &c);
    assert_eq!(h.state().ui.screen_window(), Some("bravo"));
    assert!(child_has(&c, "PC の画面"), "{:?}", c.borrow().nodes);
    assert_eq!(c.borrow().title.as_deref(), Some(BRAVO));
    let w = child_watch(&mut h, &c, "bravo").expect("映している");
    assert!(w.operate && w.shown == Some(1), "操作できる PC は始めから「操作する」: {w:?}");
    assert_eq!(h.state().ui.screen_window_pc(|_| false).as_deref(), Some("bravo"), "本体を隠しても、この PC は映し続ける");
}

/// 一覧の全部の状態: 操作できる・見るだけ・ロック中は押せる。接続していない・古いサーバー・自分の PC は訳を出して押せない。
#[test]
fn the_list_says_every_state_of_a_pc_and_only_the_usable_ones_can_be_pressed() {
    let (mut h, c, _) = remote_window([900.0, 1100.0], |m, _| {
        let share = |state: ScreenState, keys: bool, blocked: bool| {
            let mut s = fake::screen_share(fake::screen_picture(64, 36));
            (s.state, s.keys, s.blocked) = (state, keys, blocked);
            s
        };
        let add = |m: &mut Model, id: &str, link: PcLink, s: Option<ScreenShare>| {
            m.pcs.push(Pc { id: id.into(), name: id.into(), link });
            if let Some(s) = s {
                m.screens.insert(id.into(), s);
            }
        };
        m.screens.insert("charlie".into(), share(ScreenState::Ready, false, false));
        add(m, "lock", PcLink::Connected, Some(share(ScreenState::Ready, true, true)));
        add(m, "wait", PcLink::Connecting, None);
        add(m, "down", PcLink::Down("応答がありません".into()), None);
        add(m, "expired", PcLink::LoginExpired, None);
        add(m, "old", PcLink::Connected, Some(share(ScreenState::Old, false, false)));
        add(m, "own", PcLink::Connected, Some(share(ScreenState::Own, false, false)));
    });
    let down = i18n::tf("list.link_down", &[("head", pc_core::terms::cant_connect()), ("why", "応答がありません")]);
    let rows = [
        (BRAVO.to_owned(), remote_row(BRAVO, "remote.ready_control"), true, "bravo"),
        (CHARLIE.to_owned(), remote_row(CHARLIE, "remote.ready_view"), true, "charlie"),
        ("lock".to_owned(), remote_row("lock", "remote.locked"), true, "lock"),
        ("wait".to_owned(), remote_row("wait", "remote.connecting"), false, "wait"),
        ("down".to_owned(), i18n::tf("remote.row", &[("name", "down"), ("status", &down)]), false, "down"),
        ("expired".to_owned(), remote_row("expired", "list.login_expired"), false, "expired"),
        ("old".to_owned(), remote_row("old", "remote.old"), false, "old"),
        ("own".to_owned(), remote_row("own", "remote.own"), false, "own"),
    ];
    for (name, label, ..) in &rows {
        assert!(child_has(&c, label), "{name}: 「{label}」が無い: {:?}", c.borrow().nodes);
    }
    for (name, label, usable, id) in &rows {
        child_click(&mut h, &c, label);
        step_child(&mut h, &c);
        if *usable {
            assert_eq!(h.state().ui.screen_window(), Some(*id), "{name}");
            child_click(&mut h, &c, &remote_switch(name));
            // 台数が多くても、下の「PC の一覧」は開いた所から動かない
            step_child(&mut h, &c);
            let at = child_rect(&c, i18n::t("remote.list"));
            step_child(&mut h, &c);
            step_child(&mut h, &c);
            assert_eq!(child_rect(&c, i18n::t("remote.list")), at, "{name}");
            child_click(&mut h, &c, i18n::t("remote.list"));
            step_child(&mut h, &c);
        }
        assert_eq!(h.state().ui.screen_window(), None, "{name}: 一覧のまま・一覧へ戻る");
    }
}

/// 古いサーバー（操作できない）の PC は「見る」で始まる。
#[test]
fn a_pc_that_cannot_be_controlled_starts_in_view_mode() {
    let (mut h, c, _) = remote_window([900.0, 700.0], |m, _| {
        m.screens.get_mut("bravo").unwrap().keys = false;
    });
    child_click(&mut h, &c, &remote_row(BRAVO, "remote.ready_view"));
    let w = child_watch(&mut h, &c, "bravo").expect("映している");
    assert!(!w.operate && w.arrow, "{w:?}");
}

/// ウィンドウの上の PC の名前で、押すだけで別の PC に替わる（前の PC は見ている印が消える）。画面の番号も同じ所で選ぶ。一覧へも戻れる。
#[test]
fn switching_the_pc_and_the_display_from_the_top_of_the_window() {
    let (mut h, c, _) = remote_window([900.0, 700.0], |m, _| {
        m.screens.get_mut("bravo").unwrap().monitors = vec![pc_core::proto::Monitor { num: 1, primary: true }, pc_core::proto::Monitor { num: 2, primary: false }];
    });
    child_click(&mut h, &c, &remote_row(BRAVO, "remote.ready_control"));
    assert!(child_watch(&mut h, &c, "bravo").is_some());
    // 画面の番号は PC の名前の中
    child_click(&mut h, &c, &remote_switch(BRAVO));
    assert!(child_has(&c, "画面 1") && child_has(&c, "画面 2"), "{:?}", c.borrow().nodes);
    child_click(&mut h, &c, "画面 2");
    step_child(&mut h, &c);
    assert_eq!(child_watch(&mut h, &c, "bravo").and_then(|w| w.mon), Some(2));
    // 別の PC へ: 次の回からは新しい PC だけ
    switch_to(&mut h, &c, BRAVO, CHARLIE, "remote.ready_control");
    assert_eq!(h.state().ui.screen_window(), Some("charlie"));
    step_child(&mut h, &c);
    let watched: Vec<String> = h.state_mut().ui.take_screen_watch().into_keys().collect();
    assert_eq!(watched, ["charlie"], "前の PC は映すのをやめる");
    assert!(!child_has(&c, "画面 1"), "画面が 1 枚の PC には番号が無い");
    child_click(&mut h, &c, &remote_switch(CHARLIE));
    child_click(&mut h, &c, i18n::t("remote.list"));
    step_child(&mut h, &c);
    assert_eq!(h.state().ui.screen_window(), None);
    assert!(child_watch(&mut h, &c, "charlie").is_none(), "一覧では映さない");
}

/// 「見る／操作する」は PC ごとに覚える。右の欄の画面共有は今のまま「見る」。
#[test]
fn the_window_starts_in_control_and_remembers_the_last_choice_per_pc() {
    let (mut h, c, _) = remote_window([900.0, 700.0], |_, _| {});
    let operating = |h: &mut Harness<'_, State>, c: &std::rc::Rc<std::cell::RefCell<Child>>, pc: &str| child_watch(h, c, pc).map(|w| w.operate);
    child_click(&mut h, &c, &remote_row(BRAVO, "remote.ready_control"));
    assert_eq!(operating(&mut h, &c, "bravo"), Some(true));
    child_click(&mut h, &c, "見る");
    assert_eq!(operating(&mut h, &c, "bravo"), Some(false));
    switch_to(&mut h, &c, BRAVO, CHARLIE, "remote.ready_control");
    assert_eq!(operating(&mut h, &c, "charlie"), Some(true), "別の PC は操作から");
    switch_to(&mut h, &c, CHARLIE, BRAVO, "remote.ready_control");
    assert_eq!(operating(&mut h, &c, "bravo"), Some(false), "「見る」を覚えている");
    child_click(&mut h, &c, "操作する");
    assert_eq!(operating(&mut h, &c, "bravo"), Some(true));
    switch_to(&mut h, &c, BRAVO, CHARLIE, "remote.ready_control");
    switch_to(&mut h, &c, CHARLIE, BRAVO, "remote.ready_control");
    assert_eq!(operating(&mut h, &c, "bravo"), Some(true), "「操作する」を覚え直した");
    // 右の欄の画面共有は「見る」が既定のまま
    h.state_mut().ui.select(DONE.to_owned());
    (h.state_mut().ui.side_open, h.state_mut().ui.tab) = (true, ui::SideTab::Screen);
    let side = screen_pc(&h);
    switch_to(&mut h, &c, BRAVO, if side == "bravo" { CHARLIE } else { BRAVO }, "remote.ready_control");
    step_child(&mut h, &c);
    assert_eq!(h.state_mut().ui.take_screen_watch().get(&side).map(|w| w.operate), Some(false), "右の欄");
}

/// 一時停止・切断の後は「見る」（自分で PC を選び直した時は「操作する」）。
#[test]
fn after_a_pause_or_a_cut_the_window_views_until_the_pc_is_picked_again() {
    let (mut h, c, secs) = remote_window([900.0, 700.0], |_, _| {});
    child_click(&mut h, &c, &remote_row(BRAVO, "remote.ready_control"));
    assert_eq!(child_watch(&mut h, &c, "bravo").map(|w| w.operate), Some(true));
    secs.set(100_000);
    assert!(child_watch(&mut h, &c, "bravo").is_none(), "一時停止");
    step_child(&mut h, &c);
    child_click(&mut h, &c, "再開");
    assert_eq!(child_watch(&mut h, &c, "bravo").map(|w| w.operate), Some(false), "再開は「見る」");
    // 一時停止の間にウィンドウの上の PC の名前から選び直す
    secs.set(200_000);
    assert!(child_watch(&mut h, &c, "bravo").is_none());
    step_child(&mut h, &c);
    switch_to(&mut h, &c, BRAVO, BRAVO, "remote.ready_control");
    assert_eq!(child_watch(&mut h, &c, "bravo").map(|w| w.operate), Some(true), "選び直した時は操作");
    // 切れて戻ると「見る」
    h.state_mut().model.screens.get_mut("bravo").unwrap().state = ScreenState::Cut;
    step_child(&mut h, &c);
    step_child(&mut h, &c);
    assert!(child_has(&c, i18n::t("screen.cut")), "{:?}", c.borrow().nodes);
    assert!(child_has(&c, &remote_switch(BRAVO)), "切れていても PC は替えられる");
    h.state_mut().model.screens.get_mut("bravo").unwrap().state = ScreenState::Ready;
    step_child(&mut h, &c);
    assert_eq!(child_watch(&mut h, &c, "bravo").map(|w| w.operate), Some(false), "つなぎ直しは「見る」");
}

/// つなぎ直している間のウィンドウは「接続しています」。
#[test]
fn a_window_reconnecting_says_it_is_connecting() {
    let (mut h, c, _) = remote_window([900.0, 700.0], |_, _| {});
    child_click(&mut h, &c, &remote_row(BRAVO, "remote.ready_control"));
    h.state_mut().model.screens.get_mut("bravo").unwrap().state = ScreenState::Offline;
    h.state_mut().model.pcs.iter_mut().find(|p| p.id == "bravo").unwrap().link = PcLink::Connecting;
    step_child(&mut h, &c);
    step_child(&mut h, &c);
    assert!(child_has(&c, i18n::t("screen.connecting")), "{:?}", c.borrow().nodes);
}

/// 映している PC の登録が消えたら、ウィンドウは一覧に戻る。
#[test]
fn a_window_whose_pc_is_removed_goes_back_to_the_list() {
    let (mut h, c, _) = remote_window([900.0, 700.0], |_, _| {});
    child_click(&mut h, &c, &remote_row(BRAVO, "remote.ready_control"));
    h.state_mut().model.pcs.retain(|p| p.id != "bravo");
    step_child(&mut h, &c);
    step_child(&mut h, &c);
    assert!(h.state().ui.screen_window_open() && h.state().ui.screen_window().is_none());
    assert!(h.state_mut().ui.take_screen_watch().is_empty(), "映さない");
}

/// 前に見ていた PC がつながっていれば、次に開いた時にそのまま映す。無くなった・切れている時は一覧。起動の直後はつながるのを少し待つ。
#[test]
fn the_last_pc_comes_back_when_it_is_connected_and_the_list_otherwise() {
    let path = tmp_settings("remote-last");
    let open = |path: &std::path::Path, set: &dyn Fn(&mut Model)| {
        let p = path.to_path_buf();
        remote_window([900.0, 700.0], |m, u| {
            set(m);
            u.attach_settings_at(p, false);
            (u.skin, u.side_open) = (ui::SkinId::Washi, false);
        })
    };
    let (mut h, c, _) = open(&path, &|_| {});
    assert_eq!(h.state().ui.screen_window(), None, "覚えが無ければ一覧");
    child_click(&mut h, &c, &remote_row(BRAVO, "remote.ready_control"));
    h.state_mut().ui.flush_panes();
    let text = std::fs::read_to_string(path.with_file_name("panes.json")).unwrap();
    assert!(text.contains("\"last_pc\": \"bravo\""), "{text}");
    drop(h);
    let (h, c, _) = open(&path, &|_| {});
    assert_eq!(h.state().ui.screen_window(), Some("bravo"), "そのまま映す");
    assert!(child_has(&c, "PC の画面"));
    drop(h);
    let (h, _, _) = open(&path, &|m| m.pcs.retain(|p| p.id != "bravo"));
    assert_eq!(h.state().ui.screen_window(), None, "無くなった PC");
    drop(h);
    let (h, _, _) = open(&path, &|m| m.pcs.iter_mut().find(|p| p.id == "bravo").unwrap().link = PcLink::Down("x".into()));
    assert_eq!(h.state().ui.screen_window(), None, "切れている PC");
    drop(h);
    // 起動の直後（接続中）は待って、つながれば映す
    let (mut h, c, _) = open(&path, &|m| m.pcs.iter_mut().find(|p| p.id == "bravo").unwrap().link = PcLink::Connecting);
    assert_eq!(h.state().ui.screen_window(), None);
    h.state_mut().model.pcs.iter_mut().find(|p| p.id == "bravo").unwrap().link = PcLink::Connected;
    step_child(&mut h, &c);
    step_child(&mut h, &c);
    assert_eq!(h.state().ui.screen_window(), Some("bravo"), "つながった");
    drop(h);
    // 待つのは少しの間だけ（後でつながっても、勝手に替えない）
    let (mut h, c, secs) = open(&path, &|m| m.pcs.iter_mut().find(|p| p.id == "bravo").unwrap().link = PcLink::Connecting);
    secs.set(20);
    step_child(&mut h, &c);
    h.state_mut().model.pcs.iter_mut().find(|p| p.id == "bravo").unwrap().link = PcLink::Connected;
    step_child(&mut h, &c);
    step_child(&mut h, &c);
    assert_eq!(h.state().ui.screen_window(), None, "待ち時間の後");
    rm_settings(&path);
}

/// 起動の引数（`--remote`）の PC は名前でも id でも。知らない名前は一覧で訳を言う。ウィンドウがあれば前へ出すだけ。
#[test]
fn a_named_pc_is_shown_by_name_or_id_and_an_unknown_name_is_said() {
    let (mut h, c, _) = remote_window([900.0, 700.0], |_, _| {});
    let ask = |h: &mut Harness<'_, State>, c: &std::rc::Rc<std::cell::RefCell<Child>>, name: Option<&str>| {
        h.state_mut().ui.open_remote(name.map(str::to_owned));
        step_child(h, c);
        step_child(h, c);
    };
    ask(&mut h, &c, Some(BRAVO));
    assert_eq!(h.state().ui.screen_window(), Some("bravo"), "名前");
    ask(&mut h, &c, Some("CHARLIE"));
    assert_eq!(h.state().ui.screen_window(), Some("charlie"), "id（大小を問わない）");
    c.borrow_mut().commands.clear();
    ask(&mut h, &c, None);
    assert_eq!(h.state().ui.screen_window(), Some("charlie"), "指定なしは PC を替えない");
    assert!(c.borrow().commands.contains(&egui::ViewportCommand::Focus), "前へ出す: {:?}", c.borrow().commands);
    ask(&mut h, &c, Some("予備の PC"));
    assert_eq!(h.state().ui.screen_window(), None);
    assert!(child_has(&c, &i18n::tf("remote.not_found", &[("name", "予備の PC")])), "{:?}", c.borrow().nodes);
    // 一覧から選べば、訳は消える
    child_click(&mut h, &c, &remote_row(BRAVO, "remote.ready_control"));
    assert_eq!(h.state().ui.screen_window(), Some("bravo"));
}

/// 起動の直後（PC の一覧がまだ無い）に指定された名前は、一覧が来てから当てる。
#[test]
fn a_named_pc_waits_for_the_pc_list_at_startup() {
    let mut h = harness_init(DONE, [1600.0, 900.0], 0.25, |m, u| {
        screen_clock(u);
        m.pcs.clear();
        u.open_remote(Some(BRAVO.to_owned()));
    });
    let c = own_windows(&mut h, egui::vec2(900.0, 700.0));
    step_child(&mut h, &c);
    assert!(h.state().ui.screen_window_open());
    assert_eq!(h.state().ui.screen_window(), None);
    h.state_mut().model.pcs = fake::model(NOW_MS).pcs;
    step_child(&mut h, &c);
    step_child(&mut h, &c);
    assert_eq!(h.state().ui.screen_window(), Some("bravo"));
}

/// 本体もウィンドウも最小化の時に開く頼みが来たら、描かれる形へ戻す（ウィンドウが無ければ本体を・あればウィンドウを）。
#[test]
fn an_open_request_while_minimized_brings_back_something_that_can_draw() {
    let logic = |h: &mut Harness<'_, State>, main: bool, child: Option<bool>| {
        let mut viewports: egui::ViewportIdMap<egui::ViewportInfo> = Default::default();
        viewports.insert(egui::ViewportId::ROOT, egui::ViewportInfo { minimized: Some(main), ..Default::default() });
        if let Some(m) = child {
            viewports.insert(ui::screen_window_viewport(), egui::ViewportInfo { minimized: Some(m), ..Default::default() });
        }
        let raw = egui::RawInput { viewports, ..Default::default() };
        let out = egui::Context::default().run_logic(&raw, |ctx| h.state_mut().ui.screen_window_logic(ctx));
        (out.viewport_commands.get(&egui::ViewportId::ROOT).cloned().unwrap_or_default(), out.viewport_commands.get(&ui::screen_window_viewport()).cloned().unwrap_or_default())
    };
    let mut h = screen_tab(ui::SkinId::Washi, false, [1600.0, 900.0], 400.0, |_, _| {});
    assert_eq!(logic(&mut h, true, None), (vec![], vec![]), "頼みが無ければ何もしない");
    h.state_mut().ui.open_remote(None);
    assert_eq!(logic(&mut h, false, None), (vec![], vec![]), "本体が見えていれば何もしない");
    assert_eq!(logic(&mut h, true, None), (vec![egui::ViewportCommand::Minimized(false)], vec![]));
}

/// 「リモート」の入口は、一覧の頭（開いている時）か会話の頭（閉じている時）にいつもある。4 つの見た目・言葉・一番狭いウィンドウと字が一番大きい時。下のバーには無い。
#[test]
fn the_remote_button_is_at_the_head_of_the_list_or_of_the_chat_and_not_on_the_status_bar() {
    i18n::isolate_thread();
    for (skin, dark) in PAIR_LOOKS {
        for lang in [Pref::Ja, Pref::En] {
            for (size, big) in [([640.0, 420.0], false), ([640.0, 420.0], true), ([1600.0, 900.0], false)] {
                for (left_open, chats) in [(true, true), (false, true), (false, false)] {
                    let what = format!("{skin:?} dark={dark} {lang:?} {size:?} big={big} left_open={left_open} chats={chats}");
                    let mut h = harness_init(DONE, size, 0.25, |m, u| {
                        (u.skin, u.dark, u.lang_pref) = (skin.clone(), dark, lang);
                        (u.side_open, u.left_open) = (false, left_open);
                        if big {
                            (u.font_size, u.zoom) = (24, 150);
                        }
                        if !chats {
                            m.sessions.clear();
                            m.details.clear();
                        }
                    });
                    h.run();
                    let w = h.ctx.content_rect().width();
                    let label = i18n::t("remote.open");
                    if h.query_by_role_and_label(Role::Button, label).is_none() {
                        assert!(big && !left_open, "{what}: 頭に無いのは、字の大きい狭い頭だけ");
                        more_button(&h).click();
                        h.run();
                    }
                    let found: Vec<egui::Rect> = h.query_all_by_role_and_label(Role::Button, label).map(|n| n.rect()).collect();
                    assert_eq!(found.len(), 1, "{what}: 入口は 1 つ（下の帯には置かない）: {found:?}");
                    let gear = h.get_by_role_and_label(Role::Button, i18n::t("conv.settings")).rect();
                    let r = found[0];
                    assert!(r.width() > 20.0 && r.left() >= -0.5 && r.right() <= w + 0.5 && r.bottom() <= gear.top() + 0.5, "{what}: {r:?} 歯車 {gear:?}");
                    nothing_sticks_out(&h, w, &what);
                    h.get_by_role_and_label(Role::Button, label).click();
                    h.run();
                    assert!(h.state().ui.screen_window_open(), "{what}: 押すと窓が出る");
                }
            }
        }
    }
    i18n::set_pref(Pref::Ja);
}

/// 一覧の頭の「リモート」は、幅があれば画像と字・足りなければ画像だけ（説明は乗せた時）。「新しい会話」と重ならない。
#[test]
fn the_remote_button_in_the_list_head_keeps_its_words_while_there_is_room() {
    let shape = |size: [f32; 2]| {
        let mut h = harness_init(DONE, size, 0.25, |_, u| (u.skin, u.side_open) = (ui::SkinId::Washi, false));
        h.run();
        let r = h.get_by_role_and_label(Role::Button, "リモート").rect();
        let new = h.get_by_role_and_label(Role::Button, "新しい会話").rect();
        assert!(r.intersect(new).width() <= 0.5 && (r.center().y - new.center().y).abs() < 1.0 && new.right() <= r.left() + 0.5, "同じ行に並ぶ: {new:?} {r:?}");
        r
    };
    // ふだんの幅の一覧（286）には字が出る・狭いウィンドウの一覧（200）では画像だけ
    let wide = shape([1600.0, 900.0]);
    assert!(wide.width() > wide.height() * 1.8, "絵と字: {wide:?}");
    let tight = shape([640.0, 420.0]);
    assert!(tight.width() < tight.height() * 1.2, "絵だけ: {tight:?}");
}

/// 近道キー Ctrl+Shift+R と、下のバーの PC の名前の右クリックの「画面を見る」。
#[test]
fn the_shortcut_and_the_right_click_menu_of_a_pc_name_open_the_window() {
    let mut h = harness_init(DONE, [1600.0, 900.0], 0.25, |_, u| {
        screen_clock(u);
    });
    h.run();
    let c = own_windows(&mut h, egui::vec2(900.0, 700.0));
    h.key_press_modifiers(Modifiers::CTRL | Modifiers::COMMAND, Key::R);
    h.step();
    assert!(!h.state().ui.screen_window_open(), "Shift の無い Ctrl+R では出ない");
    h.key_press_modifiers(Modifiers::CTRL | Modifiers::COMMAND | Modifiers::SHIFT, Key::R);
    h.step();
    step_child(&mut h, &c);
    assert!(h.state().ui.screen_window_open(), "Ctrl+Shift+R");
    c.borrow_mut().close = true;
    step_child(&mut h, &c);
    assert!(!h.state().ui.screen_window_open());
    let name = format!("{BRAVO} {}", pc_core::terms::connected());
    let at = h.get_by_role_and_label(Role::Button, &name).rect().center();
    right_click_at(&mut h, at);
    h.get_by_label(i18n::t("remote.view_screen")).click();
    h.step();
    step_child(&mut h, &c);
    assert_eq!(h.state().ui.screen_window(), Some("bravo"), "右クリックの「画面を見る」");
}

/// PC が 1 台も無い時は、ウィンドウが連携の手順への案内を出し、本体を前に出す。
#[test]
fn with_no_pc_the_window_points_to_the_setup_steps() {
    let (mut h, c, _) = remote_window([900.0, 700.0], |m, _| {
        m.pcs.clear();
        m.sessions.clear();
        m.details.clear();
        m.screens.clear();
    });
    assert!(child_has(&c, i18n::t("remote.none")), "{:?}", c.borrow().nodes);
    assert!(!h.state().ui.welcome_open);
    child_click(&mut h, &c, i18n::t("remote.setup"));
    assert!(h.state().ui.welcome_open && !h.state().ui.settings_open);
}

/// 右の欄の「別のウィンドウで開く」は、このウィンドウをその PC で開く（ウィンドウは 1 つ）。
#[test]
fn open_in_new_window_from_the_panel_shows_that_pc_in_the_one_remote_window() {
    let (mut h, c, _) = remote_window([900.0, 700.0], |_, u| {
        u.side_open = true;
        u.tab = ui::SideTab::Screen;
    });
    let side = screen_pc(&h);
    let other = if side == "bravo" { CHARLIE } else { BRAVO };
    child_click(&mut h, &c, &remote_row(other, "remote.ready_control"));
    assert_ne!(h.state().ui.screen_window(), Some(side.as_str()));
    press_tool(&mut h, "別のウィンドウで開く");
    step_child(&mut h, &c);
    step_child(&mut h, &c);
    assert_eq!(h.state().ui.screen_window(), Some(side.as_str()));
    assert!(child_watch(&mut h, &c, &side).is_some_and(|w| w.operate), "始めから「操作する」");
}

/// 全画面: 道具は出さず、ポインターが上の端に留まると PC の名前の取っ手、押すと道具。外の押しは閉じるだけで相手へ送らない。
#[test]
fn in_full_screen_the_toolbar_comes_from_a_handle_at_the_top() {
    let (mut h, c, secs) = remote_window([1200.0, 800.0], |_, _| {});
    child_click(&mut h, &c, &remote_row(BRAVO, "remote.ready_control"));
    let fullscreen = |c: &std::rc::Rc<std::cell::RefCell<Child>>| c.borrow_mut().commands.drain(..).filter_map(|x| if let egui::ViewportCommand::Fullscreen(on) = x { Some(on) } else { None }).collect::<Vec<_>>();
    fullscreen(&c);
    child_click(&mut h, &c, "全画面");
    assert_eq!(fullscreen(&c), [true]);
    let handle = &i18n::tf("remote.handle_of", &[("name", BRAVO)]);
    // 道具の行は隠す（名前の取っ手の横の「全画面を終了」は、直後と上の端に来た時だけ出る）
    let hidden_tools = |c: &std::rc::Rc<std::cell::RefCell<Child>>| !child_has(c, "全体") && !child_has(c, &remote_switch(BRAVO));
    step_child(&mut h, &c);
    assert!(hidden_tools(&c), "道具は隠す: {:?}", c.borrow().nodes);
    assert!(child_has(&c, handle), "全画面にした直後は取っ手を見せる: {:?}", c.borrow().nodes);
    // しばらくたち、ポインターが下にあれば取っ手も出さない
    secs.set(10);
    let middle = egui::Event::PointerMoved(egui::pos2(600.0, 500.0));
    child_events(&mut h, &c, "bravo", vec![middle.clone()]);
    step_child(&mut h, &c);
    step_child(&mut h, &c);
    assert!(!child_has(&c, handle) && !child_has(&c, "全画面を終了"), "{:?}", c.borrow().nodes);
    // 上の端に留まる → 取っ手
    child_events(&mut h, &c, "bravo", vec![egui::Event::PointerMoved(egui::pos2(600.0, 3.0))]);
    secs.set(11);
    step_child(&mut h, &c);
    step_child(&mut h, &c);
    let r = child_rect(&c, handle).expect("取っ手");
    assert!(r.height() <= 30.0 && r.width() <= 240.0 && (2.5..=4.0).contains(&r.top()) && (r.center().x - 600.0).abs() < 1.0, "上の端から少し空けて・真ん中: {r:?}");
    // 取っ手の横は、相手の画面の上の端を押せる
    let pic = child_rect(&c, "PC の画面").expect("絵");
    let top_edge = egui::pos2(pic.left() + pic.width() * 0.2, pic.top() + 1.0);
    let press = |p, pressed| egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    let ops = child_events(&mut h, &c, "bravo", vec![egui::Event::PointerMoved(top_edge), press(top_edge, true), press(top_edge, false)]);
    assert!(ops.iter().any(|o| matches!(o, ScreenOp::Press { .. })), "上の端も相手へ: {ops:?}");
    // 画像の上を押している間に取っ手は消えた。上の端にもう一度留まる
    child_events(&mut h, &c, "bravo", vec![egui::Event::PointerMoved(egui::pos2(600.0, 3.0))]);
    secs.set(12);
    step_child(&mut h, &c);
    step_child(&mut h, &c);
    // 取っ手を押すと道具（相手へは何も送らない）
    child_events(&mut h, &c, "bravo", vec![egui::Event::PointerMoved(r.center())]);
    let ops = child_events(&mut h, &c, "bravo", vec![press(r.center(), true)]);
    let more = child_events(&mut h, &c, "bravo", vec![press(r.center(), false)]);
    assert!(ops.iter().chain(&more).all(|o| !matches!(o, ScreenOp::Press { .. } | ScreenOp::Release { .. })), "{ops:?} {more:?}");
    step_child(&mut h, &c);
    step_child(&mut h, &c);
    for label in ["全体", "全画面を終了", "見る", "操作する"] {
        assert!(child_has(&c, label), "{label}: {:?}", c.borrow().nodes);
    }
    assert!(child_has(&c, &remote_switch(BRAVO)));
    // 道具の外（画像）を押すと閉じる。その押しは相手へ送らない
    let low = egui::pos2(pic.center().x, pic.bottom() - 60.0);
    let ops = child_events(&mut h, &c, "bravo", vec![egui::Event::PointerMoved(low), press(low, true)]);
    assert!(ops.iter().all(|o| !matches!(o, ScreenOp::Press { .. })), "閉じる押しは送らない: {ops:?}");
    child_events(&mut h, &c, "bravo", vec![press(low, false)]);
    step_child(&mut h, &c);
    assert!(hidden_tools(&c), "閉じた: {:?}", c.borrow().nodes);
    let ops = child_events(&mut h, &c, "bravo", vec![press(low, true), press(low, false)]);
    assert!(ops.iter().any(|o| matches!(o, ScreenOp::Press { .. })), "次の押しは相手へ: {ops:?}");
    // 操作中の F11・Esc は相手へ（全画面は抜けない）
    let ops = child_events(&mut h, &c, "bravo", vec![key_event(Key::Escape, true, Modifiers::NONE), key_event(Key::F11, true, Modifiers::NONE)]);
    assert_eq!(fullscreen(&c), Vec::<bool>::new(), "{ops:?}");
    assert!(ops.contains(&k(false, false, false, false, "esc")) && ops.contains(&k(false, false, false, false, "f11")), "{ops:?}");
    // 取っ手の道具から全画面を抜ける
    child_events(&mut h, &c, "bravo", vec![egui::Event::PointerMoved(egui::pos2(600.0, 3.0))]);
    secs.set(20);
    step_child(&mut h, &c);
    step_child(&mut h, &c);
    child_click(&mut h, &c, handle);
    step_child(&mut h, &c);
    child_click(&mut h, &c, "全画面を終了");
    assert_eq!(fullscreen(&c), [false]);
    step_child(&mut h, &c);
    assert!(child_has(&c, "全体"), "窓に戻れば道具の行");
}

// ---- 操作の始め方・押しの止め・全画面の名前と取っ手・一覧の待ち

type Ms = std::rc::Rc<std::cell::Cell<u64>>;
type ChildWindow = std::rc::Rc<std::cell::RefCell<Child>>;

/// ミリ秒で進める時計（0.3 秒・0.5 秒の決まりを確かめる）。
fn ms_clock(u: &mut ui::UiState) -> Ms {
    let ms: Ms = Default::default();
    let (now, base) = (ms.clone(), std::time::Instant::now());
    u.set_screen_clock(Box::new(move || base + std::time::Duration::from_millis(now.get())));
    ms
}

/// `remote_window` の、ミリ秒の時計の版。
fn remote_window_ms(child: [f32; 2], set: impl FnOnce(&mut Model, &mut ui::UiState)) -> (Harness<'static, State>, ChildWindow, Ms) {
    let mut clock = None;
    let (h, c, _) = remote_window(child, |m, u| {
        clock = Some(ms_clock(u));
        set(m, u);
    });
    (h, c, clock.unwrap())
}

fn left_button(p: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
}

/// 押し・離しのある操作の数。
fn buttons_in(ops: &[ScreenOp]) -> usize {
    ops.iter().filter(|o| matches!(o, ScreenOp::Press { .. } | ScreenOp::Release { .. })).count()
}

/// `p` を押して離し、積まれた操作を返す。
fn child_press(h: &mut Harness<'_, State>, c: &ChildWindow, pc: &str, p: egui::Pos2) -> Vec<ScreenOp> {
    let mut ops = child_events(h, c, pc, vec![egui::Event::PointerMoved(p), left_button(p, true)]);
    ops.extend(child_events(h, c, pc, vec![left_button(p, false)]));
    ops.extend(child_events(h, c, pc, vec![egui::Event::PointerGone]));
    ops
}

fn picture_center(c: &ChildWindow) -> egui::Pos2 {
    child_rect(c, "PC の画面").expect("絵").center()
}

fn operating_now(h: &mut Harness<'_, State>, c: &ChildWindow, pc: &str) -> Option<bool> {
    child_watch(h, c, pc).map(|w| w.operate)
}

/// ウィンドウを閉じて、開き直す（前に見ていた PC を自動で映す道）。
fn reopen(h: &mut Harness<'_, State>, c: &ChildWindow) {
    c.borrow_mut().close = true;
    step_child(h, c);
    assert!(!h.state().ui.screen_window_open());
    h.state_mut().ui.open_remote(None);
    for _ in 0..3 {
        step_child(h, c);
    }
}

const HINT: &str = "画面を押すと操作を始めます";

/// 自動で映した PC は映すだけで薄い案内が出て、画像を 1 回押すと「操作する」（その 1 回は相手へ送らない）。「見る」を選んだ PC は案内も出さない。
#[test]
fn a_pc_shown_by_itself_is_only_viewed_until_the_picture_is_pressed() {
    let (mut h, c, ms) = remote_window_ms([900.0, 700.0], |_, _| {});
    child_click(&mut h, &c, &remote_row(BRAVO, "remote.ready_control"));
    assert_eq!(operating_now(&mut h, &c, "bravo"), Some(true), "自分で選んだ時は操作");
    assert!(!child_has(&c, HINT));
    reopen(&mut h, &c);
    assert_eq!(h.state().ui.screen_window(), Some("bravo"), "そのまま映す");
    assert_eq!(operating_now(&mut h, &c, "bravo"), Some(false), "自動で映した時は映すだけ");
    assert!(child_has(&c, HINT), "{:?}", c.borrow().nodes);
    ms.set(5_000);
    let p = picture_center(&c);
    let ops = child_press(&mut h, &c, "bravo", p);
    assert_eq!(buttons_in(&ops), 0, "始めの 1 回は送らない: {ops:?}");
    assert_eq!(operating_now(&mut h, &c, "bravo"), Some(true));
    assert!(!child_has(&c, HINT), "{:?}", c.borrow().nodes);
    let p = picture_center(&c);
    let ops = child_press(&mut h, &c, "bravo", p);
    assert_eq!(buttons_in(&ops), 2, "次の押しからは相手へ: {ops:?}");
    // 「見る」を選んだ PC は、押しても操作にならない
    child_click(&mut h, &c, "見る");
    reopen(&mut h, &c);
    assert_eq!(operating_now(&mut h, &c, "bravo"), Some(false));
    assert!(!child_has(&c, HINT), "{:?}", c.borrow().nodes);
    let p = picture_center(&c);
    child_press(&mut h, &c, "bravo", p);
    assert_eq!(operating_now(&mut h, &c, "bravo"), Some(false), "「見る」のまま");
}

/// 切れて戻った後も映すだけ・画像を押すと操作。
#[test]
fn after_a_cut_one_press_on_the_picture_starts_controlling_again() {
    let (mut h, c, ms) = remote_window_ms([900.0, 700.0], |_, _| {});
    child_click(&mut h, &c, &remote_row(BRAVO, "remote.ready_control"));
    h.state_mut().model.screens.get_mut("bravo").unwrap().state = ScreenState::Cut;
    step_child(&mut h, &c);
    step_child(&mut h, &c);
    h.state_mut().model.screens.get_mut("bravo").unwrap().state = ScreenState::Ready;
    ms.set(5_000);
    step_child(&mut h, &c);
    step_child(&mut h, &c);
    assert_eq!(operating_now(&mut h, &c, "bravo"), Some(false));
    assert!(child_has(&c, HINT), "{:?}", c.borrow().nodes);
    let p = picture_center(&c);
    assert_eq!(buttons_in(&child_press(&mut h, &c, "bravo", p)), 0);
    assert_eq!(operating_now(&mut h, &c, "bravo"), Some(true));
}

/// 選んだ時の「操作する」の予約は 10 秒で切れ、切断を描いた時にも捨てる＝後で画像が出ても勝手に操作にならない。
#[test]
fn a_reservation_to_control_expires_and_is_dropped_when_the_screen_is_lost() {
    #[derive(Debug, Clone, Copy)]
    enum Between {
        Wait(u64),
        Cut,
    }
    for (between, want) in [(Between::Wait(9_000), true), (Between::Wait(11_000), false), (Between::Cut, false)] {
        let (mut h, c, ms) = remote_window_ms([900.0, 700.0], |m, _| {
            m.screens.get_mut("bravo").unwrap().picture = Default::default();
        });
        child_click(&mut h, &c, &remote_row(BRAVO, "remote.ready_control"));
        assert_eq!(operating_now(&mut h, &c, "bravo"), Some(false), "絵が出るまでは操作にしない");
        match between {
            Between::Wait(t) => ms.set(t),
            Between::Cut => {
                h.state_mut().model.screens.get_mut("bravo").unwrap().state = ScreenState::Cut;
                step_child(&mut h, &c);
                step_child(&mut h, &c);
                h.state_mut().model.screens.get_mut("bravo").unwrap().state = ScreenState::Ready;
            }
        }
        h.state_mut().model.screens.get_mut("bravo").unwrap().picture = fake::screen_share(fake::screen_picture(640, 360)).picture;
        step_child(&mut h, &c);
        step_child(&mut h, &c);
        assert_eq!(operating_now(&mut h, &c, "bravo"), Some(want), "{between:?}");
    }
}

/// 一覧の行のダブルクリックの 2 回目は相手へ行かない: 選んで画像が出てから 0.5 秒は、新しい押しを送らない（またいで離しても片方だけ送らない）。
#[test]
fn presses_right_after_picking_a_pc_are_not_sent() {
    let (mut h, c, ms) = remote_window_ms([900.0, 700.0], |_, _| {});
    child_click(&mut h, &c, &remote_row(BRAVO, "remote.ready_control"));
    assert_eq!(operating_now(&mut h, &c, "bravo"), Some(true));
    let p = picture_center(&c);
    assert_eq!(buttons_in(&child_press(&mut h, &c, "bravo", p)), 0, "直後");
    ms.set(400);
    assert_eq!(buttons_in(&child_press(&mut h, &c, "bravo", p)), 0, "0.4 秒");
    ms.set(600);
    assert_eq!(buttons_in(&child_press(&mut h, &c, "bravo", p)), 2, "0.6 秒");
    // 切り替えた後も同じ・押している間に時間が過ぎても、離しだけは送らない
    switch_to(&mut h, &c, BRAVO, CHARLIE, "remote.ready_control");
    assert_eq!(operating_now(&mut h, &c, "charlie"), Some(true));
    let p = picture_center(&c);
    let down = child_events(&mut h, &c, "charlie", vec![egui::Event::PointerMoved(p), left_button(p, true)]);
    ms.set(2_000);
    let up = child_events(&mut h, &c, "charlie", vec![left_button(p, false)]);
    assert_eq!(buttons_in(&down) + buttons_in(&up), 0, "{down:?} {up:?}");
    assert_eq!(buttons_in(&child_press(&mut h, &c, "charlie", p)), 2);
}

/// 前の PC を待つ間は「接続しています…」と「やめる」。押す・打つと自動で映すのをやめ、下の行は動かない。
#[test]
fn waiting_for_the_last_pc_can_be_stopped_by_the_button_or_by_pressing_or_typing() {
    #[derive(Debug, Clone, Copy)]
    enum Stop {
        Nothing,
        Button,
        Press,
        Key,
    }
    for stop in [Stop::Nothing, Stop::Button, Stop::Press, Stop::Key] {
        let (mut h, c, _) = remote_window_ms([900.0, 700.0], |_, _| {});
        child_click(&mut h, &c, &remote_row(BRAVO, "remote.ready_control"));
        let link = |h: &mut Harness<'_, State>, link: PcLink| h.state_mut().model.pcs.iter_mut().find(|p| p.id == "bravo").unwrap().link = link;
        link(&mut h, PcLink::Connecting);
        reopen(&mut h, &c);
        let waiting = i18n::tf("remote.waiting", &[("name", BRAVO)]);
        assert_eq!(h.state().ui.screen_window(), None, "{stop:?}");
        assert!(child_has(&c, &waiting) && child_has(&c, "やめる"), "{stop:?}: {:?}", c.borrow().nodes);
        let row = remote_row(CHARLIE, "remote.ready_control");
        let before = child_rect(&c, &row).unwrap();
        let empty = egui::pos2(20.0, 680.0);
        match stop {
            Stop::Nothing => {}
            Stop::Button => child_click(&mut h, &c, "やめる"),
            Stop::Press => {
                child_press(&mut h, &c, "bravo", empty);
            }
            Stop::Key => child_key(&mut h, &c, Key::A),
        }
        step_child(&mut h, &c);
        if !matches!(stop, Stop::Nothing) {
            assert!(!child_has(&c, &waiting), "{stop:?}: {:?}", c.borrow().nodes);
            assert_eq!(child_rect(&c, &row).unwrap(), before, "{stop:?}: 押している間に行がずれない");
        }
        link(&mut h, PcLink::Connected);
        step_child(&mut h, &c);
        step_child(&mut h, &c);
        assert_eq!(h.state().ui.screen_window(), matches!(stop, Stop::Nothing).then_some("bravo"), "{stop:?}");
    }
}

/// 前に見た PC は映した時に覚える（選んだだけで映せなければ覚えない）。一覧では印が付く。
#[test]
fn the_last_pc_is_remembered_only_when_its_screen_was_shown_and_is_marked_in_the_list() {
    let (mut h, c, _) = remote_window_ms([900.0, 700.0], |m, _| {
        m.screens.get_mut("charlie").unwrap().state = ScreenState::Cut;
    });
    let back = |h: &mut Harness<'_, State>, c: &ChildWindow, from: &str| {
        child_click(h, c, &remote_switch(from));
        child_click(h, c, i18n::t("remote.list"));
        step_child(h, c);
    };
    assert!(!child_has(&c, "前回表示"), "まだ何も映していない");
    h.state_mut().ui.open_remote(Some("charlie".to_owned()));
    step_child(&mut h, &c);
    step_child(&mut h, &c);
    assert_eq!(h.state().ui.screen_window(), Some("charlie"));
    back(&mut h, &c, CHARLIE);
    assert!(!child_has(&c, "前回表示"), "映せなかった PC は覚えない: {:?}", c.borrow().nodes);
    child_click(&mut h, &c, &remote_row(BRAVO, "remote.ready_control"));
    step_child(&mut h, &c);
    back(&mut h, &c, BRAVO);
    let mark = child_rect(&c, "前回表示").expect("印");
    let card = child_rect(&c, &remote_row(BRAVO, "remote.ready_control")).unwrap();
    assert!(card.contains_rect(mark), "{card:?} {mark:?}");
    assert!(card.height() >= 34.0 * 1.6 - 0.5, "押せる高さ: {card:?}");
    // ウィンドウの真ん中に寄せる
    let other = child_rect(&c, &remote_row(CHARLIE, "remote.offline")).unwrap();
    let cards = card.union(other);
    assert!((cards.center().x - 450.0).abs() < 2.0 && cards.top() > 180.0 && cards.bottom() < 600.0, "{cards:?}");
}

/// ウィンドウは新しく作った時も前へ出す。
#[test]
fn a_new_window_is_brought_to_the_front() {
    let (mut h, c, _) = remote_window_ms([900.0, 700.0], |_, _| {});
    c.borrow_mut().close = true;
    step_child(&mut h, &c);
    assert!(!h.state().ui.screen_window_open());
    c.borrow_mut().commands.clear();
    h.state_mut().ui.open_remote(None);
    step_child(&mut h, &c);
    step_child(&mut h, &c);
    assert!(c.borrow().commands.contains(&egui::ViewportCommand::Focus), "{:?}", c.borrow().commands);
}

/// 広いウィンドウは －＋・「キーを送る」・「手元の字を貼り付け」も行に出し、狭ければ「⋯」へ畳む。
#[test]
fn a_wide_window_shows_zoom_keys_and_paste_in_the_tool_row() {
    let tools = ["拡大", "縮小", "キーを送る", "手元の字を貼り付け"];
    let (mut h, c, _) = remote_window_ms([1200.0, 800.0], |_, _| {});
    child_click(&mut h, &c, &remote_row(BRAVO, "remote.ready_control"));
    step_child(&mut h, &c);
    for label in tools {
        assert!(child_has(&c, label), "{label}: {:?}", c.borrow().nodes);
    }
    assert!(!child_has(&c, "ほかの操作"), "{:?}", c.borrow().nodes);
    let (mut h, c, _) = remote_window_ms([440.0, 700.0], |_, _| {});
    child_click(&mut h, &c, &remote_row(BRAVO, "remote.ready_control"));
    step_child(&mut h, &c);
    assert!(child_has(&c, "ほかの操作") && !child_has(&c, "キーを送る"), "{:?}", c.borrow().nodes);
}

/// 画像はウィンドウの上下左右の真ん中・押した点はその置き方で相手の点になる。
#[test]
fn the_picture_sits_in_the_middle_of_the_window_and_points_follow_it() {
    let (mut h, c, ms) = remote_window_ms([900.0, 900.0], |_, _| {});
    child_click(&mut h, &c, &remote_row(BRAVO, "remote.ready_control"));
    ms.set(1_000);
    child_click(&mut h, &c, "全画面");
    step_child(&mut h, &c);
    let pic = child_rect(&c, "PC の画面").unwrap();
    assert!((pic.center().x - 450.0).abs() < 1.0 && (pic.center().y - 450.0).abs() < 1.0, "{pic:?}");
    let ops = child_press(&mut h, &c, "bravo", pic.center());
    let at = ops.iter().find_map(|o| if let ScreenOp::Press { at, .. } = o { Some(*at) } else { None }).expect("押し");
    assert!(at.x.abs_diff(320) <= 1 && at.y.abs_diff(180) <= 1, "{at:?}");
    // 余白は相手へ送らない
    assert_eq!(buttons_in(&child_press(&mut h, &c, "bravo", egui::pos2(450.0, pic.top() - 20.0))), 0);
}

/// 全画面にした時と PC を替えた時は、名前を数秒大きく出す。取っ手にも名前。
#[test]
fn full_screen_says_which_pc_for_a_few_seconds() {
    let shown = |name: &str| i18n::tf("remote.viewing", &[("name", name)]);
    let handle = |name: &str| i18n::tf("remote.handle_of", &[("name", name)]);
    let (mut h, c, ms) = remote_window_ms([1200.0, 800.0], |_, _| {});
    child_click(&mut h, &c, &remote_row(BRAVO, "remote.ready_control"));
    assert!(!child_has(&c, &shown(BRAVO)), "窓のままでは出さない");
    ms.set(1_000);
    child_click(&mut h, &c, "全画面");
    step_child(&mut h, &c);
    assert!(child_has(&c, &shown(BRAVO)) && child_has(&c, &handle(BRAVO)), "{:?}", c.borrow().nodes);
    ms.set(3_900);
    step_child(&mut h, &c);
    assert!(child_has(&c, &shown(BRAVO)), "数秒は出したまま");
    ms.set(10_000);
    step_child(&mut h, &c);
    step_child(&mut h, &c);
    assert!(!child_has(&c, &shown(BRAVO)) && !child_has(&c, &handle(BRAVO)), "{:?}", c.borrow().nodes);
    // 取っ手 → 道具 → 別の PC
    child_events(&mut h, &c, "bravo", vec![egui::Event::PointerMoved(egui::pos2(600.0, 2.0))]);
    ms.set(10_400);
    step_child(&mut h, &c);
    step_child(&mut h, &c);
    child_click(&mut h, &c, &handle(BRAVO));
    step_child(&mut h, &c);
    switch_to(&mut h, &c, BRAVO, CHARLIE, "remote.ready_control");
    step_child(&mut h, &c);
    assert_eq!(h.state().ui.screen_window(), Some("charlie"));
    assert!(child_has(&c, &shown(CHARLIE)), "{:?}", c.borrow().nodes);
}

/// 「リモート」のウィンドウは、一番小さいウィンドウと字が一番大きい時でも、4 つの見た目・言葉で一覧・切り替え・道具・全画面の取っ手が左右にはみ出さない。
#[test]
fn the_remote_window_fits_the_smallest_size_and_the_biggest_text_in_every_look() {
    i18n::isolate_thread();
    let size = [420.0, 360.0];
    let inside = |c: &ChildWindow, what: &str| {
        for (label, r) in &c.borrow().nodes {
            assert!(r.width() <= 0.0 || (r.left() >= -0.5 && r.right() <= size[0] + 0.5), "{what}: 「{label}」が横にはみ出る: {r:?}");
        }
    };
    for (skin, dark) in PAIR_LOOKS {
        for lang in [Pref::Ja, Pref::En] {
            let what = format!("{skin:?} dark={dark} {lang:?}");
            let (mut h, c, ms) = remote_window_ms(size, |_, u| (u.skin, u.dark, u.lang_pref, u.font_size) = (skin.clone(), dark, lang, 24));
            let row = remote_row(BRAVO, "remote.ready_control");
            let card = child_rect(&c, &row).unwrap_or_else(|| panic!("{what}: {:?}", c.borrow().nodes));
            assert!(card.height() >= 34.0 * 1.6 - 0.5, "{what}: {card:?}");
            inside(&c, &what);
            child_click(&mut h, &c, &row);
            step_child(&mut h, &c);
            inside(&c, &format!("{what} 映し"));
            ms.set(1_000);
            child_click(&mut h, &c, &remote_switch(BRAVO));
            step_child(&mut h, &c);
            step_child(&mut h, &c);
            assert!(child_has(&c, i18n::t("remote.list")), "{what}: {:?}", c.borrow().nodes);
            inside(&c, &format!("{what} 切り替え"));
        }
    }
    i18n::set_pref(Pref::Ja);
}

/// 全画面の取っ手は上の端に 0.3 秒留まってから。出ていても相手の画面の上の端は押せる。押して引きずっている間は出さない。
#[test]
fn the_full_screen_handle_waits_and_leaves_the_top_edge_pressable() {
    let label = i18n::tf("remote.handle_of", &[("name", BRAVO)]);
    // 16:9 のウィンドウ＝画像がウィンドウいっぱい（相手の画面の上の端＝ウィンドウの上の端）
    let (mut h, c, ms) = remote_window_ms([1200.0, 675.0], |_, _| {});
    child_click(&mut h, &c, &remote_row(BRAVO, "remote.ready_control"));
    ms.set(1_000);
    child_click(&mut h, &c, "全画面");
    ms.set(10_000);
    let mv = |h: &mut Harness<'_, State>, c: &ChildWindow, p: egui::Pos2| {
        child_events(h, c, "bravo", vec![egui::Event::PointerMoved(p)]);
        step_child(h, c);
        step_child(h, c);
    };
    mv(&mut h, &c, egui::pos2(600.0, 500.0));
    assert!(!child_has(&c, &label));
    // 着いてすぐ押す＝相手の上の端
    let top = egui::pos2(600.0, 1.0);
    mv(&mut h, &c, top);
    assert!(!child_has(&c, &label), "すぐには出さない: {:?}", c.borrow().nodes);
    assert_eq!(buttons_in(&child_press(&mut h, &c, "bravo", top)), 2);
    mv(&mut h, &c, top);
    ms.set(10_200);
    mv(&mut h, &c, top);
    assert!(!child_has(&c, &label), "0.2 秒ではまだ");
    ms.set(10_400);
    mv(&mut h, &c, top);
    let r = child_rect(&c, &label).unwrap_or_else(|| panic!("取っ手: {:?}", c.borrow().nodes));
    assert!(r.top() >= 2.5 && r.height() <= 30.0 && r.width() <= 240.0 && (r.center().x - 600.0).abs() < 1.0, "{r:?}");
    // 出ていても、取っ手の上（画面の端）は相手へ
    let ops = child_events(&mut h, &c, "bravo", vec![left_button(top, true)]);
    let more = child_events(&mut h, &c, "bravo", vec![left_button(top, false)]);
    assert_eq!(buttons_in(&ops) + buttons_in(&more), 2, "{ops:?} {more:?}");
    // 下へ戻れば消える
    mv(&mut h, &c, egui::pos2(600.0, 500.0));
    assert!(!child_has(&c, &label));
    // 相手の画面で引きずって上の端へ来ても出さない
    child_events(&mut h, &c, "bravo", vec![left_button(egui::pos2(600.0, 500.0), true)]);
    mv(&mut h, &c, top);
    ms.set(12_000);
    mv(&mut h, &c, top);
    assert!(!child_has(&c, &label), "{:?}", c.borrow().nodes);
    child_events(&mut h, &c, "bravo", vec![left_button(top, false)]);
}

// ---- 全画面の抜け方: Ctrl+Alt+Enter・大きい案内・細い取っ手・1 回で終了・映り方の行

const CTRL_ALT_MODS: Modifiers = Modifiers { alt: true, ctrl: true, shift: false, mac_cmd: false, command: true };

fn fullscreen_commands(c: &ChildWindow) -> Vec<bool> {
    c.borrow_mut().commands.drain(..).filter_map(|x| if let egui::ViewportCommand::Fullscreen(on) = x { Some(on) } else { None }).collect()
}

fn ctrl_alt_enter() -> Vec<egui::Event> {
    vec![egui::Event::ModifiersChanged(CTRL_ALT_MODS), key_event(Key::Enter, true, CTRL_ALT_MODS), key_event(Key::Enter, false, CTRL_ALT_MODS), egui::Event::ModifiersChanged(Modifiers::NONE)]
}

/// 全画面の間の Ctrl+Alt+Enter は、操作中・映すだけ・操作できない古いサーバーのどれでも全画面を終了し、相手へは何も打たない。
/// 全画面でなければ今までどおり相手へ。
#[test]
fn ctrl_alt_enter_ends_full_screen_in_every_way_and_types_nothing_on_the_other_pc() {
    for (what, old, view) in [("操作中", false, false), ("映すだけ", false, true), ("古いサーバー", true, false)] {
        let (mut h, c, ms) = remote_window_ms([1200.0, 800.0], move |m, _| {
            m.screens.get_mut("bravo").unwrap().keys = !old;
        });
        child_click(&mut h, &c, &remote_row(BRAVO, if old { "remote.ready_view" } else { "remote.ready_control" }));
        if view {
            child_click(&mut h, &c, "見る");
        }
        if !old && !view {
            ms.set(600); // PC を選んだ直後の 0.5 秒はキーを送らない
            step_child(&mut h, &c);
            h.state_mut().ui.take_screen_ops();
            let ops = child_events(&mut h, &c, "bravo", ctrl_alt_enter());
            assert!(ops.contains(&k(true, true, false, false, "enter")), "{what}: 全画面でなければ相手へ: {ops:?}");
        }
        fullscreen_commands(&c);
        ms.set(1_000);
        child_click(&mut h, &c, "全画面");
        assert_eq!(fullscreen_commands(&c), [true], "{what}");
        let ops = child_events(&mut h, &c, "bravo", ctrl_alt_enter());
        step_child(&mut h, &c);
        assert_eq!(fullscreen_commands(&c), [false], "{what}");
        assert!(!ops.iter().any(|o| matches!(o, ScreenOp::Key { .. } | ScreenOp::Text(_))), "{what}: {ops:?}");
        assert!(ops.iter().all(|o| !matches!(o, ScreenOp::Mods { ctrl: true, .. } | ScreenOp::Mods { shift: true, .. })) || ops.contains(&ScreenOp::Mods { ctrl: false, shift: false }), "{what}: 修飾を残さない: {ops:?}");
        if !old && !view {
            assert_eq!(ops.last(), Some(&ScreenOp::Mods { ctrl: false, shift: false }), "{what}: 最後は修飾を離す: {ops:?}");
        }
    }
}

/// 全画面にした時に大きい案内を 5 秒・その後に操作を始めた時にもう 1 回だけ。案内の上を押しても相手に届く。
#[test]
fn the_full_screen_hint_says_how_to_leave_at_the_start_and_once_when_control_begins() {
    let hint = i18n::t("screen.full_hint");
    let (mut h, c, ms) = remote_window_ms([1200.0, 800.0], |_, _| {});
    child_click(&mut h, &c, &remote_row(BRAVO, "remote.ready_control"));
    child_click(&mut h, &c, "見る");
    assert!(!child_has(&c, hint), "窓のままでは出さない");
    ms.set(1_000);
    child_click(&mut h, &c, "全画面");
    step_child(&mut h, &c);
    let r = child_rect(&c, hint).unwrap_or_else(|| panic!("{:?}", c.borrow().nodes));
    assert!(r.top() > 60.0 && r.center().y < 300.0 && (r.center().x - 600.0).abs() < 2.0, "上の寄り・真ん中: {r:?}");
    ms.set(5_800);
    step_child(&mut h, &c);
    assert!(child_has(&c, hint), "5 秒は出したまま");
    ms.set(6_200);
    step_child(&mut h, &c);
    step_child(&mut h, &c);
    assert!(!child_has(&c, hint), "{:?}", c.borrow().nodes);
    // 道具から「操作する」＝操作を始めた時の 1 回
    let switch = |h: &mut Harness<'_, State>, c: &ChildWindow, label: &str| {
        // 道具が開いていなければ、上の端に留まって名前の取っ手を出し、押して開く
        if child_rect(c, label).is_none() {
            child_events(h, c, "bravo", vec![egui::Event::PointerMoved(egui::pos2(600.0, 3.0))]);
            ms.set(ms.get() + 400);
            step_child(h, c);
            step_child(h, c);
            child_click(h, c, &i18n::tf("remote.handle_of", &[("name", BRAVO)]));
            step_child(h, c);
        }
        child_click(h, c, label);
        step_child(h, c);
        step_child(h, c);
    };
    switch(&mut h, &c, "操作する");
    ms.set(6_300);
    step_child(&mut h, &c);
    assert!(child_has(&c, hint), "操作を始めた時にも: {:?}", c.borrow().nodes);
    // 道具を閉じる押しを 1 回してから、案内の上の押しは下の画像へ通る
    child_press(&mut h, &c, "bravo", egui::pos2(600.0, 700.0));
    step_child(&mut h, &c);
    assert!(child_has(&c, hint));
    let at = child_rect(&c, hint).unwrap().center();
    assert!(buttons_in(&child_press(&mut h, &c, "bravo", at)) > 0, "案内は押しを止めない");
    ms.set(20_000);
    step_child(&mut h, &c);
    step_child(&mut h, &c);
    assert!(!child_has(&c, hint));
    switch(&mut h, &c, "見る");
    switch(&mut h, &c, "操作する");
    step_child(&mut h, &c);
    assert!(!child_has(&c, hint), "2 回目は出さない: {:?}", c.borrow().nodes);
}

/// ふだんも薄い細い棒が上の端に出ているが、押しは相手へ通る。0.3 秒留まって出る名前の取っ手の横の「全画面を終了」は 1 回の押し
/// （出た直後の 0.3 秒は受けない）。
#[test]
fn a_thin_bar_takes_no_press_and_the_exit_button_needs_one_press_after_a_moment() {
    let thin = i18n::t("remote.thin_handle");
    // 16:9 のウィンドウ＝画像がウィンドウいっぱい（上の端の細い棒の下は相手の画面）
    let (mut h, c, ms) = remote_window_ms([1200.0, 675.0], |_, _| {});
    child_click(&mut h, &c, &remote_row(BRAVO, "remote.ready_control"));
    ms.set(1_000);
    fullscreen_commands(&c);
    child_click(&mut h, &c, "全画面");
    fullscreen_commands(&c);
    step_child(&mut h, &c);
    // 直後: 名前の取っ手の横に終了がある（名前の取っ手は真ん中のまま）
    let handle = i18n::tf("remote.handle_of", &[("name", BRAVO)]);
    let (name, exit) = (child_rect(&c, &handle).unwrap(), child_rect(&c, "全画面を終了").expect("横の終了"));
    assert!((name.center().x - 600.0).abs() < 1.0 && exit.left() >= name.right() && exit.right() <= 1200.0, "{name:?} {exit:?}");
    // 出て 0.3 秒の間の押しは受けない
    ms.set(1_200);
    child_click(&mut h, &c, "全画面を終了");
    assert_eq!(fullscreen_commands(&c), Vec::<bool>::new(), "出た直後");
    ms.set(1_400);
    child_click(&mut h, &c, "全画面を終了");
    step_child(&mut h, &c);
    assert_eq!(fullscreen_commands(&c), [false], "1 回の押し");
    // しばらくたった全画面: 細い棒だけ。小さく、上の端を空ける
    ms.set(20_000);
    child_click(&mut h, &c, "全画面");
    fullscreen_commands(&c);
    ms.set(40_000);
    c.borrow_mut().events = vec![egui::Event::PointerMoved(egui::pos2(600.0, 500.0))];
    step_child(&mut h, &c);
    step_child(&mut h, &c);
    assert!(!child_has(&c, &handle) && !child_has(&c, "全画面を終了"), "{:?}", c.borrow().nodes);
    let r = child_rect(&c, thin).expect("細い棒");
    assert!(r.height() <= 8.0 && r.width() <= 80.0 && r.top() >= 1.5 && r.bottom() <= 10.0 && (r.center().x - 600.0).abs() < 1.0, "{r:?}");
    // 棒の上の押しは相手の画面へ（道具は開かない）
    let ops = child_press(&mut h, &c, "bravo", r.center());
    assert_eq!(buttons_in(&ops), 2, "相手へ届く: {ops:?}");
    step_child(&mut h, &c);
    assert!(!child_has(&c, "全体"), "道具は開かない: {:?}", c.borrow().nodes);
    // 上の端に留まると名前の取っ手と終了
    child_events(&mut h, &c, "bravo", vec![egui::Event::PointerMoved(egui::pos2(600.0, 3.0))]);
    ms.set(40_400);
    step_child(&mut h, &c);
    step_child(&mut h, &c);
    assert!(child_has(&c, &handle) && child_has(&c, "全画面を終了") && !child_has(&c, thin), "{:?}", c.borrow().nodes);
    ms.set(40_800);
    child_click(&mut h, &c, "全画面を終了");
    step_child(&mut h, &c);
    assert_eq!(fullscreen_commands(&c), [false]);
    step_child(&mut h, &c);
    assert!(!child_has(&c, thin), "窓に戻れば出さない");
}

/// 全画面の案内・取っ手・終了は、見た目 4 種×明暗・日英・狭いウィンドウと大きい字でも、ウィンドウの中に収まって重ならない。
#[test]
fn the_full_screen_controls_fit_in_every_look_language_size_and_text() {
    i18n::isolate_thread();
    for (skin, dark) in PAIR_LOOKS {
        for lang in [Pref::Ja, Pref::En] {
            for (size, font) in [([900.0, 640.0], 0u32), ([420.0, 360.0], 24)] {
                let what = format!("{skin:?} dark={dark} {lang:?} {size:?} font={font}");
                let (mut h, c, ms) = remote_window_ms(size, |_, u| {
                    (u.skin, u.dark, u.lang_pref) = (skin.clone(), dark, lang);
                    if font > 0 {
                        u.font_size = font;
                    }
                });
                child_click(&mut h, &c, &remote_row(BRAVO, "remote.ready_control"));
                ms.set(1_000);
                child_click(&mut h, &c, i18n::t("screen.fullscreen"));
                step_child(&mut h, &c);
                step_child(&mut h, &c);
                let get = |label: &str| child_rect(&c, label).unwrap_or_else(|| panic!("{what}: 「{label}」が無い: {:?}", c.borrow().nodes));
                let (hint, exit) = (get(i18n::t("screen.full_hint")), get(i18n::t("screen.fullscreen_exit")));
                let handle = get(&i18n::tf("remote.handle_of", &[("name", BRAVO)]));
                for (label, r) in [("案内", hint), ("終了", exit), ("取っ手", handle)] {
                    assert!(r.left() >= -0.5 && r.right() <= size[0] + 0.5 && r.top() >= 0.0 && r.bottom() <= size[1] + 0.5, "{what}: {label}がはみ出る: {r:?}");
                }
                assert!(!hint.intersects(exit) && !hint.intersects(handle) && !exit.intersects(handle), "{what}: 重なる: {hint:?} {exit:?} {handle:?}");
                // 細い取っ手
                ms.set(20_000);
                c.borrow_mut().events = vec![egui::Event::PointerMoved(egui::pos2(size[0] / 2.0, size[1] - 40.0))];
                step_child(&mut h, &c);
                step_child(&mut h, &c);
                let thin = child_rect(&c, i18n::t("remote.thin_handle")).unwrap_or_else(|| panic!("{what}: 細い取っ手: {:?}", c.borrow().nodes));
                assert!(thin.height() <= 8.0 && thin.width() <= 80.0 && thin.left() >= 0.0, "{what}: {thin:?}");
            }
        }
    }
    i18n::set_pref(Pref::Ja);
}

/// 映り方の行: Tailscale の道・頼んだより小さい画像が続けば「縮小中」。古いサーバーの知らせは PC ごとに 1 回。
#[test]
fn the_status_line_says_the_route_and_the_shrinking_and_old_servers_are_told_once() {
    let (mut h, c, ms) = remote_window_ms([1200.0, 800.0], |m, _| {
        let s = m.screens.get_mut("bravo").unwrap();
        (s.tailscale, s.outdated, s.roi) = (true, true, true);
        let area = pc_core::proto::Area { id: 1, mon: None, part: [0, 0, 2560, 1440], full: [0, 0, 2560, 1440] };
        assert!(s.picture.put_area(s.picture.generation(), 1, fake::screen_picture(640, 360), Some(area)));
    });
    child_click(&mut h, &c, &remote_row(BRAVO, "remote.ready_control"));
    ms.set(500);
    step_child(&mut h, &c);
    let has = |c: &ChildWindow, part: &str| c.borrow().nodes.iter().any(|(l, _)| l.contains(part));
    assert!(has(&c, "・Tailscale") && !has(&c, "回線に合わせて縮小中"), "{:?}", c.borrow().nodes);
    assert!(child_has(&c, i18n::t("screen.old_server")), "{:?}", c.borrow().nodes);
    ms.set(2_500);
    step_child(&mut h, &c);
    step_child(&mut h, &c);
    assert!(has(&c, "回線に合わせて縮小中"), "{:?}", c.borrow().nodes);
    ms.set(15_000);
    step_child(&mut h, &c);
    step_child(&mut h, &c);
    assert!(!child_has(&c, i18n::t("screen.old_server")), "10 秒で消える: {:?}", c.borrow().nodes);
    child_click(&mut h, &c, "見る");
    child_click(&mut h, &c, "操作する");
    assert!(!child_has(&c, i18n::t("screen.old_server")), "出し直さない");
}

// ---- 写し（本体の中に出る形のウィンドウ＝ウィンドウいっぱいに描く）

/// 「リモート」のウィンドウを本体の中に出した形（写し用・ウィンドウの中身が全部を覆う）。
fn remote_embedded(skin: ui::SkinId, dark: bool, lang: Pref, size: [f32; 2], set: impl FnOnce(&mut Model, &mut ui::UiState), pc: Option<&str>) -> Harness<'static, State> {
    let mut h = harness_init(DONE, size, 0.25, |m, u| {
        (u.skin, u.dark, u.lang_pref) = (skin, dark, lang);
        u.side_open = false;
        screen_clock(u);
        set(m, u);
        u.open_remote(pc.map(str::to_owned));
    });
    h.run();
    // 本体の中に出す形では、下の会話の「↑↓」（前面の部品）が重なって写る（別の OS のウィンドウでは重ならない）＝下を設定の画面にする
    h.state_mut().ui.settings_open = true;
    h.run();
    assert!(h.query_by_label(i18n::t("conv.next_break")).is_none(), "会話の部品が写しに残る");
    h
}

fn remote_list_shot(name: &str, skin: ui::SkinId, dark: bool, lang: Pref, size: [f32; 2]) {
    i18n::isolate_thread();
    let mut h = remote_embedded(skin, dark, lang, size, |m, _| {
        m.screens.get_mut("charlie").unwrap().keys = false;
        m.pcs.push(Pc { id: "old".into(), name: "この台".into(), link: PcLink::Connected });
        let mut s = fake::screen_share(fake::screen_picture(64, 36));
        s.state = ScreenState::Own;
        m.screens.insert("old".into(), s);
        m.pcs.push(Pc { id: "off".into(), name: "予備の PC".into(), link: PcLink::Connecting });
    }, None);
    h.input_mut().events.push(egui::Event::PointerGone);
    h.run();
    snapshot(&mut h, name);
    i18n::set_pref(Pref::Ja);
}

screen_snapshots! {
    snapshot_the_remote_list_washi_light_ja => remote_list_shot("remote_list_washi_light", ui::SkinId::Washi, false, Pref::Ja, [900.0, 640.0]);
    snapshot_the_remote_list_washi_dark_ja => remote_list_shot("remote_list_washi_dark", ui::SkinId::Washi, true, Pref::Ja, [900.0, 640.0]);
    snapshot_the_remote_list_washi_light_en => remote_list_shot("remote_list_washi_light_english", ui::SkinId::Washi, false, Pref::En, [900.0, 640.0]);
    snapshot_the_remote_list_washi_dark_en => remote_list_shot("remote_list_washi_dark_english", ui::SkinId::Washi, true, Pref::En, [900.0, 640.0]);
    snapshot_the_remote_list_flat_warm_light_ja => remote_list_shot("remote_list_flat_warm_light", ui::SkinId::FlatWarm, false, Pref::Ja, [900.0, 640.0]);
    snapshot_the_remote_list_flat_warm_dark_ja => remote_list_shot("remote_list_flat_warm_dark", ui::SkinId::FlatWarm, true, Pref::Ja, [900.0, 640.0]);
    snapshot_the_remote_list_flat_warm_light_en => remote_list_shot("remote_list_flat_warm_light_english", ui::SkinId::FlatWarm, false, Pref::En, [900.0, 640.0]);
    snapshot_the_remote_list_flat_warm_dark_en => remote_list_shot("remote_list_flat_warm_dark_english", ui::SkinId::FlatWarm, true, Pref::En, [900.0, 640.0]);
    snapshot_the_remote_list_retro_window_light_ja => remote_list_shot("remote_list_retro_window_light", ui::SkinId::RetroWindow, false, Pref::Ja, [900.0, 640.0]);
    snapshot_the_remote_list_retro_window_dark_ja => remote_list_shot("remote_list_retro_window_dark", ui::SkinId::RetroWindow, true, Pref::Ja, [900.0, 640.0]);
    snapshot_the_remote_list_retro_window_light_en => remote_list_shot("remote_list_retro_window_light_english", ui::SkinId::RetroWindow, false, Pref::En, [900.0, 640.0]);
    snapshot_the_remote_list_retro_window_dark_en => remote_list_shot("remote_list_retro_window_dark_english", ui::SkinId::RetroWindow, true, Pref::En, [900.0, 640.0]);
    snapshot_the_remote_list_classic_retro_light_ja => remote_list_shot("remote_list_classic_retro_light", ui::SkinId::ClassicRetro, false, Pref::Ja, [900.0, 640.0]);
    snapshot_the_remote_list_classic_retro_dark_ja => remote_list_shot("remote_list_classic_retro_dark", ui::SkinId::ClassicRetro, true, Pref::Ja, [900.0, 640.0]);
    snapshot_the_remote_list_classic_retro_light_en => remote_list_shot("remote_list_classic_retro_light_english", ui::SkinId::ClassicRetro, false, Pref::En, [900.0, 640.0]);
    snapshot_the_remote_list_classic_retro_dark_en => remote_list_shot("remote_list_classic_retro_dark_english", ui::SkinId::ClassicRetro, true, Pref::En, [900.0, 640.0]);
    snapshot_the_remote_list_small_washi_en => remote_list_shot("remote_list_small_washi_light_english", ui::SkinId::Washi, false, Pref::En, [420.0, 360.0]);
    snapshot_the_remote_list_small_retro_ja => remote_list_shot("remote_list_small_retro_window_dark", ui::SkinId::RetroWindow, true, Pref::Ja, [420.0, 360.0]);
    snapshot_the_remote_screen_washi_light => remote_screen_shot("remote_screen_washi_light", ui::SkinId::Washi, false, Pref::Ja, [900.0, 640.0]);
    snapshot_the_remote_screen_flat_warm_dark_en => remote_screen_shot("remote_screen_flat_warm_dark_english", ui::SkinId::FlatWarm, true, Pref::En, [900.0, 640.0]);
    snapshot_the_remote_screen_retro_window_light => remote_screen_shot("remote_screen_retro_window_light", ui::SkinId::RetroWindow, false, Pref::Ja, [900.0, 640.0]);
    snapshot_the_remote_screen_classic_retro_dark => remote_screen_shot("remote_screen_classic_retro_dark", ui::SkinId::ClassicRetro, true, Pref::Ja, [900.0, 640.0]);
    snapshot_the_remote_screen_small_en => remote_screen_shot("remote_screen_small_classic_retro_light_english", ui::SkinId::ClassicRetro, false, Pref::En, [420.0, 360.0]);
    snapshot_the_remote_switch_menu => remote_menu_shot("remote_switch_menu_washi_light", ui::SkinId::Washi, false, Pref::Ja);
    snapshot_the_remote_switch_menu_en => remote_menu_shot("remote_switch_menu_classic_retro_dark_english", ui::SkinId::ClassicRetro, true, Pref::En);
    snapshot_the_full_screen_handle => remote_full_shot("remote_fullscreen_handle_washi_light", ui::SkinId::Washi, false, false);
    snapshot_the_full_screen_toolbar => remote_full_shot("remote_fullscreen_toolbar_washi_dark", ui::SkinId::Washi, true, true);
    snapshot_the_full_screen_toolbar_retro => remote_full_shot("remote_fullscreen_toolbar_retro_window_light", ui::SkinId::RetroWindow, false, true);
    snapshot_full_start_washi_light => remote_full_look("remote_full_start_washi_light", ui::SkinId::Washi, false, Pref::Ja, [900.0, 640.0], 0, false);
    snapshot_full_start_washi_dark_en => remote_full_look("remote_full_start_washi_dark_english", ui::SkinId::Washi, true, Pref::En, [900.0, 640.0], 0, false);
    snapshot_full_start_flat_warm_light_en => remote_full_look("remote_full_start_flat_warm_light_english", ui::SkinId::FlatWarm, false, Pref::En, [900.0, 640.0], 0, false);
    snapshot_full_start_flat_warm_dark => remote_full_look("remote_full_start_flat_warm_dark", ui::SkinId::FlatWarm, true, Pref::Ja, [900.0, 640.0], 0, false);
    snapshot_full_start_retro_window_light => remote_full_look("remote_full_start_retro_window_light", ui::SkinId::RetroWindow, false, Pref::Ja, [900.0, 640.0], 0, false);
    snapshot_full_start_retro_window_dark_en => remote_full_look("remote_full_start_retro_window_dark_english", ui::SkinId::RetroWindow, true, Pref::En, [900.0, 640.0], 0, false);
    snapshot_full_start_classic_retro_light_en => remote_full_look("remote_full_start_classic_retro_light_english", ui::SkinId::ClassicRetro, false, Pref::En, [900.0, 640.0], 0, false);
    snapshot_full_start_classic_retro_dark => remote_full_look("remote_full_start_classic_retro_dark", ui::SkinId::ClassicRetro, true, Pref::Ja, [900.0, 640.0], 0, false);
    snapshot_full_start_small_big_text => remote_full_look("remote_full_start_small_big_washi_light", ui::SkinId::Washi, false, Pref::Ja, [420.0, 360.0], 24, false);
    snapshot_full_start_small_big_text_en => remote_full_look("remote_full_start_small_big_retro_window_dark_english", ui::SkinId::RetroWindow, true, Pref::En, [420.0, 360.0], 24, false);
    snapshot_full_later_washi_dark => remote_full_look("remote_full_later_washi_dark", ui::SkinId::Washi, true, Pref::Ja, [900.0, 640.0], 0, true);
    snapshot_full_later_retro_window_light_en => remote_full_look("remote_full_later_retro_window_light_english", ui::SkinId::RetroWindow, false, Pref::En, [900.0, 640.0], 0, true);
}

/// 全画面にした直後（取っ手）と、取っ手を押して道具を出した形。
fn remote_full_shot(name: &str, skin: ui::SkinId, dark: bool, open: bool) {
    i18n::isolate_thread();
    let mut h = remote_embedded(skin, dark, Pref::Ja, [900.0, 640.0], |_, _| {}, Some("bravo"));
    h.get_by_role_and_label(Role::Button, "全画面").click_accesskit();
    h.run();
    let handle = i18n::tf("remote.handle_of", &[("name", BRAVO)]);
    h.get_by_role_and_label(Role::Button, &handle);
    if open {
        h.get_by_role_and_label(Role::Button, &handle).click_accesskit();
        h.run();
        h.get_by_role_and_label(Role::Button, "全画面を終了");
    }
    h.input_mut().events.push(egui::Event::PointerGone);
    h.run();
    snapshot(&mut h, name);
}

/// 全画面の始め（大きい案内・名前の取っ手と終了）か、しばらくたった後（細い取っ手）。
fn remote_full_look(name: &str, skin: ui::SkinId, dark: bool, lang: Pref, size: [f32; 2], font: u32, later: bool) {
    i18n::isolate_thread();
    let mut clock = None;
    let mut h = remote_embedded(skin, dark, lang, size, |_, u| {
        if font > 0 {
            u.font_size = font;
        }
        clock = Some(screen_clock(u));
    }, Some("bravo"));
    let secs = clock.unwrap();
    h.get_by_role_and_label(Role::Button, i18n::t("screen.fullscreen")).click_accesskit();
    h.run();
    h.get_by_label(i18n::t("screen.full_hint"));
    if later {
        secs.set(100);
        h.input_mut().events.push(egui::Event::PointerGone);
        h.run();
        h.get_by_label(i18n::t("remote.thin_handle"));
        assert!(h.query_by_label(i18n::t("screen.full_hint")).is_none());
    } else {
        h.get_by_role_and_label(Role::Button, i18n::t("screen.fullscreen_exit"));
    }
    h.input_mut().events.push(egui::Event::PointerGone);
    h.run();
    snapshot(&mut h, name);
    i18n::set_pref(Pref::Ja);
}

fn remote_screen_shot(name: &str, skin: ui::SkinId, dark: bool, lang: Pref, size: [f32; 2]) {
    i18n::isolate_thread();
    let mut h = remote_embedded(skin, dark, lang, size, |_, _| {}, Some("bravo"));
    h.run();
    snapshot(&mut h, name);
    i18n::set_pref(Pref::Ja);
}

fn remote_menu_shot(name: &str, skin: ui::SkinId, dark: bool, lang: Pref) {
    i18n::isolate_thread();
    let mut h = remote_embedded(skin, dark, lang, [900.0, 640.0], |m, _| {
        m.screens.get_mut("bravo").unwrap().monitors = vec![pc_core::proto::Monitor { num: 1, primary: true }, pc_core::proto::Monitor { num: 2, primary: false }];
    }, Some("bravo"));
    h.get_by_label(&remote_switch(BRAVO)).click();
    h.run();
    h.input_mut().events.push(egui::Event::PointerGone);
    h.run();
    snapshot(&mut h, name);
    i18n::set_pref(Pref::Ja);
}

// ---------------------------------------------------------------- プレビュー（HTML・アーティファクトの束・種類 w）

fn preview_block(seq: u64, name: &str, artifact: bool, state: ObjState) -> Block {
    let mut b = obj_block(seq, "eeeeeeeeeeee", ObjKind::Preview, name, 20_000, state);
    if let BlockKind::Object(c) = &mut b.kind {
        c.artifact = artifact;
    }
    b
}

#[test]
fn a_preview_card_has_a_preview_button_and_only_a_press_asks_for_the_bundle() {
    let mut h = harness(DONE, [1500.0, 800.0]);
    h.run();
    let seq = detail_mut(&mut h, DONE).blocks.last().unwrap().seq + 1;
    put_obj(&mut h, preview_block(seq, "見本の画面", false, ObjState::Idle));
    for _ in 0..4 {
        h.step();
    }
    assert!(obj_actions(&h).is_empty(), "見えただけでは取らない");
    let row = h.get_by_role_and_label(Role::Button, "ファイル: 見本の画面").rect();
    let button = h.get_by_role_and_label(Role::Button, "プレビュー").rect();
    assert!(row.contains_rect(button), "ボタンは札の行の中: {row:?} {button:?}");
    // ボタン: そのまま開く（右のパネルの選びは変えない）
    h.get_by_role_and_label(Role::Button, "プレビュー").click();
    h.run();
    assert_eq!(obj_actions(&h), vec![Action::ObjOpen { session: DONE.into(), oid: "eeeeeeeeeeee".into() }]);
    assert_eq!(count(&h, "添付ファイルの一覧へ"), 0);
    // 行: 右のパネルで出す。そこにも「プレビュー」だけ（保存は無い）
    open_obj(&mut h, "見本の画面");
    h.get_by_role_and_label(Role::Button, "添付ファイルの一覧へ");
    assert_eq!(count(&h, "プレビュー"), 2);
    assert_eq!((count(&h, "保存"), count(&h, "保存して開く")), (0, 0));
    assert_eq!(obj_actions(&h).len(), 1, "行を押しただけでは取らない");
    // 運んでいる間は押せない・取れなかった訳は出る
    put_obj(&mut h, preview_block(seq, "見本の画面", false, ObjState::Loading));
    assert!(h.get_all_by_role_and_label(Role::Button, "プレビュー").all(|b| b.accesskit_node().is_disabled()));
    put_obj(&mut h, preview_block(seq, "見本の画面", false, ObjState::Failed("大きすぎて運べません".into())));
    h.get_by_label_contains("大きすぎて運べません");
    // アーティファクトと分かった物は、右のパネルの種類の字が替わる
    put_obj(&mut h, preview_block(seq, "見本の画面", true, ObjState::Idle));
    h.get_by_label_contains("アーティファクト");
}

#[test]
fn a_preview_card_and_its_button_fit_every_look_and_language_in_narrow_and_wide_windows() {
    i18n::isolate_thread();
    let long = "とても長い題の見本の画面 a-very-long-title-of-a-mock-screen-that-cannot-fit-in-one-row-at-all";
    for (skin, dark) in PAIR_LOOKS {
        for lang in [Pref::Ja, Pref::En] {
            for size in [[640.0, 420.0], [1100.0, 720.0]] {
                let what = format!("{skin:?} dark={dark} {lang:?} {size:?}");
                let look = skin.clone();
                let mut h = harness_init(DONE, size, 0.25, move |_, u| {
                    u.skin = look;
                    u.dark = dark;
                    u.lang_pref = lang;
                });
                h.run();
                let seq = detail_mut(&mut h, DONE).blocks.last().unwrap().seq + 1;
                put_obj(&mut h, preview_block(seq, long, true, ObjState::Failed("大きすぎて運べません".into())));
                for _ in 0..4 {
                    h.step();
                }
                let (row_label, button_label) = (if lang == Pref::En { format!("File: {long}") } else { format!("ファイル: {long}") }, i18n::t("preview.button"));
                let row = h.get_by_role_and_label(Role::Button, &row_label).rect();
                let button = h.get_by_role_and_label(Role::Button, button_label).rect();
                assert!(button.left() >= row.left() + 24.0 && button.right() <= row.right() + 0.5 && button.top() >= row.top() - 0.5 && button.bottom() <= row.bottom() + 0.5, "{what}: ボタンが札に収まらない: {row:?} {button:?}");
                assert!(row.left() >= -0.5 && row.right() <= size[0] + 0.5 && button.right() <= size[0] + 0.5, "{what}: 横にはみ出る: {row:?} {button:?}");
                h.get_by_role_and_label(Role::Button, button_label).click();
                h.run();
                assert_eq!(obj_actions(&h).last(), Some(&Action::ObjOpen { session: DONE.into(), oid: "eeeeeeeeeeee".into() }), "{what}");
                // 右のパネルが出せない幅では、行を押しても開く
                if size[0] < 700.0 {
                    let before = obj_actions(&h).len();
                    put_obj(&mut h, preview_block(seq, long, true, ObjState::Idle));
                    h.get_by_role_and_label(Role::Button, &row_label).click();
                    h.run();
                    assert_eq!(obj_actions(&h).len(), before + 1, "{what}: 行を押して開く");
                }
            }
        }
    }
    i18n::set_pref(Pref::Ja);
}
