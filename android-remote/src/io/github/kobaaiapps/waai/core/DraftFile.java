package io.github.kobaaiapps.waai.core;

import java.io.File;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.Base64;
import java.util.List;

/**
 * 会話の書きかけを端末の files/ に保存する（最近のアプリから消して戻しても残る）。
 * 中身は {@code Conv.Drafts.save()} の「PC・会話の番号・字」の 3 つ組をそのまま（上限は Drafts のまま＝PC ごとに 16 本・6 台）。
 * 形: 先頭行 {@code tact-drafts 1}・以降 1 行 1 本「PC（base64url）TAB 会話の番号 TAB 字（base64url）」。tmp に書いて rename。
 * 壊れた行だけ読み飛ばす。読み戻しは {@code Drafts.restore}（今ある書きかけは上書きしない・形の外の番号は捨てる）。
 */
public final class DraftFile {
    static final String HEAD = "tact-drafts 1";

    private DraftFile() {
    }

    private static String b64(String s) {
        return Base64.getUrlEncoder().withoutPadding().encodeToString(s.getBytes(StandardCharsets.UTF_8));
    }

    private static String unb64(String s) {
        return new String(Base64.getUrlDecoder().decode(s), StandardCharsets.UTF_8);
    }

    /** 3 つ組を保存する（空でも書く＝送って全部消えた状態が残る）。書けたか。 */
    public static boolean save(File f, String[] triples) {
        StringBuilder b = new StringBuilder(HEAD).append('\n');
        if (triples != null)
            for (int i = 0; i + 2 < triples.length; i += 3)
                if (triples[i] != null && triples[i + 1] != null && triples[i + 2] != null && !triples[i].isEmpty() && !triples[i + 2].isEmpty())
                    b.append(b64(triples[i])).append('\t').append(triples[i + 1]).append('\t').append(b64(triples[i + 2])).append('\n');
        return ReadMarks.writeAtomic(f, b.toString());
    }

    /** 3 つ組を読む（無い・壊れた＝空）。 */
    public static String[] load(File f) {
        String text;
        try {
            text = new String(Files.readAllBytes(f.toPath()), StandardCharsets.UTF_8);
        } catch (java.io.IOException | RuntimeException e) {
            return new String[0];
        }
        String[] ls = text.split("\n", -1);
        List<String> out = new ArrayList<>();
        if (ls.length == 0 || !ls[0].equals(HEAD)) return new String[0];
        for (int i = 1; i < ls.length; i++) {
            String[] p = ls[i].split("\t", -1);
            if (p.length != 3) continue;
            try {
                String pc = unb64(p[0]), t = unb64(p[2]);
                if (pc.isEmpty() || t.isEmpty()) continue;
                out.add(pc);
                out.add(p[1]);
                out.add(t);
            } catch (RuntimeException e) {
                // 壊れた行は読み飛ばす
            }
        }
        return out.toArray(new String[0]);
    }
}
