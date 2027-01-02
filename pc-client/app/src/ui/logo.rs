//! 各社の AI のロゴ（約束の 11）: 一覧の行・状態欄の使用量・会話の頭で「どの AI か」を字の代わりの小さな画像で出す。乗せると名前（読み上げの名前も同じ）。
//!
//! - `build.rs` が入れた画像（`tact-icon/logos/`・どの組みでも同じ）。
//! - 画像が無い／読めない時: 会社ごとの色の丸に頭文字。
//! - ロゴを持たない種類（ローカル・知らない AI）は何も描かない＝呼ぶ側が今までの短い字を出す。
//!
//! 画像は出す大きさ（実のピクセル）へ縮めてから貼る（縮めずに貼るとふちが荒れる）。大きさと拡大率ごとに 1 回だけ作って覚える。

use super::skin::Skin;
use crate::bridge::pc::kind_of_ai;
use crate::model::AiKind;
use eframe::egui::{self, Color32, Rect, Sense, TextureHandle, TextureOptions, pos2, vec2};

/// `build.rs` が書く画像の表の 1 行: (名前, 色の付いた画像の PNG, 本文の色で塗る単色の所の PNG)。
type Art = (&'static str, Option<&'static [u8]>, Option<&'static [u8]>);
include!(concat!(env!("OUT_DIR"), "/logos.rs"));

/// ロゴの大きさの下限と上限（点）。字の行の高さに合わせる。
const MIN: f32 = 16.0;
const MAX: f32 = 20.0;

/// 字の行の高さ `line_h` に合わせたロゴの大きさ（点）。
pub fn size_for(line_h: f32) -> f32 {
    line_h.clamp(MIN, MAX)
}

/// 会社ごとの画像の名前と、画像が無い時の丸（色・頭文字）。
#[derive(Debug, PartialEq, Eq)]
pub struct Brand {
    /// 画像の名前（`build.rs` の `LOGO_NAMES`）とサーバーの CLI の種類。
    pub key: &'static str,
    kind: &'static str,
    /// 丸の中の字。
    pub letters: &'static str,
    /// 丸の色（None＝本文の色＝黒い会社の物。暗い画面でも見える）。
    circle: Option<[u8; 3]>,
}

const fn brand_of(key: &'static str, kind: &'static str, letters: &'static str, circle: Option<[u8; 3]>) -> Brand {
    Brand { key, kind, letters, circle }
}

static BRANDS: [Brand; 9] = [
    brand_of("claude", "ccli", "C", Some([0xD9, 0x77, 0x57])),
    brand_of("codex", "xcli", "X", None),
    brand_of("gemini", "gemcli", "G", Some([0x31, 0x86, 0xFF])),
    brand_of("antigravity", "gcli", "A", Some([0x7C, 0x4D, 0xC4])),
    brand_of("cursor", "curcli", "Cu", None),
    brand_of("qwen", "qwencli", "Q", Some([0x08, 0x2D, 0xFF])),
    brand_of("opencode", "opencli", "O", Some([0x6B, 0x6B, 0x70])),
    brand_of("goose", "goosecli", "Go", Some([0x8A, 0x5A, 0x2B])),
    brand_of("kimi", "kimicli", "K", Some([0x17, 0x83, 0xFF])),
];

/// この AI のロゴ（持たない種類は None）。サーバーの表の名前（「Qwen Code」等）は CLI の種類に直して引く。
pub fn brand(ai: &AiKind) -> Option<&'static Brand> {
    let kind = match ai {
        AiKind::Local => return None,
        AiKind::Other(s) => kind_of_ai(ai).unwrap_or_else(|| s.clone()),
        _ => kind_of_ai(ai)?,
    };
    BRANDS.iter().find(|b| b.kind == kind)
}

/// 使用量の持ち主の名前（「Claude」「Codex」「Antigravity」・サーバーの表の AI の名前）→ AI。
pub(super) fn ai_of_usage(name: &str) -> AiKind {
    match name {
        "Claude" => AiKind::Claude,
        "Codex" => AiKind::Codex,
        "Antigravity" => AiKind::Antigravity,
        other => AiKind::Other(other.to_owned()),
    }
}

/// ロゴを 1 つ置く（`size` 点の正方形）。乗せると名前・読み上げの名前も同じ。`mono` は色の付いた地（タイトルバー・選んだ行）の上で
/// 形を 1 色で塗る時の色（None＝画像の色のまま）。ロゴを持たない種類は何も置かず None。
pub(super) fn show(ui: &mut egui::Ui, skin: &Skin, ai: &AiKind, size: f32, mono: Option<Color32>) -> Option<egui::Response> {
    let brand = brand(ai)?;
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    // 巻いて隠れた所（一覧の下の行など）は、描かず・読み上げにも出さない
    if !ui.is_rect_visible(rect) {
        return Some(resp);
    }
    if !paint_art(ui, skin, brand, rect, mono) {
        skin.paint_logo_circle(ui.painter(), rect, brand.circle, brand.letters, mono);
    }
    let name = ai.label().to_owned();
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, &name));
    Some(resp.on_hover_text(name))
}

/// 画像を貼る。画像が無い・読めない時は false（丸で出す）。
fn paint_art(ui: &egui::Ui, skin: &Skin, brand: &Brand, rect: Rect, mono: Option<Color32>) -> bool {
    let Some((_, color, ink)) = ART.iter().find(|a| a.0 == brand.key) else { return false };
    let ppp = ui.ctx().pixels_per_point();
    let px = (rect.width() * ppp).round().max(1.0) as u32;
    // 実のピクセルの境に揃える（半端な位置だとぼやける）
    let min = pos2((rect.left() * ppp).round() / ppp, (rect.top() * ppp).round() / ppp);
    let at = Rect::from_min_size(min, vec2(px as f32 / ppp, px as f32 / ppp));
    let layers = [(color, false, None), (ink, true, Some(skin.text_main))];
    let mut drawn = false;
    for (bytes, is_ink, tint) in layers {
        let Some(bytes) = bytes else { continue };
        let Some(tex) = texture(ui.ctx(), brand.key, bytes, is_ink, px, mono.is_some()) else { return false };
        skin.paint_logo_picture(ui.painter(), tex.id(), at, mono.or(tint));
        drawn = true;
    }
    drawn
}

/// PNG を `px` 角に縮めた画像にする（色は透明度を掛けた形で縮める＝ふちが黒くならない）。`silhouette` は形だけを白にする（後で 1 色に塗る）。
fn scaled(bytes: &[u8], px: u32, silhouette: bool) -> Option<egui::ColorImage> {
    let mut img = image::load_from_memory_with_format(bytes, image::ImageFormat::Png).ok()?.to_rgba8();
    for p in img.pixels_mut() {
        let a = u16::from(p[3]);
        for i in 0..3 {
            p[i] = if silhouette { p[3] } else { ((u16::from(p[i]) * a + 127) / 255) as u8 };
        }
    }
    let small = image::imageops::resize(&img, px, px, image::imageops::FilterType::Triangle);
    Some(egui::ColorImage::from_rgba_premultiplied([px as usize, px as usize], small.as_raw()))
}

fn texture(ctx: &egui::Context, key: &'static str, bytes: &'static [u8], ink: bool, px: u32, silhouette: bool) -> Option<TextureHandle> {
    let id = egui::Id::NULL.with(("tact-logo", key, ink, px, silhouette));
    if let Some(t) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
        return Some(t);
    }
    let t = ctx.load_texture(format!("logo-{key}"), scaled(bytes, px, silhouette)?, TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    Some(t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::skin_data::SkinCatalog;
    use egui_kittest::{Harness, SnapshotOptions, kittest::Queryable};

    /// ロゴを持つ 9 社（サーバーの種類の字のまま・名前を覚えていなくても引ける）。
    fn all() -> Vec<AiKind> {
        let other = |k: &str| AiKind::Other(k.to_owned());
        vec![AiKind::Claude, AiKind::Codex, other("gemcli"), AiKind::Antigravity, other("curcli"), other("qwencli"), other("opencli"), other("goosecli"), other("kimicli")]
    }

    #[test]
    fn every_company_has_a_mark_and_an_unknown_ai_has_none() {
        let keys: Vec<&str> = all().iter().filter_map(brand).map(|b| b.key).collect();
        assert_eq!(keys, ["claude", "codex", "gemini", "antigravity", "cursor", "qwen", "opencode", "goose", "kimi"]);
        assert!(brand(&AiKind::Local).is_none());
        assert!(brand(&AiKind::Other("試験の知らない AI".into())).is_none());
        assert_eq!(brand(&ai_of_usage("Antigravity")).map(|b| b.key), Some("antigravity"));
        assert_eq!((size_for(12.0), size_for(18.0), size_for(40.0)), (16.0, 18.0, 20.0));
    }

    /// 自分用のビルド: 9 社とも画像があって読める。
    #[test]
    fn the_private_build_carries_a_readable_picture_for_every_company() {
        for b in &BRANDS {
            let (_, color, ink) = ART.iter().find(|a| a.0 == b.key).unwrap_or_else(|| panic!("{} の絵が無い", b.key));
            assert!(color.is_some() || ink.is_some(), "{}", b.key);
            for bytes in [color, ink].into_iter().flatten() {
                assert_eq!(scaled(bytes, 18, false).expect(b.key).size(), [18, 18]);
            }
        }
    }

    #[test]
    fn an_unreadable_picture_is_refused_so_the_circle_is_used() {
        assert!(scaled(b"not a png", 18, false).is_none());
    }

    /// 写真: 9 社を和紙の明るい画面・暗い画面・色の付いた地（1 色で塗る）に並べる。自分用は画像・公開版は色の丸（組みごとに別の写真）。
    #[test]
    fn snapshot_all_marks() {
        let cat = SkinCatalog::builtin();
        let washi = |dark| cat.get(&crate::ui::SkinId::new("washi"), dark);
        let skins = [washi(false), washi(true)];
        let mut h = Harness::builder().with_size([300.0, 120.0]).wgpu().build_ui(move |ui| {
            let full = ui.content_rect();
            let row = |i: usize| Rect::from_min_size(pos2(full.left(), full.top() + 40.0 * i as f32), vec2(full.width(), 40.0));
            for (i, (skin, fill, mono)) in [(&skins[0], skins[0].bg_base, None), (&skins[1], skins[1].bg_base, None), (&skins[0], skins[0].bg_title, Some(skins[0].title_fg))].into_iter().enumerate() {
                ui.painter().rect_filled(row(i), 0.0, fill);
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(row(i).shrink2(vec2(8.0, 0.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
                for ai in all() {
                    assert!(show(&mut child, skin, &ai, 20.0, mono).is_some());
                }
            }
        });
        h.run();
        assert_eq!(h.query_all_by_label("Claude").count(), 3, "読み上げの名前");
        if cfg!(flavor = "public") {
            return; // 見本の写真は公開の写しに入れない（tact-public/export.sh）
        }
        h.snapshot_options("logos_screen", &SnapshotOptions::new().threshold(2.0).max_failed_pixels(20));
    }
}
