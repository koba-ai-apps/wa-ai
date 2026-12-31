//! 組みの種類（flavor）で変わる値を1か所に集めた物。組みの種類は `build.rs` が環境変数 `TACT_FLAVOR`（`own`／`public`）から決める。
//! - 自分用（`own`）: 値は今までの直書きと同じ（トーストの名前・単一起動の排他の名前・置き場 `<置き場>`）。
//! - 公開版（`public`）: トーストの名前 `io.github.kobaaiapps.waai`（公開版は全アプリ共通の形 `io.github.kobaaiapps.<アプリ名>`）・排他の名前 `Local\waai`・置き場はサーバー `pcr_defaults.os_data_dir` と同じ所
//!   （Windows `~/.waai`＝ホーム直下〈AppData の下は Claude のアプリ〈MSIX〉の書き込みの振り替えで見えなくなる〉・macOS `~/Library/Application Support/WaAi`・Linux `~/.config/waai`）。
//!   段1b-1: 自動起動の値名（Run の鍵の中の名前）とトーストの表示名も組みの種類で決める（自分用は今まで通り `Wa-Ai`・公開版は `WaAi`・`Wa-Ai`）。
//!
//! 置き場の道は `data_dir()` だけが作る（各 store は `settings.json` の隣に置く `path_beside` で決まる）。
//! 2通りの値の表は、どちらの組みでも試験できるように両方の定数を持つ（`OWN`・`PUBLIC`）。

use std::ffi::OsString;
use std::path::PathBuf;

/// 組みの種類ごとの値の表。
pub struct Flavor {
    /// 組みの種類の名前（`build.rs` の `TACT_FLAVOR` と同じ）。
    pub name: &'static str,
    /// トーストの名前（AppUserModelID）。
    pub aumid: &'static str,
    /// 単一起動の排他の名前（`Local\` ＝同じ利用者のセッションの中だけ）。
    pub mutex_name: &'static str,
    /// 起動で自動で立ち上げる登録（HKCU の Run）の値の名前。
    pub autostart_value: &'static str,
    /// トーストの表示名（HKCU の AppUserModelId の `DisplayName`）。
    pub toast_display: &'static str,
    /// サーバーに作る連携キーの名前の頭（`<頭>-<PC の名前>`）。組みの種類ごとに分ける＝同じ PC の別の組みの鍵を入れ替えて切らない。
    pub key_prefix: &'static str,
    /// サーバーのインストーラーのファイル名の頭（画面の案内に出す・公開版は Releases のファイル名）。
    pub server_installer: &'static str,
}

/// 自分用の値（今までの直書きと同じ）。
pub const OWN: Flavor = Flavor { name: "own", aumid: "own.tact", mutex_name: "Local\\own-tact", autostart_value: "Wa-Ai", toast_display: "Wa-Ai", key_prefix: "tact", server_installer: "pc-remote-setup" };
/// 公開版の値（トーストの名前は仮・見せる名前は Wa-Ai・中の識別子はハイフンなしの WaAi）。
pub const PUBLIC: Flavor = Flavor { name: "public", aumid: "io.github.kobaaiapps.waai", mutex_name: "Local\\waai", autostart_value: "WaAi", toast_display: "Wa-Ai", key_prefix: "waai", server_installer: "waai-receiver-setup" };

/// この組みの値。
#[cfg(flavor = "own")]
pub const CURRENT: Flavor = OWN;
/// この組みの値。
#[cfg(flavor = "public")]
pub const CURRENT: Flavor = PUBLIC;

/// トーストの名前（AppUserModelID）。
pub const AUMID: &str = CURRENT.aumid;
/// 単一起動の排他の名前。
pub const MUTEX_NAME: &str = CURRENT.mutex_name;
/// 起動で自動で立ち上げる登録（HKCU の Run）の値の名前。
pub const AUTOSTART_VALUE: &str = CURRENT.autostart_value;
/// トーストの表示名。
pub const TOAST_DISPLAY: &str = CURRENT.toast_display;

/// トーストの名前を HKCU に登録する鍵（`Software\Classes\AppUserModelId\<AUMID>`）。
pub fn aumid_reg_subkey(aumid: &str) -> String {
    format!("Software\\Classes\\AppUserModelId\\{aumid}")
}

/// 置き場を決める OS。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    Windows,
    MacOs,
    Linux,
}

impl Os {
    /// 今動いている OS。
    pub fn current() -> Os {
        if cfg!(windows) {
            Os::Windows
        } else if cfg!(target_os = "macos") {
            Os::MacOs
        } else {
            Os::Linux
        }
    }
}

/// 置き場を決める環境変数（空の物は「無い」と同じ）。
#[derive(Clone, Debug, Default)]
pub struct DirEnv {
    pub appdata: Option<OsString>,
    pub localappdata: Option<OsString>,
    pub home: Option<OsString>,
    /// Windows の利用者のホーム（`%USERPROFILE%`・サーバーの Python が `~` に使う物と同じ）。
    pub userprofile: Option<OsString>,
}

impl DirEnv {
    /// 今の環境。
    pub fn system() -> DirEnv {
        let get = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty());
        DirEnv { appdata: get("APPDATA"), localappdata: get("LOCALAPPDATA"), home: get("HOME"), userprofile: get("USERPROFILE") }
    }
}

/// 置き場のフォルダ（`settings.json`・`pcs.json` 等を置く所）。分からなければ None（保存しない）。
/// 自分用は OS に依らず `<置き場>`（今までと同じ・移さない）。公開版はサーバーと同じ置き場
/// （Windows はホーム直下の `.waai`・macOS・Linux は OS の標準＝サーバー `pcr_defaults.os_data_dir` と同じ）。サーバーの物と名前が重ならない（`settings.json`・`pcs.json`・`skins` 等はサーバーが持たない）。
pub fn data_dir_for(f: &Flavor, os: Os, env: &DirEnv) -> Option<PathBuf> {
    if f.name == OWN.name {
        return env.appdata.as_ref().map(|a| PathBuf::from(a).join("own").join("tact"));
    }
    match os {
        Os::Windows => env.userprofile.as_ref().map(|u| PathBuf::from(u).join(".waai")),
        Os::MacOs => env.home.as_ref().map(|h| PathBuf::from(h).join("Library").join("Application Support").join("WaAi")),
        Os::Linux => env.home.as_ref().map(|h| PathBuf::from(h).join(".config").join("waai")),
    }
}

/// 本番の置き場。分からなければ None（保存しない）。
pub fn data_dir() -> Option<PathBuf> {
    data_dir_for(&CURRENT, Os::current(), &DirEnv::system())
}

/// 本番の登録の置き場（`pcs.json`・DPAPI）を開く。
pub fn open_pc_store() -> Result<pc_core::store::PcStore, pc_core::store::StoreError> {
    let dir = data_dir().ok_or(pc_core::store::StoreError::NoAppData)?;
    Ok(pc_core::store::PcStore::open_default_in(&dir))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(appdata: Option<&str>, local: Option<&str>, home: Option<&str>) -> DirEnv {
        DirEnv { appdata: appdata.map(Into::into), localappdata: local.map(Into::into), home: home.map(Into::into), userprofile: None }
    }

    fn with_profile(mut e: DirEnv, userprofile: &str) -> DirEnv {
        e.userprofile = Some(userprofile.into());
        e
    }

    /// 自分用の値は、段1a の前の直書きと同じ（ここは前の版の値を字のまま書く＝変わったら落ちる）。
    #[test]
    fn own_values_are_the_same_as_before() {
        assert_eq!(OWN.name, "own");
        assert_eq!(OWN.aumid, "own.tact");
        assert_eq!(OWN.mutex_name, "Local\\own-tact");
        // 段1b-1: 自動起動の値名・トーストの表示名も今までの直書き（`Wa-Ai`）のまま
        assert_eq!(OWN.autostart_value, "Wa-Ai");
        // サーバーに作る連携キーの名前の頭: 自分用は今までの名前・公開版は別（同じ PC の両方が互いの鍵を切らない）
        assert_eq!((OWN.key_prefix, PUBLIC.key_prefix), ("tact", "waai"));
        assert_eq!((OWN.server_installer, PUBLIC.server_installer), ("pc-remote-setup", "waai-receiver-setup"));
        let how = pc_core::i18n::tf("pair.no_server_how", &[("file", PUBLIC.server_installer)]);
        assert!(how.contains("waai-receiver-setup") && !how.contains("pc-remote") && !how.contains("{file}"), "{how}");
        assert_eq!(OWN.toast_display, "Wa-Ai");
        assert_eq!(aumid_reg_subkey(OWN.aumid), "Software\\Classes\\AppUserModelId\\own.tact");
        // 置き場は OS に依らず %APPDATA%\own\tact
        for os in [Os::Windows, Os::MacOs, Os::Linux] {
            let d = data_dir_for(&OWN, os, &env(Some("C:\\Users\\x\\AppData\\Roaming"), Some("L"), Some("H")));
            assert_eq!(d, Some(PathBuf::from("C:\\Users\\x\\AppData\\Roaming").join("own").join("tact")), "{os:?}");
            // 利用者のホーム（段1b-1 で足した材料）は自分用の置き場に使わない
            let d2 = data_dir_for(&OWN, os, &with_profile(env(Some("C:\\Users\\x\\AppData\\Roaming"), Some("L"), Some("H")), "C:\\Users\\x"));
            assert_eq!(d2, d, "{os:?}");
        }
        assert_eq!(data_dir_for(&OWN, Os::Windows, &env(None, Some("L"), Some("H"))), None, "%APPDATA% が無ければ保存しない（今までと同じ）");
    }

    /// インストーラー（installer/waai-pc.iss）は、この印で動いている PC 版を見つけ、この Run の値の道を直す＝値が違うと閉じずに上書きしようとする。
    #[test]
    fn the_installer_uses_the_public_mutex_and_run_value() {
        let iss = include_str!("../../installer/waai-pc.iss");
        assert!(iss.contains(&format!("#define AppMutexName \"{}\"", PUBLIC.mutex_name)));
        assert!(iss.contains(&format!("#define RunValue \"{}\"", PUBLIC.autostart_value)));
        assert!(iss.contains(&format!("#define RunKey \"{}\"", crate::autostart::RUN_KEY)));
    }

    #[test]
    fn public_values_table() {
        assert_eq!(PUBLIC.name, "public");
        assert_eq!(PUBLIC.aumid, "io.github.kobaaiapps.waai");
        assert_eq!(PUBLIC.mutex_name, "Local\\waai");
        assert_eq!(aumid_reg_subkey(PUBLIC.aumid), "Software\\Classes\\AppUserModelId\\io.github.kobaaiapps.waai");
        assert!(PUBLIC.mutex_name.starts_with("Local\\"));
        // 段1b-1: 見せる名前は Wa-Ai・中の識別子（Run の値名）はハイフンなしの WaAi
        assert_eq!(PUBLIC.autostart_value, "WaAi");
        assert_eq!(PUBLIC.toast_display, "Wa-Ai");
        let e = with_profile(env(Some("A"), Some("C:\\L"), Some("/home/u")), "C:\\Users\\u");
        // Windows はサーバー（pcr_defaults.os_data_dir）と同じホーム直下の .waai（%LOCALAPPDATA% があっても使わない＝AppData の下は MSIX の振り替えで見えなくなる）
        assert_eq!(data_dir_for(&PUBLIC, Os::Windows, &e), Some(PathBuf::from("C:\\Users\\u").join(".waai")));
        assert_eq!(data_dir_for(&PUBLIC, Os::MacOs, &e), Some(PathBuf::from("/home/u").join("Library").join("Application Support").join("WaAi")));
        assert_eq!(data_dir_for(&PUBLIC, Os::Linux, &e), Some(PathBuf::from("/home/u").join(".config").join("waai")));
        // 材料が無ければ None（%APPDATA%・%LOCALAPPDATA% は公開版の Windows では使わない）
        assert_eq!(data_dir_for(&PUBLIC, Os::Windows, &env(Some("A"), Some("C:\\L"), Some("H"))), None);
        assert_eq!(data_dir_for(&PUBLIC, Os::Windows, &env(Some("A"), None, Some("H"))), None);
        assert_eq!(data_dir_for(&PUBLIC, Os::Linux, &env(Some("A"), Some("L"), None)), None);
    }

    #[test]
    fn two_flavors_never_share_the_names() {
        assert_ne!(OWN.aumid, PUBLIC.aumid);
        assert_ne!(OWN.mutex_name, PUBLIC.mutex_name);
        assert_ne!(OWN.autostart_value, PUBLIC.autostart_value);
        let e = with_profile(env(Some("A"), Some("L"), Some("H")), "U");
        assert_ne!(data_dir_for(&OWN, Os::Windows, &e), data_dir_for(&PUBLIC, Os::Windows, &e));
    }

    #[test]
    fn missing_env_means_no_dir() {
        // DirEnv::system は空の変数を「無い」にして渡す＝材料が無ければどちらも None
        let e = DirEnv::default();
        assert_eq!(data_dir_for(&OWN, Os::Windows, &e), None);
        assert_eq!(data_dir_for(&PUBLIC, Os::Windows, &e), None);
    }

    /// 組んだ種類の本番の値が、その種類の表と同じ。
    #[test]
    fn current_flavor_is_wired_to_its_table() {
        assert_eq!(AUMID, CURRENT.aumid);
        assert_eq!(MUTEX_NAME, CURRENT.mutex_name);
        assert_eq!(AUTOSTART_VALUE, CURRENT.autostart_value);
        assert_eq!(TOAST_DISPLAY, CURRENT.toast_display);
        #[cfg(flavor = "own")]
        {
            assert_eq!(CURRENT.name, "own");
            assert_eq!(AUMID, "own.tact");
            assert_eq!(MUTEX_NAME, "Local\\own-tact");
            assert_eq!(AUTOSTART_VALUE, "Wa-Ai");
            assert_eq!(TOAST_DISPLAY, "Wa-Ai");
        }
        #[cfg(flavor = "public")]
        assert_eq!(CURRENT.name, "public");
    }

    /// 版: 自分用は `Cargo.toml` の `version` のまま（配るたびに上げる）・公開のビルドは `tact-public/version.properties` の `name=`（`build.rs` が `CARGO_PKG_VERSION` を替える）。
    /// 設定の「アプリ情報」の版（`ui::build_label`）もこの版で始まる。
    #[test]
    fn app_version_follows_the_flavor() {
        let toml = include_str!("../Cargo.toml");
        let cargo_ver = toml.lines().find_map(|l| l.strip_prefix("version = \"")?.strip_suffix('"')).expect("Cargo.toml に version がある");
        assert!(!cargo_ver.is_empty() && cargo_ver.chars().all(|c| c.is_ascii_digit() || c == '.'), "{cargo_ver}");
        #[cfg(flavor = "own")]
        assert_eq!(env!("CARGO_PKG_VERSION"), cargo_ver, "自分用の版は Cargo.toml のまま（公開版の版に替わらない）");
        #[cfg(flavor = "public")]
        {
            let file = include_str!("../../../tact-public/version.properties");
            let name = file.lines().filter_map(|l| l.split_once('=')).filter(|(k, _)| k.trim() == "name").map(|(_, v)| v.trim()).last();
            assert_eq!(Some(env!("CARGO_PKG_VERSION")), name, "公開の版はファイルの name=（cargo が build.rs の CARGO_PKG_VERSION の上書きを受けなくなっていないか）");
        }
        assert!(crate::ui::build_label().starts_with(env!("CARGO_PKG_VERSION")));
    }

    /// 自分用のビルド: 本番の置き場の解決と、各 store の道が、前の版の直書き（`%APPDATA%\own\tact\…`）と同じ。
    #[cfg(flavor = "own")]
    #[test]
    fn own_build_store_paths_match_the_old_hardcoded_ones() {
        let Some(appdata) = std::env::var_os("APPDATA").filter(|v| !v.is_empty()) else { return };
        let old = |file: &str| PathBuf::from(&appdata).join("own").join("tact").join(file);
        assert_eq!(data_dir(), Some(PathBuf::from(&appdata).join("own").join("tact")));
        let settings = crate::settings_store::default_path().expect("APPDATA がある");
        assert_eq!(settings, old("settings.json"));
        assert_eq!(crate::draft_store::path_beside(&settings), old("drafts.json"));
        assert_eq!(crate::read_store::path_beside(&settings), old("read.json"));
        assert_eq!(crate::pane_store::path_beside(&settings), old("panes.json"));
        assert_eq!(crate::preset_store::path_beside(&settings), old("presets.json"));
        assert_eq!(crate::queue_store::path_beside(&settings), old("queue.json"));
        assert_eq!(crate::ui::skin_data::default_dir(), Some(old("skins")));
        assert_eq!(open_pc_store().expect("APPDATA がある").path(), old("pcs.json"));
        // 自分用の取り込みの exe（tact-import）と同じ置き場
        assert_eq!(pc_core::store::PcStore::open_default().expect("APPDATA がある").path(), old("pcs.json"));
    }
}
