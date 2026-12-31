package io.github.kobaaiapps.waai.core;

import java.io.BufferedReader;
import java.io.Closeable;
import java.io.IOException;
import java.io.InputStreamReader;
import java.io.OutputStreamWriter;
import java.io.Writer;
import java.net.Socket;
import java.net.SocketTimeoutException;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.security.SecureRandom;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.HashSet;
import java.util.List;
import java.util.Set;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.atomic.AtomicInteger;

import javax.net.ssl.SSLSocket;

/**
 * 複数 PC への一括コピー（vouch / vouchok）および新スマホ側の一括取り込み（KRB1）の純 Java エンジン。
 * Android に依存せず、RemoteService / RemoteActivity と結合試験（dev_fake_server.py）の両方から本番コードを直接呼ぶ。
 */
public final class BulkClient {
    private BulkClient() {}

    // 状態定数（I3: PENDING＝オフライン等の再発行対象 と WAIT_CLAIM＝招待済み・名乗り待ち を明確に分離）
    public static final int INVITING = 0;
    public static final int OK = 1;
    public static final int PENDING = 2;
    public static final int WAIT_CLAIM = 3;
    public static final int NO_ADMIN = 4;
    public static final int UNSUPPORTED = 5;
    public static final int FAIL = 6;
    public static final int AUTH_OK = 7;
    public static final int AUTH_WRONG = 8;
    public static final int AUTH_EXPIRED = 9;

    public static final long QR_TTL_MS = QrBulk.MAX_TTL * 1000L;         // 120 秒（QR と仮鍵の有効期限）
    public static final long AUTH_TTL_MS = QrBulk.MAX_TTL * 2000L;       // 240 秒（名乗り待ち120秒＋番号入力待ち120秒）
    public static final long DEFAULT_DEADLINE_MS = 10_000L;              // N7: 1 接続あたりの全体締め切り（10 秒）
    public static final int DEFAULT_WAIT_RETRIES = 3;
    public static final long DEFAULT_WAIT_RETRY_MS = 1500L;

    /** 時刻源（wallMs＝署名用の壁時計、monoMs＝120s/240s・全体締め切り測定用の単調時計）。 */
    public interface Clock {
        long wallMs();

        long monoMs();
    }

    public static final Clock SYSTEM_CLOCK = new Clock() {
        public long wallMs() {
            return System.currentTimeMillis();
        }

        public long monoMs() {
            return System.nanoTime() / 1_000_000L;
        }
    };

    /** TCP ソケット生成（Android は RemoteService.qrSocket、試験は 127.0.0.1 等）。 */
    public interface SocketFactory {
        Socket open(String ip, int port, boolean ts) throws IOException;
    }

    /**
     * 今つないでいる PC の本接続（Out.vouch + Link.Listener）をそのまま使うための橋（I1・N5）。
     * 同じ端末名で別接続を張ると PC 側の _kick が今の接続（画面共有等）を切ってしまうため、
     * Wi-Fi または USB の本接続（TLS）が UP の PC には本接続を使い、Bluetooth 接続中のみ保留にする。
     */
    public interface ActiveBridge {
        /** 対象 t が現在接続中（または選択中）の PC か。 */
        boolean isCurrentPc(Target t);

        /** 対象 t が現在 Bluetooth 接続中か → 保留（PENDING）にする（N5: USB は本接続で送る）。 */
        boolean isBtActive(Target t);

        /** 現在 Wi-Fi または USB の本接続（TLS）が UP か。 */
        boolean isActiveTlsUp(Target t);

        /** 本接続のサーバーが caps に vouch を持っているか（Out.canVouch）。 */
        boolean activeCanVouch(Target t);

        /** 本接続のサーバーがこのスマホを admin と言っているか（Out.canVouchAdm・caps に vouchadm）。無ければ vouch を送らない。 */
        boolean activeIsAdmin(Target t);

        /** 本接続から分かっている最新の PC ホスト名（不明なら null）。 */
        String learnedHost(Target t);

        /** 本接続から分かっている最新の住所一覧（不明なら null）。 */
        List<Addrs.Cand> liveAddrs(Target t);

        /** 本接続経由（Out.vouch）で vouch を送り、vouched 応答の語を待つ。切断・タイムアウト時は null。 */
        String sendVouchAndAwait(Target t, String cmd, String newDev, Handle handle, long timeoutMs);

        /** 本接続経由（Out.vouch）で vouchok を送り、vouchoked 応答を待つ。切断・タイムアウト時は null。 */
        QrBulk.VouchOkReply sendVouchOkAndAwait(Target t, String cmd, String newDev, Handle handle, long timeoutMs);
    }

    /** 途中経過と完了の通知先（ワーカースレッドから呼ばれる。Android 側は主のスレッドへ回す）。 */
    public interface Callback {
        default void progress(Target target) {}

        void done(List<Target> results);
    }

    /** 1 台分の対象 PC と状態。 */
    public static final class Target {
        public final String id, host, label, dev, key, pin, pc, ts, addrs;
        public final int port;
        public volatile int status;
        public volatile String msg;
        public volatile int left = -1;
        public volatile String vouchDev;       // I2: 仮の名（240秒まで保持し vouchok に使う）
        public volatile QrBulk.Entry entry;    // I2: QR 用の仮鍵等（120秒経過で破棄）
        public volatile long qrExpiresAt;      // I2: 最初の vouch 開始時刻 + 120s
        public volatile long authExpiresAt;    // I2: 最初の vouch 開始時刻 + 240s
        public volatile boolean wrongExhausted; // m2: 3回目の番号違いで破棄されたか

        public Target(String id, String host, String label, String dev, String key, int port, String pin, String pc, String ts, String addrs) {
            this.id = id;
            this.host = host;
            this.label = label;
            this.dev = dev;
            this.key = key;
            this.port = port;
            this.pin = pin;
            this.pc = pc;
            this.ts = ts;
            this.addrs = addrs;
        }

        /** I2: 120 秒経過時に QR と仮鍵だけを消し、仮の名（vouchDev）は 240 秒まで残す。 */
        public void wipeQrSecret() {
            entry = null;
            qrExpiresAt = 0;
        }

        /** 終了・240 秒経過・画面離脱時に一時情報を全消去する。 */
        public void wipeAll() {
            entry = null;
            vouchDev = null;
            qrExpiresAt = 0;
            authExpiresAt = 0;
        }
    }

    /** 進行中の一括処理をキャンセルするハンドル。 */
    public static final class Handle {
        private volatile boolean cancelled;
        private final List<Socket> sockets = Collections.synchronizedList(new ArrayList<Socket>());

        public void add(Socket s) {
            if (s == null) return;
            if (cancelled) {
                closeQuiet(s);
                return;
            }
            sockets.add(s);
        }

        public void remove(Socket s) {
            sockets.remove(s);
        }

        public boolean isCancelled() {
            return cancelled;
        }

        public void cancel() {
            cancelled = true;
            final List<Socket> snap;
            synchronized (sockets) {
                snap = new ArrayList<>(sockets);
                sockets.clear();
            }
            if (!snap.isEmpty()) {
                Thread t = new Thread(new Runnable() {
                    public void run() {
                        for (Socket s : snap) closeQuiet(s);
                    }
                }, "bulk-cancel");
                t.setDaemon(true);
                t.start();
            }
        }
    }

    /**
     * m3: 登録済み全 PC（main + pcList）を衝突なく一括対象リストへ組む。
     * main のホスト名が未学習でも必ず seen に登録し、他 PC のホスト名とも衝突しないフォールバックを選ぶ。
     */
    public static List<Target> buildTargets(PcStore.Main main, int mainPort, List<PcStore.Pc> pcs) {
        List<Target> out = new ArrayList<>();
        Set<String> pcHosts = new HashSet<>();
        if (pcs != null) {
            for (PcStore.Pc p : pcs) pcHosts.add(QrBulk.safeHost(p.id));
        }
        Set<String> seen = new HashSet<>();
        if (main != null && main.has()) {
            String host;
            if (main.host != null && !main.host.isEmpty()) {
                host = QrBulk.safeHost(main.host);
            } else {
                String fallback = QrBulk.safeHost(PcStore.mainHost());
                if (pcHosts.contains(fallback)) {
                    fallback = "pc1";
                    for (int idx = 1; idx <= 99; idx++) {
                        String cand = "pc" + idx;
                        if (!pcHosts.contains(cand)) {
                            fallback = cand;
                            break;
                        }
                    }
                }
                host = fallback;
            }
            String label = PcStore.validLabel(main.label) ? main.label : PcStore.label(null);
            if (!PcStore.validLabel(label)) label = PcStore.defaultLabel(host);
            seen.add(host);
            out.add(new Target(PcStore.MAIN, host, label, main.dev, main.key, mainPort, main.pin, main.pc, main.ts, main.addrs));
        }
        if (pcs != null) {
            for (PcStore.Pc p : pcs) {
                String host = QrBulk.safeHost(p.id);
                if (!seen.add(host)) continue;
                out.add(new Target(p.id, host, p.label, p.dev, p.key, p.port, p.pin, p.pc, p.ts, p.addrs));
            }
        }
        return out;
    }

    /** I3: 保留分の再発行対象（PENDING のみ）を抽出する。WAIT_CLAIM や OK や AUTH_OK は絶対に含めない。 */
    public static List<Target> selectRetryPending(List<Target> all) {
        List<Target> out = new ArrayList<>();
        if (all == null) return out;
        for (Target t : all) {
            if (t.status == PENDING) out.add(t);
        }
        return out;
    }

    /** N1: 「QR を再発行」の対象（AUTH_OK 以外の未完了 PC のみ）を抽出する。許可済み PC はそのまま残す。 */
    public static List<Target> selectReissueTargets(List<Target> all) {
        List<Target> out = new ArrayList<>();
        if (all == null) return out;
        for (Target t : all) {
            if (t.status != AUTH_OK) out.add(t);
        }
        return out;
    }

    /** I3: 今回新しく招待に成功した対象だけから KRB1 QR 文字列リストを作る。 */
    public static List<String> encodeNewQr(List<Target> justInvited, SecureRandom rng) {
        List<QrBulk.Entry> entries = new ArrayList<>();
        if (justInvited != null) {
            for (Target t : justInvited) {
                if (t.status == OK && t.entry != null) entries.add(t.entry);
            }
        }
        return QrBulk.encode(entries, rng);
    }

    /**
     * N2・N3・N9: bulkOnVouchResult の純 Java 画面状態計算結果。
     * replaceExistingQr=false（保留分を再発行）のときは既存 QR ページを消さず後ろへ追加し、
     * qrExpiresAt は entry が残る全 Target の中で一番早い時刻を返す。
     */
    public static final class VouchUiPlan {
        public final List<String> chunks;
        public final int addedCount;
        public final int initialPageIdx;
        public final long qrExpiresAt;
        public final long authExpiresAt;
        public final boolean hasPending;
        public final boolean allNoAdmin;
        public final String errorMsg;

        VouchUiPlan(List<String> chunks, int addedCount, int initialPageIdx, long qrExpiresAt, long authExpiresAt,
                    boolean hasPending, boolean allNoAdmin, String errorMsg) {
            this.chunks = Collections.unmodifiableList(chunks);
            this.addedCount = addedCount;
            this.initialPageIdx = initialPageIdx;
            this.qrExpiresAt = qrExpiresAt;
            this.authExpiresAt = authExpiresAt;
            this.hasPending = hasPending;
            this.allNoAdmin = allNoAdmin;
            this.errorMsg = errorMsg;
        }
    }

    /** N2・N3・N9: 招待完了後の QR ページ構成・有効期限・エラー状態を決定する。 */
    public static VouchUiPlan applyVouchResult(List<String> existingChunks, List<Target> allTargets,
                                               List<Target> justInvited, boolean replaceExistingQr, SecureRandom rng) {
        boolean hasPending = !selectRetryPending(allTargets).isEmpty();
        boolean allNoAdmin = allTargets != null && !allTargets.isEmpty();
        if (allTargets != null) {
            for (Target t : allTargets) {
                if (t.status != NO_ADMIN) {
                    allNoAdmin = false;
                    break;
                }
            }
        }
        long qrExp = earliestQrExpiry(allTargets);
        long authExp = latestAuthExpiry(allTargets);
        List<String> base = (!replaceExistingQr && existingChunks != null)
                ? new ArrayList<>(existingChunks) : new ArrayList<String>();

        List<String> added;
        try {
            added = encodeNewQr(justInvited, rng);
        } catch (RuntimeException e) {
            // N3: どんな例外でも行き止まりにせず安全な文言で返す
            return new VouchUiPlan(base, 0, 0, qrExp, authExp, hasPending, allNoAdmin, Msg.t("bulk.qr_fail"));
        }
        if (added.isEmpty()) {
            return new VouchUiPlan(base, 0, 0, qrExp, authExp, hasPending, allNoAdmin, null);
        }
        int startIdx = replaceExistingQr ? 0 : base.size();
        base.addAll(added);
        return new VouchUiPlan(base, added.size(), startIdx, qrExp, authExp, hasPending, allNoAdmin, null);
    }

    /** N2: entry（未失効 QR 秘密）が残っている全 Target の中で最も早い qrExpiresAt を返す（無ければ 0）。 */
    public static long earliestQrExpiry(List<Target> allTargets) {
        long min = 0;
        if (allTargets == null) return 0;
        for (Target t : allTargets) {
            if (t.entry != null && t.qrExpiresAt > 0) {
                if (min == 0 || t.qrExpiresAt < min) min = t.qrExpiresAt;
            }
        }
        return min;
    }

    /** I2: vouchDev が残っている全 Target の中で最も遅い authExpiresAt を返す（無ければ 0）。 */
    public static long latestAuthExpiry(List<Target> allTargets) {
        long max = 0;
        if (allTargets == null) return 0;
        for (Target t : allTargets) {
            if (t.vouchDev != null && t.authExpiresAt > max) max = t.authExpiresAt;
        }
        return max;
    }

    /** I2: 120 秒を過ぎた対象の QR 秘密情報（仮鍵）だけを破棄し、仮の名（vouchDev）は残す。 */
    public static boolean expireQr(List<Target> all, long nowMonoMs) {
        boolean changed = false;
        if (all == null) return false;
        for (Target t : all) {
            if (t.entry != null && t.qrExpiresAt > 0 && nowMonoMs >= t.qrExpiresAt) {
                t.wipeQrSecret();
                changed = true;
            }
        }
        return changed;
    }

    /** I2: 240 秒を過ぎた対象の仮の名（vouchDev）も破棄し、未完了なら期限切れへ移す。 */
    public static boolean expireAuth(List<Target> all, long nowMonoMs) {
        boolean changed = false;
        if (all == null) return false;
        for (Target t : all) {
            if (t.vouchDev != null && t.authExpiresAt > 0 && nowMonoMs >= t.authExpiresAt) {
                t.wipeAll();
                if (t.status == OK || t.status == WAIT_CLAIM || t.status == AUTH_WRONG) {
                    t.status = AUTH_EXPIRED;
                    t.msg = Msg.t("bulk.expired");
                }
                changed = true;
            }
        }
        return changed;
    }

    /** 番号送信の対象となる PC（有効な vouchDev を持ち未承認・未期限切れのもの）を抽出する。 */
    public static List<Target> selectVouchOkTargets(List<Target> all, long nowMonoMs) {
        List<Target> out = new ArrayList<>();
        if (all == null) return out;
        for (Target t : all) {
            if (t.vouchDev != null
                    && (t.authExpiresAt <= 0 || nowMonoMs < t.authExpiresAt)
                    && (t.status == OK || t.status == WAIT_CLAIM || t.status == AUTH_WRONG)) {
                out.add(t);
            }
        }
        return out;
    }

    /** 失敗の字が「保留」（あとで再試行できる物）か。言葉を替えても同じに判る（表の bulk.hold が頭）。 */
    public static boolean isHold(String m) {
        return m != null && m.startsWith(Msg.t("bulk.hold"));
    }

    /** N6: PC の vouched エラー語を日常の日本語へ訳す（英語トークンをそのまま画面に出さない）。 */
    public static String vouchFailMsg(String word) {
        if ("taken".equals(word)) return Msg.t("bulk.taken");
        if ("full".equals(word)) return Msg.t("bulk.full");
        if ("off".equals(word)) return Msg.t("bulk.off");
        if ("route".equals(word)) return Msg.t("bulk.hold_route");
        if ("noadmin".equals(word) || "notadmin".equals(word) || "admin".equals(word)
                || "denied".equals(word) || "forbidden".equals(word)) return Msg.t("bulk.noadmin");
        return Msg.t("bulk.invite_fail");
    }

    /** N6: PC の vouchoked エラー語を日常の日本語へ訳す。 */
    public static String vouchOkFailMsg(String word) {
        if ("route".equals(word)) return Msg.t("bulk.ok_route");
        if ("off".equals(word)) return Msg.t("bulk.off");
        if ("noadmin".equals(word) || "notadmin".equals(word) || "admin".equals(word)
                || "denied".equals(word)) return Msg.t("bulk.noadmin");
        return Msg.t("bulk.confirm_fail");
    }

    /** 同期または非同期に全対象へ vouch を送る（規定 ttl=120s・全体締め切り 10s）。 */
    public static Handle vouchAll(final List<Target> targets, final ActiveBridge active, final SocketFactory sf,
                                  final SecureRandom rng, final Clock clock, final Callback cb) {
        return vouchAll(targets, active, sf, rng, clock, QrBulk.MAX_TTL, DEFAULT_DEADLINE_MS, cb);
    }

    /** ttlSec・全体締め切り（ms）を指定して vouch を送る（N7・N9 試験用オーバーロード）。 */
    public static Handle vouchAll(final List<Target> targets, final ActiveBridge active, final SocketFactory sf,
                                  final SecureRandom rng, final Clock clock, final int ttlSec,
                                  final long deadlineMs, final Callback cb) {
        final Handle handle = new Handle();
        final List<Target> list = targets == null ? Collections.<Target>emptyList() : new ArrayList<>(targets);
        if (list.isEmpty()) {
            if (cb != null) cb.done(list);
            return handle;
        }
        final int useTtl = (ttlSec >= 1 && ttlSec <= QrBulk.MAX_TTL) ? ttlSec : QrBulk.MAX_TTL;
        final long qrDurMs = useTtl * 1000L;
        final long authDurMs = qrDurMs + QR_TTL_MS;
        // I2: 最初の vouch を送る直前の時刻を基準にする（全 PC 完了後ではない）
        final long startedAt = clock.monoMs();
        for (Target t : list) {
            t.status = INVITING;
            t.msg = Msg.t("term.connecting");
            t.left = -1;
            t.wrongExhausted = false;
            t.wipeAll();
            t.qrExpiresAt = startedAt + qrDurMs;
            t.authExpiresAt = startedAt + authDurMs;
        }
        final CountDownLatch latch = new CountDownLatch(list.size());
        for (final Target t : list) {
            Thread w = new Thread(new Runnable() {
                public void run() {
                    try {
                        runSingleVouch(t, active, sf, rng, clock, handle, useTtl, deadlineMs);
                    } catch (RuntimeException e) {
                        // N4: 作業スレッドの予期しない例外でアプリを落とさない
                        if (!handle.isCancelled()) {
                            t.status = FAIL;
                            t.msg = Msg.t("bulk.internal");
                        }
                    } finally {
                        if (!handle.isCancelled() && cb != null) cb.progress(t);
                        latch.countDown();
                    }
                }
            }, "bulk-vouch");
            w.setDaemon(true);
            w.start();
        }
        Thread wait = new Thread(new Runnable() {
            public void run() {
                try {
                    latch.await();
                } catch (InterruptedException e) {
                    Thread.currentThread().interrupt();
                }
                if (!handle.isCancelled() && cb != null) cb.done(list);
            }
        }, "bulk-vouch-wait");
        wait.setDaemon(true);
        wait.start();
        return handle;
    }

    /** 招待済み PC へ確認4桁を送り許可を完了する（規定全体締め切り 10s）。 */
    public static Handle vouchOkAll(final List<Target> targets, final String code4, final ActiveBridge active,
                                    final SocketFactory sf, final Clock clock, final int maxWaitRetries,
                                    final long waitRetryMs, final Callback cb) {
        return vouchOkAll(targets, code4, active, sf, clock, maxWaitRetries, waitRetryMs, DEFAULT_DEADLINE_MS, cb);
    }

    /** 全体締め切り（ms）を指定して vouchok を送る（N7・N9）。 */
    public static Handle vouchOkAll(final List<Target> targets, final String code4, final ActiveBridge active,
                                    final SocketFactory sf, final Clock clock, final int maxWaitRetries,
                                    final long waitRetryMs, final long deadlineMs, final Callback cb) {
        final Handle handle = new Handle();
        final List<Target> list = targets == null ? Collections.<Target>emptyList() : new ArrayList<>(targets);
        if (list.isEmpty()) {
            if (cb != null) cb.done(list);
            return handle;
        }
        final CountDownLatch latch = new CountDownLatch(list.size());
        for (final Target t : list) {
            Thread w = new Thread(new Runnable() {
                public void run() {
                    try {
                        runSingleVouchOk(t, code4, active, sf, clock, handle, maxWaitRetries, waitRetryMs, deadlineMs, cb);
                    } catch (RuntimeException e) {
                        // N4: 作業スレッドの予期しない例外でアプリを落とさない
                        if (!handle.isCancelled()) {
                            t.status = FAIL;
                            t.msg = Msg.t("bulk.internal");
                        }
                    } finally {
                        if (!handle.isCancelled() && cb != null) cb.progress(t);
                        latch.countDown();
                    }
                }
            }, "bulk-vouchok");
            w.setDaemon(true);
            w.start();
        }
        Thread wait = new Thread(new Runnable() {
            public void run() {
                try {
                    latch.await();
                } catch (InterruptedException e) {
                    Thread.currentThread().interrupt();
                }
                if (!handle.isCancelled() && cb != null) cb.done(list);
            }
        }, "bulk-vouchok-wait");
        wait.setDaemon(true);
        wait.start();
        return handle;
    }

    private static void runSingleVouch(Target t, ActiveBridge active, SocketFactory sf, SecureRandom rng,
                                       Clock clock, Handle handle, int ttlSec, long deadlineMs) {
        if (handle.isCancelled()) return;
        byte[] keyBytes = Proto.unhex(t.key);
        if (keyBytes == null || !Proto.validName(t.dev) || Proto.unhex(t.pin) == null) {
            t.status = FAIL;
            t.msg = Msg.t("bulk.badauth");
            return;
        }
        // I1・N5: 現在接続中の PC は Wi-Fi・USB とも本接続で送り、Bluetooth だけ保留にする
        if (active != null && active.isCurrentPc(t)) {
            if (active.isBtActive(t)) {
                t.status = PENDING;
                t.msg = Msg.t("bulk.hold_bt");
                return;
            }
            if (active.isActiveTlsUp(t)) {
                runVouchOnActiveLink(t, active, rng, handle, ttlSec, deadlineMs);
                return;
            }
        }
        final long deadline = clock.monoMs() + Math.max(500L, deadlineMs);
        VouchSess sess = null;
        try {
            sess = openVouchSession(t, keyBytes, sf, clock, handle, true, deadline);
            if (sess == null || handle.isCancelled()) return;
            if (!sess.hasVouch) {
                t.status = UNSUPPORTED;
                t.msg = Msg.t("bulk.unsupported");
                return;
            }
            if (!sess.hasVouchAdm) {   // PC が admin と言っていないスマホは vouch を送らない（送ると PC が Slack へ警告を出す）
                t.status = NO_ADMIN;
                t.msg = vouchFailMsg("noadmin");
                return;
            }
            String qrPc = pickBulkAddr(t.pc, t.addrs, sess.addrs, false);
            String qrTs = pickBulkAddr(t.ts, t.addrs, sess.addrs, true);
            if (qrPc == null && qrTs == null) {
                t.status = FAIL;
                t.msg = Msg.t("bulk.noaddr");
                return;
            }
            String newDev = QrBulk.newDev(rng);
            String tempKey = QrPair.newKey(rng);
            String cmd = QrBulk.vouchLine(newDev, QrPair.hexToB64(tempKey), ttlSec);
            sess.writeLine(Proto.line(keyBytes, sess.nonce, t.dev, sess.nextSeq(), clock.wallMs(), cmd));
            while (!handle.isCancelled()) {
                String line = sess.readLineBefore(clock, deadline);
                if (line == null) {
                    t.status = PENDING;
                    t.msg = Msg.t("bulk.hold_cut");
                    return;
                }
                if (line.equals("ng key")) {
                    t.status = FAIL;
                    t.msg = Msg.t("bulk.keymismatch");
                    return;
                }
                if (line.equals("ng time")) {
                    t.status = FAIL;
                    t.msg = Msg.t("bulk.clock");
                    return;
                }
                if (line.startsWith("ng")) {
                    t.status = FAIL;
                    t.msg = Msg.t("bulk.refused");
                    return;
                }
                String body = verifyServerLine(line, keyBytes, sess.nonce);
                if (body == null) {
                    t.status = FAIL;
                    t.msg = Msg.t("bulk.sig");
                    return;
                }
                if (body.startsWith("addrs ")) {
                    sess.addrs = Addrs.parse(body);
                    qrPc = pickBulkAddr(t.pc, t.addrs, sess.addrs, false);
                    qrTs = pickBulkAddr(t.ts, t.addrs, sess.addrs, true);
                } else if (body.startsWith("host ")) {
                    String[] hp = body.split(" ");
                    if (hp.length >= 2 && PcStore.HOST.matcher(hp[1]).matches() && !PcStore.MAIN.equals(hp[1])) {
                        sess.learnedHost = hp[1];
                    }
                } else if (body.startsWith("vouched ")) {
                    QrBulk.VouchReply vr = QrBulk.parseVouched(body);
                    if (vr == null || !newDev.equals(vr.dev)) continue;
                    applyVouchedReply(t, vr.word, sess.learnedHost, newDev, tempKey, qrPc, qrTs);
                    return;
                }
            }
        } catch (SocketTimeoutException e) {
            if (!handle.isCancelled()) {
                t.status = PENDING;
                t.msg = Msg.t("bulk.hold_timeout");
            }
        } catch (IOException e) {
            if (!handle.isCancelled()) {
                t.status = Tls.isPinMismatch(e) ? FAIL : PENDING;
                t.msg = Tls.isPinMismatch(e) ? Msg.t("bulk.pin") : Msg.t("bulk.hold_offline");
            }
        } finally {
            if (sess != null) sess.close(handle);
        }
    }

    private static void runVouchOnActiveLink(Target t, ActiveBridge active, SecureRandom rng, Handle handle,
                                             int ttlSec, long deadlineMs) {
        if (!active.activeCanVouch(t)) {
            t.status = UNSUPPORTED;
            t.msg = Msg.t("bulk.unsupported");
            return;
        }
        if (!active.activeIsAdmin(t)) {   // 本接続の PC が admin と言っていないスマホは vouch を送らない
            t.status = NO_ADMIN;
            t.msg = vouchFailMsg("noadmin");
            return;
        }
        List<Addrs.Cand> live = active.liveAddrs(t);
        String qrPc = pickBulkAddr(t.pc, t.addrs, live, false);
        String qrTs = pickBulkAddr(t.ts, t.addrs, live, true);
        if (qrPc == null && qrTs == null) {
            t.status = FAIL;
            t.msg = Msg.t("bulk.noaddr");
            return;
        }
        String newDev = QrBulk.newDev(rng);
        String tempKey = QrPair.newKey(rng);
        String cmd = QrBulk.vouchLine(newDev, QrPair.hexToB64(tempKey), ttlSec);
        String word = active.sendVouchAndAwait(t, cmd, newDev, handle, Math.max(500L, deadlineMs));
        if (handle.isCancelled()) return;
        if (word == null) {
            t.status = PENDING;
            t.msg = Msg.t("bulk.hold_timeout");
            return;
        }
        String learned = active.learnedHost(t);
        applyVouchedReply(t, word, learned, newDev, tempKey, qrPc, qrTs);
    }

    private static void applyVouchedReply(Target t, String word, String learnedHost, String newDev,
                                          String tempKey, String qrPc, String qrTs) {
        if ("ok".equals(word)) {
            String useHost = learnedHost != null ? QrBulk.safeHost(learnedHost) : t.host;
            t.vouchDev = newDev;
            t.entry = new QrBulk.Entry(useHost, t.label, newDev, tempKey, t.port, t.pin, qrPc, qrTs);
            t.status = OK;
            t.msg = Msg.t("bulk.invite_ok");
        } else if ("noadmin".equals(word) || "notadmin".equals(word) || "admin".equals(word)
                || "denied".equals(word) || "forbidden".equals(word)) {
            t.status = NO_ADMIN;
            t.msg = vouchFailMsg(word);
        } else if ("route".equals(word)) {
            t.status = PENDING;
            t.msg = vouchFailMsg(word);
        } else {
            t.status = FAIL;
            t.msg = vouchFailMsg(word);
        }
    }

    private static void runSingleVouchOk(Target t, String code4, ActiveBridge active, SocketFactory sf, Clock clock,
                                         Handle handle, int maxWaitRetries, long waitRetryMs, long deadlineMs, Callback cb) {
        final String dev = t.vouchDev;
        if (dev == null) {
            t.status = FAIL;
            t.msg = Msg.t("bulk.noinvite");
            return;
        }
        if (t.authExpiresAt > 0 && clock.monoMs() >= t.authExpiresAt) {
            t.wipeAll();
            t.status = AUTH_EXPIRED;
            t.msg = Msg.t("bulk.expired");
            return;
        }
        byte[] keyBytes = Proto.unhex(t.key);
        if (keyBytes == null || !Proto.validName(t.dev) || Proto.unhex(t.pin) == null) {
            t.status = FAIL;
            t.msg = Msg.t("bulk.badauth");
            return;
        }
        final String cmd = QrBulk.vouchOkLine(dev, code4);
        for (int attempt = 0; attempt <= maxWaitRetries && !handle.isCancelled(); attempt++) {
            boolean retryWait = false;
            // I1・N5: 現在接続中の PC（Wi-Fi または USB）は本接続経由で送る（_kick で画面共有を切らない）
            if (active != null && active.isCurrentPc(t)) {
                if (active.isBtActive(t)) {
                    t.status = WAIT_CLAIM;
                    t.msg = Msg.t("bulk.hold_bt2");
                    return;
                }
                if (active.isActiveTlsUp(t)) {
                    if (!active.activeCanVouch(t)) {
                        t.status = UNSUPPORTED;
                        t.msg = Msg.t("bulk.unsupported");
                        return;
                    }
                    QrBulk.VouchOkReply vo = active.sendVouchOkAndAwait(t, cmd, dev, handle, Math.max(500L, deadlineMs));
                    if (handle.isCancelled()) return;
                    if (vo == null) {
                        t.status = WAIT_CLAIM;
                        t.msg = Msg.t("bulk.noreply");
                        return;
                    }
                    if ("wait".equals(vo.word)) {
                        if (attempt < maxWaitRetries) {
                            t.status = WAIT_CLAIM;
                            t.msg = Msg.t("bulk.wait_name");
                            if (cb != null) cb.progress(t);
                            retryWait = true;
                        } else {
                            t.status = WAIT_CLAIM;
                            t.msg = Msg.t("bulk.wait_scan");
                            return;
                        }
                    } else {
                        applyVouchOkReply(t, vo);
                        return;
                    }
                    if (retryWait && !handle.isCancelled()) {
                        if (!sleepQuiet(waitRetryMs)) return;
                        continue;
                    }
                }
            }
            final long deadline = clock.monoMs() + Math.max(500L, deadlineMs);
            VouchSess sess = null;
            try {
                sess = openVouchSession(t, keyBytes, sf, clock, handle, false, deadline);
                if (sess == null || handle.isCancelled()) return;
                if (!sess.hasVouch) {
                    t.status = UNSUPPORTED;
                    t.msg = Msg.t("bulk.unsupported");
                    return;
                }
                sess.writeLine(Proto.line(keyBytes, sess.nonce, t.dev, sess.nextSeq(), clock.wallMs(), cmd));
                while (!handle.isCancelled()) {
                    String line = sess.readLineBefore(clock, deadline);
                    if (line == null) {
                        t.status = WAIT_CLAIM;
                        t.msg = Msg.t("bulk.cut_before");
                        return;
                    }
                    if (line.equals("ng key")) {
                        t.status = FAIL;
                        t.msg = Msg.t("bulk.keymismatch");
                        return;
                    }
                    if (line.equals("ng time")) {
                        t.status = FAIL;
                        t.msg = Msg.t("bulk.clock");
                        return;
                    }
                    if (line.startsWith("ng")) {
                        t.status = FAIL;
                        t.msg = Msg.t("bulk.refused");
                        return;
                    }
                    String body = verifyServerLine(line, keyBytes, sess.nonce);
                    if (body == null) {
                        t.status = FAIL;
                        t.msg = Msg.t("bulk.sig");
                        return;
                    }
                    if (body.startsWith("vouchoked ")) {
                        QrBulk.VouchOkReply vo = QrBulk.parseVouchOked(body);
                        if (vo == null || !dev.equals(vo.dev)) continue;
                        if ("wait".equals(vo.word)) {
                            if (attempt < maxWaitRetries) {
                                t.status = WAIT_CLAIM;
                                t.msg = Msg.t("bulk.wait_name");
                                if (cb != null) cb.progress(t);
                                retryWait = true;
                                break;
                            }
                            t.status = WAIT_CLAIM;
                            t.msg = Msg.t("bulk.wait_scan");
                            return;
                        }
                        applyVouchOkReply(t, vo);
                        return;
                    }
                }
            } catch (SocketTimeoutException e) {
                if (!handle.isCancelled()) {
                    t.status = WAIT_CLAIM;
                    t.msg = Msg.t("bulk.reply_timeout");
                }
                return;
            } catch (IOException e) {
                if (!handle.isCancelled()) {
                    if (Tls.isPinMismatch(e)) {
                        t.status = FAIL;
                        t.msg = Msg.t("bulk.pin");
                    } else {
                        t.status = WAIT_CLAIM;
                        t.msg = Msg.t("bulk.comm_err");
                    }
                }
                return;
            } finally {
                if (sess != null) sess.close(handle);
            }
            if (retryWait && !handle.isCancelled()) {
                if (!sleepQuiet(waitRetryMs)) return;
            }
        }
    }

    private static void applyVouchOkReply(Target t, QrBulk.VouchOkReply vo) {
        if ("ok".equals(vo.word)) {
            t.status = AUTH_OK;
            t.msg = Msg.t("bulk.allowed");
            t.wipeAll();
        } else if ("bad".equals(vo.word) || "wrong".equals(vo.word) || "mismatch".equals(vo.word) || "no".equals(vo.word)) {
            t.left = vo.left;
            if (vo.left == 0) {
                t.wrongExhausted = true;
                t.status = AUTH_EXPIRED;
                t.msg = Msg.t("bulk.wrong3");
                t.wipeAll();
            } else {
                t.status = AUTH_WRONG;
                t.msg = vo.left > 0 ? Msg.t("bulk.wrong_left", "n", String.valueOf(vo.left)) : Msg.t("bulk.wrong");
            }
        } else if ("expired".equals(vo.word) || "timeout".equals(vo.word) || "gone".equals(vo.word) || "used".equals(vo.word)) {
            // m2: PC 側は 3 回目の番号違いで「gone」を返す（直前が left == 1 なら番号違い 3 回と明示）
            boolean wasThirdWrong = "gone".equals(vo.word) && t.left == 1;
            t.wrongExhausted = wasThirdWrong;
            t.status = AUTH_EXPIRED;
            t.msg = wasThirdWrong ? Msg.t("bulk.wrong3") : Msg.t("bulk.expired");
            t.wipeAll();
        } else if ("noadmin".equals(vo.word) || "notadmin".equals(vo.word) || "admin".equals(vo.word) || "denied".equals(vo.word)) {
            t.status = NO_ADMIN;
            t.msg = vouchOkFailMsg(vo.word);
        } else {
            t.status = FAIL;
            t.msg = vouchOkFailMsg(vo.word);
        }
    }

    /**
     * 別 PC 向けの短命 TLS 接続を開く。
     * m1: PC は ok 1 → caps → addrs → host の順に送るため、needMeta=true の時は 2 回目の ping（ok 2）まで読み切って
     * addrs と host を確実に受け取る。
     * N7: 全体の締め切り（deadline）を超えたら必ず SocketTimeoutException で打ち切る。
     */
    private static VouchSess openVouchSession(Target t, byte[] keyBytes, SocketFactory sf, Clock clock,
                                              Handle handle, boolean needMeta, long deadline) throws IOException {
        List<Addrs.Cand> cands = new ArrayList<>();
        if (Proto.validIp(t.pc)) cands.add(new Addrs.Cand(Addrs.LAN, t.pc));
        if (Proto.validIp(t.ts)) {
            Addrs.Cand tsCand = new Addrs.Cand(Addrs.TS, t.ts);
            if (!cands.contains(tsCand)) cands.add(tsCand);
        }
        for (Addrs.Cand c : Addrs.load(t.addrs)) {
            if (!cands.contains(c)) cands.add(c);
        }
        if (cands.isEmpty()) {
            t.status = PENDING;
            t.msg = Msg.t("bulk.hold_noaddr");
            return null;
        }
        SSLSocket sock = null;
        IOException lastEx = null;
        for (Addrs.Cand c : cands) {
            if (handle.isCancelled()) return null;
            long rem = deadline - clock.monoMs();
            if (rem <= 0) throw new SocketTimeoutException("deadline exceeded");
            Socket raw = null;
            try {
                raw = sf.open(c.ip, t.port, c.ts());
                handle.add(raw);
                if (handle.isCancelled()) {
                    handle.remove(raw);
                    closeQuiet(raw);
                    return null;
                }
                int hsMs = (int) Math.min(6000L, Math.max(500L, deadline - clock.monoMs()));
                SSLSocket tls = Tls.wrap(raw, c.ip, t.port, t.pin, hsMs);
                handle.remove(raw);
                handle.add(tls);
                sock = tls;
                break;
            } catch (IOException e) {
                lastEx = e;
                if (raw != null) {
                    handle.remove(raw);
                    closeQuiet(raw);
                }
                if (Tls.isPinMismatch(e)) throw e;
            }
        }
        if (sock == null) throw lastEx != null ? lastEx : new IOException("connect failed");
        try {
            VouchSess sess = new VouchSess(sock);
            String first = sess.readLineBefore(clock, deadline);
            if (first == null || !first.startsWith("nonce ")) throw new IOException("no nonce");
            String nonce = first.substring(6).trim();
            if (!nonce.matches("[0-9a-f]{8,64}")) throw new IOException("bad nonce");
            sess.nonce = nonce;
            sess.writeLine(Proto.line(keyBytes, nonce, t.dev, sess.nextSeq(), clock.wallMs(), "ping"));
            boolean ok1Seen = false, capsSeen = false, sentPing2 = false, ok2Seen = false;
            while (!handle.isCancelled()) {
                if (ok1Seen && capsSeen && (!needMeta || ok2Seen)) break;
                String line = sess.readLineBefore(clock, deadline);
                if (line == null) throw new IOException("eof");
                if (line.equals("ng key")) {
                    t.status = FAIL;
                    t.msg = Msg.t("bulk.keymismatch");
                    sess.close(handle);
                    return null;
                }
                if (line.equals("ng time")) {
                    t.status = FAIL;
                    t.msg = Msg.t("bulk.clock");
                    sess.close(handle);
                    return null;
                }
                if (line.startsWith("ng")) {
                    t.status = FAIL;
                    t.msg = Msg.t("bulk.refused");
                    sess.close(handle);
                    return null;
                }
                String body = verifyServerLine(line, keyBytes, nonce);
                if (body == null) {
                    t.status = FAIL;
                    t.msg = Msg.t("bulk.sig");
                    sess.close(handle);
                    return null;
                }
                if (body.equals("ok 1")) {
                    ok1Seen = true;
                } else if (body.equals("ok 2")) {
                    ok2Seen = true;
                } else if (body.startsWith("ok ")) {
                    if (!ok1Seen) ok1Seen = true;
                    else ok2Seen = true;
                } else if (body.startsWith("caps ")) {
                    List<String> caps = Arrays.asList(body.split(" "));
                    sess.hasVouch = caps.contains("vouch");
                    sess.hasVouchAdm = sess.hasVouch && caps.contains("vouchadm");
                    capsSeen = true;
                    if (needMeta && !sentPing2) {
                        sentPing2 = true;
                        sess.writeLine(Proto.line(keyBytes, nonce, t.dev, sess.nextSeq(), clock.wallMs(), "ping"));
                    }
                } else if (body.startsWith("addrs ")) {
                    sess.addrs = Addrs.parse(body);
                } else if (body.startsWith("host ")) {
                    String[] hp = body.split(" ");
                    if (hp.length >= 2 && PcStore.HOST.matcher(hp[1]).matches() && !PcStore.MAIN.equals(hp[1])) {
                        sess.learnedHost = hp[1];
                    }
                }
            }
            return sess;
        } catch (IOException | RuntimeException e) {
            handle.remove(sock);
            closeQuiet(sock);
            throw e;
        }
    }

    // ---- 新スマホ側（KRB1 一括取り込み・I3 登録済みスキップ＆進行中接続維持）

    /** 新スマホ側で KRB1 エントリを「実行対象」と「登録済みスキップ」「進行中スキップ」に分ける（I3）。 */
    public static final class FilterResult {
        public final List<QrBulk.Entry> toRun;
        public final List<QrBulk.Entry> skippedRegistered;
        public final List<QrBulk.Entry> skippedInFlight;

        FilterResult(List<QrBulk.Entry> toRun, List<QrBulk.Entry> skippedRegistered, List<QrBulk.Entry> skippedInFlight) {
            this.toRun = Collections.unmodifiableList(toRun);
            this.skippedRegistered = Collections.unmodifiableList(skippedRegistered);
            this.skippedInFlight = Collections.unmodifiableList(skippedInFlight);
        }
    }

    /** 既存 PC（main + pcList）から、同じ host かつ同じ pin で既に鍵登録済みの host 集合を作る。 */
    public static boolean isAlreadyRegistered(PcStore.Main main, List<PcStore.Pc> pcs, String host, String pin) {
        if (host == null || pin == null) return false;
        if (main != null && main.has() && host.equals(main.host) && pin.equalsIgnoreCase(main.pin)) {
            return true;
        }
        if (pcs != null) {
            for (PcStore.Pc p : pcs) {
                if (host.equals(p.id) && pin.equalsIgnoreCase(p.pin) && Proto.unhex(p.key) != null) {
                    return true;
                }
            }
        }
        return false;
    }

    /** I3: 登録済み（同 host・同 pin）と進行中/完了済みの host をスキップする。 */
    public static FilterResult filterNewPhoneEntries(List<QrBulk.Entry> incoming, PcStore.Main main,
                                                     List<PcStore.Pc> pcs, Set<String> activeOrDoneHosts) {
        List<QrBulk.Entry> toRun = new ArrayList<>();
        List<QrBulk.Entry> skipReg = new ArrayList<>();
        List<QrBulk.Entry> skipFlight = new ArrayList<>();
        Set<String> batchSeen = new HashSet<>();
        if (incoming != null) {
            for (QrBulk.Entry e : incoming) {
                if (e == null || !batchSeen.add(e.host)) continue;
                if (isAlreadyRegistered(main, pcs, e.host, e.pin)) {
                    skipReg.add(e);
                } else if (activeOrDoneHosts != null && activeOrDoneHosts.contains(e.host)) {
                    skipFlight.add(e);
                } else {
                    toRun.add(e);
                }
            }
        }
        return new FilterResult(toRun, skipReg, skipFlight);
    }

    /** 新スマホ側 1 台の保存口と進捗コールバック。 */
    public interface NewPhoneCallbacks {
        String canSave(QrPair.Offer offer);

        String save(QrPair.Offer offer, String name, String keyHex);

        void onWaitingApproval(int index, QrBulk.Entry entry);

        void onEntryDone(int index, QrBulk.Entry entry, String qrResult, String failReason);

        void onBatchDone(int okCount, int totalCount);
    }

    /**
     * 新スマホ側の一括取り込み（qrBulkTalk の純 Java 本体）。
     * 各 PC へ並列 TLS 1.3 接続し、共通 4 桁番号 code4 で QrPair.run を実行する。
     */
    public static void runNewPhoneBulk(final List<QrBulk.Entry> entries, final String code4, final SocketFactory sf,
                                       final SecureRandom rng, final Clock clock, final Handle handle,
                                       final NewPhoneCallbacks cb) {
        if (entries == null || entries.isEmpty()) {
            if (cb != null) cb.onBatchDone(0, 0);
            return;
        }
        final AtomicInteger rem = new AtomicInteger(entries.size());
        final AtomicInteger doneCnt = new AtomicInteger(0);
        for (int i = 0; i < entries.size(); i++) {
            final int idx = i;
            final QrBulk.Entry e = entries.get(i);
            final QrPair.Offer offer = e.toOffer();
            Thread w = new Thread(new Runnable() {
                public void run() {
                    String res = null;
                    String fail = null;
                    try {
                        boolean[] pinBad = {false};
                        SSLSocket s = connectOfferTls(sf, offer, handle, pinBad);
                        if (s != null && handle.isCancelled()) {
                            handle.remove(s);
                            closeQuiet(s);
                            return;
                        }
                        if (s == null) {
                            fail = pinBad[0] ? Msg.t("bulk.pin_bad") : Msg.t("bulk.hold_nolink");
                        } else {
                            try {
                                s.setSoTimeout(30000);
                                final BufferedReader in = new BufferedReader(new InputStreamReader(s.getInputStream(), StandardCharsets.UTF_8));
                                final Writer wr = new OutputStreamWriter(s.getOutputStream(), StandardCharsets.UTF_8);
                                res = QrPair.run(offer, new QrPair.Io() {
                                    public String readLine() throws IOException {
                                        return in.readLine();
                                    }

                                    public void writeLine(String l) throws IOException {
                                        wr.write(l + "\n");
                                        wr.flush();
                                    }
                                }, new QrPair.Ui() {
                                    public void showCode(String code) {
                                        if (!handle.isCancelled() && cb != null) cb.onWaitingApproval(idx, e);
                                    }

                                    public String canSave() {
                                        return cb != null ? cb.canSave(offer) : null;
                                    }

                                    public String save(String name, String key) {
                                        return cb != null ? cb.save(offer, name, key) : null;
                                    }
                                }, rng, new java.util.function.LongSupplier() {
                                    public long getAsLong() {
                                        return clock.wallMs();
                                    }
                                }, code4);
                            } catch (IOException ex) {
                                res = QrPair.GONE;
                            } finally {
                                handle.remove(s);
                                closeQuiet(s);
                            }
                        }
                    } catch (RuntimeException ex) {
                        // N4: 作業スレッドの予期しない例外でアプリを落とさない
                        res = null;
                        fail = Msg.t("bulk.internal_short");
                    }
                    if (handle.isCancelled()) return;
                    if (QrPair.DONE.equals(res)) doneCnt.incrementAndGet();
                    if (cb != null) cb.onEntryDone(idx, e, res, fail);
                    if (rem.decrementAndGet() == 0 && cb != null) {
                        cb.onBatchDone(doneCnt.get(), entries.size());
                    }
                }
            }, "qr-bulk-" + idx);
            w.setDaemon(true);
            w.start();
        }
    }

    private static SSLSocket connectOfferTls(SocketFactory sf, QrPair.Offer o, Handle handle, boolean[] pinBadOut) {
        String[][] cands = {{o.pc, "0"}, {o.ts, "1"}};
        for (String[] c : cands) {
            if (c[0] == null || handle.isCancelled()) continue;
            Socket raw = null;
            try {
                raw = sf.open(c[0], o.port, "1".equals(c[1]));
                handle.add(raw);
                if (handle.isCancelled()) {
                    handle.remove(raw);
                    closeQuiet(raw);
                    return null;
                }
                SSLSocket tls = Tls.wrap(raw, c[0], o.port, o.pin, 8000);
                handle.remove(raw);
                if (handle.isCancelled()) {
                    closeQuiet(tls);
                    return null;
                }
                handle.add(tls);
                return tls;
            } catch (IOException e) {
                if (Tls.isPinMismatch(e) && pinBadOut != null) pinBadOut[0] = true;
                if (raw != null) {
                    handle.remove(raw);
                    closeQuiet(raw);
                }
            }
        }
        return null;
    }

    /**
     * QR に入れる PC の住所を選ぶ。今の接続で PC が知らせた住所（liveAddrs）を、スマホに前から保存してある住所
     * （primary・savedAddrs）より先にする＝PC のように住所が日によって変わる PC でも、新しいスマホがつながる住所が入る。
     * live はその種類の先頭を使う（サーバーは Wi-Fi の口が開いている時は「今の Wi-Fi の住所」を先頭・「前にもう一方の拠点で開けた住所」を2つ目以降に並べる
     * ＝primary が live の2つ目にいても、古い方へ戻さない）。live にその種類（LAN／Tailscale）が無い時だけ primary → saved。
     */
    public static String pickBulkAddr(String primary, String savedAddrs, List<Addrs.Cand> liveAddrs, boolean wantTs) {
        if (liveAddrs != null) {
            for (Addrs.Cand c : liveAddrs) {
                if (c.ts() == wantTs && (wantTs ? Addrs.tailnet(c.ip) : Addrs.lan(c.ip))) return c.ip;
            }
        }
        if (primary != null && (wantTs ? Addrs.tailnet(primary) : Addrs.lan(primary))) return primary;
        for (Addrs.Cand c : Addrs.load(savedAddrs)) {
            if (c.ts() == wantTs && (wantTs ? Addrs.tailnet(c.ip) : Addrs.lan(c.ip))) return c.ip;
        }
        return null;
    }

    private static String verifyServerLine(String l, byte[] key, String nonce) {
        if (l == null) return null;
        int sp = l.lastIndexOf(' ');
        if (sp <= 0) return null;
        String body = l.substring(0, sp), mac = l.substring(sp + 1);
        if (!Proto.KEY_HEX.matcher(mac).matches()) return null;
        byte[] a = Proto.sign(key, "S\n" + nonce, body).getBytes(StandardCharsets.US_ASCII);
        byte[] b = mac.getBytes(StandardCharsets.US_ASCII);
        return MessageDigest.isEqual(a, b) ? body : null;
    }

    private static boolean sleepQuiet(long ms) {
        if (ms <= 0) return true;
        try {
            Thread.sleep(ms);
            return true;
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
            return false;
        }
    }

    static void closeQuiet(Closeable c) {
        if (c == null) return;
        try {
            c.close();
        } catch (IOException | RuntimeException ignored) {
        }
    }

    private static final class VouchSess {
        final SSLSocket sock;
        final BufferedReader in;
        final Writer out;
        String nonce, learnedHost;
        boolean hasVouch, hasVouchAdm;
        List<Addrs.Cand> addrs;
        long seq;

        VouchSess(SSLSocket sock) throws IOException {
            this.sock = sock;
            this.in = new BufferedReader(new InputStreamReader(sock.getInputStream(), StandardCharsets.UTF_8));
            this.out = new OutputStreamWriter(sock.getOutputStream(), StandardCharsets.UTF_8);
        }

        long nextSeq() {
            return ++seq;
        }

        /** N7: 全体締め切り（deadline）までの残り時間で soTimeout を絞り、超過時は SocketTimeoutException を投げる。 */
        String readLineBefore(Clock clock, long deadline) throws IOException {
            long rem = deadline - clock.monoMs();
            if (rem <= 0) throw new SocketTimeoutException("deadline exceeded");
            sock.setSoTimeout((int) Math.min(6000L, Math.max(1L, rem)));
            return in.readLine();
        }

        void writeLine(String l) throws IOException {
            out.write(l + "\n");
            out.flush();
        }

        void close(Handle handle) {
            if (handle != null) handle.remove(sock);
            closeQuiet(sock);
        }
    }
}
