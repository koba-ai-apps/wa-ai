package io.github.kobaaiapps.waai.core;

/**
 * 約束 17（Android に頼らない）: 画面を替える丸いボタンの置き場。root の中の px で、覚えた隅へ置く。
 * 右下・左下では、横と縦の両方が重なるカードだけを上へ避ける（列が違う・高さが違うカードには動かない）。
 * 上は画像の使える上端より上へ出さない（横向きでキーボードが出て高さが足りない時に、上の文字の帯の下へ潜らない）。
 */
public final class MonPlace {
    private MonPlace() {
    }

    /**
     * @param corner 0＝左上・1＝右上・2＝左下・3＝右下
     * @param ox 画像のパッドの左端 @param oy 画像のパッドの上端 @param width パッドの幅
     * @param top パッドの中の使える上端 @param bottom パッドの中の使える下端
     * @param side ボタンの一辺 @param gap 端との間
     * @param pills 避けるカード {left, top, right, bottom}（見えていない物は null）
     * @return {x, y}
     */
    public static int[] place(int corner, int ox, int oy, int width, int top, int bottom, int side, int gap, int[]... pills) {
        int x = (corner & 1) == 0 ? ox + gap : ox + width - gap - side;
        int min = oy + top + gap;
        int y = min;
        if ((corner & 2) != 0) {
            y = oy + bottom - gap - side;
            for (int[] p : pills) {
                if (p != null && p[0] < x + side && p[2] > x && p[1] < y + side && p[3] > y) y = p[1] - gap - side;
            }
            y = Math.max(min, y);
        }
        return new int[]{Math.max(0, x), Math.max(0, y)};
    }
}
