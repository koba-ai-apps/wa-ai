//! 添付の送り（画面の `Action::SendFiles` → サーバー）。スマホと同じ取り決め（サーバー `pc_remote.py` の `Inbox`）:
//!
//! 1 個ずつ `fput <番号> <大きさ> <名前>` → `fdat <番号> <位置> <中身>`（4500 バイトずつ）→ `fend <番号> <sha256>` を送り、
//! サーバーの `fsaved <番号> <語> <置いた場所>` を待つ。全部置けたら、置いた場所を「添付: <場所>」で 1 行ずつ足した文を、今まで通りの `csay`（`act_send`）で会話へ打つ
//! （Claude のアプリが Read で読める）。1 個でも断られたら文は送らない（画面は付けたまま残す）。
//!
//! ウィンドウのスレッド（`Link`）は 1 本で、サーバーは接続ごとに同時に 1 個だけ受ける。なので **PC ごとに 1 回の送りだけ**。
//! 毎フレーム `tick` が少しずつ進める（読み込みだけ別のスレッド）。**画面のスレッドではディスクにもネットワークの道にも触らない**（つながらない UNC の道で固まるため）。スレッドへ渡しておく行は `AHEAD` までに絞る＝スレッドがサーバーの返事と ping を読む手を止めない。

use super::Bridge;
use super::act::NewReq;
use super::pc::{Band, Effect, PcState, band, mark_kept};
use pc_core::i18n::{t as tr, tf, tn};
use crate::model::{ATTACH_MAX_BYTES, ATTACH_MAX_FILES, Action, AttachData, AttachFile, NEW_ATTACH_KEY};
use crate::ui::UiState;
use pc_core::link::Link;
use pc_core::proto;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

/// スレッドへ渡して取り出されていない行の上限（これを越えない間だけ次の `fdat` を渡す）。
const AHEAD: usize = 96;
/// 1回の `tick` で渡す `fdat` の数の上限（画面の描き直しを止めない）。
const PER_TICK: usize = 192;
/// 進みが無いまま待てる時間（サーバーの返事・スレッドの取り出し。スマホの `FILE_WAIT_MS`）。
const STALL: Duration = Duration::from_secs(30);
/// 会話へ足す 1 行の頭（スマホの `Files.PREFIX`）。
pub const PREFIX: &str = "添付: ";

static FID: AtomicU32 = AtomicU32::new(0);

fn next_fid() -> u32 {
    // 番号は 1〜999999999（サーバーの形）。1 回の起動で使い切る事はないが、巻き戻しても形は守る
    FID.fetch_add(1, Ordering::Relaxed) % 999_999_999 + 1
}

/// サーバーへ命令を渡す口（本物は `Link`・試験は偽）。
pub trait Wire {
    fn send(&self, cmd: &str) -> bool;
    /// 渡したのにまだ取り出されていない行の数。
    fn backlog(&self) -> usize;
}

impl Wire for Link {
    fn send(&self, cmd: &str) -> bool {
        Link::send(self, cmd)
    }
    fn backlog(&self) -> usize {
        Link::backlog(self)
    }
}

/// サーバーの訳の語 → 字（スマホの `Files.say`）。
pub fn say(word: &str) -> String {
    match word {
        "ok" => tr("words.said_ok").to_owned(),
        "stop" => tr("att.stop").to_owned(),
        "big" => tf("att.big", &[("mb", &(ATTACH_MAX_BYTES / (1024 * 1024)).to_string())]),
        "bad" => tr("att.bad").to_owned(),
        "error" => tr("att.error").to_owned(),
        "timeout" => tr("att.timeout").to_owned(),
        "down" => tr("att.down").to_owned(),
        "read" => tr("att.read").to_owned(),
        "changed" => tr("att.changed").to_owned(),
        "empty" => tr("att.empty").to_owned(),
        _ => tr("att.other").to_owned(),
    }
}

/// 送る前の確かめ（サーバーへ何も言わずに断れる物）。断る訳を返す。**ディスクには触らない**（画面のスレッドで呼ぶ）。
/// 道のファイルは付けた時の大きさ（`size`）で見る。本物があるか・大きさが変わっていないかは、読むスレッド（`read_file`）が確かめる。
pub fn preflight(files: &[AttachFile]) -> Result<(), String> {
    if files.is_empty() {
        return Err(tr("att.none").to_owned());
    }
    if files.len() > ATTACH_MAX_FILES {
        return Err(tn("att.max_files", ATTACH_MAX_FILES as i64, &[]));
    }
    for f in files {
        let size = match &f.data {
            AttachData::Bytes(b) => b.len() as u64,
            AttachData::Path(_) => f.size,
        };
        if size == 0 {
            return Err(tf("att.file_empty", &[("name", &f.name)]));
        }
        if size > ATTACH_MAX_BYTES {
            return Err(tf("att.file_big", &[("name", &f.name), ("max", &(ATTACH_MAX_BYTES / (1024 * 1024)).to_string()), ("now", &format!("{:.1}", size as f64 / (1024.0 * 1024.0)))]));
        }
    }
    Ok(())
}

/// 送りの途中の姿。
enum Stage {
    /// ファイルを読んでいる（別のスレッド）。
    Load(Receiver<Result<Arc<Vec<u8>>, &'static str>>),
    /// `fdat` を渡している。
    Send { fid: u32, data: Arc<Vec<u8>>, off: usize, move_at: Instant, last_backlog: usize },
    /// `fend` を渡した。`fsaved` を待つ。
    Wait { fid: u32, move_at: Instant, last_backlog: usize },
}

/// 1 回の `tick` の結果。
#[derive(Debug, PartialEq)]
pub enum Tick {
    /// 送っている途中（何個済んだか・全部で何個・全体の何 %）。
    Run { done: usize, total: usize, pct: u32 },
    /// 全部置けた（置いた場所は付けた順）。
    Placed(Vec<String>),
    /// 失敗（画面の帯に出す訳）。
    Failed(String),
}

/// PC 1 台への添付の送り 1 回。
pub struct Upload {
    pub session: String,
    pub text: String,
    pub later: bool,
    files: Vec<AttachFile>,
    cur: usize,
    stage: Stage,
    placed: Vec<String>,
    /// 全体の大きさ（付けた時の大きさの合計）と、済んだファイルの大きさの合計（進みの % 用）。
    total_bytes: u64,
    done_bytes: u64,
    /// サーバーの `fsaved`（番号・語・場所）。`tick` が見る。
    saved: Vec<(u32, String, Option<String>)>,
    /// つなぎが途中で切れた（サーバーは書きかけを捨てている）。
    broken: bool,
    /// 新しい会話を始める頼み（サーバー・None＝`session` の会話へ打つ）。置き終えたら最初の文に場所を足して `act_new`。
    fresh: Option<NewReq>,
}

impl Upload {
    /// 始める（確かめは `preflight` が済んでいる前提）。最初のファイルを読み始める。
    pub fn start(session: &str, text: &str, later: bool, files: Vec<AttachFile>) -> Upload {
        let total_bytes = files.iter().map(|f| f.size).sum();
        let stage = load(&files[0]);
        Upload { session: session.to_owned(), text: text.to_owned(), later, files, cur: 0, stage, placed: Vec::new(), total_bytes, done_bytes: 0, saved: Vec::new(), broken: false, fresh: None }
    }

    /// 新しい会話を始める送り（サーバー）。画面のカードの鍵は `NEW_ATTACH_KEY`。置き終えたら `req` の最初の文に場所を足して始める。
    pub(super) fn start_new(req: NewReq, files: Vec<AttachFile>) -> Upload {
        let mut up = Upload::start(NEW_ATTACH_KEY, &req.text, false, files);
        up.fresh = Some(req);
        up
    }

    /// サーバーの `fsaved` が来た。
    pub fn on_saved(&mut self, id: u32, word: &str, path: Option<String>) {
        self.saved.push((id, word.to_owned(), path));
    }

    /// つなぎが切れた（`Event::State` が Up でなくなった）。
    pub fn on_down(&mut self) {
        self.broken = true;
    }

    fn pct(&self, off: usize) -> u32 {
        pct_of(self.done_bytes, self.total_bytes, off)
    }

    fn run(&self, off: usize) -> Tick {
        Tick::Run { done: self.cur, total: self.files.len(), pct: self.pct(off) }
    }

    /// 少し進める（毎フレーム）。`wire` が None＝スレッドが無い（ウィンドウを隠した等）。
    pub fn tick(&mut self, wire: Option<&dyn Wire>, now: Instant) -> Tick {
        let Some(wire) = wire else { return Tick::Failed(say("down")) };
        if self.broken {
            return Tick::Failed(say("down"));
        }
        match &mut self.stage {
            Stage::Load(rx) => match rx.try_recv() {
                Ok(Ok(data)) => {
                    let f = &self.files[self.cur];
                    let fid = next_fid();
                    let cmd = match proto::cmd_fput(fid, data.len() as u64, &f.name) {
                        Ok(c) => c,
                        Err(proto::CmdError::BadSize) if data.is_empty() => return Tick::Failed(say("empty")),
                        Err(proto::CmdError::BadSize) => return Tick::Failed(say("big")),
                        Err(e) => return Tick::Failed(tf("att.fput_fail", &[("e", &e.to_string())])),
                    };
                    if !wire.send(&cmd) {
                        return Tick::Failed(say("down"));
                    }
                    self.stage = Stage::Send { fid, data, off: 0, move_at: now, last_backlog: wire.backlog() };
                    self.run(0)
                }
                Ok(Err(word)) => Tick::Failed(format!("「{}」: {}", self.files[self.cur].name, say(word))),
                Err(TryRecvError::Empty) => self.run(0),
                Err(TryRecvError::Disconnected) => Tick::Failed(say("read")),
            },
            Stage::Send { fid, data, off, move_at, last_backlog } => {
                let fid = *fid;
                // サーバーが先に断った（大きさ・置けない）
                if let Some((_, word, _)) = self.saved.iter().find(|(id, w, _)| *id == fid && w != "ok") {
                    return Tick::Failed(say(word));
                }
                let mut n = 0;
                while n < PER_TICK && wire.backlog() < AHEAD {
                    match proto::cmd_fdat(fid, data.as_slice(), *off) {
                        Some(line) => {
                            if !wire.send(&line) {
                                return Tick::Failed(say("down"));
                            }
                            *off += proto::FILE_CHUNK.min(data.len() - *off);
                            n += 1;
                        }
                        None => break,
                    }
                }
                let backlog = wire.backlog();
                if n > 0 || backlog < *last_backlog {
                    *move_at = now;
                }
                *last_backlog = backlog;
                if *off >= data.len() {
                    if !wire.send(&proto::cmd_fend(fid, data.as_slice())) {
                        return Tick::Failed(say("down"));
                    }
                    let pct = pct_of(self.done_bytes, self.total_bytes, data.len());
                    self.stage = Stage::Wait { fid, move_at: now, last_backlog: wire.backlog() };
                    return Tick::Run { done: self.cur, total: self.files.len(), pct };
                }
                if now.duration_since(*move_at) > STALL {
                    return Tick::Failed(say("timeout"));
                }
                let o = *off;
                self.run(o)
            }
            Stage::Wait { fid, move_at, last_backlog } => {
                let fid = *fid;
                if let Some(i) = self.saved.iter().position(|(id, _, _)| *id == fid) {
                    let (_, word, path) = self.saved.remove(i);
                    self.saved.retain(|(id, _, _)| *id != fid);
                    match (word.as_str(), path) {
                        ("ok", Some(p)) => {
                            self.placed.push(p);
                            self.done_bytes += self.files[self.cur].size;
                            self.cur += 1;
                            if self.cur >= self.files.len() {
                                return Tick::Placed(std::mem::take(&mut self.placed));
                            }
                            self.stage = load(&self.files[self.cur]);
                            return self.run(0);
                        }
                        (w, _) => return Tick::Failed(say(if w == "ok" { "error" } else { w })),
                    }
                }
                let backlog = wire.backlog();
                if backlog < *last_backlog {
                    *move_at = now;
                }
                *last_backlog = backlog;
                if now.duration_since(*move_at) > STALL {
                    return Tick::Failed(say("timeout"));
                }
                self.run(self.files[self.cur].size as usize)
            }
        }
    }
}

/// 全体の何 % か（済んだファイルの大きさ＋今のファイルの送った所）。
fn pct_of(done_bytes: u64, total_bytes: u64, off: usize) -> u32 {
    if total_bytes == 0 {
        return 0;
    }
    (((done_bytes + off as u64) * 100) / total_bytes).min(100) as u32
}

/// ファイル 1 個の中身を用意する（Path は別のスレッドで読む・Bytes は手元にある）。
fn load(f: &AttachFile) -> Stage {
    let (tx, rx) = channel();
    match &f.data {
        AttachData::Bytes(b) => {
            let _ = tx.send(Ok(b.clone()));
        }
        AttachData::Path(p) => {
            let (p, want) = (p.clone(), f.size);
            std::thread::Builder::new()
                .name("attach-read".into())
                .spawn(move || {
                    let _ = tx.send(read_file(&p, want));
                })
                .expect("読む糸を起こせない");
        }
    }
    Stage::Load(rx)
}

/// 道のファイルを読む（読むスレッドの中）。確かめも全部ここ＝つながらない道で固まっても画面は止まらない。
/// 付けた時の大きさ `want` と今が違えば「変わった」と断る。上限を越えては読み込まない。
fn read_file(p: &std::path::Path, want: u64) -> Result<Arc<Vec<u8>>, &'static str> {
    let f = std::fs::File::open(p).map_err(|_| "read")?;
    let meta = f.metadata().map_err(|_| "read")?;
    if !meta.is_file() {
        return Err("read");
    }
    match meta.len() {
        0 => return Err("empty"),
        n if n > ATTACH_MAX_BYTES => return Err("big"),
        n if n != want => return Err("changed"),
        _ => {}
    }
    read_capped(f, want, ATTACH_MAX_BYTES)
}

/// `r` を `max` バイトまでだけ読み、ちょうど `want` バイトだったら返す（読んでいる間に大きくなる物も上限で止める）。
fn read_capped<R: std::io::Read>(r: R, want: u64, max: u64) -> Result<Arc<Vec<u8>>, &'static str> {
    use std::io::Read;
    let mut buf = Vec::with_capacity(want.min(max) as usize);
    r.take(max + 1).read_to_end(&mut buf).map_err(|_| "read")?;
    match buf.len() as u64 {
        n if n > max => Err("big"),
        0 => Err("empty"),
        n if n != want => Err("changed"),
        _ => Ok(Arc::new(buf)),
    }
}

/// 置いた場所を足した、会話へ打つ文（スマホの `Files.withPaths`）。
pub fn text_with_paths(text: &str, paths: &[String]) -> String {
    let mut s = text.trim_end().to_owned();
    for p in paths {
        if !s.is_empty() {
            s.push('\n');
        }
        s.push_str(PREFIX);
        s.push_str(p);
    }
    s
}

/// 置き終えた後の文を会話へ打つ（`act_send`）。画面へ返す物: 打てたか・帯・スレッドへの命令。
pub fn finish(st: &mut PcState, up: &Upload, paths: &[String], now: Instant) -> (bool, Vec<Effect>) {
    let text = proto::clean_text(&text_with_paths(&up.text, paths));
    if proto::utf16_len(&text) > proto::SAY_MAX {
        return (false, vec![band(tf("att.text_too_long", &[("max", &proto::SAY_MAX.to_string()), ("now", &proto::utf16_len(&text).to_string())]), false)]);
    }
    // 新しい会話＝置いた場所を足した最初の文で始める（`cli new2`）
    if let Some(req) = &up.fresh {
        let fx = st.act_new(&NewReq { text, ..req.clone() }, now);
        if fx.iter().any(|e| matches!(e, Effect::Band(Band { ok: false, .. }))) {
            return (false, fx);
        }
        let mut out = fx;
        out.push(band(tn("att.new_started", paths.len() as i64, &[]), true));
        return (true, out);
    }
    let fx = st.act_send(&up.session, &text, up.later, now);
    let failed = fx.iter().any(|e| matches!(e, Effect::Band(Band { ok: false, .. })));
    if failed {
        return (false, fx);
    }
    let mut out = fx;
    let n = paths.len();
    out.push(band(if up.later { tn("att.placed_later", n as i64, &[]) } else { tn("att.placed_sent", n as i64, &[]) }, true));
    (true, out)
}

impl Bridge {
    /// 画面の `Action::SendFiles` を受ける（確かめて、通れば PC の送りを始める）。断る時は帯と画面の「付けたまま」を返す。
    pub(super) fn start_upload(&mut self, a: Action, ui: &mut UiState, now: Instant) -> Vec<(usize, Effect)> {
        let Action::SendFiles { session, text, files, later } = a else { return vec![] };
        let refuse = |ui: &mut UiState, why: String| {
            ui.attach_finished(&session, false);
            vec![(0, band(why, false))]
        };
        let Some(i) = self.pc_of(&session) else { return refuse(ui, tr("att.chat_pc_unknown").to_owned()) };
        let p = &mut self.pcs[i];
        if p.upload.is_some() {
            return refuse(ui, tr("att.busy").to_owned());
        }
        // 印 b の CLI の会話へは、サーバーが以前の `clisay2` を言う時だけ（添付の行を足した文をサーバーが 1 行につないで打つ）
        let old = p.link.is_some()
            && p.st.is_up()
            && p.st.caps.as_ref().is_some_and(|c| c.can_files())
            && (!p.st.cli_say_shown(&session) || p.st.cli_say_shown2(&session));
        if !old {
            return refuse(ui, tr("att.no_server").to_owned());
        }
        // サーバーがカードの `can` を言っていて `files` が無ければ送れない（訳は「つながっていない・古い」と分ける）
        if !p.st.can_allows(&session, |c| c.files) {
            return refuse(ui, tr("att.chat_refused").to_owned());
        }
        if let Err(why) = preflight(&files) {
            return refuse(ui, why);
        }
        let t = proto::clean_text(&text);
        // 頭が「/」の文は、印 b の CLI の会話では一覧にある名前の時だけ通す（サーバーも同じ照らしをする）
        if !t.is_empty() && proto::say_unsafe(&t) && !(p.st.cli_say_shown2(&session) && !p.st.cli_say_bad(&session, &t)) {
            return refuse(ui, super::words::csaid("unsafe", false, None).0);
        }
        if proto::utf16_len(&t) > proto::SAY_MAX {
            return refuse(ui, tf("act.too_long", &[("max", &proto::SAY_MAX.to_string()), ("now", &proto::utf16_len(&t).to_string())]));
        }
        if !later && p.st.say_wait.contains_key(&session) {
            return refuse(ui, tr("act.prev_pending").to_owned());
        }
        p.upload = Some(Upload::start(&session, &t, later, files));
        let _ = now;
        vec![]
    }

    /// ファイルを付けた `Action::NewSession` を受ける（確かめて、通れば PC の送りを始める）。断る時は帯と画面の「付けたまま」を返す。
    pub(super) fn start_new_upload(&mut self, a: Action, ui: &mut UiState, now: Instant) -> Vec<(usize, Effect)> {
        let Action::NewSession { pc, ai, folder, model, effort, permission, orchestra, text, files } = a else { return vec![] };
        let refuse = |ui: &mut UiState, why: String| {
            ui.attach_finished(NEW_ATTACH_KEY, false);
            let mut fx = [band(why, false)];
            mark_kept(&mut fx, &text);
            fx.into_iter().map(|e| (0, e)).collect()
        };
        let Some(i) = self.pcs.iter().position(|p| p.st.id == pc) else { return refuse(ui, tr("att.pc_down").to_owned()) };
        let p = &mut self.pcs[i];
        if p.upload.is_some() {
            return refuse(ui, tr("att.busy").to_owned());
        }
        let can = p.link.is_some() && p.st.is_up() && p.st.caps.as_ref().is_some_and(|c| c.can_files() && c.can_clinew3());
        if !can {
            return refuse(ui, tr("att.no_server_new").to_owned());
        }
        if p.st.new_wait.is_some() {
            return refuse(ui, tr("act.starting_busy").to_owned());
        }
        if let Err(why) = preflight(&files) {
            return refuse(ui, why);
        }
        let t = proto::clean_text(&text);
        if proto::utf16_len(&t) > proto::SAY_MAX {
            return refuse(ui, tf("act.too_long", &[("max", &proto::SAY_MAX.to_string()), ("now", &proto::utf16_len(&t).to_string())]));
        }
        p.upload = Some(Upload::start_new(NewReq { ai, folder, model, effort, permission, orchestra, text: t }, files));
        let _ = now;
        vec![(i, band(tr("att.placing_new"), true))]
    }

    /// 毎フレーム: 送っている最中の物を少し進め、画面へ進みと結果を返す。
    pub(super) fn tick_uploads(&mut self, ui: &mut UiState, now: Instant) -> Vec<(usize, Effect)> {
        let mut fx = Vec::new();
        for (i, p) in self.pcs.iter_mut().enumerate() {
            let Some(up) = p.upload.as_mut() else { continue };
            let wire = p.link.as_ref().map(|l| l as &dyn Wire);
            let t = up.tick(wire, now);
            let session = up.session.clone();
            match t {
                Tick::Run { done, total, pct } => ui.attach_progress(&session, done, total, pct),
                Tick::Placed(paths) => {
                    let up = p.upload.take().expect("上で見た");
                    let (ok, mut eff) = finish(&mut p.st, &up, &paths, now);
                    ui.attach_finished(&session, ok);
                    if let Some(req) = &up.fresh {
                        mark_kept(&mut eff, &req.text);
                    }
                    fx.extend(eff.into_iter().map(|e| (i, e)));
                }
                Tick::Failed(why) => {
                    let typed = p.upload.take().and_then(|u| u.fresh).map(|r| r.text).unwrap_or_default();
                    ui.attach_finished(&session, false);
                    let mut eff = [band(why, false)];
                    mark_kept(&mut eff, &typed);
                    fx.extend(eff.into_iter().map(|e| (i, e)));
                }
            }
        }
        fx
    }

    /// 送りの最中の PC がある（描き直しを細かく頼む）。
    pub(super) fn uploading(&self) -> bool {
        self.pcs.iter().any(|p| p.upload.is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct FakeWire {
        sent: RefCell<Vec<String>>,
        /// スレッドが1回の `tick` ごとに取り出す数（0＝取り出さない）。
        backlog: RefCell<usize>,
        refuse: bool,
    }

    impl Wire for FakeWire {
        fn send(&self, cmd: &str) -> bool {
            if self.refuse {
                return false;
            }
            self.sent.borrow_mut().push(cmd.to_owned());
            *self.backlog.borrow_mut() += 1;
            true
        }
        fn backlog(&self) -> usize {
            *self.backlog.borrow()
        }
    }

    fn bytes_file(name: &str, n: usize) -> AttachFile {
        AttachFile { name: name.to_owned(), size: n as u64, data: AttachData::Bytes(Arc::new((0..n).map(|i| (i % 251) as u8).collect())) }
    }

    fn drive(up: &mut Upload, w: &FakeWire, drain: usize) -> Tick {
        let now = Instant::now();
        for _ in 0..10_000 {
            let t = up.tick(Some(w), now);
            if !matches!(t, Tick::Run { .. }) {
                return t;
            }
            let mut b = w.backlog.borrow_mut();
            *b = b.saturating_sub(drain);
            // fend が出たらサーバーの fsaved が来る（偽）
            drop(b);
            let last = w.sent.borrow().last().cloned().unwrap_or_default();
            if let Some(rest) = last.strip_prefix("fend ") {
                let fid: u32 = rest.split(' ').next().unwrap().parse().unwrap();
                if !up.saved.iter().any(|(id, _, _)| *id == fid) {
                    up.on_saved(fid, "ok", Some(format!("C:/inbox/f{fid}")));
                }
            }
        }
        panic!("終わらない");
    }

    #[test]
    fn sends_fput_fdat_fend_and_collects_paths_in_order() {
        let w = FakeWire::default();
        let mut up = Upload::start("local_x", "見て", false, vec![bytes_file("a.png", 10_000), bytes_file("b.txt", 5)]);
        let t = drive(&mut up, &w, 1000);
        let Tick::Placed(paths) = t else { panic!("{t:?}") };
        assert_eq!(paths.len(), 2);
        let sent = w.sent.borrow().clone();
        let kinds: Vec<&str> = sent.iter().map(|l| l.split(' ').next().unwrap()).collect();
        assert_eq!(kinds, ["fput", "fdat", "fdat", "fdat", "fend", "fput", "fdat", "fend"], "10000 バイト＝4500+4500+1000");
        assert!(sent[0].starts_with("fput ") && sent[0].split(' ').nth(2) == Some("10000"), "{}", sent[0]);
        assert_eq!(text_with_paths("見て", &paths), format!("見て\n添付: {}\n添付: {}", paths[0], paths[1]));
        assert_eq!(text_with_paths("", &paths[..1]), format!("添付: {}", paths[0]), "文が空なら場所だけ");
    }

    #[test]
    fn does_not_flood_the_link_beyond_ahead() {
        let w = FakeWire::default();
        let mut up = Upload::start("local_x", "", false, vec![bytes_file("big.bin", 4500 * 400)]);
        let now = Instant::now();
        let mut peak = 0;
        for _ in 0..50 {
            let _ = up.tick(Some(&w), now);
            peak = peak.max(w.backlog());
        }
        assert!(peak <= AHEAD + 1, "糸へ渡しておく行は {AHEAD} 行まで: {peak}");
        assert_eq!(w.sent.borrow().len(), AHEAD, "取り出されない間は増やさない（fput も数える）");
    }

    #[test]
    fn a_refusal_from_the_server_stops_the_rest() {
        let w = FakeWire::default();
        let mut up = Upload::start("local_x", "", false, vec![bytes_file("a", 20_000), bytes_file("b", 10)]);
        let now = Instant::now();
        assert!(matches!(up.tick(Some(&w), now), Tick::Run { .. }));
        let fid: u32 = w.sent.borrow()[0].split(' ').nth(1).unwrap().parse().unwrap();
        up.on_saved(fid, "big", None);
        assert_eq!(up.tick(Some(&w), now), Tick::Failed("大きすぎます（20 MB まで）".to_owned()));
        // 別の番号（前の接続の名残）の断りは見ない
        let mut up = Upload::start("local_x", "", false, vec![bytes_file("a", 20_000)]);
        let _ = up.tick(Some(&w), now);
        up.on_saved(999_999, "bad", None);
        assert!(matches!(up.tick(Some(&w), now), Tick::Run { .. }));
    }

    #[test]
    fn failure_words_and_down_and_stall() {
        let now = Instant::now();
        // スレッドが無い・切れた
        let mut up = Upload::start("s", "", false, vec![bytes_file("a", 10)]);
        assert_eq!(up.tick(None, now), Tick::Failed("PC につながっていません".to_owned()));
        up.on_down();
        let w = FakeWire::default();
        assert_eq!(up.tick(Some(&w), now), Tick::Failed("PC につながっていません".to_owned()));
        // スレッドが受け付けない
        let r = FakeWire { refuse: true, ..Default::default() };
        let mut up = Upload::start("s", "", false, vec![bytes_file("a", 10)]);
        assert_eq!(up.tick(Some(&r), now), Tick::Failed("PC につながっていません".to_owned()));
        // fend の後 30 秒返事が無い
        let w = FakeWire::default();
        let mut up = Upload::start("s", "", false, vec![bytes_file("a", 10)]);
        let _ = up.tick(Some(&w), now); // fput
        let _ = up.tick(Some(&w), now); // fdat・fend
        assert!(matches!(up.stage, Stage::Wait { .. }));
        *w.backlog.borrow_mut() = 0; // スレッドが全部取り出した（最後の進み）
        assert!(matches!(up.tick(Some(&w), now + Duration::from_secs(1)), Tick::Run { .. }));
        assert!(matches!(up.tick(Some(&w), now + Duration::from_secs(30)), Tick::Run { .. }), "進みの後 29 秒はまだ待つ");
        assert_eq!(up.tick(Some(&w), now + Duration::from_secs(32)), Tick::Failed("PC から返事が来ません（つながりを確かめてください）".to_owned()));
        // ok なのに場所が無い・bad
        let mut up = Upload::start("s", "", false, vec![bytes_file("a", 10)]);
        let _ = up.tick(Some(&w), now);
        let _ = up.tick(Some(&w), now);
        let fid: u32 = w.sent.borrow().iter().rev().find(|l| l.starts_with("fend")).unwrap().split(' ').nth(1).unwrap().parse().unwrap();
        up.on_saved(fid, "bad", None);
        assert_eq!(up.tick(Some(&w), now), Tick::Failed("途中で崩れました（もう一度送ってください）".to_owned()));
    }

    #[test]
    fn finish_types_the_text_with_paths_by_csay_and_keeps_failures_visible() {
        use super::super::pc::tests::{LID, msg, session, up};
        let now = Instant::now();
        let (mut pc, _) = up(now);
        msg(&mut pc, pc_core::proto::Msg::Sessions(vec![session(LID, "会話A", 5)]), now);
        let u = Upload::start(LID, "見て", false, vec![bytes_file("a", 1)]);
        let paths = vec!["C:/Users/x/.own/inbox/2026-12-10/120000_a.png".to_owned(), "C:/Users/x/.own/inbox/2026-12-10/120000_メモ.txt".to_owned()];
        let (ok, fx) = finish(&mut pc, &u, &paths, now);
        assert!(ok);
        let want = proto::cmd_csay(LID, &format!("見て
添付: {}
添付: {}", paths[0], paths[1]), true).unwrap();
        assert!(fx.contains(&Effect::Send(want)), "{fx:?}");
        assert!(fx.iter().any(|e| matches!(e, Effect::Band(Band { ok: true, text }) if text.contains("2 個"))));
        // 前の文の答えを待っている間は、置いた後でも打てない＝失敗（カードは残る）
        let (ok, fx) = finish(&mut pc, &u, &paths, now);
        assert!(!ok && fx.iter().any(|e| matches!(e, Effect::Band(Band { ok: false, .. }))), "{fx:?}");
        // 長すぎる文は置いた場所を足せない
        let long = Upload::start(LID, &"あ".repeat(990), false, vec![bytes_file("a", 1)]);
        let (ok, fx) = finish(&mut pc, &long, &paths, now);
        assert!(!ok && matches!(&fx[..], [Effect::Band(Band { ok: false, text })] if text.contains("長すぎ")), "{fx:?}");
        // 作業中の会話（later）は後で送るに預ける
        let (mut pc2, _) = up(now);
        msg(&mut pc2, pc_core::proto::Msg::Sessions(vec![session(LID, "会話A", 5)]), now);
        let later = Upload::start(LID, "", true, vec![bytes_file("a", 1)]);
        let (ok, fx) = finish(&mut pc2, &later, &paths[..1], now);
        assert!(ok && fx.iter().any(|e| matches!(e, Effect::Band(Band { ok: true, text }) if text.contains("後で送る"))), "{fx:?}");
    }

    /// 新しい会話に付けたファイル＝置いた場所を最初の文の後ろに足して `cli new2` で始める（カードの鍵は `NEW_ATTACH_KEY`）。
    #[test]
    fn finish_starts_a_new_session_with_the_paths_after_the_first_text() {
        use super::super::pc::tests::up;
        use crate::model::{AiKind, Orchestra, PermissionMode};
        let now = Instant::now();
        let (mut pc, _) = up(now);
        let req = NewReq { ai: AiKind::Claude, folder: "C:/w".into(), model: None, effort: None, permission: PermissionMode::AskEach, orchestra: Orchestra::None, text: "見て".into() };
        let u = Upload::start_new(req.clone(), vec![bytes_file("a", 1)]);
        assert_eq!(u.session, NEW_ATTACH_KEY);
        let paths = vec!["C:/Users/x/.own/inbox/2026-12-12/120000_a.png".to_owned()];
        let (ok, fx) = finish(&mut pc, &u, &paths, now);
        assert!(ok, "{fx:?}");
        let want = proto::cmd_cli_new2("ccli", "C:/w", None, None, "ask", &format!("見て\n添付: {}", paths[0])).unwrap();
        assert!(fx.contains(&Effect::Send(want)), "{fx:?}");
        assert!(fx.iter().any(|e| matches!(e, Effect::Band(Band { ok: true, text }) if text.contains("新しい会話を始めています") && text.contains("1 個"))));
        // 文が空でも、置いた場所だけで始められる
        let (mut pc2, _) = up(now);
        let empty = Upload::start_new(NewReq { text: String::new(), ..req }, vec![bytes_file("a", 1)]);
        let (ok, fx) = finish(&mut pc2, &empty, &paths, now);
        let want = proto::cmd_cli_new2("ccli", "C:/w", None, None, "ask", &format!("添付: {}", paths[0])).unwrap();
        assert!(ok && fx.contains(&Effect::Send(want)), "{fx:?}");
        // 別の会話を始めている最中は始めない＝失敗（カードは残る）
        let (ok, fx) = finish(&mut pc2, &empty, &paths, now);
        assert!(!ok && fx.iter().any(|e| matches!(e, Effect::Band(Band { ok: false, .. }))), "{fx:?}");
    }

    #[test]
    fn preflight_refuses_before_anything_is_sent() {
        let big = AttachFile { name: "huge.bin".into(), size: ATTACH_MAX_BYTES + 1, data: AttachData::Bytes(Arc::new(vec![0; ATTACH_MAX_BYTES as usize + 1])) };
        assert!(preflight(&[big]).unwrap_err().contains("大きすぎます"));
        let ok = AttachFile { name: "edge.bin".into(), size: ATTACH_MAX_BYTES, data: AttachData::Bytes(Arc::new(vec![0; ATTACH_MAX_BYTES as usize])) };
        assert!(preflight(&[ok]).is_ok(), "ちょうど 20 MB は通す");
        assert!(preflight(&[bytes_file("e", 0)]).unwrap_err().contains("空"));
        let six: Vec<AttachFile> = (0..6).map(|i| bytes_file(&format!("{i}"), 1)).collect();
        assert!(preflight(&six).unwrap_err().contains("5 個"));
        // 道のファイルは付けた時の大きさで見る（ディスクには触らない＝画面のスレッドで固まらない。本物の確かめは読むスレッド）
        let gone = AttachFile { name: "x.txt".into(), size: 3, data: AttachData::Path("C:/no/such/dir/x.txt".into()) };
        assert!(preflight(&[gone]).is_ok());
        let over = AttachFile { name: "o.bin".into(), size: ATTACH_MAX_BYTES + 1, data: AttachData::Path("C:/no/such/dir/o.bin".into()) };
        assert!(preflight(&[over]).unwrap_err().contains("大きすぎます"));
        let empty = AttachFile { name: "e.bin".into(), size: 0, data: AttachData::Path("C:/no/such/dir/e.bin".into()) };
        assert!(preflight(&[empty]).unwrap_err().contains("空"));
        assert!(preflight(&[]).is_err());
    }

    /// 読むスレッドの結果が出るまで回す（画面のスレッドは `try_recv` だけ＝待たない）。
    fn run_to_end(up: &mut Upload) -> Tick {
        let w = FakeWire::default();
        for _ in 0..400 {
            let t = up.tick(Some(&w), Instant::now());
            if !matches!(t, Tick::Run { .. }) {
                return t;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("読む糸の答えが来ない");
    }

    #[test]
    fn missing_and_changed_files_are_refused_by_the_reading_thread_not_the_caller() {
        let dir = std::env::temp_dir().join(format!("tact-attach-chg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // 動かした・消した
        let gone = AttachFile { name: "x.txt".into(), size: 3, data: AttachData::Path(dir.join("無い.txt")) };
        let mut up = Upload::start("s", "", false, vec![gone]);
        let Tick::Failed(why) = run_to_end(&mut up) else { panic!() };
        assert!(why.contains("x.txt") && why.contains("読めませんでした"), "{why}");
        // フォルダ
        let sub = AttachFile { name: "d".into(), size: 3, data: AttachData::Path(dir.clone()) };
        assert!(matches!(run_to_end(&mut Upload::start("s", "", false, vec![sub])), Tick::Failed(w) if w.contains("読めませんでした")));
        // 付けた後に大きさが変わった（付けた時 5・今 12）
        let p = dir.join("変わる.txt");
        std::fs::write(&p, b"hello attach").unwrap();
        let moved = AttachFile { name: "変わる.txt".into(), size: 5, data: AttachData::Path(p.clone()) };
        let Tick::Failed(why) = run_to_end(&mut Upload::start("s", "", false, vec![moved])) else { panic!() };
        assert!(why.contains("変わりました"), "{why}");
        // 大きさが合っていれば通る（fput が出る）
        let same = AttachFile { name: "変わる.txt".into(), size: 12, data: AttachData::Path(p.clone()) };
        let mut up = Upload::start("s", "", false, vec![same]);
        let w = FakeWire::default();
        loop {
            assert!(matches!(up.tick(Some(&w), Instant::now()), Tick::Run { .. }));
            if !w.sent.borrow().is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(w.sent.borrow()[0].starts_with("fput "));
        let _ = std::fs::remove_file(&p);
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn reading_stops_at_the_cap_even_when_the_source_never_ends() {
        // 終わらない読み元（上限なしで読めば止まらない）でも、上限 + 1 バイトで止まって「大きすぎる」
        assert_eq!(read_capped(std::io::repeat(7), 10, 100).unwrap_err(), "big");
        assert_eq!(read_capped(&b"hello"[..], 5, 100).unwrap().as_slice(), b"hello");
        assert_eq!(read_capped(&b"hello"[..], 6, 100).unwrap_err(), "changed");
        assert_eq!(read_capped(&b""[..], 0, 100).unwrap_err(), "empty");
        assert_eq!(read_capped(&[0u8; 100][..], 100, 100).unwrap().len(), 100, "ちょうど上限は通る");
        assert_eq!(read_capped(&[0u8; 101][..], 100, 100).unwrap_err(), "big");
    }

    #[test]
    fn reads_a_real_file_in_another_thread_and_sends_its_bytes() {
        let dir = std::env::temp_dir().join(format!("tact-attach-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("メモ.txt");
        std::fs::write(&p, b"hello attach").unwrap();
        let w = FakeWire::default();
        let f = AttachFile { name: "メモ.txt".into(), size: 12, data: AttachData::Path(p.clone()) };
        assert!(preflight(std::slice::from_ref(&f)).is_ok());
        let mut up = Upload::start("s", "", false, vec![f]);
        let t = loop {
            let t = up.tick(Some(&w), Instant::now());
            if let Some(l) = w.sent.borrow().iter().find(|l| l.starts_with("fend ")).cloned() {
                let fid: u32 = l.split(' ').nth(1).unwrap().parse().unwrap();
                up.on_saved(fid, "ok", Some("C:/inbox/メモ.txt".into()));
            }
            if !matches!(t, Tick::Run { .. }) {
                break t;
            }
            *w.backlog.borrow_mut() = 0;
            std::thread::sleep(Duration::from_millis(5));
        };
        assert_eq!(t, Tick::Placed(vec!["C:/inbox/メモ.txt".to_owned()]));
        let fend = w.sent.borrow().iter().find(|l| l.starts_with("fend ")).cloned().unwrap();
        let want = proto::cmd_fend(1, b"hello attach");
        assert_eq!(fend.split(' ').nth(2), want.split(' ').nth(2), "sha256 が合う: {fend}");
        let _ = std::fs::remove_file(&p);
        let _ = std::fs::remove_dir(&dir);
    }
}
