package io.github.kobaaiapps.waai.core;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

/**
 * 画面共有の「Ctrl」の列に出すキー。列はこの表と、端末に覚えた並びから作る（Android に頼らない＝試験できる）。
 * 表の 1 件は「見せる字・送る物・読み上げの名前」＝後で Alt・Win や Tab・Enter を足す時はここに足す。今は A〜Z と 0〜9 の字だけ。
 */
public final class CtrlKeys {
    private CtrlKeys() {
    }

    public static final class Key {
        /** 覚えに使う印（今は小文字の 1 字）。 */
        public final String id;
        /** ボタンに見せる字。 */
        public final String show;
        /** PC へ送る字（小文字＝Shift が付かない）。 */
        public final char send;
        /** 何が起きるかの名前の訳のキー（無ければ null）。 */
        public final String meaning;
        /** 押すとウィンドウが閉じる。 */
        public final boolean closes;

        Key(char c) {
            id = String.valueOf(c);
            show = String.valueOf(Character.toUpperCase(c));
            send = c;
            meaning = NAMED.indexOf(c) >= 0 ? "ck.m_" + c : null;
            closes = CLOSING.indexOf(c) >= 0;
        }

        /** 送った事の短い表示（例「Ctrl+C」）。 */
        public String chord(boolean shift) {
            return (shift ? "Ctrl+Shift+" : "Ctrl+") + show;
        }

        /** 読み上げの名前（例「Ctrl+C（コピー）」）。 */
        public String say(boolean shift) {
            String s = chord(shift);
            if (meaning != null && !shift) s = Msg.t("ck.named", "k", s, "what", Msg.t(meaning));
            return closes ? s + Msg.t("usage.sep") + Msg.t("ck.closes") : s;
        }
    }

    private static final String NAMED = "acvxzysfpnotrwqd", CLOSING = "wq";
    /** 選べる字（この順で設定の頁に並ぶ）。 */
    public static final String CHOICES = "abcdefghijklmnopqrstuvwxyz0123456789";
    public static final String DEFAULT = "c,v,x,z,a,s,f,d";
    public static final int MAX = 16;

    private static final List<Key> ALL;

    static {
        List<Key> l = new ArrayList<>();
        for (int i = 0; i < CHOICES.length(); i++) l.add(new Key(CHOICES.charAt(i)));
        ALL = Collections.unmodifiableList(l);
    }

    public static List<Key> all() {
        return ALL;
    }

    public static Key of(String id) {
        for (Key k : ALL) if (k.id.equals(id)) return k;
        return null;
    }

    /** 覚え（"c,v,…"）→ 列の並び。覚えが無い・1 つも読めない時は初期設定。知らない印・重なり・上限の外は捨てる。 */
    public static List<Key> parse(String saved) {
        List<Key> out = read(saved);
        return out.isEmpty() ? read(DEFAULT) : out;
    }

    private static List<Key> read(String s) {
        List<Key> out = new ArrayList<>();
        if (s == null) return out;
        for (String p : s.split(",")) {
            Key k = of(p.trim());
            if (k != null && !out.contains(k) && out.size() < MAX) out.add(k);
        }
        return out;
    }

    public static String join(List<Key> l) {
        StringBuilder b = new StringBuilder();
        for (Key k : l) {
            if (b.length() > 0) b.append(',');
            b.append(k.id);
        }
        return b.toString();
    }

    /** 設定で 1 つ押した: 入っていれば外し（最後の 1 つは残す）、無ければ末尾に足す（上限なら足さない）。 */
    public static List<Key> toggle(List<Key> cur, String id) {
        List<Key> out = new ArrayList<>(cur);
        Key k = of(id);
        if (k == null) return out;
        if (out.contains(k)) {
            if (out.size() > 1) out.remove(k);
        } else if (out.size() < MAX) {
            out.add(k);
        }
        return out;
    }

    /** USB キーボードの番号（Bluetooth の道・字と数字は JIS も US も同じ）。送れない字は -1。 */
    static int hid(char c) {
        if (c >= 'a' && c <= 'z') return 0x04 + (c - 'a');
        if (c >= '1' && c <= '9') return 0x1E + (c - '1');
        return c == '0' ? 0x27 : -1;
    }

    /** 今この端末から送れるか・送れない訳。 */
    public enum Why { OK, VIEW_ONLY, EDITING, DOWN, OLD_PC }

    /** ready＝今の道がつながっている・mods＝サーバーが Ctrl の押したままを受ける（Bluetooth はいつも）。 */
    public static Why why(boolean viewOnly, boolean editing, boolean ready, boolean mods) {
        return viewOnly ? Why.VIEW_ONLY : editing ? Why.EDITING : !ready ? Why.DOWN : !mods ? Why.OLD_PC : Why.OK;
    }
}
