package io.github.kobaaiapps.waai.core;

/**
 * コンテキスト（会話の文脈の使用量）を使用量と同じ細いバー（{@link UsageBar}）で出す決め（画面に依らない・試験あり）。
 * <ul>
 * <li>％＝round(使った ÷ 枠 × 100)（100 を越えてもそのまま数字に出す）・塗りは 0〜100 に丸める。</li>
 * <li>色の段: 0〜79% は藍（{@link #color}）・80% 以上は注意（黄）・90% 以上は上限間近（地の上の赤）。使用量のバーより早く赤にする（コンテキストは満ちると途中で圧縮される）。</li>
 * <li>枠（上限）が分からない種類は、％もバーも出さず「N トークン」の数だけ。</li>
 * <li>（約束 3・Claude の裏の会話は記録に枠が無い＝いつも推定）: 枠が推定（サーバーの e）でもバーは出す。使った量が 20 万を超えている時の 100 万の推定は枠が必ず 100 万＝確かな枠と同じ・
 * それ以外の推定は色を付けない灰色の塗り（黄・赤にしない）で、数字の後ろに「推定」・説明に「枠は推定です」。</li>
 * </ul>
 * サーバーが送る形（{@code ctx <番号> <使った> <枠|->}）の読み替えは {@link Side#parse} の 1 か所（枠が - か 0＝分からない）。
 */
public final class CtxBar {
    private CtxBar() {
    }

    /** 注意（黄）の入り口（%）・上限間近（赤）の入り口（%）。 */
    public static final double WAIT_FROM = 80, FAIL_FROM = 90;

    /**
     * ふつうの時の色＝藍（日本の伝統色の藍・暗い地は同じ色相で明るく）。INDIGO・INDIGO_DARK は PC 版と同じ値。
     * レトロの暗い画面は浮いた箱の地が明るく INDIGO_DARK が 3:1 に届かない＝同じ色相のまま明るくした INDIGO_DARK_RAISED。
     */
    public static final int INDIGO = 0xFF165E83, INDIGO_DARK = 0xFF3E80A3, INDIGO_DARK_RAISED = 0xFF558FAE;

    /**
     * コンテキストの輪と「詳細」のバーの色（色の決めはここだけ・地との差 3:1 以上は試験が確かめる）: 段 NORMAL は藍・
     * 赤は地の上の赤（hotText。帯の塗りの bad は暗い地に沈む）・黄と灰色はスキンの段の色。
     */
    public static int color(SkinTable.Roles r, int step) {
        if (step == UsageBar.NORMAL) return !r.dark ? INDIGO : r.bevel ? INDIGO_DARK_RAISED : INDIGO_DARK;
        return step == UsageBar.FAIL ? r.hotText : UsageBar.stepColor(r, step);
    }

    /** 「詳細」のバーの枠の線の色（赤の段だけ塗りと同じ赤・ほかは使用量のバーと同じ）。 */
    public static int borderColor(SkinTable.Roles r, int step) {
        return step == UsageBar.FAIL ? color(r, step) : UsageBar.borderColor(r, step);
    }

    /** バーを出せるか（枠が分かる）。 */
    public static boolean hasBar(Side.Ctx c) {
        return c != null && c.window > 0 && c.used >= 0;   // 使った量が不明（圧縮の直後）はバー・％を出さない。ウィンドウが推定（サーバーの e）でもバーは出す（推定のままの時は灰色・isEstimate）
    }

    /** 使った量が 20 万を超えている時の 100 万の推定は、枠が必ず 100 万＝確かな枠として扱う（サーバーが x で送っても e で送っても同じ）。 */
    public static final long STD_WINDOW = 200_000, BIG_WINDOW = 1_000_000;

    /** 枠が推定のままか（推定の印 e で、20 万を超えた 100 万の確かな枠でない）。灰色の塗りと「推定」の字になる。 */
    public static boolean isEstimate(Side.Ctx c) {
        return c != null && c.estimated && !(c.window == BIG_WINDOW && c.used > STD_WINDOW);
    }

    /** ％（四捨五入）。枠が分からなければ -1。 */
    public static long percent(Side.Ctx c) {
        return hasBar(c) ? Math.round(c.used * 100.0 / c.window) : -1;
    }

    /** 塗る割合（0〜100 に丸める）。 */
    public static double fill(Side.Ctx c) {
        return hasBar(c) ? UsageBar.clamp(c.used * 100.0 / c.window) : 0;
    }

    /** 色の段（{@link UsageBar#NORMAL}・{@link UsageBar#WAIT}・{@link UsageBar#FAIL}）。丸めた ％ で決める（数字と色が食い違わない）。 */
    public static int step(Side.Ctx c) {
        if (isEstimate(c)) return UsageBar.GRAY;   // 推定のままの枠は色を付けない（黄・赤にしない）
        long p = percent(c);
        return p >= FAIL_FROM ? UsageBar.FAIL : p >= WAIT_FROM ? UsageBar.WAIT : UsageBar.NORMAL;
    }

    /** 数字の字。枠が分かれば「59%（118400 / 200000）」・分からなければ「5 トークン」・まだ来ていなければ「使用量はまだありません」。 */
    public static String text(Side.Ctx c) {
        if (c == null) return Msg.t("side.usage_unknown");
        if (!c.usedKnown()) return Msg.t("side.ctx_unused");   // 圧縮の直後＝使った量が不明（数字を作らない）
        if (!hasBar(c)) return Msg.t("side.tokens_unknown", "n", String.valueOf(c.used));
        if (isEstimate(c)) return Msg.t("side.ctx_pct_est", "p", String.valueOf(percent(c)), "used", String.valueOf(c.used), "window", String.valueOf(c.window));   // 推定のままの枠: 「推定」を添える
        return Msg.t("side.ctx_pct", "p", String.valueOf(percent(c)), "used", String.valueOf(c.used), "window", String.valueOf(c.window));
    }
}
