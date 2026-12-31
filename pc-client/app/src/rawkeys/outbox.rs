//! 送る側の覚え: 相手で押したままになっている物と、行にする所。打ったキーは記録にも `Debug` にも出さない。
//!
//! 離す順は「ふつうのキー → Alt → Win → Shift → Ctrl」。Alt・Win をほかのキーを打たずに離すと相手のメニュー・スタートが開くので、
//! Ctrl を押していなければ、離す直前に Ctrl を 1 回打つ。

use super::scan::{self, LCTRL};
use super::decide::Ev;
use pc_core::proto::{RKey, cmd_rheld, cmd_rkey, cmd_text};

/// 溜まり（まだ出ていない行と `ok` の来ていない行）がこれを越える間は、長押しのくり返しを捨てる。
pub const BUSY_AT: usize = 8;
/// 何か押している間、今の一覧を言い直す間。
pub const HELD_EVERY: u64 = 1000;

/// 行を送る先（本番はつなぎの `LineSender`・試験は並び）。
pub trait KeySink: Send {
    fn send(&self, line: &str) -> bool;
    fn is_up(&self) -> bool;
    /// まだ出ていない行と `ok` の来ていない行の数。
    fn pending(&self) -> usize;
}

impl KeySink for pc_core::link::LineSender {
    fn send(&self, line: &str) -> bool {
        pc_core::link::LineSender::send(self, line)
    }

    fn is_up(&self) -> bool {
        pc_core::link::LineSender::is_up(self)
    }

    fn pending(&self) -> usize {
        pc_core::link::LineSender::pending(self)
    }
}

#[derive(Default)]
pub struct Outbox {
    /// 相手で押したままの物（押した順）。
    held: Vec<u16>,
    /// サーバーが字（`text`・`paste`）を打つ前に離した修飾・固まった時に離した Ctrl・Shift（手元ではまだ押している）。次のキー・マウスの押しの前に押し直す。
    lifted: Vec<u16>,
    /// 一番新しい事象が Alt・Win の押し（このまま離すとメニューが開く）。
    lone: bool,
    /// Unicode の字の上の半分。
    high: Option<u16>,
    /// 最後に一覧を言った（または押した）時。
    said: u64,
}

impl Outbox {
    pub fn holds(&self) -> bool {
        !self.held.is_empty()
    }

    /// 押している物か、後で押し直す物がある。
    pub fn remembers(&self) -> bool {
        !self.held.is_empty() || !self.lifted.is_empty()
    }

    /// 直接入力の接続から字を送った: サーバーは打つ前に持っている修飾を離す。覚えも合わせる（離す行は要らない）。
    pub fn lift_modifiers(&mut self) {
        let lifted = &mut self.lifted;
        self.held.retain(|sc| {
            if scan::is_modifier(*sc) {
                lifted.push(*sc);
                return false;
            }
            true
        });
        self.lone = false;
    }

    /// 離された修飾を、手元でまだ押している間に別のキーを打つ前に押し直す。
    fn press_lifted(&mut self, next: u16, sink: &dyn KeySink, now: u64) {
        if scan::is_modifier(next) {
            self.lifted.retain(|sc| *sc != next);
            return;
        }
        self.press_all_lifted(sink, now);
    }

    fn press_all_lifted(&mut self, sink: &dyn KeySink, now: u64) {
        for sc in std::mem::take(&mut self.lifted) {
            self.down(sc, sink, now);
        }
    }

    fn down(&mut self, sc: u16, sink: &dyn KeySink, now: u64) {
        if !self.held.contains(&sc) && sink.send(&cmd_rkey(RKey::Down, sc)) {
            if self.held.is_empty() {
                self.said = now;
            }
            self.held.push(sc);
        }
        self.lone = scan::is_alt(sc) || scan::is_win(sc);
    }

    fn up(&mut self, sc: u16, sink: &dyn KeySink) {
        self.lifted.retain(|l| *l != sc);
        if let Some(i) = self.held.iter().position(|h| *h == sc) {
            self.held.remove(i);
            sink.send(&cmd_rkey(RKey::Up, sc));
        }
        self.lone = false;
    }

    /// 1 つの事象を行にする。`ReleaseAll` は全部を離す。`Exit` の後始末は呼ぶ側のやめる道（`release_all`）・`Paste`・`AltF4`・`Mouse` は呼ぶ側が見る。
    pub fn apply(&mut self, e: Ev, sink: &dyn KeySink, now: u64) {
        match e {
            Ev::Down(sc) => {
                self.press_lifted(sc, sink, now);
                self.down(sc, sink, now);
            }
            Ev::Up(sc) => self.up(sc, sink),
            Ev::Repeat(sc) => {
                if self.held.contains(&sc) {
                    self.press_lifted(sc, sink, now);
                }
                if self.held.contains(&sc) && sink.pending() <= BUSY_AT && sink.send(&cmd_rkey(RKey::Repeat, sc)) {
                    // Alt・Win の長押しは「ほかのキーを打っていない」まま
                    self.lone &= scan::is_alt(sc) || scan::is_win(sc);
                }
            }
            // `TapMaybe` がここへ来るのは、待った後（`RawKeys::flush_locked`）
            Ev::Tap(sc) | Ev::TapMaybe(sc) => {
                self.press_lifted(sc, sink, now);
                sink.send(&cmd_rkey(RKey::Down, sc));
                sink.send(&cmd_rkey(RKey::Up, sc));
                self.lone = false;
            }
            Ev::Char(unit) => self.char(unit, sink),
            Ev::ReleaseAll => self.release_all(sink),
            Ev::Lifted => self.press_all_lifted(sink, now),
            Ev::Exit | Ev::Paste | Ev::LeaveFull | Ev::AltF4 | Ev::Mouse(_) | Ev::TapCancel => {}
        }
    }

    fn char(&mut self, unit: u16, sink: &dyn KeySink) {
        self.lone = false;
        if (0xD800..0xDC00).contains(&unit) {
            self.high = Some(unit);
            return;
        }
        let high = self.high.take();
        let units: Vec<u16> = high.into_iter().chain([unit]).collect();
        let s: String = char::decode_utf16(units).filter_map(Result::ok).filter(|c| !c.is_control()).collect();
        if !s.is_empty() && sink.send(&cmd_text(&s)) {
            self.lift_modifiers();
        }
    }

    /// 押している物を全部離して、`rheld -` を言う。
    pub fn release_all(&mut self, sink: &dyn KeySink) {
        if self.lone && !self.held.iter().any(|sc| scan::is_ctrl(*sc)) {
            sink.send(&cmd_rkey(RKey::Down, LCTRL));
            sink.send(&cmd_rkey(RKey::Up, LCTRL));
        }
        let order = |sc: u16| {
            if !scan::is_modifier(sc) {
                0
            } else if scan::is_alt(sc) {
                1
            } else if scan::is_win(sc) {
                2
            } else if scan::is_shift(sc) {
                3
            } else {
                4
            }
        };
        let mut held = std::mem::take(&mut self.held);
        held.sort_by_key(|sc| order(*sc));
        for sc in held {
            sink.send(&cmd_rkey(RKey::Up, sc));
        }
        sink.send(&cmd_rheld(&[]));
        self.lifted.clear();
        (self.lone, self.high) = (false, None);
    }

    /// 固まった・事象を落とした時: 全部離すが、押している Ctrl・Shift は覚えておき、次のキーの前に押し直す（離しが来れば忘れる）。
    pub fn release_for_stall(&mut self, sink: &dyn KeySink) {
        let keep: Vec<u16> = self.lifted.iter().chain(&self.held).copied().filter(|sc| scan::is_ctrl(*sc) || scan::is_shift(*sc)).collect();
        self.release_all(sink);
        self.lifted = keep;
    }

    /// 離しを落とした修飾は、押し直さない。
    pub fn unlift(&mut self, sc: u16) {
        self.lifted.retain(|l| *l != sc);
    }

    /// 覚えを捨てる（送らない・つながりが切れた）。
    pub fn forget(&mut self) {
        *self = Outbox::default();
    }

    /// 操作を始めた時: 今押している物を言う。
    pub fn say_held(&mut self, sink: &dyn KeySink, now: u64) {
        sink.send(&cmd_rheld(&self.held));
        self.said = now;
    }

    /// 何か押している間、約 1 秒ごとに言い直す。
    pub fn tick(&mut self, sink: &dyn KeySink, now: u64) {
        if !self.held.is_empty() && now.saturating_sub(self.said) >= HELD_EVERY {
            self.say_held(sink, now);
        }
    }
}
