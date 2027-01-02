package io.github.kobaaiapps.waai.core;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/**
 * Bluetooth のマウス＋キーボードの報告の形（Android に頼らない・以前の5）。
 * 1つの報告の形（report descriptor）に印を2つ: 1＝キーボード（修飾・予備・キー6つ＝8バイト＋LED の戻り1バイト）、
 * 2＝マウス（ボタン・X・Y・ホイール・横スクロール（AC Pan）＝5バイト・動きは −127〜127）。Windows は報告の形で動く（立ち上げ用の簡易な形は使わない）。
 * ★形を変えた版では PC 側でペアリングを消して付け直す（Windows は前の形を覚えている）。
 */
public final class Hid {
    private Hid() {}

    public static final int KEYBOARD = 1;
    public static final int MOUSE = 2;
    public static final int KB_LEN = 8;
    public static final int MOUSE_LEN = 5;
    /**
     * 細かいホイールの倍率（1段を何に分けるか・1.5）。8＝Logitech の高分解能ホイールと同じ数（Linux の hid-input も 120/倍率 で読む）。
     * 120 を割り切れる（1単位＝15/120 段）。
     */
    public static final int MULT = 8;

    private static final byte[] KEYBOARD_PART = bytes(
            // キーボード（印 1）
            0x05, 0x01, 0x09, 0x06, 0xA1, 0x01, 0x85, KEYBOARD,
            0x05, 0x07, 0x19, 0xE0, 0x29, 0xE7, 0x15, 0x00, 0x25, 0x01, 0x75, 0x01, 0x95, 0x08, 0x81, 0x02,   // 修飾 8 ビット
            0x95, 0x01, 0x75, 0x08, 0x81, 0x01,                                                                 // 予備
            0x95, 0x05, 0x75, 0x01, 0x05, 0x08, 0x19, 0x01, 0x29, 0x05, 0x91, 0x02,                             // LED 5 つ（戻り）
            0x95, 0x01, 0x75, 0x03, 0x91, 0x01,                                                                 // LED の余り
            0x95, 0x06, 0x75, 0x08, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x05, 0x07, 0x19, 0x00, 0x2A, 0xFF, 0x00, 0x81, 0x00, // キー 6 つ（0〜255＝JIS の 0x87・0x89 も）
            0xC0);

    /**
     * 1.9: タッチパッド付きの形で使うマウス（印 2・細かいホイールの倍率なし＝1.4 までの形）。入力の並びは同じ 5 バイト。
     * タッチパッドの時は2本指のスクロールを Windows がする＝倍率は要らない（▲▼と帯は段）。倍率の欄を外して SDP の記録に入る大きさにする。
     */
    private static final byte[] MOUSE_PLAIN = bytes(
            0x05, 0x01, 0x09, 0x02, 0xA1, 0x01, 0x85, MOUSE, 0x09, 0x01, 0xA1, 0x00,
            0x05, 0x09, 0x19, 0x01, 0x29, 0x03, 0x15, 0x00, 0x25, 0x01, 0x95, 0x03, 0x75, 0x01, 0x81, 0x02,   // ボタン 3 つ
            0x95, 0x01, 0x75, 0x05, 0x81, 0x01,
            0x05, 0x01, 0x09, 0x30, 0x09, 0x31, 0x09, 0x38, 0x15, 0x81, 0x25, 0x7F, 0x75, 0x08, 0x95, 0x03, 0x81, 0x06, // X・Y・ホイール（相対）
            0x05, 0x0C, 0x0A, 0x38, 0x02, 0x95, 0x01, 0x81, 0x06,                                             // 横スクロール（AC Pan）
            0xC0,
            0xC0);

    private static final byte[] MOUSE_HIRES = bytes(
            // マウス（印 2）
            0x05, 0x01, 0x09, 0x02, 0xA1, 0x01, 0x85, MOUSE, 0x09, 0x01, 0xA1, 0x00,
            0x05, 0x09, 0x19, 0x01, 0x29, 0x03, 0x15, 0x00, 0x25, 0x01, 0x95, 0x03, 0x75, 0x01, 0x81, 0x02,   // ボタン 3 つ
            0x95, 0x01, 0x75, 0x05, 0x81, 0x01,
            0x05, 0x01, 0x09, 0x30, 0x09, 0x31, 0x15, 0x81, 0x25, 0x7F, 0x75, 0x08, 0x95, 0x02, 0x81, 0x06,       // X・Y（相対）
            // 1.5: ホイールと横スクロールは、それぞれ論理の括り（Collection Logical）に Resolution Multiplier（0x48・Feature 2 ビット）と一緒に入れる
            // （Microsoft「Enhanced Wheel Support in Windows」の形）。Windows が Feature を 1 に書いたら、1段＝MULT（8）の細かい値で送る。
            0xA1, 0x02,
            0x09, 0x48, 0x15, 0x00, 0x25, 0x01, 0x35, 0x01, 0x45, MULT, 0x75, 0x02, 0x95, 0x01, 0xB1, 0x02,   // 縦の倍率（Feature）
            0x35, 0x00, 0x45, 0x00,                                                                               // 物理の範囲を戻す
            0x09, 0x38, 0x15, 0x81, 0x25, 0x7F, 0x75, 0x08, 0x95, 0x01, 0x81, 0x06,                               // ホイール（相対）
            0xC0,
            0xA1, 0x02,
            0x05, 0x01, 0x09, 0x48, 0x15, 0x00, 0x25, 0x01, 0x35, 0x01, 0x45, MULT, 0x75, 0x02, 0x95, 0x01, 0xB1, 0x02, // 横の倍率（Feature）
            0x35, 0x00, 0x45, 0x00,
            0x75, 0x04, 0x95, 0x01, 0xB1, 0x03,                                                                   // Feature の余り 4 ビット
            0x05, 0x0C, 0x0A, 0x38, 0x02, 0x15, 0x81, 0x25, 0x7F, 0x75, 0x08, 0x95, 0x01, 0x81, 0x06,             // 横スクロール（AC Pan）
            0xC0,
            0xC0,
            0xC0);

    /** マウスの形（キーボード＋細かいホイールのマウス・1.5〜）。 */
    public static final byte[] DESCRIPTOR = concat(KEYBOARD_PART, MOUSE_HIRES);

    /**
     * 1.7: キーボード・マウスの後ろに高精度タッチパッドの集まり（Ptp）を足した形。⚙「PC のタッチパッドとして動く」が入の時に登録する。
     * 1.9: マウスは倍率なしの形（MOUSE_PLAIN）＝SDP の記録の 600 バイトに入る大きさに（Sdp.recordLen の試験）。
     */
    public static final byte[] DESCRIPTOR_PTP = concat(concat(KEYBOARD_PART, MOUSE_PLAIN), Ptp.collections());

    /** 登録に使う形。 */
    public static byte[] descriptor(boolean ptp) {
        return ptp ? DESCRIPTOR_PTP : DESCRIPTOR;
    }

    private static byte[] concat(byte[] a, byte[] b) {
        byte[] r = new byte[a.length + b.length];
        System.arraycopy(a, 0, r, 0, a.length);
        System.arraycopy(b, 0, r, a.length, b.length);
        return r;
    }

    /** Feature の報告（印 2・1 バイト）: ビット 0-1＝縦の倍率を使う・ビット 2-3＝横の倍率を使う。 */
    public static final int FEATURE_LEN = 1;

    /**
     * onSetReport で来た Feature の中身から値を取る（だめなら -1）。印（2）が頭に付いて来る作りにも備える:
     * 正しい値は 0・1・4・5 だけ（各 2 ビットは 0〜1）＝頭が 2 で2バイト以上なら印付きと読む。
     */
    public static int featureFrom(byte[] data) {
        if (data == null || data.length == 0) return -1;
        int v = data[0] & 0xFF;
        if (v == MOUSE && data.length >= 2) v = data[1] & 0xFF;
        v &= 0x0F;
        return (v & 0x03) <= 1 && ((v >> 2) & 0x03) <= 1 ? v : -1;
    }

    /** Windows が書いた Feature の値から {縦の倍率, 横の倍率}（書いていない・0 なら 1＝今までの段）。 */
    public static int[] multipliers(int feature) {
        return new int[]{(feature & 0x03) == 1 ? MULT : 1, ((feature >> 2) & 0x03) == 1 ? MULT : 1};
    }

    private static byte[] bytes(int... v) {
        byte[] b = new byte[v.length];
        for (int i = 0; i < v.length; i++) b[i] = (byte) v[i];
        return b;
    }

    // ---- 修飾とキーの番号（HID Usage Tables の Keyboard/Keypad）
    public static final int MOD_CTRL = 0x01;    // Left Ctrl
    /** Keyboard LANG2（0x91）＝Windows の ImeOff（VK_IME_OFF 0x1A・Microsoft「Japanese IME keyboard」の表）。押すと日本語入力が切になる。 */
    public static final int KEY_IME_OFF = 0x91;
    public static final int MOD_SHIFT = 0x02;
    public static final int MOD_ALT = 0x04;
    public static final int MOD_GUI = 0x08;     // Left GUI＝Windows キー（3本でなぞる）
    public static final int KEY_D = 0x07;
    public static final int ENTER = 0x28, ESC = 0x29, BACKSPACE = 0x2A, TAB = 0x2B, SPACE = 0x2C;
    public static final int RIGHT = 0x4F, LEFT = 0x50, DOWN = 0x51, UP = 0x52;
    public static final int ZENKAKU = 0x35;   // JIS の 半角/全角（US の ` の位置）
    public static final int INTL1 = 0x87;     // JIS の ろ（\ _）
    public static final int INTL3 = 0x89;     // JIS の ¥（¥ |）

    public static final int BTN_L = 1, BTN_R = 2;

    // LED（PC からの戻り）
    public static final int LED_NUM = 1, LED_CAPS = 2, LED_SCROLL = 4, LED_COMPOSE = 8, LED_KANA = 16;

    public static byte[] keyboard(int mod, int key) {
        byte[] r = new byte[KB_LEN];
        r[0] = (byte) mod;
        r[2] = (byte) key;
        return r;
    }

    public static byte[] keysUp() {
        return new byte[KB_LEN];
    }

    public static byte[] mouse(int buttons, int dx, int dy, int wheel) {
        return mouse(buttons, dx, dy, wheel, 0);
    }

    /** マウスの報告 5 バイト（ボタン・X・Y・ホイール・横スクロール＋で右）。 */
    public static byte[] mouse(int buttons, int dx, int dy, int wheel, int pan) {
        return new byte[]{(byte) buttons, (byte) clamp(dx), (byte) clamp(dy), (byte) clamp(wheel), (byte) clamp(pan)};
    }

    public static List<byte[]> pans(int buttons, int n) {
        List<byte[]> out = new ArrayList<>();
        while (n != 0) {
            int s = clamp(n);
            out.add(mouse(buttons, 0, 0, 0, s));
            n -= s;
        }
        return out;
    }

    static int clamp(int v) {
        return Math.max(-127, Math.min(127, v));
    }

    /** 大きな動きを −127〜127 の報告に分ける（ボタンは押したまま）。 */
    public static List<byte[]> moves(int buttons, int dx, int dy) {
        List<byte[]> out = new ArrayList<>();
        while (dx != 0 || dy != 0) {
            int sx = clamp(dx), sy = clamp(dy);
            out.add(mouse(buttons, sx, sy, 0));
            dx -= sx;
            dy -= sy;
        }
        return out;
    }

    public static List<byte[]> wheels(int buttons, int n) {
        List<byte[]> out = new ArrayList<>();
        while (n != 0) {
            int s = clamp(n);
            out.add(mouse(buttons, 0, 0, s));
            n -= s;
        }
        return out;
    }

    /** 決まったキーの名前（PC のサーバーの KEYS と同じ名前）→ 修飾<<8 | キー。知らない名前は -1。 */
    public static int namedKey(String name) {
        if (name == null) return -1;
        switch (name) {
            case "enter": return ENTER;
            case "esc": return ESC;
            case "backspace": return BACKSPACE;
            case "tab": return TAB;
            case "alttab": return MOD_ALT << 8 | TAB;
            case "wintab": return MOD_GUI << 8 | TAB;    // タスクビュー
            case "wind": return MOD_GUI << 8 | KEY_D;    // デスクトップを出す
            case "left": return LEFT;
            case "up": return UP;
            case "right": return RIGHT;
            case "down": return DOWN;
            case "zenkaku": return ZENKAKU;
            default: return -1;
        }
    }

    /** 文字 → キー（PC の配列ごと）。送れるのは ASCII（と JIS の ¥）だけ。日本語・絵文字は -1。 */
    public static final class Keymap {
        public final String name;
        private final Map<Character, Integer> map = new HashMap<>();

        private Keymap(String name) {
            this.name = name;
            for (char c = 'a'; c <= 'z'; c++) {
                put(c, 0x04 + (c - 'a'));
                put(Character.toUpperCase(c), MOD_SHIFT << 8 | (0x04 + (c - 'a')));
            }
            for (char c = '1'; c <= '9'; c++) put(c, 0x1E + (c - '1'));
            put('0', 0x27);
            put(' ', SPACE);
            put('\n', ENTER);
            put('\t', TAB);
        }

        private void put(char c, int v) {
            map.put(c, v);
        }

        private void s(char c, int key) {
            put(c, MOD_SHIFT << 8 | key);
        }

        /** 修飾<<8 | キー。送れない字は -1。 */
        public int code(char c) {
            Integer v = map.get(c);
            return v == null ? -1 : v;
        }

        /** 全部送れる字か（1字でも送れなければ false＝何も送らない）。 */
        public boolean canType(String s) {
            if (s == null || s.isEmpty()) return false;
            for (int i = 0; i < s.length(); i++) if (code(s.charAt(i)) < 0) return false;
            return true;
        }

        /** 日本語の配列（JIS）＝PC の既定（以前の6）。 */
        public static Keymap jis() {
            Keymap k = new Keymap("JIS");
            String shifted = "!\"#$%&'()";
            for (int i = 0; i < shifted.length(); i++) k.s(shifted.charAt(i), 0x1E + i);
            k.put('-', 0x2D);
            k.s('=', 0x2D);
            k.put('^', 0x2E);
            k.s('~', 0x2E);
            k.put('@', 0x2F);
            k.s('`', 0x2F);
            k.put('[', 0x30);
            k.s('{', 0x30);
            k.put(']', 0x32);
            k.s('}', 0x32);
            k.put(';', 0x33);
            k.s('+', 0x33);
            k.put(':', 0x34);
            k.s('*', 0x34);
            k.put(',', 0x36);
            k.s('<', 0x36);
            k.put('.', 0x37);
            k.s('>', 0x37);
            k.put('/', 0x38);
            k.s('?', 0x38);
            k.put('\\', INTL1);
            k.s('_', INTL1);
            k.put('¥', INTL3);
            k.s('|', INTL3);
            return k;
        }

        /** 英語の配列（US）。 */
        public static Keymap us() {
            Keymap k = new Keymap("US");
            String shifted = "!@#$%^&*()";
            for (int i = 0; i < 9; i++) k.s(shifted.charAt(i), 0x1E + i);
            k.s(')', 0x27);
            k.put('-', 0x2D);
            k.s('_', 0x2D);
            k.put('=', 0x2E);
            k.s('+', 0x2E);
            k.put('[', 0x2F);
            k.s('{', 0x2F);
            k.put(']', 0x30);
            k.s('}', 0x30);
            k.put('\\', 0x31);
            k.s('|', 0x31);
            k.put(';', 0x33);
            k.s(':', 0x33);
            k.put('\'', 0x34);
            k.s('"', 0x34);
            k.put('`', 0x35);
            k.s('~', 0x35);
            k.put(',', 0x36);
            k.s('<', 0x36);
            k.put('.', 0x37);
            k.s('>', 0x37);
            k.put('/', 0x38);
            k.s('?', 0x38);
            return k;
        }

        public static Keymap of(String name) {
            return "US".equals(name) ? us() : jis();
        }
    }

    /** 文字を「押す・離す」の報告の列に（1字ごとに押して離す＝同じ字が続いても間に離すが入る）。送れない字があれば null。 */
    public static List<byte[]> typing(String s, Keymap map) {
        if (!map.canType(s)) return null;
        List<byte[]> out = new ArrayList<>();
        for (int i = 0; i < s.length(); i++) {
            int c = map.code(s.charAt(i));
            out.add(keyboard(c >> 8, c & 0xFF));
            out.add(keysUp());
        }
        return out;
    }
}
