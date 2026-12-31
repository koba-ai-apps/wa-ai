import io.github.kobaaiapps.waai.core.Md;
import io.github.kobaaiapps.waai.core.SkinTable;
import io.github.kobaaiapps.style.Tokens;

/**
 * スキンの役割の表（SkinTable）の試験。4 つのスキン × 明るい／暗い × ⚙「テーマ」（標準・UD すっきり・UD くっきり）の全部で、
 * 字と地のコントラスト 4.5:1・操作部品の輪郭 3.0:1（TokensTest と同じ下限）を守ること・今の見た目が既定であること・
 * 旧キー newPreset.skin の引き継ぎ・Pal の和紙と明暗の旗を確かめる（javac と java だけ）。
 */
public class SkinTableTest {
    static int n;

    static void ok(boolean b, String what) {
        n++;
        if (!b) throw new AssertionError(what);
    }

    static void eq(Object want, Object got, String what) {
        n++;
        if (want == null ? got != null : !want.equals(got)) throw new AssertionError(what + ": want " + want + " got " + got);
    }

    static void atLeast(double want, int a, int b, String what) {
        n++;
        double c = Tokens.contrast(a, b);
        if (c < want) throw new AssertionError(what + String.format("（%.2f・%.1f 以上）", c, want));
    }

    /** 和紙の画像の暗い所の代表（TokensTest と同じ）。 */
    static final int WASHI_DARK = 0xFFEBE5DA;

    public static void main(String[] a) {
        ids();
        flags();
        contrast();
        legacyValues();
        agentTitleColors();
        bandColors();
        stageRoles();
        System.out.println("SkinTableTest ok（" + n + "）");
    }

    static void ids() {
        eq(SkinTable.NOW, SkinTable.DEFAULT, "既定は和紙（12/20・スマホも PC 版も）");
        eq(0, SkinTable.NOW, "今の見た目は 0");
        eq(3, SkinTable.ORDER.length, "選べるスキンは 3 つ（和紙・フラット暖色・レトロ）");
        eq(3, SkinTable.NAMES.length, "名前も 3 つ");
        eq(3, SkinTable.SHORT_NAMES.length, "釦の字も 3 つ");
        for (String sn : SkinTable.SHORT_NAMES) ok(sn.length() <= 6, "釦の字は短い（切れない）: " + sn);
        eq(SkinTable.NOW, SkinTable.ORDER[0], "並び 1 つ目＝和紙");
        eq(SkinTable.FLAT_WARM, SkinTable.ORDER[1], "並び 2 つ目＝フラット暖色");
        eq(SkinTable.CLASSIC_RETRO, SkinTable.ORDER[2], "並び 3 つ目＝レトロ");
        eq("和紙", SkinTable.name(SkinTable.NOW), "名前 NOW");
        eq("和紙", SkinTable.SHORT_NAMES[0], "短縮名 NOW");
        eq("レトロ（ウィンドウ風）", SkinTable.name(SkinTable.CLASSIC_RETRO), "名前 レトロ（ウィンドウ風）");
        eq("フラット暖色", SkinTable.name(SkinTable.FLAT_WARM), "名前 フラット");
        for (String nm : SkinTable.NAMES) ok(!nm.contains("クラシック"), "一覧にクラシック暖色は無い: " + nm);
        for (int i = 0; i < SkinTable.ORDER.length; i++) {
            eq(i, SkinTable.indexOf(SkinTable.ORDER[i]), "位置の往復 " + i);
            eq(SkinTable.ORDER[i], SkinTable.idAt(i), "番号の往復 " + i);
            eq(SkinTable.NAMES[i], SkinTable.name(SkinTable.ORDER[i]), "名前は位置どおり " + i);
        }
        eq(SkinTable.NOW, SkinTable.norm(99), "範囲外は既定（和紙）");
        eq(SkinTable.NOW, SkinTable.norm(-5), "負は既定（和紙）");
        eq(SkinTable.NOW, SkinTable.norm(SkinTable.RETIRED_CLASSIC_WARM), "保存済みのクラシック暖色（1）は和紙へ");
        eq(0, SkinTable.indexOf(SkinTable.RETIRED_CLASSIC_WARM), "クラシック暖色（1）の釦の位置は和紙");
        eq(0, SkinTable.indexOf(99), "壊れた番号の位置は既定（和紙）の位置");
        eq(SkinTable.NOW, SkinTable.idAt(-1), "範囲外の位置は和紙");
        // 旧キー（新しい会話の画面だけのスキン・0＝クラシックレトロ・1＝フラット暖色・2＝クラシック暖色）の引き継ぎ
        eq(SkinTable.NOW, SkinTable.resolve(-1, -1), "どちらの値も無い＝既定（和紙）");
        eq(SkinTable.CLASSIC_RETRO, SkinTable.resolve(-1, 0), "旧 0＝レトロ窓");
        eq(SkinTable.FLAT_WARM, SkinTable.resolve(-1, 1), "旧 1＝フラット暖色");
        eq(SkinTable.NOW, SkinTable.resolve(-1, 2), "旧 2＝クラシック暖色→和紙");
        eq(SkinTable.NOW, SkinTable.resolve(-1, 77), "旧の壊れた値＝既定（和紙）");
        eq(SkinTable.NOW, SkinTable.resolve(SkinTable.RETIRED_CLASSIC_WARM, 0), "保存済みのクラシック暖色（1）→和紙（旧は見ない）");
        eq(SkinTable.FLAT_WARM, SkinTable.resolve(SkinTable.FLAT_WARM, 0), "新しいキーが先");
        eq(SkinTable.CLASSIC_RETRO, SkinTable.resolve(SkinTable.CLASSIC_RETRO, 1), "保存済みのレトロ（2）はそのまま");
        eq(SkinTable.NOW, SkinTable.resolve(SkinTable.NOW, 0), "新しいキーが今の見た目なら旧は見ない");
        eq(SkinTable.NOW, SkinTable.resolve(42, -1), "新しいキーの壊れた値＝既定（和紙）");
    }

    static void flags() {
        for (Tokens.Theme t : Tokens.THEMES) {
            SkinTable.Roles l = SkinTable.roles(SkinTable.NOW, false, t), d = SkinTable.roles(SkinTable.NOW, true, t);
            ok(l.washi && !l.dark, t.name + ": 今の見た目の明るい画面だけ和紙（既定の今の見た目のまま）");
            ok(!d.washi && d.dark, t.name + ": 今の見た目の暗い画面は和紙なし");
            ok(l.colors == t.light && d.colors == t.dark, t.name + ": 今の見た目の色はテーマの Tokens.Colors そのまま");
            eq(t.light.bg, l.bgBase, t.name + ": 地");
            eq(t.light.accentText, l.accentText, t.name + ": 強めの字");
        }
        for (int s : new int[]{SkinTable.CLASSIC_RETRO, SkinTable.FLAT_WARM}) {
            for (boolean dark : new boolean[]{false, true}) {
                SkinTable.Roles r = SkinTable.roles(s, dark, Tokens.UD);
                ok(!r.washi, SkinTable.name(s) + ": 今の見た目以外は和紙を敷かない（地の色を塗る）");
                eq(dark, r.dark, SkinTable.name(s) + ": 明暗の旗");
                eq(r.bgBase, r.colors.bg, SkinTable.name(s) + ": Pal の地は表の地");
                eq(r.bgCard, r.colors.card, SkinTable.name(s) + ": Pal のカードは表のカード");
            }
        }
        ok(SkinTable.roles(SkinTable.CLASSIC_RETRO, false, Tokens.UD).bevel, "原色は立体の縁");
        ok(SkinTable.roles(SkinTable.CLASSIC_RETRO, false, Tokens.UD).titleBar, "レトロはタイトルバー");
        ok(!SkinTable.roles(SkinTable.FLAT_WARM, false, Tokens.UD).bevel, "フラットは縁なし");
        ok(!SkinTable.roles(SkinTable.FLAT_WARM, true, Tokens.UD).titleBar, "フラットはタイトルバーなし");
        ok(!SkinTable.roles(SkinTable.NOW, false, Tokens.UD).bevel, "今の見た目は縁なし");
        // 保存済みのクラシック暖色（1）で roles を引いても和紙（落ちない）
        SkinTable.Roles old = SkinTable.roles(SkinTable.RETIRED_CLASSIC_WARM, false, Tokens.UD);
        ok(old.washi && !old.bevel, "番号 1 は和紙の表");
    }

    static void contrast() {
        for (Tokens.Theme t : Tokens.THEMES) {
            for (int s : SkinTable.ORDER) {
                for (boolean dark : new boolean[]{false, true}) {
                    SkinTable.Roles r = SkinTable.roles(s, dark, t);
                    String w = SkinTable.name(s) + (dark ? " 暗い" : " 明るい") + "（" + t.name + "）: ";
                    // 標準（端末書体）の組は 古い版の形＝TokensTest と同じく字の下限の外（輪郭の 3.0 は守る）
                    boolean exempt = s == SkinTable.NOW && t == Tokens.NOW;
                    if (!exempt) {
                        atLeast(4.5, r.fg, r.bgBase, w + "字と地");
                        atLeast(4.5, r.fg, r.bgCard, w + "字とカード");
                        atLeast(4.5, r.fg, r.pad, w + "板の上の字");
                        atLeast(4.5, r.muted, r.bgBase, w + "補足の字と地");
                        atLeast(4.5, r.muted, r.bgCard, w + "補足の字とカード");
                        atLeast(4.5, r.muted, r.pad, w + "補足の字と窪み地");
                        atLeast(4.5, r.faint, r.bgBase, w + "薄い字と地");
                        atLeast(4.5, r.faint, r.bgCard, w + "薄い字とカード");
                        atLeast(4.5, r.faint, r.bgPanel, w + "薄い字とパネル");
                        atLeast(4.5, r.accentText, r.bgBase, w + "強めの字と地");
                        atLeast(4.5, r.accentText, r.bgCard, w + "強めの字とカード");
                        atLeast(4.5, r.accentFg, r.accent, w + "強めの帯の字");
                        atLeast(4.5, Tokens.ON_STATUS, r.good, w + "成功の帯の字");
                        atLeast(4.5, Tokens.ON_STATUS, r.bad, w + "失敗の帯の字");
                        atLeast(4.5, r.hotText, r.bgBase, w + "失敗の字と地");
                        atLeast(4.5, r.hotText, r.bgCard, w + "失敗の字とカード");
                        atLeast(4.5, r.goodText, r.bgBase, w + "成功の字と地");
                        atLeast(4.5, r.goodText, r.bgCard, w + "成功の字とカード");
                        atLeast(3.0, r.warn, r.bgCard, w + "注意の印");
                        atLeast(4.5, r.titleFg, r.bgTitle, w + "タイトルバーの左端の字");
                        atLeast(4.5, r.titleFg, r.bgTitleEnd, w + "タイトルバーの右端の字");
                        atLeast(4.5, r.fg, r.accentSoft, w + "選んだ物の地の上の字");
                        atLeast(4.5, r.muted, r.accentSoft, w + "選んだ物の地の上の補足");
                        atLeast(4.5, r.fg, r.pressed, w + "押している間の字");
                        if (!dark && s == SkinTable.NOW) {
                            atLeast(4.5, r.faint, WASHI_DARK, w + "薄い字と和紙");
                            atLeast(4.5, r.muted, WASHI_DARK, w + "補足の字と和紙");
                            atLeast(4.5, r.fg, WASHI_DARK, w + "字と和紙");
                        }
                        ok(TokensTest.hueGap(r.good, r.bad) > 60, w + "成功と失敗の色合いが離れている");
                    }
                    // WCAG : 操作部品の輪郭は card・pad・bg のどれとも 3.0 以上（くっきりも同じ）
                    atLeast(3.0, r.controlLine, r.bgCard, w + "操作部品の輪郭とカード");
                    atLeast(3.0, r.controlLine, r.pad, w + "操作部品の輪郭と窪み地");
                    atLeast(3.0, r.controlLine, r.bgBase, w + "操作部品の輪郭と地");
                    atLeast(3.0, r.controlLine, r.bgInput, w + "操作部品の輪郭と入力欄");
                    // Pal へ渡す Tokens.Colors も表と同じ値
                    eq(r.controlLine, r.colors.controlLine, w + "Pal の輪郭");
                    eq(r.fg, r.colors.fg, w + "Pal の字");
                }
            }
        }
    }

    /** レトロウィンドウ・クラシック暖色の値（PC 版 skins/*.toml と同じ基準値）。 */
    static void legacyValues() {
        SkinTable.Roles rl = SkinTable.roles(SkinTable.CLASSIC_RETRO, false, Tokens.UD), rd = SkinTable.roles(SkinTable.CLASSIC_RETRO, true, Tokens.UD);
        eq(0xFFDAD6CE, rl.bgBase, "レトロ窓 明 地");
        eq(0xFFEAE7E0, rl.bgPanel, "レトロ窓 明 パネル");
        eq(0xFFF7F5F0, rl.bgCard, "レトロ窓 明 カード");
        eq(0xFFFCFBF8, rl.bgInput, "レトロ窓 明 窪み");
        eq(0xFF0A246A, rl.bgTitle, "レトロ窓 明 タイトル左");
        eq(0xFF3A6EA5, rl.bgTitleEnd, "レトロ窓 明 タイトル右");
        eq(0xFF1E2023, rd.bgBase, "レトロ窓 暗 地");
        eq(0xFF163360, rd.bgTitle, "レトロ窓 暗 タイトル左");
        eq(0xFF2E5A94, rd.bgTitleEnd, "レトロ窓 暗 タイトル右");
        SkinTable.Roles wl = SkinTable.roles(SkinTable.FLAT_WARM, false, Tokens.UD), wd = SkinTable.roles(SkinTable.FLAT_WARM, true, Tokens.UD);
        eq(0xFFFAF8F5, wl.bgBase, "フラット暖色 明 地（1.81 のまま）");
        eq(0xFF5A4A3E, wl.bgTitle, "フラット暖色 明 タイトル（1.81 のまま）");
        eq(0xFF1E1D1B, wd.bgBase, "フラット暖色 暗 地（1.81 のまま）");
        eq(4, rl.radiusDp, "レトロの角（1.81 のまま）");
        eq(12, SkinTable.roles(SkinTable.FLAT_WARM, false, Tokens.UD).radiusDp, "フラットの角（1.81 のまま）");
        // PC の B の値に合わせた薄い字
        eq(0xFF716A5F, wl.faint, "PC の B: 明るい暖色の薄い字");
        eq(0xFF9A9285, wd.faint, "PC の B: 暗い暖色の薄い字");
        eq(0xFF4B4841, rl.faint, "レトロ窓: 明るい薄い字");
        // mix（引き継ぎの新しい会話の選んだ物の地）
        eq(0xFF808080, SkinTable.mix(0xFFFFFFFF, 0xFF000000, 0.5f), "mix は不透明・半分");
    }

    /**
     * 返事の頭の区切り線の帯（Md.BAND）。地は四角の色を下の面へ 22% 混ぜた色・字は本文の色（fg）＝4 スキン × 明暗 × テーマ × 7 つの四角 × 下の面
     * （地・カード・窪み・パネル）の全部で字 4.5:1。標準の組は 古い版の形＝ほかの字と同じく下限の外。
     */
    static void bandColors() {
        for (Tokens.Theme t : Tokens.THEMES) {
            for (int s : SkinTable.ORDER) {
                for (boolean dark : new boolean[]{false, true}) {
                    SkinTable.Roles r = SkinTable.roles(s, dark, t);
                    boolean exempt = s == SkinTable.NOW && t == Tokens.NOW;
                    int[] unders = {r.bgBase, r.bgCard, r.pad, r.bgPanel};
                    java.util.Set<Integer> fills = new java.util.HashSet<>();
                    for (int sq : Md.BAND_SQUARES) {
                        int fill = Md.bandFill(r, sq);
                        fills.add(fill);
                        String w = SkinTable.name(s) + (dark ? " 暗い" : " 明るい") + "（" + t.name + "）の帯 " + new String(Character.toChars(sq)) + ": ";
                        if (exempt) continue;
                        for (int u : unders) atLeast(4.5, r.fg, Md.bandTint(fill, u), w + "字と帯の地");
                    }
                    if (!exempt) ok(fills.size() >= 6, SkinTable.name(s) + "（" + t.name + "）: 四角の色は見分けられる（" + fills.size() + " 色）");
                }
            }
        }
    }

    /**
     * 新しい役割 bgStage（映像の外側）・termBg・termFg が 3 スキン × 明暗 × テーマで揃い、
     * ターミナル本体の字が地に 4.5:1・操作の点（accent）と縁（accentFg）が見分けられ（3.0:1）・既定は和紙で明るい画面だけ和紙の画像を敷く。
     */
    static void stageRoles() {
        SkinTable.Roles dl = SkinTable.roles(SkinTable.DEFAULT, false, Tokens.theme(Tokens.DEFAULT));
        ok(dl.washi, "既定（和紙）の明るい画面は和紙の絵を敷く");
        for (int s : SkinTable.ORDER) {
            for (boolean dk : new boolean[]{false, true}) {
                eq(s == SkinTable.NOW, SkinTable.roles(s, dk, Tokens.theme(Tokens.DEFAULT)).legacy, "本流の形のままなのは和紙だけ（12/20）: " + SkinTable.name(s));
            }
        }
        ok(!SkinTable.roles(SkinTable.DEFAULT, true, Tokens.theme(Tokens.DEFAULT)).washi, "既定（和紙）の暗い画面は絵なし");
        for (Tokens.Theme t : Tokens.THEMES) {
            for (int s : SkinTable.ORDER) {
                for (boolean dark : new boolean[]{false, true}) {
                    SkinTable.Roles r = SkinTable.roles(s, dark, t);
                    String w = SkinTable.name(s) + (dark ? " 暗い" : " 明るい") + "（" + t.name + "）: ";
                    ok((r.bgStage >>> 24) == 0xFF && (r.termBg >>> 24) == 0xFF && (r.termFg >>> 24) == 0xFF, w + "新しい役割は不透明");
                    atLeast(4.5, r.termFg, r.termBg, w + "ターミナルの字と地");
                    ok(Tokens.contrast(r.termFg, 0xFF000000) > 10, w + "ターミナルの字は暗い地向けの明るい字");
                    ok(Tokens.contrast(r.termBg, 0xFF000000) < 2, w + "ターミナル本体は暗色");
                    ok(Tokens.contrast(r.bgStage, 0xFF000000) < 3, w + "映像の外側は暗色（映像に目を向ける）");
                    atLeast(s == SkinTable.NOW && t == Tokens.NOW ? 2.5 : 3.0, r.accentFg, r.accent, w + "操作の点と縁（accent と accentFg）");
                    if (!(s == SkinTable.NOW && t == Tokens.NOW)) {   // 標準（端末書体）の組は 古い版の形＝字の下限の外（contrast() と同じ）
                        atLeast(4.5, r.fg, r.accentSoft, w + "自分の吹き出しの字（accentSoft の上）");
                        atLeast(4.5, r.muted, r.accentSoft, w + "自分の吹き出しの補足（accentSoft の上）");
                    }
                }
            }
        }
    }

    static void agentTitleColors() {
        String[] distinct = {"claude", "antigravity", "codex", "local"};
        for (boolean dark : new boolean[]{false, true}) {
            SkinTable.Roles r = SkinTable.roles(SkinTable.CLASSIC_RETRO, dark, Tokens.UD);
            int[][] got = new int[distinct.length][];
            for (int i = 0; i < distinct.length; i++) {
                int[] cols = SkinTable.agentTitleColors(distinct[i], dark, r);
                eq(2, cols.length, dark + " " + distinct[i] + " 2色");
                atLeast(4.5, r.titleFg, cols[0], dark + " " + distinct[i] + " 左端と白文字");
                atLeast(4.5, r.titleFg, cols[1], dark + " " + distinct[i] + " 右端と白文字");
                got[i] = cols;
            }
            for (int i = 0; i < distinct.length; i++) {
                for (int j = i + 1; j < distinct.length; j++) {
                    ok(got[i][0] != got[j][0] || got[i][1] != got[j][1], dark + " AI 別タイトル色被り: " + distinct[i] + " vs " + distinct[j]);
                }
            }
            int[] gem = SkinTable.agentTitleColors("gemini", dark, r);
            eq(got[1][0], gem[0], dark + " gemini は antigravity と同じ左色");
            eq(got[1][1], gem[1], dark + " gemini は antigravity と同じ右色");
            for (String unknown : new String[]{null, "", "unknown"}) {
                int[] fb = SkinTable.agentTitleColors(unknown, dark, r);
                eq(r.bgTitle, fb[0], dark + " フォールバック左");
                eq(r.bgTitleEnd, fb[1], dark + " フォールバック右");
            }
        }
    }
}
