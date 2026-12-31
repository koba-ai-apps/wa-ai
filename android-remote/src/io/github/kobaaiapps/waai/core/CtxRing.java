package io.github.kobaaiapps.waai.core;

/**
 * 会話の頭の「コンテキストの輪」の出し方の決め（画面に依らない・試験あり）。
 * 色の段と ％ は {@link CtxBar} のまま（80% 黄・90% 赤・推定は灰色・20 万を超えた 100 万は確か）。
 * <ul>
 * <li>枠が分かる: 使った割合だけ輪を塗り、真ん中に ％ の数（% の字は無し）。</li>
 * <li>枠が分からない: 輪は塗らず、真ん中に量（「120k」「1.2M」）。</li>
 * <li>使った量がまだ分からない: 空の輪に「–」。</li>
 * <li>サーバーがサイドバーを言わない（古い）・その種類の表の side に ctx が無い: 出さない。</li>
 * </ul>
 */
public final class CtxRing {
    private CtxRing() {
    }

    public static final int EMPTY = 1, AMOUNT = 2, RING = 3;

    /** 量が分からない時の真ん中の字。 */
    public static final String NONE = "–";

    /** 出す形。desc は長押し・読み上げの説明。 */
    public static final class Look {
        public final int mode, step;
        /** 塗る割合（0〜100・RING の時だけ）。 */
        public final double fill;
        public final String center, desc;

        Look(int mode, double fill, int step, String center, String desc) {
            this.mode = mode;
            this.fill = fill;
            this.step = step;
            this.center = center;
            this.desc = desc;
        }

        /** 描き直さなくてよいか。 */
        public boolean same(Look o) {
            return o != null && mode == o.mode && step == o.step && fill == o.fill && center.equals(o.center) && desc.equals(o.desc);
        }
    }

    /** 出さない時は null。sideOk＝サーバーがサイドバーを言った・kindHasCtx＝{@link Side#ctxShown}・c＝今の会話の分（まだ無ければ null）。 */
    public static Look of(boolean sideOk, boolean kindHasCtx, Side.Ctx c) {
        if (!sideOk || !kindHasCtx) return null;
        if (c == null || !c.usedKnown()) return new Look(EMPTY, 0, UsageBar.NORMAL, NONE, Msg.t("ctxr.none"));
        if (!CtxBar.hasBar(c)) return new Look(AMOUNT, 0, UsageBar.NORMAL, amount(c.used), Msg.t("ctxr.amount", "n", amount(c.used)));
        String p = String.valueOf(CtxBar.percent(c));
        String desc = Msg.t("ctxr.pct", "p", p, "used", amount(c.used), "window", amount(c.window));
        if (CtxBar.isEstimate(c)) desc += Msg.t("ctxr.est");
        return new Look(RING, CtxBar.fill(c), CtxBar.step(c), p, desc);
    }

    /** 量の短い字: 999 まではそのまま・千は「120k」・百万は「1.2M」（端数が 0 なら「1M」）。 */
    public static String amount(long n) {
        if (n < 1000) return String.valueOf(n);
        long k = Math.round(n / 1000.0);
        if (k < 1000) return k + "k";
        long t = Math.round(n / 100000.0);
        return (t % 10 == 0 ? String.valueOf(t / 10) : t / 10 + "." + t % 10) + "M";
    }
}
