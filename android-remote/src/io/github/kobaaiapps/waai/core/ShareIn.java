package io.github.kobaaiapps.waai.core;

import java.util.ArrayList;
import java.util.List;

/**
 * ほかのアプリからの「共有」を読む決め（Android に頼らない＝試験できる）。字・URL は選んだ会話の入力欄の書きかけに足す（自動では送らない）。
 * 中身の型が思った物と違う Intent でも落ちないように、値は型を確かめてから使う。
 */
public final class ShareIn {
    private ShareIn() {
    }

    /** 型が合えばその値・違えば null。 */
    public static <T> T one(Object o, Class<T> type) {
        return type.isInstance(o) ? type.cast(o) : null;
    }

    /** 並びの中の型が合う物だけ（並びでなければ空）。 */
    public static <T> List<T> many(Object o, Class<T> type) {
        List<T> out = new ArrayList<>();
        if (o instanceof List) {
            for (Object x : (List<?>) o) if (type.isInstance(x)) out.add(type.cast(x));
        }
        return out;
    }

    /**
     * 共有の字と件名から足す字（無ければ null）。ブラウザは件名＝ページの題・字＝URL。字に件名が入っていれば件名は足さない。
     * hasFiles＝写真・ファイルも一緒: 字が無い時の件名は足さない（ファイルの名前のような物）。
     */
    public static String text(CharSequence subject, CharSequence text, boolean hasFiles) {
        String s = subject == null ? "" : subject.toString().trim();
        String t = text == null ? "" : visible(text.toString()).trim();
        s = visible(s).trim();
        if (t.isEmpty()) return s.isEmpty() || hasFiles ? null : s;
        return s.isEmpty() || t.contains(s) ? t : s + "\n" + t;
    }

    /**
     * 字の向きを変える印・見えない制御の字を落とす（画面の見た目と送る字が食い違わないように・改行はそろえる）。
     * 絵文字をつなぐ ZWJ は残す。
     */
    static String visible(String s) {
        String a = CopyText.strip(s).replace('\u2028', '\n').replace('\u2029', '\n');
        StringBuilder b = new StringBuilder(a.length());
        for (int i = 0; i < a.length(); ) {
            int c = a.codePointAt(i);
            if (c == 0x200D || Character.getType(c) != Character.FORMAT) b.appendCodePoint(c);
            i += Character.charCount(c);
        }
        return b.toString();
    }

    /**
     * 預かった共有の字の行き先を今聞くか: 字があり・まだ一覧を出していない・共有から起きた直後の待ちでない・チャットのパネルが出ていて・
     * つながった（会話の一覧が出せる）。
     */
    public static boolean askNow(boolean pending, boolean armed, boolean opening, boolean boardShown, boolean connected) {
        return pending && !armed && !opening && boardShown && connected;
    }

    /** 書きかけの後ろに足す（書きかけは消さない）。 */
    public static String append(String draft, String add) {
        if (add == null || add.isEmpty()) return draft == null ? "" : draft;
        if (draft == null || draft.isEmpty()) return add;
        return draft.endsWith("\n") ? draft + add : draft + "\n" + add;
    }

    /** 欄の上限で切る（絵文字の 2 つ組の途中では切らない）。 */
    public static String cut(String s, int max) {
        if (s.length() <= max) return s;
        int n = max > 0 && Character.isHighSurrogate(s.charAt(max - 1)) ? max - 1 : max;
        return s.substring(0, n);
    }
}
