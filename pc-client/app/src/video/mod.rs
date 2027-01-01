//! 画面共有の動画（H.264）の戻し: 接続ごとの戻しの控え（`Player`）。呼ぶのは戻しのスレッドだけ。
//! - 始め・抜けた後・失敗した後は、鍵の画像（それだけで戻せる画像）が来るまで戻さない（乱れた画像を出さない）。
//! - ハードで失敗したらソフトで開き直し、ソフトでも 2 回失敗したら諦める（呼び手が静止画を頼む）。しばらく出せたら数え直す。
//! - 出すはずの番号の画像が出ない回は数える。少し遅れて出る戻し手は、番号で合わせて前の画像を出す（`LATE_MAX` まで）。
//! - 画像はメモリだけ。失敗の知らせに中身を書かない。

pub mod mf;
pub mod yuv;

use eframe::egui::{Color32, ColorImage};
use mf::{H264Decoder, Nv12};
use pc_core::proto::{Area, VideoFrame};
use std::collections::VecDeque;
use std::sync::{Arc, Once, OnceLock};
use std::time::Instant;

/// ソフトの戻しがこの回数失敗したら、この接続では動画をやめる。
const GIVE_UP_AFTER: u8 = 2;
/// 出すはずの番号の画像が出ない回がこれだけ続いたら失敗とみなす（低い遅れの戻しは 1 枚入れれば 1 枚出る）。
const SILENT_MAX: u32 = 30;
/// この枚数を出せたら、失敗の数は忘れる（たまの失敗が積もって静止画に落ちない）。
const RECOVER_AFTER: u32 = 300;
/// 出てくるのがこの枚数まで遅れた画像は、番号で合わせて出す。
const LATE_MAX: usize = 2;
/// 使い回す画像の入れ物の数。
const CANVASES: usize = 3;

/// この PC で戻せるか（確かめ終わっていれば）。
static CAN: OnceLock<bool> = OnceLock::new();

/// 確かめ（戻しを 1 回開いてみる）を裏のスレッドで始める（1 回だけ・呼ぶスレッドの COM の初期化の形を替えない）。
fn probe_in_background() {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        let spawned = std::thread::Builder::new().name("video-probe".into()).spawn(|| {
            let _ = CAN.set(mf::probe());
        });
        if spawned.is_err() {
            let _ = CAN.set(false);
        }
    });
}

/// この PC で動画を戻せるか。まだ確かめ中は None（画面のスレッドは待たない）。初めて呼んだ時に確かめが始まる。
pub fn ready() -> Option<bool> {
    probe_in_background();
    CAN.get().copied()
}

/// 確かめ終わっていれば、その答え（確かめは始めない）。
pub fn known() -> Option<bool> {
    CAN.get().copied()
}

/// 確かめ終わるまで待って答える（試験と測りの道具）。
pub fn available() -> bool {
    probe_in_background();
    *CAN.wait()
}

/// 戻し手（製品は Media Foundation・試験は偽物）。
pub trait Decode {
    fn is_hardware(&self) -> bool;
    /// `H264Decoder::decode` と同じ。
    fn decode(&mut self, data: &[u8], pts: i64, want: bool, out: &mut dyn FnMut(Nv12<'_>)) -> Result<usize, String>;
}

impl Decode for H264Decoder {
    fn is_hardware(&self) -> bool {
        H264Decoder::is_hardware(self)
    }

    fn decode(&mut self, data: &[u8], pts: i64, want: bool, out: &mut dyn FnMut(Nv12<'_>)) -> Result<usize, String> {
        H264Decoder::decode(self, data, pts, want, out)
    }
}

/// 戻し手の開き方（ハードか・幅・高さ）。
type Opener = Box<dyn FnMut(bool, u32, u32) -> Result<Box<dyn Decode>, String>>;

/// 入れた画像の控え（出てきた画像の番号に合わせる）。
#[derive(Clone, Copy)]
pub struct Fed {
    pub id: u64,
    pub w: u32,
    pub h: u32,
    pub area: Option<Area>,
    pub age_ms: Option<u32>,
    pub since: Instant,
}

/// 1 枚を入れた結果。
pub enum Outcome {
    /// 出す画像と、その画像を入れた時の控え（遅れて出る戻し手では、今入れた画像より前の物）。
    Picture(Arc<ColorImage>, Fed),
    /// 戻した（出すと言っていない）か、まだ出ない。
    Quiet,
    /// 戻せなかった（鍵の画像を待っている・壊れた画像）。鍵の画像を頼む。
    Skipped,
    /// この PC では戻せない（静止画に落ちる）。
    GiveUp,
}

pub struct Player {
    open: Opener,
    decoder: Option<Box<dyn Decode>>,
    software: bool,
    failures: u8,
    waiting_key: bool,
    silent: u32,
    /// 前の失敗の後に出せた枚数。
    good: u32,
    /// 入れた画像の控え（古い順・`LATE_MAX`＋今の 1 枚）。
    recent: VecDeque<Fed>,
    pool: Vec<Arc<ColorImage>>,
    /// 置き場の番（`Batch::epoch`）。
    epoch: u64,
}

impl Default for Player {
    fn default() -> Player {
        Player::with(Box::new(|hardware, width, height| H264Decoder::new(hardware, width, height).map(|d| Box::new(d) as Box<dyn Decode>)))
    }
}

/// 入れ物を 1 つ（使い終わった同じ大きさの物があれば使い回す＝毎回の大きな確保をしない）。
fn canvas(pool: &mut Vec<Arc<ColorImage>>, width: usize, height: usize) -> Arc<ColorImage> {
    pool.retain(|c| c.resolution() == [width, height]);
    match pool.iter().position(|c| Arc::strong_count(c) == 1) {
        Some(i) => pool.swap_remove(i),
        None => Arc::new(ColorImage::new([width, height], vec![Color32::BLACK; width * height])),
    }
}

/// 戻した面を `width`×`height` の画像にする。大きさが頭の行と違う（16 の倍数の余りより大きい）・面が足りなければ None。
fn picture(pool: &mut Vec<Arc<ColorImage>>, n: &Nv12<'_>, width: usize, height: usize) -> Option<Arc<ColorImage>> {
    if n.width < width || n.height < height || n.width - width >= 16 || n.height - height >= 16 {
        return None;
    }
    let mut image = canvas(pool, width, height);
    // 1 画素は RGBA の 4 バイト
    let (rgba, _) = Arc::get_mut(&mut image)?.as_raw_mut().as_chunks_mut::<4>();
    if !yuv::nv12_to_rgba(n.y, n.uv, n.stride, width, height, rgba) {
        return None;
    }
    pool.push(image.clone());
    if pool.len() > CANVASES {
        pool.remove(0);
    }
    Some(image)
}

impl Player {
    fn with(open: Opener) -> Player {
        Player { open, decoder: None, software: false, failures: 0, waiting_key: true, silent: 0, good: 0, recent: VecDeque::new(), pool: Vec::new(), epoch: 0 }
    }

    /// 試験用の戻し手を差す。
    #[cfg(test)]
    pub(crate) fn with_decoder(open: impl FnMut(bool, u32, u32) -> Result<Box<dyn Decode>, String> + 'static) -> Player {
        Player::with(Box::new(open))
    }

    /// 画像が抜けた（置き場があふれた）: 次の鍵の画像まで戻さない。遅れて出る戻し手が持っている前の画像も出さない
    /// （控えを捨てる＝番号が合わない・古い範囲の画像が出るとクリックがずれる）。
    pub fn lost(&mut self) {
        self.waiting_key = true;
        self.recent.clear();
    }

    /// 映すのをやめて始め直した（置き場の番が替わった）: やめた間の画像は届いていない＝次の鍵の画像まで戻さない。
    pub fn watching(&mut self, epoch: u64) {
        if std::mem::replace(&mut self.epoch, epoch) != epoch {
            self.lost();
        }
    }

    pub fn is_hardware(&self) -> bool {
        self.decoder.as_ref().is_some_and(|d| d.is_hardware())
    }

    /// 失敗: 戻しを捨てる。ハードならソフトへ・ソフトなら数える。
    fn failed(&mut self) -> Outcome {
        let hardware = self.is_hardware();
        (self.decoder, self.waiting_key, self.silent, self.good) = (None, true, 0, 0);
        self.recent.clear();
        if hardware {
            self.software = true;
        } else {
            self.failures += 1;
        }
        if self.failures >= GIVE_UP_AFTER { Outcome::GiveUp } else { Outcome::Skipped }
    }

    fn start(&mut self, width: u32, height: u32) -> bool {
        if !self.software {
            match (self.open)(true, width, height) {
                Ok(d) => {
                    self.decoder = Some(d);
                    return true;
                }
                Err(_) => self.software = true,
            }
        }
        self.decoder = (self.open)(false, width, height).ok();
        self.decoder.is_some()
    }

    /// 1 枚（Annex B の 1 こま・大きさは頭の行の物）を戻す。`want`＝画像を出す（偽は続きの画像のために戻すだけ）。
    pub fn feed(&mut self, v: &VideoFrame, want: bool) -> Outcome {
        if self.failures >= GIVE_UP_AFTER {
            return Outcome::GiveUp;
        }
        if self.waiting_key && !v.key {
            return Outcome::Skipped;
        }
        if self.decoder.is_none() && !self.start(v.w, v.h) {
            self.failures = GIVE_UP_AFTER;
            return Outcome::GiveUp;
        }
        let Some(decoder) = &mut self.decoder else { return Outcome::GiveUp };
        self.recent.push_back(Fed { id: v.id, w: v.w, h: v.h, area: v.area, age_ms: v.age_ms, since: v.since });
        while self.recent.len() > LATE_MAX + 1 {
            self.recent.pop_front();
        }
        let (mut got, mut bad) = (None, false);
        let (pool, recent) = (&mut self.pool, &self.recent);
        let done = decoder.decode(&v.data, v.id as i64, want, &mut |n| {
            // 番号の合う控えがある画像だけ（出るのが遅れた前の画像は、`LATE_MAX` 枚まで）・新しい物を残す
            let Some(fed) = recent.iter().find(|f| f.id as i64 == n.pts) else { return };
            match picture(pool, &n, fed.w as usize, fed.h as usize) {
                Some(image) => {
                    if got.as_ref().is_none_or(|(_, f): &(Arc<ColorImage>, Fed)| f.id < fed.id) {
                        got = Some((image, *fed));
                    }
                }
                None => bad = true,
            }
        });
        if done.is_err() || bad {
            return self.failed();
        }
        self.waiting_key = false;
        match got {
            Some((image, fed)) => {
                self.silent = 0;
                self.good = self.good.saturating_add(1);
                if self.good >= RECOVER_AFTER {
                    self.failures = 0;
                }
                Outcome::Picture(image, fed)
            }
            None => {
                // 出すはずの画像が出なかった（枚数だけ出ても、前の古い画像では出た内に数えない）
                if want {
                    self.silent += 1;
                    if self.silent >= SILENT_MAX {
                        return self.failed();
                    }
                }
                Outcome::Quiet
            }
        }
    }
}

#[cfg(test)]
mod tests;
