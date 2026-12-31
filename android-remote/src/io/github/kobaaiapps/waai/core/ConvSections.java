package io.github.kobaaiapps.waai.core;

import java.util.ArrayList;
import java.util.Collections;
import java.util.Comparator;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;

/**
 * 会話の一覧の区分（要対応 → 作業中 → 済み）と並べ方（Android に依らない・試験あり）。
 * <ul>
 * <li>要対応＝返事の要る会話（名前に ❓ か返事の要るカード・{@link Conv#asking}）・作業中＝サーバーの「最近動いた」（recent・60 秒の推測）・済み＝それ以外。</li>
 * <li>作業中と済みの行き来は {@link #HOLD_MS} だけ保つ（recent は 60 秒の推測＝動いたり止まったりで行が上下にちらつかない）。
 *     要対応へ入る・出る変わりは保たない（返事を待たせない・答えた物がいつまでも要対応に残らない）。</li>
 * <li>指が触れている間（touching）は並べ替えない＝今の並びのまま・消えた会話は外し・新しい会話は末尾へ。</li>
 * <li>区分の中は新しく動いた順。</li>
 * </ul>
 */
public final class ConvSections {
    public static final int ASK = 0, WORK = 1, DONE = 2;
    public static final String[] NAMES = {"要対応", "作業中", "済み"};
    /** 作業中⇄済みの変わりを保つ長さ（数十秒）。 */
    public static final long HOLD_MS = 40_000;

    /** 並べた1行: 区分の見出し（item なし・count＝その区分の数）か会話の行。 */
    public static final class Entry {
        public final int section;
        public final Conv.Item item;   // 見出しなら null
        public final int count;        // 見出しの数（行では 0）

        Entry(int section, Conv.Item item, int count) {
            this.section = section;
            this.item = item;
            this.count = count;
        }

        public boolean isHeader() {
            return item == null;
        }
    }

    /** 今の区分（保つ前）。 */
    public static int natural(Conv.Item it, Set<Long> need) {
        if (Conv.asking(it, need)) return ASK;
        return it.recent ? WORK : DONE;
    }

    private final Map<String, Integer> shown = new HashMap<>();   // 出している区分
    private final Map<String, Long> since = new HashMap<>();      // 今の区分と出している区分が違い始めた時刻
    private List<String> lastOrder = new ArrayList<>();           // 前に並べた会話の順（触っている間これを保つ）

    /**
     * 並べる。touching の間は前の並び（lastOrder）のまま（区分は前に出した区分のまま）。
     * 戻りは「見出し・行・行・見出し…」（空の区分は見出しも出さない）。
     */
    public List<Entry> arrange(List<Conv.Item> items, Set<Long> need, long now, boolean touching) {
        Map<String, Conv.Item> byLid = new HashMap<>();
        for (Conv.Item it : items) byLid.put(it.lid, it);
        List<Conv.Item> order = new ArrayList<>();
        if (touching && !lastOrder.isEmpty()) {
            Set<String> placed = new HashSet<>();
            for (String lid : lastOrder) {
                Conv.Item it = byLid.get(lid);
                if (it != null && placed.add(lid)) order.add(it);
            }
            for (Conv.Item it : items) {   // 新しい会話は末尾（触っている間は動かさない）
                if (placed.add(it.lid)) {
                    order.add(it);
                    if (!shown.containsKey(it.lid)) shown.put(it.lid, natural(it, need));
                }
            }
        } else {
            order = sorted(items, need, now);
        }
        // 区分ごとに束ねる（触っている間は前に出した区分のまま・順も前のまま）
        List<List<Conv.Item>> groups = new ArrayList<>();
        for (int s = 0; s < 3; s++) groups.add(new ArrayList<Conv.Item>());
        for (Conv.Item it : order) {
            Integer sec = shown.get(it.lid);
            groups.get(sec == null ? natural(it, need) : sec).add(it);
        }
        List<Entry> out = new ArrayList<>();
        List<String> ord = new ArrayList<>();
        for (int s = 0; s < 3; s++) {
            List<Conv.Item> g = groups.get(s);
            if (g.isEmpty()) continue;
            out.add(new Entry(s, null, g.size()));
            for (Conv.Item it : g) {
                out.add(new Entry(s, it, 0));
                ord.add(it.lid);
            }
        }
        lastOrder = ord;
        // 消えた会話の覚えは捨てる
        shown.keySet().retainAll(byLid.keySet());
        since.keySet().retainAll(byLid.keySet());
        return out;
    }

    /** 区分を決めて（保ちながら）新しく動いた順に並べる。 */
    private List<Conv.Item> sorted(List<Conv.Item> items, Set<Long> need, long now) {
        for (Conv.Item it : items) {
            int nat = natural(it, need);
            Integer cur = shown.get(it.lid);
            if (cur == null || nat == cur) {
                shown.put(it.lid, nat);
                since.remove(it.lid);
            } else if (nat == ASK || cur == ASK) {   // 要対応へ入る・出るのは保たない
                shown.put(it.lid, nat);
                since.remove(it.lid);
            } else {   // 作業中⇄済み: 変わり始めてから HOLD_MS たつまで前の区分のまま
                Long at = since.get(it.lid);
                if (at == null) since.put(it.lid, now);
                else if (now - at >= HOLD_MS) {
                    shown.put(it.lid, nat);
                    since.remove(it.lid);
                }
            }
        }
        List<Conv.Item> out = new ArrayList<>(items);
        final Map<String, Integer> sh = shown;
        Collections.sort(out, new Comparator<Conv.Item>() {
            public int compare(Conv.Item a, Conv.Item b) {
                int x = sh.get(a.lid), y = sh.get(b.lid);
                if (x != y) return Integer.compare(x, y);
                return Long.compare(b.last, a.last);
            }
        });
        return out;
    }

    /** 描き直しの合図に使う印（並びと区分が同じなら同じ字）。 */
    public static String signature(List<Entry> es) {
        StringBuilder b = new StringBuilder();
        for (Entry e : es) {
            if (e.isHeader()) b.append('#').append(e.section).append(':').append(e.count);
            else b.append('|').append(e.item.lid);
        }
        return b.toString();
    }
}
