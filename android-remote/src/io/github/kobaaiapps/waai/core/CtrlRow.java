package io.github.kobaaiapps.waai.core;

/**
 * 「Ctrl」の列の幾何（Android に頼らない）: 頭に Shift、その横にキー。1 行に入れば 1 行・入らなければ 2 段・
 * 2 段でも入らなければ横に滑らせる。押せる大きさは 44dp を切らない。
 */
public final class CtrlRow {
    private CtrlRow() {
    }

    public static final int CELL_MIN_DP = 44, CELL_DP = 52, GAP_DP = 4, PAD_DP = 6, SHIFT_DP = 56;

    public static final class Plan {
        public final int rows, cols, cell, gap, pad, shiftW;
        /** 列の全体の幅と高さ（px）。 */
        public final int width, height;
        /** キーの所を横に滑らせる。 */
        public final boolean scroll;

        Plan(int rows, int cols, int cell, int gap, int pad, int shiftW, int width, boolean scroll) {
            this.rows = rows;
            this.cols = cols;
            this.cell = cell;
            this.gap = gap;
            this.pad = pad;
            this.shiftW = shiftW;
            this.width = width;
            this.height = rows * cell + (rows - 1) * gap + 2 * pad;
            this.scroll = scroll;
        }
    }

    /** availW＝使える幅（px）・n＝キーの数（Shift は別）・d＝1dp の px。 */
    public static Plan plan(int availW, int n, float d) {
        n = Math.max(1, n);
        int min = Math.round(CELL_MIN_DP * d), pref = Math.round(CELL_DP * d), gap = Math.round(GAP_DP * d), pad = Math.round(PAD_DP * d),
                shiftW = Math.round(SHIFT_DP * d);
        int inner = Math.max(min, availW - 2 * pad - shiftW - gap);
        int rows = n * min + (n - 1) * gap <= inner ? 1 : 2;
        int cols = rows == 1 ? n : (n + 1) / 2;
        boolean scroll = cols * min + (cols - 1) * gap > inner;
        int cell = scroll ? min : Math.max(min, Math.min(pref, (inner - (cols - 1) * gap) / cols));
        int width = Math.min(availW, 2 * pad + shiftW + gap + cols * cell + (cols - 1) * gap);
        return new Plan(rows, cols, cell, gap, pad, shiftW, width, scroll);
    }
}
