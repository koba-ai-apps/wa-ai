import java.util.Arrays;

import io.github.kobaaiapps.waai.core.ConvSections;
import io.github.kobaaiapps.waai.core.GroupCard;
import io.github.kobaaiapps.waai.core.SkinTable;
import io.github.kobaaiapps.style.Tokens;

/**
 * 会話の一覧の群のカード（core/GroupCard の決め）の試験（javac と java だけ）。
 * スキンごとの形（角・半透明・外枠）・帯の字と件数バッジのコントラスト 4.5:1（3 スキン × 明暗 × ⚙ テーマ）・畳んだ群の「動いている」点の出し分け・数値の下限。
 */
public class GroupCardTest {
    static int n;

    static void eq(Object want, Object got, String what) {
        n++;
        if (want == null ? got != null : !want.equals(got)) throw new AssertionError(what + ": want " + want + " got " + got);
    }

    static void ok(boolean b, String what) {
        eq(true, b, what);
    }

    static void atLeast(double want, int a, int b, String what) {
        n++;
        double c = Tokens.contrast(a, b);
        if (c < want) throw new AssertionError(what + String.format("（%.2f・%.1f 以上）", c, want));
    }

    public static void main(String[] a) {
        shapes();
        washi();
        contrast();
        dot();
        System.out.println("GroupCardTest ok（" + n + "）");
    }

    static void shapes() {
        Tokens.Theme t = Tokens.NOW;
        SkinTable.Roles washi = SkinTable.roles(SkinTable.NOW, false, t), flat = SkinTable.roles(SkinTable.FLAT_WARM, false, t), retro = SkinTable.roles(SkinTable.CLASSIC_RETRO, false, t);
        eq(6, GroupCard.radiusDp(washi), "和紙は角 6dp");
        eq(11, GroupCard.radiusDp(flat), "フラット暖色は角 11dp（10〜12）");
        eq(0, GroupCard.radiusDp(retro), "レトロは角なし");
        ok(GroupCard.cardAlpha(washi) < 128 && GroupCard.cardAlpha(washi) > 0, "和紙は半透明（和紙が透ける・設計は 28%／38%）");
        ok(GroupCard.bandAlpha(washi) > GroupCard.cardAlpha(washi), "和紙の帯はカードより濃い");
        eq(255, GroupCard.cardAlpha(flat), "フラットは不透明");
        eq(255, GroupCard.cardAlpha(retro), "レトロは不透明");
        ok(GroupCard.outline(washi), "和紙は薄い外枠");
        ok(!GroupCard.outline(flat), "フラット暖色は面の色の差だけで分ける（外枠なし）");
        ok(!GroupCard.outline(retro), "レトロは立体の縁（別の描き方）");
        ok(GroupCard.BAND_DP >= 32 && GroupCard.BAND_DP <= 36, "帯の高さは 32〜36dp");
        ok(GroupCard.GAP_DP >= 8 && GroupCard.GAP_DP <= 10, "カードの間は 8〜10dp");
        ok(GroupCard.SIDE_DP >= 8 && GroupCard.SIDE_DP <= 10, "画面の左右の余白は 8〜10dp");
        ok(GroupCard.TAP_DP >= 36, "「⋯」「開く」は最低 36dp 以上（44dp）");
        ok(GroupCard.STRIPE_DP >= 2 && GroupCard.STRIPE_DP <= 3, "縦線は 2〜3dp");
        eq(retro.titleFg, GroupCard.bandText(retro), "レトロの帯の字はタイトルバーの字");
        eq(flat.fg, GroupCard.bandText(flat), "ふつうの帯の字は本文の色");
        eq(flat.muted, GroupCard.bandTextFolded(flat), "畳んだ群は字を少し落とす");
    }

    /** 和紙の時だけの値（Antigravity の設計の案 1）。1 か所（GroupCard）の定数で、係数 WASHI_ALPHA で面の透明度だけ掛けられる。 */
    static void washi() {
        Tokens.Theme t = Tokens.UD;
        SkinTable.Roles wl = SkinTable.roles(SkinTable.NOW, false, t), wd = SkinTable.roles(SkinTable.NOW, true, t),
                fl = SkinTable.roles(SkinTable.FLAT_WARM, false, t), rl = SkinTable.roles(SkinTable.CLASSIC_RETRO, false, t);
        ok(GroupCard.washi(wl) && GroupCard.washi(wd) && !GroupCard.washi(fl) && !GroupCard.washi(rl), "和紙の判定（明暗とも和紙・ほかは含まない）");
        eq(0x47FFFDF8, GroupCard.cardFill(wl), "和紙・明: カードの地 #47FFFDF8");
        eq(0x611C1916, GroupCard.cardFill(wd), "和紙・暗: カードの地 #611C1916");
        eq(0x9EF5EFE4, GroupCard.bandFill(wl), "和紙・明: 帯 #9EF5EFE4");
        eq(0xAD2A2621, GroupCard.bandFill(wd), "和紙・暗: 帯 #AD2A2621");
        eq(0x243C3024, GroupCard.bandLine(wl), "和紙・明: 帯の下線");
        eq(0x24F5EBDC, GroupCard.bandLine(wd), "和紙・暗: 帯の下線");
        eq(0x2E3C3024, GroupCard.outlineColor(wl), "和紙・明: 外枠");
        eq(0x2EF5EBDC, GroupCard.outlineColor(wd), "和紙・暗: 外枠");
        eq(0x1A3C3024, GroupCard.rowDivider(wl, 0x11223344), "和紙・明: 行の区切り");
        eq(0x1AF5EBDC, GroupCard.rowDivider(wd, 0x11223344), "和紙・暗: 行の区切り");
        eq(0x1F3C3024, GroupCard.pressedFill(wl, 0x55667788), "和紙・明: 押した時");
        eq(0x24F5EBDC, GroupCard.pressedFill(wd, 0x55667788), "和紙・暗: 押した時");
        eq(12, GroupCard.dividerInsetDp(wl, 16), "和紙: 区切りの左右 12dp");
        eq(16, GroupCard.dividerInsetDp(fl, 16), "ほかは今のまま 16dp");
        eq(10, GroupCard.gapDp(wl), "和紙: 群の間 10dp（線は引かず余白）");
        eq(GroupCard.GAP_DP, GroupCard.gapDp(fl), "ほかは今のまま");
        ok((GroupCard.bandFill(wl) >>> 24) > (GroupCard.cardFill(wl) >>> 24) && (GroupCard.bandFill(wd) >>> 24) > (GroupCard.cardFill(wd) >>> 24), "帯はカードより濃い");
        ok(Tokens.contrast(GroupCard.mutedText(wl), 0xFFF3EFE7) >= 4.5 && (GroupCard.mutedText(wl) & 0xFFFFFF) <= 0x595047, "和紙・明: 補助の字は #595047 以下の濃さ");
        ok(GroupCard.mutedText(wd) == 0xFFB5ACA0, "和紙・暗: 補助の字 #B5ACA0");
        eq(fl.muted, GroupCard.mutedText(fl), "ほかのスキンの補助の字は今のまま");
        eq(fl.bgCard | 0xFF000000, GroupCard.cardFill(fl), "フラット暖色のカードは不透明・面の色のまま");
        eq(fl.bgPanel | 0xFF000000, GroupCard.bandFill(fl), "フラット暖色の帯は不透明のまま");
        eq(fl.borderSub, GroupCard.bandLine(fl), "フラット暖色の帯の下線は今のまま");
        eq(fl.colors.line, GroupCard.rowDivider(fl, fl.colors.line), "フラット暖色の区切りは今のまま");
        eq(fl.pressed, GroupCard.pressedFill(fl, fl.pressed), "フラット暖色の押した時は今のまま");
        eq(3, GroupCard.STRIPE_DP, "帯の左の縦線は 3dp");
        ok(GroupCard.WASHI_ALPHA > 0f, "透明度の係数（1.0＝設計どおり）");
        // 和紙の上でも字が読める＝地（和紙の画像の代わりに bg）の上へカードを重ねた色で、本文・補助の字が 4.5:1 以上（3 つのテーマ × 明暗）
        for (Tokens.Theme th : Tokens.THEMES) {
            for (boolean dark : new boolean[]{false, true}) {
                SkinTable.Roles r = SkinTable.roles(SkinTable.NOW, dark, th);
                String w = th.id + (dark ? "・暗" : "・明") + ": ";
                int card = over(GroupCard.cardFill(r), r.colors.bg), band = over(GroupCard.bandFill(r), r.colors.bg);
                atLeast(4.5, r.fg, card, w + "本文の字はカードの上で 4.5:1");
                atLeast(4.5, GroupCard.bandText(r), band, w + "帯の字は 4.5:1");
                atLeast(4.5, GroupCard.mutedText(r), card, w + "補助の字はカードの上で 4.5:1");
                atLeast(4.5, GroupCard.mutedText(r), band, w + "補助の字は帯の上で 4.5:1");
            }
        }
    }

    /** fg（ARGB）を bg の上に重ねた色（不透明）。 */
    static int over(int fg, int bg) {
        double a = (fg >>> 24) / 255.0;
        int r = (int) Math.round(((fg >> 16) & 0xFF) * a + ((bg >> 16) & 0xFF) * (1 - a));
        int g = (int) Math.round(((fg >> 8) & 0xFF) * a + ((bg >> 8) & 0xFF) * (1 - a));
        int b = (int) Math.round((fg & 0xFF) * a + (bg & 0xFF) * (1 - a));
        return 0xFF000000 | (r << 16) | (g << 8) | b;
    }

    static void contrast() {
        for (int skin : SkinTable.ORDER) {
            for (Tokens.Theme t : Tokens.THEMES) {
                for (boolean dark : new boolean[]{false, true}) {
                    SkinTable.Roles r = SkinTable.roles(skin, dark, t);
                    String w = SkinTable.name(skin) + (dark ? "・暗" : "・明") + "・" + t.id + ": ";
                    atLeast(4.5, GroupCard.bandText(r), GroupCard.bandBase(r), w + "帯の字");
                    if (r.bevel) atLeast(4.5, GroupCard.bandText(r), r.bgTitleEnd, w + "タイトルバー右端でも読める");
                    if (!r.bevel) atLeast(4.5, GroupCard.bandTextFolded(r), GroupCard.bandBase(r), w + "畳んだ群の帯の字");
                    atLeast(4.5, GroupCard.badgeText(r), GroupCard.badgeBg(r), w + "件数バッジの字");
                    ok(GroupCard.bandBase(r) != r.bgCard || r.bevel, w + "帯はカードの面と見分けがつく");
                    ok(SkinTable.mix(r.accent, r.bgPanel, 1f) != r.bgPanel, w + "左の縦線は帯と見分けがつく");
                }
            }
        }
    }

    static void dot() {
        ok(GroupCard.workingDot(true, Arrays.asList(ConvSections.DONE, ConvSections.WORK)), "畳んでいて作業中が 1 本でもあれば点");
        ok(!GroupCard.workingDot(true, Arrays.asList(ConvSections.DONE, ConvSections.ASK)), "作業中が無ければ点なし（要対応・済みだけ）");
        ok(!GroupCard.workingDot(false, Arrays.asList(ConvSections.WORK)), "開いている群は点を出さない（中の行で分かる）");
        ok(!GroupCard.workingDot(true, Arrays.<Integer>asList()), "空の群は点なし");
        ok(!GroupCard.workingDot(true, null), "null は点なし");
    }
}
