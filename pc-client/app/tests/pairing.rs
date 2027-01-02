//! 「はじめに」と設定の「連携」の裏の仕事（`app::pairing`・`app::enroll` の `Job`）の試験。
//! この PC のサーバーも ssh も偽・登録の置き場は一時フォルダ・鍵の包みは偽（本物のサーバー・`~/.waai` には触らない）。

use app::enroll::{Done, Enroller, Hold, Job, Setup};
use app::model::{Model, Pc, PcLink};
use app::pairing::{self, FirstStart, Pairing, Request, Status};
use app::ui::UiState;
use pc_core::enroll::{Captured, LocalServer, Outcome, Ssh, SshOut, SshStatus};
use pc_core::store::{KeyWrap, PcStore};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const KEY_HEX: &str = "cdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcd";
const PIN_HEX: &str = "ab00ab00ab00ab00ab00ab00ab00ab00ab00ab00ab00ab00ab00ab00ab00ab00";

struct XorWrap;
impl KeyWrap for XorWrap {
    fn wrap(&self, plain: &[u8], _: &[u8]) -> Result<Vec<u8>, String> {
        Ok(plain.iter().map(|b| b ^ 0x5a).collect())
    }
    fn unwrap(&self, w: &[u8], _: &[u8]) -> Result<Vec<u8>, String> {
        Ok(w.iter().map(|b| b ^ 0x5a).collect())
    }
}

fn blob(host: &str) -> String {
    format!(r#"{{"v":1,"kind":"pcclient","host":"{host}","label":"自宅","addrs":["10.0.41.22"],"port":18777,"pin":"{PIN_HEX}","dev":"tact-x","key":"{KEY_HEX}"}}"#)
}

/// 偽のこの PC のサーバー（id `pc-me`）。打たれた命令を控える。
#[derive(Default)]
struct FakeServer {
    missing: AtomicBool,
    qr_code: Mutex<i32>,
    calls: Mutex<Vec<String>>,
    /// `list` に足す行（PC 版の鍵）。
    keys: Mutex<String>,
}

impl FakeServer {
    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

impl LocalServer for FakeServer {
    fn installed(&self) -> bool {
        !self.missing.load(Ordering::SeqCst)
    }
    fn run(&self, args: &[&str]) -> SshOut {
        self.calls.lock().unwrap().push(args.join(" "));
        let (code, text) = match args[0] {
            "label" => (0, "{\"host\": \"pc-me\", \"label\": \"me\"}\n".to_owned()),
            "pcclient-add" => {
                // 本物のサーバーは足した鍵（登録の dev）を一覧に出す
                self.keys.lock().unwrap().push_str("tact-x  serial=-  Wi-Fi=-  Bluetooth=-  [PC]\n");
                (0, format!("{}\n", blob("pc-me")))
            }
            "pair-qr" => (*self.qr_code.lock().unwrap(), String::new()),
            "list" => (0, format!("phone1  serial=abc  Wi-Fi=-  Bluetooth=-\n{}", self.keys.lock().unwrap())),
            _ => (2, String::new()),
        };
        SshOut { status: SshStatus::Exit(code), stdout: Captured::new(text.into_bytes()) }
    }
}

/// どの宛先も Windows のサーバー（id は `id-<宛先>`）。つないだ宛先を控える。
#[derive(Default)]
struct FakeSsh(Mutex<Vec<String>>);

impl Ssh for FakeSsh {
    fn run(&self, target: &str, cmd: &str) -> SshOut {
        self.0.lock().unwrap().push(target.to_owned());
        let id = format!("id-{target}");
        let text = if cmd.ends_with(" label") { format!("{{\"host\": \"{id}\", \"label\": \"x\"}}\n") } else { format!("{}\n", blob(&id)) };
        SshOut { status: SshStatus::Exit(0), stdout: Captured::new(text.into_bytes()) }
    }
}

struct Env {
    dir: PathBuf,
    server: Arc<FakeServer>,
    ssh: Arc<FakeSsh>,
}

impl Env {
    fn new(name: &str) -> Env {
        let dir = std::env::temp_dir().join(format!("tact-pairing-test-{}-{name}", std::process::id()));
        std::fs::create_dir_all(dir.join(".ssh")).unwrap();
        std::fs::write(dir.join(".ssh").join("config"), "Host alpha\nHost bravo\nHost charlie\n").unwrap();
        let _ = std::fs::remove_file(dir.join("pcs.json"));
        Env { dir, server: Arc::default(), ssh: Arc::default() }
    }

    fn store(&self) -> PcStore {
        PcStore::open(self.dir.join("pcs.json"), Box::new(XorWrap))
    }

    fn enroller(&self, hold: Option<Hold>) -> Enroller {
        let p = self.dir.join("pcs.json");
        let setup = Setup {
            ssh: self.ssh.clone(),
            config_path: Some(self.dir.join(".ssh").join("config")),
            hostname: "PC-me".to_owned(),
            local_user: Some("someone".to_owned()),
            open_store: Arc::new(move || Ok(PcStore::open(p.clone(), Box::new(XorWrap)))),
            log_path: Some(self.dir.join("enroll.log")),
            hold,
            real_store: None,
            local: self.server.clone(),
        };
        Enroller::new(setup, Arc::new(|| {}))
    }

    fn pairing(&self) -> Pairing {
        Pairing::new(self.server.clone(), Arc::new(|| true), Arc::new(|| {}))
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn until<T>(what: &str, mut f: impl FnMut() -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(v) = f() {
            return v;
        }
        assert!(Instant::now() < end, "{what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn done(e: &mut Enroller) -> Done {
    until("登録が終わらない", || e.poll())
}

#[test]
fn connect_this_pc_registers_once_without_ssh_and_leaves_no_key_behind() {
    let env = Env::new("thispc");
    let (mut e, mut p, mut ui) = (env.enroller(None), env.pairing(), UiState::new(None));
    p.request(Request::ThisPc, &mut ui, &mut e);
    assert!(ui.pairing.busy_pc);
    let d = done(&mut e);
    assert_eq!(d.job, Job::ThisPc);
    let note = pairing::finish(&d, &mut ui).unwrap();
    assert_eq!((note.0.as_str(), note.1, ui.pairing.busy_pc), ("この PC とつなぎました", true, false));
    assert!(env.store().load("pc-me").is_ok());
    assert!(env.ssh.0.lock().unwrap().is_empty(), "SSH は使わない");
    let log = std::fs::read_to_string(env.dir.join("enroll.log")).unwrap();
    assert!(!log.contains(KEY_HEX) && !note.0.contains(KEY_HEX), "{log}");
    // 2 回目は鍵を作らない
    p.request(Request::ThisPc, &mut ui, &mut e);
    let d = done(&mut e);
    assert_eq!(pairing::finish(&d, &mut ui).unwrap().0, "この PC はつないであります");
    assert_eq!(env.server.calls().iter().filter(|c| c.starts_with("pcclient-add")).count(), 1);
}

#[test]
fn connect_other_pcs_contacts_only_the_picked_ones_and_only_after_the_press() {
    let env = Env::new("others");
    let (mut e, mut p, mut ui) = (env.enroller(None), env.pairing(), UiState::new(None));
    p.request(Request::Hosts, &mut ui, &mut e);
    let hosts: Vec<(&str, bool)> = ui.pairing.hosts.as_ref().unwrap().iter().map(|(h, on)| (h.as_str(), *on)).collect();
    assert_eq!(hosts, [("alpha", false), ("bravo", false), ("charlie", false)], "一覧を出すだけ（どれも選ばれていない）");
    assert!(env.ssh.0.lock().unwrap().is_empty(), "一覧を出しただけではつながない");
    p.request(Request::Connect(vec!["bravo".to_owned()]), &mut ui, &mut e);
    let d = done(&mut e);
    assert!(d.manual && pairing::finish(&d, &mut ui).is_none(), "帯は今までの自動登録の字");
    assert_eq!(d.result.unwrap().enrolled_hosts(), ["id-bravo"]);
    let mut targets = env.ssh.0.lock().unwrap().clone();
    targets.dedup();
    assert_eq!(targets, ["bravo"], "選んだ PC だけ（localhost も試さない）");
}

#[test]
fn the_phone_button_asks_the_server_for_the_qr_only_when_pressed_and_says_why_it_cannot() {
    let env = Env::new("phone");
    let (mut e, mut p, mut ui) = (env.enroller(None), env.pairing(), UiState::new(None));
    // 欄が見えているだけでは QR を頼まない（様子は読むだけ）
    until("様子", || {
        p.drive(&mut ui, &mut e, true, Instant::now());
        ui.pairing.status
    });
    assert_eq!(ui.pairing.status, Some(Status { server: true, phone: true, tailscale: true }));
    assert!(!env.server.calls().iter().any(|c| c == "pair-qr" || c.starts_with("pcclient-add")), "{:?}", env.server.calls());
    for (code, ok, part) in [(0, true, "表示しました"), (1, false, "動いていません"), (2, false, "古い")] {
        *env.server.qr_code.lock().unwrap() = code;
        p.request(Request::Phone, &mut ui, &mut e);
        let note = until("QR", || {
            p.drive(&mut ui, &mut e, false, Instant::now());
            ui.pairing.phone_note.clone()
        });
        assert!(note.1 == ok && note.0.contains(part), "{note:?}");
        assert!(!ui.pairing.busy_phone);
    }
    env.server.missing.store(true, Ordering::SeqCst);
    p.request(Request::Phone, &mut ui, &mut e);
    let note = until("QR", || {
        p.drive(&mut ui, &mut e, false, Instant::now());
        ui.pairing.phone_note.clone()
    });
    assert_eq!(note, ("Wa-Ai のサーバーが入っていません".to_owned(), false));
}

/// この PC の登録を `dev` の名前で置く（前の版からの引っ越し・`--import` は、今の版の付け方と違う名前になる）。
fn register_as(env: &Env, dev: &str) {
    env.store().import(&blob("pc-me").replace("\"dev\":\"tact-x\"", &format!("\"dev\":\"{dev}\""))).unwrap();
    assert_eq!(env.store().list().unwrap()[0].dev, dev);
}

#[test]
fn a_revoked_key_of_this_pc_brings_the_connect_button_back() {
    let mut model = Model::default();
    model.pcs.push(Pc { id: "pc-me".into(), name: "me".into(), link: PcLink::Connected });
    let flavor_name = pc_core::enroll::key_name_with(app::consts::CURRENT.key_prefix, "PC-me");
    // 版の付け方の名前・引っ越しの名前・--import で付けた名前
    for (i, dev) in [flavor_name.as_str(), "tact-old-pc", "mypc-import"].into_iter().enumerate() {
        for (listed, gone) in [(false, true), (true, false)] {
            let env = Env::new(&format!("revoked-{i}-{listed}"));
            register_as(&env, dev);
            if listed {
                *env.server.keys.lock().unwrap() = format!("{dev}  serial=-  Wi-Fi=-  Bluetooth=-  [PC]\n");
            }
            let (mut e, mut p, mut ui) = (env.enroller(None), env.pairing(), UiState::new(None));
            ui.pairing.own_id = Some("pc-me".into());
            until("様子", || {
                p.drive(&mut ui, &mut e, true, Instant::now());
                ui.pairing.status
            });
            assert_eq!(ui.pairing.key_gone, gone, "{dev} listed={listed}");
            assert_eq!(ui.pairing.this_pc(&model), !gone, "{dev} listed={listed}");
        }
    }
}

#[test]
fn an_answer_that_it_is_already_connected_clears_the_revoked_mark() {
    let env = Env::new("already");
    register_as(&env, "tact-old-pc");
    *env.server.keys.lock().unwrap() = "tact-old-pc  serial=-  Wi-Fi=-  Bluetooth=-  [PC]\n".to_owned();
    let (mut e, mut p, mut ui) = (env.enroller(None), env.pairing(), UiState::new(None));
    ui.pairing.key_gone = true;
    p.request(Request::ThisPc, &mut ui, &mut e);
    let d = done(&mut e);
    assert_eq!(pairing::finish(&d, &mut ui).unwrap().0, "この PC はつないであります");
    assert!(!ui.pairing.key_gone);
    assert!(!env.server.calls().iter().any(|c| c.starts_with("pcclient-add")), "{:?}", env.server.calls());
}

#[test]
fn a_trial_start_never_touches_the_real_server_or_other_pcs() {
    let env = Env::new("held");
    let (mut e, mut p, mut ui) = (env.enroller(Some(Hold::Relocated)), env.pairing(), UiState::new(None));
    for r in [Request::ThisPc, Request::Phone, Request::Connect(vec!["bravo".to_owned()])] {
        p.request(r, &mut ui, &mut e);
    }
    assert!(!e.busy() && env.server.calls().is_empty() && env.ssh.0.lock().unwrap().is_empty());
    assert!(ui.pairing.pc_note.as_ref().is_some_and(|n| !n.1) && ui.pairing.phone_note.as_ref().is_some_and(|n| !n.1));
}

#[test]
fn done_marks_follow_the_registered_pcs_and_the_public_build_starts_without_sample_chats() {
    let mut model = Model::default();
    let view = pairing::View { own_id: Some("pc-me".to_owned()), ..Default::default() };
    assert!(!view.this_pc(&model) && !view.other_pcs(&model));
    model.pcs.push(Pc { id: "pc-me".into(), name: "me".into(), link: PcLink::Connected });
    assert!(view.this_pc(&model) && !view.other_pcs(&model));
    model.pcs.push(Pc { id: "other".into(), name: "o".into(), link: PcLink::Connected });
    assert!(view.other_pcs(&model));
    assert!(matches!(pairing::first_start(true), FirstStart::Welcome));
    assert!(matches!(pairing::first_start(false), FirstStart::Sample));
    let report = |o| Ok(pc_core::enroll::Report { entries: vec![pc_core::enroll::Entry { target: "localhost".into(), outcome: o, is_self: true }] });
    assert!(pairing::this_pc_note(&report(Outcome::NoReceiver)).0.contains("古い"));
    assert_eq!(pairing::this_pc_note(&report(Outcome::Failed("x".into()))), ("つなげませんでした（x）".to_owned(), false));
}
