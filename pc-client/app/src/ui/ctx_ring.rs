//! 入力欄の下の行の右端（送信ボタンの真下）の「コンテキストの輪」: 使った割合ぶん塗る小さな輪と、真ん中の数字（％の字は無し）。押すと右のサイドバーの「詳細」を開け閉め。
//! 割合と色は下のステータスバーのコンテキストと同じ（`status::context_percent`・`Skin::context_color`＝藍・80% から黄・90% から赤・上限が推定なら灰色）。
//! 上限が分からなければ塗らずに使った量（`120k`・`1.2M`）・使った量がまだ分からなければ「–」。
//! 出さない: 右のサイドバーの行を送らない古いサーバーの PC・サーバーの表の `side` に `ctx` が無い AI・ローカル（使用量が無い）。

use super::skin::{CONTEXT_FULL_AT, Skin, usage_level_at};
use super::{SideTab, UiState};
use crate::model::{AiKind, Model, Session};
use eframe::egui::{self, FontId, Sense, Stroke, WidgetInfo};
use pc_core::i18n::{t, tf};
use std::f32::consts::{FRAC_PI_2, TAU};
use std::sync::Arc;

/// 輪の線の太さ（点）。量だけの輪は塗らない＝細くして字の場所を空ける。
const STROKE: f32 = 2.5;
const STROKE_AMOUNT: f32 = 1.0;
/// 輪の中の字の大きさ（小さい字に対する割合）と、下限（点）。輪は行の高さに合わせる＝収まらない字（`100`・`999k` 等）は小さくする。
const FONT: f32 = 0.8;
const FONT_MIN: f32 = 8.0;
/// 大きい字の時の線の太さ（点）。
const STROKE_BIG: f32 = 2.0;

/// 輪の中身。
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Ring {
    /// 使った割合（0〜100・四捨五入）と、上限が推定（灰色）か。
    Percent { pct: f32, used: u64, window: u64, estimate: bool },
    /// 上限が分からない＝使った量だけ。
    Amount(u64),
    /// 使った量がまだ分からない（始まったばかり・圧縮の直後）。
    Unknown,
}

/// この会話の輪（出さない会話は None）。
pub(super) fn ring_of(model: &Model, s: &Session) -> Option<Ring> {
    if s.ai == AiKind::Local || model.no_ctx_pcs.contains(&s.pc_id) {
        return None;
    }
    if super::side_of(model, Some(&s.id)).is_some_and(|side| !side.iter().any(|w| w == "ctx")) {
        return None;
    }
    Some(match model.detail(&s.id).and_then(|d| d.context) {
        Some(c) if c.used_known() => match (super::status::context_percent(&c), c.window) {
            (Some(pct), Some(window)) => Ring::Percent { pct, used: c.used, window, estimate: c.is_estimate() },
            _ => Ring::Amount(c.used),
        },
        _ => Ring::Unknown,
    })
}

/// 「850」「120k」「1.2M」「1M」。
pub(super) fn short_tokens(n: u64) -> String {
    if n < 1000 {
        n.to_string()
    } else if n < 999_500 {
        format!("{}k", (n + 500) / 1000)
    } else {
        let m = format!("{:.1}", n as f64 / 1_000_000.0);
        format!("{}M", m.strip_suffix(".0").unwrap_or(&m))
    }
}

/// 乗せた時の説明と読み上げの名前。
fn label_of(ring: &Ring) -> String {
    match ring {
        Ring::Percent { pct, used, window, estimate } => {
            let mut s = tf("ctxring.pct", &[("p", &format!("{pct:.0}")), ("used", &short_tokens(*used)), ("window", &short_tokens(*window))]);
            if *estimate {
                s = format!("{s}{}{}", t("common.dot_sep"), t("ctxring.est"));
            }
            s
        }
        Ring::Amount(used) => tf("ctxring.amount", &[("used", &short_tokens(*used))]),
        Ring::Unknown => t("ctxring.unknown").to_owned(),
    }
}

/// 描く前に測った物（下の行の選びが使える幅を決めるのに、先に幅が要る）。
pub(super) struct Measured {
    ring: Ring,
    galley: Arc<egui::Galley>,
    stroke: f32,
    /// 見える輪を押せる広さより内へ寄せる量（点）。
    inset: f32,
    /// 押せる広さの一辺（点）。
    pub side: f32,
}

/// 輪の大きさは下の行の高さ `side`（行は高くしない）。字は中に収まる大きさ（下限 `FONT_MIN`）。
/// 字を大きくしていて 2 桁の数字が普通の輪に入らない時は、輪を行の高さいっぱいまで広げて線を細くし、数字の場所を空ける。
pub(super) fn measure(ui: &egui::Ui, skin: &Skin, model: &Model, s: &Session, side: f32) -> Option<Measured> {
    let ring = ring_of(model, s)?;
    let small = egui::TextStyle::Small.resolve(ui.style());
    let mut size = (small.size * FONT).max(FONT_MIN);
    let widest = ui.painter().layout_no_wrap("00".to_owned(), FontId::new(size, small.family.clone()), skin.text_main).size().x.hypot(size * 0.55);
    let (inset, percent_stroke) = if widest <= side - 2.0 * RING_INSET - 2.0 * (STROKE + edge(skin)) { (RING_INSET, STROKE) } else { (0.0, STROKE_BIG) };
    let (text, stroke) = match &ring {
        Ring::Percent { pct, .. } => (format!("{pct:.0}"), percent_stroke),
        Ring::Amount(used) => (short_tokens(*used), STROKE_AMOUNT),
        Ring::Unknown => ("–".to_owned(), percent_stroke),
    };
    // 量の字（`999k` 等）は長い＝細い輪を行の高さいっぱいに広げて場所を空ける
    let inset = if matches!(ring, Ring::Amount(_)) { 0.0 } else { inset };
    let inner = side - 2.0 * inset - 2.0 * (stroke + edge(skin));
    loop {
        let galley = ui.painter().layout_no_wrap(text.clone(), FontId::new(size, small.family.clone()), skin.text_main);
        // 字の端（中央の高さの上下ぶん）まで、輪の内側の円に入るか
        if galley.size().x.hypot(size * 0.55) <= inner || size <= FONT_MIN {
            return Some(Measured { ring, galley, stroke, inset, side });
        }
        size = (size - 0.5).max(FONT_MIN);
    }
}

/// 普通の字の時に、見える輪を押せる広さより内へ寄せる量（点・下の行の選びの見える高さに近づける）。
const RING_INSET: f32 = 1.0;

/// 立体のスキンの縁の内側に輪を描くための寄せ（点）。
fn edge(skin: &Skin) -> f32 {
    if skin.bevel { 1.0 } else { 0.0 }
}

pub(super) fn show(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState, sid: &str, m: &Measured) {
    let fits = st.side_fits;
    let details = st.side_open && (st.side_tab_of(model, Some(sid)) == SideTab::Details || st.side_two && st.side_tab2_of(model, Some(sid)) == SideTab::Details);
    let on = fits && details;
    let label = label_of(&m.ring);
    let font_size = m.galley.job.sections.first().map_or(0.0, |s| s.format.font_id.size);
    st.ring_numbers.insert(sid.to_owned(), (font_size, m.galley.size().x, m.side - 2.0 * m.inset - 2.0 * (m.stroke + edge(skin))));
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(m.side, m.side), if fits { Sense::click() } else { Sense::hover() });
    resp.widget_info(|| WidgetInfo::selected(egui::Role::Button, fits, on, &label));
    if ui.is_rect_visible(rect) {
        let rect = rect.shrink(m.inset);
        let pressed = fits && resp.is_pointer_button_down_on();
        let p = ui.painter();
        skin.paint_tile(p, rect, fits, on, pressed, fits && resp.hovered());
        let center = rect.center();
        let radius = rect.height() / 2.0 - edge(skin) - m.stroke / 2.0;
        p.circle_stroke(center, radius, Stroke::new(m.stroke, skin.text_muted.gamma_multiply(0.28)));
        if let Ring::Percent { pct, estimate, .. } = m.ring {
            let color = if estimate { skin.text_muted } else { skin.context_color(usage_level_at(pct, CONTEXT_FULL_AT)) };
            arc(p, center, radius, pct / 100.0, Stroke::new(m.stroke, color));
        }
        p.galley(center - m.galley.size() / 2.0, m.galley.clone(), skin.text_main);
        if resp.has_focus() {
            p.rect_stroke(rect, egui::CornerRadius::same(skin.rounding), Stroke::new(2.0, skin.accent), egui::StrokeKind::Inside);
        }
    }
    let hover = if fits { label } else { format!("{label}\n{}", t("conv.side_narrow")) };
    let resp = if fits { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp };
    if resp.on_hover_text(hover).clicked() {
        if details {
            st.side_open = false;
        } else {
            // 上下に分けていて下側が「詳細」なら、上側の選びは変えない
            if !(st.side_two && st.tab2 == SideTab::Details) {
                st.tab = SideTab::Details;
            }
            st.side_open = true;
        }
    }
}

/// 12 時の位置から時計回りに `frac`（0〜1）の弧。
fn arc(p: &egui::Painter, center: egui::Pos2, radius: f32, frac: f32, stroke: Stroke) {
    if frac <= 0.0 {
        return;
    }
    if frac >= 1.0 {
        p.circle_stroke(center, radius, stroke);
        return;
    }
    let n = (frac * 64.0).ceil().max(2.0) as usize;
    let points = (0..=n).map(|i| center + radius * egui::Vec2::angled(-FRAC_PI_2 + TAU * frac * i as f32 / n as f32)).collect();
    p.add(egui::Shape::line(points, stroke));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_short() {
        for (n, want) in [(0, "0"), (999, "999"), (1000, "1k"), (120_499, "120k"), (420_000, "420k"), (999_499, "999k"), (999_500, "1M"), (1_000_000, "1M"), (1_240_000, "1.2M"), (12_000_000, "12M")] {
            assert_eq!(short_tokens(n), want, "{n}");
        }
    }
}
