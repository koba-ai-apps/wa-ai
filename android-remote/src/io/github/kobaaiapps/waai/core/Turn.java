package io.github.kobaaiapps.waai.core;

/**
 * 画面の向きを回してよいか（Android に頼らない＝試験できる）。
 * 回すと Activity が作り直され、拡大は 1 倍に戻り、onStop の releaseAll で掴んだ物（パネルの 2 回叩いてなぞるドラッグ・両手の置いたまま）を落とし、
 * カード（選択肢）の答え待ちも途切れる。だから「留める訳」が1つでもあれば今の向きに留める（LOCK）。
 * 留める訳が無くて、回す設定が切なら端末の向きに従う（FOLLOW＝アプリでは今の向きのまま）、入なら傾きに従う（SENSOR）。
 */
public final class Turn {
    private Turn() {
    }

    public static final int LOCK = 0, FOLLOW = 1, SENSOR = 2;

    /**
     * カードの答え待ちの長さの上限（答えが届かない＝線が切れた等で、カードの古び 30 分まで向きが留まったまま・カードが押せないままにならないように）。
     * サーバーはカードの担当を 30 秒で止めて答えを返す＝それより少し長く。過ぎたら答え待ちを解いて押し直せる。
     */
    public static final long ANSWER_WAIT_MS = 40_000;

    /** カードを送った時刻 sentAt（-1＝送っていない）から now までが答え待ちか（時計は単調な物＝elapsedRealtime）。 */
    public static boolean answerWait(long sentAt, long now) {
        return sentAt >= 0 && now - sentAt >= 0 && now - sentAt < ANSWER_WAIT_MS;
    }

    /**
     * @param textLeft   欄に字が残っている
     * @param imeUp      キーボードが出ている
     * @param holding    掴んでいる物がある（ボタンの押しまま・ドラッグ・両手の置いたまま）
     * @param fingerDown 指がパネル・帯に乗っている
     * @param zoomed     映した画像を拡大している
     * @param answerWait カード（選択肢）の答え待ち
     * @param turnOn     回す設定が入
     */
    public static int want(boolean textLeft, boolean imeUp, boolean holding, boolean fingerDown, boolean zoomed, boolean answerWait,
                           boolean turnOn) {
        // 拡大中は留めない（作り直しの前に Screen.View.keep で控え、
        // 作り直した後の最初の画像で restore が戻す）。zoomed は形を変えないため引数に残す（使わない）
        if (textLeft || imeUp || holding || fingerDown || answerWait) return LOCK;
        return turnOn ? SENSOR : FOLLOW;
    }

    /**
     * 打っている事で留めるか。
     * 上のバーの欄・返事のパネル・書くパネルの欄は、作り直す前に字・カーソル・キーボードを控えて戻す（core/TypeKeep）＝留めない。
     * それ以外の欄（⚙ の中の住所・直してほしいの欄など＝戻さない）でキーボードが出ている時だけ今まで通り留める。
     *
     * じかに打つ形の帯の欄で変換の途中（下線の字）の間も留める＝回る時にキーボードが変換中の字を確定すると、
     * 古い画面がそれを PC へ送ってしまう（確定前のかな）。貯めて送る形・返事のパネルは PC へ送らない＝留めない。
     *
     * @param imeUp           キーボードが出ている
     * @param keptField       打っている欄が戻せる欄（帯・返事のパネル・書くパネル）か、どの欄にもいない
     * @param directComposing じかに打つ形の帯の欄に変換の途中の字がある
     */
    public static boolean typingLocks(boolean imeUp, boolean keptField, boolean directComposing) {
        return directComposing || imeUp && !keptField;
    }

    /**
     * 指がパネル・帯に乗っている（fingerDown）を留める訳にするのは映している時だけ。トラックパッドの形は親指を乗せたまま持つので、
     * ずっと留まって回らなかった。トラックパッドの形で回ると触りが取り消されるだけ（カーソルが止まる・スクロールが止まる）。
     */
    public static boolean fingerLocks(boolean mirror, boolean fingerDown) {
        return mirror && fingerDown;
    }

    /**
     * 押したまま（留める訳）。押しままボタン・ボタンを押したまま（ドラッグ・両手の置いたまま）はどの形でも留める。
     * Windows の高精度タッチパッドとして指を送っている（ptpFingers＝指が乗っているだけ）は映している時だけ留める
     * （トラックパッドの形では指が乗っているのと同じ扱い・回ると指の離れを Windows へ送る＝Windows のドラッグの途中なら離れる）。
     */
    public static boolean held(boolean mirror, boolean holdOn, boolean buttonHeld, boolean ptpFingers) {
        return holdOn || buttonHeld || (mirror && ptpFingers);
    }

    /**
     * 留めている訳を人の言葉で（want と同じ引数・留めていなければ null）。
     * 様子の丸の「詳しく」と logcat の remote-turn に出す＝回らない時にどの訳が残っているかを見る。
     */
    public static String why(boolean textLeft, boolean imeUp, boolean holding, boolean fingerDown, boolean zoomed, boolean answerWait) {
        java.util.List<String> b = new java.util.ArrayList<>();
        if (textLeft) b.add(Msg.t("turn.text_left"));
        if (imeUp) b.add(Msg.t("turn.ime_up"));   // 帯・返事のパネル・書くパネルの打ちかけは留めない
        if (holding) b.add(Msg.t("turn.holding"));
        if (fingerDown) b.add(Msg.t("turn.finger"));
        if (answerWait) b.add(Msg.t("turn.answer_wait"));
        return b.isEmpty() ? null : String.join(Msg.t("turn.sep"), b);
    }
}
