//! 会話のアーカイブ（サーバー・caps `arch`）の受け取りと頼み（PC 1 台ぶん・入出力なし）。
//!
//! 取り決め（サーバーの README「会話のアーカイブ」）:
//! - つないだ時に `arch 1`（接続ごとに 1 回）。サーバーは `archs begin <版>`・`ar`・`archs end <版>` で全部（一覧に出ていない会話も）を送る。
//! - 変わった時は版を 1 つ上げ、差の行（`ar … <版>`・`arx <lid> <版>`）を送る。**持っている版 +1 か同じ版なら当てはめ、先に飛んだら `arch 1` を言い直して全部を取り直し・古ければ捨てる**
//!   （この版は `archived.json` の版で、プロジェクトの版とは別）。
//! - 命令は `proj <n> arch|unarch|unarchp|delall …`・訳は `projd <n> <語>`（プロジェクトの命令と同じ番号の列＝`bridge/proj.rs` の `asks` を共に使う）。
//!
//! 画面へは `Model::archive`（`PcState::arch_view`）で渡す。PC が落ちている間も、最後に受けた物を残す。

use super::pc::{Conn, Effect, PcState, band};
use super::proj::Ask;
use crate::model as m;
use pc_core::proto::{self, Msg, ProjWord};
use std::collections::{HashMap, HashSet};
use pc_core::i18n::{t, tf};

fn not_sent() -> &'static str {
    pc_core::i18n::t("act.not_sent")
}
fn not_ready() -> &'static str {
    t("ap.arch_not_ready")
}
/// 訳を待つ命令の数の上限（訳が来なかった物が溜まり続けない・プロジェクトの命令と同じ）。
const ASKS_MAX: usize = 64;

/// アーカイブ 1 本（元のプロジェクトの名前・アーカイブした時刻・サーバーが言った会話の名前）。
#[derive(Debug, Clone, PartialEq)]
struct Item {
    proj: Option<String>,
    at: i64,
    title: Option<String>,
}

/// `archs begin`…`archs end` の間に溜める全部。
#[derive(Debug, Default)]
struct Build {
    ver: u64,
    items: HashMap<String, Item>,
}

/// 差の行を当てはめてよいか。
#[derive(Debug, PartialEq)]
enum Gate {
    Apply,
    Skip,
    /// 版が飛んだ（全部を取り直す）。
    Get,
}

/// その PC のアーカイブの控え。
#[derive(Debug, Default)]
pub struct ArchSt {
    /// この接続で `arch 1` を言えた（つなぎ直すたびに言い直す）。
    pub asked: bool,
    /// 全部（`archs end`）を 1 度受けた（古いサーバーへつなぎ直したら捨てる）。
    pub known: bool,
    /// 持っている版（None＝全部をまだ受けていない・取り直している）。
    pub ver: Option<u64>,
    items: HashMap<String, Item>,
    build: Option<Build>,
    /// 全部を取り直している間（`archs begin` が来るまで差の行は捨てる・`arch 1` は 1 度だけ）。
    getting: bool,
    /// `delall` が `stale` で断られた回数と、その時のプロジェクトの番号（画面が件数を出し直して聞き直す）。つなぎ直しても戻らない。
    pub stale_seq: u64,
    stale_proj: Option<String>,
}

impl ArchSt {
    /// つながりが切れた・つなぎ直した（控えは残す＝落ちている間もアーカイブの群が消えない・新しい `archs begin` が全部を置き換える）。
    pub fn on_down(&mut self) {
        self.asked = false;
        self.ver = None;
        self.build = None;
        self.getting = false;
    }

    /// 古いサーバー（arch を言わない）へつながった: 全部捨てる。
    pub fn clear_all(&mut self) {
        *self = ArchSt { stale_seq: self.stale_seq, ..ArchSt::default() };
    }

    /// 版つきの差の行を当てはめてよいか（プロジェクトと同じ規則）。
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

    /// 持っているアーカイブの数（試験が見る）。
    #[cfg(test)]
    fn len(&self) -> usize {
        self.items.len()
    }
}

impl PcState {
    /// いま、アーカイブの命令を送れるか（つながっていて、サーバーが arch を言い、この接続で `arch 1` を言えた）。
    pub fn arch_ready(&self) -> bool {
        self.conn == Conn::Up && self.caps.as_ref().is_some_and(|c| c.can_arch()) && self.arch.asked
    }

    /// 画面へ渡すこの PC のアーカイブ（全部を 1 度も受けていない・古いサーバーは None）。
    pub fn arch_view(&self) -> Option<m::PcArchive> {
        if !self.arch.known {
            return None;
        }
        let items = self.arch.items.iter().map(|(lid, i)| m::ArchItem { lid: lid.clone(), proj: i.proj.clone(), at: i.at, title: i.title.clone() }).collect();
        let mut a = m::PcArchive::new(items, self.arch_ready());
        // サーバーの `can` に arch が無いカード（来ているカードだけ）と、始めている途中の仮の行は、アーカイブできない
        let mut blocked: HashSet<String> = self.sessions.iter().filter(|s| self.can.get(&s.lid).is_some_and(|c| !c.arch)).map(|s| s.lid.clone()).collect();
        blocked.extend(self.prov.iter().map(|p| p.lid.clone()));
        a.blocked = blocked;
        a.stale_seq = self.arch.stale_seq;
        a.stale_proj = self.arch.stale_proj.clone();
        Some(a)
    }

    /// サーバーの行（`archs`・`ar`・`arx`）を受ける。
    pub(super) fn on_arch(&mut self, msg: Msg, out: &mut Vec<Effect>) {
        if !self.arch.asked {
            return; // 言っていない接続の行は受けない
        }
        match msg {
            Msg::ArchBegin(ver) => {
                self.arch.build = Some(Build { ver, ..Build::default() });
            }
            Msg::ArchEnd(ver) => {
                let Some(b) = self.arch.build.take() else { return };
                if b.ver != ver {
                    return; // 始めと終わりの版が違う＝壊れた塊は捨てる
                }
                self.arch.items = b.items;
                self.arch.ver = Some(ver);
                self.arch.known = true;
                self.arch.getting = false;
                self.dirty = true;
            }
            Msg::ArchAr { lid, proj, at, title, ver } => {
                let item = Item { proj, at, title };
                match ver {
                    None => {
                        if let Some(b) = &mut self.arch.build {
                            b.items.insert(lid, item);
                        }
                    }
                    Some(_) => match self.arch.gate(ver) {
                        Gate::Apply => {
                            self.arch.items.insert(lid, item); // 受けた会話が既にあれば置き換える
                            self.dirty = true;
                        }
                        Gate::Get => self.arch_get(out),
                        Gate::Skip => {}
                    },
                }
            }
            Msg::ArchArx { lid, ver } => match ver {
                None => {
                    if let Some(b) = &mut self.arch.build {
                        b.items.remove(&lid);
                    }
                }
                Some(_) => match self.arch.gate(ver) {
                    Gate::Apply => {
                        if self.arch.items.remove(&lid).is_some() {
                            self.dirty = true;
                        }
                    }
                    Gate::Get => self.arch_get(out),
                    Gate::Skip => {}
                },
            },
            _ => {}
        }
    }

    /// 全部を取り直す（`arch 1` を言い直す＝サーバーは全部を送り直す）。取り直している間の差の行は捨てる。
    fn arch_get(&mut self, out: &mut Vec<Effect>) {
        if !self.send(proto::CMD_ARCH_ON, out) {
            // 送れなかった＝つながりが切れている。`gate` は版を None にしてあるので次の差の行も読み飛ばす（もう一度は頼まない）。
            // つなぎ直せば `on_down` で控えを戻し、新しい `archs begin`〜`end` が全部を置き換える。
            self.arch.getting = false;
        }
    }

    /// アーカイブの命令の訳（`projd`）。差の行は先に来ている。
    pub(super) fn on_arch_done(&mut self, ask: Ask, word: ProjWord, out: &mut Vec<Effect>) {
        match (&ask, word) {
            (_, ProjWord::Ok | ProjWord::Same) => {}
            (Ask::DelAll { id }, ProjWord::Stale) => {
                // 確かめた時から版が変わっていた＝何も変えていない。画面は件数を出し直して聞き直す
                self.arch.stale_seq += 1;
                self.arch.stale_proj = Some(id.clone());
                self.dirty = true;
                out.push(band(t("ap.arch_changed"), false));
            }
            (_, ProjWord::Stale) => {}
            (Ask::DelAll { .. }, ProjWord::Limit) => out.push(band(t("ap.arch_full_delall"), false)),
            (_, ProjWord::Limit) => out.push(band(t("ap.arch_full"), false)),
            (_, ProjWord::Gone) => out.push(band(t("ap.gone"), false)),
            (_, ProjWord::Bad) => out.push(band(t("ap.arch_bad"), false)),
        }
    }

    // ------------------------------------------------------------ 画面の頼み

    /// 命令を作って送り、訳を待つ控え（プロジェクトの命令と同じ置き場）に入れる。
    fn arch_cmd(&mut self, ask: Ask, build: impl FnOnce(u32) -> Result<String, proto::CmdError>) -> Vec<Effect> {
        if !self.arch_ready() {
            return vec![band(not_ready(), false)];
        }
        if self.proj.asks.len() >= ASKS_MAX {
            self.proj.asks.clear();
        }
        let n = self.proj.next_n();
        let cmd = match build(n) {
            Ok(c) => c,
            Err(proto::CmdError::BadName) => return vec![band(t("ap.bad_name"), false)],
            Err(e) => return vec![band(tf("ap.arch_cmd_fail", &[("e", &(e).to_string())]), false)],
        };
        let mut out = Vec::new();
        if !self.send(&cmd, &mut out) {
            return vec![band(not_sent(), false)];
        }
        self.proj.asks.insert(n, ask);
        out
    }

    /// 会話をアーカイブする（`on`）・アーカイブから戻す（元のプロジェクトがあればそこへ・サーバーが決める）。
    pub fn act_arch(&mut self, lid: &str, on: bool) -> Vec<Effect> {
        if on {
            self.arch_cmd(Ask::Arch, |n| proto::cmd_arch(n, lid))
        } else {
            self.arch_cmd(Ask::Unarch, |n| proto::cmd_unarch(n, lid))
        }
    }

    /// 元のプロジェクト名でまとめて戻す（None＝元のプロジェクトが無かった会話を未分類へ）。
    pub fn act_arch_restore_proj(&mut self, name: Option<&str>) -> Vec<Effect> {
        self.arch_cmd(Ask::UnarchP, |n| proto::cmd_unarchp(n, name))
    }

    /// プロジェクトを消して中の会話をまとめてアーカイブする。`ver`＝画面が件数を確かめた時のこの PC のプロジェクトの版。
    pub fn act_proj_delall(&mut self, id: &str, ver: u64) -> Vec<Effect> {
        self.arch_cmd(Ask::DelAll { id: id.to_owned() }, |n| proto::cmd_delall(n, id, ver))
    }
}

#[cfg(test)]
mod tests {
    use super::super::pc::tests::{LID, LID2, caps_all, msg, session};
    use super::*;
    use pc_core::link::State;
    use std::time::Instant;

    fn with_arch(extra: &[&str]) -> PcState {
        let mut c = caps_all();
        c.0.push("arch".into());
        c.0.push("clicap".into());
        for w in extra {
            c.0.push((*w).into());
        }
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
        proto::cmd_unarchp(1, Some(s)).expect("使える名前").split(' ').nth(3).expect("名前の欄").to_owned()
    }

    /// 全部（版 3・LID を Koto から・別の会話を元のプロジェクト無しで）を受けた PC。
    fn synced() -> PcState {
        let mut pc = with_arch(&[]);
        let now = Instant::now();
        msg(&mut pc, Msg::Sessions(vec![session(LID, "会話A", 5), session(LID2, "会話B", 4)]), now);
        for l in ["archs begin 3".to_owned(), format!("ar {LID} {} 1796871000000 {}", b64("Koto"), b64("会話A")), format!("ar local_0000000f-0000-4000-8000-00000000000f - 1796870000000 -"), "archs end 3".to_owned()] {
            feed(&mut pc, &l);
        }
        pc
    }

    #[test]
    fn arch_1_is_said_once_only_to_a_receiver_that_says_arch() {
        let mut pc = PcState::new("a", "a", Instant::now());
        let now = Instant::now();
        pc.on_event(pc_core::link::Event::State(State::Up), now);
        let mut c = caps_all();
        c.0.push("arch".into());
        let fx = pc.on_event(pc_core::link::Event::Msg(Msg::Caps(c)), now);
        assert_eq!(sent(&fx).iter().filter(|x| *x == "arch 1").count(), 1);
        assert!(pc.arch.asked && pc.arch_ready());
        // 言わないサーバーへは送らない（送ると接続ごと切られる）
        let mut old = PcState::new("b", "b", Instant::now());
        old.on_event(pc_core::link::Event::State(State::Up), now);
        let fx = old.on_event(pc_core::link::Event::Msg(Msg::Caps(caps_all())), now);
        assert!(!sent(&fx).iter().any(|x| x.starts_with("arch")), "{:?}", sent(&fx));
        assert!(!old.arch.asked && old.arch_view().is_none());
    }

    #[test]
    fn a_whole_snapshot_replaces_what_we_have_and_lists_the_newest_first_with_names() {
        let mut pc = with_arch(&[]);
        // 全部を受ける前の差の行は、版を知らないので使わない
        feed(&mut pc, &format!("ar {LID} - 5 - 9"));
        assert!(pc.arch_view().is_none());
        for l in ["archs begin 3".to_owned(), format!("ar {LID} {} 100 {}", b64("Koto"), b64("会話A")), format!("ar {LID2} - 300 -"), "archs end 3".to_owned()] {
            feed(&mut pc, &l);
        }
        let v = pc.arch_view().expect("全部を受けた");
        assert_eq!(v.items.iter().map(|i| i.lid.as_str()).collect::<Vec<_>>(), [LID2, LID], "新しくアーカイブした順");
        assert_eq!(v.items[1].proj.as_deref(), Some("Koto"));
        assert_eq!(v.items[1].title.as_deref(), Some("会話A"));
        assert!(v.items[0].proj.is_none() && v.items[0].title.is_none());
        assert!(v.live && v.contains(LID) && !v.contains("local_nope"));
        // 終わりが来る前の途中の物は見せない・版が合わない塊は捨てる
        feed(&mut pc, "archs begin 4");
        feed(&mut pc, &format!("ar {LID} - 5 -"));
        assert_eq!(pc.arch_view().unwrap().items.len(), 2);
        feed(&mut pc, "archs end 5");
        assert_eq!(pc.arch_view().unwrap().items.len(), 2);
        assert_eq!(pc.arch.ver, Some(3));
    }

    #[test]
    fn versioned_rows_apply_when_the_version_is_the_next_or_the_same_and_a_jump_says_arch_1_again() {
        let mut pc = synced();
        // 版 4（持っている 3 の次）: アーカイブを足す・外す（同じ命令の行は同じ版）
        feed(&mut pc, &format!("ar {LID2} - 1796872000000 {} 4", b64("会話B")));
        feed(&mut pc, &format!("arx {LID} 4"));
        assert_eq!(pc.arch.ver, Some(4));
        let v = pc.arch_view().unwrap();
        assert!(v.contains(LID2) && !v.contains(LID));
        // 同じ会話の ar は置き換える
        feed(&mut pc, &format!("ar {LID2} {} 1796873000000 - 4", b64("別の名前")));
        let it = pc.arch_view().unwrap().items.into_iter().find(|i| i.lid == LID2).unwrap();
        assert_eq!((it.at, it.proj.as_deref(), it.title), (1_796_873_000_000, Some("別の名前"), None));
        // 古い版（3）は捨てる
        let fx = feed(&mut pc, &format!("arx {LID2} 3"));
        assert!(sent(&fx).is_empty() && pc.arch_view().unwrap().contains(LID2));
        // 版が飛んだ（4 の次が 6）→ arch 1 を 1 度だけ言い直し、取り直す間の差の行は捨てる
        let fx = feed(&mut pc, &format!("arx {LID2} 6"));
        assert_eq!(sent(&fx), ["arch 1"]);
        assert!(pc.arch.ver.is_none() && pc.arch_view().unwrap().contains(LID2), "取り直すまで最後の物を残す");
        let fx = feed(&mut pc, &format!("arx {LID2} 7"));
        assert!(sent(&fx).is_empty(), "取り直している間は重ねて頼まない");
        // 全部が来たら置き換えて版を持つ
        for l in ["archs begin 7".to_owned(), format!("ar {LID} - 9 -"), "archs end 7".to_owned()] {
            feed(&mut pc, &l);
        }
        assert_eq!(pc.arch_view().unwrap().items.iter().map(|i| i.lid.as_str()).collect::<Vec<_>>(), [LID]);
        assert_eq!(pc.arch.ver, Some(7));
        // プロジェクトの版（projs）とは別＝プロジェクトの差の行は arch の版を動かさない
        assert_eq!(pc.arch.len(), 1);
    }

    #[test]
    fn reconnecting_keeps_the_last_archive_but_not_the_version_and_an_old_receiver_clears_it() {
        let mut pc = synced();
        pc.on_event(pc_core::link::Event::State(State::Down), Instant::now());
        let v = pc.arch_view().expect("落ちている間も残す");
        assert!(!v.live, "落ちている間は命令を送れない");
        assert_eq!(v.items.len(), 2);
        assert!(pc.arch.ver.is_none() && !pc.arch.asked);
        // 落ちている間に来た行は受けない
        feed(&mut pc, &format!("ar {LID2} - 5 - 4"));
        assert_eq!(pc.arch_view().unwrap().items.len(), 2);
        // 古いサーバーへつなぎ直したら捨てる
        let now = Instant::now();
        pc.on_event(pc_core::link::Event::State(State::Up), now);
        pc.on_event(pc_core::link::Event::Msg(Msg::Caps(caps_all())), now);
        assert!(pc.arch_view().is_none());
    }

    #[test]
    fn every_command_is_built_in_the_receivers_shape_and_not_sent_when_not_ready() {
        let mut pc = synced();
        assert_eq!(sent(&pc.act_arch(LID, true)), [format!("proj 1 arch {LID}")]);
        assert_eq!(sent(&pc.act_arch(LID, false)), [format!("proj 2 unarch {LID}")]);
        assert_eq!(sent(&pc.act_arch_restore_proj(Some(" Koto "))), [format!("proj 3 unarchp {}", b64("Koto"))]);
        assert_eq!(sent(&pc.act_arch_restore_proj(None)), ["proj 4 unarchp -"]);
        assert_eq!(sent(&pc.act_proj_delall("p0000001", 12)), ["proj 5 delall p0000001 12"]);
        // 使えない名前は送らない
        let fx = pc.act_arch_restore_proj(Some("   "));
        assert!(sent(&fx).is_empty() && bands(&fx)[0].contains("この名前は使えません"));
        // つながっていない・古いサーバーは送らずに訳
        pc.on_event(pc_core::link::Event::State(State::Down), Instant::now());
        let fx = pc.act_arch(LID, true);
        assert!(sent(&fx).is_empty() && bands(&fx)[0].contains("アーカイブを使えません"));
    }

    #[test]
    fn the_answers_say_what_to_do_and_stale_asks_the_screen_to_count_again() {
        let mut pc = synced();
        let n_of = |fx: Vec<Effect>| -> u32 { sent(&fx)[0].split(' ').nth(1).unwrap().parse().unwrap() };
        let n = n_of(pc.act_arch(LID, true));
        assert!(bands(&feed(&mut pc, &format!("projd {n} ok"))).is_empty(), "ok は何も言わない（一覧が替わる）");
        for (word, text) in [("limit", "5000 件まで"), ("gone", "見つかりません"), ("bad", "対応していません")] {
            let n = n_of(pc.act_arch(LID, true));
            let b = bands(&feed(&mut pc, &format!("projd {n} {word}")));
            assert!(b.len() == 1 && b[0].contains(text), "{word}: {b:?}");
        }
        // delall の stale: 回数と番号を残し、帯でも言う
        let n = n_of(pc.act_proj_delall("p0000001", 3));
        assert_eq!(pc.arch_view().unwrap().stale_seq, 0);
        let b = bands(&feed(&mut pc, &format!("projd {n} stale")));
        assert!(b.len() == 1 && b[0].contains("件数を確かめ直して"), "{b:?}");
        let v = pc.arch_view().unwrap();
        assert_eq!((v.stale_seq, v.stale_proj.as_deref()), (1, Some("p0000001")));
        // 回数はつなぎ直しても戻らない（画面は回数の増えた時だけ聞き直す）
        pc.on_event(pc_core::link::Event::State(State::Down), Instant::now());
        assert_eq!(pc.arch_view().unwrap().stale_seq, 1);
        // delall の limit は「何も変えていない」と言う
        let mut pc = synced();
        let n = n_of(pc.act_proj_delall("p0000001", 3));
        assert!(bands(&feed(&mut pc, &format!("projd {n} limit")))[0].contains("何も変えていません"));
        // 知らない番号の訳は読み捨てる
        assert!(bands(&feed(&mut pc, "projd 999 limit")).is_empty());
    }

    #[test]
    fn the_view_blocks_conversations_whose_can_has_no_arch_and_provisional_rows() {
        let mut pc = synced();
        let now = Instant::now();
        msg(&mut pc, proto::parse(&format!("can {LID} send,arch")).unwrap(), now);
        msg(&mut pc, proto::parse(&format!("can {LID2} send")).unwrap(), now);
        let v = pc.arch_view().unwrap();
        assert!(!v.blocked.contains(LID), "arch のある札はアーカイブできる");
        assert!(v.blocked.contains(LID2), "arch の無い札はアーカイブできない");
        // can が来ていないカード（clicap を言わないサーバー）は塞がない
        assert!(synced().arch_view().unwrap().blocked.is_empty());
    }
}
