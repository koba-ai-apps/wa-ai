//! 画面（`ui/`）と core（`pc_core`＝サーバーとの通信）をつなぐ所。**画面は `Model` と `Action` だけを見る・ここには触らない**。
//!
//! 流れ（毎フレーム `Bridge::pump`）:
//! 1. PC ごとのスレッド（画面の外）が受けた `Event` を、PC ごとの状態（`pc::PcState`）へ畳む。
//! 2. 画面が積んだ `Action`（`UiState::take_actions`）をサーバーの命令にする（`act.rs`）。
//! 3. 状態が頼んだ事（命令・帯の字・会話を選ぶ）を実行する。
//! 4. 変わった所だけ `Model` を作り直す（`conv.rs`＝塊→画面の形）。
//!
//! ウィンドウを最小化・隠した時は主の接続を閉じて監視専用の接続（`notify 1`）だけにする。監視の受け取りとトーストは画面の外のスレッド（`notify.rs`）。
//! 本物のサーバーへつなぐのは登録（`import.rs`）が済んだ PC だけ。登録が無ければ `main.rs` は偽のデータ（`fake.rs`）で動く。

mod act;
mod arch;
pub mod attach;
mod alias;
mod cm;
mod keepalive;
mod presence;
pub mod conv;
pub mod import;
pub mod notify;
pub mod objs;
pub mod pc;
mod proj;
mod screen;
pub mod single;
mod term;
pub mod words;

use crate::model::{self as m, Action, Model};
use crate::queue_store;
use crate::ui::UiState;
use act::NewReq;
use notify::Toaster;
use pc_core::i18n::{t as tr, tf};
use pc::{Band, Effect, PcState};
use pc_core::link::{Event, Link, LinkConfig};
use pc_core::proto;
use pc_core::store::PcStore;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// 成功の帯が消えるまで。
const BAND_OK_FOR: Duration = Duration::from_secs(4);
/// ファイルを送っている間の見回りの間隔。
const UPLOAD_TICK: Duration = Duration::from_millis(15);
/// ウィンドウを隠した時、打った物の答えを待つために主の接続を閉じずにいる上限（過ぎたら閉じる＝届いたか分からない物は「送れたか分かりません」になる）。
const HIDE_WAIT: Duration = Duration::from_secs(10);

/// つなぐ PC 1台（登録から作る）。
pub struct PcSpec {
    /// サーバーの PC の id（登録の host）。
    pub id: String,
    /// 短い名前（登録の label）。
    pub name: String,
    pub cfg: LinkConfig,
}

struct PcConn {
    cfg: LinkConfig,
    st: PcState,
    link: Option<Link>,
    rx: Option<Receiver<Event>>,
    /// 監視専用の接続（ウィンドウを隠している間だけ）。
    watch: Option<Link>,
    seen: Arc<Mutex<HashSet<String>>>,
    /// ファイルを会話へ送っている最中の物（PC ごとに 1 回だけ・`attach.rs`）。
    upload: Option<attach::Upload>,
    /// 画面共有（映して・やめて・画像の置き場）。
    screen: screen::ScreenSt,
    /// 映し始めを、網内の道への乗り換えのために待つ期限（映す欄が出た時に決める・欄が無くなれば忘れる）。
    near_hold: Option<Instant>,
}

/// 映し始める前に、網内の道への乗り換えを待つ上限（届かなければ今の道のまま映す）。
const NEAR_HOLD: Duration = Duration::from_secs(1);

/// 相手の矢印が動いた時に描き直す間隔（毎秒 20 回まで）。
pub const CURSOR_EVERY: Duration = Duration::from_millis(50);

/// 1回の `pump` の結果。
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Pump {
    /// この回に画面の中身が変わった（描き直しを頼む）。
    pub changed: bool,
    /// この時間の後にもう一度見回してほしい（成功の帯を消す・つなぎ直しの表示・後で送る）。
    pub repaint_after: Option<Duration>,
}

/// 動かしている台のサーバーの id（この PC の名前から・自動の登録の `own_id` と同じ作り）。自分の台へは 127.0.0.1 で入る（`PcSecret::link_config_on`）。
fn own_host_id() -> Option<String> {
    std::env::var("COMPUTERNAME").ok().or_else(|| std::env::var("HOSTNAME").ok()).and_then(|n| pc_core::enroll::host_id_of(&n))
}

pub struct Bridge {
    pcs: Vec<PcConn>,
    toaster: Arc<dyn Toaster>,
    wake: Arc<dyn Fn() + Send + Sync>,
    hidden: bool,
    /// ウィンドウを隠した時。
    hidden_since: Option<Instant>,
    /// 帯に出している字（成功なら時間で消す）。
    band: Option<(String, bool, Instant)>,
    /// 登録の置き場（`pcs.json`）。あれば、設定画面の「登録を削除」でそこから外す（試験・偽のデータでは None）。
    store: Option<PcStore>,
    /// 次の `rebuild` で一覧・会話の中身を作り直す（PC を外した直後など、受けた物の変わりが無くても）。
    rebuild_all: bool,
    /// 起動の時に分かった登録の読み込みの訳（最初の `pump` で帯に出す）。
    startup_note: Option<String>,
    /// 並んだ文（後で送る）の保存先（`attach_queue` を呼んだ時だけ・無ければ保存しない）と、最後に書いた（読んだ）中身。
    queue_path: Option<std::path::PathBuf>,
    queue_saved: Option<queue_store::QueueFile>,
    /// 物の塊（画像・成果物）の保存と「開く」の置き場・開き方（試験は一時の置き場と記録だけの開き方に替える）。
    obj_files: objs::ObjFiles,
    /// プレビュー（この PC の中だけの小さな配布サーバーと、ブラウザの開き方・試験は記録だけの開き方に替える）。
    previews: crate::preview::Previews,
    /// 開いている PC のターミナル（一度に 1 つ・中身はメモリだけ）と、次に開く時の番の数え（開くたびに新しい番）。
    term: Option<term::TermSess>,
    term_seq: u32,
    /// 画面の画像を戻すスレッド（全部の PC で 1 本）。
    decoder: screen::Decoder,
    /// 動かしている台のサーバーの id（自分の PC の画面は映さない）。
    own_id: Option<String>,
    /// 網内の住所の覚え（PC の id → 住所）の置き場。登録の置き場の隣の `near.json`（置き場が無い試験では覚えない）。
    near_path: Option<std::path::PathBuf>,
    /// 画面共有の別のウィンドウが見えている PC。本体を隠しても、この PC は主の接続を残して映し続ける（通知の監視は今まで通り張る）。
    screen_window: Option<String>,
    /// 「リモート」のウィンドウが PC の一覧を出している。本体を隠していても、この間は全部の PC へつなぐ（つながっているか・操作できるかを見せる）。
    screen_list: bool,
}

impl Bridge {
    /// 登録した PC へつなぐ（主の接続を PC ごとに1本）。
    pub fn new(specs: Vec<PcSpec>, wake: Arc<dyn Fn() + Send + Sync>, toaster: Arc<dyn Toaster>) -> Bridge {
        let now = Instant::now();
        let decoder = screen::Decoder::start(wake.clone());
        let pcs = specs
            .into_iter()
            .map(|s| {
                let mut c = PcConn::of(s, now, &decoder);
                c.start_main(&wake);
                c
            })
            .collect();
        Bridge { pcs, toaster, wake, hidden: false, hidden_since: None, band: None, store: None, rebuild_all: false, startup_note: None, queue_path: None, queue_saved: None, obj_files: objs::ObjFiles::system(), previews: crate::preview::Previews::system(), term: None, term_seq: 0, decoder, own_id: own_host_id(), near_path: None, screen_window: None, screen_list: false }
    }

    /// 画面共有の別のウィンドウが見えている PC（`main.rs` が `pump` の前に毎回言う）。
    pub fn set_screen_window(&mut self, pc: Option<String>) {
        self.screen_window = pc;
    }

    /// 「リモート」のウィンドウが PC の一覧を出しているか（`main.rs` が `pump` の前に毎回言う）。
    pub fn set_screen_list(&mut self, shown: bool) {
        self.screen_list = shown;
    }

    /// 今言われている「一覧を出している」（`main.rs` の試験が見る）。
    pub fn screen_list(&self) -> bool {
        self.screen_list
    }

    /// 相手の矢印（`cur`）が動いた時の描き直し方（まとめて描き直す。矢印を描く欄が出ている間だけ呼ばれる）。
    pub fn set_cursor_wake(&mut self, soon: Arc<dyn Fn() + Send + Sync>) {
        self.decoder.set_soon(soon);
    }

    /// 動かしている台のサーバーの id を替える（試験用）。
    pub fn set_own_host(&mut self, own: Option<String>) {
        self.own_id = own;
    }

    /// 物の保存・開くの置き場と開き方を替える（試験用）。
    pub fn set_obj_files(&mut self, files: objs::ObjFiles) {
        self.obj_files = files;
    }

    /// プレビューのブラウザの開き方を替える（試験用）。
    pub fn set_previews(&mut self, previews: crate::preview::Previews) {
        self.previews = previews;
    }

    /// 並んだ文（後で送る）の保存先を決めて、前の起動の分を戻す。以後は並びが変わるたびに書く（登録の無い PC の分は戻さない）。
    pub fn attach_queue(&mut self, path: std::path::PathBuf) {
        let loaded = queue_store::load(&path).unwrap_or_default();
        for p in &mut self.pcs {
            if let Some(q) = loaded.pcs.get(&p.st.id) {
                p.st.restore_queued(q);
            }
        }
        // 戻した物を「書いてある物」と見る（登録の無い PC の分は次の保存で消える）。変わっていなければ書かない
        self.queue_saved = Some(self.queue_now());
        self.queue_path = Some(path);
    }

    /// 今の並んだ文の全部。
    fn queue_now(&self) -> queue_store::QueueFile {
        let mut f = queue_store::QueueFile { version: 1, pcs: Default::default() };
        for p in &self.pcs {
            let q = p.st.queue_snapshot();
            if !q.is_empty() {
                f.pcs.insert(p.st.id.clone(), q);
            }
        }
        f.tidy();
        f
    }

    /// 並びが変わっていたら書く（書けなかった時は帯で言い、次の回にもう一度）。
    fn sync_queue(&mut self, ui: &mut UiState, now: Instant) {
        let Some(path) = self.queue_path.clone() else { return };
        let cur = self.queue_now();
        if self.queue_saved.as_ref() == Some(&cur) {
            return;
        }
        match queue_store::save(&path, &cur) {
            Ok(()) => self.queue_saved = Some(cur),
            Err(e) => self.set_band(ui, Band { text: tf("q.save_fail", &[("e", &e.to_string())]), ok: false }, now),
        }
    }

    /// 本番の置き場（`pcs.json`）の登録からつなぐ。登録が無ければ None（偽のデータで動く）。
    pub fn from_store(wake: Arc<dyn Fn() + Send + Sync>, toaster: Arc<dyn Toaster>) -> Result<Option<Bridge>, String> {
        let store = crate::consts::open_pc_store().map_err(|e| e.to_string())?;
        let list = store.list().map_err(|e| e.to_string())?;
        if list.is_empty() {
            return Ok(None);
        }
        let mut specs = Vec::new();
        let mut why = None;
        for info in list {
            if specs.iter().any(|s: &PcSpec| s.id == info.host) {
                continue;
            }
            match store.load(&info.host) {
                Ok(sec) => specs.push(PcSpec { id: info.host.clone(), name: info.label.clone(), cfg: sec.link_config_on(own_host_id().as_deref()) }),
                Err(e) => why = Some(format!("{}: {e}", info.host)),
            }
        }
        if specs.is_empty() {
            return Err(why.unwrap_or_else(|| tr("reg.key_restore").to_owned()));
        }
        // 前に届いた網内の住所は、始めのつなぎから先に試す
        let near_path = near_path_of(&store);
        let near = load_near(&near_path);
        for s in &mut specs {
            s.cfg.prefer = near.get(&s.id).cloned();
        }
        let mut b = Bridge::new(specs, wake, toaster);
        b.startup_note = why; // 1台だけ鍵が戻せない時も、その訳を帯に出す
        b.near_path = Some(near_path);
        b.store = Some(store);
        Ok(Some(b))
    }

    /// 登録が読めなかった時の起動: PC 0 台の本物の形で立ち上げ、最初の `pump` で帯に訳を出す（偽のデータで黙って動かない）。
    pub fn boot_failed(wake: Arc<dyn Fn() + Send + Sync>, toaster: Arc<dyn Toaster>, why: String) -> Bridge {
        let mut b = Bridge::new(vec![], wake, toaster);
        b.startup_note = Some(why);
        b
    }

    /// 登録の置き場（`pcs.json`）を読み直して、まだつないでいない PC を足してつなぐ（自動の登録で増えた分）。足した PC の短い名前を返す。
    /// 置き場が無い（試験・偽のデータ）・読めない時は何も足さずに訳を返す。ウィンドウを隠している間に足した PC は監視の接続で始める。
    pub fn adopt_registrations(&mut self) -> Result<Vec<String>, String> {
        let Some(store) = &self.store else { return Err(tr("reg.no_store").to_owned()) };
        let list = store.list().map_err(|e| e.to_string())?;
        let now = Instant::now();
        let mut added = Vec::new();
        let near = self.near_path.as_deref().map(load_near).unwrap_or_default();
        for info in list {
            if self.pcs.iter().any(|p| p.st.id == info.host) {
                continue;
            }
            let Ok(sec) = store.load(&info.host) else { continue };
            let mut cfg = sec.link_config_on(own_host_id().as_deref());
            cfg.prefer = near.get(&info.host).cloned();
            let mut c = PcConn::of(PcSpec { id: info.host.clone(), name: info.label.clone(), cfg }, now, &self.decoder);
            if self.hidden {
                c.st.window_hidden = true;
                c.start_watch(&self.toaster);
            } else {
                c.start_main(&self.wake);
            }
            self.pcs.push(c);
            added.push(info.label);
        }
        if !added.is_empty() {
            self.rebuild_all = true;
            (self.wake)();
        }
        Ok(added)
    }

    /// 帯に1行出す（自動の登録の結果など・成功は数秒で消える）。
    pub fn say(&mut self, ui: &mut UiState, text: String, ok: bool) {
        self.set_band(ui, Band { text, ok }, Instant::now());
    }

    /// 登録の置き場を持たせる（「登録を削除」で `pcs.json` から外せる）。`from_store` は自分で持たせる。試験で使う。
    pub fn set_store(&mut self, store: PcStore) {
        self.near_path = Some(near_path_of(&store));
        self.store = Some(store);
    }

    /// 登録を外してその PC への接続を止める（設定画面の「登録を削除」）。
    /// 置き場から外せなかった時は外さず（つないだまま）帯で言う。置き場が無い（試験・偽のデータ）なら接続を止めるだけ。
    fn remove_pc(&mut self, id: &str, ui: &mut UiState, now: Instant) {
        let Some(i) = self.pcs.iter().position(|p| p.st.id == id) else { return };
        let name = self.pcs[i].st.name.clone();
        if let Some(store) = &self.store {
            if let Err(e) = store.remove(id) {
                self.set_band(ui, Band { text: tf("reg.remove_fail", &[("name", &name), ("e", &e.to_string())]), ok: false }, now);
                return;
            }
        }
        // 開いている会話がその PC の物なら選びを外す（消えた会話を見続けない）
        ui.drop_sessions_where(|l| self.pcs[i].st.owns(l));
        // 送りかけのファイルは一緒に消える＝画面の「送信中」も終わらせる（カードは残る・文は戻る）
        if let Some(up) = self.pcs[i].upload.as_ref() {
            ui.attach_finished(&up.session.clone(), false);
        }
        // その PC のターミナルは閉じた形にする（接続が切れればサーバーが閉じる・画面は「閉じました」を出す）
        if let Some(t) = self.term.as_mut().filter(|t| t.pc_id == id) {
            t.on_down(tr("term.closed_removed"));
        }
        // スレッドは落とすだけで止まる（待たない）
        self.pcs.remove(i);
        self.rebuild_all = true;
        self.set_band(ui, Band { text: tf("reg.removed", &[("name", &name)]), ok: true }, now);
    }

    /// 鍵を作り直した PC の接続を外す（登録は消さない・続く `adopt_registrations` が新しい鍵でつなぐ）。つないでいない id は何もしない。
    pub fn drop_for_renewal(&mut self, ids: &[String], ui: &mut UiState) {
        for id in ids {
            let Some(i) = self.pcs.iter().position(|p| &p.st.id == id) else { continue };
            if let Some(up) = self.pcs[i].upload.as_ref() {
                ui.attach_finished(&up.session.clone(), false);
            }
            if let Some(t) = self.term.as_mut().filter(|t| &t.pc_id == id) {
                t.on_down(tr("term.closed_removed"));
            }
            self.pcs.remove(i);
            self.rebuild_all = true;
        }
    }

    pub fn hidden(&self) -> bool {
        self.hidden
    }

    /// 試験・表示用: PC の状態。
    pub fn state(&self, pc_id: &str) -> Option<&PcState> {
        self.pcs.iter().find(|p| p.st.id == pc_id).map(|p| &p.st)
    }

    /// 試験・表示用: その PC への接続の数（主, 監視専用）。ウィンドウを見せている間は (1, 0)・隠している間は (0, 1)。
    pub fn link_counts(&self, pc_id: &str) -> Option<(usize, usize)> {
        self.pcs.iter().find(|p| p.st.id == pc_id).map(|p| (usize::from(p.link.is_some()), usize::from(p.watch.is_some())))
    }

    /// ウィンドウを隠した・戻した時の接続の切り替え。隠したら監視を張り（通知）、主の接続は要らなくなった PC から閉じる。戻したら監視を閉じ、
    /// 閉じていた主の接続を張り直す。監視の接続はサーバーが主の接続を蹴らないので、両方を持てる。
    /// 主の接続が要る間: 預かった文（後で送る等）を送り終わるまで・ファイルを送り終わるまで・打った物の答えを待つ間（隠してから `HIDE_WAIT` まで＝
    /// 自分で切って「送れたか分からない」にすると、送り直して二重になる）。
    pub fn set_hidden(&mut self, hidden: bool) {
        self.set_hidden_at(hidden, Instant::now());
    }

    fn set_hidden_at(&mut self, hidden: bool, now: Instant) {
        if hidden != self.hidden {
            self.hidden = hidden;
            self.hidden_since = hidden.then_some(now);
            // 隠したらターミナルは閉じる（主の接続が残る PC では `tclose` で PC の端末も閉じる）
            if let Some(t) = self.term.as_mut().filter(|_| hidden) {
                if let Some(p) = self.pcs.iter().find(|p| p.st.id == t.pc_id) {
                    let mut v = Vec::new();
                    t.close_why(&p.st, tr("term.closed_minimized"), &mut v);
                    for e in v {
                        if let (Effect::Send(cmd), Some(l)) = (e, &p.link) {
                            let _ = l.send(&cmd);
                        }
                    }
                } else {
                    t.on_down(tr("term.closed_minimized"));
                }
            }
            for p in &mut self.pcs {
                p.st.window_hidden = hidden;
                if hidden {
                    // 画面共有をやめる（主の接続が後で送る等で残る間も流さない・別のウィンドウで見ている PC は映し続ける）
                    let in_window = self.screen_window.as_deref() == Some(p.st.id.as_str());
                    for cmd in if in_window { Vec::new() } else { p.screen.stop() } {
                        if let Some(l) = &p.link {
                            let _ = l.send(&cmd);
                        }
                    }
                    // 入力欄が見えなくなる（caps `sug` のサーバーへ `sugv 0`・送れなくても接続が閉じればサーバーは 0 とみなす）
                    if p.st.sug_v.is_some_and(|v| v > 0) {
                        if let Some(l) = &p.link {
                            let _ = l.send(&proto::cmd_sugv(false));
                        }
                        p.st.sug_v = Some(0);
                    }
                    p.start_watch(&self.toaster);
                } else {
                    p.watch = None;
                    if p.link.is_none() {
                        p.st.reset_link(now);
                        p.start_main(&self.wake);
                    }
                }
            }
        }
        if self.hidden {
            // 別のウィンドウを戻した時・PC を替えた時・PC の一覧を出した時: 閉じていた主の接続を張り直す
            for p in self.pcs.iter_mut().filter(|p| p.link.is_none()) {
                if self.screen_list || self.screen_window.as_deref() == Some(p.st.id.as_str()) {
                    p.st.reset_link(now);
                    p.start_main(&self.wake);
                }
            }
            self.close_idle_links(now);
        }
    }

    /// ウィンドウを隠している間: 主の接続が要らなくなった PC から閉じる。
    fn close_idle_links(&mut self, now: Instant) {
        let settling = self.hidden_since.is_some_and(|s| now.saturating_duration_since(s) < HIDE_WAIT);
        for p in &mut self.pcs {
            let in_window = self.screen_window.as_deref() == Some(p.st.id.as_str());
            // 映していた PC は、「離し」と「やめて」を言う（次の見回り）までは閉じない
            let needed = in_window || self.screen_list || p.screen.viewing() || p.upload.is_some() || p.st.sending_later() || (settling && p.st.awaiting_answer());
            if p.link.is_some() && !needed {
                p.link = None;
                p.rx = None;
                p.st.reset_link(now);
            }
        }
    }

    /// 画面がロックされた（main が見る）。開いているターミナルは PC の端末ごと閉じる（接続は残る＝`tclose` を送る）。
    fn screen_locked(&mut self) -> Vec<(usize, Effect)> {
        let Some(t) = self.term.as_mut() else { return vec![] };
        let Some(i) = self.pcs.iter().position(|p| p.st.id == t.pc_id) else { return vec![] };
        let mut v = Vec::new();
        t.close_why(&self.pcs[i].st, tr("term.closed_locked"), &mut v);
        v.into_iter().map(|e| (i, e)).collect()
    }

    /// 毎フレーム1回。受けた物を畳み・画面の頼みを送り・`model` を作り直す。
    pub fn pump(&mut self, model: &mut Model, ui: &mut UiState, now_ms: i64, hidden: bool) -> Pump {
        self.pump_locked(model, ui, now_ms, hidden, false)
    }

    /// `pump` に、画面がロックされているか（`locked`＝開いているターミナルを閉じる）を足した物。
    pub fn pump_locked(&mut self, model: &mut Model, ui: &mut UiState, now_ms: i64, hidden: bool, locked: bool) -> Pump {
        // 隠して映すのをやめる PC の直接入力は、`view … off` より先に離す
        if let Some(raw) = ui.raw_keys().filter(|r| hidden && r.current_pc() != self.screen_window) {
            raw.disarm();
        }
        self.set_hidden(hidden);
        let now = Instant::now();
        // 見回りの間は乗り換えない（この回に送る物・始める物がある）。終わりに「暇」かを言い直す
        for p in &self.pcs {
            if let Some(l) = &p.link {
                l.allow_move(false);
            }
        }
        let mut fx: Vec<(usize, Effect)> = if locked { self.screen_locked() } else { Vec::new() };
        let mut changed = !fx.is_empty();
        if let Some(why) = self.startup_note.take() {
            self.set_band(ui, Band { text: tf("reg.read_fail", &[("why", &why)]), ok: false }, now);
            changed = true;
        }

        // 設定の「表示する CLI の会話」の日数（つなぎ直しの言い直し `hello` が、この値で言う）
        for p in self.pcs.iter_mut() {
            p.st.set_cli_all_days(ui.cli_all_days);
        }
        // 1. 受けた物
        let mut arrow_moved = false;
        for (i, p) in self.pcs.iter_mut().enumerate() {
            let Some(rx) = &p.rx else { continue };
            while let Ok(ev) = rx.try_recv() {
                // 相手の矢印は、すぐの描き直しは頼まず、要る時だけまとめて（下の `CURSOR_EVERY`）
                if let Event::Msg(msg @ proto::Msg::Cursor(_)) = &ev {
                    arrow_moved |= p.screen.on_cursor(msg);
                    continue;
                }
                changed = true;
                // 切れた・網内の道へ乗り換えた: 次に映す時は新しい接続で言い直す
                if matches!(&ev, Event::State(s) if *s != pc_core::link::State::Up) || matches!(ev, Event::Moved) {
                    p.screen.lost();
                }
                if let Event::Msg(msg) = &ev {
                    p.screen.on_msg(msg);
                }
                // ファイルの送り: サーバーの `fsaved`・つなぎの切れを送りの担当へも知らせる
                if let Some(up) = p.upload.as_mut() {
                    match &ev {
                        Event::Msg(proto::Msg::Fsaved { id, word, path }) => up.on_saved(*id, word, path.clone()),
                        Event::State(s) if *s != pc_core::link::State::Up => up.on_down(),
                        _ => {}
                    }
                }
                // PC のターミナル: その PC の行（tok・terr・tout・tend）はターミナルへ・つながりが切れたら閉じた形に
                if let Some(t) = self.term.as_mut().filter(|t| t.pc_id == p.st.id) {
                    match &ev {
                        Event::Msg(msg) => {
                            let mut v = Vec::new();
                            if t.on_msg(msg, &mut v) {
                                fx.extend(v.into_iter().map(|e| (i, e)));
                                continue;
                            }
                        }
                        Event::State(s) if *s != pc_core::link::State::Up => t.on_down(tr("term.closed_link")),
                        _ => {}
                    }
                }
                fx.extend(p.st.on_event(ev, now).into_iter().map(|e| (i, e)));
            }
        }
        // 2. 画面の頼み
        for a in ui.take_actions() {
            changed = true;
            // 文を送った会話の候補は消す（送った＝古い候補・サーバーの「消す」を待たない・消した通し以下の遅れた行は取らない＝床）
            if let Action::Send { session, .. } | Action::SendLater { session, .. } | Action::SendFiles { session, .. } = &a {
                if let Some(i) = self.pc_of(session) {
                    self.pcs[i].st.clear_sug_of(session);
                }
            }
            if matches!(a, Action::SendFiles { .. }) {
                fx.extend(self.start_upload(a, ui, now));
                continue;
            }
            // ファイルを付けた新しい会話＝置いてから始める
            if matches!(&a, Action::NewSession { files, .. } if !files.is_empty()) {
                fx.extend(self.start_new_upload(a, ui, now));
                continue;
            }
            fx.extend(self.handle(a, now));
        }
        // 3. 追う会話・見回り。枠に開いている会話を PC ごとに分け（最近フォーカスを当てた順）、サーバーが `mwatch` を言えば全部を追い、
        //    言わない古いサーバーは1接続に1会話＝先頭（最近フォーカスを当てた枠）の会話だけを追う（残りは捨てずに持つだけ）
        let shown = ui.watch_order();
        for (i, p) in self.pcs.iter_mut().enumerate() {
            let mine = split_watch(&shown, |l| p.st.owns(l));
            p.st.set_shown(mine.clone());
            let mut v = Vec::new();
            p.st.set_wants(mine, &mut v);
            p.st.sync_cli_all(&mut v); // 設定で日数を替えた時（つなぎ直しの言い直しは `hello`）
            // 新しい会話の画面（引き継ぎでない物）を開いている間は、選んでいる AI・作業フォルダの「/」の一覧を頼む（サーバー）
            if let Some(f) = ui.new_session.as_ref().filter(|f| f.from.is_none() && f.pc_id == p.st.id) {
                if let Some(kind) = pc::kind_of_ai(&f.ai) {
                    p.st.want_new_slash(&kind, &f.folder, now, &mut v);
                }
            }
            p.st.tick(now, &mut v);
            fx.extend(v.into_iter().map(|e| (i, e)));
        }
        // 3.5. ファイルの送りを少し進める
        fx.extend(self.tick_uploads(ui, now));
        // 3.6. 画面共有: この回に欄を描いた PC だけ映して、ほかはやめる
        let watched = ui.take_screen_watch();
        let mut ops = ui.take_screen_ops();
        let mut screen_wake: Option<Duration> = None;
        let mut direct = screen::Direct::default();
        for (i, p) in self.pcs.iter_mut().enumerate() {
            let want = watched.get(&p.st.id);
            let ready = screen::state_of(&p.st, self.own_id.as_deref() == Some(p.st.id.as_str())) == m::ScreenState::Ready;
            let mut v = Vec::new();
            // 隠している間に描かれるのは別のウィンドウだけ
            let shown = !self.hidden || self.screen_window.as_deref() == Some(p.st.id.as_str());
            let mut want_now = want.filter(|_| ready && !locked && shown);
            // 映し始める前: Tailscale の道で網内の道が届くなら、先に乗り換える（暇の条件は `allow_moves` と同じ）
            let mut holding = false;
            match &p.link {
                _ if want_now.is_none() => p.near_hold = None,
                Some(link) if !p.screen.viewing() => {
                    let until = *p.near_hold.get_or_insert_with(|| {
                        if link.tailscale() && free_to_move(p.upload.is_some(), &p.st, self.term.as_ref(), ui) {
                            link.move_now();
                            now + NEAR_HOLD
                        } else {
                            now
                        }
                    });
                    holding = now < until && (link.hurrying() || p.st.moving());
                }
                _ => {}
            }
            if holding {
                want_now = None;
            }
            let mut next = p.screen.step(want_now, &p.st, now, &mut v);
            if holding {
                next = Some(Duration::from_millis(30));
            }
            // 操作の行は、この PC の分だけを関所（`operate`）へ
            let mine = ops.remove(&p.st.id).unwrap_or_default();
            next = [next, p.screen.operate(mine, want_now, &p.st, now, &mut v)].into_iter().flatten().min();
            direct.pick(i, &p.st.id, &mut p.screen);
            // ロックが解けたのに気づけるよう、欄が出ている間は回し続ける
            if want.is_some() && ready && locked {
                next = Some(Duration::from_secs(1));
            }
            screen_wake = [screen_wake, next].into_iter().flatten().min();
            fx.extend(v.into_iter().map(|e| (i, e)));
        }
        // 4. 頼まれた事を実行（直接入力は、やめる時は行の前に離し、始める時は `rawkeys 1` の行の後にする）
        let raw = ui.raw_keys();
        direct.before(raw.as_deref());
        changed |= self.run(fx, ui, now);
        direct.after(raw.as_deref(), |i| self.pcs.get(i).and_then(|p| p.link.as_ref()).map(Link::sender));
        // 4.5. 登録の削除（設定画面の「登録を削除」）。**頼みの実行（添字で PC を引く）が済んでから外す**＝同じ回に外しても添字がずれない
        for id in ui.take_pc_removals() {
            changed = true;
            self.remove_pc(&id, ui, now);
        }

        // 4.6. 並んだ文（後で送る）が変わっていたら保存
        self.sync_queue(ui, now);
        self.allow_moves(ui, &watched);

        // 5. 画面の形
        self.rebuild(model, ui, now_ms, now);

        // 帯: 成功は数秒で消す
        let mut repaint_after = None;
        if let Some((text, ok, at)) = self.band.clone() {
            if ok {
                let left = BAND_OK_FOR.saturating_sub(now.duration_since(at));
                if left.is_zero() {
                    if ui.notice.as_deref() == Some(text.as_str()) {
                        ui.notice = None;
                        changed = true;
                    }
                    self.band = None;
                } else {
                    repaint_after = Some(left);
                }
            }
        }
        if let Some(d) = screen_wake {
            repaint_after = Some(repaint_after.map_or(d, |x| x.min(d)));
        }
        if arrow_moved {
            repaint_after = Some(repaint_after.map_or(CURSOR_EVERY, |x| x.min(CURSOR_EVERY)));
        }
        // ファイルを送っている間は細かく回す（進みの表示・次の小分け）
        if self.uploading() {
            repaint_after = Some(repaint_after.map_or(UPLOAD_TICK, |x: Duration| x.min(UPLOAD_TICK)));
        }
        // 後で送る・答えの時間切れ・つなぎ直しの表示・使用量の聞き直しは、画面が何も受けなくても見回りが要る（隠している間は主の接続が残る PC だけ）
        for p in &self.pcs {
            if self.hidden && p.link.is_none() {
                continue;
            }
            if let Some(d) = p.st.wake_after(now) {
                repaint_after = Some(repaint_after.map_or(d, |x| x.min(d)));
            }
        }
        Pump { changed, repaint_after }
    }

    /// Tailscale の道の PC が暇なら、網内の道へ乗り換えてよいと言う。覚えた網内の住所が変わっていれば書く。
    fn allow_moves(&mut self, ui: &UiState, watched: &HashMap<String, m::ScreenWatch>) {
        let now = Instant::now();
        let mut changed = false;
        for p in &mut self.pcs {
            let Some(link) = &p.link else { continue };
            let memo = link.proven_lan();
            if p.cfg.prefer != memo {
                p.cfg.prefer = memo; // 次につなぎ直す時（ウィンドウを戻した等）も先に試す・届かなくなった覚えは消える
                changed = true;
            }
            // 映していない（映し始めを待っている間は含める）・ほかの用も無い（映していなければ押している物も無い）
            let idle = !p.screen.viewing()
                && (!watched.contains_key(&p.st.id) || p.near_hold.is_some_and(|until| now < until))
                && free_to_move(p.upload.is_some(), &p.st, self.term.as_ref(), ui);
            link.allow_move(idle);
        }
        if let (true, Some(path)) = (changed, &self.near_path) {
            let near: std::collections::BTreeMap<_, _> = self.pcs.iter().filter_map(|p| p.cfg.prefer.clone().map(|a| (p.st.id.clone(), a))).collect();
            save_near(path, &near);
        }
    }

    /// 頼まれた事（命令・帯・会話を選ぶ）を実行する。画面に出す物が変わったら true。
    fn run(&mut self, fx: Vec<(usize, Effect)>, ui: &mut UiState, now: Instant) -> bool {
        let mut changed = false;
        // 渡せなかった命令があった・そのうち新しい会話の文を残した（帯は全部の頼みの後に出す＝「始めています」等に上書きされない）
        let (mut not_sent, mut kept) = (false, false);
        let mut fx = std::collections::VecDeque::from(fx);
        while let Some((i, e)) = fx.pop_front() {
            match e {
                Effect::Send(cmd) => {
                    let sent = self.pcs.get(i).and_then(|p| p.link.as_ref()).is_some_and(|l| l.send(&cmd));
                    if !sent {
                        // 状態は送れた前提で先へ進んでいる（許可の答えのカード等）＝戻す
                        let back = self.pcs.get_mut(i).map(|p| p.st.send_failed(&cmd)).unwrap_or_default();
                        kept |= back.iter().any(|e| matches!(e, Effect::KeepNew { .. }));
                        fx.extend(back.into_iter().map(|e| (i, e)));
                        not_sent = true;
                        changed = true;
                    }
                }
                Effect::Band(b) => {
                    self.set_band(ui, b, now);
                    changed = true;
                }
                Effect::Select(lid) => {
                    ui.select(lid);
                    changed = true;
                }
                Effect::Restore { session, text } => {
                    ui.restore_draft(&session, text);
                    changed = true;
                }
                Effect::KeepNew { from, text } => {
                    ui.keep_new_text(from.as_deref(), text);
                    changed = true;
                }
                Effect::StopAsk { session, id, text } => {
                    ui.ask_stop_send(&session, id, &text);
                    changed = true;
                }
                Effect::Mkdir { ok, path, text } => {
                    if let Some(p) = self.pcs.get(i) {
                        ui.mkdir_done(&p.st.id, ok, path, text);
                    }
                    changed = true;
                }
                Effect::ObjFile { kind: crate::model::ObjKind::Preview, name, bytes, .. } => {
                    let (text, ok) = self.previews.open(&name, &bytes);
                    self.set_band(ui, Band { text, ok }, now);
                    changed = true;
                }
                Effect::ObjFile { session, oid, kind, name, bytes, after } => {
                    let (text, ok, saved_path) = self.obj_files.run_with_path(kind, &name, &bytes, after);
                    if ok && after == objs::ObjAfter::Save {
                        if let Some(path) = saved_path {
                            ui.obj_saved.insert((session, oid), path);
                        }
                    }
                    self.set_band(ui, Band { text, ok }, now);
                    changed = true;
                }
            }
        }
        if not_sent {
            let tail = if kept { tr("pc.text_kept") } else { "" };
            self.set_band(ui, Band { text: format!("{}{tail}", tr("act.not_sent")), ok: false }, now);
        }
        changed
    }

    fn set_band(&mut self, ui: &mut UiState, b: Band, now: Instant) {
        ui.notice = Some(b.text.clone());
        ui.notice_fail_for = (!b.ok).then(|| b.text.clone());
        ui.notice_shown = None; // 同じ字でも出し直す
        self.band = Some((b.text, b.ok, now));
    }

    fn pc_of(&self, lid: &str) -> Option<usize> {
        self.pcs.iter().position(|p| p.st.owns(lid))
    }

    /// 画面の頼み → 命令。
    fn handle(&mut self, a: Action, now: Instant) -> Vec<(usize, Effect)> {
        let tag = |i: usize, v: Vec<Effect>| v.into_iter().map(|e| (i, e)).collect::<Vec<_>>();
        let lost = || vec![(0, pc::band(tr("att.chat_pc_unknown"), false))];
        match a {
            Action::Send { session, text } => {
                let fx = match self.pc_of(&session) {
                    Some(i) => tag(i, self.pcs[i].st.act_send(&session, &text, false, now)),
                    None => lost(),
                };
                give_back(fx, session, text)
            }
            Action::SendLater { session, text } => {
                let fx = match self.pc_of(&session) {
                    Some(i) => tag(i, self.pcs[i].st.act_send(&session, &text, true, now)),
                    None => lost(),
                };
                give_back(fx, session, text)
            }
            Action::QueueRemove { session, index, text } => match self.pc_of(&session) {
                Some(i) => tag(i, self.pcs[i].st.act_queue_remove(&session, index, &text)),
                None => lost(),
            },
            Action::QueueMove { session, from, to, text } => match self.pc_of(&session) {
                Some(i) => tag(i, self.pcs[i].st.act_queue_move(&session, from, to, &text)),
                None => lost(),
            },
            Action::QueueNow { session, index, text } => match self.pc_of(&session) {
                Some(i) => tag(i, self.pcs[i].st.act_queue_now(&session, index, &text, now)),
                None => lost(),
            },
            Action::SrvQueueCancel { session, id, edit } => match self.pc_of(&session) {
                Some(i) => tag(i, self.pcs[i].st.act_srvq(&session, &id, words::SrvAsk::Del, edit)),
                None => lost(),
            },
            Action::SrvQueueNow { session, id } => match self.pc_of(&session) {
                Some(i) => tag(i, self.pcs[i].st.act_srvq(&session, &id, words::SrvAsk::Now, false)),
                None => lost(),
            },
            Action::SrvQueueGo { session, id } => match self.pc_of(&session) {
                Some(i) => tag(i, self.pcs[i].st.act_srvq(&session, &id, words::SrvAsk::Go, false)),
                None => lost(),
            },
            Action::SrvQueueClose { session } => match self.pc_of(&session) {
                Some(i) => tag(i, self.pcs[i].st.act_srvq_close(&session)),
                None => lost(),
            },
            Action::SrvQueueStop { session, id } => match self.pc_of(&session) {
                Some(i) => tag(i, self.pcs[i].st.act_srvq(&session, &id, words::SrvAsk::Stop, false)),
                None => lost(),
            },
            Action::Stop { session } => match self.pc_of(&session) {
                Some(i) => tag(i, self.pcs[i].st.act_stop(&session)),
                None => lost(),
            },
            Action::SetModel { session, model, effort } => match self.pc_of(&session) {
                Some(i) => tag(i, self.pcs[i].st.act_set_model(&session, model.as_deref(), effort.as_deref())),
                None => lost(),
            },
            Action::SetPerm { session, perm } => match self.pc_of(&session) {
                Some(i) => tag(i, self.pcs[i].st.act_set_perm(&session, perm)),
                None => lost(),
            },
            Action::SetAlias { session, alias } => match self.pc_of(&session) {
                Some(i) => tag(i, self.pcs[i].st.act_set_alias(&session, alias.as_deref())),
                None => lost(),
            },
            Action::SetKeepalive { session, on } => match self.pc_of(&session) {
                Some(i) => tag(i, self.pcs[i].st.act_set_keepalive(&session, on)),
                None => lost(),
            },
            Action::More { session } => match self.pc_of(&session) {
                Some(i) => tag(i, self.pcs[i].st.act_more(&session, now)),
                None => lost(),
            },
            // カードに打った一言（断る訳・直し方・「その他」）は、答えを送れなかった時に入力欄へ戻す
            Action::Perm { session, card_id, answer, mark } => {
                let fx = match self.pc_of(&session) {
                    Some(i) if self.pcs[i].st.question_changed(&session, &card_id, mark, false) => tag(i, pc::content_changed()),
                    Some(i) => tag(i, self.pcs[i].st.act_perm(&session, &card_id, &answer)),
                    None => lost(),
                };
                let typed = match answer {
                    m::PermAnswer::Deny(why) => why,
                    _ => String::new(),
                };
                give_back(fx, session, typed)
            }
            Action::Ask { session, card_id, answers, mark } => {
                let fx = match self.pc_of(&session) {
                    Some(i) if self.pcs[i].st.reply_changed(&card_id, mark) => tag(i, pc::content_changed()),
                    Some(i) => tag(i, self.pcs[i].st.act_ask(&session, &card_id, &answers)),
                    None => lost(),
                };
                let typed: Vec<String> = answers.into_iter().filter_map(|a| a.other).collect();
                give_back(fx, session, typed.join("\n"))
            }
            Action::Plan { session, card_id, answer, mark } => {
                let fx = match self.pc_of(&session) {
                    Some(i) if self.pcs[i].st.question_changed(&session, &card_id, mark, true) => tag(i, pc::content_changed()),
                    Some(i) => tag(i, self.pcs[i].st.act_plan(&session, &card_id, &answer)),
                    None => lost(),
                };
                let typed = match answer {
                    m::PlanAnswer::Revise(note) => note,
                    m::PlanAnswer::Approve => String::new(),
                };
                give_back(fx, session, typed)
            }
            Action::Reply { session, card_id, text, mark } => match self.pc_of(&session) {
                Some(i) if self.pcs[i].st.reply_changed(&card_id, mark) => tag(i, pc::content_changed()),
                Some(i) => tag(i, self.pcs[i].st.act_reply(&session, &card_id, &text, now)),
                None => lost(),
            },
            Action::ObjFetch { session, oid } => match self.pc_of(&session) {
                Some(i) => tag(i, self.pcs[i].st.act_obj(&session, &oid, None, now)),
                None => lost(),
            },
            Action::ObjOpen { session, oid } => match self.pc_of(&session) {
                Some(i) => tag(i, self.pcs[i].st.act_obj(&session, &oid, Some(objs::ObjAfter::Open), now)),
                None => lost(),
            },
            Action::ObjSave { session, oid } => match self.pc_of(&session) {
                Some(i) => tag(i, self.pcs[i].st.act_obj(&session, &oid, Some(objs::ObjAfter::Save), now)),
                None => lost(),
            },
            Action::ObjReveal { path } => {
                let b = match objs::reveal_in_folder(&path) {
                    Ok(()) => pc::band(tf("obj.folder_opened", &[("path", &path.display().to_string())]), true),
                    Err(e) => pc::band(tf("obj.folder_open_fail", &[("e", &e)]), false),
                };
                vec![(0, b)]
            }
            // ファイルを付けた物は `pump` が `start_new_upload`（attach.rs）へ回す＝ここへ来るのは付けていない物
            Action::NewSession { pc, ai, folder, model, effort, permission, orchestra, text, .. } => {
                let req = NewReq { ai, folder, model, effort, permission, orchestra, text };
                let typed = req.text.clone();
                let (i, fx) = match self.pcs.iter().position(|p| p.st.id == pc) {
                    Some(i) => (i, self.pcs[i].st.act_new(&req, now)),
                    None => (0, vec![pc::band(tr("att.pc_down"), false)]),
                };
                tag(i, pc::keep_new(fx, None, &typed))
            }
            // 転送: 送り元の会話の PC のサーバーへ（送り先が別の PC の会話なら `act_forward` が断る）
            Action::Forward { from, to, text } => match self.pc_of(&from) {
                Some(i) => tag(i, self.pcs[i].st.act_forward(&from, &to, &text)),
                None => lost(),
            },
            Action::MakeFolder { pc, parent, name } => match self.pcs.iter().position(|p| p.st.id == pc) {
                Some(i) => tag(i, self.pcs[i].st.act_mkdir(parent.as_deref(), &name, now)),
                None => vec![(0, pc::band(tr("att.pc_down"), false))],
            },
            Action::Handoff { from_session, draft, text } => {
                // 引き継ぎ書（元の会話の題・最後の依頼・AI の最後の文・足す一言）を最初の文にして始める
                let (title, blocks) = match self.pc_of(&from_session) {
                    Some(i) => {
                        let st = &self.pcs[i].st;
                        (st.session_title(&from_session).unwrap_or("").to_owned(), st.convs.get(&from_session).map(|c| c.blocks.clone()).unwrap_or_default())
                    }
                    None => (String::new(), vec![]),
                };
                let doc = conv::handoff_text(&title, &blocks, &text);
                let req = NewReq { ai: draft.ai, folder: draft.folder, model: draft.model, effort: draft.effort, permission: draft.permission, orchestra: m::Orchestra::None, text: doc };
                match self.pcs.iter().position(|p| p.st.id == draft.pc_id) {
                    Some(i) => {
                        let fx = self.pcs[i].st.act_new(&req, now);
                        let started = fx.iter().any(|e| matches!(e, Effect::Send(_)));
                        if let Some(w) = self.pcs[i].st.new_wait.as_mut().filter(|_| started) {
                            // 引き継ぎの呼び名は、始めた会話の番号が分かった時に付ける（`on_newed`）
                            w.alias = draft.alias.filter(|a| !a.trim().is_empty());
                            // 始まらなかった時に残すのは、引き継ぎ書ではなく足した一言
                            (w.typed, w.from) = (text.clone(), Some(from_session.clone()));
                        }
                        tag(i, pc::keep_new(fx, Some(&from_session), &text))
                    }
                    None => tag(0, pc::keep_new(vec![pc::band(tr("att.pc_down"), false)], Some(&from_session), &text)),
                }
            }
            Action::OpenOnPc { session, .. } => match self.pc_of(&session) {
                Some(i) => tag(i, self.pcs[i].st.act_front(&session, now)),
                None => lost(),
            },
            Action::OpenTerminal { session, .. } => match self.pc_of(&session) {
                Some(i) => tag(i, self.pcs[i].st.act_topen(&session, now)),
                None => lost(),
            },
            // ファイルを付ける頼みは `pump` が `start_upload`（attach.rs）へ回す
            Action::SendFiles { .. } => vec![],
            // 手で分けるプロジェクト（caps `proj`）: PC ごとに持つ＝頼みの PC（会話の PC・登録の id）のサーバーへ
            Action::ProjNew { pc_id, name, session } => match self.pcs.iter().position(|p| p.st.id == pc_id) {
                Some(i) => tag(i, self.pcs[i].st.act_proj_new(&name, session.as_deref())),
                None => vec![(0, pc::band(tr("att.pc_down"), false))],
            },
            Action::ProjRename { pc_id, id, name } => match self.pcs.iter().position(|p| p.st.id == pc_id) {
                Some(i) => tag(i, self.pcs[i].st.act_proj_rename(&id, &name)),
                None => vec![(0, pc::band(tr("att.pc_down"), false))],
            },
            Action::ProjShift { pc_id, id, up } => match self.pcs.iter().position(|p| p.st.id == pc_id) {
                Some(i) => tag(i, self.pcs[i].st.act_proj_shift(&id, up)),
                None => vec![(0, pc::band(tr("att.pc_down"), false))],
            },
            Action::ProjOrder { pc_id, ver, ids } => match self.pcs.iter().position(|p| p.st.id == pc_id) {
                Some(i) => tag(i, self.pcs[i].st.act_proj_order(ver, &ids)),
                None => vec![(0, pc::band(tr("att.pc_down"), false))],
            },
            Action::ProjDelete { pc_id, id } => match self.pcs.iter().position(|p| p.st.id == pc_id) {
                Some(i) => tag(i, self.pcs[i].st.act_proj_delete(&id)),
                None => vec![(0, pc::band(tr("att.pc_down"), false))],
            },
            Action::ProjMove { session, to } => match self.pc_of(&session) {
                Some(i) => tag(i, self.pcs[i].st.act_proj_move(&session, to.as_deref())),
                None => lost(),
            },
            Action::ProjPin { session, on } => match self.pc_of(&session) {
                Some(i) => tag(i, self.pcs[i].st.act_proj_pin(&session, on)),
                None => lost(),
            },
            Action::ProjMoveTo { session, name } => match self.pc_of(&session) {
                Some(i) => tag(i, self.pcs[i].st.act_proj_moveto(&session, &name)),
                None => lost(),
            },
            // 会話のアーカイブ（caps `arch`）: 会話の PC・登録の id のサーバーへ
            Action::ArchSet { session, on } => match self.pc_of(&session) {
                Some(i) => tag(i, self.pcs[i].st.act_arch(&session, on)),
                None => lost(),
            },
            Action::ArchRestoreProj { pc_id, name } => match self.pcs.iter().position(|p| p.st.id == pc_id) {
                Some(i) => tag(i, self.pcs[i].st.act_arch_restore_proj(name.as_deref())),
                None => vec![(0, pc::band(tr("att.pc_down"), false))],
            },
            Action::ProjDeleteAll { pc_id, id, ver } => match self.pcs.iter().position(|p| p.st.id == pc_id) {
                Some(i) => tag(i, self.pcs[i].st.act_proj_delall(&id, ver)),
                None => vec![(0, pc::band(tr("att.pc_down"), false))],
            },
            a @ (Action::TermOpen { .. } | Action::TermInput { .. } | Action::TermKeys { .. } | Action::TermCtrlC { .. } | Action::TermClose { .. } | Action::TermResize { .. }) => self.term_action(a),
        }
    }

    /// PC のターミナルの頼み（開く・打つ・Ctrl+C・閉じる・大きさ）。開くと前のターミナルは閉じる（一度に 1 つ）。
    fn term_action(&mut self, a: Action) -> Vec<(usize, Effect)> {
        let pc_id = match &a {
            Action::TermOpen { pc_id, .. }
            | Action::TermInput { pc_id, .. }
            | Action::TermKeys { pc_id, .. }
            | Action::TermCtrlC { pc_id }
            | Action::TermClose { pc_id }
            | Action::TermResize { pc_id, .. } => pc_id.clone(),
            _ => return vec![],
        };
        let mut fx = Vec::new();
        // 閉じる・替える: 今のターミナルを閉じる（別の PC へ開き直す時も先に閉じる）
        if matches!(a, Action::TermOpen { .. } | Action::TermClose { .. }) {
            if let Some(mut t) = self.term.take() {
                if let Some(i) = self.pcs.iter().position(|p| p.st.id == t.pc_id) {
                    let mut v = Vec::new();
                    t.close(&self.pcs[i].st, &mut v);
                    fx.extend(v.into_iter().map(|e| (i, e)));
                }
            }
        }
        let Some(i) = self.pcs.iter().position(|p| p.st.id == pc_id) else {
            // 開くのを頼んだ後に PC が消えていた＝画面に閉じた形を出す（「開いています…」のまま待たせない）
            if let Action::TermOpen { cols, rows, .. } = a {
                self.term_seq = if self.term_seq >= 999_999_999 { 1 } else { self.term_seq + 1 };
                self.term = Some(term::TermSess::gone(&pc_id, self.term_seq, cols, rows));
                return fx;
            }
            return if matches!(a, Action::TermClose { .. } | Action::TermResize { .. }) { fx } else { vec![(0, pc::band(tr("att.pc_down"), false))] };
        };
        let mut v = Vec::new();
        match a {
            Action::TermOpen { cols, rows, conv, .. } => {
                self.term_seq = if self.term_seq >= 999_999_999 { 1 } else { self.term_seq + 1 };
                self.term = Some(term::TermSess::open(&self.pcs[i].st, self.term_seq, conv.as_deref(), cols, rows, &mut v));
            }
            Action::TermInput { text, .. } => match self.term.as_mut().filter(|t| t.pc_id == pc_id) {
                Some(t) => t.input(&self.pcs[i].st, &text, &mut v),
                None => v.push(pc::band(tr("term.closed_hint"), false)),
            },
            Action::TermKeys { text, .. } => match self.term.as_mut().filter(|t| t.pc_id == pc_id) {
                Some(t) => t.keys(&self.pcs[i].st, &text, &mut v),
                None => v.push(pc::band(tr("term.closed_hint"), false)),
            },
            Action::TermCtrlC { .. } => {
                if let Some(t) = self.term.as_mut().filter(|t| t.pc_id == pc_id) {
                    t.ctrl_c(&self.pcs[i].st, &mut v);
                }
            }
            Action::TermResize { cols, rows, .. } => {
                if let Some(t) = self.term.as_mut().filter(|t| t.pc_id == pc_id) {
                    t.resize(&self.pcs[i].st, cols, rows, &mut v);
                }
            }
            _ => {}
        }
        fx.extend(v.into_iter().map(|e| (i, e)));
        fx
    }

    // ------------------------------------------------------------ 画面の形

    fn rebuild(&mut self, model: &mut Model, ui: &UiState, now_ms: i64, now: Instant) {
        model.now_ms = now_ms;
        model.pcs = self.pcs.iter().map(|p| p.st.pc(now)).collect();
        model.screens = self.pcs.iter().map(|p| {
            let mut share = p.screen.share(screen::state_of(&p.st, self.own_id.as_deref() == Some(p.st.id.as_str())), &p.st, now);
            share.tailscale = p.st.is_up() && p.link.as_ref().is_some_and(Link::tailscale);
            (p.st.id.clone(), share)
        }).collect();
        model.listed_pcs = self.pcs.iter().filter(|p| p.st.listed).map(|p| p.st.id.clone()).collect();
        let any_dirty = std::mem::take(&mut self.rebuild_all) || self.pcs.iter().any(|p| p.st.dirty || p.st.convs.values().any(|c| c.dirty));
        if any_dirty {
            let mut sessions: Vec<m::Session> = self.pcs.iter().flat_map(|p| p.st.model_sessions()).collect();
            sessions.sort_by_key(|s| std::cmp::Reverse(s.last_ms));
            model.sessions = sessions;
            // 手で分けるプロジェクト（サーバーが proj を言う PC だけ・全部を受けた後）
            model.projects = self.pcs.iter().filter_map(|p| Some((p.st.id.clone(), p.st.proj_view()?))).collect();
            // 会話のアーカイブ（サーバーが arch を言う PC だけ・全部を受けた後）
            model.archive = self.pcs.iter().filter_map(|p| Some((p.st.id.clone(), p.st.arch_view()?))).collect();
            for p in &mut self.pcs {
                let todo: Vec<String> = p.st.convs.iter().filter(|(l, c)| c.dirty || !model.details.contains_key(*l)).map(|(l, _)| l.clone()).collect();
                for lid in todo {
                    match p.st.detail(&lid, now_ms) {
                        Some(d) => {
                            model.details.insert(lid.clone(), d);
                        }
                        None => {
                            model.details.remove(&lid);
                        }
                    }
                    if let Some(c) = p.st.convs.get_mut(&lid) {
                        c.dirty = false;
                    }
                }
                p.st.dirty = false;
            }
            let alive: HashSet<&String> = self.pcs.iter().flat_map(|p| p.st.convs.keys()).collect();
            model.details.retain(|k, _| alive.contains(k));
            model.accounts = self.accounts();
            model.pc_usage = self.pc_usage();
            model.ai_caps = self.ai_caps();
            model.new_session = self.new_options();
        }
        // 古いサーバー（caps に mwatch が無い）は追える会話が1接続に1つ＝画面は、その PC の会話を並べた枠のうちフォーカスの枠だけが新しくなると知らせる
        model.one_watch_pcs = self.pcs.iter().filter(|p| p.st.caps.is_some() && !p.st.mwatch()).map(|p| p.st.id.clone()).collect();
        // 切れた後も消えない値で決める（`caps` は切れると無くなる・`side` は次につなぐまで残る）
        model.no_ctx_pcs = self.pcs.iter().filter(|p| p.st.ever_up && !p.st.side).map(|p| p.st.id.clone()).collect();
        model.app_ids = self.pcs.iter().flat_map(|p| p.st.app_session_ids()).collect();
        // 転送（caps xfwd）: 言う PC ごとの、受けられる会話（会話どうしの転送は同じ PC の中だけ）
        model.fwd_targets = self.pcs.iter().filter_map(|p| Some((p.st.id.clone(), p.st.fwd_targets()?))).collect();
        model.caps = self.caps(ui.selected());
        // 分割表示: 枠に開いている会話ごとに、その会話の旗を出す（枠の入力欄・カードは自分の会話の旗で描く＝フォーカスの枠の旗に引きずられない）
        model.pane_caps = ui.open_sessions().into_iter().map(|l| { let c = self.caps(Some(&l)); (l, c) }).collect(); // 本体の枠と、外へ出したウィンドウの会話
        // PC のターミナル: 使える PC（つながっていて caps に term2）と、開いているターミナルの字（変わった時だけ作り直す）
        model.term_pcs = self.pcs.iter().filter(|p| p.st.is_up() && p.st.caps.as_ref().is_some_and(|c| c.can_term2())).map(|p| p.st.id.clone()).collect();
        model.term_conv_pcs = self.pcs.iter().filter(|p| p.st.is_up() && p.st.caps.as_ref().is_some_and(|c| c.can_tconv())).map(|p| p.st.id.clone()).collect();
        match self.term.as_mut() {
            Some(t) if t.dirty || model.term.is_none() => {
                t.dirty = false;
                model.term = Some(t.view());
            }
            Some(_) => {}
            None => model.term = None,
        }
    }

    fn accounts(&self) -> Vec<m::AccountUsage> {
        merge_accounts(self.pcs.iter().flat_map(|p| p.st.accounts())).iter().map(|(n, u)| account_of(n, u)).collect()
    }

    /// PC ごとの使用量（ステータスバー用）。枠の名前・順はサーバーが返したまま（`accounts` のように5時間・週へ寄せない）。
    fn pc_usage(&self) -> HashMap<String, Vec<m::PcUsage>> {
        self.pcs.iter().map(|p| (p.st.id.clone(), p.st.accounts().iter().map(|(n, u)| pc_usage_of(n, u)).collect())).collect()
    }

    /// PC ごとの「種類ごとのできる事の表」（表が来ていない PC は入れない＝古いサーバーは今までの決め打ちで描く）。
    fn ai_caps(&self) -> HashMap<String, m::AiCaps> {
        self.pcs.iter().filter(|p| !p.st.ai_caps.is_empty()).map(|p| (p.st.id.clone(), p.st.ai_caps.clone())).collect()
    }

    fn new_options(&self) -> m::NewSessionOptions {
        let mut o = m::NewSessionOptions::default();
        for p in &self.pcs {
            let one = p.st.new_options();
            o.folders.extend(one.folders);
            for x in one.models {
                if !o.models.iter().any(|y| y.ai == x.ai && y.name == x.name) {
                    o.models.push(x);
                }
            }
            for x in one.permissions {
                if !o.permissions.contains(&x) {
                    o.permissions.push(x);
                }
            }
            // AI ごとの権限（PC をまたいで足し合わせる・並びは先に見つけた順）
            for (ai, modes) in one.ai_permissions {
                match o.ai_permissions.iter_mut().find(|(a, _)| *a == ai) {
                    Some((_, have)) => {
                        for x in modes {
                            if !have.contains(&x) {
                                have.push(x);
                            }
                        }
                    }
                    None => o.ai_permissions.push((ai, modes)),
                }
            }
            o.boost_pcs.extend(one.boost_pcs);
            o.orchestras.extend(one.orchestras);
            o.slash_pcs.extend(one.slash_pcs);
            o.no_new_slash.extend(one.no_new_slash);
            o.files_pcs.extend(one.files_pcs);
            o.mkdir_pcs.extend(one.mkdir_pcs);
            o.slash.extend(one.slash);
        }
        if o.permissions.is_empty() {
            o.permissions.push(m::PermissionMode::AskEach);
        }
        // 並びは 計画・毎回聞く・自動（PC をまたいで足した後も）
        o.permissions.sort_by_key(|p| p.order());
        for (_, modes) in &mut o.ai_permissions {
            modes.sort_by_key(|p| p.order());
        }
        o
    }

    /// できる事の旗。打つ・答えるは今見ている会話の PC の能力・新しい会話は動いている PC のどれかが出来れば。サーバーが言わない能力は false。
    fn caps(&self, selected: Option<&str>) -> m::Caps {
        let of = |p: &PcConn| {
            p.st.caps.as_ref().filter(|_| p.st.is_up()).map(|c| m::Caps { can_send: c.can_say(), can_answer: c.can_cli() || c.can_reply() || c.can_choose(), can_handoff: c.can_cli(), can_files: c.can_files(), can_meta: c.can_smeta(), can_cli_all: c.can_cli_all_sel(), cli_read_only: false, send_closed_by_can: false })
        };
        let all: Vec<m::Caps> = self.pcs.iter().filter_map(of).collect();
        let any = |f: fn(&m::Caps) -> bool| all.iter().any(f);
        // 選んだ会話の PC が落ちている間は、打てない・答えられない（ほかの PC が生きていても、その PC へは届かない）
        let owner = selected.and_then(|l| self.pcs.iter().find(|p| p.st.owns(l)));
        match owner {
            Some(p) => match of(p) {
                Some(c) => {
                    // CLI の会話で待機中でない（印 b が無い）間は打てない＝入力欄を出さない（サーバー）
                    let ro = selected.is_some_and(|l| p.st.cli_read_only(l));
                    // 印 b の CLI の会話の 📎 は、サーバーが以前の `clisay2` を言う時だけ（言わないサーバーは文だけ）
                    let files = c.can_files && selected.is_none_or(|l| !p.st.cli_say_shown(l) || p.st.cli_say_shown2(l));
                    // サーバーがカードの `can` を言っている会話は、`send`・`files` も要る（印と食い違えば厳しい方・言わないサーバー・まだ来ていないカードは今まで通り）
                    let files = files && selected.is_none_or(|l| p.st.can_allows(l, |x| x.files));
                    // 預かりのカード（印 b が一時的に外れている）は `send` を見ない＝今まで通り入力欄を出して預かる
                    let send = selected.is_none_or(|l| p.st.cli_held_target(l) || p.st.can_allows(l, |x| x.send));
                    m::Caps { can_send: c.can_send && !ro && send, cli_read_only: ro, send_closed_by_can: c.can_send && !ro && !send, can_files: files, can_handoff: any(|c| c.can_handoff), can_meta: any(|c| c.can_meta), can_cli_all: any(|c| c.can_cli_all), ..c }
                }
                None => m::Caps { can_send: false, can_answer: false, can_handoff: any(|c| c.can_handoff), can_files: false, can_meta: any(|c| c.can_meta), can_cli_all: any(|c| c.can_cli_all), cli_read_only: false, send_closed_by_can: false },
            },
            None => m::Caps { can_send: any(|c| c.can_send), can_answer: any(|c| c.can_answer), can_handoff: any(|c| c.can_handoff), can_files: any(|c| c.can_files), can_meta: any(|c| c.can_meta), can_cli_all: any(|c| c.can_cli_all), cli_read_only: false, send_closed_by_can: false },
        }
    }
}

/// 打った文を送る頼みの結果 `fx` に失敗の帯がある＝欄から消えた文 `typed` を入力欄へ戻す頼みを足す。
fn give_back(mut fx: Vec<(usize, Effect)>, session: String, typed: String) -> Vec<(usize, Effect)> {
    if !typed.trim().is_empty() && fx.iter().any(|(_, e)| matches!(e, Effect::Band(Band { ok: false, .. }))) {
        fx.push((0, Effect::Restore { session, text: typed }));
    }
    fx
}

/// 枠に開いている会話（最近フォーカスを当てた順）から、ある PC の分を取り出す（順は保つ）。
/// サーバーが `mwatch` を言えば全部を追う（`watchset`）・言わない古いサーバーは先頭の 1 つだけ追う（`watch`・ほかは会話の控えを捨てない印＝`PcState::set_shown`）。
fn split_watch(shown: &[String], owns: impl Fn(&str) -> bool) -> Vec<String> {
    shown.iter().filter(|l| owns(l)).cloned().collect()
}

/// サーバーの使用量1つを、枠の名前・順そのままの形にする。
fn pc_usage_of(name: &str, u: &proto::Usage) -> m::PcUsage {
    m::PcUsage { name: name.to_owned(), wins: u.wins.iter().map(|w| m::UsageWin { label: w.label.clone(), percent: w.pct as f32, resets_ms: w.reset.map(|r| r as i64) }).collect() }
}

/// 全 PC の使用量の群を AI ごとに 1 つへまとめる（同じ名前は読んだ時刻が新しい方）。
/// 配布サーバー（配布サーバー）が 3 AI の枠を Claude の群に混ぜて送る形は、持ち主ごとに分けて取り込む（他 AI の 5 時間を Claude に入れない）。
/// 自分の群（混ざっていない群）が先・混ざった群から分けた部分は、その持ち主の自分の群が無い時だけ使う
/// （下のバーの usage_groups_of・スマホの usageGroup と同じ決め＝配布サーバーの古い値が PC 自身の群を上書きしない）。
fn merge_accounts(items: impl IntoIterator<Item = (String, proto::Usage)>) -> Vec<(String, proto::Usage)> {
    fn keep_newest(list: &mut Vec<(String, proto::Usage)>, name: String, u: proto::Usage) {
        match list.iter_mut().find(|(n, _)| *n == name) {
            Some(b) if b.1.at >= u.at => {}
            Some(b) => b.1 = u,
            None => list.push((name, u)),
        }
    }
    let mut own: Vec<(String, proto::Usage)> = Vec::new();
    let mut borrowed: Vec<(String, proto::Usage)> = Vec::new();
    for (name, u) in items {
        let base = m::UsageOwner::of_name(&name);
        let mixed = base.is_some_and(|me| u.wins.iter().any(|w| m::UsageOwner::of_label(&w.label).is_some_and(|o| o != me)));
        if mixed {
            for o in m::UsageOwner::ALL {
                let wins: Vec<proto::Win> = u.wins.iter().filter(|w| m::UsageOwner::of_label(&w.label).or(base) == Some(o)).cloned().collect();
                if !wins.is_empty() {
                    keep_newest(&mut borrowed, o.name().to_owned(), proto::Usage { at: u.at, src: u.src, wins });
                }
            }
        } else {
            keep_newest(&mut own, name, u);
        }
    }
    for (n, u) in borrowed {
        if !own.iter().any(|(o, _)| *o == n) {
            own.push((n, u));
        }
    }
    own
}

fn account_of(name: &str, u: &proto::Usage) -> m::AccountUsage {
    let q = |w: &proto::Win| m::Quota { percent: w.pct as f32, resets_ms: w.reset.map(|r| r as i64) };
    let me = m::UsageOwner::of_name(name);
    let (mut five, mut week, mut others) = (None, None, Vec::new());
    for w in &u.wins {
        if me.is_some_and(|o| m::UsageOwner::of_label(&w.label).is_some_and(|wo| wo != o)) {
            continue;
        }
        match m::classify_usage_win(&w.label) {
            m::UsageSlot::FiveHour if five.is_none() => five = Some(q(w)),
            m::UsageSlot::Weekly if week.is_none() => week = Some(q(w)),
            _ => others.push((w.label.clone(), q(w))),
        }
    }
    // プランで枠は変わる（Ultra は5時間が無い・Max までは5時間がある）＝返ってきた枠だけを出す。
    // 5時間が無い時に、ほかの枠（Fable 等）を5時間・週の欄へ繰り上げない。
    m::AccountUsage { name: name.to_owned(), five_hour: five, week, others }
}

/// 画面の他に、接続を替えて困る用が無い: 答え待ちも送りも添付も無い・ターミナルを開いていない。
fn free_to_move(uploading: bool, st: &PcState, term: Option<&term::TermSess>, ui: &UiState) -> bool {
    !uploading && st.quiet() && !term.is_some_and(|t| t.pc_id == st.id && !t.closed()) && !ui.attach_waiting(|sid| st.owns(sid))
}

/// 網内の住所の覚えの置き場（登録の置き場の隣）。
fn near_path_of(store: &PcStore) -> std::path::PathBuf {
    store.path().with_file_name("near.json")
}

/// 読めない・形が違えば覚え無し（覚えは速くするための物・無くても登録の住所でつながる）。
fn load_near(path: &std::path::Path) -> std::collections::BTreeMap<String, String> {
    std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// 書けなくても動きは変わらない（次の起動で覚えが古いだけ）。
fn save_near(path: &std::path::Path, near: &std::collections::BTreeMap<String, String>) {
    let tmp = path.with_extension("json.tmp");
    if serde_json::to_vec(near).ok().is_some_and(|b| std::fs::write(&tmp, b).is_ok()) {
        let _ = std::fs::rename(&tmp, path);
    }
}

impl PcConn {
    /// 登録から作る（まだつながない）。
    fn of(s: PcSpec, now: Instant, decoder: &screen::Decoder) -> PcConn {
        PcConn {
            cfg: s.cfg,
            st: PcState::new(&s.id, &s.name, now),
            link: None,
            rx: None,
            watch: None,
            seen: Arc::new(Mutex::new(HashSet::new())),
            upload: None,
            screen: screen::ScreenSt::new(decoder.clone()),
            near_hold: None,
        }
    }

    fn start_main(&mut self, wake: &Arc<dyn Fn() + Send + Sync>) {
        let (tx, rx) = channel();
        let mut cfg = self.cfg.clone();
        cfg.notify = false;
        cfg.wake = Some(wake.clone());
        cfg.frames = Some(self.screen.new_link());
        cfg.cursor_wake = Some(self.screen.cursor_wake());
        self.link = Some(Link::start(cfg, tx));
        self.rx = Some(rx);
    }

    fn start_watch(&mut self, toaster: &Arc<dyn Toaster>) {
        let (tx, rx) = channel();
        let mut cfg = self.cfg.clone();
        cfg.notify = true;
        cfg.wake = None;
        notify::spawn_watcher(self.st.display_name().to_owned(), rx, toaster.clone(), self.seen.clone());
        self.watch = Some(Link::start(cfg, tx));
    }
}

#[cfg(test)]
mod tests {
    use super::notify::Recorder;
    use super::pc::tests::{LID, LID2, caps_all, msg, session};
    use super::*;
    use pc_core::link::State;
    use pc_core::proto::Msg;

    /// 本物のサーバーへはつながない（つなげない番号）PC。スレッドは起きるが、試験はスレッドの行を受けず、状態へ直に行を入れる。
    fn dead_spec(id: &str) -> PcSpec {
        PcSpec { id: id.to_owned(), name: id.to_owned(), cfg: LinkConfig::new("dev", [0u8; 32], [0u8; 32], vec!["127.0.0.1:1".to_owned()]) }
    }

    fn bridge(ids: &[&str]) -> Bridge {
        let mut b = Bridge::new(ids.iter().map(|i| dead_spec(i)).collect(), Arc::new(|| {}), Arc::new(Recorder(Mutex::new(vec![]))));
        for p in &mut b.pcs {
            p.rx = None; // スレッドの本物の行（Down 等）は受けない
        }
        b
    }

    /// プレビューの束は、ファイルへ書かずに配布サーバーへ置いて、ブラウザの開き手へこの PC の中の住所を渡す（試験は記録だけの開き手）。
    #[test]
    fn a_preview_bundle_goes_to_the_local_server_and_the_browser_opener_not_to_a_file() {
        use crate::preview::{Previews, zip::make};
        let mut b = bridge(&["pc1"]);
        let opened: Arc<Mutex<Vec<String>>> = Arc::default();
        let (rec, files_opened) = (opened.clone(), opened.clone());
        b.set_previews(Previews::with_opener(Arc::new(move |u| {
            rec.lock().unwrap().push(u.to_owned());
            Ok(())
        })));
        let root = std::env::temp_dir().join(format!("tact-preview-bridge-{}", std::process::id()));
        b.set_obj_files(objs::ObjFiles {
            temp: root.join("temp"),
            downloads: root.join("dl"),
            open: Arc::new(move |p| {
                files_opened.lock().unwrap().push(p.display().to_string());
                Ok(())
            }),
        });
        let meta = br#"{"v":1,"title":"t","entry":"index.html","url":"","ext":0,"kind":"html"}"#;
        let bytes = Arc::new(make::zip(&[make::file("_waai.json", meta), make::file("index.html", b"<p>x</p>")]));
        let mut ui = UiState::new(None);
        let effect = Effect::ObjFile { session: "s".into(), oid: "0123456789ab".into(), kind: crate::model::ObjKind::Preview, name: "mock".into(), bytes, after: objs::ObjAfter::Open };
        assert!(b.run(vec![(0, effect)], &mut ui, Instant::now()));
        let got = opened.lock().unwrap().clone();
        assert_eq!(got.len(), 1, "{got:?}");
        assert!(got[0].starts_with("http://127.0.0.1:"), "{got:?}");
        assert_eq!(ui.notice.as_deref(), Some("プレビューをブラウザで開きました"));
        assert!(!root.exists(), "ディスクへは書かない");
    }

    /// 相手の矢印（`cur`）は、すぐの描き直しを頼まない。描く欄が出ている時だけ、まとめて後で描く。
    #[test]
    fn the_other_pcs_arrow_asks_for_a_repaint_only_while_it_is_drawn_and_at_most_20_times_a_second() {
        let mut b = bridge(&["a"]);
        let (mut model, mut ui) = (Model::default(), UiState::new(None));
        let words = ["screen", "pckeys"].into_iter().map(str::to_owned).collect();
        b.pcs[0].st.on_event(Event::State(State::Up), Instant::now());
        b.pcs[0].st.on_event(Event::Msg(Msg::Caps(pc_core::proto::Caps(words))), Instant::now());
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let n = calls.clone();
        b.set_cursor_wake(Arc::new(move || {
            n.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }));
        let count = || calls.load(std::sync::atomic::Ordering::Relaxed);
        let wake = b.pcs[0].screen.cursor_wake();
        use pc_core::proto::CursorShape;
        wake(Some(CursorShape::Arrow));
        assert_eq!(count(), 0, "欄が出ていない");
        let watch = crate::model::ScreenWatch { width: 800, arrow: true, ..Default::default() };
        let mut fx = Vec::new();
        let p = &mut b.pcs[0];
        p.screen.step(Some(&watch), &p.st, Instant::now(), &mut fx);
        wake(Some(CursorShape::Arrow));
        assert_eq!(count(), 1, "矢印を描く欄が出ている");
        // 見回り: 矢印の行だけなら「変わった」にしない。描いている時だけ少し後の描き直しを頼む
        let (tx, rx) = channel();
        b.pcs[0].rx = Some(rx);
        let cur = || Event::Msg(Msg::Cursor(Some(pc_core::proto::CursorAt { x: 1, y: 2, shape: Default::default() })));
        b.pcs[0].screen.stop();
        b.pump(&mut model, &mut ui, 0, false);
        tx.send(cur()).unwrap();
        let p = b.pump(&mut model, &mut ui, 0, false);
        assert!(!p.changed && p.repaint_after.is_none_or(|d| d > CURSOR_EVERY), "欄が出ていなければ何も頼まない: {p:?}");
        let s = &mut b.pcs[0];
        let mut fx = Vec::new();
        s.screen.step(Some(&watch), &s.st, Instant::now(), &mut fx);
        tx.send(cur()).unwrap();
        let p = b.pump(&mut model, &mut ui, 0, false);
        assert_eq!(p.repaint_after, Some(CURSOR_EVERY), "毎秒 20 回まで");
        wake(Some(CursorShape::Arrow));
        assert_eq!(count(), 1, "この回は欄を描かなかった＝起こさない");
    }

    /// 操作中は矢印の場所を描かない（手元の矢印が相手の形になる）＝形が変わった時だけ描き直す。
    #[test]
    fn while_controlling_the_other_pcs_arrow_asks_for_a_repaint_only_when_its_shape_changes() {
        use pc_core::proto::{CursorAt, CursorShape};
        let mut b = bridge(&["a"]);
        let (mut model, mut ui) = (Model::default(), UiState::new(None));
        let words = ["screen", "pckeys"].into_iter().map(str::to_owned).collect();
        b.pcs[0].st.on_event(Event::State(State::Up), Instant::now());
        b.pcs[0].st.on_event(Event::Msg(Msg::Caps(pc_core::proto::Caps(words))), Instant::now());
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let n = calls.clone();
        b.set_cursor_wake(Arc::new(move || {
            n.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }));
        let count = || calls.load(std::sync::atomic::Ordering::Relaxed);
        let watch = crate::model::ScreenWatch { width: 800, operate: true, ..Default::default() };
        let control = |b: &mut Bridge| {
            let p = &mut b.pcs[0];
            let mut fx = Vec::new();
            p.screen.step(Some(&watch), &p.st, Instant::now(), &mut fx);
        };
        control(&mut b);
        let wake = b.pcs[0].screen.cursor_wake();
        let arrow = Some(CursorShape::Arrow);
        for (shape, want) in [(arrow, 1), (arrow, 1), (Some(CursorShape::Ibeam), 2), (Some(CursorShape::Ibeam), 2), (None, 3), (None, 3), (arrow, 4)] {
            wake(shape);
            assert_eq!(count(), want, "{shape:?}");
        }
        // 見回りも、形が変わった時だけ少し後の描き直しを頼む
        let (tx, rx) = channel();
        b.pcs[0].rx = Some(rx);
        let cur = |x, shape| Event::Msg(Msg::Cursor(Some(CursorAt { x, y: 2, shape })));
        for (x, shape, asks) in [(5, CursorShape::Arrow, false), (9, CursorShape::Ibeam, true)] {
            control(&mut b);
            b.pcs[0].screen.on_msg(&Msg::Cursor(Some(CursorAt { x: 1, y: 2, shape: CursorShape::Arrow })));
            tx.send(cur(x, shape)).unwrap();
            let p = b.pump(&mut model, &mut ui, 0, false);
            if asks {
                assert_eq!(p.repaint_after, Some(CURSOR_EVERY), "{shape:?}");
            } else {
                assert!(p.repaint_after.is_none_or(|d| d > CURSOR_EVERY), "場所だけの変化では頼まない: {p:?}");
            }
        }
    }

    #[test]
    fn removing_a_pc_in_the_pump_does_not_shift_the_effects_of_the_others() {
        let mut b = bridge(&["a", "b"]);
        // 2 台目へ偽の行（つながった・caps）を流す＝hello の命令（Effect::Send）が 2 台目の添字で溜まる
        let (tx, rx) = channel();
        b.pcs[1].rx = Some(rx);
        tx.send(Event::State(pc_core::link::State::Up)).unwrap();
        tx.send(Event::Msg(Msg::Caps(caps_all()))).unwrap();
        let mut ui = UiState::new(None);
        let mut model = Model::default();
        ui.request_pc_removal("a", "a"); // 同じ回に 1 台目を外す
        b.pump(&mut model, &mut ui, 0, false); // 添字がずれると index out of bounds
        assert!(b.state("a").is_none() && b.state("b").is_some());
        assert_eq!(model.pcs.len(), 1);
        assert!(ui.notice.as_deref().is_some_and(|n| n.contains("登録を削除しました")), "{:?}", ui.notice);
    }

    #[test]
    fn forwarding_targets_are_per_pc_only_for_xfwd_receivers_and_only_conversations_that_can_send() {
        const LID3: &str = "local_0000000c-0000-4000-8000-00000000000c";
        const LID4: &str = "local_0000000d-0000-4000-8000-00000000000d";
        let mut b = bridge(&["a", "b"]);
        let now = Instant::now();
        let with = |words: &[&str]| {
            let mut c = caps_all();
            c.0.extend(words.iter().map(|w| (*w).to_owned()));
            c
        };
        b.pcs[0].st.on_event(Event::State(State::Up), now);
        b.pcs[0].st.on_event(Event::Msg(Msg::Caps(with(&["clisay", "clicap", "xfwd"]))), now); // PC a は転送を言う
        b.pcs[1].st.on_event(Event::State(State::Up), now);
        b.pcs[1].st.on_event(Event::Msg(Msg::Caps(with(&["clisay", "clicap"]))), now); // PC b は古いサーバー
        msg(&mut b.pcs[0].st, Msg::Sessions(vec![session(LID, "会話A", 5), session(LID3, "会話C", 3), session(LID4, "会話D", 2)]), now);
        msg(&mut b.pcs[1].st, Msg::Sessions(vec![session(LID2, "会話B", 4)]), now);
        for (i, lid, words) in [(0, LID, "send"), (0, LID3, "send,files"), (0, LID4, "slash"), (1, LID2, "send")] {
            msg(&mut b.pcs[i].st, proto::parse(&format!("can {lid} {words}")).unwrap(), now);
        }
        let mut ui = UiState::new(Some(LID.into()));
        let mut model = Model::default();
        b.pump(&mut model, &mut ui, 0, false);
        assert_eq!(model.fwd_targets.keys().cloned().collect::<Vec<_>>(), vec!["a".to_owned()], "古い受け口の PC は入らない");
        // 今の会話・文を受けられない会話・別の PC の会話は送り先に出ない
        let ids = |from: &str| model.forward_targets(from).map(|v| v.iter().map(|s| s.id.clone()).collect::<Vec<_>>());
        assert_eq!(ids(LID), Some(vec![LID3.to_owned()]));
        assert_eq!(ids(LID3), Some(vec![LID.to_owned()]));
        assert_eq!(ids(LID4), Some(vec![LID.to_owned(), LID3.to_owned()]), "送れない会話からも、送れる会話へは転送できる（並びは一覧のまま）");
        assert_eq!(ids(LID2), None, "転送を言わない PC の会話には出さない");
        assert_eq!(ids("local_00000099-0000-4000-8000-000000000099"), None);
        // 画面の頼み → 送り元の PC のサーバーへ cfwd
        let fx = b.handle(m::Action::Forward { from: LID.into(), to: LID3.into(), text: "調べた結果".into() }, now);
        let sent: Vec<String> = fx.iter().filter_map(|(_, e)| if let pc::Effect::Send(s) = e { Some(s.clone()) } else { None }).collect();
        assert_eq!(sent, vec![proto::cmd_cfwd(LID, LID3, "調べた結果").unwrap()]);
        assert!(fx.iter().all(|(i, _)| *i == 0), "PC a へ");
        // 知らない会話は PC が分からないと言う
        let fx = b.handle(m::Action::Forward { from: "local_00000099-0000-4000-8000-000000000099".into(), to: LID3.into(), text: "x".into() }, now);
        assert!(fx.iter().all(|(_, e)| matches!(e, pc::Effect::Band(_))), "{fx:?}");
    }

    /// つながって会話の一覧のある PC 1 台（スレッドはつながらない番号＝`Effect::Send` を実行すると「渡せなかった」になる）。
    fn typing_bridge() -> Bridge {
        let mut b = bridge(&["a"]);
        let now = Instant::now();
        b.pcs[0].st.on_event(Event::State(State::Up), now);
        b.pcs[0].st.on_event(Event::Msg(Msg::Caps(caps_all())), now);
        msg(&mut b.pcs[0].st, Msg::Sessions(vec![session(LID, "会話A", 5)]), now);
        msg(&mut b.pcs[0].st, Msg::CliDirs(proto::CliDirs { kinds: vec![proto::CliKind { kind: "ccli".into(), auth: proto::CliAuth::Ready }], dirs: vec![] }), now);
        b
    }

    fn restored(fx: &[(usize, Effect)]) -> Vec<(String, String)> {
        fx.iter().filter_map(|(_, e)| if let Effect::Restore { session, text } = e { Some((session.clone(), text.clone())) } else { None }).collect()
    }

    #[test]
    fn a_send_that_is_refused_gives_the_typed_text_back_to_the_input_box() {
        let now = Instant::now();
        let mut b = typing_bridge();
        let send = |text: &str| m::Action::Send { session: LID.into(), text: text.into() };
        let back = |text: &str| vec![(LID.to_owned(), text.to_owned())];
        // 断る理由ごと: 頭が @・長すぎる・どの PC か分からない
        for text in ["@file".to_owned(), "あ".repeat(1001)] {
            assert_eq!(restored(&b.handle(send(&text), now)), back(&text));
            assert_eq!(restored(&b.handle(m::Action::SendLater { session: LID.into(), text: text.clone() }, now)), back(&text));
        }
        let lost = "local_00000099-0000-4000-8000-000000000099";
        assert_eq!(restored(&b.handle(m::Action::Send { session: lost.into(), text: "迷子".into() }, now)), vec![(lost.to_owned(), "迷子".to_owned())]);
        // 送れた物は戻さない・前の文の返事待ちは戻す
        assert!(restored(&b.handle(send("一つ目"), now)).is_empty());
        assert_eq!(restored(&b.handle(send("二つ目"), now)), back("二つ目"));
        // 切断
        b.pcs[0].st.on_event(Event::State(State::Down), now);
        assert_eq!(restored(&b.handle(send("切れた"), now)), back("切れた"));

        // 画面まで通す: 欄に書きかけがあれば、その前に足す
        let (mut ui, mut model) = (UiState::new(Some(LID.into())), Model::default());
        ui.drafts.insert(LID.into(), "書きかけ".into());
        ui.push(send("断られる文"));
        b.pump(&mut model, &mut ui, 0, false);
        assert_eq!(ui.draft_text(LID), "断られる文\n書きかけ");
    }

    #[test]
    fn a_command_the_link_did_not_take_returns_the_text_through_the_screen() {
        let mut b = typing_bridge();
        let (mut ui, mut model) = (UiState::new(Some(LID.into())), Model::default());
        ui.push(m::Action::Send { session: LID.into(), text: "渡せない文".into() });
        b.pump(&mut model, &mut ui, 0, false);
        assert_eq!(ui.draft_text(LID), "渡せない文");
        assert!(!b.pcs[0].st.say_wait.contains_key(LID));
        assert!(ui.notice.as_deref().is_some_and(|n| n.contains("送れませんでした")), "{:?}", ui.notice);
    }

    #[test]
    fn the_first_text_of_a_chat_that_did_not_start_is_there_when_the_screen_opens_again() {
        let now = Instant::now();
        let mut b = typing_bridge();
        let mut model = Model::default();
        let start = |pc: &str, text: &str| m::Action::NewSession {
            pc: pc.into(),
            ai: m::AiKind::Claude,
            folder: "C:/w".into(),
            model: None,
            effort: None,
            permission: m::PermissionMode::AskEach,
            orchestra: m::Orchestra::None,
            text: text.into(),
            files: vec![],
        };
        // 渡せなかった（スレッドがつながらない）
        let mut ui = UiState::new(Some(LID.into()));
        ui.push(start("a", "最初の文"));
        b.pump(&mut model, &mut ui, 0, false);
        assert!(ui.new_session.is_none(), "勝手に画面を開かない");
        assert!(ui.notice.as_deref().is_some_and(|n| n.contains("送れませんでした") && n.contains("書いた文は残っています")), "{:?}", ui.notice);
        ui.open_new_session(&model);
        assert_eq!(ui.new_session.as_ref().map(|f| f.text.as_str()), Some("最初の文"));
        // PC がつながっていない・空のまま開いている画面があれば、その欄へ入る
        let mut ui = UiState::new(Some(LID.into()));
        ui.open_new_session(&model);
        ui.push(start("none", "別の文"));
        b.pump(&mut model, &mut ui, 0, false);
        assert_eq!(ui.new_session.as_ref().map(|f| f.text.as_str()), Some("別の文"));
        // 引き継ぎ: 引き継ぎ書ではなく、足した一言が残る
        let draft = m::HandoffDraft { pc_id: "a".into(), ai: m::AiKind::Claude, folder: "C:/w".into(), model: None, effort: None, permission: m::PermissionMode::AskEach, confirm_needed: false, blocked: None, alias: None };
        let fx = b.handle(m::Action::Handoff { from_session: LID.into(), draft: draft.clone(), text: "足した一言".into() }, now);
        assert!(!sends(&fx).is_empty(), "{fx:?}");
        assert_eq!(b.pcs[0].st.new_wait.as_ref().map(|w| (w.typed.as_str(), w.from.as_deref())), Some(("足した一言", Some(LID))));
        // 始めている最中にもう 1 つ＝断り: その一言を残す
        let fx = b.handle(m::Action::Handoff { from_session: LID.into(), draft: draft.clone(), text: "二つ目".into() }, now);
        assert!(fx.iter().any(|(_, e)| *e == Effect::KeepNew { from: Some(LID.into()), text: "二つ目".into() }), "{fx:?}");
        assert_eq!(b.pcs[0].st.new_wait.as_ref().map(|w| w.typed.as_str()), Some("足した一言"), "待っている方は替えない");
        let mut ui = UiState::new(Some(LID.into()));
        ui.keep_new_text(Some(LID), "二つ目".into());
        ui.open_handoff(&model, LID, &draft);
        assert_eq!(ui.new_session.as_ref().map(|f| f.text.as_str()), Some("二つ目"));
    }

    #[test]
    fn minimizing_watches_at_once_and_keeps_the_main_link_only_while_something_needs_it() {
        let now = Instant::now();
        let at = |secs: u64| now + Duration::from_secs(secs);
        let ticked = |b: &mut Bridge, t: Instant| {
            let mut fx = Vec::new();
            b.pcs[0].st.tick(t, &mut fx);
            fx.into_iter().map(|e| (0, e)).collect::<Vec<_>>()
        };
        // 待つ物が無ければ、すぐ監視だけ
        let mut b = typing_bridge();
        b.set_hidden_at(true, now);
        assert_eq!((b.hidden(), b.link_counts("a")), (true, Some((0, 1))));
        b.set_hidden_at(false, at(1));
        assert_eq!(b.link_counts("a"), Some((1, 0)));

        // 画面から打った文の答え待ち: 監視（通知）はすぐ張り、主は答えが来るまで残す
        let typed = || {
            let mut b = typing_bridge();
            b.pcs[0].st.act_send(LID, "打った文", false, now);
            b
        };
        let mut b = typed();
        b.set_hidden_at(true, now);
        assert_eq!(b.link_counts("a"), Some((1, 1)));
        msg(&mut b.pcs[0].st, Msg::Csaid { lid: LID.into(), word: "ok".into(), head: None }, now);
        b.set_hidden_at(true, at(1));
        assert_eq!(b.link_counts("a"), Some((0, 1)));
        // 答えが来なければ、10 秒で閉じる
        let mut b = typed();
        b.set_hidden_at(true, now);
        b.set_hidden_at(true, at(9));
        assert_eq!(b.link_counts("a"), Some((1, 1)));
        b.set_hidden_at(true, at(10));
        assert_eq!(b.link_counts("a"), Some((0, 1)));
        assert!(restored(&ticked(&mut b, at(10))).is_empty(), "打った文は今まで通り「送れたか分かりません」");

        // 預かった文（後で送る）がある間は閉じない。送って答えが来たら閉じる
        let mut b = typing_bridge();
        b.pcs[0].st.act_send(LID, "あとで", true, now);
        b.set_hidden_at(true, now);
        b.set_hidden_at(true, at(60));
        assert_eq!(b.link_counts("a"), Some((1, 1)), "並んだ文がある間は、主の接続を閉じない");
        b.pcs[0].st.act_queue_now(LID, 0, "あとで", at(60));
        b.set_hidden_at(true, at(61));
        assert_eq!(b.link_counts("a"), Some((1, 1)), "送っている最中も閉じない（10 秒を過ぎていても）");
        msg(&mut b.pcs[0].st, Msg::Csaid { lid: LID.into(), word: "ok".into(), head: None }, at(62));
        b.set_hidden_at(true, at(62));
        assert_eq!(b.link_counts("a"), Some((0, 1)));
        assert!(restored(&ticked(&mut b, at(63))).is_empty());

        // 主が残っているうちに戻した: 張り直さない（答え待ちはそのまま＝「分かりません」にしない）
        let mut b = typed();
        b.set_hidden_at(true, now);
        b.set_hidden_at(false, at(2));
        assert_eq!(b.link_counts("a"), Some((1, 0)));
        assert!(b.pcs[0].st.say_wait.contains_key(LID));
    }

    #[test]
    fn split_watch_takes_this_pcs_conversations_in_the_recency_order() {
        let shown: Vec<String> = ["x1", "y1", "x2", "y2"].map(String::from).to_vec();
        assert_eq!(split_watch(&shown, |l| l.starts_with('x')), vec!["x1".to_owned(), "x2".to_owned()], "順は最近焦点を当てた順のまま");
        assert_eq!(split_watch(&shown, |l| l.starts_with('z')), Vec::<String>::new(), "枠に開いている会話が無い PC は何も追わない");
        assert_eq!(split_watch(&[], |_| true), Vec::<String>::new());
    }

    #[test]
    fn panes_on_different_pcs_are_both_followed_and_on_one_pc_the_most_recently_focused_pane_is() {
        const LID3: &str = "local_0000000c-0000-4000-8000-00000000000c";
        let mut b = bridge(&["a", "b"]);
        let now = Instant::now();
        for p in &mut b.pcs {
            p.st.on_event(Event::State(State::Up), now);
            p.st.on_event(Event::Msg(Msg::Caps(caps_all())), now);
        }
        msg(&mut b.pcs[0].st, Msg::Sessions(vec![session(LID, "会話A", 5), session(LID3, "会話C", 3)]), now);
        msg(&mut b.pcs[1].st, Msg::Sessions(vec![session(LID2, "会話B", 4)]), now);
        // 枠: A（PC a）・B（PC b）・C（PC a）の3枚・最後に開いた C にフォーカス
        let mut ui = UiState::new(Some(LID.into()));
        ui.open_in_new_pane(LID2.into());
        ui.open_in_new_pane(LID3.into());
        let mut model = Model::default();
        b.pump(&mut model, &mut ui, 0, false);
        assert_eq!(model.one_watch_pcs, ["a".to_owned(), "b".to_owned()].into_iter().collect(), "古い受け口（mwatch なし）は1接続に1会話だけ追えると画面へ知らせる");
        // PC a は、枠が2つあっても追うのは最近フォーカスを当てた C だけ（A も控えは持つ）・PC b は B を追う＝PC が違えば並んで追う
        assert_eq!(b.pcs[0].st.wants, vec![LID3.to_owned(), LID.to_owned()]);
        assert_eq!(b.pcs[0].st.watch_sent, Some(vec![LID3.to_owned()]), "古い受け口へ言うのは先頭の1つだけ（watch）");
        assert_eq!(b.pcs[0].st.shown, vec![LID3.to_owned(), LID.to_owned()]);
        assert_eq!((b.pcs[1].st.wants.clone(), b.pcs[1].st.shown.clone()), (vec![LID2.to_owned()], vec![LID2.to_owned()]));
        assert_eq!(model.caps.can_send, b.caps(Some(LID3)).can_send);
        // フォーカスを A の枠へ戻すと、PC a の追う会話が A に替わる
        ui.select(LID.into());
        b.pump(&mut model, &mut ui, 0, false);
        assert_eq!(b.pcs[0].st.watch_sent, Some(vec![LID.to_owned()]));
        assert_eq!(b.pcs[1].st.watch_sent, Some(vec![LID2.to_owned()]), "別の PC の追う会話は動かない");
    }

    #[test]
    fn a_pc_whose_server_says_mwatch_follows_every_pane_and_only_old_pcs_are_marked_one_watch() {
        const LID3: &str = "local_0000000c-0000-4000-8000-00000000000c";
        let mut b = bridge(&["a", "b"]);
        let now = Instant::now();
        b.pcs[0].st.on_event(Event::State(State::Up), now);
        b.pcs[0].st.on_event(Event::Msg(Msg::Caps(pc::tests::caps_mwatch())), now); // PC a は新しいサーバー
        b.pcs[1].st.on_event(Event::State(State::Up), now);
        b.pcs[1].st.on_event(Event::Msg(Msg::Caps(caps_all())), now); // PC b は古いサーバー
        msg(&mut b.pcs[0].st, Msg::Sessions(vec![session(LID, "会話A", 5), session(LID3, "会話C", 3)]), now);
        msg(&mut b.pcs[1].st, Msg::Sessions(vec![session(LID2, "会話B", 4)]), now);
        let mut ui = UiState::new(Some(LID.into()));
        ui.open_in_new_pane(LID2.into());
        ui.open_in_new_pane(LID3.into());
        let mut model = Model::default();
        b.pump(&mut model, &mut ui, 0, false);
        assert_eq!(model.one_watch_pcs, ["b".to_owned()].into_iter().collect(), "mwatch の PC は入らない");
        assert_eq!(b.pcs[0].st.watch_sent.as_ref().map(|s| s.len()), Some(2), "PC a は枠の2つとも追う（watchset）");
        assert!(b.pcs[0].st.watch_sent.as_ref().unwrap().contains(&LID.to_owned()) && b.pcs[0].st.watch_sent.as_ref().unwrap().contains(&LID3.to_owned()));
        assert_eq!(b.pcs[1].st.watch_sent, Some(vec![LID2.to_owned()]));
        // フォーカスを移しても集合は同じ＝言い直さない
        let sent = b.pcs[0].st.watch_sent.clone();
        ui.select(LID.into());
        b.pump(&mut model, &mut ui, 0, false);
        assert_eq!(b.pcs[0].st.watch_sent, sent);
    }

    /// 右のサイドバーの行を送らない古いサーバーの PC は、切れた後もコンテキストの輪を出さない PC のまま（`caps` は切れると無くなる）。
    #[test]
    fn an_old_pc_stays_without_the_context_ring_after_the_link_drops() {
        let mut b = bridge(&["a", "b"]);
        let now = Instant::now();
        let mut side = caps_all();
        side.0.push("side".into());
        for (i, caps) in [(0, side), (1, caps_all())] {
            b.pcs[i].st.on_event(Event::State(State::Up), now);
            b.pcs[i].st.on_event(Event::Msg(Msg::Caps(caps)), now);
        }
        let mut ui = UiState::new(None);
        let mut model = Model::default();
        b.pump(&mut model, &mut ui, 0, false);
        let old: HashSet<String> = ["b".to_owned()].into_iter().collect();
        assert_eq!(model.no_ctx_pcs, old);
        for p in &mut b.pcs {
            p.st.on_event(Event::State(State::Down), now);
        }
        b.pump(&mut model, &mut ui, 0, false);
        assert!(b.pcs.iter().all(|p| p.st.caps.is_none()), "切れた");
        assert_eq!(model.no_ctx_pcs, old);
    }

    #[test]
    fn a_conversation_on_a_down_pc_cannot_be_typed_or_answered_even_when_another_pc_is_up() {
        let mut b = bridge(&["a", "b"]);
        let now = Instant::now();
        b.pcs[0].st.on_event(Event::State(State::Up), now);
        b.pcs[0].st.on_event(Event::Msg(Msg::Caps(caps_all())), now);
        msg(&mut b.pcs[0].st, Msg::Sessions(vec![session(LID, "会話A", 5)]), now);
        // 2 台目は落ちている（一覧は前のまま残っている）
        msg(&mut b.pcs[1].st, Msg::Sessions(vec![session(LID2, "会話B", 4)]), now);
        let live = b.caps(Some(LID));
        assert!(live.can_send && live.can_answer, "生きている PC の会話は打てる");
        let dead = b.caps(Some(LID2));
        assert!(!dead.can_send && !dead.can_answer && !dead.can_files, "落ちた PC の会話は打てない・答えられない: {dead:?}");
        // 何も選んでいない時は、どれかの PC が生きていれば新しい会話などの旗は立つ
        let none = b.caps(None);
        assert!(none.can_send && none.can_answer);
    }

    #[test]
    fn a_cli_conversation_without_the_b_mark_cannot_be_typed_but_one_with_it_can() {
        let mut b = bridge(&["a"]);
        let now = Instant::now();
        b.pcs[0].st.on_event(Event::State(State::Up), now);
        let mut c = caps_all();
        c.0.push("clisay".into());
        b.pcs[0].st.on_event(Event::Msg(Msg::Caps(c)), now);
        let mut waiting = session(LID, "待機", 5);
        (waiting.ro, waiting.say, waiting.agent, waiting.live) = (true, true, false, false);
        let mut thinking = session(LID2, "考え中", 4);
        (thinking.ro, thinking.say, thinking.agent, thinking.live) = (true, false, false, false);
        msg(&mut b.pcs[0].st, Msg::Sessions(vec![waiting, thinking, session("local_0000000c-0000-4000-8000-00000000000c", "ふつう", 3)]), now);
        let w = b.caps(Some(LID));
        assert!(w.can_send && !w.cli_read_only, "印 b がある札は打てる");
        let t = b.caps(Some(LID2));
        assert!(!t.can_send && t.cli_read_only, "印 o だけは閲覧のみ: {t:?}");
        let n = b.caps(Some("local_0000000c-0000-4000-8000-00000000000c"));
        assert!(n.can_send && !n.cli_read_only, "ふつうの会話は今まで通り");
        // 言わないサーバーは今まで通り（カードは o だけでも入力欄の扱いは変えない）
        let mut old = bridge(&["a"]);
        old.pcs[0].st.on_event(Event::State(State::Up), now);
        old.pcs[0].st.on_event(Event::Msg(Msg::Caps(caps_all())), now);
        let mut s = session(LID2, "古い受け口の札", 4);
        (s.ro, s.agent, s.live) = (true, false, false);
        msg(&mut old.pcs[0].st, Msg::Sessions(vec![s]), now);
        assert!(!old.caps(Some(LID2)).cli_read_only);
    }

    /// 分割表示（左右2つの会話）: 旗は枠ごとの会話で決まり、フォーカスの枠の旗に引きずられない（片側を選ぶと両方の入力欄に「送れません」が出て 📎 が消えていた）。
    #[test]
    fn each_pane_gets_the_caps_of_its_own_conversation_not_the_focused_ones() {
        let mut b = bridge(&["a"]);
        let now = Instant::now();
        b.pcs[0].st.on_event(Event::State(State::Up), now);
        let mut c = caps_all();
        c.0.extend(["clisay", "clisay2", "slash"].map(String::from));
        b.pcs[0].st.on_event(Event::Msg(Msg::Caps(c)), now);
        let mut waiting = session(LID, "待機", 5);
        (waiting.ro, waiting.say, waiting.agent, waiting.live) = (true, true, false, false);
        let mut thinking = session(LID2, "考え中", 4);
        (thinking.ro, thinking.say, thinking.agent, thinking.live) = (true, false, false, false);
        msg(&mut b.pcs[0].st, Msg::Sessions(vec![waiting, thinking]), now);
        // 左＝待機中（打てる）・右＝考え中（閲覧のみ）
        let mut ui = UiState::new(Some(LID.into()));
        ui.open_in_new_pane(LID2.into());
        let mut model = Model::default();
        for focus in [LID2, LID] {
            ui.select(focus.into());
            b.pump(&mut model, &mut ui, 0, false);
            let (left, right) = (model.caps_for(LID), model.caps_for(LID2));
            assert!(left.can_send && left.can_files && !left.cli_read_only, "焦点が {focus} でも、待機中の会話は打てて 📎 も出る: {left:?}");
            assert!(!right.can_send && right.cli_read_only, "焦点が {focus} でも、考え中の会話は閲覧のみ: {right:?}");
            assert_eq!(model.caps, model.caps_for(focus), "model.caps は焦点の枠の会話の旗のまま");
        }
        // 枠に開いていない会話はフォーカスの枠の旗へ戻る
        assert_eq!(model.caps_for("local_not-open"), model.caps);
    }

    #[test]
    fn a_b_card_gets_the_clip_only_from_a_server_that_says_clisay2() {
        let now = Instant::now();
        let make = |words: &[&str]| {
            let mut b = bridge(&["a"]);
            b.pcs[0].st.on_event(Event::State(State::Up), now);
            let mut c = caps_all();
            c.0.extend(words.iter().map(|w| (*w).to_owned()));
            b.pcs[0].st.on_event(Event::Msg(Msg::Caps(c)), now);
            let mut waiting = session(LID, "待機", 5);
            (waiting.ro, waiting.say, waiting.agent, waiting.live) = (true, true, false, false);
            let mut normal = session(LID2, "ふつう", 4);
            (normal.agent, normal.live) = (false, false);
            msg(&mut b.pcs[0].st, Msg::Sessions(vec![waiting, normal]), now);
            b
        };
        let new = make(&["clisay", "clisay2", "slash"]);
        assert!(new.caps(Some(LID)).can_send && new.caps(Some(LID)).can_files, "clisay2 を言う受け口は印 b の札にも 📎");
        let old = make(&["clisay"]);
        assert!(old.caps(Some(LID)).can_send && !old.caps(Some(LID)).can_files, "言わない受け口は今まで通り文だけ");
        assert!(old.caps(Some(LID2)).can_files, "ふつうの会話の 📎 は変わらない");
    }

    /// カードの `can` が来ている会話は `send`・`files` も要る（印と食い違えば厳しい方）・来ていないカード・言わないサーバーは今まで通り・PC ごと。
    #[test]
    fn can_closes_send_and_the_clip_per_card_and_per_pc_and_old_receivers_stay_as_before() {
        let now = Instant::now();
        let other = "local_0000000c-0000-4000-8000-00000000000c";
        let make = |words: &[&str]| {
            let mut b = bridge(&["a", "b"]);
            for i in 0..2 {
                b.pcs[i].st.on_event(Event::State(State::Up), now);
                let mut c = caps_all();
                c.0.extend(words.iter().map(|w| (*w).to_owned()));
                b.pcs[i].st.on_event(Event::Msg(Msg::Caps(c)), now);
            }
            let mut waiting = session(LID, "待機", 5);
            (waiting.ro, waiting.say, waiting.agent, waiting.live) = (true, true, false, false);
            let mut normal = session(LID2, "ふつう", 4);
            (normal.agent, normal.live) = (false, false);
            msg(&mut b.pcs[0].st, Msg::Sessions(vec![waiting, normal]), now);
            let mut third = session(other, "別の PC のふつう", 3);
            (third.agent, third.live) = (false, false);
            msg(&mut b.pcs[1].st, Msg::Sessions(vec![third]), now);
            b
        };
        let can = |lid: &str, words: &str| pc_core::proto::parse(&format!("can {lid} {words}")).unwrap();
        // clicap のサーバー: can の来ていないカードは今まで通り
        let mut b = make(&["clisay", "clisay2", "slash", "clicap"]);
        let (w0, n0) = (b.caps(Some(LID)), b.caps(Some(LID2)));
        assert!(w0.can_send && w0.can_files && n0.can_send && n0.can_files);
        // send・files が来たカードは今まで通り
        msg(&mut b.pcs[0].st, can(LID, "send,files"), now);
        msg(&mut b.pcs[0].st, can(LID2, "send,files"), now);
        assert_eq!((b.caps(Some(LID)), b.caps(Some(LID2))), (w0, n0), "全部の語が来ても同じ");
        // files が無いカードは 📎 だけ閉じる・send が無いカードは打てない（もう一方のカード・別の PC は動かない）
        msg(&mut b.pcs[0].st, can(LID, "send"), now);
        msg(&mut b.pcs[0].st, can(LID2, "files"), now);
        let (w, n) = (b.caps(Some(LID)), b.caps(Some(LID2)));
        assert!(w.can_send && !w.can_files, "files が無い: {w:?}");
        assert!(!n.can_send && n.can_files, "send が無い（files だけある）: {n:?}");
        let third = b.caps(Some(other));
        assert!(third.can_send && third.can_files, "別の PC の札へは広がらない: {third:?}");
        // 同じカードの番号が別の PC にあっても、PC ごとに持つ（別の PC の can は使わない）
        msg(&mut b.pcs[1].st, can(other, "-"), now);
        assert!(!b.caps(Some(other)).can_send && b.caps(Some(LID)).can_send);
        // clicap を言わないサーバー: can の行が来ても覚えず、今まで通り
        let mut old = make(&["clisay", "clisay2", "slash"]);
        msg(&mut old.pcs[0].st, can(LID, "-"), now);
        msg(&mut old.pcs[0].st, can(LID2, "-"), now);
        assert_eq!((old.caps(Some(LID)), old.caps(Some(LID2))), (w0, n0));
    }

    /// 段④の一本の表（サーバーの試験 `test_pc_remote_cap.CanTableTest` が書き出す `pc-remote/testdata/can_table.tsv`）の 1 行を、PC 版で全部の判断にかける。
    /// サーバーが出した「sessions の行」と caps で PC を作り、`can` の行を入れる前と後で、判断を並べて返す（語ごとの「語:値」）。
    /// 送れる・📎 は `Bridge::caps`（入力欄が開いている時だけ「/」・📎 が出る＝閉じているカードは「出ない」で揃える）・「/」は `slash_kind` とサーバーが一覧を返すカードか（legacy_slash）・
    /// ターミナルで開く・許可のカード・止める。
    fn table_judge(row: &[&str], with_can: bool) -> Vec<(String, String)> {
        use pc_core::proto::BlockKind as PK;
        let now = Instant::now();
        let mut b = bridge(&["a"]);
        b.pcs[0].st.on_event(Event::State(State::Up), now);
        let mut c = caps_all();
        c.0.extend("clicap topen clistop slash slash2 slash3 clisay2 afiles proj arch".split(' ').map(String::from));
        if row[1] == "1" {
            c.0.push("clisay".into());
        }
        b.pcs[0].st.on_event(Event::Msg(Msg::Caps(c)), now);
        let Some(Msg::Sessions(list)) = proto::parse(row[2]) else { panic!("表の sessions の行が読めない: {}", row[2]) };
        let lid = list[0].lid.clone();
        let live = list[0].live;
        msg(&mut b.pcs[0].st, Msg::Sessions(list), now);
        // 手で分けるプロジェクト（caps `proj`）: サーバーは `proj 1` の後に全部を送る（プロジェクトは 0 個でもよい）
        msg(&mut b.pcs[0].st, Msg::ProjBegin(1), now);
        msg(&mut b.pcs[0].st, Msg::ProjEnd(1), now);
        // 会話のアーカイブ（caps `arch`）: サーバーは `arch 1` の後に全部を送る（アーカイブは 0 本でもよい）
        msg(&mut b.pcs[0].st, Msg::ArchBegin(1), now);
        msg(&mut b.pcs[0].st, Msg::ArchEnd(1), now);
        msg(&mut b.pcs[0].st, Msg::ConvStart { lid: lid.clone(), epoch: 1 }, now);
        msg(&mut b.pcs[0].st, Msg::Block(super::pc::tests::blk(1, 1, PK::User, "やって")), now);
        msg(&mut b.pcs[0].st, Msg::ConvState { epoch: 1, state: proto::ConvState::Idle }, now);
        if live {
            // 許可の問い（サーバーは印 l の会話にだけ出す）
            msg(&mut b.pcs[0].st, Msg::CliPerm { lid: lid.clone(), rid: Some("p1".into()), text: "Bash\techo hi".into() }, now);
        }
        if with_can {
            msg(&mut b.pcs[0].st, proto::parse(row[3]).expect("表の can の行が読めない"), now);
        }
        let legacy_slash = row[5] == "1";
        let caps = b.caps(Some(&lid));
        let st = &mut b.pcs[0].st;
        let open = caps.can_send;
        let detail = st.detail(&lid, 0).expect("会話の詳細");
        let perm = detail.blocks.iter().any(|x| matches!(&x.kind, m::BlockKind::Permission(p) if p.answer.is_none()));
        let topen = detail.handoffs.contains(&m::HandoffAction::OpenTerminal { pc_id: "a".into() });
        let slash = open && legacy_slash && st.slash_kind(&lid) != pc::SlashKind::None;
        let stop = st.act_stop(&lid).iter().any(|e| matches!(e, Effect::Send(_)));
        // 「プロジェクトへ移動」: サーバーが proj を言う時、一覧に出したカードは**どの種類でも**入れられる（種類ごとの鍵は無い・`can` の語 proj が全種類のカードに付く）
        let proj = st.proj_view().is_some_and(|v| v.live && !v.blocked.contains(&lid));
        // 「アーカイブ」も同じ（サーバーが arch を言う時、一覧に出したカードはどの種類でもアーカイブできる）
        let arch = st.arch_view().is_some_and(|v| v.live && !v.blocked.contains(&lid));
        // 選択肢の問い（AskUserQuestion・判断の箱）: サーバーが replies のカードで出す物は、どの種類の会話でも今のカードで描ける（種類ごとの分岐は無い）
        let ask_reply = |id: u64, kind: proto::ReplyKind| proto::Reply {
            id,
            kind,
            at: 1,
            mark: 'b',
            title: "会話".into(),
            summary: "要約".into(),
            question: "どれにする？".into(),
            body: String::new(),
            options: vec!["案1".into(), "案2".into()],
        };
        msg(st, Msg::ReplyMeta { id: 71, conv: proto::ReplyConv::Lid(lid.clone()), notes: vec![] }, now);
        msg(st, Msg::Reply(ask_reply(71, proto::ReplyKind::Ask)), now);
        msg(st, Msg::ReplyMeta { id: 72, conv: proto::ReplyConv::Lid(lid.clone()), notes: vec![] }, now);
        msg(st, Msg::Reply(ask_reply(72, proto::ReplyKind::WrapUp)), now);
        msg(st, Msg::Replies(vec![72, 71]), now);
        let d = st.detail(&lid, 0).expect("会話の詳細");
        let ask = d.blocks.iter().any(|x| matches!(&x.kind, m::BlockKind::Ask(c) if c.id == "reply-71" && c.questions[0].options.len() == 2))
            && d.blocks.iter().any(|x| matches!(&x.kind, m::BlockKind::Reply(r) if r.id == "reply-72" && r.options.len() == 2));
        vec![
            ("send".into(), caps.can_send.to_string()),
            ("read_only".into(), caps.cli_read_only.to_string()), // 裏でない CLI の会話の訳（状態の訳は can を見ない）
            ("files".into(), (open && caps.can_files).to_string()),
            ("slash".into(), slash.to_string()),
            ("topen".into(), topen.to_string()),
            ("perm".into(), perm.to_string()),
            ("stop".into(), stop.to_string()),
            ("proj".into(), proj.to_string()),
            ("arch".into(), arch.to_string()),
            ("ask".into(), ask.to_string()),
        ]
    }

    /// カードの種類 × 印 × caps → サーバーの `can` の一本の表。PC 版は「can あり」と「can 無し（今のまま）」で全部の判断が一致する
    /// （一致しないのは、改善寄りで報告済みの物だけ＝`known_change`）。
    #[test]
    fn the_receivers_can_table_changes_nothing_the_marks_already_say_except_the_reported_ones() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../pc-remote/testdata/can_table.tsv");
        let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("表が読めない {path}: {e}"));
        let known_change = |row: &str, ro: bool, key: &str, from: &str, to: &str| {
            let kind = row.split('|').next().unwrap_or("");
            match key {
                // 読むだけのカード（印 o だけ・サーバーが送る道を言わない）は、今は入力欄を出して打たせ、サーバーが断っていた。can が send を言わないカードは打てない形にして訳を出す（📎 も一緒に閉じる）
                "send" | "files" => ro && from == "true" && to == "false",
                // ターミナルで続けられないカードには「ターミナルで開く」のボタンを出さない（今は出して、押すとサーバーが断る）
                "topen" => matches!(kind, "agy_ro" | "orca" | "live_acp" | "agy_perm"),
                // 止められないカードには止めるボタンを出さない（今は印 l だけで出す）。Orca の Codex の許可待ちはサーバーの stop が idle を返すだけ（Orca の画面で止める）
                // 止まっている Claude の CLI の会話（cli_resume＝送ると起こし直す）は動いていない＝止めるボタンは出さない（印 b だけの今は出して、押すとサーバーが gone を返す）。Orca のターミナルの中の対話の会話（cli_orcaterm＝送ると orca terminal send で打ち込む）も同じ（サーバーに止める口が無い）
                "stop" => matches!(kind, "agy_perm" | "orcacx_perm" | "cli_resume" | "cli_orcaterm") || row.starts_with("bg_hook|clisay=0|"),
                _ => false,
            }
        };
        let (mut rows, mut kinds, mut changed) = (0, std::collections::BTreeSet::new(), std::collections::BTreeMap::<String, Vec<String>>::new());
        let mut unexpected: Vec<String> = vec![];
        for line in text.lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
            let c: Vec<&str> = line.split('\t').collect();
            assert_eq!(c.len(), 6, "表の行は 6 列: {line}");
            let ro = matches!(proto::parse(c[2]), Some(Msg::Sessions(l)) if l[0].ro);
            let (base, got) = (table_judge(&c, false), table_judge(&c, true));
            assert_eq!(base.len(), got.len());
            for ((k, a), (_, z)) in base.iter().zip(&got) {
                if a != z {
                    changed.entry(c[0].to_owned()).or_default().push(format!("{k} [{a} -> {z}]"));
                    if !known_change(c[0], ro, k, a, z) {
                        unexpected.push(format!("{} {k}: {a} -> {z}", c[0]));
                    }
                }
            }
            rows += 1;
            kinds.insert(c[0].split('|').next().unwrap_or("").to_owned());
        }
        assert!(rows >= 100 && kinds.len() >= 13, "表の行・札の種類が十分: {rows}・{}", kinds.len());
        if std::env::var("CAN_TABLE_REPORT").is_ok() {
            for (k, v) in &changed {
                eprintln!("変わる: {k} {v:?}");
            }
        }
        assert!(unexpected.is_empty(), "can で今と見た目が変わる（改善寄りと報告済みの物ではない）: {unexpected:#?}");
    }

    /// 手で分けるプロジェクト: サーバーの表の**全部のカードの種類**（Claude のアプリ・CLI・裏・Codex・Antigravity・ACP・Orca…）の `can` に語 `proj` があり、
    /// PC 版が「プロジェクトへ移動」を出す（種類ごとの分岐は無い・AGENTS.md「Wa-Ai の機能は全部の AI・全部の会話で」）。`can` が来ていないカードも同じ（塞がない）。
    #[test]
    fn every_kind_of_conversation_in_the_can_table_can_be_moved_to_a_project() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../pc-remote/testdata/can_table.tsv");
        let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("表が読めない {path}: {e}"));
        let (mut rows, mut kinds) = (0, std::collections::BTreeSet::new());
        for line in text.lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
            let c: Vec<&str> = line.split('\t').collect();
            for with_can in [false, true] {
                let proj = table_judge(&c, with_can).into_iter().find(|(k, _)| k == "proj").map(|(_, v)| v);
                assert_eq!(proj.as_deref(), Some("true"), "{}（can の行 {with_can}）は移せない: {}", c[0], c[3]);
            }
            let words = c[3].split(' ').nth(2).unwrap_or("");
            assert!(words.split(',').any(|w| w == "proj"), "{} の can の行に語 proj が無い: {}", c[0], c[3]);
            rows += 1;
            kinds.insert(c[0].split('|').next().unwrap_or("").to_owned());
        }
        assert!(rows >= 100 && kinds.len() >= 13, "表の行・札の種類が十分: {rows}・{}", kinds.len());
    }

    /// 会話のアーカイブ: サーバーの表の**全部のカードの種類**の `can` に語 `arch` があり、PC 版が「アーカイブ」を出す（種類ごとの分岐は無い）。`can` が来ていないカードも同じ。
    #[test]
    fn every_kind_of_conversation_in_the_can_table_can_be_archived() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../pc-remote/testdata/can_table.tsv");
        let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("表が読めない {path}: {e}"));
        let (mut rows, mut kinds) = (0, std::collections::BTreeSet::new());
        for line in text.lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
            let c: Vec<&str> = line.split('\t').collect();
            for with_can in [false, true] {
                let arch = table_judge(&c, with_can).into_iter().find(|(k, _)| k == "arch").map(|(_, v)| v);
                assert_eq!(arch.as_deref(), Some("true"), "{}（can の行 {with_can}）はアーカイブできない: {}", c[0], c[3]);
            }
            let words = c[3].split(' ').nth(2).unwrap_or("");
            assert!(words.split(',').any(|w| w == "arch"), "{} の can の行に語 arch が無い: {}", c[0], c[3]);
            rows += 1;
            kinds.insert(c[0].split('|').next().unwrap_or("").to_owned());
        }
        assert!(rows >= 100 && kinds.len() >= 13, "表の行・札の種類が十分: {rows}・{}", kinds.len());
    }

    /// 選択肢の問い（AskUserQuestion・判断の箱）: サーバーの表の**全部のカードの種類**（Claude のアプリ・CLI・裏・Codex・Antigravity・ACP・Orca…）で、
    /// replies のカードが今の質問のカード・返事のボタンになる（種類ごとの分岐は無い・`can` が来ていないカードも同じ・AGENTS.md「Wa-Ai の機能は全部の AI・全部の会話で」）。
    #[test]
    fn every_kind_of_conversation_in_the_can_table_shows_a_question_card_for_a_replies_card() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../pc-remote/testdata/can_table.tsv");
        let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("表が読めない {path}: {e}"));
        let (mut rows, mut kinds) = (0, std::collections::BTreeSet::new());
        for line in text.lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
            let c: Vec<&str> = line.split('\t').collect();
            for with_can in [false, true] {
                let ask = table_judge(&c, with_can).into_iter().find(|(k, _)| k == "ask").map(|(_, v)| v);
                assert_eq!(ask.as_deref(), Some("true"), "{}（can の行 {with_can}）は問いのカードが出ない", c[0]);
            }
            rows += 1;
            kinds.insert(c[0].split('|').next().unwrap_or("").to_owned());
        }
        assert!(rows >= 100 && kinds.len() >= 13, "表の行・札の種類が十分: {rows}・{}", kinds.len());
    }

    /// サーバーの `can` が `send` を言わない会話の、打てない訳は「接続」ではなく送信の許可（スマホの `ComposerGate.NO_SEND` と同じ字）。
    /// 裏でない CLI の会話（印 o だけ）の訳は今のまま（`cli_read_only`）・つながっていない時も今まで通り。
    #[test]
    fn the_reason_for_not_typing_tells_can_from_the_cli_state_from_the_connection() {
        let now = Instant::now();
        let mut b = bridge(&["a"]);
        b.pcs[0].st.on_event(Event::State(State::Up), now);
        let mut c = caps_all();
        c.0.extend(["clisay", "clicap"].map(String::from));
        b.pcs[0].st.on_event(Event::Msg(Msg::Caps(c)), now);
        let mut app = session(LID, "アプリ", 5);
        (app.agent, app.live) = (false, false);
        let mut old = session(LID2, "裏でない CLI", 4);
        (old.ro, old.say, old.agent, old.live) = (true, false, false, false);
        msg(&mut b.pcs[0].st, Msg::Sessions(vec![app, old]), now);
        let can = |lid: &str, words: &str| proto::parse(&format!("can {lid} {words}")).unwrap();
        // can が来ていない・send を言う: 今まで通り打てる（訳は要らない）
        assert!(b.caps(Some(LID)).can_send && !b.caps(Some(LID)).send_closed_by_can);
        msg(&mut b.pcs[0].st, can(LID, "send,slash"), now);
        assert!(b.caps(Some(LID)).can_send && !b.caps(Some(LID)).send_closed_by_can);
        // send を言わない: 打てない・訳は送信の許可
        msg(&mut b.pcs[0].st, can(LID, "slash"), now);
        let k = b.caps(Some(LID));
        assert!(!k.can_send && k.send_closed_by_can && !k.cli_read_only, "{k:?}");
        assert_eq!(k.cannot_send_reason(), m::no_send());
        assert_eq!(m::no_send(), "この会話には送信できません（PC 側が送信を許可していません）", "スマホの ComposerGate.NO_SEND と同じ字");
        // 裏でない CLI の会話: can が send を言わなくても、訳は今のまま（待機中の CLI にだけ送れます）
        msg(&mut b.pcs[0].st, can(LID2, "topen"), now);
        let o = b.caps(Some(LID2));
        assert!(!o.can_send && o.cli_read_only && !o.send_closed_by_can, "{o:?}");
        assert_eq!(o.cannot_send_reason(), "この会話には今は送れません（バックグラウンドで待機中の CLI の会話にだけ送れます）");
        // つながっていない・知らない会話: 今まで通り
        let none = b.caps(Some("local_0000000c-0000-4000-8000-00000000000c"));
        assert!(!none.send_closed_by_can);
        assert_eq!(m::Caps { can_send: false, ..m::Caps::default() }.cannot_send_reason(), "この接続では打てません");
    }

    #[test]
    fn an_unreadable_registration_starts_real_with_no_pcs_and_says_why_in_the_band() {
        let mut b = Bridge::boot_failed(Arc::new(|| {}), Arc::new(Recorder(Mutex::new(vec![]))), "pcs.json が壊れています".to_owned());
        let (mut ui, mut model) = (UiState::new(None), Model::default());
        let p = b.pump(&mut model, &mut ui, 0, false);
        assert!(p.changed && model.pcs.is_empty(), "偽のデータでなく PC 0 台");
        assert_eq!(ui.notice.as_deref(), Some("登録が読めません: pcs.json が壊れています"));
        // 失敗の帯は時間で消えない
        std::thread::sleep(Duration::from_millis(50));
        b.pump(&mut model, &mut ui, 0, false);
        assert_eq!(ui.notice.as_deref(), Some("登録が読めません: pcs.json が壊れています"));
        // 1 台だけ鍵が戻せなかった時（from_store が持たせる訳）も同じ帯
        let mut b = bridge(&["a"]);
        b.startup_note = Some("own: 鍵を戻せません".to_owned());
        let mut ui = UiState::new(None);
        b.pump(&mut model, &mut ui, 0, false);
        assert_eq!(ui.notice.as_deref(), Some("登録が読めません: own: 鍵を戻せません"));
    }

    #[test]
    fn usage_is_kept_per_pc_with_the_window_names_the_receiver_sent() {
        let now = Instant::now();
        let mut b = bridge(&["a", "b"]);
        let w = |l: &str, p: f64| proto::Win { label: l.into(), pct: p, reset: None };
        let u = |wins: Vec<proto::Win>| proto::Usage { at: 5, src: 'l', wins };
        // a は「5時間」「週」・b は別の名前の枠（決め打ちしない）
        msg(&mut b.pcs[0].st, Msg::Usage(u(vec![w("5時間", 42.0), w("週", 71.0)])), now);
        msg(&mut b.pcs[1].st, Msg::Usage(u(vec![w("月", 9.0)])), now);
        let by_pc = b.pc_usage();
        let names = |pc: &str| by_pc[pc][0].wins.iter().map(|x| (x.label.as_str(), x.percent)).collect::<Vec<_>>();
        assert_eq!(by_pc["a"][0].name, "Claude");
        assert_eq!(names("a"), vec![("5時間", 42.0), ("週", 71.0)]);
        assert_eq!(names("b"), vec![("月", 9.0)], "PC ごとに別の値・受け口の名前のまま");
        // 全部の PC を混ぜた `accounts` は今までどおり（サイドバー用）
        assert_eq!(b.accounts().len(), 1);
    }

    #[test]
    fn the_sidebar_accounts_show_only_the_windows_the_plan_returned() {
        let w = |l: &str, p: f64| proto::Win { label: l.into(), pct: p, reset: Some(9) };
        let u = |wins: Vec<proto::Win>| proto::Usage { at: 5, src: 'l', wins };
        // Max・Pro の形: 5時間・週・Fable
        let a = account_of("Claude", &u(vec![w("5-hour limit", 40.0), w("Weekly · all models", 20.0), w("Weekly · Fable", 5.0)]));
        assert_eq!(a.five_hour.map(|q| q.percent), Some(40.0));
        assert_eq!(a.week.map(|q| q.percent), Some(20.0));
        assert_eq!(a.others.iter().map(|(l, q)| (l.as_str(), q.percent)).collect::<Vec<_>>(), vec![("Weekly · Fable", 5.0)]);
        // Ultra の形: 5時間は無い＝空のまま（Fable を5時間の欄へ繰り上げない）
        let a = account_of("Claude", &u(vec![w("Weekly · all models", 20.0), w("Weekly · Fable", 5.0)]));
        assert_eq!(a.five_hour, None, "5時間が無いプランで、ほかの枠を5時間へ繰り上げない");
        assert_eq!(a.week.map(|q| q.percent), Some(20.0));
        assert_eq!(a.others.len(), 1);
        // 週も無い（日・月だけ）: どちらの欄にも繰り上げず、そのまま並ぶ
        let a = account_of("Codex", &u(vec![w("日", 3.0), w("月", 9.0)]));
        assert_eq!((a.five_hour, a.week), (None, None));
        assert_eq!(a.others.len(), 2);
    }

    /// `usage2` の 1 群（`<読んだ時刻>:<元>:<枠の名前 b64>,<割合>,<戻る時刻|->:…`）。
    fn group(wins: &[(&str, f64)]) -> String {
        let b64 = |s: &str| proto::cmd_csay("local_0000000a-0000-4000-8000-00000000000a", s, false).unwrap().split(' ').nth(2).unwrap().to_owned();
        let w: Vec<String> = wins.iter().map(|(l, p)| format!("{},{p},-", b64(l))).collect();
        format!("1700000000000:l:{}", w.join(":"))
    }

    #[test]
    fn the_status_bar_usage_is_only_the_selected_agents_group_with_every_window_of_it() {
        let now = Instant::now();
        let mut b = bridge(&["a"]);
        let line = format!(
            "usage2 {} {} {}",
            group(&[("5時間", 42.0), ("週", 71.0)]),
            group(&[("5時間", 8.0), ("週", 23.0)]),
            group(&[("Gemini 5時間", 31.0), ("Gemini 週", 12.5), ("Claude/GPT 5時間", 7.0), ("Claude/GPT 週", 3.0)])
        );
        msg(&mut b.pcs[0].st, proto::parse(&line).expect("usage2 の行"), now);
        let by_pc = b.pc_usage();
        let model = Model { pc_usage: by_pc, ..Model::default() };
        let labels = |ai: &m::AiKind| model.usage_of("a", ai).map(|u| u.wins.iter().map(|w| format!("{} {}", w.label, w.percent)).collect::<Vec<_>>());
        assert_eq!(labels(&m::AiKind::Claude), Some(vec!["5時間 42".to_owned(), "週 71".to_owned()]), "Claude は Claude の群だけ");
        assert_eq!(labels(&m::AiKind::Codex), Some(vec!["5時間 8".to_owned(), "週 23".to_owned()]));
        assert_eq!(
            labels(&m::AiKind::Antigravity),
            Some(vec!["Gemini 5時間 31".to_owned(), "Gemini 週 12.5".to_owned(), "Claude/GPT 5時間 7".to_owned(), "Claude/GPT 週 3".to_owned()]),
            "Antigravity は 3 つ目の群の全部の枠"
        );
        assert_eq!(model.usage_of("a", &m::AiKind::Local), None);
        // 古いサーバーの名前（外部 …）も同じ群の枠としてそのまま出す
        let old = format!("usage2 {} - {}", group(&[("5時間", 1.0)]), group(&[("Gemini 5時間", 5.0), ("外部 5時間", 6.0), ("外部 週", 7.0)]));
        msg(&mut b.pcs[0].st, proto::parse(&old).unwrap(), now);
        let model = Model { pc_usage: b.pc_usage(), ..Model::default() };
        assert_eq!(model.usage_of("a", &m::AiKind::Antigravity).map(|u| u.wins.len()), Some(3));
        assert_eq!(model.usage_of("a", &m::AiKind::Codex).map(|u| u.wins.len()), Some(2), "読めない群（-）は前の値を残す");
    }

    /// 表は PC ごと・接続ごと。2台のサーバーで混ざらず、使用量はその会話の PC の表の群で引き、切れたらその PC だけ今までの引き方へ戻る。
    #[test]
    fn the_table_is_kept_per_pc_and_picks_usage_by_the_conversations_pc() {
        let now = Instant::now();
        let mut b = bridge(&["a", "b"]);
        let mut clicap = caps_all();
        clicap.0.push("clicap".into());
        for p in &mut b.pcs {
            p.st.on_event(Event::State(State::Up), now);
            p.st.on_event(Event::Msg(Msg::Caps(clicap.clone())), now);
        }
        let line = format!("usage2 {} {} {}", group(&[("5時間", 42.0)]), group(&[("5時間", 8.0)]), group(&[("Gemini 5時間", 31.0)]));
        for p in &mut b.pcs {
            msg(&mut p.st, proto::parse(&line).expect("usage2 の行"), now);
        }
        // a だけ表を言う（Claude の会話の使用量は codex の群・Codex は無し）・b は言わない（古いサーバー）
        for l in ["cap ccli usg=codex pd_auto_t=aGVsbG8", "cap xcli usg=-"] {
            msg(&mut b.pcs[0].st, proto::parse(l).expect("cap の行"), now);
        }
        let by_pc = b.ai_caps();
        assert_eq!(by_pc.keys().collect::<Vec<_>>(), ["a"], "表を言わない PC は入らない");
        let model = Model { pc_usage: b.pc_usage(), ai_caps: by_pc, ..Model::default() };
        let pct = |pc: &str, ai: &m::AiKind| model.usage_of(pc, ai).map(|u| u.wins[0].percent);
        assert_eq!((pct("a", &m::AiKind::Claude), pct("a", &m::AiKind::Codex)), (Some(8.0), None));
        assert_eq!((pct("b", &m::AiKind::Claude), pct("b", &m::AiKind::Codex)), (Some(42.0), Some(8.0)), "b は a の表に引きずられない");
        assert_eq!(model.ai_caps["a"].perm_desc("ccli", "auto"), Some("hello"));
        // b も別の表を言っても a のと混ざらない
        msg(&mut b.pcs[1].st, proto::parse("cap ccli usg=agy").unwrap(), now);
        let model = Model { pc_usage: b.pc_usage(), ai_caps: b.ai_caps(), ..Model::default() };
        assert_eq!(model.usage_of("b", &m::AiKind::Claude).map(|u| u.wins[0].percent), Some(31.0));
        assert_eq!(model.usage_of("a", &m::AiKind::Claude).map(|u| u.wins[0].percent), Some(8.0));
        // a が切れたら a の表だけ捨てる（b は残る）
        b.pcs[0].st.on_event(Event::State(State::Down), now);
        let model = Model { pc_usage: b.pc_usage(), ai_caps: b.ai_caps(), ..Model::default() };
        assert_eq!(model.ai_caps.keys().collect::<Vec<_>>(), ["b"]);
        assert_eq!(model.usage_of("a", &m::AiKind::Claude).map(|u| u.wins[0].percent), Some(42.0), "表が無ければ名前の一致へ戻る");
        assert_eq!(model.usage_of("b", &m::AiKind::Claude).map(|u| u.wins[0].percent), Some(31.0));
    }

    /// 見せた中身と今の問いが違う答えは送らない（番が同じでも）。
    #[test]
    fn perm_an_answer_for_different_content_is_not_sent() {
        for (text, action) in [
            ("Bash\trm -r build", Action::Perm { session: LID.to_owned(), card_id: "p12".to_owned(), answer: m::PermAnswer::Allow, mark: m::content_mark(&["Bash", "ls"]) }),
            ("ExitPlanMode\t# new plan", Action::Plan { session: LID.to_owned(), card_id: "p12".to_owned(), answer: m::PlanAnswer::Approve, mark: m::content_mark(&["# old plan"]) }),
        ] {
            let mut b = bridge(&["a"]);
            let now = Instant::now();
            b.pcs[0].st.on_event(Event::State(State::Up), now);
            b.pcs[0].st.on_event(Event::Msg(Msg::Caps(caps_all())), now);
            msg(&mut b.pcs[0].st, Msg::Sessions(vec![session(LID, "会話A", 5)]), now);
            msg(&mut b.pcs[0].st, Msg::ConvStart { lid: LID.into(), epoch: 1 }, now);
            msg(&mut b.pcs[0].st, Msg::CliPerm { lid: LID.into(), rid: Some("p12".into()), text: text.into() }, now);
            let (mut ui, mut model) = (UiState::new(None), Model::default());
            ui.push(action);
            b.pump(&mut model, &mut ui, 0, false);
            let c = &b.state("a").unwrap().convs[LID];
            assert_eq!(c.perm.as_ref().map(|p| p.1.as_str()), Some(text), "問いは答え未了のまま");
            assert!(c.perm_waits.is_empty() && c.done_cards.is_empty(), "答えを作らない");
            assert!(ui.notice.as_deref().is_some_and(|n| n.contains("内容が変わりました")), "{:?}", ui.notice);
        }
    }

    /// 返事のカードも同じ: 問いか選択肢が替わっていたら送らない。
    #[test]
    fn perm_a_reply_for_a_changed_question_is_not_sent() {
        let mut b = bridge(&["a"]);
        let now = Instant::now();
        b.pcs[0].st.on_event(Event::State(State::Up), now);
        b.pcs[0].st.on_event(Event::Msg(Msg::Caps(caps_all())), now);
        msg(&mut b.pcs[0].st, Msg::Sessions(vec![session(LID, "会話A", 5)]), now);
        let mut r = super::pc::reply_for_tests(9);
        r.question = "全部消してもよいですか？".into();
        r.options = vec!["はい".into()];
        msg(&mut b.pcs[0].st, Msg::Reply(r), now);
        let (mut ui, mut model) = (UiState::new(None), Model::default());
        ui.push(Action::Reply { session: LID.to_owned(), card_id: "reply-9".to_owned(), text: "はい".to_owned(), mark: m::reply_mark("保存してもよいですか？", &["はい".to_owned()]) });
        b.pump(&mut model, &mut ui, 0, false);
        assert!(ui.notice.as_deref().is_some_and(|n| n.contains("内容が変わりました")), "{:?}", ui.notice);
        assert!(b.pcs[0].st.reply_changed("reply-9", m::reply_mark("保存してもよいですか？", &["はい".to_owned()])));
        assert!(!b.pcs[0].st.reply_changed("reply-9", m::reply_mark("全部消してもよいですか？", &["はい".to_owned()])), "同じ中身は通す");
    }

    /// カードがもう無ければ送らない（返事がふつうの発言として会話へ入らない）。
    #[test]
    fn perm_a_reply_for_a_card_that_is_gone_is_not_sent() {
        let mut b = bridge(&["a"]);
        let now = Instant::now();
        b.pcs[0].st.on_event(Event::State(State::Up), now);
        b.pcs[0].st.on_event(Event::Msg(Msg::Caps(caps_all())), now);
        msg(&mut b.pcs[0].st, Msg::Sessions(vec![session(LID, "会話A", 5)]), now);
        let (mut ui, mut model) = (UiState::new(None), Model::default());
        ui.push(Action::Reply { session: LID.to_owned(), card_id: "reply-9".to_owned(), text: "はい".to_owned(), mark: m::reply_mark("保存してもよいですか？", &["はい".to_owned()]) });
        b.pump(&mut model, &mut ui, 0, false);
        assert!(ui.notice.as_deref().is_some_and(|n| n.contains("内容が変わりました")), "{:?}", ui.notice);
        let st = &b.pcs[0].st;
        assert!(st.say_wait.is_empty() && st.convs.get(LID).is_none_or(|c| c.done_cards.is_empty()), "送っていない");
    }

    /// 質問の答えも、送る直前に問いと選択肢を照らす（見出しは照らさない）。
    #[test]
    fn perm_an_ask_answer_for_a_changed_question_is_not_sent() {
        let ask = |question: &str, label: &str| {
            let q = m::AskQuestion { header: "見出しは何でもよい".into(), question: question.into(), options: vec![m::AskOption { label: label.into(), description: String::new() }], multi: false, allow_other: false };
            m::ask_mark(&[q])
        };
        for (mark, sent) in [(ask("消してもよいですか？", "はい"), true), (ask("保存してもよいですか？", "はい"), false), (ask("消してもよいですか？", "いいえ"), false)] {
            let mut b = bridge(&["a"]);
            let now = Instant::now();
            b.pcs[0].st.on_event(Event::State(State::Up), now);
            b.pcs[0].st.on_event(Event::Msg(Msg::Caps(caps_all())), now);
            msg(&mut b.pcs[0].st, Msg::Sessions(vec![session(LID, "会話A", 5)]), now);
            let mut r = super::pc::reply_for_tests(9);
            r.kind = proto::ReplyKind::Ask;
            r.question = "消してもよいですか？".into();
            r.options = vec!["はい".into()];
            msg(&mut b.pcs[0].st, Msg::Reply(r), now);
            let (mut ui, mut model) = (UiState::new(None), Model::default());
            ui.push(Action::Ask { session: LID.to_owned(), card_id: "reply-9".to_owned(), answers: vec![m::AskAnswer { chosen: vec![0], other: None }], mark });
            b.pump(&mut model, &mut ui, 0, false);
            // 試験のサーバーは行を運べない＝照らしを通った答えは「送れませんでした」まで行く
            assert_eq!(ui.notice.as_deref().is_some_and(|n| n.contains("内容が変わりました")), !sent, "{:?}", ui.notice);
        }
    }

    #[test]
    fn a_permission_answer_the_link_could_not_carry_gives_the_card_back() {
        let mut b = bridge(&["a"]);
        let now = Instant::now();
        b.pcs[0].st.on_event(Event::State(State::Up), now);
        b.pcs[0].st.on_event(Event::Msg(Msg::Caps(caps_all())), now);
        msg(&mut b.pcs[0].st, Msg::Sessions(vec![session(LID, "会話A", 5)]), now);
        msg(&mut b.pcs[0].st, Msg::ConvStart { lid: LID.into(), epoch: 1 }, now);
        msg(&mut b.pcs[0].st, Msg::CliPerm { lid: LID.into(), rid: Some("p12".into()), text: "Bash	ls".into() }, now);
        // 状態は「つながっている」が、スレッドはまだ上がっていない（Link::send は false）
        let (mut ui, mut model) = (UiState::new(None), Model::default());
        ui.push(Action::Perm { session: LID.to_owned(), card_id: "p12".to_owned(), answer: m::PermAnswer::Allow, mark: m::content_mark(&["Bash", "ls"]) });
        b.pump(&mut model, &mut ui, 0, false);
        let c = &b.state("a").unwrap().convs[LID];
        assert_eq!(c.perm.as_ref().map(|p| p.0.as_str()), Some("p12"), "答えが糸へ渡らなかった＝問いは答え未了のまま");
        assert!(c.perm_waits.is_empty() && c.done_cards.is_empty());
        assert!(ui.notice.as_deref().is_some_and(|n| n.contains("送れませんでした")), "{:?}", ui.notice);
    }

    // ------------------------------------------------------------ PC のターミナル（caps term2）

    /// つながった PC（`term2` を言うか）と、行を流す口。
    fn term_bridge(term2: bool) -> (Bridge, std::sync::mpsc::Sender<Event>, UiState, Model) {
        let mut b = bridge(&["a"]);
        let (tx, rx) = channel();
        b.pcs[0].rx = Some(rx);
        tx.send(Event::State(State::Up)).unwrap();
        let mut c = caps_all();
        if term2 {
            c.0.push("term2".into());
        }
        tx.send(Event::Msg(Msg::Caps(c))).unwrap();
        let (mut ui, mut model) = (UiState::new(None), Model::default());
        b.pump(&mut model, &mut ui, 0, false);
        (b, tx, ui, model)
    }

    fn sends(fx: &[(usize, Effect)]) -> Vec<String> {
        fx.iter().filter_map(|(_, e)| if let Effect::Send(c) = e { Some(c.clone()) } else { None }).collect()
    }

    #[test]
    fn listed_pcs_holds_only_the_pcs_that_have_received_a_conversation_list_even_an_empty_one() {
        let (mut b, tx, mut ui, mut model) = term_bridge(false);
        assert!(model.listed_pcs.is_empty(), "つないだだけで一覧はまだ");
        tx.send(Event::Msg(Msg::Sessions(vec![]))).unwrap();
        b.pump(&mut model, &mut ui, 0, false);
        assert_eq!(model.listed_pcs, ["a".to_owned()].into_iter().collect::<HashSet<_>>(), "会話 0 本の一覧でも受け取った");
        tx.send(Event::State(State::Down)).unwrap();
        b.pump(&mut model, &mut ui, 0, false);
        assert!(model.listed_pcs.contains("a"), "つながりが切れても、受け取った事は変わらない");
    }

    /// 会話の続きを開く頼み（`tconv`）が、送ってよい命令の関所（`Caps::allows`）を通って本当に出る（以前は関所に足し忘れて出ていなかった）。
    #[test]
    fn continuing_a_chat_in_the_terminal_really_sends_tconv_only_to_a_server_that_says_it() {
        let lid = "local_00000000-0000-4000-8000-000000000001";
        let open = || Action::TermOpen { pc_id: "a".into(), conv: Some(lid.into()), cols: 90, rows: 30 };
        let now = Instant::now();
        let (mut b, ..) = term_bridge(true);
        assert!(sends(&b.handle(open(), now)).is_empty(), "tconv を言わない受け口へは送らない");
        for p in &mut b.pcs {
            p.st.caps.as_mut().unwrap().0.push("tconv".into());
        }
        assert_eq!(sends(&b.handle(open(), now)), [format!("tconv 2 {lid} 90 30")]);
    }

    #[test]
    fn terminal_opens_types_and_ends_on_a_server_that_says_term2() {
        let (mut b, tx, mut ui, mut model) = term_bridge(true);
        assert_eq!(model.term_pcs, vec!["a".to_owned()], "term2 を言う PC だけ");
        let now = Instant::now();
        assert_eq!(sends(&b.handle(Action::TermOpen { pc_id: "a".into(), conv: None, cols: 100, rows: 30 }, now)), ["tnew 1 - 100 30"]);
        tx.send(Event::Msg(Msg::TtyOk { num: 1, how: "conpty".into() })).unwrap();
        tx.send(Event::Msg(Msg::TtyOut { num: 1, data: b"\x1b[32mPS C:\\>\x1b[0m hi\r\n".to_vec() })).unwrap();
        tx.send(Event::Msg(Msg::TtyOut { num: 9, data: b"other".to_vec() })).unwrap(); // 番が違う＝捨てる
        b.pump(&mut model, &mut ui, 0, false);
        let green = pc_core::screen::Attr { fg: pc_core::screen::Color::Idx(2), ..Default::default() };
        let cursor = pc_core::screen::Attr { reverse: true, ..Default::default() };
        let spans = vec![
            pc_core::screen::Span { len: 7, attr: green },
            pc_core::screen::Span { len: 4, attr: Default::default() },
            pc_core::screen::Span { len: 1, attr: cursor },
        ];
        assert_eq!(
            model.term,
            Some(m::TermView { pc_id: "a".into(), text: "PS C:\\> hi\n ".into(), spans, state: m::TermState::Open, modes: Default::default() }),
            "色は続きで渡す・開いている間はカーソル（次の行の頭）を反転で描く"
        );
        assert_eq!(sends(&b.handle(Action::TermInput { pc_id: "a".into(), text: "dir".into() }, now)), ["tin 1 ZGlyDQ"], "最後に Enter（dir\\r）");
        // 直接入力: キーはそのまま（Enter を足さない）・相手が頼んだ型を渡す
        assert_eq!(sends(&b.handle(Action::TermKeys { pc_id: "a".into(), text: "\x1b[A".into() }, now)), ["tin 1 G1tB"], "↑ は ESC[A のまま");
        assert_eq!(sends(&b.handle(Action::TermKeys { pc_id: "a".into(), text: "\x12".into() }, now)), ["tin 1 Eg"], "Ctrl+R");
        assert!(sends(&b.handle(Action::TermKeys { pc_id: "a".into(), text: String::new() }, now)).is_empty(), "空は送らない");
        tx.send(Event::Msg(Msg::TtyOut { num: 1, data: b"\x1b[?2004h".to_vec() })).unwrap();
        b.pump(&mut model, &mut ui, 0, false);
        assert!(model.term.as_ref().is_some_and(|t| t.modes.bracketed_paste), "型だけの出力でも画面へ渡す");
        assert_eq!(sends(&b.handle(Action::TermCtrlC { pc_id: "a".into() }, now)), ["tin 1 Aw"], "\\x03");
        tx.send(Event::Msg(Msg::TtyEnd { num: 1, code: 0 })).unwrap();
        b.pump(&mut model, &mut ui, 0, false);
        assert_eq!(model.term.as_ref().map(|t| t.state.clone()), Some(m::TermState::Closed("終了しました（終了コード 0）".into())));
        assert_eq!(model.term.as_ref().map(|t| t.text.as_str()), Some("PS C:\\> hi"), "閉じても出力は残す");
        let fx = b.handle(Action::TermInput { pc_id: "a".into(), text: "dir".into() }, now);
        assert!(sends(&fx).is_empty(), "閉じた後は送らない");
        assert!(fx.iter().any(|(_, e)| matches!(e, Effect::Band(x) if x.text.contains("閉じています"))));
        assert!(sends(&b.handle(Action::TermClose { pc_id: "a".into() }, now)).is_empty(), "もう閉じている＝tclose は要らない");
        b.pump(&mut model, &mut ui, 0, false);
        assert_eq!(model.term, None);
    }

    #[test]
    fn terminal_reopen_closes_the_old_and_uses_a_new_number() {
        let (mut b, tx, mut ui, mut model) = term_bridge(true);
        let now = Instant::now();
        b.handle(Action::TermOpen { pc_id: "a".into(), conv: None, cols: 80, rows: 30 }, now);
        assert_eq!(sends(&b.handle(Action::TermOpen { pc_id: "a".into(), conv: None, cols: 80, rows: 30 }, now)), ["tclose 1", "tnew 2 - 80 30"]);
        tx.send(Event::Msg(Msg::TtyEnd { num: 1, code: -2 })).unwrap(); // 前の端末の終わり＝今のには効かない
        tx.send(Event::Msg(Msg::TtyOk { num: 2, how: "conpty".into() })).unwrap();
        b.pump(&mut model, &mut ui, 0, false);
        assert_eq!(model.term.as_ref().map(|t| t.state.clone()), Some(m::TermState::Open));
        assert_eq!(sends(&b.handle(Action::TermClose { pc_id: "a".into() }, now)), ["tclose 2"], "✕で PC の端末も閉じる");
    }

    #[test]
    fn terminal_is_closed_when_the_link_drops_or_the_window_is_minimized() {
        let (mut b, tx, mut ui, mut model) = term_bridge(true);
        let now = Instant::now();
        b.handle(Action::TermOpen { pc_id: "a".into(), conv: None, cols: 80, rows: 30 }, now);
        tx.send(Event::Msg(Msg::TtyOk { num: 1, how: "conpty".into() })).unwrap();
        tx.send(Event::State(State::Down)).unwrap();
        b.pump(&mut model, &mut ui, 0, false);
        assert_eq!(model.term.as_ref().map(|t| t.state.clone()), Some(m::TermState::Closed("つながりが切れたので閉じました".into())));
        assert!(model.term_pcs.is_empty(), "つながっていない PC は出さない");
        let (mut b, _tx, mut ui, mut model) = term_bridge(true);
        b.handle(Action::TermOpen { pc_id: "a".into(), conv: None, cols: 80, rows: 30 }, now);
        b.pump(&mut model, &mut ui, 0, true); // 最小化＝主の接続を閉じる
        assert_eq!(model.term.as_ref().map(|t| t.state.clone()), Some(m::TermState::Closed("ウィンドウを最小化したので閉じました".into())));
    }

    #[test]
    fn terminal_shows_closed_when_the_pc_is_gone_after_opening_was_asked() {
        // 開くのを頼んだ時に PC がもう無い＝「開いています…」のまま待たせず閉じた形
        let (mut b, _tx, mut ui, mut model) = term_bridge(true);
        let now = Instant::now();
        assert!(sends(&b.handle(Action::TermOpen { pc_id: "zz".into(), conv: None, cols: 80, rows: 30 }, now)).is_empty());
        b.pump(&mut model, &mut ui, 0, false);
        assert!(matches!(model.term.as_ref().map(|t| (&t.pc_id, &t.state)), Some((p, m::TermState::Closed(w))) if p == "zz" && w.contains("一覧にありません")), "{:?}", model.term);
        // 開いた後に登録を削除した＝閉じた形（出力は残す）
        let (mut b, tx, mut ui, mut model) = term_bridge(true);
        b.handle(Action::TermOpen { pc_id: "a".into(), conv: None, cols: 80, rows: 30 }, now);
        tx.send(Event::Msg(Msg::TtyOk { num: 1, how: "conpty".into() })).unwrap();
        tx.send(Event::Msg(Msg::TtyOut { num: 1, data: b"PS>".to_vec() })).unwrap();
        b.pump(&mut model, &mut ui, 0, false);
        ui.request_pc_removal("a", "a");
        b.pump(&mut model, &mut ui, 0, false);
        assert_eq!(model.term.as_ref().map(|t| t.state.clone()), Some(m::TermState::Closed("その PC の登録を削除したので閉じました".into())));
        assert_eq!(model.term.as_ref().map(|t| t.text.as_str()), Some("PS>"));
    }

    #[test]
    fn terminal_is_closed_with_tclose_when_the_screen_locks() {
        let (mut b, tx, mut ui, mut model) = term_bridge(true);
        let now = Instant::now();
        b.handle(Action::TermOpen { pc_id: "a".into(), conv: None, cols: 80, rows: 30 }, now);
        tx.send(Event::Msg(Msg::TtyOk { num: 1, how: "conpty".into() })).unwrap();
        b.pump(&mut model, &mut ui, 0, false);
        assert_eq!(sends(&b.screen_locked()), ["tclose 1"], "接続は残る＝PC の端末を閉じる");
        b.pump_locked(&mut model, &mut ui, 0, false, true);
        assert_eq!(model.term.as_ref().map(|t| t.state.clone()), Some(m::TermState::Closed("画面をロックしたので閉じました".into())));
        assert!(sends(&b.screen_locked()).is_empty(), "もう閉じている＝2 度は送らない");
    }

    #[test]
    fn terminal_resize_sends_tsize_only_while_open() {
        let (mut b, tx, mut ui, mut model) = term_bridge(true);
        let now = Instant::now();
        b.handle(Action::TermOpen { pc_id: "a".into(), conv: None, cols: 80, rows: 30 }, now);
        assert!(sends(&b.handle(Action::TermResize { pc_id: "a".into(), cols: 100, rows: 30 }, now)).is_empty(), "tok の前は送らない（受け口にまだ番が無い）");
        tx.send(Event::Msg(Msg::TtyOk { num: 1, how: "conpty".into() })).unwrap();
        b.pump(&mut model, &mut ui, 0, false);
        assert_eq!(sends(&b.handle(Action::TermResize { pc_id: "a".into(), cols: 100, rows: 30 }, now)), ["tsize 1 100 30"]);
        assert!(sends(&b.handle(Action::TermResize { pc_id: "a".into(), cols: 100, rows: 30 }, now)).is_empty(), "同じ大きさは送らない");
        b.handle(Action::TermClose { pc_id: "a".into() }, now);
        assert!(sends(&b.handle(Action::TermResize { pc_id: "a".into(), cols: 90, rows: 30 }, now)).is_empty(), "閉じた後は送らない");
    }

    #[test]
    fn terminal_view_is_rebuilt_only_when_the_text_changes() {
        let (mut b, tx, mut ui, mut model) = term_bridge(true);
        let now = Instant::now();
        b.handle(Action::TermOpen { pc_id: "a".into(), conv: None, cols: 80, rows: 30 }, now);
        tx.send(Event::Msg(Msg::TtyOk { num: 1, how: "conpty".into() })).unwrap();
        tx.send(Event::Msg(Msg::TtyOut { num: 1, data: b"\x1b[?9001h\x1b[2J\x1b[H".to_vec() })).unwrap();
        b.pump(&mut model, &mut ui, 0, false);
        assert_eq!(model.term.as_ref().map(|t| t.text.as_str()), Some(""), "最初の見える字までカーソルも描かない（画面は「接続中…」のまま）");
        tx.send(Event::Msg(Msg::TtyOut { num: 1, data: b"PS>".to_vec() })).unwrap();
        b.pump(&mut model, &mut ui, 0, false);
        assert_eq!(model.term.as_ref().map(|t| t.text.as_str()), Some("PS> "), "開いている間はカーソル（行の終わりの空白の四角）も");
        model.term.as_mut().unwrap().text = "marker".into(); // 作り直したかを見る印
        tx.send(Event::Msg(Msg::TtyOut { num: 1, data: b"\x1b[32m\x1b[0m\x1b[1;4H".to_vec() })).unwrap();
        b.pump(&mut model, &mut ui, 0, false);
        assert_eq!(model.term.as_ref().map(|t| t.text.as_str()), Some("marker"), "色だけ・同じ所へのカーソル＝作り直さない");
        tx.send(Event::Msg(Msg::TtyOut { num: 1, data: b"\x1b[1;2H".to_vec() })).unwrap();
        b.pump(&mut model, &mut ui, 0, false);
        assert_eq!(model.term.as_ref().map(|t| t.text.as_str()), Some("PS>"), "カーソルが動いた（← で行を直す）＝作り直す");
        tx.send(Event::Msg(Msg::TtyOut { num: 1, data: b"\x1b[1;4H x".to_vec() })).unwrap();
        b.pump(&mut model, &mut ui, 0, false);
        assert_eq!(model.term.as_ref().map(|t| t.text.as_str()), Some("PS> x "), "字が変わった＝作り直す");
    }

    #[test]
    fn terminal_refusals_are_shown_and_old_servers_get_nothing() {
        let (mut b, tx, mut ui, mut model) = term_bridge(true);
        let now = Instant::now();
        b.handle(Action::TermOpen { pc_id: "a".into(), conv: None, cols: 80, rows: 30 }, now);
        tx.send(Event::Msg(Msg::TtyErr { num: 1, word: "off".into() })).unwrap();
        b.pump(&mut model, &mut ui, 0, false);
        assert!(matches!(model.term.as_ref().map(|t| &t.state), Some(m::TermState::Closed(w)) if w.contains("受け付けていません")));
        // busy は開いたまま（帯で言う）
        let (mut b, tx, mut ui, mut model) = term_bridge(true);
        b.handle(Action::TermOpen { pc_id: "a".into(), conv: None, cols: 80, rows: 30 }, now);
        tx.send(Event::Msg(Msg::TtyOk { num: 1, how: "pipe".into() })).unwrap();
        tx.send(Event::Msg(Msg::TtyErr { num: 1, word: "busy".into() })).unwrap();
        b.pump(&mut model, &mut ui, 0, false);
        assert_eq!(model.term.as_ref().map(|t| t.state.clone()), Some(m::TermState::Open));
        assert!(ui.notice.as_deref().is_some_and(|n| n.contains("詰まっていて")), "{:?}", ui.notice);
        // term2 を言わないサーバー: ボタンも出さず、頼まれても送らない
        let (mut b, _tx, mut ui, mut model) = term_bridge(false);
        assert!(model.term_pcs.is_empty());
        assert!(sends(&b.handle(Action::TermOpen { pc_id: "a".into(), conv: None, cols: 80, rows: 30 }, now)).is_empty());
        b.pump(&mut model, &mut ui, 0, false);
        assert!(matches!(model.term.as_ref().map(|t| &t.state), Some(m::TermState::Closed(_))));
    }

    #[test]
    fn account_of_classifies_windows_structurally_and_ignores_other_owners() {
        let win = |label: &str, pct: f64| proto::Win { label: label.into(), pct, reset: None };
        let mixed = proto::Usage {
            at: 1_797_725_000_000,
            src: 'p',
            wins: vec![
                win("Weekly · Fable", 4.0),
                win("Weekly · all models", 63.0),
                win("Codex 5時間（12/20 08:30 時点）", 6.0),
                win("Antigravity Gemini 週（12/20 08:52 時点）", 19.6),
            ],
        };
        let acc = account_of("Claude", &mixed);
        assert_eq!(acc.five_hour, None, "他 AI（Codex）の 5 時間を Claude の 5 時間枠に入れない");
        assert_eq!(acc.week.map(|q| q.percent), Some(63.0), "モデル別の Fable より全体週枠を週欄へ");
        assert_eq!(acc.others.len(), 1, "他 AI の枠を Claude の others に混ぜない");
        assert_eq!(acc.others[0].0, "Weekly · Fable");
    }

    #[test]
    fn merge_accounts_prefers_own_groups_over_newer_mixed_parts() {
        let win = |label: &str, pct: f64| proto::Win { label: label.into(), pct, reset: None };
        let codex_own = proto::Usage { at: 1_000, src: 'c', wins: vec![win("5時間", 10.0), win("週", 30.0)] };
        let pi5_mixed = proto::Usage {
            at: 9_000,
            src: 'p',
            wins: vec![win("Weekly · all models", 63.0), win("Codex 5時間（12/20 08:30 時点）", 77.0), win("Antigravity Gemini 週（12/20 08:52 時点）", 19.6)],
        };
        let merged = merge_accounts(vec![("Codex".to_owned(), codex_own), ("Claude".to_owned(), pi5_mixed)]);
        let codex = &merged.iter().find(|(n, _)| n == "Codex").expect("Codex の群").1;
        assert_eq!(codex.at, 1_000, "Pi5 の新しい混ざった値が PC 自身の Codex の群を上書きしない");
        assert_eq!(codex.wins.len(), 2, "自分の群の週の枠が消えない");
        let agy = &merged.iter().find(|(n, _)| n == "Antigravity").expect("自分の群が無い持ち主は混ざった群から借りる").1;
        assert_eq!(agy.wins.len(), 1);
        let claude = &merged.iter().find(|(n, _)| n == "Claude").expect("Claude の群").1;
        assert!(claude.wins.iter().all(|w| m::UsageOwner::of_label(&w.label).is_none()), "Claude の群に他 AI の枠を混ぜない");
    }
}
