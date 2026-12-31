//! アプリ PC 版の入り口（eframe・glow）。登録した PC があれば本物のサーバーへつなぎ（bridge）、まだ1つも無ければ、自分用のビルドは見本の偽のデータ（fake.rs）で動き、
//! 公開のビルドは見本を出さず「はじめに」の画面を出す（登録が読めない時は偽のデータにせず、帯で訳を言う）。
//! 画面の中身は `ui::show`（ui/ の下）。ここで書き換えてよいのは `TemotoApp::ui` の描く所だけ（`drive` の呼びは残す）。
//! `tact.exe --import`: 標準入力から登録の塊を1行読んで取り込む（ウィンドウは開かない）。
//! `tact.exe --enroll-dry`: 自分の台の自動登録を試しの形（鍵を作らず・書かず）で1回回し、見つけた台と結果を出す（ウィンドウは開かない）。
//! `tact.exe --version`: 版・組みの種類・git の番号・組んだ日時を1行（ウィンドウは開かない・publish.sh が読む）。
//! `tact.exe --update-check`: 配布サーバーの版を見て1行（入れない・ウィンドウは開かない）。
//! `tact.exe --store-check`: 登録の件数・連携キーを開けた件数・自動登録が要るかを1行（読むだけ・ウィンドウは開かない・`bridge::import::check`）。
//! `tact.exe --remote [PC の名前か id]`: 「リモート」のウィンドウを出して起こす。もう動いていれば、そのウィンドウを出させてすぐ終わる（`bridge::single`）。
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use app::bridge::{self, Bridge, notify::WinToaster};
use app::enroll::{Enroller, Job, Setup};
use app::pairing::{self, FirstStart, Pairing};
use app::update::{Ready, Updater};
use app::{fake, model::Model, notify_gate::GatedToaster, ui};
use eframe::egui;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

fn main() -> eframe::Result<()> {
    if std::env::args().nth(1).as_deref() == Some("--import") {
        std::process::exit(bridge::import::run_default());
    }
    if std::env::args().nth(1).as_deref() == Some("--enroll-dry") {
        std::process::exit(app::enroll::dry_run_cli());
    }
    if std::env::args().nth(1).as_deref() == Some("--version") {
        println!("{}", app::update::version_line());
        return Ok(());
    }
    if std::env::args().nth(1).as_deref() == Some("--update-check") {
        std::process::exit(app::update::check_cli());
    }
    if std::env::args().nth(1).as_deref() == Some("--store-check") {
        std::process::exit(bridge::import::check_default());
    }
    // 同時に1つだけ（2つ目はすぐ終わる・`--remote` があれば1つ目へ頼んでから）
    let remote = bridge::single::remote_arg(std::env::args_os().skip(1));
    let Some(single) = bridge::single::acquire(bridge::single::MUTEX_NAME) else {
        if let Some(target) = &remote {
            bridge::single::send_remote(bridge::single::MUTEX_NAME, app::consts::data_dir().as_deref(), target.as_deref());
        }
        return Ok(());
    };
    if let Some(dir) = app::consts::data_dir() {
        app::crash::install(dir);
    }
    // 2つ目の `--remote` を受ける鈴（起動の途中に鳴らされても取りこぼさないよう、先に作る）
    let bell = bridge::single::Bell::create(&bridge::single::bell_name(bridge::single::MUTEX_NAME));
    // 端末の言葉（Windows の表示言語）を教える（設定の「言葉」が「端末に合わせる」の時の元・設定は UiState が読んで全体の旗へ入れる）
    pc_core::i18n::set_system(app::syslang::detect());
    let initial = app::settings_store::default_path().map(|p| app::settings_store::load(&p)).unwrap_or_default();
    let retro_chrome = ui::prefers_retro_chrome(&initial);
    let mut viewport = egui::ViewportBuilder::default().with_inner_size([1280.0, 800.0]).with_min_inner_size([MIN_WINDOW_W, MIN_WINDOW_H]).with_title("Wa-Ai").with_decorations(!retro_chrome);
    if let Some(icon) = window_icon() {
        viewport = viewport.with_icon(icon); // ウィンドウ・タスクバーのアイコン（exe に埋めた物は build.rs）
    }
    let options = eframe::NativeOptions { viewport, renderer: eframe::Renderer::Glow, ..Default::default() };
    // 更新を入れた時に、開き直す exe の道
    let restart: Arc<Mutex<Option<Restart>>> = Arc::default();
    let slot = restart.clone();
    let done = eframe::run_native("tact", options, Box::new(move |cc| Ok(Box::new(TemotoApp::new(cc, slot).boot(bell, app::consts::data_dir(), remote)))));
    // 同時に1つの印を手放してから、新しい exe を開く
    drop(single);
    if let Some((exe, remote_open)) = restart.lock().ok().and_then(|mut r| r.take()) {
        if let Err(e) = std::process::Command::new(&exe).args(bridge::single::restart_args(std::env::args_os().skip(1), remote_open)).spawn() {
            eprintln!("更新の後の開き直し: {e}");
        }
    }
    done
}

/// 更新を入れた後に開き直す物: exe の道と、「リモート」のウィンドウが開いていたか。
type Restart = (PathBuf, bool);

/// ウィンドウの最小の大きさ（点）。これより小さくすると左の一覧・状態欄が潰れて読めない。
const MIN_WINDOW_W: f32 = 640.0;
const MIN_WINDOW_H: f32 = 420.0;

/// ウィンドウのアイコン（tact-icon/make-icons.mjs が作る assets/tact-256.png）。読めなければ None（既定のアイコンのまま）。
fn window_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory(include_bytes!("../assets/tact-256.png")).ok()?.into_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData { rgba: img.into_raw(), width, height })
}

struct TemotoApp {
    model: Model,
    ui: ui::UiState,
    /// 登録した PC へつなぐ所（登録が無ければ None＝偽のデータ）。
    bridge: Option<Bridge>,
    /// 自分の台の自動登録（裏で1回・設定の「台を探す」のボタン）。
    enroller: Enroller,
    /// 起動の時の自動の登録をもう始めたか（最初の1コマで1回だけ）。
    enroll_booted: bool,
    /// 「はじめに」と設定の「連携」の裏の仕事（スマホの QR・様子の確かめ）。
    pairing: Pairing,
    wake: Arc<dyn Fn() + Send + Sync>,
    /// 画面共有の相手の矢印が動いた時の描き直し（まとめて・`open` が入れる）。
    cursor_wake: Option<Arc<dyn Fn() + Send + Sync>>,
    toaster: Arc<GatedToaster>,
    /// PC のターミナルを開く前の本人の確かめ（Windows Hello）の答え待ち。
    hello: Option<app::hello::HelloJob>,
    /// OS のウィンドウの帯に最後に当てた色（変わった時だけ当て直す・`app::dwm`）。
    caption_applied: Option<app::dwm::Caption>,
    /// 本体のウィンドウに吸い付き（ウィンドウの縁を寄せる）を入れたか（最初の 1 コマで 1 回）。
    snap_installed: bool,
    /// 更新を配布サーバーから取りに来る所（配布サーバーが無い・道が分からない時は None）。
    updater: Option<Updater>,
    /// 取って確かめた、まだ入れていない版。
    update: Option<Ready>,
    /// 更新を入れた後に開き直す物（`main` が読む）。
    restart: Arc<Mutex<Option<Restart>>>,
    /// ウィンドウが見えない間の回し方。
    hidden_drive: app::hidden_drive::HiddenDrive,
    /// 2つ目の起動の `--remote`（行き先）。
    remote_rx: Option<std::sync::mpsc::Receiver<Option<String>>>,
}

impl TemotoApp {
    /// 起動の引数の `--remote` を出させ、2つ目の起動の頼み（`bell`）を聞く。`dir`＝行き先を書いたファイルの置き場。
    fn boot(mut self, bell: Option<bridge::single::Bell>, dir: Option<PathBuf>, remote: Option<Option<String>>) -> Self {
        self.remote_rx = bell.map(|b| bridge::single::listen(b, dir, self.wake.clone()));
        if let Some(target) = remote {
            self.ui.open_remote(target);
        }
        self
    }

    fn new(cc: &eframe::CreationContext<'_>, restart: Arc<Mutex<Option<Restart>>>) -> Self {
        let mut app = Self::open(cc);
        app.restart = restart;
        // 別のウィンドウの起こし方と同じ印を使う（本体が最小化で、そのウィンドウが見えている間はそちらも）
        let flag = app.ui.screen_wake_flag();
        app.cursor_wake = Some(ui::screen_window_wake_soon(cc.egui_ctx.clone(), flag));
        app.set_cursor_wake();
        // 試しの起動（TACT_NO_ENROLL・--no-enroll・別の置き場）は、聞かずには入れ替えない
        let auto = app.ui.auto_update && app.enroller.hold().is_none();
        app.updater = Updater::start(auto, app::consts::data_dir(), app.wake.clone());
        app.ui.can_update = app.updater.is_some();
        app
    }

    fn open(cc: &eframe::CreationContext<'_>) -> Self {
        let ctx = cc.egui_ctx.clone();
        // 本体が最小化で画面共有の別のウィンドウが見えている間は、そのウィンドウの描き直しも頼む（`screen_window_logic`）
        let screen_wake = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let wake = ui::screen_window_wake(ctx, screen_wake.clone());
        app::winpos::set_wake(wake.clone()); // 外へ出したウィンドウを動かし終わった時に描き直す
        // 設定（見た目・送るキー・通知・字）を先に読む。通知の入り切りは旗で、トーストを出す担当を包んで効かせる
        let mut ui_state = ui::UiState::new(None);
        ui_state.attach_settings();
        ui_state.set_build_full();
        ui_state.crash_text = app::consts::data_dir().map(|d| app::crash::read(&d)).unwrap_or_default();
        ui_state.set_screen_wake_flag(screen_wake);
        // 画面共有の直接入力（低水準キーボードフックは操作している間だけ付ける）
        ui_state.set_raw_keys(app::rawkeys::RawKeys::system(wake.clone()));
        // 字は設定を読んだ後に1回だけ入れる（選んだ字があれば、既定の字と二度読みしない）
        ui_state.install_fonts(&cc.egui_ctx);
        // 指とマウスの見分けは、最初の 1 コマの前に入れる（最初の指の事象を egui に覚えさせない）
        app::pointer::TouchInput::install(&cc.egui_ctx);
        // 会話のウィンドウを Wa-Ai の外へ出した時のウィンドウも、本体と同じアイコン
        if let Some(icon) = window_icon() {
            ui_state.set_float_icon(icon);
        }
        let toaster = Arc::new(GatedToaster::new(Arc::new(WinToaster), ui_state.notify_flag()));
        match Bridge::from_store(wake.clone(), toaster.clone()) {
            Ok(Some(mut b)) => {
                // 並んだ文（後で送る）を、前の起動の分から戻し・以後は変わるたびに settings.json の隣へ書く
                if let Some(p) = app::settings_store::default_path() {
                    b.attach_queue(app::queue_store::path_beside(&p));
                }
                let _ = bridge::notify::register_aumid(); // トーストの名前（HKCU・あれば何もしない）
                return Self::with(Model::default(), ui_state, Some(b), wake, toaster);
            }
            // 登録がまだ1つも無い（初めて起動した）＝公開のビルドは「はじめに」の画面・自分用は見本の偽のデータで動く
            Ok(None) => {
                if let FirstStart::Welcome = pairing::first_start(cfg!(flavor = "public")) {
                    let mut b = Bridge::new(Vec::new(), wake.clone(), toaster.clone());
                    // 置き場を持たせる＝連携で増えた PC をそのまま足せる（開けなければ次の起動でつなぐ）
                    match app::consts::open_pc_store() {
                        Ok(s) => b.set_store(s),
                        Err(e) => eprintln!("登録の置き場: {e}"),
                    }
                    if let Some(p) = app::settings_store::default_path() {
                        b.attach_queue(app::queue_store::path_beside(&p));
                    }
                    let _ = bridge::notify::register_aumid();
                    ui_state.welcome_open = true;
                    return Self::with(Model::default(), ui_state, Some(b), wake, toaster);
                }
            }
            // 登録が読めない: 偽のデータで黙って動かない。PC 0 台の本物の形で立ち上げ、帯で「登録が読めません: <訳>」と言う
            Err(why) => {
                eprintln!("登録が読めません: {why}");
                let b = Bridge::boot_failed(wake.clone(), toaster.clone(), why);
                return Self::with(Model::default(), ui_state, Some(b), wake, toaster);
            }
        }
        let now_ms = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
        let model = fake::model(now_ms);
        if ui_state.selected().is_none_or(|id| model.session(id).is_none()) {
            ui_state.select(fake::BIG_SESSION.to_owned());
        }
        Self::with(model, ui_state, None, wake, toaster)
    }

    fn with(model: Model, mut ui: ui::UiState, bridge: Option<Bridge>, wake: Arc<dyn Fn() + Send + Sync>, toaster: Arc<GatedToaster>) -> Self {
        let enroller = Enroller::new(Setup::system(), wake.clone());
        ui.pairing.own_id = pc_core::enroll::host_id_of(&enroller.setup().hostname);
        let pairing = Pairing::new(enroller.setup().local.clone(), Arc::new(app::tailscale::connected), wake.clone());
        Self { model, ui, bridge, enroller, enroll_booted: false, pairing, wake, cursor_wake: None, toaster, hello: None, caption_applied: None, snap_installed: false, updater: None, update: None, restart: Arc::default(), hidden_drive: Default::default(), remote_rx: None }
    }

    /// つなぎに矢印の描き直し方を渡す（`bridge` を作り直した時も）。
    fn set_cursor_wake(&mut self) {
        if let (Some(b), Some(w)) = (&mut self.bridge, &self.cursor_wake) {
            b.set_cursor_wake(w.clone());
        }
    }

    /// 更新: 取れた版を画面へ知らせ、押されたら（聞かずに入れる設定の起動の時はすぐ）入れ替えてウィンドウを閉じる。
    /// この起動で打った字や、閉じると消える物がある時は、聞かずには閉じず、知らせを出すだけにする。
    fn drive_update(&mut self, ctx: &egui::Context) {
        let Some(updater) = &self.updater else { return };
        let mut apply = self.ui.take_update_request();
        if let Some(ready) = updater.poll() {
            apply |= ready.auto && !self.ui.has_unsent_text() && updater.mark_tried(&ready);
            self.ui.update_ready = Some(ready.info.name.clone());
            self.update = Some(ready);
            ctx.request_repaint();
        }
        let Some(ready) = self.update.as_ref().filter(|_| apply) else { return };
        let applied = updater.apply(ready).map(|exe| exe.to_owned());
        match applied {
            Ok(exe) => {
                if let Ok(mut slot) = self.restart.lock() {
                    *slot = Some((exe, self.ui.screen_window_open()));
                }
                ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Close);
            }
            // 版と知らせは残す＝押せばもう一度試せる（取った物が壊れていれば次の確かめが取り直す）。
            // 聞かずに入れるのは版を受け取った回だけなので、失敗しても繰り返さない
            Err(e) => {
                let why = e.to_string();
                self.say(pc_core::i18n::tf("update.failed", &[("why", &why)]), false);
            }
        }
    }

    /// 自分の台の自動登録: 起動の最初に1回（設定で切れる）・設定のボタンで何度でも。終わったら新しい台をつなぎ、帯で知らせる。
    fn drive_enroll(&mut self, ctx: &egui::Context) {
        if !self.enroll_booted {
            self.enroll_booted = true;
            if self.ui.auto_enroll && self.enroller.hold().is_none() {
                self.enroller.start(self.ui.enroll_declined(), false);
            }
        }
        if self.ui.take_enroll_request() {
            // 試しの起動（TACT_NO_ENROLL・--no-enroll・別の置き場）は本物の連携キーを入れ替えないよう、ボタンでも作らない
            match self.enroller.hold() {
                Some(h) => self.say(h.text().to_owned(), false),
                None => {
                    self.enroller.start(self.ui.enroll_declined(), true);
                }
            }
        }
        let done = self.enroller.poll();
        // 「この PC とつなぐ」の結果は連携の欄の行へ（探した台の要約は出さない）
        let lines = done.as_ref().filter(|d| d.job != Job::ThisPc).map(|d| match &d.result {
            Ok(r) => r.summary(),
            Err(why) => vec![why.clone()],
        });
        let was_busy = self.ui.enroll_busy;
        self.ui.set_enroll_status(self.enroller.busy(), lines);
        if was_busy != self.enroller.busy() {
            ctx.request_repaint(); // 「探しています…」の出入りを描く
        }
        let Some(done) = done else { return };
        if let Some((text, ok)) = pairing::finish(&done, &mut self.ui) {
            if let Ok(report) = &done.result {
                let hosts = report.enrolled_hosts();
                if !hosts.is_empty() {
                    self.ui.enroll_forgive(&hosts);
                    self.renew_connections(&hosts);
                    self.adopt_new_registrations();
                }
            }
            self.say(text, ok);
            return;
        }
        match done.result {
            Ok(report) => {
                let hosts = report.enrolled_hosts();
                if !hosts.is_empty() {
                    self.ui.enroll_forgive(&hosts);
                    self.renew_connections(&hosts);
                    self.adopt_new_registrations();
                }
                if let Some((text, ok)) = report.banner(done.manual) {
                    self.say(text, ok);
                }
            }
            // 登録の置き場が読めない等: 自動の時は黙って記録だけ・ボタンの時は帯で言う
            Err(why) => {
                eprintln!("自動登録: {why}");
                if done.manual {
                    self.say(pc_core::i18n::tf("enroll.search_fail", &[("why", &why)]), false);
                }
            }
        }
    }

    /// 鍵を作り直した PC は、前の鍵の接続を外す（この後の `adopt_new_registrations` が新しい鍵でつなぎ直す）。
    fn renew_connections(&mut self, hosts: &[String]) {
        if let Some(b) = &mut self.bridge {
            b.drop_for_renewal(hosts, &mut self.ui);
        }
    }

    /// 登録が増えたのでつなぐ。まだ1つも無かった（偽のデータで動いていた）時は、本物の形に立ち上げ直す。
    fn adopt_new_registrations(&mut self) {
        if let Some(b) = &mut self.bridge {
            if let Err(why) = b.adopt_registrations() {
                eprintln!("自動登録の後のつなぎ: {why}");
            }
            return;
        }
        match Bridge::from_store(self.wake.clone(), self.toaster.clone()) {
            Ok(Some(mut b)) => {
                if let Some(p) = app::settings_store::default_path() {
                    b.attach_queue(app::queue_store::path_beside(&p));
                }
                let _ = bridge::notify::register_aumid();
                // 偽のデータの会話を外して、本物の一覧へ
                self.ui.drop_sessions_where(|_| true);
                self.model = Model::default();
                self.bridge = Some(b);
                self.set_cursor_wake();
            }
            Ok(None) => {}
            Err(why) => eprintln!("自動登録の後のつなぎ: {why}"),
        }
    }

    /// 帯に1行出す（つなぎが無い間は画面の帯へ直に）。
    fn say(&mut self, text: String, ok: bool) {
        match &mut self.bridge {
            Some(b) => b.say(&mut self.ui, text, ok),
            None => {
                let _ = ok;
                self.ui.notice = Some(text);
            }
        }
    }

    /// 画面が積んだ頼みを送り出し、サーバーから来た物を画面の形へ反映する（登録が無い間は偽のデータへ反映する）。
    fn drive(&mut self, ctx: &egui::Context, seen: bool) {
        self.drive_enroll(ctx);
        let shown = seen && self.ui.pairing_shown();
        if shown {
            // 連携の欄の様子（サーバーを入れた・スマホがつながった）は、何も触らなくても調べ直す
            ctx.request_repaint_after(pairing::PROBE_EVERY);
        }
        if self.pairing.drive(&mut self.ui, &mut self.enroller, shown, std::time::Instant::now()) {
            ctx.request_repaint();
        }
        // 版の入れ替え（閉じて開き直す＝ウィンドウが出る）は、ウィンドウが見えている間だけ
        if seen {
            self.drive_update(ctx);
        }
        // 入力欄のマイクのボタン: フォーカスを置いた後で、Windows の音声入力（Win+H）を呼ぶ（呼べなければ帯で言う）
        if self.ui.take_voice_request() {
            if let Err(why) = app::voice::open_dictation() {
                self.ui.refuse(why);
            }
        }
        // PC のターミナルを開く前の本人の確かめ（Windows Hello・裏のスレッドで待つ・答えは画面へ）。
        // 一度に 1 つ: 走っている間は次の頼みを取らない（答えが来た後に取る・古い答えは画面が捨てる＝`term_verified`）
        if let Some(v) = self.hello.as_ref().and_then(|j| j.poll()) {
            self.hello = None;
            self.ui.term_verified(v);
            ctx.request_repaint();
        }
        if self.hello.is_none() {
            if let Some(msg) = self.ui.take_term_verify() {
                self.hello = Some(app::hello::HelloJob::start(msg, self.wake.clone()));
            }
        }
        // 画面共有の別のウィンドウが見えている PC は、本体を隠しても映し続ける（下の `hidden` は通知・ターミナルのための決めのまま）
        let screen_window = self.ui.screen_window_pc(app::winpos::is_minimized);
        // ウィンドウが PC の一覧を出している間は、本体を隠していても全部の PC へつなぐ
        let screen_list = self.ui.screen_picker_visible(app::winpos::is_minimized);
        let Some(b) = &mut self.bridge else {
            if fake::apply_all(&mut self.model, &mut self.ui) {
                ctx.request_repaint();
            }
            return;
        };
        let now_ms = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
        // 外へ出した会話のウィンドウが見えている間は、本体を最小化しても「隠れた」にしない
        let hidden = self.ui.hidden_for_links(ctx.input(|i| i.viewport().minimized.unwrap_or(false)), app::winpos::is_minimized);
        // PC のターミナルが開いている間は画面のロックを見る（1 秒ごとに回す・ロックされたら PC の端末ごと閉じる）
        let term_open = self.model.term.as_ref().is_some_and(|t| !matches!(t.state, app::model::TermState::Closed(_)));
        // 画面共有を見ている間も、ロックされたら流すのをやめる（起こし直しは見回りが頼む）
        let locked = self.ui.needs_lock_watch(term_open) && app::hello::session_locked();
        if term_open {
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }
        b.set_screen_window(screen_window);
        b.set_screen_list(screen_list);
        let p = b.pump_locked(&mut self.model, &mut self.ui, now_ms, hidden, locked);
        if p.changed {
            ctx.request_repaint();
        }
        if let Some(d) = p.repaint_after {
            ctx.request_repaint_after(d);
        }
    }
}

impl eframe::App for TemotoApp {
    /// 描かれない隙間（125% の DPI で出る右端・下端の筋）を、黒でなくスキンの地の色にする。
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        self.ui.clear_color()
    }

    /// ウィンドウが見えない（最小化した）間は `ui` が呼ばれない＝サーバーの処理はここから回す（`app::hidden_drive`）。
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        while let Some(target) = self.remote_rx.as_ref().and_then(|r| r.try_recv().ok()) {
            self.ui.open_remote(target);
            ctx.request_repaint();
        }
        self.ui.screen_window_logic(ctx);
        if self.hidden_drive.drive_in_logic(ctx) {
            self.drive(ctx, false);
            self.ui.flush_drafts(); // 戻って来た文などを、描かなくても書く（変わった時だけ書く）
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        ui::show(ui, &self.model, &mut self.ui);
        if !self.snap_installed {
            self.snap_installed = true;
            app::winpos::install_snap_for(frame);
            // 画面共有の直接入力は、操作している欄のあるウィンドウが手前の時だけ拾う
            self.ui.set_main_window(app::winpos::main_hwnd());
        }
        // OS のウィンドウの帯の色をスキン・明暗に合わせる（変わった時だけ・Windows 10 などで効かなければ何も起きない）。ウィンドウの様式を替えた直後は数コマ続けて当て直す
        if let Some(c) = self.ui.caption_to_apply(self.caption_applied) {
            app::dwm::apply(frame, c);
            self.caption_applied = Some(c);
            if self.ui.caption_pending() {
                ui.ctx().request_repaint();
            }
        }
        self.drive(ui.ctx(), true);
        self.hidden_drive.drove_in_ui();
    }

    /// ウィンドウを閉じる時: 書きかけの字（入力欄・新しい会話の画面）を、待たずにもう1回書く。
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.ui.flush_drafts();
        self.ui.flush_panes();
    }
}

/// 組み込みの道筋の試験（ウィンドウは開かない・サーバーにも登録にも触らない＝PC が 0 台の橋）。
#[cfg(test)]
mod tests {
    use super::*;
    use eframe::App as _;

    fn app() -> TemotoApp {
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(|| {});
        let toaster = Arc::new(GatedToaster::new(Arc::new(WinToaster), ui::UiState::new(None).notify_flag()));
        let bridge = Bridge::new(Vec::new(), wake.clone(), toaster.clone());
        let mut app = TemotoApp::with(Model::default(), ui::UiState::new(None), Some(bridge), wake, toaster);
        app.enroll_booted = true; // 自動の登録は回さない
        app
    }

    /// 起動の引数の `--remote` はウィンドウを出し、2つ目の起動の頼みは鈴から届いて、次の回にウィンドウを出す。
    #[test]
    fn the_remote_requests_of_both_starts_reach_the_window() {
        let ctx = egui::Context::default();
        let mut frame = eframe::Frame::_new_kittest();
        let frame_of = |app: &mut TemotoApp, ctx: &egui::Context| {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                app::ui::show(ui, &app.model, &mut app.ui);
            });
            out.textures_delta.clear(); // 描かない試験＝画像の差分は捨てる
        };
        app::fonts::install(&ctx);
        // 起動の引数
        let mut first = app().boot(None, None, Some(None));
        frame_of(&mut first, &ctx);
        assert!(first.ui.screen_window_open(), "起動の --remote で窓が出る");
        // 2つ目の起動
        let mutex = format!("Local\\own-tact-test-boot-{}", std::process::id());
        let dir = std::env::temp_dir().join(format!("waai-boot-{}", std::process::id()));
        let bell = bridge::single::Bell::create(&bridge::single::bell_name(&mutex)).expect("鈴");
        let mut app = app().boot(Some(bell), Some(dir.clone()), None);
        let other = egui::Context::default();
        app::fonts::install(&other);
        frame_of(&mut app, &other);
        assert!(!app.ui.screen_window_open(), "頼まれるまでは出ない");
        assert!(bridge::single::send_remote(&mutex, Some(&dir), None));
        let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !app.ui.screen_window_open() && std::time::Instant::now() < end {
            std::thread::sleep(std::time::Duration::from_millis(20));
            app.logic(&other, &mut frame);
            frame_of(&mut app, &other);
        }
        assert!(app.ui.screen_window_open(), "2つ目の起動の --remote が届く");
        let _ = std::fs::remove_dir(&dir);
    }

    /// 「リモート」のウィンドウが PC の一覧を出している間は、橋へそう言う（本体を隠していても全部の PC へつなぐ）。
    #[test]
    fn the_pc_list_of_the_remote_window_is_told_to_the_bridge() {
        let ctx = egui::Context::default();
        app::fonts::install(&ctx);
        let mut app = app().boot(None, None, Some(None));
        let turn = |app: &mut TemotoApp| {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                app::ui::show(ui, &app.model, &mut app.ui);
                app.drive(ui.ctx(), true);
            });
            out.textures_delta.clear();
        };
        turn(&mut app);
        turn(&mut app);
        assert!(app.bridge.as_ref().is_some_and(Bridge::screen_list), "一覧を出している");
        app.ui.open_remote(Some("知らない名前".into()));
        turn(&mut app);
        app.ui = ui::UiState::new(None);
        turn(&mut app);
        assert!(app.bridge.as_ref().is_some_and(|b| !b.screen_list()), "窓が無ければ言わない");
    }
}
