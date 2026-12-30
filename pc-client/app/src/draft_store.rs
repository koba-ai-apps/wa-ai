//! 入力欄の書きかけの保存（`<置き場>\drafts.json`）。打ちかけの字が、強制終了・入れ替え・再起動で消えないための物。
//!
//! - 会話ごとに「入力欄の字」と「付けた添付の道」、それと新しい会話の画面・引き継ぎの画面の書きかけの字を持つ。
//!   貼った画像のように、元の道が無い添付は書けない（字だけ残る）。
//! - 書くのは字が変わってから `WRITE_DELAY_SECS`（250ms）後。打ち続けても、その間隔ごとに最大1回（`Drafts::update` と `wait`）。
//!   書き方は `read_store` と同じ（同じフォルダの一時ファイル → `sync_all` → `rename`）。
//! - 読めない・壊れている時は無い物として動く。1つの項目が壊れていても、読めた項目は残す。
//! - 上限: 項目は合わせて `MAX_ENTRIES`（古い物＝変えた時刻が小さい物から捨てる）・1項目の字は `MAX_TEXT_BYTES`（超えた分は切る）。
//! - 鍵・パスワードは入れない。字は利用者が打った物をそのまま書く（ログには出さない）。

use crate::model::ATTACH_MAX_FILES;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

/// 字が変わってから書くまでの待ち（秒）。打ち続けても、この間隔ごとに最大1回しか書かない。
pub const WRITE_DELAY_SECS: f64 = 0.25;
/// 書き損ねた時にもう一度書くまでの待ち（秒）。
pub const RETRY_SECS: f64 = 1.0;
/// 保存する項目の数の上限（会話と新しい会話の画面を合わせて）。
pub const MAX_ENTRIES: usize = 500;
/// 1項目の字の上限（バイト）。
pub const MAX_TEXT_BYTES: usize = 64 * 1024;

/// 新しい会話の画面（引き継ぎでない物）の鍵。
pub const FORM_NEW: &str = "new";

/// 引き継ぎの画面の鍵（`from` は引き継ぐ元の会話 id）。
pub fn form_handoff_key(from: &str) -> String {
    format!("handoff:{from}")
}

/// 書きかけ1つ（会話か画面ごと）。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    /// 打ちかけの字。
    pub text: String,
    /// 付けた添付の元の道（画面の新しい会話の書きかけには無い）。
    pub files: Vec<String>,
    /// 最後に変えた時刻（Unix ミリ秒）。上限を越えた時に古い物から捨てる物差し。
    pub ms: i64,
}

impl Entry {
    /// 中身（字と道）が同じか（時刻は見ない）。
    fn same(&self, o: &Entry) -> bool {
        self.text == o.text && self.files == o.files
    }

    fn is_empty(&self) -> bool {
        self.text.trim().is_empty() && self.files.is_empty()
    }

    /// 上限に収める（字は文字の切れ目で切る・道は数の上限まで）。
    fn clamp(&mut self) {
        if self.text.len() > MAX_TEXT_BYTES {
            let mut end = MAX_TEXT_BYTES;
            while !self.text.is_char_boundary(end) {
                end -= 1;
            }
            self.text.truncate(end);
        }
        self.files.truncate(ATTACH_MAX_FILES);
    }
}

/// drafts.json の中身。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DraftFile {
    pub version: u32,
    /// 会話の id → 入力欄の書きかけ。
    pub sessions: BTreeMap<String, Entry>,
    /// 新しい会話の画面（`FORM_NEW`）・引き継ぎの画面（`handoff:<元の会話 id>`）の書きかけ。
    pub forms: BTreeMap<String, Entry>,
}

impl DraftFile {
    pub fn len(&self) -> usize {
        self.sessions.len() + self.forms.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// 項目の数を上限に収める（変えた時刻が一番古い物から捨てる）。
    fn trim(&mut self) {
        while self.len() > MAX_ENTRIES {
            let oldest = self
                .sessions
                .iter()
                .map(|(k, e)| (e.ms, false, k.clone()))
                .chain(self.forms.iter().map(|(k, e)| (e.ms, true, k.clone())))
                .min();
            match oldest {
                Some((_, true, k)) => self.forms.remove(&k),
                Some((_, false, k)) => self.sessions.remove(&k),
                None => break,
            };
        }
    }
}

/// 本番の置き場（設定と同じフォルダの `drafts.json`）。
pub fn path_beside(settings_path: &Path) -> PathBuf {
    settings_path.with_file_name("drafts.json")
}

/// 1項目を読む（壊れていれば None）。字が文字でない・道が文字の並びでない時はその項目を捨てる。
fn entry_of(v: &serde_json::Value) -> Option<Entry> {
    let serde_json::Value::Object(o) = v else { return None };
    let text = match o.get("text") {
        Some(serde_json::Value::String(s)) => s.clone(),
        None => String::new(),
        Some(_) => return None,
    };
    let files = match o.get("files") {
        Some(serde_json::Value::Array(a)) => a.iter().map(|x| x.as_str().map(str::to_owned)).collect::<Option<Vec<_>>>()?,
        None => Vec::new(),
        Some(_) => return None,
    };
    let ms = o.get("ms").and_then(|x| x.as_i64()).unwrap_or(0);
    let mut e = Entry { text, files, ms };
    e.clamp();
    (!e.is_empty()).then_some(e)
}

fn entries_of(v: Option<&serde_json::Value>) -> BTreeMap<String, Entry> {
    let mut out = BTreeMap::new();
    if let Some(serde_json::Value::Object(m)) = v {
        for (k, x) in m {
            if let Some(e) = entry_of(x) {
                out.insert(k.clone(), e);
            }
        }
    }
    out
}

/// 読む。無い・壊れている時は空（起動を止めない）。項目ごとに読み、壊れた項目だけ捨てる。
pub fn load(path: &Path) -> DraftFile {
    let Some(map) = crate::bad_file::read_object(path) else {
        return DraftFile::default();
    };
    let mut f = DraftFile { version: 1, sessions: entries_of(map.get("sessions")), forms: entries_of(map.get("forms")) };
    f.trim();
    f
}

/// 書く（同じフォルダの一時ファイルへ書き、`sync_all` でディスクへ出してから入れ替える）。
pub fn save(path: &Path, f: &DraftFile) -> std::io::Result<()> {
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

/// 画面が今持っている書きかけ（会話の id → (字, 添付の道)）。
pub type LiveSessions = BTreeMap<String, (String, Vec<String>)>;
/// 画面が今開いている書きかけの画面（鍵 → 字）。
pub type LiveForms = BTreeMap<String, String>;

/// 書きかけの控え（保存の要・不要と、書くまでの待ちを持つ）。
#[derive(Clone, Debug, Default)]
pub struct Drafts {
    /// 今の内容（次に書く物）。
    file: DraftFile,
    /// 書いていない変わりが最初に出た時刻（秒・画面の時計）。None なら書く物は無い。
    dirty_since: Option<f64>,
    /// 起動時に読んだ添付の道で、まだ入力欄へ戻していない物（その会話を開き、添付を受けられる時に戻す）。
    pending_files: HashMap<String, Vec<String>>,
    /// 起動時に読んだ画面の書きかけで、まだその画面が開かれていない物。
    pending_forms: HashMap<String, String>,
    /// 上限で捨てた項目（鍵は (画面か, 名前)）。画面に同じ中身で残っていても入れ直さない。
    gone: HashMap<(bool, String), Entry>,
    /// 起動の時に読んだ中身（この起動で打っていない字を見分ける・書き換えない）。
    loaded: DraftFile,
}

impl Drafts {
    /// 読んだ内容から始める。字は `session_texts` で画面へ渡し、道と画面の字は、開かれた時に戻すまで控えておく。
    pub fn from_file(file: DraftFile) -> Self {
        let pending_files = file.sessions.iter().filter(|(_, e)| !e.files.is_empty()).map(|(k, e)| (k.clone(), e.files.clone())).collect();
        let pending_forms = file.forms.iter().map(|(k, e)| (k.clone(), e.text.clone())).collect();
        let loaded = file.clone();
        Self { file, dirty_since: None, pending_files, pending_forms, gone: HashMap::new(), loaded }
    }

    /// 会話の入力欄（`form` が false）・画面（true）の字が、起動の時に読んだままか。
    pub fn is_as_loaded(&self, form: bool, key: &str, text: &str) -> bool {
        let entries = if form { &self.loaded.forms } else { &self.loaded.sessions };
        entries.get(key).is_some_and(|e| e.text == text)
    }

    /// 起動時に入力欄へ戻す字（会話の id → 字・空の字は除く）。
    pub fn session_texts(&self) -> Vec<(String, String)> {
        self.file.sessions.iter().filter(|(_, e)| !e.text.is_empty()).map(|(k, e)| (k.clone(), e.text.clone())).collect()
    }

    /// 今の内容（書く物）。
    pub fn file(&self) -> &DraftFile {
        &self.file
    }

    /// その会話の、まだ戻していない添付の道を取り出す。
    pub fn take_pending_files(&mut self, sid: &str) -> Vec<String> {
        if self.pending_files.is_empty() { Vec::new() } else { self.pending_files.remove(sid).unwrap_or_default() }
    }

    /// その画面の、まだ戻していない書きかけの字を取り出す（画面が開かれた時）。
    pub fn take_pending_form(&mut self, key: &str) -> Option<String> {
        self.pending_forms.remove(key)
    }

    /// その画面の控えを置く（始まらなかった新しい会話の最初の文）。まだ戻していない控えがあれば、その前に足す。
    pub fn put_pending_form(&mut self, key: String, text: String) {
        let t = self.pending_forms.entry(key).or_default();
        if t.trim() != text.trim() {
            *t = if t.trim().is_empty() { text } else { format!("{text}\n{t}") };
        }
    }

    /// その画面の控えを捨てる（別の字がもう入る時＝控えを戻さない）。
    pub fn drop_pending_form(&mut self, key: &str) {
        self.pending_forms.remove(key);
    }

    /// 画面が今持っている物から作り直す（毎フレーム）。まだ戻していない控えも残す。内容が変わっていたら、変わった項目の時刻を `now_ms` にして、書く待ちを始める。
    pub fn update(&mut self, now: f64, now_ms: i64, sessions: &LiveSessions, forms: &LiveForms) {
        let mut next = DraftFile { version: 1, ..DraftFile::default() };
        for (sid, (text, files)) in sessions {
            next.sessions.insert(sid.clone(), Entry { text: text.clone(), files: files.clone(), ms: 0 });
        }
        for (sid, files) in &self.pending_files {
            // 画面の持つ道が無い会話は、まだ戻していない控えの道を残す
            let e = next.sessions.entry(sid.clone()).or_default();
            if e.files.is_empty() {
                e.files = files.clone();
            }
        }
        for (key, text) in forms {
            next.forms.insert(key.clone(), Entry { text: text.clone(), files: Vec::new(), ms: 0 });
        }
        for (key, text) in &self.pending_forms {
            next.forms.entry(key.clone()).or_insert_with(|| Entry { text: text.clone(), files: Vec::new(), ms: 0 });
        }
        // 前に上限で捨てた物が、同じ中身のまま画面に残っていても、また新しい物として入れない（入れると毎回、別の古い物が捨てられて書き続ける）
        let mut gone = std::mem::take(&mut self.gone);
        let mut keep_gone = HashMap::new();
        let mut stamp = |is_form: bool, new: &mut BTreeMap<String, Entry>, old: &BTreeMap<String, Entry>| {
            new.retain(|k, e| {
                e.clamp();
                if e.is_empty() {
                    return false;
                }
                match gone.remove(&(is_form, k.clone())) {
                    Some(g) if g.same(e) => {
                        keep_gone.insert((is_form, k.clone()), g);
                        false
                    }
                    _ => true,
                }
            });
            for (k, e) in new.iter_mut() {
                e.ms = match old.get(k) {
                    Some(o) if o.same(e) => o.ms,
                    _ => now_ms,
                };
            }
        };
        stamp(false, &mut next.sessions, &self.file.sessions);
        stamp(true, &mut next.forms, &self.file.forms);
        let before = next.clone();
        next.trim();
        for (k, e) in &before.sessions {
            if !next.sessions.contains_key(k) {
                keep_gone.insert((false, k.clone()), e.clone());
            }
        }
        for (k, e) in &before.forms {
            if !next.forms.contains_key(k) {
                keep_gone.insert((true, k.clone()), e.clone());
            }
        }
        self.gone = keep_gone;
        // 版の数だけが違う（読んだ物が空で、まだ何も書いていない）時は、書き直さない
        if next.sessions != self.file.sessions || next.forms != self.file.forms {
            self.file = next;
            self.dirty_since.get_or_insert(now);
        }
    }

    /// 書くまでの残り（秒）。書く物が無ければ None・もう書く時なら 0。
    pub fn wait(&self, now: f64) -> Option<f64> {
        self.dirty_since.map(|t| (t + WRITE_DELAY_SECS - now).max(0.0))
    }

    /// 今すぐ書く物があるか（待ちを見ない）。
    pub fn is_dirty(&self) -> bool {
        self.dirty_since.is_some()
    }

    /// 書けた。
    pub fn mark_written(&mut self) {
        self.dirty_since = None;
    }

    /// 書けなかった。`secs` 秒後にもう一度書く。
    pub fn retry_after(&mut self, now: f64, secs: f64) {
        self.dirty_since = Some(now + secs - WRITE_DELAY_SECS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("tact-draft-{}-{}", std::process::id(), name));
        let _ = std::fs::remove_dir_all(&d);
        d.join("own").join("tact").join("drafts.json")
    }

    fn live(items: &[(&str, &str, &[&str])]) -> LiveSessions {
        items.iter().map(|(k, t, f)| (k.to_string(), (t.to_string(), f.iter().map(|s| s.to_string()).collect()))).collect()
    }

    #[test]
    fn save_then_load_round_trips_and_leaves_no_temp_file() {
        let p = tmp("rt");
        let mut d = Drafts::default();
        let forms: LiveForms = [(FORM_NEW.to_owned(), "新しい会話の字".to_owned())].into();
        d.update(0.0, 1_000, &live(&[("a", "書きかけ", &["C:/x/y.txt"]), ("b", "もう1つ", &[])]), &forms);
        save(&p, d.file()).unwrap();
        let back = load(&p);
        assert_eq!(back.sessions.get("a"), Some(&Entry { text: "書きかけ".into(), files: vec!["C:/x/y.txt".into()], ms: 1_000 }));
        assert_eq!(back.sessions.len(), 2);
        assert_eq!(back.forms.get(FORM_NEW).map(|e| e.text.as_str()), Some("新しい会話の字"));
        assert!(!p.with_extension("json.tmp").exists(), "書いてから入れ替え＝一時ファイルは残らない");
    }

    #[test]
    fn missing_or_broken_file_is_empty_and_a_broken_entry_only_loses_itself() {
        let p = tmp("broken");
        assert!(load(&p).is_empty());
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, b"{ not json").unwrap();
        assert!(load(&p).is_empty());
        std::fs::write(&p, b"[1,2]").unwrap();
        assert!(load(&p).is_empty());
        std::fs::write(&p, r#"{"sessions":{"ok":{"text":"生きている","ms":5},"bad1":{"text":5},"bad2":"x","bad3":{"text":"a","files":[1]},"empty":{"text":"  "}},"forms":{"new":{"text":"画面"},"f2":7},"future":1}"#).unwrap();
        let f = load(&p);
        assert_eq!(f.sessions.keys().collect::<Vec<_>>(), vec!["ok"], "壊れた項目・空の項目だけ捨てる");
        assert_eq!(f.forms.keys().collect::<Vec<_>>(), vec!["new"]);
    }

    #[test]
    fn writes_are_due_250ms_after_the_first_change_and_at_most_once_per_that_gap() {
        let mut d = Drafts::default();
        assert_eq!(d.wait(0.0), None, "変わりが無ければ書かない");
        d.update(1.0, 10, &live(&[("a", "あ", &[])]), &LiveForms::new());
        assert!((d.wait(1.0).unwrap() - WRITE_DELAY_SECS).abs() < 1e-9);
        // 打ち続けても、待ちは最初の変わりから数える（先へ延びない）
        d.update(1.1, 11, &live(&[("a", "あい", &[])]), &LiveForms::new());
        d.update(1.2, 12, &live(&[("a", "あいう", &[])]), &LiveForms::new());
        assert!((d.wait(1.2).unwrap() - 0.05).abs() < 1e-9);
        assert_eq!(d.wait(1.25), Some(0.0));
        d.mark_written();
        assert_eq!(d.wait(1.3), None);
        // 同じ内容のままなら、また書く必要は無い
        d.update(1.3, 13, &live(&[("a", "あいう", &[])]), &LiveForms::new());
        assert_eq!(d.wait(1.3), None);
        // 次の変わりは、そこから 250ms 後
        d.update(1.3, 14, &live(&[("a", "あいうえ", &[])]), &LiveForms::new());
        assert!((d.wait(1.3).unwrap() - WRITE_DELAY_SECS).abs() < 1e-9);
        // 書けなかった時は 1 秒後にもう一度
        d.retry_after(2.0, RETRY_SECS);
        assert!((d.wait(2.0).unwrap() - RETRY_SECS).abs() < 1e-9);
    }

    #[test]
    fn unchanged_entries_keep_their_time_and_a_cleared_one_is_dropped() {
        let mut d = Drafts::default();
        d.update(0.0, 100, &live(&[("a", "あ", &[]), ("b", "い", &[])]), &LiveForms::new());
        d.update(1.0, 200, &live(&[("a", "あ", &[]), ("b", "いろ", &[])]), &LiveForms::new());
        assert_eq!(d.file().sessions["a"].ms, 100);
        assert_eq!(d.file().sessions["b"].ms, 200);
        d.update(2.0, 300, &live(&[("a", "", &[]), ("b", "いろ", &[])]), &LiveForms::new());
        assert!(!d.file().sessions.contains_key("a"), "空にしたらその会話の分を消す");
    }

    #[test]
    fn entries_are_capped_dropping_the_oldest_and_long_text_is_cut_at_a_char_boundary() {
        let mut d = Drafts::default();
        let mut l = LiveSessions::new();
        for i in 0..(MAX_ENTRIES + 5) {
            l.insert(format!("s{i:04}"), ("字".to_owned(), vec![]));
            d.update(0.0, i as i64, &l, &LiveForms::new()); // 1つずつ増やす＝後の物ほど新しい
        }
        assert_eq!(d.file().len(), MAX_ENTRIES);
        assert!(!d.file().sessions.contains_key("s0000") && d.file().sessions.contains_key(&format!("s{:04}", MAX_ENTRIES + 4)), "古い物から捨てる");
        // 捨てた物が画面に残っていても、同じ中身のままなら入れ直さず、書き続けない
        d.mark_written();
        d.update(1.0, 9_999, &l, &LiveForms::new());
        d.update(2.0, 10_000, &l, &LiveForms::new());
        assert_eq!(d.wait(2.0), None, "上限の外の物で毎回書き直さない");
        assert_eq!(d.file().len(), MAX_ENTRIES);
        // 1会話 64KB: 「字」は3バイトなので切れ目は3の倍数
        let big = "字".repeat(MAX_TEXT_BYTES / 3 + 100);
        let mut d2 = Drafts::default();
        d2.update(0.0, 1, &live(&[("a", &big, &[])]), &LiveForms::new());
        let n = d2.file().sessions["a"].text.len();
        assert!(n <= MAX_TEXT_BYTES && n > MAX_TEXT_BYTES - 3 && d2.file().sessions["a"].text.chars().all(|c| c == '字'));
        // 読む時にも同じ上限
        let p = tmp("cap");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, serde_json::json!({"sessions": {"a": {"text": big}}}).to_string()).unwrap();
        assert!(load(&p).sessions["a"].text.len() <= MAX_TEXT_BYTES);
    }

    #[test]
    fn pending_files_and_forms_are_kept_until_taken_back() {
        let f = DraftFile {
            version: 1,
            sessions: [("a".to_owned(), Entry { text: "字".into(), files: vec!["C:/f.txt".into()], ms: 5 })].into(),
            forms: [(FORM_NEW.to_owned(), Entry { text: "画面".into(), files: vec![], ms: 6 })].into(),
        };
        let mut d = Drafts::from_file(f.clone());
        assert_eq!(d.session_texts(), vec![("a".to_owned(), "字".to_owned())]);
        // 画面がまだ何も持っていなくても（会話も画面も開かれていない）、控えは消えない
        d.update(0.0, 99, &live(&[("a", "字", &[])]), &LiveForms::new());
        assert_eq!(d.file(), &f);
        assert_eq!(d.wait(0.0), None, "戻していないだけなら書き直さない");
        assert_eq!(d.take_pending_files("a"), vec!["C:/f.txt".to_owned()]);
        assert_eq!(d.take_pending_form(FORM_NEW).as_deref(), Some("画面"));
        // 戻した後に画面が空なら、控えは消える（戻した物を外したことになる）
        d.update(1.0, 100, &live(&[("a", "字", &[])]), &LiveForms::new());
        assert!(d.file().sessions["a"].files.is_empty() && d.file().forms.is_empty());
    }
}
