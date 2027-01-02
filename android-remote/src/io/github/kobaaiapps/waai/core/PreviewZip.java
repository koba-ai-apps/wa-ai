package io.github.kobaaiapps.waai.core;

import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.nio.ByteBuffer;
import java.nio.charset.CharacterCodingException;
import java.nio.charset.CodingErrorAction;
import java.nio.charset.StandardCharsets;
import java.util.LinkedHashMap;
import java.util.Map;
import java.util.zip.ZipEntry;
import java.util.zip.ZipInputStream;

/**
 * プレビュー（物の塊の種類 w）の中身＝zip 1 つを開いて確かめる。Android に頼らない。約束は tact-private/waai-release/PREVIEW.md の 1 節。
 * <p>
 * 端末の側でも断る物: 名前の {@code ..}・空の区切り・先頭の {@code /}・{@code \}・{@code :}・制御の字・許さない記号・重なった名前・
 * 数と大きさの上限越え（大きさは zip の宣言を信じず、開きながら数える）・_waai.json の形の誤り。
 * ファイルには何も書かない（中身は記憶の上だけ）。
 */
public final class PreviewZip {
    private PreviewZip() {
    }

    /** 束の大きさ・開いた合計・ファイルの数・1 つの大きさの上限。 */
    public static final long MAX_ZIP = 8L * 1024 * 1024;
    public static final long MAX_TOTAL = 16L * 1024 * 1024;
    public static final int MAX_FILES = 200;
    public static final long MAX_ONE = 6L * 1024 * 1024;
    /** 説明のファイルの名前と大きさの上限（数と合計には入れない）。 */
    public static final String META = "_waai.json";
    public static final int MAX_META = 64 * 1024;
    /** 名前（道の全体）の長さの上限。 */
    static final int MAX_NAME = 512;

    /** 開けた中身。 */
    public static final class Bundle {
        /** 画面に出す題（空なら呼ぶ側が塊の名前を使う）。 */
        public final String title;
        /** 最初に出す HTML の名前（files にある）。 */
        public final String entry;
        /** https://claude.ai/ で始まる住所か ""。 */
        public final String url;
        /** 外の部品の数。 */
        public final int ext;
        /** アーティファクトか。 */
        public final boolean artifact;
        /** 名前 → 中身（_waai.json は含まない）。 */
        public final Map<String, byte[]> files;

        Bundle(String title, String entry, String url, int ext, boolean artifact, Map<String, byte[]> files) {
            this.title = title;
            this.entry = entry;
            this.url = url;
            this.ext = ext;
            this.artifact = artifact;
            this.files = files;
        }
    }

    /** 開けない訳。word は物の塊の訳の語（big＝上限越え・bad＝形の誤り）。 */
    public static final class Bad extends Exception {
        private static final long serialVersionUID = 1L;
        public final String word;

        Bad(String word, String why) {
            super(why);
            this.word = word;
        }
    }

    /** 束を開いて確かめる。1 つでも約束に合わなければ丸ごと断る。 */
    public static Bundle open(byte[] zip) throws Bad {
        if (zip == null || zip.length == 0) throw new Bad("bad", "empty");
        if (zip.length > MAX_ZIP) throw new Bad("big", "zip");
        Map<String, byte[]> files = new LinkedHashMap<>();
        byte[] meta = null;
        long total = 0;
        byte[] chunk = new byte[16 * 1024];
        try (ZipInputStream in = new ZipInputStream(new ByteArrayInputStream(zip), StandardCharsets.UTF_8)) {
            ZipEntry e;
            while ((e = in.getNextEntry()) != null) {
                String name = e.getName();
                if (e.isDirectory() || !nameOk(name)) throw new Bad("bad", "name");
                boolean isMeta = META.equals(name);
                if (isMeta ? meta != null : files.containsKey(name)) throw new Bad("bad", "twice");
                if (!isMeta && files.size() >= MAX_FILES) throw new Bad("big", "count");
                long limit = isMeta ? MAX_META : MAX_ONE;
                ByteArrayOutputStream out = new ByteArrayOutputStream();
                long one = 0;
                int n;
                while ((n = in.read(chunk)) > 0) {   // 開きながら数える＝宣言の大きさが嘘でも上限で止まる
                    one += n;
                    if (one > limit || !isMeta && total + one > MAX_TOTAL) throw new Bad("big", "size");
                    out.write(chunk, 0, n);
                }
                if (isMeta) meta = out.toByteArray();
                else {
                    total += one;
                    files.put(name, out.toByteArray());
                }
                in.closeEntry();
            }
        } catch (IOException | RuntimeException ex) {   // 壊れた zip・大きさや CRC の食い違い・名前の字の誤り・端末の道の検査
            throw new Bad("bad", "zip");
        }
        if (meta == null) throw new Bad("bad", "no meta");
        return describe(meta, files);
    }

    private static Bundle describe(byte[] meta, Map<String, byte[]> files) throws Bad {
        Object top;
        try {
            top = MiniJson.parse(utf8(meta));
        } catch (IllegalArgumentException | CharacterCodingException ex) {
            throw new Bad("bad", "meta");
        }
        if (!(top instanceof Map)) throw new Bad("bad", "meta");
        Map<?, ?> m = (Map<?, ?>) top;
        Object v = m.get("v"), title = m.get("title"), entry = m.get("entry"), url = m.get("url"), ext = m.get("ext"), kind = m.get("kind");
        if (!(v instanceof Double) || (Double) v != 1.0) throw new Bad("bad", "v");
        if (!(title instanceof String) || !(entry instanceof String) || !(url instanceof String) || !(kind instanceof String)) throw new Bad("bad", "meta type");
        if (!(ext instanceof Double)) throw new Bad("bad", "ext");
        double x = (Double) ext;
        if (!(x >= 0 && x <= 1_000_000 && x == Math.floor(x))) throw new Bad("bad", "ext");
        if (!kind.equals("html") && !kind.equals("artifact")) throw new Bad("bad", "kind");
        String first = (String) entry;
        String low = first.toLowerCase(java.util.Locale.ROOT);
        if (!files.containsKey(first) || !(low.endsWith(".html") || low.endsWith(".htm"))) throw new Bad("bad", "entry");
        return new Bundle(Objs.cleanTitle((String) title), first, claudeUrl((String) url) ? (String) url : "", (int) x, kind.equals("artifact"), files);
    }

    private static String utf8(byte[] b) throws CharacterCodingException {
        String s = StandardCharsets.UTF_8.newDecoder().onMalformedInput(CodingErrorAction.REPORT).onUnmappableCharacter(CodingErrorAction.REPORT)
                .decode(ByteBuffer.wrap(b)).toString();
        return s.startsWith("\uFEFF") ? s.substring(1) : s;
    }

    /** 束の中の名前の形: 「/」でつないだ部分がそれぞれ、空でも . でも .. でもなく、ASCII は [A-Za-z0-9 ._@()+,=~-] だけ・制御や見えない字は無い。 */
    public static boolean nameOk(String name) {
        if (name == null || name.isEmpty() || name.length() > MAX_NAME) return false;
        for (String part : name.split("/", -1)) {
            if (part.isEmpty() || part.equals(".") || part.equals("..")) return false;
            for (int i = 0; i < part.length(); ) {
                int c = part.codePointAt(i);
                i += Character.charCount(c);
                if (c < 128) {
                    if (!(c >= 'a' && c <= 'z' || c >= 'A' && c <= 'Z' || c >= '0' && c <= '9' || " ._@()+,=~-".indexOf(c) >= 0)) return false;
                } else {
                    int t = Character.getType(c);
                    if (t == Character.CONTROL || t == Character.FORMAT || t == Character.SURROGATE || t == Character.UNASSIGNED
                            || t == Character.PRIVATE_USE || t == Character.LINE_SEPARATOR || t == Character.PARAGRAPH_SEPARATOR) return false;
                }
            }
        }
        return true;
    }

    /** 「claude.ai で開く」に使ってよい住所か（https://claude.ai/ で始まり、空白・制御の字・「\」が無い）。 */
    public static boolean claudeUrl(String url) {
        if (url == null || !url.startsWith("https://claude.ai/") || url.length() > 2000) return false;
        for (int i = 0; i < url.length(); i++) {
            char c = url.charAt(i);
            if (c <= 0x20 || c >= 0x7f || c == '\\') return false;
        }
        return true;
    }
}
