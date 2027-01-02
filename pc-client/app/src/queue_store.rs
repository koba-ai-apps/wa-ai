//! 並んだ文（後で送る）の保存（`<置き場>\queue.json`）。AI が作業中に打った「後で送る」の文が、アプリを閉じても・強制終了しても消えないための物。
//!
//! - 中身は PC ごと・会話ごとの、並んだ字（古い物＝先に送る物が先頭）。書くのは設定（`settings_store`）と同じ「書いてから入れ替え」（一時ファイル → `sync_all` → `rename`）。
//! - 起動で戻した文は保留（人が「今すぐ送る」を押すまで自動では送らない・`bridge::pc` の `restore_queued`）。印はファイルに書かない＝次の起動でもまた保留。
//! - 読めない・壊れている時は無い物として動く。1つの項目が壊れていても、読めた項目は残す。
//! - 上限: 1会話 `MAX_PER_SESSION` 件・1件 `MAX_TEXT_BYTES`（超えた分は捨てる）。書く時期は並びが変わった時だけ（`bridge` が監視する）。
//! - 鍵・パスワードは入れない。字は利用者が打った物をそのまま書く（ログには出さない）。

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// 1会話に残す並んだ文の数の上限。
pub const MAX_PER_SESSION: usize = 50;
/// 1件の字の上限（バイト）。
pub const MAX_TEXT_BYTES: usize = 16 * 1024;

/// queue.json の中身。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct QueueFile {
    pub version: u32,
    /// PC の id → 会話の id → 並んだ文（先に送る物が先頭）。空の会話は持たない。
    pub pcs: BTreeMap<String, BTreeMap<String, Vec<String>>>,
}

impl QueueFile {
    /// 空か（並んだ文が1つも無い）。
    pub fn is_empty(&self) -> bool {
        self.pcs.values().all(|m| m.values().all(Vec::is_empty))
    }

    /// 並んだ文の数。
    pub fn len(&self) -> usize {
        self.pcs.values().flat_map(|m| m.values()).map(Vec::len).sum()
    }

    /// 空の項目を外し、上限に収める。
    pub fn tidy(&mut self) {
        for m in self.pcs.values_mut() {
            for v in m.values_mut() {
                v.retain(|t| !t.trim().is_empty());
                for t in v.iter_mut() {
                    clamp(t);
                }
                v.truncate(MAX_PER_SESSION);
            }
            m.retain(|_, v| !v.is_empty());
        }
        self.pcs.retain(|_, m| !m.is_empty());
    }
}

/// 字を上限（バイト）に収める（文字の切れ目で切る）。
fn clamp(t: &mut String) {
    if t.len() > MAX_TEXT_BYTES {
        let mut end = MAX_TEXT_BYTES;
        while !t.is_char_boundary(end) {
            end -= 1;
        }
        t.truncate(end);
    }
}

/// 本番の置き場（設定と同じフォルダの `queue.json`）。
pub fn path_beside(settings_path: &Path) -> PathBuf {
    settings_path.with_file_name("queue.json")
}

/// 読む。無い・壊れている時は None。形の違う項目だけは飛ばして、読めた項目は残す。
pub fn load(path: &Path) -> Option<QueueFile> {
    let root = crate::bad_file::read_object(path)?;
    let mut f = QueueFile { version: 1, pcs: BTreeMap::new() };
    let Some(serde_json::Value::Object(pcs)) = root.get("pcs") else { return Some(f) };
    for (pc, convs) in pcs {
        let serde_json::Value::Object(convs) = convs else { continue };
        for (lid, list) in convs {
            let serde_json::Value::Array(list) = list else { continue };
            let texts: Vec<String> = list.iter().filter_map(|t| t.as_str().map(str::to_owned)).collect();
            if !texts.is_empty() {
                f.pcs.entry(pc.clone()).or_default().insert(lid.clone(), texts);
            }
        }
    }
    f.tidy();
    Some(f)
}

/// 書く（同じフォルダの一時ファイルへ書き、`sync_all` でディスクへ出してから入れ替える）。
pub fn save(path: &Path, f: &QueueFile) -> std::io::Result<()> {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("tact-queue-test-{}-{}", std::process::id(), name));
        let _ = std::fs::remove_dir_all(&d);
        d.join("queue.json")
    }

    fn file(pc: &str, lid: &str, texts: &[&str]) -> QueueFile {
        let mut f = QueueFile { version: 1, pcs: BTreeMap::new() };
        f.pcs.entry(pc.into()).or_default().insert(lid.into(), texts.iter().map(|t| (*t).to_owned()).collect());
        f
    }

    #[test]
    fn saves_and_loads_the_same_thing_in_order_and_leaves_no_temp_file() {
        let p = tmp("roundtrip");
        let f = file("pc1", "local_a", &["一つ目", "二つ目\n改行つき", "三つ目"]);
        save(&p, &f).unwrap();
        assert_eq!(load(&p), Some(f));
        assert!(!p.with_extension("json.tmp").exists(), "入れ替えが済めば一時ファイルは残らない");
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
    }

    #[test]
    fn a_missing_or_broken_file_is_no_queue_and_a_broken_entry_only_loses_itself() {
        let p = tmp("broken");
        assert_eq!(load(&p), None);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, b"{ not json").unwrap();
        assert_eq!(load(&p), None);
        std::fs::write(&p, br#"{"version":1,"pcs":{"a":{"x":["ok",3,"also"],"y":"nope","z":[]},"b":7}}"#).unwrap();
        let f = load(&p).unwrap();
        assert_eq!(f, file("a", "x", &["ok", "also"]), "読めた項目だけ残る");
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
    }

    #[test]
    fn tidy_drops_blank_texts_cuts_long_ones_and_caps_the_count() {
        let mut f = file("a", "x", &["", "  ", "残る"]);
        f.pcs.get_mut("a").unwrap().insert("y".into(), (0..60).map(|i| format!("t{i}")).collect());
        f.pcs.get_mut("a").unwrap().insert("z".into(), vec!["あ".repeat(MAX_TEXT_BYTES)]);
        f.tidy();
        assert_eq!(f.pcs["a"]["x"], ["残る"]);
        assert_eq!(f.pcs["a"]["y"].len(), MAX_PER_SESSION);
        assert!(f.pcs["a"]["z"][0].len() <= MAX_TEXT_BYTES && f.pcs["a"]["z"][0].chars().all(|c| c == 'あ'), "文字の切れ目で切る");
        let mut e = file("a", "x", &[""]);
        e.tidy();
        assert!(e.is_empty() && e.pcs.is_empty() && e.len() == 0);
    }
}
