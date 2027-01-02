package io.github.kobaaiapps.waai.core;

import java.util.HashMap;
import java.util.LinkedHashSet;
import java.util.Map;
import java.util.Set;

/**
 * 画面の字の表（キー → 日本語・English）。（設計 4-3）の芽を、「英語切り替え」の段1で広げた物。
 * <b>PC 版の pc-client/core/src/i18n/table.rs と同じ決め</b>: キーは <code>&lt;場所&gt;.&lt;名前&gt;</code>・数や名前の入る所は <code>{n}</code>・<code>{pc}</code> の穴
 * （日本語と英語で同じ穴の名前）・英語の単数は <code>キー.one</code>・英語は世間のアプリの一般の英語。
 * <b>新しく書く画面の字は必ずここへ</b>（行は MsgList・MsgConv・MsgSet・MsgMisc の 4 つの表に場所ごと＝1 つの class にすると JVM の 64KB の限りを越える）。
 * 言葉は「端末に合わせる（既定）・日本語・English」（{@link #setMode}）。Android に頼らない（試験は MsgTest・NewCoreTest）。
 */
public final class Msg {
    private Msg() {
    }

    public static final String SYSTEM = "system", JA = "ja", EN = "en";

    private static final Map<String, String> JA_MAP = new HashMap<>();
    private static final Map<String, String> EN_MAP = new HashMap<>();
    /** 表の行の並び（キーの重なりを試験が数える）。 */
    private static final java.util.List<String> ORDER = new java.util.ArrayList<>();

    static {
        add(MsgList.R);
        add(MsgConv.R);
        add(MsgSet.R);
        add(MsgMisc.R);
        add(MsgApp.R);
        add(MsgBt.R);
        add(MsgDiag.R);
    }

    private static void add(String[] rows) {
        for (int i = 0; i + 2 < rows.length; i += 3) {
            ORDER.add(rows[i]);
            JA_MAP.put(rows[i], rows[i + 1]);
            EN_MAP.put(rows[i], rows[i + 2]);
        }
    }

    private static volatile boolean en;
    private static volatile String mode = SYSTEM;

    /**
     * 言葉の選び（system・ja・en）。system は端末の言語（Locale の language）が ja なら日本語・それ以外は English。
     * 知らない値は system と同じ。
     */
    public static void setMode(String m, String deviceLang) {
        String v = JA.equals(m) || EN.equals(m) ? m : SYSTEM;
        mode = v;
        en = EN.equals(v) || (SYSTEM.equals(v) && !"ja".equalsIgnoreCase(deviceLang == null ? "" : deviceLang));
        Names.refresh();   // 選び肢の字の列（配列）も今の言葉へ
    }

    /** 今の選び（system・ja・en）。 */
    public static String mode() {
        return mode;
    }

    /** 今 English か。 */
    public static boolean isEn() {
        return en;
    }

    /** 試験: 言葉を決めて固定する（"ja" か "en"）。 */
    public static void force(boolean english) {
        setMode(english ? EN : JA, null);
    }

    /** キーの字に名前つきの値を入れる（{名前}）。無いキーはキーのまま（落とさない）。 */
    public static String t(String key, String... kv) {
        String s = en ? EN_MAP.get(key) : JA_MAP.get(key);
        if (s == null) s = JA_MAP.get(key);
        if (s == null) return key;
        return fill(s, kv);
    }

    /** 数つき: {n} に n を入れる。English の n＝1 は「キー.one」があればそれ（1 minute ago）。日本語は単数と複数を分けない。 */
    public static String n(String key, long n, String... kv) {
        String k = key;
        if (en && n == 1 && EN_MAP.containsKey(key + ".one")) k = key + ".one";
        String[] a = new String[kv.length + 2];
        a[0] = "n";
        a[1] = String.valueOf(n);
        System.arraycopy(kv, 0, a, 2, kv.length);
        return t(k, a);
    }

    private static String fill(String s, String[] kv) {
        for (int i = 0; i + 1 < kv.length; i += 2) s = s.replace("{" + kv[i] + "}", kv[i + 1] == null ? "" : kv[i + 1]);
        return s;
    }

    /** 試験: 表のキーの並び（重なりを含む）。 */
    public static java.util.List<String> order() {
        return ORDER;
    }

    /** 試験: 表のキーの集まり。 */
    public static Set<String> keys() {
        return new LinkedHashSet<>(JA_MAP.keySet());
    }

    /** 試験: 日本語の字。 */
    public static String ja(String key) {
        return JA_MAP.get(key);
    }

    /** 試験: English の字。 */
    public static String en(String key) {
        return EN_MAP.get(key);
    }
}
