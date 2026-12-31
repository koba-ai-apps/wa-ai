//! 戻しの試験。流れはサーバーの撮り手（`screencap.exe vbench` のソフトの作り手）が作った画像（中身は作った色と字・実際の画面ではない）。
//! 320×240 は 8 こま・192×144 は 4 こま（どちらも最初が鍵の画像）: 左上は暗い地・右下は赤・ほかは薄い地。

use super::mf::{self, H264Decoder};
use super::*;
use std::cell::RefCell;
use std::rc::Rc;

const A: &[u8] = include_bytes!("testdata/colors-320x240.h264");
const B: &[u8] = include_bytes!("testdata/colors-192x144.h264");

/// Annex B の流れを 1 こまずつに分ける（画像の初めの切れ端の前・画像の後の SPS などの前で区切る）。
fn units(data: &[u8]) -> Vec<&[u8]> {
    let mut starts = Vec::new();
    let mut i = 0;
    while i + 3 < data.len() {
        if data[i..i + 3] == [0, 0, 1] {
            let zero = i > 0 && data[i - 1] == 0;
            starts.push((i - usize::from(zero), i + 3));
            i += 3;
        } else {
            i += 1;
        }
    }
    let mut cuts = vec![0];
    let mut seen = false;
    for &(at, head) in &starts {
        let kind = data[head] & 0x1f;
        let first = matches!(kind, 1 | 5) && data.get(head + 1).is_some_and(|b| b & 0x80 != 0);
        if seen && (first || (6..=9).contains(&kind)) {
            cuts.push(at);
            seen = false;
        }
        seen |= matches!(kind, 1 | 5);
    }
    cuts.push(data.len());
    cuts.windows(2).map(|w| &data[w[0]..w[1]]).filter(|u| !u.is_empty()).collect()
}

fn near(p: eframe::egui::Color32, want: [u8; 3]) -> bool {
    [p.r(), p.g(), p.b()].iter().zip(want).all(|(a, b)| a.abs_diff(b) <= 10)
}

fn check_colours(image: &ColorImage, width: usize, height: usize) {
    assert_eq!(image.resolution(), [width, height]);
    let at = |x: usize, y: usize| image.pixels()[y * width + x];
    assert!(near(at(width - 12, 4), [250, 249, 245]), "右上の薄い地 {:?}", at(width - 12, 4));
    assert!(near(at(width / 3, 1), [30, 30, 30]), "左上の暗い地 {:?}", at(width / 3, 1));
    assert!(near(at(width - 4, height - 3), [180, 30, 30]), "右下の赤 {:?}", at(width - 4, height - 3));
}

/// 戻し手の無い台（Windows の N 版など）では、本物の戻しを使う試験は飛ばす。
macro_rules! needs_decoder {
    () => {
        if !available() {
            eprintln!("この台には H.264 の戻しが無いので飛ばす");
            return;
        }
    };
}

fn frame(size: (u32, u32), unit: &[u8], id: u64, key: bool) -> VideoFrame {
    VideoFrame { id, w: size.0, h: size.1, key, data: unit.to_vec(), area: None, age_ms: Some(id as u32), since: Instant::now() }
}

fn run(player: &mut Player, size: (u32, u32), unit: &[u8], id: u64, key: bool) -> Outcome {
    player.feed(&frame(size, unit, id, key), true)
}

fn kind(o: &Outcome) -> &'static str {
    match o {
        Outcome::Picture(..) => "picture",
        Outcome::Quiet => "quiet",
        Outcome::Skipped => "skipped",
        Outcome::GiveUp => "give up",
    }
}

/// 偽の戻し手: 入れた画像を `delay` 枚遅れて出す（`usize::MAX`＝出さない）・`bad` に入っている番号の回は失敗する。
struct Fake {
    hardware: bool,
    delay: usize,
    held: VecDeque<i64>,
    bad: Vec<i64>,
}

const SIDE: usize = 64;

impl Decode for Fake {
    fn is_hardware(&self) -> bool {
        self.hardware
    }

    fn decode(&mut self, _: &[u8], pts: i64, want: bool, out: &mut dyn FnMut(Nv12<'_>)) -> Result<usize, String> {
        if self.bad.contains(&pts) {
            return Err("fake".into());
        }
        self.held.push_back(pts);
        if self.held.len() <= self.delay {
            return Ok(0);
        }
        let p = self.held.pop_front().expect("1 枚はある");
        if want {
            let (y, uv) = (vec![128u8; SIDE * SIDE], vec![128u8; SIDE * SIDE / 2]);
            out(Nv12 { y: &y, uv: &uv, stride: SIDE, width: SIDE, height: SIDE, pts: p });
        }
        Ok(1)
    }
}

/// `delay` 枚遅れ・`bad` の番号で失敗する偽の戻し手を差した控えと、開いた回数（ハードか）。
fn faked(delay: usize, bad: &[i64]) -> (Player, Rc<RefCell<Vec<bool>>>) {
    let opened = Rc::new(RefCell::new(Vec::new()));
    let (log, bad) = (opened.clone(), bad.to_vec());
    let player = Player::with_decoder(move |hardware, _, _| {
        log.borrow_mut().push(hardware);
        Ok(Box::new(Fake { hardware, delay, held: VecDeque::new(), bad: bad.clone() }) as Box<dyn Decode>)
    });
    (player, opened)
}

fn small(p: &mut Player, id: u64, key: bool, want: bool) -> Outcome {
    p.feed(&frame((SIDE as u32, SIDE as u32), &[1], id, key), want)
}

#[test]
fn a_decoder_that_is_a_picture_late_shows_the_previous_one_by_its_number() {
    for delay in [1, 2] {
        let (mut p, opened) = faked(delay, &[]);
        let mut shown = Vec::new();
        for id in 1..=100u64 {
            match small(&mut p, id, id == 1, true) {
                Outcome::Picture(_, fed) => {
                    assert_eq!((fed.age_ms, fed.w), (Some(fed.id as u32), SIDE as u32), "その絵を入れた時の控え");
                    shown.push(fed.id);
                }
                Outcome::Quiet => {}
                o => panic!("{delay} {id}: {}", kind(&o)),
            }
        }
        assert_eq!(shown, (1..=100 - delay as u64).collect::<Vec<_>>(), "{delay} 枚遅れ");
        assert_eq!(opened.borrow().len(), 1, "開き直さない");
    }
}

/// 画像が抜けた後・映し直した後に、遅れて出る戻し手が持っていた切り替え前の画像を出さない（古い範囲の画像が出るとクリックがずれる）。
#[test]
fn a_late_decoder_does_not_show_the_picture_from_before_a_loss() {
    for again in [Player::lost as fn(&mut Player), |p: &mut Player| p.watching(1)] {
        let (mut p, _) = faked(1, &[]);
        assert_eq!(kind(&small(&mut p, 1, true, true)), "quiet");
        assert_eq!(kind(&small(&mut p, 2, false, true)), "picture");
        again(&mut p);
        assert_eq!(kind(&small(&mut p, 3, true, true)), "quiet", "出てくるのは抜ける前の 2 番");
        match small(&mut p, 4, false, true) {
            Outcome::Picture(_, fed) => assert_eq!(fed.id, 3),
            o => panic!("{}", kind(&o)),
        }
    }
}

#[test]
fn a_decoder_that_shows_nothing_or_old_pictures_only_ends_in_still_pictures() {
    // 出さない・遅れが大きい（番号が合わない古い画像しか出ない）
    for delay in [usize::MAX, LATE_MAX + 1, 8] {
        let (mut p, opened) = faked(delay, &[]);
        let mut got = Vec::new();
        for id in 1..=200u64 {
            // 鍵の画像は待っている時に来る（失敗の後は鍵の画像から）
            let o = small(&mut p, id, true, true);
            got.push(kind(&o));
            if matches!(o, Outcome::GiveUp) {
                break;
            }
        }
        assert_eq!(got.last(), Some(&"give up"), "{delay}: {got:?}");
        assert!(got.len() <= 3 * SILENT_MAX as usize + 3, "{delay}: {}", got.len());
        assert_eq!(*opened.borrow(), [true, false, false], "{delay}: ハード → ソフト 2 回で諦める");
    }
    // 出さないと言った回（続きの画像を戻すだけ）は数えない
    let (mut p, _) = faked(usize::MAX, &[]);
    for id in 1..=500u64 {
        assert_eq!(kind(&small(&mut p, id, id == 1, false)), "quiet", "{id}");
    }
}

#[test]
fn a_failure_is_forgotten_after_a_while_of_good_pictures() {
    // ソフトだけの戻し手（ハードは開けない）で、たまに失敗する
    let bad: Vec<i64> = vec![10, 10 + i64::from(RECOVER_AFTER) + 50];
    let opened = Rc::new(RefCell::new(0u32));
    let (count, b) = (opened.clone(), bad.clone());
    let mut p = Player::with_decoder(move |hardware, _, _| {
        if hardware {
            return Err("no".into());
        }
        *count.borrow_mut() += 1;
        Ok(Box::new(Fake { hardware, delay: 0, held: VecDeque::new(), bad: b.clone() }) as Box<dyn Decode>)
    });
    let mut key = true;
    for id in 1..=(bad[1] as u64 + 20) {
        match small(&mut p, id, key, true) {
            Outcome::GiveUp => panic!("{id}: しばらく出せた後の失敗で諦めない"),
            Outcome::Skipped => key = true,
            _ => key = false,
        }
    }
    assert_eq!(*opened.borrow(), 3, "始め＋2 回の開き直し");
    // 近くで失敗が続けば諦める（1 回目はハードからソフトへ・ソフトで 2 回）
    let (mut p, _) = faked(0, &[3, 5, 7]);
    let mut got = Vec::new();
    for id in 1..=8u64 {
        got.push(kind(&small(&mut p, id, true, true)));
    }
    assert!(got.contains(&"give up"), "{got:?}");
}

#[test]
fn this_pc_can_decode() {
    needs_decoder!();
    let mut n = 0;
    for hardware in [true, false] {
        // ハードが無い台でもソフトは通る
        let Ok(mut d) = H264Decoder::new(hardware, 320, 240) else {
            assert!(hardware, "ソフトの戻しは開ける");
            continue;
        };
        assert_eq!(d.is_hardware(), hardware);
        let mut seen = Vec::new();
        for (i, unit) in units(A).into_iter().enumerate() {
            let out = d.decode(unit, i as i64, true, &mut |p| {
                assert_eq!((p.width, p.height), (320, 240));
                seen.push(p.pts);
            });
            assert_eq!(out.expect("戻せる"), 1, "1 こま入れれば 1 枚出る（{hardware} {i}）");
        }
        assert_eq!(seen, (0..8).collect::<Vec<_>>(), "遅れずに入れた順に出る");
        n += 1;
    }
    assert!(n >= 1);
}

#[test]
fn a_stream_is_shown_from_its_key_picture_and_sizes_may_change_midway() {
    needs_decoder!();
    let mut p = Player::default();
    let a = units(A);
    assert_eq!(a.len(), 8);
    // 途中から（鍵の画像でない）は戻さない
    assert_eq!(kind(&run(&mut p, (320, 240), a[3], 1, false)), "skipped");
    for (i, unit) in a.iter().enumerate() {
        match run(&mut p, (320, 240), unit, 10 + i as u64, i == 0) {
            Outcome::Picture(image, _) => check_colours(&image, 320, 240),
            o => panic!("{i}: {}", kind(&o)),
        }
    }
    // 大きさが替わる（範囲の切り替え・画面の切り替え）: 鍵の画像から新しい大きさで出る
    for (i, unit) in units(B).iter().enumerate() {
        match run(&mut p, (192, 144), unit, 20 + i as u64, i == 0) {
            Outcome::Picture(image, _) => check_colours(&image, 192, 144),
            o => panic!("{i}: {}", kind(&o)),
        }
    }
    // また戻る
    match run(&mut p, (320, 240), a[0], 30, true) {
        Outcome::Picture(image, _) => check_colours(&image, 320, 240),
        o => panic!("{}", kind(&o)),
    }
    // 出さないと言った回は戻すだけ
    assert_eq!(kind(&p.feed(&frame((320, 240), a[1], 31, false), false)), "quiet");
    // 抜けたら次の鍵の画像まで戻さない
    p.lost();
    assert_eq!(kind(&run(&mut p, (320, 240), a[2], 32, false)), "skipped");
    assert_eq!(kind(&run(&mut p, (320, 240), a[0], 33, true)), "picture");
}

#[test]
fn pictures_are_reused_once_the_screen_has_let_go_of_them() {
    let mut pool = Vec::new();
    let first = canvas(&mut pool, 16, 16);
    pool.push(first.clone());
    let second = canvas(&mut pool, 16, 16);
    assert!(!Arc::ptr_eq(&first, &second), "持たれている物は使わない");
    pool.push(second.clone());
    let at = Arc::as_ptr(&first);
    drop(first);
    assert_eq!(Arc::as_ptr(&canvas(&mut pool, 16, 16)), at, "手放された物を使い回す");
    assert_eq!(canvas(&mut pool, 32, 16).resolution(), [32, 16]);
    assert!(pool.is_empty(), "大きさが替わったら古い物は持たない");
}

/// 頭の行の大きさと流れの中の大きさが違う画像は出さない（サーバーの流れが壊れている）。
#[test]
fn a_picture_whose_size_does_not_match_its_head_is_not_shown() {
    needs_decoder!();
    for size in [(2560, 2560), (640, 480), (336, 240), (304, 240)] {
        let mut p = Player::default();
        for (i, unit) in units(A).iter().enumerate().take(3) {
            let got = kind(&run(&mut p, size, unit, i as u64, i == 0));
            assert!(got == "skipped" || got == "give up", "{size:?}: {got}");
        }
    }
}

/// 壊れた物が続けば（ハードはソフトに替えてから）2 回で諦める＝静止画に落ちる。
#[test]
fn a_decoder_that_keeps_failing_gives_up() {
    needs_decoder!();
    let mut p = Player::default();
    let mut got = Vec::new();
    for i in 0..6 {
        got.push(kind(&run(&mut p, (2560, 2560), units(A)[0], i, true)));
    }
    assert_eq!(got.last(), Some(&"give up"), "{got:?}");
    assert!(got.iter().filter(|g| **g == "skipped").count() <= 3, "{got:?}");
}

/// 組みは panic=abort＝戻しで落ちるとアプリごと落ちる。途中で切った物・化けた物（種は固定）・ごみを通して落ちない事と、
/// その後の良い流れが新しい控えで出る事を確かめる。
#[test]
fn cut_and_corrupted_streams_never_crash_the_decoder() {
    needs_decoder!();
    let mut seed = 0x2026_1227_u64;
    let mut rand = move |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n.max(1) as u64) as usize
    };
    let a = units(A);
    let mut tried = 0;
    for round in 0..80 {
        let mut p = Player::default();
        for (i, unit) in a.iter().enumerate() {
            let mut bad = unit.to_vec();
            match round % 4 {
                0 => bad.truncate(rand(bad.len()).max(1)),
                1 => {
                    for _ in 0..1 + rand(40) {
                        let at = rand(bad.len());
                        bad[at] = rand(256) as u8;
                    }
                }
                // 頭（SPS・PPS・切れ端の頭）を狙う
                2 => {
                    let at = rand(bad.len().min(48));
                    bad[at] = rand(256) as u8;
                }
                _ => bad = (0..rand(3000) + 1).map(|_| rand(256) as u8).collect(),
            }
            let _ = run(&mut p, (320, 240), &bad, i as u64, i == 0);
            tried += 1;
        }
    }
    assert!(tried >= 600);
    let mut p = Player::default();
    match run(&mut p, (320, 240), a[0], 1, true) {
        Outcome::Picture(image, _) => check_colours(&image, 320, 240),
        o => panic!("{}", kind(&o)),
    }
}

/// 指数ゴロムで SPS・PPS・鍵の画像の頭を書く（大きさだけを好きに言う流れ）。
fn huge_stream(mbs: u32) -> Vec<u8> {
    fn nal(kind: u8, bits: &[bool], out: &mut Vec<u8>) {
        out.extend_from_slice(&[0, 0, 0, 1, kind]);
        let mut zeros = 0;
        for chunk in bits.chunks(8) {
            let byte = chunk.iter().enumerate().fold(0u8, |b, (i, bit)| b | u8::from(*bit) << (7 - i));
            if zeros >= 2 && byte <= 3 {
                out.push(3);
                zeros = 0;
            }
            zeros = if byte == 0 { zeros + 1 } else { 0 };
            out.push(byte);
        }
    }
    fn u(bits: &mut Vec<bool>, n: u32, v: u32) {
        (0..n).rev().for_each(|i| bits.push(v >> i & 1 == 1));
    }
    fn ue(bits: &mut Vec<bool>, v: u32) {
        let n = 32 - (v + 1).leading_zeros();
        u(bits, n - 1, 0);
        u(bits, n, v + 1);
    }
    let mut out = Vec::new();
    let mut s = Vec::new();
    u(&mut s, 8, 66);
    u(&mut s, 8, 0);
    u(&mut s, 8, 51);
    [0, 0, 2, 1].iter().for_each(|v| ue(&mut s, *v)); // id・frame_num・poc の型・参照の数
    u(&mut s, 1, 0);
    ue(&mut s, mbs - 1);
    ue(&mut s, mbs - 1);
    u(&mut s, 4, 0b1100); // frame_mbs_only・direct_8x8・切り抜き無し・vui 無し
    u(&mut s, 1, 1);
    nal(0x67, &s, &mut out);
    let mut p = Vec::new();
    ue(&mut p, 0);
    ue(&mut p, 0);
    u(&mut p, 2, 0);
    [0, 0, 0].iter().for_each(|v| ue(&mut p, *v));
    u(&mut p, 3, 0);
    [0, 0, 0].iter().for_each(|v| ue(&mut p, *v)); // se(0) も同じ形
    u(&mut p, 3, 0b100);
    u(&mut p, 1, 1);
    nal(0x68, &p, &mut out);
    let mut i = Vec::new();
    ue(&mut i, 0);
    ue(&mut i, 7);
    ue(&mut i, 0);
    u(&mut i, 4, 0);
    ue(&mut i, 0);
    u(&mut i, 2, 0);
    ue(&mut i, 0);
    ue(&mut i, 1);
    (0..400).for_each(|n| i.push(n % 3 == 0));
    nal(0x65, &i, &mut out);
    out
}

/// 流れの中が巨大な寸法を言っても、大きな画像は作らず、落ちない。
#[test]
fn a_stream_that_claims_a_huge_size_is_refused() {
    needs_decoder!();
    for mbs in [257, 512, 1024, 4096, 60_000] {
        let stream = huge_stream(mbs);
        for hardware in [true, false] {
            let Ok(mut d) = H264Decoder::new(hardware, 320, 240) else { continue };
            for i in 0..3 {
                let r = d.decode(&stream, i, true, &mut |p| panic!("{mbs}: {}x{} の絵が出た", p.width, p.height));
                if r.is_err() {
                    break;
                }
            }
        }
        let mut p = Player::default();
        for i in 0..4 {
            assert!(!matches!(run(&mut p, (320, 240), &stream, i, true), Outcome::Picture(..)), "{mbs}");
        }
    }
    assert!(H264Decoder::new(false, 8192, 8192).is_err(), "始めの大きさの上限");
    assert!(H264Decoder::new(false, 8, 8).is_err());
    let mut d = H264Decoder::new(false, 320, 240).expect("開ける");
    assert!(d.decode(&[], 0, true, &mut |_| {}).is_err(), "空");
    assert!(d.decode(&vec![0; mf::MAX_AU_BYTES + 1], 0, true, &mut |_| {}).is_err(), "大きすぎる 1 こま");
}
