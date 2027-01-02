package io.github.kobaaiapps.waai.core;

import java.util.ArrayList;
import java.util.LinkedHashSet;
import java.util.List;

/**
 * 返事のパネルで読んだ「読むだけのカード」を数える
 * （Android に頼らない）。パネルに本文を出している間のカードを候補にし、MIN_MS より長く出していたカードを「読んだ」に入れる。
 * パネルを 利用者 がしまった（×・戻る・送れた）時に take で読んだカードを受け取り、済みにする（サーバーの seen＝全部のスマホから外す）。
 * 一覧を出している間・返事の要るカード・パネルを隠している間は数えない（showing(-1)）。
 */
public final class Seen {
    /** これより短く出しただけのカード（‹ › で通り過ぎた）は読んだに入れない。 */
    public static final long MIN_MS = 1500;
    /** 済みにした後、「↩ 済みを戻す」を出しておく長さ。 */
    public static final long UNDO_MS = 6000;

    private long cand = -1, since;
    private final LinkedHashSet<Long> viewed = new LinkedHashSet<>();

    /** 今、パネルに本文を出している読むだけのカード（無ければ -1）。同じカードなら何もしない（毎秒呼んでよい）。now は単調な時計（ms）。 */
    public void showing(long id, long now) {
        if (id == cand) return;
        settle(now);
        if (id >= 0) {
            cand = id;
            since = now;
        }
    }

    private void settle(long now) {
        if (cand >= 0 && now - since >= MIN_MS) viewed.add(cand);
        cand = -1;
    }

    /** パネルをしまった: 読んだカード（読んだ順）を返して忘れる。keep＝書きかけのあるカード（済みにしない・-1＝無し）。 */
    public List<Long> take(long now, long keep) {
        settle(now);
        viewed.remove(keep);
        List<Long> out = new ArrayList<>(viewed);
        viewed.clear();
        return out;
    }

    /** PC を替えた（番号は PC ごと）＝全部忘れる。 */
    public void forget() {
        cand = -1;
        viewed.clear();
    }
}
