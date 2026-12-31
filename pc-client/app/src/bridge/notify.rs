//! 監視（ウィンドウを最小化・隠した時だけの専用の接続）の通知（nt・nx・ne）→ Windows のトースト。
//!
//! 画面の描き直しを当てにしない（隠れたウィンドウには描き直しが来ない・egui #5229）＝受け取りは画面の外のスレッドで、トーストもそこから出す。
//! 載るのは題（会話の名前）と種類だけ（サーバーは本文・道具の入力を送らない）。ログに会話の中身・鍵を書かない。
//! トーストの名前（AppUserModelID）は `own.tact`（HKCU の登録・spike-tray の (b) 方式）。

use pc_core::i18n::t as tr;
use pc_core::link::Event;
use pc_core::proto::{Msg, Note, NoteKind};
use std::collections::HashSet;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};

/// トーストの名前（AppUserModelID・組みの種類で決まる・`consts`）。
pub const AUMID: &str = crate::consts::AUMID;

/// トーストを出す担当（本番は Windows・試験は控えるだけ）。
pub trait Toaster: Send + Sync {
    fn show(&self, title: &str, body: &str);
}

/// 本番: Windows のトースト（tauri-winrt-notification）。出せなくても止まらない。
pub struct WinToaster;

impl Toaster for WinToaster {
    fn show(&self, title: &str, body: &str) {
        use tauri_winrt_notification::{Duration, Toast};
        let _ = Toast::new(AUMID).title(title).text1(body).duration(Duration::Short).show();
    }
}

/// トーストの名前を HKCU に登録する（無ければ作る・あれば何もしない＝何度呼んでも同じ）。起動のとき1回。
pub fn register_aumid() -> windows::core::Result<()> {
    use windows::Win32::System::Registry::*;
    use windows::core::{HSTRING, PCWSTR};
    // SAFETY: 渡す値はこの関数の中で生きている・開いた鍵は必ず閉じる。
    unsafe {
        let mut key = HKEY::default();
        RegCreateKeyExW(HKEY_CURRENT_USER, &HSTRING::from(crate::consts::aumid_reg_subkey(AUMID)), None, PCWSTR::null(), REG_OPTION_NON_VOLATILE, KEY_READ | KEY_WRITE, None, &mut key, None).ok()?;
        let name = crate::consts::TOAST_DISPLAY;   // 組みの種類で決まる（自分用は今まで通り Wa-Ai）
        let mut have = 0u32;
        let existing = RegQueryValueExW(key, &HSTRING::from("DisplayName"), None, None, None, Some(&mut have));
        let r = if existing.is_ok() && have > 2 {
            Ok(())
        } else {
            let bytes: Vec<u8> = name.encode_utf16().chain(std::iter::once(0u16)).flat_map(|c| c.to_le_bytes()).collect();
            RegSetValueExW(key, &HSTRING::from("DisplayName"), None, REG_SZ, Some(&bytes)).ok()
        };
        let _ = RegCloseKey(key);
        r
    }
}

/// 通知の種類 → トーストの題。
pub fn kind_title(k: NoteKind) -> &'static str {
    match k {
        NoteKind::Perm => tr("notify.perm"),
        NoteKind::Ask => tr("notify.ask"),
        NoteKind::Stop => tr("notify.stop"),
        NoteKind::Login => tr("list.login_expired"),
        NoteKind::QFail => tr("notify.qfail"),
    }
}

/// 通知 1 つを見て、まだ出していないトーストなら（題・本文）を返す。出した id は `seen` に控える（同じ通知を二度出さない）。
pub fn toast_for(pc_name: &str, note: &Note, seen: &mut HashSet<String>) -> Option<(String, String)> {
    match note {
        Note::Shown { id, kind, title, .. } => {
            if !seen.insert(id.clone()) {
                return None;
            }
            let body = if title.is_empty() { tr("notify.no_title").to_owned() } else { title.clone() };
            Some((format!("{}: {}", pc_name, kind_title(*kind)), body))
        }
        Note::Gone { id } => {
            seen.remove(id);
            None
        }
        Note::End => None,
    }
}

/// 監視の接続の受け取りのスレッドを起こす。`rx` が閉じる（監視の接続をやめる）まで動く。
/// `seen` は PC ごとに持ち回る（監視を張り直しても同じ通知を出し直さない）。
pub fn spawn_watcher(pc_name: String, rx: Receiver<Event>, toaster: Arc<dyn Toaster>, seen: Arc<Mutex<HashSet<String>>>) -> std::thread::JoinHandle<()> {
    std::thread::Builder::new()
        .name("pc-notify".into())
        .spawn(move || {
            while let Ok(ev) = rx.recv() {
                if let Event::Msg(Msg::Note(n)) = ev {
                    let t = {
                        let mut s = seen.lock().unwrap_or_else(|e| e.into_inner());
                        toast_for(&pc_name, &n, &mut s)
                    };
                    if let Some((title, body)) = t {
                        toaster.show(&title, &body);
                    }
                }
            }
        })
        .expect("見張りの糸を起こせない")
}

/// 試験用: 出すはずのトーストを控えるだけ（本物のトーストは出さない）。
pub struct Recorder(pub Mutex<Vec<(String, String)>>);

impl Toaster for Recorder {
    fn show(&self, title: &str, body: &str) {
        self.0.lock().unwrap().push((title.to_owned(), body.to_owned()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    fn shown(id: &str, kind: NoteKind, title: &str) -> Note {
        Note::Shown { id: id.into(), kind, lid: None, title: title.into(), since: 1 }
    }

    #[test]
    fn same_note_is_toasted_once_until_it_goes_away() {
        let mut seen = HashSet::new();
        let n = shown("a1", NoteKind::Perm, "直す仕事");
        assert_eq!(toast_for("自宅", &n, &mut seen), Some(("自宅: 許可待ち".into(), "直す仕事".into())));
        assert_eq!(toast_for("自宅", &n, &mut seen), None, "接続し直しても同じ気づきは出し直さない");
        assert_eq!(toast_for("自宅", &Note::Gone { id: "a1".into() }, &mut seen), None);
        assert!(toast_for("自宅", &n, &mut seen).is_some(), "消えて出直したら出す");
        assert_eq!(toast_for("自宅", &Note::End, &mut seen), None);
        assert_eq!(kind_title(NoteKind::Login), "ログイン切れ");
        assert_eq!(toast_for("加工", &shown("b", NoteKind::Stop, ""), &mut seen).unwrap().1, "会話の題はありません");
    }

    #[test]
    fn watcher_thread_toasts_from_events_without_a_screen() {
        let (tx, rx) = channel();
        let rec = Arc::new(Recorder(Mutex::new(vec![])));
        let seen = Arc::new(Mutex::new(HashSet::new()));
        let h = spawn_watcher("自宅".into(), rx, rec.clone(), seen);
        tx.send(Event::Msg(Msg::Note(shown("n1", NoteKind::Ask, "返事して")))).unwrap();
        tx.send(Event::Msg(Msg::Note(shown("n1", NoteKind::Ask, "返事して")))).unwrap();
        tx.send(Event::Msg(Msg::Note(Note::End))).unwrap();
        drop(tx); // 監視の接続をやめた＝スレッドが終わる
        h.join().unwrap();
        let got = rec.0.lock().unwrap().clone();
        assert_eq!(got, vec![("自宅: 返事待ち".to_owned(), "返事して".to_owned())]);
    }
}
