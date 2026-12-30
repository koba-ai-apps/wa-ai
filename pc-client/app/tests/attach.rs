//! 添付（会話へファイル・画像を付けて送る）の試験。
//! - サーバーの試験（`core/tests/peer.py`＝pc-remote の本物の Server を試験の証明書・鍵で 127.0.0.1 に立てる・`PC_REMOTE_INBOX` は使い捨ての置き場）へ
//!   画像とファイルを送り、受け箱に大きさ・中身・sha256 が合って届き、会話へ「添付: <場所>」つきの文が打たれる事。20 MB ちょうどが長い送りでも切れない事。
//!   20 MB を超える物は送る前に断る事。caps に `files` が無いサーバーではボタンが出ない事。**管理者の本物のサーバーにはつながない**。
//! - 画面（egui_kittest）: 貼り付け（画像・ファイル）・ドロップ・ファイル選び・カード・×で外す・進み・失敗でカードが残る・済んだら消える。
//!   本物のクリップボード・キー・ファイル選びのウィンドウには触れない（`Hooks` に偽を入れる）。
//! Python が見つからない台ではサーバーの試験を飛ばす（`PC_CLIENT_TEST_PYTHON`・`PC_CLIENT_REQUIRE_PY=1` で落とす）。サーバーは `PC_CLIENT_PEER_ROOT=<作業場所>/pc-remote`。

use app::bridge::notify::Recorder;
use app::bridge::{Bridge, PcSpec};
use app::model::*;
use app::ui::UiState;
use app::ui::attach::{Hooks, png_of};
use app::{fake, fonts, ui};
use eframe::egui::{self, Color32, ColorImage};
use egui_kittest::{Harness, kittest::{NodeT, Queryable}};
use pc_core::link::LinkConfig;
use pc_core::{proto, tls};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const LID_A: &str = "local_0000000a-0000-4000-8000-00000000000a";
const NOW_MS: i64 = 1_796_871_600_000;

// ---------------------------------------------------------------- 試験のサーバー（bridge.rs と同じ作り）

fn pc_remote_dir() -> PathBuf {
    if let Ok(p) = std::env::var("PC_CLIENT_PEER_ROOT") {
        return PathBuf::from(p).canonicalize().expect("PC_CLIENT_PEER_ROOT の場所");
    }
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../pc-remote").canonicalize().expect("pc-remote の場所")
}

fn python() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("PC_CLIENT_TEST_PYTHON") {
        let p = PathBuf::from(p);
        assert!(p.is_file(), "PC_CLIENT_TEST_PYTHON が python ではない: {}", p.display());
        return Some(p);
    }
    let local = std::env::var("LOCALAPPDATA").ok()?;
    for (dir, prefix) in [("Python", "pythoncore-"), ("Programs/Python", "Python3")] {
        let Ok(rd) = std::fs::read_dir(Path::new(&local).join(dir)) else { continue };
        let mut found: Vec<PathBuf> = rd.flatten().filter(|e| e.file_name().to_string_lossy().starts_with(prefix)).map(|e| e.path().join("python.exe")).filter(|p| p.is_file()).collect();
        found.sort();
        if let Some(p) = found.pop() {
            return Some(p);
        }
    }
    None
}

/// 使い捨ての作業場所（試験が終わったら消す）。
struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Scratch {
        let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let p = std::env::temp_dir().join(format!("tact-attach-test-{tag}-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&p).unwrap();
        Scratch(p)
    }
    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Peer {
    child: Child,
    stdin: Option<ChildStdin>,
    port: u16,
    #[allow(dead_code)]
    out: Receiver<String>,
    err: Arc<Mutex<Vec<u8>>>,
}

impl Peer {
    /// `inbox`＝受け箱の置き場（`PC_REMOTE_INBOX`＝本物の `~/.own/inbox` を使わない）。
    fn spawn(mode: &str, inbox: &Path) -> Option<Peer> {
        let Some(py) = python() else {
            assert!(std::env::var("PC_CLIENT_REQUIRE_PY").is_err(), "Python が見つからない（PC_CLIENT_REQUIRE_PY）");
            eprintln!("SKIP: Python が見つからない＝受け口の試験を飛ばす（PC_CLIENT_TEST_PYTHON で指す）");
            return None;
        };
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/tests/peer.py");
        let mut cmd = Command::new(py);
        cmd.args(["-I", "-X", "utf8"]).arg(script).arg(pc_remote_dir()).arg(mode).env("PYTHONDONTWRITEBYTECODE", "1").env("PC_REMOTE_INBOX", inbox);
        let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().expect("受け口の試験の子を起こせない");
        let stdin = child.stdin.take();
        let err = Arc::new(Mutex::new(Vec::new()));
        let (err2, mut stderr) = (err.clone(), child.stderr.take().unwrap());
        std::thread::spawn(move || {
            use std::io::Read;
            let (mut buf, mut chunk) = (Vec::new(), [0u8; 4096]);
            while let Ok(n) = stderr.read(&mut chunk) {
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&chunk[..n]);
                *err2.lock().unwrap() = buf.clone();
            }
        });
        let stdout = child.stdout.take().unwrap();
        let (tx, out) = channel();
        std::thread::spawn(move || {
            for l in BufReader::new(stdout).lines().map_while(Result::ok) {
                if tx.send(l).is_err() {
                    break;
                }
            }
        });
        let port = out.recv_timeout(Duration::from_secs(30)).expect("番号が来ない").trim().parse().expect("番号");
        Some(Peer { child, stdin, port, out, err })
    }

    fn addr(&self) -> String {
        format!("127.0.0.1:{}", self.port)
    }

    fn kill(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    #[allow(dead_code)]
    fn say(&mut self, line: &str) {
        let s = self.stdin.as_mut().unwrap();
        writeln!(s, "{line}").unwrap();
        s.flush().unwrap();
    }
}

impl Drop for Peer {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!("--- 受け口の記録 ---\n{}", String::from_utf8_lossy(&self.err.lock().unwrap()));
        }
        drop(self.stdin.take());
        let end = Instant::now() + Duration::from_secs(5);
        while Instant::now() < end {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// 長い送りの試験用に、切れたと見る間を 1.5 秒・ping の間を 0.3 秒にする（20 MB の送りは 1.5 秒より長くかかる＝サーバーの返事を読み続けていないと切れる）。
fn spec(addr: &str, tight: bool) -> PcSpec {
    let mut key = [0u8; 32];
    for (i, b) in key.iter_mut().enumerate() {
        *b = i as u8;
    }
    let pin = tls::pin_of_pem_file(pc_remote_dir().join("testdata/test-cert.pem").to_str().unwrap()).unwrap();
    let mut cfg = LinkConfig::new("x7pro", key, pin, vec![addr.to_owned()]);
    cfg.timing.retry_min = Duration::from_millis(200);
    cfg.timing.retry_max = Duration::from_millis(400);
    if tight {
        cfg.timing.idle = Duration::from_millis(1500);
        cfg.timing.ping = Duration::from_millis(300);
    }
    PcSpec { id: "pc-alpha".into(), name: "開発".into(), cfg }
}

struct Rig {
    bridge: Bridge,
    model: Model,
    ui: UiState,
    /// 帯に出た字の控え（成功の帯は次の答えで置き換わるので、途中を見逃さない）。
    seen: Vec<String>,
}

impl Rig {
    fn new(addr: &str, tight: bool) -> Rig {
        let bridge = Bridge::new(vec![spec(addr, tight)], Arc::new(|| {}), Arc::new(Recorder(Mutex::new(vec![]))));
        Rig { bridge, model: Model::default(), ui: UiState::new(None), seen: vec![] }
    }

    fn pump(&mut self) {
        self.bridge.pump(&mut self.model, &mut self.ui, NOW_MS, false);
        if let Some(n) = self.ui.notice.clone() {
            if self.seen.last() != Some(&n) {
                self.seen.push(n);
            }
        }
    }

    fn push(&mut self, a: Action) {
        self.ui.push(a);
        self.pump();
    }

    fn until(&mut self, secs: f64, what: &str, mut pred: impl FnMut(&Rig) -> bool) {
        let end = Instant::now() + Duration::from_secs_f64(secs);
        loop {
            self.pump();
            if pred(self) {
                return;
            }
            assert!(Instant::now() < end, "待ちきれない: {what}\nPC: {:?}\n帯の履歴: {:?}", self.model.pcs, self.seen);
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn connect(&mut self) {
        self.until(15.0, "PC がつながる", |r| r.model.pcs.first().is_some_and(|p| p.link == PcLink::Connected));
        self.until(10.0, "一覧が出る", |r| r.model.sessions.len() == 2);
    }
}

/// 受け箱（`<置き場>/<日付>/<時刻>_<名前>`）に置かれたファイルの一覧（名前・中身）。
fn inbox_files(root: &Path) -> Vec<(String, Vec<u8>)> {
    let mut v = Vec::new();
    let Ok(days) = std::fs::read_dir(root) else { return v };
    for d in days.flatten() {
        if d.file_name().to_string_lossy().starts_with('.') || !d.path().is_dir() {
            continue;
        }
        for f in std::fs::read_dir(d.path()).unwrap().flatten() {
            v.push((f.file_name().to_string_lossy().into_owned(), std::fs::read(f.path()).unwrap()));
        }
    }
    v.sort();
    v
}

fn sha(b: &[u8]) -> String {
    proto::cmd_fend(1, b).split(' ').nth(2).unwrap().to_owned()
}

/// ばらつきのある中身（圧縮や繰り返しで取り違えない）。
fn noise(n: usize, seed: u32) -> Vec<u8> {
    let mut x = seed.wrapping_mul(2_654_435_761).wrapping_add(1);
    (0..n)
        .map(|_| {
            x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (x >> 24) as u8
        })
        .collect()
}

fn noisy_image(w: usize, h: usize) -> ColorImage {
    let raw = noise(w * h * 3, 7);
    ColorImage::from_rgb([w, h], &raw)
}

// ---------------------------------------------------------------- サーバーへ届く

#[test]
fn image_and_file_reach_the_inbox_intact_and_the_conversation_gets_the_paths() {
    let scratch = Scratch::new("inbox");
    let inbox = scratch.path("inbox");
    let Some(_peer) = Peer::spawn("real", &inbox) else { return };
    let mut r = Rig::new(&_peer.addr(), false);
    r.connect();
    assert!(r.model.caps.can_files, "受け口の caps に files（打てる受け口）");
    r.ui.select(LID_A.to_owned());
    r.pump();

    let png = png_of(&noisy_image(320, 240)).unwrap();
    assert!(png.len() > 4500 * 5, "小分け（fdat）が何行にもなる大きさ: {}", png.len());
    let doc = noise(100_001, 3);
    let doc_path = scratch.path("見積 メモ.txt");
    std::fs::write(&doc_path, &doc).unwrap();
    let files = vec![
        AttachFile { name: "image.png".into(), size: png.len() as u64, data: AttachData::Bytes(Arc::new(png.clone())) },
        AttachFile { name: "見積 メモ.txt".into(), size: doc.len() as u64, data: AttachData::Path(doc_path) },
    ];
    r.push(Action::SendFiles { session: LID_A.into(), text: "見てください".into(), files, later: false });
    r.until(30.0, "置いて会話へ送った帯", |r| r.seen.iter().any(|n| n.contains("ファイル 2 個を PC に置いて、会話へ送りました")));

    // 受け箱: 名前（時刻_名前）・大きさ・中身・sha256 が合う
    let got = inbox_files(&inbox);
    assert_eq!(got.len(), 2, "{:?}", got.iter().map(|(n, b)| (n.clone(), b.len())).collect::<Vec<_>>());
    let find = |suffix: &str| got.iter().find(|(n, _)| n.ends_with(suffix)).unwrap_or_else(|| panic!("{suffix} が受け箱に無い"));
    let (n1, b1) = find("_image.png");
    assert!(n1.len() > "_image.png".len() + 5, "時刻の頭が付く: {n1}");
    assert_eq!((b1.len(), sha(b1)), (png.len(), sha(&png)));
    let (_, b2) = find("_見積 メモ.txt");
    assert_eq!((b2.len(), sha(b2)), (doc.len(), sha(&doc)));
    // 会話の csay がサーバーへ届いた（サーバーの答えが帯を置き換える）
    r.until(15.0, "受け口の答えが帯に出る", |r| r.ui.notice.as_deref().is_some_and(|n| !n.starts_with("ファイル") && !n.starts_with("送った")));
    assert!(!r.ui.attach_sending());
}

#[test]
fn exactly_20mb_survives_a_long_upload_and_over_20mb_is_refused_before_sending() {
    let scratch = Scratch::new("big");
    let inbox = scratch.path("inbox");
    let Some(_peer) = Peer::spawn("real", &inbox) else { return };
    // 切れたと見る間 1.5 秒・ping 0.3 秒＝それより長い送りでも、サーバーの返事（命令 1 行ごとの ok）を読み続けていれば切れない
    let mut r = Rig::new(&_peer.addr(), true);
    r.connect();
    r.ui.select(LID_A.to_owned());
    r.pump();

    // 20 MB を超える物はサーバーへ何も言わずに断る（カードも付かない・帯に訳）
    let over = scratch.path("over.bin");
    std::fs::write(&over, vec![1u8; ATTACH_MAX_BYTES as usize + 1]).unwrap();
    r.ui.attach_add_paths(LID_A, std::slice::from_ref(&over));
    assert!(r.ui.attach_names(LID_A).is_empty());
    assert!(r.ui.notice.as_deref().is_some_and(|n| n.contains("大きすぎます") && n.contains("20 MB")), "{:?}", r.ui.notice);
    // 画面を通らず Action で直接来ても、bridge が送る前に断る（サーバーへ fput も出ない）
    let files = vec![AttachFile { name: "over.bin".into(), size: ATTACH_MAX_BYTES + 1, data: AttachData::Path(over) }];
    r.ui.notice = None;
    r.push(Action::SendFiles { session: LID_A.into(), text: "".into(), files, later: false });
    assert!(r.ui.notice.as_deref().is_some_and(|n| n.contains("大きすぎます")), "{:?}", r.ui.notice);
    assert!(inbox_files(&inbox).is_empty());

    // ちょうど 20 MB は通る
    let big = noise(ATTACH_MAX_BYTES as usize, 11);
    let big_path = scratch.path("edge.bin");
    std::fs::write(&big_path, &big).unwrap();
    r.ui.attach_add_paths(LID_A, std::slice::from_ref(&big_path));
    assert_eq!(r.ui.attach_names(LID_A), ["edge.bin"], "ちょうど 20 MB は付けられる");
    let t0 = Instant::now();
    let files = vec![AttachFile { name: "edge.bin".into(), size: big.len() as u64, data: AttachData::Path(big_path) }];
    r.push(Action::SendFiles { session: LID_A.into(), text: "".into(), files, later: false });
    r.until(120.0, "20 MB を置いた帯", |r| r.seen.iter().any(|n| n.contains("ファイル 1 個を PC に置いて")) || r.seen.iter().any(|n| n.contains("PC につながっていません") || n.contains("返事が来ません")));
    eprintln!("20 MB を送るのにかかった時間: {:?}", t0.elapsed());
    assert!(r.seen.iter().any(|n| n.contains("ファイル 1 個を PC に置いて")), "長い送りで切れた: {:?}", r.seen);
    let got = inbox_files(&inbox);
    assert_eq!(got.len(), 1);
    assert_eq!((got[0].1.len(), sha(&got[0].1)), (big.len(), sha(&big)));
}

#[test]
fn a_cut_connection_during_the_upload_fails_cleanly() {
    let scratch = Scratch::new("cut");
    let inbox = scratch.path("inbox");
    let Some(peer) = Peer::spawn("real", &inbox) else { return };
    let mut r = Rig::new(&peer.addr(), false);
    r.connect();
    r.ui.select(LID_A.to_owned());
    r.pump();
    let big = Arc::new(noise(15 * 1024 * 1024, 5));
    let files = vec![AttachFile { name: "cut.bin".into(), size: big.len() as u64, data: AttachData::Bytes(big) }];
    r.push(Action::SendFiles { session: LID_A.into(), text: "".into(), files, later: false });
    std::thread::sleep(Duration::from_millis(100));
    r.pump();
    peer.kill();
    r.until(30.0, "切れた訳の帯", |r| r.seen.iter().any(|n| n.contains("PC につながっていません") || n.contains("送れませんでした")));
    assert!(!r.seen.iter().any(|n| n.contains("会話へ送りました")), "切れたのに送ったと言った: {:?}", r.seen);
}

#[test]
fn a_server_without_the_conversation_board_has_no_files_cap() {
    let scratch = Scratch::new("nofiles");
    let Some(peer) = Peer::spawn("notify", &scratch.path("inbox")) else { return };
    let mut r = Rig::new(&peer.addr(), false);
    r.until(15.0, "PC がつながる", |r| r.model.pcs.first().is_some_and(|p| p.link == PcLink::Connected));
    for _ in 0..20 {
        r.pump();
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(!r.model.caps.can_files && !r.model.caps.can_send, "会話の板の無い受け口は files を言わない: {:?}", r.model.caps);
    // 画面にもボタンが出ない
    let mut h = harness(DONE, Caps { can_files: false, ..files_caps() });
    h.run();
    assert!(h.query_by_label("添付").is_none());
}

// ---------------------------------------------------------------- 画面

/// 偽のウィンドウの外の物（試験を直列にして使う）。
static SERIAL: Mutex<()> = Mutex::new(());
static V_DOWN: AtomicBool = AtomicBool::new(false);
static CLIP: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static PICK: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

fn fake_hooks() -> Hooks {
    Hooks { v_down: || V_DOWN.load(Ordering::SeqCst), clipboard_files: || CLIP.lock().unwrap().clone(), pick_files: || PICK.lock().unwrap().clone() }
}

struct State {
    model: Model,
    ui: UiState,
    log: Vec<Action>,
}

/// サーバーが files を言った時の旗（`Caps::default()` は添付だけ false）。
fn files_caps() -> Caps {
    Caps { can_files: true, ..Caps::default() }
}

fn harness(selected: &str, caps: Caps) -> Harness<'static, State> {
    let mut model = fake::model(NOW_MS);
    model.caps = caps;
    let mut ui = UiState::new(Some(selected.to_owned()));
    ui.set_attach_hooks(fake_hooks());
    Harness::builder().with_size(egui::vec2(1100.0, 720.0)).with_context_setup(|ctx| assert!(fonts::install(ctx).japanese.is_some(), "日本語の字が見つからない")).build_ui_state(
        |ui, s: &mut State| {
            ui::show(ui, &s.model, &mut s.ui);
            let actions = s.ui.take_actions();
            s.log.extend(actions);
        },
        State { model, ui, log: vec![] },
    )
}

/// 条件が合うまで 1 フレームずつ回す（背景のスレッドの結果を待つ）。待つ上限は、台が混んでいる時（ほかの組み立て・試験と同時）の揺れで落ちないよう 60 秒（合えばすぐ返る＝普段は伸びない）。
fn step_until(h: &mut Harness<'_, State>, what: &str, pred: impl Fn(&Harness<'_, State>) -> bool) {
    let end = Instant::now() + Duration::from_secs(60);
    loop {
        h.step();
        if pred(h) {
            return;
        }
        assert!(Instant::now() < end, "画面が変わらない: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// 少し待って（`CLIP_WAIT` の後の読みが起こる所まで）数フレーム回す。
fn settle(h: &mut Harness<'_, State>) {
    for _ in 0..6 {
        std::thread::sleep(Duration::from_millis(30));
        h.step();
    }
}

#[derive(Debug)]
struct Dropped(PathBuf);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &Path {
        &self.0
    }
    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|e| e.to_string())
    }
}

const DONE: &str = "local_fake-11"; // 済み（打てば Send になる）
const SID: &str = DONE;

fn names(h: &Harness<'_, State>) -> Vec<String> {
    h.state().ui.attach_names(SID)
}

#[test]
fn the_attach_button_shows_only_when_the_server_says_files() {
    let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = harness(SID, files_caps());
    h.run();
    assert!(h.query_by_label("添付").is_some());
    let mut h = harness(SID, Caps { can_files: false, ..files_caps() });
    h.run();
    assert!(h.query_by_label("添付").is_none(), "files を言わない受け口では釦を出さない");
    // 貼り付け・ドロップも受けない（帯に訳）
    h.get_by_role(egui::accesskit::Role::MultilineTextInput).click(); // 貼り付けは入力欄にフォーカスがある時だけ
    h.run();
    h.event(egui::Event::PasteImage(Arc::new(ColorImage::filled([8, 8], Color32::RED))));
    h.step();
    assert!(names(&h).is_empty());
    assert!(h.state().ui.notice.as_deref().is_some_and(|n| n.contains("受けません")), "{:?}", h.state().ui.notice);
    // 打てない鍵では files の旗が true なら、ボタンは灰色（押せない）で出す（user）。files を言わないサーバーなら出さない
    let mut h = harness(SID, Caps { can_send: false, ..files_caps() });
    h.run();
    assert!(h.get_by_label("添付").accesskit_node().is_disabled(), "送れない会話の 📎 は灰色");
    let mut h = harness(SID, Caps { can_send: false, can_files: false, ..files_caps() });
    h.run();
    assert!(h.query_by_label("添付").is_none(), "files を言わない受け口の送れない会話には出さない");
}

#[test]
fn pasted_image_becomes_a_chip_and_send_makes_send_files_with_progress_and_failure_keeps_everything() {
    let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    V_DOWN.store(false, Ordering::SeqCst);
    let scratch = Scratch::new("ui-paste");
    let mut h = harness(SID, files_caps());
    h.run();
    h.get_by_role(egui::accesskit::Role::MultilineTextInput).click(); // 貼り付けは入力欄にフォーカスがある時だけ
    h.run();
    assert!(h.get_by_label("送信").accesskit_node().is_disabled(), "文も札も無ければ送れない");
    // 貼った画像（スクリーンショット）→ カード（image.png）。PNG にする間は「読み込み中」
    h.event(egui::Event::PasteImage(Arc::new(noisy_image(200, 120))));
    h.step();
    assert_eq!(names(&h), ["image.png"]);
    assert!(h.state().ui.has_unsent_text(), "貼った絵は元の道が無い＝閉じると消える（自動の更新で閉じない）");
    step_until(&mut h, "PNG になる", |h| h.query_by_label("読み込み中…").is_none());
    h.get_by_label("image.png");
    // カードだけでも送れる（文は空）
    assert!(!h.get_by_label("送信").accesskit_node().is_disabled());
    // もう 1 個（ファイルのドロップ）
    let f = scratch.path("メモ.txt");
    std::fs::write(&f, b"hello").unwrap();
    h.input_mut().dropped_files.push(Arc::new(Dropped(f.clone())));
    h.step();
    assert_eq!(names(&h), ["image.png", "メモ.txt"]);
    h.get_by_label("メモ.txt");
    h.get_by_label("5 B");
    // 同じファイルをもう一度落としても増えない
    h.input_mut().dropped_files.push(Arc::new(Dropped(f.clone())));
    h.step();
    assert_eq!(names(&h).len(), 2);
    // 文を書いて送る → SendFiles（カードの順・PNG の中身・文）・送っている最中（ボタンは灰色・×は消える・進みの帯）
    h.get_by_role(egui::accesskit::Role::MultilineTextInput).click();
    h.run();
    h.get_by_role(egui::accesskit::Role::MultilineTextInput).type_text("これを見て");
    h.run();
    h.get_by_label("送信").click();
    h.step();
    let log = h.state().log.clone();
    let [Action::SendFiles { session, text, files, later }] = &log[..] else { panic!("{log:?}") };
    assert_eq!((session.as_str(), text.as_str(), *later), (SID, "これを見て", false));
    assert_eq!(files.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["image.png", "メモ.txt"]);
    let AttachData::Bytes(png) = &files[0].data else { panic!() };
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    assert_eq!(files[0].size, png.len() as u64);
    assert_eq!(files[1], AttachFile { name: "メモ.txt".into(), size: 5, data: AttachData::Path(f.clone()) });
    assert!(h.state().ui.attach_sending());
    h.state_mut().ui.attach_progress(SID, 1, 2, 40);
    h.step();
    h.get_by_label("送っています 2/2 ・ 40%");
    assert!(h.get_by_label("送信").accesskit_node().is_disabled(), "送っている間は二重に送れない");
    // 送ったファイルつきの文は流れに出る＝下のバー（とその ×）は出さない
    assert_eq!(h.query_all_by_label("×").count(), 0, "送っている間は札の × が無い");
    // 失敗: カードは残る・文は欄へ戻る（そのままもう一度送れる）
    h.state_mut().ui.attach_finished(SID, false);
    h.step();
    assert_eq!(names(&h), ["image.png", "メモ.txt"]);
    assert_eq!(h.state().ui.drafts.get(SID).map(String::as_str), Some("これを見て"));
    assert!(!h.state().ui.attach_sending() && !h.get_by_label("送信").accesskit_node().is_disabled());
    // もう一度送って、今度は済み: カードが消える（ボタンの位置が落ち着くまで回してから押す）
    h.run();
    h.get_by_label("送信").click();
    h.run();
    assert_eq!(h.state().log.len(), 2);
    h.state_mut().ui.attach_finished(SID, true);
    h.step();
    assert!(names(&h).is_empty());
    assert!(h.query_by_label("image.png").is_none());
}

#[test]
fn working_conversation_sends_later_and_x_removes_a_chip() {
    let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let scratch = Scratch::new("ui-x");
    let mut h = harness(fake::BIG_SESSION, files_caps()); // 作業中の会話
    h.run();
    let f = scratch.path("a.txt");
    std::fs::write(&f, b"x").unwrap();
    let g = scratch.path("b.txt");
    std::fs::write(&g, b"yy").unwrap();
    h.state_mut().ui.attach_add_paths(fake::BIG_SESSION, &[f, g]);
    h.run(); // カードが出ると入力欄の箱が伸びる（置き場の高さが落ち着くまで描く）
    assert_eq!(h.state().ui.attach_names(fake::BIG_SESSION), ["a.txt", "b.txt"]);
    h.query_all_by_label("×").next().unwrap().click(); // 最初のカードを外す
    h.run();
    assert_eq!(h.state().ui.attach_names(fake::BIG_SESSION), ["b.txt"]);
    // 作業中は丸いボタンが「止める」＝送るキー（Ctrl+Enter）が「後で送る」になる
    h.get_by_label("止める");
    h.get_by_role(egui::accesskit::Role::MultilineTextInput).click();
    h.run();
    h.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::Enter);
    h.run();
    let log = h.state().log.clone();
    assert!(matches!(&log[..], [Action::SendFiles { later: true, files, .. }] if files.len() == 1), "{log:?}");
    // 並びへ入る＝下のバーに「送った: …」は出さない
    assert!(!h.state().ui.notice.as_deref().is_some_and(|n| n.starts_with("送った")), "{:?}", h.state().ui.notice);
}

#[test]
fn ctrl_v_with_files_on_the_clipboard_and_the_file_picker_attach_files() {
    let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let scratch = Scratch::new("ui-clip");
    let a = scratch.path("コピーした.pdf");
    std::fs::write(&a, b"%PDF-1.4").unwrap();
    let b = scratch.path("選んだ.csv");
    std::fs::write(&b, b"a,b\n1,2\n").unwrap();
    let mut h = harness(SID, files_caps());
    h.run();
    h.get_by_role(egui::accesskit::Role::MultilineTextInput).click(); // 貼り付けは入力欄にフォーカスがある時だけ
    h.run();
    // エクスプローラーでコピーしたファイル: egui は何の事象も出さない。Ctrl を押しながら V が押された瞬間にクリップボードを読む
    *CLIP.lock().unwrap() = vec![a.clone()];
    V_DOWN.store(true, Ordering::SeqCst);
    h.event(egui::Event::ModifiersChanged(egui::Modifiers::CTRL));
    h.step();
    assert!(names(&h).is_empty(), "Paste・PasteImage が来ないか少し待つ");
    step_until(&mut h, "クリップボードのファイルが付く", |h| names(h).len() == 1);
    assert_eq!(names(&h), ["コピーした.pdf"]);
    // 押しっぱなしの間は読み直さない（同じ物が増えない・別の物に替えても V を離すまで読まない）
    *CLIP.lock().unwrap() = vec![b.clone()];
    h.step();
    settle(&mut h);
    assert_eq!(names(&h), ["コピーした.pdf"]);
    // 離して、Ctrl 無しの V（文字を打つだけ）は読まない
    V_DOWN.store(false, Ordering::SeqCst);
    h.event(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
    h.step();
    V_DOWN.store(true, Ordering::SeqCst);
    h.step();
    settle(&mut h);
    assert_eq!(names(&h), ["コピーした.pdf"], "Ctrl が無ければ貼り付けではない");
    // 文字の貼り付け（Event::Paste）の時は、ファイルを読まない
    V_DOWN.store(false, Ordering::SeqCst);
    h.step();
    h.event(egui::Event::ModifiersChanged(egui::Modifiers::CTRL));
    V_DOWN.store(true, Ordering::SeqCst);
    h.event(egui::Event::Paste("文字".into()));
    h.step();
    settle(&mut h);
    assert_eq!(names(&h), ["コピーした.pdf"], "文字を貼る時は添付しない");
    V_DOWN.store(false, Ordering::SeqCst);
    h.event(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
    h.step();
    // 「添付」ボタン: ファイル選びのウィンドウ（偽）が選んだ物が付く
    *PICK.lock().unwrap() = vec![b.clone()];
    h.get_by_label("添付").click();
    step_until(&mut h, "選んだ物が付く", |h| names(h).len() == 2);
    assert_eq!(names(&h), ["コピーした.pdf", "選んだ.csv"]);
    *PICK.lock().unwrap() = vec![];
}

#[test]
fn bad_files_are_refused_with_a_reason_and_at_most_five_are_attached() {
    let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let scratch = Scratch::new("ui-bad");
    let mut h = harness(SID, files_caps());
    h.run();
    let st = |h: &mut Harness<'_, State>, paths: &[PathBuf]| {
        h.state_mut().ui.notice = None;
        h.state_mut().ui.attach_add_paths(SID, paths);
        h.state().ui.notice.clone().unwrap_or_default()
    };
    let empty = scratch.path("empty.txt");
    std::fs::write(&empty, b"").unwrap();
    assert!(st(&mut h, &[empty]).contains("空のファイル"));
    let dir = scratch.path("フォルダ");
    std::fs::create_dir_all(&dir).unwrap();
    assert!(st(&mut h, &[dir]).contains("フォルダです"));
    assert!(st(&mut h, &[scratch.path("無い.txt")]).contains("読めません"));
    let big = scratch.path("big.bin");
    std::fs::write(&big, vec![0u8; ATTACH_MAX_BYTES as usize + 1]).unwrap();
    let m = st(&mut h, &[big]);
    assert!(m.contains("大きすぎます（20 MB まで・今 20.0 MB）"), "{m}");
    assert!(names(&h).is_empty(), "断った物は付かない");
    let many: Vec<PathBuf> = (0..7)
        .map(|i| {
            let p = scratch.path(&format!("f{i}.txt"));
            std::fs::write(&p, b"z").unwrap();
            p
        })
        .collect();
    let m = st(&mut h, &many);
    assert!(m.contains("5 個まで"), "{m}");
    assert_eq!(names(&h).len(), 5);
}

/// 貼り付け（Ctrl+V の画像・エクスプローラーでコピーしたファイル）は、会話の入力欄にフォーカスがある時だけ受ける（他の欄への貼り付けを横取りしない）。
#[test]
fn paste_attaches_only_while_the_input_has_focus() {
    let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    V_DOWN.store(false, Ordering::SeqCst);
    let scratch = Scratch::new("ui-focus");
    let a = scratch.path("コピーした.pdf");
    std::fs::write(&a, b"%PDF-1.4").unwrap();
    let mut h = harness(SID, files_caps());
    h.run();
    // フォーカスが入力欄に無い: 画像を貼っても、ファイルをコピーして Ctrl+V しても付かない
    h.event(egui::Event::PasteImage(Arc::new(ColorImage::filled([8, 8], Color32::RED))));
    h.step();
    *CLIP.lock().unwrap() = vec![a.clone()];
    V_DOWN.store(true, Ordering::SeqCst);
    h.event(egui::Event::ModifiersChanged(egui::Modifiers::CTRL));
    h.step();
    settle(&mut h);
    assert!(names(&h).is_empty(), "焦点が無いのに貼り付けを受けた: {:?}", names(&h));
    V_DOWN.store(false, Ordering::SeqCst);
    h.event(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
    h.step();
    // フォーカスがあれば付く
    h.get_by_role(egui::accesskit::Role::MultilineTextInput).click();
    h.run();
    h.event(egui::Event::PasteImage(Arc::new(ColorImage::filled([8, 8], Color32::RED))));
    h.step();
    assert_eq!(names(&h), ["image.png"]);
    // ドロップはフォーカスに関わらず受ける（ウィンドウの上へ落とすので）
    h.get_by_label("サイドバー").click(); // 入力欄からフォーカスが外れる
    h.run();
    h.input_mut().dropped_files.push(Arc::new(Dropped(a.clone())));
    h.step();
    assert_eq!(names(&h), ["image.png", "コピーした.pdf"]);
}

/// 手で（本物のクリップボードを書き換えるので普段は飛ばす）: `cargo test -p app --test attach -- --ignored`。
/// 本物の Windows のクリップボードへファイルの一覧（エクスプローラーでコピーした時と同じ CF_HDROP）を置き、既定の入口（`Hooks::default`）が読めるのを確かめる。
/// V キーの入口は本物の `GetAsyncKeyState` を呼べる事だけ見る（押されていないので false）。
#[test]
#[ignore = "本物のクリップボードを書き換える（手で実行する）"]
fn real_clipboard_file_list_is_read_by_the_default_hooks() {
    let scratch = Scratch::new("real-clip");
    let f = scratch.path("本物のコピー.txt");
    std::fs::write(&f, b"clip").unwrap();
    arboard::Clipboard::new().unwrap().set().file_list(std::slice::from_ref(&f)).unwrap();
    let h = Hooks::default();
    let got = (h.clipboard_files)();
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0].file_name(), f.file_name());
    assert!(!(h.v_down)(), "V は押していない");
}

/// 長辺が 2000px を越える画像（貼った画像・選んだ画像のファイル）は、スマホと同じく長辺 2000px の JPEG に縮めて送る。小さい画像はそのまま。
#[test]
fn big_images_are_shrunk_to_2000px_jpeg_and_small_ones_stay() {
    let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    V_DOWN.store(false, Ordering::SeqCst);
    let scratch = Scratch::new("ui-shrink");
    let mut h = harness(SID, files_caps());
    h.run();
    h.get_by_role(egui::accesskit::Role::MultilineTextInput).click(); // 貼り付けは入力欄にフォーカスがある時だけ
    h.run();
    // 貼った画像 2400x1200 → image.jpg（2000x1000・JPEG）
    h.event(egui::Event::PasteImage(Arc::new(noisy_image(2400, 1200))));
    h.step();
    step_until(&mut h, "縮め終わる", |h| h.query_by_label("読み込み中…").is_none());
    assert_eq!(names(&h), ["image.jpg"]);
    // 選んだ画像のファイル 800x2200（縦長）→ tall.jpg（727x2000 付近）・小さい画像のファイル 300x200 は PNG のまま
    let tall = scratch.path("tall.png");
    std::fs::write(&tall, png_of(&noisy_image(800, 2200)).unwrap()).unwrap();
    let small = scratch.path("small.png");
    std::fs::write(&small, png_of(&noisy_image(300, 200)).unwrap()).unwrap();
    h.input_mut().dropped_files.push(Arc::new(Dropped(tall.clone())));
    h.input_mut().dropped_files.push(Arc::new(Dropped(small.clone())));
    h.step();
    step_until(&mut h, "縮め終わる（ファイル）", |h| h.query_by_label("読み込み中…").is_none());
    assert_eq!(names(&h), ["image.jpg", "tall.jpg", "small.png"]);
    h.get_by_role(egui::accesskit::Role::MultilineTextInput).click();
    h.run();
    h.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::Enter);
    h.run();
    let log = h.state().log.clone();
    let [Action::SendFiles { files, .. }] = &log[..] else { panic!("{log:?}") };
    let dims = |f: &AttachFile| {
        let AttachData::Bytes(b) = &f.data else { panic!("縮めた絵は手元の中身で送る: {:?}", f.data) };
        assert_eq!(&b[..3], b"\xff\xd8\xff", "JPEG の頭");
        assert_eq!(f.size, b.len() as u64);
        let im = image::load_from_memory(b).unwrap();
        (im.width(), im.height())
    };
    assert_eq!(dims(&files[0]), (2000, 1000));
    let (tw, th) = dims(&files[1]);
    assert_eq!(th, 2000);
    assert!((726..=728).contains(&tw), "縦横の比を保つ: {tw}x{th}");
    assert_eq!(files[2], AttachFile { name: "small.png".into(), size: std::fs::metadata(&small).unwrap().len(), data: AttachData::Path(small.clone()) }, "小さい絵はそのまま（道で送る）");
}
