//! 結合試験: 試験用のサーバー（tests/peer.py＝pc-remote の本物の Server を試験の証明書・試験の鍵で立てる）に Rust の Link でつなぐ。
//!
//! 管理者の本物のサーバーには触れない（127.0.0.1 の空き番号・試験専用の証明書と鍵＝pc-remote/testdata）。
//! Python が見つからない台では飛ばす（`PC_CLIENT_TEST_PYTHON` に python.exe のフルパスを入れると使う・`PC_CLIENT_REQUIRE_PY=1` で飛ばさず落とす）。
//! サーバーの作業場所は既定でこの作業場所の `pc-remote`（`PC_CLIENT_PEER_ROOT` に別の `pc-remote` の道を入れると、そちらの Python を読んで動かす＝
//! 例: サーバーの作業場所で cli opts・cli new2 を確かめる。書き込みはしない＝`PYTHONDONTWRITEBYTECODE`）。能力の無いサーバーでは以前の試験は飛ばす。

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use pc_core::link::{Clock, Event, Link, LinkConfig, State, Timing};
use pc_core::proto::{self, Msg, Note, NoteKind};
use pc_core::tls;

const LID_A: &str = "local_0000000a-0000-4000-8000-00000000000a";
const LID_B: &str = "local_0000000b-0000-4000-8000-00000000000b";

fn key() -> proto::Key {
    let mut k = [0u8; 32];
    for (i, b) in k.iter_mut().enumerate() {
        *b = i as u8;
    }
    k
}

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
    if cfg!(windows) {
        // 素の `python` は Microsoft Store の呼び出し口に当たって止まる事がある＝入れ場所から本物を探す
        let local = std::env::var("LOCALAPPDATA").ok()?;
        for (dir, prefix) in [("Python", "pythoncore-"), ("Programs/Python", "Python3")] {
            let Ok(rd) = std::fs::read_dir(Path::new(&local).join(dir)) else { continue };
            let mut found: Vec<PathBuf> =
                rd.flatten().filter(|e| e.file_name().to_string_lossy().starts_with(prefix)).map(|e| e.path().join("python.exe")).filter(|p| p.is_file()).collect();
            found.sort();
            if let Some(p) = found.pop() {
                return Some(p);
            }
        }
        None
    } else {
        Some(PathBuf::from("python3"))
    }
}

/// 試験用のサーバーの子プロセス。
struct Peer {
    child: Child,
    stdin: Option<ChildStdin>,
    port: u16,
    out: Receiver<String>,
    err: Arc<Mutex<Vec<u8>>>,
}

impl Peer {
    /// 立てる。Python が無い台は None（試験を飛ばす）。
    fn spawn(mode: &str) -> Option<Peer> {
        let Some(py) = python() else {
            assert!(std::env::var("PC_CLIENT_REQUIRE_PY").is_err(), "Python が見つからない（PC_CLIENT_REQUIRE_PY）");
            eprintln!("SKIP: Python が見つからない＝結合試験を飛ばす（PC_CLIENT_TEST_PYTHON で指す）");
            return None;
        };
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/peer.py");
        let mut child = Command::new(py)
            .args(["-I", "-X", "utf8"])
            .arg(script)
            .arg(pc_remote_dir())
            .arg(mode)
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("受け口の試験の子を起こせない");
        let stdin = child.stdin.take();
        // サーバーの記録（標準エラー）は溜めておき、試験が落ちた時だけ出す
        let err = Arc::new(Mutex::new(Vec::new()));
        let (err2, stderr) = (err.clone(), child.stderr.take().unwrap());
        std::thread::spawn(move || {
            use std::io::Read;
            let mut buf = Vec::new();
            let mut r = stderr;
            let mut chunk = [0u8; 4096];
            while let Ok(n) = r.read(&mut chunk) {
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
        let peer = Peer::spawn("sidereal")?;
        match peer.next_out(Duration::from_secs(30)).as_deref() {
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
        assert_eq!(self.next_out(Duration::from_secs(10)).as_deref(), Some("done"), "記録へ足せない: {line}");
    }

    fn addr(&self) -> String {
        format!("127.0.0.1:{}", self.port)
    }

    fn say(&mut self, line: &str) {
        let s = self.stdin.as_mut().unwrap();
        writeln!(s, "{line}").unwrap();
        s.flush().unwrap();
    }

    /// 子の標準出力の次の行（accepted・closed）。
    fn next_out(&self, wait: Duration) -> Option<String> {
        self.out.recv_timeout(wait).ok()
    }
}

impl Drop for Peer {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!("--- 受け口の記録 ---
{}", String::from_utf8_lossy(&self.err.lock().unwrap()));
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

fn test_pin() -> tls::Pin {
    tls::pin_of_pem_file(pc_remote_dir().join("testdata/test-cert.pem").to_str().unwrap()).unwrap()
}

fn other_pin() -> tls::Pin {
    tls::pin_of_pem_file(pc_remote_dir().join("testdata/other-cert.pem").to_str().unwrap()).unwrap()
}

/// 試験の Link と受けたイベントの控え。
struct Rig {
    link: Link,
    rx: Receiver<Event>,
    log: Vec<Event>,
}

impl Rig {
    fn start(cfg: LinkConfig) -> Rig {
        let (tx, rx) = channel();
        Rig { link: Link::start(cfg, tx), rx, log: vec![] }
    }

    /// 条件に合う次のイベントを待つ（控えにも積む）。
    fn until(&mut self, secs: f64, mut pred: impl FnMut(&Event) -> bool) -> Option<Event> {
        let end = Instant::now() + Duration::from_secs_f64(secs);
        loop {
            let left = end.saturating_duration_since(Instant::now());
            match self.rx.recv_timeout(left) {
                Ok(e) => {
                    self.log.push(e.clone());
                    if pred(&e) {
                        return Some(e);
                    }
                }
                Err(_) => return None,
            }
        }
    }

    fn until_msg<T>(&mut self, secs: f64, mut f: impl FnMut(&Msg) -> Option<T>) -> T {
        let mut got = None;
        self.until(secs, |e| match e {
            Event::Msg(m) => {
                got = f(m);
                got.is_some()
            }
            _ => false,
        });
        got.unwrap_or_else(|| panic!("来ない: 受けた物 {:?}", self.log))
    }

    fn up(&mut self) {
        assert!(self.until(5.0, |e| *e == Event::State(State::Up)).is_some(), "Up にならない: {:?}", self.log);
        assert_eq!(self.link.state(), State::Up);
    }

    fn states(&self) -> Vec<State> {
        self.log.iter().filter_map(|e| if let Event::State(s) = e { Some(*s) } else { None }).collect()
    }
}

fn cfg(addr: &str) -> LinkConfig {
    LinkConfig::new("x7pro", key(), test_pin(), vec![addr.to_string()])
}

// ---------------------------------------------------------------- 本物のサーバー

#[test]
fn connects_names_itself_and_lists_sessions() {
    let Some(mut peer) = Peer::spawn("real") else { return };
    let mut r = Rig::start(cfg(&peer.addr()));
    r.up();
    // 鍵の通った最初の知らせ: caps → host
    let caps = r.until_msg(5.0, |m| if let Msg::Caps(c) = m { Some(c.clone()) } else { None });
    assert!(caps.has("conv"), "受け口が会話の板を言う: {caps:?}");
    let (id, label) = r.until_msg(5.0, |m| if let Msg::Host { id, label } = m { Some((id.clone(), label.clone())) } else { None });
    assert_eq!((id.as_str(), label.as_deref()), ("pc-alpha", Some("開発")));

    // 一覧を頼む
    assert!(r.link.send(&proto::cmd_sessions(10)));
    let list = r.until_msg(5.0, |m| if let Msg::Sessions(s) = m { Some(s.clone()) } else { None });
    let titles: Vec<&str> = list.iter().map(|s| s.title.as_str()).collect();
    assert_eq!(list.len(), 2, "{titles:?}");
    let a = list.iter().find(|s| s.lid == LID_A).expect("会話A");
    let b = list.iter().find(|s| s.lid == LID_B).expect("会話B");
    assert_eq!(a.title, "会話A");
    assert!(b.asks(), "名前に ❓");
    assert_eq!(a.src, "claude");

    // 会話の流れを追う: 始め → 塊（user の発言）→ 考え中でない
    assert!(r.link.send(&proto::cmd_watch(Some(LID_A)).unwrap()));
    let epoch = r.until_msg(5.0, |m| if let Msg::ConvStart { lid, epoch } = m { (lid == LID_A).then_some(*epoch) } else { None });
    let first = r.until_msg(5.0, |m| if let Msg::Block(b) = m { Some(b.clone()) } else { None });
    assert_eq!((first.epoch, first.seq, first.kind, first.text.as_str()), (epoch, 1, proto::BlockKind::User, "Aの発言"));
    // 始めは user の発言で終わっている＝考え中。Claude の文が足されたら塊が来る・終わりの印つきの文で考え中が終わる
    let st = r.until_msg(5.0, |m| if let Msg::ConvState { epoch: e, state } = m { (*e == epoch).then_some(*state) } else { None });
    assert_eq!(st, proto::ConvState::Busy);
    peer.say("append A 続きの返事");
    let blk = r.until_msg(5.0, |m| if let Msg::Block(b) = m { (b.kind == proto::BlockKind::Assistant).then(|| b.clone()) } else { None });
    assert_eq!((blk.epoch, blk.seq, blk.text.as_str()), (epoch, 2, "続きの返事"));
    peer.say("finish A 終わりの返事");
    let blk = r.until_msg(5.0, |m| if let Msg::Block(b) = m { (b.text == "終わりの返事").then(|| b.clone()) } else { None });
    assert_eq!((blk.epoch, blk.seq), (epoch, 3));
    let st = r.until_msg(5.0, |m| if let Msg::ConvState { epoch: e, state } = m { (*e == epoch).then_some(*state) } else { None });
    assert_eq!(st, proto::ConvState::Idle, "終わりの印＝考え中でない");
    // 別の会話へ: 番が替わる
    assert!(r.link.send(&proto::cmd_watch(Some(LID_B)).unwrap()));
    let epoch2 = r.until_msg(5.0, |m| if let Msg::ConvStart { lid, epoch } = m { (lid == LID_B).then_some(*epoch) } else { None });
    assert_ne!(epoch2, epoch);
    let first_b = r.until_msg(5.0, |m| if let Msg::Block(b) = m { (b.epoch == epoch2).then(|| b.clone()) } else { None });
    assert_eq!(first_b.text, "Bの発言");
    assert!(r.link.send(&proto::cmd_watch(None).unwrap()));

    // 前に出す・使用量（このサーバーは使用量の担当が無い＝読めていない）
    assert!(r.link.send(&proto::cmd_front(LID_B).unwrap()));
    let w = r.until_msg(5.0, |m| if let Msg::Fronted { lid, word } = m { (lid == LID_B).then(|| word.clone()) } else { None });
    assert_eq!(w, "ok");
    assert!(r.link.send(proto::CMD_USAGE));
    let u = r.until_msg(5.0, |m| if let Msg::Usage(u) = m { Some(u.clone()) } else { None });
    assert_eq!((u.at, u.wins.len()), (0, 0));

    assert_eq!(r.states(), vec![State::Up], "一度も切れていない");
    r.link.stop();
}

#[test]
fn pings_keep_the_connection_past_the_servers_idle_cut() {
    // サーバーは 2 秒何も来ないと切る設定（peer.py）。こちらの ping（1.5 秒）で 4 秒生きている事
    let Some(peer) = Peer::spawn("real") else { return };
    let mut r = Rig::start(cfg(&peer.addr()));
    r.up();
    let down = r.until(4.0, |e| matches!(e, Event::State(State::Down)));
    assert!(down.is_none(), "ping が届いていない: {:?}", r.log);
    assert_eq!(r.link.state(), State::Up);
    r.link.stop();
}

/// 右のサイドバーの行（サーバーの ctx・todo・term）を集めた物。
#[derive(Default, Debug)]
struct Side {
    ctx: Vec<proto::SideCtx>,
    todo: Vec<Vec<proto::TodoItem>>,
    terms: Vec<proto::TermLine>,
}

impl Side {
    fn of(e: &Event, lid: &str, out: &mut Side) {
        match e {
            Event::Msg(Msg::Ctx(c)) if c.lid == lid => out.ctx.push(c.clone()),
            Event::Msg(Msg::Todo { lid: l, items }) if l == lid => out.todo.push(items.clone()),
            Event::Msg(Msg::Term { lid: l, line }) if l == lid => out.terms.push(line.clone()),
            _ => {}
        }
    }
}

/// 条件が合うまで、その会話の ctx・todo・term を集める（合わなければ落ちる）。
fn collect_side(r: &mut Rig, lid: &str, secs: f64, mut done: impl FnMut(&Side) -> bool) -> Side {
    let mut side = Side::default();
    let got = r.until(secs, |e| {
        Side::of(e, lid, &mut side);
        done(&side)
    });
    assert!(got.is_some(), "サイドバーの行が揃わない: {side:?}\n受けた物: {:?}", r.log);
    side
}

/// 本物のサーバーにつなぎ、一覧（sessions 10）を頼んで会話 A を追う。`side 1` はまだ言わない。
fn watch_a_without_side(peer: &Peer) -> (Rig, proto::Caps) {
    let mut r = Rig::start(cfg(&peer.addr()));
    r.up();
    let caps = r.until_msg(5.0, |m| if let Msg::Caps(c) = m { Some(c.clone()) } else { None });
    assert!(caps.can_side(), "受け口 1.77.2 は caps に side を言う: {caps:?}");
    assert!(r.link.send(&proto::cmd_sessions(10)));
    assert!(r.link.send(&proto::cmd_watch(Some(LID_A)).unwrap()));
    r.until_msg(5.0, |m| if let Msg::Block(b) = m { (b.text == "Aの発言").then_some(()) } else { None });
    (r, caps)
}

/// サーバーの本物の `SideTail`・`_tell_side`（記録の Claude の jsonl から作る）: `side 1` を言った接続にだけ来る・言うまで・`side 0` の後は来ない・
/// 言い直すと今の分を送り直す。
#[test]
fn real_servers_side_lines_come_only_to_a_connection_that_said_side_1() {
    let Some(mut peer) = Peer::spawn_side() else { return };
    peer.rec("usage A 10 200 3000 77");
    peer.rec("use A Bash b1 echo 1");
    peer.rec("res A b1 ok 1");
    let (mut r, caps) = watch_a_without_side(&peer);
    // sessions 10 を言って会話を追っているが、side 1 を言わない接続には何も来ない（今のスマホなどと同じ）
    let early = r.until(1.5, |e| matches!(e, Event::Msg(Msg::Ctx(_) | Msg::Todo { .. } | Msg::Term { .. })));
    assert!(early.is_none(), "side 1 を言う前に来た: {:?}", r.log);
    // 言うと、今の分（ctx・term）が来る
    assert!(r.link.send_gated(&caps, &proto::cmd_side(true)));
    let side = collect_side(&mut r, LID_A, 8.0, |s| !s.ctx.is_empty() && !s.terms.is_empty());
    assert_eq!((side.ctx[0].used, side.ctx[0].window), (3210, None));
    assert_eq!((side.terms[0].n, side.terms[0].command.as_str(), side.terms[0].output.as_str()), (1, "echo 1", "1"));
    // 言い直すと今の分を番 1 から送り直す
    while r.rx.try_recv().is_ok() {}
    assert!(r.link.send_gated(&caps, &proto::cmd_side(true)));
    let again = collect_side(&mut r, LID_A, 8.0, |s| !s.ctx.is_empty() && !s.terms.is_empty());
    assert_eq!((again.ctx[0].used, again.terms[0].n), (3210, 1));
    // side 0 で止まる（サーバーが side 0 を読むまで少し待ってから記録を足す）
    assert!(r.link.send_gated(&caps, &proto::cmd_side(false)));
    std::thread::sleep(Duration::from_millis(700));
    while r.rx.try_recv().is_ok() {}
    peer.rec("usage A 9 0 0 0");
    peer.rec("use A Bash b2 echo 2");
    peer.rec("res A b2 ok 2");
    let late = r.until(1.5, |e| matches!(e, Event::Msg(Msg::Ctx(_) | Msg::Todo { .. } | Msg::Term { .. })));
    assert!(late.is_none(), "side 0 の後に来た: {:?}", r.log);
    r.link.stop();
}

/// 本物のサーバーが作る行の中身: ctx（ウィンドウは確かな時だけ）・todo（TaskCreate・TaskUpdate から）・term（走った命令と結果・鍵に見える所は「＊＊＊」・鍵の置き場を読む命令の結果は一言）。
#[test]
fn real_servers_ctx_todo_and_term_lines_carry_the_records_content() {
    let Some(mut peer) = Peer::spawn_side() else { return };
    peer.rec("usage A 10 200 3000 77");
    peer.rec("tcreate A c1 査読を直す");
    peer.rec("res A c1 ok Task #1 created successfully: 査読を直す");
    peer.rec("tcreate A c2 試験を回す");
    peer.rec("res A c2 ok Task #2 created successfully: 試験を回す");
    peer.rec("tupdate A u1 1 in_progress");
    peer.rec("res A u1 ok Updated task #1 activeForm, status");
    peer.rec("use A Bash b1 ls /nonexistent");
    peer.rec(r"res A b1 err \e[31mls: 無い\e[0m\n");
    peer.rec("use A Bash b2 cat ~/.ssh/id_ed25519");
    peer.rec("res A b2 ok -----BEGIN OPENSSH PRIVATE KEY-----");
    peer.rec("use A Bash b3 python show.py");
    peer.rec(&format!(r"res A b3 ok ANTHROPIC_API_KEY=sk-ant-{}\nPATH=C:/bin\nok", "x9".repeat(12)));
    // 広い字の長い結果: サーバーは署名つきで 8192 字（MAX_LINE）に収まるよう結果の前の方を削る＝こちらの読み（base64 8192 字まで）が落とさない
    peer.rec("use A Bash b4 cat big.txt");
    peer.rec(&format!("res A b4 ok {}終わり", "結".repeat(3990)));
    let (mut r, caps) = watch_a_without_side(&peer);
    assert!(r.link.send_gated(&caps, &proto::cmd_side(true)));
    let side = collect_side(&mut r, LID_A, 8.0, |s| !s.ctx.is_empty() && !s.todo.is_empty() && s.terms.len() >= 4);
    // ctx: 20 万のウィンドウだとは言わない（記録の model に [1m] は付かない）＝ウィンドウは -（None）
    assert_eq!((side.ctx[0].used, side.ctx[0].window), (3210, None), "入力＋書き込み＋読み込み（出力は数えない）");
    // todo: TaskCreate の件名・TaskUpdate の状態（サーバー）
    let todo = side.todo.last().unwrap();
    assert_eq!(todo.iter().map(|t| (t.text.as_str(), t.state)).collect::<Vec<_>>(), vec![("査読を直す", proto::TodoState::InProgress), ("試験を回す", proto::TodoState::Pending)]);
    // term: 結果が着いた順の通し番・ESC の色の指定は消える・走った時刻（記録の timestamp）
    let t: Vec<_> = side.terms.iter().take(3).collect();
    assert_eq!(t.iter().map(|x| x.n).collect::<Vec<_>>(), vec![1, 2, 3]);
    assert_eq!((t[0].command.as_str(), t[0].output.as_str(), t[0].ok, t[0].ms), ("ls /nonexistent", "ls: 無い", false, 1_796_864_523_456));
    assert_eq!((t[1].command.as_str(), t[1].ok), ("cat ~/.ssh/id_ed25519", true));
    assert_eq!(t[1].output, "（鍵の置き場を読む命令＝結果は送りません）", "鍵の置き場を読む命令の結果は一言");
    assert_eq!(t[2].command, "python show.py");
    assert!(t[2].output.contains("＊＊＊") && !t[2].output.contains("sk-ant-") && t[2].output.ends_with("ok"), "鍵に見える所は伏せる: {:?}", t[2].output);
    assert!(t[2].output.contains("PATH=C:/bin"), "鍵でない行は残る: {:?}", t[2].output);
    let (n, o) = (side.terms[3].n, &side.terms[3].output);
    assert_eq!((n, side.terms[3].command.as_str()), (4, "cat big.txt"));
    assert!(o.ends_with("結終わり") && o.chars().count() > 1000 && o.chars().count() < 4000, "結果の前の方だけ削る: {} 字", o.chars().count());
    // 20 万を越えれば 100 万のウィンドウ（変わった時だけ送る）
    peer.rec("usage A 250000 0 0 0");
    let side = collect_side(&mut r, LID_A, 8.0, |s| s.ctx.iter().any(|c| c.used == 250_000));
    let c = side.ctx.iter().find(|c| c.used == 250_000).unwrap();
    assert_eq!(c.window, Some(1_000_000));
    r.link.stop();
}

/// 見始めの term は直近 20 件（サーバーの SIDE_TERM_KEEP）で、1 回の見回り（0.1 秒）に 16 件（CONV_BURST）まで＝残りは次の見回り。見ていない会話の物は来ない・見る会話を替えると
/// 替えた会話の分が来る（前の会話の変わりは来ない）。
#[test]
fn real_servers_first_burst_is_last_20_sent_16_per_patrol_and_only_for_the_watched_conversation() {
    let Some(mut peer) = Peer::spawn_side() else { return };
    for i in 0..25 {
        peer.rec(&format!("use A Bash b{i} echo {i}"));
        peer.rec(&format!("res A b{i} ok {i}"));
    }
    peer.rec("usage B 2 0 0 0");
    peer.rec("use B Bash k1 echo B");
    peer.rec("res B k1 ok B");
    let (mut r, caps) = watch_a_without_side(&peer);
    assert!(r.link.send_gated(&caps, &proto::cmd_side(true)));
    // 来た時刻を控える
    let mut at: Vec<(u64, Instant)> = vec![];
    let mut side = Side::default();
    let got = r.until(8.0, |e| {
        if let Event::Msg(Msg::Term { lid, line }) = e {
            if lid == LID_A {
                at.push((line.n, Instant::now()));
            }
        }
        Side::of(e, LID_A, &mut side);
        side.terms.len() >= 20
    });
    assert!(got.is_some(), "見始めの 20 件が来ない: {:?}", side.terms.iter().map(|t| t.n).collect::<Vec<_>>());
    assert_eq!(side.terms.iter().map(|t| t.n).collect::<Vec<_>>(), (6..=25).collect::<Vec<u64>>(), "見始めは直近 20 件（番は 6〜25）");
    assert_eq!((side.terms[0].command.as_str(), side.terms[19].command.as_str()), ("echo 5", "echo 24"));
    let gap = |i: usize| at[i + 1].1.duration_since(at[i].1);
    assert!(gap(15) >= Duration::from_millis(30), "17 件目は次の見回りまで待つ（16 件ずつ）: 16〜17 件目の間 {:?}", gap(15));
    assert!((0..15).all(|i| gap(i) < gap(15)), "最初の 16 件は 1 回の見回りで続けて来る");
    // B の物は A を見ている接続へ来ない
    assert!(r.log.iter().all(|e| !matches!(e, Event::Msg(Msg::Ctx(c)) if c.lid == LID_B)), "B の ctx が来た");
    // A に足しても、B を見ている間は A の変わりは来ない・B の今の分が来る
    assert!(r.link.send(&proto::cmd_watch(Some(LID_B)).unwrap()));
    let b = collect_side(&mut r, LID_B, 8.0, |s| !s.ctx.is_empty() && !s.terms.is_empty());
    assert_eq!((b.ctx[0].used, b.terms[0].command.as_str(), b.terms[0].output.as_str()), (2, "echo B", "B"));
    while r.rx.try_recv().is_ok() {}
    peer.rec("usage A 9 0 0 0");
    assert!(r.until(1.5, |e| matches!(e, Event::Msg(Msg::Ctx(c)) if c.lid == LID_A)).is_none(), "見ていない会話の変わりが来た: {:?}", r.log);
    r.link.stop();
}

/// 会話のパネルの無いサーバーは caps に side を言わない＝`side 1` は関所で止まる（サーバーが知らない命令を送って接続を切られない）。
#[test]
fn a_server_without_the_conversation_board_does_not_say_side() {
    let Some(peer) = Peer::spawn("notify") else { return };
    let mut r = Rig::start(cfg(&peer.addr()));
    r.up();
    let caps = r.until_msg(5.0, |m| if let Msg::Caps(c) = m { Some(c.clone()) } else { None });
    assert!(!caps.can_side(), "{caps:?}");
    assert!(!r.link.send_gated(&caps, &proto::cmd_side(true)), "caps に side が無い受け口へは送らない");
    r.link.stop();
}

#[test]
fn wrong_certificate_value_is_badpin() {
    let Some(peer) = Peer::spawn("real") else { return };
    let mut c = cfg(&peer.addr());
    c.pin = other_pin();
    let mut r = Rig::start(c);
    assert!(r.until(5.0, |e| *e == Event::State(State::BadPin)).is_some(), "{:?}", r.log);
    assert!(!r.states().contains(&State::Up));
    assert!(!r.link.send("ping"), "BadPin の間は送らない");
    r.link.stop();
}

#[test]
fn wrong_key_is_badkey() {
    let Some(peer) = Peer::spawn("real") else { return };
    let mut c = cfg(&peer.addr());
    c.key = [7u8; 32];
    let mut r = Rig::start(c);
    assert!(r.until(5.0, |e| *e == Event::Ng("key".into())).is_some(), "{:?}", r.log);
    assert!(r.states().contains(&State::BadKey), "状態が先・訳が後: {:?}", r.log);
    assert!(!r.states().contains(&State::Up));
    r.link.stop();
}

#[test]
fn clock_off_by_two_minutes_is_badtime() {
    let Some(peer) = Peer::spawn("real") else { return };
    let mut c = cfg(&peer.addr());
    let real = c.clock.clone();
    c.clock = Arc::new(move || real() + 120_000) as Clock;
    let mut r = Rig::start(c);
    assert!(r.until(5.0, |e| *e == Event::Ng("time".into())).is_some(), "{:?}", r.log);
    assert!(r.states().contains(&State::BadTime), "{:?}", r.log);
    r.link.stop();
}

#[test]
fn unknown_device_name_is_refused() {
    let Some(peer) = Peer::spawn("real") else { return };
    let mut c = cfg(&peer.addr());
    c.dev = "nobody".into();
    let mut r = Rig::start(c);
    assert!(r.until(5.0, |e| *e == Event::State(State::BadKey)).is_some(), "{:?}", r.log);
    r.link.stop();
}

// ---------------------------------------------------------------- 偽のサーバー

#[test]
fn reply_with_wrong_signature_is_dropped_and_cut() {
    let Some(peer) = Peer::spawn("forge") else { return };
    let mut r = Rig::start(cfg(&peer.addr()));
    assert!(r.until(5.0, |e| *e == Event::State(State::BadKey)).is_some(), "印の違う ok で Up にしない: {:?}", r.log);
    assert!(!r.states().contains(&State::Up));
    assert_eq!(peer.next_out(Duration::from_secs(5)).as_deref(), Some("accepted"));
    assert_eq!(peer.next_out(Duration::from_secs(5)).as_deref(), Some("closed"), "偽の受け口は切る");
    r.link.stop();
}

#[test]
fn silent_server_is_cut_after_five_seconds_then_retried_later() {
    let Some(peer) = Peer::spawn("silent") else { return };
    let mut r = Rig::start(cfg(&peer.addr()));
    assert_eq!(peer.next_out(Duration::from_secs(5)).as_deref(), Some("accepted"));
    let t0 = Instant::now();
    assert_eq!(peer.next_out(Duration::from_secs(9)).as_deref(), Some("closed"), "5 秒何も来ない＝切れたと見て切る");
    let cut = t0.elapsed();
    assert!(cut >= Duration::from_millis(4500) && cut <= Duration::from_millis(7500), "切れるまで {cut:?}");
    // 間隔を置いてつなぎ直す（届いたが Up にならなかった＝1 秒）
    let t1 = Instant::now();
    assert_eq!(peer.next_out(Duration::from_secs(8)).as_deref(), Some("accepted"));
    let gap = t1.elapsed();
    assert!(gap >= Duration::from_millis(900), "寝ずに回っている: {gap:?}");
    assert!(!r.states().contains(&State::Up));
    let _ = r.until(0.1, |_| false);
    r.link.stop();
}

// ---------------------------------------------------------------- 住所の候補・捨てる命令

#[test]
fn next_address_is_tried_without_waiting() {
    let Some(peer) = Peer::spawn("real") else { return };
    // 先の住所は「つないですぐ閉じる」口（TLS の握手が途中で切れる）＝待たずに次の住所へ
    let dead = TcpListener::bind("127.0.0.1:0").unwrap();
    let dead_addr = dead.local_addr().unwrap().to_string();
    std::thread::spawn(move || {
        for c in dead.incoming().flatten() {
            drop(c);
        }
    });
    let mut c = cfg(&dead_addr);
    c.addrs.push(peer.addr());
    let started = Instant::now();
    let mut r = Rig::start(c);
    r.up();
    assert!(started.elapsed() < Duration::from_millis(900), "次の住所を寝ずに試す: {:?}", started.elapsed());
    r.link.stop();
}

/// R1: 値の違いは住所ごとの失敗＝次の住所へ進む（1つ目に別の証明書の偽の口があっても、2つ目の本物で Up になる）。
#[test]
fn badpin_on_one_address_moves_on_to_the_next() {
    let Some(fake) = Peer::spawn("othercert") else { return };
    let Some(peer) = Peer::spawn("real") else { return };
    let mut c = cfg(&fake.addr());
    c.addrs.push(peer.addr());
    let started = Instant::now();
    let mut r = Rig::start(c);
    r.up();
    assert!(!r.states().contains(&State::BadPin), "一部の住所の値の違いで BadPin にしない: {:?}", r.log);
    assert!(started.elapsed() < Duration::from_secs(3), "{:?}", started.elapsed());
    r.link.stop();
}

/// R1: 一巡して全部の住所が値の違いの時だけ BadPin。
#[test]
fn badpin_when_every_address_has_the_wrong_certificate() {
    let Some(a) = Peer::spawn("othercert") else { return };
    let Some(b) = Peer::spawn("othercert") else { return };
    let mut c = cfg(&a.addr());
    c.addrs.push(b.addr());
    let mut r = Rig::start(c);
    assert!(r.until(5.0, |e| *e == Event::State(State::BadPin)).is_some(), "{:?}", r.log);
    assert!(!r.states().contains(&State::Up));
    r.link.stop();
}

/// M1: サーバーに `ng` で断られて切れた時は、Up が続いていても寝ずにつなぎ直さず、間隔を広げる。
#[test]
fn refused_after_ok_widens_the_retry_gap() {
    let Some(peer) = Peer::spawn("ngloop") else { return };
    let mut c = cfg(&peer.addr());
    c.timing = Timing { retry_min: Duration::from_millis(100), ..Timing::default() }; // 0.3 秒の Up は「長く続いた」に当たる
    let r = Rig::start(c);
    let mut at = Vec::new();
    let end = Instant::now() + Duration::from_secs(20);
    while at.len() < 4 {
        let left = end.saturating_duration_since(Instant::now());
        match peer.next_out(left).as_deref() {
            Some("accepted") => at.push(Instant::now()),
            Some("closed") => {}
            other => panic!("つなぎ直しが来ない: {other:?}"),
        }
    }
    let gap3 = at[3] - at[2]; // 0.3 秒の Up ＋ 3 回目の間隔（0.4 秒）≒ 0.7 秒。寝ずに回るなら 0.3 秒ほど
    assert!(gap3 >= Duration::from_millis(600), "断られて切れたのに間隔が広がらない: {gap3:?}");
    r.link.stop();
}

/// M6: スレッドが panic で死んだら状態を Down にする（Up のまま残さない）。
#[test]
fn thread_panic_leaves_state_down() {
    let Some(peer) = Peer::spawn("real") else { return };
    let mut c = cfg(&peer.addr());
    c.wake = Some(Arc::new(|| panic!("試験: 糸の中の panic")));
    let r = Rig::start(c);
    std::thread::sleep(Duration::from_millis(1500)); // つながって、最初の知らせ（Up）で wake が panic してスレッドは死んでいる
    assert_eq!(r.link.state(), State::Down, "糸が死んだのに状態が Up のまま");
    r.link.stop();
}

#[test]
fn commands_are_dropped_unless_up() {
    // 誰も聞いていない住所
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap().to_string();
    drop(l);
    let mut c = cfg(&addr);
    c.timing = Timing { retry_min: Duration::from_millis(100), ..Timing::default() };
    let r = Rig::start(c);
    assert!(!r.link.send("sessions 1"));
    assert_eq!(r.link.state(), State::Down);
    r.link.stop();
}

// ---------------------------------------------------------------- 監視専用の接続（notify）

#[test]
fn notify_connection_gets_notes_and_refuses_everything_else() {
    let Some(mut peer) = Peer::spawn("notify") else { return };
    let mut c = cfg(&peer.addr());
    c.notify = true;
    let mut r = Rig::start(c);
    r.up();
    // 接続直後は今の全部（nt）→ 送り終えた印（ne）
    let shown = r.until_msg(8.0, |m| if let Msg::Note(Note::Shown { id, kind, lid, title, .. }) = m { Some((id.clone(), *kind, lid.clone(), title.clone())) } else { None });
    assert_eq!(shown.1, NoteKind::Perm);
    assert_eq!(shown.2.as_deref(), Some("local_T1"));
    assert!(shown.3.contains("直す仕事"), "{shown:?}");
    r.until_msg(8.0, |m| matches!(m, Msg::Note(Note::End)).then_some(()));
    assert!(!r.log.iter().any(|e| matches!(e, Event::Msg(Msg::Caps(_)))), "見張りには caps が来ない");
    // 消えたら nx
    peer.say("clear-perms");
    let gone = r.until_msg(8.0, |m| if let Msg::Note(Note::Gone { id }) = m { Some(id.clone()) } else { None });
    assert_eq!(gone, shown.0);
    // 監視は打つ・映すの命令を送れない（ping・notify 以外はサーバーが断って切る）
    assert!(r.link.send("move 1 1"));
    assert!(r.until(5.0, |e| *e == Event::Ng("watch".into())).is_some(), "{:?}", r.log);
    r.link.stop();
}

// ---------------------------------------------------------------- 打つ・押す・始める側

use pc_core::proto::{AgentState, CliAuth, CliDid, ConvState, ReplyConv, ReplyKind};
use serde_json::{Value, json};

const LID_NONE: &str = "local_0000000c-0000-4000-8000-00000000000c";
/// サーバーに無いカードの番号（どのカードにも当たらない＝何も打たない）。
const NO_SUCH_REPLY: u64 = 987_654_321_012_345;

fn caps_of(r: &mut Rig) -> proto::Caps {
    r.until_msg(5.0, |m| if let Msg::Caps(c) = m { Some(c.clone()) } else { None })
}

/// 能力に合う命令を送る（合わなければ落とす）。
fn send(r: &Rig, caps: &proto::Caps, cmd: Result<String, proto::CmdError>) {
    let cmd = cmd.expect("命令を作れる");
    assert!(r.link.send_gated(caps, &cmd), "送れない（能力か接続）: {cmd}");
}

fn csaid_word(r: &mut Rig, lid: &str) -> String {
    r.until_msg(10.0, |m| if let Msg::Csaid { lid: l, word, .. } = m { (l == lid).then(|| word.clone()) } else { None })
}

fn ask_peer(peer: &mut Peer, line: &str) -> String {
    peer.say(line);
    peer.next_out(Duration::from_secs(10)).unwrap_or_else(|| panic!("check の返事が来ない: {line}"))
}

/// 借りているサーバーが cli opts・new2 を読めるか（check の子が caps の言葉で言う＝版の文字を見ない・実際のクライアントの判断 `can_cli_opts`・`can_clinew2` と同じ）。
fn peer_has_177(caps: &str) -> bool {
    let c = proto::Caps(caps.trim_start_matches("ok ").split(' ').filter(|w| !w.is_empty()).map(String::from).collect());
    c.can_cli_opts() && c.can_clinew2()
}

#[test]
fn builders_agree_with_the_servers_own_parser() {
    // サーバーの命令の読み（check_args）に、こちらが作った行を読ませる＝サーバーが接続ごと切る形（ng form）を作っていない事・字が戻る事
    let Some(mut peer) = Peer::spawn("check") else { return };
    let has177 = peer_has_177(&ask_peer(&mut peer, "caps"));
    let data: Vec<u8> = (0..5000u32).map(|i| (i % 251) as u8).collect();
    let tricky = "a\r\nb\u{200b}c 👨\u{200d}👩 \u{e0067}\u{feff}d\u{0}e  ";
    let mut cases: Vec<(String, Value)> = vec![
        (proto::cmd_sessions(10), json!([true, 10])),
        (proto::cmd_sessions(0), json!([false, false])),
        (proto::cmd_watch(Some(LID_A)).unwrap(), json!([LID_A])),
        (proto::cmd_watch(None).unwrap(), json!([null])),
        (proto::cmd_front(LID_B).unwrap(), json!([LID_B])),
        (proto::cmd_csay(LID_A, "続けて\n2行目 空白", false).unwrap(), json!([LID_A, "続けて\n2行目 空白", false])),
        (proto::cmd_csay(LID_A, "😀", true).unwrap(), json!([LID_A, "😀", true])),
        (proto::cmd_csay(LID_A, "", false).unwrap(), json!([LID_A, null, false])),
        (proto::cmd_csay(LID_A, &"あ".repeat(1000), false).unwrap(), json!([LID_A, "あ".repeat(1000), false])),
        (proto::cmd_say(12, Some(2), "はい", true).unwrap(), json!([12, 2, "はい", true])),
        (proto::cmd_say(12, None, "はい", false).unwrap(), json!([12, null, "はい", false])),
        (proto::cmd_hint(None, false).unwrap(), json!([null, false])),
        (proto::cmd_hint(Some(7), true).unwrap(), json!([7, true])),
        (proto::cmd_choose(34, 3).unwrap(), json!([34, 3])),
        (proto::cmd_fb("直して\r\nください").unwrap(), json!(["直して ください"])),
        (proto::cmd_fb(tricky).unwrap(), json!([proto::fb_clean(tricky)])),
        (proto::cmd_fb(&"😀".repeat(300)).unwrap(), json!(["😀".repeat(300)])),
        (proto::cmd_cli_dirs(), json!(["dirs"])),
        (proto::cmd_cli_new("xcli", "C:/w/作業", "はじめまして").unwrap(), json!(["new", "xcli", "C:/w/作業", "はじめまして"])),
        (proto::cmd_cli_perm(LID_A, "p12", true).unwrap(), json!(["perm", LID_A, "p12", true])),
        (proto::cmd_cli_perm(LID_A, "p12", false).unwrap(), json!(["perm", LID_A, "p12", false])),
        (proto::cmd_cli_stop(LID_B).unwrap(), json!(["stop", LID_B])),
        (proto::cmd_agents(), json!([])),
        (proto::cmd_anew("gemini", "はじめまして\n2行目").unwrap(), json!(["gemini", "はじめまして\n2行目"])),
        (proto::cmd_fput(1, 5000, "写真.png").unwrap(), json!([1, 5000, "写真.png"])),
        (proto::cmd_fdat(1, &data, 0).unwrap(), json!([1, 0, proto::hex(&data[..proto::FILE_CHUNK])])),
        (proto::cmd_fdat(1, &data, 4500).unwrap(), json!([1, 4500, proto::hex(&data[4500..])])),
        (proto::cmd_fend(1, &data), json!([1, proto::hex(&sha2_of(&data))])),
    ];
    // 宣言（接続ごと）と、呼び名・自動で再起動の頼み
    cases.push((proto::CMD_PRESENCE_ON.to_owned(), json!([true])));
    cases.push((proto::CMD_CBQ_ON.to_owned(), json!([true])));
    cases.push((proto::CMD_ALIAS_ON.to_owned(), json!([true])));
    cases.push((proto::CMD_KEEPALIVE_ON.to_owned(), json!([true])));
    cases.push((proto::cmd_alias(LID_A, Some("経理の窓口")).unwrap(), json!([LID_A, proto::cmd_alias(LID_A, Some("経理の窓口")).unwrap().rsplit(' ').next().unwrap()])));
    cases.push((proto::cmd_alias(LID_A, None).unwrap(), json!([LID_A, "-"])));
    cases.push((proto::cmd_keepalive(LID_A, true).unwrap(), json!([LID_A, true])));
    cases.push((proto::cmd_keepalive(LID_B, false).unwrap(), json!([LID_B, false])));
    if has177 {
        cases.push((proto::cmd_cli_opts("gcli").unwrap(), json!(["opts", "gcli"])));
        cases.push((
            proto::cmd_cli_new2("ccli", "C:/w", Some("opus"), Some("high"), "plan", "文").unwrap(),
            json!(["new2", "ccli", "C:/w", "opus", "high", "plan", "文"]),
        ));
        cases.push((proto::cmd_cli_new2("xcli", "C:/w", None, None, "ask", "文").unwrap(), json!(["new2", "xcli", "C:/w", "-", "-", "ask", "文"])));
        cases.push((
            proto::cmd_cli_new2("ccli", "C:/w", Some("gpt-5.5[1m]"), Some("x-high"), "ask", "文").unwrap(),
            json!(["new2", "ccli", "C:/w", "gpt-5.5[1m]", "x-high", "ask", "文"]),
        ));
    } else {
        // 古いサーバーは cli opts・new2 を知らない（ng form で切る）＝能力を見て送らない事が大事
        assert!(ask_peer(&mut peer, &proto::cmd_cli_opts("ccli").unwrap()).starts_with("ng"));
        assert!(ask_peer(&mut peer, &proto::cmd_cli_new2("ccli", "C:/w", None, None, "ask", "x").unwrap()).starts_with("ng"));
    }
    for (line, want) in cases {
        let got = ask_peer(&mut peer, &line);
        let body = got.strip_prefix("ok ").unwrap_or_else(|| panic!("受け口が読めない形: {line} → {got}"));
        let got: Value = serde_json::from_str(body).unwrap();
        assert_eq!(got, want, "{line}");
    }
    // サーバーが断る形（作らない物）: 作れない形は私の側でも作らない
    for bad in ["csay local_x aGk", "cli new ccli YQ", "cli perm local_x p1 y", "choose 1 10", "fb"] {
        assert!(ask_peer(&mut peer, bad).starts_with("ng"), "{bad}");
    }
}

fn sha2_of(data: &[u8]) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    Sha256::digest(data).into()
}

#[test]
fn server_formatted_lines_parse_in_rust() {
    // サーバーが実際に使う行の作り方（agents_line・cli_dirs_line・reply_line…）の出力を、こちらの読みに通す
    let Some(peer) = Peer::spawn("emit") else { return };
    let mut lines = std::collections::HashMap::new();
    loop {
        let l = peer.next_out(Duration::from_secs(10)).expect("emit の行が来ない");
        if l == "END" {
            break;
        }
        let (k, v) = l.split_once('\t').expect("名前<TAB>本文");
        lines.insert(k.to_string(), v.to_string());
    }
    let get = |k: &str| proto::parse(&lines[k]).unwrap_or_else(|| panic!("読めない: {k} → {}", lines[k]));

    let Msg::Agents(a) = get("agents") else { panic!() };
    assert_eq!(
        a,
        vec![
            ("claude".into(), AgentState::NoLogin),
            ("gemini".into(), AgentState::Ready),
            ("codex".into(), AgentState::Expired),
            ("local".into(), AgentState::Missing)
        ]
    );
    let Msg::CliDirs(d) = get("cli_dirs") else { panic!() };
    assert_eq!(d.kinds.iter().map(|k| (k.kind.as_str(), k.auth)).collect::<Vec<_>>(), [("ccli", CliAuth::Ready), ("xcli", CliAuth::NoLogin), ("gcli", CliAuth::Expired)]);
    assert_eq!(d.dirs.iter().map(|x| (x.name.as_str(), x.path.as_str())).collect::<Vec<_>>(), [("作業", "C:/work/作業"), ("b", "C:/b")]);
    assert_eq!(get("cli_dirs_none"), Msg::CliDirs(proto::CliDirs::default()));
    // サーバーの表の種類（本物の cli_kinds_line）を全部読める・cli dirs に表の種類が入っても読める
    if lines.contains_key("cli_kinds") {
        let Msg::CliKinds(k) = get("cli_kinds") else { panic!() };
        assert_eq!(k.iter().take(3).map(|x| (x.kind.as_str(), x.name.as_str())).collect::<Vec<_>>(), [("ccli", "Claude"), ("xcli", "Codex"), ("gcli", "Antigravity")]);
        assert!(k.iter().any(|x| x.kind == "qwencli" && x.name == "Qwen Code" && x.src == "qwencli"), "{k:?}");
        assert!(!k.iter().any(|x| x.kind == "gemcli"), "Gemini CLI は 12/16 に受け口の表から外した: {k:?}");
        let Msg::CliDirs(d) = get("cli_dirs_acp") else { panic!() };
        assert_eq!(d.kinds.iter().map(|x| x.kind.as_str()).collect::<Vec<_>>(), k.iter().map(|x| x.kind.as_str()).collect::<Vec<_>>(), "並びは表の並び");
    }

    let Msg::Reply(r) = get("reply") else { panic!() };
    assert_eq!((r.id, r.kind, r.mark, r.title.as_str(), r.question.as_str(), r.body.as_str()), (9, ReplyKind::Ask, 'b', "会話 ❓", "どれにする？", "本文\n2行目"));
    assert_eq!(r.options, ["案1", "案2", "案3"]);
    assert!(r.needs_answer());
    let Msg::Reply(r) = get("reply_plain") else { panic!() };
    assert_eq!((r.kind, r.mark, r.options.len()), (ReplyKind::Reply, '-', 0));
    assert_eq!(get("rmeta"), Msg::ReplyMeta { id: 9, conv: ReplyConv::Lid(LID_A.into()), notes: vec!["注1".into(), String::new(), "注3".into()] });
    let Msg::ReplyMeta { conv, .. } = get("rmeta_missing") else { panic!() };
    assert_eq!(conv, ReplyConv::Missing);
    let Msg::Choices(c) = get("choices") else { panic!() };
    assert_eq!((c.id, c.kind.as_deref(), c.question.as_str(), c.options.len()), (5, Some("ask"), "どれ？", 2));
    let Msg::Choices(c) = get("choices_none") else { panic!() };
    assert!(c.none());
    if let Some(l) = lines.get("opts") {
        let Some(Msg::CliOpts(o)) = proto::parse(l) else { panic!("読めない opts: {l}") };
        assert_eq!((o.kind.as_str(), o.def_model.as_deref(), o.models.len()), ("ccli", Some("opus"), 2));
        assert_eq!(o.model("opus").unwrap().efforts, ["low", "high"]);
        assert_eq!(o.model("opus").unwrap().def_effort.as_deref(), Some("high"));
        assert_eq!(o.perms, ["ask", "plan"]);
        assert!(o.allows(Some("opus"), Some("low"), "plan") && !o.allows(Some("haiku"), Some("low"), "ask"));
    }
}

#[test]
fn typing_side_against_the_real_server() {
    let Some(peer) = Peer::spawn("real") else { return };
    let mut r = Rig::start(cfg(&peer.addr()));
    r.up();
    let caps = caps_of(&mut r);
    assert!(caps.can_say() && caps.can_files() && caps.can_choose() && caps.can_reply() && caps.can_hint() && caps.can_fb(), "{caps:?}");
    assert!(!caps.can_cli() && !caps.can_agents() && !caps.can_cli_opts() && !caps.can_clinew2(), "この受け口は CLI を持たない: {caps:?}");
    assert_eq!(caps.sessions_level(), 1);

    send(&r, &caps, Ok(proto::cmd_sessions(caps.sessions_level())));
    r.until_msg(5.0, |m| matches!(m, Msg::Sessions(s) if s.len() == 2).then_some(()));
    send(&r, &caps, proto::cmd_watch(Some(LID_A)));
    r.until_msg(5.0, |m| matches!(m, Msg::ConvState { state: ConvState::Busy, .. }).then_some(()));

    // 会話へ打つ: 答えている最中（記録の最後が user の発言）は打たない＝running・頭が @ の文は unsafe・無い会話は gone
    send(&r, &caps, proto::cmd_csay(LID_A, "続けて", false));
    assert_eq!(csaid_word(&mut r, LID_A), "running");
    send(&r, &caps, proto::cmd_csay(LID_A, "@だれか", true));
    assert_eq!(csaid_word(&mut r, LID_A), "unsafe");
    send(&r, &caps, proto::cmd_csay(LID_NONE, "続けて", false));
    assert_eq!(csaid_word(&mut r, LID_NONE), "gone");
    send(&r, &caps, proto::cmd_csay(LID_A, "", false));
    assert_eq!(csaid_word(&mut r, LID_A), "running", "空の送る（灰色の候補）も同じ関所");

    // 選ぶ・返事のカード・灰色の候補: 今出ていないカード＝gone（何も打たない）
    send(&r, &caps, proto::cmd_choose(NO_SUCH_REPLY, 0));
    let (id, n, w) = r.until_msg(5.0, |m| if let Msg::Answer { id, n, word } = m { Some((*id, *n, word.clone())) } else { None });
    assert_eq!((id, n, w.as_str()), (NO_SUCH_REPLY, 0, "gone"));
    send(&r, &caps, proto::cmd_say(NO_SUCH_REPLY, None, "はい", false));
    let w = r.until_msg(5.0, |m| if let Msg::Said { id, word } = m { (*id == NO_SUCH_REPLY).then(|| word.clone()) } else { None });
    assert_eq!(w, "gone");
    send(&r, &caps, proto::cmd_hint(Some(NO_SUCH_REPLY), false));
    let w = r.until_msg(5.0, |m| if let Msg::Said { id, word } = m { (*id == NO_SUCH_REPLY).then(|| word.clone()) } else { None });
    assert_eq!(w, "gone");

    // CLI・エージェントは能力が無い＝作った命令でも関所で止まる（古いサーバーに送って切られない）
    for cmd in [proto::cmd_cli_dirs(), proto::cmd_cli_new("ccli", "C:/w", "x").unwrap(), proto::cmd_cli_stop(LID_A).unwrap(), proto::cmd_agents(), proto::cmd_anew("claude", "x").unwrap()] {
        assert!(!r.link.send_gated(&caps, &cmd), "止めるはず: {cmd}");
    }
    // 関所を通さずに送ると、サーバーはこの断る語を返す（能力の無いサーバーの答え）
    assert!(r.link.send(&proto::cmd_cli_dirs()));
    assert_eq!(r.until_msg(5.0, |m| if let Msg::CliDirs(d) = m { Some(d.clone()) } else { None }), proto::CliDirs::default());
    assert!(r.link.send(&proto::cmd_cli_new("ccli", "C:/w", "x").unwrap()));
    let (k, lid, w) = r.until_msg(5.0, |m| if let Msg::CliNewed { kind, lid, word } = m { Some((kind.clone(), lid.clone(), word.clone())) } else { None });
    assert_eq!((k.as_str(), lid, w.as_str()), ("ccli", None, "none"), "CLI が使えない＝none");
    assert!(r.link.send(&proto::cmd_cli_perm(LID_A, "p1", true).unwrap()));
    let (l, what, w) = r.until_msg(5.0, |m| if let Msg::CliDid { lid, what, word } = m { Some((lid.clone(), *what, word.clone())) } else { None });
    assert_eq!((l.as_str(), what, w.as_str()), (LID_A, CliDid::Perm, "gone"));
    assert!(r.link.send(&proto::cmd_cli_stop(LID_A).unwrap()));
    let (_, what, w) = r.until_msg(5.0, |m| if let Msg::CliDid { lid, what, word } = m { Some((lid.clone(), *what, word.clone())) } else { None });
    assert_eq!((what, w.as_str()), (CliDid::Stop, "gone"));
    assert!(r.link.send(&proto::cmd_agents()));
    assert_eq!(r.until_msg(5.0, |m| if let Msg::Agents(a) = m { Some(a.clone()) } else { None }), vec![]);
    assert!(r.link.send(&proto::cmd_anew("claude", "はじめまして").unwrap()));
    let (k, lid, w) = r.until_msg(5.0, |m| if let Msg::Anewed { kind, lid, word } = m { Some((kind.clone(), lid.clone(), word.clone())) } else { None });
    assert_eq!((k.as_str(), lid, w.as_str()), ("claude", None, "none"));

    // サーバーの側の止めるスイッチ・形の違う行は ng で切る（作らない形を送ると切られる＝関所と builder が守る理由）
    assert_eq!(r.link.state(), State::Up, "ここまで一度も切れていない");
    r.link.stop();
    drop(peer);
}

/// CLI の会話の許可・止める・書きかけの流れ（偽の CLI・サーバーの LiveCliTest と同じ組み方）。
#[test]
fn cli_conversation_end_to_end() {
    let Some(peer) = Peer::spawn("cli") else { return };
    let mut r = Rig::start(cfg(&peer.addr()));
    r.up();
    let caps = caps_of(&mut r);
    assert!(caps.can_cli() && caps.can_agents() && caps.can_cli_auth2(), "{caps:?}");
    // サーバー以上（caps `objs`）は 11・それより前は 10
    assert!(matches!(caps.sessions_level(), 10 | 11), "{}", caps.sessions_level());
    send(&r, &caps, Ok(proto::cmd_sessions(caps.sessions_level())));

    // 作業フォルダの候補と使える CLI
    send(&r, &caps, Ok(proto::cmd_cli_dirs()));
    let dirs = r.until_msg(10.0, |m| if let Msg::CliDirs(d) = m { Some(d.clone()) } else { None });
    assert!(dirs.has("ccli") && dirs.has("xcli"), "{dirs:?}");
    assert_eq!(dirs.dirs.len(), 1);
    assert_eq!(dirs.dirs[0].name, "作業");
    let work = dirs.dirs[0].path.clone();

    // 候補に無い道は断られる（nodir）
    send(&r, &caps, proto::cmd_cli_new("ccli", "C:/not/a/candidate", "x"));
    let (lid, w) = r.until_msg(10.0, |m| if let Msg::CliNewed { lid, word, .. } = m { Some((lid.clone(), word.clone())) } else { None });
    assert_eq!((lid, w.as_str()), (None, "nodir"));

    // 始める（候補の道・最初の文）
    send(&r, &caps, proto::cmd_cli_new("ccli", &work, "はじめまして"));
    let (kind, lid, w) = r.until_msg(10.0, |m| if let Msg::CliNewed { kind, lid, word } = m { Some((kind.clone(), lid.clone(), word.clone())) } else { None });
    assert_eq!((kind.as_str(), w.as_str()), ("ccli", "ok"));
    let lid = lid.expect("ok なら番号がある");
    send(&r, &caps, proto::cmd_watch(Some(&lid)));
    let first = r.until_msg(10.0, |m| if let Msg::Block(b) = m { (b.kind == proto::BlockKind::Assistant).then(|| b.text.clone()) } else { None });
    assert_eq!(first, "クロードの答え");

    // 道具を使いたい → 許可の問いが来る → 許す
    say_when_free(&mut r, &caps, &lid, "道具を使って");
    let (rid, text) = perm_ask(&mut r, &lid);
    assert_eq!(proto::perm_parts(&text), ("Bash", "echo hi > x.txt"));
    send(&r, &caps, proto::cmd_cli_perm(&lid, &rid, true));
    assert_eq!(did_word(&mut r, &lid, CliDid::Perm), "ok");
    r.until_msg(10.0, |m| matches!(m, Msg::CliPerm { rid: None, .. }).then_some(()));
    let t = r.until_msg(10.0, |m| if let Msg::Block(b) = m { b.text.starts_with("許された").then(|| b.text.clone()) } else { None });
    assert_eq!(t, "許されたecho hi > x.txt");
    // 答えた後にもう一度同じ問いへ答えても通らない
    send(&r, &caps, proto::cmd_cli_perm(&lid, &rid, true));
    assert_eq!(did_word(&mut r, &lid, CliDid::Perm), "gone");

    // もう一度 → 断る
    say_when_free(&mut r, &caps, &lid, "道具をもう一度");
    let (rid, _) = perm_ask(&mut r, &lid);
    send(&r, &caps, proto::cmd_cli_perm(&lid, &rid, false));
    assert_eq!(did_word(&mut r, &lid, CliDid::Perm), "ok");
    let t = r.until_msg(10.0, |m| if let Msg::Block(b) = m { b.text.starts_with("断られた").then(|| b.text.clone()) } else { None });
    assert_eq!(t, "断られた:電話で断りました。");

    // 長く考えている最中: 書きかけが来る → 止める
    say_when_free(&mut r, &caps, &lid, "長く考えて");
    let draft = r.until_msg(10.0, |m| if let Msg::CliDraft { lid: l, text } = m { (*l == lid && !text.is_empty()).then(|| text.clone()) } else { None });
    assert_eq!(draft, "考えて");
    send(&r, &caps, proto::cmd_cli_stop(&lid));
    assert_eq!(did_word(&mut r, &lid, CliDid::Stop), "ok");
    r.until_msg(10.0, |m| matches!(m, Msg::ConvState { state: ConvState::Idle, .. }).then_some(()));
    send(&r, &caps, proto::cmd_cli_stop(&lid));
    assert_eq!(did_word(&mut r, &lid, CliDid::Stop), "idle", "止める物が無い");
    // 空の送る（灰色の候補）は CLI の会話には無い
    send(&r, &caps, proto::cmd_csay(&lid, "", false));
    assert_eq!(csaid_word(&mut r, &lid), "nohint");

    // このサーバーは cli opts・new2 を知らない＝関所で止まる（知らない命令を送ると切られる）
    if !caps.can_cli_opts() {
        assert!(!r.link.send_gated(&caps, &proto::cmd_cli_opts("ccli").unwrap()));
        assert!(!r.link.send_gated(&caps, &proto::cmd_cli_new2("ccli", &work, None, None, "ask", "x").unwrap()));
    }
    assert!(!r.states().contains(&State::Down), "一度も切れていない: {:?}", r.states());
    r.link.stop();
    drop(peer);
}

/// サーバーが答え終わる（busy でなくなる）まで待って打つ。答えている最中の `busy` は何も打たれない。
fn say_when_free(r: &mut Rig, caps: &proto::Caps, lid: &str, text: &str) {
    for _ in 0..40 {
        send(r, caps, proto::cmd_csay(lid, text, false));
        match csaid_word(r, lid).as_str() {
            "ok" => return,
            "busy" | "running" => std::thread::sleep(Duration::from_millis(250)),
            w => panic!("打てない訳: {w}"),
        }
    }
    panic!("いつまでも打てない: {text}");
}

/// 見ている会話の許可の問い（番と中身）。
fn perm_ask(r: &mut Rig, lid: &str) -> (String, String) {
    r.until_msg(10.0, |m| if let Msg::CliPerm { lid: l, rid: Some(rid), text } = m { (l == lid).then(|| (rid.clone(), text.clone())) } else { None })
}

fn did_word(r: &mut Rig, lid: &str, what: CliDid) -> String {
    r.until_msg(10.0, |m| if let Msg::CliDid { lid: l, what: w, word } = m { (l == lid && *w == what).then(|| word.clone()) } else { None })
}

/// サーバー以上の時だけ（`PC_CLIENT_PEER_ROOT` で以前の `pc-remote` を指す）: 選択肢の表を頼み、選んで始める。
#[test]
fn cli_opts_and_new2_when_the_server_knows_them() {
    let Some(peer) = Peer::spawn("cli") else { return };
    let mut r = Rig::start(cfg(&peer.addr()));
    r.up();
    let caps = caps_of(&mut r);
    if !caps.can_cli_opts() || !caps.can_clinew2() {
        eprintln!("SKIP: この受け口は cli opts・cli new2 を言わない（受け口 1.77 の pc-remote を PC_CLIENT_PEER_ROOT で指すと確かめる）");
        assert!(!caps.can_cli_opts() && !caps.can_clinew2());
        return;
    }
    send(&r, &caps, Ok(proto::cmd_sessions(caps.sessions_level())));
    send(&r, &caps, Ok(proto::cmd_cli_dirs()));
    let work = r.until_msg(10.0, |m| if let Msg::CliDirs(d) = m { d.dirs.first().map(|x| x.path.clone()) } else { None });

    // 表: 起動直後は空（perms だけ）で返り、出来たら同じ接続へ送り直される（偽の CLI が表を作る）
    send(&r, &caps, proto::cmd_cli_opts("ccli"));
    let first = r.until_msg(10.0, |m| if let Msg::CliOpts(o) = m { (o.kind == "ccli").then(|| o.clone()) } else { None });
    assert_eq!(first.perms, ["ask", "auto", "plan"]);
    let o = if first.models.is_empty() {
        r.until_msg(15.0, |m| if let Msg::CliOpts(o) = m { (o.kind == "ccli" && !o.models.is_empty()).then(|| o.clone()) } else { None })
    } else {
        first
    };
    let m = o.models[0].clone();
    assert!(o.def_model.is_some() && o.model(o.def_model.as_deref().unwrap()).is_some(), "既定のモデルは表の中: {o:?}");
    assert!(o.allows(Some(&m.id), m.efforts.first().map(String::as_str), "plan"));
    assert!(!r.log.iter().any(|e| format!("{e:?}").contains('@')), "メールの住所のような字は行に出ない");

    // 表の外の値は badopt（行は切られない）
    send(&r, &caps, proto::cmd_cli_new2("ccli", &work, Some("no-such-model"), None, "ask", "x"));
    let (lid, w) = r.until_msg(10.0, |m| if let Msg::CliNewed { lid, word, .. } = m { Some((lid.clone(), word.clone())) } else { None });
    assert_eq!((lid, w.as_str()), (None, "badopt"));
    assert!(!o.allows(Some("no-such-model"), None, "ask"), "画面の目安も同じ答え");
    assert_eq!(r.link.state(), State::Up);

    // 表の中のモデル・強さ・計画だけで始める
    send(&r, &caps, proto::cmd_cli_new2("ccli", &work, Some(&m.id), m.efforts.first().map(String::as_str), "plan", "はじめまして"));
    let (lid, w) = r.until_msg(10.0, |m| if let Msg::CliNewed { lid, word, .. } = m { Some((lid.clone(), word.clone())) } else { None });
    assert_eq!(w, "ok");
    send(&r, &caps, proto::cmd_watch(lid.as_deref()));
    r.until_msg(10.0, |m| if let Msg::Block(b) = m { (b.kind == proto::BlockKind::Assistant).then_some(()) } else { None });
    r.link.stop();
    drop(peer);
}

/// サーバーの登録の塊（以前の `pcclient_add`）を取り込み、DPAPI で包んだ置き場へ入れて戻す（サーバー以上の時だけ・使い捨ての keys.json）。
#[cfg(windows)]
#[test]
fn servers_registration_blob_imports_into_the_dpapi_store() {
    use pc_core::store::{Dpapi, PcStore, Registration};
    let Some(peer) = Peer::spawn("blob") else { return };
    let blob = peer.next_out(Duration::from_secs(10)).expect("塊が来ない");
    if blob == "NONE" {
        eprintln!("SKIP: この受け口は pcclient_add を持たない（受け口 1.77.1 の pc-remote を PC_CLIENT_PEER_ROOT で指すと確かめる）");
        return;
    }
    let reg = Registration::parse(&blob).expect("受け口が出した塊を読める");
    let want_key = serde_json::from_str::<Value>(&blob).unwrap()["key"].as_str().unwrap().to_string();
    assert_eq!((reg.host.as_str(), reg.dev.as_str(), reg.port), ("pc-alpha", "pc-alpha", 18777));
    assert_eq!(reg.addrs, ["10.0.41.22", "100.64.0.102"]);
    assert_eq!(proto::hex(&reg.pin), "ab".repeat(32));
    assert!(!format!("{reg:?}").contains(&want_key));

    let dir = std::env::temp_dir().join(format!("pc-client-blob-test-{}", std::process::id()));
    let path = dir.join("pcs.json");
    let store = PcStore::open(path.clone(), Box::new(Dpapi));
    store.import(&blob).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let cfg = store.load("pc-alpha").unwrap().link_config();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!text.contains(&want_key), "平文の鍵がファイルにある");
    assert_eq!((cfg.dev.as_str(), proto::hex(&cfg.key), proto::hex(&cfg.pin)), ("pc-alpha", want_key, "ab".repeat(32)), "戻した鍵が受け口の出した鍵と同じ");
}

/// 自分の台のサーバー（127.0.0.1＝USB の道）の登録: 127.0.0.1 の住所を取り込め、その住所で本物のサーバーにつながる。
/// 先頭の 127.0.0.1 が先につながる＝サーバーが知らせた LAN の住所を後ろに足しても、先頭で Up になる。
#[test]
fn loopback_registration_imports_and_connects() {
    use pc_core::store::{KeyWrap, PcStore};
    struct Plain;
    impl KeyWrap for Plain {
        fn wrap(&self, plain: &[u8], _: &[u8]) -> Result<Vec<u8>, String> {
            Ok(plain.to_vec())
        }
        fn unwrap(&self, wrapped: &[u8], _: &[u8]) -> Result<Vec<u8>, String> {
            Ok(wrapped.to_vec())
        }
    }
    let Some(peer) = Peer::spawn("real") else { return };
    let blob = serde_json::json!({
        "v": 1, "kind": "pcclient", "host": "pc-alpha", "label": "開発", "addrs": ["127.0.0.1", "10.0.41.22"], "port": peer.port,
        "pin": proto::hex(&test_pin()), "dev": "x7pro", "key": proto::hex(&key()),
    })
    .to_string();
    let dir = std::env::temp_dir().join(format!("pc-client-loopback-test-{}", std::process::id()));
    let store = PcStore::open(dir.join("pcs.json"), Box::new(Plain));
    let info = store.import(&blob).expect("127.0.0.1 の住所を取り込める");
    assert_eq!(info.addrs, ["127.0.0.1", "10.0.41.22"]);
    let cfg = store.load("pc-alpha").unwrap().link_config();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(cfg.addrs[0], format!("127.0.0.1:{}", peer.port));
    let mut r = Rig::start(cfg);
    r.up();
    r.link.stop();
}

/// 「/」の一覧（サーバー）を本物のサーバーへ頼む: 会話つき＝スキル＋組み込み・印が同じなら中身の代わりに `=`・会話なし（`-`）も・無い会話は一覧なし。
/// caps に slash が出る（打てるサーバー）＝`can_slash`・命令の関所を通る。
#[test]
fn real_servers_slash_list_parses_and_is_unchanged_when_the_sign_matches() {
    let Some(peer) = Peer::spawn("say") else { return };
    let mut r = Rig::start(cfg(&peer.addr()));
    r.up();
    let caps = caps_of(&mut r);
    assert!(caps.can_slash(), "{caps:?}");
    send(&r, &caps, Ok(proto::cmd_sessions(caps.sessions_level())));
    r.until_msg(5.0, |m| matches!(m, Msg::Sessions(s) if s.len() == 2).then_some(()));
    send(&r, &caps, proto::cmd_slash(Some(LID_A), None));
    let (sig, items) = r.until_msg(5.0, |m| match m {
        Msg::Slash { lid: Some(l), sig: Some(s), items: Some(v) } if l == LID_A => Some((s.clone(), v.clone())),
        _ => None,
    });
    let names: Vec<&str> = items.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(names, vec!["commit", "review", "context", "usage"], "この PC のスキル（名前順）→ 組み込み");
    assert_eq!((items[0].head.as_str(), items[0].kind), ("変更をコミットする。", 'u'));
    assert!(items[0].keys.is_empty() && items[1].keys.contains("査読") && items[1].keys.contains("レビュー"), "引き金の言葉は説明の「…」の中");
    assert_eq!(items[2].kind, 'b');
    // 印が同じなら中身の代わりに =
    send(&r, &caps, proto::cmd_slash(Some(LID_A), Some(&sig)));
    r.until_msg(5.0, |m| matches!(m, Msg::Slash { lid: Some(l), sig: Some(s), items: None } if l == LID_A && *s == sig).then_some(()));
    // 会話の無い一覧
    send(&r, &caps, proto::cmd_slash(None, None));
    r.until_msg(5.0, |m| matches!(m, Msg::Slash { lid: None, items: Some(v), .. } if v.len() == 4).then_some(()));
    // 無い会話には一覧が無い
    send(&r, &caps, proto::cmd_slash(Some(LID_NONE), None));
    r.until_msg(5.0, |m| matches!(m, Msg::Slash { lid: Some(l), sig: None, items: Some(v) } if l == LID_NONE && v.is_empty()).then_some(()));
    // 一覧を言わない caps のサーバー（slash の無い real）へは送らない
    let none = proto::Caps(vec!["conv".into(), "convsay".into()]);
    assert!(!r.link.send_gated(&none, &proto::cmd_slash(None, None).unwrap()));
    r.link.stop();
}
