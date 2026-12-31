package io.github.kobaaiapps.waai.core;

/**
 * 動画の戻し手の選び方と、作る段ごとに付ける
 * 低い遅れの印（Android に頼らない＝試験できる）。
 * Moonlight（MediaCodecHelper）と同じく、
 * Qualcomm では「速く回す（operating-rate）」と「実時間（priority 0）」を一緒に付けない。qti の印（戻した順のまま・低い遅れ）を
 * 速く回すと離しても試す（速く回すの値そのものを受けない戻し手でも qti の印を付けられるように）。速く回すは最大と 120 の2通り。
 * 段: Qualcomm＝0: low-latency・qti 2つ・速く回す（最大）／1: low-latency・qti 2つ・速く回す（120）／2: qti 2つだけ／
 * 3: 速く回す（最大）／4: 速く回す（120）／5: 実時間／6: なし。
 * ほか＝0: low-latency・実時間／1: 実時間／2: 速く回す（最大）／3: 速く回す（120）／4: low-latency／5〜6: なし。
 */
public final class DecPick {
    private DecPick() {
    }

    /** 作る段の数（0 が一番多く印を付ける・作れなければ次の段）。 */
    public static final int TRIES = 7;
    public static final int RATE_MAX = Short.MAX_VALUE, RATE_MID = 120;

    /** 戻し手の名前: ハードのうち Codec2 の QTI（c2.qti.）を先に、無ければ最初のハード。守りの要る物（.secure）は外す。無ければ null（既定）。 */
    public static String pickName(String[] names, boolean[] hw) {
        String first = null;
        for (int i = 0; i < names.length && i < hw.length; i++) {
            String n = names[i];
            if (!hw[i] || n == null || n.endsWith(".secure")) continue;
            if (n.startsWith("c2.qti.")) return n;
            if (first == null) first = n;
        }
        return first;
    }

    /** Qualcomm の戻し手か（名前で）。 */
    public static boolean qti(String codecName) {
        return codecName != null && (codecName.startsWith("OMX.qcom.") || codecName.startsWith("c2.qti."));
    }

    /** Android 11 の公式の印（KEY_LOW_LATENCY）と MediaTek・Amlogic の vdec-lowlatency。 */
    public static boolean lowLatency(int t, String codecName) {
        return qti(codecName) ? t <= 1 : (t == 0 || t == 4);
    }

    public static boolean qtiPictureOrder(int t, String codecName) {
        return qti(codecName) && t <= 2;
    }

    public static boolean qtiLowLatency(int t, String codecName) {
        return qti(codecName) && t <= 2;
    }

    /** 速く回す（KEY_OPERATING_RATE）の値（0＝付けない）。 */
    public static int rate(int t, String codecName) {
        if (qti(codecName)) return t == 0 || t == 3 ? RATE_MAX : t == 1 || t == 4 ? RATE_MID : 0;
        return t == 2 ? RATE_MAX : t == 3 ? RATE_MID : 0;
    }

    /** 実時間（KEY_PRIORITY 0）。速く回すとは同じ段に付けない。 */
    public static boolean priority0(int t, String codecName) {
        return qti(codecName) ? t == 5 : t <= 1;
    }

    /**
     * 作り直しの呼びで付けた「悪い段」の印を残すか。1つでも開けた時だけ残す（開けた＝落ちた段は段のせい）。
     * 全段が落ちた＝面が無効・他が戻し手を使い切っている等で段のせいではない＝残すと 10 分、印なしの遅い段でしか開かなくなる。
     */
    public static boolean keepMarks(boolean openedAny) {
        return openedAny;
    }

    /** 記録の1行用（ASCII）。 */
    public static String describe(int t, String codecName) {
        StringBuilder b = new StringBuilder();
        if (lowLatency(t, codecName)) b.append(" low-latency vdec-lowlatency");
        if (qtiPictureOrder(t, codecName)) b.append(" qti-picture-order");
        if (qtiLowLatency(t, codecName)) b.append(" qti-low-latency");
        int r = rate(t, codecName);
        if (r > 0) b.append(" operating-rate=").append(r == RATE_MAX ? "max" : String.valueOf(r));
        if (priority0(t, codecName)) b.append(" priority");
        return b.length() == 0 ? "none" : b.toString().trim();
    }
}
