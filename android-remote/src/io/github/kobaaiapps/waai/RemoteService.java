package io.github.kobaaiapps.waai;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.ServiceInfo;
import android.net.ConnectivityManager;
import android.net.Network;
import android.net.NetworkCapabilities;
import android.net.NetworkRequest;
import android.os.Binder;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import android.os.SystemClock;

import java.io.IOException;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.net.SocketAddress;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

import io.github.kobaaiapps.waai.core.Addrs;
import io.github.kobaaiapps.waai.core.Audio;
import io.github.kobaaiapps.waai.core.BtIdle;
import io.github.kobaaiapps.waai.core.BulkClient;
import io.github.kobaaiapps.waai.core.Choice;
import io.github.kobaaiapps.waai.core.Conv;
import io.github.kobaaiapps.waai.core.Files;
import io.github.kobaaiapps.waai.core.Find;
import io.github.kobaaiapps.waai.core.Hid;
import io.github.kobaaiapps.waai.core.KeyTurn;
import io.github.kobaaiapps.waai.core.Link;
import io.github.kobaaiapps.waai.core.Out;
import io.github.kobaaiapps.waai.core.PadDraft;
import io.github.kobaaiapps.waai.core.PcStore;
import io.github.kobaaiapps.waai.core.Proto;
import io.github.kobaaiapps.waai.core.QrBulk;
import io.github.kobaaiapps.waai.core.QrPair;
import io.github.kobaaiapps.waai.core.Race;
import io.github.kobaaiapps.waai.core.Reply;
import io.github.kobaaiapps.waai.core.Router;
import io.github.kobaaiapps.waai.core.Screen;
import io.github.kobaaiapps.waai.core.Tls;
import io.github.kobaaiapps.waai.core.Msg;
import io.github.kobaaiapps.waai.core.UsbPick;

/**
 * つながりを持つ担当（以前の8・9・10・12）: 画面を回しても切らない（画面は作り直されてもこのサービスは残る）。
 * - 道は3つ（USB＝127.0.0.1・Wi-Fi＝PC の拠点の住所・Bluetooth＝スマホがマウスになる）。使うのは常に1本（Out の route）。
 *   TCP の Link は使う道の1本だけ動かす（2本でサーバーを取り合わない）。
 * - 自分からつなぎに行くのは**画面が前にある時だけ**（2台以上でも裏で取り合わない）。画面を離れたら全部離して TCP を止める。
 * - Bluetooth を使う時だけ前面のサービス（connectedDevice）＝裏でも BLE の HID の表・広告・つながりを保つ（スマホの再起動の後は1回開くまで動かない）。
 * - PC へ送る口は Out の1か所（並べ替えの間はそこで断る）。
 */
public final class RemoteService extends Service {
    interface Ui {
        void changed();

        void released();

        /** 選択肢が来た・消えた（choice() を読み直す）。 */
        void choices();

        /** 選んだ答えの訳（ok・gone・old・window・bad）。 */
        void answer(long id, int n, String code);

        /** 返事のカードが来た・変わった・消えた（replies() を読み直す）。 */
        default void replies() {
        }

        /** say の訳。 */
        default void said(long id, String code) {
        }

        /** 書くパネルの空の「送る」の訳。 */
        default void hinted(String code) {
        }

        /** 会話のパネルの一覧・流れが変わった（convItems()・convBoard() を読み直す）。 */
        default void conv() {
        }

        /** 「PC で前に出す」の訳。 */
        default void fronted(String lid, String word) {
        }

        /** サーバー: 「PC のターミナルで開く」の訳（how＝attach・resume・fork か null）。 */
        default void topened(String lid, String word, String how) {
        }

        /** 「自動で再起動」の入り切りの訳。 */
        default void kad(String lid, String word) {
        }

        /** 会話の呼び名の訳。 */
        default void aliasd(String lid, String word) {
        }

        /** 会話のパネルから打った訳（convSent() の会話の物だけ来る）。 */
        default void csaid(String lid, String word, String head) {
        }

        /** 手で分けるプロジェクトの命令の訳（短い言葉・成功は黙る＝来ない）。主のスレッドで来る。 */
        default void projNote(String text) {
        }

        /** 「プロジェクトを削除して会話をアーカイブ」が stale（確かめた後にプロジェクトが変わった）＝画面は件数を出し直して聞き直す。主のスレッドで来る。 */
        default void archStale(String projId) {
        }

        /** 会話の転送の訳（from＝送り元・to＝送り先・word＝ok・queued・full・nocan・same・denied・ほか）。主のスレッドで来る。 */
        default void cfwdd(String from, String to, String word) {
        }

        /** エージェントと始めた新しい会話の訳（convNewKind() の物だけ来る）。 */
        default void anewed(String kind, String lid, String word) {
        }

        /** サーバーの預かり: 取り消す（now＝偽）・今すぐ割り込む（now＝真）の訳（この端末が頼んだ物だけ）。主のスレッドで来る。 */
        default void srvqDid(String id, String word, String kind) {
        }

        /** CLI の会話で許す／断る・止めるの訳。 */
        default void cliDid(String lid, String what, String word) {
        }

        /** 新しい会話の作業フォルダを作る訳（語 ok・exists は path＝作った道・それ以外は path が null）。主のスレッドで来る。 */
        default void cliMkdird(String word, String path) {
        }

        /** その会話の「/」の一覧が来た・変わった（slashItems(lid) を読み直す）。主のスレッドで来る。 */
        default void slash(String lid) {
        }

        /** 見ている会話のモデル・エフォートが来た・変わった（modelOf(lid) を読み直す）。主のスレッドで来る。 */
        default void cmodel(String lid) {
        }

        /** モデル・エフォートを替えた訳。主のスレッドで来る。 */
        default void cmsaid(String lid, String word) {
        }

        /** ターミナルの様子・出力が変わった（termText()・termState() を読み直す）。主のスレッドで来る。 */
        default void term() {
        }

        /** 使用量が来た（usageNow() を読み直す）。主のスレッドで来る。 */
        default void usage() {
        }

        /** 物（画像・成果物）の中身の様子が変わった（来た・取れなかった・頼んだ）。oid＝その物。主のスレッドで来る。 */
        default void obj(String oid) {
        }

        /** ファイルの送りの進み・終わり（end＝終えた・ok＝全部置いて会話へ打った）。主のスレッドで来る。 */
        default void files(String note, boolean end, boolean ok) {
        }

        /** PC の前のウィンドウが Claude のアプリか、が来た・替わった（claudeFront() を読み直す）。主のスレッドで来る。 */
        default void fg() {
        }

        /** Claude の時だけ打つ字（Out.textClaude）をサーバーが打たなかった（前のウィンドウが Claude でなかった）。主のスレッドで来る。 */
        default void fgNo() {
        }

        /**
         * 上の「文字」の欄の 📎 で置いたファイルの終わり（line＝置いた場所の行（Files.withPaths の形）・置けた時だけ）。
         * 進みは送らない（待ちの字を出さない）＝end はいつも真。画面が無い間に終えた物は takePlaced で後から。主のスレッドで来る。
         */
        default void placed(String note, boolean end, String line) {
        }

        /** 映している PC のカーソルが動いた・形が替わった・消えた（cursor() を読み直す）。 */
        /** 別の端末のパッドの2本指の拡大（千分率）。 */
        default void zoom(int milli) {
        }

        default void cursor() {
        }

        /** 映している・書いている間（USB の先へ相手を替えずに聞く）。 */
        default boolean busy() {
            return false;
        }

        /** busy の訳が帯の欄の打ちかけだけか。 */
        default boolean padOnly() {
            return false;
        }

        /** 打ちかけがあるので自動の切り替えを飛ばした（知らせる）。 */
        default void padKept() {
        }

        /** 映す画像が来た・消えた（shot() を読み直す）。 */
        void frame();

        /** 叩いた所を PC が押さなかった訳（moved・old・fail）。 */
        void tapped(long id, String code);

        /** PC の音のカード（未対応のサーバー・astate err＝接続ごとに 1 回まで）。 */
        void audioNote(String s);
    }

    static final long TICK_MS = 250;
    /** 画面が前でない時の見回りの間（HOLD 20 秒・CCCD 10 秒・広告 60 秒は 1 秒の粗さで足りる）。 */
    static final long BACK_TICK_MS = 1000;
    static final String CH = "bt";

    final class Local extends Binder {
        RemoteService get() {
            return RemoteService.this;
        }
    }

    private final Local binder = new Local();
    private final Handler h = new Handler(Looper.getMainLooper());
    private SharedPreferences pair, ui;
    private Link usbLink, wifiLink;
    private Link sideLink;               // BLE の自前の通り道の上の命令の行（Bluetooth の道で PC が購読している間だけ）
    private boolean sideRunning;
    private volatile Choice choice;      // 今出ている選択肢（無ければ null）
    private volatile int choiceFrom = -1; // その選択肢を送ってきた道（0＝USB・1＝網・2＝自前の道）
    private BtHid bt;
    private Out out;
    private final Router router = new Router();
    private ExecutorService typer;
    private Thread pump;
    private volatile Network wifiNet;
    private ConnectivityManager cm;
    private Ui uiCb;
    private volatile boolean front;   // 探すスレッドも読む
    private boolean foreground;
    private volatile long lastTouch;
    private volatile boolean usbProbe, wifiProbe, probing;   // 試しの間（倍々・USB の速い試し）は Router が持つ

    @Override
    public void onCreate() {
        super.onCreate();
        Lang.apply(this);   // 言葉の選び（通知・帯の字）
        pair = getSharedPreferences(PairReceiver.PREFS, MODE_PRIVATE);
        ui = getSharedPreferences("ui", MODE_PRIVATE);
        replyMemo.load(ui.getString(REPLY_MEMO_KEY, null));   // 閉じたカード・見た番号は落ちても出し直さない
        fitUsed = Screen.seedFit(ui.getInt("fitLast", 0));   // 前に使った大きさから頼む（開いた最初の画像を作り直させない）
        pcs = getSharedPreferences(PairPcReceiver.PREFS, MODE_PRIVATE);   // 2台目からの PC のカード
        draftFile = new java.io.File(getFilesDir(), DRAFT_FILE);
        convDrafts.restore(io.github.kobaaiapps.waai.core.DraftFile.load(draftFile));   // 最近のアプリから消した後に戻っても書きかけが残る
        loadCur();
        pcs.registerOnSharedPreferenceChangeListener(pcsChanged);
        pair.registerOnSharedPreferenceChangeListener(pairChanged);   // 1台目の名前（pair・名乗り・⚙）
        // USB の先の PC の印（UsbHelloReceiver・PairPcReceiver が書く）。抜けている時に起きた＝前の印は捨てる
        usbPrefs = getSharedPreferences(UsbHelloReceiver.PREFS, MODE_PRIVATE);
        if (usbPrefs.getString(UsbHelloReceiver.KEY_HOST, null) != null && !powered()) usbPrefs.edit().clear().apply();
        usbId = UsbPick.resolve(usbPrefs.getString(UsbHelloReceiver.KEY_HOST, null), mainPc(), pcCache);
        usbPrefs.registerOnSharedPreferenceChangeListener(usbChanged);
        if (usbId != null) h.post(new Runnable() { public void run() { usbMarked(); } });   // 挿したままアプリを開いた＝挿した PC へ
        try {
            registerReceiver(screenOffRx, new android.content.IntentFilter(Intent.ACTION_SCREEN_OFF));   // 画面が消えた（ロックした）＝ターミナルの本人確認の猶予は失効
        } catch (RuntimeException e) {
            android.util.Log.w("remote", "画面の消灯を受けられない: " + e);
        }
        try {
            registerReceiver(unplugRx, new android.content.IntentFilter(Intent.ACTION_POWER_DISCONNECTED));
        } catch (RuntimeException e) {
            android.util.Log.w("remote", "抜いた知らせを受けられない: " + e);
        }
        seenMainPin = mainPin();   // 1台目の証明書の値の変化を見る
        showMain();
        typer = Executors.newSingleThreadExecutor();
        Link.Creds creds = new Link.Creds() {
            private boolean other;   // この試しは 2台目のカード（dev と key で同じカードを使う）

            public String dev() {
                PcStore.Pc c = curPc;
                other = c != null;
                if (c != null) return c.dev;   // 今の相手が 2台目からの PC（カードは PcStore.valid で形を確かめた物）
                return mainDev(wifiTurn);
            }

            public byte[] key() {
                PcStore.Pc c = curPc;
                if (other && c != null) return Proto.unhex(c.key);
                // 1台目は前の鍵の使い分けも。dev の後に 2台目から1台目へ替わったらこの試しは鍵なし（逆向きは switchPc が先に Link を止める）
                return other ? null : mainKey(wifiTurn);
            }
        };
        // BLE の自前の道は今見ている PC へ届く道（Bluetooth の相手は PC ごと）＝その PC の鍵（1回の試しは dev() で取った1つの写しから）。
        // USB は「USB の先の PC」（サーバーが adb で知らせた・知らせが無ければ1台目＝古い版通り）の鍵・番号・証明書。
        // 1回の試しの値は dev() で取った1つの写しから読む（鍵と証明書の値を別々に読んで食い違わない）
        final Link.Creds sideMain = mainCreds(sideTurn);
        Link.Creds sideCreds = new Link.Creds() {
            public String dev() {
                PcStore.Pc c = curPc;
                sideSnap = c;
                return c != null ? c.dev : sideMain.dev();
            }

            public byte[] key() {
                PcStore.Pc c = sideSnap;
                return c != null ? Proto.unhex(c.key) : sideMain.key();
            }
        };
        Link.Creds usbCreds = new Link.Creds() {
            public String dev() {
                PcStore.Pc u = usbPc();
                usbSnap = u;
                if (u != null) return u.dev;
                return mainDev(usbTurn);
            }

            public byte[] key() {
                PcStore.Pc u = usbSnap;
                return u != null ? Proto.unhex(u.key) : mainKey(usbTurn);
            }
        };
        usbLink = new Link(new Link.Dialer() {
            public Socket raw() {
                return new Socket();
            }

            public SocketAddress where() {
                return usbWhere(snapPort(), LINK_WAY);   // スマホの中だけの口（新しい版のサーバー）・無ければ今まで通り
            }

            public Socket secure(Socket s) throws IOException {
                PcStore.Pc u = usbSnap;
                return Tls.wrap(s, "127.0.0.1", snapPort(), u != null ? u.pin : mainPin(), 3000);
            }
        }, usbCreds, linkListener(0));
        // 網の道（拠点の Wi-Fi・有線・Tailscale）。つなぐたびに候補を順に試す（つながらなかったら次の候補）。
        wifiLink = new Link(new Link.Dialer() {
            public Socket raw() throws IOException {
                return rawFor(netCur);
            }

            /**
             * 今の候補から Tailscale の前までの網の候補が
             * 2 つ以上なら、Addrs.STAGGER_MS ずつずらして並べて叩き、先に届いた候補でつなぐ（前は届かない拠点の住所を 2 秒待ってから次へ）。
             * 同じ住所をもう片方の鍵でやり直す時（keyAgain）は並べない。
             */
            public Socket raced(SocketAddress to, int ms) throws IOException {
                Addrs.Cand c = netCur;
                if (c == null || c.ts() || keyAgain) return null;
                java.util.List<Addrs.Cand> l = netCands();
                final java.util.List<Addrs.Cand> run = Addrs.run(l, l.indexOf(c));
                if (run.size() < 2 || !run.get(0).equals(c)) return null;
                final int port = port();
                try {
                    Race.Won w = Race.first(run.size(), Addrs.STAGGER_MS, ms, new Race.Opener() {
                        public Socket make(int i) throws IOException {
                            return rawFor(run.get(i));
                        }

                        public SocketAddress to(int i) {
                            return new InetSocketAddress(run.get(i).ip, port);
                        }
                    });
                    Addrs.Cand won = run.get(w.i);
                    android.util.Log.i("remote", "網の道: 並べて叩いた " + run + " → " + won.ip + "（" + Addrs.place(won) + "）が " + w.ms + "ms で先に届いた");
                    netCur = won;
                    netIdx = Math.max(0, l.indexOf(won));
                    return w.s;
                } catch (IOException e) {
                    // 止めた（相手を替えた・網が替わった）＝古いスレッドから候補の位置と数えを書き換えない
                    if ("stopped".equals(e.getMessage()) || Thread.currentThread().isInterrupted()) throw e;
                    // 一続きを全部試した＝次は後ろ（Tailscale）から・見切りと探すの数え（netMisses）は候補の数だけ進める
                    Addrs.Cand end = run.get(run.size() - 1);
                    netCur = end;
                    netIdx = Math.max(0, l.indexOf(end));
                    netMissExtra += run.size() - 1;
                    android.util.Log.i("remote", "網の道: 並べて叩いた " + run + " のどれにも届かなかった（" + e.getMessage() + "）");
                    throw e;
                }
            }

            Socket rawFor(Addrs.Cand c) throws IOException {
                Network n = c != null && c.ts() ? vpnNet : wifiNet;
                if (n == null) throw new IOException(c != null && c.ts() ? "no vpn" : "no wifi");
                Socket s = new Socket();
                try {
                    n.bindSocket(s);   // その網に結ぶ（ネットの無い Wi-Fi でモバイル回線へ流れない・以前の3・Tailscale は VPN の網）
                } catch (IOException e) {
                    s.close();
                    if (c != null && !c.ts() && viaVpn(c.ip)) {
                        // 結ばない道がスマホの VPN（Tailscale のサブネットを使う設定）を通る住所は、配布サーバー のサブネットルーターで送り元が
                        // 替わる＝PC の口（スマホの住所だけ通す）が断り、2 秒待って落ちるだけ。この網の間はその住所を飛ばす（住所ごと）
                        synchronized (viaVpnLock) {   // 並べて叩くスレッドが同時に足しても 1 件も落とさない
                            java.util.Set<String> s2 = new java.util.HashSet<>(viaVpnGen == wifiGen ? viaVpnIps : java.util.Collections.<String>emptySet());
                            s2.add(c.ip);
                            viaVpnIps = s2;
                            viaVpnGen = wifiGen;
                        }
                        android.util.Log.i("remote", "網の道: " + c.ip + " の網に結べない（" + e.getMessage() + "）・結ばない道は電話の VPN"
                                + "（Tailscale のサブネット）を通り PC の口が送り元で断る＝この網の間はこの住所を飛ばす");
                        throw new IOException("lan via vpn");
                    }
                    // VPN（Tailscale）が下の網へ回るのを許さないと、Wi-Fi に結ぶのを断られる＝結ばずに VPN の経路に任せる
                    // （VPN がその住所を持っていなければ Wi-Fi へそのまま出る）
                    android.util.Log.i("remote", "網の道: " + (c != null ? c.ip : "") + " の網に結べない（" + e.getMessage() + "）＝結ばずにつなぐ");
                    s = new Socket();
                }
                return s;
            }

            public SocketAddress where() {
                Addrs.Cand c = nextNet();
                return c == null ? null : new InetSocketAddress(c.ip, port());
            }

            public boolean another() {   // 今の候補に届かず、並びの後ろにまだ試していない候補がある＝すぐ次へ
                return !netUp && Addrs.hasNext(netCands(), netCur);
            }

            public Socket secure(Socket s) throws IOException {
                Addrs.Cand c = netCur;
                java.net.InetAddress local = s.getLocalAddress();
                netLocal = local == null ? null : local.getHostAddress();
                return Tls.wrap(s, c == null ? pc() : c.ip, port(), pin(), 3000);
            }
        }, creds, new Link.Listener() {
            final Link.Listener base = linkListener(1);

            public void choices(Choice c) {
                base.choices(c);
            }

            public void answer(long id, int n, String code) {
                base.answer(id, n, code);
            }

            public void reply(Reply r) {
                base.reply(r);
            }

            public void replies(long[] ids) {
                base.replies(ids);
            }

            public void said(long id, String code, String head) {   // head＝送った候補の頭
                base.said(id, code, head);
            }

            public void hinted(String code, String head) {
                base.hinted(code, head);
            }

            public void cursor(io.github.kobaaiapps.waai.core.Screen.Cur c) {
                base.cursor(c);
            }

            public void frame(io.github.kobaaiapps.waai.core.Screen.Frame f) {
                base.frame(f);
            }

            public void tapped(long id, String code) {
                base.tapped(id, code);
            }

            public void lat(long fid, long seq, int waitMs, int pcMs, long sentNanos) {
                base.lat(fid, seq, waitMs, pcMs, sentNanos);
            }

            public void keep(io.github.kobaaiapps.waai.core.Screen.Keep k) {   // （網の道の受け手も渡す）
                base.keep(k);
            }

            public void roi(io.github.kobaaiapps.waai.core.Screen.Roi r) {
                base.roi(r);
            }

            public void moved(long fid) {
                base.moved(fid);
            }

            public void aframe(Audio.Frame f) {
                base.aframe(f);
            }

            public void aend(long seq, long pos) {
                base.aend(seq, pos);
            }

            public void astate(String word, String value) {
                base.astate(word, value);
            }

            public void caps(boolean m) {
                base.caps(m);
            }

            public void mates(java.util.Map<String, String> devs) {
                base.mates(devs);
            }

            public void mons(Screen.Mons m) {
                base.mons(m);
            }

            public void state(Link.State st) {
                if (st == Link.State.UP && netCur != null && !netUp) {
                    netUp = true;
                    findHead = false;   // つながった＝頭へ戻す印は要らない
                    if (!netCur.ts()) rememberMark();   // この Wi-Fi は家・拠点の網（鍵が通った）＝探してよい
                    android.util.Log.i("remote", "網の道: " + netCur.ip + "（" + Addrs.place(netCur) + "）でつながった");
                }
                base.state(st);
            }

            public void released() {
                base.released();
            }

            public void addrs(java.util.List<Addrs.Cand> told) {
                tellAddrs(1, told);
            }

            public void host(String id, String label, byte[] key) {
                base.host(id, label, key);
            }

            // 以前の版で足した受け手をこの包みが中へ回していなかった
            // ＝Listener の default（何もしない）へ落ち、網の道（Wi-Fi・Tailscale）では会話のパネルの一覧・中身・別の端末の拡大（zoom）が来なかった
            // （USB は linkListener(0) そのまま＝出ていた）。peers は Out が Link から直に読む＝回さなくても効いていた（揃えるため回す）。
            // 抜けは NewCoreTest.wrapAll が止める
            public void peers(int n) {
                base.peers(n);
            }

            public void zoom(int milli) {
                base.zoom(milli);
            }

            public void convList(java.util.List<io.github.kobaaiapps.waai.core.Conv.Item> items) {
                base.convList(items);
            }

            public void convStart(String lid, int gen) {
                base.convStart(lid, gen);
            }

            public void convBlock(io.github.kobaaiapps.waai.core.Conv.Block b) {
                base.convBlock(b);
            }

            public void convState(int gen, String state) {
                base.convState(gen, state);
            }

            public void convOlder(io.github.kobaaiapps.waai.core.Conv.Block b) {
                base.convOlder(b);
            }

            public void convMoreEnd(int gen, long seq, String word) {
                base.convMoreEnd(gen, seq, word);
            }

            public void fronted(String lid, String word) {
                base.fronted(lid, word);
            }

            public void topened(String lid, String word, String how) {
                base.topened(lid, word, how);
            }

            public void kad(String lid, String word) {
                base.kad(lid, word);
            }

            public void aliasd(String lid, String word) {
                base.aliasd(lid, word);
            }

            public void convPres(io.github.kobaaiapps.waai.core.Presence.Line l) {   // （サーバー）
                base.convPres(l);
            }

            public void convKa(String lid, int state) {
                base.convKa(lid, state);
            }

            public void convAlias(String lid, String alias) {
                base.convAlias(lid, alias);
            }

            public void convQueued(int gen, long seq) {
                base.convQueued(gen, seq);
            }

            public void csaid(String lid, String word, String head) {
                base.csaid(lid, word, head);
            }

            public void cfwdd(String from, String to, String word) {
                base.cfwdd(from, to, word);
            }

            public void note(String body) {
                base.note(body);
            }

            public void fsaved(int fid, String word, String path) {
                base.fsaved(fid, word, path);
            }

            public void agents(java.util.Map<String, Boolean> avail) {
                base.agents(avail);
            }

            public void agentsNoLogin(java.util.Set<String> kinds) {
                base.agentsNoLogin(kinds);
            }

            public void agentsExpired(java.util.Set<String> kinds) {
                base.agentsExpired(kinds);
            }

            public void vouched(String dev, String word) {
                base.vouched(dev, word);
            }

            public void vouchoked(String dev, String word, int left) {
                base.vouchoked(dev, word, left);
            }

            public void anewed(String kind, String lid, String word) {
                base.anewed(kind, lid, word);
            }

            public void cli(String body) {
                base.cli(body);
            }

            public void cliCap(String body) {   // 種類ごとの「できる事の表」
                base.cliCap(body);
            }

            public void cliCan(String body) {   // 会話のカードごとの「できる事」
                base.cliCan(body);
            }

            public void slash(io.github.kobaaiapps.waai.core.Slash.Got got) {
                base.slash(got);
            }

            public void cmodel(io.github.kobaaiapps.waai.core.Model.Cur c) {
                base.cmodel(c);
            }

            public void cmsaid(String lid, String word) {
                base.cmsaid(lid, word);
            }

            public void cmhow(String lid, String how) {   // （サーバー）
                base.cmhow(lid, how);
            }

            public void cmperm(io.github.kobaaiapps.waai.core.Model.Perm pm) {   // （サーバー）
                base.cmperm(pm);
            }

            public void term(io.github.kobaaiapps.waai.core.Term.Ev ev) {   // （サーバー）
                base.term(ev);
            }

            public void usage(io.github.kobaaiapps.waai.core.Model.Usage u) {
                base.usage(u);
            }

            public void obj(io.github.kobaaiapps.waai.core.Objs.Ev ev) {
                base.obj(ev);
            }

            public void convMeta(io.github.kobaaiapps.waai.core.ListGroup.Meta m) {
                base.convMeta(m);
            }

            public void proj(io.github.kobaaiapps.waai.core.Proj.Ev ev) {
                base.proj(ev);
            }

            public void arch(io.github.kobaaiapps.waai.core.Arch.Ev ev) {
                base.arch(ev);
            }

            public void side(io.github.kobaaiapps.waai.core.Side.Ev ev) {
                base.side(ev);
            }

            public void srvq(String body) {   // サーバーの預かり
                base.srvq(body);
            }

            public void fg(boolean on) {
                base.fg(on);
            }

            public void fgNo() {
                base.fgNo();
            }
        });
        bt = new BtHid(this, new BtHid.Cb() {
            public void changed() {
                notifyUi();
            }

            public void leds(int bits) {
                notifyUi();
            }

            public void pinned(String owner, String key, String addr) {   // BLE のスレッド: 相手を決めていなかった PC の相手が決まった
                synchronized (PcStore.LOCK) {   // 決まった後に 1台目が入れ替わっていたら書かない（前の PC の住所を新しい PC の相手にしない）
                    PcStore.Main m = mainPc();
                    java.util.List<PcStore.Pc> l = PcStore.load(pcs.getString(PairPcReceiver.KEY_LIST, null));
                    if (key.equals(PcStore.btKey(m, l, owner)) && PcStore.btOf(m, l, owner) == null) writeBtPeer(owner, addr);
                }
            }
        });
        // BLE の自前の通り道。つなぐたびに BtHid が新しい会話（Pipe）を作る（つなぐと「hello」＝PC が新しい合言葉を書いてくる）
        sideLink = new Link(new Link.Dialer() {
            public Socket raw() throws IOException {
                Socket p = bt.newPipe();
                if (p == null) throw new IOException("no ble side");
                return p;
            }

            public SocketAddress where() {
                return bt.sideOpen() ? InetSocketAddress.createUnresolved("ble-side", 0) : null;
            }

            public Socket secure(Socket s) {
                return s;   // BLE の bond の暗号（中は同じ合言葉と印の行）
            }
        }, sideCreds, linkListener(2));
        out = new Out(tcp(usbLink), tcp(wifiLink), new Out.Bt() {
            public boolean up() {
                return bt.connected();
            }

            public boolean report(int id, byte[] data) {
                return bt.report(id, data);
            }

            public int[] mult() {
                return Hid.multipliers(bt.feature());
            }

            public void drop() {
                bt.drop();   // BLE の列に残った押す・動きを捨てる（全部離す前）
            }

            public int backlog() {
                return bt.backlog();   // 文字の担当が列の長さを見て待つ
            }

            public boolean releaseLost() {
                return bt.releaseLost();   // 離す報告を捨てた＝Out が離し直す
            }

            public boolean muted(int id) {
                return bt.muted(id);   // PC がその報告の通知を入れていない＝汚れの送り直しで断られたと数えない
            }
        }, new Out.Runner() {
            public void run(Runnable r) {
                typer.execute(r);
            }
        }, new Out.Clock() {
            public long now() {
                return SystemClock.elapsedRealtime();
            }
        });
        out.setSide(tcp(sideLink));
        // 文字の報告の間（Bluetooth の時だけ使う・速すぎると PC が取りこぼす＝推測）。
        // BLE の接続の間隔（試しで 15ms）より短いと列が伸びる＝12→16ms
        out.setPace(16);
        out.setListener(new Out.Listener() {
            public void released() {
                h.post(new Runnable() {
                    public void run() {
                        if (uiCb != null) uiCb.released();
                    }
                });
            }
        });
        // Bluetooth の送り担当（1.3）: 動きをためておき、Out.PERIOD_MS ごとに1つにまとめて送る。動きが無い間は寝ている。
        pump = new Thread(new Runnable() {
            public void run() {
                // 1.4: 決まった刻みで送る（前は送った後に間隔ぶん寝ていた＝実際の間は sendReport の時間＋間隔）。
                // 詰まって刻みに遅れたら、取り返そうと続けて送らず今から数え直す（溜まった分は Out が次の回にまとめる）。
                // 回り全体を Throwable で囲む（前は awaitPending が try の外・Error を捕まえず、死ぬと
                // Bluetooth の動きがアプリを開き直すまで一切出なかった）＝記録に出して 1 秒寝て回り直す
                while (!Thread.currentThread().isInterrupted()) {
                    try {
                        long next = System.nanoTime();
                        while (!Thread.currentThread().isInterrupted()) {
                            out.awaitPending(1000);
                            int n;
                            try {
                                n = out.flushBt();
                            } catch (RuntimeException e) {   // 思わぬ例外で送り担当を黙って死なせない（次の回へ）
                                android.util.Log.w("remote", "送り係: " + e);
                                Thread.sleep(Out.PERIOD_MS);
                                continue;
                            }
                            if (n == 0) {
                                next = System.nanoTime();
                                continue;
                            }
                            long now = System.nanoTime(), per = out.period() * 1000000L;
                            if (now - next > per) next = now;   // 休んだ・詰まった後は今から数える（続けて2回出さない）
                            next += per;
                            long d = next - now;
                            if (d > 0) Thread.sleep(d / 1000000L, (int) (d % 1000000L));
                        }
                    } catch (InterruptedException ignored) {
                        return;
                    } catch (Throwable t) {
                        android.util.Log.w("remote", "送り係: 思わぬ物で回り直す " + t);
                        try {
                            Thread.sleep(1000);
                        } catch (InterruptedException e) {
                            return;
                        }
                    }
                }
            }
        }, "remote-bt-pump");
        pump.setPriority(Thread.MAX_PRIORITY);
        pump.setDaemon(true);
        pump.start();
        applyPrefs();
        // スマホの出力の率（44100 か 48000・ほかは 48000＝PC に同じ率で頼む＝AudioTrack を低遅延の道に載せる）と 1 こまの大きさ
        try {
            android.media.AudioManager am = (android.media.AudioManager) getSystemService(AUDIO_SERVICE);
            audioRate = Audio.rate(Integer.parseInt(am.getProperty(android.media.AudioManager.PROPERTY_OUTPUT_SAMPLE_RATE)));
            audioBurst = Integer.parseInt(am.getProperty(android.media.AudioManager.PROPERTY_OUTPUT_FRAMES_PER_BUFFER));
        } catch (RuntimeException e) {   // 読めない（null・数でない）＝48000・256
            android.util.Log.i("remote", "音: 電話の出力の率を読めない " + e);
        }
        cm = (ConnectivityManager) getSystemService(CONNECTIVITY_SERVICE);
        try {
            cm.registerNetworkCallback(new NetworkRequest.Builder().addTransportType(NetworkCapabilities.TRANSPORT_WIFI).build(), netCb);
        } catch (RuntimeException ignored) {
        }
        try {   // VPN の網（Tailscale・スマホの USB の gnirehtet も VPN）＝Tailscale の住所はこの網で
            cm.registerNetworkCallback(new NetworkRequest.Builder().addTransportType(NetworkCapabilities.TRANSPORT_VPN)
                    .removeCapability(NetworkCapabilities.NET_CAPABILITY_NOT_VPN).build(), vpnCb);
        } catch (RuntimeException ignored) {
        }
        h.post(tick);
    }

    @Override
    public int onStartCommand(Intent i, int flags, int id) {
        return START_NOT_STICKY;   // スマホの再起動・止められた後は、画面を1回開くまで動かない
    }

    @Override
    public IBinder onBind(Intent i) {
        return binder;
    }

    @Override
    public void onDestroy() {
        front = false;   // 探すスレッドに止まってもらう
        cancelFallback();
        flushConvDrafts();   // 間引いて待っている書きかけの保存を先に済ませる
        h.removeCallbacksAndMessages(null);
        pcs.unregisterOnSharedPreferenceChangeListener(pcsChanged);
        pair.unregisterOnSharedPreferenceChangeListener(pairChanged);
        usbPrefs.unregisterOnSharedPreferenceChangeListener(usbChanged);
        try {
            unregisterReceiver(unplugRx);
        } catch (RuntimeException ignored) {
        }
        try {
            unregisterReceiver(screenOffRx);
        } catch (RuntimeException ignored) {
        }
        termAuth.invalidate();
        out.releaseAll();   // 止まる時に全部離す
        pump.interrupt();
        usbLink.stop();
        wifiLink.stop();
        sideLink.stop();
        bt.close();   // 止めて BLE のスレッドも終える
        typer.shutdownNow();
        synchronized (this) {
            if (decoder != null) decoder.interrupt();
        }
        audioRun = false;
        if (audio != null) audio.stop();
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

    private final ConnectivityManager.NetworkCallback vpnCb = new ConnectivityManager.NetworkCallback() {
        // VPN なら何でもではなく、Tailscale の住所（100.64.0.0/10）の付いた VPN だけ（スマホの USB の gnirehtet と取り違えない）
        @Override
        public void onLinkPropertiesChanged(Network n, android.net.LinkProperties lp) {
            boolean ts = false;
            for (android.net.LinkAddress a : lp.getLinkAddresses()) {
                if (a.getAddress() instanceof java.net.Inet4Address && Addrs.tailnet(a.getAddress().getHostAddress())) ts = true;
            }
            if (ts && !n.equals(vpnNet)) {
                vpnNet = n;
                wifiGen++;   // 網が替わった＝「網の道は届かない」を忘れる（Tailscale が来た）
                android.util.Log.i("remote", "網: Tailscale の網が来た（" + n + "）");
                netChanged(true, false, "Tailscale のネットワークが来た");
                notifyUi();
            } else if (!ts && n.equals(vpnNet)) {
                vpnNet = null;
                netChanged(true, true, "Tailscale のアドレスが無くなった");
                notifyUi();
            }
        }

        @Override
        public void onLost(Network n) {
            if (n.equals(vpnNet)) {
                vpnNet = null;
                viaVpnIps = java.util.Collections.emptySet();   // VPN が無くなった＝網の住所へ直に出られる
                netChanged(true, true, "Tailscale のネットワークが無くなった");
            }
            notifyUi();
        }
    };

    /**
     * 網が替わった（Wi-Fi・Tailscale が来た・無くなった）＝網の道をすぐつなぎ直す（前は古い網の socket が
     * 読みの時間切れ 5 秒まで黙っていた＝早くて 7 秒・遅いと 12 秒つながらなかった）。Link は stop→start で古いスレッドを捨てる作り。
     * ts＝替わったのが Tailscale の網か・lost＝無くなったか。今の候補がその網の上なら（その網の socket は死んでいる・古い）つながっていても
     * つなぎ直す。ほかの網の上の時は、来た知らせでつながっていない時だけ（つながっている道は切らない・無くなった網は使っていない）。
     * 網の知らせのスレッドから呼ばれる＝主スレッドで見る（front・道は主スレッドの物）。
     */
    private void netChanged(final boolean ts, final boolean lost, final String why) {
        h.post(audioNow);   // 網が替わった＝音の形を決め直す（Wi-Fi が来た・無くなった）
        h.post(new Runnable() {
            public void run() {
                if (!front || out.route() != Out.Route.WIFI) return;
                Addrs.Cand c = netCur;
                boolean on = c != null && c.ts() == ts;
                if (!on && (lost || wifiLink.state() == Link.State.UP)) return;
                android.util.Log.i("remote", "網の道: " + why + "＝つなぎ直す（" + (c == null ? "候補なし" : c.ip) + "・" + wifiLink.state() + "）");
                if (lost && on) netUp = false;   // 無くなった網の候補へ 2 秒つなぎに行かず、次の候補から
                wifiLink.stop();
                wifiLink.start();
            }
        });
    }

    // Wi-Fi に結べず、結ばない道が VPN（Tailscale のサブネット）を通る住所＝この網の間（wifiGen が同じ間）は試さない
    private volatile java.util.Set<String> viaVpnIps = java.util.Collections.emptySet();
    private final Object viaVpnLock = new Object();
    private volatile int viaVpnGen;

    /** その住所への道を今の VPN が持っているか（結ばない socket は VPN を通る）。 */
    private boolean viaVpn(String ip) {
        Network v = vpnNet;
        if (v == null || cm == null) return false;
        try {
            android.net.LinkProperties lp = cm.getLinkProperties(v);
            if (lp == null) return false;
            java.net.InetAddress a = java.net.InetAddress.getByName(ip);   // 数字の住所（Proto.validIp 済み）＝名前は引かない
            for (android.net.RouteInfo r : lp.getRoutes()) {
                if (r.matches(a)) return true;
            }
        } catch (Exception ignored) {
        }
        return false;
    }

    private final ConnectivityManager.NetworkCallback netCb = new ConnectivityManager.NetworkCallback() {
        @Override
        public void onLinkPropertiesChanged(Network n, android.net.LinkProperties lp) {
            if (n.equals(wifiNet)) {
                myIp = v4(lp);   // 同じ網の候補を先に試すため
                java.util.List<String> dns = new java.util.ArrayList<>();
                for (java.net.InetAddress a : lp.getDnsServers()) {
                    if (a instanceof java.net.Inet4Address) dns.add(a.getHostAddress());
                }
                myMark = Find.anyMark(myIp, dns);   // どの網か（家・拠点か、よその同じ頭の網か）
            }
        }

        @Override
        public void onCapabilitiesChanged(Network n, NetworkCapabilities nc) {
            if (!n.equals(wifiNet)) return;
            boolean free = nc.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED)
                    && nc.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED);
            boolean changed = free != wifiFree;
            if (changed) android.util.Log.i("remote", "網: Wi-Fi " + (free ? "はネットに通じていて従量でない" : "はネットに通じていないか従量（Tailscale は絞る）"));
            wifiFree = free;
            if (changed) h.post(audioNow);   // 生の音か AAC かを決め直す
        }

        @Override
        public void onAvailable(Network n) {
            wifiNet = n;
            wifiFree = false;   // 網の様子の知らせ（onCapabilitiesChanged）が来るまでは絞る方
            wifiGen++;   // 網が替わった＝「Wi-Fi は届かない」を忘れる
            choke.reset();   // 網が替わった＝前の網の音の詰まりは持ち越さない（形は netChanged の audioNow で決め直す）
            pcmChoke.reset();
            android.util.Log.i("remote", "網: Wi-Fi が来た（" + n + "）");
            netChanged(false, false, "Wi-Fi が来た");
            notifyUi();
        }

        @Override
        public void onLost(Network n) {
            if (n.equals(wifiNet)) {
                wifiNet = null;
                wifiFree = false;
                netChanged(false, true, "Wi-Fi が無くなった");
            }
            notifyUi();
        }
    };

    private volatile boolean wifiFree;   // Wi-Fi がネットに通じていて従量でない（Tailscale でも絞らせない＝view の w）

    private Link linkOf(int which) {
        return which == 0 ? usbLink : which == 1 ? wifiLink : sideLink;
    }

    /** 今の道の命令の行（USB・網・Bluetooth の時は自前の道）。 */
    private Link activeLink() {
        Out.Route r = out.route();
        return r == Out.Route.USB ? usbLink : r == Out.Route.WIFI ? wifiLink : r == Out.Route.BT ? sideLink : null;
    }

    /** 会話のパネルの道＝打つ道（以前の: 打つ道でない道は止めてある＝別の道は使えない）。 */
    private Link convLink() {
        return activeLink();
    }

    /** 画面が読む今の選択肢（無い・消えた時は null）。 */
    Choice choice() {
        return choice;
    }

    private void postChoices() {
        postChoices(false);
    }

    /**
     * lost＝道が切れた・替わった・PC を替えた＝送ったカードの答えはもう来ない＝答え待ちを解く（つながり直して PC が同じ番号のカードを
     * 送り直した時に押せないまま残らない）。PC が「カードが消えた」と言った時は解かない（打った答えより先に来ても答えを捨てない）。
     */
    private void postChoices(final boolean lost) {
        h.post(new Runnable() {
            public void run() {
                if (lost && sentChoice != -1) setSentChoice(-1, -1);
                if (uiCb != null) uiCb.choices();
            }
        });
    }

    /** which＝0 USB・1 網・2 自前の道。今の道の物だけ選択肢を受ける（裏の道の古い知らせで取り違えない）。 */
    private Link.Listener linkListener(final int which) {
        return new Link.Listener() {
            public void state(Link.State s) {
                if (s == Link.State.UP) seen(which);   // 最後につながった時刻（⚙ の PC の行）
                // 1台目の鍵で通った接続だけ（USB の先が 2台目なら1台目の前の鍵に触らない）
                if (s == Link.State.UP && linkPc(which) == null) {
                    mainUp(which == 0 ? usbTurn : which == 2 ? sideTurn : wifiTurn);
                }
                if (s != Link.State.UP && choiceFrom == which && choice != null) {   // 送ってきた道が切れた＝答えられない＝消す
                    choice = null;
                    postChoices(true);
                }
                if (s != Link.State.UP && replyFrom == which) dropReplies();   // 返事のカードも
                if (s != Link.State.UP && linkOf(which) == activeLink()) mates.down();   // 今の道が切れた＝別のスマホの並びは分からない
                if (s != Link.State.UP && curFrom == which) cur = null;   // 送ってきた道が切れた時だけ消す
                Shot sh = shot;
                if (s != Link.State.UP && sh != null && sh.which == which) {   // 画像を送ってきた道が切れた＝古い画像で押さない
                    shot = null;
                    h.post(new Runnable() {
                        public void run() {
                            if (uiCb != null) uiCb.frame();
                        }
                    });
                }
                notifyUi();
            }

            public void frame(Screen.Frame f) {
                onFrame(which, f);
            }

            public void lat(long fid, long seq, int waitMs, int pcMs, long sentNanos) {   // 指から画像までの通し測り
                onLat(which, fid, seq, waitMs, pcMs, sentNanos);
            }

            public void keep(Screen.Keep k) {   // 仕上げの穴
                onKeep(which, k);
            }

            public void roi(Screen.Roi r) {   // 切った画像の位置
                onRoi(which, r);
            }

            public void moved(long fid) {   // PC の画像が動いている＝暗くしない
                if (linkOf(which) == screenLink()) lastMove = SystemClock.uptimeMillis();
            }

            public void aframe(Audio.Frame f) {   // PC の音
                onAframe(which, f);
            }

            public void aend(long seq, long pos) {
                onAend(which, seq, pos);
            }

            public void astate(String word, String value) {
                onAstate(which, word, value);
            }

            public void tapped(final long id, final String code) {
                if (!"ok".equals(code)) android.util.Log.i("remote", "画面: " + id + " を PC が押さなかった（" + code + "）");
                h.post(new Runnable() {
                    public void run() {
                        if (uiCb != null) uiCb.tapped(id, code);
                    }
                });
            }

            public void choices(Choice c) {
                if (linkOf(which) != activeLink()) return;
                choice = c.none() ? null : c;
                choiceFrom = which;
                android.util.Log.i("remote", "選択肢: " + (c.none() ? "消えた（" + c.id + "）" : c.id + "（" + c.kind + "・" + c.options.size() + " 個）"));
                postChoices();
            }

            public void answer(final long id, final int n, final String code) {
                android.util.Log.i("remote", "選択肢の答え: " + id + " の " + (n + 1) + " 番 → " + code);
                h.post(new Runnable() {
                    public void run() {
                        deliverAnswer(id, n, code);
                    }
                });
            }

            public void reply(final Reply r) {   // 返事のカード（今の道の物だけ・主のスレッドで並びに入れる）
                if (linkOf(which) != activeLink()) return;
                h.post(new Runnable() {
                    public void run() {
                        if (linkOf(which) != activeLink()) return;
                        if (replyFrom != which) {   // 別の道から来た＝前の道のカードは捨てる
                            replyMap.clear();
                            replyOrder = new long[0];
                            replyKnown = false;   // 新しい道の並びを受けるまで「並びに無い＝届いた」と決めない
                        }
                        replyFrom = which;
                        replyMap.put(r.id, r);
                        // ボタンのあるカードは、会話（会話のパネルにボタンが出るか）と注釈の数も（ボタンが出ない時の切り分け）
                        android.util.Log.i("remote", "返事の札: " + r.id + "（" + r.kind + "・本文 " + r.body.length() + " 字・釦 " + r.options.size()
                                + (r.options.isEmpty() ? "" : "・会話 " + (r.conv == null ? "不明" : r.conv.isEmpty() ? "無し（返信パネルに出す）"
                                : r.conv.substring(0, Math.min(14, r.conv.length()))) + "・注釈 " + (r.hasNotes() ? "あり" : Msg.t("terms.effort.none"))) + "）");
                        postReplies();
                    }
                });
            }

            public void replies(final long[] ids) {
                if (linkOf(which) != activeLink()) return;
                h.post(new Runnable() {
                    public void run() {
                        if (linkOf(which) != activeLink()) return;
                        if (replyFrom != which) replyMap.clear();
                        replyFrom = which;
                        replyKnown = true;
                        replyOrder = ids.clone();
                        java.util.Set<Long> keep = new java.util.HashSet<>();
                        for (long i : ids) keep.add(i);
                        replyMap.keySet().retainAll(keep);
                        retellDone();
                        postReplies();
                    }
                });
            }

            public void cursor(Screen.Cur c) {   // 映している道の物だけ（ほかの道の古いカーソルを描かない）
                if (linkOf(which) != screenLink()) return;
                curFrom = which;
                cur = c.shape == null ? null : c;
                h.post(new Runnable() {
                    public void run() {
                        if (uiCb != null) uiCb.cursor();
                    }
                });
            }

            public void note(String body) {   // 画面の接続には監視の行は来ない（監視は専用の接続・NoteService）
            }

            public void caps(boolean m) {   // サーバーのできること＝並びは「誰もいない」から（mates を言わない古いサーバーも）
                Link cl = linkOf(which);
                if (cl != null && which != 2) {   // この PC のサーバーが監視（notify）を受ける＝覚えて監視を起こす・受けない（古い版へ戻した）なら覚えを消す
                    String pid = which == 1 ? (curPc == null ? PcStore.MAIN : curPc.id) : (usbId == null ? PcStore.MAIN : usbId);
                    if (cl.noteOk()) NoteService.cap(RemoteService.this, pid);
                    else NoteService.uncap(RemoteService.this, pid);
                }
                if (linkOf(which) != activeLink()) return;
                mates.known(SystemClock.elapsedRealtime());
                notifyUi();
            }

            public void convList(final java.util.List<Conv.Item> items) {   // 会話の一覧（会話のパネルの道の物だけ・主のスレッドで・convLink）
                final Link from = linkOf(which);
                if (from == null || from != convLink()) return;
                final int conn = from.conn();
                h.post(new Runnable() {
                    public void run() {
                        if (from != convLink() || convFrom != which || from.conn() != conn || convConn != conn) return;
                        // この接続で一度でも送れた CLI の会話は、印 b が外れても送れる会話のまま（入力欄が出たり消えたりしない）。接続が替わって捨てた預かりは書きかけへ戻す
                        java.util.List<io.github.kobaaiapps.waai.core.CliKeep.Held> lost = cliKeep.apply(convPc == null ? "" : convPc, which, conn, items, from.cliSayOk(), from.cliQbOk());
                        for (io.github.kobaaiapps.waai.core.CliKeep.Held lh : lost) restoreHeld(lh);
                        convExt.retain(items);   // 一覧から消えた会話の付け足しは捨て、残りを新しいカードへ写す（pres・ka・al）
                        convExt.apply(items);
                        convItems = items;
                        // 見ている会話のカードの印（閲覧のみ・印 b・送れるカード）が替わったら logcat に 1 行
                        Conv.Item wi = null;
                        for (Conv.Item x : items) if (x.lid.equals(convWant)) wi = x;
                        String ws = wi == null ? (convWant == null ? "-" : "一覧に無い") : "ro=" + wi.ro + "・印b=" + wi.sendMark + "・送れる=" + wi.cliSay + "・待ち=" + wi.waiting + "・係 " + wi.src;
                        if (!ws.equals(convWantSig)) {
                            android.util.Log.i("remote", "会話の板: 見ている会話の札 " + ws + "（clisay の受け口 " + from.cliSayOk() + "・道 " + which + "・接続 " + conn + "）");
                            convWantSig = ws;
                        }
                        convMetas.retain(items);   // 一覧から消えた会話の素性は捨てる
                        projState.retain(items);   // 一覧から消えた会話の割り当ても（サーバーは一覧に戻った時に pa を送り直す）
                        io.github.kobaaiapps.waai.core.Can.retain(items);   // 一覧から消えた会話の can も（覚えが溜まって上限に当たらない）
                        convListed = true;
                        postConv();
                    }
                });
            }

            public void srvq(final String body) {   // サーバーの預かり（会話のパネルの道の物だけ・srvq 1 を言った接続の物だけ）
                if (linkOf(which) != convLink()) return;
                h.post(new Runnable() {
                    public void run() {
                        if (linkOf(which) != convLink() || convFrom != which || srvqWhich != which) return;
                        io.github.kobaaiapps.waai.core.SrvQ.Did[] did = new io.github.kobaaiapps.waai.core.SrvQ.Did[1];
                        boolean ch = srvqStore.apply(body, did);
                        if (did[0] != null) {
                            String kind = srvqAsked.remove(did[0].id);
                            if (kind != null && uiCb != null) uiCb.srvqDid(did[0].id, did[0].word, kind);
                        }
                        if (ch) postConv();
                    }
                });
            }

            public void side(final io.github.kobaaiapps.waai.core.Side.Ev ev) {   // 会話のサイドバー（会話のパネルの道の物だけ・見ている会話の分だけ持つ）
                if (linkOf(which) != convLink()) return;
                h.post(new Runnable() {
                    public void run() {
                        if (linkOf(which) != convLink() || convFrom != which || sideWhich != which || !ev.lid.equals(convWant)) return;
                        sideStore.put(ev);
                        postConv();
                    }
                });
            }

            public void proj(final io.github.kobaaiapps.waai.core.Proj.Ev ev) {   // 手で分けるプロジェクトの行（会話のパネルの道の物だけ・名前は記録に出さない）
                if (linkOf(which) != convLink()) return;
                h.post(new Runnable() {
                    public void run() {
                        if (linkOf(which) != convLink() || convFrom != which) return;
                        projApply(ev, which);
                    }
                });
            }

            public void arch(final io.github.kobaaiapps.waai.core.Arch.Ev ev) {   // 会話のアーカイブの行（会話のパネルの道の物だけ・名前は記録に出さない）
                if (linkOf(which) != convLink()) return;
                h.post(new Runnable() {
                    public void run() {
                        if (linkOf(which) != convLink() || convFrom != which) return;
                        archApply(ev);
                    }
                });
            }

            public void convPres(final io.github.kobaaiapps.waai.core.Presence.Line pl) {   // 会話ごとのオンライン・オフライン
                if (linkOf(which) != convLink()) return;
                h.post(new Runnable() {
                    public void run() {
                        if (linkOf(which) != convLink() || convFrom != which) return;
                        if (convExt.put(pl)) extChanged();
                    }
                });
            }

            public void convKa(final String lid, final int state) {   // 自動で再起動
                if (linkOf(which) != convLink()) return;
                h.post(new Runnable() {
                    public void run() {
                        if (linkOf(which) != convLink() || convFrom != which) return;
                        if (convExt.put(lid, state)) extChanged();
                    }
                });
            }

            public void convAlias(final String lid, final String alias) {   // 会話の呼び名
                if (linkOf(which) != convLink()) return;
                h.post(new Runnable() {
                    public void run() {
                        if (linkOf(which) != convLink() || convFrom != which) return;
                        if (convExt.putAlias(lid, alias)) extChanged();
                    }
                });
            }

            public void convQueued(final int gen, final long seq) {   // 作業中に送った発言の印（直前の cb／cbo の発言）
                if (linkOf(which) != convLink()) return;
                h.post(new Runnable() {
                    public void run() {
                        if (linkOf(which) != convLink() || convFrom != which) return;
                        if (convBoard.markQueued(gen, seq)) postConv();
                    }
                });
            }

            public void convMeta(final io.github.kobaaiapps.waai.core.ListGroup.Meta m) {   // 会話の素性（会話のパネルの道の物だけ・一覧にある会話の分だけ持つ）
                if (linkOf(which) != convLink()) return;
                h.post(new Runnable() {
                    public void run() {
                        if (linkOf(which) != convLink() || convFrom != which) return;
                        if (convMetas.put(m, convItems)) postConv();
                    }
                });
            }

            public void convStart(final String lid, final int gen) {
                if (linkOf(which) != convLink()) return;
                h.post(new Runnable() {
                    public void run() {
                        if (linkOf(which) != convLink() || convFrom != which) return;
                        if (convBoard.start(lid, gen)) {
                            sugStore.restart(lid);   // 番の始め直し＝サーバーは通しを 1 から振り直す＝その会話の候補・床・見た発言の番を忘れる
                            postConv();
                        }
                    }
                });
            }

            public void convBlock(final Conv.Block b) {
                if (linkOf(which) != convLink()) return;
                h.post(new Runnable() {
                    public void run() {
                        if (linkOf(which) != convLink() || convFrom != which) return;
                        if (convBoard.add(b)) postConv();
                    }
                });
            }

            public void convState(final int gen, final String st) {
                if (linkOf(which) != convLink()) return;
                h.post(new Runnable() {
                    public void run() {
                        if (linkOf(which) != convLink() || convFrom != which) return;
                        if (convBoard.state(gen, st)) postConv();
                    }
                });
            }

            public void convOlder(final Conv.Block b) {   // 前の方の塊（cme まで溜める）
                if (linkOf(which) != convLink()) return;
                h.post(new Runnable() {
                    public void run() {
                        if (linkOf(which) != convLink() || convFrom != which) return;
                        convBoard.older(b);
                    }
                });
            }

            public void convMoreEnd(final int gen, final long seq, final String word) {
                if (linkOf(which) != convLink()) return;
                h.post(new Runnable() {
                    public void run() {
                        if (linkOf(which) != convLink() || convFrom != which) return;
                        int n = convBoard.moreEnd(gen, seq, word);
                        if (n < 0) return;
                        android.util.Log.i("remote", "会話の板: 前の方 " + n + " 件（" + word + "）");
                        postConv();
                    }
                });
            }

            public void fronted(final String lid, final String word) {
                android.util.Log.i("remote", "会話の板: 前に出す → " + word);
                h.post(new Runnable() {
                    public void run() {
                        if (uiCb != null) uiCb.fronted(lid, word);
                    }
                });
            }

            public void topened(final String lid, final String word, final String how) {   // サーバー
                android.util.Log.i("remote", "会話の板: ターミナルで開く → " + word + (how == null ? "" : "（" + how + "）"));
                h.post(new Runnable() {
                    public void run() {
                        if (uiCb != null) uiCb.topened(lid, word, how);
                    }
                });
            }

            public void aliasd(final String lid, final String word) {   // （サーバー）
                android.util.Log.i("remote", "会話の板: 呼び名 → " + word);
                h.post(new Runnable() {
                    public void run() {
                        if (uiCb != null) uiCb.aliasd(lid, word);
                    }
                });
            }

            public void kad(final String lid, final String word) {   // （サーバー）
                android.util.Log.i("remote", "会話の板: 自動で再起動 → " + word);
                h.post(new Runnable() {
                    public void run() {
                        if (uiCb != null) uiCb.kad(lid, word);
                    }
                });
            }

            public void agents(final java.util.Map<String, Boolean> avail) {   // 使えるエージェント（会話のパネルの道の物だけ）
                final Link from = linkOf(which);
                if (from == null || from != convLink()) return;
                final int conn = from.conn();
                h.post(new Runnable() {
                    public void run() {
                        if (from != convLink() || convFrom != which || from.conn() != conn || convConn != conn) return;
                        convAgents = avail;
                        postConv();
                    }
                });
            }

            public void agentsNoLogin(final java.util.Set<String> kinds) {   // agents の直前＝同じ関所で先に置く（postConv は agents が呼ぶ）
                final Link from = linkOf(which);
                if (from == null || from != convLink()) return;
                final int conn = from.conn();
                h.post(new Runnable() {
                    public void run() {
                        if (from != convLink() || convFrom != which || from.conn() != conn || convConn != conn) return;
                        convNoLogin = kinds;
                    }
                });
            }

            public void agentsExpired(final java.util.Set<String> kinds) {   // ログイン切れの種類（agents の直前＝同じ関所で先に置く）
                final Link from = linkOf(which);
                if (from == null || from != convLink()) return;
                final int conn = from.conn();
                h.post(new Runnable() {
                    public void run() {
                        if (from != convLink() || convFrom != which || from.conn() != conn || convConn != conn) return;
                        convExpired = kinds;
                    }
                });
            }

            public void vouched(String dev, String word) {   // 本接続で送った vouch の返事を受け取る
                if (linkOf(which) != activeLink()) return;
                java.util.concurrent.BlockingQueue<String> q = vouchedWaiters.get(dev);
                if (q != null) q.offer(word == null ? "" : word);
            }

            public void vouchoked(String dev, String word, int left) {   // 本接続で送った vouchok の返事を受け取る
                if (linkOf(which) != activeLink()) return;
                java.util.concurrent.BlockingQueue<QrBulk.VouchOkReply> q = vouchokedWaiters.get(dev);
                if (q != null) q.offer(new QrBulk.VouchOkReply(dev, word == null ? "" : word, left));
            }

            public void cliCap(final String body) {   // 種類ごとの「できる事の表」の行（会話のパネルの道の物だけ・段①は覚えるだけ）
                final Link from = linkOf(which);
                if (from == null || from != convLink()) return;
                final int conn = from.conn();
                h.post(new Runnable() {
                    public void run() {
                        if (from != convLink() || convFrom != which || from.conn() != conn || convConn != conn) return;
                        io.github.kobaaiapps.waai.core.Caps.learnLine(body);
                    }
                });
            }

            public void cliCan(final String body) {   // 会話のカードごとの「できる事」の行（会話のパネルの道の物だけ・覚えたら画面を描き直す）
                final Link from = linkOf(which);
                if (from == null || from != convLink()) return;
                final int conn = from.conn();
                h.post(new Runnable() {
                    public void run() {
                        if (from != convLink() || convFrom != which || from.conn() != conn || convConn != conn) return;
                        if (io.github.kobaaiapps.waai.core.Can.learnLine(body)) postConv();
                    }
                });
            }

            public void cli(final String body) {   // CLI の会話の行（会話のパネルの道の物だけ・中身は記録に出さない）
                final Link from = linkOf(which);
                if (from == null || from != convLink()) return;
                final int conn = from.conn();
                h.post(new Runnable() {
                    public void run() {
                        if (from != convLink() || convFrom != which || from.conn() != conn || convConn != conn) return;
                        gotCli(body);
                    }
                });
            }

            public void anewed(final String kind, final String lid, final String word) {
                android.util.Log.i("remote", "会話の板: エージェントを始めた訳 → " + word);
                h.post(new Runnable() {
                    public void run() {
                        deliverAnewed(kind, lid, word);
                    }
                });
            }

            public void slash(final io.github.kobaaiapps.waai.core.Slash.Got got) {   // 「/」の一覧（会話のパネルの道の物だけ・中身は記録に出さない）
                if (linkOf(which) != convLink()) return;
                h.post(new Runnable() {
                    public void run() {
                        if (linkOf(which) != convLink() || convFrom != which) return;
                        gotSlash(got);
                    }
                });
            }

            public void obj(final io.github.kobaaiapps.waai.core.Objs.Ev ev) {   // 物の中身の運びの 1 行（会話のパネルの道の物だけ・主のスレッドで組み立てる）
                if (linkOf(which) != convLink()) return;
                h.post(new Runnable() {
                    public void run() {
                        if (linkOf(which) != convLink() || convFrom != which) return;
                        objFeed(ev);
                    }
                });
            }

            public void cmodel(final io.github.kobaaiapps.waai.core.Model.Cur c) {   // 見ている会話のモデル・エフォート（会話のパネルの道の物だけ）
                if (linkOf(which) != convLink()) return;
                h.post(new Runnable() {
                    public void run() {
                        if (linkOf(which) != convLink() || convFrom != which) return;
                        gotModel(c);
                    }
                });
            }

            public void cmhow(final String lid, final String how) {   // 見ている会話の替え方（会話のパネルの道の物だけ）
                if (linkOf(which) != convLink()) return;
                h.post(new Runnable() {
                    public void run() {
                        if (linkOf(which) != convLink() || convFrom != which) return;
                        cmhows.put(lid, how);
                        if (uiCb != null) uiCb.cmodel(lid);
                    }
                });
            }

            public void cmperm(final io.github.kobaaiapps.waai.core.Model.Perm pm) {   // 見ている会話の権限（会話のパネルの道の物だけ）
                if (linkOf(which) != convLink()) return;
                h.post(new Runnable() {
                    public void run() {
                        if (linkOf(which) != convLink() || convFrom != which) return;
                        cmperms.put(pm.lid, pm);
                        if (uiCb != null) uiCb.cmodel(pm.lid);
                    }
                });
            }

            public void term(final io.github.kobaaiapps.waai.core.Term.Ev ev) {   // ターミナル（開いた道の物だけ）
                final Link from = linkOf(which);
                if (from == null) return;
                final int conn = from.conn();
                h.post(new Runnable() {
                    public void run() {
                        termEv(from, conn, ev);
                    }
                });
            }

            public void cmsaid(final String lid, final String word) {
                android.util.Log.i("remote", "会話の板: モデルを替えた訳 → " + word);
                h.post(new Runnable() {
                    public void run() {
                        cmSaidPerm = cmSaidIsPerm();   // 権限の頼みの訳か（画面が字を選ぶ）
                        if (uiCb != null) uiCb.cmsaid(lid, word);
                    }
                });
            }

            public void usage(final io.github.kobaaiapps.waai.core.Model.Usage u) {
                final Link from = linkOf(which);
                if (from == null) return;
                final int conn = from.conn(), gen = pcGen;
                final String pc = convPcId();
                h.post(new Runnable() {
                    public void run() {
                        if (from != convLink() || from.conn() != conn || gen != pcGen || !pc.equals(convPcId())) return;
                        if (usageCache.accept(pc, gen, which, conn, u) && uiCb != null) uiCb.usage();
                    }
                });
            }

            public void fg(final boolean on) {   // PC の前のウィンドウが Claude のアプリか（今の道の物だけ・値は Link が持つ＝Out.claudeFront）
                if (linkOf(which) != activeLink()) return;
                h.post(new Runnable() {
                    public void run() {
                        if (uiCb != null) uiCb.fg();
                    }
                });
            }

            public void fgNo() {   // Claude の時だけ打つ字をサーバーが打たなかった（今の道の物だけ）
                if (linkOf(which) != activeLink()) return;
                android.util.Log.i("remote", "文字の欄: 前の窓が Claude でないので受け口が打たなかった");
                h.post(new Runnable() {
                    public void run() {
                        if (uiCb != null) uiCb.fgNo();
                    }
                });
            }

            public void fsaved(int fid, String word, String path) {   // 置いた場所は記録に出さない（訳の語だけ）
                android.util.Log.i("remote", "ファイル: " + fid + " の訳 → " + word);
                gotSaved(fid, word, path);
            }

            public void csaid(final String lid, final String word, final String head) {   // 打った字は記録に出さない
                android.util.Log.i("remote", "会話の板: 打った訳 → " + word);
                h.post(new Runnable() {
                    public void run() {
                        deliverCsaid(lid, word, head);
                    }
                });
            }

            public void cfwdd(final String from, final String to, final String word) {   // 転送した字は記録に出さない（訳の語だけ）
                android.util.Log.i("remote", "会話の板: 転送の訳 → " + word);
                h.post(new Runnable() {
                    public void run() {
                        if (uiCb != null) uiCb.cfwdd(from, to, word);
                    }
                });
            }

            public void mates(java.util.Map<String, String> devs) {   // 同じ PC の別の端末と役（今の道の物だけ）
                if (linkOf(which) != activeLink()) return;
                mates.mates(devs, SystemClock.elapsedRealtime());
                android.util.Log.i("remote", "別の電話: この PC に " + devs);
                notifyUi();
            }

            public void mons(Screen.Mons m) {   // PC の画面の並び（映している道の物だけ）＝替えるボタンを出し入れ・字を替える
                if (linkOf(which) != screenLink()) return;
                android.util.Log.i("remote", "画面: PC の画面の並び " + java.util.Arrays.toString(m.nums));
                notifyUi();
            }

            public void zoom(final int milli) {   // 別の端末のパッドの拡大（映している道の物だけ）
                if (linkOf(which) != screenLink()) return;
                h.post(new Runnable() {
                    public void run() {
                        if (uiCb != null) uiCb.zoom(milli);
                    }
                });
            }

            public void hinted(final String code, final String head) {   // 書くパネルの空の「送る」の訳（画面が無い時は捨てる＝帯に出すだけの知らせ）
                android.util.Log.i("remote", "候補の訳: " + code);   // 送った字は記録に出さない
                h.post(new Runnable() {
                    public void run() {
                        deliverHinted(code, head);
                    }
                });
            }

            public void said(final long id, final String code, final String head) {
                android.util.Log.i("remote", "返事の訳: " + id + " → " + code);
                h.post(new Runnable() {
                    public void run() {
                        deliverSaid(id, code, head);
                    }
                });
            }

            public void released() {
                out.tcpReleased();
                h.post(new Runnable() {
                    public void run() {
                        if (uiCb != null) uiCb.released();
                    }
                });
            }

            public void addrs(java.util.List<Addrs.Cand> told) {
                tellAddrs(which, told);   // USB でつないでいる間も覚える（抜いて家・外から Tailscale で使う時に要る）
            }

            public void host(String id, String label, byte[] key) {   // PC の名乗り＝1台目の名前が分からなければ覚える
                tellHost(which, id, label, key);
            }
        };
    }

    private static Out.Tcp tcp(final Link l) {
        return new Out.Tcp() {
            public boolean up() {
                return l.state() == Link.State.UP;
            }

            public boolean send(String cmd) {
                return l.send(cmd);
            }

            public void move(int dx, int dy) {
                l.move(dx, dy);
            }

            public boolean fine() {
                return l.fine();
            }

            public boolean mods() {
                return l.mods();
            }

            public int conn() {
                return l.conn();
            }

            public boolean paste() {
                return l.paste();
            }

            public boolean shiftOk() {
                return l.shiftOk();
            }

            public boolean choices() {
                return l.choicesOk();
            }

            public boolean replies() {
                return l.replyOk();
            }

            public boolean sayBack() {
                return l.sayBackOk();
            }

            public boolean zoomLink() {
                return l.zoomLinkOk();
            }

            public boolean seen() {
                return l.seenOk();
            }

            public boolean conv() {
                return l.convOk();
            }

            public boolean convSay() {
                return l.convSayOk();
            }

            public boolean agents() {
                return l.agentsOk();
            }

            public boolean agentsReadOnly() {
                return l.agentsReadOnly();
            }

            public boolean cliLive() {
                return l.cliOk();
            }

            public boolean cliAgy() {
                return l.cliAgyOk();
            }

            public boolean cliAcp() {
                return l.cliAcpOk();
            }

            public boolean cliCap() {
                return l.cliCapOk();
            }

            public boolean cliAuth() {
                return l.cliAuthOk();
            }

            public boolean cliAuth2() {
                return l.cliAuth2Ok();
            }

            public boolean cliOpts() {   // サーバー
                return l.cliOptsOk();
            }

            public boolean cliNew2() {   // サーバー
                return l.cliNew2Ok();
            }

            public boolean vouch() {
                return l.vouchOk();
            }

            public boolean vouchAdm() {
                return l.vouchAdmOk();
            }

            public boolean files() {
                return l.filesOk();
            }

            public boolean afiles() {
                return l.afilesOk();
            }

            public boolean slash() {
                return l.slashOk();
            }

            public boolean model() {
                return l.modelOk();
            }

            public boolean cmAny() {   // （サーバー）
                return l.cmAnyOk();
            }

            public boolean cmPerm() {   // （サーバー）
                return l.cmPermOk();
            }

            public boolean term2() {   // （サーバー）
                return l.term2Ok();
            }

            public boolean usage() {
                return l.usageOk();
            }

            public boolean usage2() {
                return l.usage2Ok();
            }

            public boolean objs() {
                return l.objsOk();
            }

            public boolean objFile() {
                return l.objFileOk();
            }

            public boolean preview() {   // プレビュー
                return l.previewOk();
            }

            public boolean slash2() {
                return l.slash2Ok();
            }

            public boolean slash3() {   // （サーバー）
                return l.slash3Ok();
            }

            public boolean cliNew3() {   // （サーバー）
                return l.cliNew3Ok();
            }

            public boolean cliMkdir() {   // （サーバー caps climkdir）
                return l.cliMkdirOk();
            }

            public boolean smeta() {
                return l.smetaOk();
            }

            public boolean proj() {   // （サーバー）
                return l.projOk();
            }

            public boolean projo() {   // （サーバー）
                return l.projoOk();
            }

            public boolean projPin() {   // サーバー（caps projpin）
                return l.projPinOk();
            }

            public boolean arch() {   // （サーバー）
                return l.archOk();
            }

            public boolean side() {   // （サーバー）
                return l.sideOk();
            }

            public boolean ctxu() {   // （サーバー）
                return l.ctxuOk();
            }

            public boolean cmore() {   // 会話の前の方を読む
                return l.cmoreOk();
            }

            public boolean topen() {   // サーバー: 会話を PC のターミナルのウィンドウで開く
                return l.topenOk();
            }

            public boolean cbq() {   // 作業中に送った発言の印
                return l.cbqOk();
            }

            public boolean presence() {   // 会話ごとのオンライン・オフライン
                return l.presOk();
            }

            public boolean alias() {   // 会話の呼び名
                return l.aliasOk();
            }

            public boolean keepalive() {   // 裏の会話の「自動で再起動」
                return l.kaOk();
            }

            public boolean cliAllSel() {   // サーバー
                return l.cliAllSelOk();
            }

            public boolean cliSay() {   // サーバー
                return l.cliSayOk();
            }

            public boolean cliSay2() {   // サーバー
                return l.cliSay2Ok();
            }

            public boolean cliSayNl() {   // サーバー
                return l.cliSayNlOk();
            }

            public boolean cliSayNl2() {   // サーバー
                return l.cliSayNl2Ok();
            }

            public boolean cliStop() {   // サーバー
                return l.cliStopOk();
            }

            public boolean permMark() {   // caps permmark
                return l.permMarkOk();
            }

            public boolean cliQ() {   // サーバー
                return l.cliQOk();
            }

            public boolean srvQ() {   // サーバーの預かり
                return l.srvQOk();
            }

            public boolean cliDlg() {   // 画面を閉じて送る
                return l.cliDlgOk();
            }

            public boolean xfwd() {   // 会話の転送
                return l.xfwdOk();
            }

            public boolean sug() {   // 入力欄の上の候補
                return l.sugOk();
            }

            public boolean sugWhy() {   // 候補が出ない訳
                return l.sugWhyOk();
            }

            public boolean agyBoost() {
                return l.agyBoostOk();
            }

            public boolean nativeConv() {
                return l.nativeOk();
            }

            public boolean nativeSay() {
                return l.nsayOk();
            }

            public boolean nativeNote() {
                return l.cxnoteOk();
            }

            public boolean cxModel() {
                return l.cxmodelOk();
            }

            public boolean claudeFront() {
                return l.claudeFront();
            }

            public int queued() {
                return l.queued();
            }

            public boolean hint() {
                return l.hintOk();
            }

            public int peers() {
                return l.peers();
            }

            public boolean screen() {
                return l.screenOk();
            }

            public boolean nlOk() {
                return l.nlOk();
            }

            public boolean gestOk() {
                return l.gestOk();
            }

            public boolean fbOk() {
                return l.fbOk();
            }

            public void wheelFine(int v, int h) {
                l.wheelFine(v, h);
            }
        };
    }

    int port() {
        PcStore.Pc c = curPc;
        int p = c != null ? c.port : pair.getInt("port", 18777);
        return Proto.validPort(p) ? p : 18777;
    }

    /** PC の番号・証明書の値（USB の道はいつもこれ）。 */
    int mainPort() {
        int p = pair.getInt("port", 18777);
        return Proto.validPort(p) ? p : 18777;
    }

    String mainPin() {
        String p = pair.getString("pin", null);
        return Proto.unhex(p) == null ? null : p;
    }

    // ---- （P-USB・設計 1章 A1）
    // USB の先の PC は、サーバーが adb で知らせる（UsbHelloReceiver「known」・PairPcReceiver の usb）。知らせが無い・抜いた＝1台目（古い版通り）。
    // 知らせを受けた時（＝挿した時・アプリを開いた時）だけ、今の相手をその PC へ替える（映している・書いている間は聞く・手で選んで 1 分は替えない）。
    // USB の道は「USB の先の PC＝今の相手」の時だけ使う（Router.usbOther）。抜いても前の PC へは戻らない（網の道で続く）。

    private SharedPreferences usbPrefs;
    private volatile String usbId;           // USB の先のカードの id（MAIN か 2台目の id・null＝分からない＝1台目）
    private volatile PcStore.Pc usbSnap;     // usbLink の今の試しのカード（null＝1台目）
    private volatile PcStore.Pc sideSnap;    // BLE の自前の道の今の試しのカード（null＝1台目）

    /** その道（0＝USB・1＝網・2＝自前の道）の接続の相手のカード（null＝1台目）。 */
    private PcStore.Pc linkPc(int which) {
        return which == 1 ? curPc : which == 0 ? usbSnap : sideSnap;
    }
    private volatile long manualAt = Long.MIN_VALUE / 2;   // 最後に手で相手を選んだ時刻

    /** USB の先の 2台目のカード（null＝1台目）。 */
    PcStore.Pc usbPc() {
        return UsbPick.pc(usbId, pcCache);
    }

    private int snapPort() {
        PcStore.Pc u = usbSnap;
        return u != null && Proto.validPort(u.port) ? u.port : mainPort();
    }

    /** USB の先が今の相手でない（USB の道を使わない）。 */
    boolean usbOther() {
        PcStore.Pc c = curPc;
        return UsbPick.other(c == null ? null : c.id, usbId, pcCache);
    }

    /**
     * 線（USB・AC）で電気をもらっているか（読めない時は 真＝印を捨てない）。抜いた・無線の充電・台（dock）は偽＝アプリが落ちている間に
     * 抜いた時、前の PC の印を残さない（スマホは PC の USB で USB powered）。ノート PC の USB-C（PD）からの
     * 給電はスマホによって AC と出る見込み＝AC も許す（壁の充電器へ挿し替えた時の古い印は残り得る＝証明書の値で固定なので別の PC へは届かない）。
     */
    static boolean usbPowered(android.content.Context c) {
        try {
            Intent b = c.registerReceiver(null, new android.content.IntentFilter(Intent.ACTION_BATTERY_CHANGED));
            int p = b == null ? -1 : b.getIntExtra(android.os.BatteryManager.EXTRA_PLUGGED, -1);
            return p == -1 || p == android.os.BatteryManager.BATTERY_PLUGGED_USB || p == android.os.BatteryManager.BATTERY_PLUGGED_AC;
        } catch (RuntimeException e) {
            return true;
        }
    }

    private boolean powered() {
        return usbPowered(this);
    }

    /** ターミナルを開く本人確認の猶予（同じ PC・同じ接続で、設定の分の内・画面が消えたら失効）。担当が終われば一緒に無くなる＝アプリが終わった時の失効。 */
    private final io.github.kobaaiapps.waai.core.TermAuth termAuth = new io.github.kobaaiapps.waai.core.TermAuth();
    private final android.content.BroadcastReceiver screenOffRx = new android.content.BroadcastReceiver() {
        public void onReceive(android.content.Context c, Intent i) {
            termAuth.invalidate();
        }
    };

    /** 本人確認が通った（今の PC・接続で）。 */
    void termAuthOk() {
        termAuth.ok(io.github.kobaaiapps.waai.core.TermAuth.key(convPcId(), convFrom, convConn), android.os.SystemClock.elapsedRealtime());
    }

    /** 本人確認の猶予が今も有効か（minutes＝設定・0 は毎回）。 */
    boolean termAuthValid(int minutes) {
        return termAuth.valid(io.github.kobaaiapps.waai.core.TermAuth.key(convPcId(), convFrom, convConn), android.os.SystemClock.elapsedRealtime(), minutes);
    }

    void termAuthInvalidate() {
        termAuth.invalidate();
    }

    // 抜いた＝USB の先の印を捨てる（次に挿した PC がまた知らせる・知らせない古いサーバーなら1台目）
    private final android.content.BroadcastReceiver unplugRx = new android.content.BroadcastReceiver() {
        public void onReceive(android.content.Context c, Intent i) {
            if (usbPrefs.getString(UsbHelloReceiver.KEY_HOST, null) != null) usbPrefs.edit().clear().apply();
        }
    };

    // 印は host と at の 2 つを書く（キーごとに聞き手が呼ばれる）＝投げる前に前の分を外して 1 回にまとめる
    private final Runnable usbMarkedRun = new Runnable() { public void run() { usbMarked(); } };
    private final SharedPreferences.OnSharedPreferenceChangeListener usbChanged = new SharedPreferences.OnSharedPreferenceChangeListener() {
        public void onSharedPreferenceChanged(SharedPreferences sp, String k) {
            h.removeCallbacks(usbMarkedRun);
            h.post(usbMarkedRun);   // カードの知らせ（pcsChanged）の後に
        }
    };
    /** 前に替えるかを決めた USB の先（同じ PC の知らせが続いても＝サーバーの起こし直し・替え直さない・抜くと忘れる）。 */
    private String usbActed;

    /** 画面に出す USB の知らせ（替えた・替える？）。go＝押すと替える先の id。 */
    static final class UsbNote {
        final String text, go, goText;
        final long until;

        UsbNote(String text, String go, String goText, long until) {
            this.text = text;
            this.go = go;
            this.goText = goText;
            this.until = until;
        }
    }

    volatile UsbNote usbNote;

    /** 画面から: 今出す USB の知らせ（無ければ null）。 */
    UsbNote usbNote() {
        UsbNote n = usbNote;
        return n != null && SystemClock.elapsedRealtime() < n.until ? n : null;
    }

    private String labelOf(String id) {
        return PcStore.MAIN.equals(id) ? PcStore.label(null) : PcStore.label(PcStore.find(pcCache, id));
    }

    /** USB の先の印が替わった（挿した・自動で登録した・抜いた）・アプリを開いた（主のスレッド）。 */
    private void usbMarked() {
        String id = UsbPick.resolve(usbPrefs.getString(UsbHelloReceiver.KEY_HOST, null), mainPc(), pcCache);
        String was = usbId;
        usbId = id;
        if (usbActed == null) usbActed = usbPrefs.getString(UsbHelloReceiver.KEY_ACTED, null);   // 起き直しても覚えている
        if (id == null) {
            if (was != null) android.util.Log.i("remote", "USB の先: 抜いた（USB は1台目へ）");
            usbActed = null;
            usbNote = null;
            usbProbe = false;
            step();
            notifyUi();
            return;
        }
        android.util.Log.i("remote", "USB の先: " + labelOf(id) + "（" + id + "）");
        PcStore.Pc c = curPc;
        String cur = c == null ? PcStore.MAIN : c.id;
        long now = SystemClock.elapsedRealtime();
        Ui u = uiCb;
        boolean again = id.equals(usbActed);   // 同じ PC の知らせが続いた＝替え直さない（知らせのカードも残す）
        if (!again) usbPrefs.edit().putString(UsbHelloReceiver.KEY_ACTED, id).apply();   // 聞き手が呼ばれても again で何もしない
        usbActed = id;
        UsbPick.Act act = again ? UsbPick.Act.NONE : UsbPick.decide(cur, id, ui.getBoolean("usbAuto", true), now, manualAt, u != null && u.busy());
        if (again) {
            if (id.equals(cur)) probe(false);
        } else if (act == UsbPick.Act.SWITCH) {
            switchPc(id);
            lastWhy = Msg.t("rs.usb_switched", "pc", labelOf(id));
            usbNote = new UsbNote(Msg.t("usb.switched", "pc", labelOf(id)), cur, Msg.t("usb.back", "pc", labelOf(cur)), now + 8000);
        } else if (act == UsbPick.Act.ASK) {
            usbNote = new UsbNote(Msg.t("usb.ask", "pc", labelOf(id)), id, Msg.t("usb.go"), now + 30000);
        } else {
            usbNote = null;
            if (id.equals(cur)) probe(false);   // 今の相手が USB の先＝すぐ USB を試す（A6・届けば上へ）
        }
        notifyUi();
    }

    /** 画面から（丸の長押し・⚙・知らせのボタン）: 手で相手の PC を選んだ（1 分は挿しても替えない）。 */
    void pickPc(String id) {
        cancelFallback();
        manualAt = SystemClock.elapsedRealtime();
        usbNote = null;
        switchPc(id);
    }

    String pin() {
        PcStore.Pc c = curPc;
        String p = c != null ? c.pin : pair.getString("pin", null);
        return Proto.unhex(p) == null ? null : p;
    }

    String pc() {
        PcStore.Pc c = curPc;
        String p = c != null ? c.pc : pair.getString("pc", null);
        return Proto.validIp(p) ? p : null;
    }

    // ---- 相手の PC を替える。PC（main）は今までどおり "pair" の設定・2台目からは "pcs" のカード。
    // USB（adb reverse）と Bluetooth は PC へ届く道＝PC の時だけ（Router の otherPc）。

    private SharedPreferences pcs;
    private volatile PcStore.Pc curPc;   // 今の相手（null＝PC）
    /** 同じ PC につないでいた別のスマホと分かれた知らせ（画面が読む）。 */
    final io.github.kobaaiapps.waai.core.Mates mates = new io.github.kobaaiapps.waai.core.Mates();
    private volatile int pcGen;          // 相手を替えた回数（替える前に始めた試しの答えを捨てる）

    private void loadCur() {
        pcCache = PcStore.load(pcs.getString(PairPcReceiver.KEY_LIST, null));
        // 並びを手で決めていれば起動の最初は並びの一番上（決めていなければ前につないでいた台）
        java.util.List<String> ids = new java.util.ArrayList<>();
        if (mainPc().has()) ids.add(PcStore.MAIN);
        for (PcStore.Pc pc : pcCache) ids.add(pc.id);
        String id = PcStore.startId(ids, ui.getString("pcOrder", ""), ui.getString("cur", PcStore.MAIN));
        curPc = PcStore.MAIN.equals(id) ? null : PcStore.find(pcCache, id);
    }

    private volatile java.util.List<PcStore.Pc> pcCache = java.util.Collections.emptyList();   // カードの写し（変化の知らせで読み直す）

    /** 画面が読む: 選べる PC の並び（PC は入れない・写し＝描くたびに設定を読み直さない）。 */
    java.util.List<PcStore.Pc> pcList() {
        return pcCache;
    }

    /** 画面が読む: 今の相手（null＝PC）。 */
    PcStore.Pc curPc() {
        return curPc;
    }

    /** ⚙ から: 2台目からの PC のカードを消す（今の相手ならカードの変化の知らせで PC へ替わる）。PC の側の鍵は PC で revoke。 */
    void removePc(String id) {
        String pin;
        synchronized (PcStore.LOCK) {
            java.util.List<PcStore.Pc> l = PcStore.load(pcs.getString(PairPcReceiver.KEY_LIST, null));
            PcStore.Pc gone = PcStore.find(l, id);
            if (gone == null) return;
            pin = gone.pin;
            pcs.edit().putString(PairPcReceiver.KEY_LIST, PcStore.save(PcStore.remove(l, id))).apply();
        }
        ui.edit().remove("seen." + id).apply();   // 最後につながった時刻も
        resumeForgetPc(id);   // 開き直しの覚え（会話の題を含む）も
        forgetMarks(pin);
    }

    /** 連携を消した PC の、開き直しの覚え（画面が書く・core/Resume）を消す。 */
    private void resumeForgetPc(String id) {
        if (io.github.kobaaiapps.waai.core.Resume.forPc(ui.getString(io.github.kobaaiapps.waai.core.Resume.KEY, null), id)) {
            ui.edit().remove(io.github.kobaaiapps.waai.core.Resume.KEY).apply();
        }
    }

    /** 連携を外した PC で覚えた網の印を消す（カードの付く公開のビルドの印だけ・同じ PC が別のカードで残っていれば消さない）。 */
    private void forgetMarks(String pin) {
        String owner = Find.owner(pin), saved = ui.getString("find_marks", null);
        if (owner == null || saved == null) return;
        PcStore.Main m = mainPc();
        if (m.has() && owner.equals(Find.owner(m.pin))) return;
        for (PcStore.Pc p : PcStore.load(pcs.getString(PairPcReceiver.KEY_LIST, null))) {
            if (owner.equals(Find.owner(p.pin))) return;
        }
        ui.edit().putString("find_marks", Find.forget(saved, owner)).apply();
    }


    /** 1台目（"pair" の設定）の写し。 */
    PcStore.Main mainPc() {
        return PairReceiver.load(pair);
    }

    /** 1台目と 2台目からの並びが替わった＝画面に出す1台目の名前を当て直す。 */
    private void showMain() {
        PcStore.show(mainPc(), pcCache);
    }

    /**
     * ⚙: 1台目を消す（鍵・証明書の値・住所・名前・Bluetooth の相手＝その PC の物かもしれない・スマホの側の致1）。今の相手なら 2台目の頭へ替える。
     * PC の側の鍵は PC で revoke。替えた相手の名前を返す（替えなければ null）。
     */
    String removeMain() {
        String pin = mainPc().pin;
        synchronized (PcStore.LOCK) {
            SharedPreferences.Editor e = pair.edit();
            PairReceiver.put(e, PcStore.EMPTY);   // Bluetooth の相手も外れる
            e.commit();
        }
        ui.edit().remove("seen." + PcStore.MAIN).apply();
        resumeForgetPc(PcStore.MAIN);
        forgetMarks(pin);
        applyPrefs();   // Bluetooth の相手を外したのを BtHid へ
        showMain();
        java.util.List<PcStore.Pc> l = pcList();
        if (curPc == null && !l.isEmpty()) {
            switchPc(l.get(0).id);
            return PcStore.name(l.get(0));
        }
        if (curPc == null) retarget(null, PcStore.MAIN);   // 1台目のまま（鍵なし）＝前の道を離し・画像を捨てて鍵の無い印へ（スマホの側）
        else usbLink.stop();   // USB は1台目の鍵（もう無い）
        notifyUi();
        return null;
    }

    /**
     * ⚙: 2台目 id を1台目にする（USB でも使う）。前の1台目は名前が分かれば 2台目へ・分からなければ捨てる（PcStore.promote）。
     * 相手は1台目（main）へ替える。
     */
    boolean promotePc(String id) {
        PcStore.Swap s;
        synchronized (PcStore.LOCK) {
            java.util.List<PcStore.Pc> l = PcStore.load(pcs.getString(PairPcReceiver.KEY_LIST, null));
            PcStore.Main old = mainPc();
            java.util.Map<String, Long> seen = PairReceiver.seen(this, l);
            s = PcStore.promote(old, l, id, seen);
            if (s == null) return false;
            SharedPreferences.Editor e = pair.edit();
            PairReceiver.put(e, s.main);   // Bluetooth の相手は PC ごと＝カードと一緒に入れ替わる
            e.commit();
            // 最後につながった時刻もカードと一緒に移す（新しい1台目＝その 2台目の時刻・2台目へ移った前の1台目＝前の main の時刻）
            SharedPreferences.Editor u = ui.edit();
            long seenNew = ui.getLong("seen." + id, 0), seenOld = ui.getLong("seen." + PcStore.MAIN, 0);
            u.remove("seen." + id);
            if (seenNew > 0) u.putLong("seen." + PcStore.MAIN, seenNew);
            else u.remove("seen." + PcStore.MAIN);
            for (PcStore.Pc p : s.list) {
                if (old.key != null && old.key.equals(p.key) && seenOld > 0) u.putLong("seen." + p.id, seenOld);
            }
            u.apply();
            String oldNewId = null;   // 前の1台目が 2台目へ移った時の id（印・並びを引き継ぐ）
            for (PcStore.Pc p : s.list) if (old.key != null && old.key.equals(p.key)) oldNewId = p.id;
            carryPcMarks(id, oldNewId);
            pcs.edit().putString(PairPcReceiver.KEY_LIST, PcStore.save(s.list)).commit();   // 知らせ（pcsChanged）が今の相手を読み直す
        }
        PcStore.Pc was = curPc;
        // スマホの側の: 相手が1台目のまま（または今の相手を1台目にした）＝相手の PC が替わる＝後始末を全部（押したまま・画像・試しの世代）
        if (was == null || was.id.equals(id)) retarget(null, PcStore.MAIN);
        else {
            usbLink.stop();   // 2台目を見ている＝USB（1台目の鍵）だけ起こし直す
            applyBtPeer();
            applyLinks();
        }
        showMain();
        notifyUi();
        return true;
    }

    // ---- Bluetooth の相手は PC ごと（1台目は "pair" の "bt"・2台目からはカードの欄）。今見ている PC の物を BtHid へ当てる。

    /** 今見ている PC の id（main かカードの id）。 */
    private String curPcId() {
        PcStore.Pc c = curPc;
        return c == null ? PcStore.MAIN : c.id;
    }

    /** id の PC の Bluetooth の相手（決めていなければ null）。 */
    String btPeer(String id) {
        return PcStore.btOf(mainPc(), PcStore.load(pcs.getString(PairPcReceiver.KEY_LIST, null)), id);
    }

    /** 今見ている PC の相手を BtHid へ（主のスレッド）。 */
    private void applyBtPeer() {
        if (bt == null) return;
        String id = curPcId();
        PcStore.Main m = mainPc();
        java.util.List<PcStore.Pc> l = PcStore.load(pcs.getString(PairPcReceiver.KEY_LIST, null));
        bt.setPinned(PcStore.btOf(m, l, id), id, PcStore.btKey(m, l, id), PcStore.btOthers(m, l, id));
    }

    /** ⚙: id の PC の相手を決める（addr＝null は解除）。 */
    void setBtPeer(String id, String addr) {
        writeBtPeer(id, addr);
        applyBtPeer();
        notifyUi();
    }

    private void writeBtPeer(String id, String addr) {
        String a = PcStore.btAddr(addr);
        synchronized (PcStore.LOCK) {
            if (PcStore.MAIN.equals(id)) {
                SharedPreferences.Editor e = pair.edit();
                if (a != null) e.putString("bt", a);
                else e.remove("bt");
                e.apply();
                return;
            }
            java.util.List<PcStore.Pc> l = PcStore.load(pcs.getString(PairPcReceiver.KEY_LIST, null));
            PcStore.Pc p = PcStore.find(l, id);
            java.util.List<PcStore.Pc> n = p == null ? null : PcStore.upsert(l, p.withBt(a));
            if (n != null) pcs.edit().putString(PairPcReceiver.KEY_LIST, PcStore.save(n)).apply();
        }
    }

    // ---- 台（PC）のボタンの並びと名前（並びはスマホに覚える・名前は手で直した物だけ守り、ほかは PC の名乗りに合わせる）

    /** 登録の順（1台目→2台目以降・鍵の無い消した1台目は入れない）の id。 */
    private java.util.List<String> pcIdsRegistered() {
        java.util.List<String> ids = new java.util.ArrayList<>();
        if (mainPc().has() || curPc == null) ids.add(PcStore.MAIN);
        for (PcStore.Pc pc : pcList()) ids.add(pc.id);
        return ids;
    }

    /** 画面が読む: 台のボタンの並び（id・1台目は main）。覚えた並び→無い物は登録の順。 */
    java.util.List<String> pcOrder() {
        return PcStore.order(pcIdsRegistered(), ui.getString("pcOrder", ""));
    }

    /** ⚙: 台のボタンを 1 つ上（-1）か下（1）へ動かして覚える。 */
    void movePc(String id, int delta) {
        ui.edit().putString("pcOrder", PcStore.move(pcIdsRegistered(), ui.getString("pcOrder", ""), id, delta)).apply();
        notifyUi();
    }

    /**
     * 名前を手で直した PC（この名前は PC の名乗りで書き換えない）か。印 pcHand（⚙ の「名前変更」から）に載るか、
     * 最後に PC から覚えた名前（pcLearn.<id>）と今の名前が違えば手で直したと見なす。
     */
    boolean pcNameHand(String id) {
        return PcStore.isHand(ui.getString("pcHand", ""), id, ui.getString("pcLearn." + id, null), pcLabelOf(id));
    }

    private String pcLabelOf(String id) {
        if (PcStore.MAIN.equals(id)) return mainPc().label;
        PcStore.Pc p = PcStore.find(pcList(), id);
        return p == null ? null : p.label;
    }

    /**
     * 以前の一度きりの移し（PC ごと・名乗りが初めて来た時）: 印も「最後に覚えた名前」も無い PC は、今の名前を PC から覚えた名前として覚える
     * ＝その後の PC の名乗りで読み直せる（前は最初の名前を上書きしなかった＝サーバーが昔送った「開発」のまま残っていた）。
     * 古い版に手で直した名前は印が無く区別できない＝一度だけ PC の名乗りに替わる（直し直せば守られる）。
     */
    private void pcLearnSeed(String id) {
        if (ui.getString("pcLearn." + id, null) != null || PcStore.inCsv(ui.getString("pcHand", ""), id)) return;
        String now = pcLabelOf(id);
        if (now != null) ui.edit().putString("pcLearn." + id, now).apply();
    }

    /** 名前の印（手で直した・最後に覚えた名前）と並びの id を、1台目にする入れ替えで引き継ぐ（main ↔ 2台目の id）。 */
    private void carryPcMarks(String promotedId, String oldMainNewId) {
        String hand = ui.getString("pcHand", ""), order = ui.getString("pcOrder", "");
        String learnNew = ui.getString("pcLearn." + promotedId, null), learnOld = ui.getString("pcLearn." + PcStore.MAIN, null);
        SharedPreferences.Editor e = ui.edit();
        e.putString("pcHand", PcStore.swapMain(hand, promotedId, oldMainNewId));
        e.remove("pcLearn." + promotedId).remove("pcLearn." + PcStore.MAIN);
        if (learnNew != null) e.putString("pcLearn." + PcStore.MAIN, learnNew);
        if (learnOld != null && oldMainNewId != null) e.putString("pcLearn." + oldMainNewId, learnOld);
        if (!order.isEmpty()) e.putString("pcOrder", PcStore.swapMain(order, promotedId, oldMainNewId));   // 新しい1台目は元の 2台目の位置・前の1台目は新しい id で元の位置
        e.apply();
    }

    /** ⚙: 名前を直す（id＝main は1台目）。形の違う名前は false。 */
    boolean renamePc(String id, String label) {
        if (!PcStore.validLabel(label)) return false;
        ui.edit().putString("pcHand", PcStore.csvAdd(ui.getString("pcHand", ""), id)).apply();   // 手で直した名前は PC の名乗りで書き換えない
        synchronized (PcStore.LOCK) {
            if (PcStore.MAIN.equals(id)) {
                pair.edit().putString("label", label).apply();   // 名前だけ（前の鍵などは触らない）
            } else {
                java.util.List<PcStore.Pc> l = PcStore.load(pcs.getString(PairPcReceiver.KEY_LIST, null));
                PcStore.Pc p = PcStore.find(l, id);
                if (p == null) return false;
                java.util.List<PcStore.Pc> n = PcStore.upsert(l, p.withLabel(label));
                if (n == null) return false;
                pcs.edit().putString(PairPcReceiver.KEY_LIST, PcStore.save(n)).apply();
            }
        }
        showMain();
        notifyUi();
        return true;
    }

    /** 最後につながった時刻（ms・無ければ 0）。 */
    long seenAt(String id) {
        return ui.getLong("seen." + id, 0);
    }

    private volatile String seenFor;   // 前に書いた id（つながるたびに同じ所を書き続けない）
    private volatile long seenWrote;

    private void seen(int which) {
        PcStore.Pc c = linkPc(which);   // USB の先が 2台目ならそのカード
        String id = c == null ? PcStore.MAIN : c.id;
        long now = System.currentTimeMillis();
        if (id.equals(seenFor) && now - seenWrote < 60_000) return;
        seenFor = id;
        seenWrote = now;
        ui.edit().putLong("seen." + id, now).apply();
    }

    /**
     * PC が名乗った（鍵の通った後）: 1台目の接続なら、名前が分からない時だけ覚える（PcStore.learn）。2台目の接続はカードの id のまま。
     * スマホの側の: その接続で通った鍵が今の1台目の鍵（か前の鍵）でなければ覚えない（書き替えの直後の古い接続）。
     */
    private void tellHost(int which, String id, String label, byte[] key) {
        PcStore.Pc other = linkPc(which);
        if (other != null) {   // USB の先が 2台目＝カードの id のまま・名前は手で直していなければ PC の名乗りに合わせる（鍵がカードの鍵と同じ接続だけ）
            if (id != null && id.equals(other.id) && key != null && java.util.Arrays.equals(key, Proto.unhex(other.key))) pcLearnSeed(other.id);
            if (id != null && id.equals(other.id) && !pcNameHand(other.id) && key != null && java.util.Arrays.equals(key, Proto.unhex(other.key))) {
                boolean changed;
                synchronized (PcStore.LOCK) {
                    java.util.List<PcStore.Pc> l = PcStore.load(pcs.getString(PairPcReceiver.KEY_LIST, null));
                    java.util.List<PcStore.Pc> n = PcStore.relabel(l, other.id, label);
                    changed = n != l;
                    if (changed) pcs.edit().putString(PairPcReceiver.KEY_LIST, PcStore.save(n)).apply();
                }
                if (PcStore.validLabel(label)) ui.edit().putString("pcLearn." + other.id, label).apply();   // 最後に PC から覚えた名前
                if (changed) {
                    showMain();
                    notifyUi();
                }
            }
            return;
        }
        synchronized (PcStore.LOCK) {
            PcStore.Main m = mainPc();
            byte[] now = Proto.unhex(m.key), old = Proto.unhex(pair.getString(PairReceiver.KEY_OLD, null));
            if (key == null || !(java.util.Arrays.equals(key, now) || old != null && java.util.Arrays.equals(key, old))) return;
            pcLearnSeed(PcStore.MAIN);   // 一度きりの移し（今の名前を PC から覚えた名前として覚える）
            boolean hand = pcNameHand(PcStore.MAIN);
            PcStore.Main n = PcStore.learn(m, id, label, hand);   // 手で直していなければ名乗りに合わせて読み直す
            if (!hand && n.label != null) ui.edit().putString("pcLearn." + PcStore.MAIN, n.label).apply();   // 最後に PC から覚えた名前
            if (n == m) return;
            SharedPreferences.Editor e = pair.edit();   // 名前だけ書く（前の鍵などは触らない）
            if (n.host != null) e.putString("host", n.host);
            if (n.label != null) e.putString("label", n.label);
            e.apply();
        }
        android.util.Log.i("remote", "1台目の PC が名乗った: " + id);
        showMain();
        notifyUi();
    }

    // 1台目が書き替わった（pair・⚙・名乗り）＝名前を当て直す
    private final SharedPreferences.OnSharedPreferenceChangeListener pairChanged = new SharedPreferences.OnSharedPreferenceChangeListener() {
        public void onSharedPreferenceChanged(SharedPreferences sp, String k) {
            told = null;
            showMain();
            // USB の pair 等で 1台目の中身が替わった（id は main のまま・retarget は走らない）＝今 1台目を見ていれば
            // 前の PC のパネルの様子・書きかけを捨てる（番号は PC ごと＝別の会話へ送らない）。錠の中で走らないよう post
            h.post(new Runnable() { public void run() {
                String now = mainPin();
                if (Reply.pinChanged(seenMainPin, now)) {
                    seenMainPin = now;
                    applyBtPeer();   // Bluetooth の相手の値が同じでも、PC が替わったら途中のペアリングを持ち越さない
                    if (curPc == null) resetReplyState();
                    notifyUi();
                }
            } });
            // 致1 の残り: Bluetooth の相手が替わった（USB の pair が外した等）＝動いている BtHid へも（錠の中で走らないよう post）
            if ("bt".equals(k) || k == null) h.post(new Runnable() { public void run() { applyPrefs(); } });
            notifyUi();
        }
    };

    // カードが書き替わった（PC の pair-import・住所を覚えた・⚙ で消した）＝今の相手のカードを読み直す。消えていたら PC へ。
    // ★Android の SharedPreferences は、main thread で apply・commit すると、この知らせをその場で（同じ thread・書いた人の錠の中で）呼ぶ。
    //   書く側は PcStore.LOCK を持ったまま書く＝ここで Link を止める（stop は deliver を待つ）と、deliver の中から LOCK を待つ
    //   住所の知らせ（tellAddrs）と逆の順になり固まる（新1）＝ここでは軽い事だけ・替えるのは h.post で錠を離した後に
    private final SharedPreferences.OnSharedPreferenceChangeListener pcsChanged = new SharedPreferences.OnSharedPreferenceChangeListener() {
        public void onSharedPreferenceChanged(SharedPreferences sp, String k) {
            pcCache = PcStore.load(sp.getString(PairPcReceiver.KEY_LIST, null));
            showMain();   // 名前の分からない1台目を同じ証明書のカードから当て直す
            PcStore.Pc c = curPc;
            if (c != null) {
                PcStore.Pc now = PcStore.find(pcCache, c.id);
                if (now == null) {
                    h.post(new Runnable() {
                        public void run() {
                            PcStore.Pc c2 = curPc;
                            if (c2 != null && PcStore.find(pcCache, c2.id) == null) switchPc(PcStore.MAIN);
                        }
                    });
                    return;
                }
                curPc = now;
                told = null;   // 住所の候補を読み直す
            }
            applyBtPeer();   // 軽い事だけ（BLE のスレッドへ頼むだけ）: 今の PC の相手・ほかの PC の相手が替わった
            notifyUi();
        }
    };

    /**
     * 画面から（丸の長押し・⚙）: 相手の PC を替える。前の道で押したままを離し、前の接続を閉じ（閉じた後は前の PC のカード・画像・住所を知らせない＝
     * Link の deliver）、カード・映している画像・住所の試しを捨ててから、今の PC へつなぎ直す。
     */
    void switchPc(String id) {
        PcStore.Pc next = null;
        if (!PcStore.MAIN.equals(id)) {
            next = PcStore.find(pcList(), id);
            if (next == null) return;
        }
        PcStore.Pc was = curPc;
        if (was == null ? next == null : next != null && was.id.equals(next.id)) return;
        java.util.Map<String, String> left = mates.here();   // 前の PC で一緒だった別のスマホ（retarget が並びを捨てる前に）
        String wasLabel = PcStore.label(was);
        if (!left.isEmpty()) android.util.Log.i("remote", "別の電話: " + wasLabel + " に残した " + left);
        retarget(next, id, left, was == null ? PcStore.MAIN : was.id, wasLabel);
        android.util.Log.i("remote", "相手の PC: " + PcStore.label(was) + " → " + PcStore.label(next));
        String rw = router.why();   // step の訳で消さない（並べ替え中で道を決めていなければ訳は付けない）
        lastWhy = Msg.t("rs.peer_changed", "pc", PcStore.label(next)) + (rw.startsWith(Msg.t("rt.pc_changed")) ? "" : Msg.t("ra.in_paren", "s", rw));
        cancelFallback();
        notifyUi();
    }

    /**
     * 相手の PC が替わる時の後始末（相手を替える・以前の1台目の中身が替わる＝1台目にする・1台目を消す）。前の道で押したままを全部離し、
     * 前の接続を閉じ（閉じた後は前の PC のカード・画像・住所を知らせない＝Link の deliver）、試しの世代・カード・映している画像・住所の試しを捨てて、
     * 今の PC へつなぎ直す（スマホの側の: 散らばっていた後始末を1か所に）。
     */
    private void retarget(PcStore.Pc next, String id) {
        retarget(next, id, java.util.Collections.<String, String>emptyMap(), null, null);
    }

    /** left＝前の PC で一緒だった別のスマホ（丸・⚙ で替えた時だけ・知らせの「残した」）・oldId・oldLabel＝前の PC。 */
    private void retarget(PcStore.Pc next, String id, java.util.Map<String, String> left, String oldId, String oldLabel) {
        out.setRoute(null);   // 前の道で全部離す（Bluetooth は離す報告・USB と網は切れるとサーバーが全部離す）
        pcGen++;
        usageCache.clear();
        // 前の PC の並び・知らせは捨て、残したスマホを入れる（つなぎ直す前＝新しい接続の caps を捨てない）
        mates.switched(left, oldId, oldLabel, SystemClock.elapsedRealtime());
        usbLink.stop();
        wifiLink.stop();
        stopSide();
        curPc = next;
        ui.edit().putString("cur", id).apply();
        padSkip.forget();
        applyBtPeer();   // 前の道で離した後（上の setRoute(null)）に、今の PC の相手へ
        told = null;
        netCur = null;
        netUp = false;
        netIdx = 0;
        choice = null;
        choiceFrom = -1;
        dropShot();
        router.reset();   // 試しの間（倍々・USB の速い試し）も Router が戻す
        usbProbe = wifiProbe = false;
        postChoices(true);
        resetReplyState();   // 前の PC のパネルの様子・書きかけも捨てる（主のスレッド）
        dropReplies();   // PC を替えた＝前の PC のカードは捨てる
        choke.reset();   // 前の PC の道の音の詰まりは持ち越さない
        pcmChoke.reset();
        step();   // 道を決め直してつなぐ（前の道は null にした＝今の道を必ず起こす）
    }

    // ---- 1台目と同じ PC を pair-import した後、その PC が pair-commit するまでは前の鍵が効く。
    // 1台目の鍵は新しい方から試し、断られたら（BADKEY）もう一方へ。新しい鍵が通ったら前の鍵を消す（commit が済んだ）。

    // -a〜c: 交互の番は接続ごと（KeyTurn）・前の鍵は端末の名前（devOld）と組で
    private final KeyTurn usbTurn = new KeyTurn(), sideTurn = new KeyTurn(), wifiTurn = new KeyTurn();

    private Link.Creds mainCreds(final KeyTurn t) {
        return new Link.Creds() {
            public String dev() {
                return mainDev(t);
            }

            public byte[] key() {
                return mainKey(t);
            }
        };
    }

    /** 試しの始め（Link は dev → key の順に1回ずつ）。前の鍵があれば交互に。 */
    private String mainDev(KeyTurn t) {
        String old = pair.getString(PairReceiver.KEY_OLD, null);
        boolean useOld = t.begin(old != null);
        String d = useOld ? pair.getString(PairReceiver.DEV_OLD, pair.getString("dev", null)) : pair.getString("dev", null);
        return Proto.validName(d) && Proto.unhex(pair.getString("pin", null)) != null ? d : null;
    }

    private byte[] mainKey(KeyTurn t) {
        String old = pair.getString(PairReceiver.KEY_OLD, null);
        return Proto.unhex(t.current() && old != null ? old : pair.getString("key", null));
    }

    /**
     * 1台目の接続が UP になった: 新しい鍵で通ったなら前の鍵は要らない（その PC の pair-commit が済んだ）。
     * 重-新: 前の鍵で通った＝覚える（入れ替え・pair で前の1台目をカードにする時は通った方の鍵＝PairReceiver.load）。
     * import から KEY_OLD_GIVEUP_MS を過ぎて前の鍵で通った＝その PC の保留（10 分）は捨てられた＝新しい鍵はもう通らない＝前の鍵へ戻す。
     */
    private void mainUp(KeyTurn t) {
        if (t == null || pair.getString(PairReceiver.KEY_OLD, null) == null) return;
        if (!t.current()) {
            PairReceiver.dropOld(pair.edit()).apply();
            android.util.Log.i("remote", "1台目の新しい鍵が通った（前の鍵を消した）");
            return;
        }
        long at = pair.getLong(PairReceiver.KEY_OLD_AT, 0);
        if (at > 0 && System.currentTimeMillis() - at > PairReceiver.KEY_OLD_GIVEUP_MS) {
            String k = pair.getString(PairReceiver.KEY_OLD, null), d = pair.getString(PairReceiver.DEV_OLD, null);
            SharedPreferences.Editor e = pair.edit().putString("key", k);
            if (d != null) e.putString("dev", d);
            PairReceiver.dropOld(e).apply();
            android.util.Log.i("remote", "1台目は前の鍵でだけ通る（pair-commit が無いまま 10 分を過ぎた）＝前の鍵へ戻した");
        } else if (!"old".equals(pair.getString(PairReceiver.KEY_OK, null))) {
            pair.edit().putString(PairReceiver.KEY_OK, "old").apply();
        }
    }

    /** 前の鍵を持っている（pair-import の後・pair-commit を待っている）。 */
    boolean mainKeyPending() {
        return pair.getString(PairReceiver.KEY_OLD, null) != null;
    }

    /**
     * QR の連携のつなぎ（本番の道とは別の 1 本）。LAN は Wi-Fi の網・Tailscale は VPN の網に結ぶ（結べなければ結ばずに）。
     * 握手（Tls.wrap）は呼ぶ側。
     */
    Socket qrSocket(String ip, int port, boolean ts) throws IOException {
        Socket s = new Socket();
        if (!"127.0.0.1".equals(ip)) {
            Network n = ts ? vpnNet : wifiNet;
            if (n != null) {
                try {
                    n.bindSocket(s);
                } catch (IOException e) {
                    s.close();
                    s = new Socket();
                }
            }
        }
        try {
            s.connect(new InetSocketAddress(ip, port), 4000);
        } catch (IOException e) {
            s.close();
            throw e;
        }
        return s;
    }

    // ---- PC の住所の候補（PC が知らせた住所に追いつく）

    private volatile Network vpnNet;
    private volatile Addrs.Cand netCur;
    private volatile boolean netUp;
    private int netIdx;
    private boolean keyAgain;   // 前の試しは同じ住所のやり直しだった（nextNet・やり直しは1回だけ）
    private volatile int netMissExtra;   // 並べて叩いて全部だめだった時に足す数（1 回のつなぎ損ねで候補を何個も試した分）

    /** 網の道のつなぎ損ねの数（Link の数＋並べて叩いた分・見切り（Router）と探すが候補の数と比べる）。 */
    private int netMisses() {
        return wifiLink.misses() + netMissExtra;
    }

    /** 今の試す順（同じ網の住所 → ほかの網の住所 → Tailscale・Tailscale のあるスマホはもう一方の拠点の住所を最後に＝Addrs.order）。 */
    java.util.List<Addrs.Cand> netCands() {
        java.util.List<Addrs.Cand> t = told;
        if (t == null) {
            PcStore.Pc c = curPc;
            t = c != null ? PcStore.told(c) : PcStore.told(mainPc());   // 今の相手のカードの住所（Tailscale を含む）・1台目も
            told = t;
        }
        Found f = found;
        if (f != null && f.pin.equals(pin())) {   // 探して見つけた住所（今の相手の証明書で握れた所）を先頭に
            Addrs.Cand fc = new Addrs.Cand(Addrs.LAN, f.ip);
            if (!t.contains(fc)) {
                t = new java.util.ArrayList<>(t);
                t.add(0, fc);
            }
        }
        java.util.List<Addrs.Cand> l = Addrs.order(t, pc(), myWifiIp(), wifiNet != null, vpnNet != null);
        java.util.Set<String> skip = viaVpnGen == wifiGen && vpnNet != null ? viaVpnIps : java.util.Collections.<String>emptySet();
        if (!skip.isEmpty()) {   // VPN 越しでは PC の口が断る網の住所は飛ばす（住所ごと）
            java.util.List<Addrs.Cand> keep = new java.util.ArrayList<>();
            for (Addrs.Cand c : l) if (c.ts() || !skip.contains(c.ip)) keep.add(c);
            l = keep;
        }
        return l;
    }

    private volatile java.util.List<Addrs.Cand> told;   // PC が知らせた住所（覚えた物の写し・1/4 秒ごとに設定を読まない）

    // ---- 知っている住所に届かない時に、複数の拠点の網で PC を探す（core/Find）

    /** 見つけた住所と、その時の相手の証明書の値（相手を替えたら使わない・1 つの物で入れ替える）。 */
    private static final class Found {
        final String ip, pin;

        Found(String ip, String pin) {
            this.ip = ip;
            this.pin = pin;
        }
    }

    private volatile Found found;
    private volatile boolean finding, findHead;
    private volatile long nextFind;
    private volatile int findMisses;
    private volatile String myMark;   // スマホの今の Wi-Fi の印（Find.anyMark・使う時に Find.remembered／plan を通す）

    private volatile String netLocal;   // 網の道の今の接続のスマホの側の住所（どの網から出たか＝Find.remembered）

    /** 叩く網の元の頭（公開のビルドは今の相手の PC の /24＝Find.own）。 */
    private String[] ownNets() {
        PcStore.Pc c = curPc;
        if (c != null) return Find.own(c.pc, PcStore.told(c));
        PcStore.Main m = mainPc();
        return Find.own(m.pc, PcStore.told(m));
    }
    private long downSince, lastFindTick;
    private int findGen = -1, findPcGen = -1, missBase;
    static final long FIND_AFTER_MS = 4000;   // 網の道がこの間つながらなければ探す（ふだんは 1 秒前後でつながる＝邪魔しない）
    static final int FIND_CONNECT_MS = 400, FIND_THREADS = 32, FIND_MARKS = 8;
    static final long FIND_BUDGET_MS = 20000;

    /** 網の道の鍵が通った Wi-Fi の印を覚える（よその同じ頭の網を叩かないため）。 */
    private void rememberMark() {
        String m = Find.remembered(myMark, ownNets(), netLocal, myWifiIp());
        if (m == null) return;
        String saved = ui.getString("find_marks", null);
        // 公開のビルドは覚えた PC のカードを添える（連携を外した時に消す）。PC ごとに持つ分、数の上限を広げる
        String owner = io.github.kobaaiapps.waai.core.Defaults.PUBLIC ? Find.owner(pin()) : null;
        String next = Find.remember(saved, m, owner, owner == null ? FIND_MARKS : FIND_MARKS * 4);
        if (!next.equals(saved)) ui.edit().putString("find_marks", next).apply();
    }

    /** tick ごと（アプリが前にある時だけ・道の判断の前）。up＝今の道がつながっている。 */
    private void findStep(boolean up) {
        long now = SystemClock.elapsedRealtime();
        boolean gap = now - lastFindTick > 2000;   // 裏から前に戻った＝待ちを測り直す
        lastFindTick = now;
        if (findGen != wifiGen || findPcGen != pcGen || gap) {   // 網・相手が替わった＝間を戻す
            if (findGen != wifiGen || findPcGen != pcGen) {
                findMisses = 0;
                nextFind = 0;
            }
            findGen = wifiGen;
            findPcGen = pcGen;
            downSince = 0;
        }
        Router.Mode m = mode();
        // PC を USB・Bluetooth に固定している＝網の道は使わない＝探さない
        if (up || (curPc == null && (m == Router.Mode.USB || m == Router.Mode.BT))) {
            downSince = 0;
            return;
        }
        if (downSince == 0) {
            downSince = now;
            missBase = netMisses();
        }
        final Network wn = wifiNet;
        final String my = myWifiIp(), npin = pin();
        if (finding || wn == null || npin == null || now - downSince < FIND_AFTER_MS || now < nextFind) return;
        java.util.List<Addrs.Cand> known = netCands();
        // 網の道で試している間は、知っている候補を一巡し損ねてから（遠い候補の待ちの途中で並べて叩かない）
        if (out.route() == Out.Route.WIFI && !known.isEmpty() && netMisses() - missBase < known.size()) return;
        final String[] own = ownNets();
        final String mark = myMark;
        final java.util.List<String> nets = Find.plan(mark, Find.marks(ui.getString("find_marks", null)), known, my, own);
        if (nets.isEmpty()) {   // 探してよくない網・スマホが家・拠点の網にいない＝叩かない
            if (Find.ours(my, own) != null) {   // 探さなかった訳を 1 回だけ（間を延ばして毎回書かない）
                android.util.Log.i("remote", "網の道: この Wi-Fi（" + mark + "）は鍵の通った" + Addrs.placesNet("・") + "の印と違う＝探さない");
                nextFind = now + Find.gapMs(3);
            }
            return;
        }
        java.util.Set<String> skip = new java.util.HashSet<>();
        for (Addrs.Cand c : known) skip.add(c.ip);
        final java.util.List<String> hosts = Find.hosts(nets, my, skip);
        final int port = port(), gen = pcGen, wg = wifiGen;
        finding = true;
        android.util.Log.i("remote", "網の道: 知っている住所に届かない＝" + Addrs.placesNet("と") + "で PC を探す " + nets + "（" + hosts.size() + " か所）");
        final Find.Tally tally = new Find.Tally();   // 何か所叩けたか・結べなかった訳（505 か所ぶん書かず、終わりに 1 行）
        new Thread(new Runnable() {
            public void run() {
                long t0 = SystemClock.elapsedRealtime();
                String ip = null;
                try {
                    ip = Find.scan(hosts, new Find.Probe() {
                        public boolean hit(String h) {
                            return reach(wn, h, port, npin, FIND_CONNECT_MS, false, tally);
                        }
                    }, FIND_THREADS, FIND_BUDGET_MS, new Find.Stop() {
                        public boolean stopped() {
                            // 裏へ回った・担当が終わった＝叩くのをやめる。Wi-Fi が切れた・替わった（onLost は wifiGen を上げない）も
                            return gen != pcGen || wg != wifiGen || !front || !wn.equals(wifiNet);
                        }
                    });
                } finally {
                    long ms = SystemClock.elapsedRealtime() - t0;
                    if (gen != pcGen || wg != wifiGen) {   // 途中で相手・網が替わった＝間に触らない（新しい方の探しを遅らせない）
                        android.util.Log.i("remote", "網の道: 探している間に相手か網が替わった（" + ms + "ms）＝やめた");
                    } else if (ip == null && !front) {   // 裏へ回ってやめた＝見つからなかったに数えない（戻った時の探しを遅らせない）
                        android.util.Log.i("remote", "網の道: 探している間に裏へ回った（" + ms + "ms）＝やめた");
                    } else if (ip == null && !wn.equals(wifiNet)) {   // Wi-Fi が切れた・替わった＝数えない
                        android.util.Log.i("remote", "網の道: 探している間に Wi-Fi が切れたか替わった（" + ms + "ms）＝やめた");
                    } else if (ip != null && netUp) {   // 探している間に知っている住所でつながった＝見つけた住所は要らない
                        findMisses = 0;
                        nextFind = SystemClock.elapsedRealtime() + Find.gapMs(0);
                        android.util.Log.i("remote", "網の道: PC を " + ip + " で見つけたが、もうつながっている＝使わない（" + ms + "ms）");
                    } else if (ip != null) {
                        found = new Found(ip, npin);
                        findMisses = 0;
                        nextFind = SystemClock.elapsedRealtime() + Find.gapMs(0);
                        findHead = true;   // 次のつなぎは並びの頭（見つけた住所）から＝nextNet が見る（netCur は触らない）
                        android.util.Log.i("remote", "網の道: PC を " + ip + " で見つけた（証明書の値が合った・" + tally.says(hosts.size()) + "・" + ms + "ms）＝候補の先頭へ");
                        notifyUi();
                    } else {
                        int k = findMisses;
                        nextFind = SystemClock.elapsedRealtime() + Find.gapMs(k);
                        findMisses = k + 1;
                        // 1 か所も叩けなかった＝「見つからない」と言わず訳を（以前の 58ms の空振りを見分ける）
                        android.util.Log.i("remote", "網の道: " + (tally.tried() == 0 ? "探そうとしたが " : "探したが PC は見つからない・")
                                + tally.says(hosts.size()) + "（" + ms + "ms）・次は " + Find.gapMs(k) / 1000 + " 秒後");
                    }
                    finding = false;
                }
            }
        }, "remote-find").start();
    }

    /** つなぐたびに呼ばれる: 前の候補でつながらなかったら次の候補へ。 */
    private Addrs.Cand nextNet() {
        java.util.List<Addrs.Cand> l = netCands();
        if (l.isEmpty()) {
            netCur = null;
            return null;
        }
        Addrs.Cand cur = netCur;
        int i = cur == null ? -1 : l.indexOf(cur);
        boolean head = findHead && !netUp;                  // 探して見つけた＝頭（見つけた住所）から
        if (head) findHead = false;
        // 1台目の前の鍵がある間、鍵で断られた住所は次へ進まず、もう片方の鍵で1回だけやり直す
        //（鍵の交互と住所の順が同じ拍で回り、候補が偶数個だと届く住所に片方の鍵しか行かなかった）
        Link w = wifiLink;
        boolean again = KeyTurn.again(curPc == null && mainKeyPending(), w != null && w.state() == Link.State.BADKEY, keyAgain,
                head, i, netUp);
        keyAgain = again;
        // 候補が替わった＝頭から・つながらなかった＝次へ・つながっていた候補でつなぎ直す（Addrs.next）
        netIdx = Addrs.next(l.size(), i, netUp, head, again);
        Addrs.Cand c = l.get(netIdx);
        if (again) android.util.Log.i("remote", "網の道: " + c.ip + " は鍵で断られた＝同じ住所をもう片方の鍵で試す");
        // 前の候補でつながらなかった訳
        if (cur != null && !netUp && !c.equals(cur)) {
            String err = wifiLink.lastErr();
            android.util.Log.i("remote", "網の道: " + cur.ip + " でつながらなかった（" + (err == null ? "届いたが鍵の前に切れた" : err) + "）");
        }
        if (!c.equals(cur)) android.util.Log.i("remote", "網の道: " + c.ip + "（" + Addrs.place(c) + "）を試す・候補 " + l);
        netCur = c;
        netUp = false;
        return c;
    }

    /** PC が知らせた住所を覚える（Link が署名を確かめた後）。pair の時の住所は候補に残る。 */
    private void tellAddrs(int which, java.util.List<Addrs.Cand> told) {
        String s = Addrs.save(told);
        // USB と BLE の自前の道はその接続の相手のカードへ。網の道は今の相手の接続からだけ届く
        //（相手を替える時は接続を閉じてからカードを替える＝Link の deliver）
        PcStore.Pc c = linkPc(which);   // USB の先が 2台目ならそのカードへ
        // 網の道の相手が今の住所を署名付きで知らせた＝探して見つけた住所は要らない（PC がまた動いた時に古い住所を先に試さない）
        if (which == 1 && !told.isEmpty()) {
            found = null;
            findHead = false;
        }
        if (c == null) {
            if (s.equals(pair.getString("addrs", null))) return;
            pair.edit().putString("addrs", s).apply();
            if (curPc == null) this.told = null;   // 読み直す（1台目の Tailscale の住所も足す＝PcStore.told）
        } else {
            if (s.equals(c.addrs)) return;
            synchronized (PcStore.LOCK) {   // 受け手（pair-import）・⚙ の消すと重なっても片方を失わない
                java.util.List<PcStore.Pc> l = PcStore.load(pcs.getString(PairPcReceiver.KEY_LIST, null));
                PcStore.Pc now = PcStore.find(l, c.id);
                java.util.List<PcStore.Pc> next = now == null ? null : PcStore.upsert(l, now.withAddrs(s));
                if (next == null) return;   // 消された（⚙）
                PcStore.Pc cur = curPc;
                if (cur != null && cur.id.equals(c.id)) {   // USB の先の知らせは今の相手と同じ PC の時だけ今のカードを直す
                    curPc = now.withAddrs(s);
                    this.told = PcStore.told(curPc);
                }
                pcs.edit().putString(PairPcReceiver.KEY_LIST, PcStore.save(next)).apply();
            }
        }
        android.util.Log.i("remote", "網の道: PC（" + PcStore.label(c) + "）の住所を覚えた " + told);
        notifyUi();
    }

    /** 丸の詳しくに出す: 今試している住所と候補。 */
    String netNote() {
        Addrs.Cand c = netCur;
        return (c == null ? Msg.t("terms.effort.none") : c.ip + Msg.t("ra.in_paren", "s", Addrs.place(c) + (netUp ? Msg.t("rs.net_up") : Msg.t("rs.net_trying")))) + Msg.t("rs.net_cands") + " " + netCands()
                + (vpnNet != null ? Msg.t("rs.net_vpn") : "");
    }

    private volatile String myIp;   // スマホの今の Wi-Fi の住所（網の知らせで覚える＝1/4 秒ごとに読まない）

    private String myWifiIp() {
        return wifiNet == null ? null : myIp;
    }

    private static String v4(android.net.LinkProperties lp) {
        if (lp == null) return null;
        for (android.net.LinkAddress a : lp.getLinkAddresses()) {
            if (a.getAddress() instanceof java.net.Inet4Address) return a.getAddress().getHostAddress();
        }
        return null;
    }

    // ---- 画面から

    /**
     * 画面を回す間、画面はターミナルを閉じずに作り直した画面へ渡す（RemoteActivity.termTurn）。作り直した画面が
     * 担当につながる前に離れた等で画面が戻らない時、PC のターミナル（本人確認の済んだ子の処理）を開いたまま残さない＝画面が外れて
     * TERM_ORPHAN_MS たっても画面が戻らなければ閉じる。
     */
    private static final long TERM_ORPHAN_MS = 10_000;
    private final Runnable termOrphan = new Runnable() {
        public void run() {
            if (uiCb != null) return;
            int st = termState();
            if (st == 1 || st == 2) termClose();
        }
    };

    void setUi(Ui u) {
        uiCb = u;
        h.removeCallbacks(termOrphan);
        if (u == null) h.postDelayed(termOrphan, TERM_ORPHAN_MS);   // 回す間はターミナルを開いたまま渡す＝画面が戻らなければ閉じる
        if (u != null && lateCsaidLid != null) {   // 画面が回っている最中に来た会話のパネルの訳
            h.post(new Runnable() {
                public void run() {
                    if (uiCb == null || lateCsaidLid == null) return;
                    String lid = lateCsaidLid;
                    lateCsaidLid = null;
                    uiCb.csaid(lid, lateCsaidWord, lateCsaidHead);
                }
            });
        }
        if (u != null && lateHint != null) {   // 画面が回っている最中に来た空の「送る」の訳
            h.post(new Runnable() {
                public void run() {
                    if (uiCb == null || lateHint == null) return;
                    String code = lateHint;
                    lateHint = null;
                    hintHead = lateHintHead;   // この訳と一緒に控えた頭
                    uiCb.hinted(code);
                }
            });
        }
        if (u != null && lateSay != null) {   // 画面が回っている最中に来た文の訳
            h.post(new Runnable() {
                public void run() {
                    if (uiCb == null || lateSay == null) return;
                    String code = lateSay;
                    lateSay = null;
                    hintHead = lateSayHead;   // この訳と一緒に控えた頭
                    uiCb.said(lateSayId, code);
                }
            });
        }
        if (u != null && lateCode != null) {   // 画面が回っている最中に来た答えを、戻った画面へ 1 回だけ届ける
            h.post(new Runnable() {
                public void run() {
                    if (uiCb == null || lateCode == null) return;
                    long id = lateId;
                    int n = lateN;
                    String code = lateCode;
                    lateCode = null;
                    uiCb.answer(id, n, code);
                }
            });
        }
    }

    // ---- 返事のカード（今の道のサーバーが送ってきた物）と、送った文の答え待ち・書きかけ。主のスレッドだけが触る（回って画面が作り直されても残す）

    private final java.util.Map<Long, Reply> replyMap = new java.util.HashMap<>();
    private long[] replyOrder = new long[0];
    private volatile int replyFrom = -1;   // 送ってきた道（道のスレッドの state でも読む）
    private boolean replyKnown;            // 今の道から並び（replies の行）を受けた（受けるまでは「先へ進んだ」と決めない）
    private int replyGen;                  // PC を替えるたびに増える（画面は替わったらパネル・書きかけを捨てる）

    boolean repliesKnown() {
        return replyKnown;
    }

    int replyGen() {
        return replyGen;
    }

    /** この担当の生まれの印（作り直されたら替わる＝画面の控えの数が同じ担当の物か見分ける・0 は使わない）。 */
    private final long born = new java.security.SecureRandom().nextLong() | 1L;
    private String seenMainPin;   // 最後に見た 1台目の証明書の値（主のスレッドだけが触る）

    long born() {
        return born;
    }

    /** PC を替えた＝番号は PC ごとの続き番号＝前の PC の見た番号・出していたカード・書きかけ・隠したカード・答え待ちを全部捨てる。 */
    private void resetReplyState() {
        replyCur = -1;
        replyShown = false;
        draftId = -1;
        draft = "";
        draftOpt = -1;
        // 閉じたカード・見た番号は PC ごとに覚えている（replyMemo・鍵は convPcId）＝ここでは捨てない（別の PC の番号は混ざらない）
        doneReplies.clear();
        seenTrack.forget();
        setSentSay(-1);
        lateSay = null;
        setHintSent(false);
        replyGen++;
    }
    private long sentSay = -1, sentSayAt = -1, lateSayId = -1;
    private String lateSay, sentSayText;
    // 画面が回って作り直されても・道が一瞬切れても、パネルの様子を覚える（見た一番新しい番号・出していたカード・パネルを出していたか）
    private long replyCur = -1;
    private boolean replyShown;
    /** 見た一番新しい番号・閉じたカードを PC ごとに覚える（落ちても出し直さない・core/ReplyMemo）。 */
    private static final String REPLY_MEMO_KEY = "replyMemo";
    private final io.github.kobaaiapps.waai.core.ReplyMemo replyMemo = new io.github.kobaaiapps.waai.core.ReplyMemo();

    private void saveReplyMemo() {
        if (ui != null) ui.edit().putString(REPLY_MEMO_KEY, replyMemo.export()).apply();
    }

    private long replyAt(long id) {
        Reply r = replyMap.get(id);
        return r == null ? 0 : r.at;
    }

    long replySeen() {
        return replyMemo.seen(convPcId());
    }

    void setReplySeen(long id) {
        if (replyMemo.setSeen(convPcId(), id, replyAt(id))) saveReplyMemo();
    }

    long replyCur() {
        return replyCur;
    }

    boolean replyShown() {
        return replyShown;
    }

    /** パネルを出した・しまった（利用者 が × ・戻る・送れた でしまった時だけ shown＝偽にする＝道が切れて隠した時は戻ったら出し直す）。 */
    void setReplyBoard(long cur, boolean shown) {
        replyCur = cur;
        replyShown = shown;
    }

    String sentSayText() {
        return sentSayText;
    }
    private long draftId = -1;      // 書きかけのカード（-1＝どのカードでもない）
    private String draft = "";
    private int draftOpt = -1;      // 書きかけの頭に入れたボタンの番号

    /** 今出ている返事のカード（新しい順・サーバーの並びの順）。 */
    java.util.List<Reply> replies() {
        java.util.List<Reply> out = new java.util.ArrayList<>();
        for (long id : replyOrder) {
            Reply r = replyMap.get(id);
            if (r != null) out.add(r);
        }
        return out;
    }

    Reply reply(long id) {
        return replyMap.get(id);
    }

    private void postReplies() {
        if (!replyMap.isEmpty()) {   // サーバーが作り直されて番号が数え直された＝覚えを捨てる（同じ番号の別のカードを閉じた扱いにしない）
            java.util.Map<Long, Long> cur = new java.util.HashMap<>();
            for (Reply r : replyMap.values()) cur.put(r.id, r.at);
            if (replyMemo.verify(convPcId(), cur)) saveReplyMemo();
        }
        if (uiCb != null) uiCb.replies();
    }

    /** 道が切れた・替わった・PC を替えた＝その道のカードは答えられない＝捨てる（新しい道でつながると PC が出ている物を送り直す）。 */
    private void dropReplies() {
        h.post(new Runnable() {
            public void run() {
                replyMap.clear();
                replyOrder = new long[0];
                replyFrom = -1;
                replyKnown = false;   // 道が戻って並びを受けるまで、出していたカードを「先へ進んだ」と決めない
                // 送った文の答え待ちは解かない（サーバーは打ち終えた訳を新しい道へ返す＝捨てない。来なければ 40 秒で解ける）
                postReplies();
            }
        });
    }

    long sentSay() {
        return sentSay;
    }

    void setSentSay(long id) {
        setSentSay(id, null);
    }

    /** text＝送った文（答えが ok の時、欄の字が送った文のままなら空にする＝送った後に書き足した字は消さない）。 */
    void setSentSay(long id, String text) {
        sentSay = id;
        sentSayText = id == -1 ? null : text;
        sentSayAt = id == -1 ? -1 : SystemClock.elapsedRealtime();
    }

    /** 送った文の答えを待っている（送ってから Turn.ANSWER_WAIT_MS の間）。カードの担当は会話を開いて確かめて打つ＝数秒〜20 秒。 */
    boolean sayWaiting() {
        return sentSay != -1 && io.github.kobaaiapps.waai.core.Turn.answerWait(sentSayAt, SystemClock.elapsedRealtime());
    }

    // 書くパネルの空の「送る」の答え待ちと、画面が回っている最中に来た訳（返事のパネルの sentSay・lateSay と同じく担当が持つ）
    private long hintAt = -1;
    private String lateHint;

    /** on＝hint を送った（答えを待つ）・off＝待つのをやめた（答えが来た・時間切れ）。 */
    void setHintSent(boolean on) {
        hintAt = on ? SystemClock.elapsedRealtime() : -1;
        if (!on) lateHint = null;
    }

    /** 書くパネルの空の「送る」の答えを待っている（送ってから Turn.ANSWER_WAIT_MS の間）。 */
    boolean hintWaiting() {
        return hintAt != -1 && io.github.kobaaiapps.waai.core.Turn.answerWait(hintAt, SystemClock.elapsedRealtime());
    }

    /** 送ってまだ答えが来ていない（時間切れも含む＝画面が時間切れの知らせを出すまで）。 */
    boolean hintSent() {
        return hintAt != -1;
    }

    // 今画面へ届けている hinted・said に付いて来た、送った候補の頭（画面が帯に出す時に 1 回取って捨てる）。
    // 画面が回っている間に来た訳の頭は、訳の横（lateHint・lateSay ごと）に控える＝hinted と said で取り違えない
    private String hintHead, lateHintHead, lateSayHead;

    /** 送った候補の頭（無ければ null）を取って捨てる（次の訳に前の字を出さない）。 */
    String takeHintHead() {
        String s = hintHead;
        hintHead = null;
        return s;
    }

    private void deliverHinted(String code, String head) {
        if (hintAt == -1) return;   // 待っていない（遅れて来た・別の画面）＝出さない
        if (uiCb != null) {
            hintHead = head;
            uiCb.hinted(code);
        } else {   // 画面が回っている最中＝戻った画面へ 1 回だけ
            lateHint = code;
            lateHintHead = head;
        }
    }

    private void deliverSaid(long id, String code, String head) {
        if (uiCb != null) {
            hintHead = head;
            uiCb.said(id, code);
        } else if (id == sentSay) {   // 画面が回っている最中＝戻った画面へ 1 回だけ
            lateSayId = id;
            lateSay = code;
            lateSayHead = head;
        }
    }

    long draftId() {
        return draftId;
    }

    String draft() {
        return draft;
    }

    int draftOpt() {
        return draftOpt;
    }

    // 書くパネルの書きかけ（画面が作り直されても・暗い色への切り替え・字と色の組の替え・プロセスが生きている間は残す）
    private String writeDraft = "";

    String writeDraft() {
        return writeDraft;
    }

    void setWriteDraft(String s) {
        writeDraft = s == null ? "" : s;
    }

    void setDraft(long id, String text, int opt) {
        draftId = id;
        draft = text == null ? "" : text;
        draftOpt = opt;
    }

    boolean replyClosed(long id) {
        return replyMemo.closed(convPcId(), id, replyAt(id));   // スマホで隠したカード（PC のカードはそのまま・覚えは PC ごと）
    }

    void closeReply(long id) {
        if (replyMemo.close(convPcId(), id, replyAt(id))) saveReplyMemo();
    }

    void openReplies() {
        if (replyMemo.reopen(convPcId())) saveReplyMemo();
    }

    // ---- 済みにしたカード（読むだけを読んだ・送れた）。スマホの中でも隠し（古いサーバー・道が無い時）、サーバーが seen を言えば全部のスマホから外す。
    // 「💬」で出し直さない（closedReplies と違う）。PC を替えたら捨てる（番号は PC ごと）。回って画面が作り直されても残す（ここが持つ）
    private final io.github.kobaaiapps.waai.core.Done doneReplies = new io.github.kobaaiapps.waai.core.Done();
    private final io.github.kobaaiapps.waai.core.Seen seenTrack = new io.github.kobaaiapps.waai.core.Seen();

    io.github.kobaaiapps.waai.core.Seen seenTrack() {
        return seenTrack;
    }

    /** 済みにしたカード（番号と中身が済みにした時のまま）。 */
    boolean replyDone(Reply r) {
        return doneReplies.hidden(r.id, r.sig());
    }

    /** 済みにする（on）・戻す。tell＝サーバーへも言う（届いたと並びで分かるまで retellDone が言い直す）。 */
    void markDone(Reply r, boolean on, boolean tell) {
        doneReplies.mark(r.id, r.sig(), on, tell);
        retellDone();
        postReplies();
    }

    /** 戻す（済みにした時のカードがもう手元に無い＝サーバーが並びから外した）。 */
    void undoDone(long id, int sig) {
        doneReplies.mark(id, sig, false, true);
        retellDone();
        postReplies();
    }

    // ---- 会話のパネル。見ている会話の塊はここ（担当の中）だけに持つ＝ファイルに残さない。主のスレッドだけが触る。
    // サーバーへは「今の道の今の接続」ごとに 1 回、sessions と watch を言う（つなぎ直した・道が替わった時は言い直し、パネルは始めの行を待つ）。

    private final Conv.Board convBoard = new Conv.Board();
    private java.util.List<Conv.Item> convItems = new java.util.ArrayList<>();
    private boolean convListed;            // 今の接続から一覧を受けた
    private boolean convOpen;              // 画面が会話のパネルを開いている（一覧を受ける）
    private String convWant;               // 見たい会話（パネルを閉じても覚える＝開き直すと同じ会話から）
    private int convFrom = -1;             // 言った道
    private int convConn = -1;             // 言った接続の番
    private boolean convSaid;              // 言った中身（開いているか）
    private boolean convDirty;             // 見る会話を選び直した＝まだ言っていない
    private String convPc;                 // 見た時の相手の PC（替わったら見たい会話を捨てる）
    private String convWantSig;            // 最後に logcat に書いた、見ている会話のカードの印
    boolean convListing = true;            // 画面が一覧を出している（回して作り直しても戻す・主のスレッドだけ）

    Conv.Board convBoard() {
        return convBoard;
    }

    java.util.List<Conv.Item> convItems() {
        return convItems;
    }

    /** 会話ごとの素性（sm の行・一覧にある会話の分だけ・つなぎ直し・別の PC へ替えたら空）。 */
    private final io.github.kobaaiapps.waai.core.ListGroup.Metas convMetas = new io.github.kobaaiapps.waai.core.ListGroup.Metas();
    /** 会話ごとの付け足し（pres・ka・al の行）。一覧が来るたびにカードへ写す・つなぎ直したら捨てる（サーバーが送り直す）。 */
    private final io.github.kobaaiapps.waai.core.ConvExt convExt = new io.github.kobaaiapps.waai.core.ConvExt();

    private void extChanged() {
        convExt.apply(convItems);
        postConv();
    }
    private int smetaWhich = -1, smetaConn = -1;   // smeta 1 を言った道・接続の番（接続ごとに 1 回）
    /** 手で分けるプロジェクトと割り当て（つなぎ直し・別の PC へ替えたら空）・頼んだ命令の控え・proj 1 を言った道・接続の番（接続ごとに 1 回）。主のスレッドだけで触る。 */
    private final io.github.kobaaiapps.waai.core.Proj.State projState = new io.github.kobaaiapps.waai.core.Proj.State();
    private final io.github.kobaaiapps.waai.core.Proj.Cmds projCmds = new io.github.kobaaiapps.waai.core.Proj.Cmds();
    private int projWhich = -1, projConn = -1;
    /** アーカイブした会話（つなぎ直し・別の PC へ替えたら空）・arch 1 を言った道・接続の番（接続ごとに 1 回）。主のスレッドだけで触る。 */
    private final io.github.kobaaiapps.waai.core.Arch.State archState = new io.github.kobaaiapps.waai.core.Arch.State();
    private int archWhich = -1, archConn = -1;
    private int cliAcpWhich = -1, cliAcpConn = -1;   // cliacp 1 を言った道・接続の番（接続ごとに 1 回）
    private int cliCapWhich = -1, cliCapConn = -1;   // clicap 1 を言った道・接続の番（接続ごとに 1 回・sessions より先）
    private int objFileWhich = -1, objFileConn = -1;   // objfile 1 を言った道・接続の番（接続ごとに 1 回・watch より先）
    private int previewWhich = -1, previewConn = -1;   // preview 1 を言った道・接続の番（同じ）
    private int sideWhich = -1, sideConn = -1;   // side 1 を言った道・接続の番（接続ごとに 1 回）
    private int srvqWhich = -1, srvqConn = -1;   // サーバーの預かり: srvq 1 を言った道・接続の番（接続ごとに 1 回）
    private final io.github.kobaaiapps.waai.core.SrvQ.Store srvqStore = new io.github.kobaaiapps.waai.core.SrvQ.Store();   // サーバーの預かりの今（全部の会話）
    private final java.util.Map<String, String> srvqAsked = new java.util.HashMap<>();   // 頼んだ番号 → 種類（SrvQ.ASK_DEL・ASK_NOW・ASK_GO＝訳の字を決める）
    private final io.github.kobaaiapps.waai.core.Side.Store sideStore = new io.github.kobaaiapps.waai.core.Side.Store();   // 会話のサイドバーの物
    private int sugvWhich = -1, sugvConn = -1, sugvSaid = -1;   // sugv を言った道・接続の番・言った値（0|1|2・接続ごとに最初の 1 回と、値が替わった時）
    private boolean sugvWant;   // 画面が言う「入力欄が見えている」（sugView）
    private final io.github.kobaaiapps.waai.core.Sug.Store sugStore = new io.github.kobaaiapps.waai.core.Sug.Store();   // 入力欄の上の候補（会話ごと・主のスレッドだけで触る）
    private int cliSayWhich = -1, cliSayConn = -1;   // clisay 1 を言った道・接続の番（接続ごとに 1 回）
    private int cliAllWhich = -1, cliAllConn = -1, cliAllIdx = -1;   // cliall を言った道・接続の番・選び（接続ごとに 1 回・選びが替わったら言い直す）
    private final int[] declWhich = {-1, -1, -1, -1}, declConn = {-1, -1, -1, -1};   // cbq 1・presence 1・alias 1・keepalive 1 を言った道・接続の番（接続ごとに 1 回）
    private int cliDlgWhich = -1, cliDlgConn = -1;   // clidlg 1 を言った道・接続の番（接続ごとに 1 回・新しい訳の語を読むと言う）

    io.github.kobaaiapps.waai.core.ListGroup.Metas convMetas() {
        return convMetas;
    }

    /** サーバーが会話ごとの素性を出す（caps に smeta）。 */
    boolean smetaOk() {
        return out.canSmeta();
    }

    /** 一覧に出す CLI の会話の日数を選べるサーバーか（⚙「表示する CLI の会話」の濃さ）。 */
    boolean cliAllSelOk() {
        return out.canCliAllSel();
    }

    /** CLI の会話へ文字を送れるサーバーか。 */
    boolean cliSayOk() {
        return out.canCliSay();
    }

    /** CLI の会話へ送った文を、答えを待たずに流れの一番下へ出す持ち物（画面を作り直しても残す）。主のスレッドだけで触る。 */
    private final io.github.kobaaiapps.waai.core.CliEcho cliEcho = new io.github.kobaaiapps.waai.core.CliEcho();

    io.github.kobaaiapps.waai.core.CliEcho cliEcho() {
        return cliEcho;
    }

    /**
     * CLI の会話の「送れる」の覚え（印 b が外れても入力欄を出し続ける）と、印 b が外れている間の文の預かり。接続・PC・道が替わったら捨てる。
     * 主のスレッドだけで触る。
     */
    private final io.github.kobaaiapps.waai.core.CliKeep cliKeep = new io.github.kobaaiapps.waai.core.CliKeep();

    io.github.kobaaiapps.waai.core.CliKeep cliKeep() {
        return cliKeep;
    }

    private volatile int cliBackSeq;   // 接続が替わって預かりを書きかけへ戻した回数（画面が欄を読み直す目印）

    int cliBackSeq() {
        return cliBackSeq;
    }

    /** 捨てた預かりの文を、その PC・会話の書きかけへ戻す（欄に書きかけがあれば後ろに足す）。 */
    private void restoreHeld(io.github.kobaaiapps.waai.core.CliKeep.Held hd) {
        convDrafts.put(hd.pc, hd.lid, io.github.kobaaiapps.waai.core.CliKeep.back(hd.text, convDrafts.get(hd.pc, hd.lid)));
        draftDirty = true;
        flushConvDrafts();
        cliBackSeq++;
    }

    /** 印 b の CLI の会話にも 📎・「/」を送れる（caps に clisay2）。 */
    boolean cliSay2Ok() {
        return out.canCliSay2();
    }

    /** 印 b の CLI の会話（裏の会話）も止められる（caps に clistop）。 */
    boolean cliStopOk() {
        return out.canCliStop();
    }

    /** 考え中の CLI の会話（印 l）へも送ってよい（caps に cliq）。 */
    boolean cliQOk() {
        return out.canCliQ();
    }

    /** CLI の会話へ送る文の改行をサーバーが空白につないで 1 行で打つ（caps に clisaynl）。 */
    boolean cliSayNlOk() {
        return out.canCliSayNl();
    }

    /** 改行を保ったまま打つ＝各行の頭の / @ ! # の止めは 1 行目だけ（caps に clisaynl2）。 */
    boolean cliSayNl2Ok() {
        return out.canCliSayNl2();
    }

    /** ⚙ で選びが替わった＝今の接続へすぐ言い直す（言えなければ次の見回りで）。 */
    void cliAllChanged() {
        convStep();
    }

    boolean convListed() {
        return convListed;
    }

    String convWant() {
        return convWant;
    }

    boolean convIsOpen() {
        return convOpen;
    }

    /** 画面が会話のパネルを開いた・閉じた。 */
    void convOpen(boolean on) {
        if (on != convOpen) {   // 画面からの開け閉めと、その時に言ってある道・接続
            Link l = convLink();
            android.util.Log.i("remote", "会話の板: 画面から open=" + on + "（今の道 " + (l == usbLink ? 0 : l == wifiLink ? 1 : l == sideLink && l != null ? 2 : -1)
                    + "・接続 " + (l == null ? -1 : l.conn()) + "・言った道 " + convFrom + "・言った接続 " + convConn + "・言った中身 open=" + convSaid + "）");
        }
        convOpen = on;
        convStep();
    }

    /** サーバーへまだつないでいる途中（つながればチャットを出せるかも）。出せる時・出せないと決まった時（Bluetooth・古いサーバー）は false。 */
    boolean convPending() {
        return !out.canConv() && out.convPending();
    }

    /** 見る会話を選んだ（null＝一覧だけ）。 */
    void convWatch(String lid) {
        if (lid == null ? convWant != null : !lid.equals(convWant)) sugStore.clear();   // 見る会話が替わった＝候補は消す（サーバーが見ている間の分を送り直す）
        convWant = lid;
        convBoard.watch(lid);
        // 見始めはサーバーが許可の問い・書きかけを送り直す＝前に覚えた物（古い問いのボタン）は出さない
        cliPerm.clear();
        cliDraft.clear();
        convDirty = true;   // 次の見回りで言い直す（言えるまで）
        convStep();
        postConv();
    }

    /** 通知から開く会話が一覧に無い＝今の接続へ一覧を頼み直す（以前の頼み直しと同じ道・言えなければ次の見回りで）。 */
    void convAskAgain() {
        convRetryNow = true;
        convStep();
    }

    /** 「PC で前に出す」。送れたか。 */
    boolean convFront(String lid) {
        return lid != null && out.conv("front " + lid) == Out.Res.OK;
    }

    /** サーバー: 「PC のターミナルで開く」（PC の画面にターミナルのウィンドウを開いてその会話を続ける）。送れたか。 */
    boolean convTopen(String lid) {
        String line = Conv.topenLine(lid);
        return line != null && out.conv(line) == Out.Res.OK;
    }

    /** 裏の会話の「自動で再起動」を入れる／外す。送れたか。 */
    boolean convKeepAlive(String lid, boolean on) {
        String line = io.github.kobaaiapps.waai.core.KeepAlive.line(lid, on);
        return line != null && out.conv(line) == Out.Res.OK;
    }

    /** 会話の呼び名を付ける・消す（alias が null か空＝消す）。送れたか。 */
    boolean convAlias(String lid, String alias) {
        String line = io.github.kobaaiapps.waai.core.Alias.line(lid, alias);
        return line != null && out.conv(line) == Out.Res.OK;
    }

    /** 今の道のサーバーが会話の呼び名を受ける（caps に alias）。 */
    boolean aliasOk() {
        return out.canAlias();
    }

    /** 今の道のサーバーが「自動で再起動」を受ける（caps に keepalive）。 */
    boolean keepAliveOk() {
        return out.canKeepAlive();
    }

    /** サーバー: 今の道のサーバーが「PC のターミナルで開く」を受ける（caps に topen）。 */
    boolean convTopenOk() {
        return out.canTopen();
    }

    /** 今の道のサーバーが会話のパネルを出せる。 */
    boolean convOk() {
        return out.canConv();
    }

    private String convWhyLast;   // 最後に logcat に書いた「出せない訳」

    /** 会話のパネルを出せない訳（出せる時は null）。 */
    String convWhy() {
        if (activeLink() == null && out.route() != Out.Route.BT) return Msg.t("rs.no_route");
        String w = out.convWhy();
        return w;
    }

    // ---- 会話のパネルから打つ。答え待ち（どの会話へ・何を・いつ）と、会話ごとの書きかけ（PC ごとに持つ）は担当が持つ
    // ＝画面が回って作り直されても続く。画面が回っている最中に来た訳は戻った画面へ 1 回だけ（返事のパネルの lateSay と同じ）。

    // ---- エージェントの窓口。使えるエージェント（今の接続のサーバーが言った物）と、新しい会話の答え待ち
    private java.util.Map<String, Boolean> convAgents = new java.util.LinkedHashMap<>();
    private long convAgentsAskedAt;
    private String convNewKind;     // 始めた新しい会話の種類（答え待ちの間）
    private String convNewText;
    private long convNewAt = -1;

    /**
     * 使えるエージェント。CLI の会話を受けるサーバーなら、始められる CLI（Claude CLI・Codex CLI）を後ろに足す。
     * 並びはサーバーの cli dirs の並び（サーバーの表の種類も・知らない種類も）・来ない今までの種類は後ろに「使えない」で。
     */
    java.util.Map<String, Boolean> convAgents() {
        if (cliDirs == null || !out.canCli()) return convAgents;
        java.util.Map<String, Boolean> m = new java.util.LinkedHashMap<>(convAgents);
        for (String k : cliDirs.kinds) m.put(k, !cliDirs.dirs.isEmpty());
        for (String k : Conv.LIVE_KINDS) if (!m.containsKey(k)) m.put(k, false);
        return m;
    }

    /** 入っているがログインしていない種類（agents の値 2・cli dirs の !）。ボタンは出すが灰色にして、押したら「ログインし直して」と言う。 */
    java.util.Set<String> convNoLogin() {
        java.util.Set<String> s = new java.util.HashSet<>(convNoLogin);
        if (cliDirs != null && out.canCli()) s.addAll(cliDirs.noLogin);
        return s;
    }
    private java.util.Set<String> convNoLogin = new java.util.HashSet<>();

    /** ログイン切れの CLI 種類（agents の値 3・cli dirs の ~）。ボタンは灰色＋「ログイン切れ」で押して試せる。 */
    public java.util.Set<String> convExpired() {
        java.util.Set<String> s = new java.util.HashSet<>(convExpired);
        if (cliDirs != null && out.canCli()) s.addAll(cliDirs.expired);
        return s;
    }
    private java.util.Set<String> convExpired = new java.util.HashSet<>();

    // ---- CLI の会話。始められる CLI と作業フォルダ（サーバーの cli dirs）・見ている会話の許可の問いと書きかけ（会話ごと）
    private Conv.Dirs cliDirs;
    private final java.util.Map<String, String[]> cliPerm = new java.util.HashMap<>();   // local_id → {番, 字}
    private final java.util.Map<String, String[]> cliPermK = new java.util.HashMap<>();  // local_id → {local_id, 番, 種類,…}（cli permk）
    private final java.util.Map<String, String> cliDraft = new java.util.HashMap<>();    // local_id → 書きかけ
    /** 新しい CLI の会話を始める作業フォルダ（画面が選んだ道・null＝まだ選んでいない）と、それを選んだ PC。 */
    String cliDir, cliDirPc;

    Conv.Dirs cliDirs() {
        return cliDirs;
    }

    /** その会話の許可の問い {番, 字} か null。 */
    String[] cliPerm(String lid) {
        return lid == null ? null : cliPerm.get(lid);
    }

    String cliDraft(String lid) {
        String d = lid == null ? null : cliDraft.get(lid);
        return d == null ? "" : d;
    }

    /** その問いで選べる選び肢の種類（cli permk・番が合う時だけ）か null（来ていない＝今まで通り 2 つ）。 */
    java.util.List<String> cliPermKinds(String lid, String rid) {
        String[] k = lid == null ? null : cliPermK.get(lid);
        if (k == null || rid == null || !rid.equals(k[1])) return null;
        return java.util.Arrays.asList(k).subList(2, k.length);
    }

    /** 許可の問いに答える（答えは cli did）。サーバーへ言えたか。choice＝y・n か、以前の選び肢の種類（Conv.PERM_KINDS）。 */
    boolean cliAnswer(String lid, String rid, String choice) {
        return cliAnswerLine(lid, rid, Conv.cliPermLine(lid, rid, choice));
    }

    /** 作った答えの行（cli perm …・拒否の一言つきも）をそのまま送る。line が null なら送らない。 */
    boolean cliAnswerLine(String lid, String rid, String line) {
        String[] cur = cliPerm.get(lid);
        if (cur != null && rid.equals(cur[0]) && out.canPermMark()) line = Conv.permMarked(line, cur[1]);   // 見せた字の印（今の問いと違えばサーバーが答えない）
        if (line == null || out.conv(line) != Out.Res.OK) return false;
        if (cur != null && rid.equals(cur[0])) cliPerm.remove(lid);   // 2 回押さない（サーバーが次の問いを送り直す）
        postConv();
        return true;
    }

    /** 答えている最中の番を止める（答えは cli did）。 */
    boolean cliStop(String lid) {
        String line = Conv.cliStopLine(lid);
        return line != null && out.conv(line) == Out.Res.OK;
    }

    // ---- 新しい会話の選択肢の表（cli opts）・モデル・強さ・計画を選んで始める（cli new2）・前回の選び方
    private final java.util.Map<String, Conv.CliOpts> cliOpts = new java.util.HashMap<>();   // 種類 → 届いた表（PC が替わる・つなぎ直すと捨てる）
    private String[] convNewOpt;   // cli new2 で始めて答え待ちの間の {PC の印, 種類, 作業フォルダ, model, effort, perm}（ok で前回の値に覚える）
    private SharedPreferences cliLastPrefs;
    private static final int CLI_LAST_MAX = 200;

    /**
     * サーバーが選択肢の表（cli opts）と選んで始める（cli new2）を受けると言った（caps に cliopts・clinew2 の両方）。
     * 古いサーバーへ知らない行を送ると接続ごと切られる＝caps に両方が無ければ false（Out.conv も同じ caps でしか通さない）。
     */
    boolean cliOptsOk() {
        return out.canCliOpts();
    }

    /** サーバーが新しい会話の作業フォルダを作る命令（cli mkdir）を受けると言った（caps に climkdir）。 */
    boolean cliMkdirOk() {
        return out.canCliMkdir();
    }

    /**
     * 新しい会話の作業フォルダを PC に作る（答えは cli mkdird＝Ui.cliMkdird・ok・exists の後に新しい cli dirs が来る）。parent が null＝ホーム。
     * 名前が使えない・古いサーバーなら送らず false。送れたら true（作れたかは答えで分かる）。
     */
    boolean startMkdir(String parent, String name) {
        String line = Conv.cliMkdirLine(parent, name);
        return line != null && cliMkdirOk() && out.conv(line) == Out.Res.OK;
    }

    /** 選択肢の表を頼む（答えは cli opts の行＝届いたらパネルの描き直しの合図・まだ作れていなければ空の表がまず来て、出来たら送り直される）。送れたか。 */
    boolean requestCliOpts(String kind) {
        String line = Conv.cliOptsAskLine(kind);
        return line != null && cliOptsOk() && out.conv(line) == Out.Res.OK;
    }

    /** 届いている選択肢の表（種類ごと）か null（まだ・このサーバーは出さない）。 */
    Conv.CliOpts cliOpts(String kind) {
        return kind == null ? null : cliOpts.get(kind);
    }

    /**
     * モデル・強さ・権限を選んで新しい会話を始める（答えは cli newed＝convNew と同じ受け方・外れは badopt）。
     * model・effort は null＝既定（-）。送れたら true（送れた＝サーバーへ言えた。始まったかは答えで分かる）。
     * 答えが ok の時だけ、選んだ値を「PC＋種類＋作業フォルダ」ごとに前回の値として覚える（外れた値は覚えない）。
     */
    boolean startCli2(String kind, String dir, String model, String effort, String perm, String text) {
        if (!cliOptsOk() || convNewWaiting() || convSayWaiting()) return false;
        String line = Conv.cliNew2Line(kind, dir, model, effort, perm, text);
        if (line == null || out.conv(line) != Out.Res.OK) return false;
        convNewKind = kind;
        convNewText = text;
        convNewFiles = false;   // ファイルを付けて始めた時は呼んだ所で立てる
        convNewAt = SystemClock.elapsedRealtime();
        convNewOpt = new String[]{convPcId(), kind, dir, model, effort, perm};
        return true;
    }

    private SharedPreferences cliLastPrefs() {
        if (cliLastPrefs == null) cliLastPrefs = getSharedPreferences("cliopts", MODE_PRIVATE);
        return cliLastPrefs;
    }

    private static String cliLastKey(String pc, String kind, String dir) {
        return pc + "\u0001" + kind + "\u0001" + dir;
    }

    /** 前回その PC・種類・作業フォルダで始めた時の {model, effort, perm}（model・effort は null＝既定）か null（覚えが無い・壊れている）。 */
    String[] cliLast(String kind, String dir) {
        if (!Conv.isLive(kind) || dir == null || dir.isEmpty()) return null;
        String v = cliLastPrefs().getString(cliLastKey(convPcId(), kind, dir), null);
        String[] f = v == null ? null : v.split("\t", -1);   // 時刻 \t model \t effort \t perm（空＝既定）
        if (f == null || f.length != 4) return null;
        String m = f[1].isEmpty() ? null : f[1], e = f[2].isEmpty() ? null : f[2];
        if (m != null && !Conv.optValueOk(m) || e != null && !Conv.optValueOk(e) || !Conv.optPermOk(f[3])) return null;
        return new String[]{m, e, "auto".equals(f[3]) ? "ask" : f[3]};   // auto は覚えない（古い物が残っていても ask から）
    }

    /** 前回の選び方を覚える（始めた時に口が自分で呼ぶ・画面から呼んでもよい）。形の外は覚えない。200 件を越えたら古い順に捨てる。 */
    void setCliLast(String kind, String dir, String model, String effort, String perm) {
        putCliLast(convPcId(), kind, dir, model, effort, perm);
    }

    private void putCliLast(String pc, String kind, String dir, String model, String effort, String perm) {
        if (pc == null || !Conv.isLive(kind) || dir == null || dir.isEmpty() || dir.length() > 400
                || model != null && !Conv.optValueOk(model) || effort != null && !Conv.optValueOk(effort) || !Conv.optPermOk(perm)) return;
        if ("auto".equals(perm)) perm = "ask";   // 「自動」は覚えない（次はいつも ask から・モデルと強さは今まで通り覚える）
        SharedPreferences sp = cliLastPrefs();
        SharedPreferences.Editor ed = sp.edit();
        ed.putString(cliLastKey(pc, kind, dir), System.currentTimeMillis() + "\t" + (model == null ? "" : model) + "\t" + (effort == null ? "" : effort) + "\t" + perm);
        java.util.Map<String, ?> all = sp.getAll();
        if (all.size() + 1 > CLI_LAST_MAX) {   // 古い物（時刻の小さい順）から、自分の分を入れて 200 件になるまで捨てる
            java.util.List<java.util.Map.Entry<String, Long>> old = new java.util.ArrayList<>();
            for (java.util.Map.Entry<String, ?> en : all.entrySet()) {
                long ts = 0;
                if (en.getValue() instanceof String) {
                    String s = (String) en.getValue();
                    int t = s.indexOf('\t');
                    try {
                        ts = Long.parseLong(t > 0 ? s.substring(0, t) : "0");
                    } catch (NumberFormatException e) {
                        ts = 0;
                    }
                }
                old.add(new java.util.AbstractMap.SimpleEntry<>(en.getKey(), ts));
            }
            java.util.Collections.sort(old, new java.util.Comparator<java.util.Map.Entry<String, Long>>() {
                public int compare(java.util.Map.Entry<String, Long> a, java.util.Map.Entry<String, Long> b) {
                    return Long.compare(a.getValue(), b.getValue());
                }
            });
            String mine = cliLastKey(pc, kind, dir);
            int drop = all.size() + (all.containsKey(mine) ? 0 : 1) - CLI_LAST_MAX;
            for (int i = 0; i < old.size() && drop > 0; i++) {
                if (old.get(i).getKey().equals(mine)) continue;
                ed.remove(old.get(i).getKey());
                drop--;
            }
        }
        ed.apply();
    }

    private void gotCli(String body) {
        if (body.startsWith("cli sug ")) {   // 入力欄の上の候補（caps に sug の接続だけ Link が渡す・形の外の行は捨てる）
            io.github.kobaaiapps.waai.core.Sug.Got g = io.github.kobaaiapps.waai.core.Sug.parse(body);
            if (g != null && sugStore.apply(g)) postConv();
            return;
        }
        if (body.startsWith("cli sgw ")) {   // 候補が出ない訳（caps に sugw の接続だけ Link が渡す・形の外の行は捨てる）
            io.github.kobaaiapps.waai.core.Sug.WhyGot g = io.github.kobaaiapps.waai.core.Sug.parseWhy(body);
            if (g != null && sugStore.applyWhy(g)) postConv();
            return;
        }
        if (body.startsWith("cli opts ")) {   // 選択肢の表（形の違う行は捨てる・前の表は残す）
            Conv.CliOpts t = Conv.cliOpts(body);
            if (t != null) {   // cli の行はサーバーが clilive を言った接続からだけ来る＝届いた表は信じてよい（送る側の caps は cliOptsOk）
                cliOpts.put(t.kind, t);
                postConv();
            }
            return;
        }
        java.util.List<Conv.Kind> ks = Conv.cliKinds(body);   // サーバーの表の種類の名前と色
        if (ks != null) {
            Conv.learnKinds(ks);
            postConv();
            return;
        }
        Conv.Dirs d = Conv.cliDirs(body);
        if (d != null) {
            cliDirs = d;
            postConv();
            return;
        }
        String[] md = Conv.cliMkdird(body);   // 新しいフォルダを作った訳（道は記録に出さない）
        if (md != null) {
            android.util.Log.i("remote", "会話の板: 新しいフォルダを作った訳 → " + md[0]);
            if (uiCb != null) uiCb.cliMkdird(md[0], md[1]);
            return;
        }
        Object[] nw = Conv.cliNewed(body);
        if (nw != null) {
            android.util.Log.i("remote", "会話の板: CLI を始めた訳 → " + nw[2]);
            deliverAnewed((String) nw[0], (String) nw[1], (String) nw[2]);
            return;
        }
        String[] did = Conv.cliDid(body);
        if (did != null) {
            android.util.Log.i("remote", "会話の板: CLI の " + did[1] + " → " + did[2]);
            if (uiCb != null) uiCb.cliDid(did[0], did[1], did[2]);
            return;
        }
        String[] pk = Conv.cliPermKinds(body);   // 問いの前に来る（番で照らす＝別の問いには使わない）
        if (pk != null) {
            cliPermK.put(pk[0], pk);
            return;
        }
        String[] pm = Conv.cliPerm(body);
        if (pm != null) {
            if (pm[1] == null) {
                cliPerm.remove(pm[0]);
                cliPermK.remove(pm[0]);
            } else cliPerm.put(pm[0], new String[]{pm[1], pm[2]});
            postConv();
            return;
        }
        String[] dr = Conv.cliDraft(body);
        if (dr != null) {
            if (dr[1].isEmpty()) cliDraft.remove(dr[0]);
            else cliDraft.put(dr[0], dr[1]);
            postConv();
        }
    }

    boolean agentsOk() {
        return out.canAgents();
    }

    /** エージェントと新しい会話を始める（答えは anewed）。サーバーへ言えたか。 */
    boolean convNew(String kind, String text) {
        if (convNewWaiting() || convSayWaiting()) return false;
        // CLI の会話は選んだ作業フォルダで（答えは cli newed＝anewed と同じ受け方）
        String line = Conv.isLive(kind) ? Conv.cliNewLine(kind, cliDir, text) : Conv.anewLine(kind, text);
        if (line == null || out.conv(line) != Out.Res.OK) return false;
        convNewKind = kind;
        convNewText = text;
        convNewFiles = false;
        convNewAt = SystemClock.elapsedRealtime();
        convNewOpt = null;   // cli new（選ばない形）は前回の値を書き換えない
        return true;
    }

    boolean convNewWaiting() {
        return convNewKind != null && io.github.kobaaiapps.waai.core.Turn.answerWait(convNewAt, SystemClock.elapsedRealtime());
    }

    String convNewKind() {
        return convNewKind;
    }

    String convNewText() {
        return convNewText;
    }

    void clearConvNew() {
        convNewKind = null;
        convNewText = null;
        convNewAt = -1;
        convNewOpt = null;   // サーバー
    }

    // 画面の「新しい会話」の形（種類）も担当が持つ＝回して作り直しても戻る
    String convNewing;

    /** 使えるエージェントを聞き直す（会話のパネルを開いた時・後から CLI や LM Studio を起こした分）。 */
    void convAgentsAsk() {
        if (out.canScanAgents()) out.conv("agents");
        if (out.canCli()) out.conv("cli dirs");   // CLI と作業フォルダも聞き直す
        convAgentsAskedAt = SystemClock.uptimeMillis();
    }

    private void deliverAnewed(String kind, String lid, String word) {
        if (convNewKind == null || !convNewKind.equals(kind)) return;   // 待っていない（遅れて来た）＝出さない
        if ("ok".equals(word) && lid != null) {
            convListing = false;
            convNewing = null;
            // 送った最初の文の書きかけは担当の側で消す（画面が作り直し中でも同じ文で 2 本始めない）
            if (convNewText != null && convNewText.equals(io.github.kobaaiapps.waai.core.Reply.clean(convDraft("new:" + kind)))) setConvDraft("new:" + kind, "");
            convWatch(lid);   // 始めた会話を見る（パネルは始めの行を待つ）
            String[] o = convNewOpt;   // cli new2 で始めた＝選んだ値を前回の値に覚える（ok の時だけ＝badopt の値は覚えない）
            if (o != null && o[1].equals(kind)) putCliLast(o[0], o[1], o[2], o[3], o[4], o[5]);
            if (convNewFiles) attachSent();   // ファイルを付けて始めた＝置けたカードを外す（始められなければ付けたまま）
        }
        convNewFiles = false;
        if (uiCb != null) uiCb.anewed(kind, lid, word);
        else clearConvNew();
    }

    private final Conv.Drafts convDrafts = new Conv.Drafts();
    private String convSentLid, convSentText, lateCsaidLid, lateCsaidWord, lateCsaidHead;
    private long convSentAt = -1;

    /** 今の相手の PC の印（書きかけを PC ごとに分ける）。1台目（curPc が null）も印を持つ＝返事のパネルの書きかけと同じ Reply.draftPc。 */
    String convPcId() {
        PcStore.Pc pc = curPc();
        return io.github.kobaaiapps.waai.core.Reply.draftPc(pc == null ? PcStore.MAIN : pc.id, mainPin());
    }

    String convDraft(String lid) {
        return convDrafts.get(convPcId(), lid);
    }

    void setConvDraft(String lid, String text) {
        String pc = convPcId();
        if (convDrafts.get(pc, lid).equals(text == null ? "" : text)) return;   // 変わっていない（回転で欄を戻した時など）
        convDrafts.put(pc, lid, text);
        draftDirty = true;
        if (text == null || text.isEmpty()) flushConvDrafts();   // 送った・消した＝すぐ書く（戻った時に前の書きかけが出ない）
        else if (!draftQueued) {   // 打つたびには書かない（間引く）
            draftQueued = true;
            h.postDelayed(draftSaver, DRAFT_SAVE_MS);
        }
    }

    // 書きかけを端末の files/ に保存（tmp→rename）。Conv.Drafts の上限（PC ごとに 16 本・6 台）のまま
    private static final String DRAFT_FILE = "drafts.txt";
    private static final long DRAFT_SAVE_MS = 1500;
    private java.io.File draftFile;
    private boolean draftDirty, draftQueued;
    private final Runnable draftSaver = new Runnable() { public void run() { flushConvDrafts(); } };

    /** 待たせている書きかけの保存を今する（画面が止まる・サービスが終わる・書きかけを空にした時）。 */
    void flushConvDrafts() {
        h.removeCallbacks(draftSaver);
        draftQueued = false;
        if (!draftDirty || draftFile == null) return;
        if (io.github.kobaaiapps.waai.core.DraftFile.save(draftFile, convDrafts.save())) draftDirty = false;
    }

    String[] saveConvDrafts() {
        return convDrafts.save();
    }

    /** 今の PC の書きかけのある会話の数（PC のタブで替える前に知らせる）。 */
    int convDraftCount() {
        return convDrafts.count(convPcId());
    }

    void restoreConvDrafts(String[] s) {
        convDrafts.restore(s);
    }

    /** 見ている会話へ文を送る（text が空＝灰色の候補）。サーバーへ言えたか（答えは csaid）。 */
    boolean convSay(String lid, String text, boolean back) {
        return convSay(lid, text, back, text);
    }

    /** サーバーが会話の転送（caps に xfwd）を受ける。 */
    boolean convFwdOk() {
        return out.canFwd();
    }

    /**
     * 会話の返事 text（Fwd.clean を通した物）を会話 from から会話 to へ転送する（答えは cfwdd＝Ui.cfwdd）。
     * 送れたら null。送らない時は帯に出す本当の訳（字が空か長すぎる・送れない字・同じ会話・つながっていないかサーバーが xfwd を言わない・送れなかった）。
     */
    String convFwd(String from, String to, String text) {
        String line = io.github.kobaaiapps.waai.core.Fwd.line(from, to, text);
        if (line == null) return io.github.kobaaiapps.waai.core.Fwd.refuse(from, to, text);
        if (!convFwdOk()) return io.github.kobaaiapps.waai.core.Fwd.NO_ROUTE();
        return out.conv(line) == Out.Res.OK ? null : io.github.kobaaiapps.waai.core.Fwd.DOWN();
    }

    /** shown＝欄に書いた文（送れたら欄を空にするかの見比べ・訳の字に使う）。text は置いた場所を足した文。 */
    private boolean convSay(String lid, String text, boolean back, String shown) {
        if (convSayWaiting()) return false;
        String line = Conv.csayLine(lid, text, back);
        if (line == null || out.conv(line) != Out.Res.OK) return false;
        convSentFiles = false;   // ファイルを付けた打ちは呼んだ所で立てる
        convSentLid = lid;
        convSentText = shown;
        convSentAt = SystemClock.elapsedRealtime();
        sugStore.dismiss(lid);   // 送った＝その会話の候補は消す（遅れて来る古い行では出し直さない）
        return true;
    }

    // ---- 会話へ付けるファイル

    /** 付けたファイル（スマホの中の場所・名前・大きさ・画像か）。 */
    static final class Attach {
        final android.net.Uri uri;
        final String name;
        final long size;
        final boolean image;

        Attach(android.net.Uri uri, String name, long size, boolean image) {
            this.uri = uri;
            this.name = name;
            this.size = size;
            this.image = image;
        }

        // PC に置けた場所と、その PC（送り直しで置き終えた分をもう一度置かない＝-2 を増やさない）。送るスレッドだけが書く
        volatile String placed, placedPc;
    }

    private volatile boolean convSentFiles;   // 今待っている csaid はファイルを付けて打った物（ok でカードを外す・訳の字を分ける）

    boolean convSentFiles() {
        return convSentFiles;
    }

    /** 打った文の訳が ok＝付けたカードを外す（主のスレッド）。 */
    void attachSent() {
        if (uploading) return;
        for (java.util.Iterator<Attach> it = attach.iterator(); it.hasNext(); ) if (it.next().placed != null) it.remove();   // 置いて打てた物だけ
    }

    private final java.util.List<Attach> attach = new java.util.ArrayList<>();   // 主のスレッドだけで触る
    private volatile boolean uploading;
    private int fidSeq;
    private final java.util.Map<Integer, Object[]> saved = new java.util.HashMap<>();   // 番号 → {訳, 場所}（fsaved が置く・送るスレッドが待つ）
    static final long FILE_WAIT_MS = 30000;   // fend の後に fsaved を待つ・小分けが進まない間の上限

    java.util.List<Attach> attachments() {
        return java.util.Collections.unmodifiableList(new java.util.ArrayList<>(attach));
    }

    boolean uploading() {
        return uploading;
    }

    boolean filesOk() {
        return out.canFiles();
    }

    void removeAttach(int i) {
        if (!uploading && i >= 0 && i < attach.size()) attach.remove(i);
    }

    void clearAttach() {
        if (!uploading) attach.clear();
    }

    /** 付ける（名前と大きさを読む）。付けられなかった訳（多すぎる・大きすぎる・読めない）を返す（全部付けられたら null）。 */
    String addAttach(java.util.List<android.net.Uri> uris) {
        if (uploading) return Msg.t("att.uploading");
        return addTo(attach, uris);
    }

    /** 付ける先の並びを選べる形（会話のパネルの attach・上の「文字」の欄の 📎 の使い捨ての並び）。 */
    private String addTo(java.util.List<Attach> dst, java.util.List<android.net.Uri> uris) {
        String why = null;
        android.content.ContentResolver cr = getContentResolver();
        for (android.net.Uri u : uris) {
            if (u == null) continue;
            if (!"content".equals(u.getScheme())) {   // file:// 等はこのアプリの中（鍵の置き場）も読めてしまう＝受けない
                why = Msg.t("att.bad_kind");
                continue;
            }
            if (dst.size() >= Files.MAX_FILES) {
                why = Msg.t("att.too_many", "n", String.valueOf(Files.MAX_FILES));
                break;
            }
            String name = null;
            long size = -1;
            try (android.database.Cursor c = cr.query(u, new String[]{android.provider.OpenableColumns.DISPLAY_NAME,
                    android.provider.OpenableColumns.SIZE}, null, null, null)) {
                if (c != null && c.moveToFirst()) {
                    name = c.isNull(0) ? null : c.getString(0);
                    size = c.isNull(1) ? -1 : c.getLong(1);
                }
            } catch (RuntimeException e) {
                why = Files.say("read");
                continue;
            }
            String mime = null;
            try {
                mime = cr.getType(u);
            } catch (RuntimeException ignored) {
            }
            // 縮める画像（動く GIF・SVG は縮めずにそのまま）
            boolean image = mime != null && mime.startsWith("image/") && !mime.equals("image/gif") && !mime.equals("image/svg+xml");
            if (!image && size > Files.MAX) {
                why = Msg.t("att.big_named", "name", name == null ? Msg.t("att.file") : name, "why", Files.say("big"));
                continue;
            }
            dst.add(new Attach(u, name == null ? (image ? "image.jpg" : "file") : name, size, image));
        }
        return why;
    }

    /** fsaved が来た（読むスレッドから）。 */
    private void gotSaved(int fid, String word, String path) {
        synchronized (saved) {
            saved.put(fid, new Object[]{word, path});
            saved.notifyAll();
        }
    }

    /**
     * 付けたファイルを PC に置いてから、置いた場所を足した文をその会話へ打つ（送るスレッド）。始められたか。
     * 途中で切れた・断られた＝付けたまま残す（もう一度「送る」で送り直す）・訳は files で。
     */
    boolean convSendFiles(final String lid, final String text, final boolean back) {
        if (uploading || attach.isEmpty() || !out.canFiles() || convSayWaiting()) return false;
        return upload(new java.util.ArrayList<>(attach), lid, text, back, false, null);
    }

    private volatile boolean convNewFiles;   // 今待っている cli newed はファイルを付けて始めた物（ok でカードを外す）

    /**
     * 付けたファイルを PC に置いてから、置いた場所を最初の文の後ろに「添付: <道>」で足して
     * 新しい会話を始める（cli new2・送るスレッド）。typed＝欄に書いた文（始まったら欄を空にする照らし）。始められたか。
     * 途中で切れた・断られた＝付けたまま残す（もう一度「始める」で送り直す・置けた分は使い回す）・訳は files で。
     */
    boolean startCli2Files(String kind, String dir, String model, String effort, String perm, String text, String typed) {
        if (uploading || attach.isEmpty() || !out.canFiles() || !out.canCliNew3() || convNewWaiting() || convSayWaiting()) return false;
        return upload(new java.util.ArrayList<>(attach), null, text, false, false, new String[]{kind, dir, model, effort, perm, typed});
    }

    /**
     * 上の「文字」の欄の 📎＝選んだ写真・ファイルを PC に置くだけ（会話のパネルの付けたカード attach とは別の並び・置き終えても打たない）。
     * 置けたら Ui.placed に置いた場所の行（欄に足す）。始められなかった訳・一部を付けられなかった訳を返す（全部始めたら null）。
     */
    String placeFiles(java.util.List<android.net.Uri> uris) {
        if (uploading) return Msg.t("att.uploading");
        if (!out.canFiles()) return Files.say("down");
        java.util.List<Attach> list = new java.util.ArrayList<>();
        String why = addTo(list, uris);
        if (list.isEmpty()) return why;
        upload(list, null, null, false, true, null);
        return why;
    }

    /** 置き終えた（主のスレッド・top の時）＝置いた場所の行を画面へ（置けなかった・PC を替えた時は訳だけ）。 */
    private void placedDone(String why, String pc, java.util.List<String> paths) {
        String note, line = null;
        if (why != null) {
            android.util.Log.i("remote", "ファイル（文字の欄）: 置けなかった（" + why + "）");
            note = Files.say(why);
        } else if (!pc.equals(convPcId())) {
            note = Msg.t("att.pc_changed_field");
        } else {
            line = Files.withPaths("", paths);
            note = Msg.t(line == null ? "att.placed_long" : "att.placed_ok");
        }
        if (uiCb == null) {   // 画面が無い（回している・裏へ回った）＝控えて、戻った画面へ渡す（置けた場所の行を捨てない）
            placedLate = new String[]{note, line};
            return;
        }
        uiCb.placed(note, true, line);
    }

    private String[] placedLate;   // 主のスレッドだけ（{訳, 場所の行|null}）

    /** 画面が無い間に置き終えた訳と場所の行（無ければ null・取ったら消す）。 */
    String[] takePlaced() {
        String[] r = placedLate;
        placedLate = null;
        return r;
    }

    /** 送るスレッドを起こす（top＝上の「文字」の欄の 📎＝置いた場所を Ui.placed で返すだけ・会話へは打たない）。
     *  fresh＝新しい会話を始める {種類, 作業フォルダ, model, effort, perm, 欄の文}（null＝lid の会話へ打つ）。 */
    private boolean upload(final java.util.List<Attach> list, final String lid, final String text, final boolean back, final boolean top,
                           final String[] fresh) {
        final String pc = convPcId();   // 送っている間に PC を替えたらやめる
        final long conn = out.fileConn();
        uploading = true;
        new Thread(new Runnable() {
            /** 道・接続・PC が替わった（サーバーは書きかけを捨てている）。 */
            boolean moved() {
                return out.fileConn() != conn || !pc.equals(convPcId());
            }

            /** サーバーがこの番号を断った（その場で fsaved が来た）訳・無ければ null（残りを送り続けない）。 */
            String refused(int fid) {
                synchronized (saved) {
                    Object[] g = saved.get(fid);
                    return g != null && !"ok".equals(g[0]) ? (String) g[0] : null;
                }
            }

            public void run() {
                final java.util.List<String> paths = new java.util.ArrayList<>();
                String fail = null;
                for (int i = 0; i < list.size() && fail == null; i++) {
                    Attach a = list.get(i);
                    if (a.placed != null && pc.equals(a.placedPc)) {   // 前の送りで置けた＝場所を使い回す
                        paths.add(a.placed);
                        continue;
                    }
                    byte[] data = a.image ? shrink(a.uri) : null;
                    boolean shrunk = data != null;
                    if (data == null) data = readAll(a.uri);   // 縮められない画像はそのまま送る
                    if (data == null || data.length == 0) {
                        fail = "read";
                        break;
                    }
                    if (data.length > Files.MAX) {
                        fail = "big";
                        break;
                    }
                    final int fid;
                    synchronized (saved) {
                        fid = ++fidSeq;
                        saved.remove(fid);
                    }
                    String name = shrunk ? Files.jpgName(a.name) : a.name;
                    if (moved() || out.file(Files.putLine(fid, data.length, name)) != Out.Res.OK) {
                        fail = "down";
                        break;
                    }
                    long last = SystemClock.elapsedRealtime();
                    int lastPct = -1, lastQ = Integer.MAX_VALUE;
                    for (int off = 0; off < data.length && fail == null; off += Files.CHUNK) {
                        // サーバーの返事の来ていない行が溜まっている間は待つ（パッドの操作を待たせない・送り溜めに積まない）
                        int q;
                        while ((q = out.fileQueue()) > 8) {
                            if (q < lastQ) {   // 返事が進んだ
                                last = SystemClock.elapsedRealtime();
                                lastQ = q;
                            }
                            if (q < 0 || moved() || SystemClock.elapsedRealtime() - last > FILE_WAIT_MS) {
                                fail = "down";
                                break;
                            }
                            String r = refused(fid);
                            if (r != null) {
                                fail = r;
                                break;
                            }
                            SystemClock.sleep(15);
                        }
                        lastQ = Integer.MAX_VALUE;
                        if (fail != null) break;
                        String r = refused(fid);
                        if (r != null) {
                            fail = r;
                            break;
                        }
                        if (moved() || out.file(Files.datLine(fid, data, off)) != Out.Res.OK) {
                            fail = "down";
                            break;
                        }
                        last = SystemClock.elapsedRealtime();
                        int pct = (int) ((off + Math.min(Files.CHUNK, data.length - off)) * 100L / data.length);
                        if (pct / 10 != lastPct / 10) {
                            lastPct = pct;
                            // 上の欄の 📎 は進みの字を出さない（待ちの字・終わりの訳だけ）
                            if (!top) postFiles(Msg.t("att.sending", "i", String.valueOf(i + 1), "n", String.valueOf(list.size()), "pct", String.valueOf(pct)), false, false);
                        }
                    }
                    if (fail != null) break;
                    if (moved() || out.file(Files.endLine(fid, data)) != Out.Res.OK) {
                        fail = "down";
                        break;
                    }
                    // 待ちは「返事が最後に進んでから」数える（遅い道で送り溜めの中にある間に時間切れにしない）
                    Object[] got = null;
                    last = SystemClock.elapsedRealtime();
                    int q0 = out.fileQueue();
                    while (true) {
                        synchronized (saved) {
                            got = saved.remove(fid);
                            if (got == null) {
                                try {
                                    saved.wait(200);
                                } catch (InterruptedException e) {
                                    break;
                                }
                                got = saved.remove(fid);
                            }
                        }
                        if (got != null) break;
                        int q = out.fileQueue();
                        if (q >= 0 && q < q0) {
                            q0 = q;
                            last = SystemClock.elapsedRealtime();
                        }
                        if (q < 0 || moved() || SystemClock.elapsedRealtime() - last > FILE_WAIT_MS) break;
                    }
                    if (got == null) fail = moved() ? "down" : "timeout";
                    else if (!"ok".equals(got[0])) fail = (String) got[0];
                    else {
                        a.placed = (String) got[1];
                        a.placedPc = pc;
                        paths.add(a.placed);
                    }
                }
                final String why = fail;
                h.post(new Runnable() {
                    public void run() {
                        uploading = false;
                        if (top) {   // 上の「文字」の欄＝置いた場所を返すだけ
                            placedDone(why, pc, paths);
                            return;
                        }
                        if (why != null) {
                            android.util.Log.i("remote", "ファイル: 送れなかった（" + why + "）");
                            if (uiCb != null) uiCb.files(Msg.t("att.say_kept", "say", Files.say(why)), true, false);
                            return;
                        }
                        if (!pc.equals(convPcId())) {   // 置き終えた後に PC を替えた＝前の PC の会話へは打たない
                            if (uiCb != null) uiCb.files(Msg.t("att.pc_changed_chat"), true, false);
                            return;
                        }
                        String t = Files.withPaths(text, paths);
                        if (t == null) {
                            if (uiCb != null) uiCb.files(Msg.t("att.text_long"), true, false);
                            return;
                        }
                        if (fresh != null) {   // 新しい会話の最初の文に足して始める（カードは cli newed が ok の時に外す）
                            if (!startCli2(fresh[0], fresh[1], fresh[2], fresh[3], fresh[4], t)) {
                                if (uiCb != null) uiCb.files(Msg.t("att.new_fail"), true, false);
                                return;
                            }
                            convNewText = fresh[5];   // 始まったら欄の書きかけを空にする照らしは、欄に書いた文で
                            convNewFiles = true;
                            if (uiCb != null) uiCb.files(Msg.t("att.new_going"), false, false);
                            return;
                        }
                        if (!convSay(lid, t, back, text)) {
                            if (uiCb != null) uiCb.files(Msg.t("att.say_fail"), true, false);
                            return;
                        }
                        convSentFiles = true;   // カードは csaid が ok の時に外す（打てなければ付けたまま＝置けた分は使い回す）
                        if (uiCb != null) uiCb.files(Msg.t("att.say_going"), false, false);
                    }
                });
            }
        }, "remote-files").start();
        return true;
    }

    private void postFiles(final String note, final boolean end, final boolean ok) {
        h.post(new Runnable() {
            public void run() {
                if (uiCb != null) uiCb.files(note, end, ok);
            }
        });
    }

    /** 画像を縮めて JPEG に（長い辺 Files.IMAGE_LONG・向きは直す・位置の情報は落ちる）。読めなければ null。 */
    private byte[] shrink(android.net.Uri u) {
        try {
            android.graphics.ImageDecoder.Source src = android.graphics.ImageDecoder.createSource(getContentResolver(), u);
            android.graphics.Bitmap bm = android.graphics.ImageDecoder.decodeBitmap(src, new android.graphics.ImageDecoder.OnHeaderDecodedListener() {
                public void onHeaderDecoded(android.graphics.ImageDecoder dec, android.graphics.ImageDecoder.ImageInfo info,
                                            android.graphics.ImageDecoder.Source s) {
                    int w = info.getSize().getWidth(), hh = info.getSize().getHeight(), l = Math.max(w, hh);
                    if (l > Files.IMAGE_LONG) {
                        float k = Files.IMAGE_LONG / (float) l;
                        dec.setTargetSize(Math.max(1, Math.round(w * k)), Math.max(1, Math.round(hh * k)));
                    }
                    dec.setAllocator(android.graphics.ImageDecoder.ALLOCATOR_SOFTWARE);
                }
            });
            // 透ける所は白に（JPEG に透けは無い＝黒くならないように）
            android.graphics.Bitmap out2 = android.graphics.Bitmap.createBitmap(bm.getWidth(), bm.getHeight(), android.graphics.Bitmap.Config.ARGB_8888);
            android.graphics.Canvas cv = new android.graphics.Canvas(out2);
            cv.drawColor(0xFFFFFFFF);
            cv.drawBitmap(bm, 0, 0, null);
            bm.recycle();
            java.io.ByteArrayOutputStream o = new java.io.ByteArrayOutputStream();
            out2.compress(android.graphics.Bitmap.CompressFormat.JPEG, Files.IMAGE_Q, o);
            out2.recycle();
            return o.toByteArray();
        } catch (IOException | RuntimeException | OutOfMemoryError e) {
            android.util.Log.i("remote", "ファイル: 絵を読めない（" + e.getClass().getSimpleName() + "）");
            return null;
        }
    }

    /** そのまま読む（Files.MAX を超えたら超えた所で止める＝大きさで断る）。読めなければ null。 */
    private byte[] readAll(android.net.Uri u) {
        try (java.io.InputStream in = getContentResolver().openInputStream(u)) {
            if (in == null) return null;
            java.io.ByteArrayOutputStream o = new java.io.ByteArrayOutputStream();
            byte[] b = new byte[64 * 1024];
            int n;
            while ((n = in.read(b)) > 0) {
                o.write(b, 0, n);
                if (o.size() > Files.MAX) break;
            }
            return o.toByteArray();
        } catch (IOException | RuntimeException | OutOfMemoryError e) {
            return null;
        }
    }

    boolean convSayOk() {
        return out.canConvSay();
    }

    // ---- 会話のパネルの「/」の一覧（会話ごとにサーバーから受けた物・新しい接続で捨てる）と、このスマホで選んだ回数
    private final java.util.Map<String, io.github.kobaaiapps.waai.core.Slash.Got> slashGot = new java.util.HashMap<>();
    private final java.util.Map<String, Long> slashAskedAt = new java.util.HashMap<>();
    private java.util.Map<String, long[]> slashUse;
    static final long SLASH_ASK_MS = 20000;   // 同じ会話へ聞き直すのはこれより後（変わっていなければ = だけ返る）

    /** 今の道のサーバーが「/」の一覧を出す。 */
    boolean slashOk() {
        return out.canSlash();
    }

    /** 今の道のサーバーが「PC の前のウィンドウが Claude のアプリ」と言っている（Bluetooth・古いサーバーは偽）。 */
    boolean claudeFront() {
        return out.claudeFront();
    }

    /** その会話の一覧（まだ受けていなければ null）。 */
    java.util.List<io.github.kobaaiapps.waai.core.Slash.Item> slashItems(String lid) {
        io.github.kobaaiapps.waai.core.Slash.Got g = lid == null ? null : slashGot.get(lid);
        return g == null ? null : g.items;
    }

    /** その会話の一覧をサーバーに聞く（SLASH_ASK_MS の内は聞き直さない・force は一覧を開いた時）。 */
    void slashAsk(String lid, boolean force) {
        if (lid == null || !out.canSlash()) return;
        long now = SystemClock.elapsedRealtime();
        Long at = slashAskedAt.get(lid);
        if (at != null && now - at < (force ? 3000 : SLASH_ASK_MS)) return;
        io.github.kobaaiapps.waai.core.Slash.Got g = slashGot.get(lid);
        String line = io.github.kobaaiapps.waai.core.Slash.ask(lid, g == null ? null : g.sig);
        if (line != null && out.conv(line) == Out.Res.OK) slashAskedAt.put(lid, now);
    }

    // 新しい会話の画面の「/」の一覧（鍵は new:<種類>・頼んだ作業フォルダを覚える＝替えたら捨てて頼み直す）
    private final java.util.Map<String, String> slashNewDir = new java.util.HashMap<>();

    /** 今の道のサーバーが新しい会話の画面の「/」と 📎 を受ける（caps に clinew3）。 */
    boolean cliNew3Ok() {
        return out.canCliNew3();
    }

    /** 新しい会話の画面の一覧をサーバーに聞く（作業フォルダを替えた時はすぐ・同じなら SLASH_ASK_MS の内は聞き直さない・force は一覧を開いた時）。 */
    void slashAskNew(String kind, String dir, boolean force) {
        String key = io.github.kobaaiapps.waai.core.Slash.newKey(kind);
        if (key == null || !out.canCliNew3()) return;
        String d = dir == null ? "" : dir;
        if (!d.equals(slashNewDir.get(key))) {   // 作業フォルダを替えた＝前の一覧は別のフォルダの物
            slashGot.remove(key);
            slashAskedAt.remove(key);
        }
        long now = SystemClock.elapsedRealtime();
        Long at = slashAskedAt.get(key);
        if (at != null && now - at < (force ? 3000 : SLASH_ASK_MS)) return;
        io.github.kobaaiapps.waai.core.Slash.Got g = slashGot.get(key);
        String line = io.github.kobaaiapps.waai.core.Slash.askNew(kind, g == null ? null : g.sig, d);
        if (line != null && out.conv(line) == Out.Res.OK) {
            slashAskedAt.put(key, now);
            slashNewDir.put(key, d);
        }
    }

    private void gotSlash(io.github.kobaaiapps.waai.core.Slash.Got g) {
        if (g.items == null) {   // 前に受けた物と同じ（印が違えば受け直す）
            io.github.kobaaiapps.waai.core.Slash.Got old = slashGot.get(g.lid);
            if (old == null || !g.sig.equals(old.sig)) slashAskedAt.remove(g.lid);
            return;
        }
        slashGot.put(g.lid, g);
        if (uiCb != null) uiCb.slash(g.lid);
    }

    private void slashForget() {
        slashGot.clear();
        slashAskedAt.clear();
        slashNewDir.clear();
        cmodels.clear();   // 別の PC・つなぎ直した＝モデルはサーバーが送り直す
        cmhows.clear();    // 替え方もサーバーが送り直す
        cmperms.clear();   // 権限も（サーバーが送り直す）
        cmAsked.clear();
    }

    // ---- 会話の流れの物（画像・成果物）。中身は押した時だけ 1 本ずつ頼み（oget・流れの中では頼まない）、32MB まで覚える。主のスレッドだけで触る
    private final io.github.kobaaiapps.waai.core.Objs.Client objs = new io.github.kobaaiapps.waai.core.Objs.Client();
    private boolean objTicking;

    /** サーバーが Antigravity の新しい会話のオーケストラ（/boost・/swarm）を受ける（caps に agyboost）。 */
    boolean agyBoostOk() {
        return out.canAgyBoost();
    }

    /** サーバーが CLI の会話にも「/」の一覧を返す（caps に slash2）。 */
    boolean slash2Ok() {
        return out.canSlash2();
    }

    /** サーバーが Codex のアプリの会話（送れるカード）にも「/」の一覧を返す（caps に slash3）。 */
    boolean slash3Ok() {
        return out.canSlash3();
    }

    /** サーバーが物の塊を出す（caps に objs・sessions 11 を言える）。 */
    boolean objsOk() {
        return out.canObjs();
    }

    /** その物の様子（coSize＝流れの co の大きさ）。 */
    io.github.kobaaiapps.waai.core.Objs.Status objStatus(String oid, long coSize) {
        return objs.status(oid, coSize);
    }

    /**
     * その物の中身を取りたい（押した＝retry）。頼む順番に入れ、つながっていれば 1 本ずつ送る。順番に入れたら真。
     * 受け取った物は {@link #objStatus} で読む（変わると Ui.obj が来る）。
     */
    boolean objWant(String lid, String oid, char kind, long coSize, boolean retry) {
        if (!objsOk()) return false;
        boolean q = objs.want(lid, oid, kind, coSize, retry);
        if (q) objPump();
        return q;
    }

    /** 次の頼みを送る（運んでいる間は送らない）。送れなければ順番待ちへ戻す。 */
    private void objPump() {
        String line = objs.nextLine(SystemClock.elapsedRealtime());
        if (line != null && out.conv(line) != Out.Res.OK) objs.sendFailed();   // 送れなかった＝順番待ちへ戻し、下で次の見回りを仕掛ける
        if (!objTicking && (objs.activeOid() != null || objs.waiting() > 0)) {
            objTicking = true;
            h.postDelayed(objTick, 1000);
        }
    }

    private final Runnable objTick = new Runnable() {
        public void run() {
            objTicking = false;
            String t = objs.tick(SystemClock.elapsedRealtime());
            if (t != null && uiCb != null) uiCb.obj(t);
            objPump();
        }
    };

    private void objFeed(io.github.kobaaiapps.waai.core.Objs.Ev ev) {
        String oid = objs.feed(ev, SystemClock.elapsedRealtime());
        if (oid != null) {
            if (uiCb != null) uiCb.obj(oid);
            objPump();   // 次の頼みへ
        }
    }

    // ---- 見ている会話のモデル・エフォートと使用量。
    // 値はサーバーの行（cm・usage）を覚えるだけ＝ファイルに残さない。替えるのは cmset（サーバーが /model・/effort を作ってカードの担当で打つ）。
    private final java.util.Map<String, io.github.kobaaiapps.waai.core.Model.Cur> cmodels = new java.util.HashMap<>();
    private final io.github.kobaaiapps.waai.core.Model.UsageCache usageCache = new io.github.kobaaiapps.waai.core.Model.UsageCache();
    static final long USAGE_ASK_MS = 30000;        // 同じパネルを開き直しても、これより前には聞き直さない（サーバーも 60 秒に 1 回しか読まない）

    boolean modelOk() {
        return out.canModel();
    }

    boolean usageOk() {
        return out.canUsage();
    }

    io.github.kobaaiapps.waai.core.Model.Usage usageNow() {
        Link link = convLink();
        return link == null ? null : usageCache.get(convPcId(), pcGen, usageRoute(link), link.conn());
    }

    private int usageRoute(Link link) {
        return link == usbLink ? 0 : link == wifiLink ? 1 : 2;
    }

    /** サーバーが Codex の会話にも cm（読むだけのモデル・強さ）を送る（caps に cxmodel）。 */
    boolean cxModelOk() {
        return out.canCxModel();
    }

    /** サーバーが Codex の会話を読める（caps に native）＝一覧の担当の印と絞り込みをいつも出す。 */
    boolean nativeListOk() {
        return out.canNative();
    }

    io.github.kobaaiapps.waai.core.Model.Cur modelOf(String lid) {
        return lid == null ? null : cmodels.get(lid);
    }

    private void gotModel(io.github.kobaaiapps.waai.core.Model.Cur c) {
        cmodels.put(c.lid, c);
        if (uiCb != null) uiCb.cmodel(c.lid);
    }

    /** 使用量を聞く（force＝パネルを開いた時・USAGE_ASK_MS の内は 3 秒まで詰める）。 */
    void usageAsk(boolean force) {
        Link link = convLink();
        if (link == null || !out.canUsage()) return;
        String pc = convPcId();
        int gen = pcGen, route = usageRoute(link), conn = link.conn();
        long now = SystemClock.uptimeMillis();
        if (!usageCache.shouldAsk(pc, gen, route, conn, now, force ? 3000 : USAGE_ASK_MS)) return;
        if (out.askUsage() == Out.Res.OK) usageCache.requested(pc, gen, route, conn, now);
    }

    // ---- 会話ごとの替え方（cmt）と、どの AI の会話でも替える cmset2
    private final java.util.Map<String, String> cmhows = new java.util.HashMap<>();

    /** 今の道のサーバーが cmt・cmset2 を言った。 */
    boolean cmAnyOk() {
        return out.canCmAny();
    }

    /**
     * 見ている会話の替え方（claude・no・CLI の種類の名前）か null（まだ来ていない・言わないサーバー）。
     * サーバーの表の mdl が none の種類は null＝モデルのカードを出さない（cmt の後に表が来ても同じ）。
     */
    String cmHow(String lid) {
        String how = lid == null ? null : cmhows.get(lid);
        return io.github.kobaaiapps.waai.core.Model.howOk(how) ? how : null;
    }

    // ---- 会話の途中で権限（毎回聞く・自動・計画）も替える。サーバーは cmt と同じ時に cmp（今と選べる物）を送る
    private final java.util.Map<String, io.github.kobaaiapps.waai.core.Model.Perm> cmperms = new java.util.HashMap<>();
    /** 替える頼み（m＝モデル・エフォート・p＝権限）を送った順。サーバーの cmsaid は頼んだ順に 1 つずつ返る＝どちらの訳かをここで決める。 */
    private final java.util.ArrayDeque<Character> cmAsked = new java.util.ArrayDeque<>();

    /** 今の道のサーバーが cmp・cmperm を言った。 */
    boolean cmPermOk() {
        return out.canCmPerm();
    }

    /** 見ている会話の今の権限と選べる権限（まだ来ていない・言わないサーバーは null）。 */
    io.github.kobaaiapps.waai.core.Model.Perm permOf(String lid) {
        return lid == null || !out.canCmPerm() ? null : cmperms.get(lid);
    }

    /** 会話の途中で権限を替える（perm は ask・auto・plan）。送れたら true。 */
    boolean cmSetPerm(String lid, String perm) {
        String line = io.github.kobaaiapps.waai.core.Model.setPerm(lid, perm);
        if (line == null || !out.canCmPerm() || out.conv(line) != Out.Res.OK) return false;
        asked('p');
        return true;
    }

    private boolean cmSaidPerm;

    /** 今届いた cmsaid（uiCb.cmsaid の呼びの中だけ）は権限の頼みの訳か。 */
    boolean cmSaidPerm() {
        return cmSaidPerm;
    }

    private void asked(char what) {
        while (cmAsked.size() >= 4) cmAsked.pollFirst();
        cmAsked.addLast(what);
    }

    /** 次の cmsaid が権限の頼みの訳か（頼んだ順に 1 つずつ引く・頼みが無ければ今まで通りモデルの訳）。 */
    boolean cmSaidIsPerm() {
        Character c = cmAsked.pollFirst();
        return c != null && c == 'p';
    }

    /** どの AI の会話でもモデル・エフォートを替える（値は表の物・null＝替えない）。送れたら true。 */
    boolean cmSet2(String lid, String model, String effort) {
        String line = io.github.kobaaiapps.waai.core.Model.set2(lid, model, effort);
        boolean ok = line != null && out.canCmAny() && out.conv(line) == Out.Res.OK;
        if (ok) asked('m');
        return ok;
    }

    // ---- ターミナル。開くのは 1 本だけ・覚えはメモリだけ（打った字・出力はファイルにも記録にも残さない）
    // 列・行は画面の欄の大きさから（縦長のスマホは 80 列に決め打ちしない）・欄が変わったら tsize。
    static final int TERM_COLS = 80, TERM_ROWS = 30;   // 欄の大きさがまだ分からない時
    private io.github.kobaaiapps.waai.core.Term.Screen termScreen;
    private Link termLink;
    private int termConn = -1, termNum = 0, termSeq = 0;
    private String termPc, termNote = "";
    private int termSt = 0;   // 0＝閉じている・1＝開いている途中（tok 待ち）・2＝開いた・3＝終わった（字は残す）

    /** 今の道のサーバーがターミナルを受ける（caps に term2＝この端末が PC の admin・TLS の道）。 */
    boolean termOk() {
        return out.canTerm();
    }

    int termState() {
        if ((termSt == 1 || termSt == 2) && (termLink == null || termLink != convLink() || termLink.conn() != termConn)) {
            termSt = 3;   // 接続が切れた・替わった＝サーバーはその接続の端末を全部閉じている
            termNote = Msg.t("rs.tm_cut");
        }
        return termSt;
    }

    String termText() {
        return termScreen == null ? "" : termScreen.text();
    }

    /** 色つきの写し（実の色は th の組で決める）。 */
    io.github.kobaaiapps.waai.core.Term.Styled termStyled(io.github.kobaaiapps.waai.core.Term.Theme th) {
        io.github.kobaaiapps.waai.core.Term.Screen s = termScreen;
        // 開いている間はカーソルを反転で描く（最初の見える字が来るまでは描かない＝欄の「接続中…」を消さない）
        return s == null ? new io.github.kobaaiapps.waai.core.Term.Screen(1, 1).styled(th) : s.styled(th, termSt == 2 && s.hasText());
    }

    private Object termDrawn;   // 画面が最後に字を取った写し

    /** 前に字を取ってから写しが変わったか（取ったことにする）。開き直し・閉じた時も「変わった」。 */
    boolean termChanged() {
        io.github.kobaaiapps.waai.core.Term.Screen s = termScreen;
        boolean ch = s != null && s.takeChanged();
        ch |= s != termDrawn;
        termDrawn = s;
        // 開いた・閉じた（カーソルを描く・描かないが替わる）時も
        ch |= termDrawnSt != termSt;
        termDrawnSt = termSt;
        return ch;
    }

    private int termDrawnSt = -1;

    /** 今の相手の PC の名前（ターミナルを開く前の注意・分からなければ空）。 */
    String curPcLabel() {
        return labelOfDraftPc(convPcId());
    }

    /**
     * 会話の PC の印（convPcId＝1台目は「main:<証明書の値>」）から PC の名前。1台目は印のままでは一覧に無い＝
     * null になり、ターミナルを開くと見出しで落ちていた（1台目につないだ時だけ）。分からなければ空。
     */
    private String labelOfDraftPc(String draftId) {
        if (draftId == null) return "";
        String id = draftId.startsWith(PcStore.MAIN + ":") ? PcStore.MAIN : draftId;
        String s = pcLabelOf(id);
        return s == null ? "" : s;
    }

    String termNote() {
        return termNote;
    }

    /** 開いた PC の名前（画面の頭）。 */
    String termPcLabel() {
        return labelOfDraftPc(termPc);
    }

    /** 開く（前の端末は閉じる）。grid＝{列, 行}（欄の大きさから・null は 80×30）。送れたら true。 */
    boolean termOpen(int[] grid) {
        Link link = convLink();
        if (link == null || !out.canTerm()) return false;
        if (termState() == 1 || termSt == 2) termClose();
        int cols = grid == null ? TERM_COLS : grid[0], rows = grid == null ? TERM_ROWS : grid[1];
        termNum = ++termSeq % 1000000 + 1;
        if (out.term(io.github.kobaaiapps.waai.core.Term.newLine(termNum, cols, rows)) != Out.Res.OK) return false;
        termLink = link;
        termConn = link.conn();
        termPc = convPcId();
        termScreen = new io.github.kobaaiapps.waai.core.Term.Screen(cols, rows);
        termSt = 1;
        termNote = Msg.t("rs.tm_starting");
        android.util.Log.i("remote", "ターミナル: 開く（番号 " + termNum + "）");   // 打った字・出力は記録に書かない
        return true;
    }

    /** 打った命令を送る（最後に Enter）。送れたら true。 */
    boolean termSend(String text) {
        if (termState() != 2 || text == null) return false;
        java.util.List<String> lines = io.github.kobaaiapps.waai.core.Term.inLines(termNum, text, true);
        for (String l : lines) if (out.term(l) != Out.Res.OK) return false;
        return true;
    }

    /** Ctrl+C（中断）。 */
    boolean termCtrlC() {
        return termState() == 2 && out.term(io.github.kobaaiapps.waai.core.Term.ctrlC(termNum)) == Out.Res.OK;
    }

    /** 打ったキー（VT の印にした字・Enter は足さない）。送れたら true（空は true）。 */
    boolean termKeys(String vt) {
        if (termState() != 2 || vt == null) return false;
        for (String l : io.github.kobaaiapps.waai.core.Term.keyLines(termNum, vt)) if (out.term(l) != Out.Res.OK) return false;
        return true;
    }

    /** 貼り付け（相手が頼めば ESC[200~ … ESC[201~ で囲む・4096 バイトずつ）。1＝送れた・0＝送れない・-1＝長すぎる。 */
    int termPaste(String text) {
        if (termState() != 2 || termScreen == null) return 0;
        java.util.List<String> lines = io.github.kobaaiapps.waai.core.Term.pasteLines(termNum, text, termScreen.bracketedPaste());
        if (lines == null) return -1;
        for (String l : lines) if (out.term(l) != Out.Res.OK) return 0;
        return 1;
    }

    /** 相手がカーソルキーの型（ESC[?1h）を頼んでいるか（矢印を ESC O x で送る）。 */
    boolean termAppCursor() {
        io.github.kobaaiapps.waai.core.Term.Screen s = termScreen;
        return s != null && s.appCursor();
    }

    /** 欄の大きさが変わった: 開いている間だけ・違う時だけ tsize を送って写しも合わせる。送ったら true。 */
    boolean termResize(int[] grid) {
        io.github.kobaaiapps.waai.core.Term.Screen s = termScreen;
        if (grid == null || s == null || termState() != 2 || grid[0] == s.cols() && grid[1] == s.rows()) return false;
        if (out.term(io.github.kobaaiapps.waai.core.Term.sizeLine(termNum, grid[0], grid[1])) != Out.Res.OK) return false;
        s.resize(grid[0], grid[1]);   // 描き直しは呼ぶ側（ConPTY は大きさが替わると画面を描き直して送ってくる）
        return true;
    }

    /** 閉じる（子の処理はサーバーが木ごと止める）。 */
    void termClose() {
        int st = termState();
        if ((st == 1 || st == 2) && termLink == convLink()) out.term(io.github.kobaaiapps.waai.core.Term.closeLine(termNum));
        termSt = 0;
        termScreen = null;
        termNote = "";
        termLink = null;
        if (uiCb != null) uiCb.term();
    }

    private void termEv(Link from, int conn, io.github.kobaaiapps.waai.core.Term.Ev ev) {
        if (from != termLink || conn != termConn || ev.num != termNum || termSt == 0 || termSt == 3) return;
        switch (ev.kind) {
            case "tok":
                termSt = 2;
                termNote = "pipe".equals(ev.word) ? Msg.t("rs.tm_pipe") : "";
                android.util.Log.i("remote", "ターミナル: 開いた（" + ev.word + "）");
                break;
            case "terr":
                termNote = io.github.kobaaiapps.waai.core.Term.errNote(ev.word);
                if (termSt == 1) termSt = 3;   // 開けなかった
                android.util.Log.i("remote", "ターミナル: 断られた（" + ev.word + "）");
                break;
            case "tout":
                termScreen.feed(ev.data);
                break;
            case "tend":
                termSt = 3;
                termNote = io.github.kobaaiapps.waai.core.Term.endNote(ev.code);
                android.util.Log.i("remote", "ターミナル: 終わった（" + ev.code + "）");
                break;
            default:
                return;
        }
        if (uiCb != null) uiCb.term();
    }

    /** モデル・エフォートを替える（mi・ei は Model の番号・-1＝替えない）。送れたら true。 */
    boolean cmSet(String lid, int mi, int ei) {
        String line = io.github.kobaaiapps.waai.core.Model.set(lid, mi, ei);
        return line != null && out.canModel() && out.conv(line) == Out.Res.OK;
    }

    /** このスマホで選んだ回数と時刻（名前 → {回数, 時刻}）。 */
    java.util.Map<String, long[]> slashUse() {
        if (slashUse == null) slashUse = io.github.kobaaiapps.waai.core.Slash.loadUse(ui.getString("slash_use", ""));
        return slashUse;
    }

    void slashUsed(String name) {
        io.github.kobaaiapps.waai.core.Slash.used(slashUse(), name, System.currentTimeMillis());
        ui.edit().putString("slash_use", io.github.kobaaiapps.waai.core.Slash.saveUse(slashUse)).apply();
    }

    private String convLaterLid;   // 考え中が終わったら欄の文を送る会話（画面が回っても残す・パネルを閉じたらやめる）

    String convLaterLid() {
        return convLaterLid;
    }

    private long convLaterAt;

    void convLater(String lid) {
        convLaterLid = lid;
        convLaterAt = SystemClock.elapsedRealtime();
    }

    /** 預かってからの間（ms・眠っていた間も数える＝elapsedRealtime）。 */
    long convLaterAge() {
        return convLaterLid == null ? 0 : SystemClock.elapsedRealtime() - convLaterAt;
    }

    void clearConvLater() {
        convLaterLid = null;
    }

    /** 打った文の答えを待っている（送ってから Turn.ANSWER_WAIT_MS の間）。 */
    boolean convSayWaiting() {
        return convSentLid != null && io.github.kobaaiapps.waai.core.Turn.answerWait(convSentAt, SystemClock.elapsedRealtime());
    }

    /** 送ってまだ答えが来ていない（時間切れも含む＝画面が時間切れの知らせを出すまで）。 */
    String convSent() {
        return convSentLid;
    }

    String convSentText() {
        return convSentText;
    }

    void clearConvSent() {
        convSentFiles = false;
        convSentLid = null;
        convSentText = null;
        convSentAt = -1;
        lateCsaidLid = null;
    }

    private void deliverCsaid(String lid, String word, String head) {
        if (convSentLid == null || !convSentLid.equals(lid)) return;   // 待っていない（遅れて来た・別の会話）＝出さない
        // 送れた訳なら書きかけは画面の有無に関係なくここで空にする
        // （画面の onCsaid だけが消していた＝閉じている間・パネルを替えた後・答え待ちの時間切れの後は残った）
        if (convDrafts.clearSent(convPcId(), lid, convSentText, word)) {
            draftDirty = true;
            flushConvDrafts();
        }
        if (uiCb != null) {
            uiCb.csaid(lid, word, head);
        } else {   // 画面が回っている最中＝戻った画面へ 1 回だけ
            lateCsaidLid = lid;
            lateCsaidWord = word;
            lateCsaidHead = head;
        }
    }

    /** 見回り: 道・接続が替わった・パネルの開け閉めが変わったら、サーバーへ言い直す（言えなければ次の回に）。 */
    private void convStep() {
        // 相手の PC が替わった＝前の PC の会話の番号を新しい PC へ言わない（一覧から選び直す）
        // 1台目も印を持つ（前は null＝1台目から2台目へ替えても見ていた会話を捨てなかった）
        String pcId = convPcId();
        if (convPc != null && !convPc.equals(pcId)) {
            convItems = new java.util.ArrayList<>();
            convMetas.clear();   // 前の PC の素性は残さない
            convExt.clear();
            smetaWhich = smetaConn = -1;
            projClear();   // 前の PC のプロジェクトは残さない
            sideWhich = sideConn = -1;
            sideStore.clear();
            srvqWhich = srvqConn = -1;   // サーバーの預かり（前の PC の預かりは出さない）
            srvqStore.clear();
            cliAllWhich = cliAllConn = cliAllIdx = -1;
            cliSayWhich = cliSayConn = cliDlgWhich = cliDlgConn = -1;
            java.util.Arrays.fill(declWhich, -1);
            java.util.Arrays.fill(declConn, -1);
            convListed = false;
            convAgents = new java.util.LinkedHashMap<>();
            convNoLogin = new java.util.HashSet<>();
            convExpired = new java.util.HashSet<>();
            convFrom = convConn = -1;
            cliDirs = null;
            cliOpts.clear();   // サーバー
            cliPerm.clear();
            cliPermK.clear();
            cliDraft.clear();
            sugvWhich = sugvConn = sugvSaid = -1;   // 候補（前の PC の候補は出さない・sugv も言い直す）
            sugStore.clear();
            slashForget();
            objs.clear();    // 前の PC で受け取った物（oid の同じ別の物があり得る）は残さない
            convWant = null;
            convListing = true;
            convDirty = true;
            convBoard.watch(null);
            clearConvSent();   // 前の PC へ打った文の答えは待たない（書きかけは Conv.Drafts が PC ごとに持つ＝戻れば出る）
            cliEcho.clear();   // 前の PC へ送った文の仮の表示も捨てる
            clearConvLater();  // 前の PC の会話へ後で送る予約もやめる
            clearConvNew();    // 前の PC で始めた新しい会話の答えも待たない
            postConv();
        }
        convPc = pcId;
        Link l = convLink();
        int which = l == usbLink ? 0 : l == wifiLink ? 1 : l == sideLink && l != null ? 2 : -1;
        int conn = l == null ? -1 : l.conn();
        boolean ok = l != null && out.canConv();
        // 出せない訳が替わったら logcat に 1 行（パネルの下の字も同じ）
        String why = ok ? null : convWhy();
        if (why == null ? convWhyLast != null : !why.equals(convWhyLast)) {
            android.util.Log.i("remote", "会話の板: " + (why == null ? "出せる" : "出せない（" + why + "）"));
            convWhyLast = why;
        }
        if (!ok) {
            if (convFrom != -1) {   // 道が無い・サーバーが出せない＝持っていた物を捨てる（別の PC の会話を残さない）
                convFrom = -1;
                convConn = -1;
                convItems = new java.util.ArrayList<>();
                convMetas.clear();
                convExt.clear();
                smetaWhich = smetaConn = -1;
                projClear();
                cliCapWhich = cliCapConn = -1;   // 種類ごとの表も捨てる（次のサーバーが送り直す）
                io.github.kobaaiapps.waai.core.Caps.forget();
                sideWhich = sideConn = -1;
                sideStore.clear();
                srvqWhich = srvqConn = -1;   // サーバーの預かり
                srvqStore.clear();
                cliAllWhich = cliAllConn = cliAllIdx = -1;
                cliSayWhich = cliSayConn = cliDlgWhich = cliDlgConn = -1;
            java.util.Arrays.fill(declWhich, -1);
            java.util.Arrays.fill(declConn, -1);
                convListed = false;
                convAgents = new java.util.LinkedHashMap<>();
                convNoLogin = new java.util.HashSet<>();
                convExpired = new java.util.HashSet<>();
                cliDirs = null;
                cliOpts.clear();   // サーバー
                sugvWhich = sugvConn = sugvSaid = -1;   // 候補（次のサーバーが送り直す・sugv も言い直す）
                sugStore.clear();
                slashForget();
                convBoard.watch(convWant);
                postConv();
            }
            return;
        }
        // 言った覚えは道と接続の番ごと（別の道・接続で言った物を今の分と数えない）
        boolean fresh = which != convFrom || conn != convConn;
        // パネルを開いていて、頼んでから ConvSay.RETRY_MS たっても一覧が来ない・見ている会話の始めが来ない時は、新しい接続と同じ扱いで頼み直す
        // （サーバーは sessions・watch を受け直すと新しい番で始めから送る＝パネルは消さずに言い直すだけ）。頼み直すのは ConvSay.RETRY_MS に 1 回・
        // 開く・選び直す・つなぎ直すごとに ConvSay.RETRY_MAX 回まで（一覧がまったく来ない間だけ 15 秒ごとに続ける）・記録に 1 行
        long nowU = SystemClock.uptimeMillis();
        if (fresh || convSaid != convOpen || convDirty) convRetries = 0;
        // 一覧がまったく来ない間は、最初の数回のあとも 15 秒ごとに今の接続で頼み直し続ける（ConvSay.retryDue）
        boolean stuck = !fresh && convOpen && convSaid
                && io.github.kobaaiapps.waai.core.ConvSay.retryDue(nowU, convSaidAt, convRetryAt, convRetries, convListed, convWant != null && convBoard.gen < 0);
        if (stuck) {
            // どの道・どの接続の番へ頼み直すか（今の接続と言った接続が同じかも）
            android.util.Log.i("remote", "会話の板: " + (!convListed ? "一覧" : "流れの始め") + "が " + (nowU - convSaidAt) + " ms 来ない＝頼み直す（"
                    + (convRetries + 1) + " 回目・道 " + which + "・接続 " + conn + "・言った道 " + convFrom + "・言った接続 " + convConn + "）");
            convRetryAt = nowU;
            convRetries++;
            convRetryNow = true;   // 頼み直しは convDirty にしない（convDirty は選び直し＝回数を数え直す物・ここで立てると次の見回りで回数が戻る）
        }
        if (!fresh && convOpen && nowU - convAgentsAskedAt >= 30_000) convAgentsAsk();
        if (!io.github.kobaaiapps.waai.core.ConvSay.needs(which, conn, convFrom, convConn, convSaid, convOpen, convDirty) && !convRetryNow) {
            // sessions は言い終えている＝ここで早く戻ると、caps の smeta が後から分かった・言えなかった接続で smeta 1 を言い損ねる
            smetaSay(which, conn);
            projSay(which, conn);
            cliCapSay(which, conn);
            objFileSay(which, conn);
            previewSay(which, conn);   // プレビュー
            cliAcpSay(which, conn);
            sideSay(which, conn);
            cliAllSay(which, conn);
            cliSaySay(which, conn);
            cliDlgSay(which, conn);   // サーバー
            declSay(which, conn);   // サーバー
            srvqSay(which, conn);   // サーバーの預かり
            sugvSay(which, conn);   // 入力欄の上の候補（見えているかの言い直し・言えなくても会話の流れは止めない）
            return;
        }
        // 言えなかった後は、見回りごと（0.25 秒）に送り直さない（ConvSay.FAIL_GAP_MS 待つ）
        if (!io.github.kobaaiapps.waai.core.ConvSay.gapOk(nowU, convTryFailAt)) return;
        boolean ag = out.canAgents();   // エージェントの窓口のサーバー＝一覧に印 a も受け（sessions 2）・使えるエージェントを聞く
        // エージェントの会話へもファイルを受けるサーバー＝印 f も受ける（sessions 3）
        // Codex 等の会話も並べるサーバー＝6 つ目の欄（担当）・印 o も受ける（sessions 4・印 a・f はサーバーの caps のまま）
        // Codex の会話へ送れるサーバー＝送れる会話は印 o を外してもらう（sessions 5）
        // 取り消した知らせ（cb の種類 n）も受けるサーバー＝sessions 6
        // CLI の会話を受けるサーバー＝印 l も受ける（sessions 7）・始められる CLI と作業フォルダを聞く
        // Antigravity CLI も出せるサーバー＝sessions 8（cli dirs に gcli も来る）
        // ログインしていない CLI を知らせるサーバー＝sessions 9（agents の値 2・cli dirs の !）
        boolean cl = out.canCli();
        if (!cliCapSay(which, conn)) return;   // clicap 1（sessions より先・cliacp 1 より先＝cli kinds の後に cap の行が来る）
        if (!objFileSay(which, conn)) return;   // objfile 1（watch より先＝初回の読み込みから種類 f を受ける）
        if (!previewSay(which, conn)) return;   // preview 1（watch より先＝初回の読み込みから種類 w を受ける）
        if (out.conv("sessions " + (convOpen ? (cl ? (out.canObjs() ? "11" : out.canCliAuth2() ? "10" : out.canCliAuth() ? "9" : out.canCliAgy() ? "8" : "7") : out.canNativeNote() ? "6" : out.canNativeSay() ? "5" : out.canNative() ? "4" : ag ? (out.canAgentFiles() ? "3" : "2") : "1")
                : "0")) != Out.Res.OK
                || out.conv("watch " + (convOpen && convWant != null ? convWant : "-")) != Out.Res.OK
                || fresh && out.canScanAgents() && out.conv("agents") != Out.Res.OK
                || cl && fresh && out.conv("cli dirs") != Out.Res.OK) {
            if (!"send".equals(convWhyLast)) android.util.Log.i("remote", "会話の板: 受け口へ言えない（送りの列に入らない・道 " + which + "・接続 " + conn + "）");
            convWhyLast = "send";
            convTryFailAt = nowU;
            return;
        }
        // 言っている間に道・接続が替わった（つなぎ直し・Wi-Fi から Tailscale へ）＝言った行は新しい接続の始めに捨てられる
        // ＝言ったと数えず、次の見回りで今の接続へ言い直す
        Link after = convLink();
        if (!io.github.kobaaiapps.waai.core.ConvSay.sameConn(which, conn, after == l ? which : -2, after == null ? -2 : after.conn(),
                after != null && after.state() == Link.State.UP)) {
            android.util.Log.i("remote", "会話の板: 言っている間に接続が替わった＝今の接続へ言い直す（言う前 道 " + which + "・接続 " + conn + " → 言った後 "
                    + (after == null ? "道なし" : (after == l ? "同じ道" : "別の道") + "・接続 " + after.conn() + Msg.t("usage.sep") + after.state()) + "）");
            return;
        }
        if (fresh) {
            convAgentsAskedAt = nowU;
            convItems = new java.util.ArrayList<>();
            convMetas.clear();   // つなぎ直した＝素性はサーバーが送り直す
            convExt.clear();
            smetaWhich = smetaConn = -1;
            projClear();   // プロジェクトもサーバーが全部を送り直す（proj 1 も言い直す）
            cliAcpWhich = cliAcpConn = -1;   // cliacp 1 も言い直す（サーバーが cli kinds を送り直す）
            io.github.kobaaiapps.waai.core.Caps.forget();   // 種類ごとの表は新しい接続の分だけ（clicap 1 は sessions の前に言った・cap の行は cliacp 1 の後に来る）
            sideWhich = sideConn = -1;   // side 1 も言い直す（サーバーが今の分を送り直す）
            srvqWhich = srvqConn = -1;   // サーバーの預かり: srvq 1 も言い直す（サーバーが今の全部を送り直す）
            cliAllWhich = cliAllConn = cliAllIdx = -1;
            cliSayWhich = cliSayConn = cliDlgWhich = cliDlgConn = -1;
            java.util.Arrays.fill(declWhich, -1);
            java.util.Arrays.fill(declConn, -1);
            convListed = false;
            convAgents = new java.util.LinkedHashMap<>();   // 新しい接続＝聞き直した答えを待つ
            convNoLogin = new java.util.HashSet<>();
            convExpired = new java.util.HashSet<>();
            cliDirs = null;   // 同じく CLI と作業フォルダも
            cliOpts.clear();   // 選択肢の表も（画面が頼み直す）
            cliPerm.clear();
            cliPermK.clear();
            cliDraft.clear();
            sugvWhich = sugvConn = sugvSaid = -1;   // 候補はつなぎ直しで捨てる・sugv 1 も言い直す（サーバーは接続ごとに覚える）
            sugStore.clear();
            slashForget();   // 別の PC・つなぎ直した＝一覧は聞き直す
            objs.reset();    // 運んでいた物・順番待ちは捨てる（流れの中は頼まない＝押して待っていた物は画面が待ちをやめて短い訳を出す・押し直せばまた頼む）
            h.post(new Runnable() {
                public void run() {
                    if (uiCb != null) uiCb.obj(null);
                }
            });
            convBoard.fresh();   // 新しい接続＝サーバーの番は 1 から
        }
        // 会話ごとの作業フォルダ・作った時刻・枝（sm の行）は、sessions を言った後に接続ごとに 1 回頼む
        // （caps に smeta が無いサーバーへは送らない＝Out.conv が断る・言えなければ次の見回りで頼み直す）
        if (!smetaSay(which, conn)) return;
        if (!projSay(which, conn)) return;   // 手で分けるプロジェクト（proj を言わないサーバーへは送らない）
        if (!archSay(which, conn)) return;   // 会話のアーカイブ（arch を言わないサーバーへは送らない）
        if (!cliAcpSay(which, conn)) return;   // 表の種類の CLI の会話（cliacp を言わないサーバーへは送らない）
        if (!sideSay(which, conn)) return;   // 会話のサイドバー（side を言わないサーバーへは送らない）
        if (!cliAllSay(which, conn)) return;
        if (!cliSaySay(which, conn)) return;
        if (!cliDlgSay(which, conn)) return;   // 新しい訳の語を読む（clidlg を言わないサーバーへは送らない）
        if (!declSay(which, conn)) return;   // cbq・presence・alias・keepalive を読む（言わないサーバーへは送らない）
        if (!srvqSay(which, conn)) return;  // サーバーの預かり（srvq を言わないサーバーへは送らない）
        // 言い直した＝サーバーは新しい番で始めの行から送り直す（パネルは始めを待つ）。選び直し（convWatch）ではパネルはもう空
        if (fresh || convSaid != convOpen) convBoard.watch(convOpen ? convWant : null);
        // 言った中身（sessions の on／off）・どの道・どの接続・新しい接続か
        android.util.Log.i("remote", "会話の板: sessions " + (convOpen ? "on" : "off") + "・watch " + (convOpen && convWant != null ? "あり" : "-")
                + " を言った（open=" + convOpen + "・道 " + which + "・接続 " + conn + (fresh ? "・つながった直後" : convRetryNow ? "・頼み直し" : "") + "）");
        convFrom = which;
        convConn = conn;
        convSaid = convOpen;
        convSaidAt = nowU;
        convDirty = false;
        convRetryNow = false;
        convTryFailAt = 0;
        sugvSay(which, conn);   // 入力欄の上の候補（言えなくても会話の流れは止めない・次の見回りで言い直す）
        postConv();
    }

    /**
     * サーバーが sug を言う（caps）なら、「入力欄が見えている（パネルを開いている間だけ）」を接続ごとの最初の 1 回と、値が替わった時に言う（sugv 1|0）。
     * 言えなければ false（次の見回りで言い直す）。言う必要が無ければ true。サーバーが言わない（caps に sug が無い）時は何も送らない。
     */
    private boolean sugvSay(int which, int conn) {
        int want = io.github.kobaaiapps.waai.core.Sug.viewWant(sugvWant, convOpen, out.canSugWhy());   // 訳の行も読めるサーバーへは 2
        if (!io.github.kobaaiapps.waai.core.Sug.viewDue(out.canSug(), sugvWhich, sugvConn, sugvSaid, which, conn, want)) return true;
        if (out.conv(io.github.kobaaiapps.waai.core.Sug.viewLine(want)) != Out.Res.OK) return false;
        sugvWhich = which;
        sugvConn = conn;
        sugvSaid = want;
        return true;
    }

    /** 画面が「入力欄が見えている」（前に出ていて・会話のパネルが開いていて・欄が出ている）かを伝える。替わった時だけすぐ言い直す。 */
    void sugView(boolean visible) {
        if (sugvWant == visible) return;
        sugvWant = visible;
        convStep();
    }

    /** サーバーが入力欄の上の候補を出す（caps に sug・この接続）。 */
    boolean sugOk() {
        return out.canSug();
    }

    /** その会話の今の候補（無ければ空・サーバーが sug を言わない接続では空）。 */
    java.util.List<String> sugItems(String lid) {
        return out.canSug() ? sugStore.items(lid) : java.util.Collections.<String>emptyList();
    }

    /** その会話の今の「候補が出ない訳」の語（無ければ null・サーバーが sugw を言わない接続では null）。 */
    String sugWhy(String lid) {
        return out.canSugWhy() ? sugStore.why(lid) : null;
    }

    /** その会話の今の候補が AI の候補か（枠＋小さく「AI」で出す）。 */
    boolean sugAi(String lid) {
        return out.canSug() && sugStore.ai(lid);
    }

    /** その会話の候補を消す（選んで欄へ入れた後は消さない＝欄が空に戻れば出る・送信は convSay が消す）。消えたか。 */
    boolean sugDismiss(String lid) {
        return sugStore.dismiss(lid);
    }

    /** 流れの中の一番新しいユーザーの発言の番を見る（新しい発言＝候補を消す）。消えたか。 */
    boolean sugUserSeen(String lid, long userSeq) {
        return sugStore.userSeen(lid, userSeq);
    }

    /**
     * パネルを開いていて、サーバーが smeta を言い（caps）、この接続へまだ言っていなければ smeta 1 を言う（接続ごとに 1 回）。
     * 言えなければ false（次の見回りで頼み直す）。言う必要が無ければ true。
     */
    private boolean smetaSay(int which, int conn) {
        if (!convOpen || !out.canSmeta() || smetaWhich == which && smetaConn == conn) return true;
        long now = SystemClock.uptimeMillis();
        if (!io.github.kobaaiapps.waai.core.ConvSay.gapOk(now, convTryFailAt)) return false;   // 言えなかった後は間をあける
        if (out.conv("smeta 1") != Out.Res.OK) {
            convWhyLast = "send";
            convTryFailAt = now;
            return false;
        }
        smetaWhich = which;
        smetaConn = conn;
        return true;
    }

    /**
     * パネルを開いていて、サーバーが proj を言い（caps）、この接続へまだ言っていなければ proj 1 を言う（接続ごとに 1 回）。
     * サーバーは全部（projs begin〜end）を送り、一覧に入れた会話を件数・日数の外で足す（一覧は 64 本を越えうる＝Conv.MAX_LIST_PROJ）。
     * 言えなければ false（次の見回りで頼み直す）。言う必要が無ければ true。
     */
    private boolean projSay(int which, int conn) {
        if (!convOpen || !out.canProj() || projWhich == which && projConn == conn) return true;
        long now = SystemClock.uptimeMillis();
        if (!io.github.kobaaiapps.waai.core.ConvSay.gapOk(now, convTryFailAt)) return false;
        if (out.conv(io.github.kobaaiapps.waai.core.Proj.CMD_ON) != Out.Res.OK) {
            convWhyLast = "send";
            convTryFailAt = now;
            return false;
        }
        projWhich = which;
        projConn = conn;
        return true;
    }

    /** プロジェクトの持ち物と、言った覚えを捨てる（新しい接続・別の PC・つなげない時）。 */
    private void projClear() {
        projState.clear();
        projCmds.clear();
        projWhich = projConn = -1;
        archState.clear();   // アーカイブも同じ（サーバーが全部を送り直す・arch 1 も言い直す）
        archWhich = archConn = -1;
    }

    /**
     * パネルを開いていて、サーバーが arch を言い（caps）、この接続へまだ言っていなければ arch 1 を言う（接続ごとに 1 回）。
     * サーバーは全部（archs begin〜end）を送る。言えなければ false（次の見回りで頼み直す）。言う必要が無ければ true。
     */
    private boolean archSay(int which, int conn) {
        if (!convOpen || !out.canArch() || archWhich == which && archConn == conn) return true;
        long now = SystemClock.uptimeMillis();
        if (!io.github.kobaaiapps.waai.core.ConvSay.gapOk(now, convTryFailAt)) return false;
        if (out.conv(io.github.kobaaiapps.waai.core.Arch.CMD_ON) != Out.Res.OK) {
            convWhyLast = "send";
            convTryFailAt = now;
            return false;
        }
        archWhich = which;
        archConn = conn;
        return true;
    }

    /** アーカイブの行を当てはめる（主のスレッド）。版が飛んだら arch 1 を言い直して全部を取り直す。 */
    private void archApply(io.github.kobaaiapps.waai.core.Arch.Ev ev) {
        io.github.kobaaiapps.waai.core.Arch.Res r = archState.apply(ev);
        if (r == io.github.kobaaiapps.waai.core.Arch.Res.RESYNC) {
            android.util.Log.i("remote", "会話の板: アーカイブの版が飛んだ＝取り直す（持っている版 " + archState.ver() + "）");
            if (out.conv(io.github.kobaaiapps.waai.core.Arch.CMD_ON) != Out.Res.OK) archState.giveUpGet();   // 言えなければ、次の版つきの行でまた取り直す
        }
        if (r != io.github.kobaaiapps.waai.core.Arch.Res.NONE || ev.kind == io.github.kobaaiapps.waai.core.Arch.Ev.END) postConv();
    }

    /** サーバーが会話のアーカイブを出す（caps に arch）。 */
    boolean archOk() {
        return out.canArch();
    }

    /** 一覧が描く間に変わらない写し（サーバーが arch を言わない間は can が偽＝何も隠さない）。 */
    io.github.kobaaiapps.waai.core.Arch.Snap archSnap() {
        return archState.snap(out.canArch());
    }

    /** 描き直しの印。 */
    int archRev() {
        return archState.rev();
    }

    private String archSend(String line) {
        if (line == null) return io.github.kobaaiapps.waai.core.Arch.wordText("bad", null);   // 形の外＝送らない
        if (!out.canArch()) return io.github.kobaaiapps.waai.core.Arch.WHY_OLD();
        return out.conv(line) == Out.Res.OK ? null : io.github.kobaaiapps.waai.core.Proj.DOWN();
    }

    /** 会話をアーカイブする。送れなければ訳・送れたら null。 */
    String archArchive(String lid) {
        return archSend(projCmds.archive(lid));
    }

    /** アーカイブから戻す（元のプロジェクトがあればそこへ）。 */
    String archUnarchive(String lid) {
        return archSend(projCmds.unarchive(lid));
    }

    /** 元のプロジェクト名でまとめて戻す（name が null＝元のプロジェクトが無い会話を未分類へ）。 */
    String archUnarchiveProject(String name) {
        return archSend(projCmds.unarchiveProject(name));
    }

    /** プロジェクトを削除して会話をアーカイブする（ver＝件数を確かめた時のプロジェクトの版＝違えばサーバーが stale で断る）。 */
    String archDeleteAll(String projId, long ver) {
        if (ver < 0) return io.github.kobaaiapps.waai.core.Arch.NOT_READY();
        return archSend(projCmds.deleteAll(projId, ver));
    }

    /** サーバーの行を当てはめる（主のスレッド）。版が飛んだら全部を取り直す。命令の訳は短い言葉にして画面へ（成功は黙る）・new が same なら、その番号へ入れ直す。 */
    private void projApply(io.github.kobaaiapps.waai.core.Proj.Ev ev, int which) {
        if (ev.kind == io.github.kobaaiapps.waai.core.Proj.Ev.DONE) {
            io.github.kobaaiapps.waai.core.Proj.Answer a = projCmds.answer(ev);
            if (a == null) return;   // 頼んでいない番号
            android.util.Log.i("remote", "会話の板: プロジェクトの訳 " + a.cmd.verb + " → " + a.word);
            if ("delall".equals(a.cmd.verb) && "stale".equals(a.word) && uiCb != null) {   // 確かめた後にプロジェクトが変わった＝画面が件数を出し直して聞き直す
                uiCb.archStale(a.cmd.id);
                return;
            }
            if (a.follow != null && out.conv(a.follow) != Out.Res.OK && uiCb != null) uiCb.projNote(io.github.kobaaiapps.waai.core.Proj.DOWN());
            else if (a.text != null && uiCb != null) uiCb.projNote(a.text);   // 並べ替えが stale・bad の時は、読み直し（follow）を送ったうえで知らせる
            return;
        }
        io.github.kobaaiapps.waai.core.Proj.Res r = projState.apply(ev);
        if (r == io.github.kobaaiapps.waai.core.Proj.Res.RESYNC) {
            android.util.Log.i("remote", "会話の板: プロジェクトの版が飛んだ＝取り直す（持っている版 " + projState.ver() + "）");
            if (out.conv(io.github.kobaaiapps.waai.core.Proj.CMD_GET) != Out.Res.OK) projState.giveUpGet();   // 言えなければ、次の版つきの行でまた取り直す
        }
        if (r != io.github.kobaaiapps.waai.core.Proj.Res.NONE || ev.kind == io.github.kobaaiapps.waai.core.Proj.Ev.END) postConv();
    }

    /** サーバーが手で分けるプロジェクトを出す（caps に proj）。 */
    boolean projOk() {
        return out.canProj();
    }

    /** サーバーがプロジェクトの群の手での並べ替えを受ける（caps に projo）。 */
    boolean projoOk() {
        return out.canProjo();
    }

    /** サーバーがピン留めの群（proj <n> pin|unpin <lid>）を受ける（caps に projpin）。 */
    boolean projPinOk() {
        return out.canProjPin();
    }

    /**
     * 群の全部の順を送る（今の写しの版つき・id の集まりは今のプロジェクトの集まりと同じでなければ送らない）。
     * 送れなければ訳・送れたら null。stale・bad の時はサーバーの訳（projd）で読み直す。
     */
    String projOrder(java.util.List<String> ids) {
        io.github.kobaaiapps.waai.core.Proj.Snap s = projState.snap(out.canProj());
        if (!out.canProj()) return io.github.kobaaiapps.waai.core.Proj.OLD_SERVER();
        if (!out.canProjo()) return io.github.kobaaiapps.waai.core.Proj.ORDER_OLD();
        java.util.List<String> sendIds = ids;
        if (ids != null && s.project(io.github.kobaaiapps.waai.core.Proj.PIN_ID) != null && !ids.contains(io.github.kobaaiapps.waai.core.Proj.PIN_ID)) {
            sendIds = new java.util.ArrayList<>(ids.size() + 1);
            sendIds.add(io.github.kobaaiapps.waai.core.Proj.PIN_ID);
            sendIds.addAll(ids);
        }
        if (!s.ready || s.ver < 0 || sendIds == null || sendIds.size() != s.projects.size()) return io.github.kobaaiapps.waai.core.Proj.wordText("bad", "order");
        java.util.Set<String> have = new java.util.HashSet<>();
        for (io.github.kobaaiapps.waai.core.Proj.Project p : s.projects) have.add(p.id);
        if (!have.equals(new java.util.HashSet<>(sendIds))) return io.github.kobaaiapps.waai.core.Proj.wordText("bad", "order");
        String line = projCmds.order(s.ver, sendIds);
        if (line == null) return io.github.kobaaiapps.waai.core.Proj.wordText("bad", "order");
        return out.conv(line) == Out.Res.OK ? null : io.github.kobaaiapps.waai.core.Proj.DOWN();
    }

    /** 一覧が群を作る間に変わらない写し。 */
    io.github.kobaaiapps.waai.core.Proj.Snap projSnap() {
        return projState.snap(out.canProj());
    }

    /** 一覧の描き直しの印。 */
    int projRev() {
        return projState.rev();
    }

    /** 命令を送る（送れなければ訳を返す・送れたら null）。 */
    private String projSend(String line) {
        if (line == null) return io.github.kobaaiapps.waai.core.Proj.wordText("bad");   // 形の外（名前の字・番号）＝送らない
        if (!out.canProj()) return io.github.kobaaiapps.waai.core.Proj.OLD_SERVER();
        return out.conv(line) == Out.Res.OK ? null : io.github.kobaaiapps.waai.core.Proj.DOWN();
    }

    /** 新しいプロジェクト（lid があれば、作ってそのまま入れる）。送れなければ訳。名前の字は画面側で確かめ済み（ここでも形は確かめる）。 */
    String projCreate(String name, String lid) {
        return projSend(projCmds.create(name, lid));
    }

    String projRename(String id, String name) {
        return projSend(projCmds.rename(id, name));
    }

    /** verb は up・down・del。 */
    String projById(String verb, String id) {
        return projSend(projCmds.byId(verb, id));
    }

    /** 会話をプロジェクトへ入れる・移す（id が null＝未分類へ戻す）。 */
    String projMove(String lid, String id) {
        return projSend(projCmds.move(lid, id));
    }

    /** 会話をピン留めする（on）・外す（元のプロジェクトへ戻す）。送れなければ訳・送れたら null。 */
    String projPin(String lid, boolean on) {
        String line = projCmds.pin(lid, on);
        if (line == null) return io.github.kobaaiapps.waai.core.Proj.wordText("bad", on ? "pin" : "unpin");
        if (!out.canProjPin()) return io.github.kobaaiapps.waai.core.Proj.OLD_SERVER();
        return out.conv(line) == Out.Res.OK ? null : io.github.kobaaiapps.waai.core.Proj.DOWN();
    }

    /**
     * パネルを開いていて、サーバーが clicap を言い（caps）、この接続へまだ言っていなければ clicap 1 を言う（接続ごとに 1 回）。
     * サーバーは cli kinds の行の直後に、種類ごとの「cap <種類> <鍵>=<値> …」を送る（cliacp 1 より先に言う＝その応答に付く）。
     * 言えなければ false（次の見回りで頼み直す）。言う必要が無ければ true。
     */
    private boolean cliCapSay(int which, int conn) {
        if (!convOpen || !out.canCliCap() || cliCapWhich == which && cliCapConn == conn) return true;
        long now = SystemClock.uptimeMillis();
        if (!io.github.kobaaiapps.waai.core.ConvSay.gapOk(now, convTryFailAt)) return false;
        if (out.conv(io.github.kobaaiapps.waai.core.Caps.CMD_ON) != Out.Res.OK) {
            convWhyLast = "send";
            convTryFailAt = now;
            return false;
        }
        cliCapWhich = which;
        cliCapConn = conn;
        return true;
    }

    /**
     * パネルを開いていて、サーバーが objfile を言い（caps）、この接続へまだ言っていなければ objfile 1 を言う（接続ごとに 1 回）。
     * 言えなければ false（次の見回りで頼み直す）。言う必要が無ければ true。
     */
    private boolean objFileSay(int which, int conn) {
        if (!convOpen || !out.canObjFile() || objFileWhich == which && objFileConn == conn) return true;
        long now = SystemClock.uptimeMillis();
        if (!io.github.kobaaiapps.waai.core.ConvSay.gapOk(now, convTryFailAt)) return false;
        if (out.conv(io.github.kobaaiapps.waai.core.Objs.CMD_FILE_ON) != Out.Res.OK) {
            convWhyLast = "send";
            convTryFailAt = now;
            return false;
        }
        objFileWhich = which;
        objFileConn = conn;
        return true;
    }

    /** プレビュー: {@link #objFileSay} と同じ形で、サーバーが preview を言う接続へ preview 1 を接続ごとに 1 回言う（言っていない接続には HTML が種類 h で来る）。 */
    private boolean previewSay(int which, int conn) {
        if (!convOpen || !out.canPreview() || previewWhich == which && previewConn == conn) return true;
        long now = SystemClock.uptimeMillis();
        if (!io.github.kobaaiapps.waai.core.ConvSay.gapOk(now, convTryFailAt)) return false;
        if (out.conv(io.github.kobaaiapps.waai.core.Objs.CMD_PREVIEW_ON) != Out.Res.OK) {
            convWhyLast = "send";
            convTryFailAt = now;
            return false;
        }
        previewWhich = which;
        previewConn = conn;
        return true;
    }

    /**
     * パネルを開いていて、サーバーが cliacp を言い（caps）、この接続へまだ言っていなければ cliacp 1 を言う（接続ごとに 1 回）。
     * サーバーは cli kinds の行（表の種類の名前と色）を返し、その接続の一覧・cli dirs に表の種類（Gemini CLI 等）も入れる。
     * 言えなければ false（次の見回りで頼み直す）。言う必要が無ければ true。
     */
    private boolean cliAcpSay(int which, int conn) {
        if (!convOpen || !out.canCliAcp() || cliAcpWhich == which && cliAcpConn == conn) return true;
        long now = SystemClock.uptimeMillis();
        if (!io.github.kobaaiapps.waai.core.ConvSay.gapOk(now, convTryFailAt)) return false;
        if (out.conv("cliacp 1") != Out.Res.OK) {
            convWhyLast = "send";
            convTryFailAt = now;
            return false;
        }
        cliAcpWhich = which;
        cliAcpConn = conn;
        return true;
    }

    /**
     * パネルを開いていて、サーバーが side を言い（caps）、この接続へまだ言っていなければ side 1 を言う（接続ごとに 1 回）。
     * サーバーは言った接続へ、見ている会話の今の分（ctx・todo・直近の term）を番 0 から送り直す＝前に受けた物は捨てる。
     * 言えなければ false（次の見回りで頼み直す）。言う必要が無ければ true。
     */
    private boolean sideSay(int which, int conn) {
        if (!convOpen || !out.canSide() || sideWhich == which && sideConn == conn) return true;
        long now = SystemClock.uptimeMillis();
        if (!io.github.kobaaiapps.waai.core.ConvSay.gapOk(now, convTryFailAt)) return false;
        sideStore.clear();
        if (out.conv(out.canCtxu() ? io.github.kobaaiapps.waai.core.Side.CMD_WIDE : io.github.kobaaiapps.waai.core.Side.CMD_ON) != Out.Res.OK) {   // ctxu を言うサーバーには広い形（side 2）・古いサーバーは今のまま
            convWhyLast = "send";
            convTryFailAt = now;
            return false;
        }
        sideWhich = which;
        sideConn = conn;
        return true;
    }

    /**
     * サーバーの預かり: パネルを開いていて、サーバーが srvq を言い（caps）、この接続へまだ言っていなければ srvq 1 を言う（接続ごとに 1 回）。
     * サーバーは言った接続へ今の預かりの全部（q・qn）を送り直す＝前に受けた物は捨てる。言えなければ false（次の見回りで頼み直す）。
     */
    private boolean srvqSay(int which, int conn) {
        if (!convOpen || !out.canSrvQ() || srvqWhich == which && srvqConn == conn) return true;
        long now = SystemClock.uptimeMillis();
        if (!io.github.kobaaiapps.waai.core.ConvSay.gapOk(now, convTryFailAt)) return false;
        srvqStore.clear();
        srvqAsked.clear();
        if (out.conv(io.github.kobaaiapps.waai.core.SrvQ.CMD_ON) != Out.Res.OK) {
            convWhyLast = "send";
            convTryFailAt = now;
            return false;
        }
        srvqWhich = which;
        srvqConn = conn;
        return true;
    }

    /** サーバーの預かり: 作業中の会話へ送った文をサーバーが預かる（サーバーが srvq を言い、この接続で srvq 1 を言えた）。言えない間はスマホが預かる（今まで通り）。 */
    boolean srvQOk() {
        return out.canSrvQ() && srvqWhich >= 0 && srvqWhich == convFrom && srvqConn == convConn;
    }

    /** サーバーの預かりの今（全部の会話・どの端末が預けた物も）。主のスレッドだけで触る。 */
    io.github.kobaaiapps.waai.core.SrvQ.Store srvqStore() {
        return srvqStore;
    }

    /** サーバーの預かり: 取り消す・今すぐ割り込む・止めた会話を戻す（kind＝SrvQ.ASK_DEL・ASK_NOW・ASK_GO）を頼む。頼めたか（訳は UiCb.srvqDid）。 */
    boolean srvqAsk(String id, String kind) {
        String line = io.github.kobaaiapps.waai.core.SrvQ.ask(kind, id);
        if (line == null || !srvQOk() || out.conv(line) != Out.Res.OK) return false;
        srvqAsked.put(id, kind);
        return true;
    }

    /** 預かっている文を送るために、PC で開いている画面を閉じてもらう（clidlg <lid> close・訳は cli did <lid> dlg <語>）。頼めたか。 */
    boolean cliDlgClose(String lid) {
        String line = Conv.cliDlgLine(lid);
        return line != null && out.canCliDlg() && out.conv(line) == Out.Res.OK;
    }

    /** 「閉じて送る」を出してよい（サーバーが clidlg を言う）。 */
    boolean cliDlgOk() {
        return out.canCliDlg();
    }

    /** 見ている会話の前の方を読める（今の道のサーバーが cmore を言った・パネルがこの接続の物）。 */
    boolean moreOk() {
        return out.canMore() && convBoard.gen >= 0 && convFrom >= 0;
    }

    /**
     * 「もっと前を読む」＝今の一番古い塊より前を Conv.MORE_ASK まで頼む（返事は cbo…・cme）。
     * 頼めた・頼む物が無い（始めまで持っている・返事待ち）時は何もしない。送れなければパネルに訳を残す（send）。
     */
    void convMore() {
        long now = SystemClock.uptimeMillis();
        long seq = convBoard.moreSeq(now);
        if (seq == Long.MIN_VALUE || !moreOk()) {
            postConv();
            return;
        }
        if (out.conv("cmore " + convBoard.lid + " " + convBoard.gen + " " + seq + " " + Conv.MORE_ASK) != Out.Res.OK) convBoard.moreFail("send");
        else convBoard.moreSent(seq, now);
        postConv();
    }

    /** 一番下を追い始めた＝前の方を読んで増えた塊を戻す（減らした時は描き直す）。 */
    void convShrink() {
        if (convBoard.shrink()) postConv();
    }

    /** 会話のサイドバーを出せる（サーバーが side を言い、この接続で side 1 を言えた）。 */
    boolean sideOk() {
        return out.canSide() && sideWhich >= 0 && sideWhich == convFrom && sideConn == convConn;
    }

    /** 見ている会話のサイドバーの物（サーバーの ctx・todo・term）。 */
    io.github.kobaaiapps.waai.core.Side.Store sideStore() {
        return sideStore;
    }

    /**
     * パネルを開いていて、サーバーが cliallsel を言い（caps）、この接続へまだ言っていない（または ⚙ の選びが替わった）なら
     * cliall <日数> を言う（接続ごと・つなぎ直したら言い直す）。言えなければ false（次の見回りで頼み直す）。言う必要が無ければ true。
     */
    private boolean cliAllSay(int which, int conn) {
        if (!convOpen || !out.canCliAllSel()) return true;
        int idx = io.github.kobaaiapps.waai.core.CliAll.clamp(ui.getInt("cliAllIdx", io.github.kobaaiapps.waai.core.CliAll.DEFAULT));
        if (!io.github.kobaaiapps.waai.core.CliAll.needs(which, conn, cliAllWhich, cliAllConn, idx, cliAllIdx)) return true;
        long now = SystemClock.uptimeMillis();
        if (!io.github.kobaaiapps.waai.core.ConvSay.gapOk(now, convTryFailAt)) return false;   // 言えなかった後は間をあける
        if (out.conv(io.github.kobaaiapps.waai.core.CliAll.line(idx)) != Out.Res.OK) {
            convWhyLast = "send";
            convTryFailAt = now;
            return false;
        }
        cliAllWhich = which;
        cliAllConn = conn;
        cliAllIdx = idx;
        return true;
    }

    /**
     * パネルを開いていて、サーバーが clisay を言い（caps）、この接続へまだ言っていなければ clisay 1 を言う（接続ごと・つなぎ直したら言い直す）。
     * サーバーは返事 ok のあと、その接続の一覧を印 b つき（裏の会話で今送れる CLI の会話）で送り直す。言えなければ false（次の見回りで頼み直す）。
     */
    private boolean cliSaySay(int which, int conn) {
        if (!convOpen || !out.canCliSay() || cliSayWhich == which && cliSayConn == conn) return true;
        long now = SystemClock.uptimeMillis();
        if (!io.github.kobaaiapps.waai.core.ConvSay.gapOk(now, convTryFailAt)) return false;
        if (out.conv("clisay 1") != Out.Res.OK) {
            convWhyLast = "send";
            convTryFailAt = now;
            return false;
        }
        cliSayWhich = which;
        cliSayConn = conn;
        return true;
    }

    /**
     * パネルを開いていて、サーバーが clidlg を言い（caps・clisay と一緒）、この接続へまだ言っていなければ clidlg 1 を言う（接続ごと・つなぎ直したら言い直す）。
     * 言った接続にだけ、サーバーは新しい訳の語（dialog・pcwait・dlgclosed・rwhy の nodir・running 等）を返す（言わない接続へは今までの語に写して返す）。
     * 言えなければ false（次の見回りで頼み直す）。言う必要が無ければ true。
     */
    private boolean cliDlgSay(int which, int conn) {
        if (!convOpen || !out.canCliDlg() || cliDlgWhich == which && cliDlgConn == conn) return true;
        long now = SystemClock.uptimeMillis();
        if (!io.github.kobaaiapps.waai.core.ConvSay.gapOk(now, convTryFailAt)) return false;
        if (out.conv(io.github.kobaaiapps.waai.core.Conv.CLIDLG_ON) != Out.Res.OK) {
            convWhyLast = "send";
            convTryFailAt = now;
            return false;
        }
        cliDlgWhich = which;
        cliDlgConn = conn;
        return true;
    }

    /**
     * パネルを開いていて、サーバーが caps に cbq・presence・alias・keepalive を言う物ごとに、この接続へまだ言っていなければ「cbq 1」「presence 1」「alias 1」「keepalive 1」を
     * 1 行ずつ言う（接続ごと・つなぎ直したら言い直す＝サーバーは今の全部を送り直す・言わない接続へは新しい行は来ない）。言えなければ false（次の見回りで頼み直す）。
     */
    private boolean declSay(int which, int conn) {
        if (!convOpen) return true;
        String[] cmd = {"cbq 1", io.github.kobaaiapps.waai.core.Presence.CMD_ON, io.github.kobaaiapps.waai.core.Alias.CMD_ON, io.github.kobaaiapps.waai.core.KeepAlive.CMD_ON};
        boolean[] can = {out.canCbq(), out.canPresence(), out.canAlias(), out.canKeepAlive()};
        for (int i = 0; i < cmd.length; i++) {
            if (!can[i] || declWhich[i] == which && declConn[i] == conn) continue;
            long now = SystemClock.uptimeMillis();
            if (!io.github.kobaaiapps.waai.core.ConvSay.gapOk(now, convTryFailAt)) return false;
            if (out.conv(cmd[i]) != Out.Res.OK) {
                convWhyLast = "send";
                convTryFailAt = now;
                return false;
            }
            declWhich[i] = which;
            declConn[i] = conn;
        }
        return true;
    }

    // サーバーへ sessions・watch を言った時刻（uptime）・頼み直した時刻・頼み直すまでの間
    private long convSaidAt, convRetryAt;
    private int convRetries;
    private boolean convRetryNow;   // 一覧が来ない＝次の見回りで今の接続へ頼み直す（言えるまで）
    private long convTryFailAt;     // 前に言えなかった時刻（0＝無し）＝見回りごとに送り直さない

    private void postConv() {
        h.post(new Runnable() {
            public void run() {
                if (uiCb != null) uiCb.conv();
            }
        });
    }

    /** 並びが来た・毎秒: サーバーへ「済み」「戻す」を言う・届いていなければ言い直す（並びを受けてから・サーバーが seen を言う時だけ）。 */
    void retellDone() {
        Out o = out();
        if (!replyKnown || o == null || !o.canSeen()) return;
        java.util.Map<Long, Integer> order = new java.util.HashMap<>();
        for (long i : replyOrder) {
            Reply r = replyMap.get(i);
            order.put(i, r == null ? 0 : r.sig());
        }
        for (long[] d : doneReplies.due(order, SystemClock.elapsedRealtime())) o.seen(d[0], d[1] == 1);
    }

    // ---- 選択肢の答え待ちの状態は画面でなくここが持つ（回って画面が作り直されても答えを受け取り、隠したカードを出し直さない）。主のスレッドだけが触る

    private long sentChoice = -1, closedChoice = -1;
    private int sentN = -1;
    private long lateId = -1;     // 画面が無い間に来た答え（1 つだけ・新しい物で置き換える）
    private int lateN = -1;
    private String lateCode;

    long sentChoice() {
        return sentChoice;
    }

    int sentN() {
        return sentN;
    }

    long closedChoice() {
        return closedChoice;
    }

    void setSentChoice(long id, int n) {
        sentChoice = id;
        sentN = n;
        sentAt = id == -1 ? -1 : android.os.SystemClock.elapsedRealtime();
    }

    private long sentAt = -1;   // カードを送った時刻（向きを留めるのは Turn.ANSWER_WAIT_MS まで＝答えが届かなくても 30 分留まらない）

    /** 送ったカードの答えを待っている（送ってから Turn.ANSWER_WAIT_MS の間だけ）。 */
    boolean answerWaiting() {
        return sentChoice != -1 && io.github.kobaaiapps.waai.core.Turn.answerWait(sentAt, android.os.SystemClock.elapsedRealtime());
    }

    void setClosedChoice(long id) {
        closedChoice = id;
    }

    /** 答えを画面へ。画面が回っていて無ければ（uiCb が null）覚えておき、setUi で届ける。 */
    private void deliverAnswer(long id, int n, String code) {
        if (uiCb != null) {
            uiCb.answer(id, n, code);
        } else if (id == sentChoice && n == sentN) {   // 待っていた答えだけ覚える
            lateId = id;
            lateN = n;
            lateCode = code;
        }
    }

    Out out() {
        return out;
    }

    BtHid bt() {
        return bt;
    }

    void touched() {
        lastTouch = SystemClock.elapsedRealtime();
    }

    /** 画面が前に出た・離れた（離れた時は全部離し、TCP を止める＝裏で取り合わない）。 */
    void setFront(boolean f) {
        boolean was = front;
        front = f;
        NoteService.front(f);   // 画面が前の間は、開いている会話の通知だけ出さない（監視の接続は止めない）
        if (f && !was) {   // 裏の 1 秒刻みの見回りを待たずに 1/4 秒刻みへ戻す
            holdSince = 0;   // 前へ戻った＝持つ間を数え直す
            btParked = false;   // 止めていた Bluetooth を戻す（下の applyPrefs が立て直す）
            btIdle.reset();
            padSkip.forget();   // 前に出た＝打ちかけで自動の切り替えを控えたら、もう一度知らせる
            h.removeCallbacks(tick);
            h.post(tick);
            // rest を送って止める前（REST_MS の内）に戻った＝同じ接続のまま＝休みを解く
            h.removeCallbacks(restOff);   // 止める予約は1つだけ
            h.removeCallbacks(stopLater);   // 最後の確認: 戻った＝サービスを止める予約も消す
            restUntil = 0;
            Link al = activeLink();
            if (al != null && al != sideLink && al.state() == Link.State.UP && al.matesOk()) al.send("rest 0");
            scheduleFallback();
        }
        if (!f) {
            cancelFallback();
            out.releaseAll();
            // 裏へ回る＝別のスマホに「つながっていません」を出させない。サーバーが mates を言う時は「rest 1」を送り、
            // 送る間（REST_MS）だけ止めるのを遅らせる（サービスを止めるのも maybeStop が待つ・届かなくても知らせが出るだけ＝害はない）。
            // 戻ってくれば止めない。Bluetooth の自前の道（sideLink）は対象外＝そのスマホが裏へ回ると別のスマホには 12 秒後に出る
            Link al = activeLink();
            if (was && al != null && al != sideLink && al.state() == Link.State.UP && al.matesOk() && al.send("rest 1")) {
                restUntil = SystemClock.uptimeMillis() + REST_MS;
                h.removeCallbacks(restOff);
                h.postDelayed(restOff, REST_MS);
                return;
            }
            setFrontOff();
            return;
        }
        bt.setFront(f);
        applyPrefs();
        applyLinks();
        audioStep();   // 前から外れた＝音を止めて放す（戻ったら次の接続で言い直す）
        notifyUi();
    }

    static final long REST_MS = 300;
    private volatile long restUntil;   // rest 1 を送り終えるまで（uptime・この時刻まではサービスも止めない）

    private final Runnable restOff = new Runnable() {
        public void run() {
            if (!front) setFrontOff();
        }
    };

    /** 前から外れた時の後始末（道を止める・Bluetooth・音）。 */
    private void setFrontOff() {
        usbLink.stop();
        wifiLink.stop();
        stopSide();
        boolean f = front;
        bt.setFront(f);
        applyPrefs();
        applyLinks();
        audioStep();   // 前から外れた＝音を止めて放す（戻ったら次の接続で言い直す）
        notifyUi();
    }

    // ---- 起動後 3 秒未接続時に登録順で生きている他 PC へ自動切替（戻すボタン付き）

    static final long FALLBACK_MS = 3000, FALLBACK_MANUAL_MS = 60_000;
    private volatile int fallbackGen;
    private Runnable fallbackRun;

    private static final class FallbackCand {
        final String id;
        final String[] ips;
        final int port;
        volatile boolean ok;

        FallbackCand(String id, String[] ips, int port) {
            this.id = id;
            this.ips = ips;
            this.port = port;
        }
    }

    private void cancelFallback() {
        fallbackGen++;
        if (fallbackRun != null) {
            h.removeCallbacks(fallbackRun);
            fallbackRun = null;
        }
    }

    private boolean hasOtherRegisteredPc() {
        PcStore.Pc cur = curPc;
        if (cur != null && mainPc().has()) return true;
        for (PcStore.Pc pc : pcList()) {
            if (cur == null || !cur.id.equals(pc.id)) return true;
        }
        return false;
    }

    private boolean fallbackAllowed() {
        Router.Mode m = mode();
        return (m == Router.Mode.AUTO || m == Router.Mode.WIFI) && usbNote() == null;
    }

    private void scheduleFallback() {
        cancelFallback();
        if (!front || routeUp() || !ui.getBoolean("pcFallback", true) || !fallbackAllowed()
                || SystemClock.elapsedRealtime() - manualAt < FALLBACK_MANUAL_MS) return;
        if (!hasOtherRegisteredPc()) return;
        final int gen = ++fallbackGen;
        Runnable r = new Runnable() {
            public void run() {
                runFallback(gen);
            }
        };
        fallbackRun = r;
        h.postDelayed(r, FALLBACK_MS);
    }

    private static String[] fallbackIps(java.util.List<Addrs.Cand> told, String pcIp) {
        java.util.LinkedHashSet<String> set = new java.util.LinkedHashSet<>();
        if (told != null) {
            for (Addrs.Cand c : told) {
                if (c != null && c.ip != null && !c.ip.isEmpty() && Proto.validIp(c.ip)) set.add(c.ip);
            }
        }
        if (pcIp != null && !pcIp.isEmpty() && Proto.validIp(pcIp)) set.add(pcIp);
        return set.toArray(new String[0]);
    }

    private final PadDraft.Skipped padSkip = new PadDraft.Skipped();

    /** 画面が忙しい間は自動で切り替えない。帯の欄の字だけが訳なら 1 度だけ知らせ、空になったら試し直す（padCleared）。 */
    private boolean fallbackBlocked(Ui u) {
        if (u == null || !u.busy()) return false;
        if (u.padOnly() && padSkip.skip()) u.padKept();
        return true;
    }

    /** 画面から: 帯の欄が空になった。 */
    void padCleared() {
        if (padSkip.cleared()) scheduleFallback();
    }

    private void runFallback(final int gen) {
        Ui u = uiCb;
        if (gen != fallbackGen || !front || routeUp() || !ui.getBoolean("pcFallback", true) || !fallbackAllowed()
                || SystemClock.elapsedRealtime() - manualAt < FALLBACK_MANUAL_MS
                || fallbackBlocked(u)) return;
        PcStore.Pc curSnap = curPc;
        final String origId = curSnap == null ? PcStore.MAIN : curSnap.id;
        final java.util.List<FallbackCand> cands = new java.util.ArrayList<>();
        if (curSnap != null) {
            PcStore.Main m = mainPc();
            if (m.has()) {
                int mp = pair.getInt("port", 18777);
                if (!Proto.validPort(mp)) mp = 18777;
                String[] ips = fallbackIps(PcStore.told(m), m.pc);
                if (ips.length > 0) cands.add(new FallbackCand(PcStore.MAIN, ips, mp));
            }
        }
        for (PcStore.Pc pc : pcList()) {
            if (curSnap != null && curSnap.id.equals(pc.id)) continue;
            String[] ips = fallbackIps(PcStore.told(pc), pc.pc);
            int pp = Proto.validPort(pc.port) ? pc.port : 18777;
            if (ips.length > 0) cands.add(new FallbackCand(pc.id, ips, pp));
        }
        if (cands.isEmpty()) return;
        {   // 見つかった物の中から選ぶ順＝台のボタンの並び（一番上が先）
            java.util.List<String> cid = new java.util.ArrayList<>();
            for (FallbackCand fc : cands) cid.add(fc.id);
            java.util.List<String> by = PcStore.sortBy(cid, pcOrder());
            java.util.List<FallbackCand> sorted = new java.util.ArrayList<>();
            for (String s : by) for (FallbackCand fc : cands) if (fc.id.equals(s)) sorted.add(fc);
            cands.clear();
            cands.addAll(sorted);
        }
        int total = 0;
        for (FallbackCand fc : cands) total += fc.ips.length;
        final int probeCount = total;
        Thread probeThread = new Thread(new Runnable() {
            public void run() {
                final java.util.concurrent.CountDownLatch latch = new java.util.concurrent.CountDownLatch(probeCount);
                for (final FallbackCand cand : cands) {
                    for (final String ip : cand.ips) {
                        Thread w = new Thread(new Runnable() {
                            public void run() {
                                Socket s = null;
                                try {
                                    s = new Socket();
                                    s.connect(new InetSocketAddress(ip, cand.port), 1000);
                                    closeQuiet(s);
                                    s = null;
                                    cand.ok = true;
                                } catch (IOException | RuntimeException ignored) {
                                } finally {
                                    if (s != null) closeQuiet(s);
                                    latch.countDown();
                                }
                            }
                        }, "pc-fallback-ip");
                        w.setDaemon(true);
                        w.start();
                    }
                }
                try {
                    latch.await(1200, java.util.concurrent.TimeUnit.MILLISECONDS);
                } catch (InterruptedException e) {
                    Thread.currentThread().interrupt();
                    return;
                }
                if (gen != fallbackGen) return;
                String win = null;
                for (FallbackCand cand : cands) {
                    if (cand.ok) {
                        win = cand.id;
                        break;
                    }
                }
                if (win == null) return;
                final String winnerId = win;
                h.post(new Runnable() {
                    public void run() {
                        Ui u2 = uiCb;
                        PcStore.Pc cNow = curPc;
                        String curNow = cNow == null ? PcStore.MAIN : cNow.id;
                        if (gen != fallbackGen || !front || routeUp() || !ui.getBoolean("pcFallback", true) || !fallbackAllowed()
                                || SystemClock.elapsedRealtime() - manualAt < FALLBACK_MANUAL_MS
                                || !origId.equals(curNow) || fallbackBlocked(u2)) return;
                        switchPc(winnerId);
                        lastWhy = Msg.t("rs.auto_switch", "a", labelOf(origId), "b", labelOf(winnerId));
                        usbNote = new UsbNote(Msg.t("att.fallback", "a", labelOf(origId), "b", labelOf(winnerId)),
                                origId, Msg.t("usb.back", "pc", labelOf(origId)), SystemClock.elapsedRealtime() + 8000);
                        notifyUi();
                    }
                });
            }
        }, "pc-fallback");
        probeThread.setDaemon(true);
        probeThread.start();
    }

    /** ⚙ が変わった時（道の固定・Bluetooth・配列・相手）。 */
    void applyPrefs() {
        out.setKeymap(Hid.Keymap.of(ui.getString("keymap", "JIS")));
        out.setImeOff(ui.getBoolean("imeOff", true));   // Bluetooth で打つ前に PC の日本語入力を切る
        out.setPaste(ui.getBoolean("pasteText", true));  // USB・Wi-Fi・BLE自前道はクリップボード貼り付けを既定入に（PC 側の再変換・順序崩れ防止）
        applyBtPeer();
        // BLE に替えて QoS（qosG）・root での入れ直し（rootBt）は要らなくなった。タッチパッドは BLE では実機で確かめていない＝既定は切（新しい設定の名前 blePtp）
        boolean ptpOn = ui.getBoolean("blePtp", false);
        bt.setPtpWanted(ptpOn);                           // 変わったら GATT の表を立て直す（start より先＝最初の表から効く）
        bt.setSideWanted(ui.getBoolean("bleSide", false));   // 自前の通り道（試し・既定は切）
        out.setPtp(bt.ptp(), ptpOn);
        out.setPeriod(ui.getInt("btPeriod", (int) Out.PERIOD_MS));   // 1.4: 送る間隔 4・8・16ms
        out.setKeepAwake(ui.getBoolean("keepAwake", true));          // 1.4: 指を置いている間つなぎを起こしておく
        boolean useBt = ui.getBoolean("bt", false) && !btParked;
        if (useBt) {
            bt.start();
            if (front && BtHid.permitted(this)) goForeground(true);
        } else {
            if (out.route() == Out.Route.BT) {
                out.setRoute(null);
                router.forget();   // 次の tick で Bluetooth に戻らない
            }
            bt.stop();
            goForeground(false);
        }
    }

    private void goForeground(boolean on) {
        if (on == foreground) return;
        if (on) {
            NotificationManager nm = (NotificationManager) getSystemService(NOTIFICATION_SERVICE);
            nm.createNotificationChannel(new NotificationChannel(CH, Msg.t("bt.channel"), NotificationManager.IMPORTANCE_LOW));
            PendingIntent pi = PendingIntent.getActivity(this, 0, new Intent(this, RemoteActivity.class),
                    PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
            Notification n = new Notification.Builder(this, CH)
                    .setSmallIcon(R.drawable.ic_notify)
                    .setContentTitle(Msg.t("bt.note_title"))
                    .setContentText(Msg.t("bt.note_text"))
                    .setContentIntent(pi)
                    .setOngoing(true)
                    .build();
            try {
                startForeground(1, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE);
                foreground = true;
            } catch (RuntimeException e) {   // 許しが無い・裏から呼ばれた＝前面にしない（画面が前の時だけ動く）
                foreground = false;
            }
        } else {
            stopForeground(STOP_FOREGROUND_REMOVE);
            foreground = false;
        }
    }

    /** 画面がしまわれる時: Bluetooth を使わなければ止める。 */
    void maybeStop() {
        if (front || ui.getBoolean("bt", false) && !btParked) {
            holdSince = 0;
            // 裏でも担当が残る訳を記録に（Bluetooth のマウスが入＝前面のサービス・1 秒ごとの見回り・BLE の広告が続く）
            if (!front) android.util.Log.i("remote", "裏へ: 係を止めない（Bluetooth のマウスが入・見回り " + BACK_TICK_MS + "ms ごと・BLE " + bt.linkNote() + "）");
            return;
        }
        long wait = restUntil - SystemClock.uptimeMillis();
        if (wait > 0) {   // rest 1 を送っている間は止めない（止めると onDestroy が送る列を捨てる）
            h.removeCallbacks(stopLater);
            h.postDelayed(stopLater, wait);
            return;
        }
        // 付けたファイル・送っている途中・後で送るの預かりがある間は、裏へ回っても担当を止めない（HOLD_MS まで）
        //（ファイルの選び・共有の元のアプリへ行って戻る間にカードが消えていた）。道は裏では止まる（setFront）＝持っておくだけ
        long now = SystemClock.uptimeMillis();
        if (Conv.holdService(uploading, attach.size(), convLaterLid != null || cliKeep.holding(), holdSince == 0 ? 0 : now - holdSince)) {
            if (holdSince == 0) holdSince = now;
            h.removeCallbacks(stopLater);
            h.postDelayed(stopLater, 60000);
            return;
        }
        holdSince = 0;
        stopSelf();
    }

    private long holdSince;   // 裏で担当を持ち始めた時刻（uptime・0＝持っていない）

    private final BtIdle btIdle = new BtIdle();
    private boolean btParked;   // 裏で相手がいないまま BtIdle.IDLE_MS＝Bluetooth を止めた（前に戻ると戻す）

    /** 裏で相手がいないまま長く経った: 広告と前面のサービスをやめて、担当を止める（⚙ の「Bluetooth」の入はそのまま）。 */
    private void parkBt() {
        android.util.Log.i("remote", "裏へ: 相手がいないまま " + BtIdle.IDLE_MS / 60000 + " 分＝Bluetooth を止める（次に開くと戻す）");
        btParked = true;
        if (out.route() == Out.Route.BT) {
            out.setRoute(null);
            router.forget();
        }
        bt.stop();
        goForeground(false);
        maybeStop();
    }

    private final Runnable stopLater = new Runnable() {
        public void run() {
            maybeStop();
        }
    };

    Router.Mode mode() {
        try {
            return Router.Mode.valueOf(ui.getString("route", "AUTO"));
        } catch (IllegalArgumentException e) {
            return Router.Mode.AUTO;
        }
    }

    Link.State linkState() {
        Out.Route r = out.route();
        if (r == Out.Route.USB) return usbLink.state();
        if (r == Out.Route.WIFI) return wifiLink.state();
        return null;
    }

    boolean wifiOk() {
        return !netCands().isEmpty();   // 拠点の網の候補（Wi-Fi の網がある時）か Tailscale の候補（VPN の網がある時）
    }

    boolean routeUp() {
        Out.Route r = out.route();
        if (r == null) return false;
        return r == Out.Route.BT ? bt.connected() : linkState() == Link.State.UP;
    }

    // ---- 1/4 秒ごと

    private final Runnable tick = new Runnable() {
        public void run() {
            h.postDelayed(this, front ? TICK_MS : BACK_TICK_MS);   // 裏では 1 秒刻み（電池）
            step();
            if (!btParked && btIdle.step(SystemClock.elapsedRealtime(), front, ui.getBoolean("bt", false), bt.connected())) parkBt();
        }
    };

    private void stopSide() {
        if (!sideRunning) return;
        sideRunning = false;
        sideLink.stop();
    }

    // ---- PC の画面を映す（スマホが 1 秒ごとに「映して」と言っている間だけ PC が画像を送る）

    /** 映している画像（どの道の・何回目の接続の物か）。 */
    static final class Shot {
        final android.graphics.Bitmap bm;
        final long id;
        final int w, h, which, conn;
        // keep＝仕上げ bm の上に開ける穴（null＝穴なし）・stillId＝見せている穴の仕上げの番号（0＝穴の仕上げではない）。
        // id・w・h は叩く番号と大きさ＝仕上げを描いた後は最後に描いた動画の画像の物
        final Screen.Keep keep;
        final long stillId;
        // 画像 id が全体の一部だけを切った画像ならその位置（null＝全体）。仕上げ bm も同じ所の画像（PC は範囲が替われば仕上げを終える）
        final Screen.Roi roi;

        Shot(android.graphics.Bitmap bm, long id, int w, int h, int which, int conn, Screen.Roi roi) {
            this(bm, id, w, h, which, conn, null, 0, roi);
        }

        Shot(android.graphics.Bitmap bm, long id, int w, int h, int which, int conn, Screen.Keep keep, long stillId, Screen.Roi roi) {
            this.bm = bm;
            this.id = id;
            this.w = w;
            this.h = h;
            this.which = which;
            this.conn = conn;
            this.keep = keep;
            this.stillId = stillId;
            this.roi = roi;
        }

        /** 拡大・移動・叩く位置の換算に使う全体の大きさ（切った画像なら切る前の PC の px・そうでなければ画像の大きさ）。 */
        int fullW() {
            return roi != null ? roi.fw : w;
        }

        int fullH() {
            return roi != null ? roi.fh : h;
        }

        /** 全体を d に描く時、この画像（と仕上げ bm）を描く所。 */
        float[] dst(float[] d) {
            return roi != null ? roi.dst(d) : d;
        }

        /** 全体の上の位置 → 叩く画像（id・w×h）の上の位置。切った画像の外は null（押さない＝範囲が追いつく前の一瞬）。 */
        int[] toFrame(int[] at) {
            if (at == null) return null;
            return roi != null ? roi.toFrame(at[0], at[1], w, h) : at;
        }
    }

    // ---- 仕上げの穴

    /** 開き終えた穴の仕上げ（開くスレッドが作り、戻すスレッドが見せる）。 */
    static final class StillBm {
        final android.graphics.Bitmap bm;
        final long id;
        final int w, h, which, conn;
        final Screen.Roi roi;   // 切った所（null＝全体）

        StillBm(android.graphics.Bitmap bm, long id, int w, int h, int which, int conn, Screen.Roi roi) {
            this.bm = bm;
            this.id = id;
            this.w = w;
            this.h = h;
            this.which = which;
            this.conn = conn;
            this.roi = roi;
        }
    }

    // 画像の番号 → 切った所（roi の行）。読むスレッドが入れ、戻すスレッド・GL のスレッドが読む。接続・道が替わったら捨てる（番号は接続ごと）
    private final java.util.LinkedHashMap<Long, Screen.Roi> rois = new java.util.LinkedHashMap<Long, Screen.Roi>() {
        @Override
        protected boolean removeEldestEntry(java.util.Map.Entry<Long, Screen.Roi> e) {
            return size() > 64;
        }
    };
    private int roiConn = -1, roiWhich = -1;

    /** 読むスレッドから: roi の行（画像 r.fid の前に来る）。 */
    private void onRoi(int which, Screen.Roi r) {
        Link l = linkOf(which);
        if (l == null) return;
        int conn = l.conn();
        synchronized (rois) {
            if (conn != roiConn || which != roiWhich) {
                rois.clear();
                roiConn = conn;
                roiWhich = which;
            }
            rois.put(r.fid, r);
        }
    }

    private Screen.Roi roiFor(int which, int conn, long fid) {
        synchronized (rois) {
            return conn == roiConn && which == roiWhich ? rois.get(fid) : null;
        }
    }

    /** GL のスレッドから: 番号 id の動画の画像（今の道・今の接続）の全体の中の割合 {左, 上, 右, 下}。切っていない・知らない画像は null（全体）。 */
    float[] roiFrac(long id) {
        // 前の接続の同じ番号の roi で、新しい接続の全体の画像を小さく描かない（今の道・今の接続の物だけ）
        Link l = screenLink();
        if (l == null) return null;
        int which = l == usbLink ? 0 : 1, conn = l.conn();
        Screen.Roi r;
        synchronized (rois) {
            r = conn == roiConn && which == roiWhich ? rois.get(id) : null;
        }
        return r != null ? r.frac() : null;
    }

    /** 画面が読む: 今の道のサーバーが範囲を受け（caps roi）、動画で映している（拡大すれば範囲を頼める）。 */
    boolean roiPossible() {
        Link l = screenLink();
        return l != null && l.roiOk() && l.h264Ok() && !videoBroken;
    }

    // 最後に PC が「画像が動いている」と言った時刻（uptimeMillis・0＝無し）
    private volatile long lastMove;

    /** 画面が読む: PC の画像が動いている（暗くしない）。 */
    boolean pcMoving() {
        return Screen.moving(lastMove, SystemClock.uptimeMillis());
    }

    // 拡大中に頼む範囲（画面が描くたびに知らせる・null＝頼まない）と、範囲を切ってよいか（GL の面で描いている＝画像ごとに位置を合わせられる）
    private volatile int[] roiWant;
    private final Screen.RoiHold roiHold = new Screen.RoiHold();

    /** 映すのをやめた・PC を替えた＝頼んでいた範囲を忘れる（映し直した最初の view に古い範囲を載せない）。 */
    private void dropRoi() {
        roiWant = null;
        roiHold.next(null, 0);
        h.removeCallbacks(roiNow);
    }

    /** 画面から（画面のスレッド）: 今頼みたい範囲（Screen.roiWant・null＝拡大していない・GL の面でない）。替わったらすぐ言う。 */
    void setRoi(int[] want) {
        int[] was = roiWant;
        roiWant = want;
        if (java.util.Arrays.equals(was, want)) return;
        h.removeCallbacks(roiNow);
        h.postDelayed(roiNow, Math.max(0, ROI_EVERY_MS - (SystemClock.elapsedRealtime() - roiSaidAt)));
    }

    // 画像の番号 → keep の並び（2つまで）。読むスレッドが入れ、戻すスレッドが読む。接続・道が替わったら捨てる（番号は接続ごと）
    private final java.util.LinkedHashMap<Long, Screen.Keep[]> keeps = new java.util.LinkedHashMap<Long, Screen.Keep[]>() {
        @Override
        protected boolean removeEldestEntry(java.util.Map.Entry<Long, Screen.Keep[]> e) {
            return size() > 64;
        }
    };
    private int keepConn = -1, keepWhich = -1;
    private final Screen.Latest<Pending> stillQ = new Screen.Latest<>();   // 開く穴の仕上げ（一番新しい1枚だけ）
    private volatile Thread stillDec;
    private final java.util.concurrent.atomic.AtomicReference<StillBm> stillReady = new java.util.concurrent.atomic.AtomicReference<>();
    private volatile StillBm stillCur;   // 見せている穴の仕上げ（書くのは戻すスレッド・捨てるのは止める時も）
    // 最後に描いた動画の画像（戻すスレッドだけ）
    private long lastFid;
    private int lastW, lastH, lastWhich = -1, lastConn = -1;
    private Screen.Roi lastRoi;   // 最後に描いた動画の画像の切った所

    /** 読むスレッドから: keep の行（画像 k.fid の前に来る）。 */
    private void onKeep(int which, Screen.Keep k) {
        Link l = linkOf(which);
        if (l == null) return;
        int conn = l.conn();
        synchronized (keeps) {
            if (conn != keepConn || which != keepWhich) {
                keeps.clear();
                keepConn = conn;
                keepWhich = which;
            }
            Screen.Keep[] a = keeps.get(k.fid);
            if (a == null) a = new Screen.Keep[]{k};
            else if (a.length < 2) a = new Screen.Keep[]{a[0], k};
            else a = new Screen.Keep[]{a[1], k};   // 2つまで（新しい方を残す）
            keeps.put(k.fid, a);
        }
    }

    /** 画像 fid に付いた keep（無ければ null）。 */
    private Screen.Keep[] keepsFor(int which, int conn, long fid) {
        synchronized (keeps) {
            return conn == keepConn && which == keepWhich ? keeps.get(fid) : null;
        }
    }

    /** ks の中の仕上げ sid の keep（動画の画像 w×h と大きさが違えば無し）。w が 0 なら大きさは見ない（仕上げ自身の keep）。 */
    private static Screen.Keep keepOf(Screen.Keep[] ks, long sid, int w, int h) {
        if (ks == null) return null;
        for (Screen.Keep k : ks) if (k.sid == sid && (w == 0 || (k.ow == w && k.oh == h))) return k;
        return null;
    }

    private static long[] sidsOf(Screen.Keep[] ks, int w, int h) {
        if (ks == null) return null;
        long[] out = new long[ks.length];
        int n = 0;
        for (Screen.Keep k : ks) if (k.ow == w && k.oh == h) out[n++] = k.sid;
        return java.util.Arrays.copyOf(out, n);
    }

    /** 仕上げの穴を全部捨てる（止めた・相手が替わった・JPEG の画像を見せた）。 */
    private void dropStills() {
        stillQ.clear();
        stillReady.set(null);
        stillCur = null;
    }

    private synchronized void startStillDec() {
        if (stillDec != null) return;
        stillDec = new Thread(new Runnable() {
            public void run() {
                stillLoop();
            }
        }, "screen-still");
        stillDec.start();
    }

    /** 開くスレッド: 穴の仕上げを間引かずに開く（長く残る＝拡大してもぼやけない）。開けたら戻すスレッドを起こす。 */
    private void stillLoop() {
        while (true) {
            Pending p;
            try {
                p = stillQ.take(5000);
            } catch (InterruptedException e) {
                p = null;
            }
            if (p == null) {
                synchronized (this) {
                    if (stillQ.isEmpty()) {
                        stillDec = null;
                        return;
                    }
                }
                continue;
            }
            long t0 = SystemClock.elapsedRealtime();
            android.graphics.Bitmap bm = null;
            int sample = 1;
            for (; sample <= 2 && bm == null; sample *= 2) {   // 開けなければ（大きすぎる）間引いてもう1回
                android.graphics.BitmapFactory.Options o = new android.graphics.BitmapFactory.Options();
                o.inSampleSize = sample;
                o.inPreferredConfig = android.graphics.Bitmap.Config.ARGB_8888;
                try {
                    bm = android.graphics.BitmapFactory.decodeByteArray(p.f.jpeg, 0, p.f.jpeg.length, o);
                } catch (RuntimeException | OutOfMemoryError e) {
                    android.util.Log.w("remote", "画面: 仕上げの1枚を開けない " + e);
                }
            }
            if (bm == null) continue;
            stats.still(SystemClock.elapsedRealtime() - t0, p.f.jpeg.length, sample / 2);
            if (!stillQ.isEmpty()) continue;   // 開いている間に新しい仕上げが来た＝古い方は見せない
            stillReady.set(new StillBm(bm, p.f.id, p.f.w, p.f.h, p.which, p.conn, p.roi));
            decQ.poke();
        }
    }

    /**
     * 戻すスレッド: 動画の画像 p を面へ描いた時の Shot。開き終えた仕上げ・見せている仕上げのうち、この画像に keep のある方を見せる
     * （叩く番号と大きさは p）。仕上げより前に並んだ古い画像は Shot をそのまま（null）。どちらの keep も無ければ動画だけ。
     */
    private Shot pickShot(Pending p) {
        lastFid = p.f.id;
        lastW = p.f.w;
        lastH = p.f.h;
        lastRoi = p.roi;
        lastWhich = p.which;
        lastConn = p.conn;
        StillBm cur = stillCur, rd = stillReady.get();
        // 仕上げは撮った所と同じ所の画像の上にだけ（PC は範囲が替われば仕上げを終える＝念のため）
        if (cur != null && (cur.which != p.which || cur.conn != p.conn || !sameArea(cur.roi, p.roi))) stillCur = cur = null;
        if (rd != null && (rd.which != p.which || rd.conn != p.conn || !sameArea(rd.roi, p.roi))) {
            stillReady.compareAndSet(rd, null);
            rd = null;
        }
        Screen.Keep[] ks = keepsFor(p.which, p.conn, p.f.id);
        long[] sids = sidsOf(ks, p.f.w, p.f.h);
        long curId = cur != null ? cur.id : 0, rdId = rd != null ? rd.id : 0;
        int pick = Screen.pickStill(curId, rdId, p.f.id, sids);
        if (Screen.readyGone(rdId, p.f.id, sids)) {
            stillReady.compareAndSet(rd, null);
            rd = null;
        }
        if (pick == Screen.PICK_READY && rd != null) {
            stillCur = rd;
            stillReady.compareAndSet(rd, null);
            return new Shot(rd.bm, p.f.id, p.f.w, p.f.h, p.which, p.conn, keepOf(ks, rd.id, p.f.w, p.f.h), rd.id, p.roi);
        }
        if (pick == Screen.PICK_CUR && cur != null) {
            return new Shot(cur.bm, p.f.id, p.f.w, p.f.h, p.which, p.conn, keepOf(ks, cur.id, p.f.w, p.f.h), cur.id, p.roi);
        }
        if (pick == Screen.PICK_SAME && cur != null) return null;
        if (pick != Screen.PICK_SAME) stillCur = null;
        return new Shot(null, p.f.id, p.f.w, p.f.h, p.which, p.conn, p.roi);
    }

    /** 2つの画像が全体の同じ所か（どちらも全体＝null も同じ）。 */
    private static boolean sameArea(Screen.Roi a, Screen.Roi b) {
        return a == null ? b == null : a.sameArea(b);
    }

    /** 戻すスレッド: 開き終えた仕上げを、次の動画の画像を待たずに見せる（画面が全部止まっていて次の画像が来ない時）。 */
    private void installReady() {
        StillBm rd = stillReady.get();
        if (rd == null) return;
        Link l = linkOf(rd.which);
        if (!screenWant || !front || l != screenLink() || l.conn() != rd.conn) {
            stillReady.compareAndSet(rd, null);
            return;
        }
        Shot ns;
        if (lastWhich == rd.which && lastConn == rd.conn && lastFid > rd.id) {
            // 仕上げより後の画像を描いてある＝その画像の keep で（無ければ PC が終えた）
            Screen.Keep k = keepOf(keepsFor(rd.which, rd.conn, lastFid), rd.id, lastW, lastH);
            if (k == null || !sameArea(rd.roi, lastRoi)) {
                stillReady.compareAndSet(rd, null);
                return;
            }
            ns = new Shot(rd.bm, lastFid, lastW, lastH, rd.which, rd.conn, k, rd.id, lastRoi);
        } else {
            Screen.Keep k = keepOf(keepsFor(rd.which, rd.conn, rd.id), rd.id, 0, 0);   // 仕上げ自身の keep（叩く番号と大きさは仕上げ）
            if (k == null) {
                stillReady.compareAndSet(rd, null);
                return;
            }
            ns = new Shot(rd.bm, rd.id, rd.w, rd.h, rd.which, rd.conn, k, rd.id, rd.roi);
        }
        if (!stillReady.compareAndSet(rd, null)) return;   // その間に新しい仕上げが来た
        stillCur = rd;
        prevBm = null;
        shot = ns;
        postFrame();
        // 止まった画面では次の view が最大 1 秒後＝見せた事（7つ目）をすぐ言う（PC が「捨てられた」と数えない）
        int which = rd.which;
        long a;
        synchronized (ackLock) {
            a = ackConn == rd.conn && ackWhich == which ? ackId : 0;
        }
        if (l.send(viewLine(l, a))) viewAt = SystemClock.elapsedRealtime();
    }

    private volatile boolean screenWant;   // 画面が前・全面・⚙ で入・暗くしていない（画面が決める）
    private volatile Shot shot;
    private volatile long viewAt;          // 最後に view を言った時刻（0＝すぐ言う）
    private volatile long ackId;           // 今の接続で受けた最後の画像の番号
    private volatile int ackConn = -1, ackWhich = -1;
    private final Object ackLock = new Object();

    /** 受けた番号を進める（読むスレッドと戻すスレッドの2本から・同じ道・同じ接続では小さい番号に戻さない）。進めたら true。 */
    private boolean advanceAck(int conn, int which, long id) {
        synchronized (ackLock) {
            if (ackConn == conn && ackWhich == which && id <= ackId) return false;
            ackId = id;
            ackConn = conn;
            ackWhich = which;
            return true;
        }
    }

    /** 今の道（USB・網）の命令の行で、サーバーが映せるか。Bluetooth の道は映さない（絶対の位置に置けない・遅い）。 */
    private Link screenLink() {
        Out.Route r = out.route();
        Link l = r == Out.Route.USB ? usbLink : r == Out.Route.WIFI ? wifiLink : null;
        return l != null && l.state() == Link.State.UP && l.screenOk() ? l : null;
    }

    /** 画面が読む: 映せない訳（null＝映せる）。 */
    String screenWhy() {
        Out.Route r = out.route();
        if (r == Out.Route.BT) return Msg.t("rs.scr_bt");
        Link l = r == Out.Route.USB ? usbLink : r == Out.Route.WIFI ? wifiLink : null;
        if (l == null || l.state() != Link.State.UP) return Msg.t("rs.scr_down");
        if (!l.screenOk()) return Msg.t("rs.scr_old");
        return null;
    }

    /** 画面が読む今の画像（今の道・今の接続の物だけ＝つなぎ直す前の画像の番号で押さない）。 */
    Shot shot() {
        Shot s = shot;
        Link l = screenLink();
        if (s == null || l == null || linkOf(s.which) != l || l.conn() != s.conn) return null;
        return s;
    }

    /** 画面から: 映したい（入）・やめる（切＝すぐ「やめて」を言い、画像を捨てる）。 */
    void setScreen(boolean on) {
        if (on == screenWant) return;
        screenWant = on;
        if (on) {
            viewAt = 0;
            // 入れ直した＝動画をもう一度試す・戻し手は鍵の画像から（PC も映し始めは鍵の画像）
            videoBroken = false;
            VideoDec.forgetDry();   // 「画面」を入れ直した＝画像を出さなかった段も試し直す（一度の取り違えで速い段を失い続けない）
            vfails = 0;
            vReset = true;
            h.post(tick0);
        } else {
            Link l = screenLink();
            if (l != null) l.send(Screen.viewOff(0));
            decQ.clear();
            decQ.drainGone();   // 軽: 捨てた番号を次の映し始め・次の接続へ持ち越さない
            stats.reset();
            shot = null;
            dropStills();   // 穴の仕上げも（次の映し始めは PC も仕上げを持たない）
            synchronized (keeps) {
                keeps.clear();
            }
            synchronized (rois) {
                rois.clear();
            }
            dropRoi();
            lastMove = 0;   // 映すのをやめた＝動いている扱いを残さない
            synchronized (ackLock) {
                ackId = 0;
                ackConn = -1;   // 次の映し始めは同じ接続でも 0 から（小さい番号に戻さない、の外）
            }
        }
    }

    /** 相手の PC を替えた＝前の PC の画像・番号を捨てる（映したいままなら今の PC へすぐ view を言い、戻し手は鍵の画像から）。 */
    private volatile Screen.Cur cur;   // 映している PC のカーソル（隠れている・映していない時は null）
    private volatile int curFrom = -1; // そのカーソルを送ってきた道

    /** 画面が読む今のカーソル。 */
    Screen.Cur cursor() {
        return cur;
    }

    private void dropShot() {
        cur = null;   // 画像と一緒に捨てる（道が替わった・映すのをやめた）
        decQ.clear();
        decQ.drainGone();
        stats.reset();
        shot = null;
        dropStills();
        synchronized (keeps) {
            keeps.clear();
        }
        synchronized (rois) {
            rois.clear();
        }
        dropRoi();
        lastMove = 0;
        synchronized (ackLock) {
            ackId = 0;
            ackConn = -1;
        }
        viewAt = 0;
        vReset = true;
        vDropGen++;          // 戻す thread が前の PC の戻し手・入れた画像の表を放す
        videoBroken = false; // 前の PC の作り手の失敗で、次の PC まで JPEG に落としたままにしない
        vfails = 0;
        decQ.poke();
        h.post(new Runnable() {
            public void run() {
                if (uiCb != null) uiCb.frame();
            }
        });
    }

    private final Runnable tick0 = new Runnable() {
        public void run() {
            screenStep();
        }
    };

    private String screenMode() {
        return Screen.mode(ui.getString("scrMode", "app"));
    }

    // ---- 画面全体で映す時の PC の画面を選ぶ（PC ごとに覚える）

    /** 選んだ画面を覚える鍵（今の相手の PC ごと・PC は「-」）。 */
    private String monKey() {
        PcStore.Pc pc = curPc;
        return "scrMon." + (pc == null ? "-" : pc.id);
    }

    /** 画面が読む: 映している PC の画面の並び（サーバーが caps mons を言い、2 枚以上の時だけ many）。映せない間は NO_MONS。 */
    Screen.Mons screenMons() {
        Link l = screenLink();
        return l != null ? l.mons() : Screen.NO_MONS;
    }

    /** 画面が読む: この PC で選んだ画面の番号（0＝選んでいない＝主の画面）。 */
    int wantMon() {
        return ui.getInt(monKey(), 0);
    }

    /** 画面から: 映す画面を替えた＝覚えて、すぐサーバーへ言い直す（PC は範囲が替わった＝鍵の画像から送る）。 */
    void setMon(int n) {
        ui.edit().putInt(monKey(), n).apply();
        viewAt = 0;
        h.post(tick0);
    }

    private int screenQ() {
        return Screen.clampQ(ui.getInt("scrQ", Screen.DEFAULT_Q));
    }

    /** 1/4 秒ごと: 映したい間は 1 秒ごとに view を言う（受けた最後の番号も添える）。 */
    private void screenStep() {
        if (!screenWant || !front) return;
        Link l = screenLink();
        if (l == null) return;
        long now = SystemClock.elapsedRealtime();
        if (viewAt != 0 && now - viewAt < Screen.WANT_EVERY_MS) return;
        sayView(l, now);
    }

    private void sayView(Link l, long now) {
        int which = l == usbLink ? 0 : 1;
        Shot sh = shot;   // 今の道・今の接続の画像を持っている時だけ、その番号（無ければ 0＝PC は同じ画像でも送る）
        long ack = sh != null && sh.which == which && sh.conn == l.conn() && ackConn == l.conn() && ackWhich == which ? ackId : 0;
        if (l.send(viewLine(l, ack))) viewAt = now;
    }

    // 見ている範囲が替わったら（止まった画面を動かした＝画像が来ず view は 1 秒後まで出ない）すぐ言う（ROI_EVERY_MS に1回まで）
    private static final long ROI_EVERY_MS = 33;
    private long roiSaidAt;
    private final Runnable roiNow = new Runnable() {
        public void run() {
            if (!screenWant || !front) return;
            Link l = screenLink();
            if (l == null || !l.roiOk()) return;
            long now = SystemClock.elapsedRealtime();
            roiSaidAt = now;
            sayView(l, now);
        }
    };

    /**
     * view の行。サーバーが動画を受け（caps h264）、このスマホで戻せる（壊れていない）間は v を付ける。
     * 戻し手が鍵の画像を待っている時は vk（0.7 秒に1回まで＝鍵の画像を何枚も頼まない）。
     */
    private String viewLine(Link l, long ack) {
        String v = null;
        if (l.h264Ok() && !videoBroken) {
            v = "v";
            long now = SystemClock.elapsedRealtime();
            if ((vNeedKey || decQ.wantKey()) && now - vkAt >= 700) {
                vkAt = now;
                v = "vk";
            }
        }
        // 網の道でスマホが Wi-Fi にいる＝サーバーへ w。
        // Wi-Fi の網があるだけでなく、ネットに通じていて（VALIDATED＝Android の既定の網になる＝Tailscale もその上を通る）
        // 従量でない（スマホのテザリングの Wi-Fi は従量）時だけ
        // ⚙「止まった画面を仕上げる（試し）」の時は s（サーバーが caps still を言った時だけ）
        // USB でサーバーが caps big を言えば、最高の段は戻し手が戻せる所（原寸まで）まで頼める
        // サーバーが caps keep を言った時だけ k と7つ目（今の道・今の接続の Shot の時だけ見せている仕上げの番号）
        // 仕上げは既定で入。モバイル（Tailscale の住所で Wi-Fi にいない）はサーバーが caps slowstill を言う時だけ
        boolean near = l == wifiLink && l.netOk() && wifiNet != null && wifiFree;
        Addrs.Cand nc = netCur;
        boolean still = Screen.askStill(ui.getBoolean("still", true), l.stillOk(), l == usbLink, nc == null || nc.ts(), near, l.slowStillOk());
        int which = l == usbLink ? 0 : 1;
        Shot sh = shot;
        long shown = sh != null && sh.stillId != 0 && sh.which == which && sh.conn == l.conn() ? sh.stillId : 0;
        // 拡大中は見ている範囲だけを撮ってもらう（サーバーが caps roi を言い、動画を GL の面で描いている時だけ
        // ＝画面が setRoi で渡す）。PC は全体を縮めずに送れる時（USB の原寸）・細かくならない時は切らない
        int[] roi = v != null && l.roiOk() ? roiHold.next(roiWant, SystemClock.elapsedRealtime()) : roiHold.next(null, 0);
        if (roiHold.shrinking()) {   // 小さくするのを待っている＝止まった画面でも待ち終えたら言う（1 秒ごとの view を待たない）
            h.removeCallbacks(roiNow);
            h.postDelayed(roiNow, Screen.ROI_SHRINK_MS + 20);
        }
        // ⚙「省電力」（既定 入）でサーバーが caps eco を言えば e・電池で動いていて USB でなければ b
        boolean eco = ui.getBoolean("eco", true) && l.ecoOk();
        // 画面全体で、サーバーが画面の並びを知らせ、選んだ画面がその中にある時は「full:N」（無い＝抜いた時は主の画面＝今まで通り）
        String mode = l.monsOk() ? Screen.monMode(screenMode(), l.mons(), wantMon()) : screenMode();
        return Screen.view(ack, mode, screenQ(), v, fitNow(), near,
                still, l == usbLink && l.bigOk() ? vBig : 0, still && l.keepOk(), shown, roi,
                eco, Screen.onBattery(eco, l == usbLink, plugged()));
    }

    private final Object plugLock = new Object();   // view はいくつかのスレッドから作る
    private long plugAt = -1;
    private int plugVal = -1;

    /**
     * 充電の様子（BatteryManager.EXTRA_PLUGGED・0＝電池で動いている・分からなければ -1）。view は 1 秒ごと＝10 秒に1回だけ読む
     * （受け手を登録しない読み＝貼り付いた知らせを読むだけ）。
     */
    private int plugged() {
        synchronized (plugLock) {
            long now = SystemClock.elapsedRealtime();
            if (plugAt >= 0 && now - plugAt < 10000) return plugVal;
            plugAt = now;
            try {
                android.content.Intent b = registerReceiver(null, new android.content.IntentFilter(android.content.Intent.ACTION_BATTERY_CHANGED));
                plugVal = b == null ? -1 : b.getIntExtra(android.os.BatteryManager.EXTRA_PLUGGED, -1);
            } catch (RuntimeException e) {
                plugVal = -1;
            }
            return plugVal;
        }
    }

    // 戻し手が面へ渡してから画面の合成へ渡るまで（5 秒の video: 行に show=）
    private final Screen.ShowLag showLag = new Screen.ShowLag();

    /** GL のスレッドから: SurfaceTexture の時刻 tsNs の画像を描いて出し終えた（取り込んだ画像の時刻＝確か）。 */
    void presented(long tsNs, boolean gl) {
        showLag.presented(tsNs / 1000000L, System.nanoTime(), gl);
    }

    /** 画面のスレッドから（TextureView の面が更新された＝この後の描画のスレッドがその時までに渡した一番新しい画像を取り込む）。 */
    void presentedTv() {
        showLag.presentedLatest(System.nanoTime(), false);
    }

    // 戻し手が毎秒 30 枚で戻せる長い辺（最高の段より上・0＝分からない）と、調べた時の画像の大きさ（比が替わったら調べ直す）
    private volatile int vBig;
    private int vBigW, vBigH;

    /** 戻すスレッドから: 動画の画像の比が替わったら戻し手の上限を調べ直す（コーデックの一覧を作る＝比が替わった時だけ）。 */
    private void noteBig(int w, int h) {
        // 戻し手がまだ開いていない（鍵の画像を待つ間に続きの画像が来た）時は覚えない＝開いた後に開いた物で調べる
        if (vdec == null || !vdec.isOpen() || Screen.View.sameRegion(vBigW, vBigH, w, h)) return;
        vBigW = w;
        vBigH = h;
        vBig = vdec.big(w, h);
        android.util.Log.i("remote", "video-big long=" + vBig + " for " + w + "x" + h);
    }

    // スマホで画像が占める点の数
    // （長い辺・拡大を含む）。画面が描くたびに知らせ、0.4 秒落ち着いてから view に使う（拡大・縮小の途中で何度も作り直させない）。
    private volatile int fitWant, fitUsed;
    private volatile long fitWantAt;

    /** 画面から: 今の画像がスマホで占める点の数（長い辺）。0 以下は知らない。 */
    void setFit(int px) {
        int q = px <= 0 ? 0 : (px + Screen.FIT_STEP - 1) / Screen.FIT_STEP * Screen.FIT_STEP;
        if (q != fitWant) {
            fitWant = q;
            fitWantAt = SystemClock.elapsedRealtime();
        }
    }

    private int fitNow() {
        // 2 刻み以上離れて、上げるのは 0.4 秒・下げるのは 3 秒落ち着いてから（Screen.nextFit）
        int was = fitUsed;
        fitUsed = Screen.nextFit(fitUsed, fitWant, SystemClock.elapsedRealtime() - fitWantAt);
        if (fitUsed != was) {
            android.util.Log.i("remote", "video-fit used=" + fitUsed + " was=" + was);   // PC へ頼む大きさが替わった
            // 次に開いた時の最初の view もこの大きさで頼む（前は 0＝幅 1600 の大きな鍵の画像を作り、
            // 映った後にスマホの大きさへ作り直していた＝Wi-Fi で映るまで 1 秒・作り手と戻し手を 2 回作る）
            ui.edit().putInt("fitLast", fitUsed).apply();
        }
        return fitUsed;
    }

    private volatile boolean videoBroken;   // このスマホで動画を戻せなかった（2回続けて）＝JPEG で（「画面」を入れ直すと試し直す）
    private volatile boolean vNeedKey;      // 戻し手が鍵の画像を待っている
    private volatile long vkAt;
    private volatile boolean vReset;        // 「画面」を入れ直した＝戻し手は鍵の画像から
    private volatile int vfails;
    private VideoDec vdec;                  // 戻す thread だけが触る
    // 動画は画面（TextureView）の面へ直に描く。面は画面が渡す（無い間は動画を戻さない＝受けた扱いで捨て、面が来たら鍵の画像から）
    private volatile android.view.Surface videoSurface;
    private volatile int surfGen;           // 面が替わった数（戻す thread が見て戻し手を作り直す）
    private int decSurfGen;                 // 戻す thread が見た数（surfLock の中で書く）
    private final Object surfLock = new Object();
    private final java.util.TreeMap<Long, Pending> putFrames = new java.util.TreeMap<>();   // 戻し手に入れた画像（戻す thread だけ）
    private long stallSince;                // 入れたのに出ない間の始め（戻す thread だけ・言うたびに数え直す）
    private long decEma;                    // 入れてから描くまでの ms のならし（戻す thread だけ・遅いだけの戻し手を詰まりと見ない）
    private long stallAckAt;                // 最後に詰まりの受けたを言った時刻（それを挟んで出た画像はならしに入れない）
    /** 詰まりと見るまでの待ちの上限（ならしが何かで膨らんでも、溜める戻し手を何秒も待たせない）。 */
    static final long STALL_ACK_MAX_MS = 400;
    private long jpegSince;                 // 動画の戻し手を持ったまま JPEG が続いている始め（戻す thread だけ）
    /** 入れたのに描けないままこれを過ぎたら、入れた画像まで受けたと言う（PC が次を送る＝戻し手が押し出す）。
     *  電2: 詰まりが続く間はこの間ごとに言い続ける（1回きりだと、溜める枚数が PC の上限より多い戻し手で止まりっぱなし）。 */
    static final long STALL_ACK_MS = 120;

    /** 画面から: 描く面（TextureView の Surface）が来た・消える（null）。消える時は戻す thread が面を放すまで待つ（0.5 秒まで）。 */
    void setVideoSurface(android.view.Surface s) {
        int g;
        synchronized (surfLock) {
            videoSurface = s;
            g = ++surfGen;
        }
        vReset = true;   // 新しい面＝鍵の画像から（PC へ vk を言う）
        decQ.poke();
        if (s != null) return;
        long end = SystemClock.elapsedRealtime() + 500;
        synchronized (surfLock) {
            while (decSurfGen < g && decoderAlive() && SystemClock.elapsedRealtime() < end) {
                try {
                    surfLock.wait(50);
                } catch (InterruptedException e) {
                    Thread.currentThread().interrupt();
                    break;
                }
            }
        }
    }

    /** 電1: 錠を取らずに読む（画面は surfLock を持ったままここを呼ぶ・戻すスレッドは this → surfLock の順＝逆の順で取らない）。 */
    private boolean decoderAlive() {
        return decoder != null;
    }

    /** 戻す thread: 面が替わっていれば前の面へ描かない（戻し手を放す）・待っている画面に知らせる。 */
    private void syncSurface() {
        int d = vDropGen;
        if (d != decDropGen) {   // 相手の PC を替えた＝前の PC の戻し手・入れた画像の表を捨てる
            decDropGen = d;
            releaseVideo();
            videoBroken = false;   // 前の PC の画像の失敗（替える間に戻す thread が通った分）で次の PC を JPEG にしない
            vfails = 0;
        }
        int g = surfGen;
        if (g == decSurfGen) return;
        releaseVideo();
        synchronized (surfLock) {
            decSurfGen = g;
            surfLock.notifyAll();
        }
    }

    private volatile int vDropGen;   // 相手の PC を替えた数（戻す thread が見て戻し手を放す）
    private int decDropGen;          // 戻す thread が見た数
    private int putConn = -1, putWhich = -1;   // 戻し手に入れた画像の接続（戻す thread だけ）

    /** 画像が来た（Link の読む thread）: 今の道の物だけ・映したい間だけ。画像にしてから受けたと言う（次の画像を頼む）。 */
    private void onFrame(int which, Screen.Frame f) {
        Link l = linkOf(which);
        if (!screenWant || !front || which == 2 || l != screenLink()) {
            // 軽: 捨てた画像の後に古い画像を残さない（戻った時は ack 0＝PC が同じ画像でも送り直す）
            Shot sh = shot;
            if (sh != null && sh.which == which) shot = null;
            return;
        }
        // 読む thread では JPEG を戻さない＝置いてすぐ受けたと言い、
        // 次の画像を読み始める。戻すのは別の thread で一番新しい物だけ（戻している間に来た古い画像は捨てる＝遅れを溜めない）。
        int conn = l.conn();
        long now = SystemClock.elapsedRealtime();
        stats.recv(now, f.jpeg.length);
        Pending pd = new Pending(f, which, conn, now);
        pd.roi = roiFor(which, conn, f.id);   // 切った画像の位置（その画像の頭の前に来る）
        // 仕上げ自身の keep が先に来た仕上げ＝穴の仕上げ（受けたと言うのは戻すスレッドが順に取り出した時）
        pd.kstill = f.still && keepOf(keepsFor(which, conn, f.id), f.id, 0, 0) != null;
        boolean in = decQ.put(pd);
        startDecoder();
        if (f.video && in) return;   // 動画は戻し終えてから受けたと言う（videoAck）
        if (pd.kstill && in) return;
        advanceAck(conn, which, f.id);   // JPEG・鍵の画像まで飛ばして捨てた動画の画像は、今受けたと言う
        if (l.send(viewLine(l, f.id))) viewAt = now;
    }

    /** 戻す番を待つ画像。 */
    private static final class Pending implements Screen.Kind {
        public long id() {
            return f.id;
        }

        public boolean video() {
            return f.video;
        }

        public boolean key() {
            return f.key;
        }

        public boolean still() {
            return f.still;
        }

        final Screen.Frame f;
        final int which, conn;
        final long at;
        long putAt;   // 戻し手に入れた時刻（描くまでの ms）
        boolean kstill;   // 穴の仕上げ（それ自身の keep が先に来た仕上げ）
        Screen.Roi roi;   // 全体の一部だけを切った画像ならその位置（null＝全体）

        Pending(Screen.Frame f, int which, int conn, long at) {
            this.f = f;
            this.which = which;
            this.conn = conn;
            this.at = at;
        }
    }

    // JPEG は一番新しい物だけ・動画は順に全部（溜まりすぎたら捨てて鍵の画像から）
    private final Screen.FrameQ<Pending> decQ = new Screen.FrameQ<>();
    private final Screen.Stats stats = new Screen.Stats();
    private volatile Thread decoder;   // 書くのは this の錠の中・読むのは錠なしでもよい（decoderAlive）
    // 毎枚 Bitmap を作り捨てない（最高の段で 1 枚 12MB）＝見せている物と1つ前の物の外の1枚に戻す（3 枚を回す）
    private final android.graphics.Bitmap[] pool = new android.graphics.Bitmap[3];

    private synchronized void startDecoder() {
        if (decoder != null) return;   // 終わる時は同じ錠の中で decoder=null にする（取り残しの隙間を作らない）
        decoder = new Thread(new Runnable() {
            public void run() {
                decodeLoop();
            }
        }, "screen-dec");
        decoder.setPriority(Thread.NORM_PRIORITY + 1);
        decoder.start();
    }

    private android.graphics.Bitmap prevBm;   // 1つ前に見せた画像（UI がまだ描いているかもしれない＝戻し先にしない）
    private long resendAt;                    // 開けなかった画像の送り直しを最後に頼んだ時刻

    private void decodeLoop() {
        while (!Thread.currentThread().isInterrupted()) {
            syncSurface();
            Pending p;
            try {
                // 戻し手に入れてまだ出ていない画像がある間は短く待って出す（入れてすぐ出るのを待たない）
                // 中に残る画像がある間は 6ms ごとに見に行く。新しい画像が 0.2 秒来ない（静かな画面で戻し手が最後の1枚を
                // 抱えている・黙って捨てた）時は 50ms ごとに延ばす（毎秒 166 回起き続けない）
                boolean pend = vdec != null && vdec.pending();
                p = decQ.take(!pend ? 5000 : SystemClock.elapsedRealtime() - vdLastPut < 200 ? 6 : 50);
            } catch (InterruptedException e) {
                releaseVideo();   // 抜ける所では必ず戻し手をしまう
                synchronized (this) {
                    decoder = null;
                }
                return;
            }
            syncSurface();
            if (p == null) {
                installReady();   // 開き終えた穴の仕上げ（次の画像が来ない止まった画面でも見せる）
                if (vdec != null && vdec.pending() && front && screenWant) {
                    drainVideo();
                    continue;
                }
                if (!front || !screenWant) releaseVideo();   // 裏に回った・止めた間は戻し手を放す（次は鍵の画像から）
                synchronized (this) {   // 映していない＝スレッドを終える（次の画像で起こし直す）。置かれた画像が無いのを錠の中で確かめる
                    if (!screenWant && decQ.isEmpty()) {
                        releaseVideo();
                        decoder = null;
                        synchronized (surfLock) {   // 面を待つ画面を待たせない
                            decSurfGen = surfGen;
                            surfLock.notifyAll();
                        }
                        return;
                    }
                }
                continue;
            }
            show(p);
            if (p.f.video && vdec != null) drainVideo();   // 入れてすぐ出た物は描いて受けたと言う
        }
    }

    /**
     * 動画は戻し終えてから（飛ばした・捨てた物も含めて）受けたと言う＝スマホが戻すのに追いつかない時は PC が作るのを待つ
     * （受けた時に言うと、戻すのが遅いスマホで溜まり、捨てて鍵の画像を頼むのをくり返す）。描いた画像か、入れずに飛ばした画像の番号で。
     */
    private void videoAck(Pending p, long id) {
        long gone = decQ.drainGone();
        Link l = linkOf(p.which);
        if (l == null || l != screenLink() || l.conn() != p.conn || !screenWant) return;
        long ack = Math.max(id, gone);
        if (!advanceAck(p.conn, p.which, ack)) return;   // 前に言った番号まで（戻らない）
        if (l.send(viewLine(l, ack))) viewAt = SystemClock.elapsedRealtime();
    }

    /** 動画の1枚を戻し手に入れる（描くのは drainVideo）。入れなかった画像（鍵の画像待ち・面が無い・詰まり）はすぐ受けたと言う。 */
    private void putVideo(Pending p, Link l) {
        jpegSince = 0;
        android.view.Surface s = videoSurface;
        if (s == null || !s.isValid()) {   // 描く面がまだ無い（画面が出たばかり・回した）＝受けた扱いで捨て、面が来たら鍵の画像から
            vNeedKey = true;
            decQ.needKey();
            videoAck(p, p.f.id);
            return;
        }
        if (p.conn != putConn || p.which != putWhich) {
            // 別の接続（つなぎ直し・相手の PC を替えた）の画像＝前の接続の戻し手と入れた画像の表を持ち越さない
            //（番号は 1 から数え直す＝前の大きい番号が表に残ると、詰まりの受けたが前の接続の画像を指したままになる）
            if (vdec != null || !putFrames.isEmpty()) releaseVideo();
            putConn = p.conn;
            putWhich = p.which;
        }
        if (vReset) {
            vReset = false;
            if (vdec != null) vdec.wantKey();
        }
        try {
            if (vdec == null) vdec = new VideoDec();
            p.putAt = SystemClock.elapsedRealtime();
            boolean in = vdec.put(p.f.id, p.f.jpeg, p.f.w, p.f.h, p.f.key, s);
            noteBig(p.f.w, p.f.h);   // （開いた戻し手で調べる＝put の後）
            if (!in) {
                if (vdec.needKey()) {
                    decQ.needKey();
                    vNeedKey = true;
                }
                videoAck(p, p.f.id);
                return;
            }
            if (p.f.key) vNeedKey = false;   // 鍵の画像は入った＝もう頼まない
            vdiagPut(p.putAt);
            putFrames.put(p.f.id, p);
            while (putFrames.size() > 32) putFrames.pollFirstEntry();
        } catch (Exception | Error e) {   // VideoDec は投げる前にしまっている
            videoFailed(e, p, l);
        }
    }

    /** 戻し手から出た一番新しい画像を面へ描き、その番号で受けたと言う。出ないまま詰まっていれば入れた画像まで受けたと言う。 */
    private void drainVideo() {
        if (vdec == null) return;
        long id;
        try {
            id = vdec.drain();
            if (id >= 0) showLag.released(id, System.nanoTime());   // 面へ渡した（drain の中で releaseOutputBuffer した直後）
        } catch (Exception | Error e) {
            Pending last = putFrames.isEmpty() ? null : putFrames.lastEntry().getValue();
            if (last != null) videoFailed(e, last, linkOf(last.which));
            else {
                vdec = null;
                vBigW = vBigH = 0;   // 次の戻し手で上限を調べ直す
                android.util.Log.w("remote", "画面: 動画を戻せない " + e);
            }
            return;
        }
        long now = SystemClock.elapsedRealtime();
        if (id < 0) {
            vdiagPoll();
            if (vdec != null && vdec.needKey()) {
                decQ.needKey();
                vNeedKey = true;
            }
            if (vdec != null && vdec.pending()) {
                // 電軽A: 詰まりと見るのは、入れた画像が PC の上限の下の値（2）以上溜まり（PC がもう送れない）、
                // ふだんの戻しの3倍より長く出ない時だけ（1枚に 120ms より掛かる遅いだけの戻し手で、PC を上限より先へ進ませない）
                long limit = Math.min(STALL_ACK_MAX_MS, Math.max(STALL_ACK_MS, 3 * decEma));
                if (stallSince == 0) stallSince = now;
                else if (now - stallSince >= limit && putFrames.size() >= 2) {
                    stallAckAt = now;
                    // 戻し手が溜めて出さない（次の画像で押し出す作り）＝入れた画像まで受けたと言い、PC に次を送らせる（止まりっぱなしにしない）。
                    // 続く間は STALL_ACK_MS ごとに言う＝入れる画像が増えて押し出される（出ないままなら 12 枚で黙る戻し手の見つけに届く）
                    stallSince = now;
                    Pending last = putFrames.lastEntry().getValue();
                    videoAck(last, last.f.id);
                }
            }
            return;
        }
        stallSince = 0;
        Pending p = putFrames.get(id);
        putFrames.headMap(id, true).clear();   // 描いた番号まで（間の画像は描かずに返した）
        if (p == null) return;   // 作り直す前に入れた画像
        Link l = linkOf(p.which);
        if (!screenWant || !front || l != screenLink() || l.conn() != p.conn) return;   // 戻している間に止めた・道が替わった
        int d = decQ.drainDropped();
        if (d > 0) stats.dropped(d);
        vfails = 0;
        vNeedKey = false;
        Shot cur = shot;
        if (cur != null && cur.bm != null && cur.stillId == 0 && cur.which == p.which && cur.conn == p.conn && cur.id > p.f.id) {
            // 戻し手が抱えていた古い動画の画像が後から出た＝新しい番号の仕上げの1枚を上書きしない（面には描いた）
        } else {
            Shot ns = pickShot(p);   // 穴の仕上げを見せ続けるか（叩く番号と大きさはこの画像）
            if (ns != null) {
                prevBm = null;
                shot = ns;   // 画像は面に描いた（Bitmap は無い・穴の仕上げの時は仕上げの Bitmap）
            }
        }
        vdiagOut(now, now - p.putAt);
        // ならしに入れるのは、入れてから詰まりの受けたを挟まずに出た画像だけ（挟んだ画像の ms は待ちそのもの＝入れると待ちが 1.4 倍ずつ伸びる）
        if (stallAckAt < p.putAt) {
            long dms = Math.max(0, now - p.putAt);
            decEma = decEma == 0 ? dms : (decEma * 4 + dms) / 5;
        }
        stats.shown(now - p.putAt, now - p.at, p.f.w, p.f.h);
        postFrame();
        latShown(p, id);
        videoAck(p, id);
        String line = stats.line(now);
        if (line != null) android.util.Log.i("remote", line);
    }

    // ---- 指から画像までの通し測り。
    // サーバーは、打った入力の後に撮り始めた最初の変わった画像の前に「lat 画像 入力の行 打ってから撮るまで 撮ってから送るまで」を送る。
    // スマホはその行を書いた時刻（Link.sentAt）から、その画像を面へ描いた時（drainVideo・JPEG は show）までを数える。
    // 「指」はスマホがその行を書いた時（触りの知らせ→行を書くまでは数 ms・Android が指を知らせるまでは数えない＝CRD も同じ）。
    // 「描く」は面へ渡した時（画面に出るのはこの後 1〜2 こま）。残り＝スマホ→PC の線＋PC が読む＋PC→スマホの線＋戻す＋描く。
    private static final class Lat {
        final long sent;
        final int wait, pc, which, conn;

        Lat(long sent, int wait, int pc, int which, int conn) {
            this.sent = sent;
            this.wait = wait;
            this.pc = pc;
            this.which = which;
            this.conn = conn;
        }
    }

    private final java.util.LinkedHashMap<Long, Lat> lats = new java.util.LinkedHashMap<Long, Lat>() {
        @Override
        protected boolean removeEldestEntry(java.util.Map.Entry<Long, Lat> e) {
            return size() > 64;
        }
    };
    private final java.util.ArrayList<long[]> latWin = new java.util.ArrayList<>();   // 戻す thread だけ（5 秒ごとの video: 行へ）
    private long latLastAt;   // 戻す thread だけ

    private void onLat(int which, long fid, long seq, int wait, int pc, long sent) {   // 読む thread（deliver の中）
        Link l = linkOf(which);
        synchronized (lats) {
            lats.put(fid, new Lat(sent, wait, pc, which, l.conn()));
        }
    }

    private void latShown(Pending p, long fid) {   // 戻す thread
        Lat a;
        synchronized (lats) {
            a = lats.remove(fid);
        }
        if (a == null || a.sent < 0 || a.which != p.which || a.conn != p.conn) return;
        long total = (System.nanoTime() - a.sent) / 1000000L;
        long rest = total - a.wait - a.pc;
        if (latWin.size() < 400) latWin.add(new long[]{total, a.wait, a.pc, rest});
        long now = SystemClock.elapsedRealtime();
        if (now - latLastAt > 1000) {   // 触り始め（1 秒以上ぶり）は1行で
            android.util.Log.i("remote", "lat: 指→描く " + total + "ms（PC が打ってから撮り始めるまで " + a.wait + "・撮って作って送るまで " + a.pc
                    + "・残り＝行き帰りの線と戻して描く " + rest + "）lat_first total=" + total + " wait=" + a.wait + " pc=" + a.pc + " rest=" + rest);
        }
        latLastAt = now;
    }

    private static long med(java.util.List<long[]> l, int k) {
        long[] v = new long[l.size()];
        for (int i = 0; i < v.length; i++) v[i] = l.get(i)[k];
        java.util.Arrays.sort(v);
        return v[v.length / 2];
    }

    /** 5 秒ごとの video: 行に付ける指から画像までの中央（無ければ空）。 */
    private String latNote() {
        if (latWin.isEmpty()) return "";
        String s = " lat=" + med(latWin, 0) + " lat_wait=" + med(latWin, 1) + " lat_pc=" + med(latWin, 2) + " lat_rest=" + med(latWin, 3)
                + " lat_n=" + latWin.size();
        latWin.clear();
        return s;
    }

    // 5 秒ごとに ASCII の1行
    // 「video: dec=<名前> tier=<段> out=<出た数> held=<後の画像を入れてから出た割合>% gap=<入れる間の平均 ms> ms=<入れてから描くまでの平均>」
    private long vdAt, vdLastPut, vdGapSum, vdMsSum, vdInSum;
    private int vdOut, vdHeld, vdPuts, vdIns, vdPolls, vdPollSum;

    private void vdiagPut(long now) {   // 戻す thread
        if (vdLastPut != 0) {
            vdGapSum += now - vdLastPut;
            vdPuts++;
        }
        vdLastPut = now;
        if (vdec != null) {   // 入れる口が空くまで待った ms
            vdInSum += vdec.lastInWait();
            vdIns++;
        }
    }

    /** 見に行ったが出ていなかった（出るまでに何回見に行ったか＝6ms ごとに回っているかを見る）。 */
    private void vdiagPoll() {
        vdPolls++;
    }

    private void vdiagOut(long now, long ms) {   // 戻す thread
        vdOut++;
        vdMsSum += ms;
        vdPollSum += vdPolls;
        vdPolls = 0;
        if (vdec != null && vdec.lastOutPending() >= 2) vdHeld++;
        if (vdAt == 0) vdAt = now;
        if (now - vdAt < 5000) return;
        android.util.Log.i("remote", "video: dec=" + (vdec != null ? vdec.name() : "-") + " tier=" + (vdec != null ? vdec.tier() : -1)
                + " out=" + vdOut + " held=" + (vdOut > 0 ? vdHeld * 100 / vdOut : 0) + "% gap=" + (vdPuts > 0 ? vdGapSum / vdPuts : 0)
                + " ms=" + (vdOut > 0 ? vdMsSum / vdOut : 0) + " in=" + (vdIns > 0 ? vdInSum / vdIns : 0)
                + " polls=" + (vdOut > 0 ? vdPollSum / vdOut : 0) + latNote() + showLag.note());
        vdAt = now;
        vdOut = vdHeld = vdPuts = vdIns = vdPollSum = 0;
        vdGapSum = vdMsSum = vdInSum = 0;
    }

    /** 戻し手が壊れたら作り直し、2回続けば JPEG の道へ（v を付けずに言い直す）。 */
    private void videoFailed(Throwable e, Pending p, Link l) {
        if (vdec != null) {
            try {
                vdec.release();   // 投げる前にしまっているはず（念のため・二度しまっても害は無い）
            } catch (RuntimeException ignored) {
            }
        }
        vdec = null;
        vBigW = vBigH = 0;   // 作り直す戻し手（既定・ソフトに落ちることもある）で上限を調べ直す
        putFrames.clear();
        stallSince = 0;
        if (e instanceof InterruptedException) {   // 止める知らせ＝失敗に数えず、印を立て直して抜ける
            Thread.currentThread().interrupt();
            return;
        }
        if (surfGen != decSurfGen || videoSurface == null || e instanceof VideoDec.TierException) {
            // 電軽1: 面が替わった・消えた最中の失敗（放す待ちが 0.5 秒で切れた等）＝戻し手の失敗に数えない（鍵の画像から）
            // この段の印では出さない戻し手＝次の段で作り直す（段を一通り試すまで JPEG に落とさない）
            android.util.Log.i("remote", "画面: 数えない失敗（面の替わり・次の段で作り直す） " + e);
            decQ.needKey();
            vNeedKey = true;
            videoAck(p, p.f.id);
            return;
        }
        vfails++;
        android.util.Log.w("remote", "画面: 動画を戻せない（" + vfails + " 回目）" + e);
        decQ.needKey();
        vNeedKey = true;
        if (vfails >= 2) {
            videoBroken = true;
            decQ.clear();
            android.util.Log.w("remote", "画面: この電話では動画を戻せない＝JPEG で映す");
            // v を付けずに言い直す＝PC は JPEG に替える。受けた番号は捨てた画像の一番大きい番号まで（新重1）
            long gone = Math.max(p.f.id, decQ.drainGone());
            advanceAck(p.conn, p.which, gone);
            if (l != null) l.send(viewLine(l, gone));
        } else {
            videoAck(p, p.f.id);
        }
    }

    /** 1枚を戻して見せる（戻す thread）。 */
    private void show(Pending p) {
        int d = decQ.drainDropped();
        if (d > 0) stats.dropped(d);
        Link l = linkOf(p.which);
        if (!screenWant || !front || l != screenLink() || l.conn() != p.conn) {
            if (p.f.video && vdec != null) vdec.wantKey();   // 続きを飛ばした＝次は鍵の画像から
            if (p.f.video) videoAck(p, p.f.id);
            return;
        }
        long t0 = SystemClock.elapsedRealtime();
        android.graphics.Bitmap bm;
        if (p.f.video) {
            // 動画の1枚。壊れたら2回目で JPEG の道へ。戻し手に入れるだけ（面へ描いて受けたと言うのは drainVideo）
            if (videoBroken) {
                videoAck(p, p.f.id);
                return;
            }
            putVideo(p, l);
            return;
        }
        if (p.f.still) {   // 仕上げの1枚は動画の流れの途中の重ね画像＝戻し手には触らない（次の動画の画像はそのまま続く）
            if (p.kstill) {   // 穴の仕上げは別のスレッドで開く（動画の戻しを止めない）・受けたと言うのは順に取り出した今
                stillQ.put(p);
                startStillDec();
                // 仕上げの番号まで受けたと言う（手前の動画の画像の前で止めると、戻し手が最後の1枚を抱えた Tailscale（上限 2）で
                // PC が先へ進めず映像が止まった）。PC は仕上げを往復の測りに入れない（still_ids）
                videoAck(p, p.f.id);
                return;
            }
            showStill(p, l, t0);
            return;
        }
        dropStills();   // JPEG の画像を見せる＝穴の仕上げは終わり
        {
            if (vReset) vReset = false;
            if (vdec != null) {
                // 電軽3・電軽B: PC が JPEG を挟んだ。出ていない動画の画像があれば放す（JPEG の後に古い動画の画像へ戻らない）。
                // 無ければ持ったまま鍵の画像を待つ（1枚挟むたびに作り直さない）・JPEG が 1 秒続いたらハードの戻し手（と面）を放す
                if (jpegSince == 0) jpegSince = t0;
                if (vdec.pending() || !putFrames.isEmpty() || t0 - jpegSince >= 1000) releaseVideo();
                else vdec.wantKey();
            }
        }
        bm = decode(p.f.jpeg);
        long t1 = SystemClock.elapsedRealtime();
        if (bm == null) {
            stats.failed();
            // 開けなかった画像は受けていない扱い＝止めて始め直す（PC は同じ画像でも送り直す・古い画像の番号で押させない）
            Shot old = shot;
            if (old != null) prevBm = old.bm;   // 消す直前まで見せていた画像には戻さない
            shot = null;
            // 開けない状態が続いても全速で送り直させない（1 秒に1回まで）
            if (t1 - resendAt >= 1000) {
                resendAt = t1;
                if (l.send(Screen.viewOff(0))) l.send(viewLine(l, 0));   // 動画を受けられるなら v のまま
            }
            postFrame();
            return;
        }
        // 戻している間に止めた・道が替わった＝古い画像をよみがえらせない
        if (!screenWant || !front || l != screenLink() || l.conn() != p.conn) return;
        Shot old = shot;
        prevBm = old != null ? old.bm : null;
        shot = new Shot(bm, p.f.id, p.f.w, p.f.h, p.which, p.conn, p.roi);
        stats.shown(t1 - t0, t1 - p.at, bm.getWidth(), bm.getHeight());
        postFrame();
        latShown(p, p.f.id);
        String line = stats.line(t1);
        if (line != null) android.util.Log.i("remote", line);
    }

    /**
     * 仕上げの1枚を開いて重ねる（戻すスレッド）。後ろに次の画像が来ていれば開かない（古い・開く間その画像を待たせない）・
     * スマホで画像が占める点より 2 倍以上大きい間は間引いて開く（速く・軽く・拡大するほど細かく）・開けなければ捨てるだけ（動画は止めない）・
     * 開いている間に次の画像が来た・止めた・道が替わった時も捨てる。
     */
    private void showStill(Pending p, Link l, long t0) {
        if (!decQ.isEmpty()) return;
        int sample = Screen.stillSample(Math.max(p.f.w, p.f.h), fitWant);
        android.graphics.Bitmap bm;
        android.graphics.BitmapFactory.Options o = new android.graphics.BitmapFactory.Options();
        o.inSampleSize = sample;
        o.inPreferredConfig = android.graphics.Bitmap.Config.ARGB_8888;
        try {
            bm = android.graphics.BitmapFactory.decodeByteArray(p.f.jpeg, 0, p.f.jpeg.length, o);
        } catch (RuntimeException | OutOfMemoryError e) {
            bm = null;
            android.util.Log.w("remote", "画面: 仕上げの1枚を開けない " + e);
        }
        long t1 = SystemClock.elapsedRealtime();
        if (bm == null || !decQ.isEmpty()) return;
        if (!screenWant || !front || l != screenLink() || l.conn() != p.conn) return;
        Shot old = shot;
        prevBm = old != null ? old.bm : null;
        shot = new Shot(bm, p.f.id, p.f.w, p.f.h, p.which, p.conn, p.roi);   // 大きさは画像の番の物（間引いても叩く所・拡大は同じ）
        stats.still(t1 - t0, p.f.jpeg.length, sample);
        postFrame();
        latShown(p, p.f.id);
    }

    private void releaseVideo() {
        if (vdec != null) {
            vdec.release();
            vdec = null;
        }
        vBigW = vBigH = 0;   // 次の戻し手（ハード⇔ソフト・別の接続）で上限を調べ直す
        putFrames.clear();
        stallSince = 0;
        jpegSince = 0;
        decEma = 0;   // 新しい戻し手（ハード⇔ソフト・別の接続）は測り直す
        stallAckAt = 0;
    }

    /** 戻し先の Bitmap（w×h・見せている物と1つ前の物の外）。作れなければ null。 */
    private android.graphics.Bitmap pick(int w, int hh) {
        Shot cur = shot;
        android.graphics.Bitmap reuse = null;
        for (int i = 0; i < pool.length; i++) {
            android.graphics.Bitmap b = pool[i];
            if (b != null && (b.getWidth() != w || b.getHeight() != hh)) pool[i] = b = null;   // 大きさが変わった＝作り直す
            if (b == null) {
                if (reuse == null) {
                    try {
                        pool[i] = reuse = android.graphics.Bitmap.createBitmap(w, hh, android.graphics.Bitmap.Config.ARGB_8888);
                    } catch (OutOfMemoryError e) {
                        return null;
                    }
                }
            } else if (reuse == null && (cur == null || b != cur.bm) && b != prevBm) {
                reuse = b;
            }
        }
        return reuse;
    }

    private android.graphics.Bitmap decode(byte[] jpeg) {
        android.graphics.BitmapFactory.Options o = new android.graphics.BitmapFactory.Options();
        o.inJustDecodeBounds = true;
        android.graphics.BitmapFactory.decodeByteArray(jpeg, 0, jpeg.length, o);
        int w = o.outWidth, hh = o.outHeight;
        if (w <= 0 || hh <= 0) return null;
        android.graphics.Bitmap reuse = pick(w, hh);
        if (reuse == null) return null;
        o = new android.graphics.BitmapFactory.Options();
        o.inMutable = true;
        o.inBitmap = reuse;
        o.inPreferredConfig = android.graphics.Bitmap.Config.ARGB_8888;
        try {
            return android.graphics.BitmapFactory.decodeByteArray(jpeg, 0, jpeg.length, o);
        } catch (IllegalArgumentException e) {   // 戻し先に合わない＝新しく
            try {
                return android.graphics.BitmapFactory.decodeByteArray(jpeg, 0, jpeg.length);
            } catch (RuntimeException | OutOfMemoryError e2) {
                android.util.Log.w("remote", "画面: 絵を開けない " + e2);
                return null;
            }
        } catch (RuntimeException | OutOfMemoryError e) {
            android.util.Log.w("remote", "画面: 絵を開けない " + e);
            return null;
        }
    }

    private void postFrame() {
        h.post(new Runnable() {
            public void run() {
                if (uiCb != null) uiCb.frame();
            }
        });
    }

    // ---- PC の音をスマホで鳴らす。
    // 入切は ui の audio（既定は切・画面の「音」のボタンと ⚙）・形は ui の audioForm（0＝自動・1＝いつも AAC（試し・測り用））。
    // 言うのは USB・網の道（Bluetooth の道は送らない）でサーバーが caps audio を言い・画面が前の時だけ。言う中身が替わった時と接続が替わった時だけ
    //（新しい接続はサーバーが音を送らない所から＝切のままなら何も言わない・入→切は audio off を 1 回）。前から外れたら止めて放す。

    private AudioOut audio;                                   // 主のスレッドが作る
    private volatile boolean audioRun;                        // 鳴らしてよい（入・前）＝読むスレッドはこれを見て行を渡す
    private final Audio.Say audioSay = new Audio.Say();       // 主のスレッド
    private final Audio.Choke choke = new Audio.Choke();
    // 網の道の生の音が詰まったら AAC 128 へ
    // （戻すのは 5 分何も無かった時＝行ったり来たりしない）
    private final Audio.Choke pcmChoke = new Audio.Choke(Audio.Choke.PCM_BACK_MS);
    private volatile boolean audioAac;                        // 今言っている形が AAC（詰まりを数える）
    private volatile boolean audioNetPcm;                     // 今言っている形が網の道の生の音（詰まれば AAC へ）
    private volatile int audioKbps;                           // 今言っている速さ（記録用）
    private int audioRate = 48000, audioBurst = 256;          // スマホの出力の率・1 こま（onCreate で読む）
    private int noteWhich = -1, noteConn = -1;                // カードは接続ごとに 1 回まで（主のスレッド）
    private final java.util.Set<String> noted = new java.util.HashSet<>();

    private final Runnable audioNow = new Runnable() {
        public void run() {
            audioStep();
        }
    };

    /** 鳴らす担当から（鳴らすスレッド・読むスレッド）: 鳴っている途中の空振り・行の番号の飛び＝AAC の時だけ詰まりに数える（20 秒に 3 回で 96）。 */
    private final AudioOut.Cb chokeCb = new AudioOut.Cb() {
        public void choke(int n, boolean gap) {
            long now = SystemClock.elapsedRealtime();
            if (audioNetPcm) {
                // 生の音は番号の飛び（サーバーが音を捨てた＝道が細い）だけ数える（揺れの空振りは溜めの目安で吸う）
                if (!gap) return;
                boolean was = pcmChoke.low(now);
                for (int i = 0; i < n; i++) pcmChoke.event(now);
                if (pcmChoke.low(now) != was) {
                    android.util.Log.i("remote", "音: 網の道の生の音が詰まった（20 秒に " + Audio.Choke.COUNT + " 回）＝AAC " + Audio.KBPS + " kbps に");
                    h.post(audioNow);
                }
                return;
            }
            if (!audioAac) return;
            boolean was = choke.low(now);
            for (int i = 0; i < n; i++) choke.event(now);
            if (choke.low(now) != was) {
                android.util.Log.i("remote", "音: 詰まった（空振り・番号の飛びが 20 秒に " + Audio.Choke.COUNT + " 回）＝AAC を " + Audio.KBPS_LOW + " kbps に");
                h.post(audioNow);
            }
        }
    };

    /** 画面から: 入切・音の形を替えた＝すぐ決め直す。 */
    void audioChanged() {
        audioStep();
    }

    private volatile boolean padActive = true;   // チャットのパネルが出ている間は偽＝PC の音も止める（トラックパッド・画面を出した時だけ鳴らす）

    /** 画面から: チャットのパネルが出ている間は音を止める（映すのを止めるのと同じ・覚えない）。 */
    void setPadActive(boolean on) {
        if (on == padActive) return;
        padActive = on;
        audioStep();
    }

    /** 今の道（USB・網の道）でつながっている命令の行（Bluetooth の道は音を送らない）。 */
    private Link audioLink() {
        Out.Route r = out.route();
        Link l = r == Out.Route.USB ? usbLink : r == Out.Route.WIFI ? wifiLink : null;
        return l != null && l.state() == Link.State.UP ? l : null;
    }

    /** 主のスレッド（1/4 秒ごと・網・入切・詰まりが替わった時）: 鳴らすかを決め、言う行が替わっていれば言う。 */
    private void audioStep() {
        boolean on = front && padActive && ui.getBoolean("audio", false);
        if (!on && audioRun) {
            audioRun = false;
            if (audio != null) audio.stop();
        } else if (on && !audioRun) {
            if (audio == null) audio = new AudioOut(audioBurst, chokeCb);
            audio.on(audioRate);
            audioRun = true;
        }
        Link l = audioLink();
        if (l == null || !l.capsSeen()) return;   // つながっていない・caps をまだ聞いていない（ok のすぐ後に来る）
        int which = l == usbLink ? 0 : 1, conn = l.conn();
        if (!l.audioOk()) {
            if (on) noteOnce(which, conn, Audio.NOTE_OLD());
            return;
        }
        String want = Audio.OFF;
        if (on) {
            // 網の道でスマホが Wi-Fi（ネットに通じていて従量でない＝テザリングの Wi-Fi は外）にいる＝生の音（view の w と同じ見方）
            long now = SystemClock.elapsedRealtime();
            boolean near = wifiNet != null && wifiFree && !(which == 1 && pcmChoke.low(now));   // 網の道の生の音が詰まった＝AAC へ
            want = Audio.form(which == 0 ? Audio.ROUTE_USB : Audio.ROUTE_NET, near, ui.getInt("audioForm", Audio.FORM_AUTO), audioRate,
                    choke.low(now));
        }
        String line = audioSay.next(which, conn, want);
        if (line == null || !l.send(line)) return;
        audioSay.sent(line);
        audioAac = line.startsWith("audio aac");
        audioNetPcm = which == 1 && line.startsWith("audio pcm");
        audioKbps = Audio.kbpsOf(line);
        android.util.Log.i("remote", "音: " + line + "（" + (which == 0 ? "USB" : "網の道") + "・" + conn + " 回目の接続）");
    }

    private static int audioKey(int which, Link l) {
        return l.conn() * 4 + which;
    }

    /** 読むスレッドから（Link の deliver の中）: 音の 1 行。今の道・入・前の時だけ鳴らす担当へ。 */
    private void onAframe(int which, Audio.Frame f) {
        AudioOut a = audio;
        Link l = linkOf(which);
        if (!audioRun || a == null || which == 2 || l != audioLink()) return;
        a.frame(audioKey(which, l), f, which == 0, audioKbps);
    }

    private void onAend(int which, long seq, long pos) {
        AudioOut a = audio;
        Link l = linkOf(which);
        if (!audioRun || a == null || which == 2 || l != audioLink()) return;
        a.end(audioKey(which, l), seq, pos);
    }

    /** 読むスレッドから: サーバーの撮り手の様子（err はカードで 1 回まで）。 */
    private void onAstate(final int which, String word, String value) {
        android.util.Log.i("remote", "音: 受け口の撮り手 " + word + (value != null ? " " + value : ""));
        Link l = linkOf(which);
        if (!"err".equals(word) || which == 2 || l != audioLink()) return;
        final int conn = l.conn();
        final String s = Audio.errNote(value);
        h.post(new Runnable() {
            public void run() {
                noteOnce(which, conn, s);
            }
        });
    }

    /** 主のスレッド: 音のカードを画面へ（同じ接続では同じカードを 1 回まで）。 */
    private void noteOnce(int which, int conn, String s) {
        if (which != noteWhich || conn != noteConn) {
            noteWhich = which;
            noteConn = conn;
            noted.clear();
        }
        if (!noted.add(s)) return;
        android.util.Log.i("remote", "音: 札「" + s + "」");
        if (uiCb != null) uiCb.audioNote(s);
    }

    private void step() {
        convStep();
        screenStep();
        audioStep();
        bt.tick();
        if (out.tick() && uiCb != null) uiCb.released();
        // 自前の道は Bluetooth の道で PC が購読している間だけ動かす（つなぐたびに PC と新しい会話）
        if (front && out.route() == Out.Route.BT && bt.sideOpen()) {
            if (!sideRunning) {
                sideRunning = true;
                sideLink.start();
            }
        } else {
            stopSide();
        }
        if (!front || out.editing()) return;   // 並べ替えの間は道を変えない
        Router.Status s = new Router.Status();
        s.up = routeUp();
        findStep(s.up);   // つながっていない間が続いたら PC を探す
        if (!s.up) out.lost();   // 切れた道の押したままは PC が離している＝下ろす（切り替えが止まったままにならない）
        s.held = out.holding();
        s.lastTouch = lastTouch;
        s.wifiOk = wifiOk();
        s.btOk = ui.getBoolean("bt", false) && bt.connected();
        s.usbProbe = usbProbe;
        s.wifiProbe = wifiProbe;
        s.wifiGen = wifiGen;
        s.netCount = netCands().size();
        s.otherPc = curPc != null;      // 1台目でない PC は USB の先でなければ USB を使わない
        s.btOther = curPc != null && curPc.bt == null;   // Bluetooth の相手を決めていない PC へは Bluetooth で送らない（前の PC へ打たない）
        s.usbOther = usbOther();        // USB は USB の先の PC＝今の相手の時だけ
        s.netMisses = netMisses();   // 網の道の候補を一巡してつなぎ損ねたら早めに見切る
        usbProbe = wifiProbe = false;   // 試しの答えは1回だけ使う
        long now = SystemClock.elapsedRealtime();
        Out.Route want = router.decide(now, mode(), s);
        Out.Route was = out.route();
        logStalls();
        if (want != was) {
            // 替えた訳を logcat と丸の詳しくに
            android.util.Log.i("remote", "道: " + router.why() + "・Wi-Fi の網 " + (wifiNet != null ? "あり" : "なし")
                    + "・PC の住所 " + (pc() != null ? "あり" : Msg.t("terms.effort.none")) + "・Bluetooth " + (s.btOk ? "つながっている" : "つながっていない"));
            lastWhy = router.why();
            // 試しで上へ移ってすぐ落ちた（届くが鍵・住所で断られる等）＝試す間を延ばす（行ったり来たりしない）。
            // 判断は Router へ（時刻の表で試験できる）・USB を抜いた後の 60 秒は USB を 3 秒ごとに試す
            router.moved(now, was, want);
            out.setRoute(want);   // 前の道で全部離してから
            applyLinks();
            if (choice != null) {   // 道が替わった＝前の道の選択肢は出さない（新しい道でつながると PC が出ている物を送り直す）
                choice = null;
                postChoices(true);
            }
            dropReplies();   // 返事のカードも
            notifyUi();
        } else {
            router.steady(now, s.up);   // 上の道で 60 秒続いた＝試す間を戻す
        }
        // 切れた USB で待っている時も Wi-Fi を試す（届けば Wi-Fi へ・締め出しも解く）
        boolean usbWait = out.route() == Out.Route.USB && !s.up;
        // 普段の試し（full）の合間に、USB を抜いた後の 60 秒だけ USB だけの速い試し（網の道は試さない）
        boolean full = router.probeDue(now), fast = !full && router.usbFastDue(now);
        if (mode() == Router.Mode.AUTO && (out.route() != Out.Route.USB || usbWait) && (full || fast)
                && !s.held && (usbWait || now - lastTouch > Router.QUIET_MS)) {
            router.probed(now, full);
            probe(full && (out.route() == Out.Route.BT || usbWait) && s.wifiOk);
        }
    }

    private volatile int wifiGen;
    private volatile String lastWhy = Msg.t("rs.not_yet");
    private long loggedStalls, loggedBle;

    /** 最後に道を替えた訳（丸の詳しく）。 */
    String routeWhy() {
        return lastWhy;
    }

    /** Bluetooth の送りの詰まり（sendReport が STALL_MS 以上返らない）を logcat にも（Wi-Fi の探しの記録と並べて見る）。 */
    private void logStalls() {
        if (out.route() == Out.Route.BT) {   // BLE は report が積むだけ＝sendReport の時間は意味が無い。BtHid の詰まり・溢れ・捨てたを出す
            long[] b = bt.stallCounts();
            long sum = b[0] + b[1] + b[2];
            if (sum > loggedBle) {
                android.util.Log.i("remote", "送りの詰まり（BLE）: 合計 +" + (sum - loggedBle) + "（" + bt.sendNote() + "）");
                loggedBle = sum;
            }
            return;
        }
        long[] st = out.stalls();
        if (st[0] > loggedStalls) {
            android.util.Log.i("remote", "送りの詰まり: +" + (st[0] - loggedStalls) + " 回（合計 " + st[0] + "・最長 " + st[2] + "ms・道 "
                    + mode() + "/" + out.route() + "）");
            loggedStalls = st[0];
        }
    }

    /** 画面の指の知らせが途切れた（指は乗って動いているのに MotionEvent が来ない＝スマホの中の止まり）。 */
    void touchGap(long ms) {
        touchGaps++;
        maxTouchGap = Math.max(maxTouchGap, ms);
        android.util.Log.i("remote", "指の知らせの途切れ: " + ms + "ms（道 " + out.route() + "）");
    }

    volatile long touchGaps, maxTouchGap;

    /** 上へ試しにつなぐ時の TLS の握手と合言葉の 1 行を待つ上限（試しは 300〜800ms で済む）。 */
    static final int PROBE_TLS_MS = 2000;

    /**
     * 上の道へ試しにつなぐ（TLS を握ってサーバーの合言葉の 1 行まで読み、何も送らずに閉じる）。USB は adb reverse が無ければすぐ断られる
     * ＝PC には何も届かない。PC のサーバーは鍵の前に切れた接続として「断った（closed）」を 10 秒に 1 行まで記録に書く。
     */
    private void probe(final boolean wifiToo) {
        // USB（adb reverse）は USB の先の PC へ届く道＝今の相手が USB の先でない時は試さない（前は1台目の時だけ）
        final boolean usbToo = !usbOther();
        if (probing || (!usbToo && !wifiToo)) return;
        probing = true;
        final PcStore.Pc up = usbPc();
        final int port = port(), mport = up != null && Proto.validPort(up.port) ? up.port : mainPort();
        final String upin = up != null ? up.pin : mainPin(), npin = pin();   // USB は USB の先の証明書・網の道は今の相手の証明書で握る
        final java.util.List<Addrs.Cand> cands = netCands();   // 網の道の候補を順に試す（どれか1つに届けば上へ）
        final Network wn = wifiNet, vn = vpnNet;
        final int gen = pcGen;
        new Thread(new Runnable() {
            public void run() {
                try {
                    boolean u = usbToo && reach(null, "127.0.0.1", mport, upin, 500);
                    boolean any = false;
                    if (wifiToo) {
                        for (Addrs.Cand c : cands) {
                            Network n = c.ts() ? vn : wn;
                            if (n != null && reach(n, c.ip, port, npin, 800, c.ts(), null)) {
                                any = true;
                                break;
                            }
                        }
                    }
                    if (gen == pcGen) {   // 試している間に相手を替えた＝前の PC の答えは使わない
                        usbProbe = u;
                        if (wifiToo) wifiProbe = any;
                    }
                } finally {
                    probing = false;
                }
            }
        }, "remote-probe").start();
    }

    /**
     * 試し＝Link と同じ道（つなぐ → TLS → 合言葉の 1 行）で届くか。前は TCP の connect だけ＝adb reverse だけ残って
     * サーバーが止まっている・証明書の値が違う相手でも「届いた」になり、上がって 5 秒（FAIL_MS）止まっていた。n＝結ぶ網（USB は null）。
     */
    private boolean reach(Network n, String host, int port, String pin, int ms) {
        return reach(n, host, port, pin, ms, false, null);
    }

    /**
     * 網 n に結べなかった時、結ばずに叩いてよいか（null＝よい・ほかは訳）。
     * - n がもう今の網でない（探している間に Wi-Fi が切れた・替わった）＝叩かない（既定の網＝モバイル回線へ流さない・以前の3）。
     * - Tailscale の候補はそれだけ（結ばなくても VPN の経路で届く）。
     * - 網の住所は、結ばない道がスマホの VPN（Tailscale のサブネット）を通るなら叩かない。さらに結ばない UDP をその住所へ
     *   connect して（パケットは出ない）選ばれた出口が Wi-Fi の住所でなければ叩かない（モバイル回線・gnirehtet 等のほかの VPN）。
     */
    private String unboundRefuse(Network n, boolean ts, String host, int port) {
        if (n == null || !n.equals(ts ? vpnNet : wifiNet)) return "ネットワークが替わった";
        if (ts) return null;
        if (viaVpn(host)) return "経路を指定しない接続がスマホの VPN（Tailscale のサブネット）を通る";
        String local = null;
        try (java.net.DatagramSocket d = new java.net.DatagramSocket()) {
            d.connect(new InetSocketAddress(host, port));   // 数字の住所（Proto.validIp 済み）＝名前は引かない
            java.net.InetAddress l = d.getLocalAddress();
            local = l == null ? null : l.getHostAddress();
        } catch (IOException | RuntimeException e) {
            return "経路を指定しない接続の出口が分からない（" + e.getClass().getSimpleName() + "）";
        }
        return io.github.kobaaiapps.waai.core.Find.exitWhy(local, myWifiIp());
    }

    /**
     * 網に結べない（Tailscale の VPN が入っている間の EPERM）時は、網の道のつなぎ（wifiLink）と同じく結ばずに試す
     * （結ばない道がスマホの VPN を通る網の住所は飛ばす）。前は結べないと投げるだけ＝探すも網の道の試しも 1 か所も叩けなかった。
     * ts＝Tailscale の候補（VPN の網に結ぶ・結べなくても VPN の経路で届く＝飛ばさない）・t＝探す時の数え（null 可）。
     */
    private boolean reach(final Network n, final String host, final int port, final String pin, int ms, final boolean ts,
                          final io.github.kobaaiapps.waai.core.Find.Tally t) {
        return Link.reach(new Link.Dialer() {
            public Socket raw() throws IOException {
                return io.github.kobaaiapps.waai.core.Find.open(n == null ? null : new io.github.kobaaiapps.waai.core.Find.Bind() {
                    public void bind(Socket s) throws IOException {
                        n.bindSocket(s);
                    }
                }, new io.github.kobaaiapps.waai.core.Find.Gate() {
                    public String refuse() {
                        return unboundRefuse(n, ts, host, port);
                    }
                }, t);
            }

            public SocketAddress where() {
                return n == null ? usbWhere(port, PROBE_WAY) : new InetSocketAddress(host, port);   // n が無い＝USB の試し
            }

            public Socket secure(Socket s) throws IOException {
                return Tls.wrap(s, host, port, pin, PROBE_TLS_MS);
            }
        }, ms, PROBE_TLS_MS);
    }

    /** スマホの中だけの口の名前がサーバーで張られていなかった（古いサーバー）＝次からは試さない間（毎回 LocalSocket を試して捨てない）。 */
    /**
     * USB の行き先。サーバーは adb reverse をスマホの中だけの口
     * （localabstract:…-remote-<番号>＝網から入れない）にも張る＝そこへ LocalSocket でつなぎ、このスマホの中だけで待つ loopback の口と
     * core/Pump でつないで、その住所を返す（Link は今まで通り Socket に TLS を載せる）。口が無い（古いサーバー・入れない）時は今まで通り
     * 127.0.0.1:番号（tcp の reverse）。サーバーは、スマホの中だけの口で鍵が通った端末だけ tcp の reverse を外す＝入れないスマホは tcp のまま。
     * 失敗した後も毎回試す（名前が無ければすぐ断られる＝ほぼ只・間を空けると挿した直後に tcp だけを試して断られる）。
     */
    // 本番（usbLink）と試し（probe）は別々の印（同じ印を取り合うと、片方が tcp の番を使って、もう片方が行き止まりへ行く）
    private static final io.github.kobaaiapps.waai.core.Pump.Way LINK_WAY = new io.github.kobaaiapps.waai.core.Pump.Way(),
            PROBE_WAY = new io.github.kobaaiapps.waai.core.Pump.Way();

    static SocketAddress usbWhere(int port, final io.github.kobaaiapps.waai.core.Pump.Way usbWay) {
        InetSocketAddress tcp = new InetSocketAddress("127.0.0.1", port);
        // 前にスマホの中だけの口で PC から何も来なかった（adb に古い口が残った・サーバーが戻った）＝この 1 回は tcp の口
        if (!usbWay.local()) {
            logUsbWay(false);
            return tcp;
        }
        final android.net.LocalSocket ls = new android.net.LocalSocket();
        try {
            ls.connect(new android.net.LocalSocketAddress(io.github.kobaaiapps.waai.core.Pump.localName(port),
                    android.net.LocalSocketAddress.Namespace.ABSTRACT));
        } catch (IOException | RuntimeException e) {
            closeQuiet(ls);
            logUsbWay(false);
            return tcp;
        }
        final java.net.ServerSocket ss;
        final java.net.InetAddress lo;
        try {
            lo = java.net.InetAddress.getByName("127.0.0.1");   // 1 にしない（試験と同じ・IPv6 を切ったスマホでも）
            ss = new java.net.ServerSocket(0, 1, lo);
            ss.setSoTimeout(5000);   // Link がつなぎに来なければ（つなぐ前に止めた）捨てる
        } catch (IOException e) {
            closeQuiet(ls);
            return tcp;
        }
        logUsbWay(true);
        // LocalSocket は close だけでは止まっている read が起きない・相手へ切れたことが伝わらない＝先に両向きを shutdown
        final java.io.Closeable lsClose = new java.io.Closeable() {
            public void close() {
                try {
                    ls.shutdownInput();
                } catch (IOException | RuntimeException ignored) {
                }
                try {
                    ls.shutdownOutput();
                } catch (IOException | RuntimeException ignored) {
                }
                closeQuiet(ls);
            }
        };
        Thread t = new Thread(new Runnable() {
            public void run() {
                Socket s = null;
                try {
                    s = ss.accept();
                    s.setTcpNoDelay(true);
                    io.github.kobaaiapps.waai.core.Pump.Handle h = io.github.kobaaiapps.waai.core.Pump.bridge(s.getInputStream(), s.getOutputStream(),
                            ls.getInputStream(), ls.getOutputStream(), s, lsClose);
                    s = null;   // 閉じるのは Pump
                    closeQuiet(ss);
                    h.await(Long.MAX_VALUE);   // 終わるまで（この担当はつながっている間だけ）
                    usbWay.result(true, h.fromB() > 0);   // PC から何も来なかった＝次は tcp の口
                } catch (InterruptedException e) {
                    Thread.currentThread().interrupt();
                } catch (IOException | RuntimeException e) {
                    try {
                        lsClose.close();
                    } catch (IOException ignored) {
                    }
                } finally {
                    closeQuiet(ss);
                    if (s != null) closeQuiet(s);
                }
            }
        }, "remote-usb-local");
        t.setDaemon(true);
        t.start();
        return new InetSocketAddress(lo, ss.getLocalPort());
    }

    private static volatile int usbWayLogged = -1;   // 前に logcat へ書いた USB の道（1＝スマホの中だけの口・0＝tcp）

    private static void logUsbWay(boolean local) {
        int w = local ? 1 : 0;
        if (w == usbWayLogged) return;
        usbWayLogged = w;
        android.util.Log.i("remote", local ? "USB: 電話の中だけの口（localabstract）でつなぐ" : "USB: 電話の中だけの口が無い（受け口が 1.42 より前）＝tcp の口でつなぐ");
    }

    private static void closeQuiet(java.io.Closeable c) {
        try {
            c.close();
        } catch (IOException | RuntimeException ignored) {
        }
    }

    private void applyLinks() {
        Out.Route r = out.route();
        if (front && r == Out.Route.USB) usbLink.start();
        else usbLink.stop();
        if (front && r == Out.Route.WIFI) wifiLink.start();
        else wifiLink.stop();
    }

    private void notifyUi() {
        h.post(new Runnable() {
            public void run() {
                if (uiCb != null) uiCb.changed();
            }
        });
    }

    // ---- 他のスマホへ一括コピー（BulkClient 経由・現在接続中の PC は本接続 Out.vouch + Link を使い _kick を防ぐ）

    private final java.util.concurrent.ConcurrentHashMap<String, java.util.concurrent.BlockingQueue<String>> vouchedWaiters =
            new java.util.concurrent.ConcurrentHashMap<>();
    private final java.util.concurrent.ConcurrentHashMap<String, java.util.concurrent.BlockingQueue<QrBulk.VouchOkReply>> vouchokedWaiters =
            new java.util.concurrent.ConcurrentHashMap<>();

    interface BulkCb {
        default void progress(BulkClient.Target target) {}

        void done(java.util.List<BulkClient.Target> results);
    }

    private final BulkClient.Clock bulkClock = new BulkClient.Clock() {
        public long wallMs() {
            return System.currentTimeMillis();
        }

        public long monoMs() {
            return SystemClock.elapsedRealtime();
        }
    };

    private final BulkClient.SocketFactory bulkSockets = new BulkClient.SocketFactory() {
        public Socket open(String ip, int port, boolean ts) throws IOException {
            return qrSocket(ip, port, ts);
        }
    };

    private final BulkClient.ActiveBridge bulkActiveBridge = new BulkClient.ActiveBridge() {
        public boolean isCurrentPc(BulkClient.Target t) {
            if (t == null) return false;
            Out.Route r = out.route();
            if (r == Out.Route.USB) {
                PcStore.Pc us = usbSnap;
                return us == null ? PcStore.MAIN.equals(t.id) : us.id.equals(t.id);
            }
            PcStore.Pc cur = curPc;
            return cur == null ? PcStore.MAIN.equals(t.id) : cur.id.equals(t.id);
        }

        public boolean isBtActive(BulkClient.Target t) {
            // N5: USB・Wi-Fi は本接続（TLS）で vouch を送る。Bluetooth のみ保留にする
            return out.route() == Out.Route.BT;
        }

        public boolean isActiveTlsUp(BulkClient.Target t) {
            Out.Route r = out.route();
            if (r == Out.Route.WIFI) return wifiLink != null && wifiLink.state() == Link.State.UP;
            if (r == Out.Route.USB) return usbLink != null && usbLink.state() == Link.State.UP;
            return false;
        }

        public boolean activeCanVouch(BulkClient.Target t) {
            return out.canVouch();
        }

        public boolean activeIsAdmin(BulkClient.Target t) {
            return out.canVouchAdm();
        }

        public String learnedHost(BulkClient.Target t) {
            if (t != null && PcStore.MAIN.equals(t.id)) {
                PcStore.Main m = mainPc();
                return m != null ? m.host : null;
            }
            return t != null ? t.host : null;
        }

        public java.util.List<Addrs.Cand> liveAddrs(BulkClient.Target t) {
            if (t != null && PcStore.MAIN.equals(t.id)) {
                PcStore.Main m = mainPc();
                return m != null ? Addrs.load(m.addrs) : java.util.Collections.<Addrs.Cand>emptyList();
            }
            PcStore.Pc cur = curPc;
            if (cur != null && t != null && cur.id.equals(t.id)) return Addrs.load(cur.addrs);
            return t != null ? Addrs.load(t.addrs) : java.util.Collections.<Addrs.Cand>emptyList();
        }

        public String sendVouchAndAwait(BulkClient.Target t, String cmd, String newDev, BulkClient.Handle handle, long timeoutMs) {
            java.util.concurrent.BlockingQueue<String> q = new java.util.concurrent.LinkedBlockingQueue<>();
            vouchedWaiters.put(newDev, q);
            try {
                if (out.vouch(cmd) != Out.Res.OK) return null;
                long end = SystemClock.elapsedRealtime() + timeoutMs;
                while (!handle.isCancelled() && SystemClock.elapsedRealtime() < end) {
                    if (!isActiveTlsUp(t)) return null;
                    try {
                        String w = q.poll(100, java.util.concurrent.TimeUnit.MILLISECONDS);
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
            java.util.concurrent.BlockingQueue<QrBulk.VouchOkReply> q = new java.util.concurrent.LinkedBlockingQueue<>();
            vouchokedWaiters.put(newDev, q);
            try {
                if (out.vouch(cmd) != Out.Res.OK) return null;
                long end = SystemClock.elapsedRealtime() + timeoutMs;
                while (!handle.isCancelled() && SystemClock.elapsedRealtime() < end) {
                    if (!isActiveTlsUp(t)) return null;
                    try {
                        QrBulk.VouchOkReply r = q.poll(100, java.util.concurrent.TimeUnit.MILLISECONDS);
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

    BulkClient.SocketFactory bulkSocketFactory() {
        return bulkSockets;
    }

    BulkClient.Clock bulkClock() {
        return bulkClock;
    }

    /** 登録済み全 PC を集める（mainPc + pcList、m3 重複回避）。 */
    java.util.List<BulkClient.Target> buildBulkTargets() {
        return BulkClient.buildTargets(mainPc(), mainPort(), pcList());
    }

    /** 各 PC へ接続（接続中 PC は本接続再利用）し、caps に vouch を確かめた上で仮端末・仮鍵を 120 秒招待する。 */
    BulkClient.Handle bulkVouch(final java.util.List<BulkClient.Target> onlyTargets, final BulkCb cb) {
        final java.util.List<BulkClient.Target> targets = onlyTargets != null
                ? new java.util.ArrayList<>(onlyTargets) : buildBulkTargets();
        final BulkClient.Handle[] ref = new BulkClient.Handle[1];
        BulkClient.Handle handle = BulkClient.vouchAll(targets, bulkActiveBridge, bulkSockets,
                new java.security.SecureRandom(), bulkClock, new BulkClient.Callback() {
                    public void progress(final BulkClient.Target target) {
                        h.post(new Runnable() {
                            public void run() {
                                if ((ref[0] == null || !ref[0].isCancelled()) && cb != null) cb.progress(target);
                            }
                        });
                    }

                    public void done(final java.util.List<BulkClient.Target> results) {
                        h.post(new Runnable() {
                            public void run() {
                                if ((ref[0] == null || !ref[0].isCancelled()) && cb != null) cb.done(results);
                            }
                        });
                    }
                });
        ref[0] = handle;
        return handle;
    }

    /** 招待済み PC へ確認4桁を送り、許可を完了する（wait 時は 1.5 秒おいて最大 3 回自動再試行）。 */
    BulkClient.Handle bulkVouchOk(final java.util.List<BulkClient.Target> targets, final String code4, final BulkCb cb) {
        final BulkClient.Handle[] ref = new BulkClient.Handle[1];
        BulkClient.Handle handle = BulkClient.vouchOkAll(targets, code4, bulkActiveBridge, bulkSockets,
                bulkClock, BulkClient.DEFAULT_WAIT_RETRIES, BulkClient.DEFAULT_WAIT_RETRY_MS, new BulkClient.Callback() {
                    public void progress(final BulkClient.Target target) {
                        h.post(new Runnable() {
                            public void run() {
                                if ((ref[0] == null || !ref[0].isCancelled()) && cb != null) cb.progress(target);
                            }
                        });
                    }

                    public void done(final java.util.List<BulkClient.Target> results) {
                        h.post(new Runnable() {
                            public void run() {
                                if ((ref[0] == null || !ref[0].isCancelled()) && cb != null) cb.done(results);
                            }
                        });
                    }
                });
        ref[0] = handle;
        return handle;
    }
}
