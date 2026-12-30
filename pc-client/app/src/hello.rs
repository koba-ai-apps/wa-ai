//! 本人の確かめ（Windows Hello＝顔・指紋・PIN）。PC のターミナルを開く前に呼ぶ（OS の標準の確かめを呼ぶだけ・自前の認証は作らない）。
//!
//! 確かめは裏のスレッドで待つ（OS の確かめのウィンドウが出ている間も画面は動く）。答えは `HelloJob::poll` で取る。
//! Windows Hello が使えない（設定していない・機器が無い・方針で切・Windows でない）時だけ `Unavailable`＝画面が「2 回押して確かめる」に替える。
//! 機器が使用中・呼べない等は `Refused`（開かない）。確かめは一度に 1 つ（main が走っている間は次を始めない）。
//! **Hello はうっかり・取り違えの防ぎで、守りの境ではない**（その PC で動く物はサーバーの keys.json を直に書き換えられる＝`pc-remote/README.md`）。

use pc_core::i18n::t as tr;
use std::sync::{Arc, Mutex};

/// 確かめの答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// 本人と確かめた。
    Verified,
    /// Windows Hello が使えない（画面は 2 回押す確かめに替える）。
    Unavailable,
    /// 確かめられなかった・取り消した（訳の字）。
    Refused(String),
}

/// 裏で走っている確かめ 1 回。
pub struct HelloJob {
    got: Arc<Mutex<Option<Verdict>>>,
}

impl HelloJob {
    /// 確かめを始める（`message` は確かめのウィンドウに出す一言）。終わったら `wake` を呼ぶ（画面を描き直す）。
    pub fn start(message: String, wake: Arc<dyn Fn() + Send + Sync>) -> HelloJob {
        let got = Arc::new(Mutex::new(None));
        let put = got.clone();
        let spawned = std::thread::Builder::new().name("hello".into()).spawn(move || {
            let v = verify(&message);
            if let Ok(mut g) = put.lock() {
                *g = Some(v);
            }
            wake();
        });
        if spawned.is_err() {
            if let Ok(mut g) = got.lock() {
                *g = Some(Verdict::Refused(tr("hello.not_started").to_owned()));
            }
        }
        HelloJob { got }
    }

    /// 終わっていれば答え（1 回だけ返す）。
    pub fn poll(&self) -> Option<Verdict> {
        self.got.lock().ok()?.take()
    }
}

/// いま前のウィンドウが Wa-Ai ならそのウィンドウ（確かめのウィンドウを Wa-Ai の上に出す）。
#[cfg(windows)]
fn tact_window() -> Option<windows::Win32::Foundation::HWND> {
    use windows::Win32::System::Threading::GetCurrentProcessId;
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    // SAFETY: 引数も借りる物も無い呼び出し（前のウィンドウが無ければ 0 が返る）。
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        (pid != 0 && pid == GetCurrentProcessId()).then_some(hwnd)
    }
}

#[cfg(windows)]
fn verify(message: &str) -> Verdict {
    use windows::Security::Credentials::UI::{UserConsentVerificationResult as R, UserConsentVerifier};
    use windows::Win32::System::WinRT::IUserConsentVerifierInterop;
    use windows::core::HSTRING;
    if let Some(v) = from_availability(UserConsentVerifier::CheckAvailabilityAsync().and_then(|op| op.join())) {
        return v;
    }
    let msg = HSTRING::from(message);
    let op = match tact_window() {
        // デスクトップのアプリはウィンドウを指して頼む（指さないと確かめのウィンドウが Wa-Ai の後ろに出ることがある）
        Some(hwnd) => windows::core::factory::<UserConsentVerifier, IUserConsentVerifierInterop>()
            // SAFETY: hwnd はこの処理のウィンドウ（今あるウィンドウ）・msg はこの関数の中で生きている。
            .and_then(|i| unsafe { i.RequestVerificationForWindowAsync::<windows_future::IAsyncOperation<R>>(hwnd, &msg) }),
        None => UserConsentVerifier::RequestVerificationAsync(&msg),
    };
    from_result(op.and_then(|op| op.join()))
}

/// 確かめを使えるかの答え → 確かめへ進む（None）か、ここで決まる答え。
/// 2 回押しに替える（`Unavailable`）のは「設定していない・機器が無い・方針で切」の 3 つだけ。機器が使用中（DeviceBusy）・呼べない（Err）は断る
/// （以前の: 前は Available 以外を全部 2 回押しにしていた＝顔の機器が使用中なだけで Hello を飛ばせた）。
#[cfg(windows)]
fn from_availability(avail: windows::core::Result<windows::Security::Credentials::UI::UserConsentVerifierAvailability>) -> Option<Verdict> {
    use windows::Security::Credentials::UI::UserConsentVerifierAvailability as A;
    match avail {
        Ok(A::Available) => None,
        Ok(A::NotConfiguredForUser | A::DeviceNotPresent | A::DisabledByPolicy) => Some(Verdict::Unavailable),
        Ok(A::DeviceBusy) => Some(Verdict::Refused(tr("hello.busy").to_owned())),
        Ok(_) => Some(Verdict::Refused(tr("hello.failed").to_owned())),
        Err(_) => Some(Verdict::Refused(tr("hello.no_call").to_owned())),
    }
}

/// 確かめの答え → `Verdict`（2 回押しに替えるのは上と同じ 3 つだけ・DeviceBusy・RetriesExhausted・Err 等は断る）。
#[cfg(windows)]
fn from_result(got: windows::core::Result<windows::Security::Credentials::UI::UserConsentVerificationResult>) -> Verdict {
    use windows::Security::Credentials::UI::UserConsentVerificationResult as R;
    match got {
        Ok(R::Verified) => Verdict::Verified,
        Ok(R::Canceled) => Verdict::Refused(tr("hello.canceled").to_owned()),
        Ok(R::DeviceNotPresent | R::NotConfiguredForUser | R::DisabledByPolicy) => Verdict::Unavailable,
        Ok(R::DeviceBusy) => Verdict::Refused(tr("hello.busy").to_owned()),
        Ok(_) => Verdict::Refused(tr("hello.failed").to_owned()),
        Err(_) => Verdict::Refused(tr("hello.no_call").to_owned()),
    }
}

#[cfg(not(windows))]
fn verify(_message: &str) -> Verdict {
    Verdict::Unavailable
}

/// この利用者の画面がロックされているか（WTS のこのセッションの SessionFlags・Windows 10 以降の意味）。
/// 読めない時・Windows でない時は false（閉じる側には倒さない＝ロックを監視れないだけ）。
#[cfg(windows)]
pub fn session_locked() -> bool {
    use windows::Win32::System::RemoteDesktop::{
        WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTS_SESSIONSTATE_LOCK, WTSFreeMemory, WTSINFOEXW, WTSQuerySessionInformationW, WTSSessionInfoEx,
    };
    use windows::core::PWSTR;
    let mut buf = PWSTR::null();
    let mut len = 0u32;
    // SAFETY: 出す先は今の関数の中の変数・受けた塊は読んだ後に WTSFreeMemory で返す。
    unsafe {
        if WTSQuerySessionInformationW(Some(WTS_CURRENT_SERVER_HANDLE), WTS_CURRENT_SESSION, WTSSessionInfoEx, &mut buf, &mut len).is_err() || buf.is_null() {
            return false;
        }
        let ok = len as usize >= std::mem::size_of::<WTSINFOEXW>();
        let info = buf.0 as *const WTSINFOEXW;
        let locked = ok && (*info).Level == 1 && (*info).Data.WTSInfoExLevel1.SessionFlags == WTS_SESSIONSTATE_LOCK as i32;
        WTSFreeMemory(buf.0 as *mut core::ffi::c_void);
        locked
    }
}

#[cfg(not(windows))]
pub fn session_locked() -> bool {
    false
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use windows::Security::Credentials::UI::{UserConsentVerificationResult as R, UserConsentVerifierAvailability as A};

    #[test]
    fn only_three_answers_fall_back_to_two_presses() {
        for a in [A::NotConfiguredForUser, A::DeviceNotPresent, A::DisabledByPolicy] {
            assert_eq!(from_availability(Ok(a)), Some(Verdict::Unavailable), "{a:?}");
        }
        assert_eq!(from_availability(Ok(A::Available)), None, "使える＝確かめへ進む");
        assert!(matches!(from_availability(Ok(A::DeviceBusy)), Some(Verdict::Refused(w)) if w.contains("使用中")), "使用中は 2 回押しにしない");
        assert!(matches!(from_availability(Err(windows::core::Error::empty())), Some(Verdict::Refused(_))), "呼べないも断る");
        assert_eq!(from_result(Ok(R::Verified)), Verdict::Verified);
        for r in [R::NotConfiguredForUser, R::DeviceNotPresent, R::DisabledByPolicy] {
            assert_eq!(from_result(Ok(r)), Verdict::Unavailable, "{r:?}");
        }
        for r in [R::DeviceBusy, R::Canceled, R::RetriesExhausted] {
            assert!(matches!(from_result(Ok(r)), Verdict::Refused(_)), "{r:?}");
        }
        assert!(matches!(from_result(Err(windows::core::Error::empty())), Verdict::Refused(_)));
    }

    #[test]
    fn session_lock_check_does_not_panic() {
        // 試験の間は画面はロックされていない前提（読めなければ false）
        let _ = session_locked();
    }
}
