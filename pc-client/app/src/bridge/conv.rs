//! サーバーの会話の塊（`proto::Block`）→ 画面の形（`model::Block`・サイドバー）。入出力なし（試験できる）。
//!
//! サーバーは道具の「結果」「考えの中身」を送らない（pc-remote）＝ここで作れる範囲だけ:
//! - 変わったファイル・差分のカード: Edit・MultiEdit・Write の差分の行（サーバー・12 行まで）。ファイルの名前はサーバーが basename だけ送る。
//! - ターミナルの出力: Bash の「説明」（命令そのものでも結果でもない）。結果の字は空。サーバー（caps `side`）の `term` の行が来るサーバーでは、
//!   これは使わず `pc.rs` が `term` の行（命令・結果・成否）を出す。
//! - Markdown: Write の中身（差分の `+` の行）が .md の時だけ。
//! - タスク・コンテキスト使用量: 塊からは作れない＝サーバーの`todo`・`ctx` の行（`pc.rs`）。side を言わないサーバーでは空のまま。

use crate::model::{self as m, BlockKind as K};
use pc_core::i18n::t as tr;
use pc_core::proto;

/// 合成した塊の通し番号の頭（サーバーの通し番号と重ならない・画面の鍵になる）。
pub const SEQ_PERM: u64 = 1 << 60;
pub const SEQ_REPLY: u64 = 1 << 59;
pub const SEQ_CHOICE: u64 = 1 << 58;
pub const SEQ_DIFF: u64 = 1 << 57;
pub const SEQ_TAIL: u64 = 1 << 56;
/// 今送った自分の発言の仮の表示（送信中）。
pub const SEQ_PENDING: u64 = 1 << 55;

/// 差分を出す道具。
fn is_diff_tool(name: &str) -> bool {
    matches!(name, "Edit" | "MultiEdit" | "Write")
}

fn is_shell_tool(name: &str) -> bool {
    matches!(name, "Bash" | "PowerShell")
}

/// 1 ファイルの差分の行の上限（長い会話で画面を重くしない）。
const FILE_DIFF_MAX: usize = 400;

/// 変換の結果。
#[derive(Debug, Default)]
pub struct Converted {
    pub blocks: Vec<m::Block>,
    pub files: Vec<m::ChangedFile>,
    pub docs: Vec<m::MdDoc>,
    pub terminal: Vec<m::TermEntry>,
    /// 作業中に送った発言の通し（サーバーの `cbq`・呼ぶ側が渡す印）。
    pub mid_turn: std::collections::HashSet<u64>,
}

/// 差分の1行（`+新`・`-旧`・` 前後`・`⋯…`）→ 行の種類と字。
pub fn diff_line(l: &str) -> m::DiffLine {
    let mut it = l.chars();
    match it.next() {
        Some('+') => m::DiffLine { kind: m::DiffKind::Add, text: it.as_str().to_owned() },
        Some('-') => m::DiffLine { kind: m::DiffKind::Remove, text: it.as_str().to_owned() },
        Some('⋯') => m::DiffLine { kind: m::DiffKind::Skip, text: l.to_owned() },
        Some(' ') => m::DiffLine { kind: m::DiffKind::Context, text: it.as_str().to_owned() },
        _ => m::DiffLine { kind: m::DiffKind::Context, text: l.to_owned() },
    }
}

/// 続けて直したファイルの束（差分のカード 1 枚になる）。
#[derive(Default)]
struct Run {
    paths: Vec<String>,
    added: u32,
    removed: u32,
    last_seq: u64,
    ms: i64,
}

impl Run {
    fn card(&self) -> m::Block {
        m::Block {
            seq: SEQ_DIFF | self.last_seq,
            ms: self.ms,
            kind: K::DiffCard { files: self.paths.len().max(1) as u32, added: self.added, removed: self.removed },
        }
    }
}

pub fn convert(src: &[proto::Block]) -> Converted {
    convert_with(src, &|_| false)
}

/// `mid_turn`＝その発言が作業中に送った物か（サーバーの `cbq` の印）。
pub fn convert_with(src: &[proto::Block], mid_turn: &dyn Fn(&proto::Block) -> bool) -> Converted {
    let mut out = Converted::default();
    let mut run: Option<Run> = None;
    for b in src {
        let ms = b.ms as i64;
        let is_diff = b.kind == proto::BlockKind::Tool && is_diff_tool(b.tool_name());
        if !is_diff {
            if let Some(r) = run.take() {
                out.blocks.push(r.card());
            }
        }
        match b.kind {
            proto::BlockKind::User => {
                if mid_turn(b) {
                    out.mid_turn.insert(b.seq);
                }
                out.blocks.push(m::Block { seq: b.seq, ms, kind: K::User(b.text.clone()) });
            }
            proto::BlockKind::Assistant => out.blocks.push(m::Block { seq: b.seq, ms, kind: K::Assistant(b.text.clone()) }),
            proto::BlockKind::Notice => out.blocks.push(m::Block { seq: b.seq, ms, kind: K::Assistant(format!("{}{}", tr("conv.notice_tag"), b.text)) }),
            proto::BlockKind::Tool => {
                let (name, desc) = (b.tool_name(), b.tool_desc());
                let diff: Vec<m::DiffLine> = b.diff().into_iter().map(diff_line).collect();
                let body = if diff.is_empty() { desc.to_owned() } else { b.text.split_once('\n').map(|x| x.1).unwrap_or("").to_owned() };
                out.blocks.push(m::Block { seq: b.seq, ms, kind: K::Tool { name: name.to_owned(), summary: desc.to_owned(), body } });
                if is_shell_tool(name) {
                    out.terminal.push(m::TermEntry { command: desc.to_owned(), output: String::new(), ms, ok: None });
                }
                if is_diff && !desc.is_empty() {
                    let (added, removed) = count(&diff);
                    let r = run.get_or_insert_with(Run::default);
                    if !r.paths.iter().any(|p| p == desc) {
                        r.paths.push(desc.to_owned());
                    }
                    r.added += added;
                    r.removed += removed;
                    r.last_seq = b.seq;
                    r.ms = ms;
                    add_file(&mut out.files, desc, diff.clone(), added, removed);
                    if b.tool_name() == "Write" && (desc.ends_with(".md") || desc.ends_with(".markdown")) {
                        add_doc(&mut out.docs, desc, &diff);
                    }
                } else if is_diff {
                    // 名前が無い直し（サーバーが説明を付けなかった）はカードに数えない
                }
            }
        }
    }
    if let Some(r) = run.take() {
        out.blocks.push(r.card());
    }
    out
}

fn count(diff: &[m::DiffLine]) -> (u32, u32) {
    diff.iter().fold((0, 0), |(a, r), l| match l.kind {
        m::DiffKind::Add => (a + 1, r),
        m::DiffKind::Remove => (a, r + 1),
        _ => (a, r),
    })
}

fn add_file(files: &mut Vec<m::ChangedFile>, path: &str, mut diff: Vec<m::DiffLine>, added: u32, removed: u32) {
    match files.iter_mut().find(|f| f.path == path) {
        Some(f) => {
            f.added += added;
            f.removed += removed;
            if f.diff.len() < FILE_DIFF_MAX {
                f.diff.push(m::DiffLine { kind: m::DiffKind::Skip, text: "⋯".to_owned() });
                f.diff.append(&mut diff);
                f.diff.truncate(FILE_DIFF_MAX);
            }
        }
        None => {
            diff.truncate(FILE_DIFF_MAX);
            files.push(m::ChangedFile { path: path.to_owned(), added, removed, diff });
        }
    }
}

/// Write の中身（差分の `+` の行）を Markdown の文書に（同じ名前は新しい方で置き換える）。
fn add_doc(docs: &mut Vec<m::MdDoc>, title: &str, diff: &[m::DiffLine]) {
    let mut body = String::new();
    let mut cut = false;
    for l in diff {
        match l.kind {
            m::DiffKind::Add => {
                body.push_str(&l.text);
                body.push('\n');
            }
            m::DiffKind::Skip => cut = true,
            _ => {}
        }
    }
    if cut {
        body.push_str(tr("conv.cut_note"));
        body.push('\n');
    }
    match docs.iter_mut().find(|d| d.title == title) {
        Some(d) => d.body = body,
        None => docs.push(m::MdDoc { title: title.to_owned(), body }),
    }
}

/// 引き継ぎ書の字（サーバーの1回の字数＝1000 字（UTF-16）に収める）。元の会話の題と、最後の発言・最後の AI の文の頭。
pub fn handoff_text(title: &str, src: &[proto::Block], note: &str) -> String {
    use pc_core::proto::{BlockKind as P, utf16_len};
    const MAX: usize = proto::SAY_MAX;
    let last = |k: P| src.iter().rev().find(|b| b.kind == k).map(|b| b.text.trim().to_owned());
    let cut = |s: &str, n: usize| -> String {
        let mut out = String::new();
        for c in s.chars() {
            if utf16_len(&out) + c.len_utf16() > n {
                out.push('…');
                break;
            }
            out.push(c);
        }
        out
    };
    let mut head = format!("（「{}」から引き継ぎ）", cut(title, 60));
    let note = note.trim();
    if !note.is_empty() {
        head.push('\n');
        head.push_str(&cut(note, 300));
    }
    let mut parts = vec![head];
    let room = |parts: &[String]| MAX.saturating_sub(utf16_len(&parts.join("\n")) + 1);
    if let Some(u) = last(P::User) {
        let n = room(&parts).min(300);
        if n > 20 {
            parts.push(format!("元の会話の最後の依頼: {}", cut(&u.replace('\n', " "), n.saturating_sub(12))));
        }
    }
    if let Some(a) = last(P::Assistant) {
        let n = room(&parts);
        if n > 20 {
            parts.push(format!("AI の最後の文: {}", cut(&a.replace('\n', " "), n.saturating_sub(10))));
        }
    }
    let s = parts.join("\n");
    // 念のため（切り損ねてもサーバーの字数を越えない）
    if utf16_len(&s) > MAX { cut(&s, MAX - 1) } else { s }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pc_core::proto::{Block as P, BlockKind as PK};

    fn blk(seq: u64, kind: PK, text: &str) -> P {
        P { epoch: 1, seq, kind, ms: 1_000 * seq, text: text.to_owned() }
    }

    /// 「どこまで読んだか」はサーバーの番号だけで数える＝合成した塊の番号は全部 `SYNTHETIC_SEQ_MIN` 以上（画面側の定数とずれない）。
    #[test]
    fn synthetic_seqs_are_never_counted_as_real_blocks() {
        assert_eq!(SEQ_PENDING, m::SYNTHETIC_SEQ_MIN);
        for s in [SEQ_PERM, SEQ_REPLY, SEQ_CHOICE, SEQ_DIFF, SEQ_TAIL, SEQ_PENDING] {
            assert!(s >= m::SYNTHETIC_SEQ_MIN && !m::Block { seq: s | 7, ms: 0, kind: K::Assistant(String::new()) }.is_real());
        }
        assert!(m::Block { seq: 123_456, ms: 0, kind: K::Assistant(String::new()) }.is_real());
    }

    #[test]
    fn text_blocks_map_and_notice_is_marked() {
        let c = convert(&[blk(1, PK::User, "やって"), blk(2, PK::Assistant, "はい"), blk(3, PK::Notice, "取り消した文")]);
        assert_eq!(c.blocks.len(), 3);
        assert_eq!(c.blocks[0].kind, K::User("やって".into()));
        assert_eq!(c.blocks[1].kind, K::Assistant("はい".into()));
        assert_eq!(c.blocks[2].kind, K::Assistant("［知らせ］取り消した文".into()));
        assert_eq!(c.blocks[1].ms, 2_000);
    }

    #[test]
    fn tool_is_one_line_and_diff_makes_card_files_and_docs() {
        let src = [
            blk(1, PK::Tool, "Read\ta.rs"),
            blk(2, PK::Tool, "Edit\ta.rs\n a\n-古い\n+新しい1\n+新しい2"),
            blk(3, PK::Tool, "Write\tmemo.md\n+# 題\n+本文\n⋯ 他 3 行"),
            blk(4, PK::Assistant, "直しました"),
            blk(5, PK::Tool, "Bash\tテストを走らせる"),
        ];
        let c = convert(&src);
        // Read, Edit, Write, 差分のカード, Assistant, Bash
        let kinds: Vec<&K> = c.blocks.iter().map(|b| &b.kind).collect();
        assert!(matches!(kinds[0], K::Tool { name, summary, .. } if name == "Read" && summary == "a.rs"));
        assert!(matches!(kinds[3], K::DiffCard { files: 2, added: 4, removed: 1 }), "{:?}", kinds[3]);
        assert!(matches!(kinds[4], K::Assistant(_)));
        assert_eq!(c.blocks.len(), 6);
        // 画面の鍵は重ならない
        let mut seqs: Vec<u64> = c.blocks.iter().map(|b| b.seq).collect();
        seqs.sort();
        seqs.dedup();
        assert_eq!(seqs.len(), 6);
        assert_eq!(c.files.len(), 2);
        assert_eq!((c.files[0].path.as_str(), c.files[0].added, c.files[0].removed), ("a.rs", 2, 1));
        assert_eq!(c.files[0].diff[1], m::DiffLine { kind: m::DiffKind::Remove, text: "古い".into() });
        assert_eq!(c.docs.len(), 1);
        assert_eq!(c.docs[0].title, "memo.md");
        assert!(c.docs[0].body.starts_with("# 題\n本文\n"), "{}", c.docs[0].body);
        assert!(c.docs[0].body.contains("途中までしか"));
        assert_eq!(c.terminal.len(), 1);
        assert_eq!((c.terminal[0].command.as_str(), c.terminal[0].output.as_str()), ("テストを走らせる", ""));
    }

    #[test]
    fn same_file_edits_merge_and_a_card_is_made_per_run() {
        let src = [
            blk(1, PK::Tool, "Edit\tx.rs\n-a\n+b"),
            blk(2, PK::Assistant, "続けて"),
            blk(3, PK::Tool, "Edit\tx.rs\n-c\n+d"),
        ];
        let c = convert(&src);
        assert_eq!(c.files.len(), 1);
        assert_eq!((c.files[0].added, c.files[0].removed), (2, 2));
        let cards = c.blocks.iter().filter(|b| matches!(b.kind, K::DiffCard { .. })).count();
        assert_eq!(cards, 2, "続けた直しごとに1枚");
        assert!(matches!(c.blocks.last().unwrap().kind, K::DiffCard { files: 1, added: 1, removed: 1 }));
    }

    #[test]
    fn diff_line_kinds() {
        assert_eq!(diff_line("+x").kind, m::DiffKind::Add);
        assert_eq!(diff_line("-x").kind, m::DiffKind::Remove);
        assert_eq!(diff_line(" x").kind, m::DiffKind::Context);
        assert_eq!(diff_line("⋯ 他 3 行"), m::DiffLine { kind: m::DiffKind::Skip, text: "⋯ 他 3 行".into() });
    }

    #[test]
    fn handoff_text_fits_the_servers_limit() {
        let long = "あ".repeat(900);
        let src = [blk(1, PK::User, &long), blk(2, PK::Assistant, &long)];
        let t = handoff_text(&"題".repeat(100), &src, &"ね".repeat(500));
        assert!(proto::utf16_len(&t) <= proto::SAY_MAX, "{}", proto::utf16_len(&t));
        assert!(t.starts_with("（「題"));
        assert!(proto::cmd_csay("local_0000000a-0000-4000-8000-00000000000a", &t, false).is_ok());
        // 短い時はそのまま
        let t = handoff_text("題", &[blk(1, PK::User, "やって"), blk(2, PK::Assistant, "済み")], "");
        assert!(t.contains("元の会話の最後の依頼: やって") && t.contains("AI の最後の文: 済み"), "{t}");
    }
}
