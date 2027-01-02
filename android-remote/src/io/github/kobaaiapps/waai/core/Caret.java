package io.github.kobaaiapps.waai.core;

/**
 * 上の文字の欄の横の ◀ ▶。
 * 押した時に1回・FIRST_MS 押し続けたら EVERY_MS ごとに1回ずつ続けて動く（スマホのキーボードの消すの続けと同じ形）。
 * じかに打つ時は打った字がもう PC にある＝PC へ ← →（Out.key("left")・("right")＝矢印のボタンと同じ）、
 * じかに打たない時はスマホの欄の中のカーソル。Android に頼らない＝試験で押さえる。
 */
public final class Caret {
    private Caret() {}

    /** 続けの始まり（Android の長押しの 400ms と同じ）と続けの間（1 秒に 14 字ほど＝見ながら止められる速さ）。 */
    public static final long FIRST_MS = 400, EVERY_MS = 70;
    public static final int PC = 1, FIELD = 2;

    /** どちらを動かすか（じかに打つ＝PC・打たない＝スマホの欄）。 */
    public static int target(boolean direct) {
        return direct ? PC : FIELD;
    }

    /** PC へ送るキーの名前（dir＝-1 で左・1 で右）。 */
    public static String key(int dir) {
        return dir < 0 ? "left" : "right";
    }

    /** 押してから held ms までに動く回数（押した時の1回を含む）。 */
    public static int count(long held) {
        if (held < 0) return 0;
        if (held < FIRST_MS) return 1;
        return 2 + (int) ((held - FIRST_MS) / EVERY_MS);
    }

    /** k 回目（0 から数える）を動かす時（押してからの ms）。 */
    public static long dueAt(int k) {
        return k <= 0 ? 0 : FIRST_MS + (k - 1) * EVERY_MS;
    }

    /**
     * スマホの欄のカーソルの新しい位置: 選んだ範囲があれば動く向きの端へ畳む・無ければ1字動かす（サロゲートの対＝絵文字等は2つで1字）。
     * a・b＝選んだ範囲の両端（-1＝カーソル無しは 0 に）。
     */
    public static int move(CharSequence s, int a, int b, int dir) {
        int len = s.length();
        int lo = Math.max(0, Math.min(Math.min(a, b), len)), hi = Math.max(0, Math.min(Math.max(a, b), len));
        if (lo != hi) return dir < 0 ? lo : hi;
        int p = lo;
        if (dir < 0) {
            if (p == 0) return 0;
            p--;
            if (p > 0 && Character.isLowSurrogate(s.charAt(p)) && Character.isHighSurrogate(s.charAt(p - 1))) p--;
        } else {
            if (p >= len) return len;
            p++;
            if (p < len && Character.isLowSurrogate(s.charAt(p)) && Character.isHighSurrogate(s.charAt(p - 1))) p++;
        }
        return p;
    }
}
