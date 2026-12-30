package io.github.kobaaiapps.waai.core;

import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Base64;
import java.util.Collections;
import java.util.List;
import java.util.regex.Pattern;

/**
 * 相手の PC のカード。1台目（{@link #MAIN}＝USB でも使う PC・古い版は PC と決め打ち）は今までどおり "pair" の設定に持つ（古い pair・古い版とずれない）。
 * ほかの PC だけをここに1行ずつ持つ（Android に頼らない＝試験できる）。
 * 1行: id|label(base64url)|dev|key|port|pin|pc|ts|addrs(base64url)[|bt]（無い値は「-」）。
 * Bluetooth の相手（bt＝PC の住所）は PC のカードごと。1台目は "pair" の設定の "bt"（今まで通り）・2台目からは 10 番目の欄（決めていなければ付けない＝9 欄）。
 */
public final class PcStore {
    private PcStore() {
    }

    public static final String MAIN = "main";
    /** カードの設定の「読む→書く」はこの錠の中で（受け手・住所を覚える・⚙ で消すが重なって片方を失わない・同じ process の中）。 */
    public static final Object LOCK = new Object();
    /** PC の id（サーバーの pair-export の host・小文字の英数と -）。 */
    public static final Pattern HOST = Pattern.compile("[a-z0-9-]{1,16}");
    /** 短い名前（丸の横に出す・1〜4 字）。 */
    public static final int LABEL_MAX = 4;
    public static final int MAX_PCS = 8;
    private static final Pattern HEX64 = Pattern.compile("[0-9a-f]{64}");

    public static final class Pc {
        public final String id, label, dev, key, pin, pc, ts, addrs;
        /** この PC の Bluetooth の相手（大文字の住所・決めていなければ null）。 */
        public final String bt;
        public final int port;

        public Pc(String id, String label, String dev, String key, int port, String pin, String pc, String ts, String addrs) {
            this(id, label, dev, key, port, pin, pc, ts, addrs, null);
        }

        public Pc(String id, String label, String dev, String key, int port, String pin, String pc, String ts, String addrs, String bt) {
            this.bt = btAddr(bt);
            this.id = id;
            this.label = label;
            this.dev = dev;
            this.key = key;
            this.port = port;
            this.pin = pin;
            this.pc = pc;
            this.ts = ts;
            this.addrs = addrs;
        }

        /** 知らせた住所だけを替えた写し。 */
        public Pc withAddrs(String a) {
            return new Pc(id, label, dev, key, port, pin, pc, ts, a, bt);
        }

        /** Bluetooth の相手だけを替えた写し（null＝外す）。 */
        public Pc withBt(String b) {
            return new Pc(id, label, dev, key, port, pin, pc, ts, addrs, b);
        }

        /** 名前だけを替えた写し。 */
        public Pc withLabel(String l) {
            return new Pc(id, l, dev, key, port, pin, pc, ts, addrs, bt);
        }

        @Override
        public String toString() {   // 鍵は出さない
            return id + "（" + label + "・" + dev + "）";
        }
    }

    /** Bluetooth の住所の形（大文字にそろえる）。形が違えば null。 */
    public static String btAddr(String s) {
        return Proto.validBt(s) ? s.toUpperCase(java.util.Locale.ROOT) : null;
    }

    /** 短い名前の形（1〜4 字・字と数字と少しの記号だけ＝丸の横に出しても崩れない）。 */
    public static boolean validLabel(String s) {
        if (s == null || s.isEmpty() || s.codePointCount(0, s.length()) > LABEL_MAX) return false;
        for (int i = 0; i < s.length(); ) {
            int c = s.codePointAt(i);
            i += Character.charCount(c);
            if (!(Character.isLetterOrDigit(c) || c == '-' || c == '_')) return false;
        }
        return true;
    }

    /** 1台分の形を確かめる（id・端末の名前・鍵・証明書の値・番号・住所）。 */
    public static boolean valid(Pc p) {
        return p != null && p.id != null && HOST.matcher(p.id).matches() && !MAIN.equals(p.id) && validLabel(p.label)
                && Proto.validName(p.dev) && p.key != null && HEX64.matcher(p.key).matches()
                && p.pin != null && HEX64.matcher(p.pin).matches() && Proto.validPort(p.port)
                && (p.pc == null || Proto.validIp(p.pc)) && (p.ts == null || Proto.validIp(p.ts));
    }

    private static String b64(String s) {
        return s == null || s.isEmpty() ? "-" : Base64.getUrlEncoder().withoutPadding().encodeToString(s.getBytes(StandardCharsets.UTF_8));
    }

    private static String unb64(String s) {
        if ("-".equals(s)) return null;
        try {
            return new String(Base64.getUrlDecoder().decode(s), StandardCharsets.UTF_8);
        } catch (IllegalArgumentException e) {
            return null;
        }
    }

    private static String opt(String s) {
        return s == null ? "-" : s;
    }

    private static String unopt(String s) {
        return "-".equals(s) ? null : s;
    }

    public static String save(List<Pc> l) {
        StringBuilder b = new StringBuilder();
        for (Pc p : l) {
            if (!valid(p)) continue;
            if (b.length() > 0) b.append('\n');
            b.append(p.id).append('|').append(b64(p.label)).append('|').append(p.dev).append('|').append(p.key).append('|').append(p.port)
                    .append('|').append(p.pin).append('|').append(opt(p.pc)).append('|').append(opt(p.ts)).append('|').append(b64(p.addrs));
            if (p.bt != null) b.append('|').append(p.bt);
        }
        return b.toString();
    }

    /** 読めない行は捨てる（壊れた1行で全部を失わない）。同じ id は後の物。 */
    public static List<Pc> load(String s) {
        List<Pc> out = new ArrayList<>();
        if (s == null || s.isEmpty()) return out;
        for (String line : s.split("\n")) {
            String[] f = line.split("\\|", -1);
            if (f.length != 9 && f.length != 10) continue;   // 9＝前の形・10＝Bluetooth の相手つき
            int port;
            try {
                port = Integer.parseInt(f[4]);
            } catch (NumberFormatException e) {
                continue;
            }
            Pc p = new Pc(f[0], unb64(f[1]), f[2], f[3], port, f[5], unopt(f[6]), unopt(f[7]), unb64(f[8]), f.length == 10 ? f[9] : null);
            if (!valid(p)) continue;
            List<Pc> next = upsert(out, p);
            if (next != null) out = next;   // 多すぎる分は捨てる（null で前の分まで失わない）
        }
        return out;
    }

    /** 外す（無ければそのまま）。 */
    public static List<Pc> remove(List<Pc> l, String id) {
        List<Pc> out = new ArrayList<>();
        for (Pc p : l) if (!p.id.equals(id)) out.add(p);
        return Collections.unmodifiableList(out);
    }

    // ---- 1台目（"pair" の設定＝USB でも使う PC）にも id と短い名前。
    // 古い版は 1台目＝「開発」決め打ち＝PC で pair したスマホは「開発」が2つ並び、片方は断られた。名前は pair（以前のサーバー）か、
    // 鍵の通った後の PC の名乗り（host の行）で入る。無い古い鍵は「1台目（名前不明）」。同じ PC かは id か証明書の値（pin＝PC ごとに違う）で見る。

    /** 名前の分からない1台目の短い名前（丸の中の字は「1」）。 */
    public static String UNKNOWN_LABEL() {
        return Msg.t("pc.main");
    }

    /** 1台目のカード（"pair" の設定の写し）。host・label は無ければ null（名前不明）。 */
    public static final class Main {
        public final String host, label, dev, key, pin, pc, ts, addrs;
        /** この PC の Bluetooth の相手（"pair" の "bt"・決めていなければ null）。 */
        public final String bt;
        public final int port;

        public Main(String host, String label, String dev, String key, int port, String pin, String pc, String ts, String addrs) {
            this(host, label, dev, key, port, pin, pc, ts, addrs, null);
        }

        public Main(String host, String label, String dev, String key, int port, String pin, String pc, String ts, String addrs, String bt) {
            this.bt = btAddr(bt);
            this.host = host != null && HOST.matcher(host).matches() && !MAIN.equals(host) ? host : null;
            this.label = validLabel(label) ? label : null;
            this.dev = dev;
            this.key = key;
            this.port = port;
            this.pin = pin;
            this.pc = pc;
            this.ts = ts;
            this.addrs = addrs;
        }

        /** 鍵が入っているか（端末の名前・鍵・証明書の値）。 */
        public boolean has() {
            return Proto.validName(dev) && Proto.unhex(key) != null && pin != null && HEX64.matcher(pin).matches();
        }

        /** 2台目のカードにした写し（id が分からなければ null）。名前が無ければ id の頭 4 字。 */
        public Pc asPc() {
            if (host == null) return null;
            Pc p = new Pc(host, label != null ? label : defaultLabel(host), dev, key, port, pin, pc, ts, addrs, bt);
            return valid(p) ? p : null;
        }

        public Main named(String h, String l) {
            return new Main(h, l, dev, key, port, pin, pc, ts, addrs, bt);
        }

        public Main withBt(String b) {
            return new Main(host, label, dev, key, port, pin, pc, ts, addrs, b);
        }

        public static Main of(Pc p) {
            return new Main(p.id, p.label, p.dev, p.key, p.port, p.pin, p.pc, p.ts, p.addrs, p.bt);
        }

        /** 同じ PC か（id が同じか、証明書の値が同じ）。 */
        public boolean same(Pc p) {
            return p != null && (host != null && host.equals(p.id) || pin != null && pin.equals(p.pin));
        }
    }

    public static final Main EMPTY = new Main(null, null, null, null, 0, null, null, null, null);

    /** id から短い名前（頭 4 字・形が合わなければ「PC」）。 */
    public static String defaultLabel(String host) {
        if (host == null) return UNKNOWN_LABEL();
        String l = host.substring(0, Math.min(LABEL_MAX, host.length()));
        return validLabel(l) ? l : "PC";
    }

    /** 2台目と1台目の入れ替えの答え（新しい1台目と 2台目からの並び）。 */
    public static final class Swap {
        public final Main main;
        public final List<Pc> list;

        Swap(Main main, List<Pc> list) {
            this.main = main;
            this.list = list;
        }
    }

    /**
     * 前の1台目を 2台目へ移す（名前の分かる・鍵のある・新しい1台目と別の PC で・並びに同じ PC が無い時だけ）。
     * 並びに同じ PC（id か証明書の値が同じ）がもうある時は、最後につながった時刻（seen の "main" と id）が新しい方の
     * 鍵を残す（以前の版で「開発」が2つ並んだスマホは、どちらの鍵が生きているかが pair と pair-import の順次第）。時刻が分からなければ並びのカードのまま。
     */
    private static List<Pc> keepOld(Main old, Main neu, List<Pc> l, java.util.Map<String, Long> seen) {
        if (old == null || !old.has() || samePc(old, neu)) return l;
        for (Pc p : l) {
            if (!old.same(p)) continue;
            long so = seenOf(seen, MAIN), sp = seenOf(seen, p.id);
            if (so <= sp) {   // カードの鍵を残す。Bluetooth の相手がカードに無ければ前の1台目の物を移す
                List<Pc> n = p.bt == null && old.bt != null ? upsert(l, p.withBt(old.bt)) : null;
                return n != null ? n : l;
            }
            Pc fresh = new Pc(p.id, p.label, old.dev, old.key, old.port, old.pin, old.pc != null ? old.pc : p.pc, old.ts != null ? old.ts : p.ts, p.addrs,
                    old.bt != null ? old.bt : p.bt);
            List<Pc> n = valid(fresh) ? upsert(l, fresh) : null;
            return n != null ? n : l;
        }
        Pc moved = old.asPc();
        if (moved == null) return l;
        List<Pc> n = upsert(l, moved);
        return n != null ? n : l;
    }

    /**
     * pair で1台目に入れる「pair の時の住所」。PC が住所を言えば（pc）それ。言わなかった時は、同じ PC の
     * 入れ直しなら前のまま・別の PC なら無し（前の PC の住所が新しい1台目の候補に残ると、新しい証明書の値で前の PC を叩き
     * 「証明書が違います（pair し直す）」が出続ける。前の PC の住所は 2台目へ移したカードが持つ）。
     */
    public static String pairAddr(Main old, Main neu, String pc) {
        if (pc != null) return pc;
        if (old == null) return null;
        return old.has() && !samePc(old, neu) ? null : old.pc;
    }

    /** 2つの1台目が同じ PC か（id か証明書の値が同じ）。 */
    public static boolean samePc(Main a, Main b) {
        return a != null && b != null && (a.host != null && a.host.equals(b.host) || a.pin != null && a.pin.equals(b.pin));
    }

    private static long seenOf(java.util.Map<String, Long> seen, String id) {
        Long v = seen == null ? null : seen.get(id);
        return v == null ? 0 : v;
    }

    /** 並びの中の m と同じ PC のカードが持つ Bluetooth の相手（無ければ null）。 */
    private static String btIn(Main m, List<Pc> l) {
        for (Pc p : l) if (m.same(p) && p.bt != null) return p.bt;
        return null;
    }

    /**
     * pair（USB）で入れる新しい1台目の Bluetooth の相手: PC が言った値・同じ PC の入れ直しなら前の値・2台目のカードにあった値。
     * 前の1台目が無い（鍵なしで相手だけ決めていた）時はその値を残す。別の PC の相手は引き継がない（スマホの側の致1）。
     */
    public static String pairBt(Main old, Main neu, List<Pc> l, String said) {
        if (btAddr(said) != null) return btAddr(said);
        if (old != null && samePc(old, neu) && old.bt != null) return old.bt;
        String listed = btIn(neu, l);
        if (listed != null) return listed;
        return old != null && !old.has() ? old.bt : null;
    }

    /**
     * 相手を決めていない PC で、つながった機器を相手に固定してよいか: 機器を当てた時の持ち主（hostOwner・{@link #btKey}）が今見ている PC（owner）のままで、
     * 相手の当て直し（頼んだ回数 asked・当て終えた回数 applied）が残っていない時だけ。
     */
    public static boolean btMayPin(String hostOwner, String owner, int asked, int applied) {
        return hostOwner != null && hostOwner.equals(owner) && asked == applied;
    }

    /**
     * 相手を当てる先の見分け: id と、その PC の証明書の値（1台目は id が "main" のままで中身の PC が入れ替わる）。鍵は含まない。
     */
    public static String btKey(Main m, List<Pc> l, String id) {
        String pin = null;
        if (MAIN.equals(id)) pin = m == null ? null : m.pin;
        else {
            Pc p = find(l, id);
            if (p != null) pin = p.pin;
        }
        return id + "|" + (pin == null ? "" : pin);
    }

    /** 1台目の入れ替え（1台目にする・QR）で、鍵の無い1台目で決めていた相手が無くなったか（画面で設定し直しを頼む）。 */
    public static boolean btDropped(Main before, Main after) {
        return before != null && !before.has() && before.bt != null && after != null && after.bt == null;
    }

    /** id（main かカードの id）の PC の Bluetooth の相手。 */
    public static String btOf(Main m, List<Pc> l, String id) {
        if (MAIN.equals(id)) return m == null ? null : m.bt;
        Pc p = find(l, id);
        return p == null ? null : p.bt;
    }

    /** id 以外の登録している PC の Bluetooth の相手（相手を決めていない PC の時に、ほかの PC の機器を勝手に相手にしない）。 */
    public static java.util.Set<String> btOthers(Main m, List<Pc> l, String id) {
        java.util.Set<String> out = new java.util.HashSet<>();
        if (!MAIN.equals(id) && m != null && m.has() && m.bt != null) out.add(m.bt);
        for (Pc p : l) if (!p.id.equals(id) && p.bt != null) out.add(p.bt);
        String own = btOf(m, l, id);
        if (own != null) out.remove(own);
        return out;
    }

    /** 2台目からの並びから、m と同じ PC のカードを外す。 */
    private static List<Pc> dropSame(Main m, List<Pc> l) {
        List<Pc> out = new ArrayList<>();
        for (Pc p : l) if (!m.same(p)) out.add(p);
        return Collections.unmodifiableList(out);
    }

    /**
     * pair（PC の pair が USB で1台目を入れた）: 新しい1台目 neu と同じ PC の 2台目のカードは消す（その PC の鍵は替わった）。
     * 前の1台目が別の名前の分かる PC なら 2台目へ移す（その PC の鍵は今も効く）。名前の分からない前の1台目は捨てる（古い版と同じ）。
     */
    public static List<Pc> afterPair(Main old, Main neu, List<Pc> l) {
        return afterPair(old, neu, l, null);
    }

    /** seen＝最後につながった時刻（"main" と 2台目の id・ui の seen.*）。重なったカードでどちらの鍵を残すかに使う。 */
    public static List<Pc> afterPair(Main old, Main neu, List<Pc> l, java.util.Map<String, Long> seen) {
        return keepOld(old, neu, dropSame(neu, l), seen);
    }

    /**
     * pair の答え（サーバー）: 前の1台目のその後を PC へ返す＝「ok moved <id>」（2台目へ移した）・「ok dropped」（名前が分からない・
     * 並びが一杯＝捨てた）・「ok same」（同じ PC の入れ直し）・「ok」（前の1台目は無かった）。after＝afterPair の後の並び。
     */
    public static String pairSaid(Main old, Main neu, List<Pc> after) {
        if (old == null || !old.has()) return "ok";
        boolean same = old.pin != null && old.pin.equals(neu.pin) || old.host != null && old.host.equals(neu.host);
        if (same) return "ok same";
        for (Pc p : after) if (old.key != null && old.key.equals(p.key)) return "ok moved " + p.id;   // 移した（同じ PC のカードへ鍵を入れた時も）
        for (Pc p : after) if (old.same(p)) return "ok kept " + p.id;   // サーバーの: 同じ PC のカード（新しい方）が残った
        if (old.asPc() != null && after.size() >= MAX_PCS) return "ok full";   // 並びが一杯で移せなかった
        return "ok dropped";
    }

    /**
     * pair-import（2台目のカード p が届いた）: 1台目と同じ PC なら 1台目を直す（その PC の pair-commit で1台目の鍵は替わる・USB の道を残す・
     * 知らせた住所と Bluetooth は残す）。違う PC なら 2台目へ足す（多すぎれば null）。
     */
    public static Swap importPc(Main main, List<Pc> l, Pc p) {
        if (!valid(p)) return null;
        if (main != null && main.has() && main.same(p)) {
            Main m = new Main(p.id, p.label, p.dev, p.key, p.port, p.pin, p.pc != null ? p.pc : main.pc, p.ts != null ? p.ts : main.ts, main.addrs,
                    main.bt != null ? main.bt : p.bt);
            if (m.bt == null) m = m.withBt(btIn(m, l));
            return new Swap(m, remove(l, p.id));
        }
        Pc had = find(l, p.id);
        List<Pc> n = upsert(l, p.bt == null && had != null ? p.withBt(had.bt) : p);
        return n == null ? null : new Swap(main, n);
    }

    /**
     * QR で連携した PC のカード p を入れる。1台目が無い＝1台目に（並びの同じ PC のカードは外す＝pair の afterPair と同じ）。
     * 1台目がある＝pair-import と同じ（1台目と同じ PC なら1台目を直す・違えば 2台目へ）。多すぎれば null。
     * pair-import と違い、PC は番号が合った時にもう本採用にする＝呼ぶ側は前の鍵の控え（KEY_OLD）を置かない。
     */
    public static Swap qrPut(Main main, List<Pc> l, Pc p) {
        if (!valid(p)) return null;
        if (main == null || !main.has()) {
            Main m = Main.of(p.withAddrs(null));
            if (m.bt == null) m = m.withBt(btIn(m, l));
            return new Swap(m, dropSame(m, l));
        }
        return importPc(main, l, p);
    }

    /**
     * 同じ id のカードがあり、証明書の値が違う＝偽の QR か、その PC が証明書を作り直した。そのカードの名前（無ければ null）。
     * 黙って上書きさせない（呼ぶ側が確かめる）。
     */
    public static String pinClash(Main m, List<Pc> l, String host, String pin) {
        if (m != null && m.has() && host.equals(m.host) && !pin.equals(m.pin)) return m.label != null ? m.label : UNKNOWN_LABEL();
        Pc p = find(l, host);
        return p != null && !pin.equals(p.pin) ? p.label : null;
    }

    /** ⚙「1台目にする」: 2台目の id を1台目へ（USB でも使う）。前の1台目は名前が分かれば 2台目へ・分からなければ捨てる。無い id は null。 */
    public static Swap promote(Main old, List<Pc> l, String id) {
        return promote(old, l, id, null);
    }

    public static Swap promote(Main old, List<Pc> l, String id, java.util.Map<String, Long> seen) {
        Pc p = find(l, id);
        if (p == null) return null;
        Main neu = Main.of(p);
        // Bluetooth の相手はカードと一緒に移る。残すのは同じ PC の入れ替えだけ（鍵の無い1台目の相手は別の PC の物かもしれない＝QR と同じで引き継がない）
        if (neu.bt == null && samePc(old, neu)) neu = neu.withBt(old.bt);
        return new Swap(neu, keepOld(old, neu, remove(l, id), seen));
    }

    /** 前の1台目を移すと捨てるのどちらになるか（⚙ の確かめの字）。true＝2台目へ移る（同じ PC のカードへ鍵を入れる時も）。 */
    public static boolean promoteKeeps(Main old, List<Pc> l, String id) {
        return promoteKeeps(old, l, id, null);
    }

    public static boolean promoteKeeps(Main old, List<Pc> l, String id, java.util.Map<String, Long> seen) {
        Swap s = promote(old, l, id, seen);
        if (s == null || old == null || !old.has()) return false;
        for (Pc p : s.list) if (old.key != null && old.key.equals(p.key)) return true;
        return false;
    }

    /**
     * PC が名乗った（鍵の通った後の host の行）: 1台目の id が分からない時だけ覚える・名前が無ければ名乗った名前。形の違う値は無視。
     * 分かっている別の id では上書きしない（入れ替えの直後に古い接続が名乗っても1台目の id を替えない）。
     */
    public static Main learn(Main m, String host, String label) {
        if (m == null || host == null || !HOST.matcher(host).matches() || MAIN.equals(host)) return m;
        if (m.host != null && !m.host.equals(host)) return m;
        String l = m.label != null ? m.label : validLabel(label) ? label : null;
        if (host.equals(m.host) && (l == null ? m.label == null : l.equals(m.label))) return m;
        return m.named(host, l);
    }

    /**
     * 手で直していない名前は、PC の名乗りに合わせて読み直す（前は最初の名前を上書きしなかった＝「開発」のまま残っていた）。
     * hand＝この PC の名前を手で直した（直した名前だけ守る）。名乗りの名前が形の違う物なら今の名前のまま。
     */
    public static Main learn(Main m, String host, String label, boolean hand) {
        if (m == null || host == null || !HOST.matcher(host).matches() || MAIN.equals(host)) return m;
        if (m.host != null && !m.host.equals(host)) return m;
        String l = hand ? (m.label != null ? m.label : validLabel(label) ? label : null) : validLabel(label) ? label : m.label;
        if (host.equals(m.host) && (l == null ? m.label == null : l.equals(m.label))) return m;
        return m.named(host, l);
    }

    /** 2台目以降の名前を PC の名乗りに合わせる（手で直していない時だけ呼ぶ）。変わらなければ l のまま・形の違う名前・知らない id も l のまま。 */
    public static List<Pc> relabel(List<Pc> l, String id, String label) {
        Pc p = find(l, id);
        if (p == null || !validLabel(label) || label.equals(p.label)) return l;
        List<Pc> n = upsert(l, p.withLabel(label));
        return n == null ? l : n;
    }

    // ---- 台（PC）のボタンの並び（設定の「上へ・下へ」でスマホに覚える・既定は登録の順）。保存は id の「,」つなぎ（1台目は main）。

    /** 並びの字 → 並べた id。saved に載る物を saved の順に・載らない物（新しく足した PC）は登録の順で後ろへ・消えた物は外す。 */
    public static List<String> order(List<String> ids, String saved) {
        List<String> out = new ArrayList<>();
        if (saved != null) for (String s : saved.split(",")) if (!s.isEmpty() && ids.contains(s) && !out.contains(s)) out.add(s);
        for (String s : ids) if (!out.contains(s)) out.add(s);
        return out;
    }

    /**
     * 起動して最初につなぐ台。並びを手で決めていれば（saved が空でない）その一番上、
     * 決めていなければ今まで通り前につないでいた台（last）。ids が空なら last のまま。
     */
    public static String startId(List<String> ids, String saved, String last) {
        if (saved == null || saved.isEmpty() || ids.isEmpty()) return last;
        return order(ids, saved).get(0);
    }

    /** 物を並びの順に（並びに無い物は元の順で後ろ）。つながらない時に探す台の順に使う。 */
    public static List<String> sortBy(List<String> ids, List<String> order) {
        List<String> out = new ArrayList<>();
        for (String s : order) if (ids.contains(s) && !out.contains(s)) out.add(s);
        for (String s : ids) if (!out.contains(s)) out.add(s);
        return out;
    }

    /** id を delta（-1＝上へ・1＝下へ）だけ動かした並びの字。端で動けなければ今の並びのまま。 */
    public static String move(List<String> ids, String saved, String id, int delta) {
        List<String> o = order(ids, saved);
        int i = o.indexOf(id), j = i + delta;
        if (i >= 0 && j >= 0 && j < o.size()) {
            o.set(i, o.get(j));
            o.set(j, id);
        }
        StringBuilder b = new StringBuilder();
        for (String s : o) b.append(b.length() > 0 ? "," : "").append(s);
        return b.toString();
    }

    /**
     * 名前を手で直したか: 印（handCsv）に載るか、最後に PC から覚えた名前（learned・無ければ null）と今の名前が違う。
     * 覚えた名前が無い（まだ移していない）時は印だけで決める。
     */
    public static boolean isHand(String handCsv, String id, String learned, String nowLabel) {
        return inCsv(handCsv, id) || learned != null && nowLabel != null && !learned.equals(nowLabel);
    }

    /** 「1台目にする」で id が入れ替わった時の「,」つなぎ（並び・手で直した印）: promotedId → main・main → oldMainNewId（無ければ外す）。 */
    public static String swapMain(String csv, String promotedId, String oldMainNewId) {
        StringBuilder o = new StringBuilder();
        if (csv != null) for (String s : csv.split(",")) {
            String t = s.equals(promotedId) ? MAIN : s.equals(MAIN) ? (oldMainNewId != null ? oldMainNewId : "") : s;
            if (!t.isEmpty() && !inCsv(o.toString(), t)) o.append(o.length() > 0 ? "," : "").append(t);
        }
        return o.toString();
    }

    /** 「,」つなぎの id の集まりに id があるか。 */
    public static boolean inCsv(String csv, String id) {
        if (csv == null || id == null) return false;
        for (String s : csv.split(",")) if (s.equals(id)) return true;
        return false;
    }

    /** 「,」つなぎの id の集まりへ id を足す（もうあれば同じ）。 */
    public static String csvAdd(String csv, String id) {
        return inCsv(csv, id) ? csv : (csv == null || csv.isEmpty() ? "" : csv + ",") + id;
    }

    /** 1台目と同じ証明書の値の 2台目のカード（名前の分からない1台目が、どの PC の古い鍵かを見る）。無ければ null。 */
    public static Pc samePin(Main m, List<Pc> l) {
        if (m == null || m.pin == null) return null;
        for (Pc p : l) if (m.pin.equals(p.pin)) return p;
        return null;
    }

    // 画面に出す1台目の名前（RemoteService が設定を読むたびに入れる・同じ process の中）
    private static volatile String mainHost, mainLabel;
    private static volatile boolean mainGuess;

    /** 1台目の名前を出す元（host・label が分からなければ、同じ証明書の 2台目のカードから当てる）。 */
    public static void show(Main m, List<Pc> l) {
        String h = m == null ? null : m.host, lb = m == null ? null : m.label;
        boolean guess = false;
        if (h == null && m != null && m.has()) {
            Pc s = samePin(m, l);
            if (s != null) {
                h = s.id;
                lb = s.label;
                guess = true;
            }
        }
        mainHost = h;
        mainLabel = lb != null ? lb : h != null ? defaultLabel(h) : null;
        mainGuess = guess;
    }

    /** 1台目の id（分からなければ null）。 */
    public static String mainHost() {
        return mainHost;
    }

    /** 1台目の名前は証明書の値から当てた物（その PC の古い鍵の見込み）。 */
    public static boolean mainGuessed() {
        return mainGuess;
    }

    /** 短い名前（丸の横・並び）。p＝null は1台目。 */
    public static String label(Pc p) {
        if (p != null) return p.label;
        String l = mainLabel;
        return l != null ? l : UNKNOWN_LABEL();
    }

    /** 名前と id（「加工（PC）」・名前の分からない1台目は「1台目（名前不明）」）。 */
    public static String name(Pc p) {
        if (p != null) return p.label + Msg.t("ra.in_paren", "s", p.id);
        String l = mainLabel, h = mainHost;
        return l == null ? UNKNOWN_LABEL() + Msg.t("pcs.unknown_name") : l + Msg.t("ra.in_paren", "s", h != null ? h : UNKNOWN_LABEL());
    }

    /** 丸の中に出す1字（短い名前の頭・名前の分からない1台目は「1」）。 */
    public static String mark(Pc p) {
        String l = label(p);
        if (l.equals(UNKNOWN_LABEL())) return "1";   // 名前の分からないメイン PC は「1」（呼び名を「メイン PC」にしても丸は 1 のまま）
        return l.substring(0, Character.charCount(l.codePointAt(0)));
    }

    /**
     * 網の道の候補の元（知らせてもらった住所＋pair の時の Tailscale の住所）。pair の時の網の住所（pc）は Addrs.order が足す。
     * 2台目からの PC は、まだ一度もつながっていなくても Tailscale の候補を持つ（家・外からも）。
     */
    public static List<Addrs.Cand> told(Pc p) {
        return told(p.addrs, p.ts);
    }

    /** 1台目も同じ（2台目を1台目にした時の Tailscale の住所を持つ）。 */
    public static List<Addrs.Cand> told(Main m) {
        return told(m.addrs, m.ts);
    }

    private static List<Addrs.Cand> told(String addrs, String ts) {
        List<Addrs.Cand> l = Addrs.load(addrs);
        if (ts != null && Addrs.tailnet(ts)) {
            Addrs.Cand t = new Addrs.Cand(Addrs.TS, ts);
            if (!l.contains(t) && l.size() < 4) l.add(t);
        }
        return l;
    }

    /** 足す・直す（同じ id は替える・新しい物は後ろ・MAX_PCS を越えたら足さない＝null）。 */
    public static List<Pc> upsert(List<Pc> l, Pc p) {
        if (!valid(p)) return null;
        List<Pc> out = new ArrayList<>(l);
        for (int i = 0; i < out.size(); i++) {
            if (out.get(i).id.equals(p.id)) {
                out.set(i, p);
                return Collections.unmodifiableList(out);
            }
        }
        if (out.size() >= MAX_PCS) return null;
        out.add(p);
        return Collections.unmodifiableList(out);
    }

    public static Pc find(List<Pc> l, String id) {
        if (id == null) return null;
        for (Pc p : l) if (p.id.equals(id)) return p;
        return null;
    }

    /** 選べる id の並び（いつも MAIN が先）。 */
    public static List<String> ids(List<Pc> l) {
        List<String> out = new ArrayList<>();
        out.add(MAIN);
        for (Pc p : l) out.add(p.id);
        return out;
    }
}
