//! 自分の台の自動登録（`app::enroll`）の試験。ssh は偽（本物の ssh を起こさない）・登録の置き場は一時フォルダ・鍵の包みは偽。
//! 見つけ方の細かい形は core の `enroll` の試験。ここは「裏で1回動く・結果が渡る・設定で切れる・記録に鍵が出ない・bridge が新しい台をつなぐ」。

use app::bridge::{Bridge, notify::Recorder};
use app::enroll::{Enroller, Setup};
use app::model::Model;
use app::ui::UiState;
use pc_core::enroll::{Captured, Outcome, Ssh, SshOut, SshStatus, WIN_CMD};
use pc_core::store::{KeyWrap, PcStore};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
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

fn blob(host: &str, label: &str) -> String {
    format!(r#"{{"v":1,"kind":"pcclient","host":"{host}","label":"{label}","addrs":["10.0.41.22"],"port":18777,"pin":"{PIN_HEX}","dev":"tact-pc-charlie","key":"{KEY_HEX}"}}"#)
}

/// 台は1つ（宛先 `charlie`・サーバーの id `pc-charlie`）。それ以外は ssh が通らない。
struct OneMachine {
    adds: AtomicUsize,
    seen_keys: Mutex<Vec<String>>,
}

impl Ssh for OneMachine {
    fn run(&self, target: &str, cmd: &str) -> SshOut {
        let out = |code: i32, t: String| SshOut { status: SshStatus::Exit(code), stdout: Captured::new(t.into_bytes()) };
        if target != "charlie" || !cmd.starts_with(WIN_CMD) {
            return out(255, String::new());
        }
        if cmd.ends_with(" label") {
            return out(0, "{\"host\": \"pc-charlie\", \"label\": \"x\"}\n".to_owned());
        }
        self.adds.fetch_add(1, Ordering::SeqCst);
        self.seen_keys.lock().unwrap().push(cmd.rsplit(' ').next().unwrap_or("").to_owned());
        out(0, format!("{}\n", blob("pc-charlie", "自宅")))
    }
}

struct Env {
    dir: PathBuf,
    ssh: Arc<OneMachine>,
}

impl Env {
    fn new(name: &str) -> Env {
        let dir = std::env::temp_dir().join(format!("tact-enroll-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".ssh")).unwrap();
        std::fs::write(dir.join(".ssh").join("config"), "Host *\n  ServerAliveInterval 30\nHost charlie alias-of-charlie\n  HostName 10.0.41.22\nHost phone\n  Port 8022\n").unwrap();
        Env { dir, ssh: Arc::new(OneMachine { adds: AtomicUsize::new(0), seen_keys: Mutex::new(Vec::new()) }) }
    }

    fn store_path(&self) -> PathBuf {
        self.dir.join("pcs.json")
    }

    fn store(&self) -> PcStore {
        PcStore::open(self.store_path(), Box::new(XorWrap))
    }

    fn setup(&self) -> Setup {
        let p = self.store_path();
        Setup {
            ssh: self.ssh.clone(),
            config_path: Some(self.dir.join(".ssh").join("config")),
            hostname: "Pc-charlie".to_owned(),
            local_user: Some("someone".to_owned()),
            open_store: Arc::new(move || Ok(PcStore::open(p.clone(), Box::new(XorWrap)))),
            log_path: Some(self.dir.join("enroll.log")),
            hold: None,
            real_store: None,
            local: Arc::new(pc_core::enroll::SystemLocal::new(None, Duration::from_secs(1))),
        }
    }

    fn enroller(&self) -> Enroller {
        Enroller::new(self.setup(), Arc::new(|| {}))
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn wait_done(e: &mut Enroller) -> app::enroll::Done {
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(d) = e.poll() {
            return d;
        }
        assert!(Instant::now() < end, "探しが終わらない");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn starts_in_the_background_enrolls_once_and_leaves_no_key_in_the_log() {
    let env = Env::new("once");
    let mut e = env.enroller();
    assert!(!e.busy() && e.poll().is_none());
    assert!(e.start(Vec::new(), false));
    assert!(!e.start(Vec::new(), true), "探している最中に重ねて始めない");
    let done = wait_done(&mut e);
    assert!(!done.manual && !e.busy());
    let report = done.result.unwrap();
    // 候補は ssh の設定の Host（* は除く）・別名は1台として1回だけ・鍵の名前はこの台の名前から
    assert_eq!(report.enrolled_hosts(), vec!["pc-charlie".to_owned()]);
    assert_eq!(env.ssh.adds.load(Ordering::SeqCst), 1);
    assert_eq!(env.ssh.seen_keys.lock().unwrap().clone(), vec![format!("{}-pc-charlie", app::consts::CURRENT.key_prefix)]);
    assert_eq!(report.banner(false).unwrap(), ("自宅 を登録しました".to_owned(), true));
    assert!(env.store().load("pc-charlie").is_ok());
    // 記録: 結果の行だけ・鍵も証明書の値もファイルに無い
    let log = std::fs::read_to_string(env.dir.join("enroll.log")).unwrap();
    assert!(log.contains("charlie") && log.contains("pc-charlie") && !log.contains(KEY_HEX) && !log.contains(PIN_HEX), "{log}");
    assert!(!std::fs::read_to_string(env.store_path()).unwrap().contains(KEY_HEX), "鍵は平文で書かない");

    // 次の起動（もう1回）は何も作らない
    assert!(e.start(Vec::new(), false));
    let done = wait_done(&mut e);
    let report = done.result.unwrap();
    assert!(report.enrolled_hosts().is_empty());
    assert_eq!(env.ssh.adds.load(Ordering::SeqCst), 1, "鍵を作り直さない");
    assert!(report.banner(false).is_none());
    assert!(report.entries.iter().any(|x| matches!(x.outcome, Outcome::Already { .. })));
}

#[test]
fn a_deleted_machine_comes_back_only_with_the_button() {
    let env = Env::new("declined");
    let mut e = env.enroller();
    assert!(e.start(vec!["pc-charlie".to_owned()], false));
    let r = wait_done(&mut e).result.unwrap();
    assert!(r.enrolled_hosts().is_empty() && r.entries.iter().any(|x| matches!(x.outcome, Outcome::Declined { .. })));
    assert!(env.store().list().unwrap().is_empty());
    assert!(e.start(vec!["pc-charlie".to_owned()], true));
    let done = wait_done(&mut e);
    assert!(done.manual);
    assert_eq!(done.result.unwrap().enrolled_hosts(), vec!["pc-charlie".to_owned()]);
}

#[test]
fn an_unreadable_store_is_reported_as_a_reason_and_nothing_is_tried() {
    let env = Env::new("badstore");
    std::fs::write(env.store_path(), "これは JSON ではない").unwrap();
    let mut e = env.enroller();
    assert!(e.start(Vec::new(), true));
    let done = wait_done(&mut e);
    assert!(done.result.is_err());
    assert_eq!(env.ssh.adds.load(Ordering::SeqCst), 0);
}

#[test]
fn a_panicking_worker_ends_the_search_with_a_reason() {
    let env = Env::new("panic");
    let mut setup = env.setup();
    setup.open_store = Arc::new(|| panic!("試験の故意の落ち"));
    let mut e = Enroller::new(setup, Arc::new(|| {}));
    assert!(e.start(Vec::new(), true));
    let done = wait_done(&mut e);
    assert!(done.result.is_err() && !e.busy());
}

#[test]
fn dry_run_makes_no_key_and_writes_nothing() {
    let env = Env::new("dry");
    let r = env.setup().run_once(Vec::new(), true, true).unwrap();
    assert!(r.entries.iter().any(|x| matches!(&x.outcome, Outcome::WouldEnroll { host } if host == "pc-charlie")));
    assert_eq!(env.ssh.adds.load(Ordering::SeqCst), 0);
    assert!(!Path::new(&env.store_path()).exists());
}

/// 登録が増えたら bridge が新しい台をつなぐ（既にある台は触らない・置き場が無ければ何も足さない）。
#[test]
fn bridge_adopts_registrations_added_after_it_started() {
    let env = Env::new("adopt");
    let toasts = Arc::new(Recorder(Mutex::new(vec![])));
    let mut b = Bridge::new(vec![], Arc::new(|| {}), toasts);
    assert!(b.adopt_registrations().is_err(), "置き場が無い");
    b.set_store(env.store());
    assert_eq!(b.adopt_registrations().unwrap(), Vec::<String>::new());

    env.store().import(&blob("pc-charlie", "自宅")).unwrap();
    assert_eq!(b.adopt_registrations().unwrap(), vec!["自宅".to_owned()]);
    assert!(b.state("pc-charlie").is_some());
    assert_eq!(b.adopt_registrations().unwrap(), Vec::<String>::new(), "2回目は足さない");
    // 鍵を作り直した台は、外してから入れ直す（新しい鍵でつなぐ）
    b.drop_for_renewal(&["pc-charlie".to_owned(), "pc-nobody".to_owned()], &mut UiState::new(None));
    assert!(b.state("pc-charlie").is_none());
    assert_eq!(b.adopt_registrations().unwrap(), vec!["自宅".to_owned()]);

    let (mut model, mut ui) = (Model::default(), UiState::new(None));
    b.pump(&mut model, &mut ui, 1_796_871_600_000, false);
    assert_eq!(model.pcs.len(), 1, "一覧に出る");
    b.say(&mut ui, "自宅 を登録しました".to_owned(), true);
    assert_eq!(ui.notice.as_deref(), Some("自宅 を登録しました"));
    // ウィンドウを隠している間に足した台は、監視の接続で始める
    b.set_hidden(true);
    env.store().import(&blob("pc-bravo", "加工")).unwrap();
    assert_eq!(b.adopt_registrations().unwrap(), vec!["加工".to_owned()]);
    assert_eq!(b.link_counts("pc-bravo"), Some((0, 1)));
}
