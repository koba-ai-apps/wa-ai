use super::*;
use sha2::{Digest, Sha256};
use std::sync::atomic::{AtomicU32, Ordering};

const PIN_HEX: &str = "ab00ab00ab00ab00ab00ab00ab00ab00ab00ab00ab00ab00ab00ab00ab00ab00";

fn key_hex(b: u8) -> String {
    proto::hex(&[b; 32])
}

fn blob_with(host: &str, dev: &str, key: &str) -> String {
    format!(
        r#"{{"v":1,"kind":"pcclient","host":"{host}","label":"開発","addrs":["10.0.41.22","100.64.0.102"],"port":18777,"pin":"{PIN_HEX}","dev":"{dev}","key":"{key}"}}"#
    )
}

fn blob() -> String {
    blob_with("pc-alpha", "pc-alpha", &key_hex(7))
}

/// 試験用の一時の置き場（終われば消す）。
struct Tmp(PathBuf);

impl Tmp {
    fn new() -> Tmp {
        static N: AtomicU32 = AtomicU32::new(0);
        let p = std::env::temp_dir().join(format!("pc-client-store-test-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        std::fs::create_dir_all(&p).unwrap();
        Tmp(p)
    }

    fn file(&self) -> PathBuf {
        self.0.join("own").join("tact").join("pcs.json")
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// 置き場の動きだけを見る偽の包み（頭に entropy の印を付けて字を変える）。DPAPI の本物は下の `dpapi` の試験。
struct Fake;

impl KeyWrap for Fake {
    fn wrap(&self, plain: &[u8], entropy: &[u8]) -> Result<Vec<u8>, String> {
        let mut v = Sha256::digest(entropy)[..8].to_vec();
        v.extend(plain.iter().map(|b| b ^ 0x5a));
        Ok(v)
    }

    fn unwrap(&self, wrapped: &[u8], entropy: &[u8]) -> Result<Vec<u8>, String> {
        if wrapped.len() < 8 || wrapped[..8] != Sha256::digest(entropy)[..8] {
            return Err("entropy が違う".into());
        }
        Ok(wrapped[8..].iter().map(|b| b ^ 0x5a).collect())
    }
}

fn store(t: &Tmp) -> PcStore {
    PcStore::open(t.file(), Box::new(Fake))
}

// ---------------------------------------------------------------- 登録の塊

#[test]
fn blob_parses_and_rejects_bad_shapes() {
    let r = Registration::parse(&blob()).unwrap();
    assert_eq!((r.host.as_str(), r.dev.as_str(), r.label.as_str(), r.port), ("pc-alpha", "pc-alpha", "開発", 18777));
    assert_eq!(r.addrs, ["10.0.41.22", "100.64.0.102"]);
    assert_eq!(proto::hex(&r.pin), PIN_HEX);
    assert!(!format!("{r:?}").contains(&key_hex(7)), "Debug に鍵を出さない");

    let good = blob();
    let k7 = key_hex(7);
    for (what, bad) in [
        ("版", good.replace(r#""v":1"#, r#""v":2"#)),
        ("kind", good.replace("pcclient", "phone")),
        ("鍵が短い", good.replace(&k7, &k7[..62])),
        ("鍵が16進でない", good.replace(&k7, &"zz".repeat(32))),
        ("値が短い", good.replace(PIN_HEX, &PIN_HEX[..60])),
        ("住所が外の網", good.replace("10.0.41.22", "8.8.8.8")),
        ("住所の字が違う", good.replace("10.0.41.22", "exa mple.com")),
        ("住所が空", good.replace(r#"["10.0.41.22","100.64.0.102"]"#, "[]")),
        ("番号 0", good.replace("18777", "0")),
        ("番号が大きい", good.replace("18777", "70000")),
        ("PC の id", good.replace(r#""host":"pc-alpha""#, r#""host":"Omni X""#)),
        ("端末の名前", good.replace(r#""dev":"pc-alpha""#, r#""dev":"BAD NAME""#)),
        ("JSON でない", "not json".into()),
        ("配列", "[1]".into()),
    ] {
        assert!(matches!(Registration::parse(&bad), Err(StoreError::BadBlob(_))), "{what}");
    }
    // 名前が形に合わなければ id の頭 4 字・番号が無ければ既定
    let r = Registration::parse(&good.replace(r#""label":"開発","#, "").replace(r#""port":18777,"#, "")).unwrap();
    assert_eq!((r.label.as_str(), r.port), ("pc-a", proto::PORT));
    // 訳の字に塊の中身（鍵）を含めない
    let e = Registration::parse(&good.replace(r#""v":1"#, r#""v":2"#)).unwrap_err();
    assert!(!e.to_string().contains(&k7));
}

// ---------------------------------------------------------------- 置き場

#[test]
fn import_writes_wrapped_key_only_and_loads_back() {
    let t = Tmp::new();
    let s = store(&t);
    assert_eq!(s.list().unwrap(), vec![], "無ければ空");
    let info = s.import(&blob()).unwrap();
    assert_eq!((info.host.as_str(), info.dev.as_str(), info.port), ("pc-alpha", "pc-alpha", 18777));

    // ファイルに平文の鍵が出ない・包んだ形の印がある・証明書の値は出る（秘密ではない）
    let text = std::fs::read_to_string(t.file()).unwrap();
    assert!(!text.contains(&key_hex(7)), "平文の鍵がファイルにある");
    assert!(text.contains(r#""key": "dpapi1:"#), "{text}");
    assert!(text.contains(PIN_HEX));

    let sec = s.load("pc-alpha").unwrap();
    assert_eq!(sec.key, [7u8; 32]);
    assert!(!format!("{sec:?}").contains(&key_hex(7)), "Debug に鍵を出さない");
    let cfg = sec.link_config();
    assert_eq!((cfg.dev.as_str(), cfg.key, cfg.pin), ("pc-alpha", [7u8; 32], info.pin));
    assert_eq!(cfg.addrs, ["10.0.41.22", "100.64.0.102"], "既定の番号は住所だけ");
    assert!(matches!(s.load("nothere"), Err(StoreError::NotFound)));
}

#[test]
fn link_config_adds_port_when_not_default() {
    let t = Tmp::new();
    let s = store(&t);
    s.import(&blob().replace("18777", "28777")).unwrap();
    assert_eq!(s.load("pc-alpha").unwrap().link_config().addrs, ["10.0.41.22:28777", "100.64.0.102:28777"]);
}

#[test]
fn own_pc_is_reached_by_loopback_first() {
    // サーバーは同じ PC の網の住所から網の口へ来た接続を self で断る＝自分の台は 127.0.0.1 を先に
    let t = Tmp::new();
    let s = store(&t);
    s.import(&blob()).unwrap();
    let sec = s.load("pc-alpha").unwrap();
    assert_eq!(sec.link_config_on(Some("pc-alpha")).addrs, ["127.0.0.1", "10.0.41.22", "100.64.0.102"]);
    assert_eq!(sec.link_config_on(Some("pc-charlie")).addrs, ["10.0.41.22", "100.64.0.102"], "別の台は今まで通り");
    assert_eq!(sec.link_config_on(None).addrs, ["10.0.41.22", "100.64.0.102"], "名前が分からなければ今まで通り");
    let t2 = Tmp::new();
    let s2 = store(&t2);
    s2.import(&blob().replace("18777", "28777")).unwrap();
    assert_eq!(s2.load("pc-alpha").unwrap().link_config_on(Some("pc-alpha")).addrs, ["127.0.0.1:28777", "10.0.41.22:28777", "100.64.0.102:28777"], "番号も付ける");
}

#[test]
fn import_is_idempotent_replaces_same_pc_and_keeps_backup() {
    let t = Tmp::new();
    let s = store(&t);
    s.import(&blob()).unwrap();
    s.import(&blob()).unwrap();
    assert_eq!(s.list().unwrap().len(), 1, "同じ塊を2回入れても1件");
    assert!(!t.file().with_extension("json.tmp").exists(), "途中の物を残さない");
    assert!(t.file().with_extension("json.bak").exists(), "書く前の物を残す");
    // 同じ PC・同じ端末の名前の別の鍵＝入れ替え
    s.import(&blob_with("pc-alpha", "pc-alpha", &key_hex(9))).unwrap();
    assert_eq!(s.list().unwrap().len(), 1);
    assert_eq!(s.load("pc-alpha").unwrap().key, [9u8; 32]);
    // 別の PC は別の1件
    s.import(&blob_with("bravo", "pc-bravo", &key_hex(5))).unwrap();
    assert_eq!(s.list().unwrap().len(), 2);
    assert_eq!(s.load("bravo").unwrap().key, [5u8; 32]);
    assert_eq!(s.load("pc-alpha").unwrap().key, [9u8; 32]);
    // 消す
    assert!(s.remove("bravo").unwrap());
    assert!(!s.remove("bravo").unwrap(), "二度目は何もしない");
    assert_eq!(s.list().unwrap().len(), 1);
}

#[test]
fn bad_blob_leaves_store_untouched() {
    let t = Tmp::new();
    let s = store(&t);
    s.import(&blob()).unwrap();
    let before = std::fs::read(t.file()).unwrap();
    assert!(s.import("{}").is_err());
    assert_eq!(std::fs::read(t.file()).unwrap(), before, "断った時は書き換えない");
}

#[test]
fn plain_key_in_file_is_refused_and_wraps_are_bound_to_their_record() {
    let t = Tmp::new();
    let s = store(&t);
    s.import(&blob_with("pc-alpha", "pc-alpha", &key_hex(1))).unwrap();
    s.import(&blob_with("bravo", "pc-bravo", &key_hex(2))).unwrap();
    let text = std::fs::read_to_string(t.file()).unwrap();
    let mut v: Value = serde_json::from_str(&text).unwrap();

    // 平文の鍵（包んでいない）は戻さない
    let mut plain = v.clone();
    plain["pcs"][0]["key"] = Value::String(key_hex(1));
    std::fs::write(t.file(), plain.to_string()).unwrap();
    assert!(matches!(s.load("pc-alpha"), Err(StoreError::NotWrapped)));

    // 包みを別の登録へ付け替えても戻せない（entropy が PC の id と端末の名前から作られる）
    let (a, b) = (v["pcs"][0]["key"].clone(), v["pcs"][1]["key"].clone());
    v["pcs"][0]["key"] = b;
    v["pcs"][1]["key"] = a;
    std::fs::write(t.file(), v.to_string()).unwrap();
    assert!(matches!(s.load("pc-alpha"), Err(StoreError::Wrap(_))));
    assert!(matches!(s.load("bravo"), Err(StoreError::Wrap(_))));

    // 壊れたファイル・知らない版（.bak があれば本体の代わりに読む＝ここでは先に .bak を除く）
    let _ = std::fs::remove_file(t.file().with_extension("json.bak"));
    std::fs::write(t.file(), "{ broken").unwrap();
    assert!(matches!(s.list(), Err(StoreError::BadFile(_))));
    std::fs::write(t.file(), r#"{"v":99,"pcs":[]}"#).unwrap();
    assert!(matches!(s.list(), Err(StoreError::BadFile(_))));
}

// ---------------------------------------------------------------- DPAPI（本物・この Windows の利用者）

#[cfg(windows)]
mod dpapi {
    use super::*;
    use windows::Win32::Security::Cryptography::{CRYPTPROTECT_LOCAL_MACHINE, CRYPTPROTECT_UI_FORBIDDEN};

    #[test]
    fn wraps_and_unwraps_for_this_user_only() {
        // 旗: 画面の確かめウィンドウを出さない＋「この機械」の範囲にしない（＝別の利用者は戻せない）
        assert_eq!(PROTECT_FLAGS & CRYPTPROTECT_LOCAL_MACHINE, 0, "利用者の範囲だけ（LOCAL_MACHINE を使わない）");
        assert_eq!(PROTECT_FLAGS & CRYPTPROTECT_UI_FORBIDDEN, CRYPTPROTECT_UI_FORBIDDEN);

        let plain = [0x42u8; 32];
        let wrapped = Dpapi.wrap(&plain, b"entropy-1").unwrap();
        assert!(wrapped.len() > 32);
        assert!(!wrapped.windows(32).any(|w| w == plain), "包みの中に平文が見えない");
        assert_eq!(Dpapi.unwrap(&wrapped, b"entropy-1").unwrap(), plain);
        // 包むたびに違う字になる（同じ鍵でも）
        assert_ne!(Dpapi.wrap(&plain, b"entropy-1").unwrap(), wrapped);
        // 追加の鍵が違えば戻せない・壊れた包みは戻せない
        assert!(Dpapi.unwrap(&wrapped, b"entropy-2").is_err());
        let mut bad = wrapped.clone();
        let mid = bad.len() / 2;
        bad[mid] ^= 0xff;
        assert!(Dpapi.unwrap(&bad, b"entropy-1").is_err());
        assert!(Dpapi.unwrap(&[1, 2, 3], b"entropy-1").is_err());
    }

    #[test]
    fn store_with_real_dpapi_round_trips() {
        let t = Tmp::new();
        let s = PcStore::open(t.file(), Box::new(Dpapi));
        s.import(&blob()).unwrap();
        let text = std::fs::read_to_string(t.file()).unwrap();
        assert!(!text.contains(&key_hex(7)));
        assert!(text.contains("dpapi1:"));
        assert_eq!(s.load("pc-alpha").unwrap().key, [7u8; 32]);
        // 別の登録の entropy では戻らない（同じ置き場を Fake で開いても包みの形が違う）
        let wrong = PcStore::open(t.file(), Box::new(Fake));
        assert!(wrong.load("pc-alpha").is_err());
    }
}

// ---------------------------------------------------------------- （R2）

/// R2: 1つの PC（host）に登録は 1 件。端末の名前が違っても同じ host なら入れ替える（load が古い鍵を使わない）。
#[test]
fn same_host_with_other_dev_replaces_the_old_registration() {
    let t = Tmp::new();
    let s = store(&t);
    s.import(&blob_with("pc-alpha", "pc-alpha", &key_hex(1))).unwrap();
    s.import(&blob_with("pc-alpha", "tact-2", &key_hex(2))).unwrap();
    let list = s.list().unwrap();
    assert_eq!(list.len(), 1, "同じ host は 1 件: {list:?}");
    assert_eq!(list[0].dev, "tact-2");
    let sec = s.load("pc-alpha").unwrap();
    assert_eq!((sec.key, sec.info.dev.as_str()), ([2u8; 32], "tact-2"), "新しい鍵を返す");
    assert!(s.remove("pc-alpha").unwrap());
    assert!(s.list().unwrap().is_empty());
}

/// R2: 前の版が書いた「同じ host・違う dev の 2 件」がファイルに残っていても、新しい方（後ろ）だけを見せる。
#[test]
fn legacy_duplicate_hosts_in_file_resolve_to_the_newer_one() {
    let (t1, t2) = (Tmp::new(), Tmp::new());
    store(&t1).import(&blob_with("pc-alpha", "dev-old", &key_hex(1))).unwrap();
    store(&t2).import(&blob_with("pc-alpha", "dev-new", &key_hex(2))).unwrap();
    let mut a: Value = serde_json::from_slice(&std::fs::read(t1.file()).unwrap()).unwrap();
    let b: Value = serde_json::from_slice(&std::fs::read(t2.file()).unwrap()).unwrap();
    a["pcs"].as_array_mut().unwrap().push(b["pcs"][0].clone());
    std::fs::write(t1.file(), a.to_string()).unwrap();
    let s = store(&t1);
    assert_eq!(s.list().unwrap().len(), 1);
    assert_eq!(s.load("pc-alpha").unwrap().key, [2u8; 32]);
}

/// M9: 本体が壊れていたら .bak を読む。
#[test]
fn broken_main_file_falls_back_to_bak() {
    let t = Tmp::new();
    let s = store(&t);
    s.import(&blob_with("pc-alpha", "pc-alpha", &key_hex(1))).unwrap();
    s.import(&blob_with("bravo", "pc-bravo", &key_hex(2))).unwrap(); // .bak は 1 件だけの時の物
    std::fs::write(t.file(), "{ broken").unwrap();
    let list = s.list().unwrap();
    assert_eq!(list.len(), 1, ".bak の中身: {list:?}");
    assert_eq!(s.load("pc-alpha").unwrap().key, [1u8; 32]);
    // 壊れた本体を .bak へ写して潰さない（次の書き込みで）
    s.import(&blob_with("bravo", "pc-bravo", &key_hex(3))).unwrap();
    assert_eq!(s.list().unwrap().len(), 2);
    assert_eq!(std::fs::read(t.file().with_extension("json.bak")).unwrap().starts_with(b"{ broken"), false, "壊れた本体を .bak にしない");
}

/// M9: 消した時は .bak からも消える（消した鍵の包みが残らない）。
#[test]
fn remove_also_drops_the_record_from_bak() {
    let t = Tmp::new();
    let s = store(&t);
    s.import(&blob_with("pc-alpha", "pc-alpha", &key_hex(1))).unwrap();
    s.import(&blob_with("bravo", "pc-bravo", &key_hex(2))).unwrap();
    let bak = t.file().with_extension("json.bak");
    assert!(std::fs::read_to_string(&bak).unwrap().contains("pc-alpha"));
    assert!(s.remove("pc-alpha").unwrap());
    let after = std::fs::read_to_string(&bak).unwrap_or_default();
    assert!(!after.contains("pc-alpha"), ".bak に消した登録が残る: {after}");
    // 壊れても消した物は戻らない
    std::fs::write(t.file(), "{ broken").unwrap();
    assert!(matches!(s.load("pc-alpha"), Err(StoreError::NotFound)));
}

/// M11: 住所に名前も受ける（Tailscale の名前等）。形の外は断る。
#[test]
fn addresses_accept_host_names_but_not_junk() {
    let good = blob();
    let with = |a: &str| good.replace("10.0.41.22", a);
    for ok in ["pc-1.tailnet.example.net", "server-a", "a", "x.y-z.0", "127.0.0.1"] {
        let r = Registration::parse(&with(ok)).unwrap_or_else(|e| panic!("{ok}: {e}"));
        assert_eq!(r.addrs[0], ok);
    }
    let long = format!("{}.com", "a".repeat(250));
    for bad in ["-bad.example", "bad.example-", ".lead", "trail.", "a b", "a_b", "a/b", "名前", "a:1", "8.8.8.8", "127.0.0.2", "0.0.0.0", "", &long] {
        assert!(matches!(Registration::parse(&with(bad)), Err(StoreError::BadBlob(_))), "{bad:?}");
    }
    assert!(Registration::parse(&with(&"a".repeat(253))).is_ok(), "253 字まで");
}
