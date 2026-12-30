use super::*;
use crate::store::KeyWrap;
use std::sync::atomic::AtomicU32;

const KEY_HEX: &str = "cdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcd";
const PIN_HEX: &str = "ab00ab00ab00ab00ab00ab00ab00ab00ab00ab00ab00ab00ab00ab00ab00ab00";

fn blob(host: &str, label: &str) -> String {
    format!(r#"{{"v":1,"kind":"pcclient","host":"{host}","label":"{label}","addrs":["10.0.41.22"],"port":18777,"pin":"{PIN_HEX}","dev":"tact-x","key":"{KEY_HEX}"}}"#)
}

struct Fake;
impl KeyWrap for Fake {
    fn wrap(&self, plain: &[u8], _: &[u8]) -> Result<Vec<u8>, String> {
        Ok(plain.iter().map(|b| b ^ 0x5a).collect())
    }
    fn unwrap(&self, w: &[u8], _: &[u8]) -> Result<Vec<u8>, String> {
        Ok(w.iter().map(|b| b ^ 0x5a).collect())
    }
}

struct Tmp(std::path::PathBuf);
impl Tmp {
    fn new() -> Tmp {
        static N: AtomicU32 = AtomicU32::new(0);
        let p = std::env::temp_dir().join(format!("pc-client-enroll-test-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        std::fs::create_dir_all(&p).unwrap();
        Tmp(p)
    }
    fn store(&self) -> PcStore {
        PcStore::open(self.0.join("pcs.json"), Box::new(Fake))
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// 台の振る舞い（宛先ごと）。
#[derive(Clone)]
enum Machine {
    /// ssh が通らない（255）。
    Down,
    /// Windows のサーバー（id・label・pcclient-add の返す塊の host と短い名前）。向こうの殻は cmd.exe。
    Win { id: &'static str, add: AddMode },
    /// 同じサーバーで、向こうの殻が PowerShell（`& ` を付けた形だけ通る）。
    WinPs { id: &'static str, add: AddMode },
    /// 古いサーバー（label を知らない＝2 で終わる）。
    OldWin,
    /// Linux のサーバー。
    Linux,
    /// サーバーなし（どの命令も 1 で終わる）。
    Bare,
}

#[derive(Clone)]
enum AddMode {
    Ok(&'static str),
    Refuse,
    Garbage,
    Dropped,
    /// label で名乗った id とは別の台の塊を返す（取り違え・なりすまし）。
    OtherHost(&'static str),
}

struct FakeSsh {
    machines: Vec<(&'static str, Machine)>,
    calls: Mutex<Vec<(String, String)>>,
}

impl FakeSsh {
    fn new(machines: Vec<(&'static str, Machine)>) -> FakeSsh {
        FakeSsh { machines, calls: Mutex::new(Vec::new()) }
    }
    fn adds(&self) -> usize {
        self.calls.lock().unwrap().iter().filter(|(_, c)| c.contains("pcclient-add")).count()
    }
    fn targets(&self) -> Vec<String> {
        let mut v: Vec<String> = self.calls.lock().unwrap().iter().map(|(t, _)| t.clone()).collect();
        v.sort();
        v.dedup();
        v
    }
}

fn out(code: i32, text: &str) -> SshOut {
    SshOut { status: SshStatus::Exit(code), stdout: Captured::new(text.as_bytes().to_vec()) }
}

impl Ssh for FakeSsh {
    fn run(&self, target: &str, cmd: &str) -> SshOut {
        self.calls.lock().unwrap().push((target.to_owned(), cmd.to_owned()));
        let Some((_, m)) = self.machines.iter().find(|(t, _)| *t == target) else { return out(255, "") };
        let ps = cmd.starts_with("& ");
        let is_win = cmd.strip_prefix("& ").unwrap_or(cmd).starts_with(WIN_CMD);
        match m {
            Machine::Down => out(255, ""),
            Machine::Bare => out(1, ""),
            Machine::OldWin => out(if is_win { 2 } else { 1 }, ""),
            Machine::Linux => {
                if is_win {
                    out(127, "")
                } else {
                    out(0, "pcr-linux\n")
                }
            }
            Machine::Win { id, add } | Machine::WinPs { id, add } => {
                if !is_win || ps != matches!(m, Machine::WinPs { .. }) {
                    return out(1, "");
                }
                if cmd.ends_with(" label") {
                    return out(0, &format!("この PC: id={id} 名前=x\n{{\"host\": \"{id}\", \"label\": \"x\"}}\n"));
                }
                assert!(cmd.contains(" pcclient-add --replace tact-"), "{cmd}");
                match add {
                    AddMode::Ok(label) => out(0, &format!("{}\n", blob(id, label))),
                    AddMode::Refuse => out(1, ""),
                    AddMode::Garbage => out(0, "これは塊ではない-秘密っぽい字\n"),
                    AddMode::Dropped => SshOut::failed(),
                    AddMode::OtherHost(h) => out(0, &format!("{}\n", blob(h, "他"))),
                }
            }
        }
    }
}

fn plan(candidates: &[&str]) -> Plan {
    Plan {
        candidates: candidates.iter().map(|s| s.to_string()).collect(),
        local: Some("someone@127.0.0.1".to_owned()),
        own_id: Some("this-pc".to_owned()),
        key_name: "tact-this-pc".to_owned(),
        declined: HashSet::new(),
        include_declined: false,
        dry: false,
        also_known: HashSet::new(),
    }
}

fn entry<'a>(r: &'a Report, target: &str) -> &'a Entry {
    r.entries.iter().find(|e| e.target == target).unwrap_or_else(|| panic!("{target} が無い: {r:?}"))
}

// ---------------------------------------------------------------- ssh の設定の読み方

#[test]
fn ssh_config_hosts_come_out_in_order_with_patterns_dropped() {
    let cfg = "\
# 台の一覧
Include config.d/*
Host *
    ServerAliveInterval 30

Host bravo
    HostName 10.0.41.6
    User x

Host aux-pc aux-old
    HostName 10.0.41.3
host=\"quoted\" alpha   # 小文字・= の形も
Host *.example.com web? !nope
Match host foo
    User y
Host bravo
Host\tTabbed
Hostname not-a-host
Host -oProxyCommand=evil 好きな名前 ok_name.1
";
    assert_eq!(parse_ssh_hosts(cfg), vec!["bravo", "aux-pc", "aux-old", "quoted", "alpha", "Tabbed", "ok_name.1"]);
}

#[test]
fn ssh_config_edge_cases_do_not_crash() {
    assert!(parse_ssh_hosts("").is_empty());
    assert!(parse_ssh_hosts("Host\nHost =\n   \n").is_empty());
    assert!(parse_ssh_hosts("Include ~/.ssh/other\nMatch all\n").is_empty());
    let many: String = (0..100).map(|i| format!("Host h{i}\n")).collect();
    assert_eq!(parse_ssh_hosts(&many).len(), MAX_CANDIDATES);
}

#[test]
fn own_host_id_and_key_name_follow_the_receivers_shapes() {
    assert_eq!(host_id_of("Pc-charlie").as_deref(), Some("pc-charlie"));
    assert_eq!(host_id_of("PC-DELTA").as_deref(), Some("pc-delta"));
    assert_eq!(host_id_of("PC 名前_x").as_deref(), Some("pc----x"));
    assert_eq!(host_id_of("a-very-long-computer-name-over-16").as_deref(), Some("a-very-long-comp"));
    assert_eq!(host_id_of("---"), None);
    assert_eq!(host_id_of("main"), None);
    assert_eq!(key_name_for("Pc-charlie"), "tact-pc-charlie");
    assert_eq!(key_name_with("waai", "Pc-charlie"), "waai-pc-charlie");
    assert_eq!(key_name_with("waai", "名前だけ"), "waai-pc");
    assert!(key_name_with("waai", &"x".repeat(80)).len() <= 32);
    assert_eq!(key_name_for("名前だけ"), "tact-pc");
    let long = key_name_for(&"x".repeat(80));
    assert!(long.len() <= 32 && long.starts_with("tact-x"), "{long}");
    // サーバーの鍵の名前の形（小文字の英数で始まり、英数と - _）
    for n in ["Pc-charlie", "PC-BRAVO", "a b c", "_x_", "9lives"] {
        let k = key_name_for(n);
        assert!(k.len() <= 32 && k.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-' || c == b'_'), "{k}");
    }
}

#[test]
fn targets_that_could_be_ssh_options_are_refused() {
    assert!(valid_target("aux-pc") && valid_target("user@127.0.0.1") && valid_target("host.example:22"));
    for bad in ["", "-oProxyCommand=x", "a b", "a;b", "名前", "a\nb"] {
        assert!(!valid_target(bad), "{bad:?}");
    }
    // 本物の ssh の窓口も、悪い宛先では何も起こさない
    let s = SystemSsh::new("this-program-does-not-exist".into(), Duration::from_secs(1));
    assert_eq!(s.run("-oProxyCommand=calc", "x").status, SshStatus::Failed);
    assert_eq!(s.run("ok-name", "x").status, SshStatus::Failed, "起こせない時も落ちない");
}

// ---------------------------------------------------------------- 見つけて登録する

#[test]
fn enrolls_a_windows_receiver_and_never_prints_the_key() {
    let t = Tmp::new();
    let store = t.store();
    let ssh = FakeSsh::new(vec![("charlie", Machine::Win { id: "pc-charlie", add: AddMode::Ok("自宅") })]);
    let r = run(&ssh, &store, &plan(&["charlie"])).unwrap();
    assert_eq!(ssh.adds(), 1);
    assert_eq!(entry(&r, "charlie").outcome, Outcome::Enrolled { host: "pc-charlie".into(), label: "自宅".into() });
    let list = store.list().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].host, "pc-charlie");
    assert!(store.load("pc-charlie").is_ok(), "鍵まで戻せる");
    // 鍵は、訳・帯・要約・記録・デバッグ表示のどこにも出ない（ファイルにも平文で無い）
    let (banner, ok) = r.banner(false).unwrap();
    assert!(ok && banner == "自宅 を登録しました", "{banner}");
    let everything = format!("{r:?}\n{}\n{}\n{banner}", r.lines().join("\n"), r.summary().join("\n"));
    assert!(!everything.contains(KEY_HEX) && !everything.contains(&"cd".repeat(8)) && !everything.contains(PIN_HEX), "{everything}");
    assert!(!std::fs::read_to_string(store.path()).unwrap().contains(KEY_HEX));
    let o = SshOut { status: SshStatus::Exit(0), stdout: Captured::new(KEY_HEX.as_bytes().to_vec()) };
    assert!(!format!("{o:?}").contains("cdcd"), "取り込む前の出力も Debug に出ない");
}

#[test]
fn an_already_registered_machine_is_skipped_and_no_key_is_made() {
    let t = Tmp::new();
    let store = t.store();
    store.import(&blob("pc-charlie", "自宅")).unwrap();
    let before = std::fs::read(store.path()).unwrap();
    // 同じ台に2つの別名がある（aux-pc aux-old のように）
    let ssh = FakeSsh::new(vec![("charlie", Machine::Win { id: "pc-charlie", add: AddMode::Ok("自宅") }), ("charlie2", Machine::Win { id: "pc-charlie", add: AddMode::Ok("自宅") })]);
    let r = run(&ssh, &store, &plan(&["charlie", "charlie2"])).unwrap();
    assert_eq!(ssh.adds(), 0, "鍵を作り直さない");
    assert!(matches!(entry(&r, "charlie").outcome, Outcome::Already { .. }) && matches!(entry(&r, "charlie2").outcome, Outcome::Already { .. }));
    assert_eq!(std::fs::read(store.path()).unwrap(), before, "登録のファイルに触らない");
    assert!(r.banner(false).is_none(), "自動の時は何も言わない");
    assert_eq!(r.banner(true).unwrap().0, "新しく登録できる PC はありませんでした");
}

#[test]
fn a_machine_registered_in_another_store_is_skipped_so_a_trial_store_never_replaces_the_real_key() {
    // 試しの置き場（空）から起こしても、本物の置き場にある台は鍵を作り直さない（以前の事故）
    let t = Tmp::new();
    let store = t.store();
    let ssh = FakeSsh::new(vec![("charlie", Machine::Win { id: "pc-charlie", add: AddMode::Ok("自宅") })]);
    let mut p = plan(&["charlie"]);
    p.also_known.insert("pc-charlie".to_owned());
    let r = run(&ssh, &store, &p).unwrap();
    assert_eq!(ssh.adds(), 0, "鍵を作り直さない");
    assert!(matches!(entry(&r, "charlie").outcome, Outcome::Already { .. }));
    assert!(store.list().unwrap().is_empty(), "試しの置き場へも書かない");
}

#[test]
fn two_aliases_of_a_new_machine_make_one_key() {
    let t = Tmp::new();
    let store = t.store();
    let ssh = FakeSsh::new(vec![("pc-alpha", Machine::Win { id: "pc-alpha", add: AddMode::Ok("管制") }), ("alpha", Machine::Win { id: "pc-alpha", add: AddMode::Ok("管制") })]);
    let r = run(&ssh, &store, &plan(&["pc-alpha", "alpha"])).unwrap();
    assert_eq!(ssh.adds(), 1);
    assert!(matches!(entry(&r, "pc-alpha").outcome, Outcome::Enrolled { .. }));
    assert!(matches!(entry(&r, "alpha").outcome, Outcome::Already { .. }));
    assert_eq!(store.list().unwrap().len(), 1);
}

#[test]
fn own_machine_is_marked_and_localhost_is_tried_only_when_needed() {
    // 候補の中に自分の台が居る＝localhost は試さない
    let t = Tmp::new();
    let ssh = FakeSsh::new(vec![("charlie", Machine::Win { id: "this-pc", add: AddMode::Ok("自宅") })]);
    let r = run(&ssh, &t.store(), &plan(&["charlie"])).unwrap();
    assert!(entry(&r, "charlie").is_self);
    assert!(!ssh.targets().contains(&"someone@127.0.0.1".to_owned()));

    // 居ない＝localhost で入ってみて、登録する
    let t = Tmp::new();
    let ssh = FakeSsh::new(vec![("other", Machine::Win { id: "other-pc", add: AddMode::Ok("他") }), ("someone@127.0.0.1", Machine::Win { id: "this-pc", add: AddMode::Ok("自宅") })]);
    let r = run(&ssh, &t.store(), &plan(&["other"])).unwrap();
    let me = entry(&r, "someone@127.0.0.1");
    assert!(me.is_self && matches!(me.outcome, Outcome::Enrolled { .. }), "{me:?}");
    assert_eq!(t.store().list().unwrap().len(), 2);

    // 自分の台が既に登録済み＝localhost は試さない
    let t = Tmp::new();
    let store = t.store();
    store.import(&blob("this-pc", "自宅")).unwrap();
    let ssh = FakeSsh::new(vec![("other", Machine::Bare), ("someone@127.0.0.1", Machine::Win { id: "this-pc", add: AddMode::Ok("自宅") })]);
    run(&ssh, &store, &plan(&["other"])).unwrap();
    assert!(!ssh.targets().contains(&"someone@127.0.0.1".to_owned()));

    // localhost が通らなくても落ちない・黙る
    let t = Tmp::new();
    let ssh = FakeSsh::new(vec![("someone@127.0.0.1", Machine::Down)]);
    let r = run(&ssh, &t.store(), &plan(&[])).unwrap();
    assert_eq!(entry(&r, "someone@127.0.0.1").outcome, Outcome::Unreachable);
    assert!(r.banner(false).is_none());
}

#[test]
fn a_machine_whose_ssh_shell_is_powershell_is_found_and_enrolled_with_the_same_form() {
    let t = Tmp::new();
    let store = t.store();
    let ssh = FakeSsh::new(vec![("delta", Machine::WinPs { id: "pc-delta", add: AddMode::Ok("事務") }), ("bravo", Machine::Win { id: "pc-bravo", add: AddMode::Ok("加工") })]);
    let mut p = plan(&["delta", "bravo"]);
    p.local = None;
    let r = run(&ssh, &store, &p).unwrap();
    assert_eq!(r.enrolled_hosts(), vec!["pc-delta".to_owned(), "pc-bravo".to_owned()]);
    let calls = ssh.calls.lock().unwrap().clone();
    let add_of = |t: &str| calls.iter().find(|(x, c)| x == t && c.contains("pcclient-add")).map(|(_, c)| c.clone()).unwrap();
    assert!(add_of("delta").starts_with("& \"C:\\Program Files"), "PowerShell の台には & 付き: {}", add_of("delta"));
    assert!(add_of("bravo").starts_with("\"C:\\Program Files"), "cmd の台にはそのまま: {}", add_of("bravo"));
}

#[test]
fn machines_without_a_usable_receiver_are_not_registered() {
    let t = Tmp::new();
    let store = t.store();
    let ssh = FakeSsh::new(vec![("down", Machine::Down), ("linux", Machine::Linux), ("bare", Machine::Bare), ("old", Machine::OldWin)]);
    let mut p = plan(&["down", "linux", "bare", "old", "nowhere"]);
    p.local = None;
    let r = run(&ssh, &store, &p).unwrap();
    assert_eq!(entry(&r, "down").outcome, Outcome::Unreachable);
    assert_eq!(entry(&r, "nowhere").outcome, Outcome::Unreachable, "知らない宛先も通らなかった扱い");
    assert_eq!(entry(&r, "linux").outcome, Outcome::LinuxUnsupported);
    assert_eq!(entry(&r, "bare").outcome, Outcome::NoReceiver);
    assert_eq!(entry(&r, "old").outcome, Outcome::NoReceiver, "label を知らない古い受け口に鍵は作らない");
    assert_eq!(ssh.adds(), 0);
    assert!(store.list().unwrap().is_empty());
    // 自動の帯は黙る・ボタンの時は Linux の知らせを出す
    assert!(r.banner(false).is_none());
    let (m, ok) = r.banner(true).unwrap();
    assert!(m.contains("linux は登録できません（Linux のサーバーはまだ対応していません）") && ok, "{m}");
    assert!(r.lines().iter().any(|l| l.contains("SSH が通りません")));
}

#[test]
fn a_refused_or_broken_add_is_reported_with_a_short_reason_and_nothing_is_written() {
    for (mode, want) in [(AddMode::Refuse, "断りました（コード 1）"), (AddMode::Garbage, "登録データではありません"), (AddMode::Dropped, "途中で切れました")] {
        let t = Tmp::new();
        let store = t.store();
        let ssh = FakeSsh::new(vec![("m", Machine::Win { id: "m-pc", add: mode })]);
        let r = run(&ssh, &store, &plan(&["m"])).unwrap();
        let Outcome::Failed(why) = &entry(&r, "m").outcome else { panic!("{r:?}") };
        assert!(why.contains(want), "{why}");
        assert!(!r.lines().join("").contains("秘密っぽい"), "返事の中身を訳に出さない");
        assert!(store.list().unwrap().is_empty());
        // 起動の自動の回は帯に出さない（記録だけ）・ボタンの回は出す
        assert!(r.banner(false).is_none(), "自動の回は失敗を帯に出さない");
        assert!(r.lines().iter().any(|l| l.contains("登録できません")), "記録には出る");
        let (b, ok) = r.banner(true).unwrap();
        assert!(!ok && b.contains("m は登録できません"), "{b}");
    }
    // 形が違う塊（host がサーバーの形でない）は取り込みが断る
    let t = Tmp::new();
    let bad = FakeBad;
    let r = run(&bad, &t.store(), &plan(&["m"])).unwrap();
    let Outcome::Failed(why) = &entry(&r, "m").outcome else { panic!("{r:?}") };
    assert!(why.contains("取り込めませんでした") && !why.contains(KEY_HEX), "{why}");
}

/// label は通るが、返す塊が壊れている台（鍵は入っているが形が違う）。
struct FakeBad;
impl Ssh for FakeBad {
    fn run(&self, _: &str, cmd: &str) -> SshOut {
        if cmd.ends_with(" label") {
            return out(0, "{\"host\": \"m-pc\", \"label\": \"x\"}\n");
        }
        out(0, &format!("{{\"v\":2,\"kind\":\"pcclient\",\"host\":\"m-pc\",\"key\":\"{KEY_HEX}\"}}\n"))
    }
}

#[test]
fn a_blob_for_another_machine_is_not_imported() {
    let t = Tmp::new();
    let store = t.store();
    store.import(&blob("pc-delta", "事務")).unwrap();
    let before = std::fs::read(store.path()).unwrap();
    // 別の未登録の台の塊／登録済みの台の塊（入れ替えて切ってしまう）
    for other in ["evil-pc", "pc-delta"] {
        let ssh = FakeSsh::new(vec![("m", Machine::Win { id: "m-pc", add: AddMode::OtherHost(other) })]);
        let r = run(&ssh, &store, &plan(&["m"])).unwrap();
        let Outcome::Failed(why) = &entry(&r, "m").outcome else { panic!("{r:?}") };
        assert!(why.contains("別の PC"), "{why}");
        assert!(!format!("{r:?}{}", r.lines().join("")).contains(KEY_HEX));
        assert_eq!(std::fs::read(store.path()).unwrap(), before, "登録に触らない");
        assert!(r.enrolled_hosts().is_empty());
    }
}

#[test]
fn ssh_is_started_with_options_that_a_config_file_cannot_weaken() {
    let a = ssh_args("charlie", "cmd x");
    let pos = |s: &str| a.iter().position(|x| x == s).unwrap_or_else(|| panic!("{s} が無い: {a:?}"));
    for o in ["BatchMode=yes", "ConnectTimeout=5", "StrictHostKeyChecking=yes", "PermitLocalCommand=no", "ClearAllForwardings=yes", "RequestTTY=no"] {
        assert_eq!(a[pos(o) - 1], "-o", "{o}");
    }
    // 宛先は `--` の後ろ（オプションに化けない）・最後は向こうで打つ命令
    assert_eq!(&a[a.len() - 3..], ["--", "charlie", "cmd x"]);
    assert!(pos("--") > pos("RequestTTY=no"));
}

#[test]
fn dry_run_finds_but_neither_makes_a_key_nor_writes() {
    let t = Tmp::new();
    let store = t.store();
    let ssh = FakeSsh::new(vec![("charlie", Machine::Win { id: "pc-charlie", add: AddMode::Ok("自宅") })]);
    let mut p = plan(&["charlie"]);
    p.dry = true;
    let r = run(&ssh, &store, &p).unwrap();
    assert_eq!(entry(&r, "charlie").outcome, Outcome::WouldEnroll { host: "pc-charlie".into() });
    assert_eq!(ssh.adds(), 0);
    assert!(!store.path().exists());
}

#[test]
fn a_machine_the_user_deleted_is_not_re_enrolled_automatically_but_the_button_does() {
    let t = Tmp::new();
    let store = t.store();
    let ssh = FakeSsh::new(vec![("charlie", Machine::Win { id: "pc-charlie", add: AddMode::Ok("自宅") })]);
    let mut p = plan(&["charlie"]);
    p.declined.insert("pc-charlie".to_owned());
    let r = run(&ssh, &store, &p).unwrap();
    assert!(matches!(entry(&r, "charlie").outcome, Outcome::Declined { .. }));
    assert_eq!(ssh.adds(), 0);
    assert!(r.banner(false).is_none());
    p.include_declined = true;
    let r = run(&ssh, &store, &p).unwrap();
    assert!(matches!(entry(&r, "charlie").outcome, Outcome::Enrolled { .. }));
    assert_eq!(r.enrolled_hosts(), vec!["pc-charlie".to_owned()]);
}

#[test]
fn an_unreadable_store_stops_before_any_key_is_made() {
    let t = Tmp::new();
    std::fs::write(t.0.join("pcs.json"), "これは JSON ではない").unwrap();
    let ssh = FakeSsh::new(vec![("charlie", Machine::Win { id: "pc-charlie", add: AddMode::Ok("自宅") })]);
    assert!(run(&ssh, &t.store(), &plan(&["charlie"])).is_err());
    assert!(ssh.calls.lock().unwrap().is_empty());
}

#[test]
fn many_candidates_are_probed_in_parallel_and_keep_their_order() {
    let t = Tmp::new();
    let names: Vec<String> = (0..20).map(|i| format!("m{i}")).collect();
    struct Slow;
    impl Ssh for Slow {
        fn run(&self, _: &str, _: &str) -> SshOut {
            std::thread::sleep(Duration::from_millis(30));
            out(255, "")
        }
    }
    let mut p = plan(&[]);
    p.candidates = names.clone();
    p.local = None;
    let started = Instant::now();
    let r = run(&Slow, &t.store(), &p).unwrap();
    assert_eq!(r.entries.iter().map(|e| e.target.clone()).collect::<Vec<_>>(), names);
    assert!(started.elapsed() < Duration::from_millis(20 * 30), "並べて調べている");
}

// ---------------------------------------------------------------- この PC のサーバー（SSH を使わない）

/// 偽の「この PC のサーバー」。`codes` は命令の名ごとの終わりの番号・打たれた命令を控える。
struct FakeLocal {
    installed: bool,
    /// 網の住所の無い PC（`--pc-addr` の無い `pcclient-add` を断る）。
    no_address: bool,
    codes: Vec<(&'static str, i32)>,
    list: &'static str,
    calls: Mutex<Vec<String>>,
}

impl FakeLocal {
    fn new() -> FakeLocal {
        FakeLocal { installed: true, no_address: false, codes: Vec::new(), list: "", calls: Mutex::new(Vec::new()) }
    }
    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

impl LocalServer for FakeLocal {
    fn installed(&self) -> bool {
        self.installed
    }
    fn run(&self, args: &[&str]) -> SshOut {
        self.calls.lock().unwrap().push(args.join(" "));
        let refused = self.no_address && args[0] == "pcclient-add" && !args.contains(&"--pc-addr");
        let code = if refused { 1 } else { self.codes.iter().find(|(c, _)| *c == args[0]).map_or(0, |(_, n)| *n) };
        let text = match args[0] {
            "label" => "この PC: id=me 名前=me\n{\"host\": \"pc-me\", \"label\": \"me\"}\n".to_owned(),
            "pcclient-add" => format!("{}\n", blob("pc-me", "自宅")),
            "list" => self.list.to_owned(),
            _ => String::new(),
        };
        SshOut { status: SshStatus::Exit(code), stdout: Captured::new(text.into_bytes()) }
    }
}

#[test]
fn connecting_this_pc_makes_one_key_and_a_second_press_makes_none() {
    let tmp = Tmp::new();
    let store = tmp.store();
    let mut server = FakeLocal::new();
    server.list = "tact-x  通し番号=-  Wi-Fi=-  Bluetooth=-  [PC 版]\r\n";   // 本物のサーバーは足した鍵（登録の dev）を一覧に出す
    let r = enroll_local(&server, &store, "tact-pc-me", &HashSet::new()).unwrap();
    assert_eq!(r.enrolled_hosts(), ["pc-me"]);
    assert_eq!(server.calls(), ["label", "pcclient-add --replace tact-pc-me"]);
    assert!(!r.lines().join("\n").contains(KEY_HEX));
    // 2 回目: 鍵を作らない（入れ替えて切らない）
    let r = enroll_local(&server, &store, "tact-pc-me", &HashSet::new()).unwrap();
    assert!(matches!(r.entries[0].outcome, Outcome::Already { .. }), "{:?}", r.entries);
    assert_eq!(server.calls().iter().filter(|c| c.starts_with("pcclient-add")).count(), 1);
    // 本物の置き場にある PC（試しの置き場から）も作らない
    let server = FakeLocal::new();
    let other = Tmp::new();
    enroll_local(&server, &other.store(), "tact-pc-me", &HashSet::from(["pc-me".to_owned()])).unwrap();
    assert_eq!(server.calls(), ["label"]);
}

/// 一覧でこの PC の PC 版を取り消した後は、もう一度「この PC とつなぐ」で作り直せる。一覧が読めない時は作り直さない。
#[test]
fn a_revoked_key_of_this_pc_is_made_again() {
    let tmp = Tmp::new();
    let store = tmp.store();
    let mut server = FakeLocal::new();
    enroll_local(&server, &store, "tact-pc-me", &HashSet::new()).unwrap();
    server.list = "myphone  通し番号=-  Wi-Fi=-  Bluetooth=-\n";   // 取り消した後の一覧
    assert_eq!(key_listed(&server, "tact-x"), Some(false));
    let r = enroll_local(&server, &store, "tact-pc-me", &HashSet::new()).unwrap();
    assert_eq!(r.enrolled_hosts(), ["pc-me"], "{:?}", r.entries);
    assert_eq!(server.calls().iter().filter(|c| c.starts_with("pcclient-add")).count(), 2);
    assert_eq!(store.list().unwrap().len(), 1);
    server.codes = vec![("list", 1)];
    assert_eq!(key_listed(&server, "tact-x"), None);
    let r = enroll_local(&server, &store, "tact-pc-me", &HashSet::new()).unwrap();
    assert!(matches!(r.entries[0].outcome, Outcome::Already { .. }), "{:?}", r.entries);
}

#[test]
fn an_old_or_refusing_server_does_not_register() {
    let tmp = Tmp::new();
    let mut server = FakeLocal::new();
    server.codes = vec![("label", 2)];
    let r = enroll_local(&server, &tmp.store(), "k", &HashSet::new()).unwrap();
    assert_eq!(r.entries[0].outcome, Outcome::NoReceiver);
    assert_eq!(server.calls(), ["label"], "古いサーバーには鍵を作らせない");
    server.codes = vec![("pcclient-add", 1)];
    let r = enroll_local(&server, &tmp.store(), "k", &HashSet::new()).unwrap();
    assert_eq!(r.entries[0].outcome, Outcome::Failed("サーバーがこの PC の登録を受け付けませんでした。サーバーを最新の版に入れ直してから、もう一度押してください".to_owned()), "人が分かる字（番号だけにしない）");
    assert!(tmp.store().list().unwrap().is_empty());
}

#[test]
fn a_pc_without_any_network_address_is_connected_through_itself() {
    let tmp = Tmp::new();
    let mut server = FakeLocal::new();
    server.no_address = true;
    let r = enroll_local(&server, &tmp.store(), "tact-pc-me", &HashSet::new()).unwrap();
    assert_eq!(r.enrolled_hosts(), ["pc-me"]);
    assert_eq!(server.calls()[1..], ["pcclient-add --replace tact-pc-me", "pcclient-add --replace tact-pc-me --pc-addr 127.0.0.1"], "住所のある PC は 1 回目で通る");
}

#[test]
fn the_server_installed_after_the_app_started_is_found_without_a_restart() {
    let tmp = Tmp::new();
    let server = SystemLocal::new(Some(tmp.0.clone()), Duration::from_secs(1));
    assert!(!server.installed() && show_pair_qr(&server) == Qr::NotInstalled);
    std::fs::create_dir_all(tmp.0.join("pc-remote")).unwrap();
    std::fs::write(tmp.0.join("pc-remote").join("pc-remote-cmd.exe"), b"").unwrap();
    assert!(server.installed(), "起動の後に入った exe を使う");
    assert!(!SystemLocal::new(None, Duration::from_secs(1)).installed());
}

#[test]
fn the_qr_request_maps_the_exit_codes_and_phones_are_told_apart_from_pcs() {
    for (code, want) in [(0, Qr::Shown), (1, Qr::NotRunning), (2, Qr::Old), (9, Qr::Failed)] {
        let mut s = FakeLocal::new();
        s.codes = vec![("pair-qr", code)];
        assert_eq!(show_pair_qr(&s), want);
        assert_eq!(s.calls(), ["pair-qr"]);
    }
    let mut s = FakeLocal::new();
    s.installed = false;
    assert_eq!(show_pair_qr(&s), Qr::NotInstalled);
    assert!(!phone_linked(&s) && s.calls().is_empty(), "入っていなければ何も打たない");
    let mut s = FakeLocal::new();
    s.list = "tact-pc-me  serial=-  Wi-Fi=-  Bluetooth=-  [PC 版]\n";
    assert!(!phone_linked(&s), "PC 版の鍵だけ");
    s.list = "tact-pc-me  serial=-  Wi-Fi=-  Bluetooth=-  [PC 版]\nphone1  serial=abc  Wi-Fi=-  Bluetooth=-\n";
    assert!(phone_linked(&s));
}
