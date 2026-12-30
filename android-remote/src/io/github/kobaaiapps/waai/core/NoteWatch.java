package io.github.kobaaiapps.waai.core;

import java.io.IOException;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.net.SocketAddress;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/**
 * 通知の監視＝PC ごとに「notify 1」で始まる専用の接続（Link）を張り、サーバーが押し出す nt・nx・ne を NoteState に通して、
 * 通知の指示（Act）を Sink へ渡す（Android に頼らない・試験できる）。
 * - 監視の接続はサーバーで画面の接続（同じ鍵）を蹴らない・打つ口が無い（サーバー）。だから画面が前にある間も張っておいてよいが、
 *   画面が前の間は pause()（電池と、画面の側が一覧・丸で見せるのと二重に鳴らさないため）・離れて道が止まってから resume()。
 *   画面が前でも止めない（呼び手の NoteService が、開いている会話の通知だけ出さない）。pause() は網が替わった時の張り直しだけ。
 * - 張るのは網の住所（LAN・Tailscale）のある PC のうち、サーバーが notify と言ったと分かっている PC だけ（古いサーバーに notify を送ると
 *   画面の接続として受けて同じ鍵の接続を蹴るため）。呼び手が Target に入れるかを決める。
 * - 落ちたら retryMs（15 秒）ごとにつなぎ直す・25 秒ごとに ping・サーバーの無通信の切りは 30 分（サーバー NOTIFY_IDLE_S）。
 * - つなぎ損ねが続いたら待ちを倍々に（画面オンは 2 分まで・オフは 10 分まで）。
 *   画面オフ（asleep）の間は ping を 4 分ごと・読みの待ちを 5 分に延ばす（サーバーの切りの 30 分より十分短い）。画面が点いたら
 *   延ばした待ちを切り上げて今すぐ ping・つなぎ直す（Link.poke）。数え（つなぎ・つなぎ損ね・ping）は stats() で記録に出す。
 */
public final class NoteWatch {
    /** 網の道を開く（Android は Wi-Fi・Tailscale の網に結んだ Socket）。 */
    public interface Net {
        Socket raw(Addrs.Cand c) throws IOException;
    }

    public interface Sink {
        void acts(List<NoteState.Act> acts);
    }

    /** 監視する PC 1 台。cands は試す順（LAN が先・Tailscale が後）。 */
    public static final class Target {
        public final String id, label, dev, key, pin;
        public final int port;
        public final List<Addrs.Cand> cands;

        public Target(String id, String label, String dev, String key, int port, String pin, List<Addrs.Cand> cands) {
            this.id = id;
            this.label = label;
            this.dev = dev;
            this.key = key;
            this.port = port;
            this.pin = pin;
            this.cands = cands;
        }

        String sig() {
            StringBuilder b = new StringBuilder(dev).append('|').append(key).append('|').append(pin).append('|').append(port);
            for (Addrs.Cand c : cands) b.append('|').append(c.kind).append(':').append(c.ip);
            return b.toString();
        }
    }

    private static final class Entry {
        final Target t;
        final Link link;

        Entry(Target t, Link link) {
            this.t = t;
            this.link = link;
        }
    }

    private final Net net;
    private final NoteState st;
    private final Sink sink;
    private final Map<String, Entry> links = new HashMap<>();
    private List<Target> want = new ArrayList<>();
    private boolean paused;
    private boolean asleep;   // 画面オフ
    private long doneConns, doneMisses, donePings;   // 止めた Link の数え（stats の合計に足す）

    public long pingMs = 25_000, retryMs = 15_000;
    public int readTimeoutMs = 70_000;
    /** 延ばしの上限（画面オン）・画面オフの ping の間・読みの待ち・延ばしの上限。 */
    public long retryMaxMs = 120_000, sleepPingMs = 240_000, sleepRetryMaxMs = 600_000;
    public int sleepReadTimeoutMs = 300_000;

    public NoteWatch(Net net, NoteState st, Sink sink) {
        this.net = net;
        this.st = st;
        this.sink = sink;
    }

    private static long nowMs() {
        return System.nanoTime() / 1_000_000L;
    }

    /** 監視する PC の並びを決める（変わらない PC の接続はそのまま・消えた PC の通知は消す）。 */
    public synchronized void sync(List<Target> targets) {
        want = new ArrayList<>(targets);
        Map<String, Target> byId = new HashMap<>();
        for (Target t : want) byId.put(t.id, t);
        for (String id : new ArrayList<>(links.keySet())) {
            Entry e = links.get(id);
            Target n = byId.get(id);
            if (n == null || !n.sig().equals(e.t.sig())) {
                drop(e);
                links.remove(id);
                if (n == null) sink.acts(st.drop(id));
            }
        }
        if (!paused) startAll();
    }

    /** 画面が前に出た: 接続を止める（通知はそのまま）。 */
    public synchronized void pause() {
        paused = true;
        for (Entry e : links.values()) drop(e);
        links.clear();
    }

    /**
     * 画面オフ（true）・オン（false）。張っている接続の間隔をその場で替える。オフ＝すぐ 1 回 ping する
     * （今の読みの待ちは前の 70 秒のまま＝返事が来た次の読みから 5 分）。オン＝延ばしている待ちを切り上げ、今の間隔で測り直す（前の ping から
     * 25 秒過ぎていればすぐ ping）。
     */
    public synchronized void asleep(boolean a) {
        if (a == asleep) return;
        asleep = a;
        for (Entry e : links.values()) {
            timing(e.link);
            if (a) e.link.send("ping");   // つながっている時だけ送る（つながっていなければ捨てる）
            else e.link.poke();
        }
    }

    public synchronized boolean asleep() {
        return asleep;
    }

    /**
     * 測り（記録に出す 1 行）＝監視する PC の数・張れている数・始めからの合計（合言葉まで届いたつなぎ・つなぎ損ね・ping）。
     * 数は long[]{PC, 張れている, つなぎ, 損ね, ping} で counts() からも取れる（差を取って画面オフの間の回数を出す）。
     */
    public synchronized long[] counts() {
        long up = 0, c = doneConns, m = doneMisses, p = donePings;
        for (Entry e : links.values()) {
            if (e.link.state() == Link.State.UP) up++;
            c += e.link.conn();
            m += e.link.misses();
            p += e.link.pings();
        }
        return new long[]{want.size(), up, c, m, p};
    }

    /** counts() の差を 1 行に（before が null なら始めからの合計）。 */
    public static String stats(long[] now, long[] before) {
        long c = now[2] - (before == null ? 0 : before[2]), m = now[3] - (before == null ? 0 : before[3]), p = now[4] - (before == null ? 0 : before[4]);
        return Msg.t("note.stats", "pcs", String.valueOf(now[0]), "on", String.valueOf(now[1]), "c", String.valueOf(c), "m", String.valueOf(m), "p", String.valueOf(p));
    }

    private void drop(Entry e) {
        e.link.stop();
        doneConns += e.link.conn();
        doneMisses += e.link.misses();
        donePings += e.link.pings();
    }

    private void timing(Link l) {
        l.pingMs = asleep ? sleepPingMs : pingMs;
        l.readTimeoutMs = asleep ? sleepReadTimeoutMs : readTimeoutMs;
        l.retryMaxMs = asleep ? sleepRetryMaxMs : retryMaxMs;
    }

    /** 画面が離れた: 張り直す。 */
    public synchronized void resume() {
        paused = false;
        startAll();
    }

    /** 監視をやめる（スイッチを切った・サービスを止める）: 接続を止め、出していた通知を全部消す。 */
    public synchronized void stop() {
        paused = true;
        for (Entry e : links.values()) drop(e);
        links.clear();
        sink.acts(st.drop(null));
    }

    /** 試験・状態の表示用: その PC の接続が張れているか。 */
    public synchronized boolean up(String id) {
        Entry e = links.get(id);
        return e != null && e.link.state() == Link.State.UP;
    }

    private void startAll() {
        for (Target t : want) {
            if (links.containsKey(t.id) || t.cands.isEmpty()) continue;
            Entry e = new Entry(t, make(t));
            links.put(t.id, e);
            e.link.start();
        }
    }

    private Link make(final Target t) {
        final Link[] self = new Link[1];
        Link.Dialer d = new Link.Dialer() {
            private volatile int idx;

            private Addrs.Cand cur() {
                List<Addrs.Cand> l = t.cands;
                return l.isEmpty() ? null : l.get(Math.min(idx, l.size() - 1));
            }

            public Socket raw() throws IOException {
                Addrs.Cand c = cur();
                if (c == null) throw new IOException("no route");
                return net.raw(c);
            }

            public SocketAddress where() {
                Addrs.Cand c = cur();
                return c == null ? null : new InetSocketAddress(c.ip, t.port);
            }

            public Socket secure(Socket s) throws IOException {
                Addrs.Cand c = cur();
                return Tls.wrap(s, c == null ? "127.0.0.1" : c.ip, t.port, t.pin, 3000);
            }

            @Override
            public boolean another() {
                if (idx + 1 < t.cands.size()) {
                    idx++;
                    return true;
                }
                idx = 0;
                return false;
            }
        };
        Link l = new Link(d, new Link.Creds() {
            public String dev() {
                return t.dev;
            }

            public byte[] key() {
                return Proto.unhex(t.key);
            }
        }, new Link.Listener() {
            public void state(Link.State s) {
                if (s == Link.State.UP) st.connected(t.id);
            }

            public void released() {
            }

            public void note(String body) {
                Note.Msg m = Note.parse(body);
                if (m != null) sink.acts(st.apply(t.id, m, nowMs()));
            }
        });
        l.firstLine = "notify 1";
        l.retryMs = retryMs;
        timing(l);
        self[0] = l;
        return l;
    }
}
