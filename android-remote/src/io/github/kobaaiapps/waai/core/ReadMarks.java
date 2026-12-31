package io.github.kobaaiapps.waai.core;

import java.io.File;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.StandardCopyOption;
import java.util.ArrayList;
import java.util.Base64;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.regex.Pattern;

/**
 * 会話ごとの「読んだ所」と「離れた時の位置」を端末の files/ に覚える（PC と共有しない）。
 * 目印（Anchor）は塊の時刻 ms＋種類（塊の番 seq は接続ごとに 1 から振り直す＝残せない）。
 *  - 読んだ所（read）: ここまで読んだ塊。戻らない（上へ読み戻しても未読に戻さない）。無い会話は初回＝全部既読。
 *  - seenLast: 読んだ時の一覧の「最後に動いた時刻」（一覧の未読の点＝それより後に動いた会話）。
 *  - 位置（pos）: 離れた時に一番上に見えていた塊と、その塊の上端からのずれ（dp）。一番下を追っていた時は無し。
 * 保存は「tmp に書いて rename」。形は壊れた行だけ読み飛ばす。会話は 200 本まで（古く触った方から捨てる）。
 * 主のスレッドだけで触る（保存は呼ぶ側が間引く）。
 */
public final class ReadMarks {
    public static final int MAX = 200;
    /** サーバーが見始めに送る塊の最大（pc-remote CONV_KEEP と同じ）＝これだけ来ていれば会話の始めまでは見えていない。 */
    public static final int LOAD_MAX = 80;
    static final String HEAD = "tact-readmarks 1";
    private static final Pattern LID = Pattern.compile("local_[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}");

    /** 塊の目印（時刻 ms＋種類）。 */
    public static final class Anchor {
        public final long ms;
        public final char kind;

        public Anchor(long ms, char kind) {
            this.ms = ms;
            this.kind = kind;
        }

        /** 塊から目印を作る。時刻の無い塊（ms が 0 以下）は目印にならない＝null。 */
        public static Anchor of(Conv.Block b) {
            return b == null || b.ms <= 0 ? null : new Anchor(b.ms, b.kind);
        }

        @Override
        public boolean equals(Object o) {
            return o instanceof Anchor && ((Anchor) o).ms == ms && ((Anchor) o).kind == kind;
        }

        @Override
        public int hashCode() {
            return Long.hashCode(ms) * 31 + kind;
        }

        @Override
        public String toString() {
            return ms + "" + kind;
        }
    }

    /** 1 会話ぶん。 */
    public static final class Entry {
        public Anchor read, pos;
        public long seenLast;
        public int posOffDp;
    }

    private final LinkedHashMap<String, Entry> map = new LinkedHashMap<>();
    private long initLast = -1;
    private boolean dirty;

    private static String key(String pc, String lid) {
        return pc + "\t" + lid;
    }

    public int size() {
        return map.size();
    }

    public boolean dirty() {
        return dirty;
    }

    public Entry get(String pc, String lid) {
        return pc == null || lid == null ? null : map.get(key(pc, lid));
    }

    /** あれば返し、無ければ作る（触った会話を新しい方へ・200 本を超えたら古い方を捨てる）。 */
    private Entry open(String pc, String lid) {
        String k = key(pc, lid);
        Entry e = map.remove(k);
        if (e == null) e = new Entry();
        map.put(k, e);
        while (map.size() > MAX) map.remove(map.keySet().iterator().next());
        return e;
    }

    // ---- 一覧の点

    /** 初めて一覧を見た時の基準（その時の会話の「最後に動いた時刻」の最大）。1 回だけ決める＝再起動で全部既読に戻らない。 */
    public void baseline(long maxLast) {
        if (initLast >= 0 || maxLast < 0) return;
        initLast = maxLast;
        dirty = true;
    }

    public long initLast() {
        return initLast;
    }

    /** 一覧の行に未読の点を出すか。読んだ記録が無い会話は、初めての一覧より後に動いた物だけ点（初回は全部既読）。 */
    public boolean unreadDot(String pc, String lid, long itemLast) {
        Entry e = get(pc, lid);
        if (e == null) return initLast >= 0 && itemLast > initLast;
        return itemLast > e.seenLast;
    }

    // ---- 読んだ所・位置

    /** 読んだ所を先へ進める（戻さない）。seenLast も戻さない。変わったか。 */
    public boolean advance(String pc, String lid, Anchor read, long seenLast) {
        return advance(pc, lid, read, seenLast, null);
    }

    /** blocks＝今の流れ。未読は並びの順で数えるので、読んだ所も並びの順で進める（時刻が前後する流れで、見ても未読が消えなくなる）。
     *  どちらかの目印が流れに無い時は時刻で比べる。 */
    public boolean advance(String pc, String lid, Anchor read, long seenLast, List<Conv.Block> blocks) {
        if (pc == null || lid == null) return false;
        Entry cur = get(pc, lid);
        boolean fwd = read != null && (cur == null || cur.read == null || !read.equals(cur.read) && after(blocks, read, cur.read));
        boolean seen = cur == null || seenLast > cur.seenLast;
        if (!fwd && !seen && cur != null) return false;
        Entry e = open(pc, lid);
        boolean ch = cur == null;
        if (fwd) {
            e.read = read;
            ch = true;
        }
        if (seenLast > e.seenLast) {
            e.seenLast = seenLast;
            ch = true;
        }
        if (ch) dirty = true;
        return ch;
    }

    /** 離れた時の位置（一番下を追っていた時は null）。変わったか。会話が未登録なら何もしない。 */
    public boolean setPos(String pc, String lid, Anchor pos, int offDp) {
        Entry e = get(pc, lid);
        if (e == null) return false;
        if (pos == null) offDp = 0;
        boolean same = pos == null ? e.pos == null : pos.equals(e.pos) && e.posOffDp == offDp;
        if (same) return false;
        e.pos = pos;
        e.posOffDp = offDp;
        dirty = true;
        return true;
    }

    // ---- 塊の列から未読を見つける（Android に頼らない）

    /** 目印 a が b より後か（両方が流れにあれば並びの順・無ければ時刻）。 */
    private static boolean after(List<Conv.Block> blocks, Anchor a, Anchor b) {
        int i = blocks == null ? -1 : lastIndex(blocks, a), j = blocks == null ? -1 : lastIndex(blocks, b);
        return i >= 0 && j >= 0 ? i > j : a.ms >= b.ms;
    }

    /** 目印に合う最後の塊の位置（無ければ -1）。読んだ所の目印に使う。 */
    public static int lastIndex(List<Conv.Block> blocks, Anchor a) {
        if (a == null) return -1;
        for (int i = blocks.size() - 1; i >= 0; i--) if (blocks.get(i).ms == a.ms && blocks.get(i).kind == a.kind) return i;
        return -1;
    }

    /** 目印に合う最初の塊の位置（無ければ -1）。位置の目印（行の頭の塊）に使う。 */
    public static int firstIndex(List<Conv.Block> blocks, Anchor a) {
        if (a == null) return -1;
        for (int i = 0; i < blocks.size(); i++) if (blocks.get(i).ms == a.ms && blocks.get(i).kind == a.kind) return i;
        return -1;
    }

    /**
     * 最初の未読の塊の位置（無ければ -1）。目印が無い（初回）＝全部既読。
     * 目印の塊がウィンドウに残っていればその次・無ければ（古い方から捨てた・別の接続）時刻が後の最初の塊。
     */
    public static int firstUnread(List<Conv.Block> blocks, Anchor read) {
        if (read == null || blocks.isEmpty()) return -1;
        int i = lastIndex(blocks, read);
        if (i >= 0) {
            // 時刻の無い塊は未読の頭にしない（目印にできない＝見ても先へ進めず、「未読 N ↓」が同じ所に止まる）
            for (int j = i + 1; j < blocks.size(); j++) if (blocks.get(j).ms > 0) return j;
            return -1;
        }
        for (int j = 0; j < blocks.size(); j++) if (blocks.get(j).ms > read.ms) return j;
        return -1;
    }

    /** 未読の行の数（道具の束は 1 行）。「↓ 新着 N」と一覧の数。 */
    public static int unreadRows(List<Conv.Block> blocks, Anchor read) {
        int f = firstUnread(blocks, read);
        return f < 0 ? 0 : Conv.rows(blocks.subList(f, blocks.size())).size();
    }

    /** 未読がウィンドウの先頭から続いている（＝それより前にも読んでいない物があるかもしれないが、ウィンドウの外で読み込めない）。 */
    public static boolean beforeUnloaded(List<Conv.Block> blocks, Anchor read) {
        return firstUnread(blocks, read) == 0 && blocks.size() >= LOAD_MAX && lastIndex(blocks, read) < 0;
    }

    // ---- 保存（tmp に書いて rename）

    private static String b64(String s) {
        return Base64.getUrlEncoder().withoutPadding().encodeToString(s.getBytes(StandardCharsets.UTF_8));
    }

    private static String unb64(String s) {
        return new String(Base64.getUrlDecoder().decode(s), StandardCharsets.UTF_8);
    }

    private static String ms(Anchor a) {
        return a == null ? "-\t-" : a.ms + "\t" + a.kind;
    }

    public String serialize() {
        StringBuilder b = new StringBuilder(HEAD).append('\n');
        if (initLast >= 0) b.append("init\t").append(initLast).append('\n');
        for (Map.Entry<String, Entry> me : map.entrySet()) {
            int t = me.getKey().lastIndexOf('\t');   // 会話の番号は番号の形＝タブを含まない
            Entry e = me.getValue();
            b.append("e\t").append(b64(me.getKey().substring(0, t))).append('\t').append(me.getKey().substring(t + 1)).append('\t')
                    .append(ms(e.read)).append('\t').append(e.seenLast).append('\t').append(ms(e.pos)).append('\t').append(e.posOffDp).append('\n');
        }
        return b.toString();
    }

    private static Anchor anchor(String m, String k) {
        if (m.equals("-") || k.length() != 1) return null;
        long v = Long.parseLong(m);
        char c = k.charAt(0);
        return v <= 0 || !(c == 'u' || c == 'a' || c == 't' || c == 'n' || c == 'o') ? null : new Anchor(v, c);
    }

    public static ReadMarks parse(String text) {
        ReadMarks m = new ReadMarks();
        if (text == null) return m;
        String[] ls = text.split("\n", -1);
        if (ls.length == 0 || !ls[0].equals(HEAD)) return m;
        for (int i = 1; i < ls.length; i++) {
            String[] f = ls[i].split("\t", -1);
            try {
                if (f.length == 2 && f[0].equals("init")) {
                    long v = Long.parseLong(f[1]);
                    if (v >= 0) m.initLast = v;
                } else if (f.length == 9 && f[0].equals("e") && LID.matcher(f[2]).matches()) {
                    String pc = unb64(f[1]);
                    if (pc.isEmpty()) continue;
                    Entry e = new Entry();
                    e.read = anchor(f[3], f[4]);
                    e.seenLast = Math.max(0, Long.parseLong(f[5]));
                    e.pos = anchor(f[6], f[7]);
                    e.posOffDp = e.pos == null ? 0 : Math.max(0, Math.min(5000, Integer.parseInt(f[8])));
                    m.map.put(key(pc, f[2]), e);
                    while (m.map.size() > MAX) m.map.remove(m.map.keySet().iterator().next());
                }
            } catch (RuntimeException ex) {
                // 壊れた行は読み飛ばす
            }
        }
        return m;
    }

    /** 読む（無い・壊れた＝空）。 */
    public static ReadMarks load(File f) {
        try {
            return parse(new String(Files.readAllBytes(f.toPath()), StandardCharsets.UTF_8));
        } catch (java.io.IOException | RuntimeException e) {
            return new ReadMarks();
        }
    }

    /** tmp に書いて rename。書けたか（書けた時だけ「変わった」の印を下ろす）。 */
    public boolean save(File f) {
        if (!writeAtomic(f, serialize())) return false;
        dirty = false;
        return true;
    }

    /** tmp に書いて rename（途中で止まっても元のファイルが半端にならない）。DraftFile も使う。 */
    static boolean writeAtomic(File f, String text) {
        File tmp = new File(f.getPath() + ".tmp");
        try {
            Files.write(tmp.toPath(), text.getBytes(StandardCharsets.UTF_8));
            try {
                Files.move(tmp.toPath(), f.toPath(), StandardCopyOption.REPLACE_EXISTING, StandardCopyOption.ATOMIC_MOVE);
            } catch (java.nio.file.AtomicMoveNotSupportedException e) {
                Files.move(tmp.toPath(), f.toPath(), StandardCopyOption.REPLACE_EXISTING);
            }
            return true;
        } catch (java.io.IOException | RuntimeException e) {
            tmp.delete();
            return false;
        }
    }

    /** 試験・調べ用（一覧の順）。 */
    List<String> keys() {
        return new ArrayList<>(map.keySet());
    }
}
