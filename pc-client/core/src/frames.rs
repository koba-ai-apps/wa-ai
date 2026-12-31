//! 画面共有の画像の置き場（PC ごとの接続に 1 つ）。静止画（JPEG）は「一番新しい 1 枚」だけを持つ＝受ける方が速くても溜まらない。
//! 動画（H.264）の続きの画像は前の画像が要るので順に並べる（上限を越えたら全部捨てて「抜けた」の印＝鍵の画像から）。
//! つなぎのスレッドが `put`／`put_video` し、戻しのスレッドが `drain` する。画像はメモリだけ（ファイル・記録に残さない）。

use crate::proto::{ScreenFrame, VideoFrame};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// 新しい画像を置いた時・映すのをやめた時に呼ぶ（戻しのスレッドを起こす）。
pub type Notify = Arc<dyn Fn() + Send + Sync>;

/// 戻す前に並べておく画像の上限（サーバーは受けたと言っていない画像が 4 枚ほどで止まる＝ふだんは数枚）。
const QUEUE_MAX: usize = 32;
const QUEUE_BYTES: usize = 48 << 20;

/// 置き場の 1 つ分。
pub enum Packet {
    /// 静止画（`since`＝受けた時）。
    Still { frame: ScreenFrame, since: Instant },
    Video(VideoFrame),
}

/// `drain` で取った分。
#[derive(Default)]
pub struct Batch {
    pub packets: Vec<Packet>,
    /// この前に動画の画像を捨てた（続きが切れた）。
    pub lost: bool,
    /// 映すのをやめるたびに増える番（変わっていれば、前の続きは使えない）。
    pub epoch: u64,
}

#[derive(Default)]
struct Queue {
    packets: VecDeque<Packet>,
    bytes: usize,
    lost: bool,
    epoch: u64,
}

pub struct FrameSlot {
    queue: Mutex<Queue>,
    /// 映している間だけ真。偽の間に来た画像は捨てる・つなぎのスレッドは大きくなった読みの溜まりを縮める。
    on: AtomicBool,
    /// この接続では動画を戻せない（静止画を頼む）。
    video_failed: AtomicBool,
    /// 鍵の画像を待っている（`view … vk` を頼む）。
    key_wanted: AtomicBool,
    notify: Option<Notify>,
}

fn size(p: &Packet) -> usize {
    match p {
        Packet::Still { frame, .. } => frame.base64().len(),
        Packet::Video(v) => v.data.len(),
    }
}

impl FrameSlot {
    pub fn new(notify: Option<Notify>) -> Arc<FrameSlot> {
        Arc::new(FrameSlot { queue: Mutex::default(), on: AtomicBool::new(false), video_failed: AtomicBool::new(false), key_wanted: AtomicBool::new(false), notify })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn is_on(&self) -> bool {
        self.on.load(Ordering::Acquire)
    }

    /// 映し始める・やめる。やめると置いてある画像を捨てて、戻しのスレッドに知らせる（戻しの道具を片付ける）。
    pub fn set_on(&self, on: bool) {
        let was = self.on.swap(on, Ordering::AcqRel);
        if !on {
            {
                let mut q = self.lock();
                *q = Queue { epoch: q.epoch + u64::from(was), ..Queue::default() };
            }
            self.key_wanted.store(false, Ordering::Release);
            if was {
                self.wake();
            }
        }
    }

    pub fn video_failed(&self) -> bool {
        self.video_failed.load(Ordering::Acquire)
    }

    pub fn set_video_failed(&self) {
        self.video_failed.store(true, Ordering::Release);
    }

    pub fn key_wanted(&self) -> bool {
        self.key_wanted.load(Ordering::Acquire)
    }

    pub fn set_key_wanted(&self, wanted: bool) {
        self.key_wanted.store(wanted, Ordering::Release);
    }

    fn wake(&self) {
        if let Some(n) = &self.notify {
            n();
        }
    }

    /// 静止画を置く（前の静止画は捨てる・動画の並びはそのまま）。映していない間は何もしない。
    pub fn put(&self, frame: ScreenFrame) {
        {
            let mut q = self.lock();
            if !self.is_on() {
                return;
            }
            q.packets.retain(|p| !matches!(p, Packet::Still { .. }));
            q.bytes = q.packets.iter().map(size).sum();
            Self::push(&mut q, Packet::Still { frame, since: Instant::now() });
        }
        self.wake();
    }

    /// 動画の 1 枚を並べる。映していない間は何もしない。
    pub fn put_video(&self, frame: VideoFrame) {
        {
            let mut q = self.lock();
            if !self.is_on() {
                return;
            }
            Self::push(&mut q, Packet::Video(frame));
        }
        self.wake();
    }

    fn push(q: &mut Queue, p: Packet) {
        let add = size(&p);
        if q.packets.len() >= QUEUE_MAX || q.bytes.saturating_add(add) > QUEUE_BYTES {
            q.packets.clear();
            (q.bytes, q.lost) = (0, true);
        }
        q.bytes += add;
        q.packets.push_back(p);
    }

    /// 並んでいる分を全部取る。
    pub fn drain(&self) -> Batch {
        let mut q = self.lock();
        q.bytes = 0;
        Batch { packets: q.packets.drain(..).collect(), lost: std::mem::take(&mut q.lost), epoch: q.epoch }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    fn frame(id: u64) -> ScreenFrame {
        ScreenFrame::new(id, 4, 2, "AQID".into())
    }

    fn video(id: u64, len: usize) -> VideoFrame {
        VideoFrame { id, w: 64, h: 32, key: false, data: vec![0; len], area: None, age_ms: None, since: Instant::now() }
    }

    fn ids(b: &Batch) -> Vec<(char, u64)> {
        b.packets.iter().map(|p| match p {
            Packet::Still { frame, .. } => ('s', frame.id),
            Packet::Video(v) => ('v', v.id),
        }).collect()
    }

    #[test]
    fn only_the_newest_picture_stays_and_nothing_is_kept_while_not_watching() {
        let calls = Arc::new(AtomicUsize::new(0));
        let c = calls.clone();
        let s = FrameSlot::new(Some(Arc::new(move || {
            c.fetch_add(1, Ordering::SeqCst);
        })));
        s.put(frame(1));
        s.put_video(video(2, 3));
        assert!(s.drain().packets.is_empty() && calls.load(Ordering::SeqCst) == 0, "映していない間は捨てる");
        s.set_on(true);
        (2..=5).for_each(|i| s.put(frame(i)));
        assert_eq!(ids(&s.drain()), [('s', 5)], "新しい 1 枚だけ残る");
        assert!(s.drain().packets.is_empty());
        assert_eq!(calls.load(Ordering::SeqCst), 4);
        s.put(frame(6));
        s.set_on(false);
        assert_eq!(calls.load(Ordering::SeqCst), 6, "やめた事も知らせる");
        assert!(s.drain().packets.is_empty(), "やめたら置いてある絵も捨てる");
        s.set_on(false);
        assert_eq!(calls.load(Ordering::SeqCst), 6, "やめたままは知らせない");
        s.set_on(true);
        assert_eq!(s.drain().epoch, 1, "やめた回数（やめたままの言い直しは数えない）");
    }

    #[test]
    fn video_pictures_keep_their_order_and_a_full_queue_is_thrown_away_with_the_lost_mark() {
        let s = FrameSlot::new(None);
        s.set_on(true);
        s.put_video(video(1, 3));
        s.put(frame(2));
        s.put_video(video(3, 3));
        s.put(frame(4));
        let got = s.drain();
        assert_eq!(ids(&got), [('v', 1), ('v', 3), ('s', 4)], "動画の絵は順のまま・静止画は新しい 1 枚");
        assert!(!got.lost);
        for i in 0..=QUEUE_MAX as u64 {
            s.put_video(video(i, 3));
        }
        let got = s.drain();
        assert_eq!((ids(&got), got.lost), (vec![('v', QUEUE_MAX as u64)], true), "枚数の上限");
        for i in 0..=(QUEUE_BYTES / (4 << 20)) as u64 {
            s.put_video(video(i, 4 << 20));
        }
        assert!(s.drain().lost, "大きさの上限");
        assert!(!s.drain().lost, "印は 1 回だけ");
    }

    #[test]
    fn the_decoder_marks_stay_with_the_connection_and_a_wanted_key_is_forgotten_when_watching_stops() {
        let s = FrameSlot::new(None);
        s.set_on(true);
        s.set_video_failed();
        s.set_key_wanted(true);
        s.set_on(false);
        s.set_on(true);
        assert!(s.video_failed() && !s.key_wanted());
    }
}
