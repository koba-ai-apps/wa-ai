//! 自分の台の自動登録（段 W3）の、画面の外の担当。見つけ方・登録の中身は core の `enroll`（`pcclient-add` の出力を `PcStore::import` へ直に渡す）。
//! ここは **いつ・どこで動かすか** だけ:
//! - `Enroller`: 裏のスレッドで1回動かし（画面を止めない）、終わったら `poll` で結果を渡す。同時に1つだけ。
//! - `Setup`: 動かす材料（ssh・ssh の設定の道・この台の名前・登録の置き場・記録の道）。本番は `Setup::system()`・試験は差し替える（本物の ssh を起こさない）。
//! - `tact.exe --enroll-dry`: 試しの形（鍵を作らず・書かず）で1回見つけて、候補の台と結果を標準出力へ（本物の確かめ用）。
//! 台の名前・住所・利用者名は中に書かない（ssh の設定・hostname・環境から得る）。鍵は画面にも記録にも出さない（結果の行は台の名前・id・短い名前だけ）。

use pc_core::enroll::{self, LocalServer, Plan, Report, Ssh, SystemLocal, SystemSsh};
use pc_core::i18n::{t as tr, tf};
use crate::consts::{self, DirEnv, Os};
use pc_core::store::{PcStore, StoreError};
use std::collections::HashSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

/// 1回の ssh の上限（鍵を作らせる時の住所の調べを含む）。
const SSH_TIMEOUT: Duration = Duration::from_secs(30);

/// 動かす材料。
pub struct Setup {
    pub ssh: Arc<dyn Ssh>,
    /// この利用者の ssh の設定（`~/.ssh/config`）。無ければ候補は空（localhost だけ試す）。
    pub config_path: Option<PathBuf>,
    /// この台の名前（サーバーの id・鍵の名前の元）。
    pub hostname: String,
    /// この台へ localhost で入る時の利用者名。
    pub local_user: Option<String>,
    /// 登録の置き場を開く（本番は `<置き場>\pcs.json`・DPAPI）。
    pub open_store: Arc<dyn Fn() -> Result<PcStore, StoreError> + Send + Sync>,
    /// 前の1回の記録（結果の行・鍵は含まない）。無ければ書かない。
    pub log_path: Option<PathBuf>,
    /// 自動登録を止める訳（試しの起動）。あれば鍵を作らない。
    pub hold: Option<Hold>,
    /// 本物の登録の置き場（この起動の置き場と違う時だけ・試しの置き場から起こした時）。そこにある台は登録済みとして扱う。
    pub real_store: Option<Arc<dyn Fn() -> Result<PcStore, StoreError> + Send + Sync>>,
    /// この PC のサーバー（「この PC とつなぐ」・スマホの連携）。
    pub local: Arc<dyn LocalServer>,
}

/// 何を登録するか。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Job {
    /// 自分の PC を探す（起動の時の自動・設定の「PC を探す」）。
    Search,
    /// この PC（SSH を使わない）。
    ThisPc,
    /// 一覧で選んだ PC（ssh の設定の Host の名前）だけ。
    Selected(Vec<String>),
}

/// 自動登録を止める訳（以前の事故＝試しの置き場で起こした Wa-Ai が、この台のサーバーの本物の連携キーを入れ替えた）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hold {
    /// 環境変数 `TACT_NO_ENROLL=1` か起動の引数 `--no-enroll`。
    Flag,
    /// 設定の保存先（APPDATA）かホーム（USERPROFILE）が、この利用者の本物の場所と違う（試しの置き場）。
    Relocated,
}

impl Hold {
    /// 画面に出す訳（帯・「PC を探す」を押した時）。
    pub fn text(self) -> &'static str {
        match self {
            Hold::Flag => tr("enroll.held_flag"),
            Hold::Relocated => tr("enroll.held_relocated"),
        }
    }
}

/// 止めるかを決める材料（環境から集めた値・試験で差し替える）。
#[derive(Debug, Default, Clone)]
pub struct HoldInput {
    /// 環境変数 `TACT_NO_ENROLL` の値。
    pub no_enroll_var: Option<String>,
    /// 起動の引数に `--no-enroll` があるか。
    pub no_enroll_arg: bool,
    /// 環境変数の APPDATA・USERPROFILE と、OS が持つ本物の場所（Known Folder・環境変数の差し替えに従わない）。
    pub appdata: Option<OsString>,
    pub real_appdata: Option<PathBuf>,
    pub userprofile: Option<OsString>,
    pub real_profile: Option<PathBuf>,
}

impl HoldInput {
    /// 今の環境。
    pub fn system() -> HoldInput {
        let get = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty());
        HoldInput {
            no_enroll_var: std::env::var("TACT_NO_ENROLL").ok(),
            no_enroll_arg: std::env::args().skip(1).any(|a| a == "--no-enroll"),
            appdata: get("APPDATA"),
            real_appdata: known_dir(KnownDir::Roaming),
            userprofile: get("USERPROFILE"),
            real_profile: known_dir(KnownDir::Profile),
        }
    }
}

fn same_place(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| p.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase();
    norm(a) == norm(b)
}

/// 自動登録を止めるか。`TACT_NO_ENROLL`（空・0・false・no 以外）か `--no-enroll`＝止める。APPDATA・USERPROFILE が本物の場所と違う（試しの置き場）＝止める。本物の場所が分からない時は環境を信じる（止めない）。
pub fn hold_for(i: &HoldInput) -> Option<Hold> {
    let on = i.no_enroll_var.as_deref().map(str::trim).is_some_and(|v| !v.is_empty() && !matches!(v.to_ascii_lowercase().as_str(), "0" | "false" | "no" | "off"));
    if on || i.no_enroll_arg {
        return Some(Hold::Flag);
    }
    let moved = |env: &Option<OsString>, real: &Option<PathBuf>| matches!((env, real), (Some(e), Some(r)) if !same_place(Path::new(e), r));
    if moved(&i.appdata, &i.real_appdata) || moved(&i.userprofile, &i.real_profile) {
        return Some(Hold::Relocated);
    }
    None
}

/// 本物の置き場（Known Folder から決めた保存先）。この起動の置き場と違う時だけ Some。
pub fn real_data_dir_if_moved(i: &HoldInput) -> Option<PathBuf> {
    let own = consts::data_dir()?;
    let env = DirEnv { appdata: i.real_appdata.clone().map(Into::into), userprofile: i.real_profile.clone().map(Into::into), ..DirEnv::system() };
    let real = consts::data_dir_for(&consts::CURRENT, Os::current(), &env)?;
    (!same_place(&own, &real)).then_some(real)
}

#[derive(Clone, Copy)]
enum KnownDir {
    Roaming,
    Profile,
    ProgramFiles,
}

/// Windows の Known Folder（`SHGetKnownFolderPath`・環境変数の差し替えに従わない本物の場所）。取れなければ None。
#[cfg(windows)]
fn known_dir(which: KnownDir) -> Option<PathBuf> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{FOLDERID_Profile, FOLDERID_ProgramFiles, FOLDERID_RoamingAppData, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
    let id = match which {
        KnownDir::Roaming => &FOLDERID_RoamingAppData,
        KnownDir::Profile => &FOLDERID_Profile,
        KnownDir::ProgramFiles => &FOLDERID_ProgramFiles,
    };
    // SAFETY: 戻りの文字列は OS が確保する物＝読んだ後に CoTaskMemFree で返す。
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.filter(|s| !s.is_empty()).map(PathBuf::from)
    }
}

#[cfg(not(windows))]
fn known_dir(_which: KnownDir) -> Option<PathBuf> {
    None
}

impl Setup {
    /// 本番の材料（OS の ssh・利用者のホーム・COMPUTERNAME・環境の利用者名）。
    pub fn system() -> Setup {
        let hold_in = HoldInput::system();
        let real_store = real_data_dir_if_moved(&hold_in).map(|dir| Arc::new(move || Ok(PcStore::open_default_in(&dir))) as Arc<dyn Fn() -> Result<PcStore, StoreError> + Send + Sync>);
        let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).filter(|v| !v.is_empty()).map(PathBuf::from);
        let nonempty = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());
        Setup {
            ssh: Arc::new(SystemSsh::new(SystemSsh::find_ssh(), SSH_TIMEOUT)),
            config_path: home.map(|h| h.join(".ssh").join("config")),
            hostname: nonempty("COMPUTERNAME").or_else(|| nonempty("HOSTNAME")).unwrap_or_default(),
            local_user: nonempty("USERNAME").or_else(|| nonempty("USER")),
            open_store: Arc::new(crate::consts::open_pc_store),
            log_path: crate::settings_store::default_path().map(|p| p.with_file_name("enroll.log")),
            hold: hold_for(&hold_in),
            real_store,
            local: Arc::new(SystemLocal::new(known_dir(KnownDir::ProgramFiles), SSH_TIMEOUT)),
        }
    }

    /// この組みがサーバーに作る連携キーの名前。
    fn key_name(&self) -> String {
        enroll::key_name_with(consts::CURRENT.key_prefix, &self.hostname)
    }

    /// 別の置き場（本物）に登録がある台は、この置き場に無くても登録済みとして扱う（読めなければ鍵を作らない）。
    fn also_known(&self) -> Result<HashSet<String>, String> {
        Ok(match &self.real_store {
            Some(open) => open().and_then(|s| s.list()).map_err(|e| tf("reg.read_fail", &[("why", &e.to_string())]))?.into_iter().map(|i| i.host).collect(),
            None => HashSet::new(),
        })
    }

    /// ssh の設定の Host の名前（読むだけ・どこにもつながない）。
    pub fn candidates(&self) -> Vec<String> {
        let text = self.config_path.as_ref().and_then(|p| std::fs::read(p).ok()).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
        enroll::parse_ssh_hosts(&text)
    }

    /// 見つけ方の入力を作る（ssh の設定を読む・読めなければ候補は空）。
    fn plan(&self, declined: Vec<String>, manual: bool, dry: bool) -> Result<Plan, String> {
        let also_known = self.also_known()?;
        Ok(Plan {
            candidates: self.candidates(),
            local: self.local_user.as_deref().map(|u| format!("{u}@127.0.0.1")),
            own_id: enroll::host_id_of(&self.hostname),
            key_name: self.key_name(),
            declined: declined.into_iter().collect::<HashSet<_>>(),
            include_declined: manual,
            dry,
            also_known,
        })
    }

    /// 1回動かす（登録の置き場が読めなければ訳）。
    pub fn run_once(&self, declined: Vec<String>, manual: bool, dry: bool) -> Result<Report, String> {
        if let (Some(h), false) = (self.hold, dry) {
            return Err(h.text().to_owned()); // 試しの起動: 鍵を作らない（呼ぶ側も先に止めている）
        }
        let store = (self.open_store)().map_err(|e| e.to_string())?;
        enroll::run(self.ssh.as_ref(), &store, &self.plan(declined, manual, dry)?).map_err(|e| tf("reg.read_fail", &[("why", &e.to_string())]))
    }

    /// 頼まれた物を1回動かす。
    fn run_job(&self, job: &Job, declined: Vec<String>, manual: bool) -> Result<Report, String> {
        if let Job::Search = job {
            return self.run_once(declined, manual, false);
        }
        if let Some(h) = self.hold {
            return Err(h.text().to_owned());
        }
        let store = (self.open_store)().map_err(|e| e.to_string())?;
        let read_fail = |e: StoreError| tf("reg.read_fail", &[("why", &e.to_string())]);
        match job {
            Job::Selected(hosts) => {
                // 選んだ PC だけ（自分の台を localhost で試すこともしない）・消した台も入れ直す
                let mut plan = self.plan(declined, true, false)?;
                plan.candidates.retain(|c| hosts.contains(c));
                plan.local = None;
                enroll::run(self.ssh.as_ref(), &store, &plan).map_err(read_fail)
            }
            _ => enroll::enroll_local(self.local.as_ref(), &store, &self.key_name(), &self.also_known()?).map_err(read_fail),
        }
    }

    /// 前の1回の記録を書く（結果の行だけ・失敗しても何もしない）。
    fn write_log(&self, result: &Result<Report, String>) {
        let Some(p) = &self.log_path else { return };
        let body = match result {
            Ok(r) => r.lines().join("\n"),
            Err(why) => why.clone(),
        };
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(p, format!("{body}\n"));
    }
}

/// 1回の結果。
#[derive(Debug)]
pub struct Done {
    /// ボタンで探した（false＝起動の時の自動）。
    pub manual: bool,
    pub job: Job,
    pub result: Result<Report, String>,
}

/// 裏で1回動かす担当（同時に1つだけ）。
pub struct Enroller {
    setup: Arc<Setup>,
    wake: Arc<dyn Fn() + Send + Sync>,
    rx: Option<(bool, Job, Receiver<Result<Report, String>>)>,
}

impl Enroller {
    pub fn new(setup: Setup, wake: Arc<dyn Fn() + Send + Sync>) -> Enroller {
        Enroller { setup: Arc::new(setup), wake, rx: None }
    }

    /// 自動登録を止めている訳（試しの起動）。あれば `start` は何もしない。
    pub fn hold(&self) -> Option<Hold> {
        self.setup.hold
    }

    /// 探している最中か。
    pub fn busy(&self) -> bool {
        self.rx.is_some()
    }

    /// 裏で1回探す（探している最中なら何もせず false）。`declined` は消した台の id（ボタンの時は入れ直す）。
    pub fn start(&mut self, declined: Vec<String>, manual: bool) -> bool {
        self.start_job(Job::Search, declined, manual)
    }

    /// 裏で1回、`job` を動かす（`start` と同じ決まり）。
    pub fn start_job(&mut self, job: Job, declined: Vec<String>, manual: bool) -> bool {
        if self.rx.is_some() || self.setup.hold.is_some() {
            return false;
        }
        let (tx, rx) = channel();
        let (setup, wake, work) = (self.setup.clone(), self.wake.clone(), job.clone());
        let spawned = std::thread::Builder::new().name("tact-enroll".into()).spawn(move || {
            let result = setup.run_job(&work, declined, manual);
            setup.write_log(&result);
            let _ = tx.send(result);
            wake();
        });
        if spawned.is_err() {
            return false;
        }
        self.rx = Some((manual, job, rx));
        true
    }

    /// 動かす材料（候補の一覧・この PC のサーバー）。
    pub fn setup(&self) -> &Setup {
        &self.setup
    }

    /// 終わっていれば結果を渡す（毎フレーム呼んでよい）。スレッドが途中で落ちた時も、終わった事にして訳を返す。
    pub fn poll(&mut self) -> Option<Done> {
        let (_, _, rx) = self.rx.as_ref()?;
        let result = match rx.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err(tr("enroll.search_stopped").to_owned()),
        };
        let (manual, job, _) = self.rx.take()?;
        Some(Done { manual, job, result })
    }
}

/// `tact.exe --enroll-dry`: 試しの形で1回見つけて、候補の台と結果を出す（鍵を作らず・pcs.json を書かない）。終わりの番号。
pub fn dry_run_cli() -> i32 {
    crate::bridge::import::attach_parent_console();
    let setup = Setup::system();
    let plan = match setup.plan(Vec::new(), true, true) {
        Ok(p) => p,
        Err(why) => {
            eprintln!("{why}");
            return 1;
        }
    };
    println!("自分の PC: {}（サーバーの id {}）・連携キーの名前 {}", if setup.hostname.is_empty() { "?" } else { &setup.hostname }, plan.own_id.as_deref().unwrap_or("?"), plan.key_name);
    println!("候補（ssh の設定の Host）: {}", if plan.candidates.is_empty() { "なし".to_owned() } else { plan.candidates.join(" ") });
    match setup.run_once(Vec::new(), true, true) {
        Ok(r) => {
            for l in r.lines() {
                println!("{l}");
            }
            0
        }
        Err(why) => {
            eprintln!("{why}");
            1
        }
    }
}

#[cfg(test)]
mod hold_tests {
    use super::*;

    fn real() -> HoldInput {
        HoldInput { appdata: Some("C:\\Users\\a\\AppData\\Roaming".into()), real_appdata: Some("c:/users/a/appdata/roaming/".into()), userprofile: Some("C:\\Users\\a".into()), real_profile: Some("C:\\Users\\a".into()), ..Default::default() }
    }

    #[test]
    fn the_real_places_do_not_hold_and_case_and_slashes_do_not_matter() {
        assert_eq!(hold_for(&real()), None);
        assert_eq!(hold_for(&HoldInput::default()), None, "本物の場所が分からない時は環境を信じる");
    }

    #[test]
    fn the_flag_the_variable_and_a_moved_place_each_hold() {
        let mut i = real();
        i.no_enroll_var = Some("1".into());
        assert_eq!(hold_for(&i), Some(Hold::Flag));
        i.no_enroll_var = Some("0".into());
        assert_eq!(hold_for(&i), None, "0・空・false は止めない");
        i.no_enroll_var = Some(String::new());
        assert_eq!(hold_for(&i), None);
        i.no_enroll_arg = true;
        assert_eq!(hold_for(&i), Some(Hold::Flag));
        let mut i = real();
        i.appdata = Some("C:\\Temp\\trial\\AppData".into());
        assert_eq!(hold_for(&i), Some(Hold::Relocated));
        let mut i = real();
        i.userprofile = Some("C:\\Temp\\trial".into());
        assert_eq!(hold_for(&i), Some(Hold::Relocated));
    }

    #[test]
    fn a_hold_never_starts_a_search_and_never_makes_a_key() {
        let setup = Setup { ssh: Arc::new(SystemSsh::new(PathBuf::from("ssh"), SSH_TIMEOUT)), config_path: None, hostname: "X".into(), local_user: None, open_store: Arc::new(|| Err(StoreError::NoAppData)), log_path: None, hold: Some(Hold::Relocated), real_store: None, local: Arc::new(SystemLocal::new(None, SSH_TIMEOUT)) };
        assert!(setup.run_once(Vec::new(), false, false).unwrap_err().contains("自動登録"));
        let mut e = Enroller::new(setup, Arc::new(|| {}));
        assert!(!e.start(Vec::new(), true));
        assert!(!e.busy());
    }
}
