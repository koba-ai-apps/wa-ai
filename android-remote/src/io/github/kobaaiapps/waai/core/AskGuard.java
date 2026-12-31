package io.github.kobaaiapps.waai.core;

/**
 * 許可・質問のカードの誤タップの守り（Android に依らない・時刻は呼ぶ側が渡す）。手本は PC 版の ui/cards.rs の press_guard。
 * 答えのボタンは、<b>カードが出てから</b> {@link #ARM_MS} と、<b>直前のキー入力から</b> {@link #ARM_MS} の両方が過ぎるまで押しても効かない
 * （打っている途中で出てきたカードを、打っていた指がそのまま押してしまう事故を防ぐ）。受け付けた押しの後も同じ間は次の押しを受けない（二度押し）。
 * <ul>
 * <li>カードの鍵（会話・問いの番）が替われば、新しいカードとして出た時から数え直す。同じ鍵のまま描き直しても数え直さない。</li>
 * <li>カードが出ていない間（鍵が null）は何も押せない。</li>
 * </ul>
 */
public final class AskGuard {
    /** 押せるようになるまで（0.5 秒＝計画の 0.4〜0.6 秒の真ん中）。 */
    public static final long ARM_MS = 500;

    private String key;
    private long shownAt = -1, keyAt = -1, tapAt = -1;
    private long card = -1;   // 今出しているカードの番号（質問）
    private long pressAt = -1;   // ボタンを押し始めた時刻（-1＝指でない押し・まだ）

    /** ボタンを押し始めた（指が触れた）。 */
    public void down(long now) {
        pressAt = now;
    }

    /** 押しが途中で取り消された。 */
    public void cancel() {
        pressAt = -1;
    }

    /** 描くたびに呼ぶ。key＝今出しているカードの鍵（無ければ null）。替わった時だけ「出た時刻」を数え直す。 */
    public void shown(String key, long now) {
        if (key == null) {
            this.key = null;
            shownAt = -1;
            tapAt = -1;
            return;
        }
        if (!key.equals(this.key)) {
            this.key = key;
            shownAt = now;
            tapAt = -1;
        }
    }

    /**
     * 質問のカードの番号（{@link #shown} の後に呼ぶ）。文と選択肢が同じ質問が続けて届くと鍵は同じでも番号が替わる＝別の質問なので、出た時と同じに数え直す
     * （書きかけの字や畳みは残す＝同じ問いの出し直しでも番号は替わりうる）。
     */
    public void card(long id, long now) {
        if (id == card) return;
        card = id;
        swapped(now);
    }

    /** 同じカードの中でボタンが入れ替わった（同じ場所が別のボタンになる）＝出た時と同じに数え直す。 */
    public void swapped(long now) {
        if (key != null) shownAt = now;
    }

    /** 入力欄にキー入力（字が変わった）があった。 */
    public void key(long now) {
        keyAt = now;
    }

    /** 押せるようになっているか。 */
    public boolean armed(long now) {
        return key != null && shownAt >= 0 && now - shownAt >= ARM_MS
                && (keyAt < 0 || now - keyAt >= ARM_MS) && (tapAt < 0 || now - tapAt >= ARM_MS);
    }

    /**
     * 押された。効かせてよければ true（受け付けたら、次の押しまで ARM_MS 待たせる）。指で押した時は、押し始めが守りの明けた後でなければ
     * 受けない＝押している間に問いや中身が替われば（鍵が替わると出た時刻が押し始めより後になる）受けない。
     */
    public boolean tap(long now) {
        long at = pressAt >= 0 ? pressAt : now;
        pressAt = -1;
        if (!armed(at) || !armed(now)) return false;
        tapAt = now;
        return true;
    }

    /** カードが出てからの経過（ms・出ていなければ -1）＝記録（logcat）用。 */
    public long shownFor(long now) {
        return key == null || shownAt < 0 ? -1 : now - shownAt;
    }

    /** 直前のキー入力からの経過（ms・まだ打っていなければ -1）＝記録（logcat）用。 */
    public long keyAgo(long now) {
        return keyAt < 0 ? -1 : now - keyAt;
    }

    /** 押せるようになるまでの残り（ms・出ていない時と、もう押せる時は 0）＝描き直しの予約に使う。 */
    public long remaining(long now) {
        if (key == null || shownAt < 0) return 0;
        long r = shownAt + ARM_MS - now;
        if (keyAt >= 0) r = Math.max(r, keyAt + ARM_MS - now);
        if (tapAt >= 0) r = Math.max(r, tapAt + ARM_MS - now);
        return Math.max(0, r);
    }
}
