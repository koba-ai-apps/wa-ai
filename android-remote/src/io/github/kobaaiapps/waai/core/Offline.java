package io.github.kobaaiapps.waai.core;

import java.util.ArrayList;
import java.util.Collection;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;

/**
 * 会話の一覧の「オフライン（今動いていない会話）を隠す」と「ピン留め」の元（Android に依らない・試験あり）。
 * <ul>
 * <li>オフライン＝サーバーの印 r（動いているカードか、最近動いた）も印 l（生きている CLI の会話）も無い会話。要対応・星付きでも動いていなければオフライン。
 *     種類（Claude のアプリ・CLI・裏・Codex・Antigravity・ACP・Orca）で分けない＝全部同じ決め。</li>
 * <li>隠さない物: ピン留めした会話・今開いている会話（開いている間だけ）。</li>
 * <li>既定は隠す。隠した数は一覧の最後に「N 件のオフラインを非表示」（0 件なら出さない）。</li>
 * </ul>
 */
public final class Offline {
    private Offline() {
    }

    /**
     * 動いていない会話か。サーバーが会話ごとの行（pres）を言う接続ではその on/off・言わない間は印 r も印 l も無い会話
     * （決めは {@link Presence#of} の 1 か所）。
     */
    public static boolean offline(Conv.Item it) {
        return Presence.of(it) == Presence.OFFLINE;
    }

    /** 隠した後の一覧と、隠した数。 */
    public static final class Result {
        public final List<Conv.Item> shown;
        public final int hidden;

        Result(List<Conv.Item> shown, int hidden) {
            this.shown = shown;
            this.hidden = hidden;
        }
    }

    /**
     * 一覧からオフラインの会話を除く。showOffline が真なら何も除かない・pinned はピン留めした会話の番号（null 可）・
     * openLid は今開いている会話の番号（null 可）。並びはそのまま。
     */
    public static Result filter(List<Conv.Item> items, boolean showOffline, Set<String> pinned, String openLid) {
        return filter(items, showOffline, pinned, openLid, null);
    }

    /**
     * archived＝アーカイブした会話の番号（null 可）。アーカイブした会話は、オフラインを表示していても・ピン留めしていても隠す
     * （アーカイブが勝つ＝ピンは残る）。ただし今開いている会話は、開いている間だけ出す（離れたら隠れる）。アーカイブで隠した分は「隠した数」に入れない
     * （一覧の最後の「N 件のオフラインを非表示」はオフラインの数だけ）。
     */
    public static Result filter(List<Conv.Item> items, boolean showOffline, Set<String> pinned, String openLid, Set<String> archived) {
        List<Conv.Item> all = items == null ? new ArrayList<Conv.Item>() : items;
        boolean arch = archived != null && !archived.isEmpty();
        if (showOffline && !arch) return new Result(all, 0);
        List<Conv.Item> out = new ArrayList<>();
        int hidden = 0;
        for (Conv.Item it : all) {
            boolean open = it.lid.equals(openLid);
            if (arch && archived.contains(it.lid) && !open) continue;
            if (showOffline || !offline(it) || pinned != null && pinned.contains(it.lid) || open) out.add(it);
            else hidden++;
        }
        return new Result(out, hidden);
    }

    /**
     * 隠す時に「今開いている会話」として渡す番号。一覧を出している間は、どの会話も開いていない（会話の番号はパネルを閉じても覚えてあるので、
     * そのまま渡すとオフラインの会話を開いて「‹ 一覧」で戻った時に隠れずに残る）＝一覧の間は null。
     */
    public static String openLid(boolean listing, String want) {
        return listing ? null : want;
    }

    /**
     * 隠した会話の返事のカードの番号（返事待ちの丸・直接開く先から外す＝押すと空の一覧にならないように）。
     * 隠す決め（{@link #filter}）と同じ物から作る。showOffline が真なら空。
     */
    public static Set<Long> hiddenRids(List<Conv.Item> items, boolean showOffline, Set<String> pinned, String openLid) {
        return hiddenRids(items, showOffline, pinned, openLid, null);
    }

    /** アーカイブした会話（今開いている会話を除く）のカードも外す（アーカイブした会話の返事待ちは丸にも直接開く先にも数えない）。 */
    public static Set<Long> hiddenRids(List<Conv.Item> items, boolean showOffline, Set<String> pinned, String openLid, Set<String> archived) {
        Set<Long> out = new java.util.HashSet<>();
        if (items == null) return out;
        boolean arch = archived != null && !archived.isEmpty();
        if (showOffline && !arch) return out;
        for (Conv.Item it : items) {
            if (it.rid < 0 || it.lid.equals(openLid)) continue;
            if (arch && archived.contains(it.lid) || !showOffline && offline(it) && !(pinned != null && pinned.contains(it.lid))) out.add(it.rid);
        }
        return out;
    }

    /** 一覧の最後の 1 行（押すと表示に切り替わる）。0 件以下は null＝出さない。 */
    public static String hiddenText(int hidden) {
        return hidden <= 0 ? null : Msg.n("list.hidden_offline", hidden);
    }

    /** 隠している間、1 本も出る会話が無い時の言葉。 */
    public static String NONE_ACTIVE() {
        return Msg.t("offline.none_active");
    }

    // ---- ピン留め

    /**
     * ピン留めの覚え（PC ごと・端末ごと）。会話の番号と「最後に一覧で見た時刻」の組＝数の上限 {@link #MAX}（越えたら一覧で見ていない順に古い物を捨てる）・
     * 一覧から消えて {@link #KEEP_MS}（90 日）たった物は捨てる。不変（変える操作は新しい物を返す）。
     */
    public static final class Pins {
        public static final int MAX = 200;
        public static final long KEEP_MS = 90L * 24 * 3_600_000L;
        /** 一覧で見た時刻を書き直す間隔（毎回書かない）。 */
        public static final long TOUCH_MS = 24L * 3_600_000L;
        public static final Pins EMPTY = new Pins(new LinkedHashMap<String, Long>());

        private final Map<String, Long> m;

        private Pins(Map<String, Long> m) {
            this.m = m;
        }

        /** 覚えた字（1 行 1 本・「番号 TAB 時刻 ms」）→ ピン。形の外の行は読み飛ばす。 */
        public static Pins parse(String s) {
            Map<String, Long> m = new LinkedHashMap<>();
            if (s != null) {
                for (String line : s.split("\n")) {
                    String[] p = line.split("\t", -1);
                    if (p.length != 2 || !Conv.isLid(p[0])) continue;
                    try {
                        long at = Long.parseLong(p[1]);
                        if (at >= 0 && m.size() < MAX) m.put(p[0], at);
                    } catch (NumberFormatException e) {
                        // 読み飛ばす
                    }
                }
            }
            return m.isEmpty() ? EMPTY : new Pins(m);
        }

        public String text() {
            StringBuilder b = new StringBuilder();
            for (Map.Entry<String, Long> e : m.entrySet()) {
                if (b.length() > 0) b.append('\n');
                b.append(e.getKey()).append('\t').append(e.getValue());
            }
            return b.toString();
        }

        public boolean has(String lid) {
            return lid != null && m.containsKey(lid);
        }

        public int size() {
            return m.size();
        }

        /** 番号の集合（写し）。 */
        public Set<String> lids() {
            return new java.util.LinkedHashSet<>(m.keySet());
        }

        /** ピン留めする（もう留めてあれば留めを外す）。上限を越える時は、一覧で見た時刻の一番古い物を捨てる。 */
        public Pins toggle(String lid, long now) {
            if (!Conv.isLid(lid)) return this;
            Map<String, Long> n = new LinkedHashMap<>(m);
            if (n.remove(lid) != null) return n.isEmpty() ? EMPTY : new Pins(n);
            while (n.size() >= MAX) {
                String oldest = null;
                long at = Long.MAX_VALUE;
                for (Map.Entry<String, Long> e : n.entrySet()) {
                    if (e.getValue() < at) {
                        at = e.getValue();
                        oldest = e.getKey();
                    }
                }
                n.remove(oldest);
            }
            n.put(lid, now);
            return new Pins(n);
        }

        /**
         * 今の一覧にある会話の見た時刻を（1 日以上たっていれば）書き直し、一覧に無いまま 90 日たった物を捨てる。
         * 何も変わらなければ this をそのまま返す（呼び手は等しいかで書き込みを省く）。
         */
        public Pins seen(Collection<String> listed, long now) {
            if (m.isEmpty()) return this;
            Set<String> in = new java.util.HashSet<>();
            if (listed != null) in.addAll(listed);
            Map<String, Long> n = new LinkedHashMap<>();
            boolean changed = false;
            for (Map.Entry<String, Long> e : m.entrySet()) {
                long at = e.getValue();
                if (in.contains(e.getKey())) {
                    if (now - at >= TOUCH_MS || at > now) {   // 時計が戻った時（at が未来）も書き直す
                        at = now;
                        changed = true;
                    }
                } else if (now - at > KEEP_MS) {
                    changed = true;
                    continue;
                }
                n.put(e.getKey(), at);
            }
            return changed ? (n.isEmpty() ? EMPTY : new Pins(n)) : this;
        }

        /** 覚えている会話のうち、今の一覧にある物の番号（覚えている順）。projpin のサーバーへの引っ越しに使う。 */
        public List<String> inList(Collection<Conv.Item> items) {
            List<String> out = new ArrayList<>();
            if (m.isEmpty() || items == null || items.isEmpty()) return out;
            Set<String> listed = new java.util.HashSet<>();
            for (Conv.Item it : items) listed.add(it.lid);
            for (String lid : m.keySet()) if (listed.contains(lid)) out.add(lid);
            return out;
        }

        /** 指定した会話の番号を覚えから除く（変わらない時は this をそのまま返す）。 */
        public Pins removeAll(Collection<String> lids) {
            if (m.isEmpty() || lids == null || lids.isEmpty()) return this;
            Map<String, Long> n = new LinkedHashMap<>(m);
            boolean changed = false;
            for (String lid : lids) if (n.remove(lid) != null) changed = true;
            return changed ? (n.isEmpty() ? EMPTY : new Pins(n)) : this;
        }
    }
}
