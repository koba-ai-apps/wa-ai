package io.github.kobaaiapps.waai.core;

/**
 * 縦のメニュー（題の「⋯」等）を使える高さに枠ごと収める決め（画面に依らない・長さは px・試験 MenuFitTest）。順に:
 * <ol>
 * <li>そのまま入ればそのまま。</li>
 * <li>余白を詰める（押せる行は 48dp を下回らない）。</li>
 * <li>対の項目（前の区切り・次の区切り等）を 1 行に左右で並べる。</li>
 * <li>それでも足りなければ中を送りにして、下に固定の行（設定）は送りの外に置く。固定の行と 1 行分も入らない高さなら全部を送りにする。</li>
 * </ol>
 * 行の高さはここで決め、画面はその高さで行を作る（測った高さと決めがずれない）。
 */
public final class MenuFit {
    private MenuFit() {
    }

    public static final int HEAD = 0, ITEM = 1, DIVIDER = 2;
    public static final int NATURAL = 0, DENSE = 1, PAIRED = 2, SCROLL = 3;
    /** 押せる行の最低の高さ・枠の上下の余白（dp）。 */
    public static final int TOUCH_DP = 48, FRAME_DP = 4;

    public static final class Plan {
        public final int level;
        /** メニュー全体の高さ（枠の余白を含む）。 */
        public final int total;
        /** 送る部分の高さ（SCROLL の時だけ・ほかは -1）。 */
        public final int scroll;
        /** SCROLL の時に下に固定する最初の行の番号（固定しない時は行の数）。 */
        public final int fixedFrom;
        /** 行ごとの高さ（左右に並べた 2 つ目は 0）。 */
        public final int[] height;
        /** 前の行と左右に並べる行。 */
        public final boolean[] joined;

        Plan(int level, int total, int scroll, int fixedFrom, int[] height, boolean[] joined) {
            this.level = level;
            this.total = total;
            this.scroll = scroll;
            this.fixedFrom = fixedFrom;
            this.height = height;
            this.joined = joined;
        }
    }

    private static int dp(float v, float density) {
        return Math.round(v * density);
    }

    /** 1 行の高さ。line＝その字の 1 行の高さ。 */
    public static int rowHeight(int kind, int line, float density, boolean dense) {
        if (kind == DIVIDER) return dp(1, density) + dp(dense ? 4 : 8, density);
        if (kind == HEAD) return line + dp(dense ? 4 : 10, density);
        return Math.max(dp(TOUCH_DP, density), line + 2 * dp(dense ? 2 : 6, density));
    }

    /**
     * kind＝行の種類の並び・pairNext＝次の行と左右に並べてよい（字が半分の幅に入る）・fixedFrom＝下に固定したい最初の行（無ければ行の数）・
     * itemLine・headLine＝字の 1 行の高さ・avail＝使える高さ。
     */
    public static Plan of(int[] kind, boolean[] pairNext, int fixedFrom, int itemLine, int headLine, float density, int avail) {
        int[] line = new int[kind.length];
        for (int i = 0; i < kind.length; i++) line[i] = kind[i] == HEAD ? headLine : itemLine;
        return of(kind, pairNext, fixedFrom, line, density, avail);
    }

    /** 行ごとに字の高さが違う時（折り返す行）。 */
    public static Plan of(int[] kind, boolean[] pairNext, int fixedFrom, int[] line, float density, int avail) {
        int n = kind.length;
        boolean[] none = new boolean[n], paired = new boolean[n];
        boolean any = false;
        for (int i = 1; i < n; i++) {
            if (pairNext[i - 1] && !paired[i - 1] && kind[i - 1] == ITEM && kind[i] == ITEM) paired[i] = any = true;
        }
        int frame = 2 * dp(FRAME_DP, density);
        for (int level = NATURAL; level <= PAIRED; level++) {
            if (level == PAIRED && !any) break;
            boolean[] join = level == PAIRED ? paired : none;
            int[] h = heights(kind, join, line, density, level > NATURAL);
            int total = frame + sum(h, 0, n);
            if (total <= avail) return new Plan(level, total, -1, n, h, join);
        }
        int[] h = heights(kind, paired, line, density, true);
        int from = Math.max(0, Math.min(fixedFrom, n));
        int scroll = avail - frame - sum(h, from, n);
        if (scroll < dp(TOUCH_DP, density)) {   // 固定の行と 1 行分も入らない＝全部を送りにする
            from = n;
            scroll = Math.max(0, avail - frame);
        }
        return new Plan(SCROLL, Math.max(frame, avail), scroll, from, h, paired);
    }

    private static int[] heights(int[] kind, boolean[] joined, int[] line, float density, boolean dense) {
        int[] h = new int[kind.length];
        for (int i = 0; i < kind.length; i++) {
            h[i] = joined[i] ? 0 : rowHeight(kind[i], line[i], density, dense);
        }
        return h;
    }

    private static int sum(int[] h, int a, int b) {
        int s = 0;
        for (int i = a; i < b; i++) s += h[i];
        return s;
    }
}
