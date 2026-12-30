package io.github.kobaaiapps.waai.core;

/**
 * 設定の頁を作り直しても同じ所に戻す覚え。位置の点数でなく「押した行（頁の中の何番目の何番目）と、ウィンドウの上からの位置」を
 * 覚える＝書体や字の大きさで行の高さが変わっても、押した行が同じ高さに来る。Android に頼らない。
 */
public final class ScrollKeep {
    public final int[] path;
    public final int offset;

    public ScrollKeep(int[] path, int offset) {
        this.path = path;
        this.offset = offset;
    }

    public String encode() {
        StringBuilder b = new StringBuilder();
        for (int i : path) b.append(i).append('.');
        return b.append(':').append(offset).toString();
    }

    public static ScrollKeep decode(String s) {
        if (s == null || !s.matches("(\\d{1,4}\\.){1,6}:-?\\d{1,6}")) return null;
        int c = s.indexOf(':');
        String[] p = s.substring(0, c).split("\\.");
        int[] path = new int[p.length];
        for (int i = 0; i < p.length; i++) path[i] = Integer.parseInt(p[i]);
        return new ScrollKeep(path, Integer.parseInt(s.substring(c + 1)));
    }

    /** 覚えた行の今の上の端（頁の中身の中・px）から、送る量を出す（0〜max）。 */
    public int scrollFor(int rowTop, int max) {
        return Math.max(0, Math.min(Math.max(0, max), rowTop - offset));
    }
}
