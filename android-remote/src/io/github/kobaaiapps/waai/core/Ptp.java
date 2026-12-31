package io.github.kobaaiapps.waai.core;

import java.io.ByteArrayOutputStream;
import java.util.HashSet;
import java.util.Set;

/**
 * Windows の高精度タッチパッド（Precision Touchpad＝PTP）として見せる部分（1.7・Android に頼らない）。
 * → 案 A（Windows に任せる）。
 * 形は Microsoft の資料「Sample Report Descriptors」「Windows Precision Touchpad Collection」に沿う:
 * - タッチパッドの集まり（Digitizers 0x0D / Touch Pad 0x05）: 入力 ID_INPUT＝指 5 本（Confidence・Tip・Contact ID・X・Y）＋Scan Time＋Contact Count＋ボタン1。
 *   Feature ID_CAPS＝Contact Count Maximum（5）と Pad Type、ID_HQA＝認証の塊 256 バイト（資料の既定の見本）。
 * - 設定の集まり（Configuration 0x0E）: Feature ID_MODE＝Input Mode（Windows が 3 を書いたらタッチパッドとして使う）、ID_SWITCH＝Surface・Button switch。
 * 指はパネルの上をそのまま流す（1本・2本・叩く・払うの判断は Windows）。座標は 0.05mm 刻み（508dpi・資料の 300dpi 以上）で、
 * 物理の大きさ 160mm 四方を宣言する＝パネルの実寸（mm）をそのまま当てる（Windows はこの大きさで速さを決める）。
 */
public final class Ptp {
    public static final int ID_INPUT = 3, ID_CAPS = 4, ID_HQA = 5, ID_MODE = 6, ID_SWITCH = 7;
    /**
     * 指の数（資料: 3〜5）。3＝資料の下限。5 にすると報告の形が 669 バイトになり、Android の案内（SDP）に載り切るか分からない（推測）。
     * 3 本で 1〜3本の操作（叩く・2本のスクロール・3本の払い）は足りる。
     */
    public static final int MAX = 3;
    public static final int FINGER_LEN = 5;          // 1 本＝ビット（Confidence・Tip・ID 3 ビット・余り 3）＋X 2＋Y 2
    public static final int LEN = MAX * FINGER_LEN + 4;   // ＋Scan Time 2＋Contact Count 1＋ボタン 1
    public static final int PHYS_MM = 160;           // 宣言する物理の大きさ（mm・X も Y も）
    public static final int PER_MM = 20;             // 1mm を何に分けるか（0.05mm）
    public static final int LOGICAL_MAX = PHYS_MM * PER_MM;   // 3200
    public static final int MODE_PTP = 3;            // Input Mode: 3＝タッチパッド（0＝マウス）
    public static final int PAD_TYPE = 0;            // Pad Type: 0＝押せるパネル（資料の表）

    /** 資料の既定の認証の塊（「Prior to a device receiving a 256-byte blob … it should implement a default blob」）。 */
    public static final byte[] HQA = bytes(
            0xfc, 0x28, 0xfe, 0x84, 0x40, 0xcb, 0x9a, 0x87, 0x0d, 0xbe, 0x57, 0x3c, 0xb6, 0x70, 0x09, 0x88, 0x07,
            0x97, 0x2d, 0x2b, 0xe3, 0x38, 0x34, 0xb6, 0x6c, 0xed, 0xb0, 0xf7, 0xe5, 0x9c, 0xf6, 0xc2, 0x2e, 0x84,
            0x1b, 0xe8, 0xb4, 0x51, 0x78, 0x43, 0x1f, 0x28, 0x4b, 0x7c, 0x2d, 0x53, 0xaf, 0xfc, 0x47, 0x70, 0x1b,
            0x59, 0x6f, 0x74, 0x43, 0xc4, 0xf3, 0x47, 0x18, 0x53, 0x1a, 0xa2, 0xa1, 0x71, 0xc7, 0x95, 0x0e, 0x31,
            0x55, 0x21, 0xd3, 0xb5, 0x1e, 0xe9, 0x0c, 0xba, 0xec, 0xb8, 0x89, 0x19, 0x3e, 0xb3, 0xaf, 0x75, 0x81,
            0x9d, 0x53, 0xb9, 0x41, 0x57, 0xf4, 0x6d, 0x39, 0x25, 0x29, 0x7c, 0x87, 0xd9, 0xb4, 0x98, 0x45, 0x7d,
            0xa7, 0x26, 0x9c, 0x65, 0x3b, 0x85, 0x68, 0x89, 0xd7, 0x3b, 0xbd, 0xff, 0x14, 0x67, 0xf2, 0x2b, 0xf0,
            0x2a, 0x41, 0x54, 0xf0, 0xfd, 0x2c, 0x66, 0x7c, 0xf8, 0xc0, 0x8f, 0x33, 0x13, 0x03, 0xf1, 0xd3, 0xc1, 0x0b,
            0x89, 0xd9, 0x1b, 0x62, 0xcd, 0x51, 0xb7, 0x80, 0xb8, 0xaf, 0x3a, 0x10, 0xc1, 0x8a, 0x5b, 0xe8, 0x8a,
            0x56, 0xf0, 0x8c, 0xaa, 0xfa, 0x35, 0xe9, 0x42, 0xc4, 0xd8, 0x55, 0xc3, 0x38, 0xcc, 0x2b, 0x53, 0x5c,
            0x69, 0x52, 0xd5, 0xc8, 0x73, 0x02, 0x38, 0x7c, 0x73, 0xb6, 0x41, 0xe7, 0xff, 0x05, 0xd8, 0x2b, 0x79,
            0x9a, 0xe2, 0x34, 0x60, 0x8f, 0xa3, 0x32, 0x1f, 0x09, 0x78, 0x62, 0xbc, 0x80, 0xe3, 0x0f, 0xbd, 0x65,
            0x20, 0x08, 0x13, 0xc1, 0xe2, 0xee, 0x53, 0x2d, 0x86, 0x7e, 0xa7, 0x5a, 0xc5, 0xd3, 0x7d, 0x98, 0xbe,
            0x31, 0x48, 0x1f, 0xfb, 0xda, 0xaf, 0xa2, 0xa8, 0x6a, 0x89, 0xd6, 0xbf, 0xf2, 0xd3, 0x32, 0x2a, 0x9a,
            0xe4, 0xcf, 0x17, 0xb7, 0xb8, 0xf4, 0xe1, 0x33, 0x08, 0x24, 0x8b, 0xc4, 0x43, 0xa5, 0xe5, 0x24, 0xc2);

    static byte[] bytes(int... v) {
        byte[] b = new byte[v.length];
        for (int i = 0; i < v.length; i++) b[i] = (byte) v[i];
        return b;
    }

    /** タッチパッドと設定の集まり（Hid の キーボード・マウスの後ろに足す）。 */
    public static byte[] collections() {
        ByteArrayOutputStream o = new ByteArrayOutputStream();
        put(o, 0x05, 0x0D, 0x09, 0x05, 0xA1, 0x01, 0x85, ID_INPUT);   // Digitizers / Touch Pad / Application
        int lmLo = LOGICAL_MAX & 0xFF, lmHi = LOGICAL_MAX >> 8;
        int pmLo = (PHYS_MM * 10) & 0xFF, pmHi = (PHYS_MM * 10) >> 8;   // 物理は 0.1mm（cm の 10^-2）
        // 1本目は全部書く（前のマウスの集まりで論理の下限 −127・物理 0・単位なし＝全部置き直す）
        put(o, 0x05, 0x0D, 0x09, 0x22, 0xA1, 0x02,                      // Finger / Logical
                0x15, 0x00, 0x25, 0x01, 0x09, 0x47, 0x09, 0x42, 0x95, 0x02, 0x75, 0x01, 0x81, 0x02,   // Confidence・Tip
                0x95, 0x01, 0x75, 0x03, 0x25, MAX - 1, 0x09, 0x51, 0x81, 0x02,                         // Contact ID（3 ビット）
                0x75, 0x01, 0x95, 0x03, 0x81, 0x03,                                                     // 余り 3 ビット
                0x05, 0x01, 0x26, lmLo, lmHi, 0x75, 0x10, 0x55, 0x0E, 0x65, 0x11,                      // 16 ビット・cm・10^-2（論理の下限は 0 のまま）
                0x46, pmLo, pmHi, 0x95, 0x01, 0x09, 0x30, 0x81, 0x02,                                   // X（物理の下限は前のマウスで 0）
                0x09, 0x31, 0x81, 0x02,                                                                 // Y（同じ範囲）
                0xC0);
        // 2本目から（1.9・SDP の記録に入る大きさに）: 1本目の終わりの Global（Usage Page・論理・Report Size/Count・Unit・物理）から
        // 変わる物だけ書き直す。Tip・Confidence に残る単位と物理（cm・0〜1600）は、資料の見本でも Contact Count・ボタンに秒が残るのと同じで害は無い。
        for (int f = 1; f < MAX; f++) {
            put(o, 0x05, 0x0D, 0x09, 0x22, 0xA1, 0x02,
                    0x25, 0x01, 0x75, 0x01, 0x95, 0x02, 0x09, 0x47, 0x09, 0x42, 0x81, 0x02,             // Confidence・Tip
                    0x95, 0x01, 0x75, 0x03, 0x25, MAX - 1, 0x09, 0x51, 0x81, 0x02,                     // Contact ID
                    0x75, 0x01, 0x95, 0x03, 0x81, 0x03,                                                 // 余り
                    0x05, 0x01, 0x26, lmLo, lmHi, 0x75, 0x10, 0x95, 0x01, 0x09, 0x30, 0x81, 0x02,      // X（単位・物理は前のまま）
                    0x09, 0x31, 0x81, 0x02,
                    0xC0);
        }
        put(o, 0x55, 0x0C, 0x66, 0x01, 0x10, 0x47, 0xFF, 0xFF, 0x00, 0x00, 0x27, 0xFF, 0xFF, 0x00, 0x00,   // Scan Time（100µs）
                0x05, 0x0D, 0x09, 0x56, 0x81, 0x02,                                                          // （大きさ 16・数 1 は前のまま）
                0x09, 0x54, 0x25, 0x7F, 0x75, 0x08, 0x81, 0x02,                                              // Contact Count
                // ボタン1＋余り（資料の表では任意だが、見本の形とパネルの種類 0＝押せるパネルに合わせて残す）
                0x05, 0x09, 0x09, 0x01, 0x25, 0x01, 0x75, 0x01, 0x95, 0x01, 0x81, 0x02, 0x95, 0x07, 0x81, 0x03,
                0x05, 0x0D, 0x85, ID_CAPS, 0x09, 0x55, 0x09, 0x59, 0x75, 0x04, 0x95, 0x02, 0x25, 0x0F, 0xB1, 0x02,   // 指の数・パネルの種類
                0x06, 0x00, 0xFF, 0x85, ID_HQA, 0x09, 0xC5, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x75, 0x08,             // 認証の塊 256
                0x96, 0x00, 0x01, 0xB1, 0x02,
                0xC0,
                // 設定の集まり
                0x05, 0x0D, 0x09, 0x0E, 0xA1, 0x01, 0x85, ID_MODE, 0x09, 0x22, 0xA1, 0x02,
                0x09, 0x52, 0x15, 0x00, 0x25, 0x0A, 0x75, 0x08, 0x95, 0x01, 0xB1, 0x02,                      // Input Mode
                0xC0,
                0x09, 0x22, 0xA1, 0x00, 0x85, ID_SWITCH, 0x09, 0x57, 0x09, 0x58, 0x75, 0x01, 0x95, 0x02, 0x25, 0x01, 0xB1, 0x02,
                0x95, 0x06, 0xB1, 0x03,                                                                      // Surface・Button switch
                0xC0,
                0xC0);
        return o.toByteArray();
    }

    private static void put(ByteArrayOutputStream o, int... v) {
        for (int x : v) o.write(x & 0xFF);
    }

    /** Feature の返事（onGetReport）。知らない印は null。 */
    public byte[] feature(int id) {
        switch (id) {
            case ID_CAPS: return new byte[]{(byte) ((MAX & 0x0F) | (PAD_TYPE << 4))};
            case ID_HQA: return HQA.clone();
            case ID_MODE: return new byte[]{(byte) mode};
            case ID_SWITCH: return new byte[]{(byte) switches};
            default: return null;
        }
    }

    /**
     * Windows が Feature を書いた（onSetReport）。印が頭に付いて来る作りにも備える。受け取れば true。
     */
    public synchronized boolean setFeature(int id, byte[] data) {
        if (data == null || data.length == 0) return false;
        int v = data[0] & 0xFF;
        if (data.length >= 2 && v == id) v = data[1] & 0xFF;
        if (id == ID_MODE) {
            if (v > 10) return false;
            mode = v;
            modeAt = System.currentTimeMillis();
            return true;
        }
        if (id == ID_SWITCH) {
            switches = v & 0x03;
            return true;
        }
        return false;
    }

    private volatile int mode, switches = 0x03;
    private volatile long modeAt;

    /** Windows がタッチパッドとして使うと書いた（Input Mode 3）か。 */
    public boolean ptpMode() {
        return mode == MODE_PTP;
    }

    public int mode() {
        return mode;
    }

    public long modeAt() {
        return modeAt;
    }

    /** パネルからの指を送ってよいか（Surface switch）。 */
    public boolean surfaceOn() {
        return (switches & 0x01) != 0;
    }

    /** つなぎ直した・止めた: Windows が書き直すまでマウスに戻す。指も忘れる。 */
    public synchronized void forget() {
        mode = 0;
        modeAt = 0;
        switches = 0x03;
        for (int s = 0; s < MAX; s++) {   // 切れた＝送れない（Windows は切れた時に指を離している）＝そのまま空ける
            pid[s] = -1;
            lifting[s] = false;
        }
        ignored.clear();
        dirty = false;
    }

    // ---- 指（パネルの上の指をそのまま・最大 5 本）

    private final int[] pid = initPid();

    private static int[] initPid() {
        int[] a = new int[MAX];
        java.util.Arrays.fill(a, -1);
        return a;
    }
    private final int[] xs = new int[MAX], ys = new int[MAX];
    private final boolean[] lifting = new boolean[MAX];
    private final Set<Integer> ignored = new HashSet<>();   // 6 本目以降＝離れるまで送らない（資料: 新しい指は抑える）
    private boolean dirty;

    /** 今乗っている指の全部（{pointerId, x, y}・x,y は 0〜LOGICAL_MAX）。無い指は離れた＝次の1回だけ Tip を下ろして送る。 */
    public synchronized void update(int[][] snap) {
        boolean[] seen = new boolean[MAX];
        Set<Integer> now = new HashSet<>();
        for (int[] p : snap) {
            now.add(p[0]);
            if (ignored.contains(p[0])) continue;
            int s = slotOf(p[0]);
            if (s < 0) s = freeSlot();
            if (s < 0) {
                ignored.add(p[0]);
                continue;
            }
            pid[s] = p[0];
            xs[s] = clamp(p[1]);
            ys[s] = clamp(p[2]);
            lifting[s] = false;
            seen[s] = true;
        }
        ignored.retainAll(now);
        for (int s = 0; s < MAX; s++) if (pid[s] >= 0 && !seen[s]) lifting[s] = true;   // 離れた（位置は最後のまま・同じ番号が戻っても別の枠）
        dirty = true;
    }

    /** 全部離す（画面を離れた・並べ替え・道が変わった）。 */
    public synchronized void clear() {
        for (int s = 0; s < MAX; s++) if (pid[s] >= 0) lifting[s] = true;
        ignored.clear();
        dirty = true;
    }

    /** 乗っている（離れかけでない）枠だけ。離れかけの枠を同じ番号の新しい指に使い回すと Tip 0 が届かず跳ぶ。 */
    private int slotOf(int p) {
        for (int s = 0; s < MAX; s++) if (pid[s] == p && !lifting[s]) return s;
        return -1;
    }

    private int freeSlot() {
        for (int s = 0; s < MAX; s++) if (pid[s] < 0) return s;
        return -1;
    }

    static int clamp(int v) {
        return Math.max(0, Math.min(LOGICAL_MAX, v));
    }

    /** 指が乗っている・離した報告がまだ（送り担当が送り続ける）。 */
    public synchronized boolean active() {
        for (int s = 0; s < MAX; s++) if (pid[s] >= 0) return true;
        return false;
    }

    /**
     * 1回分の報告（印は付けない・LEN バイト）。指が無ければ null。
     * 離れた指はこの1回だけ Tip 0 で送り、その後は空ける（資料の「離れる時は Tip を下ろして最後の位置」）。nowMs は Scan Time（100µs）に。
     */
    public synchronized byte[] frame(long nowMs) {
        if (!active()) {
            dirty = false;
            return null;
        }
        byte[] r = new byte[LEN];
        int n = 0;
        for (int s = 0; s < MAX; s++) {
            if (pid[s] < 0) continue;
            int o = n * FINGER_LEN;
            boolean tip = !lifting[s] && surfaceOn();
            r[o] = (byte) (0x01 | (tip ? 0x02 : 0) | (s << 2));   // Confidence 1・Tip・Contact ID（枠の番号）
            r[o + 1] = (byte) xs[s];
            r[o + 2] = (byte) (xs[s] >> 8);
            r[o + 3] = (byte) ys[s];
            r[o + 4] = (byte) (ys[s] >> 8);
            n++;
        }
        int st = (int) ((nowMs * 10) & 0xFFFF);
        r[MAX * FINGER_LEN] = (byte) st;
        r[MAX * FINGER_LEN + 1] = (byte) (st >> 8);
        r[MAX * FINGER_LEN + 2] = (byte) n;
        r[MAX * FINGER_LEN + 3] = 0;   // ボタン（パネルは押さない＝叩くのは Windows の判断）
        for (int s = 0; s < MAX; s++) {
            if (pid[s] >= 0 && lifting[s]) {
                pid[s] = -1;
                lifting[s] = false;
            }
        }
        dirty = false;
        return r;
    }

    /** px → パネルの座標（0.05mm）。pxPerMm＝画面の 1mm の px。 */
    public static int toLogical(float px, float pxPerMm) {
        return clamp(Math.round(px / pxPerMm * PER_MM));
    }
}
