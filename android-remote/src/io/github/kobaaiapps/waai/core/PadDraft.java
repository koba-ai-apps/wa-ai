package io.github.kobaaiapps.waai.core;

/**
 * トラックパッドの帯の欄の打ちかけが、どの PC の相手の時に書かれた物か（Android に頼らない＝試験できる）。
 * 欄に字がある間・じかに打つ待ちの間は自動で PC を切り替えない。相手が替わった後は、前の PC の時の字を自動では送らない（字は消さない・
 * ⏎・送信を押せば今の PC へ送る）。今の相手が分からない（担当がまだ無い）間と、誰に書いたか分からない字も、自動では送らない。
 */
public final class PadDraft {
    private boolean has;    // 欄に字がある
    private String owner;   // 欄の字を書いた時の相手（null＝分からない）

    /** 相手の印: 2台目からの PC はその id・メインの PC は PC の id（分からない古い物は "main"）＝メインの中身が入れ替われば別の相手。 */
    public static String key(String curPcId, String mainHost) {
        return curPcId != null ? curPcId : mainHost != null ? mainHost : PcStore.MAIN;
    }

    /** 欄の字が変わった（len＝今の字数・cur＝今の相手・分からなければ null）。 */
    public void changed(int len, String cur) {
        if (len == 0) {
            has = false;
            owner = null;
        } else if (!has) {
            has = true;
            owner = cur;
        }
    }

    /** 欄の字を自動では送らない。 */
    public boolean held(String cur) {
        return has && (cur == null || owner == null || !owner.equals(cur));
    }

    /** 人が ⏎・送信を押した＝今の相手へ送る。 */
    public void claim(String cur) {
        if (has && cur != null) owner = cur;
    }

    /** 画面を作り直す前の控え。 */
    public String owner() {
        return owner;
    }

    /** 欄に入れる字の書いた相手を言う（控えの戻し・声の入力）。o が null なら分からない字。 */
    public void restore(String o) {
        has = true;
        owner = o;
    }

    /** 自動の切り替えを止めるか（len＝欄の字数・pending＝じかに打つ待ちがある）。 */
    public static boolean blocksSwitch(int len, boolean pending) {
        return len > 0 || pending;
    }

    /** 打ちかけで自動の切り替えを飛ばした覚え: 知らせは 1 度・欄が空になったら 1 回だけ試し直す。 */
    public static final class Skipped {
        private boolean skipped;

        /** 飛ばした。知らせる時（最初の 1 度）なら true。 */
        public boolean skip() {
            boolean first = !skipped;
            skipped = true;
            return first;
        }

        /** 欄が空になった。飛ばしていた（試し直す）なら true。 */
        public boolean cleared() {
            boolean was = skipped;
            skipped = false;
            return was;
        }

        /** 相手が替わった＝忘れる。 */
        public void forget() {
            skipped = false;
        }
    }
}
