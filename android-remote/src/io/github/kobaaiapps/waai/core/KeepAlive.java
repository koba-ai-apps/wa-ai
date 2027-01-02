package io.github.kobaaiapps.waai.core;

import java.util.regex.Pattern;

/**
 * 裏の会話（claude --bg）の「自動で再起動」の入り切りの元
 * （Android に依らない・試験は KeepAliveTest）。台の監視（session_keepalive.sh・10 分おき）が、落ちた・閉じられた裏の会話を同じ会話で戻す。
 * <ul>
 * <li>サーバー → スマホ: caps に {@code keepalive}（その台に台本と bash が無い時は言わない）・スマホは「keepalive 1」を接続ごとに言う・
 *     会話ごとの行 {@code ka <lid> <1|0|->}（{@link #ka}＝1 入っている・0 入っていない・- この会話では出さない・変わった時だけ来る）・訳 {@code kad <lid> <ok|refused|error|nosh>}（署名つき）。</li>
 * <li>スマホ → サーバー: {@code keepalive <lid> on|off}（利用者の字は入れない・会話の番号と on/off だけ）。</li>
 * </ul>
 */
public final class KeepAlive {
    private KeepAlive() {
    }

    /** サーバーの caps の語。 */
    public static final String CAP = "keepalive";
    /** 接続ごとに 1 回言う語（言い直すとサーバーは今の全部を送り直す）。 */
    public static final String CMD_ON = CAP + " 1", CMD_OFF = CAP + " 0";

    /** この会話では出さない・入っていない・入っている。 */
    public static final int NONE = -1, OFF = 0, ON = 1;

    private static final Pattern WORD = Pattern.compile("[a-z]{1,16}");

    /** 「ka &lt;lid&gt; &lt;1|0|-&gt;」（署名を外した後）→ {lid, 状態の字（1・0・-）}。形が違えば null。 */
    public static String[] ka(String line) {
        String[] p = line == null ? new String[0] : line.split(" ", -1);
        if (p.length != 3 || !p[0].equals("ka") || !Conv.isLid(p[1]) || !(p[2].equals("1") || p[2].equals("0") || p[2].equals("-"))) return null;
        return new String[]{p[1], p[2]};
    }

    /** ka の状態の字 → NONE・OFF・ON。 */
    public static int state(String word) {
        return "1".equals(word) ? ON : "0".equals(word) ? OFF : NONE;
    }

    /** この会話に「自動で再起動」の入り切りを出すか（サーバーが言った＝caps とカードの印）。 */
    public static boolean offered(Conv.Item it, boolean capOk) {
        return capOk && it != null && it.keepalive != NONE;
    }

    public static boolean on(Conv.Item it) {
        return it != null && it.keepalive == ON;
    }

    /** 「keepalive <lid> on|off」。lid が形の外なら null（送らない）。 */
    public static String line(String lid, boolean on) {
        return lid != null && Conv.isLid(lid) ? CAP + " " + lid + (on ? " on" : " off") : null;
    }

    /** 「kad <lid> <語>」（署名を外した後）→ {lid, 語}。形が違えば null。 */
    public static String[] kad(String line) {
        String[] p = line == null ? new String[0] : line.split(" ", -1);
        if (p.length != 3 || !p[0].equals("kad") || !Conv.isLid(p[1]) || !WORD.matcher(p[2]).matches()) return null;
        return new String[]{p[1], p[2]};
    }

    // ---- 言葉（一般の用語）

    public static String MENU() {
        return Msg.t("keepalive.menu");
    }

    /** 押せる行の字（入っていれば印付き）。 */
    public static String menuLabel(boolean on) {
        return on ? Msg.t("keepalive.menu_on") : MENU();
    }

    public static String NOTE() {
        return Msg.t("keepalive.note");
    }

    public static String MARK_DESC() {
        return Msg.t("keepalive.mark_desc");
    }

    public static String OLD() {
        return Msg.t("keepalive.old");
    }

    /** 行の右の小さな印（入っている会話だけ）。 */
    public static final String MARK = "↻";

    /** 訳（on＝入れようとした／外そうとした）→ 一時の 1 行。 */
    public static String note(String word, boolean on) {
        switch (word == null ? "" : word) {
            case "ok": return Msg.t(on ? "keepalive.on_done" : "keepalive.off_done");
            case "refused": return Msg.t("keepalive.refused");
            case "nosh": return Msg.t("keepalive.nosh");
            case "error": return Msg.t("keepalive.error");
            default: return Msg.t("keepalive.fail", "w", word == null ? "" : word);
        }
    }
}
