//! 一番下のステータスバー（高さ 26・字 14）。左＝今の会話の PC（ロゴを持たない AI は種類も）／中＝今の会話の PC の使用量（サーバーが返した枠の名前のまま）と
//! 見ている会話のコンテキスト（来ていれば）／右＝拡大率（押すと 100%）・「要対応 N」（押すと次の要対応の会話へ）。
//! サーバーが言わない物（フォルダ・権限・モデルなど）は出さない。
//! 狭いウィンドウでは右の項目と重ならないよう畳む。使用量の枠は黙って落とさない: ① コンテキストを外す → ② 枠の名前を短く →
//! ③ 間を詰める → ④ 左の PC 名・右の拡大率と PC 名を畳む → ⑤ 帯を 2 段 → それでも入らない枠だけ「+N」（乗せる・押すと全部出る）。

use super::list;
use super::logo;
use super::sidebar::until_label;
use super::skin::{Icon, Skin};
use super::UiState;
use crate::model::*;
use crate::settings_store::ZOOM_DEFAULT;
use eframe::egui::{self, Align, Color32, Layout, Rect, TextFormat, text::LayoutJob};
use pc_core::i18n::{t, tf};
use pc_core::proto::CtxBasis;

/// 中の項目の間（点）。
const GAP: f32 = 16.0;
/// 98 の区切りの枠の中の、字の左右の余白（点）。
const FIELD_PAD: f32 = 8.0;
/// 使用量の「Claude」とチップ・チップとチップの間（点・スキンの詰め具合を掛ける）。
const INNER_GAP: f32 = 6.0;
/// 帯が足りない時に詰めた、項目の間と、チップの間（点）。
const GAP_TIGHT: f32 = 8.0;
const INNER_GAP_TIGHT: f32 = 3.0;

/// 下のバーの真ん中の詰め方。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Form {
    /// コンテキストを出す（各枠の入力欄の下の丸と重なる＝足りなければ最初に外す）。
    ctx: bool,
    /// 枠の名前を短く（「5h」「週」・Antigravity の Gemini は字を外し、Claude/GPT は「C/G」）。
    compact: bool,
    /// 間とチップの余白を詰める。
    tight: bool,
}

/// 詰める順: ① コンテキストを外す → ② 名前を短く → ③ 間を詰める。
/// この後は ④ 左の PC 名・右の拡大率と PC 名を畳む → ⑤ 帯を 2 段 → それでも入らない分だけ「+N」。
const FORMS: [Form; 4] = [
    Form { ctx: true, compact: false, tight: false },
    Form { ctx: false, compact: false, tight: false },
    Form { ctx: false, compact: true, tight: false },
    Form { ctx: false, compact: true, tight: true },
];

/// 使った割合の字の色: 70% 以上は琥珀・90% 以上は赤（それ以外は普通の補足の色）。
fn level_color(skin: &Skin, percent: f32) -> Color32 {
    if percent >= 90.0 {
        skin.st_fail
    } else if percent >= 70.0 {
        skin.st_wait_text
    } else {
        skin.text_muted
    }
}

/// 使用量の枠 1 つ分のチップ: 「週 71%」（枠の名前はサーバーの字を短くしたもの）。字の裏にバーを敷く（`Skin::usage_chip`）。
#[derive(Clone)]
struct UsageChip {
    job: LayoutJob,
    /// 幅が狭い時（英語やレトロ枠）に差し替える短い字（「5h 42%」「Wk 71%」）。
    compact_job: LayoutJob,
    percent: f32,
    /// Antigravity の中の系統（0＝Gemini・1＝Claude/GPT）。系統の間に細い区切りを引く。
    family: u8,
    /// 読み上げの名前（「週 71%」）。
    label: String,
    /// 乗せた時の説明（「週 71%・3日後に戻る」）。
    hover: String,
    /// 色を付けない灰色の塗り（コンテキストの枠が推定の時・黄・赤にしない）。
    gray: bool,
}

/// 使用量の 1 まとまり（持ち主 1 つ）: 持ち主のロゴ（乗せると名前・ロゴを持たない物は名前の字・1 回だけ）＋枠ごとのチップ。
#[derive(Clone)]
struct UsageGroup {
    name: LayoutJob,
    /// 名前の代わりにロゴで出す持ち主（None＝字で出す・コンテキスト）。
    mark: Option<AiKind>,
    chips: Vec<UsageChip>,
}

/// Antigravity の枠の系統（0＝Gemini・1＝Claude/GPT）。枠の名前から持ち主の頭（「Antigravity 」）を外した残りで見る。
fn agy_family(label: &str) -> u8 {
    u8::from(long_usage_label(label).starts_with("Claude/GPT"))
}

/// 短い枠の名前。Antigravity は系統の字を外す（持ち主はロゴで分かる）: Gemini は「5h」「週」、Claude/GPT は「C/G 5h」「C/G 週」。
fn compact_name(label: &str, antigravity: bool) -> String {
    let short = compact_usage_label(label);
    if !antigravity {
        return short;
    }
    match (short.strip_prefix("Claude/GPT "), short.strip_prefix("Gemini ")) {
        (Some(rest), _) => format!("C/G {rest}"),
        (None, Some(rest)) => rest.to_owned(),
        (None, None) => short,
    }
}

/// 持ち主のロゴ＋「5時間 42%」「週 71%」のチップ（枠の名前は頭と「（… 時点）」を外して短くして出す・時点は乗せた時の説明へ）。
/// モデル名つきの週の枠は字では名前だけ（「Fable 4%」）・乗せた時の説明と読み上げは期間つき（「週 Fable 4%」）。
fn usage_group(ui: &egui::Ui, skin: &Skin, u: &PcUsage, now_ms: i64) -> UsageGroup {
    let font = egui::TextStyle::Small.resolve(ui.style());
    let name = LayoutJob::single_section(u.name.clone(), TextFormat::simple(font.clone(), skin.text_muted));
    let owner_ai = logo::ai_of_usage(&u.name);
    let antigravity = owner_ai == AiKind::Antigravity;
    let mut wins: Vec<&UsageWin> = u.wins.iter().collect();
    // Antigravity の中は Gemini 5時間 → Gemini 週 → Claude/GPT 5時間 → Claude/GPT 週
    if antigravity {
        wins.sort_by_key(|w| {
            let long = long_usage_label(&w.label);
            (agy_family(&w.label), long.contains('週') || long.contains("Week"))
        });
    }
    let chips = wins
        .into_iter()
        .map(|w| {
            let short = short_usage_label(&w.label);
            let compact = compact_name(&w.label, antigravity);
            let long = long_usage_label(&w.label);
            let asof = split_asof(&w.label).1.map(crate::model::asof_label);
            let pct = format!("{:.0}%", w.percent);
            let make_job = |head: &str| {
                let mut job = LayoutJob::default();
                // 塗りの上でも 4.5:1 を保つため、チップの中の字は段に関わらず本文の色（段は塗りと枠の色で見せる）
                job.append(&format!("{head} "), 0.0, TextFormat::simple(font.clone(), skin.text_main));
                job.append(&pct, 0.0, TextFormat::simple(font.clone(), skin.text_main));
                job
            };
            let job = make_job(&short);
            let compact_job = make_job(&compact);
            let label = format!("{long} {pct}");
            // 乗せた時は正式な名前（「Antigravity の Claude/GPT 5時間」）・いつの値か・戻る時刻
            let official = format!("{} {pct}", tf("usage.hover_name", &[("owner", &u.name), ("name", &long)]));
            let hover = [Some(official), asof, w.resets_ms.map(|r| tf("usage.resets_at", &[("when", &until_label(now_ms, r))]))].into_iter().flatten().collect::<Vec<_>>().join(t("usage.sep"));
            let family = if antigravity { agy_family(&w.label) } else { 0 };
            UsageChip { job, compact_job, percent: w.percent, family, label, hover, gray: false }
        })
        .collect();
    let mark = logo::brand(&owner_ai).is_some().then_some(owner_ai);
    UsageGroup { name, mark, chips }
}

/// 帯の真ん中に並べる 1 項目。
#[derive(Clone)]
enum Mid {
    Text(LayoutJob),
    Usage(UsageGroup),
    /// コンテキストの使用量（上限が分かる時）: 「コンテキスト」＋細いバーのチップ（使用量と同じ部品・赤は 90%）。
    Ctx(UsageGroup),
    /// 2 段でも入りきらない分の印「＋2」（乗せる・押すと入らなかった枠が全部出る）。
    More(LayoutJob, String),
}

/// 真ん中の項目の幅を測る物差し（字の幅の測り方はスキンと画面しだい）。
struct Measure<'a> {
    skin: &'a Skin,
    text: &'a dyn Fn(&LayoutJob) -> f32,
    /// 98・レトロウィンドウの区切りの枠の左右の余白。
    pad: f32,
    /// 持ち主のロゴの幅。
    mark: f32,
}

impl Measure<'_> {
    fn gap(&self, form: Form) -> f32 {
        if form.tight { GAP_TIGHT } else { GAP }
    }

    fn inner_gap(&self, form: Form) -> f32 {
        self.skin.sp(if form.tight { INNER_GAP_TIGHT } else { INNER_GAP })
    }

    fn item(&self, m: &Mid, form: Form) -> f32 {
        match m {
            Mid::Text(j) | Mid::More(j, _) => (self.text)(j) + 2.0 * self.pad,
            Mid::Usage(g) | Mid::Ctx(g) => {
                let head = if g.mark.is_some() { self.mark } else { (self.text)(&g.name) };
                let ctx = matches!(m, Mid::Ctx(_));
                head + g.chips.iter().map(|c| self.inner_gap(form) + self.skin.usage_chip_w_fit((self.text)(if form.compact && !ctx { &c.compact_job } else { &c.job }), form.tight && !ctx)).sum::<f32>()
            }
        }
    }

    fn total(&self, mid: &[Mid], form: Form) -> f32 {
        mid.iter().map(|m| self.item(m, form)).sum::<f32>() + self.gap(form) * mid.len().saturating_sub(1) as f32
    }
}

/// その詰め方で出す物（コンテキストを外す詰め方では、バーも数字も出さない）。
fn shown_in(mid: &[Mid], context_text: Option<&Mid>, form: Form) -> Vec<Mid> {
    let mut v: Vec<Mid> = mid.iter().filter(|m| form.ctx || !matches!(m, Mid::Ctx(_))).cloned().collect();
    if form.ctx {
        v.extend(context_text.cloned());
    }
    v
}

/// 2 段の下の段でも入りきらない時: 後ろの枠から「＋N」（枠の数）へ移す。乗せる・押すと、移した枠が全部出る。
fn fold_overflow(m: &Measure<'_>, mut mid: Vec<Mid>, form: Form, room_w: f32, more: &dyn Fn(usize) -> LayoutJob) -> Vec<Mid> {
    let mut hidden: Vec<String> = Vec::new();
    loop {
        let tail = (!hidden.is_empty()).then(|| Mid::More(more(hidden.len()), hidden.join("\n")));
        let shown: Vec<Mid> = mid.iter().cloned().chain(tail).collect();
        if m.total(&shown, form) <= room_w {
            return shown;
        }
        let Some(at) = mid.iter().rposition(|x| matches!(x, Mid::Usage(_))) else { return shown };
        let Mid::Usage(g) = &mut mid[at] else { unreachable!() };
        if let Some(c) = g.chips.pop() {
            hidden.insert(0, c.hover);
        }
        if g.chips.is_empty() {
            mid.remove(at);
        }
    }
}

/// コンテキストの割合（0〜100・四捨五入）。ウィンドウの大きさが分からなければ None。サーバーが送るコンテキストの形（`ContextUsage`）をここだけで読み替える。
pub(super) fn context_percent(c: &ContextUsage) -> Option<f32> {
    // 使った量が不明（サーバー・圧縮の直後）は％もバーも出さない。ウィンドウが推定（e）でもバーは出す（`ContextUsage::is_estimate` の時は灰色・「推定」つき＝黄・赤にしない）
    c.window.filter(|w| *w > 0 && c.used_known()).map(|w| (c.used as f64 / w as f64 * 100.0).round().clamp(0.0, 100.0) as f32)
}

/// コンテキストのバー（上限が分かる時）: 「コンテキスト」＋「59%」のチップ。乗せると「コンテキスト 118400 / 200000 トークン（59%）」。
fn context_group(ui: &egui::Ui, skin: &Skin, c: &ContextUsage, percent: f32) -> UsageGroup {
    let font = egui::TextStyle::Small.resolve(ui.style());
    let name = LayoutJob::single_section(t("status.context").trim_end().to_owned(), TextFormat::simple(font.clone(), skin.text_muted));
    let pct = format!("{percent:.0}%");
    let est = c.is_estimate();
    let shown = if est { tf("status.ctx_est", &[("pct", &pct)]) } else { pct.clone() };
    let job = LayoutJob::single_section(shown.clone(), TextFormat::simple(font, skin.text_main));
    let label = format!("{}{shown}", t("status.context"));
    let hover = tf(if est { "status.context_hover_est" } else { "status.context_hover" }, &[("used", &c.used.to_string()), ("size", &c.window.unwrap_or(0).to_string()), ("pct", &pct)]);
    UsageGroup { name, mark: None, chips: vec![UsageChip { job: job.clone(), compact_job: job, percent, family: 0, label, hover, gray: est }] }
}

/// 「コンテキスト 59%」（ウィンドウの大きさが分からなければ使ったトークン）。
fn context_job(ui: &egui::Ui, skin: &Skin, c: &ContextUsage) -> LayoutJob {
    let font = egui::TextStyle::Small.resolve(ui.style());
    let mut job = LayoutJob::default();
    job.append(t("status.context"), 0.0, TextFormat::simple(font.clone(), skin.text_muted));
    match context_percent(c) {
        Some(p) => job.append(&format!("{p:.0}%"), 0.0, TextFormat::simple(font, level_color(skin, p))),
        None if !c.used_known() => job.append(t("side.ctx_unused"), 0.0, TextFormat::simple(font, skin.text_muted)),
        None if c.basis == CtxBasis::Estimated => job.append(&tf("status.tokens_est", &[("n", &c.used.to_string()), ("size", &c.window.unwrap_or(0).to_string())]), 0.0, TextFormat::simple(font, skin.text_muted)),
        None => job.append(&tf("status.tokens", &[("n", &(c.used).to_string())]), 0.0, TextFormat::simple(font, skin.text_muted)),
    }
    job
}

/// 左端の設定の歯車の幅（点）。状態欄の左の項目・知らせは、この右から始める。
fn gear_w(bar_h: f32) -> f32 {
    bar_h + 4.0
}

fn text_w(ui: &egui::Ui, job: &LayoutJob) -> f32 {
    ui.painter().layout_job(job.clone()).size().x
}

/// `rect` の中に、右から左・縦は中央の並びで描く（最初に足した物が一番右＝狭いウィンドウで溢れるのは左の物）。
fn place_rtl(ui: &mut egui::Ui, rect: Rect, add: impl FnOnce(&mut egui::Ui)) {
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(Layout::right_to_left(Align::Center)));
    add(&mut child);
}

/// PC の名前が長い時の省略（状態欄の右の項目・点）。狭い帯では `PC_NAME_TIGHT_CHARS` 字まで。
const PC_NAME_MAX_CHARS: usize = 14;
const PC_NAME_TIGHT_CHARS: usize = 2;

fn short_pc_name(name: &str) -> String {
    short_name(name, PC_NAME_MAX_CHARS)
}

fn short_name(name: &str, max: usize) -> String {
    let mut it = name.chars();
    let head: String = it.by_ref().take(max).collect();
    if it.next().is_some() { format!("{head}…") } else { head }
}

/// `rect` の中に、左から右・縦は中央の並びで描く。親の位置は動かさない（`scope_builder` は終わりに親の位置を巻き戻す）。
fn place(ui: &mut egui::Ui, rect: Rect, add: impl FnOnce(&mut egui::Ui)) {
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(Layout::left_to_right(Align::Center)));
    add(&mut child);
}

/// 成功の知らせを状態欄に出しておく秒。乗せている間・全文を開いている間は消えない。失敗の知らせは押して消すまで残す（次の操作の知らせに替わっても消える）。
const NOTICE_OK_SECS: f64 = 4.0;
/// 知らせの置き場がこれより狭い（右の項目に押される）時は、状態欄の中ではなく状態欄の上に出す（点）。
const NOTICE_MIN_W: f32 = 120.0;
/// 全文の知らせの幅の上限（点）。
const NOTICE_FULL_MAX_W: f32 = 640.0;

/// ステータスバーの中身。`bar_h` はバーの高さ（押せる項目はこの高さいっぱい）。
/// 送った・送れなかった知らせ（`st.notice`）は、左の「PC 名・AI」と真ん中の使用量に被せて出す（失敗は差し色＝押して消すまで・長い字は「…」で切り、押すと全文）。
pub(super) fn show(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState, bar_h: f32) {
    let avail = ui.available_rect_before_wrap();
    let full = Rect::from_min_size(avail.min, egui::vec2(avail.width(), bar_h));
    let right_left = bar(ui, skin, model, st, bar_h);
    notice(ui, skin, st, full, right_left);
}

/// 状態欄の左に被せる知らせ。成功は出し始めてから数秒（乗せている間は延びる）で `st.notice` を空に戻す。失敗は押して消すまで残す。
/// `right_left` は右の項目の左端（x）＝知らせはそこまでしか伸びない（右の項目に被せない・置き場が狭ければ状態欄の上に出す）。
/// 1 行に入りきらない字は押すと全文（状態欄の上に折り返して出す・もう一度押すと閉じる）。
fn notice(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, full: Rect, right_left: f32) {
    let Some(raw) = st.notice.clone() else {
        st.notice_shown = None;
        st.notice_open = false;
        return;
    };
    // 知らない語の失敗の訳は、見える字の後ろに原因の語が付く（`words::unk`）＝語は乗せた時の説明だけに出す
    let text = raw.clone();
    let code = crate::bridge::words::code_of(&raw);
    let now = ui.input(|i| i.time);
    let since = match &st.notice_shown {
        Some((t0, at)) if *t0 == text => *at,
        _ => {
            st.notice_shown = Some((text.clone(), now));
            st.notice_open = false;
            now
        }
    };
    let fail = st.notice_fail_for.as_deref() == Some(raw.as_str());
    // 右の項目（PC のつながり・要対応）には被せない
    let left = full.left() + gear_w(full.height());
    let right = (right_left - GAP / 2.0).min(full.right());
    let narrow = right - left < NOTICE_MIN_W;
    let area = if narrow { Rect::from_min_max(egui::pos2(left, full.top()), egui::pos2(left, full.bottom())) } else { Rect::from_min_max(egui::pos2(left, full.top()), egui::pos2(right, full.bottom())) };
    let hovered = ui.rect_contains_pointer(if narrow { full } else { area });
    let open = st.notice_open || narrow;
    if !fail && !open {
        if hovered {
            st.notice_shown = Some((text.clone(), now)); // 乗せている間は消えない（全文を読める）
        } else if now - since >= NOTICE_OK_SECS {
            st.notice = None;
            st.notice_fail_for = None;
            st.notice_shown = None;
            ui.ctx().request_repaint();
            return;
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(((since + NOTICE_OK_SECS - now).max(0.0) * 1000.0) as u64 + 30));
    }
    let color = if fail { skin.st_fail } else { skin.text_main };
    let font = egui::TextStyle::Small.resolve(ui.style());
    let job = LayoutJob::single_section(text.clone(), TextFormat::simple(font.clone(), color));
    let pad = skin.sp(10.0);
    let mut clicked = false;
    if !narrow {
        // 下にある「PC 名・AI」「使用量」を隠す。和紙の明るい画面は地の塗りが透明＝重なって読めないので、必ず不透明な色で塗る
        ui.painter().rect_filled(area, 0.0, skin.bg_panel.to_opaque());
        let inner = Rect::from_min_max(egui::pos2(area.left() + pad, area.top()), egui::pos2(area.right() - pad, area.bottom()));
        let cut = text_w(ui, &job) > inner.width();
        let mut resp = None;
        place(ui, inner, |ui| {
            ui.set_clip_rect(area.intersect(ui.clip_rect()));
            // 1 行で「…」に切る。押すと全文（長い時）・消す（失敗の時）。読み上げの名前は全文
            resp = Some(ui.add(egui::Label::new(job.clone()).truncate().sense(egui::Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand));
        });
        let hover = match &code {
            Some(c) => tf("status.notice_code_hover", &[("code", c)]),
            None if cut => t("status.notice_full_hover").to_owned(),
            None if fail => t("status.notice_close_hover").to_owned(),
            None => text.clone(),
        };
        let resp = resp.expect("置いた").on_hover_text(hover);
        if resp.clicked() {
            if cut && !st.notice_open {
                st.notice_open = true;
            } else {
                clicked = true;
            }
        }
        if cut && !open {
            ui.painter().text(egui::pos2(area.right() - 4.0, area.center().y), egui::Align2::RIGHT_CENTER, "…", font.clone(), skin.text_muted);
        }
    }
    // 全文（押して開いた時・置き場が狭い時）: 状態欄の上に折り返して出す。押すと閉じる
    if open {
        let w = (full.width() - 16.0).clamp(80.0, NOTICE_FULL_MAX_W);
        let id = ui.id().with("notice_full");
        let area_resp = egui::Area::new(id).order(egui::Order::Foreground).pivot(egui::Align2::LEFT_BOTTOM).fixed_pos(egui::pos2(full.left() + 8.0, full.top() - 4.0)).show(ui.ctx(), |ui| {
            let frame = skin.card_frame().fill(skin.bg_panel.to_opaque()).show(ui, |ui| {
                ui.set_max_width(w - 20.0);
                ui.add(egui::Label::new(LayoutJob::single_section(text.clone(), TextFormat::simple(egui::TextStyle::Body.resolve(ui.style()), color))).wrap().sense(egui::Sense::hover()));
            });
            ui.interact(frame.response.rect, id.with("hit"), egui::Sense::click()).on_hover_text(t("status.notice_close_hover"))
        });
        if area_resp.inner.clicked() {
            clicked = true;
        }
    }
    if clicked {
        st.notice = None;
        st.notice_fail_for = None;
        st.notice_shown = None;
        st.notice_open = false;
        ui.ctx().request_repaint();
    }
}

fn bar(ui: &mut egui::Ui, skin: &Skin, model: &Model, st: &mut UiState, bar_h: f32) -> f32 {
    let avail = ui.available_rect_before_wrap();
    let full = Rect::from_min_size(avail.min, egui::vec2(avail.width(), bar_h));
    ui.allocate_rect(full, egui::Sense::hover());
    let font = egui::TextStyle::Small.resolve(ui.style());
    let plain = |s: &str, c: Color32| {
        let mut job = LayoutJob::default();
        job.append(s, 0.0, TextFormat::simple(font.clone(), c));
        job
    };

    // 左端: 設定の歯車（いつもここに固定＝一覧・右のサイドバーの開け閉めで動かない・Ctrl+, と同じ）
    let gear = Rect::from_min_size(full.min, egui::vec2(gear_w(bar_h).min(full.width()), bar_h));
    place(ui, gear, |ui| {
        // 開いている時にもう一度押すと閉じる（Ctrl+, と同じ切り替え）
        let hover = if st.settings_open { t("conv.settings_close_hover") } else { t("conv.settings_hover") };
        if skin.chip_icon(ui, bar_h, gear.width(), Icon::Gear, t("conv.settings")).on_hover_text(hover).clicked() {
            st.settings_open = !st.settings_open;
        }
    });
    let lx = full.left() + gear.width();

    // 真ん中の使用量・コンテキスト（先に組んで、右の項目を詰める段を決める）
    let sel = st.selected().and_then(|id| model.session(id));
    let mut mid: Vec<Mid> = Vec::new();
    // 上限が分からないコンテキスト（トークンの数の字）。コンテキストを外す詰め方では出さない
    let mut context_text: Option<Mid> = None;
    if let Some(s) = sel {
        let groups = model.usage_groups_of(&s.pc_id, &s.ai);
        if groups.is_empty() {
            // 使用量が分からない時（サーバーが言わない・まだ届かない）は黙って何も出さず、「使用量 —」と言う
            mid.push(Mid::Text(plain(t("status.usage_unknown"), skin.text_faint)));
        }
        for u in groups {
            mid.push(Mid::Usage(usage_group(ui, skin, &u, model.now_ms)));
        }
        if let Some(c) = model.detail(&s.id).and_then(|d| d.context) {
            // 上限が分かる種類はバー＋数字・分からない種類は数字（トークン数）だけ
            match context_percent(&c) {
                Some(p) => mid.push(Mid::Ctx(context_group(ui, skin, &c, p))),
                None => context_text = Some(Mid::Text(context_job(ui, skin, &c))),
            }
        }
    }
    // 98・レトロウィンドウ: 区切りの枠（1px の凹み）の中に字を置く（左右に 8 の余白）
    let pad = if skin.double_edge() || skin.windowed() { FIELD_PAD } else { 0.0 };
    let mark_size = logo::size_for(ui.fonts_mut(|f| f.row_height(&font)));

    // 右: 各 PC のつながり（点＋名前・押すとその PC の様子）・拡大率・要対応の数（押せる）。
    // 狭い帯は段で詰める: 余白 → 見出し（「拡大」「要対応」）を外す → PC の名前を短く → 印だけ（真ん中の詰め方 `FORMS` の後）
    let urgent = list::urgent_count(model, &|s| st.list_shows(model, s));
    // 取って確かめた新しい版（押すと入れ替えて開き直す）
    let update = st.update_ready.clone().map(|v| (tf("status.update", &[("v", &v)]), tf("status.update_hover", &[("v", &v)])));
    let zoom_full = tf("status.zoom", &[("z", &(st.zoom).to_string())]);
    let urgent_full = tf("status.urgent", &[("urgent", &(urgent).to_string())]);
    // PC ごと: 色つきの印（● 接続済み・○ 再接続中・× 接続できません・! ログイン切れ）＋名前。読み上げは「名前 様子」
    let pcs: Vec<(&str, Color32, String, String, String)> = st
        .ordered_pcs(model)
        .into_iter()
        .map(|pc| {
            let name = st.pc_label(model, &pc.id);
            let (mark, col, note) = list::link_view(skin, &pc.link);
            let when = match st.pc_last_connected.get(&pc.id) {
                Some(ms) => tf("status.last_connected", &[("at", &(super::settings::jst_label(*ms)).to_string()), ("ago", &(elapsed_label(model.now_ms, *ms)).to_string())]),
                None => t("status.no_record").to_owned(),
            };
            (mark, col, name.clone(), format!("{name} {note}"), format!("{name}: {note}{when}"))
        })
        .collect();
    let gap = ui.spacing().item_spacing.x;
    let right_at = |ui: &egui::Ui, level: u8| {
        let chip = if level >= 1 { 8.0 } else { 16.0 };
        let gap = if level >= 1 { 2.0 } else { gap };
        let zoom = if level >= 2 { format!("{}%", st.zoom) } else { zoom_full.clone() };
        let urgent_text = if level >= 2 { urgent.to_string() } else { urgent_full.clone() };
        let jobs: Vec<LayoutJob> = pcs
            .iter()
            .map(|(mark, col, name, _, _)| {
                let mut job = LayoutJob::default();
                job.append(mark, 0.0, TextFormat::simple(font.clone(), *col));
                if level < 4 {
                    // 長い PC 名は省略（読み上げ・乗せた時の説明は全文）
                    let short = if level >= 3 { short_name(name, PC_NAME_TIGHT_CHARS) } else { short_pc_name(name) };
                    job.append(&format!(" {short}"), 0.0, TextFormat::simple(font.clone(), skin.text_muted));
                }
                job
            })
            .collect();
        let chip_w = |t: &str| text_w(ui, &plain(t, skin.text_muted)) + chip;
        let w = jobs.iter().map(|j| text_w(ui, j) + chip + gap).sum::<f32>() + chip_w(&urgent_text) + gap + chip_w(&zoom) + update.as_ref().map_or(0.0, |(text, _)| chip_w(text) + gap);
        (w, jobs, zoom, urgent_text, gap, chip)
    };
    // 左の「PC ・ AI」（今の会話）。AI の種類は、隣の使用量と会話の頭のロゴで分かる＝ロゴを持たない AI だけ字で足す
    let left = sel.map(|s| {
        let pc_label = st.pc_label(model, &s.pc_id);
        if logo::brand(&s.ai).is_some() { plain(&pc_label, skin.text_muted) } else { plain(&tf("common.pair", &[("a", &pc_label), ("b", &(s.ai.label()).to_string())]), skin.text_muted) }
    });
    let left_w_full = left.as_ref().map_or(0.0, |l| text_w(ui, l) + 2.0 * pad);
    let galley_w = |j: &LayoutJob| text_w(ui, j);
    let measure = Measure { skin, text: &galley_w, pad, mark: mark_size };
    // 1 段で入る最初の段を選ぶ: ①②③（真ん中の詰め方）→ ④（左の PC 名・右の拡大率と PC 名を畳む）
    let steps: Vec<(Form, u8, bool)> = FORMS.iter().map(|&f| (f, 0, true)).chain((0..=4).map(|level| (FORMS[FORMS.len() - 1], level, false))).collect();
    let mid_room = |level: u8, with_left: bool| {
        let used = if with_left && left.is_some() { left_w_full + 2.0 + GAP } else { 0.0 };
        full.width() - gear.width() - used - right_at(ui, level).0 - GAP
    };
    let one_row = steps.into_iter().find(|&(form, level, with_left)| measure.total(&shown_in(&mid, context_text.as_ref(), form), form) <= mid_room(level, with_left));
    let two = one_row.is_none() && !mid.is_empty();
    // ⑤ 2 段: 右は上の段に入る所まで畳み、真ん中は下の段の幅いっぱいで詰め方を選ぶ。それでも入らない枠だけ「＋N」
    let (form, level, with_left, items) = match one_row {
        Some((form, level, with_left)) => (form, level, with_left, shown_in(&mid, context_text.as_ref(), form)),
        None => {
            let mut level = 0;
            while level < 4 && gear.width() + right_at(ui, level).0 + GAP > full.width() {
                level += 1;
            }
            let room = full.width() - 4.0;
            let form = FORMS[1..].iter().copied().find(|&f| measure.total(&shown_in(&mid, None, f), f) <= room).unwrap_or(FORMS[FORMS.len() - 1]);
            let more = |n: usize| plain(&tf("usage.more", &[("n", &n.to_string())]), skin.text_muted);
            let items = fold_overflow(&measure, shown_in(&mid, None, form), form, room, &more);
            (form, level, mid_room(level, true) >= 0.0, items)
        }
    };
    let rows = if two { 2 } else { 1 };
    if st.status_rows != rows {
        st.status_rows = rows;
        // 帯の高さは前の回の段の数で決まっている＝この回の描きは崩れる。捨てて描き直す
        ui.ctx().request_discard("下の帯の段の数が変わった");
        ui.ctx().request_repaint();
    }
    // 下の段（帯が 2 段の高さになった次のコマから）
    let second = (two && ui.max_rect().height() >= bar_h * 2.0 - 1.0).then(|| full.translate(egui::vec2(0.0, bar_h)));
    let (right_w, pc_jobs, zoom_text, urgent_text, right_gap, chip) = right_at(ui, level);
    let right_w = right_w.min(full.width() - gear.width());
    let right = Rect::from_min_max(egui::pos2(full.right() - right_w, full.top()), full.right_bottom());
    let inset = egui::vec2(0.0, super::skin::STATUS_FIELD_INSET);
    if skin.windowed() && !skin.double_edge() {
        skin.paint_field(ui.painter(), right.shrink2(inset));
    }
    // 右から並べる: 一番右が「要対応」
    let full_tip = |shown: &str, full: &str, tip: String| if shown == full { tip } else { format!("{full}\n{tip}") };
    let pc_ids: Vec<String> = st.ordered_pcs(model).into_iter().map(|pc| pc.id.clone()).collect();
    place_rtl(ui, right, |ui| {
        ui.spacing_mut().item_spacing.x = right_gap;
        if chip < 16.0 {
            ui.spacing_mut().button_padding.x = 2.0;
        }
        // 要対応が 0 の時は押せない見た目（灰色・手の形にしない・押しても何も起きない）
        if urgent > 0 {
            let job = LayoutJob::single_section(urgent_text.clone(), TextFormat::simple(font.clone(), skin.st_wait_text));
            let r = skin.chip_btn_job(ui, bar_h, job, &urgent_full).on_hover_text(full_tip(&urgent_text, &urgent_full, t("status.urgent_hover").to_owned()));
            if r.clicked() {
                if let Some(id) = list::next_urgent(model, st.selected(), &|s| st.list_shows(model, s)) {
                    st.settings_open = false;
                    st.select(id.to_owned());
                }
            }
        } else {
            skin.chip_label_off(ui, bar_h, &urgent_text, &urgent_full);
        }
        if let Some((text, hover)) = &update {
            if skin.chip_btn(ui, bar_h, text, skin.accent_text).on_hover_text(hover).clicked() {
                st.update_requested = true;
            }
        }
        let zoom_tip = tf("status.zoom_reset_hover", &[("ZOOM_DEFAULT", &(ZOOM_DEFAULT).to_string())]);
        let job = LayoutJob::single_section(zoom_text.clone(), TextFormat::simple(font.clone(), skin.text_muted));
        if skin.chip_btn_job(ui, bar_h, job, &zoom_full).on_hover_text(full_tip(&zoom_text, &zoom_full, zoom_tip)).clicked() {
            st.zoom = ZOOM_DEFAULT;
        }
        for ((job, (_, _, _, label, detail)), id) in pc_jobs.into_iter().zip(&pcs).zip(&pc_ids).rev() {
            let hover = format!("{label}\n{}", t("status.pc_hover"));
            let r = skin.chip_btn_job(ui, bar_h, job, label).on_hover_text(hover);
            if r.clicked() {
                st.notice = Some(detail.clone());
            }
            // 右クリック（指は長押し）で「画面を見る」
            r.context_menu(|ui| {
                if skin.btn(ui, true, t("remote.view_screen"), crate::ui::skin::BtnRole::Normal).clicked() {
                    st.open_remote(Some(id.clone()));
                    ui.ctx().request_repaint();
                    ui.close();
                }
            });
        }
    });

    // 左: 今の会話の PC・AI の種類。中: その PC の使用量・見ている会話のコンテキスト
    let mut left_w = -GAP; // 畳む＝何も描かず、真ん中の置き場の左端をウィンドウの左端にする
    if let Some(left) = left.filter(|_| with_left && left_w_full + 2.0 + GAP <= right.left() - lx) {
        left_w = left_w_full;
        skin.paint_field(ui.painter(), Rect::from_min_max(egui::pos2(lx, full.top()), egui::pos2(lx + left_w + 2.0, full.bottom())).shrink2(inset));
        place(ui, Rect::from_min_max(egui::pos2(lx + pad, full.top()), egui::pos2(lx + left_w + 2.0, full.bottom())), |ui| {
            ui.add(egui::Label::new(left).wrap_mode(egui::TextWrapMode::Extend));
        });
    }
    if items.is_empty() || (two && second.is_none()) {
        return right.left();
    }
    // 左と右の間の中央にまとめて置く
    let room = match second {
        Some(row) => Rect::from_min_max(egui::pos2(row.left() + 2.0, row.top()), egui::pos2(row.right() - 2.0, row.bottom())),
        None => Rect::from_min_max(egui::pos2(lx + left_w + GAP, full.top()), egui::pos2(right.left() - GAP, full.bottom())),
    };
    let galley_w = |j: &LayoutJob| text_w(ui, j);
    let measure = Measure { skin, text: &galley_w, pad, mark: mark_size };
    let widths: Vec<f32> = items.iter().map(|m| measure.item(m, form)).collect();
    let (gap, inner_gap) = (measure.gap(form), measure.inner_gap(form));
    let total = measure.total(&items, form);
    let mut x = room.left() + ((room.width() - total) / 2.0).max(0.0);
    for (m, w) in items.into_iter().zip(widths) {
        let item = Rect::from_min_max(egui::pos2(x, room.top()), egui::pos2(room.right().max(x + w), room.bottom()));
        match m {
            Mid::Text(j) => {
                skin.paint_field(ui.painter(), Rect::from_min_max(egui::pos2(x, room.top()), egui::pos2((x + w).min(room.right()), room.bottom())).shrink2(inset));
                place(ui, Rect::from_min_max(egui::pos2(x + pad, room.top()), egui::pos2(room.right().max(x + pad), room.bottom())), |ui| {
                    ui.set_clip_rect(room.intersect(ui.clip_rect()));
                    ui.add(egui::Label::new(j).truncate());
                });
            }
            Mid::More(j, all) => {
                skin.paint_field(ui.painter(), Rect::from_min_max(egui::pos2(x, room.top()), egui::pos2((x + w).min(room.right()), room.bottom())).shrink2(inset));
                place(ui, Rect::from_min_max(egui::pos2(x + pad, room.top()), egui::pos2(room.right().max(x + pad), room.bottom())), |ui| {
                    let r = ui.add(egui::Label::new(j).sense(egui::Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(&all);
                    egui::Popup::menu(&r).show(|ui| {
                        ui.add(egui::Label::new(egui::RichText::new(&all).color(skin.text_main)).wrap_mode(egui::TextWrapMode::Extend));
                    });
                });
            }
            m @ (Mid::Usage(_) | Mid::Ctx(_)) => {
                let (g, is_ctx) = match m {
                    Mid::Ctx(g) => (g, true),
                    Mid::Usage(g) => (g, false),
                    _ => unreachable!(),
                };
                place(ui, item, |ui| {
                    ui.set_clip_rect(room.intersect(ui.clip_rect()));
                    ui.spacing_mut().item_spacing.x = inner_gap;
                    let shown = g.mark.as_ref().is_some_and(|ai| logo::show(ui, skin, ai, mark_size, None).is_some());
                    if !shown {
                        ui.add(egui::Label::new(g.name).wrap_mode(egui::TextWrapMode::Extend));
                    }
                    let mut family = None;
                    for c in g.chips {
                        // Antigravity の Gemini と Claude/GPT の間は細い区切り（間の中に引く）
                        if family.is_some_and(|f| f != c.family) {
                            let x = ui.cursor().left() - inner_gap / 2.0;
                            let y = ui.max_rect().center().y;
                            ui.painter().vline(x, egui::Rangef::new(y - 7.0, y + 7.0), egui::Stroke::new(1.0, skin.border_strong));
                        }
                        family = Some(c.family);
                        if is_ctx {
                            skin.context_chip(ui, bar_h, c.job, c.percent, c.gray, &c.label, &c.hover);
                        } else {
                            let job = if form.compact { c.compact_job } else { c.job };
                            skin.usage_chip(ui, bar_h, job, c.percent, &c.label, &c.hover, form.tight);
                        }
                    }
                });
            }
        }
        x += w + gap;
    }
    right.left()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::skin::{CONTEXT_FULL_AT, UsageLevel, usage_level_at};

    /// コンテキストの割合は round(used/size×100)・0〜100 に丸める。ウィンドウの大きさが分からなければ割合を出さない（トークンの数だけ）。
    #[test]
    fn the_context_percent_is_rounded_clamped_and_absent_without_a_window_size() {
        let c = |used: u64, window: Option<u64>| ContextUsage { used, window, basis: Default::default() };
        assert_eq!(context_percent(&c(118_400, Some(200_000))), Some(59.0));
        assert_eq!(context_percent(&c(1, Some(200))), Some(1.0), "0.5% は四捨五入で 1");
        assert_eq!(context_percent(&c(250_000, Some(200_000))), Some(100.0), "100 を越えない");
        assert_eq!(context_percent(&c(5, Some(0))), None);
        assert_eq!(context_percent(&c(5, None)), None);
    }

    /// 使った量が不明（圧縮の直後）は数字もバーも出さない・ウィンドウが推定なら数字だけ。
    #[test]
    fn the_context_percent_is_absent_when_the_used_amount_is_unknown() {
        let c = |used: u64, window: Option<u64>, basis: CtxBasis| ContextUsage { used, window, basis };
        assert_eq!(context_percent(&c(0, Some(200_000), CtxBasis::UsedUnknown)), None, "不明は 0% にしない");
        // ウィンドウが推定でもバーは出す（推定のままの時は灰色の塗りで黄・赤にしない＝`UsageChip::gray`・「推定」つき）
        assert_eq!(context_percent(&c(100_000, Some(200_000), CtxBasis::Estimated)), Some(50.0));
        assert!(c(100_000, Some(200_000), CtxBasis::Estimated).is_estimate() && !c(250_000, Some(1_000_000), CtxBasis::Estimated).is_estimate() && !c(1, Some(5), CtxBasis::Exact).is_estimate());
        assert!(!c(0, None, CtxBasis::UsedUnknown).used_known() && c(1, None, CtxBasis::Exact).used_known());
    }

    /// コンテキストのバーは 80% で黄・90% で赤（使用量のバーは赤が 95%）。
    #[test]
    fn the_context_bar_turns_yellow_at_80_and_red_at_90() {
        assert_eq!(usage_level_at(79.0, CONTEXT_FULL_AT), UsageLevel::Normal);
        assert_eq!(usage_level_at(80.0, CONTEXT_FULL_AT), UsageLevel::Warn);
        assert_eq!(usage_level_at(89.0, CONTEXT_FULL_AT), UsageLevel::Warn);
        assert_eq!(usage_level_at(90.0, CONTEXT_FULL_AT), UsageLevel::Full);
        assert_eq!(crate::ui::skin::usage_level(90.0), UsageLevel::Warn, "使用量のバーは今のまま（赤は 95%）");
    }

    /// 英語や全スキンで、詰めた形は短い名前になって幅が減り、2 段の下の段でも入らない分は「+N」に数えて失わない。
    #[test]
    fn narrow_forms_shorten_names_and_never_lose_a_frame_in_every_skin() {
        use crate::ui::skin_data::SkinCatalog;
        let cat = SkinCatalog::builtin();
        let win = |l: &str, p: f32| UsageWin { label: l.into(), percent: p, resets_ms: None };
        let agy = PcUsage { name: "Antigravity".into(), wins: vec![win("Claude/GPT 週", 4.0), win("Gemini 週", 2.0), win("Claude/GPT 5時間", 3.0), win("Gemini 5時間", 1.0)] };
        pc_core::i18n::with_lang(pc_core::i18n::Lang::En, || {
            for e in cat.entries() {
                for dark in [false, true] {
                    let skin = e.skin(dark);
                    let agy = agy.clone();
                    let key = format!("{} dark={dark}", e.id.key());
                    let mut h = egui_kittest::Harness::builder().with_size([500.0, 40.0]).build_ui(move |ui| {
                        let font = egui::TextStyle::Small.resolve(ui.style());
                        let galley_w = |j: &LayoutJob| text_w(ui, j);
                        let m = Measure { skin: &skin, text: &galley_w, pad: 0.0, mark: 16.0 };
                        let g = usage_group(ui, &skin, &agy, 0);
                        assert_eq!(g.mark, Some(AiKind::Antigravity), "{key}: Antigravity のマーク");
                        let text = |j: &LayoutJob| j.text.clone();
                        assert_eq!(g.chips.iter().map(|c| text(&c.compact_job)).collect::<Vec<_>>(), ["5h 1%", "Wk 2%", "C/G 5h 3%", "C/G Wk 4%"], "{key}: 順と短い名前");
                        assert_eq!(g.chips.iter().map(|c| c.family).collect::<Vec<_>>(), [0, 0, 1, 1], "{key}");
                        let mid = vec![Mid::Usage(g)];
                        let widths: Vec<f32> = FORMS.iter().map(|&f| m.total(&shown_in(&mid, None, f), f)).collect();
                        assert!(widths.windows(2).all(|w| w[1] <= w[0]), "{key}: 詰めるほど狭い {widths:?}");
                        let form = FORMS[FORMS.len() - 1];
                        let more = |n: usize| LayoutJob::single_section(format!("+{n}"), TextFormat::simple(font.clone(), skin.text_muted));
                        for room in [widths[3], widths[3] * 0.6, widths[3] * 0.3, 1.0] {
                            let shown = fold_overflow(&m, mid.clone(), form, room, &more);
                            let chips: usize = shown.iter().map(|x| if let Mid::Usage(g) = x { g.chips.len() } else { 0 }).sum();
                            let hidden: usize = shown.iter().map(|x| if let Mid::More(_, all) = x { all.lines().count() } else { 0 }).sum();
                            assert_eq!(chips + hidden, 4, "{key}: 幅 {room} で枠を失った");
                        }
                    });
                    h.run();
                }
            }
        });
    }
}
