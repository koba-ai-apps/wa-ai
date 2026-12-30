package io.github.kobaaiapps.waai.core;

/**
 * 「少し待ってから 1 回だけ」の待ちの印。Handler の待ちをまとめて消した時は {@link #dropped} で印も戻す
 * （戻さないと、走るはずの処理が消えたのに印だけ残り、以後ずっと頼まれなくなる）。
 */
public final class Coalesce {
    private boolean waiting;

    /** 頼む。真なら呼び元が処理を積む（待ちがもうあれば偽）。 */
    public boolean ask() {
        if (waiting) return false;
        waiting = true;
        return true;
    }

    /** 積んだ処理が走った。 */
    public void ran() {
        waiting = false;
    }

    /** 積んだ処理が走らずに消えた。 */
    public void dropped() {
        waiting = false;
    }
}
