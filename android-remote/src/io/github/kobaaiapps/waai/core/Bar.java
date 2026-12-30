package io.github.kobaaiapps.waai.core;

import java.util.ArrayList;
import java.util.List;

/**
 * 全面の上の文字の帯（欄・🎤・◀ ▶ ⌫・⏎・Ctrl⏎）の幅の割り振りと置き場（RemoteActivity.TextBar から外へ出した・Android に頼らない）。
 * 1段が基本。横幅が足りない時（縦のスマホ）だけ2段＝上の段に欄と🎤・下の段に ◀ ▶ ⌫ ⏎ Ctrl⏎（幅の割合で横いっぱい）。
 * 子ごとに種類（kind）・望む幅（lp・px）・前の空き（gap・px）を渡す。幅は px。
 */
public final class Bar {
    private Bar() {}

    /** 種類: 隠れている・文字の欄（残りの幅）・上の段のボタン（🎤）・下の段のボタン（◀ ▶ ⌫）・⏎・Ctrl⏎。 */
    public static final int GONE = 0, FIELD = 1, TOP = 2, LOW = 3, ENTER = 4, CE = 5;

    /** 2段の時に下の段へ行く物。 */
    public static boolean lower(int kind) {
        return kind == LOW || kind == ENTER || kind == CE;
    }

    /** 1段に並べるのに要る幅（欄の下限＋見えているボタン＋間）。 */
    public static int needW(int[] kind, int[] lp, int[] gap, int fieldMin) {
        int w = fieldMin;
        for (int i = 0; i < kind.length; i++) {
            if (kind[i] == FIELD || kind[i] == GONE) continue;
            w += gap[i] + lp[i];
        }
        return w;
    }

    /**
     * 子ごとの幅（GONE は 0）。2段の下の段で足りない時は Ctrl⏎ の幅を ceMin まで守り、◀ ▶ ⌫ を先に狭める
     * （◀ ▶ ⌫ が arrowMin を切るなら ⏎ も enterMin まで）。
     */
    public static int[] widths(int W, boolean two, int[] kind, int[] lp, int[] gap, int ceMin, int arrowMin, int enterMin) {
        int n = kind.length;
        int[] w = new int[n];
        int textAt = -1, fixed = 0;
        List<Integer> low = new ArrayList<>();
        for (int i = 0; i < n; i++) {
            if (kind[i] == GONE) continue;
            if (kind[i] == FIELD) {
                textAt = i;
            } else if (two && lower(kind[i])) {
                low.add(i);
            } else {
                w[i] = lp[i];
                fixed += gap[i] + w[i];
            }
        }
        if (textAt >= 0) w[textAt] = Math.max(0, W - fixed);
        if (low.isEmpty()) return w;
        int avail = W, sum = 0, ce = -1, enter = -1;
        for (int k = 0; k < low.size(); k++) {
            int i = low.get(k);
            if (k > 0) avail -= gap[i];
            sum += lp[i];
            if (kind[i] == CE) ce = i;
            if (kind[i] == ENTER) enter = i;
        }
        avail = Math.max(0, avail);
        if (avail >= sum || ce < 0) {   // 入る＝幅の割合で横いっぱい（最後の1つで端数を取る）
            int used = 0;
            for (int k = 0; k < low.size(); k++) {
                int i = low.get(k);
                w[i] = k == low.size() - 1 ? avail - used : Math.round(lp[i] * (avail / (float) Math.max(1, sum)));
                used += w[i];
            }
            return w;
        }
        // 足りない＝Ctrl⏎ の幅を守り、◀ ▶ ⌫ を先に狭める
        w[ce] = Math.min(lp[ce], Math.max(ceMin, avail - (sum - lp[ce])));
        int rest = Math.max(0, avail - w[ce]);
        int arrows = low.size() - 1 - (enter >= 0 ? 1 : 0);
        int ew = enter >= 0 ? lp[enter] : 0;
        if (arrows > 0 && (rest - ew) / arrows < arrowMin && enter >= 0) ew = Math.max(enterMin, rest - arrows * arrowMin);
        if (enter >= 0) w[enter] = Math.min(ew, rest);
        int aw = arrows > 0 ? Math.max(0, (rest - (enter >= 0 ? w[enter] : 0)) / arrows) : 0;
        for (int i : low) if (i != ce && i != enter) w[i] = aw;
        return w;
    }

    /**
     * 子ごとの置き場 {x, y, 幅, 高さ}（GONE は null）。ws＝widths の結果。g＝2段の間。
     * flip＝⚙「上のバーを左右逆に」（欄を右・ボタンを左へ・並びも鏡に・Ctrl⏎ の前の空きはそのまま）。
     */
    public static int[][] place(int W, int H, int g, boolean two, boolean flip, int[] kind, int[] ws, int[] gap) {
        int rowH = two ? Math.max(0, (H - g) / 2) : H;
        int[][] r = new int[kind.length][];
        int x = 0, xl = 0;
        boolean firstTop = true, firstLow = true;
        for (int i = 0; i < kind.length; i++) {
            if (kind[i] == GONE) continue;
            boolean low = two && lower(kind[i]);
            if (low) {
                if (!firstLow) xl += gap[i];
                firstLow = false;
            } else {
                if (!firstTop) x += gap[i];
                firstTop = false;
            }
            int y = low ? rowH + g : 0, at = low ? xl : x, wi = Math.max(0, ws[i]);
            if (flip) at = W - at - wi;
            r[i] = new int[]{at, y, wi, rowH};
            if (low) xl += ws[i];
            else x += ws[i];
        }
        return r;
    }
}
