//! 画面共有の橋渡し: PC ごとの「映して・やめて」の言い方と、画像を戻すスレッド（画面のスレッドの外の 1 本）、マウスとキーの操作の関所。
//! 流れ: つなぎのスレッドが `FrameSlot` へ置く（静止画は新しい 1 枚・動画の続きの画像は順に並ぶ） → 戻しのスレッドが取って戻し、`PictureSlot` へ
//! 一番新しい 1 枚を置いて画面を起こす → 画面が欄に描き、描いた番号を `ScreenWatch` に書く → 次の見回りで「受けた」を言う。
//! サーバーが動画を送れて（caps `pcvideo`）この PC で戻せる時は動画を頼む。戻せなくなったらその接続では静止画を頼む。
//! 欄を描かなかった回・映せない回（自分の PC・切れた・ロック・隠れた）は、その場で「やめて」を言う。
//!
//! **操作の行が出る所は `ScreenSt::operate` の 1 か所だけ**（映している・`pckeys` を言った・この回にその PC を操作している欄がある時だけ）。
//! 押している物（ボタン・Ctrl・Shift）はここだけが覚え、操作していない回・撮れない回・映すのをやめる前・画面を替える前に離す行を出す。
//! サーバーが `released` を言ったら「押している」の覚えを消すだけ（押し直さない）。断りや `released` は遅れて次の押しに届くことがあるので、
//! 手を離した時と操作をやめる時は、覚えに関係なく出した押しの分の `up`・`mod … 0` を出す（要らない分はサーバーが無視する）。
//! 打った字は覚えない・記録に出さない。
//! 直接入力（`rawkeys`・caps `rawkeys`）の間は、キーは `rawkeys` のフックの側が送る。ここは `rawkeys 1|0` を言い、フックの相手を切り替え（`Direct`）、
//! マウスの行に修飾を付けない（修飾はキーの道だけが押す）。
//! 画像はメモリだけ。失敗の知らせ・記録に中身を書かない。

use super::pc::{Effect, PcState};
use crate::model::{Picture, PictureSlot, ScreenOp, ScreenPoint, ScreenShare, ScreenState, ScreenWatch};
use crate::rawkeys::{KeySink, RawKeys, Want};
use crate::video::{self, Outcome, Player};
use eframe::egui::ColorImage;
use pc_core::frames::{Batch, FrameSlot, Packet};
use pc_core::link::LineSender;
use pc_core::proto::{self, CursorAt, CursorShape, Msg, Tap, VIEW_WIDTH_MAX, VIEW_WIDTH_MIN};
use std::collections::VecDeque;
use std::io::Cursor;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

/// 見ている間に言い直す間（サーバーは 2.5 秒来なければ止める）。
const SAY_EVERY: Duration = Duration::from_secs(1);
/// 欄の大きさを動かしている間は言い直さない（この間同じ幅なら言う）。
const WIDTH_SETTLE: Duration = Duration::from_millis(400);
/// この画素以内の揺れでは言い直さない（刻んで切り上げると、欄より大きい画像を縮めて字がにじむ）。
const WIDTH_SLACK: u32 = 1;
/// 見ている範囲を動かしている間の言い直しの間（サーバーは一番新しい範囲を撮る。止まるのを待たずに、空いた所を早く埋める）。
const ROI_EVERY: Duration = Duration::from_millis(200);
/// 動画を戻せるかの確かめ（裏のスレッド）が終わったかを見直す間。
const PROBE_AGAIN: Duration = Duration::from_millis(30);
/// 鍵の画像を頼み直す間（鍵の画像は大きいので、待つ間に何度も頼まない）。
const KEY_AGAIN: Duration = Duration::from_secs(1);
/// 映し始めてから、これだけ 1 枚も届かなければ「届かない」と出す。
pub const LATE_AFTER: Duration = Duration::from_secs(4);
/// 矢印を動かす行の間（毎秒 60 前後・サーバーの決めは 120 まで）。
pub const MOVE_EVERY: Duration = Duration::from_millis(16);
/// 手元の字をこれより長く・改行を含んで入れる時は、貼り付け（`paste`）にする（UTF-16 の単位）。
const PASTE_OVER: usize = 100;
/// 戻してよい画像の 1 辺の上限（これより大きい物は、中身を戻す前に断る）。
const MAX_SIDE: u32 = VIEW_WIDTH_MAX;
/// 返事（`tapped`）を待つ押しを覚える数の上限。
const PRESSES_KEPT: usize = 16;
/// 相手の矢印の描き直し: 頼まない・形が変わった時だけ（操作中）・届くたび（「見る」で矢印を描く間）。
const REPAINT_NONE: u8 = 0;
const REPAINT_SHAPE: u8 = 1;
const REPAINT_EVERY: u8 = 2;

fn wants_repaint(mode: u8, shape_changed: bool) -> bool {
    mode == REPAINT_EVERY || (mode == REPAINT_SHAPE && shape_changed)
}

/// 欲しい画像の長い辺の画素数 → サーバーへ頼む幅。
pub fn asked_width(px: u32) -> u32 {
    px.clamp(VIEW_WIDTH_MIN, VIEW_WIDTH_MAX)
}

/// JPEG を画面の画像にする。壊れた物・大きすぎる物は None（大きさは頭だけ読んで、中身を戻す前に断る）。
fn decode(jpeg: &[u8]) -> Option<ColorImage> {
    use image::ImageDecoder;
    let decoder = image::codecs::jpeg::JpegDecoder::new(Cursor::new(jpeg)).ok()?;
    let (w, h) = decoder.dimensions();
    if !(1..=MAX_SIDE).contains(&w) || !(1..=MAX_SIDE).contains(&h) {
        return None;
    }
    let rgb = image::DynamicImage::from_decoder(decoder).ok()?.into_rgb8();
    Some(ColorImage::from_rgb([w as usize, h as usize], rgb.as_raw()))
}

type Job = (Arc<FrameSlot>, Arc<PictureSlot>);

/// 画面を少し後（まとめて）描き直す頼み。`Bridge::set_cursor_wake` で後から入れる。
type Soon = Arc<OnceLock<Arc<dyn Fn() + Send + Sync>>>;

/// 置き場から取った分を戻して画面の置き場へ。出すのは一番後ろの 1 枚だけ（その前の動画の画像は、続きのために戻すだけ）。
fn show(batch: Batch, player: &mut Player, slot: &FrameSlot, out: &PictureSlot, generation: u64) {
    player.watching(batch.epoch);
    if batch.lost {
        player.lost();
        slot.set_key_wanted(true);
    }
    let count = batch.packets.len();
    for (i, packet) in batch.packets.into_iter().enumerate() {
        let last = i + 1 == count;
        match packet {
            // 後ろに新しい画像がある静止画は戻さない
            Packet::Still { .. } if !last => {}
            Packet::Still { frame, since } => match frame.jpeg().and_then(|j| decode(&j)) {
                Some(image) => {
                    let age = frame.age_ms.map(|ms| (since, ms));
                    out.put_picture(generation, Picture { seq: 0, frame_id: frame.id, image: Arc::new(image), area: frame.area, video: false, age });
                    // サーバーが静止画を返している間は鍵の画像を頼み続けない（同じ静止画が 1 秒ごとに来る）。動画が戻って鍵の画像で
                    // なければ、戻しが飛ばした時にまた頼む
                    slot.set_key_wanted(false);
                }
                None => out.reject(generation, frame.id),
            },
            Packet::Video(v) => match player.feed(&v, last) {
                Outcome::Picture(image, fed) => {
                    slot.set_key_wanted(false);
                    let age = fed.age_ms.map(|ms| (fed.since, ms));
                    out.put_picture(generation, Picture { seq: 0, frame_id: fed.id, image, area: fed.area, video: true, age });
                    // 遅れて出る戻し手: 出たのは前の画像でも、今の番号は受けたと数える（言わないと次が来ない）
                    if last && fed.id != v.id {
                        out.skip(generation, v.id);
                    }
                }
                Outcome::Quiet => {
                    slot.set_key_wanted(false);
                    // 出すはずの画像が出なかった＝受けた番号には数える（言わないと次が来ない）
                    if last {
                        out.skip(generation, v.id);
                    }
                }
                Outcome::Skipped => {
                    slot.set_key_wanted(true);
                    out.skip(generation, v.id);
                }
                Outcome::GiveUp => {
                    slot.set_video_failed();
                    out.skip(generation, v.id);
                }
            },
        }
    }
}

/// 戻しのスレッド（受け手は 1 本・`Bridge` と置き場が無くなれば終わる）。
#[derive(Clone)]
pub(super) struct Decoder {
    tx: Sender<Job>,
    /// 相手の矢印が動いた時の描き直し（全部の PC で 1 つ）。
    soon: Soon,
}

impl Decoder {
    pub(super) fn start(wake: Arc<dyn Fn() + Send + Sync>) -> Decoder {
        let (tx, rx) = channel::<Job>();
        std::thread::Builder::new()
            .name("screen-decode".into())
            .spawn(move || {
                // 動画の戻しの控え（映している接続ごと・やめたら片付ける）
                let mut players: Vec<(Weak<FrameSlot>, Player)> = Vec::new();
                while let Ok((slot, out)) = rx.recv() {
                    players.retain(|(w, _)| w.upgrade().is_some_and(|s| s.is_on()));
                    // 世代は画像を取る前に控える（取った後でやめた画像は置かない）
                    let generation = out.generation();
                    let batch = slot.drain();
                    if batch.packets.is_empty() && !batch.lost {
                        continue;
                    }
                    let me = Arc::downgrade(&slot);
                    let at = players.iter().position(|(w, _)| w.ptr_eq(&me)).unwrap_or_else(|| {
                        players.push((me, Player::default()));
                        players.len() - 1
                    });
                    show(batch, &mut players[at].1, &slot, &out, generation);
                    wake();
                }
            })
            .expect("糸を起こせない");
        Decoder { tx, soon: Soon::default() }
    }

    pub(super) fn set_soon(&self, soon: Arc<dyn Fn() + Send + Sync>) {
        let _ = self.soon.set(soon);
    }

    /// 新しいつなぎに 1 つの置き場（新しい画像が来たら戻しのスレッドを起こす）。
    fn slot(&self, out: &Arc<PictureSlot>) -> Arc<FrameSlot> {
        let cell: Arc<OnceLock<Weak<FrameSlot>>> = Arc::default();
        let (me, tx, out) = (cell.clone(), self.tx.clone(), out.clone());
        let slot = FrameSlot::new(Some(Arc::new(move || {
            if let Some(slot) = me.get().and_then(Weak::upgrade) {
                let _ = tx.send((slot, out.clone()));
            }
        })));
        let _ = cell.set(Arc::downgrade(&slot));
        slot
    }
}

/// 頼む形: 長い辺の上限と、見ている範囲（None＝全体）と、動画か。
type Shape = (u32, Option<[u16; 4]>, bool);

/// 動画の作り手の開き直しになる替わりか（長い辺の上限・範囲の大きさ・範囲の有る無し。位置だけの替わりは違う）。
fn reopens(a: Shape, b: Shape) -> bool {
    a.0.abs_diff(b.0) > WIDTH_SLACK || a.1.map(|r| (r[2], r[3])) != b.1.map(|r| (r[2], r[3]))
}

/// `key`＝動画の鍵の画像をください。
fn line(ack: u64, mon: Option<u8>, (width, roi, video): Shape, key: bool) -> String {
    match roi {
        _ if video => proto::cmd_view_video(ack, mon, width, roi, key),
        Some(roi) => proto::cmd_view_roi(ack, mon, width, roi),
        None => proto::cmd_view(ack, mon, width),
    }
}

/// 映している間の控え。
struct Viewing {
    mon: Option<u8>,
    shape: Shape,
    /// まだ言っていない形（この時から同じ）。
    pending: Option<(Shape, Instant)>,
    /// 今の形にした時（範囲の言い直しの間はここから数える＝「受けた」で毎回言っていても間が空く）。
    shaped: Instant,
    ack: u64,
    said: Instant,
    since: Instant,
    /// 鍵の画像を最後に頼んだ時。
    key_asked: Option<Instant>,
}

/// 相手の PC で押したままにしている物（この接続で自分が押した分だけ）。
#[derive(Clone, Copy, Default)]
struct Held {
    left: bool,
    right: bool,
    ctrl: bool,
    shift: bool,
}

impl Held {
    /// 離す行（`self` か `other` で押している分だけ）。
    fn release_lines(self, other: Held) -> Vec<String> {
        [(self.left || other.left, proto::cmd_up(true)), (self.right || other.right, proto::cmd_up(false)), (self.ctrl || other.ctrl, proto::cmd_mod(true, false)), (self.shift || other.shift, proto::cmd_mod(false, false))]
            .into_iter()
            .filter(|(held, _)| *held)
            .map(|(_, line)| line)
            .collect()
    }
}

/// 返事（`tapped`）を待っている押し。
struct Sent {
    frame: u64,
    left: bool,
    /// 何番目の押しか（後の押しがあれば、この返事は今の押しの物ではない）。
    n: u64,
}

/// 字を `text` の 1 行に載る長さ（UTF-16 の単位）で切る。
fn chunks(s: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![String::new()];
    let mut len = 0;
    for c in s.chars() {
        if len + c.len_utf16() > proto::INPUT_TEXT_MAX {
            out.push(String::new());
            len = 0;
        }
        len += c.len_utf16();
        out.last_mut().expect("1 つはある").push(c);
    }
    out.retain(|s| !s.is_empty());
    out
}

/// PC ごとの画面共有。
pub(super) struct ScreenSt {
    decoder: Decoder,
    /// 今のつなぎの置き場。
    slot: Arc<FrameSlot>,
    out: Arc<PictureSlot>,
    on: Option<Viewing>,
    /// この接続で `pckeys 1` を言った。
    keys_said: bool,
    /// サーバーが押したままにしていると見ている物。
    held: Held,
    /// 押す行を出して、まだ離す行を出していない物（`released`・断りで `held` が消えても、離す行は出す）。
    owed: Held,
    sent: VecDeque<Sent>,
    presses: u64,
    /// 左・右の一番新しい押しの番号。
    latest: [u64; 2],
    /// 相手の矢印が動いた時の描き直し方（`REPAINT_…`・`ScreenWatch` の `arrow`／`operate`・caps `pckeys` のサーバーだけ）。
    repaint: Arc<AtomicU8>,
    /// 最後に矢印の行を出した時と、その点。
    moved_at: Option<Instant>,
    sent_point: Option<ScreenPoint>,
    /// 間引いて、まだ出していない矢印の点。
    pending_move: Option<ScreenPoint>,
    /// サーバーの `pcap no`。
    blocked: bool,
    cursor: Option<CursorAt>,
    /// サーバーが操作を受けなかった知らせ（数え, 訳の語）。
    note: Option<(u32, String)>,
    /// `rawkeys 1` を言っている。
    raw_said: bool,
    /// この回に直接入力で操作しているウィンドウと Win・Alt+Tab を送るか（`Direct` が取る）。
    direct: Option<(isize, bool)>,
    /// この回に `rawkeys 0` を言った・サーバーが `released` と言った（`Direct` が取る＝フックを先に離す）。
    raw_off: bool,
    released: bool,
    /// サーバーの `ime`。
    ime: Option<bool>,
    /// この回に直接入力の間の字（`text`・`paste`）を出した（`Direct` が取る）。
    texted: bool,
}

impl ScreenSt {
    pub(super) fn new(decoder: Decoder) -> ScreenSt {
        let out: Arc<PictureSlot> = Arc::default();
        let slot = decoder.slot(&out);
        ScreenSt { decoder, slot, out, on: None, keys_said: false, held: Held::default(), owed: Held::default(), sent: VecDeque::new(), presses: 0, latest: [0; 2], repaint: Arc::default(), moved_at: None, sent_point: None, pending_move: None, blocked: false, cursor: None, note: None, raw_said: false, direct: None, raw_off: false, released: false, ime: None, texted: false }
    }

    /// つなぎの設定に渡す「`cur` が届いた」の起こし方（形を受ける）: 要る時だけ、まとめて描き直す。
    pub(super) fn cursor_wake(&self) -> Arc<dyn Fn(Option<CursorShape>) + Send + Sync> {
        let (repaint, soon, last) = (self.repaint.clone(), self.decoder.soon.clone(), Mutex::new(None));
        Arc::new(move |shape| {
            let changed = last.lock().is_ok_and(|mut l| std::mem::replace(&mut *l, shape) != shape);
            if wants_repaint(repaint.load(Ordering::Relaxed), changed) {
                if let Some(soon) = soon.get() {
                    soon();
                }
            }
        })
    }

    /// 見回りで受けた `cur`。返り値＝この行のために描き直しが要る。
    pub(super) fn on_cursor(&mut self, msg: &Msg) -> bool {
        let before = self.cursor.map(|c| c.shape);
        self.on_msg(msg);
        wants_repaint(self.repaint.load(Ordering::Relaxed), before != self.cursor.map(|c| c.shape))
    }

    /// つなぎを作り直す: 前のつなぎの画像が混ざらないよう置き場を新しくし、返した物をつなぎの設定に渡す。
    pub(super) fn new_link(&mut self) -> Arc<FrameSlot> {
        self.reset();
        self.keys_said = false;
        self.slot = self.decoder.slot(&self.out);
        self.slot.clone()
    }

    /// 接続が切れた: 映していた扱いをやめ、次の接続でまた `pckeys 1` を言う。
    pub(super) fn lost(&mut self) {
        self.reset();
        self.keys_said = false;
    }

    /// やめる・作り直した: 映していた扱いをやめる（つながり直して欄が出ていれば、言い直す）。
    pub(super) fn reset(&mut self) {
        self.on = None;
        self.slot.set_on(false);
        self.out.clear();
        self.forget();
        (self.blocked, self.cursor) = (false, None);
        (self.raw_said, self.direct, self.ime) = (false, None, None);
        self.repaint.store(REPAINT_NONE, Ordering::Relaxed);
    }

    /// 押している物の覚えを消す（送らない）。
    fn forget(&mut self) {
        (self.held, self.owed) = (Held::default(), Held::default());
        self.sent.clear();
        (self.moved_at, self.sent_point, self.pending_move) = (None, None, None);
    }

    /// 押している物を離す（覚えも消す）。
    fn release(&mut self, st: &PcState, out: &mut Vec<Effect>) {
        for line in self.held.release_lines(self.owed) {
            st.send(&line, out);
        }
        self.forget();
    }

    /// 映している（「やめて」をまだ言っていない）。
    pub(super) fn viewing(&self) -> bool {
        self.on.is_some()
    }

    /// やめる。映していたなら、サーバーへ言う行（押している物を離す行・`view … off`）を返す。
    pub(super) fn stop(&mut self) -> Vec<String> {
        let Some(ack) = self.on.as_ref().map(|v| v.ack) else { return Vec::new() };
        let mut lines = self.held.release_lines(self.owed);
        let raw = self.raw_said;
        if raw {
            lines.push(proto::cmd_rawkeys(false));
        }
        lines.push(proto::cmd_view_off(ack));
        self.reset();
        self.raw_off |= raw;
        lines
    }

    /// サーバーの行のうち、画面共有の操作に関わる物。
    pub(super) fn on_msg(&mut self, msg: &Msg) {
        match msg {
            // サーバーが離した: 「押している」の覚えを消す（押し直さない・離す行の覚えは残す）
            Msg::Released => {
                self.released = self.raw_said;
                self.held = Held::default();
                (self.moved_at, self.sent_point, self.pending_move) = (None, None, None);
            }
            Msg::Tapped { frame, word } => {
                self.tapped(*frame, word);
                if matches!(word.as_str(), "busy" | "fail") {
                    self.tell(word);
                }
            }
            Msg::InputRefused { word } => self.tell(word),
            Msg::Capture(ok) if self.on.is_some() => self.blocked = !ok,
            Msg::RemoteIme(on) if self.raw_said => self.ime = *on,
            // 以前のサーバー（`pckeys` を言わない）の矢印は使わない
            Msg::Cursor(at) if self.on.is_some() && self.keys_said => self.cursor = *at,
            _ => {}
        }
    }

    /// 押しの返事。画像の番号で、どの押しの返事かを照らす。押せなかったのが今の押しなら、押している扱いをやめる。
    fn tapped(&mut self, frame: u64, word: &str) {
        let Some(sent) = self.sent.iter().position(|s| s.frame == frame).and_then(|i| self.sent.remove(i)) else { return };
        if word == "ok" || self.latest[usize::from(!sent.left)] != sent.n {
            return;
        }
        if sent.left {
            (self.held.left, self.owed.left) = (false, false);
        } else {
            (self.held.right, self.owed.right) = (false, false);
        }
    }

    fn tell(&mut self, word: &str) {
        let n = self.note.as_ref().map_or(0, |(n, _)| *n);
        self.note = Some((n.wrapping_add(1), word.to_owned()));
    }

    /// **操作の行が出るただ 1 か所**。`watch`＝この回に欄がこの PC を描いた物（映せる時だけ）。映している・`pckeys` を言った・
    /// 欄が操作している（同じ画面の番号）・相手の画面が撮れるのでなければ、何も出さない（押している物は `step` が離す・打った物は捨てる）。
    pub(super) fn operate(&mut self, ops: Vec<ScreenOp>, watch: Option<&ScreenWatch>, st: &PcState, now: Instant, out: &mut Vec<Effect>) -> Option<Duration> {
        let open = self.keys_said && !self.blocked && watch.is_some_and(|w| w.operate && self.on.as_ref().is_some_and(|v| v.mon == w.mon));
        let ask = ops.iter().find_map(|o| if let ScreenOp::Direct { hwnd, send_win } = o { Some((*hwnd, *send_win)) } else { None });
        let ask = ask.filter(|_| open && st.caps.as_ref().is_some_and(|c| c.can_rawkeys()));
        self.switch_raw(ask.is_some(), st, out);
        self.direct = ask.filter(|_| self.raw_said);
        if !open {
            return None;
        }
        // 直接入力の間の修飾はキーの道だけが押す
        let raw = self.raw_said;
        for op in ops {
            match op {
                ScreenOp::Move(at) => {
                    if self.moved_at.is_none_or(|t| now.saturating_duration_since(t) >= MOVE_EVERY) {
                        self.send_move(at, st, now, out);
                    } else {
                        self.pending_move = Some(at);
                    }
                }
                ScreenOp::Press { at, left, ctrl, shift } => {
                    self.pending_move = None; // 押す行が点を持つ
                    self.set_mods(ctrl && !raw, shift && !raw, st, out);
                    let held = if left { self.held.left } else { self.held.right };
                    if !held && st.send(&proto::cmd_tap(at.frame, at.x, at.y, if left { Tap::DownLeft } else { Tap::DownRight }), out) {
                        if left {
                            (self.held.left, self.owed.left) = (true, true);
                        } else {
                            (self.held.right, self.owed.right) = (true, true);
                        }
                        self.presses += 1;
                        self.latest[usize::from(!left)] = self.presses;
                        self.sent.push_back(Sent { frame: at.frame, left, n: self.presses });
                        if self.sent.len() > PRESSES_KEPT {
                            self.sent.pop_front();
                        }
                        (self.moved_at, self.sent_point) = (Some(now), Some(at));
                    }
                }
                ScreenOp::Release { at, left } => {
                    let held = if left { self.held.left } else { self.held.right };
                    let pending = self.pending_move.take();
                    // 離す直前の点は必ず送る（間引きで落とさない）
                    if let (true, Some(at)) = (held, at.or(pending)) {
                        self.send_move(at, st, now, out);
                    }
                    // 覚えに関係なく必ず離す（遅れた断り・`released` で覚えが消えていても、押したままにしない）
                    if st.send(&proto::cmd_up(left), out) {
                        if left {
                            (self.held.left, self.owed.left) = (false, false);
                        } else {
                            (self.held.right, self.owed.right) = (false, false);
                        }
                    }
                }
                ScreenOp::Wheel { at, v, h, ctrl, shift } => {
                    self.set_mods(ctrl && !raw, shift && !raw, st, out);
                    self.send_move(at, st, now, out);
                    if v != 0 {
                        st.send(&proto::cmd_wheel(v), out);
                    }
                    if h != 0 {
                        st.send(&proto::cmd_hwheel(h), out);
                    }
                }
                ScreenOp::Mods { ctrl, shift } => {
                    // 離れた物だけ離す（押すのはマウスを使う時）
                    self.set_mods(ctrl && self.held.ctrl, shift && self.held.shift, st, out);
                }
                ScreenOp::Key { ctrl, alt, shift, win, name } => {
                    st.send(&proto::cmd_pkey(ctrl, alt, shift, win, name), out);
                }
                ScreenOp::Text(s) => {
                    // Ctrl を押したままだと字がキーの組になる・Shift の残りも字で離れる
                    self.set_mods(false, false, st, out);
                    for part in chunks(&s) {
                        self.texted |= st.send(&proto::cmd_text(&part), out) && raw;
                    }
                }
                ScreenOp::Paste(s) => {
                    self.set_mods(false, false, st, out);
                    let long = s.contains('\n') || s.encode_utf16().count() > PASTE_OVER;
                    self.texted |= st.send(&if long { proto::cmd_paste(&s) } else { proto::cmd_text(&s) }, out) && raw;
                }
                ScreenOp::Direct { .. } => {}
            }
        }
        self.move_wake(now)
    }

    /// `rawkeys 1|0` を言い分ける。言い始める時は、前の道で押していた修飾を離す。
    fn switch_raw(&mut self, on: bool, st: &PcState, out: &mut Vec<Effect>) {
        if on && !self.raw_said {
            self.set_mods(false, false, st, out);
            if st.send(&proto::cmd_rawkeys(true), out) {
                (self.raw_said, self.ime) = (true, None);
            }
        } else if !on && self.raw_said {
            st.send(&proto::cmd_rawkeys(false), out);
            (self.raw_said, self.ime, self.raw_off) = (false, None, true);
        }
    }

    /// 矢印の行を 1 本（押しているボタンがあれば引く）。同じ点は送り直さない。
    fn send_move(&mut self, at: ScreenPoint, st: &PcState, now: Instant, out: &mut Vec<Effect>) {
        self.pending_move = None;
        if self.sent_point == Some(at) {
            return;
        }
        let act = if self.held.left || self.held.right { Tap::Drag } else { Tap::Move };
        if st.send(&proto::cmd_tap(at.frame, at.x, at.y, act), out) {
            (self.moved_at, self.sent_point) = (Some(now), Some(at));
        }
    }

    /// Ctrl・Shift を相手でこの形にする（違う分だけ行を出す）。
    fn set_mods(&mut self, ctrl: bool, shift: bool, st: &PcState, out: &mut Vec<Effect>) {
        let change = |want: bool, held: bool, owed: bool| if want { !held } else { held || owed };
        if change(ctrl, self.held.ctrl, self.owed.ctrl) && st.send(&proto::cmd_mod(true, ctrl), out) {
            (self.held.ctrl, self.owed.ctrl) = (ctrl, ctrl);
        }
        if change(shift, self.held.shift, self.owed.shift) && st.send(&proto::cmd_mod(false, shift), out) {
            (self.held.shift, self.owed.shift) = (shift, shift);
        }
    }

    /// 間引いて残した点を出すまでの時間。
    fn move_wake(&self, now: Instant) -> Option<Duration> {
        self.pending_move.and(self.moved_at).map(|t| MOVE_EVERY.saturating_sub(now.saturating_duration_since(t)).max(Duration::from_millis(1)))
    }

    /// 見回り 1 回。`watch`＝この回に欄がこの PC を描いた（映せる時だけ渡す）。命令は `out` へ足す。返り値＝次に起こしてほしい時間。
    pub(super) fn step(&mut self, watch: Option<&ScreenWatch>, st: &PcState, now: Instant, out: &mut Vec<Effect>) -> Option<Duration> {
        let Some(watch) = watch else {
            for cmd in self.stop() {
                st.send(&cmd, out);
            }
            return None;
        };
        // 操作していない回・相手の画面が撮れない回: 押している物を離す（間引いて残した点も捨てる）
        if !watch.operate || self.blocked {
            self.release(st, out);
        }
        // 新しいサーバーには、映す前に 1 回だけ `pckeys 1`（画像の前に範囲が来る・範囲を頼める・操作の行は送らない）
        if st.caps.as_ref().is_some_and(|c| c.can_pckeys()) && !self.keys_said {
            self.keys_said = st.send(&proto::cmd_pckeys(true), out);
        }
        let mode = if !self.keys_said {
            REPAINT_NONE
        } else if watch.arrow {
            REPAINT_EVERY
        } else if watch.operate {
            REPAINT_SHAPE
        } else {
            REPAINT_NONE
        };
        self.repaint.store(mode, Ordering::Relaxed);
        let wants_video = self.keys_said && !self.slot.video_failed() && st.caps.as_ref().is_some_and(|c| c.can_pcvideo());
        // 戻せるかは裏のスレッドで確かめる（画面のスレッドは待たない）。分かるまでは静止画で頼み、分かり次第すぐ言い直す
        let can = wants_video.then(video::ready).flatten();
        let probing = wants_video && can.is_none();
        let shape = (asked_width(watch.width), watch.roi.filter(|_| self.keys_said), can == Some(true));
        // 画面を替える時は、いったんやめてから 0 で言い直す。サーバーは同じ範囲・同じ画像なら送り直さないので、
        // 番号だけ言い直すと（主の画面を番号で言う時など）捨てた画像が戻らない。
        if self.on.as_ref().is_some_and(|v| v.mon != watch.mon) {
            for cmd in self.stop() {
                st.send(&cmd, out);
            }
        }
        // 間引いた点は、間が空いたら出す
        if watch.operate && self.moved_at.is_none_or(|t| now.saturating_duration_since(t) >= MOVE_EVERY) {
            if let Some(at) = self.pending_move {
                self.send_move(at, st, now, out);
            }
        }
        let wait = match &mut self.on {
            None => {
                self.out.clear();
                self.slot.set_on(true); // 先に受ける口を開けてから言う
                if !st.send(&line(0, watch.mon, shape, false), out) {
                    self.slot.set_on(false);
                    return Some(SAY_EVERY);
                }
                self.on = Some(Viewing { mon: watch.mon, shape, pending: None, shaped: now, ack: 0, said: now, since: now, key_asked: None });
                Some(SAY_EVERY)
            }
            Some(v) => {
                let mut say = false;
                if shape.2 != v.shape.2 {
                    // 動画と静止画の替わりはすぐ言う
                    (v.shape, v.pending, v.shaped, say) = (shape, None, now, true);
                } else if shape.0.abs_diff(v.shape.0) <= WIDTH_SLACK && shape.1 == v.shape.1 {
                    v.pending = None;
                } else if shape.1 != v.shape.1 && !(shape.2 && reopens(v.shape, shape)) {
                    // 範囲が替わる（動画は位置だけ）: 止まるのは待たず、`ROI_EVERY` に 1 回まで
                    if now.saturating_duration_since(v.shaped) >= ROI_EVERY {
                        (v.shape, v.pending, v.shaped, say) = (shape, None, now, true);
                    } else {
                        v.pending = Some((shape, v.shaped));
                    }
                } else {
                    // 幅（動画は大きさ）が替わる: 落ち着いてから。動画の大きさはサーバーの作り手の開き直しになるので、拡大や縮小を
                    // 続けている間は言わない（その間は今ある画像を引き伸ばして見せる）。位置だけの動きでは待ち直さない
                    match v.pending {
                        Some((s, at)) if if shape.2 { !reopens(s, shape) } else { s == shape } => {
                            if now.saturating_duration_since(at) >= WIDTH_SETTLE {
                                (v.shape, v.pending, v.shaped, say) = (shape, None, now, true);
                            } else {
                                v.pending = Some((shape, at));
                            }
                        }
                        _ => v.pending = Some((shape, now)),
                    }
                }
                // 「受けた」は描いた番号（出せなかった番号も＝言わないとサーバーが次を作らない）
                if let Some(seen) = [watch.shown, self.out.rejected()].into_iter().flatten().max() {
                    if seen > v.ack {
                        (v.ack, say) = (seen, true);
                    }
                }
                // 戻しが鍵の画像を待っていれば頼む（`KEY_AGAIN` に 1 回まで）
                let key = v.shape.2 && self.slot.key_wanted() && v.key_asked.is_none_or(|t| now.saturating_duration_since(t) >= KEY_AGAIN);
                if say || key || now.saturating_duration_since(v.said) >= SAY_EVERY {
                    if st.send(&line(v.ack, v.mon, v.shape, key), out) {
                        v.said = now;
                        if key {
                            v.key_asked = Some(now);
                        }
                    }
                }
                let mut next = SAY_EVERY.saturating_sub(now.saturating_duration_since(v.said));
                if let Some((s, at)) = v.pending {
                    let wait = if s.1 != v.shape.1 && !(v.shape.2 && reopens(v.shape, s)) { ROI_EVERY } else { WIDTH_SETTLE };
                    next = next.min(wait.saturating_sub(now.saturating_duration_since(at)));
                }
                Some(self.move_wake(now).map_or(next, |m| next.min(m)))
            }
        };
        wait.map(|w| if probing { w.min(PROBE_AGAIN) } else { w })
    }

    /// 画面へ渡す形。
    pub(super) fn share(&self, state: ScreenState, st: &PcState, now: Instant) -> ScreenShare {
        let late = self.on.as_ref().is_some_and(|v| now.saturating_duration_since(v.since) >= LATE_AFTER) && self.out.latest().is_none();
        let keys = st.caps.as_ref().is_some_and(|c| c.can_pckeys());
        let raw = st.caps.as_ref().is_some_and(|c| c.can_rawkeys());
        let video = st.caps.as_ref().is_some_and(|c| c.can_pcvideo()).then(|| !self.slot.video_failed() && video::known() != Some(false));
        // 動画も直接入力も言わない＝古い版のサーバー（どちらかを言えば新しい）
        let outdated = keys && !raw && video.is_none();
        ScreenShare { state, monitors: st.mons.clone(), late, picture: self.out.clone(), roi: keys, keys, blocked: self.blocked, cursor: self.cursor, note: self.note.clone(), raw, ime: self.ime.filter(|_| self.raw_said), video, tailscale: false, outdated }
    }
}

/// 直接入力の相手を、行を送る順に合わせて切り替える（`pump` の 1 回分）。
#[derive(Default)]
pub(super) struct Direct {
    want: Option<(usize, Want)>,
    off: bool,
    texted: bool,
}

impl Direct {
    /// PC `i` の `operate` の後。
    pub(super) fn pick(&mut self, i: usize, pc: &str, screen: &mut ScreenSt) {
        if let Some((hwnd, send_win)) = screen.direct.take() {
            self.want = Some((i, Want { pc: pc.to_owned(), hwnd, send_win }));
        }
        self.off |= std::mem::take(&mut screen.raw_off) | std::mem::take(&mut screen.released);
        self.texted |= std::mem::take(&mut screen.texted);
    }

    /// 行（`Effect::Send`）を実行する前: やめる時は押している物を先に離す。続ける時は、マウスより前のキーを先に流す。
    pub(super) fn before(&self, raw: Option<&RawKeys>) {
        let Some(raw) = raw else { return };
        let same = !self.off && self.want.as_ref().is_some_and(|(_, w)| raw.current_pc().as_deref() == Some(w.pc.as_str()));
        if same {
            raw.flush_before_mouse();
        } else {
            raw.disarm();
        }
    }

    /// 行を実行した後（`rawkeys 1` と mouse の行が出た後）: マウスの後のキーを流し、相手を決める。
    pub(super) fn after(self, raw: Option<&RawKeys>, sink: impl Fn(usize) -> Option<LineSender>) {
        let Some(raw) = raw else { return };
        if self.texted {
            raw.text_sent();
        }
        raw.mouse_done();
        if let Some((i, want)) = self.want {
            raw.apply(sink(i).map(|s| (want, Box::new(s) as Box<dyn KeySink>)));
        }
    }
}

/// この PC の画面を映せるか。`own`＝動かしている台自身。
pub(super) fn state_of(st: &PcState, own: bool) -> ScreenState {
    if own {
        ScreenState::Own
    } else if st.is_up() {
        if st.caps.as_ref().is_some_and(|c| c.can_screen()) { ScreenState::Ready } else { ScreenState::Old }
    } else if st.ever_up {
        ScreenState::Cut
    } else {
        ScreenState::Offline
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jpeg(w: u32, h: u32) -> Vec<u8> {
        let img = image::RgbImage::from_fn(w, h, |x, y| image::Rgb([(x % 251) as u8, (y % 241) as u8, 100]));
        let mut out = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 70).encode_image(&img).unwrap();
        out
    }

    /// JPEG の SOF0（`FF C0`）の高さ・幅を書き換える（中身はそのまま＝頭だけが大きいと言う画像）。
    fn claim_size(mut j: Vec<u8>, w: u16, h: u16) -> Vec<u8> {
        let at = j.windows(2).position(|b| b == [0xff, 0xc0]).expect("SOF0");
        j[at + 5..at + 7].copy_from_slice(&h.to_be_bytes());
        j[at + 7..at + 9].copy_from_slice(&w.to_be_bytes());
        j
    }

    #[test]
    fn a_picture_is_decoded_and_a_broken_or_too_big_one_is_refused_from_its_header() {
        let ok = decode(&jpeg(64, 36)).expect("ふつうの絵");
        assert_eq!(ok.resolution(), [64, 36]);
        assert!(decode(&jpeg(2560, 8)).is_some(), "上限ちょうど");
        assert!(decode(&jpeg(2561, 8)).is_none(), "上限より大きい");
        assert!(decode(&jpeg(8, 2561)).is_none());
        for (w, h) in [(65000, 65000), (65535, 8), (0, 8)] {
            assert!(decode(&claim_size(jpeg(16, 16), w, h)).is_none(), "頭が {w}x{h} と言う絵は戻す前に断る");
        }
        for broken in [&b""[..], b"not a jpeg", &jpeg(64, 36)[..30]] {
            assert!(decode(broken).is_none(), "{} バイト", broken.len());
        }
    }

    /// 組みは panic=abort＝戻しで落ちるとアプリごと落ちる。途中で切った物・1 バイト化けた物（種は固定）を通して、落ちない事を確かめる。
    #[test]
    fn cut_and_corrupted_pictures_never_panic_the_decoder() {
        let gray = {
            let img = image::GrayImage::from_fn(40, 24, |x, y| image::Luma([((x * 5 + y * 9) % 256) as u8]));
            let mut out = Vec::new();
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 60).encode_image(&img).unwrap();
            out
        };
        let samples = [("color 64x36", jpeg(64, 36)), ("color 17x9", jpeg(17, 9)), ("gray 40x24", gray)];
        let mut seed = 0x2026_1226_u64;
        let mut rand = move |n: usize| {
            // xorshift64
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n as u64) as usize
        };
        let mut fallen = Vec::new();
        let mut tried = 0;
        let mut try_one = |name: &str, how: String, data: &[u8]| {
            tried += 1;
            if std::panic::catch_unwind(|| decode(data).map(|i| i.resolution())).is_err() {
                fallen.push(format!("{name} {how}"));
            }
        };
        for (name, ok) in &samples {
            assert!(decode(ok).is_some(), "{name}: 見本が読めない");
            for len in 0..ok.len() {
                try_one(name, format!("{len} バイトで切る"), &ok[..len]);
            }
            for _ in 0..1500 {
                let (at, value) = (rand(ok.len()), rand(256) as u8);
                let mut bad = ok.clone();
                bad[at] = value;
                try_one(name, format!("{at} 番目を {value:#04x}"), &bad);
            }
        }
        assert!(tried > 5000, "{tried}");
        assert!(fallen.is_empty(), "{} 件で落ちた: {:?}", fallen.len(), &fallen[..fallen.len().min(10)]);
    }

    #[test]
    fn the_asked_width_is_the_exact_pixel_count_within_320_and_2560() {
        for (px, want) in [(0, 320), (400, 400), (449, 449), (1137, 1137), (2559, 2559), (2561, 2560), (u32::MAX, 2560)] {
            assert_eq!(asked_width(px), want, "{px}");
        }
    }

    fn pc_with(words: &str, now: Instant) -> PcState {
        let (mut pc, _) = super::super::pc::tests::up(now);
        let caps = proto::Caps(words.split(' ').map(str::to_owned).collect());
        let _ = super::super::pc::tests::msg(&mut pc, proto::Msg::Caps(caps), now);
        pc
    }

    fn sent(fx: &[Effect]) -> Vec<&str> {
        fx.iter().filter_map(|e| if let Effect::Send(s) = e { Some(s.as_str()) } else { None }).collect()
    }

    fn step(s: &mut ScreenSt, pc: &PcState, width: u32, roi: Option<[u16; 4]>, at: Instant) -> Vec<String> {
        let mut fx = Vec::new();
        s.step(Some(&ScreenWatch { width, roi, ..Default::default() }), pc, at, &mut fx);
        sent(&fx).into_iter().map(str::to_owned).collect()
    }

    /// 戻し手の無い台では、動画を頼む試験は飛ばす。
    macro_rules! needs_decoder {
        () => {
            if !video::available() {
                eprintln!("この台には H.264 の戻しが無いので飛ばす");
                return;
            }
        };
    }

    #[test]
    fn a_video_size_is_said_only_after_it_settles_and_a_move_keeps_its_pace() {
        needs_decoder!();
        let now = Instant::now();
        let pc = pc_with("conv screen pckeys pcvideo", now);
        let mut s = ScreenSt::new(Decoder::start(Arc::new(|| {})));
        let at = |ms: u64| now + Duration::from_millis(ms);
        assert_eq!(step(&mut s, &pc, 800, None, at(0)), ["pckeys 1", "view 0 full 80 800 v"]);
        // 拡大を 3 秒続ける（50ms ごとに大きさが替わる）: 新しい大きさは言わない（1 秒ごとの言い直しは今の形のまま）
        let mut said = Vec::new();
        for k in 1..=60u64 {
            let len = 8000 - 100 * k as u16;
            said.extend(step(&mut s, &pc, 800 + 16 * (k as u32 % 7 + 2), Some([0, 0, len, len]), at(k * 50)));
        }
        assert!(said.iter().all(|l| l.ends_with(" 80 800 v")), "{said:?}");
        // 止まる: 400ms 落ち着いてから。その間の位置の動きで待ち直さない
        let size = |x: u16| Some([x, 0, 2000, 2000]);
        assert!(step(&mut s, &pc, 960, size(100), at(3100)).is_empty());
        assert!(step(&mut s, &pc, 960, size(200), at(3300)).is_empty());
        assert_eq!(step(&mut s, &pc, 960, size(300), at(3500)), ["view 0 full 80 960 v r 300,0,2000,2000"]);
        // 位置だけの替わりは 200ms ごと（大きさ 400ms を待たない）
        assert!(step(&mut s, &pc, 960, size(400), at(3600)).is_empty());
        assert_eq!(step(&mut s, &pc, 960, size(500), at(3700)), ["view 0 full 80 960 v r 500,0,2000,2000"]);
        // 範囲の無い形へ戻る（全体）のも大きさの替わり
        assert!(step(&mut s, &pc, 800, None, at(3900)).is_empty());
        assert_eq!(step(&mut s, &pc, 800, None, at(4300)), ["view 0 full 80 800 v"]);
    }

    /// 直接入力の最中に動画が静止画へ落ちる: 替わるのは `view` の行だけ。操作は続き、後でやめる時は押している物を全部離す。
    #[test]
    fn falling_back_to_still_pictures_while_typing_directly_leaves_nothing_behind() {
        needs_decoder!();
        let now = Instant::now();
        let at = |ms: u64| now + Duration::from_millis(ms);
        let pc = pc_with("conv screen mons pckeys pcvideo rawkeys", now);
        let mut s = ScreenSt::new(Decoder::start(Arc::new(|| {})));
        assert_eq!(step_of(&mut s, &pc, Some(&watch(true)), now), ["pckeys 1", "view 0 full 80 800 v"]);
        let direct = || ScreenOp::Direct { hwnd: 5, send_win: true };
        let press = ScreenOp::Press { at: ScreenPoint { frame: 1, x: 10, y: 5 }, left: true, ctrl: false, shift: false };
        assert_eq!(operate(&mut s, &pc, vec![direct(), press], &watch(true), now), ["rawkeys 1", "tap 1 10 5 L"]);
        assert_eq!(s.direct.take(), Some((5, true)));
        s.slot.set_video_failed();
        assert_eq!(step_of(&mut s, &pc, Some(&watch(true)), at(30)), ["view 0 full 80 800"], "離す行も rawkeys 0 も出ない");
        assert!(operate(&mut s, &pc, vec![direct()], &watch(true), at(30)).is_empty(), "言い直さない");
        assert_eq!((s.direct.take(), s.raw_off, s.released), (Some((5, true)), false, false), "フックの相手はそのまま");
        assert_eq!(s.stop(), ["up l", "rawkeys 0", "view 0 off 0 0"]);
        assert!(s.raw_off, "フックを先に離す");
    }

    /// 鍵の画像を待つ間にサーバーが静止画を返してきた: 頼みを下ろす（下ろさないと 1 秒ごとに同じ静止画が来る）。
    /// 動画が戻って来れば（鍵の画像でない物）また頼む。
    #[test]
    fn a_still_picture_lowers_the_key_request_and_video_can_still_come_back() {
        let slot = FrameSlot::new(None);
        slot.set_on(true);
        let out = PictureSlot::default();
        let mut player = Player::default();
        let mut feed = |put: &dyn Fn(&FrameSlot)| {
            put(&slot);
            show(slot.drain(), &mut player, &slot, &out, out.generation());
            slot.key_wanted()
        };
        assert!(feed(&|s| s.put_video(video(1, false, vec![1]))), "鍵の絵でない物から始まった");
        assert!(!feed(&|s| s.put(pc_core::proto::ScreenFrame::from_jpeg(2, 8, 8, &jpeg(8, 8)))), "静止画が来たら下ろす");
        assert_eq!(out.latest().map(|p| (p.frame_id, p.video)), Some((2, false)));
        assert!(feed(&|s| s.put_video(video(3, false, vec![1]))), "動画が来ればまた頼む");
    }

    /// 戻し手が 1 枚遅れて出す台: 出るのは前の画像でも、今の番号は「受けた」に数える（言わないと次が来ない）。
    #[test]
    fn a_late_decoder_counts_the_newest_number_as_received() {
        struct Late(Option<i64>);
        impl video::Decode for Late {
            fn is_hardware(&self) -> bool {
                true
            }
            fn decode(&mut self, _: &[u8], pts: i64, want: bool, out: &mut dyn FnMut(video::mf::Nv12<'_>)) -> Result<usize, String> {
                let Some(old) = self.0.replace(pts) else { return Ok(0) };
                if want {
                    let (y, uv) = (vec![128u8; 320 * 240], vec![128u8; 320 * 120]);
                    out(video::mf::Nv12 { y: &y, uv: &uv, stride: 320, width: 320, height: 240, pts: old });
                }
                Ok(1)
            }
        }
        let slot = FrameSlot::new(None);
        slot.set_on(true);
        let out = PictureSlot::default();
        let mut player = Player::with_decoder(|_, _, _| Ok(Box::new(Late(None)) as Box<dyn video::Decode>));
        let mut feed = |id: u64, key: bool| {
            slot.put_video(video(id, key, vec![1]));
            show(slot.drain(), &mut player, &slot, &out, out.generation());
            (out.latest().map(|p| (p.frame_id, p.age.map(|a| a.1))), out.rejected())
        };
        assert_eq!(feed(1, true), (None, Some(1)));
        assert_eq!(feed(2, false), (Some((1, Some(7))), Some(2)));
        assert_eq!(feed(3, false), (Some((2, Some(7))), Some(3)));
    }

    #[test]
    fn video_is_asked_only_of_a_pcvideo_server_and_falls_back_to_still_pictures() {
        needs_decoder!();
        let now = Instant::now();
        let dec = Decoder::start(Arc::new(|| {}));
        let at = |ms| now + Duration::from_millis(ms);
        for words in ["conv screen pckeys", "conv screen pcvideo"] {
            let pc = pc_with(words, now);
            let mut s = ScreenSt::new(dec.clone());
            let said = step(&mut s, &pc, 800, None, now);
            assert!(said.iter().all(|l| !l.ends_with(" v")), "{words}: {said:?}");
            assert_eq!(s.share(ScreenState::Ready, &pc, now).video, None);
        }
        let pc = pc_with("conv screen pckeys pcvideo", now);
        let mut s = ScreenSt::new(dec);
        assert_eq!(step(&mut s, &pc, 800, Some([0, 0, 5000, 5000]), now), ["pckeys 1", "view 0 full 80 800 v r 0,0,5000,5000"]);
        assert_eq!(s.share(ScreenState::Ready, &pc, now).video, Some(true));
        // 鍵の画像を待っている間は vk・1 秒に 1 回まで
        s.slot.set_key_wanted(true);
        assert_eq!(step(&mut s, &pc, 800, Some([0, 0, 5000, 5000]), at(100)), ["view 0 full 80 800 vk r 0,0,5000,5000"]);
        assert!(step(&mut s, &pc, 800, Some([0, 0, 5000, 5000]), at(600)).is_empty());
        assert_eq!(step(&mut s, &pc, 800, Some([0, 0, 5000, 5000]), at(1150)), ["view 0 full 80 800 vk r 0,0,5000,5000"]);
        s.slot.set_key_wanted(false);
        assert_eq!(step(&mut s, &pc, 800, Some([0, 0, 5000, 5000]), at(2200)), ["view 0 full 80 800 v r 0,0,5000,5000"]);
        // 戻せなくなった: すぐ静止画を頼み、欄に言う。同じ接続ではそのまま・つなぎ直せばまた動画を試す
        s.slot.set_video_failed();
        assert_eq!(step(&mut s, &pc, 800, Some([0, 0, 5000, 5000]), at(2300)), ["view 0 full 80 800 r 0,0,5000,5000"]);
        assert_eq!(s.share(ScreenState::Ready, &pc, now).video, Some(false));
        s.stop();
        assert_eq!(step(&mut s, &pc, 800, None, at(2400)), ["view 0 full 80 800"]);
        s.lost();
        let _ = s.new_link();
        assert_eq!(step(&mut s, &pc, 800, None, at(2500)), ["pckeys 1", "view 0 full 80 800 v"]);
    }

    /// サーバーの撮り手が作った 320×240 の 8 こま（最初が鍵の画像）。
    fn unit_frames() -> Vec<Vec<u8>> {
        let data: &[u8] = include_bytes!("../video/testdata/colors-320x240.h264");
        let mut cuts = vec![0];
        let mut seen = false;
        for i in 0..data.len().saturating_sub(4) {
            if data[i..i + 3] == [0, 0, 1] {
                let kind = data[i + 3] & 0x1f;
                let at = i - usize::from(i > 0 && data[i - 1] == 0);
                let first = matches!(kind, 1 | 5) && data[i + 4] & 0x80 != 0;
                if seen && (first || (6..=9).contains(&kind)) {
                    cuts.push(at);
                    seen = false;
                }
                seen |= matches!(kind, 1 | 5);
            }
        }
        cuts.push(data.len());
        cuts.windows(2).map(|w| data[w[0]..w[1]].to_vec()).collect()
    }

    fn video(id: u64, key: bool, data: Vec<u8>) -> pc_core::proto::VideoFrame {
        pc_core::proto::VideoFrame { id, w: 320, h: 240, key, data, area: None, age_ms: Some(7), since: Instant::now() }
    }

    #[test]
    fn a_batch_shows_only_its_newest_picture_and_counts_the_skipped_ones() {
        needs_decoder!();
        let frames = unit_frames();
        assert_eq!(frames.len(), 8);
        let slot = FrameSlot::new(None);
        slot.set_on(true);
        let out = PictureSlot::default();
        let mut player = Player::default();
        let mut feed = |packets: &[(u64, bool, usize)], still: Option<u64>| {
            for &(id, key, n) in packets {
                slot.put_video(video(id, key, frames[n].clone()));
            }
            if let Some(id) = still {
                slot.put(pc_core::proto::ScreenFrame::from_jpeg(id, 8, 8, &jpeg(8, 8)));
            }
            show(slot.drain(), &mut player, &slot, &out, out.generation());
            out.latest().map(|p| (p.frame_id, p.video, p.image.resolution(), p.age.map(|a| a.1)))
        };
        // 鍵の画像より前の続きの画像は出さず、受けた番号にだけ数えて鍵の画像を頼む
        assert_eq!(feed(&[(1, false, 3)], None), None);
        assert_eq!((out.rejected(), out.is_bad(), slot.key_wanted()), (Some(1), false, true));
        assert_eq!(feed(&[(2, true, 0), (3, false, 1), (4, false, 2)], None), Some((4, true, [320, 240], Some(7))), "出すのは一番新しい 1 枚");
        assert!(!slot.key_wanted());
        // 静止画が後ろなら静止画・前の動画の画像は続きのために戻すだけ → 次の動画の画像もそのまま戻る
        assert_eq!(feed(&[(5, false, 3)], Some(6)), Some((6, false, [8, 8], None)));
        assert_eq!(feed(&[(7, false, 4)], None), Some((7, true, [320, 240], Some(7))));
        // 抜けた: 次の鍵の画像まで出さない
        slot.put_video(video(8, false, frames[5].clone()));
        let mut batch = slot.drain();
        batch.lost = true;
        show(batch, &mut player, &slot, &out, out.generation());
        assert_eq!((out.latest().map(|p| p.frame_id), slot.key_wanted()), (Some(7), true));
        // 鍵の画像で戻った後、映すのをやめて始め直した: やめた間の画像が抜けている＝次の鍵の画像まで出さない
        slot.put_video(video(9, true, frames[0].clone()));
        show(slot.drain(), &mut player, &slot, &out, out.generation());
        assert_eq!(out.latest().map(|p| p.frame_id), Some(9));
        slot.set_on(false);
        slot.set_on(true);
        slot.put_video(video(10, false, frames[1].clone()));
        show(slot.drain(), &mut player, &slot, &out, out.generation());
        assert_eq!((out.latest().map(|p| p.frame_id), slot.key_wanted()), (Some(9), true));
    }

    #[test]
    fn a_stream_that_cannot_be_decoded_ends_in_still_pictures() {
        needs_decoder!();
        let slot = FrameSlot::new(None);
        slot.set_on(true);
        let out = PictureSlot::default();
        let mut player = Player::default();
        for id in 1..=6 {
            // 頭の行の大きさと中身が違う（壊れた流れ）
            let mut v = video(id, true, unit_frames()[0].clone());
            (v.w, v.h) = (2560, 2560);
            slot.put_video(v);
            show(slot.drain(), &mut player, &slot, &out, out.generation());
        }
        assert!(slot.video_failed());
        assert_eq!((out.latest().map(|p| p.frame_id), out.rejected(), out.is_bad()), (None, Some(6), false), "受けた番号には数える");
    }

    #[test]
    fn pckeys_is_said_once_per_link_before_the_first_view_and_only_to_a_server_that_says_it() {
        let now = Instant::now();
        let dec = Decoder::start(Arc::new(|| {}));
        let old = pc_with("conv screen", now);
        let mut s = ScreenSt::new(dec.clone());
        assert_eq!(step(&mut s, &old, 800, Some([0, 0, 10, 10]), now), ["view 0 full 80 800"], "古い受け口には pckeys も範囲も言わない");
        let new = pc_with("conv screen pckeys", now);
        let mut s = ScreenSt::new(dec);
        assert_eq!(step(&mut s, &new, 800, None, now), ["pckeys 1", "view 0 full 80 800"]);
        // やめてまた始めても、同じ接続では言い直さない
        assert_eq!(s.stop(), ["view 0 off 0 0".to_owned()]);
        assert_eq!(step(&mut s, &new, 800, None, now), ["view 0 full 80 800"]);
        // 切れた後の接続では言い直す
        s.lost();
        assert_eq!(step(&mut s, &new, 800, None, now), ["pckeys 1", "view 0 full 80 800"]);
        let _ = s.new_link();
        assert_eq!(step(&mut s, &new, 800, None, now), ["pckeys 1", "view 0 full 80 800"]);
    }

    #[test]
    fn a_moving_range_is_said_at_most_five_times_a_second_and_only_to_a_pckeys_server() {
        let now = Instant::now();
        let dec = Decoder::start(Arc::new(|| {}));
        let at = |ms| now + Duration::from_millis(ms);
        let range = |x| Some([x, 3000, 4000, 4000]);
        // 古いサーバー: 範囲は言わず、拡大の分の大きな画像を頼む
        let old = pc_with("conv screen", now);
        let mut s = ScreenSt::new(dec.clone());
        assert_eq!(step(&mut s, &old, 2560, range(2000), now), ["view 0 full 80 2560"]);
        assert!(!s.share(ScreenState::Ready, &old, now).roi);
        let pc = pc_with("conv screen pckeys", now);
        let mut s = ScreenSt::new(dec);
        assert!(s.share(ScreenState::Ready, &pc, now).roi);
        assert_eq!(step(&mut s, &pc, 900, range(2000), at(0)), ["pckeys 1", "view 0 full 80 900 r 2000,3000,4000,4000"]);
        // 動かしている間は 200ms に 1 回まで
        let mut said = Vec::new();
        for k in 1..=10u64 {
            said.extend(step(&mut s, &pc, 900, range(2000 + 100 * k as u16), at(k * 50)));
        }
        assert_eq!(said, ["view 0 full 80 900 r 2400,3000,4000,4000", "view 0 full 80 900 r 2800,3000,4000,4000"]);
        // 止まったら最後の範囲が届く
        assert_eq!(step(&mut s, &pc, 900, range(3000), at(700)), ["view 0 full 80 900 r 3000,3000,4000,4000"]);
        // 全体へ戻る
        assert_eq!(step(&mut s, &pc, 900, None, at(950)), ["view 0 full 80 900"]);
        // 幅だけが替わる時は、落ち着いてから
        assert!(step(&mut s, &pc, 1200, None, at(1000)).is_empty());
        assert_eq!(step(&mut s, &pc, 1200, None, at(1450)), ["view 0 full 80 1200"]);
    }

    /// 画像が次々に来て「受けた」を言い続ける間も、拡大の範囲は言い直される（言った時刻から数えると、間が空かず届かない）。
    #[test]
    fn a_new_range_gets_through_while_pictures_keep_arriving() {
        let now = Instant::now();
        let dec = Decoder::start(Arc::new(|| {}));
        let pc = pc_with("conv screen pckeys", now);
        let mut s = ScreenSt::new(dec);
        let mut said = Vec::new();
        for k in 0..20u64 {
            // 50ms ごとに次の画像。200ms で拡大する
            let roi = (k >= 4).then_some([2000, 3000, 4000, 4000]);
            let mut fx = Vec::new();
            s.step(Some(&ScreenWatch { width: if k >= 4 { 1400 } else { 900 }, roi, shown: Some(k), ..Default::default() }), &pc, now + Duration::from_millis(k * 50), &mut fx);
            said.extend(sent(&fx).into_iter().map(str::to_owned));
        }
        assert!(said.iter().any(|l| l.ends_with(" 80 1400 r 2000,3000,4000,4000")), "{said:?}");
        assert!(said.last().is_some_and(|l| l.starts_with("view 19 ")), "{said:?}");
    }

    // ------------------------------------------------------------ 操作の関所と後始末

    /// 押している物を全部持った形（左・右のボタンと Ctrl・Shift）にした `pckeys` のサーバーの欄。返り値の `now` は押した時刻。
    fn holding() -> (ScreenSt, PcState, Instant) {
        let (mut s, pc, now) = operating();
        let at = |frame, x| ScreenPoint { frame, x, y: 5 };
        let ops = vec![ScreenOp::Press { at: at(1, 10), left: true, ctrl: true, shift: true }, ScreenOp::Press { at: at(1, 11), left: false, ctrl: true, shift: true }];
        let got = operate(&mut s, &pc, ops, &watch(true), now);
        assert_eq!(got, ["mod ctrl 1", "mod shift 1", "tap 1 10 5 L", "tap 1 11 5 R"]);
        (s, pc, now)
    }

    /// 映していて、操作できる欄。
    fn operating() -> (ScreenSt, PcState, Instant) {
        let now = Instant::now();
        let dec = Decoder::start(Arc::new(|| {}));
        let pc = pc_with("conv screen mons pckeys", now);
        let mut s = ScreenSt::new(dec);
        let mut fx = Vec::new();
        s.step(Some(&watch(true)), &pc, now, &mut fx);
        assert_eq!(sent(&fx), ["pckeys 1", "view 0 full 80 800"]);
        (s, pc, now)
    }

    fn watch(operate: bool) -> ScreenWatch {
        ScreenWatch { width: 800, operate, ..Default::default() }
    }

    fn operate(s: &mut ScreenSt, pc: &PcState, ops: Vec<ScreenOp>, watch: &ScreenWatch, at: Instant) -> Vec<String> {
        let mut fx = Vec::new();
        s.operate(ops, Some(watch), pc, at, &mut fx);
        sent(&fx).into_iter().map(str::to_owned).collect()
    }

    fn step_of(s: &mut ScreenSt, pc: &PcState, watch: Option<&ScreenWatch>, at: Instant) -> Vec<String> {
        let mut fx = Vec::new();
        s.step(watch, pc, at, &mut fx);
        sent(&fx).into_iter().map(str::to_owned).collect()
    }

    const ALL_UP: [&str; 4] = ["up l", "up r", "mod ctrl 0", "mod shift 0"];

    fn released_only(lines: &[String]) -> Vec<&str> {
        lines.iter().map(String::as_str).filter(|l| !l.starts_with("view ")).collect()
    }

    /// 直接入力: `rawkeys 1` は操作している間だけ。やめ方（見る・撮れない・画面の替え・欄が消える）のどれでも `rawkeys 0` を `view … off` より前に言い、
    /// `Direct` が「先に離す」と知る。サーバーの `released` も同じ。言わないサーバーへは何も言わない。
    #[test]
    fn rawkeys_is_said_only_while_controlling_and_every_way_of_stopping_says_to_let_go_first() {
        let now = Instant::now();
        let dec = Decoder::start(Arc::new(|| {}));
        let pc = pc_with("conv screen mons pckeys rawkeys", now);
        let mut s = ScreenSt::new(dec.clone());
        step_of(&mut s, &pc, Some(&watch(true)), now);
        let direct = || vec![ScreenOp::Direct { hwnd: 5, send_win: true }];
        assert_eq!(operate(&mut s, &pc, direct(), &watch(true), now), ["rawkeys 1"]);
        assert_eq!(s.direct.take(), Some((5, true)));
        assert!(operate(&mut s, &pc, direct(), &watch(true), now).is_empty(), "言い直さない");
        s.on_msg(&Msg::RemoteIme(Some(true)));
        assert_eq!(s.share(ScreenState::Ready, &pc, now).ime, Some(true));
        assert!(s.share(ScreenState::Ready, &pc, now).raw);
        // 直接入力の間のマウスは修飾を押さない
        let at = ScreenPoint { frame: 1, x: 1, y: 1 };
        let mut ops = direct();
        ops.push(ScreenOp::Press { at, left: true, ctrl: true, shift: true });
        ops.push(ScreenOp::Mods { ctrl: true, shift: true });
        assert_eq!(operate(&mut s, &pc, ops, &watch(true), now), ["tap 1 1 1 L"]);
        assert!(!s.texted);
        // 字を出した回は、覚えを合わせる印が立つ
        let mut ops = direct();
        ops.push(ScreenOp::Paste("a".into()));
        operate(&mut s, &pc, ops, &watch(true), now);
        assert!(std::mem::take(&mut s.texted));
        // 見る
        assert_eq!(operate(&mut s, &pc, vec![], &watch(false), now), ["rawkeys 0"]);
        assert!(std::mem::take(&mut s.raw_off));
        assert_eq!(s.share(ScreenState::Ready, &pc, now).ime, None);
        // 相手が撮れない
        assert_eq!(operate(&mut s, &pc, direct(), &watch(true), now), ["rawkeys 1"]);
        s.on_msg(&Msg::Capture(false));
        assert_eq!(operate(&mut s, &pc, direct(), &watch(true), now), ["rawkeys 0"]);
        assert!(std::mem::take(&mut s.raw_off) && s.direct.is_none());
        s.on_msg(&Msg::Capture(true));
        // 画面の替え
        operate(&mut s, &pc, direct(), &watch(true), now);
        let got = step_of(&mut s, &pc, Some(&ScreenWatch { mon: Some(2), ..watch(true) }), now + Duration::from_millis(30));
        let off = got.iter().position(|l| l == "view 0 off 0 0").expect("off");
        assert!(got.iter().position(|l| l == "rawkeys 0").is_some_and(|i| i < off), "{got:?}");
        assert!(std::mem::take(&mut s.raw_off));
        // 欄が消える（枠を閉じた・最小化・一時停止・ロック・切り替え）
        let watch2 = ScreenWatch { mon: Some(2), ..watch(true) };
        operate(&mut s, &pc, direct(), &watch2, now);
        let got = s.stop();
        assert_eq!(got[got.len() - 2..], ["rawkeys 0".to_owned(), "view 0 off 0 0".to_owned()]);
        assert!(std::mem::take(&mut s.raw_off));
        // サーバーの released
        step_of(&mut s, &pc, Some(&watch(true)), now);
        operate(&mut s, &pc, direct(), &watch(true), now);
        s.on_msg(&Msg::Released);
        assert!(std::mem::take(&mut s.released));
        // つなぎ直しは言い直す
        s.lost();
        step_of(&mut s, &pc, Some(&watch(true)), now);
        assert_eq!(operate(&mut s, &pc, direct(), &watch(true), now), ["rawkeys 1"]);
        // rawkeys を言わないサーバー
        let old = pc_with("conv screen pckeys", now);
        let mut s = ScreenSt::new(dec);
        step_of(&mut s, &old, Some(&watch(true)), now);
        assert!(operate(&mut s, &old, direct(), &watch(true), now).is_empty() && s.direct.is_none());
        assert!(!s.share(ScreenState::Ready, &old, now).raw);
    }

    /// 「見る」に替えた・フォーカスを外した・別のウィンドウやアプリへ行った（欄は描くが操作していない）。
    #[test]
    fn leaving_control_while_the_panel_is_still_drawn_releases_everything_once() {
        let (mut s, pc, now) = holding();
        let got = step_of(&mut s, &pc, Some(&watch(false)), now + Duration::from_millis(30));
        assert_eq!(released_only(&got), ALL_UP);
        assert!(released_only(&step_of(&mut s, &pc, Some(&watch(false)), now + Duration::from_millis(60))).is_empty(), "2 度は離さない");
    }

    /// 枠を閉じた・最小化・一時停止・ロック（欄を描かない＝映すのをやめる）。離す行は `view … off` より前。
    #[test]
    fn a_panel_that_is_not_drawn_releases_before_it_says_off() {
        let (mut s, pc, now) = holding();
        let got = step_of(&mut s, &pc, None, now + Duration::from_millis(30));
        assert_eq!(got, ["up l", "up r", "mod ctrl 0", "mod shift 0", "view 0 off 0 0"]);
    }

    /// 本体を隠した時は `stop` を直に呼ぶ: 離す行と `off` が返る。
    #[test]
    fn stopping_returns_the_release_lines_and_the_off_line() {
        let (mut s, _, _) = holding();
        assert_eq!(s.stop(), ["up l", "up r", "mod ctrl 0", "mod shift 0", "view 0 off 0 0"]);
        assert!(s.stop().is_empty());
    }

    /// 画面を替えた: 前の画面で押した物を離してから、新しい画面を頼む。
    #[test]
    fn changing_the_display_releases_what_was_held_on_the_old_one() {
        let (mut s, pc, now) = holding();
        let got = step_of(&mut s, &pc, Some(&ScreenWatch { mon: Some(2), ..watch(true) }), now + Duration::from_millis(30));
        assert_eq!(got, ["up l", "up r", "mod ctrl 0", "mod shift 0", "view 0 off 0 0", "view 0 full:2 80 800"]);
    }

    /// サーバーが `released` と言った: 覚えを消すだけ（離す行も押し直しも出さない）。
    #[test]
    fn a_released_from_the_server_forgets_everything_and_presses_nothing_again() {
        let (mut s, pc, now) = holding();
        s.on_msg(&Msg::Released);
        let later = now + Duration::from_millis(100);
        assert_eq!(released_only(&step_of(&mut s, &pc, Some(&watch(false)), later)), ALL_UP, "覚えが消えても、出した押しの離す行は出す");
        // 手元がまだ押している体で動かしても、引く行（d）にはならない
        let got = operate(&mut s, &pc, vec![ScreenOp::Move(ScreenPoint { frame: 2, x: 30, y: 5 }), ScreenOp::Release { at: None, left: true }], &watch(true), later);
        assert_eq!(got, ["tap 2 30 5 m", "up l"]);
    }

    /// 切れた・つなぎ直した: 覚えを消す（送らない・サーバーが離す）。
    #[test]
    fn a_lost_link_forgets_without_sending() {
        for again in [ScreenSt::lost as fn(&mut ScreenSt), |s| {
            let _ = s.new_link();
        }] {
            let (mut s, pc, now) = holding();
            again(&mut s);
            let got = step_of(&mut s, &pc, Some(&watch(true)), now + Duration::from_millis(100));
            assert_eq!(got, ["pckeys 1", "view 0 full 80 800"]);
            assert!(s.stop().iter().all(|l| l.starts_with("view ")));
        }
    }

    /// 関所: 「見る」の時・映していない時・画面の番号が違う時・`pckeys` を言っていない時は、何も出さない。
    #[test]
    fn nothing_but_releases_goes_out_unless_this_pc_is_being_controlled() {
        let ops = || {
            vec![
                ScreenOp::Move(ScreenPoint { frame: 1, x: 1, y: 1 }),
                ScreenOp::Press { at: ScreenPoint { frame: 1, x: 1, y: 1 }, left: true, ctrl: true, shift: false },
                ScreenOp::Wheel { at: ScreenPoint { frame: 1, x: 1, y: 1 }, v: 120, h: 120, ctrl: false, shift: false },
                ScreenOp::Key { ctrl: true, alt: false, shift: false, win: false, name: "c" },
                ScreenOp::Text("secret".into()),
                ScreenOp::Paste("secret".into()),
            ]
        };
        let (mut s, pc, now) = operating();
        assert!(operate(&mut s, &pc, ops(), &watch(false), now).is_empty(), "「見る」");
        assert!(operate(&mut s, &pc, ops(), &ScreenWatch { mon: Some(2), ..watch(true) }, now).is_empty(), "違う画面の番号");
        let mut fx = Vec::new();
        s.operate(ops(), None, &pc, now, &mut fx);
        assert!(fx.is_empty(), "欄がこの PC を描いていない");
        s.stop();
        assert!(operate(&mut s, &pc, ops(), &watch(true), now).is_empty(), "映していない");
        // pckeys を言わないサーバー
        let old = pc_with("conv screen", now);
        let mut s = ScreenSt::new(Decoder::start(Arc::new(|| {})));
        step_of(&mut s, &old, Some(&watch(true)), now);
        assert!(operate(&mut s, &old, ops(), &watch(true), now).is_empty(), "古い受け口");
        // 打った字は Debug にも出ない
        assert!(!format!("{:?}", ops()).contains("secret"));
    }

    #[test]
    fn moves_are_thinned_to_about_60_a_second_and_the_last_point_is_always_sent_before_letting_go() {
        let (mut s, pc, now) = operating();
        let at = |x| ScreenPoint { frame: 3, x, y: 7 };
        let ms = |m| now + Duration::from_millis(m);
        assert_eq!(operate(&mut s, &pc, vec![ScreenOp::Press { at: at(0), left: true, ctrl: false, shift: false }], &watch(true), ms(0)), ["tap 3 0 7 L"]);
        // 1ms ごとに 100 回動かす: 16ms に 1 回まで
        let mut got = Vec::new();
        for k in 1..=100u64 {
            got.extend(operate(&mut s, &pc, vec![ScreenOp::Move(at(k as u32))], &watch(true), ms(k)));
        }
        assert!((5..=7).contains(&got.len()), "100ms で {} 本: {got:?}", got.len());
        assert!(got.iter().all(|l| l.ends_with(" d")), "押している間は引く: {got:?}");
        // 残った点は、間が空いた見回りで出る
        let (mut s, pc, now) = operating();
        let ms = |m| now + Duration::from_millis(m);
        operate(&mut s, &pc, vec![ScreenOp::Move(at(1))], &watch(true), ms(0));
        assert!(operate(&mut s, &pc, vec![ScreenOp::Move(at(2))], &watch(true), ms(5)).is_empty());
        assert!(released_only(&step_of(&mut s, &pc, Some(&watch(true)), ms(6))).is_empty());
        assert_eq!(released_only(&step_of(&mut s, &pc, Some(&watch(true)), ms(17))), ["tap 3 2 7 m"]);
        // 離す直前の点: 間引きの内でも、引いた先を送ってから離す
        operate(&mut s, &pc, vec![ScreenOp::Press { at: at(10), left: true, ctrl: false, shift: false }], &watch(true), ms(100));
        let got = operate(&mut s, &pc, vec![ScreenOp::Move(at(11)), ScreenOp::Release { at: Some(at(12)), left: true }], &watch(true), ms(101));
        assert_eq!(got, ["tap 3 12 7 d", "up l"]);
        // 離した点が分からない時は、間引いた点を送ってから離す
        operate(&mut s, &pc, vec![ScreenOp::Press { at: at(20), left: true, ctrl: false, shift: false }], &watch(true), ms(200));
        let got = operate(&mut s, &pc, vec![ScreenOp::Move(at(21)), ScreenOp::Release { at: None, left: true }], &watch(true), ms(201));
        assert_eq!(got, ["tap 3 21 7 d", "up l"]);
    }

    #[test]
    fn modifiers_follow_the_hand_only_around_the_mouse_and_text_is_never_sent_with_ctrl_held() {
        let (mut s, pc, now) = operating();
        let at = ScreenPoint { frame: 1, x: 4, y: 4 };
        // キーだけの Ctrl は相手で押さえない（pkey が修飾を持つ）
        assert!(operate(&mut s, &pc, vec![ScreenOp::Mods { ctrl: true, shift: true }], &watch(true), now).is_empty());
        let got = operate(&mut s, &pc, vec![ScreenOp::Wheel { at, v: -120, h: 0, ctrl: true, shift: false }], &watch(true), now);
        assert_eq!(got, ["mod ctrl 1", "tap 1 4 4 m", "wheelf -120"]);
        // 手元で離せば相手も離す
        assert_eq!(operate(&mut s, &pc, vec![ScreenOp::Mods { ctrl: false, shift: false }], &watch(true), now), ["mod ctrl 0"]);
        operate(&mut s, &pc, vec![ScreenOp::Press { at, left: true, ctrl: true, shift: true }, ScreenOp::Release { at: None, left: true }], &watch(true), now);
        let got = operate(&mut s, &pc, vec![ScreenOp::Text("a".into())], &watch(true), now);
        assert_eq!(got, ["mod ctrl 0".to_owned(), "mod shift 0".to_owned(), proto::cmd_text("a")]);
        // 手元の字の貼り付けは全部離してから
        operate(&mut s, &pc, vec![ScreenOp::Press { at, left: true, ctrl: true, shift: true }, ScreenOp::Release { at: None, left: true }], &watch(true), now);
        let got = operate(&mut s, &pc, vec![ScreenOp::Paste("a".into())], &watch(true), now);
        assert_eq!(got, ["mod ctrl 0".to_owned(), "mod shift 0".to_owned(), proto::cmd_text("a")]);
    }

    #[test]
    fn local_text_goes_as_paste_when_it_has_lines_or_is_long_and_typed_text_is_split_at_the_server_limit() {
        let (mut s, pc, now) = operating();
        for (text, paste) in [("ab", false), ("a\nb", true), (&"x".repeat(100), false), (&"x".repeat(101), true)] {
            let got = operate(&mut s, &pc, vec![ScreenOp::Paste(text.to_owned())], &watch(true), now);
            assert_eq!(got, [if paste { proto::cmd_paste(text) } else { proto::cmd_text(text) }], "{} 字", text.len());
        }
        // 長い確定の字は、サーバーの 1 行の上限で分ける（代わりの組の途中で切らない）
        let long = "\u{1F600}".repeat(600); // UTF-16 で 1200
        let got = operate(&mut s, &pc, vec![ScreenOp::Text(long.clone())], &watch(true), now);
        assert_eq!(got, [proto::cmd_text(&"\u{1F600}".repeat(500)), proto::cmd_text(&"\u{1F600}".repeat(100))]);
    }

    #[test]
    fn answers_from_the_server_show_as_a_note_and_a_refused_press_is_not_held() {
        let (mut s, pc, now) = holding();
        assert_eq!(s.share(ScreenState::Ready, &pc, now).note, None);
        // 押した覚えの無い画像の返事は何もしない
        s.on_msg(&Msg::Tapped { frame: 9, word: "ok".into() });
        assert_eq!(s.share(ScreenState::Ready, &pc, now).note, None);
        // 左の押しも右の押しも断られた（順に照らす）
        s.on_msg(&Msg::Tapped { frame: 1, word: "busy".into() });
        assert_eq!(s.share(ScreenState::Ready, &pc, now).note, Some((1, "busy".into())));
        s.on_msg(&Msg::Tapped { frame: 1, word: "old".into() });
        s.on_msg(&Msg::InputRefused { word: "blocked".into() });
        assert_eq!(s.share(ScreenState::Ready, &pc, now).note, Some((2, "blocked".into())));
        // 押せていないので、離す行は修飾だけ
        assert_eq!(s.stop(), ["mod ctrl 0", "mod shift 0", "view 0 off 0 0"]);
        // 撮れない知らせと矢印は映している間だけ
        s.on_msg(&Msg::Capture(false));
        s.on_msg(&Msg::Cursor(Some(CursorAt { x: 1, y: 2, shape: Default::default() })));
        let share = s.share(ScreenState::Ready, &pc, now);
        assert!(!share.blocked && share.cursor.is_none());
        step_of(&mut s, &pc, Some(&watch(false)), now);
        s.on_msg(&Msg::Capture(false));
        s.on_msg(&Msg::Cursor(Some(CursorAt { x: 1, y: 2, shape: Default::default() })));
        let share = s.share(ScreenState::Ready, &pc, now);
        assert!(share.blocked && share.cursor.is_some());
        s.on_msg(&Msg::Capture(true));
        assert!(!s.share(ScreenState::Ready, &pc, now).blocked);
    }

    /// 遅れて届いた断り（前の押しの `tapped … busy`）や `released` で覚えが消えても、離す時は必ず `up` を出す。
    #[test]
    fn a_late_refusal_or_released_does_not_swallow_the_up_of_the_next_press() {
        let (mut s, pc, now) = operating();
        let at = |frame, x| ScreenPoint { frame, x, y: 5 };
        let press = |a| ScreenOp::Press { at: a, left: true, ctrl: false, shift: false };
        let up = |a| ScreenOp::Release { at: Some(a), left: true };
        let ms = |m| now + Duration::from_millis(m);
        // 1 回目の押しの断りが、2 回目の押しの後に届く
        operate(&mut s, &pc, vec![press(at(1, 10)), up(at(1, 10))], &watch(true), ms(0));
        assert_eq!(operate(&mut s, &pc, vec![press(at(1, 20))], &watch(true), ms(100)), ["tap 1 20 5 L"]);
        s.on_msg(&Msg::Tapped { frame: 1, word: "busy".into() });
        assert_eq!(operate(&mut s, &pc, vec![ScreenOp::Move(at(1, 30))], &watch(true), ms(200)), ["tap 1 30 5 d"], "2 回目は押している");
        assert_eq!(operate(&mut s, &pc, vec![up(at(1, 30))], &watch(true), ms(300)), ["up l"]);
        // この押しの断り: 押していない（引かない）が、離す時は `up` を出す
        assert_eq!(operate(&mut s, &pc, vec![press(at(2, 10))], &watch(true), ms(400)), ["tap 2 10 5 L"]);
        s.on_msg(&Msg::Tapped { frame: 1, word: "ok".into() });
        s.on_msg(&Msg::Tapped { frame: 1, word: "ok".into() });
        s.on_msg(&Msg::Tapped { frame: 2, word: "old".into() });
        assert_eq!(operate(&mut s, &pc, vec![ScreenOp::Move(at(2, 30))], &watch(true), ms(500)), ["tap 2 30 5 m"]);
        assert_eq!(operate(&mut s, &pc, vec![up(at(2, 30))], &watch(true), ms(600)), ["up l"]);
        // 遅れて届いた released
        operate(&mut s, &pc, vec![press(at(3, 10))], &watch(true), ms(700));
        s.on_msg(&Msg::Released);
        assert_eq!(operate(&mut s, &pc, vec![ScreenOp::Release { at: None, left: true }], &watch(true), ms(800)), ["up l"]);
        // 欄を抜ける時も、押した覚えのある物は離す
        operate(&mut s, &pc, vec![ScreenOp::Press { at: at(4, 1), left: false, ctrl: true, shift: false }], &watch(true), ms(900));
        s.on_msg(&Msg::Released);
        let got = step_of(&mut s, &pc, Some(&watch(false)), ms(1000));
        assert_eq!(released_only(&got), ["up r", "mod ctrl 0"]);
    }

    /// 撮れない間は、押しも字もキーも出さない（押している物は離す）。撮れるようになっても、その間の物は後から出さない。
    #[test]
    fn nothing_goes_out_while_the_screen_cannot_be_captured_and_nothing_comes_later() {
        let (mut s, pc, now) = operating();
        let ms = |m| now + Duration::from_millis(m);
        let at = |x| ScreenPoint { frame: 1, x, y: 5 };
        operate(&mut s, &pc, vec![ScreenOp::Press { at: at(10), left: true, ctrl: true, shift: false }, ScreenOp::Move(at(11))], &watch(true), ms(0));
        s.on_msg(&Msg::Capture(false));
        let got = step_of(&mut s, &pc, Some(&watch(true)), ms(20));
        assert_eq!(released_only(&got), ["up l", "mod ctrl 0"], "撮れなくなったら離す・残した点は出さない");
        let ops = vec![
            ScreenOp::Move(at(20)),
            ScreenOp::Press { at: at(20), left: true, ctrl: false, shift: false },
            ScreenOp::Wheel { at: at(20), v: 120, h: 0, ctrl: false, shift: false },
            ScreenOp::Key { ctrl: true, alt: false, shift: false, win: false, name: "c" },
            ScreenOp::Text("secret".into()),
            ScreenOp::Paste("secret".into()),
        ];
        assert!(operate(&mut s, &pc, ops, &watch(true), ms(40)).is_empty());
        s.on_msg(&Msg::Capture(true));
        assert!(released_only(&step_of(&mut s, &pc, Some(&watch(true)), ms(100))).is_empty(), "後から出さない");
        assert_eq!(operate(&mut s, &pc, vec![ScreenOp::Text("a".into())], &watch(true), ms(120)), [proto::cmd_text("a")]);
    }

    #[test]
    fn the_decoder_puts_the_newest_picture_and_wakes_and_drops_what_was_stopped() {
        let (woke_tx, woke) = channel();
        let dec = Decoder::start(Arc::new(move || {
            let _ = woke_tx.send(());
        }));
        let out: Arc<PictureSlot> = Arc::default();
        let slot = dec.slot(&out);
        slot.set_on(true);
        let put = |id: u64, data: &[u8]| slot.put(pc_core::proto::ScreenFrame::from_jpeg(id, 0, 0, data));
        let wait = || woke.recv_timeout(Duration::from_secs(10)).expect("戻し終わらない");
        put(3, &jpeg(40, 20));
        wait();
        assert_eq!(out.latest().map(|p| (p.frame_id, p.image.resolution())), Some((3, [40, 20])));
        put(4, b"broken");
        wait();
        assert_eq!((out.rejected(), out.is_bad()), (Some(4), true));
        assert_eq!(out.latest().map(|p| p.frame_id), Some(3), "出せない絵の時は前の絵を残す");
        put(5, &jpeg(40, 20));
        wait();
        assert!(!out.is_bad());
        // やめた後に来た画像は置かない
        slot.set_on(false);
        out.clear();
        put(6, &jpeg(40, 20));
        assert!(woke.recv_timeout(Duration::from_millis(300)).is_err());
        assert!(out.latest().is_none() && out.rejected().is_none());
    }
}
