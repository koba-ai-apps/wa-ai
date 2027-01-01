package io.github.kobaaiapps.waai.core;

/**
 * 触らなければ消えたように見せる。
 * after ms 触らなければ暗くする（呼ぶ側が全面を真っ黒・ウィンドウの明るさを一番下に。画面を点けたままの印は残す＝本物の画面消しにはしない）。
 * キーボード・⚙・丸の詳しく・並べ替えが出ている間・押しまま中（busy）と、指が乗っている間は暗くしない（その間は数えを止め、無くなった時から数え直す）。
 * 暗い時の最初の触り（着いてから全部の指が離れるまで）は戻すだけで PC へ送らない（パッド・ボタン・帯のどこでも）。
 * つながりは触らない（呼ぶ側も切らない）。Android に頼らない＝試験で押さえる。
 */
public final class Dim {
    /** ⚙ の選び（ms・0＝切）と呼び名。既定は 2 分。 */
    public static final long[] AFTER_MS = {0, 30000, 60000, 120000, 300000, 600000};
    public static final String[] NAMES = {"オフ", "30秒", "1分", "2分", "5分", "10分"};
    public static final int DEFAULT = 3;

    public static int clamp(int i) {
        return i < 0 || i >= AFTER_MS.length ? DEFAULT : i;
    }

    public long after = AFTER_MS[DEFAULT];
    private long last;
    private boolean dark, eating;
    private int fingers;

    /** 触った（指の動き・キー・画面の中の操作）＝数え直す。 */
    public void touched(long t) {
        last = touchAt = t;
    }

    private long touchAt;   // 最後に触った時（busy で止めた数えと別）

    /**
     * 時計。暗くしない訳のうち moving（映している PC の画像が動いている）は、最後に触ってから watch ms までだけ数える
     * （0 以下＝いつまでも＝今まで通り）。過ぎたら動いていても after の数えを始める（触れば戻る）。
     */
    public boolean tick(long t, boolean busy, boolean moving, long watch) {
        return tick(t, busy || moving && (watch <= 0 || t - touchAt < watch));
    }

    /**
     * 時計（1 秒ごと）: 暗くするなら true（もう暗い時も true）。busy の間と指が乗っている間は数えを止める（last を今に）。
     */
    public boolean tick(long t, boolean busy) {
        if (dark) return true;
        if (busy || fingers > 0 || eating) {
            last = t;
            return false;
        }
        if (after > 0 && t - last >= after) dark = true;
        return dark;
    }

    /**
     * ⚙「使用中は画面をスリープしない」の印を保つか。最後に触ってから idleMs 過ぎたら外す
     * （スマホの画面消灯の時間に任せる＝本物の画面オフ＝接続も止まる）。watching（省電力が切で映している PC の画像が動いている）の間は保つ。
     * 前は開いている間ずっと保った＝置いたままだと暗くした画面のまま朝までつながりと見回りが動いた。
     */
    public boolean keepAwake(long t, long idleMs, boolean watching) {
        return watching || t - touchAt < idleMs;
    }

    /** 「スリープしない」を外すまでの触らない長さ（省電力の監視と同じ 10 分）。 */
    public static final long KEEP_IDLE_MS = 10 * 60 * 1000L;

    /** 暗いか。 */
    public boolean dark() {
        return dark;
    }

    /** 戻す最初の触りを捨てている（指が離れるまで）。 */
    public boolean eating() {
        return eating;
    }

    /**
     * 指が着いた（どこでも・1本目も2本目も）。true＝この触りは捨てる（暗かった＝戻すだけ・戻した触りの続き）。
     */
    public boolean down(long t) {
        last = touchAt = t;
        fingers++;
        if (dark || owed) {
            dark = owed = false;
            eating = true;
        }
        return eating;
    }

    /** 指が1本離れた（all＝全部離れた）。true＝捨てていた触りの一部（これも捨てる）。 */
    public boolean up(long t, boolean all) {
        last = touchAt = t;
        fingers = all ? 0 : Math.max(0, fingers - 1);
        boolean e = eating;
        if (all) eating = false;
        return e;
    }

    /** 初めから数え直す（画面に戻った時）。捨てる触り・乗っている指は無い扱い。 */
    public void wake(long t) {
        dark = eating = owed = false;
        fingers = 0;
        last = touchAt = t;
    }

    private boolean owed;   // 明るく戻したが、次の最初の触りはまだ捨てる

    /**
     * 暗い間に知らせ（チャットの選択肢）が来た＝明るく戻すが、次の最初の触り（全部の指が離れるまで）は今までどおり捨てる
     * （暗い画面に手を伸ばした指で、出たばかりのボタンを押さない）。暗くなければ何もしない。
     */
    public void show(long t) {
        if (!dark) return;
        dark = false;
        owed = true;
        last = touchAt = t;
    }
}
