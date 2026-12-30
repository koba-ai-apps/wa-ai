//! ウィンドウの位置まわり（会話のウィンドウを Wa-Ai の外へ出す）。
//! - 画面に依らない決め（上の半分・試験できる）: 吸い付く位置（`snap_delta`）・覚えた位置の戻し方（`restore_rect`）・出す位置（`float_rect_at`・`cascade_rect`）。
//! - Windows の呼び（下の半分）: モニターの一覧・ウィンドウの探し方・置き方・動かしている間の吸い付き（`WM_MOVING` をウィンドウの手続きで受けて、動かす四角を直接直す）。
//! - 座標は全部「物理ピクセル」（仮想デスクトップの座標・モニターごとの DPI に依らない）。egui の点との換算は呼ぶ側（`ui/floats.rs`）が `pts_to_px`・`px_to_pts` でする。
//!   モニターをまたぐ時の DPI の違いを egui の点でやり直さないよう、置く・測るはウィンドウの取っ手（HWND）へ物理ピクセルのまま渡す。

use serde::{Deserialize, Serialize};

/// ウィンドウの縁が近づいたら吸い付く距離（物理ピクセル）。
pub const SNAP_PX: i32 = 12;
/// 「くっ付いている」と見る縁の隙間（物理ピクセル）。吸い付いたウィンドウは縁がぴったり合う＝見えない縁の丸め（1〜2 px）までを許す。
pub const STICK_PX: i32 = 2;
/// 覚えた位置が「見える」と言える、ウィンドウの上のバーの高さ（物理ピクセル・帯の一部でもモニターに入っていれば、つかんで動かせる）。
const TITLE_BAND: i32 = 40;
/// 上のバーのうち、モニターに入っていてほしい横幅（物理ピクセル）。
const MIN_VISIBLE_W: i32 = 100;
/// ウィンドウの見えない縁（Windows 以前の影の分・物理ピクセル）の許し: 作業領域からこれだけはみ出していても動かさない。
const BORDER_TOL: i32 = 16;
/// 出すウィンドウの大きさの下限（点）。
pub const MIN_W_PT: f32 = 420.0;
pub const MIN_H_PT: f32 = 360.0;

/// 物理ピクセルの四角（左・上・右・下。右と下は含まない）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PRect {
    pub l: i32,
    pub t: i32,
    pub r: i32,
    pub b: i32,
}

impl PRect {
    pub fn new(l: i32, t: i32, r: i32, b: i32) -> Self {
        Self { l, t, r, b }
    }

    pub fn from_size(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { l: x, t: y, r: x + w, b: y + h }
    }

    pub fn w(&self) -> i32 {
        self.r - self.l
    }

    pub fn h(&self) -> i32 {
        self.b - self.t
    }

    pub fn shifted(self, dx: i32, dy: i32) -> Self {
        Self { l: self.l + dx, t: self.t + dy, r: self.r + dx, b: self.b + dy }
    }

    /// 重なる面積（重ならなければ 0）。
    pub fn overlap_area(&self, o: &PRect) -> i64 {
        let w = (self.r.min(o.r) - self.l.max(o.l)).max(0) as i64;
        let h = (self.b.min(o.b) - self.t.max(o.t)).max(0) as i64;
        w * h
    }

    pub fn is_sane(&self) -> bool {
        self.w() > 0 && self.h() > 0 && self.w() < 100_000 && self.h() < 100_000
    }
}

/// モニター1枚（作業領域＝タスクバーを除いた所）と、その拡大率（％・96 DPI が 100）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Monitor {
    pub work: PRect,
    pub scale: u32,
    pub primary: bool,
}

/// egui の点 → 物理ピクセル（`ppp` はそのウィンドウの `pixels_per_point`）。
pub fn pts_to_px(pts: f32, ppp: f32) -> i32 {
    (pts * ppp).round() as i32
}

/// 物理ピクセル → egui の点。
pub fn px_to_pts(px: i32, ppp: f32) -> f32 {
    px as f32 / ppp.max(0.01)
}

/// 長さを、拡大率 `from`（％）のモニターから `to` のモニターへ換算する。
pub fn rescale(len: i32, from: u32, to: u32) -> i32 {
    if from == 0 || to == 0 || from == to {
        return len;
    }
    (len as i64 * to as i64 / from as i64) as i32
}

// ---------------------------------------------------------------- 吸い付く

/// 動かしているウィンドウ `m`（見えている縁の四角）が、ほかのウィンドウ `others`・モニターの作業領域 `monitors` の縁に `thr` 以内に近づいたら、縁がぴったり揃う分の動き（dx, dy）。
/// - ウィンドウどうし: 隣に付く（`m` の左が相手の右・`m` の右が相手の左）と、同じ側の縁を揃える（左どうし・右どうし）。もう一方の向きでも `thr` 以内に近い（離れたウィンドウの縁には寄せない）時だけ。
/// - モニター: 乗っているモニターの上下左右の縁（作業領域の内側）へ。乗っていないモニターへは寄せない。
/// - 各向きで、動きが一番小さい候補を選ぶ。どれも `thr` を越えていれば 0。
pub fn snap_delta(m: PRect, others: &[PRect], monitors: &[PRect], thr: i32) -> (i32, i32) {
    let mut bx: Option<i32> = None;
    let mut by: Option<i32> = None;
    fn take(slot: &mut Option<i32>, d: i32, thr: i32) {
        if d.abs() <= thr && slot.is_none_or(|b| d.abs() < b.abs()) {
            *slot = Some(d);
        }
    }
    for o in others {
        let near_y = m.t <= o.b + thr && m.b >= o.t - thr;
        let near_x = m.l <= o.r + thr && m.r >= o.l - thr;
        if near_y {
            for d in [o.r - m.l, o.l - m.r, o.l - m.l, o.r - m.r] {
                take(&mut bx, d, thr);
            }
        }
        if near_x {
            for d in [o.b - m.t, o.t - m.b, o.t - m.t, o.b - m.b] {
                take(&mut by, d, thr);
            }
        }
    }
    for mon in monitors {
        if m.overlap_area(mon) == 0 {
            continue;
        }
        for d in [mon.l - m.l, mon.r - m.r] {
            take(&mut bx, d, thr);
        }
        for d in [mon.t - m.t, mon.b - m.b] {
            take(&mut by, d, thr);
        }
    }
    (bx.unwrap_or(0), by.unwrap_or(0))
}

/// `snap_delta` に Shift を加えた物: Shift を押している間は吸い付かない（0, 0）。
pub fn snap_move(shift: bool, m: PRect, others: &[PRect], monitors: &[PRect], thr: i32) -> (i32, i32) {
    if shift {
        return (0, 0);
    }
    snap_delta(m, others, monitors, thr)
}

/// 2 枚のウィンドウ（見えている縁の四角）が、縁を合わせてくっ付いているか。吸い付きの「隣に付く」（`snap_delta` の 1 つ目の候補＝左右・上下で縁が合う）と同じ縁の見方で、
/// 向かい合う縁の隙間が `tol` 以内で、もう一方の向きでは実際に重なっている（角が触れるだけ・離れたウィンドウの縁が揃うだけではくっ付きと見ない）。
pub fn stuck(a: PRect, b: PRect, tol: i32) -> bool {
    let overlap_y = a.t.max(b.t) < a.b.min(b.b);
    let overlap_x = a.l.max(b.l) < a.r.min(b.r);
    (overlap_y && ((a.r - b.l).abs() <= tol || (b.r - a.l).abs() <= tol)) || (overlap_x && ((a.b - b.t).abs() <= tol || (b.b - a.t).abs() <= tol))
}

/// 動かしている途中で、吸い付きとくっ付いたウィンドウを止めるか（ウィンドウの大きさが 2 px より変わった・下のモニターの拡大率が替わった）。
/// 拡大率の分からない（0）時は大きさだけで見る。
pub fn froze_by(start: (i32, i32), start_scale: u32, now: (i32, i32), now_scale: u32) -> bool {
    (start.0 - now.0).abs() > 2 || (start.1 - now.1).abs() > 2 || (start_scale != 0 && now_scale != 0 && start_scale != now_scale)
}

/// `leader` 番のウィンドウとくっ付いているウィンドウ（くっ付き先のさらに先も・つながった全部）の番号。`leader` 自身は含めない。
pub fn stuck_group(leader: usize, rects: &[PRect], tol: i32) -> Vec<usize> {
    if leader >= rects.len() {
        return Vec::new();
    }
    let mut seen = vec![false; rects.len()];
    let mut order = Vec::new();
    let mut queue = vec![leader];
    seen[leader] = true;
    while let Some(i) = queue.pop() {
        for j in 0..rects.len() {
            if !seen[j] && stuck(rects[i], rects[j], tol) {
                seen[j] = true;
                order.push(j);
                queue.push(j);
            }
        }
    }
    order.sort_unstable();
    order
}

/// ウィンドウの四角 `win`（外形）がモニターの全体 `screen` を覆っている（全画面）。
pub fn covers_screen(win: PRect, screen: PRect) -> bool {
    win.l <= screen.l && win.t <= screen.t && win.r >= screen.r && win.b >= screen.b
}

/// `leader` 番のウィンドウを引く時に一緒に動かすウィンドウ（`stuck_group`）。`pinned`＝最大化・全画面のウィンドウは一緒に動かさず、その先へもつながない
/// （引いている `leader` 自身は数える）。
pub fn drag_group(leader: usize, rects: &[PRect], pinned: &[bool], tol: i32) -> Vec<usize> {
    let free: Vec<usize> = (0..rects.len()).filter(|i| *i == leader || !pinned.get(*i).copied().unwrap_or(false)).collect();
    let Some(at) = free.iter().position(|i| *i == leader) else { return Vec::new() };
    let shown: Vec<PRect> = free.iter().map(|i| rects[*i]).collect();
    stuck_group(at, &shown, tol).into_iter().map(|j| free[j]).collect()
}

/// 四角の中に点 (x, y) があるか（物理ピクセル・右と下は含まない）。
pub fn point_in(r: PRect, x: i32, y: i32) -> bool {
    x >= r.l && x < r.r && y >= r.t && y < r.b
}

// ---------------------------------------------------------------- 置く位置

/// `r` に一番多く重なるモニター（どれにも重ならなければ None）。
pub fn monitor_of(r: PRect, mons: &[Monitor]) -> Option<&Monitor> {
    mons.iter().filter(|m| r.overlap_area(&m.work) > 0).max_by_key(|m| r.overlap_area(&m.work))
}

/// 点 (x, y) を含む（無ければ一番近い）モニター。モニターが無ければ None。
pub fn monitor_at(x: i32, y: i32, mons: &[Monitor]) -> Option<&Monitor> {
    let dist = |m: &Monitor| {
        let dx = (m.work.l - x).max(0).max(x - m.work.r + 1).max(0) as i64;
        let dy = (m.work.t - y).max(0).max(y - m.work.b + 1).max(0) as i64;
        dx * dx + dy * dy
    };
    mons.iter().min_by_key(|m| dist(m))
}

fn primary_of(mons: &[Monitor]) -> Option<&Monitor> {
    mons.iter().find(|m| m.primary).or(mons.first())
}

/// ウィンドウの上のバーが、どれかのモニターの作業領域に十分入っているか（入っていれば、つかんで動かせる）。
pub fn title_reachable(r: PRect, mons: &[Monitor]) -> bool {
    let band = PRect::new(r.l, r.t, r.r, r.t + TITLE_BAND.min(r.h()));
    mons.iter().any(|m| {
        let w = band.r.min(m.work.r) - band.l.max(m.work.l);
        let h = band.b.min(m.work.b) - band.t.max(m.work.t);
        w >= MIN_VISIBLE_W.min(r.w()) && h >= TITLE_BAND / 2
    })
}

/// `r` を作業領域 `work` に収める: 大きさは作業領域（と見えない縁の分）を越えない・位置は縁からはみ出さない（見えない縁の分は許す）。
pub fn fit_in(r: PRect, work: PRect) -> PRect {
    let w = r.w().min(work.w() + 2 * BORDER_TOL);
    let h = r.h().min(work.h() + BORDER_TOL);
    let l = r.l.clamp(work.l - BORDER_TOL, (work.r - w + BORDER_TOL).max(work.l - BORDER_TOL));
    let t = r.t.clamp(work.t, (work.b - h + BORDER_TOL).max(work.t));
    PRect::from_size(l, t, w, h)
}

/// 前の起動で覚えた位置 `saved`（そのモニターの拡大率 `saved_scale`）を、今のモニターの並びに合わせて戻す。
/// - 上のバーがどれかのモニターに入っていれば、位置はそのまま（今そのモニターの拡大率が違えば大きさだけ換算し、作業領域に収める）。
/// - どのモニターにも見えない（モニターが減った・並びが変わった）なら、主のモニターの作業領域の中へ（大きさは換算して収める）。
pub fn restore_rect(saved: PRect, saved_scale: u32, mons: &[Monitor]) -> PRect {
    if mons.is_empty() || !saved.is_sane() {
        return saved;
    }
    if title_reachable(saved, mons) {
        let host = monitor_of(saved, mons).or_else(|| monitor_at(saved.l, saved.t, mons)).copied().unwrap_or(mons[0]);
        let (w, h) = (rescale(saved.w(), saved_scale, host.scale), rescale(saved.h(), saved_scale, host.scale));
        return fit_in(PRect::from_size(saved.l, saved.t, w, h), host.work);
    }
    let host = primary_of(mons).copied().unwrap_or(mons[0]);
    let (w, h) = (rescale(saved.w(), saved_scale, host.scale), rescale(saved.h(), saved_scale, host.scale));
    let (w, h) = (w.min(host.work.w()), h.min(host.work.h()));
    let (x, y) = (host.work.l + (host.work.w() - w) / 2, host.work.t + (host.work.h() - h) / 2);
    fit_in(PRect::from_size(x, y, w, h), host.work)
}

/// ウィンドウを `size`（物理ピクセル）で、頭が (x, y)（ポインターの位置）の下に来るように置く四角（ポインターのあるモニターの作業領域に収める）。
pub fn float_rect_at(x: i32, y: i32, size: (i32, i32), mons: &[Monitor]) -> PRect {
    let head = (size.1 / 20).clamp(12, 40);
    let r = PRect::from_size(x - size.0 / 2, y - head, size.0, size.1);
    match monitor_at(x, y, mons) {
        Some(m) => fit_in(r, m.work),
        None => r,
    }
}

/// メニューから出す時の位置: 本体のウィンドウ `base` の左上から斜めに `k` 枚目だけずらす（作業領域に収める）。
pub fn cascade_rect(base: PRect, k: usize, size: (i32, i32), step: i32, mons: &[Monitor]) -> PRect {
    let off = step * (k as i32 % 8 + 1);
    let r = PRect::from_size(base.l + off, base.t + off, size.0, size.1);
    match monitor_of(base, mons).or_else(|| primary_of(mons)) {
        Some(m) => fit_in(r, m.work),
        None => r,
    }
}

// ---------------------------------------------------------------- ウィンドウの動きを画面へ知らせる

/// ウィンドウを動かし終わった・大きさを変え終わった時に、画面を描き直させる物（`main.rs` が入れる＝egui の `request_repaint`）。
/// ウィンドウの動きだけでは egui が描き直さない（動かし終わっても次のマウスの動きまで位置を測れず、覚えが古いまま閉じてしまう）。
static WAKE: std::sync::OnceLock<std::sync::Arc<dyn Fn() + Send + Sync>> = std::sync::OnceLock::new();

pub fn set_wake(f: std::sync::Arc<dyn Fn() + Send + Sync>) {
    let _ = WAKE.set(f);
}

/// 本体のウィンドウの取っ手（`install_snap_for` が覚える・0 は未設定）。外のウィンドウを動かしている最中・離した時に、本体のウィンドウかを見分けるのに使う。
static MAIN_HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

#[cfg(windows)]
fn wake() {
    if let Some(f) = WAKE.get() {
        f();
    }
}

// ---------------------------------------------------------------- Windows の呼び

#[cfg(windows)]
mod win {
    use super::{MAIN_HWND, Monitor, PRect, SNAP_PX, STICK_PX, covers_screen, drag_group, snap_move};
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Mutex, OnceLock};
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
    use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_SHIFT};
    use windows::Win32::UI::WindowsAndMessaging::{
        CallWindowProcW, DefWindowProcW, EnumThreadWindows, GWLP_WNDPROC, GetCursorPos, GetWindowRect, GetWindowTextW, IsIconic, IsWindow, IsWindowVisible, IsZoomed, SWP_NOACTIVATE, SWP_NOSIZE,
        SWP_NOZORDER, SetWindowLongPtrW, SetWindowPos, WM_ENTERSIZEMOVE, WM_EXITSIZEMOVE, WM_MOVING, WM_NCDESTROY, WM_WINDOWPOSCHANGED, WNDPROC,
    };

    fn hwnd(h: isize) -> HWND {
        HWND(h as *mut core::ffi::c_void)
    }

    fn prect(r: RECT) -> PRect {
        PRect::new(r.left, r.top, r.right, r.bottom)
    }

    pub fn monitors() -> Vec<Monitor> {
        unsafe extern "system" fn each(mon: HMONITOR, _dc: HDC, _r: *mut RECT, data: LPARAM) -> windows::core::BOOL {
            // SAFETY: `data` は `monitors` が渡した、この呼びの間だけ生きる Vec への印
            let out = unsafe { &mut *(data.0 as *mut Vec<Monitor>) };
            let mut info = MONITORINFO { cbSize: core::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            // SAFETY: `info` は cbSize を入れた物
            if unsafe { GetMonitorInfoW(mon, &mut info) }.as_bool() {
                let (mut dx, mut dy) = (96u32, 96u32);
                // SAFETY: 出力は 2 つの u32。失敗（古い Windows）は 96 のまま＝100%
                let _ = unsafe { GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) };
                out.push(Monitor { work: prect(info.rcWork), scale: (dx * 100 / 96).max(50), primary: info.dwFlags & 1 != 0 });
            }
            true.into()
        }
        let mut out: Vec<Monitor> = Vec::new();
        // SAFETY: コールバックは同じ呼びの中でだけ `out` を使う
        let _ = unsafe { EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut out as *mut Vec<Monitor> as isize)) };
        out
    }

    pub fn cursor() -> Option<(i32, i32)> {
        let mut p = POINT::default();
        // SAFETY: 出力は 1 つの POINT
        unsafe { GetCursorPos(&mut p) }.ok().map(|_| (p.x, p.y))
    }

    pub fn shift_down() -> bool {
        // SAFETY: 引数は仮想キーの番号だけ
        unsafe { GetAsyncKeyState(VK_SHIFT.0 as i32) < 0 }
    }

    /// このスレッド（画面のスレッド）が持つ最上位のウィンドウ（本体と、出したウィンドウ）を全部。
    fn thread_windows() -> Vec<isize> {
        unsafe extern "system" fn each(h: HWND, data: LPARAM) -> windows::core::BOOL {
            // SAFETY: `data` はこの呼びの間だけ生きる Vec への印
            let out = unsafe { &mut *(data.0 as *mut Vec<isize>) };
            out.push(h.0 as isize);
            true.into()
        }
        let mut out: Vec<isize> = Vec::new();
        // SAFETY: コールバックは同じ呼びの中でだけ `out` を使う
        let _ = unsafe { EnumThreadWindows(GetCurrentThreadId(), Some(each), LPARAM(&mut out as *mut Vec<isize> as isize)) };
        out
    }

    fn title_of(h: isize) -> String {
        let mut buf = [0u16; 256];
        // SAFETY: 出力は buf の長さまで
        let n = unsafe { GetWindowTextW(hwnd(h), &mut buf) };
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    }

    /// ウィンドウの題が `title` の物（このスレッドの最上位のウィンドウの中から）。
    pub fn find_window(title: &str) -> Option<isize> {
        thread_windows().into_iter().find(|h| title_of(*h) == title)
    }

    pub fn is_window(h: isize) -> bool {
        // SAFETY: 取っ手が古くても IsWindow は偽を返すだけ
        h != 0 && unsafe { IsWindow(Some(hwnd(h))) }.as_bool()
    }

    pub fn is_minimized(h: isize) -> bool {
        // SAFETY: 同上
        unsafe { IsIconic(hwnd(h)) }.as_bool()
    }

    /// ウィンドウの外形（見えない縁を含む・物理ピクセル）。
    pub fn window_rect(h: isize) -> Option<PRect> {
        let mut r = RECT::default();
        // SAFETY: 出力は 1 つの RECT
        unsafe { GetWindowRect(hwnd(h), &mut r) }.ok().map(|_| prect(r))
    }

    /// ウィンドウの見えている縁の四角（DWM・取れなければ外形）。
    fn frame_rect(h: isize) -> Option<PRect> {
        let mut r = RECT::default();
        // SAFETY: 出力は 1 つの RECT（16 バイト）
        let ok = unsafe { DwmGetWindowAttribute(hwnd(h), DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut RECT as *mut core::ffi::c_void, core::mem::size_of::<RECT>() as u32) }.is_ok();
        if ok { Some(prect(r)) } else { window_rect(h) }
    }

    /// 最大化か全画面のウィンドウ（引いたウィンドウにくっ付いていても一緒に動かさない）。
    fn is_maximized_or_fullscreen(h: isize) -> bool {
        // SAFETY: 取っ手が古くても偽を返すだけ
        if unsafe { IsZoomed(hwnd(h)) }.as_bool() {
            return true;
        }
        let mut info = MONITORINFO { cbSize: core::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        // SAFETY: `info` は cbSize を入れた物・取っ手が無効なら一番近いモニター
        let ok = unsafe { GetMonitorInfoW(MonitorFromWindow(hwnd(h), MONITOR_DEFAULTTONEAREST), &mut info) }.as_bool();
        ok && window_rect(h).is_some_and(|r| covers_screen(r, prect(info.rcMonitor)))
    }

    /// ウィンドウを物理ピクセルの四角へ置く（前に出さず・重なり順も変えない）。
    pub fn place(h: isize, r: PRect) {
        // SAFETY: 取っ手が無効なら失敗するだけ
        let _ = unsafe { SetWindowPos(hwnd(h), None, r.l, r.t, r.w(), r.h(), SWP_NOZORDER | SWP_NOACTIVATE) };
    }

    /// 利用者がウィンドウを動かしている（大きさを変えている）最中か。
    static IN_MOVE: AtomicBool = AtomicBool::new(false);

    // 吸い付き: ウィンドウの手続きを差し替えて `WM_MOVING`（動かしている最中の四角）を直す。前の手続きは取っ手ごとに控える。
    static PREV: OnceLock<Mutex<HashMap<isize, isize>>> = OnceLock::new();

    fn prev_map() -> &'static Mutex<HashMap<isize, isize>> {
        PREV.get_or_init(|| Mutex::new(HashMap::new()))
    }

    /// 見えている（最小化していない・題のある）最上位のウィンドウと、その見えている縁。
    fn visible_frames() -> Vec<(isize, PRect)> {
        thread_windows()
            .into_iter()
            // SAFETY: 取っ手の確かめだけ
            .filter(|o| unsafe { IsWindowVisible(hwnd(*o)) }.as_bool() && !is_minimized(*o))
            .filter(|o| title_of(*o).chars().count() > 0)
            .filter_map(|o| frame_rect(o).map(|f| (o, f)))
            .collect()
    }

    /// ウィンドウを (dx, dy) だけ動かす（大きさ・重なり順はそのまま）。
    fn move_by(h: isize, dx: i32, dy: i32) {
        if let Some(r) = window_rect(h) {
            // SAFETY: 取っ手が無効なら失敗するだけ
            let _ = unsafe { SetWindowPos(hwnd(h), None, r.l + dx, r.t + dy, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
        }
    }

    /// 今の動かしの、くっ付いたウィンドウの組。動かし始めの最初の `WM_MOVING` で作り、動かし終わりで捨てる。
    struct Drag {
        /// 動かしているウィンドウとくっ付いているウィンドウ（つながった全部）。
        members: Vec<isize>,
        /// 外した（動かし始めか途中で Shift を押した）。外したら、その動かしの間は 1 枚だけ動く。
        detached: bool,
        /// 動かし始めのウィンドウの大きさ（物理ピクセル）と、その下のモニターの拡大率（%）。
        size: (i32, i32),
        scale: u32,
        /// 動かしている途中でウィンドウの大きさか下の拡大率が変わった
        ///（拡大率の違うモニターへまたいだ＝Windows が大きさを替えた）。その動かしの間は吸い付きもくっ付いたウィンドウも止める
        ///（替わった大きさで吸い付き直し・くっ付いたウィンドウを動かし直すと、またいだ所で行ったり来たりして大きさが揺れる）。
        frozen: bool,
    }

    static DRAG: Mutex<Option<Drag>> = Mutex::new(None);

    /// 外のウィンドウを動かしている最中の、最後の位置（ウィンドウ・ポインター・ウィンドウの四角）。本体の上で離したかを、離した時に決める。
    static HOVER: Mutex<Option<(isize, i32, i32, PRect)>> = Mutex::new(None);
    /// 動かし終わった外のウィンドウと、離した時のポインターの位置（画面が拾うまで）。
    static DROPPED: Mutex<Option<(isize, i32, i32)>> = Mutex::new(None);

    /// 四角の真ん中の下のモニターの拡大率（%・分からなければ 0）。
    fn scale_under(r: &RECT) -> u32 {
        let mons = monitors();
        super::monitor_at((r.left + r.right) / 2, (r.top + r.bottom) / 2, &mons).map(|m| m.scale).unwrap_or(0)
    }

    fn begin_drag(h: isize, shift: bool, r: &RECT) -> Drag {
        let (size, scale) = ((r.right - r.left, r.bottom - r.top), scale_under(r));
        if shift {
            return Drag { members: Vec::new(), detached: true, size, scale, frozen: false };
        }
        let frames = visible_frames();
        let rects: Vec<PRect> = frames.iter().map(|(_, r)| *r).collect();
        let pinned: Vec<bool> = frames.iter().map(|(o, _)| is_maximized_or_fullscreen(*o)).collect();
        let members = match frames.iter().position(|(o, _)| *o == h) {
            Some(i) => drag_group(i, &rects, &pinned, STICK_PX).into_iter().map(|j| frames[j].0).collect(),
            None => Vec::new(),
        };
        Drag { members, detached: false, size, scale, frozen: false }
    }

    /// 動かしているウィンドウ `h` の四角 `r`（外形）を、ほかのウィンドウ・モニターの縁へ吸い付く位置へ直す。`skip` は吸い付き先にしないウィンドウ（一緒に動くくっ付いたウィンドウ）。
    fn snap_rect(h: isize, r: &mut RECT, skip: &[isize]) {
        let Some(win) = window_rect(h) else { return };
        let frame = frame_rect(h).unwrap_or(win);
        // 見えない縁の分（外形と見えている縁の差）はウィンドウごとに一定
        let (ol, ot, or, ob) = (frame.l - win.l, frame.t - win.t, frame.r - win.r, frame.b - win.b);
        let visible = PRect::new(r.left + ol, r.top + ot, r.right + or, r.bottom + ob);
        let others: Vec<PRect> = thread_windows()
            .into_iter()
            .filter(|o| *o != h && !skip.contains(o))
            // SAFETY: 取っ手の確かめだけ
            .filter(|o| unsafe { IsWindowVisible(hwnd(*o)) }.as_bool() && !is_minimized(*o))
            .filter(|o| title_of(*o).chars().count() > 0)
            .filter_map(frame_rect)
            .collect();
        let works: Vec<PRect> = monitors().into_iter().map(|m| m.work).collect();
        let (dx, dy) = snap_move(shift_down(), visible, &others, &works, SNAP_PX);
        r.left += dx;
        r.right += dx;
        r.top += dy;
        r.bottom += dy;
    }

    /// `WM_MOVING`: 吸い付きを直し、くっ付いたウィンドウがあれば同じだけ動かし（Shift で外す）、外のウィンドウなら位置を控える（本体の上へ持っていく戻し方のため）。
    fn on_moving(h: isize, r: &mut RECT) {
        let before = window_rect(h);
        let shift = shift_down();
        let (members, frozen) = match DRAG.lock() {
            Ok(mut g) => {
                let d = g.get_or_insert_with(|| begin_drag(h, shift, r));
                if shift {
                    d.detached = true;
                }
                if !d.frozen && super::froze_by(d.size, d.scale, (r.right - r.left, r.bottom - r.top), scale_under(r)) {
                    d.frozen = true;
                }
                let m = if d.detached || d.frozen { Vec::new() } else { d.members.iter().copied().filter(|m| is_window(*m)).collect() };
                (m, d.frozen)
            }
            Err(_) => (Vec::new(), false),
        };
        if !frozen {
            snap_rect(h, r, &members);
        }
        if let Some(b) = before {
            let (dx, dy) = (r.left - b.l, r.top - b.t);
            if (dx, dy) != (0, 0) {
                for m in members {
                    move_by(m, dx, dy);
                }
            }
        }
        // 外のウィンドウ（本体以外）を動かしている間: 画面が本体の上かを見て、落とす先を縁取る
        if h != MAIN_HWND.load(Ordering::Relaxed) {
            if let (Some((cx, cy)), Ok(mut g)) = (cursor(), HOVER.lock()) {
                *g = Some((h, cx, cy, prect(*r)));
                drop(g);
                super::wake();
            }
        }
    }

    /// 動かし終わった: くっ付いた組を捨てる。外のウィンドウなら、離した位置を画面へ渡す（Esc で取り消して元の位置へ戻った時は渡さない）。
    fn on_exit_move(h: isize) {
        if let Ok(mut g) = DRAG.lock() {
            *g = None;
        }
        let hover = HOVER.lock().ok().and_then(|mut g| g.take());
        if let Some((hh, cx, cy, last)) = hover {
            if hh == h && window_rect(h).is_some_and(|now| now == last) {
                if let Ok(mut g) = DROPPED.lock() {
                    *g = Some((h, cx, cy));
                }
            }
        }
    }

    /// 外のウィンドウを動かしている最中なら、そのウィンドウとポインターの位置。
    pub fn drag_hover() -> Option<(isize, i32, i32)> {
        HOVER.lock().ok().and_then(|g| g.map(|(h, x, y, _)| (h, x, y)))
    }

    /// 外のウィンドウを動かし終わった（離した）なら、そのウィンドウとポインターの位置（1 回だけ渡す）。
    pub fn take_dropped() -> Option<(isize, i32, i32)> {
        DROPPED.lock().ok().and_then(|mut g| g.take())
    }

    unsafe extern "system" fn snap_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        let key = h.0 as isize;
        let prev = prev_map().lock().ok().and_then(|m| m.get(&key).copied());
        if msg == WM_MOVING && lp.0 != 0 {
            // SAFETY: WM_MOVING の lParam は動かしているウィンドウの RECT への印（この呼びの間だけ有効）
            on_moving(key, unsafe { &mut *(lp.0 as *mut RECT) });
            return LRESULT(1);
        }
        match msg {
            // 動かしている・大きさを変えている間は、1 つずつは描き直させない（終わった時に 1 回）
            WM_ENTERSIZEMOVE => {
                IN_MOVE.store(true, Ordering::Relaxed);
                if let Ok(mut g) = DRAG.lock() {
                    *g = None;
                }
            }
            WM_EXITSIZEMOVE => {
                IN_MOVE.store(false, Ordering::Relaxed);
                on_exit_move(key);
                super::wake(); // 動かし終わった（位置を測り直して覚える）
            }
            // 動かしている最中でない位置の変化（Win+Shift+矢印でモニターへ送る・ほかのプログラムが置く）も、位置を測り直して覚える
            WM_WINDOWPOSCHANGED if !IN_MOVE.load(Ordering::Relaxed) => super::wake(),
            _ => {}
        }
        if msg == WM_NCDESTROY {
            if let Ok(mut m) = prev_map().lock() {
                m.remove(&key);
            }
        }
        match prev {
            // SAFETY: `prev` は差し替える前にウィンドウが持っていた手続き
            Some(p) => unsafe { CallWindowProcW(core::mem::transmute::<isize, WNDPROC>(p), h, msg, wp, lp) },
            // SAFETY: 既定の手続き
            None => unsafe { DefWindowProcW(h, msg, wp, lp) },
        }
    }

    /// ウィンドウ `h` に吸い付きを入れる（入れ済みなら何もしない）。
    pub fn install_snap(h: isize) {
        if !is_window(h) {
            return;
        }
        let Ok(mut m) = prev_map().lock() else { return };
        if m.contains_key(&h) {
            return;
        }
        let new_proc: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT = snap_proc;
        // SAFETY: このスレッドのウィンドウの手続きを差し替える。前の手続きは控え、`WM_NCDESTROY` までは呼び続ける
        let prev = unsafe { SetWindowLongPtrW(hwnd(h), GWLP_WNDPROC, new_proc as usize as isize) };
        if prev != 0 {
            m.insert(h, prev);
        }
    }
}

#[cfg(windows)]
pub use win::{cursor, drag_hover, find_window, install_snap, is_minimized, is_window, monitors, place, shift_down, take_dropped, window_rect};

/// 本体のウィンドウの取っ手（`install_snap_for` の後・分からなければ 0）。
pub fn main_hwnd() -> isize {
    MAIN_HWND.load(std::sync::atomic::Ordering::Relaxed)
}

/// 本体のウィンドウ（eframe の `Frame`）にも吸い付きを入れる（外のウィンドウを本体の縁へ寄せるだけでなく、本体を動かした時も外のウィンドウへ寄る）。
pub fn install_snap_for(window: &impl raw_window_handle::HasWindowHandle) {
    use raw_window_handle::RawWindowHandle;
    if let Ok(h) = window.window_handle() {
        if let RawWindowHandle::Win32(w) = h.as_raw() {
            MAIN_HWND.store(w.hwnd.get(), std::sync::atomic::Ordering::Relaxed);
            install_snap(w.hwnd.get());
        }
    }
}

#[cfg(not(windows))]
mod other {
    use super::{Monitor, PRect};
    pub fn monitors() -> Vec<Monitor> {
        Vec::new()
    }
    pub fn cursor() -> Option<(i32, i32)> {
        None
    }
    pub fn shift_down() -> bool {
        false
    }
    pub fn find_window(_title: &str) -> Option<isize> {
        None
    }
    pub fn is_window(_h: isize) -> bool {
        false
    }
    pub fn is_minimized(_h: isize) -> bool {
        false
    }
    pub fn window_rect(_h: isize) -> Option<PRect> {
        None
    }
    pub fn place(_h: isize, _r: PRect) {}
    pub fn install_snap(_h: isize) {}
    pub fn drag_hover() -> Option<(isize, i32, i32)> {
        None
    }
    pub fn take_dropped() -> Option<(isize, i32, i32)> {
        None
    }
}

#[cfg(not(windows))]
pub use other::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn froze_by_stops_snapping_when_the_window_crosses_into_another_scale() {
        assert!(!froze_by((1200, 800), 150, (1200, 800), 150), "同じ大きさ・同じ拡大率は吸い付きを続ける");
        assert!(!froze_by((1200, 800), 150, (1201, 799), 150), "1 px の揺れでは止めない");
        assert!(froze_by((1200, 800), 150, (800, 533), 100), "拡大率の違うモニターへまたいで大きさが替わった");
        assert!(froze_by((1200, 800), 150, (1200, 800), 100), "大きさが同じでも下の拡大率が替わった");
        assert!(!froze_by((1200, 800), 0, (1200, 800), 100), "拡大率が分からない時は大きさだけで見る");
    }

    fn r(l: i32, t: i32, rr: i32, b: i32) -> PRect {
        PRect::new(l, t, rr, b)
    }

    fn mon(l: i32, t: i32, rr: i32, b: i32, scale: u32, primary: bool) -> Monitor {
        Monitor { work: r(l, t, rr, b), scale, primary }
    }

    #[test]
    fn a_window_within_12px_of_another_window_snaps_edge_to_edge_and_a_far_one_does_not() {
        let other = r(1000, 100, 1800, 900);
        // 左の縁が相手の右の縁から 8px 先（隣に付く）
        assert_eq!(snap_delta(r(1808, 100, 2400, 900), &[other], &[], SNAP_PX), (-8, 0));
        // 右の縁が相手の左の縁の 5px 手前（隣に付く・左側）
        assert_eq!(snap_delta(r(300, 100, 995, 900), &[other], &[], SNAP_PX), (5, 0));
        // 13px 離れていれば何もしない（12 は寄る・13 は寄らない）
        assert_eq!(snap_delta(r(1812, 100, 2400, 900), &[other], &[], SNAP_PX), (-12, 0));
        assert_eq!(snap_delta(r(1813, 100, 2400, 900), &[other], &[], SNAP_PX), (0, 0));
        // 上下: 相手の下に付く・上に付く
        assert_eq!(snap_delta(r(1000, 905, 1800, 1500), &[other], &[], SNAP_PX), (0, -5));
        assert_eq!(snap_delta(r(1000, 20, 1800, 92), &[other], &[], SNAP_PX), (0, 8));
        // 縦も横も近い隅: 両方寄る
        assert_eq!(snap_delta(r(1806, 905, 2400, 1500), &[other], &[], SNAP_PX), (-6, -5));
    }

    #[test]
    fn same_side_edges_line_up_only_when_the_windows_are_close_in_the_other_direction() {
        let other = r(1000, 100, 1800, 900);
        // 相手の真下に並べたウィンドウ: 左の縁が 7px ずれていれば揃える
        assert_eq!(snap_delta(r(1007, 903, 1700, 1500), &[other], &[], SNAP_PX), (-7, -3));
        // 相手から縦に遠い（1000px 下）ウィンドウの縁には、横が 7px ずれていても寄せない
        assert_eq!(snap_delta(r(1007, 2000, 1800, 2500), &[other], &[], SNAP_PX), (0, 0));
    }

    #[test]
    fn a_window_snaps_to_the_work_area_edges_of_the_monitor_it_is_on_only() {
        let a = r(0, 0, 1920, 1040); // タスクバーを除いた作業領域
        let b = r(1920, 0, 3840, 1080);
        let mons = [a, b];
        // 左の縁・上の縁が 6px・4px 内側
        assert_eq!(snap_delta(r(6, 4, 800, 700), &[], &mons, SNAP_PX), (-6, -4));
        // 右の縁が作業領域の右の縁の 9px 手前・下の縁が作業領域の下（タスクバーの上）の 10px 手前
        assert_eq!(snap_delta(r(1000, 400, 1911, 1030), &[], &mons, SNAP_PX), (9, 10));
        // 隣のモニターの縁には、その上に乗っていなければ寄せない
        assert_eq!(snap_delta(r(1900 - 800, 100, 1900, 500), &[], &[b], SNAP_PX), (0, 0));
        // 2枚目のモニターの左上の縁
        assert_eq!(snap_delta(r(1925, 5, 2500, 600), &[], &mons, SNAP_PX), (-5, -5));
    }

    #[test]
    fn the_smallest_move_wins_and_shift_turns_snapping_off() {
        let near = r(100, 100, 700, 700);
        let nearer = r(0, 0, 3, 3);
        let m = r(710, 90, 1000, 400);
        // 近い相手の縁へ（隣に付く 10px）
        assert_eq!(snap_delta(m, &[near], &[], SNAP_PX).0, -10);
        // 同じ向きに2つの候補があれば、動きが小さい方（右の縁が相手 A の左へ 9px・相手 B の左へ 4px）
        let a = r(1009, 90, 1500, 400);
        let b = r(1004, 90, 1500, 400);
        assert_eq!(snap_delta(m, &[a, b, nearer], &[], SNAP_PX).0, 4);
        // Shift を押している間は吸い付かない
        assert_eq!(snap_move(true, m, &[near], &[], SNAP_PX), (0, 0));
        assert_eq!(snap_move(false, m, &[near], &[], SNAP_PX), snap_delta(m, &[near], &[], SNAP_PX));
    }

    #[test]
    fn windows_snapped_edge_to_edge_are_stuck_and_corners_gaps_and_mere_alignment_are_not() {
        let a = r(0, 0, 800, 600);
        // 吸い付いた後（縁がぴったり）・見えない縁の丸め 2px まで
        assert!(stuck(a, r(800, 0, 1600, 600), STICK_PX));
        assert!(stuck(a, r(802, 100, 1600, 500), STICK_PX));
        assert!(stuck(r(800, 0, 1600, 600), a, STICK_PX), "向きに依らない");
        assert!(stuck(a, r(100, 600, 700, 1200), STICK_PX), "下に付く");
        assert!(stuck(a, r(100, -500, 700, 0), STICK_PX), "上に付く");
        // 3px 空いている・角だけ触れる・縁が揃うだけで離れている・重なっている
        assert!(!stuck(a, r(803, 0, 1600, 600), STICK_PX));
        assert!(!stuck(a, r(800, 600, 1600, 1200), STICK_PX), "角だけ");
        assert!(!stuck(a, r(0, 700, 800, 1300), STICK_PX), "縁が揃うだけで離れている");
        assert!(!stuck(a, r(300, 100, 1100, 500), STICK_PX), "重なっている");
    }

    #[test]
    fn a_stuck_group_follows_the_chain_but_not_a_separate_window() {
        // 0 - 1 - 2 が横に並んでくっ付き・3 は離れている・4 は 2 の下に付く
        let rects = [r(0, 0, 800, 600), r(800, 0, 1600, 600), r(1600, 0, 2400, 600), r(0, 900, 800, 1500), r(1700, 600, 2300, 1200)];
        assert_eq!(stuck_group(1, &rects, STICK_PX), vec![0, 2, 4]);
        assert_eq!(stuck_group(0, &rects, STICK_PX), vec![1, 2, 4], "端の窓からもつながった全部");
        assert_eq!(stuck_group(3, &rects, STICK_PX), Vec::<usize>::new(), "離れた窓は 1 枚");
        assert_eq!(stuck_group(9, &rects, STICK_PX), Vec::<usize>::new(), "番が外なら空");
    }

    #[test]
    fn a_maximized_or_full_screen_neighbour_is_not_dragged_along_and_joins_nothing_beyond_it() {
        // 左のモニターで最大化したウィンドウ・その右に本体・本体の右にもう 1 枚
        let rects = [r(0, 0, 1920, 1040), r(1920, 0, 2700, 800), r(2700, 0, 3300, 800)];
        assert_eq!(drag_group(1, &rects, &[false; 3], STICK_PX), vec![0, 2], "ふつうの窓どうしは今まで通り");
        assert_eq!(drag_group(1, &rects, &[true, false, false], STICK_PX), vec![2], "最大化の窓は動かさない");
        // 最大化のウィンドウの先だけにあるウィンドウはつながない
        assert_eq!(drag_group(2, &rects, &[false, true, false], STICK_PX), Vec::<usize>::new());
        // 引いているウィンドウ自身が最大化・全画面でも、くっ付いたウィンドウは数える
        assert_eq!(drag_group(1, &rects, &[false, true, false], STICK_PX), vec![0, 2]);
        assert_eq!(drag_group(9, &rects, &[false; 3], STICK_PX), Vec::<usize>::new());
    }

    #[test]
    fn a_window_is_full_screen_only_when_it_covers_the_whole_monitor() {
        let screen = r(0, 0, 1920, 1080);
        assert!(covers_screen(screen, screen) && covers_screen(r(-8, -8, 1928, 1088), screen));
        assert!(!covers_screen(r(0, 0, 1920, 1040), screen), "タスクバーを除いた所いっぱいは全画面ではない");
        assert!(!covers_screen(r(-7, 0, 1927, 1047), screen));
        assert!(!covers_screen(r(1920, 0, 3840, 1080), screen), "隣のモニター");
    }

    #[test]
    fn a_point_over_the_main_window_is_inside_and_its_far_edges_are_not() {
        let m = r(100, 100, 1000, 700);
        assert!(point_in(m, 100, 100) && point_in(m, 999, 699));
        assert!(!point_in(m, 1000, 300) && !point_in(m, 99, 300) && !point_in(m, 500, 700));
    }

    #[test]
    fn dpi_conversions_between_points_pixels_and_monitor_scales() {
        assert_eq!(pts_to_px(900.0, 1.5), 1350);
        assert_eq!(pts_to_px(900.0, 1.0), 900);
        assert!((px_to_pts(1350, 1.5) - 900.0).abs() < 1e-3);
        // 100% のモニターの 1200 は 150% のモニターでは 1800・200% では 2400・逆も
        assert_eq!(rescale(1200, 100, 150), 1800);
        assert_eq!(rescale(1200, 100, 200), 2400);
        assert_eq!(rescale(1800, 150, 100), 1200);
        assert_eq!(rescale(1200, 100, 100), 1200);
        assert_eq!(rescale(1200, 0, 150), 1200, "覚えた拡大率が無い時は換算しない");
    }

    #[test]
    fn a_saved_position_that_is_still_visible_comes_back_unchanged() {
        let mons = [mon(0, 0, 1920, 1040, 100, true), mon(1920, -200, 3840, 880, 100, false)];
        let saved = r(2100, 100, 3000, 800);
        assert_eq!(restore_rect(saved, 100, &mons), saved, "2枚目のモニターに見えているので動かさない");
        // 見えない縁の分（外形が作業領域から数 px はみ出す）は動かさない
        let edge = r(-7, 0, 900, 700);
        assert_eq!(restore_rect(edge, 100, &mons), edge);
    }

    #[test]
    fn a_saved_position_on_a_missing_monitor_comes_back_on_the_primary_one_and_fits() {
        // 2枚目のモニターが無くなった（保存は 2枚目の上）: 主のモニターの中へ
        let mons = [mon(0, 0, 1920, 1040, 100, true)];
        let saved = r(2100, 100, 3000, 800);
        let got = restore_rect(saved, 100, &mons);
        assert!(mons[0].work.overlap_area(&got) == got.w() as i64 * got.h() as i64, "作業領域の中に収まる: {got:?}");
        assert_eq!((got.w(), got.h()), (900, 700), "大きさは変えない");
        assert!(title_reachable(got, &mons));
        // 上のバーが画面の外（y が大きく負）でも戻る
        let up = restore_rect(r(300, -3000, 1200, -2300), 100, &mons);
        assert!(title_reachable(up, &mons), "{up:?}");
        // 作業領域より大きければ縮める
        let big = restore_rect(r(5000, 0, 9000, 3000), 100, &mons);
        assert!(big.w() <= 1920 + 2 * BORDER_TOL && big.h() <= 1040 + BORDER_TOL, "{big:?}");
        // モニターの一覧が取れなければ（空）そのまま
        assert_eq!(restore_rect(saved, 100, &[]), saved);
    }

    #[test]
    fn a_window_saved_on_a_monitor_whose_scale_changed_gets_its_size_converted() {
        let mons = [mon(0, 0, 3840, 2120, 200, true)];
        // 100% のモニターで 900×700 だったウィンドウ: 200% になれば 1800×1400
        let got = restore_rect(r(100, 100, 1000, 800), 100, &mons);
        assert_eq!((got.w(), got.h()), (1800, 1400));
        assert_eq!((got.l, got.t), (100, 100));
    }

    #[test]
    fn a_window_dropped_outside_opens_under_the_pointer_inside_the_monitor() {
        let mons = [mon(0, 0, 1920, 1040, 100, true), mon(1920, 0, 3840, 1040, 150, false)];
        // 2枚目のモニターの真ん中で離した
        let g = float_rect_at(2900, 500, (900, 700), &mons);
        assert!(g.l < 2900 && g.r > 2900 && g.t <= 500 && g.b > 500, "ポインターが窓の上に来る: {g:?}");
        let w = mons[1].work;
        assert!(g.l >= w.l - BORDER_TOL && g.r <= w.r + BORDER_TOL && g.t >= w.t && g.b <= w.b + BORDER_TOL, "そのモニターに収まる: {g:?}");
        // 右の縁の近くで離した: はみ出さず左へ寄る
        let g = float_rect_at(3830, 1000, (900, 700), &mons);
        assert!(g.r <= 3840 + BORDER_TOL && g.b <= 1040 + BORDER_TOL, "{g:?}");
        // どこにも乗らない所（モニターの外）で離しても、一番近いモニターへ
        let g = float_rect_at(-500, 300, (900, 700), &mons);
        assert!(g.l >= -BORDER_TOL, "{g:?}");
    }

    #[test]
    fn menu_opened_windows_cascade_from_the_main_window_and_stay_on_screen() {
        let mons = [mon(0, 0, 1920, 1040, 100, true)];
        let base = r(100, 100, 1500, 900);
        let a = cascade_rect(base, 0, (900, 700), 48, &mons);
        let b = cascade_rect(base, 1, (900, 700), 48, &mons);
        assert_eq!((a.l, a.t), (148, 148));
        assert_eq!((b.l, b.t), (196, 196));
        // 本体が右下に寄っていても収める
        let c = cascade_rect(r(1200, 700, 1900, 1040), 3, (900, 700), 48, &mons);
        assert!(c.r <= 1920 + BORDER_TOL && c.b <= 1040 + BORDER_TOL, "{c:?}");
    }
}
