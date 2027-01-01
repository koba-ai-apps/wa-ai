package io.github.kobaaiapps.waai.core;

/**
 * 入力欄の真上に固定する許可・質問のカードの大きさの決め方（Android に依らない・dp で）。手本は PC 版の ui/cards.rs の `max_body`。
 * <ul>
 * <li>本文（命令・問い）は中でスクロールし、最大の高さはパネルの高さの約 4 割（{@link #BODY_PCT}）。ただし頭・入力欄・ボタンの行などを引いて、
 *     流れに {@link #KEEP_FLOW_DP} 残らないほど狭いパネル（縦 360dp・字 150%・キーボードが出た時・横向き）では、もっと小さくする。</li>
 * <li>本文に {@link #MIN_BODY_DP} も取れない時は、カードを 1 行の帯に畳む（押すと開く）。開いた後は、その問いの間だけ開いたまま。
 *     ボタンの行は本文のスクロールの外に固定する＝どの大きさでも切れない。</li>
 * </ul>
 */
public final class AskLayout {
    private AskLayout() {
    }

    /** 本文の最大の高さ＝パネルの高さの 4 割。 */
    public static final int BODY_PCT = 40;
    /** 本文にこれだけ取れなければ畳む。 */
    public static final int MIN_BODY_DP = 64;
    /** カードを出しても、流れに残しておきたい高さ。 */
    public static final int KEEP_FLOW_DP = 48;

    /**
     * 本文の最大の高さ（dp）。boardDp＝会話のパネルの高さ・otherDp＝パネルの中の本文と流れ以外の全部（頭・入力欄・ステータスバー・カードの題とボタンの行・余白）。
     * 小さくて取れない時は 0 以下にならず 0。
     */
    public static int bodyMaxDp(int boardDp, int otherDp) {
        int byFrac = boardDp * BODY_PCT / 100;
        int byRoom = boardDp - otherDp - KEEP_FLOW_DP;
        return Math.max(0, Math.min(byFrac, byRoom));
    }

    /** 本文を見せられるか（{@link #MIN_BODY_DP} 以上取れる）。 */
    public static boolean fits(int bodyMaxDp) {
        return bodyMaxDp >= MIN_BODY_DP;
    }

    /** 許可のボタンを置いてよいのは、中身が全部見えるか、この行数以上が「ほか N 行」の印と一緒に見える時。 */
    public static final int PERM_MIN_LINES = 3;
    /** 許可の本文の見え方: 全部見える・一部（印と行数を出す）・足りない（許可を置かず「内容を確かめる」）。 */
    public static final int BODY_FULL = 0, BODY_MORE = 1, BODY_OPEN = 2;

    /** totalLines＝本文の行の数（折り返した後）・fitLines＝本文の所に入る行・fitWithMark＝「ほか N 行」の印も出した時に入る行。 */
    public static int permBody(int totalLines, int fitLines, int fitWithMark) {
        if (totalLines <= fitLines) return BODY_FULL;
        return fitWithMark >= PERM_MIN_LINES ? BODY_MORE : BODY_OPEN;
    }

    /** その選び肢は許可する物か（今回だけ許可・いつも許可・y）。 */
    public static boolean allows(String choice) {
        return "y".equals(choice) || choice != null && choice.startsWith("allow");
    }

    /** 道具の名前が長い時は、後ろ（何をする道具か）を多めに残して中を「…」にする。 */
    public static String toolName(String tool, int max) {
        String t = tool == null ? "" : tool;
        if (t.length() <= max || max < 4) return t;
        int head = (max - 1) / 3, tail = max - 1 - head;
        return t.substring(0, head) + "…" + t.substring(t.length() - tail);
    }

    /** 1 行の帯に畳むか（本文が取れず、使う人がまだ開いていない）。 */
    public static boolean folded(int bodyMaxDp, boolean userOpened) {
        return !fits(bodyMaxDp) && !userOpened;
    }
}
