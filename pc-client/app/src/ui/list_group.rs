//! 左の会話の一覧の「分け方」と「群の中の並べる順」（画面を描かない・データだけ）。
//!
//! - 分け方: 状態（要対応・作業中・済み）・PC 別・AI 別・日付別・作業フォルダ別・プロジェクト別（手で分ける・サーバーが覚える）。既定は状態（今まで通り）。
//! - 状態以外の分け方の群の並びは「要対応の行を含む群が先 → 群の最新の動きが新しい順」（Orca のスマホと同じ）。PC 別は設定の PC の並び・日付別は新しい日が先。
//!   空の群は出さない。ただし**つながっていない PC の群は残す**（薄く出す）。
//! - 並べる順（群の中）: 最近動いた・要対応が先（状態の順 → 新しい順）・名前順・作った順（サーバーの素性が要る）。
//! - 星の会話は、入れてあれば「★ 星」の群として一番上へ（分け方によらず）。ただし要対応の会話は星の群へ移さず、要対応の群は畳めない（スマホと同じ）。
//! - オフライン（動いていない会話＝`Session::online` が偽）は `build_with` の `keep` で外す（既定は隠す・ピン留めと今開いている会話は残す・外した数を返す）。要対応・星付きでも同じ。
//! - サーバーが `smeta` を言わない間は「作業フォルダ別」「作った順」は使えない（選んでいても状態・最近動いた順で見せる）。
//! - プロジェクト別（`Manual`・鍵 `manual`・群の鍵 `mp:<id>`・未分類 `mp:-`）: 群の並びはサーバーの並び（要対応の群を先にする並べ替えは使わない）・**空のプロジェクトも見出しを出す**・
//!   未分類はいつも最後。2 台以上の PC は**同じ名前（大文字小文字・前後の空白を区別しない）を 1 つの群**に見せ、群の位置は設定の PC の並びで最初の PC の順。
//!   サーバーが proj を言わない PC の会話は未分類（サーバーが proj を言う PC が 1 台も無い間は、選んでいても状態で見せる）。星は今のまま（星の群にだけ出る）。

use super::list::is_urgent;
use super::title::shown_title;
use super::when;
use crate::model::*;
use pc_core::proto::proj_key;
use std::collections::HashMap;
use pc_core::i18n::t;

/// 一覧の分け方。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ListGroup {
    /// 状態（要対応・作業中・済み）。既定。
    #[default]
    State,
    /// PC 別（設定の PC の並び）。
    Pc,
    /// AI 別（Claude・Codex・Antigravity…）。
    Ai,
    /// 日付別（今日・昨日・今週・もっと前＝最後に動いた日）。
    Date,
    /// 作業フォルダ別（道の最後の名前で自動に分ける）。サーバーの素性（`sm`）が要る。中の名前は `Project`・鍵 `project`・群の鍵 `proj:`（保存済みの選びと畳みの覚えを変えない）。
    Project,
    /// プロジェクト別（手で名前を付けた入れ物へ会話を入れる・サーバーが覚える・caps `proj`）。中の名前は `Manual`・鍵 `manual`・群の鍵 `mp:`（`Project` とぶつけない）。
    Manual,
}

impl ListGroup {
    pub const ALL: [ListGroup; 6] = [ListGroup::State, ListGroup::Pc, ListGroup::Ai, ListGroup::Date, ListGroup::Project, ListGroup::Manual];

    /// settings.json に書く鍵。
    pub fn key(self) -> &'static str {
        match self {
            ListGroup::State => "state",
            ListGroup::Pc => "pc",
            ListGroup::Ai => "ai",
            ListGroup::Date => "date",
            ListGroup::Project => "project",
            ListGroup::Manual => "manual",
        }
    }

    /// 鍵から（知らない鍵は状態）。
    pub fn from_key(key: &str) -> Self {
        Self::ALL.into_iter().find(|g| g.key() == key).unwrap_or_default()
    }

    /// 選ぶ一覧の字。
    pub fn label(self) -> &'static str {
        match self {
            ListGroup::State => t("list.by_state"),
            ListGroup::Pc => t("list.by_pc"),
            ListGroup::Ai => t("list.by_ai"),
            ListGroup::Date => t("list.by_date"),
            ListGroup::Project => t("list.by_folder"),
            ListGroup::Manual => t("list.by_project"),
        }
    }

    /// サーバーの素性（`smeta`）が要る分け方か。
    pub fn needs_meta(self) -> bool {
        self == ListGroup::Project
    }

    /// サーバーのプロジェクト（caps `proj`）が要る分け方か。
    pub fn needs_proj(self) -> bool {
        self == ListGroup::Manual
    }
}

/// 群の中の並べる順。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ListSort {
    /// 最近動いた物が先。既定。
    #[default]
    Recent,
    /// 要対応が先（入力待ち → 見てほしい → 作業中 → 失敗 → 済み → 止めた・同じ状態の中は新しい順）。
    Urgent,
    /// 名前順（題の字の順）。
    Name,
    /// 作った順（新しく作った物が先）。サーバーの素性が要る。
    Created,
}

impl ListSort {
    pub const ALL: [ListSort; 4] = [ListSort::Recent, ListSort::Urgent, ListSort::Name, ListSort::Created];

    pub fn key(self) -> &'static str {
        match self {
            ListSort::Recent => "recent",
            ListSort::Urgent => "urgent",
            ListSort::Name => "name",
            ListSort::Created => "created",
        }
    }

    pub fn from_key(key: &str) -> Self {
        Self::ALL.into_iter().find(|s| s.key() == key).unwrap_or_default()
    }

    pub fn label(self) -> &'static str {
        match self {
            ListSort::Recent => t("list.sort_recent"),
            ListSort::Urgent => t("list.sort_urgent"),
            ListSort::Name => t("list.sort_name"),
            ListSort::Created => t("list.sort_created"),
        }
    }

    pub fn needs_meta(self) -> bool {
        self == ListSort::Created
    }
}

/// 一覧の見方（分け方・並べる順・星を一番上に）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ListView {
    pub group: ListGroup,
    pub sort: ListSort,
    pub stars_first: bool,
}

impl ListView {
    /// サーバーが素性を言わない間は使えない選びを、既定へ寄せた見方（選びそのものは変えない＝新しいサーバーにつながれば元に戻る）。
    pub fn effective(self, can_meta: bool) -> Self {
        self.effective_with(can_meta, true)
    }

    /// `effective` に、サーバーのプロジェクト（`can_proj`）が使えない間の寄せ（プロジェクト別→状態）も足した物。
    pub fn effective_with(self, can_meta: bool, can_proj: bool) -> Self {
        ListView {
            group: if (self.group.needs_meta() && !can_meta) || (self.group.needs_proj() && !can_proj) { ListGroup::State } else { self.group },
            sort: if self.sort.needs_meta() && !can_meta { ListSort::Recent } else { self.sort },
            stars_first: self.stars_first,
        }
    }
}

/// 群の見出しに使う PC の情報（設定の並び順・手で付けた名前・つながっているか）。
#[derive(Clone, Debug, PartialEq)]
pub struct PcInfo {
    pub id: String,
    pub name: String,
    pub connected: bool,
}

/// 一覧の 1 つの群。
#[derive(Clone, Debug)]
pub struct Group<'a> {
    /// 畳みの覚えの鍵（分け方つき＝別の分け方の同じ名前の群と混ざらない）。
    pub key: String,
    /// 見出しの名前（件数は付けない）。
    pub name: String,
    pub rows: Vec<&'a Session>,
    /// 薄く出す（つながっていない PC の群）。
    pub dim: bool,
    /// 見出しに乗せた時に出す補足（作業フォルダの道・プロジェクトを持つ PC の名前）。
    pub hint: Option<String>,
    /// 「プロジェクト別」の群の持ち物（見出しの「⋯」と、行をドラッグして落とす先に使う）。ほかの分け方の群は None。
    pub proj: Option<ProjGroup>,
}

/// 「プロジェクト別」の群の持ち物。
#[derive(Clone, Debug, PartialEq)]
pub struct ProjGroup {
    /// 未分類の群か（名前の変更・並べ替え・削除は出さない・ここへ落とすと未分類へ戻る）。
    pub unclassified: bool,
    /// この名前を持つ PC のプロジェクト（設定の PC の並び・PC ごとに高々 1 つ）。
    pub members: Vec<ProjMember>,
}

/// 群の中の PC 1 台のプロジェクト。
#[derive(Clone, Debug, PartialEq)]
pub struct ProjMember {
    pub pc_id: String,
    /// その PC のプロジェクトの番号。
    pub id: String,
    /// その PC が今つながっていて、命令を送れる。
    pub live: bool,
}

impl Group<'_> {
    /// 見出しを押して畳める群か。**要対応の群は畳めない**（答えを待つ会話を畳みの中へ隠さない＝スマホと同じ決め）。
    pub fn collapsible(&self) -> bool {
        self.key != URGENT_GROUP_KEY
    }
}

/// 要対応の群の鍵（状態の分け方）。
const URGENT_GROUP_KEY: &str = "state:urgent";

/// 状態の群（上から）。
fn state_groups() -> [(&'static str, &'static str); 3] {
    [("urgent", t("list.g_urgent")), ("working", t("list.g_working")), ("done", t("list.g_done"))]
}

fn state_group_of(s: SessionState) -> usize {
    if is_urgent(s) {
        0
    } else if s == SessionState::Working {
        1
    } else {
        2
    }
}

/// 道を群の鍵に使える形にする（`\` は `/` へ・末尾の区切りは無い物・`X:` で始まる道はドライブ文字を小文字に＝`C:/x` と `c:/x` は同じ場所）。
/// 見出しの字（`project_name`）と乗せた時の補足（`show_cwd`）は元の字のまま。
fn norm_cwd(cwd: &str) -> String {
    let mut s = show_cwd(cwd);
    if s.as_bytes().get(1) == Some(&b':') && s.as_bytes()[0].is_ascii_alphabetic() {
        s[..1].make_ascii_lowercase();
    }
    s
}

/// 乗せた時の補足に出す道（`\` は `/` へ・末尾の区切りは無い物・ドライブ文字は元のまま）。
fn show_cwd(cwd: &str) -> String {
    cwd.trim().replace('\\', "/").trim_end_matches('/').to_owned()
}

/// 名前の比べ用の鍵（絵文字・持ち主の印を外した題・大小を無視）。
fn name_key(s: &Session) -> String {
    shown_title(s).to_lowercase()
}

/// 群の中を並べる。
pub fn sort_rows(rows: &mut [&Session], sort: ListSort) {
    match sort {
        ListSort::Recent => rows.sort_by(|a, b| b.last_ms.cmp(&a.last_ms).then_with(|| a.id.cmp(&b.id))),
        ListSort::Urgent => rows.sort_by(|a, b| a.state.rank().cmp(&b.state.rank()).then_with(|| b.last_ms.cmp(&a.last_ms)).then_with(|| a.id.cmp(&b.id))),
        ListSort::Name => rows.sort_by(|a, b| name_key(a).cmp(&name_key(b)).then_with(|| b.last_ms.cmp(&a.last_ms)).then_with(|| a.id.cmp(&b.id))),
        // 作った時刻の分からない会話は後ろ（その中は最近動いた順）
        ListSort::Created => rows.sort_by(|a, b| {
            let (ca, cb) = (a.meta.as_ref().and_then(|m| m.created_ms), b.meta.as_ref().and_then(|m| m.created_ms));
            match (ca, cb) {
                (Some(x), Some(y)) => y.cmp(&x).then_with(|| b.last_ms.cmp(&a.last_ms)),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => b.last_ms.cmp(&a.last_ms),
            }
            .then_with(|| a.id.cmp(&b.id))
        }),
    }
}

/// 状態以外の分け方の群の並び: 要対応の行を含む群が先 → 群の中の最新の動きが新しい順（同じなら鍵の順）。
fn order_by_urgency(groups: &mut [Group<'_>]) {
    groups.sort_by(|a, b| {
        let key = |g: &Group<'_>| (g.rows.iter().any(|s| is_urgent(s.state)), g.rows.iter().map(|s| s.last_ms).max().unwrap_or(i64::MIN));
        let (ka, kb) = (key(a), key(b));
        kb.0.cmp(&ka.0).then_with(|| kb.1.cmp(&ka.1)).then_with(|| a.key.cmp(&b.key))
    });
}

fn push_group<'a>(map: &mut Vec<Group<'a>>, key: &str, name: &str, hint: Option<String>, s: &'a Session) {
    match map.iter_mut().find(|g| g.key == key) {
        Some(g) => g.rows.push(s),
        None => map.push(Group { key: key.to_owned(), name: name.to_owned(), rows: vec![s], dim: false, hint, proj: None }),
    }
}

/// 日付の群（今日・昨日・今週＝2〜6 日前・もっと前＝7 日以上前）。
fn date_groups() -> [(&'static str, &'static str); 4] {
    [("today", t("list.g_today")), ("yesterday", t("list.g_yesterday")), ("week", t("list.g_week")), ("older", t("list.g_older"))]
}

fn date_group_of(days: i64) -> usize {
    match days {
        0 => 0,
        1 => 1,
        2..=6 => 2,
        _ => 3,
    }
}

/// 未分類の群の鍵（プロジェクト別）。
pub const UNCLASSIFIED_KEY: &str = "mp:-";

/// 移す先として選べるプロジェクト 1 つ（2 台以上の PC は同じ名前を 1 つにまとめた物）。
#[derive(Clone, Debug, PartialEq)]
pub struct ProjTarget {
    /// 群の鍵（`mp:<最初の PC の番号>`）。
    pub key: String,
    /// 見出しの名前（最初の PC の名前）。
    pub name: String,
    /// この名前を持つ PC のプロジェクト（設定の PC の並び・PC ごとに高々 1 つ）。
    pub members: Vec<ProjMember>,
}

impl ProjTarget {
    /// ピン留めの群か（名前を変える・消す・動かすは無い・「プロジェクトへ移動」には出さない）。
    pub fn is_pin(&self) -> bool {
        is_pin(&self.members)
    }

    /// この PC のプロジェクトの番号（その PC に無ければ None＝移す時は `moveto` でサーバーに作ってもらう）。
    pub fn id_on(&self, pc_id: &str) -> Option<&str> {
        self.members.iter().find(|m| m.pc_id == pc_id).map(|m| m.id.as_str())
    }
}

/// この群の持ち物がピン留めの群（番号 `PROJ_PIN`）か。
pub fn is_pin(members: &[ProjMember]) -> bool {
    members.iter().any(|m| m.id == pc_core::proto::PROJ_PIN)
}

/// プロジェクトの一覧（プロジェクト別の群の見出しの元・「プロジェクトへ移動」の選び肢）: 設定の PC の並び（登録に無い PC は後ろ・id の順）で、
/// 各 PC のプロジェクトを**サーバーの並びのまま**見て、同じ名前（大文字小文字・前後の空白を区別しない）は最初の PC の群へまとめる（群の位置も最初の PC の順）。
pub fn project_targets(model: &Model, pcs: &[PcInfo]) -> Vec<ProjTarget> {
    let mut order: Vec<&str> = pcs.iter().map(|p| p.id.as_str()).collect();
    let mut extra: Vec<&str> = model.projects.keys().map(String::as_str).filter(|id| !order.contains(id)).collect();
    extra.sort_unstable();
    order.extend(extra);
    let mut out: Vec<ProjTarget> = Vec::new();
    for pc_id in order {
        let Some(pp) = model.projects.get(pc_id) else { continue };
        for item in &pp.list {
            let key = proj_key(&item.name);
            let member = ProjMember { pc_id: pc_id.to_owned(), id: item.id.clone(), live: pp.live };
            match out.iter_mut().find(|t| proj_key(&t.name) == key) {
                Some(t) => t.members.push(member),
                None => out.push(ProjTarget { key: format!("mp:{}", item.id), name: item.name.clone(), members: vec![member] }),
            }
        }
    }
    // ピン留めの群はいつも一番上（サーバーは PC ごとに先頭へ置いて送る＝2 台目の PC だけにある時も上へ）・見出しは今の言葉
    if let Some(i) = out.iter().position(ProjTarget::is_pin) {
        let mut p = out.remove(i);
        p.name = pc_core::i18n::t("proj.pinned_group").to_owned();
        out.insert(0, p);
    }
    out
}

/// その会話が今入っているプロジェクト（無ければ None＝未分類）。
pub fn current_target<'t>(model: &Model, targets: &'t [ProjTarget], s: &Session) -> Option<&'t ProjTarget> {
    let pid = model.projects.get(&s.pc_id)?.assign.get(&s.id)?;
    targets.iter().find(|t| t.id_on(&s.pc_id) == Some(pid.as_str()))
}

/// プロジェクト別の群: `project_targets` の順に、会話は**その PC の割り当てが指すプロジェクトの群**へ・どこにも入っていない会話（割り当てが無い・指す先が無い・サーバーが proj を言わない PC）は未分類（いつも最後）。
/// 空のプロジェクトも出す。未分類は、会話があるか、プロジェクトが 1 つでもある時に出す（行を戻す落とし先）。
fn manual_groups<'a>(model: &'a Model, pcs: &[PcInfo], rest: Vec<&'a Session>) -> Vec<Group<'a>> {
    let pc_label = |id: &str| pcs.iter().find(|p| p.id == id).map(|p| p.name.clone()).unwrap_or_else(|| id.to_owned());
    // つながっていない PC だけが持つ群は薄く・2 台以上の PC がプロジェクトを持つ時は、どの PC の物かを乗せた時に出す
    let several = model.projects.len() > 1;
    let mut groups: Vec<Group<'a>> = project_targets(model, pcs)
        .into_iter()
        .map(|t| Group {
            key: t.key,
            name: t.name,
            rows: Vec::new(),
            dim: t.members.iter().all(|m| !m.live),
            hint: several.then(|| t.members.iter().map(|m| pc_label(&m.pc_id)).collect::<Vec<_>>().join(pc_core::i18n::t("common.list_sep"))),
            proj: Some(ProjGroup { unclassified: false, members: t.members }),
        })
        .collect();
    let mut uncategorized: Vec<&'a Session> = Vec::new();
    for s in rest {
        let at = model.projects.get(&s.pc_id).and_then(|pp| pp.assign.get(&s.id)).and_then(|pid| {
            groups.iter().position(|g| g.proj.as_ref().is_some_and(|p| p.members.iter().any(|m| m.pc_id == s.pc_id && m.id == *pid)))
        });
        match at {
            Some(i) => groups[i].rows.push(s),
            None => uncategorized.push(s),
        }
    }
    if !uncategorized.is_empty() || !groups.is_empty() {
        groups.push(Group {
            key: UNCLASSIFIED_KEY.to_owned(),
            name: t("list.g_unsorted").to_owned(),
            rows: uncategorized,
            dim: false,
            hint: None,
            proj: Some(ProjGroup { unclassified: true, members: Vec::new() }),
        });
    }
    groups
}

/// 会話の一覧を、見方に合わせて群に分けて並べる。`pcs` は設定の PC の並び（PC 別・作業フォルダ別の見出しの名前に使う）。
/// 見方は `effective` を通してから使う（サーバーが素性を言わない間は作業フォルダ別・作った順を使わない）。
/// 隠さない（全部出す）ので試験専用＝本番の一覧は `build_with`（`UiState::list_shows` で隠す）。
#[cfg(test)]
pub fn build<'a>(model: &'a Model, view: ListView, pcs: &[PcInfo]) -> Vec<Group<'a>> {
    build_with(model, view, pcs, &|_| true).0
}

/// 一覧に出すか: 動いている会話・ピン留めした会話・今開いている会話はいつも出す・それ以外（オフライン）は `show_offline` の時だけ。
/// 要対応・星付きでも、動いていなければオフライン（種類で分けない）。
pub fn shown(s: &Session, show_offline: bool, pinned: bool, open: bool) -> bool {
    show_offline || s.online || pinned || open
}

/// `build` に、出す会話の選び（`keep`）を足した物。戻りの 2 つ目は、`keep` で外した会話の数（一覧の最後の「N 件のオフラインを非表示」）。
/// 外した会話は群の件数にも数えない（空のプロジェクトの見出し・つながっていない PC の群は今まで通り残す）。
pub fn build_with<'a>(model: &'a Model, view: ListView, pcs: &[PcInfo], keep: &dyn Fn(&Session) -> bool) -> (Vec<Group<'a>>, usize) {
    let all: Vec<&'a Session> = model.sessions.iter().collect();
    // アーカイブした会話は「N 件のオフラインを非表示」の数に入れない（隠す訳が違う＝「アーカイブ」の群に出る）
    let total = all.iter().filter(|s| !model.is_archived(s)).count();
    let all: Vec<&'a Session> = all.into_iter().filter(|s| keep(s)).collect();
    let hidden = total - all.iter().filter(|s| !model.is_archived(s)).count();
    (build_from(model, all, view, pcs), hidden)
}

fn build_from<'a>(model: &'a Model, sessions: Vec<&'a Session>, view: ListView, pcs: &[PcInfo]) -> Vec<Group<'a>> {
    let view = view.effective_with(model.caps.can_meta, model.proj_usable());
    let pc_name = |id: &str| pcs.iter().find(|p| p.id == id).map(|p| p.name.clone()).unwrap_or_else(|| id.to_owned());
    let mut out: Vec<Group<'a>> = Vec::new();

    // 星の会話は、分け方によらず一番上の群へ。ただし**要対応の会話は星の群へ移さない**（星の群は畳める＝答えを待つ会話が畳みの中へ隠れないように・スマホと同じ決め）
    let (stars, rest): (Vec<&Session>, Vec<&Session>) = if view.stars_first { sessions.into_iter().partition(|s| s.starred && !is_urgent(s.state)) } else { (Vec::new(), sessions) };
    if !stars.is_empty() {
        out.push(Group { key: "star".to_owned(), name: t("lg.star").to_owned(), rows: stars, dim: false, hint: None, proj: None });
    }

    let mut groups: Vec<Group<'a>> = Vec::new();
    match view.group {
        ListGroup::State => {
            for (key, name) in state_groups() {
                groups.push(Group { key: format!("state:{key}"), name: name.to_owned(), rows: Vec::new(), dim: false, hint: None, proj: None });
            }
            for s in rest {
                groups[state_group_of(s.state)].rows.push(s);
            }
        }
        ListGroup::Pc => {
            // 設定の PC の並び（登録に無い PC の会話は、その後ろに id のまま）。つながっていない PC は空でも残して薄く出す
            for p in pcs {
                groups.push(Group { key: format!("pc:{}", p.id), name: p.name.clone(), rows: Vec::new(), dim: !p.connected, hint: None, proj: None });
            }
            for s in rest {
                let key = format!("pc:{}", s.pc_id);
                match groups.iter_mut().find(|g| g.key == key) {
                    Some(g) => g.rows.push(s),
                    None => groups.push(Group { key, name: pc_name(&s.pc_id), rows: vec![s], dim: false, hint: None, proj: None }),
                }
            }
        }
        ListGroup::Ai => {
            for s in rest {
                push_group(&mut groups, &format!("ai:{}", s.ai.label()), s.ai.label(), None, s);
            }
            order_by_urgency(&mut groups);
        }
        ListGroup::Date => {
            for (key, name) in date_groups() {
                groups.push(Group { key: format!("date:{key}"), name: name.to_owned(), rows: Vec::new(), dim: false, hint: None, proj: None });
            }
            for s in rest {
                groups[date_group_of(when::days_ago(model.now_ms, s.last_ms))].rows.push(s);
            }
        }
        ListGroup::Project => {
            let mut unknown: Vec<&Session> = Vec::new();
            for s in rest {
                match s.meta.as_ref().and_then(|m| m.cwd.as_deref()) {
                    // 別の PC の同じ道は分ける
                    Some(cwd) => push_group(&mut groups, &format!("proj:{}|{}", s.pc_id, norm_cwd(cwd)), &project_name(cwd), Some(format!("{}（{}）", show_cwd(cwd), pc_name(&s.pc_id))), s),
                    None => unknown.push(s),
                }
            }
            order_by_urgency(&mut groups);
            // 同じ名前の群（別の PC・別の場所の同じ名前）は、PC の名前を添えて見分ける
            let mut seen: HashMap<String, usize> = HashMap::new();
            for g in &groups {
                *seen.entry(g.name.clone()).or_default() += 1;
            }
            for g in &mut groups {
                if seen.get(&g.name).copied().unwrap_or(0) > 1 {
                    let pc = g.key.strip_prefix("proj:").and_then(|k| k.split('|').next()).map(&pc_name).unwrap_or_default();
                    g.name = format!("{} ・ {pc}", g.name);
                }
            }
            if !unknown.is_empty() {
                groups.push(Group { key: "proj:?".to_owned(), name: t("lg.unknown_place").to_owned(), rows: unknown, dim: false, hint: None, proj: None });
            }
        }
        ListGroup::Manual => groups = manual_groups(model, pcs, rest),
    }
    // 空の群は出さない（つながっていない PC の群だけ残す）。プロジェクト別は、空のプロジェクトも見出しを出す（入れる先として見えるように）
    if view.group != ListGroup::Manual {
        groups.retain(|g| !g.rows.is_empty() || g.dim);
    }
    for g in &mut groups {
        sort_rows(&mut g.rows, view.sort);
    }
    for g in &mut out {
        sort_rows(&mut g.rows, view.sort);
    }
    out.extend(groups);
    out
}

// ---------------------------------------------------------------- アーカイブの群（一覧の最後・「アーカイブを表示」が入の時だけ）

/// 「アーカイブ」の群の 1 行（アーカイブした会話 1 本）。
#[derive(Clone, Debug)]
pub struct ArchRow<'a> {
    pub pc_id: String,
    pub lid: String,
    /// 一覧にある会話（あれば開ける・無ければ灰色の行＝サーバーが言った名前で出す）。
    pub session: Option<&'a Session>,
    /// 出す名前（一覧の会話ならその題・無ければサーバーが言った名前・それも無ければ会話の番号の頭）。
    pub title: String,
    /// アーカイブした時刻（ms）。
    pub at: i64,
}

/// 元のプロジェクト名ごとの小見出し 1 つ（2 台以上の PC は同じ名前を 1 つに）。
#[derive(Clone, Debug)]
pub struct ArchSub<'a> {
    /// 元のプロジェクトの名前（無ければ None＝「プロジェクトなし」）。
    pub name: Option<String>,
    /// 小見出しの識別子（`arch-sub:<名前の鍵>`・`arch-sub:-`）。
    pub key: String,
    /// 新しくアーカイブした順。
    pub rows: Vec<ArchRow<'a>>,
    /// この小見出しの会話を持つ PC と、その PC が今つながっているか（「まとめて戻す」の送り先・設定の PC の並び）。
    pub restore: Vec<(String, bool)>,
}

/// 「アーカイブ」の群の全部。
#[derive(Clone, Debug, Default)]
pub struct ArchSection<'a> {
    /// 新しくアーカイブした順（小見出しの中で一番新しい物の順）。
    pub subs: Vec<ArchSub<'a>>,
    /// 出す会話の数。
    pub count: usize,
    /// 2 台以上の PC のアーカイブが入っている（灰色の行に PC の短い名前を添える）。
    pub several_pcs: bool,
}

/// 会話の番号の頭（名前が無い会話の仮の名前に使う）。
fn lid_head(lid: &str) -> String {
    lid.chars().take(14).collect()
}

/// 「アーカイブ」の群を作る。サーバーが arch を言う PC の、アーカイブした会話の**全部**（一覧に出ていない会話も）。
/// 「オフラインを隠す」は効かせない。ただし、今開いている等で一覧の本線に出している会話（`keep`）は、そちらで見えるので、この群には出さない。
/// 元のプロジェクト名（大文字小文字・前後の空白を区別しない）ごとに小見出しを作り、小見出しも会話も新しくアーカイブした順。
pub fn archive_section<'a>(model: &'a Model, pcs: &[PcInfo], keep: &dyn Fn(&Session) -> bool) -> ArchSection<'a> {
    let mut order: Vec<&str> = pcs.iter().map(|p| p.id.as_str()).collect();
    let mut extra: Vec<&str> = model.archive.keys().map(String::as_str).filter(|id| !order.contains(id)).collect();
    extra.sort_unstable();
    order.extend(extra);
    let by_id: HashMap<(&str, &str), &'a Session> = model.sessions.iter().map(|s| ((s.pc_id.as_str(), s.id.as_str()), s)).collect();
    let mut subs: Vec<ArchSub<'a>> = Vec::new();
    let mut pcs_with_rows = 0;
    for pc_id in order {
        let Some(a) = model.archive.get(pc_id) else { continue };
        let before = subs.iter().map(|s| s.rows.len()).sum::<usize>();
        for it in &a.items {
            let session = by_id.get(&(pc_id, it.lid.as_str())).copied();
            if session.is_some_and(keep) {
                continue; // 開いている間は本線に出ている
            }
            let title = match (session, &it.title) {
                (Some(s), _) => shown_title(s),
                (None, Some(t)) => t.clone(),
                (None, None) => pc_core::i18n::tf("lg.chat_n", &[("id", &lid_head(&it.lid))]),
            };
            let key = match &it.proj {
                Some(n) => format!("arch-sub:{}", proj_key(n)),
                None => "arch-sub:-".to_owned(),
            };
            let row = ArchRow { pc_id: pc_id.to_owned(), lid: it.lid.clone(), session, title, at: it.at };
            match subs.iter_mut().find(|s| s.key == key) {
                Some(s) => {
                    s.rows.push(row);
                    if !s.restore.iter().any(|(p, _)| p == pc_id) {
                        s.restore.push((pc_id.to_owned(), a.live));
                    }
                }
                None => subs.push(ArchSub { name: it.proj.clone(), key, rows: vec![row], restore: vec![(pc_id.to_owned(), a.live)] }),
            }
        }
        if subs.iter().map(|s| s.rows.len()).sum::<usize>() > before {
            pcs_with_rows += 1;
        }
    }
    for s in &mut subs {
        s.rows.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| a.lid.cmp(&b.lid)));
    }
    let newest = |s: &ArchSub<'_>| s.rows.first().map_or(i64::MIN, |r| r.at);
    subs.sort_by(|a, b| newest(b).cmp(&newest(a)).then_with(|| a.key.cmp(&b.key)));
    let count = subs.iter().map(|s| s.rows.len()).sum();
    ArchSection { subs, count, several_pcs: pcs_with_rows > 1 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use SessionState::*;

    const NOON: i64 = 1_796_871_600_000;
    const MIN: i64 = 60_000;
    const DAY: i64 = 86_400_000;

    fn s(id: &str, pc: &str, ai: AiKind, state: SessionState, ago_ms: i64) -> Session {
        Session { id: id.into(), pc_id: pc.into(), title: id.into(), ai, state, preview: String::new(), last_ms: NOON - ago_ms, model: None, effort: None, starred: false, online: true, presence: Default::default(), keepalive: Default::default(), alias: None, can_alias: false, meta: None }
    }

    fn with_meta(mut x: Session, cwd: Option<&str>, created_ago_ms: Option<i64>) -> Session {
        x.meta = Some(SessionMeta { cwd: cwd.map(String::from), created_ms: created_ago_ms.map(|a| NOON - a), branch: None });
        x
    }

    fn model(sessions: Vec<Session>, can_meta: bool) -> Model {
        Model { now_ms: NOON, sessions, caps: Caps { can_meta, ..Caps::default() }, ..Model::default() }
    }

    fn pcs() -> Vec<PcInfo> {
        vec![
            PcInfo { id: "pc1".into(), name: "PC 1".into(), connected: true },
            PcInfo { id: "pc2".into(), name: "PC 2".into(), connected: true },
            PcInfo { id: "pc3".into(), name: "PC 3".into(), connected: false },
        ]
    }

    fn view(group: ListGroup, sort: ListSort) -> ListView {
        ListView { group, sort, stars_first: true }
    }

    fn ids<'a>(g: &Group<'a>) -> Vec<&'a str> {
        g.rows.iter().map(|s| s.id.as_str()).collect()
    }

    fn names(gs: &[Group<'_>]) -> Vec<String> {
        gs.iter().map(|g| format!("{}({})", g.name, g.rows.len())).collect()
    }

    fn sample() -> Model {
        model(
            vec![
                s("a", "pc1", AiKind::Claude, Done, 2 * 60 * MIN),
                s("b", "pc2", AiKind::Codex, Waiting, 30 * MIN),
                s("c", "pc1", AiKind::Claude, Working, 5 * MIN),
                s("d", "pc2", AiKind::Claude, Done, DAY + 3 * 60 * MIN),
                s("e", "pc1", AiKind::Antigravity, Failed, 3 * DAY),
                s("f", "pc1", AiKind::Claude, Stopped, 10 * DAY),
            ],
            false,
        )
    }

    #[test]
    fn keys_round_trip_and_unknown_keys_fall_back_to_the_defaults() {
        for g in ListGroup::ALL {
            assert_eq!(ListGroup::from_key(g.key()), g);
        }
        for o in ListSort::ALL {
            assert_eq!(ListSort::from_key(o.key()), o);
        }
        assert_eq!((ListGroup::from_key("???"), ListSort::from_key("")), (ListGroup::State, ListSort::Recent));
        assert_eq!(ListGroup::default(), ListGroup::State);
        assert_eq!(ListSort::default(), ListSort::Recent);
    }

    #[test]
    fn state_groups_keep_the_three_sections_and_skip_empty_ones() {
        let m = sample();
        let g = build(&m, view(ListGroup::State, ListSort::Recent), &pcs());
        assert_eq!(names(&g), ["要対応(2)", "作業中(1)", "済み(3)"]);
        assert_eq!(ids(&g[0]), ["b", "e"], "最近動いた順（b は 30 分前・e は 3 日前）");
        let only_done = model(vec![s("x", "pc1", AiKind::Claude, Done, MIN)], false);
        assert_eq!(names(&build(&only_done, view(ListGroup::State, ListSort::Recent), &pcs())), ["済み(1)"], "空の群は出さない");
    }

    #[test]
    fn the_four_sorts_order_the_rows_inside_a_group() {
        let m = model(
            vec![
                with_meta(s("x-old-wait", "pc1", AiKind::Claude, Waiting, 50 * MIN), None, Some(5 * DAY)),
                with_meta(s("b-new-work", "pc1", AiKind::Claude, Working, 1 * MIN), None, Some(1 * DAY)),
                with_meta(s("a-mid-fail", "pc1", AiKind::Claude, Failed, 20 * MIN), None, None),
                with_meta(s("c-done", "pc1", AiKind::Claude, Done, 5 * MIN), None, Some(3 * DAY)),
            ],
            true,
        );
        let one = |sort| {
            let g = build(&m, view(ListGroup::Pc, sort), &pcs());
            ids(&g[0]).into_iter().map(String::from).collect::<Vec<_>>()
        };
        assert_eq!(one(ListSort::Recent), ["b-new-work", "c-done", "a-mid-fail", "x-old-wait"]);
        assert_eq!(one(ListSort::Urgent), ["x-old-wait", "b-new-work", "a-mid-fail", "c-done"], "入力待ち → 作業中 → 失敗 → 済み");
        assert_eq!(one(ListSort::Name), ["a-mid-fail", "b-new-work", "c-done", "x-old-wait"]);
        assert_eq!(one(ListSort::Created), ["b-new-work", "c-done", "x-old-wait", "a-mid-fail"], "作った時刻の分からない会話は後ろ");
    }

    #[test]
    fn name_order_ignores_the_leading_marks_and_the_case() {
        let mut a = s("1", "pc1", AiKind::Claude, Done, MIN);
        a.title = "🟡 beta".into();
        let mut b = s("2", "pc1", AiKind::Claude, Done, MIN);
        b.title = "Alpha".into();
        let m = model(vec![a, b], false);
        let g = build(&m, view(ListGroup::Pc, ListSort::Name), &pcs());
        assert_eq!(ids(&g[0]), ["2", "1"]);
    }

    #[test]
    fn pc_groups_follow_the_settings_order_and_keep_a_down_pc_dim() {
        let m = sample();
        let g = build(&m, view(ListGroup::Pc, ListSort::Recent), &pcs());
        assert_eq!(names(&g), ["PC 1(4)", "PC 2(2)", "PC 3(0)"]);
        assert_eq!(g.iter().map(|x| x.dim).collect::<Vec<_>>(), [false, false, true], "つながっていない PC は空でも残して薄く");
        // 並びを替えれば群の並びも替わる
        let mut p = pcs();
        p.swap(0, 1);
        assert_eq!(names(&build(&m, view(ListGroup::Pc, ListSort::Recent), &p))[..2], ["PC 2(2)", "PC 1(4)"]);
        // つながっている PC の空の群は出さない・登録に無い PC の会話は id のまま後ろに
        let mut q = pcs();
        q[1].connected = true;
        let m2 = model(vec![s("z", "ghost", AiKind::Claude, Done, MIN)], false);
        assert_eq!(names(&build(&m2, view(ListGroup::Pc, ListSort::Recent), &q)), ["PC 3(0)", "ghost(1)"]);
    }

    #[test]
    fn ai_groups_put_the_group_with_an_urgent_row_first_then_the_newest() {
        let m = sample();
        let g = build(&m, view(ListGroup::Ai, ListSort::Recent), &pcs());
        // Codex（b が入力待ち）と Antigravity（e が失敗）は要対応を含む・Claude は含まない（c は作業中）
        assert_eq!(names(&g), ["Codex(1)", "Antigravity(1)", "Claude(4)"]);
        // 要対応が無ければ、群の最新の動きが新しい順
        let calm = model(
            vec![s("1", "pc1", AiKind::Codex, Done, 10 * MIN), s("2", "pc1", AiKind::Claude, Done, 5 * MIN), s("3", "pc1", AiKind::Antigravity, Done, 20 * MIN)],
            false,
        );
        assert_eq!(names(&build(&calm, view(ListGroup::Ai, ListSort::Recent), &pcs())), ["Claude(1)", "Codex(1)", "Antigravity(1)"]);
    }

    #[test]
    fn date_groups_are_today_yesterday_this_week_and_older_in_that_order() {
        let m = sample();
        let g = build(&m, view(ListGroup::Date, ListSort::Recent), &pcs());
        assert_eq!(names(&g), ["今日(3)", "昨日(1)", "今週(1)", "もっと前(1)"]);
        assert_eq!(ids(&g[0]), ["c", "b", "a"]);
        // 日本時間の 0 時で替わる（NOON は 12:00 JST・13 時間前は昨日）
        let edge = model(vec![s("x", "pc1", AiKind::Claude, Done, 11 * 60 * MIN), s("y", "pc1", AiKind::Claude, Done, 13 * 60 * MIN), s("z", "pc1", AiKind::Claude, Done, 7 * DAY)], false);
        assert_eq!(names(&build(&edge, view(ListGroup::Date, ListSort::Recent), &pcs())), ["今日(1)", "昨日(1)", "もっと前(1)"]);
    }

    #[test]
    fn project_groups_are_named_by_the_last_folder_split_by_pc_and_unknown_ones_go_last() {
        let m = model(
            vec![
                with_meta(s("a", "pc1", AiKind::Claude, Done, 50 * MIN), Some("C:/Users/x/my-project"), Some(DAY)),
                with_meta(s("b", "pc1", AiKind::Claude, Done, 60 * MIN), Some("C:\\Users\\x\\my-project\\"), Some(2 * DAY)),
                with_meta(s("c", "pc2", AiKind::Claude, Done, 70 * MIN), Some("C:/Users/x/my-project"), Some(3 * DAY)),
                with_meta(s("d", "pc1", AiKind::Codex, Waiting, 90 * MIN), Some("~"), Some(4 * DAY)),
                with_meta(s("e", "pc1", AiKind::Claude, Done, 5 * MIN), Some("C:/Users/x/keiri"), None),
                s("f", "pc1", AiKind::Claude, Done, MIN),
            ],
            true,
        );
        let g = build(&m, view(ListGroup::Project, ListSort::Recent), &pcs());
        // 要対応を含む Home が先・その後は最新の動きが新しい順（keiri 5 分前 → my-project の pc1 50 分前 → pc2 70 分前）・不明は最後
        assert_eq!(names(&g), ["Home(1)", "keiri(1)", "my-project ・ PC 1(2)", "my-project ・ PC 2(1)", "場所不明(1)"]);
        assert_eq!(ids(&g[2]), ["a", "b"], "\\ と / の違い・末尾の区切りは同じ場所");
        assert!(g[2].hint.as_deref().is_some_and(|h| h.contains("C:/Users/x/my-project")), "{:?}", g[2].hint);
    }

    #[test]
    fn a_drive_letter_in_upper_or_lower_case_is_the_same_project_and_the_heading_keeps_the_original_letter() {
        let m = model(
            vec![
                with_meta(s("a", "pc1", AiKind::Claude, Done, 50 * MIN), Some("C:\\Users\\x\\my-project"), None),
                with_meta(s("b", "pc1", AiKind::Claude, Done, 60 * MIN), Some("c:/Users/x/my-project/"), None),
                with_meta(s("c", "pc1", AiKind::Claude, Done, 70 * MIN), Some("/home/x/keiri"), None),
            ],
            true,
        );
        let g = build(&m, view(ListGroup::Project, ListSort::Recent), &pcs());
        assert_eq!(names(&g), ["my-project(2)", "keiri(1)"], "ドライブ文字だけが違う道は同じ群");
        assert_eq!(ids(&g[0]), ["a", "b"]);
        assert!(g[0].hint.as_deref().is_some_and(|h| h.starts_with("C:/Users/x/my-project（")), "補足は元の字のまま: {:?}", g[0].hint);
        assert_eq!(norm_cwd("c:/x"), "c:/x");
        assert_eq!(norm_cwd("X:\\y\\"), "x:/y");
        assert_eq!(norm_cwd("/a:b"), "/a:b", "ドライブ文字でない道は触らない");
    }

    #[test]
    fn the_urgent_group_cannot_be_folded_and_an_urgent_starred_conversation_stays_in_it() {
        let mut m = sample();
        m.sessions[1].starred = true; // b（入力待ち）
        m.sessions[0].starred = true; // a（済み）
        let g = build(&m, view(ListGroup::State, ListSort::Recent), &pcs());
        assert_eq!(names(&g), ["★ 星(1)", "要対応(2)", "作業中(1)", "済み(2)"]);
        assert_eq!(ids(&g[0]), ["a"], "要対応の b は星の群へ移さない");
        assert_eq!(ids(&g[1]), ["b", "e"]);
        assert_eq!(g.iter().map(|x| x.collapsible()).collect::<Vec<_>>(), [true, false, true, true], "畳めないのは要対応の群だけ（星の群は畳める）");
        // 星を一番上に入れていなければ、星の群は無い
        let off = build(&m, ListView { group: ListGroup::State, sort: ListSort::Recent, stars_first: false }, &pcs());
        assert_eq!(names(&off), ["要対応(2)", "作業中(1)", "済み(3)"]);
    }

    #[test]
    fn project_and_created_are_not_used_while_the_receiver_says_no_smeta() {
        let m = model(vec![with_meta(s("a", "pc1", AiKind::Claude, Done, MIN), Some("C:/x/y"), Some(DAY))], false);
        let g = build(&m, view(ListGroup::Project, ListSort::Created), &pcs());
        assert_eq!(names(&g), ["済み(1)"], "状態の分け方へ戻る");
        assert_eq!(ListView { group: ListGroup::Project, sort: ListSort::Created, stars_first: true }.effective(false), ListView { group: ListGroup::State, sort: ListSort::Recent, stars_first: true });
        assert_eq!(ListView { group: ListGroup::Project, sort: ListSort::Created, stars_first: false }.effective(true).group, ListGroup::Project);
        // 作業フォルダの無いサーバーの会話だけ（素性が来ていない）なら、作業フォルダ別は「場所不明」だけ
        let m2 = model(vec![s("a", "pc1", AiKind::Claude, Done, MIN)], true);
        assert_eq!(names(&build(&m2, view(ListGroup::Project, ListSort::Recent), &pcs())), ["場所不明(1)"]);
    }

    // ---------------------------------------------------------------- プロジェクト別（手で分ける・Manual）

    /// 1 つの PC のプロジェクト（`list`＝(番号, 名前)・`assign`＝(会話の id, 番号)・つながっている）。
    fn pp(list: &[(&str, &str)], assign: &[(&str, &str)], live: bool) -> PcProjects {
        PcProjects {
            list: list.iter().map(|(id, name)| ProjectItem { id: (*id).into(), name: (*name).into() }).collect(),
            assign: assign.iter().map(|(l, p)| ((*l).into(), (*p).into())).collect(),
            live,
            blocked: Default::default(),
            ver: Some(1),
            can_order: false,
            can_pin: false,
        }
    }

    fn manual_model(sessions: Vec<Session>, projects: Vec<(&str, PcProjects)>) -> Model {
        Model { projects: projects.into_iter().map(|(k, v)| (k.to_owned(), v)).collect(), ..model(sessions, false) }
    }

    fn manual() -> ListView {
        view(ListGroup::Manual, ListSort::Recent)
    }

    /// ピン留めの群（番号 `pin`）はいつも一番上・見出しは今の言葉・止まっている会話も出る。サーバーが覚える PC では、この PC だけの覚えは見ない。
    #[test]
    fn the_pin_group_is_on_top_and_its_conversations_stay_even_when_offline() {
        let pin = |on: bool, list: &[(&str, &str)], assign: &[(&str, &str)]| PcProjects { can_pin: on, ver: Some(1), ..pp(list, assign, true) };
        let m = manual_model(
            vec![offline(s("a", "pc1", AiKind::Claude, Done, MIN)), offline(s("b", "pc1", AiKind::Claude, Done, MIN)), s("c", "pc2", AiKind::Claude, Done, MIN)],
            vec![("pc1", pin(true, &[("p1", "仕事"), ("pin", "ピン留め")], &[("a", "pin"), ("b", "p1")])), ("pc2", pin(false, &[("q1", "別")], &[]))],
        );
        let t = project_targets(&m, &pcs());
        assert_eq!(t.iter().map(|t| (t.name.as_str(), t.is_pin())).collect::<Vec<_>>(), [("ピン留め", true), ("仕事", false), ("別", false)]);
        let mut st = crate::ui::UiState::new(None);
        st.toggle_pin("pc1", "b", m.now_ms);
        st.toggle_pin("pc2", "c", m.now_ms);
        assert_eq!(m.sessions.iter().map(|x| st.pinned(&m, x)).collect::<Vec<_>>(), [true, false, true], "pc1 は受け口の覚え・pc2（古い受け口）はこの PC の覚え");
        let (g, hidden) = build_with(&m, manual(), &pcs(), &|x| st.list_shows(&m, x));
        assert_eq!((ids(&g[0]), hidden), (vec!["a"], 1), "ピン留めした止まっている会話は出る・していない b は隠れる");
    }

    #[test]
    fn manual_is_a_new_key_and_the_work_folder_split_keeps_its_own() {
        assert_eq!((ListGroup::Manual.key(), ListGroup::Project.key()), ("manual", "project"), "保存済みの選びの意味を変えない");
        assert_eq!(ListGroup::from_key("manual"), ListGroup::Manual);
        assert_eq!(ListGroup::from_key("project"), ListGroup::Project);
        assert_eq!(ListGroup::Manual.label(), "プロジェクト別");
        assert_eq!(ListGroup::ALL.last(), Some(&ListGroup::Manual), "今の分け方の後ろ");
        assert!(ListGroup::Manual.needs_proj() && !ListGroup::Manual.needs_meta() && !ListGroup::Project.needs_proj());
    }

    #[test]
    fn manual_groups_follow_the_receivers_order_show_empty_projects_and_put_unclassified_last() {
        let m = manual_model(
            vec![
                s("a", "pc1", AiKind::Claude, Done, 10 * MIN),
                s("b", "pc1", AiKind::Codex, Waiting, 20 * MIN),
                s("c", "pc1", AiKind::Claude, Done, 30 * MIN),
                s("d", "pc1", AiKind::Claude, Done, MIN),
            ],
            // サーバーの並び＝むす日 → Koto → つむぎ（空）
            vec![("pc1", pp(&[("p1", "むす日"), ("p2", "Koto"), ("p3", "つむぎ")], &[("a", "p2"), ("b", "p1"), ("c", "p2")], true))],
        );
        let g = build(&m, manual(), &pcs());
        // 要対応の群を先にする並べ替えは使わない（b が入力待ちでも、むす日はサーバーの並びのまま）・空のつむぎも出す・未分類は最後
        assert_eq!(names(&g), ["むす日(1)", "Koto(2)", "つむぎ(0)", "未分類(1)"]);
        assert_eq!(g.iter().map(|x| x.key.as_str()).collect::<Vec<_>>(), ["mp:p1", "mp:p2", "mp:p3", "mp:-"]);
        assert_eq!(ids(&g[1]), ["a", "c"], "群の中は今の並べる順（最近動いた順）");
        assert_eq!(ids(&g[3]), ["d"]);
        assert!(g[3].proj.as_ref().is_some_and(|p| p.unclassified && p.members.is_empty()));
        assert_eq!(g[1].proj.as_ref().map(|p| p.members.clone()), Some(vec![ProjMember { pc_id: "pc1".into(), id: "p2".into(), live: true }]));
        assert!(g.iter().all(|x| !x.dim), "つながっている PC の群は薄くしない");
        // 並べる順を替えても、群の並びはサーバーの並びのまま
        let by_name = build(&m, view(ListGroup::Manual, ListSort::Name), &pcs());
        assert_eq!(names(&by_name), ["むす日(1)", "Koto(2)", "つむぎ(0)", "未分類(1)"]);
    }

    #[test]
    fn manual_puts_a_conversation_whose_project_is_gone_or_unknown_in_unclassified() {
        let m = manual_model(
            vec![s("a", "pc1", AiKind::Claude, Done, MIN), s("b", "pc1", AiKind::Claude, Done, 2 * MIN), s("c", "pc1", AiKind::Claude, Done, 3 * MIN)],
            vec![("pc1", pp(&[("p1", "Koto")], &[("a", "p1"), ("b", "ghost")], true))],
        );
        let g = build(&m, manual(), &pcs());
        assert_eq!(names(&g), ["Koto(1)", "未分類(2)"], "指す先の無い割り当ては未分類");
        assert_eq!(ids(&g[1]), ["b", "c"]);
        // プロジェクトが 1 つも無く会話だけ＝未分類だけ（会話の置き場として）・会話も無ければ何も出さない
        let only = manual_model(vec![s("a", "pc1", AiKind::Claude, Done, MIN)], vec![("pc1", pp(&[], &[], true))]);
        assert_eq!(names(&build(&only, manual(), &pcs())), ["未分類(1)"]);
        let none = manual_model(vec![], vec![("pc1", pp(&[], &[], true))]);
        assert!(build(&none, manual(), &pcs()).is_empty());
    }

    #[test]
    fn manual_merges_the_same_name_across_pcs_and_takes_the_first_pcs_position() {
        let m = manual_model(
            vec![
                s("a", "pc1", AiKind::Claude, Done, 10 * MIN),
                s("b", "pc2", AiKind::Claude, Done, 20 * MIN),
                s("c", "pc2", AiKind::Claude, Done, 30 * MIN),
                s("d", "pc2", AiKind::Claude, Done, 40 * MIN),
            ],
            vec![
                ("pc1", pp(&[("a1", "Koto"), ("a2", "つむぎ")], &[("a", "a1")], true)),
                // pc2 は「むす日」が先・「 KOTO 」（大文字小文字・前後の空白は区別しない）は pc1 の群へ
                ("pc2", pp(&[("b1", "むす日"), ("b2", "KOTO")], &[("b", "b2"), ("c", "b1"), ("d", "b2")], true)),
            ],
        );
        let g = build(&m, manual(), &pcs());
        // 群の位置は設定の PC の並び（pc1 → pc2）で最初の PC の順: Koto・つむぎ（pc1）→ むす日（pc2 だけ）
        assert_eq!(names(&g), ["Koto(3)", "つむぎ(0)", "むす日(1)", "未分類(0)"]);
        assert_eq!(ids(&g[0]), ["a", "b", "d"]);
        assert_eq!(g[0].key, "mp:a1", "群の鍵は最初の PC の番号");
        assert_eq!(
            g[0].proj.as_ref().map(|p| p.members.iter().map(|m| (m.pc_id.as_str(), m.id.as_str())).collect::<Vec<_>>()),
            Some(vec![("pc1", "a1"), ("pc2", "b2")]),
            "名前を持つ PC ごとの番号（名前の変更・削除・並べ替えを送る先）"
        );
        assert_eq!(g[0].hint.as_deref(), Some("PC 1・PC 2"), "2 台以上がプロジェクトを持つ時は、乗せた時にどの PC の物かを出す");
        assert_eq!(g[2].hint.as_deref(), Some("PC 2"));
        // 設定の PC の並びを替えれば、まとめた群の位置も替わる
        let mut p = pcs();
        p.swap(0, 1);
        assert_eq!(names(&build(&m, manual(), &p)), ["むす日(1)", "KOTO(3)", "つむぎ(0)", "未分類(0)"], "最初の PC（pc2）の名前と順");
    }

    #[test]
    fn manual_treats_a_pc_without_projects_as_unclassified_and_dims_a_group_only_a_down_pc_holds() {
        let m = manual_model(
            vec![s("a", "pc1", AiKind::Claude, Done, MIN), s("old", "pc2", AiKind::Claude, Done, 2 * MIN), s("z", "pc3", AiKind::Claude, Done, 3 * MIN)],
            // pc2 は古いサーバー（プロジェクトを持たない）・pc3 は落ちている（最後に受けた物を残す）
            vec![("pc1", pp(&[("a1", "Koto")], &[("a", "a1")], true)), ("pc3", pp(&[("c1", "むす日")], &[("z", "c1")], false))],
        );
        let g = build(&m, manual(), &pcs());
        assert_eq!(names(&g), ["Koto(1)", "むす日(1)", "未分類(1)"]);
        assert_eq!(ids(&g[2]), ["old"], "古い受け口の会話は未分類");
        assert_eq!(g.iter().map(|x| x.dim).collect::<Vec<_>>(), [false, true, false], "つながっていない PC だけが持つ群は薄く");
        // サーバーが proj を言う PC が 1 台も無い間は、選んでいても状態の分け方で見せる
        let none = model(vec![s("a", "pc1", AiKind::Claude, Done, MIN)], false);
        assert_eq!(names(&build(&none, manual(), &pcs())), ["済み(1)"]);
        assert_eq!(ListView { group: ListGroup::Manual, ..manual() }.effective_with(true, false).group, ListGroup::State);
        assert_eq!(ListView { group: ListGroup::Manual, ..manual() }.effective_with(false, true).group, ListGroup::Manual, "素性（smeta）は要らない");
    }

    #[test]
    fn the_move_targets_list_the_merged_projects_and_say_where_a_conversation_is_now() {
        let m = manual_model(
            vec![s("a", "pc1", AiKind::Claude, Done, MIN), s("b", "pc2", AiKind::Claude, Done, 2 * MIN), s("c", "pc2", AiKind::Claude, Done, 3 * MIN)],
            vec![("pc1", pp(&[("a1", "Koto")], &[("a", "a1")], true)), ("pc2", pp(&[("b1", "むす日"), ("b2", " koto")], &[("b", "b2")], true))],
        );
        let t = project_targets(&m, &pcs());
        assert_eq!(t.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), ["Koto", "むす日"], "同じ名前は 1 つ・最初の PC の順");
        assert_eq!((t[0].id_on("pc1"), t[0].id_on("pc2"), t[0].id_on("pc3")), (Some("a1"), Some("b2"), None), "PC ごとの番号（無い PC は moveto）");
        assert_eq!((t[1].id_on("pc1"), t[1].id_on("pc2")), (None, Some("b1")));
        // 今入っている所（別の PC の同じ名前の群も同じ）・入っていない会話は None
        let sessions = &m.sessions;
        assert_eq!(current_target(&m, &t, &sessions[0]).map(|x| x.name.as_str()), Some("Koto"));
        assert_eq!(current_target(&m, &t, &sessions[1]).map(|x| x.name.as_str()), Some("Koto"), "pc2 の ' koto' は pc1 の Koto と同じ群");
        assert!(current_target(&m, &t, &sessions[2]).is_none());
        assert!(project_targets(&model(vec![], false), &pcs()).is_empty());
    }

    #[test]
    fn manual_keeps_the_star_group_as_it_is_and_counts_without_stars() {
        let mut a = s("a", "pc1", AiKind::Claude, Done, MIN);
        a.starred = true;
        let mut w = s("w", "pc1", AiKind::Claude, Waiting, 2 * MIN);
        w.starred = true; // 要対応は星の群へ移さない
        let m = manual_model(vec![a, w, s("c", "pc1", AiKind::Claude, Done, 3 * MIN)], vec![("pc1", pp(&[("p1", "Koto")], &[("a", "p1"), ("w", "p1"), ("c", "p1")], true))]);
        let g = build(&m, manual(), &pcs());
        assert_eq!(names(&g), ["★ 星(1)", "Koto(2)", "未分類(0)"], "星の会話は星の群にだけ出る・見出しの数は星を除いた数");
        assert_eq!(ids(&g[0]), ["a"]);
        assert_eq!(ids(&g[1]), ["w", "c"]);
        // 星を一番上に入れていなければ、星の会話もプロジェクトの中
        let off = build(&m, ListView { stars_first: false, ..manual() }, &pcs());
        assert_eq!(names(&off), ["Koto(3)", "未分類(0)"]);
    }

    #[test]
    fn manual_groups_are_not_forced_open_and_use_the_mp_prefix_not_the_work_folder_one() {
        let m = manual_model(vec![s("a", "pc1", AiKind::Claude, Waiting, MIN)], vec![("pc1", pp(&[("p1", "Koto")], &[("a", "p1")], true))]);
        let g = build(&m, manual(), &pcs());
        assert!(g.iter().all(|x| x.collapsible() && x.key.starts_with("mp:")), "要対応の会話が入っていても、群は畳める（要対応の群は状態の分け方だけ）");
        let folder = build(&m, view(ListGroup::Project, ListSort::Recent), &pcs());
        assert!(folder.iter().all(|x| !x.key.starts_with("mp:")), "作業フォルダ別の群の鍵は今のまま（proj:）");
    }

    // ---------------------------------------------------------------- オフライン（動いていない会話）を隠す

    fn offline(mut x: Session) -> Session {
        x.online = false;
        x
    }

    /// `ui` と同じ決め（隠す・ピン留めと開いている会話は残す）で作る。
    fn visible<'a>(m: &'a Model, v: ListView, show_offline: bool, pinned: &[&str], open: Option<&str>) -> (Vec<Group<'a>>, usize) {
        build_with(m, v, &pcs(), &|s| shown(s, show_offline, pinned.contains(&s.id.as_str()), open == Some(s.id.as_str())))
    }

    #[test]
    fn shown_hides_only_offline_ones_unless_pinned_open_or_the_toggle_is_on() {
        let on = s("on", "pc1", AiKind::Claude, Done, MIN);
        let off = offline(s("off", "pc1", AiKind::Claude, Done, MIN));
        assert!(shown(&on, false, false, false));
        assert!(!shown(&off, false, false, false));
        assert!(shown(&off, false, true, false), "ピン留めは出す");
        assert!(shown(&off, false, false, true), "今開いている会話は出す");
        assert!(shown(&off, true, false, false), "「オフラインを表示」");
    }

    #[test]
    fn offline_ones_are_hidden_even_when_urgent_or_starred_and_the_counts_leave_them_out() {
        let mut m = sample(); // a 済み・b 入力待ち・c 作業中・d 済み・e 失敗・f 止めた
        for i in [0, 1, 4, 5] {
            m.sessions[i] = offline(m.sessions[i].clone());
        }
        m.sessions[1].starred = true; // 要対応＋星＋オフライン
        m.sessions[0].starred = true;
        let (g, hidden) = visible(&m, view(ListGroup::State, ListSort::Recent), false, &[], None);
        assert_eq!(names(&g), ["作業中(1)", "済み(1)"], "要対応（b・e）も星（a・b）も、動いていなければ隠す・空の群は出さない");
        assert_eq!(hidden, 4);
        // 表示に切り替えると、全部出て件数は 0
        let (g, hidden) = visible(&m, view(ListGroup::State, ListSort::Recent), true, &[], None);
        assert_eq!((names(&g), hidden), (vec!["★ 星(1)".to_owned(), "要対応(2)".into(), "作業中(1)".into(), "済み(2)".into()], 0));
    }

    #[test]
    fn the_same_rule_holds_for_every_kind_of_conversation_and_every_grouping() {
        // r・l の組み合わせは bridge 側で online になる。ここでは「online が偽なら、種類・分け方によらず隠れる」
        let kinds = [AiKind::Claude, AiKind::Codex, AiKind::Antigravity, AiKind::Other("ACP".into()), AiKind::Other("Orca".into())];
        let sessions: Vec<Session> = kinds.iter().enumerate().map(|(i, k)| offline(s(&format!("x{i}"), "pc1", k.clone(), Waiting, MIN))).collect();
        let m = model(sessions, true);
        for g in ListGroup::ALL {
            let (out, hidden) = visible(&m, view(g, ListSort::Recent), false, &[], None);
            assert!(out.iter().all(|x| x.rows.is_empty()), "{g:?}: {:?}", names(&out));
            assert_eq!(hidden, 5, "{g:?}");
        }
    }

    #[test]
    fn pinned_and_open_conversations_stay_even_when_offline() {
        let m = model(vec![offline(s("p", "pc1", AiKind::Claude, Done, MIN)), offline(s("o", "pc1", AiKind::Claude, Done, 2 * MIN)), offline(s("z", "pc1", AiKind::Claude, Done, 3 * MIN)), s("n", "pc1", AiKind::Claude, Done, 4 * MIN)], false);
        let (g, hidden) = visible(&m, view(ListGroup::State, ListSort::Recent), false, &["p"], Some("o"));
        assert_eq!(names(&g), ["済み(3)"]);
        assert_eq!((ids(&g[0]), hidden), (vec!["p", "o", "n"], 1), "並びは今の並べる順のまま（ピンの群は足さない）");
    }

    #[test]
    fn manual_hides_offline_rows_but_keeps_empty_project_headings_and_counts_without_the_hidden() {
        let m = manual_model(
            vec![s("a", "pc1", AiKind::Claude, Done, MIN), offline(s("b", "pc1", AiKind::Claude, Done, 2 * MIN)), offline(s("c", "pc1", AiKind::Claude, Done, 3 * MIN)), offline(s("d", "pc1", AiKind::Claude, Done, 4 * MIN))],
            vec![("pc1", pp(&[("p1", "Koto"), ("p2", "つむぎ")], &[("a", "p1"), ("b", "p1"), ("c", "p2")], true))],
        );
        let (g, hidden) = visible(&m, manual(), false, &[], None);
        // つむぎは中の会話（c）が全部隠れて空になっても見出しは出す・未分類（d が隠れて 0 件）も落とし先として残す
        assert_eq!(names(&g), ["Koto(1)", "つむぎ(0)", "未分類(0)"]);
        assert_eq!(hidden, 3);
        let (g, _) = visible(&m, manual(), false, &["c"], None);
        assert_eq!(names(&g), ["Koto(1)", "つむぎ(1)", "未分類(0)"], "ピン留めはプロジェクトの中に出る");
    }

    #[test]
    fn a_down_pcs_group_stays_and_two_pcs_hide_the_same_way() {
        let m = model(
            vec![s("a", "pc1", AiKind::Claude, Done, MIN), offline(s("b", "pc2", AiKind::Claude, Done, MIN)), offline(s("c", "pc3", AiKind::Claude, Done, MIN))],
            false,
        );
        let (g, hidden) = visible(&m, view(ListGroup::Pc, ListSort::Recent), false, &[], None);
        assert_eq!(names(&g), ["PC 1(1)", "PC 3(0)"], "つながっていない PC の群は残す・つながっている PC の空の群は出さない");
        assert_eq!(hidden, 2);
    }

    #[test]
    fn starred_conversations_form_the_first_group_in_every_grouping_when_on() {
        let mut m = sample();
        m.sessions[0].starred = true; // a（済み・2 時間前）
        m.sessions[5].starred = true; // f（止めた・10 日前）
        for g in ListGroup::ALL {
            let v = ListView { group: g, sort: ListSort::Recent, stars_first: true };
            let out = build(&m, v, &pcs());
            assert_eq!(out[0].key, "star", "{g:?}");
            assert_eq!((out[0].name.as_str(), ids(&out[0])), ("★ 星", vec!["a", "f"]), "{g:?}");
            assert!(out[1..].iter().all(|x| x.rows.iter().all(|r| !r.starred)), "星の会話は他の群に出ない: {g:?}");
        }
        // 切れば、星も普通の群の中
        let off = build(&m, ListView { group: ListGroup::State, sort: ListSort::Recent, stars_first: false }, &pcs());
        assert_eq!(names(&off), ["要対応(2)", "作業中(1)", "済み(3)"]);
    }

    // ---------------------------------------------------------------- アーカイブ（サーバー・caps `arch`）

    /// アーカイブ 1 本（PC・会話の id・元のプロジェクト名・アーカイブした時刻の何ミリ秒前・サーバーが言った名前）。
    fn ar(pc: &str, lid: &str, proj: Option<&str>, ago_ms: i64, title: Option<&str>) -> (String, ArchItem) {
        (pc.to_owned(), ArchItem { lid: lid.into(), proj: proj.map(String::from), at: NOON - ago_ms, title: title.map(String::from) })
    }

    /// `items` を PC ごとに分けて `Model::archive` に入れる（つながっている）。
    fn with_archive(mut m: Model, items: Vec<(String, ArchItem)>) -> Model {
        let mut by_pc: std::collections::BTreeMap<String, Vec<ArchItem>> = Default::default();
        for (pc, it) in items {
            by_pc.entry(pc).or_default().push(it);
        }
        m.archive = by_pc.into_iter().map(|(pc, v)| (pc, PcArchive::new(v, true))).collect();
        m
    }

    fn arch_names(sec: &ArchSection<'_>) -> Vec<String> {
        sec.subs.iter().map(|s| format!("{}({})", s.name.as_deref().unwrap_or("-"), s.rows.len())).collect()
    }

    #[test]
    fn archived_conversations_leave_the_groups_even_when_pinned_and_do_not_count_as_offline() {
        // a 動いている・b 動いている＋アーカイブ・c オフライン・d オフライン＋アーカイブ・e 動いている＋アーカイブ＋ピン留め
        let m = with_archive(
            model(
                vec![
                    s("a", "pc1", AiKind::Claude, Done, MIN),
                    s("b", "pc1", AiKind::Claude, Done, 2 * MIN),
                    offline(s("c", "pc1", AiKind::Claude, Done, 3 * MIN)),
                    offline(s("d", "pc1", AiKind::Claude, Done, 4 * MIN)),
                    s("e", "pc1", AiKind::Claude, Done, 5 * MIN),
                ],
                false,
            ),
            vec![ar("pc1", "b", None, MIN, None), ar("pc1", "d", None, MIN, None), ar("pc1", "e", None, MIN, None)],
        );
        let mut st = crate::ui::UiState::new(None);
        st.toggle_pin("pc1", "e", m.now_ms);
        assert!(st.is_pinned("pc1", "e"));
        let (g, hidden) = build_with(&m, view(ListGroup::State, ListSort::Recent), &pcs(), &|x| st.list_shows(&m, x));
        assert_eq!((names(&g), ids(&g[0])), (vec!["済み(1)".to_owned()], vec!["a"]), "アーカイブした会話は、ピン留めしていても一覧に出ない");
        assert_eq!(hidden, 1, "「N 件のオフラインを非表示」にはアーカイブを数えない（c だけ）");
        // 「オフラインを表示」を入れても、アーカイブは出ない
        st.list_show_offline = true;
        let (g, hidden) = build_with(&m, view(ListGroup::State, ListSort::Recent), &pcs(), &|x| st.list_shows(&m, x));
        assert_eq!((ids(&g[0]), hidden), (vec!["a", "c"], 0));
        // 今開いている会話は、開いている間は出し、離れたら隠れる（ピンは残る＝戻すと出る）
        st.select("b".into());
        let (g, _) = build_with(&m, view(ListGroup::State, ListSort::Recent), &pcs(), &|x| st.list_shows(&m, x));
        assert_eq!(ids(&g[0]), ["a", "b", "c"]);
        st.select("a".into());
        let (g, _) = build_with(&m, view(ListGroup::State, ListSort::Recent), &pcs(), &|x| st.list_shows(&m, x));
        assert_eq!(ids(&g[0]), ["a", "c"]);
        assert!(st.is_pinned("pc1", "e"), "ピンは残る");
        // 同じ id でも別の PC の会話は隠さない（アーカイブは PC ごと）
        let two = with_archive(model(vec![s("b", "pc1", AiKind::Claude, Done, MIN), s("b", "pc2", AiKind::Claude, Done, MIN)], false), vec![ar("pc2", "b", None, MIN, None)]);
        assert_eq!(two.sessions.iter().filter(|x| two.is_archived(x)).map(|x| x.pc_id.as_str()).collect::<Vec<_>>(), ["pc2"]);
    }

    #[test]
    fn archived_conversations_are_not_counted_or_walked_to_as_urgent() {
        let m = with_archive(
            model(vec![s("w1", "pc1", AiKind::Claude, Waiting, MIN), s("w2", "pc1", AiKind::Claude, Waiting, 2 * MIN), s("f1", "pc1", AiKind::Claude, Failed, 3 * MIN)], false),
            vec![ar("pc1", "w1", None, MIN, None), ar("pc1", "f1", None, MIN, None)],
        );
        let st = crate::ui::UiState::new(None);
        let keep = |x: &Session| st.list_shows(&m, x);
        assert_eq!(crate::ui::list::urgent_count(&m, &keep), 1, "要対応 N にアーカイブを数えない");
        assert_eq!(crate::ui::list::next_urgent(&m, None, &keep), Some("w2"), "次の要対応にアーカイブへ飛ばない");
        assert_eq!(crate::ui::list::next_urgent(&m, Some("w2"), &keep), Some("w2"));
    }

    #[test]
    fn the_archive_section_groups_by_the_original_project_newest_first_and_names_conversations_not_in_the_list() {
        let m = with_archive(
            model(vec![s("a", "pc1", AiKind::Claude, Done, MIN), s("b", "pc1", AiKind::Codex, Done, MIN), s("x", "pc2", AiKind::Claude, Done, MIN)], false),
            vec![
                ar("pc1", "a", Some("Koto"), 10 * MIN, None),
                ar("pc1", "gone1", Some("Koto"), 5 * MIN, Some("消えた会話")), // 一覧に無い・サーバーが名前を言った
                ar("pc1", "gone2", None, 30 * MIN, None),                       // 一覧に無い・名前も元のプロジェクトも無い
                ar("pc2", "x", Some(" koto "), 20 * MIN, None),                // 別の PC の同じ名前（大文字小文字・前後の空白を区別しない）
                ar("pc2", "y", Some("むす日"), 1 * MIN, Some("むす日の会話")),
            ],
        );
        let sec = archive_section(&m, &pcs(), &|_| false);
        // 小見出しは一番新しくアーカイブした物の順（むす日 1 分前 → Koto 5 分前 → プロジェクトなし 30 分前）
        assert_eq!(arch_names(&sec), ["むす日(1)", "Koto(3)", "-(1)"]);
        assert_eq!(sec.count, 5);
        let koto = &sec.subs[1];
        assert_eq!(koto.rows.iter().map(|r| r.lid.as_str()).collect::<Vec<_>>(), ["gone1", "a", "x"], "会話も新しくアーカイブした順");
        assert_eq!(koto.rows.iter().map(|r| r.title.as_str()).collect::<Vec<_>>(), ["消えた会話", "a", "x"], "一覧にある会話はその題・無ければ受け口が言った名前");
        assert!(koto.rows[0].session.is_none() && koto.rows[1].session.is_some());
        assert_eq!(koto.restore, vec![("pc1".to_owned(), true), ("pc2".to_owned(), true)], "まとめて戻す先は、その名前の会話を持つ PC（設定の並び）");
        assert!(sec.several_pcs);
        assert_eq!(sec.subs[2].rows[0].title, "会話 gone2", "名前の無い会話は会話の番号の頭");
        assert_eq!(sec.subs[2].name, None);
        // オフラインを隠す選びは効かない（アーカイブの群は全部出る）・今開いている等で本線に出ている会話はこの群に出さない
        let sec = archive_section(&m, &pcs(), &|x| x.id == "a");
        assert_eq!(sec.count, 4);
        assert!(sec.subs.iter().flat_map(|s| &s.rows).all(|r| r.lid != "a"));
        // サーバーが arch を言う PC が無い・アーカイブが無い
        assert!(archive_section(&model(vec![], false), &pcs(), &|_| false).subs.is_empty());
    }

    #[test]
    fn a_pc_that_is_down_keeps_its_rows_and_the_restore_target_says_it_is_not_live() {
        let mut m = with_archive(model(vec![], false), vec![ar("pc1", "g1", Some("Koto"), MIN, None), ar("pc2", "g2", Some("Koto"), 2 * MIN, None)]);
        m.archive.get_mut("pc2").unwrap().live = false;
        let sec = archive_section(&m, &pcs(), &|_| false);
        assert_eq!(sec.subs[0].restore, vec![("pc1".to_owned(), true), ("pc2".to_owned(), false)]);
        assert_eq!(sec.count, 2, "落ちている PC の分も出す");
    }

    #[test]
    fn the_menu_state_hides_for_an_old_receiver_and_is_gray_when_not_live_or_blocked() {
        let mut m = with_archive(model(vec![s("a", "pc1", AiKind::Claude, Done, MIN), s("b", "pc2", AiKind::Claude, Done, MIN)], false), vec![ar("pc1", "z", None, MIN, None)]);
        assert_eq!(m.arch_menu(&m.sessions[0]), ArchMenu::Ok);
        assert_eq!(m.arch_menu(&m.sessions[1]), ArchMenu::Hidden, "arch を言わない PC の会話には出さない");
        m.archive.get_mut("pc1").unwrap().blocked.insert("a".into());
        assert!(matches!(m.arch_menu(&m.sessions[0]), ArchMenu::Gray(w) if w.contains("アーカイブできません")), "can に arch が無い札は灰色");
        m.archive.get_mut("pc1").unwrap().live = false;
        assert_eq!(m.arch_menu(&m.sessions[0]), ArchMenu::Gray(arch_not_live()));
        assert!(!model(vec![], false).arch_usable());
    }

    #[test]
    fn the_project_conversation_count_includes_hidden_conversations() {
        let m = manual_model(
            vec![s("a", "pc1", AiKind::Claude, Done, MIN), offline(s("b", "pc1", AiKind::Claude, Done, 2 * MIN)), s("c", "pc1", AiKind::Claude, Done, 3 * MIN)],
            vec![("pc1", pp(&[("p1", "Koto"), ("p2", "つむぎ")], &[("a", "p1"), ("b", "p1"), ("c", "p2")], true))],
        );
        assert_eq!((m.project_conv_count("pc1", "p1"), m.project_conv_count("pc1", "p2"), m.project_conv_count("pc1", "none"), m.project_conv_count("pcX", "p1")), (2, 1, 0, 0), "オフラインで隠れている会話も数える");
    }
}
