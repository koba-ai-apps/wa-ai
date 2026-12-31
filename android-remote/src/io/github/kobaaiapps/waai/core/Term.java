package io.github.kobaaiapps.waai.core;

import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Base64;
import java.util.List;
import java.util.regex.Pattern;

/**
 * スマホから PC のターミナル（PowerShell）へ打つ。
 * サーバーの口（README「ターミナル」の節）: スマホ→ tnew・tin・tsize・tclose ／ サーバー→ tok・terr・tout・tend（署名付き）。
 * caps の term2 は、鍵の通った TLS の接続で、keys.json の "admin": true の端末にだけ・config の "term": true のサーバーだけが言う（BLE の道では言わない）。
 * 打った字はサーバーの関所（/ @ ! の照らし等）を通さず、そのまま端末へ流す（それがターミナルの目的）。サーバーの記録には中身を書かない（サーバーの作り）。
 * ここは行の形と、出力（ConPTY の色・カーソルの印つきの生のバイト列）を画面の字にする小さな端末の写し（Screen）だけ＝Android に頼らない。
 */
public final class Term {
    private Term() {
    }

    /** 1 回の tin で送るバイト数の上限（サーバーの決まり）。 */
    public static final int IN_MAX = 4096;
    /** 列・行の範囲（サーバーの決まり: 列 1〜500・行 1〜200）。 */
    public static final int COLS_MAX = 500, ROWS_MAX = 200;
    /** 画面に残す行（上へ流れた分も含む）。 */
    public static final int KEEP_LINES = 2000;

    private static final Pattern NUM = Pattern.compile("[0-9]{1,9}");
    private static final Pattern WORD = Pattern.compile("[a-z]{1,12}");
    private static final Pattern B64 = Pattern.compile("[A-Za-z0-9_-]{0,6000}");

    private static String b64(byte[] b) {
        return Base64.getUrlEncoder().withoutPadding().encodeToString(b);
    }

    private static int clamp(int v, int lo, int hi) {
        return Math.max(lo, Math.min(hi, v));
    }

    /** 端末を開く行（作業フォルダはホーム＝-）。 */
    public static String newLine(int num, int cols, int rows) {
        return "tnew " + num + " - " + clamp(cols, 1, COLS_MAX) + " " + clamp(rows, 1, ROWS_MAX);
    }

    /** 大きさを替える行。 */
    public static String sizeLine(int num, int cols, int rows) {
        return "tsize " + num + " " + clamp(cols, 1, COLS_MAX) + " " + clamp(rows, 1, ROWS_MAX);
    }

    /** 閉じる行。 */
    public static String closeLine(int num) {
        return "tclose " + num;
    }

    /** 打った字の行（UTF-8 を IN_MAX バイトずつ・字の途中で切らない）。enter＝最後に Enter（\r）を足す。空なら空の並び。 */
    public static List<String> inLines(int num, String text, boolean enter) {
        List<String> out = new ArrayList<>();
        byte[] all = ((text == null ? "" : text) + (enter ? "\r" : "")).getBytes(StandardCharsets.UTF_8);
        int i = 0;
        while (i < all.length) {
            int end = Math.min(all.length, i + IN_MAX);
            while (end < all.length && end > i && (all[end] & 0xC0) == 0x80) end--;   // 続きのバイトで切らない
            byte[] part = new byte[end - i];
            System.arraycopy(all, i, part, 0, part.length);
            out.add("tin " + num + " " + b64(part));
            i = end;
        }
        return out;
    }

    /** Ctrl+C（中断）の行。 */
    public static String ctrlC(int num) {
        return "tin " + num + " " + b64(new byte[]{3});
    }

    // 打ったキーを 1 つずつそのまま ConPTY へ送る（PSReadLine の ↑ の履歴・Ctrl+R の逆検索・Tab の補完・←→ の行の直しが効く）。
    // キーは xterm と同じ VT の印にする（ConPTY はこの印を Windows のキーに戻す）。PC 版の pc_core::keys と同じ字。

    /** 特別なキー（追加キーの列・外付けのキーボード）。 */
    public enum Key { ESC, TAB, ENTER, BACKSPACE, UP, DOWN, LEFT, RIGHT, HOME, END, PGUP, PGDN, INSERT, DELETE, F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12 }

    /** 修飾の番号（xterm の ESC[1;<番>A の番＝1＋Shift 1＋Alt 2＋Ctrl 4）。修飾なしは 1。 */
    private static int modNum(boolean ctrl, boolean alt, boolean shift) {
        return 1 + (shift ? 1 : 0) + (alt ? 2 : 0) + (ctrl ? 4 : 0);
    }

    /**
     * キー → 送る字（VT の印）。appCursor＝相手がカーソルキーの型（ESC[?1h）を頼んだ時（修飾なしの矢印・Home・End は ESC O x）。
     * Backspace は DEL（0x7f・Ctrl つきは 0x08）・Enter は CR・Shift+Tab は ESC[Z。修飾つきの矢印等は ESC[1;<番>x（PSReadLine の Ctrl+← で 1 語戻る等）。
     */
    public static String keySeq(Key k, boolean ctrl, boolean alt, boolean shift, boolean appCursor) {
        int m = modNum(ctrl, alt, shift);
        String pre = alt ? "\u001b" : "";
        switch (k) {
            case ESC: return pre + "\u001b";
            case TAB: return shift ? "\u001b[Z" : pre + "\t";
            case ENTER: return pre + "\r";
            case BACKSPACE: return pre + (ctrl ? "\b" : "\u007f");
            case UP: return cursorSeq('A', m, appCursor);
            case DOWN: return cursorSeq('B', m, appCursor);
            case RIGHT: return cursorSeq('C', m, appCursor);
            case LEFT: return cursorSeq('D', m, appCursor);
            case HOME: return cursorSeq('H', m, appCursor);
            case END: return cursorSeq('F', m, appCursor);
            case INSERT: return tildeSeq(2, m);
            case DELETE: return tildeSeq(3, m);
            case PGUP: return tildeSeq(5, m);
            case PGDN: return tildeSeq(6, m);
            case F1: return m == 1 ? "\u001bOP" : "\u001b[1;" + m + "P";
            case F2: return m == 1 ? "\u001bOQ" : "\u001b[1;" + m + "Q";
            case F3: return m == 1 ? "\u001bOR" : "\u001b[1;" + m + "R";
            case F4: return m == 1 ? "\u001bOS" : "\u001b[1;" + m + "S";
            case F5: return tildeSeq(15, m);
            case F6: return tildeSeq(17, m);
            case F7: return tildeSeq(18, m);
            case F8: return tildeSeq(19, m);
            case F9: return tildeSeq(20, m);
            case F10: return tildeSeq(21, m);
            case F11: return tildeSeq(23, m);
            default: return tildeSeq(24, m);   // F12
        }
    }

    private static String cursorSeq(char f, int m, boolean appCursor) {
        if (m != 1) return "\u001b[1;" + m + f;
        return (appCursor ? "\u001bO" : "\u001b[") + f;
    }

    private static String tildeSeq(int n, int m) {
        return "\u001b[" + n + (m == 1 ? "" : ";" + m) + "~";
    }

    /** Ctrl＋字 → 制御の字（a〜z・A〜Z＝1〜26・@ と空白と 2＝0・[ と 3＝ESC・\ と 4・] と 5・^ と 6・_ と 7 と /・? と 8＝DEL）。当てはまらなければ -1。 */
    public static int ctrlChar(int cp) {
        if (cp >= 'a' && cp <= 'z' || cp >= 'A' && cp <= 'Z') return cp & 0x1F;
        switch (cp) {
            case '@': case ' ': case '2': return 0;
            case '[': case '3': return 27;
            case '\\': case '4': return 28;
            case ']': case '5': return 29;
            case '^': case '6': return 30;
            case '_': case '7': case '/': return 31;
            case '?': case '8': return 127;
            default: return -1;
        }
    }

    /**
     * 打った字（キーボードの確定した字）→ 送る字。改行は CR。ctrl・alt は最初の 1 字にだけ当てる（Ctrl＋r＝0x12＝PSReadLine の逆検索・Alt＝ESC を前に）。
     * Ctrl に当てはまらない字（日本語等）はそのまま。
     */
    public static String typed(String text, boolean ctrl, boolean alt) {
        if (text == null || text.isEmpty()) return "";
        String s = text.replace("\r\n", "\r").replace('\n', '\r');
        int cp = s.codePointAt(0);
        int n = Character.charCount(cp);
        String head = s.substring(0, n);
        if (ctrl) {
            int c = ctrlChar(cp);
            if (c >= 0) head = String.valueOf((char) c);
        }
        return (alt ? "\u001b" : "") + head + s.substring(n);
    }

    /** 打った字の行（Enter を足さない・空なら空の並び）。 */
    public static List<String> keyLines(int num, String vt) {
        return inLines(num, vt, false);
    }

    /** 1 回に貼り付けられる長さ（UTF-8 のバイト・サーバーの送り待ちは 4096 バイト × 64 行まで＝その半分）。 */
    public static final int PASTE_MAX = 128 * 1024;

    /**
     * 貼り付ける字 → 送る字。改行は CR・制御の字（タブと改行のほか・ESC も）は落とす（貼った字が印として動かない）。
     * bracketed＝相手が貼り付けの型（ESC[?2004h）を頼んだ時は ESC[200~ … ESC[201~ で囲む。
     */
    public static String paste(String text, boolean bracketed) {
        String s = (text == null ? "" : text).replace("\r\n", "\r").replace('\n', '\r');
        StringBuilder b = new StringBuilder(s.length() + 12);
        if (bracketed) b.append("\u001b[200~");
        for (int i = 0; i < s.length(); i++) {
            char c = s.charAt(i);
            if (c < 0x20 && c != '\t' && c != '\r' || c == 0x7F || c >= 0x80 && c < 0xA0) continue;
            b.append(c);
        }
        if (bracketed) b.append("\u001b[201~");
        return b.toString();
    }

    /** 貼り付けの行（IN_MAX バイトずつ）。長すぎる（PASTE_MAX を超える）時は null・空なら空の並び。 */
    public static List<String> pasteLines(int num, String text, boolean bracketed) {
        if (text == null || text.isEmpty()) return new ArrayList<>();
        String s = paste(text, bracketed);
        if (s.getBytes(StandardCharsets.UTF_8).length > PASTE_MAX) return null;
        return inLines(num, s, false);
    }

    /** 列・行の小さい方の限り（これより狭い欄でも、この数で開く＝PowerShell の表示が崩れすぎない）。 */
    public static final int COLS_MIN = 20, ROWS_MIN = 5;

    /** 欄の大きさ（字を置ける幅・高さ px）と字 1 つの幅・行の高さ（px）→ {列, 行}。まだ並んでいない（0 以下）時は null。 */
    public static int[] grid(float widthPx, float heightPx, float charW, float lineH) {
        if (widthPx <= 0 || heightPx <= 0 || charW <= 0 || lineH <= 0) return null;
        return new int[]{clamp((int) Math.floor(widthPx / charW), COLS_MIN, COLS_MAX), clamp((int) Math.floor(heightPx / lineH), ROWS_MIN, ROWS_MAX)};
    }

    /**
     * Ctrl・Alt の固定（Termux と同じ）: 押す＝次の 1 キーだけ効く・もう一度押す＝外す・長押し＝外すまで効き続ける。
     * 次のキー（打った字・追加キー）を送ったら used() で 1 回だけの分を外す。
     */
    public static final class Mods {
        public static final int OFF = 0, ONCE = 1, LOCK = 2;
        private int ctrl = OFF, alt = OFF;

        public void tap(boolean isCtrl) {
            if (isCtrl) ctrl = ctrl == OFF ? ONCE : OFF;
            else alt = alt == OFF ? ONCE : OFF;
        }

        public void hold(boolean isCtrl) {
            if (isCtrl) ctrl = LOCK;
            else alt = LOCK;
        }

        public boolean ctrl() {
            return ctrl != OFF;
        }

        public boolean alt() {
            return alt != OFF;
        }

        public int ctrlState() {
            return ctrl;
        }

        public int altState() {
            return alt;
        }

        /** 1 キー送った（1 回だけの分を外す・固定は残す）。 */
        public void used() {
            if (ctrl == ONCE) ctrl = OFF;
            if (alt == ONCE) alt = OFF;
        }

        public void clear() {
            ctrl = alt = OFF;
        }
    }

    /** サーバーから来た行の中身。kind＝tok・terr・tout・tend。 */
    public static final class Ev {
        public final String kind, word;
        public final int num, code;
        public final byte[] data;

        Ev(String kind, int num, String word, int code, byte[] data) {
            this.kind = kind;
            this.num = num;
            this.word = word;
            this.code = code;
            this.data = data;
        }
    }

    /** 「tok <番> <方式>」「terr <番> <語>」「tout <番> <b64url>」「tend <番> <終わりの番号>」→ Ev（形が違えば null）。 */
    public static Ev parse(String body) {
        String[] a = body == null ? new String[0] : body.split(" ", -1);
        if (a.length != 3 || !NUM.matcher(a[1]).matches()) return null;
        int num;
        try {
            num = Integer.parseInt(a[1]);
        } catch (NumberFormatException e) {
            return null;
        }
        switch (a[0]) {
            case "tok":
            case "terr":
                return WORD.matcher(a[2]).matches() ? new Ev(a[0], num, a[2], 0, null) : null;
            case "tout":
                if (!B64.matcher(a[2]).matches()) return null;
                try {
                    return new Ev("tout", num, null, 0, Base64.getUrlDecoder().decode(a[2]));
                } catch (IllegalArgumentException e) {
                    return null;
                }
            case "tend":
                if (!a[2].matches("-?[0-9]{1,10}")) return null;
                try {
                    return new Ev("tend", num, null, (int) Math.max(Integer.MIN_VALUE, Math.min(Integer.MAX_VALUE, Long.parseLong(a[2]))), null);
                } catch (NumberFormatException e) {
                    return null;
                }
            default:
                return null;
        }
    }

    /** terr の語 → 画面の字。 */
    public static String errNote(String word) {
        switch (word == null ? "" : word) {
            case "off": return Msg.t("term.err_off");
            case "dup": return Msg.t("words.term_dup");
            case "conn": return Msg.t("words.term_conn");
            case "full": return Msg.t("words.term_full");
            case "fail": return Msg.t("words.term_fail");
            case "deelev": return Msg.t("words.term_deelev");
            case "none": return Msg.t("words.term_none");
            case "busy": return Msg.t("words.term_busy");
            default: return Msg.t("term.err_default", "w", String.valueOf(word));
        }
    }

    /**
     * 出力の欄が空の間に出す案内。st＝開いている途中（1）・開いた（2）の時だけ・それ以外は空。
     * PC の本物の ConPTY では、最初の見える字まで PowerShell の起動だけで約 4 秒・プロファイル（oh-my-posh・fastfetch 等）が重いと 14 秒以上かかった
     * （その間に来るのは画面の型の印 ESC[?9001h 等だけ＝写しの字は空）。
     */
    public static String waitNote(int st) {
        if (st != 1 && st != 2) return "";
        return Msg.t("term.wait_note");
    }

    /** tend の終わりの番号 → 画面の字。 */
    public static String endNote(int code) {
        switch (code) {
            case -1: return Msg.t("words.tend_idle");
            case -2: return Msg.t("words.tend_closed");
            case -3: return Msg.t("words.tend_server");
            default: return Msg.t("term.ended", "c", String.valueOf(code));
        }
    }

    // ---- PowerShell の色を出す・背景と文字の色の組を選ぶ。
    // 色の番号（int）: 0＝既定・1〜256＝16 色と 256 色の番号＋1・FULL｜RGB＝フルカラー。
    // 字の色と飾り（long）: 文字色（25 ビット）｜背景色 << 25｜太字 << 50｜反転 << 51。0＝既定の色。
    static final int FULL = 0x1000000;
    static final long BOLD = 1L << 50, REV = 1L << 51;
    private static final long C_MASK = (1L << 25) - 1;

    static int fgOf(long a) {
        return (int) (a & C_MASK);
    }

    static int bgOf(long a) {
        return (int) (a >>> 25 & C_MASK);
    }

    static long withFg(long a, int c) {
        return a & ~C_MASK | c;
    }

    static long withBg(long a, int c) {
        return a & ~(C_MASK << 25) | (long) c << 25;
    }

    /** 背景が見える（既定の背景でない）か。行の後ろの空白を落とすかの見分け。 */
    static boolean showsBg(long a) {
        return bgOf(a) != 0 || (a & REV) != 0;
    }

    /** 背景と文字の色の組（⚙「表示とスリープ」で選ぶ・この端末に覚える）。16 色の色合いも組に合わせる（暗い組＝暗い背景用・白い組＝白い背景用）。 */
    public static final class Theme {
        public final String key, label;
        /** 背景・文字の色（ARGB）。 */
        public final int bg, fg;
        private final int[] pal;

        Theme(String key, String label, int bg, int fg, int[] pal) {
            this.key = key;
            this.label = label;
            this.bg = bg;
            this.fg = fg;
            this.pal = pal;
        }

        /** 番号の色（0〜15 は組の 16 色・16〜231 は 6×6×6 の色・232〜255 はグレー）。 */
        int idx(int i) {
            if (i < 16) return pal[i];
            if (i < 232) {
                int n = i - 16;
                return 0xFF000000 | lv(n / 36) << 16 | lv(n / 6 % 6) << 8 | lv(n % 6);
            }
            int g = 8 + (i - 232) * 10;
            return 0xFF000000 | g << 16 | g << 8 | g;
        }

        private static int lv(int v) {
            return v == 0 ? 0 : 55 + v * 40;
        }

        private int color(int c, boolean bold) {
            if (c >= FULL) return 0xFF000000 | c & 0xFFFFFF;
            int i = c - 1;
            return idx(bold && i < 8 ? i + 8 : i);
        }

        /** 字の色と飾りの実の色＝{文字色, 背景色}（ARGB）。背景色 0 は組の背景のまま（塗らない）。 */
        public int[] rgb(long a) {
            int f = fgOf(a), b = bgOf(a);
            int fg = f == 0 ? this.fg : color(f, (a & BOLD) != 0);
            int bg = b == 0 ? 0 : color(b, false);
            if ((a & REV) != 0) {
                int t = fg;
                fg = bg == 0 ? this.bg : bg;
                bg = t;
            }
            return new int[]{fg, bg};
        }

        /** 背景と基本の字の色だけ替えた組（16 色・鍵・名前はそのまま）。スマホのスキンの termBg・termFg を「黒・グレー」の既定に当てる。 */
        public Theme tinted(int bg, int fg) {
            return new Theme(key, label, bg, fg, pal);
        }

        /** 薄い字（最初の表示を待つ間の案内・欄の枠）の色＝文字色と背景色の中ほど。 */
        public int faint() {
            int c = 0xFF000000;
            for (int s = 0; s <= 16; s += 8) c |= ((fg >>> s & 0xFF) + (bg >>> s & 0xFF)) / 2 << s;
            return c;
        }
    }

    private static int[] pal(int... rgb) {
        int[] p = new int[16];
        for (int i = 0; i < 16; i++) p[i] = 0xFF000000 | rgb[i];
        return p;
    }

    /** 暗い背景用の 16 色（Windows Terminal の既定＝Campbell と同じ）。 */
    private static final int[] DARK_16 = pal(0x0C0C0C, 0xC50F1F, 0x13A10E, 0xC19C00, 0x0037DA, 0x881798, 0x3A96DD, 0xCCCCCC,
            0x767676, 0xE74856, 0x16C60C, 0xF9F1A5, 0x3B78FF, 0xB4009E, 0x61D6D6, 0xF2F2F2);
    /** 白い背景用の 16 色（白・黄・水色を暗くして読めるように）。 */
    private static final int[] LIGHT_16 = pal(0x0C0C0C, 0xC50F1F, 0x107C10, 0x8A6D00, 0x0037DA, 0x881798, 0x0E788A, 0x5A5A5A,
            0x767676, 0xD13438, 0x138C0E, 0x9D7B00, 0x3B78FF, 0xB4009E, 0x008A8A, 0x3C3C3C);
    /** Solarized Dark の 16 色。 */
    private static final int[] SOLARIZED_16 = pal(0x073642, 0xDC322F, 0x859900, 0xB58900, 0x268BD2, 0xD33682, 0x2AA198, 0xEEE8D5,
            0x002B36, 0xCB4B16, 0x586E75, 0x657B83, 0x839496, 0x6C71C4, 0x93A1A1, 0xFDF6E3);

    /** 選べる組（先頭が既定＝黒い背景に薄いグレーの字・PC のターミナルと同じ）。PC 版の pc_core::screen::THEMES と同じ並び・鍵・色。 */
    public static final Theme[] THEMES = {
            new Theme("default", Msg.t("theme.default"), 0xFF0C0C0C, 0xFFCCCCCC, DARK_16),
            new Theme("white", Msg.t("theme.white"), 0xFF000000, 0xFFFFFFFF, DARK_16),
            new Theme("green", Msg.t("theme.green"), 0xFF000000, 0xFF33FF66, DARK_16),
            new Theme("amber", Msg.t("theme.amber"), 0xFF000000, 0xFFFFB000, DARK_16),
            new Theme("light", Msg.t("theme.light"), 0xFFFFFFFF, 0xFF0C0C0C, LIGHT_16),
            new Theme("solarized", "Solarized", 0xFF002B36, 0xFF839496, SOLARIZED_16),
    };

    /** 設定の鍵（ui の termTheme）。 */
    public static final String THEME_PREF = "termTheme";

    /** 鍵から組（知らない鍵・null は既定）。 */
    public static Theme theme(String key) {
        for (Theme t : THEMES) if (t.key.equals(key)) return t;
        return THEMES[0];
    }

    /** 鍵の並びの番号（知らない鍵は 0）。 */
    public static int themeIndex(String key) {
        for (int i = 0; i < THEMES.length; i++) if (THEMES[i].key.equals(key)) return i;
        return 0;
    }

    /** 設定の選択肢の字。 */
    public static String[] themeLabels() {
        String[] s = new String[THEMES.length];
        for (int i = 0; i < s.length; i++) s[i] = THEMES[i].label;
        return s;
    }

    /** 色つきの画面の字（Screen.styled）。runs は 1 つの続きに 5 つ＝{始め, 終わり, 文字色, 背景色（0＝塗らない）, 太字なら 1}。 */
    public static final class Styled {
        public final String text;
        public final int[] runs;
        public final int count;

        Styled(String text, int[] runs, int count) {
            this.text = text;
            this.runs = runs;
            this.count = count;
        }
    }

    /** 1 行の字と色（全角の 2 列目は \0）。 */
    static final class Line {
        char[] ch = new char[16];
        long[] at = new long[16];
        int n;

        int length() {
            return n;
        }

        char charAt(int i) {
            return ch[i];
        }

        private void room(int cap) {
            if (cap <= ch.length) return;
            int m = Math.max(cap, ch.length * 2);
            ch = java.util.Arrays.copyOf(ch, m);
            at = java.util.Arrays.copyOf(at, m);
        }

        /** 長さを len に（縮める・伸ばす分は a の空白）。 */
        void setLength(int len, long a) {
            room(len);
            for (int i = n; i < len; i++) {
                ch[i] = ' ';
                at[i] = a;
            }
            n = len;
        }

        void set(int i, char c, long a) {
            ch[i] = c;
            at[i] = a;
        }

        void delete(int from, int to) {
            System.arraycopy(ch, to, ch, from, n - to);
            System.arraycopy(at, to, at, from, n - to);
            n -= to - from;
        }

        /** from の所へ空白を count 個差し込む。 */
        void insert(int from, int count, long a) {
            room(n + count);
            System.arraycopy(ch, from, ch, from + count, n - from);
            System.arraycopy(at, from, at, from + count, n - from);
            for (int i = from; i < from + count; i++) {
                ch[i] = ' ';
                at[i] = a;
            }
            n += count;
        }

        /** 後ろの空白を落とした字（\0 は出さない）。 */
        String plain() {
            StringBuilder b = new StringBuilder(n);
            for (int i = 0; i < n; i++) if (ch[i] != '\0') b.append(ch[i]);
            int e = b.length();
            while (e > 0 && b.charAt(e - 1) == ' ') e--;
            b.setLength(e);
            return b.toString();
        }

        /** 色つきで見せる長さ（後ろの、背景の見えない空白は落とす）。 */
        int keep() {
            int e = n;
            while (e > 0 && (ch[e - 1] == ' ' || ch[e - 1] == '\0') && !showsBg(at[e - 1])) e--;
            return e;
        }
    }

    /**
     * 出力のバイト列を画面の字にする小さな端末の写し（ConPTY が送る VT の印のうち、カーソルの移動・消去・改行と色（SGR＝ESC[…m）を解く）。
     * 行は cols で折り返す。全角の字は 2 列。上へ流れた行は KEEP_LINES まで残す。
     * 色: 16 色（30〜37・90〜97・40〜47・100〜107）・256 色（38;5;n）・フルカラー（38;2;r;g;b）・太字・反転（7）・既定の色（39・49）・元に戻す（0）。
     * 消す印（K・J・X）は今の背景色で消す（ConPTY は背景色を付けてから消す）。実の色は styled(Theme) で選んだ組から決める。
     */
    public static final class Screen {
        private int cols, rows;
        // 相手が頼んだ型（ESC[?25h/l＝カーソルを出す・ESC[?2004h/l＝貼り付けの型・ESC[?1h/l＝カーソルキーの型）
        private boolean cursorOn = true, bracketed = false, appCursor = false;
        private final List<Line> lines = new ArrayList<>();   // 全部の行（最後の rows 行が今の画面）
        private long pen = 0;   // 今の色と飾り（次に置く字に付く）
        private int top = 0;    // 今の画面の 1 行目が lines の何番目か
        private int r = 0, c = 0;   // 画面の中のカーソル
        private final byte[] pend = new byte[4];
        private int npend = 0;
        private int esc = 0;   // 0＝普通・1＝ESC の後・2＝CSI の中・3＝OSC の中・4＝OSC の中で ESC の後・5＝ESC の後の 1 字を捨てる
        private final StringBuilder csi = new StringBuilder();
        private boolean wrapNext = false;
        private boolean changed = true;   // 画面が字を取ってから中身が変わったか

        /** 前に呼んでから feed が来たか（呼ぶと下ろす）。作った直後は真。 */
        public boolean takeChanged() {
            boolean c0 = changed;
            changed = false;
            return c0;
        }

        public Screen(int cols, int rows) {
            this.cols = clamp(cols, 1, COLS_MAX);
            this.rows = clamp(rows, 1, ROWS_MAX);
            lines.add(new Line());
        }

        public int cols() {
            return cols;
        }

        public int rows() {
            return rows;
        }

        /** カーソルを出すか（相手の ESC[?25h/l）。 */
        public boolean cursorShown() {
            return cursorOn;
        }

        /** 見える字（空白でない字・背景色の見える所）が 1 つでもあるか。無い間は画面が「接続中…」を出す（カーソルも描かない）。 */
        public boolean hasText() {
            for (Line ln : lines) if (ln.keep() > 0) return true;
            return false;
        }

        /** 貼り付けの型（相手の ESC[?2004h/l）＝貼る字を ESC[200~ … ESC[201~ で囲む。 */
        public boolean bracketedPaste() {
            return bracketed;
        }

        /** カーソルキーの型（相手の ESC[?1h/l）＝矢印を ESC O x で送る。 */
        public boolean appCursor() {
            return appCursor;
        }

        /** 列・行を替える（tsize と合わせる・PC 版の Screen::resize と同じ）。今ある行はそのまま（次の出力から新しい幅で折り返す）・カーソルの行を保つ。 */
        public void resize(int cols, int rows) {
            cols = clamp(cols, 1, COLS_MAX);
            rows = clamp(rows, 1, ROWS_MAX);
            if (cols == this.cols && rows == this.rows) return;
            int abs = top + r;
            this.cols = cols;
            this.rows = rows;
            if (r >= rows) {
                top = abs + 1 - rows;
                r = rows - 1;
            }
            c = Math.min(c, cols - 1);
            wrapNext = false;
            changed = true;
        }

        private Line line(int row) {
            int i = top + row;
            while (lines.size() <= i) lines.add(new Line());
            return lines.get(i);
        }

        private void down() {
            if (r < rows - 1) {
                r++;
            } else {
                top++;
                line(r);
            }
            if (lines.size() > KEEP_LINES + rows) {
                int drop = lines.size() - KEEP_LINES - rows;
                if (drop > top) drop = top;
                lines.subList(0, drop).clear();
                top -= drop;
            }
        }

        private static boolean wide(int cp) {
            return cp >= 0x1100 && (cp <= 0x115F || cp >= 0x2E80 && cp <= 0xA4CF && cp != 0x303F || cp >= 0xAC00 && cp <= 0xD7A3
                    || cp >= 0xF900 && cp <= 0xFAFF || cp >= 0xFE30 && cp <= 0xFE4F || cp >= 0xFF00 && cp <= 0xFF60
                    || cp >= 0xFFE0 && cp <= 0xFFE6 || cp >= 0x1F300 && cp <= 0x1FAFF || cp >= 0x20000 && cp <= 0x3FFFD);
        }

        /** 私用の字（U+E000〜F8FF・面 15〜16）か。PowerShell の見た目の拡張（oh-my-posh 等）が出す Nerd Font のアイコン・Powerline の区切り。 */
        private static boolean pua(int cp) {
            return cp >= 0xE000 && cp <= 0xF8FF || cp >= 0xF0000;
        }

        /** 行の col 列目に字を置く（行は列の数だけ空白で埋めて持つ・全角の 2 列目は \0）。 */
        private void put(int cp) {
            // 私用の字はスマホの字の組に無く □ に化ける＝空白にする（列は 1 つのまま＝ConPTY の位置と合う）
            if (pua(cp)) cp = ' ';
            int w = wide(cp) ? 2 : 1;
            if (wrapNext || c + w > cols) {
                c = 0;
                wrapNext = false;
                down();
            }
            Line ln = line(r);
            if (ln.length() < c + w) ln.setLength(c + w, 0);
            // 全角の字の片方だけへ書く時は、残る片方を空白にする（半分の字が残って列がずれない・色はそのマスの物のまま）
            if (c > 0 && ln.charAt(c) == '\0') ln.ch[c - 1] = ' ';
            if (c + w < ln.length() && ln.charAt(c + w) == '\0') ln.ch[c + w] = ' ';
            // 私用の字を空白にしても、色（oh-my-posh の区切りの背景色）は残す
            ln.set(c, cp > 0xFFFF ? '?' : (char) cp, pen);   // 面の外の字（絵文字の一部）は ? にする（列の数を崩さない）
            if (w == 2) ln.set(c + 1, '\0', pen);
            c += w;
            if (c >= cols) {
                c = cols - 1;
                wrapNext = true;
            }
        }

        /** 消した所の色（今の背景色だけ＝背景色で消す）。 */
        private long blank() {
            return withBg(0, bgOf(pen));
        }

        /** 行の from 列から終わりまでを消す（既定の背景なら行を縮める・色付きなら右の端まで背景色の空白で埋める）。 */
        private void eraseFrom(int row, int from) {
            Line ln = line(row);
            long b = blank();
            if (ln.length() > from || b != 0) ln.setLength(from, 0);   // 色付きの時は from まで既定の空白で埋めてから
            if (b != 0) ln.setLength(Math.max(cols, from), b);
        }

        private void eraseLine(int mode) {
            if (mode == 0) {
                eraseFrom(r, c);
            } else if (mode == 1) {
                Line ln = line(r);
                long b = blank();
                if (b != 0 && ln.length() < c + 1) ln.setLength(c + 1, 0);
                for (int i = 0; i <= c && i < ln.length(); i++) ln.set(i, ' ', b);
            } else {
                eraseFrom(r, 0);
            }
        }

        private static int num(String x) {
            if (x.isEmpty()) return 0;
            try {
                return Integer.parseInt(x);
            } catch (NumberFormatException e) {
                return -1;
            }
        }

        /** 色（SGR・ESC[…m）。引数が無い・0 は元に戻す。38・48 は ;5;n（256 色）・;2;r;g;b（フルカラー）と、: で区切った形も読む。 */
        private void sgr(String[] p) {
            for (int i = 0; i < p.length; i++) {
                if (p[i].indexOf(':') >= 0) {   // 38:5:n・38:2::r:g:b・38:2:r:g:b（ほかの : の形は読み捨てる）
                    String[] v = p[i].split(":", -1);
                    int k = num(v[0]), how = v.length > 1 ? num(v[1]) : -1, col = -1;
                    if (how == 5 && v.length > 2) col = idxCol(num(v[2]));
                    else if (how == 2 && v.length >= 5) col = rgbCol(num(v[v.length - 3]), num(v[v.length - 2]), num(v[v.length - 1]));
                    if (col >= 0 && k == 38) pen = withFg(pen, col);
                    else if (col >= 0 && k == 48) pen = withBg(pen, col);
                    continue;
                }
                int n = num(p[i]);
                if (n == 0) pen = 0;
                else if (n == 1) pen |= BOLD;
                else if (n == 22) pen &= ~BOLD;
                else if (n == 7) pen |= REV;
                else if (n == 27) pen &= ~REV;
                else if (n >= 30 && n <= 37) pen = withFg(pen, n - 30 + 1);
                else if (n >= 90 && n <= 97) pen = withFg(pen, n - 90 + 8 + 1);
                else if (n == 39) pen = withFg(pen, 0);
                else if (n >= 40 && n <= 47) pen = withBg(pen, n - 40 + 1);
                else if (n >= 100 && n <= 107) pen = withBg(pen, n - 100 + 8 + 1);
                else if (n == 49) pen = withBg(pen, 0);
                else if (n == 38 || n == 48) {
                    int how = i + 1 < p.length ? num(p[++i]) : -1, col = -1;
                    if (how == 5) {
                        col = idxCol(i + 1 < p.length ? num(p[++i]) : -1);
                    } else if (how == 2) {
                        int rr = i + 1 < p.length ? num(p[++i]) : -1, gg = i + 1 < p.length ? num(p[++i]) : -1, bb = i + 1 < p.length ? num(p[++i]) : -1;
                        col = rgbCol(rr, gg, bb);
                    }
                    if (col >= 0) pen = n == 38 ? withFg(pen, col) : withBg(pen, col);
                }
                // 下線・斜体・点滅等は読み捨てる
            }
        }

        private static int idxCol(int n) {
            return n >= 0 && n <= 255 ? n + 1 : -1;
        }

        private static int rgbCol(int r, int g, int b) {
            return r >= 0 && r <= 255 && g >= 0 && g <= 255 && b >= 0 && b <= 255 ? FULL | r << 16 | g << 8 | b : -1;
        }

        private int arg(String[] p, int i, int def) {
            if (i >= p.length || p[i].isEmpty()) return def;
            try {
                return Integer.parseInt(p[i]);
            } catch (NumberFormatException e) {
                return def;
            }
        }

        private void doCsi(char f) {
            String s = csi.toString();
            if (s.startsWith("?") && (f == 'h' || f == 'l')) {   // カーソルを出す（25）・貼り付けの型（2004）・カーソルキーの型（1）だけ読む
                for (String q : s.substring(1).split(";", -1)) {
                    int n = num(q);
                    if (n == 25) cursorOn = f == 'h';
                    else if (n == 2004) bracketed = f == 'h';
                    else if (n == 1) appCursor = f == 'h';
                }
                return;
            }
            if (s.startsWith("?") || s.startsWith(">") || s.startsWith("=")) return;   // ほかの型の切り替えは読み捨てる
            String[] p = s.split(";", -1);
            int n1 = Math.max(1, arg(p, 0, 1));
            // 折り返し待ち（右の端に字を置いた後）を下ろすのは、カーソルを動かす・消す印だけ。色（m）では下ろさない
            // （下ろすと次の字が右の端の字を上書きする＝本物の出力で「(60%)」が「(60)」に欠けた）
            if ("ABCDEFGHJKPXdf@".indexOf(f) >= 0) wrapNext = false;
            switch (f) {
                case 'A': r = Math.max(0, r - n1); break;
                case 'B': r = Math.min(rows - 1, r + n1); break;
                case 'C': c = Math.min(cols - 1, c + n1); break;
                case 'D': c = Math.max(0, c - n1); break;
                case 'E': r = Math.min(rows - 1, r + n1); c = 0; break;
                case 'F': r = Math.max(0, r - n1); c = 0; break;
                case 'G': c = clamp(n1 - 1, 0, cols - 1); break;
                case 'd': r = clamp(n1 - 1, 0, rows - 1); break;
                case 'H':
                case 'f':
                    r = clamp(arg(p, 0, 1) - 1, 0, rows - 1);
                    c = clamp(arg(p, 1, 1) - 1, 0, cols - 1);
                    break;
                case 'K': eraseLine(arg(p, 0, 0)); break;
                case 'J': {
                    int m = arg(p, 0, 0);
                    if (m == 0) {
                        eraseLine(0);
                        for (int i = r + 1; i < rows; i++) eraseFrom(i, 0);
                    } else if (m == 1) {
                        for (int i = 0; i < r; i++) eraseFrom(i, 0);
                        eraseLine(1);
                    } else {   // 2・3＝画面を消す（上へ流れた分は残す＝今の画面だけ空にする）
                        for (int i = 0; i < rows; i++) eraseFrom(i, 0);
                    }
                    break;
                }
                case 'X': {
                    Line ln = line(r);
                    long b = blank();
                    int end = Math.min(c + n1, cols);
                    if (b != 0 && ln.length() < end) ln.setLength(end, 0);
                    for (int i = c; i < c + n1 && i < ln.length(); i++) ln.set(i, ' ', b);
                    break;
                }
                case 'P': {
                    Line ln = line(r);
                    if (c < ln.length()) ln.delete(c, Math.min(ln.length(), c + n1));
                    break;
                }
                case '@': {
                    Line ln = line(r);
                    if (ln.length() < c) ln.setLength(c, 0);
                    ln.insert(c, Math.min(n1, cols), blank());
                    if (ln.length() > cols) ln.setLength(cols, 0);
                    break;
                }
                case 'm':
                    sgr(p);
                    break;
                default:
                    break;   // そのほかは捨てる
            }
        }

        private void ch(int cp) {
            if (esc == 1) {
                esc = cp == '[' ? 2 : cp == ']' ? 3 : (cp == '(' || cp == ')' || cp == '#') ? 5 : 0;
                csi.setLength(0);
                return;
            }
            if (esc == 5) {
                esc = 0;
                return;
            }
            if (esc == 2) {
                if (cp >= 0x40 && cp <= 0x7E) {
                    esc = 0;
                    doCsi((char) cp);
                } else if (csi.length() < 64) {
                    csi.append((char) cp);
                } else {
                    esc = 0;
                }
                return;
            }
            if (esc == 3 || esc == 4) {   // OSC（ウィンドウの題など）は BEL か ESC \ まで捨てる
                if (cp == 7 || esc == 4 && cp == '\\') esc = 0;
                else esc = cp == 27 ? 4 : 3;
                return;
            }
            switch (cp) {
                case 27: esc = 1; return;
                case '\r': c = 0; wrapNext = false; return;
                case '\n': wrapNext = false; down(); return;
                case '\b': if (c > 0) c--; wrapNext = false; return;
                case '\t': c = Math.min(cols - 1, (c / 8 + 1) * 8); return;
                case 7: return;
                default:
                    if (cp < 0x20 || cp == 0x7F) return;
                    put(cp);
            }
        }

        /** 出力のバイト列を足す（UTF-8 の字が行の境で切れていても、次の分とつないで読む）。 */
        public void feed(byte[] data) {
            if (data == null) return;
            if (data.length > 0) changed = true;
            int i = 0;
            while (i < data.length) {
                int b = data[i] & 0xFF;
                if (npend == 0) {
                    if (b < 0x80) {
                        ch(b);
                        i++;
                        continue;
                    }
                    if (b < 0xC0 || b >= 0xF8) {   // 頭でないバイト・使わない形＝捨てる
                        i++;
                        continue;
                    }
                }
                pend[npend++] = (byte) b;
                i++;
                int need = (pend[0] & 0xE0) == 0xC0 ? 2 : (pend[0] & 0xF0) == 0xE0 ? 3 : 4;
                if (npend > 1 && (b & 0xC0) != 0x80) {   // 途中で頭のバイト＝前の分は捨てて読み直す
                    npend = 0;
                    i--;
                    continue;
                }
                if (npend == need) {
                    String s = new String(pend, 0, npend, StandardCharsets.UTF_8);
                    npend = 0;
                    ch(s.codePointAt(0));
                }
            }
        }

        /** 画面の字（上へ流れた分も含む・行の後ろの空白と、最後の空の行は落とす）。 */
        public String text() {
            int last = lines.size() - 1;
            while (last > 0 && lines.get(last).plain().trim().isEmpty()) last--;
            StringBuilder out = new StringBuilder();
            for (int i = 0; i <= last; i++) {
                if (i > 0) out.append('\n');
                out.append(lines.get(i).plain());
            }
            return out.toString();
        }

        /**
         * 色つきの画面の字（実の色は th の組で決める・同じ色の続きはまとめる）。text() と同じく行の後ろの空白と最後の空の行は落とすが、
         * 背景色の見える空白（oh-my-posh の帯・背景色で消した所）は残す。改行は前の続きに入れる（背景の見える続きの後だけ既定の色）。
         */
        public Styled styled(Theme th) {
            return styled(th, false);
        }

        /**
         * cursor＝カーソルの所を反転で描く（相手が ESC[?25l で隠している間は描かない）。
         * カーソルが行の終わりより先・最後の字のある行より下でも、そこまで空白・空の行を足して描く（全角の右半分にいる時は字ごと反転）。
         */
        public Styled styled(Theme th, boolean cursor) {
            int last = lines.size() - 1;
            while (last > 0 && lines.get(last).keep() == 0) last--;
            int ci = cursor && cursorOn ? top + r : -1;
            if (ci > last) last = ci;
            StringBuilder out = new StringBuilder();
            int[] runs = new int[5 * 16];
            int count = 0;
            long cur = 0;
            for (int i = 0; i <= last; i++) {
                Line ln = i < lines.size() ? lines.get(i) : new Line();
                if (i > 0) {
                    long a = count > 0 && !showsBg(cur) ? cur : 0;
                    out.append('\n');
                    count = add(runs = grow(runs, count), count, out.length() - 1, out.length(), a, cur, th);
                    cur = a;
                }
                int e = ln.keep(), cc = -1;
                if (i == ci) {
                    cc = c > 0 && c < ln.n && ln.ch[c] == '\0' ? c - 1 : c;
                    e = Math.max(e, cc + 1);
                }
                for (int k = 0; k < e; k++) {
                    char ch = k < ln.n ? ln.ch[k] : ' ';
                    if (ch == '\0') continue;
                    long at = k < ln.n ? ln.at[k] : 0;
                    if (k == cc) at ^= REV;
                    out.append(ch);
                    count = add(runs = grow(runs, count), count, out.length() - 1, out.length(), at, cur, th);
                    cur = at;
                }
            }
            return new Styled(out.toString(), runs, count);
        }

        private static int[] grow(int[] runs, int count) {
            return (count + 1) * 5 <= runs.length ? runs : java.util.Arrays.copyOf(runs, runs.length * 2);
        }

        /** 1 字（start〜end）を続きへ足す（前の続きと同じ色なら伸ばす）。新しい数を返す。 */
        private static int add(int[] runs, int count, int start, int end, long a, long prev, Theme th) {
            if (count > 0 && a == prev && runs[(count - 1) * 5 + 1] == start) {
                runs[(count - 1) * 5 + 1] = end;
                return count;
            }
            int[] c = th.rgb(a);
            int o = count * 5;
            runs[o] = start;
            runs[o + 1] = end;
            runs[o + 2] = c[0];
            runs[o + 3] = c[1];
            runs[o + 4] = (a & BOLD) != 0 ? 1 : 0;
            return count + 1;
        }
    }
}
