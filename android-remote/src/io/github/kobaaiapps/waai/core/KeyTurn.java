package io.github.kobaaiapps.waai.core;

/**
 * 1台目と同じ PC を pair-import した後、その PC が pair-commit するまでは前の鍵が効く。
 * その間、1本の接続（USB・網の道・自前の道）ごとに、試すたびに新しい鍵と前の鍵を交互に使う（新しい鍵から）。新しい鍵でつながったら
 * 前の鍵は要らない（呼ぶ側が消す）。断られ方の知らせ（状態の変化）には頼らない＝同じ断られ方が続いても、2本が同時に断られても回る。
 * Link は試しの始めに Creds.dev() → key() を1回ずつ呼ぶ＝dev() で begin・key() で current。Android に頼らない＝試験できる。
 */
public final class KeyTurn {
    private boolean old = true;   // 前の試しで前の鍵を使った（次は新しい鍵から）
    private boolean cur;

    /** 試しの始め。hasOld＝前の鍵がある。true＝この試しは前の鍵で。 */
    public synchronized boolean begin(boolean hasOld) {
        if (!hasOld) {
            old = true;
            cur = false;
            return false;
        }
        old = !old;
        cur = old;
        return cur;
    }

    /**
     * 次の試しを、次の住所へ進まず同じ住所でやり直すか。鍵は試しごとに交互・住所も試しごとに次へ＝候補が
     * 偶数個だと住所ごとに片方の鍵しか行かない。前の鍵があり（hasOld）・前の試しが鍵で断られ（badKey＝届いた住所）・まだやり直して
     * いない（stayed でない）時だけ、同じ住所をもう片方の鍵で1回試す（両方断られたら次の住所へ）。
     */
    public static boolean again(boolean hasOld, boolean badKey, boolean stayed) {
        return hasOld && badKey && !stayed;
    }

    /**
     * RemoteService.nextNet の判断まるごと（つなぎの条件も試験が通る形に）: head＝探して見つけた（頭から）・
     * cur＝前に試した候補の今の並びでの番号（無い＝-1）・up＝前の候補でつながっていた。そのどれかなら、やり直しではない。
     */
    public static boolean again(boolean hasOld, boolean badKey, boolean stayed, boolean head, int cur, boolean up) {
        return !head && cur >= 0 && !up && again(hasOld, badKey, stayed);
    }

    /** 今の試しは前の鍵か。 */
    public synchronized boolean current() {
        return cur;
    }
}
