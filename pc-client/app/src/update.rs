//! PC 版の更新（約束の 14・15）の、画面との間。裏のスレッドで配布サーバーを見て（起動の少し後と 6 時間ごと）、新しい版を取って確かめたら画面へ知らせる。
//! 入れるのは、画面で押された時か、設定 `auto_update` が入の台の起動の時（聞かずに）。入れ替えたらウィンドウを閉じて開き直す（`main.rs`）。
//! パッケージ名と署名の公開の鍵は組む時に build.rs が埋める（両方の組み・設定からは替えられない）。配布サーバーは、自分用のビルドは組む時に焼いた物・
//! 公開のビルドはサーバーの入れ先の `site.json`（Windows だけ）の `update_hosts` を実行時に読む（無い・形が違う＝更新しない）。取る・確かめる・入れ替えるは `pc_core::update`。

use pc_core::proto;
use pc_core::update as up;
use std::ffi::OsString;
use std::io::{Read, Write};
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

include!(concat!(env!("OUT_DIR"), "/update_dist.rs"));

/// `tact.exe --version` の行の頭（publish.sh が exe の中にこの字があるのを見てから起こす）。
pub const VERSION_MARK: &str = "tact-pc-version:";
/// 起動から最初に見るまで。
const FIRST: Duration = Duration::from_secs(5);
/// 見る間。
const EVERY: Duration = Duration::from_secs(6 * 3600);
/// 起動の時で配布サーバーに届かない・本体が取れない間に、見直す間（いつまでかは `up::START_WINDOW`）。
const START_RETRY: Duration = Duration::from_secs(60);
const TIMEOUT: Duration = Duration::from_secs(20);
/// 記録の大きさの上限（越えたら書き直す）。
const LOG_MAX: u64 = 64 * 1024;
/// `site.json` の大きさの上限と、配布サーバーの数の上限。
const SITE_MAX: u64 = 64 * 1024;
const SITE_HOSTS: usize = 4;

pub fn version_line() -> String {
    let flavor = if cfg!(flavor = "own") { "own" } else { "public" };
    format!("{VERSION_MARK} {} {flavor} {} {}", env!("CARGO_PKG_VERSION"), env!("TACT_GIT_SHA"), env!("TACT_BUILD_STAMP"))
}

/// 今の版の番号。
pub fn current_code() -> u32 {
    up::version_code(env!("CARGO_PKG_VERSION")).unwrap_or(0)
}

/// サーバーの入れ先の `site.json` の道（Windows だけ・`%ProgramW6432%`〈無ければ `%ProgramFiles%`〉の下）。
fn site_path(var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let get = |k| var(k).filter(|v| !v.is_empty());
    let base = cfg!(windows).then(|| get("ProgramW6432").or_else(|| get("ProgramFiles"))).flatten()?;
    Some(PathBuf::from(base).join("pc-remote").join("site.json"))
}

/// 配布サーバーの形: `http://IPv4:口` ちょうど（道・末尾の `/` 無し）・住所は私用の網か Tailscale の帯。
fn host_ok(s: &str) -> bool {
    s.strip_prefix("http://").and_then(|r| r.split_once(':')).is_some_and(|(ip, port)| {
        ip.parse::<Ipv4Addr>().is_ok_and(|ip| proto::is_lan(ip) || proto::is_tailnet(ip))
            && !port.starts_with('0')
            && port.bytes().all(|b| b.is_ascii_digit())
            && port.parse::<u16>().is_ok_and(|p| p > 0)
    })
}

/// `site.json` の `update_hosts`。ファイル・項目が無ければ空。読めない・形が1つでも違えば訳（項目ごと無し）。
fn site_update_hosts(path: &Path) -> Result<Vec<String>, &'static str> {
    let file = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(_) => return Err("cannot read site.json"),
    };
    let mut raw = Vec::new();
    file.take(SITE_MAX + 1).read_to_end(&mut raw).map_err(|_| "cannot read site.json")?;
    if raw.len() as u64 > SITE_MAX {
        return Err("site.json is too large");
    }
    let body = raw.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&raw);
    let json: serde_json::Value = serde_json::from_slice(body).map_err(|_| "site.json is not JSON")?;
    let object = json.as_object().ok_or("site.json is not a JSON object")?;
    let Some(hosts) = object.get("update_hosts") else { return Ok(Vec::new()) };
    hosts
        .as_array()
        .filter(|a| a.len() <= SITE_HOSTS)
        .and_then(|a| a.iter().map(|x| x.as_str().filter(|s| host_ok(s)).map(str::to_owned)).collect())
        .ok_or("site.json: update_hosts has a wrong shape")
}

/// この組みの配り方と、`site.json` が使えない訳。`site` は公開のビルドが読む道（自分用のビルドは焼いた配布サーバーで、読まない）。
fn dist_from(site: Option<&Path>) -> (up::Dist, Option<&'static str>) {
    let unhex = |h: &str| (0..h.len() / 2).map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).unwrap_or(0)).collect::<Vec<u8>>();
    let (bases, bad) = if cfg!(flavor = "own") {
        (DIST_BASES.iter().map(|b| (*b).to_owned()).collect(), None)
    } else {
        match site.map(site_update_hosts) {
            Some(Ok(bases)) => (bases, None),
            Some(Err(why)) => (Vec::new(), Some(why)),
            None => (Vec::new(), None),
        }
    };
    let dist = up::Dist { pkg: DIST_PKG.to_owned(), bases, keys: DIST_KEYS.iter().map(|(id, n)| (*id, unhex(n))).collect() };
    (dist, bad)
}

/// この組みの、今の台の配り方。
fn system_dist() -> (up::Dist, Option<&'static str>) {
    dist_from(site_path(|k| std::env::var_os(k)).as_deref())
}

/// 取って確かめた新しい版。
#[derive(Clone, Debug)]
pub struct Ready {
    pub info: up::Info,
    pub path: PathBuf,
    /// 聞かずに入れてよい（起動の時・`auto_update` が入）。入れる直前に `Updater::mark_tried` を通す。
    pub auto: bool,
}

pub struct Updater {
    rx: Receiver<Ready>,
    exe: PathBuf,
    /// 「自動で試した版」の置き場。
    dir: Option<PathBuf>,
}

/// 「自動で試した版」を書く（聞かずに入れる直前）。false の時は聞かずには入れない（入れても版が上がらない時に繰り返さないため）。
fn write_tried(dir: Option<&Path>, code: u32) -> bool {
    dir.is_some_and(|d| std::fs::write(d.join("update-tried.txt"), code.to_string()).is_ok())
}

/// 記録（`dir` の `update.log`）に1行足す。
fn log_line(dir: Option<&Path>, line: &str) {
    eprintln!("update: {line}");
    let Some(p) = dir.map(|d| d.join("update.log")) else { return };
    let long = std::fs::metadata(&p).is_ok_and(|m| m.len() > LOG_MAX);
    let f = std::fs::OpenOptions::new().create(true).append(!long).write(true).truncate(long).open(&p);
    if let Ok(mut f) = f {
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let _ = writeln!(f, "{secs} {} {line}", env!("CARGO_PKG_VERSION"));
    }
}

/// 裏のスレッドが使う物。
struct Job {
    dist: up::Dist,
    exe: PathBuf,
    /// 記録と「自動で試した版」の置き場（無ければ書かない）。
    dir: Option<PathBuf>,
    auto: bool,
    current: u32,
}

impl Job {
    fn log(&self, line: &str) {
        log_line(self.dir.as_deref(), line);
    }

    fn tried(&self) -> Option<u32> {
        std::fs::read_to_string(self.dir.as_ref()?.join("update-tried.txt")).ok()?.trim().parse().ok()
    }

    /// 1 回見る。新しい版があれば取って確かめて返す。`at_start` の下ろし方は `up::check_once`（`started` は起動した時）。
    fn check(&self, at_start: &mut bool, started: Instant) -> Result<Ready, String> {
        let (info, path, first) = up::check_once(&self.dist, self.current, &self.exe, TIMEOUT, at_start, || started.elapsed())?;
        let auto = up::decide(self.auto, first, self.tried(), info.code) == up::Decision::Install;
        Ok(Ready { info, path, auto })
    }

    fn run(self, tx: Sender<Ready>, wake: Arc<dyn Fn() + Send + Sync>, first: Duration, every: Duration) {
        let started = Instant::now();
        std::thread::sleep(first);
        let mut at_start = true;
        let mut said = String::new();
        let mut sent = 0u32;
        loop {
            match self.check(&mut at_start, started) {
                Ok(r) => {
                    if r.info.code != sent {
                        sent = r.info.code;
                        self.log(&format!("downloaded and verified {}", r.info.name));
                        if tx.send(r).is_err() {
                            return;
                        }
                        wake();
                    }
                }
                // 同じ訳は二度書かない
                Err(why) if why != said => {
                    self.log(&why);
                    said = why;
                }
                Err(_) => {}
            }
            std::thread::sleep(if at_start { START_RETRY } else { every });
        }
    }
}

impl Updater {
    /// この exe の更新を見始める。配布サーバーが無い（公開版で `site.json` が無い等）・exe の道が分からない時は None。
    pub fn start(auto: bool, dir: Option<PathBuf>, wake: Arc<dyn Fn() + Send + Sync>) -> Option<Updater> {
        let (dist, bad) = system_dist();
        if let Some(why) = bad {
            log_line(dir.as_deref(), why);
        }
        if !dist.usable() {
            return None;
        }
        let exe = std::env::current_exe().ok()?;
        // 前の入れ替えで残った古い exe（`.old`）は起動では消さない（壊れた版が入った時に戻す物・次の入れ替えで上書き）
        let (tx, rx) = channel();
        let job = Job { dist, exe: exe.clone(), dir: dir.clone(), auto, current: current_code() };
        std::thread::Builder::new().name("update".into()).spawn(move || job.run(tx, wake, FIRST, EVERY)).ok()?;
        Some(Updater { rx, exe, dir })
    }

    /// 聞かずに入れる直前に、その版を「自動で試した」と記録する。記録できなければ false（聞かずには入れない）。
    /// 打ちかけの字があって見送った時は呼ばない（次の起動でまた自動で入れる）。
    pub fn mark_tried(&self, r: &Ready) -> bool {
        write_tried(self.dir.as_deref(), r.info.code)
    }

    pub fn poll(&self) -> Option<Ready> {
        self.rx.try_iter().last()
    }

    /// 取った版を今の exe と入れ替える（このあとウィンドウを閉じて開き直す）。開き直す exe の道を返す。
    pub fn apply(&self, r: &Ready) -> std::io::Result<&Path> {
        up::swap(&self.exe, &r.path, &r.info)?;
        Ok(&self.exe)
    }
}

/// `tact.exe --update-check`: 配布サーバーを見て結果を1行出す（入れない）。
/// 環境変数 `TACT_UPDATE_BASES`（`,` 区切り）があれば、その口を見る（配る前の試し＝偽の配布サーバー。署名は exe の鍵で確かめるのは同じ・入れはしない）。
pub fn check_cli() -> i32 {
    let (mut dist, bad) = system_dist();
    if let Some(why) = bad {
        println!("{why}");
    }
    if let Ok(v) = std::env::var("TACT_UPDATE_BASES") {
        dist.bases = v.split(',').map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned).collect();
    }
    if !dist.usable() {
        println!("この組みは配り口を持ちません");
        return 0;
    }
    match up::fetch_latest(&dist, current_code(), TIMEOUT) {
        Ok((i, base)) => {
            println!("今 {}・新しい版 {}（署名は合っています・{base}）", env!("CARGO_PKG_VERSION"), i.name);
            0
        }
        Err(w) => {
            println!("今 {}・{w}", env!("CARGO_PKG_VERSION"));
            i32::from(!matches!(w, up::Why::UpToDate(_)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 試験用の `site.json`（終われば消す）。
    struct Site(PathBuf);

    impl Site {
        fn new(body: &[u8]) -> Site {
            static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let p = std::env::temp_dir().join(format!("tact-site-test-{}-{}.json", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)));
            std::fs::write(&p, body).unwrap();
            Site(p)
        }

        fn hosts(body: &str) -> Result<Vec<String>, &'static str> {
            site_update_hosts(&Site::new(body.as_bytes()).0)
        }
    }

    impl Drop for Site {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    fn missing() -> PathBuf {
        std::env::temp_dir().join(format!("tact-site-none-{}", std::process::id())).join("site.json")
    }

    #[test]
    fn site_json_hosts_are_read_and_a_missing_file_or_item_means_none() {
        let four = ["http://192.168.1.10:8791", "http://10.255.0.1:80", "http://172.31.0.9:65535", "http://100.64.0.1:1"];
        let body = format!(r#"{{"update_hosts":["{}"],"usage_urls":[1],"lan_names":null}}"#, four.join(r#"",""#));
        assert_eq!(Site::hosts(&body), Ok(four.map(String::from).to_vec()));
        let bom = [&b"\xef\xbb\xbf"[..], br#"{"update_hosts":["http://100.127.255.254:8791"]}"#].concat();
        assert_eq!(site_update_hosts(&Site::new(&bom).0), Ok(vec!["http://100.127.255.254:8791".to_owned()]));
        assert_eq!(Site::hosts(r#"{"usage_urls":[]}"#), Ok(Vec::new()));
        assert_eq!(Site::hosts(r#"{"update_hosts":[]}"#), Ok(Vec::new()));
        assert_eq!(site_update_hosts(&missing()), Ok(Vec::new()));
    }

    #[test]
    fn one_wrong_shape_turns_the_whole_item_off() {
        let good = "http://192.168.1.10:8791";
        for bad in [
            "https://192.168.1.10:8791",
            "http://192.168.1.10:8791/",
            "http://192.168.1.10:8791/app",
            "http://192.168.1.10",
            "http://192.168.1.10:",
            "http://192.168.1.10:0",
            "http://192.168.1.10:65536",
            "http://192.168.1.10:080",
            "http://192.168.1.10:+80",
            "http://10.001.0.10:80",
            "http://u@192.168.1.10:80",
            " http://192.168.1.10:80",
            "http://8.8.8.8:80",
            "http://127.0.0.1:80",
            "http://169.254.1.1:80",
            "http://172.32.0.1:80",
            "http://100.63.0.1:80",
            "http://100.128.0.1:80",
            "http://pi.example.com:80",
            "http://[fd00::1]:80",
            "",
        ] {
            assert!(Site::hosts(&format!(r#"{{"update_hosts":["{good}","{bad}"]}}"#)).is_err(), "{bad:?}");
        }
        let five = format!(r#"{{"update_hosts":["{good}","{good}","{good}","{good}","{good}"]}}"#);
        for body in [five.as_str(), r#"{"update_hosts":"http://192.168.1.10:8791"}"#, r#"{"update_hosts":[1]}"#, r#"{"update_hosts":null}"#, r#"["http://192.168.1.10:8791"]"#, "not json", ""] {
            assert!(Site::hosts(body).is_err(), "{body:?}");
        }
        assert!(site_update_hosts(&Site::new(b"{\"x\":\"\xff\"}").0).is_err(), "UTF-8 でない");
        let big = format!(r#"{{"update_hosts":["{good}"],"pad":"{}"}}"#, "x".repeat(SITE_MAX as usize));
        assert!(Site::hosts(&big).is_err(), "64KB を超える");
    }

    #[test]
    fn the_site_file_is_under_program_files_and_only_on_windows() {
        let env = |w64: &'static str, pf: &'static str| move |k: &str| Some(OsString::from(if k == "ProgramW6432" { w64 } else { pf }));
        if cfg!(windows) {
            assert_eq!(site_path(env("W", "P")), Some(PathBuf::from("W").join("pc-remote").join("site.json")));
            assert_eq!(site_path(env("", "P")), Some(PathBuf::from("P").join("pc-remote").join("site.json")));
            assert_eq!(site_path(env("", "")), None);
            assert_eq!(site_path(|_| None), None);
        } else {
            assert_eq!(site_path(env("W", "P")), None);
        }
    }

    #[test]
    fn name_and_keys_are_built_in_and_only_the_hosts_differ_by_flavor() {
        let good = Site::new(br#"{"update_hosts":["http://192.168.1.10:8791"],"pkg":"evil.pkg","keys":{"1":"00"}}"#);
        let bad = Site::new(br#"{"update_hosts":["http://example.com:80"]}"#);
        let (none, why_none) = dist_from(Some(&missing()));
        let (with, why_with) = dist_from(Some(&good.0));
        let (wrong, why_wrong) = dist_from(Some(&bad.0));
        for d in [&none, &with, &wrong] {
            assert_eq!((&d.pkg, &d.keys), (&dist_from(None).0.pkg, &dist_from(None).0.keys), "名前と鍵は site.json で替わらない");
            assert!(!d.keys.is_empty() && d.keys.iter().all(|(_, n)| n.len() >= 256), "公開の鍵は 2048 ビット以上");
        }
        assert_eq!((why_none, why_with), (None, None));
        if cfg!(flavor = "public") {
            assert_eq!(with.pkg, "io.github.kobaaiapps.waai.pc");
            assert!(!none.usable() && none.bases.is_empty(), "site.json が無ければ見に行かない");
            assert!(with.usable());
            assert_eq!(with.bases, ["http://192.168.1.10:8791"]);
            assert!(!wrong.usable() && why_wrong.is_some(), "形が違えば見に行かない");
        } else {
            assert!(none.usable() && !none.pkg.starts_with("io.github."));
            assert!(none.bases.iter().all(|b| b.starts_with("http://")));
            assert_eq!((&with.bases, &wrong.bases, why_wrong), (&none.bases, &none.bases, None), "自分用は site.json を読まない");
        }
    }

    /// 組み込んだ本物の鍵は、よその鍵で署名したカード（下は試験だけの鍵の署名の形）を通さない。
    #[test]
    fn a_card_signed_by_another_key_does_not_pass_the_built_in_keys() {
        let (dist, _) = dist_from(None);
        for kid in [1, 2, 9] {
            let info = up::Info { code: 9_009_009, name: "9.9.9".into(), sha256: "0".repeat(64), size: 1, sig: format!("{kid}:AAAA") };
            assert!(!up::check_sig(&info, &dist), "{kid}");
        }
    }

    #[test]
    fn the_version_line_carries_the_mark_publish_sh_looks_for() {
        let l = version_line();
        assert!(l.starts_with(&format!("tact-pc-version: {} ", env!("CARGO_PKG_VERSION"))), "{l}");
        assert_eq!(current_code(), up::version_code(env!("CARGO_PKG_VERSION")).unwrap());
    }

    #[test]
    fn an_unreachable_server_keeps_the_start_up_check_for_next_time() {
        // 空いている口を閉じて、届かない配布サーバーにする
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let dead = format!("http://{}", l.local_addr().unwrap());
        drop(l);
        let dist = up::Dist { pkg: "test.tact.pc".into(), bases: vec![dead], keys: Vec::new() };
        let job = Job { dist, exe: std::env::temp_dir().join("tact-none.exe"), dir: None, auto: true, current: 1 };
        let mut at_start = true;
        assert!(job.check(&mut at_start, Instant::now()).is_err());
        assert!(at_start, "届かなければ起動の時のまま");
    }

    #[test]
    fn the_tried_version_is_recorded_or_the_auto_install_is_off() {
        assert!(!write_tried(None, 9038), "置き場が無ければ聞かずには入れない");
        let dir = std::env::temp_dir().join(format!("tact-tried-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(write_tried(Some(&dir), 9038));
        let job = Job { dist: up::Dist::default(), exe: dir.join("tact.exe"), dir: Some(dir.clone()), auto: true, current: 1 };
        assert_eq!(job.tried(), Some(9038));
        let _ = std::fs::remove_file(dir.join("update-tried.txt"));
        let _ = std::fs::remove_dir(&dir);
    }
}
