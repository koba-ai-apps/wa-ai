//! 3枚のパネル（左の一覧・真ん中の会話・右のサイドバー）と下の入力欄・新しい会話の画面。真ん中の会話は 1〜4 枚の枠（`panes.rs`）に分けて並べられる。
//! 色と枠の造形は `skin.rs` にまとめ、あとからスキンを差し替えられる作りにする。
//! データは `crate::model` の型だけを見る（model.rs は変えない）。

mod alias;
mod archive;
pub mod attach;
mod cards;
mod connect;
mod conversation;
mod copy;
mod ctx_ring;
mod flow;
mod fold;
mod forward;
mod input;
mod jump;
mod list;
pub mod list_group;
mod logo;
mod mark;
mod md;
mod new_session;
mod order;
mod objects;
mod presence;
mod floats;
pub mod panes;
mod proj_tabs;
mod projects;
mod queue;
mod remote;
mod screen;
pub mod screen_geom;
mod screen_input;
mod screen_window;
pub use screen_window::{viewport_id as screen_window_viewport, wake as screen_window_wake, wake_soon as screen_window_wake_soon};
mod settings;
mod sidebar;
pub mod skin;
pub mod skin_data;
pub mod window;
mod status;
mod terminal;
mod title;
mod tools;
pub(crate) mod when;

pub use conversation::SETTLE_MAX;
pub use list_group::{ListGroup, ListSort, ListView};
pub use new_session::NewSessionForm;
pub use title::{display_title, shown_title};
pub use skin::{BtnRole, EdgeStyle, SelectStyle, Skin, TextScales, TextSizes, TitleStyle};
pub use skin_data::{SkinCatalog, SkinId, SkippedSkin};

/// 起動時の設定から、OS 標準のウィンドウ枠を外してレトロウィンドウの外枠を描くかを決める。
pub fn prefers_retro_chrome(s: &Settings) -> bool {
    let cat = SkinCatalog::builtin();
    let id = cat.resolve(&s.skin);
    cat.get(&id, s.dark).windowed()
}

use crate::draft_store::{self, Drafts};
use crate::fonts::{self, FontEntry};
use crate::model::{Action, HandoffDraft, Model, NEW_ATTACH_KEY, Pc, PcLink, SendKey, Session};
use crate::pane_store;
use crate::preset_store::{self, Preset};
use crate::read_store::{self, Mark, ReadMarks};
use panes::{PANE_MIN_W, Panes};
use crate::settings_store::{self, Settings, SkinFont, FONT_SIZE_DEFAULT, FONT_SIZE_MAX, FONT_SIZE_MIN, SIZE_PCT_DEFAULT, SIZE_PCT_MAX, SIZE_PCT_MIN, ZOOM_DEFAULT, ZOOM_MAX, ZOOM_MIN};
use eframe::egui;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use pc_core::i18n::{t, tf};

/// 設定の「字の大きさ」で選べる本文の大きさ（点）。
pub const FONT_SIZE_STEPS: [u32; 6] = [14, 16, 18, 20, 22, 24];
/// 拡大率（％）の段。Ctrl＋＋／Ctrl＋−／設定の「拡大」「縮小」はこの順に動く。
pub const ZOOM_STEPS: [u32; 9] = [75, 80, 90, 100, 110, 125, 150, 175, 200];

/// 拡大率を1段上げる／下げる（端で止まる）。段の間の値（手で書き換えた 105 など）は、次の段へ寄せる。
pub fn zoom_step(cur: u32, up: bool) -> u32 {
    let cur = cur.clamp(ZOOM_MIN, ZOOM_MAX);
    if up {
        ZOOM_STEPS.iter().copied().find(|s| *s > cur).unwrap_or(ZOOM_MAX)
    } else {
        ZOOM_STEPS.iter().rev().copied().find(|s| *s < cur).unwrap_or(ZOOM_MIN)
    }
}

/// 「広い」の時の、会話の字の列の上限（点）。
pub const WIDE_COLUMN: f32 = 1150.0;

/// 会話の字の列の幅（設定の「会話の幅」）。読みやすさのため標準は上限があり（スキンの `msg_max_width`＝今の上限）、広い・全幅は広げる。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ConvWidth {
    /// 標準（スキンの `msg_max_width`）。
    #[default]
    Standard,
    /// 広い（約 1150pt）。
    Wide,
    /// 全幅（上限なし）。
    Full,
}

impl ConvWidth {
    pub const ALL: [ConvWidth; 3] = [ConvWidth::Standard, ConvWidth::Wide, ConvWidth::Full];

    /// settings.json に書く鍵。
    pub fn key(self) -> &'static str {
        match self {
            ConvWidth::Standard => "standard",
            ConvWidth::Wide => "wide",
            ConvWidth::Full => "full",
        }
    }

    /// 鍵から（知らない鍵は標準）。
    pub fn from_key(key: &str) -> Self {
        Self::ALL.into_iter().find(|w| w.key() == key).unwrap_or_default()
    }

    /// 設定画面の選択肢の字。
    pub fn label(self) -> &'static str {
        match self {
            ConvWidth::Standard => t("width.standard"),
            ConvWidth::Wide => t("width.wide"),
            ConvWidth::Full => t("width.full"),
        }
    }

    /// 字の列の上限（点）。`standard` はスキンの値。全幅は上限なし。
    pub fn max_width(self, standard: f32) -> f32 {
        match self {
            ConvWidth::Standard => standard,
            ConvWidth::Wide => WIDE_COLUMN.max(standard),
            ConvWidth::Full => f32::INFINITY,
        }
    }
}

/// 会話の表示レベル（会話の頭の切り替えと Ctrl+O・設定に既定を保存）。サーバーは考えの中身を送らない＝2段（考え中は印だけ）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DetailLevel {
    /// 普通: 続いた道具は「道具 N 件」の1行にまとめる。
    #[default]
    Normal,
    /// 全部: 道具の中身まで開く。
    All,
}

impl DetailLevel {
    pub const ALL: [DetailLevel; 2] = [DetailLevel::Normal, DetailLevel::All];

    /// settings.json に書く鍵。
    pub fn key(self) -> &'static str {
        match self {
            DetailLevel::Normal => "normal",
            DetailLevel::All => "all",
        }
    }

    /// 鍵から（知らない鍵は普通）。
    pub fn from_key(key: &str) -> Self {
        Self::ALL.into_iter().find(|l| l.key() == key).unwrap_or_default()
    }

    /// 画面の選択肢の字。
    pub fn label(self) -> &'static str {
        match self {
            DetailLevel::Normal => t("detail.normal"),
            DetailLevel::All => t("detail.all"),
        }
    }

    /// もう一方（切り替え）。
    pub fn other(self) -> Self {
        match self {
            DetailLevel::Normal => DetailLevel::All,
            DetailLevel::All => DetailLevel::Normal,
        }
    }
}

/// 字を選ぶ欄が、どちらの字のためか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FontSlot {
    /// 本文の字。
    Body,
    /// 等幅の字（コード・差分・ターミナル）。
    Mono,
}

/// 入っている字の一覧（設定の字を選ぶ欄を初めて開いた時に、裏で作る）。
pub(crate) enum FontList {
    NotLoaded,
    /// 裏で数えている間（できたら中身が入る）。
    Loading(Arc<Mutex<Option<Vec<FontEntry>>>>),
    Ready(Vec<FontEntry>),
}

/// 版・組んだ日時（JST）・git の短い番号（`build.rs` が組む時に埋め込む）。例: `0.9.0（2026-12-12 14:30 に組み立て・git 1a2b3c4）`。配るたびに版（`app/Cargo.toml` の version）を上げる。
pub fn build_label() -> String {
    tf("mod.build_label", &[("ver", env!("CARGO_PKG_VERSION")), ("stamp", env!("TACT_BUILD_STAMP")), ("sha", env!("TACT_GIT_SHA"))])
}

/// 右のドロワーの幅。開いた時は 400（380〜420 の中）・境目を動かして 280 から、会話の最小（`center_min`）を残す所まで広げられる。中身（長い差分の行など）に最小幅を引っ張らせない。
const DRAWER_W: f32 = 400.0;
const DRAWER_MIN: f32 = 280.0;
/// 枠を足す判定で、右のドロワーのこれより広い分は無いものと数える（分けると枠の中へ移る＝広げたせいで足せなくならない・前の上限と同じ）。
const DRAWER_SPLIT_COUNT: f32 = 640.0;
/// サイドバーを上下に分けた時の、下側の既定のタブと、上側の高さの割合の既定。
const SIDE_TAB2: SideTab = SideTab::Terminal;
/// ターミナルを開く時のサイドバーの幅の下限（点・字の列を取るため・入らなければ入る分だけ）。
const TERM_SIDE_W: f32 = 560.0;
const SIDE_SPLIT: f32 = 0.5;
/// 真ん中（会話）の最小幅（点・枠1枚の時）。右のパネルがこれを割り込むなら、まず縮め（下限 `DRAWER_MIN`）、それでも足りなければ畳む。
/// 枠が2枚以上の時は「列の数×枠1枚の最小幅（360）」（`center_min`）。
const CENTER_MIN: f32 = 640.0;

/// 枠が `panes` 枚の時の、真ん中の最小幅（点）。1枚は 640・2枚以上は列の数×360 を 640 より小さくしない（2枚 720・3枚 1080・4枚＝2×2 で 720）。
fn center_min(panes: usize) -> f32 {
    if panes <= 1 { CENTER_MIN } else { CENTER_MIN.max(panes::grid_of(panes).0 as f32 * PANE_MIN_W) }
}

/// 狭いウィンドウで会話の欄に残す幅の下限（点）。
const CENTER_NARROW_MIN: f32 = 260.0;

/// 枠の並び（panes.json）を書く間隔の下限（秒）。境目をドラッグしている間に毎フレーム書かない。
const PANES_WRITE_GAP: f64 = 0.5;
/// ステータスバーの高さ（点・マウス。タッチを見つけたら押せる高さまで上げる）。
const STATUS_H: f32 = 26.0;

/// 下の知らせ・リンクの確認帯の高さの上限（点）。
const LINK_BAND_MAX_H: f32 = 60.0;

/// 設定の保存先（`attach_settings_at` を呼んだ時だけある。無ければ何も書かない＝試験は書かない）。
struct Persist {
    path: PathBuf,
    /// 本物の Windows の登録（HKCU の Run）を読み書きするか（試験は false）。
    registry: bool,
}

/// つながっている間、この間隔（ミリ秒）より新しくは「最後につながった時刻」をファイルへ書かない。
const LAST_CONNECTED_WRITE_MS: i64 = 60_000;
/// ピン留めの「最後に見えた時刻」を書き直す間（1 日に 1 回まで＝設定を毎フレーム書かない）。
const PIN_SEEN_WRITE_MS: i64 = 86_400_000;
/// 「どこまで読んだか」（read.json）を書く間隔の下限（秒）。読み進めるたびには書かない。
const READ_WRITE_GAP: f64 = 1.0;

/// 今の時刻（Unix ミリ秒）。書きかけの「いつ変えたか」に使う。
fn unix_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// 選択式の質問1問の、答えの書きかけ。
#[derive(Clone, Debug, Default)]
pub(crate) struct AskDraft {
    /// 選んだ選択肢の番。
    pub chosen: Vec<usize>,
    /// 「その他」の欄の字。
    pub other: String,
}

/// 画面の状態（枠に開いた会話・開いたタブ・スキン・畳み具合・書きかけ・積んだ頼み）。
pub struct UiState {
    /// 真ん中の枠の並びとフォーカスの枠（1〜4枚）。一覧の選び・キー・ステータスバーはフォーカスの枠の会話に効く（`selected()`）。右のサイドバーは、枠が 1 枚ならフォーカスの枠の会話・2 枚以上なら枠ごと。
    pub(crate) panes: Panes,
    /// 枠の並び（panes.json）の置き場（`attach_settings_at` を呼んだ時だけ・無ければ保存しない）・最後に書いた（読んだ）中身と、書いた時刻（egui の秒）。
    panes_path: Option<PathBuf>,
    panes_saved: Option<pane_store::PaneFile>,
    panes_written_at: f64,
    /// 今描いている枠がフォーカスの枠か（`with_pane` が入れる。入力欄が、フォーカスの無い枠でキー・変換中の印を横取りしないために見る）。
    pub(crate) cur_focused: bool,
    /// 今描いている枠（`with_slot` の間だけ Some）。
    pub(super) cur_slot: Option<panes::Slot>,
    /// 画面共有の欄の控え（この回に見た PC・texture・選んだ画面の番号）。
    screen: screen::ScreenUi,
    /// 右のサイドバーで開いているタブ。
    pub tab: SideTab,
    /// 右のサイドバーの幅（点・既定 400・境目を動かして 280 以上・会話の最小を残す所まで。ウィンドウを狭めると描く時だけ縮む＝覚えは残る）。枠が 2 枚以上の間は枠ごとに持ち（`Pane::side_w`）、枠を描く間だけここへ入れ替える。
    pub drawer_w: f32,
    /// ターミナルを開いた時に `drawer_w` を自動で広げた時の、手で決めた幅（panes.json にはこちらを覚える・手で動かすと消える）。枠ごとに持つのは `drawer_w` と同じ。
    drawer_kept: Option<f32>,
    /// 右のサイドバーを開いているか（既定は閉じる＝会話を広く使う・狭いウィンドウでは、これが true でも自動で畳む）。
    /// 枠が 1 枚の間はこの値。枠が 2 枚以上の間は枠ごとに持ち（`Pane::side_open`）、枠を描く間だけここへ入れ替える（`with_pane`＝`tab` も同じ）。
    pub side_open: bool,
    /// 右のサイドバーを上下 2 つに分けているか・下側で開いているタブ・上側の高さの割合（0〜1・境をドラッグで変える）。
    /// 枠が 2 枚以上の間は `drawer_w` と同じく枠ごとに持ち（`Pane::side_two` 等）、枠を描く間だけここへ入れ替える。画面を開いている間だけ覚える。
    pub side_two: bool,
    pub tab2: SideTab,
    pub side_split: f32,
    /// 左のサイドバー（PC と会話の一覧）を開いているか（既定は開く・題の帯のボタンと Ctrl+B で切り替え・settings.json に残る）。
    pub left_open: bool,
    /// 左の一覧の分け方・群の中の並べる順・星の会話を一番上に出すか（絞りのボタンの小ウィンドウで選ぶ・settings.json に残る）。
    pub list_group: ListGroup,
    pub list_sort: ListSort,
    pub list_stars_first: bool,
    /// 畳んでいる群の鍵（`list_group::Group::key`・押すたびに入り切り・settings.json に残る）。
    list_collapsed: Vec<String>,
    /// オフライン（動いていない）会話も一覧に出すか（既定は隠す・絞りの小ウィンドウの「オフラインを表示」・settings.json に残る）。
    pub list_show_offline: bool,
    /// アーカイブした会話を一覧の最後の「アーカイブ」の群に出すか（既定は出さない・絞りの小ウィンドウの「アーカイブを表示」・settings.json に残る）。
    pub list_show_archive: bool,
    /// 「アーカイブ」の群を開いているか（畳んで始める＝覚えない・見出しを押すと入り切り）。
    pub arch_open: bool,
    /// ピン留めした会話（この PC だけの覚え・settings.json に残る）。オフラインでもいつも一覧に出す。
    list_pins: Vec<settings_store::ListPin>,
    /// `list_pins` の引き（PC → 会話の id の集まり）。毎フレーム「ピン留めか」を引くので、覚えを変えるたびに作り直す（`reindex_pins`）。
    pin_index: HashMap<String, HashSet<String>>,
    /// 一覧に出す CLI の会話の日数（0＝動いている会話だけ・1・3・7・30・settings.json に残る）。サーバーが `cliallsel` を言う時だけ効き、接続ごとに言う（`bridge`）。
    pub cli_all_days: u32,
    /// 画面共有を、操作が無い時に一時停止するまでの分（0＝停止しない・`settings_store::SCREEN_IDLE_MINUTES`・settings.json に残る）。
    pub screen_idle_min: u32,
    /// 画面共有の「操作する」の字: 相手の PC の日本語入力を使う（物理キーをそのまま送る・既定）。false＝この PC の日本語入力で変換して送る。
    pub screen_type_remote: bool,
    /// 直接入力の時に Win・Alt+Tab を相手へ送るか。
    pub screen_win_keys: crate::rawkeys::WinKeys,
    /// 直接入力の初めての案内（キーは相手の PC に届く・Ctrl+Alt+Q で終了）を出したか。
    pub screen_keys_told: bool,
    /// ターミナルの配色（背景と文字の色の組・`pc_core::screen::THEMES` の鍵・settings.json に残る＝この PC だけの設定）。
    pub term_theme: &'static str,
    /// 右のパネルの「物」で押された物（会話の id と物の塊の通し番号）。その会話の枠が次に描かれる時に、流れをその塊の所へ動かす。
    pub(crate) jump_to: Option<conversation::JumpReq>,
    /// 飛んだ先の塊を少し光らせる控え（飛んだ会話と塊の通し番号・光らせ始めた時刻）。
    pub(crate) flash: Option<conversation::Flash>,
    /// この回に押された「前の区切りへ（Alt+↑）」「次の区切りへ（Alt+↓）」（-1・1）。フォーカスの枠の会話の流れが次の描きで受ける。
    pub(crate) jump_key: Option<i8>,
    /// 見た目（スキン）の鍵。既定はクラシック暖色（案15の立体×案3の暖色）。
    pub skin: SkinId,
    /// 選べるスキンの一覧（同梱＋スキンの置き場の `*.toml` で足した物）と、読めなかった物。
    pub skins: SkinCatalog,
    /// settings.json の鍵が一覧に無く既定へ戻した時の「元の鍵」と、その時の既定。別のスキンを選ぶまでは、保存でこの鍵を書き戻す
    /// （足したスキンのファイルが一時的に読めなかっただけで、設定の鍵を消さない）。
    kept_skin_key: Option<(String, SkinId)>,
    /// 暗い画面（true）か明るい画面（false）か。
    pub dark: bool,
    /// 「Markdown」タブで選んでいる文書の番（会話ごと＝別の会話へ移っても、その会話の選びが残る）。
    pub md_index: HashMap<String, usize>,
    /// 会話ごとの、塊の高さの控え（見えている所だけ描くための物）。0 は未計測。
    pub(crate) heights: HashMap<String, Vec<f32>>,
    /// 会話ごとの、前のフレームの頭の塊の番号（「もっと前を読む」で頭に塊が足されたのを見分け、高さの控えと読んでいた所をずらす）。
    pub(crate) flow_head: HashMap<String, u64>,
    /// 直近の1フレームで実際に描いた会話の塊の数（試験で「全部は描いていない」を確かめる）。
    pub drawn_blocks: usize,
    /// 会話の頭の題の右に直近に出した細目（会話の id → 出した順・試験で隠す順を確かめる）。
    pub head_shown: HashMap<String, Vec<String>>,
    /// 折りたたみを広げた長い塊（会話の id と `Block::seq`＝別の会話の同じ番号の塊まで開かない）。
    pub(crate) expanded_long: HashSet<(String, u64)>,
    /// このコマで折りたたみを開閉した（true＝開いた・false＝閉じた）。流れの塊を描く側が、どの塊かを知って位置の守りに回す（`fold.rs`）。
    pub(crate) fold_event: Option<bool>,
    /// 最後に押したコピーのボタンと、押した時刻（egui の秒）。少しの間そのボタンを「コピーしました」にする（`copy.rs`）。
    pub(crate) copied: Option<(egui::Id, f64)>,
    /// 返事の右クリックの「転送」（開いているメニュー・選んでいる字の控え・`forward.rs`）。
    pub(crate) fwd: forward::FwdUi,
    /// 手で分けるプロジェクトの画面の状態（名前のダイアログ・削除の 1 度目・`projects.rs`）。
    pub(crate) proj_ui: projects::ProjUi,
    /// Markdown 内のリンクを押した時の確認待ち URL（勝手に開かない）。
    pub pending_link: Option<String>,
    /// 「今すぐ送信」が作業を止めて送る会話（サーバーの訳 `confirm`）の確かめ待ち（会話・預かりの番号・文の頭）。押されるまで何も送らない・止めない。
    pub pending_stop: Option<(String, String, String)>,
    /// 会話ごとの入力欄の書きかけ（会話を替えても残る）。
    pub drafts: HashMap<String, String>,
    /// 入力欄へ戻すのを待っている文（会話の id → 文）。欄を描く時に足す（変換中は確定した後）。それまでも書きかけとして保存する。
    pub(crate) restores: HashMap<String, String>,
    /// 文を戻した会話と時刻（egui の秒）。直後の 0.4 秒はキーで送らない（打っていた Enter で戻った文まで送らない）。
    pub(crate) restored_at: Option<(String, f64)>,
    /// 変換中の字がある欄の id（戻す文は、その欄へは確定するまで足さない）。
    pub(crate) ime_field: Option<egui::Id>,
    /// 日本語入力の変換中（未確定の字がある間）か。変換中は送らない。
    pub composing: bool,
    /// この回の入力に IME の事象があったか（確定の Enter と送る Ctrl+Enter を取り違えない用心）。
    pub(crate) ime_this_frame: bool,
    /// 積んだ頼み（core が `take_actions` で取る）。
    actions: Vec<Action>,
    /// 一時の知らせの字（「送った: …」「送れませんでした」）。状態欄（`status.rs`）の左に被せて数秒出し、出し終えたら None に戻す。
    pub notice: Option<String>,
    /// `notice` が失敗の知らせなら、その字（状態欄で差し色＝失敗の色にする。字が違えば失敗として扱わない）。
    pub notice_fail_for: Option<String>,
    /// 状態欄が `notice` を出し始めた字と時刻（egui の秒）。出し始めてから数秒で消すための控え。
    pub(crate) notice_shown: Option<(String, f64)>,
    /// 入力欄の中の灰色の候補を、Esc で消した会話（会話の id → 消した候補の字・字が変われば出し直す）。
    pub sug_ghost_off: std::collections::HashMap<String, String>,
    /// 入力欄にフォーカスがあったか（会話ごと・前のコマの値）。灰色の候補の Esc の判定に使う。
    pub(crate) ghost_focus_prev: std::collections::HashMap<String, bool>,
    /// 知らせを全文で開いている（長い知らせを押した時・状態欄の上に折り返して出す）。
    pub notice_open: bool,
    /// カードごとの一言の欄（拒否・直してほしい）の書きかけ。鍵は `会話 id/カード id`。
    pub(crate) notes: HashMap<String, String>,
    /// 選択式のカードごとの答えの書きかけ。鍵は `会話 id/カード id`。
    pub(crate) ask_drafts: HashMap<String, Vec<AskDraft>>,
    /// もう答えを送ったカード（鍵は `会話 id/カード id`・値は送った時刻〈egui の秒〉と塊の番号）。
    /// core が答え済みに変えるまで押せなくするが、10 秒たつか、同じ id のカードが新しい塊として出直したら外す（答えが届かなかった時に押し直せる）。
    pub(crate) sent_cards: HashMap<String, (f64, u64)>,
    /// 許可のカードが初めて描かれた時刻（鍵は `会話 id/カード id/塊の番号`）。出てすぐの 0.4 秒は押せない（押し間違い）。
    pub(crate) card_seen: HashMap<String, f64>,
    /// 直前にキー・文字の入力があった時刻（egui の秒）。答えのボタンは、この時刻から 0.4 秒は押せない（打っている途中の押し間違い）。
    pub(crate) last_key_at: f64,
    /// 「拒否」を押して、一言の欄を開いている許可のカード（鍵は `会話 id/カード id`）と、その欄へフォーカスを当てる番のカード。
    pub(crate) deny_open: HashSet<String>,
    pub(crate) deny_focus: Option<String>,
    /// 並んだ文を、つかんで動かしている最中の物。
    pub(crate) queue_drag: Option<queue::QueueDrag>,
    /// 次の描きで入力欄にフォーカスを当てて、字の終わりへ置く会話（並んだ文の「直す」）。
    pub(crate) focus_input: Option<String>,
    /// 入力欄の上の「候補が出ない訳」を開いて見せている会話（鍵は会話の id・値は開いた時の文）。訳の文が替われば自然に畳まれる。
    pub sug_why_open: HashMap<String, String>,
    /// 枠ごとの、会話の下の置き場（許可・並んだ文・入力欄）の高さ（前の回の物・鍵は枠の名札）。変わった回は、もう1コマ描いて合わせる。
    pub(crate) dock_h: HashMap<u64, f32>,
    /// 前のコマで測った入力欄の高さ（会話ごと・(輪を箱へ入れた形か, 返事の候補を除く高さ)）。カードに残せる高さを決める。
    pub(crate) input_h: HashMap<String, (bool, f32)>,
    /// カードの本文を除いた高さ（(カード, 詰め方, 理由の欄の開閉, 本文の 1 行の高さ) ごと・(測った幅, 高さ)・前のコマの物）。詰め方と本文の送りの高さを決める。
    pub(crate) card_chrome: HashMap<(String, cards::Dense, bool, u32), (f32, f32)>,
    /// 指・マウスを最後に押し始めた時刻（答えのボタンは、守りが明ける前に押し始めた押しを受けない）。
    pub(crate) press_started: f64,
    /// 重ねた画面の下（ボタンの行・注意）の前のコマの高さ。
    pub(crate) review_foot: cards::ReviewFoot,
    /// 「内容を確かめる」の画面を開いているカード（会話 id/カード id）。
    pub(crate) review: Option<String>,
    /// 重ねた画面の前のコマの四角・開いた回に「拒否」へフォーカスを置く印。
    pub(crate) review_rect: Option<egui::Rect>,
    pub(crate) review_focus: bool,
    /// カードごとの前のコマの（詰め方, 四角）と中身の番号。替わったら押し間違いの守りを数え直す。
    pub(crate) card_layout: HashMap<String, (cards::Dense, egui::Rect)>,
    pub(crate) card_seq: HashMap<String, (u64, u64)>,
    /// コンテキストの輪の数字（会話ごと・(字の大きさ, 字の幅, 輪の内側の直径)・前のコマの物）。
    pub(crate) ring_numbers: HashMap<String, (f32, f32, f32)>,
    /// 枠の頭をつかんで動かしている間の、つかんだ枠の番（離すと落とした先の枠と中身が入れ替わる・`panes::show` が見る）。
    pub(crate) pane_drag: Option<usize>,
    /// 会話の呼び名の小ウィンドウ（右クリックの「名前を変更…」・開いている間だけ）。
    pub(crate) alias_dialog: Option<alias::AliasDialog>,
    /// 本体のウィンドウに並べて出している枠の（番, 四角）と、枠を並べる場所全体の四角（前のコマの物）。外のウィンドウを本体の上へ持ってきた時の落とす先に使う（`floats::dock_hint`）。
    pub(crate) dock_rects: Vec<(usize, egui::Rect)>,
    pub(crate) dock_total: egui::Rect,
    /// 外のウィンドウから「Wa-Ai に戻す」を押した等で、本体のウィンドウを前に出したい（次のコマでウィンドウを前に出す・`floats::show_all`）。
    pub(crate) raise_main: bool,
    /// 外のウィンドウのウィンドウのアイコン（本体と同じ・main.rs が入れる）。
    pub(crate) float_icon: Option<std::sync::Arc<egui::IconData>>,
    /// 今描いている枠の、流れの控え（会話を開いた時の「流れを隠す・揃ったら一番下へ送る」・追従・未読の線）。
    /// 枠ごとの本体は `panes` の中にあり、描く間だけここへ入れ替える（`with_pane`）。`slash_sel`・`slash_last`・`input_edit_id` も同じ。
    pub(crate) settle: conversation::Settle,
    /// 会話ごとに「どこまで読んだか」（保存する＝次の起動でも未読から開く）。
    pub(crate) reads: ReadMarks,
    /// 会話ごとの読んでいた位置（別の会話へ移って戻った時に同じ所で開く・この起動の間だけ）。
    pub(crate) view_pos: HashMap<String, conversation::ViewPos>,
    /// read.json の置き場（`attach_settings_at` を呼んだ時だけ・無ければ保存しない）と、最後に書いた時刻（egui の秒）。
    read_path: Option<PathBuf>,
    read_written_at: f64,
    /// 書きかけ（入力欄の字・添付の道・新しい会話の画面の字）の保存の控えと置き場（drafts.json・`attach_settings_at` を呼んだ時だけ保存する）。
    draft_sync: Drafts,
    draft_path: Option<PathBuf>,
    /// 入力欄の頭の「/」の一覧で選んでいる行。
    pub(crate) slash_sel: usize,
    /// 前のフレームの「/名前」の字（変わったら選びを先頭へ戻す）。
    pub(crate) slash_last: String,
    /// 新しい会話の画面（開いている間だけ Some）。
    pub new_session: Option<NewSessionForm>,
    /// 新しい会話の「プリセット」（よく使う選びの組み合わせ・新しい物が先頭）と、その保存先（`attach_settings_at` を呼んだ時だけ・無ければ保存しない）。
    pub presets: Vec<Preset>,
    presets_path: Option<PathBuf>,
    /// 書きかけの文がある新しい会話の画面から、別の画面へ移ろうとして止めた物（捨てて移るか戻るかを聞く）。
    pub(crate) pending_switch: Option<Switch>,
    /// 設定を開いているか（真ん中の全面に出る・左下の「設定」が「戻る」に変わる）。
    pub settings_open: bool,
    /// 直近のフレームでレトロウィンドウ用の自前ウィンドウ枠（decorations=false）にしていたか。
    pub(crate) custom_chrome: Option<bool>,
    /// OS のウィンドウの帯（タイトルバー）に当てたい色。自前の帯を描くウィンドウ型のスキンの間は None（`dwm.rs`）。毎フレーム `show_in` が決め、`main.rs` が変わった時だけ DWM へ当てる。
    caption: Option<crate::dwm::Caption>,
    /// 帯の色を当て直す残りのコマ数（ウィンドウの枠の有り無しを切り替えた直後は、OS がウィンドウの様式を替え終わってから当てる）。
    caption_redo: u8,
    /// 今、指で操作しているか（押せる所の高さをマウスの 34 からタッチの 44 へ上げる・マウスを動かせば戻る＝`crate::pointer`）。
    touch_seen: bool,
    /// 真ん中（会話）の幅・高さ（点・直近のフレーム）。枠を足せるかの監視に使う。
    center_w: f32,
    /// 右のドロワーの `DRAWER_SPLIT_COUNT` より広い分（枠を足す判定で真ん中に足す）。
    drawer_extra: f32,
    /// ステータスバーの段の数（1 か 2・狭いウィンドウで入らない時）。
    status_rows: u8,
    center_h: f32,
    /// 右のパネルを出せる幅があるか（真ん中の最小幅 640 を割らずに、右のパネルが下限の 280 以上で入るか）。
    pub(crate) side_fits: bool,
    /// 設定の「アプリ情報」の「バージョン」に出す字（既定は版だけ・本物の起動が `build_label()` を入れる）。
    pub(crate) build_label: String,
    /// 本物の起動: 設定の「バージョン」に、版・組んだ日時・git の番号まで出す（言葉を替えたらすぐ替わるよう、出す時に組む）。
    pub(crate) build_full: bool,
    /// 前に落ちた記録（無ければ空＝何も出さない・「アプリ情報」）。
    pub crash_text: String,
    /// 入力欄で送るキー（`input.rs` が読む）。Ctrl+Enter の時は Enter が改行・Enter の時は Enter で送り Shift+Enter が改行。
    /// どちらの設定でも Ctrl+Enter と送信ボタンでは送れる。
    pub send_key: SendKey,
    /// 下の入力欄の egui の id（前の回の物）。Enter で送る設定の時、フォーカスがこの欄にある時だけ Enter を取るのに使う。
    pub(crate) input_edit_id: Option<egui::Id>,
    /// トースト通知を出すか（旗は `notify_flag()`・`notify_gate::GatedToaster` が読む）。
    pub notify: bool,
    /// Windows の起動で立ち上げるか（本物は HKCU の Run・`set_autostart` で書く）。
    pub autostart: bool,
    /// 設定を保存・登録できなかった時の知らせ（設定画面に赤字で出す）。
    pub settings_error: Option<String>,
    /// 本文の字の鍵（`ファイル名#番号`・空は既定）。変えると次の1コマで字を読み直す。
    pub font_body: String,
    /// 等幅の字（コード・差分・ターミナル）の鍵（空は既定）。
    pub font_mono: String,
    /// 本文の字の大きさ（点・14〜24・既定 16）。小さい字・見出しは比で一緒に動く。
    pub font_size: u32,
    /// 見出し・小さい字・ボタンの字・コード（ターミナル）の大きさ（％・80〜150）と、字の太さの段（0 標準〜`weight::MAX`）。
    pub size_heading: u32,
    pub size_small: u32,
    pub size_button: u32,
    pub size_code: u32,
    pub font_weight: u32,
    /// 字を入れ直した時の太さ（変わったら入れ直す）。
    weight_applied: u32,
    /// 画面全体の拡大率（％・75〜200・既定 100）。Ctrl＋＋／Ctrl＋−／Ctrl＋0 でも変わる。
    pub zoom: u32,
    /// 会話の字の列の幅（標準・広い・全幅）。選ぶとすぐ効き、保存する。
    pub conv_width: ConvWidth,
    /// 会話の表示レベル（普通・全部）。会話の頭の切り替えと Ctrl+O で替わり、保存する。
    pub detail_level: DetailLevel,
    /// 開いている道具の行・連なり・考え中の行（会話の id と塊の番号）。表示レベルが「全部」の間は全部開いている。
    pub(crate) tool_open: HashSet<(String, u64)>,
    /// 右のパネルの「変わったファイル」で、開き閉じを決めたファイル（会話の id と道）。決めていない物は、先頭の1つだけ開いている。
    pub(crate) file_open: HashMap<(String, String), bool>,
    /// 今、画面に入れてある字の鍵（本文・等幅）。`font_body`・`font_mono` と違えば読み直す。
    fonts_applied: (String, String),
    /// スキンの鍵 → そのスキンの字の設定（書体・太さ・大きさ）の控え。今のスキンの分は `font_body` 等の項目が本物（`follow_skin_fonts`）。
    skin_fonts: BTreeMap<String, SkinFont>,
    /// 今の `font_body` 等がどのスキンの物か（None＝まだ決めていない）。
    fonts_skin: Option<String>,
    /// 「はじめに」の画面（連携の手順）を出しているか。会話を選ぶ・新しい会話を開くと閉じる。
    pub welcome_open: bool,
    /// 「連携」の欄が読む様子（`main` が入れる）。
    pub pairing: crate::pairing::View,
    /// 「連携」の欄で押された頼み（`main` が取って動かす）。
    pairing_requests: Vec<crate::pairing::Request>,
    /// このコマで「連携」の欄を描いた（描いている間だけ様子を調べる）。
    pairing_drawn: bool,
    /// 前のコマで設定の画面を描いたスキンと、その時のスクロールの位置（スキンを替えると画面の組みが替わる＝前の位置へ戻す）。
    pub(crate) settings_seen: Option<(SkinId, f32)>,
    /// 言葉の選び（端末に合わせる・日本語・English）。変えるとすぐ全部の画面の字が替わり、保存する。
    pub lang_pref: pc_core::i18n::Pref,
    /// 今、全体の旗へ入れてある言葉の選び（`lang_pref` と違えば次の1コマで入れ直す）。
    lang_applied: Option<pc_core::i18n::Pref>,
    /// 書体の鍵（空＝標準・`klee`・`kaisei`・`ud`・`file:<名前>`）。変えると次の1コマで字を読み直す。
    pub typeface: String,
    /// 今、画面に入れてある書体の鍵。
    typeface_applied: String,
    /// 選んだ書体を読めなかった訳（設定に出す・別の書体を選ぶまで残る）。
    pub(crate) typeface_note: Option<String>,
    /// 選んだ書体を読めた時の名前。
    pub(crate) typeface_name: Option<String>,
    /// UD デジタル 教科書体が入っているか（無ければ設定に出さない）。
    pub(crate) ud_available: bool,
    /// 今、画面に入れてある拡大率（％）。
    zoom_applied: u32,
    /// 字を読み直した回数（試験用＝選んだ時だけ読み直すことを確かめる）。
    font_installs: u32,
    /// 既定の字の名前（本文・等幅）。
    pub(crate) font_default_names: (String, String),
    /// 選んだ字を読めた時の名前（本文・等幅）。
    pub(crate) font_chosen_names: (Option<String>, Option<String>),
    /// 選んだ字を読めなかった訳（本文・等幅）。設定画面に出す。別の字を選ぶまで残る。
    pub(crate) font_notes: (Option<String>, Option<String>),
    /// 字を選ぶ欄を開いている方。
    pub(crate) font_picker: Option<FontSlot>,
    /// 字を選ぶ欄の検索の字。
    pub(crate) font_query: String,
    /// 入っている字の一覧。
    pub(crate) font_list: FontList,
    /// 削除の確認待ちの PC（id と押した時刻＝egui の時刻・3秒で戻る）。
    pub(crate) pc_delete_armed: Option<(String, f64)>,
    /// 削除を頼まれた PC の id（bridge/core が `take_pc_removals` で取って登録から外す）。
    pc_removals: Vec<String>,
    /// PC の id → 最後につながった時刻（Unix ミリ秒）。つながっている間は毎回更新する。
    pub(crate) pc_last_connected: BTreeMap<String, i64>,
    /// 手で並べた PC の id の列（先が先・ここに無い PC は登録順で末尾）。設定の「つないでいる PC」の ↑↓ で変わり、settings.json に残る。
    pc_order: Vec<String>,
    /// 手で付けた PC の名前（id → 表示名）。サーバーの名乗りより先。
    pc_names: BTreeMap<String, String>,
    /// 名前を書き換え中の PC（id・書いている字・最初の1コマでフォーカスを当てるか）。
    pub(crate) pc_rename: Option<(String, String, bool)>,
    /// 起動した時に自分の台を探して自動で登録するか（settings.json の `auto_enroll`・既定は自分用が入・公開のビルドは切）。
    pub auto_enroll: bool,
    /// 起動の時に新しい版を聞かずに入れるか（settings.json の `auto_update`・既定は切）。
    pub auto_update: bool,
    /// この組みが自分で更新できるか（自分用のビルドの本体だけ true・`main.rs` が立てる）。設定の切り替えはこの時だけ出す。
    pub can_update: bool,
    /// 取って確かめた新しい版（状態欄に出す）と、押されたか（`main.rs` が取り出して入れ替える）。
    pub update_ready: Option<String>,
    pub(crate) update_requested: bool,
    /// 設定画面で登録を消した台の id（自動の登録では入れ直さない・settings.json の `enroll_declined`）。
    enroll_declined: Vec<String>,
    /// 入力欄のマイクのボタンが押された（main が `take_voice_request` で取って、Windows の音声入力を呼ぶ＝試験は呼ばない）。
    voice_requested: bool,
    /// 設定の「台を探す」のボタンが押された（main が `take_enroll_request` で取って探す）。
    enroll_requested: bool,
    /// 台を探している最中か（ボタンを押せなくして「探しています…」と出す）。
    pub enroll_busy: bool,
    /// 前の探しの結果の行（設定の「台の自動登録」に出す・鍵は含まない）。
    pub(crate) enroll_lines: Vec<String>,
    /// 保存先（無ければ保存しない）。
    persist: Option<Persist>,
    /// 「保存ファイルを読み込めなかった」を知らせ済み。
    told_load_blocked: bool,
    /// 最後にファイルへ書いた（または読んだ）設定。今の設定と違えば書く。
    saved: Option<Settings>,
    /// `saved` へ入れる「最後につながった時刻」（1分に1回だけ進める＝毎フレームは書かない）。
    saved_last_connected: BTreeMap<String, i64>,
    notify_flag: Arc<AtomicBool>,
    /// 添付（入力欄の上のカード・貼り付け・ドロップ・送っている間の進み）。`attach.rs`。
    pub(crate) attach: attach::AttachState,
    /// 物の塊（画像・成果物）: 中身を頼み済みの物（会話の id と oid・様子が変われば外す）・右の「物」のカードで開いている物（会話ごと・oid）・画面いっぱいに拡大している画像・開いた画像の控え。`objects.rs`。
    pub(crate) obj_asked: HashSet<(String, String)>,
    pub(crate) obj_sel: HashMap<String, String>,
    pub(crate) obj_zoom: Option<(String, String)>,
    pub(crate) obj_saved: HashMap<(String, String), PathBuf>,
    pub(crate) obj_tex: objects::TexCache,
    /// PC のターミナルの重ねた画面（開いている間だけ Some・`terminal.rs`）。打った字はここだけ（保存しない）。
    pub(crate) term: Option<terminal::TermPanel>,
    /// このコマでターミナルをもう描いた（端末は 1 つ＝枠・上下の段・外のウィンドウのうち、先に描いた 1 か所にだけ出す）。
    pub(crate) term_drawn: bool,
    /// 本人の確かめ（Windows Hello）を頼まれた（main が `take_term_verify` で取って呼ぶ＝試験は呼ばない）。中身は確かめのウィンドウに出す一言。
    term_verify: Option<String>,
}

impl UiState {
    pub fn new(selected: Option<String>) -> Self {
        Self {
            panes: Panes::new(selected),
            panes_path: None,
            panes_saved: None,
            panes_written_at: f64::NEG_INFINITY,
            cur_focused: false,
            cur_slot: None,
            screen: Default::default(),
            tab: SideTab::Files,
            drawer_w: DRAWER_W,
            drawer_kept: None,
            side_open: false,
            side_two: false,
            tab2: SIDE_TAB2,
            side_split: SIDE_SPLIT,
            left_open: true,
            list_group: ListGroup::default(),
            list_sort: ListSort::default(),
            list_stars_first: true,
            list_collapsed: Vec::new(),
            list_show_offline: false,
            list_show_archive: false,
            arch_open: false,
            list_pins: Vec::new(),
            pin_index: HashMap::new(),
            cli_all_days: 0,
            screen_idle_min: settings_store::SCREEN_IDLE_DEFAULT,
            screen_type_remote: true,
            screen_win_keys: Default::default(),
            screen_keys_told: false,
            term_theme: pc_core::screen::THEMES[0].key,
            jump_to: None,
            flash: None,
            jump_key: None,
            skin: SkinId::default(),
            skins: SkinCatalog::builtin(),
            kept_skin_key: None,
            dark: true,
            md_index: HashMap::new(),
            heights: HashMap::new(),
            flow_head: HashMap::new(),
            drawn_blocks: 0,
            head_shown: HashMap::new(),
            expanded_long: HashSet::new(),
            fold_event: None,
            copied: None,
            fwd: forward::FwdUi::default(),
            proj_ui: projects::ProjUi::default(),
            pending_link: None,
            pending_stop: None,
            drafts: HashMap::new(),
            restores: HashMap::new(),
            restored_at: None,
            ime_field: None,
            composing: false,
            ime_this_frame: false,
            actions: Vec::new(),
            notice: None,
            notice_fail_for: None,
            notice_shown: None,
            notice_open: false,
            sug_ghost_off: std::collections::HashMap::new(),
            ghost_focus_prev: std::collections::HashMap::new(),
            notes: HashMap::new(),
            ask_drafts: HashMap::new(),
            sent_cards: HashMap::new(),
            card_seen: HashMap::new(),
            last_key_at: f64::NEG_INFINITY,
            deny_open: HashSet::new(),
            deny_focus: None,
            queue_drag: None,
            focus_input: None,
            sug_why_open: HashMap::new(),
            dock_h: HashMap::new(),
            input_h: HashMap::new(),
            card_chrome: HashMap::new(),
            press_started: f64::NEG_INFINITY,
            review_foot: Default::default(),
            review: None,
            review_rect: None,
            review_focus: false,
            card_layout: HashMap::new(),
            card_seq: HashMap::new(),
            ring_numbers: HashMap::new(),
            pane_drag: None,
            alias_dialog: None,
            dock_rects: Vec::new(),
            dock_total: egui::Rect::NOTHING,
            raise_main: false,
            float_icon: None,
            settle: conversation::Settle::default(),
            reads: ReadMarks::default(),
            view_pos: HashMap::new(),
            read_path: None,
            read_written_at: f64::NEG_INFINITY,
            draft_sync: Drafts::default(),
            draft_path: None,
            slash_sel: 0,
            slash_last: String::new(),
            new_session: None,
            presets: Vec::new(),
            presets_path: None,
            pending_switch: None,
            settings_open: false,
            custom_chrome: None,
            caption: None,
            caption_redo: 0,
            touch_seen: false,
            center_w: 0.0,
            drawer_extra: 0.0,
            status_rows: 1,
            center_h: 0.0,
            side_fits: false,
            build_label: env!("CARGO_PKG_VERSION").to_owned(),
            build_full: false,
            crash_text: String::new(),
            send_key: SendKey::default(),
            input_edit_id: None,
            notify: true,
            autostart: false,
            settings_error: None,
            font_body: String::new(),
            font_mono: String::new(),
            font_size: FONT_SIZE_DEFAULT,
            size_heading: SIZE_PCT_DEFAULT,
            size_small: SIZE_PCT_DEFAULT,
            size_button: SIZE_PCT_DEFAULT,
            size_code: SIZE_PCT_DEFAULT,
            font_weight: 0,
            weight_applied: 0,
            zoom: ZOOM_DEFAULT,
            conv_width: ConvWidth::default(),
            detail_level: DetailLevel::default(),
            tool_open: HashSet::new(),
            file_open: HashMap::new(),
            fonts_applied: (String::new(), String::new()),
            lang_pref: pc_core::i18n::Pref::default(),
            lang_applied: None,
            skin_fonts: BTreeMap::new(),
            fonts_skin: None,
            welcome_open: false,
            pairing: Default::default(),
            pairing_requests: Vec::new(),
            pairing_drawn: false,
            settings_seen: None,
            typeface: String::new(),
            typeface_applied: String::new(),
            typeface_note: None,
            typeface_name: None,
            ud_available: fonts::ud_available(&fonts::font_dirs()),
            zoom_applied: ZOOM_DEFAULT,
            font_installs: 0,
            font_default_names: fonts::default_names(),
            font_chosen_names: (None, None),
            font_notes: (None, None),
            font_picker: None,
            font_query: String::new(),
            font_list: FontList::NotLoaded,
            pc_delete_armed: None,
            pc_removals: Vec::new(),
            pc_last_connected: BTreeMap::new(),
            pc_order: Vec::new(),
            pc_names: BTreeMap::new(),
            pc_rename: None,
            auto_enroll: cfg!(flavor = "own"),
            auto_update: false,
            can_update: false,
            update_ready: None,
            update_requested: false,
            enroll_declined: Vec::new(),
            voice_requested: false,
            enroll_requested: false,
            enroll_busy: false,
            enroll_lines: Vec::new(),
            persist: None,
            told_load_blocked: false,
            saved: None,
            saved_last_connected: BTreeMap::new(),
            notify_flag: Arc::new(AtomicBool::new(true)),
            attach: attach::AttachState::new(),
            obj_asked: HashSet::new(),
            obj_sel: HashMap::new(),
            obj_zoom: None,
            obj_saved: HashMap::new(),
            obj_tex: objects::TexCache::default(),
            term: None,
            term_drawn: false,
            term_verify: None,
        }
    }

    // ------------------------------------------------------------ 設定の保存と読み込み

    /// 本番: `<置き場>\settings.json` の設定を読んで反映し、以後は変えるたびに書く。
    /// Windows の起動登録（HKCU の Run）の今の状態も読む（読むだけ）。
    pub fn attach_settings(&mut self) {
        if let Some(dir) = skin_data::default_dir() {
            self.attach_skins_dir(&dir);
        }
        if let Some(path) = settings_store::default_path() {
            self.attach_settings_at(path, true);
        }
    }

    /// 足したスキンの置き場（`*.toml`）を読む。設定（`attach_settings_at`）より先に呼ぶ＝設定の鍵がここの一覧から選ばれる。
    /// 読めなかったファイルは `skins.skipped` に理由が残り（設定画面に出る）、そのファイルだけ飛ばして動く。
    pub fn attach_skins_dir(&mut self, dir: &std::path::Path) {
        self.skins = SkinCatalog::load_dir(dir);
        self.skin = self.skins.resolve(self.skin.key());
    }

    /// 保存先を決めて設定を読む（`registry` が false なら Windows のレジストリには触らない＝試験用）。
    pub fn attach_settings_at(&mut self, path: PathBuf, registry: bool) {
        let s = settings_store::load(&path);
        self.skin = self.skins.resolve(&s.skin);
        self.kept_skin_key = (self.skins.position(&SkinId::new(&s.skin)).is_none()).then(|| (s.skin.clone(), self.skin.clone()));
        self.dark = s.dark;
        self.send_key = if s.send_key == "enter" { SendKey::Enter } else { SendKey::CtrlEnter };
        self.notify = s.notify;
        self.font_body = s.font_body.clone();
        self.font_mono = s.font_mono.clone();
        self.font_size = s.font_size;
        self.size_heading = s.size_heading;
        self.size_small = s.size_small;
        self.size_button = s.size_button;
        self.size_code = s.size_code;
        self.font_weight = s.font_weight;
        self.zoom = s.zoom;
        self.conv_width = ConvWidth::from_key(&s.conv_width);
        self.detail_level = DetailLevel::from_key(&s.detail_level);
        self.pc_last_connected = s.pc_last_connected.clone();
        self.saved_last_connected = s.pc_last_connected.clone();
        self.pc_order = s.pc_order.clone();
        self.pc_names = s.pc_names.clone();
        self.left_open = s.left_open;
        self.list_group = ListGroup::from_key(&s.list_group);
        self.list_sort = ListSort::from_key(&s.list_sort);
        self.list_stars_first = s.list_stars_first;
        self.list_collapsed = s.list_collapsed.clone();
        self.list_show_offline = s.list_show_offline;
        self.list_show_archive = s.list_show_archive;
        self.list_pins = s.list_pins.clone();
        self.reindex_pins();
        self.cli_all_days = s.cli_all_days;
        self.screen_idle_min = s.screen_idle_min;
        self.screen_type_remote = s.screen_typing != settings_store::SCREEN_TYPING_LOCAL;
        self.screen_win_keys = crate::rawkeys::WinKeys::from_key(&s.screen_win_keys);
        self.screen_keys_told = s.screen_keys_told;
        self.term_theme = pc_core::screen::theme(&s.term_theme).key;
        self.lang_pref = pc_core::i18n::Pref::from_key(&s.language);
        self.typeface = s.typeface.clone();
        // スキンごとの字: 一番上の項目は今のスキンの分。読めないスキンの鍵の時は、そのスキンの控えへ回し、画面は代わりのスキンの分
        self.skin_fonts = s.skin_fonts.clone();
        let now = self.skin.key().to_owned();
        if let Some((unknown, _)) = &self.kept_skin_key {
            self.skin_fonts.insert(unknown.clone(), s.skin_font());
            if let Some(f) = self.skin_fonts.get(&now).cloned() {
                self.set_live_font(&f);
            }
        }
        self.fonts_skin = Some(now);
        self.follow_skin_fonts();
        self.auto_enroll = s.auto_enroll;
        self.auto_update = s.auto_update;
        self.enroll_declined = s.enroll_declined.clone();
        if registry {
            self.autostart = crate::autostart::is_enabled();
        }
        self.notify_flag.store(self.notify, Ordering::Relaxed);
        self.saved = Some(self.snapshot());
        let read_path = read_store::path_beside(&path);
        self.reads = ReadMarks::from_file(read_store::load(&read_path));
        self.read_path = Some(read_path);
        // 書きかけ: 前に打っていた字を入力欄へ戻す（添付の道・新しい会話の画面の字は、その会話・画面が開かれた時に戻す）
        let draft_path = draft_store::path_beside(&path);
        self.draft_sync = Drafts::from_file(draft_store::load(&draft_path));
        for (sid, text) in self.draft_sync.session_texts() {
            self.drafts.entry(sid).or_insert(text);
        }
        self.draft_path = Some(draft_path);
        // 枠の並び: 前の起動の並び（どの会話をどの枠に・境目の位置・フォーカス）を戻す。無ければ今の並びのまま
        let panes_path = pane_store::path_beside(&path);
        if let Some(f) = pane_store::load(&panes_path) {
            self.panes = Panes::from_file(&f);
            if self.panes.list.len() == 1 {
                self.drawer_w = self.panes.list[0].side_w;
            }
        }
        self.panes_saved = Some(self.panes_file());
        self.panes_path = Some(panes_path);
        // 新しい会話のプリセット
        let presets_path = preset_store::path_beside(&path);
        self.presets = preset_store::load(&presets_path);
        self.presets_path = Some(presets_path);
        self.persist = Some(Persist { path, registry });
    }

    /// panes.json に書く形（枠が 1 枚の間の右の欄の幅は `drawer_w`）。
    fn panes_file(&self) -> pane_store::PaneFile {
        let mut f = self.panes.to_file();
        if self.panes.list.len() == 1 {
            f.side_widths = vec![Some(self.drawer_kept.unwrap_or(self.drawer_w))];
        }
        f
    }

    /// 枠の並びが変わっていれば panes.json へ書く（0.5 秒に1回まで・保存先が無ければ書かない）。
    fn sync_panes(&mut self, ctx: &egui::Context) {
        let Some(path) = self.panes_path.clone() else { return };
        let cur = self.panes_file();
        if self.panes_saved.as_ref() == Some(&cur) {
            return;
        }
        let now = ctx.input(|i| i.time);
        let wait = PANES_WRITE_GAP - (now - self.panes_written_at);
        if wait > 0.0 {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
            return;
        }
        self.panes_written_at = now;
        match pane_store::save(&path, &cur) {
            Ok(()) => self.panes_saved = Some(cur),
            // 失敗しても毎フレームは書き直さない（0.5 秒後にもう一度）
            Err(e) => {
                self.settings_error = Some(tf("mod.pane_save_fail", &[("e", &(e).to_string())]));
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(PANES_WRITE_GAP));
            }
        }
    }

    /// ウィンドウを閉じる時に、まだ書いていない枠の並びを待たずに書く（アプリの終わりの `on_exit` から呼ぶ）。
    pub fn flush_panes(&mut self) {
        let Some(path) = self.panes_path.clone() else { return };
        self.panes.refresh_float_rects();
        let cur = self.panes_file();
        if self.panes_saved.as_ref() != Some(&cur) && pane_store::save(&path, &cur).is_ok() {
            self.panes_saved = Some(cur);
        }
    }

    // ------------------------------------------------------------ 書きかけの保存

    /// 今画面が持っている書きかけ（入力欄の字・付けた添付の元の道・開いている新しい会話の画面の字）。
    fn draft_live(&self) -> (draft_store::LiveSessions, draft_store::LiveForms) {
        let mut sessions = draft_store::LiveSessions::new();
        for (sid, text) in &self.drafts {
            sessions.insert(sid.clone(), (text.clone(), Vec::new()));
        }
        let (chips, sending) = self.attach.draft_sources();
        for (sid, files) in chips {
            sessions.entry(sid).or_default().1 = files;
        }
        // 添付を送っている間は、欄の字が `Sending` へ移っている（届くまでは書きかけのまま残す）
        if let Some((sid, text)) = sending {
            let e = sessions.entry(sid).or_default();
            if e.0.trim().is_empty() {
                e.0 = text;
            }
        }
        // まだ欄へ足していない戻す文も、書きかけとして残す
        for (sid, head) in &self.restores {
            let e = sessions.entry(sid.clone()).or_default();
            e.0 = join_restored(head, std::mem::take(&mut e.0));
        }
        let mut forms = draft_store::LiveForms::new();
        if let Some(f) = self.new_session.as_ref().filter(|f| !f.text.trim().is_empty()) {
            let key = match &f.from {
                Some(from) => draft_store::form_handoff_key(from),
                None => draft_store::FORM_NEW.to_owned(),
            };
            forms.insert(key, f.text.clone());
        }
        (sessions, forms)
    }

    /// 書きかけが変わっていれば、変わってから 250ms 後に drafts.json へ書く（打ち続けても 250ms ごとに最大1回・保存先が無ければ書かない）。
    fn sync_drafts(&mut self, ctx: &egui::Context) {
        let Some(path) = self.draft_path.clone() else { return };
        let now = ctx.input(|i| i.time);
        let (sessions, forms) = self.draft_live();
        self.draft_sync.update(now, unix_ms(), &sessions, &forms);
        match self.draft_sync.wait(now) {
            None => {}
            Some(w) if w > 0.0 => ctx.request_repaint_after(std::time::Duration::from_secs_f64(w)),
            Some(_) => match draft_store::save(&path, self.draft_sync.file()) {
                Ok(()) => self.draft_sync.mark_written(),
                // 失敗しても毎フレームは書き直さない（1秒後にもう一度）。字は知らせに入れない
                Err(e) => {
                    self.settings_error = Some(tf("mod.draft_save_fail", &[("e", &(e).to_string())]));
                    self.draft_sync.retry_after(now, draft_store::RETRY_SECS);
                    ctx.request_repaint_after(std::time::Duration::from_secs_f64(draft_store::RETRY_SECS));
                }
            },
        }
    }

    /// ウィンドウを閉じる時に、まだ書いていない書きかけを待たずに書く（アプリの終わりの `on_exit` から呼ぶ）。
    pub fn flush_drafts(&mut self) {
        let Some(path) = self.draft_path.clone() else { return };
        let (sessions, forms) = self.draft_live();
        self.draft_sync.update(0.0, unix_ms(), &sessions, &forms);
        if self.draft_sync.is_dirty() && draft_store::save(&path, self.draft_sync.file()).is_ok() {
            self.draft_sync.mark_written();
        }
    }

    /// その会話で、前の起動の時に付けていた添付を戻す（会話を開いて、添付を受けられる時に入力欄から呼ぶ）。無くなっていたファイルは外して知らせる。
    pub(crate) fn restore_draft_files(&mut self, sid: &str) {
        let files = self.draft_sync.take_pending_files(sid);
        if files.is_empty() {
            return;
        }
        let (found, lost): (Vec<PathBuf>, Vec<PathBuf>) = files.into_iter().map(PathBuf::from).partition(|p| p.is_file());
        if !found.is_empty() {
            self.attach_add_paths(sid, &found);
        }
        if !lost.is_empty() {
            self.refuse(tf("mod.attach_lost", &[("n", &(lost.len()).to_string())]));
        }
    }

    /// 会話の「ここまで読んだ」（無ければ None＝まだ開いていない会話）。
    pub fn read_mark(&self, sid: &str) -> Option<Mark> {
        self.reads.mark(sid)
    }

    /// 状態欄の「更新」を押した頼み（1 回だけ取れる）。
    pub fn take_update_request(&mut self) -> bool {
        std::mem::take(&mut self.update_requested)
    }

    /// 打ちかけの物があるか。ある間は、聞かずに入れる更新でもウィンドウを閉じない（`main.rs`）。
    /// 会話の入力欄と新しい会話の画面の字は、起動の時に drafts.json から戻したままなら数えない（保存してあり、また戻る）。
    /// 保存しない物（カードの一言と「その他」の欄・ターミナルの入力の行・元の道が無い添付＝貼った画像）は数える。
    pub fn has_unsent_text(&self) -> bool {
        let filled = |t: &str| !t.trim().is_empty();
        let typed = |form: bool, key: &str, t: &str| filled(t) && !self.draft_sync.is_as_loaded(form, key, t);
        let (sessions, forms) = self.draft_live();
        forms.iter().any(|(k, t)| typed(true, k, t))
            || sessions.iter().any(|(k, (t, _))| typed(false, k, t))
            || self.notes.values().any(|t| filled(t))
            || self.ask_drafts.values().flatten().any(|d| filled(&d.other))
            || self.term.as_ref().is_some_and(|t| filled(&t.input))
            || self.attach.has_unsaved_chips()
    }

    /// 今、指で操作しているか（true の間、押せる所はタッチの高さ 44・false の間はマウスの高さ 34）。
    pub fn touch_seen(&self) -> bool {
        self.touch_seen
    }

    /// 真ん中（会話）の幅（点・直近のフレーム）。右のパネルがあっても、枠の数に応じた最小幅（1枚 640・2枚以上は列の数×360）を割らない。
    pub fn center_width(&self) -> f32 {
        self.center_w
    }

    /// フォーカスの枠の会話が、一番下に付いて行く状態か（読み手が上へ動かすと false）。枠ごとの物は `pane_following`。
    pub fn following(&self) -> bool {
        self.pane_following(self.panes.focus)
    }

    /// フォーカスの枠の会話の、一番下までの距離（点）。0 なら一番下。枠ごとの物は `pane_bottom_distance`。
    pub fn bottom_distance(&self) -> f32 {
        self.pane_bottom_distance(self.panes.focus)
    }

    /// 読んだ所が変わっていれば read.json へ書く（1秒に1回まで・保存先が無ければ書かない）。
    fn sync_reads(&mut self, ctx: &egui::Context) {
        if !self.reads.is_dirty() {
            return;
        }
        let Some(path) = self.read_path.clone() else {
            self.reads.clear_dirty();
            return;
        };
        let now = ctx.input(|i| i.time);
        let wait = READ_WRITE_GAP - (now - self.read_written_at);
        if wait > 0.0 {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
            return;
        }
        self.read_written_at = now;
        match read_store::save(&path, &self.reads.snapshot()) {
            Ok(()) => self.reads.clear_dirty(),
            // 失敗しても毎フレームは書き直さない（次の1秒後にもう一度）
            Err(e) => {
                self.settings_error = Some(tf("mod.read_save_fail", &[("e", &(e).to_string())]));
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(READ_WRITE_GAP));
            }
        }
    }

    /// ウィンドウの描かれない隙間に出る地の色（eframe の既定は黒＝右端・下端に黒い筋が見える）。今のスキンの地に合わせる。
    pub fn clear_color(&self) -> [f32; 4] {
        self.skins.get(&self.skin, self.dark).bg_base.to_normalized_gamma_f32()
    }

    /// OS の帯に今当てるべき色。`applied`（前に当てた色）と同じで、ウィンドウの様式を切り替えた直後でもなければ None（何もしない）。
    /// 切り替えた直後は数コマの間、同じ色でも返す（OS がウィンドウの様式を替え終わってから当たる）。
    pub fn caption_to_apply(&mut self, applied: Option<crate::dwm::Caption>) -> Option<crate::dwm::Caption> {
        let want = self.caption?;
        if self.caption_redo > 0 {
            self.caption_redo -= 1;
            return Some(want);
        }
        (applied != Some(want)).then_some(want)
    }

    /// 帯の色の当て直しが、まだ残っているか（残っている間は次のコマを描かせる）。
    pub fn caption_pending(&self) -> bool {
        self.caption_redo > 0
    }

    /// 通知の旗（`notify_gate::GatedToaster` へ渡す）。設定の「通知」と同じ値になる。
    pub fn notify_flag(&self) -> Arc<AtomicBool> {
        self.notify_flag.clone()
    }

    /// 今の画面の字の設定（今のスキンの分）。
    fn live_font(&self) -> SkinFont {
        let mut f = SkinFont {
            typeface: self.typeface.clone(),
            font_body: self.font_body.clone(),
            font_mono: self.font_mono.clone(),
            font_weight: self.font_weight,
            font_size: self.font_size,
            size_heading: self.size_heading,
            size_small: self.size_small,
            size_button: self.size_button,
            size_code: self.size_code,
        };
        f.tidy();
        f
    }

    /// 字の設定を画面の物にする（読み直しは次の `sync_display`）。前の字の「読めなかった」知らせは消す。
    fn set_live_font(&mut self, f: &SkinFont) {
        let f = f.clone();
        (self.typeface, self.font_body, self.font_mono, self.font_weight, self.font_size) = (f.typeface, f.font_body, f.font_mono, f.font_weight, f.font_size);
        (self.size_heading, self.size_small, self.size_button, self.size_code) = (f.size_heading, f.size_small, f.size_button, f.size_code);
        self.typeface_note = None;
        self.font_notes = (None, None);
    }

    /// スキンが替わっていたら、字の設定を前のスキンの分として控え、今のスキンの分へ替える。控えの無いスキンは今の値から始める。
    fn follow_skin_fonts(&mut self) {
        let now = self.skin.key().to_owned();
        if let Some(from) = self.fonts_skin.replace(now.clone()).filter(|k| *k != now) {
            let live = self.live_font();
            self.skin_fonts.insert(from, live);
            if let Some(f) = self.skin_fonts.get(&now).cloned() {
                self.set_live_font(&f);
            }
        }
        if self.skins.entries().iter().any(|e| !self.skin_fonts.contains_key(e.id.key())) {
            let start = self.live_font();
            for e in self.skins.entries() {
                self.skin_fonts.entry(e.id.key().to_owned()).or_insert_with(|| start.clone());
            }
        }
    }

    /// 今の設定（ファイルへ書く形）。
    fn snapshot(&self) -> Settings {
        let kept = self.kept_skin_key.as_ref().filter(|(_, fallback)| *fallback == self.skin).map(|(key, _)| key);
        let live = self.live_font();
        let mut skin_fonts = self.skin_fonts.clone();
        if let Some(k) = &self.fonts_skin {
            skin_fonts.insert(k.clone(), live.clone());
        }
        // 一番上の字の項目は、書く `skin` の分（読めないスキンの鍵を書き戻す間は、そのスキンの控え）
        let top = kept.and_then(|k| skin_fonts.get(k)).cloned().unwrap_or(live);
        Settings {
            version: 2,
            skin: kept.cloned().unwrap_or_else(|| self.skin.key().to_owned()),
            dark: self.dark,
            send_key: if self.send_key == SendKey::Enter { "enter" } else { "ctrl_enter" }.to_owned(),
            notify: self.notify,
            font_body: top.font_body,
            font_mono: top.font_mono,
            font_size: top.font_size,
            size_heading: top.size_heading,
            size_small: top.size_small,
            size_button: top.size_button,
            size_code: top.size_code,
            font_weight: top.font_weight,
            zoom: self.zoom.clamp(ZOOM_MIN, ZOOM_MAX),
            conv_width: self.conv_width.key().to_owned(),
            detail_level: self.detail_level.key().to_owned(),
            pc_last_connected: self.saved_last_connected.clone(),
            pc_order: self.pc_order.clone(),
            pc_names: self.pc_names.clone(),
            left_open: self.left_open,
            auto_enroll: self.auto_enroll,
            auto_update: self.auto_update,
            enroll_declined: self.enroll_declined.clone(),
            list_group: self.list_group.key().to_owned(),
            list_sort: self.list_sort.key().to_owned(),
            list_stars_first: self.list_stars_first,
            list_collapsed: self.list_collapsed.clone(),
            list_show_offline: self.list_show_offline,
            list_show_archive: self.list_show_archive,
            list_pins: self.list_pins.clone(),
            cli_all_days: self.cli_all_days,
            screen_idle_min: self.screen_idle_min,
            screen_typing: if self.screen_type_remote { settings_store::SCREEN_TYPING_REMOTE } else { settings_store::SCREEN_TYPING_LOCAL }.to_owned(),
            screen_win_keys: self.screen_win_keys.key().to_owned(),
            screen_keys_told: self.screen_keys_told,
            term_theme: self.term_theme.to_owned(),
            language: self.lang_pref.key().to_owned(),
            typeface: top.typeface,
            skin_fonts,
        }
    }

    /// 真ん中が全面の画面（設定・新しい会話・はじめに）＝会話の枠は隠れている。
    fn full_page(&self) -> bool {
        self.settings_open || self.new_session.is_some() || self.welcome_open
    }

    // ------------------------------------------------------------ 左の一覧の分け方・並べる順・畳み

    /// 今の一覧の見方（選びそのまま。サーバーが素性を言わない間の寄せは `list_group::build_with` が `effective` でする）。
    pub fn list_view(&self) -> ListView {
        ListView { group: self.list_group, sort: self.list_sort, stars_first: self.list_stars_first }
    }

    /// その会話をピン留めしているか（PC ごとの覚え・前後の空白は無い物として比べる）。
    pub fn is_pinned(&self, pc_id: &str, lid: &str) -> bool {
        self.pin_index.get(pc_id.trim()).is_some_and(|set| set.contains(lid.trim()))
    }

    /// その会話をピン留めしているか。サーバーが覚える PC（caps `projpin`）はピン留めの群に入っているか・古いサーバーの PC はこの PC だけの覚え。
    pub fn pinned(&self, model: &Model, s: &Session) -> bool {
        match model.projects.get(&s.pc_id) {
            Some(pp) if pp.can_pin => pp.pinned(&s.id),
            _ => self.is_pinned(&s.pc_id, &s.id),
        }
    }

    /// ピン留めする・外す（サーバーが覚える PC はサーバーへ頼む）。
    pub(crate) fn set_pin(&mut self, model: &Model, s: &Session, on: bool) {
        if model.projects.get(&s.pc_id).is_some_and(|pp| pp.can_pin) {
            self.push(Action::ProjPin { session: s.id.clone(), on });
        } else if self.is_pinned(&s.pc_id, &s.id) != on {
            self.toggle_pin(&s.pc_id, &s.id, model.now_ms);
        }
    }

    /// この PC だけの覚えだったピン留めを、サーバーが覚える形（caps `projpin`）へ 1 回だけ移す: 一覧に見えている会話はサーバーへ頼み、覚えから外す
    /// （見えていない会話は残す＝見えた時に移す）。
    fn move_pins(&mut self, model: &Model) {
        if self.list_pins.is_empty() {
            return;
        }
        let ready = |pc: &str| model.projects.get(pc).is_some_and(|pp| pp.can_pin && pp.live && pp.ver.is_some());
        let go: Vec<(String, String, bool)> = model
            .sessions
            .iter()
            .filter(|s| ready(&s.pc_id) && self.is_pinned(&s.pc_id, &s.id) && model.proj_move_block(&s.id).is_none())
            .map(|s| (s.pc_id.clone(), s.id.clone(), model.projects[&s.pc_id].pinned(&s.id)))
            .collect();
        for (pc, lid, done) in go {
            self.list_pins.retain(|p| !(p.pc == pc.trim() && p.lid == lid.trim()));
            if !done {
                self.actions.push(Action::ProjPin { session: lid, on: true }); // 帯は出さない（利用者が押した物ではない）
            }
            self.reindex_pins();
        }
    }

    /// `list_pins` から引き（`pin_index`）を作り直す。
    fn reindex_pins(&mut self) {
        let mut idx: HashMap<String, HashSet<String>> = HashMap::new();
        for p in &self.list_pins {
            idx.entry(p.pc.clone()).or_default().insert(p.lid.clone());
        }
        self.pin_index = idx;
    }

    /// ピン留めの入り切り（settings.json に残る）。付ける時は `now_ms` を「最後に見えた時刻」にする（時計が分からない `now_ms <= 0` では付けない）。
    /// 覚えの上限は PC ごと（`LIST_PINS_MAX`）・越えたら「最後に見えた時刻」が一番古い物から忘れる。
    pub(crate) fn toggle_pin(&mut self, pc_id: &str, lid: &str, now_ms: i64) {
        let (pc, lid) = (pc_id.trim(), lid.trim());
        if let Some(i) = self.list_pins.iter().position(|p| p.pc == pc && p.lid == lid) {
            self.list_pins.remove(i);
        } else {
            if now_ms <= 0 || pc.is_empty() || lid.is_empty() {
                return;
            }
            self.list_pins.push(settings_store::ListPin { pc: pc.to_owned(), lid: lid.to_owned(), seen: now_ms });
            self.list_pins = settings_store::clean_pins(std::mem::take(&mut self.list_pins), now_ms);
        }
        self.reindex_pins();
    }

    /// ピン留めを今の一覧と合わせる: 一覧に見える会話は「最後に見えた時刻」を 1 日に 1 回まで新しくし（時計が戻って未来になっていたら今に直す）、
    /// 90 日見えない会話のピンは捨てる。捨てるのは「その PC がつながっていて、その PC から一覧を 1 度は受け取った」時と、
    /// 「設定の PC の一覧から消えた PC」の分だけ（つながっていない PC・まだ一覧を受け取っていない PC の分は捨てない＝一覧が空に見えるだけで消さない）。
    fn sync_pins(&mut self, model: &Model) {
        if model.now_ms <= 0 || self.list_pins.is_empty() || model.pcs.is_empty() {
            return;
        }
        let now = model.now_ms;
        // 今の一覧に見えているピン（PC → 会話の id）。ピンの数ではなく一覧の本数だけ引く
        let mut visible: HashSet<(&str, &str)> = HashSet::new();
        for s in &model.sessions {
            if self.is_pinned(&s.pc_id, &s.id) {
                visible.insert((s.pc_id.as_str(), s.id.as_str()));
            }
        }
        let before = self.list_pins.len();
        self.list_pins.retain_mut(|p| {
            if p.seen > now {
                p.seen = now; // 時計が戻った（未来の時刻は今に直す）
            }
            if visible.contains(&(p.pc.as_str(), p.lid.as_str())) {
                if now.saturating_sub(p.seen) >= PIN_SEEN_WRITE_MS {
                    p.seen = now;
                }
                return true;
            }
            let age = now.saturating_sub(p.seen);
            let judged = match model.pcs.iter().find(|x| x.id == p.pc) {
                Some(pc) => pc.link == PcLink::Connected && model.listed_pcs.contains(&p.pc),
                None => true, // 設定の PC の一覧から消えた PC
            };
            !(judged && age > settings_store::LIST_PIN_KEEP_MS)
        });
        if self.list_pins.len() != before {
            self.reindex_pins();
        }
    }

    /// 一覧に出す会話か（動いている・ピン留め・今どこかの枠で開いている・「オフラインを表示」を入れている）。
    /// 開いている会話は会話の id（サーバーの local_id）だけで照らす: 枠（`panes`）・選び・会話の中身（`Model::details`）が全部 id だけで会話を引く作りで、
    /// 枠は PC を持たない（local_id は PC をまたいで重ならない前提）。PC を足して照らすなら、枠・中身の鍵を (PC, id) にする大きな直しが先に要る。
    /// **アーカイブした会話は、ピン留めしていても出さない**（ピンは残る＝戻すと出る）。ただし今開いている会話は、開いている間は出し、離れたら隠れる（オフラインと同じ）。
    pub(crate) fn list_shows(&self, model: &Model, s: &Session) -> bool {
        let open = self.selected() == Some(s.id.as_str()) || self.panes_index_of(&s.id).is_some() || self.panes.float_of(&s.id).is_some();
        if model.is_archived(s) {
            return open;
        }
        list_group::shown(s, self.list_show_offline, self.pinned(model, s), open)
    }

    /// 群を畳んでいるか。
    pub fn list_group_collapsed(&self, key: &str) -> bool {
        self.list_collapsed.iter().any(|k| k == key)
    }

    /// 群の畳みを入れ替える（settings.json に残る）。覚えには上限があり、越えたら古い物から忘れる。
    pub(crate) fn toggle_list_group(&mut self, key: &str) {
        if let Some(i) = self.list_collapsed.iter().position(|k| k == key) {
            self.list_collapsed.remove(i);
        } else {
            self.list_collapsed.push(key.to_owned());
            let over = self.list_collapsed.len().saturating_sub(settings_store::LIST_COLLAPSED_MAX);
            self.list_collapsed.drain(..over);
        }
    }

    /// 会話の流れの中の物のカードを押した（右の「物」の一覧から選んだ時も）: 右のパネルを開いて「ファイル」のカードに切り替え、その物を大きく出す。
    pub(crate) fn open_object(&mut self, sid: &str, oid: &str) {
        self.obj_sel.insert(sid.to_owned(), oid.to_owned());
        // 上下に分けて下の段が「ファイル」なら、そこで見せる（上の段は替えない）
        if !(self.side_two && self.tab2 == SideTab::Docs) {
            self.tab = SideTab::Docs;
        }
        self.side_open = true;
    }

    /// 右のパネルの「物」から、その会話の流れを物の塊の所へ動かす頼みを出す（会話を開いて見せる・見せている間は次の描きで動く）。
    pub(crate) fn jump_to_block(&mut self, sid: &str, seq: u64) {
        self.jump_to = Some(conversation::JumpReq { sid: sid.to_owned(), seq, delta: -conversation::UNREAD_CONTEXT, flash: false });
    }

    /// 目次・「↑ ↓」・「次の未読へ」から、その会話の流れを塊が一番上に来る所へ動かし、その塊を少し光らせる頼みを出す。
    pub(crate) fn jump_to_top(&mut self, sid: &str, seq: u64) {
        self.jump_to = Some(conversation::JumpReq { sid: sid.to_owned(), seq, delta: -conversation::JUMP_GAP, flash: true });
    }

    // ------------------------------------------------------------ 表示（字の種類・字の大きさ・拡大率）

    /// 今の字の大きさ（本文・見出し・小さい字・ボタンの字・コード）。
    pub fn text_sizes(&self) -> TextSizes {
        let p = |v: u32| v.clamp(SIZE_PCT_MIN, SIZE_PCT_MAX);
        TextSizes::from_scales(self.font_size, TextScales { heading: p(self.size_heading), small: p(self.size_small), button: p(self.size_button), code: p(self.size_code) })
    }

    /// 字の大きさのスライドを全部、元（100％）へ戻す。
    pub fn reset_text_sizes(&mut self) {
        self.font_size = FONT_SIZE_DEFAULT;
        (self.size_heading, self.size_small, self.size_button, self.size_code) = (SIZE_PCT_DEFAULT, SIZE_PCT_DEFAULT, SIZE_PCT_DEFAULT, SIZE_PCT_DEFAULT);
    }

    /// 字を、今の設定（`font_body`・`font_mono`）で入れ直す。本番は起動の時に1回（設定を読んだ後）。
    /// 以後は、字の鍵が変わった時だけ（毎フレームの `sync_display`）。読めない字は既定へ戻し、訳を `font_notes` に残す。
    pub fn install_fonts(&mut self, ctx: &egui::Context) {
        let face_dir = self.face_dir();
        let l = fonts::install_full(ctx, &fonts::font_dirs(), &self.font_body, &self.font_mono, &fonts::Typeface::from_key(&self.typeface), face_dir.as_deref(), crate::weight::bold_face(self.font_weight));
        self.weight_applied = self.font_weight;
        self.font_installs += 1;
        self.font_default_names = (l.default_body, l.default_mono);
        self.font_chosen_names = (l.body_name, l.mono_name);
        if let Some(why) = l.body_error {
            self.font_body.clear();
            self.font_notes.0 = Some(tf("mod.font_body_fail", &[("why", &(why).to_string())]));
        }
        if let Some(why) = l.mono_error {
            self.font_mono.clear();
            self.font_notes.1 = Some(tf("mod.font_mono_fail", &[("why", &(why).to_string())]));
        }
        self.typeface_name = l.typeface_name;
        if let Some(why) = l.typeface_error {
            self.typeface.clear();
            self.typeface_note = Some(tf("face.file_bad", &[("why", &why)]));
        }
        self.fonts_applied = (self.font_body.clone(), self.font_mono.clone());
        self.typeface_applied = self.typeface.clone();
        ctx.request_repaint();
    }

    /// 試験用: 選んだ書体を読めた時の名前。
    pub fn typeface_name_for_test(&self) -> Option<String> {
        self.typeface_name.clone()
    }

    /// 試験用: UD デジタル 教科書体が入っているかを決める（本番は起動の時に Windows の字の置き場を見て決める）。
    pub fn set_ud_available_for_test(&mut self, on: bool) {
        self.ud_available = on;
    }

    /// 選んだ書体のファイルを写す置き場（設定の保存先の隣の `fonts`）。保存先が無ければ None。
    pub(crate) fn face_dir(&self) -> Option<PathBuf> {
        self.persist.as_ref().and_then(|p| p.path.parent()).map(|d| d.join("fonts"))
    }

    /// 書体を選ぶ（鍵は `fonts::Typeface::key`）。読み直しは次の1コマ。前の「読めなかった」知らせは消す。
    pub fn pick_typeface(&mut self, key: &str) {
        self.typeface = key.to_owned();
        self.typeface_note = None;
    }

    /// 選んだ書体のファイルを置き場へ写して、その書体にする。写せなければ訳を出して今の書体のまま。
    pub fn set_typeface_file(&mut self, src: &std::path::Path) {
        let Some(dir) = self.face_dir() else {
            self.typeface_note = Some(tf("face.file_copy_fail", &[("why", t("face.err_no_dir"))]));
            return;
        };
        match fonts::import_face_file(src, &dir) {
            Ok(name) => self.pick_typeface(&fonts::Typeface::File(name).key()),
            Err(why) => self.typeface_note = Some(tf("face.file_copy_fail", &[("why", &why)])),
        }
    }

    /// 字を読み直した回数（試験用）。
    pub fn font_installs(&self) -> u32 {
        self.font_installs
    }

    /// 字を選ぶ（空の鍵は既定へ戻す）。その字の「読めなかった」知らせは消す。読み直しは次の1コマ。
    pub(crate) fn pick_font(&mut self, slot: FontSlot, key: &str) {
        match slot {
            FontSlot::Body => {
                self.font_body = key.to_owned();
                self.font_notes.0 = None;
            }
            FontSlot::Mono => {
                self.font_mono = key.to_owned();
                self.font_notes.1 = None;
            }
        }
    }

    /// 設定画面に出す、今の字の名前（選んだ字を読めていればその名前・無ければ「既定（…）」）。
    pub(crate) fn font_label(&self, slot: FontSlot) -> String {
        let (key, chosen, default) = match slot {
            FontSlot::Body => (&self.font_body, &self.font_chosen_names.0, &self.font_default_names.0),
            FontSlot::Mono => (&self.font_mono, &self.font_chosen_names.1, &self.font_default_names.1),
        };
        match (key.is_empty(), chosen) {
            (false, Some(name)) => name.clone(),
            (false, None) => key.clone(), // 読み直しを待っている間
            (true, _) => tf("mod.font_default", &[("default", &(default).to_string())]),
        }
    }

    /// 入っている字の一覧を、まだ数えていなければ裏で数え始める（初めて字を選ぶ欄を開いた時だけ）。
    pub(crate) fn start_font_list(&mut self, ctx: &egui::Context) {
        if !matches!(self.font_list, FontList::NotLoaded) {
            return;
        }
        let slot = Arc::new(Mutex::new(None));
        let (out, ctx) = (slot.clone(), ctx.clone());
        std::thread::spawn(move || {
            let v = fonts::list_installed();
            if let Ok(mut g) = out.lock() {
                *g = Some(v);
            }
            ctx.request_repaint();
        });
        self.font_list = FontList::Loading(slot);
    }

    /// 字の一覧を直に渡す（試験・別の台の置き場を使う時）。
    pub fn set_font_list(&mut self, list: Vec<FontEntry>) {
        self.font_list = FontList::Ready(list);
    }

    /// 裏で数えていた一覧ができていれば受け取る。
    pub(crate) fn poll_font_list(&mut self) {
        if let FontList::Loading(slot) = &self.font_list {
            let done = slot.lock().ok().and_then(|mut g| g.take());
            if let Some(v) = done {
                self.font_list = FontList::Ready(v);
            }
        }
    }

    /// 毎フレームの始めに呼ぶ: 拡大のキー（Ctrl＋＋／＋−／＋0）を受け・拡大率と字を画面へ合わせる。
    /// 字を読み直すのは、字の鍵が変わった時だけ。拡大率は egui の `zoom_factor`（Windows の表示の倍率とは掛け合わさる）。
    fn sync_display(&mut self, ctx: &egui::Context) {
        // egui の組み込みの拡大のキーは 0.1 ずつで設定に残らない。段で動かして保存するため、こちらで受ける
        if ctx.options(|o| o.zoom_with_keyboard) {
            ctx.options_mut(|o| o.zoom_with_keyboard = false);
        }
        self.follow_skin_fonts(); // スキンが替わっていれば、字の設定もそのスキンの物へ（下で読み直す）
        use egui::gui_zoom::kb_shortcuts::{ZOOM_IN, ZOOM_IN_SECONDARY, ZOOM_OUT, ZOOM_RESET};
        let (reset, zin, zout) = ctx.input_mut(|i| (i.consume_shortcut(&ZOOM_RESET), i.consume_shortcut(&ZOOM_IN) | i.consume_shortcut(&ZOOM_IN_SECONDARY), i.consume_shortcut(&ZOOM_OUT)));
        if reset {
            self.zoom = ZOOM_DEFAULT;
        } else if zin {
            self.zoom = zoom_step(self.zoom, true);
        } else if zout {
            self.zoom = zoom_step(self.zoom, false);
        }
        self.zoom = self.zoom.clamp(ZOOM_MIN, ZOOM_MAX);
        self.font_size = self.font_size.clamp(FONT_SIZE_MIN, FONT_SIZE_MAX);
        if self.zoom != self.zoom_applied {
            ctx.set_zoom_factor(self.zoom as f32 / 100.0);
            self.zoom_applied = self.zoom;
        }
        self.poll_font_list();
        // 言葉: 選びが変わったら全体の旗へ入れて、全部の画面を描き直す
        if self.lang_applied != Some(self.lang_pref) {
            pc_core::i18n::set_pref(self.lang_pref);
            self.lang_applied = Some(self.lang_pref);
            ctx.request_repaint();
        }
        if (self.font_body.as_str(), self.font_mono.as_str(), self.typeface.as_str(), crate::weight::bold_face(self.font_weight)) != (self.fonts_applied.0.as_str(), self.fonts_applied.1.as_str(), self.typeface_applied.as_str(), crate::weight::bold_face(self.weight_applied)) {
            self.install_fonts(ctx);
        }
    }

    /// 毎フレームの終わりに呼ぶ: つながっている PC の時刻を控え・通知の旗を合わせ・設定が変わっていればファイルへ書く。
    /// 保存ファイルが読めず、この起動の間の保存を止めた時は、帯で 1 回知らせる（押して消すまで残る）。
    fn tell_load_blocked(&mut self) {
        let dir = self.persist.as_ref().and_then(|p| p.path.parent());
        if !self.told_load_blocked && dir.is_some_and(crate::bad_file::blocked_in) {
            self.told_load_blocked = true;
            self.refuse(t("mod.load_blocked").to_owned());
        }
    }

    fn sync_settings(&mut self, model: &Model) {
        if model.now_ms > 0 {
            for pc in model.pcs.iter().filter(|p| p.link == PcLink::Connected) {
                self.pc_last_connected.insert(pc.id.clone(), model.now_ms);
                let due = self.saved_last_connected.get(&pc.id).is_none_or(|t| model.now_ms - *t >= LAST_CONNECTED_WRITE_MS);
                if due {
                    self.saved_last_connected.insert(pc.id.clone(), model.now_ms);
                }
            }
        }
        self.move_pins(model);
        self.sync_pins(model);
        self.notify_flag.store(self.notify, Ordering::Relaxed);
        self.follow_skin_fonts(); // このコマでスキンが選ばれた＝書く前に字の設定も替える
        // 別のスキンを選んだら、読めなかった鍵はもう書き戻さない
        if self.kept_skin_key.as_ref().is_some_and(|(_, fallback)| *fallback != self.skin) {
            self.kept_skin_key = None;
        }
        let Some(p) = &self.persist else { return };
        let cur = self.snapshot();
        if self.saved.as_ref() == Some(&cur) {
            return;
        }
        // 失敗しても毎フレーム書き直さない（知らせを出して、次に設定が変わった時にもう一度）
        match settings_store::save(&p.path, &cur) {
            Ok(()) => self.settings_error = None,
            Err(e) => self.settings_error = Some(tf("mod.settings_save_fail", &[("e", &(e).to_string())])),
        }
        self.saved = Some(cur);
    }

    /// 「Windows の起動で立ち上げる」を入り切りする（本物のレジストリを書くのは、設定画面のスイッチを押したこの時だけ）。
    pub(crate) fn set_autostart(&mut self, on: bool) {
        if self.persist.as_ref().is_some_and(|p| p.registry) {
            match crate::autostart::set(on) {
                Ok(()) => {
                    self.autostart = on;
                    self.settings_error = None;
                }
                Err(e) => self.settings_error = Some(tf("mod.autostart_fail", &[("e", &(e).to_string())])),
            }
        } else {
            self.autostart = on;
        }
    }

    // ------------------------------------------------------------ PC の並びと名前（手で変えた物がサーバーの並び・名乗りより先）

    /// 画面に出す PC の並び: 手で並べた物が先（その順）・並びに無い PC（新しく足した PC）はサーバーの登録順で末尾。消えた PC の id は飛ばす。
    /// ステータスバー・新しい会話の PC 選び・設定の「つないでいる PC」・一覧の訳の字は、全部これの順・名前を使う。
    pub fn ordered_pcs<'a>(&self, model: &'a Model) -> Vec<&'a Pc> {
        let mut out: Vec<&Pc> = self.pc_order.iter().filter_map(|id| model.pc(id)).collect();
        out.extend(model.pcs.iter().filter(|p| !self.pc_order.contains(&p.id)));
        out
    }

    /// PC の画面に出す名前: 手で付けた名前が先・無ければサーバーの名乗り・PC が無ければ id そのまま。
    pub fn pc_label(&self, model: &Model, id: &str) -> String {
        self.pc_names.get(id).cloned().unwrap_or_else(|| model.pc_name(id).to_owned())
    }

    /// 手で付けた名前があるか（設定の「名前を戻す」を出すかどうか）。
    pub fn pc_has_own_name(&self, id: &str) -> bool {
        self.pc_names.contains_key(id)
    }

    /// PC を並びの中で1つ上（`up`）か下へ動かす。端は何もしない。今の並び（登録順を含む）をそのまま並びとして持つ＝以後、新しく足した PC は末尾に付く。
    pub fn move_pc(&mut self, model: &Model, id: &str, up: bool) {
        let mut ids: Vec<String> = self.ordered_pcs(model).iter().map(|p| p.id.clone()).collect();
        let Some(i) = ids.iter().position(|p| p == id) else { return };
        let j = if up { i.checked_sub(1) } else { (i + 1 < ids.len()).then_some(i + 1) };
        let Some(j) = j else { return };
        ids.swap(i, j);
        self.pc_order = ids;
    }

    /// PC の名前を手で付ける。空（前後の空白を除いて）なら手で付けた名前をやめてサーバーの名乗りに戻す。
    pub fn rename_pc(&mut self, id: &str, name: &str) {
        match settings_store::clean_pc_name(name) {
            Some(n) => {
                self.pc_names.insert(id.to_owned(), n);
            }
            None => {
                self.pc_names.remove(id);
            }
        }
    }

    /// 設定の「アプリ情報」の「バージョン」に出す字。既定は版だけ（試験の写真が組む日で変わらないように）。本物の起動（`main.rs`）が `build_label()`（版・組んだ日時・git の短い番号）を入れる。
    pub fn set_build_label(&mut self, label: String) {
        self.build_label = label;
    }

    /// 本物の起動が呼ぶ: 設定の「バージョン」を `build_label()`（言葉に合わせて出す時に組む）にする。
    pub fn set_build_full(&mut self) {
        self.build_full = true;
    }

    /// 設定の「バージョン」に出す字。
    pub(crate) fn build_text(&self) -> String {
        if self.build_full { build_label() } else { self.build_label.clone() }
    }

    /// 設定の保存先の字（アプリ情報に出す）。
    pub fn settings_path_text(&self) -> String {
        match &self.persist {
            Some(p) => p.path.display().to_string(),
            None => t("settings.no_save").to_owned(),
        }
    }

    /// 「つないでいる PC」の登録の削除を頼む（確かめた後）。実際に登録から外すのは bridge/core（`take_pc_removals`）。
    pub fn request_pc_removal(&mut self, id: &str, name: &str) {
        // 消した PC は並びと手で付けた名前からも消す（同じ id でまた登録された時に古い名前が付かない）
        self.pc_order.retain(|p| p != id);
        self.pc_names.remove(id);
        if self.pc_rename.as_ref().is_some_and(|(p, _, _)| p == id) {
            self.pc_rename = None;
        }
        // 消した台は、自動の登録で入れ直さない（「台を探す」のボタンだけが入れ直す）
        if !self.enroll_declined.iter().any(|d| d == id) {
            self.enroll_declined.push(id.to_owned());
        }
        self.pc_removals.push(id.to_owned());
        self.pc_delete_armed = None;
        self.notice = Some(tf("mod.pc_removal", &[("name", &(name).to_string())]));
    }

    /// 消した台の id（自動の登録が飛ばす台）。
    pub fn enroll_declined(&self) -> Vec<String> {
        self.enroll_declined.clone()
    }

    /// 入れ直した台を「消した台」の覚えから外す（「台を探す」のボタンで登録し直した時）。
    pub fn enroll_forgive(&mut self, ids: &[String]) {
        self.enroll_declined.retain(|d| !ids.contains(d));
    }

    /// 「連携」の欄の頼みを積む。
    pub(crate) fn request_pairing(&mut self, r: crate::pairing::Request) {
        self.pairing_requests.push(r);
    }

    /// 積まれた頼みを取り出す。
    pub fn take_pairing_requests(&mut self) -> Vec<crate::pairing::Request> {
        std::mem::take(&mut self.pairing_requests)
    }

    /// 前のコマで「連携」の欄を描いたか。
    pub fn pairing_shown(&self) -> bool {
        self.pairing_drawn
    }

    /// 設定の「台を探す」のボタンを押した事にする。
    pub fn request_enroll(&mut self) {
        self.enroll_requested = true;
    }

    /// マイクのボタンが押されていたら true（取り出して下ろす）。
    pub fn take_voice_request(&mut self) -> bool {
        std::mem::take(&mut self.voice_requested)
    }

    /// マイクのボタンを押した事にする（入力欄にフォーカスを置く頼みと一緒に）。
    pub(crate) fn request_voice(&mut self) {
        self.voice_requested = true;
    }

    /// ボタンが押されていたら true（取り出して下ろす）。
    pub fn take_enroll_request(&mut self) -> bool {
        std::mem::take(&mut self.enroll_requested)
    }

    /// 台を探している最中か・前の結果の行を、設定画面に渡す（`lines` が None なら前の行を残す）。
    pub fn set_enroll_status(&mut self, busy: bool, lines: Option<Vec<String>>) {
        self.enroll_busy = busy;
        if let Some(l) = lines {
            self.enroll_lines = l;
        }
    }

    /// 削除の確認待ちの PC の id（設定画面で「登録を削除」を1回押した後・3秒で戻る）。
    pub fn pc_delete_pending(&self) -> Option<&str> {
        self.pc_delete_armed.as_ref().map(|(id, _)| id.as_str())
    }

    /// 削除を頼まれた PC の id を全部取り出す（bridge/core が毎フレーム呼ぶ）。
    pub fn take_pc_removals(&mut self) -> Vec<String> {
        std::mem::take(&mut self.pc_removals)
    }

    /// プリセットを足す（同じ物があれば先頭へ寄せるだけ・上限を越えたら古い物から捨てる）。書けなければ設定画面に訳が出る。
    pub(crate) fn add_preset(&mut self, p: Preset) {
        self.presets.retain(|x| *x != p);
        self.presets.insert(0, p);
        self.presets.truncate(preset_store::MAX_PRESETS);
        self.save_presets();
    }

    /// プリセットを消す。
    pub(crate) fn remove_preset(&mut self, i: usize) {
        if i < self.presets.len() {
            self.presets.remove(i);
            self.save_presets();
        }
    }

    fn save_presets(&mut self) {
        if let Some(path) = &self.presets_path {
            if let Err(e) = preset_store::save(path, &self.presets) {
                self.settings_error = Some(tf("mod.preset_save_fail", &[("e", &(e).to_string())]));
            }
        }
    }

    /// 並んだ文の「直す」: その文を入力欄へ戻して（入力欄に書きかけがあれば、その前に足す）並びから外し、入力欄にフォーカスを当てる。
    pub(crate) fn edit_queued(&mut self, sid: &str, index: usize, text: String) {
        let d = self.drafts.entry(sid.to_owned()).or_default();
        *d = if d.trim().is_empty() { text.clone() } else { format!("{text}\n{d}") };
        self.focus_input = Some(sid.to_owned());
        self.actions.push(Action::QueueRemove { session: sid.to_owned(), index, text });
        self.notice = Some(t("mod.queue_back").to_owned());
    }

    /// 「今すぐ送信」が作業を止めて送る会話だった（`Effect::StopAsk`）＝確かめの帯を出す（`id`＝預かりの番号・`text`＝その文）。
    pub(crate) fn ask_stop_send(&mut self, sid: &str, id: String, text: &str) {
        let head: String = text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(40).collect();
        self.pending_stop = Some((sid.to_owned(), id, head));
    }

    /// 打った文・預かった文を入力欄へ戻す（送れなかった時・`Effect::Restore`）。戻す道はここ 1 本: いったん控えて、欄を描く時に足す
    /// （`input::take_restore`・欄の字を直に書き換えると、変換中の字の位置がずれる）。
    pub fn restore_draft(&mut self, sid: &str, text: String) {
        let head = self.restores.entry(sid.to_owned()).or_default();
        *head = join_restored(&text, std::mem::take(head));
    }

    /// その会話の入力欄の字（まだ欄へ足していない戻す文も入れた物）。
    pub fn draft_text(&self, sid: &str) -> String {
        let draft = self.drafts.get(sid).cloned().unwrap_or_default();
        match self.restores.get(sid) {
            Some(head) => join_restored(head, draft),
            None => draft,
        }
    }

    /// 始まらなかった新しい会話・引き継ぎ（`from`＝元の会話）の最初の文を残す（`Effect::KeepNew`）。同じ画面が空のまま開いていればその欄へ、
    /// そうでなければ次に開いた時に入る（drafts.json にも残る）。画面は勝手に開かない。
    pub(crate) fn keep_new_text(&mut self, from: Option<&str>, text: String) {
        if let Some(f) = self.new_session.as_mut().filter(|f| f.from.as_deref() == from && f.text.trim().is_empty()) {
            f.text = text;
            return;
        }
        let key = from.map(draft_store::form_handoff_key).unwrap_or_else(|| draft_store::FORM_NEW.to_owned());
        self.draft_sync.put_pending_form(key, text);
    }

    /// 頼みを1つ積む（画面の下のバーに「送った: …」も出す）。
    /// 送った物が会話の流れ・並んだ文に出る頼み（文を送る・後で送る・答える）は帯に出さない（吹き出しと重なる）。失敗の時だけ、bridge の訳が帯に出る。
    pub fn push(&mut self, action: Action) {
        self.notice = if action.shows_in_flow() { None } else { Some(action.describe()) };
        self.notice_shown = None; // 同じ字でも出し直す
        self.actions.push(action);
    }

    /// 画面が出す「できません」の知らせ（断り・失敗）。状態欄で失敗の色になり、押すまで残る。
    pub fn refuse(&mut self, text: impl Into<String>) {
        let text = text.into();
        self.notice_fail_for = Some(text.clone());
        self.notice = Some(text);
    }

    /// 積んだ頼みを全部取り出す（core が毎フレーム呼ぶ）。
    pub fn take_actions(&mut self) -> Vec<Action> {
        std::mem::take(&mut self.actions)
    }

    /// まだ取られていない頼みの数。
    pub fn pending_actions(&self) -> usize {
        self.actions.len()
    }

    /// 新しい会話の画面に、書きかけの文があるか（あれば、黙って閉じたり作り直したりしない）。
    fn form_dirty(&self) -> bool {
        self.new_session.as_ref().is_some_and(|f| !f.text.trim().is_empty())
    }

    /// フォーカスの枠に出す会話を替える（新しい会話の画面は閉じる・別の枠に開いている会話なら、その枠へフォーカスが移る）。書きかけの文がある時は、閉じる前に聞く（`pending_switch`）。
    pub fn select(&mut self, id: String) {
        if self.form_dirty() {
            self.pending_switch = Some(Switch::Select(id));
            return;
        }
        self.select_now(id);
    }

    fn select_now(&mut self, id: String) {
        self.welcome_open = false;
        self.panes.open(id);
        self.new_session = None;
        self.pending_switch = None;
    }

    /// 「新しい会話」の画面を開く。もう開いている新しい会話の画面（引き継ぎでない物）はそのまま（押し直しで書いた字が消えない）。
    pub fn open_new_session(&mut self, model: &Model) {
        self.welcome_open = false;
        match &self.new_session {
            Some(f) if f.from.is_none() => return,
            Some(_) if self.form_dirty() => {
                self.pending_switch = Some(Switch::NewBlank);
                return;
            }
            _ => {}
        }
        self.pending_switch = None;
        let mut f = NewSessionForm::blank(model);
        // 最初の PC は、手で並べた並びの先頭（つながっている物が先・無ければ先頭）
        let order = self.ordered_pcs(model);
        if let Some(p) = order.iter().find(|p| p.link == PcLink::Connected).or(order.first()) {
            f.pc_id = p.id.clone();
        }
        // 前の起動で書きかけだった字があれば戻す
        if let Some(text) = self.draft_sync.take_pending_form(draft_store::FORM_NEW) {
            f.text = text;
        }
        // ファイルを付けて始めようとして置けなかった時の文（`attach_finished` が戻した物・サーバー）
        if f.text.trim().is_empty() {
            if let Some(text) = self.drafts.remove(NEW_ATTACH_KEY) {
                f.text = text;
            }
        }
        self.new_session = Some(f);
    }

    /// 引き継ぎの新しい会話の画面を開く（`from` は引き継ぐ元の会話 id）。書きかけの文がある画面が開いていれば、替える前に聞く。
    pub fn open_handoff(&mut self, model: &Model, from: &str, draft: &HandoffDraft) {
        if self.form_dirty() {
            self.pending_switch = Some(Switch::Handoff(from.to_owned(), draft.clone()));
            return;
        }
        self.pending_switch = None;
        let mut f = NewSessionForm::from_handoff(model, from, draft);
        if let Some(text) = self.draft_sync.take_pending_form(&draft_store::form_handoff_key(from)) {
            f.text = text;
        }
        self.new_session = Some(f);
    }

    /// 止めておいた切り替えに答える（`go` が true なら書きかけを捨てて移る・false なら戻って続ける）。
    pub(crate) fn resolve_switch(&mut self, model: &Model, go: bool) {
        let Some(sw) = self.pending_switch.take() else { return };
        if !go {
            return;
        }
        self.new_session = None;
        match sw {
            Switch::Select(id) => self.select_now(id),
            Switch::OpenNew(id) => self.open_in_new_pane_now(id),
            Switch::NewBlank => self.open_new_session(model),
            Switch::Handoff(from, d) => self.open_handoff(model, &from, &d),
        }
    }
}

/// 書きかけの文がある新しい会話の画面から移ろうとして、止めた切り替え。
#[derive(Clone, Debug)]
pub(crate) enum Switch {
    /// 別の会話を選んだ。
    Select(String),
    /// 別の会話を、新しい枠に開こうとした（Ctrl＋クリック）。
    OpenNew(String),
    /// 「新しい会話」を押し直した（今の画面が引き継ぎの時）。
    NewBlank,
    /// 別の引き継ぎを開こうとした。
    Handoff(String, HandoffDraft),
}

/// 右のサイドバーのタブ（並びは 変わったファイル・ターミナル・ファイル・タスク・詳細＝・Claude のデスクトップアプリと Codex アプリに倣う）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SideTab {
    /// 変わったファイル（先頭・既定で開く・会話を選んでいる間はいつも出す）。
    Files,
    /// PC のターミナル（自分で打つ・使える PC がある間だけ・`terminal.rs`）。
    Shell,
    /// 命令の記録（AI が走らせた命令と結果・読むだけ）。
    Terminal,
    /// ファイル: 文書（Markdown）と添付ファイル（その会話の物の塊）を見出しで分けて 1 つに。
    Docs,
    Tasks,
    /// 目次: 会話の飛び先（自分の発言・返事の区切り線）の一覧。押すと流れのその塊へ移る（自分の発言が 1 つでもある会話だけ）。
    Toc,
    /// 詳細: この会話（PC・AI・モデル・強さ・作業フォルダ・作った時刻）・コンテキスト・アカウントの枠のカードを縦に並べる。
    Details,
    /// 画面共有: 今の会話の PC の画面を映す（見るだけ・`screen.rs`・会話を選んでいる間はいつも出す）。
    Screen,
}

impl SideTab {
    pub const ALL: [SideTab; 8] = [SideTab::Files, SideTab::Shell, SideTab::Terminal, SideTab::Docs, SideTab::Tasks, SideTab::Toc, SideTab::Details, SideTab::Screen];
    pub fn label(self) -> &'static str {
        match self {
            SideTab::Files => t("tab.files"),
            SideTab::Shell => t("tab.shell"),
            SideTab::Terminal => t("tab.terminal"),
            SideTab::Docs => t("tab.docs"),
            SideTab::Tasks => t("tab.tasks"),
            SideTab::Toc => t("tab.toc"),
            SideTab::Details => t("tab.details"),
            SideTab::Screen => t("tab.screen"),
        }
    }

    /// 今の会話で出すカード。変わったファイルは会話を選んでいる間いつも・ターミナル・ファイル・タスクは中身がある時だけ・詳細はいつも。`detail` はその会話の中身（まだ読み込んでいなければ None）。
    pub fn visible(detail: Option<&crate::model::SessionDetail>, has_session: bool) -> Vec<SideTab> {
        SideTab::visible_for(detail, has_session, None)
    }

    /// `visible` に、サーバーの表（`side`）の出し物を重ねた物。表がこの AI の `side` を言っていれば、ターミナルは `term`・タスクは `todo` がある時だけ（中身が無ければ元から出さない）。
    /// `side` が None（表が無い・この AI に `side` が無い）は今まで通り。
    pub fn visible_for(detail: Option<&crate::model::SessionDetail>, has_session: bool, side: Option<&[String]>) -> Vec<SideTab> {
        let allow = |w: &str| side.is_none_or(|s| s.iter().any(|x| x == w));
        SideTab::ALL
            .into_iter()
            .filter(|t| match t {
                SideTab::Files => has_session,
                SideTab::Shell => false, // 会話の中身では決まらない＝`side_tabs` が足す
                SideTab::Terminal => allow("term") && detail.is_some_and(|d| !d.terminal.is_empty()),
                SideTab::Docs => detail.is_some_and(|d| !d.docs.is_empty() || d.blocks.iter().any(|b| matches!(b.kind, crate::model::BlockKind::Object(_)))),
                SideTab::Tasks => allow("todo") && detail.is_some_and(|d| !d.tasks.is_empty()),
                SideTab::Toc => detail.is_some_and(|d| d.blocks.iter().any(|b| matches!(b.kind, crate::model::BlockKind::User(_)))),
                SideTab::Details => true,
                SideTab::Screen => has_session, // 会話の種類・表（`side`）に依らない＝PC の物
            })
            .collect()
    }

    /// カードの字の右に添える数（変わったファイルの数・添付ファイルの数・やる事の残り）。0 や、数を出さないカードは None。
    pub fn badge(self, detail: Option<&crate::model::SessionDetail>) -> Option<usize> {
        let d = detail?;
        let n = match self {
            SideTab::Files => d.files.len(),
            // 添付ファイルの数だけ（文書は数えない＝カードの幅を取らない。幅 400 で 3 つ目のカードまで並ぶように）
            SideTab::Docs => d.blocks.iter().filter(|b| matches!(b.kind, crate::model::BlockKind::Object(_))).count(),
            SideTab::Tasks => d.tasks.iter().filter(|t| t.state != crate::model::TaskState::Done).count(),
            _ => 0,
        };
        (n > 0).then_some(n)
    }
}

impl UiState {
    /// 右のパネルで開いているカード。選んだカードが今の会話に無い（中身が無い）時は、出ているカードの先頭（選びそのものは変えない＝中身のある会話へ戻れば元のカード）。
    pub fn current_side_tab(&self, model: &Model) -> SideTab {
        self.side_tab_of(model, self.selected())
    }

    /// 会話 `sel` のサイドバーで開いているカード（枠が複数の間は、描いている枠のカード＝`with_pane` が `tab` に入れている）。
    pub(super) fn side_tab_of(&self, model: &Model, sel: Option<&str>) -> SideTab {
        let tabs = side_tabs(model, sel);
        if tabs.contains(&self.tab) { self.tab } else { tabs.first().copied().unwrap_or(SideTab::Details) }
    }

    /// 上下に分けた時の下側で開いているタブ。選んだタブが今の会話に無い時は、上側と違う先頭のタブ（無ければ先頭）。
    pub(super) fn side_tab2_of(&self, model: &Model, sel: Option<&str>) -> SideTab {
        let tabs = side_tabs(model, sel);
        if tabs.contains(&self.tab2) {
            return self.tab2;
        }
        let top = self.side_tab_of(model, sel);
        tabs.iter().copied().find(|t| *t != top).or(tabs.first().copied()).unwrap_or(SideTab::Details)
    }
}

/// 会話 `sel` の右のサイドバーの出し物（その会話の AI についてサーバーの表の `side`・段⑤が言う物があれば、それで絞る）。
pub(super) fn side_of(model: &Model, sel: Option<&str>) -> Option<Vec<String>> {
    let s = model.session(sel?)?;
    if model.app_ids.contains(&s.id) {
        return None; // アプリの会話には CLI の種類の表を当てない（今まで通り中身のある物を全部出す）
    }
    model.side_of(&s.pc_id, &s.ai)
}

/// 会話 `sel` で出すサイドバーのカード（中身のある物・表の `side` で絞った物）。
pub(super) fn side_tabs(model: &Model, sel: Option<&str>) -> Vec<SideTab> {
    let mut tabs = SideTab::visible_for(sel.and_then(|id| model.detail(id)), sel.is_some_and(|id| model.session(id).is_some()), side_of(model, sel).as_deref());
    // ターミナルは会話の中身に依らない: 使える PC があるか、開いた端末（閉じた訳を出している間も）がある間
    if !model.term_pcs.is_empty() || model.term.is_some() {
        let at = tabs.iter().position(|t| *t == SideTab::Files).map_or(0, |i| i + 1);
        tabs.insert(at, SideTab::Shell);
    }
    tabs
}

/// この幅（点）より狭いウィンドウでは、右のサイドバーを自動で畳む。
const NARROW_WIDTH: f32 = 760.0;

/// ウィンドウが狭くて、右のサイドバーが出ない幅か。
pub(super) fn is_narrow(ctx: &egui::Context) -> bool {
    ctx.content_rect().width() < NARROW_WIDTH
}

/// 「リモート」のウィンドウを出す近道（本体と、外へ出した会話のウィンドウ）。
pub(super) const REMOTE_KEY: egui::KeyboardShortcut = egui::KeyboardShortcut::new(egui::Modifiers { alt: false, ctrl: false, shift: true, mac_cmd: false, command: true }, egui::Key::R);

/// リンクの長さの上限（字）。
const LINK_MAX: usize = 2000;

/// 開いてよいリンクか（http・https だけ・空白と制御の字は断る・2000 字まで）。通れば URL・断る時は訳。
pub(crate) fn check_link(url: &str) -> Result<&str, &'static str> {
    if url.is_empty() {
        return Err(t("link.empty"));
    }
    if url.chars().count() > LINK_MAX {
        return Err(t("link.too_long"));
    }
    // 空白・制御の字・見えない向きの字（RLO など）は、見えているアドレスと開く先をずらせる（タブ・改行もここ）
    let hidden = |c: char| c.is_whitespace() || c.is_control() || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{2069}' | '\u{feff}');
    if url.chars().any(hidden) {
        return Err(t("link.hidden"));
    }
    let Some((scheme, rest)) = url.split_once("://") else {
        return Err(t("link.scheme"));
    };
    if !(scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https")) {
        return Err(t("link.scheme"));
    }
    if link_host(rest).is_empty() {
        return Err(t("link.not_url"));
    }
    if misleading(rest) {
        return Err(t("link.misleading"));
    }
    Ok(url)
}

/// ブラウザの URL の解き方（WHATWG）と、ここの区切り方がずれる形か:
/// `?`・`#` より前の `\`（ブラウザは `/` と読む＝ホストがそこで終わる）・ホストの `%`（解くと別の字）・
/// 認証部分（`user@`）の `%` で包んだ区切り。
fn misleading(after_scheme: &str) -> bool {
    let before_query = after_scheme.split(['?', '#']).next().unwrap_or("");
    let authority = before_query.split('/').next().unwrap_or("");
    let (user, host) = authority.rsplit_once('@').unwrap_or(("", authority));
    let user = user.to_ascii_lowercase();
    before_query.contains('\\') || host.contains('%') || ["%2f", "%5c", "%3f", "%23", "%40"].iter().any(|x| user.contains(x))
}

/// `://` の後ろから、実際につながる先（ホスト）を取り出す（`user@` は除く）。
fn link_host(after_scheme: &str) -> &str {
    let authority = after_scheme.split(['/', '?', '#']).next().unwrap_or("");
    authority.rsplit('@').next().unwrap_or("")
}

/// 確認帯に大きく見せるホスト（開く先がどこかを一目で分かるように）。
fn host_of(url: &str) -> String {
    url.split_once("://").map(|(_, rest)| link_host(rest).to_owned()).unwrap_or_default()
}

/// 戻す文 `head` を書きかけ `tail` の前に足した字（書きかけが空・同じ文なら重ねない）。
fn join_restored(head: &str, tail: String) -> String {
    if tail.trim().is_empty() {
        head.to_owned()
    } else if head.trim().is_empty() || head.trim() == tail.trim() {
        tail
    } else {
        format!("{head}\n{tail}")
    }
}

/// 画面全体を描く（アプリの `ui` から毎フレーム呼ばれる）。押された物は `UiState::take_actions` で取る。
pub fn show(ui: &mut egui::Ui, model: &Model, st: &mut UiState) {
    // eframe が渡す描く面は、まわりに 8 点の余白がある（右端・下端に地が覗いて筋に見える）。ウィンドウいっぱい（端から端）に描き直す
    let full = ui.ctx().content_rect();
    let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(full));
    inner.set_clip_rect(full);
    show_in(&mut inner, model, st);
}

fn show_in(ui: &mut egui::Ui, model: &Model, st: &mut UiState) {
    st.screen.begin(st.screen_idle_min, st.full_page());
    st.screen.input(ui.ctx());
    screen_input::keep_open(ui.ctx(), st);
    // 画面共有を操作している間は、キーを先に取る（拡大のキー・Wa-Ai の近道は働かせない）
    screen_input::take_keys(ui.ctx(), st);
    st.sync_display(ui.ctx());
    // 返事の右クリックの「転送」: 選んでいる字の控え（返事を描いて egui が選びを動かす前に取る）
    forward::begin_frame(ui.ctx(), st);
    // 指で操作している間だけ、押せる所をタッチの高さ（44）にする（マウスを動かせば 34 へ戻る）
    crate::pointer::TouchInput::install(ui.ctx());
    st.touch_seen = crate::pointer::TouchInput::is_touch(ui.ctx());
    let mut skin = st.skins.get(&st.skin, st.dark);
    skin.touch_mode = st.touch_seen;
    skin.apply_visuals(ui, st.text_sizes());
    // マウスの間は字の上を押して引くと選べる・指の間は引くとスクロール（字は選ばない）
    let selectable = !skin.touch_mode;
    ui.ctx().all_styles_mut(|s| s.interaction.selectable_labels = selectable);
    ui.style_mut().interaction.selectable_labels = selectable;
    let want_chrome = skin.windowed();
    if st.custom_chrome != Some(want_chrome) {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Decorations(!want_chrome));
        st.custom_chrome = Some(want_chrome);
        st.caption_redo = 3;
    }
    // OS の帯（ウィンドウ型でないスキンは OS のウィンドウ枠）の色: スキンの帯の色・無ければ地の色。ウィンドウ型は自前の帯なので当てない
    st.caption = (!want_chrome).then(|| {
        let bar = (skin.title_style() != TitleStyle::None).then_some((skin.bg_title, skin.title_fg));
        crate::dwm::Caption::of(bar, skin.bg_base, skin.text_main, st.dark)
    });
    st.reads.ensure_started(model.now_ms);
    let narrow = is_narrow(ui.ctx());
    input::track_ime(ui, st);
    // 直前のキー・文字の入力の時刻（許可などの答えのボタンは、その後 0.4 秒は押せない）
    if ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { pressed: true, .. } | egui::Event::Text(_) | egui::Event::Ime(_) | egui::Event::Paste(_)))) {
        st.last_key_at = ui.input(|i| i.time);
    }
    if ui.input(|i| i.pointer.any_pressed()) {
        st.press_started = ui.input(|i| i.time);
    }
    st.tell_load_blocked();
    // ターミナルへ直接入力している間は、キーを先に取る（画面のショートカット・会話のキーの読み進めへ渡さない）
    terminal::take_keys(ui.ctx(), model, st);
    st.term_drawn = false;
    // Alt+↑・Alt+↓ で、会話の前の区切り・次の区切りへ（自分の発言・返事の区切り線＝目次）。入力欄に打っている最中も効く（先に取る＝欄の中でカーソルが動かない）
    st.jump_key = if ui.ctx().input_mut(|i| i.consume_shortcut(&egui::KeyboardShortcut::new(egui::Modifiers::ALT, egui::Key::ArrowUp))) {
        Some(-1)
    } else if ui.ctx().input_mut(|i| i.consume_shortcut(&egui::KeyboardShortcut::new(egui::Modifiers::ALT, egui::Key::ArrowDown))) {
        Some(1)
    } else {
        None
    };
    // Ctrl+, で設定を開く・閉じる
    if ui.ctx().input_mut(|i| i.consume_shortcut(&egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::Comma))) {
        st.settings_open = !st.settings_open;
    }
    // Ctrl+B で左のサイドバー（会話の一覧）を閉じる・開く（入力欄に打っている最中も効く＝入力欄に Ctrl+B の割り当ては無い）
    if ui.ctx().input_mut(|i| i.consume_shortcut(&egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::B))) {
        st.left_open = !st.left_open;
    }
    // Ctrl+O で表示レベル（普通・全部）を切り替える
    if ui.ctx().input_mut(|i| i.consume_shortcut(&egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::O))) {
        st.detail_level = st.detail_level.other();
    }
    // Ctrl+Shift+R で「リモート」のウィンドウ（もう出ていれば前へ）
    if ui.ctx().input_mut(|i| i.consume_shortcut(&REMOTE_KEY)) {
        st.open_remote(None);
    }
    // Ctrl+N で新しい会話（左の「新しい会話」と同じ。サーバーが引き継ぎ・新規を許さない間は何もしない）
    if ui.ctx().input_mut(|i| i.consume_shortcut(&egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::N))) && model.caps.can_handoff {
        st.settings_open = false;
        st.open_new_session(model);
    }

    skin.app_frame(ui, "Wa-Ai", |ui| {
        let content_w = ui.available_rect_before_wrap().width();
        // いちばん下のステータスバー（ウィンドウの幅いっぱい＝左の一覧より先に置く）。タッチの間は押せる高さまで上げる
        // 状態欄の高さは小さい字に合わせて伸びる（字を大きくしても切れない）
        let small_line = ui.text_style_height(&egui::TextStyle::Small);
        let status_h = (if skin.touch_mode { skin.hit().max(STATUS_H) } else { STATUS_H }).max(small_line + 8.0);
        // 狭いウィンドウで 1 段に入らない時は 2 段（段の数は前のコマの帯が決める）
        let bar = egui::Panel::bottom("status").frame(skin.status_frame()).resizable(false).exact_size(status_h * f32::from(st.status_rows.max(1))).show(ui, |ui| {
            status::show(ui, &skin, model, st, status_h);
        });
        skin.paint_status_edge(ui.painter(), bar.response.rect);

        // 狭いウィンドウ（拡大した最小のウィンドウなど）では、一覧を広げても会話に `CENTER_NARROW_MIN` が残る所まで
        let (left_def, left_range) = if narrow { (200.0, 150.0..=(content_w - CENTER_NARROW_MIN).clamp(150.0, 240.0)) } else { (286.0, 200.0..=480.0) };
        // 一覧は、レトロウィンドウの時だけ「会話」のウィンドウ（タイトルバー付きの立体の箱）に入れる（ほかのスキンは今まで通りそのまま）
        // 閉じている間は出さない（幅は egui が覚えている＝開けば元の幅）
        let left_w = if st.left_open {
            let left = egui::Panel::left("list").frame(skin.left_frame()).resizable(true).default_size(left_def).size_range(left_range).show(ui, |ui| {
                skin.window(ui, t("pane.title"), |ui| list::show(ui, &skin, model, st));
            });
            left.response.rect.width()
        } else {
            0.0
        };
        // 右のパネル（サイドバー）は、真ん中の幅 640 を割らない範囲でだけ出す: 余りが下限 280 以上なら縮めて出し、足りなければ畳む。設定の間は出さない
        // 枠が 2 枚以上の間は、サイドバーは枠ごと（枠の中に出す＝`panes::draw_pane`）で、ここでは出さない（枠が狭ければ重ねて出せる＝いつも開ける）
        let room = content_w - left_w - center_min(st.panes.list.len());
        let per_pane = st.panes.list.len() > 1;
        st.side_fits = per_pane || room >= DRAWER_MIN;
        let mut side_w = 0.0;
        if !per_pane && st.side_open && st.side_fits && !st.settings_open {
            // 右のドロワー: 開いた時の幅は 400（余りが少なければその分）・左に境界線・1段落ちた地。幅は自分で持つ（`drawer_w`）＝中身（長い差分の行など）が最小幅を引っ張らない
            side_w = st.drawer_w.min(room);
            let title = st.current_side_tab(model).label();
            let side = egui::Panel::right("side").frame(skin.drawer_frame()).resizable(false).exact_size(side_w).show(ui, |ui| {
                // レトロウィンドウ: サイドバーもウィンドウ（頭は今のタブの名前）。ほかのスキンは `window` が何もしない
                let sid = st.selected().map(str::to_owned);
                skin.window(ui, title, |ui| sidebar::show(ui, &skin, model, st, sid.as_deref()));
            });
            let rect = side.response.rect;
            skin.paint_drawer_edge(ui.painter(), rect);
            // 境目（左の縁・パネルの内側の 8 点）を動かすと幅が変わる（280〜会話の最小を残す所まで）。外側は真ん中の欄が上に重なるので取れない
            let grab = egui::Rect::from_min_max(egui::pos2(rect.left(), rect.top()), egui::pos2(rect.left() + 8.0, rect.bottom()));
            let edge = ui.interact(grab, ui.scope_id().with("drawer_edge"), egui::Sense::drag()).on_hover_and_drag_cursor(egui::CursorIcon::ResizeHorizontal);
            if let (true, Some(p)) = (edge.dragged(), edge.interact_pointer_pos()) {
                st.drawer_w = (ui.ctx().content_rect().right() - p.x).clamp(DRAWER_MIN, room.max(DRAWER_MIN));
                st.drawer_kept = None;
            }
        }
        // 送った・送れなかった知らせ（`st.notice`）は、下の状態欄（`status::show`）の左に被せて数秒出す＝ここには帯の場所を取らない
        // リンクを開く前の確認帯（Markdown 内のリンクは勝手に開かない）。ホストを大きく・長い URL は折り返して高さに上限
        if let Some(url) = st.pending_link.clone() {
            let confirm = egui::Panel::bottom("link_confirm").frame(skin.card_frame()).resizable(false).show(ui, |ui| {
                ui.label(egui::RichText::new(t("link.confirm")).strong().color(skin.accent_text));
                ui.add(egui::Label::new(egui::RichText::new(host_of(&url)).heading().strong().color(skin.text_main)).wrap());
                skin.scroll(ui, egui::ScrollArea::vertical().id_salt("link_url").max_height(LINK_BAND_MAX_H).auto_shrink([false, true]), |ui| {
                    let mut job = egui::text::LayoutJob::single_section(url.clone(), egui::TextFormat::simple(egui::TextStyle::Monospace.resolve(ui.style()), skin.text_muted));
                    job.wrap.break_anywhere = true;
                    ui.add(egui::Label::new(job).wrap());
                });
                ui.horizontal(|ui| {
                    let id = egui::Id::NULL.with(("link_confirm", &url));
                    match order::confirm_row(ui, &skin, order::Confirm { id, cancel: t("common.cancel"), cancel_role: BtnRole::Normal, run: t("link.open"), run_role: BtnRole::Primary, can_run: true, danger: false, esc: true }) {
                        Some(order::Choice::Run) => {
                            match check_link(&url) {
                                Ok(u) => ui.ctx().open_url(egui::OpenUrl::new_tab(u)),
                                Err(why) => st.refuse(tf("link.cant_open", &[("why", &(why).to_string())])),
                            }
                            st.pending_link = None;
                        }
                        Some(order::Choice::Cancel) => st.pending_link = None,
                        None => {}
                    }
                });
            });
            skin.paint_edge(ui.painter(), confirm.response.rect, skin::Edge::Raised);
        }
        // 作業を止めて送る会話の「今すぐ送信」の確かめ帯（押すまで何も送らない）
        if let Some((sid, id, head)) = st.pending_stop.clone() {
            let confirm = egui::Panel::bottom("stop_confirm").frame(skin.card_frame()).resizable(false).show(ui, |ui| {
                ui.label(egui::RichText::new(crate::bridge::words::srvq_stop_title()).strong().color(skin.accent_text));
                ui.add(egui::Label::new(egui::RichText::new(crate::bridge::words::srvq_stop_body()).small().color(skin.text_main)).wrap());
                if !head.is_empty() {
                    ui.add(egui::Label::new(egui::RichText::new(head.as_str()).small().color(skin.text_muted)).truncate());
                }
                ui.horizontal(|ui| {
                    let key = egui::Id::NULL.with(("stop_confirm", &sid, &id));
                    match order::confirm_row(ui, &skin, order::Confirm { id: key, cancel: t("common.cancel"), cancel_role: BtnRole::Normal, run: crate::bridge::words::srvq_stop_yes(), run_role: BtnRole::Primary, can_run: true, danger: true, esc: true }) {
                        Some(order::Choice::Run) => {
                            st.push(Action::SrvQueueStop { session: sid.clone(), id: id.clone() });
                            st.pending_stop = None;
                        }
                        Some(order::Choice::Cancel) => st.pending_stop = None,
                        None => {}
                    }
                });
            });
            skin.paint_edge(ui.painter(), confirm.response.rect, skin::Edge::Raised);
        }
        st.center_w = content_w - left_w - side_w;
        st.drawer_extra = (side_w - DRAWER_SPLIT_COUNT).max(0.0);
        st.center_h = ui.available_height();
        st.drawn_blocks = 0;
        st.pairing_drawn = false;
        if st.full_page() {
            // 設定・新しい会話・はじめにの画面は真ん中の全面（枠は隠れるだけ＝閉じれば元の並びに戻る・入力欄は出さない）
            egui::CentralPanel::default().frame(skin.page_frame(narrow)).show(ui, |ui| {
                if st.settings_open {
                    settings::show(ui, &skin, model, st);
                } else if st.new_session.is_some() {
                    new_session::show(ui, &skin, model, st);
                } else {
                    connect::welcome(ui, &skin, model, st);
                }
            });
        } else {
            // 真ん中は枠（1〜4枚）。入力欄・頭・流れは枠ごと（`panes::show`）
            egui::CentralPanel::default().frame(skin.pane_area_frame()).show(ui, |ui| {
                panes::show(ui, &skin, model, st, narrow);
            });
        }
    });
    objects::zoom_overlay(ui.ctx(), &skin, model, st);
    terminal::overlay(ui.ctx(), &skin, model, st);
    forward::show_menu(ui, &skin, model, st);
    projects::show_dialog(ui.ctx(), &skin, model, st);
    alias::show_dialog(ui.ctx(), &skin, model, st);
    // Wa-Ai のウィンドウの外へ出した会話のウィンドウ（別の OS のウィンドウ＝egui の別の viewport）。本体と同じ状態・同じサーバーの接続で描く
    floats::show_all(ui.ctx(), &skin, model, st);
    // 画面共有の別のウィンドウ（開いていれば・欄で「別のウィンドウで開く」を押した回はここで出る）
    screen_window::show(ui.ctx(), &skin, model, st);
    st.screen.end(ui.ctx(), st.full_page());
    // 字の太さの段に応じた重ね描き（描き終わった字の全部に 1 か所で・本体のウィンドウの分・外のウィンドウはウィンドウごとに `floats`）
    crate::weight::apply(ui.ctx(), st.font_weight);
    st.sync_settings(model);
    st.sync_reads(ui.ctx());
    st.sync_drafts(ui.ctx());
    st.sync_panes(ui.ctx());
}

#[cfg(test)]
mod pin_tests {
    use super::*;

    #[test]
    fn toggle_pin_trims_refuses_an_unknown_clock_and_caps_each_pc_on_its_own() {
        let mut st = UiState::new(None);
        // 時計が分からない（0 以下）時は付けない・空の名前も付けない
        st.toggle_pin("pc1", "a", 0);
        st.toggle_pin("pc1", "a", -5);
        st.toggle_pin(" ", "a", 10);
        st.toggle_pin("pc1", " ", 10);
        assert!(!st.is_pinned("pc1", "a") && st.list_pins.is_empty());
        // 前後の空白は無い物として覚え・比べる
        st.toggle_pin(" pc1 ", " a ", 10);
        assert!(st.is_pinned("pc1", "a") && st.is_pinned(" pc1", "a "));
        assert_eq!(st.list_pins, vec![settings_store::ListPin { pc: "pc1".into(), lid: "a".into(), seen: 10 }]);
        // 外す（時計が分からなくても外せる）
        st.toggle_pin("pc1", "a", 0);
        assert!(!st.is_pinned("pc1", "a"));
        // 上限は PC ごと・越えたら seen が一番古い物から（一番古い物は最後に付けた物でもありうる）
        let max = settings_store::LIST_PINS_MAX;
        for i in 0..max {
            st.toggle_pin("pc1", &format!("l{i}"), 1_000 + i as i64);
        }
        st.toggle_pin("pc2", "x", 1);
        st.toggle_pin("pc1", "new", 5_000);
        assert_eq!(st.list_pins.iter().filter(|p| p.pc == "pc1").count(), max);
        assert!(!st.is_pinned("pc1", "l0"), "pc1 の seen が一番古い物");
        assert!(st.is_pinned("pc1", "l1") && st.is_pinned("pc1", "new"));
        assert!(st.is_pinned("pc2", "x"), "別の PC の分は落とさない（seen が一番小さくても）");
        // 引きも合っている
        assert!(!st.is_pinned("pc1", "l0") && st.is_pinned("pc1", "l199"));
    }
}
