package io.github.kobaaiapps.waai.core;

import java.util.Calendar;
import java.util.Locale;
import java.util.TimeZone;

/**
 * 日付・時刻・経過の字は全部ここ（英語切り替え・PC 版の app/src/ui/when.rs と同じ決め）。
 * 日本語は今まで通りの字。English は「Yesterday」「Dec 8」「Thu」「1 minute ago / 2 minutes ago」「in 3 days」（単数・複数は表の「.one」）。
 * 時刻は端末の時間帯（呼ぶ側が渡す）で、言葉を替えても時刻は替えない。Android に頼らない（試験は MsgTest）。
 */
public final class When {
    private When() {
    }

    private static final String[] MONTHS_EN = {"Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"};
    private static final String[] WEEK_JA = {"日", "月", "火", "水", "木", "金", "土"};
    private static final String[] WEEK_EN = {"Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"};

    private static boolean en() {
        return Msg.isEn();
    }

    /** 曜日の短い名前（Calendar.DAY_OF_WEEK の 1＝日曜〜7＝土曜 → 「火」「Tue」）。 */
    public static String weekday(int calDow) {
        int i = Math.max(0, Math.min(6, calDow - 1));
        return en() ? WEEK_EN[i] : WEEK_JA[i];
    }

    /** 月と日（月は 1〜12）→ 「1/20」・English は「Dec 20」。 */
    public static String monthDay(int month, int day) {
        return en() ? MONTHS_EN[Math.max(0, Math.min(11, month - 1))] + " " + day : month + "/" + day;
    }

    private static String hm(int h, int m) {
        return String.format(Locale.ROOT, "%02d:%02d", h, m);
    }

    /** 日付と時刻のつなぎ（日本語は空白・English は「, 」）。 */
    private static String join(String date, String time) {
        return en() ? date + ", " + time : date + " " + time;
    }

    // ---- 経過（「3 分前」）

    /**
     * 何分前（一覧の 2 行目）: 今・N 分前・N 時間前・N 日前（48 時間までは時間）。English は just now・1 minute ago・2 minutes ago・3 hours ago・2 days ago。
     */
    public static String ago(long at, long now) {
        return word(Math.max(0, now - at) / 60000, 48 * 60);
    }

    /** 何分前（「今」・「N 分前」だけ・返事のカード）。 */
    public static String agoMin(long at, long now) {
        long m = Math.max(0, now - at) / 60000;
        return m == 0 ? Msg.t("ago.now") : Msg.n("ago.min", m);
    }

    /** 使用量を読んだ時の経過（1440 分＝1 日までは時間・その先は日）。 */
    public static String agoDay(long at, long now) {
        return word(Math.max(0, now - at) / 60000, 1440);
    }

    /** m 分 → 今・N 分前・hourLimit 分までは N 時間前・それ以後は N 日前。 */
    private static String word(long m, long hourLimit) {
        if (m < 1) return Msg.t("ago.now");
        if (m < 60) return Msg.n("ago.min", m);
        if (m < hourLimit) return Msg.n("ago.hour", m / 60);
        return Msg.n("ago.day", m / 1440);
    }

    /** あと何分（枠が戻るまで）。0 分＝まもなく・1 日までは時間と分・その先は日。 */
    public static String until(long now, long at) {
        long m = Math.max(0, at - now) / 60000;
        if (m <= 0) return Msg.t("until.soon");
        if (m < 60) return Msg.n("until.min", m);
        if (m < 1440) return Msg.t("until.hm", "h", String.valueOf(m / 60), "m", String.valueOf(m % 60));
        return Msg.n("until.day", m / 1440);
    }

    /**
     * 使用量の枠が戻る言い方（1 日の内は「4時間17分後に戻る」・その先は「1/17(火) 19:59 に戻る」・過ぎていれば「戻った」）。
     * English は「resets in 4 h 17 min」・「resets Tue, Nov 17, 19:59」・「reset」。戻る時刻が無ければ null。
     */
    public static String reset(long reset, long now, TimeZone tz) {
        if (reset <= 0) return null;
        long left = reset - now;
        if (left <= 0) return Msg.t("reset.done");
        if (left < 86400000L) {
            long m = (left + 59999) / 60000;
            return m >= 60 ? Msg.t("reset.in_hm", "h", String.valueOf(m / 60), "m", String.valueOf(m % 60)) : Msg.n("reset.in_min", m);
        }
        Calendar c = Calendar.getInstance(tz, Locale.JAPAN);
        c.setTimeInMillis(reset);
        return Msg.t("reset.at", "md", monthDay(c.get(Calendar.MONTH) + 1, c.get(Calendar.DAY_OF_MONTH)), "wd", weekday(c.get(Calendar.DAY_OF_WEEK)),
                "hm", hm(c.get(Calendar.HOUR_OF_DAY), c.get(Calendar.MINUTE)));
    }

    // ---- 日付と時刻

    /** 「1/20 08:30」・English は「Dec 20, 08:30」（端末の時間帯）。 */
    public static String monthDayTime(long ms, TimeZone tz) {
        Calendar c = Calendar.getInstance(tz, Locale.JAPAN);
        c.setTimeInMillis(ms);
        return join(monthDay(c.get(Calendar.MONTH) + 1, c.get(Calendar.DAY_OF_MONTH)), hm(c.get(Calendar.HOUR_OF_DAY), c.get(Calendar.MINUTE)));
    }

    /** 「2026/12/12 14:05」・English は「Sat, Dec 12, 2026, 14:05」（作った時刻）。0 以下＝null。 */
    public static String full(long ms, TimeZone tz) {
        if (ms <= 0) return null;
        Calendar c = Calendar.getInstance(tz, Locale.JAPAN);
        c.setTimeInMillis(ms);
        int y = c.get(Calendar.YEAR), mo = c.get(Calendar.MONTH) + 1, d = c.get(Calendar.DAY_OF_MONTH);
        String time = hm(c.get(Calendar.HOUR_OF_DAY), c.get(Calendar.MINUTE));
        if (en()) return WEEK_EN[c.get(Calendar.DAY_OF_WEEK) - 1] + ", " + MONTHS_EN[mo - 1] + " " + d + ", " + y + ", " + time;
        return String.format(Locale.ROOT, "%d/%02d/%02d %s", y, mo, d, time);
    }

    /** 時計の字（「9:05」・どちらの言葉も 24 時間）。 */
    public static String clock(long ms, TimeZone tz) {
        Calendar c = Calendar.getInstance(tz, Locale.JAPAN);
        c.setTimeInMillis(ms);
        return c.get(Calendar.HOUR_OF_DAY) + ":" + String.format(Locale.ROOT, "%02d", c.get(Calendar.MINUTE));
    }

    /** 「9:05:03」（診断の時刻・どちらの言葉も同じ）。 */
    public static String clockSec(long ms, TimeZone tz) {
        return clock(ms, tz) + String.format(Locale.ROOT, ":%02d", secondOf(ms, tz));
    }

    private static int secondOf(long ms, TimeZone tz) {
        Calendar c = Calendar.getInstance(tz, Locale.JAPAN);
        c.setTimeInMillis(ms);
        return c.get(Calendar.SECOND);
    }

    /** 今日は「9:05」・昨日は「昨日 9:05」（Yesterday 9:05）・それ以前は「1/8 9:05」（Dec 8, 9:05）。 */
    public static String stamp(long ms, long now, TimeZone tz) {
        Calendar a = Calendar.getInstance(tz, Locale.JAPAN), b = Calendar.getInstance(tz, Locale.JAPAN);
        a.setTimeInMillis(now);
        b.setTimeInMillis(ms);
        String time = clock(ms, tz);
        int da = a.get(Calendar.YEAR) * 1000 + a.get(Calendar.DAY_OF_YEAR), db = b.get(Calendar.YEAR) * 1000 + b.get(Calendar.DAY_OF_YEAR);
        if (da == db) return time;
        Calendar y = (Calendar) a.clone();
        y.add(Calendar.DAY_OF_YEAR, -1);
        if (y.get(Calendar.YEAR) * 1000 + y.get(Calendar.DAY_OF_YEAR) == db) return Msg.t("when.yesterday") + " " + time;
        return join(monthDay(b.get(Calendar.MONTH) + 1, b.get(Calendar.DAY_OF_MONTH)), time);
    }

    /** 「最終接続 9:05」（今日）・「最終接続 1/8 9:05」。0 以下は「未接続」。 */
    public static String seen(long ms, long now, TimeZone tz) {
        if (ms <= 0) return Msg.t("pc.never");
        Calendar a = Calendar.getInstance(tz, Locale.JAPAN), b = Calendar.getInstance(tz, Locale.JAPAN);
        a.setTimeInMillis(now);
        b.setTimeInMillis(ms);
        boolean today = a.get(Calendar.YEAR) == b.get(Calendar.YEAR) && a.get(Calendar.DAY_OF_YEAR) == b.get(Calendar.DAY_OF_YEAR);
        String when = today ? clock(ms, tz) : join(monthDay(b.get(Calendar.MONTH) + 1, b.get(Calendar.DAY_OF_MONTH)), clock(ms, tz));
        return Msg.t("pc.seen", "when", when);
    }
}
