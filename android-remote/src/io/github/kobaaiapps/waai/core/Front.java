package io.github.kobaaiapps.waai.core;

/**
 * 最初に出す画面と、画面を映すかの決め
 * （Android に依らない）。
 * <ul>
 * <li>起動した最初の画面はチャット（会話の一覧か、前に開いていた会話＝今の openConv の決め）。</li>
 * <li>: チャットが土台のページ。起動の最初の描きからチャットを出し
 *     （サーバーにつながる前は一覧の場所に「接続中…」）、トラックパッド・PC の画面は押した時だけその上に重ねて出し、閉じるとチャットへ戻る。
 *     閲覧のみ・⚙「会話のパネル」が切・チャットを出せない道（Bluetooth・古いサーバー）は今まで通りトラックパッドが土台。</li>
 * <li>画面を映す（サーバーへ view を言う）のは、チャットのパネルがしまわれていて「映す」が入の時だけ＝チャットを開いている間は止める
 *     （映しの流れ・音を止めて電池と通信を節約・閉じて戻れば映し始める）。</li>
 * </ul>
 */
public final class Front {
    private Front() {
    }

    /** 起動の最初の画面の決め（first）と、起動の最初にチャットを出した後の落ち着け方（settle）。 */
    public enum Pick { CHAT, WAIT, PAD, KEEP, GIVEUP }

    /**
     * 起動の最初の描きで出す画面（サーバーにつながるのを待たない）。
     * fresh＝起動した最初（回して作り直したのではない・共有から来たのでもない）・chatSet＝⚙「会話のパネル」が入・
     * viewOnly＝閲覧のみの間（チャットを開くと黙って切れてしまう＝開かない）。
     * lastBt＝前に使った道が Bluetooth（チャットを出せない道＝毎回 15 秒「チャット画面を開けません」が出るのを防ぐ・トラックパッドから始める）。
     */
    public static Pick first(boolean fresh, boolean chatSet, boolean viewOnly, boolean lastBt) {
        return fresh && chatSet && !viewOnly && !lastBt ? Pick.CHAT : Pick.PAD;
    }

    /** 前回の道の覚え（保存する 1 字）。つながっていた道の字（U＝USB・W＝網・B＝Bluetooth）。 */
    public static boolean isBtLetter(String saved) {
        return "B".equals(saved);
    }

    /** つないでいる途中がこれ以上続いたら、待たずに「PC に接続できません」を出す（ms）。 */
    public static final long PENDING_MAX_MS = 60000;

    /**
     * 前回の道の覚え方（次の起動の first が読む）。利用者のスマホは Wi-Fi・Tailscale が主＝BT のマウス操作を少し使っただけで
     * 次の起動をトラックパッドにしない。網の道（U＝USB・W＝Wi-Fi・Tailscale）が上がったら直ちにその字で上書き・
     * B は「BT だけが BT_HOLD_MS 以上続き、その間に網の道がどれも上がらなかった」時だけ覚える。
     */
    public static final class RouteMemo {
        public static final long BT_HOLD_MS = 10000;
        private long btSince = -1;

        /**
         * 毎秒呼ぶ。now＝単調な時刻（ms）・upLetter＝今の道が上がっていればその字（U・W・B）・無ければ null・
         * netUp＝今の道に関わらず USB・Wi-Fi・Tailscale のどれかが上がっている。戻り＝覚える字（今は覚えない時は null）。
         */
        public String step(long now, String upLetter, boolean netUp) {
            if (netUp) {
                btSince = -1;
                return "U".equals(upLetter) || "W".equals(upLetter) ? upLetter : null;
            }
            if (!"B".equals(upLetter)) {
                btSince = -1;
                return null;
            }
            if (btSince < 0) btSince = now;
            return now - btSince >= BT_HOLD_MS ? "B" : null;
        }
    }

    /** つないでいる途中（pending）が PENDING_MAX_MS を越えた（「接続中…」のままにしない）。 */
    public static boolean gaveUp(boolean pending, long pendingMs) {
        return pending && pendingMs >= PENDING_MAX_MS;
    }

    /** 起動の最初、チャットを出せない道（Bluetooth 等）でもここまでは待つ（ms・起動直後は一瞬 Bluetooth の道になり、すぐ Wi-Fi へ替わる事がある）。 */
    public static final long WAIT_MS = 15000;

    /**
     * 起動の最初にチャットを出した後、サーバーの様子が分かった時の続き。
     * ready＝サーバーが会話を出せる（→ CHAT＝今の openConv の決めで一覧か前の会話）・pending＝まだつないでいる（→ WAIT＝「接続中…」のまま待つ・
     * PENDING_MAX_MS を越えたら GIVEUP＝「PC に接続できません」を出す。トラックパッドへは勝手に落とさず、つながれば CHAT へ進める）・
     * btSure＝担当につながった時点で道が Bluetooth と決まっている（→ PAD＝15 秒を待たずトラックパッドを土台に）・
     * どちらでもない（Bluetooth の道・チャットを言わないサーバー）→ WAIT_MS までは待ち、過ぎたら PAD（トラックパッドを土台に戻す）・
     * touched＝待っている間に触った（→ KEEP＝勝手に替えない）・waitedMs＝起動から待った時間。
     */
    public static Pick settle(boolean ready, boolean pending, boolean btSure, boolean touched, long waitedMs) {
        if (touched) return Pick.KEEP;
        if (ready) return Pick.CHAT;
        if (btSure) return Pick.PAD;
        if (pending) return gaveUp(true, waitedMs) ? Pick.GIVEUP : Pick.WAIT;
        return waitedMs < WAIT_MS ? Pick.WAIT : Pick.PAD;
    }

    /**
     * チャットが土台か（トラックパッド・PC の画面を閉じる・戻るでチャットへ戻る／チャットの一覧で戻る＝アプリを離れる）。
     * chatSet＝⚙「会話のパネル」が入・viewOnly＝閲覧のみ・ready＝チャットを出せる・pending＝まだつないでいる（つながればたぶん出せる）。
     */
    public static boolean chatHome(boolean chatSet, boolean viewOnly, boolean ready, boolean pending) {
        return chatSet && !viewOnly && (ready || pending);
    }

    /**
     * 今「PC の画面」を映す入か。pref＝⚙ に保存してある値・override＝この起動で押した物（0＝保存の値に従う・1＝押して入れた・-1＝チャットを開いた間／起動の最初で切）。
     * 保存の値は書き換えない（保存する値と、今映すかを分ける）。
     */
    public static boolean screenOn(int override, boolean pref) {
        return override > 0 || override == 0 && pref;
    }

    /** サーバーへ「映して」を言うか。base＝今までの決め（映す入・全面・開始済み…）・chatShown＝チャットのパネルが出ている。 */
    public static boolean wantView(boolean base, boolean chatShown) {
        return base && !chatShown;
    }

    /** 音を鳴らしてよいか（画面を映すのと同じく、チャットのパネルが出ている間は止める）。 */
    public static boolean audioAllowed(boolean chatShown) {
        return !chatShown;
    }
}
