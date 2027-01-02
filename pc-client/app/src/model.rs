//! 画面へ渡すデータの形。**画面（ui/）はここの型だけを見て描く**。
//!
//! 約束: この形は Claude（メインの会話）が決める。画面を書く側（Antigravity）は変えない（足したい時は頼む）。
//! 値の出どころはサーバーの行（pc-remote 会話のパネル・モデルと使用量・通知と差分）。
//! 今は `fake.rs` の偽のデータが入る。後で core（本物のサーバー）が同じ形で渡す。
//! 時刻は Unix 時間のミリ秒（`*_ms`）。「経過」は画面が `Model::now_ms` との差で出す（`elapsed_label`）。

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use eframe::egui::ColorImage;
use pc_core::i18n::{t, tf, tn};
use pc_core::proto::{CursorAt, Monitor};

// ---------------------------------------------------------------- 全体

/// 画面が見るデータの全部。1フレームの間は読むだけ。
#[derive(Clone, Debug, Default)]
pub struct Model {
    /// 「今」（ミリ秒）。経過時間の計算の基準（試験では固定する）。
    pub now_ms: i64,
    /// つないでいる PC（左の一覧の PC ごとの見出し）。
    pub pcs: Vec<Pc>,
    /// 全部の PC の会話の一覧（並びはサーバーの「新しく動いた順」）。
    pub sessions: Vec<Session>,
    /// 会話の id → その会話の中身。開いた事のある会話だけ入っていてよい（無ければ「読み込み中」）。
    pub details: HashMap<String, SessionDetail>,
    /// アカウントごとの使用量の枠（5時間・週）。サイドバーの「コンテキスト使用量」タブで使う。
    pub accounts: Vec<AccountUsage>,
    /// PC の id → その PC がサーバーから受け取った使用量の枠（枠の名前はサーバーの言葉のまま）。ステータスバーが「今の会話の PC の分」を出す。
    /// `accounts` は全部の PC を混ぜた物（サイドバー用）・こちらは PC ごと。
    pub pc_usage: HashMap<String, Vec<PcUsage>>,
    /// PC の id → その PC のサーバーが言った「種類ごとのできる事の表」（caps `clicap`・PC ごと・接続ごと＝切れたら空）。無い PC・古いサーバーは今までの決め打ちで描く。
    pub ai_caps: HashMap<String, AiCaps>,
    /// できる事の旗（ボタンを押せるか）。全部の力の版は全部 true（サーバーが言わない能力だけ false）。
    pub caps: Caps,
    /// 枠に開いている会話ごとの旗（会話の id → その会話の PC・種類・状態で決めた物）。分割表示で、枠ごとの入力欄・カードが自分の会話の旗で描くための物。
    /// `caps` はフォーカスの枠の会話の旗＝他の枠の入力欄は使わない。ここに無い会話は `caps_for` が `caps` へ戻る（偽のデータ・試験）。
    pub pane_caps: HashMap<String, Caps>,
    /// 種類の表（`ai_caps`）を当てない会話の id＝アプリの会話（Codex のアプリ・Antigravity のアプリ・Claude のアプリ。許可待ちの間だけ付く印 `l` のカードも、`can` に `stop` が無ければここ）。
    /// サーバーが起こした CLI の会話と cliall のカードだけが表の行（`side` 等）を引く＝許可待ちの間だけ見出しが出入りしない（スマホの `Conv.Item.kind()` と同じ）。偽のデータは空＝全部が引く。
    pub app_ids: HashSet<String>,
    /// PC の id → その PC の会話のうち、転送を受けられる会話の id（サーバーの `can` が `send` を言う会話・caps `xfwd`＝会話どうしの転送を言う PC だけ・つながっている間だけ）。
    /// 入っていない PC（古いサーバー・つながっていない・偽のデータ）では、返事の右クリックに「転送」を出さない。
    pub fwd_targets: HashMap<String, HashSet<String>>,
    /// 「新しい会話」の画面の候補（フォルダ・モデルとエフォートの表・権限）。
    pub new_session: NewSessionOptions,
    /// 同時に1つの会話しか追えない古いサーバー（caps に `mwatch` が無い・`watch` は1本の接続に1会話）の PC の id。`mwatch` を言うサーバーの PC・偽のデータは入らない（どの会話も見える）。
    /// 入っている PC の会話を複数の枠に開いても、最近フォーカスを当てた枠の1つだけが新しくなる（ほかの枠は最後に受けた分を見せる）。
    pub one_watch_pcs: HashSet<String>,
    /// 右のサイドバーの行（使用量）を送らないサーバーの PC の id（caps に `side` が無い古いサーバー）。この PC の会話にはコンテキストの輪を出さない。
    pub no_ctx_pcs: HashSet<String>,
    /// PC のターミナルを使える PC の id（つながっていて、サーバーが caps `term2` を言う＝この PC 版の連携キーに admin が付いている・PC の config が `"term": true`）。
    /// 空の間は「ターミナル」のボタンを出さない。偽のデータは入らない。
    pub term_pcs: Vec<String>,
    /// そのうち、会話の続きをこのターミナルの中で開ける PC（サーバーが caps `tconv` を言う・サーバー）。入っていない PC の「ターミナルで開く」は今まで通り別のウィンドウ（`topen`）。
    pub term_conv_pcs: Vec<String>,
    /// 開いている PC のターミナル（右のサイドバーの「ターミナル」のタブに出す・一度に 1 つ）。中身はメモリだけ（ファイル・記録に残さない）。
    pub term: Option<TermView>,
    /// 手で分けるプロジェクト（サーバー・caps `proj`）: PC の id → その PC のプロジェクトと会話の割り当て。**サーバーが proj を言い、全部を 1 度受けた PC だけ入る**
    /// （古いサーバー・つないだばかりの PC は入らない＝その PC の会話は未分類に出し、「プロジェクトへ移動」は灰色）。PC が落ちている間も中身は残す（群が消えない）。
    /// 偽のデータは空。
    pub projects: HashMap<String, PcProjects>,
    /// 会話のアーカイブ（サーバー・caps `arch`）: PC の id → その PC のアーカイブした会話。**サーバーが arch を言い、全部を 1 度受けた PC だけ入る**
    /// （古いサーバー・つないだばかりの PC は入らない＝「アーカイブ」の項目を出さない）。PC が落ちている間も中身は残す。偽のデータは空。
    pub archive: HashMap<String, PcArchive>,
    /// 会話の一覧を 1 度でも受け取った PC の id（起動してから）。ピン留めの 90 日の捨ては、ここに入った PC の分だけ
    /// （一覧をまだ受け取っていない PC・一覧が空の PC で「一覧に無い」と決めつけない）。偽のデータは全部の PC。
    pub listed_pcs: HashSet<String>,
    /// PC の id → その PC の画面共有（右のサイドバーの「画面共有」のタブ）。入っていない PC は「つながっていない」として出す。
    pub screens: HashMap<String, ScreenShare>,
}

// ---------------------------------------------------------------- 画面共有

/// PC の画面を映せるか。映せない訳は欄にそのまま出す。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScreenState {
    /// まだつながっていない。
    #[default]
    Offline,
    /// つながっていたが切れた（映していたら止まった）。
    Cut,
    /// この PC 自身（合わせ鏡になるので映さない）。
    Own,
    /// サーバーが画面共有（caps `screen`）を言わない。
    Old,
    /// 映せる。
    Ready,
}

/// 1 つの PC の画面共有。
#[derive(Clone, Debug, Default)]
pub struct ScreenShare {
    pub state: ScreenState,
    /// 画面の並び（2 枚以上の時だけ・左から）。
    pub monitors: Vec<Monitor>,
    /// 映し始めたのに、しばらく 1 枚も届かない（相手の画面がロック中・撮れない画面など）。
    pub late: bool,
    /// 戻した一番新しい 1 枚（戻しのスレッドが入れ、画面が読む）。
    pub picture: Arc<PictureSlot>,
    /// 見ている範囲だけを頼めるサーバー（画面は拡大した時に `ScreenWatch::roi` を書く）。
    pub roi: bool,
    /// マウスとキーで操作できるサーバー（caps `pckeys`）。
    pub keys: bool,
    /// サーバーが「撮れない」と言っている（ロック・管理者の確認の画面など）。
    pub blocked: bool,
    /// 相手の矢印の場所（出ていない・範囲の外・分からない時は None）。
    pub cursor: Option<CursorAt>,
    /// サーバーが操作を受けなかった知らせ: （数え, 訳の語）。数えが進んだら新しい知らせ。
    pub note: Option<(u32, String)>,
    /// 物理キーをそのまま送れるサーバー（caps `rawkeys`）。
    pub raw: bool,
    /// 直接入力の間の、相手の日本語入力の入切（分からない時は None）。
    pub ime: Option<bool>,
    /// 動画で送れるサーバー（caps `pcvideo`）の時だけ Some。偽＝この PC で戻せなかった（静止画で映している）。
    pub video: Option<bool>,
    /// 今の道が Tailscale の住所（映り方の行で言う）。
    pub tailscale: bool,
    /// 操作はできるが、動画も直接入力も言わない古いサーバー（新しくすると使える、と 1 回言う）。
    pub outdated: bool,
}

/// 画像の上の 1 点（`frame`＝サーバーの画像の番号・`x`・`y`＝その画像の画素）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScreenPoint {
    pub frame: u64,
    pub x: u32,
    pub y: u32,
}

/// 画面共有の欄で打たれた操作（描いた所が積み、見回りが関所を通してサーバーへ送る）。
#[derive(Clone, PartialEq)]
pub enum ScreenOp {
    /// 矢印を動かす（押しているものがあれば、押したまま）。
    Move(ScreenPoint),
    /// 左（`left`）か右を押す。`ctrl`・`shift`＝押した時の手元の修飾。
    Press { at: ScreenPoint, left: bool, ctrl: bool, shift: bool },
    /// 離す。`at`＝離した所（画像が無ければ None）。
    Release { at: Option<ScreenPoint>, left: bool },
    /// ホイール（1/120 段・縦は + で上・横は + で右）。
    Wheel { at: ScreenPoint, v: i32, h: i32, ctrl: bool, shift: bool },
    /// 手元の Ctrl・Shift の今（離れた物は相手でも離す）。
    Mods { ctrl: bool, shift: bool },
    /// 特別なキーと組（`name` は `pc_core::proto::KEY_NAMES`）。
    Key { ctrl: bool, alt: bool, shift: bool, win: bool, name: &'static str },
    /// 打った字・確定した日本語。
    Text(String),
    /// 手元でコピーした字を相手へ入れる。
    Paste(String),
    /// この回は直接入力（物理キーをそのまま送る）で操作している。`hwnd`＝拾うウィンドウ・`send_win`＝Win・Alt+Tab も相手へ。
    Direct { hwnd: isize, send_win: bool },
}

/// 打った字・キーは出さない（記録に残さない）。
impl std::fmt::Debug for ScreenOp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ScreenOp::Move(at) => write!(f, "Move({at:?})"),
            ScreenOp::Press { at, left, .. } => write!(f, "Press({at:?}, left: {left})"),
            ScreenOp::Release { left, .. } => write!(f, "Release(left: {left})"),
            ScreenOp::Wheel { .. } => f.write_str("Wheel"),
            ScreenOp::Mods { .. } => f.write_str("Mods"),
            ScreenOp::Key { .. } => f.write_str("Key"),
            ScreenOp::Text(_) => f.write_str("Text"),
            ScreenOp::Paste(_) => f.write_str("Paste"),
            ScreenOp::Direct { send_win, .. } => write!(f, "Direct(send_win: {send_win})"),
        }
    }
}

/// 画面がこの回に「この PC の画面を見ている」と書く物（描いた所が書き、見回りが取り出してサーバーへ言う）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScreenWatch {
    /// 欄の実際の画素数（画像の長い辺）。
    pub width: u32,
    /// 選んだ画面の番号（None＝主の画面）。
    pub mon: Option<u8>,
    /// 描いた画像の番号（「受けた」と言う）。
    pub shown: Option<u64>,
    /// 見ている範囲だけを頼む（全体を `ROI_UNIT` とした x,y,w,h・`width` はその切った画像の長い辺。None＝範囲の全体）。
    pub roi: Option<[u16; 4]>,
    /// この回に、この PC を操作している欄がある（「操作する」を選び、欄にフォーカスがあり、ウィンドウも前にある）。偽なら操作の行は送らず、押している物を離す。
    pub operate: bool,
    /// この回に、この PC の欄が「見る」で出ている（相手の矢印を描く）。この間だけ `cur` の届くたびに（毎秒 20 回まで）描き直す。
    pub arrow: bool,
}

/// 戻した画面の画像 1 枚。`Debug` に中身は出さない。
pub struct Picture {
    /// 置くたびに変わる番（画面が「新しい画像か」を見る）。
    pub seq: u64,
    /// サーバーの画像の番号（「受けた」と言う番号）。
    pub frame_id: u64,
    pub image: Arc<ColorImage>,
    /// 画像がどの範囲の画像か（caps `pckeys` のサーバーだけ・None＝範囲の全体で、相手の画面の大きさは分からない）。
    pub area: Option<pc_core::proto::Area>,
    /// 動画の 1 枚（偽は静止画）。
    pub video: bool,
    /// 遅れの元: この画像を受け始めた時と、サーバーが撮ってから送り始めるまで（ms）。言わないサーバーは None。
    pub age: Option<(Instant, u32)>,
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Picture {{ seq: {}, frame_id: {}, size: {:?} }}", self.seq, self.frame_id, self.image.resolution())
    }
}

#[derive(Debug, Default)]
struct PictureState {
    /// 捨てた回数（戻している間に捨てられた画像を、後から置かない）。
    generation: u64,
    picture: Option<Arc<Picture>>,
    /// 出せなかった一番新しい画像の番号（これも「受けた」と言わないと、サーバーが次の画像を作らない）。
    rejected: Option<u64>,
    /// 一番新しい画像が壊れていた・大きすぎた。
    bad: bool,
}

/// 「一番新しい 1 枚」の置き場（戻しのスレッド → 画面）。
#[derive(Debug, Default)]
pub struct PictureSlot(Mutex<PictureState>);

impl PictureSlot {
    fn state(&self) -> std::sync::MutexGuard<'_, PictureState> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// 今の世代（戻し始める前に取る）。
    pub fn generation(&self) -> u64 {
        self.state().generation
    }

    /// 戻した画像を置く。`generation` の後に捨てられていたら置かない（戻り値＝置いたか）。
    pub fn put(&self, generation: u64, frame_id: u64, image: ColorImage) -> bool {
        self.put_area(generation, frame_id, image, None)
    }

    /// `put` に、画像がどの範囲の画像か（`parea`）を付けた物。
    pub fn put_area(&self, generation: u64, frame_id: u64, image: ColorImage, area: Option<pc_core::proto::Area>) -> bool {
        self.put_picture(generation, Picture { seq: 0, frame_id, image: Arc::new(image), area, video: false, age: None })
    }

    /// `put_area` に、静止画か動画か・遅れの元を付けた物（`seq` はここで付ける）。
    pub fn put_picture(&self, generation: u64, mut picture: Picture) -> bool {
        static SEQ: AtomicU64 = AtomicU64::new(1);
        picture.seq = SEQ.fetch_add(1, Ordering::Relaxed);
        let picture = Arc::new(picture);
        let mut s = self.state();
        if s.generation != generation {
            return false;
        }
        (s.picture, s.bad) = (Some(picture), false);
        true
    }

    /// 出せない画像だった（壊れている・寸法が大きすぎる）。
    pub fn reject(&self, generation: u64, frame_id: u64) {
        let mut s = self.state();
        if s.generation == generation {
            (s.rejected, s.bad) = (Some(frame_id), true);
        }
    }

    /// 出さないと決めた画像（鍵の画像を待つ間の続きの画像）: 受けた番号にだけ数える。
    pub fn skip(&self, generation: u64, frame_id: u64) {
        let mut s = self.state();
        if s.generation == generation {
            s.rejected = s.rejected.max(Some(frame_id));
        }
    }

    pub fn latest(&self) -> Option<Arc<Picture>> {
        self.state().picture.clone()
    }

    pub fn rejected(&self) -> Option<u64> {
        self.state().rejected
    }

    pub fn is_bad(&self) -> bool {
        self.state().bad
    }

    /// 捨てる（映すのをやめた・画面を替えた）。
    pub fn clear(&self) {
        let mut s = self.state();
        let generation = s.generation + 1;
        *s = PictureState { generation, ..PictureState::default() };
    }
}

/// 1 つの PC のプロジェクト（サーバーの並び順）と会話の割り当て。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PcProjects {
    /// プロジェクト（サーバーの並び順＝先頭が上）。
    pub list: Vec<ProjectItem>,
    /// 会話の id → プロジェクトの id（入れていない会話は無い）。
    pub assign: HashMap<String, String>,
    /// 今つながっていて、プロジェクトの命令を送れる（落ちている間は偽・`list`・`assign` は最後の物を残す）。
    pub live: bool,
    /// 「プロジェクトへ移動」を使えない会話（サーバーの `can` に `proj` が無いカード・始めている途中の仮の行）。
    pub blocked: HashSet<String>,
    /// 持っているプロジェクトの版（`projs`・差の行の版）。「プロジェクトを削除して会話をアーカイブ」（`proj <n> delall <id> <版>`）に付ける＝画面が件数を確かめた時の版。
    /// None＝取り直している間（その間は `delall` を送れない）。
    pub ver: Option<u64>,
    /// 手で並べ替えられる（サーバーが caps `projo` を言い、つながっていて、全部を受けている＝`ver` がある）。群の見出しの「≡」を出す条件（サーバー）。
    pub can_order: bool,
    /// ピン留めをサーバーが覚える（caps `projpin`・サーバー）。偽の PC の会話は、今まで通りこの PC だけの覚え（`UiState::is_pinned`）。
    pub can_pin: bool,
}

impl PcProjects {
    /// ピン留めの群（番号 `PROJ_PIN`）に入っている会話か。
    pub fn pinned(&self, lid: &str) -> bool {
        self.assign.get(lid).is_some_and(|p| p == pc_core::proto::PROJ_PIN)
    }
}

/// 1 つの PC のアーカイブした会話（サーバーの `archived.json`・新しくアーカイブした順）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PcArchive {
    /// アーカイブした会話（新しくアーカイブした順＝`at` の大きい順・同じなら lid の順）。**一覧に出ていない会話・カードが一覧から消えた会話も含む**。
    pub items: Vec<ArchItem>,
    ids: HashSet<String>,
    /// 今つながっていて、アーカイブの命令を送れる（落ちている間は偽・`items` は最後の物を残す）。
    pub live: bool,
    /// 「アーカイブ」を使えない会話（サーバーの `can` に `arch` が無いカード・始めている途中の仮の行）。
    pub blocked: HashSet<String>,
    /// 「プロジェクトを削除して会話をアーカイブ」が `stale`（確かめた時から版が変わっていた）で断られた回数と、その時のプロジェクトの番号。
    /// 画面は回数が増えたら、件数を出し直して聞き直す（回数は PC をつなぎ直しても戻らない）。
    pub stale_seq: u64,
    pub stale_proj: Option<String>,
}

/// アーカイブした会話 1 本。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArchItem {
    pub lid: String,
    /// 元のプロジェクトの名前（無ければ None）。
    pub proj: Option<String>,
    /// アーカイブした時刻（ms）。
    pub at: i64,
    /// サーバーが言った会話の名前（カードが無ければ None）。
    pub title: Option<String>,
}

impl PcArchive {
    /// アーカイブ全部から作る（並びは新しくアーカイブした順に直す）。
    pub fn new(mut items: Vec<ArchItem>, live: bool) -> Self {
        items.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| a.lid.cmp(&b.lid)));
        let ids = items.iter().map(|i| i.lid.clone()).collect();
        PcArchive { items, ids, live, ..PcArchive::default() }
    }

    /// その会話はアーカイブされているか。
    pub fn contains(&self, lid: &str) -> bool {
        self.ids.contains(lid)
    }
}

/// 「アーカイブ」を使えない時の訳。
pub fn arch_not_live() -> &'static str {
    t("arch.not_live")
}

/// 会話の右クリックの「アーカイブ」「アーカイブから戻す」の様子（`Model::arch_menu`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArchMenu {
    /// 項目を出さない（古いサーバーの PC の会話）。
    Hidden,
    /// 灰色で出す（訳つき）。
    Gray(&'static str),
    /// 押せる。
    Ok,
}

/// プロジェクト 1 つ（PC ごとの番号と名前）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectItem {
    pub id: String,
    pub name: String,
}

/// 「プロジェクト別」「プロジェクトへ移動」が使えない時の訳（古いサーバー）。
pub fn proj_needs_new_receiver() -> &'static str {
    t("list.needs_new_server")
}

impl Model {
    pub fn session(&self, id: &str) -> Option<&Session> {
        self.sessions.iter().find(|s| s.id == id)
    }
    pub fn detail(&self, id: &str) -> Option<&SessionDetail> {
        self.details.get(id)
    }
    /// その会話の旗（枠ごとの入力欄・カードはこちらを使う）。枠に開いていない会話はフォーカスの枠の旗（`caps`）。
    pub fn caps_for(&self, id: &str) -> Caps {
        self.pane_caps.get(id).copied().unwrap_or(self.caps)
    }
    pub fn pc(&self, id: &str) -> Option<&Pc> {
        self.pcs.iter().find(|p| p.id == id)
    }
    /// PC の名前（無ければ id そのまま）。
    pub fn pc_name<'a>(&'a self, id: &'a str) -> &'a str {
        self.pc(id).map(|p| p.name.as_str()).unwrap_or(id)
    }
    /// その PC が受け取った使用量のうち、その AI のアカウントの分（無ければ None＝出さない）。
    /// 引く名前は、その PC の表の使用量の群（`usg`・claude・codex・agy）→ 端末の表の名前。群が `-` なら出さない。表が無い・`acp` など名前の無い群は、今まで通り AI の名前（`label()`）の一致。
    pub fn usage_of(&self, pc_id: &str, ai: &AiKind) -> Option<&PcUsage> {
        let name = self.usage_name(pc_id, ai)?;
        self.pc_usage.get(pc_id)?.iter().find(|u| u.name == name && !u.wins.is_empty())
    }

    /// `usage_of` が引く群の名前（群が `-` なら None）。
    fn usage_name<'a>(&self, pc_id: &str, ai: &'a AiKind) -> Option<&'a str> {
        let group = crate::bridge::pc::kind_of_ai(ai).and_then(|k| self.ai_caps.get(pc_id)?.usg(&k).map(str::to_owned));
        match group.as_deref() {
            Some("-") => None,
            Some(g) => Some(usage_name_of_group(g).unwrap_or_else(|| ai.label())),
            None => Some(ai.label()),
        }
    }

    /// 下のバーに出す使用量を持ち主（Claude・Codex・Antigravity）ごとに分けた物（今の会話の AI の持ち主が先）。
    /// 配布サーバー（配布サーバー）は 3 つの AI の枠を Claude の群に混ぜて 1 本で送る（枠の名前に「Codex …」「Antigravity Gemini …」の頭）＝名前から持ち主を決めて群を分ける。
    /// 混ざっていない群はそのまま 1 つ。今の会話の AI の群が無くても、混ざった群にその AI の枠があれば借りる（スマホの `usageGroup` と同じ決め）。
    pub fn usage_groups_of(&self, pc_id: &str, ai: &AiKind) -> Vec<PcUsage> {
        let (Some(name), Some(groups)) = (self.usage_name(pc_id, ai), self.pc_usage.get(pc_id)) else { return vec![] };
        let filled = || groups.iter().filter(|g| !g.wins.is_empty());
        let mixed = |g: &PcUsage| UsageOwner::of_name(&g.name).is_some_and(|me| g.wins.iter().any(|w| UsageOwner::of_label(&w.label).is_some_and(|o| o != me)));
        let me = UsageOwner::of_name(name);
        let source = match filled().find(|g| g.name == name) {
            Some(g) if !mixed(g) => return vec![g.clone()],
            Some(g) => g,
            None => match (me, filled().find(|g| mixed(g))) {
                (Some(me), Some(g)) if g.wins.iter().any(|w| UsageOwner::of_label(&w.label) == Some(me)) => g,
                _ => return vec![],
            },
        };
        let base = UsageOwner::of_name(&source.name);
        let mut order = UsageOwner::ALL.to_vec();
        order.sort_by_key(|o| Some(*o) != me); // 今の会話の AI の持ち主が先（同じ順は元の並び）
        order
            .into_iter()
            .filter_map(|o| {
                let wins: Vec<UsageWin> = source.wins.iter().filter(|w| UsageOwner::of_label(&w.label).or(base) == Some(o)).cloned().collect();
                (!wins.is_empty()).then(|| PcUsage { name: o.name().to_owned(), wins })
            })
            .collect()
    }

    /// その会話の返事を転送できる送り先（同じ PC の、転送を受けられる会話・今の会話は除く・並びは一覧のまま）。
    /// `None`＝その PC は転送を言わない（右クリックに「転送」を出さない）・`Some(空)`＝言うが送り先が無い（「転送できる会話がありません」）。
    pub fn forward_targets(&self, from: &str) -> Option<Vec<&Session>> {
        let src = self.session(from)?;
        let ok = self.fwd_targets.get(&src.pc_id)?;
        Some(self.sessions.iter().filter(|s| s.pc_id == src.pc_id && s.id != src.id && ok.contains(&s.id)).collect())
    }

    /// 「プロジェクト別」を使えるか（サーバーが proj を言う PC が 1 台でも、全部を受けている）。
    pub fn proj_usable(&self) -> bool {
        !self.projects.is_empty()
    }

    /// その会話を「プロジェクトへ移動」できない訳（できる時は None＝メニューの項目は押せる）。
    /// 古いサーバーの PC の会話・つながっていない PC の会話・サーバーの `can` に `proj` が無いカード（始めている途中の仮の行も）は押せない。
    pub fn proj_move_block(&self, id: &str) -> Option<&'static str> {
        let Some(s) = self.session(id) else { return Some(t("model.not_in_list")) };
        match self.projects.get(&s.pc_id) {
            None => Some(proj_needs_new_receiver()),
            Some(p) if !p.live => Some(arch_not_live()),
            Some(p) if p.blocked.contains(id) => Some(t("model.cant_proj_now")),
            Some(_) => None,
        }
    }

    /// その会話はアーカイブされているか（サーバーが arch を言う PC の、アーカイブした会話の集まりにあるか）。
    pub fn is_archived(&self, s: &Session) -> bool {
        self.archive.get(&s.pc_id).is_some_and(|a| a.contains(&s.id))
    }

    /// 「アーカイブを表示」「アーカイブ」の項目を使えるか（サーバーが arch を言う PC が 1 台でも、全部を受けている）。
    pub fn arch_usable(&self) -> bool {
        !self.archive.is_empty()
    }

    /// 右クリックの「アーカイブ」「アーカイブから戻す」の様子。古いサーバーの PC の会話は項目を出さない（`Hidden`）・
    /// つながっていない PC・アーカイブできない会話（サーバーの `can` に `arch` が無いカード・始めている途中の仮の行）は灰色＋訳（`Gray`）。
    /// 戻す側はカードを引かない（サーバーはカードの無い会話も戻せる）ので `can` は見ない。
    pub fn arch_menu(&self, s: &Session) -> ArchMenu {
        let Some(a) = self.archive.get(&s.pc_id) else { return ArchMenu::Hidden };
        if !a.live {
            return ArchMenu::Gray(arch_not_live());
        }
        if !a.contains(&s.id) && a.blocked.contains(&s.id) {
            return ArchMenu::Gray(t("arch.cant_archive_now"));
        }
        ArchMenu::Ok
    }

    /// プロジェクト（その PC の番号）に入っている会話の数（隠れている会話も含む・サーバーが一覧に出している会話だけ）。「プロジェクトを削除して会話をアーカイブ」の確かめに出す件数。
    pub fn project_conv_count(&self, pc_id: &str, proj_id: &str) -> usize {
        self.projects.get(pc_id).map_or(0, |p| p.assign.values().filter(|v| v.as_str() == proj_id).count())
    }

    /// 右のサイドバーの出し物（その PC の表の、その AI の行の `side`・ctx・todo・term）。表が無い・この AI の行に `side` が無い時は None＝今まで通り中身のある物を全部出す。
    pub fn side_of(&self, pc_id: &str, ai: &AiKind) -> Option<Vec<String>> {
        let kind = crate::bridge::pc::kind_of_ai(ai)?;
        self.ai_caps.get(pc_id)?.side(&kind)
    }
}

// ---------------------------------------------------------------- PC のターミナル

/// PC のターミナル（PowerShell・サーバーの口 `term2`）の今。
#[derive(Clone, Debug, PartialEq)]
pub struct TermView {
    /// どの PC のターミナルか。
    pub pc_id: String,
    /// 出力（等幅の字・上へ流れた分も含む）。
    pub text: String,
    /// `text` の同じ色の続き（長さはバイトの数・足すと `text` の長さ）。空なら色なし（全部 既定の色）。実の色は設定の「ターミナルの配色」で決める。
    pub spans: Vec<pc_core::screen::Span>,
    pub state: TermState,
    /// 相手が頼んだ型（貼り付けの型・カーソルキーの型）。直接入力のキー・貼り付けの字を決める。
    pub modes: pc_core::screen::Modes,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TermState {
    /// 開くのを頼んだ（サーバーの答え待ち）。
    Opening,
    /// 開いている（打てる）。
    Open,
    /// 閉じた（訳の字つき＝終了・断られた・つながりが切れた）。出力は残す。
    Closed(String),
}

// ---------------------------------------------------------------- 左の一覧

/// つないでいる PC 1台（PC・PC など）。
#[derive(Clone, Debug, PartialEq)]
pub struct Pc {
    /// サーバーの PC の id（安定した名前）。
    pub id: String,
    /// 画面に出す短い名前。
    pub name: String,
    pub link: PcLink,
}

/// PC とのつながりの様子。
#[derive(Clone, Debug, PartialEq)]
pub enum PcLink {
    Connected,
    /// つなぎ直している最中。
    Connecting,
    /// つながらない（訳の短い字つき）。
    Down(String),
    /// その PC の AI（CLI）のログインが切れている。
    LoginExpired,
}

/// どの AI の会話か。知らない担当はそのままの字（`Other`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AiKind {
    Claude,
    Codex,
    Antigravity,
    Local,
    Other(String),
}

impl AiKind {
    pub fn label(&self) -> &str {
        match self {
            AiKind::Claude => "Claude",
            AiKind::Codex => "Codex",
            AiKind::Antigravity => "Antigravity",
            AiKind::Local => t("model.local"),
            AiKind::Other(s) => s,
        }
    }
}

/// サーバーの表で知った AI（`cli kinds`・caps `cliacp`）＝Gemini CLI・Qwen Code 等。`AiKind::Other(名前)` の種類・担当・色の元。
/// どの PC のサーバーも同じ種類は同じ物（サーバーの決まった表）＝PC をまたいで 1 つ持つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OtherAi {
    /// サーバーの種類（gemcli 等）。
    pub kind: String,
    /// 画面の名前（`AiKind::Other` の字）。
    pub name: String,
    /// 一覧の担当（`sessions` の 6 つ目の欄）。
    pub src: String,
    /// 明るい画面の色・暗い画面の色 (R, G, B)。
    pub light: [u8; 3],
    pub dark: [u8; 3],
}

static OTHER_AIS: std::sync::RwLock<Vec<OtherAi>> = std::sync::RwLock::new(Vec::new());

/// サーバーの表で知った AI を覚える（同じ種類は置き換え）。
/// ccli・xcli・gcli も覚える。ただし `AiKind` の Claude・Codex・Antigravity の色と名前は、表があってもなくても今まで通り
/// （`ai_entry` は引けるが、色は `Skin::legacy_color` のまま＝サーバーの表の色と今の直書きの色が違うため。画面の見た目は変えない）。
pub fn learn_ais(v: &[OtherAi]) {
    let Ok(mut all) = OTHER_AIS.write() else { return };
    for a in v {
        all.retain(|x| x.kind != a.kind);
        all.push(a.clone());
    }
}

/// 覚えた AI を探す（種類・担当・名前のどれか）。
pub fn other_ai(f: impl Fn(&OtherAi) -> bool) -> Option<OtherAi> {
    OTHER_AIS.read().ok()?.iter().find(|a| f(a)).cloned()
}

/// 表（`cli kinds`）の中のこの AI（まだ覚えていない・ローカルは None）。Claude・Codex・Antigravity は決まった種類（ccli・xcli・gcli）で引く。
pub fn ai_entry(ai: &AiKind) -> Option<OtherAi> {
    let kind = match ai {
        AiKind::Other(s) => return other_ai(|a| a.name == *s),
        AiKind::Claude => "ccli",
        AiKind::Codex => "xcli",
        AiKind::Antigravity => "gcli",
        AiKind::Local => return None,
    };
    other_ai(|a| a.kind == kind)
}

/// サーバーの「できる事の表」（`cap <種類> <鍵>=<値> …`・caps `clicap`）。**PC ごと・接続ごと**に持つ（`PcState::ai_caps`・画面へは `Model::ai_caps`）＝
/// 2台のサーバーで混ざらず、つながりが切れた・つなぎ直した時は捨てる（スマホの `Caps.forget()` と同じ）。
/// 鍵と値は `proto::CAP_KEYS` で読んだ後の物（知らない鍵・型違いは来ない）。種類は 64 まで。
/// `usg`（使用量の群）で使用量を引く。`pd_*_t`（権限の型の説明）。`perm`・`pk`・`ask` は覚えるだけ（⑤で使う）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AiCaps(CapRows);

type CapRows = Vec<(String, Vec<(String, pc_core::proto::CapVal)>)>;

/// `perm`・`pk`・`ask` の語（サーバーの約束の全部＝これ以外の語は捨てる）。
const CAP_PERMS: [&str; 3] = ["ask", "auto", "plan"];
const CAP_PKS: [&str; 5] = ["allow_once", "allow_session", "allow_always", "reject_once", "reject_always"];
const CAP_ASKS: [&str; 3] = ["choice", "text", "multi"];
/// 段⑤の語（サーバーの約束の全部＝これ以外の語は捨てる）。
const CAP_SIDES: [&str; 3] = ["ctx", "todo", "term"];
const CAP_TOPENS: [&str; 3] = ["attach", "resume", "fork"];
const CAP_SLS: [&str; 2] = ["new", "conv"];
const CAP_ORCHS: [&str; 2] = ["boost", "swarm"];

impl AiCaps {
    /// 種類ごとの表を覚える（同じ種類は置き換え・64 種類を超える新しい種類は覚えない）。
    pub fn put(&mut self, kind: &str, keys: &[(String, pc_core::proto::CapVal)]) {
        if let Some(row) = self.0.iter_mut().find(|(k, _)| k == kind) {
            row.1 = keys.to_vec();
        } else if self.0.len() < pc_core::proto::CAP_KINDS_MAX {
            self.0.push((kind.to_owned(), keys.to_vec()));
        }
    }

    /// 全部捨てる（つながりが切れた・つなぎ直した時）。
    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// この種類の行があるか（表が来ていれば、鍵が 1 つも無くても true）。
    pub fn has(&self, kind: &str) -> bool {
        self.0.iter().any(|(k, _)| k == kind)
    }

    fn val(&self, kind: &str, key: &str) -> Option<&pc_core::proto::CapVal> {
        let (_, keys) = self.0.iter().find(|(k, _)| k == kind)?;
        keys.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    fn word(&self, kind: &str, key: &str) -> Option<&str> {
        match self.val(kind, key)? {
            pc_core::proto::CapVal::Word(w) => Some(w),
            _ => None,
        }
    }

    /// 語のリストのうち `known` にある語だけ（重なりは 1 つに・並びはサーバーの並び）。`-`（無し）だけなら空のリスト。知らない語しか無い・リストでない時は None。
    fn list(&self, kind: &str, key: &str, known: &[&str]) -> Option<Vec<String>> {
        let pc_core::proto::CapVal::List(items) = self.val(kind, key)? else { return None };
        let mut out: Vec<String> = Vec::new();
        for w in items.iter().filter(|w| known.contains(&w.as_str())) {
            if !out.contains(w) {
                out.push(w.clone());
            }
        }
        (!out.is_empty() || items.iter().all(|w| w == "-")).then_some(out)
    }

    fn text(&self, kind: &str, key: &str) -> Option<&str> {
        match self.val(kind, key)? {
            pc_core::proto::CapVal::Text(t) => Some(t),
            _ => None,
        }
    }

    /// ログインの印の担当（`login`・claude・codex・gemini・agy・`-`＝印が無い）。表に無い・知らない語は None。
    pub fn login(&self, kind: &str) -> Option<&str> {
        self.word(kind, "login").filter(|w| matches!(*w, "claude" | "codex" | "gemini" | "agy" | "-"))
    }

    /// 使用量の群（`usg`・claude・codex・agy・acp・`-`＝無し）。表に無い・知らない語は None。
    pub fn usg(&self, kind: &str) -> Option<&str> {
        self.word(kind, "usg").filter(|w| matches!(*w, "claude" | "codex" | "agy" | "acp" | "-"))
    }

    /// 権限の型（`perm`・ask・auto・plan の部分集合）。⑤で使う。
    pub fn perm(&self, kind: &str) -> Option<Vec<String>> {
        self.list(kind, "perm", &CAP_PERMS)
    }

    /// 許可の種類の上限（`pk`）。正は問いごとの `cli permk`（これは上限）。⑤で使う。
    pub fn pk(&self, kind: &str) -> Option<Vec<String>> {
        self.list(kind, "pk", &CAP_PKS)
    }

    /// 問いの形（`ask`・choice・text・multi の部分集合・`-` は空のリスト）。⑤で使う。
    pub fn ask(&self, kind: &str) -> Option<Vec<String>> {
        self.list(kind, "ask", &CAP_ASKS)
    }

    fn flag(&self, kind: &str, key: &str) -> Option<bool> {
        match self.val(kind, key)? {
            pc_core::proto::CapVal::Bool(b) => Some(*b),
            _ => None,
        }
    }

    /// 右のサイドバーの出し物（`side`・ctx＝コンテキストのカード・todo＝タスク・term＝ターミナルの部分集合・`-` は空のリスト）。サイドバーが使う。
    pub fn side(&self, kind: &str) -> Option<Vec<String>> {
        self.list(kind, "side", &CAP_SIDES)
    }

    /// 道具の差分を出すか（`diff`）。覚えるだけ（「変わったファイル」のカードは今まで通り会話を選んでいる間いつも出す）。
    pub fn diff(&self, kind: &str) -> Option<bool> {
        self.flag(kind, "diff")
    }

    /// 計画の承認のカードを出すか（`plan`）。許可の問いの `ExitPlanMode` を計画のカードにするかを決める。
    pub fn plan(&self, kind: &str) -> Option<bool> {
        self.flag(kind, "plan")
    }

    /// 「ターミナルで開く」の道（`topen`・attach・resume・fork の部分集合）。覚えるだけ（出すかは会話ごとの `can` の `topen`）。
    pub fn topen(&self, kind: &str) -> Option<Vec<String>> {
        self.list(kind, "topen", &CAP_TOPENS)
    }

    /// モデルを替える道（`mdl`・table＝サーバーの表から・session＝会話の中で・none）。覚えるだけ。
    pub fn mdl(&self, kind: &str) -> Option<&str> {
        self.word(kind, "mdl").filter(|w| matches!(*w, "table" | "session" | "none"))
    }

    /// 「/」の一覧を出す所（`sl`・new＝新しい会話の画面・conv＝会話の入力欄）。`new` を新しい会話の画面が使う（`conv` は会話ごとの `can` の `slash`）。
    pub fn sl(&self, kind: &str) -> Option<Vec<String>> {
        self.list(kind, "sl", &CAP_SLS)
    }

    /// 続き方（`cont`・resume・none）。覚えるだけ。
    pub fn cont(&self, kind: &str) -> Option<&str> {
        self.word(kind, "cont").filter(|w| matches!(*w, "resume" | "none"))
    }

    /// オーケストラの語（`orch`・boost・swarm の部分集合・`-` は空のリスト＝出さない）。新しい会話の画面と始める時が使う。
    pub fn orch(&self, kind: &str) -> Option<Vec<String>> {
        self.list(kind, "orch", &CAP_ORCHS)
    }

    /// 止められるか（`stop`）。覚えるだけ（出すかは会話ごとの `can` の `stop`）。
    pub fn stop(&self, kind: &str) -> Option<bool> {
        self.flag(kind, "stop")
    }

    /// ファイルを添えられるか（`files`）。覚えるだけ（出すかは会話ごとの `can` の `files`）。
    pub fn files(&self, kind: &str) -> Option<bool> {
        self.flag(kind, "files")
    }

    /// 預かりの持ち主（`q`・srv＝サーバー・own＝AI の中・none）。覚えるだけ。
    pub fn q(&self, kind: &str) -> Option<&str> {
        self.word(kind, "q").filter(|w| matches!(*w, "srv" | "own" | "none"))
    }

    /// 新しい会話の画面の権限の型（ask・auto・plan）の説明（`pd_<型>_t`・無い・知らない型は None）。
    pub fn perm_desc(&self, kind: &str, perm: &str) -> Option<&str> {
        let key = match perm {
            "ask" => "pd_ask_t",
            "auto" => "pd_auto_t",
            "plan" => "pd_plan_t",
            _ => return None,
        };
        self.text(kind, key)
    }
}

/// 使用量の群（`cap` の `usg`）→ 使用量の名前（サーバーの使用量の行の名前）。端末が持つ表。`acp`（他社の AI の群）と知らない語は名前を持たない。
fn usage_name_of_group(group: &str) -> Option<&'static str> {
    match group {
        "claude" => Some("Claude"),
        "codex" => Some("Codex"),
        "agy" => Some("Antigravity"),
        _ => None,
    }
}


/// 会話の状態。左の一覧の分け方と並びの元（返事の要る物が上）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SessionState {
    /// AI が動いている。
    Working,
    /// 利用者の返事・入力を待っている（問い・許可待ち）。
    Waiting,
    /// 見てほしい（終わった・通知がある）。
    Attention,
    /// 済み。
    Done,
    /// 失敗した（エラー・ログイン切れ）。
    Failed,
    /// 止めた（利用者 か AI が止めた）。
    Stopped,
}

impl SessionState {
    pub fn label(self) -> &'static str {
        match self {
            SessionState::Working => t("state.working"),
            SessionState::Waiting => t("state.waiting"),
            SessionState::Attention => t("state.attention"),
            SessionState::Done => t("state.done"),
            SessionState::Failed => t("state.failed"),
            SessionState::Stopped => t("state.stopped"),
        }
    }
    /// 返事・確認が要る状態か（左の一覧で上にまとめる）。
    pub fn needs_reply(self) -> bool {
        matches!(self, SessionState::Waiting | SessionState::Attention)
    }
    /// CLI の `post_turn_summary`（番ごとの要約）の `status_category == review_ready` に当たる状態か。
    pub fn review_ready(self) -> bool {
        self == SessionState::Attention
    }
    /// `post_turn_summary` の `needs_action`（利用者の対応が要る）に当たる状態か。
    pub fn needs_action(self) -> bool {
        self == SessionState::Waiting
    }
    /// `post_turn_summary` の2つの旗から状態を決める（どちらでもなければ None＝今の状態のまま）。
    /// 対応が要る（needs_action）を先に見る。
    pub fn from_summary(review_ready: bool, needs_action: bool) -> Option<SessionState> {
        if needs_action {
            Some(SessionState::Waiting)
        } else if review_ready {
            Some(SessionState::Attention)
        } else {
            None
        }
    }
    /// 左の一覧の並び順（小さいほど上）: 返事待ち → 作業中 → 失敗 → 済み・止めた。
    pub fn rank(self) -> u8 {
        match self {
            SessionState::Waiting => 0,
            SessionState::Attention => 1,
            SessionState::Working => 2,
            SessionState::Failed => 3,
            SessionState::Done => 4,
            SessionState::Stopped => 5,
        }
    }
}

/// 一覧の1行＝会話1本。
#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    /// 会話の id（サーバーの local_id）。`Model::details` の鍵。
    pub id: String,
    /// どの PC の会話か（`Pc::id`）。
    pub pc_id: String,
    /// 会話の題（名前）。
    pub title: String,
    pub ai: AiKind,
    pub state: SessionState,
    /// 一覧の2行目: 作業中なら「様子」、返事待ちなら「問いの頭」。
    pub preview: String,
    /// 最後に動いた時刻（ミリ秒）。一覧の「経過」はこれと `Model::now_ms` の差。
    pub last_ms: i64,
    /// モデル名（opus・sonnet など・不明なら None）。
    pub model: Option<String>,
    /// エフォート（low・medium・high・xhigh・max・不明なら None）。
    pub effort: Option<String>,
    /// 星（ピン）を付けた会話（サーバーの一覧の印 s）。一覧で「星を一番上に」を入れた時に先頭へ出す。
    pub starred: bool,
    /// 動いている会話か（サーバーの一覧の印 r＝作業中か最近動いた・または印 l＝生きている CLI の会話・どちらかがあれば true）。
    /// どちらも無い会話は「オフライン」＝一覧では既定で隠す（種類で分けない・要対応・星付きでも同じ）。
    pub online: bool,
    /// 会話の素性（サーバーが `smeta` を言い、`sm` の行を送ってきた会話だけ。それ以外は None）。
    pub meta: Option<SessionMeta>,
    /// オンライン・オフラインの詳しい様子（一覧の行・会話の頭の印の説明）。分からない欄は既定（不明）。
    pub presence: Presence,
    /// 裏の会話の「自動で再起動」（サーバー・caps `keepalive`）。出せない会話・古いサーバーは `Unavailable`。
    pub keepalive: KeepAlive,
    /// 会話の呼び名（Wa-Ai の表示だけ・サーバーが言っている物）。一覧と頭は呼び名を出し、乗せると本当の名前（`title`）も出す。
    pub alias: Option<String>,
    /// 呼び名を付けられる（サーバーが caps `alias` を言う PC の会話）。false の間、右クリックの「名前を変更…」を出さない。
    pub can_alias: bool,
}

/// 裏の会話の「自動で再起動」の様子。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum KeepAlive {
    /// 出さない（古いサーバー・裏の会話でない）。
    #[default]
    Unavailable,
    Off,
    On,
}

/// Remote Control（スマホ・別の画面から操作する道）がつながっているか。裏の会話（Claude）だけ分かる。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RcState {
    #[default]
    Unknown,
    Connected,
    Disconnected,
}

/// 止まっている会話へ文を送った時に、起こし直せるか。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Revive {
    /// 分からない（何も約束しない）。
    #[default]
    Unknown,
    /// 送ると起こし直す。
    Can,
    /// 起こし直せない（訳つき）。
    Cannot(String),
}

/// 会話のオンライン・オフラインの詳しい様子（オンライン／オフライン自体は `Session::online`）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Presence {
    pub rc: RcState,
    pub revive: Revive,
}

/// 会話の素性（サーバーの `sm` の行）。分からない欄は None。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SessionMeta {
    /// 作業フォルダ（`/` か `\` 区切り・ホームは `~`）。
    pub cwd: Option<String>,
    /// 会話を作った時刻（ミリ秒）。
    pub created_ms: Option<i64>,
    /// git の枝。
    pub branch: Option<String>,
}

impl Session {
    /// 一覧の「作業フォルダ別」の群の名前（道の最後の区切りの後ろ）。空・`~`・ホームだけの道は「Home」。作業フォルダが分からなければ None。
    pub fn project_name(&self) -> Option<String> {
        let cwd = self.meta.as_ref()?.cwd.as_deref()?;
        Some(project_name(cwd))
    }
}

/// 作業フォルダの道 → 群の名前（`/` も `\` も区切り・末尾の区切りは無い物として）。空・`~`・ホームだけ（`C:/Users/名前`・`/home/名前`・`/Users/名前`）は「Home」。
pub fn project_name(cwd: &str) -> String {
    let p = cwd.trim().trim_end_matches(['/', '\\']);
    if p.is_empty() || p == "~" {
        return "Home".to_owned();
    }
    let parts: Vec<&str> = p.split(['/', '\\']).filter(|s| !s.is_empty()).collect();
    // ホームそのもの（ドライブ＋Users＋名前・/home/名前・/Users/名前）
    let lower: Vec<String> = parts.iter().map(|s| s.to_lowercase()).collect();
    let is_home = match lower.as_slice() {
        [a, _] => matches!(a.as_str(), "home" | "users"),
        [d, a, _] => d.ends_with(':') && a == "users",
        _ => false,
    };
    if is_home {
        return "Home".to_owned();
    }
    parts.last().map(|s| (*s).to_owned()).unwrap_or_else(|| "Home".to_owned())
}

/// 会話の頭に出す作業場所の短い名前（フォルダ・ブランチ）。分からない方は None。
/// フォルダは道の最後の 1 段。作業場所（`<リポジトリ>/.claude/worktrees/<名前>/…`）の中はリポジトリの名前にし、
/// ブランチ名に作業場所の名前も `worktree` も無い時は、ブランチの後ろに作業場所の名前を添える。
pub fn place_names(meta: &SessionMeta) -> (Option<String>, Option<String>) {
    let cwd = meta.cwd.as_deref().map(str::trim).filter(|c| !c.is_empty());
    let parts: Vec<&str> = cwd.unwrap_or_default().split(['/', '\\']).filter(|s| !s.is_empty()).collect();
    let tree = parts.windows(3).position(|w| w[0] == ".claude" && w[1] == "worktrees").filter(|i| *i > 0).map(|i| (parts[i - 1], parts[i + 2]));
    let folder = cwd.map(|c| tree.map_or_else(|| project_name(c), |(repo, _)| repo.to_owned()));
    let branch = meta.branch.as_deref().map(str::trim).filter(|b| !b.is_empty()).map(|b| match tree {
        Some((_, name)) if !b.contains(name) && !b.contains("worktree") => format!("{b} ({name})"),
        _ => b.to_owned(),
    });
    (folder, branch)
}

/// 長い名前の途中を「…」にして `max` 字に収める（頭と尻を残す）。
pub fn elide_middle(s: &str, max: usize) -> String {
    let n = s.chars().count();
    if n <= max || max < 3 {
        return s.to_owned();
    }
    let head = (max - 1).div_ceil(2);
    let tail = max - 1 - head;
    format!("{}…{}", s.chars().take(head).collect::<String>(), s.chars().skip(n - tail).collect::<String>())
}

#[cfg(test)]
mod place_tests {
    use super::*;

    fn meta(cwd: Option<&str>, branch: Option<&str>) -> SessionMeta {
        SessionMeta { cwd: cwd.map(String::from), created_ms: None, branch: branch.map(String::from) }
    }

    fn got(cwd: Option<&str>, branch: Option<&str>) -> (Option<String>, Option<String>) {
        place_names(&meta(cwd, branch))
    }

    fn want(folder: Option<&str>, branch: Option<&str>) -> (Option<String>, Option<String>) {
        (folder.map(String::from), branch.map(String::from))
    }

    #[test]
    fn folder_is_the_last_step_and_a_worktree_shows_its_repository() {
        assert_eq!(got(Some("C:/w/my-tools/"), Some("main")), want(Some("my-tools"), Some("main")));
        assert_eq!(got(Some("D:\\work\\parts"), None), want(Some("parts"), None), "git の無い所はブランチを出さない");
        assert_eq!(got(Some("~"), Some("")), want(Some("Home"), None));
        assert_eq!(got(None, None), want(None, None));
        assert_eq!(got(Some("  "), Some("main")), want(None, Some("main")));
        assert_eq!(got(Some("C:/w/my-tools/.claude/worktrees/agent-1/sub"), Some("worktree-agent-1")), want(Some("my-tools"), Some("worktree-agent-1")));
        assert_eq!(got(Some("C:\\w\\my-tools\\.claude\\worktrees\\fix"), Some("main")), want(Some("my-tools"), Some("main (fix)")), "ブランチ名だけでは分からない時は名前を添える");
        assert_eq!(got(Some("C:/w/my-tools/.claude"), Some("main")), want(Some(".claude"), Some("main")));
    }

    #[test]
    fn a_long_name_is_cut_in_the_middle() {
        assert_eq!(elide_middle("main", 24), "main");
        let cut = elide_middle("feature/a-very-long-branch-name-here", 12);
        assert_eq!((cut.chars().count(), cut.as_str()), (12, "featur…-here"));
        assert_eq!(elide_middle("あいうえおかきくけこ", 5), "あい…けこ");
    }
}

// ---------------------------------------------------------------- 真ん中の会話

/// 1つの会話の中身。真ん中の会話と右のサイドバーの元。
#[derive(Clone, Debug, Default)]
pub struct SessionDetail {
    /// 会話の塊（時間順・古い順）。数百〜数千になる＝画面は見えている所だけ描く。
    pub blocks: Vec<Block>,
    /// 作業中に送った自分の発言の通し（吹き出しの下に小さく「作業中に送った」・サーバーが印を付けた時だけ）。
    pub mid_turn: HashSet<u64>,
    /// サイドバー「変わったファイル」。
    pub files: Vec<ChangedFile>,
    /// サイドバー「Markdown」。
    pub docs: Vec<MdDoc>,
    /// サイドバー「ターミナルの出力」（時間順）。
    pub terminal: Vec<TermEntry>,
    /// サイドバー「コンテキスト使用量」の、この会話の分。
    pub context: Option<ContextUsage>,
    /// サイドバー「タスク」（TODO の今の状態）。
    pub tasks: Vec<Task>,
    /// 引き継ぎのボタン（会話の見出しの下に並べる）。
    pub handoffs: Vec<HandoffAction>,
    /// 「後で送る」で積んだ字（AI が作業中の間に打った物・止まったらサーバーが順に送る）。
    pub queued: Vec<String>,
    /// `queued` の同じ番が保留（前の起動で残った文・人が押すまで送らない）か。足りない分は保留でない。
    pub queued_paused: Vec<bool>,
    /// サーバー（PC 側）が預かっている文（caps `srvq`・どの端末が預けた物も・並びの順）。区切りでサーバーが 1 件ずつ送る。
    pub srv_queued: Vec<SrvQueued>,
    /// 見始めの塊がまだ届いている途中（サーバーが考え中の様子 `cs` を送るまで）。画面は流れを隠し、揃ったら一番下へ送ってから見せる。
    pub filling: bool,
    /// 送ると PC の画面で一瞬前に出る会話（Claude アプリの会話・Codex・Antigravity のアプリの会話）か。CLI の会話は前に出さずに送れる。
    pub front_on_send: bool,
    /// 入力欄の頭の「/」で出す一覧（サーバーが言う物だけ）。None＝この会話では使えない（CLI の会話・サーバーが言わない）・空＝読み込み中。
    pub slash: Option<Vec<SlashEntry>>,
    /// 入力欄の上に出す「候補」（サーバーが台本で拾った選び肢・最大 4・caps `sug` と、この会話の `can` の語 `sug` が真の時だけ入る）。空＝出さない。
    /// 欄が空の時だけ画面が出す（押すと欄に字が入る・送らない）。**この会話の物**＝枠ごとに別の会話の候補が出る。
    pub sug: Vec<String>,
    /// `sug` の元が AI の候補（Claude・Codex が作った次の文）か。真なら画面は枠＋小さく「AI」で出す（台本の選び肢は塗り）。`sug` が空なら偽。
    pub sug_ai: bool,
    /// 候補が無く、出ない訳がある時の文（「この会話では AI の候補は出ません：○○」・サーバーの語から作る・caps `sugw` と、この会話の `can` の語 `sug` が真の時だけ入る）。
    /// 画面は欄が空の時だけ、入力欄の上に薄い 1 行（押すと訳）で出す。候補（`sug`）がある間は入らない。
    pub sug_why: Option<String>,
    /// 流れの頭の「もっと前を読む」の様子（サーバーが caps `cmore` を言い、この会話を追っている時だけ）。None＝出さない。
    pub more: Option<MoreView>,
    /// 入力欄の下に出す、会話の途中のモデル・エフォートの選び（サーバーが caps `model`＋`cmany` を言い、この会話の替え方が来た時・古いサーバーは灰色で訳）。None＝出さない。
    pub model_pick: Option<ModelPick>,
    /// サーバーが考え中でも送ってよいと言う裏の会話（caps `cliqb`）。真なら考え中でも入力欄を開けて送り、入力欄の上に「作業中です。送った文は今の作業の区切りで読まれます」と出す。
    pub cli_qb: bool,
}

/// 選べるモデル 1 つ（サーバーの値 `id`・画面の名前・そのモデルで選べるエフォート＝弱い順）。
#[derive(Clone, Debug, PartialEq)]
pub struct ModelOpt {
    pub id: String,
    pub label: String,
    pub efforts: Vec<String>,
}

/// 会話の途中のモデル・エフォートの選び。`why` があれば選びは灰色（訳を出す）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModelPick {
    pub models: Vec<ModelOpt>,
    /// 今のモデル（`models` の id かサーバーの値のまま・分からなければ None＝既定）。
    pub model: Option<String>,
    pub effort: Option<String>,
    /// 替えられない訳（種類・状態・サーバー）。
    pub why: Option<String>,
    /// 権限の選び（サーバーが caps `cmperm` を言い、この会話の `cmp` が来た時だけ）。
    pub perm: Option<PermPick>,
}

/// 会話の途中の権限の選び。`why` があれば灰色（訳を出す）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PermPick {
    /// 今選べる権限（`PermissionMode::order` の順・空＝替えられない）。
    pub options: Vec<PermissionMode>,
    /// 今の権限（分からなければ None）。
    pub cur: Option<PermissionMode>,
    /// 替えられない訳（選べる物が無い・考え中・答え待ち）。
    pub why: Option<String>,
}

/// サーバー（PC 側）が預かっている 1 件（caps `srvq`）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SrvQueued {
    /// サーバーの番号（取り消す・今すぐ送信に使う）。
    pub id: String,
    pub text: String,
    /// 様子の 1 行（後で送ります・送信中…・送れませんでした（訳））。
    pub note: String,
    /// 送れなかった（印を付けて残っている）。
    pub failed: bool,
    /// 今送っている最中（変えられない）。
    pub sending: bool,
    /// 止めるボタンで止めた会話の預かり（送らずに待つ・「今すぐ送る」で戻す）。
    pub held: bool,
    /// 今すぐ送信できる（サーバーが起こした CLI の会話が作業中＝差し込める会話と作業を止めて送る会話）。
    pub can_now: bool,
    /// 「閉じて送る」を出せる（PC で画面〔ダイアログ〕が開いて待っている・サーバーが `clidlg` を言う）。
    pub can_close: bool,
    /// 同じ訳の待ちが 10 分以上続いている（黄色い字）。
    pub stale: bool,
}

/// 「もっと前を読む」の様子。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MoreView {
    /// 頼んで返事を待っている（読み込み中）。
    pub busy: bool,
    /// 会話の始めまで持っている（最初まで読みました）。
    pub top: bool,
    /// 最後の失敗の訳（ふつうの言葉）。押し直せる時は `retry`。
    pub err: Option<String>,
    /// 押せる（頼める）。
    pub can: bool,
}

/// 前の方を読んだ塊の通し番号の印（サーバーの通しは 0 以下もある＝`SEQ_OLDER + (OLDER_ZERO + 通し)`）。合成の塊と同じく「読んだ」の数には入れない。
pub const SEQ_OLDER: u64 = 1 << 61;
/// 前の方の通し 0 を置く所（`SEQ_OLDER` の下の位）。
pub const OLDER_ZERO: u64 = 1 << 40;

/// 「/」の一覧の1つ（スキル・組み込みの命令）。
#[derive(Clone, Debug, PartialEq)]
pub struct SlashEntry {
    /// 名前（`/` の後ろ）。
    pub name: String,
    /// 説明の頭。
    pub head: String,
    /// 絞り込みに使う言葉（説明の「…」）。
    pub keys: String,
    /// 組み込みの命令か（false＝スキル）。
    pub builtin: bool,
}

/// これ以上の通し番号は、画面側（bridge）が合成した塊（許可・返事のカード・差分のカード・送信中・考え中）。
/// サーバーが付けた番号（会話の見直しでずれない）はこれより小さい。「どこまで読んだか」はサーバーの番号だけで数える。
pub const SYNTHETIC_SEQ_MIN: u64 = 1 << 55;

/// 会話の塊1つ。
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    /// 通し番号（会話の中で増える・画面の鍵に使える）。
    pub seq: u64,
    /// 時刻（ミリ秒）。
    pub ms: i64,
    pub kind: BlockKind,
}

impl Block {
    /// サーバーが付けた番号の塊か（合成した塊でない＝「読んだ」の数に入れる）。
    pub fn is_real(&self) -> bool {
        self.seq < SYNTHETIC_SEQ_MIN
    }

    /// 「もっと前を読む」で読んだ塊か（読んでいた位置の目印には使う・「読んだ」の数には入れない）。
    pub fn is_history(&self) -> bool {
        self.seq & SEQ_OLDER != 0 && (self.seq & !SEQ_OLDER) < SYNTHETIC_SEQ_MIN
    }
}

/// 塊の種類。
#[derive(Clone, Debug, PartialEq)]
pub enum BlockKind {
    /// 利用者の発言。
    User(String),
    /// AI の文。
    Assistant(String),
    /// 道具の呼び出し。畳んだ時は `summary` の1行、開くと `body`（入力や結果の字）。
    Tool { name: String, summary: String, body: String },
    /// 考え中（中身は開ける）。
    Thinking(String),
    /// 「変わったファイル N 件 ＋a −d」のカード（押すとサイドバーの「変わったファイル」へ）。
    DiffCard { files: u32, added: u32, removed: u32 },
    /// 許可のカード（この道具を走らせてよいか）。
    Permission(PermCard),
    /// 選択式の質問のカード。
    Ask(AskCard),
    /// 計画の承認のカード。
    Plan(PlanCard),
    /// 返事のボタン（AI の返事の終わりの問いから読み取った選択肢）。
    Reply(ReplyButtons),
    /// 今送った自分の発言（サーバーから本物の塊が届くまでの仮の表示）。`failed` が Some＝断られた・届かなかった（訳）。
    /// `slow`＝CLI の会話へ送った（届くまで数秒〜30 秒かかる）。
    Sending { text: String, failed: Option<String>, slow: bool },
    /// 印 b が外れている間に打った自分の発言（サーバーへはまだ送っていない預かり・印 b が付いたらすぐ送る）。
    Held(String),
    /// 会話の流れの中の「物の塊」（AI が出した・貼られた画像や成果物＝サーバー）。中身は見える所に来た時か押した時にサーバーへ頼んで取る。
    Object(ObjCard),
}

// ---------------------------------------------------------------- 物の塊（画像・成果物）

/// 物の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObjKind {
    Image,
    Markdown,
    Html,
    Pdf,
    File,
    /// HTML・アーティファクトのプレビュー（zip の束・記憶の中だけに持ち、ブラウザで安全な表示にして開く）。
    Preview,
}

impl ObjKind {
    /// カードに出す種類の字。
    pub fn label(self) -> &'static str {
        match self {
            ObjKind::Image => t("obj.image"),
            ObjKind::Markdown => "Markdown",
            ObjKind::Html => "HTML",
            ObjKind::Pdf => "PDF",
            ObjKind::File => t("obj.file"),
            ObjKind::Preview => "HTML",
        }
    }
    /// 保存する時の拡張子（名前の拡張子は信じない＝種類で決める。画像は中身、File は許す拡張子の表から）。
    pub fn ext(self) -> &'static str {
        match self {
            ObjKind::Image => "png",
            ObjKind::Markdown => "md",
            ObjKind::Html => "html",
            ObjKind::Pdf => "pdf",
            ObjKind::File => "bin",
            // プレビューの束は保存しない
            ObjKind::Preview => "zip",
        }
    }
    /// 見える所に来たら自動で中身を取る種類（小さい画像・Markdown）。HTML・PDF・File は押した時だけ取る。
    pub fn auto_fetch(self) -> bool {
        matches!(self, ObjKind::Image | ObjKind::Markdown)
    }
}

/// 取れた中身（共有する＝画面の複製のたびに写さない）。比べるのは同じ物か（ポインタ）だけ。
#[derive(Clone)]
pub struct ObjBytes(pub Arc<Vec<u8>>);

impl std::fmt::Debug for ObjBytes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ObjBytes({} B)", self.0.len())
    }
}

impl PartialEq for ObjBytes {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// 物の中身の様子。
#[derive(Clone, Debug, PartialEq)]
pub enum ObjState {
    /// まだ頼んでいない（見える所に来たら画面が頼む）。
    Idle,
    /// サーバーへ頼んだ・運んでいる最中。
    Loading,
    /// 取れた（大きさと SHA-256 を照らした後）。
    Ready(ObjBytes),
    /// 取れなかった（短い訳）。押すと頼み直せる。
    Failed(String),
}

/// 物の塊 1 つ。
#[derive(Clone, Debug, PartialEq)]
pub struct ObjCard {
    /// サーバーの物の番号（12 桁の小文字の 16 進）。
    pub oid: String,
    pub kind: ObjKind,
    /// サーバーが付けた名前（100 字まで）。
    pub name: String,
    /// 元の大きさ（バイト）。
    pub size: u64,
    pub state: ObjState,
    /// プレビューがアーティファクト（サーバーが `co` で言う・取る前から分かる）。
    pub artifact: bool,
}

impl ObjCard {
    /// カードに出す種類の字（アーティファクトと分かった物は「アーティファクト」）。
    pub fn kind_label(&self) -> &'static str {
        if self.artifact { t("preview.artifact") } else { self.kind.label() }
    }
}

/// 物の大きさの字（「12 KB」「1.3 MB」）。
pub fn size_label(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    let b = bytes as f64;
    if bytes < 1024 {
        format!("{bytes} B")
    } else if b < KB * KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{:.1} MB", b / (KB * KB))
    }
}

// ---------------------------------------------------------------- ボタンのカード
// どのカードも `answer` が None の間が「答え待ち」。押せるかは `Model::caps`（できる事の旗）で決まる。
// 旗が false の時（サーバーがその能力を言わない時）は、画面が灰色で出し、カードの頭に「スマホで答えてください」と書く。
// どのカードにも、答えるための `id`（会話の中で一意）がある。押すと `Action`（下）に `card_id` として載る。

/// B1 許可のカード。
#[derive(Clone, Debug, PartialEq)]
pub struct PermCard {
    /// 答えるための id（会話の中で一意）。
    pub id: String,
    /// 道具の名前（Bash・Edit など）。
    pub tool: String,
    /// 道具の中身の字（命令・触るファイルなど）。
    pub detail: String,
    /// 「この会話の間は許可」を選べるか（サーバーが許可の候補を受け取った時だけ true）。
    pub session_allow_offered: bool,
    /// 答え済みならその答え。
    pub answer: Option<PermAnswer>,
}

/// 許可のカードの答え。
#[derive(Clone, Debug, PartialEq)]
pub enum PermAnswer {
    /// 許可（今回だけ）。
    Allow,
    /// この会話の間は許可。
    AllowSession,
    /// 拒否（AI へ伝える一言つき・空でもよい）。
    Deny(String),
}

/// B2 選択式の質問のカード。問いは複数あり得る（画面は1問ずつ出してよい）。
#[derive(Clone, Debug, PartialEq)]
pub struct AskCard {
    /// 答えるための id（会話の中で一意）。
    pub id: String,
    pub questions: Vec<AskQuestion>,
    /// 答え済みなら、問いごとの答え（`questions` と同じ並び）。
    pub answers: Option<Vec<AskAnswer>>,
}

/// 問い1つ。
#[derive(Clone, Debug, PartialEq)]
pub struct AskQuestion {
    /// 問いの見出し（短い字・「様式」など）。
    pub header: String,
    /// 問いの文。
    pub question: String,
    pub options: Vec<AskOption>,
    /// 複数選べるか。
    pub multi: bool,
    /// 「その他（自分で書く）」を出すか。
    pub allow_other: bool,
}

/// 選択肢1つ。
#[derive(Clone, Debug, PartialEq)]
pub struct AskOption {
    /// 選択肢の言葉（ボタンの字）。
    pub label: String,
    /// 説明（無ければ空）。
    pub description: String,
}

/// 問い1つの答え。
#[derive(Clone, Debug, PartialEq)]
pub struct AskAnswer {
    /// 選ばれた選択肢の番（0 から）。
    pub chosen: Vec<usize>,
    /// 「その他」で書かれた字。
    pub other: Option<String>,
}

/// B3 計画の承認のカード。
#[derive(Clone, Debug, PartialEq)]
pub struct PlanCard {
    /// 答えるための id（会話の中で一意）。
    pub id: String,
    /// 計画の本文（Markdown）。
    pub plan_md: String,
    pub answer: Option<PlanAnswer>,
}

/// 計画の承認の答え。
#[derive(Clone, Debug, PartialEq)]
pub enum PlanAnswer {
    /// 承認して進める。
    Approve,
    /// 直してもらう（一言）。
    Revise(String),
}

/// B4 返事のボタン。AI の返事の終わりの問いから読み取った選択肢の言葉の並び。押すとその言葉を送る。
#[derive(Clone, Debug, PartialEq)]
pub struct ReplyButtons {
    /// 答えるための id（会話の中で一意）。
    pub id: String,
    /// 元の問い（AI の返事の終わりの問い・サーバーが送らない時は空）。カードの頭に1行で出す。
    pub question: String,
    pub options: Vec<String>,
    /// もう送った言葉（無ければ None）。
    pub sent: Option<String>,
}

// ---------------------------------------------------------------- 引き継ぎ

/// 引き継ぎのボタン1つ（会話の見出しの下に並ぶ）。
#[derive(Clone, Debug, PartialEq)]
pub enum HandoffAction {
    /// T1 この会話を引き継いで、別の会話を新しく始める。
    NewSession(HandoffDraft),
    /// T2 その会話を PC の画面で続ける（開くだけ）。`pc_id` は開く PC。
    OpenOnPc { pc_id: String },
    /// その会話を PC の画面のターミナルのウィンドウで続ける（サーバーが caps `topen` を言う時だけ）。`pc_id` は開く PC。
    OpenTerminal { pc_id: String },
}

/// 新しい会話の初期値（新しい会話の画面にそのまま入る）。
#[derive(Clone, Debug, PartialEq)]
pub struct HandoffDraft {
    /// 始める PC（`Pc::id`）。
    pub pc_id: String,
    pub ai: AiKind,
    /// 作業フォルダ。
    pub folder: String,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub permission: PermissionMode,
    /// 新しい会話に付ける呼び名（元の会話の呼び名・画面で変えられる・消せる）。サーバーが呼び名を言わない時は None。
    pub alias: Option<String>,
    /// 別の会社の AI へ渡すので、確認のボタンが要るか。
    pub confirm_needed: bool,
    /// 渡せない訳（個人情報の作業フォルダの会話など）。Some の間は押せない。
    pub blocked: Option<String>,
}

/// 新しい会話の権限の初期値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PermissionMode {
    /// 毎回聞く（既定）。
    AskEach,
    /// ファイルの直しは聞かない。
    AcceptEdits,
    /// 計画だけ（直さない）。
    Plan,
    /// 自動（AI が判断して進める）。サーバーの `cli opts` の表が `auto` を返した時だけ選べる。
    Auto,
}

impl PermissionMode {
    pub fn label(self) -> &'static str {
        match self {
            PermissionMode::AskEach => t("perm.ask"),
            PermissionMode::AcceptEdits => t("perm.accept_edits"),
            PermissionMode::Plan => t("perm.plan"),
            PermissionMode::Auto => t("perm.auto"),   // 中身は AI で違う（Codex は AI が判断しない）＝caution の一言で言う
        }
    }

    /// 選び肢の並び（小さいほど先）: 任せる度合いの弱い順＝計画・毎回聞く・自動（スマホの `Model.PERMS` と同じ）。
    /// 先頭を初期値に使わない（`default_of`）。
    pub fn order(self) -> u8 {
        match self {
            PermissionMode::Plan => 0,
            PermissionMode::AskEach => 1,
            PermissionMode::AcceptEdits => 2,
            PermissionMode::Auto => 3,
        }
    }

    /// 選べる物 `modes` の中の初期値＝毎回聞く（無ければ先頭・空なら毎回聞く）。
    pub fn default_of(modes: &[PermissionMode]) -> PermissionMode {
        if modes.contains(&PermissionMode::AskEach) { PermissionMode::AskEach } else { modes.first().copied().unwrap_or(PermissionMode::AskEach) }
    }

    /// 選んだ時に選び肢の下へ出す短い注意（無ければ None）。AI ごとに事実どおり（サーバー README 以前の表・スマホと同じ文）。
    /// その PC の表（`caps`）の `pd_<型>_t` を先に引く。無ければ今の直書き（Claude・Codex・Antigravity の「自動」と、表の行を持たない他社の AI の一言）。
    /// 表の行はあるのに説明が無い他社の AI は、説明なし。
    pub fn caution(self, ai: &AiKind, caps: Option<&AiCaps>) -> Option<String> {
        let perm = match self {
            PermissionMode::AskEach => "ask",
            PermissionMode::Plan => "plan",
            PermissionMode::Auto => "auto",
            PermissionMode::AcceptEdits => return None,
        };
        let kind = crate::bridge::pc::kind_of_ai(ai);
        if let (Some(c), Some(k)) = (caps, kind.as_deref()) {
            if let Some(t) = c.perm_desc(k, perm) {
                return Some(t.to_owned());
            }
        }
        if self != PermissionMode::Auto {
            return None;
        }
        Some(match ai {
            AiKind::Claude => t("perm.auto_claude"),
            AiKind::Codex => t("perm.auto_codex"),
            AiKind::Antigravity => t("perm.auto_agy"),
            _ if caps.zip(kind.as_deref()).is_some_and(|(c, k)| c.has(k)) => return None,
            _ => t("perm.auto_other"),
        }
        .to_owned())
    }
}

/// 「できる事」の旗。画面はこれを見て、ボタンを押せる形にするか灰色にするかを決める。
/// PC 版の鍵は全部の力（スマホと同じ）＝既定は全部 true。サーバーがその能力を言わない時だけ false にする。
/// **ただし `can_files` だけは既定が false**（サーバーが `files` を言った時だけ core が true にする＝偽のデータの間は添付のボタンを出さない）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Caps {
    /// 打つ・後で送る・止める（入力欄）。
    pub can_send: bool,
    /// 許可・選択式・計画・返事のボタンを押せる。
    pub can_answer: bool,
    /// 引き継ぎ・新しい会話（始める・PC で開く）を押せる。
    pub can_handoff: bool,
    /// 会話へファイル・画像を付けて送れる（サーバーの caps の `files`＝`fput`・`fdat`・`fend`）。false のサーバーでは添付のボタン・貼り付け・ドロップを出さない。
    /// 既定は false（サーバーが言った時だけ true）。
    pub can_files: bool,
    /// サーバーが会話の素性（作業フォルダ・作った時刻・枝）を教える（caps `smeta`・どれかの PC が言えば true）。false の間、左の一覧の「作業フォルダ別」「作った順」は選べない。
    /// 既定は false（サーバーが言った時だけ true）。
    pub can_meta: bool,
    /// サーバーが一覧に出す CLI の会話の日数を接続ごとに選ばせる（caps `cliallsel`・どれかの PC が言えば true）。false の間、設定の「表示する CLI の会話」は選べない。
    /// 既定は false（サーバーが言った時だけ true）。
    pub can_cli_all: bool,
    /// 見ている会話は CLI の会話で、今は送れない（サーバーが CLI の会話へ送れると言っているのに、待機中ではない＝考え中・答え待ち・済んだ会話）。
    /// `can_send` が false になり、入力欄は出さず、その訳を出す。サーバーが言わない間・ふつうの会話では false。
    pub cli_read_only: bool,
    /// 見ている会話は、サーバーの `can`（caps `clicap`）が `send` を言っていないため打てない（`can_send` が false・訳は「この会話には送信できません」）。
    /// 読むだけの Codex・Antigravity のアプリの会話など。`cli_read_only`（CLI の会話の待機中でない）とは別の訳。サーバーが言わない間・ふつうの会話では false。
    pub send_closed_by_can: bool,
}

impl Caps {
    /// 入力欄が打てない時の訳（1 行）。CLI の会話の待機中でない・サーバーの `can` が送信を言わない・それ以外（つながっていない等）で文を分ける
    /// （スマホの `ComposerGate.NO_SEND` と同じ字）。
    pub fn cannot_send_reason(&self) -> &'static str {
        if self.cli_read_only {
            t("send.cli_read_only")
        } else if self.send_closed_by_can {
            no_send()
        } else {
            t("send.no_input")
        }
    }
}

/// サーバーの `can` が送信を言っていない会話の訳（スマホの `ComposerGate.NO_SEND` と同じ字）。
pub fn no_send() -> &'static str {
    t("send.no_send")
}

impl Default for Caps {
    fn default() -> Self {
        Caps { can_send: true, can_answer: true, can_handoff: true, can_files: false, can_meta: false, can_cli_all: false, cli_read_only: false, send_closed_by_can: false }
    }
}

// ---------------------------------------------------------------- 添付（会話へ送るファイル・画像）

/// 添付1つの中身の在り処。大きな中身を `Action` の複製のたびに写さない（`Bytes` は共有）。
#[derive(Clone)]
pub enum AttachData {
    /// 手元のファイル（送る時に読む）。
    Path(PathBuf),
    /// 貼り付けた画像（PNG にした物）など、もう手元のメモリにある中身。
    Bytes(Arc<Vec<u8>>),
}

impl std::fmt::Debug for AttachData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AttachData::Path(p) => write!(f, "Path({})", p.display()),
            AttachData::Bytes(b) => write!(f, "Bytes({} B)", b.len()),
        }
    }
}

impl PartialEq for AttachData {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (AttachData::Path(a), AttachData::Path(b)) => a == b,
            (AttachData::Bytes(a), AttachData::Bytes(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }
}

/// 会話へ付けるファイル1つ（入力欄の添付のカード）。
#[derive(Clone, Debug, PartialEq)]
pub struct AttachFile {
    /// サーバーへ言う名前（サーバーが使えない字を直して置く）。
    pub name: String,
    /// 大きさ（バイト・付けた時に分かっている値。送る時に読み直して違えば断る）。
    pub size: u64,
    pub data: AttachData,
}

/// 添付の1個の上限（サーバーの `FILE_MAX`・スマホと同じ 20 MiB）。
pub const ATTACH_MAX_BYTES: u64 = 20 * 1024 * 1024;
/// 1回に付けられる数（スマホの `Files.MAX_FILES` と同じ）。
pub const ATTACH_MAX_FILES: usize = 5;
/// 新しい会話の画面の添付のカードの鍵（会話の id の代わり・サーバー）。会話の id（`local_…`）とは重ならない。
pub const NEW_ATTACH_KEY: &str = "new:session";

// ---------------------------------------------------------------- 新しい会話の候補

/// 「新しい会話」の画面に並べる候補。サーバーが教えた物（偽のデータの間は fake.rs の見本）。
#[derive(Clone, Debug, Default)]
pub struct NewSessionOptions {
    /// 作業フォルダの候補（PC ごと）。
    pub folders: Vec<FolderChoice>,
    /// モデルとエフォートの表（AI ごと）。
    pub models: Vec<ModelChoice>,
    /// 選べる権限（先頭が既定）。AI ごとの表がある AI は `permissions_of`。
    pub permissions: Vec<PermissionMode>,
    /// AI ごとに選べる権限（サーバーの `cli opts <種類>` の `perms` の物だけ＝画面に決め打ちで足さない）。表が無い AI は `permissions`。
    pub ai_permissions: Vec<(AiKind, Vec<PermissionMode>)>,
    /// 「オーケストラ」（Boost・Swarm）で Antigravity の会話を始められる PC の id（サーバーが caps `agyboost` を言う PC）。
    pub boost_pcs: Vec<String>,
    /// サーバーの表（`orch`）が言う、PC・AI ごとのオーケストラ（`Orchestra::None` は含めない）。**ここに行がある PC・AI は表の言うとおり**（空＝出さない）・
    /// 無い PC・AI は今までの決め打ち（`boost_pcs`＝Antigravity だけ）。
    pub orchestras: Vec<(String, AiKind, Vec<Orchestra>)>,
    /// 新しい会話の画面で「/」の一覧を使える PC の id（サーバー・caps `clinew3`）。
    pub slash_pcs: Vec<String>,
    /// サーバーの表（`sl`）が「新しい会話の画面の「/」は出さない」と言う PC・AI（行があって `sl` に `new` が無い物）。ここに無い物は今まで通り `slash_pcs` だけで決める。
    pub no_new_slash: Vec<(String, AiKind)>,
    /// 新しい会話の画面でファイルを付けられる PC の id（`clinew3` と `files` を言う PC）。
    pub files_pcs: Vec<String>,
    /// 作業フォルダの選びで「新しいフォルダ」を作れる PC の id（サーバーが caps `climkdir` を言う PC）。
    pub mkdir_pcs: Vec<String>,
    /// 新しい会話の画面の「/」の一覧（PC・AI・作業フォルダごと・届いた空でない物だけ）。
    pub slash: Vec<NewSlashList>,
}

/// 新しい会話の画面の「/」の一覧 1 つ（サーバー）。
#[derive(Clone, Debug, PartialEq)]
pub struct NewSlashList {
    pub pc_id: String,
    pub ai: AiKind,
    pub folder: String,
    pub items: Vec<SlashEntry>,
}

impl NewSessionOptions {
    /// 選べる AI（表に出てくる順・重複なし）。
    pub fn ais(&self) -> Vec<AiKind> {
        let mut out: Vec<AiKind> = Vec::new();
        for m in &self.models {
            if !out.contains(&m.ai) {
                out.push(m.ai.clone());
            }
        }
        out
    }
    /// その AI のモデル。
    pub fn models_of<'a>(&'a self, ai: &'a AiKind) -> impl Iterator<Item = &'a ModelChoice> {
        self.models.iter().filter(move |m| &m.ai == ai)
    }
    /// その AI で選べる権限（その AI の表があればそれ・無ければ全体の物）。
    pub fn permissions_of(&self, ai: &AiKind) -> &[PermissionMode] {
        self.ai_permissions.iter().find(|(a, v)| a == ai && !v.is_empty()).map(|(_, v)| v.as_slice()).unwrap_or(&self.permissions)
    }
    /// その PC で「オーケストラ」を選べるか（Antigravity の今までの決め打ち・表が無い時の元）。
    pub fn boost_on(&self, pc_id: &str) -> bool {
        self.boost_pcs.iter().any(|p| p == pc_id)
    }
    /// その PC・AI の新しい会話で選べるオーケストラ（`Orchestra::None` は含めない・空＝選び肢を出さない）。表（`orchestras`）に行があればそのとおり・無ければ Antigravity だけ今まで通り（`boost_pcs`）。
    pub fn orchestras_of(&self, pc_id: &str, ai: &AiKind) -> Vec<Orchestra> {
        if let Some((_, _, v)) = self.orchestras.iter().find(|(p, a, _)| p == pc_id && a == ai) {
            return v.clone();
        }
        if *ai == AiKind::Antigravity && self.boost_on(pc_id) { vec![Orchestra::Boost, Orchestra::Swarm] } else { vec![] }
    }
    /// その PC の新しい会話の画面で「/」の一覧を頼めるか（サーバー）。
    pub fn slash_on(&self, pc_id: &str) -> bool {
        self.slash_pcs.iter().any(|p| p == pc_id)
    }
    /// その PC・AI の新しい会話の画面で「/」の一覧を頼めるか（`slash_on` に、表の `sl` が `new` を言わない AI を除く＝表が無ければ `slash_on` と同じ）。
    pub fn slash_on_for(&self, pc_id: &str, ai: &AiKind) -> bool {
        self.slash_on(pc_id) && !self.no_new_slash.iter().any(|(p, a)| p == pc_id && a == ai)
    }
    /// その PC の新しい会話の画面でファイルを付けられるか（サーバー）。
    pub fn files_on(&self, pc_id: &str) -> bool {
        self.files_pcs.iter().any(|p| p == pc_id)
    }
    /// その PC の作業フォルダの選びで新しいフォルダを作れるか（caps `climkdir`）。
    pub fn mkdir_on(&self, pc_id: &str) -> bool {
        self.mkdir_pcs.iter().any(|p| p == pc_id)
    }
    /// その PC・AI・作業フォルダの「/」の一覧（届いていなければ None）。
    pub fn slash_of(&self, pc_id: &str, ai: &AiKind, folder: &str) -> Option<&[SlashEntry]> {
        self.slash.iter().find(|s| s.pc_id == pc_id && &s.ai == ai && s.folder == folder).map(|s| s.items.as_slice())
    }
    /// その PC のフォルダの候補。
    pub fn folders_of<'a>(&'a self, pc_id: &'a str) -> impl Iterator<Item = &'a FolderChoice> {
        self.folders.iter().filter(move |f| f.pc_id == pc_id)
    }
}

/// 作業フォルダの候補1つ。
#[derive(Clone, Debug, PartialEq)]
pub struct FolderChoice {
    pub pc_id: String,
    /// フォルダの道（`/` 区切り）。
    pub path: String,
}

/// モデル1つとその AI で選べるエフォート。
#[derive(Clone, Debug, PartialEq)]
pub struct ModelChoice {
    pub ai: AiKind,
    pub name: String,
    /// 選べるエフォート（弱い順）。空ならエフォートの段は出さない。
    pub efforts: Vec<String>,
}

impl ModelChoice {
    /// 選んだ時の初めのエフォート（`medium` があればそれ・無ければ先頭・無ければ None）。
    pub fn default_effort(&self) -> Option<String> {
        self.efforts.iter().find(|e| *e == "medium").or_else(|| self.efforts.first()).cloned()
    }
}

/// 新しい Antigravity の会話の「オーケストラ」（最初の文の頭に `/boost `・`/swarm ` を付けて始める・枠を多く使う・サーバー）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Orchestra {
    #[default]
    None,
    Boost,
    Swarm,
}

impl Orchestra {
    pub const ALL: [Orchestra; 3] = [Orchestra::None, Orchestra::Boost, Orchestra::Swarm];
    pub fn label(self) -> &'static str {
        match self {
            Orchestra::None => t("orch.none"),
            Orchestra::Boost => "Boost",
            Orchestra::Swarm => t("orch.swarm"),
        }
    }
}

// ---------------------------------------------------------------- 画面から core へ渡す「頼み」

/// 見せた中身の印（道具と中身の全部）。答えを送る直前に今の問いと照らす（番号が同じまま中身が替わった問いに、前の答えを送らない）。
pub fn content_mark<S: AsRef<str>>(parts: &[S]) -> u64 {
    // FNV-1a（この手元の中だけで比べる）。区切りを入れて、分け方の違う中身を同じにしない
    let mut h: u64 = 0xcbf29ce484222325;
    for p in parts {
        for b in p.as_ref().bytes().chain(std::iter::once(0x1f)) {
            h = (h ^ u64::from(b)).wrapping_mul(0x100000001b3);
        }
    }
    h
}

/// 質問のカードの中身の印（問いと選択肢。見出しは 20 字に切った物なので入れない）。問いが 1 つなら `reply_mark` と同じ値。
pub fn ask_mark(questions: &[AskQuestion]) -> u64 {
    let mut parts: Vec<&str> = Vec::new();
    for (i, q) in questions.iter().enumerate() {
        if i > 0 {
            parts.push("\u{1e}");
        }
        parts.push(&q.question);
        parts.extend(q.options.iter().map(|o| o.label.as_str()));
    }
    content_mark(&parts)
}

/// 返事のカードの中身の印（問いと選択肢）。
pub fn reply_mark(question: &str, options: &[String]) -> u64 {
    let parts: Vec<&str> = std::iter::once(question).chain(options.iter().map(String::as_str)).collect();
    content_mark(&parts)
}

/// 画面が押された時に積む「頼み」。画面は押したら 1 つ積むだけ（`UiState::take_actions` で core が取る）。
/// 偽のデータの間は `fake::apply` が偽のデータへ反映する。本物では core がサーバーへ送る。
/// `session` は `Session::id`、`card_id` は各カードの `id`。
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// 打った字を送る（AI が作業中でない時）。
    Send { session: String, text: String },
    /// 作業中に打った字を、止まってから送る（後で送る）。
    SendLater { session: String, text: String },
    /// 並んだ文（後で送る）を消す。`index` は `SessionDetail::queued` の番・`text` はその文（その間に並びが変わっていたら、取り違えず何もしない）。
    QueueRemove { session: String, index: usize, text: String },
    /// 並んだ文を動かす（`from` の文を取って `to` の番へ入れる）。`text` は動かす文。
    QueueMove { session: String, from: usize, to: usize, text: String },
    /// 並んだ文を、止まるのを待たずに今すぐ送る（サーバーが断ったら並びへ戻す）。
    QueueNow { session: String, index: usize, text: String },
    /// サーバーが預かっている文（`SessionDetail::srv_queued`）を取り消す（`edit`＝取り消せたら文を入力欄へ戻す）。
    SrvQueueCancel { session: String, id: String, edit: bool },
    /// サーバーが預かっている文を、区切りを待たずに今すぐ送信する（サーバーが起こした CLI の会話＝Claude・Codex は今の作業へ差し込む・
    /// ACP の CLI・Antigravity はサーバーが `confirm` と返して `SrvQueueStop` の確かめへ進む）。
    SrvQueueNow { session: String, id: String },
    /// 確かめた後の「作業を止めて送信」（サーバーの `qstop`＝途中へ足せない会話の作業を止めて、その文を送る）。
    SrvQueueStop { session: String, id: String },
    /// 止めるボタンで止めた会話の預かりを戻す（「今すぐ送る」＝区切りでサーバーが送る）。
    SrvQueueGo { session: String, id: String },
    /// PC で開いたままの画面（ダイアログ）をサーバーに閉じてもらって、預かりを送る（`clidlg <会話> close`・caps `clidlg`）。
    SrvQueueClose { session: String },
    /// 会話の途中でモデル・エフォートを替える（`cmset2`・caps `model`＋`cmany`）。`None`＝替えない（どちらかは Some）。
    SetModel { session: String, model: Option<String>, effort: Option<String> },
    /// 会話の途中で権限を替える（`cmperm`・caps `cmperm`）。
    SetPerm { session: String, perm: PermissionMode },
    /// 会話の呼び名を付ける・消す（`alias`・caps `alias`・None＝消す）。
    SetAlias { session: String, alias: Option<String> },
    /// 裏の会話の「自動で再起動」を入れる／外す（`keepalive`・caps `keepalive`）。
    SetKeepalive { session: String, on: bool },
    /// 作業を止める。
    Stop { session: String },
    /// 流れの頭の「もっと前を読む」（今の一番古い塊より前をサーバーへ頼む・caps `cmore`）。
    More { session: String },
    /// 許可のカードへの答え。
    /// `mark`＝画面に出した中身の印（`content_mark(&[道具, 中身])`）。
    Perm { session: String, card_id: String, answer: PermAnswer, mark: u64 },
    /// 選択式のカードへの答え（問いごと・`AskCard::questions` と同じ並び）。
    /// `mark`＝画面に出した問いと選択肢の印（`ask_mark`）。
    Ask { session: String, card_id: String, answers: Vec<AskAnswer>, mark: u64 },
    /// 計画のカードへの答え。
    Plan { session: String, card_id: String, answer: PlanAnswer, mark: u64 },
    /// 返事のボタンを押した（その言葉を送る）。
    Reply { session: String, card_id: String, text: String, mark: u64 },
    /// 新しい会話を始める。
    NewSession {
        pc: String,
        ai: AiKind,
        folder: String,
        model: Option<String>,
        effort: Option<String>,
        permission: PermissionMode,
        /// 新しい Antigravity の会話の「オーケストラ」（それ以外の AI・選ばない時は `None`）。
        orchestra: Orchestra,
        text: String,
        /// 付けたファイル（サーバー・caps `clinew3`）。あれば core が PC に置いてから、置いた場所を最初の文の後ろに「添付: <道>」で足して始める。
        /// 進みと結果は `UiState::attach_progress`・`attach_finished`（鍵は `NEW_ATTACH_KEY`）。
        files: Vec<AttachFile>,
    },
    /// 会話の返事（の選んだ範囲か全体）を、同じ PC の別の会話へ転送する（`cfwd`・caps `xfwd`）。`from`＝転送元の会話の id・`to`＝送り先の会話の id・`text`＝転送する字（返事の Markdown のまま）。
    /// 結果はサーバーの `cfwdd` の訳が帯に出る。
    Forward { from: String, to: String, text: String },
    /// 作業フォルダの選びで新しいフォルダを作る（`cli mkdir`・caps `climkdir`）。`parent` が None ＝ホーム。`name` は `check_folder_name` を通した物。
    /// 結果は core が `UiState::mkdir_done` へ返す（作れたら新しい会話の画面で選んだ状態にする）。
    MakeFolder { pc: String, parent: Option<String>, name: String },
    /// 会話を引き継いで新しい会話を始める（`draft` は画面で直した後の値・`text` は足す一言で空でもよい）。
    Handoff { from_session: String, draft: HandoffDraft, text: String },
    /// その会話を PC の画面で続ける（開くだけ）。
    OpenOnPc { session: String, pc_id: String },
    /// その会話を PC の画面のターミナルのウィンドウで続ける（`topen`・裏の会話・Codex は同じ会話、ほかは別の会話として開く＝サーバーが決める）。
    OpenTerminal { session: String, pc_id: String },
    /// ファイル・画像を付けて送る。core がサーバーへファイルを置いてから（`fput`→`fdat`→`fend`→`fsaved`）、置いた場所を足した文を送る。
    /// 進みと結果は core が `UiState` へ返す（`attach_progress`・`attach_finished`）。`later`＝作業中の会話（文は後で送るに預ける）。
    SendFiles { session: String, text: String, files: Vec<AttachFile>, later: bool },
    /// 物の塊（`ObjCard::oid`）の中身をサーバーへ頼む（見える所に来た時・取れなかった物の頼み直し）。取れたら `ObjState::Ready` になる。
    ObjFetch { session: String, oid: String },
    /// 物を一時の置き場へ保存して OS の既定のアプリで開く（HTML・PDF の「保存して開く」・押した時だけ）。まだ取れていなければ取ってから。
    ObjOpen { session: String, oid: String },
    /// 物をダウンロードの置き場へ保存する（画像・Markdown・汎用ファイルの「保存」「ダウンロード」）。まだ取れていなければ取ってから。
    ObjSave { session: String, oid: String },
    /// 保存したファイルの場所をフォルダで開く（Windows は Explorer で選択・ほかは親フォルダ）。
    ObjReveal { path: std::path::PathBuf },
    /// PC のターミナルを開く（本人の確かめが済んだ後だけ積む・前に開いていたターミナルは閉じる）。`cols`・`rows` は画面の字の数。
    /// `conv` があれば、その会話の続きを CLI で動かす端末（`tconv`）。
    TermOpen { pc_id: String, conv: Option<String>, cols: u16, rows: u16 },
    /// ターミナルへ打つ（最後に Enter を足す＝「1 行ずつ入力」の欄）。打った字は帯・記録に出さない（積むのは `UiState::push_quiet`）。
    TermInput { pc_id: String, text: String },
    /// ターミナルへ直に打ったキー・貼り付け（VT の印にした字をそのまま・Enter は足さない）。帯・記録に出さない。
    TermKeys { pc_id: String, text: String },
    /// ターミナルへ Ctrl+C（中断）。
    TermCtrlC { pc_id: String },
    /// ターミナルを閉じる（PC の端末も閉じる）。
    TermClose { pc_id: String },
    /// ターミナルのウィンドウの字の数が変わった（`tsize`・開いている間だけ送る）。
    TermResize { pc_id: String, cols: u16, rows: u16 },
    /// プロジェクトを作る（`proj <n> new`・caps `proj`）。`session` があれば作ってそのまま入れる（`pc_id` はその会話の PC）。`name` は `proj_clean_name` を通した物。
    /// 結果（同じ名前がある・上限など）は帯に出る。
    ProjNew { pc_id: String, name: String, session: Option<String> },
    /// プロジェクトの名前を変える（`proj <n> ren`・その PC のプロジェクトの id）。
    ProjRename { pc_id: String, id: String, name: String },
    /// プロジェクトを 1 つ上（`up`）・下へ動かす（その PC の並びで隣と入れ替え）。
    ProjShift { pc_id: String, id: String, up: bool },
    /// プロジェクトを手で並べ替える（`proj <n> order <版> <id,…>`・caps `projo`）。`ids`＝その PC のプロジェクトの全部の新しい並び（先頭が上）・
    /// `ver`＝画面が並びを見た時の版（違えばサーバーは何も変えず `stale`）。
    ProjOrder { pc_id: String, ver: u64, ids: Vec<String> },
    /// プロジェクトを削除する（中の会話は未分類へ戻る・会話は消えない）。
    ProjDelete { pc_id: String, id: String },
    /// 会話をプロジェクトへ移す（`proj <n> move`）。`to`＝その会話の PC のプロジェクトの id・None＝未分類へ戻す。
    ProjMove { session: String, to: Option<String> },
    /// 会話をピン留めする（`on`）・外す（`proj <n> pin|unpin`・caps `projpin`・外すと元のプロジェクトへ戻る）。
    ProjPin { session: String, on: bool },
    /// 会話を、名前で選んだプロジェクトへ移す（`proj <n> moveto`＝その名前が会話の PC に無ければサーバーが作って入れる＝2 台以上のまとめた群へ移す時）。
    ProjMoveTo { session: String, name: String },
    /// 会話をアーカイブする（`on`＝true）・アーカイブから戻す（false）。`proj <n> arch|unarch <lid>`（caps `arch`）。戻す先はサーバーが元のプロジェクトを覚えている。
    ArchSet { session: String, on: bool },
    /// 元のプロジェクト名でまとめて戻す（`proj <n> unarchp <名前b64|->`・None＝元のプロジェクトが無い会話を未分類へ）。`pc_id` はその会話の PC。
    ArchRestoreProj { pc_id: String, name: Option<String> },
    /// プロジェクトを消して、中の会話をまとめてアーカイブする（`proj <n> delall <id> <版>`）。`ver`＝画面が件数を確かめた時のその PC のプロジェクトの版。
    ProjDeleteAll { pc_id: String, id: String, ver: u64 },
}

impl Action {
    /// 送った物が会話の流れ（送信中の吹き出し・答えの領収）か並んだ文のカードに出る頼みか（下のバーに「送った: …」を出さない）。
    pub fn shows_in_flow(&self) -> bool {
        matches!(self, Action::Send { .. } | Action::SendLater { .. } | Action::SendFiles { .. } | Action::Reply { .. } | Action::Perm { .. } | Action::Ask { .. } | Action::Plan { .. } | Action::More { .. })
    }

    /// 画面の下の小さな帯に出す1行（「送った: …」）。字は頭の 30 字まで。
    pub fn describe(&self) -> String {
        fn head(s: &str) -> String {
            let one: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
            let mut it = one.chars();
            let cut: String = it.by_ref().take(30).collect();
            if it.next().is_some() { format!("{cut}…") } else { cut }
        }
        let q = |s: &str| tf("sent.quoted", &[("text", s)]);
        let one = |key: &'static str, text: &str| tf(key, &[("text", &head(text))]);
        match self {
            Action::Send { text, .. } => one("sent.send", text),
            Action::SendLater { text, .. } => one("sent.later", text),
            Action::QueueRemove { text, .. } => one("sent.queue_remove", text),
            Action::QueueMove { text, .. } => one("sent.queue_move", text),
            Action::QueueNow { text, .. } => one("sent.queue_now", text),
            Action::SrvQueueCancel { edit: true, .. } => t("sent.srvq_edit").to_owned(),
            Action::SrvQueueCancel { .. } => t("sent.srvq_cancel").to_owned(),
            Action::SrvQueueNow { .. } => t("sent.srvq_now").to_owned(),
            Action::SrvQueueStop { .. } => t("sent.srvq_stop").to_owned(),
            Action::SrvQueueGo { .. } => t("sent.srvq_go").to_owned(),
            Action::SrvQueueClose { .. } => t("sent.srvq_close").to_owned(),
            Action::Stop { .. } => t("sent.stop").to_owned(),
            Action::More { .. } => t("sent.more").to_owned(),
            Action::Perm { answer, .. } => match answer {
                PermAnswer::Allow => t("sent.allow").to_owned(),
                PermAnswer::AllowSession => t("sent.allow_session").to_owned(),
                PermAnswer::Deny(why) if why.is_empty() => t("sent.deny").to_owned(),
                PermAnswer::Deny(why) => one("sent.deny_why", why),
            },
            Action::Ask { .. } => t("sent.ask").to_owned(),
            Action::Plan { answer, .. } => match answer {
                PlanAnswer::Approve => t("sent.plan_ok").to_owned(),
                PlanAnswer::Revise(note) => one("sent.plan_revise", note),
            },
            Action::Reply { text, .. } => one("sent.send", text),
            Action::NewSession { text, files, .. } if !files.is_empty() => tn("sent.new_files", files.len() as i64, &[("text", &head(text))]),
            Action::NewSession { text, .. } => one("sent.new", text),
            Action::Forward { text, .. } => one("sent.forward", text),
            Action::MakeFolder { name, .. } => one("sent.make_folder", name),
            Action::Handoff { text, .. } => tf("sent.handoff", &[("text", &if text.is_empty() { String::new() } else { q(&head(text)) })]),
            Action::OpenOnPc { pc_id, .. } => tf("sent.open_pc", &[("pc", pc_id)]),
            Action::OpenTerminal { pc_id, .. } => tf("sent.open_term", &[("pc", pc_id)]),
            Action::ObjFetch { .. } => t("sent.obj_fetch").to_owned(),
            Action::ObjOpen { .. } => t("sent.obj_open").to_owned(),
            Action::ObjSave { .. } => t("sent.obj_save").to_owned(),
            Action::ObjReveal { .. } => t("sent.obj_reveal").to_owned(),
            // ターミナルへ打った字は帯に出さない
            Action::TermOpen { .. } => t("sent.term_opening").to_owned(),
            Action::TermInput { .. } | Action::TermKeys { .. } => t("sent.term_input").to_owned(),
            Action::TermCtrlC { .. } => t("sent.term_ctrlc").to_owned(),
            Action::TermClose { .. } => t("sent.term_closed").to_owned(),
            Action::TermResize { .. } => t("sent.term_resized").to_owned(),
            Action::ProjNew { name, session: Some(_), .. } => one("sent.proj_new_move", name),
            Action::ProjNew { name, .. } => one("sent.proj_new", name),
            Action::ProjRename { name, .. } => one("sent.proj_rename", name),
            Action::ProjShift { up: true, .. } => t("sent.proj_up").to_owned(),
            Action::ProjShift { .. } => t("sent.proj_down").to_owned(),
            Action::ProjOrder { .. } => t("sent.proj_order").to_owned(),
            Action::SetModel { .. } => t("sent.set_model").to_owned(),
            Action::SetPerm { .. } => t("sent.set_perm").to_owned(),
            Action::SetKeepalive { .. } => t("sent.set_keepalive").to_owned(),
            Action::SetAlias { .. } => t("sent.set_alias").to_owned(),
            Action::ProjDelete { .. } => t("sent.proj_delete").to_owned(),
            Action::ProjMove { to: None, .. } => t("sent.proj_unsorted").to_owned(),
            Action::ProjMove { .. } => t("sent.proj_move").to_owned(),
            Action::ProjPin { on: true, .. } => t("sent.proj_pin").to_owned(),
            Action::ProjPin { .. } => t("sent.proj_unpin").to_owned(),
            Action::ProjMoveTo { name, .. } => one("sent.proj_move_to", name),
            Action::ArchSet { on: true, .. } => t("sent.arch").to_owned(),
            Action::ArchSet { .. } => t("sent.unarch").to_owned(),
            Action::ArchRestoreProj { name: Some(n), .. } => one("sent.arch_restore", n),
            Action::ArchRestoreProj { .. } => t("sent.arch_restore_none").to_owned(),
            Action::ProjDeleteAll { .. } => t("sent.proj_delete_all").to_owned(),
            Action::SendFiles { text, files, .. } => {
                let t = head(text);
                tn("sent.files", files.len() as i64, &[("text", &if t.is_empty() { String::new() } else { q(&t) })])
            }
        }
    }
}

// ---------------------------------------------------------------- 右のサイドバー

/// 変わったファイル1つ（この会話で直した・書いたファイル）。
#[derive(Clone, Debug, PartialEq)]
pub struct ChangedFile {
    /// ファイルの道（`/` 区切り）。
    pub path: String,
    pub added: u32,
    pub removed: u32,
    /// 差分の行（長ければ「⋯」の行で省く）。
    pub diff: Vec<DiffLine>,
}

/// 差分の1行。
#[derive(Clone, Debug, PartialEq)]
pub struct DiffLine {
    pub kind: DiffKind,
    /// 行の字（先頭の `+` `-` は付けない）。
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiffKind {
    Add,
    Remove,
    /// 前後の変わっていない行。
    Context,
    /// 省いた所（「⋯ 大きい直し」）。
    Skip,
}

/// 会話の中で書かれた Markdown 1枚（Write の中身など）。
#[derive(Clone, Debug, PartialEq)]
pub struct MdDoc {
    /// 題（ファイル名）。
    pub title: String,
    /// Markdown の字（そのまま）。
    pub body: String,
}

/// ターミナルの出力1件（会話で走った命令とその結果）。
#[derive(Clone, Debug, PartialEq)]
pub struct TermEntry {
    pub command: String,
    /// 結果の字（長ければ画面側で切る）。
    pub output: String,
    /// 走った時刻（ミリ秒）。
    pub ms: i64,
    /// 成功したか（不明なら None）。
    pub ok: Option<bool>,
}

/// この会話のコンテキスト（AI が一度に覚えておける量）の使用量。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContextUsage {
    /// 使ったトークン（`basis` が `UsedUnknown` の時は 0＝数字に使わない）。
    pub used: u64,
    /// ウィンドウの大きさ（トークン・不明なら None）。
    pub window: Option<u64>,
    /// 数字の確かさ（ウィンドウが推定・使った量が不明）。
    pub basis: pc_core::proto::CtxBasis,
}

impl ContextUsage {
    /// 使った量が分かるか（圧縮の直後は不明＝数字もバーも出さない）。
    pub fn used_known(&self) -> bool {
        self.basis != pc_core::proto::CtxBasis::UsedUnknown
    }

    /// ウィンドウが推定のままか（サーバーの e）。ただし使った量が 20 万を超えている時の 100 万の推定は、枠が必ず 100 万＝確かなウィンドウとして扱う（`false`）。
    /// 推定のままの時は、画面はバーを色を付けずに（灰色の塗り）出し、数字の後ろに「推定」を付ける。
    pub fn is_estimate(&self) -> bool {
        self.basis == pc_core::proto::CtxBasis::Estimated && !(self.window == Some(1_000_000) && self.used > 200_000)
    }

    /// 使った割合（0〜100）。ウィンドウが不明・使った量が不明なら None。ウィンドウが推定でもバーは出す（`is_estimate` の時は灰色・「推定」つき）。
    pub fn percent(&self) -> Option<f32> {
        self.window.filter(|w| *w > 0 && self.used_known()).map(|w| (self.used as f32 / w as f32 * 100.0).min(100.0))
    }
}

/// アカウント（Claude など）の使用量の枠。
#[derive(Clone, Debug, PartialEq)]
pub struct AccountUsage {
    /// 表示名（Claude・Codex）。
    pub name: String,
    /// 5時間の枠。
    pub five_hour: Option<Quota>,
    /// 週の枠。
    pub week: Option<Quota>,
    /// 5時間・週のどちらでもない枠（「Weekly · Fable」「日」「月」など）。サーバーが返した名前のまま（短くして出す）。
    /// プランで枠は変わる（Ultra は5時間が無い）＝返ってきた枠だけを出し、別の枠を5時間・週の欄へ繰り上げない。
    pub others: Vec<(String, Quota)>,
}

/// ある PC が受け取った、アカウント1つ分の使用量（枠はサーバーが返した名前・順のまま）。
#[derive(Clone, Debug, PartialEq)]
pub struct PcUsage {
    /// アカウント名（Claude・Codex など＝`AiKind::label` と同じ字で当てる）。
    pub name: String,
    pub wins: Vec<UsageWin>,
}

/// 使用量の枠の持ち主（使用量を出す 3 つの AI）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UsageOwner {
    Claude,
    Codex,
    Antigravity,
}

impl UsageOwner {
    pub const ALL: [UsageOwner; 3] = [UsageOwner::Claude, UsageOwner::Codex, UsageOwner::Antigravity];
    pub fn name(self) -> &'static str {
        match self {
            UsageOwner::Claude => "Claude",
            UsageOwner::Codex => "Codex",
            UsageOwner::Antigravity => "Antigravity",
        }
    }
    pub(crate) fn of_name(name: &str) -> Option<UsageOwner> {
        Self::ALL.into_iter().find(|o| o.name() == name)
    }
    /// 枠の名前の頭から持ち主を決める（Codex・Gemini・Antigravity・Claude/GPT・外部・External）。分からない名前（Claude の「Weekly …」「5時間」等）は None＝群のまま。
    pub(crate) fn of_label(label: &str) -> Option<UsageOwner> {
        let s = label.trim_start();
        if s.starts_with("Codex") {
            Some(UsageOwner::Codex)
        } else if ["Gemini", "Antigravity", "Claude/GPT", "外部", "External"].iter().any(|h| s.starts_with(h)) {
            Some(UsageOwner::Antigravity)
        } else {
            None
        }
    }
}

/// 名前の終わりの「（1/20 10:22 時点）」（配布サーバーが読んだ時刻の印）を外す。返すのは（外した名前・印の中の字「1/20 10:22 時点」）。全角・半角の括弧どちらも。
pub fn split_asof(label: &str) -> (&str, Option<&str>) {
    let t = label.trim_end();
    let Some(body) = t.strip_suffix('）').or_else(|| t.strip_suffix(')')) else { return (label, None) };
    let Some(open) = body.rfind(['（', '(']) else { return (label, None) };
    let inner = body[open..].trim_start_matches(['（', '(']).trim();
    if inner.ends_with("時点") && !inner.contains(['（', '(', '）', ')']) { (body[..open].trim_end(), Some(inner)) } else { (label, None) }
}

/// 画面に出す枠の名前（スマホの下の使用量と同じ決め）。モデル名つきの週の枠は名前だけ（「Weekly · Fable」「Fable（週）」「Fable (Weekly)」→「Fable」・幅を取らない）。
/// ほかは `long_usage_label` のまま。期間も要る所（乗せた時の説明・読み上げ）は `long_usage_label` を使う。
pub fn short_usage_label(label: &str) -> String {
    let s = bare_usage_label(label);
    if let Some(m) = s.strip_suffix("（週）").map(str::trim).filter(|m| !m.is_empty()) {
        return m.to_owned();
    }
    if let Some(m) = strip_weekly_paren(s) {
        return m.to_owned();
    }
    let long = long_usage_label(label);
    // 「週 <範囲>」の形になるのは英語の「Weekly · <範囲>」だけ（日本語の「週 …」は period_name が読まない）
    match period_name(s).and_then(|_| long.strip_prefix(&format!("{} ", t("usage.weekly")))) {
        Some(m) => m.to_owned(),
        None => long,
    }
}

/// 末尾の `(週)`・`(Weekly)`（大小文字・全半角括弧を問わない）からモデル名を取り出す。中身が空なら None。
fn strip_weekly_paren(s: &str) -> Option<&str> {
    let inner = s.strip_suffix(['）', ')'])?;
    let head = if let Some(b) = inner.strip_suffix('週').and_then(|x| x.strip_suffix(['（', '('])) {
        b
    } else if let Some((b, tail)) = inner.rsplit_once(['（', '(']) {
        if tail.trim().eq_ignore_ascii_case("weekly") { b } else { return None }
    } else {
        return None;
    };
    let m = head.trim();
    (!m.is_empty()).then_some(m)
}

/// 狭いステータスバー向けの短い枠の名前（英語の「5-hour」→「5h」・「Weekly」→「Wk」・「N-day」→「Nd」・「Daily」→「1d」・「Monthly」→「Mo」・「External」→「Ext」・日本語の「5時間」→「5h」）。
/// モデル名だけの枠（「Fable」等）や日本語の 1 字（「週」「日」「月」）はそのまま。
pub fn compact_usage_label(label: &str) -> String {
    let short = short_usage_label(label);
    let cs: Vec<char> = short.chars().collect();
    let mut out = String::with_capacity(short.len());
    let mut i = 0;
    while i < cs.len() {
        if cs[i].is_ascii_digit() {
            let mut k = i;
            while k < cs.len() && cs[k].is_ascii_digit() {
                k += 1;
            }
            let num: String = cs[i..k].iter().collect();
            if num.len() <= 3 {
                let mut m = k;
                while m < cs.len() && cs[m] == ' ' {
                    m += 1;
                }
                if cs.get(m) == Some(&'時') && cs.get(m + 1) == Some(&'間') {
                    out.push_str(&num);
                    out.push('h');
                    i = m + 2;
                    continue;
                }
                if cs.get(m) == Some(&'日') {
                    out.push_str(&num);
                    out.push('d');
                    i = m + if cs.get(m + 1) == Some(&'間') { 2 } else { 1 };
                    continue;
                }
                let rest: String = cs[k..].iter().collect();
                if rest.get(..5).is_some_and(|h| h.eq_ignore_ascii_case("-hour")) && !rest.chars().nth(5).is_some_and(char::is_alphanumeric) {
                    out.push_str(&num);
                    out.push('h');
                    i = k + 5;
                    continue;
                }
                if rest.get(..4).is_some_and(|h| h.eq_ignore_ascii_case("-day")) && !rest.chars().nth(4).is_some_and(char::is_alphanumeric) {
                    out.push_str(&num);
                    out.push('d');
                    i = k + 4;
                    continue;
                }
            }
        }
        let word_start = i == 0 || !cs[i - 1].is_ascii_alphanumeric();
        if word_start && cs[i].is_ascii_alphabetic() {
            let mut k = i;
            while k < cs.len() && cs[k].is_ascii_alphabetic() {
                k += 1;
            }
            let w: String = cs[i..k].iter().collect();
            let rep = if w.eq_ignore_ascii_case("weekly") {
                Some("Wk")
            } else if w.eq_ignore_ascii_case("daily") {
                Some("1d")
            } else if w.eq_ignore_ascii_case("monthly") {
                Some("Mo")
            } else if w.eq_ignore_ascii_case("external") {
                Some("Ext")
            } else {
                None
            };
            if let Some(r) = rep {
                out.push_str(r);
                i = k;
                continue;
            }
        }
        out.push(cs[i]);
        i += 1;
    }
    out
}

/// サイドバーのアカウント使用量の枠の種別（構造で分類し、モデル別の週枠を全体の週枠へ入れない）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UsageSlot {
    FiveHour,
    Weekly,
    Other,
}

/// サーバーの使用量の枠の名前を「5時間枠」「週枠」「その他（モデル別など）」に分類する。
pub fn classify_usage_win(label: &str) -> UsageSlot {
    let s = bare_usage_label(label);
    if s.is_empty() || s.strip_suffix("（週）").is_some() || strip_weekly_paren(s).is_some() {
        return UsageSlot::Other;
    }
    // 英語の期間形（"5-hour limit", "Weekly · all models", "Weekly · Fable", "7-day" 等）は範囲の有無で判定
    if let Some((kind, scoped)) = period_kind(s) {
        if scoped {
            return UsageSlot::Other;
        }
        return match kind {
            PeriodKind::Hour => UsageSlot::FiveHour,
            PeriodKind::Week | PeriodKind::SevenDay => UsageSlot::Weekly,
            PeriodKind::Other => UsageSlot::Other,
        };
    }
    let l = s.to_ascii_lowercase();
    if l == "5h" || l == "session" || is_ja_hour_only(s) {
        UsageSlot::FiveHour
    } else if (s.chars().count() == 1 && s.starts_with('週')) || l == "7d" {
        UsageSlot::Weekly
    } else {
        UsageSlot::Other
    }
}

#[derive(Clone, Copy)]
enum PeriodKind {
    Hour,
    Week,
    SevenDay,
    Other,
}

fn period_kind(s: &str) -> Option<(PeriodKind, bool)> {
    let end = s.find(|c: char| !(c.is_ascii_alphanumeric() || c == '-')).unwrap_or(s.len());
    let token = s[..end].to_ascii_lowercase();
    let kind = match token.as_str() {
        "weekly" => PeriodKind::Week,
        "daily" | "monthly" => PeriodKind::Other,
        token => {
            let (n, unit) = token.split_once('-')?;
            if n.is_empty() || n.len() > 3 || !n.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            match unit {
                "hour" => PeriodKind::Hour,
                "day" if n == "7" => PeriodKind::SevenDay,
                "day" => PeriodKind::Other,
                _ => return None,
            }
        }
    };
    let mut rest = s[end..].trim_start();
    if rest.len() < s[end..].len() {
        if let Some(r) = rest.get(..5).filter(|w| w.eq_ignore_ascii_case("limit")).map(|_| &rest[5..]) {
            if r.is_empty() || r.starts_with(|c: char| c.is_whitespace() || "·・-".contains(c)) {
                rest = r.trim_start();
            }
        }
    }
    if rest.is_empty() {
        return Some((kind, false));
    }
    let scope = rest.strip_prefix(['·', '・', '-'])?.trim();
    Some((kind, !scope.is_empty() && !scope.eq_ignore_ascii_case("all models")))
}

/// 単独の「5時間」「5 時間」などの時間枠か（モデル名などの付かない全体枠だけ）。
fn is_ja_hour_only(s: &str) -> bool {
    let cs: Vec<char> = s.trim().chars().collect();
    let mut k = 0;
    while k < cs.len() && cs[k].is_ascii_digit() {
        k += 1;
    }
    if k == 0 || k > 3 {
        return false;
    }
    while k < cs.len() && cs[k] == ' ' {
        k += 1;
    }
    k + 2 == cs.len() && cs[k] == '時' && cs[k + 1] == '間'
}

/// 枠の名前の期間つきの出し方（スマホの `winName`・`codexWinName`・`agyPart` と同じ決め）。持ち主の頭と「（… 時点）」の印を外し、
/// 英語の期間を短い日本語に: 「5-hour limit」→「5時間」・「Weekly · all models」→「週」・「Weekly · Fable」→「週 Fable」・「Daily」→「日」。知らない形（「Gemini 週」「月」等）はそのまま。
pub fn long_usage_label(label: &str) -> String {
    let s = bare_usage_label(label);
    period_name(s).unwrap_or_else(|| ja_win_en(s))
}

/// 枠の名前から持ち主の頭（「Codex 」「Antigravity 」）と「（… 時点）」の印を外した残り。
fn bare_usage_label(label: &str) -> &str {
    let s = split_asof(label).0.trim();
    let own = ["Antigravity", "Codex"].iter().find_map(|h| {
        let rest = s.strip_prefix(h)?;
        let sep = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '・');
        (sep.len() < rest.len() || sep.is_empty()).then_some(sep)
    });
    match own {
        Some(rest) if !rest.is_empty() => rest.trim(),
        _ => s,
    }
}

/// サーバー・配布サーバーが日本語で送る枠の名前（「週」「5時間」「Opus（週）」「外部 週」「7日間 1.2万/約50万」「Claude/GPT 週」）を、
/// English の時だけ表の言葉に置き換える（スマホの `Model.jaWinEn` と同じ決め）。日本語の時と知らない語はそのまま。
pub fn ja_win_en(s: &str) -> String {
    if pc_core::i18n::lang() != pc_core::i18n::Lang::En {
        return s.to_owned();
    }
    let cs: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < cs.len() {
        let rest: String = cs[i..].iter().collect();
        // 数（「約」が付く事がある）＋千・万・億 → 12k・1.5M・2B
        let about = rest.starts_with('約');
        let j = if about { i + 1 } else { i };
        let mut k = j;
        while k < cs.len() && (cs[k].is_ascii_digit() || (cs[k] == '.' && k > j)) {
            k += 1;
        }
        if k > j {
            let num: String = cs[j..k].iter().collect();
            let mut m = k;
            while m < cs.len() && cs[m] == ' ' {
                m += 1;
            }
            let unit = cs.get(k).copied();
            let mult = match unit {
                Some('千') => Some(1e3),
                Some('万') => Some(1e4),
                Some('億') => Some(1e8),
                _ => None,
            };
            if let (Some(mult), Ok(v)) = (mult, num.parse::<f64>()) {
                let v = v * mult;
                let n = if v >= 1e9 { format!("{}B", trim1(v / 1e9)) } else if v >= 1e6 { format!("{}M", trim1(v / 1e6)) } else { format!("{}k", trim1(v / 1e3)) };
                out.push_str(&if about { tf("usage.about", &[("n", &n)]) } else { n });
                i = k + 1;
                continue;
            }
            if !about && num.len() <= 3 && !num.contains('.') {
                let after: String = cs[m..].iter().collect();
                if after.starts_with("時間") {
                    out.push_str(&tf("usage.hours", &[("n", &num)]));
                    i = m + 2;
                    continue;
                }
                if after.starts_with('日') {
                    out.push_str(&tf("usage.days", &[("n", &num)]));
                    i = m + if after.starts_with("日間") { 2 } else { 1 };
                    continue;
                }
            }
        }
        if rest.starts_with("（週）") {
            out.push_str(&format!(" ({})", t("usage.weekly")));
            i += 3;
        } else if rest.starts_with('週') {
            out.push_str(t("usage.weekly"));
            i += 1;
        } else if rest.starts_with("外部") {
            out.push_str(t("usage.external"));
            i += 2;
        } else if rest.starts_with('・') {
            out.push_str(" · ");
            i += 1;
        } else {
            out.push(cs[i]);
            i += 1;
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn trim1(v: f64) -> String {
    let s = format!("{v:.1}");
    s.strip_suffix(".0").map(str::to_owned).unwrap_or(s)
}

/// 「1/20 10:22 時点」の印を今の言葉で（English は「as of 1/20 10:22」）。
pub fn asof_label(inner: &str) -> String {
    let at = inner.trim().strip_suffix("時点").unwrap_or(inner).trim();
    tf("usage.asof", &[("t", at)])
}

/// 「<期間> [limit] [· <範囲>]」の英語の形を短い字（今の言葉の期間名・表 `usage.*`）に（all models は範囲なし）。読めない形は None。
fn period_name(s: &str) -> Option<String> {
    let end = s.find(|c: char| !(c.is_ascii_alphanumeric() || c == '-')).unwrap_or(s.len());
    let token = s[..end].to_ascii_lowercase();
    let head = match token.as_str() {
        "weekly" => t("usage.weekly").to_owned(),
        "daily" => t("usage.daily").to_owned(),
        "monthly" => t("usage.monthly").to_owned(),
        token => {
            let (n, unit) = token.split_once('-')?;
            if n.is_empty() || n.len() > 3 || !n.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            match unit {
                "hour" => tf("usage.hours", &[("n", n)]),
                "day" => tf("usage.days", &[("n", n)]),
                _ => return None,
            }
        }
    };
    let mut rest = s[end..].trim_start();
    if rest.len() < s[end..].len() {
        if let Some(r) = rest.get(..5).filter(|w| w.eq_ignore_ascii_case("limit")).map(|_| &rest[5..]) {
            if r.is_empty() || r.starts_with(|c: char| c.is_whitespace() || "·・-".contains(c)) {
                rest = r.trim_start();
            }
        }
    }
    if rest.is_empty() {
        return Some(head);
    }
    let scope = rest.strip_prefix(['·', '・', '-'])?.trim();
    Some(if scope.is_empty() || scope.eq_ignore_ascii_case("all models") { head } else { format!("{head} {scope}") })
}

/// サーバーが返した枠1つ（名前は決め打ちしない＝「5時間」「週」以外が来てもそのまま出す）。
#[derive(Clone, Debug, PartialEq)]
pub struct UsageWin {
    /// 枠の名前（サーバーの字のまま）。
    pub label: String,
    /// 使った割合（0〜100）。
    pub percent: f32,
    /// 枠が戻る時刻（ミリ秒・不明なら None）。
    pub resets_ms: Option<i64>,
}

/// 枠1つ。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quota {
    /// 使った割合（0〜100）。
    pub percent: f32,
    /// 枠が戻る時刻（ミリ秒・不明なら None）。
    pub resets_ms: Option<i64>,
}

/// タスク（TODO）1つ。
#[derive(Clone, Debug, PartialEq)]
pub struct Task {
    pub text: String,
    pub state: TaskState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskState {
    Pending,
    InProgress,
    Done,
}

// ---------------------------------------------------------------- 設定

/// 入力欄で「送る」キー（設定画面で選ぶ）。既定は Ctrl+Enter（Enter は改行）。
/// 入力欄（`ui/input.rs`）がこの値を読んで切り替える（`UiState::send_key`）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SendKey {
    /// Ctrl+Enter で送る（Enter は改行）。
    #[default]
    CtrlEnter,
    /// Enter で送る（Shift+Enter で改行）。
    Enter,
}

impl SendKey {
    pub const ALL: [SendKey; 2] = [SendKey::CtrlEnter, SendKey::Enter];
    pub fn label(self) -> &'static str {
        match self {
            SendKey::CtrlEnter => "Ctrl+Enter",
            SendKey::Enter => "Enter",
        }
    }
}

// ---------------------------------------------------------------- 小さな道具

/// 返事の頭の区切り線（`answer-format`「最終回答の区切り線」）の左右の四角。🟩済み・🟦返事待ち・🟨注意・🟧作業中・🟥失敗・🟪報告・⬜どれでもない。
pub const SEPARATOR_SQUARES: [char; 7] = ['🟩', '🟦', '🟨', '🟧', '🟥', '🟪', '⬜'];

/// 区切り線の2行目（表の下の線）。
pub const SEPARATOR_RULE: &str = "|:---:|";

/// 区切り線の1行目（`| 🟦 **要約** 🟦 |`）なら（四角・要約）。左右の四角が同じ物でない・`**` で挟んでいない・要約が空の時は None（普通の表として扱う）。
/// 2行目（`SEPARATOR_RULE`）が続くかは呼ぶ側が確かめる。
pub fn separator_of(line: &str) -> Option<(char, &str)> {
    let inner = line.trim().strip_prefix('|')?.strip_suffix('|')?.trim();
    let left = inner.chars().next().filter(|c| SEPARATOR_SQUARES.contains(c))?;
    let rest = inner[left.len_utf8()..].trim_start();
    let rest = rest.strip_suffix(left)?.trim_end();
    let summary = rest.strip_prefix("**")?.strip_suffix("**")?.trim();
    (!summary.is_empty() && !summary.contains("**")).then_some((left, summary))
}

/// 一覧のプレビューなど、1行の字にする時の Markdown の印の外し方（見出しの `#`・`**`・`` ` ``・リンクは文字だけ・区切り線は「四角 要約」）。字の中身は変えない（表示だけ）。
pub fn plain_preview(text: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut lines = text.lines().peekable();
    while let Some(line) = lines.next() {
        if let Some((sq, summary)) = separator_of(line) {
            if lines.peek().is_some_and(|n| n.trim() == SEPARATOR_RULE) {
                lines.next();
                out.push(format!("{sq} {summary}"));
                continue;
            }
        }
        let t = line.trim_start();
        let t = if t.starts_with('#') { t.trim_start_matches('#').trim_start() } else { t };
        out.push(strip_marks(t));
    }
    out.join(" ")
}

/// `**`・`` ` ``を外し、`[文字](URL)` は文字だけにする。
fn strip_marks(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('[') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        match after.find("](").and_then(|m| after[m + 2..].find(')').map(|e| (m, e))) {
            Some((m, e)) => {
                out.push_str(&after[..m]);
                rest = &after[m + 2 + e + 1..];
            }
            None => {
                out.push('[');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out.replace("**", "").replace('`', "")
}

/// 経過時間の字（「たった今」「3分前」「2時間前」「4日前」・英語は「just now」「3 minutes ago」）。未来なら「たった今」。字は `ui/when.rs`（日付・時刻の字は1か所）。
pub fn elapsed_label(now_ms: i64, then_ms: i64) -> String {
    crate::ui::when::ago(now_ms, then_ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    use pc_core::proto::CapVal;

    fn word(k: &str, v: &str) -> (String, CapVal) {
        (k.to_string(), CapVal::Word(v.to_string()))
    }
    fn list(k: &str, v: &[&str]) -> (String, CapVal) {
        (k.to_string(), CapVal::List(v.iter().map(|s| s.to_string()).collect()))
    }
    fn text(k: &str, v: &str) -> (String, CapVal) {
        (k.to_string(), CapVal::Text(v.to_string()))
    }

    /// 「できる事の表」は 64 種類まで・同じ種類は置き換え（上限を超えても既に覚えた種類は更新できる）。
    #[test]
    fn caps_table_keeps_at_most_64_kinds() {
        let mut all = AiCaps::default();
        for i in 0..70 {
            all.put(&format!("k{i}cli"), &[word("login", "agy")]);
        }
        assert_eq!(all.0.len(), pc_core::proto::CAP_KINDS_MAX);
        assert!(all.has("k63cli") && !all.has("k64cli"));
        all.put("k0cli", &[word("login", "codex")]);
        assert_eq!(all.0.len(), 64);
        assert_eq!(all.login("k0cli"), Some("codex"));
        all.clear();
        assert!(all.is_empty() && !all.has("k0cli"));
    }

    /// 段③の鍵の読み出し: perm・pk・ask は知っている語だけ（重なりは 1 つ）・`-` だけの ask は空・知らない語だけなら None・型違いは None。
    #[test]
    fn caps_table_reads_perm_pk_ask_and_descriptions() {
        let mut t = AiCaps::default();
        t.put(
            "ccli",
            &[
                list("perm", &["ask", "auto", "plan", "zzz", "ask"]),
                list("pk", &["allow_once", "allow_always", "reject_once", "nope"]),
                list("ask", &["choice", "text", "multi"]),
                text("pd_ask_t", "毎回聞きます"),
                text("pd_auto_t", "自動の説明"),
                text("pd_plan_t", "計画の説明"),
            ],
        );
        t.put("qwencli", &[list("perm", &["zzz"]), list("ask", &["-"]), word("pk", "allow_once"), word("pd_auto_t", "ng")]);
        assert_eq!(t.perm("ccli"), Some(vec!["ask".into(), "auto".into(), "plan".into()]));
        assert_eq!(t.pk("ccli"), Some(vec!["allow_once".into(), "allow_always".into(), "reject_once".into()]));
        assert_eq!(t.ask("ccli"), Some(vec!["choice".into(), "text".into(), "multi".into()]));
        assert_eq!((t.perm_desc("ccli", "ask"), t.perm_desc("ccli", "auto"), t.perm_desc("ccli", "plan")), (Some("毎回聞きます"), Some("自動の説明"), Some("計画の説明")));
        assert_eq!(t.perm_desc("ccli", "accept"), None, "知らない型");
        assert_eq!((t.perm("qwencli"), t.ask("qwencli"), t.pk("qwencli")), (None, Some(vec![]), None), "知らない語だけ→None・`-`→空・語（型違い）→None");
        assert_eq!(t.perm_desc("qwencli", "auto"), None, "文でない値は説明にしない");
        assert_eq!((t.perm("nocli"), t.perm_desc("nocli", "auto")), (None, None));
    }

    /// 段⑤の鍵の読み出し: 語のリストは知っている語だけ・`-` は空・知らない語だけなら None・真偽・語は型違い／知らない語なら None。
    #[test]
    fn caps_table_reads_the_step5_keys() {
        let flag = |k: &str, v: bool| (k.to_string(), CapVal::Bool(v));
        let mut t = AiCaps::default();
        t.put(
            "ccli",
            &[
                list("side", &["ctx", "todo", "term", "zzz"]),
                flag("diff", true),
                flag("plan", false),
                list("topen", &["attach", "resume", "fork"]),
                word("mdl", "table"),
                list("sl", &["new", "conv"]),
                word("cont", "resume"),
                list("orch", &["boost", "swarm"]),
                flag("stop", true),
                flag("files", false),
                word("q", "srv"),
            ],
        );
        t.put("gcli", &[list("side", &["-"]), list("orch", &["-"]), list("sl", &["future"]), word("mdl", "future"), word("q", "NONE"), word("diff", "1"), flag("cont", true)]);
        assert_eq!(t.side("ccli"), Some(vec!["ctx".into(), "todo".into(), "term".into()]));
        assert_eq!((t.diff("ccli"), t.plan("ccli"), t.stop("ccli"), t.files("ccli")), (Some(true), Some(false), Some(true), Some(false)));
        assert_eq!(t.topen("ccli"), Some(vec!["attach".into(), "resume".into(), "fork".into()]));
        assert_eq!((t.mdl("ccli"), t.cont("ccli"), t.q("ccli")), (Some("table"), Some("resume"), Some("srv")));
        assert_eq!(t.sl("ccli"), Some(vec!["new".into(), "conv".into()]));
        assert_eq!(t.orch("ccli"), Some(vec!["boost".into(), "swarm".into()]));
        // `-` は空（出さない）・知らない語だけ・型違いは None（＝表が使えない＝今までの決め打ち）
        assert_eq!((t.side("gcli"), t.orch("gcli")), (Some(vec![]), Some(vec![])));
        assert_eq!((t.sl("gcli"), t.mdl("gcli"), t.q("gcli"), t.diff("gcli"), t.cont("gcli")), (None, None, None, None, None));
        // 行の無い種類
        assert_eq!((t.side("nocli"), t.plan("nocli"), t.orch("nocli"), t.sl("nocli")), (None, None, None, None));
    }

    /// 使用量は「その PC の表の群」で引く・群が `-` なら出さない・表が無い（`acp`・知らない語）は今まで通り AI の名前の一致・PC ごとに別。
    #[test]
    fn usage_is_found_by_the_pcs_group_and_falls_back_to_the_ai_name() {
        let u = |n: &str, pct: f32| PcUsage { name: n.into(), wins: vec![UsageWin { label: "5時間".into(), percent: pct, resets_ms: None }] };
        let mut a = AiCaps::default();
        a.put("ccli", &[word("usg", "codex")]);
        a.put("xcli", &[word("usg", "-")]);
        a.put("gcli", &[word("usg", "agy")]);
        a.put("qwencli", &[word("usg", "acp")]);
        let mut model = Model { pc_usage: HashMap::from([("a".to_string(), vec![u("Claude", 1.0), u("Codex", 2.0), u("Antigravity", 3.0)]), ("b".to_string(), vec![u("Claude", 11.0), u("Codex", 12.0)])]), ..Model::default() };
        let pct = |m: &Model, pc: &str, ai: &AiKind| m.usage_of(pc, ai).map(|u| u.wins[0].percent);
        // 表が無い間は今まで通り（名前の一致）
        assert_eq!((pct(&model, "a", &AiKind::Claude), pct(&model, "a", &AiKind::Codex), pct(&model, "a", &AiKind::Antigravity)), (Some(1.0), Some(2.0), Some(3.0)));
        model.ai_caps.insert("a".into(), a);
        assert_eq!(pct(&model, "a", &AiKind::Claude), Some(2.0), "Claude の会話は表の群 codex の使用量");
        assert_eq!(pct(&model, "a", &AiKind::Codex), None, "群 - は出さない");
        assert_eq!(pct(&model, "a", &AiKind::Antigravity), Some(3.0));
        assert_eq!(pct(&model, "a", &AiKind::Local), None);
        // acp は名前の群が無い＝AI の名前の一致（今と同じ・一致する名前が無ければ出ない）
        assert_eq!(pct(&model, "a", &AiKind::Other("qwencli".into())), None);
        // 別の PC は表が無い＝今まで通り（a の表に引きずられない）
        assert_eq!((pct(&model, "b", &AiKind::Claude), pct(&model, "b", &AiKind::Codex)), (Some(11.0), Some(12.0)));
    }

    /// モデル名つきの週の枠は画面の字では名前だけ（期間つきの出し方には「週」が残る）。期間が無いと見分けられない枠は変えない。
    #[test]
    fn model_scoped_weekly_windows_show_only_the_model_name() {
        for (from, short, long) in [
            ("Fable（週）", "Fable", "Fable（週）"),
            ("Opus（週）", "Opus", "Opus（週）"),
            ("Sonnet（週）", "Sonnet", "Sonnet（週）"),
            ("Weekly · Fable", "Fable", "週 Fable"),
            ("Fable（週）（12/20 10:22 時点）", "Fable", "Fable（週）"),
        ] {
            assert_eq!((short_usage_label(from).as_str(), long_usage_label(from).as_str()), (short, long), "{from}");
        }
        pc_core::i18n::with_lang(pc_core::i18n::Lang::En, || {
            for (from, short, long) in [("Fable（週）", "Fable", "Fable (Weekly)"), ("Weekly · Fable", "Fable", "Weekly Fable")] {
                assert_eq!((short_usage_label(from).as_str(), long_usage_label(from).as_str()), (short, long), "{from}");
            }
            for (from, to) in [("週", "Weekly"), ("Gemini 週", "Gemini Weekly"), ("Claude/GPT 週", "Claude/GPT Weekly"), ("Codex・週", "Weekly"), ("外部 週", "External Weekly"), ("Weekly · all models", "Weekly")] {
                assert_eq!(short_usage_label(from), to, "{from}");
            }
        });
        for (from, to) in [("週", "週"), ("5時間", "5時間"), ("Gemini 週", "Gemini 週"), ("Claude/GPT 週", "Claude/GPT 週"), ("Codex・週", "週"), ("外部 週", "外部 週"), ("週（目安）", "週（目安）"), ("（週）", "（週）")] {
            assert_eq!(short_usage_label(from), to, "{from}");
        }
    }

    /// 枠の名前の短縮: 週の英語の形だけ読んで短くする・知らない形はそのまま。
    #[test]
    fn usage_window_labels_are_shortened_by_their_form_and_unknown_forms_stay() {
        for (from, to) in [
            ("Weekly · all models", "週"),
            ("Weekly · Fable", "Fable"),
            ("Weekly · Sonnet only", "Sonnet only"),
            ("weekly · All Models", "週"),
            ("Weekly", "週"),
            ("Weekly·Fable", "Fable"),
            ("5時間", "5時間"),
            ("週", "週"),
            ("Gemini 週", "Gemini 週"),
            ("Claude/GPT 5時間", "Claude/GPT 5時間"),
            ("5-hour limit", "5時間"),
            ("7-day", "7日"),
            ("Daily", "日"),
            ("Codex 5時間", "5時間"),
            ("Codex・週", "週"),
            ("Codex 5-hour limit", "5時間"),
            ("Antigravity Gemini 5時間(12/20 10:22 時点)", "Gemini 5時間"),
            ("Antigravity Gemini 週（12/20 10:22 時点）", "Gemini 週"),
            ("Antigravity Claude/GPT 5時間 （12/20 10:22 時点）", "Claude/GPT 5時間"),
            ("Weekly · Fable（12/20 10:22 時点）", "Fable"),
            ("Codexx", "Codexx"),
            ("外部 5時間", "外部 5時間"),
            ("Monthly · all models", "月"),
            ("Monthly", "月"),
            ("月", "月"),
            ("", ""),
        ] {
            assert_eq!(short_usage_label(from), to, "{from}");
        }
    }

    /// 名前の終わりの「（… 時点）」は全角・半角の括弧どちらも外して中の字を返す・時点でない括弧は外さない。
    #[test]
    fn the_as_of_tag_is_split_off_the_window_name() {
        assert_eq!(split_asof("Gemini 5時間(12/20 10:22 時点)"), ("Gemini 5時間", Some("12/20 10:22 時点")));
        assert_eq!(split_asof("Gemini 週 （12/20 10:22 時点）"), ("Gemini 週", Some("12/20 10:22 時点")));
        assert_eq!(split_asof("週（目安）"), ("週（目安）", None));
        assert_eq!(split_asof("5時間"), ("5時間", None));
    }

    /// 配布サーバー（配布サーバー）が 3 つの AI の枠を Claude の群に混ぜて送る形: 持ち主ごとに分ける（今の会話の AI の持ち主が先）・混ざっていなければそのまま・無い AI は借りる/出さない。
    #[test]
    fn a_mixed_usage_group_is_split_by_owner_with_the_current_ai_first() {
        let w = |l: &str, p: f32| UsageWin { label: l.into(), percent: p, resets_ms: None };
        let mixed = PcUsage {
            name: "Claude".into(),
            wins: vec![
                w("Weekly · all models", 65.0),
                w("Codex 5時間", 8.0),
                w("Antigravity Gemini 5時間(12/20 10:22 時点)", 11.0),
                w("Codex 週", 23.0),
                w("Antigravity Claude/GPT 週(12/20 10:22 時点)", 0.0),
            ],
        };
        let separate = vec![PcUsage { name: "Claude".into(), wins: vec![w("5時間", 1.0)] }, PcUsage { name: "Codex".into(), wins: vec![w("5時間", 2.0)] }];
        let model = Model { pc_usage: HashMap::from([("pi".to_string(), vec![mixed]), ("sep".to_string(), separate)]), ..Model::default() };
        let owners = |pc: &str, ai: &AiKind| model.usage_groups_of(pc, ai).iter().map(|g| (g.name.clone(), g.wins.len())).collect::<Vec<_>>();
        let named = |v: &[(&str, usize)]| v.iter().map(|(n, c)| (n.to_string(), *c)).collect::<Vec<_>>();
        assert_eq!(owners("pi", &AiKind::Claude), named(&[("Claude", 1), ("Codex", 2), ("Antigravity", 2)]));
        // Codex・Antigravity の会話は、群が無くても混ざった群から自分の枠を借りて先頭に
        assert_eq!(owners("pi", &AiKind::Codex), named(&[("Codex", 2), ("Claude", 1), ("Antigravity", 2)]));
        assert_eq!(owners("pi", &AiKind::Antigravity), named(&[("Antigravity", 2), ("Claude", 1), ("Codex", 2)]));
        // 混ざっていない（群が分かれている）PC は今まで通り自分の群だけ・無い AI は出さない
        assert_eq!(owners("sep", &AiKind::Claude), named(&[("Claude", 1)]));
        assert_eq!(owners("sep", &AiKind::Codex), named(&[("Codex", 1)]));
        assert_eq!(owners("sep", &AiKind::Antigravity), vec![]);
        // 混ざった群に持ち主の枠が無い AI は、ほかの AI の数字で埋めない
        let only_claude = Model { pc_usage: HashMap::from([("pi".to_string(), vec![PcUsage { name: "Claude".into(), wins: vec![w("Weekly", 5.0), w("Codex 週", 2.0)] }])]), ..Model::default() };
        assert!(only_claude.usage_groups_of("pi", &AiKind::Antigravity).is_empty());
        assert_eq!(only_claude.usage_groups_of("pi", &AiKind::Claude).len(), 2);
    }

    /// 権限の型の説明は表の `pd_<型>_t` を先に・無ければ今の直書き（自動の 3 社と、表の行を持たない他社の AI の一言）・表の行があるのに説明が無い他社は説明なし。
    #[test]
    fn permission_descriptions_prefer_the_table_then_the_hardcoded_text() {
        let claude_auto = "AI が判断して聞かずに進めます（危ないと見た物は聞きます）。決まった形の危ない命令（rm -rf 等）は止めます";
        let none = None;
        // 表が無い・表に行が無い: 今までと同じ字
        assert_eq!(PermissionMode::Auto.caution(&AiKind::Claude, none).as_deref(), Some(claude_auto));
        assert_eq!(PermissionMode::Auto.caution(&AiKind::Codex, none).as_deref(), Some("作業場所の中は聞かずに進みます。外・ネットは聞きます"));
        assert_eq!(PermissionMode::Auto.caution(&AiKind::Antigravity, none).as_deref(), Some("編集と安全な命令は聞かずに進み、元に戻せない物は聞きます"));
        assert_eq!(PermissionMode::Auto.caution(&AiKind::Other("Qwen Code".into()), none).as_deref(), Some("聞く回数を減らして進めます"));
        for p in [PermissionMode::AskEach, PermissionMode::Plan, PermissionMode::AcceptEdits] {
            assert_eq!(p.caution(&AiKind::Claude, none), None, "自動以外は説明なし（今まで通り）");
        }
        let mut t = AiCaps::default();
        t.put("ccli", &[word("usg", "claude")]);
        assert_eq!(PermissionMode::Auto.caution(&AiKind::Claude, Some(&t)).as_deref(), Some(claude_auto), "行はあるが説明が無い 3 社は今の直書き");
        // 表の説明が先（自動も、ask・plan も）
        t.put("ccli", &[text("pd_auto_t", "表の自動"), text("pd_ask_t", "表の毎回"), text("pd_plan_t", "表の計画")]);
        assert_eq!(PermissionMode::Auto.caution(&AiKind::Claude, Some(&t)).as_deref(), Some("表の自動"));
        assert_eq!(PermissionMode::AskEach.caution(&AiKind::Claude, Some(&t)).as_deref(), Some("表の毎回"));
        assert_eq!(PermissionMode::Plan.caution(&AiKind::Claude, Some(&t)).as_deref(), Some("表の計画"));
        assert_eq!(PermissionMode::AcceptEdits.caution(&AiKind::Claude, Some(&t)), None, "表に無い型");
        // 他社の AI: 表の説明があれば出す・行があるのに説明が無ければ説明なし・行が無ければ今の一言
        // （覚えた AI の置き場は全体で 1 つ＝ほかの試験と混ざらない専用の種類・名前を使う）
        let other = AiKind::Other("段③の試験の AI".into());
        crate::model::learn_ais(&[OtherAi { kind: "pdtestcli".into(), name: "段③の試験の AI".into(), src: "pdtestcli".into(), light: [0, 0, 0], dark: [0, 0, 0] }]);
        t.put("pdtestcli", &[word("usg", "acp")]);
        assert_eq!(PermissionMode::Auto.caution(&other, Some(&t)), None);
        t.put("pdtestcli", &[text("pd_auto_t", "表の他社の自動")]);
        assert_eq!(PermissionMode::Auto.caution(&other, Some(&t)).as_deref(), Some("表の他社の自動"));
        assert_eq!(PermissionMode::Auto.caution(&other, Some(&AiCaps::default())).as_deref(), Some("聞く回数を減らして進めます"));
    }

    #[test]
    fn english_labels_for_states_usage_and_actions() {
        pc_core::i18n::with_lang(pc_core::i18n::Lang::En, || {
            assert_eq!(SessionState::Waiting.label(), "Waiting for input");
            assert_eq!(short_usage_label("Weekly · all models"), "Weekly");
            assert_eq!(short_usage_label("Weekly · Fable"), "Fable");
            assert_eq!(short_usage_label("5時間"), "5-hour", "受け口の日本語の名前も訳す");
            assert_eq!(short_usage_label("週"), "Weekly");
            assert_eq!(short_usage_label("Codex・週"), "Weekly");
            assert_eq!(short_usage_label("Codex・3 時間"), "3-hour");
            assert_eq!(short_usage_label("Antigravity Gemini 5時間(12/20 10:22 時点)"), "Gemini 5-hour");
            assert_eq!(short_usage_label("Claude/GPT 週"), "Claude/GPT Weekly");
            assert_eq!(short_usage_label("Opus（週）"), "Opus");
            assert_eq!(short_usage_label("外部 5時間"), "External 5-hour");
            assert_eq!(short_usage_label("7日間 1.2万/約50万"), "7-day 12k/~500k");
            assert_eq!(short_usage_label("5時間 150万/約20億"), "5-hour 1.5M/~2B");
            assert_eq!(asof_label("12/20 10:22 時点"), "as of 12/20 10:22");
            for l in ["週", "Codex・週", "Gemini 5時間", "Claude/GPT 週", "Sonnet（週）", "外部 週", "7日間 3千/約1億", "月"] {
                let got = short_usage_label(l);
                assert!(!got.chars().any(|c| ('\u{3040}'..='\u{30ff}').contains(&c) || ('\u{4e00}'..='\u{9fff}').contains(&c)) || l == "月", "{l} → {got}");
            }
            assert_eq!(short_usage_label("5-hour limit"), "5-hour");
            assert_eq!(short_usage_label("Codex 7-day"), "7-day");
            assert_eq!(short_usage_label("Daily"), "Daily");
            assert_eq!(short_usage_label("Monthly · all models"), "Monthly");
            assert_eq!(Action::Stop { session: "s".into() }.describe(), "Sent: Stop");
            assert_eq!(elapsed_label(300_000, 0), "5 minutes ago");
            assert_eq!(no_send(), "You can't send to this chat (the PC doesn't allow sending)");
        });
        assert_eq!(short_usage_label("Weekly · all models"), "週");
        assert_eq!(short_usage_label("Opus（週）"), "Opus");
        assert_eq!(short_usage_label("Fable(週)"), "Fable");
        assert_eq!(short_usage_label("Fable (Weekly)"), "Fable");
        assert_eq!(short_usage_label("7日間 1.2万/約50万"), "7日間 1.2万/約50万");
        assert_eq!(asof_label("12/20 10:22 時点"), "12/20 10:22 時点");
    }

    #[test]
    fn compact_and_classified_usage_labels_work_in_ja_and_en() {
        assert_eq!(UsageOwner::of_label("External 5-hour"), Some(UsageOwner::Antigravity));
        assert_eq!(classify_usage_win("5-hour limit"), UsageSlot::FiveHour);
        assert_eq!(classify_usage_win("5時間"), UsageSlot::FiveHour);
        assert_eq!(classify_usage_win("5 時間"), UsageSlot::FiveHour);
        assert_eq!(classify_usage_win("5h"), UsageSlot::FiveHour);
        assert_eq!(classify_usage_win("session"), UsageSlot::FiveHour);
        assert_eq!(classify_usage_win("Weekly · all models"), UsageSlot::Weekly);
        assert_eq!(classify_usage_win("Weekly"), UsageSlot::Weekly);
        assert_eq!(classify_usage_win("週"), UsageSlot::Weekly);
        assert_eq!(classify_usage_win("7-day"), UsageSlot::Weekly);
        assert_eq!(classify_usage_win("7d"), UsageSlot::Weekly);
        for other in ["Weekly · Fable", "Fable（週）", "Fable(週)", "Fable (Weekly)", "5-hour limit · Opus", "Daily", "Monthly"] {
            assert_eq!(classify_usage_win(other), UsageSlot::Other, "{other}");
        }
        assert_eq!(compact_usage_label("5-hour limit"), "5h");
        assert_eq!(compact_usage_label("Weekly · all models"), "週");
        assert_eq!(compact_usage_label("Weekly · Fable"), "Fable");
        pc_core::i18n::with_lang(pc_core::i18n::Lang::En, || {
            assert_eq!(compact_usage_label("5-hour limit"), "5h");
            assert_eq!(compact_usage_label("Weekly · all models"), "Wk");
            assert_eq!(compact_usage_label("Weekly · Fable"), "Fable");
            assert_eq!(compact_usage_label("Codex 7-day"), "7d");
            assert_eq!(compact_usage_label("Daily"), "1d");
            assert_eq!(compact_usage_label("Monthly · all models"), "Mo");
            assert_eq!(compact_usage_label("外部 5時間"), "Ext 5h");
            assert_eq!(compact_usage_label("External 5-hour"), "Ext 5h");
        });
    }

    #[test]
    fn elapsed_labels() {
        assert_eq!(elapsed_label(100_000, 100_000), "たった今");
        assert_eq!(elapsed_label(100_000, 200_000), "たった今");
        assert_eq!(elapsed_label(300_000, 0), "5分前");
        assert_eq!(elapsed_label(2 * 3_600_000, 0), "2時間前");
        assert_eq!(elapsed_label(3 * 86_400_000, 0), "3日前");
    }

    #[test]
    fn the_separator_line_is_read_only_in_its_exact_shape() {
        for sq in SEPARATOR_SQUARES {
            assert_eq!(separator_of(&format!("| {sq} **要約です** {sq} |")), Some((sq, "要約です")), "{sq}");
        }
        // 前後の空白・全角の字・要約の中の空白は許す
        assert_eq!(separator_of("  | 🟩 **フックを入れた・試験164件通過** 🟩 |  "), Some(('🟩', "フックを入れた・試験164件通過")));
        assert_eq!(separator_of("|🟦 **a b** 🟦|"), Some(('🟦', "a b")));
        // 形に合わない物は None（表のまま）
        for bad in [
            "| 🟩 **要約** 🟦 |",   // 左右の四角が違う
            "| 🟩 要約 🟩 |",        // ** で挟んでいない
            "| 🟩 **** 🟩 |",        // 要約が空
            "| 🟩 **a** **b** 🟩 |", // ** が2組
            "| 🔽 **要約** 🔽 |",    // 四角でない
            "🟩 **要約** 🟩",        // 表の枠が無い
            "| **要約** |",
            "| 🟩 **要約** 🟩 | 列 |",
            "| 名前 | 値 |",
            "",
        ] {
            assert_eq!(separator_of(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_list_preview_loses_markdown_marks_but_keeps_the_words() {
        assert_eq!(plain_preview("**太字**と`コード`と[リンク](https://example.com/a)の文"), "太字とコードとリンクの文");
        assert_eq!(plain_preview("## 見出し\n- 点"), "見出し - 点");
        // 区切り線は「四角 要約」へ
        assert_eq!(plain_preview("| 🟩 **済んだ** 🟩 |\n|:---:|\n\n本文です"), "🟩 済んだ  本文です");
        // 2行目が無い・形が違う物は表のまま（印だけ外れる）
        assert_eq!(plain_preview("| 🟩 **済んだ** 🟩 |"), "| 🟩 済んだ 🟩 |");
        // 閉じていない [ はそのまま
        assert_eq!(plain_preview("配列 a[0] と [x"), "配列 a[0] と [x");
    }

    #[test]
    fn context_percent() {
        let c = ContextUsage { used: 50, window: Some(200), basis: Default::default() };
        assert_eq!(c.percent(), Some(25.0));
        assert_eq!(ContextUsage { used: 1, window: None, basis: Default::default() }.percent(), None);
        assert_eq!(ContextUsage { used: 500, window: Some(200), basis: Default::default() }.percent(), Some(100.0));
        let est = |used: u64, window: u64| ContextUsage { used, window: Some(window), basis: pc_core::proto::CtxBasis::Estimated };
        assert_eq!((est(50, 200).percent(), est(50, 200).is_estimate()), (Some(25.0), true), "窓が推定でもバーは出す");
        assert!(!est(200_001, 1_000_000).is_estimate() && est(200_000, 1_000_000).is_estimate() && est(300_000, 500_000).is_estimate());
    }

    #[test]
    fn summary_flags_map_to_states() {
        assert_eq!(SessionState::from_summary(true, true), Some(SessionState::Waiting));
        assert_eq!(SessionState::from_summary(true, false), Some(SessionState::Attention));
        assert_eq!(SessionState::from_summary(false, false), None);
        assert!(SessionState::Waiting.needs_action() && SessionState::Attention.review_ready());
    }

    #[test]
    fn action_describe_is_short_and_starts_with_sent() {
        let long = "あ".repeat(50);
        let d = Action::Send { session: "s".into(), text: format!("{long}
二行目") }.describe();
        assert!(d.starts_with("送った: ") && d.ends_with("…") && d.chars().count() < 45, "{d}");
        assert_eq!(Action::Stop { session: "s".into() }.describe(), "送った: 止める");
        let deny = Action::Perm { session: "s".into(), card_id: "c".into(), answer: PermAnswer::Deny(String::new()), mark: 0 };
        assert_eq!(deny.describe(), "送った: 拒否");
    }

    #[test]
    fn caps_default_is_full_power_and_effort_default() {
        assert_eq!(Caps::default(), Caps { can_send: true, can_answer: true, can_handoff: true, can_files: false, can_meta: false, can_cli_all: false, cli_read_only: false, send_closed_by_can: false }, "添付だけは受け口が言った時だけ true");
        let m = |e: &[&str]| ModelChoice { ai: AiKind::Claude, name: "x".into(), efforts: e.iter().map(|s| s.to_string()).collect() };
        assert_eq!(m(&["low", "medium", "high"]).default_effort().as_deref(), Some("medium"));
        assert_eq!(m(&["high", "max"]).default_effort().as_deref(), Some("high"));
        assert_eq!(m(&[]).default_effort(), None);
    }

    #[test]
    fn a_project_is_named_by_the_last_part_of_the_working_folder_and_home_is_home() {
        assert_eq!(project_name("C:/Users/user/my-project"), "my-project");
        assert_eq!(project_name("C:\\Users\\user\\my-project\\"), "my-project", "区切りは / も \\ も・末尾の区切りは無い物");
        assert_eq!(project_name("D:/加工/段取り表"), "段取り表");
        assert_eq!(project_name("/home/pi/app"), "app");
        assert_eq!(project_name("~/work/tact"), "tact");
        // 空・~・ホームそのものは Home
        for home in ["", "  ", "~", "~/", "C:/Users/user", "C:\\Users\\user\\", "/home/pi", "/Users/alice"] {
            assert_eq!(project_name(home), "Home", "{home:?}");
        }
        // 名前が Users の下の 2 つ目以降なら普通の道
        assert_eq!(project_name("C:/Users/user/Documents"), "Documents");
    }

    #[test]
    fn reply_states_sort_first() {
        assert!(SessionState::Waiting.rank() < SessionState::Working.rank());
        assert!(SessionState::Attention.needs_reply());
        assert!(!SessionState::Done.needs_reply());
    }
}
