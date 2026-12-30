package io.github.kobaaiapps.waai.core;

/**
 * 会話のパネルが低い時（横向きでキーボードが出た・縦 360dp でキーボードが出た）に、入力欄と打っている字を必ず見せるための決め方
 * （Android に依らない・dp で）。横向きでキーボードを出すと入力欄がほぼ隠れた（頭 48dp・入力欄 2 段・ステータスバーが高さを取る）。
 * <ul>
 * <li>{@link #COMPACT_BELOW_DP} より低いパネルでは、入力欄を「字の欄＋右の丸い送信」の 1 行に詰め（📎 🎤 / の行は畳む）・ステータスバーを畳む。</li>
 * <li>それでも頭を置くと流れに {@link #MIN_FLOW_DP} 残らないパネルでは、頭も畳む（キーボードを閉じれば戻る）。</li>
 * </ul>
 * 入力欄が休んでいる間（focus が無く・字が空・付けたファイルも無い）は、縦画面も横画面も同じ 1 行の形に詰める
 * （{@link #idleSmall}・📎 🎤 「/」は送信の左に残す＝{@link #toolsShown}）。押して focus が入れば 2 段に広がり、下の段は左端にモデルのカード・右に［📎 「/」 🎤］［止める］［送信］が並ぶ（{@link Order#INPUT}）
 * （{@link #modelBarShown}・止めるの場所は取っておかない＝{@link #stopSlotKept}）。キーボードを閉じて字が空なら focus を外して 1 行へ戻す（{@link #dropFocus}）。低いパネルの詰め方（{@link #compact}）が優先で、
 * そちらは今まで通り（考え中の行・補足・ステータスバーも畳む）。
 */
public final class Squeeze {
    private Squeeze() {
    }

    /** パネルがこれより低い間は詰めた入力欄（ステータスバーも畳む）。 */
    public static final int COMPACT_BELOW_DP = 240;
    /** 流れに最低限残したい高さ。 */
    public static final int MIN_FLOW_DP = 32;

    /** 詰めた入力欄にするか。 */
    public static boolean compact(int boardDp) {
        return boardDp > 0 && boardDp < COMPACT_BELOW_DP;
    }

    /**
     * 頭を畳むか。restDp＝パネルの中の頭と流れ以外の全部（入力欄・許可のカード・ステータスバー・余白）。
     * 頭を置いた上で流れに MIN_FLOW_DP 残らなければ畳む（restDp は頭が出ていても畳んでいても同じ＝行ったり来たりしない）。
     */
    public static boolean headerHidden(int boardDp, int headerDp, int restDp) {
        return boardDp > 0 && boardDp - restDp < headerDp + MIN_FLOW_DP;
    }

    /**
     * 入力欄が休んでいる（focus が無い・字が空・付けたファイルが無い・モデルのパネルを開いていない）＝箱を 1 行に詰める（縦画面も横画面も同じ・Orca の動き）。
     * 押して focus が入る・字を打つ・ファイルを付ける・モデルのパネルを開けば 2 段に広がる。
     */
    public static boolean idleSmall(boolean focused, boolean textEmpty, boolean hasAttach, boolean panelOpen) {
        return !focused && textEmpty && !hasAttach && !panelOpen;
    }

    /**
     * キーボードが閉じた（戻るキー等）のに focus が残って広いままになる事を防ぐ＝focus を外して縮めてよいか。
     * キーボードが出ていない・欄に focus が残っている・字が空・ファイルも無い・モデルのパネルを開いていない時だけ。字かファイルがあれば 2 段のまま。
     * キーボードが閉じた時と、モデルのパネルを閉じた時に見る（欄を押した直後のキーボードが出るまでの間は見ない＝縮めてしまわない）。
     */
    public static boolean dropFocus(boolean imeShown, boolean focused, boolean textEmpty, boolean hasAttach, boolean panelOpen) {
        return !imeShown && focused && textEmpty && !hasAttach && !panelOpen;
    }

    /** 入力欄を 1 行の形（📎 🎤 「/」＋字の欄＋送信）にするか（低いパネル・または休んでいる間）。 */
    public static boolean oneLine(int boardDp, boolean idleSmall) {
        return idleSmall || compact(boardDp);
    }

    /**
     * 1 行の形の字の欄に案内の字（「作業中」）が入るか。入らない狭い画面・大きい字では、低いパネルでなければ 2 段にする（字の欄がつぶれて 1 字ずつ折り返さない）。
     * rowPx＝入力の箱の中の幅・buttonsPx＝右に並ぶボタンと間の合計・needPx＝欄に要る幅。測れていない（rowPx が 0 以下）間は 1 行のまま。
     */
    public static boolean fieldFits(int rowPx, int buttonsPx, int needPx) {
        return rowPx <= 0 || rowPx - buttonsPx >= needPx;
    }

    /**
     * 道具のボタン（📎 🎤 と、出る会話なら「/」）を送信の左に残すか。畳むのは低いパネル（キーボードが出た横画面）だけ＝そちらは今まで通り。
     * 横画面で休んでいる間（{@link #idleSmall}）の 1 行の形でも残す（届きにくくなる後戻りを防ぐ・畳むのはモデルの行と補足の小さな字だけ）。
     */
    public static boolean toolsShown(boolean compact) {
        return !compact;
    }

    /**
     * モデルのカードを出してよいか。カードは広がった時の下の段（📎 🎤 「/」の右）にだけ置く＝1 行の形（休んでいる間・低いパネル）では出さない。
     * モデルのパネルを開いている間は縮めない（{@link #idleSmall} が false）ので、カードも残る。
     */
    public static boolean modelBarShown(boolean oneLine) {
        return !oneLine;
    }

    /**
     * 止める（■）を出していない間、その場所を取っておくか。から、1 行の形も 2 段も取らない
     * （前は 1 行の形だけ取っておき、📎 🎤 「/」と送るの間に 56dp の空きができていた）。止めるは道具（音声）と送るの間に出す時だけ出る
     * （送るは動かない・道具は左へ寄る・出てから 0.8 秒と、道具に指がある間は押しても止めない＝StopGuard）。
     */
    public static boolean stopSlotKept(boolean oneLine) {
        return false;
    }

    /**
     * 下の段のモデルのカードに、長い字（「モデル: …」）が収まるか。needPx＝長い字の幅＋カードの内側の余白、widthPx＝カードに回せる幅（左端のカード＋止めるの分を引いた残り・まだ測っていなければ 0 以下）。
     * 収まらなければ「モデル: 」を略す。測っていない（0 以下）間は決めない（今の字のまま）。
     */
    public static boolean modelFits(float needPx, int widthPx) {
        return widthPx <= 0 || needPx <= widthPx;
    }
}
