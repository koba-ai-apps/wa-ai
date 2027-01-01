//! 手で分けるプロジェクト（サーバー・caps `proj`）の受け取りと頼み（PC 1 台ぶん・入出力なし）。
//!
//! 取り決め（サーバーの README「手で分けるプロジェクト」）:
//! - つないだ時に `proj 1`（`sessions` の後・接続ごとに 1 回）。サーバーは `projs begin <版>`・`pj`・`pa`・`projs end <版>` で全部を送る。
//! - 変わった時は版を 1 つ上げ、差の行（`pj … <版>`・`pjx <id> <版>`・`pa … <版>`）を送る。**持っている版 +1 か同じ版なら当てはめ、先に飛んだら `projs get`（全部を取り直す）・古ければ捨てる**。
//! - 版のない `pa` は「一覧に新しく出た会話・割り当てが外れた会話の今の値」＝状態をそのまま当てはめる（版は進めない）。
//! - 命令は `proj <n> new|ren|up|down|del|move|moveto …`・訳は `projd <n> <語> [<id>]`（差の行を先に送り、その後に訳）。
//!
//! 画面へは `Model::projects`（`PcState::proj_view`）で渡す。PC が落ちている間も、最後に受けた物を残す（群が消えない）。

use super::pc::{Conn, Effect, PcState, band};
use crate::model as m;
use pc_core::proto::{self, Msg, ProjWord};
use std::collections::{HashMap, HashSet};
use pc_core::i18n::{t, tf};

fn not_sent() -> &'static str {
    pc_core::i18n::t("act.not_sent")
}
fn not_ready() -> &'static str {
    t("ap.proj_not_ready")
}
/// 訳を待つ命令の数の上限（訳が来なかった物が溜まり続けない）。
const ASKS_MAX: usize = 64;

/// 訳（`projd`）を待っている命令。
#[derive(Debug, Clone, PartialEq)]
pub enum Ask {
    /// 新しいプロジェクト（`lid` があれば作ってそのまま入れる）。`same` が返ったら、その id へ `move` を送り直す。
    New { name: String, lid: Option<String> },
    Rename,
    Shift,
    /// 手で並べ替え（`proj <n> order <版> <id,…>`）。訳が `stale`・`bad` なら読み直して元の並びに戻し、帯で知らせる。
    Order,
    Delete,
    Move,
    MoveTo,
    /// 会話のアーカイブ（`bridge/arch.rs`・訳は同じ `projd`＝番号の置き場を分けない）: アーカイブする・戻す・元のプロジェクト名でまとめて戻す。
    Arch,
    Unarch,
    UnarchP,
    /// プロジェクト（その PC の番号）を消して中の会話をアーカイブする。訳が `stale` なら、画面が件数を出し直して聞き直す。
    DelAll { id: String },
}

/// プロジェクト 1 つ（サーバーの番号・並び順・名前）。
#[derive(Debug, Clone, PartialEq)]
struct Pj {
    id: String,
    order: u32,
    name: String,
}

/// `projs begin`…`projs end` の間に溜める全部。
#[derive(Debug, Default)]
struct Build {
    ver: u64,
    list: Vec<Pj>,
    assign: HashMap<String, String>,
}

/// 差の行を当てはめてよいか。
#[derive(Debug, PartialEq)]
enum Gate {
    Apply,
    Skip,
    /// 版が飛んだ（全部を取り直す）。
    Get,
}

/// その PC のプロジェクトの控え。
#[derive(Debug, Default)]
pub struct ProjSt {
    /// この接続で `proj 1` を言えた（つなぎ直すたびに言い直す）。
    pub asked: bool,
    /// 全部（`projs end`）を 1 度受けた（古いサーバーへつなぎ直したら捨てる）。
    pub known: bool,
    /// 持っている版（None＝全部をまだ受けていない・取り直している）。
    pub ver: Option<u64>,
    list: Vec<Pj>,
    assign: HashMap<String, String>,
    build: Option<Build>,
    /// 全部を取り直している間（`projs begin` が来るまで差の行は捨てる・`projs get` は 1 度だけ）。
    getting: bool,
    next_n: u32,
    /// 訳（`projd`）を待つ命令。アーカイブの命令も同じ置き場（訳の `projd <n>` の番号が 1 つの列＝`bridge/arch.rs` も使う）。
    pub(super) asks: HashMap<u32, Ask>,
}

impl ProjSt {
    /// つながりが切れた・つなぎ直した（控えは残す＝落ちている間も群が消えない・新しい `projs begin` が全部を置き換える）。
    pub fn on_down(&mut self) {
        self.asked = false;
        self.ver = None;
        self.build = None;
        self.getting = false;
        self.asks.clear();
    }

    /// 古いサーバー（proj を言わない）へつながった: 全部捨てる（その PC の会話は未分類に出す）。
    pub fn clear_all(&mut self) {
        *self = ProjSt::default();
    }

    fn sort(&mut self) {
        self.list.sort_by(|a, b| a.order.cmp(&b.order).then_with(|| a.id.cmp(&b.id)));
    }

    /// 版つきの差の行を当てはめてよいか。持っている版（`ver`）が None（全部をまだ受けていない・取り直しを頼んだ後）の間は、版つきの行は全部 Skip。
    /// 版が飛んだ時は `ver` を None にして Get（取り直し）を返す＝取り直しの答え（`projs begin`〜`end`）か、つなぎ直しで `ver` が戻るまで次の差の行は読み飛ばす。
    fn gate(&mut self, ver: Option<u64>) -> Gate {
        let (Some(v), Some(cur)) = (ver, self.ver) else { return Gate::Skip };
        if self.build.is_some() || self.getting {
            return Gate::Skip;
        }
        if v == cur {
            Gate::Apply
        } else if v == cur + 1 {
            self.ver = Some(v);
            Gate::Apply
        } else if v > cur + 1 {
            self.getting = true;
            self.ver = None;
            Gate::Get
        } else {
            Gate::Skip
        }
    }

    fn upsert(list: &mut Vec<Pj>, id: &str, order: u32, name: &str) {
        match list.iter_mut().find(|p| p.id == id) {
            Some(p) => {
                p.order = order;
                p.name = name.to_owned();
            }
            None => list.push(Pj { id: id.to_owned(), order, name: name.to_owned() }),
        }
    }

    /// 次の命令の番号（1〜999999999・回る）。
    pub(super) fn next_n(&mut self) -> u32 {
        self.next_n = if self.next_n >= 999_999_999 { 1 } else { self.next_n + 1 };
        self.next_n
    }

    /// 一覧に無い会話の割り当てを捨てる（サーバーは一覧に出した会話の分だけを送り、一覧に戻ってきた会話の分はまた送る）。
    pub fn prune(&mut self, known: &HashSet<&str>) {
        self.assign.retain(|l, _| known.contains(l.as_str()));
        if let Some(b) = &mut self.build {
            b.assign.retain(|l, _| known.contains(l.as_str()));
        }
    }

    /// 持っているプロジェクトの名前（`id` から）。
    #[cfg(test)]
    fn name_of(&self, id: &str) -> Option<&str> {
        self.list.iter().find(|p| p.id == id).map(|p| p.name.as_str())
    }
}

impl PcState {
    /// いま、プロジェクトの命令を送れるか（つながっていて、サーバーが proj を言い、この接続で `proj 1` を言えた）。
    pub fn proj_ready(&self) -> bool {
        self.conn == Conn::Up && self.caps.as_ref().is_some_and(|c| c.can_proj()) && self.proj.asked
    }

    /// 画面へ渡すこの PC のプロジェクト（全部を 1 度も受けていない・古いサーバーは None）。
    pub fn proj_view(&self) -> Option<m::PcProjects> {
        if !self.proj.known {
            return None;
        }
        let list = self.proj.list.iter().map(|p| m::ProjectItem { id: p.id.clone(), name: p.name.clone() }).collect();
        // サーバーの `can` に proj が無いカード（古い・来ているカードだけ）と、始めている途中の仮の行は、プロジェクトへ入れられない
        let mut blocked: HashSet<String> = self.sessions.iter().filter(|s| self.can.get(&s.lid).is_some_and(|c| !c.proj)).map(|s| s.lid.clone()).collect();
        blocked.extend(self.prov.iter().map(|p| p.lid.clone()));
        Some(m::PcProjects { list, assign: self.proj.assign.clone(), live: self.proj_ready(), blocked, ver: self.proj.ver, can_order: self.caps.as_ref().is_some_and(|c| c.can_proj_order()) && self.proj_ready() && self.proj.ver.is_some(), can_pin: self.caps.as_ref().is_some_and(|c| c.can_proj_pin()) })
    }

    /// サーバーの行（`projs`・`pj`・`pjx`・`pa`・`projd`）を受ける。
    pub(super) fn on_proj(&mut self, msg: Msg, out: &mut Vec<Effect>) {
        // 言っていない接続の行は受けない（ただし訳 `projd` は、アーカイブの命令の訳も運ぶ＝`arch 1` を言った接続なら受ける）
        if !self.proj.asked && !(matches!(msg, Msg::ProjDone { .. }) && self.arch.asked) {
            return;
        }
        match msg {
            Msg::ProjBegin(ver) => {
                self.proj.build = Some(Build { ver, ..Build::default() });
            }
            Msg::ProjEnd(ver) => {
                let Some(b) = self.proj.build.take() else { return };
                if b.ver != ver {
                    return; // 始めと終わりの版が違う＝壊れた塊は捨てる
                }
                self.proj.list = b.list;
                self.proj.assign = b.assign;
                self.proj.sort();
                self.proj.ver = Some(ver);
                self.proj.known = true;
                self.proj.getting = false;
                self.dirty = true;
            }
            Msg::ProjPj { id, order, name, ver } => match ver {
                None => {
                    if let Some(b) = &mut self.proj.build {
                        ProjSt::upsert(&mut b.list, &id, order, &name);
                    }
                }
                Some(_) => match self.proj.gate(ver) {
                    Gate::Apply => {
                        ProjSt::upsert(&mut self.proj.list, &id, order, &name);
                        self.proj.sort();
                        self.dirty = true;
                    }
                    Gate::Get => self.proj_get(out),
                    Gate::Skip => {}
                },
            },
            Msg::ProjPjx { id, ver } => match ver {
                None => {
                    if let Some(b) = &mut self.proj.build {
                        b.list.retain(|p| p.id != id);
                    }
                }
                Some(_) => match self.proj.gate(ver) {
                    Gate::Apply => {
                        self.proj.list.retain(|p| p.id != id);
                        self.proj.assign.retain(|_, p| *p != id);
                        self.dirty = true;
                    }
                    Gate::Get => self.proj_get(out),
                    Gate::Skip => {}
                },
            },
            Msg::ProjPa { lid, pid, ver } => match ver {
                // 版なし: 全部の途中なら全部の中身・そうでなければ「今の値」をそのまま当てはめる（版は進めない）
                None => {
                    let map = match &mut self.proj.build {
                        Some(b) => &mut b.assign,
                        None => &mut self.proj.assign,
                    };
                    let changed = match &pid {
                        Some(p) => map.insert(lid, p.clone()).as_ref() != Some(p),
                        None => map.remove(&lid).is_some(),
                    };
                    if changed && self.proj.build.is_none() {
                        self.dirty = true;
                    }
                }
                Some(_) => match self.proj.gate(ver) {
                    Gate::Apply => {
                        match pid {
                            Some(p) => self.proj.assign.insert(lid, p),
                            None => self.proj.assign.remove(&lid),
                        };
                        self.dirty = true;
                    }
                    Gate::Get => self.proj_get(out),
                    Gate::Skip => {}
                },
            },
            Msg::ProjDone { n, word, id } => self.on_projd(n, word, id, out),
            _ => {}
        }
    }

    /// 版を捨てて全部を取り直す（並べ替えが断られた後）。もう取り直している間は何もしない。
    fn proj_reread(&mut self, out: &mut Vec<Effect>) {
        if self.proj.getting {
            return;
        }
        self.proj.getting = true;
        self.proj.ver = None;
        self.proj_get(out);
    }

    /// 全部を取り直す（`projs get`）。取り直している間の差の行は捨てる。
    fn proj_get(&mut self, out: &mut Vec<Effect>) {
        if !self.send(proto::CMD_PROJS_GET, out) {
            // 送れなかった＝つながりが切れている。`gate` は版を None にしてあるので次の差の行も読み飛ばす（もう一度は頼まない）。
            // つなぎ直せば `on_down` で控えを戻し、新しい `projs begin`〜`end` が全部を置き換える。
            self.proj.getting = false;
        }
    }

    /// 命令の訳。差の行は先に来ている（サーバーは差の行を先に送り、その後に訳を送る）。
    fn on_projd(&mut self, n: u32, word: ProjWord, id: Option<String>, out: &mut Vec<Effect>) {
        let Some(ask) = self.proj.asks.remove(&n) else { return };
        if matches!(ask, Ask::Arch | Ask::Unarch | Ask::UnarchP | Ask::DelAll { .. }) {
            self.on_arch_done(ask, word, out);
            return;
        }
        match (&ask, word) {
            (_, ProjWord::Ok) => {}
            // 並べ替え: 端末の見ていた並びが古かった（stale）・集まりが合わなかった（bad）＝サーバーは何も変えていない。全部を読み直して、元の並びのまま見せ直す
            (Ask::Order, ProjWord::Stale) => {
                self.proj_reread(out);
                out.push(band(t("ap.order_stale"), false));
            }
            (Ask::Order, ProjWord::Bad) => {
                self.proj_reread(out);
                out.push(band(t("ap.order_bad"), false));
            }
            // `stale` は `delall` と並べ替えだけ（アーカイブの訳＝上で渡した）
            (_, ProjWord::Stale) => {}
            // 作って入れるつもりが、同じ名前のプロジェクトがもうあった＝その番号へ移し直す
            (Ask::New { lid: Some(l), .. }, ProjWord::Same) if id.is_some() => {
                let to = id.expect("上で確かめた");
                out.extend(self.act_proj_move(l, Some(&to)));
            }
            (Ask::New { .. } | Ask::Rename | Ask::MoveTo, ProjWord::Same) => out.push(band(t("ap.same_name"), false)),
            (_, ProjWord::Same) => {}
            (_, ProjWord::Limit) => out.push(band(t("ap.proj_limit"), false)),
            (_, ProjWord::Gone) => out.push(band(t("ap.gone"), false)),
            (Ask::New { .. } | Ask::Rename | Ask::MoveTo, ProjWord::Bad) => out.push(band(t("ap.bad_name"), false)),
            (_, ProjWord::Bad) => out.push(band(t("ap.proj_bad"), false)),
        }
    }

    // ------------------------------------------------------------ 画面の頼み

    /// 命令を作って送り、訳を待つ控えに入れる。
    fn proj_cmd(&mut self, ask: Ask, build: impl FnOnce(u32) -> Result<String, proto::CmdError>) -> Vec<Effect> {
        if !self.proj_ready() {
            return vec![band(not_ready(), false)];
        }
        if self.proj.asks.len() >= ASKS_MAX {
            self.proj.asks.clear();
        }
        let n = self.proj.next_n();
        let cmd = match build(n) {
            Ok(c) => c,
            Err(proto::CmdError::BadName) => return vec![band(t("ap.bad_name"), false)],
            Err(e) => return vec![band(tf("ap.proj_cmd_fail", &[("e", &(e).to_string())]), false)],
        };
        let mut out = Vec::new();
        if !self.send(&cmd, &mut out) {
            return vec![band(not_sent(), false)];
        }
        self.proj.asks.insert(n, ask);
        out
    }

    /// 新しいプロジェクト（`lid` があれば作ってそのまま入れる）。同じ名前が同じ PC にあれば、サーバーが `same` で返す（`lid` があればその番号へ移し直す）。
    pub fn act_proj_new(&mut self, name: &str, lid: Option<&str>) -> Vec<Effect> {
        let ask = Ask::New { name: name.to_owned(), lid: lid.map(str::to_owned) };
        self.proj_cmd(ask, |n| proto::cmd_proj_new(n, name, lid))
    }

    pub fn act_proj_rename(&mut self, id: &str, name: &str) -> Vec<Effect> {
        self.proj_cmd(Ask::Rename, |n| proto::cmd_proj_ren(n, id, name))
    }

    pub fn act_proj_shift(&mut self, id: &str, up: bool) -> Vec<Effect> {
        self.proj_cmd(Ask::Shift, |n| proto::cmd_proj_shift(n, id, up))
    }

    /// プロジェクトを手で並べ替える。`ver`＝画面が並びを見た時の版・`ids`＝この PC のプロジェクトの全部の新しい並び。
    pub fn act_proj_order(&mut self, ver: u64, ids: &[String]) -> Vec<Effect> {
        if !self.caps.as_ref().is_some_and(|c| c.can_proj_order()) {
            return vec![band(not_ready(), false)];
        }
        self.proj_cmd(Ask::Order, |n| proto::cmd_proj_order(n, ver, ids))
    }

    pub fn act_proj_delete(&mut self, id: &str) -> Vec<Effect> {
        self.proj_cmd(Ask::Delete, |n| proto::cmd_proj_del(n, id))
    }

    /// 会話を移す（`to`＝この PC のプロジェクトの番号・None＝未分類へ戻す）。
    pub fn act_proj_move(&mut self, lid: &str, to: Option<&str>) -> Vec<Effect> {
        self.proj_cmd(Ask::Move, |n| proto::cmd_proj_move(n, lid, to))
    }

    /// 会話をピン留めする・外す（caps `projpin` を言うサーバーにだけ送る＝知らない命令で接続ごと切られるため）。
    pub fn act_proj_pin(&mut self, lid: &str, on: bool) -> Vec<Effect> {
        if !self.caps.as_ref().is_some_and(|c| c.can_proj_pin()) {
            return vec![];
        }
        self.proj_cmd(Ask::Move, |n| proto::cmd_proj_pin(n, lid, on))
    }

    /// 会話を名前で選んだプロジェクトへ移す（この PC に無ければサーバーが作って入れる）。
    pub fn act_proj_moveto(&mut self, lid: &str, name: &str) -> Vec<Effect> {
        self.proj_cmd(Ask::MoveTo, |n| proto::cmd_proj_moveto(n, lid, name))
    }
}

#[cfg(test)]
mod tests {
    use super::super::pc::tests::{LID, LID2, caps_all, msg, session};
    use super::*;
    use pc_core::link::State;
    use std::time::Instant;

    fn with_proj() -> PcState {
        let mut c = caps_all();
        c.0.push("proj".into());
        c.0.push("clicap".into());
        let mut pc = PcState::new("a", "PC a", Instant::now());
        let now = Instant::now();
        pc.on_event(pc_core::link::Event::State(State::Up), now);
        pc.on_event(pc_core::link::Event::Msg(Msg::Caps(c)), now);
        pc
    }

    fn sent(fx: &[Effect]) -> Vec<String> {
        fx.iter().filter_map(|e| if let Effect::Send(s) = e { Some(s.clone()) } else { None }).collect()
    }

    fn bands(fx: &[Effect]) -> Vec<String> {
        fx.iter().filter_map(|e| if let Effect::Band(b) = e { Some(b.text.clone()) } else { None }).collect()
    }

    fn feed(pc: &mut PcState, line: &str) -> Vec<Effect> {
        let m = proto::parse(line).unwrap_or_else(|| panic!("読めない行: {line}"));
        msg(pc, m, Instant::now())
    }

    /// 名前の base64url（core の命令の作りから取る＝app には base64 の依存が無い）。
    fn b64(s: &str) -> String {
        proto::cmd_proj_new(1, s, None).expect("使える名前").split(' ').nth(3).expect("名前の欄").to_owned()
    }

    /// 全部（版 3・プロジェクト 2 つ・LID を P1 に割り当て）を受けた PC。
    fn synced() -> PcState {
        let mut pc = with_proj();
        let now = Instant::now();
        msg(&mut pc, Msg::Sessions(vec![session(LID, "会話A", 5), session(LID2, "会話B", 4)]), now);
        for l in [
            "projs begin 3".to_owned(),
            format!("pj p0000001 0 {}", b64("Koto")),
            format!("pj p0000002 1 {}", b64("むす日")),
            format!("pa {LID} p0000001"),
            "projs end 3".to_owned(),
        ] {
            feed(&mut pc, &l);
        }
        pc
    }

    /// ピン留め（caps `projpin`）: 言うサーバーにだけ送る・割り当てが `pin` の会話がピン留め。
    #[test]
    fn a_pin_is_sent_only_to_a_receiver_that_says_projpin_and_the_assignment_says_what_is_pinned() {
        let mut old = synced();
        assert!(sent(&old.act_proj_pin(LID, true)).is_empty());
        assert!(!old.proj_view().unwrap().can_pin);
        let mut pc = synced();
        if let Some(c) = pc.caps.as_mut() {
            c.0.push("projpin".into());
        }
        assert!(pc.proj_view().unwrap().can_pin && !pc.proj_view().unwrap().pinned(LID));
        assert!(sent(&pc.act_proj_pin(LID, true))[0].ends_with(&format!(" pin {LID}")));
        assert!(sent(&pc.act_proj_pin(LID, false))[0].ends_with(&format!(" unpin {LID}")));
        feed(&mut pc, &format!("pj pin 0 {} 4", b64("ピン留め")));
        feed(&mut pc, &format!("pa {LID} pin 4"));
        assert!(pc.proj_view().unwrap().pinned(LID));
    }

    /// 並べ替え（caps `projo`）: 全部を受けた PC に `proj <n> order <版> <id,…>` を送る。言わないサーバーへは送らず訳を出す。
    /// 訳が `stale`・`bad` なら何も変えず、全部を読み直す（`projs get`）・帯で知らせる。`ok` なら差の行が来て並びが変わる。
    #[test]
    fn a_manual_order_is_sent_only_to_a_receiver_that_says_projo_and_a_refused_order_rereads_everything() {
        // 言わないサーバー: 送らない・訳を出す
        let mut old = synced();
        let fx = old.act_proj_order(3, &["p0000002".to_owned(), "p0000001".to_owned()]);
        assert!(sent(&fx).is_empty() && !bands(&fx).is_empty(), "{fx:?}");
        assert!(!old.proj_view().unwrap().can_order);
        // 言うサーバー
        let mut pc = synced();
        if let Some(c) = pc.caps.as_mut() {
            c.0.push("projo".into());
        }
        assert!(pc.proj_view().unwrap().can_order, "全部を受けていて projo を言う");
        let ids = vec!["p0000002".to_owned(), "p0000001".to_owned()];
        let fx = pc.act_proj_order(3, &ids);
        let s = sent(&fx);
        assert_eq!(s.len(), 1);
        assert!(s[0].ends_with(" order 3 p0000002,p0000001"), "{s:?}");
        // ok: 差の行（版 4・順を入れ替えた 2 つ）で並びが変わる
        let n: u32 = s[0].split(' ').nth(1).unwrap().parse().unwrap();
        feed(&mut pc, &format!("pj p0000002 0 {} 4", b64("むす日")));
        feed(&mut pc, &format!("pj p0000001 1 {} 4", b64("Koto")));
        let fx = feed(&mut pc, &format!("projd {n} ok"));
        assert!(bands(&fx).is_empty());
        assert_eq!(pc.proj_view().unwrap().list.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["むす日", "Koto"]);
        // stale: 何も変えていない・全部を読み直す・知らせる
        let fx = pc.act_proj_order(4, &["p0000001".to_owned(), "p0000002".to_owned()]);
        let n2: u32 = sent(&fx)[0].split(' ').nth(1).unwrap().parse().unwrap();
        let fx = feed(&mut pc, &format!("projd {n2} stale 9"));
        assert_eq!(sent(&fx), vec!["projs get".to_owned()]);
        assert!(bands(&fx).iter().any(|b| b.contains("読み直し")), "{:?}", bands(&fx));
        assert!(pc.proj_view().unwrap().ver.is_none(), "取り直している間は版が無い（並べ替えを送れない）");
        // 取り直しの答えで見せ直す（元の並びのまま）
        for l in ["projs begin 9".to_owned(), format!("pj p0000002 0 {}", b64("むす日")), format!("pj p0000001 1 {}", b64("Koto")), "projs end 9".to_owned()] {
            feed(&mut pc, &l);
        }
        assert_eq!(pc.proj_view().unwrap().ver, Some(9));
        // bad（集まりが合わない）も同じ
        let fx = pc.act_proj_order(9, &["p0000001".to_owned(), "p0000002".to_owned()]);
        let n3: u32 = sent(&fx)[0].split(' ').nth(1).unwrap().parse().unwrap();
        let fx = feed(&mut pc, &format!("projd {n3} bad set"));
        assert_eq!(sent(&fx), vec!["projs get".to_owned()]);
        assert!(!bands(&fx).is_empty());
    }

    #[test]
    fn proj_1_is_said_once_after_sessions_only_to_a_receiver_that_says_proj() {
        let mut c = caps_all();
        c.0.push("proj".into());
        let mut pc = PcState::new("a", "a", Instant::now());
        let now = Instant::now();
        pc.on_event(pc_core::link::Event::State(State::Up), now);
        let fx = pc.on_event(pc_core::link::Event::Msg(Msg::Caps(c)), now);
        let s = sent(&fx);
        let sess = s.iter().position(|x| x.starts_with("sessions ")).expect("sessions");
        let pj = s.iter().position(|x| x == "proj 1").expect("proj 1");
        assert!(pj > sess, "sessions の後: {s:?}");
        assert_eq!(s.iter().filter(|x| *x == "proj 1").count(), 1);
        assert!(pc.proj.asked && pc.proj_ready());
        // 言わないサーバーへは送らない（送ると接続ごと切られる）
        let mut old = PcState::new("b", "b", Instant::now());
        old.on_event(pc_core::link::Event::State(State::Up), now);
        let fx = old.on_event(pc_core::link::Event::Msg(Msg::Caps(caps_all())), now);
        assert!(!sent(&fx).iter().any(|x| x.starts_with("proj")), "{:?}", sent(&fx));
        assert!(!old.proj.asked && old.proj_view().is_none());
    }

    #[test]
    fn a_whole_snapshot_replaces_what_we_have_and_ignores_rows_before_it() {
        let mut pc = with_proj();
        let now = Instant::now();
        msg(&mut pc, Msg::Sessions(vec![session(LID, "A", 5)]), now);
        // 全部を受ける前の差の行は、版を知らないので使わない
        feed(&mut pc, &format!("pj p0000009 0 {} 9", b64("早すぎ")));
        assert!(pc.proj_view().is_none());
        for l in ["projs begin 3".to_owned(), format!("pj p0000001 1 {}", b64("B")), format!("pj p0000002 0 {}", b64("A")), format!("pa {LID} p0000001"), "projs end 3".to_owned()] {
            feed(&mut pc, &l);
        }
        let v = pc.proj_view().expect("全部を受けた");
        assert_eq!(v.list.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["A", "B"], "順の小さい方が先");
        assert_eq!(v.assign.get(LID).map(String::as_str), Some("p0000001"));
        assert!(v.live);
        // 終わりが来る前の途中の物は見せない（begin の後・end の前）
        feed(&mut pc, "projs begin 4");
        feed(&mut pc, &format!("pj p0000003 0 {}", b64("途中")));
        assert_eq!(pc.proj_view().unwrap().list.len(), 2, "end まで置き換えない");
        feed(&mut pc, "projs end 5"); // 版が合わない塊は捨てる
        assert_eq!(pc.proj_view().unwrap().list.len(), 2);
        assert_eq!(pc.proj.ver, Some(3));
    }

    #[test]
    fn versioned_rows_apply_when_the_version_is_the_next_or_the_same_and_a_jump_asks_for_everything() {
        let mut pc = synced();
        // 版 4（持っている 3 の次）: 名前の変更と割り当ての追加（同じ命令の行は同じ版）
        feed(&mut pc, &format!("pj p0000002 1 {} 4", b64("むす日2")));
        feed(&mut pc, &format!("pa {LID2} p0000002 4"));
        assert_eq!(pc.proj.ver, Some(4));
        assert_eq!(pc.proj.name_of("p0000002"), Some("むす日2"));
        assert_eq!(pc.proj_view().unwrap().assign.get(LID2).map(String::as_str), Some("p0000002"));
        // 古い版（3）は捨てる
        let fx = feed(&mut pc, &format!("pj p0000002 1 {} 3", b64("古い")));
        assert!(sent(&fx).is_empty());
        assert_eq!(pc.proj.name_of("p0000002"), Some("むす日2"));
        // 版が飛んだ（4 の次が 6）→ projs get を 1 度だけ言い、取り直す間の差の行は捨てる
        let fx = feed(&mut pc, &format!("pj p0000009 5 {} 6", b64("飛んだ")));
        assert_eq!(sent(&fx), ["projs get"]);
        assert!(pc.proj.name_of("p0000009").is_none() && pc.proj.ver.is_none());
        let fx = feed(&mut pc, &format!("pj p0000009 5 {} 7", b64("さらに")));
        assert!(sent(&fx).is_empty(), "取り直している間は重ねて頼まない");
        // 全部が来たら置き換えて版を持つ
        for l in ["projs begin 7".to_owned(), format!("pj p0000009 0 {}", b64("新しい全部")), "projs end 7".to_owned()] {
            feed(&mut pc, &l);
        }
        assert_eq!(pc.proj_view().unwrap().list.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["新しい全部"]);
        assert_eq!(pc.proj.ver, Some(7));
        assert!(pc.proj_view().unwrap().assign.is_empty(), "全部の中の pa だけが割り当て");
    }

    #[test]
    fn a_pjx_removes_the_project_and_its_assignments_and_a_dash_pa_returns_a_conversation_to_unclassified() {
        let mut pc = synced();
        feed(&mut pc, "pjx p0000001 4");
        feed(&mut pc, &format!("pa {LID} - 4"));
        let v = pc.proj_view().unwrap();
        assert_eq!(v.list.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["p0000002"]);
        assert!(v.assign.is_empty());
        // 割り当てだけ外す
        feed(&mut pc, &format!("pa {LID2} p0000002 5"));
        feed(&mut pc, &format!("pa {LID2} - 6"));
        assert!(pc.proj_view().unwrap().assign.is_empty());
    }

    #[test]
    fn an_unversioned_pa_is_the_value_as_it_is_and_does_not_move_the_version() {
        let mut pc = synced();
        feed(&mut pc, &format!("pa {LID2} p0000002"));
        assert_eq!(pc.proj_view().unwrap().assign.get(LID2).map(String::as_str), Some("p0000002"));
        assert_eq!(pc.proj.ver, Some(3), "版は進めない");
        feed(&mut pc, &format!("pa {LID2} -"));
        assert!(!pc.proj_view().unwrap().assign.contains_key(LID2));
        // 一覧から消えた会話の割り当ては捨てる（また出ればサーバーが版なしの pa を送り直す）
        let now = Instant::now();
        msg(&mut pc, Msg::Sessions(vec![session(LID2, "B", 4)]), now);
        assert!(!pc.proj_view().unwrap().assign.contains_key(LID), "一覧に無い会話の分は捨てる");
    }

    #[test]
    fn reconnecting_keeps_the_last_projects_but_not_the_version_and_an_old_receiver_clears_them() {
        let mut pc = synced();
        pc.on_event(pc_core::link::Event::State(State::Down), Instant::now());
        let v = pc.proj_view().expect("落ちている間も群は残す");
        assert!(!v.live, "落ちている間は命令を送れない");
        assert_eq!(v.list.len(), 2);
        assert!(pc.proj.ver.is_none() && !pc.proj.asked);
        // 落ちている間に来た行は受けない
        feed(&mut pc, &format!("pj p0000003 2 {} 4", b64("無視")));
        assert_eq!(pc.proj_view().unwrap().list.len(), 2);
        // 古いサーバーへつなぎ直したら捨てる
        let now = Instant::now();
        pc.on_event(pc_core::link::Event::State(State::Up), now);
        pc.on_event(pc_core::link::Event::Msg(Msg::Caps(caps_all())), now);
        assert!(pc.proj_view().is_none());
    }

    #[test]
    fn commands_carry_a_number_and_the_answers_say_what_to_do() {
        let mut pc = synced();
        let ask = |_pc: &mut PcState, fx: Vec<Effect>| -> u32 {
            let s = sent(&fx);
            assert_eq!(s.len(), 1, "{s:?}");
            s[0].split(' ').nth(1).unwrap().parse().unwrap()
        };
        // new（lid つき）が same を返したら、その番号へ move を送り直す
        let fx = pc.act_proj_new("Koto", Some(LID2));
        assert_eq!(sent(&fx), [format!("proj 1 new {} {LID2}", b64("Koto"))]);
        let n = ask(&mut pc, fx);
        let fx = feed(&mut pc, &format!("projd {n} same p0000001"));
        assert_eq!(sent(&fx), [format!("proj 2 move {LID2} p0000001")], "same の番号へ移す");
        assert!(bands(&fx).is_empty());
        // 移すの ok は何も言わない（一覧が替わる）
        assert!(bands(&feed(&mut pc, "projd 2 ok")).is_empty());
        // lid なしの new が same なら帯で言う
        let fx = pc.act_proj_new("Koto", None);
        let n = ask(&mut pc, fx);
        assert_eq!(bands(&feed(&mut pc, &format!("projd {n} same p0000001"))), ["同じ名前のプロジェクトがあります"]);
        // limit・gone・bad
        for (word, ask_fn, text) in [
            ("limit", 0, "これ以上は増やせません"),
            ("gone", 1, "見つかりません"),
            ("bad", 2, "この名前は使えません"),
        ] {
            let fx = match ask_fn {
                0 => pc.act_proj_new("X", None),
                1 => pc.act_proj_delete("p0000001"),
                _ => pc.act_proj_rename("p0000001", "Y"),
            };
            let n = ask(&mut pc, fx);
            let b = bands(&feed(&mut pc, &format!("projd {n} {word}")));
            assert!(b.len() == 1 && b[0].contains(text), "{word}: {b:?}");
        }
        // 知らない番号の訳は読み捨てる
        assert!(bands(&feed(&mut pc, "projd 999 limit")).is_empty());
    }

    #[test]
    fn every_command_is_built_in_the_receivers_shape_and_not_sent_when_not_ready() {
        let mut pc = synced();
        assert_eq!(sent(&pc.act_proj_rename("p0000001", " Tact2 ")), [format!("proj 1 ren p0000001 {}", b64("Tact2"))]);
        assert_eq!(sent(&pc.act_proj_shift("p0000001", true)), ["proj 2 up p0000001"]);
        assert_eq!(sent(&pc.act_proj_shift("p0000001", false)), ["proj 3 down p0000001"]);
        assert_eq!(sent(&pc.act_proj_delete("p0000001")), ["proj 4 del p0000001"]);
        assert_eq!(sent(&pc.act_proj_move(LID, Some("p0000002"))), [format!("proj 5 move {LID} p0000002")]);
        assert_eq!(sent(&pc.act_proj_move(LID, None)), [format!("proj 6 move {LID} -")], "未分類へ戻す");
        assert_eq!(sent(&pc.act_proj_moveto(LID, "新しい")), [format!("proj 7 moveto {LID} {}", b64("新しい"))]);
        // 使えない名前は送らない
        let fx = pc.act_proj_new("   ", None);
        assert!(sent(&fx).is_empty() && bands(&fx)[0].contains("この名前は使えません"));
        // つながっていない・古いサーバーは送らずに訳
        pc.on_event(pc_core::link::Event::State(State::Down), Instant::now());
        let fx = pc.act_proj_delete("p0000001");
        assert!(sent(&fx).is_empty() && bands(&fx)[0].contains("プロジェクトを使えません"));
    }

    #[test]
    fn the_view_blocks_conversations_whose_can_has_no_proj_and_provisional_rows() {
        let mut pc = synced();
        let now = Instant::now();
        msg(&mut pc, proto::parse(&format!("can {LID} send,proj")).unwrap(), now);
        msg(&mut pc, proto::parse(&format!("can {LID2} send")).unwrap(), now);
        let v = pc.proj_view().unwrap();
        assert!(!v.blocked.contains(LID), "proj のある札は入れられる");
        assert!(v.blocked.contains(LID2), "proj の無い札は入れられない");
        // can が来ていないカード（clicap を言わないサーバー）は塞がない
        assert!(synced().proj_view().unwrap().blocked.is_empty());
    }
}
