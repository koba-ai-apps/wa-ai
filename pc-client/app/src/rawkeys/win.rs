//! Windows の側: 低水準フックのスレッド（付ける・外す・鼓動の伝言）と、相手のウィンドウの手続き（鼓動・フォーカスの失い・落ちた道）。
//! 試験はここを通さない（本物の全体フックを付けない）。値の読み替えと判断は `winmsg`。

use super::{Click, Decider, PROBE_MS, Platform, Raw, RawKeys, VkSet, scan, vk_set, winmsg};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex, OnceLock};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::{GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, GetLastInputInfo, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, LASTINPUTINFO, MAPVK_VK_TO_VSC_EX, MapVirtualKeyW, SendInput, VIRTUAL_KEY};
use windows::Win32::UI::Input::{GetRegisteredRawInputDevices, RAWINPUTDEVICE, RIDEV_REMOVE, RegisterRawInputDevices};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, CallWindowProcW, DefWindowProcW, DispatchMessageW, GW_HWNDNEXT, GWL_EXSTYLE, GWLP_WNDPROC, GetForegroundWindow, GetMessageExtraInfo, GetMessageTime, GetMessageW, GetTopWindow, GetWindow, GetWindowLongW, GetWindowRect, GetWindowThreadProcessId, HC_ACTION,
    HHOOK, IsWindowVisible, KBDLLHOOKSTRUCT, KillTimer, MSG, MSLLHOOKSTRUCT, PM_NOREMOVE, PeekMessageW, PostMessageW, PostThreadMessageW, RegisterWindowMessageW, SPI_GETKEYBOARDDELAY, SPI_GETKEYBOARDSPEED, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetTimer, SetWindowLongPtrW, SetWindowsHookExW,
    SystemParametersInfoW, UnhookWindowsHookEx, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_ACTIVATE, WM_APP, WM_CHAR, WM_DEADCHAR, WM_KEYDOWN, WM_KEYUP, WM_KILLFOCUS, WM_NCDESTROY, WM_SYSCHAR, WM_SYSDEADCHAR, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_TIMER, WM_USER, WNDPROC,
};
use windows::core::w;

const M_HOOK: u32 = WM_APP + 1;
const M_UNHOOK: u32 = WM_APP + 2;
/// 画面のスレッドの鼓動を頼む間（ms）。
const BEAT_MS: u32 = 100;
/// 一番上のウィンドウを探してたどる上限。
const WALK_MAX: usize = 4096;

/// フックとウィンドウの手続きが見る物（1 つだけ）。
static KEYS: OnceLock<Arc<RawKeys>> = OnceLock::new();

thread_local! {
    static HOOK_DEC: RefCell<Decider> = const { RefCell::new(Decider::new()) };
    static WINDOW_DEC: RefCell<Decider> = const { RefCell::new(Decider::new()) };
}

pub(super) fn system(wake: Arc<dyn Fn() + Send + Sync>) -> Arc<RawKeys> {
    let keys = RawKeys::new(Box::new(Win::default()), wake);
    let _ = KEYS.set(keys.clone());
    keys
}

/// 鼓動の伝言の番号（ほかの物とぶつからない登録の伝言）。
fn beat_message() -> u32 {
    static BEAT: OnceLock<u32> = OnceLock::new();
    // SAFETY: 固定の字の登録
    *BEAT.get_or_init(|| unsafe { RegisterWindowMessageW(w!("waai.rawkeys.beat")) })
}

fn hwnd(h: isize) -> HWND {
    HWND(h as *mut core::ffi::c_void)
}

fn foreground() -> isize {
    // SAFETY: 引数なし
    unsafe { GetForegroundWindow() }.0 as isize
}

#[derive(Default)]
struct Win {
    thread: OnceLock<u32>,
}

impl Win {
    /// フックのスレッド（初めて頼まれた時に起こし、伝言の輪を回し続ける）。
    fn thread_id(&self) -> u32 {
        *self.thread.get_or_init(|| {
            let (tx, rx) = channel();
            let spawned = std::thread::Builder::new().name("raw-hook".into()).spawn(move || hook_loop(&tx));
            match spawned {
                Ok(_) => rx.recv().unwrap_or(0),
                Err(_) => 0,
            }
        })
    }

    fn post(&self, message: u32, w: usize) -> bool {
        let tid = self.thread_id();
        // SAFETY: 自分で起こしたスレッドの番号への伝言（値だけ）
        tid != 0 && unsafe { PostThreadMessageW(tid, message, WPARAM(w), LPARAM(0)) }.is_ok()
    }
}

fn hook_loop(ready: &std::sync::mpsc::Sender<u32>) {
    let mut msg = MSG::default();
    // SAFETY: このスレッドの伝言の列を作る・優先度を上げる（描き込みが重い間もフックがすぐ返る）
    unsafe {
        let _ = PeekMessageW(&mut msg, None, WM_USER, WM_USER, PM_NOREMOVE);
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
    }
    // SAFETY: 自分の番号
    let _ = ready.send(unsafe { GetCurrentThreadId() });
    let mut hooks: Option<(HHOOK, HHOOK)> = None;
    let mut timer = 0usize;
    // 付けた直後の確かめの期限の時計
    let mut probe = 0usize;
    let mut target = 0isize;
    // SAFETY: このスレッドの伝言の輪
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 > 0 {
        match msg.message {
            M_HOOK => {
                target = msg.wParam.0 as isize;
                let fresh = hooks.is_none();
                if fresh {
                    hooks = install();
                }
                if let Some(keys) = KEYS.get() {
                    keys.hook_result(hooks.is_some());
                    if fresh && hooks.is_some() && keys.probe_begin() {
                        // 打つ前に期限を始める（打ちの中でフックが呼ばれる）
                        // SAFETY: ウィンドウの無いこのスレッドの時計
                        probe = unsafe { SetTimer(None, 0, PROBE_MS, None) };
                        send_probe();
                    }
                }
                if hooks.is_some() && timer == 0 {
                    // SAFETY: ウィンドウの無いこのスレッドの時計
                    timer = unsafe { SetTimer(None, 0, BEAT_MS, None) };
                }
            }
            M_UNHOOK => {
                if let Some((k, m)) = hooks.take() {
                    // SAFETY: 自分で付けたフック
                    let _ = unsafe { UnhookWindowsHookEx(k) };
                    // SAFETY: 同上
                    let _ = unsafe { UnhookWindowsHookEx(m) };
                }
                if timer != 0 {
                    // SAFETY: 自分の時計
                    let _ = unsafe { KillTimer(None, timer) };
                    timer = 0;
                }
                if probe != 0 {
                    // SAFETY: 自分の時計
                    let _ = unsafe { KillTimer(None, probe) };
                    probe = 0;
                }
            }
            WM_TIMER if probe != 0 && msg.wParam.0 == probe => {
                // SAFETY: 自分の時計
                let _ = unsafe { KillTimer(None, probe) };
                probe = 0;
                // フックの呼びは伝言（時計より先に届く）: ここまでに見えていなければ呼ばれていない
                if let Some(keys) = KEYS.get() {
                    keys.probe_timeout();
                }
            }
            WM_TIMER => {
                // SAFETY: 取っ手が無効なら失敗するだけ
                let _ = unsafe { PostMessageW(Some(hwnd(target)), beat_message(), WPARAM(0), LPARAM(0)) };
            }
            _ => {
                // SAFETY: このスレッドの伝言
                unsafe { DispatchMessageW(&msg) };
            }
        }
    }
}

fn install() -> Option<(HHOOK, HHOOK)> {
    // SAFETY: この exe の取っ手
    let module = unsafe { GetModuleHandleW(None) }.ok()?;
    // SAFETY: 手続きはこの exe の中の静的な関数
    let keyboard = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(key_proc), Some(module.into()), 0) }.ok()?;
    // SAFETY: 同上
    match unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), Some(module.into()), 0) } {
        Ok(mouse) => Some((keyboard, mouse)),
        Err(_) => {
            // SAFETY: 今付けたフック
            let _ = unsafe { UnhookWindowsHookEx(keyboard) };
            None
        }
    }
}

/// フックが呼ばれる事を確かめる打ち: 割り当ての無い仮想キーを、自分の印を付けて押して離す（`key_proc` が呑む）。
/// 害が無い訳: `PROBE_VK` はどの配列・アプリも使わない番号で、字もメニューも出ない・押したままにならない（押しと離しを 1 回で打つ）。
/// 呼ばれないフックだった時だけ手元の手前のウィンドウ（このアプリ）に届くが、ウィンドウの手続きは自分の印の物を相手へ送らない。
fn send_probe() {
    let key = |flags: KEYBD_EVENT_FLAGS| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(winmsg::PROBE_VK), wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: winmsg::PROBE_MARK } } };
    // SAFETY: 2 つの事象の並びと、その 1 つの大きさ
    let _ = unsafe { SendInput(&[key(KEYBD_EVENT_FLAGS(0)), key(KEYEVENTF_KEYUP)], core::mem::size_of::<INPUT>() as i32) };
}

/// このプロセスの Raw Input の登録（分からなければ None）。
fn raw_devices() -> Option<Vec<RAWINPUTDEVICE>> {
    let size = core::mem::size_of::<RAWINPUTDEVICE>() as u32;
    let mut count = 0u32;
    // SAFETY: 出力の先が無い呼びは、数だけを返す
    if unsafe { GetRegisteredRawInputDevices(None, &mut count, size) } == u32::MAX {
        return None;
    }
    let mut list = vec![RAWINPUTDEVICE::default(); count as usize];
    if list.is_empty() {
        return Some(list);
    }
    // SAFETY: `count` 個分の出力の先
    let got = unsafe { GetRegisteredRawInputDevices(Some(list.as_mut_ptr()), &mut count, size) };
    (got != u32::MAX).then(|| {
        list.truncate(got as usize);
        list
    })
}

/// 汎用の入力（usage page 1）のキーボード（usage 6）。
fn is_keyboard(d: &RAWINPUTDEVICE) -> bool {
    d.usUsagePage == 1 && d.usUsage == 6
}

/// このプロセスがキーボードの Raw Input を登録しているか（分からなければ、している側）。
pub(super) fn keyboard_raw_input_registered() -> bool {
    raw_devices().is_none_or(|list| list.iter().any(is_keyboard))
}

/// キーボードの分だけ登録を外す（マウスは残す＝egui の `MouseMotion`）。返り値＝外れている。
fn free_keyboard_raw_input() -> bool {
    if keyboard_raw_input_registered() {
        let remove = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 6, dwFlags: RIDEV_REMOVE, hwndTarget: HWND::default() };
        // SAFETY: 1 つの登録の外し（`RIDEV_REMOVE` はウィンドウの取っ手を持たない）
        let _ = unsafe { RegisterRawInputDevices(&[remove], core::mem::size_of::<RAWINPUTDEVICE>() as u32) };
    }
    !keyboard_raw_input_registered()
}

/// 低水準キーボードフック。**待たない・確保しない・錠を取らない**（`RawKeys::hook_key`）。
unsafe extern "system" fn key_proc(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        if let Some(keys) = KEYS.get() {
            // SAFETY: HC_ACTION の時の lParam は KBDLLHOOKSTRUCT（この呼びの間だけ有効）
            let k = unsafe { &*(lp.0 as *const KBDLLHOOKSTRUCT) };
            // 確かめの打ちは呑む（操作をやめた後に届いても）
            if keys.hook_probe(k.dwExtraInfo) {
                return LRESULT(1);
            }
            if !keys.armed() {
                // SAFETY: 次のフックへそのまま渡す
                return unsafe { CallNextHookEx(None, code, wp, lp) };
            }
            let flags = k.flags.0;
            let mut raw = winmsg::raw_from_hook(k.vkCode, k.scanCode, flags, k.time, k.dwExtraInfo);
            // 試しの道具: 日本語入力のキーと字にならないキーだけ、フックに見えた値のまま控える
            #[cfg(feature = "ime-trace")]
            if foreground() == keys.target() {
                super::trace::record(super::trace::Via::Hook, k.vkCode, k.scanCode, flags, k.time, raw.own);
            }
            if raw.scan == 0 && raw.vk != scan::VK_PACKET {
                // 番号の無い作り物の入力: 仮想キーから引く
                // SAFETY: 値だけの問い合わせ
                let v = unsafe { MapVirtualKeyW(k.vkCode, MAPVK_VK_TO_VSC_EX) };
                (raw.scan, raw.extended) = (v & 0xFF, v & 0xFF00 == 0xE000);
            }
            let fg = foreground();
            let swallow = HOOK_DEC.with(|d| d.try_borrow_mut().is_ok_and(|mut d| keys.hook_key(&mut d, raw, fg)));
            if swallow {
                return LRESULT(1);
            }
        }
    }
    // SAFETY: 次のフックへそのまま渡す
    unsafe { CallNextHookEx(None, code, wp, lp) }
}

/// 低水準マウスフック: ボタンとホイールの印と、欄の外の押しの見分けだけ（動きは読まない・いつも次へ渡す）。
unsafe extern "system" fn mouse_proc(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let msg = wp.0 as u32;
    if code == HC_ACTION as i32 && winmsg::is_hook_mouse(msg) {
        if let Some(keys) = KEYS.get().filter(|k| k.armed()) {
            // SAFETY: HC_ACTION の時の lParam は MSLLHOOKSTRUCT（この呼びの間だけ有効）
            let m = unsafe { &*(lp.0 as *const MSLLHOOKSTRUCT) };
            let place = if winmsg::is_button_down(msg) { place_of(keys, m.pt) } else { None };
            let fg = foreground();
            if winmsg::is_press_or_wheel(msg) {
                // キーのフックと同じスレッド＝同じ覚え
                HOOK_DEC.with(|d| {
                    if let Ok(mut d) = d.try_borrow_mut() {
                        keys.hook_press(&mut d, fg, place);
                    }
                });
            }
            keys.hook_mouse(fg, m.time, place);
        }
    }
    // SAFETY: 次のフックへそのまま渡す
    unsafe { CallNextHookEx(None, code, wp, lp) }
}

/// 画面の点 `at` を押した所が、欄の中か。**ウィンドウへの伝言を送らない呼びだけ**（画面のスレッドが固まっていてもマウスを止めない）。
fn place_of(keys: &RawKeys, at: POINT) -> Option<bool> {
    let target = hwnd(keys.target());
    let mut p = at;
    // SAFETY: 値の問い合わせ（取っ手が無効なら失敗するだけ）
    if !unsafe { ScreenToClient(target, &mut p) }.as_bool() {
        return None;
    }
    let top = match top_at(at) {
        None => winmsg::Top::Nothing,
        Some(h) if h == target => winmsg::Top::Target,
        // SAFETY: 値の問い合わせ
        Some(h) if unsafe { GetWindowThreadProcessId(h, None) } == unsafe { GetWindowThreadProcessId(target, None) } => winmsg::Top::Own,
        // SAFETY: 値の問い合わせ
        Some(h) => winmsg::other_top(unsafe { GetWindowLongW(h, GWL_EXSTYLE) } as u32, window_has(target, at)),
    };
    winmsg::place(top, keys.area_contains(p.x, p.y))
}

/// 画面の点 `at` で一番上のウィンドウ（上から順にたどる。`WindowFromPoint` は相手のウィンドウへの伝言を送るので使わない）。
fn top_at(at: POINT) -> Option<HWND> {
    // SAFETY: 値の問い合わせ
    let mut h = unsafe { GetTopWindow(None) }.ok()?;
    for _ in 0..WALK_MAX {
        // SAFETY: 取っ手が無効なら失敗するだけ
        if unsafe { IsWindowVisible(h) }.as_bool() && window_has(h, at) && winmsg::hittable(unsafe { GetWindowLongW(h, GWL_EXSTYLE) } as u32, cloaked(h)) {
            return Some(h);
        }
        // SAFETY: 同上
        h = unsafe { GetWindow(h, GW_HWNDNEXT) }.ok()?;
    }
    None
}

/// 別の仮想デスクトップなどで隠されている。
fn cloaked(h: HWND) -> bool {
    let mut value = 0u32;
    // SAFETY: 出力は 1 つの DWORD
    let got = unsafe { DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut value as *mut u32 as *mut core::ffi::c_void, core::mem::size_of::<u32>() as u32) };
    got.is_ok() && value != 0
}

fn window_has(h: HWND, at: POINT) -> bool {
    let mut r = RECT::default();
    // SAFETY: 出力は 1 つの四角
    unsafe { GetWindowRect(h, &mut r) }.is_ok() && winmsg::inside([r.left, r.top, r.right, r.bottom], at.x, at.y)
}

// ------------------------------------------------------------ 相手のウィンドウの手続き

static PREV: Mutex<Option<HashMap<isize, isize>>> = Mutex::new(None);

/// ウィンドウ `h` の手続きの前に見る物を入れる（入れ済みなら何もしない）。画面のスレッドから呼ぶ。
pub(super) fn subclass(h: isize) {
    let Ok(mut map) = PREV.lock() else { return };
    let map = map.get_or_insert_with(HashMap::new);
    if h == 0 || map.contains_key(&h) {
        return;
    }
    let new: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT = window_proc;
    // SAFETY: このスレッドのウィンドウの手続きを差し替える。前の手続きは控え、`WM_NCDESTROY` までは呼び続ける
    let prev = unsafe { SetWindowLongPtrW(hwnd(h), GWLP_WNDPROC, new as usize as isize) };
    if prev != 0 {
        map.insert(h, prev);
    }
}

/// 今のキーの伝言 → 事象。
fn message_raw(msg: u32, wp: WPARAM, lp: LPARAM) -> Raw {
    // SAFETY: 今の伝言の時刻と印
    let (time, extra) = unsafe { (GetMessageTime() as u32, GetMessageExtraInfo().0 as usize) };
    winmsg::raw_from_message(wp.0 as u32, lp.0 as u32, matches!(msg, WM_KEYUP | WM_SYSKEYUP), time, extra)
}

/// 試しの道具: ウィンドウ `key` に届いたキーを控える（操作していない間は、このウィンドウが手前の時だけ）。
#[cfg(feature = "ime-trace")]
fn trace_window_key(keys: &RawKeys, key: isize, raw: Raw) {
    let here = keys.armed() && keys.target() == key;
    if let Some(via) = super::trace::window_via(here, keys.fallback(), foreground() == key) {
        super::trace::record(via, raw.vk, raw.scan, super::trace::message_flags(&raw), raw.time, raw.own);
    }
}

/// キーの伝言（押し・離し）。外された事の見分けと、落ちた道の事象。返り値＝egui へ渡さない。
fn window_key(keys: &RawKeys, msg: u32, wp: WPARAM, lp: LPARAM) -> bool {
    let raw = message_raw(msg, wp, lp);
    if !raw.own {
        keys.window_key(raw.time);
    }
    // 外されたと分かった回の事象は、予備の道の印になる
    #[cfg(feature = "ime-trace")]
    trace_window_key(keys, keys.target(), raw);
    keys.fallback() && WINDOW_DEC.with(|d| d.try_borrow_mut().is_ok_and(|mut d| keys.fallback_key(&mut d, raw)))
}

/// マウスの伝言の時刻（と落ちた道の欄の外の押し）を控える。
fn window_mouse(keys: &RawKeys, click: Click) {
    // SAFETY: 今の伝言の時刻
    let time = unsafe { GetMessageTime() } as u32;
    let place = match click {
        Click::At(x, y) => Some(keys.area_contains(x, y)),
        Click::Frame => Some(false),
        Click::Other => None,
    };
    keys.window_mouse(time, place);
}

unsafe extern "system" fn window_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let key = h.0 as isize;
    if let Some(keys) = KEYS.get() {
        if msg == beat_message() {
            keys.beat();
            return LRESULT(0);
        }
        match msg {
            WM_KILLFOCUS => keys.focus_lost(key),
            WM_ACTIVATE if wp.0 & 0xFFFF == 0 => keys.focus_lost(key),
            WM_KEYDOWN | WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP if keys.armed() && keys.target() == key => {
                if window_key(keys, msg, wp, lp) {
                    return LRESULT(0);
                }
            }
            #[cfg(feature = "ime-trace")]
            WM_KEYDOWN | WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP => trace_window_key(keys, key, message_raw(msg, wp, lp)),
            WM_CHAR |WM_SYSCHAR | WM_DEADCHAR | WM_SYSDEADCHAR if keys.fallback() && keys.target() == key => return LRESULT(0),
            _ => {
                if keys.armed() && keys.target() == key {
                    if let Some(click) = winmsg::window_click(msg, lp.0 as u32) {
                        window_mouse(keys, click);
                    }
                }
            }
        }
    }
    let prev = PREV.lock().ok().and_then(|m| m.as_ref().and_then(|m| m.get(&key).copied()));
    if msg == WM_NCDESTROY {
        if let Ok(mut m) = PREV.lock() {
            if let Some(m) = m.as_mut() {
                m.remove(&key);
            }
        }
    }
    match prev {
        // SAFETY: `prev` は差し替える前にウィンドウが持っていた手続き
        Some(p) => unsafe { CallWindowProcW(core::mem::transmute::<isize, WNDPROC>(p), h, msg, wp, lp) },
        // SAFETY: 既定の手続き
        None => unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
}

impl Platform for Win {
    fn free_keyboard(&self) -> bool {
        free_keyboard_raw_input()
    }

    fn watch(&self, h: isize) {
        subclass(h);
    }

    fn last_input_ms(&self) -> Option<u32> {
        let mut info = LASTINPUTINFO { cbSize: core::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        // SAFETY: 大きさを入れた 1 つの出力
        unsafe { GetLastInputInfo(&mut info) }.as_bool().then_some(info.dwTime)
    }

    fn hook(&self, h: isize) {
        subclass(h);
        if !self.post(M_HOOK, h as usize) {
            if let Some(keys) = KEYS.get() {
                keys.hook_result(false);
            }
        }
    }

    fn unhook(&self) {
        // スレッドを起こしていなければ、付けた物も無い
        if self.thread.get().is_some() {
            self.post(M_UNHOOK, 0);
        }
    }

    fn held_keys(&self) -> VkSet {
        let mut held = [0; 4];
        for vk in 1..255 {
            // SAFETY: 仮想キーの番号だけ
            if unsafe { GetAsyncKeyState(vk) } < 0 {
                vk_set(&mut held, vk as u32);
            }
        }
        held
    }

    fn is_down(&self, vk: u32) -> bool {
        // SAFETY: 仮想キーの番号だけ
        unsafe { GetAsyncKeyState(vk as i32) < 0 }
    }

    fn repeat_ms(&self) -> u32 {
        let mut delay = 1i32;
        // SAFETY: 出力は 1 つの int（0〜3＝250〜1000ms）
        let _ = unsafe { SystemParametersInfoW(SPI_GETKEYBOARDDELAY, 0, Some(&mut delay as *mut i32 as *mut core::ffi::c_void), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
        (delay.clamp(0, 3) as u32 + 1) * 250 + 100
    }

    fn repeat_every_ms(&self) -> u32 {
        let mut speed = 31u32;
        // SAFETY: 出力は 1 つの DWORD（0〜31）
        let _ = unsafe { SystemParametersInfoW(SPI_GETKEYBOARDSPEED, 0, Some(&mut speed as *mut u32 as *mut core::ffi::c_void), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
        winmsg::repeat_every_ms(speed)
    }

    fn foreground_window(&self) -> Option<isize> {
        let h = foreground();
        // SAFETY: 取っ手が無効なら 0 を返すだけ
        (h != 0 && unsafe { GetWindowThreadProcessId(hwnd(h), None) } == unsafe { GetCurrentThreadId() }).then_some(h)
    }

    fn front_window(&self) -> Option<isize> {
        Some(foreground())
    }

    fn tick_ms(&self) -> u32 {
        // SAFETY: 引数なし
        unsafe { GetTickCount() }
    }
}

/// 本物のフックも打ちも使わない。Raw Input の登録はこの試験のプロセスの中だけの物（ウィンドウは作らない）。
#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::Input::RAWINPUTDEVICE_FLAGS;

    fn register(usage: u16, flags: RAWINPUTDEVICE_FLAGS) {
        let d = RAWINPUTDEVICE { usUsagePage: 1, usUsage: usage, dwFlags: flags, hwndTarget: HWND::default() };
        // SAFETY: 1 つの登録（ウィンドウの取っ手なし）
        unsafe { RegisterRawInputDevices(&[d], core::mem::size_of::<RAWINPUTDEVICE>() as u32) }.expect("登録");
    }

    fn has(usage: u16) -> bool {
        raw_devices().expect("一覧").iter().any(|d| d.usUsagePage == 1 && d.usUsage == usage)
    }

    #[test]
    fn only_the_keyboard_raw_input_is_removed_before_the_hook_is_attached() {
        // winit がイベントループを作る時と同じ組（マウスとキーボード）
        register(2, RAWINPUTDEVICE_FLAGS(0));
        register(6, RAWINPUTDEVICE_FLAGS(0));
        assert!(has(2) && has(6) && keyboard_raw_input_registered());
        assert!(free_keyboard_raw_input(), "外れた");
        assert!(!has(6) && !keyboard_raw_input_registered(), "キーボードは外れている");
        assert!(has(2), "マウスは残す（egui の MouseMotion）");
        // 無い時に呼んでも同じ
        assert!(free_keyboard_raw_input());
        // また登録されても、次に始める時に外す
        register(6, RAWINPUTDEVICE_FLAGS(0));
        assert!(keyboard_raw_input_registered() && free_keyboard_raw_input() && !has(6));
        register(2, RIDEV_REMOVE);
    }
}
