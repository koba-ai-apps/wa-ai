package io.github.kobaaiapps.waai.core;

/**
 * 会話の入力欄の字の決め（Android に依らない・試験は ComposerTest）。
 * <ul>
 * <li>: 送信はいつも「↑」・止めるは左の別のボタン。作業中に送信を押しても断らない
 *     （Claude のアプリの会話は「後で送る」＝欄の文を応答の後に送る・CLI の会話はスマホで預かって区切りの後に送る）。</li>
 * <li>: 案内文は 1 行（「🎤で声」「灰色の候補」の造語をやめる）・補足は欄の下の小さな字（会話の種類で決まる物だけ）。</li>
 * </ul>
 */
public final class ComposerText {
    private ComposerText() {
    }

    /** 欄の今の形（案内文を決める）。 */
    public enum Mode { NEW, BUSY, CODEX, AGY, CLI, CLI_SLOW, AGENT, APP }

    /** 作業中の案内（止める・後で送る・預かりのどれでも同じ 1 行）。 */
    public static String BUSY_HINT() {
        return Msg.t("composer.busy");
    }
    /** 作業中の案内が 1 行に入らない狭い欄で出す短い字。 */
    public static String BUSY_SHORT() {
        return Msg.t("composer.busy_short");
    }
    /** 預かり・後で送るのカードの題。 */
    public static String HELD_TITLE() {
        return Msg.t("composer.held_title");
    }
    /** Claude のアプリの会話の「後で送る」のカードの字（文は欄に残ったまま）。 */
    public static String LATER_CARD() {
        return Msg.t("composer.later_card");
    }

    /** 案内文（欄が空の時の薄い字・1 行）。agent＝新しい会話の AI の名前（NEW の時だけ使う）。 */
    public static String hint(Mode m, String agent) {
        switch (m) {
            case NEW: return Msg.t("cmp.new", "ai", agent == null || agent.isEmpty() ? "AI" : agent);
            case BUSY: return BUSY_HINT();
            case CODEX: return Msg.t("cmp.codex");
            case AGY: return Msg.t("cmp.agy");
            case CLI: case CLI_SLOW: return Msg.t("cmp.cli");
            default: return Msg.t("cmp.default");
        }
    }

    /** 欄の下の小さな補足（無ければ ""＝畳む）。作業中かどうかでは変えない（出し入れで欄が上下しない）。 */
    public static String note(Mode m) {
        switch (m) {
            case CLI_SLOW: return Msg.t("cmp.cli_slow");
            case APP: return Msg.t("cmp.app");
            default: return "";
        }
    }

    /**
     * 送信ボタンの読み上げの字（見た目はいつも「↑」）。newConv＝新しい会話の形・held＝CLI の会話で預かっている・fieldEmpty＝欄が空・
     * busyNow＝今は送れず、押すと預かる／後で送る。
     */
    public static String sendLabel(boolean newConv, boolean held, boolean fieldEmpty, boolean busyNow) {
        if (newConv) return Msg.t("ns.start");
        if (held) return Msg.t(fieldEmpty ? "cmp.held_cancel" : "cmp.held_replace");
        return busyNow ? Msg.t("pc.kind_later") : Msg.t("input.send");
    }
}
