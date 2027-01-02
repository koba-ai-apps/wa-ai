//! 会話の流れの飛び先（目次）の読み・前／次の選び方・「次の未読へ」の行き先（描かずに決める部分・試験できる）。
//! スマホの `core/Jump.java` と同じ決め。
//!
//! - 飛び先は 2 種類: 利用者の発言（`Kind::User`・1 回の頼みの始め）と、AI の返事の区切り線（`Kind::Separator`）。
//! - 区切り線＝返事の中の「| 🟩 **要約** 🟩 |」の形の 1 行（四角の絵文字と太字の要約だけの、欄が 1 つの表）。1 つの塊に 1 つまで（最初の 1 つ）。
//! - 位置は塊の番号（`blocks` の何番目か）。前へ・次へは「今、画面の一番上に見えている塊」から選ぶ。

use super::flow::{Flow, Slot};
use crate::model::{Block, BlockKind};

/// 一覧に出す 利用者の発言の頭の字数。
pub const LABEL_MAX: usize = 20;
/// 一覧に出す区切り線の要約の字数の上限。
pub const SUMMARY_MAX: usize = 40;

/// 飛び先の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 利用者の発言。
    User,
    /// 返事の区切り線。
    Separator,
}

/// 飛び先 1 つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    /// 塊の並び（`SessionDetail::blocks`）での番号。
    pub index: usize,
    /// 塊の通し番号・時刻（ミリ秒）。
    pub seq: u64,
    pub ms: i64,
    pub kind: Kind,
    /// 発言＝頭 `LABEL_MAX` 字（1 行・空白をつめる）・区切り線＝要約。
    pub label: String,
    /// 区切り線の絵文字（発言は空）。
    pub mark: String,
}

impl Target {
    /// 一覧に出す字（区切り線は絵文字つき）。
    pub fn title(&self) -> String {
        if self.mark.is_empty() { self.label.clone() } else { format!("{} {}", self.mark, self.label) }
    }
}

/// 文字や数字を含む＝絵文字だけでない。
fn plain(s: &str) -> bool {
    s.chars().any(char::is_alphanumeric)
}

/// 区切り線の読み: （絵文字, 要約）。区切り線の形でなければ None。
pub fn separator(line: &str) -> Option<(String, String)> {
    let s = line.trim();
    if s.chars().count() < 5 || !s.starts_with('|') || !s.ends_with('|') {
        return None;
    }
    let inner = s[1..s.len() - 1].trim();
    if inner.contains('|') {
        return None; // 欄が 2 つ以上＝ふつうの表
    }
    let (a, b) = (inner.find("**")?, inner.rfind("**")?);
    if a == 0 || b <= a + 2 {
        return None; // 頭に絵文字が無い（太字だけの欄）・太字が閉じていない
    }
    let (mark, tail, summary) = (inner[..a].trim(), inner[b + 2..].trim(), inner[a + 2..b].trim());
    if summary.is_empty() || mark.is_empty() || plain(mark) || plain(tail) {
        return None;
    }
    Some((mark.to_owned(), summary.to_owned()))
}

/// 返事の本文の中で最初の区切り線（無ければ None）。
pub fn first_separator(text: &str) -> Option<(String, String)> {
    if !text.contains("**") {
        return None;
    }
    text.split('\n').find_map(separator)
}

/// 字を 1 行にして（改行・連続の空白を 1 つの空白に）`max` 字で切る（切ったら末尾に「…」）。
pub fn one_line(text: &str, max: usize) -> String {
    let t = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.chars().count() <= max {
        return t;
    }
    let mut s: String = t.chars().take(max).collect();
    s.push('…');
    s
}

/// 流れの塊から飛び先を作る（流れの順＝古い方から）。利用者の発言と、返事の中の最初の区切り線。
pub fn targets(blocks: &[Block]) -> Vec<Target> {
    let mut out = Vec::new();
    for (index, b) in blocks.iter().enumerate() {
        match &b.kind {
            BlockKind::User(text) => out.push(Target { index, seq: b.seq, ms: b.ms, kind: Kind::User, label: one_line(text, LABEL_MAX), mark: String::new() }),
            BlockKind::Assistant(text) => {
                if let Some((mark, summary)) = first_separator(text) {
                    out.push(Target { index, seq: b.seq, ms: b.ms, kind: Kind::Separator, label: one_line(&summary, SUMMARY_MAX), mark });
                }
            }
            _ => {}
        }
    }
    out
}

/// 「前へ」の飛び先（`ts` の何番目か）。`cur`＝画面の一番上に見えている塊の番号・`inside`＝その塊の途中まで読み進んでいる
/// （塊の頭が画面の上に出ている）。途中にいる時は、その塊が飛び先ならその頭へ戻る。`cur` が無い（まだ分からない）なら None。
pub fn prev(ts: &[Target], cur: Option<usize>, inside: bool) -> Option<usize> {
    let cur = cur?;
    ts.iter().rposition(|t| t.index < cur || (t.index == cur && inside))
}

/// 「次へ」の飛び先（`ts` の何番目か）。`cur` が無い（まだ分からない）なら最初の飛び先。
pub fn next(ts: &[Target], cur: Option<usize>) -> Option<usize> {
    ts.iter().position(|t| cur.is_none_or(|c| t.index > c))
}

/// 「次の未読へ」で置く塊の通し番号: 最初の未読の塊（`first_unread`）。道具の連なりの途中なら、連なりの先頭の塊
/// （流れが描くのは先頭の塊だけ＝残りは高さ 0）。未読が無ければ None。
pub fn unread_head(blocks: &[Block], flow: &Flow, first_unread: Option<usize>) -> Option<u64> {
    let mut i = first_unread?;
    if i >= blocks.len() {
        return None;
    }
    while i > 0 && flow.slots.get(i) == Some(&Slot::Hidden) {
        i -= 1;
    }
    Some(blocks[i].seq)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::flow;

    fn blk(seq: u64, kind: BlockKind) -> Block {
        Block { seq, ms: seq as i64 * 1000, kind }
    }
    fn user(seq: u64, t: &str) -> Block {
        blk(seq, BlockKind::User(t.into()))
    }
    fn ai(seq: u64, t: &str) -> Block {
        blk(seq, BlockKind::Assistant(t.into()))
    }
    fn tool(seq: u64) -> Block {
        blk(seq, BlockKind::Tool { name: "Read".into(), summary: "foo".into(), body: String::new() })
    }

    const SEP: &str = "\n| 🟩 **直しました・試験も通りました** 🟩 |\n|:---:|\n\n本文です。";

    /// 発言・道具・区切り線の返事・発言・区切りの無い返事・発言・道具・（途中の説明の後に）区切り線の返事。
    fn flow_blocks() -> Vec<Block> {
        vec![
            user(1, "この画面を直して"),
            tool(2),
            ai(3, "| 🟩 **直しました** 🟩 |\n|:---:|\n\n本文です"),
            user(4, "もう一つ\nお願い"),
            ai(5, "確かめます。"),
            user(6, "あ"),
            tool(7),
            ai(8, &format!("途中の説明{SEP}")),
        ]
    }

    #[test]
    fn a_separator_is_one_cell_with_an_emoji_and_a_bold_summary() {
        assert_eq!(separator("| 🟩 **直しました** 🟩 |"), Some(("🟩".into(), "直しました".into())));
        assert_eq!(separator("| 🟦 **確認をお願いします** 🟦 |").unwrap().0, "🟦");
        assert_eq!(separator("  | ⬜ **どれでもない** ⬜ |  ").unwrap().0, "⬜", "前後の空白");
        assert_eq!(separator("|:---:|"), None, "区切り線の 2 行目は違う");
        assert_eq!(separator("| **名前** | 値 |"), None, "ふつうの表（欄が 2 つ）");
        assert_eq!(separator("| **太字だけ** |"), None, "絵文字が無い");
        assert_eq!(separator("| 名前 **太字** 値 |"), None, "絵文字でなく文字がある");
        assert_eq!(separator("| 🟩 **** 🟩 |"), None, "要約が空");
        assert_eq!(separator("🟩 **直しました** 🟩"), None, "表の形でない");
        assert_eq!(first_separator(&format!("前置き\n{SEP}")).unwrap().1, "直しました・試験も通りました", "途中の行にあっても読む");
        assert_eq!(first_separator("ふつうの返事です。\n| a | b |"), None);
        assert_eq!(first_separator("| 🟩 **直しました** 🟩 |\n| 🟦 **二つ目** 🟦 |").unwrap().1, "直しました", "最初の 1 つだけ");
    }

    #[test]
    fn targets_are_the_users_messages_and_the_separator_lines_in_flow_order() {
        let ts = targets(&flow_blocks());
        assert_eq!(ts.iter().map(|t| t.index).collect::<Vec<_>>(), [0, 2, 3, 5, 7], "道具の塊・区切りの無い返事は飛び先にしない");
        let kinds: String = ts.iter().map(|t| if t.kind == Kind::User { 'u' } else { 's' }).collect();
        assert_eq!(kinds, "usuus");
        assert_eq!(ts[0].label, "この画面を直して");
        assert_eq!(ts[2].label, "もう一つ お願い", "改行は 1 つの空白に");
        assert_eq!((ts[1].label.as_str(), ts[1].mark.as_str(), ts[1].title().as_str()), ("直しました", "🟩", "🟩 直しました"));
        assert_eq!(ts[3].title(), "あ");
        assert_eq!((ts[1].seq, ts[4].ms), (3, 8000));
        assert_eq!(ts[4].label, "直しました・試験も通りました", "途中の説明のあとの区切り線");
    }

    #[test]
    fn a_users_head_is_cut_at_20_characters() {
        let ts = targets(&[user(1, "あいうえおかきくけこさしすせそたちつてと"), user(2, "あいうえおかきくけこさしすせそたちつてとな"), user(3, &"😀".repeat(21))]);
        assert_eq!(ts[0].label, "あいうえおかきくけこさしすせそたちつてと", "20 字ちょうどは切らない");
        assert_eq!(ts[1].label, "あいうえおかきくけこさしすせそたちつてと…");
        assert_eq!(ts[2].label, format!("{}…", "😀".repeat(20)), "絵文字も 20 個で切る");
        let only = targets(&[ai(1, "| 🟥 **止まりました** 🟥 |\n|:---:|")]);
        assert_eq!((only[0].kind, only[0].label.as_str()), (Kind::Separator, "止まりました"), "返事が区切り線だけでも飛び先");
        assert!(targets(&[blk(1, BlockKind::Thinking("考え中".into()))]).is_empty());
    }

    #[test]
    fn previous_and_next_choose_from_the_block_at_the_top_of_the_view() {
        let ts = targets(&flow_blocks()); // 塊 0・2・3・5・7 が飛び先（ts の 0〜4 番）
        assert_eq!(prev(&ts, Some(8), false), Some(4), "一番下（塊の外）から前へ＝最後の飛び先");
        assert_eq!(prev(&ts, Some(7), false), Some(3), "7 の頭に居る＝その前の 5");
        assert_eq!(prev(&ts, Some(4), false), Some(2), "飛び先でない塊に居る＝その前の 3");
        assert_eq!(prev(&ts, Some(3), false), Some(1));
        // 途中まで読み進んでいる時は、その塊の頭へ戻る（飛び先の塊なら）
        assert_eq!(prev(&ts, Some(7), true), Some(4), "7 の途中＝7 の頭");
        assert_eq!(prev(&ts, Some(4), true), Some(2), "飛び先でない塊の途中＝その前の 3");
        assert_eq!(next(&ts, Some(0)), Some(1));
        assert_eq!(next(&ts, Some(4)), Some(3), "飛び先でない塊から次へ＝5");
        assert_eq!(next(&ts, Some(1)), Some(1), "道具の塊から次へ＝2");
        // 往復: 次へを続けると全部通り、前へを続けると全部戻る
        let (mut k, mut n) = (next(&ts, None), 0);
        while let Some(i) = k {
            n += 1;
            k = next(&ts, Some(ts[i].index));
        }
        assert_eq!(n, 5, "次へで全部通る");
        let (mut k, mut n) = (prev(&ts, Some(8), false), 0);
        while let Some(i) = k {
            n += 1;
            k = prev(&ts, Some(ts[i].index), false);
        }
        assert_eq!(n, 5, "前へで全部戻る");
    }

    #[test]
    fn edges_first_last_and_nothing_loaded_yet() {
        let ts = targets(&flow_blocks());
        assert_eq!(prev(&ts, Some(0), false), None, "先頭の塊の頭＝前へ無し");
        assert_eq!(prev(&ts, Some(0), true), Some(0), "先頭の塊の途中＝先頭の頭");
        assert_eq!(prev(&ts, Some(1), false), Some(0));
        assert_eq!(next(&ts, Some(7)), None, "最後の飛び先に居る＝次へ無し");
        assert_eq!(next(&ts, Some(8)), None, "最後より下＝次へ無し");
        // まだ何も読み込んでいない
        let none = targets(&[]);
        assert!(none.is_empty());
        assert_eq!((prev(&none, Some(0), false), next(&none, Some(0)), next(&none, None)), (None, None, None));
        // 位置がまだ分からない: 前へは無し・次へは最初の飛び先
        assert_eq!((prev(&ts, None, false), next(&ts, None)), (None, Some(0)));
        // 飛び先が 1 つだけ
        let one = targets(&[user(1, "はじめ"), ai(2, "返事")]);
        assert_eq!((prev(&one, Some(0), false), prev(&one, Some(1), false), next(&one, Some(0))), (None, Some(0), None));
    }

    #[test]
    fn the_unread_head_is_the_first_unread_block_or_its_runs_first_tool() {
        let blocks = vec![user(1, "調べて"), tool(2), tool(3), ai(4, "読みました"), user(5, "次")];
        let fl = flow::plan(&blocks, false);
        assert_eq!(unread_head(&blocks, &fl, Some(3)), Some(4), "ふつうの塊はそのまま");
        assert_eq!(unread_head(&blocks, &fl, Some(1)), Some(2), "道具の連なりの先頭");
        assert_eq!(unread_head(&blocks, &fl, Some(2)), Some(2), "連なりの途中（描かない塊）は先頭へ");
        assert_eq!(unread_head(&blocks, &fl, None), None, "未読が無い");
        assert_eq!(unread_head(&blocks, &fl, Some(99)), None, "範囲の外");
    }
}
