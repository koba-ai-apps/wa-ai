package io.github.kobaaiapps.waai.core;

import io.github.kobaaiapps.style.Tokens;

/**
 * アプリ全体の見た目（スキン）を「役割の表」で持つ（Android に依らない＝試験で全ペアのコントラストを確かめる）。
 * 前は新しい会話の画面（NewConvSkin.of の直書き）と、一覧・会話・⚙（Style.Pal＝Tokens の UD の組）が別の色の仕組みで、
 * スキンは新しい会話の画面にしか効かなかった。
 * 今は 3 つのスキン（和紙・フラット暖色・レトロ）のどれも、この表の1か所から Pal（一覧・会話・⚙）も NewConvSkin（新しい会話）も作る。
 *
 * <ul>
 * <li>NOW＝今の見た目（既定）: 色は ⚙「テーマ」の組（UD すっきり・くっきり…）の Tokens.Colors のまま・明るい画面は和紙の地。</li>
 * <li>CLASSIC_RETRO・FLAT_WARM: PC 版（pc-client の skins/*.toml）と同じ値を手書きで写した物（役割名は PC の toml と同じ）。
 *     PC 版の toml が本流に入り、98 の値が固まってから生成へ（今は手書き・値の突き合わせは試験で）。</li>
 * </ul>
 * 手書きの値は字 4.5:1・操作部品の輪郭 3.0:1 の下限を試験（SkinTableTest）で守る。
 */
public final class SkinTable {
    private SkinTable() {
    }

    public static final int NOW = 0, CLASSIC_RETRO = 2, FLAT_WARM = 3;
    /**
     * 「クラシック暖色」は選べる一覧から外した。番号 1 は保存済みの値の読み替え用に空けておく
     * （番号は変えない＝保存済みの 0・2・3 の意味はそのまま・1 は和紙へ読み替える）。
     */
    public static final int RETIRED_CLASSIC_WARM = 1;
    /** 番号の範囲（0..COUNT-1・1 は使わない）。選べる物は {@link #ORDER}。 */
    public static final int COUNT = 4;
    /** 選べるスキンの並び（⚙の切り替えの並び）＝和紙・フラット暖色・レトロ（ウィンドウ風）。 */
    public static final int[] ORDER = {NOW, FLAT_WARM, CLASSIC_RETRO};
    /** 既定は和紙（スマホも PC 版も）。保存済みの選びは変えない。 */
    public static final int DEFAULT = NOW;
    /** アプリ全体の設定（SharedPreferences "ui"）。旧キー（新しい会話の画面だけのスキン）は {@link #LEGACY_PREF}。 */
    public static final String PREF = "skin";
    public static final String LEGACY_PREF = "newPreset.skin";

    /** ORDER と同じ並び（和紙・フラット暖色・レトロ）。 */
    public static final String[] NAMES = {"和紙", "フラット暖色", "レトロ（ウィンドウ風）"};
    /** 切り替えのボタンの字（3 つ並べても切れない短さ・ORDER と同じ並び）。 */
    public static final String[] SHORT_NAMES = {"和紙", "フラット暖色", "レトロ"};
    public static String NOTE() {
        return Msg.t("skin.note");
    }

    /** 番号 → 有効な番号。範囲外は既定・使わなくなった「クラシック暖色」（1）は和紙へ。 */
    public static int norm(int id) {
        if (id == RETIRED_CLASSIC_WARM) return NOW;
        return id >= 0 && id < COUNT ? id : DEFAULT;
    }

    /** 番号 → 一覧（ORDER・NAMES）での位置。 */
    public static int indexOf(int id) {
        int n = norm(id);
        for (int i = 0; i < ORDER.length; i++) if (ORDER[i] == n) return i;
        return 0;
    }

    /** 一覧での位置 → 番号。 */
    public static int idAt(int index) {
        return ORDER[index >= 0 && index < ORDER.length ? index : 0];
    }

    public static String name(int id) {
        return NAMES[indexOf(id)];
    }

    /** 旧キー newPreset.skin の値（0＝クラシックレトロ・1＝フラット暖色・2＝クラシック暖色）→ 今の番号（クラシック暖色は和紙へ）。 */
    public static int fromLegacy(int old) {
        switch (old) {
            case 0: return CLASSIC_RETRO;
            case 1: return FLAT_WARM;
            case 2: return NOW;
            default: return DEFAULT;
        }
    }

    /**
     * 使うスキン: 新しいキーに値があればそれ（-1＝無い・1＝今は無いクラシック暖色→和紙）・無くて旧キーに値があれば旧キーから引き継ぐ・どちらも無ければ既定。
     */
    public static int resolve(int current, int legacy) {
        if (current >= 0 && current < COUNT) return norm(current);
        if (legacy >= 0) return fromLegacy(legacy);
        return DEFAULT;
    }

    /** 1つのスキン（明るい画面か暗い画面のどちらか）の全部の役割。 */
    public static final class Roles {
        /** 形。washi＝明るい画面で地に和紙の画像を敷く（今の見た目の明るい画面だけ・ほかは地の色を塗る）。 */
        public final boolean dark, washi, bevel, titleBar;
        /**
         * 和紙（従来の標準）の形＝本流の見た目のまま（角 20dp・影・押した時の沈み・色の決め打ち）。
         * フラット暖色・レトロだけ、スキンの役割から新しい形（角・面・画面共有・ターミナル）を取る。
         */
        public final boolean legacy;
        public final int radiusDp;
        /** 面（地・パネル・カード・浮いた物・窪み・タイトルバー左端／右端）。 */
        public final int bgBase, bgPanel, bgCard, bgElev, bgInput, bgTitle, bgTitleEnd, titleFg;
        /** 枠・立体の縁。controlLine＝操作部品の輪郭（card・pad・bg のどれに対しても 3.0:1 以上）。 */
        public final int borderSub, borderStrong, controlLine, bevelHi, bevelLo;
        /** 字（fg 主・muted 補足・faint 薄い＝どれも地に 4.5:1 以上）・強め。 */
        public final int fg, muted, faint, accent, accentFg, accentText, accentSoft, pressed;
        /** 状態（good・bad は白い字の帯の塗り・hotText・goodText は地の上の字）・窪み・注意。 */
        public final int good, bad, warn, hotText, goodText, pad;
        /**
         * 画面共有の映像の外側の地（暗色・和紙は敷かない）・ターミナル本体の地と基本字（明暗どちらのスキンでも暗色の本体）。
         * 枠・キーの帯・タイトルバーだけスキンに合わせる（ANSI の色は暗い地を前提に作られている）。
         */
        public final int bgStage, termBg, termFg;
        /** Pal（一覧・会話・⚙）を作る元の Tokens の色（今の見た目はテーマの色そのもの）。 */
        public final Tokens.Colors colors;

        Roles(boolean dark, boolean washi, boolean bevel, boolean titleBar, int radiusDp,
              int bgBase, int bgPanel, int bgCard, int bgElev, int bgInput, int bgTitle, int bgTitleEnd, int titleFg,
              int borderSub, int borderStrong, int controlLine, int bevelHi, int bevelLo,
              int fg, int muted, int faint, int accent, int accentFg, int accentText, int accentSoft, int pressed,
              int good, int bad, int warn, int hotText, int goodText, int pad, int bgStage, int termBg, int termFg, boolean legacy, Tokens.Colors colors) {
            this.dark = dark;
            this.washi = washi;
            this.bevel = bevel;
            this.titleBar = titleBar;
            this.radiusDp = radiusDp;
            this.bgBase = bgBase;
            this.bgPanel = bgPanel;
            this.bgCard = bgCard;
            this.bgElev = bgElev;
            this.bgInput = bgInput;
            this.bgTitle = bgTitle;
            this.bgTitleEnd = bgTitleEnd;
            this.titleFg = titleFg;
            this.borderSub = borderSub;
            this.borderStrong = borderStrong;
            this.controlLine = controlLine;
            this.bevelHi = bevelHi;
            this.bevelLo = bevelLo;
            this.fg = fg;
            this.muted = muted;
            this.faint = faint;
            this.accent = accent;
            this.accentFg = accentFg;
            this.accentText = accentText;
            this.accentSoft = accentSoft;
            this.pressed = pressed;
            this.good = good;
            this.bad = bad;
            this.warn = warn;
            this.hotText = hotText;
            this.goodText = goodText;
            this.pad = pad;
            this.bgStage = bgStage;
            this.termBg = termBg;
            this.termFg = termFg;
            this.legacy = legacy;
            this.colors = colors;
        }
    }

    /** そのスキン・明暗・⚙「テーマ」の役割。今の見た目だけテーマの色を使う（ほかの 3 つはテーマに依らない色）。 */
    public static Roles roles(int skin, boolean dark, Tokens.Theme theme) {
        switch (norm(skin)) {
            case FLAT_WARM: return warm(dark, false, 12);
            case CLASSIC_RETRO: return retro(dark);
            default: return now(dark, theme == null ? Tokens.theme(Tokens.DEFAULT) : theme);
        }
    }

    // 状態の色（どのスキンの上でも 4.5:1 を保つ UD の値）
    private static final int L_GOOD = 0xFF2D7A35, L_BAD = 0xFF9E1F2A, L_WARN = 0xFF9A5508, L_GOOD_TEXT = 0xFF1B6026;
    private static final int D_GOOD = 0xFF2F7D3A, D_BAD = 0xFFA8323F, D_WARN = 0xFFD08A2A, D_BAD_TEXT = 0xFFF07A72, D_GOOD_TEXT = 0xFF6BCB77;
    private static final int L_SUN = 0xFFC0392B, L_SAT = 0xFF2F6DB5, D_SUN = 0xFFF08F80, D_SAT = 0xFF86B5EC;

    private static Roles now(boolean dark, Tokens.Theme t) {
        Tokens.Colors c = dark ? t.dark : t.light;
        return new Roles(dark, !dark, false, false, 12,
                c.bg, c.bg, c.card, c.pad, dark ? c.bg : c.card, c.accent, c.accent, c.onAccent,
                c.line, c.controlLine, c.controlLine, c.line, c.controlLine,
                c.fg, c.muted, c.muted, c.accent, c.onAccent, c.accentText, mix(c.accent, c.bg, 0.14f), c.pressed,
                c.good, c.bad, c.warn, c.badText, c.goodText, c.pad,
                dark ? c.bg : 0xFF232220, 0xFF16181C, 0xFFECEFF4, true, c);
    }

    /** フラット暖色（PC の flat_warm.toml）。classic＝true は立体の縁・タイトルバー付き（PC の classic_warm.toml の形）だが、選べない＝今は呼ばない。 */
    private static Roles warm(boolean dark, boolean classic, int radiusDp) {
        if (dark) {
            return build(true, classic, radiusDp,
                    0xFF1E1D1B, 0xFF252320, 0xFF2C2925, 0xFF35322D, 0xFF191816, 0xFF4A3C31, 0xFF4A3C31, 0xFFFFFFFF,
                    0xFF3E3A34, 0xFF645D53, 0xFF8C857A, 0xFF585147, 0xFF12110F,
                    0xFFF0ECE4, 0xFFB0A89B, 0xFF9A9285, 0xFFD97757, 0xFF1B1A18, 0xFFD97757, 0xFF442E26, 0xFF474139,
                    0xFF191816, 0xFF191816, 0xFFF0ECE4);
        }
        return build(false, classic, radiusDp,
                0xFFFAF8F5, 0xFFF4F1EA, 0xFFFFFFFF, 0xFFEBE6DC, 0xFFFFFFFF, 0xFF5A4A3E, 0xFF5A4A3E, 0xFFFFFFFF,
                0xFFD8D1C5, 0xFFA89E8E, 0xFF787064, 0xFFFFFFFF, 0xFFB8AFA2,
                0xFF23201C, 0xFF5C554B, 0xFF716A5F, 0xFFB4532F, 0xFFFFFFFF, 0xFFB4532F, 0xFFF4DFD5, 0xFFDFD8CC,
                0xFF262320, 0xFF191816, 0xFFF0ECE4);
    }

    /** レトロウィンドウ（PC の retro_window.toml と同じ目に優しい灰ベージュ＋クラシック OS 横グラデーションタイトルバー）。 */
    private static Roles retro(boolean dark) {
        if (dark) {
            return build(true, true, 4,
                    0xFF1E2023, 0xFF27292D, 0xFF31343A, 0xFF3B3E45, 0xFF191B1E, 0xFF163360, 0xFF2E5A94, 0xFFFFFFFF,
                    0xFF4A4E58, 0xFF959BA8, 0xFF959BA8, 0xFF959BA8, 0xFF0E0F12,
                    0xFFEDEAE4, 0xFFC2BEB6, 0xFFB0ACA4, 0xFF5588CC, 0xFF101214, 0xFF8EC0FF, 0xFF263954, 0xFF454952,
                    0xFF191B1E, 0xFF191B1E, 0xFFEDEAE4);
        }
        return build(false, true, 4,
                0xFFDAD6CE, 0xFFEAE7E0, 0xFFF7F5F0, 0xFFE2DFD7, 0xFFFCFBF8, 0xFF0A246A, 0xFF3A6EA5, 0xFFFFFFFF,
                0xFFA8A398, 0xFF635F56, 0xFF635F56, 0xFFFFFFFF, 0xFF6A665C,
                0xFF1B1B19, 0xFF3F3C36, 0xFF4B4841, 0xFF1A4684, 0xFFFFFFFF, 0xFF1A4684, 0xFFD2E0F2, 0xFFD2CEC4,
                0xFF25272B, 0xFF191B1E, 0xFFEDEAE4);
    }

    private static Roles build(boolean dark, boolean classic, int radiusDp,
                               int bgBase, int bgPanel, int bgCard, int bgElev, int bgInput, int bgTitle, int bgTitleEnd, int titleFg,
                               int borderSub, int borderStrong, int controlLine, int bevelHi, int bevelLo,
                               int fg, int muted, int faint, int accent, int accentFg, int accentText, int accentSoft, int pressed,
                               int bgStage, int termBg, int termFg) {
        int good = dark ? D_GOOD : L_GOOD, bad = dark ? D_BAD : L_BAD, warn = dark ? D_WARN : L_WARN;
        int hotText = dark ? D_BAD_TEXT : L_BAD, goodText = dark ? D_GOOD_TEXT : L_GOOD_TEXT;
        int pad = bgElev;
        Tokens.Colors c = new Tokens.Colors(bgBase, bgCard, borderSub, controlLine, fg, muted, accent, accentText, accentFg,
                good, bad, warn, pad, pressed, hotText, goodText, dark ? D_SUN : L_SUN, dark ? D_SAT : L_SAT);
        return new Roles(dark, false, classic, classic, radiusDp,
                bgBase, bgPanel, bgCard, bgElev, bgInput, bgTitle, bgTitleEnd, titleFg,
                borderSub, borderStrong, controlLine, bevelHi, bevelLo,
                fg, muted, faint, accent, accentFg, accentText, accentSoft, pressed,
                good, bad, warn, hotText, goodText, pad, bgStage, termBg, termFg, false, c);
    }

    /** 会話画面のタイトルバー用エージェント別グラデーション色（左端・右端。白文字 titleFg に対し WCAG 4.5:1 以上）。 */
    public static int[] agentTitleColors(String src, boolean dark, Roles fallback) {
        switch (src == null ? "" : src) {
            case "claude":
                return dark ? new int[]{0xFF692715, 0xFF963B20} : new int[]{0xFF7D2B14, 0xFFAE4724};
            case "antigravity":
            case "gemini":
                return dark ? new int[]{0xFF163360, 0xFF2E5A94} : new int[]{0xFF0A246A, 0xFF3A6EA5};
            case "codex":
                return dark ? new int[]{0xFF13422B, 0xFF1F5E3F} : new int[]{0xFF0F4A2C, 0xFF1E6B47};
            case "local":
                return dark ? new int[]{0xFF3A2654, 0xFF563A7A} : new int[]{0xFF452C66, 0xFF6B4B94};
            default:
                return fallback != null ? new int[]{fallback.bgTitle, fallback.bgTitleEnd}
                        : dark ? new int[]{0xFF163360, 0xFF2E5A94} : new int[]{0xFF0A246A, 0xFF3A6EA5};
        }
    }

    /** a の割合 t・b の割合 1-t で混ぜる（不透明）。 */
    public static int mix(int a, int b, float t) {
        int ar = (a >> 16) & 255, ag = (a >> 8) & 255, ab = a & 255, br = (b >> 16) & 255, bg = (b >> 8) & 255, bb = b & 255;
        return 0xFF000000 | (Math.round(br + (ar - br) * t) << 16) | (Math.round(bg + (ag - bg) * t) << 8) | Math.round(bb + (ab - bb) * t);
    }
}
