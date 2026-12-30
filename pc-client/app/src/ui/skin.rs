//! スキンの部品（色・枠の造形＝立体ベベル・タイトルバー・角丸を、役割の名前で読んで描く）。
//! スキンの値は**データだけ**（`skins/*.toml`・読み込みは `skin_data.rs`）。ここは並び・機能を持たず、値を読んで描くだけ。
//! 画面（`ui/*.rs`）は色・ボタン・枠をここの部品で作る（直に `Color32::from_rgb` や `Button::new` を書かない＝このファイルの試験 `ui_sources_do_not_bypass_the_skin` が止める）。

use crate::model::SessionState;
use eframe::egui::{self, Align2, Button, Color32, CornerRadius, CursorIcon, Frame, Margin, Painter, Rect, RichText, Sense, Stroke, Visuals, WidgetInfo};
use pc_core::i18n::t;

/// タッチの時の押せる所の高さの下限（点）。UI の決まり の「押せる所 44px 以上」（マウスの時は役割 `btn_height_mouse`＝既定 34）。
pub const TOUCH_H: f32 = 44.0;
/// 和文の行間（字の大きさに対する倍率）。本文 1.6 倍・補足（小さい字・等幅）1.45 倍。
pub const LINE_BODY: f32 = 1.6;
pub const LINE_SMALL: f32 = 1.45;

/// 本文の1行の高さ（点・今の字の大きさ×1.6）。長い文・Markdown の行に `line_height` として渡す。
pub fn body_line(ui: &egui::Ui) -> f32 {
    egui::TextStyle::Body.resolve(ui.style()).size * LINE_BODY
}

/// 補足（小さい字・等幅）の1行の高さ（点・今の字の大きさ×1.45）。
pub fn small_line(ui: &egui::Ui) -> f32 {
    egui::TextStyle::Small.resolve(ui.style()).size * LINE_SMALL
}

/// ターミナルの色（`pc_core::screen::Theme` の RGB＝設定の「ターミナルの配色」と PowerShell が出す色）を画面の色に。スキンの役割ではない（スキンに依らない）。
pub fn term_rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}
/// 字の大きさ（点）。UI の決まり の「補足 14px 以上・主ラベル 16〜17px」。
pub const FONT_SMALL: f32 = 14.0;
pub const FONT_BODY: f32 = 16.0;
pub const FONT_HEADING: f32 = 20.0;

/// 字の大きさの表（点）。本文を基準に、小さい字・見出しを本文との比（14:16・20:16＝1.25 倍）で動かす。段は4つ（見出し・本文・補足・等幅＝補足と同じ）。
/// 利用者は設定で本文を変える（既定 16）。UI の決まり の「14 以上」は既定と推しの範囲＝利用者が小さくするのは許す。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextSizes {
    pub small: f32,
    pub body: f32,
    pub heading: f32,
    /// ボタンの字（既定は本文と同じ）。
    pub button: f32,
    /// コード・ターミナルの等幅の字（既定は小さい字と同じ）。
    pub code: f32,
}

/// 見出し・小さい字・ボタンの字・コードの大きさのスライド（％・本文に合わせた今までの大きさに掛ける）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextScales {
    pub heading: u32,
    pub small: u32,
    pub button: u32,
    pub code: u32,
}

impl TextScales {
    pub const DEFAULT: TextScales = TextScales { heading: 100, small: 100, button: 100, code: 100 };
}

impl TextSizes {
    /// 既定（本文 16・小さい字 14・見出し 20）。
    pub const DEFAULT: TextSizes = TextSizes { small: FONT_SMALL, body: FONT_BODY, heading: FONT_HEADING, button: FONT_BODY, code: FONT_SMALL };

    /// 本文の大きさ（点）から、小さい字・見出しを比で出す（整数の点に丸める）。
    pub fn from_body(body: u32) -> TextSizes {
        let b = body as f32;
        let small = (b * FONT_SMALL / FONT_BODY).round();
        TextSizes { small, body: b, heading: (b * FONT_HEADING / FONT_BODY).round(), button: b, code: small }
    }

    /// 本文（点）と、見出し・小さい字・ボタンの字・コードのスライド（％）から、五つの大きさを出す。**それぞれ独立**＝見出し等は本文に引きずられず、
    /// ふだんの大きさ（見出し 20・小さい字 14・ボタン 16・コード 14）の％（整数の点に丸める・8 点より小さくしない）。
    pub fn from_scales(body: u32, s: TextScales) -> TextSizes {
        let k = |v: f32, pct: u32| (v * pct as f32 / 100.0).round().max(8.0);
        TextSizes { small: k(FONT_SMALL, s.small), body: body as f32, heading: k(FONT_HEADING, s.heading), button: k(FONT_BODY, s.button), code: k(FONT_SMALL, s.code) }
    }
}

/// 自前に描くアイコン（`Skin::paint_icon`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    /// 歯車（設定）。
    Gear,
    /// 左向きの矢印（戻る）。
    Back,
    /// 十字（新しい物を足す）。
    Plus,
    /// ×（閉じる）。
    Close,
    /// 右にパネルのあるウィンドウ（サイドバーの開け閉め）。
    Sidebar,
    /// 左にパネルのあるウィンドウ（左のサイドバーの開け閉め）。
    SidebarLeft,
    /// 縦に割ったウィンドウ（枠を分ける）。
    Split,
    /// 矢印が枠へ入る（引き継ぐ）。
    Handoff,
    /// 画面（PC で開く）。
    Monitor,
    /// 画面と矢印（「リモート」）。
    Remote,
    /// 3本の横線（表示レベル）。
    Lines,
    /// ふきだし（会話）。
    Chat,
    /// 右向きの山（畳んでいる）。
    ChevronRight,
    /// 下向きの山（開いている）。
    ChevronDown,
    /// 下向きの矢印（一番下へ）。
    ArrowDown,
    /// 3つの点（「⋯」）。
    More,
    /// 上向きの矢印（送信）。
    ArrowUp,
    /// 塗った角丸の四角（止める）。
    Stop,
    /// 稲妻（並んだ文を今すぐ送る）。
    Bolt,
    /// クリップ（添付）。
    Clip,
    /// 斜めの線（「/」のスキルの一覧）。
    Slash,
    /// 6つの点（つかんで動かす所）。
    Grip,
    /// えんぴつ（直す）。
    Pencil,
    /// チェック（答え済み）。
    Check,
    /// じょうご（絞り・一覧の分け方と並べる順）。
    Filter,
    /// マイク（声で入力）。
    Mic,
    /// 枠の中の「>_」（PC のターミナル）。
    Terminal,
    /// 「>」のウィンドウと右上へ出る矢印（その会話を PC のターミナルのウィンドウで開く）。
    TermOpen,
    /// 重なった2枚の紙（コピー）。
    Copy,
    /// 画びょう（ピン留め）。
    Pin,
    /// 受け皿へ矢印が入る（外のウィンドウを Wa-Ai のウィンドウへ戻す）。
    Dock,
    /// 回る矢印（自動で再起動）。
    Refresh,
}

/// 入力欄の箱の外側の余白（上下・点）。
pub const DOCK_PAD_Y: f32 = 6.0;
/// 入力欄の丸い「送信／止める」の一辺（点・マウス。タッチを見つけたら押せる高さ）。
pub const ROUND_BTN: f32 = 32.0;
/// 入力欄の上の「候補」のチップの高さ（点・UI の決まり の押せる所 44 以上・高さ固定＝候補が出入りしても入力欄は動かない）。
pub const SUG_CHIP_H: f32 = 44.0;
/// AI の候補のチップの頭に付ける小さい印の字と、読み上げ・試験の名前の頭（`AI の候補: 字`）。
pub const AI_MARK: &str = "AI";
pub fn ai_name() -> &'static str {
    t("skin.ai_name")
}
/// 入力欄の箱の中の、字の欄の最小の行数・最大の高さ（点）。
pub const INPUT_MIN_ROWS: usize = 2;
pub const INPUT_MAX_H: f32 = 208.0;

/// アイコンのボタン（`icon_tile`）の一辺の下限（点）。実際の一辺は、押せる高さ（マウス 34・タッチ 44）がこれより大きければそちら。
pub const ICON_TILE: f32 = 32.0;
/// 入力欄の下の補助の部品の大きさ（点・マウス）: モデル・エフォート・権限の選びの高さ／マイク・「/」・添付・送信・止めるの一辺。
/// タッチを見つけたら押せる高さまで上げる（`Skin::aux_chip_h`・`Skin::aux_btn`）。
pub const AUX_CHIP_H: f32 = 26.0;
/// 枠と枠の隙間（点・B6b）。4 枚で真ん中が `PANE_GAP_NARROW_BELOW` より狭ければ `PANE_GAP_NARROW`。
pub const PANE_GAP: f32 = 8.0;
pub const PANE_GAP_NARROW: f32 = 6.0;
pub const PANE_GAP_NARROW_BELOW: f32 = 900.0;
/// フォーカスの枠の頭の差し色の線の太さ（点）。
pub const PANE_FOCUS_LINE: f32 = 2.5;
/// 境目のつまみの大きさ（点）: ふだんの棒（2×24）・乗せた時の線の太さ（2）・つまみ（3×32）。
const HANDLE_IDLE_W: f32 = 2.0;
const HANDLE_IDLE_L: f32 = 24.0;
const HANDLE_LINE_W: f32 = 2.0;
const HANDLE_GRIP_W: f32 = 3.0;
const HANDLE_GRIP_L: f32 = 32.0;

/// 境目のつまみの様子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandleState {
    Idle,
    Hover,
    Drag,
}

/// 枠の見た目の値（和紙の明・暗・それ以外）。**数値はここ 1 か所**（`Skin::pane_look`）。割合は 0〜1・長さは点。
pub struct PaneLook {
    /// 枠の面の色と、フォーカスのある枠・無い枠の濃さ（0＝塗らない）。
    pub surface: Color32,
    pub surface_alpha: f32,
    pub surface_alpha_idle: f32,
    /// 縁の色・濃さ・太さ。
    pub edge: Color32,
    pub edge_alpha: f32,
    pub edge_w: f32,
    /// 影（0 なら無し）。
    pub shadow_offset: [i8; 2],
    pub shadow_blur: u8,
    pub shadow_color: Color32,
    pub shadow_alpha: f32,
    /// フォーカスのある枠の縁（差し色の濃さ・太さ）。
    pub focus_edge_alpha: f32,
    pub focus_edge_w: f32,
    /// 角の丸み。
    pub radius: u8,
    /// つまみ: ふだんの棒の濃さ・乗せた時の線・つまみ・ドラッグ中の濃さ。
    pub handle_idle_alpha: f32,
    pub handle_line_alpha: f32,
    pub handle_hover_alpha: f32,
    pub handle_drag_alpha: f32,
}

/// 和紙・明るい画面: 面 #FCF9F2 の 45%（フォーカスの無い枠 35%）・縁 #6E6254 の 32%・影 (0,1)・blur 6・#2B2318 の 8%。
pub static PANE_LOOK_WASHI_LIGHT: PaneLook = PaneLook {
    surface: Color32::from_rgb(0xFC, 0xF9, 0xF2),
    surface_alpha: 0.45,
    surface_alpha_idle: 0.35,
    edge: Color32::from_rgb(0x6E, 0x62, 0x54),
    edge_alpha: 0.32,
    edge_w: 1.0,
    shadow_offset: [0, 1],
    shadow_blur: 6,
    shadow_color: Color32::from_rgb(0x2B, 0x23, 0x18),
    shadow_alpha: 0.08,
    focus_edge_alpha: 0.55,
    focus_edge_w: 1.25,
    radius: 6,
    handle_idle_alpha: 0.18,
    handle_line_alpha: 0.55,
    handle_hover_alpha: 0.80,
    handle_drag_alpha: 0.90,
};

/// 和紙・暗い画面: 面 #2B2824 の 55%・縁 #D6CBB8 の 22%・影 (0,2)・blur 8・黒の 28%・フォーカスの縁は差し色の 60%・ふだんの棒は 15%。
pub static PANE_LOOK_WASHI_DARK: PaneLook = PaneLook {
    surface: Color32::from_rgb(0x2B, 0x28, 0x24),
    surface_alpha: 0.55,
    surface_alpha_idle: 0.55,
    edge: Color32::from_rgb(0xD6, 0xCB, 0xB8),
    edge_alpha: 0.22,
    edge_w: 1.0,
    shadow_offset: [0, 2],
    shadow_blur: 8,
    shadow_color: Color32::BLACK,
    shadow_alpha: 0.28,
    focus_edge_alpha: 0.60,
    focus_edge_w: 1.25,
    radius: 6,
    handle_idle_alpha: 0.15,
    handle_line_alpha: 0.55,
    handle_hover_alpha: 0.80,
    handle_drag_alpha: 0.90,
};

/// 和紙以外（フラット暖色など）: 面は塗らず（スキン自身の地）・縁だけ少し濃い線・影なし・角は四角。
pub static PANE_LOOK_PLAIN: PaneLook = PaneLook {
    surface: Color32::TRANSPARENT,
    surface_alpha: 0.0,
    surface_alpha_idle: 0.0,
    edge: Color32::from_rgb(0x6E, 0x62, 0x54),
    edge_alpha: 0.55,
    edge_w: 1.0,
    shadow_offset: [0, 0],
    shadow_blur: 0,
    shadow_color: Color32::TRANSPARENT,
    shadow_alpha: 0.0,
    focus_edge_alpha: 0.65,
    focus_edge_w: 1.25,
    radius: 0,
    handle_idle_alpha: 0.30,
    handle_line_alpha: 0.55,
    handle_hover_alpha: 0.80,
    handle_drag_alpha: 0.90,
};
pub const AUX_BTN: f32 = 28.0;
/// 会話の頭の高さ（点・以前の版で 48 → 36＝本文を広く）。
pub const HEAD_H: f32 = 36.0;
/// 画像のボタン・丸いボタンの見える大きさを、当たりの広さ（押せる一辺）より内へ寄せる量（上下左右・点）。
pub const BTN_INSET: f32 = 2.0;
/// 道具の行の高さ（点・マウス。タッチを見つけたら押せる高さ）。
pub const TOOL_ROW_H: f32 = 22.0;
/// 「↓ 新着」の丸薬の高さ（点・マウス。タッチを見つけたら押せる高さ）。
pub const PILL_H: f32 = 32.0;
/// 右のパネルのタブの高さ（点・マウス。タッチを見つけたら押せる高さ）。
pub const TAB_H: f32 = 34.0;
/// タブの字と、その右の数の丸薬の間（点）。
const TAB_BADGE_GAP: f32 = 5.0;
/// 許可・質問・計画のカード（`dock_card_frame`）の内側の余白（点・左右／上下）。98 のカードのタイトルバーは、この余白へはみ出して枠いっぱいに広がる。
pub const DOCK_CARD_PAD_X: f32 = 14.0;
pub const DOCK_CARD_PAD_Y: f32 = 12.0;
/// 98 のステータスバーの区切り枠を、バーの上下から内へ入れる分（点）。
pub const STATUS_FIELD_INSET: f32 = 3.0;
/// 使用量のチップ（下のバー）: 字の左右・上下の余白と最小幅（点・PC 版は広め）・乗せた時に塗りを濃くする量・0% 以外の塗りの最小の幅。
pub const USAGE_PAD_X: f32 = 8.0;
pub const USAGE_PAD_Y: f32 = 1.0;
pub const USAGE_MIN_W: f32 = 72.0;
/// 下のバーが足りない時の、使用量のチップの字の左右の余白（点・最小の幅は持たせない）。
pub const USAGE_PAD_X_TIGHT: f32 = 4.0;
pub const USAGE_HOVER_UP: f32 = 0.07;
pub const USAGE_FILL_MIN: f32 = 3.0;

/// 使用量の段（色の切り替え）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UsageLevel {
    /// 80% 未満。
    Normal,
    /// 80〜94%（注意）。
    Warn,
    /// 95% 以上（上限間近・到達）。
    Full,
}

/// 使った割合（0〜100）の段。
pub fn usage_level(percent: f32) -> UsageLevel {
    usage_level_at(percent, USAGE_FULL_AT)
}

/// 使用量の「赤」に入る割合（使用量のバー）。
pub const USAGE_FULL_AT: f32 = 95.0;
/// コンテキストのバーの「赤」に入る割合（Orca・T3 に倣う＝80% 黄・90% 赤）。
pub const CONTEXT_FULL_AT: f32 = 90.0;
/// コンテキストのふつうの時（0〜79%・上限が確か）の色＝藍（利用者）。全部の見た目で同じ・スマホも同じ 2 つの値。明るい地と暗い地。
/// 暗い地の藍が地に対して 3:1 に足りない見た目は、色相と彩度はそのまま明るさだけ必要な分上げる（`Skin::context_color`）。
pub const CONTEXT_BLUE_LIGHT: Color32 = Color32::from_rgb(0x16, 0x5E, 0x83);
/// `c` の色相と彩度（HSL）はそのまま、明るさ（L）を `up` だけ上げた色。
fn lighten(c: Color32, up: f32) -> Color32 {
    let [r, g, b] = [c.r(), c.g(), c.b()].map(|v| v as f32 / 255.0);
    let l = (r.max(g).max(b) + r.min(g).min(b)) / 2.0;
    let span = |l: f32| 1.0 - (2.0 * l - 1.0).abs();
    let new_l = (l + up).min(1.0);
    let k = if span(l) > 0.0 { span(new_l) / span(l) } else { 0.0 };
    let [r, g, b] = [r, g, b].map(|v| ((new_l + (v - l) * k) * 255.0).round() as u8);
    Color32::from_rgb(r, g, b)
}

/// WCAG の相対輝度から出すコントラスト比。
pub fn contrast(a: Color32, b: Color32) -> f32 {
    let lum = |c: Color32| {
        let f = |v: u8| {
            let v = v as f32 / 255.0;
            if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
    };
    let (la, lb) = (lum(a), lum(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// レトロウィンドウの横タブの間（点）。
const RETRO_TAB_GAP: f32 = 4.0;

/// 選びのボタンの中の字と字・画像の間（点）。
const CHIP_GAP: f32 = 5.0;

/// 選びのボタンの詰め具合。
#[derive(Clone, Copy, Debug)]
pub struct ChipFit {
    /// 左右の余白・右の下向きの画像の大きさ（点）。
    pub pad: f32,
    pub chev: f32,
    /// 見出し（「モデル」等）を出すか。外しても読み上げの名前は全部の字。
    pub caption: bool,
    /// 値の字の幅の上限（超える分は「…」）。
    pub max_val: f32,
}

impl ChipFit {
    pub const DEFAULT: ChipFit = ChipFit { pad: 8.0, chev: 11.0, caption: true, max_val: 260.0 };
}

/// 「詳細」のコンテキストの棒の高さ（点）。
const CONTEXT_BAR_H: f32 = 12.0;
pub const CONTEXT_BLUE_DARK: Color32 = Color32::from_rgb(0x3E, 0x80, 0xA3);

/// 使った割合（0〜100）の段。黄は 80%・赤は `full_at`（使用量は 95%・コンテキストは 90%）。
pub fn usage_level_at(percent: f32, full_at: f32) -> UsageLevel {
    if percent >= full_at {
        UsageLevel::Full
    } else if percent >= 80.0 {
        UsageLevel::Warn
    } else {
        UsageLevel::Normal
    }
}

/// 割合（0〜100）→ 塗りの幅（点）。0%（と数でない値）は 0・それ以外は最小 3 点・100% 以上は全幅。
pub fn usage_fill_px(percent: f32, width: f32) -> f32 {
    if !(percent > 0.0) || width <= 0.0 {
        return 0.0;
    }
    (width * percent.min(100.0) / 100.0).max(USAGE_FILL_MIN).min(width)
}
/// ボタンの意味合い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BtnRole {
    Normal,
    Primary,
    Success,
    Danger,
}

/// 98 の縁の形（`Skin::paint_edge`）。浮き＝ボタン・カード・ダイアログ／凹み＝入力欄・一覧と会話の箱／溝＝グループの枠・区切り。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Raised,
    Sunken,
    Groove,
}

/// 縁の形（役割 `bevel`・`bevel_double` から決まる）。なし＝枠線だけ（平ら）／一重＝立体の縁（浮き・凹み）／二重＝98.css の外＋内の縁。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdgeStyle {
    None,
    Single,
    Double,
}

/// タイトルバーの形（役割 `title_bar`・`bg_title`・`bg_title_end` から決まる）。なし／単色／横グラデーション。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TitleStyle {
    None,
    Solid,
    Gradient,
}

/// 選んだ行・カードの形（役割 `select_style`）。帯＝薄い地＋左に `accent` の細い帯（今までの形）／濃紺地に白字＝98 の Highlight／薄い青に濃紺の縁＝レトロウィンドウ。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SelectStyle {
    #[default]
    Bar,
    Solid,
    Soft,
}

/// 1つのスキン＋明暗が決める描画定数の組（役割の名前と値）。欄の名前が `skins/*.toml` の役割の名前。
#[derive(Clone, Copy, Debug)]
pub struct Skin {
    pub dark: bool,
    /// タッチを見つけた後か（役割ではなく実行中の状態）。true の間、押せる所の高さは `btn_height`（タッチ）・false は `btn_height_mouse`。
    pub touch_mode: bool,
    /// 和紙のスキンか（明暗のどちらか一方が `washi = true` なら、暗い画面も含めて true。状態の印で筆画像を使う見分け・役割ではなく `SkinCatalog::build` が入れる）。
    pub washi_skin: bool,
    pub bevel: bool,
    pub title_bar: bool,
    /// 縁を二重（外の線＋内の線＝98.css の形）で描くか。false は今までの一重。
    pub bevel_double: bool,
    /// 主のボタン（`BtnRole::Primary`）の外側に `outline_color` の 1px（物理ピクセル）の枠を足すか。
    pub btn_default_outline: bool,
    /// 地（会話・一覧・右のパネルの背景）に和紙の画像を敷くか（スマホの「和紙」と同じ・明るい画面だけ true・暗い画面は地の色を塗るだけ）。true の間、`app_frame` が画像を並べて敷き、地の枠は画像の上にベールを重ねる（`ground_fill`）。
    pub washi: bool,
    /// カード・吹き出し・ボタンを薄い影で浮かせ、押すと影を消して 1 点沈めるか（スマホの Wa-Ai の「薄い影で浮かせ・押すと少し沈む」・和紙のスキンだけ true）。影は `lift_shadow`。
    pub lift: bool,
    /// 選んだ行・カードの形（役割）。
    pub select_style: SelectStyle,
    pub rounding: u8,
    /// 差分の細い棒など、小さな物の角の丸み。
    pub bar_rounding: u8,
    /// 押せる所の高さ・タッチ用（旧名のまま・44 以上）。今使う高さは `hit()`。
    pub btn_height: f32,
    /// 押せる所の高さ・マウス用（既定 34）。
    pub btn_height_mouse: f32,
    pub msg_max_width: f32,
    /// 字の間・余白の詰め具合（倍率・既定 1.0）。画面が書く余白（`Skin::sp`）に掛かる。ウィンドウの外・中の余白と一覧の行の高さは下の3つが別に持つ。
    pub space_scale: f32,
    /// ウィンドウとウィンドウ・ウィンドウと画面の端の間（点）。
    pub gap_window: f32,
    /// ウィンドウの中の余白（点）。タイトルバーと中身はウィンドウの縁からこれだけ内に置く。
    pub pad_window: f32,
    /// 一覧の会話の行の高さの下限（点）。
    pub row_h_list: f32,
    /// 和紙の画像の上に重ねる地のベール（明るい和紙だけ使う・`#RRGGBBAA` の AA が濃さ＝画像の透け具合）。地の枠はこれで塗る（`ground_fill`）。和紙のスキンはスマホと同じ濃さにするため完全に透明（重ねる色なし）。
    pub washi_veil: Color32,
    pub bg_base: Color32,
    pub bg_panel: Color32,
    pub bg_card: Color32,
    pub bg_elev: Color32,
    pub bg_input: Color32,
    pub bg_user: Color32,
    pub bg_title: Color32,
    /// タイトルバーの右端の色（`bg_title` と同じなら単色・違えば左から右への横グラデーション）。
    pub bg_title_end: Color32,
    pub title_fg: Color32,
    pub border_sub: Color32,
    pub border_strong: Color32,
    /// 旧名（一重の縁の明・暗）。スキンの値を読む時は、ここから新しい役割（下の4つ）を作る（`skin_data.rs` の `Theme::apply`）。描くのは下の4つ。
    pub bevel_hi: Color32,
    pub bevel_lo: Color32,
    /// 縁の色。浮きの時、外の線の左上・右下と内の線の左上・右下（凹みは明暗が入れ替わる）。一重の時は外の線の色だけを使う。
    pub bevel_outer_hi: Color32,
    pub bevel_inner_hi: Color32,
    pub bevel_outer_lo: Color32,
    pub bevel_inner_lo: Color32,
    /// 主のボタンの外枠の色（`btn_default_outline` の時）。
    pub outline_color: Color32,
    pub text_main: Color32,
    pub text_muted: Color32,
    pub text_faint: Color32,
    pub accent: Color32,
    pub accent_fg: Color32,
    /// 字・線に使う主の色（リンク・見出し・押せる字）。塗り（`accent`）と別＝暗い画面で主の塗りが字には暗い時、字だけ明るくする。
    pub accent_text: Color32,
    pub accent_soft: Color32,
    pub st_wait: Color32,
    /// 「待ち」の色を**字**に使う時の色（要対応 N・使用量の琥珀・「スマホで答えてください」）。印・塗り（`st_wait`）と別＝明るい画面で橙の字が地に 4.5:1 に届かない時、字だけ濃くする。
    pub st_wait_text: Color32,
    pub st_attn: Color32,
    pub st_work: Color32,
    pub st_fail: Color32,
    pub st_done: Color32,
    pub danger: Color32,
    pub danger_soft: Color32,
    pub success: Color32,
    pub success_soft: Color32,
}

/// 点の値を、物理ピクセルの整数の位置にそろえる（125%・150% でも線がにじまない）。
pub(super) fn snap(v: f32, pixels_per_point: f32) -> f32 {
    (v * pixels_per_point).round() / pixels_per_point
}

/// 2色を割合 `t`（0〜1・`a` の割合）で混ぜる。
fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 * t + y as f32 * (1.0 - t)).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

pub(super) fn snap_rect(r: Rect, pixels_per_point: f32) -> Rect {
    Rect::from_min_max(
        egui::pos2(snap(r.min.x, pixels_per_point), snap(r.min.y, pixels_per_point)),
        egui::pos2(snap(r.max.x, pixels_per_point), snap(r.max.y, pixels_per_point)),
    )
}

/// 箱の縁の4本（上・左は `tl`・下・右は `br`・太さ `px`）。下と右は上と左より後＝角は下・右の色が上に乗る。
fn ring(r: Rect, tl: Color32, br: Color32, px: f32) -> [(Rect, Color32); 4] {
    [
        (Rect::from_min_max(r.min, egui::pos2(r.max.x, r.min.y + px)), tl),
        (Rect::from_min_max(r.min, egui::pos2(r.min.x + px, r.max.y)), tl),
        (Rect::from_min_max(egui::pos2(r.min.x, r.max.y - px), r.max), br),
        (Rect::from_min_max(egui::pos2(r.max.x - px, r.min.y), r.max), br),
    ]
}

impl Skin {
    /// 地の枠の塗り。和紙の間は、`app_frame` が先に敷いた和紙の画像の上に `washi_veil` を重ねる（和紙のスキンは完全に透明＝スマホと同じ濃さで画像がそのまま見える）。地と同じ色（`bg_base`・`bg_panel`）の枠だけで、窪み・カードなど別の色の面はそのまま。
    pub fn ground_fill(&self, c: Color32) -> Color32 {
        if self.washi && (c == self.bg_base || c == self.bg_panel) { self.washi_veil } else { c }
    }

    /// 浮かせる影（スマホの Wa-Ai の elevation 3dp 相当の薄い影）。`lift` でないスキンは影なし。
    pub fn lift_shadow(&self) -> egui::Shadow {
        if !self.lift {
            return egui::Shadow::NONE;
        }
        egui::Shadow { offset: [0, 2], blur: 6, spread: 0, color: Color32::from_black_alpha(if self.dark { 110 } else { 40 }) }
    }

    /// 浮かせる影の図形（`rect` の下に敷く）。`lift` でない時は何も描かない。
    pub fn lift_shape(&self, rect: Rect, radius: CornerRadius) -> egui::Shape {
        if !self.lift {
            return egui::Shape::Noop;
        }
        self.lift_shadow().as_shape(rect, radius).into()
    }

    /// 押している間の沈み（点）: `lift` のスキンは 1 点下へ・影は消す。ほかのスキンは 0。
    pub fn lift_sink(&self, pressed: bool) -> f32 {
        if self.lift && pressed { 1.0 } else { 0.0 }
    }

    /// 押せる物の本体の枠（`rect`）: 押している間は `lift_sink` だけ下げる。影は押していない時だけ下に敷く。
    fn lifted_body(&self, painter: &Painter, rect: Rect, radius: CornerRadius, pressed: bool) -> Rect {
        if !self.lift {
            return rect;
        }
        if !pressed {
            painter.add(self.lift_shape(rect, radius));
        }
        rect.translate(egui::vec2(0.0, self.lift_sink(pressed)))
    }

    /// 字の間・余白（点）。スキンの詰め具合（`space_scale`）を掛ける。画面は余白の数字を直に書かず、これを通す。
    pub fn sp(&self, v: f32) -> f32 {
        v * self.space_scale
    }

    /// 余白（左右 `x`・上下 `y` 点）。`sp` と同じく詰め具合を掛ける。
    pub fn margin_xy(&self, x: f32, y: f32) -> Margin {
        Margin::symmetric(self.sp(x).round() as i8, self.sp(y).round() as i8)
    }

    /// 余白（四方 `v` 点）。
    pub fn margin_all(&self, v: f32) -> Margin {
        Margin::same(self.sp(v).round() as i8)
    }

    /// 余白（左・右・上・下の点）。
    pub fn margin_lrtb(&self, l: f32, r: f32, t: f32, b: f32) -> Margin {
        Margin { left: self.sp(l).round() as i8, right: self.sp(r).round() as i8, top: self.sp(t).round() as i8, bottom: self.sp(b).round() as i8 }
    }

    /// 今の押せる所の高さ（点）: タッチを見つけた後は `btn_height`（44）・それまでのマウスは `btn_height_mouse`（34）。
    pub fn hit(&self) -> f32 {
        if self.touch_mode { self.btn_height } else { self.btn_height_mouse }
    }

    /// 縁の形。`bevel` が false ならなし・`bevel_double` なら二重・そうでなければ一重。
    pub fn edge_style(&self) -> EdgeStyle {
        if !self.bevel {
            EdgeStyle::None
        } else if self.bevel_double {
            EdgeStyle::Double
        } else {
            EdgeStyle::Single
        }
    }

    /// タイトルバーの形。`title_bar` が false ならなし・左右の色が違えば横グラデーション・同じなら単色。
    pub fn title_style(&self) -> TitleStyle {
        if !self.title_bar {
            TitleStyle::None
        } else if self.title_is_gradient() {
            TitleStyle::Gradient
        } else {
            TitleStyle::Solid
        }
    }

    /// 二重の縁（98.css の形）か。true の間、枠は線でなく縁（`paint_edge`）で描き、角は 0・ボタンは自前の描き方（押すと凹み・字が 1px ずれる）。
    pub fn double_edge(&self) -> bool {
        self.edge_style() == EdgeStyle::Double
    }

    /// ウィンドウ（タイトルバー付きの立体の箱）で描くか: 立体の縁（一重＝レトロウィンドウ・二重＝98）＋タイトルバーのあるスキン。ほかのスキンは今まで通り。
    pub fn windowed(&self) -> bool {
        self.edge_style() != EdgeStyle::None && self.title_style() != TitleStyle::None
    }

    /// 選んだ行の地（98 の Highlight＝タイトルバーの左端と同じ色）と、その上の字（白）。濃紺地に白字でない形では使わない（字は本文の色）。
    pub fn select_bg(&self) -> Color32 {
        self.bg_title
    }

    pub fn select_fg(&self) -> Color32 {
        if self.select_style == SelectStyle::Solid { self.title_fg } else { self.text_main }
    }

    /// 見出し（設定・新しい会話）の字の色: タイトルバーのあるスキンはバーの上＝`title_fg`・それ以外は本文の色。
    pub fn head_color(&self) -> Color32 {
        if self.title_style() != TitleStyle::None { self.title_fg } else { self.text_main }
    }

    /// 白地の箱（一覧・会話）の上で、乗せた行に付ける薄い地。98 は #DFDFDF 系（自分の発言と同じ）・それ以外は `bg_elev`。
    pub fn hover_fill(&self) -> Color32 {
        if self.double_edge() { self.bg_user } else { self.bg_elev }
    }

    /// 枠線の太さ（点）: 98 は物理 1px（125% でもにじまない）・それ以外は今までの 1。
    fn line_w(&self, pixels_per_point: f32) -> f32 {
        if self.double_edge() { 1.0 / pixels_per_point } else { 1.0 }
    }

    /// egui 全体の配色と角丸をスキンに合わせる（そのフレームの ui にも即時反映する）。
    pub fn apply_visuals(&self, ui: &mut egui::Ui, sizes: TextSizes) {
        let mut v = if self.dark { Visuals::dark() } else { Visuals::light() };
        let r = CornerRadius::same(self.rounding);
        let w = self.line_w(ui.ctx().pixels_per_point());
        v.panel_fill = self.bg_panel;
        v.window_fill = self.bg_card;
        v.extreme_bg_color = self.bg_input;
        v.faint_bg_color = self.bg_elev;
        v.override_text_color = Some(self.text_main);
        v.weak_text_color = Some(self.text_faint);
        v.selection.bg_fill = self.accent_soft;
        v.selection.stroke = Stroke::new(1.0, self.accent);

        v.widgets.noninteractive.bg_fill = self.bg_panel;
        v.widgets.noninteractive.weak_bg_fill = self.bg_card;
        v.widgets.noninteractive.bg_stroke = Stroke::new(w, self.border_sub);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, self.text_main);
        v.widgets.noninteractive.corner_radius = r;

        v.widgets.inactive.bg_fill = self.bg_elev;
        v.widgets.inactive.weak_bg_fill = self.bg_elev;
        v.widgets.inactive.bg_stroke = Stroke::new(w, self.border_sub);
        v.widgets.inactive.fg_stroke = Stroke::new(1.0, self.text_main);
        v.widgets.inactive.corner_radius = r;

        v.widgets.hovered.bg_fill = self.bg_elev;
        v.widgets.hovered.weak_bg_fill = self.bg_elev;
        v.widgets.hovered.bg_stroke = Stroke::new(w, self.border_strong);
        v.widgets.hovered.fg_stroke = Stroke::new(1.0, self.text_main);
        v.widgets.hovered.corner_radius = r;

        v.widgets.active.bg_fill = self.accent_soft;
        v.widgets.active.weak_bg_fill = self.accent_soft;
        v.widgets.active.bg_stroke = Stroke::new(if self.double_edge() { w } else { 1.5 }, self.accent);
        v.widgets.active.fg_stroke = Stroke::new(1.0, self.text_main);
        v.widgets.active.corner_radius = r;

        if self.double_edge() {
            // 98: 乗せても広がらない・ウィンドウとメニューは角 0 で影なし（メニューの枠は黒の 1px）・字の選びの地は選んだ行の色を白（暗い画面は黒）に薄めた色
            for wv in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] {
                wv.expansion = 0.0;
            }
            v.window_corner_radius = r;
            v.menu_corner_radius = r;
            v.window_shadow = egui::Shadow::NONE;
            v.popup_shadow = egui::Shadow::NONE;
            v.window_stroke = Stroke::new(w, self.outline_color);
            v.selection.bg_fill = mix(self.select_bg(), self.bg_input, if self.dark { 0.6 } else { 0.25 });
        }

        ui.ctx().set_theme(if self.dark { egui::Theme::Dark } else { egui::Theme::Light });
        ui.ctx().set_visuals(v.clone());
        ui.style_mut().visuals = v;

        // 字の大きさ（egui の既定は小さい字 9・本文 13 で読みにくい＝UI の決まり の 14px 以上にそろえる・利用者が設定で変えられる）
        let styles = Self::text_styles(sizes);
        ui.ctx().all_styles_mut(|s| s.text_styles = styles.clone());
        ui.style_mut().text_styles = styles;
        // スクロールバーの太さ・形（四角い溝のスキンは固い太めの棒・ほかは egui の今のまま。描き足しは `Skin::scroll`）
        let scroll = self.scroll_style();
        ui.ctx().all_styles_mut(|s| s.spacing.scroll = scroll);
        ui.style_mut().spacing.scroll = scroll;
    }

    /// 字の大きさの表。小さい字（`.small()`）＝補足・状態・発言者、本文・ボタン、見出し、等幅（小さい字と同じ大きさ）。
    fn text_styles(sizes: TextSizes) -> std::collections::BTreeMap<egui::TextStyle, egui::FontId> {
        use egui::{FontFamily::{Monospace, Proportional}, FontId, TextStyle};
        [
            (TextStyle::Small, FontId::new(sizes.small, Proportional)),
            (TextStyle::Body, FontId::new(sizes.body, Proportional)),
            (TextStyle::Button, FontId::new(sizes.button, Proportional)),
            (TextStyle::Heading, FontId::new(sizes.heading, Proportional)),
            (TextStyle::Monospace, FontId::new(sizes.code, Monospace)),
        ]
        .into()
    }

    /// クラシック OS の立体ベベル（raised=true で浮き、false で凹み）を描く。
    /// `bevel_double` の時は二重（外＋内・物理ピクセルにそろえた 1px の線8本）。そうでなければ今までの一重（見た目を変えない）。
    pub fn paint_bevel(&self, painter: &Painter, rect: Rect, raised: bool) {
        if !self.bevel || rect.width() < 4.0 || rect.height() < 4.0 {
            return;
        }
        if self.bevel_double {
            for (r, c) in self.bevel_pieces(rect, raised, painter.ctx().pixels_per_point()) {
                painter.rect_filled(r, CornerRadius::ZERO, c);
            }
            return;
        }
        let r = rect.shrink(0.5);
        let (tl, br) = if raised { (self.bevel_outer_hi, self.bevel_outer_lo) } else { (self.bevel_outer_lo, self.bevel_outer_hi) };
        let s_tl = Stroke::new(1.5, tl);
        let s_br = Stroke::new(1.5, br);
        painter.line_segment([r.left_top(), r.right_top()], s_tl);
        painter.line_segment([r.left_top(), r.left_bottom()], s_tl);
        painter.line_segment([r.left_bottom(), r.right_bottom()], s_br);
        painter.line_segment([r.right_top(), r.right_bottom()], s_br);
    }

    /// 二重の縁の線（箱と色）を、物理ピクセルにそろえて並べる。`bevel_double` でない・小さすぎる箱は空。
    /// 98.css の形: 浮き＝外 左上 outer_hi／右下 outer_lo・内 左上 inner_hi／右下 inner_lo（凹みは入れ替え）。
    /// 順は 外 左上（上・左）→ 外 右下（下・右）→ 内 左上 → 内 右下（角は右下の色が上に乗る）＝全部で8本・太さは物理 1px。
    pub fn bevel_pieces(&self, rect: Rect, raised: bool, pixels_per_point: f32) -> Vec<(Rect, Color32)> {
        if !self.bevel || !self.bevel_double || rect.width() < 4.0 || rect.height() < 4.0 {
            return Vec::new();
        }
        let px = 1.0 / pixels_per_point;
        let outer = snap_rect(rect, pixels_per_point);
        let inner = outer.shrink(px);
        let ((o_tl, i_tl), (o_br, i_br)) = if raised {
            ((self.bevel_outer_hi, self.bevel_inner_hi), (self.bevel_outer_lo, self.bevel_inner_lo))
        } else {
            ((self.bevel_outer_lo, self.bevel_inner_lo), (self.bevel_outer_hi, self.bevel_inner_hi))
        };
        let mut out = Vec::with_capacity(8);
        for (r, tl, br) in [(outer, o_tl, o_br), (inner, i_tl, i_br)] {
            out.extend(ring(r, tl, br, px));
        }
        out
    }

    /// 溝（グループの枠・98 の etched）の線: 外の輪は 左上 `bevel_inner_lo`（灰）／右下 `bevel_outer_hi`（白）・内の輪は逆。物理 1px・全部で8本。
    pub fn groove_pieces(&self, rect: Rect, pixels_per_point: f32) -> Vec<(Rect, Color32)> {
        if !self.double_edge() || rect.width() < 4.0 || rect.height() < 4.0 {
            return Vec::new();
        }
        let px = 1.0 / pixels_per_point;
        let outer = snap_rect(rect, pixels_per_point);
        let inner = outer.shrink(px);
        let mut out = Vec::with_capacity(8);
        out.extend(ring(outer, self.bevel_inner_lo, self.bevel_outer_hi, px));
        out.extend(ring(inner, self.bevel_outer_hi, self.bevel_inner_lo, px));
        out
    }

    /// 1px の凹みの縁（ステータスバーの区切りの枠）: 98 は左上 `bevel_inner_lo`・右下 `bevel_inner_hi`、レトロウィンドウは左上 `bevel_outer_lo`・右下 `bevel_outer_hi`。物理 1px・4本。
    pub fn field_pieces(&self, rect: Rect, pixels_per_point: f32) -> Vec<(Rect, Color32)> {
        if !(self.double_edge() || self.windowed()) || rect.width() < 3.0 || rect.height() < 3.0 {
            return Vec::new();
        }
        let (tl, br) = if self.double_edge() { (self.bevel_inner_lo, self.bevel_inner_hi) } else { (self.bevel_outer_lo, self.bevel_outer_hi) };
        ring(snap_rect(rect, pixels_per_point), tl, br, 1.0 / pixels_per_point).to_vec()
    }

    /// 横の溝の線（区切り）: 上の 1px が `bevel_inner_lo`・下の 1px が `bevel_outer_hi`。`y` は上の線の位置（物理ピクセルにそろえる）。
    pub fn etched_line_pieces(&self, left: f32, right: f32, y: f32, pixels_per_point: f32) -> [(Rect, Color32); 2] {
        let px = 1.0 / pixels_per_point;
        let top = snap(y, pixels_per_point);
        [
            (Rect::from_min_max(egui::pos2(left, top), egui::pos2(right, top + px)), self.bevel_inner_lo),
            (Rect::from_min_max(egui::pos2(left, top + px), egui::pos2(right, top + 2.0 * px)), self.bevel_outer_hi),
        ]
    }

    /// 98・レトロウィンドウの縁を描く（浮き・凹み・溝）。それ以外のスキンは何もしない（今までの枠線のまま）。
    pub fn paint_edge(&self, painter: &Painter, rect: Rect, edge: Edge) {
        if self.double_edge() {
            match edge {
                Edge::Raised => self.paint_bevel(painter, rect, true),
                Edge::Sunken => self.paint_bevel(painter, rect, false),
                Edge::Groove => {
                    for (r, c) in self.groove_pieces(rect, painter.ctx().pixels_per_point()) {
                        painter.rect_filled(r, CornerRadius::ZERO, c);
                    }
                }
            }
            return;
        }
        // ウィンドウ（レトロウィンドウ）: 浮き・溝の箱はウィンドウの縁（外の線＋立体の縁）・凹みは凹みの立体の縁
        if self.windowed() {
            match edge {
                Edge::Raised | Edge::Groove => self.paint_window_edge(painter, rect),
                Edge::Sunken => self.paint_sunken_edge(painter, rect),
            }
        }
    }

    /// ステータスバーの区切り（1px の凹み）を描く。98 でなければ何もしない。
    pub fn paint_field(&self, painter: &Painter, rect: Rect) {
        for (r, c) in self.field_pieces(rect, painter.ctx().pixels_per_point()) {
            painter.rect_filled(r, CornerRadius::ZERO, c);
        }
    }

    /// 枠を出して、98 なら縁も描く（それ以外は枠だけ）。窪み・溝・浮きの枠はこれで出す。
    pub fn show_framed<R>(&self, ui: &mut egui::Ui, frame: Frame, edge: Edge, add: impl FnOnce(&mut egui::Ui) -> R) -> egui::InnerResponse<R> {
        let out = frame.show(ui, add);
        self.paint_edge(ui.painter(), out.response.rect, edge);
        out
    }

    /// 区切りの線。98 は溝（灰＋白の 2px・横いっぱい）・それ以外は今までの線（`spacing` を決めた時は `Separator::spacing`）。
    pub fn separator(&self, ui: &mut egui::Ui, spacing: Option<f32>) {
        if !self.double_edge() {
            match spacing {
                Some(s) => ui.add(egui::Separator::default().spacing(s)),
                None => ui.separator(),
            };
            return;
        }
        let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), spacing.unwrap_or(6.0).max(2.0)), Sense::hover());
        let ppp = ui.ctx().pixels_per_point();
        for (r, c) in self.etched_line_pieces(rect.left(), rect.right(), rect.center().y - 1.0 / ppp, ppp) {
            ui.painter().rect_filled(r, CornerRadius::ZERO, c);
        }
    }

    /// 白地の凹みの箱（98 の一覧・会話の流れ）。98 でなければ中身をそのまま出す（箱なし）。中の幅・高さは残りいっぱい。
    pub fn list_box<R>(&self, ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
        if !self.double_edge() {
            return add(ui);
        }
        self.show_framed(ui, Frame::new().fill(self.bg_input).inner_margin(Margin::same(3)), Edge::Sunken, add).inner
    }

    /// 主のボタンの黒い外枠（物理 1px・ボタンの箱のすぐ外側）。上・下・左・右の4本（重ならない）。
    pub fn outline_pieces(&self, rect: Rect, pixels_per_point: f32) -> [Rect; 4] {
        let px = 1.0 / pixels_per_point;
        let o = snap_rect(rect, pixels_per_point).expand(px);
        [
            Rect::from_min_max(o.min, egui::pos2(o.max.x, o.min.y + px)),
            Rect::from_min_max(egui::pos2(o.min.x, o.max.y - px), o.max),
            Rect::from_min_max(egui::pos2(o.min.x, o.min.y + px), egui::pos2(o.min.x + px, o.max.y - px)),
            Rect::from_min_max(egui::pos2(o.max.x - px, o.min.y + px), egui::pos2(o.max.x, o.max.y - px)),
        ]
    }

    /// タイトルバーが横グラデーション（左 `bg_title`・右 `bg_title_end`）か。同じ色なら今までの単色。
    pub fn title_is_gradient(&self) -> bool {
        self.bg_title != self.bg_title_end
    }

    /// タイトルバーの横グラデーション（頂点4つ・三角形2つ）。左の2頂点が `left`・右の2頂点が `right`。
    pub fn title_gradient_mesh_colors(&self, rect: Rect, left: Color32, right: Color32) -> egui::Mesh {
        let mut m = egui::Mesh::default();
        m.colored_vertex(rect.left_top(), left);
        m.colored_vertex(rect.right_top(), right);
        m.colored_vertex(rect.right_bottom(), right);
        m.colored_vertex(rect.left_bottom(), left);
        m.add_triangle(0, 1, 2);
        m.add_triangle(0, 2, 3);
        m
    }

    /// タイトルバーの横グラデーション（頂点4つ・三角形2つ）。左の2頂点が `bg_title`・右の2頂点が `bg_title_end`。
    pub fn title_gradient_mesh(&self, rect: Rect) -> egui::Mesh {
        self.title_gradient_mesh_colors(rect, self.bg_title, self.bg_title_end)
    }

    /// 枠線（`Stroke`）。98 は枠線を引かない（縁は `paint_edge`・線のにじみを避ける）。
    fn frame_stroke(&self, width: f32, color: Color32) -> Stroke {
        if self.double_edge() { Stroke::NONE } else { Stroke::new(width, color) }
    }

    pub fn card_frame(&self) -> Frame {
        Frame::new()
            .fill(self.bg_card)
            .stroke(self.frame_stroke(1.0, self.border_sub))
            .corner_radius(CornerRadius::same(self.rounding))
            .inner_margin(Margin::symmetric(10, 8))
            .shadow(self.lift_shadow())
    }

    /// 左右・下のパネルの枠。
    pub fn panel_frame(&self) -> Frame {
        Frame::new().fill(self.ground_fill(self.bg_panel)).inner_margin(Margin::same(8)).stroke(self.frame_stroke(1.0, self.border_sub))
    }

    /// 真ん中（会話）の枠。狭いウィンドウでは余白を詰める。
    pub fn center_frame(&self, narrow: bool) -> Frame {
        Frame::new().fill(self.ground_fill(self.bg_base)).inner_margin(Margin::symmetric(if narrow { 6 } else { 8 }, 4))
    }

    /// 一番下のステータスバーの枠（上の境目の線は `paint_status_edge` で引く）。左右 10・上下は 0＝高さはバーの高さで決める。
    pub fn status_frame(&self) -> Frame {
        Frame::new().fill(self.ground_fill(self.bg_panel)).inner_margin(Margin::symmetric(10, 0))
    }

    /// ステータスバーの上の境目（1 物理ピクセルの線）。
    pub fn paint_status_edge(&self, painter: &Painter, rect: Rect) {
        let ppp = painter.ctx().pixels_per_point();
        let px = 1.0 / ppp;
        let top = snap(rect.top(), ppp);
        if self.double_edge() {
            // 98: 上の境目は溝の2本線（灰＋白）
            for (r, c) in self.etched_line_pieces(rect.left(), rect.right(), rect.top(), ppp) {
                painter.rect_filled(r, CornerRadius::ZERO, c);
            }
            return;
        }
        if self.windowed() {
            // レトロウィンドウ: 上の境目は凹みの立体2本線（暗＋明）
            painter.rect_filled(Rect::from_min_max(egui::pos2(rect.left(), top), egui::pos2(rect.right(), top + px)), CornerRadius::ZERO, self.bevel_outer_lo);
            painter.rect_filled(Rect::from_min_max(egui::pos2(rect.left(), top + px), egui::pos2(rect.right(), top + 2.0 * px)), CornerRadius::ZERO, self.bevel_outer_hi);
            return;
        }
        painter.rect_filled(Rect::from_min_max(egui::pos2(rect.left(), top), egui::pos2(rect.right(), top + px)), CornerRadius::ZERO, self.border_sub);
    }

    /// 一覧の会話の行の地（枠なし）: 選んだ行・押している行は選びの形（`select_style`）で描く・乗せた行は薄い地・それ以外は地のまま。
    /// 帯＝`accent_soft`＋左に朱の細い帯・濃紺地に白字（98）＝#000080 地＋細い輪郭・薄い青に濃紺の縁（レトロウィンドウ）＝`accent_soft`＋`accent` の 1px の縁。
    /// 描く図形の並びを返す（押せる範囲を中身より後に重ねるため、地は先に場所だけ取り、あとから入れる）。
    pub fn row_bg_shapes(&self, rect: Rect, selected: bool, pressed: bool, hovered: bool) -> Vec<egui::Shape> {
        let r = CornerRadius::same(self.rounding);
        match (self.select_style, selected, pressed) {
            // 98: 選んだ行は #000080 地（98 の Highlight）に白字＋細い輪郭
            (SelectStyle::Solid, true, _) => {
                return vec![
                    egui::Shape::rect_filled(rect, r, self.select_bg()),
                    egui::Shape::rect_stroke(rect, r, Stroke::new(1.0, self.outline_color), egui::StrokeKind::Inside),
                ];
            }
            // レトロウィンドウ: 薄い青の地に濃紺の縁
            (SelectStyle::Soft, true, _) | (SelectStyle::Soft, false, true) => {
                return vec![
                    egui::Shape::rect_filled(rect, r, self.accent_soft),
                    egui::Shape::rect_stroke(rect, r, Stroke::new(1.0, self.accent), egui::StrokeKind::Inside),
                ];
            }
            _ => {}
        }
        if self.double_edge() {
            // 98: 押している・乗せた行は薄い地。左の朱の帯は無い
            return if pressed || hovered { vec![egui::Shape::rect_filled(rect, r, self.hover_fill())] } else { Vec::new() };
        }
        if selected || pressed {
            vec![
                egui::Shape::rect_filled(rect, r, self.accent_soft),
                egui::Shape::rect_filled(Rect::from_min_max(rect.min, egui::pos2(rect.min.x + 3.0, rect.max.y)), CornerRadius::ZERO, self.accent),
            ]
        } else if hovered {
            vec![egui::Shape::rect_filled(rect, r, self.bg_elev)]
        } else {
            Vec::new()
        }
    }

    /// 右のパネル（PC の右ドロワー）の枠: 1段落ちた地（会話の地）。左の境界線は `paint_drawer_edge` で引く。
    pub fn drawer_frame(&self) -> Frame {
        if self.windowed() {
            return self.drawer_ground_frame();
        }
        Frame::new().fill(self.ground_fill(self.bg_base)).inner_margin(Margin::same(if self.double_edge() { 8 } else { 12 }))
    }

    /// 画面共有の相手の矢印（`p`＝先・文字の上では I の形）。相手の画面の画像の上に描くので、見た目に依らず白地に黒の縁。
    pub fn paint_remote_cursor(&self, painter: &Painter, p: egui::Pos2, ibeam: bool) {
        let (white, black) = (Color32::WHITE, Color32::BLACK);
        let at = |x: f32, y: f32| p + egui::vec2(x, y);
        if ibeam {
            for (a, b) in [(at(0.0, -8.0), at(0.0, 8.0)), (at(-3.0, -8.0), at(3.0, -8.0)), (at(-3.0, 8.0), at(3.0, 8.0))] {
                painter.line_segment([a, b], Stroke::new(3.0, white));
                painter.line_segment([a, b], Stroke::new(1.0, black));
            }
            return;
        }
        // 凸でない形なので 2 つに分けて塗り、外の線を引く
        let head = vec![at(0.0, 0.0), at(0.0, 15.0), at(4.0, 11.0), at(11.0, 11.0)];
        let tail = vec![at(4.0, 11.0), at(7.0, 17.5), at(9.5, 16.5), at(6.5, 10.5)];
        painter.add(egui::Shape::convex_polygon(head, white, Stroke::NONE));
        painter.add(egui::Shape::convex_polygon(tail, white, Stroke::NONE));
        painter.add(egui::Shape::closed_line(vec![at(0.0, 0.0), at(0.0, 15.0), at(4.0, 11.0), at(7.0, 17.5), at(9.5, 16.5), at(6.5, 11.0), at(11.0, 11.0)], Stroke::new(1.0, black)));
    }

    /// 右のパネルの左の境界線（`controlLine` 相当の強い線）。98 は引かない（パネルの中身が自分の縁を持つ）。
    pub fn paint_drawer_edge(&self, painter: &Painter, rect: Rect) {
        if self.double_edge() || self.windowed() {
            return;
        }
        painter.line_segment([rect.left_top(), rect.left_bottom()], Stroke::new(1.5, self.border_strong));
    }

    /// 枠の頭の線。2枚以上の時、フォーカスの枠だけ `accent` の太い線（2.5 点）を頭に引く＝目立ち過ぎず、どの枠か分かる。フォーカスの無い枠は何も引かない。
    pub fn paint_pane_head_line(&self, painter: &Painter, rect: Rect, focused: bool) {
        if !focused {
            return;
        }
        let ppp = painter.ctx().pixels_per_point();
        let top = snap(rect.top(), ppp);
        painter.rect_filled(Rect::from_min_max(egui::pos2(rect.left(), top), egui::pos2(rect.right(), top + PANE_FOCUS_LINE)), CornerRadius::same(self.pane_look().radius), self.accent);
    }

    /// 枠の見た目の値（枠の面・縁・影・つまみ）。和紙は明暗それぞれの・ほかのスキンは地を透かして縁だけ。
    pub fn pane_look(&self) -> &'static PaneLook {
        match (self.washi, self.dark) {
            (true, false) => &PANE_LOOK_WASHI_LIGHT,
            (true, true) => &PANE_LOOK_WASHI_DARK,
            _ => &PANE_LOOK_PLAIN,
        }
    }

    /// 枠どうしの隙間（点）。4 枚でウィンドウが狭ければ少し詰める。レトロウィンドウ・98 はウィンドウどうしの間（別の描き）なので隙間は取らない。
    pub fn pane_gap(&self, n: usize, total_w: f32) -> f32 {
        if self.windowed() || n < 2 {
            0.0
        } else if n >= 4 && total_w < PANE_GAP_NARROW_BELOW {
            PANE_GAP_NARROW
        } else {
            PANE_GAP
        }
    }

    /// 縁・つまみの線の色（和紙は値の表の色・ほかのスキンはそのスキンの強い線の色）。
    fn pane_edge_color(&self) -> Color32 {
        if self.washi { self.pane_look().edge } else { self.border_strong }
    }

    /// 枠 1 枚の面と影（中身の下に敷く・枠が 2 枚以上で、ウィンドウ風でないスキン）。フォーカスの枠は少し濃い面にする。
    pub fn paint_pane_surface(&self, painter: &Painter, rect: Rect, focused: bool) {
        let look = self.pane_look();
        let radius = CornerRadius::same(look.radius);
        if look.shadow_alpha > 0.0 {
            let shadow = egui::Shadow { offset: look.shadow_offset, blur: look.shadow_blur, spread: 0, color: look.shadow_color.gamma_multiply(look.shadow_alpha) };
            painter.add(shadow.as_shape(rect, radius));
        }
        if look.surface_alpha > 0.0 {
            painter.rect_filled(rect, radius, look.surface.gamma_multiply(if focused { look.surface_alpha } else { look.surface_alpha_idle }));
        }
    }

    /// 枠 1 枚の縁（中身の上に引く）。フォーカスの枠は縁を差し色にする。
    pub fn paint_pane_edge(&self, painter: &Painter, rect: Rect, focused: bool) {
        let look = self.pane_look();
        let (edge, w) = if focused { (self.accent.gamma_multiply(look.focus_edge_alpha), look.focus_edge_w) } else { (self.pane_edge_color().gamma_multiply(look.edge_alpha), look.edge_w) };
        painter.rect_stroke(rect, CornerRadius::same(look.radius), Stroke::new(w, edge), egui::StrokeKind::Inside);
    }

    /// 枠をつかんで動かしている間の描き（`panes::pane_drag`）。つかんだ枠は薄く覆い、落とす先の枠（同じ枠・枠の外なら None）は強い縁取りと薄い色・動かしている枠の題を指（`pointer`）に添える。
    pub fn paint_pane_drag(&self, painter: &Painter, held: Rect, drop: Option<Rect>, pointer: Option<egui::Pos2>, name: &str, font: egui::FontId) {
        painter.rect_filled(held, CornerRadius::ZERO, self.bg_card.gamma_multiply(0.5));
        if let Some(r) = drop {
            let r = r.shrink(2.0);
            painter.rect_filled(r, CornerRadius::ZERO, self.accent.gamma_multiply(0.12));
            painter.rect_stroke(r, CornerRadius::ZERO, Stroke::new(3.0, self.accent), egui::StrokeKind::Inside);
        }
        if let Some(p) = pointer {
            let galley = painter.layout_no_wrap(name.to_owned(), font, self.text_main);
            let tag = Rect::from_min_size(p + egui::vec2(14.0, 14.0), galley.size() + egui::vec2(16.0, 8.0));
            painter.rect_filled(tag, self.bar_radius(), self.bg_card);
            painter.rect_stroke(tag, self.bar_radius(), Stroke::new(1.0, self.accent), egui::StrokeKind::Inside);
            painter.galley(tag.min + egui::vec2(8.0, 4.0), galley, self.text_main);
        }
    }

    /// 外のウィンドウを本体のウィンドウの上へ持ってきた時の、落とす先の縁取り（枠の入れ替えの落とす先と同じ見た目）。
    pub fn paint_dock_target(&self, painter: &Painter, target: Rect) {
        let r = target.shrink(2.0);
        painter.rect_filled(r, CornerRadius::ZERO, self.accent.gamma_multiply(0.12));
        painter.rect_stroke(r, CornerRadius::ZERO, Stroke::new(3.0, self.accent), egui::StrokeKind::Inside);
    }

    /// 枠と枠の境目（物理 1px の線）。`vertical` なら縦線（x＝`at`・`from`〜`to` が y）・横線なら y＝`at`（`from`〜`to` が x）。
    /// 乗せている・つかんでいる間は強い線（`border_strong`）にして、動かせると分かるようにする。
    pub fn paint_pane_divider(&self, painter: &Painter, vertical: bool, at: f32, from: f32, to: f32, active: bool) {
        self.paint_pane_handle(painter, vertical, at, from, to, if active { HandleState::Hover } else { HandleState::Idle });
    }

    /// 枠と枠の境目のつまみ（隙間の中央）。ふだんは隙間の中央の薄い棒（2×24）・乗せると差し色の細い線（2）と中央のつまみ（3×32）・ドラッグ中は濃く。
    /// 隙間の無いスキン（レトロウィンドウ・98）は今までの 1 物理ピクセルの線。
    pub fn paint_pane_handle(&self, painter: &Painter, vertical: bool, at: f32, from: f32, to: f32, state: HandleState) {
        let ppp = painter.ctx().pixels_per_point();
        if self.windowed() {
            let (a, px) = (snap(at, ppp), 1.0 / ppp);
            let rect = if vertical { Rect::from_min_max(egui::pos2(a, from), egui::pos2(a + px, to)) } else { Rect::from_min_max(egui::pos2(from, a), egui::pos2(to, a + px)) };
            painter.rect_filled(rect, CornerRadius::ZERO, if state == HandleState::Idle { self.border_sub } else { self.border_strong });
            return;
        }
        let look = self.pane_look();
        let mid = (from + to) / 2.0;
        // 中心 (at, mid) に、幅 w・長さ l の棒（縦の境目は縦長）
        let bar = |w: f32, l: f32| if vertical { Rect::from_center_size(egui::pos2(at, mid), egui::vec2(w, l)) } else { Rect::from_center_size(egui::pos2(mid, at), egui::vec2(l, w)) };
        match state {
            HandleState::Idle => { painter.rect_filled(bar(HANDLE_IDLE_W, HANDLE_IDLE_L), CornerRadius::same(1), self.pane_edge_color().gamma_multiply(look.handle_idle_alpha)); }
            HandleState::Hover | HandleState::Drag => {
                let line = if vertical { Rect::from_center_size(egui::pos2(at, mid), egui::vec2(HANDLE_LINE_W, to - from)) } else { Rect::from_center_size(egui::pos2(mid, at), egui::vec2(to - from, HANDLE_LINE_W)) };
                painter.rect_filled(line, CornerRadius::ZERO, self.accent.gamma_multiply(look.handle_line_alpha));
                let a = if state == HandleState::Drag { look.handle_drag_alpha } else { look.handle_hover_alpha };
                painter.rect_filled(bar(HANDLE_GRIP_W, HANDLE_GRIP_L), CornerRadius::same(2), self.accent.gamma_multiply(a));
            }
        }
    }

    /// 枠の番号の印（`pane_badge`）の一辺（点）。
    fn pane_badge_side(text_size: egui::Vec2) -> f32 {
        (text_size.y + 2.0).max(text_size.x + 8.0)
    }

    /// 枠の番号の印（`pane_badge`）の幅（点）。描く前に幅を見積もる（`list::row`）。
    pub fn pane_badge_width(&self, ui: &egui::Ui, n: usize) -> f32 {
        let font = egui::TextStyle::Small.resolve(ui.style());
        let galley = ui.painter().layout_no_wrap(n.to_string(), font, Color32::PLACEHOLDER);
        Self::pane_badge_side(galley.size())
    }

    /// 一覧の行の「何枚目の枠に開いているか」の小さな印（数字入りの四角）。フォーカスの枠の会話は `accent_soft` 地・それ以外は地なしの細い枠。押せない物。
    /// 読み上げ・試験の名前は `label`。
    pub fn pane_badge(&self, ui: &mut egui::Ui, n: usize, focused: bool, label: &str) -> egui::Response {
        let font = egui::TextStyle::Small.resolve(ui.style());
        let color = if focused { self.text_main } else { self.text_muted };
        let galley = ui.painter().layout_no_wrap(n.to_string(), font, color);
        let side = Self::pane_badge_side(galley.size());
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(side, side), Sense::hover());
        resp.widget_info(|| WidgetInfo::labeled(egui::Role::Label, true, label));
        let r = if self.double_edge() { CornerRadius::ZERO } else { CornerRadius::same(self.bar_rounding.max(2)) };
        if focused {
            ui.painter().rect_filled(rect, r, self.accent_soft);
            ui.painter().rect_stroke(rect, r, Stroke::new(1.0, self.accent), egui::StrokeKind::Inside);
        } else {
            ui.painter().rect_stroke(rect, r, Stroke::new(1.0, self.border_strong), egui::StrokeKind::Inside);
        }
        ui.painter().galley(Align2::CENTER_CENTER.align_size_within_rect(galley.size(), rect).min, galley, color);
        resp
    }

    /// 入力欄の上の「付けたファイル」のカードの枠。
    pub fn chip_frame(&self) -> Frame {
        Frame::new()
            .fill(self.bg_card)
            .stroke(self.frame_stroke(1.0, self.border_sub))
            .corner_radius(CornerRadius::same(self.rounding))
            .inner_margin(Margin::symmetric(6, if self.double_edge() { 4 } else { 2 }))
            .shadow(self.lift_shadow())
    }

    /// 設定画面のカード（中の行は余白なしで並べ、区切り線で分ける）。
    pub fn group_frame(&self) -> Frame {
        Frame::new()
            .fill(self.bg_card)
            .stroke(self.frame_stroke(1.0, self.border_sub))
            .corner_radius(CornerRadius::same(self.rounding))
            .inner_margin(Margin::ZERO)
            .shadow(self.lift_shadow())
    }

    /// 窪み枠のセグメント選択の外枠。
    pub fn segment_frame(&self) -> Frame {
        Frame::new()
            .fill(if self.double_edge() { self.bg_card } else { self.bg_input })
            .stroke(self.frame_stroke(1.0, self.border_strong))
            .corner_radius(CornerRadius::same(self.rounding))
            .inner_margin(Margin::same(3))
    }

    /// 差分の細い棒など、小さな物の角の丸み。
    pub fn bar_radius(&self) -> CornerRadius {
        CornerRadius::same(self.bar_rounding)
    }

    pub fn sunken_frame(&self) -> Frame {
        Frame::new()
            .fill(self.bg_input)
            .stroke(self.frame_stroke(1.0, if self.bevel { self.bevel_outer_lo } else { self.border_sub }))
            .corner_radius(CornerRadius::same(self.rounding))
            .inner_margin(Margin::symmetric(8, 6))
    }

    /// タイトルバー（見出しの帯）: 幅いっぱい・高さは押せる高さ（`hit()`＝マウス 34・タッチ 44）に上下の余白 1 を足した細い帯（どの欄も同じ高さ）。98 は左 `bg_title`→右 `bg_title_end` の横グラデーション（四角）・レトロウィンドウは単色（角は `rounding`）。
    /// 中身（字は `head_color`・右に押せる物を並べてもよい）は `add` が描く。タイトルバーのない（`title_style` がなし）スキンは、帯なしで `add` をそのまま出す。
    pub fn title_strip<R>(&self, ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
        self.title_strip_with_colors(ui, self.bg_title, self.bg_title_end, add)
    }

    /// 会話枠のタイトルバー: エージェントごとの識別色（横グラデーション両端）で帯を描く。
    pub fn title_strip_for_ai<R>(&self, ui: &mut egui::Ui, ai: &crate::model::AiKind, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
        let (left, right) = self.ai_title_colors(ai);
        self.title_strip_with_colors(ui, left, right, add)
    }

    /// 指定した左右2色でタイトルバー（見出しの帯）を描く。
    pub fn title_strip_with_colors<R>(&self, ui: &mut egui::Ui, left: Color32, right: Color32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
        if self.title_style() == TitleStyle::None {
            return add(ui);
        }
        // 地の場所だけ先に取り（字より下）、帯の大きさが決まってから塗る（98 は頂点色の Mesh・単色は角丸の四角）
        let slot = ui.painter().add(egui::Shape::Noop);
        let shown = Frame::new().inner_margin(Margin::symmetric(10, 1)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            // 帯の高さは押せる高さ（右のボタンが入る最小）。余白を削って細くする（押せる大きさは削らない）
            ui.set_min_height(self.hit());
            // 字と右の押せる物を、帯の高さの中央にそろえる
            ui.spacing_mut().interact_size.y = self.hit();
            ui.horizontal(add).inner
        });
        let rect = snap_rect(shown.response.rect, ui.ctx().pixels_per_point());
        let fill = match self.title_style() {
            TitleStyle::Gradient => egui::Shape::mesh(self.title_gradient_mesh_colors(rect, left, right)),
            _ => egui::Shape::rect_filled(rect, CornerRadius::same(self.rounding), left),
        };
        ui.painter().set(slot, fill);
        if self.windowed() {
            let px = 1.0 / ui.ctx().pixels_per_point();
            ui.painter().rect_filled(Rect::from_min_max(egui::pos2(rect.left(), rect.bottom() - px), rect.max), CornerRadius::ZERO, self.bevel_lo);
        }
        shown.inner
    }

    /// 返事の頭の区切り線の四角（🟩🟦🟨🟧🟥🟪⬜）の色。スキンの状態の色（`st_*`）から取る（決め打ちの色は持たない）:
    /// 🟩 `st_work`（緑）・🟦 `st_attn`（青）・🟨 `st_wait`（黄）・🟥 `st_fail`（赤）・⬜ `st_done`（灰）・🟧 黄と赤の中間・🟪 青と赤の中間。
    pub fn separator_color(&self, square: char) -> Color32 {
        match square {
            '🟩' => self.st_work,
            '🟦' => self.st_attn,
            '🟨' => self.st_wait,
            '🟧' => self.st_wait.lerp_to_gamma(self.st_fail, 0.5),
            '🟥' => self.st_fail,
            '🟪' => self.st_attn.lerp_to_gamma(self.st_fail, 0.5),
            _ => self.st_done,
        }
    }

    /// 返事の頭の区切り線を、色の付いた見出しの帯として描く（左に太い縁と同じ色の四角・要約は太字）。帯の色は四角の色（`separator_color`）。
    /// 読み上げ・試験の名前は要約の字（見出し）。
    pub fn separator_band(&self, ui: &mut egui::Ui, square: char, text: &str) {
        let color = self.separator_color(square);
        let font = egui::TextStyle::Body.resolve(ui.style());
        let (bar, pad, chip, gap) = (4.0, 10.0, 14.0, 8.0);
        let avail = ui.available_width();
        let wrap = (avail - bar - pad * 2.0 - chip - gap).max(60.0);
        let galley = ui.painter().layout(text.to_owned(), font, self.text_main, wrap);
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(avail, galley.size().y + 12.0), Sense::hover());
        resp.widget_info(|| WidgetInfo::labeled(egui::Role::Heading, true, text));
        if !ui.is_rect_visible(rect) {
            return;
        }
        let p = ui.painter();
        let r = self.bar_radius();
        p.rect_filled(rect, r, color.gamma_multiply(0.22));
        p.rect_filled(Rect::from_min_size(rect.min, egui::vec2(bar, rect.height())), r, color);
        // 四角は1行目の中央
        let line_h = galley.size().y / galley.rows.len().max(1) as f32;
        let chip_rect = Rect::from_min_size(egui::pos2(rect.left() + bar + pad, rect.top() + 6.0 + (line_h - chip) / 2.0), egui::vec2(chip, chip));
        p.rect_filled(chip_rect, r, color);
        p.rect_stroke(chip_rect, r, Stroke::new(1.0, self.text_muted), egui::StrokeKind::Inside);
        let x = chip_rect.right() + gap;
        let pos = egui::pos2(x, rect.top() + 6.0);
        p.galley(pos, galley.clone(), self.text_main);
        // 太字（同じ字を 0.6 点ずらして重ねる）
        p.galley(pos + egui::vec2(0.6, 0.0), galley, self.text_main);
    }

    /// 見出し（設定・新しい会話）の字: タイトルバーのあるスキンは太字（`head_color`＝バーの上の字）・それ以外は今までの見出し。
    pub fn page_title(&self, ui: &mut egui::Ui, text: &str) {
        if self.title_style() != TitleStyle::None {
            let font = egui::TextStyle::Heading.resolve(ui.style());
            self.bold_text(ui, text, font, self.head_color());
        } else {
            ui.heading(RichText::new(text).color(self.text_main));
        }
    }

    /// 立体ベベル付きの押しやすいボタン。AccessKit のラベルをそのまま保つ。
    pub fn btn(&self, ui: &mut egui::Ui, enabled: bool, text: impl Into<String>, role: BtnRole) -> egui::Response {
        self.btn_with(ui, enabled, text.into(), role, false, 0.0)
    }

    /// `btn` と同じ見た目で、長い字は折り返すボタン（幅いっぱいに並べる引き継ぎ等）。
    pub fn btn_wrap(&self, ui: &mut egui::Ui, enabled: bool, text: impl Into<String>, role: BtnRole) -> egui::Response {
        self.btn_with(ui, enabled, text.into(), role, true, 0.0)
    }

    /// 押せる所が今の高さ（`hit()`＝マウス 34・タッチ 44）になるよう、egui の部品（selectable_label・checkbox・CollapsingHeader・一行入力欄）の下限の高さを上げて描く。
    /// 全体の `interact_size` を上げると字だけの横並びの行まで高くなるので、押せる部品のまわりだけに使う。
    pub fn touch<R>(&self, ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
        ui.scope(|ui| {
            ui.spacing_mut().interact_size.y = self.hit();
            add(ui)
        })
        .inner
    }

    /// 横並びの1行を、押せる所の高さ（`hit()`）の行にそろえて描く（字の行と、それより背の高いボタンが、中心でそろう）。
    pub fn row<R>(&self, ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
        ui.scope(|ui| {
            ui.spacing_mut().interact_size.y = self.hit();
            ui.horizontal(add).inner
        })
        .inner
    }

    /// 本文の中のリンク（朱の字・下線・押せる高さは `hit()`）。字は折り返す。
    pub fn link(&self, ui: &mut egui::Ui, text: &str) -> egui::Response {
        let font = egui::TextStyle::Body.resolve(ui.style());
        let galley = ui.painter().layout(text.to_owned(), font, self.accent_text, ui.available_width().max(60.0));
        let size = egui::vec2(galley.size().x, galley.size().y.max(self.hit()));
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
        resp.widget_info(|| WidgetInfo::labeled(egui::Role::Link, ui.is_enabled(), text));
        let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
        if ui.is_rect_visible(rect) {
            let pos = Align2::LEFT_CENTER.align_size_within_rect(galley.size(), rect).min;
            let under = if resp.hovered() { 2.0 } else { 1.0 };
            let y = pos.y + galley.size().y - 1.0;
            ui.painter().line_segment([egui::pos2(pos.x, y), egui::pos2(pos.x + galley.size().x, y)], Stroke::new(under, self.accent_text));
            ui.painter().galley(pos, galley, self.accent_text);
            if resp.has_focus() {
                ui.painter().rect_stroke(rect, CornerRadius::same(self.rounding), Stroke::new(2.0, self.accent), egui::StrokeKind::Inside);
            }
        }
        resp
    }

    /// 等幅の字（差分・ターミナル・コード）。空白の無い長い字も字の途中で折り返す＝右のパネルの最小幅を中身が引っ張らない。
    /// `mono_wrap` の 1 行の高さ。
    pub fn mono_row_h(&self, ui: &egui::Ui) -> f32 {
        small_line(ui)
    }

    pub fn mono_wrap(&self, ui: &mut egui::Ui, text: &str, color: Color32) -> egui::Response {
        let mut fmt = egui::TextFormat::simple(egui::TextStyle::Monospace.resolve(ui.style()), color);
        fmt.line_height = Some(small_line(ui));
        let mut job = egui::text::LayoutJob::single_section(text.to_owned(), fmt);
        job.wrap.break_anywhere = true;
        ui.add(egui::Label::new(job).wrap())
    }

    /// 字が1つ（×など）の小さなボタン。押せる所は今の高さ（`hit()`）四方。
    pub fn icon_btn(&self, ui: &mut egui::Ui, enabled: bool, text: impl Into<String>) -> egui::Response {
        self.btn_with(ui, enabled, text.into(), BtnRole::Normal, false, self.hit())
    }

    /// `btn` と同じ見た目で、幅の下限を決める（並べたボタンの幅をそろえる時）。
    pub fn btn_sized(&self, ui: &mut egui::Ui, enabled: bool, text: impl Into<String>, role: BtnRole, min_w: f32) -> egui::Response {
        self.btn_with(ui, enabled, text.into(), role, false, min_w)
    }

    /// 削除・解除などの危ない操作の、控えめなボタン（地なし・小さい字・赤い字）。押すと確認に変わる使い方を想定する（UI の決まり の「削除は小さく控えめに」）。
    pub fn quiet_danger_btn(&self, ui: &mut egui::Ui, text: impl Into<String>) -> egui::Response {
        ui.add(
            Button::new(RichText::new(text.into()).small().color(self.danger))
                .fill(Color32::TRANSPARENT)
                .stroke(Stroke::new(self.line_w(ui.ctx().pixels_per_point()), self.border_sub))
                .min_size(egui::vec2(0.0, self.hit()))
                .corner_radius(CornerRadius::same(self.rounding)),
        )
    }

    /// ボタンの地・字・枠の色（意味合いごと）。
    fn role_colors(&self, role: BtnRole) -> (Color32, Color32, Color32) {
        if self.double_edge() {
            // 98: ボタンの面はいつも同じ灰（主のボタンも・外枠で見分ける）。意味は字の色だけ
            return match role {
                BtnRole::Normal | BtnRole::Primary => (self.bg_elev, self.text_main, self.border_sub),
                BtnRole::Success => (self.bg_elev, self.success, self.success),
                BtnRole::Danger => (self.bg_elev, self.danger, self.danger),
            };
        }
        match role {
            BtnRole::Normal => (self.bg_elev, self.text_main, self.border_sub),
            BtnRole::Primary => (self.accent, self.accent_fg, self.accent),
            BtnRole::Success => (self.success_soft, self.success, self.success),
            BtnRole::Danger => (self.danger_soft, self.danger, self.danger),
        }
    }

    /// 98 の押せるボタン（自前の描き方）: 面は `fill`・縁は浮き（押している間と `sunken` の間は凹み）・押すと字が物理 1px 右下へずれる・
    /// 無効の字は白い影つき・主のボタン（`outline`）は黒い外枠・フォーカスは内側の点線。`selected` が Some なら切り替えボタン。読み上げの名前は `text`。
    #[allow(clippy::too_many_arguments)]
    fn btn98(&self, ui: &mut egui::Ui, enabled: bool, selected: Option<bool>, text: String, fill: Color32, fg: Color32, sunken: bool, outline: bool, wrap: bool, min_w: f32) -> egui::Response {
        let enabled = enabled && ui.is_enabled();
        let px = 1.0 / ui.ctx().pixels_per_point();
        let fg = if enabled { fg } else { self.text_faint };
        let pad = egui::vec2(ui.spacing().button_padding.x.max(10.0), ui.spacing().button_padding.y.max(4.0));
        let wrap_w = if wrap { (ui.available_width() - 2.0 * pad.x - 2.0).max(40.0) } else { f32::INFINITY };
        let mut job = egui::text::LayoutJob::single_section(text.clone(), egui::TextFormat::simple(egui::TextStyle::Button.resolve(ui.style()), Color32::PLACEHOLDER));
        job.wrap.max_width = wrap_w;
        let galley = ui.painter().layout_job(job);
        let size = egui::vec2((galley.size().x + 2.0 * pad.x).max(min_w), (galley.size().y + 2.0 * pad.y).max(self.hit()));
        let (rect, resp) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
        resp.widget_info(|| match selected {
            Some(sel) => WidgetInfo::selected(egui::Role::Button, enabled, sel, &text),
            None => WidgetInfo::labeled(egui::Role::Button, enabled, &text),
        });
        if ui.is_rect_visible(rect) {
            let pressed = enabled && resp.is_pointer_button_down_on();
            let p = ui.painter();
            p.rect_filled(rect, CornerRadius::ZERO, fill);
            self.paint_bevel(p, rect, !(pressed || sunken));
            let shift = if pressed { px } else { 0.0 };
            let pos = Align2::CENTER_CENTER.align_size_within_rect(galley.size(), rect).min + egui::vec2(shift, shift);
            if !enabled {
                // 無効の字の影（明るい画面は白・暗い画面は黒）
                p.galley(pos + egui::vec2(px, px), galley.clone(), if self.dark { self.bevel_outer_lo } else { self.bevel_outer_hi });
            }
            p.galley(pos, galley, fg);
            if resp.has_focus() {
                let r = rect.shrink(4.0);
                p.extend(egui::Shape::dashed_line(&[r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()], Stroke::new(px, self.text_main), 1.0, 1.0));
            }
        }
        if outline {
            for o in self.outline_pieces(rect, ui.ctx().pixels_per_point()) {
                ui.painter().rect_filled(o, CornerRadius::ZERO, self.outline_color);
            }
        }
        resp
    }

    fn btn_with(&self, ui: &mut egui::Ui, enabled: bool, text: String, role: BtnRole, wrap: bool, min_w: f32) -> egui::Response {
        let (fill, fg, stroke_col) = self.role_colors(role);
        if self.double_edge() {
            return self.btn98(ui, enabled, None, text, fill, fg, false, self.btn_default_outline && role == BtnRole::Primary, wrap, min_w);
        }
        // 無効のボタンは egui の薄め（半透明）にせず、面・字・枠を決めた色で描く（字が面に 3:1 以上＝読める・押せないのは見た目の灰色と読み上げで伝える）
        let (fill, fg, stroke_col) = if enabled && ui.is_enabled() { (fill, fg, stroke_col) } else { (self.bg_elev, self.text_faint, self.border_sub) };
        let mut b = Button::new(RichText::new(text).color(fg).text_style(egui::TextStyle::Button))
            .fill(fill)
            .stroke(Stroke::new(1.0, stroke_col))
            .min_size(egui::vec2(min_w, self.hit()))
            .corner_radius(CornerRadius::same(self.rounding));
        if wrap {
            b = b.wrap();
        }
        let r = self.add_button(ui, enabled, b);
        if enabled && self.bevel {
            let raised = !r.is_pointer_button_down_on();
            self.paint_bevel(ui.painter(), r.rect, raised);
        }
        if self.btn_default_outline && role == BtnRole::Primary {
            for p in self.outline_pieces(r.rect, ui.ctx().pixels_per_point()) {
                ui.painter().rect_filled(p, CornerRadius::ZERO, self.outline_color);
            }
        }
        r
    }

    /// 浮かせるボタン（`lift`）: 押していない間は下に薄い影を敷き、押している間は影を消してボタンの画像ごと 1 点下げる（egui の部品が描いた図形を後から動かす）。
    fn add_lifted_button(&self, ui: &mut egui::Ui, b: Button<'_>) -> egui::Response {
        let layer = ui.layer_id();
        let slot = ui.painter().add(egui::Shape::Noop);
        let start = ui.ctx().graphics_mut(|g| g.entry(layer).next_idx());
        let r = ui.add_enabled(true, b);
        let end = ui.ctx().graphics_mut(|g| g.entry(layer).next_idx());
        if r.is_pointer_button_down_on() {
            let sink = egui::emath::TSTransform::from_translation(egui::vec2(0.0, self.lift_sink(true)));
            ui.ctx().graphics_mut(|g| g.entry(layer).transform_range(start, end, sink));
        } else {
            ui.painter().set(slot, self.lift_shape(r.rect, CornerRadius::same(self.rounding)));
        }
        r
    }

    /// ボタンを置く。`enabled` が false の時は、egui の「無効＝半透明」にせず（字が地に溶ける）、描く色は呼び出し側が決めた物のまま・押せなくするだけ。
    fn add_button(&self, ui: &mut egui::Ui, enabled: bool, b: Button<'_>) -> egui::Response {
        if enabled && self.lift {
            return self.add_lifted_button(ui, b);
        }
        if enabled {
            return ui.add_enabled(true, b);
        }
        let before = ui.visuals().disabled_alpha;
        ui.visuals_mut().disabled_alpha = 1.0;
        let r = ui.add_enabled(false, b);
        ui.visuals_mut().disabled_alpha = before;
        r
    }

    /// 選択切り替えボタン（選択中は凹み＋アクセント背景）。
    pub fn toggle_btn(&self, ui: &mut egui::Ui, enabled: bool, selected: bool, text: impl Into<String>) -> egui::Response {
        let (fill, fg, stroke_col) = if selected {
            (self.accent_soft, self.text_main, self.accent)
        } else if enabled && ui.is_enabled() {
            (self.bg_elev, self.text_muted, self.border_sub)
        } else {
            (self.bg_elev, self.text_faint, self.border_sub) // 無効（字が地に 3:1 以上）
        };
        if self.double_edge() {
            // 98: 選んでいる1つは凹んで明るい面・字は選びのどちらも黒（灰の上で補足の色にすると薄く見える）
            return self.btn98(ui, enabled, Some(selected), text.into(), fill, self.text_main, selected, false, false, 0.0);
        }
        let b = Button::selectable(selected, RichText::new(text.into()).color(fg))
            .fill(fill)
            .stroke(Stroke::new(1.0, stroke_col))
            .min_size(egui::vec2(0.0, self.hit()))
            .corner_radius(CornerRadius::same(self.rounding));
        let r = self.add_button(ui, enabled, b);
        if enabled && self.bevel {
            self.paint_bevel(ui.painter(), r.rect, !selected);
        }
        r
    }

    /// 字の色の単色で描く小さなアイコン（字に無い・出ない記号を、字の色で自前に描く＝絵文字の色や字の有無に左右されない）。
    /// `size` は一辺（点）。`center` はその中心。
    pub fn paint_icon(&self, painter: &Painter, icon: Icon, center: egui::Pos2, size: f32, color: Color32) {
        let r = size / 2.0;
        let w = (size / 9.0).clamp(1.5, 2.2);
        let stroke = Stroke::new(w, color);
        let p = |dx: f32, dy: f32| egui::pos2(center.x + dx * r, center.y + dy * r);
        match icon {
            Icon::Plus => {
                painter.line_segment([p(-0.8, 0.0), p(0.8, 0.0)], stroke);
                painter.line_segment([p(0.0, -0.8), p(0.0, 0.8)], stroke);
            }
            Icon::Back => {
                painter.line_segment([p(0.85, 0.0), p(-0.85, 0.0)], stroke);
                painter.line_segment([p(-0.85, 0.0), p(-0.2, -0.65)], stroke);
                painter.line_segment([p(-0.85, 0.0), p(-0.2, 0.65)], stroke);
            }
            Icon::Gear => {
                // 輪＋歯8本（斜めの歯は少し太く見えるので、太さをそろえるために同じ太さの線で引く）
                painter.circle_stroke(center, r * 0.55, stroke);
                let tooth = Stroke::new((size / 6.0).max(2.0), color);
                for k in 0..8 {
                    let a = k as f32 * std::f32::consts::FRAC_PI_4;
                    let (s, c) = a.sin_cos();
                    painter.line_segment([egui::pos2(center.x + c * r * 0.72, center.y + s * r * 0.72), egui::pos2(center.x + c * r * 0.98, center.y + s * r * 0.98)], tooth);
                }
            }
            Icon::Close => {
                painter.line_segment([p(-0.6, -0.6), p(0.6, 0.6)], stroke);
                painter.line_segment([p(-0.6, 0.6), p(0.6, -0.6)], stroke);
            }
            Icon::Sidebar => {
                let frame = Rect::from_min_max(p(-0.9, -0.7), p(0.9, 0.7));
                painter.rect_stroke(frame, CornerRadius::same(2), stroke, egui::StrokeKind::Middle);
                painter.line_segment([p(0.25, -0.7), p(0.25, 0.7)], stroke);
            }
            Icon::SidebarLeft => {
                let frame = Rect::from_min_max(p(-0.9, -0.7), p(0.9, 0.7));
                painter.rect_stroke(frame, CornerRadius::same(2), stroke, egui::StrokeKind::Middle);
                painter.line_segment([p(-0.25, -0.7), p(-0.25, 0.7)], stroke);
            }
            Icon::Split => {
                // 離れた 2 つのウィンドウ（右は破線の枠に「＋」＝空の枠を足す）。サイドバー（1 つの枠の中に仕切り）と見分ける
                let left = Rect::from_min_max(p(-0.95, -0.7), p(-0.15, 0.7));
                painter.rect_stroke(left, CornerRadius::same(2), stroke, egui::StrokeKind::Middle);
                let (x0, x1, y0, y1) = (0.15, 0.95, -0.7, 0.7);
                let dash = |a: egui::Pos2, b: egui::Pos2| painter.extend(egui::Shape::dashed_line(&[a, b], stroke, (size / 9.0).max(1.5), (size / 12.0).max(1.0)));
                dash(p(x0, y0), p(x1, y0));
                dash(p(x1, y0), p(x1, y1));
                dash(p(x1, y1), p(x0, y1));
                dash(p(x0, y1), p(x0, y0));
                painter.line_segment([p(0.55, -0.3), p(0.55, 0.3)], stroke);
                painter.line_segment([p(0.3, 0.0), p(0.8, 0.0)], stroke);
            }
            Icon::Handoff => {
                painter.line_segment([p(-0.9, 0.0), p(0.45, 0.0)], stroke);
                painter.line_segment([p(0.45, 0.0), p(0.0, -0.45)], stroke);
                painter.line_segment([p(0.45, 0.0), p(0.0, 0.45)], stroke);
                painter.line_segment([p(0.85, -0.6), p(0.85, 0.6)], stroke);
            }
            Icon::Monitor => {
                let frame = Rect::from_min_max(p(-0.9, -0.7), p(0.9, 0.3));
                painter.rect_stroke(frame, CornerRadius::same(2), stroke, egui::StrokeKind::Middle);
                painter.line_segment([p(0.0, 0.3), p(0.0, 0.7)], stroke);
                painter.line_segment([p(-0.45, 0.7), p(0.45, 0.7)], stroke);
            }
            Icon::Remote => {
                // 右下の欠けた画面の枠と、そこに乗る矢印（「PC で開く」の画面と見分ける）
                painter.add(egui::Shape::line(vec![p(0.05, 0.45), p(-0.9, 0.45), p(-0.9, -0.75), p(0.9, -0.75), p(0.9, -0.15)], stroke));
                painter.add(egui::Shape::convex_polygon(vec![p(0.05, -0.25), p(0.95, 0.3), p(0.45, 0.45), p(0.25, 0.95)], color, Stroke::NONE));
            }
            Icon::Lines => {
                painter.line_segment([p(-0.8, -0.55), p(0.8, -0.55)], stroke);
                painter.line_segment([p(-0.8, 0.0), p(0.8, 0.0)], stroke);
                painter.line_segment([p(-0.8, 0.55), p(0.2, 0.55)], stroke);
            }
            Icon::Chat => {
                let frame = Rect::from_min_max(p(-0.9, -0.75), p(0.9, 0.35));
                painter.rect_stroke(frame, CornerRadius::same((r * 0.35).round() as u8), stroke, egui::StrokeKind::Middle);
                painter.line_segment([p(-0.45, 0.35), p(-0.45, 0.85)], stroke);
                painter.line_segment([p(-0.45, 0.85), p(0.05, 0.35)], stroke);
            }
            Icon::ChevronRight => {
                painter.line_segment([p(-0.3, -0.6), p(0.3, 0.0)], stroke);
                painter.line_segment([p(0.3, 0.0), p(-0.3, 0.6)], stroke);
            }
            Icon::ChevronDown => {
                painter.line_segment([p(-0.6, -0.3), p(0.0, 0.3)], stroke);
                painter.line_segment([p(0.0, 0.3), p(0.6, -0.3)], stroke);
            }
            Icon::ArrowDown => {
                painter.line_segment([p(0.0, -0.8), p(0.0, 0.75)], stroke);
                painter.line_segment([p(0.0, 0.75), p(-0.5, 0.25)], stroke);
                painter.line_segment([p(0.0, 0.75), p(0.5, 0.25)], stroke);
            }
            Icon::More => {
                for dx in [-0.7, 0.0, 0.7] {
                    painter.circle_filled(p(dx, 0.0), (size / 11.0).max(1.4), color);
                }
            }
            Icon::ArrowUp => {
                painter.line_segment([p(0.0, 0.8), p(0.0, -0.75)], stroke);
                painter.line_segment([p(0.0, -0.75), p(-0.55, -0.2)], stroke);
                painter.line_segment([p(0.0, -0.75), p(0.55, -0.2)], stroke);
            }
            Icon::Stop => {
                painter.rect_filled(Rect::from_min_max(p(-0.55, -0.55), p(0.55, 0.55)), CornerRadius::same((r * 0.2).round() as u8), color);
            }
            Icon::Bolt => {
                // 稲妻（今すぐ）。送信の「↑」と見分ける
                let pts = [p(0.2, -0.9), p(-0.5, 0.1), p(0.0, 0.1), p(-0.2, 0.9), p(0.5, -0.15), p(0.0, -0.15), p(0.2, -0.9)];
                painter.add(egui::Shape::line(pts.to_vec(), stroke));
            }
            Icon::Clip => {
                // 細長い輪が2重に折れたクリップ（外の輪・内の輪・中の足）
                painter.line_segment([p(0.35, -0.75), p(0.35, 0.45)], stroke);
                painter.line_segment([p(0.35, 0.45), p(0.05, 0.8)], stroke);
                painter.line_segment([p(0.05, 0.8), p(-0.4, 0.45)], stroke);
                painter.line_segment([p(-0.4, 0.45), p(-0.4, -0.45)], stroke);
                painter.line_segment([p(-0.4, -0.45), p(-0.1, -0.75)], stroke);
                painter.line_segment([p(-0.1, -0.75), p(-0.05, 0.35)], stroke);
            }
            Icon::Slash => {
                painter.line_segment([p(0.45, -0.8), p(-0.45, 0.8)], stroke);
            }
            Icon::Grip => {
                for dx in [-0.3, 0.3] {
                    for dy in [-0.55, 0.0, 0.55] {
                        painter.circle_filled(p(dx, dy), (size / 12.0).max(1.2), color);
                    }
                }
            }
            Icon::Check => {
                painter.line_segment([p(-0.7, 0.05), p(-0.2, 0.6)], stroke);
                painter.line_segment([p(-0.2, 0.6), p(0.75, -0.55)], stroke);
            }
            Icon::Pencil => {
                painter.line_segment([p(-0.75, 0.75), p(-0.55, 0.25)], stroke);
                painter.line_segment([p(-0.55, 0.25), p(0.45, -0.75)], stroke);
                painter.line_segment([p(0.45, -0.75), p(0.75, -0.45)], stroke);
                painter.line_segment([p(0.75, -0.45), p(-0.25, 0.55)], stroke);
                painter.line_segment([p(-0.25, 0.55), p(-0.75, 0.75)], stroke);
            }
            Icon::Mic => {
                // 丸い頭（カプセル）・受ける弧・足
                let body = Rect::from_min_max(p(-0.3, -0.9), p(0.3, 0.2));
                painter.rect_stroke(body, CornerRadius::same((r * 0.3).round() as u8), stroke, egui::StrokeKind::Middle);
                let arc: Vec<egui::Pos2> = (0..=8).map(|k| {
                    let a = std::f32::consts::PI * k as f32 / 8.0;
                    p(0.62 * a.cos(), 0.1 + 0.62 * a.sin())
                }).collect();
                painter.add(egui::Shape::line(arc, stroke));
                painter.line_segment([p(0.0, 0.72), p(0.0, 0.92)], stroke);
                painter.line_segment([p(-0.32, 0.92), p(0.32, 0.92)], stroke);
            }
            Icon::Filter => {
                // じょうご: 上の広い口 → 細い首 → 下の足
                let pts = [p(-0.85, -0.7), p(0.85, -0.7), p(0.14, 0.05), p(0.14, 0.78), p(-0.14, 0.58), p(-0.14, 0.05), p(-0.85, -0.7)];
                for w in pts.windows(2) {
                    painter.line_segment([w[0], w[1]], stroke);
                }
            }
            Icon::Terminal => {
                // ウィンドウの枠・「>」・下線のカーソル
                let frame = Rect::from_min_max(p(-0.9, -0.7), p(0.9, 0.7));
                painter.rect_stroke(frame, CornerRadius::same(2), stroke, egui::StrokeKind::Middle);
                painter.line_segment([p(-0.55, -0.3), p(-0.2, 0.0)], stroke);
                painter.line_segment([p(-0.2, 0.0), p(-0.55, 0.3)], stroke);
                painter.line_segment([p(0.05, 0.35), p(0.55, 0.35)], stroke);
            }
            Icon::TermOpen => {
                // 左下のウィンドウの枠・中の「>」・右上へ出る矢印（「PC のウィンドウで開く」）
                let frame = Rect::from_min_max(p(-0.9, -0.45), p(0.45, 0.85));
                painter.rect_stroke(frame, CornerRadius::same(2), stroke, egui::StrokeKind::Middle);
                painter.line_segment([p(-0.6, 0.05), p(-0.3, 0.3)], stroke);
                painter.line_segment([p(-0.3, 0.3), p(-0.6, 0.55)], stroke);
                painter.line_segment([p(0.05, -0.05), p(0.85, -0.85)], stroke);
                painter.line_segment([p(0.85, -0.85), p(0.35, -0.85)], stroke);
                painter.line_segment([p(0.85, -0.85), p(0.85, -0.35)], stroke);
            }
            Icon::Copy => {
                // 奥の紙（右上・見える所は上と右の縁だけ）と手前の紙（左下・枠）
                painter.line_segment([p(-0.35, -0.55), p(-0.35, -0.85)], stroke);
                painter.line_segment([p(-0.35, -0.85), p(0.8, -0.85)], stroke);
                painter.line_segment([p(0.8, -0.85), p(0.8, 0.35)], stroke);
                painter.line_segment([p(0.8, 0.35), p(0.55, 0.35)], stroke);
                let front = Rect::from_min_max(p(-0.8, -0.4), p(0.4, 0.85));
                painter.rect_stroke(front, CornerRadius::same(2), stroke, egui::StrokeKind::Middle);
            }
            Icon::Dock => {
                // 受け皿へ、上から矢印が入る（外のウィンドウを Wa-Ai のウィンドウへ戻す）
                painter.add(egui::Shape::line(vec![p(-0.8, -0.05), p(-0.8, 0.8), p(0.8, 0.8), p(0.8, -0.05)], stroke));
                painter.line_segment([p(0.0, -0.85), p(0.0, 0.4)], stroke);
                painter.line_segment([p(0.0, 0.4), p(-0.42, -0.02)], stroke);
                painter.line_segment([p(0.0, 0.4), p(0.42, -0.02)], stroke);
            }
            Icon::Refresh => {
                // 4分の3ほどの弧（時計回り）の終わりに矢じり
                let a0 = -0.9_f32;
                let sweep = 4.6_f32;
                let pt = |a: f32| p(0.7 * a.cos(), 0.7 * a.sin());
                let arc: Vec<egui::Pos2> = (0..=14).map(|k| pt(a0 + sweep * k as f32 / 14.0)).collect();
                painter.add(egui::Shape::line(arc, stroke));
                let a1 = a0 + sweep;
                let tip = pt(a1);
                // 進む向き（接線）と外向き
                let (tx, ty) = (-a1.sin(), a1.cos());
                let (nx, ny) = (a1.cos(), a1.sin());
                let back = |s: f32, o: f32| p(0.7 * a1.cos() - tx * s + nx * o, 0.7 * a1.sin() - ty * s + ny * o);
                painter.line_segment([tip, back(0.45, 0.3)], stroke);
                painter.line_segment([tip, back(0.45, -0.3)], stroke);
            }
            Icon::Pin => {
                // 丸い頭・つば・下へ伸びる針
                painter.circle_filled(p(0.0, -0.45), r * 0.45, color);
                painter.line_segment([p(-0.6, 0.05), p(0.6, 0.05)], stroke);
                painter.line_segment([p(0.0, 0.05), p(0.0, 0.95)], stroke);
            }
        }
    }

    /// 実行中の印（四分の三の弧が回る）。`t` は秒（回る角度の元）。
    pub fn paint_running(&self, painter: &Painter, center: egui::Pos2, size: f32, color: Color32, t: f64) {
        let r = size / 2.0;
        let start = (t * 4.5) as f32;
        let pts: Vec<egui::Pos2> = (0..=14)
            .map(|k| {
                let a = start + k as f32 / 14.0 * std::f32::consts::PI * 1.5;
                egui::pos2(center.x + a.cos() * r, center.y + a.sin() * r)
            })
            .collect();
        painter.add(egui::Shape::line(pts, Stroke::new((size / 8.0).max(1.5), color)));
    }

    /// 太字の1行の字（egui に太字の字は無い＝同じ字を 0.6 点ずらして重ねて濃く見せる）。残りの幅で「…」に切る。読み上げ・試験の名前はその字。
    pub fn bold_text(&self, ui: &mut egui::Ui, text: &str, font: egui::FontId, color: Color32) -> egui::Response {
        let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
        job.wrap = egui::text::TextWrapping::truncate_at_width((ui.available_width() - 1.0).max(20.0));
        let galley = ui.painter().layout_job(job);
        let (rect, resp) = ui.allocate_exact_size(galley.size() + egui::vec2(0.6, 0.0), Sense::hover());
        resp.widget_info(|| WidgetInfo::labeled(egui::Role::Label, true, text));
        ui.painter().galley(rect.min, galley.clone(), color);
        ui.painter().galley(rect.min + egui::vec2(0.6, 0.0), galley, color);
        resp
    }

    /// 太字の複数行の字（Markdown の見出し）。幅いっぱいで折り返し・行間は `line_height`。太字の作りは `bold_text` と同じ（同じ字を 0.6 点ずらして重ねる）。
    /// 下の1枚は `Label`＝本文と同じく、なぞって選んで Ctrl+C で写せる。
    pub fn bold_block(&self, ui: &mut egui::Ui, text: &str, font: egui::FontId, color: Color32, line_height: f32) -> egui::Response {
        let mut fmt = egui::TextFormat::simple(font, color);
        fmt.line_height = Some(line_height);
        let mut job = egui::text::LayoutJob::single_section(text.to_owned(), fmt);
        job.wrap.max_width = (ui.available_width() - 1.0).max(20.0);
        let galley = ui.painter().layout_job(job);
        let resp = ui.add(egui::Label::new(galley.clone()).selectable(true));
        resp.widget_info(|| WidgetInfo::labeled(egui::Role::Heading, true, text));
        ui.painter().galley(resp.rect.min + egui::vec2(0.6, 0.0), galley, color);
        resp
    }

    /// アイコンだけの正方形のボタン（会話の頭の「引き継ぐ」「サイドバー」など）。一辺は押せる高さ（マウス 34・タッチ 44・下限 `ICON_TILE`）。
    /// 地は、押している・選んでいる時 `accent_soft`・乗せた時 `bg_elev`・それ以外は無し（立体のスキンは普通のボタンと同じ浮き）。
    /// `selected` が Some なら切り替えボタン（選んでいる状態を読み上げる）。読み上げ・試験の名前は `label`（説明は呼び出し側が `on_hover_text` で付ける）。
    pub fn icon_tile(&self, ui: &mut egui::Ui, enabled: bool, selected: Option<bool>, icon: Icon, label: &str) -> egui::Response {
        self.icon_tile_sized(ui, enabled, selected, icon, label, self.hit().max(ICON_TILE))
    }

    /// 入力欄の下の補助の部品の高さ（選びのボタン）。
    pub fn aux_chip_h(&self) -> f32 {
        self.touch_or(AUX_CHIP_H)
    }

    /// 入力欄の下の補助のアイコン・丸いボタンの一辺。
    pub fn aux_btn(&self) -> f32 {
        self.touch_or(AUX_BTN)
    }

    /// `icon_tile` の、一辺 `side` を選べる版（入力欄の下の補助の部品は `aux_btn()`）。`side` は押せる広さで、見える地と縁は `BTN_INSET` 内側・画像はその 6 割（上限 18）。
    pub fn icon_tile_sized(&self, ui: &mut egui::Ui, enabled: bool, selected: Option<bool>, icon: Icon, label: &str, side: f32) -> egui::Response {
        let enabled = enabled && ui.is_enabled();
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(side, side), if enabled { Sense::click() } else { Sense::hover() });
        resp.widget_info(|| match selected {
            Some(s) => WidgetInfo::selected(egui::Role::Button, enabled, s, label),
            None => WidgetInfo::labeled(egui::Role::Button, enabled, label),
        });
        let resp = if enabled { resp.on_hover_cursor(CursorIcon::PointingHand) } else { resp };
        if ui.is_rect_visible(rect) {
            let rect = rect.shrink(BTN_INSET);
            let on = selected == Some(true);
            let pressed = enabled && resp.is_pointer_button_down_on();
            let hovered = enabled && resp.hovered();
            let r = CornerRadius::same(self.rounding);
            let p = ui.painter();
            self.paint_tile(p, rect, enabled, on, pressed, hovered);
            let color = if !enabled { self.text_faint } else if on || hovered || pressed { self.text_main } else { self.text_muted };
            // 98: 押すと画像が物理 1px 右下へずれる
            let shift = if self.double_edge() && pressed { 1.0 / ui.ctx().pixels_per_point() } else { 0.0 };
            self.paint_icon(p, icon, rect.center() + egui::vec2(shift, shift), ((side - 2.0 * BTN_INSET) * 0.62).min(18.0), color);
            if resp.has_focus() {
                p.rect_stroke(rect, r, Stroke::new(2.0, self.accent), egui::StrokeKind::Inside);
            }
        }
        resp
    }

    /// アイコンのボタン（`icon_tile`）と同じ地と縁。`rect` は見える範囲。
    pub fn paint_tile(&self, p: &egui::Painter, rect: Rect, enabled: bool, on: bool, pressed: bool, hovered: bool) {
        let r = CornerRadius::same(self.rounding);
        if self.bevel {
            p.rect_filled(rect, r, if pressed || on { self.accent_soft } else { self.bg_elev });
            if !self.double_edge() {
                p.rect_stroke(rect, r, Stroke::new(1.0, self.border_sub), egui::StrokeKind::Inside);
            }
            if enabled {
                self.paint_bevel(p, rect, !(pressed || on));
            }
        } else if pressed || on {
            p.rect_filled(rect, r, self.accent_soft);
        } else if hovered {
            p.rect_filled(rect, r, self.bg_elev);
        }
    }

    /// 幅いっぱい・高さ `h` の押せる1行（乗せると地が付く。`clickable` が false なら押せず地も付かない）。中身は返した箱の中に、呼び出し側が描く。
    /// 読み上げ・試験の名前は `label`。
    pub fn line_row(&self, ui: &mut egui::Ui, h: f32, clickable: bool, label: &str) -> (Rect, egui::Response) {
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), h), if clickable { Sense::click() } else { Sense::hover() });
        resp.widget_info(|| WidgetInfo::labeled(if clickable { egui::Role::Button } else { egui::Role::Label }, true, label));
        let resp = if clickable { resp.on_hover_cursor(CursorIcon::PointingHand) } else { resp };
        if ui.is_rect_visible(rect) && clickable {
            // 乗せた時の地は、字の列の外へ少しはみ出す（字の左の端が、ほかの行の字と同じ位置のまま）
            let bg = rect.expand2(egui::vec2(8.0, 0.0));
            let r = CornerRadius::same(self.rounding);
            if resp.is_pointer_button_down_on() {
                ui.painter().rect_filled(bg, r, self.accent_soft);
            } else if resp.hovered() {
                ui.painter().rect_filled(bg, r, self.hover_fill());
            }
            if resp.has_focus() {
                ui.painter().rect_stroke(bg, r, Stroke::new(2.0, self.accent), egui::StrokeKind::Inside);
            }
        }
        (rect, resp)
    }

    /// マウスの時の高さ `mouse`（点）を、タッチを見つけたら押せる高さ（`btn_height`・44 以上）に上げる。
    fn touch_or(&self, mouse: f32) -> f32 {
        if self.touch_mode { self.btn_height.max(mouse) } else { mouse }
    }

    /// 画面いっぱいに重ねる物（拡大した画像）の後ろの暗幕の色。
    pub fn scrim(&self) -> Color32 {
        Color32::from_black_alpha(215)
    }

    /// 道具の行の高さ（点）: マウスは `TOOL_ROW_H`・タッチを見つけたら押せる高さ。
    pub fn tool_row_h(&self) -> f32 {
        self.touch_or(TOOL_ROW_H)
    }

    /// 自分の発言の角の丸み（点）: 平らなスキンは 12・立体（クラシック）のスキンはスキンの丸み（2）。
    pub fn bubble_radius(&self) -> u8 {
        if self.bevel { self.rounding } else { 12 }
    }

    /// 流れの上に重ねる小さな操作の台（「↑ ↓」・地は `bg_elev`・細い枠・余白 2）。
    pub fn float_frame(&self) -> Frame {
        Frame::new().fill(self.bg_elev).stroke(Stroke::new(1.0, self.border_sub)).corner_radius(CornerRadius::same(self.rounding.max(6))).inner_margin(self.margin_all(2.0))
    }

    /// 自分の発言のふきだし（地は `bg_user`・レトロウィンドウは `border_strong` の線つき・余白 12／10）。
    pub fn bubble_frame(&self) -> Frame {
        let mut f = Frame::new().fill(self.bg_user).corner_radius(CornerRadius::same(self.bubble_radius())).inner_margin(Margin::symmetric(12, 7)).shadow(self.lift_shadow());
        if self.windowed() && !self.double_edge() {
            f = f.stroke(Stroke::new(1.0, self.border_strong));
        }
        f
    }

    // ------------------------------------------------------------ 会話の下の置き場（入力欄・許可・並んだ文）

    /// 会話の下の置き場（許可のカード・並んだ文・入力欄が載る）の枠。地は会話と同じ・上下は `DOCK_PAD_Y`。
    pub fn dock_frame(&self, narrow: bool) -> Frame {
        // ウィンドウの時は落ち着いた灰ベージュ（`bg_panel`）・左右はウィンドウの中の余白
        if self.windowed() {
            return Frame::new().fill(self.bg_panel).inner_margin(self.margin_xy(self.pad_window, DOCK_PAD_Y));
        }
        Frame::new().fill(self.ground_fill(self.bg_base)).inner_margin(Margin::symmetric(if narrow { 6 } else { 8 }, DOCK_PAD_Y as i8))
    }

    /// 入力欄の1つの箱（角は自分の発言と同じ＝平らなスキン 12・クラシック `rounding`）。中に入力・添付のカード・下の1行のアイコン・丸い送信が入る。
    /// フォーカスがある間は朱の太めの枠。立体のスキンは `paint_input_box_edge` で凹みの縁を足す。
    /// **箱の大きさはフォーカスの有無で変えない**（枠線は箱の内側に後から `paint_input_box_edge` で描く＝フォーカスが入っても入力欄・まわりが 1px も動かない）。
    pub fn input_box_frame(&self, _focused: bool) -> Frame {
        Frame::new().fill(self.bg_input).stroke(Stroke::NONE).corner_radius(CornerRadius::same(self.bubble_radius())).inner_margin(Margin::symmetric(12, 5)).shadow(self.lift_shadow())
    }

    /// 入力欄の箱の縁（箱の内側に描く・中身の後）: フォーカスがある間は朱の太めの枠・無い間は細い強い線。立体のスキンは凹みの縁。98 は枠線なし。
    pub fn paint_input_box_edge(&self, painter: &Painter, rect: Rect, focused: bool) {
        if self.double_edge() {
            self.paint_bevel(painter, rect, false);
            return;
        }
        let r = CornerRadius::same(self.bubble_radius());
        if self.windowed() {
            if focused {
                painter.rect_stroke(rect, r, Stroke::new(1.5, self.accent), egui::StrokeKind::Inside);
            }
            self.paint_sunken_edge(painter, rect);
            return;
        }
        let (w, c) = if focused { (1.5, self.accent) } else { (1.0, self.border_strong) };
        painter.rect_stroke(rect, r, Stroke::new(w, c), egui::StrokeKind::Inside);
        self.paint_bevel(painter, rect, false);
    }

    /// 許可・質問・計画のカード（入力欄のすぐ上に固定する物）の枠。地は `bg_card`・枠は強い線・角は入力欄の箱と同じ。
    pub fn dock_card_frame(&self) -> Frame {
        Frame::new()
            .fill(self.bg_card)
            .stroke(self.frame_stroke(1.0, self.border_strong))
            .corner_radius(CornerRadius::same(self.bubble_radius()))
            .inner_margin(Margin::symmetric(DOCK_CARD_PAD_X as i8, DOCK_CARD_PAD_Y as i8))
            .shadow(self.lift_shadow())
    }

    /// カードの中の命令・計画の字の窪み（詰めた形は上下の余白が小さい）。
    pub(super) fn well_frame(&self, dense: super::cards::Dense) -> Frame {
        let mut frame = self.code_well_frame();
        if dense != super::cards::Dense::Full {
            frame.inner_margin.top = frame.inner_margin.top.min(3);
            frame.inner_margin.bottom = frame.inner_margin.bottom.min(3);
        }
        frame
    }

    /// 詰め方ごとのカードの枠（詰めた形は `dock_card_frame` の余白を小さくする）。
    pub(super) fn dense_card_frame(&self, dense: super::cards::Dense) -> Frame {
        let f = self.dock_card_frame();
        match dense {
            super::cards::Dense::Full => f,
            super::cards::Dense::Compact => f.inner_margin(Margin::symmetric(10, 5)),
            super::cards::Dense::Tiny | super::cards::Dense::Review => f.inner_margin(Margin::symmetric(10, 4)),
        }
    }

    /// 枠 1 枚の中身の枠を、頭（下の余白なし）と流れ（上の余白なし）の 2 つに分ける。
    pub fn split_head_body(&self, frame: Frame) -> (Frame, Frame) {
        let m = frame.inner_margin;
        (frame.inner_margin(Margin { bottom: 0, ..m }), frame.inner_margin(Margin { top: 0, ..m }))
    }

    /// 98 のダイアログのタイトルバー（許可・質問・計画のカードの頭）: カードの縁の内側いっぱいに広がる横グラデーション・白い太字。
    /// カードの内側の余白（`DOCK_CARD_PAD_X/Y`）へはみ出して描く（呼び出し側は、カードの中身の先頭でこれを呼ぶ）。98 でなければ何もしない。
    pub fn card_title(&self, ui: &mut egui::Ui, text: &str) {
        // レトロウィンドウ・98: カードもウィンドウ（タイトルバー＋立体の箱）。バーは中身の幅いっぱい・角は `rounding`
        if self.windowed() {
            self.title_strip(ui, |ui| {
                let font = egui::TextStyle::Body.resolve(ui.style());
                self.bold_text(ui, text, font, self.title_fg);
            });
            return;
        }
        if !self.double_edge() {
            return;
        }
        let font = egui::TextStyle::Body.resolve(ui.style());
        let galley = ui.painter().layout_no_wrap(text.to_owned(), font, self.title_fg);
        let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), galley.size().y + 6.0), Sense::hover());
        let ppp = ui.ctx().pixels_per_point();
        let strip = Rect::from_min_max(egui::pos2(rect.left() - (DOCK_CARD_PAD_X - 3.0), rect.top() - (DOCK_CARD_PAD_Y - 3.0)), egui::pos2(rect.right() + (DOCK_CARD_PAD_X - 3.0), rect.bottom()));
        ui.painter().add(egui::Shape::mesh(self.title_gradient_mesh(snap_rect(strip, ppp))));
        let pos = egui::pos2(rect.left() + 2.0, strip.center().y - galley.size().y / 2.0);
        ui.painter().galley(pos, galley.clone(), self.title_fg);
        ui.painter().galley(pos + egui::vec2(0.6, 0.0), galley, self.title_fg);
    }

    /// `card_title` に会話の名前を足した版（名前は題の後ろ・入らない分は「…」）。`pad` はカードの内側の余白（左右, 上下）。
    pub fn card_title_named(&self, ui: &mut egui::Ui, text: &str, name: &str, pad: egui::Vec2) {
        if self.windowed() {
            self.title_strip(ui, |ui| {
                let font = egui::TextStyle::Body.resolve(ui.style());
                self.bold_text(ui, text, font, self.title_fg);
                ui.add_space(self.sp(6.0));
                ui.add(egui::Label::new(egui::RichText::new(name).small().color(self.title_fg)).truncate());
            });
            return;
        }
        if !self.double_edge() {
            return;
        }
        let font = egui::TextStyle::Body.resolve(ui.style());
        let galley = ui.painter().layout_no_wrap(text.to_owned(), font, self.title_fg);
        let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), galley.size().y + 6.0), Sense::hover());
        let ppp = ui.ctx().pixels_per_point();
        let strip = Rect::from_min_max(egui::pos2(rect.left() - (pad.x - 3.0), rect.top() - (pad.y - 3.0).max(0.0)), egui::pos2(rect.right() + (pad.x - 3.0), rect.bottom()));
        ui.painter().add(egui::Shape::mesh(self.title_gradient_mesh(snap_rect(strip, ppp))));
        let pos = egui::pos2(rect.left() + 2.0, strip.center().y - galley.size().y / 2.0);
        ui.painter().galley(pos, galley.clone(), self.title_fg);
        ui.painter().galley(pos + egui::vec2(0.6, 0.0), galley.clone(), self.title_fg);
        let left = pos.x + galley.size().x + 8.0;
        if rect.right() - left > 8.0 {
            let at = Rect::from_min_max(egui::pos2(left, rect.top()), egui::pos2(rect.right(), rect.bottom()));
            let mut cell = ui.new_child(egui::UiBuilder::new().max_rect(at).layout(egui::Layout::left_to_right(egui::Align::Center)));
            cell.add(egui::Label::new(egui::RichText::new(name).small().color(self.title_fg)).truncate());
        }
    }

    /// カードの中の「命令・本文」の窪み（枠線なしの地。立体のスキンは凹みの縁つき）。
    pub fn code_well_frame(&self) -> Frame {
        if self.bevel {
            return self.sunken_frame();
        }
        Frame::new().fill(self.bg_base).corner_radius(CornerRadius::same(8)).inner_margin(Margin::symmetric(10, 8))
    }

    /// 並んだ文（後で送る）のカードの枠（高さを取らない＝上下の余白は小さい）。
    pub fn queue_frame(&self) -> Frame {
        Frame::new()
            .fill(self.bg_card)
            .stroke(self.frame_stroke(1.0, self.border_sub))
            .corner_radius(CornerRadius::same(self.bubble_radius()))
            .inner_margin(Margin::symmetric(8, 6))
            .shadow(self.lift_shadow())
    }

    /// 立体のスキンの、カードの浮いた縁。平らなスキンは何もしない。
    pub fn paint_card_edge(&self, painter: &Painter, rect: Rect) {
        if self.windowed() {
            self.paint_window_edge(painter, rect);
            return;
        }
        self.paint_bevel(painter, rect, true);
    }

    /// 丸い送信・止めるボタン（一辺 `ROUND_BTN`・タッチを見つけたら押せる高さ）。`emphasize`（送る字がある）の時は主の色（朱）・そうでなければ控えめな地。
    /// 平らなスキンは円・立体のスキンは角の丸み `rounding` の四角（縁つき）。読み上げ・試験の名前は `label`（「送信」「止める」）。
    pub fn round_btn(&self, ui: &mut egui::Ui, enabled: bool, emphasize: bool, icon: Icon, label: &str) -> egui::Response {
        self.round_btn_sized(ui, enabled, emphasize, icon, label, self.touch_or(ROUND_BTN))
    }

    /// `round_btn` の、一辺 `side` を選べる版（入力欄の下は `aux_btn()`）。
    pub fn round_btn_sized(&self, ui: &mut egui::Ui, enabled: bool, emphasize: bool, icon: Icon, label: &str, side: f32) -> egui::Response {
        let enabled = enabled && ui.is_enabled();
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(side, side), if enabled { Sense::click() } else { Sense::hover() });
        resp.widget_info(|| WidgetInfo::labeled(egui::Role::Button, enabled, label));
        let resp = if enabled { resp.on_hover_cursor(CursorIcon::PointingHand) } else { resp };
        if ui.is_rect_visible(rect) {
            // 見える丸は、押せる広さ（`side`）より内へ
            let rect = rect.shrink(BTN_INSET);
            let pressed = enabled && resp.is_pointer_button_down_on();
            let r = if self.bevel { CornerRadius::same(self.rounding) } else { CornerRadius::same((rect.width() / 2.0) as u8) };
            let (fill, fg, edge) = if self.double_edge() {
                // 98: 面はいつも同じ灰・字は黒（無効は灰）・「送る」は主のボタンの黒い外枠
                (self.bg_elev, if enabled { self.text_main } else { self.text_faint }, self.border_sub)
            } else if !enabled {
                (self.bg_elev, self.text_faint, self.border_sub)
            } else if emphasize {
                if pressed { (self.accent_soft, self.accent_text, self.accent) } else { (self.accent, self.accent_fg, self.accent) }
            } else if pressed {
                (self.accent_soft, self.text_main, self.accent)
            } else {
                (self.bg_elev, self.text_main, if resp.hovered() { self.border_strong } else { self.border_sub })
            };
            let p = ui.painter();
            let rect = if enabled { self.lifted_body(p, rect, r, pressed) } else { rect };
            p.rect_filled(rect, r, fill);
            if !self.double_edge() {
                p.rect_stroke(rect, r, Stroke::new(1.0, edge), egui::StrokeKind::Inside);
            }
            if enabled && self.bevel {
                self.paint_bevel(p, rect, !pressed);
            }
            let shift = if self.double_edge() && pressed { 1.0 / ui.ctx().pixels_per_point() } else { 0.0 };
            self.paint_icon(p, icon, rect.center() + egui::vec2(shift, shift), rect.width() * 0.52, fg);
            if self.double_edge() && enabled && emphasize && self.btn_default_outline {
                for o in self.outline_pieces(rect, ui.ctx().pixels_per_point()) {
                    ui.painter().rect_filled(o, CornerRadius::ZERO, self.outline_color);
                }
            }
            if resp.has_focus() {
                ui.painter().rect_stroke(rect.expand(1.0), r, Stroke::new(2.0, self.accent), egui::StrokeKind::Inside);
            }
        }
        resp
    }

    /// 答えた後に流れの中へ残る1行（領収）: 左に小さな印（許可＝チェック・断り＝×）・字は控えめな色で1行（長ければ「…」）。読み上げ・試験の名前は字そのまま。
    pub fn receipt_line(&self, ui: &mut egui::Ui, ok: bool, text: &str) -> egui::Response {
        let font = egui::TextStyle::Small.resolve(ui.style());
        let icon = font.size;
        let gap = 6.0;
        let w = (ui.available_width() - icon - gap).max(40.0);
        let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, self.text_muted);
        job.wrap = egui::text::TextWrapping::truncate_at_width(w);
        let galley = ui.painter().layout_job(job);
        let h = galley.size().y.max(icon) + 6.0;
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), h), Sense::hover());
        resp.widget_info(|| WidgetInfo::labeled(egui::Role::Label, true, text));
        if ui.is_rect_visible(rect) {
            let c = egui::pos2(rect.left() + icon / 2.0, rect.center().y);
            self.paint_icon(ui.painter(), if ok { Icon::Check } else { Icon::Close }, c, icon, if ok { self.success } else { self.text_muted });
            ui.painter().galley(egui::pos2(rect.left() + icon + gap, rect.center().y - galley.size().y / 2.0), galley, self.text_muted);
        }
        resp
    }

    /// 選びのボタン（新しい会話の画面の PC・AI・フォルダ・モデル…）: 小さな見出し＋今の値＋下向きの山。押すと一覧（呼び出し側の `Popup`）が開く。
    /// 高さは押せる高さ（`hit()`）・地は `bg_elev`（立体は浮き）。読み上げ・試験の名前は「見出し: 値」。
    pub fn choice_chip(&self, ui: &mut egui::Ui, enabled: bool, caption: &str, value: &str) -> egui::Response {
        self.choice_chip_h(ui, enabled, caption, value, self.hit())
    }

    /// `choice_chip` の、高さ `h` を選べる版（入力欄の下の補助の選びは `aux_chip_h()`）。
    pub fn choice_chip_h(&self, ui: &mut egui::Ui, enabled: bool, caption: &str, value: &str, h: f32) -> egui::Response {
        let font = egui::TextStyle::Small.resolve(ui.style());
        let cap_w = ui.painter().layout_no_wrap(caption.to_owned(), font, self.text_faint).size().x;
        let max_val = (ui.available_width() - cap_w - 56.0).clamp(60.0, 260.0);
        self.choice_chip_fit(ui, enabled, caption, value, h, ChipFit { max_val, ..ChipFit::DEFAULT })
    }

    /// `choice_chip_fit` の選びの幅（点）。`value_w` は値の字の幅。
    pub fn chip_width(&self, ui: &egui::Ui, caption: &str, value_w: f32, fit: ChipFit) -> f32 {
        let font = egui::TextStyle::Small.resolve(ui.style());
        let cap_w = if fit.caption { ui.painter().layout_no_wrap(caption.to_owned(), font, self.text_faint).size().x + CHIP_GAP } else { 0.0 };
        fit.pad * 2.0 + cap_w + value_w.min(fit.max_val) + CHIP_GAP + fit.chev - 2.0
    }

    /// 狭い所で余白・画像を詰め、見出しを外し、値を「…」で切れる選びのボタン。読み上げ・試験の名前はいつも「見出し: 値」の全部。
    pub fn choice_chip_fit(&self, ui: &mut egui::Ui, enabled: bool, caption: &str, value: &str, h: f32, fit: ChipFit) -> egui::Response {
        let enabled = enabled && ui.is_enabled();
        let label = format!("{caption}: {value}");
        let font = egui::TextStyle::Small.resolve(ui.style());
        let cap = fit.caption.then(|| ui.painter().layout_no_wrap(caption.to_owned(), font.clone(), self.text_faint));
        let mut job = egui::text::LayoutJob::simple_singleline(value.to_owned(), font, if enabled { self.text_main } else { self.text_faint });
        job.wrap = egui::text::TextWrapping::truncate_at_width(fit.max_val);
        let val = ui.painter().layout_job(job);
        let (pad, gap, chev) = (fit.pad, CHIP_GAP, fit.chev);
        let cap_w = cap.as_ref().map_or(0.0, |c| c.size().x + gap);
        let width = pad + cap_w + val.size().x + gap + chev + pad - 2.0;
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, h), if enabled { Sense::click() } else { Sense::hover() });
        resp.widget_info(|| WidgetInfo::labeled(egui::Role::Button, enabled, &label));
        let resp = if enabled { resp.on_hover_cursor(CursorIcon::PointingHand) } else { resp };
        if ui.is_rect_visible(rect) {
            // 見える高さは、押せる広さ（`h`）より上下を内へ
            let rect = rect.shrink2(egui::vec2(0.0, BTN_INSET));
            let r = CornerRadius::same(if self.bevel { self.rounding } else { 8 });
            let p = ui.painter();
            let rect = if enabled { self.lifted_body(p, rect, r, resp.is_pointer_button_down_on()) } else { rect };
            let fill = if self.double_edge() { self.bg_elev } else if enabled && resp.is_pointer_button_down_on() { self.accent_soft } else if enabled && resp.hovered() { self.bg_card } else { self.bg_elev };
            p.rect_filled(rect, r, fill);
            if !self.double_edge() {
                p.rect_stroke(rect, r, Stroke::new(1.0, if enabled && resp.hovered() { self.border_strong } else { self.border_sub }), egui::StrokeKind::Inside);
            }
            if enabled && self.bevel {
                self.paint_bevel(p, rect, !resp.is_pointer_button_down_on());
            }
            let cy = rect.center().y;
            let mut x = rect.left() + pad;
            if let Some(cap) = &cap {
                p.galley(egui::pos2(x, cy - cap.size().y / 2.0), cap.clone(), self.text_faint);
                x += cap.size().x + gap;
            }
            p.galley(egui::pos2(x, cy - val.size().y / 2.0), val.clone(), self.text_main);
            x += val.size().x + gap;
            self.paint_icon(p, Icon::ChevronDown, egui::pos2(x + chev / 2.0, cy), chev, if enabled { self.text_muted } else { self.text_faint });
            if resp.has_focus() {
                p.rect_stroke(rect, r, Stroke::new(2.0, self.accent), egui::StrokeKind::Inside);
            }
        }
        resp
    }

    /// 入力欄の上の「候補」の 1 つ（チップ）: 高さは `SUG_CHIP_H`（点・44 以上＝マウスでも押しやすい・高さ固定）・字は 1 行（`max_w` を越えたら「…」・全文は乗せた時に出す）。
    /// 地は `bg_elev`（立体は浮き）・押すと `accent_soft`。読み上げ・試験の名前は字そのまま。
    /// `ai`（AI の候補）は地を塗らず朱の細い枠だけにし、字の頭に小さく「AI」を付ける（読み上げ・試験の名前は「AI の候補: 字」）。台本の選び肢は今まで通り塗り。
    /// `suggest_chip` が字を切らない時の幅（点）。
    pub fn suggest_chip_width(&self, ui: &egui::Ui, text: &str, ai: bool) -> f32 {
        let text_w = ui.painter().layout_no_wrap(text.to_owned(), egui::TextStyle::Body.resolve(ui.style()), self.text_main).size().x;
        let mark_w = ai.then(|| ui.painter().layout_no_wrap(AI_MARK.to_owned(), egui::TextStyle::Small.resolve(ui.style()), self.accent_text).size().x + self.sp(6.0));
        text_w + mark_w.unwrap_or(0.0) + self.sp(14.0) * 2.0 + 0.5
    }

    pub fn suggest_chip(&self, ui: &mut egui::Ui, enabled: bool, text: &str, max_w: f32, ai: bool) -> egui::Response {
        let enabled = enabled && ui.is_enabled();
        let font = egui::TextStyle::Body.resolve(ui.style());
        let pad = self.sp(14.0);
        let mark = ai.then(|| {
            ui.painter().layout_no_wrap(AI_MARK.to_owned(), egui::TextStyle::Small.resolve(ui.style()), if enabled { self.accent_text } else { self.text_faint })
        });
        let mark_w = mark.as_ref().map_or(0.0, |m| m.size().x + self.sp(6.0));
        let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, if enabled { self.text_main } else { self.text_faint });
        job.wrap = egui::text::TextWrapping::truncate_at_width((max_w - pad * 2.0 - mark_w).max(self.sp(24.0)));
        let galley = ui.painter().layout_job(job);
        let full_w = ui.painter().layout_no_wrap(text.to_owned(), egui::TextStyle::Body.resolve(ui.style()), self.text_main).size().x;
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(mark_w + galley.size().x + pad * 2.0, SUG_CHIP_H), if enabled { Sense::click() } else { Sense::hover() });
        let name = if ai { format!("{}: {text}", ai_name()) } else { text.to_owned() };
        resp.widget_info(|| WidgetInfo::labeled(egui::Role::Button, enabled, name.as_str()));
        let resp = if enabled { resp.on_hover_cursor(CursorIcon::PointingHand) } else { resp };
        // 「…」で切った候補だけ、乗せると全文を出す（切っていない候補に出すと、読み上げ・試験の名前が重なる）
        let resp = if full_w > galley.size().x + 0.5 { resp.on_hover_text(text) } else { resp };
        if ui.is_rect_visible(rect) {
            let r = CornerRadius::same(if self.bevel { self.rounding } else { 8 });
            let p = ui.painter();
            if ai {
                // AI の候補: 地は塗らない（押している間だけ accent_soft）・朱の細い枠（立体の skin でも平らな枠＝台本の浮いた箱と見分ける）
                let fill = if enabled && resp.is_pointer_button_down_on() { self.accent_soft } else { Color32::TRANSPARENT };
                p.rect_filled(rect, r, fill);
                p.rect_stroke(rect, r, Stroke::new(1.0, if enabled { self.accent } else { self.border_sub }), egui::StrokeKind::Inside);
            } else {
                let rect = if enabled { self.lifted_body(p, rect, r, resp.is_pointer_button_down_on()) } else { rect };
                let fill = if self.double_edge() { self.bg_elev } else if enabled && resp.is_pointer_button_down_on() { self.accent_soft } else if enabled && resp.hovered() { self.bg_card } else { self.bg_elev };
                p.rect_filled(rect, r, fill);
                if !self.double_edge() {
                    p.rect_stroke(rect, r, Stroke::new(1.0, if enabled && resp.hovered() { self.border_strong } else { self.border_sub }), egui::StrokeKind::Inside);
                }
                if enabled && self.bevel {
                    self.paint_bevel(p, rect, !resp.is_pointer_button_down_on());
                }
            }
            let inner = egui::Rect::from_min_max(egui::pos2(rect.left() + mark_w, rect.top()), rect.right_bottom());
            if let Some(m) = mark {
                let at = egui::pos2(rect.left() + pad, rect.center().y - m.size().y / 2.0);
                p.galley(at, m, self.accent_text);
            }
            p.galley(Align2::CENTER_CENTER.align_size_within_rect(galley.size(), inner).min, galley, self.text_main);
            if resp.has_focus() {
                p.rect_stroke(rect, r, Stroke::new(2.0, self.accent), egui::StrokeKind::Inside);
            }
        }
        resp
    }

    /// 入力欄の上の「候補が出ない訳」の 1 行（候補の列と同じ場所・同じ高さ `SUG_CHIP_H`＝出入りしても入力欄は動かない）: 薄い小さい字で「(i) 頭の文」だけ（「ⓘ」が egui の同梱フォントにあるか確かめられなかったので、必ず出る ASCII の「(i)」にした）。
    /// 押すと同じ高さのまま「全文（頭の文：訳）」に替わり（2 行まで・長ければ「…」）、もう一度押すと戻る（`open` は呼ぶ側が持つ）。
    /// 読み上げ・試験の名前は全文（押す前も）。地は塗らない（邪魔にならない）。
    pub fn suggest_why(&self, ui: &mut egui::Ui, head: &str, full: &str, open: bool) -> egui::Response {
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), SUG_CHIP_H), Sense::click());
        resp.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, full));
        let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
        if ui.is_rect_visible(rect) {
            let pad = self.sp(8.0);
            let color = if resp.hovered() { self.text_main } else { self.text_faint };
            let text = if open { full.to_owned() } else { format!("(i) {head}") };
            let mut job = egui::text::LayoutJob::single_section(text, egui::TextFormat::simple(egui::TextStyle::Small.resolve(ui.style()), color));
            job.wrap.max_width = (rect.width() - pad * 2.0).max(self.sp(40.0));
            job.wrap.max_rows = if open { 2 } else { 1 };
            job.wrap.break_anywhere = true;
            let galley = ui.painter().layout_job(job);
            ui.painter().galley(egui::pos2(rect.left() + pad, rect.center().y - galley.size().y / 2.0), galley, color);
            if resp.has_focus() {
                ui.painter().rect_stroke(rect, CornerRadius::same(8), Stroke::new(2.0, self.accent), egui::StrokeKind::Inside);
            }
        }
        resp
    }

    /// 並んだ文を動かす時の「ここへ入る」の線（物理 2px・朱）。
    pub fn paint_drop_line(&self, painter: &Painter, left: f32, right: f32, y: f32) {
        let ppp = painter.ctx().pixels_per_point();
        let top = snap(y, ppp);
        painter.rect_filled(Rect::from_min_max(egui::pos2(left, top - 1.0 / ppp), egui::pos2(right, top + 1.0 / ppp)), CornerRadius::ZERO, self.accent);
    }

    /// 「↓ 新着」の丸薬（高さ `PILL_H`・地 `bg_elev`・細い枠と薄い影）。`emphasize`（新着がある）の時は朱の字。読み上げ・試験の名前は `label`。
    pub fn pill(&self, ui: &mut egui::Ui, icon: Icon, text: &str, label: &str, emphasize: bool) -> egui::Response {
        let font = egui::TextStyle::Small.resolve(ui.style());
        let color = if emphasize { self.accent_text } else { self.text_main };
        let galley = ui.painter().layout_no_wrap(text.to_owned(), font, color);
        let (icon_w, gap, pad) = (14.0, 6.0, 14.0);
        let (height, width) = (self.touch_or(PILL_H), pad * 2.0 + icon_w + gap + galley.size().x);
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, height), Sense::click());
        resp.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, label));
        let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
        if ui.is_rect_visible(rect) {
            let radius = if self.double_edge() {
                CornerRadius::ZERO
            } else if self.windowed() {
                CornerRadius::same(self.rounding)
            } else {
                CornerRadius::same((height / 2.0) as u8)
            };
            let p = ui.painter();
            let rect = if self.lift && !self.double_edge() && !self.windowed() { self.lifted_body(p, rect, radius, resp.is_pointer_button_down_on()) } else { rect };
            if self.double_edge() {
                // 98: 丸薬でなく四角い浮きのボタン（影なし）
                p.rect_filled(rect, radius, self.bg_elev);
                self.paint_bevel(p, rect, !resp.is_pointer_button_down_on());
            } else if self.windowed() {
                let pressed = resp.is_pointer_button_down_on();
                let fill = if pressed { self.accent_soft } else { self.bg_elev };
                p.rect_filled(rect, radius, fill);
                p.rect_stroke(rect, radius, Stroke::new(1.0, if resp.hovered() { self.border_strong } else { self.border_sub }), egui::StrokeKind::Inside);
                self.paint_bevel(p, rect, !pressed);
            } else {
                // 浮かせるスキン（和紙）は影の形をほかの部品と同じ `lifted_body` で描く（押すと影を消して 1 点沈む）。ほかの平らなスキンは今まで通り
                if !self.lift {
                    let shadow = egui::Shadow { offset: [0, 2], blur: 8, spread: 0, color: Color32::from_black_alpha(if self.dark { 110 } else { 38 }) };
                    p.add(shadow.as_shape(rect, radius));
                }
                let fill = if resp.is_pointer_button_down_on() { self.accent_soft } else { self.bg_elev };
                p.rect_filled(rect, radius, fill);
                p.rect_stroke(rect, radius, Stroke::new(1.0, if resp.hovered() { self.border_strong } else { self.border_sub }), egui::StrokeKind::Inside);
            }
            self.paint_icon(p, icon, egui::pos2(rect.left() + pad + icon_w / 2.0, rect.center().y), icon_w, color);
            p.galley(egui::pos2(rect.left() + pad + icon_w + gap, rect.center().y - galley.size().y / 2.0), galley, color);
            if resp.has_focus() {
                p.rect_stroke(rect, radius, Stroke::new(2.0, self.accent), egui::StrokeKind::Inside);
            }
        }
        resp
    }

    /// タブの数の丸薬の字（99 を超えたら「99+」）。
    fn tab_badge_text(n: usize) -> String {
        if n > 99 { "99+".to_owned() } else { n.to_string() }
    }

    /// タブの字の右に添える数の丸薬の幅（点）。
    fn tab_badge_width(&self, painter: &Painter, font: &egui::FontId, n: usize) -> f32 {
        let g = painter.layout_no_wrap(Self::tab_badge_text(n), font.clone(), Color32::PLACEHOLDER);
        (g.size().x + 10.0).max(g.size().y + 2.0)
    }

    /// タブの字（と、あれば右に数の丸薬）を、`center` を中心に描く。`bold`＝同じ字を 0.6 点ずらして重ねて太く見せる（レトロウィンドウの選んだタブ）。
    #[allow(clippy::too_many_arguments)]
    fn paint_tab_label(&self, painter: &Painter, center: egui::Pos2, label: &str, badge: Option<usize>, font: &egui::FontId, color: Color32, bold: bool) {
        let g = painter.layout_no_wrap(label.to_owned(), font.clone(), color);
        let badge_w = badge.map(|n| self.tab_badge_width(painter, font, n));
        let total = g.size().x + badge_w.map_or(0.0, |w| TAB_BADGE_GAP + w);
        let x0 = center.x - total / 2.0;
        let pos = egui::pos2(x0, center.y - g.size().y / 2.0);
        painter.galley(pos, g.clone(), color);
        if bold {
            painter.galley(pos + egui::vec2(0.6, 0.0), g.clone(), color);
        }
        if let (Some(n), Some(w)) = (badge, badge_w) {
            let gb = painter.layout_no_wrap(Self::tab_badge_text(n), font.clone(), self.accent_text);
            let rect = Rect::from_min_size(egui::pos2(x0 + g.size().x + TAB_BADGE_GAP, center.y - (gb.size().y + 2.0) / 2.0), egui::vec2(w, gb.size().y + 2.0));
            painter.rect_filled(rect, if self.double_edge() { CornerRadius::ZERO } else { CornerRadius::same(u8::MAX) }, self.accent_soft);
            painter.galley(Align2::CENTER_CENTER.align_size_within_rect(gb.size(), rect).min, gb, self.accent_text);
        }
    }

    /// 下線のタブ（高さ `TAB_H`・字は補足の大きさ・選んでいるタブは字が濃く、下に朱の太い線）。入りきらない分は右の「⋯」から選べる（選んでいるタブは必ず見える）。
    /// 押されたタブの番を返す。タブの読み上げ・試験の名前はその字。
    /// `badges` は字の右に添える数（None＝添えない・`labels` と同じ並び）。数の読み上げは付けない（名前はいつも字だけ）。
    /// `extra` を渡すと「⋯」をいつも出し、その一覧の最後にタブでない項目（字は `extra`）を置く。押されると `labels.len()` を返す。
    pub fn tab_strip(&self, ui: &mut egui::Ui, labels: &[&str], badges: &[Option<usize>], selected: usize, extra: Option<&str>) -> Option<usize> {
        const PAD: f32 = 12.0;
        const MORE_W: f32 = 36.0;
        let font = egui::TextStyle::Small.resolve(ui.style());
        let avail = ui.available_width();
        let galleys: Vec<_> = labels.iter().map(|l| ui.painter().layout_no_wrap((*l).to_owned(), font.clone(), self.text_muted)).collect();
        let badge_w = |i: usize| badges.get(i).copied().flatten().map_or(0.0, |n| TAB_BADGE_GAP + self.tab_badge_width(ui.painter(), &font, n));
        let widths: Vec<f32> = galleys.iter().enumerate().map(|(i, g)| g.size().x + badge_w(i) + PAD * 2.0).collect();
        // レトロウィンドウのタブは間をあけて並べる＝入る数を数える時もその分を足す（「ほかのタブ」が最後のタブに重ならない）
        let between = if self.windowed() && !self.double_edge() { RETRO_TAB_GAP } else { 0.0 };
        let n = labels.len();
        // `extra` は、いつも隠れている最後のタブとして「⋯」の一覧に出す（字の幅は量らない＝行には並ばない）
        let all: Vec<&str> = labels.iter().copied().chain(extra).collect();
        let labels = &all[..];
        let mut visible: Vec<usize> = (0..n).collect();
        if extra.is_some() || widths.iter().map(|w| w + between).sum::<f32>() > avail {
            let room = avail - MORE_W;
            let mut used = 0.0;
            visible.clear();
            for (i, w) in widths.iter().enumerate() {
                if used + w + between > room {
                    break;
                }
                visible.push(i);
                used += w + between;
            }
            if selected < n && !visible.contains(&selected) {
                while !visible.is_empty() && used + widths[selected] + between > room {
                    used -= widths[visible.pop().unwrap_or(0)] + between;
                }
                visible.push(selected);
            }
        }
        let hidden: Vec<usize> = (0..labels.len()).filter(|i| !visible.contains(i)).collect();
        let tab_h = self.touch_or(TAB_H);
        if self.double_edge() {
            return self.tab_strip98(ui, labels, badges, selected, &visible, &hidden, &widths, tab_h);
        }
        if self.windowed() {
            return self.tab_strip_retro(ui, labels, badges, selected, &visible, &hidden, &widths, tab_h);
        }
        let (row, _) = ui.allocate_exact_size(egui::vec2(avail, tab_h), Sense::hover());
        let ppp = ui.ctx().pixels_per_point();
        let px = 1.0 / ppp;
        let base = snap(row.bottom() - px, ppp);
        ui.painter().rect_filled(Rect::from_min_max(egui::pos2(row.left(), base), egui::pos2(row.right(), base + px)), CornerRadius::ZERO, self.border_sub);
        let mut picked = None;
        let mut x = row.left();
        for &i in &visible {
            let rect = Rect::from_min_size(egui::pos2(x, row.top()), egui::vec2(widths[i], tab_h));
            x += widths[i];
            let resp = ui.interact(rect, ui.scope_id().with(("tab", i)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            resp.widget_info(|| WidgetInfo::selected(egui::Role::Button, true, i == selected, labels[i]));
            let on = i == selected;
            if resp.hovered() && !on {
                ui.painter().rect_filled(Rect::from_min_max(rect.min, egui::pos2(rect.max.x, base)), CornerRadius::same(self.rounding), self.bg_elev);
            }
            let color = if on || resp.hovered() { self.text_main } else { self.text_muted };
            self.paint_tab_label(ui.painter(), egui::pos2(rect.center().x, rect.center().y - px), labels[i], badges.get(i).copied().flatten(), &font, color, false);
            if on {
                let h = 2.0 * px;
                let top = snap(row.bottom() - h, ppp);
                ui.painter().rect_filled(Rect::from_min_max(egui::pos2(rect.left() + PAD * 0.5, top), egui::pos2(rect.right() - PAD * 0.5, top + h)), CornerRadius::ZERO, self.accent);
            }
            if resp.has_focus() {
                ui.painter().rect_stroke(rect, CornerRadius::same(self.rounding), Stroke::new(2.0, self.accent), egui::StrokeKind::Inside);
            }
            if resp.clicked() {
                picked = Some(i);
            }
        }
        if !hidden.is_empty() {
            let rect = Rect::from_min_size(egui::pos2(x, row.top()), egui::vec2(MORE_W, tab_h));
            let resp = ui.interact(rect, ui.scope_id().with("tab_more"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand).on_hover_text(t("skin.more_tabs"));
            resp.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, t("skin.more_tabs")));
            if resp.hovered() {
                ui.painter().rect_filled(Rect::from_min_max(rect.min, egui::pos2(rect.max.x, base)), CornerRadius::same(self.rounding), self.bg_elev);
            }
            self.paint_icon(ui.painter(), Icon::More, rect.center(), 18.0, if resp.hovered() { self.text_main } else { self.text_muted });
            egui::Popup::menu(&resp).show(|ui| {
                ui.set_min_width(160.0);
                for &i in &hidden {
                    if self.toggle_btn(ui, true, i == selected, labels[i]).clicked() {
                        picked = Some(i);
                    }
                }
            });
        }
        picked
    }

    /// 98 のタブ（`tab_strip` の 98 版）。タブの下に、縁つきのページ（浮き）を引く。選んだタブは 2px 上へ出て・両わきに 2px 広がり、ページの上の縁を消す。
    /// 呼び出し側は、この後の中身を `ui.available_rect_before_wrap()` を少し内へ入れた箱の中に置く（ページの縁に重ならないように）。
    #[allow(clippy::too_many_arguments)]
    fn tab_strip98(&self, ui: &mut egui::Ui, labels: &[&str], badges: &[Option<usize>], selected: usize, visible: &[usize], hidden: &[usize], widths: &[f32], tab_h: f32) -> Option<usize> {
        const MORE_W: f32 = 36.0;
        // 選んでいないタブは、選んだタブより上が 2px 低い（98.css の margin-top: -2px）
        const LIFT: f32 = 2.0;
        let font = egui::TextStyle::Small.resolve(ui.style());
        let whole = ui.available_rect_before_wrap();
        let (row, _) = ui.allocate_exact_size(egui::vec2(whole.width(), tab_h), Sense::hover());
        let ppp = ui.ctx().pixels_per_point();
        let px = 1.0 / ppp;
        // ページ（浮きの縁）: 上の縁はタブの下の 2px
        let page = Rect::from_min_max(egui::pos2(whole.left(), row.bottom() - 2.0 * px), egui::pos2(whole.right(), whole.bottom().max(row.bottom())));
        for (r, c) in self.bevel_pieces(page, true, ppp) {
            ui.painter().rect_filled(r, CornerRadius::ZERO, c);
        }
        let mut picked = None;
        let mut x = row.left() + 2.0;
        let mut chosen: Option<(Rect, usize)> = None;
        for &i in visible {
            let rect = Rect::from_min_size(egui::pos2(x, row.top()), egui::vec2(widths[i], tab_h));
            x += widths[i];
            let resp = ui.interact(rect, ui.scope_id().with(("tab", i)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            resp.widget_info(|| WidgetInfo::selected(egui::Role::Button, true, i == selected, labels[i]));
            if i == selected {
                chosen = Some((rect, i));
            } else {
                let face = Rect::from_min_max(egui::pos2(rect.left(), row.top() + LIFT), egui::pos2(rect.right(), row.bottom() - 2.0 * px));
                self.paint_tab98(ui.painter(), face, ppp);
                self.paint_tab_label(ui.painter(), face.center(), labels[i], badges.get(i).copied().flatten(), &font, self.text_muted, false);
            }
            if resp.has_focus() {
                let r = rect.shrink2(egui::vec2(3.0, 5.0));
                ui.painter().extend(egui::Shape::dashed_line(&[r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()], Stroke::new(px, self.text_main), 1.0, 1.0));
            }
            if resp.clicked() {
                picked = Some(i);
            }
        }
        if let Some((rect, i)) = chosen {
            let face = Rect::from_min_max(egui::pos2(rect.left() - 2.0 * px, row.top()), egui::pos2(rect.right() + 2.0 * px, row.bottom()));
            self.paint_tab98(ui.painter(), face, ppp);
            self.paint_tab_label(ui.painter(), face.center(), labels[i], badges.get(i).copied().flatten(), &font, self.text_main, false);
        }
        if !hidden.is_empty() {
            let rect = Rect::from_min_size(egui::pos2(x, row.top()), egui::vec2(MORE_W, tab_h));
            let resp = ui.interact(rect, ui.scope_id().with("tab_more"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand).on_hover_text(t("skin.more_tabs"));
            resp.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, t("skin.more_tabs")));
            let face = Rect::from_min_max(egui::pos2(rect.left() + 2.0, row.top() + LIFT), egui::pos2(rect.right() - 2.0, row.bottom() - 2.0 * px));
            ui.painter().rect_filled(face, CornerRadius::ZERO, self.bg_elev);
            self.paint_bevel(ui.painter(), face, !resp.is_pointer_button_down_on());
            self.paint_icon(ui.painter(), Icon::More, face.center(), 18.0, self.text_main);
            egui::Popup::menu(&resp).show(|ui| {
                ui.set_min_width(160.0);
                for &i in hidden {
                    if self.toggle_btn(ui, true, i == selected, labels[i]).clicked() {
                        picked = Some(i);
                    }
                }
            });
        }
        picked
    }

    /// 98 のタブの1枚（面・上と左は 外 明＋内 明・右は 外 暗＋内 暗・下は開いている）。
    fn paint_tab98(&self, painter: &Painter, rect: Rect, pixels_per_point: f32) {
        let px = 1.0 / pixels_per_point;
        let r = snap_rect(rect, pixels_per_point);
        painter.rect_filled(r, CornerRadius::ZERO, self.bg_panel);
        let bar = |a: egui::Pos2, b: egui::Pos2, c: Color32| painter.rect_filled(Rect::from_min_max(a, b), CornerRadius::ZERO, c);
        bar(r.min, egui::pos2(r.max.x, r.min.y + px), self.bevel_outer_hi);
        bar(r.min, egui::pos2(r.min.x + px, r.max.y), self.bevel_outer_hi);
        bar(egui::pos2(r.min.x + px, r.min.y + px), egui::pos2(r.max.x - 2.0 * px, r.min.y + 2.0 * px), self.bevel_inner_hi);
        bar(egui::pos2(r.min.x + px, r.min.y + px), egui::pos2(r.min.x + 2.0 * px, r.max.y), self.bevel_inner_hi);
        bar(egui::pos2(r.max.x - px, r.min.y), r.max, self.bevel_outer_lo);
        bar(egui::pos2(r.max.x - 2.0 * px, r.min.y + px), egui::pos2(r.max.x - px, r.max.y), self.bevel_inner_lo);
    }

    /// レトロウィンドウのタブ（立体ベベルのタブボタン・選んだタブは薄い青地に凹み＋濃紺の縁・未選択は浮き）。
    #[allow(clippy::too_many_arguments)]
    fn tab_strip_retro(&self, ui: &mut egui::Ui, labels: &[&str], badges: &[Option<usize>], selected: usize, visible: &[usize], hidden: &[usize], widths: &[f32], tab_h: f32) -> Option<usize> {
        const MORE_W: f32 = 36.0;
        const GAP: f32 = RETRO_TAB_GAP;
        let font = egui::TextStyle::Small.resolve(ui.style());
        let avail = ui.available_width();
        let (row, _) = ui.allocate_exact_size(egui::vec2(avail, tab_h), Sense::hover());
        let ppp = ui.ctx().pixels_per_point();
        let px = 1.0 / ppp;
        let base = snap(row.bottom() - px, ppp);
        ui.painter().rect_filled(Rect::from_min_max(egui::pos2(row.left(), base), egui::pos2(row.right(), base + px)), CornerRadius::ZERO, self.border_sub);
        let r = CornerRadius::same(self.rounding);
        let mut picked = None;
        let mut x = row.left();
        for &i in visible {
            let on = i == selected;
            let face = Rect::from_min_max(egui::pos2(x, row.top() + if on { 0.0 } else { 2.0 }), egui::pos2((x + widths[i]).min(row.right()), base));
            x += widths[i] + GAP;
            let resp = ui.interact(face, ui.scope_id().with(("tab", i)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            resp.widget_info(|| WidgetInfo::selected(egui::Role::Button, true, on, labels[i]));
            let p = ui.painter();
            let fill = if on || resp.is_pointer_button_down_on() { self.accent_soft } else { self.bg_elev };
            let edge = if on { self.accent } else if resp.hovered() { self.border_strong } else { self.border_sub };
            p.rect_filled(face, r, fill);
            self.paint_bevel(p, face, !(on || resp.is_pointer_button_down_on()));
            p.rect_stroke(face, r, Stroke::new(if on { 1.5 } else { 1.0 }, edge), egui::StrokeKind::Inside);
            let fg = if on || resp.hovered() { self.text_main } else { self.text_muted };
            self.paint_tab_label(p, face.center(), labels[i], badges.get(i).copied().flatten(), &font, fg, on);
            if resp.has_focus() {
                p.rect_stroke(face, r, Stroke::new(2.0, self.accent), egui::StrokeKind::Inside);
            }
            if resp.clicked() {
                picked = Some(i);
            }
        }
        if !hidden.is_empty() {
            let face = Rect::from_min_max(egui::pos2(x.min(row.right() - MORE_W), row.top() + 2.0), egui::pos2((x + MORE_W).min(row.right()), base));
            let resp = ui.interact(face, ui.scope_id().with("tab_more"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand).on_hover_text(t("skin.more_tabs"));
            resp.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, t("skin.more_tabs")));
            let p = ui.painter();
            p.rect_filled(face, r, if resp.is_pointer_button_down_on() { self.accent_soft } else { self.bg_elev });
            self.paint_bevel(p, face, !resp.is_pointer_button_down_on());
            p.rect_stroke(face, r, Stroke::new(1.0, if resp.hovered() { self.border_strong } else { self.border_sub }), egui::StrokeKind::Inside);
            self.paint_icon(p, Icon::More, face.center(), 18.0, if resp.hovered() { self.text_main } else { self.text_muted });
            egui::Popup::menu(&resp).show(|ui| {
                ui.set_min_width(160.0);
                for &i in hidden {
                    if self.toggle_btn(ui, true, i == selected, labels[i]).clicked() {
                        picked = Some(i);
                    }
                }
            });
        }
        picked
    }

    /// 一行の入力欄。98・レトロウィンドウは白地（暗い画面は黒地）の凹みの箱・それ以外は今までの egui の入力欄。`enabled` が false なら打てない。
    pub fn text_field(&self, ui: &mut egui::Ui, enabled: bool, edit: egui::TextEdit<'_>) -> egui::Response {
        if self.double_edge() {
            return self
                .show_framed(ui, Frame::new().fill(self.bg_input).inner_margin(Margin::symmetric(4, 3)), Edge::Sunken, |ui| {
                    ui.spacing_mut().interact_size.y = (self.hit() - 6.0).max(20.0);
                    ui.add_enabled(enabled, edit.frame(Frame::NONE))
                })
                .inner;
        }
        if self.windowed() {
            return self
                .show_framed(ui, Frame::new().fill(self.bg_input).corner_radius(CornerRadius::same(self.rounding)).inner_margin(Margin::symmetric(6, 4)), Edge::Sunken, |ui| {
                    ui.spacing_mut().interact_size.y = (self.hit() - 8.0).max(20.0);
                    ui.add_enabled(enabled, edit.frame(Frame::NONE))
                })
                .inner;
        }
        ui.add_enabled(enabled, edit)
    }

    /// 一覧の1行（行全体が押せる・高さは押せる高さ）。選んでいる行は、98 では #000080 地に白字・レトロウィンドウでは薄い青地に濃紺の縁・それ以外は egui の選べるラベル。乗せた行は薄い地。
    /// `enabled` が false なら押せない（98・レトロウィンドウは字が薄くなる・ほかのスキンは `ui.add_enabled` の見た目）。
    pub fn select_row(&self, ui: &mut egui::Ui, enabled: bool, selected: bool, text: &str) -> egui::Response {
        if !(self.double_edge() || self.windowed()) {
            if enabled {
                return self.touch(ui, |ui| ui.selectable_label(selected, RichText::new(text).color(self.text_main)));
            }
            return ui.add_enabled_ui(false, |ui| self.touch(ui, |ui| ui.selectable_label(selected, RichText::new(text).color(self.text_main)))).inner;
        }
        ui.add_enabled_ui(enabled, |ui| {
            let enabled = ui.is_enabled();
            let font = egui::TextStyle::Body.resolve(ui.style());
            let solid = self.select_style == SelectStyle::Solid;
            let fg = if !enabled { self.text_faint } else if selected && solid { self.select_fg() } else { self.text_main };
            let galley = ui.painter().layout_no_wrap(text.to_owned(), font, fg);
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), self.hit()), if enabled { Sense::click() } else { Sense::hover() });
            resp.widget_info(|| WidgetInfo::selected(egui::Role::Button, enabled, selected, text));
            let resp = if enabled { resp.on_hover_cursor(CursorIcon::PointingHand) } else { resp };
            if ui.is_rect_visible(rect) {
                let r = CornerRadius::same(self.rounding);
                if selected {
                    if solid {
                        ui.painter().rect_filled(rect, r, self.select_bg());
                    } else {
                        ui.painter().rect_filled(rect, r, self.accent_soft);
                        ui.painter().rect_stroke(rect, r, Stroke::new(1.0, self.accent), egui::StrokeKind::Inside);
                    }
                } else if enabled && resp.hovered() {
                    ui.painter().rect_filled(rect, r, self.hover_fill());
                }
                ui.painter().galley(egui::pos2(rect.left() + 8.0, rect.center().y - galley.size().y / 2.0), galley, fg);
            }
            resp
        })
        .inner
    }

    /// カード内の進捗バーの未達部分（トラック）の色。和紙・フラット暖色の明るい画面は `bg_input == bg_card` なので `bg_elev` を使い、0% でもバーの枠が沈まないようにする。
    pub fn progress_track_color(&self) -> Color32 {
        if !self.dark && self.bg_input == self.bg_card { self.bg_elev } else { self.bg_input }
    }

    /// 使用量などの棒（割合 `frac`＝0〜1・`fill` は塗りの色・`text` は棒の説明）。字はどのスキンでも棒の上に置く（長い字は折り返す）。98・レトロウィンドウの棒は凹みの枠に描き、ほかのスキンは egui の棒。
    pub fn progress_bar(&self, ui: &mut egui::Ui, frac: f32, fill: Color32, text: &str) -> egui::Response {
        let frac = frac.clamp(0.0, 1.0);
        if self.double_edge() {
            ui.add(egui::Label::new(RichText::new(text).small().color(self.text_main)).wrap());
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 20.0), Sense::hover());
            resp.widget_info(|| WidgetInfo::labeled(egui::Role::ProgressIndicator, true, text));
            if ui.is_rect_visible(rect) {
                let ppp = ui.ctx().pixels_per_point();
                let p = ui.painter();
                p.rect_filled(rect, CornerRadius::ZERO, self.bg_input);
                self.paint_bevel(p, rect, false);
                // ブロック: 幅 9・間 2（物理ピクセルにそろえる）・溝の内側 2px から
                let inner = rect.shrink(3.0);
                let (block, gap) = (snap(9.0, ppp), snap(2.0, ppp));
                let n = ((inner.width() * frac + gap) / (block + gap)).floor().max(if frac > 0.0 { 1.0 } else { 0.0 });
                for i in 0..n as usize {
                    let x = snap(inner.left() + i as f32 * (block + gap), ppp);
                    p.rect_filled(Rect::from_min_max(egui::pos2(x, snap(inner.top(), ppp)), egui::pos2((x + block).min(inner.right()), snap(inner.bottom(), ppp))), CornerRadius::ZERO, fill);
                }
            }
            return resp;
        }
        if self.windowed() {
            ui.add(egui::Label::new(RichText::new(text).small().color(self.text_main)).wrap());
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 18.0), Sense::hover());
            resp.widget_info(|| WidgetInfo::labeled(egui::Role::ProgressIndicator, true, text));
            if ui.is_rect_visible(rect) {
                let p = ui.painter();
                p.rect_filled(rect, CornerRadius::same(self.rounding), self.bg_input);
                if frac > 0.0 {
                    let inner = rect.shrink(3.0);
                    let fill_rect = Rect::from_min_max(inner.min, egui::pos2((inner.left() + inner.width() * frac).max(inner.left() + 4.0).min(inner.right()), inner.bottom()));
                    p.rect_filled(fill_rect, CornerRadius::same(self.rounding.saturating_sub(2)), fill);
                }
                self.paint_sunken_edge(p, rect);
            }
            return resp;
        }
        // `fill` そのもので塗り、字は棒の上に置く（字を棒に重ねると藍の上の本文の字が読めない）
        ui.add(egui::Label::new(RichText::new(text).small().color(self.text_main)).wrap());
        let resp = ui
            .scope(|ui| {
                ui.visuals_mut().extreme_bg_color = self.progress_track_color();
                ui.add(egui::ProgressBar::new(frac).fill(fill).desired_height(CONTEXT_BAR_H))
            })
            .inner;
        resp.widget_info(|| WidgetInfo::labeled(egui::Role::ProgressIndicator, true, text));
        if ui.is_rect_visible(resp.rect) {
            let rad = CornerRadius::same((resp.rect.height() / 2.0).round() as u8);
            ui.painter().rect_stroke(resp.rect, rad, Stroke::new(1.0, self.border_sub), egui::StrokeKind::Inside);
        }
        resp
    }

    /// 左にアイコンを描いた、字つきのボタン（アイコンと字は中央にまとめる）。押せる高さは `hit()`。
    /// 読み上げの名前は `text` だけ（アイコンは画像なので読まない）。`full_width` なら一覧の幅いっぱい。
    pub fn icon_text_btn(&self, ui: &mut egui::Ui, enabled: bool, icon: Icon, text: &str, role: BtnRole, full_width: bool) -> egui::Response {
        self.icon_text_btn_pad(ui, enabled, icon, text, role, full_width, 12.0)
    }

    /// `icon_text_btn` の、左右の余白 `pad` を選べる版（狭い所に字を出したい時）。
    #[allow(clippy::too_many_arguments)]
    pub fn icon_text_btn_pad(&self, ui: &mut egui::Ui, enabled: bool, icon: Icon, text: &str, role: BtnRole, full_width: bool, pad: f32) -> egui::Response {
        let enabled = enabled && ui.is_enabled();
        let (fill, fg, stroke_col) = self.role_colors(role);
        let fg = if enabled { fg } else { self.text_faint };
        let font = egui::TextStyle::Button.resolve(ui.style());
        let galley = ui.painter().layout_no_wrap(text.to_owned(), font, fg);
        let (icon_w, gap) = (galley.size().y * 0.9, 6.0);
        let group_w = icon_w + gap + galley.size().x;
        let width = if full_width { ui.available_width().max(group_w + pad * 2.0) } else { group_w + pad * 2.0 };
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, self.hit()), if enabled { Sense::click() } else { Sense::hover() });
        resp.widget_info(|| WidgetInfo::labeled(egui::Role::Button, enabled, text));
        let resp = if enabled { resp.on_hover_cursor(CursorIcon::PointingHand) } else { resp };
        if ui.is_rect_visible(rect) {
            let pressed = enabled && resp.is_pointer_button_down_on();
            let (fill, stroke_col) = if self.double_edge() {
                (fill, stroke_col)
            } else if !enabled {
                (self.bg_panel, self.border_sub)
            } else if pressed {
                (self.accent_soft, self.accent)
            } else if resp.hovered() {
                (fill, self.border_strong)
            } else {
                (fill, stroke_col)
            };
            let p = ui.painter();
            // 見える高さは、押せる広さより上下を内へ
            let rect = rect.shrink2(egui::vec2(0.0, BTN_INSET * 2.0));
            let rect = if enabled { self.lifted_body(p, rect, CornerRadius::same(self.rounding), pressed) } else { rect };
            p.rect_filled(rect, CornerRadius::same(self.rounding), fill);
            if !self.double_edge() {
                p.rect_stroke(rect, CornerRadius::same(self.rounding), Stroke::new(1.0, stroke_col), egui::StrokeKind::Inside);
            }
            if enabled && self.bevel {
                self.paint_bevel(p, rect, !pressed);
            }
            // 98: 押すと字と画像が物理 1px 右下へずれる
            let shift = if self.double_edge() && pressed { 1.0 / ui.ctx().pixels_per_point() } else { 0.0 };
            let x0 = rect.center().x - group_w / 2.0 + shift;
            self.paint_icon(p, icon, egui::pos2(x0 + icon_w / 2.0, rect.center().y + shift), icon_w, fg);
            p.galley(egui::pos2(x0 + icon_w + gap, rect.center().y - galley.size().y / 2.0 + shift), galley, fg);
            if resp.has_focus() {
                p.rect_stroke(rect, CornerRadius::same(self.rounding), Stroke::new(2.0, self.accent), egui::StrokeKind::Inside);
            }
        }
        resp
    }

    /// ステータスバーの押せる項目（地なし・乗せると `bg_elev`）。高さは `bar_h`（バーの高さいっぱい）。
    pub fn chip_btn(&self, ui: &mut egui::Ui, bar_h: f32, text: &str, color: Color32) -> egui::Response {
        let font = egui::TextStyle::Small.resolve(ui.style());
        let job = egui::text::LayoutJob::single_section(text.to_owned(), egui::TextFormat::simple(font, color));
        self.chip_btn_job(ui, bar_h, job, text)
    }

    /// ステータスバーの押せるアイコン（設定の歯車）。幅は `width`・高さは `bar_h`。地の付き方は `chip_btn_job` と同じ。読み上げの名前は `label`。
    pub fn chip_icon(&self, ui: &mut egui::Ui, bar_h: f32, width: f32, icon: Icon, label: &str) -> egui::Response {
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, bar_h), Sense::click());
        resp.widget_info(|| WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
        let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
        if ui.is_rect_visible(rect) {
            if self.double_edge() {
                let field = rect.shrink2(egui::vec2(0.0, STATUS_FIELD_INSET));
                if resp.is_pointer_button_down_on() {
                    self.paint_bevel(ui.painter(), field, false);
                } else if resp.hovered() {
                    self.paint_bevel(ui.painter(), field, true);
                } else {
                    self.paint_field(ui.painter(), field);
                }
            } else if resp.is_pointer_button_down_on() {
                ui.painter().rect_filled(rect, CornerRadius::same(self.rounding), self.accent_soft);
            } else if resp.hovered() {
                ui.painter().rect_filled(rect, CornerRadius::same(self.rounding), self.bg_elev);
            }
            let color = if resp.hovered() || resp.is_pointer_button_down_on() { self.text_main } else { self.text_muted };
            self.paint_icon(ui.painter(), icon, rect.center(), (bar_h - 11.0).clamp(12.0, 18.0), color);
            if resp.has_focus() {
                ui.painter().rect_stroke(rect, CornerRadius::same(self.rounding), Stroke::new(2.0, self.accent), egui::StrokeKind::Inside);
            }
        }
        resp
    }

    /// 押せない状態欄の項目（「要対応 0」）: 灰色の字・手の形にしない・押しても何も起きない。読み上げは無効のボタン。
    /// 読み上げの名前は `label`（狭い帯では見える字が短くても全部の字）。
    pub fn chip_label_off(&self, ui: &mut egui::Ui, bar_h: f32, text: &str, label: &str) -> egui::Response {
        let font = egui::TextStyle::Small.resolve(ui.style());
        let galley = ui.painter().layout_no_wrap(text.to_owned(), font, self.text_faint);
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(galley.size().x + self.chip_pad(ui), bar_h), Sense::hover());
        resp.widget_info(|| WidgetInfo::labeled(egui::Role::Button, false, label));
        if ui.is_rect_visible(rect) {
            let pos = Align2::CENTER_CENTER.align_size_within_rect(galley.size(), rect).min;
            ui.painter().galley(pos, galley, self.text_faint);
        }
        resp
    }

    /// ステータスバーの項目の左右の余白の合計（点・狭い帯では呼ぶ側が `ui` の `button_padding.x` を詰める）。
    pub fn chip_pad(&self, ui: &egui::Ui) -> f32 {
        if ui.spacing().button_padding.x < 4.0 { 8.0 } else { 16.0 }
    }

    /// `chip_btn` の、字ごとに色を変えられる版（つながりの点だけ色を付ける等）。読み上げの名前は `label`。
    pub fn chip_btn_job(&self, ui: &mut egui::Ui, bar_h: f32, job: egui::text::LayoutJob, label: &str) -> egui::Response {
        let galley = ui.painter().layout_job(job);
        let color = Color32::PLACEHOLDER;
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(galley.size().x + self.chip_pad(ui), bar_h), Sense::click());
        resp.widget_info(|| WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
        let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
        if ui.is_rect_visible(rect) {
            if self.double_edge() {
                // 98: 区切りの枠（1px の凹み）の中の字。乗せると浮き・押すと凹む
                let field = rect.shrink2(egui::vec2(0.0, STATUS_FIELD_INSET));
                if resp.is_pointer_button_down_on() {
                    self.paint_bevel(ui.painter(), field, false);
                } else if resp.hovered() {
                    self.paint_bevel(ui.painter(), field, true);
                } else {
                    self.paint_field(ui.painter(), field);
                }
            } else if resp.is_pointer_button_down_on() {
                ui.painter().rect_filled(rect, CornerRadius::same(self.rounding), self.accent_soft);
            } else if resp.hovered() {
                ui.painter().rect_filled(rect, CornerRadius::same(self.rounding), self.bg_elev);
            }
            let pos = Align2::CENTER_CENTER.align_size_within_rect(galley.size(), rect).min;
            ui.painter().galley(pos, galley, color);
            if resp.has_focus() {
                ui.painter().rect_stroke(rect, CornerRadius::same(self.rounding), Stroke::new(2.0, self.accent), egui::StrokeKind::Inside);
            }
        }
        resp
    }

    /// 使用量のチップの基の色（段ごと）: 80% 未満は主の色・80〜94% は「待ち」の色・95% 以上は「失敗」の色。
    pub fn usage_level_color(&self, level: UsageLevel) -> Color32 {
        match level {
            UsageLevel::Normal => self.accent,
            UsageLevel::Warn => self.st_wait,
            UsageLevel::Full => self.st_fail,
        }
    }

    /// コンテキストの色（丸・右のサイドバーの「詳細」のバー・下のステータスバーで同じ＝決めはここだけ）: ふつうは藍・80% から黄・90% から赤。
    /// 上限が推定の時の灰色は呼ぶ側（段を付けない）。ほかの使用量のバーは `usage_level_color`。
    pub fn context_color(&self, level: UsageLevel) -> Color32 {
        match level {
            UsageLevel::Normal if self.dark => self.context_blue_dark(),
            UsageLevel::Normal => CONTEXT_BLUE_LIGHT,
            _ => self.usage_level_color(level),
        }
    }

    /// 暗い地の藍: `CONTEXT_BLUE_DARK` の明るさを、描く地（丸のボタンの地と「詳細」を開いている時の地・カード・棒の溝・ステータスバー）の
    /// どれにも 3:1 以上になるまで上げる（足りていればそのまま）。
    fn context_blue_dark(&self) -> Color32 {
        let grounds = [self.bg_base, self.bg_panel, self.bg_card, self.bg_elev, self.bg_input, self.bg_panel.blend(self.accent_soft), self.progress_track_color()];
        (0..=500)
            .map(|step| lighten(CONTEXT_BLUE_DARK, step as f32 / 1000.0))
            .find(|c| grounds.iter().all(|g| contrast(*c, *g) >= 3.0))
            .unwrap_or(Color32::WHITE)
    }

    /// 使用量のバーの塗りの濃さ（0〜1）。明るい画面は薄め（和紙は地の風合いを残して更に薄い）・暗い画面は沈まないよう濃いめ・98 のブロックは 26〜30%。
    pub fn usage_fill_alpha(&self, level: UsageLevel) -> f32 {
        match (level, self.dark) {
            (UsageLevel::Normal, false) if self.double_edge() => 0.26,
            (UsageLevel::Normal, true) if self.double_edge() => 0.30,
            (UsageLevel::Normal, false) => if self.washi { 0.17 } else { 0.19 },
            (UsageLevel::Normal, true) => 0.30,
            (UsageLevel::Warn, false) => 0.22,
            (UsageLevel::Warn, true) => 0.31,
            (UsageLevel::Full, false) => 0.24,
            (UsageLevel::Full, true) => 0.35,
        }
    }

    /// 使用量のチップの幅（字の幅＋左右の余白・最小幅つき）。
    pub fn usage_chip_w(&self, text_w: f32) -> f32 {
        self.usage_chip_w_fit(text_w, false)
    }

    /// `usage_chip_w` の詰めた形（`tight`＝下のバーが足りない時: 左右の余白と最小の幅を小さくする）。
    pub fn usage_chip_w_fit(&self, text_w: f32, tight: bool) -> f32 {
        if tight { text_w + 2.0 * self.sp(USAGE_PAD_X_TIGHT) } else { (text_w + 2.0 * self.sp(USAGE_PAD_X)).max(self.sp(USAGE_MIN_W)) }
    }

    /// 使用量のチップ（枠 1 つ分）: 字の裏いっぱいに、使った割合ぶん左から薄く塗る（0% 以外は最小 3 点）。字の色は `job` が持つ。
    /// 98 は凹みの溝に細かいブロック・レトロウィンドウは凹みの溝に単色・ほかは角丸の枠。95% 以上は枠線を「失敗」の色にする。乗せると少し濃くなる。読み上げは「`label`」。
    #[allow(clippy::too_many_arguments)]
    pub fn usage_chip(&self, ui: &mut egui::Ui, bar_h: f32, job: egui::text::LayoutJob, percent: f32, label: &str, hover: &str, tight: bool) -> egui::Response {
        let level = usage_level_at(percent, USAGE_FULL_AT);
        self.chip_body(ui, bar_h, job, percent, level, self.usage_level_color(level), label, hover, tight)
    }

    /// コンテキストのチップ: 色は `context_color`。上限が推定（`gray`）の時は黄・赤にしない灰色の塗り。
    #[allow(clippy::too_many_arguments)]
    pub fn context_chip(&self, ui: &mut egui::Ui, bar_h: f32, job: egui::text::LayoutJob, percent: f32, gray: bool, label: &str, hover: &str) -> egui::Response {
        let level = if gray { UsageLevel::Normal } else { usage_level_at(percent, CONTEXT_FULL_AT) };
        let base = if gray { self.text_muted } else { self.context_color(level) };
        self.chip_body(ui, bar_h, job, percent, level, base, label, hover, false)
    }

    /// 使用量とコンテキストのチップの描き方（段 `level` と基の色 `base`）。
    #[allow(clippy::too_many_arguments)]
    fn chip_body(&self, ui: &mut egui::Ui, bar_h: f32, job: egui::text::LayoutJob, percent: f32, level: UsageLevel, base: Color32, label: &str, hover: &str, tight: bool) -> egui::Response {
        let galley = ui.painter().layout_job(job);
        let w = self.usage_chip_w_fit(galley.size().x, tight);
        let h = (galley.size().y + 2.0 * self.sp(USAGE_PAD_Y)).min(bar_h - 2.0 * STATUS_FIELD_INSET);
        let (cell, resp) = ui.allocate_exact_size(egui::vec2(w, bar_h), Sense::hover());
        resp.widget_info(|| WidgetInfo::labeled(egui::Role::ProgressIndicator, true, label));
        if !ui.is_rect_visible(cell) {
            return resp;
        }
        let ppp = ui.ctx().pixels_per_point();
        let px = 1.0 / ppp;
        let rect = snap_rect(Rect::from_center_size(cell.center(), egui::vec2(w, h)), ppp);
        let alpha = (self.usage_fill_alpha(level) + if resp.hovered() { USAGE_HOVER_UP } else { 0.0 }).min(0.45);
        let fill = base.gamma_multiply(alpha);
        let line = base.gamma_multiply(0.5);
        let p = ui.painter();
        if self.double_edge() {
            // 98: 凹みの溝の中に、細かいブロック（幅 6・間 1）を割合ぶん
            p.rect_filled(rect, CornerRadius::ZERO, self.bg_input);
            self.paint_bevel(p, rect, false);
            let inner = rect.shrink(3.0);
            let (block, gap) = (snap(6.0, ppp), px.max(snap(1.0, ppp)));
            let frac = (percent / 100.0).clamp(0.0, 1.0);
            let n = ((inner.width() * frac + gap) / (block + gap)).floor().max(if frac > 0.0 { 1.0 } else { 0.0 });
            for i in 0..n as usize {
                let x = snap(inner.left() + i as f32 * (block + gap), ppp);
                p.rect_filled(Rect::from_min_max(egui::pos2(x, snap(inner.top(), ppp)), egui::pos2((x + block).min(inner.right()), snap(inner.bottom(), ppp))), CornerRadius::ZERO, fill);
            }
            if level == UsageLevel::Full {
                p.rect_stroke(inner, CornerRadius::ZERO, Stroke::new(px, self.st_fail), egui::StrokeKind::Inside);
            }
        } else {
            let r = if self.windowed() { self.rounding } else { self.rounding.min(8) };
            p.rect_filled(rect, CornerRadius::same(r), self.bg_input);
            // レトロウィンドウ: 凹みの縁（外の線 1＋立体 2）の内側に塗る（縁に隠れて最小幅が見えなくならない）・ほかは枠いっぱい
            let (area, rf) = if self.windowed() { (rect.shrink(3.0), 0) } else { (rect, r) };
            let full_w = usage_fill_px(percent, area.width());
            if full_w > 0.0 {
                let right = snap(area.left() + full_w, ppp).min(area.right());
                let whole = right >= area.right();
                let radius = CornerRadius { nw: rf, sw: rf, ne: if whole { rf } else { 0 }, se: if whole { rf } else { 0 } };
                p.rect_filled(Rect::from_min_max(area.min, egui::pos2(right, area.bottom())), radius, fill);
                if !whole && right - area.left() > 2.0 * px {
                    p.rect_filled(Rect::from_min_max(egui::pos2(right - px, area.top() + px), egui::pos2(right, area.bottom() - px)), CornerRadius::ZERO, line);
                }
            }
            if self.windowed() {
                self.paint_sunken_edge(p, rect);
            } else {
                p.rect_stroke(rect, CornerRadius::same(r), Stroke::new(px, self.border_sub), egui::StrokeKind::Inside);
            }
            if level == UsageLevel::Full {
                p.rect_stroke(rect, CornerRadius::same(r), Stroke::new(px, self.st_fail), egui::StrokeKind::Inside);
            }
        }
        let pos = Align2::CENTER_CENTER.align_size_within_rect(galley.size(), rect).min;
        ui.painter().galley(pos, galley, Color32::PLACEHOLDER);
        resp.on_hover_text(hover)
    }

    /// 状態の色。
    pub fn status_color(&self, s: SessionState) -> Color32 {
        match s {
            SessionState::Waiting => self.st_wait,
            SessionState::Attention => self.st_attn,
            SessionState::Working => self.st_work,
            SessionState::Failed => self.st_fail,
            SessionState::Done | SessionState::Stopped => self.st_done,
        }
    }

    /// 状態を表す印の絵文字（一覧や会話の頭は `ui/mark.rs` の部品を使う。字だけのメニュー等向け）。
    pub fn status_symbol(s: SessionState) -> &'static str {
        super::mark::StatusMark::of(s, true).emoji()
    }

    /// 長文折りたたみ等の控えめなリンク風ボタン。
    pub fn subtle_btn(&self, ui: &mut egui::Ui, text: impl Into<String>) -> egui::Response {
        ui.add(
            Button::new(RichText::new(text.into()).small().color(self.accent_text))
                .fill(Color32::TRANSPARENT)
                .stroke(Stroke::new(self.line_w(ui.ctx().pixels_per_point()), self.border_sub))
                .min_size(egui::vec2(0.0, self.hit()))
                .corner_radius(CornerRadius::same(self.rounding)),
        )
    }

    /// 未読の印（`unread_chip`）の字（99 を超えたら「99+」）。
    fn unread_chip_text(n: usize) -> String {
        if n > 99 { "99+".to_owned() } else { n.to_string() }
    }

    /// 未読の印（`unread_chip`）の幅（点）。描く前に幅を見積もる（`list::row`）。
    pub fn unread_chip_width(&self, ui: &egui::Ui, count: Option<usize>) -> f32 {
        match count {
            Some(n) => {
                let font = egui::TextStyle::Small.resolve(ui.style());
                let galley = ui.painter().layout_no_wrap(Self::unread_chip_text(n), font, Color32::PLACEHOLDER);
                (galley.size().x + 12.0).max(22.0)
            }
            None => 12.0,
        }
    }

    /// 未読の印（一覧のカードの右）。数が分かれば朱の丸薬に数（99 を超えたら「99+」）・分からなければ小さな丸だけ。押せない物。
    /// 読み上げ・試験の名前は `label`（「未読 3 件」「未読あり」）。
    pub fn unread_chip(&self, ui: &mut egui::Ui, count: Option<usize>, label: &str) -> egui::Response {
        let font = egui::TextStyle::Small.resolve(ui.style());
        match count {
            Some(n) => {
                let galley = ui.painter().layout_no_wrap(Self::unread_chip_text(n), font, self.accent_fg);
                let size = egui::vec2((galley.size().x + 12.0).max(22.0), galley.size().y + 4.0);
                let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
                resp.widget_info(|| WidgetInfo::labeled(egui::Role::Label, true, label));
                ui.painter().rect_filled(rect, if self.double_edge() { CornerRadius::ZERO } else if self.windowed() { CornerRadius::same(self.rounding) } else { CornerRadius::same(u8::MAX) }, self.accent);
                ui.painter().galley(Align2::CENTER_CENTER.align_size_within_rect(galley.size(), rect).min, galley, self.accent_fg);
                resp
            }
            None => {
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), Sense::hover());
                resp.widget_info(|| WidgetInfo::labeled(egui::Role::Label, true, label));
                ui.painter().circle_filled(rect.center(), 5.0, self.accent);
                resp
            }
        }
    }

    /// 「ここから未読」の区切り線（左右に朱の線・まん中に小さな字）。幅いっぱいの1行。
    pub fn unread_divider(&self, ui: &mut egui::Ui, text: &str) {
        let font = egui::TextStyle::Small.resolve(ui.style());
        let galley = ui.painter().layout_no_wrap(text.to_owned(), font, self.accent_text);
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), galley.size().y + 10.0), Sense::hover());
        resp.widget_info(|| WidgetInfo::labeled(egui::Role::Label, true, text));
        let stroke = Stroke::new(1.0, self.accent);
        let (y, gap) = (rect.center().y, 10.0);
        let x0 = rect.center().x - galley.size().x / 2.0;
        let x1 = x0 + galley.size().x;
        if x0 - gap > rect.left() {
            ui.painter().line_segment([egui::pos2(rect.left(), y), egui::pos2(x0 - gap, y)], stroke);
            ui.painter().line_segment([egui::pos2(x1 + gap, y), egui::pos2(rect.right(), y)], stroke);
        }
        ui.painter().galley(egui::pos2(x0, rect.center().y - galley.size().y / 2.0), galley, self.accent_text);
    }

    /// カード左端の色帯を描く。
    pub fn paint_left_bar(&self, painter: &Painter, rect: Rect, color: Color32, width: f32) {
        let bar = Rect::from_min_max(rect.min, egui::pos2(rect.min.x + width, rect.max.y));
        painter.rect_filled(bar, CornerRadius::ZERO, color);
    }

    /// レトロウィンドウの横並び選択肢（選んだカードは薄い青地に凹み＋濃紺の縁・未選択は浮き）。押した番を返す。
    pub fn retro_segmented(&self, ui: &mut egui::Ui, labels: &[&str], selected: usize) -> Option<usize> {
        let gap = self.sp(4.0);
        let mut font = egui::TextStyle::Body.resolve(ui.style());
        font.size -= 1.0;
        // 字を大きくして 1 段に入らない（語の途中で折れる）時は 2 段に並べる（設定の `segmented` と同じ）
        let total = labels.len().max(1);
        let widest = labels.iter().map(|l| ui.painter().layout_no_wrap((*l).to_owned(), font.clone(), Color32::PLACEHOLDER).size().x).fold(0.0, f32::max);
        let cols_for = |c: usize| ((ui.available_width() - gap * (c as f32 - 1.0)) / c as f32).max(32.0);
        let cols = if widest + 16.0 <= cols_for(total) || total < 3 { total } else { total.div_ceil(2) };
        let seg_w = cols_for(cols);
        let galleys: Vec<_> = labels.iter().map(|l| ui.painter().layout((*l).to_owned(), font.clone(), self.text_main, seg_w - 8.0)).collect();
        let h = galleys.iter().map(|g| g.size().y + 14.0).fold(self.hit(), f32::max);
        let r = CornerRadius::same(self.rounding);
        let mut picked = None;
        ui.spacing_mut().item_spacing.y = gap;
        let rows: Vec<Vec<(usize, std::sync::Arc<egui::Galley>)>> = galleys.into_iter().enumerate().collect::<Vec<_>>().chunks(cols).map(<[_]>::to_vec).collect();
        for row in rows {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (i, g) in row {
                    let (rect, resp) = ui.allocate_exact_size(egui::vec2(seg_w, h), Sense::click());
                    let is_sel = i == selected;
                    resp.widget_info(|| WidgetInfo::selected(egui::Role::RadioButton, true, is_sel, labels[i]));
                    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                    let p = ui.painter();
                    let pressed = resp.is_pointer_button_down_on();
                    let fill = if is_sel || pressed { self.accent_soft } else { self.bg_elev };
                    let edge = if is_sel { self.accent } else if resp.hovered() { self.border_strong } else { self.border_sub };
                    p.rect_filled(rect, r, fill);
                    self.paint_bevel(p, rect, !(is_sel || pressed));
                    p.rect_stroke(rect, r, Stroke::new(if is_sel { 1.5 } else { 1.0 }, edge), egui::StrokeKind::Inside);
                    if resp.has_focus() {
                        p.rect_stroke(rect, r, Stroke::new(2.0, self.accent), egui::StrokeKind::Inside);
                    }
                    let pos = Align2::CENTER_CENTER.align_size_within_rect(g.size(), rect).min;
                    p.galley(pos, g.clone(), Color32::PLACEHOLDER);
                    if is_sel {
                        p.galley(pos + egui::vec2(0.6, 0.0), g, Color32::PLACEHOLDER);
                    }
                    if resp.clicked() && !is_sel {
                        picked = Some(i);
                    }
                }
            });
        }
        picked
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    #[test]
    fn text_sizes_follow_the_body_by_ratio_in_four_steps() {
        use super::TextSizes;
        // 字の段は4つ: 見出し（本文×1.25）・本文・補足（本文×14/16）・等幅（補足と同じ）
        assert_eq!(TextSizes::from_body(16), TextSizes::DEFAULT);
        assert_eq!((TextSizes::DEFAULT.heading, TextSizes::DEFAULT.body, TextSizes::DEFAULT.small), (20.0, 16.0, 14.0));
        let t = TextSizes::from_body(20);
        assert_eq!((t.small, t.body, t.heading), (18.0, 20.0, 25.0)); // 17.5→18
        let t = TextSizes::from_body(14);
        assert_eq!((t.small, t.body, t.heading), (12.0, 14.0, 18.0)); // 12.25→12・17.5→18
        let t = TextSizes::from_body(24);
        assert_eq!((t.small, t.body, t.heading), (21.0, 24.0, 30.0));
        // 段を上げれば、3つとも減らない
        let all: Vec<TextSizes> = (14..=24).map(TextSizes::from_body).collect();
        assert!(all.windows(2).all(|w| w[0].small <= w[1].small && w[0].body < w[1].body && w[0].heading <= w[1].heading));
    }

    use super::*;
    use crate::ui::skin_data::{SkinCatalog, SkinId};

    /// 二重の縁の試験用スキン（4色を見分けられる別々の色にする）。
    fn double_skin() -> Skin {
        let mut s = SkinCatalog::builtin().get(&SkinId::ClassicWarm, false);
        s.bevel_double = true;
        s.bevel_outer_hi = Color32::from_rgb(1, 0, 0);
        s.bevel_inner_hi = Color32::from_rgb(2, 0, 0);
        s.bevel_outer_lo = Color32::from_rgb(3, 0, 0);
        s.bevel_inner_lo = Color32::from_rgb(4, 0, 0);
        s
    }

    fn on_whole_pixels(v: f32, ppp: f32) -> bool {
        let p = v * ppp;
        (p - p.round()).abs() < 1e-3
    }

    #[test]
    fn double_bevel_is_eight_pieces_in_98_css_order_and_sunken_swaps() {
        let s = double_skin();
        let rect = Rect::from_min_max(egui::pos2(10.0, 20.0), egui::pos2(110.0, 60.0));
        let raised = s.bevel_pieces(rect, true, 1.0);
        assert_eq!(raised.len(), 8, "外の線4本＋内の線4本");
        let cols: Vec<u8> = raised.iter().map(|(_, c)| c.r()).collect();
        // 外 左上(上・左)=1・外 右下(下・右)=3・内 左上=2・内 右下=4（右下が後＝角は右下の色が上に乗る）
        assert_eq!(cols, [1, 1, 3, 3, 2, 2, 4, 4]);
        // 外の1本目は上の辺（幅いっぱい・太さ 1px）・4本目は右の辺
        assert_eq!(raised[0].0, Rect::from_min_max(egui::pos2(10.0, 20.0), egui::pos2(110.0, 21.0)));
        assert_eq!(raised[3].0, Rect::from_min_max(egui::pos2(109.0, 20.0), egui::pos2(110.0, 60.0)));
        // 内は1px 内側
        assert_eq!(raised[4].0, Rect::from_min_max(egui::pos2(11.0, 21.0), egui::pos2(109.0, 22.0)));
        // 凹みは左上と右下の色が入れ替わる（外 左上=3・右下=1／内 左上=4・右下=2）
        let sunken: Vec<u8> = s.bevel_pieces(rect, false, 1.0).iter().map(|(_, c)| c.r()).collect();
        assert_eq!(sunken, [3, 3, 1, 1, 4, 4, 2, 2]);
    }

    #[test]
    fn double_bevel_lines_land_on_whole_physical_pixels_at_125_and_150_percent() {
        let s = double_skin();
        // 点の座標が半端な箱（レイアウトでよく出る）
        let rect = Rect::from_min_max(egui::pos2(10.3, 20.7), egui::pos2(110.9, 61.2));
        for ppp in [1.0_f32, 1.25, 1.5, 2.0] {
            let px = 1.0 / ppp;
            for raised in [true, false] {
                let pieces = s.bevel_pieces(rect, raised, ppp);
                assert_eq!(pieces.len(), 8);
                for (r, _) in &pieces {
                    for v in [r.min.x, r.min.y, r.max.x, r.max.y] {
                        assert!(on_whole_pixels(v, ppp), "ppp={ppp}: {v} が整数ピクセルでない（{r:?}）");
                    }
                    // 線の太さはちょうど物理 1px（長い方の向きは辺の長さ）
                    let thin = r.width().min(r.height());
                    assert!((thin - px).abs() < 1e-4, "ppp={ppp}: 太さ {thin} が 1px（{px}）でない");
                }
            }
        }
    }

    #[test]
    fn title_gradient_is_four_vertices_left_to_right_and_flat_when_the_ends_match() {
        let mut s = SkinCatalog::builtin().get(&SkinId::ClassicWarm, true);
        assert!(!s.title_is_gradient(), "同梱は単色（今と同じ）");
        s.bg_title = Color32::from_rgb(0, 0, 0x80);
        s.bg_title_end = Color32::from_rgb(0x10, 0x84, 0xD0);
        assert!(s.title_is_gradient());
        let rect = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(200.0, 20.0));
        let m = s.title_gradient_mesh(rect);
        assert_eq!(m.vertices.len(), 4);
        assert_eq!(m.indices.len(), 6, "三角形2つ");
        for v in &m.vertices {
            let left = v.pos.x == rect.min.x;
            assert_eq!(v.color, if left { s.bg_title } else { s.bg_title_end }, "{:?}", v.pos);
            assert!(v.pos.y == rect.min.y || v.pos.y == rect.max.y);
            assert!(v.pos.x == rect.min.x || v.pos.x == rect.max.x);
        }
        assert_eq!(m.vertices.iter().filter(|v| v.pos.x == rect.min.x).count(), 2);
    }

    #[test]
    fn agent_title_colors_keep_white_text_contrast_and_distinct_hues() {
        fn lum(c: Color32) -> f32 {
            let f = |u: u8| {
                let s = u as f32 / 255.0;
                if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
        }
        fn contrast(a: Color32, b: Color32) -> f32 {
            let (la, lb) = (lum(a), lum(b));
            (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
        }
        for dark in [false, true] {
            let s = SkinCatalog::builtin().get(&SkinId::RetroWindow, dark);
            let ais = [
                crate::model::AiKind::Claude,
                crate::model::AiKind::Antigravity,
                crate::model::AiKind::Codex,
                crate::model::AiKind::Local,
            ];
            let mut seen = Vec::new();
            for ai in &ais {
                let (left, right) = s.ai_title_colors(ai);
                assert!(contrast(s.title_fg, left) >= 4.5, "dark={dark} {ai:?} left");
                assert!(contrast(s.title_fg, right) >= 4.5, "dark={dark} {ai:?} right");
                seen.push((left, right));
            }
            for i in 0..seen.len() {
                for j in (i + 1)..seen.len() {
                    assert_ne!(seen[i], seen[j], "dark={dark}: AI title bars must differ ({i} vs {j})");
                }
            }
            assert_eq!(s.ai_title_colors(&crate::model::AiKind::Other("other".into())), (s.bg_title, s.bg_title_end));
        }
    }

    /// AI の色・名前は、サーバーの表（`cli kinds`・ccli・xcli・gcli も）を覚えても覚えなくても、Claude・Codex・Antigravity・ローカル・
    /// 知らない AI は今までと同じ（サーバーの表の色は今の直書きと値が違う＝表の色で描くと見た目が変わるため、表があっても直書きのまま）。表の種類（`Other`）だけ表の色。
    #[test]
    fn ai_look_is_the_same_with_or_without_the_receivers_table() {
        use crate::model::{learn_ais, AiKind, OtherAi};
        let unlearned = AiKind::Other("段①の試験の知らない AI".into());
        let builtin = [AiKind::Claude, AiKind::Codex, AiKind::Antigravity, AiKind::Local, unlearned.clone()];
        let ids = [SkinId::RetroWindow, SkinId::ClassicWarm, SkinId::ClassicRetro];
        let look = |s: &Skin| builtin.iter().map(|a| (s.ai_color(a), s.ai_title_colors(a))).collect::<Vec<_>>();
        let legacy = |s: &Skin| builtin.iter().map(|a| (s.legacy_color(a), s.legacy_title_colors(a))).collect::<Vec<_>>();
        let before: Vec<Vec<_>> = ids.iter().flat_map(|id| [false, true].map(|d| look(&SkinCatalog::builtin().get(id, d)))).collect();
        // サーバー（pc_remote.py の cli_kinds_line）が言う ccli・xcli・gcli の行（名前・担当・色）をそのまま覚える
        let row = |kind: &str, name: &str, src: &str, light: u32, dark: u32| OtherAi {
            kind: kind.into(),
            name: name.into(),
            src: src.into(),
            light: [(light >> 16) as u8, (light >> 8) as u8, light as u8],
            dark: [(dark >> 16) as u8, (dark >> 8) as u8, dark as u8],
        };
        learn_ais(&[
            row("ccli", "Claude", "claude", 0xB5532A, 0xF6A284),
            row("xcli", "Codex", "codex", 0x1E6B47, 0x7FD3A8),
            row("gcli", "Antigravity", "gemini", 0x2B57B8, 0x9DB8F5),
        ]);
        for (a, kind) in [(AiKind::Claude, "ccli"), (AiKind::Codex, "xcli"), (AiKind::Antigravity, "gcli")] {
            let e = crate::model::ai_entry(&a).expect("ccli・xcli・gcli も覚える");
            assert_eq!(e.kind, kind);
            assert_eq!(e.name, a.label(), "表の名前は今の名前と同じ");
        }
        assert!(crate::model::ai_entry(&AiKind::Local).is_none());
        let after: Vec<Vec<_>> = ids.iter().flat_map(|id| [false, true].map(|d| look(&SkinCatalog::builtin().get(id, d)))).collect();
        assert_eq!(before, after, "表を覚えても見た目は同じ");
        for id in &ids {
            for d in [false, true] {
                let s = SkinCatalog::builtin().get(id, d);
                assert_eq!(look(&s), legacy(&s), "表が無い時の直書きと同じ（{id:?} dark={d}）");
            }
        }
        // 表の種類（Other）は表の色・まだ覚えていない種類は今まで通り（薄い字・タイトルバーの色）
        learn_ais(&[row("tacttestcli", "段①の試験の表の AI", "tacttestcli", 0x112233, 0x445566)]);
        let t = AiKind::Other("段①の試験の表の AI".into());
        for d in [false, true] {
            let s = SkinCatalog::builtin().get(&SkinId::RetroWindow, d);
            assert_eq!(s.ai_color(&t), if d { Color32::from_rgb(0x44, 0x55, 0x66) } else { Color32::from_rgb(0x11, 0x22, 0x33) });
            assert_eq!(s.ai_title_colors(&t), (Color32::from_rgb(0x11, 0x22, 0x33), Color32::from_rgb(0x11, 0x22, 0x33)));
            assert_eq!(s.ai_color(&unlearned), s.text_muted);
            assert_eq!(s.ai_title_colors(&unlearned), (s.bg_title, s.bg_title_end));
        }
    }

    #[test]
    fn default_button_outline_is_one_physical_pixel_outside_the_button() {
        let s = double_skin();
        let rect = Rect::from_min_max(egui::pos2(10.3, 20.7), egui::pos2(110.9, 61.2));
        for ppp in [1.0_f32, 1.25, 1.5] {
            let px = 1.0 / ppp;
            let ps = s.outline_pieces(rect, ppp);
            assert_eq!(ps.len(), 4);
            let (mut lo_x, mut lo_y, mut hi_x, mut hi_y) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
            for r in &ps {
                for v in [r.min.x, r.min.y, r.max.x, r.max.y] {
                    assert!(on_whole_pixels(v, ppp), "ppp={ppp}: {v}");
                }
                assert!((r.width().min(r.height()) - px).abs() < 1e-4, "ppp={ppp}");
                lo_x = lo_x.min(r.min.x);
                lo_y = lo_y.min(r.min.y);
                hi_x = hi_x.max(r.max.x);
                hi_y = hi_y.max(r.max.y);
            }
            // 外枠は、そろえたボタンの箱のちょうど外側を囲む
            let inner = Rect::from_min_max(egui::pos2(lo_x + px, lo_y + px), egui::pos2(hi_x - px, hi_y - px));
            assert!((inner.min.x - rect.min.x).abs() <= px && (inner.max.x - rect.max.x).abs() <= px, "ppp={ppp}");
            assert!((inner.min.y - rect.min.y).abs() <= px && (inner.max.y - rect.max.y).abs() <= px, "ppp={ppp}");
            // 4本は重ならない
            for (i, a) in ps.iter().enumerate() {
                for b in &ps[i + 1..] {
                    assert!(!a.shrink(1e-4).intersects(b.shrink(1e-4)), "{a:?} と {b:?}");
                }
            }
        }
    }

    #[test]
    fn single_bevel_draws_nothing_new_and_pieces_are_empty_for_tiny_boxes() {
        let mut s = double_skin();
        // 小さすぎる箱は何も描かない（二重を描く余地が無い）
        assert!(s.bevel_pieces(Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(3.0, 30.0)), true, 1.0).is_empty());
        s.bevel = false;
        assert!(s.bevel_pieces(Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(30.0, 30.0)), true, 1.0).is_empty());
    }

    fn retro(dark: bool) -> Skin {
        SkinCatalog::builtin().get(&SkinId::ClassicRetro, dark)
    }

    fn hex(v: u32) -> Color32 {
        Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
    }

    #[test]
    fn groove_is_grey_then_white_outside_and_white_then_grey_inside_on_whole_pixels() {
        let s = retro(false);
        let rect = Rect::from_min_max(egui::pos2(10.3, 20.7), egui::pos2(110.9, 61.2));
        for ppp in [1.0_f32, 1.25, 1.5, 2.0] {
            let px = 1.0 / ppp;
            let pieces = s.groove_pieces(rect, ppp);
            assert_eq!(pieces.len(), 8, "ppp={ppp}");
            // 外の輪: 上・左＝灰 #808080・下・右＝白／内の輪: 上・左＝白・下・右＝灰（98 の溝）
            let cols: Vec<Color32> = pieces.iter().map(|(_, c)| *c).collect();
            let (g, w) = (hex(0x808080), hex(0xFFFFFF));
            assert_eq!(cols, [g, g, w, w, w, w, g, g], "ppp={ppp}");
            for (r, _) in &pieces {
                for v in [r.min.x, r.min.y, r.max.x, r.max.y] {
                    assert!(on_whole_pixels(v, ppp), "ppp={ppp}: {v}");
                }
                assert!((r.width().min(r.height()) - px).abs() < 1e-4, "ppp={ppp}: 太さは物理 1px");
            }
        }
        // 98 でないスキンは何も描かない
        assert!(SkinCatalog::builtin().get(&SkinId::ClassicWarm, false).groove_pieces(rect, 1.0).is_empty());
    }

    #[test]
    fn status_field_is_a_one_physical_pixel_sunken_frame_and_the_etched_line_is_grey_over_white() {
        let s = retro(false);
        let rect = Rect::from_min_max(egui::pos2(10.3, 20.7), egui::pos2(110.9, 41.2));
        for ppp in [1.0_f32, 1.25, 1.5] {
            let px = 1.0 / ppp;
            let f = s.field_pieces(rect, ppp);
            assert_eq!(f.len(), 4);
            // 凹み: 左上＝内の暗（#808080）・右下＝内の明（#DFDFDF）
            assert_eq!(f.iter().map(|(_, c)| *c).collect::<Vec<_>>(), [hex(0x808080), hex(0x808080), hex(0xDFDFDF), hex(0xDFDFDF)]);
            for (r, _) in &f {
                assert!(on_whole_pixels(r.min.x, ppp) && on_whole_pixels(r.max.y, ppp) && (r.width().min(r.height()) - px).abs() < 1e-4, "ppp={ppp}");
            }
            let e = s.etched_line_pieces(0.0, 100.0, 7.3, ppp);
            assert_eq!((e[0].1, e[1].1), (hex(0x808080), hex(0xFFFFFF)), "上が灰・下が白");
            assert!(on_whole_pixels(e[0].0.min.y, ppp) && (e[0].0.height() - px).abs() < 1e-4 && (e[1].0.min.y - e[0].0.max.y).abs() < 1e-4, "ppp={ppp}: 2本は隙間なく並ぶ");
        }
    }

    #[test]
    fn win98_frames_draw_no_plain_stroke_and_no_rounding_but_the_warm_skins_keep_theirs() {
        for dark in [true, false] {
            let s = retro(dark);
            for (name, f) in [
                ("card", s.card_frame()),
                ("panel", s.panel_frame()),
                ("group", s.group_frame()),
                ("segment", s.segment_frame()),
                ("sunken", s.sunken_frame()),
                ("chip", s.chip_frame()),
                ("dock_card", s.dock_card_frame()),
                ("queue", s.queue_frame()),
                ("input", s.input_box_frame(false)),
                ("input_focus", s.input_box_frame(true)),
            ] {
                assert_eq!(f.stroke, Stroke::NONE, "98 の {name} は枠線を引かない（縁は paint_edge）");
                assert_eq!(f.corner_radius, CornerRadius::ZERO, "98 の {name} は角 0");
            }
            assert!(s.double_edge() && s.bevel_double);
        }
        let warm = SkinCatalog::builtin().get(&SkinId::ClassicWarm, false);
        assert!(!warm.double_edge());
        assert_ne!(warm.card_frame().stroke, Stroke::NONE, "暖色は今までの枠線");
        assert_ne!(warm.dock_card_frame().stroke, Stroke::NONE);
    }

    #[test]
    fn win98_selected_row_is_navy_with_an_outline_and_a_pressed_or_hovered_row_is_light() {
        let s = retro(false);
        let rect = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(200.0, 52.0));
        let fill_of = |shapes: &[egui::Shape]| match &shapes[0] {
            egui::Shape::Rect(r) => r.fill,
            other => panic!("{other:?}"),
        };
        let sel = s.row_bg_shapes(rect, true, false, false);
        assert_eq!(sel.len(), 2, "地＋細い輪郭（左の朱の帯は無い）");
        assert_eq!(fill_of(&sel), hex(0x000080));
        assert_eq!(fill_of(&s.row_bg_shapes(rect, false, true, false)), s.bg_user, "押している行は薄い地（紺にしない＝字が黒のまま）");
        assert_eq!(fill_of(&s.row_bg_shapes(rect, false, false, true)), s.bg_user);
        assert!(s.row_bg_shapes(rect, false, false, false).is_empty());
        // 暖色は今まで通り（朱の細い帯つきの2つ）
        assert_eq!(SkinCatalog::builtin().get(&SkinId::ClassicWarm, false).row_bg_shapes(rect, true, false, false).len(), 2);
    }

    // 監視の対象は「色・ボタン・枠・角の丸みをスキンを通さず作る書き方」。
    // `ui.small_button`・`selectable_label`・`checkbox`・`link` は止めない: egui の部品で、色は skin.apply_visuals の visuals から来る（スキンの書き換えは要らない）。

    /// 行の `//` 以降（コメント）を除く。`"…//…"` のように文字列の中の `//` では切らない。
    fn code_of(line: &str) -> &str {
        let b = line.as_bytes();
        let (mut i, mut in_str) = (0, false);
        while i < b.len() {
            match b[i] {
                b'\\' if in_str => i += 1,
                b'"' => in_str = !in_str,
                b'/' if !in_str && b.get(i + 1) == Some(&b'/') => return &line[..i],
                _ => {}
            }
            i += 1;
        }
        line
    }

    fn words(code: &str) -> impl Iterator<Item = &str> {
        code.split(|c: char| !c.is_alphanumeric() && c != '_').filter(|w| !w.is_empty())
    }

    /// 1行が「スキンを通さない書き方」なら、その理由を返す。
    fn violation(line: &str) -> Option<&'static str> {
        let code = code_of(line);
        let is_use = code.trim_start().starts_with("use ") || code.trim_start().starts_with("pub use ");
        // 色: Color32 の名前付きの定数・from_* を直に書かない（透明と「文字色をそのまま使う」目印だけ許す）
        let mut rest = code;
        while let Some(i) = rest.find("Color32::") {
            let after = &rest[i + "Color32::".len()..];
            if !(after.starts_with("TRANSPARENT") || after.starts_with("PLACEHOLDER")) {
                return Some("色の直書き（Color32::…）。skin の役割（skin.accent 等）を使う");
            }
            rest = after;
        }
        if code.contains("hex_color!") {
            return Some("色の直書き（hex_color!）");
        }
        // 別名（use … Color32 as C）で Color32:: の監視をすり抜けさせない
        if is_use && words(code).any(|w| w == "as") && words(code).any(|w| w == "Color32" || w == "Button" || w == "Frame" || w == "CornerRadius") {
            return Some("色・ボタン・枠の型に別名を付けている（use … as …）");
        }
        // `PointerButton::…`（マウスのボタンの名前）はボタンの部品ではない
        let code_buttons = code.replace("PointerButton::", "");
        if code_buttons.contains("Button::") || code.contains("egui::Button") || code.contains("ui.button(") || (is_use && words(code).any(|w| w == "Button")) {
            return Some("egui の Button を直に使っている。skin.btn / btn_wrap / toggle_btn / subtle_btn を使う");
        }
        let mut rest = code;
        while let Some(i) = rest.find("CornerRadius::same(") {
            let after = rest[i + "CornerRadius::same(".len()..].trim_start();
            if after.starts_with(|c: char| c.is_ascii_digit() || c.is_ascii_uppercase()) {
                return Some("角の丸みの数字・定数の直書き。skin.rounding / skin.bar_radius() を使う");
            }
            rest = after;
        }
        let mut rest = code;
        while let Some(i) = rest.find(".corner_radius(") {
            let after = rest[i + ".corner_radius(".len()..].trim_start();
            if after.starts_with(|c: char| c.is_ascii_digit()) {
                return Some("角の丸みの数字の直書き（.corner_radius(数)）。skin.rounding を使う");
            }
            rest = after;
        }
        for bad in ["Frame::new()", "Frame::default()", "Frame::group(", "Frame::popup(", "egui::Frame {"] {
            if code.contains(bad) {
                return Some("枠を直に作っている（Frame::new()・default・group・popup・構造体の書き方）。skin の panel_frame / card_frame 等の部品を使う（足りなければ skin.rs に足す）");
            }
        }
        // 余白・行の高さ・スクロールバー（レトロウィンドウの段）: 余白の数字を直に書かず、スキンの役割（`skin.sp`・`skin.margin_*`・`gap_window`・`pad_window`・`row_h_list`）を通す。
        // 0（無し）は許す。字の幅から測る計算（`(avail - w) / 2.0` 等）は数字の直書きではないので対象外
        for call in ["add_space(", "Margin::same(", "Margin::symmetric(", ".shrink("] {
            let mut rest = code;
            while let Some(i) = rest.find(call) {
                let after = rest[i + call.len()..].trim_start();
                if after.starts_with(|c: char| c.is_ascii_digit()) && !after.starts_with("0.0") && !after.starts_with("0)") && !after.starts_with("0,") {
                    return Some("余白の数字の直書き。skin.sp(…)・skin.margin_xy(…)・skin.margin_all(…) か、スキンの役割（gap_window・pad_window・row_h_list）を使う");
                }
                rest = after;
            }
        }
        if code.contains("Margin {") && !code.contains("struct ") {
            return Some("余白の構造体の直書き（Margin { … }）。skin.margin_lrtb(…) を使う");
        }
        for key in ["item_spacing.x = ", "item_spacing.y = ", "item_spacing = "] {
            if let Some(i) = code.find(key) {
                let after = code[i + key.len()..].trim_start();
                if after.starts_with(|c: char| c.is_ascii_digit()) && !after.starts_with("0.0") && !after.starts_with("0;") || after.starts_with("egui::vec2(") && after["egui::vec2(".len()..].starts_with(|c: char| c.is_ascii_digit()) || after.starts_with("Vec2::new(") && after["Vec2::new(".len()..].starts_with(|c: char| c.is_ascii_digit()) {
                    return Some("字の間の数字の直書き（item_spacing）。skin.sp(…) を通す");
                }
            }
        }
        if (code.contains("ScrollArea") && !code.contains("skin.scroll") && !code.contains(".scroll(") && !code.contains("skin.vscroll")) || (code.contains("ScrollArea") && is_use) {
            return Some("ScrollArea を直に使っている。skin.scroll / scroll_rows / scroll_viewport を通す（スクロールバーの形をスキンが決める）");
        }
        None
    }

    #[test]
    fn violation_detector_catches_the_bad_forms() {
        for bad in [
            "let c = Color32::from_rgb(1, 2, 3);",
            "x.fill(egui::Color32::from_gray(9))",
            "Color32::from_rgba_unmultiplied(1, 2, 3, 4)",
            "Color32::RED",
            "Button::new(\"x\")",
            "egui::Button::selectable(a, b)",
            "if ui.button(\"x\").clicked() {}",
            "use eframe::egui::{self, Button, RichText};",
            "use eframe::egui::Color32 as C;",
            "use eframe::egui::{self, Frame as F};",
            "CornerRadius::same(2)",
            "egui::CornerRadius::same( 8 )",
            "CornerRadius::same(RADIUS)",
            "x.corner_radius(4)",
            "egui::Frame::new().fill(a)",
            "let f = egui::Frame::default();",
            "egui::Frame::group(ui.style())",
            "egui::Frame::popup(ui.style())",
            "egui::Frame { fill: a, ..Default::default() }",
            "ui.add_space(8.0);",
            "ui.add_space( 12.0 );",
            "Frame::NONE.inner_margin(Margin::symmetric(14, 10))",
            "egui::Margin::same(4)",
            "Margin { left: 2, right: 2, top: 4, bottom: 2 }",
            "let r = rect.shrink(8.0);",
            "ui.spacing_mut().item_spacing.y = 4.0;",
            "ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);",
            "egui::ScrollArea::vertical().show(ui, |ui| {})",
            "let s = \"//\"; Color32::from_rgb(1, 2, 3)", // 文字列の中の // で切らない
        ] {
            assert!(violation(bad).is_some(), "見つけられない: {bad}");
        }
        for ok in [
            "Color32::TRANSPARENT",
            "ui.painter().galley(pos, g, Color32::PLACEHOLDER)",
            "CornerRadius::same(skin.rounding)",
            "CornerRadius::same((pill.y / 2.0) as u8)",
            "x.corner_radius(skin.rounding)",
            "egui::Frame::NONE.inner_margin(m)",
            "egui::WidgetInfo::selected(egui::Role::Button, true, a, b)",
            "// Color32::from_rgb は書かない・Frame::new() も",
            "ui.add_space(skin.sp(8.0));",
            "ui.add_space(((avail - w) / 2.0).max(0.0));",
            "ui.add_space(0.0);",
            "let r = rect.shrink(skin.sp(8.0));",
            "ui.spacing_mut().item_spacing.x = 0.0;",
            "ui.spacing_mut().item_spacing = egui::vec2(skin.sp(6.0), skin.sp(6.0));",
            "skin.scroll(ui, egui::ScrollArea::vertical(), |ui| {})",
            "use eframe::egui::{self, RichText};",
            "let a = 1; // Color32::from_rgb は書かない",
            "use eframe::egui::{self, RichText};",
            "use std::collections::HashMap as Map;",
            "if ui.small_button(\"×\").clicked() {}",
            "egui::PointerButton::Primary => true,",
        ] {
            assert!(violation(ok).is_none(), "誤って見つけた: {ok}");
        }
    }

    /// `ui/` の下の `.rs` を再帰で集める。
    fn rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                rs_files(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }

    /// 画面（ui/ の下の .rs）が、色・ボタン・角の丸み・枠をスキンの部品を通さず直に作っていないこと。
    /// 対象は `ui/` 直下の skin.rs・window.rs（部品の置き場）・skin_data.rs（データの読み込み）と、`#[cfg(test)]` の次の行が `mod tests` の時のそれ以降を除く全部。
    #[test]
    fn ui_sources_do_not_bypass_the_skin() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join("ui");
        let mut files = Vec::new();
        rs_files(&dir, &mut files);
        let mut found = Vec::new();
        let mut checked = 0;
        for p in files {
            let rel = p.strip_prefix(&dir).unwrap().to_string_lossy().replace('\\', "/");
            if rel == "skin.rs" || rel == "skin_data.rs" || rel == "window.rs" {
                continue;
            }
            checked += 1;
            let text = std::fs::read_to_string(&p).unwrap();
            let lines: Vec<&str> = text.lines().collect();
            for (n, line) in lines.iter().enumerate() {
                if line.trim() == "#[cfg(test)]" && lines.get(n + 1).is_some_and(|l| l.trim_start().starts_with("mod tests")) {
                    break;
                }
                if let Some(why) = violation(line) {
                    found.push(format!("{rel}:{}: {why}: {}", n + 1, line.trim()));
                }
            }
        }
        assert!(checked >= 8, "ui/ の .rs を読めていない（{checked} 枚）");
        assert!(found.is_empty(), "スキンを通さない書き方が見つかりました:\n{}", found.join("\n"));
    }

    #[test]
    fn progress_track_and_usage_chip_stay_visible_in_every_skin() {
        let cat = SkinCatalog::builtin();
        for e in cat.entries() {
            for dark in [false, true] {
                let s = e.skin(dark);
                let k = format!("{} dark={dark}", e.id.key());
                assert_ne!(s.progress_track_color(), s.bg_card, "{k}: サイドバーのバーの未達面がカード地と同色");
                for level in [UsageLevel::Normal, UsageLevel::Warn, UsageLevel::Full] {
                    assert!(s.usage_fill_alpha(level) > 0.0, "{k} {level:?}");
                }
                assert!(usage_fill_px(1.0, 72.0) >= USAGE_FILL_MIN, "{k}");
            }
        }
    }
}
