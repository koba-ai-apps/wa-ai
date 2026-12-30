package io.github.kobaaiapps.waai.core;

/**
 * 会話を開いたままアプリを離れたら、開き直した時に同じ会話を出す
 * （Android に依らない・試験あり）。
 * <ul>
 * <li>覚えるのは相手の PC のカードの番号・証明書の値（pin）・会話の番号・見せる題だけ（会話の本文は端末に残さない）。</li>
 * <li>覚えは画面を写す（{@link #screen}）: 会話を出していれば覚える・会話を見ていなくて一覧が届いているか PC が覚えと違えば忘れる・つないでいる途中は触らない。
 *     人が手で PC を替えた時と、連携を消した時（{@link #forPc}）も忘れる。</li>
 * <li>担当（RemoteService）は画面を離れると止まり、見ていた会話を忘れる。開き直した画面が {@link Pending} を作り、毎秒と一覧が来た時に next を呼ぶ:
 *     別の PC につながっていれば切り替える → 一覧にその会話があれば済み → 無い・アーカイブ・PC の登録が替わった・つながらない時は一覧へ。</li>
 * </ul>
 */
public final class Resume {
    private Resume() {
    }

    /** 端末の設定（ui）に覚える名前。 */
    public static final String KEY = "resume";
    /** つながって一覧が来るまで待つ長さ（起動の最初の「接続中…」と同じ・過ぎたら一覧へ）。 */
    public static final long WAIT_MS = Front.PENDING_MAX_MS;
    static final int TITLE_MAX = 200;

    /** 覚える物。pin は証明書の値が無ければ ""。 */
    public static final class Mark {
        public final String pc, pin, lid, title;

        public Mark(String pc, String pin, String lid, String title) {
            this.pc = pc;
            this.pin = pin == null ? "" : pin;
            this.lid = lid;
            String t = title == null ? "" : title.replace('\n', ' ').replace('\r', ' ');
            if (t.length() > TITLE_MAX) t = t.substring(0, Character.isHighSurrogate(t.charAt(TITLE_MAX - 1)) ? TITLE_MAX - 1 : TITLE_MAX);
            this.title = t;
        }

        /** 保存する 1 本の字（PC・pin・会話・題を改行で区切る）。 */
        public String save() {
            return pc + "\n" + pin + "\n" + lid + "\n" + title;
        }
    }

    /** 保存した字を読む。無い・形が違う時は null。 */
    public static Mark load(String s) {
        if (s == null) return null;
        String[] f = s.split("\n", -1);
        if (f.length != 4 || f[2].isEmpty() || !NoteOpen.valid(f[0], f[2])) return null;
        return new Mark(f[0], f[1], f[2], f[3]);
    }

    public enum Keep {
        /** 今の会話を覚える。 */
        SAVE,
        /** 忘れる（一覧などを見ている）。 */
        FORGET,
        /** 触らない（まだ分からない）。 */
        AS_IS
    }

    /**
     * 画面を写して覚えをどうするか。chatShown＝チャットのパネルが出ている・listing＝一覧・newing＝新しい会話の画面・lid＝見ている会話・
     * listed＝今の接続から一覧を受けた（つながる前の一覧は「一覧を見ている」に数えない）・markPc＝覚えの PC（覚えが無ければ null）・curPc＝今の PC。
     * 会話を見ていなくて今の PC が覚えと違う時は、一覧がまだでも忘れる（替えた先が落ちていても、開き直しで前の PC へ引き戻さない）。
     * 開き直しの自分の切り替えの途中は、画面がこれを呼ばない。
     */
    public static Keep screen(boolean chatShown, boolean listing, boolean newing, String lid, boolean listed, String markPc, String curPc) {
        if (chatShown && !listing && !newing && lid != null) return Keep.SAVE;
        return listed || markPc != null && !markPc.equals(curPc) ? Keep.FORGET : Keep.AS_IS;
    }

    /** 保存した覚えがその PC の物か（その PC の連携を消す時に、覚え〈題を含む〉も消す）。 */
    public static boolean forPc(String saved, String pc) {
        Mark m = load(saved);
        return m != null && m.pc.equals(pc);
    }

    /**
     * 離れる前の中身を見せたままにしていて、届いた中身へ入れ替えてよいか。got＝流れの始めが来た・done＝始めの塊が揃った（様子の行が来た）・
     * waitedMs＝始めが来てからの長さ・settleMs＝これだけ待てば揃わなくても入れ替える。
     */
    public static boolean swap(boolean got, boolean done, long waitedMs, long settleMs) {
        return got && (done || waitedMs >= settleMs);
    }

    public enum Step {
        /** 設定・並べ替え・書くパネルの間＝画面を替えずに待つ。 */
        HOLD,
        /** 待たせている間に持ち時間が過ぎた＝黙ってやめる（画面は替えない）。 */
        EXPIRED,
        /** まだ（つないでいる・一覧を待っている）。 */
        WAIT,
        /** 覚えた PC へ切り替える。 */
        SWITCH,
        /** 一覧に無い＝一覧を頼み直す（1 回）。 */
        ASK_AGAIN,
        /** その会話がある＝済み。 */
        DONE,
        /** 会話が無い。 */
        GONE,
        /** アーカイブされた。 */
        ARCHIVED,
        /** その PC が登録に無い・証明書の値が違う。 */
        PC_CHANGED,
        /** 会話を出せない接続（Bluetooth・古いサーバー）。 */
        CANT,
        /** 待っても繋がらない。 */
        FAIL,
        /** 別の所で PC が替わった（手で選んだ・USB・自動の切り替え）＝やめる。 */
        CANCEL
    }

    /** 開き直した 1 回分の進み具合（画面の主のスレッドだけが触る）。 */
    public static final class Pending {
        public final Mark mark;
        public final long at;
        /** 画面がこの会話を担当へ言った（この後に別の会話へ替わっていたら人が選んだ）。 */
        public boolean watched;
        private boolean onPc, switched;
        private long askedAt = -1, cantSince = -1, listedAt = -1;

        public Pending(Mark mark, long nowMs) {
            this.mark = mark;
            this.at = nowMs;
        }

        /**
         * 次にすること。blocked＝設定・並べ替え・書くパネルを開いている（画面を替えない）・curPc＝今の PC のカード・regPin＝覚えた PC の今の登録の pin（登録に無ければ null・値が無ければ ""）・autoSwitched＝担当が自動で PC を替えた知らせが出ている・
         * busy＝PC の答えを待っている・ready＝会話を出せる・listed＝今の接続から一覧を受けた・has＝一覧にその会話がある・archived＝アーカイブした会話・
         * archKnown＝アーカイブの一覧が分かった（言わないサーバーは true）・cant＝会話を出せない接続と決まった。
         */
        public Step next(long nowMs, boolean blocked, String curPc, String regPin, boolean autoSwitched, boolean busy, boolean ready,
                boolean listed, boolean has, boolean archived, boolean archKnown, boolean cant) {
            long age = nowMs - at;
            if (blocked) {
                cantSince = -1;   // 閉じた後は、出せない接続が続いたかを数え直す
                return age >= WAIT_MS ? Step.EXPIRED : Step.HOLD;
            }
            if (regPin == null || !regPin.equals(mark.pin)) return Step.PC_CHANGED;
            if (!mark.pc.equals(curPc)) {
                if (onPc || switched || autoSwitched) return Step.CANCEL;
                if (busy) return age >= WAIT_MS ? Step.FAIL : Step.WAIT;
                switched = true;
                return Step.SWITCH;
            }
            onPc = true;
            if (!ready || !listed) {
                listedAt = -1;
                if (!cant) cantSince = -1;
                else if (cantSince < 0) cantSince = nowMs;
                if (cant && nowMs - cantSince >= NoteOpen.CANT_HOLD_MS && age >= NoteOpen.CANT_WAIT_MS) return Step.CANT;
                return age >= WAIT_MS ? Step.FAIL : Step.WAIT;
            }
            cantSince = -1;
            if (archived) return Step.ARCHIVED;
            if (listedAt < 0) listedAt = nowMs;
            // アーカイブの一覧は会話の一覧の後から来る＝分かるまで少し待つ（来なければ済みにする）
            if (has) return archKnown || nowMs - listedAt >= NoteOpen.AGAIN_MS ? Step.DONE : Step.WAIT;
            if (askedAt < 0) {
                askedAt = nowMs;
                return Step.ASK_AGAIN;
            }
            return nowMs - askedAt >= NoteOpen.AGAIN_MS ? Step.GONE : Step.WAIT;
        }
    }
}
