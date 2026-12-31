package io.github.kobaaiapps.waai.core;

/**
 * 全面のトラックパッドの左右の端の帯。
 * 帯はパネルの左右の端から BAND_DP の幅・上下の真ん中の ZONE_DP の高さ（Android のジェスチャーの「戻る」から外せるのは縦 200dp まで＝
 * setSystemGestureExclusionRects・その中に入る高さ）。
 * 帯の中で「叩いた」（1本だけ・TAP_MS 以内・slop 以内）時だけ開く＝なぞりの始まり（カーソル）と取り違えない。
 * パネルが開いている時は、パネルの外のパッドを叩くと閉じる（その叩きはクリックにしない）。なぞり（カーソル）はそのまま効く。
 * 位置は px（呼ぶ側が dp を掛ける）。Android に頼らない＝試験で押さえる。
 *
 * パネルが閉じている時、左右の端の GRAB_DP の中から内へなぞるとパネルが指に付いて出る
 * （HALF を超えて離せば開き切る・戻せば閉じる）。端から始めた触りは、内へか（引き出す）・縦か外へか（パッドへ流す＝released）が決まるまで
 * パッドへ渡さない（呼ぶ側は pullSide() が NONE でなく released() でない間は止めておく・以前の ptpHold と同じ止め方）。
 * ジェスチャーのナビのスマホは端のなぞりが Android の「戻る」と取り合う＝戻るから外した帯の高さ（zone）の中だけ。3つのボタンのナビなら端の縦の全部。
 */
public final class Edge {
    public static final int BAND_DP = 28, ZONE_DP = 180;
    /**
     * なぞって引き出す所の幅（パッドの端から内へ・dp）。パッドの外の余白（Style.PAD の 12dp＋切り欠き・呼ぶ側がパッドへ渡す）も含むので、
     * 画面の端からは 28dp（スマホで 4.6mm）ほど＝Android のジェスチャーの「戻る」の幅（24dp 前後）と同じくらい。
     * 指の腹（幅 10mm ほど）で端からなぞると最初の点は端から 2〜4mm に来る＝入る。カーソルのなぞりは指の真ん中が端から 5mm より内で始まるのがふつう＝入らない。
     */
    public static final int GRAB_DP = 16;
    /**
     * 引き出す所の幅を ⚙ で選ぶ（パッドの端から内へ・dp）。
     * ★ 以前は grab に dp を掛けていなかった（16 px のまま＝スマホで約 6dp・1mm）＝画面の端から 3mm ほどしか効かなかった。
     * 既定は「ふつう」24dp（パッドの外の余白 12dp と合わせて画面の端から 36dp・スマホで 6mm ほど）。
     */
    public static final int[] GRAB_CHOICES_DP = {16, 24, 32, 44};
    public static final String[] GRAB_NAMES = {"細い", "ふつう", "広い", "とても広い"};
    public static final int GRAB_DEFAULT = 1;

    public static int clampGrab(int i) {
        return i >= 0 && i < GRAB_CHOICES_DP.length ? i : GRAB_DEFAULT;
    }

    /**
     * 斜めのなぞりの決め方。内への動きが slop の半分以上で、縦の動きの 1/SIDE_RATIO 以上なら引き出す（真横から 63° まで）。
     * 縦と決めて（パッドへ流す）のは縦に slop の VERT_SLOPS 倍を超えた時だけ（前は slop を超えた時に縦が内より大きければすぐ流した）。
     */
    public static final float SIDE_RATIO = 2f, VERT_SLOPS = 3f;
    /** 引き出したパネルを離した時、これより多く出ていれば開き切る（出た割合）。 */
    public static final float HALF = 0.5f;
    public static final long TAP_MS = Gesture.TAP_MS;
    /** パネルを開いたまま触らなければ閉じる（文字の欄に入力中は閉じない＝呼ぶ側）。 */
    public static final long IDLE_MS = 6000;

    /** PULLED＝引き出して半分を超えて離した（開き切る）・BACK＝引き出したが半分までで離した（閉じる）。BOTTOM＝下の端（ナビの帯の側）。 */
    public static final int NONE = 0, LEFT = -1, RIGHT = 1, CLOSE = 2, PULLED = 3, BACK = 4, BOTTOM = 5;

    /**
     * 映している間などナビの帯（戻る・ホーム）を隠している時、
     * 帯のある側の端は Android の物（端から内へなぞると帯が出る＝Android の system_gestures_start_threshold の 24dp に指の幅の余りを足した SYS_DP）。
     * その側からはボタンのパネルを出さない（叩く帯・引き出す所とも）・その端の SYS_DP の中で始まった触りは PC へも送らない（呼ぶ側）。
     * 横持ちの3つのボタンのナビは帯が左か右の端（スマホの下）・縦とジェスチャーのナビは下の端。ボタンのパネルは反対側（縦なら左右）から。
     */
    public static final int SYS_DP = 32;
    /** 帯を隠している側（NONE＝隠していない・LEFT・RIGHT・BOTTOM）と、その端からの当たりの幅（パネルの px・パネルの外の余白を引いた残り・0 以下ならパネルの中は当たらない）。 */
    public int sysSide = NONE;
    public float sysPx;

    public float band = BAND_DP, zone = ZONE_DP, slop = 20, grab = GRAB_DP;
    /** ジェスチャーのナビ（端のなぞりは帯の高さの中だけ）。gestureNav() で決める。 */
    public boolean gestureNav;
    private float w, h;
    private int side;          // 押し始めた帯（NONE＝帯の外）
    private int pullSide;      // 引き出す所から始めた（NONE＝ほか・パネルが開いている時も NONE）
    private boolean pulling;   // 内へ slop を超えた＝パネルが指に付いて出ている
    private boolean released;  // 縦か外へ slop を超えた＝引き出さない・パッドへ流す
    private float shown;       // 引き出した割合（0〜1）
    private boolean open;      // パネルが開いている（叩くと閉じる）
    private boolean many;      // 2本目が来た＝叩きではない
    private long at;
    private float sx, sy, travel;
    // 出なかった訳を logcat へ（trace）。決めた時の訳・内への動き・縦の動き・時刻
    private String why;
    private float whyIn, whyDy, lastIn, lastDy;
    private long whyAt;
    private boolean traced;

    /**
     * ナビの形。多くのスマホでは insets（systemGestures の左右の幅＝画面の端の「戻る」の幅）で決まる:
     * 両方とも 0 より大きい＝ジェスチャー・3つのボタンの横はナビのバーの側だけに幅が出る。Settings.Secure の navigation_mode
     * （0＝3つのボタン・1＝2つのボタン・2＝ジェスチャー）は Android 12 からアプリが読めない端末がある（読めない時は -1）＝読めた時だけそれを使う。
     */
    public static boolean gestureNav(int mode, int gestLeft, int gestRight) {
        return mode >= 0 ? mode == 2 : gestLeft > 0 && gestRight > 0;
    }

    public void size(float wPx, float hPx) {
        w = wPx;
        h = hPx;
    }

    public void setOpen(boolean o) {
        open = o;
    }

    /** (x, y) はナビの帯を出すなぞりの当たりか（Android の物＝ボタンのパネルにも PC にも使わない）。 */
    public boolean sysAt(float x, float y) {
        if (sysPx <= 0) return false;
        if (sysSide == LEFT) return x < sysPx;
        if (sysSide == RIGHT) return x > w - sysPx;
        if (sysSide == BOTTOM) return y > h - sysPx;
        return false;
    }

    /** その側からボタンのパネルを出してよいか（ナビの帯を隠している側は出さない）。 */
    public boolean drawerSide(int s) {
        return s != sysSide;
    }

    /** 帯の中か（左＝LEFT・右＝RIGHT・外＝NONE）。ナビの帯の側・下のバーの当たりは NONE。 */
    public int sideAt(float x, float y) {
        float top = (h - zone) / 2, bottom = top + zone;
        if (y < top || y > bottom || sysAt(x, y)) return NONE;
        if (x <= band) return drawerSide(LEFT) ? LEFT : NONE;
        if (x >= w - band) return drawerSide(RIGHT) ? RIGHT : NONE;
        return NONE;
    }

    /** 帯の矩形（px・{左, 上, 右, 下}）。ジェスチャーの戻るから外す所と、印を描く所。 */
    public float[] rect(int s) {
        float top = (h - zone) / 2;
        return s == LEFT ? new float[]{0, top, band, top + zone} : new float[]{w - band, top, w, top + zone};
    }

    /** 引き出す所か（左＝LEFT・右＝RIGHT・外＝NONE）。パッドの外（x が 0 より左・幅より右）も端に数える。 */
    public int grabAt(float x, float y) {
        if (gestureNav) {
            float top = (h - zone) / 2;
            if (y < top || y > top + zone) return NONE;
        } else if (y < 0 || y > h) {
            return NONE;
        }
        if (sysSide == BOTTOM && sysAt(x, y)) return NONE;   // 下の隅から上へなぞる＝ナビの帯
        if (x <= grab) return drawerSide(LEFT) ? LEFT : NONE;
        if (x >= w - grab) return drawerSide(RIGHT) ? RIGHT : NONE;
        return NONE;
    }

    public void down(long t, float x, float y) {
        side = sideAt(x, y);
        pullSide = open ? NONE : grabAt(x, y);
        pulling = false;
        released = false;
        shown = 0;
        many = false;
        at = t;
        sx = x;
        sy = y;
        travel = 0;
        why = null;
        whyIn = whyDy = lastIn = lastDy = 0;
        whyAt = 0;
        traced = false;
    }

    /** 2本目以降が着いた。 */
    public void more() {
        more(at);
    }

    /**
     * 2本目以降が着いた（t＝その時刻・訳の ms に）。引き出す所から始めてまだ決まっていなければ、パッドへ流す（released）＝
     * 2本でなぞる・2本で叩く・両手の叩きを捨てない（前は全部離れるまで何もしない触りだった）。引き出し中は作り直さない。
     */
    public void more(long t) {
        if (!many && pullSide != NONE && !pulling && !released) {
            released = true;
            decide("2本目が先＝パッドへ", t, lastIn, lastDy);
        }
        many = true;
    }

    /**
     * 決まらないまま DECIDE_MS を過ぎて slop を超えて動いていればパッドへ流す（縦寄りの細かいなぞりが黙って消えない）。
     * 動いていない（置いたまま）はそのまま（離せば叩き・2本目が来れば流す）。
     */
    public static final long DECIDE_MS = 250;

    private void decide(String w, long t, float in, float dy) {
        why = w;
        whyAt = t;
        whyIn = in;
        whyDy = dy;
    }

    public void move(float x, float y) {
        move(at, x, y);
    }

    /**
     * 引き出す所から slop を超えて動いた時に決める・縦か外へならパッドへ流す。2本目が先に来たら決めない。
     * 斜めを甘く＝内へ slop/2 以上・縦の 1/SIDE_RATIO 以上で引き出す。外へ slop/2 を超えたら流す。縦は slop×VERT_SLOPS を超えた時だけ流す
     * （それまでは決めずに止めておく）。t は logcat の訳に出す時刻（ms）だけに使う。
     */
    public void move(long t, float x, float y) {
        travel = Math.max(travel, (float) Math.hypot(x - sx, y - sy));
        if (pullSide == NONE || pulling || released || many) return;
        float in = pullSide == LEFT ? x - sx : sx - x, dy = Math.abs(y - sy);
        lastIn = in;
        lastDy = dy;
        if (travel <= slop) return;
        // 甘い角度（63°）は画面の端にごく近く（引き出す所の半分より外寄り・余白を含む）で始めた時だけ。内側寄りは 45°（内≧縦）＝
        // 端の近くから始めたカーソルの弧をパネルと取り違えにくく
        float fromEdge = pullSide == LEFT ? sx : w - sx;
        float ratio = fromEdge <= grab / 2 ? SIDE_RATIO : 1f;
        if (in >= slop / 2 && in * ratio >= dy) {
            pulling = true;
            decide("引き出した", t, in, dy);
        } else if (in <= -slop / 2) {
            released = true;
            decide("外へ動いた＝カーソル", t, in, dy);
        } else if (dy > slop * VERT_SLOPS) {
            released = true;
            decide("縦に動いた＝カーソル", t, in, dy);
        } else if (t - at > DECIDE_MS) {
            released = true;
            decide("決まらず " + DECIDE_MS + "ms＝カーソル", t, in, dy);
        }
    }

    /** 端の近く（引き出す所の幅＋near の内）で始まった触りか。パッドの外（余白）も端に数える。 */
    public boolean near(float x, float nearPx) {
        return x <= grab + nearPx || x >= w - grab - nearPx;
    }

    /**
     * 端の近くで始まった触りの訳を1行に（dp で）。1つの触りにつき1回だけ
     * （2回目・端から遠い触りは null）。呼ぶ側が logcat へ出す（adb で読む）。
     * 例「端 左 始まり 3dp・y 120dp・幅 24dp・引き出す所＝中・決め＝縦に動いた＝カーソル（内 2dp・縦 31dp・140ms）・動き 31dp・叩き 0」
     */
    public String trace(float density, float nearPx, long tUp) {
        if (traced || !near(sx, nearPx)) return null;
        traced = true;
        float d = density > 0 ? density : 1;
        boolean leftSide = sx < w / 2;
        float fromEdge = leftSide ? sx : w - sx;
        StringBuilder b = new StringBuilder("端 ").append(leftSide ? "左" : "右")
                .append(" 始まり ").append(Math.round(fromEdge / d)).append("dp（パッドの端から・外は負）")
                .append("・y ").append(Math.round(sy / d)).append("dp/").append(Math.round(h / d)).append("dp")
                .append("・幅 ").append(Math.round(grab / d)).append("dp")
                .append("・引き出す所＝").append(pullSide != NONE ? Msg.t("terms.effort.medium") : open ? "パネルが開いている" : gestureNav && grabAt(leftSide ? 0 : w, sy) == NONE ? "外（ジェスチャーバーの高さの外）" : "外");
        String w2 = why;
        if (w2 == null) w2 = pullSide == NONE ? "引き出さない触り" : many ? "2本目が先" : "決まらず（動き " + Math.round(travel / d) + "dp・slop " + Math.round(slop / d) + "dp）";
        b.append("・決め＝").append(w2);
        if (why != null) b.append("（内 ").append(Math.round(whyIn / d)).append("dp・縦 ").append(Math.round(whyDy / d)).append("dp・")
                .append(Math.max(0, whyAt - at)).append("ms）");
        b.append("・動き ").append(Math.round(travel / d)).append("dp・").append(Math.max(0, tUp - at)).append("ms");
        if (pulling) b.append("・出た ").append(Math.round(shown * 100)).append("%");
        return b.toString();
    }

    /** 引き出す所から始めたが、縦か外へ動いた＝今の所からパッド（カーソル・Windows のタッチパッド）へ流す。 */
    public boolean released() {
        return released;
    }

    /** 今の引き出した割合（0〜1・途切れた時に開くか閉じるかを決める）。 */
    public float shown() {
        return shown;
    }

    /** この触りは引き出す所から始まった（NONE でなければカーソルにしない）。 */
    public int pullSide() {
        return pullSide;
    }

    /** パネルを指に付けて引き出している。 */
    public boolean pulling() {
        return pulling;
    }

    /**
     * 指の x からパネルの出た割合（0〜1）を出して覚える（離した時の開き切る・閉じるに使う）。
     * closedX・openX＝しまった時・出た時のパネルのパッド側の端（同じ座標）＝パネルの端が指の所に来る。
     */
    public float pull(float x, float closedX, float openX) {
        float d = openX - closedX;
        shown = d == 0 ? 0 : Math.max(0, Math.min(1, (x - closedX) / d));
        return shown;
    }

    /** もう叩きではない（2本目が来た・slop を超えて動いた・TAP_MS を過ぎた）＝止めていた触りを流し始めてよい。 */
    public boolean notTap(long t) {
        return many || travel > slop || t - at > TAP_MS;
    }

    /**
     * 全部の指が離れた。LEFT・RIGHT＝その帯を叩いた（開く・開いていれば閉じる）・CLOSE＝パネルが開いている時に帯の外を叩いた（閉じる）・
     * NONE＝何もしない（なぞった・長く押した・2本）。LEFT・RIGHT・CLOSE の時、呼ぶ側はその叩きをクリックにしない。
     * 引き出していれば PULLED（HALF を超えて出ていた＝開き切る）か BACK（閉じる）。
     */
    public int up(long t) {
        if (pulling) return shown > HALF ? PULLED : BACK;
        boolean tap = !many && t - at <= TAP_MS && travel <= slop;
        if (!tap) return NONE;
        if (side != NONE) return side;
        return open ? CLOSE : NONE;
    }

    // ---- ボタンのパネルの並び（パネルの中の割合・{左, 上, 右, 下} を 0〜1 で）

    /**
     * パネルに入れる部品と場所。横のスマホでパネルは画面の幅の半分ほど。帯（スクロール）はパネルのパッド側の端の縦の列。
     * 文字の欄はパネルから出してパッドの一番上のバーへ（パネルは上のバーの下から出る＝欄はいつも見える）。
     */
    public static final String[] DRAWER_IDS = {"left", "hold", "right", "enter", "backspace", "esc", "zenkaku",
            "shift", "ctrl", "tab", "alttab", "k_left", "k_up", "k_down", "k_right", "strip"};

    /**
     * 部品の場所（パネルの内側の割合）。side＝パネルが出てきた側（LEFT＝左から・帯は右端＝パッド側）。
     * 行: 左／押しまま／右（1.3）・Enter 消す Esc 半/全（1）・Shift Ctrl Tab 切替（1）・← ↑ ↓ →（1）。
     */
    public static float[] drawerRect(String id, int side) {
        return drawerRect(id, side, ORDER, STRIP_FRAC);
    }

    // ---- パネルの大きさ（⚙）とボタンの並び（⚙ の並べ替え）

    /** パネルの中のボタンの段（1段目は 3 つ・ほかは 4 つ）と高さの割合。段の形は変えない（中身のボタンだけ入れ替える）。 */
    public static final int[] ROW_SIZES = {3, 4, 4, 4};
    public static final float[] ROW_WEIGHTS = {1.3f, 1, 1, 1};
    /** 最初の並び（マス目の順＝左上から右へ・段ごと）。スクロールの帯（strip）は入れ替えない（いつもパネルのパッド側の端）。 */
    public static final String[] ORDER = {"left", "hold", "right", "enter", "backspace", "esc", "zenkaku",
            "shift", "ctrl", "tab", "alttab", "k_left", "k_up", "k_down", "k_right"};
    public static final float STRIP_FRAC = 0.16f;
    /**
     * ボタンの下限（dp・押せる大きさ・手が汚れていても押せる 44dp より少し大きく＝「押しまま」の4字がどのマス目に入れ替えても 9sp 以上で入る
     * Layout.minDp("hold") の 48dp）。スクロールの帯の幅の下限。ボタンの間（Style.GAP）とパネルの内の余白（片側）。
     */
    public static final int MIN_KEY_DP = 48, MIN_STRIP_DP = 48, GAP_DP = 6, INSET_DP = 8;
    /** パネルの各段の上に取る見出し（クリック・ホールド／基本キー…）の高さ（dp）。 */
    public static final int HEAD_DP = 13;
    /** 大きさの段（今の大きさに対する %）。 */
    public static final int[] SCALES = {70, 80, 90, 100, 110, 120, 130};
    public static final int SCALE_DEFAULT = 3;

    public static int clampScale(int i) {
        return i >= 0 && i < SCALES.length ? i : SCALE_DEFAULT;
    }

    /** 帯の幅の割合（パネルの内の幅 iwDp に対して・帯が 48dp を切らないよう、細いパネルでは広げる）。 */
    public static float stripFrac(float iwDp) {
        return iwDp <= 0 ? STRIP_FRAC : Math.max(STRIP_FRAC, (MIN_STRIP_DP + GAP_DP) / iwDp);
    }

    /** ボタンが全部 MIN_KEY_DP 以上になるパネルの大きさの下限（dp・{幅, 高さ}）。 */
    public static float[] minPanelDp() {
        int cols = 0;
        for (int n : ROW_SIZES) cols = Math.max(cols, n);
        float keys = cols * (MIN_KEY_DP + GAP_DP);
        float iw = Math.max(keys / (1 - STRIP_FRAC), keys + MIN_STRIP_DP + GAP_DP);
        float sum = 0, least = Float.MAX_VALUE;
        for (float r : ROW_WEIGHTS) {
            sum += r;
            least = Math.min(least, r);
        }
        float ih = (MIN_KEY_DP + GAP_DP + HEAD_DP) * sum / least;   // 各段の上に見出し（HEAD_DP）の分を取るので、一番低い段のキーも 48dp を割らない
        return new float[]{(float) Math.ceil(iw + 2 * INSET_DP), (float) Math.ceil(ih + 2 * INSET_DP)};
    }

    /**
     * パネルの大きさ（dp・{幅, 高さ}）。awDp・ahDp＝パネルが出られる所（幅＝使える範囲・高さ＝上のバーの下から下の端まで）。
     * 100%＝古い版と同じ（横は幅の半分・400dp まで・高さは全部／縦は幅の 9 割・高さは全部）。
     * 幅は pct に比べて伸び縮み（幅の 95% まで）・高さは 100% を超えない（もう全部）＝小さくした時だけ縮む。下限（minPanelDp）より小さくしない
     * （出られる所がもっと狭ければそれまで）。
     */
    public static float[] panelDp(float awDp, float ahDp, boolean land, int pct) {
        float base = land ? Math.min(awDp / 2, 400) : awDp * 0.9f;
        float[] mn = minPanelDp();
        float w = base * pct / 100f, hh = ahDp * Math.min(1f, pct / 100f);
        w = Math.max(Math.min(mn[0], awDp), Math.min(w, awDp * 0.95f));
        if (pct <= 100) w = Math.min(w, Math.max(base, Math.min(mn[0], awDp)));   // 小さくした時に今より大きくならない
        hh = Math.max(Math.min(mn[1], ahDp), Math.min(hh, ahDp));
        return new float[]{w, hh};
    }

    /** 並びを読む（「,」区切りの部品の名前）。ORDER と同じ部品がちょうど1つずつでなければ（壊れた・古い・知らない名前）最初の並び。 */
    public static String[] parseOrder(String s) {
        if (s == null) return ORDER.clone();
        String[] p = s.split(",", -1);
        if (p.length != ORDER.length) return ORDER.clone();
        java.util.Set<String> want = new java.util.HashSet<>(java.util.Arrays.asList(ORDER)), seen = new java.util.HashSet<>();
        for (String x : p) if (!want.contains(x) || !seen.add(x)) return ORDER.clone();
        return p;
    }

    public static String orderString(String[] o) {
        StringBuilder b = new StringBuilder();
        for (int i = 0; i < o.length; i++) b.append(i > 0 ? "," : "").append(o[i]);
        return b.toString();
    }

    /** i 番と j 番のマス目のボタンを入れ替えた新しい並び（元は変えない）。範囲の外なら写しを返すだけ。 */
    public static String[] swap(String[] o, int i, int j) {
        String[] n = o.clone();
        if (i < 0 || j < 0 || i >= n.length || j >= n.length) return n;
        String t = n[i];
        n[i] = n[j];
        n[j] = t;
        return n;
    }

    /** マス目の場所（パネルの内側の割合・{左, 上, 右, 下}）。cell＝並びの番号（0〜14）。sf＝帯の幅の割合。 */
    public static float[] cellRect(int cell, int side, float sf) {
        float mainL = side == LEFT ? 0 : sf, mainR = side == LEFT ? 1 - sf : 1;
        float sum = 0;
        for (float r : ROW_WEIGHTS) sum += r;
        float y = 0;
        int k = 0;
        for (int r = 0; r < ROW_SIZES.length; r++) {
            float rh = ROW_WEIGHTS[r] / sum;
            if (cell < k + ROW_SIZES[r]) {
                float cw = (mainR - mainL) / ROW_SIZES[r];
                float l = mainL + (cell - k) * cw;
                return new float[]{l, y, l + cw, y + rh};
            }
            k += ROW_SIZES[r];
            y += rh;
        }
        return null;
    }

    /**
     * 部品の場所（パネルの内側の割合）。side＝パネルが出てきた側（LEFT＝左から・帯は右端＝パッド側）。order＝ボタンの並び（parseOrder 済み）・sf＝帯の幅の割合。
     * パネルに入れない部品（文字の欄など）は null。
     */
    public static float[] drawerRect(String id, int side, String[] order, float sf) {
        if (id.equals("strip")) return side == LEFT ? new float[]{1 - sf, 0, 1, 1} : new float[]{0, 0, sf, 1};
        for (int i = 0; i < order.length; i++) if (order[i].equals(id)) return cellRect(i, side, sf);
        return null;
    }
}
