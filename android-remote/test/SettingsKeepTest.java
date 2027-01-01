import io.github.kobaaiapps.waai.core.Bright;
import io.github.kobaaiapps.waai.core.Face;
import io.github.kobaaiapps.waai.core.ScrollKeep;
import io.github.kobaaiapps.waai.core.SkinFonts;
import io.github.kobaaiapps.waai.core.SkinTable;
import io.github.kobaaiapps.waai.core.TextScale;

import java.util.Arrays;
import java.util.HashMap;
import java.util.HashSet;
import java.util.Map;

/**
 * 設定の頁を作り直しても同じ所（ScrollKeep）・スキンごとの書体と太さと大きさ（SkinFonts）・画面の明るさ（Bright）・
 * 表示の頁の並び。画面の部品は Android が無いと動かせないので、つながりはソースを読んで確かめる。args＝android-remote の置き場。
 */
public class SettingsKeepTest {
    static int n;

    static void eq(Object want, Object got, String what) {
        n++;
        if (want == null ? got != null : !want.equals(got)) throw new AssertionError(what + ": want " + want + " got " + got);
    }

    /** SharedPreferences の代わり: null の値は消す。 */
    static void apply(Map<String, Object> p, Map<String, Object> change) {
        for (Map.Entry<String, Object> e : change.entrySet()) {
            if (e.getValue() == null) p.remove(e.getKey());
            else p.put(e.getKey(), e.getValue());
        }
    }

    public static void main(String[] a) throws Exception {
        scroll();
        skins();
        bright();
        wiring(a[0]);
        System.out.println("SettingsKeepTest ok（" + n + "）");
    }

    static void scroll() {
        ScrollKeep k = new ScrollKeep(new int[]{3, 1, 0}, 240);
        ScrollKeep d = ScrollKeep.decode(k.encode());
        eq("[3, 1, 0]", Arrays.toString(d.path), "行");
        eq(240, d.offset, "窓の上からの位置");
        eq(960, d.scrollFor(1200, 5000), "行が下へ伸びても同じ高さに来るように送る");
        eq(1460, d.scrollFor(1700, 5000), "上の行が高くなれば送る量も増える");
        eq(0, d.scrollFor(100, 5000), "上は 0 で止まる");
        eq(500, d.scrollFor(1200, 500), "下は中身の終わりで止まる");
        eq(-30, ScrollKeep.decode("2.:-30").offset, "上にはみ出た行（負）");
        eq(null, ScrollKeep.decode(null), "無い");
        eq(null, ScrollKeep.decode("x"), "形の外");
        eq(null, ScrollKeep.decode(":5"), "行が無い");
    }

    static void skins() {
        Map<String, Object> p = new HashMap<>();
        int washi = SkinTable.ORDER[0], warm = SkinTable.ORDER[1], retro = SkinTable.ORDER[2];
        p.put(Face.PREF, Face.KLEE);
        p.put(TextScale.KEYS[0], 120);
        apply(p, SkinFonts.start(p));
        eq(Face.KLEE, p.get(Face.PREF), "上げただけでは今の値は変わらない");
        eq(Face.KLEE, p.get(SkinFonts.slot(retro, Face.PREF)), "全部のスキンの始まりは今の値");
        eq(120, p.get(SkinFonts.slot(warm, TextScale.KEYS[0])), "大きさも");
        eq(null, p.get(SkinFonts.slot(warm, TextScale.WEIGHT_KEY)), "無い値は無いまま（既定）");
        eq(true, SkinFonts.start(p).isEmpty(), "2 回目は何もしない");
        // 和紙のまま太さと書体を替える → 暖色へ → 和紙の時の値は和紙の控えに・暖色は自分の始まりの値
        p.put(Face.PREF, Face.FILE + "a.ttf");
        p.put(TextScale.WEIGHT_KEY, 40);
        apply(p, SkinFonts.change(p, washi, warm));
        eq(Face.KLEE, p.get(Face.PREF), "暖色は暖色の書体");
        eq(null, p.get(TextScale.WEIGHT_KEY), "暖色の太さは既定");
        p.put(TextScale.KEYS[0], 90);
        apply(p, SkinFonts.change(p, warm, washi));
        eq(Face.FILE + "a.ttf", p.get(Face.PREF), "和紙へ戻ると和紙の書体");
        eq(40, p.get(TextScale.WEIGHT_KEY), "和紙の太さ");
        eq(120, p.get(TextScale.KEYS[0]), "暖色で替えた大きさは和紙へ来ない");
        apply(p, SkinFonts.change(p, washi, warm));
        eq(90, p.get(TextScale.KEYS[0]), "暖色の大きさは覚えている");
        eq(true, SkinFonts.change(p, warm, warm).isEmpty(), "同じスキンなら何もしない");
        // 書体のファイル: ほかのスキンが使っている物は残す・同じ名前の違う物は別の名前
        eq(new HashSet<>(Arrays.asList("a.ttf")), SkinFonts.usedFiles(p, warm), "和紙の控えが使っている");
        p.put(Face.PREF, Face.FILE + "b.ttf");
        eq(new HashSet<>(Arrays.asList("a.ttf", "b.ttf")), SkinFonts.usedFiles(p, warm), "今の値と控え");
        p.put(Face.PREF, Face.STANDARD);
        eq(new HashSet<>(Arrays.asList("a.ttf")), SkinFonts.usedFiles(p, warm), "今のスキンは控えでなく今の値を見る");
        eq("a-2.ttf", SkinFonts.freeName("a.ttf", new HashSet<>(Arrays.asList("a.ttf"))), "別の名前");
        eq("a-3.ttf", SkinFonts.freeName("a.ttf", new HashSet<>(Arrays.asList("a.ttf", "a-2.ttf"))), "その次");
        eq("c.ttf", SkinFonts.freeName("c.ttf", new HashSet<String>()), "空いていればそのまま");
        StringBuilder longName = new StringBuilder();
        for (int i = 0; i < 76; i++) longName.append('x');
        String full = longName + ".ttf";
        eq(true, Face.okFileName(SkinFonts.freeName(full, new HashSet<>(Arrays.asList(full)))), "80 字の中に収める");
    }

    static void bright() {
        eq(true, Bright.night(null, true), "既定は端末に合わせる");
        eq(false, Bright.night("system", false), "端末に合わせる");
        eq(false, Bright.night("light", true), "明るい");
        eq(true, Bright.night("dark", false), "暗い");
        eq(false, Bright.night("??", false), "知らない値は端末に合わせる");
        eq(2, Bright.index("dark"), "何番目");
    }

    static void wiring(String root) throws Exception {
        String act = PhoneAuditTest.read(root + "/src/io/github/kobaaiapps/waai/RemoteActivity.java");
        PhoneAuditTest.has(PhoneAuditTest.method(act, "protected void attachBaseContext(android.content.Context base) {"), "applyOverrideConfiguration(o);", "明暗の上書き");
        PhoneAuditTest.has(PhoneAuditTest.method(act, "protected void onSaveInstanceState(Bundle out) {"), "out.putString(\"setScroll\"", "位置を控える");
        PhoneAuditTest.has(act, "keepScroll(ScrollKeep.decode(b.getString(\"setScroll\")));", "位置を戻す");
        PhoneAuditTest.has(act, "if (!same) setScroll.scrollTo(0, 0);", "同じ頁の描き直しは位置を保つ");
        PhoneAuditTest.has(act, "SkinFonts.change(ui.getAll(), from, to)", "スキンを替える時に書体を入れ替える");
        PhoneAuditTest.has(PhoneAuditTest.method(act, "private String copyFace(android.content.Context c, android.net.Uri uri) {"), "SkinFonts.usedFiles(", "使っている書体は消さない");
        String style = PhoneAuditTest.read(root + "/src/io/github/kobaaiapps/waai/Style.java");
        PhoneAuditTest.has(style, "SkinFonts.start(sp.getAll())", "初めは今の値を全部のスキンに");
        // 会話の「詳細」の作業フォルダと枝（分からなければ行ごと出さない・押すと全部）
        PhoneAuditTest.has(act, "if (mt.cwd != null) rows.add(new String[]{Msg.t(\"side.folder\"), mt.cwd, \"full\"});", "作業フォルダの行");
        PhoneAuditTest.has(act, "if (mt.branch != null) rows.add(new String[]{Msg.t(\"side.branch\"), mt.branch, \"full\"});", "枝の行");
        String side = PhoneAuditTest.read(root + "/src/io/github/kobaaiapps/waai/SidePanel.java");
        PhoneAuditTest.has(side, "value.setEllipsize(TextUtils.TruncateAt.MIDDLE);", "途中を…");
        PhoneAuditTest.has(side, "host.full(name, full);", "押すと全部");
        String page = PhoneAuditTest.method(act, "private void buildDispPage() {");
        String[] order = {"buildSkinCard(pg);", "buildBrightCard(pg);", "buildFaceCard(pg);", "buildTextScaleCard(pg);", "disp.card_design", "disp.card_screen", "disp.card_term", "buildLangCard(pg);"};
        int at = -1;
        for (String s : order) {
            int i = page.indexOf(s);
            n++;
            if (i <= at) throw new AssertionError("表示の頁の並び: " + s);
            at = i;
        }
        n += PhoneAuditTest.n;
    }
}
