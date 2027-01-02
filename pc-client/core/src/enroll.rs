//! 自分の台を自動で見つけて登録する（段 W3）。
//!
//! この PC の利用者の `~/.ssh/config` の Host を候補にし、SSH（BatchMode・待ち 5 秒）で入れて Windows のサーバー（`pc-remote-cmd.exe`）がある台に
//! `pcclient-add` で鍵を作らせ、出てきた登録の塊を **そのまま `PcStore::import` へ渡す**（tact-import と同じ取り込み）。
//! SSH の鍵で入れる台は、もう全部の力を持っている＝そこへ Wa-Ai の鍵を作っても力は広がらない。
//!
//! - **決め打ちしない**: 台の名前・住所・利用者名は中に書かない。候補は ssh の設定から・自分の台は hostname から・登録済みかはサーバーの名乗り（id）で照らす。
//!   決め打ちなのはサーバーの置き場（`C:\Program Files\pc-remote\pc-remote-cmd.exe`＝サーバーの入れ場所の約束）だけ。
//! - **登録済みの台は何もしない**（起動のたびに鍵を作り直さない）: 先に `pc-remote-cmd.exe label`（読むだけ・鍵は作らない）でサーバーの id を聞き、`pcs.json` にあれば飛ばす。
//!   `label` を知らない古いサーバーは「サーバーが見つからない・古い」＝鍵を作らない（作ると、登録済みの鍵を入れ替えて切ってしまうため）。
//! - Linux のサーバー（`~/pc-remote-conv/pc_remote.py`）は今は `pcclient-add` を受けない＝「見つけたが登録できない」と出すだけ。
//! - 登録を設定画面で消した台は、自動では入れ直さない（`declined`）。「台を探す」のボタン（`include_declined`）だけが入れ直す。
//! - **鍵は出さない**: `pcclient-add` の出力は `Captured`（`Debug` に出さない・捨てる時に 0 で潰す）で受け、取り込んだら捨てる。訳の字・記録には、台の名前・id・短い名前・番号だけ。
//! - ssh は `Ssh` を差し替えられる（試験で本物を起こさない）。本物は `SystemSsh`（子の処理・ウィンドウを出さない）。

use crate::i18n::{t as tr, tf};
use crate::proto;
use crate::store::{PcInfo, PcStore, StoreError};
use std::collections::HashSet;
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// Windows のサーバーの置き場（サーバーのインストーラーの約束）。
pub const WIN_CMD: &str = r#""C:\Program Files\pc-remote\pc-remote-cmd.exe""#;
/// 向こうの ssh の既定の殻。cmd.exe はそのまま打てるが、PowerShell（別の PCのように既定が PowerShell の台）は `& ` を前に付けないと動かない。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shell {
    Cmd,
    PowerShell,
}

impl Shell {
    fn exe(self, args: &str) -> String {
        match self {
            Shell::Cmd => format!("{WIN_CMD} {args}"),
            Shell::PowerShell => format!("& {WIN_CMD} {args}"),
        }
    }
}
/// Linux のサーバー（会話のパネルだけのサーバー）があるか＝ファイルがあれば `pcr-linux` と言う。
const LINUX_PROBE: &str = r#"test -f "$HOME/pc-remote-conv/pc_remote.py" && echo pcr-linux"#;
const LINUX_MARK: &[u8] = b"pcr-linux";
/// 候補の数の上限（暴走・巨大な設定の安全弁）。
pub const MAX_CANDIDATES: usize = 32;
/// 同時に調べる数。
const PROBE_WORKERS: usize = 4;
/// 取り込む出力の上限（塊は 500 字ほど）。
const MAX_OUT: u64 = 64 * 1024;

// ---------------------------------------------------------------- ssh の窓口（差し替えられる）

/// ssh の結果の終わり方。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SshStatus {
    /// 向こうの命令の終わりの番号（ssh 自身の失敗は 255）。
    Exit(i32),
    /// 起こせない・時間切れで止めた。
    Failed,
}

/// ssh の標準出力。**鍵を含みうる**ので `Debug` に出さず、捨てる時に 0 で潰す。
pub struct Captured(Vec<u8>);

impl Captured {
    pub fn new(bytes: Vec<u8>) -> Captured {
        Captured(bytes)
    }
    pub fn empty() -> Captured {
        Captured(Vec::new())
    }
    fn bytes(&self) -> &[u8] {
        &self.0
    }
}

impl std::fmt::Debug for Captured {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Captured(<隠す> {} バイト)", self.0.len())
    }
}

impl Drop for Captured {
    fn drop(&mut self) {
        self.0.fill(0);
        std::hint::black_box(&self.0);
    }
}

#[derive(Debug)]
pub struct SshOut {
    pub status: SshStatus,
    pub stdout: Captured,
}

impl SshOut {
    pub fn failed() -> SshOut {
        SshOut { status: SshStatus::Failed, stdout: Captured::empty() }
    }
}

/// `ssh <target> <remote_cmd>` を1回する窓口。**ウィンドウの無い・パスワードを聞かない**形で（BatchMode）。
pub trait Ssh: Send + Sync {
    fn run(&self, target: &str, remote_cmd: &str) -> SshOut;
}

/// 本物の ssh（OS の ssh を子の処理で起こす）。標準入力・標準エラーは捨てる（標準エラーに鍵は出ないが、読まない）。
pub struct SystemSsh {
    program: std::path::PathBuf,
    timeout: Duration,
}

impl SystemSsh {
    /// `program` は ssh の道（`find_ssh` で見つける）・`timeout` は1回の上限。
    pub fn new(program: std::path::PathBuf, timeout: Duration) -> SystemSsh {
        SystemSsh { program, timeout }
    }

    /// OS 付属の ssh を探す（Windows は `%SystemRoot%\System32\OpenSSH\ssh.exe`・無ければ PATH の `ssh`）。
    pub fn find_ssh() -> std::path::PathBuf {
        if let Some(root) = std::env::var_os("SystemRoot") {
            let p = std::path::Path::new(&root).join("System32").join("OpenSSH").join("ssh.exe");
            if p.is_file() {
                return p;
            }
        }
        std::path::PathBuf::from("ssh")
    }
}

/// ssh に渡す引数。**コマンド行の `-o` は ssh の設定ファイルより先に効く**ので、設定に `StrictHostKeyChecking no` や `LocalCommand`・転送があっても、
/// ここでは（聞かない・確かめる・ローカルの命令を走らせない・転送しない・端末を取らない）で起こす。
fn ssh_args(target: &str, remote_cmd: &str) -> Vec<String> {
    let mut a: Vec<String> = Vec::new();
    for o in ["BatchMode=yes", "ConnectTimeout=5", "StrictHostKeyChecking=yes", "PermitLocalCommand=no", "ClearAllForwardings=yes", "RequestTTY=no"] {
        a.push("-o".to_owned());
        a.push(o.to_owned());
    }
    a.extend(["--".to_owned(), target.to_owned(), remote_cmd.to_owned()]);
    a
}

impl Ssh for SystemSsh {
    fn run(&self, target: &str, remote_cmd: &str) -> SshOut {
        if !valid_target(target) {
            return SshOut::failed();
        }
        let mut cmd = Command::new(&self.program);
        cmd.args(ssh_args(target, remote_cmd));
        run_child(cmd, self.timeout)
    }
}

/// 子の処理を1回（ウィンドウを出さない・標準入力と標準エラーは捨てる・時間切れは止める）。標準出力は鍵を含みうる＝`Captured`。
fn run_child(mut cmd: Command, timeout: Duration) -> SshOut {
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let Ok(mut child) = cmd.spawn() else { return SshOut::failed() };
    let Some(out) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return SshOut::failed();
    };
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = out.take(MAX_OUT).read_to_end(&mut buf);
        Captured(buf)
    });
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break SshStatus::Exit(st.code().unwrap_or(-1)),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break SshStatus::Failed;
            }
        }
    };
    let stdout = reader.join().unwrap_or_else(|_| Captured::empty());
    SshOut { status, stdout }
}

// ---------------------------------------------------------------- この PC のサーバー（SSH を使わない）

/// この PC のサーバー（サーバー）の命令の窓口（差し替えられる）。
pub trait LocalServer: Send + Sync {
    /// サーバーが入っているか（命令の exe があるか）。
    fn installed(&self) -> bool;
    /// `pc-remote-cmd.exe <args>` を1回（ウィンドウを出さない・標準出力は鍵を含みうる）。
    fn run(&self, args: &[&str]) -> SshOut;
}

/// 本物の窓口: この PC に入れたサーバーの `pc-remote-cmd.exe`。
pub struct SystemLocal {
    program_files: Option<std::path::PathBuf>,
    timeout: Duration,
}

impl SystemLocal {
    /// `program_files` は Program Files の道（呼ぶ側が OS の Known Folder から決める）。サーバーの入れ場所はその下の `pc-remote`（インストーラーの約束）。
    pub fn new(program_files: Option<std::path::PathBuf>, timeout: Duration) -> SystemLocal {
        SystemLocal { program_files, timeout }
    }

    /// 命令の exe。呼ぶたびに探す（起動の後でサーバーを入れても使える）。
    fn exe(&self) -> Option<std::path::PathBuf> {
        Some(self.program_files.as_ref()?.join("pc-remote").join("pc-remote-cmd.exe")).filter(|p| p.is_file())
    }
}

impl LocalServer for SystemLocal {
    fn installed(&self) -> bool {
        self.exe().is_some()
    }

    fn run(&self, args: &[&str]) -> SshOut {
        let Some(exe) = self.exe() else { return SshOut::failed() };
        let mut cmd = Command::new(exe);
        cmd.args(args);
        run_child(cmd, self.timeout)
    }
}

/// QR のウィンドウを頼んだ結果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Qr {
    /// サーバーが QR のウィンドウを出した。
    Shown,
    NotInstalled,
    /// サーバーが動いていない。
    NotRunning,
    /// サーバーが古い（この命令を知らない）。
    Old,
    Failed,
}

/// スマホの連携の QR のウィンドウをサーバーに出させる（`pair-qr`・スタートメニューの「連携（QR）」と同じ道）。ウィンドウはサーバーが出す。
pub fn show_pair_qr(server: &dyn LocalServer) -> Qr {
    if !server.installed() {
        return Qr::NotInstalled;
    }
    match server.run(&["pair-qr"]).status {
        SshStatus::Exit(0) => Qr::Shown,
        SshStatus::Exit(1) => Qr::NotRunning,
        SshStatus::Exit(2) => Qr::Old,
        _ => Qr::Failed,
    }
}

/// スマホが 1 台でも連携してあるか（`list`＝端末の名前の一覧・連携キーは出ない）。行は端末 1 台で、PC 版の分には `[PC 版]` が付く。分からなければ false。
pub fn phone_linked(server: &dyn LocalServer) -> bool {
    if !server.installed() {
        return false;
    }
    let o = server.run(&["list"]);
    let has = |line: &[u8], mark: &[u8]| line.windows(mark.len()).any(|w| w == mark);
    o.status == SshStatus::Exit(0) && o.stdout.bytes().split(|b| *b == b'\n').any(|l| has(l, b"Bluetooth=") && !has(l, b"[PC "))
}

/// サーバーの端末の一覧（`list`）に `name` の鍵があるか。分からなければ None（「無い」とは決めない）。
pub fn key_listed(server: &dyn LocalServer, name: &str) -> Option<bool> {
    let o = server.run(&["list"]);
    (o.status == SshStatus::Exit(0)).then(|| o.stdout.bytes().split(|b| *b == b'\n').any(|l| l.split(|b| *b == b' ').next() == Some(name.as_bytes())))
}

/// この PC（`id`）の登録の鍵がサーバーの一覧から取り消されているか。照らすのは登録に保存した名前（`dev`）＝前の版の引っ越しや
/// `--import` で、今の版の付け方と違う名前のことがある。登録が無い・一覧が分からない時は false。画面の判定と登録の処理の両方がこれを使う。
pub fn revoked_here(server: &dyn LocalServer, registrations: &[PcInfo], id: &str) -> bool {
    registrations.iter().find(|i| i.host == id).is_some_and(|i| key_listed(server, &i.dev) == Some(false))
}

/// この PC を登録する（SSH を使わない・`run` と同じ取り込み）。登録済みなら鍵を作らない。ただしサーバーの一覧からその鍵が取り消されていたら作り直す。
pub fn enroll_local(server: &dyn LocalServer, store: &PcStore, key_name: &str, also_known: &HashSet<String>) -> Result<Report, StoreError> {
    let mine = store.list()?;
    let mut known: HashSet<String> = mine.iter().map(|i| i.host.clone()).collect();
    known.extend(also_known.iter().cloned());
    let o = server.run(&["label"]);
    let id = if o.status == SshStatus::Exit(0) { parse_label_id(&o.stdout) } else { None };
    // 登録はあるのに、サーバーの一覧にその鍵が無い＝取り消された（このまま「つないであります」と言うとつなぎ直せない）
    let revoked = id.as_deref().is_some_and(|id| revoked_here(server, &mine, id));
    let outcome = match id {
        None => Outcome::NoReceiver,
        Some(id) if known.contains(&id) && !revoked => Outcome::Already { host: id },
        Some(id) => {
            let mut o = server.run(&["pcclient-add", "--replace", key_name]);
            // 網の住所（LAN・Tailscale）が無い PC ではサーバーが断る（鍵は作らない）＝この PC の中の住所を渡して作り直す。
            // 住所のある PC は 1 回目で通る（登録に今まで通りの住所が入る）
            if o.status == SshStatus::Exit(1) {
                o = server.run(&["pcclient-add", "--replace", key_name, "--pc-addr", "127.0.0.1"]);
            }
            if o.status == SshStatus::Exit(0) {
                if revoked {
                    known.remove(&id);   // 取り消された自分の登録は入れ替える
                }
                match import_blob(o, store, &id, &known) {
                    Ok(info) => Outcome::Enrolled { host: info.host, label: info.label },
                    Err(why) => Outcome::Failed(why),
                }
            } else {
                Outcome::Failed(tr("enr.local_refused").to_owned())
            }
        }
    };
    Ok(Report { entries: vec![Entry { target: "localhost".to_owned(), outcome, is_self: true }] })
}

// ---------------------------------------------------------------- 候補の読み方

/// ssh に渡してよい宛先の形（`-` で始まる＝オプションの割り込みは断る）。
pub fn valid_target(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 253
        && !s.starts_with('-')
        && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '@' | ':'))
}

/// `~/.ssh/config` の文から、候補の Host を並び順のまま取り出す。
/// `Host a b c` は3つ・`*` `?` `!` を含む模様は除く・`Match` と `Include` は読まない（落ちない）・重複と形の悪い名前は捨てる・上限 `MAX_CANDIDATES`。
pub fn parse_ssh_hosts(config: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in config.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let key_end = line.find(|c: char| c.is_whitespace() || c == '=').unwrap_or(line.len());
        if !line[..key_end].eq_ignore_ascii_case("host") {
            continue;
        }
        let rest = line[key_end..].trim_start_matches(|c: char| c.is_whitespace() || c == '=');
        for tok in rest.split_whitespace() {
            let name = tok.trim_matches('"');
            if name.contains(['*', '?', '!']) || !valid_target(name) || out.iter().any(|n| n == name) {
                continue;
            }
            if out.len() < MAX_CANDIDATES {
                out.push(name.to_owned());
            }
        }
    }
    out
}

/// この台の名前からサーバーの PC の id の形を作る（サーバーの `host_id` と同じ: 小文字・英数と - 以外は -・16 字まで）。形が合わなければ None。
pub fn host_id_of(name: &str) -> Option<String> {
    let lower: String = name.to_lowercase().chars().map(|c| if c.is_ascii_lowercase() || c.is_ascii_digit() { c } else { '-' }).collect();
    let t: String = lower.trim_matches('-').chars().take(16).collect();
    let t = t.trim_matches('-').to_owned();
    proto::valid_host_id(&t).then_some(t)
}

/// この台がサーバーに付ける鍵の名前（`tact-<この台の名>`・サーバーの名前の形＝小文字の英数と - _・32 字まで）。
pub fn key_name_for(hostname: &str) -> String {
    key_name_with("tact", hostname)
}

/// `key_name_for` の頭（`tact`）を替えた物。組みの種類ごとに分ける＝同じ PC の別の組みのアプリの鍵を `--replace` で切らない。
pub fn key_name_with(prefix: &str, hostname: &str) -> String {
    let body: String = hostname.to_lowercase().chars().map(|c| if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' { c } else { '-' }).collect();
    let body: String = body.trim_matches(|c| c == '-' || c == '_').chars().take(27).collect();
    let body = body.trim_matches(|c| c == '-' || c == '_');
    if body.is_empty() { format!("{prefix}-pc") } else { format!("{prefix}-{body}") }
}

// ---------------------------------------------------------------- 結果

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// 登録した（名乗りの短い名前・サーバーの id）。
    Enrolled { host: String, label: String },
    /// 試しの形（dry）: 登録できる台。
    WouldEnroll { host: String },
    /// 既に登録がある（同じサーバーの id）。
    Already { host: String },
    /// 設定画面で消した台＝自動では入れ直さない。
    Declined { host: String },
    /// Linux のサーバーはある・登録にはまだ対応していない。
    LinuxUnsupported,
    /// ssh は通ったが、Windows のサーバーが見つからない（古いサーバー・サーバーが無い台を含む）。
    NoReceiver,
    /// ssh が通らない（黙って飛ばす・記録にだけ）。
    Unreachable,
    /// サーバーはあったが登録できなかった（訳は固定の字・鍵を含まない）。
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// ssh の宛先（設定の Host の名前・この台自身を localhost で試した時は `利用者@127.0.0.1`）。
    pub target: String,
    pub outcome: Outcome,
    /// この台自身（サーバーの id が自分の hostname から作った id と同じ）。
    pub is_self: bool,
}

impl Entry {
    /// 1台分の行（連携キーは含まない）。
    pub fn line(&self) -> String {
        let me = if self.is_self { tr("enr.this_pc") } else { "" };
        let what = match &self.outcome {
            Outcome::Enrolled { host, label } => tf("enr.enrolled", &[("label", label), ("host", host)]),
            Outcome::WouldEnroll { host } => tf("enr.would", &[("host", host)]),
            Outcome::Already { host } => tf("enr.already", &[("host", host)]),
            Outcome::Declined { host } => tf("enr.declined", &[("host", host)]),
            Outcome::LinuxUnsupported => tr("enr.linux").to_owned(),
            Outcome::NoReceiver => tr("enr.no_receiver").to_owned(),
            Outcome::Unreachable => tr("enr.no_ssh").to_owned(),
            Outcome::Failed(why) => tf("enr.failed", &[("why", why)]),
        };
        format!("{}{me}: {what}", self.target)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    pub entries: Vec<Entry>,
}

impl Report {
    /// 新しく登録した台の id。
    pub fn enrolled_hosts(&self) -> Vec<String> {
        self.entries.iter().filter_map(|e| if let Outcome::Enrolled { host, .. } = &e.outcome { Some(host.clone()) } else { None }).collect()
    }

    pub fn enrolled_count(&self) -> usize {
        self.enrolled_hosts().len()
    }

    /// 帯に出す1行（text, ok）。自動（`manual` が false・起動の時）は「登録した」だけ（失敗は `lines` の記録にだけ残す）。
    /// ボタンで探した時は、登録できなかった台・Linux のサーバーの知らせ・「新しく登録できる台はなかった」も出す。
    pub fn banner(&self, manual: bool) -> Option<(String, bool)> {
        let mut parts: Vec<String> = Vec::new();
        let mut ok = true;
        let names: Vec<&str> = self.entries.iter().filter_map(|e| if let Outcome::Enrolled { label, .. } = &e.outcome { Some(label.as_str()) } else { None }).collect();
        if !names.is_empty() {
            parts.push(tf("enr.names_enrolled", &[("names", &names.join(tr("common.list_sep")))]));
        }
        for e in &self.entries {
            match &e.outcome {
                Outcome::Failed(why) if manual => {
                    ok = false;
                    parts.push(tf("enr.cant_enroll", &[("target", &e.target), ("why", why)]));
                }
                Outcome::LinuxUnsupported if manual => parts.push(tf("enr.cant_enroll_linux", &[("target", &e.target)])),
                _ => {}
            }
        }
        if parts.is_empty() {
            return manual.then(|| (tr("enr.none_new").to_owned(), true));
        }
        Some((parts.join("　"), ok))
    }

    /// 設定画面・記録に出す行（PC ごと）。連携キーは含まない。
    pub fn lines(&self) -> Vec<String> {
        self.entries.iter().map(Entry::line).collect()
    }

    /// 設定画面に出す短い要約（登録した・登録できない台と、調べた数）。
    pub fn summary(&self) -> Vec<String> {
        let mut v: Vec<String> = self
            .entries
            .iter()
            .filter(|e| matches!(e.outcome, Outcome::Enrolled { .. } | Outcome::WouldEnroll { .. } | Outcome::Failed(_) | Outcome::LinuxUnsupported | Outcome::Declined { .. }))
            .map(Entry::line)
            .collect();
        let n = |f: fn(&Outcome) -> bool| self.entries.iter().filter(|e| f(&e.outcome)).count();
        v.push(tf(
            "enr.summary",
            &[
                ("total", &self.entries.len().to_string()),
                ("done", &n(|o| matches!(o, Outcome::Already { .. } | Outcome::Enrolled { .. })).to_string()),
                ("nossh", &n(|o| matches!(o, Outcome::Unreachable)).to_string()),
                ("noserver", &n(|o| matches!(o, Outcome::NoReceiver)).to_string()),
            ],
        ));
        v
    }
}

// ---------------------------------------------------------------- 見つけて登録する

/// 1回の見つけ方の入力。
pub struct Plan {
    /// ssh の候補（`parse_ssh_hosts` の結果）。
    pub candidates: Vec<String>,
    /// この台のサーバーへ入る宛先（`利用者@127.0.0.1`）。候補の中に自分の台が無い時だけ試す。分からなければ None。
    pub local: Option<String>,
    /// この台自身のサーバーの id（hostname から `host_id_of`）。
    pub own_id: Option<String>,
    /// サーバーに付ける鍵の名前（`key_name_for`）。
    pub key_name: String,
    /// 設定画面で消した台の id（自動では入れ直さない）。
    pub declined: HashSet<String>,
    /// 消した台も入れ直す（「台を探す」のボタン）。
    pub include_declined: bool,
    /// 試しの形: 鍵を作らず・書かず、見つけて結果だけ返す。
    pub dry: bool,
    /// 別の置き場（本物の `pcs.json`）に既にある台の id。この置き場には無くても「登録済み」として扱い、鍵を入れ替えない（試しの置き場で起こした時に、本物の鍵を入れ替えない）。
    pub also_known: HashSet<String>,
}

#[derive(Debug, PartialEq, Eq)]
enum Probe {
    Unreachable,
    Windows(String, Shell),
    Linux,
    NoReceiver,
}

/// サーバーの `label` の出力（最後の JSON の行）から id を取る。
fn parse_label_id(out: &Captured) -> Option<String> {
    let text = String::from_utf8_lossy(out.bytes());
    let line = text.lines().rev().map(str::trim).find(|l| l.starts_with('{'))?;
    let v: serde_json::Value = serde_json::from_str(line).ok()?;
    v.get("host").and_then(|h| h.as_str()).filter(|h| proto::valid_host_id(h)).map(str::to_owned)
}

fn probe(ssh: &dyn Ssh, target: &str) -> Probe {
    // 殻は cmd.exe → PowerShell の順に試す（どちらの殻でもサーバーの `label` が通れば Windows のサーバー）
    for shell in [Shell::Cmd, Shell::PowerShell] {
        let o = ssh.run(target, &shell.exe("label"));
        match o.status {
            SshStatus::Failed | SshStatus::Exit(255) => return Probe::Unreachable,
            SshStatus::Exit(0) => {
                if let Some(id) = parse_label_id(&o.stdout) {
                    return Probe::Windows(id, shell);
                }
            }
            SshStatus::Exit(_) => {}
        }
    }
    let o = ssh.run(target, LINUX_PROBE);
    match o.status {
        SshStatus::Failed | SshStatus::Exit(255) => Probe::Unreachable,
        SshStatus::Exit(0) if o.stdout.bytes().windows(LINUX_MARK.len()).any(|w| w == LINUX_MARK) => Probe::Linux,
        SshStatus::Exit(_) => Probe::NoReceiver,
    }
}

/// 宛先ごとに（少数ずつ並べて）調べる。結果は宛先の並びのまま。
fn probe_all(ssh: &dyn Ssh, targets: &[String]) -> Vec<Probe> {
    let results: Mutex<Vec<Option<Probe>>> = Mutex::new((0..targets.len()).map(|_| None).collect());
    let next = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..PROBE_WORKERS.min(targets.len()) {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::SeqCst);
                    if i >= targets.len() {
                        break;
                    }
                    let p = probe(ssh, &targets[i]);
                    if let Ok(mut r) = results.lock() {
                        r[i] = Some(p);
                    }
                }
            });
        }
    });
    results.into_inner().unwrap_or_default().into_iter().map(|p| p.unwrap_or(Probe::Unreachable)).collect()
}

/// 鍵を作らせて取り込む。出力は取り込みへ直に渡し、終わったら捨てる。
fn enroll_one(ssh: &dyn Ssh, store: &PcStore, target: &str, shell: Shell, key_name: &str, expect_id: &str, known: &HashSet<String>) -> Result<PcInfo, String> {
    import_blob(ssh.run(target, &shell.exe(&format!("pcclient-add --replace {key_name}"))), store, expect_id, known)
}

/// `pcclient-add` の結果を取り込む。
fn import_blob(o: SshOut, store: &PcStore, expect_id: &str, known: &HashSet<String>) -> Result<PcInfo, String> {
    match o.status {
        SshStatus::Exit(0) => {}
        SshStatus::Exit(255) | SshStatus::Failed => return Err(tr("enr.cut").to_owned()),
        SshStatus::Exit(n) => return Err(tf("enr.refused", &[("n", &n.to_string())])),
    }
    // 塊の行を、写さずに（元の入れ物の中で）取り出して渡す
    let bytes = o.stdout.bytes();
    let line = bytes.split(|b| *b == b'\n').map(|l| l.trim_ascii()).find(|l| l.first() == Some(&b'{')).ok_or_else(|| tr("enr.bad_reply").to_owned())?;
    let line = std::str::from_utf8(line).map_err(|_| tr("enr.bad_reply").to_owned())?;
    // 取り込む前に、塊の台が `label` で聞いた台と同じか・既に登録がある台でないかを照らす（別の台の塊で他の登録を入れ替えない）。
    // host だけを借りて読む（鍵を含む他の項目は写さない）。
    #[derive(serde::Deserialize)]
    struct HostOnly<'a> {
        host: &'a str,
    }
    let blob_host = serde_json::from_str::<HostOnly>(line).map_err(|_| tr("enr.bad_reply").to_owned())?.host;
    if blob_host != expect_id || known.contains(blob_host) {
        return Err(tr("enr.other_pc").to_owned());
    }
    store.import(line).map_err(|e| tf("enr.import_fail", &[("e", &e.to_string())]))
}

/// 見つけて、登録する（`plan.dry` なら調べるだけ）。登録の置き場が読めなければ `Err`。
pub fn run(ssh: &dyn Ssh, store: &PcStore, plan: &Plan) -> Result<Report, StoreError> {
    let mut known: HashSet<String> = store.list()?.into_iter().map(|i| i.host).collect();
    known.extend(plan.also_known.iter().cloned());
    let mut targets: Vec<String> = plan.candidates.iter().filter(|t| valid_target(t)).take(MAX_CANDIDATES).cloned().collect();
    let mut probes = probe_all(ssh, &targets);
    // 自分の台: 候補の中に居なくて・まだ登録も無ければ、localhost で入ってみる
    if let (Some(local), Some(own)) = (&plan.local, &plan.own_id) {
        let seen_own = probes.iter().any(|p| matches!(p, Probe::Windows(id, _) if id == own));
        if !seen_own && !known.contains(own) && valid_target(local) && !targets.contains(local) {
            probes.push(probe(ssh, local));
            targets.push(local.clone());
        }
    }
    let mut report = Report::default();
    for (target, p) in targets.into_iter().zip(probes) {
        let mut is_self = false;
        let outcome = match p {
            Probe::Unreachable => Outcome::Unreachable,
            Probe::NoReceiver => Outcome::NoReceiver,
            Probe::Linux => Outcome::LinuxUnsupported,
            Probe::Windows(id, shell) => {
                is_self = plan.own_id.as_deref() == Some(id.as_str());
                if known.contains(&id) {
                    Outcome::Already { host: id }
                } else if plan.declined.contains(&id) && !plan.include_declined {
                    Outcome::Declined { host: id }
                } else if plan.dry {
                    Outcome::WouldEnroll { host: id }
                } else {
                    match enroll_one(ssh, store, &target, shell, &plan.key_name, &id, &known) {
                        Ok(info) => {
                            known.insert(info.host.clone());
                            Outcome::Enrolled { host: info.host, label: info.label }
                        }
                        Err(why) => Outcome::Failed(why),
                    }
                }
            }
        };
        report.entries.push(Entry { target, outcome, is_self });
    }
    Ok(report)
}

#[cfg(test)]
mod tests;
