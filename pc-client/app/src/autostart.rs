//! 「Windows の起動で自動で立ち上げる」（HKCU の Run に Wa-Ai の exe の道を1つ書く・消す）。
//! **書くのは設定画面のスイッチを押した時だけ**（起動時は読むだけ）。管理者の権限は要らない（HKCU）。
//! 値の名前は `consts::AUTOSTART_VALUE`（自分用 `Wa-Ai`・公開版 `WaAi`）・中身は `"<exe の道>"`（空白があっても動くよう引用符で囲む）。

use windows::Win32::System::Registry::*;
use pc_core::i18n::tf;
use windows::core::{HSTRING, PCWSTR};

/// 本番の鍵（Windows が起動時に見る所）。
pub const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
/// 値の名前（組みの種類で決まる・`consts`。自分用は今まで通り `Wa-Ai`）。
pub const VALUE_NAME: &str = crate::consts::AUTOSTART_VALUE;

fn wide(s: &str) -> Vec<u8> {
    s.encode_utf16().chain(std::iter::once(0u16)).flat_map(|c| c.to_le_bytes()).collect()
}

/// 今の exe を、起動で立ち上げる登録へ入れる／消す（`key` は HKCU の下の鍵）。
pub fn set_at(key: &str, enabled: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| tf("auto.exe_unknown", &[("e", &e.to_string())]))?;
    set_value_at(key, VALUE_NAME, &format!("\"{}\"", exe.display()), enabled)
}

/// 値を入れる／消す（試験は別の鍵・別の名前で呼ぶ）。
pub fn set_value_at(key: &str, name: &str, data: &str, enabled: bool) -> Result<(), String> {
    // SAFETY: 渡す値はこの関数の中で生きている・開いた鍵は必ず閉じる。
    unsafe {
        let mut k = HKEY::default();
        RegCreateKeyExW(HKEY_CURRENT_USER, &HSTRING::from(key), None, PCWSTR::null(), REG_OPTION_NON_VOLATILE, KEY_READ | KEY_WRITE, None, &mut k, None)
            .ok()
            .map_err(|e| tf("auto.reg_open", &[("e", &e.to_string())]))?;
        let r = if enabled {
            RegSetValueExW(k, &HSTRING::from(name), None, REG_SZ, Some(&wide(data))).ok().map_err(|e| tf("auto.reg_fail", &[("e", &e.to_string())]))
        } else {
            let e = RegDeleteValueW(k, &HSTRING::from(name));
            // もう無い（ERROR_FILE_NOT_FOUND）なら消えている＝成功
            if e.is_ok() || e.0 == 2 { Ok(()) } else { Err(tf("auto.unreg_fail", &[("e", &windows::core::Error::from(e).to_string())])) }
        };
        let _ = RegCloseKey(k);
        r
    }
}

/// 値があるか（読むだけ）。
pub fn is_enabled_at(key: &str, name: &str) -> bool {
    // SAFETY: 同上。
    unsafe {
        let mut k = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(key), None, KEY_READ, &mut k).is_err() {
            return false;
        }
        let mut have = 0u32;
        let r = RegQueryValueExW(k, &HSTRING::from(name), None, None, None, Some(&mut have));
        let _ = RegCloseKey(k);
        r.is_ok() && have > 2
    }
}

/// 本番: 登録の入り切り。
pub fn set(enabled: bool) -> Result<(), String> {
    set_at(RUN_KEY, enabled)
}

/// 値の中身（文字）を読む（読むだけ）。無い・文字の値でない時は None。
pub fn read_value_at(key: &str, name: &str) -> Option<String> {
    // SAFETY: 同上。読む入れ物は値の大きさぶん用意してから読む。
    unsafe {
        let mut k = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(key), None, KEY_READ, &mut k).is_err() {
            return None;
        }
        let n = HSTRING::from(name);
        let (mut ty, mut have) = (REG_VALUE_TYPE(0), 0u32);
        let mut out = None;
        if RegQueryValueExW(k, &n, None, Some(&mut ty), None, Some(&mut have)).is_ok() && (ty == REG_SZ || ty == REG_EXPAND_SZ) && (2..=65_536).contains(&have) {
            let mut buf = vec![0u8; have as usize];
            let mut got = have;
            if RegQueryValueExW(k, &n, None, None, Some(buf.as_mut_ptr()), Some(&mut got)).is_ok() {
                let w: Vec<u16> = buf[..(got as usize).min(buf.len())].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&c| c != 0).collect();
                out = Some(String::from_utf16_lossy(&w));
            }
        }
        let _ = RegCloseKey(k);
        out
    }
}

/// 道の見比べ用（引用符・区切りの向き・大文字小文字の違いは同じ物と見る）。値は `"<exe の道>"`（後ろに引数が付いていても exe の所だけ見る）。
fn exe_of_value(v: &str) -> String {
    let v = v.trim();
    let exe = match v.strip_prefix('"') {
        Some(rest) => rest.split('"').next().unwrap_or(""),
        None => v,
    };
    exe.replace('/', "\\").to_lowercase()
}

/// 値が `exe`（今の Wa-Ai の exe）を指しているか。**別の道（古い場所へ動かした・別の版の exe）を指しているなら false**＝設定画面は「切」と出し、押せば今の exe で入れ直せる。
pub fn is_enabled_for(key: &str, name: &str, exe: &str) -> bool {
    read_value_at(key, name).is_some_and(|v| exe_of_value(&v) == exe_of_value(exe))
}

/// 本番: 今、登録されているか（値の道が今の exe と同じ時だけ「入」）。
pub fn is_enabled() -> bool {
    std::env::current_exe().ok().is_some_and(|e| is_enabled_for(RUN_KEY, VALUE_NAME, &e.display().to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 自分用のビルドでは値名は今まで通り `Wa-Ai`（段1b-1 で `consts` から取る形にした）。
    #[cfg(flavor = "own")]
    #[test]
    fn own_value_name_is_the_same_as_before() {
        assert_eq!(VALUE_NAME, "Wa-Ai");
    }

    /// 本物の Run には触らない。試験用の鍵（HKCU\Software\own\tact-test-<pid>）を作って、終わりに消す。
    #[test]
    fn set_and_clear_value_in_a_scratch_key() {
        let key = format!("Software\\own\\tact-test-{}", std::process::id());
        assert!(!is_enabled_at(&key, VALUE_NAME));
        set_value_at(&key, VALUE_NAME, "\"C:\\Program Files\\Wa-Ai\\tact.exe\"", true).unwrap();
        assert!(is_enabled_at(&key, VALUE_NAME));
        set_value_at(&key, VALUE_NAME, "", false).unwrap();
        assert!(!is_enabled_at(&key, VALUE_NAME));
        // 値の道が今の exe と違えば「入」と出さない（入れ直せる）
        const OLD: &str = r"C:\old place\tact.exe";
        const NEW: &str = r"C:\new\tact.exe";
        set_value_at(&key, VALUE_NAME, &format!("\"{OLD}\""), true).unwrap();
        assert!(is_enabled_at(&key, VALUE_NAME), "値があるだけなら従来どおり true");
        assert_eq!(read_value_at(&key, VALUE_NAME), Some(format!("\"{OLD}\"")));
        assert!(is_enabled_for(&key, VALUE_NAME, OLD));
        assert!(is_enabled_for(&key, VALUE_NAME, "c:/OLD place/TACT.EXE"), "区切り・大文字小文字は同じ物");
        assert!(!is_enabled_for(&key, VALUE_NAME, NEW), "別の道を指している");
        assert!(!is_enabled_for(&key, "無い名前", OLD));
        // 今の exe で入れ直せば「入」になる
        set_value_at(&key, VALUE_NAME, &format!("\"{NEW}\""), true).unwrap();
        assert!(is_enabled_for(&key, VALUE_NAME, NEW));
        set_value_at(&key, VALUE_NAME, "", false).unwrap();
        // 二度消しても失敗しない（idempotent）
        set_value_at(&key, VALUE_NAME, "", false).unwrap();
        // 試験用の鍵ごと片付ける
        unsafe {
            let _ = RegDeleteKeyW(HKEY_CURRENT_USER, &HSTRING::from(key.as_str()));
        }
    }
}
