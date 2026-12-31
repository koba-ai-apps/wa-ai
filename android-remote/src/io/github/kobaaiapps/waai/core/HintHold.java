package io.github.kobaaiapps.waai.core;

/**
 * 会話の入力欄の案内文（hint）を今替えてよいか（Android に依らない）。
 * <p>
 * Android の TextView は、字が入っていても案内文の高さを測りに入れる（{@code getDesiredHeight} が本文と案内文の高い方・
 * 案内文は maxLines でも切らない＝SDK 36.1 の TextView.java で確かめた）。案内文は会話の様子（作業中・考え中・止める）で 1〜3 行に替わる＝
 * 打っている間（変換中も）に PC の会話の様子が替わると、見えていない案内文のせいで欄の高さが 1 行分伸び縮みし、箱の上の端が上下に動いていた。
 * <p>
 * 決まり: 欄に字がある間（変換中の未確定の字も）は案内文を替えない（見えていないので替えなくても困らない）。欄が空になった時・
 * 見る会話が替わった時だけ今の様子の案内文にする。
 */
public final class HintHold {
    private HintHold() {
    }

    /**
     * @param fieldEmpty  欄が空（未確定の字も無い）
     * @param composing   変換中（BaseInputConnection.getComposingSpanStart が -1 でない）
     * @param convChanged 見る会話・PC が替わった（前の会話の案内文を残さない）
     */
    public static boolean apply(boolean fieldEmpty, boolean composing, boolean convChanged) {
        return convChanged || fieldEmpty && !composing;
    }
}
