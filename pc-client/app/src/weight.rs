//! 字の太さの段。0＝標準（Regular）〜 `MAX`＝いちばん太い。
//!
//! - 段 0〜2 は標準の字、段 3〜5 は書体に太い字（Klee One は SemiBold・Windows の太字）があればそれ（`bold_face`）。
//! - 各段の間は、同じ字を横に物理 1 ピクセルずらして、うすく重ね描きして太く見せる（`overdraw_alpha`＝重ねる字の濃さ）。
//!   egui は字を物理ピクセルの格子に置くので、0.25〜0.5 ピクセルのずらしは丸められて効かない＝ずらしは 1 ピクセル・濃さで段をつくる。
//! - 重ね描きは、描き終わった図形（`Shape::Text`）に全部の字へ 1 か所で当てる（`apply`）。等幅（コード・ターミナル）の字は太くしない。

use eframe::egui::{self, Shape, epaint::text::FontFamily, layers::ShapeIdx};

/// いちばん太い段。
pub const MAX: u32 = 5;

/// 段 → 書体に太い字を使うか。
pub fn bold_face(level: u32) -> bool {
    level >= 3
}

/// 段 → 重ねる字の濃さ（0＝重ねない）。
pub fn overdraw_alpha(level: u32) -> f32 {
    match level {
        1 | 4 => 0.30,
        2 | 5 => 0.60,
        _ => 0.0,
    }
}

/// 字の列が、ほとんど等幅（コード・ターミナル）か。等幅は太くしない（混ざる時は字数の多い方）。
fn mostly_monospace(g: &egui::Galley) -> bool {
    let (mut mono, mut all) = (0usize, 0usize);
    for s in &g.job.sections {
        let n = s.byte_range.end.0.saturating_sub(s.byte_range.start.0);
        all += n;
        if s.format.font_id.family == FontFamily::Monospace {
            mono += n;
        }
    }
    all > 0 && mono * 2 > all
}

/// 図形 1 つ（と、入れ子の図形）の字に、右へ `dx` 点ずらした薄い写しを重ねる。
fn embolden(shape: &mut Shape, dx: f32, alpha: f32) {
    match shape {
        Shape::Text(ts) if ts.angle == 0.0 && !mostly_monospace(&ts.galley) => {
            let mut dup = ts.clone();
            dup.pos.x += dx;
            dup.opacity_factor *= alpha;
            let orig = std::mem::replace(shape, Shape::Noop);
            *shape = Shape::Vec(vec![orig, Shape::Text(dup)]);
        }
        Shape::Vec(v) => {
            for s in v {
                embolden(s, dx, alpha);
            }
        }
        _ => {}
    }
}

/// いま描いているウィンドウ（viewport）の描き終わった図形の字に、段に応じた重ね描きを当てる（毎フレームの終わりに 1 回）。段 0・3 は何もしない。
pub fn apply(ctx: &egui::Context, level: u32) {
    let alpha = overdraw_alpha(level);
    if alpha <= 0.0 {
        return;
    }
    let dx = 1.0 / ctx.pixels_per_point().max(0.5);
    let mut layers: Vec<egui::LayerId> = ctx.memory(|m| m.layer_ids().collect());
    layers.push(egui::LayerId::background());
    ctx.graphics_mut(|g| {
        for layer in layers {
            if let Some(list) = g.get_mut(layer) {
                for i in 0..list.next_idx().0 {
                    list.mutate_shape(ShapeIdx(i), |cs| embolden(&mut cs.shape, dx, alpha));
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_levels_split_into_a_regular_half_and_a_bold_half_each_with_three_overdraw_strengths() {
        let bold: Vec<bool> = (0..=MAX).map(bold_face).collect();
        assert_eq!(bold, [false, false, false, true, true, true]);
        let a: Vec<f32> = (0..=MAX).map(overdraw_alpha).collect();
        assert_eq!(a, [0.0, 0.30, 0.60, 0.0, 0.30, 0.60]);
    }

    #[test]
    fn proportional_text_gets_one_faint_copy_one_pixel_to_the_right_and_monospace_text_is_left_alone() {
        let ctx = egui::Context::default();
        let mut out = Vec::new();
        let mut full = ctx.run_ui(egui::RawInput::default(), |ui| {
            let p = ui.painter();
            let prop = p.layout_no_wrap("標準の字".to_owned(), egui::FontId::proportional(16.0), egui::Color32::BLACK);
            let mono = p.layout_no_wrap("let x = 1;".to_owned(), egui::FontId::monospace(14.0), egui::Color32::BLACK);
            let mut shapes = vec![Shape::galley(egui::pos2(10.0, 10.0), prop, egui::Color32::BLACK), Shape::galley(egui::pos2(10.0, 40.0), mono, egui::Color32::BLACK)];
            for s in &mut shapes {
                embolden(s, 1.0, 0.5);
            }
            out = shapes;
        });
        full.textures_delta.clear();
        match &out[0] {
            Shape::Vec(v) => {
                assert_eq!(v.len(), 2);
                let (Shape::Text(a), Shape::Text(b)) = (&v[0], &v[1]) else { panic!("字が 2 つ") };
                assert_eq!((a.pos.x, b.pos.x), (10.0, 11.0));
                assert_eq!((a.opacity_factor, b.opacity_factor), (1.0, 0.5));
            }
            other => panic!("重ねていない: {other:?}"),
        }
        assert!(matches!(out[1], Shape::Text(_)), "等幅はそのまま");
    }
}
