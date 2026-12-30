//! 同時に1つだけ起動（名前付きの排他・`Local\` ＝同じ利用者のセッションの中だけ）。
//! 同じ端末の新しい接続は前の接続を追い出す取り決め＝2つ起動すると追い出し合うので、2つ目はすぐ終わる。
//! 2つ目が `--remote [PC]` を持つ時は、終わる前に1つ目へ頼む: 排他の名前に続けた名前のイベント（鈴）を鳴らし、PC の名前は置き場の 1 つのファイルで渡す。

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;
use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{CreateEventW, CreateMutexW, EVENT_MODIFY_STATE, INFINITE, OpenEventW, SetEvent, WaitForSingleObject};
use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};
use windows::core::HSTRING;

/// 頼みで渡す PC の名前の長さの上限（字）。
const TARGET_MAX: usize = 200;
/// 1つ目が鈴を作る前に2つ目が来た時に、待って鳴らし直す回数（100 ミリ秒ごと）。
const RING_TRIES: u32 = 30;

/// 本番の名前（組みの種類で決まる・`consts`）。
pub const MUTEX_NAME: &str = crate::consts::MUTEX_NAME;

/// 持っている間だけ「1つ目」。捨てると手放す。
pub struct Guard(HANDLE);

// SAFETY: 名前付きの排他の取っ手は、どのスレッドから閉じても同じ（持ち回すだけ）。
unsafe impl Send for Guard {}

impl Drop for Guard {
    fn drop(&mut self) {
        // SAFETY: 自分が作った取っ手を1回だけ閉じる。
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// 排他を取る。もう誰かが持っていれば None（2つ目）。
pub fn acquire(name: &str) -> Option<Guard> {
    // SAFETY: 名前は呼び出しの間生きている。作れた取っ手は Guard が閉じる。
    unsafe {
        let h = CreateMutexW(None, false, &HSTRING::from(name)).ok()?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(h);
            None
        } else {
            Some(Guard(h))
        }
    }
}

/// 起動の引数の `--remote [PC の名前か id]`。無ければ None・名前が無ければ Some(None)。
pub fn remote_arg(args: impl Iterator<Item = OsString>) -> Option<Option<String>> {
    let mut args = args.skip_while(|a| a != "--remote");
    args.next()?;
    Some(args.next().map(|a| a.to_string_lossy().trim().to_owned()).filter(|a| !a.is_empty() && !a.starts_with("--")))
}

/// 更新の後に開き直す時の引数: 起動の時の `--remote [PC]` は引き継がず、「リモート」のウィンドウが開いていた時だけ `--remote` を付ける
/// （行き先は付けない＝前に見ていた PC を映すだけ・勝手に操作にしない）。
pub fn restart_args(args: impl Iterator<Item = OsString>, window_open: bool) -> Vec<OsString> {
    let mut out = Vec::new();
    let mut args = args.peekable();
    while let Some(a) = args.next() {
        if a == "--remote" {
            args.next_if(|v| !v.to_string_lossy().starts_with("--"));
        } else {
            out.push(a);
        }
    }
    if window_open {
        out.push("--remote".into());
    }
    out
}

/// 鈴の名前（排他と同じ `Local\` ＝同じ利用者のセッションの中だけ）。
pub fn bell_name(mutex: &str) -> String {
    format!("{mutex}-remote")
}

fn request_path(dir: &Path) -> PathBuf {
    dir.join("remote-request")
}

/// 1つ目が持つ鈴（1 回鳴るごとに 1 回起きる）。
pub struct Bell(HANDLE);

// SAFETY: イベントの取っ手は、どのスレッドから待っても閉じても同じ。
unsafe impl Send for Bell {}

impl Drop for Bell {
    fn drop(&mut self) {
        // SAFETY: 自分が作った取っ手を1回だけ閉じる。
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

impl Bell {
    pub fn create(name: &str) -> Option<Bell> {
        // SAFETY: 名前は呼び出しの間生きている。作れた取っ手は Bell が閉じる。
        unsafe { CreateEventW(None, false, false, &HSTRING::from(name)).ok().map(Bell) }
    }

    /// 鳴るまで待つ（`ms` ミリ秒・`INFINITE` なら鳴るまで）。
    fn wait(&self, ms: u32) -> bool {
        // SAFETY: 取っ手は自分が持っている。
        unsafe { WaitForSingleObject(self.0, ms) == WAIT_OBJECT_0 }
    }
}

/// 1つ目の鈴を鳴らす。まだ作られていなければ少し待つ。鳴らせたら true。
fn ring(name: &str) -> bool {
    for _ in 0..RING_TRIES {
        // SAFETY: 名前は呼び出しの間生きている。開けた取っ手はここで閉じる。
        unsafe {
            if let Ok(h) = OpenEventW(EVENT_MODIFY_STATE, false, &HSTRING::from(name)) {
                // 利用者が起こしたのはこちら＝1つ目がウィンドウを前に出せるように許す
                let _ = AllowSetForegroundWindow(ASFW_ANY);
                let done = SetEvent(h).is_ok();
                let _ = CloseHandle(h);
                return done;
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}

/// 2つ目: 1つ目へ「`target`（PC の名前か id・None なら指定なし）のリモートを出して」と頼む。
pub fn send_remote(mutex: &str, dir: Option<&Path>, target: Option<&str>) -> bool {
    if let Some(dir) = dir {
        let name: String = target.unwrap_or_default().chars().take(TARGET_MAX).collect();
        let tmp = dir.join("remote-request.tmp");
        // 書けなくても鈴は鳴らす（指定なしとして出る）
        if let Err(e) = std::fs::create_dir_all(dir).and_then(|_| std::fs::write(&tmp, name)).and_then(|_| std::fs::rename(&tmp, request_path(dir))) {
            eprintln!("リモートの頼みを書けない: {e}");
        }
    }
    ring(&bell_name(mutex))
}

/// 頼みの PC の名前を取り出す（読んだら消す）。
fn take_target(dir: Option<&Path>) -> Option<String> {
    let path = request_path(dir?);
    let text = std::fs::read_to_string(&path).ok()?;
    let _ = std::fs::remove_file(&path);
    let name: String = text.trim().chars().take(TARGET_MAX).collect();
    (!name.is_empty()).then_some(name)
}

/// 1つ目: 鈴が鳴るたびに頼み（行き先）を渡し、`wake` で画面を起こすスレッドを起こす。
pub fn listen(bell: Bell, dir: Option<PathBuf>, wake: Arc<dyn Fn() + Send + Sync>) -> Receiver<Option<String>> {
    let (tx, rx) = channel();
    let spawned = std::thread::Builder::new().name("remote-bell".into()).spawn(move || {
        while bell.wait(INFINITE) {
            if tx.send(take_target(dir.as_deref())).is_err() {
                return;
            }
            wake();
        }
    });
    if let Err(e) = spawned {
        eprintln!("鈴の糸を起こせない: {e}");
    }
    rx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_remote_argument_is_read_with_or_without_a_pc_name() {
        let parse = |a: &[&str]| remote_arg(a.iter().map(OsString::from));
        assert_eq!(parse(&[]), None);
        assert_eq!(parse(&["--no-enroll"]), None);
        assert_eq!(parse(&["--remote"]), Some(None));
        assert_eq!(parse(&["--no-enroll", "--remote", " 加工端末 "]), Some(Some("加工端末".into())));
        assert_eq!(parse(&["--remote", "--no-enroll"]), Some(None), "次の引数は PC の名前にしない");
        assert_eq!(parse(&["--remote", "  "]), Some(None));
    }

    #[test]
    fn reopening_after_an_update_asks_for_the_remote_window_only_when_it_was_open() {
        let again = |a: &[&str], open: bool| restart_args(a.iter().map(OsString::from), open).into_iter().map(|a| a.to_string_lossy().into_owned()).collect::<Vec<_>>();
        assert_eq!(again(&[], false), Vec::<String>::new());
        assert_eq!(again(&["--remote"], false), Vec::<String>::new(), "起動の引数は引き継がない");
        assert_eq!(again(&["--remote", "加工端末", "--no-enroll"], false), ["--no-enroll"]);
        assert_eq!(again(&["--remote", "--no-enroll"], false), ["--no-enroll"], "次の引数は PC の名前ではない");
        assert_eq!(again(&["--no-enroll", "--remote", "pc"], true), ["--no-enroll", "--remote"], "開いていた時は行き先なしで");
        assert_eq!(again(&[], true), ["--remote"]);
    }

    /// 2つ目の頼みが鈴と置き場のファイルで1つ目に届く。鳴らす前に鈴が無ければ届かない。
    #[test]
    fn a_second_start_reaches_the_first_through_the_bell_and_the_file() {
        let mutex = format!("Local\\own-tact-test-bell-{}", std::process::id());
        let dir = std::env::temp_dir().join(format!("waai-bell-{}", std::process::id()));
        let bell = Bell::create(&bell_name(&mutex)).expect("鈴");
        assert!(!bell.wait(0), "鳴らすまでは起きない");
        let (woke_tx, woke) = channel();
        let rx = listen(bell, Some(dir.clone()), Arc::new(move || {
            let _ = woke_tx.send(());
        }));
        for (target, want) in [(Some("pc-b"), Some("pc-b".to_owned())), (None, None), (Some("加工端末"), Some("加工端末".to_owned()))] {
            assert!(send_remote(&mutex, Some(&dir), target));
            woke.recv_timeout(Duration::from_secs(10)).expect("起こされない");
            assert_eq!(rx.recv_timeout(Duration::from_secs(10)).unwrap(), want);
            assert!(!request_path(&dir).exists(), "読んだら消す");
        }
        // 置き場が分からなくても鳴る（指定なし）
        assert!(send_remote(&mutex, None, Some("pc-b")));
        woke.recv_timeout(Duration::from_secs(10)).expect("起こされない");
        assert_eq!(rx.recv_timeout(Duration::from_secs(10)).unwrap(), None);
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn second_acquire_fails_until_the_first_is_dropped() {
        let name = format!("Local\\own-tact-test-{}", std::process::id());
        let a = acquire(&name).expect("1つ目は取れる");
        assert!(acquire(&name).is_none(), "2つ目はすぐ断られる");
        drop(a);
        assert!(acquire(&name).is_some(), "手放せば取れる");
    }

    #[test]
    fn the_real_name_is_local_scoped() {
        assert!(MUTEX_NAME.starts_with("Local\\"));
    }
}
