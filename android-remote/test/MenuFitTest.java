import io.github.kobaaiapps.waai.core.MenuFit;

/** メニューを枠ごと収める決め（core/MenuFit）の試験。項目の数・字の大きさ・使える高さの組み合わせで、枠の外に出る行が無いか・固定の行が見えるか。 */
public class MenuFitTest {
    static int n;

    static void eq(Object want, Object got, String what) {
        n++;
        if (want == null ? got != null : !want.equals(got)) throw new AssertionError(what + ": want " + want + " got " + got);
    }

    static void ok(boolean b, String what) {
        eq(true, b, what);
    }

    static final float D = 3f;   // 1dp = 3px
    static final int TOUCH = 48 * 3, FRAME = 8 * 3;

    /** 持ち主の形（和紙・区切りと再起動も出ている全部の項目）: この会話の見出し・要対応・前・次・目次・サイドバー・｜・前に出す・ターミナル・引き継ぎ・｜・名前・再起動・｜・PC の見出し・パッド・画面・シェル・｜・設定。 */
    static int[] owner() {
        int h = MenuFit.HEAD, i = MenuFit.ITEM, d = MenuFit.DIVIDER;
        return new int[]{h, i, i, i, i, i, d, i, i, i, d, i, i, d, h, i, i, i, d, i};
    }

    static boolean[] ownerPairs() {
        boolean[] p = new boolean[owner().length];
        p[2] = true;   // 前の区切り ↔ 次の区切り
        return p;
    }

    static int sum(int[] h, int a, int b) {
        int s = 0;
        for (int k = a; k < b; k++) s += h[k];
        return s;
    }

    /** どの組み合わせでも: 枠の外に出る行が無い・押せる行は 48dp 以上・固定の行は送りの外で見える。 */
    static void check(int[] kind, boolean[] pair, int fixed, int line, int avail) {
        MenuFit.Plan p = MenuFit.of(kind, pair, fixed, line, line - 9, D, avail);
        String w = "行 " + kind.length + " 字 " + line + " 高さ " + avail + " 段 " + p.level;
        for (int k = 0; k < kind.length; k++) {
            if (kind[k] == MenuFit.ITEM && !p.joined[k]) ok(p.height[k] >= TOUCH, w + " 行 " + k + " は 48dp 以上");
            if (p.joined[k]) eq(0, p.height[k], w + " 左右に並べた 2 つ目は場所を取らない");
        }
        ok(p.total <= Math.max(FRAME, avail), w + " 全体が使える高さに収まる");
        if (p.level < MenuFit.SCROLL) {
            eq(FRAME + sum(p.height, 0, kind.length), p.total, w + " 全部の行が枠の中");
            eq(-1, p.scroll, w + " 送らない");
        } else {
            eq(Math.max(FRAME, avail), p.total, w + " 使える高さいっぱい");
            ok(p.scroll >= 0, w + " 送る高さ");
            eq(p.total, FRAME + p.scroll + sum(p.height, p.fixedFrom, kind.length), w + " 送りと固定の行で全体");
            if (avail >= FRAME + sum(p.height, Math.min(fixed, kind.length), kind.length) + TOUCH) {
                eq(Math.min(fixed, kind.length), p.fixedFrom, w + " 固定の行（設定）は必ず見える");
            }
        }
    }

    public static void main(String[] args) {
        int[] kind = owner();
        boolean[] pair = ownerPairs();
        int fixed = kind.length - 2;   // 区切り線と「設定」
        for (int line : new int[]{45, 60, 75, 100, 140, 200}) {
            for (int avail = 0; avail <= 4200; avail += 37) check(kind, pair, fixed, line, avail);
        }
        for (int items = 1; items <= 26; items++) {
            int[] k = new int[items];
            boolean[] p = new boolean[items];
            for (int i = 0; i < items; i++) k[i] = i % 7 == 0 ? MenuFit.HEAD : i % 7 == 4 ? MenuFit.DIVIDER : MenuFit.ITEM;
            if (items > 3) p[2] = true;
            for (int avail = 100; avail <= 3000; avail += 113) check(k, p, Math.max(0, items - 2), 60, avail);
        }
        // 段の順: そのまま → 詰める → 左右 → 送り
        int natural = MenuFit.of(kind, pair, fixed, 90, 80, D, 100000).total;
        eq(MenuFit.NATURAL, MenuFit.of(kind, pair, fixed, 90, 80, D, natural).level, "入ればそのまま");
        int dense = MenuFit.of(kind, pair, fixed, 90, 80, D, natural - 1).total;
        eq(MenuFit.DENSE, MenuFit.of(kind, pair, fixed, 90, 80, D, natural - 1).level, "1px 足りなければ詰める");
        ok(dense < natural, "詰めると低くなる");
        eq(MenuFit.PAIRED, MenuFit.of(kind, pair, fixed, 90, 80, D, dense - 1).level, "次は対を左右に");
        int paired = MenuFit.of(kind, pair, fixed, 90, 80, D, dense - 1).total;
        MenuFit.Plan s = MenuFit.of(kind, pair, fixed, 90, 80, D, paired - 1);
        eq(MenuFit.SCROLL, s.level, "最後は送り");
        eq(fixed, s.fixedFrom, "設定は固定");
        // 持ち主の端末と同じくらいの高さ（使える高さ約 2000px・字 1 行 60px）では「設定」まで枠の中
        MenuFit.Plan o = MenuFit.of(kind, pair, fixed, 60, 54, D, 2000);
        ok(o.total <= 2000, "持ち主の形が収まる（段 " + o.level + "）");
        // 対が無ければ左右の段は飛ばす・行が 1 つでも
        eq(MenuFit.SCROLL, MenuFit.of(new int[]{MenuFit.ITEM}, new boolean[1], 1, 60, 54, D, 10).level, "極端に低い");
        System.out.println("MenuFitTest ok（" + n + "）");
    }
}
