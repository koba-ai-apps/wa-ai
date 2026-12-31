package io.github.kobaaiapps.waai.core;

/**
 * 使用量の各枠（「週 61%」）の裏に、割合ぶん
 * 左から薄く塗るバーの<b>決め</b>（画面に依らない・試験あり）。描くのは StatusBar の ChipSpan。
 * <ul>
 * <li>幅: 0% は塗らない・0% 超は最小 minPx（小さい値でも「動いている」と分かる）・100% 以上は全幅（割合は 0〜100 に丸める）。</li>
 * <li>色の段: 0〜79% はスキンの強め（accent）・80〜94% は注意（warn）・95% 以上は上限間近（bad）＋枠線も bad。</li>
 * <li>濃さ: 地に混ぜる割合（明るい画面は 19%・和紙は地の風合いを残して 17%・暗い画面は沈むので 30%・注意／上限間近は 22〜35%）。PC 版（skin.rs の usage_fill_alpha）と同じ値。</li>
 * <li>字: 段に関わらず本文の色（fg）＝塗りの上でも地の上でも 4.5:1 以上。段は塗りと枠線の色で見せる。等幅数字は使わない（最小幅で揺れを抑える）。</li>
 * </ul>
 * 形はスキンで決める（和紙＝角の大きい・フラット暖色＝中くらいの角・レトロ＝角なしの凹みの溝）。
 */
public final class UsageBar {
    private UsageBar() {
    }

    /** GRAY＝色を付けない灰色の塗り（コンテキストの枠が推定の時・黄・赤にしない）。 */
    public static final int NORMAL = 0, WAIT = 1, FAIL = 2, GRAY = 3;

    /** 注意の入り口（%）・上限間近の入り口（%）。 */
    public static final double WAIT_FROM = 80, FAIL_FROM = 95;

    /** 塗りの濃さの上限（地に混ぜる割合）。 */
    public static final float ALPHA_MAX = 0.35f;

    /** 割合 → 色の段。 */
    public static int step(double pct) {
        return pct >= FAIL_FROM ? FAIL : pct >= WAIT_FROM ? WAIT : NORMAL;
    }

    /** 割合（0〜100 に丸める）。数でない・負は 0。 */
    public static double clamp(double pct) {
        return Double.isNaN(pct) || pct < 0 ? 0 : pct > 100 ? 100 : pct;
    }

    /**
     * 塗る幅（px）。innerW＝塗れる全幅・minPx＝0% 超の最小（全幅より大きければ全幅）。0% は 0。
     */
    public static int fillPx(double pct, int innerW, int minPx) {
        double p = clamp(pct);
        if (p <= 0 || innerW <= 0) return 0;
        int w = (int) Math.round(innerW * p / 100.0);
        return Math.max(Math.min(minPx, innerW), Math.min(w, innerW));
    }

    /** 塗りの濃さ（地に混ぜる割合・0〜ALPHA_MAX）。 */
    public static float alpha(SkinTable.Roles r, int step) {
        boolean dark = r.dark, washi = r.legacy;
        float a;
        switch (step) {
            case FAIL:
                a = dark ? 0.35f : 0.24f;
                break;
            case WAIT:
                a = dark ? 0.31f : 0.22f;
                break;
            default:
                a = dark ? 0.30f : washi ? 0.17f : 0.19f;
        }
        return Math.min(a, ALPHA_MAX);
    }

    /** 段の色（塗り・縁取りの元）。 */
    public static int stepColor(SkinTable.Roles r, int step) {
        return step == FAIL ? r.bad : step == WAIT ? r.warn : step == GRAY ? r.muted : r.accent;
    }

    /** 全幅の地（未達の所の色＝PC 版の bg_input と同じ。レトロや和紙の明るい面でもバーの枠が沈まない）。 */
    public static int base(SkinTable.Roles r) {
        return r.bgInput;
    }

    /** 塗りの色（地に段の色を濃さぶん混ぜた不透明色）。 */
    public static int fillColor(SkinTable.Roles r, int step) {
        return SkinTable.mix(stepColor(r, step), base(r), alpha(r, step));
    }

    /** 塗りの右端の細い線（段の色を 50% 地に混ぜた色＝PC 版と同じ）。 */
    public static int edgeColor(SkinTable.Roles r, int step) {
        return SkinTable.mix(stepColor(r, step), base(r), 0.5f);
    }

    /** 枠の線の色（上限間近だけ bad・ほかは地の枠 borderSub）。 */
    public static int borderColor(SkinTable.Roles r, int step) {
        return step == FAIL ? r.bad : r.borderSub;
    }

    /** 角の丸み（dp）。和紙 7・フラット暖色 5・レトロ 0（凹みの溝）。 */
    public static float radiusDp(SkinTable.Roles r) {
        return r.bevel ? 0f : r.legacy ? 7f : 5f;
    }

    /** 字の色＝段に関わらず本文の色（fg・塗りの上でも地の上でも 4.5:1 以上は試験が確かめる）。 */
    public static int textColor(SkinTable.Roles r) {
        return r.fg;
    }

    /** 0% 超の塗りの最小の幅（dp・PC 版の USAGE_FILL_MIN と同じ 3）。 */
    public static final float MIN_FILL_DP = 3f;
}
