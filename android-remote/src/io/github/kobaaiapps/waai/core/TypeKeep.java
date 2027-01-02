package io.github.kobaaiapps.waai.core;

/**
 * 回して画面を作り直す間の打ちかけの控え。
 * どの欄で打っていたか（上のバーの欄・返事のパネル・書くパネル）・帯の欄の字・カーソル（選んだ範囲）・キーボードが出ていたか・書くパネルが開いていたか。
 * 作り直す前（onPause・onSaveInstanceState）に取り、作り直した後に欄へ戻してキーボードを出し直す。
 * 返事のパネル・書くパネルの字は今まで通り担当（RemoteService）と画面の控えが持つ＝ここは置き場（カーソル・キーボード）だけ。Android に頼らない＝試験できる。
 */
public final class TypeKeep {
    /** どの欄か（Bundle に書く名前）。 */
    public static final String TOP = "top", REPLY = "reply", WRITE = "write";

    /** 作り直してからこの間に戻せなければ戻さない（返事のパネルが出ないまま・後で開いた時に古い所へキーボードを出さない）。 */
    public static final long KEEP_MS = 10_000;

    public final String field;   // TOP・REPLY・WRITE・null（どの欄にもいなかった）
    public final int selA, selB;
    public final boolean ime;

    public TypeKeep(String field, int selA, int selB, boolean ime) {
        this.field = valid(field) ? field : null;
        this.selA = selA;
        this.selB = selB;
        this.ime = ime;
    }

    public static boolean valid(String f) {
        return TOP.equals(f) || REPLY.equals(f) || WRITE.equals(f);
    }

    /** 戻すカーソル（欄の字が控えの後で短くなっていても欄の中へ・逆さなら並べ直す・負なら終わり）。[開始, 終わり]。 */
    public static int[] sel(int a, int b, int len) {
        if (a < 0 || b < 0) return new int[]{len, len};
        a = Math.min(a, len);
        b = Math.min(b, len);
        return a <= b ? new int[]{a, b} : new int[]{b, a};
    }

    /** 作り直した時刻 since から now まで（単調な時計）が戻してよい間か。 */
    public static boolean fresh(long since, long now) {
        return now - since >= 0 && now - since < KEEP_MS;
    }
}
