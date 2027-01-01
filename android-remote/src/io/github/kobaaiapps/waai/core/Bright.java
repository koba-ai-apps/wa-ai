package io.github.kobaaiapps.waai.core;

/** ⚙「画面の明るさ」（PC 版の同じ設定と同じ言葉）: 端末に合わせる（既定）・明るい・暗い。Android に頼らない。 */
public final class Bright {
    private Bright() {
    }

    /** ui の鍵。 */
    public static final String PREF = "bright";
    public static final String SYSTEM = "system", LIGHT = "light", DARK = "dark";
    public static final String[] VALUES = {SYSTEM, LIGHT, DARK};

    public static String normalize(String v) {
        return LIGHT.equals(v) || DARK.equals(v) ? v : SYSTEM;
    }

    public static int index(String v) {
        String n = normalize(v);
        return LIGHT.equals(n) ? 1 : DARK.equals(n) ? 2 : 0;
    }

    /** 暗い画面にするか（systemNight＝端末が今暗い）。 */
    public static boolean night(String v, boolean systemNight) {
        String n = normalize(v);
        return SYSTEM.equals(n) ? systemNight : DARK.equals(n);
    }
}
