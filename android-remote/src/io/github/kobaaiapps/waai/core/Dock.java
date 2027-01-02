package io.github.kobaaiapps.waai.core;

/**
 * 全面の並びの主要なボタンの置き場（Android に頼らない幾何だけ）。ボタンは 5 つだけ。
 * - 縦持ち: 下端の「ドック」へ横 1 列・幅は等分（高さ 44dp・お盆は左右 10dp・中の余白 5×6dp）。幅が LABEL_MIN_DP 未満なら文字を消してアイコンだけ（compact）。
 *   画面共有オフの時は左右クリックの帯（bandH）の上・オンの時は下端（LIFT_FREE_DP）。「入らないから隅の並びへ戻す」はしない（置けない大きさの時だけ null）。
 * - 横持ち: カメラ穴の側の片側レール 1 本（幅 50dp・各 42dp 角・高さが足りなければ 36dp まで縮める）。反対側は空ける。
 * 座標は使える範囲（aw×ah・px）の中の {左, 上, 右, 下}。dp は d（1dp の px）で掛ける。
 * 手振りの所（縦の下端の戻る・ホームの手振り／横の隠れたナビの側の端）は ins で内へ寄せる（その分はお盆もボタンも置かない）。
 */
public final class Dock {
    private Dock() {
    }

    /** 縦: お盆の左右の余白・お盆の中の左右／上下の余白・ボタンの高さ・帯の上の間・帯が無い時の下の間・文字を消す幅・画像とお盆の間。 */
    public static final int SIDE_DP = 10, IN_X_DP = 6, IN_Y_DP = 5, ITEM_H_DP = 44, BAND_GAP_DP = 6, LIFT_FREE_DP = 12, LABEL_MIN_DP = 52, KEEP_DP = 4;
    /** 縦のボタンが 7 個（画面共有中の「Ctrl」）の時に字を消す幅: 幅 390dp 台のスマホで字が消えないように少し狭くする（字は自分で縮む）。 */
    public static final int LABEL_MIN_MANY_DP = 48;
    /** 縦: お盆の高さ。 */
    public static final int TRAY_H_DP = ITEM_H_DP + 2 * IN_Y_DP;
    /** 縦のボタンの幅の下限（これを切る狭い画面だけ置けない）。 */
    public static final int ITEM_MIN_DP = 36;
    /** 横: レールの端からの間・幅・上下の間・ボタンの標準・下限・ボタンの間の下限・レールの中の左右／上下の余白・レールとパッドの間・パッドに残す幅の下限。 */
    public static final int RAIL_EDGE_DP = 6, RAIL_W_DP = 50, RAIL_TB_DP = 8, BTN_DP = 42, BTN_MIN_DP = 36, BTN_GAP_MIN_DP = 2,
            RAIL_IN_Y_DP = 6, RAIL_PAD_DP = 8, PAD_MIN_W_DP = 160;
    /** ボタンのパネルの下の端（帯が無い時・px にする前の dp）。 */
    public static final int DRAWER_FREE_DP = 8;

    /** 置き場。ids と rects は同じ順（縦持ち＝左から右・横持ち＝上から下）。 */
    public static final class Plan {
        public final boolean land;
        public final int aw, ah;
        public final String[] ids;
        public final int[][] rects;
        /** お盆（縦持ちはドック・横持ちはレール）。 */
        public final int[] tray;
        /** 画像を避ける {左, 上, 右, 下}（px・手振りの所の分を含む）。パッド自身は縦持ちなら全面・横持ちはレールを除く（padRect）。 */
        public final int[] reserve;
        /** ボタンの幅（px・縦持ちは等分の幅・横持ちはボタンの一辺）。 */
        public final int btn;
        /** 縦持ちで幅が足りず文字を消す（アイコンだけ）。 */
        public final boolean compact;
        /** ボタンのパネルの下の端（下から・px・縦持ちは帯の上・手振りの所を含む）。 */
        public final int drawerB;

        Plan(boolean land, int aw, int ah, String[] ids, int[][] rects, int[] tray, int[] reserve, int btn, boolean compact, int drawerB) {
            this.land = land;
            this.aw = aw;
            this.ah = ah;
            this.ids = ids;
            this.rects = rects;
            this.tray = tray;
            this.reserve = reserve;
            this.btn = btn;
            this.compact = compact;
            this.drawerB = drawerB;
        }

        /** id の場所（無ければ null）。 */
        public int[] rect(String id) {
            for (int i = 0; i < ids.length; i++) if (ids[i].equals(id)) return rects[i];
            return null;
        }

        /** パッドの場所（使える範囲の中・{左, 上, 右, 下}）。縦持ちは全面（ドックはパッドの上に重なる）・横持ちはレールを除く。 */
        public int[] padRect() {
            return land ? new int[]{reserve[0], 0, aw - reserve[2], ah} : new int[]{0, 0, aw, ah};
        }

        /** 映す画像の場所（padRect からドックの上までを除く）。 */
        public int[] picRect() {
            return new int[]{reserve[0], reserve[1], aw - reserve[2], ah - reserve[3]};
        }
    }

    private static int px(int dp, float d) {
        return Math.round(dp * d);
    }

    /**
     * 縦持ち: 下端のドックへ ids を横 1 列（幅は等分）。insB＝下の端の手振りの所（px）・bandH＝左右クリックの帯の高さ（px・0＝帯が無い＝映している間）。
     * 置けない大きさ（ボタンが 36dp を切る・縦が足りない）だけ null。
     */
    public static Plan portrait(int aw, int ah, float d, String[] ids, int insB, int bandH) {
        int n = ids == null ? 0 : ids.length;
        if (n == 0 || aw <= 0 || ah <= 0 || d <= 0) return null;
        insB = Math.max(0, insB);
        bandH = Math.max(0, bandH);
        int side = px(SIDE_DP, d), inX = px(IN_X_DP, d), inY = px(IN_Y_DP, d), itemH = px(ITEM_H_DP, d), trayH = itemH + 2 * inY;
        int lift = bandH > 0 ? bandH + px(BAND_GAP_DP, d) : px(LIFT_FREE_DP, d);
        int w = (aw - 2 * side - 2 * inX) / n;
        if (w < px(ITEM_MIN_DP, d)) return null;
        int trayB = ah - insB - lift, trayT = trayB - trayH;
        if (trayT < 0) return null;
        int trayW = n * w + 2 * inX, trayL = (aw - trayW) / 2;
        int[][] r = new int[n][];
        for (int i = 0; i < n; i++) {
            int x = trayL + inX + i * w;
            r[i] = new int[]{x, trayT + inY, x + w, trayT + inY + itemH};
        }
        return new Plan(false, aw, ah, ids.clone(), r, new int[]{trayL, trayT, trayL + trayW, trayB},
                new int[]{0, 0, 0, insB + lift + trayH + px(KEEP_DP, d)}, w, w < px(n > 6 ? LABEL_MIN_MANY_DP : LABEL_MIN_DP, d),
                insB + Math.max(bandH, px(DRAWER_FREE_DP, d)));
    }

    /**
     * 横持ち: カメラ穴の側（rightSide＝false なら左・true なら右）の片側レールへ ids を縦 1 列。反対側は空ける。
     * insL・insR＝左右の端の手振りの所（px・隠れたナビの側・その内側にレールを置く）。ボタンは標準 42dp・高さが足りなければ 36dp まで縮める（入らなければ null）。
     */
    public static Plan landscape(int aw, int ah, float d, String[] ids, boolean rightSide, int insL, int insR) {
        int n = ids == null ? 0 : ids.length;
        if (n == 0 || aw <= 0 || ah <= 0 || d <= 0) return null;
        insL = Math.max(0, insL);
        insR = Math.max(0, insR);
        int edge = px(RAIL_EDGE_DP, d), railW = px(RAIL_W_DP, d), tb = px(RAIL_TB_DP, d), inY = px(RAIL_IN_Y_DP, d), gMin = px(BTN_GAP_MIN_DP, d);
        int innerH = ah - 2 * tb - 2 * inY;
        int w = n > 1 ? Math.min(px(BTN_DP, d), (innerH - (n - 1) * gMin) / n) : Math.min(px(BTN_DP, d), innerH);
        if (w < px(BTN_MIN_DP, d)) return null;
        int ins = rightSide ? insR : insL;
        int reserveSide = ins + edge + railW + px(RAIL_PAD_DP, d);
        if (aw - reserveSide < px(PAD_MIN_W_DP, d)) return null;
        int x0 = rightSide ? aw - ins - edge - railW : ins + edge;
        int bx = x0 + (railW - w) / 2, top = tb + inY;
        int[][] r = new int[n][];
        for (int i = 0; i < n; i++) {
            int y = n > 1 ? top + Math.round(i * (innerH - w) / (float) (n - 1)) : top + (innerH - w) / 2;   // 上下いっぱいに等間隔（space-between）
            r[i] = new int[]{bx, y, bx + w, y + w};
        }
        return new Plan(true, aw, ah, ids.clone(), r, new int[]{x0, tb, x0 + railW, ah - tb},
                rightSide ? new int[]{0, 0, reserveSide, 0} : new int[]{reserveSide, 0, 0, 0}, w, false, 0);
    }
}
