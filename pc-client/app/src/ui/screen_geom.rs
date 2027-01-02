//! 画面共有の画像の置き方（全体を収める・拡大・見ている所）と、枠の中の点 → 相手の画面の位置の変換。描きも操作もしない（値の計算だけ）。
//! 画像の置き方と変換は同じ `Layout` から出す＝操作の段で「押した所」が画像とずれない。
//! 拡大の段は「相手の画面の（届く限りの）本来の 1 px を、手元の何 px で見せるか」（1.0＝100%）。

use eframe::egui::{Pos2, Rect, Vec2, pos2, vec2};

/// 拡大の 1 段（＋・－のボタン）。
pub const ZOOM_STEP: f32 = 1.25;
/// 拡大の上限（400%）。
pub const ZOOM_MAX: f32 = 4.0;
/// 届いた画像がこの画素以内の差なら、縮めず伸ばさず 1:1 で置く（字がつぶれない）。
const SNAP_PX: f32 = 2.0;
/// 段の一致を見る幅（割合）。
const EPS: f32 = 0.001;

/// 拡大の段。`Fit`＝全体を欄に収める（既定）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Zoom {
    #[default]
    Fit,
    Scale(f32),
}

/// 見ている所: 拡大の段と、欄の真ん中に置く点（相手の画面の 0..1）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub zoom: Zoom,
    pub center: Pos2,
}

impl Default for View {
    fn default() -> Self {
        View { zoom: Zoom::Fit, center: pos2(0.5, 0.5) }
    }
}

impl View {
    /// 相手の画面の大きさ（`was`→`now`）が分かり直した: 見えている大きさは変えない（100% は「本来の大きさ」なので 100% のまま）。
    pub fn rebased(self, was: u32, now: u32) -> View {
        match self.zoom {
            Zoom::Scale(s) if was != now && (s - 1.0).abs() > EPS => View { zoom: Zoom::Scale(s * was as f32 / now.max(1) as f32), ..self },
            _ => self,
        }
    }
}

/// 1 回の描きの置き方。
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    /// 欄の中の、画像を置ける四角（点）。
    pub area: Rect,
    /// 相手の画面の全体を置く四角（点・拡大した時は `area` より大きい）。
    pub full: Rect,
    aspect: f32,
    ppp: f32,
    native: f32,
    picture: Option<[usize; 2]>,
    ideal_long: f32,
    fit_scale: f32,
    /// 収まる時に上下の真ん中へ置く（既定は上に詰める）。
    middle: bool,
}

impl Layout {
    /// `aspect`＝幅÷高さ・`ppp`＝点あたりの画素・`native`＝相手の画面の（届く限りの）長い辺の画素数・`picture`＝今ある画像の大きさ。
    pub fn new(area: Rect, aspect: f32, ppp: f32, native: u32, view: View, picture: Option<[usize; 2]>) -> Layout {
        let aspect = if aspect.is_finite() && aspect > 0.0 { aspect } else { 1.0 };
        let ppp = if ppp.is_finite() && ppp > 0.0 { ppp } else { 1.0 };
        let native = native.max(1) as f32;
        let fit_w = area.width().min(area.height() * aspect).max(0.0);
        let fit = vec2(fit_w, fit_w / aspect);
        let mut size = match view.zoom {
            Zoom::Fit => fit,
            Zoom::Scale(s) => {
                let long = s * native / ppp;
                if aspect >= 1.0 { vec2(long, long / aspect) } else { vec2(long * aspect, long) }
            }
        };
        let ideal_long = size.max_elem() * ppp;
        if let Some([w, h]) = picture {
            if (w.max(h) as f32 - ideal_long).abs() <= SNAP_PX {
                size = vec2(w as f32 / ppp, h as f32 / ppp);
            }
        }
        // 収まる向きは今まで通り（左右は真ん中・上は詰める）。はみ出す向きは `center` を欄の真ん中に（端は欄の外へ空けない）
        let left = if size.x <= area.width() + 0.5 {
            area.center().x - size.x / 2.0
        } else {
            (area.center().x - view.center.x * size.x).clamp(area.right() - size.x, area.left())
        };
        let top = if size.y <= area.height() + 0.5 {
            area.top()
        } else {
            (area.center().y - view.center.y * size.y).clamp(area.bottom() - size.y, area.top())
        };
        // 画素の格子にそろえる（1:1 の時に字がにじまない）
        let grid = |v: f32| (v * ppp).round() / ppp;
        let full = Rect::from_min_size(pos2(grid(left), grid(top)), size);
        Layout { area, full, aspect, ppp, native, picture, ideal_long, fit_scale: fit.max_elem() * ppp / native, middle: false }
    }

    /// `middle` なら、欄に収まる画像を上下の真ん中へ置く（はみ出す向きは `center` のまま）。点の変換もこの置き方から出る。
    pub fn vertically_centered(mut self, middle: bool) -> Layout {
        self.middle = middle;
        let size = self.full.size();
        if middle && size.y <= self.area.height() + 0.5 {
            let top = ((self.area.center().y - size.y / 2.0) * self.ppp).round() / self.ppp;
            self.full = Rect::from_min_size(pos2(self.full.left(), top), size);
        }
        self
    }

    /// 今の拡大（1.0＝100%）。
    pub fn scale(&self) -> f32 {
        self.ideal_long / self.native
    }

    /// 欄に見えている画像の四角。
    pub fn visible(&self) -> Rect {
        self.full.intersect(self.area)
    }

    /// `visible` に貼る、画像の中の範囲（0..1）。
    pub fn uv(&self) -> Rect {
        let v = self.visible();
        let to = |p: Pos2| pos2((p.x - self.full.left()) / self.full.width().max(1.0), (p.y - self.full.top()) / self.full.height().max(1.0));
        Rect::from_min_max(to(v.min), to(v.max))
    }

    /// 全体が欄に収まらない（動かして見る所がある）。
    pub fn overflows(&self) -> bool {
        self.full.width() > self.area.width() + 0.5 || self.full.height() > self.area.height() + 0.5
    }

    /// 欄の中の点 → 相手の画面の位置（0..1）。画像の外（余白・欄の外）は None。
    pub fn to_remote(&self, p: Pos2) -> Option<Pos2> {
        let v = self.visible();
        if !(v.width() > 0.0 && v.height() > 0.0 && p.x >= v.left() && p.x < v.right() && p.y >= v.top() && p.y < v.bottom()) {
            return None;
        }
        Some(pos2(((p.x - self.full.left()) / self.full.width()).clamp(0.0, 1.0), ((p.y - self.full.top()) / self.full.height()).clamp(0.0, 1.0)))
    }

    /// 欄の中の点 → 届いた画像（`size`＝幅・高さ・`covers`＝画像に写っている所＝全体の 0..1）の上の画素。
    /// サーバーの `tap <番号> <x> <y>` が指す位置（次の段の操作が使う）。画像に写っていない所は None。
    pub fn picture_px(&self, p: Pos2, size: [u32; 2], covers: Rect) -> Option<[u32; 2]> {
        let u = self.to_remote(p)?;
        let at = |u: f32, from: f32, len: f32, n: u32| {
            let v = (u - from) / len.max(1.0e-6);
            (-1.0e-4..=1.0001).contains(&v).then(|| ((v * n as f32).floor().max(0.0) as u32).min(n.saturating_sub(1)))
        };
        Some([at(u.x, covers.left(), covers.width(), size[0])?, at(u.y, covers.top(), covers.height(), size[1])?])
    }

    /// 全体の中の範囲 `covers`（0..1）を置く四角（点）。
    pub fn part(&self, covers: Rect) -> Rect {
        let at = |u: Pos2| pos2(self.full.left() + u.x * self.full.width(), self.full.top() + u.y * self.full.height());
        Rect::from_min_max(at(covers.min), at(covers.max))
    }

    /// `part` に置く画像（`size`）を描く四角: ほぼ同じ大きさなら 1:1 にして画素の格子にそろえる。
    pub fn part_snapped(&self, covers: Rect, size: [usize; 2]) -> Rect {
        let r = self.part(covers);
        let ppp = self.ppp;
        let near = |len: f32, n: usize| (len * ppp - n as f32).abs() <= SNAP_PX;
        if near(r.width(), size[0]) && near(r.height(), size[1]) {
            let grid = |v: f32| (v * ppp).round() / ppp;
            Rect::from_min_size(pos2(grid(r.left()), grid(r.top())), vec2(size[0] as f32 / ppp, size[1] as f32 / ppp))
        } else {
            r
        }
    }

    /// 見えている所に周りを `margin`（見えている大きさに対する割合）足した範囲（全体の 0..1）。
    pub fn wanted_part(&self, margin: f32) -> Rect {
        let v = self.uv();
        let m = v.size() * margin;
        v.expand2(m).intersect(Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)))
    }

    /// 動画で頼む範囲（全体を `unit` とした x,y,w,h）。周りに `margin` を足した大きさは拡大の段だけで決まり、動かしても替わらない
    /// （画面の端では切り詰めずに内へ寄せる）。大きさが替わるとサーバーは作り手を開き直す（数百 ms 止まる）。
    pub fn steady_part(&self, margin: f32, unit: u16) -> [u16; 4] {
        let (seen, full, all) = (self.visible(), self.full.size(), f32::from(unit));
        let span = |shown: f32, whole: f32, from: f32| {
            let part = shown.max(0.0) / whole.max(1.0);
            // 8 の倍数へ切り上げる（小数の揺れで 1 段違わない）
            let len = ((part * (1.0 + 2.0 * margin) * all / 8.0).ceil() * 8.0).clamp(1.0, all);
            let at = ((from / whole.max(1.0) + part / 2.0) * all - len / 2.0).floor().clamp(0.0, all - len);
            (at as u16, len as u16)
        };
        let (x, w) = span(seen.width(), full.x, seen.left() - self.full.left());
        let (y, h) = span(seen.height(), full.y, seen.top() - self.full.top());
        [x, y, w, h]
    }

    /// この置き方で欲しい、画面全体の画像の長い辺（画素）。
    pub fn asked_long(&self) -> u32 {
        self.ideal_long.round().max(0.0) as u32
    }

    /// 欄の真ん中に来ている点（収まる向きは 0.5）。
    pub fn center(&self) -> Pos2 {
        let axis = |over: bool, at: f32, from: f32, len: f32| if over { (at - from) / len } else { 0.5 };
        pos2(
            axis(self.full.width() > self.area.width() + 0.5, self.area.center().x, self.full.left(), self.full.width()),
            axis(self.full.height() > self.area.height() + 0.5, self.area.center().y, self.full.top(), self.full.height()),
        )
    }

    fn with(&self, view: View) -> Layout {
        Layout::new(self.area, self.aspect, self.ppp, self.native as u32, view, self.picture).vertically_centered(self.middle)
    }

    /// 段を `factor` 倍した先（100% と「全体」を跨ぐ時は、いったんそこで止まる）。
    pub fn stepped(&self, factor: f32) -> Zoom {
        let now = self.scale();
        let fit = self.fit_scale;
        // 上限は今の段を下回らない（相手の大きさが分かり直して 400% を越えた時に「＋」で縮まない）
        let s = (now * factor).clamp(fit.min(1.0).min(now), ZOOM_MAX.max(fit).max(now));
        let crosses = |m: f32| (now < m * (1.0 - EPS) && s > m * (1.0 + EPS)) || (now > m * (1.0 + EPS) && s < m * (1.0 - EPS));
        let near = |a: f32, b: f32| (a - b).abs() <= b * EPS;
        if crosses(1.0) && !near(fit, 1.0) {
            Zoom::Scale(1.0)
        } else if near(s, fit) || crosses(fit) {
            Zoom::Fit
        } else {
            Zoom::Scale(s)
        }
    }

    /// 拡大の段を替える。`anchor`（欄の中の点）の下の相手の位置は動かさない。
    pub fn zoom_to(&self, zoom: Zoom, anchor: Pos2) -> View {
        let anchor = anchor.clamp(self.visible().min, self.visible().max);
        let u = pos2(
            ((anchor.x - self.full.left()) / self.full.width().max(1.0)).clamp(0.0, 1.0),
            ((anchor.y - self.full.top()) / self.full.height().max(1.0)).clamp(0.0, 1.0),
        );
        let size = self.with(View { zoom, center: pos2(0.5, 0.5) }).full.size();
        let center = pos2(u.x + (self.area.center().x - anchor.x) / size.x.max(1.0), u.y + (self.area.center().y - anchor.y) / size.y.max(1.0));
        let view = View { zoom, center };
        View { center: self.with(view).center(), ..view }
    }

    /// ボタンで段を替える: 今見えている画像の真ん中にある点を、欄の真ん中にする。
    pub fn zoom_centered(&self, zoom: Zoom) -> View {
        let c = self.visible().center();
        let at = |p: f32, from: f32, len: f32| ((p - from) / len.max(1.0)).clamp(0.0, 1.0);
        let view = View { zoom, center: pos2(at(c.x, self.full.left(), self.full.width()), at(c.y, self.full.top(), self.full.height())) };
        View { center: self.with(view).center(), ..view }
    }

    /// 見る所を `delta`（点・指やマウスを引いた向き＝画像が付いて来る）だけ動かす。
    pub fn pan(&self, view: View, delta: Vec2) -> View {
        let c = self.center();
        let moved = View { zoom: view.zoom, center: pos2(c.x - delta.x / self.full.width().max(1.0), c.y - delta.y / self.full.height().max(1.0)) };
        View { center: self.with(moved).center(), ..moved }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area() -> Rect {
        Rect::from_min_size(pos2(100.0, 50.0), vec2(600.0, 800.0))
    }

    const LAND: f32 = 16.0 / 9.0;
    const PORT: f32 = 2560.0 / 2880.0;

    fn fit(aspect: f32, ppp: f32) -> Layout {
        Layout::new(area(), aspect, ppp, 2560, View::default(), None)
    }

    fn close(a: Pos2, b: Pos2) -> bool {
        (a.x - b.x).abs() < 0.003 && (a.y - b.y).abs() < 0.003
    }

    #[test]
    fn fit_keeps_the_shape_top_aligned_and_maps_points_to_the_remote_screen() {
        let l = fit(LAND, 1.0);
        assert_eq!((l.full.left(), l.full.top(), l.full.width()), (100.0, 50.0, 600.0));
        assert!((l.full.height() - 337.5).abs() < 0.01 && !l.overflows());
        assert!(close(l.to_remote(l.full.center()).unwrap(), pos2(0.5, 0.5)));
        assert!(close(l.to_remote(pos2(100.0, 50.0)).unwrap(), pos2(0.0, 0.0)));
        // 余白（画像の下）・欄の外は指さない
        for p in [pos2(300.0, 500.0), pos2(90.0, 60.0), pos2(300.0, 40.0), pos2(700.0, 60.0)] {
            assert_eq!(l.to_remote(p), None, "{p:?}");
        }
        // 縦長は高さいっぱい・左右は真ん中（余白は指さない）
        let p = fit(PORT, 1.0);
        assert!((p.full.height() - 800.0).abs() < 0.01 || (p.full.width() - 600.0).abs() < 0.01);
        assert!((p.full.center().x - 400.0).abs() < 0.6);
        assert!(close(p.to_remote(p.full.center()).unwrap(), pos2(0.5, 0.5)));
        let narrow = Layout::new(Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 500.0)), PORT, 1.0, 2560, View::default(), None);
        assert_eq!(narrow.to_remote(pos2(10.0, 100.0)), None, "左右の余白");
    }

    #[test]
    fn picture_pixels_follow_the_display_scale_100_125_150() {
        for ppp in [1.0, 1.25, 1.5] {
            let l = fit(LAND, ppp);
            assert_eq!(l.asked_long(), (600.0 * ppp).round() as u32, "ppp={ppp}");
            let mid = l.full.center();
            let all = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
            assert_eq!(l.picture_px(mid, [1000, 562], all), Some([500, 281]), "ppp={ppp}");
            let last = l.full.right_bottom() - vec2(0.01, 0.01);
            assert_eq!(l.picture_px(last, [1000, 562], all), Some([999, 561]), "ppp={ppp}");
            // 右下の 4 分の 1 だけの画像: その中の位置・外は指さない
            let quarter = Rect::from_min_max(pos2(0.5, 0.5), pos2(1.0, 1.0));
            assert_eq!(l.picture_px(l.full.min + l.full.size() * 0.75, [200, 100], quarter), Some([100, 50]));
            assert_eq!(l.picture_px(l.full.min + l.full.size() * 0.25, [200, 100], quarter), None);
            assert_eq!(l.part(quarter).min, l.full.center());
        }
    }

    #[test]
    fn a_picture_of_the_asked_size_is_drawn_one_to_one_on_the_pixel_grid() {
        for ppp in [1.0, 1.25, 1.5] {
            let ask = fit(LAND, ppp).asked_long();
            let h = (ask as f32 / LAND).round() as usize;
            let l = Layout::new(area(), LAND, ppp, 2560, View::default(), Some([ask as usize, h]));
            assert_eq!((l.full.width() * ppp).round() as u32, ask, "ppp={ppp}");
            assert_eq!((l.full.height() * ppp).round() as usize, h);
            for v in [l.full.left() * ppp, l.full.top() * ppp] {
                assert!((v - v.round()).abs() < 1e-3, "画素の格子: {v}");
            }
        }
        // 大きく違う画像（言い直す前の古い画像）は欄に合わせて伸び縮み
        let l = Layout::new(area(), LAND, 1.0, 2560, View::default(), Some([320, 180]));
        assert_eq!(l.full.width(), 600.0);
    }

    #[test]
    fn zoom_steps_go_through_100_percent_and_back_to_fit_and_stop_at_400() {
        let mut view = View::default();
        let mut seen = vec![];
        for _ in 0..30 {
            let l = Layout::new(area(), LAND, 1.0, 2560, view, None);
            view = l.zoom_to(l.stepped(ZOOM_STEP), area().center());
            seen.push(view.zoom);
        }
        assert!(seen.contains(&Zoom::Scale(1.0)), "100% で 1 回止まる: {seen:?}");
        assert_eq!(view.zoom, Zoom::Scale(ZOOM_MAX));
        for _ in 0..30 {
            let l = Layout::new(area(), LAND, 1.0, 2560, view, None);
            view = l.zoom_to(l.stepped(1.0 / ZOOM_STEP), area().center());
        }
        assert_eq!((view.zoom, view.center), (Zoom::Fit, pos2(0.5, 0.5)));
        // 画面が欄より小さい（全体が拡大になる）時は、100% まで縮められる
        let small = |view| Layout::new(area(), LAND, 1.0, 400, view, None);
        let l = small(View::default());
        assert!(l.scale() > 1.0);
        assert_eq!(l.stepped(1.0 / ZOOM_STEP), Zoom::Scale(1.2), "1.5 倍から 1 段");
        let l = small(View { zoom: Zoom::Scale(1.2), center: pos2(0.5, 0.5) });
        assert_eq!(l.stepped(1.0 / ZOOM_STEP), Zoom::Scale(1.0));
        assert_eq!(l.stepped(ZOOM_STEP), Zoom::Fit);
    }

    #[test]
    fn zooming_keeps_the_point_under_the_cursor_and_panning_stops_at_the_edges() {
        for aspect in [LAND, PORT] {
            let l = fit(aspect, 1.25);
            let at = l.full.min + l.full.size() * vec2(0.6, 0.55);
            let before = l.to_remote(at).unwrap();
            let view = l.zoom_to(Zoom::Scale(2.0), at);
            let z = Layout::new(area(), aspect, 1.25, 2560, view, None);
            assert!(z.overflows());
            assert!(close(z.to_remote(at).unwrap(), before), "{aspect}: {:?} != {before:?}", z.to_remote(at));
            // 画像が指に付いて来る: 右下へ引くと、左上の方が見える
            let moved = z.pan(view, vec2(100.0, 60.0));
            assert!(moved.center.x < view.center.x && moved.center.y < view.center.y);
            // 端を越えない（余白が出ない）
            let far = z.pan(view, vec2(1.0e6, 1.0e6));
            let f = Layout::new(area(), aspect, 1.25, 2560, far, None);
            assert_eq!(f.to_remote(area().min + vec2(0.5, 0.5)).map(|p| p.x < 0.01 && p.y < 0.01), Some(true));
            assert!(f.visible().width() >= area().width() - 1.0);
        }
    }

    #[test]
    fn learning_the_real_size_keeps_what_is_on_screen_but_100_percent_stays_100() {
        let view = |s| View { zoom: Zoom::Scale(s), center: pos2(0.5, 0.5) };
        let shown = |v: View, native| Layout::new(area(), LAND, 1.0, native, v, None).full.width();
        let v = view(0.6).rebased(2560, 1280);
        assert!((shown(v, 1280) - shown(view(0.6), 2560)).abs() < 1.0);
        assert_eq!(view(1.0).rebased(2560, 1280).zoom, Zoom::Scale(1.0));
        assert_eq!(View::default().rebased(2560, 1280), View::default());
        // 400% を越えた所からの「＋」は縮めない・「－」は 1 段戻る
        let big = Layout::new(area(), LAND, 1.0, 1280, view(8.0), None);
        assert_eq!(big.stepped(ZOOM_STEP), Zoom::Scale(8.0));
        assert_eq!(big.stepped(1.0 / ZOOM_STEP), Zoom::Scale(6.4));
    }

    #[test]
    fn a_button_zooms_around_the_middle_of_what_is_seen_not_of_the_panel() {
        // 画像は欄の上に詰めて出る＝欄の真ん中は画像の下の方。ボタンの拡大は画像の真ん中を見せる
        let l = fit(LAND, 1.0);
        let view = l.zoom_centered(Zoom::Scale(1.0));
        assert!(close(view.center, pos2(0.5, 0.5)), "{:?}", view.center);
        let z = Layout::new(area(), LAND, 1.0, 2560, view, None);
        assert!(close(z.center(), pos2(0.5, 0.5)));
    }

    #[test]
    fn a_window_puts_the_picture_in_the_middle_and_points_still_map_from_the_same_place() {
        for ppp in [1.0, 1.25, 1.5] {
            let l = fit(LAND, ppp).vertically_centered(true);
            assert!((l.full.center().y - area().center().y).abs() < 1.0 && (l.full.center().x - area().center().x).abs() < 1.0, "{:?}", l.full);
            assert!(close(l.to_remote(l.full.center()).unwrap(), pos2(0.5, 0.5)));
            assert_eq!(l.to_remote(pos2(300.0, area().top() + 5.0)), None, "上の余白は指さない");
            // 拡大の置き直しも同じ置き方（収まる向きは真ん中のまま）
            let z = l.with(l.zoom_to(Zoom::Scale(0.3), l.full.center()));
            assert!((z.full.center().y - area().center().y).abs() < 1.0, "{:?}", z.full);
        }
        assert_eq!(fit(LAND, 1.0).vertically_centered(false).full, fit(LAND, 1.0).full, "欄は上に詰めたまま");
    }

    #[test]
    fn the_visible_part_and_its_texture_range_match() {
        let l = fit(LAND, 1.0);
        let view = l.zoom_to(Zoom::Scale(1.0), area().center());
        let z = Layout::new(area(), LAND, 1.0, 2560, view, None);
        let (v, uv) = (z.visible(), z.uv());
        assert!(area().expand(0.6).contains_rect(v));
        assert!((uv.width() - v.width() / z.full.width()).abs() < 1e-4 && uv.min.x >= 0.0 && uv.max.x <= 1.0001);
        assert_eq!(z.asked_long(), 2560);
    }

    #[test]
    fn the_range_asked_for_video_keeps_its_size_while_the_view_moves() {
        const UNIT: u16 = 10000;
        for (zoom, ppp) in [(1.0, 1.0), (1.0, 1.25), (1.7, 1.0), (4.0, 1.5)] {
            let mut sizes = Vec::new();
            for step in 0..=40 {
                let c = step as f32 / 40.0;
                let view = View { zoom: Zoom::Scale(zoom), center: pos2(c, 1.0 - c) };
                let l = Layout::new(area(), PORT, ppp, 2880, view, None);
                assert!(l.overflows());
                let [x, y, w, h] = l.steady_part(0.1, UNIT);
                assert!(x + w <= UNIT && y + h <= UNIT && w > 0 && h > 0, "{x},{y},{w},{h}");
                // 見えている所は全部入る
                let v = l.uv();
                let (u, slack) = (f32::from(UNIT), 2.0);
                assert!(f32::from(x) <= v.min.x * u + slack && f32::from(x + w) + slack >= v.max.x * u, "{zoom} {c}: {x}+{w} {v:?}");
                assert!(f32::from(y) <= v.min.y * u + slack && f32::from(y + h) + slack >= v.max.y * u, "{zoom} {c}: {y}+{h} {v:?}");
                sizes.push((w, h));
            }
            sizes.dedup();
            assert_eq!(sizes.len(), 1, "{zoom} {ppp}: 端まで動かしても大きさは同じ {sizes:?}");
        }
    }
}
