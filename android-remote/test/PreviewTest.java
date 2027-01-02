import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Paths;
import java.util.ArrayList;
import java.util.Base64;
import java.util.List;
import java.util.Random;
import java.util.zip.CRC32;
import java.util.zip.Deflater;
import java.util.zip.DeflaterOutputStream;

import io.github.kobaaiapps.waai.core.Conv;
import io.github.kobaaiapps.waai.core.Link;
import io.github.kobaaiapps.waai.core.Msg;
import io.github.kobaaiapps.waai.core.Objs;
import io.github.kobaaiapps.waai.core.Out;
import io.github.kobaaiapps.waai.core.Pipe;
import io.github.kobaaiapps.waai.core.PreviewPolicy;
import io.github.kobaaiapps.waai.core.PreviewZip;
import io.github.kobaaiapps.waai.core.Proto;

/**
 * プレビュー（物の塊の種類 w・waai-release/PREVIEW.md のスマホの側）の試験: zip の束を開いて確かめる・CSP の字・住所の判断・拡張子 → 型・
 * caps の有無で宣言が変わる・WebView の守りがソースにある事。javac と java だけ。args＝android-remote の道。
 */
public class PreviewTest {
    static int n;
    static final String TOK = "0123456789abcdef0123456789abcdef";
    static final String B = "https://preview.invalid/" + TOK + "/";

    static void eq(Object want, Object got, String what) {
        n++;
        if (want == null ? got != null : !want.equals(got)) throw new AssertionError(what + ": want " + want + " got " + got);
    }

    static void ok(boolean b, String what) {
        eq(true, b, what);
    }

    static byte[] utf(String s) {
        return s.getBytes(StandardCharsets.UTF_8);
    }

    // ---- 試しの zip（重なった名前・嘘の大きさも作れるように、頭から手で組む）

    static void le(ByteArrayOutputStream o, long v, int bytes) {
        for (int i = 0; i < bytes; i++) o.write((int) (v >>> (8 * i)) & 255);
    }

    /** zip の中の 1 つ。declared＝頭に書く開いた大きさ（嘘も書ける）。 */
    static byte[] entry(byte[] name, byte[] data, boolean deflate, long declared) throws IOException {
        byte[] body = data;
        if (deflate) {
            ByteArrayOutputStream z = new ByteArrayOutputStream();
            Deflater d = new Deflater(Deflater.BEST_COMPRESSION, true);
            try (DeflaterOutputStream out = new DeflaterOutputStream(z, d)) {
                out.write(data);
            }
            d.end();
            body = z.toByteArray();
        }
        CRC32 crc = new CRC32();
        crc.update(data);
        ByteArrayOutputStream o = new ByteArrayOutputStream();
        le(o, 0x04034b50L, 4);
        le(o, 20, 2);
        le(o, 0x0800, 2);   // 名前は UTF-8
        le(o, deflate ? 8 : 0, 2);
        le(o, 0, 4);
        le(o, crc.getValue(), 4);
        le(o, body.length, 4);
        le(o, declared, 4);
        le(o, name.length, 2);
        le(o, 0, 2);
        o.write(name);
        o.write(body);
        return o.toByteArray();
    }

    static byte[] file(String name, byte[] data) throws IOException {
        return entry(utf(name), data, true, data.length);
    }

    static byte[] file(String name, String text) throws IOException {
        return file(name, utf(text));
    }

    static byte[] zip(byte[]... entries) throws IOException {
        ByteArrayOutputStream o = new ByteArrayOutputStream();
        for (byte[] e : entries) o.write(e);
        le(o, 0x06054b50L, 4);
        le(o, 0, 18);
        return o.toByteArray();
    }

    static String meta(String title, String entry, String url, String ext, String kind) {
        return "{\"v\":1,\"title\":\"" + title + "\",\"entry\":\"" + entry + "\",\"url\":\"" + url + "\",\"ext\":" + ext + ",\"kind\":\"" + kind + "\"}";
    }

    static byte[] metaFile(String json) throws IOException {
        return file("_waai.json", json);
    }

    static final String GOOD = meta("見本 A/B", "index.html", "https://claude.ai/public/artifact/abc", "2", "artifact");

    /** 開けた時は "ok"・断った時は訳の語。 */
    static String open(byte[] z) {
        try {
            PreviewZip.open(z);
            return "ok";
        } catch (PreviewZip.Bad e) {
            return e.word;
        }
    }

    static byte[] withName(String name) throws IOException {
        return zip(metaFile(GOOD), file("index.html", "<p>x</p>"), file(name, "x"));
    }

    static byte[] withMeta(String json) throws IOException {
        return zip(metaFile(json), file("index.html", "<p>x</p>"), file("a.css", "p{}"));
    }

    static void bundle() throws Exception {
        PreviewZip.Bundle b = PreviewZip.open(zip(file("index.html", "<p>x</p>"), metaFile(GOOD), file("img/図 1(a)+b,c=d~@e_f.png", "x")));
        eq("index.html", b.entry, "entry");
        eq("見本 A/B", b.title, "題の「/」は残す");
        eq("https://claude.ai/public/artifact/abc", b.url, "claude.ai の住所");
        eq(2, b.ext, "外の部品の数");
        ok(b.artifact, "アーティファクト");
        eq(2, b.files.size(), "_waai.json はファイルに数えない");
        ok(b.files.containsKey("img/図 1(a)+b,c=d~@e_f.png"), "日本語と許した記号の名前");
        ok(!PreviewZip.open(withMeta(meta("t", "index.html", "", "0", "html"))).artifact, "html はアーティファクトでない");
        eq("ok", open(withMeta("\uFEFF" + meta("t", "index.html", "", "0", "html"))), "頭の BOM");
        eq("ok", open(withMeta("{\"v\":1,\"title\":\"t\",\"entry\":\"index.html\",\"url\":\"\",\"ext\":0,\"kind\":\"html\",\"skipped\":3}")), "skipped は知らなくてよい欄");
    }

    static void names() throws Exception {
        String[] bad = {"../x", "a/../x", "a/..", "..", ".", "./x", "a/./x", "/x", "/etc/hosts", "a//x", "a/", "", "a\\x", "..\\x", "C:/x", "a:b",
                "a\u0000b", "a\nb", "a\u007fb", "a\u202eb", "a\u200bb", "a?b", "a#b", "a%2fb", "a<b", "a\"b", "a*b", "a|b"};
        for (String s : bad) {
            ok(!PreviewZip.nameOk(s), "悪い名前: " + s);
            eq("bad", open(withName(s)), "悪い名前の入った束は丸ごと断る: " + s);
        }
        for (String s : new String[]{"a", "a/b/c.css", "...a", "a.", "_waai2.json", "見出し・一覧（1）.html", "ー々.js", "a b.png"})
            ok(PreviewZip.nameOk(s), "良い名前: " + s);
        ok(!PreviewZip.nameOk("x".repeat(513)), "長すぎる名前");
        eq("bad", open(zip(metaFile(GOOD), file("index.html", "a"), file("index.html", "b"))), "重なった名前");
        eq("bad", open(zip(metaFile(GOOD), metaFile(GOOD), file("index.html", "a"))), "説明が 2 つ");
        eq("bad", open(zip(metaFile(GOOD), file("index.html", "a"), entry(new byte[]{'a', (byte) 0xff, 'b'}, utf("x"), true, 1))), "UTF-8 でない名前");
    }

    static void limits() throws Exception {
        byte[] page = file("index.html", "<p>x</p>");
        byte[][] many = new byte[PreviewZip.MAX_FILES + 1][];
        many[0] = metaFile(GOOD);
        many[1] = page;
        for (int i = 2; i <= PreviewZip.MAX_FILES; i++) many[i] = file("f" + i + ".js", "x");
        eq("ok", open(zip(many)), "ファイル 200（説明は数えない）");
        byte[] over = zip(zipBody(many), file("one-more.js", "x"));
        eq("big", open(over), "ファイル 201");
        byte[] six = new byte[(int) PreviewZip.MAX_ONE];
        eq("ok", open(zip(metaFile(GOOD), page, file("a.bin", six))), "1 つ 6MB ちょうど");
        eq("big", open(zip(metaFile(GOOD), page, file("a.bin", new byte[six.length + 1]))), "1 つが 6MB を超える");
        byte[] five = new byte[5_600_000];
        eq("big", open(zip(metaFile(GOOD), page, file("a", five), file("b", five), file("c", five))), "開いた合計が 16MB を超える");
        byte[] noise = new byte[3 * 1024 * 1024];
        new Random(1).nextBytes(noise);
        byte[] fat = zip(metaFile(GOOD), page, entry(utf("a"), noise, false, noise.length), entry(utf("b"), noise, false, noise.length),
                entry(utf("c"), noise, false, noise.length));
        ok(fat.length > PreviewZip.MAX_ZIP, "試しの束は 8MB を超える");
        eq("big", open(fat), "束が 8MB を超える");
        // 開いた大きさの嘘
        byte[] seven = new byte[7 * 1024 * 1024];
        eq("big", open(zip(metaFile(GOOD), page, entry(utf("a"), seven, true, 10))), "小さいと嘘を言う大きい物は、開きながら数えて止める");
        eq("bad", open(zip(metaFile(GOOD), page, entry(utf("a"), utf("abc"), true, 1_000_000_000L))), "大きいと嘘を言う物");
        eq("bad", open(zip(metaFile(GOOD), page, entry(utf("a"), utf("abcdef"), false, 2))), "まとめない物の嘘の大きさ");
        eq("big", open(zip(metaFile("{\"pad\":\"" + "x".repeat(PreviewZip.MAX_META) + "\"}"), page)), "説明が大きすぎる");
        eq("bad", open(new byte[0]), "空");
        eq("bad", open(utf("<html></html>")), "zip でない");
        byte[] z = zip(metaFile(GOOD), page);
        eq("bad", open(java.util.Arrays.copyOf(z, z.length / 2)), "途中で切れた束");
    }

    /** 並びを 1 本の続きにする（end of central directory は付けない）。 */
    static byte[] zipBody(byte[][] entries) throws IOException {
        ByteArrayOutputStream o = new ByteArrayOutputStream();
        for (byte[] e : entries) o.write(e);
        return o.toByteArray();
    }

    static void metas() throws Exception {
        eq("bad", open(zip(file("index.html", "x"))), "_waai.json が無い");
        String[] bad = {"", "not json", "[]", "null", "{\"v\":1}",
                meta("t", "index.html", "", "0", "html").replace("\"v\":1", "\"v\":2"),
                meta("t", "index.html", "", "0", "html").replace("\"v\":1", "\"v\":\"1\""),
                meta("t", "index.html", "", "-1", "html"), meta("t", "index.html", "", "1.5", "html"), meta("t", "index.html", "", "\"1\"", "html"),
                meta("t", "index.html", "", "0", "pdf"), meta("t", "none.html", "", "0", "html"), meta("t", "a.css", "", "0", "html"),
                meta("t", "_waai.json", "", "0", "html"), meta("t", "../index.html", "", "0", "html"),
                meta("t", "index.html", "", "0", "html").replace("\"title\":\"t\"", "\"title\":5"),
                meta("t", "index.html", "", "0", "html").replace("\"url\":\"\"", "\"url\":null"),
                meta("t", "index.html", "", "0", "html") + "x"};
        for (String j : bad) eq("bad", open(withMeta(j)), "_waai.json の形の誤り: " + j);
        for (String url : new String[]{"http://claude.ai/x", "https://claude.ai.evil/x", "https://claude.aix/", "https://evil/https://claude.ai/",
                "javascript:alert(1)", "intent://claude.ai/#Intent;end", "file:///x", "https://claude.ai", "https://claude.ai/a b", "https://claude.ai/\\\\evil"}) {
            eq("", PreviewZip.open(withMeta(meta("t", "index.html", url, "0", "html"))).url, "claude.ai でない住所は捨てる: " + url);
        }
        ok(PreviewZip.claudeUrl("https://claude.ai/artifact/x?a=1#b"), "claude.ai の住所");
        ok(!PreviewZip.claudeUrl(null) && !PreviewZip.claudeUrl("https://claude.ai/\n"), "空・改行");
    }

    static void csp() {
        eq("sandbox allow-scripts allow-forms; default-src 'none'; script-src 'unsafe-inline' 'unsafe-eval' " + B + " blob:; style-src 'unsafe-inline' " + B
                + "; img-src data: blob: " + B + "; font-src data: " + B + "; media-src data: blob: " + B + "; connect-src data: blob: " + B
                + "; worker-src blob:; frame-src " + B + "; form-action 'none'; base-uri 'none'; object-src 'none'", PreviewPolicy.csp(TOK, false), "CSP（許す前）");
        eq("sandbox allow-scripts allow-forms; default-src 'none'; script-src 'unsafe-inline' 'unsafe-eval' " + B + " blob: https:; style-src 'unsafe-inline' " + B
                + " https:; img-src data: blob: " + B + " https:; font-src data: " + B + " https:; media-src data: blob: " + B + " https:; connect-src data: blob: " + B
                + "; worker-src blob:; frame-src " + B + "; form-action 'none'; base-uri 'none'; object-src 'none'", PreviewPolicy.csp(TOK, true), "CSP（許した後・connect は足さない）");
        eq(PreviewPolicy.csp(TOK, false), PreviewPolicy.headers(TOK, false).get("Content-Security-Policy"), "頭の CSP");
        eq("nosniff", PreviewPolicy.headers(TOK, false).get("X-Content-Type-Options"), "nosniff");
        eq("no-referrer", PreviewPolicy.headers(TOK, false).get("Referrer-Policy"), "no-referrer");
        eq("no-store", PreviewPolicy.headers(TOK, false).get("Cache-Control"), "no-store");
        for (String f : new String[]{"camera=()", "microphone=()", "geolocation=()", "clipboard-read=()", "clipboard-write=()"})
            ok(PreviewPolicy.headers(TOK, false).get("Permissions-Policy").contains(f), "Permissions-Policy " + f);
        String fc = PreviewPolicy.frameCsp(TOK, "n1");
        eq("default-src 'none'; script-src 'nonce-n1'; style-src 'unsafe-inline'; frame-src " + B
                + "; form-action 'none'; base-uri 'none'; object-src 'none'", fc,
                "外側の CSP（移動は関所で断って元のページを残す）");
        String page = PreviewPolicy.framePage(TOK, "sub/図 1'<x>.html", 390, 0x80112233, "n1", "止めました <b>\"&");
        ok(page.contains(">止めました &lt;b&gt;&quot;&amp;</div>") && page.contains("securitypolicyviolation"), "移動を止めた案内（字は無害にして出す）");
        ok(page.contains("sandbox=\"allow-scripts allow-forms\""), "iframe の sandbox");
        ok(!page.contains("allow-same-origin") && !page.contains("allow-popups") && !page.contains("allow-top-navigation")
                && !page.contains("allow-downloads") && !page.contains("allow-modals"), "付けない sandbox の旗");
        ok(!page.contains("postMessage") && !page.contains("'message'"), "外側のページに受け口は無い");
        ok(page.contains("f.src='" + B + "sub/%E5%9B%B3%201%27%3Cx%3E.html'"), "中の住所は %XX（字が script の外へ出ない）");
        ok(page.contains("var M=390;") && page.contains("background:#112233"), "幅と地の色");
        eq("M=1280;fit();", PreviewPolicy.widthScript(1280), "幅の切り替え");
        String a = PreviewPolicy.newToken(), b = PreviewPolicy.newToken();
        ok(a.matches("[0-9a-f]{32}") && !a.equals(b), "乱数は 128bit で毎回違う");
    }

    static int route(String url, String method, boolean main, boolean external) {
        return PreviewPolicy.route(url, method, main, "*/*", TOK, external);
    }

    static void addresses() {
        eq(PreviewPolicy.FRAME, route(PreviewPolicy.frameUrl(TOK), "GET", true, false), "外側のページ");
        eq(PreviewPolicy.DENY, route(PreviewPolicy.frameUrl(TOK), "GET", false, false), "中から外側のページは読めない");
        eq(PreviewPolicy.FILE, route(B + "index.html", "GET", false, false), "束の中");
        eq(PreviewPolicy.FILE, route(B + "a/b%20c.css?v=1#x", "HEAD", false, false), "問いと印は落とす");
        eq("a/b c.css", PreviewPolicy.filePath(B + "a/b%20c.css?v=1#x", TOK), "道を戻す");
        eq("図.png", PreviewPolicy.filePath(B + "%E5%9B%B3.png", TOK), "日本語");
        eq(PreviewPolicy.DENY, route(B + "index.html", "GET", true, false), "束の中身を主の枠には出さない");
        eq(PreviewPolicy.DENY, route(B + "index.html", "POST", false, false), "POST は断る");
        for (String bad : new String[]{B + "../x", B + "%2e%2e/x", B + "a%2F..%2Fx", B + "a%5Cb", B + "%00", B + "%zz", B + "%4", B + "%FF", B, B + "a//b",
                "https://preview.invalid/ffffffffffffffffffffffffffffffff/index.html", "https://preview.invalid/index.html", "https://preview.invalid/favicon.ico",
                "https://preview.invalid.evil/" + TOK + "/index.html", "https://preview.invalid" + "@evil.example.com/" + TOK + "/x", "http://preview.invalid/" + TOK + "/x",
                "file:///data/data/x", "content://media/external", "intent://x#Intent;end", "javascript:alert(1)", "ws://evil.example/", "wss://evil.example/",
                "blob:https://preview.invalid/x", "ftp://evil.example/x", "https://evil.example/x.js", "http://evil.example/x.js", null}) {
            eq(PreviewPolicy.DENY, route(bad, "GET", false, false), "断る: " + bad);
        }
        eq(PreviewPolicy.LOCAL, route("data:image/png;base64,AA==", "GET", false, false), "data: は網に出ない");
        eq(PreviewPolicy.DENY, route("data:text/html,x", "GET", true, false), "data: を主の枠には出さない");
        // 許した後
        eq(PreviewPolicy.EXTERNAL, route("https://cdn.example.com/x.js", "GET", false, true), "許した時は https の GET");
        eq(PreviewPolicy.DENY, route("https://cdn.example.com/x.js", "POST", false, true), "POST は許さない");
        eq(PreviewPolicy.DENY, route("https://cdn.example.com/x.js", "HEAD", false, true), "GET だけ");
        eq(PreviewPolicy.DENY, route("http://cdn.example.com/x.js", "GET", false, true), "http は許さない");
        eq(PreviewPolicy.DENY, route("https://cdn.example.com/", "GET", true, true), "ページそのものは移らせない");
        eq(PreviewPolicy.DENY, PreviewPolicy.route("https://evil.example/", "GET", false, "text/html,application/xhtml+xml", TOK, true), "iframe の移動も通さない");
        for (String own : new String[]{"https://preview.invalid/x", "https://PREVIEW.INVALID/" + TOK + "x", "https://preview.invalid./x",
                "https://a" + "@preview.invalid:443/x","https://%70review.invalid/x", "file:///x", "intent://x", "content://x"}) {
            eq(PreviewPolicy.DENY, route(own, "GET", false, true), "許した後も断る: " + own);
        }
        // 移動
        ok(PreviewPolicy.navigationAllowed(B + "page2.html", false, TOK), "束の中のページへは移れる");
        ok(PreviewPolicy.navigationAllowed("about:blank", false, TOK), "about:blank（iframe）");
        ok(!PreviewPolicy.navigationAllowed(B + "page2.html", true, TOK), "主の枠は動かさない");
        for (String bad : new String[]{"https://evil.example/", "intent://x#Intent;scheme=https;end", "tel:000", "mailto:x@example.com", "market://details?id=x",
                "file:///x", "content://x", "https://preview.invalid.evil/", "https://preview.invalid/ffff/x", PreviewPolicy.frameUrl(TOK), null}) {
            ok(!PreviewPolicy.navigationAllowed(bad, false, TOK), "移動を断る: " + bad);
        }
    }

    /** 読み込めなかった物のうち、止めた移動だけを数える・上の段の並べ方。 */
    static void blockedAndRows() {
        String page = "text/html,application/xhtml+xml";
        ok(PreviewPolicy.blockedMove("https://evil.example/", false, page, TOK), "別のページへの移動");
        ok(PreviewPolicy.blockedMove("blob:null/abc", false, null, TOK), "https でない形の移動");
        ok(PreviewPolicy.blockedMove("ftp://evil.example/x", false, null, TOK), "知らない形の移動");
        ok(!PreviewPolicy.blockedMove("https://cdn.example.com/x.js", false, "*/*", TOK), "部品の読み込みの失敗は数えない");
        ok(!PreviewPolicy.blockedMove("https://cdn.example.com/x.png", false, null, TOK), "部品（型の分からない）");
        ok(!PreviewPolicy.blockedMove(B + "x.html", false, page, TOK), "束の中");
        ok(!PreviewPolicy.blockedMove("https://evil.example/", true, page, TOK), "主の枠");
        ok(!PreviewPolicy.blockedMove("about:blank", false, null, TOK) && !PreviewPolicy.blockedMove(null, false, page, TOK), "about と無し");
        ok(!PreviewPolicy.oneRow(411, 890), "縦のスマホは 2 段");
        ok(PreviewPolicy.oneRow(890, 411), "横のスマホは 1 段");
        ok(PreviewPolicy.oneRow(1280, 800), "横のタブレットは 1 段");
        ok(!PreviewPolicy.oneRow(800, 1280), "縦のタブレットは 2 段");
        ok(PreviewPolicy.oneRow(700, 450), "低い画面は 1 段");
        ok(!PreviewPolicy.oneRow(420, 400), "幅が無ければ低くても 2 段（ボタンが入らない）");
    }

    /** 「外の部品を許す」の後の相手: ふつうの配布サーバーは通し、IP の直書きと家の中の名前・443 でない口は断る。 */
    static void externalHosts() {
        for (String good : new String[]{"https://cdn.jsdelivr.net/npm/x@1/dist/x.min.js", "https://fonts.googleapis.com/css2?family=A:wght@400;700&display=swap",
                "https://fonts.gstatic.com/s/a/v1/b.woff2", "https://unpkg.com/x", "https://cdn.tailwindcss.com", "https://cdn.tailwindcss.com:443/x",
                "https://CDN.Example.COM./x", "https://local.example.com/x", "https://xn--r8jz45g.example.com/x", "https://a_b.example.com/x",
                "https://1.example.com/x", "https://example.com:/x"}) {
            ok(PreviewPolicy.externalOk(good), "通す: " + good);
            eq(PreviewPolicy.EXTERNAL, route(good, "GET", false, true), "許した後は通る: " + good);
            eq(PreviewPolicy.DENY, route(good, "GET", false, false), "許す前は断る: " + good);
        }
        for (String bad : new String[]{"https://127.0.0.1/x", "https://192.168.1.1/", "https://10.0.0.1/", "https://0177.0.0.1/", "https://0x7f.0.0.1/",
                "https://0x7f000001/", "https://2130706433/", "https://017700000001/", "https://127.1/", "https://192.168.1.1./", "https://a.0x1/", "https://0.0.0.0/",
                "https://[::1]/x", "https://[fe80::1]:443/x", "https://[::ffff:127.0.0.1]/", "https://::1/", "https://localhost/", "https://LOCALHOST./",
                "https://a.localhost/", "https://printer.local/", "https://nas.lan/", "https://db.internal/", "https://router.home.arpa/", "https://home.arpa/",
                "https://router/", "https://nas:443/", "https://example.com:8443/x", "https://example.com:80/x", "https://example.com:0443/x",
                "https://example.com:443a/", "https://preview.invalid/x", "https://x" + "@127.0.0.1/", "https://example.com" + "@localhost/",
                "https://%31%32%37.0.0.1/", "https://\uff11\uff12\uff17.0.0.1/", "https://127\u30020\u30020\u30021/", "https://a..example.com/", "https://.com/",
                "https:///x", "https://", "http://example.com/", "//example.com/x"}) {
            ok(!PreviewPolicy.externalOk(bad), "断る: " + bad);
            eq(PreviewPolicy.DENY, route(bad, "GET", false, true), "許した後も断る: " + bad);
        }
        ok(!PreviewPolicy.externalOk(null), "住所なし");
    }

    static void types() {
        String[][] t = {{"a.html", "text/html"}, {"a.HTM", "text/html"}, {"a.css", "text/css"}, {"a.js", "text/javascript"}, {"a.mjs", "text/javascript"},
                {"a.json", "application/json"}, {"a.png", "image/png"}, {"a.jpg", "image/jpeg"}, {"a.jpeg", "image/jpeg"}, {"a.gif", "image/gif"},
                {"a.webp", "image/webp"}, {"a.svg", "image/svg+xml"}, {"a.ico", "image/x-icon"}, {"a.woff", "font/woff"}, {"a.woff2", "font/woff2"},
                {"a.ttf", "font/ttf"}, {"a.otf", "font/otf"}, {"a.apk", "application/octet-stream"}, {"a", "application/octet-stream"}};
        for (String[] x : t) eq(x[1], PreviewPolicy.mime(x[0]), "型: " + x[0]);
        eq("utf-8", PreviewPolicy.charset("text/html"), "字は UTF-8");
        eq(null, PreviewPolicy.charset("image/png"), "絵に字の形は無い");
    }

    static String b64(String s) {
        return Base64.getUrlEncoder().withoutPadding().encodeToString(utf(s));
    }

    static class Tcp extends ObjsTest.Tcp {
        boolean preview;

        public boolean preview() {
            return preview;
        }
    }

    static void rows() {
        String id = "0123456789ab";
        Conv.Block b = Objs.co("co 3 17 1765400000000 " + id + " w 12345 " + b64("A/B の見本"));
        ok(b != null && b.isObj() && b.okind == 'w', "種類 w の co");
        eq("A/B の見本", b.text, "w の名前は題＝「/」で切らない");
        eq("b", Objs.co("co 3 17 1 " + id + " h 5 " + b64("a/b")).text, "ほかの種類は今まで通り");
        ok(!b.artifact, "印が無ければ HTML");
        String w = "co 3 17 1 " + id + " w 5 ";
        for (String row : new String[]{w + b64("題\ta"), w + b64("題") + " a", w + b64("題\ta\tz"), w + b64("題") + " a z"}) {
            Conv.Block x = Objs.co(row);
            ok(x != null && x.artifact && "題".equals(x.text), "アーティファクトの印（題に混ぜない・先の欄は無視）: " + row);
        }
        for (String row : new String[]{w + b64("題"), w + b64("題\tz"), w + b64("題\t"), w + b64("題") + " z", w + b64("題\tz\ta")}) {
            Conv.Block x = Objs.co(row);
            ok(x != null && !x.artifact && "題".equals(x.text), "知らない欄は無視する: " + row);
        }
        eq(null, Objs.co("co 3 17 1 " + id + " h 5 " + b64("a") + " a"), "ほかの種類は欄が増えたら読まない（今まで通り）");
        eq("a b", Objs.co("co 3 17 1 " + id + " h 5 " + b64("a\tb")).text, "ほかの種類の名前の読みは変えない");
        Msg.force(false);
        eq("プレビュー", Objs.kindName('w'), "種類の言葉");
        eq("プレビュー", Objs.tag('w'), "カードの言葉");
        eq("HTML", Objs.tag('h'), "h は今まで通り");
        Msg.force(true);
        eq("Preview", Objs.kindName('w'), "English");
        Msg.force(false);
        eq("application/zip", Objs.mime('w', "x"), "束の型");
        Objs.Ev ev = Objs.parse("oput local_0000000a-0000-4000-8000-00000000000a " + id + " 3 w " + b64("A/B"));
        ok(ev != null && ev.kind == 'w' && "A/B".equals(ev.name), "oput の w");
    }

    static void gates() {
        Tcp wifi = new Tcp();
        Out o = new Out(new Tcp(), wifi, new ObjsTest.NullBt(), new Out.Runner() {
            public void run(Runnable r) {
                r.run();
            }
        }, new Out.Clock() {
            public long now() {
                return 0;
            }
        });
        o.setRoute(Out.Route.WIFI);
        wifi.objs = true;
        ok(!o.canPreview(), "caps に preview が無ければ偽");
        eq(Out.Res.DOWN, o.conv(Objs.CMD_PREVIEW_ON), "古いサーバーへは preview 1 を送らない");
        eq(Out.Res.DOWN, o.conv(Objs.CMD_PREVIEW_OFF), "preview 0 も");
        wifi.preview = true;
        ok(o.canPreview(), "caps の preview があれば真");
        eq(Out.Res.OK, o.conv(Objs.CMD_PREVIEW_ON), "preview 1");
        eq(Out.Res.OK, o.conv(Objs.CMD_PREVIEW_OFF), "preview 0");
        ok(wifi.sent.contains("preview 1"), "preview 1 が届く");
        wifi.objs = false;
        ok(!o.canPreview(), "objs が無ければ偽");
        eq(Out.Res.DOWN, o.conv(Objs.CMD_PREVIEW_ON), "objs が無ければ送らない");
    }

    /** Link: caps の preview の有無（objs と一緒の時だけ）。 */
    static boolean linkSays(String caps) throws Exception {
        final byte[] key = new byte[32];
        final String nonce = "0f0e0d0c0b0a09080706050403020100";
        final java.util.concurrent.LinkedBlockingQueue<String> fromPhone = new java.util.concurrent.LinkedBlockingQueue<>();
        final Pipe[] cur = {null};
        final Pipe.Sink sink = new Pipe.Sink() {
            public boolean send(byte[] b) {
                fromPhone.add(new String(b, StandardCharsets.UTF_8));
                return true;
            }
        };
        Link link = new Link(new Link.Dialer() {
            public java.net.Socket raw() {
                cur[0] = new Pipe(sink);
                return cur[0];
            }

            public java.net.SocketAddress where() {
                return java.net.InetSocketAddress.createUnresolved("ble-side", 0);
            }

            public java.net.Socket secure(java.net.Socket s) {
                return s;
            }
        }, new Link.Creds() {
            public String dev() {
                return "x7pro";
            }

            public byte[] key() {
                return key;
            }
        }, new Link.Listener() {
            public void state(Link.State s) {
            }

            public void released() {
            }
        });
        link.start();
        ok(fromPhone.poll(3, java.util.concurrent.TimeUnit.SECONDS) != null, "hello");
        cur[0].feed(utf("nonce " + nonce + "\n"));
        ok(fromPhone.poll(3, java.util.concurrent.TimeUnit.SECONDS) != null, "ping");
        StringBuilder w = new StringBuilder();
        for (String body : new String[]{"ok 1", caps}) w.append(body).append(' ').append(Proto.sign(key, "S\n" + nonce, body)).append('\n');
        cur[0].feed(utf(w.toString()));
        long end = System.currentTimeMillis() + 3000;
        while (!link.capsSeen() && System.currentTimeMillis() < end) Thread.sleep(10);
        ok(link.capsSeen(), "caps を受けた");
        boolean said = link.previewOk();
        link.stop();
        return said;
    }

    // ---- 画面の守りがソースにある事（Android の部品は JVM で動かせない）

    static String src(String path) throws Exception {
        String s = new String(Files.readAllBytes(Paths.get(path)), StandardCharsets.UTF_8).replace("\r\n", "\n");
        return s.replaceAll("(?s)/\\*.*?\\*/", "").replaceAll("(?m)(^|\\s)//.*$", "$1");
    }

    static void wiring(String here) throws Exception {
        String d = src(here + "/src/io/github/kobaaiapps/waai/PreviewDialog.java");
        for (String want : new String[]{"setAllowFileAccess(false)", "setAllowContentAccess(false)", "setAllowFileAccessFromFileURLs(false)",
                "setAllowUniversalAccessFromFileURLs(false)", "setDomStorageEnabled(false)", "setDatabaseEnabled(false)", "setSupportMultipleWindows(false)",
                "setJavaScriptCanOpenWindowsAutomatically(false)", "setGeolocationEnabled(false)", "setAcceptCookie(false)",
                "setAcceptThirdPartyCookies(v, false)", "setMixedContentMode(WebSettings.MIXED_CONTENT_NEVER_ALLOW)", "setBlockNetworkLoads(!external)",
                "setDownloadListener", "public WebResourceResponse shouldInterceptRequest(WebView view", "return answer(request);",
                "if (PreviewPolicy.navigationAllowed(url, request.isForMainFrame(), token)) return false;", "PreviewPolicy.route(url, r.getMethod(), r.isForMainFrame(), accept, token, external)",
                "default:\n                return refuse(r, url, accept);", "return denied();\n        refused = url;", "204, \"No Content\"", "PreviewPolicy.blockedMove(", "ServiceWorkerController.getInstance()", "setServiceWorkerClient(NO_WORKERS)",
                "private static final ServiceWorkerClient NO_WORKERS", "ws.setBlockNetworkLoads(true)",
                "request.deny();", "callback.invoke(origin, false, false);", "result.cancel();", "callback.onReceiveValue(null);",
                "public boolean onRenderProcessGone", "return true;", "v.destroy();", "destroyWeb(false);", "PreviewZip.claudeUrl(b.url)"}) {
            ok(d.contains(want), "PreviewDialog の守り: " + want);
        }
        for (String never : new String[]{"addJavascriptInterface", "postWebMessage", "createWebMessageChannel", "addWebMessageListener",
                "setSafeBrowsingEnabled(false)", ".proceed(", "setWebContentsDebuggingEnabled"}) {
            ok(!d.contains(never), "PreviewDialog に無い: " + never);
        }
        String a = src(here + "/src/io/github/kobaaiapps/waai/RemoteActivity.java");
        ok(a.contains("if (e.kind == 'w') {") && a.contains("openPreview(e, io.github.kobaaiapps.waai.core.PreviewPolicy.FIT, false);"), "w はアプリの中で開く・止まった状態から");
        ok(a.indexOf("if (e.kind == 'w') {") < a.indexOf("ObjFiles.openAsync(this, e,"), "w は端末のアプリへ渡す道より先");
        ok(a.contains("savePreview(out);") && a.contains("restorePreview(b);") && a.contains("reshowPreview();"), "作り直した画面で開き直す");
        String s = src(here + "/src/io/github/kobaaiapps/waai/RemoteService.java");
        ok(s.contains("if (!previewSay(which, conn)) return;") && s.contains("previewSay(which, conn);") && s.contains("!out.canPreview()")
                && s.contains("out.conv(io.github.kobaaiapps.waai.core.Objs.CMD_PREVIEW_ON)"), "preview 1 を言う");
        ok(s.indexOf("if (!previewSay(which, conn)) return;") < s.indexOf("out.conv(\"watch \""), "watch より先");
        ok(s.contains("return l.previewOk();"), "Out へ caps を渡す");
    }

    public static void main(String[] args) throws Exception {
        bundle();
        names();
        limits();
        metas();
        csp();
        addresses();
        externalHosts();
        blockedAndRows();
        types();
        rows();
        gates();
        ok(!linkSays("caps wheelf conv objs objfile"), "caps に preview が無い＝言わない");
        ok(linkSays("caps wheelf conv objs preview"), "caps に preview");
        ok(!linkSays("caps wheelf conv preview"), "objs が無ければ preview も使わない");
        wiring(args[0]);
        System.out.println("PreviewTest: " + n + " ok");
    }
}
