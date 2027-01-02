package io.github.kobaaiapps.waai.core;

/**
 * 折りたたみ（長い返事・道具の束）を開け閉めした時の、見ている位置の守り。
 * 開く: 押した行の上端を画面の同じ所に置く＝下へ伸びる（上は動かない・下の行だけ下がる）。伸びた先が画面の下を越えても勝手に送らない（読み手が送る）。
 * 閉じる: 押した行の上端を同じ所に置く。上端が画面の上へ出ていた長い返事を閉じた時は、その行の頭を画面の上端へ寄せる（別の所へ飛ばさない）。
 * 画面（ScrollView）の側は、押す前の行の上端と今のスクロール量を控え、開閉して並べ直した後の行の上端を渡して、返った量へ送る。
 */
public final class FoldAnchor {
    private FoldAnchor() {}

    /**
     * 次に置くスクロール量（px）。
     * @param topBefore 開閉する前の、押した行の上端（流れの中の位置）
     * @param scrollBefore 開閉する前のスクロール量
     * @param topAfter 開閉して並べ直した後の、その行の上端（流れの中の位置）
     * @param opening 開いた（true）か閉じた（false）か
     * @param maxScroll 置ける一番下のスクロール量（並べ直した後の流れの高さ−ウィンドウの高さ）
     */
    public static int scrollY(int topBefore, int scrollBefore, int topAfter, boolean opening, int maxScroll) {
        int screenY = topBefore - scrollBefore;   // 押した時の、行の上端のウィンドウの中での位置（負＝ウィンドウの上へ出ている）
        if (!opening && screenY < 0) screenY = 0;
        int y = topAfter - screenY;
        return Math.max(0, Math.min(Math.max(0, maxScroll), y));
    }
}
