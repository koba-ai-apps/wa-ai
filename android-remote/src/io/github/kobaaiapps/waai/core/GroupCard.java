package io.github.kobaaiapps.waai.core;

import java.util.List;

/**
 * 会話の一覧の群（プロジェクト・状態・AI 別・日付・作業フォルダ・アーカイブ・ピン留め…）を
 * 「見出しの帯＋中の会話の行」で 1 枚のカードにして、地から切り離す決め（画面に依らない・試験あり）。描くのは ConvListView.card／header。
 * 設計は Antigravity（計画）:
 * <ul>
 * <li>見出しの帯＝地の面（bgPanel）＋下に borderSub の細い線・高さ 36dp・左に accent の細い縦線（3dp）・字は題より 1 段小さい太字・件数は accentSoft の丸いバッジ。</li>
 * <li>中の行の区切り線は左右を空ける・カードの間は 8dp・畳んだ群は帯だけの 1 行カード（動いている会話があれば小さな点）。</li>
 * <li>和紙＝影なし・角 6dp・半透明（和紙が透ける）・フラット暖色＝角 11dp・レトロ＝角なしの立体の縁で見出しをタイトルバー風に。</li>
 * <li>見出しの帯全体で開閉・「⋯」と「開く」は別の押せる所（高さは帯いっぱい・幅 44dp）。</li>
 * </ul>
 */
public final class GroupCard {
    private GroupCard() {
    }

    /** 見出しの帯の高さ（dp）。 */
    public static final int BAND_DP = 36;
    /** 左の縦線の幅（dp）。 */
    public static final int STRIPE_DP = 3;
    /** カードの間（dp）・画面の左右の余白（dp）。 */
    public static final int GAP_DP = 8, SIDE_DP = 10;
    /** 「⋯」「開く」の押せる幅（dp）。 */
    public static final int TAP_DP = 44;

    /** カードの角の丸み（dp）: 和紙 6・フラット暖色 11・レトロ 0。 */
    public static int radiusDp(SkinTable.Roles r) {
        return r.bevel ? 0 : r.legacy ? 6 : 11;
    }

    // ---- 和紙のスキンの時だけ、群のカードを半透明にして和紙が透けるようにする。
    //      値はここ 1 か所（見た目を後で変える時はここだけ）。色は ARGB（0xAARRGGBB）。他のスキンは今のまま（不透明・面の色）。

    /**
     * 和紙の時の透明度の係数（この 1 つで全部の面の透明度を掛けられる＝1.0 が設計の値・0 に近いほど和紙が透ける・1 を超えると濃くなる）。
     * 線・外枠の濃さには掛けない（面だけ）。設定には出さない。
     */
    public static final float WASHI_ALPHA = 1.0f;

    /** 和紙の群のカードか（明るい・暗いどちらも。レトロの立体・フラット暖色は含まない）。 */
    public static boolean washi(SkinTable.Roles r) {
        return !r.bevel && r.legacy;
    }

    /** 和紙の時の群のカードの間（dp・8〜10）。ほかは {@link #GAP_DP}。 */
    public static final int WASHI_GAP_DP = 10;
    /** 和紙の時の行の区切り線の左右の空き（dp）。 */
    public static final int WASHI_DIVIDER_INSET_DP = 12;

    /** 和紙: カードの地（明るい＝白っぽい生成り 28%・暗い＝墨 38%）・見出しの帯（明るい 62%・暗い 68%）。 */
    private static final int WASHI_CARD_LIGHT = 0x47FFFDF8, WASHI_CARD_DARK = 0x611C1916;
    private static final int WASHI_BAND_LIGHT = 0x9EF5EFE4, WASHI_BAND_DARK = 0xAD2A2621;
    /** 和紙: 帯の下線（1px・0.14）・カードの外枠（1px・0.18）・行の区切り（1px）・押した時。 */
    private static final int WASHI_BAND_LINE_LIGHT = 0x243C3024, WASHI_BAND_LINE_DARK = 0x24F5EBDC;
    private static final int WASHI_OUTLINE_LIGHT = 0x2E3C3024, WASHI_OUTLINE_DARK = 0x2EF5EBDC;
    private static final int WASHI_DIVIDER_LIGHT = 0x1A3C3024, WASHI_DIVIDER_DARK = 0x1AF5EBDC;
    private static final int WASHI_PRESSED_LIGHT = 0x1F3C3024, WASHI_PRESSED_DARK = 0x24F5EBDC;
    /** 和紙: 補助の字（日時など）。明るい時は #595047 以下の濃さ・暗い時は #B5ACA0 以上の明るさ（4.5:1 に近づける）。 */
    private static final int WASHI_MUTED_LIGHT = 0xFF595047, WASHI_MUTED_DARK = 0xFFB5ACA0;

    /** 面の色の透明度に {@link #WASHI_ALPHA} を掛ける。 */
    static int scaled(int argb) {
        int a = Math.max(0, Math.min(255, Math.round((argb >>> 24) * WASHI_ALPHA)));
        return (a << 24) | (argb & 0x00FFFFFF);
    }

    /** 群のカードの地（ARGB）。和紙＝半透明・ほかは面の色（不透明）。 */
    public static int cardFill(SkinTable.Roles r) {
        return washi(r) ? scaled(r.dark ? WASHI_CARD_DARK : WASHI_CARD_LIGHT) : (r.bgCard | 0xFF000000);
    }

    /** 見出しの帯の地（ARGB）。和紙＝半透明・ほかは bgPanel（不透明）。 */
    public static int bandFill(SkinTable.Roles r) {
        return washi(r) ? scaled(r.dark ? WASHI_BAND_DARK : WASHI_BAND_LIGHT) : (r.bgPanel | 0xFF000000);
    }

    /** カードの面の不透明度（0〜255）。 */
    public static int cardAlpha(SkinTable.Roles r) {
        return cardFill(r) >>> 24;
    }

    public static int bandAlpha(SkinTable.Roles r) {
        return bandFill(r) >>> 24;
    }

    /** 帯の下線の色。和紙は専用の薄い線・ほかは borderSub。 */
    public static int bandLine(SkinTable.Roles r) {
        return washi(r) ? (r.dark ? WASHI_BAND_LINE_DARK : WASHI_BAND_LINE_LIGHT) : r.borderSub;
    }

    /** 外枠を引くか。フラット暖色は面の色の差だけで分ける（薄い枠は引かない）。 */
    public static boolean outline(SkinTable.Roles r) {
        return washi(r);
    }

    /** 外枠（1px）の色（{@link #outline} が真の時）。 */
    public static int outlineColor(SkinTable.Roles r) {
        return r.dark ? WASHI_OUTLINE_DARK : WASHI_OUTLINE_LIGHT;
    }

    /** 行の区切り線の色。和紙は専用・ほかは line。 */
    public static int rowDivider(SkinTable.Roles r, int line) {
        return washi(r) ? (r.dark ? WASHI_DIVIDER_DARK : WASHI_DIVIDER_LIGHT) : line;
    }

    /** 行の区切り線の左右の空き（dp）。和紙 12・ほかは {@code other}（今までの 16）。 */
    public static int dividerInsetDp(SkinTable.Roles r, int other) {
        return washi(r) ? WASHI_DIVIDER_INSET_DP : other;
    }

    /** 押した時の地。和紙は専用・ほかは pressed。 */
    public static int pressedFill(SkinTable.Roles r, int pressed) {
        return washi(r) ? (r.dark ? WASHI_PRESSED_DARK : WASHI_PRESSED_LIGHT) : pressed;
    }

    /** 群のカードの間（dp）。 */
    public static int gapDp(SkinTable.Roles r) {
        return washi(r) ? WASHI_GAP_DP : GAP_DP;
    }

    /** 補助の字（日時・件数・2 行目など）の色。和紙だけ少し濃く（明るい）／明るく（暗い）して地との差を広げる・ほかは muted。 */
    public static int mutedText(SkinTable.Roles r) {
        return washi(r) ? (r.dark ? WASHI_MUTED_DARK : WASHI_MUTED_LIGHT) : r.muted;
    }

    /** 見出しの帯の字の色（レトロはタイトルバー風＝titleFg・ほかは本文の色）。 */
    public static int bandText(SkinTable.Roles r) {
        return r.bevel ? r.titleFg : r.fg;
    }

    /** 帯の地の色（字との 4.5:1 は試験が確かめる）。レトロはタイトルバー左端の色。 */
    public static int bandBase(SkinTable.Roles r) {
        return r.bevel ? r.bgTitle : r.bgPanel;
    }

    /** 件数のバッジの地と字（accentSoft の地に accentText の字）。 */
    public static int badgeBg(SkinTable.Roles r) {
        return r.accentSoft;
    }

    /** 件数バッジの字＝強めの字（accentText）が地（accentSoft）に 4.5:1 で読めなければ本文の色（fg）。 */
    public static int badgeText(SkinTable.Roles r) {
        return io.github.kobaaiapps.style.Tokens.contrast(r.accentText, r.accentSoft) >= 4.5 ? r.accentText : r.fg;
    }

    /** 畳んだ群の帯の字は少し落とす（開いている群より目立たせない）。 */
    public static int bandTextFolded(SkinTable.Roles r) {
        return r.bevel ? r.titleFg : r.muted;
    }

    /** 畳んだ群に「動いている会話あり」の小さな点を出すか（畳んでいて、中に作業中の会話がある時だけ）。 */
    public static boolean workingDot(boolean collapsed, List<Integer> sections) {
        if (!collapsed || sections == null) return false;
        for (int s : sections) if (s == ConvSections.WORK) return true;
        return false;
    }
}
