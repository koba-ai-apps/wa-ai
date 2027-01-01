import java.util.Arrays;

import io.github.kobaaiapps.waai.core.RowFit;

/** 横 1 行の見出しを枠に収める決め（core/RowFit）の試験。 */
public class RowFitTest {
    static int n;

    static void eq(Object want, Object got, String what) {
        n++;
        if (want == null ? got != null : !want.equals(got)) throw new AssertionError(what + ": want " + want + " got " + got);
    }

    static String pick(int avail) {
        return Arrays.toString(RowFit.pick(avail, new int[][]{{300, 200, 100}, {240, 160, 100}}));
    }

    public static void main(String[] args) {
        eq("[0, 0]", pick(540), "入れば長い字");
        eq("[1, 0]", pick(539), "まず左を短く");
        eq("[1, 1]", pick(439), "次に右を短く");
        eq("[2, 1]", pick(359), "短くしても入らなければ左を絵に");
        eq("[2, 2]", pick(259), "両方絵");
        eq("[2, 2]", pick(10), "それ以上は縮めない");

        // 名前が全部入る: 何も替えない
        RowFit.Head h = RowFit.head(1000, 300, 200, 350, 250, 130, 100, 60, 0);
        eq(false, h.openIcon, "入れば「開く」は字");
        eq(false, h.noBadge, "件数は出す");
        eq(560, h.nameMax, "残りは名前の分");
        // 長い名前でも 6 文字は出る: 字のまま「…」
        h = RowFit.head(1000, 2000, 200, 350, 250, 130, 100, 60, 0);
        eq(false, h.openIcon, "6 文字出れば字のまま");
        eq(560, h.nameMax, "名前は残りで「…」");
        // 6 文字に足りない: 「開く」を画像に
        h = RowFit.head(700, 2000, 200, 350, 250, 130, 100, 60, 0);
        eq(true, h.openIcon, "狭ければ絵");
        eq(false, h.noBadge, "件数はまだ出す");
        eq(290, h.nameMax, "絵にした分が名前へ");
        // 3 文字にも足りない: 件数、次に点を隠す
        h = RowFit.head(580, 2000, 200, 350, 250, 130, 100, 60, 30);
        eq(true, h.noBadge, "件数を隠す");
        eq(false, h.noDot, "足りれば点は出す");
        h = RowFit.head(500, 2000, 200, 350, 250, 130, 100, 60, 30);
        eq(true, h.noDot, "点も隠す");
        eq(200, h.nameMax, "3 文字は必ず");
        // 短い名前（3 文字より短い）は名前の幅まで
        h = RowFit.head(400, 80, 200, 350, 250, 130, 100, 60, 0);
        eq(true, h.nameMax >= 80, "短い名前は全部出る");
        // 右のボタンの幅は必ず残る（名前に 3 文字分ある限り、合計が幅を超えない）
        for (int w = 560; w <= 1200; w += 7) {
            h = RowFit.head(w, 2000, 200, 350, 250, 130, 100, 60, 30);
            int sum = 250 + (h.openIcon ? 100 : 130) + (h.noBadge ? 0 : 60) + (h.noDot ? 0 : 30) + h.nameMax;
            eq(true, sum <= w, "幅 " + w + " に収まる（" + sum + "）");
        }
        System.out.println("RowFitTest ok（" + n + "）");
    }
}
