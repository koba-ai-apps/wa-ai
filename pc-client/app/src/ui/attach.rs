//! 添付（入力欄の上の「添付」のカードの行）: 貼り付け（Ctrl+V の画像・エクスプローラーでコピーしたファイル）・ウィンドウへのドラッグ＆ドロップ・「添付」ボタン（ファイル選び）。
//! 付けた物は会話ごとにカード（名前・大きさ・画像は小さな画像・×で外す）で並び、送るボタンで文と一緒に `Action::SendFiles` として積まれる。
//! 送っている間は core（`bridge/attach.rs`）が `UiState::attach_progress`（％）と `attach_finished`（済み・失敗）を返す。
//! 失敗した時はカードも書きかけの文も残す（そのままもう一度送れる）。済んだらカードを消す。
//!
//! サーバーが `files` を言わない時（`Caps::can_files` が false）はボタンも貼り付けもドロップも受けない。
//! ウィンドウの外の物（クリップボード・V キーの状態・ファイル選びのウィンドウ）は `Hooks` に分けてある＝試験は偽を差し込む（本物のクリップボードに触れない）。
//! egui（eframe 0.38）は Ctrl+V で、文字があれば `Event::Paste`・文字が無く画像があれば `Event::PasteImage` を渡す。
//! **ファイルだけがクリップボードにある時は何の事象も来ない**ので、Ctrl が押されていて V が押された瞬間を `Hooks::v_down` で見て、クリップボードを自分で読む。

use super::UiState;
use super::skin::{Edge, Icon, Skin};
use crate::model::*;
use pc_core::i18n::{t as tr, tf, tn};
use eframe::egui::{self, ColorImage, RichText, TextureHandle};
use std::collections::HashMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

/// 小さな画像の長い辺（ピクセル）。画面には 28 点の四角で出す。
const THUMB_PX: u32 = 64;
const THUMB_SHOW: f32 = 28.0;
/// V が押されてから、クリップボードのファイルを読むまでの待ち。
const CLIP_WAIT: Duration = Duration::from_millis(60);
const IMAGE_EXTS: [&str; 6] = ["png", "jpg", "jpeg", "gif", "bmp", "webp"];

/// ウィンドウの外の物の入口（試験は偽を差し込む）。
#[derive(Clone, Copy)]
pub struct Hooks {
    /// V キーが今押されているか（Ctrl+V の「ファイルだけのクリップボード」を見つける用）。
    pub v_down: fn() -> bool,
    /// クリップボードにあるファイル（エクスプローラーでコピーした物）。無ければ空。
    pub clipboard_files: fn() -> Vec<PathBuf>,
    /// ファイル選びのウィンドウ（閉じるまで返らない＝別のスレッドで呼ぶ）。選ばなければ空。
    pub pick_files: fn() -> Vec<PathBuf>,
}

impl Default for Hooks {
    fn default() -> Self {
        Hooks { v_down: real_v_down, clipboard_files: real_clipboard_files, pick_files: real_pick_files }
    }
}

fn real_v_down() -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    // SAFETY: 引数は仮想キー番号（V＝0x56）だけの読み出し。
    unsafe { (GetAsyncKeyState(0x56) as u16) & 0x8000 != 0 }
}

fn real_clipboard_files() -> Vec<PathBuf> {
    arboard::Clipboard::new().ok().and_then(|mut c| c.get().file_list().ok()).unwrap_or_default()
}

fn real_pick_files() -> Vec<PathBuf> {
    rfd::FileDialog::new().set_title(tr("att.pick_title")).pick_files().unwrap_or_default()
}

/// 添付のカード 1 枚。
struct Chip {
    id: u64,
    name: String,
    size: u64,
    /// None＝まだ用意中（貼った画像を PNG にしている間）。
    data: Option<AttachData>,
    thumb: Option<TextureHandle>,
    /// 付けた元の道（同じ物を二度付けない）。
    src: Option<PathBuf>,
}

/// 送っている最中の控え（画面の進み・失敗した時に文を戻す）。
struct Sending {
    session: String,
    text: String,
    total: usize,
    done: usize,
    pct: u32,
}

/// 背景の仕事の結果。
enum Done {
    Picked(String, Vec<PathBuf>),
    /// カードの中身が用意できた（貼った画像の PNG／JPEG・縮めた画像の JPEG）。名前は縮めると .jpg に変わる。
    Prepared { session: String, chip: u64, name: String, bytes: Result<Vec<u8>, String>, thumb: Option<ColorImage> },
    Thumb { chip: u64, thumb: ColorImage },
}

pub(crate) struct AttachState {
    chips: HashMap<String, Vec<Chip>>,
    sending: Option<Sending>,
    tx: Sender<Done>,
    rx: Receiver<Done>,
    next_id: u64,
    img_n: u32,
    picking: bool,
    v_was_down: bool,
    /// Ctrl+V の V が押された時（この後 `CLIP_WAIT` の間に文字・画像の貼り付けが来なければ、クリップボードのファイルを読む）。
    clip_pending: Option<Instant>,
    ctx: Option<egui::Context>,
    hooks: Hooks,
}

impl AttachState {
    pub(crate) fn new() -> Self {
        let (tx, rx) = channel();
        AttachState { chips: HashMap::new(), sending: None, tx, rx, next_id: 1, img_n: 0, picking: false, v_was_down: false, clip_pending: None, ctx: None, hooks: Hooks::default() }
    }
}

// ---------------------------------------------------------------- 外へ見せる口（core・試験）

impl UiState {
    /// ウィンドウの外の物（クリップボード・キー・ファイル選び）の入口を替える（試験用）。
    pub fn set_attach_hooks(&mut self, hooks: Hooks) {
        self.attach.hooks = hooks;
    }

    /// 道のファイルを付ける（貼り付け・ドロップ・ファイル選びと同じ道）。断った訳は下のバーに出す。
    pub fn attach_add_paths(&mut self, session: &str, paths: &[PathBuf]) {
        add_paths(self, session, paths);
    }

    /// その会話に付いているカードの名前（付けた順）。
    pub fn attach_names(&self, session: &str) -> Vec<String> {
        self.attach.chips.get(session).map(|v| v.iter().map(|c| c.name.clone()).collect()).unwrap_or_default()
    }

    /// 送っていないカードがある（`mine` の会話か新しい会話の欄）・送っている最中。
    pub fn attach_waiting(&self, mine: impl Fn(&str) -> bool) -> bool {
        self.attach.sending.is_some() || self.attach.chips.iter().any(|(sid, c)| !c.is_empty() && (sid == NEW_ATTACH_KEY || mine(sid)))
    }

    /// 送っている最中か。
    pub fn attach_sending(&self) -> bool {
        self.attach.sending.is_some()
    }

    /// 送っている最中の進み（今 `done` 個済み・全部で `total` 個・全体の `pct` ％）。core が呼ぶ。
    pub fn attach_progress(&mut self, session: &str, done: usize, total: usize, pct: u32) {
        if let Some(s) = self.attach.sending.as_mut().filter(|s| s.session == session) {
            s.done = done;
            s.total = total;
            s.pct = pct;
        }
    }

    /// 送りが終わった。済み（ok）ならカードを消す・失敗ならカードを残し、送ろうとした文を欄へ戻す（書きかけがあれば、その前に足す）。core が呼ぶ。
    pub fn attach_finished(&mut self, session: &str, ok: bool) {
        let sent = self.attach.sending.take();
        if ok {
            self.attach.chips.remove(session);
            if self.attach.chips.is_empty() {
                self.attach.img_n = 0;
            }
        } else if let Some(s) = sent.filter(|s| !s.text.trim().is_empty()) {
            // 新しい会話の文は、新しい会話の画面へ
            if session == NEW_ATTACH_KEY {
                self.keep_new_text(None, s.text);
                return;
            }
            self.restore_draft(session, s.text);
        }
    }
}

// ---------------------------------------------------------------- 入力欄から呼ぶ

/// 毎フレーム（入力欄を描く前）: 背景の仕事の結果を取り込み、貼り付け・ドロップを受ける。`enabled`＝この会話の PC のサーバーが `files` を言う。
/// `active`＝この会話がフォーカスの枠の会話か。フォーカスの無い枠では取り込むだけ（貼り付け・ドロップはフォーカスの枠の会話へだけ入る＝枠が複数でも二重に付かない）。
pub(super) fn begin(ui: &egui::Ui, st: &mut UiState, sid: &str, enabled: bool, active: bool) {
    st.attach.ctx = Some(ui.ctx().clone());
    drain(ui.ctx(), st);
    if !active {
        return;
    }

    // 貼り付け（画像・Ctrl+V のファイル）は、会話の入力欄にフォーカスがある時だけ受ける（他の欄への貼り付けを横取りしない）
    let input_focused = st.input_edit_id.is_some_and(|id| ui.memory(|m| m.has_focus(id)));
    let mut images: Vec<Arc<ColorImage>> = Vec::new();
    let mut text_paste = false;
    let (mut dropped, mut ctrl, mut focused) = (Vec::new(), false, true);
    ui.input(|i| {
        for ev in &i.events {
            match ev {
                egui::Event::PasteImage(img) if input_focused => images.push(img.clone()),
                egui::Event::Paste(_) => text_paste = true,
                _ => {}
            }
        }
        dropped = i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect::<Vec<_>>();
        ctrl = i.modifiers.ctrl;
        focused = i.focused;
    });
    // Ctrl+V の「ファイルだけのクリップボード」: V が押された瞬間（前の回は離れていた）に Ctrl が押されていれば、クリップボードを読む
    let down = (st.attach.hooks.v_down)();
    let edge = down && !st.attach.v_was_down;
    st.attach.v_was_down = down;
    // V の状態は OS の物理の状態で、egui の事象（Paste・PasteImage）より少し早く見える。文字や画像の貼り付けと取り違えないよう、
    // 少し待ってから（その間に Paste・PasteImage が来たら取り消して）クリップボードのファイルを読む
    if edge && ctrl && focused && input_focused {
        st.attach.clip_pending = Some(Instant::now());
    }
    if text_paste || !images.is_empty() {
        st.attach.clip_pending = None;
    }
    let want_clip = st.attach.clip_pending.is_some_and(|t| t.elapsed() >= CLIP_WAIT);
    if st.attach.clip_pending.is_some() && !want_clip {
        ui.ctx().request_repaint_after(CLIP_WAIT);
    }
    if want_clip {
        st.attach.clip_pending = None;
    }
    if images.is_empty() && dropped.is_empty() && !want_clip {
        return;
    }
    if !enabled {
        if !images.is_empty() || !dropped.is_empty() {
            st.refuse(tr("att.pc_no_files").to_owned());
        }
        return;
    }
    if st.attach.sending.is_some() {
        if !images.is_empty() || !dropped.is_empty() {
            st.refuse(tr("att.no_while_sending").to_owned());
        }
        return;
    }
    for img in images {
        add_image(st, sid, img);
    }
    if !dropped.is_empty() {
        add_paths(st, sid, &dropped);
    }
    if want_clip {
        let files = (st.attach.hooks.clipboard_files)();
        if !files.is_empty() {
            add_paths(st, sid, &files);
        }
    }
}

/// 入力欄の箱の上の、付けたファイルのカード（と、ドロップの案内・送っている間の進み）。`enabled` が false・カードも案内も進みも無い時は何も描かない（高さを取らない）。
pub(super) fn chips(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, sid: &str, enabled: bool) {
    if !enabled {
        return;
    }
    let sending = st.attach.sending.is_some();
    let hovering = ui.input(|i| !i.raw.hovered_files.is_empty());
    let mut remove: Option<u64> = None;
    let has_chips = st.attach.chips.get(sid).is_some_and(|v| !v.is_empty());
    if has_chips || hovering {
        ui.horizontal_wrapped(|ui| {
            if hovering {
                ui.label(RichText::new(tr("att.drop_here")).color(skin.accent_text));
            }
            for c in st.attach.chips.get(sid).map(|v| v.as_slice()).unwrap_or(&[]) {
                skin.show_framed(ui, skin.chip_frame(), Edge::Raised, |ui| {
                    ui.horizontal(|ui| {
                        if let Some(t) = &c.thumb {
                            ui.image((t.id(), egui::vec2(THUMB_SHOW, THUMB_SHOW)));
                        }
                        ui.label(RichText::new(short_name(&c.name)).color(skin.text_main));
                        let size = if c.data.is_none() { tr("conv.more_loading").to_owned() } else { size_label(c.size) };
                        ui.label(RichText::new(size).small().color(skin.text_muted));
                        if !sending && skin.icon_btn(ui, true, "×").on_hover_text(tr("att.remove")).clicked() {
                            remove = Some(c.id);
                        }
                    });
                });
            }
        });
        ui.add_space(skin.sp(4.0));
    }
    if let Some(s) = st.attach.sending.as_ref().filter(|s| s.session == sid) {
        let text = tf("att.sending", &[("cur", &(s.done + 1).min(s.total).to_string()), ("total", &s.total.to_string()), ("pct", &s.pct.to_string())]);
        ui.add(egui::ProgressBar::new(s.pct as f32 / 100.0).text(text).desired_width(280.0));
        ui.add_space(skin.sp(4.0));
    }
    if let Some(id) = remove {
        if let Some(v) = st.attach.chips.get_mut(sid) {
            v.retain(|c| c.id != id);
            if v.is_empty() {
                st.attach.chips.remove(sid);
            }
        }
    }
}

/// 入力欄の下の1行の「添付」アイコンのボタン（クリップ）。`shown`＝この会話の PC のサーバーが `files` を言う（false なら何も描かない）。
/// `usable`＝今この会話へ送れる（false なら灰色の押せない形で出し、乗せた時の説明で訳を言う）。押すとファイルを選ぶウィンドウを開く。
pub(super) fn pick_button(ui: &mut egui::Ui, skin: &Skin, st: &mut UiState, sid: &str, shown: bool, usable: bool) {
    let side = skin.aux_btn();
    if !shown {
        return;
    }
    if !usable {
        skin.icon_tile_sized(ui, false, None, Icon::Clip, tr("att.tile"), side).on_hover_text(tr("att.tile_off"));
        return;
    }
    let can_pick = st.attach.sending.is_none() && !st.attach.picking;
    if skin.icon_tile_sized(ui, can_pick, None, Icon::Clip, tr("att.tile"), side).on_hover_text(tr("att.tile_on")).clicked() {
        spawn_pick(st, sid);
    }
}

/// カードの様子: (送れるカードの数, 送れない訳があるか＝用意中のカードか送っている最中)。
pub(super) fn state(st: &UiState, sid: &str) -> (usize, bool) {
    let chips = st.attach.chips.get(sid).map(|v| v.as_slice()).unwrap_or(&[]);
    let ready = chips.iter().filter(|c| c.data.is_some()).count();
    let preparing = chips.iter().any(|c| c.data.is_none());
    (ready, preparing || st.attach.sending.is_some())
}

/// 送るボタン: カードを `Action::SendFiles` にして積み、「送っている最中」にする。
pub(super) fn send(st: &mut UiState, sid: &str, text: String, later: bool) {
    let files: Vec<AttachFile> = st
        .attach
        .chips
        .get(sid)
        .map(|v| v.iter().filter_map(|c| c.data.clone().map(|data| AttachFile { name: c.name.clone(), size: c.size, data })).collect())
        .unwrap_or_default();
    if files.is_empty() {
        return;
    }
    st.attach.sending = Some(Sending { session: sid.to_owned(), text: text.clone(), total: files.len(), done: 0, pct: 0 });
    st.push(Action::SendFiles { session: sid.to_owned(), text, files, later });
}

/// 新しい会話の「始める」（サーバー）: カードをファイルの並びにして取り出し、「送っている最中」にする（頼みは呼ぶ側が `Action::NewSession` で積む）。
/// 失敗した時は `attach_finished` がカードを残し、文を `drafts[sid]` へ戻す。
pub(super) fn take_for_new(st: &mut UiState, sid: &str, text: &str) -> Vec<AttachFile> {
    let files: Vec<AttachFile> = st
        .attach
        .chips
        .get(sid)
        .map(|v| v.iter().filter_map(|c| c.data.clone().map(|data| AttachFile { name: c.name.clone(), size: c.size, data })).collect())
        .unwrap_or_default();
    if !files.is_empty() {
        st.attach.sending = Some(Sending { session: sid.to_owned(), text: text.to_owned(), total: files.len(), done: 0, pct: 0 });
    }
    files
}

// ---------------------------------------------------------------- 付ける

fn short_name(name: &str) -> String {
    let n = name.chars().count();
    if n <= 26 {
        return name.to_owned();
    }
    let ext = Path::new(name).extension().map(|e| format!(".{}", e.to_string_lossy())).filter(|e| e.chars().count() <= 8).unwrap_or_default();
    let head: String = name.chars().take(22 - ext.chars().count().min(8)).collect();
    format!("{head}…{ext}")
}

/// 「820 KB」「1.2 MB」（スマホの `Files.size`）。
pub fn size_label(n: u64) -> String {
    if n < 1024 {
        return format!("{n} B");
    }
    if n < 1024 * 1024 {
        return format!("{} KB", n.div_ceil(1024));
    }
    let t = (n * 10 + 1024 * 1024 / 2) / (1024 * 1024);
    format!("{}.{} MB", t / 10, t % 10)
}

fn too_big(name: &str, size: u64) -> String {
    tf("att.file_big_size", &[("name", name), ("max", &(ATTACH_MAX_BYTES / (1024 * 1024)).to_string()), ("now", &size_label(size))])
}

fn is_image_name(name: &str) -> bool {
    Path::new(name).extension().is_some_and(|e| IMAGE_EXTS.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

fn add_paths(st: &mut UiState, sid: &str, paths: &[PathBuf]) {
    let mut first_problem: Option<String> = None;
    for p in paths {
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "file".to_owned());
        let have = st.attach.chips.get(sid).map(|v| v.len()).unwrap_or(0);
        if have >= ATTACH_MAX_FILES {
            first_problem.get_or_insert(tn("att.max_files", ATTACH_MAX_FILES as i64, &[]));
            break;
        }
        if st.attach.chips.get(sid).is_some_and(|v| v.iter().any(|c| c.src.as_deref() == Some(p.as_path()))) {
            continue;
        }
        let problem = match std::fs::metadata(p) {
            Ok(m) if m.is_dir() => Some(tf("att.is_folder", &[("name", &name)])),
            Ok(m) if m.len() == 0 => Some(tf("att.file_empty", &[("name", &name)])),
            Ok(m) if m.len() > ATTACH_MAX_BYTES => Some(too_big(&name, m.len())),
            Ok(m) => {
                let id = st.attach.next_id;
                st.attach.next_id += 1;
                let shrink = is_image_name(&name) && needs_shrink(p);
                // 長辺が上限を越える画像は、別のスレッドで縮めて JPEG にするまで「用意中」（送れない）
                let data = if shrink { None } else { Some(AttachData::Path(p.clone())) };
                st.attach.chips.entry(sid.to_owned()).or_default().push(Chip { id, name: name.clone(), size: m.len(), data, thumb: None, src: Some(p.clone()) });
                if shrink {
                    spawn_shrink(st, sid, id, name, p.clone());
                } else if is_image_name(&name) {
                    spawn_thumb(st, id, p.clone());
                }
                None
            }
            Err(_) => Some(tf("att.cant_read", &[("name", &name)])),
        };
        if let Some(pr) = problem {
            first_problem.get_or_insert(pr);
        }
    }
    if let Some(msg) = first_problem {
        st.refuse(msg);
    }
}

fn add_image(st: &mut UiState, sid: &str, img: Arc<ColorImage>) {
    let have = st.attach.chips.get(sid).map(|v| v.len()).unwrap_or(0);
    if have >= ATTACH_MAX_FILES {
        st.refuse(tn("att.max_files", ATTACH_MAX_FILES as i64, &[]));
        return;
    }
    let id = st.attach.next_id;
    st.attach.next_id += 1;
    st.attach.img_n += 1;
    let name = if st.attach.img_n == 1 { "image.png".to_owned() } else { format!("image-{}.png", st.attach.img_n) };
    st.attach.chips.entry(sid.to_owned()).or_default().push(Chip { id, name: name.clone(), size: 0, data: None, thumb: None, src: None });
    let (tx, ctx, session) = (st.attach.tx.clone(), st.attach.ctx.clone(), sid.to_owned());
    // 画像を PNG（長辺が上限を越える時は縮めた JPEG）にするのは別のスレッド（画面を止めない）
    std::thread::Builder::new()
        .name("attach-png".into())
        .spawn(move || {
            let big = img.width().max(img.height()) as u32 > SHRINK_EDGE;
            let (name, bytes) = match dynamic_of(&img).filter(|_| big) {
                Some(d) => (jpg_name(&name), jpeg_of(d)),
                None => (name, png_of(&img)),
            };
            let bytes = bytes.and_then(|b| if b.len() as u64 > ATTACH_MAX_BYTES { Err(tf("att.pasted_big", &[("max", &(ATTACH_MAX_BYTES / (1024 * 1024)).to_string()), ("now", &size_label(b.len() as u64))])) } else { Ok(b) });
            let thumb = thumb_of_color_image(&img);
            let _ = tx.send(Done::Prepared { session, chip: id, name, bytes, thumb });
            if let Some(c) = ctx {
                c.request_repaint();
            }
        })
        .expect("絵の糸を起こせない");
}

/// 長辺が上限を越える画像のファイルを、別のスレッドで読んで縮めた JPEG にする（縮められなければ元のまま）。済んだらカードを送れる状態にする。
fn spawn_shrink(st: &UiState, sid: &str, chip: u64, name: String, path: PathBuf) {
    let (tx, ctx, session) = (st.attach.tx.clone(), st.attach.ctx.clone(), sid.to_owned());
    let _ = std::thread::Builder::new().name("attach-shrink".into()).spawn(move || {
        let (name, bytes) = match std::fs::read(&path) {
            Ok(orig) => match shrunk_jpeg(&orig) {
                Some(j) => (jpg_name(&name), Ok(j)),
                None => (name.clone(), Ok(orig)),
            },
            Err(_) => (name.clone(), Err(tf("att.cant_read", &[("name", &name)]))),
        };
        let bytes = bytes.and_then(|b| if b.len() as u64 > ATTACH_MAX_BYTES { Err(too_big(&name, b.len() as u64)) } else { Ok(b) });
        let thumb = bytes.as_ref().ok().and_then(|b| thumb_of_bytes(b));
        let _ = tx.send(Done::Prepared { session, chip, name, bytes, thumb });
        if let Some(c) = ctx {
            c.request_repaint();
        }
    });
}

fn spawn_thumb(st: &UiState, chip: u64, path: PathBuf) {
    let (tx, ctx) = (st.attach.tx.clone(), st.attach.ctx.clone());
    let _ = std::thread::Builder::new().name("attach-thumb".into()).spawn(move || {
        if let Some(thumb) = std::fs::read(&path).ok().and_then(|b| thumb_of_bytes(&b)) {
            let _ = tx.send(Done::Thumb { chip, thumb });
            if let Some(c) = ctx {
                c.request_repaint();
            }
        }
    });
}

fn spawn_pick(st: &mut UiState, sid: &str) {
    st.attach.picking = true;
    let (tx, ctx, pick, session) = (st.attach.tx.clone(), st.attach.ctx.clone(), st.attach.hooks.pick_files, sid.to_owned());
    let _ = std::thread::Builder::new().name("attach-pick".into()).spawn(move || {
        let paths = pick();
        let _ = tx.send(Done::Picked(session, paths));
        if let Some(c) = ctx {
            c.request_repaint();
        }
    });
}

/// 背景の仕事の結果を取り込む。
fn drain(ctx: &egui::Context, st: &mut UiState) {
    while let Ok(d) = st.attach.rx.try_recv() {
        match d {
            Done::Picked(session, paths) => {
                st.attach.picking = false;
                if st.attach.sending.is_some() {
                    st.refuse(tr("att.no_while_sending").to_owned());
                } else if !paths.is_empty() {
                    add_paths(st, &session, &paths);
                }
            }
            Done::Prepared { session, chip, name, bytes, thumb } => {
                let Some(list) = st.attach.chips.get_mut(&session) else { continue };
                match bytes {
                    Ok(bytes) => {
                        if let Some(c) = list.iter_mut().find(|c| c.id == chip) {
                            c.name = name;
                            c.size = bytes.len() as u64;
                            c.data = Some(AttachData::Bytes(Arc::new(bytes)));
                            c.thumb = thumb.map(|t| ctx.load_texture(format!("attach-{chip}"), t, egui::TextureOptions::LINEAR));
                        }
                    }
                    Err(msg) => {
                        list.retain(|c| c.id != chip);
                        if list.is_empty() {
                            st.attach.chips.remove(&session);
                        }
                        st.refuse(msg);
                    }
                }
            }
            Done::Thumb { chip, thumb } => {
                for c in st.attach.chips.values_mut().flatten().filter(|c| c.id == chip) {
                    c.thumb = Some(ctx.load_texture(format!("attach-{chip}"), thumb.clone(), egui::TextureOptions::LINEAR));
                }
            }
        }
    }
    let _ = st.attach.wake_if_busy();
}

impl AttachState {
    /// 書きかけの保存に渡す物: 会話ごとの、付けたカードの元の道（貼った画像のように元の道が無いカードは入らない）と、送っている最中の（会話の id・文）。
    pub(super) fn draft_sources(&self) -> (Vec<(String, Vec<String>)>, Option<(String, String)>) {
        let chips = self
            .chips
            .iter()
            .map(|(sid, v)| (sid.clone(), v.iter().filter_map(|c| c.src.as_ref().map(|p| p.to_string_lossy().into_owned())).collect::<Vec<_>>()))
            .filter(|(_, files)| !files.is_empty())
            .collect();
        (chips, self.sending.as_ref().map(|s| (s.session.clone(), s.text.clone())))
    }

    /// 元の道が無いカード（貼った画像）があるか＝drafts.json に書けないので、閉じると消える。
    pub(super) fn has_unsaved_chips(&self) -> bool {
        self.chips.values().flatten().any(|c| c.src.is_none())
    }

    /// 用意中のカードがある間は描き直しを頼み続ける（結果の取り込みを待たせない）。
    fn wake_if_busy(&self) -> bool {
        let busy = self.chips.values().flatten().any(|c| c.data.is_none()) || self.picking;
        if busy && let Some(c) = &self.ctx {
            c.request_repaint_after(Duration::from_millis(50));
        }
        busy
    }
}

// ---------------------------------------------------------------- 画像の処理（画面を止めないスレッドから呼ぶ）

/// 貼った画像（クリップボードの画像）を PNG にする。
pub fn png_of(img: &ColorImage) -> Result<Vec<u8>, String> {
    use image::ImageEncoder;
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    let (w, h) = (img.width() as u32, img.height() as u32);
    if w == 0 || h == 0 {
        return Err(tr("att.empty_image").to_owned());
    }
    let mut raw = Vec::with_capacity(img.pixels().len() * 4);
    for p in img.pixels() {
        raw.extend_from_slice(&p.to_srgba_unmultiplied());
    }
    let mut out = Cursor::new(Vec::new());
    PngEncoder::new_with_quality(&mut out, CompressionType::Fast, FilterType::Adaptive).write_image(&raw, w, h, image::ExtendedColorType::Rgba8).map_err(|e| tf("att.png_fail", &[("e", &e.to_string())]))?;
    Ok(out.into_inner())
}

/// 縮めて送る時の長い辺の上限（ピクセル）と JPEG の画質。スマホと同じ「長辺 2000px・画質 85 の JPEG」（スマホの `Files.IMAGE_LONG`・`IMAGE_Q`）。
pub const SHRINK_EDGE: u32 = 2000;
pub const SHRINK_JPEG_QUALITY: u8 = 85;

/// 画像 → 長い辺が `SHRINK_EDGE` 以下の JPEG（上限を越える時だけ縮める・縦横の比は保つ・透けは白に重ねる）。
pub fn jpeg_of(img: image::DynamicImage) -> Result<Vec<u8>, String> {
    use image::{ExtendedColorType, ImageEncoder, codecs::jpeg::JpegEncoder};
    let img = if img.width().max(img.height()) > SHRINK_EDGE { img.resize(SHRINK_EDGE, SHRINK_EDGE, image::imageops::FilterType::Lanczos3) } else { img };
    let rgba = img.to_rgba8();
    let (w, h) = (rgba.width(), rgba.height());
    let mut rgb = Vec::with_capacity((w * h * 3) as usize);
    for p in rgba.pixels() {
        let a = p.0[3] as u32;
        for c in &p.0[..3] {
            rgb.push(((*c as u32 * a + 255 * (255 - a) + 127) / 255) as u8);
        }
    }
    let mut out = Cursor::new(Vec::new());
    JpegEncoder::new_with_quality(&mut out, SHRINK_JPEG_QUALITY).write_image(&rgb, w, h, ExtendedColorType::Rgb8).map_err(|e| tf("att.jpeg_fail", &[("e", &e.to_string())]))?;
    Ok(out.into_inner())
}

/// 画像のファイルの中身が長辺 `SHRINK_EDGE` を越えていれば、縮めた JPEG を返す（越えない・読めない・GIF〈動きが消える〉なら None＝そのまま送る）。
/// 写真の向き（EXIF）は縮める前に直す（JPEG にすると向きの印が消えるため）。
pub fn shrunk_jpeg(bytes: &[u8]) -> Option<Vec<u8>> {
    use image::ImageDecoder;
    let reader = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?;
    if reader.format() == Some(image::ImageFormat::Gif) {
        return None;
    }
    let (w, h) = reader.into_dimensions().ok()?;
    if w.max(h) <= SHRINK_EDGE {
        return None;
    }
    let mut dec = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?.into_decoder().ok()?;
    let orient = dec.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = image::DynamicImage::from_decoder(dec).ok()?;
    img.apply_orientation(orient);
    jpeg_of(img).ok()
}

/// 名前の拡張子を jpg に替える（`a.png`→`a.jpg`・拡張子が無ければ足す）。
fn jpg_name(name: &str) -> String {
    Path::new(name).with_extension("jpg").to_string_lossy().into_owned()
}

/// 付ける画像のファイルの長辺が上限を越えるか（頭の数バイトだけ読む＝速い・読めなければ false・GIF は縮めない）。
fn needs_shrink(p: &Path) -> bool {
    if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("gif")) {
        return false;
    }
    image::image_dimensions(p).is_ok_and(|(w, h)| w.max(h) > SHRINK_EDGE)
}

/// 貼った画像（egui の画像）→ `image` の画像。
fn dynamic_of(img: &ColorImage) -> Option<image::DynamicImage> {
    let (w, h) = (img.width() as u32, img.height() as u32);
    let mut raw = Vec::with_capacity(img.pixels().len() * 4);
    for p in img.pixels() {
        raw.extend_from_slice(&p.to_srgba_unmultiplied());
    }
    image::RgbaImage::from_raw(w, h, raw).map(image::DynamicImage::ImageRgba8)
}

fn thumb_of_color_image(img: &ColorImage) -> Option<ColorImage> {
    Some(color_image_of(&dynamic_of(img)?.thumbnail(THUMB_PX, THUMB_PX)))
}

/// 画像のファイルの中身 → 小さな画像（読めなければ None）。
pub fn thumb_of_bytes(bytes: &[u8]) -> Option<ColorImage> {
    let img = image::load_from_memory(bytes).ok()?;
    Some(color_image_of(&img.thumbnail(THUMB_PX, THUMB_PX)))
}

pub(super) fn color_image_of(img: &image::DynamicImage) -> ColorImage {
    let rgba = img.to_rgba8();
    ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_file_send_keeps_both_the_sent_text_and_what_was_typed_meanwhile() {
        let sending = |sid: &str, text: &str| Some(Sending { session: sid.to_owned(), text: text.to_owned(), total: 1, done: 0, pct: 0 });
        let mut st = UiState::new(None);
        st.drafts.insert("s".into(), "送っている間に打った字".into());
        st.attach.sending = sending("s", "付けて送った文");
        st.attach_finished("s", false);
        assert_eq!(st.draft_text("s"), "付けて送った文\n送っている間に打った字");
        // 済んだ文は戻さない
        st.drafts.clear();
        st.restores.clear();
        st.attach.sending = sending("s", "送れた文");
        st.attach_finished("s", true);
        assert!(st.draft_text("s").is_empty());
        // 新しい会話の文は、新しい会話の画面へ
        st.attach.sending = sending(NEW_ATTACH_KEY, "新しい会話の文");
        st.attach_finished(NEW_ATTACH_KEY, false);
        st.open_new_session(&crate::fake::model(0));
        assert_eq!(st.new_session.as_ref().map(|f| f.text.as_str()), Some("新しい会話の文"));
    }

    #[test]
    fn size_labels_match_the_phone() {
        assert_eq!(size_label(0), "0 B");
        assert_eq!(size_label(1023), "1023 B");
        assert_eq!(size_label(1024), "1 KB");
        assert_eq!(size_label(820 * 1024 - 5), "820 KB");
        assert_eq!(size_label(1_258_291), "1.2 MB");
        assert_eq!(size_label(20 * 1024 * 1024), "20.0 MB");
    }

    #[test]
    fn short_name_keeps_the_extension() {
        assert_eq!(short_name("a.png"), "a.png");
        let long = format!("{}.png", "あ".repeat(40));
        let s = short_name(&long);
        assert!(s.ends_with("….png") && s.chars().count() <= 27, "{s}");
    }

    #[test]
    fn png_round_trips_and_thumb_fits() {
        let px: Vec<egui::Color32> = (0..200 * 100).map(|i| egui::Color32::from_rgb((i % 251) as u8, 7, 200)).collect();
        let img = ColorImage::new([200, 100], px);
        let png = png_of(&img).unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        let back = image::load_from_memory(&png).unwrap().to_rgba8();
        assert_eq!((back.width(), back.height()), (200, 100));
        assert_eq!(back.get_pixel(3, 0).0, [3, 7, 200, 255]);
        let t = thumb_of_bytes(&png).unwrap();
        assert_eq!(t.resolution(), [64, 32], "長い辺が 64・縦横の比は保つ");
        assert!(thumb_of_bytes(b"not an image").is_none());
    }

    fn png_bytes(w: u32, h: u32, px: [u8; 4]) -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(w, h, image::Rgba(px));
        let mut out = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(img).write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn shrinks_only_when_the_long_edge_is_over_2000_and_keeps_the_aspect() {
        // 越えない（ちょうど 2000 も）・読めない物はそのまま（None）
        assert!(shrunk_jpeg(&png_bytes(2000, 300, [1, 2, 3, 255])).is_none());
        assert!(shrunk_jpeg(&png_bytes(100, 100, [1, 2, 3, 255])).is_none());
        assert!(shrunk_jpeg(b"not an image").is_none());
        // 越える物は長辺 2000 の JPEG（比を保つ）
        let j = shrunk_jpeg(&png_bytes(3000, 1500, [200, 100, 50, 255])).expect("縮める");
        assert_eq!(&j[..3], b"\xff\xd8\xff");
        let back = image::load_from_memory(&j).unwrap();
        assert_eq!((back.width(), back.height()), (2000, 1000));
        // 縦長も
        let t = image::load_from_memory(&shrunk_jpeg(&png_bytes(1000, 4000, [0, 0, 0, 255])).unwrap()).unwrap();
        assert_eq!((t.width(), t.height()), (500, 2000));
    }

    #[test]
    fn transparent_pixels_become_white_in_jpeg_and_gif_is_never_shrunk() {
        let j = jpeg_of(image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(64, 64, image::Rgba([0, 0, 0, 0])))).unwrap();
        let p = image::load_from_memory(&j).unwrap().to_rgb8().get_pixel(10, 10).0;
        assert!(p.iter().all(|c| *c >= 250), "透けた所は白: {p:?}");
        let mut gif = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(2500, 40, image::Rgba([9, 9, 9, 255]))).write_to(&mut gif, image::ImageFormat::Gif).unwrap();
        assert!(shrunk_jpeg(gif.get_ref()).is_none(), "GIF は動きが消えるので縮めない");
        assert_eq!(jpg_name("a.png"), "a.jpg");
        assert_eq!(jpg_name("写真.JPEG"), "写真.jpg");
        assert_eq!(jpg_name("noext"), "noext.jpg");
    }
}
