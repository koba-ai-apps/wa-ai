package io.github.kobaaiapps.waai.core;

import java.util.regex.Pattern;

/**
 * PC からの通知を押すと、その PC のその会話を開く（Android に頼らない・試験できる）。
 * - 通知は PC のカード（PcStore.MAIN かカードの id）と会話の番号（lid・無ければ ""）を持つ。押すと画面が Pending を作り、毎秒と一覧が来た時に next を呼ぶ。
 * - PendingIntent は会話ごとに別（requestCode と identifier）＝別の会話の通知の行き先を上書きしない。
 * - 見ている会話（画面が前・同じ PC・同じ lid）の通知は出さない（未読の印だけ）＝suppress。
 */
public final class NoteOpen {
    private NoteOpen() {
    }

    public static final String ACTION = "io.github.kobaaiapps.waai.OPEN_NOTE";
    public static final String EXTRA_PC = "pc", EXTRA_LID = "lid";
    /** 押してから会話を出せるまで待つ長さ（つなぎ直し・PC の切り替えを含む）。 */
    public static final long WAIT_MS = 20_000;
    /** 一覧に会話が無い時、一覧を頼み直してから待つ長さ（過ぎたら一覧を出す）。 */
    public static final long AGAIN_MS = 6_000;
    /**
     * 会話を出せない接続（Bluetooth・古いサーバー）と分かってもすぐあきらめない。起動の最初のチャット（Front.settle）と同じく、
     * 押してから Front.WAIT_MS（15 秒）は待ち、出せないのが Front.RouteMemo.BT_HOLD_MS（10 秒）続いた時だけあきらめる（切り替えの直後の揺れ）。
     */
    public static final long CANT_HOLD_MS = Front.RouteMemo.BT_HOLD_MS;
    public static final long CANT_WAIT_MS = Front.WAIT_MS;
    /** 押してからこれを過ぎたら、どの歩でもやめる（古い行き先で後から画面を勝手に替えない）。 */
    public static final long MAX_MS = 30_000;

    private static final Pattern PC = Pattern.compile("[A-Za-z0-9_.:-]{1,40}");
    private static final Pattern LID = Pattern.compile("[A-Za-z0-9_.-]{1,80}");

    /** 通知から来た行き先の形が正しいか（lid は "" も可＝その PC の一覧を出す）。 */
    public static boolean valid(String pc, String lid) {
        return pc != null && PC.matcher(pc).matches() && lid != null && (lid.isEmpty() || LID.matcher(lid).matches());
    }

    /** PendingIntent の requestCode（会話ごとに別・既存の 1〜4 と重ならない）。 */
    public static int requestCode(String pc, String lid) {
        return 0x10000 + (ident(pc, lid).hashCode() & 0x3fffffff) % 0x3fff0000;
    }

    /** Intent の identifier（会話ごとに別＝PendingIntent の取り違えを無くす）。 */
    public static String ident(String pc, String lid) {
        return "note:" + pc + "/" + (lid == null ? "" : lid);
    }

    /** 見ている会話の通知か（出さない）。画面が前・同じ PC・同じ会話の時だけ。lid の無い通知（ログイン切れ等）は黙らせない。 */
    public static boolean suppress(boolean front, String viewPc, String viewLid, String pc, String lid) {
        return front && lid != null && !lid.isEmpty() && pc != null && pc.equals(viewPc) && lid.equals(viewLid);
    }

    /**
     * 音なしで出すか。画面が前で同じ PC を見ている（トラックパッド・画面の共有・閲覧のみ・一覧）間の許可待ち・返事待ちは、
     * 画面が自分で鳴らす（viewChime）＝通知は音なしの入れ物で出す（二度鳴らさない）。
     * 対象を広げた＝画面が前の間は、別の会話・別の PC の許可待ち・返事待ち・止まったも音と帯にせず、
     * 通知の一覧へ静かに積むだけ（viewPc・pc は今は見ない＝形はそのまま）。
     */
    public static boolean quiet(boolean front, String viewPc, String pc, String kind) {
        return front && (Note.PERM.equals(kind) || Note.ASK.equals(kind) || Note.STOP.equals(kind));
    }

    public enum Step {
        /** まだ（つないでいる・一覧を待っている）。 */
        WAIT,
        /** その PC へつなぎ替える。 */
        SWITCH,
        /** 会話を開く。 */
        OPEN,
        /** 一覧に無い＝一覧を頼み直す（1 回）。 */
        ASK_AGAIN,
        /** 一覧を出す（会話の番号が無い・頼み直しても来ない）。 */
        LIST,
        /** PC の答えを待っている間＝つなぎ替えない（今の画面のまま）。 */
        BUSY,
        /** 登録に無い PC・会話を出せない接続・待ちすぎ＝あきらめる。 */
        GIVE_UP,
        /** 別の所で PC が替わった（手で選んだ・USB）＝やめる。 */
        CANCEL
    }

    /** 押した通知 1 つ分の行き先と進み具合（画面の主のスレッドだけが触る）。 */
    public static final class Pending {
        public final String pc, lid;
        public final long at;
        private boolean switched;
        private long askedAt = -1;
        private long cantSince = -1;   // 会話を出せない接続と見え始めた時刻（見えなくなったら -1）

        public Pending(String pc, String lid, long nowMs) {
            this.pc = pc;
            this.lid = lid == null ? "" : lid;
            this.at = nowMs;
        }

        /**
         * 次にすること。curPc＝今の PC のカード・known＝その PC が登録にある・busy＝PC の答えを待っている・ready＝会話を出せる（つながって一覧を受けられる）・
         * listed＝今の接続から一覧を受けた・has＝一覧にその会話がある・cant＝会話を出せない接続と決まった（Bluetooth・古いサーバー・設定で切）。
         */
        public Step next(long nowMs, String curPc, boolean known, boolean busy, boolean ready, boolean listed, boolean has, boolean cant) {
            long age = nowMs - at;
            if (expired(nowMs)) return Step.GIVE_UP;   // 全体の持ち時間
            if (!pc.equals(curPc)) {
                if (switched) return Step.CANCEL;
                if (!known) return Step.GIVE_UP;
                if (busy) return Step.BUSY;
                switched = true;
                return Step.SWITCH;
            }
            if (!ready || !listed) {
                if (!cant) cantSince = -1;
                else if (cantSince < 0) cantSince = nowMs;
                if (cant && nowMs - cantSince >= CANT_HOLD_MS && age >= CANT_WAIT_MS) return Step.GIVE_UP;
                return age >= WAIT_MS ? Step.GIVE_UP : Step.WAIT;
            }
            cantSince = -1;
            if (lid.isEmpty()) return Step.LIST;
            if (has) return Step.OPEN;
            if (askedAt < 0) {
                askedAt = nowMs;
                return Step.ASK_AGAIN;
            }
            return nowMs - askedAt >= AGAIN_MS ? Step.LIST : Step.WAIT;
        }

        /** 押してから MAX_MS を過ぎた（画面が書くパネル・⚙ を開いていて next を呼ばない間も、これで見切る）。 */
        public boolean expired(long nowMs) {
            return nowMs - at >= MAX_MS;
        }
    }
}
