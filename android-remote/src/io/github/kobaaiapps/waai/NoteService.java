package io.github.kobaaiapps.waai;

import io.github.kobaaiapps.waai.core.Msg;
import android.Manifest;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.content.pm.ServiceInfo;
import android.net.ConnectivityManager;
import android.net.Network;
import android.net.NetworkCapabilities;
import android.net.NetworkRequest;
import android.os.Build;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import android.os.PowerManager;
import android.os.SystemClock;

import java.io.IOException;
import java.net.Socket;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

import io.github.kobaaiapps.waai.core.Addrs;
import io.github.kobaaiapps.waai.core.Note;
import io.github.kobaaiapps.waai.core.NoteOpen;
import io.github.kobaaiapps.waai.core.NoteState;
import io.github.kobaaiapps.waai.core.NoteWatch;
import io.github.kobaaiapps.waai.core.PcStore;

/**
 * アプリの通知。画面が前にない間も、PC のサーバーへ「監視専用の接続」（最初の行 notify 1・
 * サーバー）を張り、許可待ち・返事待ち・止まった・ログイン切れを Android の通知で出す。設計は計画「アプリの通知の設計」。
 * - 前面のサービス（connectedDevice・ごく小さい常駐の通知）で動く＝電池の最適化（Doze）の除外が要る（⚙ の「通知」のボタン）。
 * - 画面が前に出ている間も監視は止めない。黙らせるのは今開いている会話（同じ PC・同じ lid）の通知だけ（NoteOpen.suppress・未読の印だけ）
 *   ＝別の会話・別の PC の許可待ちは画面を開いていても知らせる（前は画面が前の間は監視ごと止めていた）。
 *   決めは NoteState.apply（画面の様子は pushView で渡す・出さない物は音の数えを進めない）・同じ PC を見ている間の許可待ち・返事待ちは音なし・
 *   会話を開いたら出ているその会話の通知を消す（NoteState.hide）。
 * - 押すとその PC のその会話を開く（PC のカードと lid を Intent に載せる・PendingIntent は会話ごとに別・画面は NoteOpen.Pending で進める）。
 * - 監視するのは「サーバーが notify を言った」と分かっている PC だけ（古いサーバーに notify を送ると画面の接続を蹴るため・RemoteService が caps で覚える）。
 * - 通知に載せるのは見出しと会話の名前だけ（本文・問いの中身・道具の入力は PC からも来ない）・ロック画面では中身を伏せる。
 * - 外へ受け付ける口は無い（サーバーへ出て行く接続だけ・tailnet か家・拠点の網）。
 */
public final class NoteService extends Service {
    static final String PREFS = "note";
    static final String KEY_ON = "on", KEY_STATE = "state", CAP = "cap.", KEY_ASKED = "asked", KEY_LATER = "noteLater";   // asked＝通知の許可の画面を出した・later＝案内で「あとで」（画面はまだ出していない）
    private static final String CH_FG = "note_fg", CH_ALERT = "note_alert", CH_QUIET = "note_quiet", GROUP = "waai_notes";
    private static final int ID_FG = 4301;
    private static final String SUMMARY_TAG = "summary";
    /** 利用者が通知を払った（スワイプ・すべて消去）＝払った印を覚えて、同じ問いでは出し直さない（setDeleteIntent で自分の監視へ）。 */
    static final String ACTION_DISMISS = "io.github.kobaaiapps.waai.NOTE_DISMISS";
    private static final String EXTRA_PC = "pc", EXTRA_KEY = "key";

    static volatile NoteService inst;
    private static volatile boolean frontNow;
    private static volatile String viewPc, viewLid;   // 画面が今開いている会話（PC のカード・lid・一覧なら lid は null）

    private final Handler h = new Handler(Looper.getMainLooper());
    private SharedPreferences prefs;
    private NotificationManager nm;
    private ConnectivityManager cm;
    private final NoteState st = new NoteState();
    private NoteWatch watch;
    private volatile Network wifiNet, vpnNet;
    private final Map<String, String> labels = new java.util.concurrent.ConcurrentHashMap<>();   // 主のスレッド（syncRun）が書き、Link のスレッド（通知を出す）が読む

    // ---- 呼び出し口（RemoteService・画面・起動の受け）

    /** 監視の入切（⚙・既定は入）。 */
    static boolean enabled(Context c) {
        return c.getSharedPreferences(PREFS, MODE_PRIVATE).getBoolean(KEY_ON, true);
    }

    static boolean permitted(Context c) {
        return Build.VERSION.SDK_INT < 33 || c.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED;
    }

    /** その PC のサーバーが notify を言った（つながった時に RemoteService が呼ぶ）＝覚えて、要れば監視を起こす。 */
    static void cap(Context c, String pcId) {
        SharedPreferences sp = c.getSharedPreferences(PREFS, MODE_PRIVATE);
        if (!sp.getBoolean(CAP + pcId, false)) sp.edit().putBoolean(CAP + pcId, true).apply();
        refresh(c);
    }

    /** その PC のサーバーが notify を言わなかった（古い版へ戻した等）＝覚えを消して、断られ続けないようにする。 */
    static void uncap(Context c, String pcId) {
        SharedPreferences sp = c.getSharedPreferences(PREFS, MODE_PRIVATE);
        if (sp.getBoolean(CAP + pcId, false)) {
            sp.edit().remove(CAP + pcId).apply();
            refresh(c);
        }
    }

    /** カードの替わり・入切・起動の後: 監視する物があれば起こし、無ければ止める。 */
    static void refresh(Context c) {
        Context a = c.getApplicationContext();
        NoteService s = inst;
        if (!enabled(a) || !permitted(a) || targets(a, null).isEmpty()) {
            if (s != null) {
                s.h.post(s.stopRun);
            } else if (!enabled(a)) {   // サービスが居ない時に切にした＝出ている通知と覚えも片付ける
                SharedPreferences sp = a.getSharedPreferences(PREFS, MODE_PRIVATE);
                if (sp.getString(KEY_STATE, null) != null) {
                    sp.edit().remove(KEY_STATE).apply();
                    NotificationManager m = a.getSystemService(NotificationManager.class);
                    if (m != null) m.cancelAll();
                }
            }
            return;
        }
        if (s != null) {
            s.h.post(s.syncRun);
            return;
        }
        try {
            a.startForegroundService(new Intent(a, NoteService.class));
        } catch (RuntimeException e) {   // 裏から起こせない（Android 12 以降の決まり）＝次に画面を開いた時に起こす
            android.util.Log.w("remote", "気づきの見張りを起こせない: " + e);
        }
    }

    /** 画面が前に出た・離れた（RemoteService.setFront から）。監視は止めない（前の間は開いている会話の通知だけ出さない）。 */
    static void front(boolean f) {
        frontNow = f;
        pushView();
    }

    /** 画面が今開いている会話（pc＝PC のカード・lid＝null なら一覧）。画面が描くたびに呼ぶ（変わった時だけ担当へ渡す）。 */
    static void viewing(String pc, String lid) {
        if (eq(pc, viewPc) && eq(lid, viewLid)) return;
        viewPc = pc;
        viewLid = lid;
        pushView();
    }

    private static boolean eq(String a, String b) {
        return a == null ? b == null : a.equals(b);
    }

    /**
     * 画面の様子を NoteState へ（出さない・音なしの決めは NoteState.apply）。前で会話を開いた＝その会話の出ている通知を消す。
     * サービスが居ない間は覚えるだけ（onCreate で渡す）。
     */
    private static void pushView() {
        final NoteService s = inst;
        if (s == null) return;
        final boolean f = frontNow;
        final String pc = viewPc, lid = viewLid;
        s.st.view(f, pc, lid);
        if (f && lid != null) {
            s.h.post(new Runnable() {
                public void run() {
                    s.apply(s.st.hide(pc, lid));
                }
            });
        }
    }

    /** その PC・その会話の通知を出している（通知から来た行き先の確かめ＝ほかのアプリが作った行き先でつなぎ替えない）。 */
    static boolean posted(Context c, String pc, String lid) {
        NoteService s = inst;
        if (s != null) return s.st.hasConv(pc, lid);
        NoteState t = new NoteState();   // サービスが居ない（落ちた後に押した）＝覚えから
        t.load(c.getSharedPreferences(PREFS, MODE_PRIVATE).getString(KEY_STATE, null));
        return t.hasConv(pc, lid);
    }

    /** 設定の画面に出す一言（通知を受信している PC の数・止まっている理由）。 */
    static String status(Context c) {
        if (!enabled(c)) return Msg.t("set.off");
        if (!permitted(c)) return Msg.t("ns.no_permit");
        int n = targets(c, null).size();
        if (n == 0) return Msg.t("ns.idle");
        NoteService s = inst;
        return Msg.n(s == null ? "ns.on_notyet" : "ns.on_recv", n);
    }

    // ---- 監視する PC の並び

    /** サーバーが notify を言った PC だけ。net が null なら網は見ない（数えるだけ）。 */
    static List<NoteWatch.Target> targets(Context c, NoteService s) {
        SharedPreferences sp = c.getSharedPreferences(PREFS, MODE_PRIVATE);
        List<NoteWatch.Target> out = new ArrayList<>();
        boolean wifi = s == null || s.wifiNet != null, vpn = s == null || s.vpnNet != null;
        PcStore.Main m = PairReceiver.load(c.getSharedPreferences(PairReceiver.PREFS, MODE_PRIVATE));
        if (m.has() && sp.getBoolean(CAP + PcStore.MAIN, false) && m.asPc() != null && m.key != null && m.pin != null) {
            List<Addrs.Cand> cs = Addrs.order(PcStore.told(m), m.pc, null, wifi, vpn);
            out.add(new NoteWatch.Target(PcStore.MAIN, PcStore.label(m.asPc()), m.dev, m.key, m.port, m.pin, cs));
        }
        List<PcStore.Pc> l = PcStore.load(c.getSharedPreferences(PairPcReceiver.PREFS, MODE_PRIVATE).getString(PairPcReceiver.KEY_LIST, null));
        for (PcStore.Pc p : l) {
            if (!sp.getBoolean(CAP + p.id, false)) continue;
            List<Addrs.Cand> cs = Addrs.order(PcStore.told(p), p.pc, null, wifi, vpn);
            out.add(new NoteWatch.Target(p.id, PcStore.label(p), p.dev, p.key, p.port, p.pin, cs));
        }
        return out;
    }

    // ---- サービス

    private final Runnable syncRun = new Runnable() {
        public void run() {
            if (watch == null) return;
            List<NoteWatch.Target> t = targets(NoteService.this, NoteService.this);
            labels.clear();
            for (NoteWatch.Target x : t) labels.put(x.id, x.label);
            watch.sync(t);
            fg(t.size());
        }
    };
    private final Runnable stopRun = new Runnable() {
        public void run() {
            if (watch != null) watch.stop();
            stopForeground(STOP_FOREGROUND_REMOVE);
            stopSelf();
        }
    };

    @Override
    public void onCreate() {
        super.onCreate();
        Lang.apply(this);   // 言葉の選び（通知の字）
        inst = this;
        prefs = getSharedPreferences(PREFS, MODE_PRIVATE);
        nm = getSystemService(NotificationManager.class);
        cm = (ConnectivityManager) getSystemService(CONNECTIVITY_SERVICE);
        // 分類の ID（CH_*）は変えない（変えると端末の通知の設定が消える）＝名前と説明だけ
        nm.createNotificationChannel(chan(CH_FG, Msg.t("ns.ch_fg"), Msg.t("ns.ch_fg_d"), NotificationManager.IMPORTANCE_MIN));
        nm.createNotificationChannel(chan(CH_ALERT, Msg.t("ns.ch_alert"), Msg.t("ns.ch_alert_d"), NotificationManager.IMPORTANCE_HIGH));
        nm.createNotificationChannel(chan(CH_QUIET, Msg.t("ns.ch_quiet"), Msg.t("ns.ch_quiet_d"), NotificationManager.IMPORTANCE_LOW));
        st.load(prefs.getString(KEY_STATE, null));   // 落ちて戻っても同じ物を鳴らし直さない
        st.view(frontNow, viewPc, viewLid);   // サービスが居ない間に置かれた画面の様子
        watch = new NoteWatch(new NoteWatch.Net() {
            public Socket raw(Addrs.Cand c) throws IOException {
                Network n = c.ts() ? vpnNet : wifiNet;
                if (n == null) throw new IOException(c.ts() ? "no vpn" : "no wifi");
                Socket s = new Socket();
                try {
                    n.bindSocket(s);   // その網に結ぶ（ネットの無い Wi-Fi でモバイル回線へ流れない）
                } catch (IOException e) {
                    s.close();
                    throw e;
                }
                return s;
            }
        }, st, new NoteWatch.Sink() {
            public void acts(List<NoteState.Act> a) {
                apply(a);
            }
        });
        // 画面オフの間は ping・つなぎ直しの間を延ばす（NoteWatch.asleep）・オンとオフの境で数えを記録に出す
        PowerManager pm = getSystemService(PowerManager.class);
        screen(pm == null || pm.isInteractive(), true);
        IntentFilter sf = new IntentFilter(Intent.ACTION_SCREEN_OFF);
        sf.addAction(Intent.ACTION_SCREEN_ON);
        registerReceiver(screenRx, sf);
        try {
            cm.registerNetworkCallback(new NetworkRequest.Builder().addTransportType(NetworkCapabilities.TRANSPORT_WIFI).build(), netCb);
        } catch (RuntimeException ignored) {
        }
        try {
            cm.registerNetworkCallback(new NetworkRequest.Builder().addTransportType(NetworkCapabilities.TRANSPORT_VPN)
                    .removeCapability(NetworkCapabilities.NET_CAPABILITY_NOT_VPN).build(), vpnCb);
        } catch (RuntimeException ignored) {
        }
    }

    @Override
    public int onStartCommand(Intent i, int flags, int id) {
        if (i != null && ACTION_DISMISS.equals(i.getAction())) {   // 払われた通知を覚える（外から来た形の外の物は受けない）
            String dpc = i.getStringExtra(EXTRA_PC), dkey = i.getStringExtra(EXTRA_KEY);
            if (dpc != null && dkey != null && dkey.length() <= 200) {
                apply(st.dismiss(dpc, dkey));
                prefs.edit().putString(KEY_STATE, st.export()).apply();
            }
        }
        try {
            fg(targets(this, this).size());
        } catch (RuntimeException e) {   // 裏から前面にできない＝止まる（次に画面を開いた時に起こす）
            android.util.Log.w("remote", "気づきの見張り: 前面にできない " + e);
            stopSelf();
            return START_NOT_STICKY;
        }
        if (!enabled(this) || !permitted(this)) {
            h.post(stopRun);
            return START_NOT_STICKY;
        }
        h.post(syncRun);   // 画面が前の間も張る（開いている会話の通知だけ出さない）
        return START_STICKY;
    }

    private static NotificationChannel chan(String id, String name, String desc, int importance) {
        NotificationChannel ch = new NotificationChannel(id, name, importance);
        ch.setDescription(desc);
        return ch;
    }

    private void fg(int n) {
        PendingIntent pi = PendingIntent.getActivity(this, 2, new Intent(this, RemoteActivity.class), PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        Notification no = new Notification.Builder(this, CH_FG)
                .setSmallIcon(R.drawable.ic_notify)
                .setContentTitle(Msg.t("ns.fg_title"))
                .setContentText(Msg.n("ns.fg_text", n))
                .setContentIntent(pi)
                .setOngoing(true)
                .setVisibility(Notification.VISIBILITY_SECRET)
                .build();
        if (Build.VERSION.SDK_INT >= 29) startForeground(ID_FG, no, ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE);
        else startForeground(ID_FG, no);
    }

    @Override
    public IBinder onBind(Intent i) {
        return null;
    }

    @Override
    public void onDestroy() {
        if (inst == this) inst = null;
        h.removeCallbacksAndMessages(null);
        if (watch != null) {
            android.util.Log.i("remote", "通知の受信を止める: " + NoteWatch.stats(watch.counts(), null) + "（起動から）");
            watch.pause();
        }
        try {
            unregisterReceiver(screenRx);
        } catch (RuntimeException ignored) {
        }
        try {
            cm.unregisterNetworkCallback(netCb);
        } catch (RuntimeException ignored) {
        }
        try {
            cm.unregisterNetworkCallback(vpnCb);
        } catch (RuntimeException ignored) {
        }
        super.onDestroy();
    }

    // ---- 画面のオン・オフ

    private long[] screenCounts;   // 前の境（オン・オフ）の時の数え
    private long screenAt;         // 前の境の時刻（elapsedRealtime）

    private final BroadcastReceiver screenRx = new BroadcastReceiver() {
        @Override
        public void onReceive(Context c, Intent i) {
            screen(Intent.ACTION_SCREEN_ON.equals(i.getAction()), false);
        }
    };

    /** 画面が点いた（on）・消えた。監視の間隔を替え、前の境からの回数を 1 行記録に出す（adb logcat -s remote で測る）。 */
    private void screen(boolean on, boolean first) {
        if (watch == null) return;
        long now = SystemClock.elapsedRealtime();
        long[] cur = watch.counts();
        if (!first) {
            android.util.Log.i("remote", "通知の受信: 画面" + (on ? "オフ" : "オン") + "の " + (now - screenAt) / 60000 + " 分の間 "
                    + NoteWatch.stats(cur, screenCounts));
        }
        screenCounts = cur;
        screenAt = now;
        watch.asleep(!on);
    }

    // ---- 網（Wi-Fi・Tailscale）: 来た・無くなった＝張り直す

    private final ConnectivityManager.NetworkCallback netCb = new ConnectivityManager.NetworkCallback() {
        @Override
        public void onAvailable(Network n) {
            wifiNet = n;
            netChanged();
        }

        @Override
        public void onLost(Network n) {
            if (n.equals(wifiNet)) {
                wifiNet = null;
                netChanged();
            }
        }
    };

    private final ConnectivityManager.NetworkCallback vpnCb = new ConnectivityManager.NetworkCallback() {
        @Override
        public void onLinkPropertiesChanged(Network n, android.net.LinkProperties lp) {
            boolean ts = false;   // Tailscale の住所（100.64.0.0/10）の付いた VPN だけ
            for (android.net.LinkAddress a : lp.getLinkAddresses()) {
                if (a.getAddress() instanceof java.net.Inet4Address && Addrs.tailnet(a.getAddress().getHostAddress())) ts = true;
            }
            if (ts && !n.equals(vpnNet)) {
                vpnNet = n;
                netChanged();
            } else if (!ts && n.equals(vpnNet)) {
                vpnNet = null;
                netChanged();
            }
        }

        @Override
        public void onLost(Network n) {
            if (n.equals(vpnNet)) {
                vpnNet = null;
                netChanged();
            }
        }
    };

    /** 網が替わった: 古い網の接続を捨てて、新しい候補で張り直す。 */
    private void netChanged() {
        h.removeCallbacks(netRun);
        h.postDelayed(netRun, 1000);
    }

    private final Runnable netRun = new Runnable() {
        public void run() {
            if (watch == null) return;
            watch.pause();
            syncRun.run();   // 新しい網で候補を組み直す（止めている間は張らない）
            watch.resume();   // 画面が前の間も張る
        }
    };

    // ---- 通知を出す・消す

    private void apply(List<NoteState.Act> acts) {
        boolean changed = false;
        for (NoteState.Act a : acts) {
            try {
                if (a.type == 'P') {
                    post(a);
                    changed = true;
                } else if (a.type == 'H') {   // 今開いている会話の物＝表に入れただけ（出さない・音の数えも進めない＝NoteState.apply）
                    changed = true;
                } else if (a.type == 'C') {
                    nm.cancel(a.key, 1);
                    changed = true;
                } else if (a.type == 'S') {
                    summary(a.text);
                }
            } catch (RuntimeException e) {   // 通知の許しが外れた等＝表は持ったまま（次に直る）
                android.util.Log.w("remote", "気づきの通知を出せない: " + e);
            }
        }
        if (changed) prefs.edit().putString(KEY_STATE, st.export()).apply();
    }

    private void post(NoteState.Act a) {
        // 押すとその PC のその会話を開く。会話ごとに requestCode と identifier を分ける（別の会話の行き先を上書きしない）・中身は変えられない（IMMUTABLE）
        Intent open = new Intent(this, RemoteActivity.class).setAction(NoteOpen.ACTION)
                .putExtra(NoteOpen.EXTRA_PC, a.pc).putExtra(NoteOpen.EXTRA_LID, a.item.lid)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        if (Build.VERSION.SDK_INT >= 29) open.setIdentifier(NoteOpen.ident(a.pc, a.item.lid));
        PendingIntent pi = PendingIntent.getActivity(this, NoteOpen.requestCode(a.pc, a.item.lid), open,
                PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        String pcLabel = labels.get(a.pc);
        String ch = a.sound ? CH_ALERT : CH_QUIET;   // 音は 1 分に 1 回まで（NoteState）＝それ以外は音も振動も無い入れ物で出す
        Notification pub = new Notification.Builder(this, ch)
                .setSmallIcon(android.R.drawable.stat_notify_error)
                .setContentTitle(Msg.t("ns.title"))
                .build();
        Notification.Builder b = new Notification.Builder(this, ch)
                .setSmallIcon(android.R.drawable.stat_notify_error)
                .setContentTitle(Note.head(a.item.kind))
                .setContentText(Note.body(a.item))
                .setStyle(new Notification.BigTextStyle().bigText(Note.body(a.item)))
                .setContentIntent(pi)
                .setAutoCancel(true)
                .setGroup(GROUP)
                .setWhen(a.item.since > 0 ? a.item.since : System.currentTimeMillis())
                .setShowWhen(true)
                .setVisibility(Notification.VISIBILITY_PRIVATE)
                .setPublicVersion(pub)
                .setOnlyAlertOnce(true);
        // 払われたら覚える（同じ問いでは出し直さない）。会話ごとの束ねの鍵で別の PendingIntent（identifier で分ける）
        Intent del = new Intent(this, NoteService.class).setAction(ACTION_DISMISS).putExtra(EXTRA_PC, a.pc).putExtra(EXTRA_KEY, a.key);
        if (Build.VERSION.SDK_INT >= 29) del.setIdentifier("dismiss:" + a.key);
        b.setDeleteIntent(PendingIntent.getService(this, 0x20000 + (a.key.hashCode() & 0x3fffffff) % 0x3ff0000, del,
                PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT));
        if (pcLabel != null) b.setSubText(pcLabel);
        nm.notify(a.key, 1, b.build());
    }

    private void summary(String text) {
        if (text == null) {
            nm.cancel(SUMMARY_TAG, 1);
            return;
        }
        PendingIntent pi = PendingIntent.getActivity(this, 4, new Intent(this, RemoteActivity.class), PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        nm.notify(SUMMARY_TAG, 1, new Notification.Builder(this, CH_QUIET)
                .setSmallIcon(android.R.drawable.stat_notify_error)
                .setContentTitle(Msg.t("ns.title"))
                .setContentText(text)
                .setContentIntent(pi)
                .setGroup(GROUP)
                .setGroupSummary(true)
                .setVisibility(Notification.VISIBILITY_PRIVATE)
                .build());
    }
}
