//! フック → 送りのスレッドの列。入れる側は 1 本（フック）・出す側は 1 本（錠を持った側）。待たない・確保しない・錠を使わない。

use super::decide::Ev;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

pub const CAP: usize = 256;

pub struct Queue {
    slots: [AtomicU64; CAP],
    /// 次に出す番号。
    head: AtomicUsize,
    /// 次に入れる番号。
    tail: AtomicUsize,
}

fn pack(e: Ev) -> u64 {
    let (kind, v): (u64, u64) = match e {
        Ev::Down(sc) => (0, sc.into()),
        Ev::Up(sc) => (1, sc.into()),
        Ev::Repeat(sc) => (2, sc.into()),
        Ev::Tap(sc) => (3, sc.into()),
        Ev::Char(c) => (4, c.into()),
        Ev::Exit => (5, 0),
        Ev::Paste => (6, 0),
        Ev::ReleaseAll => (7, 0),
        Ev::AltF4 => (8, 0),
        Ev::Mouse(n) => (9, n.into()),
        Ev::Lifted => (10, 0),
        Ev::TapMaybe(sc) => (11, sc.into()),
        Ev::TapCancel => (12, 0),
        Ev::LeaveFull => (13, 0),
    };
    kind << 32 | v
}

fn unpack(x: u64) -> Ev {
    let v = x as u32;
    let sc = v as u16;
    match x >> 32 {
        0 => Ev::Down(sc),
        1 => Ev::Up(sc),
        2 => Ev::Repeat(sc),
        3 => Ev::Tap(sc),
        4 => Ev::Char(sc),
        5 => Ev::Exit,
        6 => Ev::Paste,
        8 => Ev::AltF4,
        9 => Ev::Mouse(v),
        10 => Ev::Lifted,
        11 => Ev::TapMaybe(sc),
        12 => Ev::TapCancel,
        13 => Ev::LeaveFull,
        _ => Ev::ReleaseAll,
    }
}

impl Default for Queue {
    fn default() -> Self {
        Queue { slots: std::array::from_fn(|_| AtomicU64::new(0)), head: AtomicUsize::new(0), tail: AtomicUsize::new(0) }
    }
}

impl Queue {
    /// 空きの数（入れる側が呼ぶ）。
    pub fn free(&self) -> usize {
        CAP - self.tail.load(Ordering::Relaxed).wrapping_sub(self.head.load(Ordering::Acquire))
    }

    /// 入れる（いっぱいなら false）。
    pub fn push(&self, e: Ev) -> bool {
        if self.free() == 0 {
            return false;
        }
        let tail = self.tail.load(Ordering::Relaxed);
        self.slots[tail % CAP].store(pack(e), Ordering::Relaxed);
        self.tail.store(tail.wrapping_add(1), Ordering::Release);
        true
    }

    /// 次に入れる番号（試験: ある事象が積んだ物だけを見る）。
    #[cfg(test)]
    pub fn mark(&self) -> usize {
        self.tail.load(Ordering::Relaxed)
    }

    /// `from` の後に積まれた物（出さない）。
    #[cfg(test)]
    pub fn since(&self, from: usize) -> Vec<Ev> {
        (from..self.tail.load(Ordering::Relaxed)).map(|i| unpack(self.slots[i % CAP].load(Ordering::Relaxed))).collect()
    }

    pub fn pop(&self) -> Option<Ev> {
        let head = self.head.load(Ordering::Relaxed);
        if head == self.tail.load(Ordering::Acquire) {
            return None;
        }
        let e = unpack(self.slots[head % CAP].load(Ordering::Relaxed));
        self.head.store(head.wrapping_add(1), Ordering::Release);
        Some(e)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_come_out_in_the_order_they_went_in_and_a_full_queue_refuses() {
        let q = Queue::default();
        let all = [Ev::Down(0x1e), Ev::Up(0xe01d), Ev::Repeat(0xe11d), Ev::Tap(0x29), Ev::Char(0x3042), Ev::Exit, Ev::Paste, Ev::ReleaseAll, Ev::AltF4, Ev::Mouse(7), Ev::Lifted, Ev::TapMaybe(0x29), Ev::TapCancel, Ev::LeaveFull];
        for e in all {
            assert!(q.push(e));
        }
        assert_eq!(std::iter::from_fn(|| q.pop()).collect::<Vec<_>>(), all);
        for i in 0..CAP {
            assert!(q.push(Ev::Down(i as u16)));
        }
        assert_eq!((q.free(), q.push(Ev::Up(1))), (0, false));
        assert_eq!(q.pop(), Some(Ev::Down(0)));
        assert!(q.push(Ev::Up(1)));
    }

    #[test]
    fn one_producer_and_one_consumer_on_two_threads_lose_nothing() {
        let q = std::sync::Arc::new(Queue::default());
        let q2 = q.clone();
        let t = std::thread::spawn(move || {
            for i in 0..20_000u32 {
                while !q2.push(Ev::Mouse(i)) {
                    std::thread::yield_now();
                }
            }
        });
        let mut next = 0;
        while next < 20_000 {
            if let Some(e) = q.pop() {
                assert_eq!(e, Ev::Mouse(next));
                next += 1;
            }
        }
        t.join().unwrap();
    }
}
