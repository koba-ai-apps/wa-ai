//! 保存ファイル（drafts.json・queue.json 等）の読み込み。
//! - 壊れている（読めたが形が違う）時は、隣の `<名前>.bad` へ写してから「無い物」にする。後の保存で上書きしても前の中身が残る。
//!   `.bad` は1つだけ（次に壊れた時は入れ替わる）。
//! - あるのに読めない（別のアプリが掴んでいる等）時は、少し待って読み直す。それでも読めなければ、この起動の間はそのファイルへ保存しない
//!   （中身が分からないまま上書きしない・`blocked`）。

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

/// 読み直しの回数（最初の1回を入れて）と間（合わせて 1 秒まで）。
const READ_TRIES: u32 = 5;
const READ_WAIT: Duration = Duration::from_millis(200);

/// この起動の間、保存しないファイル。
static BLOCKED: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);

/// 読めなかったので保存しないファイルか（各 store の `save` が見る）。
pub fn blocked(path: &Path) -> bool {
    BLOCKED.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|s| s.contains(path))
}

/// 置き場 `dir` に、読めなかったので保存しないファイルがある（画面が 1 回知らせる）。
pub fn blocked_in(dir: &Path) -> bool {
    BLOCKED.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|s| s.iter().any(|p| p.parent() == Some(dir)))
}

/// 隣の退避先（`drafts.json` → `drafts.json.bad`）。
pub fn bad_path(path: &Path) -> PathBuf {
    let mut p = path.as_os_str().to_owned();
    p.push(".bad");
    PathBuf::from(p)
}

/// 読んで `parse` する。ファイルが無ければ None。`parse` が None なら写しを残して None（空のファイルは残す中身が無いので写さない）。
/// 読めなければ読み直し、それでも駄目なら保存を止めて None。
pub fn read<T>(path: &Path, parse: impl FnOnce(&[u8]) -> Option<T>) -> Option<T> {
    for n in 1..=READ_TRIES {
        match std::fs::read(path) {
            Ok(b) => {
                let v = parse(&b);
                if v.is_none() && !b.is_empty() {
                    let _ = std::fs::copy(path, bad_path(path));
                }
                return v;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
            Err(_) if n < READ_TRIES => std::thread::sleep(READ_WAIT),
            Err(_) => {}
        }
    }
    BLOCKED.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default().insert(path.to_owned());
    None
}

/// 一番外が JSON のオブジェクトである保存ファイル。
pub fn read_object(path: &Path) -> Option<serde_json::Map<String, serde_json::Value>> {
    read(path, |b| serde_json::from_slice(b).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ほかのアプリが掴んでいる（共有違反）ファイル。
    #[cfg(windows)]
    fn hold(path: &Path) -> std::fs::File {
        use std::os::windows::fs::OpenOptionsExt;
        std::fs::OpenOptions::new().read(true).share_mode(0).open(path).unwrap()
    }

    #[cfg(windows)]
    #[test]
    fn a_file_another_app_holds_is_read_again_and_if_still_held_is_never_overwritten() {
        let d = std::env::temp_dir().join(format!("tact-held-file-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        // すぐ放される: 読み直して読める・保存も続ける
        let p = d.join("short.json");
        std::fs::write(&p, br#"{"a":1}"#).unwrap();
        let held = hold(&p);
        let release = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            drop(held);
        });
        assert!(read_object(&p).is_some());
        release.join().unwrap();
        assert!(!blocked(&p));
        // 掴まれたまま: 「無い物」として起動し、放された後の保存でも上書きしない
        // 読み直しの持ち時間は回数と間で決まる。実時間はウイルス対策の読み等で延びる（組み立ての最中の実測で 1.6 秒）ので、
        // 下では「諦めるまで読み直した」と「止まらない」だけを見る
        assert!(READ_WAIT * (READ_TRIES - 1) <= Duration::from_secs(1), "読み直しは合わせて 1 秒まで");
        // 保存ファイルごとの（読む, 書く）
        type Case = (&'static str, fn(&Path), fn(&Path));
        let cases: [Case; 6] = [
            ("drafts.json", |p| assert!(crate::draft_store::load(p).is_empty()), |p| crate::draft_store::save(p, &Default::default()).unwrap()),
            ("queue.json", |p| assert!(crate::queue_store::load(p).is_none()), |p| crate::queue_store::save(p, &Default::default()).unwrap()),
            ("read.json", |p| assert!(crate::read_store::load(p).marks.is_empty()), |p| crate::read_store::save(p, &Default::default()).unwrap()),
            ("panes.json", |p| assert!(crate::pane_store::load(p).is_none()), |p| {
                crate::pane_store::save(p, &serde_json::from_str(r#"{"version":1,"panes":["a"],"focus":0,"cols":[1.0],"row":0.5}"#).unwrap()).unwrap()
            }),
            ("presets.json", |p| assert!(crate::preset_store::load(p).is_empty()), |p| crate::preset_store::save(p, &[]).unwrap()),
            ("settings.json", |p| assert_eq!(crate::settings_store::load(p), crate::settings_store::Settings::default()), |p| crate::settings_store::save(p, &Default::default()).unwrap()),
        ];
        let body = r#"{"version":1,"大事な中身":true}"#.as_bytes();
        std::thread::scope(|s| {
            for (name, load, save) in cases {
                let p = d.join(name);
                s.spawn(move || {
                    std::fs::write(&p, body).unwrap();
                    let held = hold(&p);
                    let start = std::time::Instant::now();
                    load(&p);
                    let took = start.elapsed();
                    assert!(took >= READ_WAIT * (READ_TRIES - 1), "{name}: 読み直してから諦める（{took:?}）");
                    assert!(took < Duration::from_secs(30), "{name}: 読み直しが止まらない（{took:?}）");
                    drop(held); // 掴んでいたアプリが放した後の保存でも
                    save(&p);
                    assert_eq!(std::fs::read(&p).unwrap(), body, "{name}: 読めなかったファイルは上書きしない");
                    assert!(blocked(&p), "{name}");
                });
            }
        });
        // 無いファイルは今まで通り（書ける）
        let p = d.join("new.json");
        assert!(crate::queue_store::load(&p).is_none());
        crate::queue_store::save(&p, &Default::default()).unwrap();
        assert!(p.exists() && !blocked(&p));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn every_store_keeps_one_copy_of_a_broken_file_and_leaves_good_and_missing_ones_alone() {
        let d = std::env::temp_dir().join(format!("tact-bad-file-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        // 保存ファイルごとの読み込み（壊れている物は、どれも「無い物」になる）
        let loads: [(&str, fn(&Path)); 6] = [
            ("drafts.json", |p| assert!(crate::draft_store::load(p).is_empty())),
            ("queue.json", |p| assert!(crate::queue_store::load(p).is_none_or(|q| q.is_empty()))),
            ("read.json", |p| assert!(crate::read_store::load(p).marks.is_empty())),
            ("panes.json", |p| assert!(crate::pane_store::load(p).is_none())),
            ("presets.json", |p| assert!(crate::preset_store::load(p).is_empty())),
            ("settings.json", |p| assert_eq!(crate::settings_store::load(p), crate::settings_store::Settings::default())),
        ];
        for (name, load) in loads {
            let p = d.join(name);
            let bad = bad_path(&p);
            load(&p);
            assert!(!bad.exists(), "{name}: 無いファイルは何も残さない");
            std::fs::write(&p, b"{}").unwrap();
            load(&p);
            assert!(!bad.exists(), "{name}: 壊れていないファイルは写さない");
            std::fs::write(&p, "{ 途中で切れた".as_bytes()).unwrap();
            load(&p);
            assert_eq!(std::fs::read(&bad).unwrap(), "{ 途中で切れた".as_bytes(), "{name}");
            assert_eq!(std::fs::read(&p).unwrap(), "{ 途中で切れた".as_bytes(), "{name}: 元は触らない");
            // 空のファイルは、前に残した写しを潰さない
            std::fs::write(&p, b"").unwrap();
            load(&p);
            assert_eq!(std::fs::read(&bad).unwrap(), "{ 途中で切れた".as_bytes(), "{name}");
            // 次に壊れた時は入れ替わる（1つだけ）
            std::fs::write(&p, b"[1, 2]").unwrap();
            load(&p);
            assert_eq!(std::fs::read(&bad).unwrap(), b"[1, 2]", "{name}");
        }
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 12, "保存ファイルと .bad が 1 つずつ");
        let _ = std::fs::remove_dir_all(&d);
    }
}
