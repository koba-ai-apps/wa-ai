//! サーバーとつなぐ所（bridge）の試験。core の結合試験と同じ「試験用のサーバー」（`core/tests/peer.py`＝pc-remote の本物の Server を
//! 試験の証明書・試験の鍵で 127.0.0.1 の空き番号に立てる）へ bridge でつなぐ。**管理者の本物のサーバーにはつながない**。
//! Python が見つからない台では飛ばす（`PC_CLIENT_TEST_PYTHON` に python.exe のフルパス・`PC_CLIENT_REQUIRE_PY=1` で落とす）。
//! サーバーの`pc-remote`（cli opts・cli new2）で確かめる時は `PC_CLIENT_PEER_ROOT=<その作業場所>/pc-remote`。

use app::bridge::notify::Recorder;
use app::bridge::{Bridge, PcSpec};
use app::model::*;
use app::ui::UiState;
use app::{fonts, ui};
use eframe::egui::{self, accesskit::Role};
use egui_kittest::{Harness, kittest::Queryable};
use pc_core::link::LinkConfig;
use pc_core::tls;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const LID_A: &str = "local_0000000a-0000-4000-8000-00000000000a";
const NOW_MS: i64 = 1_796_871_600_000;

// ---------------------------------------------------------------- 試験のサーバー（core の結合試験と同じ作り）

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

struct Peer {
    child: Child,
    stdin: Option<ChildStdin>,
    port: u16,
    out: Receiver<String>,
    err: Arc<Mutex<Vec<u8>>>,
}

impl Peer {
    fn spawn(mode: &str, port: Option<u16>) -> Option<Peer> {
        let port = port.map(|p| p.to_string());
        Peer::spawn_env(mode, &port.as_deref().map(|p| ("PC_CLIENT_PEER_PORT", p)).into_iter().collect::<Vec<_>>())
    }

    /// 環境変数を足して立てる。
    fn spawn_env(mode: &str, env: &[(&str, &str)]) -> Option<Peer> {
        Peer::spawn_script(Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/tests/peer.py"), mode, &[], env)
    }

    /// `script`（`peer.py` の形）を立てる。`more`＝その後ろに足す引数。
    fn spawn_script(script: PathBuf, mode: &str, more: &[&str], env: &[(&str, &str)]) -> Option<Peer> {
        let Some(py) = python() else {
            assert!(std::env::var("PC_CLIENT_REQUIRE_PY").is_err(), "Python が見つからない（PC_CLIENT_REQUIRE_PY）");
            eprintln!("SKIP: Python が見つからない＝受け口の試験を飛ばす（PC_CLIENT_TEST_PYTHON で指す）");
            return None;
        };
        let mut cmd = Command::new(py);
        cmd.args(["-I", "-X", "utf8"]).arg(script).arg(pc_remote_dir()).arg(mode).args(more).env("PYTHONDONTWRITEBYTECODE", "1");
        cmd.envs(env.iter().copied());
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

    /// サーバーの本物の右のサイドバー（`sidereal`）を立てる。サーバーが 古い版なら None（試験を飛ばす）。
    fn spawn_side() -> Option<Peer> {
        let peer = Peer::spawn("sidereal", None)?;
        match peer.out.recv_timeout(Duration::from_secs(30)).ok().as_deref() {
            Some("SIDE") => Some(peer),
            Some("NONE") => {
                eprintln!("SKIP: この受け口は右のサイドバーの行（1.77.2）を持たない（受け口 1.77.2 の pc-remote を PC_CLIENT_PEER_ROOT で指すと確かめる）");
                None
            }
            other => panic!("sidereal の 2 行目が読めない: {other:?}"),
        }
    }

    /// 会話の記録へ足す頼み（`usage`・`use`・`res`・`tcreate`・`tupdate`）を言い、書き終わるのを待つ。
    fn rec(&mut self, line: &str) {
        self.say(line);
        assert_eq!(self.out.recv_timeout(Duration::from_secs(10)).ok().as_deref(), Some("done"), "記録へ足せない: {line}");
    }

    fn addr(&self) -> String {
        format!("127.0.0.1:{}", self.port)
    }

    fn say(&mut self, line: &str) {
        let s = self.stdin.as_mut().unwrap();
        writeln!(s, "{line}").unwrap();
        s.flush().unwrap();
    }

    /// サーバーを落とす（つなぎ直しの試験）。
    fn kill(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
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

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

// ---------------------------------------------------------------- 組み立て

fn spec(addr: &str) -> PcSpec {
    let mut key = [0u8; 32];
    for (i, b) in key.iter_mut().enumerate() {
        *b = i as u8;
    }
    let pin = tls::pin_of_pem_file(pc_remote_dir().join("testdata/test-cert.pem").to_str().unwrap()).unwrap();
    let mut cfg = LinkConfig::new("x7pro", key, pin, vec![addr.to_owned()]);
    // 切れた後のつなぎ直しを速く（試験の時間を短く）
    cfg.timing.retry_min = Duration::from_millis(200);
    cfg.timing.retry_max = Duration::from_millis(400);
    PcSpec { id: "pc-alpha".into(), name: "開発".into(), cfg }
}

struct Rig {
    bridge: Bridge,
    model: Model,
    ui: UiState,
    toasts: Arc<Recorder>,
}

impl Rig {
    fn new(addr: &str) -> Rig {
        let toasts = Arc::new(Recorder(Mutex::new(vec![])));
        let bridge = Bridge::new(vec![spec(addr)], Arc::new(|| {}), toasts.clone());
        Rig { bridge, model: Model::default(), ui: UiState::new(None), toasts }
    }

    fn pump(&mut self) {
        self.bridge.pump(&mut self.model, &mut self.ui, NOW_MS, false);
    }

    /// 条件が合うまで回す（秒）。
    fn until(&mut self, secs: f64, what: &str, mut pred: impl FnMut(&Rig) -> bool) {
        let end = Instant::now() + Duration::from_secs_f64(secs);
        loop {
            self.pump();
            if pred(self) {
                return;
            }
            assert!(
                Instant::now() < end,
                "待ちきれない: {what}\nPC: {:?}\n会話: {:?}\n帯: {:?}\n見ている会話: {}",
                self.model.pcs,
                self.model.sessions,
                self.ui.notice,
                self.ui.selected().map(|l| debug_conv(self, l)).unwrap_or_default()
            );
            std::thread::sleep(Duration::from_millis(30));
        }
    }

    fn push(&mut self, a: Action) {
        self.ui.push(a);
        self.pump();
    }

    fn blocks(&self, lid: &str) -> Vec<BlockKind> {
        self.model.detail(lid).map(|d| d.blocks.iter().map(|b| b.kind.clone()).collect()).unwrap_or_default()
    }

    fn has_text(&self, lid: &str, pred: impl Fn(&str) -> bool) -> bool {
        self.blocks(lid).iter().any(|k| matches!(k, BlockKind::User(t) | BlockKind::Assistant(t) if pred(t)))
    }

    fn notice(&self) -> String {
        self.ui.notice.clone().unwrap_or_default()
    }

    /// 帯が「送った: …」でなくなる（サーバーの答えが帯に出る）まで待ち、その字を返す。
    fn answer_band(&mut self) -> String {
        self.until(15.0, "受け口の答えが帯に出る", |r| r.ui.notice.as_deref().is_some_and(|n| !n.starts_with("送った")));
        self.notice()
    }
}

// ---------------------------------------------------------------- 試験

/// 読む側: つなぐ→PC がつながる→一覧→会話を選ぶと塊が出る→打つと csaid が帯に出る→PC が落ちたら Down・起こし直したらつなぎ直して一覧が戻る。
#[test]
fn reads_lists_opens_types_and_reconnects() {
    let port = free_port();
    let Some(mut peer) = Peer::spawn("real", Some(port)) else { return };
    let mut r = Rig::new(&peer.addr());
    r.until(15.0, "PC がつながる", |r| r.model.pcs.first().is_some_and(|p| p.link == PcLink::Connected));
    assert_eq!(r.model.pcs[0].id, "pc-alpha");
    assert_eq!(r.model.pcs[0].name, "開発", "受け口の短い名前（host の行）");
    assert!(r.model.caps.can_send, "会話へ打てる受け口（convsay）");
    r.until(10.0, "一覧が出る", |r| r.model.sessions.len() == 2);
    let a = r.model.session(LID_A).expect("会話A").clone();
    assert_eq!((a.title.as_str(), a.pc_id.as_str(), a.ai.clone()), ("会話A", "pc-alpha", AiKind::Claude));
    let b = r.model.sessions.iter().find(|s| s.title.contains('❓')).expect("会話B");
    assert_eq!(b.state, SessionState::Waiting, "名前に ❓＝返事待ち");
    assert!(r.model.detail(LID_A).is_none(), "選ぶまで読み込まない");

    // 会話を選ぶと watch を言い、塊が出る
    r.ui.select(LID_A.to_owned());
    r.until(10.0, "会話の塊が出る", |r| r.has_text(LID_A, |t| t == "Aの発言"));
    assert_eq!(r.model.session(LID_A).unwrap().state, SessionState::Working, "終わりの印が無い＝考え中");
    peer.say("append A 続きの返事");
    r.until(10.0, "続きの塊が出る", |r| r.has_text(LID_A, |t| t == "続きの返事"));
    peer.say("finish A 終わりの返事");
    r.until(10.0, "終わると考え中でなくなる", |r| r.model.session(LID_A).is_some_and(|s| s.state == SessionState::Done));
    // 別の会話へ選び直すと、そちらの塊が出る
    let lid_b = r.model.sessions.iter().find(|s| s.title.contains('❓')).unwrap().id.clone();
    r.ui.select(lid_b.clone());
    r.until(10.0, "Bの塊が出る", |r| r.has_text(&lid_b, |t| t == "Bの発言"));

    // 打つ: 会話A へ。このサーバーはカードの担当が無い＝csaid が何か返り、帯が「送った」からサーバーの答えに替わる
    r.ui.select(LID_A.to_owned());
    r.pump();
    r.push(Action::Send { session: LID_A.to_owned(), text: "こんにちは".to_owned() });
    // 送った文は流れの吹き出しに出る＝下のバーに「送った: …」は出さない。サーバーの答えだけが帯に出る
    assert!(!r.notice().starts_with("送った"), "{}", r.notice());
    let said = r.answer_band();
    assert!(!said.is_empty() && !said.starts_with("送った"), "{said}");
    // 頭が / の文は送らずにその場で断る
    r.push(Action::Send { session: LID_A.to_owned(), text: "/clear".to_owned() });
    r.pump();
    assert!(r.notice().contains("この文は送れません"), "{}", r.notice());

    // サーバーが落ちる → Down（つなぎ直し中）
    peer.say("append A 落ちる前");
    r.until(10.0, "落ちる前の塊", |r| r.has_text(LID_A, |t| t == "落ちる前"));
    peer.kill();
    r.until(15.0, "PC が Down になる", |r| matches!(r.model.pcs[0].link, PcLink::Down(_) | PcLink::Connecting));
    assert!(!r.model.caps.can_send, "つながっていない間は打てない");
    // 同じ番号で起こし直す → 自動でつなぎ直し・一覧と見ていた会話が戻る
    let Some(_peer2) = Peer::spawn("real", Some(port)) else { return };
    r.until(30.0, "つなぎ直して Connected", |r| r.model.pcs[0].link == PcLink::Connected);
    r.until(15.0, "一覧がまた出る", |r| r.model.sessions.len() == 2);
    r.until(15.0, "見ていた会話の塊がまた出る（watch を言い直した）", |r| r.has_text(LID_A, |t| t == "Aの発言"));
}

/// 打つ・押す側（CLI の会話・偽の CLI）: 始める→許可の問いがカードになる→許すと cli perm y が届く→断る→止める。
#[test]
fn cli_new_session_permission_card_allow_deny_and_stop() {
    let Some(_peer) = Peer::spawn("cli", None) else { return };
    let mut r = Rig::new(&_peer.addr());
    r.until(15.0, "PC がつながる", |r| r.model.pcs.first().is_some_and(|p| p.link == PcLink::Connected));
    assert!(r.model.caps.can_handoff && r.model.caps.can_answer, "CLI を言う受け口");
    r.until(15.0, "作業フォルダの候補が出る", |r| !r.model.new_session.folders.is_empty());
    let folder = r.model.new_session.folders[0].clone();
    assert_eq!((folder.pc_id.as_str(), r.model.new_session.ais().contains(&AiKind::Claude)), ("pc-alpha", true));
    // 選んで始める（サーバー以上なら cli new2＝表のモデルと計画だけ・なら既定で cli new）
    let new2 = r.bridge.state("pc-alpha").unwrap().caps.as_ref().is_some_and(|c| c.can_clinew2());
    let (model, permission) = if new2 {
        r.until(15.0, "選択肢の表が出る", |r| r.model.new_session.models_of(&AiKind::Claude).any(|m| m.name != "既定"));
        let m = r.model.new_session.models_of(&AiKind::Claude).next().unwrap().clone();
        assert_ne!(m.name, "既定");
        (Some(m.name), PermissionMode::Plan)
    } else {
        assert!(r.model.new_session.models_of(&AiKind::Claude).all(|m| m.name == "既定"), "表が無い受け口は既定だけ");
        (None, PermissionMode::AskEach)
    };
    r.push(Action::NewSession { pc: "pc-alpha".into(), ai: AiKind::Claude, folder: folder.path.clone(), model, effort: None, permission, orchestra: Orchestra::None, text: "はじめまして".into(), files: vec![] });
    r.until(20.0, "始めた会話が選ばれる", |r| r.ui.selected().is_some());
    let lid = r.ui.selected().unwrap().to_owned();
    assert!(r.notice().contains("始め"), "始めた帯（成功は数秒で消えるので、会話が選ばれた回に見る）: {}", r.notice());
    assert!(r.model.session(&lid).is_some(), "受け口の一覧に出るまでは仮の行");
    r.until(20.0, "最初の答えの塊が出る", |r| r.has_text(&lid, |t| t == "クロードの答え"));
    r.until(20.0, "止まる（Idle）", |r| r.model.session(&lid).is_some_and(|s| s.state == SessionState::Done));

    // 道具を使いたい → 許可の問いがカードになる
    let say = |r: &mut Rig, text: &str| {
        let t0 = Instant::now();
        loop {
            r.push(Action::Send { session: lid.clone(), text: text.to_owned() });
            let n = r.answer_band();
            if n.contains("送りました") {
                return;
            }
            assert!(t0.elapsed() < Duration::from_secs(20), "打てない: {n}");
            std::thread::sleep(Duration::from_millis(300));
            r.ui.notice = None;
        }
    };
    say(&mut r, "道具を使って");
    r.until(20.0, "許可のカードが出る", |r| r.blocks(&lid).iter().any(|k| matches!(k, BlockKind::Permission(c) if c.answer.is_none())));
    let card = r.blocks(&lid).into_iter().find_map(|k| if let BlockKind::Permission(c) = k { Some(c) } else { None }).unwrap();
    assert_eq!((card.tool.as_str(), card.detail.as_str()), ("Bash", "echo hi > x.txt"));
    assert_eq!(r.model.session(&lid).unwrap().state, SessionState::Waiting);
    // 許す → cli perm y・答え済みのカードが残り・許された塊が出る
    r.push(Action::Perm { session: lid.clone(), card_id: card.id.clone(), answer: PermAnswer::Allow, mark: app::model::content_mark(&[&card.tool, &card.detail]) });
    r.until(15.0, "許可しましたの帯", |r| r.notice() == "許可しました");
    r.until(15.0, "許された塊", |r| r.has_text(&lid, |t| t.starts_with("許された")));
    assert!(r.blocks(&lid).iter().any(|k| matches!(k, BlockKind::Permission(c) if c.answer == Some(PermAnswer::Allow))));
    // もう一度 → 断る（一言つき）・断られた塊
    r.until(20.0, "止まる（Idle）", |r| r.model.session(&lid).is_some_and(|s| s.state == SessionState::Done));
    say(&mut r, "道具をもう一度");
    r.until(20.0, "2つ目の許可のカード", |r| r.blocks(&lid).iter().any(|k| matches!(k, BlockKind::Permission(c) if c.answer.is_none())));
    let card2 = r.blocks(&lid).into_iter().rev().find_map(|k| if let BlockKind::Permission(c) = k { Some(c) } else { None }).unwrap();
    let mark = app::model::content_mark(&[&card2.tool, &card2.detail]);
    r.push(Action::Perm { session: lid.clone(), card_id: card2.id, answer: PermAnswer::Deny("やめて".into()), mark });
    r.until(15.0, "拒否しました", |r| r.notice() == "拒否しました");
    r.until(15.0, "断られた塊", |r| r.has_text(&lid, |t| t.starts_with("断られた")));
    // 断る一言は、止まって落ち着いたら会話へ打たれる（同じ会話の最後の発言に出る）
    r.until(30.0, "断った一言が打たれる", |r| r.has_text(&lid, |t| t == "やめて"));

    // 止める（長く考えている最中）
    r.until(20.0, "止まる（Idle）", |r| r.model.session(&lid).is_some_and(|s| s.state == SessionState::Done));
    say(&mut r, "長く考えて");
    r.until(20.0, "考え中（書きかけ）", |r| r.model.session(&lid).is_some_and(|s| s.state == SessionState::Working));
    r.push(Action::Stop { session: lid.clone() });
    r.until(15.0, "止めました", |r| r.notice() == "止めました");
    r.until(15.0, "止まった", |r| r.model.session(&lid).is_some_and(|s| s.state == SessionState::Done));
}

/// 右のサイドバー（サーバーの**本物**の ctx・todo・term＝記録の Claude の jsonl からサーバーの `SideTail`・`_tell_side` が作る行）: ウィンドウ・タスク（TaskCreate 由来）・
/// ターミナル（走った命令と結果・鍵に見える所は伏せる・鍵の置き場を読む命令は一言）がサイドバーの中身になる・形の違う行は捨てる・「PC で開く」は front が届いて fronted が帯に出る。
#[test]
fn sidebar_fills_from_the_real_servers_records_and_open_on_pc_sends_front() {
    let Some(mut peer) = Peer::spawn_side() else { return };
    peer.rec("usage A 10 200 3000 77");
    peer.rec("tcreate A c1 査読を直す");
    peer.rec("res A c1 ok Task #1 created successfully: 査読を直す");
    peer.rec("tcreate A c2 試験を回す");
    peer.rec("res A c2 ok Task #2 created successfully: 試験を回す");
    peer.rec("tupdate A u1 1 in_progress");
    peer.rec("res A u1 ok Updated task #1 activeForm, status");
    peer.rec("use A Bash b1 ls /nonexistent");
    peer.rec(r"res A b1 err ls: 無い\n");
    peer.rec("use A Bash b2 cat ~/.ssh/id_ed25519");
    peer.rec("res A b2 ok -----BEGIN OPENSSH PRIVATE KEY-----");
    peer.rec("use A Bash b3 python show.py");
    peer.rec(&format!(r"res A b3 ok ANTHROPIC_API_KEY=sk-ant-{}\nPATH=C:/bin\nok", "x9".repeat(12)));
    let mut r = Rig::new(&peer.addr());
    r.until(15.0, "PC がつながる", |r| r.model.pcs.first().is_some_and(|p| p.link == PcLink::Connected));
    assert!(r.bridge.state("pc-alpha").unwrap().side, "caps に side");
    r.until(10.0, "一覧が出る", |r| r.model.sessions.len() == 2);
    let lid_b = r.model.sessions.iter().find(|s| s.title.contains('❓')).unwrap().id.clone();
    r.ui.select(LID_A.to_owned());
    r.until(10.0, "サイドバーに出る（受け口が side 1 の接続へ送る）", |r| {
        let d = detail(r, LID_A);
        d.context.is_some() && d.tasks.len() == 2 && d.terminal.len() == 3
    });
    let d = detail(&r, LID_A);
    assert_eq!(d.context, Some(ContextUsage { used: 3210, window: Some(200_000), basis: pc_core::proto::CtxBasis::Estimated }), "入力＋書き込み＋読み込み・窓は記録に無い＝受け口が 20 万と推定した印（e）つきで言う（side 2）");
    assert!(d.context.unwrap().percent().is_some() && d.context.unwrap().is_estimate(), "窓が推定（e）でもバーは出す（灰色・「推定」つき）");
    assert_eq!(d.tasks.iter().map(|t| (t.text.as_str(), t.state)).collect::<Vec<_>>(), vec![("査読を直す", TaskState::InProgress), ("試験を回す", TaskState::Pending)], "TaskCreate・TaskUpdate から");
    let t = &d.terminal;
    assert_eq!((t[0].command.as_str(), t[0].output.as_str(), t[0].ok, t[0].ms), ("ls /nonexistent", "ls: 無い", Some(false), 1_796_864_523_456));
    assert_eq!((t[1].command.as_str(), t[1].output.as_str()), ("cat ~/.ssh/id_ed25519", "（鍵の置き場を読む命令＝結果は送りません）"));
    assert!(t[2].output.contains("＊＊＊") && !t[2].output.contains("sk-ant-") && t[2].output.ends_with("ok"), "鍵に見える所は伏せる: {:?}", t[2].output);
    assert!(d.handoffs.contains(&HandoffAction::OpenOnPc { pc_id: "pc-alpha".into() }), "「PC で開く」の釦");

    // 後から足した分（変わった時だけ送られる）: 命令が増える・20 万を越えるとウィンドウは 100 万
    peer.rec("use A Bash b4 echo 4");
    peer.rec("res A b4 ok 4");
    peer.rec("usage A 250000 0 0 0");
    r.until(10.0, "足した分が出る", |r| detail(r, LID_A).terminal.len() == 4 && detail(r, LID_A).context.is_some_and(|c| (c.used, c.window) == (250_000, Some(1_000_000))));
    assert!(detail(&r, LID_A).context.unwrap().percent().is_some() && !detail(&r, LID_A).context.unwrap().is_estimate(), "20 万を超えた 100 万の推定は確かな窓と同じ（灰色にしない）");

    // 形の違う行（サーバーは作らない・壊れた JSON・使った量が数でない・番だけで中身が無い）は捨てる（後ろの良い行まで届いたら、その前の行は処理済み）
    peer.say(&format!("raw todo {LID_A} !!!"));
    peer.say(&format!("raw ctx {LID_A} x -"));
    peer.say(&format!("raw term {LID_A} 9 e30"));
    peer.rec("usage A 5 0 0 0");
    r.until(10.0, "後ろの良い行が届く", |r| detail(r, LID_A).context == Some(ContextUsage { used: 5, window: Some(200_000), basis: pc_core::proto::CtxBasis::Estimated }));
    let d = detail(&r, LID_A);
    assert_eq!((d.tasks.len(), d.terminal.len()), (2, 4), "形の違う行は何も変えない");

    // 「PC で開く」: front が届き、サーバーの訳（fronted ok）が帯に出る
    r.ui.select(lid_b.clone());
    r.until(10.0, "Bの塊が出る", |r| r.has_text(&lid_b, |t| t == "Bの発言"));
    r.push(Action::OpenOnPc { session: lid_b.clone(), pc_id: "pc-alpha".into() });
    assert!(r.notice().starts_with("送った: PC で開く"), "{}", r.notice());
    assert_eq!(r.answer_band(), "PC で前に出しました");
}

/// 見始めの 20 件（サーバーの SIDE_TERM_KEEP）・見る会話を替えると前の会話の物が消えて替えた会話の分が出る・見ていない会話の変わりは取らない・戻すと今の分が送り直される。
#[test]
fn sidebar_follows_the_watched_conversation_with_the_real_server() {
    let Some(mut peer) = Peer::spawn_side() else { return };
    for i in 0..25 {
        peer.rec(&format!("use A Bash b{i} echo {i}"));
        peer.rec(&format!("res A b{i} ok {i}"));
    }
    peer.rec("usage A 7 0 0 0");
    peer.rec("usage B 2 0 0 0");
    peer.rec("use B Bash k1 echo B");
    peer.rec("res B k1 ok B");
    let mut r = Rig::new(&peer.addr());
    r.until(15.0, "PC がつながる", |r| r.model.pcs.first().is_some_and(|p| p.link == PcLink::Connected));
    r.until(10.0, "一覧が出る", |r| r.model.sessions.len() == 2);
    let lid_b = r.model.sessions.iter().find(|s| s.title.contains('❓')).unwrap().id.clone();
    r.ui.select(LID_A.to_owned());
    r.until(10.0, "Aの見始めの 20 件", |r| detail(r, LID_A).terminal.len() == 20 && detail(r, LID_A).context.is_some());
    let cmds = |r: &Rig, lid: &str| detail(r, lid).terminal.iter().map(|t| t.command.clone()).collect::<Vec<_>>();
    assert_eq!(cmds(&r, LID_A), (5..25).map(|i| format!("echo {i}")).collect::<Vec<_>>(), "直近 20 件を番の順に");
    assert_eq!(detail(&r, LID_A).context, Some(ContextUsage { used: 7, window: Some(200_000), basis: pc_core::proto::CtxBasis::Estimated }));

    // 会話を替える: 前の会話の物は消え、B の今の分が出る
    r.ui.select(lid_b.clone());
    r.until(10.0, "Bのサイドバー", |r| detail(r, &lid_b).context == Some(ContextUsage { used: 2, window: Some(200_000), basis: pc_core::proto::CtxBasis::Estimated }) && detail(r, &lid_b).terminal.len() == 1);
    assert_eq!(cmds(&r, &lid_b), vec!["echo B".to_owned()]);
    let a = detail(&r, LID_A);
    assert!(a.context.is_none() && a.tasks.is_empty() && a.terminal.is_empty(), "前の会話の物は消える: {a:?}");
    // 見ていない A に足しても取らない
    peer.rec("usage A 9 0 0 0");
    let end = Instant::now() + Duration::from_millis(1500);
    while Instant::now() < end {
        r.pump();
        std::thread::sleep(Duration::from_millis(30));
    }
    assert!(detail(&r, LID_A).context.is_none(), "見ていない会話の変わりは取らない");
    // A へ戻すと今の分が送り直される
    r.ui.select(LID_A.to_owned());
    r.until(10.0, "Aへ戻すと今の分", |r| detail(r, LID_A).context == Some(ContextUsage { used: 9, window: Some(200_000), basis: pc_core::proto::CtxBasis::Estimated }) && detail(r, LID_A).terminal.len() == 20);
    assert!(detail(&r, &lid_b).context.is_none(), "Bの物は消える");
}

/// 同じ PC の会話を 2 枚の枠に並べる。サーバーが（caps mwatch）なら**両方**を追う（両方に新しい塊が届く・フォーカスを移しても追ったまま・
/// 枠を閉じるとその会話だけ止まる）。古いサーバー（`PC_CLIENT_PEER_ROOT` を指さない既定は）なら今まで通りフォーカスの枠の 1 つだけ。
#[test]
fn two_panes_of_one_pc_both_get_new_blocks_when_the_real_server_says_mwatch() {
    let Some(mut peer) = Peer::spawn("real", None) else { return };
    let mut r = Rig::new(&peer.addr());
    r.until(15.0, "PC がつながる", |r| r.model.pcs.first().is_some_and(|p| p.link == PcLink::Connected));
    r.until(10.0, "一覧が出る", |r| r.model.sessions.len() == 2);
    let mwatch = r.bridge.state("pc-alpha").unwrap().caps.as_ref().is_some_and(|c| c.can_mwatch());
    let lid_b = r.model.sessions.iter().find(|s| s.title.contains('❓')).unwrap().id.clone();
    // 枠 2 枚: A（先に開く）・B（最後にフォーカス）
    r.ui.select(LID_A.to_owned());
    r.ui.open_in_new_pane(lid_b.clone());
    let quiet = |r: &mut Rig| {
        let end = Instant::now() + Duration::from_millis(2500);
        while Instant::now() < end {
            r.pump();
            std::thread::sleep(Duration::from_millis(30));
        }
    };
    if mwatch {
        r.until(15.0, "両方の最初の塊", |r| r.has_text(LID_A, |t| t == "Aの発言") && r.has_text(&lid_b, |t| t == "Bの発言"));
        assert!(r.model.one_watch_pcs.is_empty(), "mwatch の受け口の PC は「1つだけ」の印が付かない");
        assert_eq!(r.bridge.state("pc-alpha").unwrap().watch_sent.as_ref().map(Vec::len), Some(2), "2 会話を 1 本の接続で追う（watchset）");
        assert_eq!(r.bridge.state("pc-alpha").unwrap().epochs.len(), 2, "受け口の始めの行（番）が 2 会話とも届いている");
        peer.say("append A Aの新しい塊");
        peer.say("append B Bの新しい塊");
        r.until(15.0, "両方に新しい塊が届く", |r| r.has_text(LID_A, |t| t == "Aの新しい塊") && r.has_text(&lid_b, |t| t == "Bの新しい塊"));
        // フォーカスを A へ移しても、B も追ったまま（集合は同じ＝サーバーは始め直さない・塊は重ならない）
        r.ui.select(LID_A.to_owned());
        peer.say("append B 焦点を外れた後のB");
        peer.say("append A 焦点のA");
        r.until(15.0, "焦点を移した後も両方", |r| r.has_text(LID_A, |t| t == "焦点のA") && r.has_text(&lid_b, |t| t == "焦点を外れた後のB"));
        let count = |r: &Rig, lid: &str, t: &str| r.blocks(lid).iter().filter(|k| matches!(k, BlockKind::User(x) | BlockKind::Assistant(x) if x == t)).count();
        assert_eq!((count(&r, LID_A, "Aの発言"), count(&r, &lid_b, "Bの発言")), (1, 1), "始め直しで同じ塊が二重に並ばない");
        // B の枠を閉じる: B だけ止まる（A は続く）
        let b_pane = (0..r.ui.pane_count()).find(|&i| r.ui.pane_session(i) == Some(lid_b.as_str())).unwrap();
        r.ui.close_pane(b_pane);
        r.until(10.0, "追う会話が A だけになる", |r| r.bridge.state("pc-alpha").unwrap().watch_sent.as_deref() == Some(&[LID_A.to_owned()][..]));
        peer.say("append B 閉じた後のB");
        peer.say("append A 閉じた後のA");
        r.until(15.0, "A は続く", |r| r.has_text(LID_A, |t| t == "閉じた後のA"));
        quiet(&mut r);
        assert!(!r.has_text(&lid_b, |t| t == "閉じた後のB"), "枠を閉じた会話は追わない");
    } else {
        eprintln!("NOTE: この受け口は mwatch を言わない＝古い受け口の形（焦点の枠だけ追う）を確かめる（受け口 1.78.0 の pc-remote を PC_CLIENT_PEER_ROOT で指すと両方追う形を確かめる）");
        r.until(15.0, "焦点の枠（B）の最初の塊", |r| r.has_text(&lid_b, |t| t == "Bの発言"));
        assert!(r.model.one_watch_pcs.contains("pc-alpha"), "古い受け口の PC は印が付く");
        assert_eq!(r.bridge.state("pc-alpha").unwrap().watch_sent, Some(vec![lid_b.clone()]), "古い受け口へは watch で焦点の 1 つだけ");
        peer.say("append A 追わないA");
        peer.say("append B 追うB");
        r.until(15.0, "焦点の B は新しい", |r| r.has_text(&lid_b, |t| t == "追うB"));
        quiet(&mut r);
        assert!(!r.has_text(LID_A, |t| t == "追わないA"), "古い受け口は焦点でない枠を追わない");
    }
}

fn detail(r: &Rig, lid: &str) -> SessionDetail {
    r.model.detail(lid).cloned().unwrap_or_default()
}

#[allow(dead_code)]
fn debug_conv(r: &Rig, lid: &str) -> String {
    r.bridge.state("pc-alpha").and_then(|s| s.convs.get(lid)).map(|c| format!("state={:?} draft={:?} perm={:?}", c.state, c.draft, c.perm)).unwrap_or_default()
}

/// ウィンドウを隠すと主の接続を閉じて監視専用だけにし、通知をトーストにする。戻すと主へ戻る。
#[test]
fn hidden_window_uses_only_the_watch_connection_and_toasts_notes() {
    let Some(mut peer) = Peer::spawn("notify", None) else { return };
    let mut r = Rig::new(&peer.addr());
    r.until(15.0, "つながる", |r| r.model.pcs.first().is_some_and(|p| p.link == PcLink::Connected));
    assert_eq!(r.bridge.link_counts("pc-alpha"), Some((1, 0)));

    // 隠す → 主は閉じ・監視だけ
    r.bridge.pump(&mut r.model, &mut r.ui, NOW_MS, true);
    assert!(r.bridge.hidden());
    assert_eq!(r.bridge.link_counts("pc-alpha"), Some((0, 1)), "同時に両方は持たない");
    let end = Instant::now() + Duration::from_secs(15);
    while r.toasts.0.lock().unwrap().is_empty() {
        assert!(Instant::now() < end, "トーストが出ない");
        r.bridge.pump(&mut r.model, &mut r.ui, NOW_MS, true);
        std::thread::sleep(Duration::from_millis(50));
    }
    let t = r.toasts.0.lock().unwrap().clone();
    assert_eq!(t.len(), 1);
    assert!(t[0].0.ends_with(": 許可待ち") && t[0].1.contains("直す仕事"), "{t:?}");
    // 消えて、もう一度隠しても同じ通知を二度出さない（まだ消えていない間は）
    // 戻す → 主へ戻る
    r.bridge.pump(&mut r.model, &mut r.ui, NOW_MS, false);
    assert!(!r.bridge.hidden());
    assert_eq!(r.bridge.link_counts("pc-alpha"), Some((1, 0)));
    r.until(15.0, "主でつなぎ直る", |r| r.model.pcs[0].link == PcLink::Connected);
    r.bridge.pump(&mut r.model, &mut r.ui, NOW_MS, true);
    std::thread::sleep(Duration::from_millis(1500));
    r.bridge.pump(&mut r.model, &mut r.ui, NOW_MS, true);
    assert_eq!(r.toasts.0.lock().unwrap().len(), 1, "張り直しても同じ気づきは出し直さない");
    peer.say("clear-perms");
}

/// 最小化している間も、並んだ「後で送る」は送られ、通知も出る。主の接続は送り終わるまで残り（監視と両方・サーバーは蹴らない）、
/// 送り終えたら閉じる。戻すと主の接続で一覧と会話が追い付く。
#[test]
fn a_minimized_window_still_sends_queued_text_and_toasts_then_catches_up() {
    let Some(mut peer) = Peer::spawn("saynotify", None) else { return };
    let mut r = Rig::new(&peer.addr());
    r.until(15.0, "PC がつながる", |r| r.model.pcs.first().is_some_and(|p| p.link == PcLink::Connected));
    r.until(10.0, "一覧が出る", |r| r.model.session(LID_A).is_some());
    r.ui.select(LID_A.to_owned());
    r.until(10.0, "会話の塊が出る", |r| r.has_text(LID_A, |t| t == "Aの発言"));
    peer.say("append A 考えています");
    r.until(10.0, "考え中になる", |r| r.model.session(LID_A).is_some_and(|s| s.state == SessionState::Working));
    r.push(Action::SendLater { session: LID_A.to_owned(), text: "最小化中に届く文".to_owned() });
    assert_eq!(detail(&r, LID_A).queued, ["最小化中に届く文"]);

    r.bridge.pump(&mut r.model, &mut r.ui, NOW_MS, true);
    assert_eq!(r.bridge.link_counts("pc-alpha"), Some((1, 1)), "並んだ文がある間は主も残し、通知の見張りも張る");
    peer.say("finish A これで作業は全部終わりました。次の指示をください");
    let end = Instant::now() + Duration::from_secs(40);
    let mut sent = None;
    while sent.is_none() || r.bridge.link_counts("pc-alpha") != Some((0, 1)) || r.toasts.0.lock().unwrap().is_empty() {
        assert!(Instant::now() < end, "最小化中に送れない・通知が出ない・主が閉じない: {sent:?} {:?} {:?}", r.bridge.link_counts("pc-alpha"), r.toasts.0.lock().unwrap());
        r.bridge.pump(&mut r.model, &mut r.ui, NOW_MS, true);
        sent = sent.or_else(|| peer.sayer(Duration::from_millis(50)));
    }
    assert_eq!(sent, Some(hex("最小化中に届く文")));
    assert_eq!(peer.sayer(Duration::from_millis(500)), None, "1 回だけ送る");
    assert_eq!(r.ui.draft_text(LID_A), "", "送れた文は欄へ戻さない");

    // 戻す → 主の接続で追い付く
    peer.say("finish A 戻した後に見える返事");
    r.until(20.0, "戻して追い付く", |r| r.bridge.link_counts("pc-alpha") == Some((1, 0)) && r.model.pcs[0].link == PcLink::Connected && r.has_text(LID_A, |t| t == "戻した後に見える返事"));
    assert!(detail(&r, LID_A).queued.is_empty());
}

// ---------------------------------------------------------------- 画面（egui_kittest）

struct Screen {
    bridge: Bridge,
    model: Model,
    ui: UiState,
}

/// 画面を本物の bridge につないだまま動かす: 一覧に会話が出る→押すと会話の塊が出る→打って Ctrl+Enter で帯に出る。
#[test]
fn screen_shows_real_sessions_and_opens_a_conversation() {
    let Some(mut peer) = Peer::spawn("real", None) else { return };
    let bridge = Bridge::new(vec![spec(&peer.addr())], Arc::new(|| {}), Arc::new(Recorder(Mutex::new(vec![]))));
    // サーバーの見本の会話は古いカード（最後に動いたのが大昔）＝動いていない会話。ここは一覧→会話の流れを見る試験なので、オフラインも出す
    let mut ui_state = UiState::new(None);
    ui_state.list_show_offline = true;
    let state = Screen { bridge, model: Model::default(), ui: ui_state };
    let mut h = Harness::builder()
        .with_size(egui::vec2(1100.0, 720.0))
        .with_context_setup(|ctx| {
            assert!(fonts::install(ctx).japanese.is_some());
        })
        .build_ui_state(
            |ui, s: &mut Screen| {
                ui::show(ui, &s.model, &mut s.ui);
                let p = s.bridge.pump(&mut s.model, &mut s.ui, NOW_MS, false);
                if p.changed {
                    ui.ctx().request_repaint();
                }
            },
            state,
        );
    let step_until = |h: &mut Harness<'_, Screen>, secs: f64, what: &str, pred: &dyn Fn(&Harness<'_, Screen>) -> bool| {
        let end = Instant::now() + Duration::from_secs_f64(secs);
        loop {
            h.step();
            if pred(h) {
                return;
            }
            assert!(Instant::now() < end, "画面に出ない: {what}");
            std::thread::sleep(Duration::from_millis(40));
        }
    };
    step_until(&mut h, 20.0, "一覧に会話A", &|h| h.query_by_label("会話A").is_some());
    assert!(h.query_by_label_contains("接続済み").is_some(), "PC のつながりが出る");
    h.get_by_label("会話A").click();
    step_until(&mut h, 15.0, "会話の塊 Aの発言", &|h| h.query_by_label("Aの発言").is_some());
    peer.say("finish A 画面で見える返事");
    step_until(&mut h, 15.0, "後から来た塊", &|h| h.query_all_by_label("画面で見える返事").count() > 0); // 一覧の2行目にも出る
    // 打って送る（Ctrl+Enter）→ サーバーの答えが帯に出る
    h.get_by_role(Role::MultilineTextInput).click();
    h.run();
    h.get_by_role(Role::MultilineTextInput).type_text("画面から送る");
    h.run();
    h.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::Enter);
    // Claude のアプリの会話も知らせ無しでそのまま送る
    step_until(&mut h, 20.0, "受け口の答えが帯に出る", &|h| h.state().ui.notice.as_deref().is_some_and(|n| !n.starts_with("送った")));
    assert!(h.state().bridge.state("pc-alpha").is_some());
}

// ---------------------------------------------------------------- 送る
// カードの担当（Claude のアプリのウィンドウへ打つ道）を記録するサーバー（peer.py の say・clisay）で、画面から送った字が
// ・Claude のアプリの会話＝カードの担当を通る（PC の画面で一瞬前に出る）・CLI の会話＝子の標準入力へ（カードの担当を通らない＝前に出ない）
// の別々の道へ csay として届き、csaid が返る事を見る。

fn hex(s: &str) -> String {
    s.bytes().map(|b| format!("{b:02x}")).collect()
}

impl Peer {
    /// カードの担当が呼ばれた字（16 進）を待つ。`wait` の間に来なければ None。
    fn sayer(&self, wait: Duration) -> Option<String> {
        let end = Instant::now() + wait;
        loop {
            let left = end.saturating_duration_since(Instant::now());
            match self.out.recv_timeout(left) {
                Ok(l) => {
                    if let Some(h) = l.strip_prefix("SAYER ") {
                        return Some(h.to_owned());
                    }
                }
                Err(_) => return None,
            }
        }
    }
}

fn sending(r: &Rig, lid: &str) -> Vec<(String, Option<String>)> {
    r.blocks(lid).into_iter().filter_map(|k| if let BlockKind::Sending { text, failed, .. } = k { Some((text, failed)) } else { None }).collect()
}

fn users(r: &Rig, lid: &str) -> Vec<String> {
    r.blocks(lid).into_iter().filter_map(|k| if let BlockKind::User(t) = k { Some(t) } else { None }).collect()
}

/// Claude のアプリの会話: 画面から送った字が csay としてカードの担当へ届く・送った瞬間に「送信中」で末尾に出る・サーバーが記録に書いたら本物に置き換わる・
/// 断られたら「送れませんでした（訳）」・「/」の一覧はサーバーの言う物だけ。
#[test]
fn app_conversation_send_echoes_at_once_and_reaches_the_app_path() {
    let Some(mut peer) = Peer::spawn("say", None) else { return };
    let mut r = Rig::new(&peer.addr());
    r.until(15.0, "PC がつながる", |r| r.model.pcs.first().is_some_and(|p| p.link == PcLink::Connected));
    assert!(r.model.caps.can_send, "受け口の caps（conv convsay）で打てる");
    r.until(10.0, "一覧が出る", |r| r.model.sessions.len() == 2);
    r.ui.select(LID_A.to_owned());
    r.until(10.0, "会話の塊が出る", |r| r.has_text(LID_A, |t| t == "Aの発言"));
    peer.say("finish A これで作業は全部終わりました。次の指示をください");
    r.until(10.0, "終わる", |r| r.model.session(LID_A).is_some_and(|s| s.state == SessionState::Done));
    let d = detail(&r, LID_A);
    assert!(d.front_on_send, "Claude のアプリの会話は送ると前に出る");
    assert!(!d.filling, "考え中の知らせ cs が来た＝見始めの塊は揃った");
    // 「/」の一覧: サーバーが言う物（スキル 2 つ＋組み込み）だけ
    r.until(10.0, "「/」の一覧が出る", |r| r.model.detail(LID_A).and_then(|d| d.slash.as_ref()).is_some_and(|v| v.len() >= 2));
    let names: Vec<String> = detail(&r, LID_A).slash.unwrap().iter().map(|e| e.name.clone()).collect();
    assert!(names.contains(&"commit".to_owned()) && names.contains(&"review".to_owned()) && names.contains(&"context".to_owned()), "{names:?}");

    // 送る: すぐ末尾に「送信中」・カードの担当へ csay が届く・csaid ok の帯
    r.push(Action::Send { session: LID_A.to_owned(), text: "こんにちは".to_owned() });
    assert_eq!(sending(&r, LID_A), vec![("こんにちは".to_owned(), None)], "送った瞬間に出る（受け口の答えを待たない）");
    assert!(matches!(r.blocks(LID_A).last(), Some(BlockKind::Sending { .. })), "会話の末尾");
    assert_eq!(peer.sayer(Duration::from_secs(15)), Some(hex("こんにちは")), "Claude のアプリの会話は札の係へ（PC の画面で前に出る道）");
    let said = r.answer_band();
    assert!(said.contains("送りました"), "csaid ok: {said}");
    assert_eq!(sending(&r, LID_A).len(), 1, "受け口が受けても、本物の発言の塊が届くまでは残す");
    // アプリが記録に書く＝本物の塊が届き、仮の表示は置き換わる（二重にならない）
    peer.say("user A こんにちは");
    r.until(10.0, "本物の塊が届く", |r| users(r, LID_A).iter().any(|t| t == "こんにちは"));
    r.until(5.0, "仮の表示が消える", |r| sending(r, LID_A).is_empty());
    assert_eq!(users(&r, LID_A).iter().filter(|t| *t == "こんにちは").count(), 1);

    // 「/」の命令: 一覧にある名前はカードの担当へ・一覧に無い物（/clear）は送らずに断る（AI が答え終わってから＝サーバーは考え中の会話へ打たない）
    peer.say("finish A こんにちは、了解しました。続きの作業を進めてよいですか");
    r.until(10.0, "答え終わる", |r| r.model.session(LID_A).is_some_and(|s| s.state == SessionState::Done));
    r.until(10.0, "前の送りの答え", |r| r.bridge.state("pc-alpha").is_some_and(|s| s.say_wait.is_empty()));
    r.ui.notice = None;
    r.push(Action::Send { session: LID_A.to_owned(), text: "/commit 全部".to_owned() });
    assert_eq!(peer.sayer(Duration::from_secs(15)), Some(hex("/commit 全部")));
    r.push(Action::Send { session: LID_A.to_owned(), text: "/clear".to_owned() });
    assert!(r.notice().contains("この文は送れません"), "{}", r.notice());
    assert_eq!(peer.sayer(Duration::from_millis(500)), None, "一覧に無い / は受け口へ送らない");
    r.until(10.0, "前の送りの答え", |r| r.bridge.state("pc-alpha").is_some_and(|s| s.say_wait.is_empty()));

    // 断られた送り（考え中の会話へはサーバーが打たない＝running）: 末尾の仮の表示が「送れませんでした（訳）」になる
    peer.say("append A 考えています");
    r.until(10.0, "考え中になる", |r| r.model.session(LID_A).is_some_and(|s| s.state == SessionState::Working));
    r.push(Action::Send { session: LID_A.to_owned(), text: "今は断られる".to_owned() });
    r.until(15.0, "断られた印", |r| sending(r, LID_A).iter().any(|(t, f)| t == "今は断られる" && f.as_ref().is_some_and(|w| w.contains("考え中"))));
    assert_eq!(peer.sayer(Duration::from_millis(500)), None, "断られた字は札の係へ渡らない");
}

/// 並んだ文（後で送る）: 本物のサーバー（pc_remote.py の `_csay`）が考え中の会話の csay を `running` と断る＝「今すぐ送る」は断られて並びの元の番へ戻り、訳が帯に出る・
/// 並びは queue.json に書かれて、アプリを開き直しても戻る（戻した文は保留＝人が「今すぐ送る」を押すまでカードの担当へ届かない）。
#[test]
fn queued_text_is_refused_by_the_real_receiver_while_busy_and_survives_a_restart() {
    let Some(mut peer) = Peer::spawn("say", None) else { return };
    let qpath = std::env::temp_dir().join(format!("tact-queue-bridge-{}", std::process::id())).join("queue.json");
    let _ = std::fs::remove_dir_all(qpath.parent().unwrap());
    let queue_of = |r: &Rig| detail(r, LID_A).queued;
    {
        let mut r = Rig::new(&peer.addr());
        r.bridge.attach_queue(qpath.clone());
        r.until(15.0, "PC がつながる", |r| r.model.pcs.first().is_some_and(|p| p.link == PcLink::Connected));
        r.until(10.0, "一覧が出る", |r| r.model.sessions.len() == 2);
        r.ui.select(LID_A.to_owned());
        r.until(10.0, "会話の塊が出る", |r| r.has_text(LID_A, |t| t == "Aの発言"));
        peer.say("append A 考えています");
        r.until(10.0, "考え中になる", |r| r.model.session(LID_A).is_some_and(|s| s.state == SessionState::Working));
        r.push(Action::SendLater { session: LID_A.to_owned(), text: "あとで1".to_owned() });
        r.push(Action::SendLater { session: LID_A.to_owned(), text: "あとで2".to_owned() });
        r.push(Action::SendLater { session: LID_A.to_owned(), text: "あとで3".to_owned() });
        assert_eq!(queue_of(&r), ["あとで1", "あとで2", "あとで3"]);
        // 並べ替え・消す（サーバーへは何も送らない）
        r.push(Action::QueueMove { session: LID_A.to_owned(), from: 2, to: 0, text: "あとで3".to_owned() });
        r.push(Action::QueueRemove { session: LID_A.to_owned(), index: 2, text: "あとで2".to_owned() });
        assert_eq!(queue_of(&r), ["あとで3", "あとで1"]);
        // 今すぐ送る: サーバーは考え中の会話へ打たない（running）＝断られて、同じ番へ戻る
        r.ui.notice = None;
        r.push(Action::QueueNow { session: LID_A.to_owned(), index: 1, text: "あとで1".to_owned() });
        r.until(15.0, "受け口の断りが帯に出る", |r| r.notice().contains("戻しました"));
        assert!(r.notice().contains("作業中"), "訳: {}", r.notice());
        assert_eq!(queue_of(&r), ["あとで3", "あとで1"], "断られた字は元の番へ");
        assert_eq!(peer.sayer(Duration::from_millis(500)), None, "断られた字は札の係へ渡らない");
        // 並びが書かれている
        let saved = app::queue_store::load(&qpath).expect("queue.json");
        assert_eq!(saved.pcs["pc-alpha"][LID_A], ["あとで3", "あとで1"]);
    }
    // アプリを開き直す（古い接続は閉じる）: 並びが戻る（保留）
    let mut r = Rig::new(&peer.addr());
    r.bridge.attach_queue(qpath.clone());
    r.until(20.0, "PC がつながる", |r| r.model.pcs.first().is_some_and(|p| p.link == PcLink::Connected));
    r.until(10.0, "一覧が出る", |r| r.model.sessions.len() == 2);
    r.ui.select(LID_A.to_owned());
    r.until(10.0, "会話の塊が出る", |r| r.has_text(LID_A, |t| t == "Aの発言"));
    assert_eq!(queue_of(&r), ["あとで3", "あとで1"], "再起動後も並びが残る");
    peer.say("finish A これで作業は全部終わりました。次の指示をください");
    r.until(20.0, "止まる", |r| r.model.session(LID_A).is_some_and(|s| s.state == SessionState::Done));
    // 止まっている会話への「今すぐ送る」は、本物のサーバーが通す（落ち着くのを待たない）＝2番目の文が先にカードの担当へ届き、並びから外れる
    r.push(Action::QueueNow { session: LID_A.to_owned(), index: 1, text: "あとで1".to_owned() });
    assert_eq!(peer.sayer(Duration::from_secs(15)), Some(hex("あとで1")), "止まっている会話へは今すぐ届く");
    assert_eq!(queue_of(&r), ["あとで3"]);
    // 残りは前の起動の文＝保留。止まって落ち着いても自動では届かない
    let end = Instant::now() + Duration::from_secs(8);
    while Instant::now() < end {
        r.pump();
        assert_eq!(peer.sayer(Duration::from_millis(100)), None, "前の起動の文は、押すまで送らない");
    }
    assert_eq!(queue_of(&r), ["あとで3"]);
    r.push(Action::QueueNow { session: LID_A.to_owned(), index: 0, text: "あとで3".to_owned() });
    assert_eq!(peer.sayer(Duration::from_secs(15)), Some(hex("あとで3")), "押したら届く");
    let _ = std::fs::remove_dir_all(qpath.parent().unwrap());
}

/// CLI の会話: 同じサーバーで、CLI の会話への csay はカードの担当を通らない（子の標準入力へ送る＝PC の画面に出ない）・Claude のアプリの会話は通る。
/// 画面からの送りは、CLI の会話では前に出す知らせを出さない。
#[test]
fn cli_conversation_send_does_not_go_through_the_app_path() {
    let Some(mut peer) = Peer::spawn("clisay", None) else { return };
    let mut r = Rig::new(&peer.addr());
    r.until(15.0, "PC がつながる", |r| r.model.pcs.first().is_some_and(|p| p.link == PcLink::Connected));
    r.until(15.0, "作業フォルダの候補が出る", |r| !r.model.new_session.folders.is_empty());
    let folder = r.model.new_session.folders[0].clone();
    r.push(Action::NewSession { pc: "pc-alpha".into(), ai: AiKind::Claude, folder: folder.path.clone(), model: None, effort: None, permission: PermissionMode::AskEach, orchestra: Orchestra::None, text: "はじめまして".into(), files: vec![] });
    r.until(20.0, "始めた会話が選ばれる", |r| r.ui.selected().is_some());
    let cli = r.ui.selected().unwrap().to_owned();
    r.until(20.0, "最初の答えの塊が出る", |r| r.has_text(&cli, |t| t == "クロードの答え"));
    r.until(20.0, "止まる（Idle）", |r| r.model.session(&cli).is_some_and(|s| s.state == SessionState::Done));
    assert!(!detail(&r, &cli).front_on_send, "CLI の会話は前に出さずに送れる");
    // サーバー（caps `slash2`）は CLI の会話にも「/」の一覧を返す（Claude のアプリの会話の `slash` とは別の口）
    r.until(15.0, "CLI の会話の「/」の一覧が出る", |r| r.model.detail(&cli).and_then(|d| d.slash.as_ref()).is_some_and(|v| !v.is_empty()));
    // 送る: 仮の表示がすぐ出る・カードの担当は呼ばれない・子の標準入力へ届いて本物の塊に置き換わる
    let t0 = Instant::now();
    loop {
        r.ui.notice = None;
        r.push(Action::Send { session: cli.clone(), text: "続けてください".to_owned() });
        if sending(&r, &cli).iter().any(|(t, f)| t == "続けてください" && f.is_none()) {
            break;
        }
        assert!(t0.elapsed() < Duration::from_secs(20), "送れない: {}", r.notice());
        std::thread::sleep(Duration::from_millis(300));
    }
    let n = r.answer_band();
    assert!(n.contains("送りました"), "{n}");
    r.until(20.0, "本物の塊に置き換わる", |r| users(r, &cli).iter().any(|t| t == "続けてください") && sending(r, &cli).iter().all(|(t, _)| t != "続けてください"));
    assert_eq!(peer.sayer(Duration::from_millis(800)), None, "CLI の会話の csay は札の係（PC の画面へ打つ道）を通らない＝前に出ない");
    // 同じサーバーの Claude のアプリの会話は、カードの担当を通る
    r.ui.select(LID_A.to_owned());
    r.until(10.0, "Aの塊", |r| r.has_text(LID_A, |t| t == "Aの発言"));
    peer.say("finish A これで作業は全部終わりました。次の指示をください");
    r.until(10.0, "Aが終わる", |r| r.model.session(LID_A).is_some_and(|s| s.state == SessionState::Done));
    assert!(detail(&r, LID_A).front_on_send);
    r.push(Action::Send { session: LID_A.to_owned(), text: "アプリの会話へ".to_owned() });
    assert_eq!(peer.sayer(Duration::from_secs(15)), Some(hex("アプリの会話へ")));
}

/// 画面: Claude のアプリの会話へは知らせ無しでそのまま送れて（カードの担当へ届く・答えが出る・次も送れる）、
/// 「/」を打つと一覧が出て、選ぶと「/名前 」が入る。
#[test]
fn screen_sends_straight_to_an_app_conversation_and_offers_slash() {
    let Some(mut peer) = Peer::spawn("clisay", None) else { return };
    let bridge = Bridge::new(vec![spec(&peer.addr())], Arc::new(|| {}), Arc::new(Recorder(Mutex::new(vec![]))));
    // サーバーの見本の会話は古いカード（最後に動いたのが大昔）＝動いていない会話。ここは一覧→会話の流れを見る試験なので、オフラインも出す
    let mut ui_state = UiState::new(None);
    ui_state.list_show_offline = true;
    let state = Screen { bridge, model: Model::default(), ui: ui_state };
    let mut h = Harness::builder()
        .with_size(egui::vec2(1100.0, 720.0))
        .with_context_setup(|ctx| {
            assert!(fonts::install(ctx).japanese.is_some());
        })
        .build_ui_state(
            |ui, s: &mut Screen| {
                ui::show(ui, &s.model, &mut s.ui);
                let p = s.bridge.pump(&mut s.model, &mut s.ui, NOW_MS, false);
                if p.changed {
                    ui.ctx().request_repaint();
                }
            },
            state,
        );
    let step_until = |h: &mut Harness<'_, Screen>, secs: f64, what: &str, pred: &dyn Fn(&Harness<'_, Screen>) -> bool| {
        let end = Instant::now() + Duration::from_secs_f64(secs);
        loop {
            h.step();
            if pred(h) {
                return;
            }
            assert!(Instant::now() < end, "画面に出ない: {what}");
            std::thread::sleep(Duration::from_millis(40));
        }
    };
    step_until(&mut h, 20.0, "一覧に会話A", &|h| h.query_by_label("会話A").is_some());
    h.get_by_label("会話A").click();
    step_until(&mut h, 15.0, "会話の塊", &|h| h.query_by_label("Aの発言").is_some());
    peer.say("finish A これで作業は全部終わりました。次の指示をください");
    step_until(&mut h, 15.0, "終わりの塊と「/」の一覧", &|h| {
        h.state().model.detail(LID_A).is_some_and(|d| d.slash.as_ref().is_some_and(|v| !v.is_empty())) && h.state().model.session(LID_A).is_some_and(|s| s.state == SessionState::Done)
    });
    // 「/」を打つと一覧が出る・「/co」で絞れる・押すと「/commit 」が入る
    h.get_by_role(Role::MultilineTextInput).click();
    h.run();
    h.get_by_role(Role::MultilineTextInput).type_text("/co");
    step_until(&mut h, 5.0, "一覧の commit", &|h| h.query_all_by_label_contains("/commit").count() > 0);
    assert_eq!(h.query_all_by_label_contains("/review").count(), 0, "絞り込み");
    for _ in 0..4 {
        h.step(); // 一覧が出て下の欄が伸びた後の位置が落ち着くまで（出た回の骨組みは 1 つ前の位置）
    }
    h.get_by_label_contains("/commit").click();
    step_until(&mut h, 5.0, "欄に /commit が入る", &|h| h.state().ui.drafts.get(LID_A).is_some_and(|d| d == "/commit "));
    h.get_by_role(Role::MultilineTextInput).type_text("全部");
    h.run();
    // 送る→知らせは出ず、そのままカードの担当へ届く
    h.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::Enter);
    step_until(&mut h, 10.0, "送った", &|h| h.state().ui.drafts.get(LID_A).is_none());
    assert_eq!(peer.sayer(Duration::from_secs(15)), Some(hex("/commit 全部")), "知らせ無しで札の係へ csay が届く");
    assert!(h.query_by_label_contains("一瞬前に出ます").is_none());
    assert!(h.query_by_label("このまま送る").is_none());
    step_until(&mut h, 15.0, "受け口の答え", &|h| h.state().ui.notice.as_deref().is_some_and(|n| n.contains("送りました")));
    step_until(&mut h, 15.0, "前の送りの答えを待ち終える", &|h| h.state().bridge.state("pc-alpha").is_some_and(|s| s.say_wait.is_empty()));
    // アプリが記録に書き（本物の塊が届く）・AI が答え終わる＝次を送れる
    peer.say("user A /commit 全部");
    peer.say("finish A 了解しました。そのまま進めます。次の指示をください");
    step_until(&mut h, 15.0, "答え終わる", &|h| h.state().model.session(LID_A).is_some_and(|s| s.state == SessionState::Done));
    h.get_by_role(Role::MultilineTextInput).click();
    h.run();
    h.get_by_role(Role::MultilineTextInput).type_text("二回目");
    h.run();
    h.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::Enter);
    step_until(&mut h, 10.0, "二回目を送った", &|h| h.state().ui.drafts.get(LID_A).is_none());
    assert_eq!(peer.sayer(Duration::from_secs(15)), Some(hex("二回目")), "次もそのまま送れる");
    assert!(h.query_by_label_contains("一瞬前に出ます").is_none());
}

/// 試験用の偽の鍵の包み（置き場の動きだけを見る・本物の DPAPI は使わない）。
struct XorWrap;

impl pc_core::store::KeyWrap for XorWrap {
    fn wrap(&self, plain: &[u8], _entropy: &[u8]) -> Result<Vec<u8>, String> {
        Ok(plain.iter().map(|b| b ^ 0x5a).collect())
    }
    fn unwrap(&self, wrapped: &[u8], _entropy: &[u8]) -> Result<Vec<u8>, String> {
        Ok(wrapped.iter().map(|b| b ^ 0x5a).collect())
    }
}

/// 設定画面の「登録を削除」: bridge が `pcs.json` からその PC を外し・その PC のスレッドを止め・一覧と開いている会話も消える。
#[test]
fn removing_a_registration_drops_it_from_the_store_and_stops_its_link() {
    let Some(peer) = Peer::spawn("real", None) else { return };
    let dir = std::env::temp_dir().join(format!("pc-client-bridge-rm-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("pcs.json");
    let blob = format!(
        r#"{{"v":1,"kind":"pcclient","host":"pc-alpha","label":"開発","addrs":["10.0.41.22","100.64.0.102"],"port":18777,"pin":"{}","dev":"x7pro","key":"{}"}}"#,
        "ab".repeat(32),
        "07".repeat(32)
    );
    let store = pc_core::store::PcStore::open(path.clone(), Box::new(XorWrap));
    store.import(&blob).unwrap();
    assert_eq!(store.list().unwrap().len(), 1);

    let mut r = Rig::new(&peer.addr());
    r.bridge.set_store(pc_core::store::PcStore::open(path.clone(), Box::new(XorWrap)));
    r.until(15.0, "PC がつながる・一覧が出る", |r| r.model.pcs.first().is_some_and(|p| p.link == PcLink::Connected) && r.model.sessions.len() == 2);
    r.ui.select(LID_A.to_owned());
    r.until(10.0, "会話の塊が出る", |r| r.has_text(LID_A, |t| t == "Aの発言"));
    assert_eq!(r.bridge.link_counts("pc-alpha"), Some((1, 0)));

    // 削除を頼む（設定画面が2回押しの後にやる事）→ bridge が受ける
    r.ui.request_pc_removal("pc-alpha", "開発");
    r.pump();
    assert!(store.list().unwrap().is_empty(), "pcs.json からその PC が外れる");
    assert!(r.bridge.state("pc-alpha").is_none() && r.bridge.link_counts("pc-alpha").is_none(), "糸ごと外れる");
    assert!(r.model.pcs.is_empty() && r.model.sessions.is_empty() && r.model.detail(LID_A).is_none(), "一覧・会話も消える");
    assert!(r.ui.selected().is_none(), "開いていた会話の選びが外れる");
    assert!(r.notice().contains("登録を削除しました"), "{}", r.notice());
    // 続けて回しても落ちない・知らない PC の削除は何も起こさない
    r.ui.request_pc_removal("pc-alpha", "開発");
    r.pump();
    let _ = std::fs::remove_dir_all(&dir);
}

/// 覚えた網内の住所につながらず登録の住所で通ったら、覚え（near.json）を消す（次の起動で同じ待ちを払わない）。
#[test]
fn a_remembered_lan_address_that_stopped_answering_is_forgotten() {
    let Some(peer) = Peer::spawn("real", None) else { return };
    let dir = std::env::temp_dir().join(format!("pc-client-bridge-near-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let near = dir.join("near.json");
    let dead = format!("127.0.0.1:{}", free_port());
    std::fs::write(&near, format!(r#"{{"pc-alpha":"{dead}"}}"#)).unwrap();

    // 起動の時に覚えを読んだ形（`from_store` は本番の置き場を使うので、覚えは手で持たせる）
    let mut s = spec(&peer.addr());
    s.cfg.prefer = Some(dead.clone());
    let toasts = Arc::new(Recorder(Mutex::new(vec![])));
    let mut bridge = Bridge::new(vec![s], Arc::new(|| {}), toasts.clone());
    bridge.set_store(pc_core::store::PcStore::open(dir.join("pcs.json"), Box::new(XorWrap)));
    let mut r = Rig { bridge, model: Model::default(), ui: UiState::new(None), toasts };
    r.until(20.0, "登録の住所でつながり、覚えが消える", |r| {
        r.model.pcs.first().is_some_and(|p| p.link == PcLink::Connected) && std::fs::read_to_string(&near).is_ok_and(|s| !s.contains(&dead))
    });
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------- 画面共有（見る）
// サーバーは本物・撮り手だけ偽（peer.py の screen）。サーバーが読んだ `view` の行は `VIEW <番号> <範囲> <質> <幅>` で返ってくる。

const LID_B: &str = "local_0000000b-0000-4000-8000-00000000000b";
/// PC_CLIENT_PEER_OTHER のサーバーの会話A（2 台目の PC 用）。
const LID_OTHER: &str = "local_0000000a-0000-4000-8000-00000000000c";

struct Share {
    bridge: Bridge,
    model: Model,
    ui: UiState,
    /// ウィンドウを隠した（最小化）＝`main.rs` の `logic` の道（画面は描かない）。
    hidden: bool,
    /// この PC の画面がロックされた。
    locked: bool,
    /// 画面共有の別のウィンドウを最小化した（`main.rs` はウィンドウの取っ手で見る）。
    window_min: bool,
}

fn share_harness(specs: Vec<PcSpec>) -> Harness<'static, Share> {
    share_harness_sized(specs, egui::vec2(1600.0, 900.0), Arc::new(|| {}))
}

fn share_harness_sized(specs: Vec<PcSpec>, size: egui::Vec2, wake: Arc<dyn Fn() + Send + Sync>) -> Harness<'static, Share> {
    let bridge = Bridge::new(specs, wake, Arc::new(Recorder(Mutex::new(vec![]))));
    let mut ui_state = UiState::new(None);
    ui_state.list_show_offline = true;
    Harness::builder()
        .with_size(size)
        .with_context_setup(|ctx| {
            assert!(fonts::install(ctx).japanese.is_some());
        })
        .build_ui_state(
            |ui, s: &mut Share| {
                // 本体が隠れていても、別のウィンドウがあれば画面は描かれる（eframe は見える子があれば `ui` を呼ぶ）
                if !s.hidden || s.ui.screen_window_open() {
                    ui::show(ui, &s.model, &mut s.ui);
                }
                s.bridge.set_screen_window(if s.window_min { None } else { s.ui.screen_window_pc(|_| false) });
                s.bridge.set_screen_list(!s.window_min && s.ui.screen_picker_visible(|_| false));
                s.bridge.pump_locked(&mut s.model, &mut s.ui, NOW_MS, s.hidden, s.locked);
            },
            Share { bridge, model: Model::default(), ui: ui_state, hidden: false, locked: false, window_min: false },
        )
}

/// `secs` の間コマを回し、サーバーが読んだ `view` の行（`VIEW ` を除いた残り）を集める。
fn run_for(h: &mut Harness<'_, Share>, peer: &Peer, secs: f64) -> Vec<String> {
    let end = Instant::now() + Duration::from_secs_f64(secs);
    let mut got = Vec::new();
    loop {
        h.step();
        got.extend(std::iter::from_fn(|| peer.out.try_recv().ok()).filter_map(|l| l.strip_prefix("VIEW ").map(str::to_owned)));
        if Instant::now() >= end {
            return got;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// `pred` が真になるまで回し、それまでの `view` の行を返す。
fn run_until(h: &mut Harness<'_, Share>, peer: &Peer, what: &str, mut pred: impl FnMut(&Harness<'_, Share>, &[String]) -> bool) -> Vec<String> {
    let end = Instant::now() + Duration::from_secs(20);
    let mut got = Vec::new();
    loop {
        got.extend(run_for(h, peer, 0.02));
        if pred(h, &got) {
            return got;
        }
        assert!(Instant::now() < end, "待ちきれない: {what}・view: {got:?}・帯: {:?}・画面: {:?}", h.state().ui.notice, h.state().model.screens);
    }
}

fn is_off(line: &str) -> bool {
    line.split(' ').nth(1) == Some("off")
}

fn width_of(line: &str) -> u32 {
    line.split(' ').nth(3).and_then(|w| w.parse().ok()).unwrap_or(0)
}

fn picture_of(h: &Harness<'_, Share>, pc: &str) -> Option<(u64, [usize; 2])> {
    h.state().model.screens.get(pc).and_then(|s| s.picture.latest()).map(|p| (p.frame_id, p.image.resolution()))
}

/// 作った模様の JPEG をサーバーの撮り手へ置く。
fn put_shot(peer: &mut Peer, w: u32, h: u32) {
    let img = image::RgbImage::from_fn(w, h, |x, y| image::Rgb([(x * 7 % 256) as u8, (y * 11 % 256) as u8, 120]));
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 60).encode_image(&img).unwrap();
    let f = pc_core::proto::ScreenFrame::from_jpeg(0, w, h, &jpeg);
    peer.say(&format!("shot {w} {h} {}", f.base64()));
}

/// 会話を選び、右のサイドバーの「画面共有」を開く。
fn open_screen(h: &mut Harness<'_, Share>, peer: &Peer, pc: &str, lid: &str) {
    run_until(h, peer, "会話が一覧に出る", |h, _| h.state().model.session(lid).is_some_and(|s| s.pc_id == pc));
    let s = h.state_mut();
    s.ui.select(lid.to_owned());
    s.ui.side_open = true;
    s.ui.tab = ui::SideTab::Screen;
}

/// 映し始め（`view 0 full …`）が届き、画像が出て番号を言う所まで回す。返り値＝最初に頼んだ幅。
fn start_viewing(h: &mut Harness<'_, Share>, peer: &Peer, pc: &str) -> u32 {
    let got = run_until(h, peer, "映して・絵が届く・受けた番号を言う", |h, v| {
        picture_of(h, pc).is_some() && v.iter().any(|l| l.starts_with("0 full ")) && v.iter().any(|l| !l.starts_with("0 ") && !is_off(l))
    });
    assert_eq!(got.iter().filter(|l| l.starts_with("0 full ")).count(), 1, "二重に始めない: {got:?}");
    width_of(got.iter().find(|l| l.starts_with("0 full ")).unwrap())
}

/// やめる操作の後: `off` が 1 回出て、その後は何も言わない（言い続けも止まる）。
fn expect_stopped(h: &mut Harness<'_, Share>, peer: &Peer, pc: &str, what: &str) {
    let got = run_until(h, peer, &format!("{what}: off が出る"), |_, v| v.iter().any(|l| is_off(l)));
    assert_eq!(got.iter().filter(|l| is_off(l)).count(), 1, "{what}: {got:?}");
    let after = run_for(h, peer, 2.4);
    assert!(after.is_empty(), "{what}: やめた後も言っている {after:?}");
    assert!(picture_of(h, pc).is_none(), "{what}: 古い画面は残さない");
}

/// ウィンドウを隠した時は、主の接続を閉じる方が `off` の書き出しより先になる事がある（閉じればサーバーは撮るのをやめる）。
/// `off` か切断のどちらかで止まった事にする。
fn expect_stopped_or_closed(h: &mut Harness<'_, Share>, peer: &Peer, pc: &str, what: &str) {
    let got = run_until(h, peer, &format!("{what}: off か切断"), |h, v| v.iter().any(|l| is_off(l)) || h.state().bridge.link_counts(pc).is_some_and(|(main, _)| main == 0));
    let after = run_for(h, peer, 2.4);
    let all: Vec<&String> = got.iter().chain(&after).collect();
    assert!(all.iter().filter(|l| is_off(l)).count() <= 1, "{what}: {all:?}");
    assert!(after.iter().all(|l| is_off(l)), "{what}: やめた後も言っている {after:?}");
    assert!(picture_of(h, pc).is_none(), "{what}: 古い画面は残さない");
}

/// 画面共有の欄のボタンを押す。行に出ていなければ「⋯」のメニューを開いてから。
fn tool_click(h: &mut Harness<'_, Share>, label: &str) {
    if h.query_by_label(label).is_none() {
        open_more(h);
    }
    h.get_by_label(label).click();
}

/// 「⋯」のメニューを開く（会話の頭にも同じ名前があるので、一番右の物・フォーカスを動かさない押し方）。
fn open_more(h: &mut Harness<'_, Share>) {
    h.query_all_by_role_and_label(Role::Button, "ほかの操作").max_by(|a, b| a.rect().left().total_cmp(&b.rect().left())).expect("⋯").click_accesskit();
    h.step();
    h.step();
}

#[test]
fn pressing_the_screen_already_shown_keeps_the_picture_and_changing_it_says_off_first() {
    let Some(mut peer) = Peer::spawn("screen", None) else { return };
    put_shot(&mut peer, 320, 180);
    let mut h = share_harness(vec![spec(&peer.addr())]);
    open_screen(&mut h, &peer, "pc-alpha", LID_A);
    start_viewing(&mut h, &peer, "pc-alpha");
    // 押された形のボタン（選ぶ前は主の画面）をもう一度押しても、何も変わらない
    for button in ["画面 1", "画面 1"] {
        tool_click(&mut h, button);
        let got = run_for(&mut h, &peer, 1.5);
        assert!(got.iter().all(|l| !is_off(l) && !l.starts_with("0 ")), "{button}: {got:?}");
        assert!(picture_of(&h, "pc-alpha").is_some(), "{button}: 絵が消えた");
    }
    // ほかの画面へ替える時は、やめてから 0 で言い直す（サーバーは同じ範囲・同じ画像なら送り直さないため）
    for (button, mode) in [("画面 2", " full:2 "), ("画面 1", " full:1 ")] {
        tool_click(&mut h, button);
        let got = run_until(&mut h, &peer, button, |h, v| v.iter().any(|l| l.contains(mode)) && picture_of(h, "pc-alpha").is_some());
        let off = got.iter().position(|l| is_off(l)).unwrap_or_else(|| panic!("{button}: off が無い {got:?}"));
        assert!(got[off + 1].starts_with("0 ") && got[off + 1].contains(mode), "{button}: {got:?}");
        let got = run_for(&mut h, &peer, 1.5);
        assert!(got.iter().all(|l| !is_off(l)), "{button}: {got:?}");
        tool_click(&mut h, button);
        let got = run_for(&mut h, &peer, 1.5);
        assert!(got.iter().all(|l| !is_off(l) && !l.starts_with("0 ")), "{button} をもう一度: {got:?}");
        assert!(picture_of(&h, "pc-alpha").is_some(), "{button} をもう一度: 絵が消えた");
    }
}

/// つなぎ直した後は、画面の一覧が届くまで主の画面を頼み、届いた後に覚えた番号を言う。その番号が主の画面でも画像は残る。
#[test]
fn a_remembered_screen_number_that_applies_after_a_reconnect_does_not_lose_the_picture() {
    let Some(mut peer) = Peer::spawn("screen", None) else { return };
    let port = peer.port;
    put_shot(&mut peer, 320, 180);
    let mut h = share_harness(vec![spec(&peer.addr())]);
    open_screen(&mut h, &peer, "pc-alpha", LID_A);
    start_viewing(&mut h, &peer, "pc-alpha");
    for (button, mode) in [("画面 2", " full:2 "), ("画面 1", " full:1 ")] {
        tool_click(&mut h, button);
        run_until(&mut h, &peer, button, |h, v| v.iter().any(|l| l.contains(mode)) && picture_of(h, "pc-alpha").is_some());
    }
    peer.kill();
    let end = Instant::now() + Duration::from_secs(20);
    while h.state().model.screens.get("pc-alpha").is_none_or(|s| s.state != ScreenState::Cut) {
        assert!(Instant::now() < end, "切れない");
        h.step();
        std::thread::sleep(Duration::from_millis(20));
    }
    let Some(mut peer) = Peer::spawn_env("screen", &[("PC_CLIENT_PEER_PORT", &port.to_string()), ("PC_CLIENT_PEER_MONS_LATER", "1")]) else { return };
    put_shot(&mut peer, 320, 180);
    start_viewing(&mut h, &peer, "pc-alpha");
    peer.say("mons");
    run_until(&mut h, &peer, "覚えた番号を言う", |_, v| v.iter().any(|l| l.contains(" full:1 ")));
    let _ = run_for(&mut h, &peer, 1.5);
    assert!(picture_of(&h, "pc-alpha").is_some(), "絵が消えたまま");
}

#[test]
fn the_screen_is_asked_once_then_every_second_and_the_drawn_frame_is_acknowledged() {
    let Some(mut peer) = Peer::spawn("screen", None) else { return };
    put_shot(&mut peer, 320, 180);
    let mut h = share_harness(vec![spec(&peer.addr())]);
    open_screen(&mut h, &peer, "pc-alpha", LID_A);
    let width = start_viewing(&mut h, &peer, "pc-alpha");
    // 右の欄（幅 400 点）の画像の画素数ちょうどを頼む
    assert!((320..=400).contains(&width), "{width}");
    assert_eq!(picture_of(&h, "pc-alpha").map(|p| p.1), Some([320, 180]));
    assert!(h.query_by_label("PC の画面").is_some());
    // 画像が変わらない間も 1 秒ごとに言い続ける
    let got = run_for(&mut h, &peer, 3.2);
    assert!((3..=5).contains(&got.len()), "1 秒ごと: {got:?}");
    assert!(got.iter().all(|l| l.starts_with("1 full 80 ")), "{got:?}");
    // 画像が変われば、描いた番号をすぐ言う
    put_shot(&mut peer, 320, 180);
    run_until(&mut h, &peer, "次の絵を受けた", |_, v| v.iter().any(|l| l.starts_with("2 full ")));
    // 欄を広げると、落ち着いてから幅を言い直す（映し直さない）
    h.state_mut().ui.drawer_w = 640.0;
    let got = run_until(&mut h, &peer, "広い幅", |_, v| v.iter().any(|l| width_of(l) >= 576));
    assert!(got.iter().all(|l| width_of(l) <= 640), "{got:?}");
    assert!(got.iter().all(|l| !is_off(l) && !l.starts_with("0 ")), "{got:?}");
    // 画面が 2 枚ある PC は番号で選べる（選ぶと full:2・前の画面の画像は消える）
    tool_click(&mut h, "画面 2");
    run_until(&mut h, &peer, "2 枚目", |h, v| v.iter().any(|l| l.contains(" full:2 ")) && picture_of(h, "pc-alpha").is_some());
}

#[test]
fn every_way_of_leaving_the_screen_says_off_and_coming_back_asks_again() {
    let Some(mut peer) = Peer::spawn("screen", None) else { return };
    put_shot(&mut peer, 320, 180);
    let mut h = share_harness(vec![spec(&peer.addr())]);
    open_screen(&mut h, &peer, "pc-alpha", LID_A);
    start_viewing(&mut h, &peer, "pc-alpha");
    type Act = fn(&mut Share, bool);
    let ways: [(&str, Act); 6] = [
        ("右の欄を閉じた", |s, on| s.ui.side_open = !on),
        ("別のタブ", |s, on| s.ui.tab = if on { ui::SideTab::Details } else { ui::SideTab::Screen }),
        ("設定を開いた", |s, on| s.ui.settings_open = on),
        ("最小化（描かない回）", |s, on| s.hidden = on),
        ("画面のロック", |s, on| s.locked = on),
        ("その PC の会話を開いていない", |s, on| s.ui.select(if on { "local_none".to_owned() } else { LID_A.to_owned() })),
    ];
    for (what, act) in ways {
        act(h.state_mut(), true);
        if what == "最小化（描かない回）" {
            expect_stopped_or_closed(&mut h, &peer, "pc-alpha", what);
        } else {
            expect_stopped(&mut h, &peer, "pc-alpha", what);
        }
        act(h.state_mut(), false);
        start_viewing(&mut h, &peer, "pc-alpha");
    }
    // 外のウィンドウがあって本体だけ最小化（`ui` は呼ばれ続ける）: 本体の欄は見ていない
    let minimize = |h: &mut Harness<'_, Share>, on: bool| {
        h.input_mut().viewports.entry(egui::ViewportId::ROOT).or_default().minimized = Some(on);
    };
    minimize(&mut h, true);
    expect_stopped(&mut h, &peer, "pc-alpha", "最小化（描く回）");
    minimize(&mut h, false);
    start_viewing(&mut h, &peer, "pc-alpha");
}

#[test]
fn switching_to_a_chat_on_another_pc_stops_one_screen_and_starts_the_other_and_a_reconnect_asks_again() {
    // 起こし直しの番号は、サーバーが自分で取った空き番号を使う（`free_port` で先に決めると、並んで走る試験と同じ番号になる事がある）
    let Some(mut peer) = Peer::spawn("screen", None) else { return };
    let port = peer.port;
    let Some(mut other) = Peer::spawn_env("screen", &[("PC_CLIENT_PEER_OTHER", "1")]) else { return };
    put_shot(&mut peer, 320, 180);
    put_shot(&mut other, 200, 120);
    let mut second = spec(&other.addr());
    (second.id, second.name) = ("pc-beta".into(), "加工".into());
    let mut h = share_harness(vec![spec(&peer.addr()), second]);
    open_screen(&mut h, &peer, "pc-alpha", LID_A);
    start_viewing(&mut h, &peer, "pc-alpha");
    run_until(&mut h, &peer, "2 台目の会話も一覧に出る", |h, _| h.state().model.session(LID_OTHER).is_some());
    h.state_mut().ui.select(LID_OTHER.to_owned());
    expect_stopped(&mut h, &peer, "pc-alpha", "別の PC の会話");
    run_until(&mut h, &other, "2 台目の絵", |h, _| picture_of(h, "pc-beta").is_some_and(|p| p.1 == [200, 120]));
    h.state_mut().ui.select(LID_A.to_owned());
    expect_stopped(&mut h, &other, "pc-beta", "元の PC へ戻る");
    run_until(&mut h, &peer, "1 台目をまた映す", |h, _| picture_of(h, "pc-alpha").is_some());
    // 切れたら「止まった」・起こし直したサーバーへは最初（0）から言い直す
    peer.kill();
    run_until(&mut h, &other, "切れた", |h, _| h.state().model.screens.get("pc-alpha").is_some_and(|s| s.state == ScreenState::Cut));
    let _ = run_for(&mut h, &other, 0.1);
    assert!(h.query_by_label_contains("接続が切れたため").is_some());
    assert!(picture_of(&h, "pc-alpha").is_none());
    let Some(mut peer) = Peer::spawn("screen", Some(port)) else { return };
    put_shot(&mut peer, 320, 180);
    start_viewing(&mut h, &peer, "pc-alpha");
}

#[test]
fn two_panes_of_one_pc_share_one_screen_and_one_asking() {
    let Some(mut peer) = Peer::spawn("screen", None) else { return };
    put_shot(&mut peer, 320, 180);
    let mut h = share_harness(vec![spec(&peer.addr())]);
    open_screen(&mut h, &peer, "pc-alpha", LID_A);
    let one = start_viewing(&mut h, &peer, "pc-alpha");
    // もう 1 つの枠（同じ PC の会話B）にもサイドバーを開いて「画面共有」に
    h.state_mut().ui.open_in_new_pane(LID_B.to_owned());
    let _ = run_for(&mut h, &peer, 0.5);
    h.query_all_by_role_and_label(Role::Button, "サイドバー").nth(1).expect("右の枠のサイドバーのボタン").click();
    let _ = run_for(&mut h, &peer, 0.5);
    // 右の枠の欄は狭く「画面共有」は「⋯」の中
    assert_eq!(h.query_all_by_role_and_label(Role::Button, "画面共有").count(), 1, "左の枠の分だけ出ている");
    h.query_all_by_label("ほかのタブ").max_by(|a, b| a.rect().left().total_cmp(&b.rect().left())).expect("右の枠の「⋯」").click();
    let mut got = run_for(&mut h, &peer, 0.3);
    h.query_all_by_role_and_label(Role::Button, "画面共有").max_by(|a, b| a.rect().left().total_cmp(&b.rect().left())).expect("右の枠の「画面共有」").click();
    got.extend(run_for(&mut h, &peer, 0.7));
    assert!(got.iter().all(|l| !is_off(l) && !l.starts_with("0 ")), "2 つ目の欄で映し直さない: {got:?}");
    assert_eq!(h.query_all_by_label("PC の画面").count(), 2, "2 つの欄に同じ絵");
    let got = run_for(&mut h, &peer, 2.2);
    assert!((2..=4).contains(&got.len()), "言うのは 1 つ分: {got:?}");
    // 枠が 2 つになると欄が細くなる（大きい方を選ぶ決めは ui/screen.rs の試験）
    assert!(got.iter().all(|l| width_of(l) == width_of(&got[0]) && width_of(l) <= one), "{got:?}");
    // 片方を閉じても続く・両方で見なくなれば 1 回だけ off
    h.query_all_by_role_and_label(Role::Button, "サイドバー").nth(1).expect("右の枠のボタン").click();
    let got = run_for(&mut h, &peer, 1.5);
    assert!(got.iter().all(|l| !is_off(l)), "{got:?}");
    h.query_all_by_role_and_label(Role::Button, "サイドバー").next().expect("左の枠のボタン").click();
    expect_stopped(&mut h, &peer, "pc-alpha", "両方閉じた");
}

#[test]
fn a_pc_that_cannot_share_says_why_and_is_not_asked() {
    // 画面共有を言わないサーバー（撮り手なし）
    let Some(old) = Peer::spawn("real", None) else { return };
    let mut h = share_harness(vec![spec(&old.addr())]);
    open_screen(&mut h, &old, "pc-alpha", LID_A);
    run_until(&mut h, &old, "古いサーバー", |h, _| h.state().model.screens.get("pc-alpha").is_some_and(|s| s.state == ScreenState::Old));
    let _ = run_for(&mut h, &old, 0.3);
    assert!(h.query_by_label_contains("画面共有に対応していません").is_some());
    assert_eq!(h.state().bridge.link_counts("pc-alpha"), Some((1, 0)));
    // 自分の PC
    let Some(mut peer) = Peer::spawn("screen", None) else { return };
    put_shot(&mut peer, 320, 180);
    let mut h = share_harness(vec![spec(&peer.addr())]);
    h.state_mut().bridge.set_own_host(Some("pc-alpha".into()));
    open_screen(&mut h, &peer, "pc-alpha", LID_A);
    let got = run_for(&mut h, &peer, 2.0);
    assert!(got.is_empty(), "自分の PC は映さない: {got:?}");
    assert!(h.query_by_label_contains("この PC の画面は映せません").is_some());
    // 撮れない（相手がロック中など）: 映してと言い続け、サーバーが `pcap no` を言ったら訳を出す
    let Some(peer) = Peer::spawn("screen", None) else { return };
    let mut h = share_harness(vec![spec(&peer.addr())]);
    open_screen(&mut h, &peer, "pc-alpha", LID_A);
    run_until(&mut h, &peer, "接続しています", |h, v| !v.is_empty() && h.query_by_label_contains("画面に接続しています").is_some());
    run_until(&mut h, &peer, "映せない", |h, _| h.query_by_label_contains("相手の画面を映せません").is_some());
}

/// `pckeys` を言うサーバー（`PC_CLIENT_PEER_ROOT` で指す版でも）: `pckeys 1` を言っても切られず、画像の前の `parea` が画像に付く。
#[test]
fn a_server_with_pckeys_accepts_it_and_the_area_of_each_picture_comes_with_it() {
    let Some(mut peer) = Peer::spawn("screen", None) else { return };
    put_shot(&mut peer, 320, 180);
    let mut h = share_harness(vec![spec(&peer.addr())]);
    open_screen(&mut h, &peer, "pc-alpha", LID_A);
    start_viewing(&mut h, &peer, "pc-alpha");
    assert_pckeys(&h);
    let area = |h: &Harness<'_, Share>| h.state().model.screens.get("pc-alpha").and_then(|s| s.picture.latest()).and_then(|p| p.area);
    run_until(&mut h, &peer, "範囲の付いた絵", |h, _| area(h).is_some());
    let a = area(&h).unwrap();
    assert_eq!((a.mon, a.part, a.full), (None, [0, 0, 320, 180], [0, 0, 320, 180]));
    let got = run_for(&mut h, &peer, 3.0);
    assert!(got.len() >= 2 && got.iter().all(|l| !l.starts_with("0 ")), "切られてつなぎ直していない: {got:?}");
    assert_eq!(h.state().model.screens["pc-alpha"].state, ScreenState::Ready);
}

/// 範囲を撮れるサーバー（`PC_CLIENT_PEER_ROOT` で指す版でも）: 拡大すると切った画像が来て `parea` の範囲に置かれ、止まると仕上げの 1 枚が来る。
/// 測りの台本（`spike-screen`）が無い所（公開の写し）では飛ばす。
/// 画面が動き続けている（画像が次々に来て「受けた」を言い続ける）間と、止まっている間の両方で回す。
#[test]
fn a_pckeys_server_cuts_the_range_while_the_picture_keeps_changing() {
    let Some((peer, mut h)) = cut_peer("moving", &[]) else { return };
    h.get_by_role_and_label(Role::Button, "100%").click();
    run_until(&mut h, &peer, "切った絵", |h, _| latest_of(h).and_then(|p| p.1).is_some_and(|a| a.part != a.full));
    let got = run_for(&mut h, &peer, 1.0);
    assert!(got.iter().all(|l| !l.starts_with("0 ") && !is_off(l)), "切られてつなぎ直していない: {got:?}");
    let (_, area, size) = latest_of(&h).expect("絵");
    let area = area.expect("parea");
    assert!(area.part != area.full && size[0].max(size[1]) > 400, "見えている所の画素数で来る: {area:?} {size:?}");
}

/// サーバーが `pckeys` を言っている（今の pc-remote は必ず言う）。
fn assert_pckeys(h: &Harness<'_, Share>) {
    assert!(h.state().bridge.state("pc-alpha").and_then(|s| s.caps.as_ref()).is_some_and(|c| c.can_pckeys()), "受け口が pckeys を言わない");
}

/// 範囲を撮れる偽のサーバー（字の無い市松の 2560x1440）へ「画面共有」を開いた形。回せない所（台本が無い）は None。
fn cut_peer(name: &str, env: &[(&str, &str)]) -> Option<(Peer, Harness<'static, Share>)> {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../spike-screen/zoom_peer.py");
    if !script.is_file() {
        eprintln!("SKIP: spike-screen の偽の受け口が無い");
        return None;
    }
    let png = std::env::temp_dir().join(format!("waai-zoom-peer-{}-{name}.png", std::process::id()));
    image::RgbImage::from_fn(2560, 1440, |x, y| image::Rgb([(x / 10) as u8, (y / 8) as u8, if (x / 40 + y / 40) % 2 == 0 { 40 } else { 200 }])).save(&png).unwrap();
    let peer = Peer::spawn_script(script, "screen", &[png.to_str().unwrap()], env)?;
    let mut h = share_harness(vec![spec(&peer.addr())]);
    h.input_mut().max_texture_side = Some(8192);
    open_screen(&mut h, &peer, "pc-alpha", LID_A);
    run_until(&mut h, &peer, "最初の絵", |h, _| picture_of(h, "pc-alpha").is_some());
    let _ = std::fs::remove_file(&png);
    assert_pckeys(&h);
    Some((peer, h))
}

type Latest = Option<(u64, Option<pc_core::proto::Area>, [usize; 2])>;

fn latest_of(h: &Harness<'_, Share>) -> Latest {
    h.state().model.screens.get("pc-alpha").and_then(|s| s.picture.latest()).map(|p| (p.frame_id, p.area, p.image.resolution()))
}

#[test]
fn a_pckeys_server_cuts_the_range_asked_and_sends_the_still_picture() {
    let Some((peer, mut h)) = cut_peer("still", &[("ZOOM_PEER_STILL", "1")]) else { return };
    let latest = latest_of;
    h.get_by_role_and_label(Role::Button, "100%").click();
    run_until(&mut h, &peer, "切った絵", |h, _| latest(h).and_then(|p| p.1).is_some_and(|a| a.part != a.full));
    // 止まっている画面: 仕上げの 1 枚がふつうの frame で来て、そこで止まる（行が長くても切れない）
    let first = latest(&h).expect("絵").0;
    let _ = run_for(&mut h, &peer, 2.0);
    let (id, area, size) = latest(&h).expect("絵");
    assert!(id > first, "仕上げの 1 枚が来ない: {first} → {id}");
    let area = area.expect("parea");
    assert_eq!(area.full, [0, 0, 2560, 1440]);
    assert!(area.part[2] < 2560 && size[0] <= area.part[2] as usize, "切った所より大きくは伸ばさない: {area:?} {size:?}");
    let got = run_for(&mut h, &peer, 2.5);
    assert_eq!(latest(&h).map(|p| p.0), Some(id), "止まった画面は送り直さない");
    assert!(got.iter().all(|l| !l.starts_with("0 ") && !is_off(l)), "切られてつなぎ直していない: {got:?}");
    assert_eq!(h.state().model.screens["pc-alpha"].state, ScreenState::Ready);
    // 全体へ戻る
    h.get_by_role_and_label(Role::Button, "全体").click();
    run_until(&mut h, &peer, "全体の絵", |h, _| latest(h).and_then(|p| p.1).is_some_and(|a| a.part == a.full));
}

/// 別のウィンドウの中の字の場所（最後に描いた回）と、次の回に届ける入力。
#[derive(Default)]
struct WinChild {
    events: Vec<egui::Event>,
    nodes: Vec<(String, egui::Rect)>,
}

/// 別のウィンドウを本物と同じ「別の viewport」で回す（描かない・入力と字の場所だけ）。
fn own_window(h: &mut Harness<'_, Share>) -> std::rc::Rc<std::cell::RefCell<WinChild>> {
    let child: std::rc::Rc<std::cell::RefCell<WinChild>> = Default::default();
    let c = child.clone();
    h.ctx.set_embed_viewports(false);
    egui::Context::set_immediate_viewport_renderer(move |ctx, mut viewport| {
        let id = viewport.ids.this;
        let info = egui::ViewportInfo { parent: Some(viewport.ids.parent), ..Default::default() };
        let raw = egui::RawInput {
            viewport_id: id,
            viewports: std::iter::once((id, info)).collect(),
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 700.0))),
            max_texture_side: Some(8192),
            events: std::mem::take(&mut c.borrow_mut().events),
            ..Default::default()
        };
        let mut out = ctx.run_ui(raw, |ui| (viewport.viewport_ui_cb)(ui));
        if let Some(update) = out.platform_output.accesskit_update.take() {
            c.borrow_mut().nodes = update
                .nodes
                .iter()
                .filter_map(|(_, n)| {
                    let label = n.label().or_else(|| n.value())?.to_owned();
                    let b = n.bounds()?;
                    Some((label, egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32))))
                })
                .collect();
        }
        out.textures_delta.clear();
    });
    child
}

/// 欄を開いたまま「別のウィンドウで開く」→ ウィンドウで 100%（普段の形）: 見ている範囲だけの頼みがサーバーへ届く。
#[test]
fn zooming_in_the_window_with_the_panel_still_open_asks_the_server_for_the_range() {
    let Some((peer, mut h)) = cut_peer("window", &[]) else { return };
    let c = own_window(&mut h);
    tool_click(&mut h, "別のウィンドウで開く");
    run_until(&mut h, &peer, "窓に絵", |_, _| c.borrow().nodes.iter().any(|(l, _)| l == "PC の画面"));
    let p = c.borrow().nodes.iter().find(|(l, _)| l == "100%").map(|(_, r)| r.center()).expect("窓の 100%");
    for events in [
        vec![egui::Event::PointerMoved(p)],
        vec![egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE }],
        vec![egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE }],
        vec![egui::Event::PointerGone],
    ] {
        c.borrow_mut().events = events;
        h.step();
    }
    assert!(h.state().ui.screen_window().is_some() && h.state().ui.side_open, "欄は開いたまま");
    // サーバーが読んだ `view … r x,y,w,h`
    run_until(&mut h, &peer, "範囲の頼みが届く", |_, v| v.iter().any(|l| l.contains(" r ")));
}

/// 別のウィンドウを開くと、本体を最小化しても映し続け（主の接続と通知の監視の両方）、そのウィンドウを最小化したら止め、戻せばつなぎ直して映す。
#[test]
fn the_screen_window_keeps_the_link_while_the_main_window_is_hidden_and_lets_go_when_it_is_minimized() {
    let Some(mut peer) = Peer::spawn("screen", None) else { return };
    put_shot(&mut peer, 640, 360);
    let mut h = share_harness(vec![spec(&peer.addr())]);
    open_screen(&mut h, &peer, "pc-alpha", LID_A);
    start_viewing(&mut h, &peer, "pc-alpha");
    // 別のウィンドウは本物と同じ「別の viewport」で回す（描かない）
    let child_min = std::rc::Rc::new(std::cell::Cell::new(false));
    let min = child_min.clone();
    h.ctx.set_embed_viewports(false);
    egui::Context::set_immediate_viewport_renderer(move |ctx, mut viewport| {
        let id = viewport.ids.this;
        let info = egui::ViewportInfo { parent: Some(viewport.ids.parent), minimized: Some(min.get()), ..Default::default() };
        let raw = egui::RawInput {
            viewport_id: id,
            viewports: std::iter::once((id, info)).collect(),
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 700.0))),
            ..Default::default()
        };
        let mut out = ctx.run_ui(raw, |ui| (viewport.viewport_ui_cb)(ui));
        out.textures_delta.clear();
    });
    tool_click(&mut h, "別のウィンドウで開く");
    let got = run_until(&mut h, &peer, "窓の分の大きさ", |_, v| v.iter().any(|l| width_of(l) > 500));
    assert!(got.iter().all(|l| !is_off(l) && !l.starts_with("0 ")), "映し直さない: {got:?}");
    // 本体を隠す（最小化）: 欄は描かれないが、ウィンドウがあるので映し続ける
    let hide = |h: &mut Harness<'_, Share>, on: bool| {
        h.state_mut().hidden = on;
        h.input_mut().viewports.entry(egui::ViewportId::ROOT).or_default().minimized = Some(on);
    };
    hide(&mut h, true);
    let got = run_for(&mut h, &peer, 3.0);
    assert!(got.len() >= 2 && got.iter().all(|l| !is_off(l)), "映し続ける: {got:?}");
    assert_eq!(h.state().bridge.link_counts("pc-alpha"), Some((1, 1)), "主の接続を残し、通知の見張りも張る");
    // ウィンドウを最小化: 止めて、主の接続も閉じる
    child_min.set(true);
    h.state_mut().window_min = true;
    let end = Instant::now() + Duration::from_secs(20);
    while h.state().bridge.link_counts("pc-alpha") != Some((0, 1)) {
        assert!(Instant::now() < end, "閉じない: {:?}", h.state().bridge.link_counts("pc-alpha"));
        let _ = run_for(&mut h, &peer, 0.1);
    }
    let _ = run_for(&mut h, &peer, 0.5);
    assert!(run_for(&mut h, &peer, 2.4).is_empty(), "止めた後は言わない");
    // 戻す: つなぎ直して映す
    child_min.set(false);
    h.state_mut().window_min = false;
    run_until(&mut h, &peer, "戻して映す", |h, v| v.iter().any(|l| l.starts_with("0 full ")) && picture_of(h, "pc-alpha").is_some());
    assert_eq!(h.state().bridge.link_counts("pc-alpha"), Some((1, 1)));
    // 本体を戻す: 監視を閉じ、映したまま
    hide(&mut h, false);
    let got = run_for(&mut h, &peer, 1.5);
    assert!(got.iter().all(|l| !is_off(l)), "{got:?}");
    assert_eq!(h.state().bridge.link_counts("pc-alpha"), Some((1, 0)));
}

/// 触らないまま 10 分たったら `off` を言って止まり、「再開」を押すまで言わない。
#[test]
fn an_untouched_screen_says_off_and_asks_again_only_after_resume() {
    let Some(mut peer) = Peer::spawn("screen", None) else { return };
    put_shot(&mut peer, 320, 180);
    let mut h = share_harness(vec![spec(&peer.addr())]);
    let secs = std::rc::Rc::new(std::cell::Cell::new(0));
    let (now, base) = (secs.clone(), Instant::now());
    h.state_mut().ui.set_screen_clock(Box::new(move || base + Duration::from_secs(now.get())));
    open_screen(&mut h, &peer, "pc-alpha", LID_A);
    start_viewing(&mut h, &peer, "pc-alpha");
    secs.set(600);
    expect_stopped(&mut h, &peer, "pc-alpha", "10 分触らない");
    h.get_by_role_and_label(Role::Button, "再開").click();
    start_viewing(&mut h, &peer, "pc-alpha");
}

// ---------------------------------------------------------------- 画面共有の測り（手で回す・ふだんの試験には入らない）

/// このプロセスが使った CPU の時間（Python の偽のサーバーは別のプロセス）。
fn cpu_time() -> Duration {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let (mut born, mut ended, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
    // SAFETY: 出力は 4 つの FILETIME
    unsafe { GetProcessTimes(GetCurrentProcess(), &mut born, &mut ended, &mut kernel, &mut user) }.expect("CPU の時間");
    let nanos = |f: FILETIME| ((u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime)) * 100;
    Duration::from_nanos(nanos(kernel) + nanos(user))
}

/// 本物の bridge と偽のサーバー（字の多い縦長の画像・毎秒 20 回変わる）で、欄・別のウィンドウの毎秒の枚数と CPU を測り、出した画面を png にする。
/// `WAAI_MEASURE_PNG`＝`spike-screen/gen_text_screen.py` の画像・`WAAI_MEASURE_OUT`＝出力の置き場。release で回す:
/// `cargo test --release -p app --test bridge measure_screen_zoom -- --ignored --nocapture`
#[test]
#[ignore]
fn measure_screen_zoom() {
    let png = std::env::var("WAAI_MEASURE_PNG").expect("WAAI_MEASURE_PNG");
    let out = PathBuf::from(std::env::var("WAAI_MEASURE_OUT").expect("WAAI_MEASURE_OUT"));
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../spike-screen/zoom_peer.py");
    // (名前, ウィンドウの大きさ, 欄の幅, 別のウィンドウ, 100% にする)
    for (name, size, drawer, separate, actual) in [
        ("panel640_fit", [1920.0, 1200.0], 640.0, false, false),
        ("panel640_100", [1920.0, 1200.0], 640.0, false, true),
        ("panel1200_fit", [2200.0, 1300.0], 1200.0, false, false),
        ("window2000_fit", [2000.0, 1200.0], 400.0, true, false),
        ("window2000_100", [2000.0, 1200.0], 400.0, true, true),
    ] {
        let peer = Peer::spawn_script(script.clone(), "screen", &[&png], &[]).expect("偽の受け口");
        let woke = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let w = woke.clone();
        let mut h = share_harness_sized(vec![spec(&peer.addr())], egui::vec2(size[0], size[1]), Arc::new(move || w.store(true, std::sync::atomic::Ordering::SeqCst)));
        h.state_mut().ui.drawer_w = drawer;
        // 本物の GPU 並みの画像の一辺の上限（試験の既定は 2048）
        h.input_mut().max_texture_side = Some(8192);
        open_screen(&mut h, &peer, "pc-alpha", LID_A);
        run_until(&mut h, &peer, "最初の絵", |h, _| picture_of(h, "pc-alpha").is_some());
        if separate {
            tool_click(&mut h, "別のウィンドウで開く");
            h.step();
            h.state_mut().ui.side_open = false;
            h.step();
        }
        if actual {
            h.get_by_role_and_label(Role::Button, "100%").click();
            h.step();
        }
        // 言い直しが落ち着いて、大きい画像の固めが回り切るまで（偽のサーバーは初めの 1 巡で固める）
        let mut views = run_for(&mut h, &peer, 8.0);
        let (mut frames, mut last, mut stepped) = (0u32, 0u64, Instant::now());
        let (started, cpu) = (Instant::now(), cpu_time());
        while started.elapsed() < Duration::from_secs(10) {
            if woke.swap(false, std::sync::atomic::Ordering::SeqCst) || stepped.elapsed() > Duration::from_millis(100) {
                h.step();
                stepped = Instant::now();
                views.extend(std::iter::from_fn(|| peer.out.try_recv().ok()).filter_map(|l| l.strip_prefix("VIEW ").map(str::to_owned)));
                if let Some((id, _)) = picture_of(&h, "pc-alpha") {
                    frames += u32::from(id != last);
                    last = id;
                }
            } else {
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        let secs = started.elapsed().as_secs_f64();
        let used = (cpu_time() - cpu).as_secs_f64();
        let picture = picture_of(&h, "pc-alpha").map(|p| p.1);
        println!(
            "MEASURE {name}: 毎秒 {:.1} 枚・CPU {:.0}%（1 コア）・絵 {picture:?}・最後に頼んだ幅 {:?}",
            f64::from(frames) / secs,
            used / secs * 100.0,
            views.iter().rev().find(|v| !is_off(v)).map(|v| width_of(v))
        );
        h.render().expect("描けない").save(out.join(format!("{name}.png"))).expect("png を書けない");
        drop(h);
        peer.kill();
    }
}

// ---------------------------------------------------------------- 画面共有の操作（本物のサーバーのコード・偽の入力）
// サーバーの入れ手は偽（peer.py の screen）: 呼ばれた事が `INJ …` の行で返る。本物のマウス・キーは動かない。

use egui::{Event, Key, Modifiers, PointerButton};

/// `secs` の間コマを回し、偽の入れ手が呼ばれた行（`INJ ` を除いた残り）を集める。
fn run_inj(h: &mut Harness<'_, Share>, peer: &Peer, secs: f64) -> Vec<String> {
    let end = Instant::now() + Duration::from_secs_f64(secs);
    let mut got = Vec::new();
    loop {
        h.step();
        got.extend(std::iter::from_fn(|| peer.out.try_recv().ok()).filter_map(|l| l.strip_prefix("INJ ").map(str::to_owned)));
        if Instant::now() >= end {
            return got;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// `want` の行が全部そろうまで回す。返り値＝それまでの行。
fn until_inj(h: &mut Harness<'_, Share>, peer: &Peer, what: &str, want: &[&str]) -> Vec<String> {
    let end = Instant::now() + Duration::from_secs(20);
    let mut got = Vec::new();
    loop {
        got.extend(run_inj(h, peer, 0.02));
        if want.iter().all(|w| got.iter().any(|l| l == w)) {
            return got;
        }
        assert!(Instant::now() < end, "待ちきれない: {what}: {want:?} / {got:?}・帯: {:?}", h.state().ui.notice);
    }
}

/// 640x360 の画像を映して「操作する」にした形（`operate` の印がサーバーへ行く所まで）。
fn control_peer(env: &[(&str, &str)]) -> Option<(Peer, Harness<'static, Share>)> {
    let mut peer = Peer::spawn_env("screen", env)?;
    put_shot(&mut peer, 640, 360);
    let mut h = share_harness(vec![spec(&peer.addr())]);
    open_screen(&mut h, &peer, "pc-alpha", LID_A);
    start_viewing(&mut h, &peer, "pc-alpha");
    assert_pckeys(&h);
    h.get_by_role_and_label(Role::Button, "操作する").click();
    let _ = run_inj(&mut h, &peer, 0.3);
    assert!(h.query_by_label("操作中（Ctrl+Alt+Q で終了）").is_some(), "操作している");
    Some((peer, h))
}

fn button(pos: egui::Pos2, button: PointerButton, pressed: bool, modifiers: Modifiers) -> Event {
    Event::PointerButton { pos, button, pressed, modifiers }
}

/// 画像の中の割合の位置（点）。
fn on_picture(h: &Harness<'_, Share>, fx: f32, fy: f32) -> egui::Pos2 {
    let r = h.get_by_label("PC の画面").rect();
    egui::pos2(r.left() + r.width() * fx, r.top() + r.height() * fy)
}

fn give(h: &mut Harness<'_, Share>, events: Vec<Event>) {
    h.input_mut().events.extend(events);
    h.step();
}

const CTRL: Modifiers = Modifiers { alt: false, ctrl: true, shift: false, mac_cmd: false, command: true };

/// `abs x y` の行の位置（偽のサーバーは画面の px にして出す）。
fn abs_at(line: &str) -> Option<(i64, i64)> {
    let mut p = line.strip_prefix("abs ")?.split(' ');
    Some((p.next()?.parse().ok()?, p.next()?.parse().ok()?))
}

fn near(a: (i64, i64), b: (i64, i64)) -> bool {
    (a.0 - b.0).abs() <= 3 && (a.1 - b.1).abs() <= 3
}

#[test]
fn a_click_and_a_drag_reach_the_server_at_the_pointed_pixels() {
    let Some((peer, mut h)) = control_peer(&[]) else { return };
    let p = on_picture(&h, 0.25, 0.5);
    give(&mut h, vec![Event::PointerMoved(p), button(p, PointerButton::Primary, true, Modifiers::NONE)]);
    give(&mut h, vec![button(p, PointerButton::Primary, false, Modifiers::NONE)]);
    let got = until_inj(&mut h, &peer, "クリック", &["btn l True", "btn l False"]);
    let abs: Vec<_> = got.iter().filter_map(|l| abs_at(l)).collect();
    assert!(!abs.is_empty() && abs.iter().all(|a| near(*a, (160, 180))), "{got:?}");
    let _ = run_inj(&mut h, &peer, 0.3);
    // ドラッグ: 押す → 引く → 画像の外で離す（端に収まる）
    let a = on_picture(&h, 0.1, 0.1);
    let b = on_picture(&h, 0.6, 0.6);
    give(&mut h, vec![Event::PointerMoved(a), button(a, PointerButton::Primary, true, Modifiers::NONE)]);
    let mut got = run_inj(&mut h, &peer, 0.1);
    give(&mut h, vec![Event::PointerMoved(b)]);
    got.extend(run_inj(&mut h, &peer, 0.1));
    let out = egui::pos2(on_picture(&h, 1.0, 0.0).x + 400.0, on_picture(&h, 0.0, 0.0).y - 300.0);
    give(&mut h, vec![Event::PointerMoved(out), button(out, PointerButton::Primary, false, Modifiers::NONE)]);
    got.extend(until_inj(&mut h, &peer, "ドラッグ", &["btn l False"]));
    let at: Vec<usize> = ["btn l True", "btn l False"].iter().map(|w| got.iter().position(|l| l == w).unwrap_or_else(|| panic!("{w}: {got:?}"))).collect();
    let moved: Vec<_> = got[at[0]..at[1]].iter().filter_map(|l| abs_at(l)).collect();
    assert!(moved.iter().any(|m| near(*m, (384, 216))), "引く途中: {got:?}");
    assert!(moved.last().is_some_and(|m| near(*m, (639, 0))), "離す直前の点は端に収めて送る: {got:?}");
    assert!(got[..at[0]].iter().filter_map(|l| abs_at(l)).any(|m| near(m, (64, 36))), "{got:?}");
}

/// 網内の道の代わりの中継（同じサーバーへ別の番号でつなぐ）。返り値＝住所と、端末から来たバイトの数。
fn near_route(to: u16) -> (String, Arc<std::sync::atomic::AtomicUsize>) {
    let (addr, sent, _, _) = gated_route(to, true);
    (addr, sent)
}

/// `near_route` の、閉じておける形（閉じている間に来た接続はすぐ切る）。返り値＝住所・来たバイトの数・開け閉め・来た接続の数。
fn gated_route(to: u16, open: bool) -> (String, Arc<std::sync::atomic::AtomicUsize>, Arc<std::sync::atomic::AtomicBool>, Arc<std::sync::atomic::AtomicUsize>) {
    use std::io::{Read, Write};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let sent = Arc::new(AtomicUsize::new(0));
    let count = sent.clone();
    let (gate, tries) = (Arc::new(AtomicBool::new(open)), Arc::new(AtomicUsize::new(0)));
    let (is_open, tried) = (gate.clone(), tries.clone());
    std::thread::spawn(move || {
        for client in listener.incoming().map_while(Result::ok) {
            tried.fetch_add(1, Ordering::SeqCst);
            if !is_open.load(Ordering::SeqCst) {
                continue;
            }
            let Ok(server) = std::net::TcpStream::connect(("127.0.0.1", to)) else { continue };
            for (mut from, mut into, count) in [(client.try_clone().unwrap(), server.try_clone().unwrap(), Some(count.clone())), (server, client, None)] {
                std::thread::spawn(move || {
                    let mut buf = [0u8; 16 * 1024];
                    while let Ok(n) = from.read(&mut buf) {
                        if n == 0 || into.write_all(&buf[..n]).is_err() {
                            break;
                        }
                        if let Some(c) = &count {
                            c.fetch_add(n, Ordering::SeqCst);
                        }
                    }
                    let _ = into.shutdown(std::net::Shutdown::Both);
                });
            }
        }
    });
    (addr, sent, gate, tries)
}

/// 網内の道の試しが前に失敗していても（相手の起こし直し中など）、映す欄を開いた時に試し直し、映し始める前に乗り換える。
#[test]
fn opening_the_screen_moves_to_the_lan_route_before_viewing() {
    use std::sync::atomic::Ordering;
    let Some(mut peer) = Peer::spawn("screen", None) else { return };
    put_shot(&mut peer, 640, 360);
    let (near, sent, gate, tries) = gated_route(peer.port, false);
    let mut far = spec(&peer.addr());
    far.cfg.relan = Some(near);
    far.cfg.timing.move_retry = Duration::from_secs(3600); // 暇な時の試し直しは、この試験の間には来ない
    let mut h = share_harness(vec![far]);
    run_until(&mut h, &peer, "網内の道を 1 回試して失敗する", |_, _| tries.load(Ordering::SeqCst) >= 1);
    let _ = run_inj(&mut h, &peer, 0.5);
    assert_eq!(sent.load(Ordering::SeqCst), 0);
    gate.store(true, Ordering::SeqCst);
    open_screen(&mut h, &peer, "pc-alpha", LID_A);
    start_viewing(&mut h, &peer, "pc-alpha");
    let _ = run_inj(&mut h, &peer, 0.5);
    assert!(sent.load(Ordering::SeqCst) > 300, "網内の道で映している: {}", sent.load(Ordering::SeqCst));
    assert_eq!(h.state().model.pc("pc-alpha").map(|p| p.link.clone()), Some(PcLink::Connected));
}

/// 網内の道が返事をしない時は、1 秒だけ待って今の道のまま映す。
#[test]
fn viewing_starts_after_a_moment_when_the_lan_route_does_not_answer() {
    let Some(mut peer) = Peer::spawn("screen", None) else { return };
    put_shot(&mut peer, 640, 360);
    // つながるが何も言わない口（握手の持ち時間いっぱい待たせる）
    let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let mut far = spec(&peer.addr());
    far.cfg.relan = Some(silent.local_addr().unwrap().to_string());
    far.cfg.timing.handshake = Duration::from_secs(30);
    far.cfg.timing.move_retry = Duration::from_secs(3600);
    let mut h = share_harness(vec![far]);
    run_until(&mut h, &peer, "会話が一覧に出る", |h, _| h.state().model.session(LID_A).is_some());
    let _ = run_inj(&mut h, &peer, 0.3);
    let began = Instant::now();
    open_screen(&mut h, &peer, "pc-alpha", LID_A);
    start_viewing(&mut h, &peer, "pc-alpha");
    let took = began.elapsed();
    assert!(took < Duration::from_secs(8), "握手の時間切れまで待たない: {took:?}");
}

/// Tailscale の道（試験では中継でない住所）でつながった PC は、画面を映して操作している間は乗り換えない。映すのをやめて暇になれば
/// 網内の道へ移る。打った文は残り、切れたとは出ず、移った後もまた映して操作できる。
#[test]
fn a_far_link_moves_to_the_lan_route_only_when_nothing_is_going_on() {
    use egui_kittest::kittest::NodeT;
    use std::sync::atomic::Ordering;
    let Some(mut peer) = Peer::spawn("screen", None) else { return };
    put_shot(&mut peer, 640, 360);
    let (near, sent) = near_route(peer.port);
    let mut far = spec(&peer.addr());
    far.cfg.relan = Some(near);
    far.cfg.timing.move_retry = Duration::from_millis(300); // 網内の道の試し直しを速く
    let mut h = share_harness(vec![far]);
    // 始めは送っていない添付のカードがある＝暇でない（映し始める前に移らないように）
    let file = std::env::temp_dir().join(format!("waai-near-{}.txt", std::process::id()));
    std::fs::write(&file, "x").unwrap();
    h.state_mut().ui.attach_add_paths(app::model::NEW_ATTACH_KEY, std::slice::from_ref(&file));
    run_until(&mut h, &peer, "会話が一覧に出る", |h, _| h.state().model.session(LID_A).is_some());
    h.state_mut().ui.select(LID_A.to_owned());
    h.run_steps(5);
    h.get_by_role(Role::MultilineTextInput).click();
    h.run_steps(2);
    h.get_by_role(Role::MultilineTextInput).type_text("あとで送る下書き");
    h.run_steps(2);
    open_screen(&mut h, &peer, "pc-alpha", LID_A);
    start_viewing(&mut h, &peer, "pc-alpha");
    h.get_by_role_and_label(Role::Button, "操作する").click();
    let _ = run_inj(&mut h, &peer, 0.3);
    // 添付を片付けても、映している間は網内の道を試しもせず、乗り換えもしない（始まる前の試しの握手だけは来ていてよい）
    h.state_mut().ui.attach_finished(app::model::NEW_ATTACH_KEY, true);
    let _ = std::fs::remove_file(&file);
    assert!(h.state().ui.attach_names(app::model::NEW_ATTACH_KEY).is_empty());
    let before = sent.load(Ordering::SeqCst);
    let _ = run_inj(&mut h, &peer, 2.5);
    assert!(h.query_by_label("操作中（Ctrl+Alt+Q で終了）").is_some(), "操作している");
    assert_eq!(sent.load(Ordering::SeqCst), before, "映している間は乗り換えない");
    assert!(before < 1500, "命令の行は通っていない: {before}");
    // 映すのをやめる → 暇になって乗り換える（切れたとは出ない）
    h.state_mut().ui.side_open = false;
    let end = Instant::now() + Duration::from_secs(10);
    // 握手（試し）の後に命令の行（ping・言い直し）が流れれば、移った
    while sent.load(Ordering::SeqCst) < before + 1500 {
        h.step();
        assert_eq!(h.state().model.pc("pc-alpha").map(|p| p.link.clone()), Some(PcLink::Connected), "切れたと出さない");
        assert!(Instant::now() < end, "乗り換わらない");
        std::thread::sleep(Duration::from_millis(20));
    }
    for _ in 0..25 {
        h.step();
        assert_eq!(h.state().model.pc("pc-alpha").map(|p| p.link.clone()), Some(PcLink::Connected), "切れたと出さない");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(h.get_by_role(Role::MultilineTextInput).accesskit_node().value().as_deref(), Some("あとで送る下書き"), "打った文は残る");
    assert_eq!(h.state().ui.notice, None);
    // 移った道でまた映して操作できる
    let moved = sent.load(Ordering::SeqCst);
    h.state_mut().ui.side_open = true;
    h.state_mut().ui.tab = ui::SideTab::Screen;
    run_until(&mut h, &peer, "移った道で映す", |h, v| picture_of(h, "pc-alpha").is_some() && v.iter().any(|l| l.starts_with("0 full ")));
    h.get_by_role_and_label(Role::Button, "操作する").click();
    let _ = run_inj(&mut h, &peer, 0.3);
    let p = on_picture(&h, 0.5, 0.5);
    give(&mut h, vec![Event::PointerMoved(p), button(p, PointerButton::Primary, true, Modifiers::NONE)]);
    give(&mut h, vec![button(p, PointerButton::Primary, false, Modifiers::NONE)]);
    until_inj(&mut h, &peer, "移った道でクリック", &["btn l True", "btn l False"]);
    assert!(sent.load(Ordering::SeqCst) > moved, "新しい道を通っている");
}

#[test]
fn keys_text_wheel_and_paste_reach_the_server() {
    let Some((peer, mut h)) = control_peer(&[]) else { return };
    let p = on_picture(&h, 0.5, 0.5);
    give(&mut h, vec![Event::PointerMoved(p), button(p, PointerButton::Primary, true, Modifiers::NONE)]);
    give(&mut h, vec![button(p, PointerButton::Primary, false, Modifiers::NONE)]);
    let _ = until_inj(&mut h, &peer, "準備", &["btn l False"]);
    let key = |key, m| Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: m };
    let ctrl_shift = Modifiers { shift: true, ..CTRL };
    // 組は 1 まとまり（サーバーの入れ手は押す順に並べる）
    give(&mut h, vec![key(Key::T, ctrl_shift)]);
    until_inj(&mut h, &peer, "Ctrl+Shift+T", &["keys 11+10+54"]);
    give(&mut h, vec![key(Key::Enter, Modifiers::NONE), key(Key::Tab, Modifiers::NONE), key(Key::Delete, Modifiers::NONE)]);
    until_inj(&mut h, &peer, "Enter・Tab・Delete", &["keys 0d", "keys 09", "keys 2e"]);
    // 字（サーバーは UTF-16 の単位で打つ）
    give(&mut h, vec![Event::Text("a".into()), Event::Ime(egui::ImeEvent::Commit("日".into()))]);
    until_inj(&mut h, &peer, "字", &["unit 97", "unit 26085"]);
    // ホイール・横・右クリック
    give(&mut h, vec![Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: egui::vec2(0.0, -1.0), phase: egui::TouchPhase::Move, modifiers: Modifiers::NONE, source: egui::MouseWheelSource::Wheel }]);
    until_inj(&mut h, &peer, "ホイール", &["wheelf -120"]);
    give(&mut h, vec![Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: egui::vec2(-1.0, 0.0), phase: egui::TouchPhase::Move, modifiers: Modifiers::NONE, source: egui::MouseWheelSource::Wheel }]);
    until_inj(&mut h, &peer, "横のホイール", &["hwheelf 120"]);
    give(&mut h, vec![button(p, PointerButton::Secondary, true, Modifiers::NONE), button(p, PointerButton::Secondary, false, Modifiers::NONE)]);
    until_inj(&mut h, &peer, "右クリック", &["btn r True", "btn r False"]);
    // Ctrl＋クリック: 押す前に Ctrl・手元で離せば相手も離す
    give(&mut h, vec![Event::ModifiersChanged(CTRL), button(p, PointerButton::Primary, true, CTRL)]);
    give(&mut h, vec![button(p, PointerButton::Primary, false, CTRL)]);
    let got = until_inj(&mut h, &peer, "Ctrl＋クリック", &["mod ctrl True", "btn l True", "btn l False"]);
    assert!(got.iter().position(|l| l == "mod ctrl True") < got.iter().position(|l| l == "btn l True"), "{got:?}");
    give(&mut h, vec![Event::ModifiersChanged(Modifiers::NONE)]);
    until_inj(&mut h, &peer, "Ctrl を離す", &["mod ctrl False"]);
    // 手元の字（改行あり＝貼り付け・クリップボードは偽の入れ手が受ける）
    tool_click(&mut h, "手元の字を貼り付け");
    let _ = run_inj(&mut h, &peer, 0.1);
    give(&mut h, vec![Event::Paste("a\nb".into())]);
    until_inj(&mut h, &peer, "貼り付け", &["paste 610a62"]);
    assert_eq!(h.state().model.screens["pc-alpha"].state, ScreenState::Ready, "切られていない");
}

/// 左ボタンと Ctrl を押したまま（Ctrl＋ドラッグの途中）。
fn holding(env: &[(&str, &str)]) -> Option<(Peer, Harness<'static, Share>, egui::Pos2)> {
    let (peer, mut h) = control_peer(env)?;
    let p = on_picture(&h, 0.4, 0.4);
    give(&mut h, vec![Event::ModifiersChanged(CTRL), Event::PointerMoved(p), button(p, PointerButton::Primary, true, CTRL)]);
    until_inj(&mut h, &peer, "押したまま", &["mod ctrl True", "btn l True"]);
    Some((peer, h, p))
}

/// 押したままから `leave` をして、相手の Ctrl と左ボタンが離れ、押し直さない事を見る。
fn expect_let_go(what: &str, leave: impl FnOnce(&mut Harness<'_, Share>)) {
    let Some((peer, mut h, _)) = holding(&[]) else { return };
    leave(&mut h);
    let got = until_inj(&mut h, &peer, what, &["btn l False", "mod ctrl False"]);
    let after = run_inj(&mut h, &peer, 0.6);
    assert!(got.iter().chain(&after).all(|l| l != "btn l True" && l != "mod ctrl True"), "{what}: 押し直さない: {got:?} {after:?}");
}

#[test]
fn leaving_by_the_view_button_lets_go() {
    expect_let_go("見る", |h| h.get_by_role_and_label(Role::Button, "見る").click_accesskit());
}

#[test]
fn losing_the_window_focus_lets_go() {
    expect_let_go("別のアプリ", |h| h.input_mut().focused = false);
}

#[test]
fn losing_the_frame_focus_lets_go() {
    expect_let_go("焦点を外す", |h| h.ctx.memory_mut(|m| m.request_focus(egui::Id::NULL.with("elsewhere"))));
}

#[test]
fn closing_the_side_panel_lets_go() {
    expect_let_go("欄を閉じる", |h| h.state_mut().ui.side_open = false);
}

#[test]
fn switching_the_tab_lets_go() {
    expect_let_go("別のタブ", |h| h.state_mut().ui.tab = ui::SideTab::Details);
}

#[test]
fn minimizing_lets_go() {
    expect_let_go("最小化", |h| {
        h.state_mut().hidden = true;
        h.input_mut().viewports.entry(egui::ViewportId::ROOT).or_default().minimized = Some(true);
    });
}

#[test]
fn locking_the_screen_lets_go() {
    expect_let_go("ロック", |h| h.state_mut().locked = true);
}

#[test]
fn pausing_lets_go() {
    let secs = std::rc::Rc::new(std::cell::Cell::new(0));
    let (now, base) = (secs.clone(), Instant::now());
    expect_let_go("一時停止", |h| {
        h.state_mut().ui.set_screen_clock(Box::new(move || base + Duration::from_secs(now.get())));
        h.step();
        secs.set(100_000);
    });
}

#[test]
fn changing_the_display_lets_go() {
    let Some((mut peer, mut h, _)) = holding(&[]) else { return };
    peer.say("mons");
    run_until(&mut h, &peer, "画面 2 が届く", |h, _| h.state().model.screens["pc-alpha"].monitors.len() >= 2);
    let _ = run_inj(&mut h, &peer, 0.3);
    if h.query_by_label("画面 2").is_none() {
        open_more(&mut h);
    }
    h.get_by_role_and_label(Role::Button, "画面 2").click_accesskit();
    until_inj(&mut h, &peer, "画面の切り替え", &["btn l False", "mod ctrl False"]);
}

/// サーバーが自分で離した（`released`）: 手元の覚えを消し、押し直さない・手元で離した時の `up` はサーバーが無視する。次の押しは普通に届く。
#[test]
fn a_release_by_the_server_is_not_pressed_again() {
    let Some((peer, mut h, p)) = holding(&[("PC_CLIENT_PEER_HOLD", "1.5")]) else { return };
    let got = until_inj(&mut h, &peer, "受け口が離す", &["btn l False", "mod ctrl False"]);
    let _ = got;
    let _ = run_inj(&mut h, &peer, 0.5);
    // まだ手元は押している体で動かす: 引かない・押さない
    let elsewhere = on_picture(&h, 0.7, 0.7);
    give(&mut h, vec![Event::PointerMoved(elsewhere)]);
    let got = run_inj(&mut h, &peer, 0.5);
    assert!(got.iter().all(|l| !l.starts_with("btn") && !l.starts_with("mod")), "{got:?}");
    give(&mut h, vec![button(p, PointerButton::Primary, false, CTRL), Event::ModifiersChanged(Modifiers::NONE)]);
    let got = run_inj(&mut h, &peer, 0.5);
    assert!(got.iter().all(|l| !l.starts_with("btn") && !l.starts_with("mod")), "離れた物は離さない: {got:?}");
    give(&mut h, vec![Event::PointerMoved(p), button(p, PointerButton::Primary, true, Modifiers::NONE), button(p, PointerButton::Primary, false, Modifiers::NONE)]);
    until_inj(&mut h, &peer, "次の押し", &["btn l True", "btn l False"]);
}

/// 接続が切れた（こちらが落ちた）: サーバーが離す。
#[test]
fn closing_the_connection_in_the_middle_of_a_drag_lets_go_on_the_server() {
    let Some((peer, h, _)) = holding(&[]) else { return };
    drop(h);
    let end = Instant::now() + Duration::from_secs(20);
    let mut got = Vec::new();
    while !(got.iter().any(|l| l == "btn l False") && got.iter().any(|l| l == "mod ctrl False")) {
        assert!(Instant::now() < end, "離さない: {got:?}");
        if let Ok(l) = peer.out.recv_timeout(Duration::from_millis(100)) {
            got.extend(l.strip_prefix("INJ ").map(str::to_owned));
        }
    }
}

/// 押してからサーバーの入れ手が呼ばれるまでの時間（偽のサーバー・この台の中）。
#[test]
fn the_time_from_a_press_to_the_injected_button_is_short() {
    let Some((peer, mut h)) = control_peer(&[]) else { return };
    let p = on_picture(&h, 0.5, 0.5);
    give(&mut h, vec![Event::PointerMoved(p)]);
    let _ = run_inj(&mut h, &peer, 0.3);
    let mut ms = Vec::new();
    for _ in 0..30 {
        let _ = run_inj(&mut h, &peer, 0.05);
        let start = Instant::now();
        give(&mut h, vec![button(p, PointerButton::Primary, true, Modifiers::NONE)]);
        loop {
            let l = peer.out.recv_timeout(Duration::from_secs(10)).expect("押しが届かない");
            if l == "INJ btn l True" {
                break;
            }
        }
        ms.push(start.elapsed().as_secs_f64() * 1000.0);
        give(&mut h, vec![button(p, PointerButton::Primary, false, Modifiers::NONE)]);
        until_inj(&mut h, &peer, "離し", &["btn l False"]);
    }
    ms.sort_by(f64::total_cmp);
    println!("MEASURE press→inject: {} 回・中央 {:.1} ms・最小 {:.1} ms・最大 {:.1} ms", ms.len(), ms[ms.len() / 2], ms[0], ms[ms.len() - 1]);
    assert!(ms[ms.len() / 2] < 500.0, "{ms:?}");
}

// ---------------------------------------------------------------- 画面共有の直接入力（rawkeys・偽のキー・偽のフック）
// サーバーは本物に `rawkeys` の取り決めを足した物（peer_rawkeys.py・受けた行を `RAW …` で出す）。本物のキーもフックも使わない:
// フックの中身（`RawKeys::hook_key`）へ偽の事象を入れる。

mod direct {
    use super::*;
    use app::rawkeys::{Decider, Platform, Raw, RawKeys};

    const HWND: isize = 4242;

    #[derive(Clone, Default)]
    struct Os(Arc<Mutex<Vec<String>>>);

    impl Platform for Os {
        fn hook(&self, hwnd: isize) {
            self.0.lock().unwrap().push(format!("hook {hwnd}"));
        }
        fn unhook(&self) {
            self.0.lock().unwrap().push("unhook".into());
        }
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

    struct Keys {
        raw: Arc<RawKeys>,
        dec: Decider,
        os: Os,
        time: u32,
    }

    impl Keys {
        fn hook(&mut self, vk: u32, scan: u32, extended: bool, up: bool) -> bool {
            self.time += 1;
            self.raw.beat(); // 画面のスレッドの鼓動（本番はウィンドウの手続き）
            self.raw.hook_key(&mut self.dec, Raw { vk, scan, extended, up, alt_down: false, time: self.time, own: false }, HWND)
        }

        fn tap(&mut self, vk: u32, scan: u32) {
            self.hook(vk, scan, false, false);
            self.hook(vk, scan, false, true);
        }

        /// 欄の中のボタンの押し・離し: マウスのフックが見て、ウィンドウの手続きにも伝言が届く。
        fn click(&mut self, press: bool) {
            self.time += 1;
            self.raw.hook_mouse(HWND, self.time, press.then_some(true));
            self.raw.window_mouse(self.time, None);
        }
    }

    fn raw_peer() -> Option<Peer> {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let peer_py = dir.join("../core/tests/peer.py");
        Peer::spawn_script(dir.join("tests/peer_rawkeys.py"), peer_py.to_str().unwrap(), &[], &[])
    }

    /// サーバーの行（`RAW `・`INJ `）を順のまま集めて、`want` が全部そろうまで回す。
    fn until_lines(h: &mut Harness<'_, Share>, peer: &Peer, got: &mut Vec<String>, what: &str, want: &[&str]) {
        let end = Instant::now() + Duration::from_secs(20);
        loop {
            h.step();
            got.extend(std::iter::from_fn(|| peer.out.try_recv().ok()).filter(|l| l.starts_with("RAW ") || l.starts_with("INJ ")));
            if want.iter().all(|w| got.iter().any(|l| l == w)) {
                return;
            }
            assert!(Instant::now() < end, "待ちきれない: {what}: {want:?} / {got:?}・帯: {:?}", h.state().ui.notice);
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// `secs` の間コマを回して、サーバーの行を順のまま集める。
    fn drain(h: &mut Harness<'_, Share>, peer: &Peer, got: &mut Vec<String>, secs: f64) {
        let end = Instant::now() + Duration::from_secs_f64(secs);
        while Instant::now() < end {
            until_lines(h, peer, got, "回す", &[]);
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn start() -> Option<(Peer, Harness<'static, Share>, Keys, Vec<String>)> {
        let mut peer = raw_peer()?;
        put_shot(&mut peer, 640, 360);
        let mut h = share_harness(vec![spec(&peer.addr())]);
        let os = Os::default();
        let raw = RawKeys::new(Box::new(os.clone()), Arc::new(|| {}));
        h.state_mut().ui.set_raw_keys(raw.clone());
        h.state_mut().ui.set_main_window(HWND);
        open_screen(&mut h, &peer, "pc-alpha", LID_A);
        start_viewing(&mut h, &peer, "pc-alpha");
        h.get_by_role_and_label(Role::Button, "操作する").click();
        let keys = Keys { raw, dec: Decider::new(), os, time: 0 };
        let mut got = Vec::new();
        until_lines(&mut h, &peer, &mut got, "直接入力を始める", &["RAW rawkeys 1", "RAW rheld -"]);
        Some((peer, h, keys, got))
    }

    #[test]
    fn keys_go_to_the_server_as_scan_codes_in_order_with_the_mouse_and_leaving_releases_them() {
        let Some((peer, mut h, mut keys, mut got)) = start() else { return };
        assert!(keys.os.0.lock().unwrap().iter().any(|c| c == "hook 4242"));
        // 相手の日本語入力の入切が出る
        let end = Instant::now() + Duration::from_secs(10);
        while h.query_by_label("あ").is_none() {
            h.step();
            std::thread::sleep(Duration::from_millis(10));
            assert!(Instant::now() < end, "「あ」が出ない");
        }
        keys.tap(0x41, 0x1E);
        until_lines(&mut h, &peer, &mut got, "打つ", &["RAW rkey d 1e", "RAW rkey u 1e"]);
        if server_types_raw_keys() {
            // 本物のサーバー（直接入力を持つ版）は、同じ番号を入れ手へ打つ
            until_lines(&mut h, &peer, &mut got, "入れ手", &["INJ scan 1e True", "INJ scan 1e False"]);
        }
        // Ctrl を押しながらのクリック: 相手でも Ctrl を押す → クリック → 離す（画面の 1 回より先に全部起きる）
        let p = on_picture(&h, 0.5, 0.5);
        give(&mut h, vec![Event::PointerMoved(p)]);
        drain(&mut h, &peer, &mut got, 0.3);
        got.clear();
        assert!(keys.hook(0xA2, 0x1D, false, false));
        keys.click(true);
        keys.click(false);
        assert!(keys.hook(0xA2, 0x1D, false, true));
        // 事象に Ctrl が付いていても（始める前から押していた時など）、マウスの行は修飾を押さない
        h.input_mut().events.extend([button(p, PointerButton::Primary, true, CTRL), button(p, PointerButton::Primary, false, CTRL)]);
        until_lines(&mut h, &peer, &mut got, "Ctrl+クリック", &["RAW rkey u 1d", "INJ btn l False"]);
        let at = |w: &str| got.iter().position(|l| l == w).unwrap_or_else(|| panic!("{w}: {got:?}"));
        assert!(at("RAW rkey d 1d") < at("INJ btn l True") && at("INJ btn l False") < at("RAW rkey u 1d"), "{got:?}");
        assert!(!got.iter().any(|l| l.starts_with("INJ mod")), "修飾はキーの道だけ: {got:?}");
        // 打った後にウィンドウが後ろへ回る: 押している物を離し、rawkeys をやめる
        got.clear();
        assert!(keys.hook(0xA0, 0x2A, false, false));
        until_lines(&mut h, &peer, &mut got, "Shift", &["RAW rkey d 2a"]);
        h.input_mut().focused = false;
        keys.raw.focus_lost(HWND);
        until_lines(&mut h, &peer, &mut got, "焦点を失う", &["RAW rkey u 2a", "RAW rheld -", "RAW rawkeys 0"]);
        let at = |w: &str| got.iter().position(|l| l == w).unwrap_or_else(|| panic!("{w}: {got:?}"));
        assert!(at("RAW rkey u 2a") < at("RAW rawkeys 0"), "離してから rawkeys をやめる: {got:?}");
        assert!(!keys.hook(0x41, 0x1E, false, false), "素通し");
        // 戻れば続ける
        got.clear();
        h.input_mut().focused = true;
        give(&mut h, vec![Event::PointerMoved(p), button(p, PointerButton::Primary, true, Modifiers::NONE), button(p, PointerButton::Primary, false, Modifiers::NONE)]);
        until_lines(&mut h, &peer, &mut got, "戻る", &["RAW rawkeys 1"]);
        // この PC の画面のロック: 押している物を離し、rawkeys をやめてから映すのをやめる
        got.clear();
        assert!(keys.hook(0xA0, 0x2A, false, false));
        until_lines(&mut h, &peer, &mut got, "Shift", &["RAW rkey d 2a"]);
        h.state_mut().locked = true;
        until_lines(&mut h, &peer, &mut got, "ロック", &["RAW rkey u 2a", "RAW rawkeys 0"]);
        for _ in 0..3 {
            keys.tap(0x41, 0x1E);
        }
        drain(&mut h, &peer, &mut got, 1.0);
        let off = got.iter().position(|l| l == "RAW rawkeys 0").unwrap();
        assert!(!got[off..].iter().any(|l| l.starts_with("RAW rkey") || l.starts_with("RAW rheld")), "やめた後は何も出さない: {got:?}");
        assert_server_never_cut(&peer);
    }

    fn server_types_raw_keys() -> bool {
        std::fs::read_to_string(pc_remote_dir().join("pc_remote.py")).is_ok_and(|s| s.contains("def raw_ok("))
    }

    /// サーバーが形の違う行（やめた後の `rkey` など）で接続を切っていない。
    fn assert_server_never_cut(peer: &Peer) {
        let log = String::from_utf8_lossy(&peer.err.lock().unwrap()).into_owned();
        assert!(!log.contains("ng "), "{log}");
    }

    #[test]
    fn ctrl_alt_q_ends_control_and_ctrl_shift_v_sends_the_local_text() {
        let Some((peer, mut h, mut keys, mut got)) = start() else { return };
        // Ctrl+Shift+V: 相手の Ctrl・Shift は離して、手元の字を送る（V は送らない）
        keys.hook(0xA2, 0x1D, false, false);
        keys.hook(0xA0, 0x2A, false, false);
        keys.hook(0x56, 0x2F, false, false);
        // 画面の回が Ctrl+Shift+V を受けて、手元の字を求める → 貼り付けの事象
        drain(&mut h, &peer, &mut got, 0.2);
        give(&mut h, vec![Event::Paste("hi".into())]);
        // 相手の入れ手は字を 1 単位ずつ出す（h=104・i=105）
        until_lines(&mut h, &peer, &mut got, "手元の字", &["RAW rkey u 1d", "RAW rkey u 2a", "INJ unit 104", "INJ unit 105"]);
        let at = |w: &str| got.iter().position(|l| l == w).unwrap_or_else(|| panic!("{w}: {got:?}"));
        assert!(at("RAW rkey u 2a") < at("INJ unit 104"), "修飾を離してから字: {got:?}");
        assert!(!got.iter().any(|l| l.ends_with(" 2f")), "V は送らない: {got:?}");
        keys.hook(0x56, 0x2F, false, true);
        keys.hook(0xA0, 0x2A, false, true);
        keys.hook(0xA2, 0x1D, false, true);
        // Ctrl+Alt+Q: 押したままを離してから抜ける
        got.clear();
        keys.hook(0xA2, 0x1D, false, false);
        keys.hook(0xA4, 0x38, false, false);
        keys.hook(0x51, 0x10, false, false);
        until_lines(&mut h, &peer, &mut got, "抜ける", &["RAW rkey u 38", "RAW rkey u 1d", "RAW rawkeys 0"]);
        assert!(!got.iter().any(|l| l.ends_with(" 10")), "Q は送らない: {got:?}");
        drain(&mut h, &peer, &mut got, 0.3);
        assert!(h.query_by_label("操作中（Ctrl+Alt+Q で終了）").is_none(), "「見る」に戻る");
        assert!(!keys.raw.armed() && !keys.hook(0x41, 0x1E, false, false), "抜けた後は素通し");
        let off = got.iter().position(|l| l == "RAW rawkeys 0").unwrap();
        assert!(!got[off..].iter().any(|l| l.starts_with("RAW rkey") || l.starts_with("RAW rheld")), "やめた後は何も出さない: {got:?}");
        assert_server_never_cut(&peer);
    }

    /// 手前のウィンドウを替えられる偽の OS（試験の別のウィンドウの取っ手は 0）。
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

    /// 「リモート」のウィンドウで操作中に Shift を押したまま、本体へ戻る・切り替えの一覧を開く・一覧へ戻る: 相手では離し、キーは手元へ。
    #[test]
    fn leaving_the_remote_window_lets_go_of_the_keys_and_passes_them_to_this_pc() {
        let Some(mut peer) = raw_peer() else { return };
        put_shot(&mut peer, 640, 360);
        let mut h = share_harness(vec![spec(&peer.addr())]);
        let c = own_window(&mut h);
        let front = Arc::new(std::sync::atomic::AtomicIsize::new(0));
        let raw = RawKeys::new(Box::new(Front(front.clone())), Arc::new(|| {}));
        h.state_mut().ui.set_raw_keys(raw.clone());
        h.state_mut().ui.open_remote(Some("開発".to_owned()));
        run_until(&mut h, &peer, "窓に絵", |h, _| picture_of(h, "pc-alpha").is_some() && win_rect(&c, "PC の画面", false).is_some());
        let mut got = Vec::new();
        until_lines(&mut h, &peer, &mut got, "選んだ後に直接入力", &["RAW rawkeys 1"]);
        let (mut dec, mut time) = (Decider::new(), 0);
        let mut hook = |vk: u32, scan: u32, up: bool| {
            time += 1;
            raw.beat();
            raw.hook_key(&mut dec, Raw { vk, scan, up, time, ..Default::default() }, 0)
        };
        for leave in ["本体が手前", "切り替えの一覧", "PC の一覧"] {
            got.clear();
            assert!(hook(0xA0, 0x2A, false), "{leave}: 呑んで送る");
            until_lines(&mut h, &peer, &mut got, leave, &["RAW rkey d 2a"]);
            match leave {
                "本体が手前" => front.store(HWND, std::sync::atomic::Ordering::SeqCst),
                "切り替えの一覧" => win_click(&mut h, &c, "PC を切り替え", true),
                _ => {
                    win_click(&mut h, &c, "PC を切り替え", true);
                    win_click(&mut h, &c, "PC の一覧", false);
                }
            }
            until_lines(&mut h, &peer, &mut got, leave, &["RAW rkey u 2a", "RAW rawkeys 0"]);
            let at = |w: &str| got.iter().position(|l| l == w).unwrap_or_else(|| panic!("{w}: {got:?}"));
            assert!(at("RAW rkey u 2a") < at("RAW rawkeys 0"), "{leave}: {got:?}");
            assert!(!hook(0x41, 0x1E, false) && !hook(0x41, 0x1E, true), "{leave}: 素通し");
            hook(0xA0, 0x2A, true);
            got.clear();
            match leave {
                "本体が手前" => front.store(0, std::sync::atomic::Ordering::SeqCst),
                "切り替えの一覧" => win_click(&mut h, &c, "PC を切り替え", true),
                _ => break,
            }
            // 画像を押してフォーカスを戻す
            let p = win_rect(&c, "PC の画面", false).expect("絵").center();
            for events in [vec![Event::PointerMoved(p)], vec![button(p, PointerButton::Primary, true, Modifiers::NONE)], vec![button(p, PointerButton::Primary, false, Modifiers::NONE)]] {
                win_give(&mut h, &c, events);
            }
            until_lines(&mut h, &peer, &mut got, "戻る", &["RAW rawkeys 1"]);
        }
        assert_server_never_cut(&peer);
    }

    /// 拾ってからサーバーが行を読むまでの時間（偽のサーバー・この台の中・画面の 1 コマを待たない）。
    #[test]
    fn the_time_from_a_key_to_the_server_does_not_wait_for_a_frame() {
        let Some((peer, mut h, mut keys, mut got)) = start() else { return };
        drain(&mut h, &peer, &mut got, 0.3);
        let mut ms = Vec::new();
        for i in 0..200 {
            if i % 20 == 0 {
                h.step(); // 映し続ける（画面の回はこの測りの外）
            }
            while peer.out.try_recv().is_ok() {}
            let up = i % 2 == 1;
            let start = Instant::now();
            keys.hook(0x41, 0x1E, false, up);
            let want = if up { "RAW rkey u 1e" } else { "RAW rkey d 1e" };
            while peer.out.recv_timeout(Duration::from_secs(10)).expect("行が届かない") != want {}
            ms.push(start.elapsed().as_secs_f64() * 1000.0);
        }
        ms.sort_by(f64::total_cmp);
        println!("MEASURE key→server: {} 回・中央 {:.2} ms・95% {:.2} ms・最大 {:.2} ms", ms.len(), ms[ms.len() / 2], ms[ms.len() * 95 / 100], ms[ms.len() - 1]);
        assert!(ms[ms.len() / 2] < 100.0, "{ms:?}");
    }

    /// サーバーが `rawkeys` を言わない（古い版）: 今の形（手元の日本語入力で変換して `text`）になる。
    #[test]
    fn a_server_without_rawkeys_keeps_the_old_way_and_so_does_the_local_typing_setting() {
        for local in [false, true] {
            let mut peer = if local { raw_peer() } else { Peer::spawn("screen", None) };
            let Some(peer) = peer.as_mut() else { return };
            put_shot(peer, 640, 360);
            let mut h = share_harness(vec![spec(&peer.addr())]);
            let os = Os::default();
            h.state_mut().ui.set_raw_keys(RawKeys::new(Box::new(os.clone()), Arc::new(|| {})));
            h.state_mut().ui.screen_type_remote = !local;
            open_screen(&mut h, peer, "pc-alpha", LID_A);
            start_viewing(&mut h, peer, "pc-alpha");
            h.get_by_role_and_label(Role::Button, "操作する").click();
            let _ = run_inj(&mut h, peer, 0.3);
            give(&mut h, vec![Event::Text("ab".into())]);
            let got = run_inj(&mut h, peer, 0.5);
            assert!(!got.is_empty(), "{local}: 字は今の道で届く: {got:?}");
            assert!(os.0.lock().unwrap().is_empty(), "{local}: フックを付けない: {:?}", os.0.lock().unwrap());
        }
    }
}

// ---------------------------------------------------------------- 「リモート」のウィンドウ（会話に結び付かない画面共有・本物と同じ別の viewport のウィンドウ）

type Win = std::rc::Rc<std::cell::RefCell<WinChild>>;

/// 2 台（開発・加工）のサーバー。どちらも偽の撮り手。
fn two_remote_peers() -> Option<(Peer, Peer, Harness<'static, Share>, Win)> {
    let mut a = Peer::spawn("screen", None)?;
    let mut b = Peer::spawn_env("screen", &[("PC_CLIENT_PEER_OTHER", "1")])?;
    put_shot(&mut a, 640, 360);
    put_shot(&mut b, 200, 120);
    let mut second = spec(&b.addr());
    (second.id, second.name) = ("pc-beta".into(), "加工".into());
    let mut h = share_harness(vec![spec(&a.addr()), second]);
    let c = own_window(&mut h);
    Some((a, b, h, c))
}

/// ウィンドウの中の、その字の所（同じ字が並ぶ時は一番上）。`part`＝字の一部でよい。
fn win_rect(c: &Win, label: &str, part: bool) -> Option<egui::Rect> {
    c.borrow().nodes.iter().filter(|(l, _)| if part { l.contains(label) } else { l == label }).map(|(_, r)| *r).min_by(|a, b| a.top().total_cmp(&b.top()))
}

/// ウィンドウへ入力を 1 回届ける。
fn win_give(h: &mut Harness<'_, Share>, c: &Win, events: Vec<Event>) {
    c.borrow_mut().events = events;
    h.step();
}

fn win_click(h: &mut Harness<'_, Share>, c: &Win, label: &str, part: bool) {
    let p = win_rect(c, label, part).unwrap_or_else(|| panic!("窓に「{label}」が無い: {:?}", c.borrow().nodes)).center();
    for events in [vec![Event::PointerMoved(p)], vec![button(p, PointerButton::Primary, true, Modifiers::NONE)], vec![button(p, PointerButton::Primary, false, Modifiers::NONE)], vec![Event::PointerGone]] {
        win_give(h, c, events);
    }
    h.step();
}

/// サーバーの出した行を順に（`INJ …` と `VIEW …` の両方）集める。
fn lines_of(h: &mut Harness<'_, Share>, peer: &Peer, secs: f64) -> Vec<String> {
    let end = Instant::now() + Duration::from_secs_f64(secs);
    let mut got = Vec::new();
    loop {
        h.step();
        got.extend(std::iter::from_fn(|| peer.out.try_recv().ok()));
        if Instant::now() >= end {
            return got;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// 会話を 1 本も開かずにウィンドウを出して、PC の名前を指定して映して、操作している形にする。
fn remote_operating(h: &mut Harness<'_, Share>, c: &Win, peer: &Peer, pc: &str, name: &str) {
    h.state_mut().ui.open_remote(Some(name.to_owned()));
    run_until(h, peer, "窓に絵", |h, _| picture_of(h, pc).is_some() && win_rect(c, "PC の画面", false).is_some());
    let _ = run_for(h, peer, 0.5);
    assert!(h.state().ui.screen_window() == Some(pc) && win_rect(c, "操作中（Ctrl+Alt+Q で終了）", false).is_some(), "始めから操作している: {:?}", c.borrow().nodes);
}

#[test]
fn switching_the_remote_window_lets_go_and_says_off_on_the_old_pc_first() {
    let Some((a, b, mut h, c)) = two_remote_peers() else { return };
    remote_operating(&mut h, &c, &a, "pc-alpha", "開発");
    let r = win_rect(&c, "PC の画面", false).expect("絵");
    let p = r.min + r.size() * 0.4;
    win_give(&mut h, &c, vec![Event::ModifiersChanged(CTRL), Event::PointerMoved(p), button(p, PointerButton::Primary, true, CTRL)]);
    until_inj(&mut h, &a, "押したまま", &["mod ctrl True", "btn l True"]);
    // サーバーは自分の名前（どちらも「開発」）を名乗る＝id で指定する
    h.state_mut().ui.open_remote(Some("pc-beta".to_owned()));
    let got = lines_of(&mut h, &a, 1.0);
    let at = |w: &str| got.iter().position(|l| l == w).unwrap_or_else(|| panic!("{w}: {got:?}"));
    let off = got.iter().position(|l| l.strip_prefix("VIEW ").is_some_and(is_off)).unwrap_or_else(|| panic!("off: {got:?}"));
    assert!(at("INJ btn l False") < off && at("INJ mod ctrl False") < off, "離してから off: {got:?}");
    run_until(&mut h, &b, "次の PC の絵", |h, _| picture_of(h, "pc-beta").is_some_and(|p| p.1 == [200, 120]));
    assert!(picture_of(&h, "pc-alpha").is_none(), "前の PC の絵は残さない");
    assert!(lines_of(&mut h, &a, 2.4).iter().all(|l| !l.starts_with("VIEW ")), "前の PC はもう映さない");
}

/// 本体を最小化していても: ウィンドウで替えた PC はつなぎ直して映し、前の PC は「離し・off」の後で閉じる。一覧の間は全部の PC へつなぎ、ウィンドウを片づければ閉じる。
#[test]
fn the_remote_window_keeps_working_while_the_main_window_is_hidden() {
    let Some((a, b, mut h, c)) = two_remote_peers() else { return };
    remote_operating(&mut h, &c, &a, "pc-alpha", "開発");
    let hide =|h: &mut Harness<'_, Share>, on: bool| {
        h.state_mut().hidden = on;
        h.input_mut().viewports.entry(egui::ViewportId::ROOT).or_default().minimized = Some(on);
    };
    let links = |h: &Harness<'_, Share>, pc: &str| h.state().bridge.link_counts(pc);
    let wait_links = |h: &mut Harness<'_, Share>, peer: &Peer, want: [(usize, usize); 2], what: &str| {
        let end = Instant::now() + Duration::from_secs(20);
        while [links(h, "pc-alpha").unwrap(), links(h, "pc-beta").unwrap()] != want {
            assert!(Instant::now() < end, "{what}: {:?} {:?}", links(h, "pc-alpha"), links(h, "pc-beta"));
            let _ = run_for(h, peer, 0.1);
        }
    };
    hide(&mut h, true);
    wait_links(&mut h, &a, [(1, 1), (0, 1)], "映している PC だけ主の接続");
    // ウィンドウで別の PC へ: 前の PC には off を言ってから閉じる
    let lines: Vec<String> = {
        h.state_mut().ui.open_remote(Some("pc-beta".to_owned()));
        lines_of(&mut h, &a, 1.0)
    };
    assert!(lines.iter().any(|l| l.strip_prefix("VIEW ").is_some_and(is_off)), "閉じる前に off: {lines:?}");
    run_until(&mut h, &b, "次の PC の絵", |h, _| picture_of(h, "pc-beta").is_some());
    wait_links(&mut h, &b, [(0, 1), (1, 1)], "映す PC を替えた");
    // 切り替えの一覧を開いた間は、全部の PC へつないで、つながっているかを見せる
    win_click(&mut h, &c, "PC を切り替え", true);
    wait_links(&mut h, &b, [(1, 1), (1, 1)], "切り替えの一覧の間");
    run_until(&mut h, &b, "一覧に様子", |_, _| c.borrow().nodes.iter().filter(|(l, _)| l.contains("接続済み・操作できます")).count() == 2);
    win_click(&mut h, &c, "PC の一覧", false);
    wait_links(&mut h, &b, [(1, 1), (1, 1)], "PC の一覧の間");
    // 一覧で選べば、ほかは閉じる
    run_until(&mut h, &b, "一覧に様子", |_, _| c.borrow().nodes.iter().filter(|(l, _)| l.contains("接続済み・操作できます")).count() == 2);
    win_click(&mut h, &c, "開発: ", true);
    wait_links(&mut h, &b, [(1, 1), (0, 1)], "選んだ後");
    run_until(&mut h, &a, "戻って映す", |h, _| picture_of(h, "pc-alpha").is_some());
    // ウィンドウを最小化（`main.rs` は映す PC も一覧も言わない）: 全部閉じる
    h.state_mut().window_min = true;
    wait_links(&mut h, &a, [(0, 1), (0, 1)], "窓も最小化");
    h.state_mut().window_min = false;
    wait_links(&mut h, &a, [(1, 1), (0, 1)], "戻す");
    run_until(&mut h, &a, "戻して映す", |h, _| picture_of(h, "pc-alpha").is_some());
    hide(&mut h, false);
    wait_links(&mut h, &a, [(1, 0), (1, 0)], "本体を戻す");
}

/// つなぎ直した後のウィンドウは「見る」（押し直さない）。
#[test]
fn a_reconnected_remote_window_is_in_view_mode() {
    let Some(mut peer) = Peer::spawn("screen", None) else { return };
    let port = peer.port;
    put_shot(&mut peer, 320, 180);
    let mut h = share_harness(vec![spec(&peer.addr())]);
    let c = own_window(&mut h);
    remote_operating(&mut h, &c, &peer, "pc-alpha", "開発");
    peer.kill();
    let end = Instant::now() + Duration::from_secs(20);
    while h.state().model.screens.get("pc-alpha").is_none_or(|s| s.state == ScreenState::Ready) {
        assert!(Instant::now() < end, "切れない");
        h.step();
        std::thread::sleep(Duration::from_millis(20));
    }
    let Some(mut peer) = Peer::spawn("screen", Some(port)) else { return };
    put_shot(&mut peer, 320, 180);
    run_until(&mut h, &peer, "また映る", |h, _| picture_of(h, "pc-alpha").is_some());
    let _ = run_for(&mut h, &peer, 0.6);
    assert_eq!(h.state().ui.screen_window(), Some("pc-alpha"), "同じ PC のまま");
    assert!(win_rect(&c, "PC の画面", false).is_some() && win_rect(&c, "操作中（Ctrl+Alt+Q で終了）", false).is_none(), "つなぎ直しは「見る」: {:?}", c.borrow().nodes);
}
