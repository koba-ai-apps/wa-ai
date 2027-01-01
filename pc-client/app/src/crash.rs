//! 落ちた記録（つの守りの③）。PC の中にだけ残し、自分からは送らない（設定の「アプリ情報」で見て、写せる）。
//! 残すのは時刻・版・落ちた場所だけ。落ちた時の文は会話の中身が混ざりうる（字の切り損ないの文には元の字が入る）ので書かない。
use std::path::{Path, PathBuf};

/// 残す数（新しい順・1 回 1 行）。
const KEEP: usize = 5;

pub fn path(dir: &Path) -> PathBuf {
    dir.join("pc-crash.txt")
}

/// 落ちた時に dir へ残す担当を入れる（今までの担当＝標準エラーへの字は、そのまま呼ぶ）。
pub fn install(dir: PathBuf) {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let place = info.location().map_or_else(|| "?".to_owned(), |l| format!("{}:{}:{}", short(l.file()), l.line(), l.column()));
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let _ = write(&path(&dir), &format!("{} {} | {place}", stamp(secs), crate::update::version_line()));
        before(info);
    }));
}

/// 残っている記録（新しい順・無い／読めない＝空）。
pub fn read(dir: &Path) -> String {
    std::fs::read_to_string(path(dir)).unwrap_or_default()
}

fn write(file: &Path, line: &str) -> std::io::Result<()> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?; // まだ何も保存していない最初の起動で落ちた時
    }
    let old = std::fs::read_to_string(file).unwrap_or_default();
    let all: Vec<&str> = std::iter::once(line).chain(old.lines()).take(KEEP).collect();
    std::fs::write(file, all.join("\n"))
}

/// 元のファイルの道から、組んだ台の道（利用者の名前が入る）を落とす＝最後の `src` の 1 つ上から。`src` が無ければファイル名だけ。
fn short(file: &str) -> String {
    let parts: Vec<&str> = file.split(['/', '\\']).collect();
    let from = parts.iter().rposition(|p| *p == "src").map_or(parts.len() - 1, |i| i.saturating_sub(1));
    parts[from..].join("/")
}

/// UTC の時刻の字（年月日の計算は Howard Hinnant の civil_from_days）。
fn stamp(secs: u64) -> String {
    let (days, s) = ((secs / 86400) as i64 + 719_468, secs % 86400);
    let era = days / 146_097;
    let doe = days % 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{:02} {:02}:{:02}:{:02} UTC", doy - (153 * mp + 2) / 5 + 1, s / 3600, s / 60 % 60, s % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stamps_and_places_are_readable_and_carry_no_build_path() {
        assert_eq!(stamp(0), "1970-01-01 00:00:00 UTC");
        assert_eq!(stamp(1_709_210_096), "2024-02-29 12:34:56 UTC");
        assert_eq!(stamp(1_798_761_599), "2026-12-31 23:59:59 UTC");
        assert_eq!(short(r"D:\people\someone\.cargo\registry\src\index.crates.io-1\egui-0.32.0\src\ui.rs"), "egui-0.32.0/src/ui.rs");
        assert_eq!(short("app/src/ui/mod.rs"), "app/src/ui/mod.rs");
        assert_eq!(short(r"D:\people\someone\x.rs"), "x.rs");
    }

    #[test]
    fn a_real_panic_leaves_the_place_but_not_the_words() {
        let dir = std::env::temp_dir().join(format!("tact-crash-{}", std::process::id()));
        install(dir.clone()); // フォルダはまだ無い
        for _ in 0..KEEP + 2 {
            let _ = std::thread::Builder::new().name("crash-test".into()).spawn(|| panic!("ひみつの会話")).unwrap().join();
        }
        let _ = std::panic::take_hook();
        let got = read(&dir);
        std::fs::remove_file(path(&dir)).unwrap();
        std::fs::remove_dir(&dir).unwrap();
        assert!(got.lines().count() == KEEP && got.contains("src/crash.rs:"), "{got}");
        assert!(got.contains(env!("CARGO_PKG_VERSION")) && !got.contains("ひみつ"), "{got}");
    }
}
