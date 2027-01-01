import io.github.kobaaiapps.waai.core.CtxBar;
import io.github.kobaaiapps.waai.core.CtxRing;
import io.github.kobaaiapps.waai.core.Msg;
import io.github.kobaaiapps.waai.core.Side;
import io.github.kobaaiapps.waai.core.SkinTable;
import io.github.kobaaiapps.waai.core.UsageBar;
import io.github.kobaaiapps.style.Tokens;

/**
 * 会話の頭のコンテキストの輪（core/CtxRing）の出し方の決め。サーバーの ctx の行（Side.parse）から作る。
 */
public class CtxRingTest {
    static int n;

    static void eq(Object want, Object got, String what) {
        n++;
        if (want == null ? got != null : !want.equals(got)) throw new AssertionError(what + ": want " + want + " got " + got);
    }

    static final String LID = "local_00000001-0000-4000-8000-000000000001";

    /** サーバーの行（side 2 の形「ctx <番号> <使った|-> <ウィンドウ|-> <x|e|->」）。 */
    static Side.Ctx ctx(String rest) {
        return Side.parse("ctx " + LID + " " + rest).ctx;
    }

    static CtxRing.Look look(String rest) {
        return CtxRing.of(true, true, ctx(rest));
    }

    /**
     * 色: 使う全部の色（藍・黄・赤・灰）× 全部の見た目 × 明るい／暗い × 実際の地で 3:1 以上。
     * 実際の地＝頭の行の地（和紙の明るい画面は和紙の画像の地も）・レトロの浮いた箱・「詳細」のカードとバーの溝。
     */
    static void colors() {
        eq(0xFF165E83, CtxBar.INDIGO, "明るい地の藍");
        eq(0xFF3E80A3, CtxBar.INDIGO_DARK, "暗い地の藍");
        eq(0xFF558FAE, CtxBar.INDIGO_DARK_RAISED, "レトロの暗い画面の藍");
        double min = 99;
        String at = "";
        for (Tokens.Theme t : Tokens.THEMES) {
            for (int skin : SkinTable.ORDER) {
                for (boolean dark : new boolean[]{false, true}) {
                    SkinTable.Roles r = SkinTable.roles(skin, dark, t);
                    String w = t.id + " skin" + skin + (dark ? " 暗" : " 明");
                    eq(!dark ? CtxBar.INDIGO : skin == SkinTable.CLASSIC_RETRO ? CtxBar.INDIGO_DARK_RAISED : CtxBar.INDIGO_DARK,
                            CtxBar.color(r, UsageBar.NORMAL), w + " ふつうは藍");
                    eq(r.hotText, CtxBar.color(r, UsageBar.FAIL), w + " 赤は地の上の赤");
                    eq(r.warn, CtxBar.color(r, UsageBar.WAIT), w + " 黄");
                    eq(r.muted, CtxBar.color(r, UsageBar.GRAY), w + " 灰");
                    eq(CtxBar.color(r, UsageBar.FAIL), CtxBar.borderColor(r, UsageBar.FAIL), w + " バーの赤い枠");
                    eq(UsageBar.borderColor(r, UsageBar.NORMAL), CtxBar.borderColor(r, UsageBar.NORMAL), w + " ふつうの枠");
                    java.util.List<Integer> grounds = new java.util.ArrayList<>();
                    grounds.add(r.colors.bg);
                    grounds.add(UsageBar.base(r));
                    grounds.add(r.bevel ? r.bgCard : r.colors.card);
                    if (r.bevel) grounds.add(r.bgElev);
                    if (r.washi) grounds.add(0xFFF3EFE7);   // 和紙の画像の地
                    for (int step : new int[]{UsageBar.NORMAL, UsageBar.WAIT, UsageBar.FAIL, UsageBar.GRAY}) {
                        for (int bg : grounds) {
                            double k = Tokens.contrast(CtxBar.color(r, step), bg);
                            eq(true, k >= 3.0, w + " 段" + step + " と地の差 3:1（" + k + "）");
                            if (k < min) {
                                min = k;
                                at = w + " 段" + step;
                            }
                        }
                    }
                }
            }
        }
        System.out.println("輪の色と地の差の最小 " + String.format(java.util.Locale.ROOT, "%.2f", min) + ":1（" + at + "）");
    }

    public static void main(String[] args) {
        Msg.force(false);
        colors();
        // 出さない: サーバーがサイドバーを言わない・その種類の表に ctx が無い
        eq(null, CtxRing.of(false, true, ctx("420000 1000000 x")), "古い受け口");
        eq(null, CtxRing.of(true, false, ctx("420000 1000000 x")), "ctx の無い種類");
        eq(null, CtxRing.of(false, false, null), "どちらも無い");
        // まだ分からない: 空の輪に –
        for (CtxRing.Look l : new CtxRing.Look[]{CtxRing.of(true, true, null), look("- 1000000 x"), look("- - -")}) {
            eq(CtxRing.EMPTY, l.mode, "量が分からない");
            eq("–", l.center, "量が分からない時の字");
            eq(0.0, l.fill, "塗らない");
            eq("コンテキスト 使用量はまだありません", l.desc, "説明");
        }
        // 枠が分かる: 割合を塗り・真ん中は ％ の数（% の字は無し）
        CtxRing.Look l = look("420000 1000000 x");
        eq(CtxRing.RING, l.mode, "輪");
        eq("42", l.center, "％ の数");
        eq(42.0, l.fill, "塗る割合");
        eq(UsageBar.NORMAL, l.step, "ふつう");
        eq("コンテキスト 42%（420k / 1M）", l.desc, "説明");
        eq(UsageBar.NORMAL, look("790000 1000000 x").step, "79% はふつう");
        eq(UsageBar.WAIT, look("800000 1000000 x").step, "80% は黄");
        eq(UsageBar.WAIT, look("890000 1000000 x").step, "89% は黄");
        eq(UsageBar.FAIL, look("900000 1000000 x").step, "90% は赤");
        eq(100.0, look("1200000 1000000 x").fill, "塗りは 100 まで");
        eq("120", look("1200000 1000000 x").center, "数は越えたまま");
        // 推定は灰色・説明に添える。20 万を超えた 100 万の推定は確か
        l = look("190000 200000 e");
        eq(UsageBar.GRAY, l.step, "推定は灰色");
        eq("95", l.center, "推定でも数を出す");
        eq("コンテキスト 95%（190k / 200k）・上限は推定です", l.desc, "推定の説明");
        eq(UsageBar.FAIL, look("950000 1000000 e").step, "20 万を超えた 100 万は確か");
        // 枠が分からない: 塗らずに量
        l = look("120000 - -");
        eq(CtxRing.AMOUNT, l.mode, "量だけ");
        eq("120k", l.center, "量の字");
        eq(0.0, l.fill, "塗らない");
        eq("コンテキスト 120k", l.desc, "量の説明");
        eq("1.2M", look("1200000 - -").center, "百万");
        // 量の字
        String[][] cases = {{"0", "0"}, {"999", "999"}, {"1000", "1k"}, {"1499", "1k"}, {"1500", "2k"}, {"420000", "420k"}, {"999499", "999k"},
                {"999500", "1M"}, {"1000000", "1M"}, {"1049999", "1M"}, {"1050000", "1.1M"}, {"1200000", "1.2M"}, {"12000000", "12M"}};
        for (String[] c : cases) eq(c[1], CtxRing.amount(Long.parseLong(c[0])), "量の字 " + c[0]);
        // 同じ中身は描き直さない
        eq(true, look("420000 1000000 x").same(look("420000 1000000 x")), "同じ");
        eq(false, look("420000 1000000 x").same(look("430000 1000000 x")), "違う");
        eq(false, look("420000 1000000 x").same(null), "無いのと違う");
        // English
        Msg.force(true);
        eq("Context 42% (420k / 1M)", look("420000 1000000 x").desc, "English の説明");
        eq("Context 95% (190k / 200k) · the limit is estimated", look("190000 200000 e").desc, "English の推定");
        eq("Context 120k", look("120000 - -").desc, "English の量");
        eq("Context: no usage yet", CtxRing.of(true, true, null).desc, "English のまだ");
        Msg.force(false);
        System.out.println("CtxRingTest ok（" + n + "）");
    }
}
