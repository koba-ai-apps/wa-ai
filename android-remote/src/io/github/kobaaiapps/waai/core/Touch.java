package io.github.kobaaiapps.waai.core;

/** 指の動きを PC の動きへ（Android に頼らない）。 */
public final class Touch {
    private Touch() {}

    /** 軽く叩いた（動かしていない・短い）か。 */
    public static boolean isTap(long ms, float travel, float slop) {
        return ms <= 300 && travel <= slop;
    }

    /** 端数を持ち越して整数へ（小さな動きを捨てない）。 */
    public static final class Accum {
        private float rest;

        public int take(float d) {
            rest += d;
            int n = (int) rest;   // 0 へ向けて切る＝向きが変わっても端数が溜まり続けない
            rest -= n;
            return n;
        }

        public void reset() {
            rest = 0;
        }
    }

    /**
     * スクロールの加速（1.6）。
     * 曲線は libinput のタッチパッドの「linear」の形（速さが THRESH 以下は 1 倍＝1.5 の速さのまま・超えたら速さに比例して増え・MAX で止まる）。
     * THRESH 0.4 dp/ms は「ゆっくりは 1.5 のまま」に収まる経験値（libinput の 0.4 units/ms とは単位が違う＝数だけ借りた）、「ふつう」の上限 3.5 は libinput の今の最大倍率と同じ。
     * 速さは指の動きを約 50ms でならす（1回の揺れで跳ねない）。
     */
    public static final class ScrollAccel {
        public static final String[] NAMES = {"オフ", "弱", "ふつう", "強"};
        public static final float THRESH = 0.4f;                       // dp/ms
        public static final long STILL_MS = 100;                       // これより長く事象が来なければ止めていた
        public static final float[] SLOPE = {0f, 1.0f, 2.0f, 3.5f};   // 閾値を超えた分 1 dp/ms あたりの増え
        public static final float[] MAX = {1f, 2.0f, 3.5f, 6.0f};
        public int level = 2;
        private float speed, sum;
        private long prev = -1, cur = -1;

        public static int clampLevel(int l) {
            return l < 0 || l >= NAMES.length ? 2 : l;
        }

        /** なぞり始め（前の速さを持ち越さない）。 */
        public void reset() {
            speed = sum = 0;
            prev = cur = -1;
        }

        /**
         * t＝時刻（ms）・dDp＝今回の動き（dp・向きは問わない）。今の倍率を返す。
         * 同じ時刻に何度も来る（2本の指が別々に来る）分は足し合わせ、時刻が進んだ時に前の時刻ぶんの速さをならしに入れる。
         */
        public float gain(long t, float dDp) {
            if (cur < 0) {
                cur = t;
                sum = 0;   // なぞり始めの1回目は区間が無い＝速さに入れない
            } else if (t > cur) {
                if (t - cur > STILL_MS) {   // 指を止めていた＝止まる前の速さを持ち込まない（動き出しで跳ねない）
                    speed = 0;
                    prev = -1;
                }
                if (prev >= 0 && cur > prev) {
                    long dt = cur - prev;
                    float inst = sum / dt;
                    speed += (inst - speed) * Math.min(1f, dt / 50f);
                }
                prev = cur;
                cur = t;
                sum = Math.abs(dDp);
            } else {
                sum += Math.abs(dDp);
            }
            return curve(speed, level);
        }

        public float speed() {
            return speed;
        }

        public static float curve(float v, int level) {
            int l = clampLevel(level);
            if (l == 0) return 1f;
            return Math.min(MAX[l], 1f + SLOPE[l] * Math.max(0f, v - THRESH));
        }
    }

    /**
     * スクロールの基の速さ（1.7）。指 36dp で 1段 × この倍率（細かさは同じ 1/120 段）。
     * ふつう 1.6＝頼みの目安（1.5〜2倍）の中・遅い 1.0＝1.6 までと同じ・速い 2.4。加速（ScrollAccel）はこの上に掛かる。
     */
    public static final float[] SCROLL_SPEEDS = {1.0f, 1.6f, 2.4f};
    public static final String[] SCROLL_NAMES = {"遅い", "ふつう", "速い"};

    /**
     * 速さの段（⚙）。1.7: ふつうを 1.2→1.0 に（PC のタッチパッドは CursorSpeed 8＝0〜20 の既定 10 より 2段遅い＝約 0.8 倍。
     * 1.2×0.8≒1.0）。USB・Wi-Fi と、Bluetooth でマウスの時に効く（タッチパッドの時は Windows の設定）。
     */
    public static final float[] SPEEDS = {0.7f, 1.0f, 2.0f};
    public static final String[] SPEED_NAMES = {"遅い", "ふつう", "速い"};

    public static int clampSpeed(int i) {
        return i < 0 || i >= SPEEDS.length ? 1 : i;
    }
}
