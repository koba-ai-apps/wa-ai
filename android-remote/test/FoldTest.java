import io.github.kobaaiapps.waai.core.FoldAnchor;

/**
 * 折りたたみを開け閉めした時の位置の守り（FoldAnchor）の試験（javac と java だけ）。
 * 開いたら押した行の上端は動かず（下へ伸びる）、閉じても上端を同じ所に置く。上端がウィンドウの上へ出ていた行を閉じたらウィンドウの上端へ寄せる。
 */
public class FoldTest {
    static int n;

    static void eq(Object want, Object got, String what) {
        n++;
        if (want == null ? got != null : !want.equals(got)) throw new AssertionError(what + ": want " + want + " got " + got);
    }

    public static void main(String[] a) {
        // 開く: 行の上端が 1000・スクロール 700 ＝ウィンドウの上から 300 の所。並べ直しても上端は 1000 のまま（下へ伸びる）→ スクロールは 700 のまま
        eq(700, FoldAnchor.scrollY(1000, 700, 1000, true, 5000), "開いたらスクロールは動かない（上端が同じ所）");
        // 上端がウィンドウの上へ出ている（長い返事を途中まで読んで押した）時も動かさない
        eq(1250, FoldAnchor.scrollY(1000, 1250, 1000, true, 5000), "上端が窓の上へ出ていても開いたら動かさない");
        // 開いて、上の行の高さが変わって上端がずれた時は、ずれた分を追う（見ている所を動かさない）
        eq(740, FoldAnchor.scrollY(1000, 700, 1040, true, 5000), "上端がずれたらそのまま追う");
        // 伸びた先がウィンドウの下を越えても、勝手に送らない（スクロール量はそのまま・上端は動かない）
        eq(700, FoldAnchor.scrollY(1000, 700, 1000, true, 9000), "窓の下を越えても自動で送らない");

        // 閉じる: 上端を同じ所に置く
        eq(700, FoldAnchor.scrollY(1000, 700, 1000, false, 5000), "閉じても上端は同じ所");
        // 上端がウィンドウの上へ出ていた長い返事を閉じた: その行の頭をウィンドウの上端へ（読んでいた返事の所に居る）
        eq(1000, FoldAnchor.scrollY(1000, 1250, 1000, false, 5000), "上端が窓の上へ出ていたら閉じた行の頭を窓の上端へ");
        // 閉じて流れが短くなり、置ける一番下を越える時は端に収める
        eq(400, FoldAnchor.scrollY(1000, 700, 1000, false, 400), "置ける範囲に収める（下）");
        // 上端が流れの頭に近い時は 0
        eq(0, FoldAnchor.scrollY(100, 0, 100, true, 5000), "上端が流れの頭に近い時は 0（上端は窓の上端のまま）");
        eq(0, FoldAnchor.scrollY(100, -50, 100, true, 5000), "負にならない");
        // 流れがウィンドウより短い（max が負・0）
        eq(0, FoldAnchor.scrollY(500, 0, 500, false, -30), "窓より短い流れは 0");
        System.out.println("FoldTest ok " + n);
    }
}
