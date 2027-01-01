package io.github.kobaaiapps.waai.core;

/**
 * 読み手の意思の追従。新しい塊が来た時に一番下へ送り続けるか（following）。
 * 前は「画面が一番下にあるか」を毎回測っていた（行が伸びる・キーボードが出る・補正で動くたびに勝手に追従が切れた／戻った）。
 * 今は意思をタッチの間だけ決める:
 *  - 指で（触っている間と離した後の慣性の間）一番下から 48dp より上へ読み戻したら切る。
 *  - 指で一番下から 48dp 以内へ戻したら再開（「↓ 新着」を押した・開き直した時も追う）。
 *  - プログラムの動き（行の入れ替え・高さの変わり・自分で送った一番下）では切れも再開もしない。
 *  - キーボード・回転・字の大きさの変更の間は判定を止める（pauseUntil）。
 * 慣性の判定: 指を離した時刻・最後の指の動きから FLING_GAP_MS 以内の動き＝まだ指の勢い。
 */
public final class FollowIntent {
    /** 指を離した後、この間隔で動きが続く間は指の勢い（慣性）として意思に数える。 */
    public static final long FLING_GAP_MS = 120;

    private final int resumePx, slopPx;
    private boolean following = true, touching;
    private long lastUser = Long.MIN_VALUE / 2, pausedUntil = Long.MIN_VALUE;
    private int upAcc;

    /** resumePx＝一番下から再開する近さ（48dp を px に）・slopPx＝切るのに要る上向きの動きの合計（手のぶれで切れない）。 */
    public FollowIntent(int resumePx, int slopPx) {
        this.resumePx = resumePx;
        this.slopPx = slopPx;
    }

    public boolean following() {
        return following;
    }

    /** キーボードの開閉・回転・字の大きさの変更の間（now がこの時刻になるまで）は判定を止める。 */
    public void pauseUntil(long untilMs) {
        pausedUntil = Math.max(pausedUntil, untilMs);
    }

    public void down(long now) {
        touching = true;
        upAcc = 0;
        lastUser = now;
    }

    public void up(long now) {
        touching = false;
        lastUser = now;
    }

    public void cancel(long now) {
        up(now);
    }

    /** 開いた直後に置いた位置で決める（一番下なら追う・途中なら追わない）。 */
    public void reset(boolean follow) {
        following = follow;
        upAcc = 0;
    }

    /** 「↓ 新着」を押した・自分で一番下へ送った＝また追う。 */
    public void jump() {
        following = true;
        upAcc = 0;
    }

    /**
     * 画面が動いた。dy＝動いた量（負＝上へ・古い方へ読み戻した）・distBottom＝一番下までの残り（px）。
     * 指（または指の勢い）で動いた時だけ意思を決める。
     */
    public void scrolled(long now, int dy, int distBottom) {
        if (now < pausedUntil) return;
        boolean user = touching || now - lastUser <= FLING_GAP_MS;
        if (!user) return;
        lastUser = now;
        if (distBottom <= resumePx) {   // 一番下から 48dp 以内（ちょうども含む）＝追う
            following = true;
            upAcc = 0;
            return;
        }
        if (dy < 0) {
            upAcc += -dy;
            if (upAcc >= slopPx) following = false;
        } else if (dy > 0) {
            upAcc = 0;
        }
    }
}
