//! 時刻の字（日本時間）。Unix ミリ秒 → 「12:34」「昨日 12:34」「1/8 12:34」。会話の行に乗せた時に出す時刻と、設定画面の「1/10 11:58」が使う。
//! 日付・時刻・経過の字は全部ここ（英語切り替え）。英語は「Yesterday 12:34」「Dec 8, 12:34」「2 minutes ago」「in 3 days」（単数・複数は表の `.one`）。
//! 時刻は日本時間のまま（言葉を替えても時刻は替えない）。
use pc_core::i18n::{self, Lang, t, tn};


const JST_OFFSET_SECS: i64 = 9 * 3600;

/// 英語の月の名前（短い形）。
const MONTHS_EN: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
/// 曜日の名前（日曜から）。日本語・英語。
const WEEKDAYS_JA: [&str; 7] = ["日", "月", "火", "水", "木", "金", "土"];
const WEEKDAYS_EN: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

fn en() -> bool {
    i18n::lang() == Lang::En
}

/// 日の通し番号（1970-01-01 が 0）→ 曜日の短い名前（日本語「木」・英語「Thu」）。
pub fn weekday_of_days(days: i64) -> &'static str {
    let i = (days + 4).rem_euclid(7) as usize; // 1970-01-01 は木曜
    if en() { WEEKDAYS_EN[i] } else { WEEKDAYS_JA[i] }
}


/// 「1/10」（英語は「Dec 10」）。
fn md(m: i64, d: i64) -> String {
    if en() { format!("{} {d}", MONTHS_EN[(m - 1).clamp(0, 11) as usize]) } else { format!("{m}/{d}") }
}

/// 「2026/12/10」（英語は「Dec 10, 2026」）。
fn ymd(y: i64, m: i64, d: i64) -> String {
    if en() { format!("{} {d}, {y}", MONTHS_EN[(m - 1).clamp(0, 11) as usize]) } else { format!("{y}/{m}/{d}") }
}

/// 日付と時刻のつなぎ（日本語は空白・英語は「, 」）。
fn join(date: String, hm: &str) -> String {
    if en() { format!("{date}, {hm}") } else { format!("{date} {hm}") }
}

/// Unix ミリ秒 → 日本時間の（日の通し番号・その日の秒）。
fn jst(ms: i64) -> (i64, i64) {
    let t = ms.div_euclid(1000) + JST_OFFSET_SECS;
    (t.div_euclid(86_400), t.rem_euclid(86_400))
}

/// 日の通し番号（1970-01-01 が 0）→ （年・月・日）。Howard Hinnant の civil_from_days。
fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

/// 「1/10 11:58」（日本時間・年は付けない）。設定画面の「最後につながった時刻」。
pub fn month_day_time(ms: i64) -> String {
    let (days, secs) = jst(ms);
    let (_, m, d) = civil(days);
    join(md(m, d), &format!("{:02}:{:02}", secs / 3600, secs % 3600 / 60))
}

/// 「2026/12/10 11:58」（日本時間・年つき）。右のパネルの「この会話」の「作った時刻」。
pub fn full_date_time(ms: i64) -> String {
    let (days, secs) = jst(ms);
    let (y, m, d) = civil(days);
    let hm = format!("{:02}:{:02}", secs / 3600, secs % 3600 / 60);
    // 英語は曜日を添える（Thu, Dec 10, 2026, 11:58）
    if en() { format!("{}, {}", weekday_of_days(days), join(ymd(y, m, d), &hm)) } else { join(ymd(y, m, d), &hm) }
}

/// `ms` は今（`now_ms`）の日本時間の日から何日前か（今日なら 0・未来も 0）。左の一覧の「日付別」の群分けの元。
pub fn days_ago(now_ms: i64, ms: i64) -> i64 {
    (jst(now_ms).0 - jst(ms).0).max(0)
}

/// 会話の行に乗せる時刻。今日は「12:34」・昨日は「昨日 12:34」・それ以前は「1/8 12:34」（年が違えば「2025/12/31 12:34」）。
pub fn bubble_time(now_ms: i64, ms: i64) -> String {
    let (today, _) = jst(now_ms);
    let (days, secs) = jst(ms);
    let hm = format!("{:02}:{:02}", secs / 3600, secs % 3600 / 60);
    if days == today {
        hm
    } else if days == today - 1 {
        format!("{} {hm}", t("when.yesterday"))
    } else {
        let (y, m, d) = civil(days);
        if y == civil(today).0 { join(md(m, d), &hm) } else { join(ymd(y, m, d), &hm) }
    }
}

/// 経過時間の字（「たった今」「3分前」「2時間前」「4日前」・英語は「just now」「3 minutes ago」「1 hour ago」）。未来なら「たった今」。
pub fn ago(now_ms: i64, then_ms: i64) -> String {
    let s = (now_ms - then_ms).max(0) / 1000;
    match s {
        0..=44 => t("ago.now").to_owned(),
        45..=3599 => tn("ago.min", (s / 60).max(1), &[]),
        3600..=86_399 => tn("ago.hour", s / 3600, &[]),
        _ => tn("ago.day", s / 86_400, &[]),
    }
}

/// 一覧の行の経過時間の短い字（「now」「12m」「3h」「4d」・以前は英語だけ・日本語も「今」「12m」「3h」「4d」＝題が切れない幅に収まる。
/// 詳しい時刻は行に乗せた説明に出す）。
pub fn ago_short(now_ms: i64, then_ms: i64) -> String {
    let s = (now_ms - then_ms).max(0) / 1000;
    match s {
        0..=44 => t("agos.now").to_owned(),
        45..=3599 => i18n::tf("agos.min", &[("n", &(s / 60).max(1).to_string())]),
        3600..=86_399 => i18n::tf("agos.hour", &[("n", &(s / 3600).to_string())]),
        _ => i18n::tf("agos.day", &[("n", &(s / 86_400).to_string())]),
    }
}

/// 「あと○分」の字（枠が戻るまで・「3日後」・英語は「in 3 days」）。
pub fn until(now_ms: i64, at_ms: i64) -> String {
    let m = ((at_ms - now_ms).max(0) / 60_000).max(0);
    match m {
        0 => t("until.soon").to_owned(),
        1..=59 => tn("until.min", m, &[]),
        60..=1439 => i18n::tf("until.hm", &[("h", &(m / 60).to_string()), ("m", &(m % 60).to_string())]),
        _ => tn("until.day", m / 1440, &[]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOON: i64 = 1_796_871_600_000;

    #[test]
    fn month_day_time_is_japan_time() {
        assert_eq!(month_day_time(NOON), "12/10 12:00");
        // UTC の 15:30 は日本の翌日 0:30（日付をまたぐ）
        assert_eq!(month_day_time(1_796_916_600_000), "12/11 00:30");
        assert_eq!(month_day_time(0), "1/1 09:00");
    }

    #[test]
    fn full_date_time_carries_the_year_and_days_ago_counts_japan_days() {
        assert_eq!(full_date_time(NOON), "2026/12/10 12:00");
        assert_eq!(full_date_time(1_796_916_600_000), "2026/12/11 00:30");
        assert_eq!(days_ago(NOON, NOON), 0);
        assert_eq!(days_ago(NOON, NOON - 11 * 3_600_000), 0, "同じ日の朝");
        assert_eq!(days_ago(NOON, NOON - 12 * 3_600_000 - 1), 1, "日付が替わる 0 時（日本時間）をまたぐ");
        assert_eq!(days_ago(NOON, NOON - 7 * 86_400_000), 7);
        assert_eq!(days_ago(NOON, NOON + 5 * 86_400_000), 0, "未来は今日");
    }

    #[test]
    fn today_is_the_clock_yesterday_says_so_and_older_has_the_date() {
        assert_eq!(bubble_time(NOON, NOON - 3 * 60_000), "11:57");
        assert_eq!(bubble_time(NOON, NOON + 60_000), "12:01", "今日の少し先も時刻");
        assert_eq!(bubble_time(NOON, NOON - 86_400_000), "昨日 12:00");
        assert_eq!(bubble_time(NOON, NOON - 2 * 86_400_000), "12/8 12:00");
        assert_eq!(bubble_time(NOON, NOON - 40 * 86_400_000), "10/31 12:00");
    }

    #[test]
    fn the_day_changes_at_midnight_in_japan_not_in_utc() {
        // 今が JST: JST は「昨日」・JST は今日
        let now = NOON - 11 * 3_600_000 - 50 * 60_000;
        assert_eq!(bubble_time(now, now - 20 * 60_000), "昨日 23:50");
        assert_eq!(bubble_time(now, now - 5 * 60_000), "00:05");
    }

    #[test]
    fn a_different_year_carries_the_year() {
        assert_eq!(bubble_time(NOON, NOON - 400 * 86_400_000), "2025/11/5 12:00");
        // 年の境目: 1/1 の今日から見た前年の以前は「昨日」
        let new_year_noon = NOON + 22 * 86_400_000;
        assert_eq!(bubble_time(new_year_noon, new_year_noon - 86_400_000), "昨日 12:00");
        assert_eq!(bubble_time(new_year_noon, new_year_noon - 3 * 86_400_000), "2026/12/29 12:00");
    }

    #[test]
    fn english_dates_use_months_yesterday_weekdays_plurals_and_in_days() {
        pc_core::i18n::with_lang(pc_core::i18n::Lang::En, || {
            assert_eq!(month_day_time(NOON), "Dec 10, 12:00");
            assert_eq!(full_date_time(NOON), "Thu, Dec 10, 2026, 12:00");
            assert_eq!(bubble_time(NOON, NOON - 3 * 60_000), "11:57");
            assert_eq!(bubble_time(NOON, NOON - 86_400_000), "Yesterday 12:00");
            assert_eq!(bubble_time(NOON, NOON - 2 * 86_400_000), "Dec 8, 12:00");
            assert_eq!(bubble_time(NOON, NOON - 400 * 86_400_000), "Nov 5, 2025, 12:00");
            assert_eq!(ago(NOON, NOON), "just now");
            assert_eq!(ago(NOON, NOON - 60_000), "1 minute ago");
            assert_eq!(ago(NOON, NOON - 5 * 60_000), "5 minutes ago");
            assert_eq!(ago(NOON, NOON - 3_600_000), "1 hour ago");
            assert_eq!(ago(NOON, NOON - 2 * 3_600_000), "2 hours ago");
            assert_eq!(ago(NOON, NOON - 86_400_000), "1 day ago");
            assert_eq!(ago(NOON, NOON - 3 * 86_400_000), "3 days ago");
            assert_eq!(until(NOON, NOON), "soon");
            assert_eq!(until(NOON, NOON + 60_000), "in 1 minute");
            assert_eq!(until(NOON, NOON + 5 * 60_000), "in 5 minutes");
            assert_eq!(until(NOON, NOON + 90 * 60_000), "in 1 h 30 min");
            assert_eq!(until(NOON, NOON + 3 * 86_400_000), "in 3 days");
            assert_eq!(until(NOON, NOON + 86_400_000), "in 1 day");
            // 曜日:以前は木曜
            assert_eq!(weekday_of_days(jst(NOON).0), "Thu");
        });
        // 日本語は今までの字（単数・複数の別は無い）
        assert_eq!(ago(NOON, NOON - 60_000), "1分前");
        assert_eq!(until(NOON, NOON + 3 * 86_400_000), "3日後");
        assert_eq!(until(NOON, NOON + 90 * 60_000), "1時間30分後");
        assert_eq!(weekday_of_days(jst(NOON).0), "木");
    }
}
