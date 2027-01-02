//! 会話の「物の塊」（画像・成果物・サーバー）: `co` の取り込み・中身の取り方（`oget`→`oput`→`odat`…→`oend`）・取れた物の控え・保存と開く。
//!
//! - **取り込み**: `co` の行は会話ごとの物のカード（`Conv::objs`・通し番号の順・同じ oid は 1 つ＝大きさや時刻が違えば置き換え）。流れへは `pc.rs` の `detail` が `cb` の塊と通し番号の順に混ぜる。
//! - **中身**: 画面が見える所に来た時（画像・Markdown）か押した時（保存・開く）に `Action::Obj*` で頼む。サーバーは 1 接続に同時 1 本＝こちらも 1 本ずつ（待ちの列）。
//!   受けた物は**大きさと SHA-256 を照らす**（合わなければ捨てて「壊れている」）。会話ごとの記憶の上限（`OBJ_CACHE_MAX`）を越えたら古い物から捨てる（また見える所に来れば取り直す）。
//! - **取れない時**（`oerr` の語）はカードに短い訳。`busy` だけは少し待って頼み直す（`OBJ_BUSY_TRIES` 回まで）。つなぎが切れた時は、頼み中の物を「まだ頼んでいない」に戻す。
//! - **保存・開く**: 入出力は `Bridge` の `ObjFiles`（`Effect::ObjFile` を受けて書く）。この状態の中は入出力なし。

use super::pc::*;
use super::words;
use crate::model::{self as m};
use pc_core::i18n::{t as tr, tf};
use pc_core::proto;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// 会話ごとの物の中身の記憶の上限（バイト）。
pub const OBJ_CACHE_MAX: usize = 64 * 1024 * 1024;
/// 全部の会話を合わせた物の中身の記憶の上限（バイト）。
pub const OBJ_TOTAL_MAX: usize = 128 * 1024 * 1024;
/// 1 会話に控える物のカードの数（サーバーと同じ 300・古い方から捨てる）。
pub const OBJS_KEEP: usize = 300;
/// 頼んでから中身が終わるまでの上限（サーバーの用意の 120 秒＋余裕）。
const OBJ_TIMEOUT: Duration = Duration::from_secs(150);
/// `busy`（サーバーが別の物を運んでいる）の時に待つ間と、頼み直す回数。
const OBJ_BUSY_WAIT: Duration = Duration::from_secs(2);
const OBJ_BUSY_TRIES: u8 = 10;

/// 取れた後にする事。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjAfter {
    /// 一時の置き場へ保存して OS の既定のアプリで開く。
    Open,
    /// ダウンロードの置き場へ保存する。
    Save,
}

/// 物の中身の様子（会話ごと・鍵は oid）。
#[derive(Debug, Clone)]
pub struct ObjSlot {
    /// この様子を作った時の `co` の大きさ（`co` の大きさが変わったら古い中身として捨てる）。
    pub co_size: u64,
    pub st: ObjSt,
}

#[derive(Debug, Clone)]
pub enum ObjSt {
    Loading,
    /// 取れた中身と、取れた順（記憶の上限で古い順に捨てる）。
    Ready(Arc<Vec<u8>>, u64),
    /// 取れなかった短い訳と、つながりのせいか（つなぎ直したら「まだ頼んでいない」に戻す）。
    Failed(String, bool),
}

/// 運んでいる最中の 1 本。
#[derive(Debug, Clone)]
pub struct ObjXfer {
    pub lid: String,
    pub oid: String,
    /// `oput` が言った大きさ（None＝まだ `oput` が来ていない）。
    pub size: Option<u64>,
    pub buf: Vec<u8>,
    pub started: Instant,
}

impl Conv {
    /// `co` を 1 つ取り込む（同じ oid は 1 つ・通し番号の順）。
    pub fn put_obj(&mut self, r: proto::ObjRef) {
        // 大きさが前に取った時と変わった物は、古い中身を捨てる（Loading は運び中＝そのまま）。
        // プレビューの束は、書き直しても同じ大きさになり得る（色を替えただけ等）＝時刻が変わった時も捨てる
        let rewritten = r.kind == proto::ObjKind::Preview && self.objs.iter().any(|o| o.oid == r.oid && o.ms != r.ms);
        if let Some(slot) = self.obj_st.get_mut(&r.oid) {
            if slot.co_size != r.key || rewritten {
                if matches!(slot.st, ObjSt::Loading) {
                    slot.co_size = r.key;
                } else {
                    self.obj_st.remove(&r.oid);
                }
            }
        }
        self.objs.retain(|o| o.oid != r.oid);
        let at = self.objs.iter().position(|o| o.seq > r.seq).unwrap_or(self.objs.len());
        self.objs.insert(at, r);
        while self.objs.len() > OBJS_KEEP {
            let old = self.objs.remove(0);
            if !matches!(self.obj_st.get(&old.oid), Some(ObjSlot { st: ObjSt::Loading, .. })) {
                self.obj_st.remove(&old.oid);
            }
        }
        self.dirty = true;
    }

    /// 取れた中身の合計（バイト）。
    pub(super) fn obj_cached_bytes(&self) -> usize {
        self.obj_st.values().map(|s| if let ObjSt::Ready(b, _) = &s.st { b.len() } else { 0 }).sum()
    }

    /// 記憶の上限を越えていたら、古い物（取れた順）から捨てる。`keep`＝今入れた物（捨てない）。
    fn obj_trim(&mut self, keep: &str, max: usize) {
        while self.obj_cached_bytes() > max {
            let oldest = self
                .obj_st
                .iter()
                .filter(|(k, _)| k.as_str() != keep)
                .filter_map(|(k, s)| if let ObjSt::Ready(_, n) = &s.st { Some((k.clone(), *n)) } else { None })
                .min_by_key(|(_, n)| *n);
            match oldest {
                Some((k, _)) => {
                    self.obj_st.remove(&k);
                }
                None => break,
            }
        }
    }

    /// 画面の形の物の塊（通し番号は `co` の物＝`cb` と重ならない）。
    pub fn obj_blocks(&self) -> Vec<m::Block> {
        self.objs
            .iter()
            .map(|o| {
                let state = match self.obj_st.get(&o.oid).filter(|s| s.co_size == o.key).map(|s| &s.st) {
                    None => m::ObjState::Idle,
                    Some(ObjSt::Loading) => m::ObjState::Loading,
                    Some(ObjSt::Ready(b, _)) => m::ObjState::Ready(m::ObjBytes(b.clone())),
                    Some(ObjSt::Failed(w, _)) => m::ObjState::Failed(w.clone()),
                };
                let kind = match o.kind {
                    proto::ObjKind::Image => m::ObjKind::Image,
                    proto::ObjKind::Markdown => m::ObjKind::Markdown,
                    proto::ObjKind::Html => m::ObjKind::Html,
                    proto::ObjKind::Pdf => m::ObjKind::Pdf,
                    proto::ObjKind::File => m::ObjKind::File,
                    proto::ObjKind::Preview => m::ObjKind::Preview,
                };
                m::Block { seq: o.seq, ms: o.ms as i64, kind: m::BlockKind::Object(m::ObjCard { oid: o.oid.clone(), kind, name: o.name.clone(), size: o.size, state, artifact: o.artifact }) }
            })
            .collect()
    }
}

/// 合成した塊（差分のカードなど）の「サーバーの通し番号」の位置（物の塊を `cb` の塊と通し番号の順に混ぜる用）。
fn anchor_seq(seq: u64) -> u64 {
    if seq & m::SEQ_OLDER != 0 {
        0 // 「もっと前を読む」の塊（とその差分のカード）は物より前
    } else if seq >= m::SYNTHETIC_SEQ_MIN {
        seq & (m::SYNTHETIC_SEQ_MIN - 1)
    } else {
        seq
    }
}

/// 会話の塊の並びへ、物の塊を通し番号の順に混ぜる。
pub fn merge_objs(blocks: &mut Vec<m::Block>, objs: Vec<m::Block>) {
    for o in objs {
        let at = blocks.iter().position(|b| anchor_seq(b.seq) > o.seq).unwrap_or(blocks.len());
        blocks.insert(at, o);
    }
}

impl PcState {
    // ------------------------------------------------------------ 受ける

    pub(super) fn on_obj(&mut self, r: proto::ObjRef) {
        let Some(lid) = self.epochs.lid_of(r.epoch).map(str::to_owned) else { return };
        self.conv_mut(&lid).put_obj(r);
        self.dirty = true;
    }

    /// `oput`: 頼んでいる物の始め（大きさ）。
    pub(super) fn on_obj_put(&mut self, lid: &str, oid: &str, size: u64) {
        if let Some(x) = self.obj_inflight.as_mut().filter(|x| x.lid == lid && x.oid == oid && x.size.is_none()) {
            x.size = Some(size);
            x.buf.reserve(size.min(proto::OBJ_MAX_BYTES) as usize);
        }
    }

    /// `odat`: 中身の 1 かたまり（位置が続きでなければ壊れた物として捨てる）。
    pub(super) fn on_obj_data(&mut self, oid: &str, off: u64, data: &[u8], now: Instant, out: &mut Vec<Effect>) {
        let Some(x) = self.obj_inflight.as_mut().filter(|x| x.oid == oid) else { return };
        let ok = x.size.is_some_and(|size| off == x.buf.len() as u64 && (x.buf.len() + data.len()) as u64 <= size);
        if ok {
            x.buf.extend_from_slice(data);
            return;
        }
        let lid = x.lid.clone();
        self.obj_inflight = None;
        self.fail_obj_slot(&lid, oid, words::obj_err("bad"), false, out);
        self.obj_pump(now, out);
    }

    /// `oend`: 終わり。大きさと SHA-256 を照らして、合えば控える。
    pub(super) fn on_obj_end(&mut self, oid: &str, sha: &str, now: Instant, out: &mut Vec<Effect>) {
        let Some(x) = self.obj_inflight.take_if(|x| x.oid == oid) else { return };
        let ObjXfer { lid, size, buf, .. } = x;
        if size != Some(buf.len() as u64) || proto::sha256_hex(&buf) != sha {
            self.fail_obj_slot(&lid, oid, tr("obj.mismatch").to_owned(), false, out);
            self.obj_pump(now, out);
            return;
        }
        let bytes = Arc::new(buf);
        self.obj_order += 1;
        let order = self.obj_order;
        let max = self.obj_cache_max;
        let after = self.obj_after.remove(&(lid.clone(), oid.to_owned()));
        let mut file = None;
        if let Some(c) = self.convs.get_mut(&lid) {
            let co = c.objs.iter().find(|o| o.oid == oid);
            let Some(co) = co else {
                // 受け取る間に会話から消えた（始め直しの途中）＝控えない
                self.obj_pump(now, out);
                return;
            };
            // プレビューで中身の印が来ている時は、届いた中身そのものの印で控える（運ぶ間に書き直されても、古い物を今の物と取り違えない）
            let marked = co.kind == proto::ObjKind::Preview && co.key != co.size;
            let got = sha.get(..16).filter(|_| marked).and_then(|h| u64::from_str_radix(h, 16).ok());
            let (co_size, kind, name) = (got.unwrap_or(co.key), co.kind, co.name.clone());
            c.obj_st.insert(oid.to_owned(), ObjSlot { co_size, st: ObjSt::Ready(bytes.clone(), order) });
            c.obj_trim(oid, max);
            c.dirty = true;
            if let Some(a) = after {
                file = Some(Effect::ObjFile { session: lid.clone(), oid: oid.to_owned(), kind: obj_kind(kind), name, bytes, after: a });
            }
        }
        self.obj_trim_all(&lid, oid);
        self.dirty = true;
        out.extend(file);
        self.obj_pump(now, out);
    }

    /// 全部の会話の記憶の合計が上限（`obj_total_max`）を越えていたら、取れた順の古い物から捨てる（今入れた物は捨てない）。
    fn obj_trim_all(&mut self, keep_lid: &str, keep_oid: &str) {
        let total = |s: &PcState| -> usize { s.convs.values().map(|c| c.obj_cached_bytes()).sum() };
        while total(self) > self.obj_total_max {
            let oldest = self
                .convs
                .iter()
                .flat_map(|(l, c)| c.obj_st.iter().filter_map(move |(o, s)| if let ObjSt::Ready(_, n) = &s.st { Some((l.clone(), o.clone(), *n)) } else { None }))
                .filter(|(l, o, _)| !(l == keep_lid && o == keep_oid))
                .min_by_key(|(_, _, n)| *n);
            let Some((l, o, _)) = oldest else { break };
            if let Some(c) = self.convs.get_mut(&l) {
                c.obj_st.remove(&o);
                c.dirty = true;
            }
        }
    }

    /// `oerr`: 取れない時（`busy` だけは少し待って頼み直す）。
    pub(super) fn on_obj_err(&mut self, lid: &str, oid: &str, word: &str, now: Instant, out: &mut Vec<Effect>) {
        let carrying = self.obj_inflight.as_ref().is_some_and(|x| x.lid == lid && x.oid == oid);
        let loading = self.convs.get(lid).is_some_and(|c| matches!(c.obj_st.get(oid), Some(ObjSlot { st: ObjSt::Loading, .. })));
        // 運んでいる最中の物なら、会話が控えから消えていても（カードが無くても）運びを空にする（空にしないと待ちの列が止まる）
        if !carrying && !loading {
            return;
        }
        let key = (lid.to_owned(), oid.to_owned());
        if carrying {
            self.obj_inflight = None;
        }
        if word == "busy" && self.convs.contains_key(lid) {
            let tries = self.obj_tries.entry(key.clone()).or_insert(0);
            *tries += 1;
            if *tries <= OBJ_BUSY_TRIES {
                self.obj_queue.insert(0, key);
                self.obj_hold = Some(now + OBJ_BUSY_WAIT);
                return;
            }
        }
        self.fail_obj_slot(lid, oid, words::obj_err(word), false, out);
        self.obj_pump(now, out);
    }

    /// 物を「取れなかった」にする（待っていた「保存・開く」は取り消して帯で言う）。
    fn fail_obj_slot(&mut self, lid: &str, oid: &str, why: String, link: bool, out: &mut Vec<Effect>) {
        self.obj_queue.retain(|(l, o)| !(l == lid && o == oid));
        self.obj_tries.remove(&(lid.to_owned(), oid.to_owned()));
        let waited = self.obj_after.remove(&(lid.to_owned(), oid.to_owned())).is_some();
        if let Some(c) = self.convs.get_mut(lid) {
            let co_size = c.objs.iter().find(|o| o.oid == oid).map(|o| o.key).unwrap_or(0);
            c.obj_st.insert(oid.to_owned(), ObjSlot { co_size, st: ObjSt::Failed(why.clone(), link) });
            c.dirty = true;
        }
        self.dirty = true;
        if waited {
            out.push(band(tf("obj.fetch_fail", &[("why", &why)]), false));
        }
    }

    // ------------------------------------------------------------ 頼む

    /// 画面の頼み（`ObjFetch`＝`after` なし・`ObjOpen`・`ObjSave`）。
    pub fn act_obj(&mut self, lid: &str, oid: &str, after: Option<ObjAfter>, now: Instant) -> Vec<Effect> {
        let mut out = Vec::new();
        let Some(o) = self.convs.get(lid).and_then(|c| c.objs.iter().find(|o| o.oid == oid)).cloned() else {
            return vec![band(tr("obj.gone"), false)];
        };
        let slot = self.convs.get(lid).and_then(|c| c.obj_st.get(oid)).filter(|s| s.co_size == o.key).map(|s| s.st.clone());
        match slot {
            Some(ObjSt::Ready(bytes, _)) => {
                if let Some(a) = after {
                    out.push(Effect::ObjFile { session: lid.to_owned(), oid: oid.to_owned(), kind: obj_kind(o.kind), name: o.name.clone(), bytes, after: a });
                }
                return out;
            }
            Some(ObjSt::Loading) => {
                if let Some(a) = after {
                    self.obj_after.insert((lid.to_owned(), oid.to_owned()), a);
                }
                return out;
            }
            _ => {}
        }
        let can = self.conn == Conn::Up && self.caps.as_ref().is_some_and(|c| c.can_objs());
        if !can {
            // つながっていない・古いサーバー: カードに訳を出す（つなぎ直したら「まだ頼んでいない」に戻る）
            self.set_obj_failed(lid, oid, o.key, tr("obj.cant_now").to_owned(), true);
            if after.is_some() {
                out.push(band(tr("obj.cant_fetch"), false));
            }
            return out;
        }
        if let Some(c) = self.convs.get_mut(lid) {
            c.obj_st.insert(oid.to_owned(), ObjSlot { co_size: o.key, st: ObjSt::Loading });
            c.dirty = true;
        }
        self.dirty = true;
        if let Some(a) = after {
            self.obj_after.insert((lid.to_owned(), oid.to_owned()), a);
        }
        self.obj_tries.remove(&(lid.to_owned(), oid.to_owned()));
        let key = (lid.to_owned(), oid.to_owned());
        if !self.obj_queue.contains(&key) && !self.obj_inflight.as_ref().is_some_and(|x| x.lid == lid && x.oid == oid) {
            self.obj_queue.push(key);
        }
        self.obj_pump(now, &mut out);
        out
    }

    fn set_obj_failed(&mut self, lid: &str, oid: &str, co_size: u64, why: String, link: bool) {
        if let Some(c) = self.convs.get_mut(lid) {
            c.obj_st.insert(oid.to_owned(), ObjSlot { co_size, st: ObjSt::Failed(why, link) });
            c.dirty = true;
        }
        self.dirty = true;
    }

    /// 待ちの先頭を頼む（運んでいる最中・待つ間・つながっていない間は頼まない）。
    pub(super) fn obj_pump(&mut self, now: Instant, out: &mut Vec<Effect>) {
        if self.obj_inflight.is_some() || self.obj_hold.is_some_and(|t| now < t) {
            return;
        }
        self.obj_hold = None;
        while let Some((lid, oid)) = self.obj_queue.first().cloned() {
            // 会話が控えから消えた待ちは捨てる（頼んでも受け取り先が無い・列を止めない）
            if !self.convs.contains_key(&lid) {
                self.obj_queue.remove(0);
                self.obj_after.remove(&(lid.clone(), oid.clone()));
                self.obj_tries.remove(&(lid, oid));
                continue;
            }
            let Ok(cmd) = proto::cmd_oget(&lid, &oid) else {
                self.obj_queue.remove(0);
                self.fail_obj_slot(&lid, &oid, tr("obj.bad_id").to_owned(), false, out);
                continue;
            };
            if !self.send(&cmd, out) {
                return; // つながっていない・サーバーが言わない＝つなぎ直しで整理される（`obj_reset`）
            }
            self.obj_queue.remove(0);
            self.obj_inflight = Some(ObjXfer { lid, oid, size: None, buf: Vec::new(), started: now });
            return;
        }
    }

    /// 見回り: 運びの時間切れと、待ちの先頭を頼む。
    pub(super) fn obj_tick(&mut self, now: Instant, out: &mut Vec<Effect>) {
        if let Some(x) = self.obj_inflight.clone().filter(|x| now.duration_since(x.started) > OBJ_TIMEOUT) {
            self.obj_inflight = None;
            self.fail_obj_slot(&x.lid, &x.oid, words::obj_err("timeout"), false, out);
        }
        self.obj_pump(now, out);
    }

    /// つなぎが切れた・つなぎ直した: 頼み中の物は「まだ頼んでいない」に戻す（つながりのせいで取れなかった物も）。
    pub(super) fn obj_reset(&mut self, reconnect: bool) {
        // 「保存」「保存して開く」を待っていた頼みは消える＝帯で言う（`PcState::on_event` の終わり）
        self.obj_lost += self.obj_after.len();
        self.obj_inflight = None;
        self.obj_queue.clear();
        self.obj_after.clear();
        self.obj_tries.clear();
        self.obj_hold = None;
        for c in self.convs.values_mut() {
            let before = c.obj_st.len();
            c.obj_st.retain(|_, s| !matches!(s.st, ObjSt::Loading) && !(reconnect && matches!(s.st, ObjSt::Failed(_, true))));
            if c.obj_st.len() != before {
                c.dirty = true;
            }
        }
    }

    /// 物の運び・待ちがあるか（見回りの間隔を短くする）。
    pub(super) fn obj_busy(&self) -> bool {
        self.obj_inflight.is_some() || !self.obj_queue.is_empty()
    }
}

pub(super) fn obj_kind(k: proto::ObjKind) -> m::ObjKind {
    match k {
        proto::ObjKind::Image => m::ObjKind::Image,
        proto::ObjKind::Markdown => m::ObjKind::Markdown,
        proto::ObjKind::Html => m::ObjKind::Html,
        proto::ObjKind::Pdf => m::ObjKind::Pdf,
        proto::ObjKind::File => m::ObjKind::File,
        proto::ObjKind::Preview => m::ObjKind::Preview,
    }
}

// ---------------------------------------------------------------- 保存・開く（入出力・`Bridge` が持つ）

/// 保存と「開く」の置き場・開き方。試験は一時の置き場と記録だけの開き方に替える。
#[derive(Clone)]
pub struct ObjFiles {
    /// 「保存して開く」の置き場（OS の一時の置き場の下の `Wa-Ai/obj`）。
    pub temp: PathBuf,
    /// 「保存」の置き場（ユーザーのダウンロード・無ければ一時の置き場）。
    pub downloads: PathBuf,
    /// OS の既定のアプリで開く（呼ぶだけ・待たない）。
    pub open: Arc<dyn Fn(&Path) -> Result<(), String> + Send + Sync>,
}

impl ObjFiles {
    pub fn system() -> ObjFiles {
        let temp = std::env::temp_dir().join("Wa-Ai").join("obj");
        // ダウンロードは Windows の Known Folder から（無ければ <ホーム>/Downloads → ホーム → 一時フォルダ）
        let home_dir = || std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from).filter(|p| p.is_dir());
        let dl_fallback = || home_dir().map(|h| h.join("Downloads")).filter(|p| p.is_dir());
        let downloads = known_downloads().filter(|p| p.is_dir()).or_else(dl_fallback).or_else(home_dir).unwrap_or_else(|| temp.clone());
        ObjFiles { temp, downloads, open: Arc::new(|p| open_default(p)) }
    }
}

/// 保存したファイルの場所をフォルダで開く（Windows は Explorer の `/select,` でファイルを選択・ほかは親フォルダ）。
pub fn reveal_in_folder(p: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        let mut arg = std::ffi::OsString::from("/select,");
        arg.push(p.as_os_str());
        std::process::Command::new(explorer_path()).arg(arg).spawn().map(|_| ()).map_err(|e| e.to_string())
    }
    #[cfg(not(windows))]
    {
        let dir = p.parent().unwrap_or(p);
        std::process::Command::new("xdg-open").arg(dir).spawn().map(|_| ()).map_err(|e| e.to_string())
    }
}

/// OS の既定のアプリで開く。HTML・PDF とも**ファイルとして OS に渡すだけ**（Wa-Ai の中では動かさない）。道は 1 つの引数で渡す（シェルを通さない）。
fn open_default(p: &Path) -> Result<(), String> {
    #[cfg(windows)]
    let mut cmd = std::process::Command::new(explorer_path());
    #[cfg(not(windows))]
    let mut cmd = std::process::Command::new("xdg-open");
    cmd.arg(p).spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// `%SystemRoot%\explorer.exe` のフルパス（PATH の探し順に頼らない）。
#[cfg(windows)]
pub(crate) fn explorer_path() -> PathBuf {
    let root = std::env::var_os("SystemRoot").or_else(|| std::env::var_os("windir")).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("C:\\Windows"));
    root.join("explorer.exe")
}

/// Windows の Known Folder「ダウンロード」（`SHGetKnownFolderPath`・移した場所にも従う）。取れなければ None。
#[cfg(windows)]
pub(crate) fn known_downloads() -> Option<PathBuf> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{FOLDERID_Downloads, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
    // SAFETY: 戻りの文字列は OS が確保する物＝読んだ後に CoTaskMemFree で返す。
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.map(PathBuf::from)
    }
}

#[cfg(not(windows))]
pub(crate) fn known_downloads() -> Option<PathBuf> {
    None
}

/// ファイル名に使える字だけにした名前の本体（道の区切り・制御の字・Windows で使えない字を `_` に・前後の空白と点を落とし・40 字まで）。
pub fn safe_stem(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let stem = match base.rfind('.') {
        Some(i) if i > 0 => &base[..i],
        _ => base,
    };
    let cleaned: String = stem.chars().map(|c| if c.is_control() || "<>:\"/\\|?*,".contains(c) { '_' } else { c }).take(40).collect();
    let cleaned = cleaned.trim_matches(|c: char| c.is_whitespace() || c == '.').to_owned();
    // Windows の予約名（CON・PRN・AUX・NUL・CONIN$・CONOUT$・COM1〜9・LPT1〜9・上付き数字の COM¹ 等）は、最初の点より前（後ろの空白も落として）で照らす（`NUL.tar.gz` も予約）
    let head = cleaned.split('.').next().unwrap_or("").trim_end().to_uppercase();
    let reserved = matches!(head.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || (head.chars().count() == 4 && (head.starts_with("COM") || head.starts_with("LPT")) && matches!(head.chars().last(), Some('1'..='9' | '\u{b9}' | '\u{b2}' | '\u{b3}')));
    if cleaned.is_empty() || reserved { tr("obj.default_name").to_owned() } else { cleaned }
}

/// 中身の頭から画像の拡張子を決める（読めなければ png）。
fn image_ext(bytes: &[u8]) -> &'static str {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => "png",
        [0xFF, 0xD8, 0xFF, ..] => "jpg",
        [b'G', b'I', b'F', b'8', ..] => "gif",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "webp",
        _ => "png",
    }
}

/// 汎用ファイル（`ObjKind::File`）で許す拡張子（小文字・表の外は `bin`）。
pub fn file_ext_for(name: &str) -> &'static str {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let ext = match base.rfind('.') {
        Some(i) if i + 1 < base.len() => base[i + 1..].to_ascii_lowercase(),
        _ => String::new(),
    };
    match ext.as_str() {
        "apk" => "apk",
        "zip" => "zip",
        "txt" => "txt",
        "csv" => "csv",
        "json" => "json",
        "log" => "log",
        _ => "bin",
    }
}

/// 保存するファイル名（拡張子は名前を信じず、種類（画像は中身の形・汎用ファイルは許す拡張子の表）で決める）。
pub fn file_name_for(kind: m::ObjKind, name: &str, bytes: &[u8]) -> String {
    let ext = match kind {
        m::ObjKind::Image => image_ext(bytes),
        m::ObjKind::File => file_ext_for(name),
        _ => kind.ext(),
    };
    format!("{}.{ext}", safe_stem(name))
}

/// 同じ名前があれば「名前 (`first_dup`).拡張子」…にして、上書きせずに書く。
pub fn write_unique_from(dir: &Path, file_name: &str, bytes: &[u8], first_dup: u32) -> std::io::Result<PathBuf> {
    use std::io::Write;
    std::fs::create_dir_all(dir)?;
    let (stem, ext) = match file_name.rfind('.') {
        Some(i) if i > 0 => (&file_name[..i], &file_name[i..]),
        _ => (file_name, ""),
    };
    let p0 = dir.join(file_name);
    match std::fs::OpenOptions::new().write(true).create_new(true).open(&p0) {
        Ok(mut f) => {
            f.write_all(bytes)?;
            return Ok(p0);
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e),
    }
    for n in first_dup..1000 {
        let p = dir.join(format!("{stem} ({n}){ext}"));
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&p) {
            Ok(mut f) => {
                f.write_all(bytes)?;
                return Ok(p);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::other(tr("obj.too_many_same")))
}

/// 同じ名前があれば「名前 (2).拡張子」…にして、上書きせずに書く。
pub fn write_unique(dir: &Path, file_name: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
    write_unique_from(dir, file_name, bytes, 2)
}

/// HTML を開く時に頭へ足す CSP の meta（外への読み込み・script・外の画像を止める＝サーバー README 以前の描く側の注意①）。
pub const HTML_CSP: &str = "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; img-src data:; style-src 'unsafe-inline'\">";

/// 保存した物に「インターネットから来た」印（Windows の `Zone.Identifier`・ZoneId=3）を付ける＝開く時に保護ビュー・警告が効く。付けられなければ記録だけ。
fn mark_from_web(p: &Path) {
    #[cfg(windows)]
    {
        let ads = format!("{}:Zone.Identifier", p.display());
        if let Err(e) = std::fs::write(&ads, "[ZoneTransfer]\r\nZoneId=3\r\n") {
            eprintln!("Wa-Ai: 保存したファイルに Zone.Identifier を付けられませんでした（{e}）: {}", p.display());
        }
    }
    #[cfg(not(windows))]
    let _ = p;
}

impl ObjFiles {
    fn mark_and_open(&self, p: &Path) -> Result<(), String> {
        mark_from_web(p);
        (self.open)(p)
    }

    /// `Effect::ObjFile` を行う。帯に出す字と成功か、保存した道（成功時）を返す。HTML は頭に CSP を足して書く・保存した物には「インターネットから」の印を付ける。
    /// プレビューの束はここでは扱わない（記憶の中だけに持つ＝ディスクへ書かない・`preview::Previews` が開く）。
    pub fn run_with_path(&self, kind: m::ObjKind, name: &str, bytes: &[u8], after: ObjAfter) -> (String, bool, Option<PathBuf>) {
        if kind == m::ObjKind::Preview {
            return (tf("preview.fail", &[("e", tr("preview.err_broken"))]), false, None);
        }
        let file_name = file_name_for(kind, name, bytes);
        let written;
        let bytes = if kind == m::ObjKind::Html && after == ObjAfter::Open {
            written = [HTML_CSP.as_bytes(), bytes].concat();
            &written[..]
        } else {
            bytes
        };
        match after {
            ObjAfter::Save => {
                let first_dup = if kind == m::ObjKind::File { 1 } else { 2 };
                match write_unique_from(&self.downloads, &file_name, bytes, first_dup) {
                    Ok(p) => {
                        mark_from_web(&p);
                        (tf("obj.saved", &[("path", &p.display().to_string())]), true, Some(p))
                    }
                    Err(e) => (tf("obj.save_fail", &[("e", &e.to_string())]), false, None),
                }
            }
            ObjAfter::Open => match write_unique(&self.temp, &file_name, bytes) {
                Ok(p) => match self.mark_and_open(&p) {
                    Ok(()) => (tf("obj.opened", &[("path", &p.display().to_string())]), true, Some(p)),
                    Err(e) => (tf("obj.saved_not_opened", &[("e", &e.to_string()), ("path", &p.display().to_string())]), false, Some(p)),
                },
                Err(e) => (tf("obj.save_fail", &[("e", &e.to_string())]), false, None),
            },
        }
    }

    /// `Effect::ObjFile` を行う。帯に出す字と成功かを返す。
    pub fn run(&self, kind: m::ObjKind, name: &str, bytes: &[u8], after: ObjAfter) -> (String, bool) {
        let (text, ok, _) = self.run_with_path(kind, name, bytes, after);
        (text, ok)
    }
}

#[cfg(test)]
mod tests {
    use super::super::pc::tests::*;
    use super::*;
    use pc_core::link::{Event, State};
    use pc_core::proto::{BlockKind as PK, Msg};
    use std::sync::Mutex;

    const OID1: &str = "0123456789ab";
    const OID2: &str = "ba9876543210";
    const OID3: &str = "aaaaaaaaaaaa";

    fn b64(s: &str) -> String {
        proto::cmd_csay(LID, s, false).unwrap().split(' ').nth(2).unwrap().to_owned()
    }

    fn b64_bytes(data: &[u8]) -> String {
        proto::cmd_fdat(1, data, 0).unwrap().split(' ').nth(3).unwrap().to_owned()
    }

    fn co(epoch: u32, seq: u64, oid: &str, kind: &str, size: u64, name: &str) -> Msg {
        proto::parse(&format!("co {epoch} {seq} {} {oid} {kind} {size} {}", 1000 * seq, b64(name))).expect("co の行")
    }

    fn sends(fx: &[Effect]) -> Vec<String> {
        fx.iter().filter_map(|e| if let Effect::Send(s) = e { Some(s.clone()) } else { None }).collect()
    }

    fn bands(fx: &[Effect]) -> Vec<(String, bool)> {
        fx.iter().filter_map(|e| if let Effect::Band(b) = e { Some((b.text.clone(), b.ok)) } else { None }).collect()
    }

    fn files(fx: &[Effect]) -> Vec<(m::ObjKind, String, Vec<u8>, ObjAfter)> {
        fx.iter().filter_map(|e| if let Effect::ObjFile { kind, name, bytes, after, .. } = e { Some((*kind, name.clone(), bytes.to_vec(), *after)) } else { None }).collect()
    }

    /// サーバーの能力（物の塊・CLI の「/」・オーケストラ）。
    fn caps_objs() -> proto::Caps {
        let mut c = caps_all();
        c.0.extend(["objs", "slash", "slash2", "agyboost", "mwatch"].map(String::from));
        c
    }

    /// 物の塊を言えるサーバーの会話 1 本（塊 1 と 3 がある・止まっている）。
    fn objs_ready(now: Instant) -> PcState {
        let mut pc = PcState::new("pc1", "自宅", now);
        pc.on_event(Event::State(State::Up), now);
        pc.on_event(Event::Msg(Msg::Caps(caps_objs())), now);
        msg(&mut pc, Msg::Sessions(vec![session(LID, "会話A", 5)]), now);
        msg(&mut pc, Msg::ConvStart { lid: LID.into(), epoch: 1 }, now);
        msg(&mut pc, Msg::Block(blk(1, 1, PK::User, "絵を描いて")), now);
        msg(&mut pc, Msg::Block(blk(1, 3, PK::Assistant, "描きました")), now);
        msg(&mut pc, Msg::ConvState { epoch: 1, state: proto::ConvState::Idle }, now);
        pc
    }

    /// サーバーが `oget` に返す行（oput → odat… → oend）を、本物と同じ字で流す。`sha` が None なら正しい値。
    fn deliver(pc: &mut PcState, oid: &str, data: &[u8], sha: Option<&str>, now: Instant) -> Vec<Effect> {
        let mut fx = Vec::new();
        fx.extend(msg(pc, proto::parse(&format!("oput {LID} {oid} {} i {}", data.len(), b64("x.png"))).unwrap(), now));
        for (i, ch) in data.chunks(proto::FILE_CHUNK).enumerate() {
            fx.extend(msg(pc, proto::parse(&format!("odat {oid} {} {}", i * proto::FILE_CHUNK, b64_bytes(ch))).unwrap(), now));
        }
        let sha = sha.map(str::to_owned).unwrap_or_else(|| proto::sha256_hex(data));
        fx.extend(msg(pc, proto::parse(&format!("oend {oid} {sha}")).unwrap(), now));
        fx
    }

    fn deliver_to(pc: &mut PcState, lid: &str, oid: &str, data: &[u8], now: Instant) {
        msg(pc, proto::parse(&format!("oput {lid} {oid} {} i {}", data.len(), b64("x.png"))).unwrap(), now);
        msg(pc, proto::parse(&format!("odat {oid} 0 {}", b64_bytes(data))).unwrap(), now);
        msg(pc, proto::parse(&format!("oend {oid} {}", proto::sha256_hex(data))).unwrap(), now);
    }

    fn objs_of(pc: &PcState) -> Vec<m::ObjCard> {
        pc.detail(LID, 0).unwrap().blocks.iter().filter_map(|b| if let m::BlockKind::Object(c) = &b.kind { Some(c.clone()) } else { None }).collect()
    }

    fn state_of(pc: &PcState, oid: &str) -> m::ObjState {
        objs_of(pc).into_iter().find(|c| c.oid == oid).map(|c| c.state).expect("その物が無い")
    }

    fn pattern(n: usize) -> Vec<u8> {
        (0..n).map(|i| (i * 7 % 251) as u8).collect()
    }

    #[test]
    fn co_lines_are_mixed_into_the_flow_by_sequence_and_one_oid_is_one_row() {
        let now = Instant::now();
        let mut pc = objs_ready(now);
        msg(&mut pc, co(1, 2, OID1, "i", 5000, "画像.png"), now);
        msg(&mut pc, co(1, 4, OID2, "h", 900, "report.html"), now);
        let d = pc.detail(LID, 0).unwrap();
        let order: Vec<(u64, &str)> = d
            .blocks
            .iter()
            .map(|b| (b.seq, match &b.kind {
                m::BlockKind::User(_) => "user",
                m::BlockKind::Assistant(_) => "ai",
                m::BlockKind::Object(_) => "obj",
                _ => "other",
            }))
            .collect();
        assert_eq!(order, vec![(1, "user"), (2, "obj"), (3, "ai"), (4, "obj")], "cb と同じ通し番号の順に混ざる");
        let cards = objs_of(&pc);
        assert_eq!((cards[0].kind, cards[0].name.as_str(), cards[0].size, &cards[0].state), (m::ObjKind::Image, "画像.png", 5000, &m::ObjState::Idle));
        assert_eq!(cards[1].kind, m::ObjKind::Html);
        // 同じ oid が大きさ違いでもう一度来たら、新しい大きさ・通し番号の 1 行に置き換わる
        msg(&mut pc, co(1, 6, OID1, "i", 7000, "画像.png"), now);
        let cards = objs_of(&pc);
        assert_eq!(cards.len(), 2);
        let again = pc.detail(LID, 0).unwrap().blocks.iter().filter_map(|b| if let m::BlockKind::Object(c) = &b.kind { Some((b.seq, c.oid.clone(), c.size)) } else { None }).collect::<Vec<_>>();
        assert_eq!(again, vec![(4, OID2.to_owned(), 900), (6, OID1.to_owned(), 7000)]);
        // 始め直し（conv … start）: カードは空になり、同じ oid の `co` がもう一度来て元に戻る
        msg(&mut pc, Msg::ConvStart { lid: LID.into(), epoch: 2 }, now);
        assert!(pc.convs[LID].objs.is_empty());
        msg(&mut pc, Msg::Block(blk(2, 1, PK::User, "絵を描いて")), now);
        msg(&mut pc, co(2, 2, OID1, "i", 7000, "画像.png"), now);
        assert_eq!(objs_of(&pc).len(), 1);
        // 知らない番の `co` は読み捨てる
        msg(&mut pc, co(99, 9, OID3, "i", 1, "x.png"), now);
        assert_eq!(objs_of(&pc).len(), 1);
    }

    #[test]
    fn hello_says_sessions_11_to_a_receiver_that_says_objs_and_10_to_an_old_one() {
        let now = Instant::now();
        let mut pc = PcState::new("pc1", "自宅", now);
        pc.on_event(Event::State(State::Up), now);
        let fx = pc.on_event(Event::Msg(Msg::Caps(caps_objs())), now);
        assert_eq!(sends(&fx)[0], "sessions 11");
        let (_, fx) = up(now);
        assert_eq!(sends(&fx)[0], "sessions 10", "objs を言わない古い受け口は今まで通り");
    }

    #[test]
    fn a_picture_is_fetched_with_oget_checked_by_size_and_sha256_and_kept() {
        let now = Instant::now();
        let mut pc = objs_ready(now);
        msg(&mut pc, co(1, 2, OID1, "i", 10_000, "画像.png"), now);
        let fx = pc.act_obj(LID, OID1, None, now);
        assert_eq!(sends(&fx), vec![format!("oget {LID} {OID1}")]);
        assert_eq!(state_of(&pc, OID1), m::ObjState::Loading);
        // 運んでいる間に別の物を頼んでも、サーバーは 1 本ずつ＝待たせる
        msg(&mut pc, co(1, 4, OID2, "i", 300, "二枚目.png"), now);
        let fx = pc.act_obj(LID, OID2, None, now);
        assert!(sends(&fx).is_empty(), "運んでいる間は次を頼まない: {fx:?}");
        let data = pattern(10_000);
        let fx = deliver(&mut pc, OID1, &data, None, now);
        match state_of(&pc, OID1) {
            m::ObjState::Ready(b) => assert_eq!(&**b.0, &data, "中身が 1 バイトも違わない（3 かたまりに分けて来た）"),
            s => panic!("{s:?}"),
        }
        assert_eq!(sends(&fx), vec![format!("oget {LID} {OID2}")], "1 本終わったら待っていた次を頼む");
        // 取れた物はもう頼まない
        assert!(sends(&pc.act_obj(LID, OID1, None, now)).is_empty());
        assert_eq!(state_of(&pc, OID2), m::ObjState::Loading);
    }

    #[test]
    fn a_wrong_sha256_a_wrong_size_or_a_gap_in_the_chunks_is_thrown_away_and_the_next_one_goes_on() {
        let now = Instant::now();
        let mut pc = objs_ready(now);
        msg(&mut pc, co(1, 2, OID1, "i", 100, "a.png"), now);
        msg(&mut pc, co(1, 4, OID2, "i", 100, "b.png"), now);
        msg(&mut pc, co(1, 5, OID3, "i", 100, "c.png"), now);
        pc.act_obj(LID, OID1, None, now);
        pc.act_obj(LID, OID2, None, now);
        pc.act_obj(LID, OID3, None, now);
        // sha256 が合わない
        let fx = deliver(&mut pc, OID1, &pattern(100), Some(&"0".repeat(64)), now);
        assert!(matches!(state_of(&pc, OID1), m::ObjState::Failed(w) if w.contains("合いません")), "{:?}", state_of(&pc, OID1));
        assert_eq!(sends(&fx), vec![format!("oget {LID} {OID2}")], "失敗しても次の頼みは進む");
        // 位置が続きでない（途中が抜けた）
        msg(&mut pc, proto::parse(&format!("oput {LID} {OID2} 100 i {}", b64("b.png"))).unwrap(), now);
        let fx = msg(&mut pc, proto::parse(&format!("odat {OID2} 50 {}", b64_bytes(&pattern(50)))).unwrap(), now);
        assert!(matches!(state_of(&pc, OID2), m::ObjState::Failed(w) if w.contains("壊れ")), "{:?}", state_of(&pc, OID2));
        assert_eq!(sends(&fx), vec![format!("oget {LID} {OID3}")]);
        // 言った大きさより少ない（oend が早い）
        msg(&mut pc, proto::parse(&format!("oput {LID} {OID3} 100 i {}", b64("c.png"))).unwrap(), now);
        msg(&mut pc, proto::parse(&format!("odat {OID3} 0 {}", b64_bytes(&pattern(60)))).unwrap(), now);
        msg(&mut pc, proto::parse(&format!("oend {OID3} {}", proto::sha256_hex(&pattern(60)))).unwrap(), now);
        assert!(matches!(state_of(&pc, OID3), m::ObjState::Failed(_)));
        // 失敗した物は押せば頼み直せる（取れるまでカードに訳が残る）
        let fx = pc.act_obj(LID, OID1, None, now);
        assert_eq!(sends(&fx), vec![format!("oget {LID} {OID1}")]);
        deliver(&mut pc, OID1, &pattern(100), None, now);
        assert!(matches!(state_of(&pc, OID1), m::ObjState::Ready(_)));
    }

    #[test]
    fn busy_is_retried_after_a_short_wait_and_other_words_become_a_short_reason_on_the_card() {
        let now = Instant::now();
        let mut pc = objs_ready(now);
        msg(&mut pc, co(1, 2, OID1, "i", 100, "a.png"), now);
        pc.act_obj(LID, OID1, None, now);
        msg(&mut pc, proto::parse(&format!("oerr {LID} {OID1} busy")).unwrap(), now);
        assert_eq!(state_of(&pc, OID1), m::ObjState::Loading, "busy は取れなかったとしない");
        let mut fx = vec![];
        pc.tick(now + Duration::from_secs(1), &mut fx);
        assert!(sends(&fx).iter().all(|s| !s.starts_with("oget")), "少しの間は待つ: {fx:?}");
        pc.tick(now + Duration::from_secs(3), &mut fx);
        assert_eq!(sends(&fx).iter().filter(|s| s.starts_with("oget")).count(), 1, "待った後にもう一度頼む: {fx:?}");
        // gone・deny・big・bad・timeout・stop はカードの訳になる
        for (word, part) in [("gone", "見つかりません"), ("deny", "出さない"), ("big", "大きすぎ"), ("bad", "壊れ"), ("timeout", "時間"), ("stop", "取れません"), ("zzz", "原因が分かりませんでした")] {
            msg(&mut pc, proto::parse(&format!("oerr {LID} {OID1} {word}")).unwrap(), now);
            assert!(matches!(state_of(&pc, OID1), m::ObjState::Failed(w) if w.contains(part)), "{word}: {:?}", state_of(&pc, OID1));
            pc.act_obj(LID, OID1, None, now); // 頼み直す（次の語を受ける）
            assert_eq!(state_of(&pc, OID1), m::ObjState::Loading);
        }
    }

    #[test]
    fn busy_gives_up_after_ten_tries() {
        let now = Instant::now();
        let mut pc = objs_ready(now);
        msg(&mut pc, co(1, 2, OID1, "i", 100, "a.png"), now);
        pc.act_obj(LID, OID1, None, now);
        let mut t = now;
        for _ in 0..10 {
            msg(&mut pc, proto::parse(&format!("oerr {LID} {OID1} busy")).unwrap(), t);
            t += Duration::from_secs(3);
            let mut fx = vec![];
            pc.tick(t, &mut fx);
            assert_eq!(sends(&fx).iter().filter(|s| s.starts_with("oget")).count(), 1);
        }
        msg(&mut pc, proto::parse(&format!("oerr {LID} {OID1} busy")).unwrap(), t);
        assert!(matches!(state_of(&pc, OID1), m::ObjState::Failed(w) if w.contains("別のファイルを運んで")), "{:?}", state_of(&pc, OID1));
    }

    #[test]
    fn a_receiver_that_does_not_say_objs_or_a_dropped_link_shows_a_reason_and_comes_back_after_reconnecting() {
        let now = Instant::now();
        // objs を言わないサーバー（`co` は来ないが、来てしまっても oget は送らない）
        let (mut old, _) = up(now);
        msg(&mut old, Msg::Sessions(vec![session(LID, "会話A", 5)]), now);
        msg(&mut old, Msg::ConvStart { lid: LID.into(), epoch: 1 }, now);
        msg(&mut old, Msg::Block(blk(1, 1, PK::User, "x")), now);
        msg(&mut old, co(1, 2, OID1, "i", 100, "a.png"), now);
        let fx = old.act_obj(LID, OID1, None, now);
        assert!(sends(&fx).is_empty());
        assert!(matches!(state_of(&old, OID1), m::ObjState::Failed(_)));
        // つなぎが切れた: 運んでいる最中・待ちの物は「まだ頼んでいない」に戻る
        let mut pc = objs_ready(now);
        msg(&mut pc, co(1, 2, OID1, "i", 100, "a.png"), now);
        msg(&mut pc, co(1, 4, OID2, "i", 100, "b.png"), now);
        pc.act_obj(LID, OID1, None, now);
        pc.act_obj(LID, OID2, None, now);
        assert!(pc.obj_inflight.is_some() && pc.obj_queue.len() == 1);
        pc.on_event(Event::State(State::Down), now);
        assert!(pc.obj_inflight.is_none() && pc.obj_queue.is_empty());
        assert_eq!((state_of(&pc, OID1), state_of(&pc, OID2)), (m::ObjState::Idle, m::ObjState::Idle));
        // 切れている間に頼むとカードに訳が出る（取り直しの輪にならない）・つなぎ直したら「まだ頼んでいない」に戻って画面が頼み直せる
        let fx = pc.act_obj(LID, OID1, None, now);
        assert!(sends(&fx).is_empty());
        assert!(matches!(state_of(&pc, OID1), m::ObjState::Failed(_)));
        pc.on_event(Event::State(State::Up), now);
        pc.on_event(Event::Msg(Msg::Caps(caps_objs())), now);
        assert_eq!(state_of(&pc, OID1), m::ObjState::Idle);
    }

    #[test]
    fn a_transfer_that_never_finishes_times_out() {
        let now = Instant::now();
        let mut pc = objs_ready(now);
        msg(&mut pc, co(1, 2, OID1, "i", 100, "a.png"), now);
        pc.act_obj(LID, OID1, None, now);
        let mut fx = vec![];
        pc.tick(now + Duration::from_secs(100), &mut fx);
        assert_eq!(state_of(&pc, OID1), m::ObjState::Loading);
        pc.tick(now + Duration::from_secs(151), &mut fx);
        assert!(matches!(state_of(&pc, OID1), m::ObjState::Failed(w) if w.contains("時間")));
        assert!(pc.obj_inflight.is_none());
    }

    #[test]
    fn the_memory_limit_per_conversation_drops_the_oldest_and_it_is_fetched_again_when_seen() {
        let now = Instant::now();
        let mut pc = objs_ready(now);
        pc.obj_cache_max = 10;
        for (seq, oid) in [(2, OID1), (4, OID2), (5, OID3)] {
            msg(&mut pc, co(1, seq, oid, "i", 6, "x.png"), now);
        }
        for oid in [OID1, OID2] {
            pc.act_obj(LID, oid, None, now);
            deliver(&mut pc, oid, &pattern(6), None, now);
        }
        assert_eq!(state_of(&pc, OID1), m::ObjState::Idle, "上限（10 バイト）を越えたので古い方を捨てた");
        assert!(matches!(state_of(&pc, OID2), m::ObjState::Ready(_)));
        // 捨てた物は、また見える所に来れば（Idle）取り直せる
        let fx = pc.act_obj(LID, OID1, None, now);
        assert_eq!(sends(&fx), vec![format!("oget {LID} {OID1}")]);
        deliver(&mut pc, OID1, &pattern(6), None, now);
        assert_eq!(state_of(&pc, OID2), m::ObjState::Idle, "今度は古くなった OID2 が捨てられる");
        // 大きさが変わった `co` が来たら、取れていた中身も捨てる（古い中身を見せない）
        msg(&mut pc, co(1, 8, OID1, "i", 9, "x.png"), now);
        assert_eq!(state_of(&pc, OID1), m::ObjState::Idle);
    }

    #[test]
    fn open_and_save_wait_for_the_bytes_and_then_hand_the_file_to_the_bridge() {
        let now = Instant::now();
        let mut pc = objs_ready(now);
        msg(&mut pc, co(1, 2, OID1, "h", 50, "report.html"), now);
        msg(&mut pc, co(1, 4, OID2, "i", 6, "図.png"), now);
        // 押した時だけ取る（html は頼まない限り取らない）
        assert!(sends(&pc.act_obj(LID, OID2, Some(ObjAfter::Save), now)).len() == 1);
        let fx = deliver(&mut pc, OID2, &pattern(6), None, now);
        assert_eq!(files(&fx), vec![(m::ObjKind::Image, "図.png".to_owned(), pattern(6), ObjAfter::Save)], "取れたら保存の頼みが出る");
        // 取れている物の「保存」はすぐ
        assert_eq!(files(&pc.act_obj(LID, OID2, Some(ObjAfter::Save), now)).len(), 1);
        // html の「保存して開く」
        let fx = pc.act_obj(LID, OID1, Some(ObjAfter::Open), now);
        assert_eq!(sends(&fx), vec![format!("oget {LID} {OID1}")]);
        let fx = deliver(&mut pc, OID1, &pattern(50), None, now);
        assert_eq!(files(&fx), vec![(m::ObjKind::Html, "report.html".to_owned(), pattern(50), ObjAfter::Open)]);
        // 取れなかった時は「保存して開く」を取り消して帯で言う
        msg(&mut pc, co(1, 6, OID3, "p", 50, "a.pdf"), now);
        pc.act_obj(LID, OID3, Some(ObjAfter::Open), now);
        let fx = msg(&mut pc, proto::parse(&format!("oerr {LID} {OID3} gone")).unwrap(), now);
        assert!(bands(&fx).iter().any(|(t, ok)| !ok && t.contains("取れませんでした")), "{fx:?}");
        let fx = pc.act_obj(LID, OID3, None, now);
        let fx2 = deliver(&mut pc, OID3, &pattern(50), None, now);
        assert!(!sends(&fx).is_empty() && files(&fx2).is_empty(), "取り消した後の頼みは保存しない");
        // 会話に無い物
        assert!(!bands(&pc.act_obj(LID, "ffffffffffff", None, now))[0].1);
    }

    #[test]
    fn file_names_are_safe_and_the_extension_comes_from_the_kind_not_the_name() {
        assert_eq!(safe_stem("../../evil:name?.png"), "evil_name_");
        assert_eq!(safe_stem("C:\\x\\y\\report.v2.html"), "report.v2");
        assert_eq!(safe_stem("CON.txt"), "ファイル");
        // 予約名は最初の点より前で照らす・`,` も使わない・上付き数字・CONIN$ も
        for bad in ["NUL.tar.gz", "COM1.x.png", "COM\u{b9}.txt", "lpt\u{b3}.md", "CONIN$.txt", "CONOUT$", "con .txt", "Aux"] {
            assert_eq!(safe_stem(bad), "ファイル", "{bad}");
        }
        assert_eq!(safe_stem("a,b,c.png"), "a_b_c");
        assert_eq!(safe_stem("COM10.txt"), "COM10", "COM10 は予約名ではない");
        assert_eq!(safe_stem("console.txt"), "console");
        assert_eq!(safe_stem("  . "), "ファイル");
        assert_eq!(safe_stem(&"あ".repeat(100)).chars().count(), 40);
        assert_eq!(file_name_for(m::ObjKind::Pdf, "setup.exe", b"%PDF-1.7"), "setup.pdf", "名前の拡張子は信じない");
        assert_eq!(file_name_for(m::ObjKind::Html, "a.png", b"<html>"), "a.html");
        assert_eq!(file_name_for(m::ObjKind::Markdown, "メモ.txt", b"# x"), "メモ.md");
        assert_eq!(file_name_for(m::ObjKind::Image, "x.exe", &[0x89, b'P', b'N', b'G', 1]), "x.png");
        assert_eq!(file_name_for(m::ObjKind::Image, "x.png", &[0xFF, 0xD8, 0xFF, 0xE0]), "x.jpg", "絵は中身の形で決める");
        assert_eq!(file_name_for(m::ObjKind::Image, "x", b"GIF89a"), "x.gif");
        assert_eq!(file_name_for(m::ObjKind::Image, "x", b"RIFF1234WEBPVP8 "), "x.webp");
    }

    fn scratch(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("tact-objs-{tag}-{}-{:?}", std::process::id(), std::thread::current().id()));
        let _ = std::fs::remove_dir_all(&p);
        p
    }

    #[test]
    fn saving_never_overwrites_and_open_hands_the_saved_path_to_the_os_opener() {
        let root = scratch("files");
        let opened: Arc<Mutex<Vec<PathBuf>>> = Arc::new(Mutex::new(vec![]));
        let rec = opened.clone();
        let files = ObjFiles { temp: root.join("temp"), downloads: root.join("dl"), open: Arc::new(move |p| { rec.lock().unwrap().push(p.to_owned()); Ok(()) }) };
        let (t1, ok1) = files.run(m::ObjKind::Pdf, "見積.exe", b"%PDF-1", ObjAfter::Save);
        let (t2, ok2) = files.run(m::ObjKind::Pdf, "見積.exe", b"%PDF-2", ObjAfter::Save);
        assert!(ok1 && ok2 && t1.contains("保存しました") && t2.contains("見積 (2).pdf"), "{t1} / {t2}");
        assert_eq!(std::fs::read(root.join("dl").join("見積.pdf")).unwrap(), b"%PDF-1", "前の物を上書きしない");
        assert_eq!(std::fs::read(root.join("dl").join("見積 (2).pdf")).unwrap(), b"%PDF-2");
        // 開く: 一時の置き場へ保存した道を OS の開き方へ渡す（html の中身は Wa-Ai の中では動かさない）
        let (t, ok) = files.run(m::ObjKind::Html, "r.html", b"<script>alert(1)</script>", ObjAfter::Open);
        assert!(ok && t.contains("開きました"), "{t}");
        let got = opened.lock().unwrap().clone();
        assert_eq!(got.len(), 1);
        assert!(got[0].starts_with(root.join("temp")) && got[0].extension().is_some_and(|e| e == "html"), "{got:?}");
        assert_eq!(std::fs::read(&got[0]).unwrap(), [HTML_CSP.as_bytes(), b"<script>alert(1)</script>"].concat(), "html は頭に CSP を足して書く");
        // 開けなかった時は保存した道を添えて言う
        let files = ObjFiles { open: Arc::new(|_| Err("既定のアプリが無い".to_owned())), ..files };
        let (t, ok) = files.run(m::ObjKind::Pdf, "x.pdf", b"%PDF", ObjAfter::Open);
        assert!(!ok && t.contains("既定のアプリが無い"), "{t}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn html_is_written_with_a_csp_meta_in_front_and_pdf_gets_the_web_mark() {
        let root = scratch("csp");
        let opened: Arc<Mutex<Vec<PathBuf>>> = Arc::new(Mutex::new(vec![]));
        let rec = opened.clone();
        let files = ObjFiles { temp: root.join("temp"), downloads: root.join("dl"), open: Arc::new(move |p| { rec.lock().unwrap().push(p.to_owned()); Ok(()) }) };
        let html = "<html><script>fetch('http://evil')</script><img src='http://x/y.png'></html>";
        let (t, ok) = files.run(m::ObjKind::Html, "r.html", html.as_bytes(), ObjAfter::Open);
        assert!(ok, "{t}");
        let saved = std::fs::read_to_string(&opened.lock().unwrap()[0]).unwrap();
        assert_eq!(saved, format!("{HTML_CSP}{html}"), "頭に CSP の meta を足して書く（中身はそのまま続く）");
        assert!(HTML_CSP.contains("default-src 'none'") && HTML_CSP.contains("img-src data:") && HTML_CSP.contains("style-src 'unsafe-inline'"));
        // pdf・html の保存した物に「インターネットから」の印（Windows の Zone.Identifier・保護ビュー）
        files.run(m::ObjKind::Pdf, "p.pdf", b"%PDF-1.7", ObjAfter::Open);
        let pdf = opened.lock().unwrap()[1].clone();
        assert_eq!(std::fs::read(&pdf).unwrap(), b"%PDF-1.7", "pdf の中身は変えない");
        #[cfg(windows)]
        {
            let mark = std::fs::read_to_string(format!("{}:Zone.Identifier", pdf.display())).expect("印が付いていない");
            assert!(mark.contains("[ZoneTransfer]") && mark.contains("ZoneId=3"), "{mark}");
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn explorer_and_downloads_come_from_the_system_not_the_path() {
        #[cfg(windows)]
        {
            let e = explorer_path();
            assert!(e.is_absolute() && e.file_name().is_some_and(|n| n == "explorer.exe") && e.is_file(), "{e:?}");
            let d = known_downloads().expect("ダウンロードの場所が取れない");
            assert!(d.is_absolute(), "{d:?}");
        }
    }

    #[test]
    fn an_oerr_for_a_vanished_conversation_still_frees_the_line_and_the_queue_goes_on() {
        let now = Instant::now();
        let mut pc = objs_ready(now);
        // 2 本目の会話
        msg(&mut pc, Msg::Sessions(vec![session(LID, "会話A", 5), session(LID2, "会話B", 4)]), now);
        msg(&mut pc, Msg::ConvStart { lid: LID2.into(), epoch: 2 }, now);
        msg(&mut pc, Msg::Block(blk(2, 1, PK::User, "B")), now);
        msg(&mut pc, co(1, 2, OID1, "i", 100, "a.png"), now);
        msg(&mut pc, co(1, 4, OID2, "i", 100, "b.png"), now);
        msg(&mut pc, co(2, 2, OID3, "i", 100, "c.png"), now);
        pc.act_obj(LID, OID1, None, now);
        pc.act_obj(LID, OID2, None, now);
        pc.act_obj(LID2, OID3, None, now);
        assert!(pc.obj_inflight.is_some() && pc.obj_queue.len() == 2);
        // 運んでいる最中に会話が控えから消える（LRU）→ oerr は Loading のカードが無くても運びを空にする・消えた会話の待ちは捨てる
        pc.convs.remove(LID);
        let fx = msg(&mut pc, proto::parse(&format!("oerr {LID} {OID1} gone")).unwrap(), now);
        assert!(pc.obj_inflight.as_ref().is_some_and(|x| x.lid == LID2 && x.oid == OID3), "次（残った会話）の運びに進む: {:?}", pc.obj_inflight);
        assert_eq!(sends(&fx), vec![format!("oget {LID2} {OID3}")], "消えた会話の待ちは頼まない");
        assert!(pc.obj_queue.is_empty());
    }

    #[test]
    fn the_memory_limit_also_holds_over_all_conversations() {
        let now = Instant::now();
        let mut pc = objs_ready(now);
        pc.obj_total_max = 10;
        msg(&mut pc, Msg::Sessions(vec![session(LID, "会話A", 5), session(LID2, "会話B", 4)]), now);
        msg(&mut pc, Msg::ConvStart { lid: LID2.into(), epoch: 2 }, now);
        msg(&mut pc, Msg::Block(blk(2, 1, PK::User, "B")), now);
        msg(&mut pc, co(1, 2, OID1, "i", 6, "a.png"), now);
        msg(&mut pc, co(2, 2, OID2, "i", 6, "b.png"), now);
        pc.act_obj(LID, OID1, None, now);
        deliver_to(&mut pc, LID, OID1, &pattern(6), now);
        pc.act_obj(LID2, OID2, None, now);
        deliver_to(&mut pc, LID2, OID2, &pattern(6), now);
        let st = |pc: &PcState, lid: &str, oid: &str| pc.convs[lid].obj_st.get(oid).map(|s| matches!(s.st, ObjSt::Ready(..)));
        assert_eq!(st(&pc, LID, OID1), None, "全体の上限（10 バイト）を越えたので、別の会話の古い方を捨てた");
        assert_eq!(st(&pc, LID2, OID2), Some(true));
    }

    #[test]
    fn a_save_or_open_request_lost_to_a_dropped_link_is_said_in_the_band() {
        let now = Instant::now();
        let mut pc = objs_ready(now);
        msg(&mut pc, co(1, 2, OID1, "h", 50, "r.html"), now);
        pc.act_obj(LID, OID1, Some(ObjAfter::Open), now);
        let fx = pc.on_event(Event::State(State::Down), now);
        let b = bands(&fx);
        assert!(b.iter().any(|(t, ok)| !ok && t.contains("取り消しました") && t.contains("もう一度")), "{fx:?}");
        // 頼みが無い切れでは何も言わない
        let mut quiet = objs_ready(now);
        let fx = quiet.on_event(Event::State(State::Down), now);
        assert!(bands(&fx).iter().all(|(t, _)| !t.contains("取り消しました")), "{fx:?}");
    }

    #[test]
    fn generic_file_kind_saves_with_allowlisted_ext_and_one_based_duplicate_suffix() {
        assert_eq!(file_name_for(m::ObjKind::File, "sample-1.0.17.apk", b"PK\x03\x04"), "sample-1.0.17.apk");
        assert_eq!(file_name_for(m::ObjKind::File, "ARCHIVE.ZIP", b"PK"), "ARCHIVE.zip");
        assert_eq!(file_name_for(m::ObjKind::File, "data.csv", b"a,b"), "data.csv");
        assert_eq!(file_name_for(m::ObjKind::File, "tool.exe", b"MZ"), "tool.bin", "許す表の外は bin");
        let root = scratch("objfile");
        let files = ObjFiles { temp: root.join("temp"), downloads: root.join("dl"), open: Arc::new(|_| Ok(())) };
        let (t1, ok1, p1) = files.run_with_path(m::ObjKind::File, "sample-1.0.17.apk", b"v1", ObjAfter::Save);
        let (t2, ok2, p2) = files.run_with_path(m::ObjKind::File, "sample-1.0.17.apk", b"v2", ObjAfter::Save);
        let (t3, ok3, p3) = files.run_with_path(m::ObjKind::File, "sample-1.0.17.apk", b"v3", ObjAfter::Save);
        assert!(ok1 && ok2 && ok3, "{t1} / {t2} / {t3}");
        assert_eq!(p1.as_ref().and_then(|p| p.file_name()).and_then(|n| n.to_str()), Some("sample-1.0.17.apk"));
        assert_eq!(p2.as_ref().and_then(|p| p.file_name()).and_then(|n| n.to_str()), Some("sample-1.0.17 (1).apk"));
        assert_eq!(p3.as_ref().and_then(|p| p.file_name()).and_then(|n| n.to_str()), Some("sample-1.0.17 (2).apk"));
        assert_eq!(std::fs::read(p1.unwrap()).unwrap(), b"v1");
        assert_eq!(std::fs::read(p2.unwrap()).unwrap(), b"v2");
        assert_eq!(std::fs::read(p3.unwrap()).unwrap(), b"v3");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn hello_declares_preview_only_when_server_advertises_preview_and_an_html_stays_as_before_without_it() {
        let now = Instant::now();
        let mut old_pc = PcState::new("pc1", "自宅", now);
        old_pc.on_event(Event::State(State::Up), now);
        let mut c = caps_objs();
        c.0.push("objfile".into());
        let fx_old = old_pc.on_event(Event::Msg(Msg::Caps(c.clone())), now);
        assert!(!sends(&fx_old).iter().any(|s| s.starts_with("preview")), "古い受け口へは言わない: {:?}", sends(&fx_old));

        let mut new_pc = PcState::new("pc1", "自宅", now);
        new_pc.on_event(Event::State(State::Up), now);
        c.0.push("preview".into());
        let fx_new = new_pc.on_event(Event::Msg(Msg::Caps(c)), now);
        assert_eq!(sends(&fx_new).iter().filter(|s| *s == proto::CMD_PREVIEW_ON).count(), 1);
        // 種類 `h`（古いサーバー）は今まで通り HTML のカード・保存して開くと CSP の meta を足して書く
        let mut pc = objs_ready(now);
        msg(&mut pc, co(1, 2, OID1, "h", 50, "report.html"), now);
        assert_eq!(objs_of(&pc)[0].kind, m::ObjKind::Html);
    }

    #[test]
    fn a_preview_bundle_is_fetched_with_oget_handed_to_the_bridge_and_never_written_to_disk() {
        use crate::preview::zip::make;
        let now = Instant::now();
        let mut pc = objs_ready(now);
        let meta = br#"{"v":1,"title":"t","entry":"index.html","url":"","ext":0,"kind":"artifact"}"#;
        let bundle = make::zip(&[make::file("_waai.json", meta), make::file("index.html", b"<p>x</p>")]);
        msg(&mut pc, co(1, 2, OID1, "w", bundle.len() as u64, "mock"), now);
        assert!(!objs_of(&pc)[0].artifact, "欄 `a` が無ければ HTML");
        msg(&mut pc, proto::parse(&format!("co 1 2 2000 {OID1} w {} {} a", bundle.len(), b64("mock"))).expect("co の行"), now);
        let card = objs_of(&pc).remove(0);
        assert_eq!((card.kind, card.artifact, card.kind.auto_fetch()), (m::ObjKind::Preview, true, false), "取る前からアーティファクトと分かる・押すまで取らない");
        let fx = pc.act_obj(LID, OID1, Some(ObjAfter::Open), now);
        assert_eq!(sends(&fx), vec![format!("oget {LID} {OID1}")]);
        let fx = deliver(&mut pc, OID1, &bundle, None, now);
        assert_eq!(files(&fx), vec![(m::ObjKind::Preview, "mock".to_owned(), bundle.clone(), ObjAfter::Open)]);
        // 取れている束はもう頼まず、押すたびに開く
        let fx = pc.act_obj(LID, OID1, Some(ObjAfter::Open), now);
        assert!(sends(&fx).is_empty() && files(&fx).len() == 1);
        // 同じ `co` がもう一度来ても控えは残る・書き直し（同じ大きさ・違う時刻）は取り直す
        msg(&mut pc, co(1, 2, OID1, "w", bundle.len() as u64, "mock"), now);
        assert!(matches!(state_of(&pc, OID1), m::ObjState::Ready(_)));
        msg(&mut pc, co(1, 6, OID1, "w", bundle.len() as u64, "mock"), now);
        assert_eq!(state_of(&pc, OID1), m::ObjState::Idle);
        // 大きさも時刻も同じで、中身の印だけ違う（隣の css だけ直した）＝取り直す
        let marked = |seq: u64, mark: &str| proto::parse(&format!("co 1 {seq} 6000 {OID1} w {} {} {mark}", bundle.len(), b64("mock"))).expect("co の行");
        let real = proto::sha256_hex(&bundle)[..16].to_owned();
        msg(&mut pc, marked(7, &real), now);
        pc.act_obj(LID, OID1, Some(ObjAfter::Open), now);
        deliver(&mut pc, OID1, &bundle, None, now);
        assert!(matches!(state_of(&pc, OID1), m::ObjState::Ready(_)));
        msg(&mut pc, marked(8, &real), now);
        assert!(matches!(state_of(&pc, OID1), m::ObjState::Ready(_)), "同じ印なら控えを使う");
        msg(&mut pc, marked(9, "f123456789abcdef"), now);
        assert_eq!(state_of(&pc, OID1), m::ObjState::Idle);
        // 運んでいる間に書き直された＝届いた物は古い（次に押した時に取り直す）
        msg(&mut pc, marked(10, &real), now);
        pc.act_obj(LID, OID1, Some(ObjAfter::Open), now);
        msg(&mut pc, marked(11, "0123456789abcde0"), now);
        pc.act_obj(LID, OID1, Some(ObjAfter::Open), now);
        let fx = deliver(&mut pc, OID1, &bundle, None, now);
        assert_eq!(files(&fx).len(), 1, "届いた物は開く");
        assert_eq!(state_of(&pc, OID1), m::ObjState::Idle, "今の物としては控えない");
        // 保存の道へ来ても、ディスクへは書かない
        let root = scratch("preview");
        let opened = Arc::new(Mutex::new(0));
        let rec = opened.clone();
        let files = ObjFiles { temp: root.join("temp"), downloads: root.join("dl"), open: Arc::new(move |_| { *rec.lock().unwrap() += 1; Ok(()) }) };
        for after in [ObjAfter::Open, ObjAfter::Save] {
            let (_, ok, path) = files.run_with_path(m::ObjKind::Preview, "mock", &bundle, after);
            assert!(!ok && path.is_none());
        }
        assert!(!root.exists() && *opened.lock().unwrap() == 0);
    }

    #[test]
    fn hello_declares_objfile_only_when_server_advertises_objfile() {
        let now = Instant::now();
        let mut old_pc = PcState::new("pc1", "自宅", now);
        old_pc.on_event(Event::State(State::Up), now);
        let fx_old = old_pc.on_event(Event::Msg(Msg::Caps(caps_objs())), now);
        assert!(!sends(&fx_old).iter().any(|s| s == proto::CMD_OBJFILE_ON));

        let mut new_pc = PcState::new("pc1", "自宅", now);
        new_pc.on_event(Event::State(State::Up), now);
        let mut c = caps_objs();
        c.0.push("objfile".into());
        let fx_new = new_pc.on_event(Event::Msg(Msg::Caps(c)), now);
        assert!(sends(&fx_new).iter().any(|s| s == proto::CMD_OBJFILE_ON));
    }
}
