package io.github.kobaaiapps.waai.core;

/**
 * 会話のパネルの「sessions・watch をサーバーへ言った」の覚えと、頼み直しの決め（Android に依らない）。
 * <ul>
 * <li>言った覚えは<b>道と接続の番ごと</b>。別の道・別の接続で言った物を、今の接続の分と数えない（{@link #needs}）。</li>
 * <li>送った直後に道・接続が替わっていたら（言った行は新しい接続の始めに捨てられる）、言ったと数えない（{@link #sameConn}）。</li>
 * <li>一覧が来ない間は、今の接続で頼み直す。最初の数回は {@link #RETRY_MS} ごと・それでも来なければ {@link #SLOW_MS} ごとに続ける
 *     （一覧がまったく来ない間だけ。一覧が来た後は今まで通り回数で止める）（{@link #retryDue}）。</li>
 * </ul>
 */
public final class ConvSay {
    private ConvSay() {
    }

    public static final long RETRY_MS = 4000;
    public static final long SLOW_MS = 15000;
    public static final int RETRY_MAX = 3;
    /** 言えなかった（送りの列に入らない）後、次に言い直すまで最低限あける間（見回りごと＝0.25 秒ごとに送らない）。 */
    public static final long FAIL_GAP_MS = 1500;

    /**
     * 画面のパネルの開け閉めを担当へ伝え直すか。
     * 画面を離れると担当は止まり、開き直すと新しい担当（開いていない）につながる＝画面はパネルを出したままなのに担当は「閉じている」で sessions 0 を言い続けていた。
     * 画面が前に出た時・担当につながった時・毎秒、画面の側を正として合わせる。
     * shown＝画面にパネルが見えている・closing＝しまう途中（もう閉じたと伝えてある）・svcOpen＝担当が開いていると思っている。
     * 返り値 1＝「開いている」を伝える・-1＝「閉じている」を伝える・0＝合っている。
     */
    public static int resync(boolean shown, boolean closing, boolean svcOpen) {
        boolean open = shown && !closing;
        return open == svcOpen ? 0 : open ? 1 : -1;
    }

    /** 前に言えなかった時刻 failAt（0＝無し）から、言い直してよい間があいたか。 */
    public static boolean gapOk(long now, long failAt) {
        return failAt <= 0 || now - failAt >= FAIL_GAP_MS;
    }

    /**
     * 今の接続（which・conn）へ、もう一度言う必要があるか。
     * lastWhich・lastConn＝言った道・接続の番（-1＝言っていない）・saidOpen＝言った中身（開いている）・open＝今開いている・dirty＝見る会話を選び直した。
     */
    public static boolean needs(int which, int conn, int lastWhich, int lastConn, boolean saidOpen, boolean open, boolean dirty) {
        return which != lastWhich || conn != lastConn || saidOpen != open || dirty;
    }

    /** 送った後に、同じ道・同じ接続の番で、つながったままか（そうでなければ言った行は届いていない）。 */
    public static boolean sameConn(int whichBefore, int connBefore, int whichAfter, int connAfter, boolean up) {
        return up && whichBefore == whichAfter && connBefore == connAfter && whichBefore >= 0;
    }

    /**
     * パネルを開いて言ったのに一覧・見ている会話の始めが来ない時、頼み直す時か。
     * saidAt＝言った時刻・retryAt＝前に頼み直した時刻・retries＝この接続での頼み直しの数・listed＝一覧が来た・flowMissing＝見ている会話の始めが来ていない。
     */
    public static boolean retryDue(long now, long saidAt, long retryAt, int retries, boolean listed, boolean flowMissing) {
        if (saidAt <= 0 || (listed && !flowMissing)) return false;
        boolean slow = retries >= RETRY_MAX;
        if (slow && listed) return false;   // 一覧は来ている＝回数で止める（一覧の行が読めない時に回り続けない・以前）
        long gap = slow ? SLOW_MS : RETRY_MS;
        return now - saidAt >= RETRY_MS && now - retryAt >= gap;
    }
}
