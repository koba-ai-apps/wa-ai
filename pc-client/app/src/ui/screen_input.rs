//! 画面共有の「操作する」: 欄の切り替え・キーと字の取り方・マウス・日本語入力・相手の矢印と知らせ。
//! ここは操作（`ScreenOp`）を積むだけ。サーバーへ出してよいかと押している物の後始末は `bridge/screen.rs` の関所が持つ。
//! - 操作しているのは「操作する」を選んだ欄で、画像に egui のフォーカスがあり、ウィンドウが前にある時だけ。欄の外を押すと「見る」へ戻る。抜けるキーは Ctrl+Alt+Q。
//!   全画面の間の Ctrl+Alt+Enter は全画面を終了する（相手へは送らない・`take_leave_key` と直接入力の `LeaveFull`）。
//! - 操作中はキー・字・貼り付けを毎コマの始めに取る（`take_keys`）＝Wa-Ai の近道（Ctrl+B 等）も拡大のキーも働かせない。
//!   マウスは画像の場所が分かる描く時に読むが、キーと同じコマの物は事象の順に 1 本に並べて積む（相手に修飾が残らない）。
//! - 相手の画面が撮れない間は何も積まず、打ちかけ（変換中）も後から送らない。操作中の Alt+F4 は Wa-Ai を閉じない。
//! - 打った字・キーは記録にも知らせにも出さない。
//! - 直接入力（設定が「相手の PC の日本語入力を使う」で、サーバーが caps `rawkeys`）の間は、キーは `rawkeys` のフックが拾って送る。ここは egui に届いた
//!   キー・字を捨てるだけ（抜けるキー・手元の字の貼り付けの受け渡しは残す）。手元の日本語入力は許さない。マウスは今まで通り。
//! - 直接入力のフックは「操作する」の欄だけ。メニュー・PC の切り替えの一覧・「⋯」・全画面の道具を開いている間と、「リモート」のウィンドウで PC を
//!   選んで画像が出てから 500ms は付けない（`ask_direct`）。
//! - その 500ms のキーは、相手へは送らない。フックが無いので手元の OS へはふつうに通り（選ぶのに使った Enter の離しも残らない）、
//!   Wa-Ai の中では字もキーも捨てる（抜けるキー Ctrl+Alt+Q は効く）。

use super::UiState;
use super::screen_geom::Layout;
use super::skin::Skin;
use crate::model::{ScreenOp, ScreenPoint, ScreenShare};
use crate::rawkeys::{RawKeys, WinKeys};
use eframe::egui::{self, Event, ImeEvent, Key, Modifiers, PointerButton, Pos2, Rect, Vec2, pos2, vec2};
use pc_core::proto::{CursorAt, CursorShape, INPUT_TEXT_MAX};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// サーバーの知らせを出す時間と、同じ知らせを出し直さない時間。
const NOTE_FOR: Duration = Duration::from_secs(4);
const NOTE_SAME: Duration = Duration::from_secs(10);
/// 「手元の字を貼り付け」を頼んでから、これだけ字が来なければ「コピーした字が無い」。
const PASTE_WAIT: Duration = Duration::from_secs(1);
/// ホイールの 1 段（1/120 段の数）・点で来る分（指のパッド）の倍率。
const NOTCH: f32 = 120.0;
const PER_POINT: f32 = 3.0;
/// 小さなボタンで見る所を動かす割合（欄の大きさに対して）。
pub(super) const PAN_STEP: f32 = 0.4;
/// 押した点からこれ以内（手元の点）の動きは相手へ送らず、離しも押した点で送る（縮めた画像では少しの動きがドラッグになる）。
const CLICK_SLOP: f32 = 3.0;
/// 操作を始めた・やめた直後は、自分の変換中を見ていない確定は捨てる（前の欄の変換が流れ込む）。
const SILENT_COMMIT: Duration = Duration::from_millis(200);
/// 直接入力を初めて使った時の案内を出す時間。
const HINT_FOR: Duration = Duration::from_secs(8);
/// Ctrl を離してから、これ以内の V の離しは Ctrl+V の続き（手元のクリップボードが空だと押しが事象にならない）。
const CTRL_TAIL: Duration = Duration::from_secs(1);

/// メニューの「キーを送る」: （名前, ctrl, alt, shift, win, `pkey` の名前）。
pub(super) const MENU_KEYS: &[(&str, bool, bool, bool, bool, &str)] = &[
    ("Alt+Tab", false, true, false, false, "tab"),
    ("Win", false, false, false, false, "win"),
    ("Win+D", false, false, false, true, "d"),
    ("Alt+F4", false, true, false, false, "f4"),
    ("Ctrl+Shift+Esc", true, false, true, false, "esc"),
    ("Esc", false, false, false, false, "esc"),
    ("F1", false, false, false, false, "f1"),
    ("F2", false, false, false, false, "f2"),
    ("F3", false, false, false, false, "f3"),
    ("F4", false, false, false, false, "f4"),
    ("F5", false, false, false, false, "f5"),
    ("F6", false, false, false, false, "f6"),
    ("F7", false, false, false, false, "f7"),
    ("F8", false, false, false, false, "f8"),
    ("F9", false, false, false, false, "f9"),
    ("F10", false, false, false, false, "f10"),
    ("F11", false, false, false, false, "f11"),
    ("F12", false, false, false, false, "f12"),
];

/// 欄の名前（欄の scope_id と PC）。
pub(super) type PanelKey = (egui::Id, String);

/// このコマに取った物。事象の順に並ぶ（マウスは `mouse` が画像の場所に直す）。
enum Item {
    Op(ScreenOp),
    Pointer(Event),
}

/// 前の回に操作していた欄（この回の始めにキーを取る）。
#[derive(Clone)]
pub(super) struct Active {
    pub viewport: egui::ViewportId,
    pub id: egui::Id,
    pub key: PanelKey,
    /// 映している画像の見えている所の、ウィンドウの描く所の px（左・上・右・下）。
    area: [i32; 4],
    /// この欄のあるウィンドウの取っ手（分からなければ 0＝直接入力をしない）。
    hwnd: isize,
    /// この欄のあるウィンドウで、メニューか全画面の道具を開いている（直接入力は拾わない）。
    tools: bool,
    /// PC を選んだばかりで、押しもキーもまだ送らない期限。
    hold_until: Option<Instant>,
    /// この欄のウィンドウが全画面（直接入力の Ctrl+Alt+Enter が全画面を終了する）。
    full: bool,
}

/// 操作している欄の控え（`visible`＝映している画像の見えている所）。
pub(super) fn active(ui: &egui::Ui, st: &UiState, id: egui::Id, key: PanelKey, visible: Rect) -> Active {
    let viewport = ui.ctx().viewport_id();
    let ppp = ui.ctx().pixels_per_point();
    let px = |v: f32, up: bool| if up { (v * ppp).ceil() as i32 } else { (v * ppp).floor() as i32 };
    let area = [px(visible.min.x, false), px(visible.min.y, false), px(visible.max.x, true), px(visible.max.y, true)];
    let window = viewport == super::screen_window::viewport_id();
    let hwnd = if window { st.screen_window_hwnd() } else { st.screen.op.main_hwnd };
    let open = egui::Popup::is_any_open(ui.ctx());
    if st.screen.op.popup_open && !open {
        ui.ctx().request_repaint(); // 閉じた: 次の回から拾う
    }
    let tools = st.screen.op.popup_open || open || (window && st.screen.remote.bar_open);
    let full = window && st.screen_window_fullscreen();
    Active { viewport, id, key, area, hwnd, tools, hold_until: st.screen.op.hold_until, full }
}

#[derive(Default)]
struct Note {
    count: u32,
    key: &'static str,
    at: Option<Instant>,
}

/// 操作の画面の側の控え（起動している間だけ）。
#[derive(Default)]
pub(super) struct Operate {
    /// 「操作する」を選んだ欄。
    pub modes: HashSet<PanelKey>,
    pub active: Option<Active>,
    pub next: Option<Active>,
    pub ops: Vec<(String, ScreenOp)>,
    /// 画像の中で押し始めて、まだ離していないボタン（左, 右）と、押し始めた欄の PC。
    down: [bool; 2],
    down_pc: String,
    /// IME で変換中の字（確定するまで送らない・画像の上に出す）。
    preedit: String,
    /// このコマまでの手元の修飾。
    mods: Modifiers,
    /// このコマに取った物（`take_keys` が積み、同じ欄の `mouse` がマウスと合わせる・残れば回の終わりに操作へ）。
    queue: Option<(PanelKey, Vec<Item>)>,
    /// 操作を始めた時と、その後に自分の変換中（Preedit）を見たか。
    since: Option<Instant>,
    saw_preedit: bool,
    /// 撮れない間に打ちかけた変換は、撮れるようになってから確定しても送らない。
    tainted: bool,
    /// 相手の画面が撮れない PC（欄の描きが書く）。
    pub blocked: HashSet<String>,
    /// 変換中のまま操作をやめた時（この直後の確定は、ほかの欄へ入れない）。
    left_composing: Option<Instant>,
    /// Ctrl だけを押した（その後に別のキーは無い）・Ctrl を離した時。
    ctrl_tap: bool,
    ctrl_up: Option<Instant>,
    /// 押した点（手元の点, 画像の点）。`CLICK_SLOP` を越えて動いたら消す。
    press_at: [Option<(Pos2, ScreenPoint)>; 2],
    /// このコマの始めにメニューが開いていた（押しを相手へ送らない・全画面の道具を閉じる押しもここで止める）。
    pub(super) popup_open: bool,
    /// PC を選んだばかりで、押しもキーもまだ相手へ送らない期限（`remote::Remote::hold_left`・画像の欄が `mouse` の前に書く）。
    pub(super) hold_until: Option<Instant>,
    /// このウィンドウの一番新しい押しは、メニューか全画面の道具を閉じる押し（映すだけの画像で、その離しでは操作を始めない）。
    pub(super) press_closes: bool,
    /// この回に描いた欄（描かない欄の「操作する」はやめる）。
    pub seen: HashSet<PanelKey>,
    /// V の押し下げが見えた・貼り付けの事象が来た（手元のクリップボードが空の Ctrl+V は、押しの事象が来ない）。
    v_down: bool,
    v_pasted: bool,
    /// 「手元の字を貼り付け」を頼んで、字を待っている。
    want_paste: Option<Instant>,
    /// ホイールの端数（1/120 段）。
    wheel: Vec2,
    /// 最後に押した所（点）。日本語入力の候補のウィンドウをここに出す。
    anchor: Option<Pos2>,
    /// この欄を次の描きでフォーカスにする。
    pub focus_request: Option<PanelKey>,
    notes: HashMap<String, Note>,
    /// 手元の側の知らせ（貼れなかった）。
    local_note: Option<(&'static str, Instant)>,
    /// 直接入力のフックが Ctrl+Alt+Enter を拾った（全画面のウィンドウの回が取る）。
    leave_full: bool,
    /// 直接入力の拾う物（本番は `main.rs` が入れる・無ければ直接入力は無し）。
    raw: Option<Arc<RawKeys>>,
    /// 本体のウィンドウの取っ手（`main.rs` が入れる）。
    main_hwnd: isize,
    /// 直接入力の初めての案内を出し始めた時。
    hint: Option<Instant>,
    /// サーバーが caps `rawkeys` を言う PC（欄の描きが書く）。
    raw_pcs: HashSet<String>,
    /// 設定（毎回の始めに写す）。
    type_remote: bool,
    win_keys: WinKeys,
}

impl UiState {
    /// 直接入力の拾う物を入れる。
    pub fn set_raw_keys(&mut self, raw: Arc<RawKeys>) {
        self.screen.op.raw = Some(raw);
    }

    pub fn raw_keys(&self) -> Option<Arc<RawKeys>> {
        self.screen.op.raw.clone()
    }

    /// 本体のウィンドウの取っ手を入れる（直接入力は、操作している欄のあるウィンドウが手前の時だけ拾う）。
    pub fn set_main_window(&mut self, hwnd: isize) {
        self.screen.op.main_hwnd = hwnd;
    }
}

impl Operate {
    /// 1 回の描きの始め。
    pub fn begin(&mut self) {
        self.ops.clear();
        self.next = None;
        self.seen.clear();
        if let Some(raw) = &self.raw {
            raw.frame_start();
        }
    }

    /// この PC は直接入力で操作する（拾う物があり、設定が相手の日本語入力で、サーバーが `rawkeys`）。
    pub fn direct(&self, pc: &str) -> bool {
        self.raw.is_some() && self.type_remote && self.raw_pcs.contains(pc)
    }

    /// 欄の描きが、サーバーの `rawkeys` の有無を書く。
    pub fn set_raw(&mut self, pc: &str, on: bool) {
        if on {
            self.raw_pcs.insert(pc.to_owned());
        } else {
            self.raw_pcs.remove(pc);
        }
    }

    /// 直接入力で打った（フックが呑んだキーは egui に届かないので、一時停止の数え直しはここで見る）。
    pub fn raw_typed(&self) -> bool {
        self.raw.as_ref().is_some_and(|r| r.take_typed())
    }

    /// 描き終わり: 操作している欄が無ければ、押している覚えと変換中の字を捨てる。
    /// 描かなかった欄（一時停止・切断・閉じた・別のタブ）は「見る」に戻す。
    pub fn end(&mut self, ctx: &egui::Context, now: Instant) {
        if let Some((key, items)) = self.queue.take() {
            self.push_ops(&key.1, items);
        }
        let changed = self.active.as_ref().map(|a| &a.key) != self.next.as_ref().map(|a| &a.key);
        if changed {
            if !self.preedit.is_empty() {
                self.left_composing = Some(now);
            }
            (self.since, self.saw_preedit, self.tainted) = (self.next.is_some().then_some(now), false, false);
        }
        self.active = self.next.take();
        if self.active.is_none() {
            self.idle();
        }
        self.ask_direct(ctx, now);
        let modes = self.modes.len();
        self.modes.retain(|k| self.seen.contains(k));
        if changed || modes != self.modes.len() {
            ctx.request_repaint();
        }
    }

    /// 直接入力で操作している回は、拾うウィンドウ（欄のあるウィンドウが一番手前の時だけ）を付けて橋渡しへ言い、欄の四角を拾う側へ渡す。
    fn ask_direct(&mut self, ctx: &egui::Context, now: Instant) {
        let Some(a) = self.active.clone().filter(|a| !a.tools && a.hold_until.is_none_or(|until| now >= until) && self.direct(&a.key.1)) else { return };
        let Some(raw) = self.raw.clone() else { return };
        let Some(hwnd) = raw.foreground_window().filter(|h| *h == a.hwnd) else { return };
        raw.set_area(a.area);
        raw.set_fullscreen(a.full);
        let full = ctx.input(|i| i.raw.viewports.get(&a.viewport).and_then(|v| v.fullscreen)) == Some(true);
        self.ops.push((a.key.1, ScreenOp::Direct { hwnd, send_win: self.win_keys.send(full) }));
    }

    fn idle(&mut self) {
        self.down = [false; 2];
        self.press_at = [None; 2];
        self.preedit.clear();
        self.wheel = Vec2::ZERO;
        self.mods = Modifiers::NONE;
        (self.v_down, self.v_pasted, self.ctrl_tap) = (false, false, false);
    }

    fn push_ops(&mut self, pc: &str, items: Vec<Item>) {
        self.ops.extend(items.into_iter().filter_map(|i| if let Item::Op(o) = i { Some((pc.to_owned(), o)) } else { None }));
    }

    /// このコマに取った物を、同じ欄の分なら取り出す。
    fn take_queue(&mut self, key: &PanelKey) -> Option<Vec<Item>> {
        if self.queue.as_ref().is_some_and(|(k, _)| k == key) { self.queue.take().map(|(_, v)| v) } else { None }
    }

    /// この回に積んだ操作を PC ごとに取り出す。
    pub fn take(&mut self) -> HashMap<String, Vec<ScreenOp>> {
        let mut out: HashMap<String, Vec<ScreenOp>> = HashMap::new();
        for (pc, op) in self.ops.drain(..) {
            out.entry(pc).or_default().push(op);
        }
        out
    }

    /// 直接入力で全画面の終了を押した（1 回だけ true）。
    pub fn take_leave_full(&mut self) -> bool {
        std::mem::take(&mut self.leave_full)
    }

    /// 全画面を終了した: 相手に押したままの修飾を離す（押してはいない物は何も送らない）。
    pub fn release_mods(&mut self) {
        if let Some(a) = &self.active {
            self.ops.push((a.key.1.clone(), ScreenOp::Mods { ctrl: false, shift: false }));
        }
    }

    pub fn operating(&self, key: &PanelKey) -> bool {
        self.active.as_ref().is_some_and(|a| a.key == *key)
    }
}

/// egui のキー → `pkey` の名前と、字になるキーか（字は `text` で送る＝Ctrl・Alt の組の時だけ `pkey`）。
pub(super) fn key_name(key: Key, physical: Option<Key>) -> Option<(&'static str, bool)> {
    use Key as K;
    let special = |n: &'static str| Some((n, false));
    let printable = |n: &'static str| Some((n, true));
    let fixed = match key {
        K::ArrowUp => special("up"),
        K::ArrowDown => special("down"),
        K::ArrowLeft => special("left"),
        K::ArrowRight => special("right"),
        K::Escape => special("esc"),
        K::Tab => special("tab"),
        K::Backspace => special("backspace"),
        K::Enter => special("enter"),
        K::Space => printable("space"),
        K::Insert => special("insert"),
        K::Delete => special("delete"),
        K::Home => special("home"),
        K::End => special("end"),
        K::PageUp => special("pageup"),
        K::PageDown => special("pagedown"),
        K::F1 => special("f1"),
        K::F2 => special("f2"),
        K::F3 => special("f3"),
        K::F4 => special("f4"),
        K::F5 => special("f5"),
        K::F6 => special("f6"),
        K::F7 => special("f7"),
        K::F8 => special("f8"),
        K::F9 => special("f9"),
        K::F10 => special("f10"),
        K::F11 => special("f11"),
        K::F12 => special("f12"),
        K::Menu => special("apps"),
        K::Comma => printable("comma"),
        K::Period => printable("period"),
        K::Slash | K::Questionmark => printable("slash"),
        K::Minus => printable("minus"),
        K::Plus | K::Equals => printable("plus"),
        _ => None,
    };
    // 英字と数字（Shift と組むと記号の名前で来る物は、物理の位置の数字・英字を使う）
    fixed.or_else(|| letter(key)).or_else(|| physical.and_then(letter))
}

fn letter(key: Key) -> Option<(&'static str, bool)> {
    let name = key.name().to_ascii_lowercase();
    pc_core::proto::KEY_NAMES.iter().find(|n| n.len() == 1 && **n == name).map(|n| (*n, true))
}

fn push_text(out: &mut Vec<Item>, s: &str) {
    if s.is_empty() {
        return;
    }
    if let Some(Item::Op(ScreenOp::Text(prev))) = out.last_mut() {
        prev.push_str(s);
    } else {
        out.push(Item::Op(ScreenOp::Text(s.to_owned())));
    }
}

fn combo(out: &mut Vec<Item>, m: Modifiers, name: &'static str) {
    out.push(Item::Op(ScreenOp::Key { ctrl: m.ctrl, alt: m.alt, shift: m.shift, win: false, name }));
}

/// 相手の名前に無くて送れない組（Ctrl・Alt と記号、F13 より上など）。修飾そのもの・固定のキーは言わない。
fn unsendable(key: Key, m: Modifiers) -> bool {
    use Key as K;
    let symbol = matches!(key, K::Colon | K::Semicolon | K::Quote | K::Backtick | K::Backslash | K::Pipe | K::Exclamationmark | K::OpenBracket | K::CloseBracket | K::OpenCurlyBracket | K::CloseCurlyBracket | K::IntlBackslash);
    let rare = matches!(key, K::F13 | K::F14 | K::F15 | K::F16 | K::F17 | K::F18 | K::F19 | K::F20 | K::F21 | K::F22 | K::F23 | K::F24 | K::PrintScreen | K::Pause);
    rare || (symbol && (m.ctrl || m.alt))
}

/// 変換の事象: 変換中の字を覚え、確定した字を積む。撮れない間・その間に打ちかけた物・始めた直後の身に覚えの無い確定は捨てる。
fn ime_event(op: &mut Operate, out: &mut Vec<Item>, e: &ImeEvent, blocked: bool, now: Instant) {
    match e {
        ImeEvent::Preedit { text, .. } => {
            if !text.is_empty() {
                if op.preedit.is_empty() && !blocked {
                    op.tainted = false;
                }
                op.tainted |= blocked;
                op.saw_preedit = true;
            }
            op.preedit = text.clone();
        }
        ImeEvent::Commit(s) => {
            op.preedit.clear();
            let silent = !op.saw_preedit && op.since.is_some_and(|at| now.saturating_duration_since(at) < SILENT_COMMIT);
            if !(std::mem::take(&mut op.tainted) || blocked || silent) {
                push_text(out, &s.chars().filter(|c| !c.is_control()).collect::<String>());
            }
        }
        _ => {}
    }
}

/// 変換中のまま操作をやめた直後の確定は、ほかの欄（会話の入力欄など）へ入れない。新しい変換が始まれば、そこからは入れる。
fn drop_left_composition(ctx: &egui::Context, op: &mut Operate, now: Instant) {
    let Some(at) = op.left_composing else { return };
    if now.saturating_duration_since(at) >= SILENT_COMMIT {
        op.left_composing = None;
        return;
    }
    ctx.input_mut(|i| {
        i.events.retain(|e| {
            if op.left_composing.is_none() {
                return true;
            }
            match e {
                Event::Ime(ImeEvent::Preedit { text, .. }) if !text.is_empty() => op.left_composing = None,
                Event::Ime(ImeEvent::Commit(_)) => {
                    op.left_composing = None;
                    return false;
                }
                _ => {}
            }
            true
        });
    });
}

/// 閉じる知らせが来た回: 操作中で Alt が押されている時（Alt+F4）は閉じない。返り値＝閉じるのを止めた。
/// × のボタン・タスクバー・インストーラーや更新の閉じる頼みには Alt が無いので、今までどおり閉じる。
pub(super) fn keep_open(ctx: &egui::Context, st: &mut UiState) -> bool {
    if !ctx.input(|i| i.viewport().close_requested()) {
        return false;
    }
    let operating = st.screen.op.active.as_ref().is_some_and(|a| a.viewport == ctx.viewport_id()) && ctx.input(|i| i.focused);
    let alt = ctx.input(|i| i.modifiers.alt || i.events.iter().any(|e| matches!(e, Event::ModifiersChanged(m) if m.alt) || matches!(e, Event::Key { modifiers, .. } if modifiers.alt)));
    if !(operating && alt) {
        return false;
    }
    ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
    st.screen.op.local_note = Some(("screen.alt_f4", st.screen.now()));
    ctx.request_repaint();
    true
}

/// 手元のコピーした字。改行は `\n` にそろえ、ほかの制御の字は除く。
fn local_text(s: &str) -> Result<String, &'static str> {
    let s: String = s.replace("\r\n", "\n").chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).collect();
    if s.is_empty() {
        Err("screen.no_text")
    } else if s.encode_utf16().count() > INPUT_TEXT_MAX {
        Err("screen.too_long")
    } else {
        Ok(s)
    }
}

/// 全画面の間の Ctrl+Alt+Enter を事象の列から抜く（直接入力の無い道・映すだけでも効く）。返り値＝押した。
pub(super) fn take_leave_key(ctx: &egui::Context) -> bool {
    ctx.input_mut(|i| {
        let mut pressed_it = false;
        i.events.retain(|e| match e {
            Event::Key { key: Key::Enter, pressed, modifiers, .. } if modifiers.ctrl && modifiers.alt => {
                pressed_it |= *pressed;
                false
            }
            _ => true,
        });
        pressed_it
    })
}

/// 毎コマの始め（ほかの近道より先）: 操作している欄のキー・字・貼り付けを取って積む。取った分は事象の列から外す。
/// メニューが開いている間は、変換の事象だけを取る（確定を落とすと、以後の打ち込みが全部変換中と扱われる）。
pub(super) fn take_keys(ctx: &egui::Context, st: &mut UiState) {
    let popup = egui::Popup::is_any_open(ctx);
    st.screen.op.popup_open = popup;
    let now = st.screen.now();
    (st.screen.op.type_remote, st.screen.op.win_keys) = (st.screen_type_remote, st.screen_win_keys);
    raw_flags(ctx, &mut st.screen.op, now);
    let active = st.screen.op.active.clone().filter(|a| {
        a.viewport == ctx.viewport_id() && !st.screen.paused() && ctx.input(|i| i.focused) && (popup || ctx.memory(|m| m.has_focus(a.id)))
    });
    let op = &mut st.screen.op;
    let Some(active) = active else { return drop_left_composition(ctx, op, now) };
    let blocked = op.blocked.contains(&active.key.1);
    let direct = op.direct(&active.key.1);
    let held = active.hold_until.is_some_and(|until| now < until);
    let mut out: Vec<Item> = Vec::new();
    let (mut exit, mut ask_paste, mut cant_send) = (false, false, false);
    // 抜けるキーを押すまでに積んだ数（後の字やキーは相手へ送らない）
    let mut kept = 0;
    let mut local_note = None;
    ctx.input_mut(|i| {
        let changes = i.events.iter().any(|e| matches!(e, Event::ModifiersChanged(_)));
        let mut mods = if changes { op.mods } else { i.modifiers };
        // 確定した回の Enter は、確定のキーが漏れた物かもしれない
        let committed = i.events.iter().any(|e| matches!(e, Event::Ime(ImeEvent::Commit(_))));
        // このコマの、字の直前のキーの修飾と、字の空白を待っている Space のキー
        let mut last_key: Option<Modifiers> = None;
        let mut space: Option<Modifiers> = None;
        i.events.retain(|e| match e {
            Event::PointerMoved(_) | Event::PointerButton { .. } | Event::MouseWheel { .. } => {
                out.push(Item::Pointer(e.clone()));
                true
            }
            // 直接入力: 修飾もキーも字もフックの物。ここへ来るのは素通しの時だけ（抜けるキーと、手元の字の貼り付けの受け渡しだけ見る）
            // 選んだばかりの間（`held`）も同じ扱い（相手へは送らない・打ちかけの変換は後で確定しても送らない）
            _ if (direct || held) && !popup => match e {
                Event::Ime(ime) if held => {
                    ime_event(op, &mut out, ime, true, now);
                    false
                }
                Event::ModifiersChanged(m) => {
                    mods = *m;
                    // 離れた修飾は相手でも離す（押しの前から持っていた物。橋渡しは離すだけで、押さない）
                    out.push(Item::Op(ScreenOp::Mods { ctrl: m.ctrl, shift: m.shift }));
                    true
                }
                Event::Paste(s) => {
                    if op.want_paste.take().is_some() && !blocked {
                        match local_text(s) {
                            Ok(s) => out.push(Item::Op(ScreenOp::Paste(s))),
                            Err(why) => local_note = Some(why),
                        }
                    }
                    false
                }
                Event::PasteImage(_) => {
                    if op.want_paste.take().is_some() {
                        local_note = Some("screen.no_text");
                    }
                    false
                }
                Event::Key { key, pressed, modifiers, .. } => {
                    if *pressed && modifiers.ctrl && modifiers.alt && *key == Key::Q && !exit {
                        exit = true;
                        kept = out.len();
                    }
                    false
                }
                Event::Text(_) | Event::Ime(_) | Event::Copy | Event::Cut => false,
                _ => true,
            },
            Event::ModifiersChanged(m) => {
                if m.ctrl && !m.alt && !m.shift && !mods.ctrl {
                    (op.ctrl_tap, op.ctrl_up) = (true, None);
                } else if !m.ctrl && mods.ctrl {
                    op.ctrl_up = Some(now);
                }
                mods = *m;
                out.push(Item::Op(ScreenOp::Mods { ctrl: m.ctrl, shift: m.shift }));
                true
            }
            _ if popup => match e {
                Event::Ime(ime) => {
                    ime_event(op, &mut out, ime, blocked, now);
                    false
                }
                Event::Key { key: Key::Enter, pressed: true, .. } => !committed,
                _ => true,
            },
            Event::Ime(ime) => {
                ime_event(op, &mut out, ime, blocked, now);
                false
            }
            Event::Text(s) => {
                let m = last_key.take().unwrap_or(mods);
                if !blocked && op.preedit.is_empty() {
                    let s: String = s.chars().filter(|c| !c.is_control()).collect();
                    if let (true, Some(m)) = (s == " ", space.take()) {
                        combo(&mut out, m, "space");
                    } else if m.ctrl && m.alt && !s.is_empty() {
                        // AltGr の字: 同じ押しの組の行は出さず、字だけ
                        if matches!(out.last(), Some(Item::Op(ScreenOp::Key { ctrl: true, alt: true, .. }))) {
                            out.pop();
                        }
                        cant_send = false;
                        push_text(&mut out, &s);
                    } else if !m.ctrl && !m.alt {
                        push_text(&mut out, &s);
                    }
                }
                false
            }
            // Shift を押した切り取り・コピー・貼り付けは、Delete・Insert の組（egui は Ctrl も Shift も付いた物をこの事象にする）
            Event::Copy => {
                op.ctrl_tap = false;
                if !blocked {
                    combo(&mut out, if mods.shift { mods } else { Modifiers { ctrl: true, ..Modifiers::NONE } }, if mods.shift { "insert" } else { "c" });
                }
                false
            }
            Event::Cut => {
                op.ctrl_tap = false;
                if !blocked {
                    combo(&mut out, if mods.shift { mods } else { Modifiers { ctrl: true, ..Modifiers::NONE } }, if mods.shift { "delete" } else { "x" });
                }
                false
            }
            Event::Paste(s) => {
                op.ctrl_tap = false;
                if blocked {
                    op.want_paste = None;
                } else if op.want_paste.take().is_some() {
                    match local_text(s) {
                        Ok(s) => out.push(Item::Op(ScreenOp::Paste(s))),
                        Err(why) => local_note = Some(why),
                    }
                } else if mods.shift {
                    combo(&mut out, mods, "insert");
                } else {
                    op.v_pasted = true;
                    combo(&mut out, Modifiers { ctrl: true, ..Modifiers::NONE }, "v");
                }
                false
            }
            Event::PasteImage(_) => {
                op.ctrl_tap = false;
                // 手元のクリップボードが画像: Ctrl+V は相手の貼り付け・手元の字は無い
                if blocked {
                    op.want_paste = None;
                } else if op.want_paste.take().is_some() {
                    local_note = Some("screen.no_text");
                } else if mods.shift {
                    combo(&mut out, mods, "insert");
                } else {
                    op.v_pasted = true;
                    combo(&mut out, Modifiers { ctrl: true, ..Modifiers::NONE }, "v");
                }
                false
            }
            Event::Key { key, physical_key, pressed, modifiers, .. } => {
                let m = *modifiers;
                if !pressed {
                    if *key == Key::V {
                        // 手元のクリップボードが空だと、Ctrl+V の押しは事象にならず、離しだけが来る（Ctrl を先に離す事もある）
                        let ctrl = m.ctrl || (op.ctrl_tap && op.ctrl_up.is_some_and(|at| now.saturating_duration_since(at) < CTRL_TAIL));
                        if !blocked && !op.v_down && !op.v_pasted && ctrl && !m.alt && !m.shift && op.preedit.is_empty() {
                            combo(&mut out, Modifiers { ctrl: true, ..Modifiers::NONE }, "v");
                        }
                        (op.v_down, op.v_pasted, op.ctrl_tap) = (false, false, false);
                    }
                    return false;
                }
                if *key == Key::V {
                    op.v_down = true;
                }
                if !matches!(key, Key::ShiftLeft | Key::ShiftRight | Key::ControlLeft | Key::ControlRight | Key::AltLeft | Key::AltRight | Key::SuperLeft | Key::SuperRight) {
                    op.ctrl_tap = false;
                    space = None;
                }
                if exit || !op.preedit.is_empty() {
                    return false; // 変換中のキーは IME の物
                }
                if m.ctrl && m.alt && *key == Key::Q {
                    exit = true;
                    kept = out.len();
                    return false;
                }
                if blocked {
                    return false;
                }
                if m.alt && !m.ctrl && *key == Key::F4 {
                    // 手元の Wa-Ai を閉じる組でもある（`keep_open`）。相手へは「キーを送る」から
                    local_note = Some("screen.alt_f4");
                    return false;
                }
                if m.ctrl && m.shift && !m.alt && *key == Key::V {
                    ask_paste = true;
                    return false;
                }
                if committed && *key == Key::Enter {
                    return false;
                }
                last_key = Some(m);
                if *key == Key::Space && !m.ctrl && !m.alt {
                    space = Some(m);
                }
                match key_name(*key, *physical_key) {
                    Some((name, printable)) if !printable || m.ctrl || m.alt => combo(&mut out, m, name),
                    None if unsendable(*key, m) => cant_send = true,
                    _ => {}
                }
                false
            }
            _ => true,
        });
        op.mods = mods;
    });
    if cant_send {
        local_note = Some("screen.cant_key");
    }
    if let Some(why) = local_note {
        op.local_note = Some((why, now));
    }
    if ask_paste {
        op.want_paste = Some(now);
        ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
        ctx.request_repaint_after(PASTE_WAIT);
    }
    if exit {
        out.truncate(kept);
        op.modes.remove(&active.key);
        op.idle();
        ctx.memory_mut(|m| m.surrender_focus(active.id));
        ctx.request_repaint();
    }
    op.queue = Some((active.key, out));
}

/// フックの側が立てた印を受ける（抜けるキー・Ctrl+Shift+V）。どのウィンドウの回でも、今操作している欄の分として扱う。
fn raw_flags(ctx: &egui::Context, op: &mut Operate, now: Instant) {
    let Some(raw) = op.raw.clone() else { return };
    op.leave_full |= raw.take_leave_full();
    if raw.take_exit() {
        if let Some(a) = op.active.clone() {
            op.modes.remove(&a.key);
            op.idle();
            ctx.memory_mut(|m| m.surrender_focus(a.id));
        }
        ctx.request_repaint();
    }
    if raw.take_paste() {
        if let Some(a) = &op.active {
            op.want_paste = Some(now);
            ctx.send_viewport_cmd_to(a.viewport, egui::ViewportCommand::RequestPaste);
            ctx.request_repaint_after(PASTE_WAIT);
        }
    }
}

/// このコマに欄の中と外で押した所を見る。外を押したら「見る」へ戻し、中（やメニュー）を押したらフォーカスを戻す頼みを残す。
pub(super) fn presses(ui: &egui::Ui, st: &mut UiState, key: &PanelKey) {
    if !st.screen.op.modes.contains(key) {
        return;
    }
    let body = ui.max_rect();
    // 押し・離しの両方（egui は離し＝クリックのコマで、ほかの所を押した扱いのフォーカスを外す）
    let at: Vec<(Pos2, bool)> = ui.input(|i| {
        i.events
            .iter()
            .filter_map(|e| if let Event::PointerButton { pos, pressed, button: PointerButton::Primary | PointerButton::Secondary, .. } = e { Some((*pos, *pressed)) } else { None })
            .collect()
    });
    for (pos, pressed) in at {
        let popup = ui.ctx().layer_id_at(pos).is_some_and(|l| matches!(l.order, egui::Order::Foreground | egui::Order::Tooltip)) && egui::Popup::is_any_open(ui.ctx());
        if body.contains(pos) || popup {
            st.screen.op.focus_request = Some(key.clone());
        } else if pressed {
            st.screen.op.modes.remove(key);
            ui.ctx().request_repaint();
        }
    }
}

/// 「見る／操作する」を選ぶ。
pub(super) fn set_mode(ui: &egui::Ui, st: &mut UiState, key: &PanelKey, operate: bool) {
    if operate {
        st.screen.op.modes.insert(key.clone());
        st.screen.op.focus_request = Some(key.clone());
    } else {
        st.screen.op.modes.remove(key);
    }
    ui.ctx().request_repaint();
}

/// 「キーを送る」のキー（`MENU_KEYS` の `i` 番）を相手へ。
pub(super) fn send_menu_key(st: &mut UiState, key: &PanelKey, i: usize) {
    let (_, ctrl, alt, shift, win, name) = MENU_KEYS[i];
    st.screen.op.ops.push((key.1.clone(), ScreenOp::Key { ctrl, alt, shift, win, name }));
    st.screen.op.focus_request = Some(key.clone());
}

/// 「手元の字を貼り付け」。
pub(super) fn paste_local(ui: &egui::Ui, st: &mut UiState, key: &PanelKey) {
    st.screen.op.want_paste = Some(st.screen.now());
    st.screen.op.focus_request = Some(key.clone());
    ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestPaste);
    ui.ctx().request_repaint_after(PASTE_WAIT);
}

fn note_key(word: &str) -> &'static str {
    match word {
        "busy" => "screen.pno_busy",
        "blocked" => "screen.pno_blocked",
        "rate" => "screen.pno_rate",
        "name" => "screen.pno_name",
        _ => "screen.pno_fail",
    }
}

/// サーバーの断り（と手元で貼れなかった訳）の、今出す物（短い間だけ）。同じ知らせは続けて出し直さない。出る間は描き直しを頼む。
pub(super) fn notes(ui: &egui::Ui, st: &mut UiState, key: &PanelKey, share: &ScreenShare) -> Vec<&'static str> {
    let now = st.screen.now();
    // 直接入力を初めて操作した時に 1 回だけ、キーの行き先と抜け方を言う（設定に覚える）
    if !st.screen_keys_told && st.screen.op.operating(key) && st.screen.op.direct(&key.1) {
        st.screen_keys_told = true;
        st.screen.op.hint = Some(now);
    }
    let op = &mut st.screen.op;
    if op.raw.as_ref().is_some_and(|r| r.take_stalled()) {
        op.local_note = Some(("screen.keys_stalled", now));
    }
    // 頼んだ手元の字が来ない＝クリップボードに字が無い
    if op.want_paste.is_some_and(|at| now.saturating_duration_since(at) >= PASTE_WAIT) {
        op.want_paste = None;
        op.local_note = Some(("screen.no_text", now));
    }
    if op.raw.as_ref().is_some_and(|r| r.take_alt_f4()) {
        op.local_note = Some(("screen.alt_f4", now));
    }
    let fallback = op.direct(&key.1) && op.raw.as_ref().is_some_and(|r| r.fallback());
    let n = op.notes.entry(key.1.clone()).or_default();
    if let Some((count, word)) = &share.note {
        if n.count != *count {
            n.count = *count;
            let k = note_key(word);
            if n.key != k || n.at.is_none_or(|at| now.saturating_duration_since(at) >= NOTE_SAME) {
                (n.key, n.at) = (k, Some(now));
            }
        }
    }
    let server = n.at.map(|at| (n.key, at));
    let mut out = Vec::new();
    if fallback {
        out.push("screen.keys_fallback");
    }
    if let Some(at) = op.hint.filter(|_| op.direct(&key.1)) {
        let age = now.saturating_duration_since(at);
        if age < HINT_FOR {
            out.push("screen.keys_hint");
            ui.ctx().request_repaint_after(HINT_FOR - age);
        }
    }
    for (k, at) in [server, op.local_note].into_iter().flatten() {
        let age = now.saturating_duration_since(at);
        if age < NOTE_FOR {
            out.push(k);
            ui.ctx().request_repaint_after(NOTE_FOR - age);
        }
    }
    out
}

/// 直接入力の間に出す、相手の日本語入力の入切（分からなければ出さない）。
pub(super) fn ime_mark(st: &UiState, key: &PanelKey, share: &ScreenShare) -> Option<&'static str> {
    share.ime.filter(|_| st.screen.op.operating(key) && st.screen.op.direct(&key.1)).map(|on| if on { "あ" } else { "A" })
}

/// 画像の点の控え。
pub(super) struct Shot {
    pub frame: u64,
    pub size: [u32; 2],
    pub covers: Rect,
}

impl Shot {
    /// 欄の中の点 → 画像の上の点（画像に写っていない所は None）。
    fn at(&self, layout: &Layout, p: Pos2) -> Option<ScreenPoint> {
        let [x, y] = layout.picture_px(p, self.size, self.covers)?;
        Some(ScreenPoint { frame: self.frame, x, y })
    }

    /// 同じ・画像の外へ引きずった点は端に収める。
    fn clamped(&self, layout: &Layout, p: Pos2) -> Option<ScreenPoint> {
        let r = layout.visible().intersect(layout.part(self.covers));
        if !r.is_positive() {
            return None;
        }
        self.at(layout, pos2(p.x.clamp(r.left(), r.right() - 0.01), p.y.clamp(r.top(), r.bottom() - 0.01)))
    }
}

/// 操作中の欄の画像のマウス。返り値＝操作している（フォーカスがあり、ウィンドウが前）。`blocked`＝相手の画面が撮れない（押さない・動かさない）。
pub(super) fn mouse(ui: &mut egui::Ui, st: &mut UiState, key: &PanelKey, response: &egui::Response, layout: &Layout, shot: &Shot, blocked: bool) -> bool {
    let layer = ui.layer_id();
    let visible = layout.visible();
    let queued = st.screen.op.take_queue(key);
    let from_keys = queued.is_some();
    let items = queued.unwrap_or_else(|| ui.input(|i| i.events.iter().filter(|e| matches!(e, Event::PointerMoved(_) | Event::PointerButton { .. } | Event::MouseWheel { .. })).cloned().map(Item::Pointer).collect()));
    let inside = |ui: &egui::Ui, p: Pos2| visible.contains(p) && ui.ctx().layer_id_at(p).is_none_or(|l| l == layer);
    if st.screen.op.focus_request.as_ref() == Some(key) {
        st.screen.op.focus_request = None;
        response.request_focus();
    }
    // 画像を押したらフォーカス
    let pressed_here = items.iter().any(|i| matches!(i, Item::Pointer(Event::PointerButton { pos, pressed: true, button: PointerButton::Primary | PointerButton::Secondary, .. }) if inside(ui, *pos)));
    if pressed_here {
        response.request_focus();
    }
    let focused = ui.memory(|m| m.has_focus(response.id)) && ui.input(|i| i.focused);
    if !focused {
        if st.screen.op.down_pc == key.1 {
            st.screen.op.down = [false; 2];
        }
        st.screen.op.push_ops(&key.1, items);
        return false;
    }
    ui.memory_mut(|m| m.set_focus_lock_filter(response.id, egui::EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true }));
    if st.screen.op.down_pc != key.1 {
        st.screen.op.down = [false; 2];
        st.screen.op.down_pc = key.1.clone();
    }
    let pc = key.1.as_str();
    let mut ops: Vec<ScreenOp> = Vec::new();
    let mut pointer = ui.input(|i| i.pointer.latest_pos());
    let op = &mut st.screen.op;
    if blocked {
        (op.down, op.press_at) = ([false; 2], [None; 2]);
    }
    // このコマの、押し・ホイールに付けた修飾
    let mut used = (false, false);
    for item in items {
        let e = match item {
            Item::Op(o) => {
                ops.push(o);
                continue;
            }
            Item::Pointer(e) => e,
        };
        match &e {
            Event::PointerButton { pos, button, pressed, modifiers } => {
                pointer = Some(*pos);
                let left = match button {
                    PointerButton::Primary => true,
                    PointerButton::Secondary => false,
                    _ => continue,
                };
                let k = usize::from(!left);
                if *pressed {
                    // メニューを閉じるための押しは送らない
                    if !blocked && !op.popup_open && op.hold_until.is_none() && inside(ui, *pos) {
                        if let Some(at) = shot.at(layout, *pos) {
                            op.down[k] = true;
                            op.press_at[k] = Some((*pos, at));
                            op.anchor = Some(*pos);
                            used = (used.0 | modifiers.ctrl, used.1 | modifiers.shift);
                            ops.push(ScreenOp::Press { at, left, ctrl: modifiers.ctrl, shift: modifiers.shift });
                        }
                    }
                } else if op.down[k] {
                    op.down[k] = false;
                    // ほとんど動いていなければ、押した点で離す
                    let at = match op.press_at[k].take() {
                        Some((from, at)) if from.distance(*pos) <= CLICK_SLOP => Some(at),
                        _ => shot.clamped(layout, *pos),
                    };
                    ops.push(ScreenOp::Release { at, left });
                }
            }
            Event::PointerMoved(pos) => {
                pointer = Some(*pos);
                if blocked {
                    continue;
                }
                for k in 0..2 {
                    if op.press_at[k].is_some_and(|(from, _)| from.distance(*pos) > CLICK_SLOP) {
                        op.press_at[k] = None;
                    }
                }
                // 押した所から少ししか動いていない間は動かさない
                if op.down != [false; 2] && (0..2).all(|k| !op.down[k] || op.press_at[k].is_some()) {
                    continue;
                }
                let at = if op.down != [false; 2] { shot.clamped(layout, *pos) } else if inside(ui, *pos) { shot.at(layout, *pos) } else { None };
                if let Some(at) = at {
                    ops.push(ScreenOp::Move(at));
                }
            }
            Event::MouseWheel { unit, delta, modifiers, .. } => {
                let Some(p) = pointer.filter(|p| inside(ui, *p)) else { continue };
                let Some(at) = shot.at(layout, p).filter(|_| !blocked) else { continue };
                let scale = match unit {
                    egui::MouseWheelUnit::Line => NOTCH,
                    egui::MouseWheelUnit::Point => PER_POINT,
                    egui::MouseWheelUnit::Page => NOTCH * 3.0,
                };
                // 横は egui の向き（中身が右へ）とサーバーの向き（+ で右）が逆
                op.wheel += vec2(-delta.x, delta.y) * scale;
                let (h, v) = (op.wheel.x.trunc(), op.wheel.y.trunc());
                op.wheel -= vec2(h, v);
                if h != 0.0 || v != 0.0 {
                    used = (used.0 | modifiers.ctrl, used.1 | modifiers.shift);
                    ops.push(ScreenOp::Wheel { at, v: v as i32, h: h as i32, ctrl: modifiers.ctrl, shift: modifiers.shift });
                }
            }
            _ => {}
        }
    }
    // 離した事象が来ないまま、ボタンが上がっていた
    for (k, button) in [PointerButton::Primary, PointerButton::Secondary].into_iter().enumerate() {
        if op.down[k] && !ui.input(|i| i.pointer.button_down(button)) {
            op.down[k] = false;
            op.press_at[k] = None;
            ops.push(ScreenOp::Release { at: None, left: k == 0 });
        }
    }
    // コマの終わりの手元の修飾を最後に合わせる（押し・ホイールに付けた修飾が、もう離れていれば相手でも離す）
    let hand = if from_keys { op.mods } else { ui.input(|i| i.modifiers) };
    if (used.0 && !hand.ctrl) || (used.1 && !hand.shift) {
        ops.push(ScreenOp::Mods { ctrl: hand.ctrl, shift: hand.shift });
    }
    op.ops.extend(ops.into_iter().map(|o| (pc.to_owned(), o)));
    if pointer.is_some_and(|p| inside(ui, p)) || op.down != [false; 2] {
        // ホイール・Ctrl＋ホイールは相手へ（欄の中身は動かさない）
        ui.input_mut(|i| i.smooth_scroll_delta = Vec2::ZERO);
    }
    true
}

/// 相手の矢印の形を、手元の矢印の形に。
pub(super) fn cursor_icon(shape: CursorShape) -> egui::CursorIcon {
    use egui::CursorIcon as C;
    match shape {
        CursorShape::Arrow | CursorShape::Up => C::Default,
        CursorShape::Ibeam => C::Text,
        CursorShape::Wait => C::Wait,
        CursorShape::Cross => C::Crosshair,
        CursorShape::Nwse => C::ResizeNwSe,
        CursorShape::Nesw => C::ResizeNeSw,
        CursorShape::We => C::ResizeHorizontal,
        CursorShape::Ns => C::ResizeVertical,
        CursorShape::All => C::Move,
        CursorShape::No => C::NotAllowed,
        CursorShape::Hand => C::PointingHand,
        CursorShape::Start => C::Progress,
        CursorShape::Help => C::Help,
    }
}

/// 見ているだけの時に、相手の矢印を画像の上に描く。
pub(super) fn paint_cursor(ui: &egui::Ui, skin: &Skin, layout: &Layout, cursor: CursorAt) {
    let full = layout.full;
    let p = full.min + vec2(f32::from(cursor.x) / 10000.0 * full.width(), f32::from(cursor.y) / 10000.0 * full.height());
    if !layout.visible().contains(p) {
        return;
    }
    skin.paint_remote_cursor(&ui.painter_at(layout.visible()), p, cursor.shape == CursorShape::Ibeam);
}

/// 操作中の日本語入力: 候補のウィンドウの場所を言い、変換中の字を画像の上に出す。
pub(super) fn ime(ui: &egui::Ui, skin: &Skin, st: &UiState, visible: Rect) {
    let preedit = &st.screen.op.preedit;
    let font = egui::TextStyle::Body.resolve(ui.style());
    let line = ui.text_style_height(&egui::TextStyle::Body);
    // 最後に押した所の下。押していなければ左下
    let want = st.screen.op.anchor.filter(|p| visible.contains(*p)).map_or_else(|| pos2(visible.left() + 8.0, visible.bottom() - line * 2.0 - 8.0), |p| p + vec2(0.0, 12.0));
    let galley = ui.painter().layout(preedit.clone(), font, skin.text_main, (visible.width() - 16.0).max(40.0));
    let size = vec2(galley.size().x, galley.size().y.max(line));
    let at = pos2(want.x.min(visible.right() - size.x - 6.0).max(visible.left() + 4.0), want.y.min(visible.bottom() - size.y - 4.0).max(visible.top() + 4.0));
    if !preedit.is_empty() {
        let painter = ui.painter_at(visible);
        let back = Rect::from_min_size(at, size).expand(3.0);
        painter.rect_filled(back, egui::CornerRadius::same(skin.rounding), skin.bg_elev);
        painter.line_segment([pos2(at.x, at.y + size.y), pos2(at.x + size.x, at.y + size.y)], egui::Stroke::new(1.0, skin.accent));
        painter.galley(at, galley, skin.text_main);
    }
    let cursor = Rect::from_min_size(pos2(at.x + if preedit.is_empty() { 0.0 } else { size.x }, at.y), vec2(1.0, size.y));
    ui.ctx().output_mut(|o| {
        o.ime = Some(egui::output::IMEOutput { purpose: egui::IMEPurpose::Normal, rect: visible, cursor_rect: cursor, should_interrupt_composition: false });
    });
}
