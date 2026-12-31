//! 依存ゼロの軽量 Markdown 描画（見出し `#`〜`######`・箇条書き（3段まで入れ子）・番号付き・引用・区切り線・表・コード枠・太字・斜体・取り消し線・インラインコード・確認付きリンク）。
//! 長い本文は上限（`MAX_CHARS`・`MAX_LINES`）で切って「続きがあります」を出す（長い1行でも、1行の中は1パスで読む＝本文の長さに比例）。

use super::UiState;
use super::copy;
use super::skin::{Edge, Skin, body_line, small_line};
use eframe::egui::{self, RichText, Stroke, text::LayoutJob};
use pc_core::i18n::{t, tf};

/// 1つの本文を描く字数・行数の上限（越えた分は省いて、続きがある事を言う）。
const MAX_CHARS: usize = 30_000;
const MAX_LINES: usize = 800;

/// 上限で切った本文と、省いた字数（省かなければ 0）。行の途中では切らない（1行が上限より長い時だけ字の途中で切る）。
fn clip(body: &str) -> (&str, usize) {
    let mut end = body.len();
    let mut chars = 0;
    let mut lines = 0;
    let mut cut = false;
    for (i, c) in body.char_indices() {
        if chars >= MAX_CHARS || lines >= MAX_LINES {
            end = i;
            cut = true;
            break;
        }
        chars += 1;
        if c == '\n' {
            lines += 1;
        }
    }
    if !cut {
        return (body, 0);
    }
    // 後ろ半分に改行があれば、その行の頭まで戻す（行の途中で切らない）。1行が上限より長い時だけ字の切れ目で切る
    let head = &body[..end];
    let head = match head.rfind('\n') {
        Some(nl) if nl >= head.len() / 2 => &head[..nl],
        _ => head,
    };
    (head, body[head.len()..].chars().count())
}

/// Markdown 本文を読みやすく描く。リンクは押してもすぐ開かず `st.pending_link` へ積む。
pub(super) fn show(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, body: &str) {
    show_src(ui, skin, st, body, body);
}

/// コードの枠1つ（乗せると右上に「コードをコピー」）。`n` は本文の中で何番目の枠か（0 から）・`source` は元の本文全部
/// （畳んだ頭・上限で切った字を描いている時も、写すのは元の本文の n 番目の枠の全部）。
fn code_box(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, buf: &mut String, n: usize, source: &str) {
    if buf.is_empty() {
        return;
    }
    let text = std::mem::take(buf);
    let r = skin.show_framed(ui, skin.sunken_frame(), Edge::Sunken, |ui| {
        ui.set_width(ui.available_width());
        skin.mono_wrap(ui, text.trim_end_matches('\n'), skin.text_main);
    });
    let rect = r.response.rect;
    let id = ui.scope_id().with(("copy_code", n));
    copy::button(ui, skin, st, id, rect, rect.right_top() + egui::vec2(-4.0, 4.0), egui::Align2::RIGHT_TOP, t("md.copy_code"), || {
        pc_core::copy::code_blocks(source).into_iter().nth(n).unwrap_or_else(|| pc_core::copy::code(&text))
    });
    ui.add_space(skin.sp(4.0));
}

/// `show` の、写す元の本文（`source`）を別に渡せる版（畳んだ頭だけを描く時）。
pub(super) fn show_src(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, body: &str, source: &str) {
    let (body, omitted) = clip(body);
    let mut in_code = false;
    let mut code_buf = String::new();
    let mut code_n = 0;
    let mut flush_code = |ui: &mut egui::Ui, st: &mut UiState, buf: &mut String| {
        if !buf.is_empty() {
            code_box(ui, skin, st, buf, code_n, source);
            code_n += 1;
        }
    };

    let all: Vec<&str> = body.lines().collect();
    let mut table_n = 0;
    // 箇条書きの字下げの段（入れ子の見分け用）。箇条書きでない行が来たら空にする
    let mut list: Vec<usize> = Vec::new();
    let mut i = 0;
    while i < all.len() {
        let raw = all[i];
        let trimmed = raw.trim_start();
        i += 1;
        if trimmed.starts_with("```") {
            if in_code {
                flush_code(ui, st, &mut code_buf);
                in_code = false;
            } else {
                in_code = true;
            }
            continue;
        }
        if in_code {
            code_buf.push_str(raw);
            code_buf.push('\n');
            continue;
        }
        if trimmed.is_empty() {
            ui.add_space(skin.sp(2.0));
            continue;
        }
        // 返事の頭の区切り線（`| 🟦 **要約** 🟦 |` ＋ `|:---:|` の2行）は、表でなく色の付いた見出しの帯に。2行目は描かない。形に合わない表は今まで通り
        if let Some((square, summary)) = band_at(&all, i - 1) {
            i += 1;
            list.clear();
            ui.add_space(skin.sp(2.0));
            skin.separator_band(ui, square, summary);
            ui.add_space(skin.sp(4.0));
            continue;
        }
        // 表（`|` の行の次が区切り行 `|---|---|` の時だけ。区切りの無い `|` 行は今まで通り字）
        if trimmed.starts_with('|') {
            if let Some(t) = table_at(&all, i - 1) {
                i = i - 1 + t.used;
                list.clear();
                ui.add_space(skin.sp(2.0));
                table_block(ui, skin, st, table_n, &t);
                table_n += 1;
                ui.add_space(skin.sp(4.0));
                continue;
            }
        }
        if is_rule(trimmed) {
            list.clear();
            skin.separator(ui, Some(skin.sp(8.0)));
            continue;
        }
        if trimmed.starts_with('>') {
            list.clear();
            let mut quoted = vec![quote_text(trimmed)];
            while i < all.len() && all[i].trim_start().starts_with('>') {
                quoted.push(quote_text(all[i].trim_start()));
                i += 1;
            }
            quote_block(ui, skin, st, &quoted);
            continue;
        }
        if let Some((level, h)) = heading_of(trimmed) {
            list.clear();
            ui.add_space(skin.sp(if level <= 2 { 6.0 } else { 4.0 }));
            heading(ui, skin, h, level);
        } else if let Some((num, item)) = numbered_of(trimmed) {
            let level = list_level(&mut list, indent_of(raw));
            list_item(ui, skin, st, level, Marker::Number(num), item);
        } else if let Some(item) = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")) {
            let level = list_level(&mut list, indent_of(raw));
            list_item(ui, skin, st, level, Marker::Bullet, item);
        } else {
            list.clear();
            inline(ui, skin, st, trimmed);
        }
    }
    if in_code {
        flush_code(ui, st, &mut code_buf);
    }
    if omitted > 0 {
        ui.add_space(skin.sp(4.0));
        ui.label(RichText::new(tf("md.omitted", &[("omitted", &(omitted).to_string())])).small().color(skin.text_faint));
    }
}

/// 返事の頭の区切り線（帯）の1行目が `lines[at]`・2行目（`|:---:|`）が次の行なら、（四角・要約）。
fn band_at<'a>(lines: &[&'a str], at: usize) -> Option<(char, &'a str)> {
    let found = crate::model::separator_of(lines.get(at)?.trim())?;
    lines.get(at + 1).is_some_and(|n| n.trim() == crate::model::SEPARATOR_RULE).then_some(found)
}

// ---------------------------------------------------------------- 表

/// 表のマスの寄せ（区切り行の `:---` 左・`:---:` 中・`---:` 右）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Col {
    Left,
    Center,
    Right,
}

/// 表1つ（見出しの行・マスの寄せ・本文の行・元の本文で何行を使ったか）。どの行も列の数は同じ（足りないマスは空）。
#[derive(Debug, PartialEq)]
struct Table {
    cols: Vec<Col>,
    head: Vec<String>,
    rows: Vec<Vec<String>>,
    used: usize,
}

/// 表の1行 → マスの字（頭と尻の `|` を外し、`\|` はマスの中の `|`）。前後の空白は落とす。
fn cells(line: &str) -> Vec<String> {
    let mut s = line.trim();
    s = s.strip_prefix('|').unwrap_or(s);
    if !s.ends_with("\\|") {
        s = s.strip_suffix('|').unwrap_or(s);
    }
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&'|') => {
                cur.push('|');
                chars.next();
            }
            '|' => out.push(std::mem::take(&mut cur).trim().to_owned()),
            c => cur.push(c),
        }
    }
    out.push(cur.trim().to_owned());
    out
}

/// 区切り行（`|---|:---:|---:|`）ならマスごとの寄せ。`|` で始まり、どのマスも `-` が2つ以上（前後に `:` を付けてよい）だけの時。
fn sep_cols(line: &str) -> Option<Vec<Col>> {
    let t = line.trim();
    if !t.starts_with('|') {
        return None;
    }
    cells(t)
        .iter()
        .map(|c| {
            let left = c.starts_with(':');
            let right = c.ends_with(':') && c.len() > 1;
            let dashes = c.trim_start_matches(':').trim_end_matches(':');
            (dashes.len() >= 2 && dashes.bytes().all(|b| b == b'-')).then_some(match (left, right) {
                (true, true) => Col::Center,
                (false, true) => Col::Right,
                _ => Col::Left,
            })
        })
        .collect()
}

/// `lines[at]` から表が始まるなら、その表。`|` で始まる行の次が区切り行の時だけ（帯の2行は表にしない・区切り行より前で切れた表は表にしない）。
/// 表の続きは `|` で始まる行が続く間（途中の区切り行は飛ばす・帯の1行目で終わる）。
fn table_at(lines: &[&str], at: usize) -> Option<Table> {
    let head_line = lines.get(at)?.trim();
    if !head_line.starts_with('|') || band_at(lines, at).is_some() {
        return None;
    }
    // 区切り行が帯の2行目（`|:---:|`）の時は、帯になり損ねた行＝今まで通り字（1列の表にしない）
    if lines.get(at + 1)?.trim() == crate::model::SEPARATOR_RULE {
        return None;
    }
    let mut cols = sep_cols(lines.get(at + 1)?)?;
    let mut head = cells(head_line);
    let mut rows = Vec::new();
    let mut j = at + 2;
    while j < lines.len() {
        let t = lines[j].trim();
        if !t.starts_with('|') || band_at(lines, j).is_some() {
            break;
        }
        if sep_cols(t).is_none() {
            rows.push(cells(t));
        }
        j += 1;
    }
    let n = rows.iter().map(Vec::len).chain([head.len()]).max().unwrap_or(1);
    cols.resize(n, Col::Left);
    head.resize(n, String::new());
    for r in &mut rows {
        r.resize(n, String::new());
    }
    Some(Table { cols, head, rows, used: j - at })
}

/// マスの幅の割り振り（点）。自然な幅の合計が `avail` に収まればそのまま・収まらなければ長い列から折り返す（短い列は自然な幅のまま・どの列も `min_w` までは詰める）。
/// `min_w` ずつでも収まらない時は横に送る（`scroll`）＝1列を `cap` までにして折り返さずに並べる。
#[derive(Debug, PartialEq)]
struct Fit {
    widths: Vec<f32>,
    scroll: bool,
}

fn fit_widths(natural: &[f32], avail: f32, min_w: f32, cap: f32) -> Fit {
    if natural.iter().sum::<f32>() <= avail {
        return Fit { widths: natural.to_vec(), scroll: false };
    }
    let mins: Vec<f32> = natural.iter().map(|n| n.min(min_w)).collect();
    if mins.iter().sum::<f32>() > avail {
        return Fit { widths: natural.iter().map(|n| n.min(cap)).collect(), scroll: true };
    }
    // 同じ水位 level に揃える（自然な幅より狭い列だけが level まで・短い列は動かさない）。収まる側の水位を二分で探す
    let sum_at = |level: f32| natural.iter().zip(&mins).map(|(n, m)| level.clamp(*m, *n)).sum::<f32>();
    let (mut lo, mut hi) = (0.0f32, natural.iter().cloned().fold(0.0, f32::max));
    for _ in 0..40 {
        let mid = (lo + hi) / 2.0;
        if sum_at(mid) > avail {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    Fit { widths: natural.iter().zip(&mins).map(|(n, m)| lo.clamp(*m, *n)).collect(), scroll: false }
}

/// マスの字から `[字](URL)` の記法を外して字だけにする（幅を測る用）。
fn link_labels(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    while let Some(open) = rest.find('[') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        match after.find("](").and_then(|mid| link_target(&after[mid + 2..]).map(|(_, tail)| (mid, tail))) {
            Some((mid, tail)) => {
                out.push_str(&after[..mid]);
                rest = tail;
            }
            None => {
                out.push('[');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// 表を描く。縞つきの `Grid`・見出しの行は太字と別の地・マスの中は `inline`（太字・コード・リンクが効く）。
/// 幅はマスの字の自然な幅から割り振り、収まらない時だけ長い列を折り返し、折り返しても収まらない時だけ横に送る。
fn table_block(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, n: usize, t: &Table) {
    let ncols = t.cols.len();
    let margin = skin.margin_xy(8.0, 4.0);
    let chrome = ncols as f32 * (margin.left as f32 + margin.right as f32);
    let em = egui::TextStyle::Body.resolve(ui.style()).size;
    let mut natural = vec![0.0f32; ncols];
    for row in std::iter::once(&t.head).chain(t.rows.iter()) {
        for (c, cell) in row.iter().enumerate() {
            let w = if cell.is_empty() { 0.0 } else { ui.painter().layout_job(rich_job(ui, skin, &link_labels(cell))).size().x + 2.0 };
            natural[c] = natural[c].max(w);
        }
    }
    let fit = fit_widths(&natural, (ui.available_width() - chrome - 2.0).max(0.0), em * 5.0, em * 20.0);
    let (header_fill, stripe_fill) = (skin.bg_elev.lerp_to_gamma(skin.border_strong, 0.35), skin.bg_elev);
    let id = ui.scope_id().with(("md_table", n));
    let mut draw = |ui: &mut egui::Ui| {
        egui::Grid::new(id)
            .num_columns(ncols)
            .min_col_width(0.0)
            .min_row_height(0.0)
            .cell_margin(margin)
            .edge_margin(true)
            .with_row_color(move |row, _| match row {
                0 => Some(header_fill),
                r if r % 2 == 0 => Some(stripe_fill),
                _ => None,
            })
            .show(ui, |ui| {
                for (r, row) in std::iter::once(&t.head).chain(t.rows.iter()).enumerate() {
                    for (c, cell) in row.iter().enumerate() {
                        let align = match t.cols[c] {
                            Col::Left => egui::Align::LEFT,
                            Col::Center => egui::Align::Center,
                            Col::Right => egui::Align::RIGHT,
                        };
                        // マスの中の寄せ: マスの左上から幅ぶんの枠を取り、その中で寄せる（Grid のマスは縦が中央そろえなので、高さ0で取らない）
                        let at = ui.available_rect_before_wrap().min;
                        let frame = egui::Rect::from_min_size(at, egui::vec2(fit.widths[c], 100_000.0));
                        ui.scope_builder(egui::UiBuilder::new().max_rect(frame).layout(egui::Layout::top_down(align)), |ui| {
                            ui.set_width(fit.widths[c]);
                            if cell.is_empty() {
                            } else if r == 0 {
                                bold_cell(ui, skin, cell);
                            } else {
                                inline(ui, skin, st, cell);
                            }
                        });
                    }
                    ui.end_row();
                }
            })
    };
    // 横に送る時の枠は、中身（はみ出す）でなく見えているウィンドウに付ける
    let rect = if fit.scroll {
        let out = skin.scroll(ui, egui::ScrollArea::horizontal().id_salt(("md_table_scroll", id)).auto_shrink([false, true]), |ui| draw(ui));
        egui::Rect::from_min_size(out.inner_rect.min, egui::vec2(out.inner_rect.width(), out.content_size.y))
    } else {
        draw(ui).response.rect
    };
    ui.painter().rect_stroke(rect, egui::CornerRadius::same(skin.rounding), Stroke::new(1.0, skin.border_sub), egui::StrokeKind::Inside);
}

/// 表の見出しのマス（太字＝同じ字を 0.6 点ずらして重ねる・寄せは置く列の寄せ）。
fn bold_cell(ui: &mut egui::Ui, skin: &Skin, text: &str) {
    let (pos, galley, resp) = egui::Label::new(rich_job(ui, skin, text)).layout_in_ui(ui);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ColumnHeader, true, galley.text()));
    if ui.is_rect_visible(resp.rect) {
        ui.painter().galley(pos, galley.clone(), skin.text_main);
        ui.painter().galley(pos + egui::vec2(0.6, 0.0), galley, skin.text_main);
    }
}

// ---------------------------------------------------------------- 箇条書き・番号・引用・区切り線

/// 箇条書きの1行の頭の印。
enum Marker<'a> {
    Bullet,
    Number(&'a str),
}

/// 字下げ（空白1字・タブ4字）の数。
fn indent_of(raw: &str) -> usize {
    raw.chars().map_while(|c| match c {
        ' ' => Some(1),
        '\t' => Some(4),
        _ => None,
    }).sum()
}

/// 入れ子の段（0 から）。直前の行より深い字下げなら1段下がり・浅ければ合う段まで戻る（2字でも4字でも同じに読む）。字下げ1字までは段にしない。
fn list_level(stack: &mut Vec<usize>, indent: usize) -> usize {
    let indent = if indent < 2 { 0 } else { indent };
    while stack.last().is_some_and(|&t| t > indent) {
        stack.pop();
    }
    if stack.last() != Some(&indent) {
        stack.push(indent);
    }
    stack.len() - 1
}

/// 番号付きの行（`1. 字`・`12) 字`・番号は3桁まで）→（番号の字・残り）。`1.5` や `2026.` は違う。
fn numbered_of(t: &str) -> Option<(&str, &str)> {
    let digits = t.bytes().take_while(u8::is_ascii_digit).count();
    if !(1..=3).contains(&digits) {
        return None;
    }
    let mark = t[digits..].chars().next().filter(|c| matches!(c, '.' | ')'))?;
    let rest = t[digits + 1..].strip_prefix(' ')?.trim_start();
    (!rest.is_empty()).then_some((&t[..digits + mark.len_utf8()], rest))
}

/// 区切り線の行（`---`・`***`・`___` が3つ以上・間の空白は可）。表の区切り行（`|` で始まる）や帯とは違う。
fn is_rule(t: &str) -> bool {
    let mut it = t.chars().filter(|c| !c.is_whitespace());
    let Some(first) = it.next().filter(|c| matches!(c, '-' | '*' | '_')) else { return false };
    let mut n = 1;
    for c in it {
        if c != first {
            return false;
        }
        n += 1;
    }
    n >= 3
}

/// 引用の行の `>` と、その後ろの空白1字を外す。
fn quote_text(t: &str) -> &str {
    let t = t.strip_prefix('>').unwrap_or(t);
    t.strip_prefix(' ').unwrap_or(t)
}

/// 見出しの行（`#` が1〜6個＋空白）→（段・字）。`#タグ` や `#######` は見出しでない。
fn heading_of(t: &str) -> Option<(u8, &str)> {
    let n = t.bytes().take_while(|&b| b == b'#').count();
    (1..=6).contains(&n).then(|| t[n..].strip_prefix(' ').map(|h| (n as u8, h.trim()))).flatten()
}

/// 箇条書き・番号付きの1行（入れ子は左の余白で・3段までは字下げ・それより深い段は3段目と同じ）。
fn list_item(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, level: usize, marker: Marker<'_>, item: &str) {
    let mut body = |ui: &mut egui::Ui| {
        ui.horizontal_wrapped(|ui| {
            match marker {
                // 箇条書きの点（字の「•」は小さく上に寄るので、1行目の中央に丸を描く。段で形を変える＝塗り丸・輪・四角）
                Marker::Bullet => {
                    let (r, _) = ui.allocate_exact_size(egui::vec2(18.0, body_line(ui)), egui::Sense::hover());
                    let c = r.center() + egui::vec2(-2.0, 0.0);
                    match level {
                        0 => ui.painter().circle_filled(c, 2.5, skin.text_muted),
                        1 => ui.painter().circle_stroke(c, 2.5, Stroke::new(1.0, skin.text_muted)),
                        _ => ui.painter().rect_filled(egui::Rect::from_center_size(c, egui::vec2(4.5, 4.5)), 0.0, skin.text_muted),
                    };
                }
                // 番号はそのまま出す（右にそろえた箱の中）
                Marker::Number(num) => {
                    let (r, resp) = ui.allocate_exact_size(egui::vec2(skin.sp(28.0), body_line(ui)), egui::Sense::hover());
                    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, num));
                    let font = egui::TextStyle::Body.resolve(ui.style());
                    ui.painter().text(egui::pos2(r.right() - 4.0, r.center().y), egui::Align2::RIGHT_CENTER, num, font, skin.text_muted);
                }
            };
            inline(ui, skin, st, item);
        });
    };
    if level == 0 {
        body(ui);
    } else {
        egui::Frame::NONE.inner_margin(skin.margin_lrtb(20.0 * level.min(2) as f32, 0.0, 0.0, 0.0)).show(ui, body);
    }
}

/// 引用（左に線・字は今の `inline`）。
fn quote_block(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, lines: &[&str]) {
    let r = egui::Frame::NONE.inner_margin(skin.margin_lrtb(12.0, 0.0, 2.0, 2.0)).show(ui, |ui| {
        for l in lines {
            if l.trim().is_empty() {
                ui.add_space(skin.sp(4.0));
            } else {
                inline(ui, skin, st, l.trim());
            }
        }
    });
    let rect = r.response.rect;
    ui.painter().rect_filled(egui::Rect::from_min_max(rect.left_top(), egui::pos2(rect.left() + 3.0, rect.bottom())), 0.0, skin.border_strong);
    ui.add_space(skin.sp(2.0));
}

/// 見出し（# は 1・## は 2・### は 3・#### 以下は 4）の大きさ（本文に対する倍率）。本文より大きく、色は本文と同じ（朱にしない）。
fn heading_scale(level: u8) -> f32 {
    match level {
        1 => 1.375,
        2 => 1.25,
        3 => 1.125,
        _ => 1.0625,
    }
}

/// 見出し（本文の字の大きさ×倍率・本文の色・太字・行間 1.5 倍）。
fn heading(ui: &mut egui::Ui, skin: &Skin, text: &str, level: u8) {
    let mut font = egui::TextStyle::Body.resolve(ui.style());
    font.size *= heading_scale(level);
    let line = font.size * 1.5;
    skin.bold_block(ui, text, font, skin.text_main, line);
}

/// `[文字](URL)` の `(` の後ろ（`after_open`）から、URL と、`)` の後ろの残りを取り出す。
/// URL は `)` か空白の手前まで（括弧入り `Rust_(language)` は対になる `)` まで・`(url "題")` の題は URL に入れない）。
/// 形が違う（閉じる `)` が無い・空白の後ろが題でない）時は None。
fn link_target(after_open: &str) -> Option<(&str, &str)> {
    let mut depth = 0usize;
    for (i, c) in after_open.char_indices() {
        match c {
            '(' => depth += 1,
            ')' if depth == 0 => return Some((&after_open[..i], &after_open[i + 1..])),
            ')' => depth -= 1,
            c if c.is_whitespace() => {
                // 空白の後ろは「題」（"…" か '…'）だけが許される
                let url = &after_open[..i];
                let rest = after_open[i..].trim_start();
                let quote = rest.chars().next().filter(|q| *q == '"' || *q == '\'')?;
                let inner = &rest[1..];
                let end = inner.find(quote)?;
                let tail = inner[end + 1..].trim_start();
                let tail = tail.strip_prefix(')')?;
                return Some((url, tail));
            }
            _ => {}
        }
    }
    None
}

/// 1行の中の `**太字**`・`` `コード` ``・`[文字](URL)` を描く。
fn inline(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, line: &str) {
    // リンクが含まれる場合はボタン混在の横並び、無ければ1つの LayoutJob で折り返す
    if line.contains("](") {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = skin.sp(2.0);
            let mut rest = line;
            while let Some(open_br) = rest.find('[') {
                let before = &rest[..open_br];
                if !before.is_empty() {
                    ui.label(rich_job(ui, skin, before));
                }
                let after_br = &rest[open_br + 1..];
                if let Some(mid) = after_br.find("](") {
                    let label = &after_br[..mid];
                    let after_mid = &after_br[mid + 2..];
                    if let Some((url, tail)) = link_target(after_mid) {
                        if skin.link(ui, label).clicked() {
                            match super::check_link(url) {
                                Ok(u) => st.pending_link = Some(u.to_owned()),
                                Err(why) => {
                                    st.pending_link = None;
                                    st.refuse(tf("link.cant_open", &[("why", &(why).to_string())]));
                                }
                            }
                        }
                        rest = tail;
                        continue;
                    }
                }
                ui.label(rich_job(ui, skin, &rest[open_br..]));
                rest = "";
                break;
            }
            if !rest.is_empty() {
                ui.label(rich_job(ui, skin, rest));
            }
        });
    } else {
        ui.label(rich_job(ui, skin, line));
    }
}

/// 字の種類（普通・コード・太字・斜体・取り消し線）。斜体・取り消し線は `emphasis` が普通の字の中から見つける。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Span {
    Plain,
    Code,
    Bold,
    Italic,
    Strike,
}

/// 斜体の閉じを探す範囲（バイト）。これより離れた印は対にしない（印の多い長い行でも、1つの印あたりの探しが小さいまま）。
const ITALIC_REACH: usize = 400;

/// `text[at]`（`*` か `_`）が斜体の開きなら、閉じの場所。**道の名前や識別子を壊さない**ための厳しい決まり:
/// 開きの前は英数字・同じ印・`\` でなく、後ろは英数字（空白・記号・同じ印で始まる物は違う）。閉じの前は英数字・後ろは英数字でも同じ印でもない。
/// `snake_case`・`C:/a_b`・`__init__`・`*.rs`・`a * b * c`・`2*3*4` は斜体にならない。コードの印（`` ` ``）をまたがない。
fn italic_end(text: &str, at: usize) -> Option<usize> {
    let b = text.as_bytes();
    let d = b[at] as char;
    if text[..at].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == d || c == '\\') {
        return None;
    }
    if !text[at + 1..].chars().next().is_some_and(char::is_alphanumeric) {
        return None;
    }
    let mut j = at + 1;
    let limit = b.len().min(at + 1 + ITALIC_REACH);
    while j < limit {
        if b[j] == b'`' {
            return None;
        }
        if b[j] == d as u8 && text[..j].chars().next_back().is_some_and(char::is_alphanumeric) && !text[j + 1..].chars().next().is_some_and(|c| c.is_alphanumeric() || c == d) {
            return Some(j);
        }
        j += 1;
    }
    None
}

/// 普通の字の中の `~~取り消し線~~`・`*斜体*`・`_斜体_` を分ける。**1パス**（取り消し線の閉じが無ければ、それより後ろでは探さない）。
fn emphasis(text: &str) -> Vec<(Span, &str)> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let (mut start, mut i) = (0, 0);
    let mut no_strike = false;
    while i < b.len() {
        let hit = match b[i] {
            b'~' if !no_strike && b.get(i + 1) == Some(&b'~') => match text[i + 2..].find("~~") {
                Some(e) if e > 0 => Some((Span::Strike, i + 2, i + 2 + e, i + 2 + e + 2)),
                Some(_) => {
                    i += 2;
                    continue;
                }
                None => {
                    no_strike = true;
                    None
                }
            },
            b'*' | b'_' => italic_end(text, i).map(|end| (Span::Italic, i + 1, end, end + 1)),
            _ => None,
        };
        if let Some((kind, from, to, next)) = hit {
            if i > start {
                out.push((Span::Plain, &text[start..i]));
            }
            out.push((kind, &text[from..to]));
            (start, i) = (next, next);
        } else {
            i += 1;
        }
    }
    if start < text.len() {
        out.push((Span::Plain, &text[start..]));
    }
    out
}

/// 1行を字の種類ごとに分ける（`spans` の普通の字を `emphasis` でさらに分けた物）。
fn styled(text: &str) -> Vec<(Span, &str)> {
    spans(text).into_iter().flat_map(|(kind, s)| if kind == Span::Plain { emphasis(s) } else { vec![(kind, s)] }).collect()
}

/// 次の印（`` ` `` か `**`）の場所と種類。1回なぞるだけ。
fn next_mark(s: &str) -> Option<(usize, Span)> {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'`' => return Some((i, Span::Code)),
            b'*' if b.get(i + 1) == Some(&b'*') => return Some((i, Span::Bold)),
            _ => i += 1,
        }
    }
    None
}

/// 1行を字の種類ごとに分ける。**1パス**（印を探す走査は、読んだ分だけ進む＝長い1行でも本文の長さに比例する）。
/// 閉じていない印は、そこから後ろを普通の字として残す。
fn spans(text: &str) -> Vec<(Span, &str)> {
    let mut out = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let Some((at, kind)) = next_mark(rest) else {
            out.push((Span::Plain, rest));
            break;
        };
        if at > 0 {
            out.push((Span::Plain, &rest[..at]));
        }
        let (mark_len, close) = if kind == Span::Code { (1, "`") } else { (2, "**") };
        let after = &rest[at + mark_len..];
        match after.find(close) {
            Some(end) => {
                out.push((kind, &after[..end]));
                rest = &after[end + mark_len..];
            }
            None => {
                out.push((Span::Plain, &rest[at..]));
                break;
            }
        }
    }
    out
}

fn rich_job(ui: &egui::Ui, skin: &Skin, text: &str) -> LayoutJob {
    let mut job = LayoutJob::default();
    let base_font = egui::TextStyle::Body.resolve(ui.style());
    let mono_font = egui::TextStyle::Monospace.resolve(ui.style());
    // 和文の行間: 本文 1.6 倍・インラインのコード（等幅）1.45 倍（1行の中は大きい方に合う）
    let (body_h, small_h) = (body_line(ui), small_line(ui));
    for (kind, s) in styled(text) {
        let mut fmt = match kind {
            Span::Plain => egui::TextFormat::simple(base_font.clone(), skin.text_main),
            Span::Italic => {
                let mut fmt = egui::TextFormat::simple(base_font.clone(), skin.text_main);
                fmt.italics = true;
                fmt
            }
            Span::Strike => {
                let mut fmt = egui::TextFormat::simple(base_font.clone(), skin.text_muted);
                fmt.strikethrough = Stroke::new(1.0, skin.text_muted);
                fmt
            }
            Span::Code => {
                let mut fmt = egui::TextFormat::simple(mono_font.clone(), skin.accent_text);
                fmt.background = skin.bg_input;
                fmt
            }
            Span::Bold => {
                let mut fmt = egui::TextFormat::simple(base_font.clone(), skin.text_main);
                fmt.underline = egui::Stroke::new(1.0, skin.border_strong);
                fmt
            }
        };
        fmt.line_height = Some(if kind == Span::Code { small_h } else { body_h });
        job.append(s, 0.0, fmt);
    }
    job
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headings_are_bigger_than_the_body_by_1_375_1_25_and_1_125() {
        assert_eq!((heading_scale(1), heading_scale(2), heading_scale(3)), (1.375, 1.25, 1.125));
        // 本文 16 なら 22・20・18（どれも本文より大きい）
        assert_eq!([1, 2, 3].map(|l| 16.0 * heading_scale(l)), [22.0, 20.0, 18.0]);
    }

    #[test]
    fn link_target_cuts_title_and_keeps_balanced_parentheses() {
        assert_eq!(link_target("https://e.com/a) 残り"), Some(("https://e.com/a", " 残り")));
        assert_eq!(link_target("https://e.com/a \"題の字\") 残り"), Some(("https://e.com/a", " 残り")));
        assert_eq!(link_target("https://e.com/a '題') 残り"), Some(("https://e.com/a", " 残り")));
        assert_eq!(link_target("https://en.wikipedia.org/wiki/Rust_(language)) 残り"), Some(("https://en.wikipedia.org/wiki/Rust_(language)", " 残り")));
        assert_eq!(link_target("https://e.com/(a)(b)) x"), Some(("https://e.com/(a)(b)", " x")));
        // 形が違う: 閉じない・空白の後ろが題でない・題が閉じない
        assert_eq!(link_target("https://e.com/a"), None);
        assert_eq!(link_target("https://e.com/a b)"), None);
        assert_eq!(link_target("https://e.com/a \"題)"), None);
    }

    #[test]
    fn spans_split_one_line_in_one_pass() {
        assert_eq!(spans("a `b` **c** d"), vec![(Span::Plain, "a "), (Span::Code, "b"), (Span::Plain, " "), (Span::Bold, "c"), (Span::Plain, " d")]);
        // 閉じていない印は後ろを普通の字のまま残す
        assert_eq!(spans("a `b"), vec![(Span::Plain, "a "), (Span::Plain, "`b")]);
        assert_eq!(spans("**太字だけ"), vec![(Span::Plain, "**太字だけ")]);
        assert_eq!(spans(""), vec![]);
    }

    /// 1行に印が10万個あっても、本文の長さに比例した時間で読む（昔は印の無い種類を毎回最後まで探して、二乗の重さだった）。
    #[test]
    fn spans_of_a_very_long_line_is_linear() {
        let line = "`a` ".repeat(200_000);
        let t = std::time::Instant::now();
        let v = spans(&line);
        assert_eq!(v.len(), 400_000);
        assert!(t.elapsed().as_secs_f32() < 2.0, "遅すぎる: {:?}", t.elapsed());
    }

    #[test]
    fn clip_cuts_long_bodies_and_counts_what_is_left() {
        assert_eq!(clip("短い\n本文"), ("短い\n本文", 0));
        let many_lines = "行\n".repeat(MAX_LINES + 50);
        let (head, left) = clip(&many_lines);
        assert!(head.lines().count() <= MAX_LINES && left > 0, "{} {left}", head.lines().count());
        let one_line = "あ".repeat(MAX_CHARS + 7);
        assert_eq!(clip(&one_line), (&one_line[..MAX_CHARS * 3], 7));
    }

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn cells_split_on_bars_and_keep_escaped_ones() {
        assert_eq!(cells("| a | b |"), s(&["a", "b"]));
        assert_eq!(cells("a | b"), s(&["a", "b"]), "頭と尻の | は無くてもよい");
        assert_eq!(cells("| a \\| b | c |"), s(&["a | b", "c"]), "\\| は升の中の |");
        assert_eq!(cells("| a | |"), s(&["a", ""]), "空の升は残す");
        assert_eq!(cells("| **太** | `c` |"), s(&["**太**", "`c`"]));
    }

    #[test]
    fn a_separator_row_needs_a_leading_bar_and_dashes_only() {
        assert_eq!(sep_cols("|---|---|"), Some(vec![Col::Left, Col::Left]));
        assert_eq!(sep_cols("| :--- | :---: | ---: |"), Some(vec![Col::Left, Col::Center, Col::Right]));
        assert_eq!(sep_cols("|:---:|"), Some(vec![Col::Center]));
        assert_eq!(sep_cols("---"), None, "区切り線は表の区切り行でない");
        assert_eq!(sep_cols("|-|-|"), None, "- が1つは升の字（空の印）かもしれない");
        assert_eq!(sep_cols("| a | --- |"), None);
        assert_eq!(sep_cols("|---|--x|"), None);
    }

    #[test]
    fn a_table_needs_a_separator_row_second_and_pads_ragged_rows() {
        let t = table_at(&["| 名前 | 値 |", "|---|---:|", "| a | 1 |", "| b |", "| c | 3 | 余り |", "あとの字"], 0).unwrap();
        assert_eq!(t.used, 5, "表の行（本文は3行）＋見出し＋区切り");
        assert_eq!(t.cols, vec![Col::Left, Col::Right, Col::Left], "列の数は一番広い行に合わせる・足りない寄せは左");
        assert_eq!(t.head, s(&["名前", "値", ""]));
        assert_eq!(t.rows, vec![s(&["a", "1", ""]), s(&["b", "", ""]), s(&["c", "3", "余り"])], "足りない升は空");
        // 区切りの無い `|` の行は表でない（今まで通り字）
        assert_eq!(table_at(&["| a | b |", "| c | d |"], 0), None);
        assert_eq!(table_at(&["| a | b |", "ただの字"], 0), None);
        assert_eq!(table_at(&["| a | b |"], 0), None, "区切り行の前で切れた表は表にしない");
        assert_eq!(table_at(&["a | b", "|---|---|"], 0), None, "見出しの行は | で始まる");
        // 区切り行が表の途中に来たら飛ばす・空行で終わる
        let t = table_at(&["| a | b |", "|---|---|", "| 1 | 2 |", "|---|---|", "| 3 | 4 |", "", "| 5 | 6 |"], 0).unwrap();
        assert_eq!((t.rows.len(), t.used), (2, 5));
    }

    #[test]
    fn a_reply_band_stays_a_band_and_is_not_a_table() {
        let lines = ["| 🟩 **済み** 🟩 |", "|:---:|", "本文"];
        assert_eq!(band_at(&lines, 0), Some(('🟩', "済み")));
        assert_eq!(table_at(&lines, 0), None, "帯は表にしない");
        // 帯の形でも2行目が違えば帯でない（`|---|` の表になる）
        assert_eq!(band_at(&["| 🟩 **済み** 🟩 |", "|---|"], 0), None);
        // 帯の2行目（`|:---:|`）が付いた1行は、形が違っても表にしない（帯になり損ねた物は今まで通り字）。`|---|` の1列の表は表
        assert_eq!(table_at(&["| 🟩 **ちがう形** 🟦 |", "|:---:|", "本文"], 0), None);
        assert!(table_at(&["| 🟩 **済み** 🟩 |", "|---|", "| x |"], 0).is_some());
        // 表の行のあとに帯が来たら、そこで表を終える
        let t = table_at(&["| a | b |", "|---|---|", "| 1 | 2 |", "| 🟦 **次** 🟦 |", "|:---:|"], 0).unwrap();
        assert_eq!((t.rows.len(), t.used), (1, 3));
    }

    #[test]
    fn a_table_cut_by_the_line_limit_keeps_what_it_has() {
        let md = format!("| a | b |\n|---|---|\n{}", "| 1 | 2 |\n".repeat(MAX_LINES + 20));
        let (head, left) = clip(&md);
        assert!(left > 0);
        let lines: Vec<&str> = head.lines().collect();
        let t = table_at(&lines, 0).unwrap();
        assert_eq!(t.rows.len(), lines.len() - 2, "切れた所までを表にする");
        // 区切り行の前で切れた（見出しの行だけ）時は表にしない＝字のまま
        assert_eq!(table_at(&["| a | b |"], 0), None);
    }

    #[test]
    fn fit_widths_keeps_short_columns_and_wraps_the_long_one() {
        // 収まる: そのまま
        assert_eq!(fit_widths(&[40.0, 60.0], 200.0, 80.0, 300.0), Fit { widths: vec![40.0, 60.0], scroll: false });
        // 収まらない: 短い列（40）はそのまま・長い列だけが縮む
        let f = fit_widths(&[40.0, 600.0], 300.0, 80.0, 400.0);
        assert!(!f.scroll && f.widths[0] == 40.0 && (f.widths[1] - 260.0).abs() < 0.5, "{f:?}");
        // 2つとも長い: 同じ水位まで縮む
        let f = fit_widths(&[500.0, 500.0], 300.0, 80.0, 400.0);
        assert!(!f.scroll && (f.widths[0] - 150.0).abs() < 0.5 && (f.widths[1] - 150.0).abs() < 0.5, "{f:?}");
        // 最小幅でも収まらない: 横に送る（1列は cap まで）
        let f = fit_widths(&[500.0; 6], 300.0, 80.0, 400.0);
        assert_eq!(f, Fit { widths: vec![400.0; 6], scroll: true });
        // 合計はいつも avail を越えない（折り返す側）
        let f = fit_widths(&[120.0, 700.0, 90.0, 300.0], 500.0, 60.0, 400.0);
        assert!(!f.scroll && f.widths.iter().sum::<f32>() <= 500.0 + 0.01, "{f:?}");
    }

    #[test]
    fn link_labels_drop_the_link_syntax_for_measuring() {
        assert_eq!(link_labels("前 [字](https://e.com/a) 後"), "前 字 後");
        assert_eq!(link_labels("[開いた]括弧 と [x](u"), "[開いた]括弧 と [x](u");
    }

    #[test]
    fn numbered_lines_keep_their_number_and_need_a_space_after() {
        assert_eq!(numbered_of("1. 一つ目"), Some(("1.", "一つ目")));
        assert_eq!(numbered_of("12) 十二番目"), Some(("12)", "十二番目")));
        assert_eq!(numbered_of("3.   余白"), Some(("3.", "余白")));
        assert_eq!(numbered_of("1.5 倍"), None);
        assert_eq!(numbered_of("2026. 12. 16"), None, "4桁は番号でない");
        assert_eq!(numbered_of("1. "), None);
        assert_eq!(numbered_of("a. x"), None);
    }

    #[test]
    fn rules_are_three_or_more_of_one_mark_and_not_a_table_row_or_bullet() {
        for r in ["---", "***", "___", "-----", "- - -", "* * *"] {
            assert!(is_rule(r), "{r}");
        }
        for n in ["--", "|---|---|", "|:---:|", "- 項目", "**太字**", "---a", "-*-", "", "- - x"] {
            assert!(!is_rule(n), "{n}");
        }
    }

    #[test]
    fn headings_go_down_to_six_hashes_and_need_a_space() {
        assert_eq!(heading_of("# 見出し"), Some((1, "見出し")));
        assert_eq!(heading_of("#### 四"), Some((4, "四")));
        assert_eq!(heading_of("###### 六"), Some((6, "六")));
        assert_eq!(heading_of("####### 七"), None);
        assert_eq!(heading_of("#タグ"), None);
        // 4〜6 は 3 より小さく、本文（1.0）より大きい
        assert!(heading_scale(4) < heading_scale(3) && heading_scale(4) > 1.0 && heading_scale(6) == heading_scale(4));
    }

    #[test]
    fn nested_lists_follow_the_relative_indent_for_two_and_four_spaces() {
        // 2字ずつ
        let mut st = Vec::new();
        let levels: Vec<usize> = [0, 2, 4, 2, 0].iter().map(|&n| list_level(&mut st, n)).collect();
        assert_eq!(levels, vec![0, 1, 2, 1, 0]);
        // 4字ずつ（タブ1つ＝4字）
        let mut st = Vec::new();
        let levels: Vec<usize> = [0, 4, 8, 4, 0].iter().map(|&n| list_level(&mut st, n)).collect();
        assert_eq!(levels, vec![0, 1, 2, 1, 0]);
        // 字下げ1字は段にしない・先頭が字下げされていても0段
        let mut st = Vec::new();
        assert_eq!([list_level(&mut st, 1), list_level(&mut st, 0)], [0, 0]);
        let mut st = Vec::new();
        assert_eq!(list_level(&mut st, 4), 0);
        assert_eq!(indent_of("\t- x"), 4);
        assert_eq!(indent_of("  - x"), 2);
    }

    #[test]
    fn quotes_drop_one_mark_and_one_space() {
        assert_eq!(quote_text("> 引用"), "引用");
        assert_eq!(quote_text(">引用"), "引用");
        assert_eq!(quote_text(">  二つ"), " 二つ");
        assert_eq!(quote_text(">"), "");
    }

    #[test]
    fn italics_and_strikethrough_never_break_names_with_marks() {
        let kinds = |t: &str| emphasis(t).into_iter().map(|(k, s)| (k, s.to_owned())).collect::<Vec<_>>();
        let p = |t: &str| vec![(Span::Plain, t.to_owned())];
        // 道の名前・識別子・式は斜体にしない（そのまま）
        for t in ["snake_case_name", "C:/a_b/c_d.txt", "__init__.py", "src/*.rs と lib/*.rs", "a * b * c", "2*3*4", "SELECT * FROM t", "x_ y _z", "_private", "5 ** 2", "https://e.com/a_b_c?x=1", "foo_bar_"] {
            assert_eq!(kinds(t), p(t), "{t}");
        }
        // 斜体・取り消し線
        assert_eq!(kinds("a *強調* b"), vec![(Span::Plain, "a ".into()), (Span::Italic, "強調".into()), (Span::Plain, " b".into())]);
        assert_eq!(kinds("a _emph_ b"), vec![(Span::Plain, "a ".into()), (Span::Italic, "emph".into()), (Span::Plain, " b".into())]);
        assert_eq!(kinds("~~消す~~です"), vec![(Span::Strike, "消す".into()), (Span::Plain, "です".into())]);
        // 閉じていない印・空の取り消し線は字のまま
        assert_eq!(kinds("~~閉じない"), p("~~閉じない"));
        assert_eq!(kinds("a ~~~~ b"), p("a ~~~~ b"));
        assert_eq!(kinds("*閉じない"), p("*閉じない"));
        // `spans`（太字・コード）の後ろで合わせた見分け
        assert_eq!(styled("`a_b_c` と **太** と _x_"), vec![(Span::Code, "a_b_c"), (Span::Plain, " と "), (Span::Bold, "太"), (Span::Plain, " と "), (Span::Italic, "x")]);
    }

    /// 印が何千とあっても（斜体の開き・閉じない取り消し線）、本文の長さに近い時間で読む。
    #[test]
    fn emphasis_of_a_very_long_line_is_not_quadratic() {
        for unit in ["_a ", "*a ", "~~a ", "_a_b "] {
            let line = unit.repeat(10_000);
            let t = std::time::Instant::now();
            let _ = emphasis(&line);
            assert!(t.elapsed().as_secs_f32() < 2.0, "{unit:?} が遅すぎる: {:?}", t.elapsed());
        }
    }
}
