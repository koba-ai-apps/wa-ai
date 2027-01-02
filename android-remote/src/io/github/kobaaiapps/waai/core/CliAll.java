package io.github.kobaaiapps.waai.core;

/**
 * 一覧に出す CLI の会話の「日数」の選び（⚙「表示する CLI の会話」）と、サーバーへ言う行（Android に依らない）。
 * サーバーは caps に {@code cliallsel} を言う時だけ {@code cliall <日数>} を受ける（日数は 0・1・3・7・30＝0 は動いている会話だけ・
 * 言わないサーバーへ送ると切れる＝Out の許す行の表に caps の条件で足してある）。接続ごとに言う（つなぎ直したら言い直す）。
 */
public final class CliAll {
    private CliAll() {
    }

    /** 選べる日数（0＝動いている会話だけ＝既定）。サーバーの `CLI_ALL_CHOICES` と同じ。 */
    public static final int[] DAYS = {0, 1, 3, 7, 30};
    public static final String[] NAMES = {"動いている会話だけ", "1日以内", "3日以内", "7日以内", "30日以内"};
    public static final int DEFAULT = 0;

    /** 保存してある番号を範囲内へ（壊れた値は既定）。 */
    public static int clamp(int idx) {
        return idx < 0 || idx >= DAYS.length ? DEFAULT : idx;
    }

    /** サーバーへ言う行。 */
    public static String line(int idx) {
        return "cliall " + DAYS[clamp(idx)];
    }

    /** 送ってよい行か（Out の許す行の表・形と日数の値だけ。caps の条件は呼ぶ側）。 */
    public static boolean valid(String line) {
        if (line == null || !line.startsWith("cliall ")) return false;
        String n = line.substring(7);
        for (int d : DAYS) if (n.equals(String.valueOf(d))) return true;
        return false;
    }

    /**
     * 今の接続（which・conn）へ言い直す必要があるか。lastWhich・lastConn＝前に言った道・接続の番（-1＝言っていない）・
     * idx・lastIdx＝今の選びと前に言った選び。接続が替わったか、選びが替わったら言う。
     */
    public static boolean needs(int which, int conn, int lastWhich, int lastConn, int idx, int lastIdx) {
        return which != lastWhich || conn != lastConn || clamp(idx) != lastIdx;
    }
}
