package io.github.kobaaiapps.waai.core;

import java.util.ArrayList;
import java.util.List;

/**
 * 見出しを長押しして持ち上げて動かす時の決め（画面に依らない・試験あり）。
 * 動かす群が落ちる位置は、持ち上げた群の端が他の群の中心をどこまで越えたかで決める（上へ越えれば前・下へ越えれば後ろ）。
 * 未分類（最後の群）は動かさない・その後ろへも落とせない（呼ぶ側が群の並びに入れない）。
 */
public final class ProjOrder {
    private ProjOrder() {
    }

    /**
     * 落ちる位置。tops・heights＝今の並びの各群の上端と高さ（px・同じ座標）・from＝持ち上げた群の番号・dy＝指で動かした距離（下が正）。
     * 動かした群の進む側の端（上へなら上端・下へなら下端）が、他の群の中心を越えたらその場所に入る（0〜n-1）。
     * 中心どうしで比べると、一番端の群は動きが端で止まるので越えられず、一番上・一番下へ落とせない。
     */
    public static int target(int[] tops, int[] heights, int from, float dy) {
        int n = tops.length;
        if (n == 0 || from < 0 || from >= n) return from;
        float top = tops[from] + dy, bottom = top + heights[from];
        int to = from;
        if (dy > 0) {
            for (int j = from + 1; j < n; j++) if (bottom > tops[j] + heights[j] / 2f) to = j;
        } else if (dy < 0) {
            for (int j = from - 1; j >= 0; j--) if (top < tops[j] + heights[j] / 2f) to = j;
        }
        return to;
    }

    /** from の群を to の位置へ動かした並び（元は変えない）。 */
    public static List<String> move(List<String> ids, int from, int to) {
        List<String> out = new ArrayList<>(ids);
        if (from < 0 || from >= out.size() || to < 0 || to >= out.size() || from == to) return out;
        String id = out.remove(from);
        out.add(to, id);
        return out;
    }

    /** 動かした群の元の位置からの見た目のずらし（px）。from→to の間の群は、動かした群の高さ（＋間）ぶん逆へずれる。 */
    public static float shift(int idx, int from, int to, int draggedSpan) {
        if (from < to && idx > from && idx <= to) return -draggedSpan;
        if (from > to && idx >= to && idx < from) return draggedSpan;
        return 0f;
    }

    /** 長押しの前に指が動いた＝長押しではなくスクロール（slop＝指の揺れの許し・px）。 */
    public static boolean slipped(float dx, float dy, int slop) {
        return dx * dx + dy * dy > (float) slop * slop;
    }

    /** この並びの差（位置が変わった群の id）が無いか＝落としても何も変わらない。 */
    public static boolean same(List<String> a, List<String> b) {
        return a.equals(b);
    }
}
