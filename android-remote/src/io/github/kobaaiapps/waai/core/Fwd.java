package io.github.kobaaiapps.waai.core;

import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Set;
import java.util.regex.Pattern;

/**
 * 会話の返事を別の会話へ転送する（Android に依らない）。
 * <ul>
 * <li>約束（サーバーの caps に {@link #CAP}＝xfwd がある時だけ）: スマホ → 「cfwd &lt;送り元 lid&gt; &lt;送り先 lid&gt; &lt;字 b64url&gt;」（{@link #line}・字の検査は csay と同じ＝SAY_MAX）。
 *     サーバー → 「cfwdd &lt;送り元 lid&gt; &lt;送り先 lid&gt; &lt;訳&gt;」（{@link #parse}・ok・cut（送ったが長いので末尾を切った）・queued・busy（前の転送が走っている）・full・nocan・same・denied・ほかは csay の語）。
 *     サーバーは本文の各行を「&gt; 」で引用し印を付けて送り、印と引用を足した後の長さが SAY_MAX を越えたら末尾を切る＝端末の事前の検査（{@link #tooLong}）は本文だけの 1000 字のまま。</li>
 * <li>送り先の候補（{@link #targets}）: 会話ごとの can に send がある会話だけ・今の会話は除く・並びは今の一覧の並び。</li>
 * <li>送った字は {@link #clean} で csay が通す形（改行以外の制御の字を外す）にしてから測る。</li>
 * </ul>
 */
public final class Fwd {
    private Fwd() {
    }

    /** サーバーの caps の語。 */
    public static final String CAP = "xfwd";
    /** 送れる字数（UTF-16・サーバーの SAY_MAX）。 */
    public static final int MAX = Reply.MAX_TEXT;

    private static final Pattern WORD = Pattern.compile("[a-z]{1,12}");

    /**
     * 送る字にそろえる: 改行は \n に・タブは空白 4 つに・ほかの制御の字は外す・前後の空行と後ろの空白を落とす。空（何も残らない）なら null。
     * 長さは見ない（{@link #tooLong}）。
     */
    public static String clean(String text) {
        if (text == null) return null;
        StringBuilder b = new StringBuilder(text.length());
        for (int i = 0; i < text.length(); i++) {
            char c = text.charAt(i);
            if (c == '\r') {
                if (i + 1 < text.length() && text.charAt(i + 1) == '\n') i++;
                b.append('\n');
            } else if (c == '\t') {
                b.append("    ");
            } else if (c < 0x20 && c != '\n' || c == 0x7F) {
                continue;
            } else {
                b.append(c);
            }
        }
        int s = 0;
        while (s < b.length() && b.charAt(s) == '\n') s++;
        int e = b.length();
        while (e > s && Character.isWhitespace(b.charAt(e - 1))) e--;
        String r = b.substring(s, e);
        return r.trim().isEmpty() ? null : r;
    }

    /** 整えた字が 1 度に送れる長さを越えるか（越えたら範囲を選んで送る）。 */
    public static boolean tooLong(String cleaned) {
        return cleaned != null && cleaned.length() > MAX;
    }

    /**
     * 「cfwd &lt;from&gt; &lt;to&gt; &lt;b64url&gt;」。字の検査は csay と同じ（{@link Conv#csayLine}）。from・to が形の外・同じ会話・字が空か長すぎるか制御の字が入る時は null（送らない）。
     * 呼ぶ側は先に {@link #clean} を通す。
     */
    public static String line(String from, String to, String text) {
        if (from == null || !Conv.isLid(from) || to == null || from.equals(to) || text == null || text.isEmpty()) return null;
        String s = Conv.csayLine(to, text, false);
        if (s == null) return null;
        return "cfwd " + from + " " + to + s.substring(("csay " + to).length());
    }

    /** 「cfwdd &lt;from&gt; &lt;to&gt; &lt;語&gt;」→ {from, to, 語}。形が違えば null。 */
    public static String[] parse(String line) {
        String[] p = line == null ? new String[0] : line.split(" ", -1);
        if (p.length != 4 || !p[0].equals("cfwdd") || !Conv.isLid(p[1]) || !Conv.isLid(p[2]) || !WORD.matcher(p[3]).matches()) return null;
        return new String[]{p[1], p[2], p[3]};
    }

    /** 転送の訳 → 帯の字。title＝送り先の題（表示用）。ok・queued 以外は今の csay の訳の言葉（full は預かりの字）。 */
    public static String note(String word, String title) {
        String t = title == null || title.isEmpty() ? Msg.t("words.fwd_that_chat") : title;
        switch (word == null ? "" : word) {
            case "ok": return Msg.t("words.fwd_ok", "t", t);
            case "cut": return Msg.t("words.fwd_cut", "t", t);   // サーバーが印と引用を足した後で SAY_MAX を越えた分を切った
            case "queued": return Msg.t("words.fwd_queued", "t", t);
            case "busy": return Msg.t("words.fwd_busy");   // サーバーは端末ごとに同時に 1 本まで
            case "nocan": return Msg.t("fwd.nocan");
            case "same": return Msg.t("act.fwd_same");
            case "denied": return Msg.t("fwd.denied");
            case "full": return SrvQ.saidNote("full");
            default: return Conv.sayNote(word == null ? "" : word, false, null);
        }
    }

    /** 転送が成功の知らせ（帯を成功の色にする語）か。cut＝送ったが末尾を切った。 */
    public static boolean sent(String word) {
        return "ok".equals(word) || "cut".equals(word) || "queued".equals(word);
    }

    /** 今の道のサーバーが転送を受けない（つながっていない・caps に xfwd が無い）時の帯の字。 */
    public static String NO_ROUTE() {
        return Msg.t("fwd.no_route");
    }
    /** 行は作れたが送れなかった時の帯の字。 */
    public static String DOWN() {
        return Msg.t("fwd.down");
    }

    /**
     * {@link #line} が null になった本当の訳（帯の字）。同じ会話・空・長すぎ・送れない字（制御の字）・会話の指定の形の外。line が作れる時は null。
     */
    public static String refuse(String from, String to, String text) {
        if (from == null || !Conv.isLid(from) || to == null || !Conv.isLid(to)) return Msg.t("fwd.unknown_chat");
        if (from.equals(to)) return Msg.t("act.fwd_same");
        if (text == null || text.isEmpty()) return Msg.t("fwd.nothing");
        if (text.length() > MAX) return TOO_LONG();
        return line(from, to, text) == null ? Msg.t("fwd.bad_char") : null;
    }

    /** 帯に出す長すぎた時の字。 */
    public static String TOO_LONG() {
        return Msg.t("fwd.too_long", "n", String.valueOf(MAX));
    }
    /** 候補が無い時の字。 */
    public static String NO_TARGET() {
        return Msg.t("fwd.no_target");
    }

    /** 転送先にできる会話か＝今の会話でなく・閲覧のみでなく・サーバーの can が send を言う（can が来ていない会話は送れると決めない）。 */
    public static boolean isTarget(Conv.Item it, String from) {
        if (it == null || it.lid == null || it.lid.equals(from) || !it.sendOk()) return false;
        Can.Row r = Can.of(it.lid);
        return r != null && r.has(Can.SEND);
    }

    /**
     * 送り先の候補。order＝今の一覧に出ている会話の並び（local_id）。その順に並べ、一覧に出ていない会話（絞り込みで隠れている物）は元の順で後ろへ。
     * 同じカードは 1 つだけ。
     */
    public static List<Conv.Item> targets(List<Conv.Item> items, String from, List<String> order) {
        List<Conv.Item> out = new ArrayList<>();
        if (items == null) return out;
        List<Conv.Item> ok = new ArrayList<>();
        Set<String> seen = new HashSet<>();
        for (Conv.Item it : items) if (isTarget(it, from) && seen.add(it.lid)) ok.add(it);
        Set<String> placed = new HashSet<>();
        if (order != null) {
            for (String lid : order) {
                for (Conv.Item it : ok) {
                    if (it.lid.equals(lid) && placed.add(lid)) {
                        out.add(it);
                        break;
                    }
                }
            }
        }
        for (Conv.Item it : ok) if (placed.add(it.lid)) out.add(it);
        return out;
    }
}
