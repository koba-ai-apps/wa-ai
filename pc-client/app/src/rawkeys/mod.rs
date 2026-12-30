//! 画面共有の「操作する」の直接入力（Chrome リモートデスクトップと同じ形）: 物理キーの押す・離すをスキャンコードのまま相手へ送る。
//! 変換は相手の PC の日本語入力がする。サーバーが caps `rawkeys` を言い、設定が「相手の PC の日本語入力を使う」の時だけ。
//!
//! # 拾い方
//! - 操作中で、映しているウィンドウが一番手前の間だけ、低水準キーボードフック（`WH_KEYBOARD_LL`）とマウスのボタン・ホイールのフックを専用のスレッドに付ける（`win`）。
//!   手前のウィンドウは、操作している欄のあるウィンドウでなければ拾わない。やめたら外す。
//!   Windows の呼びの値の読み替えは `winmsg`（純粋な関数）。
//!   **操作していない間のキーは見ない・溜めない**（フックが無いか、`armed` でなければ何もせず通す）。
//! - フックの中でする事は、原子の印を読む・`Decider` で決める・列（`queue`）へ積む・送りのスレッドを起こす、だけ。待たない・確保しない・錠を取らない。
//! - フックが付かない・外された時は、ウィンドウの手続きで `WM_KEYDOWN` 等を拾う道（落ちた道）にする（手元の日本語入力は egui に許さない）。
//!
//! # フックが呼ばれる事を確かめる
//! - **自分のプロセスがキーボードの Raw Input を登録していると、自分のウィンドウが手前の間は `WH_KEYBOARD_LL` が呼ばれない**（付くのは付く）。
//!   winit はイベントループを作る時に登録する（`winit` の `raw_input.rs`。使うのは `DeviceEvent` だけで、eframe はマウスの動きしか見ない）ので、
//!   始めるたびにキーボードの分だけ外し（`Platform::free_keyboard`・マウスは残す）、外れていなければ落ちた道にする。
//! - 付けた直後に、何の働きも無い仮想キー（`winmsg::PROBE_VK`）を自分の印（`winmsg::PROBE_MARK`）を付けて 1 回打ち、フックに見えなければ
//!   `PROBE_MS` で落ちた道にする。フックはこの打ちを呑む（相手へは送らない・手元のウィンドウにも届かない）。
//! - 打つのは利用者が操作を始めた時（直前に入力がある）と、前の結果が無い時だけ。無人の始め直し（つながり直しなど）は前の結果を使う。
//!
//! # 押したまま残さない
//! - 手元へ通した押しの離しは必ず手元へ通す。始める前から手元で押していた物は、Ctrl・Shift だけ相手に合わせ、ほかは相手へ打たない
//!   （フックが付いた時にもう一度見直す）。素通しの間にくり返しで手元へ通る押しは、その時点で相手では離す。
//! - 固まった・事象を落とした時は相手で全部離し、手で押し続けている Ctrl・Shift は次のキー・マウスの押しとホイール（`hook_press`）の前に
//!   押し直す。固まっている間のくり返しで手元へ移った物は、今も手元で押されている事を確かめてから押し直す（`Platform::is_down`）。
//! - 呑んだキーは手元の OS に押しが残らず、離しを見落としても確かめられない: 送りのスレッドが `AWAY_MS` より長く回らなかった時（PC が寝ていた等）は、
//!   押し直す覚えを残さず全部捨てる（サーバーも 5 秒黙れば離す）。
//! - 落ちた道へ移る時・やめる時は、相手の押したままを全部離す。やめる時は、済んでいないマウスの印より後ろは送らずに捨てる。
//! - 欄の外（同じウィンドウの入力欄・この PC のアプリの別のウィンドウ）を押したら、マウスのフックがその場で素通しにする（欄の四角は `set_area`）。
//!   画面の回が「操作を続ける」と決めたら戻る。
//! - サーバーが SendInput で入れたキー（`winmsg::RECEIVER_MARK`）は相手へ送らない（2 台が互いを操作しても回らない）。
//!
//! # いつでも抜けられる
//! - 画面のスレッドの鼓動（フックのスレッドがウィンドウへ送る伝言の返事）か送りのスレッドの鼓動が止まれば素通し。ウィンドウが手前でなければ素通し。
//! - 切断・一時停止・撮れない・操作をやめた時は `disarm`＝フックを外す（外れるまでの間も `armed` が消えていれば素通し）。
//! - フックのスレッドが固まれば Windows が時間切れで素通しにする（`LowLevelHooksTimeout`）。Ctrl+Alt+Del は Windows が必ず取る。
//! - 抜けるキー Ctrl+Alt+Q はフックの中で決まる（送りのスレッドが固まっていても効く）。
//!
//! # 作り物の入力（`LLKHF_INJECTED`）は本物と同じに扱う
//! キーの入れ替え（PowerToys・AutoHotkey）・マウス共有・遠隔操作・画面のキーボードの打ちは作り物の印が付く。落とすと、そういう道具を使う人は
//! 打てない・入れ替えが効かない。Unicode の字だけを入れる物（`VK_PACKET`）は、同じ列で `text` の行にして順を保つ。サーバーの印の付いた物だけは別。
//!
//! # キーとマウスの順
//! 低水準のキーは、画面の回（1 コマ）を待たずに送りのスレッドが送る。マウスは画面の回が画像の位置に直してから送る。順がずれないように:
//! - 低水準のマウスフックがボタンとホイールの印（`Ev::Mouse(時刻)`）を同じ列に入れる。送りのスレッドは、印より後のキーを、その印の操作が送られるまで
//!   待つ（`HOLD_MS` で打ち切る）。ウィンドウの手続きはマウスの伝言の時刻を控え（`window_mouse`）、画面の回の始めの時刻（`frame_start`）までの印を、
//!   回の終わり（`mouse_done`）に済みにする（画面の回がまだ受け取っていない押しは済みにしない）。
//! - 画面の回は、マウスの行を出す前に印より前のキーを流し（`flush_before_mouse`）、出した後に印を済みにする。
//! - だから Ctrl を押しながらのクリックは、相手でも「Ctrl を押す → クリック → 離す」の順になる。
//!
//! # くり返し
//! 送りが溜まっている間（`outbox::BUSY_AT`）は長押しのくり返しを捨てる。押す・離すは捨てない。
//! 半角/全角などの IME のキーは押し 1 回を打ち 1 回にし、長押しのくり返しは打たない（`decide`）。長押しの最初のくり返しかもしれない打ち
//! （`Ev::TapMaybe`）は、ここで少し待ってから打つ。
//!
//! # 戻った時
//! 手元で押したままの Ctrl・Shift は相手にも押す（`Platform::held_keys`・`sync_mods`）。Alt・Win は合わせない（離した時に相手のメニューが開く）。
//! Caps Lock・Num Lock・かなの状態は相手だけが持つ（手元のキーは呑むので手元の表示は変わらない・打ちは相手の状態で決まる）。
//!
//! 打ったキーは記録にも `Debug` にも失敗の知らせにも出さない。

pub mod decide;
pub mod outbox;
pub mod queue;
pub mod scan;
#[cfg(any(test, feature = "ime-trace"))]
pub mod trace;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_fuzz;
#[cfg(windows)]
mod win;
pub mod winmsg;

pub use decide::{Decider, Ev, HAND, Opts, Raw, SYNC, VkSet, pre_keys, sync_mods, vk_has, vk_set};
pub use outbox::{BUSY_AT, HELD_EVERY, KeySink};
pub use winmsg::Click;

use outbox::Outbox;
use queue::Queue;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, Weak};
use std::time::{Duration, Instant};

/// 画面のスレッド・送りのスレッドの鼓動がこれより古ければ、フックは素通し。
pub const UI_STALE_MS: u64 = 800;
pub const SENDER_STALE_MS: u64 = 800;
/// 送りのスレッドがこれより長く回らなければ、PC が寝ていた等とみなして覚えを捨てる。
pub const AWAY_MS: u64 = 5000;
/// マウスの印より後のキーを待たせる上限（画面の回が来ない時）。
pub const HOLD_MS: u64 = 400;
/// フックが見ていないキーがウィンドウに届いた（フックが外された）とみなす時刻の差（ms）。
const HOOK_SLACK_MS: i32 = 50;
/// 確かめの打ちがフックに見えるまで待つ（ms）。
pub const PROBE_MS: u32 = 200;
/// `TapMaybe` は、次のくり返しが来る間の上限（`decide::ime_repeat_window`）よりこれだけ長く待つ（ms）。
const TAP_HOLD_MARGIN_MS: u32 = 15;

const HOOK_NONE: u8 = 0;
const HOOK_ON: u8 = 1;
const HOOK_FAILED: u8 = 2;

const PROBE_NONE: u8 = 0;
const PROBE_WAIT: u8 = 1;
const PROBE_SEEN: u8 = 2;
const PROBE_MISSED: u8 = 3;

/// 「Windows のキー（Alt+Tab・Win）を相手に送る」。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WinKeys {
    #[default]
    Always,
    Fullscreen,
    Never,
}

impl WinKeys {
    pub const ALL: [WinKeys; 3] = [WinKeys::Always, WinKeys::Fullscreen, WinKeys::Never];

    /// 設定のファイルの字。
    pub fn key(self) -> &'static str {
        match self {
            WinKeys::Always => "always",
            WinKeys::Fullscreen => "fullscreen",
            WinKeys::Never => "never",
        }
    }

    /// 知らない字は既定（いつも）。
    pub fn from_key(key: &str) -> WinKeys {
        WinKeys::ALL.into_iter().find(|w| w.key() == key).unwrap_or_default()
    }

    /// 今のウィンドウ（全画面か）で相手へ送るか。
    pub fn send(self, fullscreen: bool) -> bool {
        match self {
            WinKeys::Always => true,
            WinKeys::Fullscreen => fullscreen,
            WinKeys::Never => false,
        }
    }
}

/// OS の側（本番は `win`・試験は偽の物）。
pub trait Platform: Send + Sync + 'static {
    /// このプロセスのキーボードの Raw Input の登録を外す（始めるたび・画面のスレッド）。返り値＝外れている（偽ならフックは呼ばれないので付けない）。
    fn free_keyboard(&self) -> bool {
        true
    }
    /// フックを付けずに、`hwnd` のウィンドウの手続きだけを見る（落ちた道）。
    fn watch(&self, _hwnd: isize) {}
    /// OS の一番新しい入力の時刻（`tick_ms` の数え方・分からなければ None＝利用者が操作した物とする）。
    fn last_input_ms(&self) -> Option<u32> {
        None
    }
    /// フックを付けて、`hwnd` のウィンドウの手続きを見る（付いたか付かなかったかは `RawKeys::hook_result`）。
    fn hook(&self, hwnd: isize);
    /// フックを外す。
    fn unhook(&self);
    /// 今手元で押している物（仮想キー）。
    fn held_keys(&self) -> VkSet;
    /// その仮想キーが今手元で押されているか（呑んだ押しは、手が押していても「いない」）。
    fn is_down(&self, vk: u32) -> bool {
        vk_has(&self.held_keys(), vk)
    }
    /// 長押しのくり返しが始まるまで（ms・最初の間＋余り 100）。
    fn repeat_ms(&self) -> u32;
    /// くり返しの間隔（ms）。
    fn repeat_every_ms(&self) -> u32 {
        33
    }
    /// 一番手前のウィンドウ（このスレッドのウィンドウの時だけ）。
    fn foreground_window(&self) -> Option<isize>;
    /// 一番手前のウィンドウ（どのスレッドからでも・分からなければ None＝確かめない）。
    fn front_window(&self) -> Option<isize> {
        None
    }
    /// キーの事象と同じ数え方の今の時刻（ms）。
    fn tick_ms(&self) -> u32;
}

/// 直接入力の相手。
pub struct Want {
    pub pc: String,
    pub hwnd: isize,
    pub send_win: bool,
}

/// 列を流す時の、マウスの印の扱い。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Flush {
    /// ふだん: 済んでいない印の後ろは待つ（`HOLD_MS` で打ち切る）。
    Frame,
    /// 落ちた道へ移る: 印は見ない。
    All,
    /// やめる: 済んでいない印より後ろは送らずに捨てる。
    Stop,
}

/// 送る側（画面のスレッドと送りのスレッドが錠を取り合う。フックは取らない）。
#[derive(Default)]
struct Consumer {
    sink: Option<Box<dyn KeySink>>,
    out: Outbox,
    pending: VecDeque<Ev>,
    /// 待っているマウスの印の時刻と、待ち始め。
    waiting: Option<(u32, u64)>,
    /// 列の先頭の `TapMaybe` を待ち始めた時。
    tap_since: Option<u64>,
}

type Clock = Box<dyn Fn() -> u64 + Send + Sync>;
type Wake = Arc<dyn Fn() + Send + Sync>;

pub struct RawKeys {
    platform: Box<dyn Platform>,
    clock: Clock,
    wake: Wake,
    queue: Queue,
    armed: AtomicBool,
    target: AtomicIsize,
    epoch: AtomicU32,
    synced: AtomicU8,
    send_win: AtomicBool,
    /// 映しているウィンドウが全画面・全画面の間の Ctrl+Alt+Enter を押した。
    full: AtomicBool,
    leave_full: AtomicBool,
    repeat_ms: AtomicU32,
    repeat_every: AtomicU32,
    ui_beat: AtomicU64,
    sender_beat: AtomicU64,
    /// フックが一番新しく見たキーの時刻（`Platform::tick_ms` の数え方）。
    hook_time: AtomicU32,
    hook_state: AtomicU8,
    /// 付けたフックが呼ばれる事の確かめ（`PROBE_*`）。
    probe: AtomicU8,
    /// 一番新しい確かめの結果と、打った時刻（0＝打っていない・1<<32 | その時刻）。付け直しても残す。
    probe_known: AtomicU8,
    probed_at: AtomicU64,
    fallback: AtomicBool,
    /// 始める前から手元で押していた物（`pre_keys`）。
    pre: [AtomicU64; 4],
    /// フックが見た「手で押している」修飾（`HAND` の番号の印）。
    hand: AtomicU8,
    /// ウィンドウの手続きが受けた一番新しいマウスの伝言の時刻。
    mouse_arrived: AtomicU32,
    /// 画面の回の始めの `mouse_arrived`・ここまでの印は済み。
    mouse_snap: AtomicU32,
    mouse_done: AtomicU32,
    /// 欄の外を押した（0＝無し・1<<32 | その時刻）。
    outside: AtomicU64,
    /// 映している欄の四角（相手のウィンドウの描く所の px・左・上・右・下）。
    area: [AtomicI32; 4],
    /// 応答が遅れて手元へ通した（1＝まだ起こしていない・2＝起こした）。
    stalled: AtomicU8,
    /// 列があふれて事象を落とした（全部離す）。
    lost: AtomicBool,
    /// 落とした離しのうち修飾の物（`HAND` の番号の印）。
    lost_ups: AtomicU8,
    /// 送りの側が覚えを捨てた（フックの覚えも次の事象で合わせる）。
    away: AtomicBool,
    #[cfg(test)]
    ticks: AtomicU32,
    /// 試しの道具だけ: 画面の回の外で操作が外れた訳と時刻（0＝無し・訳<<32 | 時刻）。
    #[cfg(any(test, feature = "ime-trace"))]
    dropped: AtomicU64,
    exit: AtomicBool,
    paste: AtomicBool,
    typed: AtomicBool,
    alt_f4: AtomicBool,
    consumer: Mutex<Consumer>,
    /// 今の相手（PC とウィンドウ）。
    current: Mutex<Option<(String, isize)>>,
    sender: OnceLock<std::thread::Thread>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl RawKeys {
    /// この PC の物（低水準フックとウィンドウの手続き）。`wake`＝画面を描き直させる。
    #[cfg(windows)]
    pub fn system(wake: Wake) -> Arc<RawKeys> {
        win::system(wake)
    }

    /// `platform` を使い、送りのスレッドを起こす。
    pub fn new(platform: Box<dyn Platform>, wake: Wake) -> Arc<RawKeys> {
        let start = Instant::now();
        let keys = Arc::new(RawKeys::build(platform, Box::new(move || start.elapsed().as_millis() as u64), wake));
        keys.start_sender();
        keys
    }

    /// 送りのスレッドを起こさない（試験: `tick` を手で呼び、時計を自分で進める）。
    pub fn manual(platform: Box<dyn Platform>, clock: Box<dyn Fn() -> u64 + Send + Sync>, wake: Wake) -> Arc<RawKeys> {
        Arc::new(RawKeys::build(platform, clock, wake))
    }

    fn build(platform: Box<dyn Platform>, clock: Clock, wake: Wake) -> RawKeys {
        RawKeys {
            platform,
            clock,
            wake,
            queue: Queue::default(),
            armed: AtomicBool::new(false),
            target: AtomicIsize::new(0),
            epoch: AtomicU32::new(0),
            synced: AtomicU8::new(0),
            send_win: AtomicBool::new(true),
            full: AtomicBool::new(false),
            leave_full: AtomicBool::new(false),
            repeat_ms: AtomicU32::new(500),
            repeat_every: AtomicU32::new(33),
            ui_beat: AtomicU64::new(0),
            sender_beat: AtomicU64::new(0),
            hook_time: AtomicU32::new(0),
            hook_state: AtomicU8::new(HOOK_NONE),
            probe: AtomicU8::new(PROBE_NONE),
            probe_known: AtomicU8::new(PROBE_NONE),
            probed_at: AtomicU64::new(0),
            fallback: AtomicBool::new(false),
            pre: std::array::from_fn(|_| AtomicU64::new(0)),
            hand: AtomicU8::new(0),
            mouse_arrived: AtomicU32::new(0),
            mouse_snap: AtomicU32::new(0),
            mouse_done: AtomicU32::new(0),
            outside: AtomicU64::new(0),
            area: std::array::from_fn(|_| AtomicI32::new(0)),
            stalled: AtomicU8::new(0),
            lost: AtomicBool::new(false),
            lost_ups: AtomicU8::new(0),
            away: AtomicBool::new(false),
            #[cfg(test)]
            ticks: AtomicU32::new(0),
            #[cfg(any(test, feature = "ime-trace"))]
            dropped: AtomicU64::new(0),
            exit: AtomicBool::new(false),
            paste: AtomicBool::new(false),
            typed: AtomicBool::new(false),
            alt_f4: AtomicBool::new(false),
            consumer: Mutex::default(),
            current: Mutex::new(None),
            sender: OnceLock::new(),
        }
    }

    fn start_sender(self: &Arc<RawKeys>) {
        let weak: Weak<RawKeys> = Arc::downgrade(self);
        let thread = std::thread::Builder::new()
            .name("raw-keys".into())
            .spawn(move || {
                loop {
                    let armed = weak.upgrade().map(|k| k.armed.load(Ordering::Acquire));
                    let Some(armed) = armed else { break };
                    // 操作していない間は起きない（始める・やめる・フックの知らせが起こす）
                    if armed {
                        std::thread::park_timeout(Duration::from_millis(10));
                    } else {
                        std::thread::park();
                    }
                    let Some(keys) = weak.upgrade() else { break };
                    keys.tick();
                }
            })
            .expect("糸を起こせない");
        let _ = self.sender.set(thread.thread().clone());
    }

    fn unpark(&self) {
        if let Some(t) = self.sender.get() {
            t.unpark();
        }
    }

    fn now(&self) -> u64 {
        (self.clock)()
    }

    // ------------------------------------------------------------ 画面の側

    /// 今、フックが拾っている（落ちた道を含む）。
    pub fn armed(&self) -> bool {
        self.armed.load(Ordering::Acquire)
    }

    /// 落ちた道（フックが付かない・外された）。
    pub fn fallback(&self) -> bool {
        self.fallback.load(Ordering::Acquire) && self.armed()
    }

    /// 今の相手の PC。
    pub fn current_pc(&self) -> Option<String> {
        lock(&self.current).as_ref().map(|(pc, _)| pc.clone())
    }

    pub fn foreground_window(&self) -> Option<isize> {
        self.platform.foreground_window()
    }

    /// 抜けるキーを押した（1 回だけ true）。
    pub fn take_exit(&self) -> bool {
        self.exit.swap(false, Ordering::AcqRel)
    }

    /// 映しているウィンドウが全画面か（画面のスレッドが毎回言う）。
    pub fn set_fullscreen(&self, on: bool) {
        self.full.store(on, Ordering::Release);
    }

    /// 全画面の間の Ctrl+Alt+Enter を押した（1 回だけ true）。
    pub fn take_leave_full(&self) -> bool {
        self.leave_full.swap(false, Ordering::AcqRel)
    }

    /// Ctrl+Shift+V を押した（1 回だけ true）。
    pub fn take_paste(&self) -> bool {
        self.paste.swap(false, Ordering::AcqRel)
    }

    /// 打った（一時停止の「操作が無い」の数え直し・1 回だけ true）。
    pub fn take_typed(&self) -> bool {
        self.typed.swap(false, Ordering::AcqRel)
    }

    /// 落ちた道で Alt+F4 を止めた（1 回だけ true）。
    pub fn take_alt_f4(&self) -> bool {
        self.alt_f4.swap(false, Ordering::AcqRel)
    }

    /// 応答が遅れて、キーを手元へ通した事があった（1 回だけ true）。
    pub fn take_stalled(&self) -> bool {
        self.stalled.swap(0, Ordering::AcqRel) != 0
    }

    /// 映している欄の四角（相手のウィンドウの描く所の px・左・上・右・下）。この外を押したら素通しにする。
    pub fn set_area(&self, area: [i32; 4]) {
        for (to, v) in self.area.iter().zip(area) {
            to.store(v, Ordering::Release);
        }
    }

    pub fn area_contains(&self, x: i32, y: i32) -> bool {
        winmsg::inside(std::array::from_fn(|i| self.area[i].load(Ordering::Acquire)), x, y)
    }

    /// 相手を決める・外す。`sink` は新しく始める時だけ使う。抜けるキーを画面がまだ受け取っていない間は始めない。
    pub fn apply(&self, want: Option<(Want, Box<dyn KeySink>)>) {
        let Some((want, sink)) = want else { return self.disarm() };
        if self.exit.load(Ordering::Acquire) {
            return self.disarm();
        }
        let same = lock(&self.current).as_ref().is_some_and(|(pc, hwnd)| *pc == want.pc && *hwnd == want.hwnd);
        if same && self.armed() {
            self.send_win.store(want.send_win, Ordering::Release);
            return;
        }
        self.disarm();
        self.arm(want, sink);
    }

    fn arm(&self, want: Want, sink: Box<dyn KeySink>) {
        let held = self.platform.held_keys();
        let synced = sync_mods(&held);
        let now = self.now();
        {
            let mut c = lock(&self.consumer);
            while self.queue.pop().is_some() {}
            c.pending.clear();
            c.waiting = None;
            c.tap_since = None;
            c.out.forget();
            for (i, sc) in SYNC.iter().enumerate() {
                if synced & (1 << i) != 0 {
                    c.out.apply(Ev::Down(*sc), sink.as_ref(), now);
                }
            }
            c.out.say_held(sink.as_ref(), now);
            c.sink = Some(sink);
            self.synced.store(synced, Ordering::Release);
            self.store_pre(&pre_keys(&held));
            self.hand.store(0, Ordering::Release);
            self.target.store(want.hwnd, Ordering::Release);
            self.send_win.store(want.send_win, Ordering::Release);
            self.repeat_ms.store(self.platform.repeat_ms(), Ordering::Release);
            self.repeat_every.store(self.platform.repeat_every_ms(), Ordering::Release);
            self.ui_beat.store(now, Ordering::Release);
            self.sender_beat.store(now, Ordering::Release);
            let tick = self.platform.tick_ms();
            self.hook_time.store(tick, Ordering::Release);
            self.hook_state.store(HOOK_NONE, Ordering::Release);
            self.probe.store(PROBE_NONE, Ordering::Release);
            self.fallback.store(false, Ordering::Release);
            for t in [&self.mouse_arrived, &self.mouse_snap, &self.mouse_done] {
                t.store(tick, Ordering::Release);
            }
            self.outside.store(0, Ordering::Release);
            self.stalled.store(0, Ordering::Release);
            self.lost.store(false, Ordering::Release);
            self.lost_ups.store(0, Ordering::Release);
            self.away.store(false, Ordering::Release);
            #[cfg(any(test, feature = "ime-trace"))]
            self.dropped.store(0, Ordering::Release);
            self.epoch.fetch_add(1, Ordering::AcqRel);
            self.armed.store(true, Ordering::Release);
            *lock(&self.current) = Some((want.pc, want.hwnd));
            // 錠を持ったまま頼む: 送りのスレッドの「外す」が、この「付ける」の後に届かないように
            if self.platform.free_keyboard() {
                self.platform.hook(want.hwnd);
            } else {
                self.platform.watch(want.hwnd);
                self.hook_result(false);
            }
        }
        self.unpark();
    }

    fn store_pre(&self, pre: &VkSet) {
        for (to, v) in self.pre.iter().zip(pre) {
            to.store(*v, Ordering::Release);
        }
    }

    fn load_pre(&self) -> VkSet {
        std::array::from_fn(|i| self.pre[i].load(Ordering::Acquire))
    }

    /// やめる: フックを外し、押しているものを離して `rheld -` を言う。
    pub fn disarm(&self) {
        if lock(&self.current).take().is_none() {
            return;
        }
        self.armed.store(false, Ordering::Release);
        let mut wake = false;
        {
            let mut c = lock(&self.consumer);
            self.platform.unhook();
            if c.sink.as_ref().is_some_and(|s| s.is_up()) {
                self.flush_locked(&mut c, Flush::Stop, &mut wake);
                Self::release_locked(&mut c);
            }
            self.drop_locked(&mut c);
        }
        self.fallback.store(false, Ordering::Release);
        if wake {
            (self.wake)();
        }
    }

    fn release_locked(c: &mut Consumer) {
        if let Some(sink) = &c.sink {
            c.out.release_all(sink.as_ref());
        }
    }

    fn release_for_stall(c: &mut Consumer) {
        if let Some(sink) = &c.sink {
            c.out.release_for_stall(sink.as_ref());
        }
    }

    fn drop_locked(&self, c: &mut Consumer) {
        c.sink = None;
        c.out.forget();
        c.pending.clear();
        c.waiting = None;
        c.tap_since = None;
        while self.queue.pop().is_some() {}
    }

    /// 画面の回が字（`text`・`paste`）の行を出した: サーバーが離した修飾の覚えを合わせる。
    pub fn text_sent(&self) {
        lock(&self.consumer).out.lift_modifiers();
    }

    /// 画面の回の始め: この回に届いているマウスの事象の時刻を控える。
    pub fn frame_start(&self) {
        self.mouse_snap.store(self.mouse_arrived.load(Ordering::Acquire), Ordering::Release);
    }

    /// マウスの行を出す前: 一番古い未処理のマウスより前のキーを流す。
    pub fn flush_before_mouse(&self) {
        self.flush();
    }

    /// この回のマウスの行を出し終えた: 回の始めまでの印を済みにして、後のキーを流す。欄の外を押した後も操作が続くなら、素通しをやめる。
    pub fn mouse_done(&self) {
        let done = self.mouse_snap.load(Ordering::Acquire);
        self.mouse_done.store(done, Ordering::Release);
        let outside = self.outside.load(Ordering::Acquire);
        if outside != 0 && at_or_after(done, outside as u32) {
            let _ = self.outside.compare_exchange(outside, 0, Ordering::AcqRel, Ordering::Acquire);
        }
        self.flush();
    }

    fn flush(&self) {
        let mut wake = false;
        {
            let mut c = lock(&self.consumer);
            self.flush_locked(&mut c, Flush::Frame, &mut wake);
        }
        if wake {
            (self.wake)();
        }
    }

    fn flush_locked(&self, c: &mut Consumer, mode: Flush, wake: &mut bool) {
        // 落ちた道に移った後にフックが積んだ物は、遅れて届いた物（相手はもう離している）
        let drop_hook = self.fallback.load(Ordering::Acquire);
        while let Some(e) = self.queue.pop() {
            if !drop_hook {
                c.pending.push_back(e);
            }
        }
        if c.sink.is_none() {
            return;
        }
        let now = self.now();
        while let Some(e) = c.pending.front().copied() {
            if let Ev::Mouse(t) = e {
                let done = at_or_after(self.mouse_done.load(Ordering::Acquire), t);
                if !done {
                    match mode {
                        Flush::Stop => {
                            c.pending.clear();
                            break;
                        }
                        Flush::Frame => {
                            if !c.waiting.is_some_and(|(w, at)| w == t && now.saturating_sub(at) >= HOLD_MS) {
                                if c.waiting.is_none_or(|(w, _)| w != t) {
                                    c.waiting = Some((t, now));
                                }
                                break;
                            }
                        }
                        Flush::All => {}
                    }
                }
                c.pending.pop_front();
                continue;
            }
            if matches!(e, Ev::TapMaybe(_)) {
                match c.pending.get(1) {
                    // 長押しのくり返しだった: 打たない
                    Some(Ev::TapCancel) => {
                        c.pending.drain(..2);
                        c.tap_since = None;
                        continue;
                    }
                    // ほかの事象が続く: 順を守って先に打つ
                    Some(_) => {}
                    // 次の速い押しが来るかを待つ（やめる・落ちた道へ移る時は待たない）
                    None => {
                        let hold = u64::from(decide::ime_repeat_window(self.repeat_every.load(Ordering::Acquire)).1 + TAP_HOLD_MARGIN_MS);
                        if mode == Flush::Frame && now.saturating_sub(*c.tap_since.get_or_insert(now)) < hold {
                            break;
                        }
                    }
                }
                c.tap_since = None;
            }
            c.pending.pop_front();
            if let Some(sink) = &c.sink {
                c.out.apply(e, sink.as_ref(), now);
            }
            match e {
                Ev::Paste => {
                    self.paste.store(true, Ordering::Release);
                    *wake = true;
                }
                Ev::AltF4 => {
                    self.alt_f4.store(true, Ordering::Release);
                    *wake = true;
                }
                Ev::Exit | Ev::LeaveFull => *wake = true,
                Ev::Down(_) | Ev::Tap(_) | Ev::TapMaybe(_) | Ev::Char(_) | Ev::Repeat(_) => self.typed.store(true, Ordering::Release),
                _ => {}
            }
        }
    }

    /// 落ちた道へ移る（錠を持って呼ぶ）: 相手の押したままを全部離し、合わせた覚えを消して世代を進め、フックを外す。
    fn to_fallback_locked(&self, c: &mut Consumer, wake: &mut bool) {
        if self.fallback.load(Ordering::Acquire) {
            return;
        }
        if c.sink.as_ref().is_some_and(|s| s.is_up()) {
            self.flush_locked(c, Flush::All, wake);
        }
        self.fallback.store(true, Ordering::Release);
        Self::release_locked(c);
        self.synced.store(0, Ordering::Release);
        self.epoch.fetch_add(1, Ordering::AcqRel);
        self.platform.unhook();
        *wake = true;
    }

    // ------------------------------------------------------------ 送りのスレッド

    /// 送りのスレッドの 1 回。
    pub fn tick(&self) {
        #[cfg(test)]
        self.ticks.fetch_add(1, Ordering::SeqCst);
        let now = self.now();
        let mut wake = false;
        // 鼓動を戻す前に片付ける（戻すまでフックは素通し＝間に新しい押しが入らない）
        if now.saturating_sub(self.sender_beat.load(Ordering::Acquire)) > AWAY_MS {
            self.forget_after_away(now, &mut wake);
        }
        self.sender_beat.store(now, Ordering::Release);
        {
            let mut unhook = false;
            let mut c = lock(&self.consumer);
            let Some(up) = c.sink.as_ref().map(|s| s.is_up()) else {
                while self.queue.pop().is_some() {}
                return;
            };
            if !up {
                // つながりが切れた: 送れない。すぐ素通し（サーバーは接続が切れれば離す）
                self.armed.store(false, Ordering::Release);
                self.drop_locked(&mut c);
                (wake, unhook) = (true, true);
            } else if !self.armed.load(Ordering::Acquire) || self.platform.front_window().is_some_and(|w| w != self.target()) {
                // 抜けるキー・ウィンドウが後ろへ回った（フォーカスの知らせが来ない画面＝管理者の確認・ロックに替わった時も）
                #[cfg(any(test, feature = "ime-trace"))]
                if self.armed() {
                    self.note_dropped(trace::Dropped::Front);
                }
                self.armed.store(false, Ordering::Release);
                self.flush_locked(&mut c, Flush::Stop, &mut wake);
                Self::release_locked(&mut c);
                self.drop_locked(&mut c);
                (wake, unhook) = (true, true);
            } else {
                if self.hook_state.load(Ordering::Acquire) == HOOK_FAILED {
                    self.to_fallback_locked(&mut c, &mut wake);
                }
                if now.saturating_sub(self.ui_beat.load(Ordering::Acquire)) > UI_STALE_MS && c.out.holds() {
                    // 画面のスレッドが固まった: フックは素通しになる。相手に残さない（手で押し続けている Ctrl・Shift は、次のキーの前に押し直す）
                    Self::release_for_stall(&mut c);
                }
                self.flush_locked(&mut c, Flush::Frame, &mut wake);
                if self.lost.swap(false, Ordering::AcqRel) {
                    Self::release_for_stall(&mut c);
                    let gone = self.lost_ups.swap(0, Ordering::AcqRel);
                    for (i, sc) in HAND.iter().enumerate() {
                        if gone & (1 << i) != 0 {
                            c.out.unlift(*sc);
                        }
                    }
                }
                if self.stalled.compare_exchange(1, 2, Ordering::AcqRel, Ordering::Acquire).is_ok() {
                    wake = true;
                }
                if let Consumer { sink: Some(sink), out, .. } = &mut *c {
                    out.tick(sink.as_ref(), now);
                }
            }
            if unhook {
                self.platform.unhook();
            }
        }
        if wake {
            (self.wake)();
        }
    }

    /// 送りのスレッドが長く回らなかった: 寝る前に積んだ物は捨て、相手の押したままと押し直す覚えを全部離す。
    fn forget_after_away(&self, now: u64, wake: &mut bool) {
        let mut c = lock(&self.consumer);
        // 錠を待つ間に付け直されていたら、何もしない
        if !self.armed() || now.saturating_sub(self.sender_beat.load(Ordering::Acquire)) <= AWAY_MS {
            return;
        }
        while self.queue.pop().is_some() {}
        c.pending.clear();
        c.waiting = None;
        c.tap_since = None;
        self.away.store(true, Ordering::Release);
        if c.out.remembers() {
            Self::release_locked(&mut c);
            *wake = true;
        }
    }

    // ------------------------------------------------------------ フックとウィンドウの手続き

    /// 画面のスレッドの鼓動（ウィンドウの手続きが伝言を受けた）。
    pub fn beat(&self) {
        self.ui_beat.store(self.now(), Ordering::Release);
    }

    /// 相手のウィンドウ（今の的）。
    pub fn target(&self) -> isize {
        self.target.load(Ordering::Acquire)
    }

    /// ウィンドウが後ろへ回った・フォーカスを失った: すぐ素通し。
    pub fn focus_lost(&self, hwnd: isize) {
        if self.armed() && self.target() == hwnd {
            #[cfg(any(test, feature = "ime-trace"))]
            self.note_dropped(trace::Dropped::Focus);
            self.armed.store(false, Ordering::Release);
            self.unpark();
        }
    }

    /// フックが付いたか。
    pub fn hook_result(&self, ok: bool) {
        if ok {
            // 付ける前に押されて、ウィンドウの列に残っているキーを「外された」と取らない
            self.hook_time.store(self.platform.tick_ms(), Ordering::Release);
            if self.armed() && !self.fallback.load(Ordering::Acquire) {
                self.resync();
            }
        }
        self.hook_state.store(if ok { HOOK_ON } else { HOOK_FAILED }, Ordering::Release);
        if !ok {
            self.unpark();
        }
    }

    /// 付けた直後（**フックのスレッド**）: 確かめの打ちを出すか（true＝出す）。利用者が操作を始めた時（直前に入力がある）か、前の結果が無い時だけ。
    /// 無人の始め直し（つながり直しなど）は打たずに前の結果を使う（打ちは OS の「操作が無い時間」を数え直させる）。
    pub fn probe_begin(&self) -> bool {
        let last = self.platform.last_input_ms();
        let now = self.platform.tick_ms();
        let probed = self.probed_at.load(Ordering::Acquire);
        let known = self.probe_known.load(Ordering::Acquire);
        if known != PROBE_NONE && !winmsg::user_acted(now, last, (probed != 0).then_some(probed as u32)) {
            self.probe.store(known, Ordering::Release);
            if known == PROBE_MISSED {
                self.hook_result(false);
            }
            return false;
        }
        self.probed_at.store(1 << 32 | u64::from(now), Ordering::Release);
        self.probe.store(PROBE_WAIT, Ordering::Release);
        true
    }

    /// **低水準フック**に見えた事象が確かめの打ちなら true（呑む・相手へは送らない）。
    pub fn hook_probe(&self, extra: usize) -> bool {
        if !winmsg::is_probe(extra) {
            return false;
        }
        if self.probe.compare_exchange(PROBE_WAIT, PROBE_SEEN, Ordering::AcqRel, Ordering::Acquire).is_ok() {
            self.probe_known.store(PROBE_SEEN, Ordering::Release);
        }
        true
    }

    /// 確かめの期限（`PROBE_MS`・**フックのスレッド**）: フックに見えていなければ落ちた道にする。
    pub fn probe_timeout(&self) {
        if self.probe.compare_exchange(PROBE_WAIT, PROBE_MISSED, Ordering::AcqRel, Ordering::Acquire).is_ok() {
            self.probe_known.store(PROBE_MISSED, Ordering::Release);
            self.hook_result(false);
        }
    }

    /// フックが効いているか（None＝操作していない・確かめている間）。
    pub fn hook_works(&self) -> Option<bool> {
        if !self.armed() {
            return None;
        }
        if self.fallback() {
            return Some(false);
        }
        match self.probe.load(Ordering::Acquire) {
            PROBE_SEEN => Some(true),
            PROBE_MISSED => Some(false),
            _ => None,
        }
    }

    /// フックが付いた（**フックのスレッド**）: 始めた後に手元で離した・押した物を見直す。
    fn resync(&self) {
        let held = self.platform.held_keys();
        let now_held = sync_mods(&held);
        let was = self.synced.swap(now_held, Ordering::AcqRel);
        self.store_pre(&pre_keys(&held));
        for (i, sc) in SYNC.iter().enumerate() {
            let bit = 1 << i;
            let e = match (was & bit != 0, now_held & bit != 0) {
                (true, false) => Ev::Up(*sc),
                (false, true) => Ev::Down(*sc),
                _ => continue,
            };
            self.push(e);
        }
        self.unpark();
    }

    fn opts(&self, send_win: bool, fallback: bool, still: u8) -> Opts {
        Opts { send_win, repeat_ms: self.repeat_ms.load(Ordering::Acquire), repeat_every: self.repeat_every.load(Ordering::Acquire), fallback, still, full: self.full.load(Ordering::Acquire) }
    }

    /// 画面のスレッドか送りのスレッドが固まっている・列が詰まった（フックは素通し）。
    fn stale(&self) -> bool {
        let now = self.now();
        now.saturating_sub(self.ui_beat.load(Ordering::Acquire)) > UI_STALE_MS || now.saturating_sub(self.sender_beat.load(Ordering::Acquire)) > SENDER_STALE_MS || self.queue.free() < 16
    }

    /// 送りの側が覚えを捨てていたら、フックの覚えも合わせる（`stale` を見た後に呼ぶ）。
    fn take_away(&self, dec: &mut Decider) {
        if self.away.swap(false, Ordering::AcqRel) {
            dec.forget_sent();
        }
    }

    /// 列へ積む（フックのスレッド）。あふれたら送りの側で全部離す（落ちた離しの修飾は、押し直さない）。
    fn push(&self, e: Ev) {
        if !self.queue.push(e) {
            if let Ev::Up(sc) = e {
                if let Some(i) = HAND.iter().position(|h| *h == sc) {
                    self.lost_ups.fetch_or(1 << i, Ordering::AcqRel);
                }
            }
            self.lost.store(true, Ordering::Release);
        }
    }

    /// 手で押している修飾の覚え（落ちた道へ移った時の、抜けるキーのため）。
    fn note_hand(&self, raw: Raw) {
        let Some(i) = scan::normalize(raw.vk, raw.scan, raw.extended).and_then(|sc| HAND.iter().position(|h| *h == sc)) else { return };
        if raw.up {
            self.hand.fetch_and(!(1 << i), Ordering::AcqRel);
        } else {
            self.hand.fetch_or(1 << i, Ordering::AcqRel);
        }
    }

    /// **低水準フックの中身**（待たない・確保しない・錠を取らない）。返り値＝手元へ渡さない。
    pub fn hook_key(&self, dec: &mut Decider, raw: Raw, foreground: isize) -> bool {
        self.hook_time.store(raw.time, Ordering::Release);
        // サーバーが入れたキーは相手へ送り返さない
        if raw.own {
            return false;
        }
        self.note_hand(raw);
        // 離した物は「始める前から押していた物」でなくなる（落ちた道へ移る時、古い控えで次の押しを手元の物にしない）
        if raw.up && raw.vk < 256 {
            self.pre[raw.vk as usize / 64].fetch_and(!(1 << (raw.vk % 64)), Ordering::AcqRel);
        }
        if !self.armed.load(Ordering::Acquire) || self.fallback.load(Ordering::Acquire) {
            return false;
        }
        let epoch = self.epoch.load(Ordering::Acquire);
        if dec.epoch != epoch {
            dec.reset(epoch, self.synced.load(Ordering::Acquire), &self.load_pre(), 0);
        }
        let stale = self.stale();
        self.take_away(dec);
        let healthy = !stale && foreground == self.target() && self.outside.load(Ordering::Acquire) == 0;
        if stale && !raw.up && self.stalled.compare_exchange(0, 1, Ordering::AcqRel, Ordering::Acquire).is_ok() {
            self.unpark();
        }
        let (swallow, out) = if healthy {
            let still = dec.again_held(|vk| self.platform.is_down(vk));
            dec.key(raw, self.opts(self.send_win.load(Ordering::Acquire), false, still))
        } else {
            dec.passthrough(raw)
        };
        for &e in out.as_slice() {
            if e == Ev::Exit {
                self.armed.store(false, Ordering::Release);
                self.exit.store(true, Ordering::Release);
            }
            if e == Ev::LeaveFull {
                self.leave_full.store(true, Ordering::Release);
            }
            self.push(e);
        }
        if !out.is_empty() {
            self.unpark();
        }
        swallow
    }

    /// 呑まないマウスの押し・ホイールの前（**低水準フック**・`hook_mouse` より先に呼ぶ）: 固まった時などに離した修飾を相手へ押し直す。
    /// `place` は `hook_mouse` と同じ。欄の外・素通しの間は何もしない。
    pub fn hook_press(&self, dec: &mut Decider, foreground: isize, place: Option<bool>) {
        if !self.armed.load(Ordering::Acquire) || self.fallback.load(Ordering::Acquire) {
            return;
        }
        let outside = match place {
            Some(inside) => !inside,
            None => self.outside.load(Ordering::Acquire) != 0,
        };
        if outside || foreground != self.target() || self.stale() {
            return;
        }
        // この回のキーをまだ 1 つも見ていなければ、フックの覚えに印は無い
        if dec.epoch == self.epoch.load(Ordering::Acquire) {
            self.take_away(dec);
            let still = dec.again_held(|vk| self.platform.is_down(vk));
            for &e in dec.before_mouse(still).as_slice() {
                self.push(e);
            }
        }
        self.push(Ev::Lifted);
        self.unpark();
    }

    /// 低水準のマウスフック（ボタンとホイールだけ）。`time`＝事象の時刻・`place`＝押した所（`winmsg::place`・押しの時だけ）。
    pub fn hook_mouse(&self, foreground: isize, time: u32, place: Option<bool>) {
        if !self.armed.load(Ordering::Acquire) || self.fallback.load(Ordering::Acquire) {
            return;
        }
        self.note_place(time, place);
        if foreground == self.target() && self.queue.free() > 16 {
            self.queue.push(Ev::Mouse(time));
        }
    }

    fn note_place(&self, time: u32, place: Option<bool>) {
        match place {
            Some(false) => self.outside.store(1 << 32 | u64::from(time), Ordering::Release),
            Some(true) => self.outside.store(0, Ordering::Release),
            None => {}
        }
    }

    /// 相手のウィンドウに届いたマウスの伝言（画面のスレッドのウィンドウの手続き・`time`＝`GetMessageTime`・`place` は押しの時だけ）。
    pub fn window_mouse(&self, time: u32, place: Option<bool>) {
        self.mouse_arrived.store(time, Ordering::Release);
        if self.fallback() {
            self.note_place(time, place);
            lock(&self.consumer).pending.push_back(Ev::Mouse(time));
        }
    }

    /// ウィンドウにキーの事象が届いた（`time`＝`GetMessageTime`・離しも）: フックがそれより前までしか見ていなければ、外されている＝落ちた道にする。
    pub fn window_key(&self, time: u32) {
        if self.armed() && !self.fallback.load(Ordering::Acquire) && self.hook_state.load(Ordering::Acquire) == HOOK_ON && time.wrapping_sub(self.hook_time.load(Ordering::Acquire)) as i32 > HOOK_SLACK_MS {
            let mut wake = false;
            {
                let mut c = lock(&self.consumer);
                self.to_fallback_locked(&mut c, &mut wake);
            }
            if wake {
                (self.wake)();
            }
        }
    }

    /// 落ちた道（画面のスレッドのウィンドウの手続き）の 1 つの事象。返り値＝egui へ渡さない。
    pub fn fallback_key(&self, dec: &mut Decider, raw: Raw) -> bool {
        if !self.fallback() || raw.own {
            return false;
        }
        let epoch = self.epoch.load(Ordering::Acquire);
        if dec.epoch != epoch {
            dec.reset(epoch, self.synced.load(Ordering::Acquire), &self.load_pre(), self.hand.load(Ordering::Acquire));
        }
        let (swallow, out) = if self.outside.load(Ordering::Acquire) == 0 {
            dec.key(raw, self.opts(false, true, 0))
        } else {
            dec.passthrough(raw)
        };
        let mut wake = false;
        {
            let mut c = lock(&self.consumer);
            for &e in out.as_slice() {
                if e == Ev::Exit {
                    self.exit.store(true, Ordering::Release);
                }
                if e == Ev::LeaveFull {
                    self.leave_full.store(true, Ordering::Release);
                }
                c.pending.push_back(e);
            }
            self.flush_locked(&mut c, Flush::Frame, &mut wake);
        }
        if out.as_slice().contains(&Ev::Exit) {
            self.armed.store(false, Ordering::Release);
            self.unpark();
        }
        if wake {
            (self.wake)();
        }
        swallow
    }
}

/// このプロセスがキーボードの Raw Input を登録しているか（試しの道具の記録）。
#[cfg(all(windows, feature = "ime-trace"))]
pub fn keyboard_raw_input_registered() -> bool {
    win::keyboard_raw_input_registered()
}

/// 試しの道具（spike-rawkeys）の記録のための物。
#[cfg(any(test, feature = "ime-trace"))]
impl RawKeys {
    /// 今の道。
    pub fn route(&self) -> trace::Route {
        if !self.armed() {
            return trace::Route::Off;
        }
        match self.hook_state.load(Ordering::Acquire) {
            HOOK_FAILED => trace::Route::Failed,
            _ if self.fallback() => trace::Route::Removed,
            HOOK_ON => trace::Route::Hook,
            _ => trace::Route::Waiting,
        }
    }

    /// キーの事象と同じ数え方の今の時刻（ms）。
    pub fn now_tick(&self) -> u32 {
        self.platform.tick_ms()
    }

    fn note_dropped(&self, why: trace::Dropped) {
        self.dropped.store((why as u64) << 32 | u64::from(self.platform.tick_ms()), Ordering::Release);
    }

    /// 画面の回の外（フォーカスの知らせ・送りのスレッド）で外れた訳と時刻（1 回だけ）。
    pub fn take_dropped(&self) -> Option<(trace::Dropped, u32)> {
        let v = self.dropped.swap(0, Ordering::AcqRel);
        let why = match v >> 32 {
            1 => trace::Dropped::Focus,
            2 => trace::Dropped::Front,
            _ => return None,
        };
        Some((why, v as u32))
    }

    /// 操作を始める前から `hwnd` のウィンドウの手続きを見る（操作していない間の日本語入力のキーを控える）。画面のスレッドから呼ぶ。
    #[cfg(all(windows, feature = "ime-trace"))]
    pub fn watch_window(&self, hwnd: isize) {
        win::subclass(hwnd);
    }
}

/// 時刻 `t` が `mark` と同じか後（32 ビットの一周を越えても）。
fn at_or_after(t: u32, mark: u32) -> bool {
    t.wrapping_sub(mark) as i32 >= 0
}

impl Drop for RawKeys {
    fn drop(&mut self) {
        // 寝ている送りのスレッドを起こして終わらせる
        self.unpark();
    }
}
