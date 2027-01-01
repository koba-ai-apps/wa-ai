//! でたらめな事象の列の試験（決まった種で数万通り）。押す・離す・くり返し・固まる・戻る・付け直し・落ちた道・抜ける・`text` の後・つなぎ直し・
//! 欄の外の押し・固まっている間の修飾のくり返しを混ぜ、手元の Windows と相手（サーバー）の「押している」を写した形で、いつも守る決まりを
//! 確かめる。本物のキーもフックも使わない。
//!
//! 守る決まり:
//! 1. 手元へ通した押しの離しは必ず手元へ通る。
//! 2. 相手へ送った押しは必ず離しで終わる（手を全部離せば、相手には何も残らない）。
//! 3. 抜けた後・素通しの間は 1 つも送らない。
//! 4. Ctrl+Alt+Q はいつでも効く。
//! 5. 字を送る瞬間の相手の修飾は、手で押している修飾（呑んで押し始めた Ctrl・Shift は、固まっている間のくり返しで手元へ移った後も必ず
//!    押されていて、手で押していない修飾は押されていない）。

use super::tests::{Link, Os};
use super::*;
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

const HWND: isize = 100;
const SEQUENCES: u64 = 40_000;

/// （仮想キー, スキャンコード, 拡張）。
const KEYS: &[(u32, u32, bool)] = &[
    (0xA2, 0x1D, false),
    (0xA3, 0x1D, true),
    (0xA0, 0x2A, false),
    (0xA1, 0x36, true),
    (0xA4, 0x38, false),
    (0xA5, 0x38, true),
    (0x5B, 0x5B, true),
    (0x41, 0x1E, false),
    (0x45, 0x12, false),
    (0x51, 0x10, false),
    (0x56, 0x2F, false),
    (0x4C, 0x26, false),
    (0x09, 0x0F, false),
    (0x1B, 0x01, false),
    (0x73, 0x3E, false),
    (0x2E, 0x53, true),
    (0xF3, 0x29, false),
    (0x2C, 0x37, true),
    // 字の仮のキー（'*' の番号は左 Shift と同じ）と、AltGr の偽の左 Ctrl
    (0xE7, 0x2A, false),
    (0xA2, 0x21D, false),
    // Alt+半角/全角（漢字）: 番号は半角/全角と同じ・ふつうのキー
    (0x19, 0x29, false),
];
const HANKAKU: usize = 16;
const KANJI: usize = 20;
const LCTRL: usize = 0;
const LALT: usize = 4;
const RALT: usize = 5;
const Q: usize = 9;
const A: usize = 7;
const DEL: usize = 15;
/// 修飾のキー（番号）と、相手へ送る字。偽の左 Ctrl（19）は左 Ctrl。
const MODS: &[(usize, &str)] = &[(0, "1d"), (1, "e01d"), (2, "2a"), (3, "36"), (4, "38"), (5, "e038"), (6, "e05b"), (19, "1d")];

/// 相手に何かを打たせる物があるか。Win・Alt を離す前にメニューを開かせないための Ctrl の 1 打ち（押す・離す・離す の並び）だけは別。
fn sends(evs: &[Ev]) -> bool {
    let mut i = 0;
    while i < evs.len() {
        match evs[i..] {
            [Ev::Down(a), Ev::Up(b), Ev::Up(menu), ..] if a == scan::LCTRL && b == scan::LCTRL && (scan::is_win(menu) || scan::is_alt(menu)) => i += 3,
            [Ev::Down(_) | Ev::Repeat(_) | Ev::Tap(_) | Ev::TapMaybe(_) | Ev::Char(_), ..] => return true,
            _ => i += 1,
        }
    }
    false
}

struct Rand(u64);

impl Rand {
    fn next(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }

    fn chance(&mut self, of_100: u64) -> bool {
        self.next(100) < of_100
    }
}

struct World {
    seed: u64,
    rand: Rand,
    keys: Arc<RawKeys>,
    now: Arc<AtomicU64>,
    os: Os,
    link: Link,
    hook: Decider,
    window: Decider,
    time: u32,
    front: isize,
    /// 手で押している物・手元の Windows が押していると思う物・相手（サーバー）が押していると思う物。
    physical: BTreeSet<usize>,
    local: BTreeSet<usize>,
    remote: BTreeSet<String>,
    /// フックが付いている・Windows に黙って外された。
    installed: bool,
    removed: bool,
    /// まだウィンドウの手続きが受けていないマウスの事象。
    mouse: Vec<(u32, Option<bool>)>,
    send_win: bool,
    /// この回に押しを呑んで、まだ押している修飾（くり返しが手元へ通っても残す）。
    swallowed: BTreeSet<usize>,
    /// 字を送る瞬間に相手の Ctrl・Shift を確かめた回数と、そのうち手元へ移っていた物の回数。
    checked: u64,
    checked_moved: u64,
    /// 相手へ届いた番号 0x29 の押しの数・半角/全角の長押しを確かめた回数。
    toggles: u64,
    held_checked: u64,
    /// Alt+半角/全角の離しが、別の仮想キーで来た・来なかった回数。
    other_ends: u64,
    log: Vec<String>,
}

impl World {
    fn new(seed: u64) -> World {
        let now = Arc::new(AtomicU64::new(10_000));
        let os = Os::default();
        let n = now.clone();
        let keys = RawKeys::manual(Box::new(os.clone()), Box::new(move || n.load(Ordering::SeqCst)), Arc::new(|| {}));
        let mut w = World { seed, rand: Rand(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1), keys, now, os, link: Link::default(), hook: Decider::new(), window: Decider::new(), time: 1000, front: HWND, physical: BTreeSet::new(), local: BTreeSet::new(), remote: BTreeSet::new(), installed: false, removed: false, mouse: Vec::new(), send_win: true, swallowed: BTreeSet::new(), checked: 0, checked_moved: 0, toggles: 0, held_checked: 0, other_ends: 0, log: Vec::new() };
        w.keys.set_area([0, 0, 800, 600]);
        // 始める前から手元で押している物がある時
        if w.rand.chance(40) {
            for _ in 0..1 + w.rand.next(3) {
                let k = w.rand.next(KEYS.len() as u64) as usize;
                if KEYS[k].0 != 0xE7 && KEYS[k].1 < 0x100 && KEYS[k].0 != 0xF3 {
                    w.physical.insert(k);
                    w.local.insert(k);
                }
            }
        }
        w.arm();
        w
    }

    fn fail(&self, what: &str) -> ! {
        panic!("seed {}: {what}\n手: {:?} 手元: {:?} 相手: {:?}\n{}", self.seed, self.physical, self.local, self.remote, self.log.join("\n"));
    }

    fn sync_held(&self) {
        *self.os.held.lock().unwrap() = self.local.iter().map(|k| KEYS[*k].0).collect();
    }

    fn arm(&mut self) {
        self.sync_held();
        let before = self.keys.epoch.load(Ordering::Acquire);
        self.keys.apply(Some((Want { pc: "a".into(), hwnd: HWND, send_win: self.send_win }, Box::new(self.link.clone()))));
        // 付け直す回は、付くまで手元のキー
        if self.keys.epoch.load(Ordering::Acquire) != before {
            (self.installed, self.removed) = (false, false);
            self.swallowed.clear();
        }
        self.receive();
    }

    /// フックが付く（付かなければ落ちた道）。
    fn install(&mut self, ok: bool) {
        if self.keys.armed() && !self.installed && !self.keys.fallback() {
            self.log.push(format!("フックが付く {ok}"));
            self.sync_held();
            self.keys.hook_result(ok);
            self.installed = ok;
            self.receive();
        }
    }

    fn advance(&mut self, ms: u64) {
        self.now.fetch_add(ms, Ordering::SeqCst);
        self.time = self.time.wrapping_add(ms as u32);
    }

    /// 相手のサーバーの決まりで、届いた行を「押している」へ写す。
    fn receive(&mut self) {
        let lines = std::mem::take(&mut *self.link.lines.lock().unwrap());
        for line in lines {
            self.log.push(format!("  相手 ← {line}"));
            let mut words = line.split(' ');
            match (words.next(), words.next(), words.next()) {
                (Some("rkey"), Some("d"), Some(sc)) => {
                    self.toggles += u64::from(sc == "29");
                    self.remote.insert(sc.to_owned());
                }
                (Some("rkey"), Some("u"), Some(sc)) => {
                    self.remote.remove(sc);
                }
                (Some("rheld"), Some(list), _) => self.remote.retain(|sc| list.split(',').any(|l| l == sc)),
                // 字を打つ前に、持っている修飾を離す
                (Some("text"), ..) => self.remote.retain(|sc| !["1d", "e01d", "2a", "36", "38", "e038", "e05b", "e05c"].contains(&sc.as_str())),
                _ => {}
            }
        }
    }

    /// 手の 1 つの事象。
    fn event(&mut self, k: usize, up: bool) {
        self.event_as(k, KEYS[k], up);
    }

    /// 番号 0x29 の 2 つ（半角/全角と Alt+半角/全角）は同じ物理キー: 片方を押している間は、もう片方を押せない。
    /// Alt+半角/全角は Alt を押している時だけ（先に Alt を押す）。
    fn press(&mut self, k: usize) {
        if (k == HANKAKU && self.physical.contains(&KANJI)) || (k == KANJI && self.physical.contains(&HANKAKU)) {
            return;
        }
        if k == KANJI && !(self.physical.contains(&LALT) || self.physical.contains(&RALT)) {
            if self.physical.contains(&k) {
                return;
            }
            self.event(LALT, false);
            self.settle();
        }
        self.event(k, false);
    }

    /// 手を離す。番号 0x29 の物理キーは、離しが別の仮想キー（半角/全角・Alt+半角/全角）で来る事も、来ない事もある。
    fn let_go(&mut self, k: usize) {
        if k != HANKAKU && k != KANJI {
            return self.event(k, true);
        }
        let how = self.rand.next(4);
        self.other_ends += u64::from(k == KANJI && how != 0);
        match how {
            0 => self.event(k, true),
            1 => self.event_as(k, KEYS[HANKAKU + KANJI - k], true),
            2 => self.event_as(k, (0xF4, 0x29, false), true),
            _ => {
                self.log.push(format!("{k} の離しは来ない"));
                self.physical.remove(&k);
                self.local.remove(&k);
                self.sync_held();
            }
        }
    }

    /// 物理キー `k` の事象（`vk`・`scan`・`extended`＝その事象で言う値）。
    fn event_as(&mut self, k: usize, (vk, scan, extended): (u32, u32, bool), up: bool) {
        self.time = self.time.wrapping_add(1);
        let alt_down = self.local.contains(&LALT) || self.local.contains(&RALT);
        let raw = Raw { vk, scan, extended, up, alt_down, time: self.time, own: false };
        self.log.push(format!("{} {k}（vk {vk:#x}）", if up { "離す" } else { "押す" }));
        let repeat = !up && self.physical.contains(&k);
        if up {
            self.physical.remove(&k);
        } else {
            self.physical.insert(k);
        }
        let armed = self.keys.armed();
        let mut swallowed = false;
        if self.installed && !self.removed && armed {
            let healthy_front = self.front == HWND;
            let stale = {
                let now = self.now.load(Ordering::SeqCst);
                now.saturating_sub(self.keys.ui_beat.load(Ordering::Acquire)) > UI_STALE_MS || now.saturating_sub(self.keys.sender_beat.load(Ordering::Acquire)) > SENDER_STALE_MS
            };
            let outside = self.keys.outside.load(Ordering::Acquire) != 0;
            let mark = self.keys.queue.mark();
            swallowed = self.keys.hook_key(&mut self.hook, raw, self.front);
            if (!healthy_front || stale || outside) && !self.keys.fallback() {
                if swallowed && !self.keys.exit.load(Ordering::Acquire) {
                    self.fail("素通しの間に呑んだ");
                }
                if sends(&self.keys.queue.since(mark)) {
                    self.fail("素通しの間に送る物を積んだ");
                }
            }
        }
        // 偽の左 Ctrl（19）は相手へ送らない物: 呑んでいる修飾に数えない
        if KEYS[k].1 < 0x100 && MODS.iter().any(|(m, _)| *m == k) {
            if !up && swallowed {
                self.swallowed.insert(k);
            } else if !repeat {
                self.swallowed.remove(&k);
            }
        }
        // Ctrl+Alt+Del は相手の押したままをわざと離す
        if k == DEL && !up && !swallowed {
            self.swallowed.clear();
        }
        if up && swallowed && self.local.contains(&k) {
            self.fail("手元へ通した押しの離しを呑んだ");
        }
        if !swallowed {
            if up {
                // Windows の「押している」は仮想キーごと（AltGr の偽の左 Ctrl と本物の左 Ctrl は 1 つ）
                // 偽の離しで手元の OS からも消えた物は、もう「押している」と言えない
                for l in self.local.iter().filter(|l| **l != k && KEYS[**l].0 == vk) {
                    self.swallowed.remove(l);
                }
                self.local.retain(|l| KEYS[*l].0 != vk);
                // 別の仮想キーで離しが来ても、手はその物理キーを離している
                self.local.remove(&k);
            } else {
                self.local.insert(k);
            }
            // ウィンドウの手続き（手前の時だけ届く）
            if self.front == HWND && self.keys.armed() {
                self.keys.window_key(self.time);
                if self.keys.fallback() {
                    self.keys.fallback_key(&mut self.window, raw);
                }
            }
        }
        // 手元の OS の「押している」（呑んだ物は入らない）。次の事象の時の問い合わせはこれを見る
        self.sync_held();
        self.receive();
    }

    fn set_front(&mut self, front: isize) {
        self.log.push(format!("手前 {front}"));
        self.front = front;
        self.os.front.store(front as usize, Ordering::SeqCst);
        // ウィンドウの手続きのフォーカスの失い（画面のスレッドが固まっていれば後で届く）。落ちた道はウィンドウに届くキーで動くので、先に必ず届く
        if front != HWND && (self.keys.fallback() || self.rand.chance(50)) {
            self.log.push("焦点を失う".into());
            self.keys.focus_lost(HWND);
        }
    }

    fn tick(&mut self) {
        self.log.push("送りの糸".into());
        // 長い空き: 呑んだだけの物の覚えは捨てる（手元が知っている物は、押し直し続ける）
        if self.now.load(Ordering::SeqCst).saturating_sub(self.keys.sender_beat.load(Ordering::Acquire)) > AWAY_MS {
            self.swallowed.retain(|k| self.local.contains(k));
        }
        self.keys.tick();
        self.receive();
    }

    /// 画面のスレッドが固まっている間の、押し続けている Ctrl・Shift の長押しのくり返し。
    fn frozen_repeat(&mut self) {
        let held: Vec<usize> = self.physical.iter().copied().filter(|k| *k < 4).collect();
        if held.is_empty() || !self.keys.armed() {
            return;
        }
        let k = held[self.rand.next(held.len() as u64) as usize];
        self.log.push("固まる".into());
        self.advance(UI_STALE_MS + 1);
        self.tick();
        self.settle();
        for _ in 0..1 + self.rand.next(3) {
            self.event(k, false);
            self.settle();
        }
        self.beat();
    }

    fn beat(&mut self) {
        self.log.push("画面の鼓動".into());
        self.keys.beat();
    }

    /// 画面の回: 届いた伝言を受け、マウスの行を出して済みにする。
    fn frame(&mut self) {
        self.log.push("画面の回".into());
        for (time, place) in std::mem::take(&mut self.mouse) {
            self.keys.window_mouse(time, place.filter(|_| self.keys.fallback()));
        }
        self.keys.beat();
        self.keys.frame_start();
        self.keys.flush_before_mouse();
        self.keys.mouse_done();
        self.receive();
    }

    fn click(&mut self) {
        self.time = self.time.wrapping_add(1);
        let place = [Some(true), Some(true), Some(false), None][self.rand.next(4) as usize];
        self.log.push(format!("釦 {place:?}"));
        if self.installed && !self.removed {
            self.keys.hook_press(&mut self.hook, self.front, place);
            self.keys.hook_mouse(self.front, self.time, place);
        }
        self.mouse.push((self.time, place));
    }

    fn settle(&mut self) {
        if !self.keys.armed() {
            self.installed = false;
            self.removed = false;
        }
        if self.keys.fallback() {
            self.installed = false;
        }
    }

    /// 手元の事象を除く、間に起きる事。
    fn noise(&mut self) {
        match self.rand.next(10) {
            0 | 1 => self.tick(),
            2 => self.beat(),
            3 => {
                let ms = self.rand.next(1500);
                self.log.push(format!("{ms}ms"));
                self.advance(ms);
            }
            4 => {
                let front = if self.front == HWND { HWND + 1 } else { HWND };
                self.set_front(front);
            }
            5 => self.frame(),
            6 => self.click(),
            // 外すのは時間切れの後（`LowLevelHooksTimeout`・300ms 以上）
            7 if self.rand.chance(30) => {
                self.log.push("Windows がフックを外す".into());
                self.removed = self.installed;
                self.advance(300);
            }
            8 if self.rand.chance(30) => {
                self.log.push("字を送った".into());
                self.keys.text_sent();
                self.receive();
                self.remote.retain(|sc| !["1d", "e01d", "2a", "36", "38", "e038", "e05b", "e05c"].contains(&sc.as_str()));
            }
            _ => self.tick(),
        }
        self.settle();
    }

    fn step(&mut self) {
        let choice = self.rand.next(100);
        match choice {
            0..45 => {
                let k = self.rand.next(KEYS.len() as u64) as usize;
                let held = self.physical.contains(&k);
                // 押している物は、離すかくり返す（字の仮のキーは押し・離しの組で来る物で、くり返しは無い）
                let up = held && (KEYS[k].0 == 0xE7 || self.rand.chance(70));
                if up {
                    self.let_go(k);
                } else {
                    self.press(k);
                }
            }
            45..55 => {
                if let Some(&k) = self.physical.iter().nth(self.rand.next(self.physical.len().max(1) as u64) as usize) {
                    self.let_go(k);
                }
            }
            55..62 => {
                let ok = !self.rand.chance(10);
                self.install(ok);
            }
            62..64 => {
                self.log.push("やめる".into());
                self.keys.apply(None);
                self.receive();
            }
            64..70 => {
                self.log.push("始める・設定が変わる".into());
                self.send_win = self.rand.chance(60);
                self.keys.take_exit();
                if self.link.down.load(Ordering::SeqCst) {
                    self.link = Link::default();
                    self.keys.apply(None);
                }
                self.arm();
            }
            70..71 => {
                self.log.push("つながりが切れる".into());
                self.link.down.store(true, Ordering::SeqCst);
                self.remote.clear();
            }
            71..74 => self.exit_check(),
            74..80 => self.type_check(),
            80..85 => self.frozen_repeat(),
            85..88 => self.long_press_check(),
            _ => self.noise(),
        }
        self.settle();
    }

    /// 送りのスレッドを `ms` の間、10ms ごとに回す（画面のスレッドは鼓動する）。
    fn run_sender(&mut self, ms: u64) {
        for _ in 0..ms / 10 {
            self.advance(10);
            self.keys.beat();
            self.keys.tick();
        }
        self.receive();
    }

    /// 半角/全角の 1 つの組（記録の形）: 前の仮想キーの離しと次の押し（`press_first` は順が逆の配列）。
    fn ime_pair(&mut self, press_first: bool) {
        for up in if press_first { [false, true] } else { [true, false] } {
            self.event(HANKAKU, up);
        }
    }

    /// 長押し 1 回は、切り替え 1 回（最初の間の後に速い組が続く形）。その後のもう 1 回の押しは、また 1 回。
    fn long_press_check(&mut self) {
        let ready = |w: &World| w.keys.armed() && w.installed && !w.removed && !w.keys.fallback() && w.front == HWND && !w.link.down.load(Ordering::SeqCst) && w.keys.outside.load(Ordering::Acquire) == 0;
        if !ready(self) || self.physical.contains(&KANJI) || self.local.contains(&KANJI) {
            return;
        }
        // 前の打ちと間を空けて、待たせている物を流してから
        self.frame();
        for ms in [HOLD_MS + 1, 1500] {
            self.advance(ms);
            self.beat();
            self.tick();
        }
        self.settle();
        if !ready(self) {
            return;
        }
        self.log.push("半角/全角の長押し".into());
        let before = self.toggles;
        let press_first = self.rand.chance(50);
        self.ime_pair(press_first);
        // くり返しが 1 個だけの形（約 500〜530ms で手を離した）は、離しが来ないので 2 回押しと区別できない
        let repeats = 2 + self.rand.next(20);
        for i in 0..repeats {
            let step = 15 + self.rand.next(30);
            self.advance(if i == 0 { 498 } else { step });
            self.beat();
            self.tick();
            self.ime_pair(press_first);
            if self.rand.chance(30) {
                self.tick();
            }
        }
        self.run_sender(200);
        if self.toggles - before != 1 {
            self.fail(&format!("長押し 1 回で切り替えが {} 回", self.toggles - before));
        }
        let gap = [80, 234, 500, 900][self.rand.next(4) as usize];
        self.advance(gap);
        self.beat();
        self.tick();
        self.ime_pair(press_first);
        self.run_sender(200);
        if self.toggles - before != 2 {
            self.fail(&format!("長押しの後のもう 1 回で合わせて {} 回", self.toggles - before));
        }
        self.held_checked += 1;
        self.settle();
    }

    /// 字を送る瞬間の相手の修飾。固まった後・列があふれた後でも、次の字の前にそろっている。
    fn type_check(&mut self) {
        // ふだんの形（フックが付き、手前で、欄の中）にしてから打つ
        if !(self.keys.armed() && self.installed && !self.removed && !self.keys.fallback() && self.front == HWND && !self.link.down.load(Ordering::SeqCst)) {
            return;
        }
        self.frame();
        self.advance(HOLD_MS + 1);
        self.beat();
        self.tick();
        self.beat();
        self.settle();
        if self.physical.contains(&A) {
            self.event(A, true);
        }
        if !(self.keys.armed() && self.keys.outside.load(Ordering::Acquire) == 0) {
            return;
        }
        self.log.push("字を打つ".into());
        self.event(A, false);
        if self.local.contains(&A) {
            return;
        }
        self.tick();
        if !self.keys.armed() {
            return;
        }
        if !self.remote.contains("1e") {
            self.fail("呑んだ字が相手へ行かない");
        }
        for (k, sc) in MODS {
            let ctrl_shift = ["1d", "e01d", "2a", "36"].contains(sc);
            if ctrl_shift && self.swallowed.contains(k) {
                self.checked += 1;
                self.checked_moved += u64::from(self.local.contains(k));
                if !self.remote.contains(*sc) {
                    self.fail(&format!("字を送る時、手で押している {sc} が相手で抜けている"));
                }
            }
        }
        for sc in &self.remote {
            if MODS.iter().any(|(_, m)| m == sc) && !MODS.iter().any(|(k, m)| m == sc && self.physical.contains(k)) {
                self.fail(&format!("字を送る時、手で押していない {sc} が相手で押されている"));
            }
        }
        self.event(A, true);
        self.settle();
    }

    /// Ctrl+Alt+Q はいつでも効く（固まっていても・手前でなくても・落ちた道でも）。
    fn exit_check(&mut self) {
        self.keys.take_exit();
        // つながりがあり、拾う道がある時だけ（付く前は手元のキー・落ちた道は手前の時だけ届く）
        if !self.keys.armed() || self.link.down.load(Ordering::SeqCst) || !(self.installed || self.keys.fallback()) {
            return;
        }
        for k in [Q, LCTRL, LALT] {
            if self.physical.contains(&k) {
                self.event(k, true);
                self.settle();
            }
        }
        if !self.keys.armed() || !(self.installed || self.keys.fallback()) {
            return;
        }
        for (i, k) in [LCTRL, LALT, Q].into_iter().enumerate() {
            // 途中で固まる・外される・手前でなくなる
            for _ in 0..self.rand.next(3) {
                if self.rand.chance(70) {
                    self.noise();
                }
            }
            if self.removed || self.keys.fallback() {
                // 外された事は、次のキーがウィンドウに届いて分かる
                self.set_front(HWND);
                self.advance(100);
            }
            if !self.keys.armed() || !(self.installed || self.keys.fallback()) {
                return;
            }
            self.log.push(format!("抜ける組の {i}"));
            self.event(k, false);
        }
        if !self.keys.exit.load(Ordering::Acquire) {
            self.fail("Ctrl+Alt+Q が効かない");
        }
        self.settle();
        let mark = self.keys.queue.mark();
        self.event(LCTRL, true);
        self.event(LCTRL, false);
        if sends(&self.keys.queue.since(mark)) {
            self.fail("抜けた後に送る物を積んだ");
        }
        self.tick();
        self.settle();
    }

    /// 手を全部離して落ち着いた後: 手元にも相手にも何も残らない。
    fn finish(&mut self) {
        self.log.push("手を全部離す".into());
        let mut held: Vec<usize> = self.physical.iter().copied().collect();
        // Alt が先の順も、後の順も
        if self.rand.chance(50) {
            held.reverse();
        }
        for k in held {
            self.let_go(k);
            self.settle();
        }
        // フックは必ず付く: 付く前に離した物は、付いた時に見直す
        self.install(true);
        for _ in 0..3 {
            self.frame();
            self.advance(HOLD_MS + 1);
            self.beat();
            self.tick();
            self.settle();
        }
        if !self.local.is_empty() {
            self.fail("手元に押したままが残る");
        }
        if !self.link.down.load(Ordering::SeqCst) && !self.remote.is_empty() {
            self.fail("操作中の相手に押したままが残る");
        }
        self.keys.apply(None);
        self.tick();
        self.receive();
        if !self.link.down.load(Ordering::SeqCst) && !self.remote.is_empty() {
            self.fail("やめた後の相手に押したままが残る");
        }
        // やめた後は何も出ない: フックが外れる前に届いた事象も、ウィンドウの道も、何も呑まず何も送らない
        self.link.lines.lock().unwrap().clear();
        for k in [LCTRL, LALT, A, Q] {
            for up in [false, true] {
                let (vk, scan, extended) = KEYS[k];
                self.time = self.time.wrapping_add(1);
                let raw = Raw { vk, scan, extended, up, alt_down: false, time: self.time, own: false };
                if self.keys.hook_key(&mut self.hook, raw, HWND) || self.keys.fallback_key(&mut self.window, raw) {
                    self.fail("やめた後に呑んだ");
                }
                if self.keys.queue.pop().is_some() {
                    self.fail("やめた後に列へ積んだ");
                }
            }
        }
        self.keys.hook_mouse(HWND, self.time, Some(true));
        self.tick();
        if !self.link.lines.lock().unwrap().is_empty() || self.keys.queue.pop().is_some() {
            self.fail("やめた後に送った");
        }
    }
}

#[test]
fn random_sequences_never_leave_a_key_pressed_on_either_side() {
    let (mut steps, mut checked, mut moved, mut long_presses, mut other_ends) = (0u64, 0u64, 0u64, 0u64, 0u64);
    for seed in 1..=SEQUENCES {
        let mut w = World::new(seed);
        let n = 10 + w.rand.next(70);
        for _ in 0..n {
            w.step();
            w.log.truncate(2000);
        }
        steps += n;
        w.finish();
        checked += w.checked;
        moved += w.checked_moved;
        long_presses += w.held_checked;
        other_ends += w.other_ends;
    }
    println!("{SEQUENCES} 通り・{steps} 手・字を送る時の Ctrl/Shift の確かめ {checked} 回（うち手元へ移った後 {moved} 回）・半角/全角の長押し {long_presses} 回・Alt+半角/全角の別の離し {other_ends} 回");
    assert!(long_presses >= 1000, "長押しの確かめが届いていない: {long_presses}");
    assert!(other_ends >= 3000, "別の離しの確かめが届いていない: {other_ends}");
    // 空振りしていない事
    assert!(checked >= 3000 && moved >= 500,"確かめが届いていない: {checked} {moved}");
}
