//! 会話の流れの組み立て（描かずに決める部分）: 続いた道具を「道具 N 件」の1行にまとめる・塊と塊の間の空き・番の終わりの「変更 N 件 +12 −1」・実行中の道具。
//! サーバーの塊（`model::Block`）は1本ずつだが、画面はその上に「行」を作る。ここは入出力なし（試験できる）。
//!
//! - 道具の連なり（`Tool` が続く間・差分のカードは透明＝連なりを切らない）が2つ以上なら、先頭の塊が `Slot::Group`（全部の番号を持つ）・残りは `Slot::Hidden`。
//! - 差分のカード（`DiffCard`）は番の終わりの見出しに替わる＝流れには描かない（`Slot::Hidden`）。
//! - 空き: 自分の発言の前後・AI の文と文の間は 12pt（`GAP_SPEECH`）・それ以外（同じ番の中の道具・カード）は 5pt（`GAP_INNER`）。
//! - 番＝自分の発言（`User`・`Sending`）から次の自分の発言の手前まで。番の中の `Edit`・`MultiEdit`・`Write` のうち、サーバーが差分の行を送った物だけを数える
//!   （同じファイルは1件・差分が無い物は数えない）。数えられる物が無い時だけ、差分のカードの数を足す。見出しは、その番の最後の AI の文の下（文が無ければ最後の行の下）。

use crate::model::{Block, BlockKind};

/// 発言と発言の間（自分の発言の前後・AI の文と文）の空き（点）。
pub const GAP_SPEECH: f32 = 12.0;
/// 同じ番の中（道具・カードなど）の空き（点）。
pub const GAP_INNER: f32 = 5.0;

/// 塊1つの、流れの中の扱い。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Slot {
    /// 普通に1行（1つの塊）。道具が1つだけの時もこれ。
    Row,
    /// 道具の連なりの先頭。連なり全部の塊の番号（先頭を含む・時間順）。
    Group(Vec<usize>),
    /// 描かない（連なりの2つ目以降・差分のカード）。
    Hidden,
}

/// 番の終わりの見出し「変更 N 件 +12 −1」の数。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    pub files: u32,
    pub added: u32,
    pub removed: u32,
}

/// 会話の流れの組み立ての結果（塊と同じ並び・同じ長さ）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Flow {
    pub slots: Vec<Slot>,
    /// 塊の下の空き（点）。描かない塊は 0。
    pub gap: Vec<f32>,
    /// 番の終わりの見出しを、この塊の下に出す。
    pub changes: Vec<Option<Changes>>,
    /// 実行中に見える道具の塊の番号（会話が作業中で、最後の塊が道具の時だけ）。サーバーは道具の結果を送らない＝「そう見える」という推測。
    pub running: Option<usize>,
}

/// 答えを待っているカード（許可・質問・計画の承認・返事のボタン）か。流れには描かず、入力欄のすぐ上に固定して出す（`cards::pinned`）。
/// 答えた後の物は流れに残る（許可・質問は1行の領収・計画と返事のボタンは答え済みのカード）。
pub fn is_pending_card(k: &BlockKind) -> bool {
    match k {
        BlockKind::Permission(c) => c.answer.is_none(),
        BlockKind::Ask(c) => c.answers.is_none(),
        BlockKind::Plan(c) => c.answer.is_none(),
        BlockKind::Reply(c) => c.sent.is_none(),
        _ => false,
    }
}

/// 自分の発言か。
pub fn is_user(k: &BlockKind) -> bool {
    matches!(k, BlockKind::User(_) | BlockKind::Sending { .. } | BlockKind::Held(_))
}

/// 差分を出す道具か（サーバーが差分の行を送る物）。
pub fn is_diff_tool(name: &str) -> bool {
    matches!(name, "Edit" | "MultiEdit" | "Write")
}

/// 道具の本文（サーバーの差分の行）から、足した行・消した行の数。差分を出す道具でない・差分の行が無い（サーバーが送らなかった）時は None。
pub fn diff_counts(name: &str, body: &str) -> Option<(u32, u32)> {
    if !is_diff_tool(name) {
        return None;
    }
    let (mut added, mut removed) = (0, 0);
    for line in body.lines() {
        match line.chars().next() {
            Some('+') => added += 1,
            Some('-') => removed += 1,
            _ => {}
        }
    }
    (added + removed > 0).then_some((added, removed))
}

/// 塊と塊の間の空き。自分の発言の前後と AI の文と文の間は広く・同じ番の中（道具・カード）は狭く。
fn gap_between(a: &BlockKind, b: &BlockKind) -> f32 {
    if is_user(a) || is_user(b) || (matches!(a, BlockKind::Assistant(_)) && matches!(b, BlockKind::Assistant(_))) { GAP_SPEECH } else { GAP_INNER }
}

/// 会話の流れを組み立てる。`working` は会話が作業中か（実行中の印を出すか）。
pub fn plan(blocks: &[Block], working: bool) -> Flow {
    let n = blocks.len();
    let mut slots = vec![Slot::Row; n];

    // 道具の連なり（差分のカードは透明）
    let mut i = 0;
    while i < n {
        match &blocks[i].kind {
            BlockKind::DiffCard { .. } => {
                slots[i] = Slot::Hidden;
                i += 1;
            }
            // 答えを待っているカードは入力欄の上に固定して出す＝流れには描かない（道具の連なりは、ここで切れる）
            k if is_pending_card(k) => {
                slots[i] = Slot::Hidden;
                i += 1;
            }
            BlockKind::Tool { .. } => {
                let mut tools = vec![i];
                let mut j = i + 1;
                while j < n {
                    match &blocks[j].kind {
                        BlockKind::Tool { .. } => tools.push(j),
                        BlockKind::DiffCard { .. } => {}
                        _ => break,
                    }
                    j += 1;
                }
                for k in i..j {
                    if matches!(blocks[k].kind, BlockKind::DiffCard { .. }) {
                        slots[k] = Slot::Hidden;
                    }
                }
                if tools.len() >= 2 {
                    for &t in &tools[1..] {
                        slots[t] = Slot::Hidden;
                    }
                    slots[i] = Slot::Group(tools);
                }
                i = j;
            }
            _ => i += 1,
        }
    }

    // 空き（描く塊の下・次に描く塊との間。いちばん最後は発言と同じ広さ＝入力欄との間）
    let mut gap = vec![0.0; n];
    let mut next_visible = vec![None; n];
    let mut next = None;
    for k in (0..n).rev() {
        next_visible[k] = next;
        if slots[k] != Slot::Hidden {
            next = Some(k);
        }
    }
    for k in 0..n {
        if slots[k] == Slot::Hidden {
            continue;
        }
        gap[k] = match next_visible[k] {
            Some(j) => gap_between(&blocks[k].kind, &blocks[j].kind),
            None => GAP_SPEECH,
        };
    }

    // 番の終わりの見出し
    let mut changes = vec![None; n];
    let mut start = 0;
    for k in 0..=n {
        if k < n && (k == start || !is_user(&blocks[k].kind)) {
            continue;
        }
        if start < k {
            if let Some(c) = turn_changes(&blocks[start..k]) {
                let owner = (start..k).rev().find(|&x| matches!(blocks[x].kind, BlockKind::Assistant(_))).or_else(|| (start..k).rev().find(|&x| slots[x] != Slot::Hidden));
                if let Some(o) = owner {
                    changes[o] = Some(c);
                }
            }
        }
        start = k;
    }

    // 実行中（最後の道具・差分のカードを除いた最後の塊が道具で、会話が作業中の間だけ）
    let running = if working { (0..n).rev().find(|&k| !matches!(blocks[k].kind, BlockKind::DiffCard { .. })).filter(|&k| matches!(blocks[k].kind, BlockKind::Tool { .. })) } else { None };

    Flow { slots, gap, changes, running }
}

/// 1つの番（自分の発言から次の手前まで）で触れたファイルと行の数。数えられる物が無ければ None。
fn turn_changes(turn: &[Block]) -> Option<Changes> {
    let mut paths: Vec<&str> = Vec::new();
    let (mut added, mut removed) = (0, 0);
    for b in turn {
        if let BlockKind::Tool { name, summary, body } = &b.kind {
            if let Some((a, r)) = diff_counts(name, body) {
                added += a;
                removed += r;
                if !paths.contains(&summary.as_str()) {
                    paths.push(summary);
                }
            }
        }
    }
    if !paths.is_empty() {
        return Some(Changes { files: paths.len() as u32, added, removed });
    }
    // 差分の行を数えられる道具が無い時だけ、差分のカード（続いた直しごとの束）の数を足す
    let mut total = Changes::default();
    for b in turn {
        if let BlockKind::DiffCard { files, added, removed } = &b.kind {
            total.files += files;
            total.added += added;
            total.removed += removed;
        }
    }
    (total.files > 0).then_some(total)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{AskCard, PermAnswer, PermCard, PlanAnswer, PlanCard, ReplyButtons};

    fn b(seq: u64, kind: BlockKind) -> Block {
        Block { seq, ms: seq as i64 * 1000, kind }
    }
    fn user(seq: u64) -> Block {
        b(seq, BlockKind::User("依頼".into()))
    }
    fn ai(seq: u64) -> Block {
        b(seq, BlockKind::Assistant("返事".into()))
    }
    fn tool(seq: u64, name: &str, summary: &str, body: &str) -> Block {
        b(seq, BlockKind::Tool { name: name.into(), summary: summary.into(), body: body.into() })
    }
    fn read(seq: u64) -> Block {
        tool(seq, "Read", "a.rs", "1 fn")
    }
    fn edit(seq: u64, path: &str, body: &str) -> Block {
        tool(seq, "Edit", path, body)
    }

    #[test]
    fn two_or_more_tools_in_a_row_become_one_group_and_a_lone_tool_stays_a_row() {
        let blocks = [user(1), read(2), read(3), tool(4, "Grep", "x", ""), ai(5), read(6), ai(7)];
        let f = plan(&blocks, false);
        assert_eq!(f.slots[1], Slot::Group(vec![1, 2, 3]));
        assert_eq!((&f.slots[2], &f.slots[3]), (&Slot::Hidden, &Slot::Hidden));
        assert_eq!(f.slots[5], Slot::Row, "1つだけの道具は連なりにしない");
        assert_eq!((&f.slots[0], &f.slots[4], &f.slots[6]), (&Slot::Row, &Slot::Row, &Slot::Row));
    }

    #[test]
    fn a_diff_card_does_not_break_a_run_and_is_never_drawn() {
        let card = b(90, BlockKind::DiffCard { files: 1, added: 2, removed: 1 });
        let blocks = [read(1), edit(2, "a.rs", "-a\n+b"), card.clone(), read(3), ai(4), card];
        let f = plan(&blocks, false);
        assert_eq!(f.slots[0], Slot::Group(vec![0, 1, 3]));
        assert_eq!((&f.slots[1], &f.slots[2], &f.slots[3], &f.slots[5]), (&Slot::Hidden, &Slot::Hidden, &Slot::Hidden, &Slot::Hidden));
        assert_eq!(f.gap[2], 0.0);
        assert_eq!(f.gap[5], 0.0, "描かない塊に空きは無い");
    }

    #[test]
    fn a_thinking_line_or_a_card_between_tools_breaks_the_run() {
        let blocks = [read(1), b(2, BlockKind::Thinking("考え".into())), read(3), read(4)];
        let f = plan(&blocks, false);
        assert_eq!((&f.slots[0], &f.slots[1], &f.slots[2]), (&Slot::Row, &Slot::Row, &Slot::Group(vec![2, 3])));
    }

    #[test]
    fn gaps_are_16_around_speeches_and_between_ai_texts_and_8_inside_a_turn() {
        let blocks = [user(1), ai(2), read(3), read(4), ai(5), ai(6), user(7)];
        let f = plan(&blocks, false);
        // 自分の発言の次・AI の文と文・自分の発言の手前は 16
        assert_eq!(f.gap[0], GAP_SPEECH);
        assert_eq!(f.gap[4], GAP_SPEECH);
        assert_eq!(f.gap[5], GAP_SPEECH);
        // AI の文→道具・道具→AI の文は同じ番の中＝8（連なりの先頭の次の描く塊は AI の文）
        assert_eq!(f.gap[1], GAP_INNER);
        assert_eq!(f.gap[2], GAP_INNER);
        // いちばん最後は入力欄との間
        assert_eq!(f.gap[6], GAP_SPEECH);
    }

    #[test]
    fn the_changes_heading_counts_touched_files_once_and_skips_tools_without_a_diff() {
        let blocks = [
            user(1),
            ai(2),
            edit(3, "a.rs", " c\n-古い\n+新しい1\n+新しい2"),
            edit(4, "a.rs", "-x\n+y"),
            tool(5, "Write", "memo.md", "+# 題\n+本文\n⋯ 他 3 行"),
            tool(6, "Edit", "nodiff.rs", "nodiff.rs"),
            tool(7, "Read", "+まぎらわしい.rs", "+読むだけ"),
            ai(8),
        ];
        let f = plan(&blocks, false);
        // 触れたファイルは a.rs・memo.md の2件（差分の行が来ない Edit・読むだけの Read は数えない）・足した行 2+1+2・消した行 1+1
        assert_eq!(f.changes[7], Some(Changes { files: 2, added: 5, removed: 2 }));
        assert_eq!(f.changes.iter().filter(|c| c.is_some()).count(), 1, "見出しは番に1つ");
    }

    #[test]
    fn the_heading_sits_under_the_last_ai_text_of_each_turn() {
        let blocks = [user(1), edit(2, "a.rs", "+x"), ai(3), edit(4, "b.rs", "+y\n+z"), ai(5), user(6), ai(7), edit(8, "c.rs", "-k"), ai(9)];
        let f = plan(&blocks, false);
        assert_eq!(f.changes[4], Some(Changes { files: 2, added: 3, removed: 0 }), "AI の文が2つあっても、最後の文の下");
        assert_eq!(f.changes[2], None);
        assert_eq!(f.changes[8], Some(Changes { files: 1, added: 0, removed: 1 }), "次の番は別に数える");
    }

    #[test]
    fn a_turn_without_an_ai_text_puts_the_heading_under_its_last_drawn_row() {
        // 道具の連なりで終わる番: 連なりの先頭の行の下（連なりは1行にまとまる）
        let blocks = [user(1), edit(2, "a.rs", "+x"), edit(3, "b.rs", "+y")];
        let f = plan(&blocks, true);
        assert_eq!(f.slots[1], Slot::Group(vec![1, 2]));
        assert_eq!(f.changes[1], Some(Changes { files: 2, added: 2, removed: 0 }));
    }

    #[test]
    fn diff_cards_are_counted_only_when_no_tool_has_a_diff() {
        let card = |files, added, removed| b(100, BlockKind::DiffCard { files, added, removed });
        // サーバーの差分の行が来ない（見本のデータ）: 番の中の差分のカードを足す
        let f = plan(&[user(1), ai(2), card(2, 10, 3), card(1, 5, 1), user(3), ai(4)], false);
        assert_eq!(f.changes[1], Some(Changes { files: 3, added: 15, removed: 4 }));
        assert_eq!(f.changes[3], None);
        // 差分の行が数えられる時は、そちらだけ（カードと二重に数えない）
        let f = plan(&[user(1), edit(2, "a.rs", "+x"), card(1, 1, 0), ai(3)], false);
        assert_eq!(f.changes[3], Some(Changes { files: 1, added: 1, removed: 0 }));
    }

    #[test]
    fn running_is_only_the_last_tool_of_a_working_conversation() {
        let blocks = [user(1), read(2), read(3)];
        assert_eq!(plan(&blocks, true).running, Some(2));
        assert_eq!(plan(&blocks, false).running, None, "作業中でなければ出さない");
        assert_eq!(plan(&[user(1), read(2), ai(3)], true).running, None, "道具の後に文があれば終わっている");
        let card = b(9, BlockKind::DiffCard { files: 1, added: 1, removed: 0 });
        assert_eq!(plan(&[user(1), edit(2, "a", "+x"), card], true).running, Some(1), "差分のカードは数えない");
        assert_eq!(plan(&[], true).running, None);
    }

    #[test]
    fn diff_counts_reads_plus_and_minus_lines_of_diff_tools_only() {
        assert_eq!(diff_counts("Edit", " c\n-a\n+b\n+c"), Some((2, 1)));
        assert_eq!(diff_counts("Write", "+x"), Some((1, 0)));
        assert_eq!(diff_counts("MultiEdit", "-x"), Some((0, 1)));
        assert_eq!(diff_counts("Edit", "a.rs"), None);
        assert_eq!(diff_counts("Edit", ""), None);
        assert_eq!(diff_counts("Read", "+x"), None);
    }

    fn perm(seq: u64, answer: Option<PermAnswer>) -> Block {
        b(seq, BlockKind::Permission(PermCard { id: "p".into(), tool: "Bash".into(), detail: "ls".into(), session_allow_offered: false, answer }))
    }

    #[test]
    fn cards_waiting_for_an_answer_are_not_drawn_in_the_flow_but_answered_ones_stay_as_receipts() {
        let ask = |seq, answers| b(seq, BlockKind::Ask(AskCard { id: "a".into(), questions: vec![], answers }));
        let plan_card = |seq, answer| b(seq, BlockKind::Plan(PlanCard { id: "pl".into(), plan_md: "x".into(), answer }));
        let reply = |seq, sent| b(seq, BlockKind::Reply(ReplyButtons { id: "r".into(), question: String::new(), options: vec!["はい".into()], sent }));
        for pending in [perm(3, None), ask(3, None), plan_card(3, None), reply(3, None)] {
            assert!(is_pending_card(&pending.kind));
            let f = plan(&[user(1), ai(2), pending], true);
            assert_eq!((&f.slots[2], f.gap[2]), (&Slot::Hidden, 0.0), "答え待ちは流れに描かない");
            assert_eq!(f.gap[1], GAP_SPEECH, "最後に描く行の下は入力欄との間");
        }
        for answered in [
            perm(3, Some(PermAnswer::Allow)),
            ask(3, Some(vec![])),
            plan_card(3, Some(PlanAnswer::Approve)),
            reply(3, Some("はい".into())),
        ] {
            assert!(!is_pending_card(&answered.kind));
            let f = plan(&[user(1), ai(2), answered], false);
            assert_eq!(f.slots[2], Slot::Row, "答えた後は流れに残る（1行の領収・答え済みのカード）");
        }
        assert!(!is_pending_card(&BlockKind::Assistant("x".into())));
    }

    #[test]
    fn a_waiting_card_ends_a_run_of_tools_and_takes_no_space() {
        let blocks = [read(1), read(2), perm(3, None), read(4), read(5)];
        let f = plan(&blocks, false);
        assert_eq!((&f.slots[0], &f.slots[2], &f.slots[3]), (&Slot::Group(vec![0, 1]), &Slot::Hidden, &Slot::Group(vec![3, 4])), "{:?}", f.slots);
    }

    #[test]
    fn an_empty_conversation_has_an_empty_flow() {
        assert_eq!(plan(&[], false), Flow::default());
    }
}
