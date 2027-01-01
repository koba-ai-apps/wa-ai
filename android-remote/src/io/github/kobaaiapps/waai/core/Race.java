package io.github.kobaaiapps.waai.core;

import java.io.IOException;
import java.net.Socket;
import java.net.SocketAddress;

/**
 * いくつかの住所を少しずつずらして並べて叩き、
 * 先に TCP でつながった住所を選ぶ（Happy Eyeballs の形）。
 * - i 番目は前の番を始めてから stagger ms 後に始める。始めた番が全部だめになったら待たずに次を始める。
 * - 先につながった socket を返し、ほかは閉じる（叩いている途中の connect も閉じて止める）。
 * - 前は届かない住所（PC がもういない拠点の住所）を 1 つずつ 2 秒待ってから次へ進んでいた。
 * 試すのは TCP のつなぎだけ（TLS・鍵は Link がつないだ後で今まで通り）。Android に頼らない（試験で押さえる）。
 */
public final class Race {
    private Race() {}

    public interface Opener {
        /** i 番の socket（まだつないでいない・網に結んだ物）。作れなければ投げる＝その番はだめ。 */
        Socket make(int i) throws IOException;

        SocketAddress to(int i);
    }

    public static final class Won {
        public final int i;
        public final Socket s;
        public final long ms;

        Won(int i, Socket s, long ms) {
            this.i = i;
            this.s = s;
            this.ms = ms;
        }
    }

    /** 並べて叩く間の様子（錠 this の中で読み書き）。 */
    private static final class St {
        final Socket[] socks;
        IOException last;
        int failed;
        Won won;
        boolean over;   // 決め終えた（勝ちが決まった・全部だめ・止めた）＝後から届いた socket は閉じる

        St(int n) {
            socks = new Socket[n];
        }
    }

    /** n 個を並べて叩く。ms＝1 つの番のつなぐ待ち。全部だめなら最後の訳を投げる。 */
    public static Won first(final int n, final int staggerMs, final int ms, final Opener o) throws IOException {
        if (n <= 0) throw new IOException("no route");
        final St st = new St(n);
        final long t0 = System.nanoTime();
        int started = 0;
        long nextAt = 0;
        Won w;
        try {
            synchronized (st) {
                while (st.won == null) {
                    long now = (System.nanoTime() - t0) / 1000000L;
                    if (started < n && (now >= nextAt || st.failed >= started)) {
                        start(started, st, t0, ms, o);
                        started++;
                        nextAt = now + staggerMs;
                        continue;
                    }
                    if (started >= n && st.failed >= n) break;
                    st.wait(started < n ? Math.max(1, nextAt - now) : 100);
                }
            }
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
            synchronized (st) {
                st.over = true;
                st.won = null;
            }
            closeAll(st, null);
            throw new IOException("stopped");
        }
        synchronized (st) {
            st.over = true;
            w = st.won;
        }
        closeAll(st, w == null ? null : w.s);
        if (w == null) throw st.last != null ? st.last : new IOException("no route");
        return w;
    }

    private static void start(final int i, final St st, final long t0, final int ms, final Opener o) {
        Thread t = new Thread(new Runnable() {
            public void run() {
                Socket s = null;
                try {
                    s = o.make(i);
                    synchronized (st) {
                        if (st.over || st.won != null) {   // もう決まった＝叩かない
                            close(s);
                            st.failed++;
                            st.notifyAll();
                            return;
                        }
                        st.socks[i] = s;
                    }
                    s.connect(o.to(i), ms);
                    synchronized (st) {
                        if (!st.over && st.won == null) {
                            st.won = new Won(i, s, (System.nanoTime() - t0) / 1000000L);
                            st.notifyAll();
                            return;
                        }
                    }
                    close(s);   // 後から届いた＝閉じる
                } catch (IOException | RuntimeException e) {
                    close(s);
                    synchronized (st) {
                        st.last = e instanceof IOException ? (IOException) e : new IOException(e.toString());
                        st.failed++;
                        st.notifyAll();
                    }
                }
            }
        }, "remote-race-" + i);
        t.setDaemon(true);
        t.start();
    }

    private static void closeAll(St st, Socket keep) {
        synchronized (st) {
            for (int k = 0; k < st.socks.length; k++) {
                if (st.socks[k] != null && st.socks[k] != keep) {
                    close(st.socks[k]);
                    st.socks[k] = null;
                }
            }
        }
    }

    private static void close(Socket s) {
        if (s == null) return;
        try {
            s.close();
        } catch (IOException ignored) {
        }
    }
}
