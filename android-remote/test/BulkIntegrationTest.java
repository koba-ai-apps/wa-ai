import java.io.BufferedReader;
import java.io.File;
import java.io.IOException;
import java.io.InputStreamReader;
import java.io.OutputStreamWriter;
import java.io.Writer;
import java.net.InetSocketAddress;
import java.net.ServerSocket;
import java.net.Socket;
import java.net.SocketAddress;
import java.nio.charset.StandardCharsets;
import java.security.SecureRandom;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Objects;
import java.util.Set;
import java.util.concurrent.BlockingQueue;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.LinkedBlockingQueue;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.concurrent.atomic.AtomicLong;
import java.util.concurrent.atomic.AtomicReference;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

import io.github.kobaaiapps.waai.core.Addrs;
import io.github.kobaaiapps.waai.core.BulkClient;
import io.github.kobaaiapps.waai.core.Hid;
import io.github.kobaaiapps.waai.core.Link;
import io.github.kobaaiapps.waai.core.Out;
import io.github.kobaaiapps.waai.core.PcStore;
import io.github.kobaaiapps.waai.core.Proto;
import io.github.kobaaiapps.waai.core.QrBulk;
import io.github.kobaaiapps.waai.core.QrPair;
import io.github.kobaaiapps.waai.core.Tls;

/**
 * 本番の BulkClient・Out・Link・QrBulk・QrPair と pc-remote/dev_fake_server.py の結合試験。
 * 1. 本接続（Out.vouch + Link）を張ったまま一括コピー（_kick で切れない・非接続 PC 並列・秘密非掲載・K' 認証・USB/BT 保留）
 * 2. wait の自動再試行と WAIT_CLAIM 分離（再発行で孤児にならない）
 * 3. 120 秒 / 240 秒の境目（120 秒で QR/仮鍵だけ消えても 240 秒まで番号許可が通る）
 * 4. 保留の再発行（再発行 QR には新しく招待した PC だけ・新スマホは登録済みスキップ＆進行中接続維持・m3 pc1 衝突回避）
 * 5. 3 回番号違い（gone → 「番号違い3回」表示・m2）・非 admin 拒否・sessions 10 / agents 値 3 → 1 遷移
 */
public class BulkIntegrationTest {
    static int n;
    // 試験は組む時の既定（Defaults＝自分用の網）に頼らない＝探してよい網の頭を私用の網の偽の頭（10.0.x）へ差し替える（私たちの組み方の 2 つの網の時だけ・名前の順はそのまま）
    static {
        if (io.github.kobaaiapps.waai.core.Defaults.LAN_PREFIXES.length == 2) {
            io.github.kobaaiapps.waai.core.Defaults.LAN_PREFIXES[0] = "10.0.41.";
            io.github.kobaaiapps.waai.core.Defaults.LAN_PREFIXES[1] = "10.0.132.";
        }
    }

    static void eq(Object want, Object got, String what) {
        n++;
        if (!Objects.equals(want, got)) {
            throw new AssertionError(what + ": want=" + want + " got=" + got);
        }
    }

    static void ok(boolean cond, String what) {
        eq(true, cond, what);
    }

    static final class FakeSrv implements AutoCloseable {
        final Process proc;
        final Writer stdin;
        final int port;
        final String pin, adminDev, adminKey, phoneDev, phoneKey;
        /** 偽のサーバーが標準出力へ出した「NOTIFY nonadmin …」（＝本物なら チャットへ飛ぶ警告）の数。 */
        final AtomicInteger nonAdminWarns = new AtomicInteger();

        FakeSrv(String pcrDir, String pyBin, String agentsArg) throws Exception {
            ProcessBuilder pb = new ProcessBuilder(
                    pyBin, new File(pcrDir, "dev_fake_server.py").getPath(),
                    "--port", "0", "--agents", agentsArg);
            pb.redirectErrorStream(false);
            this.proc = pb.start();
            this.stdin = new OutputStreamWriter(proc.getOutputStream(), StandardCharsets.UTF_8);
            final BufferedReader br = new BufferedReader(new InputStreamReader(proc.getInputStream(), StandardCharsets.UTF_8));
            String first = br.readLine();
            if (first == null) throw new IllegalStateException("dev_fake_server.py did not emit init JSON");
            this.port = Integer.parseInt(jval(first, "\"port\"\\s*:\\s*(\\d+)"));
            this.pin = jval(first, "\"pin\"\\s*:\\s*\"([0-9a-f]{64})\"");
            this.adminDev = jval(first, "\"admin\"\\s*:\\s*\\{[^}]*\"name\"\\s*:\\s*\"([^\"]+)\"");
            this.adminKey = jval(first, "\"admin\"\\s*:\\s*\\{[^}]*\"key\"\\s*:\\s*\"([0-9a-f]{64})\"");
            this.phoneDev = jval(first, "\"phone\"\\s*:\\s*\\{[^}]*\"name\"\\s*:\\s*\"([^\"]+)\"");
            this.phoneKey = jval(first, "\"phone\"\\s*:\\s*\\{[^}]*\"key\"\\s*:\\s*\"([0-9a-f]{64})\"");
            // stdout/stderr を読み捨ててパイプ詰まりを防ぐ（NOTIFY nonadmin だけ数える）
            Thread nt = new Thread(new Runnable() {
                public void run() {
                    try {
                        String ln;
                        while ((ln = br.readLine()) != null) {
                            if (ln.startsWith("NOTIFY nonadmin")) nonAdminWarns.incrementAndGet();
                        }
                    } catch (IOException ignored) {}
                }
            }, "fake-srv-notify");
            nt.setDaemon(true);
            nt.start();
            drain(new BufferedReader(new InputStreamReader(proc.getErrorStream(), StandardCharsets.UTF_8)));
        }

        void sendState(String line) throws IOException {
            stdin.write(line + "\n");
            stdin.flush();
        }

        public void close() {
            try { stdin.close(); } catch (IOException ignored) {}
            proc.destroy();
            try { proc.waitFor(2, TimeUnit.SECONDS); } catch (InterruptedException ignored) {}
            proc.destroyForcibly();
        }

        private static void drain(final BufferedReader r) {
            Thread t = new Thread(new Runnable() {
                public void run() {
                    try {
                        while (r.readLine() != null) {}
                    } catch (IOException ignored) {}
                }
            }, "fake-srv-drain");
            t.setDaemon(true);
            t.start();
        }

        private static String jval(String json, String regex) {
            Matcher m = Pattern.compile(regex).matcher(json);
            if (!m.find()) throw new IllegalStateException("JSON field not found: " + regex + " in " + json);
            return m.group(1);
        }
    }

    static final class FakeClock implements BulkClient.Clock {
        final AtomicLong mono;

        FakeClock(long initialMono) {
            this.mono = new AtomicLong(initialMono);
        }

        public long wallMs() {
            return System.currentTimeMillis();
        }

        public long monoMs() {
            return mono.get();
        }

        void advance(long deltaMs) {
            mono.addAndGet(deltaMs);
        }
    }

    static BulkClient.SocketFactory loopbackSockets() {
        return new BulkClient.SocketFactory() {
            public Socket open(String ip, int port, boolean ts) throws IOException {
                Socket s = new Socket();
                s.connect(new InetSocketAddress("127.0.0.1", port), 4000);
                return s;
            }
        };
    }

    static Link.Creds creds(final String dev, final String keyHex) {
        final byte[] k = Proto.unhex(keyHex);
        return new Link.Creds() {
            public String dev() { return dev; }
            public byte[] key() { return k; }
        };
    }

    static Link.Dialer tlsDialer(final int port, final String pin) {
        return new Link.Dialer() {
            public Socket raw() { return new Socket(); }
            public SocketAddress where() { return new InetSocketAddress("127.0.0.1", port); }
            public Socket secure(Socket s) throws IOException { return Tls.wrap(s, "127.0.0.1", port, pin, 6000); }
        };
    }

    static Out wrapOut(final Link wifiLink) {
        Out.Tcp tcp = new Out.Tcp() {
            public boolean up() { return wifiLink.state() == Link.State.UP; }
            public boolean send(String cmd) { return wifiLink.send(cmd); }
            public void move(int dx, int dy) {}
            public boolean fine() { return false; }
            public boolean mods() { return false; }
            public boolean paste() { return false; }
            public boolean shift() { return false; }
            public boolean choices() { return false; }
            public boolean vouch() { return wifiLink.vouchOk(); }
            public boolean vouchAdm() { return wifiLink.vouchAdmOk(); }
        };
        Out.Bt bt = new Out.Bt() {
            public boolean up() { return false; }
            public boolean report(int id, byte[] data) { return false; }
        };
        Out o = new Out(tcp, tcp, bt, new Out.Runner() {
            public void run(Runnable r) { r.run(); }
        }, new Out.Clock() {
            public long now() { return System.nanoTime() / 1_000_000L; }
            public void sleep(long ms) {}
        });
        o.setRoute(Out.Route.WIFI);
        return o;
    }

    static BulkClient.ActiveBridge makeActiveBridge(
            final String activeId, final Out out, final Link activeLink,
            final ConcurrentHashMap<String, BlockingQueue<String>> vouchedWaiters,
            final ConcurrentHashMap<String, BlockingQueue<QrBulk.VouchOkReply>> vouchokedWaiters,
            final AtomicBoolean forceBt) {
        return new BulkClient.ActiveBridge() {
            public boolean isCurrentPc(BulkClient.Target t) {
                return t != null && activeId.equals(t.id);
            }

            public boolean isBtActive(BulkClient.Target t) {
                return (forceBt.get() || out.route() == Out.Route.BT) && isCurrentPc(t);
            }

            public boolean isActiveTlsUp(BulkClient.Target t) {
                Out.Route r = out.route();
                return (r == Out.Route.WIFI || r == Out.Route.USB) && activeLink.state() == Link.State.UP;
            }

            public boolean activeCanVouch(BulkClient.Target t) {
                return out.canVouch();
            }

            public boolean activeIsAdmin(BulkClient.Target t) {
                return out.canVouchAdm();
            }

            public String learnedHost(BulkClient.Target t) {
                return t.host;
            }

            public List<Addrs.Cand> liveAddrs(BulkClient.Target t) {
                return Collections.singletonList(new Addrs.Cand(Addrs.LAN, t.pc));
            }

            public String sendVouchAndAwait(BulkClient.Target t, String cmd, String newDev, BulkClient.Handle handle, long timeoutMs) {
                BlockingQueue<String> q = new LinkedBlockingQueue<>();
                vouchedWaiters.put(newDev, q);
                try {
                    if (out.vouch(cmd) != Out.Res.OK) return null;
                    long end = System.currentTimeMillis() + timeoutMs;
                    while (!handle.isCancelled() && System.currentTimeMillis() < end) {
                        if (!isActiveTlsUp(t)) return null;
                        try {
                            String w = q.poll(50, TimeUnit.MILLISECONDS);
                            if (w != null) return w;
                        } catch (InterruptedException e) {
                            Thread.currentThread().interrupt();
                            return null;
                        }
                    }
                    return null;
                } finally {
                    vouchedWaiters.remove(newDev, q);
                }
            }

            public QrBulk.VouchOkReply sendVouchOkAndAwait(BulkClient.Target t, String cmd, String newDev, BulkClient.Handle handle, long timeoutMs) {
                BlockingQueue<QrBulk.VouchOkReply> q = new LinkedBlockingQueue<>();
                vouchokedWaiters.put(newDev, q);
                try {
                    if (out.vouch(cmd) != Out.Res.OK) return null;
                    long end = System.currentTimeMillis() + timeoutMs;
                    while (!handle.isCancelled() && System.currentTimeMillis() < end) {
                        if (!isActiveTlsUp(t)) return null;
                        try {
                            QrBulk.VouchOkReply r = q.poll(50, TimeUnit.MILLISECONDS);
                            if (r != null) return r;
                        } catch (InterruptedException e) {
                            Thread.currentThread().interrupt();
                            return null;
                        }
                    }
                    return null;
                } finally {
                    vouchokedWaiters.remove(newDev, q);
                }
            }
        };
    }

    static List<BulkClient.Target> awaitVouch(List<BulkClient.Target> targets, BulkClient.ActiveBridge active,
                                              BulkClient.SocketFactory sf, SecureRandom rng, BulkClient.Clock clk,
                                              final AtomicInteger progressCnt) throws Exception {
        return awaitVouch(targets, active, sf, rng, clk, QrBulk.MAX_TTL, BulkClient.DEFAULT_DEADLINE_MS, progressCnt);
    }

    static List<BulkClient.Target> awaitVouch(List<BulkClient.Target> targets, BulkClient.ActiveBridge active,
                                              BulkClient.SocketFactory sf, SecureRandom rng, BulkClient.Clock clk,
                                              int ttlSec, long deadlineMs, final AtomicInteger progressCnt) throws Exception {
        final CountDownLatch done = new CountDownLatch(1);
        final AtomicReference<List<BulkClient.Target>> ref = new AtomicReference<>();
        BulkClient.vouchAll(targets, active, sf, rng, clk, ttlSec, deadlineMs, new BulkClient.Callback() {
            public void progress(BulkClient.Target target) {
                if (progressCnt != null) progressCnt.incrementAndGet();
            }

            public void done(List<BulkClient.Target> results) {
                ref.set(results);
                done.countDown();
            }
        });
        ok(done.await(15, TimeUnit.SECONDS), "vouchAll 完了");
        return ref.get();
    }

    static List<BulkClient.Target> awaitVouchOk(List<BulkClient.Target> targets, String code4, BulkClient.ActiveBridge active,
                                                BulkClient.SocketFactory sf, BulkClient.Clock clk,
                                                int maxWaitRetries, long waitRetryMs) throws Exception {
        final CountDownLatch done = new CountDownLatch(1);
        final AtomicReference<List<BulkClient.Target>> ref = new AtomicReference<>();
        BulkClient.vouchOkAll(targets, code4, active, sf, clk, maxWaitRetries, waitRetryMs, new BulkClient.Callback() {
            public void done(List<BulkClient.Target> results) {
                ref.set(results);
                done.countDown();
            }
        });
        ok(done.await(15, TimeUnit.SECONDS), "vouchOkAll 完了");
        return ref.get();
    }

    static int unusedClosedPort() throws IOException {
        try (ServerSocket ss = new ServerSocket(0)) {
            return ss.getLocalPort();
        }
    }

    public static void main(String[] args) throws Exception {
        if (args.length < 2) {
            System.out.println("BulkIntegrationTest skipped（python3 / pc-remote なし）");
            return;
        }
        String pcrDir = args[0], pyBin = args[1];
        SecureRandom rng = new SecureRandom();
        BulkClient.SocketFactory sf = loopbackSockets();

        try (FakeSrv srv1 = new FakeSrv(pcrDir, pyBin, "claude=3,codex=1,gemini=2,agy=1");
             FakeSrv srv2 = new FakeSrv(pcrDir, pyBin, "claude=1,codex=1,gemini=1,agy=1")) {

            final CountDownLatch up1 = new CountDownLatch(1);
            final CountDownLatch ag1 = new CountDownLatch(1);
            final CountDownLatch ag2 = new CountDownLatch(1);
            final AtomicReference<Set<String>> lastExpired = new AtomicReference<>(Collections.<String>emptySet());
            final AtomicReference<Set<String>> lastNoLogin = new AtomicReference<>(Collections.<String>emptySet());
            final ConcurrentHashMap<String, BlockingQueue<String>> vouchedW = new ConcurrentHashMap<>();
            final ConcurrentHashMap<String, BlockingQueue<QrBulk.VouchOkReply>> vouchokedW = new ConcurrentHashMap<>();

            Link activeLink = new Link(tlsDialer(srv1.port, srv1.pin), creds(srv1.adminDev, srv1.adminKey), new Link.Listener() {
                public void state(Link.State s) {
                    if (s == Link.State.UP) up1.countDown();
                }

                public void released() {}

                public void agentsNoLogin(Set<String> k) { lastNoLogin.set(k); }

                public void agentsExpired(Set<String> k) { lastExpired.set(k); }

                public void agents(Map<String, Boolean> a) {
                    if (ag1.getCount() > 0) ag1.countDown();
                    else if (lastExpired.get().isEmpty()) ag2.countDown();
                }

                public void vouched(String dev, String word) {
                    BlockingQueue<String> q = vouchedW.get(dev);
                    if (q != null) q.offer(word);
                }

                public void vouchoked(String dev, String word, int left) {
                    BlockingQueue<QrBulk.VouchOkReply> q = vouchokedW.get(dev);
                    if (q != null) q.offer(new QrBulk.VouchOkReply(dev, word, left));
                }
            });
            activeLink.start();
            try {
                ok(up1.await(8, TimeUnit.SECONDS), "S1: 本接続 UP");
                Thread.sleep(250);
                ok(activeLink.vouchOk(), "S1: caps に vouch あり");
                ok(activeLink.cliAuth2Ok(), "S1: caps に cliauth2 あり");
                final int connBefore = activeLink.conn();
                eq(1, connBefore, "S1: 本接続の conn は 1");

                Out out = wrapOut(activeLink);
                ok(out.canVouch(), "S1: Out.canVouch 真");
                ok(activeLink.vouchAdmOk(), "S1(N8): admin の本接続は caps の vouchadm を読めている");
                ok(out.canVouchAdm(), "S1(N8): Out.canVouchAdm 真");
                final AtomicBoolean forceUsbOrBt = new AtomicBoolean(false);
                BulkClient.ActiveBridge bridge = makeActiveBridge("pc1", out, activeLink, vouchedW, vouchokedW, forceUsbOrBt);

                // ---- Scenario 1: 本接続を張ったまま 2 台一括コピー（pc1=本接続再利用, pc2=別 TLS 接続）
                BulkClient.Target t1 = new BulkClient.Target("pc1", "pc1", "開発PC", srv1.adminDev, srv1.adminKey, srv1.port, srv1.pin, "10.0.41.21", null, "");
                BulkClient.Target t2 = new BulkClient.Target("pc2", "pc2", "加工PC", srv2.adminDev, srv2.adminKey, srv2.port, srv2.pin, "10.0.41.22", null, "");
                AtomicInteger prog = new AtomicInteger();
                List<BulkClient.Target> res1 = awaitVouch(Arrays.asList(t1, t2), bridge, sf, rng, BulkClient.SYSTEM_CLOCK, prog);
                ok(prog.get() >= 2, "S1(m7): progress が各 PC ごとに呼ばれる");
                eq(BulkClient.OK, t1.status, "S1(I1): pc1 本接続で vouch OK");
                eq(BulkClient.OK, t2.status, "S1(m1): pc2 別接続で vouch OK");
                eq(connBefore, activeLink.conn(), "S1(I1): vouch 後も本接続が切れていない（_kick ゼロ）");
                eq(Link.State.UP, activeLink.state(), "S1(I1): 本接続が UP のまま");

                List<String> qrList = BulkClient.encodeNewQr(res1, rng);
                eq(1, qrList.size(), "S1: 2台は 1 枚の KRB1 QR");
                String qrStr = qrList.get(0);
                // m9: 本物の admin 鍵 K（hex と base64url 両方）が QR に一切含まれないことを検証
                ok(!qrStr.contains(srv1.adminKey) && !qrStr.contains(QrPair.hexToB64(srv1.adminKey)), "S1(m9): admin本鍵 K 非掲載");
                ok(!qrStr.contains(srv2.adminKey) && !qrStr.contains(QrPair.hexToB64(srv2.adminKey)), "S1(m9): pc2 admin本鍵非掲載");

                QrBulk.Chunk parsed = QrBulk.parse(qrStr);
                ok(parsed != null && parsed.entries.size() == 2, "S1: KRB1 パース成功（2台）");

                final String code1 = QrPair.code(rng);
                final CountDownLatch waitBoth = new CountDownLatch(2);
                final CountDownLatch batchDone1 = new CountDownLatch(1);
                final Map<String, String> savedNames = new ConcurrentHashMap<>();
                final Map<String, String> savedKeys = new ConcurrentHashMap<>();
                final AtomicInteger okCnt1 = new AtomicInteger();
                BulkClient.Handle npHandle1 = new BulkClient.Handle();
                BulkClient.runNewPhoneBulk(parsed.entries, code1, sf, rng, BulkClient.SYSTEM_CLOCK, npHandle1, new BulkClient.NewPhoneCallbacks() {
                    public String canSave(QrPair.Offer offer) { return null; }
                    public String save(QrPair.Offer offer, String name, String keyHex) {
                        savedNames.put(offer.host, name);
                        savedKeys.put(offer.host, keyHex);
                        return null;
                    }
                    public void onWaitingApproval(int index, QrBulk.Entry entry) { waitBoth.countDown(); }
                    public void onEntryDone(int index, QrBulk.Entry entry, String qrResult, String failReason) {}
                    public void onBatchDone(int okCount, int totalCount) {
                        okCnt1.set(okCount);
                        batchDone1.countDown();
                    }
                });
                ok(waitBoth.await(8, TimeUnit.SECONDS), "S1: 新スマホが 2 台とも qrwait 受信");

                awaitVouchOk(Arrays.asList(t1, t2), code1, bridge, sf, BulkClient.SYSTEM_CLOCK, 3, 200);
                eq(BulkClient.AUTH_OK, t1.status, "S1(I1): pc1 本接続で vouchok OK");
                eq(BulkClient.AUTH_OK, t2.status, "S1: pc2 別接続で vouchok OK");
                eq(connBefore, activeLink.conn(), "S1(I1): vouchok 後も本接続が切れていない（_kick ゼロ）");
                ok(batchDone1.await(8, TimeUnit.SECONDS), "S1: 新スマホ一括取り込み完了");
                eq(2, okCnt1.get(), "S1: 新スマホ 2 台とも登録完了");
                ok(savedKeys.containsKey("pc1") && savedKeys.get("pc1").length() == 64, "S1: pc1 の本鍵 K' 保存");
                ok(!qrStr.contains(savedKeys.get("pc1")) && !qrStr.contains(QrPair.hexToB64(savedKeys.get("pc1"))), "S1(m9): K' は QR 非掲載");

                // 新スマホの本鍵 K' で pc1 へ通常接続できることを検証
                final CountDownLatch newPhoneUp = new CountDownLatch(1);
                Link npLink = new Link(tlsDialer(srv1.port, srv1.pin), creds(savedNames.get("pc1"), savedKeys.get("pc1")), new Link.Listener() {
                    public void state(Link.State s) { if (s == Link.State.UP) newPhoneUp.countDown(); }
                    public void released() {}
                });
                npLink.start();
                try {
                    ok(newPhoneUp.await(6, TimeUnit.SECONDS), "S1: 新スマホが新規鍵 K' で pc1 に接続成功");
                } finally {
                    npLink.stop();
                }

                // N5: Bluetooth 接続中は PENDING、USB 本接続（TLS）は本接続で vouch を送る（切断ゼロ）
                forceUsbOrBt.set(true);
                BulkClient.Target tBt = new BulkClient.Target("pc1", "pc1", "開発PC", srv1.adminDev, srv1.adminKey, srv1.port, srv1.pin, "10.0.41.21", null, "");
                awaitVouch(Collections.singletonList(tBt), bridge, sf, rng, BulkClient.SYSTEM_CLOCK, null);
                eq(BulkClient.PENDING, tBt.status, "S1(I1/N5): Bluetooth 接続中は PENDING にする");
                ok(tBt.msg != null && tBt.msg.contains("Bluetooth") && !tBt.msg.contains("USB"), "S1(N5): Bluetooth 保留文言: " + tBt.msg);
                eq(connBefore, activeLink.conn(), "S1(I1): BT 保留でも本接続は無傷");
                forceUsbOrBt.set(false);

                out.setRoute(Out.Route.USB);
                BulkClient.Target tUsb = new BulkClient.Target("pc1", "pc1", "開発PC", srv1.adminDev, srv1.adminKey, srv1.port, srv1.pin, "10.0.41.21", null, "");
                awaitVouch(Collections.singletonList(tUsb), bridge, sf, rng, BulkClient.SYSTEM_CLOCK, null);
                eq(BulkClient.OK, tUsb.status, "S1(N5): USB 本接続でも vouch OK");
                eq(connBefore, activeLink.conn(), "S1(N5): USB 本接続でも切断ゼロ");
                out.setRoute(Out.Route.WIFI);

                // ---- Scenario 2: wait 自動再試行と WAIT_CLAIM 分離（I3）
                BulkClient.Target tw = new BulkClient.Target("pc1", "pc1", "開発PC", srv1.adminDev, srv1.adminKey, srv1.port, srv1.pin, "10.0.41.21", null, "");
                awaitVouch(Collections.singletonList(tw), bridge, sf, rng, BulkClient.SYSTEM_CLOCK, null);
                eq(BulkClient.OK, tw.status, "S2: vouch OK");
                final String code2 = QrPair.code(rng);
                // 2a: 新スマホ名乗り前に vouchok → 再試行上限後は WAIT_CLAIM（PENDING ではない！）
                awaitVouchOk(Collections.singletonList(tw), code2, bridge, sf, BulkClient.SYSTEM_CLOCK, 2, 100);
                eq(BulkClient.WAIT_CLAIM, tw.status, "S2(I3): 名乗り待ち切れは WAIT_CLAIM（PENDING でない）");
                eq(0, BulkClient.selectRetryPending(Collections.singletonList(tw)).size(), "S2(I3): WAIT_CLAIM は保留再発行の対象外");
                eq(1, BulkClient.selectVouchOkTargets(Collections.singletonList(tw), BulkClient.SYSTEM_CLOCK.monoMs()).size(), "S2(I3): WAIT_CLAIM はそのまま番号再送信できる");

                // 2b: vouchok 再試行の途中で新スマホが名乗れば自動で AUTH_OK に到達する
                final QrBulk.Entry twEntry = tw.entry;
                final CountDownLatch npDone2 = new CountDownLatch(1);
                final AtomicInteger okCnt2 = new AtomicInteger();
                Thread delayedClaim = new Thread(new Runnable() {
                    public void run() {
                        try { Thread.sleep(250); } catch (InterruptedException ignored) {}
                        BulkClient.runNewPhoneBulk(Collections.singletonList(twEntry), code2, sf, rng, BulkClient.SYSTEM_CLOCK, new BulkClient.Handle(), new BulkClient.NewPhoneCallbacks() {
                            public String canSave(QrPair.Offer offer) { return null; }
                            public String save(QrPair.Offer offer, String name, String keyHex) { return null; }
                            public void onWaitingApproval(int index, QrBulk.Entry entry) {}
                            public void onEntryDone(int index, QrBulk.Entry entry, String qrResult, String failReason) {}
                            public void onBatchDone(int okCount, int totalCount) {
                                okCnt2.set(okCount);
                                npDone2.countDown();
                            }
                        });
                    }
                }, "delayed-claim");
                delayedClaim.setDaemon(true);
                delayedClaim.start();
                awaitVouchOk(Collections.singletonList(tw), code2, bridge, sf, BulkClient.SYSTEM_CLOCK, 5, 200);
                eq(BulkClient.AUTH_OK, tw.status, "S2(I3): wait 再試行中に名乗りが来れば AUTH_OK");
                ok(npDone2.await(8, TimeUnit.SECONDS), "S2(I3): 新スマホも DONE 完了");
                eq(1, okCnt2.get(), "S2(I3): 新スマホ登録件数 1");

                // ---- Scenario 3: 120 秒 / 240 秒の境目（I2）
                FakeClock fclk = new FakeClock(1_000_000L);
                BulkClient.Target t120 = new BulkClient.Target("pc1", "pc1", "開発PC", srv1.adminDev, srv1.adminKey, srv1.port, srv1.pin, "10.0.41.21", null, "");
                awaitVouch(Collections.singletonList(t120), bridge, sf, rng, fclk, null);
                eq(BulkClient.OK, t120.status, "S3(I2): vouch OK");
                eq(1_000_000L + BulkClient.QR_TTL_MS, t120.qrExpiresAt, "S3(I2): qrExpiresAt は送信開始+120s");
                eq(1_000_000L + BulkClient.AUTH_TTL_MS, t120.authExpiresAt, "S3(I2): authExpiresAt は送信開始+240s");
                final String code3 = QrPair.code(rng);
                final CountDownLatch wait3 = new CountDownLatch(1);
                final CountDownLatch done3 = new CountDownLatch(1);
                final AtomicInteger okCnt3 = new AtomicInteger();
                // 120 秒以内に新スマホが QR を読み名乗る
                BulkClient.runNewPhoneBulk(Collections.singletonList(t120.entry), code3, sf, rng, fclk, new BulkClient.Handle(), new BulkClient.NewPhoneCallbacks() {
                    public String canSave(QrPair.Offer offer) { return null; }
                    public String save(QrPair.Offer offer, String name, String keyHex) { return null; }
                    public void onWaitingApproval(int index, QrBulk.Entry entry) { wait3.countDown(); }
                    public void onEntryDone(int index, QrBulk.Entry entry, String qrResult, String failReason) {}
                    public void onBatchDone(int okCount, int totalCount) {
                        okCnt3.set(okCount);
                        done3.countDown();
                    }
                });
                ok(wait3.await(6, TimeUnit.SECONDS), "S3(I2): 120秒前に新スマホが名乗り完了");
                // 121 秒経過 → expireQr で QR と仮鍵のみ消去、仮の名と番号入力は残る！
                fclk.advance(121_000L);
                ok(BulkClient.expireQr(Collections.singletonList(t120), fclk.monoMs()), "S3(I2): 121秒で expireQr 発火");
                eq(null, t120.entry, "S3(I2): 120秒経過で QR/仮鍵（entry）は消去");
                ok(t120.vouchDev != null, "S3(I2): 120秒経過でも仮の名（vouchDev）は保持");
                eq(1, BulkClient.selectVouchOkTargets(Collections.singletonList(t120), fclk.monoMs()).size(), "S3(I2): 121秒時点でも番号送信可");
                awaitVouchOk(Collections.singletonList(t120), code3, bridge, sf, fclk, 3, 150);
                eq(BulkClient.AUTH_OK, t120.status, "S3(I2): 121秒時点の vouchok が実サーバーで成功");
                ok(done3.await(6, TimeUnit.SECONDS) && okCnt3.get() == 1, "S3(I2): 新スマホ登録も成功");

                // 241 秒経過 → expireAuth で仮の名も消去
                BulkClient.Target t240 = new BulkClient.Target("pc1", "pc1", "開発PC", srv1.adminDev, srv1.adminKey, srv1.port, srv1.pin, "10.0.41.21", null, "");
                awaitVouch(Collections.singletonList(t240), bridge, sf, rng, fclk, null);
                fclk.advance(241_000L);
                ok(BulkClient.expireAuth(Collections.singletonList(t240), fclk.monoMs()), "S3(I2): 241秒で expireAuth 発火");
                eq(null, t240.vouchDev, "S3(I2): 240秒超過で仮の名も消去");
                eq(BulkClient.AUTH_EXPIRED, t240.status, "S3(I2): 240秒超過で AUTH_EXPIRED");
                eq(0, BulkClient.selectVouchOkTargets(Collections.singletonList(t240), fclk.monoMs()).size(), "S3(I2): 240秒超過後は送信不可");

                // ---- Scenario 4: 保留の再発行＋新スマホ登録済みスキップ＆進行中維持（I3・m3）
                // m3: main.host == null で pcList に pc1 があっても衝突せず両方残る
                PcStore.Main mainNoHost = new PcStore.Main(null, null, "f7", srv1.adminKey, srv1.port, srv1.pin, "10.0.41.21", null, null);
                PcStore.Pc existingPc1 = new PcStore.Pc("pc1", "既PC1", "f7", srv2.adminKey, srv2.port, srv2.pin, "10.0.41.22", null, null);
                List<BulkClient.Target> built = BulkClient.buildTargets(mainNoHost, srv1.port, Collections.singletonList(existingPc1));
                eq(2, built.size(), "S4(m3): main 未命名でも pc1 と衝突せず 2 台とも残る");
                ok(!built.get(0).host.equals(built.get(1).host), "S4(m3): host が重複しない (" + built.get(0).host + " vs " + built.get(1).host + ")");

                int deadPort = unusedClosedPort();
                BulkClient.Target rOnline = new BulkClient.Target("pc1", "pc1", "開発PC", srv1.adminDev, srv1.adminKey, srv1.port, srv1.pin, "10.0.41.21", null, "");
                BulkClient.Target rOffline = new BulkClient.Target("pc3", "pc3", "予備PC", srv2.adminDev, srv2.adminKey, deadPort, srv2.pin, "10.0.41.23", null, "");
                List<BulkClient.Target> all4 = new ArrayList<>(Arrays.asList(rOnline, rOffline));
                awaitVouch(all4, bridge, sf, rng, BulkClient.SYSTEM_CLOCK, null);
                eq(BulkClient.OK, rOnline.status, "S4(I3): 初回 pc1 は OK");
                eq(BulkClient.PENDING, rOffline.status, "S4(I3): 初回 pc3 は PENDING");
                List<String> qrFirst = BulkClient.encodeNewQr(all4, rng);
                eq(1, qrFirst.size(), "S4(I3): 初回 QR 1枚");
                eq(1, QrBulk.parse(qrFirst.get(0)).entries.size(), "S4(I3): 初回 QR は pc1 のみ 1台");

                // pc3 がオンラインになった想定で保留分だけ再発行
                BulkClient.Target rOfflineNowUp = new BulkClient.Target("pc3", "pc3", "予備PC", srv2.adminDev, srv2.adminKey, srv2.port, srv2.pin, "10.0.41.23", null, "");
                rOfflineNowUp.status = BulkClient.PENDING;
                all4.set(1, rOfflineNowUp);
                List<BulkClient.Target> pendingOnly = BulkClient.selectRetryPending(all4);
                eq(1, pendingOnly.size(), "S4(I3): 保留抽出は pc3 のみ 1台");
                eq("pc3", pendingOnly.get(0).id, "S4(I3): pc1 は再発行されない");
                String prevPc1Dev = rOnline.vouchDev;
                awaitVouch(pendingOnly, bridge, sf, rng, BulkClient.SYSTEM_CLOCK, null);
                eq(BulkClient.OK, rOfflineNowUp.status, "S4(I3): 再発行で pc3 OK");
                eq(prevPc1Dev, rOnline.vouchDev, "S4(I3): pc1 の仮の名は変わらない（孤児にならない）");
                List<String> qrReissue = BulkClient.encodeNewQr(pendingOnly, rng);
                QrBulk.Chunk reissueChunk = QrBulk.parse(qrReissue.get(0));
                eq(1, reissueChunk.entries.size(), "S4(I3): 再発行 QR には新しく招待した pc3 だけが入る");
                eq("pc3", reissueChunk.entries.get(0).host, "S4(I3): 再発行 QR の中身は pc3");

                // 新スマホ側の登録済みスキップ＆進行中スキップ
                PcStore.Pc regPc1 = new PcStore.Pc("pc1", "開発PC", "android", savedKeys.get("pc1"), srv1.port, srv1.pin, "10.0.41.21", null, null);
                Set<String> activeHosts = new HashSet<>();
                BulkClient.FilterResult f1 = BulkClient.filterNewPhoneEntries(
                        Arrays.asList(rOnline.entry, rOfflineNowUp.entry), PcStore.EMPTY, Collections.singletonList(regPc1), activeHosts);
                eq(1, f1.skippedRegistered.size(), "S4(I3): 既登録 pc1 をスキップ");
                eq(1, f1.toRun.size(), "S4(I3): 未登録 pc3 のみ実行対象");
                eq("pc3", f1.toRun.get(0).host, "S4(I3): 実行対象は pc3");
                activeHosts.add("pc3");
                BulkClient.FilterResult f2 = BulkClient.filterNewPhoneEntries(
                        Collections.singletonList(rOfflineNowUp.entry), PcStore.EMPTY, Collections.singletonList(regPc1), activeHosts);
                eq(0, f2.toRun.size(), "S4(I3): 進行中 pc3 の再スキャンは新規実行しない");
                eq(1, f2.skippedInFlight.size(), "S4(I3): 進行中 pc3 は skippedInFlight（接続を切らない）");

                // ---- Scenario 5: 3 回番号違い（gone → 「番号違い3回」・m2）＋ 非 admin 拒否 ＋ sessions 10 / agents 3→1
                BulkClient.Target tw3 = new BulkClient.Target("pc1", "pc1", "開発PC", srv1.adminDev, srv1.adminKey, srv1.port, srv1.pin, "10.0.41.21", null, "");
                awaitVouch(Collections.singletonList(tw3), bridge, sf, rng, BulkClient.SYSTEM_CLOCK, null);
                final String realCode = "2468";
                final String badCode = "1357";
                final CountDownLatch wait5 = new CountDownLatch(1);
                BulkClient.Handle h5 = new BulkClient.Handle();
                BulkClient.runNewPhoneBulk(Collections.singletonList(tw3.entry), realCode, sf, rng, BulkClient.SYSTEM_CLOCK, h5, new BulkClient.NewPhoneCallbacks() {
                    public String canSave(QrPair.Offer offer) { return null; }
                    public String save(QrPair.Offer offer, String name, String keyHex) { return null; }
                    public void onWaitingApproval(int index, QrBulk.Entry entry) { wait5.countDown(); }
                    public void onEntryDone(int index, QrBulk.Entry entry, String qrResult, String failReason) {}
                    public void onBatchDone(int okCount, int totalCount) {}
                });
                ok(wait5.await(6, TimeUnit.SECONDS), "S5: 新スマホ名乗り完了");
                awaitVouchOk(Collections.singletonList(tw3), badCode, bridge, sf, BulkClient.SYSTEM_CLOCK, 0, 0);
                eq(BulkClient.AUTH_WRONG, tw3.status, "S5: 1回目誤り AUTH_WRONG");
                eq(2, tw3.left, "S5: 残り 2 回");
                awaitVouchOk(Collections.singletonList(tw3), badCode, bridge, sf, BulkClient.SYSTEM_CLOCK, 0, 0);
                eq(BulkClient.AUTH_WRONG, tw3.status, "S5: 2回目誤り AUTH_WRONG");
                eq(1, tw3.left, "S5: 残り 1 回");
                awaitVouchOk(Collections.singletonList(tw3), badCode, bridge, sf, BulkClient.SYSTEM_CLOCK, 0, 0);
                eq(BulkClient.AUTH_EXPIRED, tw3.status, "S5(m2): 3回目誤り（gone）で AUTH_EXPIRED");
                ok(tw3.wrongExhausted, "S5(m2): wrongExhausted フラグ真");
                ok(tw3.msg != null && tw3.msg.contains("番号違い3回"), "S5(m2): 画面文言に『番号違い3回』が出る: " + tw3.msg);
                h5.cancel();

                // 非 admin スマホは NO_ADMIN
                BulkClient.Target tNonAdmin = new BulkClient.Target("pc2", "pc2", "加工PC", srv2.phoneDev, srv2.phoneKey, srv2.port, srv2.pin, "10.0.41.22", null, "");
                awaitVouch(Collections.singletonList(tNonAdmin), null, sf, rng, BulkClient.SYSTEM_CLOCK, null);
                eq(BulkClient.NO_ADMIN, tNonAdmin.status, "S5: 非 admin 電話は NO_ADMIN");
                // PC が vouchadm（admin の印）を出さないスマホは vouch を送らない＝PC の警告（チャットへ飛ぶ物）が 0
                eq("管理者権限なし", tNonAdmin.msg, "S5(N8): 画面の文言");
                // 非 admin スマホの本接続: vouch の印は読めるが vouchadm は読めない（古いスマホは印を知らない＝何も変わらない）
                final CountDownLatch upNa = new CountDownLatch(1);
                Link naLink = new Link(tlsDialer(srv2.port, srv2.pin), creds(srv2.phoneDev, srv2.phoneKey), new Link.Listener() {
                    public void state(Link.State s2) { if (s2 == Link.State.UP) upNa.countDown(); }
                    public void released() {}
                });
                naLink.start();
                try {
                    ok(upNa.await(8, TimeUnit.SECONDS), "S5(N8): 非 admin 電話の本接続 UP");
                    Thread.sleep(250);
                    ok(naLink.vouchOk(), "S5(N8): 非 admin にも vouch の印はある（今までどおり）");
                    ok(!naLink.vouchAdmOk(), "S5(N8): 非 admin に vouchadm の印は無い");
                    Out outNa = wrapOut(naLink);
                    ok(outNa.canVouch() && !outNa.canVouchAdm(), "S5(N8): Out.canVouchAdm は偽（canVouch は真）");
                    Thread.sleep(300);
                    eq(0, srv2.nonAdminWarns.get(), "S5(N8): 対照の前は警告 0 件（一括コピーの試しは vouch を送っていない）");
                    // 対照: 印を無視して vouch を直接送れば PC は今までどおり警告を出す（＝警告の通り道は生きている）。
                    // 出力の行は順に届くので、これが 1 件目なら、上の一括コピーの試し（NO_ADMIN）は警告 0 件だった
                    String ctlCmd = QrBulk.vouchLine(QrBulk.newDev(rng), QrPair.hexToB64(QrPair.newKey(rng)), 60);
                    ok(naLink.send(ctlCmd), "S5(N8): 対照の vouch を送れた");
                    long endW = System.currentTimeMillis() + 5000;
                    while (srv2.nonAdminWarns.get() < 1 && System.currentTimeMillis() < endW) Thread.sleep(50);
                    Thread.sleep(200);
                    eq(1, srv2.nonAdminWarns.get(), "S5(N8): 対照の直送だけが警告 1 件（一括コピーの試しは 0 件）");
                } finally {
                    naLink.stop();
                }

                // sessions 10 + agents claude=3 → claude=1
                activeLink.send("sessions 10");
                activeLink.send("agents");
                ok(ag1.await(5, TimeUnit.SECONDS), "S5: 初回 agents 受信");
                ok(lastExpired.get().contains("claude"), "S5: claude=3 が agentsExpired に入る");
                ok(lastNoLogin.get().contains("gemini"), "S5: gemini=2 が agentsNoLogin に入る");
                srv1.sendState("claude=1");
                Thread.sleep(150);
                activeLink.send("agents");
                ok(ag2.await(5, TimeUnit.SECONDS), "S5: 状態変更後の agents 受信");
                ok(!lastExpired.get().contains("claude"), "S5: claude=1 で agentsExpired 解除");

                eq(connBefore, activeLink.conn(), "全シナリオ通じて本接続の conn は 1 のまま（切断ゼロ）");
            } finally {
                activeLink.stop();
            }
        }

        // ---- Scenario 6 (N1・N2・N3・N4・N6・N7・N9): 再発行フロー・QR 追記・エラー保護・日本語訳・10s締め切り・PC側実TTL境目
        // N6: PC エラー語の日常日本語訳（英語トークンを出さない）
        ok(BulkClient.vouchFailMsg("taken").contains("仮の名前"), "N6: taken 訳");
        ok(BulkClient.vouchFailMsg("full").contains("一杯") && !BulkClient.vouchFailMsg("full").contains("full"), "N6: full 訳");
        ok(BulkClient.vouchFailMsg("off").contains("無効") && !BulkClient.vouchFailMsg("off").contains("off"), "N6: off 訳");
        ok(BulkClient.vouchFailMsg("route").contains("Bluetooth") && !BulkClient.vouchFailMsg("route").contains("TLS"), "N6: route 訳");
        ok(!BulkClient.vouchFailMsg("weird_err").contains("weird_err"), "N6: 未知語も英語を出さない");
        ok(!BulkClient.vouchOkFailMsg("weird_err").contains("weird_err"), "N6: vouchok 未知語も英語を出さない");

        // N3: applyVouchResult の例外耐性（13台超過で encodeNewQr が例外 → errorMsg="QR を作れませんでした"）
        List<BulkClient.Target> overflow = new ArrayList<>();
        for (int i = 0; i < 13; i++) {
            BulkClient.Target ot = new BulkClient.Target("p" + i, "p" + i, "P" + i, "f7", "11", 18777, "22", "10.0.41.20", null, "");
            ot.status = BulkClient.OK;
            ot.entry = new QrBulk.Entry("p" + i, "P" + i, QrBulk.newDev(rng), QrPair.newKey(rng), 18777,
                    "2222222222222222222222222222222222222222222222222222222222222222", "10.0.41.20", null);
            overflow.add(ot);
        }
        BulkClient.VouchUiPlan errPlan = BulkClient.applyVouchResult(Collections.<String>emptyList(), overflow, overflow, true, rng);
        eq("QR を作れませんでした", errPlan.errorMsg, "N3: 例外時も安全文言を返し行き止まりにしない");

        // N4: 作業スレッドで RuntimeException が起きてもクラッシュせず FAIL で完了する
        BulkClient.SocketFactory boomSf = new BulkClient.SocketFactory() {
            public Socket open(String ip, int port, boolean ts) {
                throw new RuntimeException("simulated boom");
            }
        };
        BulkClient.Target tBoom = new BulkClient.Target("pc9", "pc9", "検証PC", "f7",
                "1111111111111111111111111111111111111111111111111111111111111111", 18777,
                "2222222222222222222222222222222222222222222222222222222222222222", "10.0.41.29", null, "");
        awaitVouch(Collections.singletonList(tBoom), null, boomSf, rng, BulkClient.SYSTEM_CLOCK, null);
        eq(BulkClient.FAIL, tBoom.status, "N4: vouchAll の RuntimeException は FAIL へ収束");
        tBoom.vouchDev = "q12345678";
        tBoom.authExpiresAt = 0;
        awaitVouchOk(Collections.singletonList(tBoom), "1234", null, boomSf, BulkClient.SYSTEM_CLOCK, 0, 0);
        eq(BulkClient.FAIL, tBoom.status, "N4: vouchOkAll の RuntimeException は FAIL へ収束");
        final CountDownLatch npBoomLatch = new CountDownLatch(1);
        final AtomicReference<String> npBoomFail = new AtomicReference<>();
        QrBulk.Entry boomEnt = new QrBulk.Entry("pc9", "検証PC", "q12345678", QrPair.newKey(rng), 18777,
                "2222222222222222222222222222222222222222222222222222222222222222", "10.0.41.29", null);
        BulkClient.runNewPhoneBulk(Collections.singletonList(boomEnt), "1234", boomSf, rng, BulkClient.SYSTEM_CLOCK, new BulkClient.Handle(), new BulkClient.NewPhoneCallbacks() {
            public String canSave(QrPair.Offer offer) { return null; }
            public String save(QrPair.Offer offer, String name, String keyHex) { return null; }
            public void onWaitingApproval(int index, QrBulk.Entry entry) {}
            public void onEntryDone(int index, QrBulk.Entry entry, String qrResult, String failReason) { npBoomFail.set(failReason); }
            public void onBatchDone(int okCount, int totalCount) { npBoomLatch.countDown(); }
        });
        ok(npBoomLatch.await(5, TimeUnit.SECONDS), "N4: runNewPhoneBulk の RuntimeException でもバッチ完了");
        eq("内部エラー", npBoomFail.get(), "N4: runNewPhoneBulk の異常は『内部エラー』");

        // N7: 応答を返さず黙り続けるサーバーに対し全体締め切り（deadlineMs=600ms）で確実に打ち切る
        try (final ServerSocket stallSs = new ServerSocket(0)) {
            Thread stallAcceptor = new Thread(new Runnable() {
                public void run() {
                    try (Socket s = stallSs.accept()) {
                        Thread.sleep(5000);
                    } catch (Exception ignored) {}
                }
            }, "stall-srv");
            stallAcceptor.setDaemon(true);
            stallAcceptor.start();
            BulkClient.Target tStall = new BulkClient.Target("pcs", "pcs", "遅延PC", "f7",
                    "1111111111111111111111111111111111111111111111111111111111111111", stallSs.getLocalPort(),
                    "2222222222222222222222222222222222222222222222222222222222222222", "10.0.41.30", null, "");
            long t0 = System.nanoTime();
            awaitVouch(Collections.singletonList(tStall), null, sf, rng, BulkClient.SYSTEM_CLOCK, QrBulk.MAX_TTL, 600L, null);
            long elapsedMs = (System.nanoTime() - t0) / 1_000_000L;
            eq(BulkClient.PENDING, tStall.status, "N7: 全体締め切り超過で PENDING へ収束");
            ok(elapsedMs < 3500L, "N7: 600ms 締め切りで長く固まらない (" + elapsedMs + "ms)");
        }

        // N1・N2・N9: 専用偽サーバー 2 台で N1（AUTH_OK 維持再発行）・N2（保留再発行 QR 末尾追加＋最短期限）・PC 側実 TTL 境目を検証
        try (FakeSrv srvA = new FakeSrv(pcrDir, pyBin, "claude=1,codex=1,gemini=1,agy=1");
             FakeSrv srvB = new FakeSrv(pcrDir, pyBin, "claude=1,codex=1,gemini=1,agy=1")) {
            FakeClock clk6 = new FakeClock(2_000_000L);
            int deadPort6 = unusedClosedPort();
            BulkClient.Target ta = new BulkClient.Target("pca", "pca", "PC-A", srvA.adminDev, srvA.adminKey, srvA.port, srvA.pin, "10.0.41.41", null, "");
            BulkClient.Target tbOff = new BulkClient.Target("pcb", "pcb", "PC-B", srvB.adminDev, srvB.adminKey, deadPort6, srvB.pin, "10.0.41.42", null, "");
            List<BulkClient.Target> all6 = new ArrayList<>(Arrays.asList(ta, tbOff));

            // N2: 初回 ta=OK (t=2_000_000), tb=PENDING → QR 1枚 (pca)
            awaitVouch(all6, null, sf, rng, clk6, null);
            BulkClient.VouchUiPlan p1 = BulkClient.applyVouchResult(Collections.<String>emptyList(), all6, all6, true, rng);
            eq(1, p1.chunks.size(), "N2: 初回 QR 1枚");
            eq(2_000_000L + BulkClient.QR_TTL_MS, p1.qrExpiresAt, "N2: 初回 qrExpiresAt");

            // 15 秒後に PC-B を起こして保留分だけ再発行 → 前の QR ページ（PC-A）を残して後ろに PC-B を足す！
            clk6.advance(15_000L);
            BulkClient.Target tbUp = new BulkClient.Target("pcb", "pcb", "PC-B", srvB.adminDev, srvB.adminKey, srvB.port, srvB.pin, "10.0.41.42", null, "");
            tbUp.status = BulkClient.PENDING;
            all6.set(1, tbUp);
            List<BulkClient.Target> pend6 = BulkClient.selectRetryPending(all6);
            eq(1, pend6.size(), "N2: 保留抽出は PC-B のみ");
            awaitVouch(pend6, null, sf, rng, clk6, null);
            BulkClient.VouchUiPlan p2 = BulkClient.applyVouchResult(p1.chunks, all6, pend6, false, rng);
            eq(2, p2.chunks.size(), "N2: 保留再発行で前のページ（PC-A）を残し後ろに PC-B を足す（計2ページ）");
            eq(1, p2.initialPageIdx, "N2: 追加直後の表示ページは新しく足した末尾（index 1）");
            eq("pca", QrBulk.parse(p2.chunks.get(0)).entries.get(0).host, "N2: 1ページ目は PC-A のまま残る");
            eq("pcb", QrBulk.parse(p2.chunks.get(1)).entries.get(0).host, "N2: 2ページ目は新しく招待した PC-B");
            eq(2_000_000L + BulkClient.QR_TTL_MS, p2.qrExpiresAt, "N2: qrExpiresAt は entry が残る全 Target のうち一番早い PC-A の時刻");
            eq(2_015_000L + BulkClient.AUTH_TTL_MS, p2.authExpiresAt, "N2: authExpiresAt は一番遅い PC-B の時刻");

            // N2 部分失効: PC-A だけ 120 秒超過した時点で expireQr → PC-A の entry は消え、PC-B の entry は残る
            clk6.advance(106_000L); // t = 2_121_000 (PC-A は 121s 経過、PC-B は 106s 経過)
            ok(BulkClient.expireQr(all6, clk6.monoMs()), "N2: 121s 時点で PC-A だけ QR 失効");
            eq(null, ta.entry, "N2: PC-A の entry は消去");
            ok(tbUp.entry != null, "N2: PC-B の entry はまだ有効");
            eq(2_015_000L + BulkClient.QR_TTL_MS, BulkClient.earliestQrExpiry(all6), "N2: 残り最短期限は PC-B へ移る");

            // N1: PC-A を許可済み（AUTH_OK）、PC-B を期限切れ（AUTH_EXPIRED）にした状態で「QR を再発行」
            ta.status = BulkClient.AUTH_OK;
            ta.msg = "許可済み ✓";
            ta.wipeAll();
            tbUp.status = BulkClient.AUTH_EXPIRED;
            tbUp.wipeAll();
            List<BulkClient.Target> reissueN1 = BulkClient.selectReissueTargets(all6);
            eq(1, reissueN1.size(), "N1: 再発行対象は AUTH_OK の PC-A を除いた PC-B のみ");
            eq("pcb", reissueN1.get(0).id, "N1: PC-A には再招待を送らない");
            awaitVouch(reissueN1, null, sf, rng, BulkClient.SYSTEM_CLOCK, null);
            BulkClient.VouchUiPlan pN1 = BulkClient.applyVouchResult(p2.chunks, all6, reissueN1, true, rng);
            eq(1, pN1.chunks.size(), "N1: 再発行 QR には未完了の PC-B だけが入る");
            eq("pcb", QrBulk.parse(pN1.chunks.get(0)).entries.get(0).host, "N1: 再発行 QR の中身は PC-B");
            eq(BulkClient.AUTH_OK, ta.status, "N1: PC-A は AUTH_OK のまま維持");
            final String codeN1 = QrPair.code(rng);
            final CountDownLatch wN1 = new CountDownLatch(1), dN1 = new CountDownLatch(1);
            BulkClient.runNewPhoneBulk(QrBulk.parse(pN1.chunks.get(0)).entries, codeN1, sf, rng, BulkClient.SYSTEM_CLOCK, new BulkClient.Handle(), new BulkClient.NewPhoneCallbacks() {
                public String canSave(QrPair.Offer offer) { return null; }
                public String save(QrPair.Offer offer, String name, String keyHex) { return null; }
                public void onWaitingApproval(int index, QrBulk.Entry entry) { wN1.countDown(); }
                public void onEntryDone(int index, QrBulk.Entry entry, String qrResult, String failReason) {}
                public void onBatchDone(int okCount, int totalCount) { dN1.countDown(); }
            });
            ok(wN1.await(6, TimeUnit.SECONDS), "N1: 新スマホが PC-B に名乗り");
            awaitVouchOk(BulkClient.selectVouchOkTargets(all6, BulkClient.SYSTEM_CLOCK.monoMs()), codeN1, null, sf, BulkClient.SYSTEM_CLOCK, 3, 150);
            eq(BulkClient.AUTH_OK, ta.status, "N1: PC-A は AUTH_OK");
            eq(BulkClient.AUTH_OK, tbUp.status, "N1: PC-B も AUTH_OK になり全 PC 完了へ到達");
            ok(dN1.await(6, TimeUnit.SECONDS), "N1: 新スマホ側も完了");

            // N9: PC 側（dev_fake_server.py）の実時計での TTL 境目検証（ttl=2s で名乗り済み→TTL超過後も vouchok 成功 / ttl=1s 未名乗り→PC側が gone で拒否）
            BulkClient.Target tPcKeep = new BulkClient.Target("pca", "pca", "PC-A", srvA.adminDev, srvA.adminKey, srvA.port, srvA.pin, "10.0.41.41", null, "");
            awaitVouch(Collections.singletonList(tPcKeep), null, sf, rng, BulkClient.SYSTEM_CLOCK, 2, BulkClient.DEFAULT_DEADLINE_MS, null);
            eq(BulkClient.OK, tPcKeep.status, "N9(PC実時計): ttl=2s で vouch OK");
            final String codeTtl = QrPair.code(rng);
            final CountDownLatch wTtl = new CountDownLatch(1), dTtl = new CountDownLatch(1);
            BulkClient.runNewPhoneBulk(Collections.singletonList(tPcKeep.entry), codeTtl, sf, rng, BulkClient.SYSTEM_CLOCK, new BulkClient.Handle(), new BulkClient.NewPhoneCallbacks() {
                public String canSave(QrPair.Offer offer) { return null; }
                public String save(QrPair.Offer offer, String name, String keyHex) { return null; }
                public void onWaitingApproval(int index, QrBulk.Entry entry) { wTtl.countDown(); }
                public void onEntryDone(int index, QrBulk.Entry entry, String qrResult, String failReason) {}
                public void onBatchDone(int okCount, int totalCount) { dTtl.countDown(); }
            });
            ok(wTtl.await(6, TimeUnit.SECONDS), "N9(PC実時計): ttl=2s 以内に名乗り完了");
            Thread.sleep(2300); // PC 側の初回 TTL(2s) を実時間で超過！
            tPcKeep.wipeQrSecret(); // スマホ側も QR/仮鍵を消去
            awaitVouchOk(Collections.singletonList(tPcKeep), codeTtl, null, sf, BulkClient.SYSTEM_CLOCK, 2, 150);
            eq(BulkClient.AUTH_OK, tPcKeep.status, "N9(PC実時計): 初回 TTL 超過後でも名乗り済みなら PC 側は vouchok を通す");
            ok(dTtl.await(6, TimeUnit.SECONDS), "N9(PC実時計): 新スマホ側も登録完了");

            BulkClient.Target tPcExp = new BulkClient.Target("pca", "pca", "PC-A", srvA.adminDev, srvA.adminKey, srvA.port, srvA.pin, "10.0.41.41", null, "");
            awaitVouch(Collections.singletonList(tPcExp), null, sf, rng, BulkClient.SYSTEM_CLOCK, 1, BulkClient.DEFAULT_DEADLINE_MS, null);
            eq(BulkClient.OK, tPcExp.status, "N9(PC実時計): ttl=1s で vouch OK");
            Thread.sleep(1400); // 名乗らずに PC 側 TTL(1s) を実時間で超過！
            awaitVouchOk(Collections.singletonList(tPcExp), "9999", null, sf, BulkClient.SYSTEM_CLOCK, 0, 0);
            eq(BulkClient.AUTH_EXPIRED, tPcExp.status, "N9(PC実時計): 未名乗りで PC 側 TTL 超過すると PC が gone を返し AUTH_EXPIRED");
        }
        System.out.println("BulkIntegrationTest ok（" + n + "）");
    }
}
