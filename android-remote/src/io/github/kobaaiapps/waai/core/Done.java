package io.github.kobaaiapps.waai.core;

import java.util.ArrayList;
import java.util.Iterator;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/**
 * 済みにしたカード（読んだ読むだけ・送れたカード）と、サーバーへ言う事（Android に頼らない・主のスレッドだけが触る）。
 * - 隠すのは番号と中身の印（Reply.sig）が済みにした時と同じ時だけ（フックは同じ番号のまま本文・名前を書き直す＝❓ になったカードも出し直す）。
 * - サーバーへ「済み」「戻す」を言い、サーバーの並び（replies）で届いたと分かるまで言い直す（言った時に道が無い・列ごと捨てられた）。
 *   済み＝並びから消えたら届いた。戻す＝並びに戻ったら届いた。RETRY_MS ごと・TRIES 回まで（サーバーが断るカード・先へ進んで消えたカードで回り続けない）。
 */
public final class Done {
    public static final long RETRY_MS = 2000;
    public static final int TRIES = 8;
    static final int KEEP = 128;

    private final LinkedHashMap<Long, Integer> done = new LinkedHashMap<>();
    private static final class Want {
        final boolean on;
        final int sig;
        int tries;
        long at = Long.MIN_VALUE / 2;

        Want(boolean on, int sig) {
            this.on = on;
            this.sig = sig;
        }
    }
    private final LinkedHashMap<Long, Want> want = new LinkedHashMap<>();

    /** 済みにする（on）・戻す。sig＝その時のカードの中身の印。tell＝サーバーへも言う（送れたカードはサーバーが自分で外す＝言わない）。 */
    public void mark(long id, int sig, boolean on, boolean tell) {
        if (on) {
            done.put(id, sig);
            if (done.size() > KEEP) {
                Iterator<Long> it = done.keySet().iterator();
                it.next();
                it.remove();
            }
        } else {
            done.remove(id);
        }
        if (tell) want.put(id, new Want(on, sig));
        else want.remove(id);
        while (want.size() > KEEP) {
            Iterator<Long> it = want.keySet().iterator();
            it.next();
            it.remove();
        }
    }

    /** 隠すカードか（番号と中身が済みにした時のまま）。 */
    public boolean hidden(long id, int sig) {
        Integer s = done.get(id);
        return s != null && s == sig;
    }

    /**
     * サーバーの今の並び（order・番号 → 中身の印）を見て、言う（言い直す）物 {番号, 1|0} を返す。now は単調な時計（ms）。
     * 届いた・中身が替わった（済みにした中身でない）・TRIES 回言った物は忘れる。
     */
    public List<long[]> due(Map<Long, Integer> order, long now) {
        List<long[]> out = new ArrayList<>();
        Iterator<Map.Entry<Long, Want>> it = want.entrySet().iterator();
        while (it.hasNext()) {
            Map.Entry<Long, Want> e = it.next();
            long id = e.getKey();
            Want w = e.getValue();
            Integer cur = order.get(id);
            // 新1: 一度は言うまで「届いた」と見なさない（済みを言った直後に戻すと、手元の並びにまだあって戻すを言わずに捨てていた）
            boolean arrived = w.tries > 0 && (w.on ? cur == null : cur != null);
            // cur は無い事がある（言う前にサーバーの並びから消えた）＝Integer と int をそのまま比べると落ちる
            if (arrived || w.on && cur != null && cur != w.sig || w.tries >= TRIES) {
                it.remove();
                continue;
            }
            if (now - w.at < RETRY_MS) continue;
            w.at = now;
            w.tries++;
            out.add(new long[]{id, w.on ? 1 : 0});
        }
        return out;
    }

    /** PC を替えた（番号は PC ごと）＝全部忘れる。 */
    public void clear() {
        done.clear();
        want.clear();
    }
}
