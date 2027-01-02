package io.github.kobaaiapps.waai.core;

/**
 * 字の大きさと太さのスライドの決め（Android に依らない・試験は TextScaleTest）。
 * 大きさは 5 種類（本文・見出し・小さい字〈日時など〉・ボタンの字・コードとターミナルの字）を、それぞれ 80〜150%（5% 刻み・既定 100%）。
 * テーマ（Tokens）の字の大きさに倍率として掛ける（テーマの値は変えない＝ほかのアプリは壊れない）。
 * 太さは 0〜100（0＝標準）。Klee One では 50 までは Regular の字に細い縁取りを足して太らせ、50 を超えると SemiBold の字（同梱）に替えて、さらに少し縁取る。
 * ほかの書体（標準・楷書寄り・端末の書体・ファイル）は縁取りだけで太らせる（0〜0.03em）。等幅（コード・ターミナル）とボタンの太字には足さない。
 */
public final class TextScale {
    private TextScale() {
    }

    public static final int MIN = 80, MAX = 150, STEP = 5, DEFAULT = 100;
    public static final int BODY = 0, HEAD = 1, SMALL = 2, BUTTON = 3, CODE = 4;
    /** ui の鍵（BODY・HEAD・SMALL・BUTTON・CODE の順）。 */
    public static final String[] KEYS = {"tsBody", "tsHead", "tsSmall", "tsButton", "tsCode"};
    /** 太さの鍵・範囲・既定。 */
    public static final String WEIGHT_KEY = "faceWeight";
    public static final int WEIGHT_MAX = 100, WEIGHT_DEFAULT = 0;
    /** この太さを超えると Klee One は SemiBold の字を使う。 */
    public static final int SEMIBOLD_ABOVE = 50;
    /** 縁取りの上限（em＝字の大きさに対する太さ）。 */
    public static final float STROKE_MAX_EM = 0.03f;
    /** 字の大きさ（sp）の下限（倍率を下げても読める所）。 */
    public static final int MIN_SP = 9;

    /** 倍率（%）を範囲と刻みに直す。 */
    public static int clamp(int pct) {
        int v = Math.max(MIN, Math.min(MAX, pct));
        return MIN + Math.round((v - MIN) / (float) STEP) * STEP;
    }

    /** テーマの字の大きさ（sp）に倍率（%）を掛ける。 */
    public static int scaleSp(int sp, int pct) {
        return Math.max(MIN_SP, Math.round(sp * clamp(pct) / 100f));
    }

    /**
     * 横に並ぶ 2 つ（版と確認のボタン）を縦に積むか: 端末の字の倍率と、アプリの字の大きさ（標準の組に対する今の大きさ・appScale）を
     * 掛けた実の幅が 320dp より狭い時。
     */
    public static boolean stack(int widthDp, float fontScale, float appScale) {
        return widthDp / (fontScale * Math.max(1f, appScale)) < 320;
    }

    /** 太さを範囲に直す。 */
    public static int clampWeight(int w) {
        return Math.max(0, Math.min(WEIGHT_MAX, w));
    }

    /** Klee One で SemiBold の字を使うか。 */
    public static boolean useSemiBold(int weight) {
        return clampWeight(weight) > SEMIBOLD_ABOVE;
    }

    /**
     * 縁取りの太さ（em）。klee＝Klee One（50 までは Regular＋0〜0.02em・50 を超えると SemiBold＋0〜0.01em）・それ以外は 0〜0.03em。
     */
    public static float strokeEm(int weight, boolean klee) {
        int w = clampWeight(weight);
        if (!klee) return STROKE_MAX_EM * w / WEIGHT_MAX;
        if (w <= SEMIBOLD_ABOVE) return 0.02f * w / SEMIBOLD_ABOVE;
        return 0.01f * (w - SEMIBOLD_ABOVE) / (WEIGHT_MAX - SEMIBOLD_ABOVE);
    }

    /** 画面に出す倍率の字（「110%」）。 */
    public static String pctText(int pct) {
        return clamp(pct) + "%";
    }
}
