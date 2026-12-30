import java.io.BufferedReader;
import java.io.InputStreamReader;
import java.io.OutputStream;
import java.net.ServerSocket;
import java.net.Socket;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

import io.github.kobaaiapps.waai.core.Link;
import io.github.kobaaiapps.waai.core.Proto;
import io.github.kobaaiapps.waai.core.Touch;

/** core の試験（javac と java だけ）。Proto の印は pc-remote/test_pc_remote.py の VECTOR と同じ値を確かめる。 */
public class CoreTest {
    static int n;

    static void eq(Object want, Object got, String what) {
        n++;
        if (want == null ? got != null : !want.equals(got)) throw new AssertionError(what + ": want " + want + " got " + got);
    }

    static void ok(boolean b, String what) {
        eq(true, b, what);
    }

    static void waitFor(java.util.function.BooleanSupplier c, String what) throws Exception {
        long end = System.currentTimeMillis() + 4000;
        while (System.currentTimeMillis() < end) {
            if (c.getAsBoolean()) {
                ok(true, what);
                return;
            }
            Thread.sleep(20);
        }
        throw new AssertionError("時間切れ: " + what);
    }

    static byte[] key() {
        byte[] k = new byte[32];
        for (int i = 0; i < 32; i++) k[i] = (byte) i;
        return k;
    }

    public static void main(String[] a) throws Exception {
        proto();
        touch();
        link();
        System.out.println("CoreTest ok（" + n + "）");
    }

    static void proto() {
        // Python のサーバーと同じ印になる（pc-remote/test_pc_remote.py の VECTOR_*）
        eq("86ce89eb535c30cd5164c65f503fb58900a255d7a84b982c45e72ac8d66289bc",
                Proto.sign(key(), "00112233445566778899aabbccddeeff", "x7pro 1 1700000000000 move 3 -4"), "印");
        // サーバーの返事の印（pc_remote.sign_reply と同じ値）
        eq("68c2639fac63893584f70cdb01e0f43eb513ab3346e56f43e0fe0ec9c4751c61",
                Proto.sign(key(), "S\n00112233445566778899aabbccddeeff", "ok 1"), "返事の印");
        String l = Proto.line(key(), "n", "x7pro", 2, 5, "ping");
        ok(l.startsWith("x7pro 2 5 ping "), "行の形");
        eq(Proto.sign(key(), "n", "x7pro 2 5 ping"), l.substring(l.lastIndexOf(' ') + 1), "行の印");
        eq("text 44GC8J-YgA", Proto.text("あ😀"), "文字は base64url・= なし");
        eq(null, Proto.text(""), "空は送らない");
        eq(null, Proto.text(new String(new char[1001]).replace('\0', 'a')), "長すぎる");
        ok(Proto.text(new String(new char[1000]).replace('\0', 'a')) != null, "1000 字まで");
        eq(null, Proto.unhex("abc"), "短い鍵");
        eq(null, Proto.unhex("G" + Proto.hex(key()).substring(1)), "16進でない鍵");
        ok(java.util.Arrays.equals(key(), Proto.unhex(Proto.hex(key()))), "鍵の行き来");
        ok(Proto.validName("x7pro") && !Proto.validName("X7") && !Proto.validName("") && !Proto.validName("a b"), "名前");
        ok(Proto.validPort(18777) && !Proto.validPort(80) && !Proto.validPort(70000), "番号");
    }

    static void touch() {
        ok(Touch.isTap(120, 3, 10), "叩いた");
        ok(!Touch.isTap(500, 3, 10), "長い");
        ok(!Touch.isTap(100, 30, 10), "動かした");
        Touch.Accum ac = new Touch.Accum();
        int sum = 0;
        for (int i = 0; i < 10; i++) sum += ac.take(0.3f);
        eq(3, sum, "端数を持ち越す");
        ac.reset();
        eq(-1, ac.take(-1.5f), "負の向き");
        eq(-1, ac.take(-0.5f), "負の端数（-0.5 と -0.5 で -1）");
        eq(1, Touch.clampSpeed(9), "速さの段の外はふつう");
    }

    /** 偽のサーバー（合言葉を出し、印を確かめて ok を返す）。 */
    static final class Fake implements Runnable {
        final ServerSocket ss = new ServerSocket(0, 4, java.net.InetAddress.getByName("127.0.0.1"));
        final List<String> got = Collections.synchronizedList(new ArrayList<String>());
        volatile String reply = null;   // null＝ok を返す・"ng key" 等＝それを返して切る
        volatile Socket cur;
        volatile String curNonce;
        volatile boolean forge;
        volatile int conns;

        Fake() throws Exception {
            Thread t = new Thread(this);
            t.setDaemon(true);
            t.start();
        }

        public void run() {
            try {
                while (true) {
                    Socket s = ss.accept();
                    cur = s;
                    conns++;
                    String nonce = String.format("%032x", conns);
                    curNonce = nonce;
                    OutputStream out = s.getOutputStream();
                    out.write(("nonce " + nonce + "\n").getBytes(StandardCharsets.UTF_8));
                    BufferedReader in = new BufferedReader(new InputStreamReader(s.getInputStream(), StandardCharsets.UTF_8));
                    String l;
                    try {
                        while ((l = in.readLine()) != null) {
                            String mac = l.substring(l.lastIndexOf(' ') + 1);
                            String body = l.substring(0, l.lastIndexOf(' '));
                            if (!Proto.sign(key(), nonce, body).equals(mac)) {
                                out.write("ng key\n".getBytes(StandardCharsets.UTF_8));
                                s.close();
                                break;
                            }
                            String[] p = body.split(" ", 4);
                            got.add(p[1] + ":" + p[3]);
                            if (reply != null) {
                                out.write((reply + "\n").getBytes(StandardCharsets.UTF_8));
                                s.close();
                                break;
                            }
                            String ok = "ok " + p[1];
                            // 偽のサーバー（鍵を知らない）: 印なし／でたらめの鍵の印
                            String rmac = forge ? Proto.sign(new byte[32], "S\n" + nonce, ok) : Proto.sign(key(), "S\n" + nonce, ok);
                            out.write((ok + " " + rmac + "\n").getBytes(StandardCharsets.UTF_8));
                        }
                    } catch (java.io.IOException ignored) {
                    }
                }
            } catch (Exception ignored) {
            }
        }

        boolean has(String cmd) {
            synchronized (got) {
                for (String g : got) if (g.endsWith(":" + cmd)) return true;
            }
            return false;
        }
    }

    static void link() throws Exception {
        final Fake f = new Fake();
        final List<Link.State> states = Collections.synchronizedList(new ArrayList<Link.State>());
        final int[] released = {0};
        final byte[][] k = {key()};
        Link.Creds creds = new Link.Creds() {
            public String dev() { return "x7pro"; }
            public byte[] key() { return k[0]; }
        };
        Link link = new Link("127.0.0.1", f.ss.getLocalPort(), creds, new Link.Listener() {
            public void state(Link.State s) { states.add(s); }
            public void released() { released[0]++; }
        });
        link.pingMs = 200;
        link.retryMs = 100;
        ok(!link.send("click l"), "つながる前の命令は捨てる");
        link.start();
        waitFor(() -> link.state() == Link.State.UP, "つながる");
        ok(f.got.get(0).equals("1:ping"), "最初は ping で鍵を確かめる");
        ok(link.send("click l"), "送れる");
        waitFor(() -> f.has("click l"), "命令が届く");
        link.move(3, 4);
        link.move(2, -1);
        waitFor(() -> f.has("move 5 3") || (f.has("move 3 4") && f.has("move 2 -1")), "動きを足して送る");
        int before = f.got.size();
        Thread.sleep(700);
        ok(f.got.size() >= before + 2, "何も無ければ ping を続ける");
        // 通し番号は増え続ける
        synchronized (f.got) {
            long last = 0;
            for (String g : f.got) {
                long s = Long.parseLong(g.split(":")[0]);
                ok(s > last, "通し番号が増える");
                last = s;
            }
        }
        // サーバーが「離した」と言ったら知らせる
        f.cur.getOutputStream().write(("released " + Proto.sign(key(), "S\n" + f.curNonce, "released") + "\n").getBytes(StandardCharsets.UTF_8));
        waitFor(() -> released[0] == 1, "released を知らせる");
        // 切られたらつなぎ直す（通し番号は 1 から）
        int c0 = f.conns;
        f.cur.close();
        waitFor(() -> f.conns > c0 && link.state() == Link.State.UP, "つなぎ直す");
        ok(states.contains(Link.State.DOWN), "切れた間は DOWN");
        // 違う鍵
        k[0] = new byte[32];
        f.cur.close();
        waitFor(() -> link.state() == Link.State.BADKEY, "違う鍵は BADKEY");
        ok(!link.send("click r"), "BADKEY の間は送らない");
        k[0] = key();
        waitFor(() -> link.state() == Link.State.UP, "鍵を入れ直すと戻る");
        // 時計のずれ
        f.reply = "ng time";
        f.cur.close();
        waitFor(() -> link.state() == Link.State.BADTIME, "時刻を断られたら BADTIME");
        f.reply = null;
        link.stop();
        // 鍵が無い
        k[0] = null;
        Link l2 = new Link("127.0.0.1", f.ss.getLocalPort(), creds, new Link.Listener() {
            public void state(Link.State s) {}
            public void released() {}
        });
        l2.retryMs = 50;
        l2.start();
        waitFor(() -> l2.state() == Link.State.NOKEY, "鍵が無いと NOKEY");
        l2.stop();
        // stop → すぐ start でも thread は1本
        k[0] = key();
        Link l3 = new Link("127.0.0.1", f.ss.getLocalPort(), creds, new Link.Listener() {
            public void state(Link.State s) {}
            public void released() {}
        });
        l3.pingMs = 100;
        l3.start();
        waitFor(() -> l3.state() == Link.State.UP, "l3 つながる");
        final int c3 = f.conns;
        long t3 = System.nanoTime();
        l3.stop();
        eq(Link.State.DOWN, l3.state(), "stop で UP を残さない（査読 R13）");
        l3.start();
        // 網が替わった時の stop→start（RemoteService の網の知らせ）は寝ずにすぐつなぎ直す
        waitFor(() -> f.conns > c3, "l3 新しい接続が来る");
        long ms3 = (System.nanoTime() - t3) / 1000000L;
        ok(ms3 < 200, "stop→start から 200ms 以内に新しい接続（" + ms3 + "ms）");
        waitFor(() -> l3.state() == Link.State.UP, "l3 つなぎ直す");
        Thread.sleep(300);
        int alive = 0;
        for (Thread t : Thread.getAllStackTraces().keySet()) if (t.getName().equals("remote-link") && t.isAlive()) alive++;
        eq(1, alive, "つなぎの thread は1本");
        l3.stop();

        // 偽のサーバー（鍵を知らない）には「つながった」と出さず、命令も送らない
        f.forge = true;
        Link l4 = new Link("127.0.0.1", f.ss.getLocalPort(), creds, new Link.Listener() {
            public void state(Link.State s) {}
            public void released() {}
        });
        l4.retryMs = 50;
        f.got.clear();
        l4.start();
        long end = System.currentTimeMillis() + 800;
        while (System.currentTimeMillis() < end) {
            ok(l4.state() != Link.State.UP, "偽の受け口で UP にならない");
            ok(!l4.send("text QUJD"), "偽の受け口へ文字を送らない");
            Thread.sleep(40);
        }
        synchronized (f.got) {
            for (String g : f.got) ok(g.endsWith(":ping"), "偽の受け口へ届いたのは ping だけ");
        }
        l4.stop();
        f.forge = false;

        // 鍵が入った後、サーバーが止まっていれば NOKEY を残さず DOWN
        ServerSocket dead = new ServerSocket(0, 1, java.net.InetAddress.getByName("127.0.0.1"));
        int deadPort = dead.getLocalPort();
        dead.close();
        final byte[][] k5 = {null};
        Link l5 = new Link("127.0.0.1", deadPort, new Link.Creds() {
            public String dev() { return "x7pro"; }
            public byte[] key() { return k5[0]; }
        }, new Link.Listener() {
            public void state(Link.State s) {}
            public void released() {}
        });
        l5.retryMs = 50;
        l5.start();
        waitFor(() -> l5.state() == Link.State.NOKEY, "l5 鍵なし");
        k5[0] = key();
        waitFor(() -> l5.state() == Link.State.DOWN, "鍵が入って受け口が無ければ DOWN");
        waitFor(() -> l5.misses() >= 1, "UP にならずに終えたつなぎを数える（1.28・Router が網の道の一巡を見る）");
        l5.stop();

        // 命令はそれまでの動きの後ろに並ぶ（動きが前の命令を追い越さない）
        Link l6 = new Link("127.0.0.1", f.ss.getLocalPort(), creds, new Link.Listener() {
            public void state(Link.State s) {}
            public void released() {}
        });
        l6.start();
        waitFor(() -> l6.state() == Link.State.UP, "l6 つながる");
        f.got.clear();
        l6.move(4, 0);
        l6.send("down l");
        l6.move(0, 7);
        l6.send("up l");
        waitFor(() -> f.has("up l"), "l6 届く");
        List<String> seen = new ArrayList<>();
        synchronized (f.got) {
            for (String g : f.got) if (!g.endsWith(":ping")) seen.add(g.substring(g.indexOf(':') + 1));
        }
        eq("[move 4 0, down l, move 0 7, up l]", seen.toString(), "動きと命令の順");
        // 並び B を何度も（2巡目の再現＝前の作りでは 300 回中 287 回崩れた）
        int bad = 0;
        for (int i = 0; i < 300; i++) {
            f.got.clear();
            l6.move(4, 0);
            l6.send("down l");
            l6.move(0, 7);
            l6.send("click r");
            long until = System.currentTimeMillis() + 2000;
            while (!f.has("click r") && System.currentTimeMillis() < until) Thread.sleep(1);
            List<String> s6 = new ArrayList<>();
            synchronized (f.got) {
                for (String g : f.got) if (!g.endsWith(":ping")) s6.add(g.substring(g.indexOf(':') + 1));
            }
            if (!s6.toString().equals("[move 4 0, down l, move 0 7, click r]")) bad++;
        }
        eq(0, bad, "並び B を 300 回・動きが命令を追い越さない");
        l6.stop();

        // retryMs より長く UP だった接続が切れたら、1 回目は寝ずにつなぎ直す（前は必ず retryMs 寝た）
        Link l7 = new Link("127.0.0.1", f.ss.getLocalPort(), creds, new Link.Listener() {
            public void state(Link.State s) {}
            public void released() {}
        });
        l7.pingMs = 200;
        l7.retryMs = 800;
        l7.start();
        waitFor(() -> l7.state() == Link.State.UP, "l7 つながる");
        Thread.sleep(900);
        final int c7 = f.conns;
        long t7 = System.nanoTime();
        f.cur.close();
        waitFor(() -> f.conns > c7 && l7.state() == Link.State.UP, "l7 つなぎ直す");
        long ms7 = (System.nanoTime() - t7) / 1000000L;
        ok(ms7 < 500, "長くつながっていた接続が切れたら寝ずにつなぎ直す（" + ms7 + "ms・寝れば 800ms 以上）");
        eq(0, l7.misses(), "UP になったつなぎは数えない");
        l7.stop();

        // 上の道の試しは合言葉の 1 行まで読めた時だけ「届いた」（TCP がつながるだけでは届いていない）
        Fake fr = new Fake();
        ok(Link.reach(Link.plain("127.0.0.1", fr.ss.getLocalPort()), 500, 1000), "試し: 合言葉まで読めたら届いた");
        ok(!Link.reach(Link.plain("127.0.0.1", deadPort), 500, 1000), "試し: 口が無ければ届かない");
        ServerSocket mute = new ServerSocket(0, 4, java.net.InetAddress.getByName("127.0.0.1"));   // accept しない＝TCP はつながるが何も言わない
        long tm = System.nanoTime();
        ok(!Link.reach(Link.plain("127.0.0.1", mute.getLocalPort()), 500, 300),
                "試し: TCP はつながるが合言葉が来ない（adb reverse だけ残って受け口が止まっている形）＝届かない");
        ok((System.nanoTime() - tm) / 1000000L < 2000, "試し: 読みの上限で諦める");
        mute.close();
    }
}
