import java.io.BufferedReader;
import java.io.File;
import java.io.IOException;
import java.io.InputStreamReader;
import java.io.OutputStreamWriter;
import java.io.Writer;
import java.net.Socket;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.concurrent.TimeUnit;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

import io.github.kobaaiapps.waai.core.Addrs;
import io.github.kobaaiapps.waai.core.Link;
import io.github.kobaaiapps.waai.core.NoteState;
import io.github.kobaaiapps.waai.core.NoteWatch;
import io.github.kobaaiapps.waai.core.Proto;
import io.github.kobaaiapps.waai.core.Tls;

/**
 * 本物の監視（NoteWatch・Link）と、本物のサーバー（pc-remote/dev_fake_server.py）の結合試験。
 * ログイン切れの CLI（claude=3）が nt で届く・直れば nx で消える・画面の接続（同じ鍵）を蹴らない・止めて張り直しても同じ物を鳴らし直さない。
 *   java NoteIntegrationTest <pc-remote の場所> <python>
 */
public class NoteIntegrationTest {
    static int n;

    static void ok(boolean b, String what) {
        n++;
        if (!b) throw new AssertionError(what);
    }

    static String jval(String json, String regex) {
        Matcher m = Pattern.compile(regex).matcher(json);
        if (!m.find()) throw new IllegalStateException("JSON field not found: " + regex + " in " + json);
        return m.group(1);
    }

    interface Cond {
        boolean ok();
    }

    static boolean wait(Cond c, int ms) throws InterruptedException {
        long end = System.currentTimeMillis() + ms;
        while (System.currentTimeMillis() < end) {
            if (c.ok()) return true;
            Thread.sleep(50);
        }
        return c.ok();
    }

    public static void main(String[] args) throws Exception {
        ProcessBuilder pb = new ProcessBuilder(args[1], new File(args[0], "dev_fake_server.py").getPath(), "--port", "0",
                "--agents", "claude=3,codex=1,gemini=0,agy=1");
        pb.redirectErrorStream(false);
        Process proc = pb.start();
        Writer stdin = new OutputStreamWriter(proc.getOutputStream(), StandardCharsets.UTF_8);
        final BufferedReader br = new BufferedReader(new InputStreamReader(proc.getInputStream(), StandardCharsets.UTF_8));
        String first = br.readLine();
        final int port = Integer.parseInt(jval(first, "\"port\"\\s*:\\s*(\\d+)"));
        final String pin = jval(first, "\"pin\"\\s*:\\s*\"([0-9a-f]{64})\"");
        final String dev = jval(first, "\"phone\"\\s*:\\s*\\{[^}]*\"name\"\\s*:\\s*\"([^\"]+)\"");
        final String keyHex = jval(first, "\"phone\"\\s*:\\s*\\{[^}]*\"key\"\\s*:\\s*\"([0-9a-f]{64})\"");
        for (final BufferedReader r : new BufferedReader[]{br, new BufferedReader(new InputStreamReader(proc.getErrorStream(), StandardCharsets.UTF_8))}) {
            Thread t = new Thread(new Runnable() {
                public void run() {
                    try {
                        while (r.readLine() != null) {
                        }
                    } catch (IOException ignored) {
                    }
                }
            });
            t.setDaemon(true);
            t.start();
        }
        try {
            run(port, pin, dev, keyHex, stdin);
        } finally {
            try {
                stdin.close();
            } catch (IOException ignored) {
            }
            proc.destroy();
            proc.waitFor(2, TimeUnit.SECONDS);
            proc.destroyForcibly();
        }
        System.out.println("NoteIntegrationTest: " + n + " ok");
    }

    static void run(final int port, final String pin, final String dev, final String keyHex, Writer stdin) throws Exception {
        final NoteState st = new NoteState();
        final List<NoteState.Act> got = Collections.synchronizedList(new ArrayList<NoteState.Act>());
        NoteWatch w = new NoteWatch(new NoteWatch.Net() {
            public Socket raw(Addrs.Cand c) {
                return new Socket();
            }
        }, st, new NoteWatch.Sink() {
            public void acts(List<NoteState.Act> a) {
                got.addAll(a);
            }
        });
        w.pingMs = 500;
        w.retryMs = 300;
        List<Addrs.Cand> cands = new ArrayList<>();
        cands.add(new Addrs.Cand("wifi", "127.0.0.1"));
        NoteWatch.Target t = new NoteWatch.Target("pcA", "テスト PC", dev, keyHex, port, pin, cands);

        // 画面の接続（同じ鍵）を先に張る＝監視が来ても蹴られない
        final Link screen = new Link(new Link.Dialer() {
            public Socket raw() {
                return new Socket();
            }

            public java.net.SocketAddress where() {
                return new java.net.InetSocketAddress("127.0.0.1", port);
            }

            public Socket secure(Socket s) throws IOException {
                return Tls.wrap(s, "127.0.0.1", port, pin, 3000);
            }
        }, new Link.Creds() {
            public String dev() {
                return dev;
            }

            public byte[] key() {
                return Proto.unhex(keyHex);
            }
        }, new Link.Listener() {
            public void state(Link.State s) {
            }

            public void released() {
            }
        });
        screen.start();
        ok(wait(new Cond() {
            public boolean ok() {
                return screen.state() == Link.State.UP;
            }
        }, 8000), "画面の接続が張れた");

        final int screenConn = screen.conn();   // 蹴られて張り直されると番号が進む（UP に戻って見分けがつかなくなるのを防ぐ）
        w.sync(java.util.Collections.singletonList(t));
        ok(wait(new Cond() {
            public boolean ok() {
                synchronized (got) {
                    for (NoteState.Act a : got) if (a.type == 'P' && "login".equals(a.item.kind)) return true;
                }
                return false;
            }
        }, 10000), "ログイン切れ（claude=3）の気づきが届く");
        NoteState.Act login = null;
        synchronized (got) {
            for (NoteState.Act a : got) if (a.type == 'P') login = a;
        }
        ok("pcA/l-claude".equals(login.key), "鍵は PC×id（l-claude）: " + login.key);
        ok("Claude".equals(login.item.title), "題は CLI の名前だけ: " + login.item.title);
        ok(login.sound, "最初は鳴る");
        ok(wait(new Cond() {
            public boolean ok() {
                return w_up(screen);
            }
        }, 500), "画面の接続は蹴られていない");
        Thread.sleep(1500);   // 監視の ping が何度か回る間
        ok(screen.state() == Link.State.UP && screen.conn() == screenConn, "見張りが張られている間も画面の接続は UP のまま・張り直されていない");
        ok(w.up("pcA"), "見張りも UP");

        // 画面が前に出た＝監視を止める・離れたら張り直す＝同じ通知を鳴らし直さない
        int before;
        synchronized (got) {
            before = count(got, 'P');
        }
        w.pause();
        ok(!w.up("pcA"), "pause で見張りの接続が無い");
        ok(st.size() == 1, "通知はそのまま（消さない）");
        w.resume();
        ok(wait(new Cond() {
            public boolean ok() {
                return w.up("pcA");
            }
        }, 8000), "resume で張り直す");
        Thread.sleep(2500);
        synchronized (got) {
            ok(count(got, 'P') == before, "張り直しても同じ物を出し直さない");
        }

        // 直れば消える・別の CLI が切れれば出る
        stdin.write("claude=1\n");
        stdin.flush();
        ok(wait(new Cond() {
            public boolean ok() {
                synchronized (got) {
                    return count(got, 'C') >= 1;
                }
            }
        }, 8000), "ログインし直したら nx で消える");
        ok(st.size() == 0, "表も空");
        stdin.write("codex=3\n");
        stdin.flush();
        ok(wait(new Cond() {
            public boolean ok() {
                return st.has("pcA", "l-codex");
            }
        }, 8000), "codex が切れたら出る");

        // 止める＝全部消す
        w.stop();
        ok(st.size() == 0, "stop で通知を全部消す");
        ok(!w.up("pcA"), "stop で接続も無い");
        screen.stop();
    }

    static boolean w_up(Link l) {
        return l.state() == Link.State.UP;
    }

    static int count(List<NoteState.Act> l, char t) {
        int c = 0;
        for (NoteState.Act a : l) if (a.type == t) c++;
        return c;
    }
}
