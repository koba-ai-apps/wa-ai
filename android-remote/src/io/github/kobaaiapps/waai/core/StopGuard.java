package io.github.kobaaiapps.waai.core;

/**
 * 入力欄の右下の丸いボタンを「止める（■）」にする時の決め方と、誤タップの守り（Android に依らない・時刻は呼ぶ側が渡す）。
 * <ul>
 * <li>丸は、答えの最中（busy）で、サーバーに「止める」の命令がある会話（PC で生きた CLI＝{@link Conv.Item#live}）の時だけ「止める」にする。
 *     それ以外（Claude のアプリの会話など）は今までどおり「送信」「後で送る」＝サーバーに無い止める命令は作らない。</li>
 * <li>「送信」を押した直後に答えが始まり、同じ場所の丸が「止める」に変わる＝続けて押した指（二度押し・指の戻り）で止めてしまわないよう、
 *     「止める」が出てから {@link #ARM_MS} の間は押しても止めない。受け付けた押しの後も、同じ間は次の押しを受けない（連打で何度も送らない）。</li>
 * <li>「止める」は音声のボタンがあった辺りに出る＝音声・「/」・添付に指が触れている間（{@link #hold}）は、その指が離れるまで押せない。</li>
 * </ul>
 */
public final class StopGuard {
    /** 「止める」が出てから押せるようになるまで（0.8 秒）。 */
    public static final long ARM_MS = 800;

    /** 丸を「止める」にするか（busy＝サーバーが考え中と言っている・stoppable＝その会話に止める命令がある）。 */
    public static boolean showStop(boolean busy, boolean stoppable) {
        return busy && stoppable;
    }

    private long since = -1;   // 「止める」が出た（または受け付けた押しの）時刻・-1＝今は出ていない

    /** 描くたびに呼ぶ。on＝今「止める」を出している。出始めの時刻を覚え、出ていなくなれば忘れる（続けて出している間は動かさない）。 */
    public void shown(boolean on, long now) {
        if (!on) since = -1;
        else if (since < 0) since = now;
    }

    private boolean held;   // 音声・「/」・添付に指が触れている

    /** 音声・「/」・添付に指が触れた（true）・離れた（false）。 */
    public void hold(boolean down) {
        held = down;
    }

    /** 押せるようになっているか（出ていて、ARM_MS が過ぎ、ほかの道具に指が残っていない）。 */
    public boolean armed(long now) {
        return !held && since >= 0 && now - since >= ARM_MS;
    }

    /** 押された。止めてよければ true（受け付けたら、次の押しまで ARM_MS 待たせる）。 */
    public boolean tap(long now) {
        if (!armed(now)) return false;
        since = now;
        return true;
    }

    /** 押せるようになるまでの残り（ms・出ていない時と、もう押せる時は 0）＝描き直しの予約に使う。 */
    public long remaining(long now) {
        if (since < 0) return 0;
        if (held) return ARM_MS;   // 指が離れた時は呼ぶ側が描き直す
        return Math.max(0, ARM_MS - (now - since));
    }
}
