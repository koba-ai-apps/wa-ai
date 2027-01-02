package io.github.kobaaiapps.waai;

import io.github.kobaaiapps.waai.core.Msg;
import io.github.kobaaiapps.waai.core.When;
import android.Manifest;
import android.bluetooth.BluetoothAdapter;
import android.bluetooth.BluetoothDevice;
import android.bluetooth.BluetoothGatt;
import android.bluetooth.BluetoothGattCallback;
import android.bluetooth.BluetoothGattCharacteristic;
import android.bluetooth.BluetoothGattDescriptor;
import android.bluetooth.BluetoothGattServer;
import android.bluetooth.BluetoothGattServerCallback;
import android.bluetooth.BluetoothGattService;
import android.bluetooth.BluetoothManager;
import android.bluetooth.BluetoothProfile;
import android.bluetooth.BluetoothStatusCodes;
import android.bluetooth.le.AdvertiseCallback;
import android.bluetooth.le.AdvertiseData;
import android.bluetooth.le.AdvertiseSettings;
import android.bluetooth.le.BluetoothLeAdvertiser;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.os.BatteryManager;
import android.os.Build;
import android.os.Handler;
import android.os.HandlerThread;
import android.os.ParcelUuid;
import android.os.SystemClock;
import android.util.Log;

import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.IdentityHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.atomic.AtomicBoolean;

import io.github.kobaaiapps.waai.core.Hid;
import io.github.kobaaiapps.waai.core.Hogp;
import io.github.kobaaiapps.waai.core.PcStore;
import io.github.kobaaiapps.waai.core.Ptp;

/**
 * スマホを Bluetooth のマウス＋キーボードにする。**BLE の HID（HID over GATT＝HOGP）**（古い版は昔ながらの BluetoothHidDevice）。
 * 土台は android-blehid-test（スマホで Windows が何も押さずにマウスとして受け、届く間隔 中央 14ms・60ms 以上の空き 0 回だった試し）。
 * - GATT サーバー（HID 0x1812・Device Information 0x180A・Battery 0x180F）を立て、**PC とつながっていない間だけ**つなげる広告を出す
 *   （サービスが動いている間だけ・「見つけてもらう」の後 2 分は LOW_LATENCY・画面が前か前でなくなって 60 秒までは BALANCED・その後は LOW_POWER）。
 *   **スマホの Bluetooth の名前は替えない**。
 * - Report Map は Hid.DESCRIPTOR（⚙ でタッチパッドを入れた時だけ Hid.DESCRIPTOR_PTP）。報告ごとに Report の特性を作る（core/Hogp.reports）。
 *   HID の特性と記述子は全部「暗号化が要る」許し＝Windows が読みに来た所で Android が断り、Windows がペアリング（bond）を始める。
 * - 相手は PC ごと（PcStore の bt）。今見ている PC の物を setPinned で受け取る。相手を決めていない PC に替えた時は、
 *   つながっている前の PC を切らずに「休ませる」（parked＝送らない・戻れば即使える・「ペアリング待機」で切る）。
 * - **相手（host）は HID のサービスへの読み書きで決める**（スマホにつながった時計・イヤホン等と取り違えない）。bond が済むまでは照らさない（仮の相手・送らない）。
 *   bond の後に照らす: 固定した相手（pinned＝pair で受け取った PC の住所）があればその機器と分かる時だけ。無ければ「見つけてもらう」の 2 分の間か、
 *   このつながりの中で新しく bond した相手だけを固定する（前に bond した別の機器は固定せずに切る）。
 * - bond した相手の CCCD（通知の許し）と細かいホイールの倍率は固定した住所で覚えて、つなぎ直した時に戻す（Windows は書き直さない事が多い）。
 * - 送りは列（core/Hogp.Queue）に積み、通知は onNotificationSent を待って1通ずつ。report() は積むだけ（積めない時だけ false）。
 * - GATT・広告の事は全部 1 本のスレッド（HandlerThread「remote-ble」）で。画面・サービスから呼ぶ口はそのスレッドへ回す（report は列に積んでスレッドを起こすだけ）。
 * - ⚙ で入れた時だけ、表の一番後ろに自前の通り道（S_SIDE）を足す。PC のサーバー（bleak）が TX を購読すると、Link の命令の行
 *   （USB・Wi-Fi と同じ合言葉と印）がここを通る（日本語・選択肢）。照らしの済んだ固定した相手だけ読み書きできる。HID と交互に1通ずつ送る。
 */
final class BtHid {
    enum State { OFF, NOPERM, UNSUPPORTED, STARTING, READY, CONNECTING, CONNECTED }

    interface Cb {
        void changed();

        void leds(int bits);

        /** 相手を決めていない PC（owner＝main かカードの id・key＝PcStore.btKey）の相手が決まった。BLE のスレッドから呼ぶ。 */
        void pinned(String owner, String key, String addr);
    }

    static final String TAG = "remote";
    static final long STUCK_MS = 1000;       // onNotificationSent がこれだけ来なければ詰まりとして数え、次を送る（試しと同じ）
    static final long BOOST_MS = 120000;     // 「見つけてもらう」を押した後、速い広告にする長さ
    static final long ADV_RETRY_MS = 5000;   // 広告を始められなかった時に試し直すまで
    static final long RETRY_MS = 8;          // 通知を断られた時に試し直すまで
    static final long RETRY_SLOW_MS = 50;    // 離す報告を RETRIES 回送れなかった後に試し続ける間
    static final long STAT_MS = 10000;       // つながっている間、送りの数を logcat に出す間（変わった時だけ）
    static final int RETRIES = 3;            // 1通を何回まで試すか
    static final int ATT_VALUE_ERR = 0x80;   // 書かれた値が違う（ATT のアプリの失敗の番号の頭）

    /** タッチパッド付きの形を BLE の HID で出せるか（433 バイト＝ATT の値の上限 512 に入る・入力 19 バイト＝1通に載る）。 */
    static final boolean PTP_POSSIBLE = Hogp.fits(Hid.DESCRIPTOR_PTP);

    static UUID u16(int v) {
        return UUID.fromString(String.format(Locale.ROOT, "%08x-0000-1000-8000-00805f9b34fb", v));
    }

    static final UUID S_HID = u16(0x1812), S_DIS = u16(0x180A), S_BAS = u16(0x180F);
    static final UUID C_REPORT_MAP = u16(0x2A4B), C_REPORT = u16(0x2A4D), C_HID_INFO = u16(0x2A4A),
            C_CONTROL = u16(0x2A4C), C_PROTOCOL = u16(0x2A4E), C_PNP = u16(0x2A50), C_MAKER = u16(0x2A29),
            C_BATTERY = u16(0x2A19);
    static final UUID D_CCCD = u16(0x2902), D_REPORT_REF = u16(0x2908);
    /**
     * 自前の通り道（HID とは別のサービス・pc-remote の BLE_SERVICE と同じ値）。TX＝スマホ→PC の行（通知）・RX＝PC→スマホの行（書き込み）。
     * どちらも暗号化の要る許し＋照らしの済んだ相手（固定した PC）だけ。表の一番後ろに足す＝HID の番号（handle）は以前と同じ。
     */
    static final UUID S_SIDE = UUID.fromString("39eb4efb-b73b-45fc-880c-432e25aa8400"),
            C_SIDE_TX = UUID.fromString("39eb4efb-b73b-45fc-880c-432e25aa8401"),
            C_SIDE_RX = UUID.fromString("39eb4efb-b73b-45fc-880c-432e25aa8402");
    static final int SIDE_MAX = 64 * 1024;   // 自前の道の送りの列の上限（バイト・超えたら積まない＝Link が切ってつなぎ直す）

    private final Context ctx;
    private final Cb cb;
    private final HandlerThread thread = new HandlerThread("remote-ble");
    private final Handler h;
    private final BluetoothManager bm;
    private final BluetoothAdapter ad;
    private final SharedPreferences prefs;   // 「ble」: bond した相手ごとの CCCD・倍率
    private final Hogp.Queue queue = new Hogp.Queue();
    private final Ptp ptp = new Ptp();

    // 画面・サービス・Out が読む（volatile）
    private volatile State state = State.OFF;
    private volatile boolean wanted, front, running;
    private volatile String pinned, note, why;
    private volatile String owner;                       // pinned がどの PC の物か（main かカードの id）
    private volatile String ownerKey;                    // PcStore.btKey（1台目は id が同じでも中身の PC が入れ替わる）
    private volatile java.util.Set<String> others = java.util.Collections.emptySet();   // ほかの PC の相手の住所
    private volatile boolean parked;                     // 相手を決めていない PC を見ている＝前の PC とつながっていても送らない
    private volatile int asked, applied;                 // setPinned を頼んだ回数・BLE のスレッドで当て終えた回数（当てる前は送らない）
    private final Object peerLock = new Object();        // setPinned の差し替えと finishVerify の固定を食い違わせない
    private volatile int leds, feature;
    private volatile long featureAt;
    private volatile boolean featureRestored;
    private volatile boolean ptpWanted, shapePtp;
    private volatile BluetoothDevice host;
    private volatile String hostLabel;
    private volatile boolean bonded;
    private volatile int cccd;                 // 通知を入れた入力の報告の印（ビット）
    private volatile List<Hogp.Report> table;  // 今の GATT の表の報告
    private volatile boolean advertising;
    private volatile int advMode = -1;
    private volatile String advNote = Msg.t("bt.adv_not_yet");
    private volatile String interval;          // 接続の間隔（隠れた呼び戻しが来た時だけ）
    private volatile int mtu, links;
    private volatile String hqaReplied = Msg.t("bt.hqa_not_yet");
    private volatile long sent, fails, stuck, lost, skipped, stuckAt;
    // 相手と決めたが、まだ照らし（固定した相手か・新しく結んだ相手か）が済んでいない（bond の前）＝送らない
    private volatile boolean verified;
    private volatile long adoptedAt;           // 相手と決めた時刻（uptime・CCCD が 0 のままの秒を数える）
    private volatile String refuseWhy;         // 最後に知らない相手を切った訳（詳しくに出す）
    private volatile long backAt = SystemClock.uptimeMillis();   // 画面が前でなくなった時刻（60 秒で広告を LOW_POWER に）
    private final AtomicBoolean releaseLost = new AtomicBoolean();   // 離す報告を捨てた（Out が tick で読む）
    private final Map<String, Long> bondingSeen = new HashMap<>();  // このつながりの中で bond を結び始めた機器（住所→時刻・BLE のスレッド）
    private long lastBondedAt;                 // 最後に BONDING→BONDED を見た時刻（どの機器でも・住所が替わって見える時の手がかり）
    private boolean bondStarted;               // 今の PC に替えてから bond の結び始めを見たか（前の PC の画面で始まった bond は数えない・BLE のスレッド）
    private String hostKey;                    // 相手を当てた時の ownerKey（BLE のスレッド）
    private static final String CCCD_HINT = Msg.t("bt.cccd_hint");

    // BLE のスレッドだけが触る
    private BluetoothLeAdvertiser adv;
    private AdvCb advCb;
    private boolean advPending, advName = true;
    private long advRetryAt, boostUntil;
    private BluetoothGattServer server;
    private int serverGen;
    private boolean ready, rxOn;
    private final ArrayDeque<BluetoothGattService> toAdd = new ArrayDeque<>();
    private final IdentityHashMap<BluetoothGattCharacteristic, Hogp.Report> reports = new IdentityHashMap<>();
    private final Map<Integer, BluetoothGattCharacteristic> inputs = new HashMap<>();
    private BluetoothGattCharacteristic battery;
    private byte[] map;
    private byte protocolMode = 1;             // 1＝Report Protocol（Boot の報告は置いていない）
    private byte[] batteryCccd = {0, 0};
    private BluetoothGatt client;              // スマホから相手へつなぎ返す口（接続の間隔を詰める頼みのため）
    private boolean inflight;
    private Hogp.Item inflightItem;
    private long inflightAt, loggedSent;
    // 自前の通り道
    private volatile boolean sideWanted, shapeSide;   // ⚙「Bluetooth で日本語（自前の道）」・今の表に入っているか
    private volatile boolean sideOn;                  // 照らしの済んだ相手が TX の通知を入れた（PC が購読している）
    private volatile io.github.kobaaiapps.waai.core.Pipe pipe; // 今の Link の会話（PC から書かれた行を入れる）
    private final ArrayDeque<byte[]> sideQ = new ArrayDeque<>();   // スマホ→PC のまだ送っていないバイト（sideQ の錠で）
    private int sideBytes;
    private volatile long sideSent;
    private BluetoothGattCharacteristic sideTx;       // BLE のスレッド
    private byte[] inflightSide;                      // BLE のスレッド: 送りかけの自前の道の1通
    private boolean sideTurn;                         // BLE のスレッド: 次は自前の道の番（HID と交互＝動かし続けても字が止まらない）
    private final AtomicBoolean kicked = new AtomicBoolean();

    BtHid(Context ctx, Cb cb) {
        this.ctx = ctx.getApplicationContext();
        this.cb = cb;
        thread.start();
        h = new Handler(thread.getLooper());
        bm = (BluetoothManager) this.ctx.getSystemService(Context.BLUETOOTH_SERVICE);
        ad = bm == null ? null : bm.getAdapter();
        prefs = this.ctx.getSharedPreferences("ble", Context.MODE_PRIVATE);
    }

    // ---- 画面・サービスから（どのスレッドからでも）

    State state() {
        return parked && host != null ? State.READY : state;
    }

    boolean connected() {
        return usable() && state == State.CONNECTED;
    }

    /** 今の相手へ送ってよいか（照らしが済み・相手の当て直しの途中でなく・休ませていない）。 */
    private boolean usable() {
        return host != null && verified && !parked && asked == applied;
    }

    /** まだ送っていない報告の数（Out の文字の担当が見て待つ）。 */
    int backlog() {
        return queue.size();
    }

    /** 離す報告を捨てたか（読んだら下ろす）。 */
    boolean releaseLost() {
        return releaseLost.getAndSet(false);
    }

    /** {詰まり, 溢れて断った, 送れずに捨てた}（RemoteService が logcat に出す）。 */
    long[] stallCounts() {
        return new long[]{stuck, queue.stats()[1], lost};
    }

    int leds() {
        return leds;
    }

    String note() {
        return note;
    }

    /** なれない・止まった訳（⚙ に出す）。 */
    String why() {
        return why;
    }

    String pinned() {
        return pinned;
    }

    /** BLE の HID には、つなぐ許し（GATT サーバー）と広告の許しが要る。
     *  Android 11（API 30）以下には BLUETOOTH_CONNECT・BLUETOOTH_ADVERTISE が無い＝昔の BLUETOOTH・BLUETOOTH_ADMIN（入れる時に付く許し）を見る。 */
    static boolean permitted(Context c) {
        if (Build.VERSION.SDK_INT < 31) {
            return c.checkSelfPermission(Manifest.permission.BLUETOOTH) == PackageManager.PERMISSION_GRANTED
                    && c.checkSelfPermission(Manifest.permission.BLUETOOTH_ADMIN) == PackageManager.PERMISSION_GRANTED;
        }
        return c.checkSelfPermission(Manifest.permission.BLUETOOTH_CONNECT) == PackageManager.PERMISSION_GRANTED
                && c.checkSelfPermission(Manifest.permission.BLUETOOTH_ADVERTISE) == PackageManager.PERMISSION_GRANTED;
    }

    /** 今の Feature の値（Hid.multipliers で倍率に）。 */
    int feature() {
        return feature;
    }

    /** 丸の詳しくに出す: 倍率と Windows が書いた時刻（つなぎ直した後に書き直すかを見る）。 */
    String featureNote() {
        int[] m = Hid.multipliers(feature);
        long at = featureAt;
        String s = Msg.t("bt.feat_vh", "v", String.valueOf(m[0]), "h", String.valueOf(m[1]));
        if (featureRestored) return s + Msg.t("bt.feat_restored");
        return s + (at == 0 ? Msg.t("bt.feat_notwritten") : Msg.t("bt.feat_written", "t", time(at)));
    }

    Ptp ptp() {
        return ptp;
    }

    /** 認証の塊（256 バイト・タッチパッドの形の時だけ）を Windows が読みに来たか。 */
    String hqaNote() {
        return hqaReplied;
    }

    /**
     * ⚙「PC のタッチパッドとして動く」（以前の版では既定は切・BLE では実機で確かめていない）。
     * 変わったら GATT の表を立て直す（報告の形が変わる＝Windows で「デバイスの削除」をして付け直す）。true＝立て直しを頼んだ。
     */
    boolean setPtpWanted(boolean on) {
        on = on && PTP_POSSIBLE;
        boolean was = ptpWanted;
        ptpWanted = on;
        if (was == on) return false;
        h.post(new Runnable() {
            public void run() {
                if (server == null || shapePtp == ptpWanted) return;
                Log.i(TAG, "BLE: 報告の形を替える（" + (ptpWanted ? "タッチパッド付き" : "マウス") + "）＝GATT の表を立て直す");
                teardown();
                begin();
            }
        });
        return true;
    }

    /**
     * ⚙「Bluetooth で日本語を送る（自前の道・試し・既定は切）」。変わったら GATT の表を立て直す（表の一番後ろにサービスを足す・外す）。
     * ★Windows が覚えた GATT の並びと食い違うと通知を入れに来ないことがある＝その時は PC でスマホを「デバイスの削除」して付け直す。
     */
    boolean setSideWanted(boolean on) {
        boolean was = sideWanted;
        sideWanted = on;
        if (was == on) return false;
        h.post(new Runnable() {
            public void run() {
                if (server == null || shapeSide == sideWanted) return;
                Log.i(TAG, "BLE: 自前の道を" + (sideWanted ? "足す" : "外す") + "＝GATT の表を立て直す");
                teardown();
                begin();
            }
        });
        return true;
    }

    /** PC が自前の道を購読している（照らしの済んだ相手が TX の通知を入れた）。 */
    boolean sideOpen() {
        return sideOn && connected();
    }

    /**
     * Link が会話を始める時に呼ぶ: 前の会話を閉じ、新しい会話（Pipe）を作る（つなぐと「hello」を送る＝PC が新しい合言葉を書いてくる）。
     * PC が購読していなければ null。
     */
    io.github.kobaaiapps.waai.core.Pipe newPipe() {
        if (!sideOpen()) return null;
        io.github.kobaaiapps.waai.core.Pipe old = pipe;
        if (old != null) old.close();
        io.github.kobaaiapps.waai.core.Pipe p = new io.github.kobaaiapps.waai.core.Pipe(new io.github.kobaaiapps.waai.core.Pipe.Sink() {
            public boolean send(byte[] b) {
                return sideAdd(b);
            }
        });
        pipe = p;
        return p;
    }

    /** スマホ→PC のバイトを列に積む（どのスレッドからでも）。購読されていない・溢れた時は false。 */
    private boolean sideAdd(byte[] b) {
        if (!sideOpen() || b == null) return false;
        synchronized (sideQ) {
            if (sideBytes + b.length > SIDE_MAX) {   // 黙って欠かない＝断って Link に会話を切らせる（つなぎ直す）
                Log.w(TAG, "BLE: 自前の道: 送りの列が溢れた（" + sideBytes + " バイト）＝この会話を切ってつなぎ直す");
                return false;
            }
            sideQ.add(b);
            sideBytes += b.length;
        }
        kick();
        return true;
    }

    private void sideClear() {
        synchronized (sideQ) {
            sideQ.clear();
            sideBytes = 0;
        }
    }

    /** PC が購読をやめた・相手が切れた: 会話を閉じる（Link は切れた扱いでつなぎ直しを待つ）。 */
    private void setSideOn(boolean on) {
        if (sideOn == on) return;
        sideOn = on;
        Log.i(TAG, "BLE: 自前の道: PC の購読 " + (on ? "入" : "切"));
        if (!on) {
            io.github.kobaaiapps.waai.core.Pipe p = pipe;
            pipe = null;
            if (p != null) p.close();
            sideClear();
        }
        cb.changed();
    }

    /** 丸の詳しくに出す。 */
    String sideNote() {
        if (!sideWanted) return Msg.t("bt.side_off");
        if (!shapeSide) return Msg.t("bt.side_notable");
        int q;
        synchronized (sideQ) {
            q = sideBytes;
        }
        return Msg.t(sideOpen() ? "bt.side_sub" : "bt.side_nosub", "sent", String.valueOf(sideSent), "q", String.valueOf(q));
    }

    /** 丸の詳しくに出す: 今の形と、Windows が Input Mode を書いた時刻。 */
    String ptpNote() {
        if (table == null || !running) return Msg.t("bt.ptp_notable");
        if (!shapePtp) return Msg.t("bt.ptp_mouse", "n", String.valueOf(Hid.DESCRIPTOR.length));
        String size = Msg.t("bt.ptp_size", "n", String.valueOf(Hid.DESCRIPTOR_PTP.length));
        long at = ptp.modeAt();
        if (ptp.ptpMode()) return Msg.t("bt.ptp_pad", "t", time(at), "size", size);
        return Msg.t("bt.ptp_still_mouse", "mode", ptp.mode() != 0 ? Msg.t("bt.ptp_now", "m", String.valueOf(ptp.mode())) : "", "size", size);
    }

    /**
     * 今見ている PC（who＝main かカードの id・key＝PcStore.btKey）の相手（PC の Bluetooth の住所）を当てる。null＝決まっていない
     * （「見つけてもらう」の 2 分の間か、このつながりの中で新しく bond した相手だけを固定する）。
     * taken＝ほかの PC の相手（決まっていない間も勝手に相手にしない）。PC を替えて相手が無い時は、つながっている相手を切らずに休ませる
     * （同じ PC のまま null＝⚙「相手を解く」は今まで通り切る）。
     */
    void setPinned(String addr, String who, String key, java.util.Set<String> taken) {
        final String a = addr == null ? null : addr.toUpperCase(Locale.ROOT);
        others = taken;
        final boolean moved = !key.equals(ownerKey);
        if (!moved && (a == null ? pinned == null : a.equals(pinned))) return;
        final boolean park = a == null && moved && owner != null;
        final int turn;
        synchronized (peerLock) {
            turn = ++asked;   // 呼ぶのは主のスレッドだけ
            owner = who;
            ownerKey = key;
            pinned = a;
            parked = park;
        }
        h.post(new Runnable() {
            public void run() {
                if (moved) {   // 「見つけてもらう」と「新しく結んだ」は前の PC の画面での物＝持ち越さない
                    boostUntil = 0;
                    lastBondedAt = 0;
                    bondStarted = false;
                    bondingSeen.clear();
                }
                BluetoothDevice d = host;
                if (d != null) {
                    if (a != null && verified && !samePc(d, a)) {
                        refuse(d, Msg.t("bt.r_pin_changed"));
                    } else if (a == null && (!park || !verified)) {   // ⚙「相手を解く」: 今の相手を切る（知らない相手のカードは出さない）＝次に HID を読み書きした PC を固定する
                        Log.i(TAG, "BLE: 相手を解いた＝" + d.getAddress() + " を切る");
                        cancel(d);
                        lostHost(-1);
                    }
                }
                applied = turn;
                if (a != null && server != null) adoptConnected();   // 切らずにつながったままの相手がいればそのまま使う
                cb.changed();
            }
        });
        cb.changed();
    }

    /** 画面が前にあるか（前でなくなって 60 秒たったら広告を LOW_POWER に落とす）。 */
    void setFront(boolean f) {
        if (front && !f) backAt = SystemClock.uptimeMillis();
        front = f;
    }

    void start() {
        wanted = true;
        if (!permitted(ctx)) {
            set(State.NOPERM);
            return;
        }
        h.post(new Runnable() {
            public void run() {
                begin();
            }
        });
    }

    /** ⚙ で切った時（表を外し・広告を止め・PC とのつながりを切る）。もう一度 start で立て直せる。 */
    void stop() {
        if (!wanted && !running && state == State.OFF) return;   // もう止まっている（⚙ のたびに呼ばれる）
        wanted = false;
        h.post(new Runnable() {
            public void run() {
                end();
            }
        });
    }

    /** サービスが止まる時（stop して BLE のスレッドも終える）。 */
    void close() {
        stop();
        h.post(new Runnable() {
            public void run() {
                thread.quitSafely();
            }
        });
    }

    /** サービスが 1/4 秒ごとに呼ぶ: 広告の試し直し・速さの切り替え（画面・見つけてもらうの終わり）。 */
    void tick() {
        h.post(tickRun);
    }

    /** ⚙「見つけてもらう」: 2 分だけ速い広告にする（PC の「デバイスの追加」から見つけやすく）。 */
    void connectNow() {
        h.post(new Runnable() {
            public void run() {
                BluetoothDevice parkedHost = parked ? host : null;
                if (parkedHost != null) {   // 休ませていた前の PC を切る＝今の PC が見つけられる
                    cancel(parkedHost);
                    lostHost(-1);
                }
                parked = false;
                boostUntil = SystemClock.uptimeMillis() + BOOST_MS;
                advRetryAt = 0;
                Log.i(TAG, "BLE: 見つけてもらう＝速い広告を " + BOOST_MS / 1000 + " 秒" + (host != null ? "（今は相手とつながっている＝広告しない）" : ""));
                startAdvertising();
                cb.changed();
            }
        });
    }

    /**
     * 報告を送る（Out から・どのスレッドからでも）。列に積んで BLE のスレッドを起こすだけ＝待たない。
     * つながっていない・その報告の通知を PC が入れていない・形の表と長さが違う・列が溢れた時は false。
     */
    boolean report(int id, byte[] data) {
        if (!usable() || data == null || (cccd & bit(id)) == 0) return false;
        List<Hogp.Report> t = table;
        Hogp.Report r = t == null ? null : Hogp.find(t, id, Hogp.INPUT);
        if (r == null || r.len != data.length) return false;
        if (!queue.add(id, data)) return false;
        kick();
        return true;
    }

    /**
     * つながっていて、PC がその報告の通知（CCCD）だけ入れていない（report が許しなしで必ず false になる）。
     * Out はこれを「断られた」と数えず、汚れの送り直しで通った扱いにする（溢れ・形の違いの false とは分ける）。
     */
    boolean muted(int id) {
        return connected() && (cccd & bit(id)) == 0;
    }

    /** まだ送っていないキーボード・マウスの報告を捨てる（Out の全部離すの前・タッチパッドの指は捨てない）。 */
    void drop() {
        queue.drop(Hid.KEYBOARD);
        queue.drop(Hid.MOUSE);
    }

    /** ペアリング済みの機器（⚙ で相手を選ぶ）: {名前, 住所} の並び。 */
    List<String[]> bonded() {
        List<String[]> out = new ArrayList<>();
        if (ad == null || !permitted(ctx)) return out;
        try {
            for (BluetoothDevice d : ad.getBondedDevices()) {
                String n = d.getName();
                out.add(new String[]{n == null ? d.getAddress() : n, d.getAddress().toUpperCase(Locale.ROOT)});
            }
        } catch (SecurityException ignored) {
        }
        return out;
    }

    /** 丸の詳しくに出す: 広告・つながった相手・bond・通知の許し・接続の間隔。 */
    String linkNote() {
        State s = state;
        if (!wanted) return Msg.t("bt.l_stopped");
        if (s == State.UNSUPPORTED) return Msg.t("bt.l_unsupported", "why", String.valueOf(why));
        if (s == State.NOPERM) return Msg.t("bt.l_noperm");
        if (s == State.OFF) return Msg.t("bt.l_off");
        StringBuilder b = new StringBuilder();
        if (host == null) {
            b.append(advertising ? Msg.t("bt.l_adv_on", "mode", modeName(advMode)) : Msg.t("bt.l_adv_off"))
                    .append(Msg.t("bt.l_adv_last")).append(advNote);
        } else {
            b.append(Msg.t("bt.l_peer")).append(hostLabel).append(verified ? "" : Msg.t("bt.l_wait_bond"))
                    .append(Msg.t("bt.l_bond")).append(bonded ? Msg.t("bt.bond_done") : Msg.t("bt.bond_not_yet")).append(Msg.t("bt.l_cccd")).append(cccdText())
                    .append(Msg.t("bt.l_interval")).append(interval == null ? Msg.t("bt.l_no_report") : interval);
            if (mtu > 0) b.append(Msg.t("usage.sep")).append("MTU ").append(mtu);
            // 通知の許しが 0 のまま＝Windows が覚えた GATT の並びと食い違っている疑い
            if (cccd == 0) b.append(Msg.t("bt.l_cccd0", "s", String.valueOf((SystemClock.uptimeMillis() - adoptedAt) / 1000)));
        }
        b.append(Msg.t("bt.l_links", "n", String.valueOf(links)));
        String rw = refuseWhy;
        if (rw != null) b.append(Msg.t("bt.l_last_refused")).append(rw);
        return b.toString();
    }

    /** 丸の詳しくに出す: 送りの列と詰まり。 */
    String sendNote() {
        long[] q = queue.stats();
        return Msg.t("bt.send_note", "sent", String.valueOf(sent), "merged", String.valueOf(q[0]), "q", String.valueOf(queue.size()), "max", String.valueOf(q[2]), "over", String.valueOf(q[1]),
                "fails", String.valueOf(fails), "lost", String.valueOf(lost), "skipped", String.valueOf(skipped),
                "sec", String.valueOf(STUCK_MS / 1000), "stuck", String.valueOf(stuck), "last", stuckAt > 0 ? Msg.t("bt.send_last", "t", time(stuckAt)) : "");
    }

    // ---- 始め・終わり（BLE のスレッド）

    private void begin() {
        if (!wanted) return;
        if (server != null) {   // もう立っている（⚙ のたびに呼ばれる）
            startAdvertising();
            return;
        }
        running = true;
        if (ad == null) {
            unsupported(Msg.t("bt.u_none"));
            return;
        }
        if (!rxOn) {
            IntentFilter f = new IntentFilter(BluetoothAdapter.ACTION_STATE_CHANGED);
            f.addAction(BluetoothDevice.ACTION_BOND_STATE_CHANGED);
            try {
                ctx.registerReceiver(rx, f, null, h);
                rxOn = true;
            } catch (RuntimeException ignored) {
            }
        }
        if (!ad.isEnabled()) {
            set(State.OFF);
            return;
        }
        try {
            adv = ad.getBluetoothLeAdvertiser();
            if (adv == null) {
                unsupported(Msg.t("bt.u_noadv"));
                return;
            }
            serverGen++;
            server = bm.openGattServer(ctx, new ServerCb(serverGen));
        } catch (SecurityException e) {
            set(State.NOPERM);
            return;
        }
        if (server == null) {
            unsupported(Msg.t("bt.u_gatt"));
            return;
        }
        why = null;
        set(State.STARTING);
        shapePtp = ptpWanted;
        shapeSide = sideWanted;
        toAdd.clear();
        toAdd.add(deviceInfo());
        toAdd.add(batteryService());
        toAdd.add(hidService(shapePtp));
        sideTx = null;
        if (shapeSide) toAdd.add(sideService());   // 一番後ろ（HID の番号は変えない）
        addNext();
    }

    private void end() {
        teardown();
        if (rxOn) {
            try {
                ctx.unregisterReceiver(rx);
            } catch (RuntimeException ignored) {
            }
            rxOn = false;
        }
        running = false;
        set(State.OFF);
        Log.i(TAG, "BLE: 止めた");
    }

    private void unsupported(String w) {
        why = w;
        Log.w(TAG, "BLE: なれない: " + w);
        teardown();
        set(State.UNSUPPORTED);
    }

    /** 表を外し、広告を止め、相手とのつながりを切る（サーバーの登録は残す＝Bluetooth が入り直したら立て直す）。 */
    private void teardown() {
        h.removeCallbacks(stuckCheck);
        h.removeCallbacks(pumpRun);
        h.removeCallbacks(statLog);
        stopAdv();
        closeClient();
        BluetoothGattServer s = server;
        BluetoothDevice d = host;
        server = null;
        ready = false;
        table = null;
        serverGen++;
        if (s != null) {
            try {
                if (d != null) s.cancelConnection(d);
            } catch (RuntimeException ignored) {
            }
            try {
                s.clearServices();
            } catch (RuntimeException ignored) {
            }
            try {
                s.close();
            } catch (RuntimeException ignored) {
            }
        }
        hostGone();
        toAdd.clear();
        reports.clear();
        inputs.clear();
    }

    // ---- GATT の表

    private BluetoothGattService deviceInfo() {
        BluetoothGattService s = new BluetoothGattService(S_DIS, BluetoothGattService.SERVICE_TYPE_PRIMARY);
        s.addCharacteristic(ch(C_PNP, BluetoothGattCharacteristic.PROPERTY_READ, BluetoothGattCharacteristic.PERMISSION_READ));
        s.addCharacteristic(ch(C_MAKER, BluetoothGattCharacteristic.PROPERTY_READ, BluetoothGattCharacteristic.PERMISSION_READ));
        return s;
    }

    private BluetoothGattService batteryService() {
        BluetoothGattService s = new BluetoothGattService(S_BAS, BluetoothGattService.SERVICE_TYPE_PRIMARY);
        battery = ch(C_BATTERY, BluetoothGattCharacteristic.PROPERTY_READ | BluetoothGattCharacteristic.PROPERTY_NOTIFY,
                BluetoothGattCharacteristic.PERMISSION_READ);
        battery.addDescriptor(new BluetoothGattDescriptor(D_CCCD,
                BluetoothGattDescriptor.PERMISSION_READ | BluetoothGattDescriptor.PERMISSION_WRITE));
        s.addCharacteristic(battery);
        return s;
    }

    /** HID のサービス: 情報・Report Map・Control Point・Protocol Mode と、報告ごとの Report（＋Report Reference・入力には CCCD）。 */
    private BluetoothGattService hidService(boolean ptpShape) {
        final int RE = BluetoothGattCharacteristic.PERMISSION_READ_ENCRYPTED;
        final int WE = BluetoothGattCharacteristic.PERMISSION_WRITE_ENCRYPTED;
        final int R = BluetoothGattCharacteristic.PROPERTY_READ, W = BluetoothGattCharacteristic.PROPERTY_WRITE,
                WN = BluetoothGattCharacteristic.PROPERTY_WRITE_NO_RESPONSE, N = BluetoothGattCharacteristic.PROPERTY_NOTIFY;
        map = Hid.descriptor(ptpShape);
        List<Hogp.Report> t = Hogp.reports(map);
        reports.clear();
        inputs.clear();
        BluetoothGattService s = new BluetoothGattService(S_HID, BluetoothGattService.SERVICE_TYPE_PRIMARY);
        s.addCharacteristic(ch(C_HID_INFO, R, RE));
        s.addCharacteristic(ch(C_REPORT_MAP, R, RE));
        s.addCharacteristic(ch(C_CONTROL, WN, WE));
        s.addCharacteristic(ch(C_PROTOCOL, R | WN, RE | WE));
        for (Hogp.Report r : t) {
            BluetoothGattCharacteristic c;
            if (r.type == Hogp.INPUT) c = ch(C_REPORT, R | N, RE);
            else if (r.type == Hogp.OUTPUT) c = ch(C_REPORT, R | W | WN, RE | WE);
            else c = ch(C_REPORT, R | W, RE | WE);
            c.addDescriptor(new BluetoothGattDescriptor(D_REPORT_REF, BluetoothGattDescriptor.PERMISSION_READ_ENCRYPTED));
            if (r.type == Hogp.INPUT) {
                c.addDescriptor(new BluetoothGattDescriptor(D_CCCD,
                        BluetoothGattDescriptor.PERMISSION_READ_ENCRYPTED | BluetoothGattDescriptor.PERMISSION_WRITE_ENCRYPTED));
                inputs.put(r.id, c);
            }
            s.addCharacteristic(c);
            reports.put(c, r);
        }
        table = t;
        return s;
    }

    /** 自前の通り道のサービス（TX は通知だけ・CCCD は暗号化の要る読み書き・RX は暗号化の要る書き込み）。 */
    private BluetoothGattService sideService() {
        BluetoothGattService s = new BluetoothGattService(S_SIDE, BluetoothGattService.SERVICE_TYPE_PRIMARY);
        sideTx = ch(C_SIDE_TX, BluetoothGattCharacteristic.PROPERTY_NOTIFY, BluetoothGattCharacteristic.PERMISSION_READ_ENCRYPTED);
        sideTx.addDescriptor(new BluetoothGattDescriptor(D_CCCD,
                BluetoothGattDescriptor.PERMISSION_READ_ENCRYPTED | BluetoothGattDescriptor.PERMISSION_WRITE_ENCRYPTED));
        s.addCharacteristic(sideTx);
        // PC は返事なしの書き込みでまとめて書く（返事付きも受ける）
        s.addCharacteristic(ch(C_SIDE_RX, BluetoothGattCharacteristic.PROPERTY_WRITE | BluetoothGattCharacteristic.PROPERTY_WRITE_NO_RESPONSE,
                BluetoothGattCharacteristic.PERMISSION_WRITE_ENCRYPTED));
        return s;
    }

    private static BluetoothGattCharacteristic ch(UUID u, int props, int perms) {
        return new BluetoothGattCharacteristic(u, props, perms);
    }

    private void addNext() {
        BluetoothGattService s = toAdd.poll();
        if (s == null) {
            ready = true;
            Log.i(TAG, "BLE: 表を立てた（" + (shapePtp ? "タッチパッド付き" : "マウス") + "の形・Report Map " + map.length + " バイト・報告 " + table + "）");
            updateState();
            adoptConnected();
            startAdvertising();
            return;
        }
        boolean ok;
        try {
            ok = server.addService(s);
        } catch (RuntimeException e) {
            ok = false;
        }
        if (!ok) unsupported(Msg.t("bt.u_service", "n", name(s.getUuid())));
    }

    /** 表を立てた時にもう PC とつながっていた（アプリを開き直した等）: 覚えた通知の許しのある bond 済の相手なら、その相手にする。 */
    private void adoptConnected() {
        if (host != null) return;
        try {
            for (BluetoothDevice d : bm.getConnectedDevices(BluetoothProfile.GATT_SERVER)) {
                if (isBonded(d) && pinned != null && samePc(d, pinned) && remembered()) {
                    adopt(d, "表を立てた時にもうつながっていた固定した相手", true);
                    return;
                }
            }
        } catch (RuntimeException ignored) {
        }
    }

    /** 読まれた時に返す値（Android の GATT サーバーは値を自分で返さない＝ここで返す）。 */
    private byte[] valueOf(BluetoothGattCharacteristic c, int offset) {
        Hogp.Report r = reports.get(c);
        if (r != null) return reportValue(r, offset);
        UUID u = c.getUuid();
        if (C_REPORT_MAP.equals(u)) return map;
        if (C_HID_INFO.equals(u)) return Hogp.HID_INFO;
        if (C_PROTOCOL.equals(u)) return new byte[]{protocolMode};
        if (C_PNP.equals(u)) return Hogp.PNP_ID;
        if (C_MAKER.equals(u)) return "waai".getBytes(java.nio.charset.StandardCharsets.UTF_8);
        if (C_BATTERY.equals(u)) return new byte[]{(byte) batteryLevel()};
        return null;
    }

    /** Report を読まれた: 入力は全部離した形・LED は今の値・Feature は倍率／タッチパッドの値。 */
    private byte[] reportValue(Hogp.Report r, int offset) {
        if (r.type == Hogp.OUTPUT && r.id == Hid.KEYBOARD) return new byte[]{(byte) leds};
        if (r.type == Hogp.FEATURE && r.id == Hid.MOUSE) return new byte[]{(byte) feature};
        if (r.type == Hogp.FEATURE && shapePtp) {
            byte[] v = ptp.feature(r.id);
            if (r.id == Ptp.ID_HQA) hqaReplied = Msg.t("bt.hqa_read", "t", time(System.currentTimeMillis()), "off", String.valueOf(offset));
            if (v != null) return v;
        }
        return new byte[r.len];
    }

    private int batteryLevel() {
        BatteryManager b = (BatteryManager) ctx.getSystemService(Context.BATTERY_SERVICE);
        int v = b == null ? 100 : b.getIntProperty(BatteryManager.BATTERY_PROPERTY_CAPACITY);
        return v < 0 || v > 100 ? 100 : v;
    }

    // ---- 広告

    /** 画面が前でなくなってこれだけたったら広告を LOW_POWER に落とす。 */
    static final long BACK_LOW_MS = 60000;

    /** 「見つけてもらう」の 2 分は LOW_LATENCY・画面が前か前でなくなって 60 秒までは BALANCED・その後は LOW_POWER（電池）。 */
    private int wantMode() {
        long now = SystemClock.uptimeMillis();
        // 画面が前でつながっていない間は速め（Windows の bond 済みの機器への探しは粗い＝遅い広告だと見つけない見込み）。
        // 画面が前でなくなって BACK_LOW_MS まではふつう、その後はゆっくり（電池）。
        if (now < boostUntil || front) return AdvertiseSettings.ADVERTISE_MODE_LOW_LATENCY;
        if (now - backAt < BACK_LOW_MS) return AdvertiseSettings.ADVERTISE_MODE_BALANCED;
        return AdvertiseSettings.ADVERTISE_MODE_LOW_POWER;
    }

    static String modeName(int m) {
        return m == AdvertiseSettings.ADVERTISE_MODE_LOW_LATENCY ? Msg.t("bt.m_fast") : m == AdvertiseSettings.ADVERTISE_MODE_BALANCED ? Msg.t("bt.m_normal")
                : m == AdvertiseSettings.ADVERTISE_MODE_LOW_POWER ? Msg.t("bt.m_slow") : "?";
    }

    /** つなげる広告を出す（PC とつながっていない間だけ）。速さが同じでもう出しているなら何もしない。 */
    private void startAdvertising() {
        if (!wanted || server == null || !ready || host != null || adv == null) return;
        int mode = wantMode();
        if ((advertising || advPending) && mode == advMode) return;
        stopAdv();
        AdvertiseSettings st = new AdvertiseSettings.Builder()
                .setAdvertiseMode(mode)
                .setTxPowerLevel(mode == AdvertiseSettings.ADVERTISE_MODE_LOW_POWER ? AdvertiseSettings.ADVERTISE_TX_POWER_MEDIUM
                        : AdvertiseSettings.ADVERTISE_TX_POWER_HIGH)   // 試しと同じ強さ（ゆっくりの時だけ控える）
                .setConnectable(true)
                .setTimeout(0)
                .build();
        // 外見（0x03C2＝マウス）は Android の公開の作り（AdvertiseData）に口が無い＝サービス 0x1812 だけ。名前（スマホの Bluetooth の名前）は応答の方
        AdvertiseData data = new AdvertiseData.Builder().addServiceUuid(new ParcelUuid(S_HID)).setIncludeDeviceName(false).build();
        AdvertiseData scan = new AdvertiseData.Builder().setIncludeDeviceName(advName).build();
        advMode = mode;
        advPending = true;
        advCb = new AdvCb();
        try {
            adv.startAdvertising(st, data, scan, advCb);
        } catch (RuntimeException e) {
            advPending = false;
            advCb = null;
            advFailed(Msg.t("bt.adv_cant_start", "e", String.valueOf(e)));
        }
    }

    private void stopAdv() {
        AdvCb c = advCb;
        advCb = null;
        if (c != null && adv != null) {
            try {
                adv.stopAdvertising(c);
            } catch (RuntimeException ignored) {
            }
        }
        if (advertising) advNote = Msg.t("bt.adv_stopped", "t", time(System.currentTimeMillis()));
        advertising = false;
        advPending = false;
    }

    private void advFailed(String w) {
        advertising = false;
        advNote = time(System.currentTimeMillis()) + " " + w;
        advRetryAt = SystemClock.uptimeMillis() + ADV_RETRY_MS;
        Log.w(TAG, "BLE: 広告: " + w + "（" + ADV_RETRY_MS / 1000 + " 秒後に試し直す）");
        cb.changed();
    }

    /** 広告の呼び戻し（始めるたびに新しく作る＝止めた後に遅れて来た知らせを取り違えない）。 */
    private final class AdvCb extends AdvertiseCallback {
        @Override
        public void onStartSuccess(AdvertiseSettings s) {
            h.post(new Runnable() {
                public void run() {
                    if (advCb != AdvCb.this) return;
                    advPending = false;
                    advertising = true;
                    String m = modeName(advMode);
                    advNote = Msg.t("bt.adv_started", "t", time(System.currentTimeMillis()), "m", m + (advName ? "" : Msg.t("bt.adv_noname")));
                    Log.i(TAG, "BLE: 広告を始めた（" + m + "・サービス 0x1812" + (advName ? "・名前は電話の Bluetooth の名前" : "・名前なし") + "）");
                    cb.changed();
                }
            });
        }

        @Override
        public void onStartFailure(final int code) {
            h.post(new Runnable() {
                public void run() {
                    if (advCb != AdvCb.this) return;
                    advPending = false;
                    if (code == ADVERTISE_FAILED_ALREADY_STARTED) {
                        advertising = true;
                        return;
                    }
                    if (code == ADVERTISE_FAILED_DATA_TOO_LARGE && advName) {   // スマホの名前が長い＝名前なしで出し直す（名前は替えない）
                        advName = false;
                        advCb = null;
                        Log.i(TAG, "BLE: 電話の Bluetooth の名前が長くて広告に入らない＝名前なしで広告する");
                        startAdvertising();
                        return;
                    }
                    advCb = null;
                    advFailed(advReason(code));
                }
            });
        }
    }

    static String advReason(int code) {
        switch (code) {
            case AdvertiseCallback.ADVERTISE_FAILED_DATA_TOO_LARGE: return Msg.t("bt.af_large");
            case AdvertiseCallback.ADVERTISE_FAILED_TOO_MANY_ADVERTISERS: return Msg.t("bt.af_many");
            case AdvertiseCallback.ADVERTISE_FAILED_ALREADY_STARTED: return Msg.t("bt.af_started");
            case AdvertiseCallback.ADVERTISE_FAILED_INTERNAL_ERROR: return Msg.t("bt.af_internal");
            case AdvertiseCallback.ADVERTISE_FAILED_FEATURE_UNSUPPORTED: return Msg.t("bt.af_unsupported");
            default: return Msg.t("bt.af_code", "c", String.valueOf(code));
        }
    }

    /** 相手と決めてから、通知の許しが 0 のままこれだけたったらカードを出す。 */
    static final long CCCD_HINT_MS = 10000;
    /** bond が済むまで照らしを待つ上限（それでも bond しない相手は切る）。 */
    static final long VERIFY_MAX_MS = 30000;

    private final Runnable tickRun = new Runnable() {
        public void run() {
            if (!wanted || server == null || !ready) return;
            long now = SystemClock.uptimeMillis();
            BluetoothDevice d = host;
            if (d != null) {
                if (!verified && now - adoptedAt > VERIFY_MAX_MS) {
                    refuse(d, Msg.t("bt.r_bond_slow", "s", String.valueOf(VERIFY_MAX_MS / 1000)));
                } else if (cccd == 0 && now - adoptedAt > CCCD_HINT_MS && note == null) {
                    // Windows が覚えた GATT の並び（ほかの BLE のアプリ・スマホの再起動で替わる）と食い違うと、通知を入れに来ない
                    note = CCCD_HINT;
                    Log.w(TAG, "BLE: つながって " + CCCD_HINT_MS / 1000 + " 秒、通知の許しが 0 のまま＝" + CCCD_HINT);
                    cb.changed();
                }
                return;
            }
            if (!advertising && !advPending && now >= advRetryAt) startAdvertising();
            else if (advertising && wantMode() != advMode) startAdvertising();   // 速さを替える（画面・見つけてもらうの終わり・60 秒で LOW_POWER）
        }
    };

    // ---- つながり

    /** GATT サーバーの呼び戻し（表を立てるたびに新しく作る＝前の表の遅れた知らせを無視する）。全部 BLE のスレッドへ回す。 */
    private final class ServerCb extends BluetoothGattServerCallback {
        private final int gen;

        ServerCb(int gen) {
            this.gen = gen;
        }

        private void post(final Runnable r) {
            h.post(new Runnable() {
                public void run() {
                    if (gen == serverGen && server != null) r.run();
                }
            });
        }

        @Override
        public void onServiceAdded(final int status, final BluetoothGattService s) {
            post(new Runnable() {
                public void run() {
                    if (status != BluetoothGatt.GATT_SUCCESS) {
                        unsupported(Msg.t("bt.u_service", "n", name(s.getUuid())) + Msg.t("ra.in_paren", "s", String.valueOf(status)));
                        return;
                    }
                    addNext();
                }
            });
        }

        @Override
        public void onConnectionStateChange(final BluetoothDevice d, final int status, final int newState) {
            post(new Runnable() {
                public void run() {
                    onConn(d, status, newState);
                }
            });
        }

        @Override
        public void onCharacteristicReadRequest(final BluetoothDevice d, final int id, final int offset, final BluetoothGattCharacteristic c) {
            post(new Runnable() {
                public void run() {
                    if (!hidAccess(d, c)) {
                        server.sendResponse(d, id, BluetoothGatt.GATT_READ_NOT_PERMITTED, offset, null);
                        return;
                    }
                    respond(d, id, offset, valueOf(c, offset), "読む " + label(c));
                }
            });
        }

        @Override
        public void onDescriptorReadRequest(final BluetoothDevice d, final int id, final int offset, final BluetoothGattDescriptor desc) {
            post(new Runnable() {
                public void run() {
                    BluetoothGattCharacteristic c = desc.getCharacteristic();
                    if (!hidAccess(d, c)) {
                        server.sendResponse(d, id, BluetoothGatt.GATT_READ_NOT_PERMITTED, offset, null);
                        return;
                    }
                    Hogp.Report r = reports.get(c);
                    byte[] v = null;
                    if (D_REPORT_REF.equals(desc.getUuid()) && r != null) v = Hogp.ref(r);
                    else if (D_CCCD.equals(desc.getUuid())) v = r != null ? new byte[]{(byte) ((cccd & bit(r.id)) != 0 ? 1 : 0), 0}
                            : c == battery ? batteryCccd : c == sideTx ? new byte[]{(byte) (sideOn ? 1 : 0), 0} : null;
                    respond(d, id, offset, v, "読む 記述子 " + name(desc.getUuid()) + " of " + label(c));
                }
            });
        }

        @Override
        public void onDescriptorWriteRequest(final BluetoothDevice d, final int id, final BluetoothGattDescriptor desc,
                                             final boolean prepared, final boolean need, final int offset, final byte[] value) {
            post(new Runnable() {
                public void run() {
                    BluetoothGattCharacteristic c = desc.getCharacteristic();
                    int st = BluetoothGatt.GATT_SUCCESS;
                    if (!hidAccess(d, c)) {
                        st = BluetoothGatt.GATT_WRITE_NOT_PERMITTED;
                    } else if (D_CCCD.equals(desc.getUuid()) && value != null && value.length == 2 && offset == 0 && !prepared) {
                        Hogp.Report r = reports.get(c);
                        if (r != null) setCccd(r.id, (value[0] & 0x01) != 0);
                        else if (c == battery) batteryCccd = value.clone();
                        else if (c == sideTx) setSideOn((value[0] & 0x01) != 0);   // PC が自前の道を購読した・やめた
                        else st = BluetoothGatt.GATT_REQUEST_NOT_SUPPORTED;
                    } else {
                        st = BluetoothGatt.GATT_REQUEST_NOT_SUPPORTED;
                        Log.w(TAG, "BLE: 記述子への書き込みを断った: " + name(desc.getUuid()) + " " + hex(value) + " prepared=" + prepared + " offset=" + offset);
                    }
                    if (need) server.sendResponse(d, id, st, offset, value);
                }
            });
        }

        @Override
        public void onCharacteristicWriteRequest(final BluetoothDevice d, final int id, final BluetoothGattCharacteristic c,
                                                 final boolean prepared, final boolean need, final int offset, final byte[] value) {
            post(new Runnable() {
                public void run() {
                    int st;
                    if (!hidAccess(d, c)) st = BluetoothGatt.GATT_WRITE_NOT_PERMITTED;
                    else if (prepared || offset != 0) st = BluetoothGatt.GATT_REQUEST_NOT_SUPPORTED;
                    else st = written(c, value);
                    if (need) server.sendResponse(d, id, st, offset, value);
                }
            });
        }

        @Override
        public void onExecuteWrite(final BluetoothDevice d, final int id, boolean execute) {
            post(new Runnable() {
                public void run() {
                    server.sendResponse(d, id, BluetoothGatt.GATT_SUCCESS, 0, null);
                }
            });
        }

        @Override
        public void onNotificationSent(final BluetoothDevice d, final int status) {
            post(new Runnable() {
                public void run() {
                    sentDone(status);
                }
            });
        }

        @Override
        public void onMtuChanged(BluetoothDevice d, final int m) {
            post(new Runnable() {
                public void run() {
                    mtu = m;
                    Log.i(TAG, "BLE: MTU " + m);
                }
            });
        }

        /** 隠れた呼び戻し（公開の作りに無い・あれば呼ばれる）: 接続の間隔が替わった。 */
        @SuppressWarnings("unused")
        public void onConnectionUpdated(BluetoothDevice d, int iv, int latency, int timeout, int status) {
            noteInterval("サーバー側", iv, latency, timeout, status);
        }
    }

    private final BluetoothGattCallback clientCb = new BluetoothGattCallback() {
        @Override
        public void onConnectionStateChange(final BluetoothGatt g, final int status, final int newState) {
            h.post(new Runnable() {
                public void run() {
                    if (g != client) return;
                    if (newState == BluetoothProfile.STATE_CONNECTED) {
                        requestHigh("つなぎ返した（status " + status + "）");
                    } else if (newState == BluetoothProfile.STATE_DISCONNECTED) {
                        Log.i(TAG, "BLE: つなぎ返しが切れた（status " + status + "）");
                        closeClient();   // 閉じて空にする＝次につながった時につなぎ直せる
                    }
                }
            });
        }

        /** 隠れた呼び戻し（公開の作りに無い・あれば呼ばれる）＝requestConnectionPriority が効いたかの手がかり。 */
        @SuppressWarnings("unused")
        public void onConnectionUpdated(BluetoothGatt g, int iv, int latency, int timeout, int status) {
            noteInterval("つなぎ返し側", iv, latency, timeout, status);
        }
    };

    private void noteInterval(String side, int iv, int latency, int timeout, int status) {
        interval = String.format(Locale.ROOT, "%.2fms", iv * 1.25) + Msg.t("ra.in_paren", "s", "latency " + latency + Msg.t("usage.sep") + time(System.currentTimeMillis()));
        Log.i(TAG, "BLE: 接続の間隔（" + side + "）: " + String.format(Locale.ROOT, "%.2fms", iv * 1.25) + "・latency " + latency
                + "・timeout " + timeout * 10 + "ms・status " + status);
        cb.changed();
    }

    private void onConn(BluetoothDevice d, int status, int newState) {
        if (newState == BluetoothProfile.STATE_CONNECTED) {
            links++;
            BluetoothDevice cur = host;
            if (cur != null) {
                Log.i(TAG, "BLE: つながった（" + (cur.equals(d) ? "相手の2回目＝つなぎ返しの分" : "相手でない機器・そのまま") + "）: " + label(d));
                return;
            }
            // この知らせはスマホの LE のつながり全部に来る（他のアプリの時計・イヤホン等も）＝ここでは相手と決めない。
            // 決めるのは HID のサービスへ読み書きが来た時か、覚えた通知の許しのある bond 済の相手がつながった時だけ
            Log.i(TAG, "BLE: つながった（まだ相手と決めない）: " + label(d) + "（status " + status + "・bond " + bondName(bondState(d)) + "）");
            if (!isBonded(d)) seenUnbonded(d);   // このつながりの中で bond すれば「新しく結んだ相手」
            if (isBonded(d) && pinned != null && samePc(d, pinned) && remembered()) {
                adopt(d, "覚えていた通知の許しのある固定した相手", true);
                return;
            }
            // つなげる広告はつながると止まる（スマホの Bluetooth が止める）＝まだ相手でなければ出し直す（Windows はペアリングの前に一度つないで切る事がある）
            stopAdv();
            startAdvertising();
        } else if (newState == BluetoothProfile.STATE_DISCONNECTED) {
            bondingSeen.remove(d.getAddress().toUpperCase(Locale.ROOT));   // このつながりは終わった
            BluetoothDevice cur = host;
            if (cur == null) {
                Log.i(TAG, "BLE: 切れた（まだ相手と決めていない）: " + label(d) + "（status " + status + "）");
                startAdvertising();
                return;
            }
            if (!cur.equals(d)) {
                // 住所が替わって見える事がある（ランダムな住所→本当の住所）＝つながりの一覧に相手がもういなければ切れたとみなす
                try {
                    if (bm.getConnectedDevices(BluetoothProfile.GATT_SERVER).contains(cur)) return;
                } catch (RuntimeException ignored) {
                }
                Log.i(TAG, "BLE: 切れた知らせの住所 " + d.getAddress() + " が相手と違うが、相手がつながりの一覧にいない＝切れたとみなす");
            }
            lostHost(status);
        }
    }

    /**
     * HID のサービスの物への読み書きか（そうなら相手を決める・違う相手なら断る）。true＝この読み書きを受けてよい。
     * Device Information・電池は誰でも読める。HID の物は暗号化の許し＝ここに来た時はもう暗号化済み（Android が先に断ってペアリングさせる）。
     */
    private boolean hidAccess(BluetoothDevice d, BluetoothGattCharacteristic c) {
        if (c != null && c.getService() != null && S_SIDE.equals(c.getService().getUuid())) {
            // 自前の道は、HID で照らしの済んだ固定した相手（bond 済み）だけ＝ここでは相手を決めない（知らない相手に打たせない）
            BluetoothDevice cur = host;
            boolean ok = cur != null && cur.equals(d) && verified && isBonded(d);
            if (!ok) Log.w(TAG, "BLE: 自前の道への読み書きを断った（照らしの済んだ相手でない）: " + label(d));
            return ok;
        }
        if (c == null || c.getService() == null || !S_HID.equals(c.getService().getUuid())) return true;
        BluetoothDevice cur = host;
        if (cur == null) {
            if (!isBonded(d)) {
                // bond が済むまでは切らない・照らさない（bond の前は住所がランダムに見える事がある）。
                // 読み書きは受けるが送りはしない＝bond が済んだ知らせ（か次の読み書き）で照らす
                seenUnbonded(d);
                adopt(d, "HID へ読み書きが来た・bond がまだ＝照らしは bond の後", false);
                return true;
            }
            String w = judge(d);
            if (w != null) {
                refuse(d, w);
                return false;
            }
            adopt(d, "HID のサービスへ読み書きが来た", true);
            return host != null;   // 照らしで切ったら受けない
        }
        if (cur.equals(d)) {
            if (!verified && isBonded(d)) verifyHost();
            return host != null;   // 照らしで切ったら受けない
        }
        Log.w(TAG, "BLE: 相手でない機器の HID への読み書きを断った: " + label(d));
        return false;
    }

    /**
     * この機器を相手にしてよいか（null＝よい・ほかは切る訳）。
     * - 固定した相手があれば、その機器の今の住所・本当の住所（取れれば）・bond 済みの一覧の同じ機器のどれかが固定した住所と同じ時だけ。
     * - 固定した相手が無ければ、「見つけてもらう」の 2 分の間か、このつながりの中で新しく bond した相手だけ（前に bond した別の機器を勝手に固定しない）。
     */
    private String judge(BluetoothDevice d) {
        String p = pinned;
        if (p != null) {
            if (samePc(d, p)) return null;
            return Msg.t("bt.r_not_pinned", "p", String.valueOf(p), "a", d.getAddress(), "id", idText(d));
        }
        if (othersDevice(d)) return Msg.t("bt.r_other_pc", "a", d.getAddress());
        if (SystemClock.uptimeMillis() < boostUntil) return null;
        if (freshBond(d)) return null;
        return Msg.t("bt.r_unknown", "a", d.getAddress());
    }

    /** ほかの PC の相手に決めた機器か（切る時に「知らない相手」のカードを出さない）。 */
    private boolean othersDevice(BluetoothDevice d) {
        for (String t : others) if (samePc(d, t)) return true;
        return false;
    }

    /** 仮に決めた相手を照らす（bond が済んだ）。通れば固定・覚えた物を戻す・送り始める。通らなければ切る。 */
    private void verifyHost() {
        BluetoothDevice d = host;
        if (d == null || verified) return;
        String w = judge(d);
        if (w != null) {
            refuse(d, w);
            return;
        }
        finishVerify(d, "bond が済んだ");
    }

    /** 照らしが済んだ: 固定していなければ固定し（本当の住所が取れればそれで）、bond した相手の覚えた通知の許しと倍率を戻す。 */
    private void finishVerify(BluetoothDevice d, String how) {
        String id = identity(d);
        String a = id != null ? id : d.getAddress().toUpperCase(Locale.ROOT);
        String who = null, key = null;
        boolean stale = false;
        synchronized (peerLock) {
            if (pinned == null) {   // 相手が決まっていなかった＝この PC を固定する（⚙ の「相手を解く」で外せる）
                // 相手を当てた後に見ている PC が替わった（か当て直しの途中）なら固定しない＝前の PC の住所を今の PC の相手にしない
                if (PcStore.btMayPin(hostKey, ownerKey, asked, applied)) {
                    pinned = a;
                    who = owner;
                    key = ownerKey;
                } else {
                    stale = true;
                }
            }
        }
        if (stale) {
            refuse(d, Msg.t("bt.r_pin_changed"));
            return;
        }
        verified = true;
        bonded = isBonded(d);
        if (who != null) {
            cb.pinned(who, key, a);
            Log.i(TAG, "BLE: 相手が決まっていなかった＝" + a + " を固定した");
        }
        String p = pinned;
        if (bonded && p != null) {   // CCCD と倍率は固定した住所（本当の住所）で覚える
            // bond した相手は CCCD を書き直さない事が多い＝覚えた「入」を戻す（決まり: Core Vol3 Part G 3.3.3.3）。照らしの前に書かれた分は残す
            int m = 0;
            for (int i : Hogp.loadIds(prefs.getString(cccdKey(p), null))) if (inputs.containsKey(i)) m |= bit(i);
            if (m != 0 && cccd == 0) {
                cccd = m;
                Log.i(TAG, "BLE: 通知の許し（CCCD）: 覚えていた「入」を戻した（" + cccdText() + "）");
            } else if (cccd != 0) {
                rememberCccd();
            }
            int f = prefs.getInt(featKey(p), 0);
            if (featureAt != 0) {
                prefs.edit().putInt(featKey(p), feature).apply();
            } else if (f > 0 && Hid.featureFrom(new byte[]{(byte) f}) == f) {
                feature = f;
                featureRestored = true;
                Log.i(TAG, "BLE: 細かいホイールの倍率: 前のつなぎで Windows が書いた値（" + f + "）を戻した");
            }
        }
        Log.i(TAG, "BLE: 照らしが済んだ（" + how + "）: 来たアドレス " + d.getAddress() + "・本当のアドレス " + idText(d) + "・固定 " + p);
        updateState();
        cb.changed();
    }

    /** ok＝もう照らしが済んだ（bond 済みで固定した相手と分かった）。false＝bond を待って照らす（それまでは送らない）。 */
    private void adopt(BluetoothDevice d, String how, boolean ok) {
        closeClient();   // 前の相手へのつなぎ返しを残さない
        parked = false;   // 新しく決めた相手は今の PC の物
        host = d;
        hostKey = ownerKey;
        hostLabel = label(d);
        bonded = isBonded(d);
        verified = false;
        adoptedAt = SystemClock.uptimeMillis();
        note = null;
        stopAdv();
        queue.clear();
        inflight = false;
        inflightItem = null;
        inflightSide = null;
        setSideOn(false);   // 新しい相手は購読し直す
        cccd = 0;
        feature = 0;
        featureAt = 0;
        featureRestored = false;
        ptp.forget();
        interval = null;
        Log.i(TAG, "BLE: 相手と決めた: " + hostLabel + "（" + how + "・bond " + bondName(bondState(d)) + "・本当の住所 " + idText(d) + "）");
        if (ok) {
            finishVerify(d, how);
            if (host == null) return;   // 固定できずに切った＝つなぎ返さない
        }
        connectBack(d);
        h.removeCallbacks(statLog);
        h.postDelayed(statLog, STAT_MS);
        updateState();
        cb.changed();
    }

    /** 相手と決めない・切る（固定した相手と違う・照らしが通らない）。 */
    private void refuse(BluetoothDevice d, String w) {
        String a = d.getAddress().toUpperCase(Locale.ROOT);
        if (!othersDevice(d)) note = Msg.t("bt.note_refused", "a", a);
        refuseWhy = time(System.currentTimeMillis()) + " " + w;
        Log.i(TAG, "BLE: " + a + " を切る（" + w + "）");
        cancel(d);
        if (d.equals(host)) lostHost(-1);
        cb.changed();
    }

    /** このつながりの中で bond していない姿を見た（後で bond すれば「新しく結んだ相手」）。 */
    private void seenUnbonded(BluetoothDevice d) {
        long now = SystemClock.uptimeMillis();
        java.util.Iterator<Map.Entry<String, Long>> it = bondingSeen.entrySet().iterator();
        while (it.hasNext()) if (now - it.next().getValue() > FRESH_MS) it.remove();   // 古い物は捨てる
        bondingSeen.put(d.getAddress().toUpperCase(Locale.ROOT), now);
    }

    /** 新しく結んだと見る長さ。 */
    static final long FRESH_MS = 5 * 60000;
    /** 住所が替わって見える時の手がかり: 直前（60 秒の内）にどれかの機器が BONDING→BONDED になった（推測で足した逃げ道）。 */
    static final long FRESH_ANY_MS = 60000;

    /** このつながりの中で新しく bond した相手か（bond の前の姿を見た・か直前に bond が済んだ知らせがあった）。 */
    private boolean freshBond(BluetoothDevice d) {
        long now = SystemClock.uptimeMillis();
        Long at = bondingSeen.get(d.getAddress().toUpperCase(Locale.ROOT));
        if (at != null && now - at <= FRESH_MS) return true;
        // 推測: bond の前はランダムな住所・後は本当の住所で見え、上の記録と結べない事がある＝直前に bond が済んだ知らせがあれば通す
        return lastBondedAt > 0 && now - lastBondedAt <= FRESH_ANY_MS;
    }

    /**
     * 固定した住所 p と同じ PC か: 今の住所・本当の住所（取れるスマホだけ）・bond 済みの一覧にある p の機器と同じ機器、のどれか。
     * ★Android の公開の作りでは、ランダムな住所から本当の住所を引く口が Android 14 未満に無い（隠れた口を試すだけ・推測）。
     */
    private boolean samePc(BluetoothDevice d, String p) {
        if (p.equalsIgnoreCase(d.getAddress())) return true;
        String id = identity(d);
        if (id != null && p.equalsIgnoreCase(id)) return true;
        try {
            for (BluetoothDevice b : ad.getBondedDevices()) if (p.equalsIgnoreCase(b.getAddress()) && b.equals(d)) return true;
        } catch (RuntimeException ignored) {
        }
        return false;
    }

    private static java.lang.reflect.Method idMethod;
    private static boolean idTried;

    /** 本当の住所（Identity Address）。取れなければ null（隠れた口 getIdentityAddress を試す・スマホによって無い）。 */
    private static String identity(BluetoothDevice d) {
        try {
            if (!idTried) {
                idTried = true;
                idMethod = BluetoothDevice.class.getMethod("getIdentityAddress");
            }
            if (idMethod == null) return null;
            Object v = idMethod.invoke(d);
            return v instanceof String && !((String) v).isEmpty() ? ((String) v).toUpperCase(Locale.ROOT) : null;
        } catch (Exception | LinkageError e) {
            return null;
        }
    }

    private static String idText(BluetoothDevice d) {
        String id = identity(d);
        return id == null ? Msg.t("bt.id_none") : id;
    }

    private void cancel(BluetoothDevice d) {
        BluetoothGattServer s = server;
        if (s == null) return;
        try {
            s.cancelConnection(d);
        } catch (RuntimeException ignored) {
        }
    }

    private void lostHost(int status) {
        Log.i(TAG, "BLE: 切れた: " + hostLabel + "（status " + status + "）・" + sendNote());
        closeClient();
        hostGone();
        updateState();
        cb.changed();
        startAdvertising();     // 切れたら出し直す（PC のつなぎ直しを待つ）
    }

    /** 相手の印を下ろす（切れた・止めた）。列は捨てる＝押したまま切れても次のつなぎで押されない（PC は切れた時に全部離している）。 */
    private void hostGone() {
        host = null;
        hostLabel = null;
        bonded = false;
        verified = false;
        if (CCCD_HINT.equals(note)) note = null;
        cccd = 0;
        queue.clear();
        inflight = false;
        inflightItem = null;
        inflightSide = null;
        setSideOn(false);   // 切れた＝会話を閉じる
        h.removeCallbacks(stuckCheck);
        h.removeCallbacks(statLog);
        leds = 0;
        feature = 0;
        featureAt = 0;
        featureRestored = false;
        ptp.forget();   // Input Mode も Windows が書き直すまでマウスに戻す
        interval = null;
        mtu = 0;
    }

    private void connectBack(BluetoothDevice d) {
        if (client != null) return;
        try {
            client = d.connectGatt(ctx, false, clientCb, BluetoothDevice.TRANSPORT_LE);
        } catch (RuntimeException e) {
            Log.w(TAG, "BLE: つなぎ返せない: " + e);
        }
    }

    private void closeClient() {
        BluetoothGatt g = client;
        client = null;
        if (g == null) return;
        try {
            g.disconnect();
        } catch (RuntimeException ignored) {
        }
        try {
            g.close();
        } catch (RuntimeException ignored) {
        }
    }

    /** 接続の間隔を詰める頼み（7.5ms にはならない事が多い＝最後は Windows が決める・試しでは 15ms）。 */
    private void requestHigh(String why) {
        BluetoothGatt g = client;
        if (g == null) return;
        boolean ok;
        try {
            ok = g.requestConnectionPriority(BluetoothGatt.CONNECTION_PRIORITY_HIGH);
        } catch (RuntimeException e) {
            ok = false;
        }
        Log.i(TAG, "BLE: " + why + "・requestConnectionPriority(HIGH) " + (ok ? "受けた" : "断られた"));
    }

    /** 通知の許し（CCCD）の入り切り。 */
    private void setCccd(int id, boolean on) {
        int was = cccd, m = on ? was | bit(id) : was & ~bit(id);
        if (m == was) return;
        cccd = m;
        Log.i(TAG, "BLE: 通知の許し（CCCD）: " + reportName(id) + " " + (on ? "入" : "切") + "（今 " + cccdText() + "）");
        if (m != 0 && CCCD_HINT.equals(note)) note = null;   // カードを下ろす
        if (verified && bonded) rememberCccd();
        // 頼みはつないだ直後（ペアリング・読み取りの最中）だと断られやすい＝通知が入った時にもう一度
        if (was == 0 && m != 0) requestHigh("通知が入った");
        updateState();
        cb.changed();
    }

    /** Report・Protocol Mode・Control Point に書かれた。ATT の答えの番号を返す。 */
    private int written(BluetoothGattCharacteristic c, byte[] value) {
        Hogp.Report r = reports.get(c);
        UUID u = c.getUuid();
        if (C_SIDE_RX.equals(u)) {   // PC→スマホの行（合言葉・ok・選択肢）を今の会話へ（購読の無い間・会話の無い間は捨てる）
            io.github.kobaaiapps.waai.core.Pipe p = pipe;
            if (p != null && sideOn) {
                p.feed(value);
                // 読まれずに溢れた＝黙って欠かずに会話を閉じた（Link はつなぎ直して hello＝新しい会話）
                if (p.isClosed() && pipe == p) Log.w(TAG, "BLE: 自前の道: PC からの行が溢れた＝この会話を閉じてつなぎ直す");
            }
            return BluetoothGatt.GATT_SUCCESS;
        }
        if (r != null && r.type == Hogp.OUTPUT && r.id == Hid.KEYBOARD) {
            if (value != null && value.length > 0) setLeds(value[0]);
            return BluetoothGatt.GATT_SUCCESS;
        }
        if (r != null && r.type == Hogp.FEATURE && shapePtp && (r.id == Ptp.ID_MODE || r.id == Ptp.ID_SWITCH)) {   // Input Mode・Switch
            boolean ok = ptp.setFeature(r.id, value);
            Log.i(TAG, "BLE: タッチパッドの Feature " + r.id + " を書かれた: " + hex(value) + (ok ? "" : "（範囲の外＝断った）"));
            cb.changed();
            return ok ? BluetoothGatt.GATT_SUCCESS : ATT_VALUE_ERR;
        }
        if (r != null && r.type == Hogp.FEATURE && r.id == Hid.MOUSE) {   // Windows が Resolution Multiplier を書きに来た
            int v = Hid.featureFrom(value);
            if (v < 0) return ATT_VALUE_ERR;
            feature = v;
            featureAt = System.currentTimeMillis();
            featureRestored = false;
            String p = pinned;
            if (verified && bonded && p != null) prefs.edit().putInt(featKey(p), v).apply();   // 固定した住所で覚える
            Log.i(TAG, "BLE: 細かいホイールの倍率を書かれた: " + v);
            cb.changed();
            return BluetoothGatt.GATT_SUCCESS;
        }
        if (C_PROTOCOL.equals(u) && value != null && value.length >= 1 && (value[0] == 0 || value[0] == 1)) {
            protocolMode = value[0];
            Log.i(TAG, "BLE: Protocol Mode を書かれた: " + value[0] + (value[0] == 0 ? "（Boot＝報告の形は変えない）" : "（Report）"));
            return BluetoothGatt.GATT_SUCCESS;
        }
        if (C_CONTROL.equals(u)) {
            Log.i(TAG, "BLE: HID Control Point: " + hex(value) + "（0＝Suspend・1＝Exit Suspend）");
            return BluetoothGatt.GATT_SUCCESS;
        }
        Log.w(TAG, "BLE: 書き込みを断った: " + label(c) + " " + hex(value));
        return BluetoothGatt.GATT_REQUEST_NOT_SUPPORTED;
    }

    private void respond(BluetoothDevice d, int id, int offset, byte[] v, String what) {
        BluetoothGattServer s = server;
        if (s == null) return;
        if (v == null) {
            Log.w(TAG, "BLE: " + what + ": 知らない物");
            s.sendResponse(d, id, BluetoothGatt.GATT_READ_NOT_PERMITTED, offset, null);
            return;
        }
        if (offset > v.length) {
            s.sendResponse(d, id, BluetoothGatt.GATT_INVALID_OFFSET, offset, null);
            return;
        }
        if (offset == 0) Log.i(TAG, "BLE: " + what + "（" + v.length + " バイト）");
        s.sendResponse(d, id, BluetoothGatt.GATT_SUCCESS, offset, Arrays.copyOfRange(v, offset, v.length));
    }

    private final BroadcastReceiver rx = new BroadcastReceiver() {
        @Override
        public void onReceive(Context c, Intent i) {   // BLE のスレッドで届く（registerReceiver の handler）
            String a = i.getAction();
            if (BluetoothAdapter.ACTION_STATE_CHANGED.equals(a)) {
                int s = i.getIntExtra(BluetoothAdapter.EXTRA_STATE, BluetoothAdapter.ERROR);
                if (s == BluetoothAdapter.STATE_ON) {
                    Log.i(TAG, "BLE: 電話の Bluetooth が入った");
                    if (wanted) begin();
                } else if (s == BluetoothAdapter.STATE_TURNING_OFF || s == BluetoothAdapter.STATE_OFF) {
                    if (server != null) Log.i(TAG, "BLE: 電話の Bluetooth が切れる＝表を外す");
                    teardown();
                    if (wanted) set(State.OFF);
                }
            } else if (BluetoothDevice.ACTION_BOND_STATE_CHANGED.equals(a)) {
                BluetoothDevice d = i.getParcelableExtra(BluetoothDevice.EXTRA_DEVICE);
                int st = i.getIntExtra(BluetoothDevice.EXTRA_BOND_STATE, BluetoothDevice.ERROR);
                int prev = i.getIntExtra(BluetoothDevice.EXTRA_PREVIOUS_BOND_STATE, BluetoothDevice.ERROR);
                if (d == null) return;
                Log.i(TAG, "BLE: bond: " + label(d) + " " + bondName(prev) + " → " + bondName(st) + "（本当の住所 " + idText(d) + "）");
                if (st == BluetoothDevice.BOND_BONDING) {
                    seenUnbonded(d);   // このつながりの中で結び始めた
                    bondStarted = true;
                }
                if (st == BluetoothDevice.BOND_BONDED && prev == BluetoothDevice.BOND_BONDING && bondStarted) lastBondedAt = SystemClock.uptimeMillis();
                BluetoothDevice cur = host;
                if (cur != null && cur.equals(d)) {
                    bonded = st == BluetoothDevice.BOND_BONDED;
                    if (bonded && !verified) {
                        verifyHost();   // bond が済んだ＝ここで照らす（通れば覚えた物も書く）
                    } else if (bonded) {
                        rememberCccd();
                        if (featureAt != 0 && pinned != null) prefs.edit().putInt(featKey(pinned), feature).apply();
                    }
                    cb.changed();
                }
                if (st == BluetoothDevice.BOND_NONE) {   // 外された相手の覚えは捨てる（来た住所でも本当の住所でも）
                    String id = identity(d);
                    SharedPreferences.Editor e = prefs.edit().remove(cccdKey(d.getAddress())).remove(featKey(d.getAddress()));
                    if (id != null) e.remove(cccdKey(id)).remove(featKey(id));
                    e.apply();
                }
            }
        }
    };

    /** 今の通知の許しを、固定した住所（本当の住所）で覚える（照らしが済んだ bond 済の相手だけ）。 */
    private void rememberCccd() {
        String p = pinned;
        if (p == null || !verified) return;
        List<Integer> ids = new ArrayList<>();
        int m = cccd;
        for (int id = 1; id < 32; id++) if ((m & bit(id)) != 0) ids.add(id);
        if (ids.isEmpty()) prefs.edit().remove(cccdKey(p)).apply();
        else prefs.edit().putString(cccdKey(p), Hogp.saveIds(ids)).apply();
    }

    /** 固定した相手の通知の許しを覚えているか。 */
    private boolean remembered() {
        String p = pinned;
        return p != null && !Hogp.loadIds(prefs.getString(cccdKey(p), null)).isEmpty();
    }

    private static String cccdKey(String addr) {
        return "cccd_" + addr.toUpperCase(Locale.ROOT);
    }

    private static String featKey(String addr) {
        return "feat_" + addr.toUpperCase(Locale.ROOT);
    }

    private void setLeds(byte b) {
        leds = b & 0xFF;
        cb.leds(leds);
    }

    // ---- 送り（列から1通ずつ・onNotificationSent を待つ）

    private void kick() {
        if (kicked.compareAndSet(false, true)) h.post(pumpRun);
    }

    private final Runnable pumpRun = new Runnable() {
        public void run() {
            kicked.set(false);
            pump();
        }
    };

    private final Runnable stuckCheck = new Runnable() {
        public void run() {
            pump();
        }
    };

    private void pump() {
        BluetoothDevice d = host;
        BluetoothGattServer s = server;
        if (d == null || s == null) return;
        long now = SystemClock.uptimeMillis();
        if (inflight) {
            if (now - inflightAt < STUCK_MS) return;
            stuck++;
            stuckAt = System.currentTimeMillis();
            Hogp.Item was = inflightItem;
            inflight = false;
            inflightItem = null;
            inflightSide = null;   // 自前の道の1通は届いたか分からない＝送り直さない（行が崩れたら PC が切って会話をやり直す）
            // 離す報告は届いたか分からないまま捨てない＝頭へ戻してもう一度送る（同じ離すが2回届いても害は無い）
            if (was != null && was.release) queue.pushFront(was);
            Log.w(TAG, "BLE: 送りの詰まり: onNotificationSent が " + STUCK_MS + "ms 来ない＝次を送る（列 " + queue.size() + "・" + stuck + " 回目"
                    + (was != null && was.release ? "・離す報告なので送り直す" : "") + "）");
            cb.changed();
        }
        for (;;) {
            if (sideTurn && sendSide(s, d, now)) {   // HID と交互（動かし続けても自前の道の字が止まらない）
                sideTurn = false;
                return;
            }
            Hogp.Item it = queue.poll();
            if (it == null) {
                sendSide(s, d, now);
                return;
            }
            BluetoothGattCharacteristic c = inputs.get(it.id);
            if (c == null || (cccd & bit(it.id)) == 0) {   // PC がその報告の通知を切った（積んだ後に）
                skipped++;
                if (it.release) lostRelease(it, "通知の許しが切れていた");
                continue;
            }
            if (notify(s, d, c, it.data())) {
                inflight = true;
                inflightItem = it;
                inflightSide = null;
                inflightAt = now;
                sideTurn = true;
                sent++;
                h.removeCallbacks(stuckCheck);
                h.postDelayed(stuckCheck, STUCK_MS);
                return;
            }
            fails++;
            retry(it);
            return;
        }
    }

    /**
     * 送れなかった1通を頭へ戻し、少し置いて試し直す（RETRIES 回まで・それでも駄目なら捨てて数える）。
     * 離す報告はつながっている間は捨てずに試し続ける（RETRIES 回の後は間を RETRY_SLOW_MS に延ばす）。切れたら列ごと捨てる＝PC が離す。
     */
    private void retry(Hogp.Item it) {
        ++it.tries;
        long wait = RETRY_MS;
        if (it.tries < RETRIES) {
            queue.pushFront(it);
        } else if (it.release) {
            queue.pushFront(it);
            wait = RETRY_SLOW_MS;
            if (it.tries == RETRIES) Log.w(TAG, "BLE: 離す報告を " + RETRIES + " 回送れない＝捨てずに " + RETRY_SLOW_MS + "ms ごとに試し続ける（" + reportName(it.id) + "）");
        } else {
            lost++;
            Log.w(TAG, "BLE: 通知を " + RETRIES + " 回送れずに捨てた（" + reportName(it.id) + "）");
        }
        h.removeCallbacks(pumpRun);
        kicked.set(false);
        h.postDelayed(pumpRun, wait);
    }

    /** 離す報告を送れずに捨てた（通知の許しが切れていた等）＝Out に知らせ、tick で全部離すを送り直させる。 */
    private void lostRelease(Hogp.Item it, String w) {
        lost++;
        releaseLost.set(true);
        Log.w(TAG, "BLE: 離す報告を捨てた（" + reportName(it.id) + "・" + w + "）＝Out が離し直す");
    }

    private void sentDone(int status) {
        Hogp.Item it = inflightItem;
        byte[] sd = inflightSide;
        inflight = false;
        inflightItem = null;
        inflightSide = null;
        h.removeCallbacks(stuckCheck);
        // 0x8F（GATT_CONNECTION_CONGESTED）は送れている＝失敗に数えない（試しと同じ）
        if (status != BluetoothGatt.GATT_SUCCESS && status != BluetoothGatt.GATT_CONNECTION_CONGESTED) {
            fails++;
            if (it != null) {
                retry(it);   // 消えたのが「離す」でも押したままにしない
                return;
            }
            if (sd != null) {   // 自前の道の1通は届いていない＝頭へ戻して少し置いて送り直す
                sideFront(sd);
                h.removeCallbacks(pumpRun);
                kicked.set(false);
                h.postDelayed(pumpRun, RETRY_MS);
                return;
            }
        }
        pump();
    }

    private void sideFront(byte[] b) {
        synchronized (sideQ) {
            sideQ.addFirst(b);
            sideBytes += b.length;
        }
    }

    /**
     * 自前の道の列から MTU に入るだけ取って TX の通知で送る（BLE のスレッド）。送った・試し直しを頼んだら true（この回の番を使った）。
     * 通知の中身は MTU−3 バイトまで（PC が MTU を広げなければ 20 バイト）＝行は何通かに分かれ、PC が改行でつなぐ。
     */
    private boolean sendSide(BluetoothGattServer s, BluetoothDevice d, long now) {
        BluetoothGattCharacteristic c = sideTx;
        if (c == null || !sideOn) return false;
        int max = Math.max(20, Math.min((mtu > 0 ? mtu : 23) - 3, 509));
        byte[] chunk;
        synchronized (sideQ) {
            byte[] b = sideQ.poll();
            if (b == null) return false;
            if (b.length > max) {
                chunk = Arrays.copyOf(b, max);
                sideQ.addFirst(Arrays.copyOfRange(b, max, b.length));
            } else {
                chunk = b;
            }
            sideBytes -= chunk.length;
        }
        if (notify(s, d, c, chunk)) {
            inflight = true;
            inflightItem = null;
            inflightSide = chunk;
            inflightAt = now;
            sideSent++;
            h.removeCallbacks(stuckCheck);
            h.postDelayed(stuckCheck, STUCK_MS);
            return true;
        }
        fails++;
        sideFront(chunk);
        h.removeCallbacks(pumpRun);
        kicked.set(false);
        h.postDelayed(pumpRun, RETRY_SLOW_MS);
        return true;
    }

    private static boolean notify(BluetoothGattServer s, BluetoothDevice d, BluetoothGattCharacteristic c, byte[] v) {
        try {
            if (Build.VERSION.SDK_INT >= 33) return s.notifyCharacteristicChanged(d, c, false, v) == BluetoothStatusCodes.SUCCESS;
            c.setValue(v);
            return s.notifyCharacteristicChanged(d, c, false);
        } catch (RuntimeException e) {
            Log.w(TAG, "BLE: 通知の失敗: " + e);
            return false;
        }
    }

    /** つながっている間、送りの数を logcat に（変わった時だけ・実機で数を見る）。 */
    private final Runnable statLog = new Runnable() {
        public void run() {
            if (host == null) return;
            if (sent != loggedSent) {
                Log.i(TAG, "BLE: 送り: " + sendNote());
                loggedSent = sent;
            }
            h.postDelayed(this, STAT_MS);
        }
    };

    // ---- 小物

    private void updateState() {
        if (!wanted || server == null || !ready) return;
        if (host == null) set(State.READY);
        else if (cccd == 0 || !verified) set(State.CONNECTING);
        else set(State.CONNECTED);
    }

    private void set(State s) {
        if (state == s) return;
        state = s;
        cb.changed();
    }

    static int bit(int id) {
        return id > 0 && id < 32 ? 1 << id : 0;
    }

    private String cccdText() {
        List<Hogp.Report> t = table;
        if (t == null) return "―";
        StringBuilder b = new StringBuilder();
        for (Hogp.Report r : t) {
            if (r.type != Hogp.INPUT) continue;
            if (b.length() > 0) b.append(Msg.t("usage.sep"));
            b.append(reportName(r.id)).append((cccd & bit(r.id)) != 0 ? Msg.t("bt.cccd_on") : Msg.t("bt.cccd_off"));
        }
        return b.toString();
    }

    static String reportName(int id) {
        return id == Hid.KEYBOARD ? Msg.t("bt.rep_key") : id == Hid.MOUSE ? Msg.t("bt.rep_mouse") : id == Ptp.ID_INPUT ? Msg.t("bt.rep_pad") : Msg.t("bt.rep_id", "id", String.valueOf(id));
    }

    private String label(BluetoothGattCharacteristic c) {
        Hogp.Report r = reports.get(c);
        return r != null ? "Report " + r : name(c.getUuid());
    }

    private static int bondState(BluetoothDevice d) {
        try {
            return d.getBondState();
        } catch (SecurityException e) {
            return BluetoothDevice.ERROR;
        }
    }

    private static boolean isBonded(BluetoothDevice d) {
        return bondState(d) == BluetoothDevice.BOND_BONDED;
    }

    private static String label(BluetoothDevice d) {
        String n = null;
        try {
            n = d.getName();
        } catch (SecurityException ignored) {
            // 許しが無い
        }
        return (n == null ? "" : n + " ") + d.getAddress();
    }

    static String bondName(int s) {
        switch (s) {
            case BluetoothDevice.BOND_NONE: return Msg.t("bt.bond_none");
            case BluetoothDevice.BOND_BONDING: return Msg.t("bt.bond_ing");
            case BluetoothDevice.BOND_BONDED: return Msg.t("bt.bond_done");
            default: return "?" + s;
        }
    }

    static String name(UUID u) {
        String s = u.toString();
        return s.endsWith("-0000-1000-8000-00805f9b34fb") ? "0x" + s.substring(4, 8).toUpperCase(Locale.ROOT) : s;
    }

    static String hex(byte[] v) {
        if (v == null) return "null";
        StringBuilder b = new StringBuilder();
        for (byte x : v) b.append(String.format(Locale.ROOT, "%02x", x));
        return b.toString();
    }

    private static String time(long at) {
        return io.github.kobaaiapps.waai.core.When.clockSec(at, java.util.TimeZone.getDefault());
    }
}
