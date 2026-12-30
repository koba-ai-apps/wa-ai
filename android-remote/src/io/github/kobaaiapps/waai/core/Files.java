package io.github.kobaaiapps.waai.core;

import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.Base64;
import java.util.List;
import java.util.regex.Pattern;

/**
 * 会話へ送るファイルの行。
 * スマホは fput（番号・大きさ・名前）→ fdat（番号・位置・中身の base64url を CHUNK バイトずつ）→ fend（番号・sha256）を送り、
 * サーバーは確かめて PC の置き場に置き、fsaved（番号・訳・置いた場所）を返す。スマホは置いた場所を会話へ打つ文に 1 行ずつ足す（Claude が Read で読める）。
 * サーバーの pc_remote.py の FILE_MAX・FILE_CHUNK・Inbox と同じ決まり。Android に頼らない（試験で押さえる）。
 */
public final class Files {
    private Files() {}

    /** 1 個の上限（サーバーの FILE_MAX と同じ）。 */
    public static final int MAX = 20 * 1024 * 1024;
    /** 1 行の中身（バイト）＝base64url で 6000 字（サーバーの FILE_CHUNK）。 */
    public static final int CHUNK = 4500;
    /** 1 回に付けられる数。 */
    public static final int MAX_FILES = 5;
    /** 画像は長い辺をこれまでに縮めて JPEG にする（道が遅い時も止めない・写真の位置の情報も落ちる）。 */
    public static final int IMAGE_LONG = 2000, IMAGE_Q = 85;
    /** 会話へ足す 1 行の頭。 */
    public static final String PREFIX = "添付: ";

    private static final Pattern WORD = Pattern.compile("[a-z]{1,12}");
    private static final Pattern B64 = Pattern.compile("[A-Za-z0-9_-]{1,2000}");

    private static String b64(byte[] b) {
        return Base64.getUrlEncoder().withoutPadding().encodeToString(b);
    }

    /** 名前を行に載せる形へ（制御の字は _・長すぎれば拡張子を残して切る）。サーバーも直す（safe_file_name）＝ここは長さと形だけ。 */
    public static String cleanName(String name) {
        String s = name == null ? "" : name.trim();
        StringBuilder b = new StringBuilder();
        for (int i = 0; i < s.length(); i++) {
            char c = s.charAt(i);
            b.append(c < 0x20 || c == 0x7f ? '_' : c);
        }
        s = b.toString();
        if (s.isEmpty()) s = "file";
        if (s.length() > 120) {
            int dot = s.lastIndexOf('.');
            String ext = dot > 0 && s.length() - dot <= 12 ? s.substring(dot) : "";
            s = s.substring(0, 120 - ext.length()) + ext;
        }
        return s;
    }

    /** 画像を縮めて JPEG にした時の名前（拡張子を .jpg に）。 */
    public static String jpgName(String name) {
        String s = cleanName(name);
        int dot = s.lastIndexOf('.');
        return (dot > 0 ? s.substring(0, dot) : s) + ".jpg";
    }

    public static String putLine(int fid, long size, String name) {
        if (fid <= 0 || size <= 0 || size > MAX) return null;
        return "fput " + fid + " " + size + " " + b64(cleanName(name).getBytes(StandardCharsets.UTF_8));
    }

    /** data の off から CHUNK までの 1 行。 */
    public static String datLine(int fid, byte[] data, int off) {
        if (data == null || off < 0 || off >= data.length) return null;
        int n = Math.min(CHUNK, data.length - off);
        byte[] part = new byte[n];
        System.arraycopy(data, off, part, 0, n);
        return "fdat " + fid + " " + off + " " + b64(part);
    }

    public static String endLine(int fid, byte[] data) {
        return "fend " + fid + " " + sha256(data);
    }

    public static String sha256(byte[] data) {
        try {
            byte[] d = MessageDigest.getInstance("SHA-256").digest(data);
            StringBuilder b = new StringBuilder();
            for (byte x : d) b.append(String.format("%02x", x & 0xff));
            return b.toString();
        } catch (NoSuchAlgorithmException e) {
            throw new IllegalStateException(e);
        }
    }

    /** 「fsaved <番号> <訳> <場所の base64url|.>」→ {番号, 訳, 場所 or null}。ok なのに場所が無い・形が違えば null。 */
    public static Object[] saved(String line) {
        String[] p = line == null ? new String[0] : line.split(" ", -1);
        if (p.length != 4 || !p[0].equals("fsaved") || !p[1].matches("\\d{1,9}") || !WORD.matcher(p[2]).matches()) return null;
        String path = null;
        if (!p[3].equals(".")) {
            if (!B64.matcher(p[3]).matches()) return null;
            try {
                path = new String(Base64.getUrlDecoder().decode(p[3]), StandardCharsets.UTF_8);
            } catch (IllegalArgumentException e) {
                return null;
            }
            for (int i = 0; i < path.length(); i++) if (path.charAt(i) < 0x20) return null;
            if (path.isEmpty() || path.length() > 500) return null;
        }
        if ("ok".equals(p[2]) != (path != null)) return null;
        return new Object[]{Integer.parseInt(p[1]), p[2], path};
    }

    /** 送る文＝書いた文＋置いた場所を 1 行ずつ（「添付: C:/…」）。長すぎれば null（Reply.MAX_TEXT）。 */
    public static String withPaths(String text, List<String> paths) {
        StringBuilder b = new StringBuilder(text == null ? "" : text);
        for (String p : paths) {
            if (b.length() > 0) b.append('\n');
            b.append(PREFIX).append(p);
        }
        String s = b.toString();
        return s.isEmpty() || s.length() > Reply.MAX_TEXT ? null : s;
    }

    /** 大きさの字（「820 KB」「1.2 MB」）。 */
    public static String size(long n) {
        if (n < 1024) return n + " B";
        if (n < 1024 * 1024) return ((n + 1023) / 1024) + " KB";
        long t = (n * 10 + 1024 * 1024 / 2) / (1024 * 1024);
        return (t / 10) + "." + (t % 10) + " MB";
    }

    /** ファイルを付けて打った訳の字（ok は「ファイルを送りました」・だめなら打てなかった訳に「付けたまま」を足す）。 */
    public static String sayNote(String said, boolean ok) {
        return ok ? Msg.t("files.sent") : Msg.t("files.kept", "said", said);
    }

    /** サーバーの訳の語 → 字。 */
    public static String say(String word) {
        switch (word == null ? "" : word) {
            case "ok": return Msg.t("words.said_ok");
            case "stop": return Msg.t("files.stop");
            case "big": return Msg.t("files.big", "n", String.valueOf(MAX / (1024 * 1024)));
            case "bad": return Msg.t("att.bad");
            case "error": return Msg.t("att.error");
            case "timeout": return Msg.t("att.timeout");
            case "down": return Msg.t("att.down");
            case "read": return Msg.t("files.read");
            default: return Msg.t("words.srvq_failed", "why", word);
        }
    }
}
