package io.github.kobaaiapps.waai.core;

import java.io.Closeable;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicBoolean;

/**
 * 2つの流れを両向きにつなぐ。
 * adb reverse の tcp の口はスマホの adbd が全部の住所（*:18777）で待つ＝拠点の Wi-Fi から別のスマホが回り道に使えた。
 * サーバーはスマホの中だけの口（localabstract:…-remote-<番号>＝網から入れない）を張る。Java の TLS（SSLSocket）は Socket の上にしか
 * 載らないので、スマホの中の口（LocalSocket）と、このスマホの中だけで待つ loopback の socket をこれでつなぎ、Link はその socket へつなぐ。
 * どちらかが終わったら（読み終わり・失敗・close）、全部を閉じて両方の担当を終える。Android に頼らない＝試験できる。
 */
public final class Pump {
    private Pump() {
    }

    /** サーバーの pc_remote.local_name と同じ名前（"localabstract:" の後ろ）。 */
    public static String localName(int port) {
        return "waai-remote-" + port;
    }

    public interface Handle extends Closeable {
        /** 両向きの担当が終わるまで待つ（ms の内に終われば true）。 */
        boolean await(long ms) throws InterruptedException;

        /** b の読み → a の書きへ流した字の数（スマホの中だけの口の側から来た＝PC に届いたか）。 */
        long fromB();
    }

    /**
     * 次の USB のつなぎをスマホの中だけの口にするか。スマホの中だけの口でつないで PC から何も来なかった
     * （adb に古い口が残って行き先が無い・サーバーが戻った）時は、次の 1 回を tcp の口にする＝行き止まりのままにしない。
     */
    public static final class Way {
        private boolean tcpNext;

        public synchronized boolean local() {
            if (tcpNext) {
                tcpNext = false;
                return false;
            }
            return true;
        }

        /** viaLocal＝スマホの中だけの口でつないだ・reached＝PC から字が来た。 */
        public synchronized void result(boolean viaLocal, boolean reached) {
            if (viaLocal && !reached) tcpNext = true;
        }
    }

    /** a の読み → b の書き・b の読み → a の書きを別々の担当で流す。all＝終わる時に閉じる物（両方の socket）。 */
    public static Handle bridge(InputStream aIn, OutputStream aOut, InputStream bIn, OutputStream bOut, Closeable... all) {
        final CountDownLatch done = new CountDownLatch(2);
        final AtomicBoolean closed = new AtomicBoolean();
        final Runnable closeAll = new Runnable() {   // 組み立て（build.sh）は lambda を使えない
            public void run() {
                if (!closed.compareAndSet(false, true)) return;
                for (Closeable c : all) {
                    try {
                        c.close();
                    } catch (IOException | RuntimeException ignored) {
                    }
                }
            }
        };
        final java.util.concurrent.atomic.AtomicLong ba = new java.util.concurrent.atomic.AtomicLong();
        start(aIn, bOut, closeAll, done, "remote-pump-ab", null);
        start(bIn, aOut, closeAll, done, "remote-pump-ba", ba);
        return new Handle() {
            public boolean await(long ms) throws InterruptedException {
                return done.await(ms, TimeUnit.MILLISECONDS);
            }

            public long fromB() {
                return ba.get();
            }

            public void close() {
                closeAll.run();
            }
        };
    }

    private static void start(final InputStream in, final OutputStream out, final Runnable closeAll, final CountDownLatch done, String name,
                              final java.util.concurrent.atomic.AtomicLong count) {
        Thread t = new Thread(new Runnable() {
            public void run() {
                byte[] buf = new byte[64 * 1024];
                try {
                    int n;
                    // flush はしない（Socket・LocalSocket の出口に溜めは無い・LocalSocket の flush は送り切るまで 10ms ずつ寝る）
                    while ((n = in.read(buf)) >= 0) {
                        out.write(buf, 0, n);
                        if (count != null) count.addAndGet(n);
                    }
                } catch (IOException | RuntimeException ignored) {
                    // 片方が閉じた・切れた＝下で全部閉じる
                } finally {
                    closeAll.run();
                    done.countDown();
                }
            }
        }, name);
        t.setDaemon(true);
        t.start();
    }
}
