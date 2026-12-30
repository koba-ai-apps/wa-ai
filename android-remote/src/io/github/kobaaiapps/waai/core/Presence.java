package io.github.kobaaiapps.waai.core;

/**
 * 会話ごとの「オンライン／オフライン」の印と説明の元（Android に依らない・試験は OfflineTest）。
 * <ul>
 * <li>オンライン＝動いていて送れる。オフライン＝止まっている。サーバーが caps に {@code presence} を言い、スマホが「presence 1」を言った接続では、
 *     会話ごとの行 {@code pres <lid> <on|off> <起こし直し> <rc>}（{@link #pres}）が決める＝一覧の「オフラインを隠す」（{@link Offline#offline}）も同じ。
 *     行が来る前・言わないサーバーは、印 r か印 l が無い会話をオフラインとする（種類で分けない）。</li>
 * <li>起こし直し（off の時だけ）＝{@code wake}（送ると起こし直す）・{@code nodir}・{@code ro}・{@code running}（起こし直せない訳）・{@code -}（分からない）。
 *     rc＝Remote Control が 1 つながっている・0 つながっていない・- 分からない。</li>
 * <li>行の読み替えはこのクラスの 1 か所だけ（一覧の行・会話の頭・送る時の知らせは全部ここを通る）。</li>
 * </ul>
 */
public final class Presence {
    private Presence() {
    }

    /** サーバーの語が無い（印から決める）。 */
    public static final int AUTO = -1;
    public static final int OFFLINE = 0, ONLINE = 1;
    /** Remote Control（裏の会話の遠隔の道）: 分からない・つながっていない・つながっている。 */
    public static final int RC_UNKNOWN = -1, RC_OFF = 0, RC_ON = 1;

    /** 接続ごとに 1 回言う語（言い直すとサーバーは今の全部を送り直す）。 */
    public static final String CAP = "presence", CMD_ON = CAP + " 1", CMD_OFF = CAP + " 0";

    private static final java.util.regex.Pattern WHY = java.util.regex.Pattern.compile("-|[a-z]{1,12}");

    /** 読んだ「pres」の行。why＝wake・nodir・ro・running…（on の時と分からない時は null）。 */
    public static final class Line {
        public final String lid, why;
        public final boolean on;
        public final int rc;

        Line(String lid, boolean on, String why, int rc) {
            this.lid = lid;
            this.on = on;
            this.why = why;
            this.rc = rc;
        }
    }

    /** 「pres &lt;lid&gt; &lt;on|off&gt; &lt;起こし直し&gt; &lt;rc&gt;」（署名を外した後）→ Line。形が違えば null。 */
    public static Line pres(String line) {
        String[] p = line == null ? new String[0] : line.split(" ", -1);
        if (p.length != 5 || !p[0].equals("pres") || !Conv.isLid(p[1]) || !(p[2].equals("on") || p[2].equals("off"))
                || !WHY.matcher(p[3]).matches() || !(p[4].equals("1") || p[4].equals("0") || p[4].equals("-"))) return null;
        boolean on = p[2].equals("on");
        String why = on || p[3].equals("-") ? null : p[3];
        return new Line(p[1], on, why, p[4].equals("1") ? RC_ON : p[4].equals("0") ? RC_OFF : RC_UNKNOWN);
    }

    /** 今の状態（OFFLINE・ONLINE）。サーバーの行（pres）があればそれ・無ければ印 r・l から。 */
    public static int of(Conv.Item it) {
        if (it == null) return OFFLINE;
        if (it.presence == ONLINE || it.presence == OFFLINE) return it.presence;
        return !it.recent && !it.live ? OFFLINE : ONLINE;
    }

    public static boolean online(Conv.Item it) {
        return of(it) == ONLINE;
    }

    /** 短い名前（行の読み上げ・頭の印の名前）。 */
    public static String label(Conv.Item it) {
        return Msg.t(online(it) ? "presence.online" : "presence.offline");
    }

    /**
     * 押した時の説明。オンライン＝動いていて送れる（裏の会話で Remote Control のつながりが分かれば、それも）・
     * オフライン＝止まっている（サーバーが wake と言えば「送ると起こし直す」・起こし直せない訳［nodir・ro・running］ならその訳・分からなければ止まっているだけ）。
     */
    public static String explain(Conv.Item it) {
        if (online(it)) {
            if (it != null && it.rc == RC_ON) return Msg.t("presence.online_rc");
            if (it != null && it.rc == RC_OFF) return Msg.t("presence.online_norc");
            return Msg.t("presence.online_note");
        }
        if (it != null && it.noWake != null && !it.noWake.isEmpty()) return Msg.t("presence.offline_nowake", "why", SrvQ.why(it.noWake));
        if (it != null && it.wake) return Msg.t("presence.offline_note");
        return Msg.t("presence.offline_plain");
    }

    /** オフラインの会話へ送る時の 1 行（オンライン・送れない会話・起こし直せるか分からない会話は null＝出さない・起こし直せない訳があればその訳）。 */
    public static String sendNote(Conv.Item it) {
        if (it == null || online(it) || it.ro) return null;
        if (it.noWake != null && !it.noWake.isEmpty()) return Msg.t("presence.send_nowake", "why", SrvQ.why(it.noWake));
        return it.wake ? Msg.t("presence.send_wake") : null;
    }
}
