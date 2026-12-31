package io.github.kobaaiapps.waai.core;

import java.nio.charset.StandardCharsets;
import java.security.GeneralSecurityException;
import java.util.Base64;
import java.util.regex.Pattern;

import javax.crypto.Mac;
import javax.crypto.spec.SecretKeySpec;

/**
 * PC のサーバー（pc-remote/pc_remote.py）と話す行の形（Android に頼らない）。
 * 1行 = 「端末の名前 通し番号 時刻(ms) 命令 [引数…] 印」。印 = HMAC-SHA256(鍵, 合言葉 + "\n" + 印の前まで) の16進。
 * 合言葉（nonce）はサーバーがつながるたびに出す使い捨て。
 */
public final class Proto {
    private Proto() {}

    public static final Pattern NAME = Pattern.compile("[a-z0-9][a-z0-9_-]{0,31}");
    public static final Pattern KEY_HEX = Pattern.compile("[0-9a-f]{64}");
    public static final int MAX_TEXT = 1000;   // サーバーの MAX_TEXT と同じ（UTF-16 の数）

    public static String body(String dev, long seq, long t, String cmd) {
        return dev + " " + seq + " " + t + " " + cmd;
    }

    public static String line(byte[] key, String nonce, String dev, long seq, long t, String cmd) {
        String b = body(dev, seq, t, cmd);
        return b + " " + sign(key, nonce, b);
    }

    public static String sign(byte[] key, String nonce, String body) {
        try {
            Mac m = Mac.getInstance("HmacSHA256");
            m.init(new SecretKeySpec(key, "HmacSHA256"));
            return hex(m.doFinal((nonce + "\n" + body).getBytes(StandardCharsets.UTF_8)));
        } catch (GeneralSecurityException e) {
            throw new IllegalStateException(e);
        }
    }

    /** 文字を送る命令（UTF-8 を base64url・= なし）。空や長すぎる時は null。 */
    public static String text(String s) {
        if (s == null || s.isEmpty() || s.length() > MAX_TEXT) return null;
        return "text " + Base64.getUrlEncoder().withoutPadding().encodeToString(s.getBytes(StandardCharsets.UTF_8));
    }

    /** 直してほしいの命令（1〜FB_MAX 字・改行は空白に・形は text と同じ）。空や長すぎる時は null。 */
    public static final int FB_MAX = 300;

    public static String fb(String s) {
        if (s == null) return null;
        s = fbClean(s);
        if (s.isEmpty() || s.codePointCount(0, s.length()) > FB_MAX) return null;
        return "fb " + Base64.getUrlEncoder().withoutPadding().encodeToString(s.getBytes(StandardCharsets.UTF_8));
    }

    /**
     * 直してほしいの字をそろえる＝制御の字・書式の字（Cc・Cf＝改行・ESC・向きを変える字など）は空白に、
     * 前後の空白（全角の空白・NBSP も＝サーバーの Python の strip と同じ）を除く。String.strip は Android 12 に無い＝自前で。
     */
    public static String fbClean(String s) {
        StringBuilder b = new StringBuilder(s.length());
        for (int i = 0; i < s.length(); ) {
            int cp = s.codePointAt(i);
            i += Character.charCount(cp);
            int t = Character.getType(cp);
            // サーバーの: 書式の字でも絵文字をつなぐ ZWJ・旗のタグの字は残す（サーバーと同じ）
            boolean keep = cp == 0x200D || cp >= 0xE0020 && cp <= 0xE007F;
            b.appendCodePoint(!keep && (t == Character.CONTROL || t == Character.FORMAT) ? ' ' : cp);
        }
        int a = 0, z = b.length();
        while (a < z && blank(b.charAt(a))) a++;
        while (z > a && blank(b.charAt(z - 1))) z--;
        return b.substring(a, z);
    }

    private static boolean blank(char c) {
        return Character.isWhitespace(c) || Character.isSpaceChar(c);
    }

    /** base64url（= なし）の UTF-8 を字に。形が違えば null。 */
    public static String unb64Text(String s) {
        return unb64Text(s, 64);
    }

    /** 使う長さの上限を渡せる読み（使用量の枠の名前はサーバーが 40 字まで＝日本語だと base64 で 160 字まで来る）。 */
    public static String unb64Text(String s, int max) {
        if (s == null || s.isEmpty() || s.length() > max) return null;
        try {
            return new String(Base64.getUrlDecoder().decode(s), StandardCharsets.UTF_8);
        } catch (IllegalArgumentException e) {
            return null;
        }
    }

    /** 貼る命令（サーバーが PC のクリップボードに置いて Ctrl＋V・形は text と同じ）。 */
    public static String paste(String s) {
        String t = text(s);
        return t == null ? null : "paste" + t.substring(4);
    }

    public static String hex(byte[] b) {
        StringBuilder sb = new StringBuilder(b.length * 2);
        for (byte x : b) sb.append(String.format("%02x", x & 0xff));
        return sb.toString();
    }

    /** 64字の16進 → 32バイト。形が違えば null。 */
    public static byte[] unhex(String s) {
        if (s == null || !KEY_HEX.matcher(s).matches()) return null;
        byte[] out = new byte[s.length() / 2];
        for (int i = 0; i < out.length; i++) out[i] = (byte) Integer.parseInt(s.substring(i * 2, i * 2 + 2), 16);
        return out;
    }

    public static boolean validName(String s) {
        return s != null && NAME.matcher(s).matches();
    }

    public static boolean validPort(int p) {
        return p >= 1024 && p <= 65535;
    }

    private static final Pattern IP = Pattern.compile("(25[0-5]|2[0-4]\\d|1\\d\\d|[1-9]?\\d)(\\.(25[0-5]|2[0-4]\\d|1\\d\\d|[1-9]?\\d)){3}");
    private static final Pattern BT = Pattern.compile("[0-9A-Fa-f]{2}(:[0-9A-Fa-f]{2}){5}");

    /** IPv4 の住所（1.2.3.4 の形だけ）。 */
    public static boolean validIp(String s) {
        return s != null && IP.matcher(s).matches();
    }

    /** Bluetooth の住所（AA:BB:CC:DD:EE:FF）。 */
    public static boolean validBt(String s) {
        return s != null && BT.matcher(s).matches();
    }
}
