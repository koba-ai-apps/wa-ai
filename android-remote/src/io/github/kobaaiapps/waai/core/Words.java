package io.github.kobaaiapps.waai.core;

/**
 * 画面の共通の言葉の表（Wa-Ai の画面の・#16・#25 と提案「言葉の表を 1 か所に」）。Android に依らない（試験は WordsTest）。
 * <b>PC 版の pc-client の同じ表と字をそろえる</b>（片方だけ変えない）。許可／拒否・エフォートの呼び名と値・接続の言葉・確かめのボタンの字。
 * 中の値（allow_once・high 等）はサーバーの語のまま。画面に出す字だけをここから取る。
 */
public final class Words {
    private Words() {
    }

    // ---- 許可の答え
    public static String ALLOW() {
        return Msg.t("terms.allow");
    }
    public static String DENY() {
        return Msg.t("terms.deny");
    }
    public static String ONCE() {
        return Msg.t("terms.once");
    }
    public static String ALWAYS() {
        return Msg.t("terms.always");
    }
    public static String SESSION() {
        return Msg.t("terms.for_session");
    }
    /** 拒否で答えた後の受領の 1 行。 */
    public static String DENIED() {
        return Msg.t("terms.denied");
    }
    /** 許可で答えた後の受領の 1 行。 */
    public static String ALLOWED() {
        return Msg.t("terms.allowed");
    }

    // ---- エフォート
    public static String EFFORT() {
        return Msg.t("terms.effort");
    }
    /** サーバーの値（並びは Claude Code の段の順）。 */
    public static final String[] EFFORT_VALUES = {"low", "medium", "high", "xhigh", "max"};
    /** 画面の字（EFFORT_VALUES と同じ並び）。 */
    public static final String[] EFFORT_NAMES = {"低", "中", "高", "特高", "最大"};

    // ---- 接続
    public static String CONNECTED() {
        return Msg.t("terms.connected");
    }
    public static String RECONNECTING() {
        return Msg.t("terms.reconnecting");
    }
    public static String CANT_CONNECT() {
        return Msg.t("terms.cant_connect");
    }

    // ---- 確かめのボタン
    public static String CHANGE() {
        return Msg.t("common.change");
    }
    public static String CANCEL() {
        return Msg.t("common.cancel");
    }
    public static String DELETE() {
        return Msg.t("common.delete");
    }
    /** 消す物の 2 回押しの 1 回目の後の字（UI の決まり: 確認は 2 回押し）。 */
    public static String DELETE_ARMED() {
        return Msg.t("set.delete_again");
    }

    /** 許可の答えの種類（y・n・allow_once 等）→ ボタンの字。知らない種類はそのまま。 */
    public static String perm(String choice) {
        switch (choice == null ? "" : choice) {
            case "y": return ALLOW();
            case "n": return DENY();
            case "allow_once": return Msg.t("perm.allow_once");
            case "allow_session": return Msg.t("terms.allow_for_session");
            case "allow_always": return Msg.t("perm.allow_always");
            case "reject_once": return Msg.t("perm.deny_once");
            case "reject_always": return Msg.t("perm.deny_always");
            default: return choice;
        }
    }

    /** 答えた後の受領の 1 行（拒否の側は「拒否しました」・許可の側は「許可しました」）。 */
    public static String permDone(String choice) {
        return "n".equals(choice) || (choice != null && choice.startsWith("reject_")) ? DENIED() : ALLOWED();
    }

    /** エフォートの値 → 画面の字（low → 低・Codex の none／minimal は「なし」「最小」・知らない値はそのまま・null は「?」）。 */
    public static String effort(String v) {
        for (int i = 0; i < EFFORT_VALUES.length; i++) if (EFFORT_VALUES[i].equals(v)) return EFFORT_NAMES[i];
        if ("none".equals(v)) return Msg.t("terms.effort.none");
        if ("minimal".equals(v)) return Msg.t("terms.effort.minimal");
        return v == null ? "?" : v;
    }
}
