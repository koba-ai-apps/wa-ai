package io.github.kobaaiapps.waai.core;

import java.util.ArrayList;
import java.util.Calendar;
import java.util.List;
import java.util.TimeZone;

/**
 * 会話の流れの飛び先（目次）の読み・前／次の選び方（Android に依らない・試験あり）。PC の Wa-Ai（pc-client の ui/jump.rs）と同じ決め。
 * <ul>
 * <li>飛び先は 2 種類: 利用者の発言（kind u・1 回の頼みの始め）と、AI の返事の区切り線（kind s）。</li>
 * <li>区切り線＝返事の中の「| 🟩 **要約** 🟩 |」の形の 1 行（四角の絵文字と太字の要約だけの 1 つの欄の表）。1 つの塊に 1 つまで（最初の 1 つ）。</li>
 * <li>位置は塊の番号（流れの塊の並びの何番目か）で持つ。前へ・次へは「今、画面の一番上に見えている塊」から選ぶ。</li>
 * </ul>
 */
public final class Jump {
    private Jump() {
    }

    public static final char USER = 'u', SEP = 's';
    /** 一覧に出す 利用者の発言の頭の字数（コードポイント）。 */
    public static final int LABEL_MAX = 20;
    /** 一覧に出す区切り線の要約の字数の上限。 */
    public static final int SUMMARY_MAX = 40;

    /** 飛び先 1 つ。 */
    public static final class Target {
        /** 流れの塊の並び（Board.blocks）での番号・通しの番号・時刻（ms）。 */
        public final int index;
        public final long seq, ms;
        /** u＝利用者の発言・s＝返事の区切り線。 */
        public final char kind;
        /** u＝発言の頭 LABEL_MAX 字（1 行・空白をつめる）・s＝区切り線の要約。 */
        public final String label;
        /** s＝区切り線の絵文字（無ければ空）。 */
        public final String mark;

        Target(int index, long seq, long ms, char kind, String label, String mark) {
            this.index = index;
            this.seq = seq;
            this.ms = ms;
            this.kind = kind;
            this.label = label;
            this.mark = mark;
        }

        /** 一覧に出す字（区切り線は絵文字つき）。 */
        public String title() {
            return mark.isEmpty() ? label : mark + " " + label;
        }
    }

    /** 区切り線の読み: {絵文字, 要約}。区切り線の形でなければ null。 */
    public static String[] separator(String line) {
        if (line == null) return null;
        String s = line.trim();
        if (s.length() < 5 || s.charAt(0) != '|' || s.charAt(s.length() - 1) != '|') return null;
        String inner = s.substring(1, s.length() - 1).trim();
        if (inner.indexOf('|') >= 0) return null;   // 欄が 2 つ以上＝ふつうの表
        int a = inner.indexOf("**"), b = inner.lastIndexOf("**");
        if (a <= 0 || b <= a + 2) return null;   // 頭に絵文字が無い（太字だけの欄）・太字が閉じていない
        String mark = inner.substring(0, a).trim(), tail = inner.substring(b + 2).trim();
        String summary = inner.substring(a + 2, b).trim();
        if (summary.isEmpty() || mark.isEmpty() || plain(mark) || plain(tail)) return null;
        return new String[]{mark, summary};
    }

    /** 文字や数字を含む＝絵文字だけでない。 */
    private static boolean plain(String s) {
        for (int i = 0; i < s.length(); ) {
            int c = s.codePointAt(i);
            if (Character.isLetterOrDigit(c)) return true;
            i += Character.charCount(c);
        }
        return false;
    }

    /** 返事の本文の中で最初の区切り線（無ければ null）。 */
    public static String[] firstSeparator(String text) {
        if (text == null || text.indexOf("**") < 0) return null;
        for (String ln : text.split("\n", -1)) {
            String[] r = separator(ln);
            if (r != null) return r;
        }
        return null;
    }

    /** 字を 1 行にして（改行・連続の空白を 1 つの空白に）max 字（コードポイント）で切る（切ったら末尾に「…」）。 */
    public static String oneLine(String text, int max) {
        if (text == null) return "";
        String t = text.replaceAll("\\s+", " ").trim();
        if (t.codePointCount(0, t.length()) <= max) return t;
        return t.substring(0, t.offsetByCodePoints(0, max)) + "…";
    }

    /** 流れの塊から飛び先を作る（流れの順＝古い方から）。利用者の発言（u）と、返事（a）の中の最初の区切り線。 */
    public static List<Target> targets(List<Conv.Block> blocks) {
        List<Target> out = new ArrayList<>();
        if (blocks == null) return out;
        for (int i = 0; i < blocks.size(); i++) {
            Conv.Block b = blocks.get(i);
            if (b == null || b.text == null) continue;
            if (b.kind == 'u') {
                out.add(new Target(i, b.seq, b.ms, USER, oneLine(b.text, LABEL_MAX), ""));
            } else if (b.kind == 'a') {
                String[] sep = firstSeparator(b.text);
                if (sep != null) out.add(new Target(i, b.seq, b.ms, SEP, oneLine(sep[1], SUMMARY_MAX), sep[0]));
            }
        }
        return out;
    }

    /**
     * 「前へ」の飛び先（targets の何番目か・無ければ -1）。cur＝画面の一番上に見えている塊の番号・inside＝その塊の途中まで読み進んでいる
     * （塊の頭が画面の上に出ている）。途中にいる時は、その塊が飛び先ならその頭へ戻る。cur が負（まだ分からない）なら無し。
     */
    public static int prev(List<Target> ts, int cur, boolean inside) {
        if (ts == null || cur < 0) return -1;
        for (int i = ts.size() - 1; i >= 0; i--) {
            int at = ts.get(i).index;
            if (at < cur || (at == cur && inside)) return i;
        }
        return -1;
    }

    /** 「次へ」の飛び先（targets の何番目か・無ければ -1）。cur が負（まだ分からない）なら最初の飛び先。 */
    public static int next(List<Target> ts, int cur) {
        if (ts == null) return -1;
        for (int i = 0; i < ts.size(); i++) if (ts.get(i).index > cur) return i;
        return -1;
    }

    /** 「次の未読へ」の行き先: 最初の未読の行（Conv.rows の何番目か）・その行の最初の塊の番号・その行の最後の塊の目印（見せたら読んだ事にする）・未読の行の数。 */
    public static final class Unread {
        public final int row, block, count;
        public final ReadMarks.Anchor last;

        Unread(int row, int block, int count, ReadMarks.Anchor last) {
            this.row = row;
            this.block = block;
            this.count = count;
            this.last = last;
        }
    }

    /**
     * 「次の未読へ」の行き先（読んだ所 read の次の行・無ければ null）。読んだ所を持たない（初回＝全部既読）・全部読んだ時も null。
     * 画面へ出した行は読んだ所が先へ進む（ConvReader の測り）ので、続けて押すと未読を 1 画面ずつ順に送れる。
     */
    public static Unread nextUnread(List<Conv.Block> blocks, ReadMarks.Anchor read) {
        if (blocks == null) return null;
        int f = ReadMarks.firstUnread(blocks, read);
        if (f < 0) return null;
        List<Conv.Row> rows = Conv.rows(blocks);
        int row = OpenAnchor.rowOf(rows, f);
        if (row < 0) return null;
        Conv.Row r = rows.get(row);
        ReadMarks.Anchor last = r.tools != null ? null : ReadMarks.Anchor.of(r.block);
        for (int k = r.tools == null ? -1 : r.tools.size() - 1; k >= 0 && last == null; k--) last = ReadMarks.Anchor.of(r.tools.get(k));   // 束の終わりが時刻の無い道具でも、目印にできる最後の物
        return new Unread(row, f, ReadMarks.unreadRows(blocks, read), last);
    }

    /** 流れの右下に浮く 1 つのボタンの種類。 */
    public enum Pill {
        /** 出さない（未読が無く、一番下にいる）。 */
        NONE,
        /** 「未読 N ↓」＝押すたびに次の未読の行へ。 */
        UNREAD,
        /** 「↓ 一番下へ」＝一番下へ（また追う）。 */
        BOTTOM
    }

    /**
     * 右下の 1 つのボタン（前は「未読 N ↓」と「↓ 一番下へ」の 2 つが並んでいた）。
     * 未読がある間は「未読 N ↓」・未読が無くて一番下でない時は「↓ 一番下へ」・どちらでもなければ出さない。
     * atBottom＝一番下にいて追っている（ConvReader.following）。
     */
    public static Pill pill(int unread, boolean atBottom) {
        if (unread > 0) return Pill.UNREAD;
        return atBottom ? Pill.NONE : Pill.BOTTOM;
    }

    /** 一覧の時刻の字: 今日は「HH:mm」・それ以前は「M/d HH:mm」（tz の暦で数える）。時刻が無ければ空。 */
    public static String timeText(long ms, long now, TimeZone tz) {
        if (ms <= 0) return "";
        Calendar a = Calendar.getInstance(tz), b = Calendar.getInstance(tz);
        a.setTimeInMillis(ms);
        b.setTimeInMillis(now);
        String hm = two(a.get(Calendar.HOUR_OF_DAY)) + ":" + two(a.get(Calendar.MINUTE));
        boolean same = a.get(Calendar.YEAR) == b.get(Calendar.YEAR) && a.get(Calendar.DAY_OF_YEAR) == b.get(Calendar.DAY_OF_YEAR);
        return same ? hm : (a.get(Calendar.MONTH) + 1) + "/" + a.get(Calendar.DAY_OF_MONTH) + " " + hm;
    }

    private static String two(int v) {
        return v < 10 ? "0" + v : String.valueOf(v);
    }
}
