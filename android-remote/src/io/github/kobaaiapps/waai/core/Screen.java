package io.github.kobaaiapps.waai.core;

import java.util.regex.Pattern;

/**
 * PC の画面をスマホに映して触る。Android に頼らない部分。
 * - 行: スマホ→PC「view &lt;受けた画像の番号&gt; app|full|off &lt;質&gt; &lt;幅&gt;」（1 秒ごと・画像を受けるたび）・「tap &lt;画像の番号&gt; &lt;x&gt; &lt;y&gt; l|r」。
 *   PC→スマホ「frame &lt;番号&gt; &lt;幅&gt; &lt;高さ&gt; &lt;base64 の JPEG&gt;」・「tapped &lt;番号&gt; ok|old|out|moved|fail」（どちらも署名付き＝Link が確かめる）。
 * - {@link View}: 画像をパネルに収める・2本指で拡げる／寄せる・動かす・パネルの上の位置 → 画像の上の位置（画像の外は null＝押さない）。
 * - {@link Gest}: 1本で叩く＝左・長押し＝右・1本でなぞる＝スクロール・2本＝拡大縮小と移動（その間はクリックしない）。
 */
public final class Screen {
    private Screen() {
    }

    /**
     * パネル（帯と画像）の余白 {左, 上, 右, 下}。
     * バー（ナビ・状態）と穴（カメラの切り欠き）は避け、映す間は和紙の余白 pd を足さない（スマホの端まで PC の画像）。
     * overHole＝⚙「カメラの穴の所にも画像を出す」（映す間・左右の穴だけ＝横向きの穴。上下の穴は帯の文字の欄に掛かるので避ける）。
     * 映す間もバー（ナビ）の見えている側は和紙の余白を残す（ナビの真横にボタンのパネルの引き出す帯が付くと、ナビを押し損ねてパネルが開く＝以前の苦情）。
     * 映す間は画面の角の丸み（corner＝角に掛からない幅）より内へ。sys・cut は insets の {左, 上, 右, 下}。
     */
    public static int[] boardPad(boolean mirror, boolean overHole, int[] sys, int[] cut, int pd, int corner) {
        int[] r = new int[4];
        for (int i = 0; i < 4; i++) {
            boolean side = i == 0 || i == 2;
            int hole = mirror && overHole && side ? 0 : cut[i];
            r[i] = Math.max(sys[i], hole) + (!mirror || sys[i] > 0 ? pd : 0);
            if (mirror) r[i] = Math.max(r[i], corner);
        }
        return r;
    }

    /** 穴の帯のボタンの大きさ・間の上限と下限（dp）・帯の縁との間の下限・穴との間（「44dp・間 6dp で押し違えた」＝44dp・間 10dp より小さくしない）。 */
    public static final int HOLE_MAX_DP = 52, HOLE_MIN_DP = 44, HOLE_GAP_MAX_DP = 14, HOLE_GAP_MIN_DP = 10, HOLE_EDGE_DP = 2, HOLE_AROUND_DP = 4;
    /**
     * 44dp・間 10dp で帯に入らない時だけ、帯の中に限ってここまで縮めてよい。
     * 目安は 36dp・間 7dp だったが、スマホ（1.8375px/dp・切り欠きの上の区間 297px）は 36dp（66px）×4＋間 7dp（13px）×3＝303px で入らない＝
     * 35dp（64px）×4＋13px×3＝295px で入る所まで下げた。
     */
    public static final int HOLE_SMALL_MIN_DP = 35, HOLE_SMALL_GAP_MIN_DP = 7;

    /** 穴の帯の側（insets の displayCutout {左, 上, 右, 下}）＝左だけなら 0・右だけなら 2・無い／両方／上下は -1（今の並び）。 */
    public static int holeSide(int[] cut) {
        if (cut == null) return -1;
        if (cut[0] > 0 && cut[2] <= 0) return 0;
        if (cut[2] > 0 && cut[0] <= 0) return 2;
        return -1;
    }

    /**
     * 映す間の隅のボタン n 個を、カメラの穴の帯へ縦 1 列に置く場所。帯の幅の真ん中に、上から順に詰め、穴（矩形の上下に HOLE_AROUND_DP 広げた所）を
     * またぐ所で切って穴の下へ続ける。大きさは 52dp（帯の幅−縁の間まで）から 44dp まで、間は 14dp から 10dp まで縮めて、全部入る最初の形。
     * それで入らない時だけ、44dp 未満〜HOLE_SMALL_MIN_DP・間 10dp〜HOLE_SMALL_GAP_MIN_DP の中で全部入る一番大きい形（帯の中だけの小さい形）。
     * band＝帯の {左, 上, 右, 下}・holes＝穴の矩形（同じ座標・px）・d＝1dp の px。返りは上から順の {左, 上, 右, 下}。入らなければ null（今の並びのまま）。
     */
    public static int[][] holeCol(int[] band, int[][] holes, float d, int n) {
        if (band == null || n <= 0 || d <= 0) return null;
        int bw = band[2] - band[0], edge = Math.round(HOLE_EDGE_DP * d), around = Math.round(HOLE_AROUND_DP * d);
        int sMin = Math.round(HOLE_MIN_DP * d), gMin = Math.round(HOLE_GAP_MIN_DP * d);
        int sMax = Math.min(Math.round(HOLE_MAX_DP * d), bw - 2 * edge), gMax = Math.round(HOLE_GAP_MAX_DP * d);
        int sSmall = Math.round(HOLE_SMALL_MIN_DP * d), gSmall = Math.round(HOLE_SMALL_GAP_MIN_DP * d);
        if (sMax < sSmall) return null;
        // 帯に掛かる穴を上下に広げて、帯の縦の区間から除く（残りの区間＝上から順）
        java.util.List<int[]> cut = new java.util.ArrayList<>();
        if (holes != null) for (int[] h : holes) {
            if (h == null || h[2] <= band[0] || h[0] >= band[2] || h[3] <= h[1]) continue;
            cut.add(new int[]{h[1] - around, h[3] + around});
        }
        java.util.Collections.sort(cut, new java.util.Comparator<int[]>() {   // android.jar で組む＝ラムダは使わない
            public int compare(int[] a, int[] b) {
                return Integer.compare(a[0], b[0]);
            }
        });
        java.util.List<int[]> segs = new java.util.ArrayList<>();
        int y = band[1];
        for (int[] c : cut) {
            if (c[0] > y) segs.add(new int[]{y, Math.min(c[0], band[3])});
            y = Math.max(y, c[1]);
        }
        if (y < band[3]) segs.add(new int[]{y, band[3]});
        for (int s = sMax; s >= sMin; s--) {
            for (int g = gMax; g >= gMin; g--) {
                int[][] r = fillCol(segs, band[0] + (bw - s) / 2, s, g, n);
                if (r != null) return r;
            }
        }
        // 帯の中だけの小さい形（44dp 未満・間は 10dp から縮める）。44dp で入るスマホ（スマホ）はここへ来ない
        for (int s = Math.min(sMax, sMin - 1); s >= sSmall; s--) {
            for (int g = gMin; g >= gSmall; g--) {
                int[][] r = fillCol(segs, band[0] + (bw - s) / 2, s, g, n);
                if (r != null) return r;
            }
        }
        return null;
    }

    private static int[][] fillCol(java.util.List<int[]> segs, int x, int s, int g, int n) {
        int[][] r = new int[n][];
        int i = 0;
        for (int[] seg : segs) {
            int y = seg[0];
            while (i < n && y + s <= seg[1]) {
                r[i++] = new int[]{x, y, x + s, y + s};
                y += s + g;
            }
            if (i == n) return r;
        }
        return null;
    }

    /**
     * 角Rの幾何回避とノッチ上下の隙間・ボタン間の隙間の完全統一版 holeCol。
     * 既存の 4 引数 holeCol(...) は v174 試験互換のため維持する。
     */
    public static int[][] holeColEven(int[] band, int[][] holes, float d, int n, int rTop, int rBot, int padTop, int padBot) {
        if (band == null || n <= 0 || d <= 0) return null;
        padTop = Math.max(0, padTop);
        padBot = Math.max(0, padBot);
        int bw = band[2] - band[0], edge = Math.round(HOLE_EDGE_DP * d);
        int sMin = Math.round(HOLE_MIN_DP * d), gMin = Math.round(HOLE_GAP_MIN_DP * d);
        int sMax = Math.min(Math.round(HOLE_MAX_DP * d), bw - 2 * edge), gMax = Math.round(HOLE_GAP_MAX_DP * d);
        int sSmall = Math.round(HOLE_SMALL_MIN_DP * d), gSmall = Math.round(HOLE_SMALL_GAP_MIN_DP * d);
        if (sMax < sSmall) return null;
        java.util.List<int[]> merged = mergeBandHoles(band, holes);
        int minEdge = Math.round(6 * d), minOut = Math.round(4 * d);
        for (int s = sMax; s >= sMin; s--) {
            int[][] r = tryHoleColEven(band, merged, bw, s, gMax, gMin, n, d, rTop, rBot, padTop, padBot, minEdge, minOut);
            if (r != null) return r;
        }
        for (int s = Math.min(sMax, sMin - 1); s >= sSmall; s--) {
            int[][] r = tryHoleColEven(band, merged, bw, s, gMin, gSmall, n, d, rTop, rBot, padTop, padBot, minEdge, minOut);
            if (r != null) return r;
        }
        return null;
    }

    private static java.util.List<int[]> mergeBandHoles(int[] band, int[][] holes) {
        java.util.List<int[]> raw = new java.util.ArrayList<>();
        if (holes != null) {
            for (int[] h : holes) {
                if (h == null || h[2] <= band[0] || h[0] >= band[2] || h[3] <= h[1]) continue;
                raw.add(new int[]{h[1], h[3]});
            }
        }
        java.util.Collections.sort(raw, new java.util.Comparator<int[]>() {   // android.jar で組む＝ラムダは使わない
            public int compare(int[] a, int[] b) {
                int c = Integer.compare(a[0], b[0]);
                return c != 0 ? c : Integer.compare(a[1], b[1]);
            }
        });
        java.util.List<int[]> merged = new java.util.ArrayList<>();
        for (int[] h : raw) {
            if (merged.isEmpty() || h[0] > merged.get(merged.size() - 1)[1]) {
                merged.add(new int[]{h[0], h[1]});
            } else {
                int[] last = merged.get(merged.size() - 1);
                last[1] = Math.max(last[1], h[1]);
            }
        }
        return merged;
    }

    /** 物理画面端からの角R退避量から、すでに下がっている pad 分を引いた安全余白を返す（二重引き算を防止）。 */
    private static int cornerClear(int radius, int e, int rb, int minEdge, int minOut, int pad) {
        int yWin = 0;
        if (radius > rb && e + rb < radius) {
            double dx = radius - e - rb;
            double eff = radius - rb;
            yWin = (int) Math.ceil(eff - Math.sqrt(Math.max(0, eff * eff - dx * dx)));
        }
        yWin = Math.max(yWin, minEdge);
        return Math.max(minOut, yWin - pad);
    }

    private static int[][] tryHoleColEven(int[] band, java.util.List<int[]> merged, int bw, int s, int gHi, int gLo,
            int n, float d, int rTop, int rBot, int padTop, int padBot, int minEdge, int minOut) {
        int e = (bw - s) / 2;
        int rb = Math.min(s / 2, Math.round(14 * d));
        int safeTop = cornerClear(rTop, e, rb, minEdge, minOut, padTop);
        int safeBot = cornerClear(rBot, e, rb, minEdge, minOut, padBot);
        int top0 = band[1] + safeTop, bot0 = band[3] - safeBot;
        if (top0 >= bot0) return null;
        java.util.List<int[]> mHoles = new java.util.ArrayList<>();
        boolean wideNotch = false;
        int wideTh = Math.round(120 * d);
        int wideTrimMax = Math.round(16 * d);
        for (int[] h : merged) {
            if (h[1] > top0 && h[0] < bot0) {
                int span = h[1] - h[0];
                if (span >= wideTh) {
                    wideNotch = true;
                    int trim = Math.min(wideTrimMax, span / 6);
                    mHoles.add(new int[]{h[0] + trim, h[1] - trim});
                } else {
                    mHoles.add(h);
                }
            }
        }
        int x = band[0] + e;
        int gStart = wideNotch ? Math.min(gHi, Math.max(gLo, Math.round(8 * d))) : gHi;
        for (int g = gStart; g >= gLo; g--) {
            if (mHoles.isEmpty()) {
                int total = n * s + (n - 1) * g;
                if (total <= bot0 - top0) {
                    int y0 = top0 + (bot0 - top0 - total) / 2;
                    int[][] r = new int[n][];
                    for (int i = 0; i < n; i++) {
                        int y = y0 + i * (s + g);
                        r[i] = new int[]{x, y, x + s, y + s};
                    }
                    return r;
                }
            } else if (mHoles.size() == 1) {
                int hTop = Math.max(top0, mHoles.get(0)[0]);
                int hBot = Math.min(bot0, mHoles.get(0)[1]);
                int lTop = hTop - top0, lBot = bot0 - hBot;
                int bestK = -1, bestDiff = Integer.MAX_VALUE, bestSlack = Integer.MIN_VALUE;
                for (int k = 0; k <= n; k++) {
                    int needTop = k > 0 ? k * s + k * g : 0;
                    int needBot = (n - k) > 0 ? (n - k) * s + (n - k) * g : 0;
                    if (needTop > lTop || needBot > lBot) continue;
                    int diff = Math.abs(k - (n - k));
                    int slack = Math.min(lTop - needTop, lBot - needBot);
                    if (bestK < 0 || diff < bestDiff || (diff == bestDiff && slack > bestSlack)) {
                        bestK = k;
                        bestDiff = diff;
                        bestSlack = slack;
                    }
                }
                if (bestK >= 0) {
                    int[][] r = new int[n][];
                    for (int i = 0; i < bestK; i++) {
                        int y = hTop - g - (bestK - i) * s - (bestK - 1 - i) * g;
                        r[i] = new int[]{x, y, x + s, y + s};
                    }
                    for (int i = bestK; i < n; i++) {
                        int j = i - bestK;
                        int y = hBot + g + j * (s + g);
                        r[i] = new int[]{x, y, x + s, y + s};
                    }
                    return r;
                }
            } else {
                java.util.List<int[]> segs = new java.util.ArrayList<>();
                int prev = top0;
                for (int m = 0; m < mHoles.size(); m++) {
                    int ht = mHoles.get(m)[0] - g;
                    if (ht > prev) segs.add(new int[]{prev, Math.min(ht, bot0)});
                    prev = Math.max(prev, mHoles.get(m)[1] + g);
                }
                if (prev < bot0) segs.add(new int[]{prev, bot0});
                int[][] r = fillCol(segs, x, s, g, n);
                if (r != null) return r;
            }
        }
        return null;
    }

    /** 角の丸み（半径 radius）に四角のボタンが掛からない、端からの幅（radius×(1−1/√2) を切り上げ）。 */
    public static int cornerSafe(int radius) {
        return radius <= 0 ? 0 : (int) Math.ceil(radius * (1 - Math.sqrt(0.5)));
    }

    public static final String[] MODES = {"app", "full"};
    public static final String[] MODE_NAMES = {"Claude のウィンドウ", "画面全体"};
    /** 画質の段: {JPEG の質, 長い辺の上限 px}。既定はふつう（1280px）。 */
    // 最高＝2240px（スマホの横幅 2246px に合わせ引き伸ばしを無くす・
    // PC のウィンドウは 2880px）。PC のサーバーは 2560px まで受ける＝PC 側は変えない。
    public static final int[][] QUALITY = {{45, 960}, {60, 1280}, {80, 1600}, {82, 2240}};
    public static final String[] QUALITY_NAMES = {"軽い", "ふつう", "細かい", "最高"};

    /** 次の段（最高の次は軽いへ戻る）＝「画面」のボタンの長押し。 */
    public static int nextQ(int q) {
        return (clampQ(q) + 1) % QUALITY.length;
    }
    public static final int DEFAULT_Q = 2;   // 細かい
    /** view を言い直す間（PC は SCREEN_WANT_S＝2.5 秒来なければ止める）。 */
    public static final long WANT_EVERY_MS = 1000;
    public static final float MAX_ZOOM = 6f;
    public static final long LONG_MS = 500;

    public static int clampQ(int q) {
        return Math.max(0, Math.min(QUALITY.length - 1, q));
    }

    public static String mode(String m) {
        return "full".equals(m) ? "full" : "app";
    }

    /**
     * サーバーの「mons 2,1*」＝PC の画面の並び（左から・番号・* は主の画面）。
     * 「画面全体」で映す時、選んだ番号の画面を「full:N」で頼む（サーバーが caps mons を言う時だけ）。1 枚の PC は「mons -」（替えるボタンを出さない）。
     */
    public static final class Mons {
        public final int[] nums;   // 左からの画面の番号
        public final int prim;     // 主の画面の並びの位置（無ければ 0）

        Mons(int[] nums, int prim) {
            this.nums = nums;
            this.prim = prim;
        }

        /** 「-」＝1 枚・「2,1*」＝並び。形が違えば null（読み飛ばす）。 */
        public static Mons parse(String s) {
            if ("-".equals(s)) return NO_MONS;
            if (s == null || !Pattern.matches("[1-9]\\d?\\*?(,[1-9]\\d?\\*?){1,15}", s)) return null;
            String[] p = s.split(",");
            int[] n = new int[p.length];
            int prim = -1;
            for (int i = 0; i < p.length; i++) {
                boolean star = p[i].endsWith("*");
                n[i] = Integer.parseInt(star ? p[i].substring(0, p[i].length() - 1) : p[i]);
                for (int j = 0; j < i; j++) if (n[j] == n[i]) return null;
                if (star) {
                    if (prim >= 0) return null;
                    prim = i;
                }
            }
            return new Mons(n, Math.max(0, prim));
        }

        /** 替えるボタンを出すか（2 枚以上）。 */
        public boolean many() {
            return nums.length >= 2;
        }

        public int indexOf(int n) {
            for (int i = 0; i < nums.length; i++) if (nums[i] == n) return i;
            return -1;
        }

        /** 今映している画面の並びの位置（選んだ番号が無い＝抜いた・選んでいない時は主の画面＝サーバーと同じ戻し方）。 */
        public int shown(int want) {
            int i = indexOf(want);
            return i >= 0 ? i : prim;
        }

        /** ボタンを押した時の次の画面の番号（左から右・最後の次は最初）。 */
        public int next(int want) {
            return nums.length == 0 ? 0 : nums[(shown(want) + 1) % nums.length];
        }

        /** ボタンの字「2/3」（左から何枚目／全部）。 */
        public String label(int want) {
            return (shown(want) + 1) + "/" + nums.length;
        }
    }

    public static final Mons NO_MONS = new Mons(new int[0], 0);

    /** view の範囲。画面全体で、サーバーが並びを知らせ（2 枚以上）、選んだ番号がその中にある時だけ「full:N」。ほかは今まで通り。 */
    public static String monMode(String mode, Mons m, int want) {
        return "full".equals(mode) && m != null && m.many() && m.indexOf(want) >= 0 ? "full:" + want : mode;
    }

    public static String view(long ack, String mode, int q) {
        return view(ack, mode, q, null, 0);
    }

    /**
     * view の6つ目に s（止まった画面の仕上げの1枚）を言うか。⚙ が入（on）でサーバーが caps still を
     * 言い、USB・拠点の網の住所（Tailscale でない＝viaTs が偽）・スマホが Wi-Fi にいる（near＝w）・サーバーが caps slowstill を言う（モバイルの仕上げを
     * 軽くする）のどれかの時だけ。古いサーバーはモバイルでも重い1枚（質 90・止まって 0.3 秒・撮り直し 10 秒）を送る＝言わない。
     */
    public static boolean askStill(boolean on, boolean stillOk, boolean usb, boolean viaTs, boolean near, boolean slowOk) {
        return on && stillOk && (usb || !viaTs || near || slowOk);
    }

    /**
     * 1回のなぞりでスマホが送った量（1/120 段・縦横の絶対値の和）の並び。
     * 指を離した時に「回数・合計・最初・中央・最大・跳ねた回（中央の 1.6 倍を越えた回）」を1行に（RemoteActivity が logcat へ）。
     */
    public static final class ScrollStats {
        private final int[] a = new int[256];
        private int n;
        private long sum;

        public void reset() {
            n = 0;
            sum = 0;
        }

        public void add(int amount) {
            sum += amount;
            if (n < a.length) a[n++] = amount;
        }

        /** 3回未満（叩きのぶれ等）なら null。 */
        public String summary() {
            if (n < 3) return null;
            int[] s = java.util.Arrays.copyOf(a, n);
            java.util.Arrays.sort(s);
            int med = s[n / 2];
            int spikes = 0;
            for (int i = 0; i < n; i++) if (a[i] * 10 > med * 16) spikes++;
            return "scroll-sum n=" + n + " sum=" + sum + " first=" + a[0] + " med=" + med + " max=" + s[n - 1] + " spikes=" + spikes;
        }
    }

    /** 動画を受けられるスマホの view（v＝動画で・vk＝鍵の画像をください）。v が null なら今までの形（古いサーバーへ）。 */
    public static String view(long ack, String mode, int q, String v) {
        return view(ack, mode, q, v, 0);
    }

    /** fit＝スマホで画像が占める点の数（長い辺・拡大を含む・0 以下は知らない）。 */
    public static String view(long ack, String mode, int q, String v, int fit) {
        return view(ack, mode, q, v, fit, false);
    }

    /**
     * onWifi＝スマホは Wi-Fi にいる（6つ目 w）。
     * サーバーが caps net を言った時だけ・動画（v・vk）の時だけ付ける（古いサーバーは 6つ目を断る）。
     */
    public static String view(long ack, String mode, int q, String v, int fit, boolean onWifi) {
        return view(ack, mode, q, v, fit, onWifi, false);
    }

    /**
     * 6つ目は印の並び（w＝Wi-Fi にいる・s＝仕上げの1枚を受ける＝サーバーが caps still を言った時だけ）。動画の時だけ付ける。
     */
    public static String view(long ack, String mode, int q, String v, int fit, boolean onWifi, boolean still) {
        return view(ack, mode, q, v, fit, onWifi, still, 0);
    }

    /** big＝最高の段の上限を上げる（USB・caps big・戻し手が戻せる長い辺・動画の時だけ・0＝今まで通り）。 */
    public static String view(long ack, String mode, int q, String v, int fit, boolean onWifi, boolean still, int big) {
        int[] qq = QUALITY[clampQ(q)];
        boolean video = "v".equals(v) || "vk".equals(v);
        // monMode の「full:N」はそのまま（ほかは今まで通り app か full）
        String m = mode != null && Pattern.matches("full:[1-9]\\d?", mode) ? mode : mode(mode);
        String s = "view " + Math.max(0, ack) + " " + m + " " + qq[0] + " " + maxLong(q, fit, video ? big : 0);
        if (!video) return s;
        String f = (onWifi ? "w" : "") + (still ? "s" : "");
        return s + " " + v + (f.isEmpty() ? "" : " " + f);
    }

    /** 下の値（これより小さくは頼まない）と刻み。 */
    public static final int FIT_MIN = 640, FIT_STEP = 64;
    /** 使う fit を替える落ち着きの時間（上げるのは早く＝拡大して字を読む・下げるのは遅く＝帯の出入りで行き来しない）。 */
    public static final long FIT_UP_MS = 400, FIT_DOWN_MS = 3000;

    /**
     * 前に使った fit（スマホの設定に控えた値）を開いた時の最初の値に。
     * 刻みに乗った FIT_MIN〜4096 の値だけ（壊れた値・古い形は 0＝今まで通り画像を見てから決める）。違えば nextFit が直す。
     */
    public static int seedFit(int saved) {
        return saved >= FIT_MIN && saved <= 4096 && saved % FIT_STEP == 0 ? saved : 0;
    }

    /**
     * 使う fit を決める。今の値 used から want へ替えるのは、2 刻み（128px）以上離れて、上げる時は 0.4 秒・
     * 下げる時は 3 秒同じ値が続いた時だけ（PC の画像の縦横の比の丸めで 1px 動いて 64 の境目を行き来しない・拡大の度に作り直さない）。
     * used が 0（まだ無い）なら 0.4 秒で want。want が 0 以下なら今のまま。
     */
    public static int nextFit(int used, int want, long stableMs) {
        if (want <= 0) return used;
        if (used <= 0) return stableMs >= FIT_UP_MS ? want : used;
        if (want >= used + 2 * FIT_STEP && stableMs >= FIT_UP_MS) return want;
        if (want <= used - 2 * FIT_STEP && stableMs >= FIT_DOWN_MS) return want;
        return used;
    }

    /**
     * 戻し手が画像を面へ渡してから、その画像が画面の合成へ渡るまで
     * （GL＝描いて出し終えた時・TextureView＝面が更新されて画面のスレッドが描く時＝この後の描画のスレッドの分は入らない）。
     * 番号は SurfaceTexture の時刻（戻し手の presentationTimeUs×1000＝番号×10^6 ns）から。スレッドをまたぐ＝synchronized。
     */
    public static final class ShowLag {
        private static final int KEEP = 64;
        private final long[] ids = new long[KEEP], at = new long[KEEP];
        private int next;
        private final java.util.ArrayList<Long> lags = new java.util.ArrayList<>();
        private String path = "";

        /** 戻すスレッド: 番号 id の画像を面へ渡した（ns・System.nanoTime）。 */
        public synchronized void released(long id, long tNs) {
            ids[next] = id;
            at[next] = tNs;
            next = (next + 1) % KEEP;
        }

        /** GL のスレッド・画面のスレッド: 番号 id の画像を出した（ns）。gl＝GL の面。知らない番号は数えない。 */
        public synchronized void presented(long id, long tNs, boolean gl) {
            path = gl ? "gl" : "tv";
            for (int i = 0; i < KEEP; i++) {
                if (ids[i] == id && at[i] != 0) {
                    if (tNs >= at[i] && lags.size() < 4000) lags.add(tNs - at[i]);
                    at[i] = 0;   // 同じ画像を二度数えない
                    return;
                }
            }
        }

        /**
         * TextureView の
         * onSurfaceTextureUpdated は画面のスレッドで呼ばれ、その時の SurfaceTexture の時刻は前に取り込んだ画像の物（新しい画像は後で描画のスレッドが
         * 取り込む）＝その時までに面へ渡した一番新しい画像で数える（描画のスレッドが取り込むのはそれ）。
         */
        public synchronized void presentedLatest(long tNs, boolean gl) {
            path = gl ? "gl" : "tv";
            int best = -1;
            for (int i = 0; i < KEEP; i++) {
                if (at[i] != 0 && at[i] <= tNs && (best < 0 || ids[i] > ids[best])) best = i;
            }
            if (best < 0) return;
            if (lags.size() < 4000) lags.add(tNs - at[best]);
            long seen = ids[best];
            for (int i = 0; i < KEEP; i++) {
                if (ids[i] <= seen) at[i] = 0;   // それより古い画像は飛ばされた＝後で拾わない
            }
        }

        /** 5 秒の行に付ける「・show=中央 ms（面）show_n=数」（無ければ空・読むと数え直す）。0.1 ms まで。 */
        public synchronized String note() {
            if (lags.isEmpty()) return "";
            java.util.Collections.sort(lags);
            long mid = lags.get(lags.size() / 2), top = lags.get(lags.size() - 1);
            String s = String.format(java.util.Locale.ROOT, " show=%.1f show_max=%.1f show_n=%d show_path=%s",
                    mid / 1e6, top / 1e6, lags.size(), path);
            lags.clear();
            return s;
        }
    }

    /** サーバーが view の幅に受ける上限（caps big の時）。 */
    public static final int BIG_MAX = 4096;

    /** 戻し手がその大きさを毎秒 30 枚で戻せるか（VideoDec が MediaCodecInfo で答える・試験は偽物）。 */
    public interface Fits {
        boolean ok(int w, int h);
    }

    /**
     * 縦横 aw:ah の画像で、戻し手が戻せる一番大きい長い辺（最高の段より上・FIT_STEP 刻みで BIG_MAX から下へ・偶数）。無ければ 0。
     */
    public static int bigLong(int aw, int ah, Fits f) {
        if (aw <= 0 || ah <= 0 || f == null) return 0;
        int top = QUALITY[QUALITY.length - 1][1];
        for (int L = BIG_MAX; L > top; L -= FIT_STEP) {
            int w = aw >= ah ? L : (int) ((long) L * aw / ah) & ~1;
            int h = aw >= ah ? (int) ((long) L * ah / aw) & ~1 : L;
            if (w >= 16 && h >= 16 && f.ok(w, h)) return L;
        }
        return 0;
    }

    /**
     * 仕上げの1枚を開く時の間引き（1・2・4・8）。画像の長い辺が、スマホで画像が占める点（fit・拡大を含む）の
     * 2 倍以上ある間は半分に開く（開くのが速く・軽い。拡大すると fit が大きくなり細かく開く）。fit を知らなければ 1。
     */
    public static int stillSample(int longSide, int fit) {
        int s = 1;
        if (fit <= 0) return 1;
        while (s < 8 && longSide / (s * 2) >= fit) s *= 2;
        return s;
    }

    /**
     * 面の上の px の四角 d（左・上・右・下）を GL の NDC の4点へ（左下・右下・左上・右上の x, y の順＝
     * TRIANGLE_STRIP・テクスチャの (0,0)(1,0)(0,1)(1,1) と並ぶ）。w・h は面の px。
     */
    public static float[] ndcQuad(float[] d, int w, int h) {
        float x0 = d[0] / w * 2 - 1, x1 = d[2] / w * 2 - 1;
        float top = 1 - d[1] / h * 2, bottom = 1 - d[3] / h * 2;
        return new float[]{x0, bottom, x1, bottom, x0, top, x1, top};
    }

    /**
     * 長い辺の上限＝画質の段の上限と、スマホで画像が占める点の数（拡大を含む）の小さい方（面の点より細かい字は見えない・
     * 戻し手と作り手の手間は点の数に比べる）。fit が 0 以下なら段の上限。FIT_STEP に切り上げ・下は FIT_MIN。
     */
    public static int maxLong(int q, int fit) {
        return maxLong(q, fit, 0);
    }

    /**
     * big＝最高の段で上限を big まで上げる（USB のサーバーが caps big を言い、戻し手が毎秒 30 枚で
     * 戻せる長い辺）。拡大していなければ fit（スマホで占める点）で今まで通り小さく・拡大すると原寸まで（PC は原寸より大きく撮らない）。
     */
    public static int maxLong(int q, int fit, int big) {
        int cap = QUALITY[clampQ(q)][1];
        if (clampQ(q) == QUALITY.length - 1 && big > cap) cap = Math.min(BIG_MAX, big);
        if (fit <= 0) return cap;
        int r = (fit + FIT_STEP - 1) / FIT_STEP * FIT_STEP;
        return Math.max(Math.min(FIT_MIN, cap), Math.min(cap, r));
    }

    public static String viewOff(long ack) {
        return "view " + Math.max(0, ack) + " off 0 0";
    }

    public static String tap(long fid, int x, int y, char b) {
        return "tap " + fid + " " + x + " " + y + " " + (b == 'r' ? 'r' : b == 'm' ? 'm' : 'l');   // m＝動かすだけ
    }

    /**
     * 受けた画像を JPEG から戻す担当の受け渡し。
     * 読む thread は画像を置いてすぐ次を読む（受けたと言う）・戻す thread は一番新しい物だけ取る（戻している間に来た古い画像は捨てる）。
     */
    public static final class Latest<T> {
        private T item;
        private int dropped;

        /** 置く（前の置きっぱなしは捨てた数に数える）。 */
        public synchronized void put(T t) {
            if (item != null) dropped++;
            item = t;
            notifyAll();
        }

        /** 一番新しい物を取る（無ければ ms まで待つ・来なければ null）。 */
        public synchronized T take(long ms) throws InterruptedException {
            long end = System.nanoTime() + ms * 1000000L;
            while (item == null) {
                long left = (end - System.nanoTime()) / 1000000L;
                if (left <= 0) return null;
                wait(left);
            }
            T t = item;
            item = null;
            return t;
        }

        public synchronized void clear() {
            item = null;
        }

        public synchronized boolean isEmpty() {
            return item == null;
        }

        /** 捨てた数（読むと 0 に戻す）。 */
        public synchronized int drainDropped() {
            int d = dropped;
            dropped = 0;
            return d;
        }
    }

    /** 映す各段の測り（5 秒ごとに1行の記録＝毎秒の枚数と、戻すミリ秒・受けてから描くまで）。 */
    public static final class Stats {
        public static final long EVERY_MS = 5000;
        private long start = -1;
        private int recv, shown, dropped, failed;
        private long bytes, decSum, decMax, lagSum, lagMax;
        private int w, h;

        public synchronized void recv(long now, int len) {
            if (start < 0) start = now;
            recv++;
            bytes += len;
        }

        /** 戻した（dec＝戻す ms・lag＝受けてから見せる番に置くまでの ms）。 */
        public synchronized void shown(long dec, long lag, int w, int h) {
            shown++;
            decSum += dec;
            decMax = Math.max(decMax, dec);
            lagSum += lag;
            lagMax = Math.max(lagMax, lag);
            this.w = w;
            this.h = h;
        }

        public synchronized void dropped(int n) {
            dropped += n;
        }

        public synchronized void failed() {
            failed++;
        }

        private int stills, stillSample;
        private long stillDecSum, stillDecMax, stillBytes;

        /** 仕上げの1枚を開いた（dec＝開く ms・len＝大きさ・sample＝間引き）。 */
        public synchronized void still(long dec, int len, int sample) {
            stills++;
            stillDecSum += dec;
            stillDecMax = Math.max(stillDecMax, dec);
            stillBytes += len;
            stillSample = sample;
        }

        public synchronized void reset() {
            start = -1;
            recv = shown = dropped = failed = stills = 0;
            bytes = decSum = decMax = lagSum = lagMax = stillDecSum = stillDecMax = stillBytes = 0;
        }

        /** EVERY_MS たっていれば1行（数え直す）・まだなら null。 */
        public synchronized String line(long now) {
            if (start < 0 || now - start < EVERY_MS) return null;
            double sec = (now - start) / 1000.0;
            String s = String.format(java.util.Locale.ROOT,
                    "画面: 毎秒 受け %.1f 枚・見せ %.1f 枚（捨て %d・開けず %d）・戻し 平均 %d ms 最大 %d ms・受けて見せるまで 平均 %d ms 最大 %d ms・%d KB/秒・%dx%d",
                    recv / sec, shown / sec, dropped, failed, shown > 0 ? decSum / shown : 0, decMax,
                    shown > 0 ? lagSum / shown : 0, lagMax, (long) (bytes / 1024 / sec), w, h);
            if (stills > 0) {
                s += String.format(java.util.Locale.ROOT, "・仕上げ %d 枚（開く 平均 %d ms 最大 %d ms・平均 %d KB・間引き 1/%d）",
                        stills, stillDecSum / stills, stillDecMax, stillBytes / 1024 / stills, stillSample);
            }
            reset();
            return s;
        }
    }

    /** 受けた画像（番号・PC の画像の大きさ・中身）。video＝H.264 の1枚（jpeg に Annex B の中身）・key＝鍵の画像。 */
    public static final class Frame {
        public final long id;
        public final int w, h;
        public final byte[] jpeg;
        public final boolean video, key;
        /** 止まった画面の仕上げの1枚（色を間引かない JPEG・次の動画の画像が来るまで上に重ねる・戻し手には触らない）。 */
        public final boolean still;

        Frame(long id, int w, int h, byte[] jpeg) {
            this(id, w, h, jpeg, false, false);
        }

        public Frame(long id, int w, int h, byte[] data, boolean video, boolean key) {
            this(id, w, h, data, video, key, false);
        }

        public Frame(long id, int w, int h, byte[] data, boolean video, boolean key, boolean still) {
            this.id = id;
            this.w = w;
            this.h = h;
            this.jpeg = data;
            this.video = video;
            this.key = key;
            this.still = still;
        }
    }

    /** 動画の1枚の頭（"vframe 番号 幅 高さ 鍵 長さ sha256"）。仕上げの1枚は同じ形で "still"（still＝true）。 */
    public static final class VHead {
        public final long id;
        public final int w, h, len;
        public final boolean key, still;
        public final String sha;

        VHead(long id, int w, int h, boolean key, int len, String sha, boolean still) {
            this.id = id;
            this.w = w;
            this.h = h;
            this.key = key;
            this.len = len;
            this.sha = sha;
            this.still = still;
        }
    }

    /** 1 枚の動画の上限（鍵の画像でも 1MB 前後・余裕を持たせる）。 */
    public static final int VMAX = 8 * 1024 * 1024;
    private static final Pattern HEX64 = Pattern.compile("[0-9a-f]{64}");

    /** "vframe 3 1600 1000 1 52314 &lt;sha256&gt;"（印を除いた本文）→ VHead。形が違えば null（流れが読めない＝切る）。 */
    public static VHead vhead(String body) {
        String[] p = body.split(" ");
        boolean still = p.length > 0 && p[0].equals("still");   // 仕上げの1枚（色を間引かない JPEG）
        if (p.length != 7 || !(p[0].equals("vframe") || still) || !NUM.matcher(p[1]).matches() || !SMALL.matcher(p[2]).matches()
                || !SMALL.matcher(p[3]).matches() || !(p[4].equals("0") || p[4].equals("1")) || !p[5].matches("\\d{1,9}")
                || !HEX64.matcher(p[6]).matches()) return null;
        int w = Integer.parseInt(p[2]), h = Integer.parseInt(p[3]), len = Integer.parseInt(p[5]);
        if (w < 16 || h < 16 || w > 4096 || h > 4096 || len < 1 || len > VMAX) return null;
        return new VHead(Long.parseLong(p[1]), w, h, p[4].equals("1") && !still, len, p[6], still);
    }

    /** 中身の sha256 が頭の値と同じか。 */
    public static boolean shaOk(VHead hd, byte[] data) {
        try {
            byte[] d = java.security.MessageDigest.getInstance("SHA-256").digest(data);
            StringBuilder sb = new StringBuilder(64);
            for (byte b : d) sb.append(String.format(java.util.Locale.ROOT, "%02x", b & 0xff));
            return java.security.MessageDigest.isEqual(sb.toString().getBytes(java.nio.charset.StandardCharsets.US_ASCII),
                    hd.sha.getBytes(java.nio.charset.StandardCharsets.US_ASCII));
        } catch (java.security.NoSuchAlgorithmException e) {
            return false;
        }
    }

    // ---- 仕上げの穴

    /** keep の行: 画像 fid を描く時、仕上げ sid の上に開ける穴（仕上げを撮ってから変わったマス）。マスは ow×oh（動画の画像の大きさ）を tile 角に切った物。 */
    public static final class Keep {
        public final long fid, sid;
        public final int ow, oh, tile;
        public final int[] tiles;   // マスの番号（小さい順・重なりなし・行の順＝r*cols+c）

        Keep(long fid, long sid, int ow, int oh, int tile, int[] tiles) {
            this.fid = fid;
            this.sid = sid;
            this.ow = ow;
            this.oh = oh;
            this.tile = tile;
            this.tiles = tiles;
        }

        public int cols() {
            return (ow + tile - 1) / tile;
        }

        public int rows() {
            return (oh + tile - 1) / tile;
        }
    }

    /** "keep 12 10 1600 900 32 0-2,1449"（印を除いた本文）→ Keep。形が違う・マスの外・番号が逆・sid が fid より後は null（読み飛ばす）。 */
    public static Keep keep(String body) {
        String[] p = body.split(" ");
        if (p.length != 7 || !p[0].equals("keep") || !NUM.matcher(p[1]).matches() || !NUM.matcher(p[2]).matches()
                || !SMALL.matcher(p[3]).matches() || !SMALL.matcher(p[4]).matches() || !SMALL.matcher(p[5]).matches()) return null;
        long fid = Long.parseLong(p[1]), sid = Long.parseLong(p[2]);
        int ow = Integer.parseInt(p[3]), oh = Integer.parseInt(p[4]), tile = Integer.parseInt(p[5]);
        if (sid < 1 || sid > fid || ow < 16 || oh < 16 || ow > 4096 || oh > 4096 || tile < 8 || tile > 128) return null;
        int n = ((ow + tile - 1) / tile) * ((oh + tile - 1) / tile);
        if (p[6].equals("-")) return new Keep(fid, sid, ow, oh, tile, new int[0]);
        String[] parts = p[6].split(",", -1);
        if (parts.length > n) return null;
        int[] lo = new int[parts.length], hi = new int[parts.length];
        int total = 0, last = -1;
        for (int j = 0; j < parts.length; j++) {
            String part = parts[j];
            int dash = part.indexOf('-');
            String a = dash < 0 ? part : part.substring(0, dash), b = dash < 0 ? part : part.substring(dash + 1);
            if (!SMALL.matcher(a).matches() || !SMALL.matcher(b).matches()) return null;
            int x = Integer.parseInt(a), y = Integer.parseInt(b);
            if (x <= last || y < x || y >= n) return null;
            lo[j] = x;
            hi[j] = y;
            total += y - x + 1;
            last = y;
        }
        int[] out = new int[total];   // マスの数ぶん作らない（穴のマスの数だけ）
        int k = 0;
        for (int j = 0; j < parts.length; j++) for (int i = lo[j]; i <= hi[j]; i++) out[k++] = i;
        return new Keep(fid, sid, ow, oh, tile, out);
    }

    /**
     * 穴の四角（パネルの px・{左, 上, 右, 下} を並べた配列）。マスは動画の px で 1px 広げ（拡大の補間・色の 4:2:0 のにじみ）、軸ごとの比で
     * 描く所 d {左, 上, 右, 下} へ写して外へ丸める。同じ行で横に続くマスは1つの四角につなぐ。
     */
    public static float[] holeRects(Keep k, float[] d) {
        int cols = k.cols();
        float sx = (d[2] - d[0]) / k.ow, sy = (d[3] - d[1]) / k.oh;
        float[] out = new float[k.tiles.length * 4];
        int n = 0, i = 0;
        while (i < k.tiles.length) {
            int t = k.tiles[i], r = t / cols, c0 = t % cols, c1 = c0, j = i + 1;
            while (j < k.tiles.length && k.tiles[j] == k.tiles[j - 1] + 1 && k.tiles[j] / cols == r) c1 = k.tiles[j++] % cols;
            float x0 = Math.max(0, c0 * k.tile - 1), y0 = Math.max(0, r * k.tile - 1);
            float x1 = Math.min(k.ow, (c1 + 1) * k.tile + 1), y1 = Math.min(k.oh, (r + 1) * k.tile + 1);
            out[n++] = (float) Math.floor(d[0] + x0 * sx);
            out[n++] = (float) Math.floor(d[1] + y0 * sy);
            out[n++] = (float) Math.ceil(d[0] + x1 * sx);
            out[n++] = (float) Math.ceil(d[1] + y1 * sy);
            i = j;
        }
        return java.util.Arrays.copyOf(out, n);
    }

    /** pickStill の答え: 仕上げを外す・今の仕上げを続ける・開き終えた仕上げに替える・前に並んだ古い画像（見せ方はそのまま）。 */
    public static final int PICK_NONE = 0, PICK_CUR = 1, PICK_READY = 2, PICK_SAME = 3;

    /**
     * 動画の画像 fid を描いた時、どの仕上げを見せるか（戻すスレッド）。cur＝見せている仕上げの番号（0＝無し）・ready＝開き終えて待っている
     * 仕上げの番号（0＝無し）・keeps＝その画像に付いた keep の仕上げの番号。開き終えた方に keep があれば替える（撮り直しの最中は
     * 古い方の keep も付く＝新しい方を開き終えるまで古い方を見せ続ける）。どちらの keep も無く、仕上げより後の画像なら外す。
     */
    public static int pickStill(long cur, long ready, long fid, long[] keeps) {
        if (ready != 0 && has(keeps, ready)) return PICK_READY;
        if (cur != 0 && has(keeps, cur)) return PICK_CUR;
        if (fid < Math.max(cur, ready)) return PICK_SAME;
        return PICK_NONE;
    }

    /** 開き終えた仕上げ ready を捨てるか（それより後の画像 fid に ready の keep が無い＝PC が終えた）。 */
    public static boolean readyGone(long ready, long fid, long[] keeps) {
        return ready != 0 && fid > ready && !has(keeps, ready);
    }

    private static boolean has(long[] a, long v) {
        if (a == null) return false;
        for (long x : a) if (x == v) return true;
        return false;
    }

    /** view に k（仕上げの穴を受ける・still の時だけ）と7つ目（見せている仕上げの番号・0＝無し）。keep が偽なら今まで通り。 */
    public static String view(long ack, String mode, int q, String v, int fit, boolean onWifi, boolean still, int big, boolean keep, long shown) {
        String s = view(ack, mode, q, v, fit, onWifi, still, big);
        boolean video = "v".equals(v) || "vk".equals(v);
        if (!keep || !still || !video) return s;
        return s + "k " + Math.max(0, shown);
    }

    /** 溜め場所に入れる物（動画か・鍵の画像か）。 */
    public interface Kind {
        /** 画像の番号（捨てた画像も受けた扱いにして PC へ言うため）。 */
        long id();

        boolean video();

        boolean key();

        /** 仕上げの1枚（動画の流れの途中の重ね画像＝並んでいる動画の画像を捨てない）。 */
        default boolean still() {
            return false;
        }
    }

    /**
     * 受けた画像を戻す担当へ渡す溜め場所。JPEG は1枚で画像になる＝一番新しい物だけ（前の物は捨てる）。
     * 動画は続きの画像が前の画像に頼る＝順に全部渡す。溜まりすぎ（MAX 枚）たら全部捨て、次の鍵の画像まで飛ばす（wantKey＝スマホは vk を言う）。
     * 捨てた画像の一番大きい番号を覚える（drainGone）＝戻す担当が受けたと言う番号に含める（PC が待ち続けない）。
     */
    public static final class FrameQ<T extends Kind> {
        public static final int MAX = 6;
        private final java.util.ArrayDeque<T> q = new java.util.ArrayDeque<>();
        private int dropped;
        private long gone;
        private boolean skipToKey, wantKey;

        private void drop(T t) {
            dropped++;
            gone = Math.max(gone, t.id());
        }

        private void dropAll() {
            for (T t : q) drop(t);
            q.clear();
        }

        /** 入れる。false＝入れずに捨てた（鍵の画像まで飛ばしている続きの画像）＝呼ぶ側がすぐ受けたと言う。 */
        public synchronized boolean put(T t) {
            if (!t.video()) {
                if (t.still()) {
                    // 仕上げの1枚は重ね画像＝並んでいる動画の画像は捨てない（捨てると続きの画像が壊れる）。前の JPEG・仕上げだけ
                    for (java.util.Iterator<T> it = q.iterator(); it.hasNext(); ) {
                        T o = it.next();
                        if (!o.video()) {
                            drop(o);
                            it.remove();
                        }
                    }
                } else {
                    dropAll();
                }
                q.add(t);
                notifyAll();
                return true;
            }
            if (q.size() >= MAX) {
                dropAll();
                skipToKey = wantKey = true;
            }
            if (skipToKey && !t.key()) {
                drop(t);
                return false;
            }
            if (t.key()) skipToKey = false;
            q.add(t);
            notifyAll();
            return true;
        }

        /** 捨てた画像の一番大きい番号（読むと 0 に戻す）。 */
        public synchronized long drainGone() {
            long g = gone;
            gone = 0;
            return g;
        }

        public synchronized T take(long ms) throws InterruptedException {
            long end = System.nanoTime() + ms * 1000000L;
            while (q.isEmpty()) {
                if (poked) {   // 起こされた（描く面が替わった）＝待たずに null（呼ぶ側が見直す）
                    poked = false;
                    return null;
                }
                long left = (end - System.nanoTime()) / 1000000L;
                if (left <= 0) return null;
                wait(left);
            }
            return q.poll();
        }

        private boolean poked;

        /** 待っている戻す担当を起こす（置いた画像が無くても take が null で戻る）。 */
        public synchronized void poke() {
            poked = true;
            notifyAll();
        }

        /** 戻す担当が「次は鍵の画像から」と決めた（戻し手を作り直した・戻せなかった）。 */
        public synchronized void needKey() {
            skipToKey = wantKey = true;
            java.util.Iterator<T> it = q.iterator();
            while (it.hasNext()) {
                T t = it.next();
                if (t.video() && !t.key()) {
                    it.remove();
                    drop(t);
                } else if (t.video()) {
                    skipToKey = false;
                    break;
                }
            }
        }

        /** 鍵の画像を頼むべきか（読むと戻す）。鍵の画像が来るまでは何度でも true を返し得る＝頼む間は呼ぶ側が決める。 */
        public synchronized boolean wantKey() {
            return wantKey && skipToKey;
        }

        /** 全部捨てる（新重1: 捨てた番号は drainGone に残す＝呼ぶ側が受けたと言える）。 */
        public synchronized void clear() {
            dropAll();
            skipToKey = wantKey = false;
        }

        public synchronized boolean isEmpty() {
            return q.isEmpty();
        }

        public synchronized int size() {
            return q.size();
        }

        public synchronized int drainDropped() {
            int d = dropped;
            dropped = 0;
            return d;
        }
    }

    private static final Pattern NUM = Pattern.compile("\\d{1,18}");
    private static final Pattern SMALL = Pattern.compile("\\d{1,5}");

    /** "frame 3 1280 720 &lt;base64&gt;"（印を除いた本文）→ Frame。形が違えば null。 */
    public static Frame frame(String body) {
        String[] p = body.split(" ");
        if (p.length != 5 || !p[0].equals("frame") || !NUM.matcher(p[1]).matches() || !SMALL.matcher(p[2]).matches()
                || !SMALL.matcher(p[3]).matches()) return null;
        int w = Integer.parseInt(p[2]), h = Integer.parseInt(p[3]);
        if (w < 1 || h < 1 || w > 4096 || h > 4096) return null;
        byte[] b;
        try {
            b = java.util.Base64.getDecoder().decode(p[4]);
        } catch (IllegalArgumentException e) {
            return null;
        }
        if (b.length == 0) return null;
        return new Frame(Long.parseLong(p[1]), w, h, b);
    }

    /**
     * 幅 maxW に収まらない行を「・」の所で
     * 折り返す（中黒は前の行の終わりに残す）。1つの語でも収まらない時はそのまま（呼ぶ側が字を小さくする）。
     */
    public static java.util.List<String> wrap(String s, java.util.function.ToDoubleFunction<String> width, double maxW) {
        java.util.List<String> out = new java.util.ArrayList<>();
        if (s == null || s.isEmpty()) return out;
        if (width.applyAsDouble(s) <= maxW) {
            out.add(s);
            return out;
        }
        String[] parts = s.split(Msg.t("usage.sep"));
        String cur = "";
        for (int i = 0; i < parts.length; i++) {
            String p = parts[i] + (i < parts.length - 1 ? Msg.t("usage.sep") : "");
            if (!cur.isEmpty() && width.applyAsDouble(cur + p) > maxW) {
                out.add(cur);
                cur = p;
            } else {
                cur += p;
            }
        }
        if (!cur.isEmpty()) out.add(cur);
        return out;
    }

    /** "tapped 3 moved" → {番号, 訳}。形が違えば null。 */
    public static Object[] tapped(String body) {
        String[] p = body.split(" ");
        if (p.length != 3 || !p[0].equals("tapped") || !NUM.matcher(p[1]).matches()) return null;
        if (!p[2].matches("ok|old|out|moved|fail|busy")) return null;
        return new Object[]{Long.parseLong(p[1]), p[2]};
    }

    /** 押さなかった訳のカード（ok と out は出さない＝out はスマホが先に止める）。 */
    public static String tappedNote(String code) {
        if ("busy".equals(code)) return Msg.t("scr.tap_busy");
        if ("moved".equals(code)) return Msg.t("scr.tap_moved");
        if ("old".equals(code)) return Msg.t("scr.tap_old");
        if ("fail".equals(code)) return Msg.t("scr.tap_fail");
        return null;
    }

    /**
     * 画像をパネルに収める（拡大していない時はパネルいっぱいに縦横比のまま・真ん中）。zoom は収めた大きさからの倍率（1〜MAX_ZOOM）・
     * cx, cy はパネルの真ん中に来る画像の上の位置（画像の px）。
     */
    /** zoom の千分率の幅（サーバーの ZOOM_MIN・ZOOM_MAX と同じ）。 */
    public static final int ZOOM_MIN = 250, ZOOM_MAX = 4000;

    /** 「peers <数>」「zoom <千分率>」の値（形が違えば -1＝読み飛ばす）。peers は 0〜99・zoom は ZOOM_MIN〜ZOOM_MAX。 */
    public static int zoomArg(String kind, String s) {
        if (s == null || !s.matches("\\d{1,4}")) return -1;
        int v = Integer.parseInt(s);
        if ("peers".equals(kind)) return v <= 99 ? v : -1;
        if ("zoom".equals(kind)) return v >= ZOOM_MIN && v <= ZOOM_MAX ? v : -1;
        return -1;
    }

    /**
     * パッドの2本指の広げ／狭めを貯めて、
     * 1% 以上になったら「zoom <千分率>」の行にする（細かく送りすぎない・送った分だけ貯めから引く＝合計の倍率はずれない）。
     */
    public static final class ZoomAcc {
        private double acc = 1;

        /** 倍率 f を足す。送る行（無ければ null）。 */
        public String add(float f) {
            if (!(f > 0) || Float.isInfinite(f)) return null;
            acc *= f;
            if (Math.abs(Math.log(acc)) < 0.01) return null;
            int milli = (int) Math.round(Math.max(ZOOM_MIN, Math.min(ZOOM_MAX, acc * 1000)));
            acc /= milli / 1000.0;
            return milli == 1000 ? null : "zoom " + milli;
        }

        public void reset() {
            acc = 1;
        }
    }

    public static final class View {
        public float vw, vh;      // パネルの大きさ（px）
        public int iw, ih;        // 画像の大きさ（PC の画像の px）
        public float zoom = 1, cx, cy;
        // 画像を置く範囲（パネルの px・既定はパネルの全部）。
        // 上のバー・ボタンと重ならないよう、映している間は帯の下から（拡大・移動・叩く位置の換算もこの範囲が基準）
        public float al, at, ar = -1, ab = -1;

        /** パネルの大きさが変わった。 */
        public void size(float w, float h) {
            vw = w;
            vh = h;
            clamp();
        }

        // キーボードの上の端（パネルの px・-1＝出ていない）。出ている間は画像を置く範囲の下をここまでにし、画像の大きさ（倍率）は変えず、
        // 前に見えていた所の下の端が新しい範囲の下の端（キーボードのすぐ上）に来るよう寄せる（Claude の入力欄は PC の画面の下）。
        // 上の方は拡大と同じく1本でなぞって見られる。閉じたら、その間に拡大・移動していなければ前の大きさ・所へ戻す。
        private float bl, bt, br = -1, bb = -1;   // 呼ぶ側が渡した範囲（キーボードで切る前）
        private float kbTop = -1;
        private boolean cut, kbMoved;
        private float kbZoom = 1, kbCx, kbCy;

        /** 画像を置く範囲（パネルの px）。 */
        public void area(float l, float t, float r, float b) {
            if (l == bl && t == bt && r == br && b == bb) return;
            bl = l;
            bt = t;
            br = r;
            bb = b;
            applyArea();
        }

        /** キーボードの上の端（パネルの px）・出ていなければ -1。 */
        public void keyboard(float top) {
            if (top == kbTop) return;
            kbTop = top;
            applyArea();
        }

        /** キーボードで範囲を切っている間か。 */
        public boolean keyboardCut() {
            return cut;
        }

        private void applyArea() {
            float fullB = bb < 0 ? vh : bb;
            boolean now = kbTop >= 0 && kbTop < fullB - 1;
            float nb = now ? Math.max(bt + 1, kbTop) : bb;
            if (bl == al && bt == at && br == ar && nb == ab && now == cut) return;
            float s0 = scale(), ah0 = ah();
            boolean was = cut;
            if (now && !was) {   // 出た＝前の大きさ・所を覚えておく
                kbZoom = zoom;
                kbCx = cx;
                kbCy = cy;
                kbMoved = false;
            }
            al = bl;
            at = bt;
            ar = br;
            ab = nb;
            cut = now;
            float f = fit();
            if (iw > 0 && ih > 0 && s0 > 0 && f > 0) {
                if (now) {   // 出ている（出た・高さが変わった）＝倍率を保ち、見えていた所の下の端をそろえる
                    zoom = Math.max(1f, Math.min(MAX_ZOOM, s0 / f));
                    float s1 = scale();
                    cy = cy + ah0 / 2f / s0 - ah() / 2f / s1;
                } else if (was) {   // しまった
                    if (!kbMoved) {
                        zoom = kbZoom;
                        cx = kbCx;
                        cy = kbCy;
                    } else {   // その間に拡大・移動した＝倍率を保ち、見えている所の上の端をそろえる
                        zoom = Math.max(1f, Math.min(MAX_ZOOM, s0 / f));
                        float s1 = scale();
                        cy = cy - ah0 / 2f / s0 + ah() / 2f / s1;
                    }
                }
            }
            clamp();
        }

        private float aw() {
            return Math.max(0, (ar < 0 ? vw : ar) - al);
        }

        private float ah() {
            return Math.max(0, (ab < 0 ? vh : ab) - at);
        }

        /** 範囲の真ん中（パネルの px）。 */
        public float mx() {
            return al + aw() / 2f;
        }

        public float my() {
            return at + ah() / 2f;
        }

        /** 範囲 {左, 上, 右, 下}（描く時に切る所）。 */
        public float[] areaRect() {
            return new float[]{al, at, al + aw(), at + ah()};
        }

        /** 範囲 w×h に画像 iw×ih を収めた時の倍率（どちらの範囲が大きく映るかの比べ用）。 */
        public static float fitOf(float w, float h, int iw, int ih) {
            return iw <= 0 || ih <= 0 || w <= 0 || h <= 0 ? 0 : Math.min(w / iw, h / ih);
        }

        /**
         * 画像の大きさ（替わったら元の大きさに戻す＝違う範囲の画像で拡大の位置を持ち越さない）。
         * 縦横の比が同じ（偶数への丸めの 1〜2px の違いまで）なら同じ範囲を別の大きさで撮った画像
         * （拡大で PC が大きく撮り直した・仕上げの1枚は原寸）＝拡大と位置を保ち、真ん中を新しい大きさへ直す（戻すと拡大が 0.4 秒で戻る）。
         */
        public void image(int w, int h) {
            if (w == iw && h == ih) return;
            boolean same = sameRegion(iw, ih, w, h);
            float sx = same ? (float) w / iw : 1, sy = same ? (float) h / ih : 1;
            iw = w;
            ih = h;
            if (!same) {
                reset();
                return;
            }
            cx *= sx;
            cy *= sy;
            kbCx *= sx;   // キーボードの前に覚えた所も同じ画像の px へ
            kbCy *= sy;
            clamp();
        }

        /** iw×ih と w×h が同じ範囲を別の大きさで撮った画像か（縦横の比が丸めの違いまで同じ）。どちらかが 0 なら false。 */
        public static boolean sameRegion(int iw, int ih, int w, int h) {
            if (iw <= 0 || ih <= 0 || w <= 0 || h <= 0) return false;
            long d = Math.abs((long) w * ih - (long) h * iw);
            return d <= 2L * (Math.max(w, iw) + Math.max(h, ih));
        }

        public void reset() {
            zoom = 1;
            cx = iw / 2f;
            cy = ih / 2f;
            if (cut) kbMoved = true;   // キーボードの間に「全体」・画像が替わった＝閉じても前の所へ戻さない
        }

        public boolean zoomed() {
            return zoom > 1.001f;
        }

        /**
         * 回ると画面が作り直される＝その前に拡大を控える
         * {倍率, 真ん中の x の割合, y の割合, 画像の幅, 高さ}。拡大していない・画像が無い時は null。
         */
        public float[] keep() {
            if (!zoomed() || iw <= 0 || ih <= 0) return null;
            return new float[]{zoom, cx / iw, cy / ih, iw, ih};
        }

        /**
         * 作り直した後、控え k を戻す（画像が来てから・同じ範囲の画像＝縦横の比が同じ時だけ）。倍率と見ていた所の真ん中を保つ
         * （パネルの形が縦横で替わっても、見ていた所が真ん中に来る）。戻したら true。形の違う控え・違う範囲の画像は戻さない。
         */
        public boolean restore(float[] k) {
            if (k == null || k.length != 5 || iw <= 0 || ih <= 0) return false;
            for (float v : k) if (Float.isNaN(v) || Float.isInfinite(v)) return false;
            if (!sameRegion((int) k[3], (int) k[4], iw, ih)) return false;
            zoom = Math.max(1f, Math.min(MAX_ZOOM, k[0]));
            cx = Math.max(0, Math.min(1, k[1])) * iw;
            cy = Math.max(0, Math.min(1, k[2])) * ih;
            clamp();
            if (cut) kbMoved = true;
            return true;
        }

        public float fit() {
            return fitOf(aw(), ah(), iw, ih);
        }

        public float scale() {
            return fit() * zoom;
        }

        /** 画像の左上のパネルの上の位置と大きさ {左, 上, 右, 下}（描く所）。 */
        public float[] dst() {
            float s = scale();
            float l = mx() - cx * s, t = my() - cy * s;
            return new float[]{l, t, l + iw * s, t + ih * s};
        }

        /** パネルの上の位置 → 画像の上の px {x, y}。範囲の外・画像の外・画像が無い時は null（押さない）。 */
        public int[] toImage(float x, float y) {
            float s = scale();
            if (s <= 0) return null;
            if (x < al || y < at || x >= al + aw() || y >= at + ah()) return null;   // 帯の下の範囲の外（帯の所）は押さない
            double ix = (x - mx()) / s + cx, iy = (y - my()) / s + cy;
            if (ix < 0 || iy < 0 || ix >= iw || iy >= ih) return null;
            return new int[]{(int) Math.floor(ix), (int) Math.floor(iy)};
        }

        /** 2本指: 前の真ん中 (fx0, fy0) にあった画像の上の点が、今の真ん中 (fx1, fy1) に来るよう factor 倍。 */
        public void pinch(float fx0, float fy0, float fx1, float fy1, float factor) {
            float s0 = scale();
            if (s0 <= 0) return;
            double px = (fx0 - mx()) / s0 + cx, py = (fy0 - my()) / s0 + cy;
            zoom = Math.max(1f, Math.min(MAX_ZOOM, zoom * (factor > 0 && !Float.isNaN(factor) && !Float.isInfinite(factor) ? factor : 1f)));
            float s1 = scale();
            cx = (float) (px - (fx1 - mx()) / s1);
            cy = (float) (py - (fy1 - my()) / s1);
            clamp();
            if (cut) kbMoved = true;
        }

        /**
         * 1本の指で見る所を動かす（中身が指に付いて動く＝指を右へ＝画像が右へ）。
         * 端に着いて動かせなかった分（パネルの px・指と同じ向き）を {dx, dy} で返す（全部動けば 0・拡大していない向きは全部返る）。
         */
        public float[] panBy(float dx, float dy) {
            float s = scale();
            if (s <= 0) return new float[]{dx, dy};
            float tx = cx - dx / s, ty = cy - dy / s;   // 動かしたい真ん中（画像の px）
            float ox = cx, oy = cy;
            cx = tx;
            cy = ty;
            clamp();
            if (cut && (cx != ox || cy != oy)) kbMoved = true;   // キーボードの間に見る所を動かした
            // 端で止まった向きだけ、止まった分を返す（止まらなければちょうど 0＝小さな残りを PC のスクロールに漏らさない）
            return new float[]{cx == tx ? 0 : (cx - tx) * s, cy == ty ? 0 : (cy - ty) * s};
        }

        /** 画像が範囲より大きい向きは範囲の外に余白を出さない・小さい向きは真ん中。 */
        void clamp() {
            float s = scale();
            if (s <= 0) return;
            float hw = aw() / 2f / s, hh = ah() / 2f / s;   // 範囲の半分が画像の上で何 px か
            cx = iw <= 2 * hw ? iw / 2f : Math.max(hw, Math.min(iw - hw, cx));
            cy = ih <= 2 * hh ? ih / 2f : Math.max(hh, Math.min(ih - hh, cy));
        }
    }

    /** Gest が出す物。 */
    public interface Sink {
        /** 叩いた（l）・長押し（r）。x, y は指を着けた所（パネルの px）。 */
        void tap(float x, float y, char b);

        /** なぞった（1/120 段・v は + で上・h は + で右）。 */
        void scroll(int v, int h);

        /** 拡大・移動した（描き直す）。 */
        void viewChanged();

        /** 長押しになった（震え）。 */
        default void longPress() {
        }

        /** なぞり始めた（ホイールはカーソルの下のウィンドウへ行く＝先にカーソルを指を着けた所へ動かす）。 */
        default void point(float x, float y) {
        }
    }

    /**
     * 映している時の触り。1本: 動かさずに離す＝左（LONG_MS より前）・動かさずに LONG_MS＝右（その時に出す）・slop を超えて動く＝スクロール
     * （中身が指に付いて動く）。2本目が着いたら＝拡大縮小と移動だけ（全部の指が離れるまでクリック・スクロールはしない）。
     * なぞりを速く離したら惰性で流し続ける（画面がこまごとに flingStep）。流れている間に着けた指は
     * 流れを止めるだけ（その指を離してもクリックしない）。
     * 拡大している間の1本のなぞりは、先に見る所を動かし（CRD と同じ）、
     * 端に着いてからも主な向きへ slop より押した時だけ PC のスクロールへつなぐ（ブラウザで拡大した頁と同じ・端でのぶれは送らない）。
     * 動かしているだけの間は PC へ何も送らない（カーソルを指の下へ動かすのもスクロールへつないだ時）。惰性は、つなぐ前なら見る所を
     * 流すだけで端に着いたら止まる・つないだ後なら今まで通りスクロールを流す（drag）。
     */
    public static final class Gest {
        public float slop = 20, step = 60, gain = 1;
        public boolean reverse;
        /** 惰性: 離す直前のこの間の動きで速さを出す・この速さ（px/ms）より速ければ流す・速さが 1/e になるまでの ms・この速さより遅くなったら止める・長くてもこの ms。 */
        public static final long FLING_WIN_MS = 80;
        public static final float FLING_MIN = 0.3f, FLING_TAU_MS = 325f, FLING_STOP = 0.02f;
        public static final long FLING_MAX_MS = 3000;
        private final View view;
        private final Sink sink;
        private static final int NONE = 0, PENDING = 1, SCROLL = 2, PINCH = 3, DONE = 4;
        private int state = NONE;
        private int id0 = -1, id1 = -1;
        private float x0, y0, lx, ly;
        private long t0;
        private float ax, ay, bx, by;   // 2本の今の位置
        private double accV, accH;
        // 惰性
        private final long[] ht = new long[16];
        private final float[] hx = new float[16], hy = new float[16];
        private int hn;                 // なぞりの最近の位置（環の中の数）
        private boolean flinging, stopTap;
        private boolean pointed;        // このなぞりでカーソルを指の下へ動かした（スクロールの前に1回）＝スクロールへつないだ
        private boolean majorX;         // このなぞりの主な向き（slop を超えた時の縦横の大きい方・横なら true）
        private float pend;             // 拡大中、端に着いて動かせなかった主な向きの分（スクロールへつなぐ前に溜める）
        private long ft0;
        private float fvx, fvy;         // 離した時の速さ（px/ms・指の向き）
        private double fdx, fdy;        // 流した距離（px）
        /**
         * 指でなぞっている間に PC へ送るスクロールのならし。1回の送りを「指の速さ（EMA）× 前の回からの ms × SMOOTH_CAP」までにし
         * （立ち上がりの SMOOTH_RAMP_MS の間はその半分から1倍へ）、越えた分は残して次の回へ回す。遅れるのは越えた分だけ。
         * 指を離す（惰性なら流れに少しずつ足す）・向きが逆になる・2本目の指が着く時は残りをすぐ送る＝合計は変えない。
         * smooth＝偽で今まで通り（試験で前の並びを確かめる時）。
         */
        public boolean smooth = true;
        /**
         * 上限は前の速さと「今の回の速さ × SMOOTH_FOLLOW」の大きい方から（本当に速めた時は追う）。残りは指の動きの
         * SMOOTH_CARRY_MS 分まで（越えた分は今送る）＝遅れと、離した時にまとめて出る量を小さく抑える。
         */
        public static final float SMOOTH_CAP = 1.5f, SMOOTH_ALPHA = 0.3f, SMOOTH_MIN_PX = 2f, SMOOTH_FOLLOW = 0.5f;
        public static final float SMOOTH_RAMP_FROM = 0.75f, SMOOTH_CARRY_PX = 12f, SMOOTH_CARRY_STEP = 0.15f, SMOOTH_DRAIN = 0.15f,
                SMOOTH_DRAIN_CARRY = 0.25f;
        public static final long SMOOTH_RAMP_MS = 48, SMOOTH_CARRY_MS = 16;
        private float smRate;           // 指の速さ（パネルの px/ms・EMA・0＝まだ）
        private float carryX, carryY;   // まだ送っていない分（パネルの px・指の向き）
        private long smLast, smStart;   // 前の送りの時刻・スクロールを始めた時刻（0＝まだ）
        private long curT;              // 今扱っている触り・惰性のこまの時刻
        private float pmX, pmY;         // slop の中の最後の動き（pmT＝0 なら無し）
        private long pmT;
        private float smPrevInst;       // 前の回の指の速さ（パネルの px/ms・0＝まだ）＝2回続けて速い時だけ追う
        private final float[] smOut = new float[2];
        /**
         * 拡大中に PC へつないだスクロールの量。
         * 古い版は拡大していない時と同じ量（指 step で 1 段）を送っていた＝3 倍に拡大していると、見る所を指で動かしていた（1 対 1）のが
         * 端で PC のスクロールへ替わった途端に中身が指の約 3 倍の速さで流れた。拡大の倍率で割り（指に付いて動く）、指が速い時だけ
         * 前の量まで増やす（zoomGain）。zoomLevel＝⚙「拡大中のスクロールの速さ」（0 遅い・1 ふつう・2 速い）。dpPx＝1dp のパネルの px（速さを dp で見る）。
         */
        public int zoomLevel = 1;
        public float dpPx = 1;
        /** この指の速さ（dp/ms）より遅ければ一番ゆっくり・ZS_V1 より速ければ一番速く（間はなだらかに）。 */
        public static final float ZS_V0 = 0.3f, ZS_V1 = 2.0f, ZS_ALPHA = 0.3f;
        public static final String[] ZOOM_NAMES = {"遅い", "ふつう", "速い"};
        private float zv;               // 指（流れ）の速さ（パネルの px/ms・EMA・0＝まだ）
        private long zLast;             // zv を前に入れた時刻
        private float zFlingV;          // 流れているこまの速さ（パネルの px/ms）

        /**
         * 拡大中の PC のスクロールに掛ける倍率（1＝古い版と同じ量）。zoom＝拡大の倍率・vDp＝指の速さ（dp/ms）・level＝0 遅い・1 ふつう・2 速い。
         * ゆっくり（ZS_V0 以下）は下・速い（ZS_V1 以上）は上・間は対数でなだらかに（smoothstep）。
         * 遅い＝1/z〜1/√z・ふつう＝1/z〜1・速い＝1/√z〜1（どれも前の量より多くはしない）。
         */
        public static float zoomGain(float zoom, float vDp, int level) {
            if (!(zoom > 1.001f)) return 1f;
            float z = Math.min(zoom, MAX_ZOOM), rz = (float) Math.sqrt(z);
            float lo, hi;
            if (level <= 0) {
                lo = 1f / z;
                hi = 1f / rz;
            } else if (level == 1) {
                lo = 1f / z;
                hi = 1f;
            } else {
                lo = 1f / rz;
                hi = 1f;
            }
            float t = Float.isNaN(vDp) ? 0f : Math.max(0f, Math.min(1f, (vDp - ZS_V0) / (ZS_V1 - ZS_V0)));
            t = t * t * (3 - 2 * t);
            return (float) (lo * Math.pow(hi / lo, t));
        }

        /** 今の拡大と速さでの倍率（拡大していなければ 1）。 */
        private float zoomGainNow() {
            float v = zv / Math.max(1e-3f, dpPx);
            return zoomGain(view.zoom, v, zoomLevel);
        }

        /** 指の速さの見込みを入れる（流れのこまは流れの速さ）。 */
        private void zoomTrack(float dx, float dy, boolean fling) {
            if (fling) {
                zv = zFlingV;
                return;
            }
            if (zLast == curT && zv > 0) return;
            float dt = zLast == 0 ? 8f : Math.max(1f, Math.min(50f, curT - zLast));
            float inst = (float) Math.hypot(dx, dy) / dt;
            zv = zv <= 0 ? inst : zv + ZS_ALPHA * (inst - zv);
            zLast = curT;
        }

        public Gest(View view, Sink sink) {
            this.view = view;
            this.sink = sink;
        }

        public boolean busy() {
            return state != NONE;
        }

        public void cancel() {
            state = NONE;
            id0 = id1 = -1;
            accV = accH = 0;
            flinging = stopTap = false;
            carryX = carryY = 0;   // 取り消し＝残りも送らない
        }

        /** 惰性で流れている（画面は flingStep をこまごとに呼ぶ）。 */
        public boolean flinging() {
            return flinging;
        }

        /** 1こま流す（t は触りと同じ時計 uptimeMillis）。まだ流れていれば true。 */
        public boolean flingStep(long t) {
            if (!flinging) return false;
            curT = t;
            float el = Math.max(0, Math.min(t - ft0, FLING_MAX_MS));
            double k = 1 - Math.exp(-el / FLING_TAU_MS);
            double dx = fvx * FLING_TAU_MS * k, dy = fvy * FLING_TAU_MS * k;
            zFlingV = (float) (Math.hypot(fvx, fvy) * Math.exp(-el / FLING_TAU_MS));
            drag((float) (dx - fdx), (float) (dy - fdy), lx, ly, true);   // 拡大中は先に見る所を流す
            fdx = dx;
            fdy = dy;
            double v = Math.hypot(fvx, fvy) * Math.exp(-el / FLING_TAU_MS);
            if (v < FLING_STOP || el >= FLING_MAX_MS) {
                if (pointed) flushCarry();   // 流れ終わった＝残りを送る（つないだ後だけ・流れている間に＝離した後の送りとして）
                flinging = false;
            }
            return flinging;
        }

        private void track(long t, float x, float y) {
            int i = hn % ht.length;
            ht[i] = t;
            hx[i] = x;
            hy[i] = y;
            hn++;
        }

        /** 離した時: 最後の FLING_WIN_MS の動きの速さが FLING_MIN を超えていれば流し始める。 */
        private void maybeFling(long t) {
            if (hn < 2) return;
            int last = (hn - 1) % ht.length;
            if (t - ht[last] > FLING_WIN_MS) return;   // 止めてから離した
            int first = last;
            for (int n = 1; n < Math.min(hn, ht.length); n++) {
                int i = (hn - 1 - n) % ht.length;
                if (ht[last] - ht[i] > FLING_WIN_MS) break;
                first = i;
            }
            long dt = ht[last] - ht[first];
            if (dt <= 0) return;
            float vx = (hx[last] - hx[first]) / dt, vy = (hy[last] - hy[first]) / dt;
            if (Math.hypot(vx, vy) < FLING_MIN) return;
            flinging = true;
            ft0 = t;
            fvx = vx;
            fvy = vy;
            fdx = fdy = 0;
        }

        public void down(long t, int id, float x, float y) {
            curT = t;
            if (state == NONE) {
                // 流れを止める指＝流れの残りの距離と一緒に、なぞりの残りも捨てる（止めたのに PC が一段進まない）
                if (flinging) carryX = carryY = 0;
                stopTap = flinging;   // 流れを止める指＝離してもクリックしない
                flinging = false;
                state = PENDING;
                id0 = id;
                id1 = -1;
                x0 = lx = ax = x;
                y0 = ly = ay = y;
                t0 = t;
                accV = accH = 0;
                hn = 0;
                pointed = false;
                smRate = 0;   // ならしは なぞりごと
                carryX = carryY = 0;
                smLast = smStart = pmT = 0;
                zv = 0;
                zLast = 0;
                return;
            }
            if (state == PINCH || state == DONE) {
                if (state == PINCH && id1 < 0 && id != id0) {   // 片方を離してからまた着けた
                    id1 = id;
                    bx = x;
                    by = y;
                }
                return;
            }
            // PENDING・SCROLL の最中に2本目＝拡大縮小へ（クリック・スクロールはしない）
            if (state == SCROLL && pointed) flushCarry();   // なぞりの残りを送ってから（合計は変えない）
            state = PINCH;
            id1 = id;
            bx = x;
            by = y;
        }

        public void move(long t, int id, float x, float y) {
            curT = t;
            if ((state == PENDING || state == SCROLL || state == DONE) && id == id0) {   // 2本目が着いた時の拡大の起点
                ax = x;
                ay = y;
            }
            if (state == PENDING && id == id0) {
                if (Math.hypot(x - x0, y - y0) > slop) {
                    state = SCROLL;
                    majorX = Math.abs(x - x0) > Math.abs(y - y0);
                    pend = 0;
                    lx = x;
                    ly = y;
                    hn = 0;
                    track(t, x, y);
                    // ならしの始まり＝slop を越える直前の1区間の速さから（最初の送りが跳ねても速さの見込みを持っている）。
                    // 着けてからの平均にしない（置いてから動かすと見込みが小さすぎて立ち上がりが潰れる）。直前の動きが無ければ 50ms まで
                    smStart = smLast = t;
                    if (pmT != 0) smRate = (float) Math.hypot(x - pmX, y - pmY) / Math.max(1L, Math.min(t - pmT, 50L));
                    else smRate = (float) Math.hypot(x - x0, y - y0) / Math.max(1L, Math.min(t - t0, 50L));
                    // slop の中の動きが無い（置いてから一気に越えた）時は見込みが当てにならない＝最初の回は今の回の速さを追う（最終確認）
                    smPrevInst = pmT != 0 ? smRate : 0;
                    if (!view.zoomed()) {
                        pointed = true;
                        sink.point(x0, y0);
                    } else {
                        // 拡大中は動かすだけかもしれない＝カーソルはスクロールへつないだ時に。
                        // 以前は着けた所から越えるまでの全部（slop 10dp＝スマホで約 27px 以上）を
                        // 越えた瞬間に一度に見る所へ足していた＝動き始めに一気に動く。slop を越えた分だけを足す（指から slop だけ遅れて付く）。
                        // 端・余白で主な向きに動けない時は、溜めに slop を前もって入れておく＝効かない距離は以前と同じ slop の分
                        // （動ける時は drag の中で溜めを 0 に戻す＝跳ねない）
                        float d = (float) Math.hypot(x - x0, y - y0);
                        float k = 1f - slop / d;
                        zv = smRate;   // 越えた時の速さの見込みから
                        zLast = t;
                        pend = Math.signum(majorX ? x - x0 : y - y0) * slop;
                        drag((x - x0) * k, (y - y0) * k, x, y, false);
                    }
                } else {
                    pmX = x;   // slop の中の最後の動き（越えた時の速さの見込み）
                    pmY = y;
                    pmT = t;
                }
                return;
            }
            if (state == SCROLL && id == id0) {
                drag(x - lx, y - ly, x, y, false);   // 拡大中は先に見る所を動かす
                lx = x;
                ly = y;
                track(t, x, y);
                return;
            }
            if (state == PINCH && (id == id0 || id == id1)) {
                if (id1 < 0) {   // 1本だけ残っている＝動かす
                    if (id == id0) {
                        float px = ax, py = ay;
                        ax = x;
                        ay = y;
                        view.pinch(px, py, x, y, 1f);
                        sink.viewChanged();
                    }
                    return;
                }
                float fx0 = (ax + bx) / 2, fy0 = (ay + by) / 2;
                double d0 = Math.hypot(ax - bx, ay - by);
                if (id == id0) {
                    ax = x;
                    ay = y;
                } else {
                    bx = x;
                    by = y;
                }
                double d1 = Math.hypot(ax - bx, ay - by);
                float f = d0 > 1 && d1 > 1 ? (float) (d1 / d0) : 1f;
                view.pinch(fx0, fy0, (ax + bx) / 2, (ay + by) / 2, f);
                sink.viewChanged();
            }
        }

        public void up(long t, int id) {
            if (state == PENDING && id == id0) {
                state = NONE;
                if (t - t0 < LONG_MS && !stopTap) sink.tap(x0, y0, 'l');
                stopTap = false;
                return;
            }
            if (state == SCROLL && id == id0) {   // なぞりを離した＝速ければ惰性で流す
                state = NONE;
                maybeFling(t);
                // 残りは、流すなら流れに少しずつ足し（scrollBy）、流さないなら今送る（合計は変えない）
                if (!flinging && pointed) flushCarry();
                return;
            }
            if (state == PINCH) {
                if (id == id1) {
                    id1 = -1;
                } else if (id == id0) {   // 1本目が先に離れた＝2本目を1本目として残す
                    id0 = id1;
                    ax = bx;
                    ay = by;
                    id1 = -1;
                }
                if (id0 < 0) state = NONE;
                return;
            }
            if (id == id0) state = NONE;
        }

        /** 着けたばかりの指を、もうなぞりと決める（端で止めていた縦のなぞりを流し始めた時＝叩き・長押しにしない・軽）。 */
        public void scrollNow() {
            if (state != PENDING) return;
            state = SCROLL;
            lx = x0;
            ly = y0;
            hn = 0;
            track(t0, x0, y0);
            stopTap = false;
            majorX = false;   // 端の帯から流し始めるのは縦のなぞり
            pend = 0;
            smStart = smLast = t0;   // ならしの始まり（速さは最初の動きから）
            smRate = smPrevInst = 0;
            if (view.zoomed()) {
                pointed = false;   // 拡大中は見る所を動かすだけかもしれない＝カーソルはスクロールへつないだ時に
            } else {
                pointed = true;
                sink.point(x0, y0);
            }
        }

        /** 全部の指が離れた（ACTION_UP・取り消し）。 */
        public void allUp(long t, int id) {
            up(t, id);
            state = NONE;
            id0 = id1 = -1;
        }

        /** 長押しを見る（画面の thread が 50ms ごとに）。 */
        public void tick(long t) {
            if (state == PENDING && t - t0 >= LONG_MS) {
                state = DONE;
                sink.longPress();
                sink.tap(x0, y0, 'r');
            }
        }

        /** 長押しを待っているか（tick を回す）。 */
        public boolean pending() {
            return state == PENDING;
        }

        /**
         * 1本のなぞり（指・惰性 fling）の動き dx, dy（パネルの px）。拡大中は先に見る所を動かす（中身が指に付く）。
         * 端に着いて動かせなかった分は、このなぞりの主な向きの分だけを溜め、slop を超えたら PC のスクロールへつなぐ（最初に1回だけ
         * カーソルを指の所 (fx, fy) へ・slop の分は送らない）。端でのぶれ・もう一方の向きの余りでは PC へ何も送らない。
         * つないだ後は今まで通り（見る所を動かした残りを両方の向きでスクロール）。惰性は、つなぐ前なら見る所を動かすだけで
         * 端に着いたら止める（払って見る所を動かしたつもりが PC を流さない）。拡大していない時は今まで通り全部スクロール。
         */
        private void drag(float dx, float dy, float fx, float fy, boolean fling) {
            if (view.zoomed()) {
                zoomTrack(dx, dy, fling);
                float ox = view.cx, oy = view.cy;
                float[] left = view.panBy(dx, dy);
                boolean movedX = view.cx != ox, movedY = view.cy != oy;
                if (movedX || movedY) sink.viewChanged();   // 本当に動いた時だけ描き直す
                if (!pointed) {
                    if (fling) {
                        if (!movedX && !movedY) flinging = false;   // 端に着いた＝流れを止める（PC へはつながない）
                        return;
                    }
                    if (majorX ? movedX : movedY) pend = 0;   // 主な向きにまだ動けた＝端ではない（溜めた分は忘れる）
                    pend += majorX ? left[0] : left[1];
                    if (Math.abs(pend) <= slop) return;
                    float over = pend - Math.signum(pend) * slop;
                    pend = 0;
                    pointed = true;
                    sink.point(fx, fy);
                    over *= zoomGainNow();   // 拡大の倍率で割る（指が速い時だけ前の量へ）
                    if (majorX) scrollBy(0, over);
                    else scrollBy(over, 0);
                    return;
                }
                dx = left[0];
                dy = left[1];
                if (dx == 0 && dy == 0) {
                    // 見る所が指の動きを吸った回は、前の残りを今送る（向きを変えた後に前の向きの残りが溜まったまま、
                    // 離した時に前の向きへ流れない）
                    if (movedX || movedY) flushCarry();
                    return;
                }
                float g = zoomGainNow();
                dx *= g;
                dy *= g;
            }
            if (!pointed) {
                pointed = true;
                sink.point(fx, fy);
            }
            scrollBy(dy, dx);
        }

        private void scrollBy(float dy, float dx) {
            if (smooth) {
                if (flinging) {
                    // 惰性のこま＝流れの分に、なぞりの残りを足す。1こまに足すのはそのこまの流れの半分まで（1px は足す）＝
                    // 離した直後のこまに残りがまとめて出ない。流れ終わりに残っていれば flingStep が送る
                    float c = (float) Math.hypot(carryX, carryY);
                    if (c > 0) {
                        float room = Math.max(1f, SMOOTH_FOLLOW * (float) Math.hypot(dx, dy));
                        float k = c <= room ? 1f : room / c;
                        float ky = carryY * k, kx = carryX * k;
                        carryY -= ky;
                        carryX -= kx;
                        dy += ky;
                        dx += kx;
                    }
                } else {
                    smoothStep(dy, dx);
                    dy = smOut[0];
                    dx = smOut[1];
                }
            }
            emit(dy, dx);
        }

        /**
         * この回に送る分（smOut＝{縦, 横}・パネルの px）を決め、越えた分を残す。上限＝指の速さ（EMA）× 前の回からの ms × SMOOTH_CAP
         * × 立ち上がりの係数（SMOOTH_RAMP_MS の間に 0.5 → 1）・SMOOTH_MIN_PX より小さくしない。向きが逆になった時は残りと合わせて今送る。
         */
        private void smoothStep(float dy, float dx) {
            long t = curT;
            float dt = smLast == 0 ? 8f : Math.max(1f, Math.min(50f, t - smLast));
            if (smStart == 0) smStart = t;
            smLast = t;
            float inst = (float) Math.hypot(dx, dy) / dt;
            // 上限はこの回より前の速さで決める（跳ねた回の速さで上限を広げない）。速さはその後で入れる。
            // 本当に速めた時（遅い→速い）は今の回の速さの半分までは追う＝上限が最小の 2px に張り付いて遅れない。
            // 追うのは2回続けて速かった時だけ（1回だけ2こま分届いた跳ねは追わない＝削る）
            float follow = smPrevInst > 0 ? Math.min(inst, smPrevInst) : inst;
            float rate = smRate <= 0 ? inst : Math.max(smRate, SMOOTH_FOLLOW * follow);
            // 最終確認: 速さの見込みも follow で更新する（1回だけの跳ねで見込みが膨らみ、次の回に残りがまとめて出る＝ずれるだけ、にしない）
            smRate = smRate <= 0 ? inst : smRate + SMOOTH_ALPHA * (follow - smRate);
            // 跳ね＝前の回の速さの 1.6 倍を越えた回（2回続いた速さは本当に速めた＝follow が追う）
            boolean spike = smPrevInst > 0 && inst > 1.6f * smPrevInst;
            smPrevInst = inst;
            float prevCarry = (float) Math.hypot(carryX, carryY);
            float wy = dy + carryY, wx = dx + carryX;
            carryX = carryY = 0;
            smOut[0] = wy;
            smOut[1] = wx;
            if (dy * (wy - dy) < 0 || dx * (wx - dx) < 0) return;   // 向きが逆になった＝残りと合わせて今
            // 立ち上がり（slop を越えてから SMOOTH_RAMP_MS）は上限を SMOOTH_RAMP_FROM 倍から1倍へ（半分からだと置いてから動かした時に潰れる）
            float ramp = Math.min(1f, SMOOTH_RAMP_FROM + (1f - SMOOTH_RAMP_FROM) * (t - smStart) / (float) SMOOTH_RAMP_MS);
            float cap = Math.max(SMOOTH_MIN_PX, SMOOTH_CAP * ramp * rate * dt);
            // 残りを返す回は、今の回の動き＋max(今の回の動き × SMOOTH_DRAIN, 残り × SMOOTH_DRAIN_CARRY) まで（指が止まっている回は
            // SMOOTH_MIN_PX）＝返す回が新しい跳ねにならず、溜まっている時は早めに空く（再確認: 一杯のまま次の跳ねを素通りさせない）
            float inLen = (float) Math.hypot(dx, dy);
            float drain = Math.max(SMOOTH_DRAIN * inLen, SMOOTH_DRAIN_CARRY * prevCarry);
            if (cap > inLen) cap = Math.min(cap, Math.max(inLen + drain, SMOOTH_MIN_PX));
            float len = (float) Math.hypot(wx, wy);
            if (len <= cap) return;
            // 残りは指の動きの SMOOTH_CARRY_MS 分か「SMOOTH_CARRY_PX と1段の SMOOTH_CARRY_STEP 倍の大きい方」の小さい方まで
            // （越えた分は今送る）＝遅れと、離した時にまとめて出る量を小さく抑える。再確認: 1回だけの跳ねの回はその2倍まで受け、
            // 上限を越えて残った分は一度に出さず drain ずつ減らす（跳ねを次の回へずらすだけにしない）
            float carryMax = Math.max(SMOOTH_CARRY_PX, SMOOTH_CARRY_STEP * step);
            float base = Math.max(2 * SMOOTH_MIN_PX, Math.min(carryMax, SMOOTH_CARRY_MS * Math.max(rate, inst)));
            float keepMax = spike ? 2 * base : Math.max(base, prevCarry - drain);
            float keep = Math.min(len - cap, keepMax);
            float k = (len - keep) / len;
            smOut[0] = wy * k;
            smOut[1] = wx * k;
            carryY = wy - smOut[0];
            carryX = wx - smOut[1];
        }

        /** 残りを今送る（指を離して流さない・流れ終わった・流れを止めた・2本目が着いた）。 */
        private void flushCarry() {
            float cy = carryY, cx = carryX;
            carryX = carryY = 0;
            if (cy != 0 || cx != 0) emit(cy, cx);
        }

        private void emit(float dy, float dx) {
            float s = reverse ? -1 : 1;
            // 中身が指に付いて動く: 指を下へ＝上へスクロール（+）・指を左へ＝右へ（+）
            accV += s * dy / step * 120 * gain;
            accH += -s * dx / step * 120 * gain;
            int v = (int) accV, h = (int) accH;
            accV -= v;
            accH -= h;
            if (v != 0 || h != 0) sink.scroll(v, h);
        }
    }

    // ---- 拡大中は見ている範囲だけを原寸で送ってもらう（ROI）

    /** view の最後の値の単位（全体を 10000 とした割合）。 */
    public static final int ROI_UNIT = 10000;
    /** 見ている範囲の周りに足す余白（各辺・見ている幅の割合）＝少し動かしても範囲の外が見えない。 */
    public static final float ROI_MARGIN = 0.25f;
    /** 範囲の大きさの段（拡大の倍率を 2^(1/4) 刻みに丸める）＝つまむ途中で毎回大きさを替えない（替えると PC の作り手が作り直す）。 */
    public static final int ROI_STEPS = 4;
    /** これより全体に近い範囲は頼まない（切っても細かくならない）。 */
    public static final float ROI_NEAR_FULL = 0.95f;
    /** 範囲を小さくする（拡大した）のは、同じ大きさがこれだけ続いてから（広げるのはすぐ＝見える所を欠かさない）。 */
    public static final long ROI_SHRINK_MS = 400;

    /**
     * 拡大中に PC へ頼む範囲 {x, y, w, h}（全体を ROI_UNIT とした割合）。拡大の倍率を ROI_STEPS 段に切り下げた時に見える所＋周りの余白、
     * 真ん中は今見ている所（全体の中に収める）。拡大していない・ほぼ全体なら null。
     */
    public static int[] roiWant(View v) {
        if (v == null || v.iw <= 0 || v.ih <= 0 || !v.zoomed()) return null;
        float fit = v.fit();
        if (fit <= 0) return null;
        double zq = Math.pow(2, Math.floor(Math.log(v.zoom) / Math.log(2) * ROI_STEPS + 1e-6) / ROI_STEPS);
        float s = (float) (fit * zq);
        float rw = Math.min(v.iw, v.aw() / s * (1 + 2 * ROI_MARGIN)), rh = Math.min(v.ih, v.ah() / s * (1 + 2 * ROI_MARGIN));
        if (rw >= ROI_NEAR_FULL * v.iw && rh >= ROI_NEAR_FULL * v.ih) return null;
        int w = Math.min(ROI_UNIT, (int) Math.ceil(rw / v.iw * ROI_UNIT)), h = Math.min(ROI_UNIT, (int) Math.ceil(rh / v.ih * ROI_UNIT));
        return roiAt(v.cx / v.iw * ROI_UNIT, v.cy / v.ih * ROI_UNIT, w, h);
    }

    /** 真ん中 (mx, my)（ROI_UNIT の割合）・大きさ w×h の範囲を全体の中に収めた {x, y, w, h}。 */
    static int[] roiAt(float mx, float my, int w, int h) {
        w = Math.max(1, Math.min(ROI_UNIT, w));
        h = Math.max(1, Math.min(ROI_UNIT, h));
        int x = Math.max(0, Math.min(ROI_UNIT - w, Math.round(mx - w / 2f)));
        int y = Math.max(0, Math.min(ROI_UNIT - h, Math.round(my - h / 2f)));
        return new int[]{x, y, w, h};
    }

    /**
     * 頼む範囲の大きさの落ち着き（RemoteService が view を言うたび）。広げる・始めるのはすぐ、小さくするのは同じ大きさが ROI_SHRINK_MS
     * 続いてから（つまむ途中で PC の作り手を何度も作り直させない）。その間は前の大きさのまま真ん中だけ今の所へ。拡大をやめたらすぐ null。
     */
    /**
     * PC のカーソル。サーバーが映している間に送る
     * 「cur <x> <y> <形>」（x, y は映している範囲の中の割合 0〜UNIT-1・形は arrow ibeam hand wait start cross we ns nwse nesw all no help up）・
     * 「cur - - none」＝隠れている・範囲の外。スマホは画像の上（全体の画像の dst）に描く＝拡大・ずらしに付いていく。
     */
    public static final class Cur {
        public static final int UNIT = 10000;
        public final float fx, fy;     // 範囲の中の割合（0〜1）
        public final String shape;     // null＝描かない

        Cur(float fx, float fy, String shape) {
            this.fx = fx;
            this.fy = fy;
            this.shape = shape;
        }

        /** 全体の画像を描く所 dst {左, 上, 右, 下}（View.dst）の上の位置 {x, y}。 */
        public float[] at(float[] dst) {
            return new float[]{dst[0] + fx * (dst[2] - dst[0]), dst[1] + fy * (dst[3] - dst[1])};
        }
    }

    private static final Pattern CUR_SHAPE = Pattern.compile("[a-z]{1,8}");
    private static final Pattern CUR_NUM = Pattern.compile("\\d{1,5}");

    /** 「cur …」の本文（印を除いた物）→ Cur（隠れている時は shape が null）。形が違えば null（読み飛ばす）。 */
    public static Cur cur(String body) {
        String[] p = body == null ? new String[0] : body.split(" ", -1);
        if (p.length != 4 || !p[0].equals("cur")) return null;
        if (p[1].equals("-") && p[2].equals("-") && p[3].equals("none")) return new Cur(0, 0, null);
        if (!CUR_NUM.matcher(p[1]).matches() || !CUR_NUM.matcher(p[2]).matches() || !CUR_SHAPE.matcher(p[3]).matches()) return null;
        int x = Integer.parseInt(p[1]), y = Integer.parseInt(p[2]);
        if (x >= Cur.UNIT || y >= Cur.UNIT) return null;
        return new Cur(x / (float) Cur.UNIT, y / (float) Cur.UNIT, p[3]);
    }

    public static final class RoiHold {
        private int[] used, want;
        private long since;

        public synchronized int[] next(int[] w, long now) {
            if (w == null) {
                used = want = null;
                return null;
            }
            if (want == null || want[2] != w[2] || want[3] != w[3]) since = now;
            want = w.clone();
            if (used == null || w[2] >= used[2] && w[3] >= used[3] || now - since >= ROI_SHRINK_MS) {
                used = w.clone();
            } else {
                used = roiAt(w[0] + w[2] / 2f, w[1] + w[3] / 2f, Math.max(used[2], w[2]), Math.max(used[3], w[3]));
            }
            return used.clone();
        }

        /** 小さくするのを待っている（使っている大きさが頼みたい大きさと違う）。 */
        public synchronized boolean shrinking() {
            return used != null && want != null && (used[2] != want[2] || used[3] != want[3]);
        }
    }

    /** view に r と最後の値（見ている範囲）を足す。roi が null・動画でなければそのまま。 */
    public static String view(long ack, String mode, int q, String v, int fit, boolean onWifi, boolean still, int big, boolean keep, long shown,
                              int[] roi) {
        String s = view(ack, mode, q, v, fit, onWifi, still, big, keep, shown);
        boolean video = "v".equals(v) || "vk".equals(v);
        if (roi == null || !video || roi.length != 4) return s;
        String r = roi[0] + "," + roi[1] + "," + roi[2] + "," + roi[3];
        // 6つ目（印の並び）が無い形（w も s も無い）は印 r だけを足す。ある形は印の並びの終わりに r
        String[] p = s.split(" ");
        if (p.length == 6) return s + " r " + r;
        if (p.length < 7) return s;
        p[6] = p[6] + "r";
        return String.join(" ", p) + " " + r;
    }

    /**
     * view の印の並びの終わりに e（省電力＝動いていない間は PC が画像の間を空ける）と b（スマホが電池で
     * 動いている＝PC が毎秒の枚数と幅を下げる・e と一緒の時だけ）。サーバーが caps eco を言った時だけ・動画の時だけ（印の並びは v の後ろ）。
     */
    public static String view(long ack, String mode, int q, String v, int fit, boolean onWifi, boolean still, int big, boolean keep, long shown,
                              int[] roi, boolean eco, boolean batt) {
        String s = view(ack, mode, q, v, fit, onWifi, still, big, keep, shown, roi);
        boolean video = "v".equals(v) || "vk".equals(v);
        if (!eco || !video) return s;
        String e = batt ? "eb" : "e";
        String[] p = s.split(" ");
        if (p.length == 6) return s + " " + e;
        if (p.length < 7) return s;
        p[6] = p[6] + e;
        return String.join(" ", p);
    }

    /** 省電力の印 b を付けるか＝⚙ の省電力が入・USB でない・充電していない（電池の様子が分からなければ付けない）。 */
    public static boolean onBattery(boolean eco, boolean usb, int plugged) {
        return eco && !usb && plugged == 0;
    }

    /**
     * 省電力の間、画像が動き続けていても（PC の move）これだけ触らなければ暗くする（映すのを止める）。動きで暗くしないは
     * この間まで。0＝省電力を切った時（今まで通り動いている間はいつまでも暗くしない）。
     */
    public static final long ECO_WATCH_MS = 10 * 60 * 1000L;

    /**
     * 見ている範囲だけを撮った画像の位置（roi の行「roi 画像 全体の幅 高さ x y w h」・PC の画面の px）。
     * 画像 fid は全体 fw×fh の (x, y) から w×h を切った物（縮めていれば画像の大きさは違う）。
     */
    public static final class Roi {
        public final long fid;
        public final int fw, fh, x, y, w, h;

        public Roi(long fid, int fw, int fh, int x, int y, int w, int h) {
            this.fid = fid;
            this.fw = fw;
            this.fh = fh;
            this.x = x;
            this.y = y;
            this.w = w;
            this.h = h;
        }

        /** 全体の中の割合 {左, 上, 右, 下}（0〜1）。 */
        public float[] frac() {
            return new float[]{(float) x / fw, (float) y / fh, (float) (x + w) / fw, (float) (y + h) / fh};
        }

        /** 全体を d（パネルの px {左, 上, 右, 下}）に描く時、この画像を描く所。 */
        public float[] dst(float[] d) {
            float sx = (d[2] - d[0]) / fw, sy = (d[3] - d[1]) / fh;
            return new float[]{d[0] + x * sx, d[1] + y * sy, d[0] + (x + w) * sx, d[1] + (y + h) * sy};
        }

        /** 同じ所か（画像の番号は見ない＝パネルの描き直しの鍵）。 */
        public boolean sameArea(Roi o) {
            return o != null && fw == o.fw && fh == o.fh && x == o.x && y == o.y && w == o.w && h == o.h;
        }

        /** 全体の上の位置 (fx, fy)（px）→ 大きさ iw×ih の この画像の上の位置。画像の外は null（押さない）。 */
        public int[] toFrame(int fx, int fy, int iw, int ih) {
            if (fx < x || fy < y || fx >= x + w || fy >= y + h || iw <= 0 || ih <= 0) return null;
            int tx = (int) Math.min(iw - 1, (long) (fx - x) * iw / w), ty = (int) Math.min(ih - 1, (long) (fy - y) * ih / h);
            return new int[]{tx, ty};
        }
    }

    /** "roi 12 1920 1034 480 260 960 518"（印を除いた本文）→ Roi。形が違う・全体の外は null（読み飛ばす）。 */
    public static Roi roi(String body) {
        String[] p = body.split(" ");
        if (p.length != 8 || !p[0].equals("roi") || !NUM.matcher(p[1]).matches()) return null;
        int[] v = new int[6];
        for (int i = 0; i < 6; i++) {
            if (!SMALL.matcher(p[i + 2]).matches()) return null;
            v[i] = Integer.parseInt(p[i + 2]);
        }
        if (v[0] < 1 || v[1] < 1 || v[4] < 1 || v[5] < 1 || v[2] + v[4] > v[0] || v[3] + v[5] > v[1]) return null;
        return new Roi(Long.parseLong(p[1]), v[0], v[1], v[2], v[3], v[4], v[5]);
    }

    /** "move 12"（印を除いた本文）→ 画像の番号。形が違えば -1。 */
    public static long move(String body) {
        String[] p = body.split(" ");
        if (p.length != 2 || !p[0].equals("move") || !NUM.matcher(p[1]).matches()) return -1;
        return Long.parseLong(p[1]);
    }

    /**
     * PC の画像が動いている（move の行）間は暗くしない。最後の move から MOVE_HOLD_MS の間を
     * 動いている扱い（PC は動いている間 1 秒に 1 回言う）。
     */
    public static final long MOVE_HOLD_MS = 3000;

    public static boolean moving(long lastMove, long now) {
        return lastMove > 0 && now >= lastMove && now - lastMove < MOVE_HOLD_MS;
    }

    /**
     * パネル（PadView）が画像を描いた時に描いた物の鍵。動画の画像は下の面に出ていて、パネルの Canvas に描く物
     * （塗り・穴・仕上げの bm・「全体」のカード・端の印）は動画の画像の番号が進んでも変わらない＝鍵が同じなら描き直さない（毎秒 60 回の無駄な描画を止める）。
     * 動画の面の画像の番号は入れない。bm・keep は同じ物か（参照）で比べる＝仕上げが同じなら描かない。
     * seq＝パネルの Canvas に画像そのものを描く時（動画の面が無い JPEG の道）の画像の番号＝毎枚描く（JPEG の道は bm を 3 枚で使い回す＝参照だけでは
     * 同じ入れ物に入った新しい画像を見落とす）。動画の面の上に描く時は 0。why＝画像が無い時に出す訳（訳が替われば描く）。
     */
    public static final class DrawKey {
        final boolean has, video;
        final int w, h;
        final Object bm, keep;
        final long stillId, seq;
        final String why;
        final Roi roi;   // パネルに仕上げを描く時だけ（仕上げは切った所に描く・動画の面だけなら入れない＝面が自分で置く）

        public DrawKey(boolean has, int w, int h, Object bm, Object keep, long stillId, long seq, boolean video, String why) {
            this(has, w, h, bm, keep, stillId, seq, video, why, null);
        }

        public DrawKey(boolean has, int w, int h, Object bm, Object keep, long stillId, long seq, boolean video, String why, Roi roi) {
            this.roi = has && bm != null ? roi : null;
            this.has = has;
            this.w = has ? w : 0;
            this.h = has ? h : 0;
            this.bm = has ? bm : null;
            this.keep = has ? keep : null;
            this.stillId = has ? stillId : 0;
            this.seq = has ? seq : 0;
            this.video = video;
            this.why = has ? null : why;
        }

        /** 前に描いた鍵（null＝まだ描いていない）と比べて描き直しが要るか。 */
        public static boolean changed(DrawKey drawn, DrawKey now) {
            return drawn == null || !drawn.equals(now);
        }

        @Override
        public boolean equals(Object o) {
            if (!(o instanceof DrawKey)) return false;
            DrawKey k = (DrawKey) o;
            return has == k.has && video == k.video && w == k.w && h == k.h && bm == k.bm && keep == k.keep && stillId == k.stillId
                    && seq == k.seq && (why == null ? k.why == null : why.equals(k.why))
                    && (roi == null ? k.roi == null : roi.sameArea(k.roi));
        }

        @Override
        public int hashCode() {
            int r = (has ? 1 : 0) * 31 + (video ? 1 : 0);
            r = r * 31 + w;
            r = r * 31 + h;
            r = r * 31 + System.identityHashCode(bm);
            r = r * 31 + System.identityHashCode(keep);
            r = r * 31 + (int) (stillId ^ (stillId >>> 32));
            r = r * 31 + (int) (seq ^ (seq >>> 32));
            return r * 31 + (why == null ? 0 : why.hashCode());
        }
    }
}
