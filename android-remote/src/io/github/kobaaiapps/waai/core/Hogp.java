package io.github.kobaaiapps.waai.core;

import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.TreeSet;

/**
 * BLE の HID（HID over GATT＝HOGP）の部品（Android に頼らない＝純 Java の試験で確かめる）。
 * - 報告の形（Report Map＝Hid.DESCRIPTOR）を HID の項目として読み、報告ごと（印・種類・バイト数）に分ける＝BtHid はこの表から Report の特性を1つずつ作る。
 * - HOGP では通知の中身に印（Report ID）を入れない（印は Report Reference 記述子 {印, 種類} で知らせる）＝Out が渡す data（印なし）をそのまま送る。
 * - 送りの列（Queue）: 通知は onNotificationSent を待って1通ずつ。キーの押す・離す・ボタンの変化は順に全部送る（上書きしない）。
 *   マウスの動きだけ、列の最後が「ボタンの同じマウスの報告」なら足し合わせる（詰まっても列が伸びない＝カーソルが遅れて付いてこない）。
 * - bond した相手の CCCD（通知の許し）を覚える形（印の並びの文字）。
 * 土台は android-blehid-test の core/Hogp・core/Mixer（スマホで Windows が何も押さずにマウスとして受けた試し）。
 */
public final class Hogp {
    private Hogp() {}

    /** Report Reference の種類（HOGP の決まり）。 */
    public static final int INPUT = 1, OUTPUT = 2, FEATURE = 3;
    /** ATT の値の上限（Report Map も1つの値＝これを超える形は BLE では出せない）。 */
    public static final int MAX_VALUE = 512;
    /** MTU 23（決まりの最小）の通知に載る大きさ＝入力の報告はこれ以下にしておく（MTU を広げない相手でも1通で届く）。 */
    public static final int MAX_NOTIFY = 20;

    /** HID Information: bcdHID（下位が先）・国 0・flags 0x02（NormallyConnectable）＝試しと同じ。 */
    public static final byte[] HID_INFO = {0x11, 0x01, 0x00, 0x02};

    /** PnP ID: 出どころ 0x02（USB の VID）・VID/PID/版は試しと同じ値（下位が先）。 */
    public static final byte[] PNP_ID = {0x02, 0x34, 0x12, 0x01, 0x00, 0x01, 0x00};

    /** 報告1つ（印・種類・バイト数）。 */
    public static final class Report {
        public final int id, type, len;

        public Report(int id, int type, int len) {
            this.id = id;
            this.type = type;
            this.len = len;
        }

        @Override
        public boolean equals(Object o) {
            if (!(o instanceof Report)) return false;
            Report r = (Report) o;
            return r.id == id && r.type == type && r.len == len;
        }

        @Override
        public int hashCode() {
            return (id * 4 + type) * 1031 + len;
        }

        @Override
        public String toString() {
            return (type == INPUT ? Msg.t("set.input") : type == OUTPUT ? Msg.t("hogp.output") : "Feature") + id + ":" + len;
        }
    }

    /**
     * 報告の形を HID の項目として読み、{印, 種類} ごとのバイト数を出てきた順に並べる。
     * 数えるのは Report Size × Report Count（Input・Output・Feature の主の項目ごと）。8 ビットに揃わない報告・長い項目・印の無い形は断る（例外）。
     */
    public static List<Report> reports(byte[] map) {
        Map<Long, Integer> bits = new LinkedHashMap<>();
        int size = 0, count = 0, id = -1, depth = 0;
        for (int i = 0; i < map.length; ) {
            int b = map[i] & 0xFF;
            if (b == 0xFE) throw new IllegalArgumentException("長い項目は読まない（" + i + " バイト目）");
            int n = b & 3;
            if (n == 3) n = 4;
            if (i + 1 + n > map.length) throw new IllegalArgumentException("項目が途中で切れている（" + i + " バイト目）");
            int type = (b >> 2) & 3, tag = b >> 4;
            long v = 0;
            for (int k = 0; k < n; k++) v |= (long) (map[i + 1 + k] & 0xFF) << (8 * k);
            if (type == 1 && tag == 7) size = (int) v;    // Report Size
            if (type == 1 && tag == 9) count = (int) v;   // Report Count
            if (type == 1 && tag == 8) id = (int) v;      // Report ID
            if (type == 0) {
                int kind = tag == 8 ? INPUT : tag == 9 ? OUTPUT : tag == 11 ? FEATURE : 0;
                if (kind != 0) {
                    if (id < 1 || id > 255) throw new IllegalArgumentException("印（Report ID）の無い報告（" + i + " バイト目）");
                    long key = (long) id * 4 + kind;
                    Integer was = bits.get(key);
                    bits.put(key, (was == null ? 0 : was) + size * count);
                }
                if (tag == 10) depth++;
                if (tag == 12) depth--;
            }
            i += 1 + n;
        }
        if (depth != 0) throw new IllegalArgumentException("括りの開きと閉じが合わない（" + depth + "）");
        List<Report> out = new ArrayList<>();
        for (Map.Entry<Long, Integer> e : bits.entrySet()) {
            int b = e.getValue();
            if (b % 8 != 0 || b == 0) throw new IllegalArgumentException("8 ビットに揃わない報告（" + b + " ビット）");
            out.add(new Report((int) (e.getKey() / 4), (int) (e.getKey() % 4), b / 8));
        }
        return Collections.unmodifiableList(out);
    }

    /** 表から {印, 種類} を探す（無ければ null）。 */
    public static Report find(List<Report> l, int id, int type) {
        for (Report r : l) if (r.id == id && r.type == type) return r;
        return null;
    }

    /** Report Reference 記述子の値 {印, 種類}。 */
    public static byte[] ref(Report r) {
        return new byte[]{(byte) r.id, (byte) r.type};
    }

    /** この報告の形を BLE の HID で出せるか（Report Map が1つの値に入る・入力の報告が1通に載る・8 ビットに揃う）。 */
    public static boolean fits(byte[] map) {
        if (map.length > MAX_VALUE) return false;
        try {
            for (Report r : reports(map)) {
                if (r.type == INPUT && r.len > MAX_NOTIFY) return false;
                if (r.len > MAX_VALUE) return false;
            }
        } catch (IllegalArgumentException e) {
            return false;
        }
        return true;
    }

    // ---- bond した相手の CCCD（通知の許し）を覚える形: 入れた入力の印を「1,2」の文字に

    public static String saveIds(Iterable<Integer> ids) {
        StringBuilder b = new StringBuilder();
        for (int id : new TreeSet<Integer>(toList(ids))) {
            if (id < 1 || id > 255) continue;
            if (b.length() > 0) b.append(',');
            b.append(id);
        }
        return b.toString();
    }

    /** 読めない所は飛ばす（壊れた設定で落ちない）。 */
    public static List<Integer> loadIds(String s) {
        List<Integer> out = new ArrayList<>();
        if (s == null || s.isEmpty()) return out;
        for (String p : s.split(",")) {
            try {
                int v = Integer.parseInt(p.trim());
                if (v >= 1 && v <= 255 && !out.contains(v)) out.add(v);
            } catch (NumberFormatException ignored) {
                // 飛ばす
            }
        }
        return out;
    }

    private static List<Integer> toList(Iterable<Integer> ids) {
        List<Integer> l = new ArrayList<>();
        if (ids != null) for (Integer i : ids) if (i != null) l.add(i);
        return l;
    }

    // ---- 送りの列

    /** 列の1通（印と中身・送れなかった回数）。 */
    public static final class Item {
        public final int id;
        final byte[] data;
        final boolean motion;   // マウスの報告で、前に積んだマウスの報告とボタンが同じ（＝動きだけ・押す／離すではない）
        /**
         * 「離す報告」＝キーボードで全部のキーと修飾が 0・マウスでボタンが 0 で前の報告がボタンを押していた（か分からない）物。
         * つながっている間は捨てない（失敗・詰まりでも頭へ戻して試し続ける）＝PC に押したままが残らない。
         */
        public final boolean release;
        public int tries;

        Item(int id, byte[] data, boolean motion, boolean release) {
            this.id = id;
            this.data = data;
            this.motion = motion;
            this.release = release;
        }

        /** 送る中身（写し）。 */
        public byte[] data() {
            return data.clone();
        }
    }

    /**
     * 通知の列（積むのは Out の送り担当・画面・文字の担当＝どのスレッドからでも・取り出すのは BLE のスレッドだけ）。
     * 積めるのは CAP 通まで（超えたら add が false＝Out は「断られた」と数え、離す報告なら送り直す）。
     */
    public static final class Queue {
        /** 列の上限（約 15ms に1通として 4 秒ぶん＝文字を続けて打っても溢れない・動きは足し合わせるので伸びない）。 */
        public static final int CAP = 256;
        private final ArrayDeque<Item> q = new ArrayDeque<>();
        private final int cap;
        private long merged, full;
        private int most;
        private int lastButtons = -1;   // 最後に積んだマウスの報告のボタン（-1＝まだ・捨てた後）

        public Queue() {
            this(CAP);
        }

        public Queue(int cap) {
            this.cap = cap;
        }

        /**
         * 積む。マウスの動きは、列の最後（まだ送っていない物）が「動きだけ」のマウスの報告でボタンも同じなら足し合わせる（各軸 −127〜127 に入る時だけ）。
         * 押す・離すの報告には足さない（押す所・離す所がずれない＝Out の「ボタンの前に動きを全部出す」を崩さない）。
         */
        public synchronized boolean add(int id, byte[] data) {
            if (data == null) return false;
            boolean mouse = id == Hid.MOUSE && data.length == Hid.MOUSE_LEN;
            boolean motion = mouse && (data[0] & 0xFF) == lastButtons;
            Item last = q.peekLast();
            if (motion && last != null && last.motion && last.id == Hid.MOUSE && last.data[0] == data[0] && mergeInto(last.data, data)) {
                merged++;
                return true;
            }
            boolean release = isRelease(id, data, lastButtons);
            // 離す報告は溢れていても積む（上限を少し超えてよい＝Out が断られて押したままにしない）
            if (q.size() >= cap && !(release && q.size() < cap + RELEASE_ROOM)) {
                full++;
                return false;
            }
            q.addLast(new Item(id, data.clone(), motion, release));
            if (mouse) lastButtons = data[0] & 0xFF;
            most = Math.max(most, q.size());
            return true;
        }

        /** 離す報告のために上限を超えてよい数。 */
        public static final int RELEASE_ROOM = 16;

        /**
         * 離す報告か: キーボードはキーの欄（3 バイト目から）が全部 0・マウスはボタン 0 で、前に積んだマウスの報告がボタンを押していたか
         * 分からない（捨てた後・初め）物。
         * 修飾（1 バイト目）が残っていてもキーの欄が 0 ならキーは離れている＝離す報告（固定の Ctrl を残して Enter を離す等）。
         * 前は全部 0 だけだった＝Ctrl を残す離しが溢れで捨てられると Enter が押されたまま（PC が連打して何度も送る）。
         * Ctrl だけを押す報告も同じ形になる（溢れても積む側に倒れるだけ）。
         */
        public static boolean isRelease(int id, byte[] data, int prevButtons) {
            if (data == null) return false;
            if (id == Hid.KEYBOARD && data.length == Hid.KB_LEN) {
                for (int k = 2; k < data.length; k++) if (data[k] != 0) return false;
                return true;
            }
            if (id == Hid.MOUSE && data.length == Hid.MOUSE_LEN) return (data[0] & 0xFF) == 0 && prevButtons != 0;
            return false;
        }

        /** 動き・ホイール・横スクロール（1〜4 バイト目・符号付き）を足す。どれかが範囲を超えるなら足さない（別の1通にする）。 */
        private static boolean mergeInto(byte[] into, byte[] add) {
            int[] s = new int[into.length];
            for (int k = 1; k < into.length; k++) {
                s[k] = into[k] + add[k];
                if (s[k] < -127 || s[k] > 127) return false;
            }
            for (int k = 1; k < into.length; k++) into[k] = (byte) s[k];
            return true;
        }

        public synchronized Item poll() {
            return q.pollFirst();
        }

        /** 送れなかった1通を頭へ戻す（次に一番先に送る）。 */
        public synchronized void pushFront(Item it) {
            if (it != null) q.addFirst(it);
        }

        /** 全部捨てる（切れた・全部離す前）。 */
        public synchronized void clear() {
            q.clear();
            lastButtons = -1;
        }

        /**
         * この印の報告だけ捨てる（全部離す前に、キーボード・マウスの押す・動きを捨てる）。
         * タッチパッドの指（Ptp）は捨てない＝列にある「指を離した（Tip 0）」の報告を消さない（消すと PC に指が残る）。
         */
        public synchronized void drop(int id) {
            java.util.Iterator<Item> it = q.iterator();
            while (it.hasNext()) if (it.next().id == id) it.remove();
            if (id == Hid.MOUSE) lastButtons = -1;
        }

        public synchronized int size() {
            return q.size();
        }

        /** {足し合わせた数, 溢れて断った数, 一番長かった列}。 */
        public synchronized long[] stats() {
            return new long[]{merged, full, most};
        }
    }
}
