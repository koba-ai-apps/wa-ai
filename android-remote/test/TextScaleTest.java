import io.github.kobaaiapps.waai.core.Face;
import io.github.kobaaiapps.waai.core.TextScale;

/**
 * 字の大きさ 5 つのスライド（80〜150%・5% 刻み・既定 100%）の倍率計算と、太さのスライド（Klee One の SemiBold への替わり・縁取りの太さ）の試験。
 * 画面へ当てるのは Style（Android）＝写真で確かめる。ここは決めの部分。
 */
public class TextScaleTest {
    static int n;

    static void eq(Object want, Object got, String what) {
        n++;
        if (want == null ? got != null : !want.equals(got)) throw new AssertionError(what + ": want " + want + " got " + got);
    }

    static void ok(boolean b, String what) {
        eq(true, b, what);
    }

    public static void main(String[] a) {
        eq(100, TextScale.DEFAULT, "既定は 100%");
        eq(80, TextScale.clamp(10), "下限 80");
        eq(150, TextScale.clamp(999), "上限 150");
        eq(105, TextScale.clamp(104), "5% 刻みに丸める（104→105）");
        eq(100, TextScale.clamp(101), "5% 刻み（101→100）");
        eq(17, TextScale.scaleSp(17, 100), "100% はそのまま");
        eq(14, TextScale.scaleSp(17, 80), "80% の本文（17→13.6→14）");
        eq(26, TextScale.scaleSp(17, 150), "150% の本文（17→25.5→26）");
        eq(TextScale.MIN_SP, TextScale.scaleSp(9, 80), "小さくしても下限の字（9sp）より下にならない");
        eq(5, TextScale.KEYS.length, "大きさのスライドは 5 つ（本文・見出し・小さい字・ボタン・コード）");
        eq(5, new java.util.HashSet<>(java.util.Arrays.asList(TextScale.KEYS)).size(), "鍵は全部別");
        eq("110%", TextScale.pctText(110), "画面の字");
        eq(0, TextScale.clampWeight(-5), "太さの下限");
        eq(100, TextScale.clampWeight(500), "太さの上限");
        ok(!TextScale.useSemiBold(0) && !TextScale.useSemiBold(50) && TextScale.useSemiBold(51) && TextScale.useSemiBold(100), "50 を超えると SemiBold");
        eq(0f, TextScale.strokeEm(0, true), "標準は縁取りなし（Klee One）");
        eq(0f, TextScale.strokeEm(0, false), "標準は縁取りなし（ほか）");
        eq(0.02f, TextScale.strokeEm(50, true), "Klee One の 50 は Regular＋0.02em");
        ok(TextScale.strokeEm(51, true) < 0.001f, "SemiBold に替わった所は縁取りがほぼ無い（太さが飛ばない）");
        ok(Math.abs(TextScale.strokeEm(100, true) - 0.01f) < 1e-6f, "Klee One の最大は SemiBold＋0.01em");
        ok(Math.abs(TextScale.strokeEm(100, false) - TextScale.STROKE_MAX_EM) < 1e-6f, "ほかの書体の最大は 0.03em");
        float prev = -1;
        for (int w = 0; w <= 100; w += 5) {
            float e = TextScale.strokeEm(w, false);
            ok(e >= prev && e <= TextScale.STROKE_MAX_EM + 1e-6f, "ほかの書体は太さに従って増える（" + w + "）");
            prev = e;
        }
        eq("fonts/KleeOne-Regular.ttf", Face.asset(Face.KLEE, false), "Klee One は Regular");
        eq("fonts/KleeOne-SemiBold.ttf", Face.asset(Face.KLEE, true), "太い側は SemiBold");
        eq("fonts/KaiseiOpti-Regular.ttf", Face.asset(Face.KAISEI, true), "楷書寄りは SemiBold に替えない");
        eq(null, Face.asset(Face.STANDARD, true), "標準は同梱の書体を使わない");
        System.out.println("TextScaleTest ok（" + n + "）");
    }
}
