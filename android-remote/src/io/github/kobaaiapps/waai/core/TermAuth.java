package io.github.kobaaiapps.waai.core;

/**
 * ターミナルを開く時の本人確認を、一度通ったら暫く求めない（Android に依らない）。
 * 設定は「毎回／5 分／15 分」（既定 5 分）。通ったのと同じ PC・同じ接続の時だけ有効で、画面が消えた（ロックした）・接続が切れた／替わった・アプリが終わった時は失効
 * （接続は鍵 {@link #key} に接続の番を入れる＝つなぎ直すと鍵が替わる・アプリが終わればこの物ごと無くなる・画面が消えたら呼ぶ側が {@link #invalidate}）。
 * 時計は呼ぶ側が渡す（SystemClock.elapsedRealtime＝眠っている間も数える）。
 */
public final class TermAuth {
    /** 設定の選び（分・0＝毎回）。 */
    public static final int[] MINUTES = {0, 5, 15};
    /** 既定の選びの番号（5 分）。 */
    public static final int DEFAULT_INDEX = 1;
    /** 設定の保存の名前（ui）。 */
    public static final String PREF = "termGraceIdx";
    /** PC ごとの「次から出さない」の名前の頭（ui）。 */
    public static final String NOWARN_PREF = "termNoWarn_";

    private String key;
    private long at = -1;

    /** 設定の値を選びの番号に直す（範囲の外は既定）。 */
    public static int clamp(int idx) {
        return idx < 0 || idx >= MINUTES.length ? DEFAULT_INDEX : idx;
    }

    /** 鍵: PC の印と接続の番（道・接続）。どれかが替われば別の鍵。 */
    public static String key(String pcId, int which, int conn) {
        return (pcId == null ? "" : pcId) + "|" + which + "|" + conn;
    }

    /** 本人確認が通った（鍵・時刻 ms）。 */
    public synchronized void ok(String key, long nowMs) {
        this.key = key;
        this.at = nowMs;
    }

    /** 今も有効か（同じ鍵・設定の分の内・分が 0 なら毎回＝いつも無効）。 */
    public synchronized boolean valid(String key, long nowMs, int minutes) {
        if (minutes <= 0 || this.key == null || key == null || !this.key.equals(key) || at < 0) return false;
        long d = nowMs - at;
        return d >= 0 && d < minutes * 60_000L;
    }

    /** 失効（画面が消えた・ロックした・設定を替えた）。 */
    public synchronized void invalidate() {
        key = null;
        at = -1;
    }

    /** 設定の文字（毎回・5 分・15 分）。 */
    public static String[] labels() {
        return new String[]{Msg.t("term.grace_every"), Msg.t("term.grace_5"), Msg.t("term.grace_15")};
    }
}
