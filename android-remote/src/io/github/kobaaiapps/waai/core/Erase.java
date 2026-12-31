package io.github.kobaaiapps.waai.core;

/**
 * 上のバーの ◀ ▶ の隣の ⌫。
 * 押した時に1回・長押しで続けて消す（続けの間は Caret.count・dueAt と同じ）。
 * 何を消すかは押した時に1回だけ決める（欄の字が無くなっても PC の字へは続けない＝消しすぎない）:
 * 欄にまだ送っていない字があれば欄の字・欄が空なら PC へ Backspace（スマホのキーボードの「箱が空＝PC の字を消す」と同じ決まり）。
 */
public final class Erase {
    private Erase() {}

    public static final int PC = 1, FIELD = 2;

    /** どちらを消すか（欄の字の数で決める・じかに打つかどうかは問わない＝じかに打つ時も変換中の字は欄にある）。 */
    public static int target(int fieldLen) {
        return fieldLen > 0 ? FIELD : PC;
    }

    /**
     * スマホの欄で消す範囲 {始め, 終わり}（始め＝終わりなら何も消さない）。選んだ範囲があればそれを・無ければカーソルの前の1字
     * （サロゲートの対＝絵文字等は2つで1字）。a・b＝選んだ範囲の両端（-1＝カーソル無しは後ろに＝最後の字を消す）。
     */
    public static int[] range(CharSequence s, int a, int b) {
        int len = s.length();
        if (a < 0 || b < 0) a = b = len;
        int lo = Math.max(0, Math.min(Math.min(a, b), len)), hi = Math.max(0, Math.min(Math.max(a, b), len));
        if (lo != hi) return new int[]{lo, hi};
        if (lo == 0) return new int[]{0, 0};
        int p = lo - 1;
        if (p > 0 && Character.isLowSurrogate(s.charAt(p)) && Character.isHighSurrogate(s.charAt(p - 1))) p--;
        return new int[]{p, lo};
    }
}
