//! 登録の塊の取り込みと、鍵・登録の置き場（`<置き場>\pcs.json`）。
//!
//! - 登録の塊＝サーバーの `pc_remote.py pcclient-add <名前>` が出す1行の JSON
//!   `{"v":1,"kind":"pcclient","host":<PC の id>,"label":<短い名前>,"addrs":[住所…],"port":<番号>,"pin":<証明書の値 64桁>,"dev":<端末の名前>,"key":<鍵 64桁>}`。
//!   **証明書の値は塊の中の物だけを使う**（初めての接続で信じて覚える事はしない）。
//! - 置き場の鍵は **Windows の DPAPI（その利用者だけが戻せる暗号・`CRYPTPROTECT_LOCAL_MACHINE` は使わない）で包んだ形**
//!   （`"key": "dpapi1:<base64>"`）。平文の鍵はファイルにもログにも出ない（`Debug` にも出ない）。
//!   DPAPI は同じ利用者の別のプログラムからは戻せてしまう＝持ち出し・別の利用者への守り（害を小さくするのはサーバーの側の接続の知らせと取り消し）。
//! - 包みの「追加の鍵（entropy）」は PC の id と端末の名前から作る固定の字＝他の登録へ包みを付け替えても戻せない（秘密ではない）。
//! - 書き換えは書いて（ディスクへ落として）から入れ替え（途中で止まっても前の物が残る）・書く前の物は `pcs.json.bak` に1つ残す・同じ登録を何度入れても1つ（idempotent）。
//!   本体が壊れていたら `.bak` を読む。登録を消した時は `.bak` も消した後の物にする（消した鍵の包みを残さない）。
//! - **1つの PC（host）に登録は1件**。同じ host の登録を入れると端末の名前が違っても入れ替える（前の版の置き場に同じ host が2件あれば、後ろの物を使う）。

use crate::i18n::{t as tr, tf};
use crate::link::LinkConfig;
use crate::proto::{self, Key};
use crate::tls::{self, Pin};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fmt;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};

/// 包んだ鍵の頭の印（これが無い値は平文かもしれない＝戻さず断る）。
const WRAPPED_PREFIX: &str = "dpapi1:";
/// 置き場の形の版。
const FILE_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreError {
    /// 登録の塊の形が違う（訳の字は固定＝塊の中身は含めない）。
    BadBlob(&'static str),
    /// 置き場のファイルが読めない・形が違う。
    BadFile(&'static str),
    /// 鍵が包んだ形でない（平文が書かれている・壊れた）。
    NotWrapped,
    /// 包めない・戻せない（別の利用者の包み・壊れた包み・entropy 違い）。
    Wrap(String),
    /// 読み書きの失敗。
    Io(String),
    /// `%APPDATA%` が分からない。
    NoAppData,
    /// その PC の登録が無い。
    NotFound,
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::BadBlob(why) => f.write_str(&tf("store.bad_blob", &[("why", why)])),
            StoreError::BadFile(why) => f.write_str(&tf("store.bad_file", &[("why", why)])),
            StoreError::NotWrapped => f.write_str(tr("store.not_wrapped")),
            StoreError::Wrap(why) => f.write_str(&tf("store.wrap", &[("why", why)])),
            StoreError::Io(why) => f.write_str(&tf("store.io", &[("why", why)])),
            StoreError::NoAppData => f.write_str(tr("store.no_appdata")),
            StoreError::NotFound => f.write_str(tr("store.not_found")),
        }
    }
}

impl std::error::Error for StoreError {}

// ---------------------------------------------------------------- 鍵の包み

/// 鍵を包む・戻す担当。本番は `Dpapi`（Windows）。試験は偽の担当で置き場の動きだけを確かめる。
pub trait KeyWrap: Send + Sync {
    fn wrap(&self, plain: &[u8], entropy: &[u8]) -> Result<Vec<u8>, String>;
    fn unwrap(&self, wrapped: &[u8], entropy: &[u8]) -> Result<Vec<u8>, String>;
}

/// DPAPI（`CryptProtectData`／`CryptUnprotectData`）。**利用者の範囲だけ**（`CRYPTPROTECT_LOCAL_MACHINE` を使わない）・画面の確かめウィンドウを出さない。
#[cfg(windows)]
pub struct Dpapi;

/// DPAPI に渡す旗。`CRYPTPROTECT_UI_FORBIDDEN` だけ（`CRYPTPROTECT_LOCAL_MACHINE` は入れない＝別の利用者は戻せない）。
#[cfg(windows)]
pub const PROTECT_FLAGS: u32 = windows::Win32::Security::Cryptography::CRYPTPROTECT_UI_FORBIDDEN;

#[cfg(windows)]
mod dpapi_impl {
    use super::{Dpapi, KeyWrap, PROTECT_FLAGS};
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CryptProtectData, CryptUnprotectData};
    use windows::core::w;

    fn blob(b: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB { cbData: b.len() as u32, pbData: b.as_ptr() as *mut u8 }
    }

    /// 出力の塊を Vec に移し、中身を 0 で潰してから OS の領域を返す。
    unsafe fn take(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
        if out.pbData.is_null() {
            return Vec::new();
        }
        // SAFETY: DPAPI が返した pbData は cbData バイト有効（呼ぶ側 wrap・unwrap の成功の後だけ）。
        let v = unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize) }.to_vec();
        unsafe {
            std::ptr::write_bytes(out.pbData, 0, out.cbData as usize);
            let _ = LocalFree(Some(HLOCAL(out.pbData as *mut core::ffi::c_void)));
        }
        v
    }

    impl KeyWrap for Dpapi {
        fn wrap(&self, plain: &[u8], entropy: &[u8]) -> Result<Vec<u8>, String> {
            let (inb, ent) = (blob(plain), blob(entropy));
            let mut out = CRYPT_INTEGER_BLOB::default();
            // SAFETY: inb・ent は呼び出しの間生きている・out は DPAPI が埋める（take が解く）。
            unsafe {
                CryptProtectData(&inb, w!("own pc-client"), Some(&ent), None, None, PROTECT_FLAGS, &mut out).map_err(|e| format!("CryptProtectData {e}"))?;
                Ok(take(out))
            }
        }

        fn unwrap(&self, wrapped: &[u8], entropy: &[u8]) -> Result<Vec<u8>, String> {
            let (inb, ent) = (blob(wrapped), blob(entropy));
            let mut out = CRYPT_INTEGER_BLOB::default();
            // SAFETY: 同上。説明の字は受け取らない（None）。
            unsafe {
                CryptUnprotectData(&inb, None, Some(&ent), None, None, PROTECT_FLAGS, &mut out).map_err(|e| format!("CryptUnprotectData {e}"))?;
                Ok(take(out))
            }
        }
    }
}

fn entropy_of(host: &str, dev: &str) -> Vec<u8> {
    format!("own/pc-client/key/v1/{host}/{dev}").into_bytes()
}

// ---------------------------------------------------------------- 登録の塊

/// 登録の塊（形を確かめた後）。鍵は `Debug` に出さない。
pub struct Registration {
    pub host: String,
    pub label: String,
    pub addrs: Vec<String>,
    pub port: u16,
    pub pin: Pin,
    pub dev: String,
    key: Key,
}

impl fmt::Debug for Registration {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Registration").field("host", &self.host).field("dev", &self.dev).field("key", &"<隠す>").finish_non_exhaustive()
    }
}

/// 住所として受ける形。IPv4 の字は私的な住所・Tailscale の帯・`127.0.0.1`（Wa-Ai を動かしている台自身のサーバー＝USB の道）だけ。それ以外は名前（Tailscale の名前等・`[A-Za-z0-9.-]` で
/// 始まりと終わりが英数字・253 字まで）。値の固定があるので、住所の許しは守りではない（違う相手なら握手で断る）。
fn addr_ok(s: &str) -> bool {
    if let Ok(ip) = s.parse::<Ipv4Addr>() {
        return proto::is_lan(ip) || proto::is_tailnet(ip) || ip == Ipv4Addr::LOCALHOST;
    }
    let b = s.as_bytes();
    !b.is_empty()
        && b.len() <= 253
        && b[0].is_ascii_alphanumeric()
        && b[b.len() - 1].is_ascii_alphanumeric()
        && b.iter().all(|c| c.is_ascii_alphanumeric() || *c == b'.' || *c == b'-')
}

impl Registration {
    /// 1行の JSON の登録の塊を読む。形が違えば訳（固定の字）。
    pub fn parse(blob: &str) -> Result<Registration, StoreError> {
        let v: Value = serde_json::from_str(blob.trim()).map_err(|_| StoreError::BadBlob(tr("store.b_json")))?;
        let o = v.as_object().ok_or(StoreError::BadBlob(tr("store.b_object")))?;
        if o.get("v").and_then(Value::as_u64) != Some(1) {
            return Err(StoreError::BadBlob(tr("store.b_version")));
        }
        if o.get("kind").and_then(Value::as_str) != Some("pcclient") {
            return Err(StoreError::BadBlob(tr("store.b_kind")));
        }
        let s = |k: &str| o.get(k).and_then(Value::as_str);
        let host = s("host").filter(|h| proto::valid_host_id(h)).ok_or(StoreError::BadBlob("host"))?.to_string();
        let dev = s("dev").filter(|d| proto::valid_dev(d)).ok_or(StoreError::BadBlob("dev"))?.to_string();
        let label = s("label").filter(|l| proto::valid_label(l)).map(str::to_string).unwrap_or_else(|| host.chars().take(4).collect());
        let port = match o.get("port") {
            None => proto::PORT,
            Some(p) => p.as_u64().filter(|n| (1..=65535).contains(n)).ok_or(StoreError::BadBlob("port"))? as u16,
        };
        let addrs: Vec<String> = o
            .get("addrs")
            .and_then(Value::as_array)
            .map(|a| a.iter().map(|x| x.as_str().filter(|x| addr_ok(x)).map(str::to_string)).collect::<Option<Vec<_>>>())
            .ok_or(StoreError::BadBlob("addrs"))?
            .ok_or(StoreError::BadBlob(tr("store.b_addrs_shape")))?;
        if addrs.is_empty() || addrs.len() > 4 {
            return Err(StoreError::BadBlob(tr("store.b_addrs_count")));
        }
        let pin = tls::parse_pin(s("pin").ok_or(StoreError::BadBlob("pin"))?).map_err(|_| StoreError::BadBlob(tr("store.b_pin_shape")))?;
        let key = proto::parse_key(s("key").ok_or(StoreError::BadBlob("key"))?).ok_or(StoreError::BadBlob(tr("store.b_key_shape")))?;
        Ok(Registration { host, label, addrs, port, pin, dev, key })
    }
}

// ---------------------------------------------------------------- 置き場

#[derive(Serialize, Deserialize)]
struct File {
    v: u32,
    pcs: Vec<Rec>,
}

/// ファイルの1件（鍵は包んだ形）。
#[derive(Serialize, Deserialize, Clone)]
struct Rec {
    host: String,
    label: String,
    addrs: Vec<String>,
    port: u16,
    /// 証明書の値（16進64桁・秘密ではない）。
    pin: String,
    dev: String,
    /// `dpapi1:<base64>`。
    key: String,
}

/// 一覧に出す物（鍵を含まない）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PcInfo {
    pub host: String,
    pub label: String,
    pub addrs: Vec<String>,
    pub port: u16,
    pub pin: Pin,
    pub dev: String,
}

/// 鍵まで戻した1件（つなぐ時だけ作る）。`Debug` に鍵を出さない。
pub struct PcSecret {
    pub info: PcInfo,
    key: Key,
}

impl fmt::Debug for PcSecret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PcSecret").field("info", &self.info).field("key", &"<隠す>").finish()
    }
}

impl PcSecret {
    /// つなぎの設定（住所は `ip:番号`・番号が既定ならそのまま ip）。
    pub fn link_config(&self) -> LinkConfig {
        let addrs = self.info.addrs.iter().map(|a| if self.info.port == proto::PORT { a.clone() } else { format!("{a}:{}", self.info.port) }).collect();
        LinkConfig::new(&self.info.dev, self.key, self.info.pin, addrs)
    }

    /// 動かしている台（`own_id`＝この PC の名前から作ったサーバーの id）自身のサーバーなら、`127.0.0.1` を先頭に足す。
    /// サーバーは同じ PC の網の住所から網の口へ来た接続を断る（サーバーの`self`）＝自分の台へは網の住所では入れない。
    pub fn link_config_on(&self, own_id: Option<&str>) -> LinkConfig {
        let mut cfg = self.link_config();
        if own_id == Some(self.info.host.as_str()) {
            let lo = if self.info.port == proto::PORT { "127.0.0.1".to_owned() } else { format!("127.0.0.1:{}", self.info.port) };
            cfg.addrs.retain(|a| a != &lo);
            cfg.addrs.insert(0, lo);
        }
        cfg
    }
}

impl PcInfo {
    fn of(r: &Rec) -> Result<PcInfo, StoreError> {
        Ok(PcInfo {
            host: r.host.clone(),
            label: r.label.clone(),
            addrs: r.addrs.clone(),
            port: r.port,
            pin: tls::parse_pin(&r.pin).map_err(|_| StoreError::BadFile("pin"))?,
            dev: r.dev.clone(),
        })
    }
}

/// 書く時の `.bak` の扱い。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Bak {
    /// 書く前の物を残す。
    Previous,
    /// 書いた後の物にする。
    Current,
}

/// 鍵と登録の置き場。
pub struct PcStore {
    path: PathBuf,
    wrap: Box<dyn KeyWrap>,
}

impl PcStore {
    /// 自分用の置き場: `<置き場>\pcs.json` ・DPAPI。自分用の取り込みの exe（`tact-import`）だけが使う。
    /// 画面のアプリは組みの種類（flavor）で決まる置き場の `open_default_in` を使う（app の `consts::data_dir`）。
    #[cfg(windows)]
    pub fn open_default() -> Result<PcStore, StoreError> {
        let base = std::env::var_os("APPDATA").filter(|v| !v.is_empty()).ok_or(StoreError::NoAppData)?;
        Ok(PcStore::open_default_in(&Path::new(&base).join("own").join("tact")))
    }

    /// 置き場のフォルダ `dir` の `pcs.json` ・DPAPI。
    #[cfg(windows)]
    pub fn open_default_in(dir: &Path) -> PcStore {
        PcStore::open(dir.join("pcs.json"), Box::new(Dpapi))
    }

    /// 道と包む担当を指す（試験・別の置き場）。
    pub fn open(path: PathBuf, wrap: Box<dyn KeyWrap>) -> PcStore {
        PcStore { path, wrap }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn bak_path(&self) -> PathBuf {
        self.path.with_extension("json.bak")
    }

    /// 1つのファイルを読む。無ければ `None`。形が違えば `BadFile`。
    fn read_file(path: &Path) -> Result<Option<File>, StoreError> {
        match std::fs::read(path) {
            Ok(b) => {
                let f: File = serde_json::from_slice(&b).map_err(|_| StoreError::BadFile("JSON"))?;
                if f.v != FILE_VERSION {
                    return Err(StoreError::BadFile(tr("store.f_version")));
                }
                Ok(Some(f))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(StoreError::Io(e.kind().to_string())),
        }
    }

    /// 置き場を読む。本体が壊れていて（JSON として読めない）`.bak` が読めれば `.bak` を使う。
    /// 同じ host が2件あれば後ろの物だけ残す（1つの PC に登録は1件）。
    fn read(&self) -> Result<File, StoreError> {
        let mut f = match Self::read_file(&self.path) {
            Ok(Some(f)) => f,
            Ok(None) => File { v: FILE_VERSION, pcs: vec![] },
            Err(StoreError::BadFile("JSON")) => match Self::read_file(&self.bak_path()) {
                Ok(Some(f)) => f,
                _ => return Err(StoreError::BadFile("JSON")),
            },
            Err(e) => return Err(e),
        };
        let all = std::mem::take(&mut f.pcs);
        for (i, r) in all.iter().enumerate() {
            if !all[i + 1..].iter().any(|later| later.host == r.host) {
                f.pcs.push(r.clone());
            }
        }
        Ok(f)
    }

    /// 書いて（ディスクへ落として）から入れ替える。`bak` が `Previous` なら書く前の物を `.bak` に1つ残す（壊れた本体は写さない）・
    /// `Current` なら入れ替えた後の物を `.bak` にする（登録を消した時に、消した鍵の包みを `.bak` に残さない）。
    fn write(&self, f: &File, bak: Bak) -> Result<(), StoreError> {
        use std::io::Write;
        let io = |e: std::io::Error| StoreError::Io(e.kind().to_string());
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir).map_err(io)?;
        }
        let tmp = self.path.with_extension("json.tmp");
        let bytes = serde_json::to_vec_pretty(f).map_err(|_| StoreError::BadFile(tr("store.f_write")))?;
        {
            let mut t = std::fs::File::create(&tmp).map_err(io)?;
            t.write_all(&bytes).map_err(io)?;
            t.sync_all().map_err(io)?;
        }
        if bak == Bak::Previous && matches!(Self::read_file(&self.path), Ok(Some(_))) {
            std::fs::copy(&self.path, self.bak_path()).map_err(io)?;
        }
        std::fs::rename(&tmp, &self.path).map_err(io)?;
        if bak == Bak::Current {
            std::fs::copy(&self.path, self.bak_path()).map_err(io)?;
        }
        Ok(())
    }

    /// 登録の塊を取り込む。同じ PC の id があれば（端末の名前が違っても）入れ替える（同じ塊を何度入れても1件）。
    pub fn import(&self, blob: &str) -> Result<PcInfo, StoreError> {
        let reg = Registration::parse(blob)?;
        let wrapped = self.wrap.wrap(&reg.key, &entropy_of(&reg.host, &reg.dev)).map_err(StoreError::Wrap)?;
        let rec = Rec {
            host: reg.host.clone(),
            label: reg.label.clone(),
            addrs: reg.addrs.clone(),
            port: reg.port,
            pin: proto::hex(&reg.pin),
            dev: reg.dev.clone(),
            key: format!("{WRAPPED_PREFIX}{}", base64::Engine::encode(&base64::engine::general_purpose::STANDARD, wrapped)),
        };
        let mut f = self.read()?;
        match f.pcs.iter_mut().find(|r| r.host == rec.host) {
            Some(old) => *old = rec.clone(),
            None => f.pcs.push(rec.clone()),
        }
        self.write(&f, Bak::Previous)?;
        PcInfo::of(&rec)
    }

    /// 登録の一覧（鍵は戻さない）。
    pub fn list(&self) -> Result<Vec<PcInfo>, StoreError> {
        self.read()?.pcs.iter().map(PcInfo::of).collect()
    }

    /// その PC の登録を鍵まで戻す。包みが戻せなければ `Wrap`（別の利用者の包み・壊れた包み）。
    pub fn load(&self, host: &str) -> Result<PcSecret, StoreError> {
        let f = self.read()?;
        let r = f.pcs.iter().find(|r| r.host == host).ok_or(StoreError::NotFound)?;
        let b64 = r.key.strip_prefix(WRAPPED_PREFIX).ok_or(StoreError::NotWrapped)?;
        let wrapped = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, b64).map_err(|_| StoreError::NotWrapped)?;
        let plain = self.wrap.unwrap(&wrapped, &entropy_of(&r.host, &r.dev)).map_err(StoreError::Wrap)?;
        let key: Key = plain.as_slice().try_into().map_err(|_| StoreError::Wrap(tr("store.w_key_len").into()))?;
        Ok(PcSecret { info: PcInfo::of(r)?, key })
    }

    /// その PC の登録を消す（無ければ何もしない・消したら true）。
    pub fn remove(&self, host: &str) -> Result<bool, StoreError> {
        let mut f = self.read()?;
        let n = f.pcs.len();
        f.pcs.retain(|r| r.host != host);
        if f.pcs.len() == n {
            return Ok(false);
        }
        self.write(&f, Bak::Current)?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests;
