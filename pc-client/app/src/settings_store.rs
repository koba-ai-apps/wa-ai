//! 設定の保存（`<置き場>\settings.json`）。次の起動でも効かせる物だけ。**鍵・パスワードは入れない**（鍵は `pcs.json` の DPAPI の中）。
//!
//! - 書くのは「書いてから入れ替え」（一時ファイルへ書いて `sync_all` で OS の中身をディスクへ出してから入れ替える＝電源が落ちても前の物か新しい物のどちらかが残る）。
//!   読めない・壊れている時は既定の値で動く（壊れた物は上書きまで残す）。1項目だけ型が違う時は、その項目だけ既定にして読めた項目は残す。
//! - 知らない項目・足りない項目があっても読める（`#[serde(default)]`）＝版が変わっても前の設定が生きる。
//! - 「Windows の起動で立ち上げる」はここへ入れない（本物は HKCU の Run＝`autostart.rs`・Windows 側で切られても食い違わない）。

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// 本文の字の大きさ（点）の下限・上限・既定。小さい字・見出しは本文との比（14:16・22:16）で一緒に動く（下限は 16 の 80％＝13）。
pub const FONT_SIZE_MIN: u32 = 13;
pub const FONT_SIZE_MAX: u32 = 24;
pub const FONT_SIZE_DEFAULT: u32 = 16;
/// 字の大きさのスライドの範囲: 本文は 16 点の％（点にそろえる）・見出し（20）・小さい字（14）・ボタンの字（16）・コード（ターミナル・14）は、それぞれのふだんの大きさの％（本文とは独立）。
pub const SIZE_PCT_MIN: u32 = 80;
pub const SIZE_PCT_MAX: u32 = 150;
pub const SIZE_PCT_DEFAULT: u32 = 100;
/// 画面全体の拡大率（％）の下限・上限・既定。
pub const ZOOM_MIN: u32 = 75;
pub const ZOOM_MAX: u32 = 200;
pub const ZOOM_DEFAULT: u32 = 100;

/// スキンごとに覚える字の設定（書体・太さ・大きさ）。中身の意味は `Settings` の同じ名前の項目と同じ。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkinFont {
    pub typeface: String,
    pub font_body: String,
    pub font_mono: String,
    pub font_weight: u32,
    pub font_size: u32,
    pub size_heading: u32,
    pub size_small: u32,
    pub size_button: u32,
    pub size_code: u32,
}

impl SkinFont {
    /// 知らない書体の鍵・範囲の外の値を整える（`load` の一番上の項目と同じ決まり）。
    pub fn tidy(&mut self) {
        self.typeface = crate::fonts::Typeface::from_key(&self.typeface).key();
        self.font_weight = self.font_weight.min(crate::weight::MAX);
        self.font_size = self.font_size.clamp(FONT_SIZE_MIN, FONT_SIZE_MAX);
        for v in [&mut self.size_heading, &mut self.size_small, &mut self.size_button, &mut self.size_code] {
            *v = (*v).clamp(SIZE_PCT_MIN, SIZE_PCT_MAX);
        }
    }
}

/// settings.json の中身。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// 設定の形の版（今は 1）。
    pub version: u32,
    /// 見た目（スキン）の鍵（`SkinId::key`）。知らない値は既定のスキン。
    pub skin: String,
    /// 暗い画面か。
    pub dark: bool,
    /// 送るキーの鍵（`ctrl_enter` / `enter`）。
    pub send_key: String,
    /// トースト通知を出すか。
    pub notify: bool,
    /// 本文の字の鍵（`ファイル名#番号`・空は既定）。道は持たない＝別の台でも同じ設定が効く。
    pub font_body: String,
    /// 等幅の字（コード・差分・ターミナル）の鍵（空は既定）。
    pub font_mono: String,
    /// 本文の字の大きさ（点・14〜24・既定 16）。範囲の外は端へ寄せる。
    pub font_size: u32,
    /// 見出し・小さい字・ボタンの字・コード（ターミナル）の大きさ（％・80〜150・既定 100）。範囲の外は端へ寄せる。
    pub size_heading: u32,
    pub size_small: u32,
    pub size_button: u32,
    pub size_code: u32,
    /// 字の太さの段（0＝標準〜`weight::MAX`）。段 3 以上は、書体に太い字（Klee One SemiBold・Windows の太字）があれば使う。段の間はうすい重ね描き（`weight.rs`）。
    /// 古い版は 0・1 の 2 段（1＝太い）＝`version` が 1 の設定の 1 は段 3 として読む。
    pub font_weight: u32,
    /// 画面全体の拡大率（％・75〜200・既定 100）。範囲の外は端へ寄せる。
    pub zoom: u32,
    /// 会話の字の列の幅の鍵（`standard` 標準＝スキンの上限・`wide` 広い＝約 1150pt・`full` 全幅＝上限なし）。知らない値は標準。
    pub conv_width: String,
    /// 会話の表示レベルの鍵（`normal` 普通＝道具はまとめて1行・`all` 全部＝道具の中身まで開く）。知らない値は普通。
    pub detail_level: String,
    /// PC の id → 最後につながった時刻（Unix ミリ秒）。つながっている間は1分ごとに更新する。
    pub pc_last_connected: BTreeMap<String, i64>,
    /// PC の並び（id の列・先の物が先）。設定画面の「つないでいる PC」で ↑↓ で入れ替えた結果。ここに無い PC は登録順で末尾に付く。台の名前・順は中に書かない（手で並べた結果だけを持つ）。
    pub pc_order: Vec<String>,
    /// 手で付けた PC の名前（id → 表示名）。サーバーの名乗りより先に出す。表示用なので長さは縛らない（`PC_NAME_MAX` 字まで・登録の形は変えない）。
    pub pc_names: BTreeMap<String, String>,
    /// 左のサイドバー（PC と会話の一覧）を開いているか。ボタン・Ctrl+B で閉じ開きした結果で、次の起動でも同じ。欠けていれば開いている。
    pub left_open: bool,
    /// 起動した時に、自分の台（この利用者の ssh の設定に書いてあり、SSH で入れて、サーバーがある台）を探して自動で登録するか。既定は自分用のビルドが入・公開のビルドが切。
    pub auto_enroll: bool,
    /// 起動の時に配布サーバーに新しい版があれば、聞かずに入れて開き直すか（settings.json の `auto_update`・既定は切＝状態欄の知らせを押して入れる）。
    pub auto_update: bool,
    /// 設定画面で登録を消した台の id。自動の登録では入れ直さない（「台を探す」のボタンだけが入れ直し、入れ直したらここから外す）。
    pub enroll_declined: Vec<String>,
    /// 左の一覧の分け方の鍵（`state` 状態・`pc`・`ai`・`date`・`project` 作業フォルダ別）。知らない値は状態。
    pub list_group: String,
    /// 左の一覧の群の中の並べる順の鍵（`recent` 最近動いた・`urgent` 要対応が先・`name`・`created` 作った順）。知らない値は最近動いた順。
    pub list_sort: String,
    /// 星（ピン）の会話を一番上に出すか。既定は入。
    pub list_stars_first: bool,
    /// 畳んでいる群の鍵（`state:urgent`・`pc:<id>`・`ai:<名前>`・`date:today`・`proj:<PC>|<道>`・`star`）。`LIST_COLLAPSED_MAX` 個まで。
    pub list_collapsed: Vec<String>,
    /// オフライン（動いていない）会話も一覧に出すか。既定は出さない（隠す）。
    pub list_show_offline: bool,
    /// アーカイブした会話を一覧の最後の「アーカイブ」の群に出すか（サーバー・既定は出さない）。
    pub list_show_archive: bool,
    /// ピン留めした会話（この PC だけの覚え・オフラインでもいつも一覧に出す）。PC ごとに `LIST_PINS_MAX` 個まで。
    pub list_pins: Vec<ListPin>,
    /// 一覧に出す CLI の会話の日数（0＝動いている会話だけ・1・3・7・30＝その日数以内に動いた会話も・既定 0）。選び肢の外の値は 0。
    /// サーバー（新しい版のサーバー）へは接続ごとに `cliall <日数>` で言う。
    pub cli_all_days: u32,
    /// 画面共有を、操作が無い時に一時停止するまでの分（`SCREEN_IDLE_MINUTES`・0＝停止しない・既定 10）。選び肢の外の値は 10。
    pub screen_idle_min: u32,
    /// 画面共有の「操作する」の字の入力（`SCREEN_TYPING_REMOTE` 相手の PC の日本語入力・`SCREEN_TYPING_LOCAL` この PC の）。知らない値は相手。
    pub screen_typing: String,
    /// 直接入力の時に Win・Alt+Tab を相手へ送るか（`always`・`fullscreen`・`never`）。知らない値は `always`。
    pub screen_win_keys: String,
    /// 直接入力の初めての案内を出した（既定 false）。
    pub screen_keys_told: bool,
    /// ターミナルの配色（背景と文字の色の組）の鍵（`pc_core::screen::THEMES` の `key`・既定 `default`＝黒・グレー）。知らない値は既定。
    pub term_theme: String,
    /// 言葉の鍵（`system` 端末に合わせる・`ja` 日本語・`en` English・既定 `system`）。知らない値は端末に合わせる。
    pub language: String,
    /// 書体の鍵（空＝標準・`klee` 教科書体・`kaisei` 楷書寄り・`ud` UD デジタル 教科書体・`file:<置き場の fonts の中のファイル名>`）。知らない値は標準。
    pub typeface: String,
    /// スキンの鍵 → そのスキンの字の設定。上の `typeface`・`font_*`・`size_*` は今のスキンの分（前の版はそこだけ読む）。
    /// ここに無いスキンは、読んだ時の今の値から始める。一覧に無いスキンの分は使わずに残す。
    pub skin_fonts: BTreeMap<String, SkinFont>,
}

impl Settings {
    /// 一番上の字の設定（今のスキンの分）。
    pub fn skin_font(&self) -> SkinFont {
        SkinFont {
            typeface: self.typeface.clone(),
            font_body: self.font_body.clone(),
            font_mono: self.font_mono.clone(),
            font_weight: self.font_weight,
            font_size: self.font_size,
            size_heading: self.size_heading,
            size_small: self.size_small,
            size_button: self.size_button,
            size_code: self.size_code,
        }
    }
}

/// 畳んでいる群の覚えの上限（手で書き換えられても、群の鍵が際限なく増えないように）。
pub const LIST_COLLAPSED_MAX: usize = 200;

/// ピン留めの覚えの上限（PC ごと・越えたら「最後に見えた時刻」が一番古い物から忘れる）。
pub const LIST_PINS_MAX: usize = 200;

/// 一覧から消えて、この間（ミリ秒・90 日）たったピン留めは捨てる。
pub const LIST_PIN_KEEP_MS: i64 = 90 * 86_400_000;

/// 画面共有の一時停止までの時間の選び肢（分・0＝停止しない）と既定。
pub const SCREEN_IDLE_MINUTES: [u32; 5] = [5, 10, 30, 60, 0];
pub const SCREEN_IDLE_DEFAULT: u32 = 10;

/// 画面共有の字の入力の 2 つ。
pub const SCREEN_TYPING_REMOTE: &str = "remote";
pub const SCREEN_TYPING_LOCAL: &str = "local";

/// ピン留め 1 つ。会話は PC ごとの会話の id（`lid`）で覚える。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListPin {
    /// どの PC の会話か（`Pc::id`）。
    pub pc: String,
    /// 会話の id。
    pub lid: String,
    /// 最後に一覧で見えた時刻（Unix ミリ秒・1 日に 1 回までしか書き直さない）。
    pub seen: i64,
}

/// ピン留めの覚えを整える: PC・会話の id は前後の空白を除き、空と重複（先に出た方を残す）は捨てる。
/// `seen` が `now_ms` より未来（時計が戻った・手で書き換えた）なら `now_ms` に直す（`now_ms <= 0` の時は直さない）。
/// PC ごとに `LIST_PINS_MAX` 個まで＝越えたら、その PC の「最後に見えた時刻」が一番古い物から捨てる（同じ時刻なら並びの前の物から）。並びは変えない。
pub fn clean_pins(pins: Vec<ListPin>, now_ms: i64) -> Vec<ListPin> {
    let mut keys = std::collections::HashSet::new();
    let mut out: Vec<ListPin> = Vec::with_capacity(pins.len());
    for mut p in pins {
        p.pc = p.pc.trim().to_owned();
        p.lid = p.lid.trim().to_owned();
        if p.pc.is_empty() || p.lid.is_empty() || !keys.insert((p.pc.clone(), p.lid.clone())) {
            continue;
        }
        if now_ms > 0 && p.seen > now_ms {
            p.seen = now_ms;
        }
        out.push(p);
    }
    let mut by_pc: std::collections::HashMap<&str, Vec<usize>> = std::collections::HashMap::new();
    for (i, p) in out.iter().enumerate() {
        by_pc.entry(p.pc.as_str()).or_default().push(i);
    }
    let mut drop = std::collections::HashSet::new();
    for idx in by_pc.values_mut() {
        if idx.len() > LIST_PINS_MAX {
            idx.sort_by_key(|&i| (out[i].seen, i));
            drop.extend(idx[..idx.len() - LIST_PINS_MAX].iter().copied());
        }
    }
    if drop.is_empty() {
        return out;
    }
    out.into_iter().enumerate().filter(|(i, _)| !drop.contains(i)).map(|(_, p)| p).collect()
}

/// 今の時刻（Unix ミリ秒）。分からなければ 0（未来の直しをしない）。
fn wall_clock_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(0))
}

/// 手で付けた PC の名前の長さの上限（字）。表示が壊れない程度の安全弁で、登録の名前（サーバーの 1〜4 字）とは別。
pub const PC_NAME_MAX: usize = 24;

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: 2,
            skin: crate::ui::skin_data::DEFAULT_KEY.to_owned(),
            dark: true,
            send_key: "ctrl_enter".to_owned(),
            notify: true,
            font_body: String::new(),
            font_mono: String::new(),
            font_size: FONT_SIZE_DEFAULT,
            size_heading: SIZE_PCT_DEFAULT,
            size_small: SIZE_PCT_DEFAULT,
            size_button: SIZE_PCT_DEFAULT,
            size_code: SIZE_PCT_DEFAULT,
            font_weight: 0,
            zoom: ZOOM_DEFAULT,
            conv_width: "standard".to_owned(),
            detail_level: "normal".to_owned(),
            pc_last_connected: BTreeMap::new(),
            pc_order: Vec::new(),
            pc_names: BTreeMap::new(),
            left_open: true,
            // 公開のビルドは、聞かずに ssh の設定の全部の PC へつなぎに行かない（ファイルに書いてあればそれに従う）
            auto_enroll: cfg!(flavor = "own"),
            auto_update: false,
            enroll_declined: Vec::new(),
            list_group: "state".to_owned(),
            list_sort: "recent".to_owned(),
            list_stars_first: true,
            list_collapsed: Vec::new(),
            list_show_offline: false,
            list_show_archive: false,
            list_pins: Vec::new(),
            cli_all_days: 0,
            screen_idle_min: SCREEN_IDLE_DEFAULT,
            screen_typing: SCREEN_TYPING_REMOTE.to_owned(),
            screen_win_keys: crate::rawkeys::WinKeys::default().key().to_owned(),
            screen_keys_told: false,
            term_theme: pc_core::screen::THEMES[0].key.to_owned(),
            language: "system".to_owned(),
            typeface: String::new(),
            skin_fonts: BTreeMap::new(),
        }
    }
}

/// 本番の置き場（自分用は `<置き場>\settings.json`・置き場は `consts::data_dir`）。分からなければ None（保存しない）。
pub fn default_path() -> Option<PathBuf> {
    crate::consts::data_dir().map(|d| d.join("settings.json"))
}

/// 手で付ける PC の名前を整える（前後の空白を除き、改行を空白にし、`PC_NAME_MAX` 字で切る）。空になったら None（＝手で付けた名前なし）。
pub fn clean_pc_name(raw: &str) -> Option<String> {
    let one: String = raw.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let t: String = one.trim().chars().take(PC_NAME_MAX).collect();
    let t = t.trim().to_owned();
    (!t.is_empty()).then_some(t)
}

/// 読む。無い・壊れている時は既定の値（`Ok` ではなく値そのまま返す＝起動を止めない）。
/// 1項目の型が違うだけ（例: `dark` が文字）なら、その項目だけ既定にして、読めた項目は残す。
pub fn load(path: &Path) -> Settings {
    let Some(map) = crate::bad_file::read_object(path) else {
        return Settings::default();
    };
    let mut s = Settings::default();
    // 項目ごとに読む（読めない項目は既定のまま）
    fn field<T: serde::de::DeserializeOwned>(map: &serde_json::Map<String, serde_json::Value>, key: &str, into: &mut T) {
        if let Some(v) = map.get(key).and_then(|v| serde_json::from_value(v.clone()).ok()) {
            *into = v;
        }
    }
    field(&map, "version", &mut s.version);
    field(&map, "skin", &mut s.skin);
    field(&map, "dark", &mut s.dark);
    field(&map, "send_key", &mut s.send_key);
    field(&map, "notify", &mut s.notify);
    field(&map, "font_body", &mut s.font_body);
    field(&map, "font_mono", &mut s.font_mono);
    field(&map, "font_size", &mut s.font_size);
    field(&map, "size_heading", &mut s.size_heading);
    field(&map, "size_small", &mut s.size_small);
    field(&map, "size_button", &mut s.size_button);
    field(&map, "size_code", &mut s.size_code);
    field(&map, "font_weight", &mut s.font_weight);
    // 古い版は見出し・小さい字は本文との比で動いていた＝大きさのスライドの無い古い設定は、その大きさのまま（本文の 16 に対する比）を引き継ぐ
    if !map.contains_key("size_heading") && !map.contains_key("size_small") && s.font_size != FONT_SIZE_DEFAULT {
        let pct = (s.font_size as f32 * 100.0 / FONT_SIZE_DEFAULT as f32).round() as u32;
        (s.size_heading, s.size_small, s.size_button, s.size_code) = (pct, pct, pct, pct);
    }
    field(&map, "zoom", &mut s.zoom);
    field(&map, "conv_width", &mut s.conv_width);
    field(&map, "detail_level", &mut s.detail_level);
    field(&map, "pc_last_connected", &mut s.pc_last_connected);
    field(&map, "pc_order", &mut s.pc_order);
    field(&map, "pc_names", &mut s.pc_names);
    field(&map, "left_open", &mut s.left_open);
    field(&map, "auto_enroll", &mut s.auto_enroll);
    field(&map, "auto_update", &mut s.auto_update);
    field(&map, "enroll_declined", &mut s.enroll_declined);
    field(&map, "list_group", &mut s.list_group);
    field(&map, "list_sort", &mut s.list_sort);
    field(&map, "list_stars_first", &mut s.list_stars_first);
    field(&map, "list_collapsed", &mut s.list_collapsed);
    field(&map, "list_show_offline", &mut s.list_show_offline);
    field(&map, "list_show_archive", &mut s.list_show_archive);
    // ピンは 1 つずつ読む（壊れた 1 つだけ飛ばし、読めた物は残す・配列でなければ既定）
    if let Some(serde_json::Value::Array(items)) = map.get("list_pins") {
        s.list_pins = items.iter().filter_map(|v| serde_json::from_value::<ListPin>(v.clone()).ok()).collect();
    }
    field(&map, "cli_all_days", &mut s.cli_all_days);
    field(&map, "screen_idle_min", &mut s.screen_idle_min);
    if !SCREEN_IDLE_MINUTES.contains(&s.screen_idle_min) {
        s.screen_idle_min = SCREEN_IDLE_DEFAULT;
    }
    field(&map, "screen_typing", &mut s.screen_typing);
    if s.screen_typing != SCREEN_TYPING_LOCAL {
        s.screen_typing = SCREEN_TYPING_REMOTE.to_owned();
    }
    field(&map, "screen_win_keys", &mut s.screen_win_keys);
    s.screen_win_keys = crate::rawkeys::WinKeys::from_key(&s.screen_win_keys).key().to_owned(); // 知らない字は「いつも」
    field(&map, "screen_keys_told", &mut s.screen_keys_told);
    field(&map, "term_theme", &mut s.term_theme);
    field(&map, "language", &mut s.language);
    field(&map, "typeface", &mut s.typeface);
    s.language = pc_core::i18n::Pref::from_key(&s.language).key().to_owned(); // 知らない鍵は端末に合わせる
    s.typeface = crate::fonts::Typeface::from_key(&s.typeface).key(); // 知らない鍵・おかしなファイル名は標準
    s.term_theme = pc_core::screen::theme(&s.term_theme).key.to_owned(); // 知らない鍵は既定
    // 手で書き換えられても、サーバーが知らない日数は言わない（言うと接続ごと切られる）＝選び肢の外は「動いている会話だけ」
    if !pc_core::proto::CLI_ALL_DAYS.contains(&s.cli_all_days) {
        s.cli_all_days = 0;
    }
    // 畳みの覚えは重複・空を捨て、上限で切る
    let mut seen = std::collections::HashSet::new();
    s.list_collapsed.retain(|k| !k.trim().is_empty() && seen.insert(k.clone()));
    s.list_collapsed.truncate(LIST_COLLAPSED_MAX);
    // ピン留めも同じ（前後の空白を除き・空・重複は捨て、PC ごとの上限を越えたら「最後に見えた時刻」が古い物から忘れる・未来の時刻は今に直す）
    s.list_pins = clean_pins(std::mem::take(&mut s.list_pins), wall_clock_ms());
    // 並びと名前は手で書き換えられても落ちない形に整える（重複・空の id は捨てる・名前は前後の空白を除き長さを切る・空の名前は捨てる）
    let mut seen = std::collections::HashSet::new();
    s.pc_order.retain(|id| !id.trim().is_empty() && seen.insert(id.clone()));
    let mut seen = std::collections::HashSet::new();
    s.enroll_declined.retain(|id| !id.trim().is_empty() && seen.insert(id.clone()));
    s.pc_names = std::mem::take(&mut s.pc_names).into_iter().filter_map(|(id, n)| clean_pc_name(&n).map(|n| (id, n))).collect();
    // 手で書き換えられた範囲の外の値は、端へ寄せる（極端な字の大きさ・拡大率で画面が使えなくなるのを防ぐ）
    s.font_size = s.font_size.clamp(FONT_SIZE_MIN, FONT_SIZE_MAX);
    for v in [&mut s.size_heading, &mut s.size_small, &mut s.size_button, &mut s.size_code] {
        *v = (*v).clamp(SIZE_PCT_MIN, SIZE_PCT_MAX);
    }
    // 古い版の「太い」（1）は、今の段 3（太い字）
    if s.version < 2 && s.font_weight >= 1 {
        s.font_weight = 3;
    }
    s.font_weight = s.font_weight.min(crate::weight::MAX);
    s.version = 2;
    s.zoom = s.zoom.clamp(ZOOM_MIN, ZOOM_MAX);
    // スキンごとの字（形の違うスキンは飛ばす・形の違う項目は今のスキンの値）
    if let Some(serde_json::Value::Object(all)) = map.get("skin_fonts") {
        for (key, v) in all {
            let serde_json::Value::Object(one) = v else { continue };
            let mut f = s.skin_font();
            field(one, "typeface", &mut f.typeface);
            field(one, "font_body", &mut f.font_body);
            field(one, "font_mono", &mut f.font_mono);
            field(one, "font_weight", &mut f.font_weight);
            field(one, "font_size", &mut f.font_size);
            field(one, "size_heading", &mut f.size_heading);
            field(one, "size_small", &mut f.size_small);
            field(one, "size_button", &mut f.size_button);
            field(one, "size_code", &mut f.size_code);
            f.tidy();
            s.skin_fonts.insert(key.clone(), f);
        }
    }
    s
}

/// 書く（同じフォルダの一時ファイルへ書き、`sync_all` でディスクへ出してから入れ替える）。
pub fn save(path: &Path, s: &Settings) -> std::io::Result<()> {
    if crate::bad_file::blocked(path) {
        return Ok(()); // 起動の時に読めなかった＝上書きしない
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    let body = serde_json::to_vec_pretty(s).map_err(std::io::Error::other)?;
    {
        use std::io::Write;
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(&body)?;
        f.sync_all()?; // 入れ替えの前に中身をディスクへ（電源が落ちて空のファイルが残るのを避ける）
    }
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("tact-settings-{}-{}", std::process::id(), name));
        let _ = std::fs::remove_dir_all(&d);
        d.join("own").join("tact").join("settings.json")
    }

    #[test]
    fn save_then_load_round_trips_and_creates_folders() {
        let p = tmp("rt");
        let mut s = Settings::default();
        s.skin = "flat_warm".into();
        s.dark = false;
        s.send_key = "enter".into();
        s.notify = false;
        s.font_body = "meiryo.ttc#0".into();
        s.font_mono = "consola.ttf#0".into();
        s.font_size = 20;
        s.zoom = 125;
        s.conv_width = "wide".into();
        s.detail_level = "all".into();
        s.pc_last_connected.insert("pc1".into(), 1_796_871_000_000);
        s.pc_order = vec!["b".into(), "a".into()];
        s.pc_names.insert("a".into(), "うちの PC（2階）".into());
        s.left_open = false;
        save(&p, &s).unwrap();
        assert_eq!(load(&p), s);
        // 書いてから入れ替え＝一時ファイルは残らない
        assert!(!p.with_extension("json.tmp").exists());
    }

    #[test]
    fn pc_order_and_names_survive_a_restart_old_files_have_none_and_broken_ones_do_not_crash() {
        // 古い設定（この項目が無い）は空で読める＝並びはサーバーの登録順・名前はサーバーの名乗り
        let p = tmp("pcprefs-old");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, br#"{"skin":"flat_warm"}"#).unwrap();
        let s = load(&p);
        assert!(s.pc_order.is_empty() && s.pc_names.is_empty());
        // 型が違う項目だけ空に戻る（読めた他の項目は残る）
        std::fs::write(&p, br#"{"skin":"flat_warm","pc_order":5,"pc_names":["x"],"dark":false}"#).unwrap();
        let s = load(&p);
        assert!(s.pc_order.is_empty() && s.pc_names.is_empty() && s.skin == "flat_warm" && !s.dark);
        std::fs::write(&p, br#"{"pc_order":["a",1,"b"],"pc_names":{"a":"x","b":7}}"#).unwrap();
        let s = load(&p);
        assert!(s.pc_order.is_empty() && s.pc_names.is_empty(), "要素の型が1つでも違えばその項目だけ捨てる: {s:?}");
        // 重複・空の id は捨て、名前は前後の空白と改行を整え、空の名前は捨て、長い名前は切る
        let long = "あ".repeat(PC_NAME_MAX + 10);
        let body = format!(r#"{{"pc_order":["a","","a","b"," "],"pc_names":{{"a":"  うち\n2階  ","b":"   ","c":"{long}"}}}}"#);
        std::fs::write(&p, body.as_bytes()).unwrap();
        let s = load(&p);
        assert_eq!(s.pc_order, ["a", "b"]);
        assert_eq!(s.pc_names.get("a").map(String::as_str), Some("うち 2階"));
        assert!(!s.pc_names.contains_key("b"), "空の名前は手で付けた名前なし");
        assert_eq!(s.pc_names["c"].chars().count(), PC_NAME_MAX);
        // 書いて読むと同じ（4 字を超える名前もそのまま）
        let mut t = Settings::default();
        t.pc_order = vec!["x".into()];
        t.pc_names.insert("x".into(), "工場の 2 階の PC".into());
        save(&p, &t).unwrap();
        assert_eq!(load(&p), t);
    }

    #[test]
    fn left_open_defaults_to_open_survives_a_restart_and_a_wrong_type_falls_back_to_open() {
        let p = tmp("left-open");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        // 古い設定（この項目が無い）は開いている
        std::fs::write(&p, br#"{"skin":"flat_warm","dark":false}"#).unwrap();
        let s = load(&p);
        assert!(s.left_open && s.skin == "flat_warm" && !s.dark);
        // 閉じた形を書いて読むと閉じている
        std::fs::write(&p, br#"{"left_open":false}"#).unwrap();
        assert!(!load(&p).left_open);
        let mut t = Settings::default();
        assert!(t.left_open);
        t.left_open = false;
        save(&p, &t).unwrap();
        assert_eq!(load(&p), t);
        // 型が違えば開いている（読めた他の項目は残る）
        std::fs::write(&p, br#"{"left_open":"no","dark":false}"#).unwrap();
        let s = load(&p);
        assert!(s.left_open && !s.dark);
    }

    #[test]
    fn auto_enroll_defaults_by_the_build_follows_the_file_and_survives_a_restart() {
        let p = tmp("auto-enroll");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        // 項目が無ければ組みの既定（自分用は入・公開は切）・消した台の覚えは空
        let by_build = crate::consts::CURRENT.name == "own";
        std::fs::write(&p, br#"{"skin":"flat_warm"}"#).unwrap();
        let s = load(&p);
        assert!(s.auto_enroll == by_build && s.enroll_declined.is_empty());
        assert_eq!(load(&p.with_file_name("none.json")).auto_enroll, by_build, "設定が無い初回も同じ");
        // 書いてあれば、組みに関係なく従う
        std::fs::write(&p, br#"{"auto_enroll":true}"#).unwrap();
        assert!(load(&p).auto_enroll);
        // 切った形・消した台の覚えを書いて読む（重複と空は整える）
        std::fs::write(&p, br#"{"auto_enroll":false,"enroll_declined":["a","a"," ","b"]}"#).unwrap();
        let s = load(&p);
        assert!(!s.auto_enroll);
        assert_eq!(s.enroll_declined, vec!["a".to_owned(), "b".to_owned()]);
        let mut t = Settings::default();
        t.auto_enroll = false;
        t.enroll_declined = vec!["x".into()];
        save(&p, &t).unwrap();
        assert_eq!(load(&p), t);
        // 型が違えば組みの既定（読めた他の項目は残る）
        std::fs::write(&p, br#"{"auto_enroll":"no","enroll_declined":5,"dark":false}"#).unwrap();
        let s = load(&p);
        assert!(s.auto_enroll == by_build && s.enroll_declined.is_empty() && !s.dark);
    }

    #[test]
    fn auto_update_defaults_off_and_survives_a_restart() {
        let p = tmp("auto-update");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, br#"{"auto_update":"yes"}"#).unwrap();
        assert!(!load(&p).auto_update, "型が違えば切");
        let mut t = Settings::default();
        assert!(!t.auto_update);
        t.auto_update = true;
        save(&p, &t).unwrap();
        assert!(load(&p).auto_update);
    }

    #[test]
    fn list_view_defaults_for_old_files_round_trips_and_a_wrong_type_falls_back() {
        let p = tmp("list-view");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        // 古い設定（この項目が無い）は状態・最近動いた順・星を上・畳みなし
        std::fs::write(&p, br#"{"skin":"flat_warm"}"#).unwrap();
        let s = load(&p);
        assert_eq!((s.list_group.as_str(), s.list_sort.as_str(), s.list_stars_first, s.list_collapsed.len()), ("state", "recent", true, 0));
        // 書いて読むと同じ
        let mut t = Settings::default();
        t.list_group = "project".into();
        t.list_sort = "name".into();
        t.list_stars_first = false;
        t.list_collapsed = vec!["state:done".into(), "proj:pc1|C:/x".into()];
        save(&p, &t).unwrap();
        assert_eq!(load(&p), t);
        // 型違いはその項目だけ既定（読めた他の項目は残る）・畳みは重複と空を捨てて上限で切る
        std::fs::write(&p, br#"{"list_group":5,"list_sort":"name","list_stars_first":"no","list_collapsed":["a","a"," ","b"],"dark":false}"#).unwrap();
        let s = load(&p);
        assert_eq!((s.list_group.as_str(), s.list_sort.as_str(), s.list_stars_first, s.dark), ("state", "name", true, false));
        assert_eq!(s.list_collapsed, ["a", "b"]);
        let many: Vec<String> = (0..LIST_COLLAPSED_MAX + 50).map(|i| format!("k{i}")).collect();
        std::fs::write(&p, serde_json::to_vec(&serde_json::json!({ "list_collapsed": many })).unwrap()).unwrap();
        assert_eq!(load(&p).list_collapsed.len(), LIST_COLLAPSED_MAX);
    }

    #[test]
    fn offline_choice_and_pins_default_to_hidden_and_none_round_trip_and_survive_bad_values() {
        let p = tmp("offline-pins");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        // 古い設定（この項目が無い）は、オフラインを隠す・ピンなし
        std::fs::write(&p, br#"{"skin":"flat_warm"}"#).unwrap();
        let s = load(&p);
        assert!(!s.list_show_offline && !s.list_show_archive && s.list_pins.is_empty());
        assert!(!Settings::default().list_show_offline && !Settings::default().list_show_archive);
        // 書いて読むと同じ
        let mut t = Settings::default();
        t.list_show_offline = true;
        t.list_show_archive = true;
        t.list_pins = vec![ListPin { pc: "pc1".into(), lid: "local_a".into(), seen: 5 }, ListPin { pc: "pc2".into(), lid: "local_a".into(), seen: 6 }];
        save(&p, &t).unwrap();
        assert_eq!(load(&p), t, "同じ会話の id でも PC が違えば別のピン");
        // 型違いはその項目だけ既定（読めた他の項目は残る）
        std::fs::write(&p, br#"{"list_show_offline":"yes","list_show_archive":3,"list_pins":7,"dark":false}"#).unwrap();
        let s = load(&p);
        assert!(!s.list_show_offline && !s.list_show_archive && s.list_pins.is_empty() && !s.dark);
        std::fs::write(&p, br#"{"list_pins":[{"pc":"x"},"y",{"pc":" pc1 ","lid":" l1 ","seen":9},{"pc":"pc1","lid":"l1","seen":3},{"pc":"pc2","lid":"l2","seen":"x"}],"dark":false}"#).unwrap();
        let s = load(&p);
        assert!(!s.dark);
        assert_eq!(s.list_pins, vec![ListPin { pc: "pc1".into(), lid: "l1".into(), seen: 9 }], "壊れた要素だけ飛ばす・前後の空白は除いて同じ物は 1 つ");
        // 空・重複は捨て、上限は PC ごと（越えたら「最後に見えた」が古い物から忘れる）
        let pin = |i: usize| serde_json::json!({ "pc": "pc1", "lid": format!("l{i}"), "seen": i + 1 });
        let mut v: Vec<serde_json::Value> = (0..LIST_PINS_MAX + 30).map(pin).collect();
        v.push(pin(LIST_PINS_MAX + 29)); // 重複
        v.push(serde_json::json!({ "pc": " ", "lid": "x", "seen": 1 }));
        std::fs::write(&p, serde_json::to_vec(&serde_json::json!({ "list_pins": v })).unwrap()).unwrap();
        let s = load(&p);
        assert_eq!(s.list_pins.len(), LIST_PINS_MAX);
        assert_eq!((s.list_pins[0].lid.as_str(), s.list_pins.last().unwrap().lid.as_str()), ("l30", "l229"));
    }

    #[test]
    fn clean_pins_caps_each_pc_on_its_own_dropping_the_oldest_seen_and_fixes_future_times() {
        let pin = |pc: &str, i: usize, seen: i64| ListPin { pc: pc.into(), lid: format!("l{i}"), seen };
        // pc1 は 200 ちょうど・pc2 は 205＝合計 405 でも pc1 は 1 つも落とさない。pc2 は seen が小さい 5 つ（並びの後ろにあっても）を落とす
        let mut v: Vec<ListPin> = (0..LIST_PINS_MAX).map(|i| pin("pc1", i, 1000 + i as i64)).collect();
        v.extend((0..LIST_PINS_MAX + 5).map(|i| pin("pc2", i, if i >= LIST_PINS_MAX { 1 + (i - LIST_PINS_MAX) as i64 } else { 500 + i as i64 })));
        let out = clean_pins(v, 100_000);
        assert_eq!(out.iter().filter(|p| p.pc == "pc1").count(), LIST_PINS_MAX);
        assert_eq!(out.iter().filter(|p| p.pc == "pc2").count(), LIST_PINS_MAX);
        assert!((LIST_PINS_MAX..LIST_PINS_MAX + 5).all(|i| !out.iter().any(|p| p.pc == "pc2" && p.lid == format!("l{i}"))), "seen が一番古い 5 つを捨てた");
        assert_eq!(out[0].lid, "l0", "並びは変えない");
        // 未来の時刻は今に直す・今が分からない（0）時は直さない
        let f = clean_pins(vec![pin("a", 1, 5_000), pin("a", 2, 50)], 1_000);
        assert_eq!(f.iter().map(|p| p.seen).collect::<Vec<_>>(), [1_000, 50]);
        assert_eq!(clean_pins(vec![pin("a", 1, 5_000)], 0)[0].seen, 5_000);
        // 前後の空白は除き、空は捨てる
        let t = clean_pins(vec![ListPin { pc: " a ".into(), lid: " x ".into(), seen: 1 }, ListPin { pc: "a".into(), lid: "x".into(), seen: 2 }, ListPin { pc: "a".into(), lid: "  ".into(), seen: 3 }], 10);
        assert_eq!(t, vec![ListPin { pc: "a".into(), lid: "x".into(), seen: 1 }]);
    }

    #[test]
    fn cli_all_days_defaults_to_active_only_round_trips_and_keeps_to_the_five_choices() {
        let p = tmp("cli-all-days");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        // 古い設定（この項目が無い）は 0＝動いている会話だけ
        std::fs::write(&p, br#"{"skin":"flat_warm"}"#).unwrap();
        assert_eq!(load(&p).cli_all_days, 0);
        assert_eq!(Settings::default().cli_all_days, 0);
        // 5 つの選び肢は書いて読むと同じ
        for d in pc_core::proto::CLI_ALL_DAYS {
            let mut t = Settings::default();
            t.cli_all_days = d;
            save(&p, &t).unwrap();
            assert_eq!(load(&p).cli_all_days, d);
        }
        // 選び肢の外・型違いは 0（ほかの項目は残る）
        for body in [br#"{"cli_all_days":2,"dark":false}"#.as_slice(), br#"{"cli_all_days":365,"dark":false}"#, br#"{"cli_all_days":"7","dark":false}"#, br#"{"cli_all_days":-1,"dark":false}"#] {
            std::fs::write(&p, body).unwrap();
            let s = load(&p);
            assert_eq!((s.cli_all_days, s.dark), (0, false), "{}", String::from_utf8_lossy(body));
        }
    }

    #[test]
    fn screen_typing_and_windows_keys_default_round_trip_and_ignore_unknown_values() {
        let p = tmp("screen-typing");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        // 古い設定（この項目が無い）は、相手の PC の日本語入力・いつも
        std::fs::write(&p, br#"{"skin":"flat_warm","dark":false}"#).unwrap();
        let s = load(&p);
        assert_eq!((s.screen_typing.as_str(), s.screen_win_keys.as_str(), s.dark), ("remote", "always", false));
        for typing in [SCREEN_TYPING_REMOTE, SCREEN_TYPING_LOCAL] {
            for win in ["always", "fullscreen", "never"] {
                let mut t = Settings::default();
                (t.screen_typing, t.screen_win_keys) = (typing.to_owned(), win.to_owned());
                save(&p, &t).unwrap();
                let got = load(&p);
                assert_eq!((got.screen_typing.as_str(), got.screen_win_keys.as_str()), (typing, win));
            }
        }
        for body in [br#"{"screen_typing":"both","screen_win_keys":"sometimes","dark":false}"#.as_slice(), br#"{"screen_typing":1,"screen_win_keys":null,"dark":false}"#] {
            std::fs::write(&p, body).unwrap();
            let s = load(&p);
            assert_eq!((s.screen_typing.as_str(), s.screen_win_keys.as_str(), s.dark), ("remote", "always", false), "{}", String::from_utf8_lossy(body));
        }
    }

    #[test]
    fn screen_idle_defaults_to_ten_minutes_round_trips_and_keeps_to_the_five_choices() {
        let p = tmp("screen-idle");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        // 古い設定（この項目が無い）は 10 分・ほかの項目は残る
        std::fs::write(&p, br#"{"skin":"flat_warm","dark":false}"#).unwrap();
        let s = load(&p);
        assert_eq!((s.screen_idle_min, s.skin.as_str(), s.dark), (10, "flat_warm", false));
        assert_eq!(Settings::default().screen_idle_min, 10);
        // 5 つの選び肢は書いて読むと同じ
        for m in [5, 10, 30, 60, 0] {
            let mut t = Settings::default();
            t.screen_idle_min = m;
            save(&p, &t).unwrap();
            assert_eq!(load(&p).screen_idle_min, m);
        }
        // 知らない値・型違いは 10 分（ほかの項目は残る）
        for body in [br#"{"screen_idle_min":15,"dark":false}"#.as_slice(), br#"{"screen_idle_min":"30","dark":false}"#, br#"{"screen_idle_min":-1,"dark":false}"#, br#"{"screen_idle_min":null,"dark":false}"#] {
            std::fs::write(&p, body).unwrap();
            let s = load(&p);
            assert_eq!((s.screen_idle_min, s.dark), (10, false), "{}", String::from_utf8_lossy(body));
        }
    }

    #[test]
    fn term_theme_defaults_to_black_round_trips_and_falls_back_for_unknown_keys() {
        let p = tmp("term-theme");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        // 古い設定（この項目が無い）は既定＝黒・グレー
        std::fs::write(&p, br#"{"skin":"flat_warm"}"#).unwrap();
        assert_eq!(load(&p).term_theme, "default");
        assert_eq!(Settings::default().term_theme, "default");
        for th in pc_core::screen::THEMES {
            let mut t = Settings::default();
            t.term_theme = th.key.to_owned();
            save(&p, &t).unwrap();
            assert_eq!(load(&p).term_theme, th.key);
        }
        // 知らない鍵・型違いは既定（ほかの項目は残る）
        for body in [br#"{"term_theme":"pink","dark":false}"#.as_slice(), br#"{"term_theme":3,"dark":false}"#] {
            std::fs::write(&p, body).unwrap();
            let s = load(&p);
            assert_eq!((s.term_theme.as_str(), s.dark), ("default", false), "{}", String::from_utf8_lossy(body));
        }
    }

    #[test]
    fn missing_or_broken_file_gives_defaults_and_old_files_still_load() {
        let p = tmp("broken");
        assert_eq!(load(&p), Settings::default());
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, b"{ not json").unwrap();
        assert_eq!(load(&p), Settings::default());
        // 足りない項目は既定・知らない項目は読み飛ばす（版が変わっても前の設定が生きる）
        std::fs::write(&p, br#"{"dark":false,"future_thing":1}"#).unwrap();
        let s = load(&p);
        assert!(!s.dark);
        assert!(s.notify && s.skin == crate::ui::skin_data::DEFAULT_KEY);
    }

    #[test]
    fn one_field_of_the_wrong_type_does_not_reset_the_others() {
        let p = tmp("partial");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, br#"{"skin":"flat_warm","dark":"yes","send_key":"enter","notify":false,"pc_last_connected":{"pc1":5,"bad":"x"}}"#).unwrap();
        let s = load(&p);
        assert_eq!((s.skin.as_str(), s.send_key.as_str(), s.notify), ("flat_warm", "enter", false), "読めた項目は残る");
        assert!(s.dark, "型違いの項目だけ既定（暗い画面）");
        assert!(s.pc_last_connected.is_empty(), "入れ子の型違いはその項目ぜんぶ既定");
        // 配列・文字など、オブジェクトでない物は全部既定
        std::fs::write(&p, b"[1,2]").unwrap();
        assert_eq!(load(&p), Settings::default());
    }

    #[test]
    fn display_settings_default_for_old_files_clamp_when_out_of_range_and_ignore_wrong_types() {
        let p = tmp("display");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        // 前の版の設定（字・大きさ・拡大の項目が無い）はそのまま読めて、その項目は既定
        std::fs::write(&p, br#"{"version":1,"skin":"flat_warm","dark":false,"send_key":"enter","notify":false}"#).unwrap();
        let s = load(&p);
        assert_eq!((s.font_body.as_str(), s.font_mono.as_str(), s.font_size, s.zoom), ("", "", 16, 100));
        assert_eq!((s.skin.as_str(), s.dark), ("flat_warm", false), "前からある項目は残る");
        // 範囲の外は端へ寄せる
        std::fs::write(&p, br#"{"font_size":99,"zoom":5000}"#).unwrap();
        let s = load(&p);
        assert_eq!((s.font_size, s.zoom), (FONT_SIZE_MAX, ZOOM_MAX));
        std::fs::write(&p, br#"{"font_size":1,"zoom":0}"#).unwrap();
        let s = load(&p);
        assert_eq!((s.font_size, s.zoom), (FONT_SIZE_MIN, ZOOM_MIN));
        // 型が違う値（文字・負の数・小数）はその項目だけ既定
        std::fs::write(&p, br#"{"font_body":5,"font_size":"big","zoom":-3,"font_mono":"consola.ttf#0"}"#).unwrap();
        let s = load(&p);
        assert_eq!((s.font_body.as_str(), s.font_size, s.zoom, s.font_mono.as_str()), ("", 16, 100, "consola.ttf#0"));
        // 保存の中に字の置き場の道は入らない（鍵はファイル名と番号だけ）
        let mut s = Settings::default();
        s.font_body = "meiryo.ttc#0".into();
        let json = serde_json::to_string(&s).unwrap();
        assert!(!json.contains("Windows") && !json.contains('\\') && !json.contains("C:/"), "{json}");
    }

    #[test]
    fn conversation_width_defaults_to_standard_for_old_files_and_ignores_a_wrong_type() {
        let p = tmp("convwidth");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        assert_eq!(Settings::default().conv_width, "standard");
        std::fs::write(&p, br#"{"skin":"flat_warm"}"#).unwrap();
        assert_eq!(load(&p).conv_width, "standard", "前の版の設定（項目が無い）は標準");
        std::fs::write(&p, br#"{"conv_width":"full"}"#).unwrap();
        assert_eq!(load(&p).conv_width, "full");
        std::fs::write(&p, br#"{"conv_width":5,"zoom":125}"#).unwrap();
        let s = load(&p);
        assert_eq!((s.conv_width.as_str(), s.zoom), ("standard", 125), "型違いはその項目だけ既定");
    }

    #[test]
    fn detail_level_defaults_to_normal_for_old_files_and_ignores_a_wrong_type() {
        let p = tmp("detaillevel");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        assert_eq!(Settings::default().detail_level, "normal");
        std::fs::write(&p, br#"{"skin":"flat_warm"}"#).unwrap();
        assert_eq!(load(&p).detail_level, "normal", "前の版の設定（項目が無い）は普通");
        std::fs::write(&p, br#"{"detail_level":"all"}"#).unwrap();
        assert_eq!(load(&p).detail_level, "all");
        std::fs::write(&p, br#"{"detail_level":3,"zoom":125}"#).unwrap();
        let s = load(&p);
        assert_eq!((s.detail_level.as_str(), s.zoom), ("normal", 125), "型違いはその項目だけ既定");
    }

    #[test]
    fn no_secret_field_exists() {
        let json = serde_json::to_string(&Settings::default()).unwrap();
        for bad in ["\"key\"", "\"pin\"", "token", "password", "secret"] {
            assert!(!json.contains(bad), "{bad} が設定に入っている: {json}");
        }
    }

    #[test]
    fn per_skin_fonts_round_trip_skip_broken_entries_and_old_files_have_none() {
        let p = tmp("skin-fonts");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        // 前の版の設定（この項目が無い）は空
        std::fs::write(&p, br#"{"skin":"flat_warm","font_size":20,"typeface":"klee"}"#).unwrap();
        let s = load(&p);
        assert!(s.skin_fonts.is_empty() && s.font_size == 20 && s.typeface == "klee", "{s:?}");
        // 書いて読むと同じ（一番上の項目は今までどおりの名前で残る）
        let mut t = Settings::default();
        t.typeface = "klee".into();
        t.skin_fonts.insert("washi".into(), t.skin_font());
        t.skin_fonts.insert("my_skin".into(), SkinFont { font_size: 22, size_code: 120, font_weight: 3, font_body: "meiryo.ttc#0".into(), ..t.skin_font() });
        save(&p, &t).unwrap();
        assert_eq!(load(&p), t);
        let raw: serde_json::Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
        assert_eq!((raw["typeface"].as_str(), raw["font_size"].as_u64()), (Some("klee"), Some(16)), "前の版が読む項目");
        // 壊れたスキンは飛ばす・壊れた項目は今のスキンの値・範囲の外は端へ・知らない書体は標準
        std::fs::write(&p, br#"{"font_size":20,"skin_fonts":{"a":7,"b":{"font_size":"big","size_small":900,"typeface":"sosho"},"c":{"font_size":1,"size_code":130}}}"#).unwrap();
        let s = load(&p);
        assert_eq!(s.skin_fonts.keys().collect::<Vec<_>>(), ["b", "c"]);
        let b = &s.skin_fonts["b"];
        assert_eq!((b.font_size, b.size_small, b.typeface.as_str()), (20, SIZE_PCT_MAX, ""));
        assert_eq!((s.skin_fonts["c"].font_size, s.skin_fonts["c"].size_code), (FONT_SIZE_MIN, 130));
        std::fs::write(&p, br#"{"skin_fonts":[1],"dark":false}"#).unwrap();
        let s = load(&p);
        assert!(s.skin_fonts.is_empty() && !s.dark);
    }

    #[test]
    fn language_and_typeface_default_save_and_fall_back_when_odd() {
        let p = tmp("lang-face");
        let d = Settings::default();
        assert_eq!((d.language.as_str(), d.typeface.as_str()), ("system", ""));
        let mut s = Settings::default();
        s.language = "en".into();
        s.typeface = "kaisei".into();
        save(&p, &s).unwrap();
        assert_eq!(load(&p), s);
        // 前の版の設定（この2つが無い）は既定
        std::fs::write(&p, br#"{"dark":false}"#).unwrap();
        let old = load(&p);
        assert_eq!((old.language.as_str(), old.typeface.as_str()), ("system", ""));
        // 手で書き換えた知らない値・おかしなファイル名は既定へ
        std::fs::write(&p, br#"{"language":"fr","typeface":"file:..\\evil.ttf"}"#).unwrap();
        let odd = load(&p);
        assert_eq!((odd.language.as_str(), odd.typeface.as_str()), ("system", ""));
        std::fs::write(&p, br#"{"language":5,"typeface":"file:sosho.ttf"}"#).unwrap();
        let mixed = load(&p);
        assert_eq!((mixed.language.as_str(), mixed.typeface.as_str()), ("system", "file:sosho.ttf"), "型の違う項目だけ既定・読めた項目は残る");
        let _ = std::fs::remove_dir_all(p.parent().unwrap().parent().unwrap().parent().unwrap());
    }

}
