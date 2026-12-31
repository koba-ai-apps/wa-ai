//! 「会話のどこまで読んだか」の保存（`<置き場>\read.json`）。次の起動でも、未読の所から開くための物。
//!
//! - 会話ごとに「最後に読んだ塊の通し番号（サーバーが付ける番号＝会話の見直しでずれない）」と、その塊の時刻を持つ。合成した塊の番号は入れない（`Block::is_real`）。
//! - 書くのは設定（`settings_store`）と同じ「書いてから入れ替え」（一時ファイル → `sync_all` → `rename`）。読めない・壊れている時は無い物として動く（壊れた物は上書きまで残す）。
//!   1つの会話の項目が壊れていても、読めた会話は残す。
//! - 鍵・パスワードは入れない。

use crate::model::{Block, SessionDetail};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// 保存する数の上限（古い物＝読んだ時刻が小さい物から捨てる）。
const MAX_MARKS: usize = 2000;

/// 会話1本の「ここまで読んだ」。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mark {
    /// 最後に読んだ塊の通し番号。
    pub seq: u64,
    /// その塊の時刻（ミリ秒）。会話の中身をまだ受け取っていない時に「新しい動きがあるか」を見る物差し。
    pub ms: i64,
}

/// read.json の中身。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReadFile {
    pub version: u32,
    /// このアプリが初めて動いた時刻（ミリ秒）。印の無い会話は、これより後に動いた物だけ「未読」とする（初回に全部の会話へ印が付かない）。
    pub started_ms: Option<i64>,
    /// 会話の id → 読んだ所。
    pub marks: BTreeMap<String, Mark>,
}

/// 本番の置き場（設定と同じフォルダの `read.json`）。
pub fn path_beside(settings_path: &Path) -> PathBuf {
    settings_path.with_file_name("read.json")
}

/// 読む。無い・壊れている時は空（起動を止めない）。会話ごとに読み、壊れた項目だけ捨てる。
pub fn load(path: &Path) -> ReadFile {
    let Some(map) = crate::bad_file::read_object(path) else {
        return ReadFile::default();
    };
    let mut f = ReadFile { version: 1, ..ReadFile::default() };
    f.started_ms = map.get("started_ms").and_then(|v| v.as_i64());
    if let Some(serde_json::Value::Object(marks)) = map.get("marks") {
        for (sid, v) in marks {
            if let Ok(m) = serde_json::from_value::<Mark>(v.clone()) {
                f.marks.insert(sid.clone(), m);
            }
        }
    }
    f
}

/// 書く（同じフォルダの一時ファイルへ書き、`sync_all` でディスクへ出してから入れ替える）。
pub fn save(path: &Path, f: &ReadFile) -> std::io::Result<()> {
    if crate::bad_file::blocked(path) {
        return Ok(()); // 起動の時に読めなかった＝上書きしない
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    let body = serde_json::to_vec_pretty(f).map_err(std::io::Error::other)?;
    {
        use std::io::Write;
        let mut file = std::fs::File::create(&tmp)?;
        file.write_all(&body)?;
        file.sync_all()?;
    }
    std::fs::rename(&tmp, path)
}

/// 一覧のカードに出す未読の印。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unread {
    None,
    /// 新しい動きがある（数は分からない＝会話の中身をまだ受け取っていない）。
    Dot,
    /// 読んでいない塊が n 個。
    Count(usize),
}

/// 読んだ所の控え（保存の要・不要の旗つき）。
#[derive(Clone, Debug, Default)]
pub struct ReadMarks {
    file: ReadFile,
    dirty: bool,
}

impl ReadMarks {
    pub fn from_file(file: ReadFile) -> Self {
        Self { file, dirty: false }
    }

    pub fn file(&self) -> &ReadFile {
        &self.file
    }

    pub fn mark(&self, sid: &str) -> Option<Mark> {
        self.file.marks.get(sid).copied()
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub fn clear_dirty(&mut self) {
        self.dirty = false;
    }

    /// 初めて動いた時刻を決める（まだ無い時だけ・`now_ms` が分かってから）。
    pub fn ensure_started(&mut self, now_ms: i64) {
        if self.file.started_ms.is_none() && now_ms > 0 {
            self.file.started_ms = Some(now_ms);
            self.dirty = true;
        }
    }

    /// 「ここまで読んだ」を進める（戻さない）。変わったら true。
    pub fn advance(&mut self, sid: &str, seq: u64, ms: i64) -> bool {
        let changed = match self.file.marks.get_mut(sid) {
            Some(m) if seq > m.seq => {
                *m = Mark { seq, ms: ms.max(m.ms) };
                true
            }
            Some(m) if seq == m.seq && ms > m.ms => {
                m.ms = ms;
                true
            }
            Some(_) => false,
            None => {
                self.file.marks.insert(sid.to_owned(), Mark { seq, ms });
                true
            }
        };
        if changed {
            self.dirty = true;
            self.trim();
        }
        changed
    }

    /// 全部読んだ時、会話の「最後に動いた時刻」まで進める（中身を受け取っていない一覧のカードの印が残らないように）。
    pub fn advance_ms(&mut self, sid: &str, ms: i64) {
        if let Some(m) = self.file.marks.get_mut(sid) {
            if ms > m.ms {
                m.ms = ms;
                self.dirty = true;
            }
        }
    }

    fn trim(&mut self) {
        while self.file.marks.len() > MAX_MARKS {
            let oldest = self.file.marks.iter().min_by_key(|(_, m)| m.ms).map(|(k, _)| k.clone());
            match oldest {
                Some(k) => self.file.marks.remove(&k),
                None => break,
            };
        }
    }

    /// 会話の中身の番号が「読んだ所」より巻き戻っていたら、読んだ所を合わせる（サーバーの記録が作り直された時に、新しい塊がずっと既読になるのを避ける）。
    pub fn reconcile(&mut self, sid: &str, blocks: &[Block]) {
        let Some(last) = blocks.iter().rev().find(|b| b.is_real()) else { return };
        if let Some(m) = self.file.marks.get_mut(sid) {
            if last.seq < m.seq {
                *m = Mark { seq: last.seq, ms: last.ms };
                self.dirty = true;
            }
        }
    }

    /// 読んでいない最初の塊の番号（印が無い会話は None＝初めて開く会話は一番下から）。
    pub fn first_unread(&self, sid: &str, blocks: &[Block]) -> Option<usize> {
        let m = self.mark(sid)?;
        blocks.iter().position(|b| b.is_real() && b.seq > m.seq)
    }

    /// 読んでいない塊の数（印が無い会話は 0）。
    pub fn unread_count(&self, sid: &str, blocks: &[Block]) -> usize {
        match self.mark(sid) {
            Some(m) => blocks.iter().filter(|b| b.is_real() && b.seq > m.seq).count(),
            None => 0,
        }
    }

    /// 一覧のカードの印。会話の中身を受け取っていれば数・まだなら「動きがあるか」の点だけ。
    pub fn unread_for_list(&self, sid: &str, last_ms: i64, detail: Option<&SessionDetail>) -> Unread {
        let from_blocks = |n: usize| if n == 0 { Unread::None } else { Unread::Count(n) };
        match (self.mark(sid), detail) {
            (Some(_), Some(d)) => from_blocks(self.unread_count(sid, &d.blocks)),
            (Some(m), None) => if last_ms > m.ms { Unread::Dot } else { Unread::None },
            // 一度も開いていない会話: アプリが初めて動いた後に動いた物だけ
            (None, Some(d)) => match self.file.started_ms {
                Some(t) => from_blocks(d.blocks.iter().filter(|b| b.is_real() && b.ms > t).count()),
                None => Unread::None,
            },
            (None, None) => match self.file.started_ms {
                Some(t) if last_ms > t => Unread::Dot,
                _ => Unread::None,
            },
        }
    }

    /// 書く形（保存の時）。
    pub fn snapshot(&self) -> ReadFile {
        ReadFile { version: 1, ..self.file.clone() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::BlockKind;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("tact-read-{}-{}", std::process::id(), name));
        let _ = std::fs::remove_dir_all(&d);
        d.join("own").join("tact").join("read.json")
    }

    fn blk(seq: u64, ms: i64) -> Block {
        Block { seq, ms, kind: BlockKind::Assistant(String::new()) }
    }

    #[test]
    fn save_then_load_round_trips_and_leaves_no_temp_file() {
        let p = tmp("rt");
        let mut r = ReadMarks::default();
        r.ensure_started(1_000);
        r.advance("a", 10, 500);
        r.advance("b", 3, 100);
        save(&p, &r.snapshot()).unwrap();
        let back = load(&p);
        assert_eq!(back.started_ms, Some(1_000));
        assert_eq!(back.marks.get("a"), Some(&Mark { seq: 10, ms: 500 }));
        assert_eq!(back.marks.len(), 2);
        assert!(!p.with_extension("json.tmp").exists(), "書いてから入れ替え＝一時ファイルは残らない");
    }

    #[test]
    fn missing_or_broken_file_is_empty_and_a_broken_entry_only_loses_itself() {
        let p = tmp("broken");
        assert_eq!(load(&p).marks.len(), 0);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, b"{ not json").unwrap();
        assert!(load(&p).marks.is_empty() && load(&p).started_ms.is_none());
        std::fs::write(&p, b"[1,2]").unwrap();
        assert!(load(&p).marks.is_empty());
        std::fs::write(&p, br#"{"started_ms":7,"marks":{"ok":{"seq":5,"ms":9},"bad":{"seq":"x"},"neg":{"seq":-1,"ms":1}},"future":1}"#).unwrap();
        let f = load(&p);
        assert_eq!(f.started_ms, Some(7));
        assert_eq!(f.marks.keys().collect::<Vec<_>>(), vec!["ok"], "壊れた項目だけ捨てる");
    }

    #[test]
    fn advance_only_moves_forward_and_reconcile_pulls_back_a_rewound_log() {
        let mut r = ReadMarks::default();
        assert!(r.advance("a", 10, 100));
        assert!(!r.advance("a", 9, 999), "戻さない");
        assert!(r.advance("a", 12, 50));
        assert_eq!(r.mark("a"), Some(Mark { seq: 12, ms: 100 }), "時刻も戻さない");
        // サーバーの記録が作り直されて番号が小さくなった
        r.reconcile("a", &[blk(1, 10), blk(2, 20)]);
        assert_eq!(r.mark("a"), Some(Mark { seq: 2, ms: 20 }));
        assert_eq!(r.unread_count("a", &[blk(1, 10), blk(2, 20), blk(3, 30)]), 1);
    }

    #[test]
    fn synthetic_blocks_are_not_unread() {
        let mut r = ReadMarks::default();
        r.advance("a", 5, 50);
        let blocks = [blk(5, 50), blk(6, 60), blk(crate::model::SYNTHETIC_SEQ_MIN | 1, 70)];
        assert_eq!(r.first_unread("a", &blocks), Some(1));
        assert_eq!(r.unread_count("a", &blocks), 1, "合成した塊（考え中など）は数えない");
        assert_eq!(r.first_unread("none", &blocks), None, "印の無い会話は一番下から");
    }

    #[test]
    fn list_mark_is_a_count_with_contents_and_a_dot_without() {
        let mut r = ReadMarks::default();
        r.ensure_started(1_000);
        r.advance("a", 5, 500);
        let d = SessionDetail { blocks: vec![blk(5, 500), blk(6, 600), blk(7, 700)], ..Default::default() };
        assert_eq!(r.unread_for_list("a", 700, Some(&d)), Unread::Count(2));
        assert_eq!(r.unread_for_list("a", 700, None), Unread::Dot, "中身が無ければ点だけ");
        assert_eq!(r.unread_for_list("a", 500, None), Unread::None);
        // 一度も開いていない会話: 初めて動いた後の物だけ
        assert_eq!(r.unread_for_list("new", 900, None), Unread::None);
        assert_eq!(r.unread_for_list("new", 1_001, None), Unread::Dot);
        let d2 = SessionDetail { blocks: vec![blk(1, 100), blk(2, 1_500), blk(3, 1_600)], ..Default::default() };
        assert_eq!(r.unread_for_list("new", 1_600, Some(&d2)), Unread::Count(2));
    }

    #[test]
    fn marks_are_capped() {
        let mut r = ReadMarks::default();
        for i in 0..(MAX_MARKS as u64 + 10) {
            r.advance(&format!("s{i}"), 1, i as i64);
        }
        assert_eq!(r.file().marks.len(), MAX_MARKS);
        assert!(r.mark("s0").is_none() && r.mark(&format!("s{}", MAX_MARKS + 9)).is_some(), "古い物から捨てる");
    }
}
