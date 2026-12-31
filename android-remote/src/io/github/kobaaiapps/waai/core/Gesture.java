package io.github.kobaaiapps.waai.core;

import java.util.LinkedHashMap;
import java.util.Map;

/**
 * 触るパネルの指の動きを、ノートの触るパネル（トラックパッド）と同じ操作に直す（Android に頼らない）。
 * - 1本指でなぞる＝カーソル／1本指で軽く叩く＝左クリック（2回叩いてなぞるのと見分けるため DOUBLE_MS 待ってから出す）。
 * - 2本指で上下左右になぞる＝縦と横のスクロール（中身が指に付いて動く・reverse で逆）。離した時に少しだけ惰性。
 * - 2本指で軽く叩く＝右クリック。
 * - 2回叩いてそのままなぞる＝ドラッグ（押したまま・指を離すと離す）。
 * - 指の本数が途中で変わっても: 2本→1本になったらその回はカーソルを動かさない（跳ねない）・クリックも出さない。
 * - cancel（画面を離れた・並べ替えに入った・向きが変わった）はドラッグ中なら必ず離す（離し忘れなし）。
 * 位置は px。slop＝叩いたと見なす動きの上限・step＝スクロール1目盛りの px。
 */
public final class Gesture {
    public interface Sink {
        void move(int dx, int dy);

        void click(char b);

        void down();

        void up();

        void scroll(int v, int h);

        /** 3本の指で揃って短く叩いた（Ctrl＋Enter）。 */
        default void tap3() {}

        /** 2本の間の比（前の回から・pinchOn の時だけ）。 */
        default void pinch(float f) {}

        /** 3本でなぞった向き（l・r・u・d・1回の触りで1回だけ・swipe3 の時だけ）。 */
        default void swipe3(char dir) {}
    }

    // ---- （Windows の高精度タッチパッド）

    /**
     * 2本のスクロールの向きの固定。
     * 2本の真ん中が slop 動くまでは出さずに貯め、大きい方の向き（ちょうど 45° は縦）に決めて、指を離すまで反対の向きは出さない（惰性も）。
     * 斜めの払いも大きい方の1つの向きだけ（地図のような斜めに動かしたい時は ⚙ で切る）。
     */
    public boolean axisLock;
    private char axis;
    private float axRawX, axRawY, axBufV, axBufH;

    /** 動き (dx, dy) の向き: min に届かなければ 0・縦が横以上なら 'v'・そうでなければ 'h'。 */
    public static char axisOf(float dx, float dy, float min) {
        if (Math.hypot(dx, dy) < min) return 0;
        return Math.abs(dy) >= Math.abs(dx) ? 'v' : 'h';
    }

    /**
     * 下の左右の帯＝左・右のクリック（Windows の高精度タッチパッドの下の左右）。{左, 上, 右, 下}（px・呼ぶ側が Android のホームの手振りの
     * 所より上に置く）・null＝切。帯を叩く＝その側のクリック（すぐ出す・2回叩くと2回）・左の帯に置いたまま別の指でなぞる＝押したまま（ドラッグ）・
     * なぞっている間に帯を叩く＝その側。⚙「叩く＝クリック」を切っていても効く（物のボタンと同じ）。帯から動き出した指はただのカーソル。
     */
    public float[] btnArea;
    public static final long BAND_TAP_MS = 500;
    private char bandSide0, h2Side;
    private long h2Wait = TAP_MS;   // 置いたままを押したままと見るまでの間

    /** 帯の中なら真ん中で分けて 'l'・'r'、外なら 0。 */
    public static char bandSide(float x, float y, float[] a) {
        if (a == null || x < a[0] || x > a[2] || y < a[1] || y > a[3]) return 0;
        return x < (a[0] + a[2]) / 2 ? 'l' : 'r';
    }

    /**
     * 3本でなぞる（Windows の既定: 左右＝ウィンドウの切り替え・上＝タスクビュー・下＝デスクトップ）。3本目が着いた時に2本がまだ slop 内なら
     * 「3本」の触り＝スクロールを出さず、真ん中が SWIPE3_SLOPS×slop 動いた所で向きを1回だけ sink.swipe3 へ。4本目が来たら出さない。
     * 3本で叩く（tap3）は今まで通り。
     */
    public boolean swipe3;
    public static final float SWIPE3_SLOPS = 3;
    private boolean three, threeDone;
    private float tX, tY;

    /** 3本のなぞりの向き: min に届かなければ 0・横が大きければ 'l'・'r'、そうでなければ 'u'・'d'。 */
    public static char swipeDir(float dx, float dy, float min) {
        if (Math.hypot(dx, dy) < min) return 0;
        if (Math.abs(dx) > Math.abs(dy)) return dx < 0 ? 'l' : 'r';
        return dy < 0 ? 'u' : 'd';
    }

    /** つまむ＝拡大の段（Ctrl＋ホイール1段＝間が 15% 変わるごと・端数は持ち越す・狭めると逆）。 */
    public static final class ZoomSteps {
        public static final double STEP = Math.log(1.15);
        private double acc;

        public int add(float f) {
            if (!(f > 0)) return 0;
            acc += Math.log(f);
            int n = (int) (acc / STEP);
            acc -= n * STEP;
            return n;
        }

        public void reset() {
            acc = 0;
        }
    }

    /**
     * 3本の指で叩く。
     * 古い版は3本目は何もしない（2本のスクロールの中で数えない・両手の3本目も数えない）＝ここに割り当てた。
     * 誤って出ないよう、3本とも1本目から TWO_HAND_MS 以内に揃って着き・1本目から全部離れるまで TAP_MS 以内・slop 以内・4本は無しの時だけ。
     * ⚙ で切れる（呼ぶ側が tap3 を入れる）。⚙「叩く＝クリック」とは別（切っていても3本の叩きは効く）。
     */
    public boolean tap3;
    private long threeAt = -1;
    /**
     * 持ち直し・掴みを3本の叩きにしない。3点の広がり（一番離れた2点の間）が tap3Spread（px・呼ぶ側が 120dp）を超える
     * （手のひらほど広い）か、どれか1点が tap3Area（{左, 上, 右, 下} の px・呼ぶ側がパッドの縁 16dp・上のバーの下 24dp を除いた所）の外なら数えない。
     * null・0 なら見ない（試験の既定）。
     */
    public float tap3Spread;
    public float[] tap3Area;
    private final float[][] downAt = new float[3][];

    /** 3本の叩きとして数えてよい形か（3点・広がり・場所）。 */
    public static boolean tap3Ok(float[][] p, float maxSpread, float[] area) {
        if (p == null || p.length != 3) return false;
        for (float[] a : p) {
            if (a == null) return false;
            if (area != null && (a[0] < area[0] || a[1] < area[1] || a[0] > area[2] || a[1] > area[3])) return false;
        }
        if (maxSpread > 0) {
            for (int i = 0; i < 3; i++)
                for (int j = i + 1; j < 3; j++)
                    if (Math.hypot(p[i][0] - p[j][0], p[i][1] - p[j][1]) > maxSpread) return false;
        }
        return true;
    }

    public static final long TAP_MS = 300;
    public static final long DOUBLE_MS = 250;
    public static final long FLING_MS = 300;    // 惰性の長さ（控えめ）

    /**
     * 両手。1本目が乗ってから TWO_HAND_MS より後に2本目が着いたら、
     * 2本目は「もう一方の手」＝叩く（TAP_MS 以内・slop 以内）で左クリック・置いたまま（TAP_MS を超えて動かない）で押したまま
     * （1本目のなぞりでドラッグ・2本目を離すと離す）。1本目は2本目が乗っている間もカーソル。
     * TWO_HAND_MS 以内に2本が着いた時は今までどおり（2本でなぞる＝スクロール・2本で叩く＝右）。2本目が slop を超えて動いたらスクロールへ。
     */
    public static final long TWO_HAND_MS = 150;
    public boolean twoHand;

    private enum Mode { NONE, CURSOR, DRAG, SCROLL, SPENT, HAND2 }

    private int moverId = -1, h2Id = -1;
    private long h2At;
    private float h2Travel;
    private boolean h2Pressed;

    private static final class Pt {
        float x, y;

        Pt(float x, float y) {
            this.x = x;
            this.y = y;
        }
    }

    public float slop = 20, step = 60, speed = 1;
    /** スクロールの出す単位: 1＝段（1.4 まで）・120＝1/120 段の細かい量（1.5・Out.scrollFine へ）。step px で 1段なのは同じ＝速さは変わらない。 */
    public int unit = 1;
    /** 1.6: スクロールの加速（null＝無し・試験の既定）と、1dp の px（速さを dp/ms で測る）。惰性の初速も加速後の量から出す。 */
    public Touch.ScrollAccel accel;
    public float pxPerDp = 1;
    /** 1.7: スクロールの基の速さ（⚙「スクロールの速さ」・1＝1.6 まで）。 */
    public float scrollGain = 1;
    public boolean taps = true, reverse = false;

    private final Sink sink;
    private final Map<Integer, Pt> pts = new LinkedHashMap<>();
    private Mode mode = Mode.NONE;
    private int maxPts;
    private long startAt;
    private float travel;
    private boolean dragArmed;          // 叩いた直後の2回目＝なぞればドラッグ
    private long tapUpAt = -1;          // 出していない左クリック（叩いた時刻）
    private int pendingTaps;            // 2回目も叩いただけなら2回クリック
    private final Touch.Accum ax = new Touch.Accum(), ay = new Touch.Accum(), sv = new Touch.Accum(), sh = new Touch.Accum();
    // 惰性
    private float velV, velH;           // 目盛り/ms
    private static final int RECENT = 32;
    private static final float VEL_MS = 100;
    private final long[] recentT = new long[RECENT];
    private final float[] recentV = new float[RECENT], recentH = new float[RECENT];
    private int recentN;
    private long flingAt = -1, lastFlingTick;
    private long lastScrollAt;

    public Gesture(Sink sink) {
        this.sink = sink;
    }

    public boolean dragging() {
        return mode == Mode.DRAG;
    }

    /** 叩いた左クリックをまだ出していない・惰性が残っている（呼ぶ側は少し後に tick を呼ぶ）。 */
    public boolean pending() {
        return tapUpAt >= 0 || flingAt >= 0;
    }

    /** 惰性を出さない（Ctrl＋2本指＝拡大縮小の後に、Ctrl なしのスクロールが続かないように）。 */
    public void stopFling() {
        flingAt = -1;
    }

    public void down(long t, int id, float x, float y) {
        flingAt = -1;
        char side = bandSide(x, y, btnArea);
        if (bandSide0 != 0 && mode == Mode.CURSOR && pts.size() == 1 && travel <= slop && t - startAt > TWO_HAND_MS) {
            // 帯に置いて止めていた1本目＝ボタンの手・後から来た指＝なぞる手
            mode = Mode.HAND2;
            h2Id = pts.keySet().iterator().next();
            moverId = id;
            h2At = startAt;
            h2Wait = TAP_MS;
            h2Travel = 0;   // 置くまでのずれは数えない
            h2Pressed = false;
            h2Side = bandSide0;
            waitX = waitY = waitTravel = 0;
            pts.put(id, new Pt(x, y));
            maxPts = Math.max(maxPts, pts.size());
            return;
        }
        if ((twoHand || side != 0) && mode == Mode.CURSOR && pts.size() == 1 && !dragArmed && t - startAt > TWO_HAND_MS) {
            mode = Mode.HAND2;   // もう一方の手（叩く＝左・置いたまま＝押したまま）・帯に着いた指はその側のボタン
            moverId = pts.keySet().iterator().next();
            h2Id = id;
            h2At = t;
            h2Wait = side != 0 ? BAND_TAP_MS : TAP_MS;   // 帯の叩き（0.5 秒まで）の間は押したままにしない
            h2Travel = 0;
            h2Pressed = false;
            h2Side = side;
            waitX = waitY = waitTravel = 0;
            pts.put(id, new Pt(x, y));
            maxPts = Math.max(maxPts, pts.size());
            return;
        }
        if (mode == Mode.HAND2) {   // 3本目は数えない（何も出さない）
            pts.put(id, new Pt(x, y));
            return;
        }
        if (pts.isEmpty()) {
            mode = Mode.CURSOR;
            maxPts = 1;
            spread0 = 0;
            pinching = false;
            threeAt = -1;
            downAt[1] = downAt[2] = null;
            startAt = t;
            travel = 0;
            ax.reset();
            ay.reset();
            three = threeDone = false;
            bandSide0 = side;
            dragArmed = side == 0 && taps && tapUpAt >= 0 && t - tapUpAt <= DOUBLE_MS;   // 帯の叩きはドラッグの構えにしない
            if (dragArmed) {
                pendingTaps = 1;
                tapUpAt = -1;   // 1回目のクリックは2回目の結果で決める
            } else {
                flushTap();
            }
        } else if (mode == Mode.CURSOR) {
            mode = Mode.SCROLL;   // 2本目＝スクロール（カーソルはここで止める）
            sv.reset();
            sh.reset();
            resetAxis();
            velV = velH = 0;
            recentN = 0;
            lastScrollAt = t;
            if (accel != null) accel.reset();
            if (dragArmed) {      // 2回目の叩きに2本目が来た＝1回目の左クリックは出しておく
                sink.click('l');
                pendingTaps = 0;
                dragArmed = false;
            }
        }
        pts.put(id, new Pt(x, y));
        maxPts = Math.max(maxPts, pts.size());
        if (maxPts <= 3) downAt[pts.size() - 1] = new float[]{x, y};   // 着いた所（3本の叩きの形を見る）
        if (pts.size() == 3 && mode == Mode.SCROLL) threeAt = t;   // 3本目が着いた時
        // 3本の触り（持ち直し・握りを数えない＝3本で叩くと同じ広がり・場所の守り）
        if (pts.size() == 3 && mode == Mode.SCROLL && swipe3 && !three && travel <= slop && !pinching
                && tap3Ok(downAt, tap3Spread, tap3Area)) {
            three = true;
            threeDone = false;
            tX = tY = 0;
        }
        if (pts.size() > 3) threeDone = true;   // 4本目＝3本のなぞりは出さない
        if (pts.size() == 2 && mode == Mode.SCROLL) {   // 2本目が着いた時の間（最初の動きの分も拡大に数える）
            java.util.Iterator<Pt> it = pts.values().iterator();
            Pt a = it.next(), b = it.next();
            float s = (float) Math.hypot(a.x - b.x, a.y - b.y);
            if (!pinching) spread0 = s;
            pinchLast = s;   // 拡大の途中で置き直した指は測り直す（倍率を跳ばさない）
        }
    }

    public void move(long t, int id, float x, float y) {
        Pt p = pts.get(id);
        if (p == null) return;
        float dx = x - p.x, dy = y - p.y;
        if (mode == Mode.HAND2) {
            p.x = x;
            p.y = y;
            if (id == h2Id) {
                h2Travel += (float) Math.hypot(dx, dy);
                // 帯の親指は転がりやすい＝3×slop まではスクロールにしない
                if (h2Travel > (h2Side != 0 ? 3 * slop : slop)) {   // 2本目も動いた＝2本でスクロール（遅れて着いた2本指）・押していれば離してから
                    if (h2Pressed) sink.up();
                    h2Pressed = false;
                    toScroll(t);
                }
                return;
            }
            if (id != moverId) return;
            // 帯のボタンの手は叩きの ⚙ に関わらず・右の帯は押したままにしない（カーソルだけ）
            boolean mayPress = !h2Pressed && t - h2At > h2Wait
                    && (h2Side == 0 ? taps : h2Side == 'l' && h2Travel <= slop);   // 帯の指が転がったら押さずにカーソル
            if (!mayPress && !h2Pressed && (waitX != 0 || waitY != 0)) {   // 貯めていた分はカーソルへ（止めたままにしない）
                int mx = ax.take(waitX * speed), my = ay.take(waitY * speed);
                waitX = waitY = waitTravel = 0;
                if (mx != 0 || my != 0) sink.move(mx, my);
            }
            if (mayPress) {
                // 置いたままの2本目: 1本目だけがはっきり動き出したら押す（2本とも動く＝スクロールと見分ける）。
                // 決まるまでカーソルは止めて動きを貯める（押す前に動いて、押す所がずれない）。
                waitX += dx;
                waitY += dy;
                waitTravel += (float) Math.hypot(dx, dy);
                if (waitTravel > 2 * slop && h2Travel <= (h2Side != 0 ? slop : slop / 2)) {
                    h2Pressed = true;
                    sink.down();
                    int mx = ax.take(waitX * speed), my = ay.take(waitY * speed);
                    waitX = waitY = waitTravel = 0;
                    if (mx != 0 || my != 0) sink.move(mx, my);
                }
                return;
            }
            int mx = ax.take(dx * speed), my = ay.take(dy * speed);
            if (mx != 0 || my != 0) sink.move(mx, my);
            return;
        }
        if (mode == Mode.CURSOR || mode == Mode.DRAG) {
            p.x = x;   // 本数が1でない間も位置は覚え直す（1本に戻った時にためた分が跳ねない）
            p.y = y;
            if (pts.size() != 1) return;
            travel += (float) Math.hypot(dx, dy);
            if (mode == Mode.CURSOR && dragArmed && travel > slop) {
                mode = Mode.DRAG;
                pendingTaps = 0;
                sink.down();
            }
            int mx = ax.take(dx * speed), my = ay.take(dy * speed);
            if (mx != 0 || my != 0) sink.move(mx, my);
        } else if (mode == Mode.SCROLL) {
            p.x = x;
            p.y = y;
            if (pts.size() < maxPts) return;   // 1本離れた後の残りの指ではスクロールしない
            if (three) {                       // 3本のなぞり＝向きを1回だけ（スクロールは出さない）
                float cx = dx / pts.size(), cy = dy / pts.size();
                travel += (float) Math.hypot(cx, cy);
                tX += cx;
                tY += cy;
                if (!threeDone) {
                    char dir = swipeDir(tX, tY, SWIPE3_SLOPS * slop);
                    if (dir != 0) {
                        threeDone = true;
                        sink.swipe3(dir);
                    }
                }
                return;
            }
            if (pinchStep()) return;           // 2本の間が広がる／狭まる＝映している別の端末の拡大
            // 2本の真ん中の動き＝1本の動きを本数で割る
            float cx = dx / pts.size(), cy = dy / pts.size();
            float d = (float) Math.hypot(cx, cy);
            travel += d;
            float g = (accel == null ? 1f : accel.gain(t, d / pxPerDp)) * scrollGain;   // 速く払うほど多く（遅い時は基の速さ）
            if (!axisLock) {
                scrollBy(t, cy * g, cx * g);
            } else if (axis == 0) {   // 向きが決まるまで貯める
                axRawX += cx;
                axRawY += cy;
                axBufV += cy * g;
                axBufH += cx * g;
                axis = axisOf(axRawX, axRawY, slop);
                if (axis != 0) scrollBy(t, axis == 'v' ? axBufV : 0, axis == 'h' ? axBufH : 0);
            } else {
                scrollBy(t, axis == 'v' ? cy * g : 0, axis == 'h' ? cx * g : 0);
            }
        } else {
            p.x = x;
            p.y = y;
        }
    }

    private float waitX, waitY, waitTravel;   // 両手: 押すか決まるまで貯めた1本目の動き

    /**
     * pinchOn（同じ PC を別の端末が映していて、
     * この端末は映していない）の間だけ、2本の間が PINCH_ENTER（ln で 0.2＝2 割）より大きく広がる／狭まり、真ん中はあまり動いていない
     * （travel が PINCH_TRAVEL × slop 以下）時に「拡大」へ切り替え、以後は離すまで間の比を sink.pinch へ（スクロールは出さない・惰性も・右も出さない）。
     * 入っていない時・3本以上は今まで通りのスクロール。
     */
    public boolean pinchOn;
    public static final float PINCH_ENTER = 0.2f, PINCH_TRAVEL = 6;
    /** 拡大に入るのに要る間の変わりの絶対量（px・0＝見ない＝古い版）。 */
    public float pinchMinPx;
    /** 拡大に入れる真ん中の動きの上限（slop の何倍・以前は PINCH_TRAVEL）。Ctrl＋ホイールの時は呼ぶ側が狭める（スクロールが化けない）。 */
    public float pinchTravel = PINCH_TRAVEL;

    private void resetAxis() {
        axis = 0;
        axRawX = axRawY = axBufV = axBufH = 0;
    }
    private float spread0, pinchLast;
    private boolean pinching;

    private boolean pinchStep() {
        if (!pinchOn || pts.size() != 2) return pinching;
        java.util.Iterator<Pt> it = pts.values().iterator();
        Pt a = it.next(), b = it.next();
        float s = (float) Math.hypot(a.x - b.x, a.y - b.y);
        if (s < 1) return pinching;
        if (spread0 <= 0) {
            spread0 = pinchLast = s;
            return false;
        }
        if (!pinching) {
            if (Math.abs(Math.log(s / spread0)) < PINCH_ENTER || travel > pinchTravel * slop) return false;
            if (Math.abs(s - spread0) < pinchMinPx) return false;   // 指が近い時の小さな揺れで拡大にしない
            pinching = true;
            travel = slop + 1;   // 離しても右クリックにしない
            velV = velH = 0;
            recentN = 0;         // 惰性を出さない
            sink.pinch(s / spread0);   // 決まるまで広げた分も渡す
            pinchLast = s;
            return true;
        }
        float f = s / pinchLast;
        pinchLast = s;
        if (f != 1f) sink.pinch(f);
        return true;
    }

    private void toScroll(long t) {
        waitX = waitY = waitTravel = 0;
        mode = Mode.SCROLL;
        h2Id = -1;
        moverId = -1;
        sv.reset();
        sh.reset();
        resetAxis();
        velV = velH = 0;
        recentN = 0;
        lastScrollAt = t;
        travel = slop + 1;   // 叩いた（右クリック）にしない
        if (accel != null) accel.reset();
    }

    private void scrollBy(long t, float py, float px) {
        float s = reverse ? -1 : 1;
        // 中身が指に付いて動く: 指を下へ＝上へスクロール（wheel +）・指を左へ＝右へスクロール（hwheel +）
        int v = sv.take(s * py / step * unit), h = sh.take(-s * px / step * unit);
        lastScrollAt = t;
        int k = recentN++ % RECENT;   // 速さは最後の VEL_MS の量から（同じ時刻の2本の動きで跳ねない）
        recentT[k] = t;
        recentV[k] = s * py / step;
        recentH[k] = -s * px / step;
        if (v != 0 || h != 0) sink.scroll(v, h);
    }

    public void up(long t, int id) {
        if (pts.remove(id) == null) return;
        if (mode == Mode.HAND2) {
            if (id == h2Id) {
                if (h2Pressed) sink.up();
                else if (h2Side != 0 ? t - h2At <= BAND_TAP_MS && h2Travel <= slop : taps && t - h2At <= TAP_MS && h2Travel <= slop)
                    sink.click(h2Side != 0 ? h2Side : 'l');   // もう一方の手で叩いた（帯ならその側）
                if (!h2Pressed && (waitX != 0 || waitY != 0)) {   // 押さずに離した＝貯めていた1本目の動きを出す（カーソルを失わない）
                    int mx = ax.take(waitX * speed), my = ay.take(waitY * speed);
                    if (mx != 0 || my != 0) sink.move(mx, my);
                }
                waitX = waitY = waitTravel = 0;
                h2Id = -1;
                h2Pressed = false;
                if (pts.isEmpty()) endAll();
                else if (pts.containsKey(moverId)) {   // 1本目はまだ乗っている＝カーソルに戻る（続けて叩ける）
                    mode = Mode.CURSOR;
                    travel = slop + 1;                  // 1本目を離しても叩いたことにしない
                    for (Integer k : pts.keySet()) if (k != moverId) mode = Mode.SPENT;   // 3本目が残っている＝この回はもう何もしない
                }
                return;
            }
            if (id == moverId) {
                moverId = -1;   // 1本目が先に離れた＝押したままは2本目を離すまで続ける
                if (!h2Pressed) {   // 押していない＝残った2本目では何もしない（長押しのクリックにしない）
                    mode = Mode.SPENT;
                    h2Id = -1;
                    waitX = waitY = waitTravel = 0;
                    return;
                }
            }
            if (pts.isEmpty()) {
                if (h2Pressed) sink.up();
                endAll();
            }
            return;
        }
        if (!pts.isEmpty()) {
            // 本数が減った: スクロールは残りの指では動かさず（move で見る）離れるのを待つ（叩いた・払ったの見分けは全部離れた時）。
            // それ以外はこの回はもう何も出さない（カーソルが跳ねない）
            if (mode != Mode.DRAG && mode != Mode.SCROLL) mode = Mode.SPENT;
            return;
        }
        boolean quick = t - startAt <= TAP_MS;
        switch (mode) {
            case DRAG:
                sink.up();
                break;
            case SCROLL:
                if (taps && maxPts == 2 && quick && travel <= slop) {
                    sink.click('r');
                } else if (tap3 && maxPts == 3 && quick && travel <= slop && threeAt >= 0 && threeAt - startAt <= TWO_HAND_MS
                        && tap3Ok(downAt, tap3Spread, tap3Area)) {
                    sink.tap3();   // 3本で揃って短く叩いた
                } else if (three) {
                    // 3本のなぞりは済んだ（惰性は無し）
                } else if (t - lastScrollAt < 80) {
                    velV = velH = 0;
                    for (int i = 0; i < Math.min(recentN, RECENT); i++) {
                        if (t - recentT[i] <= VEL_MS) {
                            velV += recentV[i] / VEL_MS;
                            velH += recentH[i] / VEL_MS;
                        }
                    }
                    if (Math.abs(velV) + Math.abs(velH) > 0.004f) {
                        flingAt = t;
                        lastFlingTick = t;
                    }
                }
                break;
            case CURSOR:
                if (bandSide0 != 0) {   // 下のバーを叩いた＝その側のクリック（すぐ・2回目を待たない）
                    if (maxPts == 1 && travel <= slop && t - startAt <= BAND_TAP_MS) sink.click(bandSide0);
                } else if (taps && maxPts == 1 && quick && travel <= slop) {
                    if (pendingTaps > 0) {   // 2回とも叩いただけ＝2回クリック（ダブルクリック）
                        sink.click('l');
                        sink.click('l');
                        pendingTaps = 0;
                    } else {
                        tapUpAt = t;          // DOUBLE_MS 待って2回目が来なければ出す
                    }
                } else if (pendingTaps > 0) {
                    sink.click('l');          // 2回目は叩きでもなぞりでもなかった＝1回目だけ出す
                    pendingTaps = 0;
                }
                break;
            default:
                break;
        }
        mode = Mode.NONE;
        dragArmed = false;
        maxPts = 0;
    }

    private void endAll() {
        mode = Mode.NONE;
        dragArmed = false;
        maxPts = 0;
        h2Id = moverId = -1;
        h2Pressed = false;
        travel = slop + 1;
    }

    /** 時間で出す物（叩いた左クリック・惰性・両手の押したまま）。 */
    public void tick(long t) {
        if (tapUpAt >= 0 && pts.isEmpty() && t - tapUpAt > DOUBLE_MS) {
            tapUpAt = -1;
            sink.click('l');
        }
        if (flingAt >= 0) {
            long dt = t - lastFlingTick;
            lastFlingTick = t;
            float left = 1f - (float) (t - flingAt) / FLING_MS;
            if (left <= 0 || !pts.isEmpty()) {
                flingAt = -1;
                return;
            }
            int v = sv.take(velV * dt * left * unit), h = sh.take(velH * dt * left * unit);   // 惰性も細かい量で滑らかに減る（1.5）
            if (v != 0 || h != 0) sink.scroll(v, h);
        }
    }

    /** 出していない前の叩き（左クリック）を今出す（端の帯の叩きで今の触りを捨てる前に）。 */
    public void flushPendingTap() {
        if (pendingTaps > 0 || tapUpAt >= 0) {   // 前の叩きが2回目を待っていた（今の触りが2回目と見られていた）
            pendingTaps = 0;
            tapUpAt = -1;
            sink.click('l');
        }
    }

    private void flushTap() {
        if (tapUpAt >= 0) {
            tapUpAt = -1;
            sink.click('l');
        }
    }

    /** 取り消す（画面を離れた・並べ替え・向き）。ドラッグ中なら離す。出していない叩きは捨てる。 */
    public void cancel() {
        if (mode == Mode.DRAG || mode == Mode.HAND2 && h2Pressed) sink.up();
        h2Id = moverId = -1;
        h2Pressed = false;
        pts.clear();
        mode = Mode.NONE;
        dragArmed = false;
        pendingTaps = 0;
        tapUpAt = -1;
        flingAt = -1;
        maxPts = 0;
        three = threeDone = false;
        bandSide0 = h2Side = 0;
        resetAxis();
    }
}
