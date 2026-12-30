//! NV12 → RGBA（BT.709・16〜235＝サーバーの撮り手が作る形）。AVX2 があれば 16 画素ずつ、無ければ 1 画素ずつ。
//! 2 つは同じ値を出す（固定小数の同じ式）。色は 2×2 の画素で 1 組（近い点をそのまま使う）。

/// 8192 倍の係数。
const Y_K: i16 = 9539;
const R_V: i16 = 14686;
const G_U: i16 = 1747;
const G_V: i16 = 4366;
const B_U: i16 = 17305;

/// `y`・`uv` は 1 行 `stride` バイトの面。`out` は幅×高さの画素。面が足りなければ何もせず `false`。
pub fn nv12_to_rgba(y: &[u8], uv: &[u8], stride: usize, width: usize, height: usize, out: &mut [[u8; 4]]) -> bool {
    let fits = width > 0
        && height > 0
        && stride >= width.next_multiple_of(2)
        && width.checked_mul(height) == Some(out.len())
        && stride.checked_mul(height - 1).and_then(|n| n.checked_add(width)).is_some_and(|n| n <= y.len())
        && stride.checked_mul(height.div_ceil(2) - 1).and_then(|n| n.checked_add(width.next_multiple_of(2))).is_some_and(|n| n <= uv.len());
    if !fits {
        return false;
    }
    #[cfg(target_arch = "x86_64")]
    let avx2 = std::arch::is_x86_feature_detected!("avx2");
    for (row, line) in out.chunks_exact_mut(width).enumerate() {
        let ys = &y[row * stride..row * stride + width];
        let cs = &uv[row / 2 * stride..row / 2 * stride + width.next_multiple_of(2)];
        let done = 0;
        #[cfg(target_arch = "x86_64")]
        // AVX2 があると分かった時だけ呼ぶ
        let done = if avx2 { unsafe { row_avx2(ys, cs, line) } } else { done };
        row_scalar(ys, cs, line, done);
    }
    true
}

/// `_mm256_mulhrs_epi16` と同じ丸め。
fn mulhrs(a: i16, b: i16) -> i16 {
    ((i32::from(a) * i32::from(b) + 0x4000) >> 15) as i16
}

fn pixel(y: u8, u: u8, v: u8) -> [u8; 4] {
    let y = mulhrs((i16::from(y) - 16) << 7, Y_K);
    let (u, v) = ((i16::from(u) - 128) << 7, (i16::from(v) - 128) << 7);
    let out = |c: i16| (c.saturating_add(16) >> 5).clamp(0, 255) as u8;
    [out(y.saturating_add(mulhrs(v, R_V))), out(y.saturating_sub(mulhrs(u, G_U)).saturating_sub(mulhrs(v, G_V))), out(y.saturating_add(mulhrs(u, B_U))), 255]
}

fn row_scalar(y: &[u8], uv: &[u8], out: &mut [[u8; 4]], from: usize) {
    for (x, p) in out.iter_mut().enumerate().skip(from) {
        let c = x & !1;
        *p = pixel(y[x], uv[c], uv[c + 1]);
    }
}

/// 16 画素ずつ。返り値＝書いた画素の数。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
fn row_avx2(y: &[u8], uv: &[u8], out: &mut [[u8; 4]]) -> usize {
    use std::arch::x86_64::*;
    let blocks = out.len().min(y.len()).min(uv.len()) / 16;
    let pick_u = _mm_setr_epi8(0, 0, 2, 2, 4, 4, 6, 6, 8, 8, 10, 10, 12, 12, 14, 14);
    let pick_v = _mm_setr_epi8(1, 1, 3, 3, 5, 5, 7, 7, 9, 9, 11, 11, 13, 13, 15, 15);
    let (k16, k128, half) = (_mm256_set1_epi16(16), _mm256_set1_epi16(128), _mm256_set1_epi16(16));
    let alpha = _mm_set1_epi8(-1);
    for b in 0..blocks {
        let at = b * 16;
        // `blocks` は 3 つの長さの中に収まる
        let (ys, cs) = unsafe { (_mm_loadu_si128(y.as_ptr().add(at).cast()), _mm_loadu_si128(uv.as_ptr().add(at).cast())) };
        let wide = |v: __m128i, off: __m256i| _mm256_slli_epi16(_mm256_sub_epi16(_mm256_cvtepu8_epi16(v), off), 7);
        let l = _mm256_mulhrs_epi16(wide(ys, k16), _mm256_set1_epi16(Y_K));
        let u = wide(_mm_shuffle_epi8(cs, pick_u), k128);
        let v = wide(_mm_shuffle_epi8(cs, pick_v), k128);
        let r = _mm256_adds_epi16(l, _mm256_mulhrs_epi16(v, _mm256_set1_epi16(R_V)));
        let g = _mm256_subs_epi16(_mm256_subs_epi16(l, _mm256_mulhrs_epi16(u, _mm256_set1_epi16(G_U))), _mm256_mulhrs_epi16(v, _mm256_set1_epi16(G_V)));
        let bl = _mm256_adds_epi16(l, _mm256_mulhrs_epi16(u, _mm256_set1_epi16(B_U)));
        let byte = |c: __m256i| {
            let c = _mm256_srai_epi16(_mm256_adds_epi16(c, half), 5);
            _mm_packus_epi16(_mm256_castsi256_si128(c), _mm256_extracti128_si256(c, 1))
        };
        let (r, g, bl) = (byte(r), byte(g), byte(bl));
        let (rg_lo, rg_hi) = (_mm_unpacklo_epi8(r, g), _mm_unpackhi_epi8(r, g));
        let (ba_lo, ba_hi) = (_mm_unpacklo_epi8(bl, alpha), _mm_unpackhi_epi8(bl, alpha));
        let quads = [_mm_unpacklo_epi16(rg_lo, ba_lo), _mm_unpackhi_epi16(rg_lo, ba_lo), _mm_unpacklo_epi16(rg_hi, ba_hi), _mm_unpackhi_epi16(rg_hi, ba_hi)];
        for (i, q) in quads.into_iter().enumerate() {
            // 4 画素＝16 バイトずつ、この回の 16 画素の中
            unsafe { _mm_storeu_si128(out.as_mut_ptr().add(at + i * 4).cast(), q) };
        }
    }
    blocks * 16
}

#[cfg(test)]
mod tests {
    use super::*;

    fn planes(height: usize, stride: usize) -> (Vec<u8>, Vec<u8>) {
        let mut seed = 0x2026_1227_u64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed as u8
        };
        ((0..stride * height).map(|_| next()).collect(), (0..stride * height.div_ceil(2).max(1)).map(|_| next()).collect())
    }

    #[test]
    fn the_wide_path_gives_the_same_pixels_as_the_plain_one_at_every_width() {
        for width in [1, 2, 15, 16, 17, 31, 32, 33, 100] {
            let (stride, height) = (width + 6, 5);
            let (y, uv) = planes(height, stride);
            let mut got = vec![[0u8; 4]; width * height];
            assert!(nv12_to_rgba(&y, &uv, stride, width, height, &mut got), "{width}");
            for row in 0..height {
                for x in 0..width {
                    let c = row / 2 * stride + (x & !1);
                    assert_eq!(got[row * width + x], pixel(y[row * stride + x], uv[c], uv[c + 1]), "{width}: {x},{row}");
                }
            }
        }
    }

    #[test]
    fn black_white_and_grey_come_out_as_they_went_in_and_colours_are_bt709() {
        assert_eq!(pixel(16, 128, 128), [0, 0, 0, 255]);
        assert_eq!(pixel(235, 128, 128), [255, 255, 255, 255]);
        assert_eq!(pixel(126, 128, 128), [128, 128, 128, 255]);
        // BT.709 の赤（Y=63・U=102・V=240）
        let [r, g, b, _] = pixel(63, 102, 240);
        assert!(r >= 253 && g <= 2 && b <= 2, "{r} {g} {b}");
    }

    #[test]
    fn planes_that_are_too_short_or_odd_sizes_are_refused_without_reading_past_them() {
        let (y, uv) = planes(8, 16);
        let mut out = vec![[0u8; 4]; 16 * 8];
        assert!(nv12_to_rgba(&y, &uv, 16, 16, 8, &mut out));
        assert!(!nv12_to_rgba(&y[..y.len() - 1], &uv, 16, 16, 8, &mut out), "明るさの面が足りない");
        assert!(!nv12_to_rgba(&y, &uv[..uv.len() - 1], 16, 16, 8, &mut out), "色の面が足りない");
        assert!(!nv12_to_rgba(&y, &uv, 15, 16, 8, &mut out), "行が幅より狭い");
        assert!(!nv12_to_rgba(&y, &uv, 16, 16, 9, &mut out), "高さが違う");
        assert!(!nv12_to_rgba(&y, &uv, 16, 0, 0, &mut []));
        assert!(!nv12_to_rgba(&y, &uv, usize::MAX, 16, 8, &mut out));
    }
}
