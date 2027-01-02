package io.github.kobaaiapps.waai.core;

import java.io.ByteArrayOutputStream;
import java.nio.ByteBuffer;
import java.nio.charset.CharacterCodingException;
import java.nio.charset.CodingErrorAction;
import java.nio.charset.StandardCharsets;
import java.security.SecureRandom;
import java.util.LinkedHashMap;
import java.util.Map;

/**
 * プレビューを見る所の守りの決め（CSP の字・住所の判断・拡張子 → 型・外側のページ）。Android に頼らない。
 * 約束は tact-private/waai-release/PREVIEW.md の 3 節。
 * <p>
 * 住所は実在しない https://preview.invalid/ の下。開くたびの乱数（token）ごとに、束の中身は {@code /<token>/…}、
 * アプリが作る外側のページは {@code /<token>.frame}。外側は {@code <iframe sandbox="allow-scripts allow-forms">} で中を出し、
 * 中の文書は頭の CSP の sandbox でも origin を持たない。
 */
public final class PreviewPolicy {
    private PreviewPolicy() {
    }

    public static final String HOST = "preview.invalid";
    private static final String ORIGIN = "https://" + HOST + "/";
    /** iframe とページの CSP の sandbox の中身（同じ字を使う）。 */
    public static final String SANDBOX = "allow-scripts allow-forms";
    /** 地の色を指定しないページの地（ブラウザの既定と同じ）。 */
    static final String PAGE_BG = "#ffffff";
    /** 中のページに使わせない端末の機能。 */
    public static final String PERMISSIONS = "camera=(), microphone=(), geolocation=(), clipboard-read=(), clipboard-write=(), display-capture=(), "
            + "payment=(), usb=(), serial=(), bluetooth=(), hid=(), midi=(), accelerometer=(), gyroscope=(), magnetometer=()";

    /** 幅の選び（0＝画面に合わせる）。 */
    public static final int FIT = 0, PHONE = 390, TABLET = 820, PC = 1280;

    /** 頼みの行き先。 */
    public static final int DENY = 0, FRAME = 1, FILE = 2, LOCAL = 3, EXTERNAL = 4;

    private static final SecureRandom RANDOM = new SecureRandom();

    /** 128bit の乱数（16 進 32 字）。 */
    public static String newToken() {
        byte[] b = new byte[16];
        RANDOM.nextBytes(b);
        StringBuilder s = new StringBuilder();
        for (byte x : b) s.append(String.format(java.util.Locale.ROOT, "%02x", x & 255));
        return s.toString();
    }

    /** その束だけの住所の頭（CSP の B）。 */
    public static String base(String token) {
        return ORIGIN + token + "/";
    }

    /** 外側のページの住所（B の外＝中からは移れない）。 */
    public static String frameUrl(String token) {
        return ORIGIN + token + ".frame";
    }

    /** 中身の頭の CSP。external＝「外の部品を許す」を押した（script・style・img・font・media に https: を足す・connect は足さない）。 */
    public static String csp(String token, boolean external) {
        String b = base(token);
        String x = external ? " https:" : "";
        return "sandbox " + SANDBOX
                + "; default-src 'none'"
                + "; script-src 'unsafe-inline' 'unsafe-eval' " + b + " blob:" + x
                + "; style-src 'unsafe-inline' " + b + x
                + "; img-src data: blob: " + b + x
                + "; font-src data: " + b + x
                + "; media-src data: blob: " + b + x
                + "; connect-src data: blob: " + b
                + "; worker-src blob:"
                + "; frame-src " + b
                + "; form-action 'none'; base-uri 'none'; object-src 'none'";
    }

    /**
     * 外側のページの CSP（アプリが作ったページ＝決まった script 1 つと、束の中への iframe だけ）。
     * frame-src は束の中だけ＝移動の関所（{@link #navigationAllowed}）が呼ばれない移り方でも、CSP が止める。止まると中は端末のエラーの頁に替わるので、案内をかぶせる。
     */
    public static String frameCsp(String token, String nonce) {
        return "default-src 'none'; script-src 'nonce-" + nonce + "'; style-src 'unsafe-inline'; frame-src " + base(token)
                + "; form-action 'none'; base-uri 'none'; object-src 'none'";
    }

    /** 読み込めなかった物が「止められた別のページへの移動」か（iframe の中の、束の外のページ。部品の読み込みの失敗は数えない）。 */
    public static boolean blockedMove(String url, boolean mainFrame, String accept, String token) {
        if (mainFrame || url == null || url.startsWith(base(token)) || url.startsWith("about:")) return false;
        return accept != null && accept.toLowerCase(java.util.Locale.ROOT).contains("text/html") || !url.startsWith("https:");
    }

    /** 上の段を 1 段にまとめるか（幅に余りがあって、横向きか低い画面。dp）。 */
    public static boolean oneRow(int widthDp, int heightDp) {
        return widthDp >= 600 && (widthDp > heightDp || heightDp < 500);
    }

    private static Map<String, String> common(String csp) {
        Map<String, String> h = new LinkedHashMap<>();
        h.put("Content-Security-Policy", csp);
        h.put("X-Content-Type-Options", "nosniff");
        h.put("Referrer-Policy", "no-referrer");
        h.put("Cache-Control", "no-store");
        h.put("Permissions-Policy", PERMISSIONS);
        h.put("X-DNS-Prefetch-Control", "off");
        return h;
    }

    /** 中身の応えの頭。Allow-Origin＝origin を持たない中のページが、束の中のフォント・module・fetch を読めるように（この WebView の中だけの住所）。 */
    public static Map<String, String> headers(String token, boolean external) {
        Map<String, String> h = common(csp(token, external));
        h.put("Access-Control-Allow-Origin", "*");
        return h;
    }

    public static Map<String, String> frameHeaders(String token, String nonce) {
        return common(frameCsp(token, nonce));
    }

    /**
     * 外側のページ。幅の決めは中の script（広い幅は縮めて全体を見せる・高さは画面いっぱい）。iframe の大きさを決めてから中を読む。
     * 幅を替える時は {@link #widthScript}。stopped＝別のページへの移動を止めた時にかぶせる一文（frame-src で止まると WebView は知らせを出さず、
     * iframe が端末の英語のエラーの頁に替わる＝このページが CSP の違反の知らせで気づいて隠す）。
     */
    public static String framePage(String token, String entry, int width, int bgRgb, String nonce, String stopped) {
        String bg = String.format(java.util.Locale.ROOT, "#%06x", bgRgb & 0xFFFFFF);
        return "<!doctype html><html><head><meta charset=\"utf-8\">"
                + "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1, minimum-scale=1\">"
                + "<style>html,body{margin:0;padding:0;width:100%;height:100%;overflow:hidden;background:" + bg + "}"
                + "#m{position:absolute;inset:0;display:none;padding:24px;box-sizing:border-box;background:#ffffff;color:#222226;font:16px/1.6 sans-serif;z-index:1}"
                + "iframe{position:absolute;top:0;left:0;border:0;transform-origin:0 0;background:" + PAGE_BG + "}</style></head><body>"
                + "<iframe id=\"f\" sandbox=\"" + SANDBOX + "\" referrerpolicy=\"no-referrer\"></iframe><div id=\"m\" role=\"alert\">" + html(stopped) + "</div>"
                + "<script nonce=\"" + nonce + "\">var M=" + width + ";var f=document.getElementById('f');"
                + "function fit(){var r=document.documentElement,vw=r.clientWidth,vh=r.clientHeight,w=M||vw,s=w>vw?vw/w:1;"
                + "f.style.width=w+'px';f.style.height=Math.ceil(vh/s)+'px';f.style.transform='scale('+s+')';"
                + "f.style.left=Math.max(0,(vw-w*s)/2)+'px';}"
                + "document.addEventListener('securitypolicyviolation',function(e){if(e.effectiveDirective==='frame-src')document.getElementById('m').style.display='block';});"
                + "addEventListener('resize',fit);fit();f.src='" + base(token) + encodePath(entry) + "';</script></body></html>";
    }

    private static String html(String s) {
        return s.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;").replace("\"", "&quot;");
    }

    /** 中を読み直さずに幅だけ替える（アプリから外側のページへ）。 */
    public static String widthScript(int width) {
        return "M=" + width + ";fit();";
    }

    /** 名前を住所の道に（区切りの「/」と A-Za-z0-9 - . _ ~ のほかは %XX）。 */
    public static String encodePath(String name) {
        StringBuilder s = new StringBuilder();
        for (byte x : name.getBytes(StandardCharsets.UTF_8)) {
            int c = x & 255;
            if (c >= 'a' && c <= 'z' || c >= 'A' && c <= 'Z' || c >= '0' && c <= '9' || "-._~/".indexOf(c) >= 0) s.append((char) c);
            else s.append('%').append(String.format(java.util.Locale.ROOT, "%02X", c));
        }
        return s.toString();
    }

    /** 束の中の住所 → 束の中の名前。この束の住所でない・形が悪い時は null。 */
    public static String filePath(String url, String token) {
        String b = base(token);
        if (url == null || !url.startsWith(b)) return null;
        String p = url.substring(b.length());
        int cut = p.indexOf('#');
        if (cut >= 0) p = p.substring(0, cut);
        cut = p.indexOf('?');
        if (cut >= 0) p = p.substring(0, cut);
        ByteArrayOutputStream raw = new ByteArrayOutputStream();
        for (int i = 0; i < p.length(); ) {
            char c = p.charAt(i);
            if (c == '%') {
                int hi = i + 2 < p.length() ? Character.digit(p.charAt(i + 1), 16) : -1;
                int lo = i + 2 < p.length() ? Character.digit(p.charAt(i + 2), 16) : -1;
                if (hi < 0 || lo < 0) return null;
                raw.write(hi * 16 + lo);
                i += 3;
            } else {
                int cp = p.codePointAt(i);
                byte[] u = new String(Character.toChars(cp)).getBytes(StandardCharsets.UTF_8);
                raw.write(u, 0, u.length);
                i += Character.charCount(cp);
            }
        }
        String name;
        try {
            name = StandardCharsets.UTF_8.newDecoder().onMalformedInput(CodingErrorAction.REPORT).onUnmappableCharacter(CodingErrorAction.REPORT)
                    .decode(ByteBuffer.wrap(raw.toByteArray())).toString();
        } catch (CharacterCodingException e) {
            return null;
        }
        return PreviewZip.nameOk(name) ? name : null;
    }

    /** 家や会社の中だけで使う名前の終わり（その名前そのものも断る）。 */
    private static final String[] INSIDE = {"localhost", "local", "lan", "internal", "home.arpa", HOST};

    /**
     * 「外の部品を許す」の後でも通す相手か（家の中の機械へ届かせない）: https の口 443 で、点のある普通の名前だけ。
     * IP の直書き（IPv4 はどの書き方でも末尾の区切りが数・IPv6 は [..]）・点の無い名前・家の中の名前の終わり・字の形の怪しい名前は断る。
     */
    public static boolean externalOk(String url) {
        if (url == null || !url.startsWith("https://")) return false;
        String rest = url.substring("https://".length());
        int end = rest.length();
        for (char c : new char[]{'/', '?', '#', '\\'}) {
            int i = rest.indexOf(c);
            if (i >= 0 && i < end) end = i;
        }
        String a = rest.substring(0, end);
        a = a.substring(a.lastIndexOf('@') + 1);
        int colon = a.lastIndexOf(':');
        if (colon >= 0) {
            String port = a.substring(colon + 1);
            if (!port.isEmpty() && !port.equals("443")) return false;
            a = a.substring(0, colon);
        }
        while (a.endsWith(".")) a = a.substring(0, a.length() - 1);
        String host = a.toLowerCase(java.util.Locale.ROOT);
        if (!host.matches("[a-z0-9_-]+(\\.[a-z0-9_-]+)+")) return false;   // 空・点の無い名前・[IPv6]・%・全角などの字
        if (host.substring(host.lastIndexOf('.') + 1).matches("[0-9]+|0x[0-9a-f]*")) return false;   // IPv4（10 進・8 進・16 進・省いた形）
        for (String name : INSIDE) if (host.equals(name) || host.endsWith("." + name)) return false;
        return true;
    }

    /**
     * WebView の頼み 1 つの行き先。
     * FRAME＝外側のページ（主の枠だけ）・FILE＝束の中（iframe だけ）・LOCAL＝網に出ない data:／about:（WebView に任せる）・
     * EXTERNAL＝許した時だけの https の GET（iframe の中の部品だけ・ページそのものは通さない）・DENY＝空の 403。
     */
    public static int route(String url, String method, boolean mainFrame, String accept, String token, boolean external) {
        if (url == null) return DENY;
        boolean get = "GET".equals(method);
        if (url.equals(frameUrl(token))) return mainFrame && get ? FRAME : DENY;
        if (mainFrame) return DENY;
        if (url.startsWith("data:") || url.equals("about:blank") || url.equals("about:srcdoc")) return LOCAL;
        if (url.startsWith(base(token))) return (get || "HEAD".equals(method)) && filePath(url, token) != null ? FILE : DENY;
        if (external && get && (accept == null || !accept.toLowerCase(java.util.Locale.ROOT).contains("text/html")) && externalOk(url)) return EXTERNAL;
        return DENY;
    }

    /** 移動（リンク・location・meta refresh・intent: など）を通してよいか。主の枠は一切動かさない・iframe は束の中だけ。 */
    public static boolean navigationAllowed(String url, boolean mainFrame, String token) {
        if (mainFrame || url == null) return false;
        return url.equals("about:blank") || url.equals("about:srcdoc") || url.startsWith(base(token)) && filePath(url, token) != null;
    }

    /** 拡張子 → 型。 */
    public static String mime(String name) {
        int dot = name == null ? -1 : name.lastIndexOf('.');
        switch (dot < 0 ? "" : name.substring(dot + 1).toLowerCase(java.util.Locale.ROOT)) {
            case "html":
            case "htm": return "text/html";
            case "css": return "text/css";
            case "js":
            case "mjs": return "text/javascript";
            case "json": return "application/json";
            case "png": return "image/png";
            case "jpg":
            case "jpeg": return "image/jpeg";
            case "gif": return "image/gif";
            case "webp": return "image/webp";
            case "svg": return "image/svg+xml";
            case "ico": return "image/x-icon";
            case "woff": return "font/woff";
            case "woff2": return "font/woff2";
            case "ttf": return "font/ttf";
            case "otf": return "font/otf";
            default: return "application/octet-stream";
        }
    }

    /** 字のファイルは UTF-8 と言う（ほかは null）。 */
    public static String charset(String mime) {
        return mime.startsWith("text/") || mime.equals("application/json") || mime.equals("image/svg+xml") ? "utf-8" : null;
    }
}
