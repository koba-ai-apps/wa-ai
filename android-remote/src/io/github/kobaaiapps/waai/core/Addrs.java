package io.github.kobaaiapps.waai.core;

import java.util.ArrayList;
import java.util.List;

/**
 * PC の住所の候補。
 * - PC は鍵の通ったつながりの中で「addrs wifi=<網A>.25 ts=100.64.0.14」を署名付きで知らせる（Link が署名を確かめてから渡す）
 *   ＝外から偽の住所を教え込めない。スマホは覚え直す（pair の時の住所は一番古い候補として残す）。
 * - 試す順: 同じ網（スマホの Wi-Fi と同じ /24）の住所 → ほかの網の住所 → Tailscale（スマホに VPN の網がある時だけ）。
 * - Tailscale の前までの網の住所は並べて叩く（run・STAGGER_MS ずつずらす＝core/Race）。元にする網は PC が知らせた最初の網の住所。
 * - PC（ノート）は「addrs wifi=<今> wifi=<もう一方の拠点（拠点・家）で前に開けた住所> ts=…」と知らせる＝スマホは拠点にいて
 *   ノートが家にいても、拠点の住所で届かなければ家の住所へ行く（Tailscale の無いスマホでも・拠点の間はルーターの VPN）。
 * Android に頼らない（試験で押さえる）。
 */
public final class Addrs {
    private Addrs() {}

    public static final String LAN = "wifi", TS = "ts";

    public static final class Cand {
        public final String kind, ip;

        public Cand(String kind, String ip) {
            this.kind = kind;
            this.ip = ip;
        }

        public boolean ts() {
            return TS.equals(kind);
        }

        @Override
        public String toString() {
            return kind + "=" + ip;
        }

        @Override
        public boolean equals(Object o) {
            return o instanceof Cand && ((Cand) o).kind.equals(kind) && ((Cand) o).ip.equals(ip);
        }

        @Override
        public int hashCode() {
            return kind.hashCode() * 31 + ip.hashCode();
        }
    }

    public static boolean tailnet(String ip) {
        int[] o = octets(ip);
        return o != null && o[0] == 100 && o[1] >= 64 && o[1] <= 127;
    }

    /**
     * 住所の置き場の名前（記録・丸の詳しくに出す）。<網A>.x＝拠点の網・<網B>.x＝家の網・ほか＝網・100.64/10＝Tailscale。
     * PC（ノート）は複数の拠点のどちらにいても口を開け、両方の住所を知らせる（拠点の間はルーターの VPN で届く）。
     */
    public static String place(Cand c) {
        if (c == null) return "";
        if (c.ts()) return "Tailscale";
        for (int i = 0; i < Defaults.LAN_PREFIXES.length; i++) {   // 私たちの網と名前は組む時の既定（Defaults）から＝前は <網A>.→拠点の網・<網B>.→家の網の決め打ち
            if (c.ip.startsWith(Defaults.LAN_PREFIXES[i])) return Defaults.LAN_NAMES[i];
        }
        return Msg.t(Defaults.PUBLIC ? "addr.lan" : "addr.net");   // 公開のビルドは一般の言葉
    }

    /**
     * 段1b-2: 記録の文に出す網の言い方。Defaults.LAN_NAMES の「の網」を外した名前を sep でつなぐ（自分用は「拠点」「家」・名前の無い網は「網」）。
     * 網の決めが無い（公開の組み方）時は空。呼ぶ側は「（この字）の網」でなく {@link #placesNet} を使う。
     */
    public static String places(String sep) {
        StringBuilder b = new StringBuilder();
        for (String n : Defaults.LAN_NAMES) {
            String s = n.endsWith("の網") && n.length() > 2 ? n.substring(0, n.length() - 2) : n;
            if (b.length() > 0) b.append(sep);
            b.append(s);
        }
        return b.toString();
    }

    /** 「拠点・家の網」の形（名前が無ければ「網」）。 */
    public static String placesNet(String sep) {
        String p = places(sep);
        return p.isEmpty() ? Msg.t("addr.net") : Msg.t("addr.net_of", "p", p);
    }

    /**
     * 私たちの網（組む時の既定 Defaults.LAN_PREFIXES＝前は QrPair の <網A>.・<網B>. の決め打ち）の住所か。
     * 既定が空（公開の組み方）の時は、私用の網（{@link #lan}）の住所なら全部。
     */
    public static boolean ourLan(String ip) {
        if (ip == null || !Proto.validIp(ip)) return false;
        if (Defaults.LAN_PREFIXES.length == 0) return lan(ip);
        for (String p : Defaults.LAN_PREFIXES) {
            if (ip.startsWith(p)) return true;
        }
        return false;
    }

    /** 網として受ける住所（私的な住所だけ）。家の <網B>.x も PC が覚えた網なら開ける＝候補にする。 */
    public static boolean lan(String ip) {
        int[] o = octets(ip);
        if (o == null) return false;
        return o[0] == 10 || (o[0] == 172 && o[1] >= 16 && o[1] <= 31) || (o[0] == 192 && o[1] == 168);
    }

    static int[] octets(String ip) {
        if (ip == null || !Proto.validIp(ip)) return null;
        String[] p = ip.split("\\.");
        if (p.length != 4) return null;
        int[] o = new int[4];
        for (int i = 0; i < 4; i++) o[i] = Integer.parseInt(p[i]);
        return o;
    }

    /** 「addrs wifi=… ts=…」（署名を除いた本文）を読む。形の違う・種類と住所の合わない物は捨てる。最大 4 つ。 */
    public static List<Cand> parse(String body) {
        List<Cand> out = new ArrayList<>();
        if (body == null || !body.startsWith("addrs ")) return out;
        for (String t : body.substring(6).trim().split(" ")) {
            int eq = t.indexOf('=');
            if (eq <= 0) continue;
            String k = t.substring(0, eq), ip = t.substring(eq + 1);
            Cand c = new Cand(k, ip);
            if ((LAN.equals(k) && lan(ip)) || (TS.equals(k) && tailnet(ip))) {
                if (!out.contains(c)) out.add(c);
            }
            if (out.size() >= 4) break;
        }
        return out;
    }

    /** 覚える形（pair の設定に1行）: 「wifi=…;ts=…」。 */
    public static String save(List<Cand> l) {
        StringBuilder b = new StringBuilder();
        for (Cand c : l) b.append(b.length() > 0 ? ";" : "").append(c);
        return b.toString();
    }

    public static List<Cand> load(String s) {
        return s == null ? new ArrayList<Cand>() : parse("addrs " + s.replace(';', ' '));
    }

    /**
     * 試す順。told＝PC が知らせた候補・paired＝pair の時の住所（null 可）・myIp＝スマホの今の Wi-Fi の住所（null 可）・
     * wifi＝スマホに Wi-Fi の網がある・vpn＝スマホに VPN の網がある（Tailscale はこれが無いと届かない）。
     */
    public static List<Cand> order(List<Cand> told, String paired, String myIp, boolean wifi, boolean vpn) {
        List<Cand> all = new ArrayList<>(told);
        if (paired != null && lan(paired)) {
            Cand p = new Cand(LAN, paired);
            if (!all.contains(p)) all.add(p);
        }
        List<Cand> same = new ArrayList<>(), other = new ArrayList<>(), ts = new ArrayList<>();
        for (Cand c : all) {
            if (c.ts()) {
                if (vpn) ts.add(c);
            } else if (wifi) {
                if (sameNet(c.ip, myIp)) same.add(c);
                else other.add(c);
            }
        }
        // Tailscale のあるスマホは、pair の時の網（/24）でない住所＝PC が知らせたもう一方の拠点の住所を Tailscale の後ろへ
        // （PC がそこにいなければ 2 秒待つだけ・いても Tailscale で届く）。pair の時の網の住所は 古い版と同じ所（PC の
        // <網B>.4 は Tailscale より先）。Tailscale の無いスマホはもう一方の拠点の住所が頼り（拠点のスマホ→家のノートは拠点の間の VPN）
        // 元にする網は、PC が知らせた最初の網の住所
        //（PC がその時いた拠点＝PC は今の住所を先に知らせる）。無ければ pair の時の住所。前は pair の時の住所（PC の昔の拠点の
        // <網A>.25）を元にしていた＝家のスマホ（Tailscale 入り）で、同じ家の網の <網B>.101 が Tailscale の後ろへ回り、
        // 届かない拠点の住所を 2 秒ずつ待ってから Tailscale でつないでいた。スマホの今の Wi-Fi と同じ網の住所（same）はいつも先頭（後ろへ回さない）
        List<Cand> late = new ArrayList<>();
        String base = null;
        for (Cand c : told) {
            if (!c.ts()) {
                base = c.ip;
                break;
            }
        }
        if (base == null && paired != null && lan(paired)) base = paired;
        if (!ts.isEmpty() && base != null) {
            for (java.util.Iterator<Cand> it = other.iterator(); it.hasNext(); ) {
                Cand c = it.next();
                if (!sameNet(c.ip, base)) {
                    late.add(c);
                    it.remove();
                }
            }
        }
        List<Cand> out = new ArrayList<>(same);
        out.addAll(other);
        out.addAll(ts);
        out.addAll(late);
        return out;
    }

    /**
     * 試す順 l で cur の後ろにまだ候補がある（cur が l に無い＝候補が替わった＝次は頭から＝まだ試していない）。
     * 候補が 1 つだけ・cur が最後＝一巡した＝偽（Link は今まで通り寝てから頭へ）。
     */
    public static boolean hasNext(List<Cand> l, Cand cur) {
        if (l == null || l.isEmpty() || cur == null) return false;
        int i = l.indexOf(cur);
        return i < 0 || i < l.size() - 1;
    }

    /**
     * 網の道で次に試す候補の番号（RemoteService.nextNet の判断・試験できる形に出した）。
     * cur＝前に試した候補の今の並びでの番号（並びに無い＝-1）・up＝前の候補でつながっていた・head＝探して見つけた（頭から）・
     * again＝同じ住所をもう片方の鍵でやり直す（KeyTurn.again）。
     */
    public static int next(int size, int cur, boolean up, boolean head, boolean again) {
        if (head && !up) return 0;
        if (cur < 0) return 0;                 // 候補が替わった＝頭から
        if (up || again) return cur;           // つながっていた候補でつなぎ直す・鍵で断られた住所をもう片方の鍵で
        return (cur + 1) % size;               // 前の候補でつながらなかった＝次へ
    }

    /**
     * 並べて叩く網の候補の一続き＝l の i 番から、Tailscale でない候補が続く所まで（Tailscale・終わりで切る）。
     * 2 つ以上の時だけ並べて叩く（1 つなら今まで通り）。
     */
    public static List<Cand> run(List<Cand> l, int i) {
        List<Cand> out = new ArrayList<>();
        if (l == null || i < 0) return out;
        for (int k = i; k < l.size() && !l.get(k).ts(); k++) out.add(l.get(k));
        return out;
    }

    /** 並べて叩く時、k 番目（0 から）の候補を叩き始めるまでの待ち（前の候補が早く返れば前を選ぶ＝並びの順を活かす）。 */
    public static final int STAGGER_MS = 150;   // 250 で家の住所が 277〜462ms（待ちの殆どがこの間）・届かない住所は待っても返らない

    static boolean sameNet(String a, String b) {
        int[] x = octets(a), y = octets(b);
        return x != null && y != null && x[0] == y[0] && x[1] == y[1] && x[2] == y[2];
    }
}
