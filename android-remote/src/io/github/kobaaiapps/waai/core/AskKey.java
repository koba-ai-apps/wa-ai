package io.github.kobaaiapps.waai.core;

import java.util.List;

/**
 * 許可・質問のカードの「同じ問いか」の鍵（Android に依らない・試験は NoteTest）。
 * 前の質問の鍵はカードの中身の印（Reply.sig＝出した時刻・題・要約・本文・注釈まで入る）で、問い文・選択肢と関係ない所が揺れるたびに別の問いと見なされ、
 * カードが作り直されて畳んだ状態・書きかけの一言・誤タップの守り（出てから 0.5 秒）が毎回やり直しになっていた。
 * <ul>
 * <li>問いの同一性（{@link #perm}・{@link #ask}）＝会話の番号＋問い文＋選択肢だけ。同じなら作り直さず、畳み・一言の字・守りを引き継ぐ。</li>
 * <li>見た目の中身（{@link #permContent}・{@link #askContent}）＝同じ問いの中で替わる物（ボタンの並び・注釈・自分の言葉の欄）。変われば中身だけ作り直す（状態は引き継ぐ）。</li>
 * </ul>
 */
public final class AskKey {
    private AskKey() {
    }

    /**
     * 許可の問いの同一性（会話＋問いの番＋道具と中身の全文）。番が同じまま中身だけ替わる相手（Antigravity 等）でも、
     * 中身が替われば別の問い＝守りを数え直し、全文のウィンドウを閉じ、答える前の照らしで落とす。
     */
    public static String perm(String lid, String rid, String tool, String detail) {
        return "p\n" + lid + "\n" + rid + "\n" + tool + "\n" + detail;
    }

    /** 許可のカードの見た目の中身（ボタンの並びと、拒否の一言の有無）。 */
    public static String permContent(Object rows, boolean note) {
        return rows + "\n" + note;
    }

    /** 返事のパネルのカード（送る直前に、描いたカードと今のカードを照らす）。 */
    public static String reply(long id, String summary, String body, String question, Object options, Object notes) {
        return "r\n" + id + "\n" + summary + "\n" + body + "\n" + question + "\n" + options + "\n" + notes;
    }

    /** 質問の同一性（会話＋問い文＋選択肢）。lid が無い時は空。 */
    public static String ask(String lid, String question, List<String> options) {
        return "a\n" + (lid == null ? "" : lid) + "\n" + (question == null ? "" : question.trim()) + "\n" + options;
    }

    /** 質問のカードの見た目の中身（注釈と自分の言葉の欄）。 */
    public static String askContent(List<String> notes, boolean other) {
        return notes + "\n" + other;
    }
}
