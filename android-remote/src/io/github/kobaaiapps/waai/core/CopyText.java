package io.github.kobaaiapps.waai.core;

import java.util.ArrayList;
import java.util.List;

/**
 * 会話の流れでコピーする字（文 1 つ・コードの枠・ツールの行）。Android に依らない（試験は CopyTest）。
 * PC 版の同じ決まりは pc-client/core/src/copy.rs（字の作りをそろえる）。
 * <ul>
 * <li><b>写す字は元の字（Markdown のまま）</b>。画面の飾り（太字・見出しの大きさ・区切りの帯・箇条書きの点・表の「見出し：値」）を外した字にはしない。
 *     コードの枠は中身だけ（囲みの ``` は付けない）。</li>
 * <li>画面だけの物は入れない: 長い返事を畳んだ「続きを開く」・実行中の印・時刻。畳んでいても全文を写す。</li>
 * <li>見えない字は外す（幅の無い空白・字の向きを変える印・BOM・ソフトハイフン・改行とタブ以外の制御の字）。絵文字をつなぐ ZWJ（U+200D）は残す。</li>
 * <li>鍵・合言葉はサーバーが送る前に伏せている（pc-remote の secret_redact）。ここにあるのは伏せた後の字だけ。</li>
 * </ul>
 */
public final class CopyText {
    private CopyText() {
    }

    /** 写す字から外す、見えない字か。 */
    static boolean invisible(int c) {
        return c == 0x00AD || c == 0x200B || c == 0x200C || c == 0x200E || c == 0x200F
                || (c >= 0x202A && c <= 0x202E) || (c >= 0x2060 && c <= 0x2064) || (c >= 0x2066 && c <= 0x2069) || c == 0xFEFF
                || (Character.isISOControl(c) && c != '\n' && c != '\t');
    }

    /** 改行をそろえ、見えない字を外す（前後は落とさない）。 */
    static String strip(String s) {
        if (s == null) return "";
        s = s.replace("\r\n", "\n").replace('\r', '\n');
        StringBuilder b = new StringBuilder(s.length());
        for (int i = 0; i < s.length(); ) {
            int c = s.codePointAt(i);
            if (!invisible(c)) b.appendCodePoint(c);
            i += Character.charCount(c);
        }
        return b.toString();
    }

    /** 終わりの空白・改行を落とす。 */
    static String trimEnd(String s) {
        int e = s.length();
        while (e > 0 && Character.isWhitespace(s.charAt(e - 1))) e--;
        return s.substring(0, e);
    }

    /** 写す字の掃除: 見えない字を外し、頭の空の行と終わりの空白を落とす（1 行目の字下げ・行の中はそのまま）。 */
    public static String clean(String s) {
        s = strip(s);
        int start = 0;
        while (true) {
            int nl = s.indexOf('\n', start);
            if (nl < 0 || !s.substring(start, nl).trim().isEmpty()) break;
            start = nl + 1;
        }
        return trimEnd(s.substring(start));
    }

    /** 会話の文 1 つ（AI の返事・自分の発言・サーバーの知らせ）を写す字。元の Markdown のまま。 */
    public static String message(String text) {
        return clean(text);
    }

    /** 本文の中のコードの枠の中身（出てくる順）。画面の読み方（Md.parse）と同じ＝画面の n 番目の枠と同じ物。 */
    public static List<String> codes(String text) {
        List<String> out = new ArrayList<>();
        for (Md.Block b : Md.parse(text)) if (b.type == Md.CODE) out.add(code(b.text));
        return out;
    }

    /** コードの枠 1 つの中身を写す字（終わりの改行・空白は落とす・頭の字下げは残す）。 */
    public static String code(String body) {
        return trimEnd(strip(body));
    }

    /** ツールの行 1 つ: 対象（命令・ファイル名・説明）の 1 行と、続けて差分の行。対象が空なら名前。 */
    public static String tool(String name, String desc, List<String> diff) {
        String head = desc == null || desc.trim().isEmpty() ? (name == null ? "" : name.trim()) : desc.trim();
        StringBuilder b = new StringBuilder(head);
        if (diff != null) for (String ln : diff) b.append('\n').append(ln);
        return clean(b.toString());
    }

    /** ツールの行（1 つか束）: 1 つずつの字を改行でつなぐ。 */
    public static String tools(List<Conv.Block> tools) {
        StringBuilder b = new StringBuilder();
        if (tools != null) for (Conv.Block t : tools) {
            String one = tool(t.toolName(), t.toolDesc(), t.diff());
            if (one.isEmpty()) continue;
            if (b.length() > 0) b.append('\n');
            b.append(one);
        }
        return b.toString();
    }
}
