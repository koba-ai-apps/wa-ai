package io.github.kobaaiapps.waai.core;

import java.util.LinkedHashMap;
import java.util.Map;

/**
 * 返事のパネルの「閉じたカード」と「見た一番新しい番号」を PC ごとに覚える（Android に依らない・試験は NoteTest）。
 * 前はアプリの中（RemoteService のメモリ）だけ＝落ちる・再起動すると全部忘れて、閉じた返事待ちのカードを何度も出し直した。
 * <ul>
 * <li>鍵は PC（RemoteService の convPcId＝PC のカード＋1台目の証明書の印）。カードの番号は PC ごとの続き番号＝別の PC の番号と混ぜない。</li>
 * <li>覚える物は番号と、そのカードを出した時刻（at）。サーバーが作り直されて番号が最初から数え直された時（同じ番号で at が違う・見た一番新しい番号より
 *     今あるカードの番号が全部小さく、時刻も古い）は、その PC の覚えを捨てる＝{@link #verify}。</li>
 * <li>上限: 1 PC あたり閉じたカード {@link #CLOSED_MAX} 件（古い物から捨てる）・PC は {@link #PC_MAX} 台まで。</li>
 * </ul>
 */
public final class ReplyMemo {
    public static final int CLOSED_MAX = 64, PC_MAX = 20;

    private static final class Pc {
        long seen = -1, seenAt;
        final LinkedHashMap<Long, Long> closed = new LinkedHashMap<>();   // 番号 → カードの at（古い順）
    }

    private final LinkedHashMap<String, Pc> pcs = new LinkedHashMap<>();

    private Pc get(String pc, boolean make) {
        if (pc == null) return null;
        Pc p = pcs.get(pc);
        if (p == null && make) {
            p = new Pc();
            pcs.put(pc, p);
            while (pcs.size() > PC_MAX) {
                String first = pcs.keySet().iterator().next();
                pcs.remove(first);
            }
        }
        return p;
    }

    /** 見た一番新しい番号（無ければ -1）。 */
    public synchronized long seen(String pc) {
        Pc p = get(pc, false);
        return p == null ? -1 : p.seen;
    }

    /** 見た番号を進める（戻さない）。変わったら true（呼び手が保存する）。at＝そのカードの出した時刻（分からなければ 0）。 */
    public synchronized boolean setSeen(String pc, long id, long at) {
        if (pc == null || id < 0) return false;
        Pc p = get(pc, true);
        if (id <= p.seen) return false;
        p.seen = id;
        p.seenAt = at;
        return true;
    }

    /** そのカードを閉じたか。at＝今その番号のカードの出した時刻（分からなければ 0）＝覚えた時刻と違えば別のカード（番号の数え直し）。 */
    public synchronized boolean closed(String pc, long id, long at) {
        Pc p = get(pc, false);
        if (p == null) return false;
        Long a = p.closed.get(id);
        return a != null && (a == 0 || at == 0 || a == at);
    }

    /** カードを閉じた。変わったら true。 */
    public synchronized boolean close(String pc, long id, long at) {
        if (pc == null || id < 0) return false;
        Pc p = get(pc, true);
        Long old = p.closed.get(id);
        if (old != null && old == at) return false;
        p.closed.remove(id);
        p.closed.put(id, at);
        while (p.closed.size() > CLOSED_MAX) {
            p.closed.remove(p.closed.keySet().iterator().next());
        }
        return true;
    }

    /** 閉じたカードを全部開き直す（「💬」で出し直す）。変わったら true。 */
    public synchronized boolean reopen(String pc) {
        Pc p = get(pc, false);
        if (p == null || p.closed.isEmpty()) return false;
        p.closed.clear();
        return true;
    }

    /**
     * 今あるカード（番号 → at）が覚えと食い違えば（サーバーが作り直されて番号が数え直された）その PC の覚えを捨てる。捨てたら true。
     * 食い違い＝覚えた番号と同じ番号のカードの at が違う・見た番号より今あるカードの番号が全部小さく、かつ全部が見たカードより古い。
     */
    public synchronized boolean verify(String pc, Map<Long, Long> current) {
        Pc p = get(pc, false);
        if (p == null || current == null || current.isEmpty()) return false;
        boolean bad = false;
        Long cur = current.get(p.seen);
        if (p.seen >= 0 && p.seenAt > 0 && cur != null && cur > 0 && cur != p.seenAt) bad = true;
        for (Map.Entry<Long, Long> e : p.closed.entrySet()) {
            Long c = current.get(e.getKey());
            if (c != null && c > 0 && e.getValue() > 0 && !c.equals(e.getValue())) bad = true;
        }
        if (!bad && p.seen >= 0 && p.seenAt > 0) {
            long maxId = -1, maxAt = 0;
            for (Map.Entry<Long, Long> e : current.entrySet()) {
                maxId = Math.max(maxId, e.getKey());
                maxAt = Math.max(maxAt, e.getValue());
            }
            if (maxId < p.seen && maxAt > 0 && maxAt < p.seenAt) bad = true;
        }
        if (bad) pcs.remove(pc);
        return bad;
    }

    // ---- 保存（1 行 1 PC: 「PC TAB 見た番号 TAB 見たカードの at TAB 番号:at,番号:at…」）

    public synchronized String export() {
        StringBuilder b = new StringBuilder();
        for (Map.Entry<String, Pc> e : pcs.entrySet()) {
            Pc p = e.getValue();
            if (p.seen < 0 && p.closed.isEmpty()) continue;
            b.append(e.getKey().replace('\t', ' ').replace('\n', ' ')).append('\t').append(p.seen).append('\t').append(p.seenAt).append('\t');
            boolean first = true;
            for (Map.Entry<Long, Long> c : p.closed.entrySet()) {
                if (!first) b.append(',');
                first = false;
                b.append(c.getKey()).append(':').append(c.getValue());
            }
            b.append('\n');
        }
        return b.toString();
    }

    public synchronized void load(String s) {
        pcs.clear();
        if (s == null) return;
        for (String ln : s.split("\n")) {
            String[] f = ln.split("\t", -1);
            if (f.length != 4 || f[0].isEmpty()) continue;
            try {
                Pc p = get(f[0], true);
                p.seen = Long.parseLong(f[1]);
                p.seenAt = Long.parseLong(f[2]);
                if (!f[3].isEmpty()) {
                    for (String c : f[3].split(",")) {
                        int i = c.indexOf(':');
                        if (i <= 0) continue;
                        p.closed.put(Long.parseLong(c.substring(0, i)), Long.parseLong(c.substring(i + 1)));
                        while (p.closed.size() > CLOSED_MAX) p.closed.remove(p.closed.keySet().iterator().next());
                    }
                }
            } catch (NumberFormatException e) {
                pcs.remove(f[0]);   // 壊れた行は捨てる
            }
        }
    }
}
