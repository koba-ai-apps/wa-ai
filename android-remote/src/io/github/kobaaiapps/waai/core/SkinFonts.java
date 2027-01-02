package io.github.kobaaiapps.waai.core;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;

/**
 * 書体・太さ・字の大きさはスキンごとに覚える（Android に頼らない）。画面が読むのは今まで通りの鍵（今のスキンの値）で、
 * スキンを替える時に「今の値を今のスキンの控えへ→替える先の控えを今の値へ」と入れ替える。控えの鍵は「skin番号.鍵」。
 * 配色・言葉・明るさは共通のまま。
 */
public final class SkinFonts {
    private SkinFonts() {
    }

    /** 初めての控えを作った印。 */
    public static final String DONE = "skinFonts1";

    /** スキンごとに覚える鍵。 */
    public static List<String> keys() {
        List<String> l = new ArrayList<>();
        l.add(Face.PREF);
        l.add(TextScale.WEIGHT_KEY);
        for (String k : TextScale.KEYS) l.add(k);
        return l;
    }

    public static String slot(int skin, String key) {
        return "skin" + skin + "." + key;
    }

    /** 変える物（値が null なら消す＝既定に戻る）。 */
    public static Map<String, Object> start(Map<String, ?> prefs) {
        Map<String, Object> out = new HashMap<>();
        if (Boolean.TRUE.equals(prefs.get(DONE))) return out;
        for (int skin : SkinTable.ORDER) for (String k : keys()) out.put(slot(skin, k), prefs.get(k));   // 上げただけでは何も変わらない
        out.put(DONE, Boolean.TRUE);
        return out;
    }

    public static Map<String, Object> change(Map<String, ?> prefs, int from, int to) {
        Map<String, Object> out = new HashMap<>();
        if (from == to) return out;
        for (String k : keys()) {
            out.put(slot(from, k), prefs.get(k));
            out.put(k, prefs.get(slot(to, k)));
        }
        return out;
    }

    /** どこかのスキンが使っている書体のファイルの名前（current＝今のスキン＝控えでなく今の値を見る）。 */
    public static Set<String> usedFiles(Map<String, ?> prefs, int current) {
        Set<String> used = new HashSet<>();
        add(used, prefs.get(Face.PREF));
        for (int skin : SkinTable.ORDER) if (skin != current) add(used, prefs.get(slot(skin, Face.PREF)));
        return used;
    }

    private static void add(Set<String> used, Object face) {
        String n = face instanceof String ? Face.fileName((String) face) : null;
        if (n != null) used.add(n);
    }

    /**
     * 写した書体のファイルの置き名: name をほかのスキンが使っていて中身が違う（taken に入る）なら「名前-2.ttf」のように別の名前にする。
     */
    public static String freeName(String name, Set<String> taken) {
        if (!taken.contains(name)) return name;
        int dot = name.lastIndexOf('.');
        String base = dot > 0 ? name.substring(0, dot) : name, ext = dot > 0 ? name.substring(dot) : "";
        for (int i = 2; ; i++) {
            String suffix = "-" + i;
            String b = base.length() + suffix.length() + ext.length() > 80 ? base.substring(0, 80 - suffix.length() - ext.length()) : base;
            String n = b + suffix + ext;
            if (!taken.contains(n)) return n;
        }
    }
}
