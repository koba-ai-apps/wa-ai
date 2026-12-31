package io.github.kobaaiapps.waai.core;

/**
 * Bluetooth の道を入れたまま離れた時の止め時（Android に頼らない＝試験できる）。裏にいて相手につながっていない状態が IDLE_MS 続いたら、
 * 1 秒ごとの見回りと広告を止める（次に開いた時に元へ戻す）。つながっている間は止めない。
 */
public final class BtIdle {
    public static final long IDLE_MS = 10 * 60 * 1000L;
    private long since = -1;

    /** 見回りのたびに呼ぶ（now＝眠っていた間も進む時刻）。止める時なら true。 */
    public boolean step(long now, boolean front, boolean btOn, boolean connected) {
        if (front || !btOn || connected) {
            since = -1;
            return false;
        }
        if (since < 0) since = now;
        return now - since >= IDLE_MS;
    }

    /** 前に戻った＝数え直す。 */
    public void reset() {
        since = -1;
    }
}
