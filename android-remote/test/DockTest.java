import io.github.kobaaiapps.waai.core.Dock;
import io.github.kobaaiapps.waai.core.MonPlace;

/** ドック・片側レール（Dock）の幾何の試験（javac と java だけ）。 */
public class DockTest {
    static int n;

    static void eq(Object want, Object got, String what) {
        n++;
        if (want == null ? got != null : !want.equals(got)) throw new AssertionError(what + ": want " + want + " got " + got);
    }

    static void ok(boolean b, String what) {
        eq(true, b, what);
    }

    static String[] ids(String... s) {
        return s;
    }

    /** 縦のドック（左から）・横のレール（上から）。 */
    static final String[] P5 = ids("status", "conv", "bar", "screen", "gear");
    static final String[] L5 = ids("status", "conv", "screen", "view", "gear");
    static final String[] P6 = ids("status", "conv", "bar", "screen", "audio", "gear");
    static final String[] L6 = ids("status", "conv", "screen", "audio", "view", "gear");

    static boolean inside(int[] r, int aw, int ah) {
        return r[0] >= 0 && r[1] >= 0 && r[2] <= aw && r[3] <= ah && r[0] < r[2] && r[1] < r[3];
    }

    static boolean within(int[] r, int[] o) {
        return r[0] >= o[0] && r[1] >= o[1] && r[2] <= o[2] && r[3] <= o[3];
    }

    static boolean overlap(int[] a, int[] b) {
        return a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3];
    }

    static int dp(int v, float d) {
        return Math.round(v * d);
    }

    /** どの大きさでも守る事（置けた時）: 範囲内・重ならない・お盆の中・順序・画像の場所（画面共有の画像）と重ならない・パッドと重ならない（横）。 */
    static void invariants(Dock.Plan p, float d, String what) {
        ok(p != null, what + ": 置ける");
        ok(inside(p.tray, p.aw, p.ah), what + ": お盆は範囲内");
        ok(inside(p.padRect(), p.aw, p.ah), what + ": パッドの場所は範囲内");
        ok(inside(p.picRect(), p.aw, p.ah), what + ": 絵の場所は範囲内");
        ok(!overlap(p.tray, p.picRect()), what + ": お盆は絵の場所に掛からない");
        for (int i = 0; i < p.rects.length; i++) {
            int[] r = p.rects[i];
            ok(inside(r, p.aw, p.ah), what + ": 釦 " + i + " は範囲内");
            ok(within(r, p.tray), what + ": 釦 " + i + " はお盆の中");
            ok(!overlap(r, p.picRect()), what + ": 釦 " + i + " は絵の場所に掛からない");
            if (p.land) ok(!overlap(r, p.padRect()), what + ": 釦 " + i + " はパッドに掛からない");
            for (int j = i + 1; j < p.rects.length; j++) ok(!overlap(r, p.rects[j]), what + ": 釦 " + i + " と " + j + " は重ならない");
            if (i > 0) {
                if (p.land) ok(r[1] >= p.rects[i - 1][3], what + ": 上から下 " + i);
                else ok(r[0] >= p.rects[i - 1][2], what + ": 左から右 " + i);
            }
        }
        if (!p.land) {
            for (int i = 1; i < p.rects.length; i++) ok(Math.abs(p.rects[i][2] - p.rects[i][0] - (p.rects[0][2] - p.rects[0][0])) == 0, what + ": 幅は等分 " + i);
            eq(dp(44, d), p.rects[0][3] - p.rects[0][1], what + ": 縦持ちの釦の高さは 44dp");
        } else {
            for (int[] r : p.rects) eq(r[2] - r[0], r[3] - r[1], what + ": 横持ちの釦は正方形");
        }
    }

    public static void main(String[] a) {
        portrait();
        widths();
        landscape();
        insets();
        sweep();
        v178();
        monPlace();
        System.out.println("DockTest ok（" + n + "）");
    }

    static void at(int x, int y, int[] got, String what) {
        eq(x + "," + y, got[0] + "," + got[1], what);
    }

    /** 約束 17: 画面を替えるボタンの置き場（パッド 400 幅・使える範囲 100〜800・ボタン 48・間 10）。 */
    static void monPlace() {
        at(10, 110, MonPlace.place(0, 0, 0, 400, 100, 800, 48, 10), "左上");
        at(342, 110, MonPlace.place(1, 0, 0, 400, 100, 800, 48, 10), "右上");
        at(10, 742, MonPlace.place(2, 0, 0, 400, 100, 800, 48, 10), "左下");
        at(342, 742, MonPlace.place(3, 0, 0, 400, 100, 800, 48, 10), "右下");
        at(362, 772, MonPlace.place(3, 20, 30, 400, 100, 800, 48, 10), "パッドの位置の分ずれる");
        at(342, 742, MonPlace.place(3, 0, 0, 400, 100, 800, 48, 10, new int[][]{null, null}), "札が出ていない");
        // 重ならないカードには動かない
        at(342, 742, MonPlace.place(3, 0, 0, 400, 100, 800, 48, 10, new int[]{330, 400, 390, 444}), "右の列の上の方の札（縦が重ならない）");
        at(342, 742, MonPlace.place(3, 0, 0, 400, 100, 800, 48, 10, new int[]{10, 740, 120, 784}), "左の札（横が重ならない）");
        at(342, 742, MonPlace.place(3, 0, 0, 400, 100, 800, 48, 10, new int[]{200, 740, 342, 784}), "隣り合うだけ");
        // 横も縦も重なるカードは上へ避ける
        at(342, 682, MonPlace.place(3, 0, 0, 400, 100, 800, 48, 10, new int[]{280, 740, 390, 784}), "右の札と重なる");
        at(10, 682, MonPlace.place(2, 0, 0, 400, 100, 800, 48, 10, new int[]{10, 740, 120, 784}), "左の札と重なる（左下）");
        at(342, 682, MonPlace.place(3, 0, 0, 400, 100, 800, 48, 10, null, new int[]{280, 740, 390, 784}), "2 つ目の札と重なる");
        // 高さが足りない（横向き＋キーボード）＝上のバーの下へ潜らない
        at(342, 110, MonPlace.place(3, 0, 0, 400, 100, 140, 48, 10), "右下で高さが足りない");
        at(10, 110, MonPlace.place(2, 0, 0, 400, 100, 140, 48, 10), "左下で高さが足りない");
        at(342, 110, MonPlace.place(3, 0, 0, 400, 100, 200, 48, 10, new int[]{280, 120, 390, 164}), "避けても上の限りより上へ出ない");
    }

    static void portrait() {
        // 縦 360×800dp・クリックの帯 52dp あり（画面共有オフ）: 5 つ・等分の幅・帯の上
        Dock.Plan p = Dock.portrait(360, 800, 1f, P5, 0, 52);
        invariants(p, 1f, "縦 360×800");
        eq(5, p.rects.length, "5 つ");
        eq(65, p.btn, "360dp 幅は (360−20−12)÷5＝65dp（等分）");
        ok(!p.compact, "65dp あれば文字を出す");
        eq(54, p.tray[3] - p.tray[1], "お盆の高さは 44＋5×2＝54dp");
        eq(800 - 52 - 6, p.tray[3], "お盆の下は帯の上 6dp（帯 52dp）");
        ok(p.tray[0] >= 10 && Math.abs(p.tray[0] - (360 - p.tray[2])) <= 1, "お盆は左右 10dp 以上空けて真ん中");
        eq(0, p.reserve[0], "縦は左右を空けない");
        eq("status", p.ids[0], "先頭は接続先");
        eq("gear", p.ids[4], "最後は設定");
        eq(p.rects[3], p.rect("screen"), "id で引ける");
        eq(null, p.rect("nothing"), "無い id は null");
        eq(0, p.padRect()[1], "パッドは上端から");
        eq(800, p.padRect()[3], "パッドは下端まで（ドックはパッドの上に重なる）");
        eq(800 - 52 - 6 - 54 - 4, p.picRect()[3], "絵はドックの上で止まる（間 4dp）");
        eq(52, p.drawerB, "キーパネルの下は帯の上（下から 52dp）");
        // 画面共有オン（帯なし）: 下端 12dp
        Dock.Plan q = Dock.portrait(360, 800, 1f, P5, 0, 0);
        invariants(q, 1f, "縦 360×800・共有オン");
        eq(800 - 12, q.tray[3], "帯が無ければ下から 12dp");
        eq(800 - 12 - 54 - 4, q.picRect()[3], "絵はドックの上まで");
        eq(8, q.drawerB, "帯が無ければキーパネルの下は 8dp");
        // 411・443dp 幅
        Dock.Plan w411 = Dock.portrait(411, 890, 1f, P5, 0, 52);
        invariants(w411, 1f, "縦 411×890");
        eq(75, w411.btn, "411dp 幅は 75dp");
        Dock.Plan w443 = Dock.portrait(443, 960, 1f, P5, 0, 52);
        invariants(w443, 1f, "縦 443×960");
        eq(82, w443.btn, "443dp 幅は 82dp");
        // 実機の大きさ（2.625px/dp・1080×2400px）
        Dock.Plan r = Dock.portrait(1080, 2400, 2.625f, P5, 0, Math.round(52 * 2.625f));
        invariants(r, 2.625f, "縦 1080×2400px（2.625）");
        ok(!r.compact, "411dp 幅は文字を出す");
        // 入らない
        eq(null, Dock.portrait(200, 800, 1f, P5, 0, 52), "200dp 幅は釦が 36dp を切る");
        eq(null, Dock.portrait(360, 100, 1f, P5, 0, 52), "縦が足りなければ置けない");
        eq(null, Dock.portrait(360, 800, 1f, new String[0], 0, 52), "釦が無い");
        eq(null, Dock.portrait(360, 800, 1f, null, 0, 52), "釦の並びが無い");
        eq(null, Dock.portrait(0, 800, 1f, P5, 0, 52), "幅 0");
        eq(null, Dock.portrait(360, 800, 0f, P5, 0, 52), "密度 0");
    }

    /** 幅が 52dp 未満になる時だけ文字を消す（入らないから隅の並びへ戻す、はしない＝ボタンが 36dp 以上なら置ける）。 */
    static void widths() {
        // 5 つの幅 w＝(aw−32)÷5。52dp ちょうどは文字あり・51dp は消す
        eq(false, Dock.portrait(292, 800, 1f, P5, 0, 52).compact, "292dp 幅は 52dp ちょうど＝文字あり");
        eq(true, Dock.portrait(291, 800, 1f, P5, 0, 52).compact, "291dp 幅は 51dp＝アイコンだけ");
        invariants(Dock.portrait(291, 800, 1f, P5, 0, 52), 1f, "縦 291×800・アイコンだけ");
        ok(Dock.portrait(212, 800, 1f, P5, 0, 52) != null, "212dp 幅は 36dp で置ける");
        eq(null, Dock.portrait(211, 800, 1f, P5, 0, 52), "211dp 幅は 35dp＝置けない");
        for (int w = 213; w <= 600; w++) ok(Dock.portrait(w, 800, 1f, P5, 0, 52) != null, "幅 " + w + " は必ず置ける");
        eq(true, Dock.portrait(250, 800, 1f, P5, 0, 52).compact, "狭ければアイコンだけ");
        eq(false, Dock.portrait(300, 800, 1f, P5, 0, 52).compact, "広ければ文字あり");
    }

    static void landscape() {
        // 横 800×360dp・左側（カメラ穴が左）
        Dock.Plan p = Dock.landscape(800, 360, 1f, L5, false, 0, 0);
        invariants(p, 1f, "横 800×360・左");
        eq(42, p.btn, "360dp の高さは釦 42dp");
        eq(5, p.rects.length, "5 つ");
        eq(50, p.tray[2] - p.tray[0], "レールの幅は 50dp");
        eq(6, p.tray[0], "レールは左の端から 6dp");
        eq(8, p.tray[1], "レールの上は 8dp");
        eq(360 - 8, p.tray[3], "レールの下も 8dp（上下いっぱい）");
        eq(6 + 50 + 8, p.reserve[0], "左の予約はレール 6＋50＋間 8＝64dp");
        eq(0, p.reserve[2], "反対側は空ける（予約なし）");
        eq(64, p.padRect()[0], "パッドはレールの右から");
        eq(800, p.padRect()[2], "パッドは右の端まで");
        eq(8 + 6, p.rects[0][1], "先頭の釦はレールの上の余白（6dp）の下");
        eq(360 - 8 - 6, p.rects[4][3], "最後の釦はレールの下の余白（6dp）の上");
        eq(p.rects[0][0], p.rects[4][0], "釦は同じ列");
        eq(p.tray[0] + 4, p.rects[0][0], "釦はレールの中の左右 4dp");
        eq("status", p.ids[0], "先頭は接続先");
        eq("gear", p.ids[4], "最後は設定");
        eq(p.rects[2], p.rect("screen"), "id で引ける");
        // 右側（カメラ穴が右）
        Dock.Plan r = Dock.landscape(800, 360, 1f, L5, true, 0, 0);
        invariants(r, 1f, "横 800×360・右");
        eq(800 - 6, r.tray[2], "右のレールは右の端から 6dp");
        eq(64, r.reserve[2], "右の予約は 64dp");
        eq(0, r.reserve[0], "反対（左）は空ける");
        eq(0, r.padRect()[0], "パッドは左の端から");
        eq(800 - 64, r.padRect()[2], "パッドはレールの左まで");
        // 高さ 280〜450dp はすべて置ける・ボタンは 36〜42dp
        for (int h = 280; h <= 450; h++) {
            for (boolean right : new boolean[]{false, true}) {
                Dock.Plan q = Dock.landscape(700, h, 1f, L5, right, 0, 0);
                invariants(q, 1f, "横 700×" + h + (right ? "・右" : "・左"));
                ok(q.btn >= 36 && q.btn <= 42, "釦は 36〜42dp（" + h + "）");
                eq(42, q.btn, "280dp 以上の高さは 42dp（" + h + "）");
            }
        }
        // 高さが足りなければ 36dp まで縮めて必ずレールにする
        Dock.Plan s = Dock.landscape(700, 230, 1f, L5, false, 0, 0);
        invariants(s, 1f, "横 700×230・縮める");
        eq(38, s.btn, "230dp の高さは 38dp（(230−28−8)÷5）");
        ok(Dock.landscape(700, 218, 1f, L5, false, 0, 0).btn >= 36, "218dp でも 36dp 以上で置ける");
        eq(null, Dock.landscape(700, 200, 1f, L5, false, 0, 0), "200dp では 36dp を切って置けない");
        // 実機（2.625・2400×1080px の横）
        Dock.Plan x = Dock.landscape(2400, 1080, 2.625f, L5, false, 0, 0);
        invariants(x, 2.625f, "横 2400×1080px（2.625）");
        eq(dp(42, 2.625f), x.btn, "411dp の高さは 42dp");
        // 入らない
        eq(null, Dock.landscape(200, 360, 1f, L5, false, 0, 0), "幅が狭くてパッドが 160dp 残らない");
        ok(Dock.landscape(260, 360, 1f, L5, false, 0, 0) != null, "260dp 幅ならパッドが 196dp 残る");
        eq(null, Dock.landscape(800, 360, 1f, new String[0], false, 0, 0), "釦が無い");
        eq(null, Dock.landscape(800, 360, 1f, null, false, 0, 0), "釦の並びが null");
        eq(null, Dock.landscape(800, 0, 1f, L5, false, 0, 0), "高さ 0");
        ok(p.land && !Dock.portrait(360, 800, 1f, P5, 0, 52).land, "向きの印");
    }

    /** 手振りの所（縦＝下の端・横＝隠れたナビの側の端）を内へ寄せる。 */
    static void insets() {
        Dock.Plan p = Dock.portrait(360, 800, 1f, P5, 40, 52);
        invariants(p, 1f, "縦・下に手振り 40dp");
        eq(800 - 40 - 52 - 6, p.tray[3], "お盆は手振りの所と帯の上");
        eq(40 + 52 + 6 + 54 + 4, p.reserve[3], "下の予約に手振りの分が入る");
        eq(40 + 52, p.drawerB, "キーパネルの下は手振りの所と帯の上");
        Dock.Plan q = Dock.portrait(360, 800, 1f, P5, 40, 0);
        eq(800 - 40 - 12, q.tray[3], "共有オンでも手振りの所の上");
        // 横: 側と同じ側の手振りだけ効く
        Dock.Plan l = Dock.landscape(800, 360, 1f, L5, false, 32, 32);
        invariants(l, 1f, "横・左・手振り 32dp");
        eq(32 + 6, l.tray[0], "左のレールは手振りの所の内側");
        eq(32 + 64, l.reserve[0], "左の予約に手振りの分が入る");
        eq(0, l.reserve[2], "反対側は寄せない");
        Dock.Plan r = Dock.landscape(800, 360, 1f, L5, true, 32, 32);
        invariants(r, 1f, "横・右・手振り 32dp");
        eq(800 - 32 - 6, r.tray[2], "右のレールは手振りの所の内側");
        eq(32 + 64, r.reserve[2], "右の予約に手振りの分が入る");
        Dock.Plan o = Dock.landscape(800, 360, 1f, L5, false, 0, 32);
        eq(6, o.tray[0], "反対側の手振りは左のレールに効かない");
        // 手振りの分でパッドが 160dp を切れば置けない
        eq(null, Dock.landscape(300, 360, 1f, L5, false, 80, 0), "手振りの分でパッドが狭すぎる");
    }

    /** いろいろな大きさ・密度・手振りの所で、置けた時は必ず決まりを守る（置ける・置けないの境目は決めない）。 */
    static void sweep() {
        float[] ds = {1f, 1.5f, 1.8375f, 2f, 2.625f, 3f};
        int fit = 0, none = 0, before = n;
        for (float d : ds) {
            for (int w = 200; w <= 1400; w += 40) {
                for (int h = 200; h <= 1400; h += 40) {
                    int aw = Math.round(w * d), ah = Math.round(h * d), ins = Math.round(32 * d), band = Math.round(52 * d);
                    for (int b : new int[]{0, band}) {
                        Dock.Plan v = Dock.portrait(aw, ah, d, P5, ins, b);
                        if (v != null) {
                            invariants(v, d, "縦 " + w + "×" + h + "dp d=" + d + " 帯 " + b);
                            fit++;
                        } else none++;
                    }
                    for (boolean right : new boolean[]{false, true}) {
                        Dock.Plan l = Dock.landscape(aw, ah, d, L5, right, ins, ins);
                        if (l != null) {
                            invariants(l, d, "横 " + w + "×" + h + "dp d=" + d + (right ? " 右" : " 左"));
                            fit++;
                        } else none++;
                    }
                }
            }
        }
        n = before + fit + none;   // 数えるのは大きさの組ごとに 1（中の細かい検査の数は足さない）
        ok(fit > 100 && none > 100, "置ける大きさも置けない大きさもある（" + fit + "・" + none + "）");
    }

    /** 「音」を追加した 6 個のドック・レール。 */
    static void v178() {
        // 縦 6 個（360 / 411 / 443dp すべて文字あり・等分）
        int[][] ports = {{360, 800, 54}, {411, 890, 63}, {443, 960, 68}};
        for (int[] c : ports) {
            Dock.Plan p = Dock.portrait(c[0], c[1], 1f, P6, 0, 52);
            invariants(p, 1f, "1.78 縦6個 " + c[0] + "×" + c[1]);
            eq(6, p.rects.length, "1.78 縦6個: 件数 " + c[0]);
            eq(c[2], p.btn, "1.78 縦6個: 幅 " + c[0]);
            ok(!p.compact, "1.78 縦6個: 文字あり " + c[0]);
            eq(p.rects[4], p.rect("audio"), "1.78 縦6個: audio 位置");
        }
        Dock.Plan r = Dock.portrait(1080, 2400, 2.625f, P6, 0, Math.round(52 * 2.625f));
        invariants(r, 2.625f, "1.78 縦6個 1080×2400px（2.625）");
        eq(6, r.rects.length, "1.78 縦6個 実機: 件数");
        ok(!r.compact, "1.78 縦6個 実機: 文字あり");

        // 横 6 個（高さ 280〜450dp・左右両方）
        for (int h = 280; h <= 450; h++) {
            for (boolean right : new boolean[]{false, true}) {
                Dock.Plan q = Dock.landscape(700, h, 1f, L6, right, 0, 0);
                invariants(q, 1f, "1.78 横6個 700×" + h + (right ? "・右" : "・左"));
                eq(6, q.rects.length, "1.78 横6個: 件数（" + h + "）");
                ok(q.btn >= 36 && q.btn <= 42, "1.78 横6個: 釦 36〜42dp（" + h + "）");
                if (h == 280) eq(40, q.btn, "1.78 横6個: 280dp は 40dp");
                if (h >= 290) eq(42, q.btn, "1.78 横6個: 290dp 以上は 42dp（" + h + "）");
                eq(q.rects[3], q.rect("audio"), "1.78 横6個: audio 位置");
            }
        }
    }
}
