package io.github.kobaaiapps.waai.core;

import java.io.IOException;
import java.net.Socket;
import java.util.ArrayList;
import java.util.Collection;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Set;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicReference;

/**
 * PC の住所を探す。知っている住所（PC が知らせた・pair の時）に届かない時だけ、複数の拠点の LAN（<網A>.0/24・<網B>.0/24）の
 * サーバーの番号を並べて叩き、**TLS の証明書の値（pin）が今の相手の PC と合う所**を見つける（＝別の PC・偽のサーバーは握手で落ちる）。
 * - 探すのはスマホが家か拠点の LAN にいる時だけ（喫茶店などほかの網の住所は叩かない）。もう一方の拠点の網は拠点の間の VPN で届く。
 *   公開のビルドは今の相手の PC の /24 だけを叩く（{@link #own}・連携前は探さない）。探してよいのはスマホがその /24 にいる時か、
 *   前に鍵が通った網（{@link #remembered}・拠点の間の VPN 越しを含む）にいる時。
 * - 見つけた住所は候補の先頭に足すだけ（鍵の通ったつながりで PC が今の住所を署名付きで知らせ直す）。
 * Android に頼らない（試験で押さえる）。
 */
public final class Find {
    private Find() {}

    /**
     * 探してよい網の頭（PC のサーバーの WIFI_PREFIXES と同じ）。組む時の既定（Defaults.LAN_PREFIXES）から＝私たちの組み方は
     * 前と同じ {"<網A>.", "<網B>."}・公開の組み方は空（探さない＝段1b で自動検出の /24 へ）。
     */
    public static final String[] OURS = Defaults.LAN_PREFIXES;

    /** 1 回の探しで叩く網の数の上限（自分用のビルドの網の上限と同じ）。 */
    public static final int MAX_NETS = 4;

    /**
     * 探す網の元になる頭。自分用のビルド＝{@link #OURS}（組む時の既定）。公開のビルド＝今の相手の PC の Wi-Fi の住所（pair の時の物と PC が
     * 知らせた物）の /24（私用の網だけ）。ほかの PC の網は叩かない。連携前は空＝探さない。
     */
    public static String[] own(String paired, List<Addrs.Cand> told) {
        if (!Defaults.PUBLIC) return OURS;
        Set<String> out = new LinkedHashSet<>();
        String h = head24(paired);
        if (h != null) out.add(h);
        for (int i = 0; told != null && i < told.size(); i++) {
            Addrs.Cand c = told.get(i);
            h = c.ts() ? null : head24(c.ip);
            if (h != null) out.add(h);
        }
        return out.toArray(new String[0]);
    }

    /** 私用の網の住所の /24 の頭（「a.b.c.」）。違えば null。 */
    static String head24(String ip) {
        return ip != null && Addrs.lan(ip) ? ip.substring(0, ip.lastIndexOf('.') + 1) : null;
    }

    /** 1 つの住所の試し（つなぐ → TLS の握手で pin を照らす → 合言葉の 1 行）。届いて pin が合えば真。 */
    public interface Probe {
        boolean hit(String ip);
    }

    /** ip の網の頭（OURS の 1 つ）か null。 */
    public static String ours(String ip) {
        return ours(ip, OURS);
    }

    /** ip の網の頭（own の 1 つ）か null。 */
    public static String ours(String ip, String[] own) {
        if (ip == null || !Proto.validIp(ip)) return null;
        for (String p : own) {
            if (ip.startsWith(p)) return p;
        }
        return null;
    }

    /**
     * 探す網の頭: スマホの今の網（myIp）を先に、次に知っている候補の網・もう一方の拠点。スマホが家・拠点の LAN にいなければ空（叩かない）。
     */
    public static List<String> nets(Collection<Addrs.Cand> known, String myIp) {
        return nets(known, myIp, OURS);
    }

    /**
     * own＝叩く網の元の頭（{@link #own}）。{@link #MAX_NETS} まで。自分用のビルドはスマホが own の網にいなければ空。公開のビルドはスマホの今の網が
     * own に無くても own を返す（拠点の間の VPN 越し）＝探してよいかは {@link #plan} が先に確かめる。
     */
    public static List<String> nets(Collection<Addrs.Cand> known, String myIp, String[] own) {
        List<String> out = new ArrayList<>();
        String mine = ours(myIp, own);
        if (mine == null && (!Defaults.PUBLIC || myIp == null)) return out;
        if (mine != null) out.add(mine);
        if (known != null) {
            for (Addrs.Cand c : known) {
                String p = c.ts() ? null : ours(c.ip, own);
                if (p != null && !out.contains(p)) out.add(p);
            }
        }
        for (String p : own) {
            if (!out.contains(p)) out.add(p);
        }
        return out.size() > MAX_NETS ? new ArrayList<>(out.subList(0, MAX_NETS)) : out;
    }

    /** 叩く住所の並び（網の順・.1〜.254・スマホ自身と skip を除く）。 */
    public static List<String> hosts(List<String> nets, String myIp, Collection<String> skip) {
        List<String> out = new ArrayList<>();
        for (String p : nets) {
            for (int i = 1; i <= 254; i++) {
                String ip = p + i;
                if (ip.equals(myIp) || (skip != null && skip.contains(ip))) continue;
                out.add(ip);
            }
        }
        return out;
    }

    /**
     * hosts を threads 本で並べて試し、最初に当たった住所を返す（無ければ・budgetMs を過ぎたら null）。
     * 並びの前の方（スマホの今の網）から順に手を付ける。当たったら残りは始めない。stop が真になったら止める。
     */
    public static String scan(final List<String> hosts, final Probe probe, int threads, long budgetMs, final Stop stop) {
        if (hosts == null || hosts.isEmpty()) return null;
        final AtomicReference<String> got = new AtomicReference<>();
        final java.util.concurrent.atomic.AtomicInteger next = new java.util.concurrent.atomic.AtomicInteger();
        ExecutorService ex = Executors.newFixedThreadPool(Math.max(1, Math.min(threads, hosts.size())), new java.util.concurrent.ThreadFactory() {
            public Thread newThread(Runnable r) {
                Thread t = new Thread(r, "remote-find");
                t.setDaemon(true);
                return t;
            }
        });
        final long end = System.nanoTime() + budgetMs * 1000000L;
        for (int k = 0; k < Math.min(threads, hosts.size()); k++) {
            ex.execute(new Runnable() {
                public void run() {
                    while (got.get() == null && System.nanoTime() < end && (stop == null || !stop.stopped())) {
                        int i = next.getAndIncrement();
                        if (i >= hosts.size()) return;
                        String ip = hosts.get(i);
                        boolean ok;
                        try {
                            ok = probe.hit(ip);
                        } catch (RuntimeException e) {
                            ok = false;
                        }
                        if (ok) got.compareAndSet(null, ip);
                    }
                }
            });
        }
        ex.shutdown();
        try {
            long left = end - System.nanoTime();
            while (got.get() == null && left > 0 && !ex.awaitTermination(Math.min(left, 50000000L), TimeUnit.NANOSECONDS)) {
                left = end - System.nanoTime();
            }
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        }
        ex.shutdownNow();
        return got.get();
    }

    public interface Stop {
        boolean stopped();
    }

    /** 網に結ぶ（Android の Network.bindSocket を包む）。 */
    public interface Bind {
        void bind(Socket s) throws IOException;
    }

    /**
     * 結べなかった時に、結ばずに叩いてよいか（結べなかった時だけ聞く）。叩いてよければ null、だめならその訳（短い言葉）。
     * スマホの側は「結ぶはずの網がまだ今の網か」「結ばない道がこの住所で本当に Wi-Fi から出るか（スマホの VPN・モバイル回線へ流れないか）」を見る。
     */
    public interface Gate {
        String refuse();
    }

    /**
     * 試しの Socket を網に結ぶ。bind が null（USB）なら結ばない。
     * 結べない（Tailscale の VPN が入っている間は Android が EPERM で断る）時は、ふだんのつなぎ（網の道）と同じく結ばずに叩く。
     * ただし gate が訳を返した住所（結ばない道がスマホの VPN・モバイル回線を通る・網が替わった）は叩かない（IOException）。
     * gate が null＝聞かずに結ばずに叩く（Tailscale の候補＝結ばなくても VPN の経路で届く）。
     * 以前は結べないと投げるだけ＝探す 505 か所を 1 か所も叩かず 60ms ほどで「見つからない」だった。t（null 可）に数える。
     */
    public static Socket open(Bind bind, Gate gate, Tally t) throws IOException {
        Socket s = new Socket();
        if (bind == null) return s;
        try {
            bind.bind(s);
            if (t != null) t.bound.incrementAndGet();
            return s;
        } catch (IOException | RuntimeException e) {
            try {
                s.close();
            } catch (IOException ignored) {
            }
            String why = String.valueOf(e.getMessage());
            if (t != null) t.why.compareAndSet(null, why);
            String no = gate == null ? null : gate.refuse();
            if (no != null) {
                if (t != null) {
                    t.skipWhy.compareAndSet(null, no);
                    t.skipped.incrementAndGet();
                }
                throw new IOException("unbound refused: " + no);
            }
            if (t != null) t.unbound.incrementAndGet();
            return new Socket();
        }
    }

    /**
     * 結ばない道の出口の判定。local＝結ばない UDP をその住所へ connect した時に選ばれたスマホの側の住所
     * （パケットは出ない）・myIp＝スマホの Wi-Fi の住所。Wi-Fi から出るなら null、ほかの出口（スマホの VPN＝Tailscale・gnirehtet、
     * モバイル回線）なら訳。出口の分からない時（null・0.0.0.0）は null（スマホの VPN の経路の表で見た訳に任せる）。
     */
    public static String exitWhy(String local, String myIp) {
        if (local != null && local.startsWith("::ffff:")) local = local.substring(7);   // IPv4 を IPv6 の形で返された時
        if (local == null || local.equals("0.0.0.0") || local.equals("::")) return null;
        if (myIp == null) return "Wi-Fi のアドレスが無い";
        return local.equals(myIp) ? null : "経路を指定しない接続の出口が Wi-Fi でない（" + local + "）";
    }

    /** 探す 1 回の数え（網に結んで叩いた・結べず結ばずに叩いた・VPN を通るので飛ばした・最初に結べなかった訳）。並べて数えてよい。 */
    public static final class Tally {
        final java.util.concurrent.atomic.AtomicInteger bound = new java.util.concurrent.atomic.AtomicInteger(),
                unbound = new java.util.concurrent.atomic.AtomicInteger(), skipped = new java.util.concurrent.atomic.AtomicInteger();
        final AtomicReference<String> why = new AtomicReference<>(), skipWhy = new AtomicReference<>();

        /** 叩いた（つなぎに行った）数。 */
        public int tried() {
            return bound.get() + unbound.get();
        }

        /**
         * 記録の言葉（1 回の探しに 1 行）: 1 か所も接続を試せなかった時は「見つからない」と言わずその訳、叩いた時は数と結べなかった訳。
         * hosts＝並べた住所の数。
         */
        public String says(int hosts) {
            int b = bound.get(), u = unbound.get(), k = skipped.get();
            String w = why.get(), sw = skipWhy.get();
            StringBuilder o = new StringBuilder();
            if (b + u == 0) {
                o.append("1 か所も接続を試せなかった（").append(hosts).append(" か所のうち");
                if (w != null) o.append("・ネットワークに結べない: ").append(w);
                if (k > 0) o.append(Msg.t("usage.sep")).append(k).append(" か所は経路を指定しても試せない＝飛ばした: ").append(sw);
                if (k == 0 && w == null) o.append("・始める前にやめた");
                return o.append("）").toString();
            }
            o.append(b + u).append(" / ").append(hosts).append(" か所へ接続を試した");
            if (u > 0) o.append("・うち ").append(u).append(" か所はネットワークに結べず指定なしで（").append(w).append("）");
            if (k > 0) o.append(Msg.t("usage.sep")).append(k).append(" か所は飛ばした（").append(sw).append("）");
            return o.toString();
        }
    }

    /**
     * スマホの今の Wi-Fi の印＝網の頭と DNS の住所（家・拠点の DNS は 配布サーバー・補助機・ファイルサーバー の AdGuard＝よそのルーターと違う）。
     * 家・拠点の頭でない網は null。<網A>.x・<網B>.x はよその家・宿のルーターや ONU でも使われる＝頭だけでは見分けない。
     */
    public static String mark(String myIp, List<String> dns) {
        return ownMark(anyMark(myIp, dns), OURS);
    }

    /** 自分の網かを問わない印（私用の網の住所だけ）。使う時に {@link #ownMark} を通す（公開のビルドは後から連携しても効く）。 */
    public static String anyMark(String myIp, List<String> dns) {
        String p = head24(myIp);
        if (p == null) return null;
        List<String> d = new ArrayList<>();
        if (dns != null) {
            for (String s : dns) {
                if (s != null && Proto.validIp(s) && !d.contains(s)) d.add(s);
            }
        }
        java.util.Collections.sort(d);
        StringBuilder b = new StringBuilder(p);
        for (String s : d) b.append(',').append(s);
        return b.toString();
    }

    /** 印の頭が自分の網（own）ならそのまま・違えば null。 */
    public static String ownMark(String mark, String[] own) {
        if (mark == null) return null;
        for (String p : own) {
            if (mark.equals(p) || mark.startsWith(p + ",")) return mark;
        }
        return null;
    }

    /**
     * 探してよいか: この網の印で前に網の道の鍵が通った（okMarks）か、知っている候補にスマホと同じ網（/24）の住所がある時だけ
     * （よその <網A>.x の網を叩かない）。
     */
    public static boolean allowed(String mark, Collection<String> okMarks, Collection<Addrs.Cand> known, String myIp) {
        return allowed(mark, okMarks, known, myIp, OURS);
    }

    public static boolean allowed(String mark, Collection<String> okMarks, Collection<Addrs.Cand> known, String myIp, String[] own) {
        if (mark == null) return false;
        if (okMarks != null && okMarks.contains(mark)) return true;
        // この頭（拠点・家）の印を 1 つでも覚えたら、印の一致だけで決める（候補にはふつう両拠点の住所が入る＝/24 の道は
        // よその同じ頭の網でもいつも真になる）。/24 の道は、その頭の印をまだ覚えていない時（版を上げた直後）の立ち上げだけ
        String head = ours(myIp, own);
        if (okMarks != null) {
            for (String m : okMarks) {
                if (m.startsWith(head + ",") || m.equals(head)) return false;
            }
        }
        if (known != null) {
            for (Addrs.Cand c : known) {
                if (!c.ts() && Addrs.sameNet(c.ip, myIp)) return true;
            }
        }
        return false;
    }

    /**
     * 鍵が通った接続の時に覚える印（覚えない時は null）。anyMark＝{@link #anyMark}・localIp＝その接続のスマホの側の住所。
     * 自分用のビルド＝組む時の網の印だけ（今まで通り）。公開のビルド＝接続が本当に Wi-Fi から出た時（localIp が Wi-Fi の住所＝スマホの VPN や
     * モバイル回線でない）の網の印。own の外の網（拠点の間の VPN で PC に届く網）も覚える。
     */
    public static String remembered(String anyMark, String[] own, String localIp, String myIp) {
        if (!Defaults.PUBLIC) return ownMark(anyMark, own);
        if (localIp == null || localIp.equals("0.0.0.0") || localIp.equals("::") || exitWhy(localIp, myIp) != null) return null;
        return anyMark;
    }

    /** 探す時に使う印: own の網の印か、公開のビルドでは前に鍵が通った印（okMarks）。どちらでもなければ null。 */
    public static String trustMark(String anyMark, Collection<String> okMarks, String[] own) {
        if (Defaults.PUBLIC && anyMark != null && okMarks != null && okMarks.contains(anyMark)) return anyMark;
        return ownMark(anyMark, own);
    }

    /**
     * 今の網から叩く網の並び（探してよくなければ空）＝印の確かめ（{@link #allowed}）と網の選び（{@link #nets}）。
     * 公開のビルドは、鍵の通った印の網にいる時は今いる /24 も先頭に足す（連携した PC を別の拠点へ持って行った時に見つける）。
     */
    public static List<String> plan(String anyMark, Collection<String> okMarks, Collection<Addrs.Cand> known, String myIp, String[] own) {
        if (own.length == 0 || !allowed(trustMark(anyMark, okMarks, own), okMarks, known, myIp, own)) return new ArrayList<>();
        List<String> out = nets(known, myIp, own);
        String here = head24(myIp);
        if (Defaults.PUBLIC && here != null && okMarks != null && okMarks.contains(anyMark)) {
            out.remove(here);
            out.add(0, here);
            if (out.size() > MAX_NETS) out.remove(out.size() - 1);
        }
        return out;
    }

    /** 覚えた印の並び（";" 区切り・新しい方が後・max 件まで）に mark を足す。 */
    public static String remember(String saved, String mark, int max) {
        List<String> l = new ArrayList<>();
        if (saved != null) {
            for (String s : saved.split(";")) {
                if (!s.isEmpty() && !s.equals(mark)) l.add(s);
            }
        }
        if (mark != null) l.add(mark);
        while (l.size() > max) l.remove(0);
        StringBuilder b = new StringBuilder();
        for (String s : l) b.append(b.length() > 0 ? ";" : "").append(s);
        return b.toString();
    }

    public static List<String> marks(String saved) {
        List<String> l = new ArrayList<>();
        if (saved != null) {
            for (String s : saved.split(";")) {
                int at = s.indexOf('#');   // 「印#覚えた PC のカード」（公開のビルド）
                String m = at < 0 ? s : s.substring(0, at);
                if (!m.isEmpty() && !l.contains(m)) l.add(m);
            }
        }
        return l;
    }

    /** 覚えた PC のカード（証明書の値の頭 16 字・分からなければ null）。 */
    public static String owner(String pin) {
        return pin == null || pin.length() < 16 ? null : pin.substring(0, 16);
    }

    /** {@link #remember} に覚えた PC のカードを添える（null＝添えない＝自分用のビルドの形のまま）。 */
    public static String remember(String saved, String mark, String owner, int max) {
        return remember(saved, mark == null || owner == null ? mark : mark + "#" + owner, max);
    }

    /** その PC のカードで覚えた印を消した並び（ほかの PC の分とカードの無い分は残る）。 */
    public static String forget(String saved, String owner) {
        StringBuilder b = new StringBuilder();
        if (saved != null) {
            for (String s : saved.split(";")) {
                if (!s.isEmpty() && (owner == null || !s.endsWith("#" + owner))) b.append(b.length() > 0 ? ";" : "").append(s);
            }
        }
        return b.toString();
    }

    /** 探し損ねた回数 n（0 から）の後に次を探すまでの間（ms）: 30 秒・1 分・2 分・5 分（以後 5 分）。 */
    public static long gapMs(int n) {
        long[] g = {30000L, 60000L, 120000L, 300000L};
        return g[Math.max(0, Math.min(n, g.length - 1))];
    }
}
