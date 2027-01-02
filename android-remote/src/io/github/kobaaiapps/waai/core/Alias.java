package io.github.kobaaiapps.waai.core;

import java.util.regex.Pattern;

/**
 * 会話の呼び名の元（Android に依らない・試験は AliasTest）。
 * 会話そのものの名前（Claude の -n の名前・Codex の題等）は変えず、Wa-Ai の一覧と頭に出す名前だけを利用者が付けた呼び名に替える（全部の種類の AI で同じ）。
 * <ul>
 * <li>サーバー → スマホ: caps に {@code alias}（呼び名の表が読める時）・スマホは「alias 1」を接続ごとに言う・会話ごとの行 {@code al <lid> <b64url|->}
 *     （{@link #al}＝呼び名・- は消えた・つないだ時は全部・以後は変わった分だけ）・訳 {@code aliasd <lid> <ok|bad|stale>}（署名つき）。</li>
 * <li>スマホ → サーバー: {@code alias <lid> <呼び名の b64url|->}（- で消す・{@link #MAX} 字まで・制御の字は断る＝{@link #line}）。</li>
 * <li>画面は {@link Conv.Item#displayTitle} が呼び名を返し、本当の名前は {@link Conv.Item#realTitle}（押すと出す）。</li>
 * </ul>
 */
public final class Alias {
    private Alias() {
    }

    /** サーバーの caps の語。 */
    public static final String CAP = "alias";
    /** 呼び名の字数の上限（コードポイント・サーバーと同じ）。 */
    public static final int MAX = 60;

    private static final Pattern WORD = Pattern.compile("[a-z]{1,12}");

    /** 打った字の掃除（制御の字・書式の字を除き前後の空白を落とす・字数では切らない）。 */
    public static String clean(String raw) {
        return raw == null ? "" : ListGroup.clean(raw, Integer.MAX_VALUE);
    }

    /** 掃除した呼び名の訳（使えれば null・空は「本当の名前に戻す」＝使える）。 */
    public static String nameError(String cleaned) {
        if (cleaned != null && cleaned.codePointCount(0, cleaned.length()) > MAX) return Msg.t("alias.long", "n", String.valueOf(MAX));
        return null;
    }

    /** 接続ごとに 1 回言う語（言い直すとサーバーは今の全部を送り直す）。 */
    public static final String CMD_ON = CAP + " 1", CMD_OFF = CAP + " 0";

    /**
     * 「al &lt;lid&gt; &lt;b64url|-&gt;」（署名を外した後）→ {lid, 呼び名}（- ・空・形の外の字は呼び名なし＝null を入れる）。行の形が違えば null。
     */
    public static String[] al(String line) {
        String[] p = line == null ? new String[0] : line.split(" ", -1);
        if (p.length != 3 || !p[0].equals("al") || !Conv.isLid(p[1])) return null;
        String v = null;
        if (!p[2].equals("-") && p[2].length() <= MAX * 8) {
            String t = Conv.text(p[2]);
            if (t != null) {
                t = ListGroup.clean(t, MAX);
                v = t.isEmpty() ? null : t;
            }
        }
        return new String[]{p[1], v};
    }

    /** 「alias <lid> <b64url|->」。alias が null・空＝消す。lid の形の外・長すぎ・制御の字入りは null（送らない）。 */
    public static String line(String lid, String alias) {
        if (lid == null || !Conv.isLid(lid)) return null;
        String a = alias == null ? "" : alias.trim();
        if (a.isEmpty()) return CAP + " " + lid + " -";
        if (!clean(a).equals(a) || nameError(a) != null) return null;
        return CAP + " " + lid + " " + java.util.Base64.getUrlEncoder().withoutPadding().encodeToString(a.getBytes(java.nio.charset.StandardCharsets.UTF_8));
    }

    /** 「aliasd <lid> <語>」（署名を外した後）→ {lid, 語}。形が違えば null。 */
    public static String[] aliasd(String line) {
        String[] p = line == null ? new String[0] : line.split(" ", -1);
        if (p.length != 3 || !p[0].equals("aliasd") || !Conv.isLid(p[1]) || !WORD.matcher(p[2]).matches()) return null;
        return new String[]{p[1], p[2]};
    }

    // ---- 言葉（一般の用語）

    public static String RENAME() {
        return Msg.t("alias.rename");
    }

    public static String HINT() {
        return Msg.t("alias.hint", "n", String.valueOf(MAX));
    }

    /** 「本当の名前: …」。 */
    public static String real(String realTitle) {
        return Msg.t("alias.real", "t", realTitle);
    }

    /** 訳（cleared＝消そうとした）→ 一時の 1 行。 */
    public static String note(String word, boolean cleared) {
        switch (word == null ? "" : word) {
            case "ok": return Msg.t(cleared ? "alias.cleared" : "alias.done");
            case "bad": return Msg.t("alias.bad");
            case "stale": return Msg.t("alias.stale");
            default: return Msg.t("alias.fail", "w", word == null ? "" : word);
        }
    }
}
