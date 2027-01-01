package io.github.kobaaiapps.waai.core;

/**
 * 横 1 行の見出しで、右の端が枠の外へ出ないための決め（画面に依らない・長さは px・試験 RowFitTest）。
 */
public final class RowFit {
    private RowFit() {
    }

    /**
     * 並んだボタンの字を長い順の候補から選ぶ。widths[i]＝i 番目のボタンの候補ごとの幅（長い→短い→画像だけ）。
     * 入らない間、まだ一番浅い候補のボタンから（同じ深さなら左から）1 段ずつ短くする。返り値＝各ボタンの候補の番号。
     */
    public static int[] pick(int avail, int[][] widths) {
        int[] at = new int[widths.length];
        while (true) {
            int sum = 0, next = -1;
            for (int i = 0; i < widths.length; i++) {
                sum += widths[i][at[i]];
                if (at[i] + 1 < widths[i].length && (next < 0 || at[i] < at[next])) next = i;
            }
            if (sum <= avail || next < 0) return at;
            at[next]++;
        }
    }

    /** 見出しの 1 行の形（プロジェクトの見出し）。 */
    public static final class Head {
        /** 「開く」を画像にする・件数を隠す・作業中の点を隠す。 */
        public final boolean openIcon, noBadge, noDot;
        /** 名前に使える幅（入らなければ「…」）。 */
        public final int nameMax;

        Head(boolean openIcon, boolean noBadge, boolean noDot, int nameMax) {
            this.openIcon = openIcon;
            this.noBadge = noBadge;
            this.noDot = noDot;
            this.nameMax = nameMax;
        }
    }

    /**
     * 右のボタンの幅を先に取り、残りを名前へ。avail＝行の中の幅・name＝名前の全部の幅・min3＝3 文字と「…」の幅・roomy＝6 文字と「…」の幅・
     * fixed＝件数・点・開く以外の幅・open／icon＝「開く」の字と画像の幅（開くが無ければ 0）。
     * 名前が切れて 6 文字も出ないなら「開く」を画像に、それでも 3 文字に足りなければ件数、次に点を隠す。
     */
    public static Head head(int avail, int name, int min3, int roomy, int fixed, int open, int icon, int badge, int dot) {
        int need3 = Math.min(name, min3);
        int left = avail - fixed - badge - dot - open;
        boolean openIcon = open > icon && left < Math.min(name, roomy);
        if (openIcon) left += open - icon;
        boolean noBadge = badge > 0 && left < need3;
        if (noBadge) left += badge;
        boolean noDot = dot > 0 && left < need3;
        if (noDot) left += dot;
        return new Head(openIcon, noBadge, noDot, Math.max(need3, left));
    }
}
