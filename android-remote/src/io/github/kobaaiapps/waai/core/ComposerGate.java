package io.github.kobaaiapps.waai.core;

/**
 * 会話の入力欄を出すか・打てるか・送れない訳の決め
 * （Android に依らない・試験は ComposerGateTest）。
 * <p>決まり（Orca にならう＝打てない欄と訳）: 会話を開いている間は欄を隠さない。送れない時も欄はそのままで、訳を 1 行（欄の案内文と下の小さな字）に出す。
 * 隠すのは会話のパネルを出していない時と一覧の間（どの会話へ打つか決まっていない）だけ。</p>
 * <ul>
 * <li>open＝今までの「欄を出す」（送る・📎・「/」・止める・後で送るの判断はこれを使う）。</li>
 * <li>editable＝字を書ける。その会話へ二度と送れない物（読むだけの Codex 等・会話を送れない PC）だけ打てない形。
 *     つなぎ直しの間・CLI の会話の印 b を待つ間は書きかけを書ける（送るボタンだけ押せない）。</li>
 * </ul>
 */
public final class ComposerGate {
    private ComposerGate() {
    }

    /** PC につながっていない（つなぎ直しの間も）。 */
    public static String OFFLINE() {
        return Msg.t("gate.offline");
    }
    /** つながっている PC が会話へ送れない（Linux の会話のパネルだけ等）。 */
    public static String PC_VIEW_ONLY() {
        return Msg.t("gate.view_only");
    }
    /** CLI の会話で、この接続ではまだ印 b（今送れる）が付いていない（考え中の途中・許可待ち・つなぎ直した直後など）。 */
    public static String CLI_LATER() {
        return Msg.t("gate.cli_later");
    }

    /** 決めた形。 */
    public static final class Gate {
        public final boolean shown, open, editable;
        /** 送れない訳（open の時と隠す時は null）。 */
        public final String reason;

        Gate(boolean shown, boolean open, boolean editable, String reason) {
            this.shown = shown;
            this.open = open;
            this.editable = editable;
            this.reason = reason;
        }
    }

    /** 印は送れるカードだが、サーバーの can がこの会話の送信を言っていない（欄は出したまま・打てない）。 */
    public static String NO_SEND() {
        return Msg.t("gate.no_send");
    }

    private static Gate noSendGate() {
        return new Gate(true, false, false, NO_SEND());
    }
    private static final Gate HIDDEN = new Gate(false, false, false, null);
    private static final Gate OPEN = new Gate(true, true, true, null);

    /**
     * boardShown＝会話のパネルが見えている・newing＝新しい会話の形・listing＝一覧の間・lid＝見たい会話・sayOk＝今のサーバーへ会話を送れる（convsay）・
     * convOk＝今のサーバーが会話のパネルを出せる（つながっている）・cliSayOk＝CLI の会話へ送れるサーバー（clisay）・it＝見たい会話のカード（一覧に無ければ null）。
     */
    public static Gate decide(boolean boardShown, boolean newing, boolean listing, String lid, boolean sayOk, boolean convOk, boolean cliSayOk, Conv.Item it) {
        if (!boardShown) return HIDDEN;
        if (newing) return OPEN;
        if (listing || lid == null) return HIDDEN;
        if (!sayOk) return convOk ? new Gate(true, false, false, PC_VIEW_ONLY()) : new Gate(true, false, true, OFFLINE());
        if (it == null) return OPEN;   // 一覧がまだ（送れるかの細かい判断は Conv.canSend 等）
        if (!it.ro) return it.sendOk() ? OPEN : noSendGate();   // 送れるカード（サーバーの can が send を言わないカードは欄はそのままで訳を 1 行）
        return roGate(it, cliSayOk);
    }

    private static Gate roGate(Conv.Item it, boolean cliSayOk) {
        if (cliSayLater(it, cliSayOk)) return new Gate(true, false, true, CLI_LATER());
        return new Gate(true, false, false, Conv.roNote(it.sourceGroup()));
    }

    /** 送れないカードの訳（送るボタン・Enter を押した時の帯の字にも使う）。 */
    public static String roReason(Conv.Item it, boolean cliSayOk) {
        if (it == null) return null;
        if (!it.ro && !it.sendOk()) return NO_SEND();   // 印は送れる・can が send を言わない
        return roGate(it, cliSayOk).reason;
    }

    /**
     * 読むだけのカードのうち、後で送れるようになるかもしれない物＝担当 claude の CLI の会話（Claude のアプリのウィンドウのカードに印 o は付かない）で、
     * サーバーが CLI の会話へ送れる（clisay）。印 b が付けば送れるカードになる（Conv.markCliSay・CliKeep）＝「閲覧のみ」とは言わない。
     */
    static boolean cliSayLater(Conv.Item it, boolean cliSayOk) {
        return cliSayOk && it != null && it.ro && "claude".equals(it.src) && (!it.agent || it.hookAsk);
    }

    /** 欄の案内文（空の時の薄い字）。打てない欄は訳（欄が空のまま＝いつも見える）。書ける欄はふつうの案内文（訳は下の小さな字）。 */
    public static String hint(Gate g, String normal) {
        return g.reason != null && !g.editable ? g.reason : normal;
    }

    /**
     * 欄の下の小さな字。書けるが送れない間は訳（打ち始めても消さない＝欄が上下しない）。打てない欄は案内文が訳＝出さない。
     */
    public static String note(Gate g, String normal) {
        if (g.reason != null) return g.editable ? g.reason : "";
        return normal;
    }
}
