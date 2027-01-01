package io.github.kobaaiapps.waai.core;

import java.util.Locale;

/**
 * 書体の選び（PC 版の settings.json の `typeface` と同じ決め）。値は 空（標準＝今の書体）・klee（教科書体 Klee One）・
 * kaisei（楷書寄り Kaisei Opti）・file:名前（利用者が選んだ書体のファイル＝アプリの置き場 files/fonts/名前）。Android に頼らない（試験は MsgTest）。
 * 書体は本文（画面の字）に効かせ、コード・ターミナルの等幅は変えない。字が欠ければ標準の書体で出す（Style が予備に付ける）。
 */
public final class Face {
    private Face() {
    }

    /** ui の鍵。 */
    public static final String PREF = "face";
    public static final String STANDARD = "", DEVICE = "device", KLEE = "klee", KAISEI = "kaisei", FILE = "file:";
    /** 書体のファイルの大きさの上限（これを超える物は読まない＝端末の置き場と記憶を食わない）。 */
    public static final long MAX_BYTES = 40L * 1024 * 1024;
    /** assets の置き場。 */
    public static final String ASSET_KLEE = "fonts/KleeOne-Regular.ttf", ASSET_KAISEI = "fonts/KaiseiOpti-Regular.ttf";
    /** 太さのスライドが SemiBold の側の時に使う Klee One の SemiBold。 */
    public static final String ASSET_KLEE_SEMI = "fonts/KleeOne-SemiBold.ttf";

    /** 同梱の書体の assets の道（太さが SemiBold の側なら Klee One は SemiBold・ほかは asset と同じ）。 */
    public static String asset(String s, boolean semi) {
        return semi && KLEE.equals(s) ? ASSET_KLEE_SEMI : asset(s);
    }

    /** 知らない値は標準へ。 */
    public static String normalize(String s) {
        if (s == null) return STANDARD;
        if (DEVICE.equals(s) || KLEE.equals(s) || KAISEI.equals(s)) return s;
        if (s.startsWith(FILE) && okFileName(s.substring(FILE.length()))) return s;
        return STANDARD;
    }

    public static boolean isFile(String s) {
        return s != null && s.startsWith(FILE) && okFileName(s.substring(FILE.length()));
    }

    /** file:名前 → 名前（それ以外は null）。 */
    public static String fileName(String s) {
        return isFile(s) ? s.substring(FILE.length()) : null;
    }

    /** 同梱の書体の assets の道（無ければ null）。 */
    public static String asset(String s) {
        if (KLEE.equals(s)) return ASSET_KLEE;
        if (KAISEI.equals(s)) return ASSET_KAISEI;
        return null;
    }

    /** seg の何番目か（0 標準・1 端末の書体・2 教科書体・3 楷書寄り・4 ファイル）。 */
    public static int index(String s) {
        String n = normalize(s);
        if (DEVICE.equals(n)) return 1;
        if (KLEE.equals(n)) return 2;
        if (KAISEI.equals(n)) return 3;
        return isFile(n) ? 4 : 0;
    }

    /** 端末の書体（Android の書体をそのまま使う・標準の BIZ UDPGothic を使わない）か。 */
    public static boolean isDevice(String s) {
        return DEVICE.equals(normalize(s));
    }

    /**
     * 前の版は「標準（端末書体）」のテーマが端末の書体を決めていた。
     * そのテーマ（0 番）を選んでいて書体が標準のままの人は、書体を「端末の書体」へ移して見た目を変えない。移す時は true。
     */
    public static boolean migrateFromTheme(int theme, String face) {
        return theme == 0 && normalize(face).isEmpty();
    }

    /** 置き場に写す名前として安全か（道を含まない・.ttf .otf .ttc .otc・80 字まで）。 */
    public static boolean okFileName(String name) {
        if (name == null || name.isEmpty() || name.length() > 80) return false;
        if (name.indexOf('/') >= 0 || name.indexOf('\\') >= 0 || name.indexOf(':') >= 0 || name.startsWith(".") || name.contains("..")) return false;
        for (int i = 0; i < name.length(); i++) if (name.charAt(i) < 0x20) return false;
        String l = name.toLowerCase(Locale.ROOT);
        return l.endsWith(".ttf") || l.endsWith(".otf") || l.endsWith(".ttc") || l.endsWith(".otc");
    }

    /** 選んだ書体の表示名から置き場の名前を作る（道・禁止の字を「_」に・拡張子が無ければ null）。 */
    public static String safeName(String display) {
        if (display == null) return null;
        int cut = Math.max(display.lastIndexOf('/'), display.lastIndexOf('\\'));
        String n = cut >= 0 ? display.substring(cut + 1) : display;
        StringBuilder b = new StringBuilder();
        for (int i = 0; i < n.length(); i++) {
            char c = n.charAt(i);
            b.append(c < 0x20 || c == ':' || c == '*' || c == '?' || c == '"' || c == '<' || c == '>' || c == '|' ? '_' : c);
        }
        String s = b.toString().trim();
        while (s.startsWith(".")) s = s.substring(1);
        s = s.replace("..", "_");
        if (s.length() > 80) {   // 拡張子を残して切る
            int dot = s.lastIndexOf('.');
            String ext = dot > 0 ? s.substring(dot) : "";
            s = s.substring(0, 80 - ext.length()) + ext;
        }
        return okFileName(s) ? s : null;
    }
}
